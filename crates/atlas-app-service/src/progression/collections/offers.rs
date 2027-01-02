//! Classify a checked declaration before choosing its projection or page.
//! A provider, a displayed step, and the alternatives on that step have
//! different identities even when they are encoded by the same source rule.
use super::super::{paths::selector, steps};
use super::*;
use atlas_record::progression::decisions::Terms;
use atlas_search::BuildRoute;
use std::collections::BTreeMap;

#[derive(PartialEq, Eq)]
pub(super) enum Owner {
    Named,
    Permission,
    Selector,
    Collection,
    Capability,
}
pub(super) fn owner(offer: &PoolOffer) -> Owner {
    match &offer.source {
        PoolSource::Decision(d) => match d.choice {
            Some(BuildChoice::Ancestry) => Owner::Permission,
            Some(_) => Owner::Named,
            None => Owner::Collection,
        },
        PoolSource::Selector { mechanism, .. } if selector::role(mechanism).is_some() => {
            Owner::Selector
        }
        PoolSource::Spell { .. } if !offer.spell.as_ref().is_some_and(|s| s.is_selection()) => {
            Owner::Capability
        }
        PoolSource::Native
        | PoolSource::Heritage(_)
        | PoolSource::Archetype
        | PoolSource::Selector { .. }
        | PoolSource::Spell { .. } => Owner::Collection,
    }
}

pub(super) enum ImmediatePick {
    Standard,
    IgnoreLineageLimit,
}

pub(super) fn immediate_pick(offer: &PoolOffer) -> Option<ImmediatePick> {
    let PoolSource::Decision(decision) = &offer.source else {
        return None;
    };
    match decision.mode {
        Terms::Cultural | Terms::Goblin => Some(ImmediatePick::Standard),
        Terms::Oread => Some(ImmediatePick::IgnoreLineageLimit),
        _ => None,
    }
}

pub(in crate::progression) struct RecordOffers {
    catalog: PoolCatalog,
    pub(in crate::progression) ranked: bool,
}
impl RecordOffers {
    pub(in crate::progression) fn load(
        reader: &ChoiceProjection<'_>,
        query: PoolQuery<'_>,
    ) -> AppServiceResult<Self> {
        // Only a spell can arrive through someone else's spell selection.
        // Keep the record's other memberships and all of its own offers.
        let query = match query {
            PoolQuery::Record(key) if key.pack().as_str() != "spells-srd" => {
                PoolQuery::Overview(key)
            }
            _ => query,
        };
        let pools = reader.progression_pools(&reader.catalog, query)?;
        let keys = pools
            .pools
            .keys()
            .filter(|k| !matches!(k, PoolKey::Decision(_)));
        reader
            .pool_titles
            .borrow_mut()
            .extend(catalog::titles(reader, keys)?);
        Ok(Self {
            catalog: pools,
            ranked: false,
        })
    }
    // Only the general List read uses these references. A traced visit retains
    // its exact occurrence, and the Graph can still explore alternatives.
    pub(in crate::progression) fn take_spell_lists(
        &mut self,
        reader: &ChoiceProjection<'_>,
        member: &RecordKey,
    ) -> AppServiceResult<Vec<ProgressionLinkView>> {
        let keys: Vec<_> = self
            .catalog
            .memberships(member)
            .filter(|key| matches!(key, PoolKey::Spells(_)))
            .cloned()
            .collect();
        // Off-list options still belong to their qualified offer only. A
        // plain spell's List view links exclusively to its base traditions.
        self.catalog
            .pools
            .retain(|key, _| !matches!(key, PoolKey::Spells(_)));
        keys.into_iter()
            .map(|key| {
                Ok(ProgressionLinkView {
                    role: ProgressionLinkRole::Reference,
                    subject: subject(&key)?,
                    title: catalog::title(reader, &key)?,
                    witness: encode("list:", &(member, &key))?,
                    proposition: None,
                    step: None,
                    offer_maximum: None,
                    visit_scope: None,
                    option_count: None,
                    qualifications: vec![],
                })
            })
            .collect()
    }
    pub(in crate::progression) fn covers(
        &self,
        catalog: &atlas_search::BuildCatalog,
        route: &BuildRoute,
    ) -> bool {
        if route.decision.mode == Terms::Literal
            && route.decision.choice.is_none()
            && route.decision.via.is_none()
            && catalog.spells.get(&route.provider).and_then(|s| s.literal)
                == Some(route.decision.picks)
        {
            return true;
        }
        self.catalog
            .from_provider(&route.provider)
            .any(|(_, o)| matches!(&o.source,PoolSource::Decision(d) if d==&route.decision))
    }
    pub(in crate::progression) fn forward(
        &self,
        reader: &ChoiceProjection<'_>,
        provider: &RecordKey,
        binding: Option<&choices::RecordBinding>,
    ) -> AppServiceResult<Vec<ProgressionLinkView>> {
        if let Some(b) = binding.filter(|b| b.ancestry_only()) {
            let (key, route) = ancestry_pool(reader, provider, &b.scope.encode()?)?;
            let visit = Visit::bind(reader, &key, &self.catalog, route.scope(&key)?.as_deref())?;
            return Ok(vec![
                visit.chosen_source(reader)?.ok_or_else(invalid)?.choice,
            ]);
        }
        let mut links = Vec::new();
        let mut ranks = ranks::Ranks::default();
        let mut combined = false;
        for (key, offer) in self.catalog.from_provider(provider) {
            match owner(offer) {
                Owner::Named | Owner::Permission | Owner::Capability => continue,
                Owner::Selector => {
                    if !combined {
                        links.extend(selector::offer(reader, provider, None, None)?);
                        combined = true;
                    }
                    continue;
                }
                Owner::Collection => {}
            }
            if offer.separate_slot && offer.members.is_empty() {
                continue;
            }
            let Some(inputs) = Inputs::from_offer(reader, offer, binding.map(|b| &b.scope))? else {
                continue;
            };
            let narrowed = inputs.members(reader, offer)?;
            let route = Route {
                inputs,
                ..Route::offer(offer)?
            };
            let link = visit_link(
                reader,
                key,
                &route,
                Some(offer),
                ProgressionLinkRole::Pool,
                narrowed.as_ref().unwrap_or(&offer.members),
                catalog::notes(offer),
            )?;
            if self.ranked && matches!(key, PoolKey::Spells(_)) {
                ranks.add(key, offer, route, link)?;
            } else if !links.iter().any(|l| l.witness == link.witness) {
                links.push(link);
            }
        }
        ranks.append(reader, &mut links)?;
        Ok(links)
    }
    pub(in crate::progression) fn reverse(
        &self,
        reader: &ChoiceProjection<'_>,
        member: &RecordKey,
    ) -> AppServiceResult<Vec<ProgressionLinkView>> {
        let mut links = Vec::new();
        let mut ranks = ranks::Ranks::default();
        let mut combined = BTreeSet::new();
        let mut evidence = page::Selection::default();
        // A qualified spell offer can admit members outside its tradition.
        // Follow the actual offers while keeping canonical lists unchanged.
        for (key, collection) in &self.catalog.pools {
            let ranked = self.ranked && matches!(key, PoolKey::Spells(_));
            let mut groups = BTreeMap::<_, Vec<_>>::new();
            for offer in collection
                .offers
                .iter()
                .filter(|o| o.members.contains(member))
            {
                match owner(offer) {
                    Owner::Named | Owner::Capability => continue,
                    Owner::Selector => {
                        if combined.insert(&offer.provider) {
                            links.extend(selector::offer(
                                reader,
                                &offer.provider,
                                None,
                                Some(member),
                            )?);
                        }
                    }
                    Owner::Permission | Owner::Collection => {
                        // Graph must check the member and rank on each source before
                        // grouping occasions. Equal domains alone are insufficient.
                        if ranked {
                            let mut route = Route::offer(offer)?;
                            route.member = Some(member.clone());
                            let link = visit_link(
                                reader,
                                key,
                                &route,
                                Some(offer),
                                ProgressionLinkRole::Pool,
                                &offer.members,
                                spells::source_notes(offer, Some(member)),
                            )?;
                            ranks.add(key, offer, route, link)?;
                        } else {
                            groups.entry(identity(key, offer)?).or_default().push(offer);
                        }
                    }
                }
            }
            let sources = if groups.len() > 1 {
                record_summaries(
                    reader,
                    groups.values().filter_map(|g| match g.as_slice() {
                        [o] => Some(&o.provider),
                        _ => None,
                    }),
                )?
            } else {
                Default::default()
            };
            for group in groups.values() {
                let [first, rest @ ..] = group.as_slice() else {
                    continue;
                };
                let mut route = Route {
                    member: Some(member.clone()),
                    ..Default::default()
                };
                if rest.is_empty() {
                    // A unique permission must preserve the intervening decision.
                    // A spell outside the base list must be bound to its
                    // qualifying offer before validating membership.
                    if !collection.members.contains(member) {
                        route.source = Route::offer(first)?.source;
                    }
                    let trace =
                        Visit::bind(reader, key, &self.catalog, route.scope(key)?.as_deref())?;
                    let mut link = trace.source(reader, first)?;
                    trace.bind_member(&mut link, first, member, &mut evidence)?;
                    if let Some(summary) = sources.get(&first.provider) {
                        link.qualifications
                            .insert(0, format!("Through {}", record_title(summary)));
                    }
                    links.push(link);
                } else {
                    route.group = Route::offer(first)?.source;
                    let mut link = visit_link(
                        reader,
                        key,
                        &route,
                        Some(first),
                        ProgressionLinkRole::Pool,
                        &first.members,
                        vec![],
                    )?;
                    unbind(&mut link.step);
                    if let Some(level) = link.offer_maximum {
                        link.qualifications = vec![format!("Up to level {level}")];
                    }
                    link.witness = witness(key, member)?;
                    links.push(link);
                }
            }
        }
        qualify_members(reader, &mut links, evidence)?;
        ranks.append(reader, &mut links)?;
        Ok(links)
    }
}

fn qualify_members(
    reader: &ChoiceProjection<'_>,
    links: &mut [ProgressionLinkView],
    evidence: page::Selection,
) -> AppServiceResult<()> {
    let routes = links
        .iter_mut()
        .filter_map(|l| l.step.as_mut())
        .flat_map(|s| &mut s.member_routes);
    let mut routes = routes.peekable();
    if routes.peek().is_some() {
        super::super::qualification::project(reader, routes, evidence)?;
    }
    Ok(())
}

fn identity(key: &PoolKey, offer: &PoolOffer) -> AppServiceResult<String> {
    steps::collection_identity(key, offer, levels::maximum(offer))
}

pub(super) fn is_group(
    collection: &PoolMembers,
    key: &PoolKey,
    seed: &PoolOffer,
) -> AppServiceResult<bool> {
    let expected = identity(key, seed)?;
    let mut first = true;
    for offer in &collection.offers {
        if !matches!(owner(offer), Owner::Permission | Owner::Collection)
            || identity(key, offer)? != expected
        {
            continue;
        }
        if first && !std::ptr::eq(seed, offer) {
            return Ok(false);
        }
        if !first {
            return Ok(true);
        }
        first = false;
    }
    Ok(false)
}
fn unbind(step: &mut Option<Box<ProgressionStepView>>) {
    if let Some(s) = step {
        s.provider.clear();
        s.offer.clear();
        s.via = None;
    }
}
fn witness(key: &PoolKey, member: &RecordKey) -> AppServiceResult<String> {
    encode("member:", &(key, member))
}
pub(super) const MEMBER: &str = "pool-member:";
impl Visit<'_> {
    /// Keep provenance on the actual member edge. The provider of an
    /// unbound pool cannot stand in for a concrete class or journal.
    fn bind_member(
        &self,
        link: &mut ProgressionLinkView,
        offer: &PoolOffer,
        member: &RecordKey,
        evidence: &mut page::Selection,
    ) -> AppServiceResult<()> {
        if self.route.graph_rank.is_none() {
            link.witness = witness(self.key, member)?;
        }
        if matches!(offer.source, PoolSource::Archetype | PoolSource::Native) {
            let step = link.step.as_mut().ok_or_else(invalid)?;
            step.member_routes = self.member_occurrences(offer, member, evidence)?;
        }
        Ok(())
    }

    pub(super) fn step(&self) -> AppServiceResult<Option<Box<ProgressionStepView>>> {
        let mut step = self
            .active
            .or(self.group)
            .map(|o| steps::collection(self.key, o, &self.route, self.domain(), levels::maximum(o)))
            .transpose()?;
        if self.group.is_some() {
            unbind(&mut step);
        }
        Ok(step)
    }
    pub(super) fn bind_actions(
        &self,
        page: &mut ProgressionAccessPageView,
    ) -> AppServiceResult<()> {
        let mut address = self.address();
        address.member = None;
        for entry in &mut page.entries {
            if !entry.actions.is_empty() {
                continue;
            }
            let record_key = entry.navigation.record_key.clone();
            // A proof read may request a real member outside the current
            // display filter. Its return route must be able to display it.
            let mut return_to = address.clone();
            let key = RecordKey::parse(&record_key).map_err(|_| invalid())?;
            if !self.matches(&key, address.exact, address.maximum) {
                return_to.exact = None;
                return_to.maximum = None;
            }
            let scope = encode(MEMBER, &(self.key, &return_to, &record_key))?;
            entry.actions.push(ProgressionLinkView {
                role: ProgressionLinkRole::Pool,
                witness: entry.id.clone(),
                proposition: None,
                step: None,
                offer_maximum: None,
                subject: ProgressionSubject::Record { record_key },
                visit_scope: Some(scope),
                title: entry.title.clone(),
                option_count: entry.option_count,
                qualifications: vec![],
            });
        }
        Ok(())
    }
    pub(super) fn through(
        &self,
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
    ) -> AppServiceResult<Option<ProgressionLinkView>> {
        if owner(offer) != Owner::Permission {
            return Ok(None);
        }
        let PoolSource::Decision(d) = &offer.source else {
            return Err(invalid());
        };
        let PoolKey::Ancestry(slug) = self.key else {
            return Err(invalid());
        };
        let member = reader
            .catalog
            .native_traits
            .iter()
            .find_map(|(k, t)| (t == slug).then_some(k))
            .ok_or_else(invalid)?;
        let route = reader
            .catalog
            .from_provider(&offer.provider)
            .find(|r| &r.decision == d && r.candidates.contains(member))
            .ok_or_else(invalid)?;
        let scope = ChoiceScope {
            route: ChoiceScope::discriminator(&reader.catalog, route),
            provider: Some(offer.provider.clone()),
            choice: BuildChoice::Ancestry,
            prior: None,
            fact: None,
            member: Some(member.clone()),
        };
        let mut link = if self.active.is_some_and(|a| std::ptr::eq(a, offer)) {
            self.return_choice.clone()
        } else {
            None
        }
        .map_or_else(
            || choices::link(&scope, Some(route), Some(route.candidates.len())),
            Ok,
        )?;
        let mut step = scope.step(&reader.catalog, route, &reader.trace)?;
        if let Some(via) = &d.via {
            let records = record_summaries(reader, [via])?;
            let record = records.get(via).ok_or_else(invalid)?;
            step.via = Some(ProgressionRecordView {
                identity: Some(record_identity(record)),
                navigation: navigation(via, reader),
                title: record_title(record),
                level: display_level(record),
            });
        }
        link.step = Some(step);
        Ok(Some(link))
    }
}

/// Recheck the minimal occurrence, membership and display filter. The
/// reverse visit traces the new member, never a previous member in the URL.
pub(in crate::progression) fn member_origin(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
    raw: &str,
) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
    let Some(body) = raw.strip_prefix(MEMBER) else {
        return Ok(None);
    };
    if raw.len() > MAX_BYTES {
        return Err(invalid());
    }
    let (key, mut route, bound): (PoolKey, Route, RecordKey) =
        serde_json::from_str(body).map_err(|_| invalid())?;
    if &bound != member || route.member.is_some() || encode(MEMBER, &(&key, &route, &bound))? != raw
    {
        return Err(invalid());
    }
    route.member = Some(bound);
    let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
    let visit = Visit::bind(reader, &key, &pools, route.scope(&key)?.as_deref())?;
    let offer = visit.active.ok_or_else(invalid)?;
    let mut origin = visit.chosen_source(reader)?.ok_or_else(invalid)?;
    let mut evidence = page::Selection::default();
    visit.bind_member(&mut origin.choice, offer, member, &mut evidence)?;
    qualify_members(reader, std::slice::from_mut(&mut origin.choice), evidence)?;
    Ok(Some(origin))
}
