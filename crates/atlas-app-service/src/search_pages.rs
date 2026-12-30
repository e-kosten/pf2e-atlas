use crate::projection::{localized_summaries, search_page_view, search_results_view};
use crate::retrieval::retrieval_mode;
use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppErrorCode, ExactSearchRequest, ExactSearchView, SearchCriteria, SearchModeSummary,
    SearchResultRow, SearchResultsPage, SearchResultsRequest,
};
use atlas_search::{
    ListRecordsRequest, RecordResolutionMatchKind, RecordScope, SearchPage, TextSearchRequest,
};

// The initial batch and later reads use the same admitted Boolean predicate,
// exact award addresses, and per-result paging as the selected Search row.
pub(crate) fn progression_matches(
    retrieval: &atlas_search::AtlasRetrievalService,
    filter: &atlas_domain::QueryPredicate,
    keys: &[atlas_domain::RecordKey],
    number: u32,
) -> AppServiceResult<
    std::collections::BTreeMap<atlas_domain::RecordKey, atlas_app_model::ProgressionMatchesView>,
> {
    let matches = retrieval.award_proofs(filter, keys, SearchPage::new(number, 3)?)?;
    Ok(matches
        .into_iter()
        .map(|(key, matches)| {
            let actions = matches
                .proofs
                .into_iter()
                .map(|proof| atlas_app_model::ProgressionSearchAction {
                    clause_id: proof.clause_id,
                    direction: proof.direction,
                    role: proof.role,
                    spell: proof.spell.and_then(|path| {
                        let atlas_domain::Effect::Receive(receipt) = path.outcome else {
                            return None;
                        };
                        let (label, mut notes) = crate::progression::spell_summary(&receipt, None)?;
                        notes.extend(
                            path.condition
                                .as_ref()
                                .and_then(crate::progression::outcome_guard),
                        );
                        Some(atlas_app_model::SpellMatchView {
                            address: proof.address?,
                            receipt: *receipt,
                            timing: path.timing,
                            label,
                            notes,
                        })
                    }),
                    decision: proof.decision,
                    provider: proof.provider,
                    contributor: proof.contributor,
                    target: proof.target,
                    provider_label: proof.provider_label,
                    contributor_label: proof.contributor_label,
                    target_label: proof.target_label,
                })
                .collect();
            (
                key,
                atlas_app_model::ProgressionMatchesView {
                    actions,
                    page: search_page_view(matches.page),
                },
            )
        })
        .collect())
}

impl AtlasAppService {
    pub fn search_exact(
        &self,
        request: ExactSearchRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ExactSearchView> {
        let projection_execution = execution.clone();
        self.with_retrieval(execution, move |retrieval| {
            let artifact_generation = retrieval.artifact_generation()?;
            crate::connection_scope::check_generation(
                request.expected_artifact_generation.as_deref(),
                &artifact_generation,
            )?;
            let mut matches =
                retrieval.resolve_search_name(&request.query, request.filter.as_ref())?;
            projection_execution.check()?;
            if let Some(offer) =
                crate::progression::spell_search::resolve(retrieval, request.spell_offer.as_ref())?
            {
                matches.retain(|hit| offer.contains(&hit.record.key));
            }
            let total = matches.len();
            matches.sort_by_key(|hit| hit.match_kind == RecordResolutionMatchKind::Alias);
            let matches = matches
                .into_iter()
                .take(5)
                .map(|hit| crate::projection::resolution_view(hit, retrieval))
                .collect();
            Ok(ExactSearchView {
                artifact_generation,
                matches,
                total,
            })
        })
    }

    pub fn search_page(
        &self,
        request: SearchResultsRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<SearchResultsPage> {
        execution.check()?;
        crate::similarity::validate_caller_similarity(&request)?;
        let page = SearchPage::new(request.page.number, request.page.size)?;
        let sort = crate::result_order::search_sort(request.sort, &request.criteria)?;
        let projection_execution = execution.clone();
        let result_detail = request.result_detail;
        let query_request = match &request.criteria {
            SearchCriteria::TextSearch {
                query,
                filter,
                mode,
                lexical,
                ..
            } => {
                if lexical.is_some() && *mode != atlas_app_model::RetrievalModeView::Lexical {
                    return Err(AppServiceError::invalid_request(
                        "Lexical options require lexical retrieval",
                    ));
                }
                (*mode != atlas_app_model::RetrievalModeView::Lexical)
                    .then_some((query, filter, *mode))
            }
            _ => None,
        };
        let prepared = if let Some((query, filter, mode)) = query_request {
            let expected = request.expected_artifact_generation.clone();
            let filter = filter.clone();
            let connection = request.connection_scope.clone();
            let spell_offer = request.spell_offer.clone();
            let text = query.clone();
            let profile = request.search_profile.clone();
            let identity = self.with_retrieval(execution, move |r| {
                crate::connection_scope::check_generation(
                    expected.as_deref(),
                    &r.artifact_generation()?,
                )?;
                crate::progression::spell_search::resolve(r, spell_offer.as_ref())?;
                if let Some(connection) = connection {
                    crate::connection_scope::validate_connection_scope(r, &connection)?;
                    for scope in std::iter::successors(Some(&connection), |s| {
                        s.parent.connection_scope.as_deref()
                    }) {
                        crate::progression::spell_search::resolve(
                            r,
                            scope.parent.spell_offer.as_ref(),
                        )?;
                    }
                }
                if let Some(filter) = filter {
                    r.validate_filter(&filter)?;
                }
                let mode = retrieval_mode(mode);
                mode.validate_input_before_inference(&text)?;
                if text.trim().is_empty() {
                    return Ok(None);
                }
                Ok(Some(r.query_profile(profile.as_ref())?))
            })?;
            execution.check()?;
            identity
                .map(|identity| self.runtime.prepare_query(identity, query))
                .transpose()?
        } else {
            None
        };
        execution.check()?;
        self.with_workspace(execution, move |workspace| {
            let artifact_generation = workspace.retrieval().artifact_generation()?;
            let lexical = matches!(
                request.criteria,
                SearchCriteria::TextSearch {
                    mode: atlas_app_model::RetrievalModeView::Lexical,
                    ..
                }
            );
            crate::connection_scope::check_generation(
                request.expected_artifact_generation.as_deref(),
                &artifact_generation,
            )?;
            let connected = request
                .connection_scope
                .as_ref()
                .map(|scope| crate::connection_scope::resolve_connection_scope(workspace, scope))
                .transpose()?;
            let offer = crate::progression::spell_search::resolve(
                workspace.retrieval(),
                request.spell_offer.as_ref(),
            )?;
            let mut keys = connected.as_ref().and_then(|c| c.keys.clone());
            if let Some(offer) = &offer {
                crate::connection_scope::intersect(&mut keys, offer.keys());
            }
            if let Some(prepared) = prepared {
                workspace.retrieval_mut().bind_query(prepared)?;
            }
            if lexical
                && let SearchCriteria::TextSearch {
                    filter: Some(filter),
                    ..
                } = &request.criteria
            {
                workspace.retrieval_mut().prepare_page_filter(filter)?;
            }
            let retrieval = workspace.retrieval_mut();
            let search_profile =
                retrieval.resolve_search_profile(request.search_profile.as_ref(), false)?;
            let filter = match &request.criteria {
                SearchCriteria::ListRecords { filter }
                | SearchCriteria::TextSearch { filter, .. }
                | SearchCriteria::SimilarRecords { filter, .. } => filter.as_ref(),
            };
            if !lexical && let Some(filter) = filter {
                retrieval.prepare_page_filter(filter)?;
            }
            let relationship_summaries =
                crate::relationship_search::prepare_filter(retrieval, filter)?;

            let evidence_filter = filter
                .filter(|_| result_detail.includes_evidence() && !relationship_summaries.is_empty())
                .cloned();
            let award_filter = filter
                .filter(|filter| {
                    result_detail.includes_evidence() && atlas_search::has_award_filter(filter)
                })
                .cloned();
            let scope = keys
                .as_deref()
                .map(RecordScope::Keys)
                .unwrap_or(RecordScope::All);
            let cancelled = || projection_execution.check().is_err();
            let search_content = match &request.criteria {
                SearchCriteria::TextSearch { search_content, .. }
                | SearchCriteria::SimilarRecords { search_content, .. } => {
                    search_content.unwrap_or_default()
                }
                _ => atlas_domain::SearchContentScope::All,
            };
            let mut similarity = None;
            let (mode, mut rows, page, coverage) = match request.criteria {
                SearchCriteria::SimilarRecords {
                    seed_record_key,
                    embedded_path,
                    source_fingerprint,
                    filter,
                    similarity: options,
                    source_sections,
                    search_content: _,
                } => {
                    let key = atlas_domain::RecordKey::parse(&seed_record_key).map_err(|e| {
                        AppServiceError::new(AppErrorCode::InvalidRecordKey, e.to_string())
                    })?;
                    let seed = atlas_domain::SimilaritySeed::Record {
                        record_key: key,
                        embedded_path,
                        source_fingerprint,
                    };
                    let options = options.unwrap_or_default();
                    crate::similarity::validate_options(
                        &options,
                        request.expected_artifact_generation.as_deref(),
                    )?;
                    let (mode, results, effective) = crate::similarity::configured_results(
                        retrieval,
                        atlas_search::ConfigurableSimilarRequest {
                            result_detail,
                            cancelled: Some(&cancelled),
                            seed: &seed,
                            options: &options,
                            source_sections,
                            content_scope: search_content,
                            sort: sort.clone(),
                            search_profile: request.search_profile.as_ref(),
                            filter: filter.as_ref(),
                            scope,
                            page,
                        },
                        &projection_execution,
                    )?;
                    projection_execution.check()?;
                    similarity = Some(effective);
                    (mode, results.rows, results.page, Some(results.coverage))
                }
                SearchCriteria::ListRecords { filter } => {
                    let result = retrieval.list_records(
                        ListRecordsRequest::new(filter.as_ref(), page)
                            .with_scope(scope)
                            .with_sort(sort.clone()),
                    )?;
                    projection_execution.check()?;
                    (
                        SearchModeSummary::ListRecords,
                        localized_summaries(&result.records, retrieval)
                            .into_iter()
                            .map(|record| SearchResultRow {
                                journal_page: None,
                                exact_journal_pages: None,
                                similarity: None,
                                relationship_evidence: vec![],
                                progression_matches: None,
                                record,
                                matches: vec![],
                                matching_sections: None,
                            })
                            .collect(),
                        search_page_view(result.page),
                        None,
                    )
                }
                SearchCriteria::TextSearch {
                    query,
                    filter,
                    mode,
                    lexical,
                    search_content: _,
                } => {
                    let exposure = crate::search_toolbar::journal_page_search(
                        offer.is_none() && request.include_journal_pages == Some(true),
                        filter.as_ref(),
                    );
                    let result = retrieval.search_text_with_journal_pages(
                        TextSearchRequest {
                            lexical: lexical.unwrap_or_default(),
                            result_detail,
                            content_scope: search_content,
                            sort: sort.clone(),
                            ranking: request.ranking.unwrap_or_default(),
                            search_profile: request.search_profile.as_ref(),
                            query: &query,
                            mode: retrieval_mode(mode),
                            filter: filter.as_ref(),
                            scope,
                            page,
                        },
                        exposure,
                    )?;
                    projection_execution.check()?;
                    let results = search_results_view(result, result_detail, retrieval);
                    (
                        SearchModeSummary::TextSearch { query, mode },
                        results.rows,
                        results.page,
                        Some(results.coverage),
                    )
                }
            };
            if sort.is_unit_price() {
                let mut records = rows.iter().map(|r| r.record.clone()).collect::<Vec<_>>();
                crate::result_order::price_labels(retrieval, &mut records)?;
                for (row, record) in rows.iter_mut().zip(records) {
                    row.record = record;
                }
            }
            if evidence_filter.is_some() || award_filter.is_some() {
                let keys = rows
                    .iter()
                    .map(|row| {
                        atlas_domain::RecordKey::parse(&row.record.record_key).map_err(|_| {
                            AppServiceError::invalid_request("The result record is unavailable")
                        })
                    })
                    .collect::<AppServiceResult<Vec<_>>>()?;
                if let Some(filter) = &award_filter {
                    let mut matches = progression_matches(retrieval, filter, &keys, 1)?;
                    for (row, key) in rows.iter_mut().zip(&keys) {
                        row.progression_matches = matches.remove(key);
                    }
                }
                if let Some(filter) = &evidence_filter {
                    let proofs = retrieval.relationship_proofs(filter, &keys)?;
                    for (row, key) in rows.iter_mut().zip(keys) {
                        projection_execution.check()?;
                        for summary in &relationship_summaries {
                            if !proofs
                                .iter()
                                .any(|(record, id)| record == &key && id == &summary.clause_id)
                            {
                                continue;
                            }
                            let (occurrences, page) = crate::relationship_search::evidence_page(
                                retrieval,
                                &summary.relationship,
                                &key,
                                SearchPage::new(1, 3)?,
                            )?;
                            row.relationship_evidence.push(
                                atlas_app_model::RelationshipEvidenceView {
                                    clause_id: summary.clause_id.clone(),
                                    occurrences,
                                    page,
                                },
                            );
                        }
                    }
                }
            }
            if request.include_summary_definitions {
                crate::presentation::reference_help::annotate_summaries(
                    rows.iter_mut().map(|row| &mut row.record),
                    retrieval,
                )?;
            }
            Ok(SearchResultsPage {
                spell_offer: offer.map(|o| o.view(&rows)).transpose()?,
                result_detail,
                connection_scope: connected.map(|scope| scope.view),
                core_recipe: if matches!(mode, SearchModeSummary::TextSearch { .. })
                    && search_content == atlas_domain::SearchContentScope::Core
                {
                    Some(atlas_domain::CORE_SECTIONS_RECIPE.into())
                } else {
                    similarity
                        .as_ref()
                        .and_then(|configuration| configuration.core_recipe.clone())
                },
                search_content,
                similarity,
                sort,
                relationship_clauses: relationship_summaries,
                ranking: request.ranking.unwrap_or_default(),
                search_profile,
                artifact_generation,
                mode,
                page,
                rows,
                coverage,
            })
        })
    }
}

#[cfg(test)]
mod tests;
