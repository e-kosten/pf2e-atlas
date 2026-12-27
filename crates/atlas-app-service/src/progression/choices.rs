//! Progression navigation keeps decision identity separate from the currently
//! selected provider, traced member and any prerequisite restriction.
use super::{
    AppServiceError, AppServiceResult, AtlasRetrievalService, LIST_PAGE_SIZE, display_level, graph,
    navigation, page, record_identity, record_summaries, record_title,
};
use atlas_app_model::*;
use atlas_domain::{BuildChoice, RecordKey};
use atlas_record::progression::decisions::{Decision, Terms};
use atlas_search::{BuildCatalog, BuildOptions, BuildRoute};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod qualifications;
#[cfg(test)]
mod tests;
pub(super) mod totals;

/// A single generation-checked progression read. Build the membership set once for
/// its pages, including reverse facts and the counts of the displayed rows.
pub(super) struct ChoiceProjection<'a> {
    retrieval: &'a AtlasRetrievalService,
    pub catalog: BuildCatalog,
}
impl<'a> ChoiceProjection<'a> {
    #[cfg(test)]
    pub(super) fn new(retrieval: &'a AtlasRetrievalService) -> AppServiceResult<Self> {
        Ok(Self {
            retrieval,
            catalog: retrieval.build_catalog(None, None, true)?,
        })
    }

    pub(super) fn focused(
        retrieval: &'a AtlasRetrievalService,
        root: Option<&RecordKey>,
        ancestry: bool,
    ) -> AppServiceResult<Self> {
        let keys = root.into_iter().cloned().collect();
        Ok(Self {
            retrieval,
            catalog: retrieval.build_catalog(Some(&keys), root, ancestry)?,
        })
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
    fn discriminator(catalog: &BuildCatalog, route: &BuildRoute) -> Option<Decision> {
        catalog
            .from_provider(&route.provider)
            .filter(|r| r.decision.choice == route.decision.choice)
            .nth(1)
            .map(|_| route.decision.clone())
    }
    fn parse(value: &str) -> AppServiceResult<Self> {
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
        if let Some(deity) = &self.prior {
            if self.choice != BuildChoice::Cause
                || self.fact.is_some()
                || !catalog
                    .from_provider(&r.provider)
                    .any(|d| d.decision.mode == Terms::Champion && d.candidates.contains(deity))
            {
                return false;
            }
            let Some(faith) = catalog.members.get(deity).and_then(|m| m.faith.as_ref()) else {
                return false;
            };
            match catalog
                .members
                .get(member)
                .and_then(|m| m.sanctity.as_deref())
            {
                Some("holy") if !faith.holy => return false,
                Some("unholy") if !faith.unholy => return false,
                _ => {}
            }
        }
        r.candidates.contains(member)
            && self.fact.as_ref().is_none_or(|fact| {
                atlas_search::facts::matches(fact, &r.provider, &r.decision, member, catalog)
            })
    }
    fn routes<'a>(&self, catalog: &'a BuildCatalog) -> Vec<&'a BuildRoute> {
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
fn labels(route: &BuildRoute) -> Vec<String> {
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

fn membership(provider: &RecordKey, choice: Option<BuildChoice>, member: &RecordKey) -> String {
    format!(
        "{}:{}:{}",
        provider,
        choice.map_or("local", BuildChoice::id),
        member
    )
}

fn membership_witness(route: &BuildRoute, member: &RecordKey) -> String {
    super::occurrence::occurrence_id(
        &route.provider.to_string(),
        &member.to_string(),
        &membership(&route.provider, route.decision.choice, member),
    )
}

fn link(
    scope: &ChoiceScope,
    active: Option<&BuildRoute>,
    count: Option<usize>,
) -> AppServiceResult<ProgressionLinkView> {
    Ok(ProgressionLinkView {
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
        let count = counts.then(|| context.candidates(catalog, route).len());
        entries.push(ProgressionChoiceSourceView {
            provider: node(&route.provider)?,
            via: route.decision.via.as_ref().map(node).transpose()?,
            choice: link(&context, Some(route), count)?,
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
            r,
            Some(&scope),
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
            let mut node = ProgressionSubjectView {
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
                    .map(|r| scope.candidates(catalog, r).len()),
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
        ChoiceOptions { offset } if valid_offset(offset) => {
            Ok(ProgressionSubjectResult::ChoiceOptions {
                offset,
                page: options(active.ok_or_else(invalid)?, offset)?,
            })
        }
        _ => Err(invalid()),
    }
}
fn valid_offset(offset: usize) -> bool {
    offset.is_multiple_of(LIST_PAGE_SIZE) && offset <= u32::MAX as usize - LIST_PAGE_SIZE
}

const NO_INITIAL_FEAT: &str =
    "No 1st-level feat lists this option as a prerequisite in the current reference.";

fn candidate_page(
    retrieval: &ChoiceProjection<'_>,
    all: &BTreeSet<RecordKey>,
    route: &BuildRoute,
    scope: Option<&ChoiceScope>,
    offset: usize,
    counts: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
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
    let provider = &route.provider;
    for key in neighbors {
        let route = if route.decision.choice.is_none() {
            catalog
                .from_provider(provider)
                .find(|r| r.decision.choice.is_none() && r.candidates.contains(&key))
                .ok_or_else(invalid)?
        } else {
            route
        };
        let requirements = inputs.coverage(&key, provider);
        let record = inputs.summaries.get(&key).ok_or_else(invalid)?;
        let level = display_level(record);
        let mut qualifications = qualifications::qualifications(catalog, route, &key);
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
        let (visit_scope, branch_scope) = if route.decision.choice == Some(BuildChoice::Ancestry) {
            (None, scope_key)
        } else {
            (scope_key, None)
        };
        let id = membership(provider, route.decision.choice, &key);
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
            super::occurrence::evidence_view(ProgressionRouteEvidenceKind::Selection, &source, None)
        });
        let occurrence = super::occurrence::occurrence(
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
        );
        entries.push(ProgressionAccessEntryView {
            option_count: None,
            visit_scope,
            branch_scope,
            qualifications,
            facts: vec![],
            identity: Some(record_identity(record)),
            id,
            navigation: navigation(&key, retrieval),
            title: record_title(record),
            level,
            has_prerequisite_dependents: inputs
                .projection
                .branches
                .get(&key)
                .is_some_and(|b| b.has_dependents),
            context: vec![],
            requirements,
            routes: vec![occurrence],
            selector: None,
        })
    }
    let end = offset + entries.len();
    let mut page = ProgressionAccessPageView {
        entries,
        next_offset: (end < all.len()).then_some(end),
        prompts: inputs.prompts,
    };
    if counts {
        let mode = if scope.is_none() {
            Terms::Standard
        } else {
            route.decision.mode
        };
        totals::candidates(retrieval, &mut page, mode, route)?;
    }
    if let Some(scope) = scope {
        super::facts::candidates(retrieval, route, scope, &mut page)?;
        if route.decision.mode == Terms::Champion {
            for row in &mut page.entries {
                let member = RecordKey::parse(&row.navigation.record_key).map_err(|_| invalid())?;
                if let Some(link) =
                    augment_cause(catalog, route, &member, &mut row.option_count, counts)?
                {
                    row.facts.push(link)
                }
            }
        }
    }
    super::facts::access(catalog, &mut page.entries)?;
    Ok(page)
}

fn augment_cause(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
    count: &mut Option<usize>,
    counts: bool,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    if route.decision.mode != Terms::Champion {
        return Ok(None);
    }
    let link = causes(catalog, &route.provider, member, counts)?;
    if counts && let Some(n) = link.as_ref().and_then(|l| l.option_count) {
        *count = Some(count.map_or(n, |base| base + 1));
    }
    Ok(link)
}

fn causes(
    catalog: &BuildCatalog,
    provider: &RecordKey,
    member: &RecordKey,
    counts: bool,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    let scope = ChoiceScope {
        route: None,
        provider: Some(provider.clone()),
        member: None,
        prior: Some(member.clone()),
        choice: BuildChoice::Cause,
        fact: None,
    };
    let Ok(route) = scope.active(catalog) else {
        return Ok(None);
    };
    let mut result = link(
        &scope,
        Some(route),
        counts.then(|| scope.candidates(catalog, route).len()),
    )?;
    result.qualifications =
        vec!["Your sanctification determines which causes you can choose.".into()];
    Ok(Some(result))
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

pub(super) struct RecordBinding<'a> {
    scope: ChoiceScope,
    route: &'a BuildRoute,
    membership_only: bool,
}

impl<'a> RecordBinding<'a> {
    pub(super) fn resolve(
        reader: &'a ChoiceProjection<'_>,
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
            route,
            membership_only: restricted(&reader.catalog, member, Some(route.decision.mode)),
        })
    }

    pub(super) fn restrict(&self, graph: &mut graph::Options<'_>) {
        graph.membership_only = self.membership_only;
        graph.ancestry_only = self.scope.choice == BuildChoice::Ancestry;
        graph.input = graph::Input::selected(self.route);
    }
}

pub(super) fn record(
    retrieval: &ChoiceProjection<'_>,
    key: &RecordKey,
    binding: Option<&RecordBinding<'_>>,
    options: &super::PageOptions,
    result: &mut ProgressionResult,
) -> AppServiceResult<()> {
    let catalog = &retrieval.catalog;
    let scope = binding.map(|b| &b.scope);
    let selected = binding.map(|b| b.route);
    let mode = selected.map(|r| r.decision.mode);
    let counts = options.include_option_counts;
    let paths = || -> AppServiceResult<_> {
        let ordinary = retrieval.build_options(&BTreeSet::from([key.clone()]))?;
        Ok(totals::scoped(
            catalog,
            key,
            ordinary.get(key),
            mode,
            selected,
        ))
    };
    let direct = |dest: &totals::Destinations, offset| {
        let route = selected
            .filter(|r| {
                matches!(
                    r.decision.mode,
                    Terms::AdditionalMuse | Terms::AdditionalOrder
                )
            })
            .or_else(|| {
                dest.local
                    .first()
                    .or_else(|| dest.shared.values().flatten().next())
                    .copied()
            })
            .ok_or_else(invalid)?;
        if dest.direct.is_empty() || !valid_offset(offset) {
            return Err(invalid());
        }
        let path = route
            .decision
            .choice
            .filter(|_| &route.provider == key)
            .map(|choice| ChoiceScope::offered(catalog, route, choice));
        candidate_page(
            retrieval,
            &dest.direct,
            route,
            path.as_ref(),
            offset,
            counts,
        )
    };
    let incoming = || -> AppServiceResult<_> {
        // The selected member leads back to its actual decision. A general
        // visit instead lists every decision family that can supply it.
        if let Some(RecordBinding {
            scope: active,
            route,
            ..
        }) = binding
        {
            // Keep the traced member on the reverse visit. Its candidate
            // set still belongs to the active provider, but every alternate
            // provider must actually offer this particular member.
            // The member header already explains the active terms.
            let mut origin = link(
                active,
                None,
                counts.then(|| active.candidates(catalog, route).len()),
            )?;
            origin.witness = membership_witness(route, key);
            return Ok(vec![origin]);
        }
        let mut choices = close_over(catalog, key)?;
        let locals = catalog
            .routes
            .iter()
            .filter(|r| {
                r.decision.choice.is_none()
                    && r.candidates.contains(key)
                    && !(r.decision.mode == Terms::Specialization && r.decision.via.is_none())
            })
            .collect::<Vec<_>>();
        let summaries = record_summaries(retrieval, locals.iter().map(|r| &r.provider))?;
        for route in locals {
            choices.push(ProgressionLinkView {
                witness: membership_witness(route, key),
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
    };
    let ancestry = selected.is_some_and(|r| r.decision.choice == Some(BuildChoice::Ancestry));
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

            if ancestry {
                notes.push(format!(
                    "{} ancestry feats only.",
                    record_title(
                        record_summaries(retrieval, [key])?
                            .get(key)
                            .ok_or_else(invalid)?
                    )
                ));
            }
        }
        Ok(notes)
    };
    let outgoing = || -> AppServiceResult<ProgressionDecisionsView> {
        let mut view = ProgressionDecisionsView {
            qualifications: context()?,
            ..Default::default()
        };
        if ancestry {
            return Ok(view);
        }
        if let Some(route) = selected {
            if matches!(mode, Some(Terms::AdditionalMuse | Terms::AdditionalOrder)) {
                let dest = paths()?;
                if !dest.direct.is_empty() {
                    view.direct_options = Some(direct(&dest, 0)?)
                } else {
                    view.qualifications.push(NO_INITIAL_FEAT.into())
                }
            }
            if route.decision.mode == Terms::Champion
                && let Some(choice) = causes(catalog, &route.provider, key, counts)?
            {
                view.choices.push(choice)
            }
        }
        if !binding.is_some_and(|b| b.membership_only)
            && catalog.from_provider(key).any(|r| !r.candidates.is_empty())
        {
            let dest = paths()?;
            for (&choice, routes) in &dest.shared {
                for &route in routes {
                    let context = ChoiceScope::offered(catalog, route, choice);
                    view.choices.push(link(
                        &context,
                        Some(route),
                        counts.then_some(route.candidates.len()),
                    )?);
                }
            }
            for route in &dest.local {
                view.qualifications.extend(labels(route))
            }
            if dest.local.is_empty() && !dest.direct.is_empty() {
                view.direct_choice = dest.shared.keys().next().map(|c| c.id().to_owned());
            }
            if !dest.direct.is_empty() {
                view.direct_options = Some(direct(&dest, 0)?);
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
            view.direct_choice = decisions.direct_choice;
            view.direct_options = decisions.direct_options;
        }
        ProgressionResult::GraphRoot {
            workspace_header, ..
        } => {
            workspace_header.has_progression |= available(catalog, key);
            workspace_header.qualifications = context()?;
            if counts {
                let n = if ancestry {
                    catalog.native.get(key).map_or(0, BTreeSet::len)
                } else {
                    paths()?.total
                };
                workspace_header.option_count = (n > 0).then_some(n);
                if let Some(route) = selected {
                    augment_cause(
                        catalog,
                        route,
                        key,
                        &mut workspace_header.option_count,
                        counts,
                    )?;
                }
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
                ProgressionPathDirection::Outgoing => outgoing()?,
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
    super::facts::record(retrieval, key, selected.zip(scope), result)
}
