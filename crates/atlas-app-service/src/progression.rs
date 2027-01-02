use atlas_record::progression::{CastingEvidence, EntryConditionExt, EntryTest};
mod access;
pub(crate) mod choices;
mod cli;
mod collections;
pub(crate) use collections::slots::scheduled_link;
mod directions;
mod directory;
mod facts;
mod graph;
mod occurrence;
mod outcomes;
mod page;
#[cfg(test)]
mod page_metrics;
mod paths;
mod prerequisite_branches;
mod qualification;
pub(crate) use qualification::{outcome_guard, spell_summary};
#[cfg(test)]
mod qualification_audit;
mod requirement_facts;
mod steps;
mod workspace;

pub(crate) fn starting_option_label(token: &str) -> Option<&str> {
    qualification::choice_label(token)
}

pub(crate) fn starting_guard(condition: &atlas_domain::ActivationCondition) -> Option<String> {
    outcomes::condition(condition, &Default::default())
}

use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppError, AppErrorCode, AppRecoverableAction, CompanionAcquisitionView,
    CompanionOptionContextView, CompanionOptionView, CompanionProviderView, CompanionRouteView,
    PROGRESSION_PAGE_SIZE as PAGE_SIZE, ProgressionAccessOccurrenceView,
    ProgressionAvailableThroughView, ProgressionEntryView, ProgressionInlineLinkView,
    ProgressionOverviewView, ProgressionPageView, ProgressionPathDirection, ProgressionPoolId,
    ProgressionPoolPageView, ProgressionPoolView, ProgressionRead, ProgressionRecordView,
    ProgressionRequest, ProgressionRequirementBody, ProgressionRequirementView, ProgressionResult,
    ProgressionRulesView, ProgressionView, ProgressionWitnessView, ProgressionWorkspaceHeaderView,
    RecordProgressionHintView, RecordRefResolutionView,
};
use atlas_domain::{CompanionCapability, RecordKey, SourceRecordSummary};
use atlas_record::progression::access::{ARCHETYPES_JOURNAL, AccessMechanism};
use atlas_record::progression::companions::{CompanionProvider, RouteKind, RouteStep};
use atlas_record::progression::qualification as proof;
use atlas_record::progression::{
    Attribute, CastingRequirement, DistinctSkillSet, EntryCondition, ProficiencyRank,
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

pub enum ProgressionRecordInput {
    Key(RecordKey),
    Reference(String),
}

const LIST_PAGE_SIZE: usize = 72;

fn progression_page_limit(read: &ProgressionRead, list_page: bool) -> AppServiceResult<usize> {
    let limit = if list_page { LIST_PAGE_SIZE } else { PAGE_SIZE };
    let offset = read.offset();
    if !offset.is_multiple_of(limit) || offset > u32::MAX as usize - limit {
        return Err(AppServiceError::invalid_request(
            "Invalid progression page.",
        ));
    }
    Ok(limit)
}

#[derive(Default, Clone)]
struct PageOptions<'a> {
    // Retain dependent flags for ordinary access reads. Finder candidates are flat.
    include_access_dependents: bool,
    include_build_choices: bool,
    include_option_counts: bool,
    visit_scope: Option<String>,
    list_page: bool,
    include_prerequisite_branches: bool,
    omit_companion_acquisition: bool,
    graph: graph::Options<'a>,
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
        let choices = request.visit_scope.is_some()
            || !matches!(request.read, ProgressionRead::SearchMatches { .. });
        let options = PageOptions {
            include_access_dependents: !choices,
            include_build_choices: choices,
            include_option_counts: choices,
            visit_scope: request.visit_scope,
            list_page: request.list_page,
            include_prerequisite_branches: matches!(request.read, ProgressionRead::GraphRoot {}),
            omit_companion_acquisition: true,
            graph: graph::Options {
                browse_selections: true,
                native_pools: true,
                ..Default::default()
            },
        };
        self.read_progression_page(
            ProgressionRecordInput::Key(key),
            request.read,
            Some(request.artifact_generation),
            options,
            execution,
        )
    }

    pub fn read_progression(
        &self,
        subject: ProgressionRecordInput,
        read: ProgressionRead,
        expected_generation: Option<String>,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        self.read_progression_page(
            subject,
            read,
            expected_generation,
            PageOptions {
                include_access_dependents: true,
                ..Default::default()
            },
            execution,
        )
    }

    fn read_progression_page(
        &self,
        subject: ProgressionRecordInput,
        read: ProgressionRead,
        expected_generation: Option<String>,
        options: PageOptions<'static>,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        let limit = progression_page_limit(&read, options.list_page)?;
        if options.include_option_counts && !options.include_build_choices {
            return Err(AppServiceError::invalid_request(
                "Invalid progression view options.",
            ));
        }
        let include_branches = options.include_prerequisite_branches;
        if include_branches
            && !matches!(
                &read,
                ProgressionRead::Overview { .. }
                    | ProgressionRead::GraphRoot {}
                    | ProgressionRead::Prerequisites {}
            )
        {
            return Err(AppServiceError::invalid_request(
                "Only a prerequisite tree can include prerequisite branches.",
            ));
        }
        self.with_retrieval(execution, move |retrieval| {
            record_page(
                retrieval,
                subject,
                read,
                expected_generation,
                options,
                limit,
            )
        })
    }
}

/// A checked path binds the provider, domains, contributor filters and
/// permitted inputs once. The graph and the List share this exact binding.
#[derive(Default)]
struct ResolvedVisit<'a> {
    projection: Option<choices::ChoiceProjection<'a>>,
    resolution: Option<paths::Resolution>,
}
impl<'a> ResolvedVisit<'a> {
    fn needs_ancestry(record: &SourceRecordSummary, scope: Option<&str>) -> bool {
        scope.is_some()
            || record
                .source_type
                .as_value()
                .is_some_and(|s| s == "ancestry")
    }

    fn bind(
        mut reader: choices::ChoiceProjection<'a>,
        key: &RecordKey,
        scope: Option<&str>,
        origins: &mut collections::slots::Origins,
    ) -> AppServiceResult<Self> {
        let resolution = paths::record(&mut reader, key, scope, origins)?;
        Ok(Self {
            projection: Some(reader),
            resolution: Some(resolution),
        })
    }

    fn resolve(
        retrieval: &'a AtlasRetrievalService,
        record: &SourceRecordSummary,
        read: &ProgressionRead,
        options: &PageOptions<'_>,
    ) -> AppServiceResult<Self> {
        let key = &record.key;
        if !options.include_build_choices
            && (options.visit_scope.is_some()
                || matches!(read, ProgressionRead::DirectOptions { .. }))
        {
            return Err(AppServiceError::invalid_request(
                "The choice view is required.",
            ));
        }
        // A reverse offer may grant ancestry access even when the
        // requested record is a feat and has no ancestry of its own.
        let incoming = matches!(
            read,
            ProgressionRead::Overview { .. }
                | ProgressionRead::AvailableThrough { .. }
                | ProgressionRead::Graph {
                    direction: ProgressionPathDirection::Incoming,
                    offset: 0,
                    scope: None,
                }
        );
        let scope = options.visit_scope.as_deref();
        let ancestry = incoming || Self::needs_ancestry(record, scope);
        // Search has already selected its witnesses. Validate scoped visits as
        // usual, but skip building the decision domain for a plain evidence page.
        let needs_choices = options.include_build_choices
            && (scope.is_some() || !matches!(read, ProgressionRead::SearchMatches { .. }));
        if !needs_choices {
            return Ok(Self::default());
        }
        Self::bind(
            choices::ChoiceProjection::focused(retrieval, Some(key), ancestry)?,
            key,
            scope,
            &mut Default::default(),
        )
    }
    fn binding(&self) -> Option<&choices::RecordBinding> {
        self.resolution
            .as_ref()
            .and_then(|resolution| resolution.binding.as_ref())
    }
    fn graph<'b>(&'b self, options: graph::Options<'b>) -> graph::Options<'b> {
        let binding = self.binding();
        graph::Options {
            choices: self.projection.as_ref().map(|reader| &reader.catalog),
            spell_source: binding.filter(|b| b.is_spell_source()),
            contributions: self
                .resolution
                .as_ref()
                .map(|resolution| &resolution.contributions),
            selection: self
                .resolution
                .as_ref()
                .and_then(|resolution| resolution.allowed.as_ref()),
            membership_only: binding.is_some_and(|binding| binding.membership_only),
            ancestry_only: binding.is_some_and(choices::RecordBinding::ancestry_only),
            input: binding.and_then(choices::RecordBinding::input),
            browse_selections: options.browse_selections,
            native_pools: options.native_pools,
            witnesses_only: options.witnesses_only,
            skip_casting: options.skip_casting,
        }
    }
    fn choices<'b>(
        &'b self,
        key: &'b RecordKey,
        counts: bool,
        ranked: bool,
    ) -> Option<choices::RecordChoices<'b>> {
        self.projection
            .as_ref()
            .map(|reader| choices::RecordChoices {
                reader,
                key,
                binding: self.binding(),
                counts,
                ranked,
            })
    }
}

fn record_page(
    retrieval: &AtlasRetrievalService,
    subject: ProgressionRecordInput,
    read: ProgressionRead,
    expected_generation: Option<String>,
    options: PageOptions<'_>,
    limit: usize,
) -> AppServiceResult<ProgressionView> {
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
    let visit = ResolvedVisit::resolve(retrieval, &record, &read, &options)?;
    let mut access = access::Projection::new(
        retrieval,
        read.include_entry_requirements(),
        PageOptions {
            graph: visit.graph(options.graph),
            ..options.clone()
        },
    );
    let ranked = !options.list_page
        && options.graph.browse_selections
        && matches!(
            read,
            ProgressionRead::Graph { .. } | ProgressionRead::GraphRoot {}
        );
    access.graph.skip_casting = ranked;
    let choices = visit.choices(&key, options.include_option_counts, ranked);
    let ancestry_only = access.graph.ancestry_only;
    let mut result = match read {
        ProgressionRead::DirectOptions { offset } => ProgressionResult::DirectOptions {
            offset,
            page: choices
                .as_ref()
                .ok_or_else(choices::invalid)?
                .direct_options(offset)?,
        },
        ProgressionRead::Overview {
            include_first_pool,
            include_ancestry_evidence,
            include_workspace_header,
            ..
        } => {
            let mut view = overview(
                &mut access,
                &record,
                include_first_pool,
                include_ancestry_evidence,
                include_workspace_header,
                limit,
            )?;
            if options.list_page {
                view.family = Some(directory::family(retrieval, &record)?);
            }
            if let Some(choices) = &choices {
                choices.overview(&mut view)?;
            }
            ProgressionResult::Overview(Box::new(view))
        }
        ProgressionRead::Prerequisites {} => ProgressionResult::Prerequisites {
            prerequisites: if ancestry_only {
                vec![]
            } else {
                prerequisites(retrieval, &key)?
            },
        },
        ProgressionRead::GraphRoot {} => {
            let mut workspace_header = workspace_header(retrieval, &record)?;
            if let Some(choices) = &choices {
                choices.graph_root(&mut workspace_header)?;
            }
            ProgressionResult::GraphRoot {
                workspace_header,
                prerequisites: if ancestry_only {
                    vec![]
                } else {
                    prerequisites(retrieval, &key)?
                },
            }
        }
        ProgressionRead::RequiredBy { offset } => ProgressionResult::RequiredBy {
            page: if ancestry_only {
                Default::default()
            } else {
                dependents(retrieval, &key, offset, limit)?
            },
        },
        ProgressionRead::AvailableThrough {
            include_ancestry_evidence,
            ..
        } => {
            let mut view =
                available_through(&mut access, &record, include_ancestry_evidence, limit)?;
            if let Some(choices) = &choices {
                view.choices = choices.incoming(None)?;
            }
            ProgressionResult::AvailableThrough(view)
        }
        ProgressionRead::AccessProviders { offset, .. } => ProgressionResult::AccessProviders {
            page: access::reverse(&mut access, &record, offset, limit)?,
        },
        ProgressionRead::AncestryRoutes {
            offset,
            include_ancestry_evidence,
            ..
        } => ProgressionResult::AncestryRoutes {
            page: access::ancestry_routes(
                &mut access,
                &record,
                offset,
                include_ancestry_evidence,
                limit,
            )?,
        },
        ProgressionRead::SearchMatches { filter, number } => {
            let matches = crate::search_pages::progression_matches(
                retrieval,
                &filter,
                std::slice::from_ref(&key),
                number,
            )?
            .remove(&key)
            .ok_or_else(|| {
                AppServiceError::invalid_request("No matching progression paths on this page.")
            })?;
            ProgressionResult::SearchMatches(matches)
        }
        ProgressionRead::Contribution {
            contributor,
            decision,
            target,
            role,
        } => {
            let mut paths =
                retrieval.focused_contribution(&key, &contributor, &decision, role, &target)?;
            if let Some(filter) = access.graph.contributions {
                paths.retain(|p| filter.permits(&p.outcome));
            }
            let mut page = atlas_app_model::ProgressionGraphPageView::default();
            page.links = graph::contribution_links(retrieval, paths, &mut page.prompts)?;
            if !page.links.iter().any(|link| matches!(&link.neighbor.subject,
                        atlas_app_model::ProgressionSubject::Record {record_key} if record_key == &target.to_string()
                    )) {
                        return Err(AppServiceError::invalid_request("This progression route is unavailable."));
                    }
            ProgressionResult::Graph {
                page,
                subject: atlas_app_model::ProgressionSubject::Record {
                    record_key: key.to_string(),
                },
                direction: ProgressionPathDirection::Outgoing,
                offset: 0,
                scope: Some(atlas_app_model::ProgressionConnectionScope::Outcomes),
            }
        }
        ProgressionRead::Graph {
            direction,
            offset,
            scope,
        } => {
            let subject = atlas_app_model::ProgressionSubject::Record {
                record_key: key.to_string(),
            };
            let mut page = graph::record_paths(
                retrieval,
                &key,
                direction,
                offset,
                scope,
                limit,
                access.graph,
            )?;
            if let Some(choices) = &choices {
                choices.graph(direction, offset, scope, &mut page)?;
                if direction == ProgressionPathDirection::Outgoing {
                    graph::section_headings(retrieval, &record, &mut page);
                }
            }
            ProgressionResult::Graph {
                page,
                subject,
                direction,
                offset,
                scope,
            }
        }
        ProgressionRead::Pool { .. } if ancestry_only => return Err(choices::invalid()),
        ProgressionRead::Pool { pool, offset, .. } => {
            ProgressionResult::Pool(pool_page(&mut access, &record, pool, offset, limit)?)
        }
    };
    if let Some(choices) = &choices {
        choices.annotate(&mut result, options.graph.browse_selections)?;
    } else {
        choices::attach_spell_offers(retrieval, &key, &mut result)?;
    }
    if options.list_page || ranked {
        outcomes::spells::place(retrieval, &key, display_level(&record), &mut result, ranked)?;
    }
    let mut prerequisite_branches = options
        .include_prerequisite_branches
        .then(|| prerequisite_branches::project(retrieval, &key, &mut result))
        .transpose()?;
    if let (Some(projection), Some(branches)) = (&visit.projection, &mut prerequisite_branches) {
        facts::branches(&projection.catalog, branches)?;
        if options.include_option_counts {
            choices::totals::branches(projection, branches)?;
        }
    }
    let companion_acquisition = match access.capabilities {
        Some(collected) => {
            companion_acquisition(retrieval, companion_capabilities(&result, collected))?
        }
        None => Vec::new(),
    };
    Ok(ProgressionView {
        visit_scope: options.visit_scope,
        record: ProgressionRecordView {
            identity: Some(record_identity(&record)),
            navigation: navigation(&record.key, retrieval),
            title: record_title(&record),
            level: display_level(&record),
        },
        artifact_generation: generation,
        result,
        prerequisite_branches,
        companion_acquisition,
    })
}

fn resolve_subject(
    retrieval: &AtlasRetrievalService,
    subject: ProgressionRecordInput,
) -> AppServiceResult<RecordKey> {
    let reference = match subject {
        ProgressionRecordInput::Key(key) => return Ok(key),
        ProgressionRecordInput::Reference(reference) => reference,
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
    projection: &mut access::Projection<'_>,
    record: &SourceRecordSummary,
    include_first_pool: bool,
    include_ancestry_evidence: bool,
    include_workspace_header: bool,
    limit: usize,
) -> AppServiceResult<ProgressionOverviewView> {
    let retrieval = projection.retrieval;
    let requirements = RequirementProjection::load(retrieval, std::slice::from_ref(&record.key))?;
    let ancestry_feat_pools = requirements
        .records
        .get(&record.key)
        .filter(|_| projection.graph.choices.is_none())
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
    let access_pools = access::pools(retrieval, record, projection.graph)?;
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
            .map(|pool| pool_page(projection, record, pool, 0, limit))
            .transpose()?
    } else {
        None
    };
    let prerequisites = requirements.tree(&record.key).0;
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
                projection.graph,
            )?;
            let outgoing = graph::record_paths(
                retrieval,
                &record.key,
                ProgressionPathDirection::Outgoing,
                0,
                None,
                limit,
                projection.graph,
            )?;
            (Some(incoming), Some(outgoing))
        } else if include_first_pool
            && !include_workspace_header
            && record.source_type.as_value().is_some_and(|v| v == "feat")
        {
            // Diagnostic-only feats are deliberately absent from Has progression.
            // The CLI overview can still explain the omitted effect.
            let page = graph::record_paths(
                retrieval,
                &record.key,
                ProgressionPathDirection::Outgoing,
                0,
                Some(atlas_app_model::ProgressionConnectionScope::Outcomes),
                limit,
                projection.graph,
            )?;
            (
                None,
                (!page.source_notes.is_empty() || !page.grants.is_empty()).then_some(page),
            )
        } else {
            (None, None)
        };
    let workspace_header = include_workspace_header
        .then(|| workspace_header(retrieval, record))
        .transpose()?;
    Ok(ProgressionOverviewView {
        spell_lists: vec![],
        family: None,
        choices: Vec::new(),
        facts: Vec::new(),
        qualifications: Vec::new(),
        direct_options: None,
        workspace_header,
        prerequisites,
        required_by,
        available_through: available_through(projection, record, include_ancestry_evidence, limit)?,
        incoming,
        outgoing,
        ancestry_feat_pools,
        access_pools,
        pool_preview,
    })
}

struct EntryInput {
    key: RecordKey,
    witnesses: Vec<String>,
    routes: Vec<ProgressionAccessOccurrenceView>,
}

fn path_page(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    direction: ProgressionPathDirection,
    offset: usize,
    limit: usize,
    options: graph::Options<'_>,
) -> AppServiceResult<ProgressionPageView> {
    let source_direction = match direction {
        ProgressionPathDirection::Incoming => SourceRelationshipDirection::Incoming,
        ProgressionPathDirection::Outgoing => SourceRelationshipDirection::Outgoing,
    };
    let page = retrieval.read_progression_paths(
        key,
        source_direction,
        (offset, limit),
        options.browse_selections,
        options.choices,
    )?;
    // Continue after the raw slice, even when every grant on it is excluded.
    let next_offset = page.has_more.then_some(offset + page.entries.len());
    let hide_grants = options.membership_only && direction == ProgressionPathDirection::Outgoing;
    let mut fields = Vec::new();
    let mut terms = BTreeMap::new();
    let mut members = Vec::with_capacity(page.entries.len());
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
                    evidence,
                    mechanism,
                    ancestry_trait,
                    target_level,
                    authored_target,
                    receipt,
                    ..
                } => {
                    if direction == ProgressionPathDirection::Outgoing
                        && let (Some(filter), Some(award)) =
                            (options.contributions, receipt.as_ref())
                        && !filter.permits_receipt(&award.receipt)
                    {
                        continue;
                    }
                    if hide_grants && kind.is_grant() {
                        continue;
                    }
                    let (provider, target) = match direction {
                        ProgressionPathDirection::Incoming => (&entry.record_key, key),
                        ProgressionPathDirection::Outgoing => (key, &entry.record_key),
                    };
                    if let Some(AccessMechanism::ArchetypeFeat { evidence, .. }) =
                        mechanism.as_deref()
                        && !fields.contains(&evidence.field)
                    {
                        fields.push(evidence.field.clone());
                    }
                    let (facts, route_level, evidence) = occurrence::indexed_facts(
                        kind,
                        mechanism.as_deref(),
                        evidence.as_ref(),
                        authored_target.as_ref().unwrap_or(target),
                        receipt.as_ref().and_then(|r| r.timing.earliest_level),
                        ancestry_trait.as_deref(),
                        &id,
                    )
                    .ok_or_else(|| {
                        graph::invalid_artifact("path has incomplete access evidence")
                    })?;
                    let mut route = occurrence::occurrence(
                        provider,
                        target,
                        &id,
                        target_level,
                        facts,
                        route_level,
                        evidence,
                    );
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
                    route.notes = notes;
                    if let Some(receipt) = receipt {
                        terms.insert(route.id.clone(), page::Terms::Award(receipt));
                    } else if let Some(mechanism) = mechanism {
                        terms.insert(route.id.clone(), page::Terms::Access(mechanism));
                    }
                    access.push(route);
                }
            }
        }
        // A granted neighbor can independently require this member.
        if direction == ProgressionPathDirection::Outgoing
            && witnesses.is_empty()
            && access.is_empty()
        {
            continue;
        }
        members.push(EntryInput {
            key: entry.record_key,
            witnesses,
            routes: access,
        });
    }
    render_page(
        retrieval,
        members,
        next_offset,
        None,
        page::Selection {
            offers: fields,
            terms,
            ..Default::default()
        },
    )
}

fn available_through(
    projection: &mut access::Projection<'_>,
    record: &SourceRecordSummary,
    include_ancestry_evidence: bool,
    limit: usize,
) -> AppServiceResult<ProgressionAvailableThroughView> {
    Ok(ProgressionAvailableThroughView {
        choices: Vec::new(),
        access_providers: access::reverse(projection, record, 0, limit)?,
        ancestry_routes: if projection.graph.choices.is_some() {
            Default::default()
        } else {
            access::ancestry_routes(projection, record, 0, include_ancestry_evidence, limit)?
        },
    })
}

fn dependents(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionPageView> {
    let page = retrieval.read_prerequisite_dependents(key, offset, limit)?;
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
    projection: &mut access::Projection<'_>,
    record: &SourceRecordSummary,
    pool: ProgressionPoolId,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionPoolPageView> {
    let retrieval = projection.retrieval;
    let page = match &pool {
        ProgressionPoolId::Ancestry { trait_key } => {
            let pool_access = verify_heritage_feat_pool(retrieval, record, trait_key)?;
            access::heritage_feat_page(projection, record, &pool_access, offset, limit)?
        }
        ProgressionPoolId::Access { access_pool } => {
            access::from_pool(projection, record, *access_pool, offset, limit)?
        }
    };
    Ok(ProgressionPoolPageView { pool, page })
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
        if let ProgressionRequirementBody::Companion { capability } = &node.body {
            capabilities.insert(*capability);
        }
        add_companion_capabilities(node.children(), capabilities);
    }
}

fn companion_capabilities(
    result: &ProgressionResult,
    mut capabilities: BTreeSet<CompanionCapability>,
) -> BTreeSet<CompanionCapability> {
    fn page(page: &ProgressionPageView, capabilities: &mut BTreeSet<CompanionCapability>) {
        for entry in &page.entries {
            add_companion_capabilities(&entry.requirements, capabilities);
            for route in &entry.routes {
                add_route_companion_capabilities(route, capabilities);
            }
        }
    }
    match result {
        ProgressionResult::Overview(overview) => {
            add_companion_capabilities(&overview.prerequisites, &mut capabilities);
            page(&overview.required_by, &mut capabilities);
        }
        ProgressionResult::SearchMatches(_) | ProgressionResult::DirectOptions { .. } => {}
        ProgressionResult::Prerequisites { prerequisites }
        | ProgressionResult::GraphRoot { prerequisites, .. } => {
            add_companion_capabilities(prerequisites, &mut capabilities);
        }
        ProgressionResult::RequiredBy { page: entries } => page(entries, &mut capabilities),
        // Access projections already collected ordinary and route capabilities.
        ProgressionResult::AncestryRoutes { .. }
        | ProgressionResult::AvailableThrough(_)
        | ProgressionResult::AccessProviders { .. }
        | ProgressionResult::Pool(_) => {}
        ProgressionResult::Graph { page: graph, .. } => {
            for entry in graph.dependents.iter().chain(&graph.record_routes) {
                add_companion_capabilities(&entry.requirements, &mut capabilities);
            }
            for access in graph
                .links
                .iter()
                .filter_map(|link| link.route.occurrence())
                .chain(graph.record_routes.iter().flat_map(|entry| &entry.routes))
            {
                add_route_companion_capabilities(access, &mut capabilities);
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
        selection: None,
        option_count: None,
        qualifications: vec![],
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
                            .or_insert(Some(key));
                    }
                });
                // One authored name can refer to multiple qualifying variants.
                // Progression exposes each destination, and Read keeps that name as prose.
                for ((start, end), candidate) in spans {
                    let Some(record_key) = candidate else {
                        continue;
                    };
                    let Some(fragment) = text.get(start..end) else {
                        continue;
                    };
                    let title = titles.get(record_key);
                    let written_name = fragment;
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
    let spell_advancement = retrieval.has_spell_advancement(source.key())?;
    Ok(Some(RecordProgressionHintView {
        spell_advancement,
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

fn record_summaries<'a>(
    retrieval: &AtlasRetrievalService,
    keys: impl IntoIterator<Item = &'a RecordKey>,
) -> AppServiceResult<BTreeMap<RecordKey, SourceRecordSummary>> {
    let keys = keys
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record))
        .collect())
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

fn record_identity(record: &SourceRecordSummary) -> atlas_app_model::ProgressionRecordIdentityView {
    use atlas_app_model::ProgressionSourceCategory as Category;
    let kind = record
        .root_kind
        .as_deref()
        .or_else(|| record.source_type.as_value().map(String::as_str))
        .unwrap_or("record");
    let category = match kind {
        "background" => Category::CharacterBackground,
        "class" => Category::Class,
        "class_feature" => Category::ClassFeature,
        "ancestry" => Category::Ancestry,
        "heritage" => Category::Heritage,
        "ancestry_feat" | "bonus_feat" | "general_feat" | "class_feat" | "skill_feat" | "feat" => {
            Category::Feat
        }
        _ => Category::Other,
    };
    atlas_app_model::ProgressionRecordIdentityView {
        spell_rank: spell_rank(record),
        category,
        kind: crate::projection::kind_label(kind),
        source: record
            .publication_title
            .as_value()
            .filter(|title| !title.is_empty())
            .unwrap_or(&record.pack_label)
            .clone(),
    }
}

fn navigation(
    key: &RecordKey,
    retrieval: &AtlasRetrievalService,
) -> atlas_app_model::RecordNavigationView {
    crate::definitions::record_navigation(key.clone(), Vec::new(), retrieval.source_fingerprint())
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
    let next_offset = has_more.then_some(offset + members.len());
    let members = members
        .into_iter()
        .map(|(key, witnesses)| EntryInput {
            key,
            witnesses,
            routes: Vec::new(),
        })
        .collect();
    render_page(retrieval, members, next_offset, subject, Default::default())
}

fn render_page(
    retrieval: &AtlasRetrievalService,
    mut members: Vec<EntryInput>,
    next_offset: Option<usize>,
    subject: Option<&str>,
    mut selection: page::Selection,
) -> AppServiceResult<ProgressionPageView> {
    selection.expandable_neighbors = true;
    selection.neighbors = members.iter().map(|row| row.key.clone()).collect();
    let mut inputs = qualification::project(
        retrieval,
        members.iter_mut().flat_map(|row| &mut row.routes),
        selection,
    )?;
    let mut entries = Vec::with_capacity(members.len());
    for EntryInput {
        key,
        witnesses: evidence,
        routes,
    } in members
    {
        let summary = inputs.summaries.get(&key).ok_or_else(|| {
            atlas_search::SearchError::artifact_contract_violation(
                "Progression target disappeared.",
            )
        })?;
        let title = record_title(summary);
        let identity = Some(record_identity(summary));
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
            actions: vec![],
            visit_scope: None,
            option_count: None,
            qualifications: Vec::new(),
            facts: Vec::new(),
            identity,
            navigation: navigation(&key, retrieval),
            title,
            level,
            has_prerequisite_dependents: inputs
                .projection
                .branches
                .get(&key)
                .is_some_and(|branch| branch.has_dependents),
            requirements,
            routes,
            witnesses,
            condensable_match,
        });
    }
    Ok(ProgressionPageView {
        prompts: inputs.prompts,
        entries,
        next_offset,
    })
}

struct RequirementProjection<'a> {
    retrieval: &'a AtlasRetrievalService,
    records: BTreeMap<RecordKey, ProgressionRecord>,
    titles: BTreeMap<RecordKey, String>,
    identities: BTreeMap<RecordKey, atlas_app_model::ProgressionRecordIdentityView>,
    branches: BTreeMap<RecordKey, PrerequisiteBranches>,
}

impl<'a> RequirementProjection<'a> {
    fn load(retrieval: &'a AtlasRetrievalService, keys: &[RecordKey]) -> AppServiceResult<Self> {
        Ok(Self::load_selected(
            retrieval,
            keys,
            BTreeSet::new(),
            BTreeMap::new(),
            BTreeSet::new(),
        )?
        .0)
    }

    fn load_selected(
        retrieval: &'a AtlasRetrievalService,
        keys: &[RecordKey],
        mut named: BTreeSet<RecordKey>,
        mut summaries: BTreeMap<RecordKey, SourceRecordSummary>,
        expandable: BTreeSet<RecordKey>,
    ) -> AppServiceResult<(Self, BTreeMap<RecordKey, SourceRecordSummary>)> {
        let records = retrieval.read_progressions(keys)?;
        let targets = prerequisite_targets(records.values());
        named.extend(targets.iter().cloned());
        named.retain(|key| !summaries.contains_key(key));
        summaries.extend(record_summaries(retrieval, &named)?);
        let titles = targets
            .iter()
            .filter_map(|key| Some((key.clone(), summaries.get(key)?.name.as_value()?.clone())))
            .collect();
        let identities = targets
            .iter()
            .filter_map(|key| Some((key.clone(), record_identity(summaries.get(key)?))))
            .collect();
        let branch_keys = targets
            .into_iter()
            .chain(expandable)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let branches = retrieval.prerequisite_branches(&branch_keys)?;
        Ok((
            Self {
                retrieval,
                records,
                titles,
                identities,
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
) -> AppServiceResult<Vec<(Option<RecordKey>, String, RequirementLabel)>> {
    let owners = occurrences.keys().cloned().collect::<Vec<_>>();
    let records = retrieval.read_progressions(&owners)?;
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
                    leaves.push((owner, key, expression));
                }
            });
        }
    }
    let titles = prerequisite_titles(retrieval, &linked.into_iter().collect::<Vec<_>>())?;
    let mut projected = BTreeSet::new();
    Ok(leaves
        .into_iter()
        .map(|(owner, key, expression)| {
            let mut view = requirement_label(expression, &titles);
            if projected.insert(key) {
                let mut fact = requirement_facts::body(expression);
                // Finder describes the shared subject. Individual leaves keep
                // their source qualification and locator in the proof tree.
                if let ProgressionRequirementBody::Casting {
                    requirement: CastingRequirement::NamedSpell { qualification, .. },
                } = &mut fact
                {
                    *qualification = None;
                }
                view.fact = Some(fact);
            }
            (
                expression.subject_context(owner).cloned(),
                key.clone(),
                view,
            )
        })
        .collect())
}

fn flat_requirements(tree: &[ProgressionRequirementView]) -> Option<&[ProgressionRequirementView]> {
    let [root] = tree else { return None };
    let leaves = match &root.body {
        ProgressionRequirementBody::AllOf { children } => children.as_slice(),
        ProgressionRequirementBody::AnyOf { .. } => return None,
        _ => tree,
    };
    leaves
        .iter()
        .all(|leaf| leaf.children().is_empty())
        .then_some(leaves)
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
    let leaves = flat_requirements(tree)?;
    leaves
        .iter()
        .any(|leaf| {
            leaf.path == witness.path
                && match subject {
                    Some(key) => leaf.subject_key.as_deref() == Some(key),
                    None => leaf.navigation.is_some(),
                }
        })
        .then(|| witness.path.clone())
}

fn requirement_views(
    record: &ProgressionRecord,
    projection: &RequirementProjection<'_>,
    graph_match: Option<&dyn Fn(&str) -> bool>,
) -> (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>) {
    render_requirements(
        &proof::requirements(&record.requirements),
        projection,
        graph_match,
    )
}

fn render_requirements(
    nodes: &[proof::Requirement<'_>],
    projection: &RequirementProjection<'_>,
    graph_match: Option<&dyn Fn(&str) -> bool>,
) -> (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>) {
    let mut rendered = RequirementViews::new(projection);
    let roots = rendered.nodes(nodes, graph_match, None);
    (group_requirements(roots), rendered.witnesses)
}

fn group_requirements(
    mut roots: Vec<ProgressionRequirementView>,
) -> Vec<ProgressionRequirementView> {
    if roots.len() > 1 {
        roots = vec![ProgressionRequirementView {
            option_count: None,
            destination: None,
            identity: None,
            label_is_summary: false,
            body: ProgressionRequirementBody::AllOf { children: roots },
            label: "All of".to_owned(),
            subject_key: None,
            link_suffix: None,
            path: "/requirements".to_owned(),
            navigation: None,
            has_prerequisites: false,
            shareable: false,
            source_location: None,
        }];
    }
    roots
}

struct RequirementViews<'a> {
    projection: &'a RequirementProjection<'a>,
    witnesses: Vec<ProgressionWitnessView>,
}

impl<'a> RequirementViews<'a> {
    fn new(projection: &'a RequirementProjection<'_>) -> Self {
        Self {
            projection,
            witnesses: Vec::new(),
        }
    }

    fn nodes(
        &mut self,
        nodes: &[proof::Requirement<'_>],
        graph_match: Option<&dyn Fn(&str) -> bool>,
        provider: Option<&RecordKey>,
    ) -> Vec<ProgressionRequirementView> {
        nodes
            .iter()
            .map(|node| {
                let mut view = self.node(node, graph_match);
                if let ProgressionRequirementBody::AllOf { children }
                | ProgressionRequirementBody::AnyOf { children } = &mut view.body
                {
                    *children = self.nodes(&node.children, graph_match, provider);
                } else {
                    view.source_location =
                        Some(crate::projection::content_location(node.locator.clone()));
                }
                if let (Some(provider), Some(terms)) = (provider, &node.alternative) {
                    qualification::show_alternative(&mut view, terms, provider);
                }
                view
            })
            .collect()
    }

    fn node(
        &mut self,
        node: &proof::Requirement<'_>,
        graph_match: Option<&dyn Fn(&str) -> bool>,
    ) -> ProgressionRequirementView {
        let expression = node.body;
        let path = node.path.as_str();
        use EntryCondition as Expr;
        let RequirementLabel {
            label,
            link_suffix,
            target,
            ..
        } = requirement_label(expression, &self.projection.titles);
        let body = requirement_facts::body(expression);
        let destination = target
            .as_ref()
            .map(|key| navigation(key, self.projection.retrieval));
        if graph_match.map_or(destination.is_some(), |matches| matches(path)) {
            self.witnesses.push(ProgressionWitnessView {
                path: path.to_owned(),
                alternative: node.below_any,
                retain_requirement: matches!(&body, ProgressionRequirementBody::Record{ qualification, .. } if !qualification.is_identity()) || matches!(
                    expression,
                    Expr::Test(EntryTest::Casting{
                        requirement: CastingRequirement::NamedSpell { access: Some(_), .. },
                        ..
                    })
                ) || matches!(
                    expression,
                    Expr::Test(EntryTest::BuildCondition{ condition, .. }) if condition.linked_choice_requires_qualification()
                ),
            });
        }
        let has_prerequisites = expression
            .linked_record()
            .and_then(|(key, _)| self.projection.branches.get(key))
            .is_some_and(|branch| branch.has_prerequisites);
        ProgressionRequirementView {
            option_count: None,
            destination: None,
            identity: target
                .as_ref()
                .and_then(|key| self.projection.identities.get(key))
                .cloned(),
            label_is_summary: false,
            label,
            link_suffix,
            path: path.to_owned(),
            subject_key: match expression.progression_subject(&node.locator.record) {
                Ok(Some(atlas_record::progression::ProgressionSubject::Requirement(key))) => {
                    Some(key)
                }
                _ => None,
            },
            navigation: destination,
            has_prerequisites,
            shareable: false,
            body,
            source_location: None,
        }
    }
}

struct RequirementLabel {
    alias: Option<String>,
    fact: Option<ProgressionRequirementBody>,
    label: String,
    link_suffix: Option<String>,
    target: Option<RecordKey>,
}

fn proficiency_subject_label(subject: &ProficiencySubject) -> std::borrow::Cow<'_, str> {
    let label: &str = match subject {
        ProficiencySubject::RestrictedLore { restriction } => restriction,
        ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => name,
        ProficiencySubject::SkillGroup { group } => match group {
            SkillGroup::AnySkill => "at least one skill",
            SkillGroup::AnyLore => "a Lore skill",
            SkillGroup::UndeadLore => "Lore about a specific type of undead",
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
        ProficiencySubject::Spellcasting => "spellcasting",
        ProficiencySubject::ClassDc { class } => {
            let mut name = class.clone();
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            return format!("{name} class DC").into();
        }
        ProficiencySubject::MartialFirearms => "martial firearms",
    };
    label.into()
}

fn attribute_name(attribute: Attribute) -> &'static str {
    match attribute {
        Attribute::Strength => "Strength",
        Attribute::Dexterity => "Dexterity",
        Attribute::Constitution => "Constitution",
        Attribute::Intelligence => "Intelligence",
        Attribute::Wisdom => "Wisdom",
        Attribute::Charisma => "Charisma",
    }
}

fn requirement_label(
    expression: &EntryCondition,
    titles: &BTreeMap<RecordKey, String>,
) -> RequirementLabel {
    use EntryCondition as Expr;
    let mut label = match expression {
        Expr::Not(inner) => format!("Not {}", requirement_label(inner, titles).label),
        Expr::All(_) => "All of".to_owned(),
        Expr::Any(_) => "Any of".to_owned(),
        Expr::Test(EntryTest::Record { label, .. }) => label.clone(),
        Expr::Test(EntryTest::Casting {
            requirement,
            evidence,
        }) => casting_label(requirement, evidence),
        Expr::Test(EntryTest::Proficiency { subject, minimum }) => {
            let subject = proficiency_subject_label(subject);
            let rank = proficiency_rank_label(*minimum);
            format!("{rank} in {subject}")
        }
        Expr::Test(EntryTest::DistinctSkillProficiencies {
            skills,
            minimums: [first, second],
        }) => {
            let first = proficiency_rank_label(*first);
            let second = proficiency_rank_label(*second).to_ascii_lowercase();
            match skills {
                DistinctSkillSet::ArcanaOrNature => {
                    format!("{first} in either Arcana or Nature and {second} in the other")
                }
                DistinctSkillSet::MagicalTraditions => format!(
                    "{first} in at least one of Arcana, Nature, Occultism, or Religion and {second} in at least one other"
                ),
            }
        }
        Expr::Test(EntryTest::AttributeMinimum { attribute, minimum }) => {
            format!("{} {minimum:+}", attribute_name(*attribute))
        }
        Expr::Test(EntryTest::Companion { label, .. }) => label.clone(),
        Expr::Test(EntryTest::BuildCondition { label, .. }) => label.clone(),
        Expr::Test(EntryTest::Unresolved { text }) => text.clone(),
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
    // Use the same title on forward and reverse visits, even when the
    // first source uses an older name or spells out the intrinsic trait.
    let alias = if let Expr::Test(EntryTest::Casting {
        requirement: CastingRequirement::NamedSpell {
            record_key, access, ..
        },
        evidence: CastingEvidence::NamedSpell { name, .. },
    }) = expression
    {
        let title = titles.get(record_key).unwrap_or(name);
        Some(std::mem::replace(
            &mut label,
            named_spell_label(title, *access),
        ))
    } else {
        None
    };
    RequirementLabel {
        alias,
        fact: None,
        label,
        link_suffix,
        target,
    }
}

fn qualified_requirement_suffix<'a>(
    expression: &EntryCondition,
    label: &'a str,
    title: &str,
) -> Option<&'a str> {
    if !matches!(
        expression,
        EntryCondition::Test(EntryTest::BuildCondition{ condition, .. })
            if condition.linked_choice_requires_qualification()
    ) {
        return None;
    }
    let (_, range) = expression.linked_record()?;
    let range = range?;
    let (name, suffix) = label.split_at_checked(range.end.checked_sub(range.start)?)?;
    (equal_case(name, title) && !suffix.is_empty()).then_some(suffix)
}

fn equal_case(first: &str, second: &str) -> bool {
    first
        .chars()
        .flat_map(char::to_lowercase)
        .eq(second.chars().flat_map(char::to_lowercase))
}

fn linked_name_range(
    expression: &EntryCondition,
    label: &str,
    title: &str,
) -> Option<std::ops::Range<usize>> {
    use std::ops::Range;

    let changed = |range: &Range<usize>| {
        label
            .get(range.clone())
            .is_some_and(|text| text != title && equal_case(text, title))
    };
    if let EntryCondition::Test(EntryTest::Casting {
        evidence:
            CastingEvidence::NamedSpell {
                label: Some(_),
                operand_range,
                text_range,
                ..
            },
        ..
    }) = expression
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

fn companion_edge(kind: RouteKind) -> atlas_app_model::CompanionEdgeView {
    use atlas_app_model::CompanionEdgeView;
    match kind {
        RouteKind::Choice => CompanionEdgeView::Choice,
        RouteKind::Grant => CompanionEdgeView::Grant,
        // The checked Leshy Companion boon offers the feat at level 2.
        RouteKind::SpecialChoice => CompanionEdgeView::SpecialChoice { level: 2 },
    }
}

fn companion_route(
    provider: &RecordKey,
    path: &[RouteStep],
    option: impl Fn(&RecordKey) -> Option<CompanionOptionView>,
) -> Option<CompanionRouteView> {
    let (last, preceding) = path.split_last()?;
    if &last.target != provider || path.windows(2).any(|pair| pair[0].target != pair[1].source) {
        return None;
    }
    let first = path.first()?;
    let mut steps = vec![option(&first.source)?];
    for edge in preceding {
        let mut step = option(&edge.target)?;
        step.incoming = Some(companion_edge(edge.kind));
        steps.push(step);
    }
    Some(CompanionRouteView {
        special: first.kind == RouteKind::SpecialChoice,
        steps,
        terminal: companion_edge(last.kind),
    })
}

fn companion_option(
    retrieval: &AtlasRetrievalService,
    summary: &SourceRecordSummary,
    label: Option<String>,
) -> Option<CompanionOptionView> {
    Some(CompanionOptionView {
        identity: Some(record_identity(summary)),
        incoming: None,
        navigation: navigation(&summary.key, retrieval),
        title: summary.name.as_value()?.clone(),
        contexts: Vec::new(),
        label,
        level: display_level(summary),
    })
}

fn companion_record(
    retrieval: &AtlasRetrievalService,
    summary: &SourceRecordSummary,
    provider: &CompanionProvider,
) -> Option<CompanionOptionView> {
    let mut record = companion_option(
        retrieval,
        summary,
        provider.notes.get(&provider.key).cloned(),
    )?;
    record.contexts = provider
        .contexts
        .iter()
        .map(|context| CompanionOptionContextView {
            label: context.label.clone(),
            navigation: context.owner.as_ref().map(|key| navigation(key, retrieval)),
        })
        .collect();
    Some(record)
}

fn companion_acquisition(
    retrieval: &AtlasRetrievalService,
    capabilities: BTreeSet<CompanionCapability>,
) -> AppServiceResult<Vec<CompanionAcquisitionView>> {
    if capabilities.is_empty() {
        return Ok(Vec::new());
    }
    let providers = retrieval.companion_providers(&capabilities)?;
    let keys = providers.values().flatten().flat_map(|provider| {
        std::iter::once(&provider.key).chain(
            provider
                .paths
                .iter()
                .flatten()
                .flat_map(|step| [&step.source, &step.target]),
        )
    });
    let summaries = record_summaries(retrieval, keys)?;

    Ok(providers
        .into_iter()
        .filter_map(|(capability, providers)| {
            let mut providers = providers
                .into_iter()
                .filter_map(|provider| {
                    let record =
                        companion_record(retrieval, summaries.get(&provider.key)?, &provider)?;
                    let routes = provider
                        .paths
                        .into_iter()
                        .filter_map(|path| {
                            companion_route(&provider.key, &path, |key| {
                                companion_option(
                                    retrieval,
                                    summaries.get(key)?,
                                    provider.notes.get(key).cloned(),
                                )
                            })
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

fn record_title(summary: &SourceRecordSummary) -> String {
    summary
        .name
        .as_value()
        .cloned()
        .unwrap_or_else(|| "Unnamed record".to_owned())
}

fn spell_rank(summary: &SourceRecordSummary) -> Option<u8> {
    (summary.level_basis == Some(atlas_domain::SourceLevelBasis::SpellRank))
        .then(|| numeric_level(summary))
        .flatten()
}

fn display_level(summary: &SourceRecordSummary) -> Option<u8> {
    // Search summaries also expose spell ranks through the numeric level field.
    // Only levels can describe the printed level of a progression subject.
    if summary.level_basis == Some(atlas_domain::SourceLevelBasis::SpellRank) {
        return None;
    }
    numeric_level(summary)
}

fn numeric_level(summary: &SourceRecordSummary) -> Option<u8> {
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

fn named_spell_label(title: &str, access: Option<atlas_domain::NamedSpellAccess>) -> String {
    use atlas_domain::{NamedSpellAccess, SpellGrant};
    match access {
        None => format!("Can cast {title}"),
        Some(NamedSpellAccess::FromSpellSlot) => format!("Can cast {title} from a spell slot"),
        Some(NamedSpellAccess::InRepertoire) => format!("{title} in your spell repertoire"),
        Some(NamedSpellAccess::Granted { grant }) => {
            let kind = match grant {
                SpellGrant::Bloodline => "a bloodline",
                SpellGrant::Curriculum => "a curriculum",
                SpellGrant::Devotion => "a devotion",
                SpellGrant::Domain => "a domain",
                SpellGrant::InitialRevelation => "an initial revelation",
                SpellGrant::Order => "an order",
                SpellGrant::Warden => "a warden",
            };
            format!("Has {title} as {kind} spell")
        }
    }
}

fn casting_label(requirement: &CastingRequirement, evidence: &CastingEvidence) -> String {
    match (requirement, evidence) {
        (
            _,
            CastingEvidence::Authored { label }
            | CastingEvidence::NamedSpell {
                label: Some(label), ..
            },
        ) => label.clone(),
        (
            CastingRequirement::NamedSpell { qualification, .. },
            CastingEvidence::NamedSpell { name, .. },
        ) => match qualification {
            Some(SpellQualification::Cantrip) => format!("Can cast the {name} cantrip"),
            Some(SpellQualification::Focus) => format!("Can cast the {name} focus spell"),
            None => format!("Can cast {name}"),
        },
        (CastingRequirement::FocusPool, _) => "Has a focus pool".to_owned(),
        (CastingRequirement::SpellSlots, _) => "Can cast spells from spell slots".to_owned(),
        (CastingRequirement::Spells, _) => "Can cast spells".to_owned(),
        (CastingRequirement::FocusSpells, _) => "Can cast focus spells".to_owned(),
        (CastingRequirement::SpellcastingClassFeature, _) => {
            "Has a spellcasting class feature".to_owned()
        }
        (CastingRequirement::Qualified { .. } | CastingRequirement::NamedSpell { .. }, _) => {
            "Reference unavailable".into()
        }
    }
}

#[cfg(test)]
pub(crate) fn graph_preparation() -> atlas_search::test_support::ReferencePreparation {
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
pub(crate) fn open_graph_fixture(
    records: Vec<atlas_search::test_support::SourceArtifactRecordInput>,
) -> (
    AtlasRetrievalService,
    atlas_search::test_support::FixtureArtifact,
) {
    use atlas_search::test_support::{input, open_input_fixture};
    let mut input = input(records, false);
    input.context.reference_preparation = Some(graph_preparation());
    let preparation = input.context.preparation_sha256().unwrap();
    for entry in &mut input.records {
        entry.preparation_context_hash.clone_from(&preparation);
    }
    open_input_fixture(input).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::TextRange;

    #[test]
    fn companion_routes_preserve_each_endpoint_and_action_once() {
        use atlas_app_model::CompanionEdgeView::{Choice, Grant, SpecialChoice};
        let key = |value| RecordKey::parse(value).unwrap();
        let provider = key("feats-srd:7y1BCJLrdk9mKXlc");
        let druid = key("classes:7s57JDCaiYYCAdFx");
        let order = key("classfeatures:8STJEFVJISujgpMR");
        let leaf = key("classfeatures:u4nlOzPj2WHkIj9l");
        let boon = key("pathfinder-society-boons:Mu5GQ9ZEz3geAYxK");
        let edge = |source: &RecordKey, target: &RecordKey, kind| RouteStep {
            source: source.clone(),
            target: target.clone(),
            kind,
        };
        let project = |path: &[RouteStep]| {
            companion_route(&provider, path, |key| {
                Some(CompanionOptionView {
                    identity: None,
                    navigation: crate::definitions::record_navigation(
                        key.clone(),
                        Vec::new(),
                        "fixture",
                    ),
                    title: "Option".to_owned(),
                    level: None,
                    label: None,
                    contexts: Vec::new(),
                    incoming: None,
                })
            })
        };
        let path = [
            edge(&druid, &order, RouteKind::Grant),
            edge(&order, &leaf, RouteKind::Choice),
            edge(&leaf, &provider, RouteKind::Grant),
        ];
        for (path, expected) in [
            (
                &path[..],
                vec![
                    (druid.to_string(), None),
                    (order.to_string(), Some(Grant)),
                    (leaf.to_string(), Some(Choice)),
                ],
            ),
            (&path[2..], vec![(leaf.to_string(), None)]),
        ] {
            let projected = project(path).unwrap();
            assert!(!projected.special);
            assert_eq!(projected.terminal, Grant);
            assert_eq!(
                projected
                    .steps
                    .iter()
                    .map(|step| (step.navigation.record_key.clone(), step.incoming))
                    .collect::<Vec<_>>(),
                expected
            );
        }
        let special = project(&[edge(&boon, &provider, RouteKind::SpecialChoice)]).unwrap();
        assert!(special.special);
        assert_eq!(special.steps.len(), 1);
        assert_eq!(special.steps[0].navigation.record_key, boon.to_string());
        assert_eq!(special.terminal, SpecialChoice { level: 2 });
        assert!(project(&path[..2]).is_none());
        assert!(project(&[path[0].clone(), path[2].clone()]).is_none());
    }

    #[test]
    fn record_hint_includes_admitted_declarations_but_only_verified_classes_schedule_grants() {
        use atlas_search::{
            GetRecordRequest,
            test_support::{open_source_fixture, record},
        };
        use serde_json::json;

        let fighter = atlas_record::progression::class_sources::CLASSES
            .iter()
            .find(|class| class.slug == "fighter")
            .unwrap();
        for (admitted, verified) in [(false, false), (true, false), (true, true)] {
            let mut class = record(
                "classes",
                "Item",
                json!({
                    "_id": fighter.id, "name": "Fighter", "type": "class",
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
            if verified {
                // Simulate the reviewed class identity at the indexed-reader boundary.
                class.content_hash = fighter.sha256.into();
            }
            let isolated = record(
                "classfeatures",
                "Item",
                json!({
                    "_id": "isolatedfeat0001", "name": "Isolated Feature", "type": "feat",
                    "system": {"category": "classfeature", "level": {"value": 1}}
                }),
            );
            let records = vec![class, feature, isolated];
            let (retrieval, _artifact) = if admitted {
                open_graph_fixture(records)
            } else {
                open_source_fixture(records, false).unwrap()
            };
            let has_hint = |key: &RecordKey| {
                let detail = retrieval
                    .get_record(GetRecordRequest {
                        record_key: key,
                        selected_content: &[],
                    })
                    .unwrap()
                    .unwrap();
                record_hint(&retrieval, &detail.source).unwrap().is_some()
            };
            let key = "classfeatures:grantedfeat00001".parse().unwrap();
            assert!(!has_hint(
                &"classfeatures:isolatedfeat0001".parse().unwrap()
            ));
            // A declared award is sufficient for a hint, but does not establish a schedule.
            assert_eq!(
                has_hint(&key),
                admitted,
                "PF2e declared {admitted}, reviewed class {verified}"
            );
            if admitted {
                use atlas_search::SourceRelationshipDirection::Incoming;
                let checked = retrieval
                    .checked_progression_grants(&key, Incoming)
                    .unwrap();
                let declared = retrieval
                    .read_declared_grant_paths(&key, Incoming, 0, 2)
                    .unwrap();
                assert_eq!(checked.len(), usize::from(verified));
                assert_eq!(declared.entries.len(), usize::from(!verified));
            }
        }
    }

    #[test]
    fn focused_progression_reads_keep_witnesses_on_the_same_generation_across_pages() {
        use crate::executor::RetrievalExecutor;
        use crate::test_support::fixture_worker_with_executor;
        use atlas_search::test_support::{input, prepare_input_fixture, record};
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
                records.push(feat(
                    146,
                    "First Aid".into(),
                    json!([{"value":"Wound Treatment 001"}]),
                ));
                records.push(feat(
                    147,
                    "Combined Care".into(),
                    json!([{"value":"Wound Treatment 001"},{"value":"Wound Treatment 002"}]),
                ));
                let mut input = input(records, false);
                input.context.reference_preparation = Some(graph_preparation());
                let preparation = input.context.preparation_sha256().unwrap();
                for entry in &mut input.records {
                    entry.preparation_context_hash.clone_from(&preparation);
                }
                Ok(prepare_input_fixture(input)?)
            },
        ));
        let service = &fixture.worker;
        let key: RecordKey = "feats:progression00000".parse().unwrap();
        let read = |read, expected_generation| {
            service
                .read_progression(
                    ProgressionRecordInput::Key(key.clone()),
                    read,
                    expected_generation,
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap()
        };

        let focused = read(ProgressionRead::Prerequisites {}, None);
        assert!(focused.prerequisite_branches.is_none());
        let ProgressionResult::Prerequisites { prerequisites } = focused.result else {
            panic!("expected a prerequisite tree");
        };
        assert_eq!(prerequisites[0].label, "Trained in Medicine");
        let focused_metrics = service.last_read_metrics();
        assert_eq!(focused_metrics.source_body_decodes, 0);

        let overview = read(
            ProgressionRead::Overview {
                include_entry_requirements: false,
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

        let with_branches = |index: usize, read| {
            let view = service
                .read_progression_page(
                    ProgressionRecordInput::Key(
                        RecordKey::parse(&format!("feats:progression{index:05}")).unwrap(),
                    ),
                    read,
                    Some(focused.artifact_generation.clone()),
                    PageOptions {
                        list_page: true,
                        include_prerequisite_branches: true,
                        omit_companion_acquisition: true,
                        ..Default::default()
                    },
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap();
            let metrics = service.last_read_metrics();
            assert_eq!(metrics.source_body_decodes, 0);
            (view.prerequisite_branches.unwrap(), metrics.sql_statements)
        };
        let (one, first_cost) = with_branches(146, ProgressionRead::Prerequisites {});
        let (both, second_cost) = with_branches(147, ProgressionRead::Prerequisites {});
        let list = ProgressionRead::Overview {
            include_entry_requirements: false,
            include_first_pool: false,
            include_ancestry_evidence: false,
            include_workspace_header: true,
        };
        assert!(with_branches(146, list.clone()).0.is_empty());
        assert_eq!(with_branches(147, list).0, both);
        assert_eq!(with_branches(146, ProgressionRead::GraphRoot {}).0, one);
        assert_eq!(
            first_cost, second_cost,
            "one batch for all direct prerequisites"
        );
        assert_eq!(one.len(), 1);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0], one[0]);
        assert_eq!(both[1].record_key, "feats:progression00002");
        let facts = both[1].prerequisites[0].children();
        assert!(facts[0].has_prerequisites && facts[0].shareable);
        assert_eq!(facts[1].label, "Expert in Medicine");
        assert!(facts[1].shareable && facts[1].source_location.is_some());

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
                .all(|entry| entry.routes.is_empty())
        );
        assert_eq!(page.record_routes, overview.required_by.entries);

        let second = read(
            ProgressionRead::RequiredBy { offset: PAGE_SIZE },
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
            entry.requirements[0].children()[1].label,
            "Expert in Medicine"
        );
        assert_eq!(page.next_offset, Some(2 * PAGE_SIZE));

        let list = |read| {
            service.record_progression(
                ProgressionRequest {
                    visit_scope: None,
                    record_key: key.to_string(),
                    artifact_generation: focused.artifact_generation.clone(),
                    list_page: true,
                    read,
                },
                &ReadExecutionContext::uncancellable(),
            )
        };
        let ProgressionResult::Overview(overview) = list(ProgressionRead::Overview {
            include_entry_requirements: false,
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
            let ProgressionResult::RequiredBy { page } =
                list(ProgressionRead::RequiredBy { offset }).unwrap().result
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
        assert_eq!(
            list(ProgressionRead::RequiredBy { offset: 12 })
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::InvalidRequest
        );
        assert_eq!(
            service
                .read_progression(
                    ProgressionRecordInput::Key(key),
                    ProgressionRead::RequiredBy { offset: PAGE_SIZE },
                    Some("stale".into()),
                    &ReadExecutionContext::uncancellable()
                )
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }

    #[test]
    fn pool_pages_admit_only_aligned_continuations_within_the_selected_budget() {
        let read = |offset| ProgressionRead::AccessProviders {
            include_entry_requirements: false,
            offset,
        };
        for (list, limit) in [(true, 72), (false, 12)] {
            // The largest aligned offset still fits u32 but leaves no room for a full page.
            let last_aligned = u32::MAX as usize / limit * limit;
            for offset in [0, limit, limit * 2, last_aligned - limit] {
                assert_eq!(progression_page_limit(&read(offset), list).unwrap(), limit);
            }
            for invalid in [limit / 2, usize::MAX, last_aligned] {
                assert_eq!(
                    progression_page_limit(&read(invalid), list)
                        .unwrap_err()
                        .into_app_error()
                        .code,
                    AppErrorCode::InvalidRequest,
                    "limit {limit}, offset {invalid}"
                );
            }
        }
    }

    #[test]
    fn a_qualified_choice_links_only_the_verified_record_name() {
        use atlas_record::progression::{BuildCondition, ConditionReference, SelectionRequirement};
        let expression = EntryCondition::Test(EntryTest::BuildCondition {
            condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
                selector: atlas_domain::SelectedClassOption::BardMuse,
                option: ConditionReference {
                    record_key: "classfeatures:YMBsi4bndRAk5CX4".parse().unwrap(),
                },
            }),
            label: "maestro muse".into(),
            name_range: Some(TextRange { start: 3, end: 10 }),
        });
        assert_eq!(
            qualified_requirement_suffix(&expression, "maestro muse", "Maestro"),
            Some(" muse")
        );
        assert_eq!(
            qualified_requirement_suffix(&expression, "maestro muse", "Warrior"),
            None
        );
    }

    #[test]
    fn linked_spell_casing_uses_only_the_authored_name_span() {
        let label = "devotion spell (lay on hands)";
        let expression = EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key: "spells-srd:zNN9212H2FGfM7VS".parse().unwrap(),
                qualification: Some(SpellQualification::Focus),
                access: None,
            },
            evidence: CastingEvidence::NamedSpell {
                name: "Lay on Hands".into(),
                operand_range: TextRange {
                    start: 2,
                    end: 2 + label.len(),
                },
                text_range: TextRange { start: 18, end: 30 },
                label: Some(label.into()),
            },
        });
        let range = linked_name_range(&expression, label, "Lay on Hands").unwrap();
        let mut rendered = label.to_owned();
        rendered.replace_range(range, "Lay on Hands");
        assert_eq!(rendered, "devotion spell (Lay on Hands)");
        assert!(linked_name_range(&expression, label, "Healing Touch").is_none());
    }
}
