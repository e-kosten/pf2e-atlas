//! Source-independent pools and qualified visits. The URL names an authority,
//! never the current list of results or the row number of a provider.
mod catalog;
mod levels;
pub(in crate::progression) mod spells;
#[cfg(test)]
mod tests;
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
        if matches!(key, PoolKey::Spells(_)) || encode(PREFIX, &key)? != text {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maximum: Option<u8>,
    #[serde(default, skip_serializing_if = "Inputs::empty")]
    inputs: Inputs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<(RecordKey, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choice: Option<String>,
}
#[cfg(test)]
pub(super) fn trace(
    link: &ProgressionLinkView,
    member: &str,
    option_count: Option<usize>,
) -> ProgressionLinkView {
    let pool = key(match &link.subject {
        ProgressionSubject::Pool { key } | ProgressionSubject::Requirement { key } => key,
        _ => panic!(),
    })
    .unwrap()
    .unwrap();
    let route = Route {
        member: Some(RecordKey::parse(member).unwrap()),
        ..Route::default()
    };
    ProgressionLinkView {
        proposition: None,
        step: None,
        visit_scope: route.scope(&pool).unwrap(),
        option_count,
        ..link.clone()
    }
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
    let counted = !matches!(key, PoolKey::Spells(_)) || route.source.is_some();
    let count = domain.len();
    Ok(ProgressionLinkView {
        proposition: None,
        step: offer
            .map(|o| super::steps::collection(key, o, &route.inputs, domain, levels::maximum(o)))
            .transpose()?,
        offer_maximum: offer
            .filter(|_| levels::supported(key))
            .and_then(levels::maximum),
        section: None,
        role,
        subject: subject(key)?,
        title: catalog::title(reader, key)?,
        witness: encode("collection:", &(key, route))?,
        visit_scope: route.scope(key)?,
        option_count: (counted && count > 0).then_some(count),
        qualifications,
    })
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
) -> AppServiceResult<(ProgressionSubject, Option<String>)> {
    let (key, route) = ancestry_pool(reader, member, scope)?;
    Ok((subject(&key)?, route.scope(&key)?))
}

struct Visit<'a> {
    maximum: Option<u8>,
    ceiling: Option<u8>,
    filtered: Option<BTreeSet<RecordKey>>,
    key: &'a PoolKey,
    collection: &'a PoolMembers,
    route: Route,
    active: Option<&'a PoolOffer>,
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
        if let Some(member) = &route.member
            && !collection.members.contains(member)
        {
            return Err(invalid());
        }
        let mut active = None;
        if let Some((provider, source)) = &route.source {
            for offer in &collection.offers {
                if &offer.provider == provider && encode("", &offer.source.identity())? == *source {
                    if active.is_some()
                        || route
                            .member
                            .as_ref()
                            .is_some_and(|k| !offer.members.contains(k))
                    {
                        return Err(invalid());
                    }
                    active = Some(offer);
                }
            }
            if active.is_none() {
                return Err(invalid());
            }
        }
        // An ancestry decision selects a permission. Opening it as a
        // bare source would lose any immediate pick and its full-record exit.
        if active.is_some_and(|o| matches!(&o.source,PoolSource::Decision(d) if d.choice==Some(BuildChoice::Ancestry))) {
            return Err(invalid());
        }
        let mut qualified = if route.inputs.empty() {
            None
        } else {
            route.inputs.members(reader, active.ok_or_else(invalid)?)?
        };
        if let (Some(trace), Some(members)) = (&route.member, &qualified)
            && !members.contains(trace)
        {
            return Err(invalid());
        }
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
            if route
                .member
                .as_ref()
                .is_some_and(|k| !offer.members.contains(k))
            {
                return Err(invalid());
            }
            if offer.members != collection.members {
                qualified = Some(offer.members.clone());
            }
        }
        let mut visit = Self {
            maximum: None,
            ceiling: None,
            filtered: None,
            key,
            collection,
            route,
            active,
            qualified,
            choice,
            return_choice,
        };
        visit.filter(maximum)?;
        Ok(visit)
    }
    fn members(&self) -> &BTreeSet<RecordKey> {
        self.filtered.as_ref().unwrap_or_else(|| self.domain())
    }
    fn domain(&self) -> &BTreeSet<RecordKey> {
        self.qualified
            .as_ref()
            .unwrap_or_else(|| self.active.map_or(&self.collection.members, |o| &o.members))
    }
    fn count(&self) -> Option<usize> {
        let n = self.members().len();
        let descriptive = matches!(self.key, PoolKey::Spells(_))
            && !self
                .active
                .is_some_and(|o| o.spell.as_ref().is_some_and(|s| s.is_selection()));
        (!descriptive && n > 0).then_some(n)
    }
    fn source(
        &self,
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
    ) -> AppServiceResult<ProgressionLinkView> {
        if self.active.is_some_and(|a| std::ptr::eq(a, offer)) {
            let mut link = visit_link(
                reader,
                self.key,
                &self.route,
                Some(offer),
                ProgressionLinkRole::Pool,
                self.domain(),
                spells::source_notes(offer, self.route.member.as_ref()),
            )?;
            // The active visit echoes the restricted page. Keep its
            // occurrence witness and underlying offer count unchanged.
            if self.filtered.is_some() {
                link.visit_scope = Route {
                    maximum: self.maximum,
                    ..self.route.clone()
                }
                .scope(self.key)?;
            }
            return Ok(link);
        }
        let equivalent =
            catalog::unrestricted(self.key, offer) && offer.members == self.collection.members;
        if let Some(active) = &self.choice
            && let PoolSource::Decision(decision) = &offer.source
            && active
                .active(&reader.catalog)
                .is_ok_and(|r| r.provider == offer.provider && &r.decision == decision)
        {
            return Ok(self.chosen_source(reader)?.ok_or_else(invalid)?.choice);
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
        let route = if equivalent && matches!(self.key, PoolKey::Spells(_)) {
            Route {
                member: self.route.member.clone(),
                ..Route::default()
            }
        } else if equivalent
            && self.route.member.is_none()
            && self.active.is_none()
            && self.choice.is_none()
        {
            Route::default()
        } else {
            Route {
                member: self.route.member.clone(),
                ..Route::offer(offer)?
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
    fn sources(
        &self,
        reader: &ChoiceProjection<'_>,
        offset: usize,
        active_only: bool,
    ) -> AppServiceResult<ProgressionChoiceSourcesView> {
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
            rows.push(ProgressionChoiceSourceView {
                provider,
                via: None,
                choice: self.source(reader, offer)?,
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
        if let Some(scope) = &self.choice {
            let route = scope.active(&reader.catalog)?;
            let summary = record_summaries(reader, [&route.provider])?;
            let provider =
                graph::record_node(reader, summary.get(&route.provider).ok_or_else(invalid)?);
            let mut notes = choices::labels(route);
            notes.extend(choices::qualifications::qualifications(
                &reader.catalog,
                route,
                scope.member.as_ref().ok_or_else(invalid)?,
            ));
            if route.decision.mode == atlas_record::progression::decisions::Terms::Cultural {
                let count = self
                    .members()
                    .iter()
                    .filter(|k| self.collection.level(k) == Some(1))
                    .count();
                notes.push(format!("Choose one of {count} 1st-level feats now."));
            }
            let mut choice = visit_link(
                reader,
                self.key,
                &self.route,
                self.active,
                ProgressionLinkRole::Pool,
                self.domain(),
                notes,
            )?;
            choice.witness =
                choices::membership_witness(route, scope.member.as_ref().ok_or_else(invalid)?)?;
            return Ok(Some(Box::new(ProgressionChoiceSourceView {
                provider,
                via: None,
                choice,
            })));
        }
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
        if let Some(offer) = self.active
            && let PoolSource::Decision(decision) = &offer.source
            && let Some(choice) = decision.choice
            && choice != BuildChoice::Ancestry
        {
            let route = reader
                .catalog
                .from_provider(&offer.provider)
                .find(|r| &r.decision == decision)
                .ok_or_else(invalid)?;
            let scope = self
                .route
                .inputs
                .decision
                .clone()
                .unwrap_or_else(|| ChoiceScope {
                    choice,
                    provider: Some(offer.provider.clone()),
                    route: ChoiceScope::discriminator(&reader.catalog, route),
                    prior: None,
                    fact: None,
                    member: None,
                });
            return choices::candidate_page(
                reader,
                self.members(),
                choices::CandidateSource::Shared(route, &scope, &self.route.inputs.answers),
                offset,
                counts,
            );
        }
        let keys = self
            .collection
            .ordered(self.members())
            .into_iter()
            .skip(offset)
            .take(LIST_PAGE_SIZE)
            .collect::<Vec<_>>();
        let mut inputs = page::SelectedPage::load(
            reader,
            page::Selection {
                neighbors: keys.clone(),
                ..Default::default()
            },
            &BTreeSet::new(),
        )?;
        let mut entries = vec![];
        let shared_notes = self
            .active
            .filter(|_| levels::supported(self.key))
            .map(catalog::notes)
            .unwrap_or_default();
        for key in &keys {
            let owner = self
                .active
                .map(|o| &o.provider)
                .or_else(|| self.choice.as_ref()?.provider.as_ref());
            let requirements = inputs.coverage(key, owner.unwrap_or(key));
            let record = inputs.summaries.get(key).ok_or_else(invalid)?;
            let level = display_level(record);
            let mut qualifications = vec![];
            let mut routes = vec![];
            // Level overrides belong to membership of this particular
            // archetype even on the unbound or reverse collection page.
            if self.active.is_none() && matches!(self.key, PoolKey::Archetype(_)) {
                for offer in &self.collection.offers {
                    if matches!(offer.source, PoolSource::Archetype) {
                        routes.extend(catalog::occurrences(offer, key, level)?);
                    }
                }
            }
            if let Some(offer) = self.active {
                routes = catalog::occurrences(offer, key, level)?;
                // On level-filterable pools, selection happens at the feat's
                // level. The provider's grant level only describes the offer.
                if levels::supported(self.key) {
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
                if offer.spell.is_some() {
                    spells::qualify(
                        offer,
                        key,
                        &mut qualifications,
                        &mut routes,
                        reader,
                        &inputs,
                    );
                }
            }
            if let Some(choice) = &self.choice
                && choice.active(&reader.catalog)?.decision.mode
                    == atlas_record::progression::decisions::Terms::Cultural
                && level == Some(1)
            {
                qualifications.push("Available for the immediate pick.".into());
            }
            let id = encode("member:", &(self.key, key))?;
            entries.push(ProgressionAccessEntryView {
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
            instructions: Vec::new(),
            member_counts_complete: counts,
            step: self
                .active
                .map(|o| {
                    super::steps::collection(
                        self.key,
                        o,
                        &self.route.inputs,
                        self.domain(),
                        levels::maximum(o),
                    )
                })
                .transpose()?,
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
    let counts = request.include_option_counts;
    Ok(match request.read {
        ProgressionSubjectRead::ChoiceOverview {} => {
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
            if n == 0 {
                qualifications.push(if visit.collection.members.is_empty() {
                    "This collection has no options in this reference.".into()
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
                    spell_search: None,
                    option_count: visit.count().filter(|_| counts),
                }),
                active,
                sources: visit.sources(reader, 0, false)?,
                options: Some(visit.options(reader, 0, counts)?),
            }
        }
        ProgressionSubjectRead::ChoiceSources { offset } if choices::valid_offset(offset) => {
            Result::ChoiceSources {
                offset,
                page: visit.sources(reader, offset, false)?,
            }
        }
        ProgressionSubjectRead::ChoiceMembers { ref members } if visit.active.is_some() => {
            let mut visit = visit;
            visit.filtered = Some(choices::selected_members(members, visit.domain())?);
            Result::ChoiceMembers {
                members: members.clone(),
                page: visit.options(reader, 0, counts)?,
            }
        }
        ProgressionSubjectRead::ChoiceOptions { offset } if choices::valid_offset(offset) => {
            Result::ChoiceOptions {
                offset,
                page: visit.options(reader, offset, counts)?,
            }
        }
        _ => return Err(invalid()),
    })
}

pub(super) fn describe(
    reader: &ChoiceProjection<'_>,
    ctx: &mut ProgressionPathContextView,
    scope: Option<&str>,
    binding: Option<&choices::RecordBinding>,
    selected: &BTreeSet<PoolKey>,
    edit: Option<&ProgressionInputEdit>,
) -> AppServiceResult<()> {
    match &ctx.target {
        ProgressionSubject::Record { record_key } => {
            let owner = RecordKey::parse(record_key).map_err(|_| invalid())?;
            let pools = reader.progression_pools(&reader.catalog, PoolQuery::Provider(&owner))?;
            let keys = pools
                .from_provider(&owner)
                .map(|(k, _)| k)
                .collect::<BTreeSet<_>>();
            reader
                .pool_titles
                .borrow_mut()
                .extend(catalog::titles(reader, keys)?);
            if binding.is_some_and(choices::RecordBinding::ancestry_only) {
                // A saved record link into an ancestry carries the very same
                // permission as the current link into its feat collection.
                let (key, route) = ancestry_pool(
                    reader,
                    &owner,
                    ctx.visit_scope.as_deref().ok_or_else(invalid)?,
                )?;
                let scope = route.scope(&key)?;
                let domain = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
                let visit = Visit::bind(reader, &key, &domain, scope.as_deref())?;
                let mut link = visit.chosen_source(reader)?.ok_or_else(invalid)?.choice;
                link.section = Some("ancestry_feats".into());
                ctx.pools.push(link);
            } else if binding.is_none_or(choices::RecordBinding::ordinary) {
                for (key, offer) in pools.from_provider(&owner) {
                    // The ordinary spellcasting link already owns access to
                    // a complete list. Only an actual pick needs a shortcut.
                    if offer.spell.as_ref().is_some_and(|s| !s.is_selection())
                        // A separate choice row leads to its own collection.
                        // Only inline decisions need a shortcut here.
                        || matches!(key, PoolKey::Decision(_)) && !selected.contains(key)
                        || matches!(&offer.source, PoolSource::Decision(d) if d.choice == Some(BuildChoice::Ancestry))
                    {
                        continue;
                    }
                    use atlas_domain::AccessSelection;
                    use atlas_record::progression::access::AccessMechanism;
                    let section = match (&offer.source, key) {
                        (PoolSource::Selector { mechanism, .. }, _)
                            if matches!(
                                **mechanism,
                                AccessMechanism::Selectable {
                                    selection: AccessSelection::OwnClassFeat { .. }
                                        | AccessSelection::ApplicableAncestryFeat { .. },
                                    ..
                                }
                            ) && !selected.contains(key) =>
                        {
                            continue;
                        }
                        (PoolSource::Selector { mechanism, .. }, _)
                            if matches!(**mechanism, AccessMechanism::Selectable { .. }) =>
                        {
                            "selectable"
                        }
                        (PoolSource::Selector { .. }, PoolKey::Class(_)) => "multiclass_feats",
                        (PoolSource::Decision(_), _) => "direct_options",
                        (PoolSource::Spell { .. }, _)
                            if offer.spell.as_ref().is_some_and(|s| s.is_immediate()) =>
                        {
                            "direct_options"
                        }
                        (_, PoolKey::Ancestry(_)) => "ancestry_feats",
                        (_, PoolKey::Heritages(_)) => "heritages",
                        (_, PoolKey::Class(_)) => "class_feats",
                        (_, PoolKey::Archetype(_)) => "archetype_feats",
                        _ => "",
                    };
                    let inputs = Inputs::from_offer(reader, offer, binding.map(|b| &b.scope))?;
                    let narrowed = inputs.members(reader, offer)?;
                    let route = Route {
                        inputs,
                        ..Route::offer(offer)?
                    };
                    let mut link = visit_link(
                        reader,
                        key,
                        &route,
                        Some(offer),
                        ProgressionLinkRole::Pool,
                        narrowed.as_ref().unwrap_or(&offer.members),
                        catalog::notes(offer),
                    )?;
                    link.section = (!section.is_empty()).then(|| section.to_owned());
                    if offer.separate_slot {
                        if offer.members.is_empty() {
                            continue;
                        }
                        levels::label_slot(&mut link, offer);
                    }
                    if !ctx.pools.iter().any(|l| l.witness == link.witness) {
                        ctx.pools.push(link);
                    }
                }
            }
        }
        ProgressionSubject::Choice { .. } => {
            if let Some(raw) = scope {
                let s = ChoiceScope::parse(raw)?;
                if s.provider.is_none() {
                    return Ok(());
                }
                let route = s.active(&reader.catalog)?;
                let pools = reader
                    .progression_pools(&reader.catalog, PoolQuery::Provider(&route.provider))?;
                for (key, offer) in pools.from_provider(&route.provider) {
                    if let PoolSource::Decision(decision) = &offer.source
                        && decision == &route.decision
                        && decision.choice != Some(BuildChoice::Ancestry)
                    {
                        let inputs = Inputs::from_offer(reader, offer, Some(&s))?;
                        let narrowed = inputs.members(reader, offer)?;
                        let route = Route {
                            inputs,
                            ..Route::offer(offer)?
                        };
                        let mut link = visit_link(
                            reader,
                            key,
                            &route,
                            Some(offer),
                            ProgressionLinkRole::Pool,
                            narrowed.as_ref().unwrap_or(&offer.members),
                            catalog::notes(offer),
                        )?;
                        link.section = Some("direct_options".into());
                        ctx.pools.push(link);
                    }
                }
            }
        }
        ProgressionSubject::Pool { key: text } | ProgressionSubject::Requirement { key: text } => {
            let Some(key) = key(text)? else { return Ok(()) };
            let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
            let mut visit = Visit::bind(reader, &key, &pools, scope)?;
            if let Some(change) = edit {
                ctx.visit_scope = visit.edit_maximum(change)?;
                visit = Visit::bind(reader, &key, &pools, ctx.visit_scope.as_deref())?;
            }
            visit.describe_level(reader, ctx)?;
            ctx.option_count = visit.count();
            ctx.traced_member = visit.route.member.as_ref().map(ToString::to_string);
            if let Some(link) = visit.return_choice.take() {
                ctx.exits.push(link);
            }
            if let Some(path) = &visit.choice {
                let member = path.member.as_ref().ok_or_else(invalid)?;
                let summary = record_summaries(reader, [member])?;
                let name = record_title(summary.get(member).ok_or_else(invalid)?);
                ctx.exits.push(ProgressionLinkView {
                    proposition: None,
                    step: None,
                    offer_maximum: None,
                    section: None,
                    witness: format!("full:{member}"),
                    role: ProgressionLinkRole::Reference,
                    subject: ProgressionSubject::Record {
                        record_key: member.to_string(),
                    },
                    title: format!("View full {name} progression"),
                    visit_scope: None,
                    option_count: None,
                    qualifications: vec![],
                });
            }
            if visit.has_other_restrictions() {
                let mut all = visit_link(
                    reader,
                    &key,
                    &Route::default(),
                    None,
                    ProgressionLinkRole::Pool,
                    &visit.collection.members,
                    vec![],
                )?;
                all.title = if matches!(key, PoolKey::Spells(_)) {
                    "View full spell list in Progression".into()
                } else {
                    format!("Browse all {}", all.title)
                };
                ctx.exits.push(all);
            }
            if matches!(key, PoolKey::Spells(_)) {
                ctx.pools.push(visit_link(
                    reader,
                    &key,
                    &visit.route,
                    None,
                    ProgressionLinkRole::Pool,
                    visit.domain(),
                    vec![],
                )?);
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
            node.option_count = visit.count().filter(|_| request.include_option_counts);
            **incoming = Default::default();
            **outgoing = Default::default();
        }
        ProgressionSubjectResult::Connections { page, .. } => *page = Default::default(),
        _ => return Err(invalid()),
    }
    Ok(Some(result))
}
