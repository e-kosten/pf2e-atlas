use super::{PAGE_SIZE, display_level, navigation};
use crate::presentation::class_reader::{class_candidates, class_feat_predicate, verified_class};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    ProgressionAccessContextView, ProgressionAccessEntryView, ProgressionAccessOfferingView,
    ProgressionAccessPageView, ProgressionAccessPoolKind as Pool, ProgressionAccessPoolView,
};
use atlas_domain::{RecordKey, ResultSort, SortDirection, SortField, SourceRecordSummary};
use atlas_record::progression::access::{AccessMechanism, FeatAccess};
use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
use atlas_record::source_record::{ItemSourceView, SourceNodeView};
use atlas_search::{
    AtlasRetrievalService, GetRecordsRequest, ListRecordsRequest, RecordScope, SearchPage,
    SourceRelationshipDirection,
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
    if let Some(class) = verified_class(record) {
        if has_class_feats(retrieval, class.slug)? {
            result.push(pool(
                Pool::ClassFeats,
                "Class feats",
                class_schedule(retrieval, &record.key)?,
            ));
        }
        if !class_grants(retrieval, &record.key)?.is_empty() {
            result.push(pool(Pool::ClassFeatures, "Class features", Vec::new()));
        }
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
    if !fixed_grants(
        retrieval,
        &record.key,
        SourceRelationshipDirection::Outgoing,
    )?
    .is_empty()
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
    if !retrieval.is_pf2e_record(&record.key) {
        return Err(unavailable());
    }
    if kind == Pool::FixedGrants {
        let grants = fixed_grants(
            retrieval,
            &record.key,
            SourceRelationshipDirection::Outgoing,
        )?;
        if grants.is_empty() {
            return Err(unavailable());
        }
        return finish_page(retrieval, page(grants, offset));
    }
    if matches!(kind, Pool::ClassFeats | Pool::ClassFeatures) {
        let class = verified_class(record).ok_or_else(unavailable)?;
        if kind == Pool::ClassFeats {
            if !has_class_feats(retrieval, class.slug)? {
                return Err(unavailable());
            }
            return class_feat_page(retrieval, class.slug, None, offset, "Class feat");
        }
        let grants = class_grants(retrieval, &record.key)?;
        if grants.is_empty() {
            return Err(unavailable());
        }
        let keys = grants
            .iter()
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        let records = retrieval
            .get_records(GetRecordsRequest { record_keys: &keys })?
            .records;
        return finish_page(
            retrieval,
            page(
                grants
                    .into_iter()
                    .filter_map(|(key, level)| {
                        let member = records.iter().find(|record| record.key == key)?;
                        Some(entry(retrieval, member, level, "Scheduled grant"))
                    })
                    .collect(),
                offset,
            ),
        );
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
    forward(retrieval, record, routes, kind, offset)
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

fn access_notes(mechanism: &AccessMechanism) -> Vec<String> {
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
    let keys = routes
        .iter()
        .map(|group| group[0].target.clone())
        .collect::<Vec<_>>();
    let targets = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let required = if kind == Pool::ArchetypeFeats {
        retrieval.offered_prerequisite_keys(&owner.key, &keys)?
    } else {
        Default::default()
    };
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
        if kind == Pool::ArchetypeFeats {
            let selectors = retrieval.feat_access_from(&target.key)?;
            if let Some(selector) = selectors.iter().find(|route| {
                matches!(&route.mechanism, AccessMechanism::MulticlassPool { dedication, .. } if dedication == &owner.key)
            }) {
                row.notes.extend(access_notes(&selector.mechanism));
            }
        }
        if required.contains(&target.key)
            && let Some(progression) = retrieval.read_progression(&target.key)?
        {
            // A link can witness either a mandatory clause or an alternative.
            let titles = super::prerequisite_titles(retrieval, std::iter::once(&progression))?;
            let (requirements, witnesses) =
                super::requirement_views(&progression, retrieval, &titles);
            let direct = progression.record_targets();
            row.witnesses = witnesses
                .into_iter()
                .filter(|witness| {
                    direct
                        .iter()
                        .any(|leaf| leaf.target_key == &owner.key && leaf.leaf_path == witness.path)
                })
                .collect();
            row.requirements = requirements;
            let mut matching = row.witnesses.iter().peekable();
            if matching.peek().is_some() {
                let name = owner
                    .name
                    .as_value()
                    .map(String::as_str)
                    .unwrap_or("This dedication");
                row.notes
                    .push(if matching.all(|witness| witness.alternative) {
                        format!("{name} is an alternative prerequisite")
                    } else {
                        format!("Requires {name}")
                    });
            }
        }
        entries.push(row);
    }
    finish_page(
        retrieval,
        ProgressionAccessPageView {
            entries,
            next_offset,
        },
    )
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
    let mut routes = native_routes(retrieval, record)?;
    routes.extend(fixed_grants(
        retrieval,
        &record.key,
        SourceRelationshipDirection::Incoming,
    )?);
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
    if record.root_kind.as_deref() == Some("class_feat") {
        let classes = routes
            .iter()
            .filter(|route| route.slot == "Class feat")
            .map(|route| RecordKey::parse(&route.navigation.record_key))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
        routes.extend(multiclass_routes(retrieval, record, &classes)?);
    }
    finish_page(retrieval, page(routes, offset))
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

fn slot(mechanism: &AccessMechanism) -> &'static str {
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
    let Some(level) = display_level(record) else {
        return Ok(Vec::new());
    };
    let routes = retrieval.feat_access_to(classes)?.into_iter().filter(|route| {
        matches!(route.mechanism, AccessMechanism::MulticlassPool { maximum_feat_level, .. } if maximum_feat_level.is_none_or(|max| level <= max))
    }).collect::<Vec<_>>();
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
        row.feat_level = Some(level);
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
            for option in retrieval.access_sources(&options)? {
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

fn native_routes(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<Vec<ProgressionAccessEntryView>> {
    let mut routes = Vec::new();
    let (memberships, classes) = native_class_membership(retrieval, std::slice::from_ref(record))?;
    for key in memberships.get(&record.key).into_iter().flatten() {
        if let Some(class) = classes.get(key) {
            routes.push(entry(retrieval, class, display_level(record), "Class feat"));
        }
    }
    if record.key.pack().as_str() == "classfeatures" {
        let grants = retrieval.access_grants_for(std::slice::from_ref(&record.key))?;
        let keys = grants
            .iter()
            .map(|grant| grant.locator.record.clone())
            .collect::<Vec<_>>();
        let records = retrieval
            .get_records(GetRecordsRequest { record_keys: &keys })?
            .records;
        let sources = retrieval.access_sources(&keys)?;
        for grant in grants {
            let owner = &grant.locator.record;
            if let Some(class) = records.iter().find(|class| &class.key == owner)
                && verified_class(class).is_some()
                && let Some(source) = sources.iter().find(|source| source.key() == owner)
                && let Some(level) = atlas_record::progression::access::class_grant_level(
                    source,
                    &grant.locator.field,
                )
            {
                routes.push(entry(retrieval, class, Some(level), "Scheduled grant"));
            }
        }
    }
    Ok(routes)
}

pub(super) fn available(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<bool> {
    Ok(retrieval.is_pf2e_record(&record.key)
        && (verified_class(record).is_some()
            || retrieval.feat_access_exists(&record.key)?
            || !native_class_membership(retrieval, std::slice::from_ref(record))?
                .0
                .is_empty()
            || (record.key.pack().as_str() == "classfeatures"
                && !scheduled_features(retrieval, vec![record.key.clone()])?.is_empty())
            || !fixed_grants(
                retrieval,
                &record.key,
                SourceRelationshipDirection::Incoming,
            )?
            .is_empty()
            || !fixed_grants(
                retrieval,
                &record.key,
                SourceRelationshipDirection::Outgoing,
            )?
            .is_empty()))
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

pub(super) fn add_native_continuations(
    retrieval: &AtlasRetrievalService,
    records: &[SourceRecordSummary],
    related: &mut BTreeSet<RecordKey>,
) -> AppServiceResult<()> {
    let (memberships, _) = native_class_membership(retrieval, records)?;
    related.extend(memberships.into_keys());
    let features = records
        .iter()
        .filter(|record| {
            record.key.pack().as_str() == "classfeatures"
                && !related.contains(&record.key)
                && retrieval.is_pf2e_record(&record.key)
        })
        .map(|record| record.key.clone())
        .collect();
    related.extend(scheduled_features(retrieval, features)?);
    related.extend(
        records
            .iter()
            .filter(|record| {
                retrieval.is_pf2e_record(&record.key) && verified_class(record).is_some()
            })
            .map(|record| record.key.clone()),
    );
    Ok(())
}

fn scheduled_features(
    retrieval: &AtlasRetrievalService,
    features: Vec<RecordKey>,
) -> AppServiceResult<BTreeSet<RecordKey>> {
    let grants = retrieval.access_grants_for(&features)?;
    let keys = grants
        .iter()
        .map(|grant| grant.locator.record.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let owners = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .filter(|owner| retrieval.is_pf2e_record(&owner.key) && verified_class(owner).is_some())
        .map(|owner| owner.key)
        .collect::<BTreeSet<_>>();
    Ok(grants
        .into_iter()
        .filter_map(|grant| match grant.resolution {
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key })
                if owners.contains(&grant.locator.record) =>
            {
                Some(key)
            }
            _ => None,
        })
        .collect())
}

fn finish_page(
    retrieval: &AtlasRetrievalService,
    mut page: ProgressionAccessPageView,
) -> AppServiceResult<ProgressionAccessPageView> {
    let keys = page
        .entries
        .iter()
        .map(|entry| RecordKey::parse(&entry.navigation.record_key))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
    let mut related = retrieval.related_progression_keys(&keys, true)?;
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    add_native_continuations(retrieval, &records, &mut related)?;
    for (entry, key) in page.entries.iter_mut().zip(keys) {
        entry.has_related_progression = related.contains(&key);
    }
    Ok(page)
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

fn fixed_grants(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    direction: SourceRelationshipDirection,
) -> AppServiceResult<Vec<ProgressionAccessEntryView>> {
    if !matches!(key.pack().as_str(), "feats-srd" | "classfeatures")
        || (direction == SourceRelationshipDirection::Outgoing
            && key.pack().as_str() != "feats-srd")
    {
        return Ok(Vec::new());
    }
    let grants = retrieval.access_feat_grants(key, direction)?;
    if grants.is_empty() {
        return Ok(Vec::new());
    }
    let owners = grants
        .iter()
        .map(|grant| grant.locator.record.clone())
        .collect::<Vec<_>>();
    let sources = retrieval.access_sources(&owners)?;
    let destination = |grant: &atlas_search::SourceStoredRelationship| match direction {
        SourceRelationshipDirection::Incoming => Some(grant.locator.record.clone()),
        SourceRelationshipDirection::Outgoing => match &grant.resolution {
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) => {
                Some(key.clone())
            }
            _ => None,
        },
    };
    let qualified = grants
        .iter()
        .filter(|grant| {
            sources
                .iter()
                .find(|source| source.key() == &grant.locator.record)
                .zip(grant.authored_target.as_deref())
                .is_some_and(|(source, target)| {
                    atlas_record::progression::access::grants_fixed_feat(
                        source,
                        &grant.locator.field,
                        target,
                    )
                })
        })
        .collect::<Vec<_>>();
    let keys = qualified
        .iter()
        .filter_map(|grant| destination(grant))
        .filter(|key| retrieval.is_pf2e_record(key))
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let mut rows = Vec::new();
    for grant in qualified {
        let Some(target) =
            destination(grant).and_then(|key| records.iter().find(|record| record.key == key))
        else {
            continue;
        };
        let level = sources
            .iter()
            .find(|source| source.key() == &grant.locator.record)
            .and_then(atlas_record::progression::access::feat_facts)
            .map(|(level, _, _, _)| level);
        let mut row = entry(retrieval, target, level, "Granted by dedication");
        row.id.push_str(&grant.locator.field);
        rows.push(row);
    }
    Ok(rows)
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
    finish_page(
        retrieval,
        ProgressionAccessPageView {
            entries: records
                .records
                .iter()
                .map(|record| entry(retrieval, record, display_level(record), slot))
                .collect(),
            next_offset: records.page.has_more.then_some(offset + PAGE_SIZE),
        },
    )
}

fn class_schedule(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<Vec<String>> {
    let source = retrieval.access_sources(std::slice::from_ref(owner))?;
    let Some(SourceNodeView::Item(ItemSourceView::ClassSource(class))) = source
        .first()
        .map(|source| SourceNodeView::from(source.source()))
    else {
        return Ok(Vec::new());
    };
    let Some(system) = class.system.as_value() else {
        return Ok(Vec::new());
    };
    let Some(levels) = system
        .class_feat_levels
        .as_value()
        .and_then(|level| level.value.as_value())
    else {
        return Ok(Vec::new());
    };
    let levels = levels
        .iter()
        .filter_map(|level| level.as_u64())
        .map(|level| level.to_string())
        .collect::<Vec<_>>();
    Ok((!levels.is_empty())
        .then(|| format!("Class feat slots at levels {}", levels.join(", ")))
        .into_iter()
        .collect())
}

fn class_grants(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
) -> AppServiceResult<Vec<(RecordKey, Option<u8>)>> {
    let source = retrieval.access_sources(std::slice::from_ref(owner))?;
    let Some(source) = source.first() else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for relationship in retrieval.access_class_grants(owner)? {
        if let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            relationship.resolution
        {
            let level = atlas_record::progression::access::class_grant_level(
                source,
                &relationship.locator.field,
            );
            entries.push((key, level));
        }
    }
    entries.sort();
    entries.dedup();
    Ok(entries)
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
        has_related_progression: false,
        feat_level: None,
        selector_level: None,
        notes: Vec::new(),
        context: Vec::new(),
        offerings: Vec::new(),
        requirements: Vec::new(),
        witnesses: Vec::new(),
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
