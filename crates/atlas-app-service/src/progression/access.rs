#[cfg(test)]
use super::PAGE_SIZE;
use super::{
    display_level, navigation, occurrence,
    page::{Selection, Terms},
    qualification,
};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    ProgressionAccessContextView, ProgressionAccessEntryView, ProgressionAccessEvidenceView,
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView,
    ProgressionAccessPageView, ProgressionAccessPoolKind as Pool, ProgressionAccessPoolView,
    ProgressionFeatGroupPageView, ProgressionFeatGroupPool, ProgressionFeatGroupSelection,
    ProgressionFeatGroupView, ProgressionRequirementCoverage, ProgressionRouteLevelView as Level,
};
use atlas_domain::{CompanionCapability, RecordKey, SourceRecordSummary};
use atlas_record::progression::EntryTest;
use atlas_record::progression::access::AccessMechanism;
use atlas_record::source_content::SourceContentLocator;
use atlas_search::{
    AtlasRetrievalService, ClassFeatSelection, FeatLevelSelection, GetRecordsRequest,
    IndexedFeatAccess, ProgressionAccessKind, ProgressionAward, SourceRelationshipDirection,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn pools(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    options: super::graph::Options<'_>,
) -> AppServiceResult<Vec<ProgressionAccessPoolView>> {
    let catalog = options.choices;
    let mut result = Vec::new();
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(result);
    }
    let grants = retrieval.progression_grant_kinds(&record.key)?;
    if catalog.is_none()
        && record.key.pack().as_str() == "classes"
        && !retrieval.class_feat_pool_levels(&record.key)?.is_empty()
    {
        result.push(pool(
            Pool::ClassFeats,
            "Class feats",
            class_schedule(retrieval, &record.key)?,
        ));
    }
    if !options.membership_only && grants.contains(&ProgressionAccessKind::ScheduledGrant) {
        result.push(pool(Pool::ClassFeatures, "Class features", Vec::new()));
    }
    if catalog.is_none()
        && let Some(group) = retrieval
            .selection_pool_page(&record.key, 0, 1, options.browse_selections, None)?
            .entries
            .first()
    {
        let adopted = matches!(
            &group[0].fact.mechanism,
            AccessMechanism::Selectable {
                selection: atlas_domain::AccessSelection::AdoptedAncestryFeat { .. },
                ..
            }
        );
        let label = if adopted {
            "Ancestry feat access"
        } else {
            "Possible choices"
        };
        let notes = group
            .iter()
            .flat_map(|route| access_notes(&route.fact.mechanism))
            .collect();
        result.push(pool(Pool::Selectable, label, notes));
    }
    let explicit = retrieval.feat_access_from(&record.key)?;
    for (kind, label) in [
        (Pool::ClassChoices, "Class choices"),
        (Pool::ClassArchetypeEntries, "Class archetypes"),
        (Pool::ClassArchetypeDedication, "Required dedication"),
        (Pool::ArchetypeFeats, "Archetype feats"),
    ] {
        if explicit
            .iter()
            .any(|route| pool_kind(&route.fact.mechanism) == kind && !represented(catalog, route))
        {
            result.push(pool(kind, label, Vec::new()));
        }
    }
    if catalog.is_none()
        && let Some(route) = multiclass_pool(&explicit)
        && !retrieval
            .class_feat_pool_page(
                &route.fact.target,
                ClassFeatSelection::Multiclass(route),
                0,
                1,
            )?
            .entries
            .is_empty()
    {
        let mut entry = pool(
            Pool::MulticlassFeats,
            "Multiclass feat options",
            access_notes(&route.fact.mechanism),
        );
        entry.selector = occurrence::indexed_selector(route);
        result.push(entry);
    }
    if !options.membership_only && grants.contains(&ProgressionAccessKind::FixedGrant) {
        let title = super::qualification::spell_class(&record.key)
            .map(|class| format!("{class} class spells"));
        result.push(pool(
            Pool::FixedGrants,
            title.as_deref().unwrap_or("Fixed grants"),
            Vec::new(),
        ));
    }
    Ok(result)
}

fn pool(kind: Pool, label: &str, notes: Vec<String>) -> ProgressionAccessPoolView {
    ProgressionAccessPoolView {
        kind,
        label: label.into(),
        notes,
        selector: None,
    }
}

/// Per-read access projection. Companion discovery uses the ordinary rules
/// even when a route discharges them and the caller omits the full tree.
pub(super) struct Projection<'a> {
    pub retrieval: &'a AtlasRetrievalService,
    include_entry_requirements: bool,
    include_access_dependents: bool,
    pub graph: super::graph::Options<'a>,
    pub capabilities: Option<BTreeSet<CompanionCapability>>,
}

impl<'a> Projection<'a> {
    pub fn new(
        retrieval: &'a AtlasRetrievalService,
        include_entry_requirements: bool,
        options: super::PageOptions,
    ) -> Self {
        Self {
            retrieval,
            include_entry_requirements,
            include_access_dependents: options.include_access_dependents,
            graph: options.graph,
            capabilities: (!options.omit_companion_acquisition).then(BTreeSet::new),
        }
    }

    fn provider_selection<'k>(&self, keys: impl Iterator<Item = &'k RecordKey>) -> Selection {
        let mut selection = Selection::default();
        if self.include_entry_requirements
            || self.include_access_dependents
            || self.capabilities.is_some()
        {
            selection.expandable_neighbors = self.include_access_dependents;
            selection.neighbors = keys.cloned().collect();
        } else {
            selection.named = keys.cloned().collect();
        }
        selection
    }

    fn finish(
        &mut self,
        anchor: &RecordKey,
        key: &RecordKey,
        entry: &mut ProgressionAccessEntryView,
        inputs: &mut super::page::SelectedPage<'_>,
    ) {
        if self.include_access_dependents {
            entry.has_prerequisite_dependents = inputs
                .projection
                .branches
                .get(key)
                .is_some_and(|branch| branch.has_dependents);
        }
        if let Some(capabilities) = &mut self.capabilities {
            super::add_companion_capabilities(inputs.requirements(key), capabilities);
            for route in &entry.routes {
                super::add_route_companion_capabilities(route, capabilities);
            }
        }
        if self.include_entry_requirements {
            entry.requirements = inputs.coverage(key, anchor);
        }
    }

    fn project(
        &mut self,
        anchor: &RecordKey,
        mut page: ProgressionAccessPageView,
        mut selection: Selection,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        let keys = page
            .entries
            .iter()
            .map(|entry| {
                RecordKey::parse(&entry.navigation.record_key)
                    .map_err(super::graph::invalid_artifact)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if self.include_entry_requirements || self.include_access_dependents {
            selection.expandable_neighbors = self.include_access_dependents;
            selection.neighbors.clone_from(&keys);
        }
        let mut inputs = qualification::project(
            self.retrieval,
            page.entries.iter_mut().flat_map(|entry| &mut entry.routes),
            selection,
        )?;
        for (entry, key) in page.entries.iter_mut().zip(&keys) {
            self.finish(anchor, key, entry, &mut inputs);
        }
        page.prompts = inputs.prompts;
        Ok(page)
    }
}

pub(super) fn from_pool(
    projection: &mut Projection<'_>,
    record: &SourceRecordSummary,
    kind: Pool,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    if !retrieval.is_pf2e_record(&record.key) {
        return Err(unavailable());
    }
    if kind == Pool::Selectable {
        let page = retrieval.selection_pool_page(
            &record.key,
            offset,
            limit,
            projection.graph.browse_selections,
            projection.graph.selection,
        )?;
        if projection.graph.selection.is_none() && offset == 0 && page.entries.is_empty() {
            return Err(unavailable());
        }
        return project_groups(
            projection,
            record,
            page.entries,
            kind,
            page.has_more.then_some(offset + limit),
            false,
        );
    }
    if kind == Pool::ClassFeats {
        return class_feat_page(
            projection,
            &record.key,
            ClassFeatSelection::Native,
            offset,
            limit,
        );
    }
    if matches!(kind, Pool::FixedGrants | Pool::ClassFeatures) {
        if projection.graph.membership_only {
            return Err(unavailable());
        }
        let direction = SourceRelationshipDirection::Outgoing;
        let grants = retrieval.checked_progression_grants(&record.key, direction)?;
        let grants = grants.iter().filter(|grant| match kind {
            Pool::FixedGrants => grant.access_kind() == Some(ProgressionAccessKind::FixedGrant),
            Pool::ClassFeatures => {
                grant.access_kind() == Some(ProgressionAccessKind::ScheduledGrant)
            }
            _ => false,
        });
        return grant_page(projection, &record.key, grants, kind, offset, limit);
    }

    let explicit = retrieval.feat_access_from(&record.key)?;
    if kind == Pool::MulticlassFeats {
        let route = multiclass_pool(&explicit).ok_or_else(unavailable)?;
        return class_feat_page(
            projection,
            &route.fact.target,
            ClassFeatSelection::Multiclass(route),
            offset,
            limit,
        );
    }
    let routes = explicit
        .into_iter()
        .filter(|route| {
            pool_kind(&route.fact.mechanism) == kind
                && !represented(projection.graph.choices, route)
        })
        .collect::<Vec<_>>();
    if routes.is_empty() {
        return Err(unavailable());
    }
    forward(projection, record, routes, kind, offset, limit, false)
}

fn represented(catalog: Option<&atlas_search::BuildCatalog>, route: &IndexedFeatAccess) -> bool {
    catalog.is_some()
        && matches!(
            route.fact.mechanism,
            AccessMechanism::ArchetypeFeat { .. }
                | AccessMechanism::Selectable { .. }
                | AccessMechanism::MulticlassPool { .. }
        )
        || matches!(route.fact.mechanism, AccessMechanism::ClassOption { .. })
            && catalog.is_some_and(|catalog| {
                catalog.from_provider(&route.fact.source.record).any(|r| {
                    r.decision.choice.is_some() && r.candidates.contains(&route.fact.target)
                })
            })
}

fn multiclass_pool(explicit: &[IndexedFeatAccess]) -> Option<&IndexedFeatAccess> {
    let mut selectors = explicit
        .iter()
        .filter(|route| matches!(route.fact.mechanism, AccessMechanism::MulticlassPool { .. }));
    let selector = selectors.next()?;
    selectors.next().is_none().then_some(selector)
}

pub(super) fn archetype_offers(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<Vec<IndexedFeatAccess>> {
    if !retrieval.is_pf2e_record(owner) {
        return Ok(Vec::new());
    }
    Ok(retrieval
        .feat_access_from(owner)?
        .into_iter()
        .filter(|route| matches!(route.fact.mechanism, AccessMechanism::ArchetypeFeat { .. }))
        .collect())
}

pub(super) fn archetype_feat_page(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let routes = archetype_offers(retrieval, &owner.key)?
        .into_iter()
        .filter(|route| match selection {
            FeatLevelSelection::Any => true,
            FeatLevelSelection::Level(level) => Some(route.fact.mechanism.level()) == level,
        })
        .collect::<Vec<_>>();
    forward(
        projection,
        owner,
        routes,
        Pool::ArchetypeFeats,
        offset,
        limit,
        true,
    )
}

pub(super) fn native_ancestry_feat_page(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let page = retrieval.native_ancestry_feat_page(&owner.key, selection, offset, limit)?;
    let records = super::record_summaries(retrieval, page.entries.iter().map(|row| &row.neighbor))?;
    let rows = page
        .entries
        .into_iter()
        .map(|row| {
            let record = records.get(&row.neighbor).ok_or_else(unavailable)?;
            let feat = row.feat.as_ref().ok_or_else(unavailable)?;
            let mut result = entry(retrieval, record, feat.level);
            result
                .routes
                .push(occurrence::native_ancestry(feat, &row.heritage, None));
            Ok(result)
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    projection.project(
        &owner.key,
        ProgressionAccessPageView {
            instructions: Vec::new(),
            member_counts_complete: false,
            step: None,
            prompts: Default::default(),
            entries: rows,
            next_offset: page.has_more.then_some(offset + limit),
        },
        Selection {
            summaries: records,
            ..Default::default()
        },
    )
}

pub(super) fn heritage_feat_page(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    access: &atlas_record::progression::AncestryFeatAccess,
    selection: Option<FeatLevelSelection>,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let trait_key = &access.trait_key;
    let page = match selection {
        Some(selection) => {
            retrieval.read_ancestry_feat_pool_level(trait_key, selection, offset, limit)?
        }
        None => retrieval.read_ancestry_feat_pool(trait_key, offset, limit)?,
    };
    let records = super::record_summaries(retrieval, &page.entries)?;
    let entries = page
        .entries
        .iter()
        .map(|key| {
            let record = records.get(key).ok_or_else(unavailable)?;
            let mut row = entry(retrieval, record, display_level(record));
            row.routes.push(occurrence::heritage_feat(
                &owner.key,
                key,
                access,
                display_level(record),
            ));
            Ok(row)
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    projection.project(
        &owner.key,
        ProgressionAccessPageView {
            instructions: Vec::new(),
            member_counts_complete: false,
            step: None,
            prompts: Default::default(),
            entries,
            next_offset: page.has_more.then_some(offset + limit),
        },
        Selection {
            summaries: records,
            ..Default::default()
        },
    )
}

pub(super) fn source_evidence(
    retrieval: &AtlasRetrievalService,
    locator: &SourceContentLocator,
    role: &str,
    occurrence: Option<String>,
) -> ProgressionAccessEvidenceView {
    let mut navigation = crate::definitions::record_navigation(
        locator.record.clone(),
        locator.owners.clone(),
        retrieval.source_fingerprint(),
    );
    if matches!(
        locator.field.as_str(),
        "/system/description/value" | "/text/content"
    ) {
        navigation.field = Some(locator.field.clone());
    }
    ProgressionAccessEvidenceView {
        role: role.into(),
        location: crate::projection::content_location(locator.clone()),
        navigation,
        occurrence,
    }
}

fn pool_kind(mechanism: &AccessMechanism) -> Pool {
    match mechanism {
        AccessMechanism::ArchetypeFeat { .. } => Pool::ArchetypeFeats,
        AccessMechanism::ClassOption { .. } => Pool::ClassChoices,
        AccessMechanism::ClassArchetypeEntry { .. } => Pool::ClassArchetypeEntries,
        AccessMechanism::ClassArchetypeDedication { .. } => Pool::ClassArchetypeDedication,
        AccessMechanism::MulticlassPool { .. } => Pool::MulticlassFeats,
        AccessMechanism::Selectable { .. } => Pool::Selectable,
    }
}

pub(super) fn access_notes(mechanism: &AccessMechanism) -> Vec<String> {
    match mechanism {
        AccessMechanism::ArchetypeFeat { notes, .. }
        | AccessMechanism::ClassArchetypeEntry { notes, .. }
        | AccessMechanism::ClassArchetypeDedication { notes, .. } => notes.clone(),
        AccessMechanism::Selectable {
            selection, pool, ..
        } => {
            use atlas_domain::AccessSelection as Choice;
            use atlas_record::progression::access::selectable::Pool::ImprovedFlexibilityFirst;
            let ordinal = |level| match level {
                1 => "1st".to_owned(),
                2 => "2nd".to_owned(),
                3 => "3rd".to_owned(),
                _ => format!("{level}th"),
            };
            let note = match *selection {
                Choice::GeneralFeat {
                    level,
                    distinct_on_repeat,
                } => {
                    let mut note = format!(
                        "Choose a {}-level general feat you qualify for, including skill feats with the general trait.",
                        ordinal(level)
                    );
                    if distinct_on_repeat {
                        note.push_str(" Choose a different feat each time.");
                    }
                    note
                }
                Choice::OwnClassFeat { level } => format!(
                    "Choose a qualifying {}-level feat for your class. You can wait until later in character creation.",
                    ordinal(level)
                ),
                Choice::ApplicableAncestryFeat { level } => format!(
                    "Choose an applicable {}-level ancestry feat without the lineage trait. Ancestry and heritage requirements still apply.",
                    ordinal(level)
                ),
                Choice::AdoptedAncestryFeat { requires_gm_ruling } => {
                    let mut note = "Choose another common ancestry or one you have access to. You gain access to its feats.".to_owned();
                    if requires_gm_ruling {
                        note.push_str(
                            " The GM decides whether you lack a required physical feature.",
                        );
                    }
                    note
                }
                Choice::ElfHeritage {
                    requires_existing_features,
                } => {
                    let mut note = "Choose an elf heritage of an elven ancestor. Only at 1st level, with no retraining.".to_owned();
                    if requires_existing_features {
                        note.push_str(
                            " The GM adjudicates benefits that rely on features you lack.",
                        );
                    }
                    note
                }
                Choice::MulticlassDedication {
                    level,
                    waive_prior_archetype_lock,
                    waive_attributes_if_aiuvarin,
                } => {
                    let mut note =
                        format!("Choose a {}-level multiclass dedication", ordinal(level));
                    if waive_prior_archetype_lock {
                        note.push_str(
                            " even if your current archetype prevents taking another dedication",
                        );
                    }
                    note.push('.');
                    if waive_attributes_if_aiuvarin {
                        note.push_str(" Only aiuvarins can ignore the selected feat’s attribute modifier prerequisites. Other prerequisites still apply.");
                    }
                    note
                }
                Choice::DailyFighterFeat {
                    pick,
                    maximum_level,
                    may_use_first_pick: _,
                    expires_at_next_daily_preparations,
                } => {
                    let lead = if pick == 2 {
                        "Second daily choice, a"
                    } else if *pool == ImprovedFlexibilityFirst {
                        "First daily choice, a"
                    } else {
                        "During daily preparations, choose a"
                    };
                    let mut note = format!(
                        "{lead} fighter feat of {} level or lower you qualify for and don’t have.",
                        ordinal(maximum_level)
                    );
                    if expires_at_next_daily_preparations {
                        note.push_str(" It lasts until your next daily preparations.");
                    }
                    note
                }
            };
            vec![note]
        }
        AccessMechanism::ClassOption { .. } => Vec::new(),
        AccessMechanism::MulticlassPool { .. } => Vec::new(),
    }
}

fn forward(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    mut routes: Vec<IndexedFeatAccess>,
    kind: Pool,
    offset: usize,
    limit: usize,
    group_by_level: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    routes.sort_by(|a, b| {
        a.fact
            .mechanism
            .level()
            .cmp(&b.fact.mechanism.level())
            .then(a.fact.target.cmp(&b.fact.target))
    });
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for route in routes {
        grouped
            .entry((
                group_by_level.then(|| route.fact.mechanism.level()),
                route.fact.target.clone(),
            ))
            .or_default()
            .push(route);
    }
    let mut ordered = grouped.into_values().collect::<Vec<_>>();
    ordered.sort_by(|a, b| {
        a[0].fact
            .mechanism
            .level()
            .cmp(&b[0].fact.mechanism.level())
            .then(a[0].fact.target.cmp(&b[0].fact.target))
    });
    let next_offset = (offset + limit < ordered.len()).then_some(offset + limit);
    let routes = ordered
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    project_groups(projection, owner, routes, kind, next_offset, group_by_level)
}

fn project_groups(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    routes: Vec<Vec<IndexedFeatAccess>>,
    kind: Pool,
    next_offset: Option<usize>,
    group_by_level: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let mut fields = Vec::new();
    if group_by_level {
        for route in routes.iter().flatten() {
            if let AccessMechanism::ArchetypeFeat { evidence, .. } = &route.fact.mechanism
                && !fields.contains(&evidence.field)
            {
                fields.push(evidence.field.clone());
            }
        }
    }
    let keys = routes
        .iter()
        .map(|group| group[0].fact.target.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if keys.is_empty() {
        return Ok(ProgressionAccessPageView {
            instructions: Vec::new(),
            member_counts_complete: false,
            step: None,
            prompts: Default::default(),
            entries: vec![],
            next_offset,
        });
    }
    let targets = super::record_summaries(retrieval, &keys)?;
    let mut selectors = BTreeMap::new();
    if kind == Pool::ArchetypeFeats {
        for route in retrieval.feat_access_from_keys(&keys)? {
            if matches!(&route.fact.mechanism, AccessMechanism::MulticlassPool { dedication, .. } if dedication == &owner.key)
            {
                selectors
                    .entry(route.fact.source.record.clone())
                    .or_insert(route);
            }
        }
    }
    let mut terms = BTreeMap::new();
    let entries = routes
        .into_iter()
        .map(|group| {
            let route = &group[0];
            let Some(target) = targets.get(&route.fact.target) else {
                return Err(AppServiceError::invalid_request(
                    "Access destination is unavailable.",
                ));
            };
            let level = if kind == Pool::Selectable {
                display_level(target)
            } else {
                Some(route.fact.mechanism.level())
            };
            let mut row = entry(retrieval, target, level);
            row.routes = group
                .iter()
                .map(|route| {
                    let result = occurrence::explicit(route, &target.key, display_level(target))
                        .ok_or_else(unavailable)?;
                    terms.insert(
                        result.id.clone(),
                        Terms::Access(Box::new(route.fact.mechanism.clone())),
                    );
                    Ok(result)
                })
                .collect::<AppServiceResult<_>>()?;
            if let Some(selector) = selectors.get(&target.key) {
                row.selector = occurrence::indexed_selector(selector);
            }
            Ok(row)
        })
        .collect::<AppServiceResult<_>>()?;
    projection.project(
        &owner.key,
        ProgressionAccessPageView {
            instructions: Vec::new(),
            member_counts_complete: false,
            step: None,
            prompts: Default::default(),
            entries,
            next_offset,
        },
        Selection {
            summaries: targets,
            terms,
            offers: fields,
            ..Default::default()
        },
    )
}

fn unavailable() -> AppServiceError {
    AppServiceError::invalid_request("Access pool is unavailable.")
}

pub(super) fn ancestry_routes(
    projection: &mut Projection<'_>,
    target: &SourceRecordSummary,
    offset: usize,
    include_evidence: bool,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let matches = retrieval.read_ancestry_feat_access(&target.key, offset, limit, true)?;
    let mut members = Vec::new();
    for (provider, witnesses) in matches.entries {
        let mut occurrences = Vec::new();
        let mut seen = Vec::new();
        for witness in witnesses {
            let identity = (witness.trait_key.clone(), witness.locator.clone());
            if seen.contains(&identity) {
                continue;
            }
            seen.push(identity);
            let mut route =
                occurrence::heritage_feat(&provider, &target.key, &witness, display_level(target));
            if include_evidence
                && let atlas_app_model::ProgressionAccessMechanismView::AncestryFeat {
                    trait_key,
                    pool,
                } = &mut route.mechanism
            {
                *pool = Some(retrieval.trait_label(trait_key).unwrap_or(trait_key).into());
            }
            occurrences.push(route);
        }
        members.push((provider, occurrences));
    }
    let selection = projection.provider_selection(members.iter().map(|(key, _)| key));
    let mut inputs = qualification::project(
        retrieval,
        members.iter_mut().flat_map(|(_, occurrences)| occurrences),
        Selection {
            omit_route_navigation: !include_evidence,
            ..selection
        },
    )?;
    let mut entries = Vec::with_capacity(members.len());
    for (provider, routes) in members {
        let record = inputs.summaries.get(&provider).ok_or_else(unavailable)?;
        let mut entry = entry(retrieval, record, display_level(record));
        entry.routes = routes;
        projection.finish(&target.key, &provider, &mut entry, &mut inputs);
        entries.push(entry);
    }
    Ok(ProgressionAccessPageView {
        instructions: Vec::new(),
        member_counts_complete: false,
        step: None,
        prompts: inputs.prompts,
        next_offset: matches.has_more.then_some(offset + entries.len()),
        entries,
    })
}

pub(super) fn reverse(
    projection: &mut Projection<'_>,
    record: &SourceRecordSummary,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(ProgressionAccessPageView::default());
    }
    let providers = if projection.graph.choices.is_some() {
        Default::default()
    } else {
        retrieval.class_feat_providers(&record.key)?
    };
    let direction = SourceRelationshipDirection::Incoming;
    let grants = retrieval.checked_progression_grants(&record.key, direction)?;
    let exact = retrieval.feat_access_to(std::slice::from_ref(&record.key))?;
    let feat_level = display_level(record);
    let mut rows = providers
        .native_classes
        .iter()
        .map(|key| AccessRow::new(key, feat_level))
        .collect::<Vec<_>>();
    rows.extend(
        grants
            .iter()
            .map(|grant| AccessRow::grant(grant, direction)),
    );
    for route in exact
        .iter()
        .filter(|route| !represented(projection.graph.choices, route))
        .filter(|route| !matches!(route.fact.mechanism, AccessMechanism::MulticlassPool { .. }))
        .chain(&providers.multiclass)
    {
        rows.push(AccessRow::route(route));
    }
    // Ordered picks can offer the same target twice. Keep all occurrences
    // on a single provider row, including at a page boundary.
    let mut choices = BTreeMap::<_, Vec<_>>::new();
    for route in &providers.selectable {
        choices
            .entry(&route.fact.source.record)
            .or_default()
            .push(route);
    }
    for group in choices.values_mut() {
        group.sort_by_key(|route| &route.occurrence_id);
        rows.push(AccessRow::route(group[0]));
    }
    rows.sort_by(|a, b| {
        (a.level.unwrap_or(u8::MAX), a.record, &a.id).cmp(&(
            b.level.unwrap_or(u8::MAX),
            b.record,
            &b.id,
        ))
    });
    let next_offset = (offset + limit < rows.len()).then_some(offset + limit);
    let rows = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();

    let mut keys = Vec::new();
    let mut needs_options = false;
    for row in &rows {
        keys.push(row.record);
        if let Some(AccessMechanism::MulticlassPool {
            dedication,
            option_tag,
            ..
        }) = row.mechanism()
        {
            keys.push(dedication);
            needs_options |= option_tag.is_some();
        }
    }
    let mut summaries = super::record_summaries(retrieval, keys)?;
    summaries.insert(record.key.clone(), record.clone());
    let mut terms = BTreeMap::new();
    let mut selected = rows
        .into_iter()
        .filter(|row| summaries.contains_key(row.record))
        .map(|row| {
            let occurrence = row
                .occurrence(&record.key, feat_level, direction)
                .ok_or_else(unavailable)?;
            row.add_terms(&occurrence, &mut terms);
            let mut occurrences = vec![occurrence];
            if matches!(row.mechanism(), Some(AccessMechanism::Selectable { .. })) {
                for other in &choices[row.record][1..] {
                    let result = occurrence::explicit(other, &record.key, feat_level)
                        .ok_or_else(unavailable)?;
                    terms.insert(
                        result.id.clone(),
                        Terms::Access(Box::new(other.fact.mechanism.clone())),
                    );
                    occurrences.push(result);
                }
            }
            Ok((row, occurrences))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let keys = selected
        .iter()
        .map(|(row, _)| row.record)
        .collect::<Vec<_>>();
    let mut inputs = qualification::project(
        retrieval,
        selected.iter_mut().flat_map(|(_, occurrences)| occurrences),
        Selection {
            summaries,
            terms,
            ..projection.provider_selection(keys.iter().copied())
        },
    )?;
    let summaries = &inputs.summaries;
    // A class option comes from the offered feat's own prerequisites.
    let mut options = BTreeSet::new();
    if needs_options && let Some(progression) = inputs.projection.records.get(&record.key) {
        use atlas_record::progression::{BuildCondition, EntryCondition, SelectionRequirement};
        for (index, clause) in progression.requirements.iter().enumerate() {
            clause.visit_nodes(index, |expression, _, _, _| {
                if let EntryCondition::Test(EntryTest::BuildCondition {
                    condition:
                        BuildCondition::Selection(SelectionRequirement::ClassOption {
                            selector,
                            option,
                        }),
                    ..
                }) = expression
                {
                    options.insert((option.record_key.clone(), *selector));
                }
            });
        }
    }
    let mut entries = selected
        .into_iter()
        .map(|(row, occurrences)| {
            let owner = &summaries[row.record];
            let mechanism = row.mechanism();
            let mut entry = row.project(retrieval, owner);
            entry.routes = occurrences;
            if let Some(AccessMechanism::MulticlassPool {
                dedication,
                option_tag,
                ..
            }) = mechanism
            {
                if let Some(owner) = summaries.get(dedication) {
                    let mut provider = context(retrieval, owner);
                    provider.role = Some("Dedication".into());
                    entry.context.push(provider);
                }
                if let Some(tag) = option_tag {
                    for (key, selector) in &options {
                        if tag == selector
                            && let Some(summary) = summaries.get(key)
                        {
                            let mut choice = context(retrieval, summary);
                            choice.role = Some(
                                match tag {
                                    atlas_domain::SelectedClassOption::BardMuse => "Muse choice",
                                    _ => "Class choice",
                                }
                                .into(),
                            );
                            entry.context.push(choice);
                        }
                    }
                }
            }
            entry
        })
        .collect::<Vec<_>>();
    for (entry, key) in entries.iter_mut().zip(keys) {
        projection.finish(&record.key, key, entry, &mut inputs);
    }
    Ok(ProgressionAccessPageView {
        instructions: Vec::new(),
        member_counts_complete: false,
        step: None,
        prompts: inputs.prompts,
        entries,
        next_offset,
    })
}

#[derive(Clone)]
struct AccessRow<'a> {
    record: &'a RecordKey,
    id: String,
    level: Option<u8>,
    source: Source<'a>,
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Class,
    Explicit(&'a IndexedFeatAccess),
    Grant(&'a ProgressionAward),
}

impl<'a> AccessRow<'a> {
    fn new(record: &'a RecordKey, level: Option<u8>) -> Self {
        Self {
            record,
            id: format!("{record}:{level:?}"),
            level,
            source: Source::Class,
        }
    }

    fn route(route: &'a IndexedFeatAccess) -> Self {
        let mechanism = &route.fact.mechanism;
        Self {
            record: &route.fact.source.record,
            id: route.occurrence_id.clone(),
            level: (!matches!(mechanism, AccessMechanism::MulticlassPool { .. }))
                .then(|| mechanism.level()),
            source: Source::Explicit(route),
        }
    }

    fn mechanism(&self) -> Option<&'a AccessMechanism> {
        match self.source {
            Source::Explicit(route) => Some(&route.fact.mechanism),
            _ => None,
        }
    }

    fn add_terms(
        &self,
        occurrence: &ProgressionAccessOccurrenceView,
        terms: &mut BTreeMap<String, Terms>,
    ) {
        let term = match self.source {
            Source::Class => return,
            Source::Explicit(route) => Terms::Access(Box::new(route.fact.mechanism.clone())),
            Source::Grant(grant) => Terms::Award(Box::new(grant.award.clone())),
        };
        terms.insert(occurrence.id.clone(), term);
    }

    fn grant(grant: &'a ProgressionAward, direction: SourceRelationshipDirection) -> Self {
        Self {
            record: grant.neighbor(direction),
            id: grant.public_id(),
            level: grant.award.timing.earliest_level,
            source: Source::Grant(grant),
        }
    }

    fn occurrence(
        &self,
        anchor: &RecordKey,
        printed_level: Option<u8>,
        direction: SourceRelationshipDirection,
    ) -> Option<ProgressionAccessOccurrenceView> {
        if let Source::Explicit(route) = self.source {
            return occurrence::explicit(route, anchor, printed_level);
        }
        if let Source::Grant(grant) = self.source {
            let witness = self.id.as_str();
            let (mechanism, route_level, mut evidence) = occurrence::indexed_facts(
                grant.access_kind()?,
                None,
                Some(&grant.evidence()),
                &grant.award.receipt.target,
                grant.award.timing.earliest_level,
                None,
                witness,
            )?;
            if grant.award.receipt.spell.is_some() {
                let field = atlas_record::progression::access::description();
                if grant.award.receipt.field == field {
                    if let Some(proof) = evidence.first_mut() {
                        proof.occurrence.clone_from(&grant.award.receipt.occurrence);
                    }
                } else if grant.award.proof.supporting.iter().any(|f| f == field) {
                    evidence.push(occurrence::evidence_view(
                        atlas_app_model::ProgressionRouteEvidenceKind::Grant,
                        &SourceContentLocator {
                            record: grant.owner.clone(),
                            field: field.into(),
                            owners: vec![],
                        },
                        grant.award.receipt.occurrence.as_deref(),
                    ));
                }
            }
            return Some(occurrence::occurrence(
                &grant.owner,
                &grant.award.receipt.target,
                witness,
                printed_level,
                mechanism,
                route_level,
                evidence,
            ));
        }
        let (provider, target) = match direction {
            SourceRelationshipDirection::Incoming => (self.record, anchor),
            SourceRelationshipDirection::Outgoing => (anchor, self.record),
        };
        Some(occurrence::occurrence(
            provider,
            target,
            "class",
            printed_level,
            Mechanism::ClassFeat {},
            Some(Level::Printed {}),
            [],
        ))
    }

    fn project(
        self,
        retrieval: &AtlasRetrievalService,
        record: &SourceRecordSummary,
    ) -> ProgressionAccessEntryView {
        let context = context(retrieval, record);
        ProgressionAccessEntryView {
            member_offer: None,
            has_prerequisite_dependents: false,
            actions: vec![],
            option_count: None,
            qualifications: Vec::new(),
            facts: Vec::new(),
            identity: Some(super::record_identity(record)),
            id: self.id,
            navigation: context.navigation,
            title: context.title,
            level: display_level(record),
            context: Vec::new(),
            requirements: ProgressionRequirementCoverage::Omitted,
            routes: Vec::new(),
            selector: None,
        }
    }
}

fn grant_page<'a>(
    projection: &mut Projection<'_>,
    owner: &RecordKey,
    grants: impl Iterator<Item = &'a ProgressionAward>,
    kind: Pool,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let direction = SourceRelationshipDirection::Outgoing;
    // A schedule can name a target several times in one slot. Group by
    // destination and level before paging, retaining every declaration.
    let mut rows = grants
        .map(|grant| AccessRow::grant(grant, direction))
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Err(unavailable());
    }
    rows.sort_by(|a, b| {
        (a.level.unwrap_or(u8::MAX), a.record, &a.id).cmp(&(
            b.level.unwrap_or(u8::MAX),
            b.record,
            &b.id,
        ))
    });
    let groups = rows
        .chunk_by(|a, b| kind == Pool::ClassFeatures && a.record == b.record && a.level == b.level)
        .skip(offset)
        .take(limit + 1)
        .collect::<Vec<_>>();
    let next_offset = (groups.len() > limit).then_some(offset + limit);
    let groups = &groups[..limit.min(groups.len())];
    let records = super::record_summaries(retrieval, groups.iter().map(|group| group[0].record))?;
    let mut terms = BTreeMap::new();
    let entries = groups
        .iter()
        .map(|group| {
            let record = records.get(group[0].record).ok_or_else(unavailable)?;
            let mut entry = group[0].clone().project(retrieval, record);
            for row in *group {
                let occurrence = row
                    .occurrence(&record.key, display_level(record), direction)
                    .ok_or_else(unavailable)?;
                row.add_terms(&occurrence, &mut terms);
                entry.routes.push(occurrence);
            }
            Ok(entry)
        })
        .collect::<AppServiceResult<_>>()?;
    projection.project(
        owner,
        ProgressionAccessPageView {
            instructions: Vec::new(),
            member_counts_complete: false,
            step: None,
            prompts: Default::default(),
            entries,
            next_offset,
        },
        Selection {
            summaries: records,
            terms,
            ..Default::default()
        },
    )
}

pub(super) fn class_list_feat_page(
    projection: &mut Projection<'_>,
    record: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    class_feat_page(
        projection,
        &record.key,
        ClassFeatSelection::List(selection),
        offset,
        limit,
    )
}

pub(super) fn feat_groups(
    projection: &mut Projection<'_>,
    owner: &SourceRecordSummary,
    pool: ProgressionFeatGroupPool,
    selection: ProgressionFeatGroupSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionFeatGroupPageView> {
    let retrieval = projection.retrieval;
    if !retrieval.is_pf2e_record(&owner.key) {
        return Err(unavailable());
    }
    let source_type = owner.source_type.as_value().map(String::as_str);
    let valid_family = match &pool {
        ProgressionFeatGroupPool::Class {} => source_type == Some("class"),
        ProgressionFeatGroupPool::Ancestry {} => source_type == Some("ancestry"),
        ProgressionFeatGroupPool::Archetype {} => super::directory::is_archetype(owner),
        ProgressionFeatGroupPool::Heritage { .. } => source_type == Some("heritage"),
    };
    if !valid_family {
        return Err(unavailable());
    }
    let selection = match selection {
        ProgressionFeatGroupSelection::Any {} => FeatLevelSelection::Any,
        ProgressionFeatGroupSelection::Level { level } => FeatLevelSelection::Level(Some(level)),
        ProgressionFeatGroupSelection::Unlisted {} => FeatLevelSelection::Level(None),
    };
    let page = match pool {
        ProgressionFeatGroupPool::Class {} => {
            class_list_feat_page(projection, owner, selection, offset, limit)?
        }
        ProgressionFeatGroupPool::Ancestry {} => {
            native_ancestry_feat_page(projection, owner, selection, offset, limit)?
        }
        ProgressionFeatGroupPool::Archetype {} => {
            archetype_feat_page(projection, owner, selection, offset, limit)?
        }
        ProgressionFeatGroupPool::Heritage { trait_key } => {
            let access = super::verify_heritage_feat_pool(retrieval, owner, &trait_key)?;
            heritage_feat_page(projection, owner, &access, Some(selection), offset, limit)?
        }
    };
    let mut groups: Vec<ProgressionFeatGroupView> = Vec::new();
    for entry in page.entries {
        // Every route in a grouped row has the same offering level.
        let level = entry.routes.first().ok_or_else(unavailable)?.level();
        if let Some(group) = groups.last_mut().filter(|group| group.level == level) {
            group.entries.push(entry);
        } else {
            groups.push(ProgressionFeatGroupView {
                level,
                entries: vec![entry],
            });
        }
    }
    Ok(ProgressionFeatGroupPageView {
        groups,
        next_offset: page.next_offset,
    })
}

fn class_feat_page(
    projection: &mut Projection<'_>,
    class: &RecordKey,
    selection: ClassFeatSelection<'_>,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let retrieval = projection.retrieval;
    let page = retrieval.class_feat_pool_page(class, selection, offset, limit)?;
    if offset == 0 && page.entries.is_empty() {
        return Err(unavailable());
    }
    let records = retrieval.get_records(GetRecordsRequest {
        record_keys: &page.entries,
    })?;
    let view = ProgressionAccessPageView {
        instructions: Vec::new(),
        member_counts_complete: false,
        step: None,
        prompts: Default::default(),
        entries: records
            .records
            .iter()
            .map(|record| {
                let level = display_level(record);
                let mut entry = entry(retrieval, record, level);
                let occurrence = if let ClassFeatSelection::Multiclass(selector) = selection {
                    occurrence::explicit(selector, &record.key, level)
                } else {
                    Some(occurrence::occurrence(
                        class,
                        &record.key,
                        "class",
                        level,
                        Mechanism::ClassFeat {},
                        Some(Level::Printed {}),
                        [],
                    ))
                };
                entry.routes.push(occurrence.ok_or_else(unavailable)?);
                Ok(entry)
            })
            .collect::<AppServiceResult<_>>()?,
        next_offset: page.has_more.then_some(offset + limit),
    };
    let summaries = records
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect();
    projection.project(
        match selection {
            ClassFeatSelection::Multiclass(route) => &route.fact.source.record,
            _ => class,
        },
        view,
        Selection {
            summaries,
            ..Default::default()
        },
    )
}

fn class_schedule(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<Vec<String>> {
    let levels = retrieval
        .progression_class_feat_levels(owner)?
        .into_iter()
        .map(|level| level.to_string())
        .collect::<Vec<_>>();
    Ok((!levels.is_empty())
        .then(|| format!("Class feat slots at levels {}", levels.join(", ")))
        .into_iter()
        .collect())
}

fn entry(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    level: Option<u8>,
) -> ProgressionAccessEntryView {
    AccessRow::new(&record.key, level).project(retrieval, record)
}

fn context(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> ProgressionAccessContextView {
    ProgressionAccessContextView {
        navigation: navigation(&record.key, retrieval),
        role: None,
        title: record
            .name
            .as_value()
            .cloned()
            .unwrap_or_else(|| "Unnamed record".into()),
    }
}

#[cfg(test)]
mod tests;
