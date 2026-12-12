use super::{
    filters::{build_filter, resolve_filter},
    product::{app_result, report_app_error},
};
use crate::client::ClientOptions;
use atlas_app_model::{RetrievalModeView, SearchCriteria, SearchPageRequest, SearchResultsRequest};
use atlas_cli_support::write_json_data;
use std::process::ExitCode;
pub(crate) mod args;
pub(super) mod locators;
mod presentation;
use args::SearchOptions;
pub(crate) fn run_search(o: SearchOptions) -> Result<ExitCode, String> {
    if o.retrieval.is_some() && o.query.as_deref().is_none_or(|text| text.trim().is_empty()) {
        return super::product::command_error(
            o.json,
            "invalid_input",
            "--retrieval requires nonblank query text".into(),
            2,
        );
    }
    let sort = match super::result_order::requested_sort(&o.sort, o.seed) {
        Ok(sort) => sort,
        Err(message) => return super::product::command_error(o.json, "invalid_input", message, 2),
    };
    if o.print_filter {
        let (_, value) = match build_filter(&o.filter_options) {
            Ok(value) => value,
            Err(error) => return report_app_error(error, o.json),
        };
        if o.json {
            write_json_data(serde_json::json!({"predicate":value}))?;
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?
            );
        }
        return Ok(ExitCode::SUCCESS);
    }
    let mode: RetrievalModeView = o.retrieval.unwrap_or(args::CliRetrievalMode::Hybrid).into();
    let use_embeddings = o.query.is_some() && mode != RetrievalModeView::Lexical;
    let client = ClientOptions {
        search_profile: o.search_profile.clone(),
        path_mode: crate::cli::runtime_path_mode(o.path_mode),
        index: o.index.clone(),
        embedding_cache: o.embedding_cache_path.clone(),
        retrieval_mode: if use_embeddings {
            atlas_app_service::AppServiceRetrievalMode::OnDemandEmbeddings
        } else {
            atlas_app_service::AppServiceRetrievalMode::OnDemandNoQueryInference
        },
    };
    let runtime = match client.resolve() {
        Ok(runtime) => runtime,
        Err(error) => return report_app_error(error, o.json),
    };
    let service = match atlas_app_service::AtlasAppService::from_runtime(
        std::sync::Arc::clone(&runtime),
        client.retrieval_mode,
    ) {
        Ok(service) => service,
        Err(error) => return report_app_error(error.into_app_error(), o.json),
    };
    let mode = if o.query.is_some()
        && o.retrieval.is_none()
        && o.search_profile.is_none()
        && service.keyword_only_workspace()
    {
        RetrievalModeView::Lexical
    } else {
        mode
    };
    let filter = match resolve_filter(
        &o.filter_options,
        &service,
        o.artifact_generation.as_deref(),
    ) {
        Ok(filter) => filter,
        Err(error) => return report_app_error(error, o.json),
    };
    let criteria = match o.query.clone() {
        Some(query) => SearchCriteria::TextSearch {
            lexical: None,
            search_content: o.search_content.map(Into::into),
            query,
            filter,
            mode,
        },
        None => SearchCriteria::ListRecords { filter },
    };
    let request = SearchResultsRequest {
        include_journal_pages: None,
        result_detail: o.detail.into(),
        include_summary_definitions: o.json && o.detail == args::SearchDetail::Full,
        connection_scope: None,
        sort,
        ranking: Some(o.ranking),
        search_profile: o.search_profile.clone(),
        criteria,
        page: SearchPageRequest {
            number: o.page,
            size: o.limit,
        },
        expected_artifact_generation: o.artifact_generation.clone(),
    };
    #[cfg(feature = "web")]
    let hosted = use_embeddings
        .then(|| super::web::managed::search(&runtime, &request))
        .flatten();
    let direct = || {
        tracing::info!(target: "atlas_cli", "using direct Atlas search");
        service.search_page(
            request,
            &atlas_app_service::ReadExecutionContext::uncancellable(),
        )
    };
    #[cfg(feature = "web")]
    let searched = hosted.unwrap_or_else(direct);
    #[cfg(not(feature = "web"))]
    let searched = direct();
    let result = match app_result(searched, o.json)? {
        std::ops::ControlFlow::Continue(value) => value,
        std::ops::ControlFlow::Break(exit) => return Ok(exit),
    };
    presentation::write(&o, &result)?;
    Ok(ExitCode::SUCCESS)
}
