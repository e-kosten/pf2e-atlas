//! Source-independent pools and qualified visits. The URL names an authority,
//! never the current list of results or the row number of a provider.
mod catalog;
mod levels;
mod offers;
mod ranks;
pub(crate) mod slots;
pub(super) use offers::{RecordOffers, member_origin};
pub(crate) mod spell_search;
pub(in crate::progression) mod spells;
#[cfg(test)]
pub(super) mod tests;
use super::paths::offers::Inputs;

use super::{
    AppServiceError, AppServiceResult, LIST_PAGE_SIZE,
    choices::{self, ChoiceProjection, ChoiceScope},
    display_level, graph, navigation, page, record_identity, record_summaries, record_title,
};
use atlas_app_model::*;
use atlas_domain::{BuildChoice, RecordKey};
use atlas_search::{PoolCatalog, PoolKey, PoolMembers, PoolOffer, PoolQuery, PoolSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const PREFIX: &str = "pool:";
const SCOPE: &str = "pool-v1:";
const MAX_BYTES: usize = 4096;

fn invalid() -> AppServiceError {
    AppServiceError::invalid_request("This collection or route is unavailable.")
}

fn encode<T: Serialize>(prefix: &str, value: &T) -> AppServiceResult<String> {
    let data = serde_json::to_string(value).map_err(|_| invalid())?;
    if prefix.len() + data.len() > MAX_BYTES {
        return Err(invalid());
    }
    Ok(format!("{prefix}{data}"))
}

pub(super) fn subject(key: &PoolKey) -> AppServiceResult<ProgressionSubject> {
    Ok(match key {
        PoolKey::Decision(_) => return Err(invalid()),
        PoolKey::Spells(tradition) => ProgressionSubject::Requirement {
            key: catalog::spell_key(*tradition)?,
        },
        _ => ProgressionSubject::Pool {
            key: encode(PREFIX, key)?,
        },
    })
}

pub(super) fn key(text: &str) -> AppServiceResult<Option<PoolKey>> {
    if text.len() > MAX_BYTES {
        return Err(invalid());
    }
    if let Some(raw) = text.strip_prefix(PREFIX) {
        let key: PoolKey = serde_json::from_str(raw).map_err(|_| invalid())?;
        if !matches!(subject(&key)?, ProgressionSubject::Pool {key: canonical} if canonical == text)
        {
            return Err(invalid());
        }
        Ok(Some(key))
    } else {
        Ok(catalog::spell_tradition(text).map(PoolKey::Spells))
    }
}

/// Keep a reverse trace separate from the member set of the collection.
/// Sources may be narrowed to the traced member, but the list remains browsable.
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    spells: spells::Filters,
    /// Rank browse is part of the checked source, separate from editable filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graph_rank: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    positive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    general_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exact: Option<levels::Exact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maximum: Option<u8>,
    #[serde(default, skip_serializing_if = "Inputs::empty")]
    inputs: Inputs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<(RecordKey, String)>,
    /// A witness for the effective domain, without a selected provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<(RecordKey, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choice: Option<String>,
}
impl Route {
    fn offer(offer: &PoolOffer) -> AppServiceResult<Self> {
        Ok(Self {
            source: Some((
                offer.provider.clone(),
                encode("", &offer.source.identity())?,
            )),
            ..Self::default()
        })
    }
    fn scope(&self, key: &PoolKey) -> AppServiceResult<Option<String>> {
        if self == &Self::default() {
            return Ok(None);
        }
        encode(SCOPE, &(key, self)).map(Some)
    }
    fn parse(key: &PoolKey, scope: Option<&str>) -> AppServiceResult<Self> {
        let Some(text) = scope else {
            return Ok(Self::default());
        };
        if text.len() > MAX_BYTES {
            return Err(invalid());
        }
        let (bound, route): (PoolKey, Self) =
            serde_json::from_str(text.strip_prefix(SCOPE).ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
        if &bound != key
            || route.scope(key)?.as_deref() != Some(text)
            || route.choice.is_some() && route.source.is_some()
        {
            return Err(invalid());
        }
        Ok(route)
    }
}

fn visit_link(
    reader: &ChoiceProjection<'_>,
    key: &PoolKey,
    route: &Route,
    offer: Option<&PoolOffer>,
    role: ProgressionLinkRole,
    domain: &BTreeSet<RecordKey>,
    qualifications: Vec<String>,
) -> AppServiceResult<ProgressionLinkView> {
    let counted = !matches!(key, PoolKey::Spells(_))
        || offer.is_some_and(|o| o.spell.as_ref().is_some_and(|s| s.is_selection()));
    let count = domain.len();
    let mut link = ProgressionLinkView {
        proposition: None,
        step: offer
            .map(|o| super::steps::collection(key, o, &route.inputs, domain, levels::maximum(o)))
            .transpose()?,
        offer_maximum: offer
            .filter(|_| levels::supported(key))
            .and_then(levels::maximum),
        role,
        subject: subject(key)?,
        title: catalog::title(reader, key)?,
        witness: encode("collection:", &(key, route))?,
        visit_scope: route.scope(key)?,
        option_count: (counted && count > 0).then_some(count),
        qualifications,
    };
    if let Some(spell) = offer.and_then(|o| o.spell.as_ref())
        && let atlas_domain::Advancement::Spell(s) = &spell.advancement
    {
        if route.member.is_some()
            && let Some(view) = link.step.as_mut().and_then(|s| s.spell.as_mut())
        {
            view.offer_scope = Route {
                member: None,
                ..route.clone()
            }
            .scope(key)?;
        }
        let level = s.level.or_else(|| spell.trigger.as_ref()?.level);
        link.title = level.map_or_else(
            || "Browse options".to_owned(),
            |level| format!("Level {level} · Browse options"),
        );
        if let atlas_domain::SpellAdvancementEffect::Rule { rule } = s.effect
            && rule.pool == atlas_domain::SpellPool::CommonOrAccess
        {
            let mut clause = String::from("Choose common spells or others you have access to.");
            if rule.limit == atlas_domain::SpellLimit::FeyGift {
                clause.push_str(
                    " Arcane illusion or mental spells also qualify. Cast them as primal.",
                );
            }
            if let Some(view) = link.step.as_mut().and_then(|s| s.spell.as_mut()) {
                view.access_qualification = Some(clause.clone());
            }
            link.qualifications.push(clause);
        }
    }
    if let Some(slot) = offer.filter(|o| o.separate_slot) {
        levels::label_slot(&mut link, slot);
    }
    Ok(link)
}

fn ancestry_pool(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
    scope: &str,
) -> AppServiceResult<(PoolKey, Route)> {
    let trait_key = reader
        .catalog
        .native_traits
        .get(member)
        .ok_or_else(invalid)?;
    let key = PoolKey::Ancestry(trait_key.clone());
    let binding = Route {
        choice: Some(scope.to_owned()),
        ..Route::default()
    };
    Ok((key, binding))
}

pub(super) fn ancestry_target(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
    scope: &str,
    decision: &atlas_search::BuildRoute,
) -> AppServiceResult<ProgressionLinkView> {
    let (key, route) = ancestry_pool(reader, member, scope)?;
    let mut offer = PoolOffer::permission(decision);
    offer.grant_catalog(reader.catalog.native.get(member).ok_or_else(invalid)?);
    visit_link(
        reader,
        &key,
        &route,
        Some(&offer),
        ProgressionLinkRole::Pool,
        &offer.members,
        vec![],
    )
}

struct Visit<'a> {
    exact: Option<levels::Exact>,
    maximum: Option<u8>,
    ceiling: Option<u8>,
    filtered: Option<BTreeSet<RecordKey>>,
    key: &'a PoolKey,
    collection: &'a PoolMembers,
    route: Route,
    active: Option<&'a PoolOffer>,
    group: Option<&'a PoolOffer>,
    choice: Option<ChoiceScope>,
    return_choice: Option<ProgressionLinkView>,
    qualified: Option<BTreeSet<RecordKey>>,
}
impl<'a> Visit<'a> {
    fn bind(
        reader: &ChoiceProjection<'_>,
        key: &'a PoolKey,
        pools: &'a PoolCatalog,
        scope: Option<&str>,
    ) -> AppServiceResult<Self> {
        let collection = pools.pools.get(key).ok_or_else(invalid)?;
        let mut route = Route::parse(key, scope)?;
        let maximum = route.maximum.take();
        let exact = route.exact.take();
        let mut active = None;
        if let Some((provider, source)) = &route.source {
            for offer in &collection.offers {
                if &offer.provider == provider && encode("", &offer.source.identity())? == *source {
                    if active.is_some() {
                        return Err(invalid());
                    }
                    active = Some(offer);
                }
            }
            if active.is_none() {
                return Err(invalid());
            }
        }
        if active.is_some_and(|o| offers::owner(o) != offers::Owner::Collection) {
            return Err(invalid());
        }
        let group = if let Some((owner, address)) = &route.group {
            if route.source.is_some() || route.choice.is_some() || !route.inputs.empty() {
                return Err(invalid());
            }
            let seed = collection
                .offers
                .iter()
                .find(|o| {
                    o.provider == *owner
                        && encode("", &o.source.identity()).as_ref().ok() == Some(address)
                })
                .ok_or_else(invalid)?;
            if !offers::is_group(collection, key, seed)? {
                return Err(invalid());
            }
            Some(seed)
        } else {
            None
        };
        let qualified = if route.inputs.empty() {
            None
        } else {
            route.inputs.members(reader, active.ok_or_else(invalid)?)?
        };
        let (choice, return_choice) = if let Some(raw) = &route.choice {
            let PoolKey::Ancestry(slug) = key else {
                return Err(invalid());
            };
            let member = reader
                .catalog
                .native_traits
                .iter()
                .find_map(|(key, t)| (t == slug).then_some(key))
                .ok_or_else(invalid)?;
            let (scope, link) = super::paths::forward::pool_choice(reader, raw, member)?;
            (Some(scope), link)
        } else {
            (None, None)
        };
        if let Some(path) = &choice {
            let member = path.member.as_ref().ok_or_else(invalid)?;
            if path.choice != BuildChoice::Ancestry
                || !matches!(key, PoolKey::Ancestry(_))
                || !collection
                    .offers
                    .iter()
                    .any(|o| o.provider == *member && matches!(o.source, PoolSource::Native))
            {
                return Err(invalid());
            }
            let decision = path.active(&reader.catalog)?;
            super::facts::validate_choice(reader, path)?;
            let offer = collection
                .offers
                .iter()
                .find(|o| {
                    o.provider == decision.provider
                        && matches!(&o.source,PoolSource::Decision(d) if *d == decision.decision)
                })
                .ok_or_else(invalid)?;
            active = Some(offer);
        }
        let mut visit = Self {
            exact: None,
            maximum: None,
            ceiling: None,
            filtered: None,
            key,
            collection,
            route,
            active,
            group,
            qualified,
            choice,
            return_choice,
        };
        if let Some(rank) = visit.route.graph_rank {
            visit.bind_rank(reader, rank)?;
        }
        visit.filter(maximum, exact)?;
        visit.spell_filters(reader, None)?;
        if visit.route.general_only {
            if !matches!(key, PoolKey::General) || !visit.can_filter_options() {
                return Err(invalid());
            }
            let general =
                reader.feat_role_keys(atlas_record::progression::feat_slots::Role::General)?;
            visit.filtered = Some(visit.members().intersection(&general).cloned().collect());
        }
        if visit.route.positive {
            if !visit.can_filter_options() {
                return Err(invalid());
            }
            visit.filtered = Some(choices::totals::positive(reader, visit.members())?);
        }
        if visit
            .route
            .member
            .as_ref()
            .is_some_and(|m| !visit.members().contains(m))
        {
            return Err(invalid());
        }
        Ok(visit)
    }
    fn can_filter_options(&self) -> bool {
        levels::supported(self.key) && self.route.inputs.empty()
    }
    fn members(&self) -> &BTreeSet<RecordKey> {
        self.filtered.as_ref().unwrap_or_else(|| self.domain())
    }
    fn domain(&self) -> &BTreeSet<RecordKey> {
        self.qualified.as_ref().unwrap_or_else(|| {
            self.active
                .or(self.group)
                .map_or(&self.collection.members, |o| &o.members)
        })
    }
    fn count(&self) -> Option<usize> {
        let n = self.members().len();
        let descriptive = matches!(self.key, PoolKey::Spells(_))
            && !self
                .active
                .or(self.group)
                .is_some_and(|o| o.spell.as_ref().is_some_and(|s| s.is_selection()));
        (!descriptive && (n > 0 || !self.route.spells.is_empty())).then_some(n)
    }
    fn source(
        &self,
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
    ) -> AppServiceResult<ProgressionLinkView> {
        if self.active.is_some_and(|a| std::ptr::eq(a, offer)) {
            let mut notes = if offers::immediate_pick(offer).is_some() {
                vec!["You can select feats from this ancestry later.".into()]
            } else {
                spells::source_notes(offer, self.route.member.as_ref())
            };
            if let Some(scope) = &self.choice {
                let decision = scope.active(&reader.catalog)?;
                notes.extend(choices::qualifications::qualifications(
                    &reader.catalog,
                    decision,
                    scope.member.as_ref().ok_or_else(invalid)?,
                ));
            }
            let mut link = visit_link(
                reader,
                self.key,
                &self.route,
                Some(offer),
                ProgressionLinkRole::Pool,
                self.domain(),
                notes,
            )?;
            if let Some(scope) = &self.choice {
                link.witness = choices::membership_witness(
                    scope.active(&reader.catalog)?,
                    scope.member.as_ref().ok_or_else(invalid)?,
                )?;
            }
            link.visit_scope = self.address().scope(self.key)?;
            if !self.route.spells.is_empty() {
                link.option_count = Some(self.members().len());
                link.qualifications.push(spells::filter_note(
                    self.members().len(),
                    self.domain().len(),
                ));
            }
            return Ok(link);
        }
        if offers::owner(offer) == offers::Owner::Selector {
            let mut other = super::paths::selector::offer(
                reader,
                &offer.provider,
                Some(self.key),
                self.route.member.as_ref(),
            )?
            .ok_or_else(invalid)?;
            other.role = ProgressionLinkRole::Comparison;
            return Ok(other);
        }
        if let PoolSource::Decision(d) = &offer.source
            && d.choice == Some(BuildChoice::Ancestry)
            && let PoolKey::Ancestry(slug) = self.key
        {
            let member = reader
                .catalog
                .native_traits
                .iter()
                .find_map(|(key, t)| (slug == t).then_some(key))
                .ok_or_else(invalid)?;
            let decision = reader
                .catalog
                .from_provider(&offer.provider)
                .find(|r| &r.decision == d && r.candidates.contains(member))
                .ok_or_else(invalid)?;
            let step = ChoiceScope {
                route: ChoiceScope::discriminator(&reader.catalog, decision),
                choice: BuildChoice::Ancestry,
                provider: Some(offer.provider.clone()),
                fact: None,
                prior: None,
                member: Some(member.clone()),
            };
            let route = Route {
                choice: Some(step.encode()?),
                member: self.route.member.clone(),
                ..Route::default()
            };
            let mut link = visit_link(
                reader,
                self.key,
                &route,
                Some(offer),
                ProgressionLinkRole::Pool,
                &offer.members,
                choices::labels(decision),
            )?;
            link.witness = choices::membership_witness(decision, member)?;
            return Ok(link);
        }
        let route = Route {
            member: self.route.member.clone(),
            ..if offers::owner(offer) == offers::Owner::Capability {
                Route::default()
            } else {
                Route::offer(offer)?
            }
        };
        visit_link(
            reader,
            self.key,
            &route,
            Some(offer),
            ProgressionLinkRole::Pool,
            &offer.members,
            spells::source_notes(offer, self.route.member.as_ref()),
        )
    }
    fn address(&self) -> Route {
        Route {
            exact: self.exact,
            maximum: self.maximum.filter(|v| Some(*v) != self.ceiling),
            ..self.route.clone()
        }
    }
    fn sources(
        &self,
        reader: &ChoiceProjection<'_>,
        offset: usize,
        active_only: bool,
    ) -> AppServiceResult<ProgressionChoiceSourcesView> {
        if let Some(rank) = self.route.graph_rank {
            return self.rank_sources(reader, rank, offset, active_only);
        }
        let entries = self
            .collection
            .offers
            .iter()
            .filter(|o| {
                self.route
                    .member
                    .as_ref()
                    .is_none_or(|m| o.members.contains(m))
            })
            .filter(|o| !active_only || self.active.is_some_and(|a| std::ptr::eq(a, *o)))
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        let slice = entries.iter().skip(offset).take(LIST_PAGE_SIZE);
        let summaries = record_summaries(reader, slice.clone().map(|o| &o.provider))?;
        for offer in slice {
            let provider =
                graph::record_node(reader, summaries.get(&offer.provider).ok_or_else(invalid)?);
            let choice = self.source(reader, offer)?;
            let through = self.through(reader, offer)?;
            let member = if through.is_some() {
                let PoolKey::Ancestry(t) = self.key else {
                    return Err(invalid());
                };
                reader
                    .catalog
                    .native_traits
                    .iter()
                    .find_map(|(k, slug)| (t == slug).then(|| k.to_string()))
            } else {
                None
            };
            rows.push(ProgressionChoiceSourceView {
                member,
                provider,
                via: None,
                through,
                choice,
            });
        }
        let end = offset + rows.len();
        Ok(ProgressionChoiceSourcesView {
            entries: rows,
            next_offset: (end < entries.len()).then_some(end),
        })
    }
    fn chosen_source(
        &self,
        reader: &ChoiceProjection<'_>,
    ) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
        Ok(self
            .sources(reader, 0, true)?
            .entries
            .into_iter()
            .next()
            .map(Box::new))
    }
    fn options(
        &self,
        reader: &ChoiceProjection<'_>,
        offset: usize,
        counts: bool,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        self.ordered_options(reader, self.ordered(), offset, counts)
    }

    fn ordered_options(
        &self,
        reader: &ChoiceProjection<'_>,
        ordered: Vec<RecordKey>,
        offset: usize,
        counts: bool,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        let immediate = self.active.and_then(offers::immediate_pick);
        let keys = ordered
            .into_iter()
            .skip(offset)
            .take(LIST_PAGE_SIZE)
            .collect::<Vec<_>>();
        let mut selection = page::Selection {
            neighbors: keys.clone(),
            ..Default::default()
        };
        let mut witnesses = Vec::with_capacity(keys.len());
        for key in &keys {
            let mut routes = Vec::new();
            for offer in self.collection.offers.iter().filter(|o| match self.active {
                Some(active) => std::ptr::eq(active, *o),
                None => matches!(o.source, PoolSource::Archetype),
            }) {
                let occurrences = self.member_occurrences(offer, key, &mut selection)?;
                routes.extend(occurrences);
            }
            witnesses.push(routes);
        }
        let mut inputs =
            super::qualification::project(reader, witnesses.iter_mut().flatten(), selection)?;
        let mut entries = vec![];
        let shared_notes = self
            .active
            .filter(|_| levels::supported(self.key))
            .map(catalog::notes)
            .unwrap_or_default();
        for (key, mut routes) in keys.iter().zip(witnesses) {
            let owner = self
                .active
                .map(|o| &o.provider)
                .or_else(|| self.choice.as_ref()?.provider.as_ref());
            let requirements = inputs.coverage(key, owner.unwrap_or(key));
            let record = inputs.summaries.get(key).ok_or_else(invalid)?;
            let level = display_level(record);
            let mut qualifications = vec![];
            if let Some(offer) = self.active {
                // On level-filterable pools, selection happens at the feat's
                // level. The provider's grant level only describes the offer.
                if levels::supported(self.key) && !matches!(offer.source, PoolSource::Archetype) {
                    for route in &mut routes {
                        route.route_level = Some(ProgressionRouteLevelView::Printed {});
                        route.notes.retain(|note| !shared_notes.contains(note));
                    }
                }
                if let PoolSource::Decision(d) = &offer.source
                    && d.choice.is_none()
                    && let Some(route) = reader
                        .catalog
                        .from_provider(&offer.provider)
                        .find(|r| r.decision == *d)
                {
                    qualifications.extend(choices::qualifications::qualifications(
                        &reader.catalog,
                        route,
                        key,
                    ));
                }
                if offer.spell.is_some() && offer.conditional_members.contains(key) {
                    qualifications.push(spells::restriction(offer).into());
                }
            }
            if immediate.is_some() && level == Some(1) {
                qualifications.push("Available for the immediate pick.".into());
            }
            let id = encode("member:", &(self.key, key))?;
            entries.push(ProgressionAccessEntryView {
                member_offer: None,
                has_prerequisite_dependents: false,
                id,
                title: record_title(record),
                navigation: navigation(key, reader),
                level,
                requirements,
                actions: vec![],
                option_count: None,
                qualifications,
                routes,
                identity: Some(record_identity(record)),
                context: vec![],
                facts: vec![],
                selector: None,
            });
        }
        let end = offset + entries.len();
        let mut options = ProgressionAccessPageView {
            instructions: if offset == 0 && self.active.is_some_and(|o| o.separate_slot) {
                shared_notes
            } else {
                vec![]
            },
            member_counts_complete: counts,
            step: self.step()?,
            entries,
            next_offset: (end < self.members().len()).then_some(end),
            prompts: inputs.prompts,
        };
        if counts {
            choices::totals::pool_page(reader, &mut options)?;
        }
        if let Some(offer) = self.active {
            self.route
                .inputs
                .downstream(reader, offer, &mut options, counts)?;
            self.bind_actions(&mut options)?;
        }
        if offset == 0 && immediate.is_some() {
            let n = self
                .domain()
                .iter()
                .filter(|k| self.collection.level(k) == Some(1))
                .count();
            options
                .instructions
                .push(format!("Choose one of {n} 1st-level feats now."));
            if matches!(immediate, Some(offers::ImmediatePick::IgnoreLineageLimit)) {
                options
                    .instructions
                    .push("Ignore the lineage limit for this pick.".into());
            }
        }

        Ok(options)
    }
}

pub(super) fn read(
    reader: &ChoiceProjection<'_>,
    key: PoolKey,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    use ProgressionSubjectResult as Result;
    let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
    let visit = Visit::bind(reader, &key, &pools, request.visit_scope.as_deref())?;
    Ok(match request.read {
        ProgressionSubjectRead::SpellPaths { offset, list_order }
            if choices::valid_offset(offset) =>
        {
            let display = if list_order {
                spell_search::Display::List
            } else {
                spell_search::Display::Graph
            };
            spell_search::paths(reader, visit, offset, display)?
        }
        ProgressionSubjectRead::ChoiceOverview { paths_only: true }
            if matches!(key, PoolKey::Spells(_)) =>
        {
            let active = visit.chosen_source(reader)?.ok_or_else(invalid)?;
            let mut node = graph::capability_node(
                &request.key,
                &atlas_domain::Capability::SpellList {
                    tradition: catalog::spell_tradition(&request.key).ok_or_else(invalid)?,
                },
            );
            node.visit_scope.clone_from(&request.visit_scope);
            node.spell_search = None;
            // Limit the downstream spells, but retain the distinct upstream
            // offers that Graph uses to compare providers of this collection.
            let sources = visit.sources(reader, 0, false)?;
            let Result::SpellPaths { options, total, .. } =
                spell_search::paths(reader, visit, 0, spell_search::Display::Count)?
            else {
                return Err(invalid());
            };
            node.option_count = Some(total);
            Result::ChoiceOverview {
                node: Box::new(node),
                active: Some(active),
                sources,
                options: Some(options),
            }
        }
        ProgressionSubjectRead::ChoiceOverview { .. } => {
            let active = visit.chosen_source(reader)?;
            let mut qualifications = vec![];
            if let Some(member) = &visit.route.member {
                let name = record_summaries(reader, [member])?;
                qualifications.push(format!(
                    "Showing sources for {}.",
                    record_title(name.get(member).ok_or_else(invalid)?)
                ));
            }
            let n = visit.members().len();
            if visit.search().is_some() {
                qualifications.push(visit.spell_summary());
            }
            if n == 0 {
                qualifications.push(if visit.collection.members.is_empty() {
                    "This collection has no options in this reference.".into()
                } else if visit.route.positive {
                    "No feats lead to options with these filters.".into()
                } else if visit.route.general_only {
                    "No General feats match these filters.".into()
                } else if !visit.route.spells.is_empty() {
                    "No spells match these filters.".into()
                } else if visit.filtered.is_some() {
                    "No options match this level.".into()
                } else {
                    "No options match this path.".into()
                });
            }
            Result::ChoiceOverview {
                node: Box::new(ProgressionSubjectView {
                    related: vec![],
                    subject: subject(&key)?,
                    visit_scope: request.visit_scope.clone(),
                    label: catalog::title(reader, &key)?,
                    level: None,
                    navigation: None,
                    identity: None,
                    fact: None,
                    facts: vec![],
                    qualifications,
                    spell_search: visit.search(),
                    option_count: visit.count(),
                }),
                active,
                sources: visit.sources(reader, 0, false)?,
                options: Some(visit.options(reader, 0, true)?),
            }
        }
        ProgressionSubjectRead::ChoiceSources { offset } if choices::valid_offset(offset) => {
            Result::ChoiceSources {
                offset,
                page: visit.sources(reader, offset, false)?,
            }
        }
        ProgressionSubjectRead::ChoiceMembers { ref members }
            if visit.active.or(visit.group).is_some() =>
        {
            let mut visit = visit;
            visit.filtered = Some(choices::selected_members(members, visit.domain())?);
            Result::ChoiceMembers {
                members: members.clone(),
                page: visit.options(reader, 0, true)?,
            }
        }
        ProgressionSubjectRead::ChoiceOptions { offset } if choices::valid_offset(offset) => {
            Result::ChoiceOptions {
                offset,
                page: visit.options(reader, offset, true)?,
            }
        }
        _ => return Err(invalid()),
    })
}

pub(super) fn describe(
    reader: &ChoiceProjection<'_>,
    ctx: &mut ProgressionPathContextView,
    scope: Option<&str>,
    edit: Option<&ProgressionInputEdit>,
) -> AppServiceResult<()> {
    match &ctx.target {
        ProgressionSubject::Record { .. } | ProgressionSubject::Choice { .. } => {}
        ProgressionSubject::Pool { key: text } | ProgressionSubject::Requirement { key: text } => {
            let Some(key) = key(text)? else { return Ok(()) };
            let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
            let mut visit = Visit::bind(reader, &key, &pools, scope)?;
            if let Some(change) = edit {
                ctx.visit_scope =
                    if matches!(change.input.as_str(), slots::POSITIVE | slots::GENERAL_ONLY)
                        && visit.can_filter_options()
                    {
                        let mut route = visit.address();
                        if change.input == slots::GENERAL_ONLY {
                            if !matches!(key, PoolKey::General) {
                                return Err(invalid());
                            }
                            route.general_only = slots::toggle(change)?;
                        } else {
                            route.positive = slots::toggle(change)?;
                        }
                        route.member = None;
                        route.scope(&key)?
                    } else {
                        if matches!(key, PoolKey::Spells(_)) {
                            visit.edit_spell(change)?
                        } else {
                            visit.edit_level(change)?
                        }
                    };
                visit = Visit::bind(reader, &key, &pools, ctx.visit_scope.as_deref())?;
            }
            visit.describe_level(reader, ctx)?;
            visit.spell_filters(reader, Some(ctx))?;
            if visit.can_filter_options() {
                slots::filter_controls(
                    &mut ctx.controls,
                    &key,
                    visit.route.general_only,
                    visit.route.positive,
                );
            }
            ctx.collection = !matches!(key, PoolKey::Spells(_))
                || visit
                    .active
                    .is_some_and(|o| o.spell.as_ref().is_some_and(|s| s.is_selection()));
            ctx.option_count = visit.count();
            if matches!(key, PoolKey::Spells(_))
                && let Some(anchor) = &mut ctx.anchor
                && let Some(offer) = visit.active.filter(|o| o.spell.is_some())
            {
                // The card names the destination, not the action that opened it.
                // The step keeps the full source budget and structural domain.
                if visit.route.graph_rank.is_some() {
                    let source = visit.chosen_source(reader)?.ok_or_else(invalid)?.choice;
                    anchor.step = source.step;
                    anchor.qualifications = source.qualifications;
                } else {
                    anchor.qualifications.splice(
                        0..0,
                        spells::source_notes(offer, visit.route.member.as_ref()),
                    );
                }
                anchor.title = catalog::title(reader, &key)?;
                anchor.option_count = ctx.option_count;
            }
            if let PoolKey::Class(owner) = &key
                && visit.active.is_none()
                && visit.group.is_none()
            {
                ctx.exits.push(ProgressionLinkView {
                    title: "Explore scheduled feat choices".into(),
                    subject: ProgressionSubject::Record {
                        record_key: owner.to_string(),
                    },
                    role: ProgressionLinkRole::General,
                    witness: format!("advancement:{owner}"),
                    qualifications: vec![],
                    option_count: None,
                    proposition: None,
                    step: None,
                    offer_maximum: None,
                    visit_scope: None,
                });
            }
            ctx.traced_member = visit.route.member.as_ref().map(ToString::to_string);
            if visit.route.member.as_ref().is_some_and(|member| {
                visit
                    .collection
                    .offers
                    .iter()
                    .any(|o| !o.members.contains(member))
            }) {
                let route = Route {
                    member: None,
                    ..visit.address()
                };
                let mut sources = visit_link(
                    reader,
                    &key,
                    &route,
                    None,
                    ProgressionLinkRole::General,
                    visit.domain(),
                    vec![],
                )?;
                sources.title = "View all sources".into();
                ctx.exits.push(sources);
            }
            if visit.has_other_restrictions() && !matches!(key, PoolKey::Spells(_)) {
                let mut all = visit_link(
                    reader,
                    &key,
                    &Route::default(),
                    None,
                    ProgressionLinkRole::Broader,
                    &visit.collection.members,
                    vec![],
                )?;
                all.title = format!("Browse all {}", all.title);
                ctx.exits.push(all);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn decision_scope(link: &ProgressionLinkView) -> String {
    let scope = link.visit_scope.clone().unwrap();
    match &link.subject {
        ProgressionSubject::Pool { key: text } => {
            let pool = key(text).unwrap().unwrap();
            let route = Route::parse(&pool, Some(&scope)).unwrap();
            assert!(matches!(pool, PoolKey::Ancestry(_)));
            route.choice.unwrap()
        }
        _ => scope,
    }
}

/// Spell lists retain their requirement key, description and editable search.
/// A qualified visit has its own checked source list through ChoiceSources.
pub(super) fn spell_subject(
    reader: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<Option<ProgressionSubjectResult>> {
    if !request
        .visit_scope
        .as_deref()
        .is_some_and(|s| s.starts_with(SCOPE))
    {
        return Ok(None);
    }
    let Some(key @ PoolKey::Spells(_)) = key(&request.key)? else {
        return Err(invalid());
    };
    let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
    let visit = Visit::bind(reader, &key, &pools, request.visit_scope.as_deref())?;
    let mut result = super::workspace::subject_result(reader, request)?;
    match &mut result {
        ProgressionSubjectResult::Overview {
            node,
            incoming,
            outgoing,
            ..
        } => {
            node.visit_scope.clone_from(&request.visit_scope);
            if visit
                .active
                .is_some_and(|o| o.spell.as_ref().is_some_and(|s| s.is_selection()))
            {
                node.spell_search = None;
                node.label = visit
                    .chosen_source(reader)?
                    .ok_or_else(invalid)?
                    .provider
                    .label;
                node.option_count = None;
            }
            **incoming = Default::default();
            **outgoing = Default::default();
        }
        ProgressionSubjectResult::Connections { page, .. } => *page = Default::default(),
        _ => return Err(invalid()),
    }
    Ok(Some(result))
}
