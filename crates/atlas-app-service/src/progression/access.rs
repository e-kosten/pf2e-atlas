use super::{PAGE_SIZE, RequirementProjection, display_level, navigation};
use crate::presentation::class_reader::{class_candidates, class_feat_predicate, verified_class};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    ProgressionAccessContextView, ProgressionAccessEntryView, ProgressionAccessEvidenceView,
    ProgressionAccessOfferingView, ProgressionAccessPageView, ProgressionAccessPoolKind as Pool,
    ProgressionAccessPoolView, ProgressionRequirementCoverage,
};
use atlas_domain::{RecordKey, ResultSort, SortDirection, SortField, SourceRecordSummary};
use atlas_record::progression::access::{AccessMechanism, FeatAccess};
use atlas_record::source_content::SourceContentLocator;
use atlas_search::{
    AtlasRetrievalService, CheckedProgressionGrant, GetRecordsRequest, ListRecordsRequest,
    ProgressionAccessKind, RecordScope, SearchPage, SourceRelationshipDirection,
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
    if let Some(class) = verified_class(record)
        && has_class_feats(retrieval, class.slug)?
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
        (Pool::MulticlassFeats, "Multiclass feat options"),
    ] {
        if let Some(route) = explicit
            .iter()
            .find(|route| pool_kind(&route.mechanism) == kind)
        {
            let notes = if kind == Pool::MulticlassFeats {
                if multiclass_target(retrieval, route)?.is_none() {
                    continue;
                }
                access_notes(&route.mechanism)
            } else {
                Vec::new()
            };
            result.push(pool(kind, label, notes));
        }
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
    }
}

pub(super) fn from_pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    kind: Pool,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = read_pool(retrieval, record, kind, offset)?;
    with_requirements(retrieval, record, page, kind == Pool::ArchetypeFeats)
}

fn with_requirements(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    mut page: ProgressionAccessPageView,
    match_owner: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    let keys = page
        .entries
        .iter()
        .map(|entry| {
            RecordKey::parse(&entry.navigation.record_key).map_err(|error| {
                atlas_search::SearchError::artifact_contract_violation(error.to_string())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let projection = RequirementProjection::load(retrieval, &keys)?;
    for (entry, key) in page.entries.iter_mut().zip(keys) {
        let mut matching_paths = BTreeSet::new();
        if match_owner && let Some(progression) = projection.records.get(&key) {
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
        if !witnesses.is_empty() {
            let name = owner
                .name
                .as_value()
                .map(String::as_str)
                .unwrap_or("This dedication");
            entry
                .notes
                .push(if witnesses.iter().all(|witness| witness.alternative) {
                    format!("{name} is an alternative prerequisite")
                } else {
                    format!("Requires {name}")
                });
        }
        entry.requirements = ProgressionRequirementCoverage::Included {
            tree,
            witnesses,
            condensable_match,
        };
    }
    Ok(page)
}

fn read_pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    kind: Pool,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Err(unavailable());
    }
    if kind == Pool::ClassFeats {
        let class = verified_class(record).ok_or_else(unavailable)?;
        if !has_class_feats(retrieval, class.slug)? {
            return Err(unavailable());
        }
        return class_feat_page(retrieval, class.slug, None, offset, "Class feat");
    }
    if matches!(kind, Pool::FixedGrants | Pool::ClassFeatures) {
        let direction = SourceRelationshipDirection::Outgoing;
        let grants = retrieval.checked_progression_grants(&record.key, direction)?;
        let mut scheduled = BTreeSet::new();
        let grants = grants.iter().filter(|grant| match kind {
            Pool::FixedGrants => grant.kind == ProgressionAccessKind::FixedGrant,
            Pool::ClassFeatures => {
                grant.kind == ProgressionAccessKind::ScheduledGrant
                    && scheduled.insert((&grant.target, grant.level))
            }
            _ => false,
        });
        let rows = grant_rows(retrieval, grants, direction)?;
        if rows.is_empty() {
            return Err(unavailable());
        }
        return Ok(page(rows, offset));
    }

    let routes = retrieval
        .feat_access_from(&record.key)?
        .into_iter()
        .filter(|route| pool_kind(&route.mechanism) == kind)
        .collect::<Vec<_>>();
    if routes.is_empty() {
        return Err(unavailable());
    }
    if kind == Pool::MulticlassFeats {
        let [route] = routes.as_slice() else {
            return Err(unavailable());
        };
        let AccessMechanism::MulticlassPool {
            maximum_feat_level, ..
        } = route.mechanism
        else {
            return Err(unavailable());
        };
        let class = multiclass_target(retrieval, route)?.ok_or_else(unavailable)?;
        return class_feat_page(retrieval, class, maximum_feat_level, offset, "Class feat");
    }
    forward(retrieval, record, routes, kind, offset, false)
}

pub(super) fn archetype_offers(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<Vec<FeatAccess>> {
    if !retrieval.is_pf2e_record(owner) {
        return Ok(Vec::new());
    }
    Ok(retrieval
        .feat_access_from(owner)?
        .into_iter()
        .filter(|route| matches!(route.mechanism, AccessMechanism::ArchetypeFeat { .. }))
        .collect())
}

pub(super) fn archetype_feat_level_page(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    level: u8,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let routes = archetype_offers(retrieval, &owner.key)?
        .into_iter()
        .filter(|route| route.mechanism.level() == level)
        .collect::<Vec<_>>();
    let keys = routes
        .iter()
        .map(|route| route.target.clone())
        .collect::<BTreeSet<_>>();
    let keys = keys.into_iter().collect::<Vec<_>>();
    let projection = RequirementProjection::load(retrieval, &keys)?;
    let shared = keys.len() > 1
        && keys.iter().all(|key| {
            projection.records.get(key).is_some_and(|record| {
                let (_, _, match_path) = projection.matched_tree(key, |path| {
                    record
                        .record_targets()
                        .iter()
                        .any(|target| target.target_key == &owner.key && target.leaf_path == path)
                });
                match_path.is_some()
            })
        });
    let page = forward(retrieval, owner, routes, Pool::ArchetypeFeats, offset, true)?;
    let mut page = with_requirements(retrieval, owner, page, true)?;
    if shared && let Some(name) = owner.name.as_value() {
        let condition = format!("Requires {name}");
        for row in &mut page.entries {
            row.notes.retain(|note| note != &condition);
        }
        page.shared_prerequisite = Some(condition);
    }
    Ok(page)
}

pub(super) fn native_ancestry_feat_level_page(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    level: Option<u8>,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    let page = retrieval.native_ancestry_feat_page(&owner.key, level, offset, PAGE_SIZE)?;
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
            next_offset: page.has_more.then_some(offset + PAGE_SIZE),
            shared_prerequisite: None,
        },
        false,
    )
}

pub(super) fn heritage_feat_level_page(
    retrieval: &AtlasRetrievalService,
    owner: &SourceRecordSummary,
    trait_key: &str,
    level: Option<u8>,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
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
            Ok(entry(retrieval, record, level, "Ancestry feat"))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    with_requirements(
        retrieval,
        owner,
        ProgressionAccessPageView {
            entries,
            next_offset: page.has_more.then_some(offset + PAGE_SIZE),
            shared_prerequisite: None,
        },
        false,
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

fn multiclass_target(
    retrieval: &AtlasRetrievalService,
    route: &FeatAccess,
) -> AppServiceResult<Option<&'static str>> {
    if !retrieval.is_pf2e_record(&route.target) {
        return Ok(None);
    }
    let result = retrieval.get_records(GetRecordsRequest {
        record_keys: std::slice::from_ref(&route.target),
    })?;
    Ok(result
        .records
        .first()
        .and_then(verified_class)
        .map(|class| class.slug))
}

fn has_class_feats(retrieval: &AtlasRetrievalService, class: &str) -> AppServiceResult<bool> {
    Ok(retrieval.is_pf2e_pack("feats-srd")
        && retrieval.has_eligible_record(&class_feat_predicate(class, None))?)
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
    mut routes: Vec<FeatAccess>,
    kind: Pool,
    offset: usize,
    include_offer_sources: bool,
) -> AppServiceResult<ProgressionAccessPageView> {
    routes.sort_by(|a, b| {
        a.mechanism
            .level()
            .cmp(&b.mechanism.level())
            .then(a.target.cmp(&b.target))
    });
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for route in routes {
        grouped.entry(route.target.clone()).or_default().push(route);
    }
    let mut ordered = grouped.values().collect::<Vec<_>>();
    ordered.sort_by(|a, b| {
        a[0].mechanism
            .level()
            .cmp(&b[0].mechanism.level())
            .then(a[0].target.cmp(&b[0].target))
    });
    let next_offset = (offset + PAGE_SIZE < ordered.len()).then_some(offset + PAGE_SIZE);
    let routes = ordered
        .into_iter()
        .skip(offset)
        .take(PAGE_SIZE)
        .collect::<Vec<_>>();
    let mut fields = Vec::new();
    if include_offer_sources {
        for route in routes.iter().flat_map(|group| group.iter()) {
            if let AccessMechanism::ArchetypeFeat { evidence, .. } = &route.mechanism
                && !fields.contains(&evidence.field)
            {
                fields.push(evidence.field.clone());
            }
        }
    }
    let offer_addresses = offer_source_addresses(retrieval, &fields)?;
    let keys = routes
        .iter()
        .map(|group| group[0].target.clone())
        .collect::<Vec<_>>();
    let targets = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let mut entries = Vec::with_capacity(routes.len());
    for group in &routes {
        let route = &group[0];
        let Some(target) = targets.iter().find(|target| target.key == route.target) else {
            return Err(AppServiceError::invalid_request(
                "Access destination is unavailable.",
            ));
        };
        let mut row = explicit_entry(retrieval, target, &route.mechanism);
        if group.len() > 1 {
            row.offerings = group
                .iter()
                .map(|route| ProgressionAccessOfferingView {
                    level: route.mechanism.level(),
                    slot: slot(&route.mechanism).into(),
                    notes: access_notes(&route.mechanism),
                })
                .collect();
            row.level = None;
            row.slot.clear();
            row.notes.clear();
        }
        if matches!(route.mechanism, AccessMechanism::ArchetypeFeat { .. })
            && display_level(target) != row.level
        {
            row.feat_level = display_level(target);
        }
        if include_offer_sources {
            row.feat_level =
                display_level(target).filter(|level| *level != route.mechanism.level());
            row.evidence = group
                .iter()
                .filter_map(|route| {
                    let AccessMechanism::ArchetypeFeat { evidence, .. } = &route.mechanism else {
                        return None;
                    };
                    let mut source = source_evidence(
                        retrieval,
                        &evidence.field,
                        slot(&route.mechanism),
                        Some(evidence.path.clone()),
                    );
                    source.navigation.passage = offer_addresses
                        .iter()
                        .find(|(field, _)| field == &evidence.field)
                        .and_then(|(_, paths)| paths.get(&evidence.path))
                        .cloned();
                    Some(source)
                })
                .collect();
        }
        if kind == Pool::ArchetypeFeats {
            let selectors = retrieval.feat_access_from(&target.key)?;
            if let Some(selector) = selectors.iter().find(|route| {
                matches!(&route.mechanism, AccessMechanism::MulticlassPool { dedication, .. } if dedication == &owner.key)
            }) {
                row.notes.extend(access_notes(&selector.mechanism));
                if include_offer_sources {
                    row.selector_level = Some(selector.mechanism.level());
                }
            }
        }
        entries.push(row);
    }
    Ok(ProgressionAccessPageView {
        entries,
        next_offset,
        shared_prerequisite: None,
    })
}

type OfferSourceAddresses = Vec<(
    SourceContentLocator,
    BTreeMap<String, atlas_domain::SourcePassageAddress>,
)>;

fn offer_source_addresses(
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

fn unavailable() -> AppServiceError {
    AppServiceError::invalid_request("Access pool is unavailable.")
}

pub(super) fn reverse(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(ProgressionAccessPageView::default());
    }
    let (memberships, classes) = native_class_membership(retrieval, std::slice::from_ref(record))?;
    let native_classes = memberships.get(&record.key).map_or(&[][..], Vec::as_slice);
    let mut routes = native_classes
        .iter()
        .filter_map(|key| {
            let class = classes.get(key)?;
            Some(entry(retrieval, class, display_level(record), "Class feat"))
        })
        .collect::<Vec<_>>();
    let direction = SourceRelationshipDirection::Incoming;
    let grants = retrieval.checked_progression_grants(&record.key, direction)?;
    routes.extend(grant_rows(retrieval, grants.iter(), direction)?);
    let exact = retrieval.feat_access_to(std::slice::from_ref(&record.key))?;
    let origins = exact
        .iter()
        .filter(|route| !matches!(route.mechanism, AccessMechanism::MulticlassPool { .. }))
        .map(|route| route.source.record.clone())
        .collect::<Vec<_>>();
    let summaries = retrieval
        .get_records(GetRecordsRequest {
            record_keys: &origins,
        })?
        .records;
    for route in &exact {
        if matches!(route.mechanism, AccessMechanism::MulticlassPool { .. }) {
            continue;
        }
        if let Some(owner) = summaries
            .iter()
            .find(|owner| owner.key == route.source.record)
        {
            let mut row = explicit_entry(retrieval, owner, &route.mechanism);
            if matches!(route.mechanism, AccessMechanism::ArchetypeFeat { .. })
                && display_level(record) != row.level
            {
                row.feat_level = display_level(record);
            }
            set_route_identity(&mut row, route)?;
            routes.push(row);
        }
    }
    if !native_classes.is_empty() {
        routes.extend(multiclass_routes(retrieval, record, native_classes)?);
    }
    Ok(page(routes, offset))
}

fn explicit_entry(
    retrieval: &AtlasRetrievalService,
    target: &SourceRecordSummary,
    mechanism: &AccessMechanism,
) -> ProgressionAccessEntryView {
    let mut row = entry(retrieval, target, Some(mechanism.level()), slot(mechanism));
    row.notes = access_notes(mechanism);
    row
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

fn multiclass_routes(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    classes: &[RecordKey],
) -> AppServiceResult<Vec<ProgressionAccessEntryView>> {
    let level = display_level(record);
    let routes = retrieval
        .feat_access_to(classes)?
        .into_iter()
        .filter(|route| {
            matches!(
                route.mechanism,
                AccessMechanism::MulticlassPool { maximum_feat_level, .. }
                    if maximum_feat_level.is_none_or(|max| level.is_some_and(|level| level <= max))
            )
        })
        .collect::<Vec<_>>();
    let mut keys = routes
        .iter()
        .filter_map(|route| match &route.mechanism {
            AccessMechanism::MulticlassPool { dedication, .. } => {
                Some([route.source.record.clone(), dedication.clone()])
            }
            _ => None,
        })
        .flatten()
        .collect::<Vec<_>>();
    let prerequisite = retrieval.read_progression(&record.key)?;
    let required = prerequisite
        .as_ref()
        .map(|progression| progression.record_targets())
        .unwrap_or_default();
    keys.extend(required.iter().map(|target| target.target_key.clone()));
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let mut result = Vec::new();
    for route in routes {
        let AccessMechanism::MulticlassPool {
            dedication,
            selector_level,
            option_tag,
            ..
        } = &route.mechanism
        else {
            continue;
        };
        let Some(selector) = summaries
            .iter()
            .find(|summary| summary.key == route.source.record)
        else {
            continue;
        };
        let mut row = explicit_entry(retrieval, selector, &route.mechanism);
        row.level = None;
        row.feat_level = level;
        row.selector_level = Some(*selector_level);
        set_route_identity(&mut row, &route)?;
        if let Some(owner) = summaries.iter().find(|summary| &summary.key == dedication) {
            let mut provider = context(retrieval, owner);
            provider.role = Some("Dedication".into());
            row.context.push(provider);
        }
        // Bard Dedication expressly supplies muse feat access. The actual muse
        // requirement still comes from the member's prerequisite expression.
        if let Some(option_tag) = option_tag {
            let options = required
                .iter()
                .filter(|target| target.target_key.pack().as_str() == "classfeatures")
                .map(|target| target.target_key.clone())
                .collect::<Vec<_>>();
            for option in retrieval.read_source_records(&options)? {
                if atlas_record::progression::access::native_option(&option)
                    .is_some_and(|(tags, _)| tags.contains(option_tag))
                    && let Some(summary) = summaries
                        .iter()
                        .find(|summary| &summary.key == option.key())
                {
                    let mut choice = context(retrieval, summary);
                    choice.role = Some("Muse choice".into());
                    row.context.push(choice);
                }
            }
        }
        result.push(row);
    }
    Ok(result)
}

type NativeClassMembership = (
    BTreeMap<RecordKey, Vec<RecordKey>>,
    BTreeMap<RecordKey, SourceRecordSummary>,
);

fn native_class_membership(
    retrieval: &AtlasRetrievalService,
    members: &[SourceRecordSummary],
) -> AppServiceResult<NativeClassMembership> {
    let mut candidates = BTreeMap::<RecordKey, Vec<RecordKey>>::new();
    for member in members.iter().filter(|record| {
        record.root_kind.as_deref() == Some("class_feat") && retrieval.is_pf2e_record(&record.key)
    }) {
        let traits = member.traits.as_value().map_or(&[][..], Vec::as_slice);
        for class in class_candidates(traits) {
            let key = RecordKey::parse(&format!("classes:{}", class.id))
                .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
            candidates.entry(key).or_default().push(member.key.clone());
        }
    }
    if candidates.is_empty() {
        return Ok(Default::default());
    }
    let keys = candidates.keys().cloned().collect::<Vec<_>>();
    let mut found = NativeClassMembership::default();
    for class in retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
    {
        let Some(origin) = verified_class(&class).filter(|_| retrieval.is_pf2e_record(&class.key))
        else {
            continue;
        };
        let Some(keys) = candidates.get(&class.key) else {
            continue;
        };
        let filter = class_feat_predicate(origin.slug, None);
        let result = retrieval.list_records(
            ListRecordsRequest::new(Some(&filter), SearchPage::first(PAGE_SIZE as u32)?)
                .with_scope(RecordScope::Keys(keys)),
        )?;
        for record in result.records {
            found
                .0
                .entry(record.key)
                .or_default()
                .push(class.key.clone());
        }
        found.1.insert(class.key.clone(), class);
    }
    Ok(found)
}

fn set_route_identity(
    row: &mut ProgressionAccessEntryView,
    route: &FeatAccess,
) -> AppServiceResult<()> {
    let identity = serde_json::to_string(route)
        .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
    row.id.push_str(&identity);
    Ok(())
}

fn grant_rows<'a>(
    retrieval: &AtlasRetrievalService,
    grants: impl Iterator<Item = &'a CheckedProgressionGrant>,
    direction: SourceRelationshipDirection,
) -> AppServiceResult<Vec<ProgressionAccessEntryView>> {
    let rows = grants
        .map(|grant| {
            let key = match direction {
                SourceRelationshipDirection::Incoming => &grant.evidence.record,
                SourceRelationshipDirection::Outgoing => &grant.target,
            };
            (key, grant)
        })
        .collect::<Vec<_>>();
    let keys = rows
        .iter()
        .map(|(key, _)| (*key).clone())
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect::<BTreeMap<_, _>>();
    Ok(rows
        .into_iter()
        .filter_map(|(key, grant)| {
            let record = records.get(key)?;
            let slot = match grant.kind {
                ProgressionAccessKind::FixedGrant => "Granted by dedication",
                ProgressionAccessKind::ScheduledGrant => "Scheduled grant",
                _ => return None,
            };
            let mut row = entry(retrieval, record, grant.level, slot);
            if grant.kind == ProgressionAccessKind::FixedGrant {
                row.id.push_str(&grant.evidence.field);
            }
            Some(row)
        })
        .collect())
}

pub(super) fn class_feats_by_level(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<BTreeMap<Option<u8>, Vec<SourceRecordSummary>>> {
    let mut levels = BTreeMap::<_, Vec<_>>::new();
    let Some(class) = verified_class(record).filter(|_| retrieval.is_pf2e_record(&record.key))
    else {
        return Ok(levels);
    };
    let filter = class_feat_predicate(class.slug, None);
    let sort = ResultSort::attribute(SortField::Name, SortDirection::Asc);
    let mut number = 1;
    loop {
        let records = retrieval.list_records(
            ListRecordsRequest::new(Some(&filter), SearchPage::new(number, 100)?)
                .with_sort(sort.clone()),
        )?;
        for feat in records.records {
            if retrieval.is_pf2e_record(&feat.key) {
                levels.entry(display_level(&feat)).or_default().push(feat);
            }
        }
        if !records.page.has_more {
            return Ok(levels);
        }
        number += 1;
    }
}

pub(super) fn class_feat_level_page(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    level: Option<u8>,
    offset: usize,
) -> AppServiceResult<ProgressionAccessPageView> {
    // Read a full level in the ordinary corpus and bound requirement hydration
    // if a future source adds an unusually large level group.
    const LEVEL_PAGE_SIZE: usize = 8 * PAGE_SIZE;
    let records = class_feats_by_level(retrieval, record)?
        .remove(&level)
        .ok_or_else(unavailable)?;
    let next_offset =
        (offset + LEVEL_PAGE_SIZE < records.len()).then_some(offset + LEVEL_PAGE_SIZE);
    let entries = records
        .iter()
        .skip(offset)
        .take(LEVEL_PAGE_SIZE)
        .map(|feat| entry(retrieval, feat, level, "Class feat"))
        .collect();
    with_requirements(
        retrieval,
        record,
        ProgressionAccessPageView {
            entries,
            next_offset,
            shared_prerequisite: None,
        },
        false,
    )
}

fn class_feat_page(
    retrieval: &AtlasRetrievalService,
    slug: &str,
    maximum: Option<u8>,
    offset: usize,
    slot: &str,
) -> AppServiceResult<ProgressionAccessPageView> {
    let number = u32::try_from(offset / PAGE_SIZE + 1)
        .map_err(|_| AppServiceError::invalid_request("Invalid access page."))?;
    let filter = class_feat_predicate(slug, maximum);
    let records = retrieval.list_records(
        ListRecordsRequest::new(Some(&filter), SearchPage::new(number, PAGE_SIZE as u32)?)
            .with_sort(ResultSort::attribute(SortField::Level, SortDirection::Asc)),
    )?;
    Ok(ProgressionAccessPageView {
        entries: records
            .records
            .iter()
            .map(|record| entry(retrieval, record, display_level(record), slot))
            .collect(),
        next_offset: records.page.has_more.then_some(offset + PAGE_SIZE),
        shared_prerequisite: None,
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

fn page(mut entries: Vec<ProgressionAccessEntryView>, offset: usize) -> ProgressionAccessPageView {
    entries.sort_by(|a, b| {
        a.level
            .unwrap_or(u8::MAX)
            .cmp(&b.level.unwrap_or(u8::MAX))
            .then(a.id.cmp(&b.id))
    });
    let next_offset = (offset + PAGE_SIZE < entries.len()).then_some(offset + PAGE_SIZE);
    ProgressionAccessPageView {
        entries: entries.into_iter().skip(offset).take(PAGE_SIZE).collect(),
        next_offset,
        shared_prerequisite: None,
    }
}

fn entry(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    level: Option<u8>,
    slot: &str,
) -> ProgressionAccessEntryView {
    let context = context(retrieval, record);
    ProgressionAccessEntryView {
        id: format!("{}:{level:?}:{slot}", record.key),
        navigation: context.navigation,
        title: context.title,
        level,
        slot: slot.into(),
        feat_level: None,
        selector_level: None,
        notes: Vec::new(),
        context: Vec::new(),
        offerings: Vec::new(),
        evidence: Vec::new(),
        requirements: ProgressionRequirementCoverage::Omitted,
    }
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
