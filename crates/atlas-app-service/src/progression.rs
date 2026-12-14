mod access;
mod directory;
mod graph;
mod occurrence;
mod page;
#[cfg(test)]
mod page_metrics;
mod qualification;
#[cfg(test)]
mod qualification_audit;
mod requirement_facts;
mod workspace;

use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppError, AppErrorCode, AppRecoverableAction, CompanionAcquisitionView,
    CompanionOptionContextView, CompanionOptionView, CompanionProviderView, CompanionRouteView,
    PROGRESSION_PAGE_SIZE as PAGE_SIZE, ProgressionAccessPageView, ProgressionAncestryEvidenceView,
    ProgressionAvailableThroughView, ProgressionEntryView, ProgressionFeatGroupPool,
    ProgressionFeatGroupSelection, ProgressionGraphSubject, ProgressionInlineLinkView,
    ProgressionOverviewView, ProgressionPageView, ProgressionPathAccessKind,
    ProgressionPathAccessView, ProgressionPathDirection, ProgressionPathEntryView,
    ProgressionPoolContentsView, ProgressionPoolId, ProgressionPoolPageView, ProgressionPoolView,
    ProgressionRead, ProgressionRecordView, ProgressionRequest, ProgressionRequirementCoverage,
    ProgressionRequirementKind, ProgressionRequirementView, ProgressionResult,
    ProgressionRulesView, ProgressionView, ProgressionWitnessView, ProgressionWorkspaceHeaderView,
    RecordProgressionHintView, RecordRefResolutionView,
};
use atlas_domain::{CompanionCapability, RecordKey, SourceRecordSummary, normalize_record_name};
use atlas_record::progression::access::{ARCHETYPES_JOURNAL, AccessMechanism};
use atlas_record::progression::companions::{RouteKind, catalogs};
use atlas_record::progression::{
    Attribute, CastingRequirement, DistinctSkillSet, PrerequisiteExpression, ProficiencyRank,
    ProficiencySubject, ProgressionRecord, SkillGroup, SpellQualification, TraditionSkillSource,
};
use atlas_record::source_record::{
    ActorSave, ClassProficiency, SourceBackedRecord, SourceNodeView,
};
use atlas_search::{
    AtlasRetrievalService, GetRecordsRequest, PrerequisiteBranches, ProgressionAccessKind,
    ProgressionPathRoute, SourceRelationshipDirection,
};
use std::collections::{BTreeMap, BTreeSet};

pub enum ProgressionSubject {
    Key(RecordKey),
    Reference(String),
}

const LIST_PAGE_SIZE: usize = 72;
const CLASS_LEVEL_PAGE_SIZE: usize = 8 * PAGE_SIZE;

fn progression_page_limit(read: &ProgressionRead, list_page: bool) -> AppServiceResult<usize> {
    let limit = match read {
        ProgressionRead::FeatGroups {
            pool: ProgressionFeatGroupPool::Class {},
            selection:
                ProgressionFeatGroupSelection::Level { .. } | ProgressionFeatGroupSelection::Unlisted {},
            ..
        } => CLASS_LEVEL_PAGE_SIZE,
        _ if list_page => LIST_PAGE_SIZE,
        _ => PAGE_SIZE,
    };
    let offset = read.offset();
    if !offset.is_multiple_of(limit) || offset > u32::MAX as usize - limit {
        return Err(AppServiceError::invalid_request(
            "Invalid progression page.",
        ));
    }
    Ok(limit)
}

impl AtlasAppService {
    pub fn record_progression(
        &self,
        request: ProgressionRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        let key = RecordKey::parse(&request.record_key).map_err(|error| {
            AppServiceError::new(AppErrorCode::InvalidRecordKey, error.to_string())
        })?;
        self.read_progression_page(
            ProgressionSubject::Key(key),
            request.read,
            Some(request.artifact_generation),
            request.list_page,
            execution,
        )
    }

    pub fn read_progression(
        &self,
        subject: ProgressionSubject,
        read: ProgressionRead,
        expected_generation: Option<String>,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        self.read_progression_page(subject, read, expected_generation, false, execution)
    }

    fn read_progression_page(
        &self,
        subject: ProgressionSubject,
        read: ProgressionRead,
        expected_generation: Option<String>,
        list_page: bool,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        let limit = progression_page_limit(&read, list_page)?;
        self.with_retrieval(execution, move |retrieval| {
            let generation = retrieval.artifact_generation()?;
            if let Some(expected) = expected_generation.as_deref()
                && expected != generation
            {
                return Err(AppServiceError::artifact_generation_changed(
                    expected,
                    &generation,
                    AppRecoverableAction::ReloadRecord,
                ));
            }
            let key = resolve_subject(retrieval, subject)?;
            let record = retrieval
                .get_records(GetRecordsRequest {
                    record_keys: std::slice::from_ref(&key),
                })?
                .records
                .into_iter()
                .next()
                .ok_or_else(|| {
                    AppServiceError::new(
                        AppErrorCode::RecordNotFound,
                        "Progression record not found.",
                    )
                })?;
            let result = match read {
                ProgressionRead::Overview {
                    include_first_pool,
                    include_ancestry_evidence,
                    include_workspace_header,
                } => ProgressionResult::Overview(Box::new(overview(
                    retrieval,
                    &record,
                    include_first_pool,
                    include_ancestry_evidence,
                    include_workspace_header,
                    limit,
                )?)),
                ProgressionRead::Family {} => {
                    ProgressionResult::Family(directory::family(retrieval, &record)?)
                }
                ProgressionRead::Prerequisites {} => ProgressionResult::Prerequisites {
                    prerequisites: prerequisites(retrieval, &key)?,
                },
                ProgressionRead::GraphRoot {} => ProgressionResult::GraphRoot {
                    workspace_header: workspace_header(retrieval, &record)?,
                    prerequisites: prerequisites(retrieval, &key)?,
                },
                ProgressionRead::RequiredBy {
                    offset,
                    exclude_archetype_offers,
                } => {
                    let exclusions = if exclude_archetype_offers {
                        access::archetype_offers(retrieval, &key)?
                            .into_iter()
                            .map(|offer| offer.fact.target)
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect()
                    } else {
                        Vec::new()
                    };
                    ProgressionResult::RequiredBy {
                        page: dependents_excluding(retrieval, &key, offset, limit, &exclusions)?,
                    }
                }
                ProgressionRead::AvailableThrough {
                    include_ancestry_evidence,
                } => ProgressionResult::AvailableThrough(available_through(
                    retrieval,
                    &record,
                    include_ancestry_evidence,
                    limit,
                )?),
                ProgressionRead::AccessProviders { offset } => ProgressionResult::AccessProviders {
                    page: access::reverse(retrieval, &record, offset, limit)?,
                },
                ProgressionRead::AncestryRoutes {
                    offset,
                    include_ancestry_evidence,
                } => ProgressionResult::AncestryRoutes {
                    page: ancestry_routes(
                        retrieval,
                        &record,
                        offset,
                        include_ancestry_evidence,
                        limit,
                    )?,
                },
                ProgressionRead::Graph {
                    direction,
                    offset,
                    scope,
                } => {
                    let subject = ProgressionGraphSubject::Record {
                        record_key: key.to_string(),
                    };
                    ProgressionResult::Graph {
                        page: graph::record_paths(
                            retrieval, &key, direction, offset, scope, limit,
                        )?,
                        subject,
                        direction,
                        offset,
                        scope,
                    }
                }
                ProgressionRead::Pool { pool, offset } => {
                    ProgressionResult::Pool(pool_page(retrieval, &record, pool, offset, limit)?)
                }
                ProgressionRead::FeatGroups {
                    pool,
                    selection,
                    offset,
                } => ProgressionResult::FeatGroups {
                    page: access::feat_groups(
                        retrieval,
                        &record,
                        pool.clone(),
                        selection,
                        offset,
                        limit,
                    )?,
                    pool,
                    selection,
                    offset,
                },
            };
            let companion_acquisition =
                companion_acquisition(retrieval, companion_capabilities(&result))?;
            Ok(ProgressionView {
                record: ProgressionRecordView {
                    navigation: navigation(&record.key, retrieval),
                    title: record_title(&record),
                    level: display_level(&record),
                },
                artifact_generation: generation,
                result,
                companion_acquisition,
            })
        })
    }
}

fn resolve_subject(
    retrieval: &AtlasRetrievalService,
    subject: ProgressionSubject,
) -> AppServiceResult<RecordKey> {
    let reference = match subject {
        ProgressionSubject::Key(key) => return Ok(key),
        ProgressionSubject::Reference(reference) => reference,
    };
    match crate::records::resolve_record_ref_in(retrieval, &reference, None)? {
        RecordRefResolutionView::Key(key) => Ok(key),
        RecordRefResolutionView::Miss => Err(AppError::new(
            AppErrorCode::RecordResolutionMiss,
            "no strict name or verified alias matched",
        )
        .into()),
        RecordRefResolutionView::Ambiguous(matches) => Err(AppError::new(
            AppErrorCode::RecordResolutionAmbiguous,
            "ambiguous reference; specify a Foundry key",
        )
        .with_details(serde_json::json!({
            "candidates": matches.into_iter().map(|candidate| candidate.record).collect::<Vec<_>>()
        }))
        .into()),
    }
}

fn overview(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    include_first_pool: bool,
    include_ancestry_evidence: bool,
    include_workspace_header: bool,
    limit: usize,
) -> AppServiceResult<ProgressionOverviewView> {
    let projection = RequirementProjection::load(retrieval, std::slice::from_ref(&record.key))?;
    let ancestry_feat_pools = projection
        .records
        .get(&record.key)
        .into_iter()
        .flat_map(|progression| &progression.ancestry_access)
        .map(|access| ProgressionPoolView {
            trait_key: access.trait_key.clone(),
            label: retrieval
                .trait_label(&access.trait_key)
                .unwrap_or(&access.trait_key)
                .to_owned(),
        })
        .collect::<Vec<_>>();
    let access_pools = access::pools(retrieval, record)?;
    let pool_preview = if include_first_pool {
        ancestry_feat_pools
            .first()
            .map(|pool| ProgressionPoolId::Ancestry {
                trait_key: pool.trait_key.clone(),
            })
            .or_else(|| {
                access_pools.first().map(|pool| ProgressionPoolId::Access {
                    access_pool: pool.kind,
                })
            })
            .map(|pool| pool_page(retrieval, record, pool, 0, limit))
            .transpose()?
    } else {
        None
    };
    let prerequisites = projection.tree(&record.key).0;
    let required_by = dependents(retrieval, &record.key, 0, limit)?;
    let (incoming, outgoing) =
        if include_first_pool && retrieval.record_has_progression(&record.key)? {
            let incoming = graph::record_paths(
                retrieval,
                &record.key,
                ProgressionPathDirection::Incoming,
                0,
                None,
                limit,
            )?;
            let outgoing = graph::record_paths(
                retrieval,
                &record.key,
                ProgressionPathDirection::Outgoing,
                0,
                None,
                limit,
            )?;
            (Some(incoming), Some(outgoing))
        } else {
            (None, None)
        };
    let workspace_header = include_workspace_header
        .then(|| workspace_header(retrieval, record))
        .transpose()?;
    Ok(ProgressionOverviewView {
        workspace_header,
        prerequisites,
        required_by,
        available_through: available_through(retrieval, record, include_ancestry_evidence, limit)?,
        incoming,
        outgoing,
        ancestry_feat_pools,
        access_pools,
        pool_preview,
    })
}

struct RecordPathPage {
    entries: Vec<ProgressionPathEntryView>,
    next_offset: Option<usize>,
}

fn path_page(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    direction: ProgressionPathDirection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<RecordPathPage> {
    let source_direction = match direction {
        ProgressionPathDirection::Incoming => SourceRelationshipDirection::Incoming,
        ProgressionPathDirection::Outgoing => SourceRelationshipDirection::Outgoing,
    };
    let page = retrieval.read_progression_paths(key, source_direction, offset, limit)?;
    let mut fields = Vec::new();
    for field in page
        .entries
        .iter()
        .flat_map(|entry| &entry.routes)
        .filter_map(|route| match route {
            ProgressionPathRoute::Access {
                mechanism: Some(mechanism),
                ..
            } => match mechanism.as_ref() {
                AccessMechanism::ArchetypeFeat { evidence, .. } => Some(evidence.field.clone()),
                _ => None,
            },
            _ => None,
        })
    {
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    let mut members = Vec::with_capacity(page.entries.len());
    let mut routes = Vec::with_capacity(page.entries.len());
    for entry in page.entries {
        let mut witnesses = Vec::new();
        let mut access = Vec::new();
        for route in entry.routes {
            match route {
                ProgressionPathRoute::Prerequisite { occurrence_path } => {
                    if direction == ProgressionPathDirection::Outgoing {
                        witnesses.push(occurrence_path);
                    }
                }
                ProgressionPathRoute::Access {
                    id,
                    kind,
                    level,
                    feat_level,
                    selector_level,
                    evidence,
                    mechanism,
                    ancestry_trait,
                    target_level,
                    authored_target,
                } => {
                    let (provider, target) = match direction {
                        ProgressionPathDirection::Incoming => (&entry.record_key, key),
                        ProgressionPathDirection::Outgoing => (key, &entry.record_key),
                    };
                    let occurrence = occurrence::indexed_facts(
                        kind,
                        mechanism.as_deref(),
                        evidence.as_ref(),
                        authored_target.as_ref().unwrap_or(target),
                        level,
                        ancestry_trait.as_deref(),
                        &id,
                    )
                    .map(|(mechanism, evidence)| {
                        occurrence::occurrence(
                            provider,
                            target,
                            &id,
                            target_level,
                            mechanism,
                            evidence,
                        )
                    });
                    let (kind, label) = path_access_label(kind, mechanism.as_deref());
                    let mut notes = mechanism
                        .as_deref()
                        .map(access::access_notes)
                        .unwrap_or_default();
                    if let Some(label) = ancestry_trait
                        .as_deref()
                        .and_then(|key| retrieval.trait_label(key))
                    {
                        notes.push(format!("{label} ancestry feat pool"));
                    }
                    let readable_field = matches!(
                        mechanism.as_deref(),
                        Some(
                            AccessMechanism::ArchetypeFeat { .. }
                                | AccessMechanism::ClassArchetypeEntry { .. }
                                | AccessMechanism::ClassArchetypeDedication { .. }
                                | AccessMechanism::MulticlassPool { .. }
                        )
                    );
                    let evidence_location =
                        evidence.clone().map(crate::projection::content_location);
                    let evidence = evidence.map(|locator| {
                        let mut view = crate::definitions::record_navigation(
                            locator.record,
                            locator.owners,
                            retrieval.source_fingerprint(),
                        );
                        // Offers cite authored prose. Rule declarations and class
                        // schedule slots open their containing record.
                        view.field = (readable_field
                            || (ancestry_trait.is_some()
                                && locator.field == "/system/description/value"))
                            .then_some(locator.field);
                        view
                    });
                    access.push(ProgressionPathAccessView {
                        id,
                        kind,
                        label: label.into(),
                        level,
                        feat_level,
                        selector_level,
                        evidence,
                        evidence_location,
                        additional_evidence: Vec::new(),
                        occurrence,
                        notes,
                    });
                }
            }
        }
        members.push((entry.record_key, witnesses));
        routes.push(access);
    }
    let inputs = qualification::project(
        retrieval,
        routes
            .iter_mut()
            .flatten()
            .filter_map(|route| route.occurrence.as_mut()),
        page::Selection {
            neighbors: members.iter().map(|(key, _)| key.clone()).collect(),
            offers: fields,
            ..Default::default()
        },
    )?;
    for route in routes.iter_mut().flatten() {
        if let Some(view) = &mut route.evidence
            && let Some(evidence) = route.occurrence.as_ref().and_then(|occurrence| {
                occurrence.evidence.iter().find(|e| {
                    e.kind == atlas_app_model::ProgressionRouteEvidenceKind::ArchetypeListing
                })
            })
            && let Some(path) = &evidence.occurrence
        {
            view.passage = inputs.passage(&evidence.location, path);
        }
    }
    let projected = render_page(inputs, members, offset, page.has_more, None)?;
    Ok(RecordPathPage {
        entries: projected
            .entries
            .into_iter()
            .zip(routes)
            .map(|(record, access)| ProgressionPathEntryView { record, access })
            .collect(),
        next_offset: projected.next_offset,
    })
}

fn path_access_label(
    kind: ProgressionAccessKind,
    mechanism: Option<&AccessMechanism>,
) -> (ProgressionPathAccessKind, &'static str) {
    use ProgressionAccessKind::*;
    use ProgressionPathAccessKind::{Grant, Offer, RequiredDedication};
    let role = if kind.is_grant() {
        Grant
    } else if kind.is_required_dedication() {
        RequiredDedication
    } else {
        Offer
    };
    let label = match kind {
        ArchetypeFeat => mechanism.map_or("Archetype feat", access::slot),
        ClassFeat => "Class feat",
        ClassOption => "Class choice",
        ClassArchetypeEntry => "Class archetype",
        ClassArchetypeDedication => "Required dedication",
        MulticlassFeat => "Multiclass feat",
        AncestryFeat => "Ancestry feat",
        ScheduledGrant => "Scheduled grant",
        FixedGrant => "Fixed grant",
    };
    (role, label)
}

fn available_through(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    include_ancestry_evidence: bool,
    limit: usize,
) -> AppServiceResult<ProgressionAvailableThroughView> {
    Ok(ProgressionAvailableThroughView {
        access_providers: access::reverse(retrieval, record, 0, limit)?,
        ancestry_routes: ancestry_routes(retrieval, record, 0, include_ancestry_evidence, limit)?,
    })
}

fn ancestry_routes(
    retrieval: &AtlasRetrievalService,
    target: &SourceRecordSummary,
    offset: usize,
    include_evidence: bool,
    limit: usize,
) -> AppServiceResult<ProgressionPageView> {
    let matches = retrieval.read_ancestry_feat_access(&target.key, offset, limit, true)?;
    let mut members = Vec::new();
    let mut ancestry_evidence = Vec::new();
    for (provider, witnesses) in matches.entries {
        let mut occurrences = Vec::new();
        let mut seen = Vec::new();
        for witness in witnesses {
            let identity = (witness.trait_key.clone(), witness.locator.clone());
            if seen.contains(&identity) {
                continue;
            }
            seen.push(identity);
            occurrences.push(occurrence::heritage_feat(
                &provider,
                &target.key,
                &witness,
                display_level(target),
            ));
            if include_evidence {
                let locator = witness.locator;
                let location = crate::projection::content_location(locator.clone());
                let mut source = crate::definitions::record_navigation(
                    locator.record,
                    locator.owners,
                    retrieval.source_fingerprint(),
                );
                if locator.field == "/system/description/value" {
                    source.field = Some(locator.field);
                }
                ancestry_evidence.push(ProgressionAncestryEvidenceView {
                    provider: provider.to_string(),
                    pool: retrieval
                        .trait_label(&witness.trait_key)
                        .unwrap_or(&witness.trait_key)
                        .into(),
                    trait_key: witness.trait_key,
                    location,
                    source,
                });
            }
        }
        members.push((provider, occurrences));
    }
    let mut page = ancestry_page(retrieval, members, offset, matches.has_more)?;
    page.ancestry_evidence = ancestry_evidence;
    Ok(page)
}

fn dependents(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionPageView> {
    dependents_excluding(retrieval, key, offset, limit, &[])
}

fn dependents_excluding(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    offset: usize,
    limit: usize,
    excluded: &[RecordKey],
) -> AppServiceResult<ProgressionPageView> {
    let page = retrieval.read_prerequisite_dependents_excluding(key, offset, limit, excluded)?;
    project_page(
        retrieval,
        page.entries
            .into_iter()
            .map(|entry| (entry.record_key, entry.leaf_paths))
            .collect(),
        offset,
        page.has_more,
    )
}

fn pool_page(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    pool: ProgressionPoolId,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionPoolPageView> {
    let contents = match &pool {
        ProgressionPoolId::Ancestry { trait_key } => {
            let pool_access = verify_heritage_feat_pool(retrieval, record, trait_key)?;
            let targets = retrieval.read_ancestry_feat_pool(trait_key, offset, limit)?;
            let members = targets
                .entries
                .into_iter()
                .map(|target| {
                    let route = occurrence::heritage_feat(&record.key, &target, &pool_access, None);
                    (target, vec![route])
                })
                .collect();
            let mut page = ancestry_page(retrieval, members, offset, targets.has_more)?;
            for entry in &mut page.entries {
                for route in &mut entry.access_occurrences {
                    route.printed_level = entry.level;
                }
            }
            ProgressionPoolContentsView::Ancestry { page }
        }
        ProgressionPoolId::Access { access_pool } => ProgressionPoolContentsView::Access {
            page: access::from_pool(retrieval, record, *access_pool, offset, limit)?,
        },
    };
    Ok(ProgressionPoolPageView { pool, contents })
}

fn verify_heritage_feat_pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    trait_key: &str,
) -> AppServiceResult<atlas_record::progression::AncestryFeatAccess> {
    retrieval
        .read_progression(&record.key)?
        .and_then(|progression| {
            progression
                .ancestry_access
                .into_iter()
                .find(|access| access.trait_key == trait_key)
        })
        .ok_or_else(|| AppServiceError::invalid_request("Ancestry feat pool is unavailable."))
}

fn access_companion_capabilities(page: &ProgressionAccessPageView) -> Vec<CompanionCapability> {
    let mut capabilities = BTreeSet::new();
    for entry in &page.entries {
        if let ProgressionRequirementCoverage::Included { tree, .. } = &entry.requirements {
            add_companion_capabilities(tree, &mut capabilities);
        }
        for route in &entry.access_occurrences {
            add_route_companion_capabilities(route, &mut capabilities);
        }
    }
    capabilities.into_iter().collect()
}

fn add_route_companion_capabilities(
    route: &atlas_app_model::ProgressionAccessOccurrenceView,
    capabilities: &mut BTreeSet<CompanionCapability>,
) {
    if let Some(qualification) = &route.qualification {
        add_companion_capabilities(qualification.route_requirements.applicable(), capabilities);
        if let Some(normal) = &qualification.normal_entry {
            add_companion_capabilities(normal.applicable(), capabilities);
        }
    }
}

fn add_companion_capabilities(
    tree: &[ProgressionRequirementView],
    capabilities: &mut BTreeSet<CompanionCapability>,
) {
    for node in tree {
        capabilities.extend(node.companion);
        add_companion_capabilities(&node.children, capabilities);
    }
}

fn companion_capabilities(result: &ProgressionResult) -> BTreeSet<CompanionCapability> {
    fn page(page: &ProgressionPageView, capabilities: &mut BTreeSet<CompanionCapability>) {
        for entry in &page.entries {
            add_companion_capabilities(&entry.requirements, capabilities);
            for route in &entry.access_occurrences {
                add_route_companion_capabilities(route, capabilities);
            }
        }
    }
    fn pool(pool: &ProgressionPoolPageView, capabilities: &mut BTreeSet<CompanionCapability>) {
        match &pool.contents {
            ProgressionPoolContentsView::Ancestry { page: entries } => page(entries, capabilities),
            ProgressionPoolContentsView::Access { page } => {
                capabilities.extend(access_companion_capabilities(page));
            }
        }
    }

    let mut capabilities = BTreeSet::new();
    match result {
        ProgressionResult::Overview(overview) => {
            add_companion_capabilities(&overview.prerequisites, &mut capabilities);
            page(&overview.required_by, &mut capabilities);
            page(
                &overview.available_through.ancestry_routes,
                &mut capabilities,
            );
            capabilities.extend(access_companion_capabilities(
                &overview.available_through.access_providers,
            ));
            if let Some(preview) = &overview.pool_preview {
                pool(preview, &mut capabilities);
            }
        }
        ProgressionResult::Family(_) => {}
        ProgressionResult::Prerequisites { prerequisites }
        | ProgressionResult::GraphRoot { prerequisites, .. } => {
            add_companion_capabilities(prerequisites, &mut capabilities);
        }
        ProgressionResult::RequiredBy { page: entries }
        | ProgressionResult::AncestryRoutes { page: entries } => {
            page(entries, &mut capabilities);
        }
        ProgressionResult::AvailableThrough(entries) => {
            page(&entries.ancestry_routes, &mut capabilities);
            capabilities.extend(access_companion_capabilities(&entries.access_providers));
        }
        ProgressionResult::AccessProviders { page } => {
            capabilities.extend(access_companion_capabilities(page));
        }
        ProgressionResult::Graph { page: graph, .. } => {
            for entry in &graph.dependents {
                add_companion_capabilities(&entry.requirements, &mut capabilities);
            }
            for entry in &graph.record_routes {
                add_companion_capabilities(&entry.record.requirements, &mut capabilities);
            }
            for access in graph
                .links
                .iter()
                .map(|link| &link.route)
                .chain(graph.record_routes.iter().flat_map(|entry| &entry.access))
            {
                if let Some(route) = &access.occurrence {
                    add_route_companion_capabilities(route, &mut capabilities);
                }
            }
        }
        ProgressionResult::Pool(entries) => pool(entries, &mut capabilities),
        ProgressionResult::FeatGroups { page, .. } => {
            for entry in page.groups.iter().flat_map(|group| &group.entries) {
                if let ProgressionRequirementCoverage::Included { tree, .. } = &entry.requirements {
                    add_companion_capabilities(tree, &mut capabilities);
                }
                for route in &entry.access_occurrences {
                    add_route_companion_capabilities(route, &mut capabilities);
                }
            }
        }
    }
    capabilities
}

fn prerequisites(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
) -> AppServiceResult<Vec<ProgressionRequirementView>> {
    Ok(
        RequirementProjection::load(retrieval, std::slice::from_ref(key))?
            .tree(key)
            .0,
    )
}

fn workspace_header(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<ProgressionWorkspaceHeaderView> {
    let has_progression = retrieval.record_has_progression(&record.key)?;
    let rules = if !has_progression {
        None
    } else if record
        .source_type
        .as_value()
        .is_some_and(|kind| kind == "class")
    {
        crate::presentation::class_reader::progression_rules(retrieval, &record.key)?
            .map(|navigation| ProgressionRulesView::Class { navigation })
    } else {
        archetype_rules(
            retrieval,
            &record.key,
            record.traits.as_value().map(Vec::as_slice),
        )?
        .map(|navigation| ProgressionRulesView::Archetype { navigation })
    };
    Ok(ProgressionWorkspaceHeaderView {
        has_progression,
        rules,
    })
}

fn archetype_rules(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    traits: Option<&[String]>,
) -> AppServiceResult<Option<atlas_app_model::RecordNavigationView>> {
    if !retrieval.is_pf2e_record(key)
        || !traits.is_some_and(|values| {
            values
                .iter()
                .any(|value| matches!(value.as_str(), "dedication" | "class-archetype"))
        })
    {
        return Ok(None);
    }
    Ok(retrieval
        .progression_journal_links(std::slice::from_ref(key), Some(ARCHETYPES_JOURNAL))?
        .remove(key)
        .map(|linked| {
            crate::definitions::record_navigation(
                linked.journal,
                vec![linked.page],
                retrieval.source_fingerprint(),
            )
        }))
}

pub(crate) fn record_hint(
    retrieval: &AtlasRetrievalService,
    source: &SourceBackedRecord,
) -> AppServiceResult<Option<RecordProgressionHintView>> {
    if !retrieval.record_has_progression(source.key())? {
        return Ok(None);
    }
    let mut inline_links = Vec::new();
    if let Some(progression) = retrieval.read_progression(source.key())? {
        let titles = prerequisite_titles(
            retrieval,
            &prerequisite_targets(std::iter::once(&progression)),
        )?;
        for (index, clause) in progression.requirements.iter().enumerate() {
            if let Some(text) = source.authored_content_at(&clause.locator).value() {
                let mut spans = BTreeMap::new();
                clause.visit_nodes(index, |expression, _, _, _| {
                    if let Some((key, Some(range))) = expression.linked_record() {
                        spans
                            .entry((range.start, range.end))
                            .and_modify(|candidate| *candidate = None)
                            .or_insert(Some((key, expression)));
                    }
                });
                // One authored name can refer to multiple qualifying variants.
                // Progression exposes each destination, and Read keeps that name as prose.
                for ((start, end), candidate) in spans {
                    let Some((record_key, expression)) = candidate else {
                        continue;
                    };
                    let Some(fragment) = text.get(start..end) else {
                        continue;
                    };
                    let title = titles.get(record_key);
                    let written_name = title
                        .and_then(|title| qualified_muse_name(expression, fragment, title))
                        .map_or(fragment, |(name, _)| name);
                    inline_links.push(ProgressionInlineLinkView {
                        field: clause.locator.field.clone(),
                        text: written_name.to_owned(),
                        label: title
                            .filter(|title| {
                                title.as_str() != written_name && equal_case(title, written_name)
                            })
                            .cloned(),
                        navigation: navigation(record_key, retrieval),
                    });
                }
            }
        }
    }
    let archetype_rules = if let Some(SourceNodeView::Item(item)) = source.node_at(&[]) {
        let traits = item.traits();
        archetype_rules(retrieval, source.key(), traits.value())?
    } else {
        None
    };
    Ok(Some(RecordProgressionHintView {
        inline_links,
        archetype_rules,
        has_prerequisite_dependents: retrieval.progression_prerequisite_dependents(source.key())?,
    }))
}

fn prerequisite_targets<'a>(
    records: impl Iterator<Item = &'a ProgressionRecord>,
) -> Vec<RecordKey> {
    records
        .flat_map(ProgressionRecord::record_targets)
        .map(|target| target.target_key.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn prerequisite_titles(
    retrieval: &AtlasRetrievalService,
    keys: &[RecordKey],
) -> AppServiceResult<BTreeMap<RecordKey, String>> {
    Ok(retrieval
        .get_records(GetRecordsRequest { record_keys: keys })?
        .records
        .into_iter()
        .filter_map(|summary| Some((summary.key, summary.name.as_value()?.clone())))
        .collect())
}

fn navigation(
    key: &RecordKey,
    retrieval: &AtlasRetrievalService,
) -> atlas_app_model::RecordNavigationView {
    crate::definitions::record_navigation(key.clone(), Vec::new(), retrieval.source_fingerprint())
}

fn ancestry_page(
    retrieval: &AtlasRetrievalService,
    members: Vec<(
        RecordKey,
        Vec<atlas_app_model::ProgressionAccessOccurrenceView>,
    )>,
    offset: usize,
    has_more: bool,
) -> AppServiceResult<ProgressionPageView> {
    let (keys, mut routes): (Vec<_>, Vec<_>) = members.into_iter().unzip();
    let inputs = qualification::project(
        retrieval,
        routes.iter_mut().flatten(),
        page::Selection {
            neighbors: keys.clone(),
            ..Default::default()
        },
    )?;
    let members = keys.into_iter().map(|key| (key, Vec::new())).collect();
    let mut page = render_page(inputs, members, offset, has_more, None)?;
    for (entry, occurrences) in page.entries.iter_mut().zip(routes) {
        entry.access_occurrences = occurrences;
    }
    Ok(page)
}

fn project_page(
    retrieval: &AtlasRetrievalService,
    members: Vec<(RecordKey, Vec<String>)>,
    offset: usize,
    has_more: bool,
) -> AppServiceResult<ProgressionPageView> {
    project_matched_page(retrieval, members, offset, has_more, None)
}

fn project_matched_page(
    retrieval: &AtlasRetrievalService,
    members: Vec<(RecordKey, Vec<String>)>,
    offset: usize,
    has_more: bool,
    subject: Option<&str>,
) -> AppServiceResult<ProgressionPageView> {
    if members.is_empty() {
        return Ok(ProgressionPageView::default());
    }
    let inputs = page::SelectedPage::load(
        retrieval,
        page::Selection {
            neighbors: members.iter().map(|(key, _)| key.clone()).collect(),
            ..Default::default()
        },
        BTreeSet::new(),
        BTreeSet::new(),
        &[],
    )?;
    render_page(inputs, members, offset, has_more, subject)
}

fn render_page(
    mut inputs: page::SelectedPage<'_>,
    members: Vec<(RecordKey, Vec<String>)>,
    offset: usize,
    has_more: bool,
    subject: Option<&str>,
) -> AppServiceResult<ProgressionPageView> {
    let retrieval = inputs.projection.retrieval;
    let next_offset = has_more.then_some(offset + members.len());
    let mut entries = Vec::with_capacity(members.len());
    for (key, evidence) in members {
        let summary = inputs.summaries.get(&key).ok_or_else(|| {
            atlas_search::SearchError::artifact_contract_violation(
                "Progression target disappeared.",
            )
        })?;
        let title = record_title(summary);
        let level = display_level(summary);
        let matches = |path: &str| evidence.iter().any(|match_path| match_path == path);
        let (requirements, witnesses, condensable_match) = if let Some(subject) = subject {
            let (tree, witnesses) = inputs
                .projection
                .records
                .get(&key)
                .map(|record| requirement_views(record, &inputs.projection, Some(&matches)))
                .unwrap_or_default();
            let summary = condensable_match(&tree, &witnesses, Some(subject));
            (tree, witnesses, summary)
        } else {
            inputs.matched_tree(&key, matches)
        };
        entries.push(ProgressionEntryView {
            navigation: navigation(&key, retrieval),
            title,
            level,
            has_prerequisite_dependents: inputs
                .projection
                .branches
                .get(&key)
                .is_some_and(|branch| branch.has_dependents),
            requirements,
            access_occurrences: Vec::new(),
            witnesses,
            condensable_match,
        });
    }
    Ok(ProgressionPageView {
        ancestry_evidence: Vec::new(),
        entries,
        next_offset,
    })
}

struct RequirementProjection<'a> {
    clauses: requirement_facts::QualifiedClauses,
    retrieval: &'a AtlasRetrievalService,
    records: BTreeMap<RecordKey, ProgressionRecord>,
    titles: BTreeMap<RecordKey, String>,
    branches: BTreeMap<RecordKey, PrerequisiteBranches>,
}

impl<'a> RequirementProjection<'a> {
    fn load(retrieval: &'a AtlasRetrievalService, keys: &[RecordKey]) -> AppServiceResult<Self> {
        Ok(Self::load_selected(retrieval, keys, BTreeSet::new(), BTreeMap::new())?.0)
    }

    fn load_selected(
        retrieval: &'a AtlasRetrievalService,
        keys: &[RecordKey],
        mut named: BTreeSet<RecordKey>,
        mut summaries: BTreeMap<RecordKey, SourceRecordSummary>,
    ) -> AppServiceResult<(Self, BTreeMap<RecordKey, SourceRecordSummary>)> {
        let records = retrieval.read_progressions(keys)?;
        let targets = prerequisite_targets(records.values());
        named.extend(targets.iter().cloned());
        named.retain(|key| !summaries.contains_key(key));
        if !named.is_empty() {
            summaries.extend(
                retrieval
                    .get_records(GetRecordsRequest {
                        record_keys: &named.into_iter().collect::<Vec<_>>(),
                    })?
                    .records
                    .into_iter()
                    .map(|record| (record.key.clone(), record)),
            );
        }
        let titles = targets
            .iter()
            .filter_map(|key| Some((key.clone(), summaries.get(key)?.name.as_value()?.clone())))
            .collect();
        let branch_keys = targets
            .into_iter()
            .chain(keys.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let branches = retrieval.prerequisite_branches(&branch_keys)?;
        Ok((
            Self {
                retrieval,
                clauses: requirement_facts::QualifiedClauses::load(retrieval, &records)?,
                records,
                titles,
                branches,
            },
            summaries,
        ))
    }

    fn tree(
        &self,
        key: &RecordKey,
    ) -> (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>) {
        self.records
            .get(key)
            .map(|record| requirement_views(record, self, None))
            .unwrap_or_default()
    }
}

fn finder_requirement_labels(
    retrieval: &AtlasRetrievalService,
    occurrences: &BTreeMap<RecordKey, BTreeMap<String, String>>,
) -> AppServiceResult<Vec<(RecordKey, String, RequirementLabel)>> {
    let owners = occurrences.keys().cloned().collect::<Vec<_>>();
    let records = retrieval.read_progressions(&owners)?;
    let clauses = requirement_facts::QualifiedClauses::load(retrieval, &records)?;
    let mut leaves = Vec::new();
    let mut linked = BTreeSet::new();
    for (owner, record) in &records {
        let paths = &occurrences[owner];
        for (index, clause) in record.requirements.iter().enumerate() {
            clause.visit_nodes(index, |expression, path, _, _| {
                if let Some(key) = paths.get(path) {
                    if let Some((target, _)) = expression.linked_record() {
                        linked.insert(target.clone());
                    }
                    leaves.push((owner, key, expression, clauses.text(&clause.locator)));
                }
            });
        }
    }
    let titles = prerequisite_titles(retrieval, &linked.into_iter().collect::<Vec<_>>())?;
    let mut projected = BTreeSet::new();
    Ok(leaves
        .into_iter()
        .map(|(owner, key, expression, text)| {
            let mut view = requirement_label(expression, &titles);
            if projected.insert(key) {
                view.fact = requirement_facts::leaf(expression, text);
            }
            (owner.clone(), key.clone(), view)
        })
        .collect())
}

fn condensable_match(
    tree: &[ProgressionRequirementView],
    witnesses: &[ProgressionWitnessView],
    subject: Option<&str>,
) -> Option<String> {
    let [witness] = witnesses else { return None };
    if witness.alternative || witness.retain_requirement {
        return None;
    }
    let [root] = tree else { return None };
    let leaves = match root.kind {
        ProgressionRequirementKind::AllOf => root.children.as_slice(),
        ProgressionRequirementKind::AnyOf => return None,
        _ => tree,
    };
    (leaves.iter().all(|leaf| leaf.children.is_empty())
        && leaves.iter().any(|leaf| {
            leaf.path == witness.path
                && match subject {
                    Some(key) => leaf.subject_key.as_deref() == Some(key),
                    None => leaf.navigation.is_some(),
                }
        }))
    .then(|| witness.path.clone())
}

fn requirement_views(
    record: &ProgressionRecord,
    projection: &RequirementProjection<'_>,
    graph_match: Option<&dyn Fn(&str) -> bool>,
) -> (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>) {
    let mut rendered = RequirementViews {
        retrieval: projection.retrieval,
        titles: &projection.titles,
        branches: &projection.branches,
        witnesses: Vec::new(),
    };
    let mut roots = Vec::with_capacity(record.requirements.len());
    let mut stack = Vec::new();
    for (index, clause) in record.requirements.iter().enumerate() {
        clause.visit_nodes(index, |expression, path, depth, alternative| {
            finish_requirement_nodes(&mut stack, &mut roots, depth);
            let mut node = rendered.node(
                expression,
                path,
                alternative,
                graph_match,
                projection.clauses.text(&clause.locator),
            );
            if let Ok(Some(atlas_record::progression::ProgressionSubject::Requirement(key))) =
                expression.progression_subject(&clause.locator.record)
            {
                node.subject_key = Some(key);
            }
            if !matches!(
                node.kind,
                ProgressionRequirementKind::AllOf | ProgressionRequirementKind::AnyOf
            ) {
                node.source_location =
                    Some(crate::projection::content_location(clause.locator.clone()));
            }
            stack.push(node);
        });
    }
    finish_requirement_nodes(&mut stack, &mut roots, 0);
    if roots.len() > 1 {
        roots = vec![ProgressionRequirementView {
            kind: ProgressionRequirementKind::AllOf,
            children: roots,
            label: "All of".to_owned(),
            subject_key: None,
            link_suffix: None,
            path: "/requirements".to_owned(),
            navigation: None,
            companion: None,
            has_prerequisites: false,
            fact: None,
            source_location: None,
        }];
    }
    (roots, rendered.witnesses)
}

fn finish_requirement_nodes(
    stack: &mut Vec<ProgressionRequirementView>,
    roots: &mut Vec<ProgressionRequirementView>,
    depth: usize,
) {
    while stack.len() > depth {
        let Some(node) = stack.pop() else { break };
        if let Some(parent) = stack.last_mut() {
            parent.children.push(node);
        } else {
            roots.push(node);
        }
    }
}

struct RequirementViews<'a> {
    retrieval: &'a AtlasRetrievalService,
    titles: &'a BTreeMap<RecordKey, String>,
    branches: &'a BTreeMap<RecordKey, PrerequisiteBranches>,
    witnesses: Vec<ProgressionWitnessView>,
}

impl RequirementViews<'_> {
    fn node(
        &mut self,
        expression: &PrerequisiteExpression,
        path: &str,
        alternative: bool,
        graph_match: Option<&dyn Fn(&str) -> bool>,
        clause: Option<&str>,
    ) -> ProgressionRequirementView {
        use PrerequisiteExpression as Expr;
        let RequirementLabel {
            kind,
            label,
            link_suffix,
            target,
            ..
        } = requirement_label(expression, self.titles);
        let destination = target.as_ref().map(|key| navigation(key, self.retrieval));
        if graph_match.map_or(destination.is_some(), |matches| matches(path)) {
            self.witnesses.push(ProgressionWitnessView {
                path: path.to_owned(),
                alternative,
                retain_requirement: matches!(
                    expression,
                    Expr::Casting {
                        requirement: CastingRequirement::NamedSpell {
                            access: Some(_),
                            ..
                        },
                    }
                ) || matches!(
                    expression,
                    Expr::BuildCondition { condition, .. } if condition.linked_choice_requires_qualification()
                ),
            });
        }
        let has_prerequisites = expression
            .linked_record()
            .and_then(|(key, _)| self.branches.get(key))
            .is_some_and(|branch| branch.has_prerequisites);
        ProgressionRequirementView {
            kind,
            children: Vec::new(),
            label,
            link_suffix,
            path: path.to_owned(),
            subject_key: None,
            navigation: destination,
            has_prerequisites,
            fact: requirement_facts::leaf(expression, clause),
            source_location: None,
            companion: match expression {
                Expr::Companion { capability, .. } => Some(*capability),
                _ => None,
            },
        }
    }
}

struct RequirementLabel {
    fact: Option<atlas_app_model::ProgressionRequirementFactView>,
    kind: ProgressionRequirementKind,
    label: String,
    link_suffix: Option<String>,
    target: Option<RecordKey>,
}

fn requirement_label(
    expression: &PrerequisiteExpression,
    titles: &BTreeMap<RecordKey, String>,
) -> RequirementLabel {
    use PrerequisiteExpression as Expr;
    use ProgressionRequirementKind as Kind;
    let (kind, mut label) = match expression {
        Expr::AllOf { .. } => (Kind::AllOf, "All of".to_owned()),
        Expr::AnyOf { .. } => (Kind::AnyOf, "Any of".to_owned()),
        Expr::Record { label, .. } => (Kind::Record, label.clone()),
        Expr::Casting { requirement } => (Kind::Casting, casting_label(requirement)),
        Expr::Proficiency { subject, minimum } => {
            let subject = match subject {
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => name,
                ProficiencySubject::SkillGroup { group } => match group {
                    SkillGroup::AnySkill => "at least one skill",
                    SkillGroup::AnyLore => "a Lore skill",
                    SkillGroup::TerrainLore => "Lore about a specific terrain",
                    SkillGroup::RecallKnowledge => "a skill used to Recall Knowledge",
                    SkillGroup::DecipherWriting => "a skill used for Decipher Writing",
                },
                ProficiencySubject::TraditionSkill { source } => match source {
                    TraditionSkillSource::BloodragerTradition => {
                        "Arcana or Religion, depending on your chosen tradition"
                    }
                    TraditionSkillSource::SorcererBloodline => {
                        "Arcana, Nature, Occultism, or Religion, depending on bloodline"
                    }
                    TraditionSkillSource::SummonerEidolon => {
                        "the skill associated with your eidolon’s tradition"
                    }
                    TraditionSkillSource::WitchPatron => {
                        "the skill associated with your patron’s tradition"
                    }
                },
                ProficiencySubject::Perception => "Perception",
                ProficiencySubject::SavingThrow { save } => match save {
                    ActorSave::Fortitude => "Fortitude saves",
                    ActorSave::Reflex => "Reflex saves",
                    ActorSave::Will => "Will saves",
                },
                ProficiencySubject::ClassCategory { category } => match category {
                    ClassProficiency::Simple => "simple weapons",
                    ClassProficiency::Martial => "all martial weapons",
                    ClassProficiency::Advanced => "advanced weapons",
                    ClassProficiency::Unarmed => "unarmed attacks",
                    ClassProficiency::Unarmored => "unarmored defense",
                    ClassProficiency::Light => "light armor",
                    ClassProficiency::Medium => "medium armor",
                    ClassProficiency::Heavy => "heavy armor",
                },
                ProficiencySubject::MartialFirearms => "martial firearms",
            };
            let rank = proficiency_rank_label(*minimum);
            (Kind::Proficiency, format!("{rank} in {subject}"))
        }
        Expr::DistinctSkillProficiencies {
            skills,
            minimums: [first, second],
        } => {
            let first = proficiency_rank_label(*first);
            let second = proficiency_rank_label(*second).to_ascii_lowercase();
            let label = match skills {
                DistinctSkillSet::ArcanaOrNature => {
                    format!("{first} in either Arcana or Nature and {second} in the other")
                }
                DistinctSkillSet::MagicalTraditions => format!(
                    "{first} in at least one of Arcana, Nature, Occultism, or Religion and {second} in at least one other"
                ),
            };
            (Kind::Proficiency, label)
        }
        Expr::AttributeMinimum { attribute, minimum } => {
            let attribute = match attribute {
                Attribute::Strength => "Strength",
                Attribute::Dexterity => "Dexterity",
                Attribute::Constitution => "Constitution",
                Attribute::Intelligence => "Intelligence",
                Attribute::Wisdom => "Wisdom",
                Attribute::Charisma => "Charisma",
            };
            (
                Kind::AttributeMinimum,
                format!("{attribute} {minimum:+} or higher"),
            )
        }
        Expr::Companion { label, .. } => (Kind::Companion, label.clone()),
        Expr::BuildCondition { label, .. } => (Kind::Condition, label.clone()),
        Expr::Unresolved { text } => (
            if atlas_record::source_content::is_intact_prepared_text(text) {
                Kind::AuthoredText
            } else {
                Kind::Unavailable
            },
            text.clone(),
        ),
    };
    let mut link_suffix = None;
    let target = expression.linked_record().map(|(record_key, _)| {
        if let Some(title) = titles.get(record_key) {
            if let Some(suffix) = qualified_requirement_suffix(expression, &label, title) {
                link_suffix = Some(suffix.to_owned());
                label.clone_from(title);
            } else if let Some(range) = linked_name_range(expression, &label, title) {
                label.replace_range(range, title);
            }
        }
        record_key.clone()
    });
    RequirementLabel {
        fact: None,
        kind,
        label,
        link_suffix,
        target,
    }
}

fn qualified_requirement_suffix<'a>(
    expression: &PrerequisiteExpression,
    label: &'a str,
    title: &str,
) -> Option<&'a str> {
    if let Some((_, suffix)) = qualified_muse_name(expression, label, title) {
        return Some(suffix);
    }
    if !matches!(
        expression,
        PrerequisiteExpression::BuildCondition { condition, .. }
            if condition.linked_choice_requires_qualification()
    ) {
        return None;
    }
    let (_, range) = expression.linked_record()?;
    let range = range?;
    let (name, suffix) = label.split_at_checked(range.end.checked_sub(range.start)?)?;
    (equal_case(name, title) && !suffix.is_empty()).then_some(suffix)
}

fn qualified_muse_name<'a>(
    expression: &PrerequisiteExpression,
    label: &'a str,
    title: &str,
) -> Option<(&'a str, &'a str)> {
    let PrerequisiteExpression::Record {
        record_key,
        evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
        ..
    } = expression
    else {
        return None;
    };
    if record_key.pack().as_str() != "classfeatures" {
        return None;
    }
    let (name, suffix) = label.split_at_checked(title.len())?;
    (equal_case(name, title)
        && suffix.starts_with(char::is_whitespace)
        && suffix.trim().eq_ignore_ascii_case("muse"))
    .then_some((name, suffix))
}

fn equal_case(first: &str, second: &str) -> bool {
    first
        .chars()
        .flat_map(char::to_lowercase)
        .eq(second.chars().flat_map(char::to_lowercase))
}

fn linked_name_range(
    expression: &PrerequisiteExpression,
    label: &str,
    title: &str,
) -> Option<std::ops::Range<usize>> {
    use std::ops::Range;

    let changed = |range: &Range<usize>| {
        label
            .get(range.clone())
            .is_some_and(|text| text != title && equal_case(text, title))
    };
    if let PrerequisiteExpression::Casting {
        requirement:
            CastingRequirement::NamedSpell {
                label: Some(_),
                operand_range,
                text_range,
                ..
            },
    } = expression
    {
        let range = text_range.start.checked_sub(operand_range.start)?
            ..text_range.end.checked_sub(operand_range.start)?;
        return changed(&range).then_some(range);
    }

    let (_, span) = expression.linked_record()?;
    let width = span.map_or(label.len(), |span| span.end.saturating_sub(span.start));
    if width == label.len() {
        let range = 0..width;
        return changed(&range).then_some(range);
    }
    if width == 0 || width > label.len() {
        return None;
    }
    // Some prepared labels wrap a verified link span in an authored qualifier.
    // Only replace a unique whole name with the same width as that span.
    let mut matches = label.char_indices().filter_map(|(start, _)| {
        let end = start + width;
        let text = label.get(start..end)?;
        let whole_name = !label[..start].ends_with(char::is_alphanumeric)
            && !label[end..].starts_with(char::is_alphanumeric);
        (whole_name && equal_case(text, title)).then_some(start..end)
    });
    let range = matches.next()?;
    (matches.next().is_none() && changed(&range)).then_some(range)
}

fn companion_acquisition(
    retrieval: &AtlasRetrievalService,
    capabilities: BTreeSet<CompanionCapability>,
) -> AppServiceResult<Vec<CompanionAcquisitionView>> {
    if capabilities.is_empty() {
        return Ok(Vec::new());
    }
    let catalogs = catalogs().map_err(atlas_search::SearchError::artifact_contract_violation)?;
    let providers = retrieval.companion_providers(&capabilities)?;
    let keys = providers
        .values()
        .flatten()
        .flat_map(|provider| {
            std::iter::once(&provider.key).chain(
                provider
                    .paths
                    .iter()
                    .flatten()
                    .flat_map(|step| [&step.source, &step.target]),
            )
        })
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|summary| (summary.key.clone(), summary))
        .collect::<BTreeMap<_, _>>();

    let mut owners = BTreeMap::new();
    for summary in retrieval.progression_owner_records()? {
        let (Some(name), Some(kind)) = (summary.name.as_value(), summary.source_type.as_value())
        else {
            continue;
        };
        if matches!(
            (summary.key.pack().as_str(), kind.as_str()),
            ("ancestries", "ancestry") | ("classes", "class")
        ) {
            owners
                .entry((kind.clone(), normalize_record_name(name)))
                .and_modify(|key| *key = None)
                .or_insert(Some(summary.key));
        }
    }

    let option = |key: &RecordKey, label| -> Option<CompanionOptionView> {
        let summary = summaries.get(key)?;
        Some(CompanionOptionView {
            navigation: navigation(key, retrieval),
            title: summary.name.as_value()?.clone(),
            contexts: Vec::new(),
            label,
            level: display_level(summary),
        })
    };
    Ok(providers
        .into_iter()
        .filter_map(|(capability, providers)| {
            let catalog = catalogs.get(&capability)?;
            let mut providers = providers
                .into_iter()
                .filter_map(|provider| {
                    let summary = summaries.get(&provider.key)?;
                    let mut record = option(
                        &provider.key,
                        catalog.note(&provider.key).map(str::to_owned),
                    )?;
                    record.contexts = companion_option_context(summary, retrieval, &owners);
                    let routes = provider
                        .paths
                        .into_iter()
                        .filter_map(|path| {
                            let first = path.first()?;
                            let special = first.kind == RouteKind::SpecialChoice;
                            let mut steps = vec![option(
                                &first.source,
                                catalog.note(&first.source).map(str::to_owned),
                            )?];
                            for edge in path {
                                let caption = match edge.kind {
                                    RouteKind::Choice => {
                                        Some(catalog.note(&edge.target).map_or_else(
                                            || "Choose".to_owned(),
                                            |note| format!("Choose · {note}"),
                                        ))
                                    }
                                    RouteKind::SpecialChoice => {
                                        Some("Select as a 2nd-level class feat".to_owned())
                                    }
                                    RouteKind::Grant if edge.target == provider.key => continue,
                                    RouteKind::Grant => None,
                                };
                                steps.push(option(&edge.target, caption)?);
                            }
                            Some(CompanionRouteView { special, steps })
                        })
                        .collect();
                    Some(CompanionProviderView {
                        record,
                        routes,
                        special: provider.special,
                    })
                })
                .collect::<Vec<_>>();
            providers.sort_by(|a, b| {
                (a.special, a.record.level, &a.record.title).cmp(&(
                    b.special,
                    b.record.level,
                    &b.record.title,
                ))
            });
            let label = match capability {
                CompanionCapability::Familiar => "Ways to get a familiar",
                CompanionCapability::AnimalCompanion => "Ways to get an animal companion",
                CompanionCapability::ConstructCompanion => "Ways to get a construct companion",
            };
            (!providers.is_empty()).then(|| CompanionAcquisitionView {
                capability,
                label: label.to_owned(),
                providers,
            })
        })
        .collect())
}

fn companion_option_context(
    summary: &SourceRecordSummary,
    retrieval: &AtlasRetrievalService,
    owners: &BTreeMap<(String, String), Option<RecordKey>>,
) -> Vec<CompanionOptionContextView> {
    let Some((_, option)) = summary.source_path.split_once("/feats/") else {
        return Vec::new();
    };
    let Some((category, owner)) = option
        .split_once('/')
        .and_then(|(category, tail)| tail.split_once('/').map(|(owner, _)| (category, owner)))
    else {
        return Vec::new();
    };
    if !matches!(category, "ancestry" | "class") {
        return Vec::new();
    }
    summary
        .traits
        .as_value()
        .into_iter()
        .flatten()
        .filter(|trait_key| {
            trait_key.as_str() == owner || (category == "class" && owner == "shared-class-feats")
        })
        .filter_map(|trait_key| {
            let label = retrieval.trait_label(trait_key)?;
            let target = owners.get(&(category.to_owned(), normalize_record_name(label)));
            // A shared class feat can carry other traits, which are not class labels.
            if owner == "shared-class-feats" && target.is_none() {
                return None;
            }
            Some(CompanionOptionContextView {
                label: label.to_owned(),
                navigation: target
                    .and_then(Option::as_ref)
                    .map(|key| navigation(key, retrieval)),
            })
        })
        .collect()
}

fn record_title(summary: &SourceRecordSummary) -> String {
    summary
        .name
        .as_value()
        .cloned()
        .unwrap_or_else(|| "Unnamed record".to_owned())
}

fn display_level(summary: &SourceRecordSummary) -> Option<u8> {
    summary
        .level
        .as_value()
        .and_then(serde_json::Number::as_u64)
        .and_then(|level| u8::try_from(level).ok())
}

fn proficiency_rank_label(rank: ProficiencyRank) -> &'static str {
    match rank {
        ProficiencyRank::Trained => "Trained",
        ProficiencyRank::Expert => "Expert",
        ProficiencyRank::Master => "Master",
        ProficiencyRank::Legendary => "Legendary",
    }
}

fn casting_label(requirement: &CastingRequirement) -> String {
    match requirement {
        CastingRequirement::FocusPool => "Has a focus pool".to_owned(),
        CastingRequirement::SpellSlots => "Can cast spells from spell slots".to_owned(),
        CastingRequirement::Spells => "Can cast spells".to_owned(),
        CastingRequirement::FocusSpells => "Can cast focus spells".to_owned(),
        CastingRequirement::SpellcastingClassFeature => {
            "Has a spellcasting class feature".to_owned()
        }
        CastingRequirement::Qualified { label, .. }
        | CastingRequirement::NamedSpell {
            label: Some(label), ..
        } => label.clone(),
        CastingRequirement::NamedSpell {
            name,
            qualification,
            ..
        } => match qualification {
            Some(SpellQualification::Cantrip) => format!("Can cast the {name} cantrip"),
            Some(SpellQualification::Focus) => format!("Can cast the {name} focus spell"),
            None => format!("Can cast {name}"),
        },
    }
}

#[cfg(test)]
fn graph_preparation() -> atlas_search::test_support::ReferencePreparation {
    use atlas_search::ReferenceCoverage;
    use atlas_search::test_support::{ReferencePreparation, hash, reference_inventory_identity};
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: BTreeMap::new(),
        recipe: "graph-test/v1".into(),
        input_hash: hash(b"progression graph"),
        coverage: ReferenceCoverage::TraitsOnly,
        expected_entry_count,
        entry_keys_sha256,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::TextRange;

    #[test]
    fn record_hint_requires_a_verified_scheduled_grant() {
        use atlas_search::{
            GetRecordRequest,
            test_support::{open_source_fixture, record},
        };
        use serde_json::json;

        let class = record(
            "classes",
            "Item",
            json!({
                "_id": "8zn3cD6GSmoo1LW4", "name": "Fighter", "type": "class",
                "system": {"items": {"feature": {
                    "uuid": "Compendium.pf2e.classfeatures.Item.grantedfeat00001",
                    "level": 1
                }}}
            }),
        );
        let feature = record(
            "classfeatures",
            "Item",
            json!({
                "_id": "grantedfeat00001", "name": "Fixture Feature", "type": "feat",
                "system": {"category": "classfeature", "level": {"value": 1}}
            }),
        );
        let (retrieval, _artifact) = open_source_fixture(vec![class, feature], false).unwrap();
        let key = "classfeatures:grantedfeat00001".parse().unwrap();
        let detail = retrieval
            .get_record(GetRecordRequest {
                record_key: &key,
                selected_content: &[],
            })
            .unwrap()
            .unwrap();
        assert!(record_hint(&retrieval, &detail.source).unwrap().is_none());
    }

    #[test]
    fn focused_progression_reads_keep_witnesses_on_the_same_generation_across_pages() {
        use crate::executor::RetrievalExecutor;
        use crate::test_support::fixture_worker_with_executor;
        use atlas_record::progression::{ProgressionIndex, prepare};
        use atlas_search::test_support::{input, open_input_fixture, record};
        use serde_json::json;

        let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            || {
                let feat = |index: usize, name: String, requirements| {
                    record(
                        "feats",
                        "Item",
                        json!({"_id":format!("progression{index:05}"),"type":"feat","name":name,"system":{
                            "category":"skill","level":{"value":2},"prerequisites":{"value":requirements},
                            "description":{"value":"<p>Fixture rules.</p>"}
                        }}),
                    )
                };
                let mut records = vec![feat(
                    0,
                    "Medicine Primer".into(),
                    json!([{"value":"trained in Medicine"}]),
                )];
                records.extend((1..=145).map(|index| {
                    feat(
                        index,
                        format!("Wound Treatment {index:03}"),
                        json!([{"value":"Medicine Primer"},{"value":"expert in Medicine"}]),
                    )
                }));
                let mut progression = ProgressionIndex::new().unwrap();
                for record in &records {
                    progression.insert(&record.record, &record.source_path);
                }
                for entry in &mut records {
                    entry.progression = prepare(
                        &entry.record,
                        &entry.source_path,
                        &progression,
                        &entry.content,
                    );
                }
                let mut input = input(records, false);
                input.context.reference_preparation = Some(graph_preparation());
                let preparation = input.context.preparation_sha256().unwrap();
                for entry in &mut input.records {
                    entry.preparation_context_hash.clone_from(&preparation);
                }
                Ok(open_input_fixture(input)?)
            },
        ));
        let service = &fixture.worker;
        let key: RecordKey = "feats:progression00000".parse().unwrap();
        let read = |read, expected_generation| {
            service
                .read_progression(
                    ProgressionSubject::Key(key.clone()),
                    read,
                    expected_generation,
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap()
        };

        let focused = read(ProgressionRead::Prerequisites {}, None);
        let ProgressionResult::Prerequisites { prerequisites } = focused.result else {
            panic!("expected a prerequisite tree");
        };
        assert_eq!(prerequisites[0].label, "Trained in Medicine");
        let focused_metrics = service.last_read_metrics();
        assert_eq!(focused_metrics.source_body_decodes, 0);

        let overview = read(
            ProgressionRead::Overview {
                include_first_pool: false,
                include_ancestry_evidence: false,
                include_workspace_header: false,
            },
            Some(focused.artifact_generation.clone()),
        );
        assert!(service.last_read_metrics().sql_statements > focused_metrics.sql_statements);
        let ProgressionResult::Overview(overview) = overview.result else {
            panic!("expected overview");
        };
        assert_eq!(overview.prerequisites, prerequisites);
        assert_eq!(overview.required_by.next_offset, Some(PAGE_SIZE));
        assert_eq!(overview.required_by.entries.len(), PAGE_SIZE);

        let paths = read(
            ProgressionRead::Graph {
                direction: ProgressionPathDirection::Outgoing,
                offset: 0,
                scope: Some(atlas_app_model::ProgressionConnectionScope::Records),
            },
            Some(focused.artifact_generation.clone()),
        );
        let ProgressionResult::Graph {
            direction, page, ..
        } = paths.result
        else {
            panic!("expected progression paths");
        };
        assert_eq!(direction, ProgressionPathDirection::Outgoing);
        assert_eq!(page.next_offset, Some(PAGE_SIZE));
        assert!(
            page.record_routes
                .iter()
                .all(|entry| entry.access.is_empty())
        );
        assert_eq!(
            page.record_routes
                .iter()
                .map(|entry| &entry.record)
                .collect::<Vec<_>>(),
            overview.required_by.entries.iter().collect::<Vec<_>>()
        );

        let second = read(
            ProgressionRead::RequiredBy {
                offset: PAGE_SIZE,
                exclude_archetype_offers: false,
            },
            Some(focused.artifact_generation.clone()),
        );
        let ProgressionResult::RequiredBy { page } = second.result else {
            panic!("expected a dependent page");
        };
        let entry = &page.entries[0];
        assert_eq!(entry.title, "Wound Treatment 013");
        assert_eq!(
            entry.condensable_match.as_ref(),
            Some(&entry.witnesses[0].path)
        );
        assert_eq!(
            entry.requirements[0].children[1].label,
            "Expert in Medicine"
        );
        assert_eq!(page.next_offset, Some(2 * PAGE_SIZE));

        let list = |read| {
            service.record_progression(
                ProgressionRequest {
                    record_key: key.to_string(),
                    artifact_generation: focused.artifact_generation.clone(),
                    list_page: true,
                    read,
                },
                &ReadExecutionContext::uncancellable(),
            )
        };
        let ProgressionResult::Overview(overview) = list(ProgressionRead::Overview {
            include_first_pool: false,
            include_ancestry_evidence: false,
            include_workspace_header: true,
        })
        .unwrap()
        .result
        else {
            panic!("expected the List overview");
        };
        assert_eq!(overview.required_by.entries.len(), 72);
        assert_eq!(overview.required_by.next_offset, Some(72));
        let mut page_costs = Vec::new();
        for (offset, count, next) in [(72, 72, Some(144)), (144, 1, None)] {
            let ProgressionResult::RequiredBy { page } = list(ProgressionRead::RequiredBy {
                offset,
                exclude_archetype_offers: false,
            })
            .unwrap()
            .result
            else {
                panic!("expected a dependent page");
            };
            page_costs.push(service.last_read_metrics().sql_statements);
            assert_eq!(page.entries.len(), count);
            assert_eq!(page.next_offset, next);
            assert_eq!(
                page.entries[0].title,
                format!("Wound Treatment {:03}", offset + 1)
            );
            assert!(!page.entries[0].witnesses.is_empty());
        }
        assert_eq!(
            page_costs[0], page_costs[1],
            "a full page and one remaining dependent use the same batched reads"
        );
        assert!(
            list(ProgressionRead::RequiredBy {
                offset: 12,
                exclude_archetype_offers: false
            })
            .is_err()
        );
    }

    #[test]
    fn class_feat_page_admission_uses_the_selected_budget_for_continuations() {
        let grouped = |selection, offset| ProgressionRead::FeatGroups {
            pool: ProgressionFeatGroupPool::Class {},
            selection,
            offset,
        };
        for list_page in [false, true] {
            for (selection, limit) in [
                (
                    ProgressionFeatGroupSelection::Any {},
                    if list_page { 72 } else { 12 },
                ),
                (ProgressionFeatGroupSelection::Level { level: 4 }, 96),
                (ProgressionFeatGroupSelection::Unlisted {}, 96),
            ] {
                assert_eq!(
                    progression_page_limit(&grouped(selection, limit), list_page).unwrap(),
                    limit
                );
                assert!(progression_page_limit(&grouped(selection, limit / 2), list_page).is_err());
                assert!(
                    progression_page_limit(&grouped(selection, usize::MAX), list_page).is_err()
                );
            }
        }
    }

    #[test]
    fn a_qualified_muse_links_only_the_verified_record_name() {
        let expression = PrerequisiteExpression::Record {
            record_key: "classfeatures:YMBsi4bndRAk5CX4".parse().unwrap(),
            label: "maestro muse".into(),
            evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
            text_range: Some(TextRange { start: 0, end: 12 }),
        };
        assert_eq!(
            qualified_muse_name(&expression, "maestro muse", "Maestro"),
            Some(("maestro", " muse"))
        );
        assert!(qualified_muse_name(&expression, "maestro muse", "Maestro Muse").is_none());
        assert!(qualified_muse_name(&expression, "maestro muse", "Warrior").is_none());
    }

    #[test]
    fn linked_spell_casing_uses_only_the_authored_name_span() {
        let label = "devotion spell (lay on hands)";
        let expression = PrerequisiteExpression::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key: "spells-srd:zNN9212H2FGfM7VS".parse().unwrap(),
                name: "Lay on Hands".into(),
                qualification: Some(SpellQualification::Focus),
                operand_range: TextRange {
                    start: 2,
                    end: 2 + label.len(),
                },
                text_range: TextRange { start: 18, end: 30 },
                access: None,
                label: Some(label.into()),
            },
        };
        let range = linked_name_range(&expression, label, "Lay on Hands").unwrap();
        let mut rendered = label.to_owned();
        rendered.replace_range(range, "Lay on Hands");
        assert_eq!(rendered, "devotion spell (Lay on Hands)");
        assert!(linked_name_range(&expression, label, "Healing Touch").is_none());
    }
}
