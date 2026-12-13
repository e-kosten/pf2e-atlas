use super::access_companion_capabilities;
use super::{
    PAGE_SIZE, RequirementProjection, display_level, navigation, occurrence, qualification,
};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    ProgressionAccessContextView, ProgressionAccessEntryView, ProgressionAccessEvidenceView,
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView,
    ProgressionAccessOfferingView, ProgressionAccessPageView, ProgressionAccessPoolKind as Pool,
    ProgressionAccessPoolView, ProgressionFeatGroupPageView, ProgressionFeatGroupPool,
    ProgressionFeatGroupSelection, ProgressionFeatGroupView, ProgressionRequirementCoverage,
};
use atlas_app_model::{
    ProgressionArchetypeFeatGroupView, ProgressionArchetypeFeatGroupsView, ProgressionPoolId,
};
use atlas_domain::{RecordKey, SourceRecordSummary};
use atlas_record::progression::access::AccessMechanism;
use atlas_record::source_content::SourceContentLocator;
use atlas_search::{
    AtlasRetrievalService, CheckedProgressionGrant, ClassFeatSelection, GetRecordsRequest,
    IndexedFeatAccess, ProgressionAccessKind, SourceRelationshipDirection,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn pools(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<Vec<ProgressionAccessPoolView>> {
    let mut result = Vec::new();
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(result);
    }
    let grants =
        retrieval.checked_progression_grants(&record.key, SourceRelationshipDirection::Outgoing)?;
    if record.key.pack().as_str() == "classes"
        && !retrieval.class_feat_pool_levels(&record.key)?.is_empty()
    {
        result.push(pool(
            Pool::ClassFeats,
            "Class feats",
            class_schedule(retrieval, &record.key)?,
        ));
    }
    if grants
        .iter()
        .any(|grant| grant.kind == ProgressionAccessKind::ScheduledGrant)
    {
        result.push(pool(Pool::ClassFeatures, "Class features", Vec::new()));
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
            .any(|route| pool_kind(&route.fact.mechanism) == kind)
        {
            result.push(pool(kind, label, Vec::new()));
        }
    }
    if let Some((route, selection)) = multiclass_pool(&record.key, &explicit)
        && !retrieval
            .class_feat_pool_page(&route.fact.target, selection, 0, 1)?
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
    if grants
        .iter()
        .any(|grant| grant.kind == ProgressionAccessKind::FixedGrant)
    {
        result.push(pool(
            Pool::FixedGrants,
            "Granted feats and features",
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

pub(super) fn from_pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    kind: Pool,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = read_pool(retrieval, record, kind, offset, limit)?;
    let owner_requirement = if kind == Pool::ArchetypeFeats {
        OwnerRequirement::Annotate
    } else {
        OwnerRequirement::Ignore
    };
    with_requirements(retrieval, record, page, owner_requirement)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OwnerRequirement {
    Ignore,
    Annotate,
    Context,
}

fn with_requirements(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    mut page: ProgressionAccessPageView,
    owner_requirement: OwnerRequirement,
) -> AppServiceResult<ProgressionAccessPageView> {
    annotate_requirements(
        retrieval,
        owner,
        std::slice::from_mut(&mut page),
        owner_requirement,
    )?;
    Ok(page)
}

fn annotate_requirements(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    pages: &mut [ProgressionAccessPageView],
    owner_requirement: OwnerRequirement,
) -> AppServiceResult<()> {
    let keys = pages
        .iter()
        .flat_map(|page| &page.entries)
        .map(|entry| {
            RecordKey::parse(&entry.navigation.record_key).map_err(|error| {
                atlas_search::SearchError::artifact_contract_violation(error.to_string())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let unique_keys = keys
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let projection = RequirementProjection::load(retrieval, &unique_keys)?;
    for (entry, key) in pages
        .iter_mut()
        .flat_map(|page| &mut page.entries)
        .zip(keys)
    {
        let mut matching_paths = BTreeSet::new();
        if owner_requirement != OwnerRequirement::Ignore
            && let Some(progression) = projection.records.get(&key)
        {
            matching_paths.extend(
                progression
                    .record_targets()
                    .into_iter()
                    .filter(|target| target.target_key == &owner.key)
                    .map(|target| target.leaf_path),
            );
        }
        let (tree, witnesses, condensable_match) =
            projection.matched_tree(&key, |path| matching_paths.contains(path));
        if owner_requirement == OwnerRequirement::Annotate && !witnesses.is_empty() {
            let name = owner
                .name
                .as_value()
                .map(String::as_str)
                .unwrap_or("This dedication");
            let note = if witnesses.iter().all(|witness| witness.alternative) {
                format!("{name} is an alternative prerequisite")
            } else {
                format!("Requires {name}")
            };
            if entry.selector.is_some() {
                entry.non_selector_notes.push(note.clone());
            }
            entry.legacy_prerequisite_note = Some(note.clone());
            entry.notes.push(note);
        }
        entry.requirements = ProgressionRequirementCoverage::Included {
            tree,
            witnesses,
            condensable_match,
        };
    }
    qualification::project(
        retrieval,
        pages
            .iter_mut()
            .flat_map(|page| &mut page.entries)
            .flat_map(|entry| &mut entry.access_occurrences),
        |key| {
            unique_keys
                .binary_search(key)
                .is_ok()
                .then(|| projection.tree(key).0)
        },
    )
}

fn read_pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    kind: Pool,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Err(unavailable());
    }
    if kind == Pool::ClassFeats {
        return class_feat_page(
            retrieval,
            &record.key,
            ClassFeatSelection::Pool {
                maximum: None,
                exclude: None,
            },
            None,
            offset,
            limit,
        );
    }
    if matches!(kind, Pool::FixedGrants | Pool::ClassFeatures) {
        let direction = SourceRelationshipDirection::Outgoing;
        let grants = retrieval.checked_progression_grants(&record.key, direction)?;
        let grants = grants.iter().filter(|grant| match kind {
            Pool::FixedGrants => grant.kind == ProgressionAccessKind::FixedGrant,
            Pool::ClassFeatures => grant.kind == ProgressionAccessKind::ScheduledGrant,
            _ => false,
        });
        let mut rows = grant_rows(retrieval, grants, direction)?;
        if kind == Pool::ClassFeatures {
            let mut grouped = BTreeMap::<_, ProgressionAccessEntryView>::new();
            for mut row in rows {
                let key = (row.navigation.record_key.clone(), row.level);
                match grouped.entry(key) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(row);
                    }
                    std::collections::btree_map::Entry::Occupied(mut entry) => {
                        entry
                            .get_mut()
                            .access_occurrences
                            .append(&mut row.access_occurrences);
                    }
                }
            }
            rows = grouped.into_values().collect();
        }
        if rows.is_empty() {
            return Err(unavailable());
        }
        return Ok(page(rows, offset, limit));
    }

    let explicit = retrieval.feat_access_from(&record.key)?;
    if kind == Pool::MulticlassFeats {
        let (route, selection) = multiclass_pool(&record.key, &explicit).ok_or_else(unavailable)?;
        return class_feat_page(
            retrieval,
            &route.fact.target,
            selection,
            Some(route),
            offset,
            PAGE_SIZE,
        );
    }
    let routes = explicit
        .into_iter()
        .filter(|route| pool_kind(&route.fact.mechanism) == kind)
        .collect::<Vec<_>>();
    if routes.is_empty() {
        return Err(unavailable());
    }
    let (page, _) = forward(retrieval, record, routes, kind, offset, limit, false)?;
    Ok(page)
}

fn multiclass_pool<'a>(
    owner: &'a RecordKey,
    explicit: &'a [IndexedFeatAccess],
) -> Option<(&'a IndexedFeatAccess, ClassFeatSelection<'a>)> {
    let mut selectors = explicit.iter().filter_map(|route| {
        let AccessMechanism::MulticlassPool {
            maximum_feat_level, ..
        } = route.fact.mechanism
        else {
            return None;
        };
        Some((
            route,
            ClassFeatSelection::Pool {
                maximum: maximum_feat_level,
                exclude: Some(owner),
            },
        ))
    });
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
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let mut routes = archetype_levels(retrieval, &owner.key)?;
    let page = forward(
        retrieval,
        owner,
        routes.remove(&level).unwrap_or_default(),
        Pool::ArchetypeFeats,
        offset,
        true,
    )?;
    with_requirements(retrieval, owner, page, OwnerRequirement::Context)
}

fn archetype_levels(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<BTreeMap<u8, Vec<IndexedFeatAccess>>> {
    let mut levels = BTreeMap::<_, Vec<_>>::new();
    for route in archetype_offers(retrieval, owner)? {
        levels
            .entry(route.fact.mechanism.level())
            .or_default()
            .push(route);
    }
    Ok(levels)
}

const ARCHETYPE_GROUP_WINDOW: usize = 20;

pub(super) fn archetype_feat_groups(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    after_level: Option<u8>,
) -> AppServiceResult<ProgressionArchetypeFeatGroupsView> {
    let levels = archetype_levels(retrieval, &owner.key)?;
    if levels.is_empty() || after_level.is_some_and(|level| !levels.contains_key(&level)) {
        return Err(AppServiceError::invalid_request(
            "Archetype feat group is unavailable.",
        ));
    }
    let mut window = levels
        .into_iter()
        .filter(|(level, _)| after_level.is_none_or(|after| *level > after))
        .take(ARCHETYPE_GROUP_WINDOW + 1)
        .collect::<Vec<_>>();
    let more = window.len() > ARCHETYPE_GROUP_WINDOW;
    window.truncate(ARCHETYPE_GROUP_WINDOW);
    let next_after_level = window.last().filter(|_| more).map(|(level, _)| *level);
    let (ids, selections): (Vec<_>, Vec<_>) = window
        .into_iter()
        .map(|(level, routes)| {
            (
                ProgressionPoolId::ArchetypeFeatLevel { level },
                select_offer_page(routes, 0),
            )
        })
        .unzip();
    let mut pages = project_offer_pages(retrieval, owner, selections, Pool::ArchetypeFeats, true)?;
    annotate_requirements(retrieval, owner, &mut pages, OwnerRequirement::Context)?;
    let groups = ids
        .into_iter()
        .zip(pages)
        .map(|(pool, page)| ProgressionArchetypeFeatGroupView {
            pool,
            companion_capabilities: access_companion_capabilities(&page),
            page,
        })
        .collect();
    Ok(ProgressionArchetypeFeatGroupsView {
        after_level,
        next_after_level,
        groups,
    })
}

pub(super) fn native_ancestry_feat_level_page(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = retrieval.native_ancestry_feat_page(&owner.key, selection, offset, limit)?;
    let keys = page
        .entries
        .iter()
        .map(|row| row.neighbor.clone())
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();
    let rows = page
        .entries
        .into_iter()
        .map(|row| {
            let record = records.get(&row.neighbor).ok_or_else(unavailable)?;
            let mut result = entry(retrieval, record, row.level, "Ancestry feat");
            if let Some(trait_key) = &row.ancestry_trait {
                result.access_occurrences.push(occurrence::native_ancestry(
                    &row.evidence,
                    &row.neighbor,
                    trait_key,
                    display_level(record),
                ));
            }
            for (record, field, role) in [
                (
                    row.evidence,
                    "/system/ancestry/slug",
                    "Ancestry trait binding",
                ),
                (row.neighbor, "/system/traits/value", "Feat trait"),
            ] {
                result.evidence.push(source_evidence(
                    retrieval,
                    &SourceContentLocator {
                        record,
                        field: field.into(),
                        owners: Vec::new(),
                    },
                    role,
                    None,
                ));
            }
            Ok(result)
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    with_requirements(
        retrieval,
        owner,
        ProgressionAccessPageView {
            entries: rows,
            next_offset: page.has_more.then_some(offset + limit),
        },
        OwnerRequirement::Ignore,
    )
}

pub(super) fn heritage_feat_page(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    access: &atlas_record::progression::AncestryFeatAccess,
    level: Option<u8>,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let trait_key = &access.trait_key;
    let page = retrieval.read_ancestry_feat_pool_level(trait_key, level, offset, PAGE_SIZE)?;
    let records = retrieval
        .get_records(GetRecordsRequest {
            record_keys: &page.entries,
        })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();
    let entries = page
        .entries
        .iter()
        .map(|key| {
            let record = records.get(key).ok_or_else(unavailable)?;
            let mut row = entry(retrieval, record, level, "Ancestry feat");
            row.access_occurrences.push(occurrence::heritage_feat(
                &owner.key,
                key,
                access,
                display_level(record),
            ));
            Ok(row)
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    with_requirements(
        retrieval,
        owner,
        ProgressionAccessPageView {
            entries,
            next_offset: page.has_more.then_some(offset + limit),
        },
        OwnerRequirement::Ignore,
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
    }
}

pub(super) fn access_notes(mechanism: &AccessMechanism) -> Vec<String> {
    match mechanism {
        AccessMechanism::ArchetypeFeat { notes, .. }
        | AccessMechanism::ClassArchetypeEntry { notes, .. }
        | AccessMechanism::ClassArchetypeDedication { notes, .. } => notes.clone(),
        AccessMechanism::ClassOption { .. } => Vec::new(),
        AccessMechanism::MulticlassPool {
            maximum_feat_level,
            effective_level,
            repeatable,
            option_tag,
            notes,
            ..
        } => {
            let mut output = Vec::new();
            if let Some(maximum) = maximum_feat_level {
                output.push(format!("Choose a feat of level {maximum} or lower"));
            }
            output.extend(effective_level.iter().cloned());
            if *repeatable {
                output.push("Can be selected more than once".into());
            }
            if option_tag.as_deref() == Some("bard-muse") {
                output.push("Choose a muse through Bard Dedication to access its feats.".into());
            }
            output.extend(notes.iter().cloned());
            output
        }
    }
}

fn forward(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    routes: Vec<IndexedFeatAccess>,
    kind: Pool,
    offset: usize,
    limit: usize,
    include_offer_sources: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    let mut pages = project_offer_pages(
        retrieval,
        owner,
        vec![select_offer_page(routes, offset)],
        kind,
        include_offer_sources,
    )?;
    Ok(pages.remove(0))
}

struct OfferPage {
    routes: Vec<Vec<IndexedFeatAccess>>,
    next_offset: Option<usize>,
}

fn select_offer_page(mut routes: Vec<IndexedFeatAccess>, offset: usize) -> OfferPage {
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
            .entry(route.fact.target.clone())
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
    OfferPage {
        routes,
        next_offset,
    }
}

fn project_offer_pages(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    pages: Vec<OfferPage>,
    kind: Pool,
    include_offer_sources: bool,
) -> AppServiceResult<Vec<ProgressionAccessPageView>> {
    let groups = || pages.iter().flat_map(|page| &page.routes);
    let mut fields = Vec::new();
    if include_offer_sources {
        for route in groups().flatten() {
            if let AccessMechanism::ArchetypeFeat { evidence, .. } = &route.fact.mechanism
                && !fields.contains(&evidence.field)
            {
                fields.push(evidence.field.clone());
            }
        }
    }
    let offer_addresses = offer_source_addresses(retrieval, &fields)?;
    let keys = groups()
        .map(|group| group[0].fact.target.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if keys.is_empty() {
        return Ok(pages
            .into_iter()
            .map(|page| ProgressionAccessPageView {
                entries: Vec::new(),
                next_offset: page.next_offset,
            })
            .collect());
    }
    let targets = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();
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
    pages
        .into_iter()
        .map(|page| {
            let entries = page
                .routes
                .into_iter()
                .map(|group| {
                    let route = &group[0];
                    let Some(target) = targets.get(&route.fact.target) else {
                        return Err(AppServiceError::invalid_request(
                            "Access destination is unavailable.",
                        ));
                    };
                    let mut row = explicit_entry(retrieval, target, &route.fact.mechanism);
                    row.access_occurrences = group
                        .iter()
                        .filter_map(|route| {
                            occurrence::explicit(route, &target.key, display_level(target))
                        })
                        .collect();
                    if group.len() > 1 {
                        row.offerings = group
                            .iter()
                            .map(|route| ProgressionAccessOfferingView {
                                level: route.fact.mechanism.level(),
                                slot: slot(&route.fact.mechanism).into(),
                                notes: access_notes(&route.fact.mechanism),
                            })
                            .collect();
                        row.level = None;
                        row.slot.clear();
                        row.notes.clear();
                    }
                    if matches!(route.fact.mechanism, AccessMechanism::ArchetypeFeat { .. })
                        && display_level(target) != row.level
                    {
                        row.feat_level = display_level(target);
                    }
                    if include_offer_sources {
                        row.feat_level = display_level(target)
                            .filter(|level| *level != route.fact.mechanism.level());
                        row.evidence = group
                            .iter()
                            .filter_map(|route| {
                                let AccessMechanism::ArchetypeFeat { evidence, .. } =
                                    &route.fact.mechanism
                                else {
                                    return None;
                                };
                                let mut source = source_evidence(
                                    retrieval,
                                    &evidence.field,
                                    slot(&route.fact.mechanism),
                                    Some(evidence.path.clone()),
                                );
                                source.navigation.passage =
                                    offer_source_passage(&offer_addresses, evidence);
                                Some(source)
                            })
                            .collect();
                    }
                    if let Some(selector) = selectors.get(&target.key) {
                        row.selector = occurrence::indexed_selector(selector);
                        row.non_selector_notes.clone_from(&row.notes);
                        row.notes.extend(access_notes(&selector.fact.mechanism));
                        if include_offer_sources {
                            row.selector_level = Some(selector.fact.mechanism.level());
                        }
                    }
                    Ok(row)
                })
                .collect::<AppServiceResult<_>>()?;
            Ok(ProgressionAccessPageView {
                entries,
                next_offset: page.next_offset,
            })
        })
        .collect()
}

type OfferSourceAddresses = Vec<(
    SourceContentLocator,
    BTreeMap<String, atlas_domain::SourcePassageAddress>,
)>;

pub(super) fn offer_source_addresses(
    retrieval: &AtlasRetrievalService,
    fields: &[SourceContentLocator],
) -> AppServiceResult<OfferSourceAddresses> {
    if fields.is_empty() {
        return Ok(Vec::new());
    }
    let bundle = retrieval.read_attributed_content(fields)?;
    let mut output = Vec::new();
    for field in bundle.content.fields {
        let Some(html) = &field.html else { continue };
        let Ok(mut addresses) =
            atlas_record::source_record::reference_section_addresses(html, field.locator.clone())
        else {
            continue;
        };
        let paths = bundle
            .relationships
            .iter()
            .filter(|relationship| relationship.locator == field.locator)
            .filter_map(|relationship| {
                let path = relationship.occurrence_path.clone()?;
                let address = addresses.remove(&relationship.ordinal)?;
                Some((path, address))
            })
            .collect();
        output.push((field.locator, paths));
    }
    Ok(output)
}

pub(super) fn offer_source_passage(
    addresses: &OfferSourceAddresses,
    evidence: &atlas_record::progression::access::JournalEvidence,
) -> Option<atlas_domain::SourcePassageAddress> {
    addresses
        .iter()
        .find(|(field, _)| field == &evidence.field)
        .and_then(|(_, paths)| paths.get(&evidence.path))
        .cloned()
}

fn unavailable() -> AppServiceError {
    AppServiceError::invalid_request("Access pool is unavailable.")
}

pub(super) fn reverse(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(ProgressionAccessPageView::default());
    }
    let providers = retrieval.class_feat_providers(&record.key)?;
    let direction = SourceRelationshipDirection::Incoming;
    let grants = retrieval.checked_progression_grants(&record.key, direction)?;
    let exact = retrieval.feat_access_to(std::slice::from_ref(&record.key))?;
    let feat_level = display_level(record);
    let mut rows = providers
        .native_classes
        .iter()
        .map(|key| AccessRow::new(key, feat_level, "Class feat"))
        .collect::<Vec<_>>();
    rows.extend(
        grants
            .iter()
            .filter_map(|grant| AccessRow::grant(grant, direction)),
    );
    for route in exact
        .iter()
        .filter(|route| !matches!(route.fact.mechanism, AccessMechanism::MulticlassPool { .. }))
        .chain(&providers.multiclass)
    {
        rows.push(AccessRow::route(route)?);
    }
    rows.sort_by(|a, b| row_order(a.level, &a.id).cmp(&row_order(b.level, &b.id)));
    let next_offset = (offset + limit < rows.len()).then_some(offset + limit);
    let rows = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();

    let mut keys = BTreeSet::new();
    let mut needs_muses = false;
    for row in &rows {
        keys.insert(row.record.clone());
        if let Some(AccessMechanism::MulticlassPool {
            dedication,
            option_tag,
            ..
        }) = row.mechanism
        {
            keys.insert(dedication.clone());
            needs_muses |= option_tag.is_some();
        }
    }
    // The feat supplies the actual muse requirement even when several selectors
    // offer it through Bard Dedication.
    let muses = if needs_muses {
        let progression = retrieval.read_progression(&record.key)?;
        let options = progression
            .as_ref()
            .into_iter()
            .flat_map(|progression| progression.record_targets())
            .map(|target| target.target_key)
            .filter(|key| key.pack().as_str() == "classfeatures")
            .cloned()
            .collect::<Vec<_>>();
        retrieval
            .read_source_records(&options)?
            .into_iter()
            .filter_map(|record| {
                let (tags, _) = atlas_record::progression::access::native_option(&record)?;
                Some((record.key().clone(), tags))
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    keys.extend(muses.iter().map(|(key, _)| key.clone()));
    let keys = keys.into_iter().collect::<Vec<_>>();
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();

    let mut entries: Vec<_> = rows
        .into_iter()
        .filter_map(|row| {
            let owner = summaries.get(row.record)?;
            let mechanism = row.mechanism;
            let occurrence = row.occurrence(&record.key, feat_level, direction);
            let mut entry = row.project(retrieval, owner);
            entry.access_occurrences.extend(occurrence);
            match mechanism {
                Some(AccessMechanism::ArchetypeFeat { .. }) if feat_level != entry.level => {
                    entry.feat_level = feat_level;
                }
                Some(AccessMechanism::MulticlassPool {
                    dedication,
                    selector_level,
                    option_tag,
                    ..
                }) => {
                    entry.feat_level = feat_level;
                    entry.selector_level = Some(*selector_level);
                    if let Some(owner) = summaries.get(dedication) {
                        let mut provider = context(retrieval, owner);
                        provider.role = Some("Dedication".into());
                        entry.context.push(provider);
                    }
                    if let Some(tag) = option_tag {
                        for (key, tags) in &muses {
                            if tags.contains(tag)
                                && let Some(summary) = summaries.get(key)
                            {
                                let mut choice = context(retrieval, summary);
                                choice.role = Some("Muse choice".into());
                                entry.context.push(choice);
                            }
                        }
                    }
                }
                _ => {}
            }
            Some(entry)
        })
        .collect();
    qualification::project(
        retrieval,
        entries
            .iter_mut()
            .flat_map(|entry| &mut entry.access_occurrences),
        |_| None,
    )?;
    Ok(ProgressionAccessPageView {
        entries,
        next_offset,
    })
}

fn explicit_entry(
    retrieval: &AtlasRetrievalService,
    target: &SourceRecordSummary,
    mechanism: &AccessMechanism,
) -> ProgressionAccessEntryView {
    let mut row = AccessRow::new(&target.key, Some(mechanism.level()), slot(mechanism));
    row.mechanism = Some(mechanism);
    row.project(retrieval, target)
}

pub(super) fn slot(mechanism: &AccessMechanism) -> &'static str {
    match mechanism {
        AccessMechanism::ArchetypeFeat { skill: true, .. } => "Skill feat",
        AccessMechanism::ArchetypeFeat { .. } => "Archetype feat",
        AccessMechanism::ClassOption { .. } => "Class choice",
        AccessMechanism::ClassArchetypeEntry { .. } => "Class archetype choice",
        AccessMechanism::ClassArchetypeDedication { .. } => "Required class feat",
        AccessMechanism::MulticlassPool { .. } => "Multiclass feat choice",
    }
}

struct AccessRow<'a> {
    record: &'a RecordKey,
    id: String,
    level: Option<u8>,
    slot: &'a str,
    mechanism: Option<&'a AccessMechanism>,
    explicit: Option<&'a IndexedFeatAccess>,
    grant: Option<&'a CheckedProgressionGrant>,
}

impl<'a> AccessRow<'a> {
    fn new(record: &'a RecordKey, level: Option<u8>, slot: &'a str) -> Self {
        Self {
            record,
            id: format!("{record}:{level:?}:{slot}"),
            level,
            slot,
            mechanism: None,
            explicit: None,
            grant: None,
        }
    }

    fn route(route: &'a IndexedFeatAccess) -> AppServiceResult<Self> {
        let mechanism = &route.fact.mechanism;
        let mut row = Self::new(
            &route.fact.source.record,
            Some(mechanism.level()),
            slot(mechanism),
        );
        row.mechanism = Some(mechanism);
        row.explicit = Some(route);
        let identity = serde_json::to_string(&route.fact)
            .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
        row.id.push_str(&identity);
        // The selector level is part of the existing identity, but it is not
        // the level at which the member feat is offered.
        if matches!(mechanism, AccessMechanism::MulticlassPool { .. }) {
            row.level = None;
        }
        Ok(row)
    }

    fn grant(
        grant: &'a CheckedProgressionGrant,
        direction: SourceRelationshipDirection,
    ) -> Option<Self> {
        let record = match direction {
            SourceRelationshipDirection::Incoming => &grant.evidence.record,
            SourceRelationshipDirection::Outgoing => &grant.target,
        };
        let slot = match grant.kind {
            ProgressionAccessKind::FixedGrant => "Granted by dedication",
            ProgressionAccessKind::ScheduledGrant => "Scheduled grant",
            _ => return None,
        };
        let mut row = Self::new(record, grant.level, slot);
        row.grant = Some(grant);
        if grant.kind == ProgressionAccessKind::FixedGrant {
            row.id.push_str(&grant.evidence.field);
        }
        Some(row)
    }

    fn occurrence(
        &self,
        anchor: &RecordKey,
        printed_level: Option<u8>,
        direction: SourceRelationshipDirection,
    ) -> Option<ProgressionAccessOccurrenceView> {
        if let Some(route) = self.explicit {
            return occurrence::explicit(route, anchor, printed_level);
        }
        if let Some(grant) = self.grant {
            let witness = format!("grant:{}", grant.occurrence_id());
            let (mechanism, evidence) = occurrence::indexed_facts(
                grant.kind,
                None,
                Some(&grant.evidence),
                &grant.target,
                grant.level,
                None,
                &witness,
            )?;
            return Some(occurrence::occurrence(
                &grant.evidence.record,
                &grant.target,
                &witness,
                printed_level,
                mechanism,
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
            id: self.id,
            navigation: context.navigation,
            title: context.title,
            level: self.level,
            slot: self.slot.into(),
            feat_level: None,
            selector_level: None,
            notes: self.mechanism.map_or_else(Vec::new, access_notes),
            context: Vec::new(),
            offerings: Vec::new(),
            evidence: Vec::new(),
            legacy_prerequisite_note: None,
            requirements: ProgressionRequirementCoverage::Omitted,
            access_occurrences: Vec::new(),
            non_selector_notes: Vec::new(),
            selector: None,
        }
    }
}

fn grant_rows<'a>(
    retrieval: &AtlasRetrievalService,
    grants: impl Iterator<Item = &'a CheckedProgressionGrant>,
    direction: SourceRelationshipDirection,
) -> AppServiceResult<Vec<ProgressionAccessEntryView>> {
    let rows = grants
        .filter_map(|grant| AccessRow::grant(grant, direction))
        .collect::<Vec<_>>();
    let keys = rows
        .iter()
        .map(|row| row.record.clone())
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let record = records.get(row.record)?;
            let occurrence = row.occurrence(&record.key, display_level(record), direction);
            let mut entry = row.project(retrieval, record);
            entry.access_occurrences.extend(occurrence);
            Some(entry)
        })
        .collect())
}

pub(super) fn class_list_feat_page(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    selection: FeatLevelSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = class_feat_page(
        retrieval,
        &record.key,
        ClassFeatSelection::Level(level),
        None,
        offset,
        limit,
    )?;
    with_requirements(retrieval, record, page, OwnerRequirement::Ignore)
}

pub(super) fn feat_groups(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    pool: ProgressionFeatGroupPool,
    selection: ProgressionFeatGroupSelection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionFeatGroupPageView> {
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
    let (page, offered_levels) = match pool {
        ProgressionFeatGroupPool::Class {} => (
            class_list_feat_page(retrieval, owner, selection, offset, limit)?,
            None,
        ),
        ProgressionFeatGroupPool::Ancestry {} => (
            native_ancestry_feat_page(retrieval, owner, selection, offset, limit)?,
            None,
        ),
        ProgressionFeatGroupPool::Archetype {} => {
            let (page, levels) = archetype_feat_page(retrieval, owner, selection, offset, limit)?;
            (page, Some(levels.into_iter()))
        }
        ProgressionFeatGroupPool::Heritage { trait_key } => {
            super::verify_heritage_feat_pool(retrieval, owner, &trait_key)?;
            (
                heritage_feat_page(retrieval, owner, &trait_key, selection, offset, limit)?,
                None,
            )
        }
    };
    let mut offered_levels = offered_levels;
    let mut groups: Vec<ProgressionFeatGroupView> = Vec::new();
    for entry in page.entries {
        let level = offered_levels.as_mut().map_or(entry.level, Iterator::next);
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
    retrieval: &AtlasRetrievalService,
    class: &RecordKey,
    selection: ClassFeatSelection<'_>,
    selector: Option<&IndexedFeatAccess>,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = retrieval.class_feat_pool_page(class, selection, offset, limit)?;
    if offset == 0 && page.entries.is_empty() {
        return Err(unavailable());
    }
    let records = retrieval.get_records(GetRecordsRequest {
        record_keys: &page.entries,
    })?;
    Ok(ProgressionAccessPageView {
        entries: records
            .records
            .iter()
            .map(|record| {
                let level = display_level(record);
                let mut entry = entry(retrieval, record, level, "Class feat");
                let occurrence = if let Some(selector) = selector {
                    occurrence::explicit(selector, &record.key, level)
                } else {
                    Some(occurrence::occurrence(
                        class,
                        &record.key,
                        "class",
                        level,
                        Mechanism::ClassFeat {},
                        [],
                    ))
                };
                entry.access_occurrences.extend(occurrence);
                entry
            })
            .collect(),
        next_offset: page.has_more.then_some(offset + limit),
    })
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

fn page(
    mut entries: Vec<ProgressionAccessEntryView>,
    offset: usize,
    limit: usize,
) -> ProgressionAccessPageView {
    entries.sort_by(|a, b| row_order(a.level, &a.id).cmp(&row_order(b.level, &b.id)));
    let next_offset = (offset + limit < entries.len()).then_some(offset + limit);
    ProgressionAccessPageView {
        entries: entries.into_iter().skip(offset).take(limit).collect(),
        next_offset,
    }
}

fn row_order(level: Option<u8>, id: &str) -> (u8, &str) {
    (level.unwrap_or(u8::MAX), id)
}

fn entry(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    level: Option<u8>,
    slot: &str,
) -> ProgressionAccessEntryView {
    AccessRow::new(&record.key, level, slot).project(retrieval, record)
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
