//! Progression navigation keeps decision identity separate from the currently
//! selected provider, traced member and any prerequisite restriction.
use super::collections::RecordOffers;
use super::{
    AppServiceError, AppServiceResult, AtlasRetrievalService, LIST_PAGE_SIZE, display_level, graph,
    navigation, page, record_identity, record_summaries, record_title,
};
use atlas_app_model::*;
use atlas_domain::{BuildChoice, RecordKey};
use atlas_record::progression::decisions::{Decision, Terms};
use atlas_search::PoolQuery;
use atlas_search::{BuildCatalog, BuildOptions, BuildRoute};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub(super) mod qualifications;
#[cfg(test)]
mod tests;
pub(in crate::progression) mod totals;

/// A single generation-checked progression read. Build the membership set once for
/// its pages, including reverse facts and the counts of the displayed rows.
pub(super) struct ChoiceProjection<'a> {
    retrieval: &'a AtlasRetrievalService,
    pub catalog: BuildCatalog,
    pub member_origin: Option<Box<ProgressionChoiceSourceView>>,
    pub skill_choice: Option<super::collections::slots::SkillChoice>,
    pub pool_titles: std::cell::RefCell<BTreeMap<atlas_search::PoolKey, String>>,
    pub answers: super::paths::Answers,
    pub trace: super::paths::Answers,
    pub excluded: BTreeMap<RecordKey, BTreeSet<RecordKey>>,
}
impl<'a> ChoiceProjection<'a> {
    #[cfg(test)]
    pub(super) fn new(retrieval: &'a AtlasRetrievalService) -> AppServiceResult<Self> {
        Ok(Self::with_catalog(
            retrieval,
            retrieval.build_catalog(None, None, true)?,
        ))
    }
    fn with_catalog(retrieval: &'a AtlasRetrievalService, catalog: BuildCatalog) -> Self {
        Self {
            retrieval,
            answers: Default::default(),
            trace: Default::default(),
            excluded: Default::default(),
            pool_titles: Default::default(),
            member_origin: None,
            skill_choice: None,
            catalog,
        }
    }

    pub(super) fn build_options(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<BTreeMap<RecordKey, BuildOptions>> {
        self.options_with_spells(keys, &self.immediate_spell_offers(keys)?)
    }
    fn options_with_spells(
        &self,
        keys: &BTreeSet<RecordKey>,
        spells: &[atlas_search::PoolOffer],
    ) -> AppServiceResult<BTreeMap<RecordKey, BuildOptions>> {
        let mut ordinary = self.retrieval.build_options(keys)?;
        for offer in spells {
            ordinary
                .entry(offer.provider.clone())
                .or_default()
                .elective
                .extend(offer.members.iter().cloned());
        }
        for (owner, excluded) in &self.excluded {
            if let Some(options) = ordinary.get_mut(owner) {
                options
                    .elective
                    .retain(|key| !excluded.contains(key) || options.dependents.contains(key));
            }
        }
        Ok(ordinary)
    }
    pub(super) fn member_count(
        &self,
        key: &RecordKey,
        binding: Option<&RecordBinding>,
    ) -> AppServiceResult<Option<usize>> {
        let spells = self.immediate_spell_offers(&BTreeSet::from([key.clone()]))?;
        let total = self.record_destinations(key, binding, &spells)?.total;
        Ok((total > 0).then_some(total))
    }
    pub(super) fn record_destinations(
        &self,
        key: &RecordKey,
        binding: Option<&RecordBinding>,
        spells: &[atlas_search::PoolOffer],
    ) -> AppServiceResult<totals::Destinations<'_>> {
        let ordinary = self.options_with_spells(&BTreeSet::from([key.clone()]), spells)?;
        Ok(totals::destinations(
            &self.catalog,
            key,
            ordinary.get(key),
            binding.map(|b| &b.route),
        ))
    }
    pub(super) fn focused(
        retrieval: &'a AtlasRetrievalService,
        root: Option<&RecordKey>,
        ancestry: bool,
    ) -> AppServiceResult<Self> {
        let keys = root.into_iter().cloned().collect();
        Ok(Self::with_catalog(
            retrieval,
            retrieval.build_catalog(Some(&keys), root, ancestry)?,
        ))
    }
}
impl std::ops::Deref for ChoiceProjection<'_> {
    type Target = AtlasRetrievalService;
    fn deref(&self) -> &Self::Target {
        self.retrieval
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct ChoiceScope {
    pub choice: BuildChoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Decision>,
    pub provider: Option<RecordKey>,
    pub member: Option<RecordKey>,
    pub fact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior: Option<RecordKey>,
}
fn invalid() -> AppServiceError {
    AppServiceError::invalid_request("This choice or path is unavailable.")
}
impl ChoiceScope {
    pub(super) fn step(
        &self,
        catalog: &BuildCatalog,
        route: &BuildRoute,
        answers: &super::paths::Answers,
    ) -> AppServiceResult<Box<ProgressionStepView>> {
        super::steps::decision(self, route, answers, &self.candidates(catalog, route))
    }

    pub(super) fn encode(&self) -> AppServiceResult<String> {
        serde_json::to_string(self)
            .map(|value| format!("v1:{value}"))
            .map_err(|_| invalid())
    }
    pub(super) fn offered(catalog: &BuildCatalog, route: &BuildRoute, choice: BuildChoice) -> Self {
        Self {
            choice,
            route: Self::discriminator(catalog, route),
            provider: Some(route.provider.clone()),
            prior: None,
            fact: None,
            member: None,
        }
    }

    // Only siblings with the same provider and choice need a discriminator.
    // Bind the reviewed rule inputs, never a row number or a display label.
    pub(super) fn discriminator(catalog: &BuildCatalog, route: &BuildRoute) -> Option<Decision> {
        catalog
            .from_provider(&route.provider)
            .filter(|r| r.decision.choice == route.decision.choice)
            .nth(1)
            .map(|_| route.decision.clone())
    }
    pub(super) fn parse(value: &str) -> AppServiceResult<Self> {
        if value.len() > 4096 {
            return Err(invalid());
        }
        let scope: Self = serde_json::from_str(value.strip_prefix("v1:").ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        if scope.encode()? != value
            || (scope.provider.is_none() && (scope.route.is_some() || scope.prior.is_some()))
        {
            return Err(invalid());
        }
        Ok(scope)
    }
    fn matches(&self, catalog: &BuildCatalog, r: &BuildRoute, member: &RecordKey) -> bool {
        if let Some(deity) = &self.prior
            && (self.choice != BuildChoice::Cause
                || self.fact.is_some()
                || !super::paths::compatible_cause(catalog, &r.provider, deity, member))
        {
            return false;
        }
        r.candidates.contains(member)
            && self.fact.as_ref().is_none_or(|fact| {
                atlas_search::facts::matches(fact, &r.provider, &r.decision, member, catalog)
            })
    }
    pub(super) fn routes<'a>(&self, catalog: &'a BuildCatalog) -> Vec<&'a BuildRoute> {
        if self.fact.as_deref() == Some(atlas_search::facts::INDIVIDUAL)
            && !atlas_search::facts::has_individual_requirement(catalog)
        {
            return vec![];
        }
        catalog
            .routes
            .iter()
            .filter(|route| {
                route.decision.choice == Some(self.choice)
                    && (self.provider.as_ref() == Some(&route.provider)
                        || !catalog.routes.iter().any(|origin| {
                            origin.decision.via.as_ref() == Some(&route.provider)
                                && origin.provider.pack().as_str() == "classes"
                                && origin.decision.choice == Some(self.choice)
                        }))
                    && self.member.as_ref().map_or_else(
                        || {
                            route
                                .candidates
                                .iter()
                                .any(|k| self.matches(catalog, route, k))
                        },
                        |k| self.matches(catalog, route, k),
                    )
            })
            .collect()
    }
    pub(super) fn candidates(
        &self,
        catalog: &BuildCatalog,
        route: &BuildRoute,
    ) -> BTreeSet<RecordKey> {
        route
            .candidates
            .iter()
            .filter(|k| self.matches(catalog, route, k))
            .cloned()
            .collect()
    }
    pub(super) fn active<'a>(&self, catalog: &'a BuildCatalog) -> AppServiceResult<&'a BuildRoute> {
        let mut matches = self.routes(catalog).into_iter().filter(|r| {
            self.provider.as_ref() == Some(&r.provider)
                && self.route == Self::discriminator(catalog, r)
        });
        let active = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some() {
            return Err(invalid());
        }
        Ok(active)
    }
}
pub(super) fn providers(
    retrieval: &ChoiceProjection<'_>,
    scope: &ChoiceScope,
) -> AppServiceResult<Vec<RecordKey>> {
    Ok(scope
        .routes(&retrieval.catalog)
        .into_iter()
        .map(|r| r.provider.clone())
        .collect())
}

pub(super) fn title(choice: BuildChoice) -> String {
    format!(
        "Choose {}",
        match choice {
            BuildChoice::FatalMethod => "a fatal method",
            BuildChoice::Fascination => "a grim fascination",
            BuildChoice::Deity => "a deity",
            BuildChoice::Ancestry => "an ancestry",
            BuildChoice::Muse => "a muse",
            BuildChoice::Order => "a druidic order",
            BuildChoice::Bloodline => "a bloodline",
            BuildChoice::Cause => "a cause",
            BuildChoice::Ikon => "an ikon",
            BuildChoice::Implement => "an implement",
            BuildChoice::Eidolon => "an eidolon",
            BuildChoice::Innovation => "an innovation",
            BuildChoice::Tactics => "tactics",
            BuildChoice::Blessing => "a blessing",
            BuildChoice::Patron => "a patron",
            BuildChoice::Lesson => "a lesson",
            BuildChoice::Instinct => "an instinct",
            BuildChoice::Mystery => "a mystery",
            BuildChoice::Racket => "a racket",
            BuildChoice::ConsciousMind => "a conscious mind",
            BuildChoice::SubconsciousMind => "a subconscious mind",
            BuildChoice::Gate => "a kinetic element",
            BuildChoice::Research => "a research field",
            BuildChoice::Doctrine => "a doctrine",
            BuildChoice::Practice => "an animistic practice",
            BuildChoice::Methodology => "a methodology",
            BuildChoice::Study => "a hybrid study",
            BuildChoice::Way => "a gunslinger’s way",
            BuildChoice::Style => "a style",
            BuildChoice::School => "an arcane school",
            BuildChoice::Thesis => "an arcane thesis",
            BuildChoice::Edge => "a hunter’s edge",
            BuildChoice::Dominion => "a dominion epithet",
            BuildChoice::Root => "a root epithet",
            BuildChoice::Sovereignty => "a sovereignty epithet",
            BuildChoice::ElementalSchool => "an elemental school",
            BuildChoice::SpellcastingArchetype => "a spellcasting archetype",
        }
    )
}
pub(super) fn labels(route: &BuildRoute) -> Vec<String> {
    use Terms::*;
    let text = match route.decision.mode {
        Patron => "Choose a deity or pantheon for this path.",
        Devotion | Champion if route.provider.pack().as_str() == "feats-srd" => {
            "Choose only if you don’t already follow a deity."
        }
        ExistingDeity => {
            "If you already follow a deity, choose a cause compatible with your sanctification. Gain its edicts and anathema only."
        }
        Standard
            if route.decision.choice == Some(BuildChoice::Gate) && route.decision.picks == 1 =>
        {
            "Fork the Path adds a new element and a non-composite impulse of your level or lower. Expand the Portal uses your existing elements instead."
        }
        Another if route.decision.choice == Some(BuildChoice::Gate) => {
            "Choose a second element and an impulse for it. Your kineticist level is half your level for prerequisites."
        }
        Standard if route.decision.choice == Some(BuildChoice::Gate) => {
            "Choose one element for a single gate or two for a dual gate."
        }
        Standard if route.decision.choice == Some(BuildChoice::Cause) => {
            "Choose a cause compatible with your sanctification."
        }

        Reduced if route.decision.choice == Some(BuildChoice::Muse) => {
            "Your muse counts for prerequisites. You don’t gain its starting feat or spell."
        }
        Reduced if route.decision.choice == Some(BuildChoice::Eidolon) => {
            "Use the dedication’s reduced eidolon benefits and action limits."
        }
        Reduced if route.decision.choice == Some(BuildChoice::Innovation) => {
            "Choose your innovation without its modifications or other abilities."
        }
        Reduced if route.decision.choice == Some(BuildChoice::Instinct) => {
            "The instinct counts for prerequisites and its anathema applies. You don’t gain its other abilities."
        }
        Reduced if route.decision.choice == Some(BuildChoice::Patron) => {
            "Use your patron’s tradition. You don’t gain the patron’s other effects."
        }
        Reduced if route.decision.choice == Some(BuildChoice::Order) => {
            "You qualify as a member of the order. You don’t gain its starting feat or spell."
        }
        Reduced => "Only the benefits listed by the dedication apply.",
        Another => "Choose a different option from the ones you already have.",
        AdditionalOrder => {
            "Choose another order. You qualify as a member and choose a 1st-level feat that requires the order. You gain no other order benefits."
        }
        AdditionalMuse => {
            "Choose another muse. Choose a 1st-level feat that requires the muse. You gain no other muse benefits."
        }
        Borrowed => {
            "Choose a different bloodline for its blood magic effect only. You don’t gain its tradition or other benefits."
        }
        Secondary => "Select a second deity within the stated restrictions.",
        Adaptive => "Choose a common Medium humanoid ancestry for your form and ancestry feats.",
        Remnants => "Choose a common or uncommon humanoid ancestry.",
        Cultural => "Choose an ancestry you have access to, then one of its 1st-level feats.",
        Previous => "Choose your previous ancestry for ancestry feat access.",
        Adopted => {
            "Choose a common ancestry or one you have access to. The GM decides whether you lack a required physical feature."
        }
        HigherTactics => "Add two new tactics for which you qualify.",
        ExpandedTactics => {
            "Add two new tactics. Higher tiers require the corresponding class feature or repeat selection."
        }
        SchoolMembership => "Your school counts for prerequisites. You gain no school abilities.",
        Surki => "Choose a surki heritage you don’t already have.",
        Armor => "Choose an initial modification for your armor innovation.",
        Fury => "Gain one 1st-level barbarian feat.",
        InstinctAbility => "With the fury instinct, gain one 1st-level barbarian feat.",
        Monk => "If you already have Qi Spells, you can choose a 1st-level monk feat instead.",
        Kinetic => {
            "Choose a 1st- or 2nd-level kineticist feat. Impulses require your kinetic element."
        }
        AirImpulse | WaterImpulse | FireImpulse | EarthImpulse | MetalImpulse | WoodImpulse => {
            "Choose an impulse for this element within your gate’s level limit."
        }
        TwoTactics => "Choose two tactics from this list.",
        Goblin => {
            "Choose one 1st-level Goblin feat now. You can also select Goblin ancestry feats later."
        }
        Oread => {
            "Choose one 1st-level Oread feat now, ignoring the lineage limit for this pick. You can also select Oread feats later."
        }
        Specialization => "Choose a specialization in the School of Thassilonian Rune Magic.",
        Skill if route.provider.id().as_str() == "c9rhGmKft1BVT4JO" => {
            "Choose a skill feat associated with one of the two skills you increased. You must meet its prerequisites."
        }
        Skill => "Choose a skill feat for which you qualify.",
        Lineage => {
            "Choose a nephilim lineage feat you don’t already have, even if you took a lineage feat at 1st level."
        }
        GoblinHeritage => "Choose a goblin heritage you don’t already have.",
        Synergy => "Choose a 1st- or 2nd-level summoner feat without the tandem trait.",
        Literal => qualifications::local_instruction(&route.provider),
        Officer => "Choose a general feat for which you qualify.",
        Multiclass => {
            "Choose a multiclass dedication for a different class. Ignore its level prerequisite. You must meet all other prerequisites."
        }
        _ => "",
    };
    let mut labels = Vec::new();
    if !text.is_empty() {
        labels.push(text.to_owned())
    }
    if route.decision.picks > 1
        && route.decision.choice.is_some()
        && route.decision.mode != TwoTactics
        && route.decision.choice != Some(BuildChoice::Gate)
    {
        labels.push(format!("Choose {} options.", route.decision.picks));
    }
    labels
}

fn membership(route: &BuildRoute, member: &RecordKey) -> AppServiceResult<String> {
    if let Some(choice) = route.decision.choice {
        Ok(format!("{}:{}:{}", route.provider, choice.id(), member))
    } else {
        serde_json::to_string(&route.decision).map_err(|_| invalid())
    }
}

pub(super) fn membership_witness(
    route: &BuildRoute,
    member: &RecordKey,
) -> AppServiceResult<String> {
    Ok(super::occurrence::occurrence_id(
        &route.provider.to_string(),
        &member.to_string(),
        &membership(route, member)?,
    ))
}

pub(super) fn link(
    scope: &ChoiceScope,
    active: Option<&BuildRoute>,
    count: Option<usize>,
) -> AppServiceResult<ProgressionLinkView> {
    Ok(ProgressionLinkView {
        proposition: None,
        step: None,
        offer_maximum: None,
        witness: format!("decision:{}", scope.choice.id()),
        role: ProgressionLinkRole::Decision,
        subject: ProgressionSubject::Choice {
            key: scope.choice.id().into(),
        },
        title: title(scope.choice),
        qualifications: active
            .map(|r| {
                if scope.prior.is_some() && r.decision.mode == Terms::ExistingDeity {
                    vec!["Choose a compatible cause. Gain its edicts and anathema only.".into()]
                } else {
                    labels(r)
                }
            })
            .unwrap_or_default(),
        option_count: count.filter(|n| *n > 0),
        visit_scope: Some(scope.encode()?),
    })
}

fn source_page(
    retrieval: &ChoiceProjection<'_>,
    scope: &ChoiceScope,
    routes: &[&BuildRoute],
    offset: usize,
    counts: bool,
) -> AppServiceResult<ProgressionChoiceSourcesView> {
    let catalog = &retrieval.catalog;
    let page = routes
        .iter()
        .skip(offset)
        .take(LIST_PAGE_SIZE)
        .copied()
        .collect::<Vec<_>>();
    let summaries = record_summaries(
        retrieval,
        page.iter()
            .flat_map(|r| std::iter::once(&r.provider).chain(r.decision.via.iter())),
    )?;
    let node = |key: &RecordKey| {
        summaries
            .get(key)
            .map(|record| graph::record_node(retrieval, record))
            .ok_or_else(invalid)
    };
    let mut entries = Vec::new();
    for route in page {
        let context = ChoiceScope {
            route: ChoiceScope::discriminator(catalog, route),
            provider: Some(route.provider.clone()),
            ..scope.clone()
        };
        let count = counts
            .then(|| context.candidates(catalog, route).len())
            .filter(|n| *n > 0);
        entries.push(ProgressionChoiceSourceView {
            member: None,
            through: None,
            provider: node(&route.provider)?,
            via: route.decision.via.as_ref().map(node).transpose()?,
            choice: {
                let mut next = link(&context, Some(route), count)?;
                let answers = super::paths::forward::choice_inputs(route, &retrieval.answers);
                let mut step = context.step(catalog, route, &answers)?;
                if let Some(via) = &route.decision.via {
                    let record = summaries.get(via).ok_or_else(invalid)?;
                    step.via = Some(ProgressionRecordView {
                        identity: Some(record_identity(record)),
                        navigation: navigation(via, retrieval),
                        title: record_title(record),
                        level: display_level(record),
                    });
                }
                next.step = Some(step);
                next
            },
        });
    }
    let end = offset + entries.len();
    Ok(ProgressionChoiceSourcesView {
        entries,
        next_offset: (end < routes.len()).then_some(end),
    })
}

pub(super) fn subject(
    retrieval: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    use ProgressionSubjectRead::*;
    let choice = BuildChoice::from_id(&request.key).ok_or_else(invalid)?;
    if !request.include_build_choices {
        return Err(invalid());
    }
    let scope = request
        .visit_scope
        .as_deref()
        .map(ChoiceScope::parse)
        .transpose()?
        .unwrap_or(ChoiceScope {
            route: None,
            prior: None,
            choice,
            provider: None,
            member: None,
            fact: None,
        });
    if scope.choice != choice {
        return Err(invalid());
    }
    super::facts::validate_choice(retrieval, &scope)?;
    let catalog = &retrieval.catalog;
    let routes = scope.routes(catalog);
    if routes.is_empty() {
        return Err(invalid());
    }
    let active = scope
        .provider
        .as_ref()
        .map(|_| scope.active(catalog))
        .transpose()?;
    let counts = request.include_option_counts;
    let options = |r: &BuildRoute, offset| {
        candidate_page(
            retrieval,
            &scope.candidates(catalog, r),
            CandidateSource::Shared(r, &scope, &retrieval.answers),
            offset,
            counts,
        )
    };
    match request.read {
        ChoiceOverview {} => {
            let sources = source_page(retrieval, &scope, &routes, 0, counts)?;
            let mut qualifications = vec![];
            if let Some(deity) = &scope.prior {
                let names = record_summaries(retrieval, [deity])?;
                qualifications.push(format!(
                    "Causes available with {}.",
                    record_title(names.get(deity).ok_or_else(invalid)?)
                ));
            }
            if let Some(member) = &scope.member {
                let summaries = record_summaries(retrieval, [member])?;
                qualifications.push(format!(
                    "Showing paths to {}.",
                    record_title(summaries.get(member).ok_or_else(invalid)?)
                ));
            }
            if active.is_some_and(|route| scope.candidates(catalog, route).is_empty()) {
                qualifications.push("All options are already selected. Change an earlier answer to see alternatives.".into());
            }
            let mut node = ProgressionSubjectView {
                related: vec![],
                spell_search: None,
                subject: ProgressionSubject::Choice {
                    key: choice.id().into(),
                },
                label: title(choice),
                level: None,
                identity: None,
                navigation: None,
                fact: None,
                qualifications,
                visit_scope: request.visit_scope.clone(),
                facts: vec![],
                option_count: active
                    .filter(|_| counts)
                    .map(|r| scope.candidates(catalog, r).len())
                    .filter(|n| *n > 0),
            };
            super::facts::choice(retrieval, &scope, active, &mut node)?;
            let options = active.map(|route| options(route, 0)).transpose()?;
            let active = active
                .map(|route| {
                    source_page(retrieval, &scope, &[route], 0, counts)
                        .map(|mut p| Box::new(p.entries.remove(0)))
                })
                .transpose()?;
            Ok(ProgressionSubjectResult::ChoiceOverview {
                node: Box::new(node),
                sources,
                options,
                active,
            })
        }
        ChoiceSources { offset } if valid_offset(offset) => {
            Ok(ProgressionSubjectResult::ChoiceSources {
                offset,
                page: source_page(retrieval, &scope, &routes, offset, counts)?,
            })
        }
        ChoiceMembers { ref members } => {
            let route = active.ok_or_else(invalid)?;
            let selected = selected_members(members, &scope.candidates(catalog, route))?;
            let page = candidate_page(
                retrieval,
                &selected,
                CandidateSource::Shared(route, &scope, &retrieval.answers),
                0,
                counts,
            )?;
            Ok(ProgressionSubjectResult::ChoiceMembers {
                members: members.clone(),
                page,
            })
        }
        ChoiceOptions { offset } if valid_offset(offset) => {
            Ok(ProgressionSubjectResult::ChoiceOptions {
                offset,
                page: options(active.ok_or_else(invalid)?, offset)?,
            })
        }
        _ => Err(invalid()),
    }
}
/// Recheck only the already drawn members on a new path, before any browse
/// filter. An empty intersection is a valid negative answer.
pub(super) fn selected_members(
    keys: &[String],
    domain: &BTreeSet<RecordKey>,
) -> AppServiceResult<BTreeSet<RecordKey>> {
    if keys.is_empty() || keys.len() > LIST_PAGE_SIZE {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    for raw in keys {
        let key = RecordKey::parse(raw).map_err(|_| invalid())?;
        if key.to_string() != *raw || !seen.insert(key) {
            return Err(invalid());
        }
    }
    seen.retain(|k| domain.contains(k));
    Ok(seen)
}
pub(super) fn valid_offset(offset: usize) -> bool {
    offset.is_multiple_of(LIST_PAGE_SIZE) && offset <= u32::MAX as usize - LIST_PAGE_SIZE
}

const NO_INITIAL_FEAT: &str =
    "No 1st-level feat lists this option as a prerequisite in the current reference.";

/// Only a shared decision issues scoped member links. A local offer
/// can have several witnesses, and a bonus feat uses the incoming selection.
enum CandidateSource<'a> {
    Local(&'a [&'a BuildRoute]),
    Initial(&'a BuildRoute),
    Shared(&'a BuildRoute, &'a ChoiceScope, &'a super::paths::Answers),
}

fn candidate_page(
    retrieval: &ChoiceProjection<'_>,
    all: &BTreeSet<RecordKey>,
    source: CandidateSource<'_>,
    offset: usize,
    counts: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    let binding = match source {
        CandidateSource::Shared(route, scope, answers) => Some((route, scope, answers)),
        _ => None,
    };
    let scope = binding.map(|(_, scope, _)| scope);
    let catalog = &retrieval.catalog;
    let neighbors = catalog
        .ordered(all)
        .into_iter()
        .skip(offset)
        .take(LIST_PAGE_SIZE)
        .collect::<Vec<_>>();
    let selection = page::Selection {
        neighbors: neighbors.clone(),
        ..Default::default()
    };
    let mut inputs = page::SelectedPage::load(retrieval, selection, &BTreeSet::new())?;
    let mut entries = Vec::new();
    for key in neighbors {
        let support = match source {
            CandidateSource::Local(routes) => routes
                .iter()
                .copied()
                .filter(|route| route.candidates.contains(&key))
                .collect::<Vec<_>>(),
            CandidateSource::Initial(route) | CandidateSource::Shared(route, ..) => vec![route],
        };
        let route = *support.first().ok_or_else(invalid)?;
        let provider = &route.provider;
        let requirements = inputs.coverage(&key, provider);
        let record = inputs.summaries.get(&key).ok_or_else(invalid)?;
        let level = display_level(record);
        let mut qualifications = Vec::new();
        for witness in &support {
            for note in qualifications::qualifications(catalog, witness, &key) {
                if !qualifications.contains(&note) {
                    qualifications.push(note);
                }
            }
        }
        if let Some(tier) = catalog.members.get(&key).and_then(|m| m.tactic_tier)
            && tier > 0
        {
            let rank = ["", "Expert", "Master", "Legendary"]
                .get(usize::from(tier))
                .ok_or_else(invalid)?;
            qualifications.push(format!("{rank} tactic"));
        }
        if route.decision.mode == Terms::Cultural
            && let Some(n) = catalog.first_level.get(&key)
        {
            qualifications.push(format!("Choose one of {n} 1st-level feats now."));
        }
        if scope.is_some()
            && matches!(
                route.decision.mode,
                Terms::AdditionalMuse | Terms::AdditionalOrder
            )
        {
            qualifications.push("Choose a 1st-level feat that requires this option.".into());
        }
        if route.decision.choice == Some(BuildChoice::Cause)
            && let Some(s) = catalog
                .members
                .get(&key)
                .and_then(|d| d.sanctity.as_deref())
        {
            qualifications.push(format!("Requires {s} sanctification."));
        }
        let scope_key = scope
            .map(|s| {
                ChoiceScope {
                    member: Some(key.clone()),
                    ..s.clone()
                }
                .encode()
            })
            .transpose()?;
        let routes = support
            .into_iter()
            .map(|route| {
                let id = membership(route, &key)?;
                let evidence = route.decision.positions.iter().map(|position| {
                    let source = atlas_record::source_content::SourceContentLocator {
                        record: route
                            .decision
                            .via
                            .clone()
                            .unwrap_or_else(|| provider.clone()),
                        owners: vec![],
                        field: format!("/system/rules/{position}"),
                    };
                    super::occurrence::evidence_view(
                        ProgressionRouteEvidenceKind::Selection,
                        &source,
                        None,
                    )
                });
                Ok(super::occurrence::occurrence(
                    provider,
                    &key,
                    &id,
                    level,
                    ProgressionAccessMechanismView::BuildChoice {
                        choice: scope.map(|s| s.choice.id().into()),
                        picks: route.decision.picks,
                    },
                    Some(ProgressionRouteLevelView::Printed {}),
                    evidence,
                ))
            })
            .collect::<AppServiceResult<Vec<_>>>()?;
        let id = if let [single] = routes.as_slice() {
            single.id.clone()
        } else {
            serde_json::to_string(&routes.iter().map(|r| &r.id).collect::<Vec<_>>())
                .map_err(|_| invalid())?
        };
        entries.push(ProgressionAccessEntryView {
            member_offer: None,
            has_prerequisite_dependents: false,
            option_count: None,
            actions: scope_key
                .map(|visit_scope| -> AppServiceResult<_> {
                    Ok(ProgressionLinkView {
                        proposition: None,
                        step: None,
                        offer_maximum: None,
                        subject: ProgressionSubject::Record {
                            record_key: key.to_string(),
                        },
                        witness: membership_witness(route, &key)?,
                        title: record_title(record),
                        role: ProgressionLinkRole::Decision,
                        visit_scope: Some(visit_scope),
                        option_count: None,
                        qualifications: vec![],
                    })
                })
                .transpose()?
                .into_iter()
                .collect(),
            qualifications,
            facts: vec![],
            identity: Some(record_identity(record)),
            id,
            navigation: navigation(&key, retrieval),
            title: record_title(record),
            level,
            context: vec![],
            requirements,
            routes,
            selector: None,
        })
    }
    let end = offset + entries.len();
    let mut page = ProgressionAccessPageView {
        instructions: Vec::new(),
        member_counts_complete: counts,
        step: binding
            .map(|(route, scope, answers)| scope.step(catalog, route, answers))
            .transpose()?,
        entries,
        next_offset: (end < all.len()).then_some(end),
        prompts: inputs.prompts,
    };
    if let Some((route, scope, _)) = binding {
        super::facts::candidates(retrieval, route, scope, &mut page)?;
    }
    super::facts::access(catalog, &mut page.entries)?;
    totals::candidates(
        retrieval,
        &mut page,
        binding.map(|(route, ..)| route),
        counts,
    )?;
    for entry in &mut page.entries {
        for action in &mut entry.actions {
            action.option_count = entry.option_count;
            if let Some((route, _, answers)) = binding {
                super::paths::forward::member(answers, route, action)?;
            }
            if scope.is_some_and(|s| s.choice == BuildChoice::Ancestry) {
                let member =
                    RecordKey::parse(&entry.navigation.record_key).map_err(|_| invalid())?;
                let link = super::collections::ancestry_target(
                    retrieval,
                    &member,
                    action.visit_scope.as_deref().ok_or_else(invalid)?,
                    binding.ok_or_else(invalid)?.0,
                )?;
                action.step = link.step;
                action.subject = link.subject;
                action.visit_scope = link.visit_scope;
                action.title = link.title;
                action.role = link.role;
            }
        }
    }
    Ok(page)
}

fn record_sources(
    retrieval: &ChoiceProjection<'_>,
    key: &RecordKey,
    offers: &RecordOffers,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let catalog = &retrieval.catalog;
    let mut choices = close_over(catalog, key)?;
    choices.extend(offers.reverse(retrieval, key)?);
    let locals = catalog
        .routes
        .iter()
        .filter(|r| {
            r.decision.choice.is_none()
                && r.candidates.contains(key)
                && !offers.covers(r)
                && !(r.decision.mode == Terms::Specialization && r.decision.via.is_none())
        })
        .collect::<Vec<_>>();
    let summaries = record_summaries(retrieval, locals.iter().map(|r| &r.provider))?;
    for route in locals {
        choices.push(ProgressionLinkView {
            proposition: None,
            step: None,
            offer_maximum: None,
            witness: membership_witness(route, key)?,
            role: ProgressionLinkRole::Provider,
            subject: ProgressionSubject::Record {
                record_key: route.provider.to_string(),
            },
            title: record_title(summaries.get(&route.provider).ok_or_else(invalid)?),
            qualifications: labels(route)
                .into_iter()
                .chain(qualifications::qualifications(catalog, route, key))
                .collect(),
            option_count: None,
            visit_scope: None,
        });
    }

    Ok(choices)
}

/// Show an exit only when direct entry exposes a different acquisition
/// (including an unbound group of suppliers for this same step).
pub(super) fn more_sources(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
    source: &ProgressionChoiceSourceView,
) -> AppServiceResult<bool> {
    let offers = RecordOffers::load(reader, PoolQuery::Record(member))?;
    let current = source.choice.step.as_ref().ok_or_else(invalid)?;
    Ok(record_sources(reader, member, &offers)?
        .iter()
        .any(|other| {
            other.subject != source.choice.subject
                || other.step.as_ref().is_none_or(|step| {
                    step.provider != current.provider
                        || step.purpose != current.purpose
                        || step.independent && step.offer != current.offer
                })
        }))
}

fn close_over(
    catalog: &BuildCatalog,
    key: &RecordKey,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let families = catalog
        .routes
        .iter()
        .filter(|route| route.candidates.contains(key))
        .filter_map(|route| route.decision.choice)
        .filter(|c| *c != BuildChoice::Ancestry)
        .collect::<BTreeSet<_>>();
    families
        .into_iter()
        .map(|choice| {
            let scope = ChoiceScope {
                route: None,
                prior: None,
                choice,
                provider: None,
                member: Some(key.clone()),
                fact: None,
            };
            link(&scope, None, None)
        })
        .collect()
}
pub(crate) fn available(catalog: &BuildCatalog, key: &RecordKey) -> bool {
    catalog
        .routes
        .iter()
        .any(|r| !r.candidates.is_empty() && (&r.provider == key || r.candidates.contains(key)))
}
/// Which benefits survive this specific selection? The caller still has
/// prerequisite membership. A dedication’s own training and spellcasting
/// stay on the provider, separate from the ordinary member’s awards.
pub(super) fn restricted(catalog: &BuildCatalog, key: &RecordKey, mode: Option<Terms>) -> bool {
    match mode {
        Some(Terms::Reduced) => !catalog
            .members
            .get(key)
            .is_some_and(|m| m.families.contains(&BuildChoice::Ikon)),
        Some(
            Terms::AdditionalOrder
            | Terms::AdditionalMuse
            | Terms::Borrowed
            | Terms::SchoolMembership
            | Terms::ExistingDeity,
        ) => true,
        _ => false,
    }
}

/// Check the incoming offer before applying the selected record's own
/// answers. Its evidence stays fixed while those answers narrow later routes.
pub(super) struct RecordBinding {
    pub scope: ChoiceScope,
    route: BuildRoute,
    membership_only: bool,
}

impl RecordBinding {
    pub(super) fn resolve(
        reader: &ChoiceProjection<'_>,
        member: &RecordKey,
        text: &str,
    ) -> AppServiceResult<Self> {
        let scope = ChoiceScope::parse(text)?;
        if scope.member.as_ref() != Some(member) {
            return Err(invalid());
        }
        super::facts::validate_choice(reader, &scope)?;
        let route = scope.active(&reader.catalog)?;
        Ok(Self {
            scope,
            membership_only: restricted(&reader.catalog, member, Some(route.decision.mode)),
            route: route.clone(),
        })
    }
    pub(super) fn ancestry_only(&self) -> bool {
        self.scope.choice == BuildChoice::Ancestry
    }
    pub(super) fn ordinary(&self) -> bool {
        !self.membership_only && !self.ancestry_only()
    }
    pub(super) fn input(&self) -> Option<super::paths::contributions::Input> {
        super::paths::contributions::Input::selected(&self.route)
    }
    pub(super) fn restrict(&self, graph: &mut graph::Options<'_>) {
        graph.membership_only = self.membership_only;
        graph.ancestry_only = self.ancestry_only();
        graph.input = self.input();
    }
}

pub(super) fn record(
    retrieval: &ChoiceProjection<'_>,
    key: &RecordKey,
    binding: Option<&RecordBinding>,
    options: &super::PageOptions,
    result: &mut ProgressionResult,
) -> AppServiceResult<()> {
    let catalog = &retrieval.catalog;
    let scope = binding.map(|b| &b.scope);
    let selected = binding.map(|b| &b.route);
    let ordinary = binding.is_none_or(RecordBinding::ordinary);
    let mode = selected.map(|r| r.decision.mode);
    let counts = options.include_option_counts;
    let pools = match result {
        ProgressionResult::Overview(_)
        | ProgressionResult::AvailableThrough(_)
        | ProgressionResult::Graph {
            direction: ProgressionPathDirection::Incoming,
            offset: 0,
            scope: None,
            ..
        } if retrieval.member_origin.is_none() && selected.is_none() => {
            Some(RecordOffers::load(retrieval, PoolQuery::Record(key))?)
        }
        ProgressionResult::Overview(_)
        | ProgressionResult::DirectOptions { .. }
        | ProgressionResult::Graph {
            direction: ProgressionPathDirection::Outgoing,
            offset: 0,
            scope: None,
            ..
        } => Some(RecordOffers::load(retrieval, PoolQuery::Provider(key))?),
        _ => None,
    };
    let collections = || pools.as_ref().ok_or_else(invalid);
    let paths = || -> AppServiceResult<_> {
        let mut dest = retrieval.record_destinations(key, binding, &[])?;
        if let Some(offers) = &pools {
            let gate = totals::gate_level(catalog, selected);
            let n = dest.local.len();
            dest.local.retain(|r| !offers.covers(r));
            if dest.local.len() != n {
                dest.direct.retain(|k| {
                    dest.local.iter().any(|r| r.candidates.contains(k))
                        && gate.is_none_or(|max| catalog.level(k).is_some_and(|v| v <= max))
                });
            }
        }
        Ok(dest)
    };
    let instructions = |dest: &totals::Destinations| {
        let mut instructions = Vec::new();
        for rule in dest.local.iter().flat_map(|route| labels(route)) {
            if !instructions.contains(&rule) {
                instructions.push(rule);
            }
        }
        instructions
    };
    let direct = |dest: &totals::Destinations, offset| {
        if !valid_offset(offset) || dest.direct.is_empty() {
            return Err(invalid());
        }
        let ordinary = |keys: &BTreeSet<RecordKey>, start| {
            let source = if let Some(route) = selected.filter(|r| {
                matches!(
                    r.decision.mode,
                    Terms::AdditionalMuse | Terms::AdditionalOrder
                )
            }) {
                CandidateSource::Initial(route)
            } else {
                CandidateSource::Local(&dest.local)
            };
            candidate_page(retrieval, keys, source, start, counts)
        };
        let mut page = ordinary(&dest.direct, offset)?;
        if offset == 0 {
            page.instructions = instructions(dest);
        }
        Ok(page)
    };
    let selection = || -> AppServiceResult<_> {
        let (Some(active), Some(route)) = (scope, selected) else {
            return Ok(retrieval.member_origin.clone());
        };
        let mut source = source_page(retrieval, active, &[route], 0, counts)?
            .entries
            .pop()
            .ok_or_else(invalid)?;
        let mut step = active.step(catalog, route, &retrieval.trace)?;
        step.via = source.choice.step.take().and_then(|s| s.via);
        source.choice.step = Some(step);
        Ok(Some(Box::new(source)))
    };
    let incoming = || -> AppServiceResult<_> {
        // The selected member leads back to its actual decision. A general
        // visit instead lists every decision family that can supply it.
        if let (Some(active), Some(route)) = (scope, selected) {
            // Keep the traced member on the reverse visit. Its candidate
            // set still belongs to the active provider, but every alternate
            // provider must actually offer this particular member.
            let mut origin = link(
                active,
                None,
                counts.then(|| active.candidates(catalog, route).len()),
            )?;
            origin.witness = membership_witness(route, key)?;
            origin.step = Some(active.step(catalog, route, &retrieval.trace)?);
            super::paths::forward::return_to_choice(retrieval, &mut origin)?;
            return Ok(vec![origin]);
        }
        if let Some(origin) = &retrieval.member_origin {
            return Ok(vec![origin.choice.clone()]);
        }
        record_sources(retrieval, key, collections()?)
    };
    let ancestry = binding.is_some_and(RecordBinding::ancestry_only);
    let context = || -> AppServiceResult<Vec<String>> {
        let mut notes = Vec::new();
        if let Some(route) = selected {
            let summaries = record_summaries(retrieval, [&route.provider])?;
            notes.push(format!(
                "Through {}",
                record_title(summaries.get(&route.provider).ok_or_else(invalid)?)
            ));
            if scope.is_some_and(|s| s.prior.is_some())
                && route.decision.mode == Terms::ExistingDeity
            {
                notes.push("Gain this cause’s edicts and anathema only.".into());
            } else {
                notes.extend(labels(route));
            }
        }
        Ok(notes)
    };
    let outgoing = || -> AppServiceResult<ProgressionDecisionsView> {
        let mut view = ProgressionDecisionsView {
            qualifications: context()?,
            ..Default::default()
        };
        if ordinary || ancestry {
            view.choices = collections()?.forward(retrieval, key, binding)?;
            if ordinary {
                view.choices
                    .extend(super::collections::slots::required(retrieval, key)?);
            }
        }
        if ancestry {
            return Ok(view);
        }
        let initial = matches!(mode, Some(Terms::AdditionalMuse | Terms::AdditionalOrder));
        let decisions = ordinary && catalog.from_provider(key).any(|r| !r.candidates.is_empty());
        if initial || decisions || selected.is_some_and(|r| r.decision.mode == Terms::Champion) {
            let dest = paths()?;
            if let Some(choice) = &dest.continuation {
                view.choices.push(choice.link(catalog, counts)?);
            }
            if initial && dest.direct.is_empty() {
                view.qualifications.push(NO_INITIAL_FEAT.into());
            }
            let intermediates = record_summaries(
                retrieval,
                dest.shared
                    .values()
                    .flatten()
                    .filter_map(|route| route.decision.via.as_ref()),
            )?;
            for (&choice, routes) in &dest.shared {
                for &route in routes {
                    let context = ChoiceScope::offered(catalog, route, choice);
                    let mut next = link(
                        &context,
                        Some(route),
                        counts.then_some(route.candidates.len()),
                    )?;
                    let mut step = context.step(
                        catalog,
                        route,
                        &super::paths::forward::choice_inputs(route, &retrieval.answers),
                    )?;
                    if let Some(via) = &route.decision.via {
                        let record = intermediates.get(via).ok_or_else(invalid)?;
                        step.via = Some(ProgressionRecordView {
                            identity: Some(record_identity(record)),
                            navigation: navigation(via, retrieval),
                            title: record_title(record),
                            level: display_level(record),
                        });
                    }
                    next.step = Some(step);
                    super::paths::forward_decision(retrieval, route, &mut next)?;
                    view.choices.push(next);
                }
            }
            if !dest.direct.is_empty() {
                view.direct_options = Some(direct(&dest, 0)?);
            } else {
                // An empty path has no Options section to explain the restriction.
                view.qualifications.extend(instructions(&dest));
            }
        }
        view.facts = super::facts::outcomes(retrieval, key, selected)?;
        Ok(view)
    };
    if ancestry {
        match result {
            ProgressionResult::Family(view) => {
                if let ProgressionFamilyDetails::Ancestry { choices } = &mut view.details {
                    choices.clear();
                }
                view.feat_pools
                    .retain(|pool| matches!(pool.pool, ProgressionFeatGroupPool::Ancestry {}));
            }
            ProgressionResult::Overview(view) => {
                view.prerequisites.clear();
                view.required_by.entries.clear();
                view.required_by.next_offset = None;
                view.access_pools.clear();
                view.ancestry_feat_pools.clear();
                view.pool_preview = None;
            }
            ProgressionResult::Prerequisites { prerequisites }
            | ProgressionResult::GraphRoot { prerequisites, .. } => prerequisites.clear(),
            ProgressionResult::RequiredBy { page } => {
                page.entries.clear();
                page.next_offset = None;
            }
            ProgressionResult::Pool(_) | ProgressionResult::DirectOptions { .. } => {
                return Err(invalid());
            }
            ProgressionResult::FeatGroups { pool, .. }
                if !matches!(pool, ProgressionFeatGroupPool::Ancestry {}) =>
            {
                return Err(invalid());
            }
            _ => {}
        }
    }
    match result {
        ProgressionResult::Family(ProgressionFamilyView {
            details:
                ProgressionFamilyDetails::Class {
                    advancement,
                    explorable_features,
                    ..
                },
            ..
        }) => {
            for feature in advancement
                .features()
                .filter_map(|f| f.grant.navigation.as_ref())
            {
                let k = &feature.record_key;
                if !explorable_features.contains(k)
                    && RecordKey::parse(k).is_ok_and(|key| available(catalog, &key))
                {
                    explorable_features.push(k.clone())
                }
            }
        }
        ProgressionResult::Overview(view) => {
            view.available_through.choices = incoming()?;
            if let Some(header) = &mut view.workspace_header {
                header.selection = selection()?;
            }
            if let Some(header) = &mut view.workspace_header
                && !header.has_progression
                && available(catalog, key)
            {
                header.has_progression = true;
            }
            let decisions = outgoing()?;
            view.choices = decisions.choices;
            view.facts = decisions.facts;
            view.qualifications = decisions.qualifications;
            view.direct_options = decisions.direct_options;
        }
        ProgressionResult::GraphRoot {
            workspace_header, ..
        } => {
            if !workspace_header.has_progression {
                workspace_header.has_progression = available(catalog, key);
            }
            workspace_header.qualifications = context()?;
            workspace_header.selection = selection()?;
            if counts {
                workspace_header.option_count = if let Some(route) = selected.filter(|_| ancestry) {
                    totals::ancestry_count(catalog, key, route)
                } else {
                    retrieval.member_count(key, binding)?
                };
            }
        }
        ProgressionResult::Graph {
            page,
            direction,
            offset: 0,
            scope: None,
            ..
        } => {
            let decisions = match direction {
                ProgressionPathDirection::Incoming => ProgressionDecisionsView {
                    choices: incoming()?,
                    ..Default::default()
                },
                ProgressionPathDirection::Outgoing => {
                    let mut outgoing = outgoing()?;
                    if ordinary && key.pack().as_str() == "classes" {
                        outgoing.scheduled = super::collections::slots::schedule(retrieval, key)?;
                    }
                    outgoing
                }
            };
            if decisions != ProgressionDecisionsView::default() {
                page.decisions = Some(Box::new(decisions));
            }
        }
        ProgressionResult::DirectOptions { offset, page } => *page = direct(&paths()?, *offset)?,
        ProgressionResult::AvailableThrough(view) => view.choices = incoming()?,
        _ => {}
    }
    if counts {
        totals::record(retrieval, result, options.graph.browse_selections)?;
    }
    if let Some(binding) = binding {
        super::paths::contributions::inherit(retrieval, binding, result, counts)?;
    }
    super::facts::record(retrieval, key, selected.zip(scope), result)
}
