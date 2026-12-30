use crate::{AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    DiscoverFilterCountsRequest, DiscoverFilterEditorRequest, DiscoverFilterValuesRequest,
    FilterApplicabilityView, FilterCountsView, FilterDiscoveryContext, FilterEditorIntent,
    FilterEditorResponse, FilterEditorView, FilterValueListView, FilterValueOptionsView,
    FilterVocabularyScope, ProgressionFromRecordView,
};
use atlas_domain::{
    QueryCapability, QueryFacetOutcome, QueryFieldCounts, QueryPredicate, RecordKey,
};
use atlas_search::{
    DiscoverFilterCountsRequest as SearchCounts,
    DiscoverFilterValueCountsRequest as SearchValueCounts,
    DiscoverFilterValuesRequest as SearchValues,
    DiscoverFilterVocabularyRequest as SearchVocabulary, FilterDiscoveryContext as SearchContext,
    RecordScope,
};

#[derive(Debug, Clone)]
pub struct CliFilterValuesRequest {
    pub field: &'static atlas_domain::QueryFieldDefinition,
    pub context: FilterDiscoveryContext,
    pub clause_id: Option<String>,
    pub text: Option<String>,
    pub offset: usize,
    pub limit: usize,
}
pub struct CliFilterValues {
    pub counts: QueryFieldCounts,
    pub values: Option<FilterValueOptionsView>,
}
pub fn discover_filter_fields() -> AppServiceResult<QueryCapability> {
    Ok(atlas_search::discover_filter_fields()?)
}
pub fn filter_field_definition(
    id: &str,
) -> AppServiceResult<&'static atlas_domain::QueryFieldDefinition> {
    Ok(atlas_search::filter_field_definition(id)?)
}
impl AtlasAppService {
    pub fn discover_filter_editor(
        &self,
        request: DiscoverFilterEditorRequest,
    ) -> AppServiceResult<FilterEditorView> {
        self.editor(request, &ReadExecutionContext::uncancellable())
    }

    pub fn filter_editor(
        &self,
        intent: FilterEditorIntent,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<FilterEditorResponse> {
        execution.check()?;
        match intent {
            FilterEditorIntent::Editor(request) => self
                .editor(*request, execution)
                .map(|editor| FilterEditorResponse::Editor(Box::new(editor))),
            FilterEditorIntent::Applicability(request) => {
                let check = execution.clone();
                self.with_retrieval(execution, move |retrieval| {
                    let artifact_generation =
                        check_generation(retrieval, Some(&request.expected_artifact_generation))?;
                    let mut excluded_field_ids = excluded_fields(retrieval, &request.expression)?;
                    check.check()?;
                    if excluded_field_ids.is_empty()
                        && let Some(kind) = &request.fallback_kind
                    {
                        excluded_field_ids = excluded_fields(retrieval, kind)?;
                    }
                    check.check()?;
                    Ok(FilterEditorResponse::Applicability(
                        FilterApplicabilityView {
                            artifact_generation,
                            excluded_field_ids,
                        },
                    ))
                })
            }
        }
    }

    fn editor(
        &self,
        request: DiscoverFilterEditorRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<FilterEditorView> {
        // Editor metadata describes the global executable catalog. Invalid current
        // criteria must not prevent discovering the controls needed to repair them.
        self.with_retrieval(execution, move |retrieval| {
            let generation =
                check_generation(retrieval, request.expected_artifact_generation.as_deref())?;
            let presentations =
                crate::relationship_search::presentations(retrieval, request.filter.as_ref())?;
            let catalog = atlas_search::discover_filter_fields()?;
            let editor = crate::discovery::filter_editor_view(catalog, generation, presentations)?;
            let filter = request
                .filter
                .as_ref()
                .filter(|filter| retrieval.validate_filter(filter).is_ok());
            let mut editor = enrich_editor(retrieval, editor, filter)?;
            if let Some(predicate) = request.filter.as_ref() {
                let batch = retrieval.progression_from_records(predicate)?;
                editor.progression_from_records =
                    batch
                        .records
                        .into_iter()
                        .map(|record| ProgressionFromRecordView {
                            title: Some(
                                record
                                    .name
                                    .as_value()
                                    .cloned()
                                    .unwrap_or_else(|| record.key.to_string()),
                            ),
                            source: Some(
                                record
                                    .publication_title
                                    .as_value()
                                    .cloned()
                                    .unwrap_or(record.pack_label),
                            ),
                            record_key: record.key,
                        })
                        .chain(batch.missing.into_iter().map(|record_key| {
                            ProgressionFromRecordView {
                                record_key,
                                title: None,
                                source: None,
                            }
                        }))
                        .collect();
            }
            if request.include_search_toolbar {
                editor.search_toolbar = Some(crate::search_toolbar::resolve(&editor, filter));
            }
            Ok(editor)
        })
    }
    pub fn discover_cli_filter_group(
        &self,
        group: String,
    ) -> AppServiceResult<Option<FilterEditorView>> {
        self.with_retrieval(&ReadExecutionContext::uncancellable(), move |retrieval| {
            let mut catalog = atlas_search::discover_filter_fields()?;
            if !crate::discovery::select_filter_group(&mut catalog, &group) {
                return Ok(None);
            }
            let editor = crate::discovery::filter_editor_view(
                catalog,
                retrieval.artifact_generation()?,
                vec![],
            )?;
            enrich_editor(retrieval, editor, None).map(Some)
        })
    }

    pub fn discover_cli_filter_values(
        &self,
        request: CliFilterValuesRequest,
    ) -> AppServiceResult<CliFilterValues> {
        let execution = ReadExecutionContext::uncancellable();
        let context = context_parts(request.context)?;
        self.with_workspace(&execution, move |workspace| {
            let (keys, _) = context.admit(workspace)?;
            let r = workspace.retrieval_mut();
            let context = context.search(&keys, context.search_profile.as_ref());
            let field = request.field.id.as_str();
            let clause_id = request.clause_id.as_deref();
            let counts = required_facet(r.discover_filter_counts(SearchCounts {
                field,
                clause_id,
                context,
            })?)?;
            let values = if matches!(
                request.field.field_type,
                atlas_domain::QueryFieldType::Number | atlas_domain::QueryFieldType::Collection
            ) {
                None
            } else {
                let values = required_facet(r.discover_filter_values(SearchValues {
                    only_matching: false,
                    field,
                    clause_id,
                    context,
                    text: request.text.as_deref(),
                    offset: request.offset,
                    limit: request.limit,
                })?)?;
                Some(crate::definition_values::options(r, values)?)
            };
            Ok(CliFilterValues { counts, values })
        })
    }
    pub fn discover_filter_values(
        &self,
        request: DiscoverFilterValuesRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<FilterValueListView> {
        execution.check()?;
        let projection_execution = execution.clone();
        let (context, field_id, clause_id, text, offset, limit, only_matching, picker) =
            match request {
                DiscoverFilterValuesRequest::Contextual {
                    only_matching,
                    context,
                    field_id,
                    clause_id,
                    text,
                    offset,
                    limit,
                } => (
                    context,
                    field_id,
                    clause_id,
                    text,
                    offset,
                    limit,
                    only_matching,
                    None,
                ),
                DiscoverFilterValuesRequest::Picker {
                    context,
                    field_id,
                    clause_id,
                    text,
                    offset,
                    limit,
                    selected_values,
                } => (
                    context,
                    field_id,
                    clause_id,
                    text,
                    offset,
                    limit,
                    true,
                    Some(selected_values),
                ),
                DiscoverFilterValuesRequest::Vocabulary {
                    expected_artifact_generation,
                    scope: vocabulary_scope,
                    field_id,
                    text,
                    offset,
                    limit,
                    selected_values,
                } => {
                    return self.with_workspace(execution, move |workspace| {
                        let artifact_generation = check_generation(
                            workspace.retrieval(),
                            expected_artifact_generation.as_deref(),
                        )?;
                        let keys = match &vocabulary_scope {
                            FilterVocabularyScope::Artifact => None,
                            FilterVocabularyScope::SavedList { list_ref } => {
                                scoped_list_keys(workspace, Some(list_ref))?
                            }
                        };
                        let retrieval = workspace.retrieval_mut();
                        let values = retrieval.discover_filter_vocabulary(SearchVocabulary {
                            field: &field_id,
                            scope: scope(&keys),
                            text: text.as_deref(),
                            offset,
                            limit,
                            selected_values: &selected_values,
                        })?;
                        projection_execution.check()?;
                        Ok(FilterValueListView::Vocabulary {
                            artifact_generation,
                            search_profile: None,
                            scope: vocabulary_scope,
                            values: crate::definition_values::vocabulary(retrieval, values)?,
                        })
                    });
                }
            };
        let context = context_parts(*context)?;
        self.with_workspace(execution, move |workspace| {
            let (keys, generation) = context.admit(workspace)?;
            let retrieval = workspace.retrieval_mut();
            let resolved =
                retrieval.resolve_search_profile(context.search_profile.as_ref(), false)?;
            let outcome = retrieval.discover_filter_values(SearchValues {
                only_matching,
                field: &field_id,
                clause_id: clause_id.as_deref(),
                context: context.search(&keys, None),
                text: text.as_deref(),
                offset,
                limit,
            })?;
            projection_execution.check()?;
            let outcome = match (outcome, picker) {
                (QueryFacetOutcome::Available { value }, _) => QueryFacetOutcome::Available {
                    value: crate::definition_values::options(retrieval, value)?,
                },
                (QueryFacetOutcome::Unavailable { reason }, None) => {
                    QueryFacetOutcome::Unavailable { reason }
                }
                (QueryFacetOutcome::Unavailable { .. }, Some(selected_values)) => {
                    // Vocabulary is independent of the expression and connection.
                    // Keep the saved-list boundary in this same admitted session.
                    let keys =
                        if context.connection_scope.is_some() && context.spell_offer.is_none() {
                            scoped_list_keys(workspace, context.list_ref.as_deref())?
                        } else {
                            keys
                        };
                    let retrieval = workspace.retrieval_mut();
                    let values = retrieval.discover_filter_vocabulary(SearchVocabulary {
                        field: &field_id,
                        scope: scope(&keys),
                        text: text.as_deref(),
                        offset,
                        limit,
                        selected_values: &selected_values,
                    })?;
                    projection_execution.check()?;
                    return Ok(FilterValueListView::Vocabulary {
                        artifact_generation: generation,
                        search_profile: Some(resolved),
                        scope: context
                            .list_ref
                            .map_or(FilterVocabularyScope::Artifact, |list_ref| {
                                FilterVocabularyScope::SavedList { list_ref }
                            }),
                        values: crate::definition_values::vocabulary(retrieval, values)?,
                    });
                }
            };
            Ok(FilterValueListView::Contextual {
                outcome,
                search_profile: resolved,
                artifact_generation: generation,
            })
        })
    }
    pub fn discover_filter_counts(
        &self,
        request: DiscoverFilterCountsRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<FilterCountsView> {
        execution.check()?;
        let context = context_parts(request.context)?;
        let projection_execution = execution.clone();
        self.with_workspace(execution, move |workspace| {
            let (keys, generation) = context.admit(workspace)?;
            let retrieval = workspace.retrieval_mut();
            let resolved =
                retrieval.resolve_search_profile(context.search_profile.as_ref(), false)?;
            let counts = retrieval.discover_filter_value_counts(SearchValueCounts {
                field: &request.field_id,
                clause_id: request.clause_id.as_deref(),
                values: &request.values,
                context: context.search(&keys, None),
            })?;
            projection_execution.check()?;
            Ok(FilterCountsView {
                counts,
                search_profile: resolved,
                artifact_generation: generation,
            })
        })
    }
}
fn applicable(field: &atlas_domain::QueryFieldDefinition, families: &[String]) -> bool {
    field.scope.is_some()
        || families.is_empty()
        || field.family_types.is_empty()
        || field
            .family_types
            .iter()
            .any(|family| families.contains(family))
}

fn excluded_fields(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    expression: &QueryPredicate,
) -> AppServiceResult<Vec<String>> {
    let valid = retrieval
        .validate_filter(expression)
        .is_ok()
        .then_some(expression);
    let families = editor_values(retrieval, "source.type", valid)?;
    Ok(atlas_search::field_definitions()?
        .filter(|field| crate::discovery::visible_field(field) && !applicable(field, &families))
        .map(|field| field.id.clone())
        .collect())
}

fn enrich_editor(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    mut editor: FilterEditorView,
    filter: Option<&QueryPredicate>,
) -> AppServiceResult<FilterEditorView> {
    let families = editor_values(retrieval, "source.type", filter)?;
    for field in editor.groups.iter_mut().flat_map(|group| &mut group.fields) {
        field.applicable = applicable(&field.definition, &families);
        if field.definition.id == "kind" {
            let packs = retrieval.journal_kind_packs()?;
            field.choices.extend(packs.iter().map(|(pack, _)| {
                let selector = format!("{}{pack}", atlas_domain::root_kind::JOURNAL_PACK_PREFIX);
                crate::kind_choices::choice(&selector, &packs)
            }));
        }
    }
    crate::definition_values::editor(retrieval, &mut editor)?;
    editor.sense_qualifiers = Some(
        retrieval
            .sense_qualifiers()?
            .into_iter()
            .map(|(sense, mut acuity, mut has_range)| {
                if let Some((_, fixed, unlimited)) =
                    atlas_foundry_model::generated::reference_definitions::SENSE_RULES
                        .iter()
                        .find(|(kind, _, _)| *kind == sense)
                {
                    if fixed.is_some() {
                        acuity = None;
                    }
                    has_range &= !unlimited;
                }
                atlas_app_model::SenseQualifierView {
                    sense,
                    acuity,
                    has_range,
                }
            })
            .collect(),
    );
    Ok(editor)
}

fn editor_values(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    field: &str,
    filter: Option<&QueryPredicate>,
) -> AppServiceResult<Vec<String>> {
    Ok(retrieval
        .matching_field_values(field, filter)?
        .into_iter()
        .filter_map(|value| match value {
            atlas_domain::QueryLiteral::String(value) => Some(value),
            _ => None,
        })
        .collect())
}
struct DiscoveryContext {
    spell_offer: Option<atlas_app_model::SpellSearchScope>,
    list_ref: Option<String>,
    filter: Option<QueryPredicate>,
    text: Option<String>,
    search_profile: Option<atlas_domain::SearchProfileId>,
    expected_generation: Option<String>,
    content_scope: atlas_domain::SearchContentScope,
    connection_scope: Option<atlas_app_model::SearchConnectionScope>,
}

impl DiscoveryContext {
    fn admit(
        &self,
        workspace: &mut atlas_runtime::WorkspaceRead,
    ) -> AppServiceResult<(Option<Vec<RecordKey>>, String)> {
        let generation =
            check_generation(workspace.retrieval(), self.expected_generation.as_deref())?;
        let mut keys = discovery_keys(
            workspace,
            self.list_ref.as_deref(),
            self.connection_scope.as_ref(),
        )?;
        if let Some(offer) = crate::progression::spell_search::resolve(
            workspace.retrieval(),
            self.spell_offer.as_ref(),
        )? {
            crate::connection_scope::intersect(&mut keys, offer.keys());
        }
        Ok((keys, generation))
    }

    // Browser callers check an explicit profile before validating the facet and
    // echo the admitted ID. Retrieval can then run with no profile requirement.
    fn search<'a>(
        &'a self,
        keys: &'a Option<Vec<RecordKey>>,
        search_profile: Option<&'a atlas_domain::SearchProfileId>,
    ) -> SearchContext<'a> {
        SearchContext {
            content_scope: self.content_scope,
            search_profile,
            text: self.text.as_deref(),
            scope: scope(keys),
            filter: self.filter.as_ref(),
        }
    }
}

fn context_parts(context: FilterDiscoveryContext) -> AppServiceResult<DiscoveryContext> {
    let list_ref = match &context {
        FilterDiscoveryContext::Filtered { .. } => None,
        FilterDiscoveryContext::SavedList { list_ref, .. } => Some(list_ref.clone()),
    };
    let (FilterDiscoveryContext::Filtered {
        spell_offer,
        filter,
        text,
        search_profile,
        expected_artifact_generation,
        search_content,
        connection_scope,
    }
    | FilterDiscoveryContext::SavedList {
        spell_offer,
        filter,
        text,
        search_profile,
        expected_artifact_generation,
        search_content,
        connection_scope,
        ..
    }) = context;
    if search_content.is_some() && text.as_deref().is_none_or(|text| text.trim().is_empty()) {
        return Err(crate::AppServiceError::invalid_request(
            "Search content requires a text query; omit it for browse or list discovery",
        ));
    }
    Ok(DiscoveryContext {
        spell_offer,
        list_ref,
        filter,
        text,
        search_profile,
        expected_generation: expected_artifact_generation,
        content_scope: search_content.unwrap_or_default(),
        connection_scope,
    })
}

fn discovery_keys(
    workspace: &mut atlas_runtime::WorkspaceRead,
    list_ref: Option<&str>,
    connection: Option<&atlas_app_model::SearchConnectionScope>,
) -> AppServiceResult<Option<Vec<RecordKey>>> {
    let connected = connection
        .map(|context| crate::connection_scope::resolve_connection_scope(workspace, context))
        .transpose()?
        .and_then(|scope| scope.keys);
    let list = scoped_list_keys(workspace, list_ref)?;
    Ok(match (list, connected) {
        (Some(list), Some(connected)) => {
            let allowed: std::collections::BTreeSet<_> = connected.into_iter().collect();
            Some(
                list.into_iter()
                    .filter(|key| allowed.contains(key))
                    .collect(),
            )
        }
        (list, connected) => list.or(connected),
    })
}
pub(crate) fn scoped_list_keys(
    workspace: &atlas_runtime::WorkspaceRead,
    list_ref: Option<&str>,
) -> AppServiceResult<Option<Vec<RecordKey>>> {
    let Some(list_ref) = list_ref else {
        return Ok(None);
    };
    let list = workspace
        .local_state()?
        .saved_lists()
        .record_keys(list_ref)?
        .ok_or_else(|| {
            crate::AppServiceError::new(
                atlas_app_model::AppErrorCode::SavedListNotFound,
                format!("saved list `{list_ref}` was not found"),
            )
        })?;
    Ok(Some(
        list.into_iter()
            .map(|item| {
                RecordKey::parse(&item)
                    .map_err(|e| crate::AppServiceError::invalid_request(e.to_string()))
            })
            .collect::<AppServiceResult<Vec<_>>>()?,
    ))
}
fn scope(keys: &Option<Vec<RecordKey>>) -> RecordScope<'_> {
    keys.as_deref()
        .map(RecordScope::Keys)
        .unwrap_or(RecordScope::All)
}

fn required_facet<T>(outcome: QueryFacetOutcome<T>) -> AppServiceResult<T> {
    match outcome {
        QueryFacetOutcome::Available { value } => Ok(value),
        QueryFacetOutcome::Unavailable {
            reason: atlas_domain::FacetUnavailableReason::TextContext,
        } => Err(crate::AppServiceError::invalid_request(
            "Filter discovery uses structured filters and saved-list scope. Omit the record-content query; --text searches filter-value names.",
        )),
        QueryFacetOutcome::Unavailable { reason } => {
            Err(crate::AppServiceError::invalid_request(format!(
                "Contextual discovery is unavailable for this condition ({reason:?}); query execution remains supported. Discover unscoped values without a target clause."
            )))
        }
    }
}

fn check_generation(
    retrieval: &atlas_search::AtlasRetrievalService,
    expected: Option<&str>,
) -> AppServiceResult<String> {
    let actual = retrieval.artifact_generation()?;
    if let Some(expected) = expected
        && expected != actual
    {
        return Err(crate::AppServiceError::artifact_generation_changed(
            expected,
            &actual,
            atlas_app_model::AppRecoverableAction::RefreshResults,
        ));
    }
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fixture_worker;

    #[test]
    fn raw_text_context_recovery_identifies_record_query_not_target_clause() {
        let error = required_facet::<()>(QueryFacetOutcome::Unavailable {
            reason: atlas_domain::FacetUnavailableReason::TextContext,
        })
        .unwrap_err();
        let error = error.into_app_error();
        assert_eq!(error.code, AppErrorCode::InvalidRequest);
        let message = error.message;
        assert!(
            message.contains("Omit the record-content query"),
            "{message}"
        );
        assert!(
            message.contains("--text searches filter-value names"),
            "{message}"
        );
    }

    #[test]
    fn explicit_discovery_scope_requires_text_and_legacy_browse_keeps_all() {
        let context = |text, search_content| FilterDiscoveryContext::Filtered {
            spell_offer: None,
            connection_scope: None,
            search_content,
            search_profile: None,
            expected_artifact_generation: None,
            filter: None,
            text,
        };
        for text in [None, Some(" ".into())] {
            for scope in [
                atlas_domain::SearchContentScope::All,
                atlas_domain::SearchContentScope::Core,
            ] {
                let Err(error) = context_parts(context(text.clone(), Some(scope))) else {
                    panic!("explicit scope accepted without text")
                };
                assert_eq!(error.into_app_error().code, AppErrorCode::InvalidRequest);
            }
        }
        assert_eq!(
            context_parts(context(None, None)).unwrap().content_scope,
            atlas_domain::SearchContentScope::All
        );
        assert_eq!(
            context_parts(context(
                Some("fire".into()),
                Some(atlas_domain::SearchContentScope::Core)
            ))
            .unwrap()
            .content_scope,
            atlas_domain::SearchContentScope::Core
        );
    }
    use atlas_app_model::{
        AppErrorCode, FilterOperandView, SearchCriteria, SearchPageRequest, SearchResultsRequest,
    };
    use serde_json::json;
    use std::collections::BTreeMap;

    fn editor_request() -> DiscoverFilterEditorRequest {
        DiscoverFilterEditorRequest {
            include_search_toolbar: false,
            expected_artifact_generation: None,
            filter: None,
        }
    }

    #[test]
    fn filter_editor_remains_available_to_repair_invalid_fields_and_choices() {
        let f = fixture_worker();
        let baseline = f.worker.discover_filter_editor(editor_request()).unwrap();
        for input in [
            json!({"kind":"compare","clause_id":"invalid","field":"invented.field","op":"eq","value":"example"}),
            json!({"kind":"in","clause_id":"invalid","field":"kind","values":["rule"]}),
        ] {
            let predicate: QueryPredicate = serde_json::from_value(input).unwrap();
            assert!(!{
                let filter = predicate.clone();
                f.worker
                    .with_retrieval(
                        &crate::ReadExecutionContext::uncancellable(),
                        move |reader| Ok(reader.validate_filter(&filter).is_ok()),
                    )
                    .unwrap()
            });
            let search_error = f
                .worker
                .search_page(
                    SearchResultsRequest {
                        spell_offer: None,
                        include_journal_pages: None,
                        include_summary_definitions: true,
                        result_detail: atlas_app_model::SearchResultDetail::Evidence,
                        connection_scope: None,
                        sort: None,

                        ranking: None,
                        search_profile: None,
                        criteria: SearchCriteria::ListRecords {
                            filter: Some(predicate.clone()),
                        },
                        page: SearchPageRequest {
                            number: 1,
                            size: 10,
                        },
                        expected_artifact_generation: None,
                    },
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap_err()
                .into_app_error();
            assert_eq!(search_error.code, AppErrorCode::FilterInvalid);
            let count_error = f
                .worker
                .discover_filter_counts(
                    DiscoverFilterCountsRequest {
                        context: FilterDiscoveryContext::Filtered {
                            spell_offer: None,
                            connection_scope: None,
                            search_content: None,
                            search_profile: None,
                            expected_artifact_generation: None,
                            filter: Some(predicate.clone()),
                            text: None,
                        },
                        field_id: "kind".into(),
                        clause_id: Some("invalid".into()),
                        values: vec![],
                    },
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap_err()
                .into_app_error();
            assert_eq!(count_error.code, AppErrorCode::FilterInvalid);
            assert_eq!(
                f.worker
                    .discover_filter_editor(DiscoverFilterEditorRequest {
                        filter: Some(predicate),
                        ..editor_request()
                    })
                    .unwrap(),
                baseline,
            );
        }
    }

    #[test]
    fn editor_narrows_product_controls_without_removing_repair_metadata() {
        let f = fixture_worker();
        let editor = f
            .worker
            .discover_filter_editor(DiscoverFilterEditorRequest {
                include_search_toolbar: false,
                expected_artifact_generation: None,
                filter: Some(
                    serde_json::from_value(
                        json!({"kind":"in","field":"kind","values":["creature"]}),
                    )
                    .unwrap(),
                ),
            })
            .unwrap();
        let fields: Vec<_> = editor
            .groups
            .iter()
            .flat_map(|group| &group.fields)
            .collect();
        assert!(
            !fields
                .iter()
                .any(|field| field.definition.path == "heritage.ancestry.uuid")
        );
        let hardness = fields
            .iter()
            .find(|field| field.definition.id == "hazard.hardness")
            .unwrap();
        assert!(!hardness.applicable);
        let kind = fields
            .iter()
            .find(|field| field.definition.id == "kind")
            .unwrap();
        assert!(
            kind.choices
                .iter()
                .any(|choice| choice.value
                    == atlas_domain::QueryLiteral::String("affliction".into()))
        );
        let duration = fields
            .iter()
            .find(|field| field.definition.id == "effect.duration.rounds")
            .unwrap();
        assert_eq!(
            duration
                .unit_fields
                .iter()
                .map(|f| (f.unit.as_str(), f.field_id.as_str()))
                .collect::<Vec<_>>(),
            [
                ("rounds", "effect.duration.rounds"),
                ("minutes", "effect.duration.minutes"),
                ("hours", "effect.duration.hours"),
                ("days", "effect.duration.days")
            ]
        );
        assert_eq!(duration.label, "Duration");
    }

    #[test]
    fn applicability_matches_root_editor_exclusions_and_uses_kind_only_for_empty_results() {
        let f = fixture_worker();
        let kind = json!({"kind":"in","field":"kind","values":["creature"]});
        let editor = f
            .worker
            .discover_filter_editor(DiscoverFilterEditorRequest {
                filter: Some(serde_json::from_value(kind.clone()).unwrap()),
                ..editor_request()
            })
            .unwrap();
        let mut expected: Vec<_> = editor
            .groups
            .iter()
            .flat_map(|group| &group.fields)
            .filter(|field| field.definition.scope.is_none() && !field.applicable)
            .map(|field| field.definition.id.clone())
            .collect();
        expected.sort();
        assert!(!expected.is_empty());
        let no_results = json!({"kind":"boolean_constant","value":false});
        for (expression, fallback_kind, expected_ids) in [
            (&no_results, None, vec![]),
            (&no_results, Some(&kind), expected.clone()),
            (&kind, Some(&no_results), expected),
        ] {
            let intent = serde_json::from_value(json!({
                "expression":expression, "fallback_kind":fallback_kind,
                "expected_artifact_generation": editor.artifact_generation,
            }))
            .unwrap();
            let response = f
                .worker
                .filter_editor(intent, &ReadExecutionContext::uncancellable())
                .unwrap();
            let FilterEditorResponse::Applicability(mut view) = response else {
                panic!("expected narrow response")
            };
            view.excluded_field_ids.sort();
            assert_eq!(view.artifact_generation, editor.artifact_generation);
            assert_eq!(view.excluded_field_ids, expected_ids);
        }
    }

    #[test]
    fn filter_hints_preserve_executable_fields_and_distinguish_authored_conditions() {
        let catalog = discover_filter_fields().unwrap();
        let editor =
            crate::discovery::filter_editor_view(catalog.clone(), String::new(), vec![]).unwrap();
        assert_eq!(catalog.version, editor.catalog_version);
        let definitions: BTreeMap<_, _> =
            catalog.fields.iter().map(|d| (d.id.as_str(), d)).collect();
        let fields: BTreeMap<_, _> = editor
            .groups
            .iter()
            .flat_map(|group| &group.fields)
            .map(|field| (field.definition.id.as_str(), field))
            .collect();
        for (&id, field) in &fields {
            assert_eq!(&field.definition, definitions[id]);
            assert_eq!(
                field.existing_only,
                matches!(
                    id,
                    "spell.defense.save" | "spell.damage" | "spell.duration_text"
                )
            );
            if field.definition.scope.is_some() {
                assert!(field.actor_metric.is_none());
            }
        }
        for id in ["spell.defense.save", "spell.damage", "spell.duration_text"] {
            assert!(fields[id].existing_only);
        }
        for id in [
            "spell.saving_throws",
            "spell.damage_types",
            "spell.duration.minutes",
        ] {
            assert!(!fields[id].existing_only);
        }
        let category = fields["campaign_feature.category"]
            .contextual_label
            .as_ref()
            .unwrap();
        assert_eq!(category.menu, "Category");
        assert_eq!(category.row, "Feature category");
        use atlas_app_model::{FilterMetricKind::*, FilterMetricMeasure::*};
        for (id, kind, entity, label, measure) in [
            (
                "abilities.str.modifier",
                Ability,
                "str",
                "Strength",
                Modifier,
            ),
            (
                "skills.athletics.modifier",
                Skill,
                "athletics",
                "Athletics",
                Modifier,
            ),
            (
                "skills.athletics.rank",
                Skill,
                "athletics",
                "Athletics",
                Rank,
            ),
        ] {
            let metric = fields[id].actor_metric.as_ref().unwrap();
            assert_eq!(metric.kind, kind);
            assert_eq!(metric.entity, entity);
            assert_eq!(metric.entity_label, label);
            assert_eq!(metric.measure, measure);
        }
    }

    #[test]
    fn filter_editor_operands_cover_the_real_executable_catalog() {
        use FilterOperandView::{List, Predicate, Range, Scalar, State};
        let f = fixture_worker();
        let editor = f.worker.discover_filter_editor(editor_request()).unwrap();
        let expected = BTreeMap::from([
            ("eq", Scalar),
            ("neq", Scalar),
            ("lt", Scalar),
            ("lte", Scalar),
            ("gt", Scalar),
            ("gte", Scalar),
            ("includes", Scalar),
            ("in", List),
            ("includes_any", List),
            ("includes_all", List),
            ("excludes_any", List),
            ("between", Range),
            ("state", State),
            ("exists", Predicate),
        ]);
        let mut seen = std::collections::BTreeSet::new();
        for field in editor.groups.iter().flat_map(|group| &group.fields) {
            for operator in &field.operators {
                let name = operator.operator.as_str();
                assert_eq!(
                    expected.get(name),
                    Some(&operator.operand),
                    "{} {name}",
                    field.definition.id
                );
                seen.insert(name);
            }
        }
        assert_eq!(seen, expected.keys().copied().collect());
        let includes = |values| {
            serde_json::from_value::<QueryPredicate>(json!({
                "kind":"set_match","field":"traits","op":"includes","values":values
            }))
            .unwrap()
        };
        assert!(
            f.worker
                .with_retrieval(
                    &crate::ReadExecutionContext::uncancellable(),
                    move |reader| Ok(reader.validate_filter(&includes(vec!["fire"])).is_ok())
                )
                .unwrap()
        );
        assert!(
            !f.worker
                .with_retrieval(
                    &crate::ReadExecutionContext::uncancellable(),
                    move |reader| Ok(reader
                        .validate_filter(&includes(vec!["fire", "magical"]))
                        .is_ok())
                )
                .unwrap()
        );
    }
}
