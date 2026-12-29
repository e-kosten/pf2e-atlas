use super::prepare_search;
use crate::cli::{Cli, Command};
use crate::client::{ClientOptions, connect};
use crate::commands::filters::resolve_similar;
use atlas_app_model::{AppErrorCode, RetrievalModeView, SearchCriteria, SimilarityPartsRequest};
use atlas_app_service::{AppServiceRetrievalMode, ReadExecutionContext};
use atlas_domain::{QueryExpression, SimilaritySeed};
use atlas_search::test_support::{input, record};
use clap::Parser;
use serde_json::json;

#[test]
fn replacement_between_resolution_and_use_rejects_old_keys_even_if_names_remain_unique() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("workspace.sqlite");
    let workspace = atlas_runtime::initialize_workspace(&path).unwrap();
    let publish = |names: [&str; 3]| {
        let records = names
            .into_iter()
            .enumerate()
            .map(|(id, name)| {
                record(
                    "actions",
                    "Item",
                    json!({
                        "_id": format!("{id:016}"), "name": name, "type":"action"
                    }),
                )
            })
            .collect();
        atlas_index::test_support::publish_input_in(
            &workspace,
            atlas_runtime::WORKSPACE_SCHEMA_VERSION,
            &input(records, false),
        )
        .unwrap();
    };
    publish(["Armor", "Stunned", "Guardian"]);
    let service = connect(ClientOptions {
        search_profile: None,
        path_mode: atlas_runtime::AtlasPathMode::Global,
        index: Some(path),
        embedding_cache: None,
        retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
    })
    .unwrap();
    let Command::Search(options) = Cli::try_parse_from([
        "atlas",
        "search",
        "Guardian",
        "--links-to",
        "Armor",
        "--linked-from-main-entry",
        "Stunned",
    ])
    .unwrap()
    .command
    else {
        panic!("expected Search")
    };
    let request = prepare_search(&options, &service, None).unwrap();
    let SearchCriteria::TextSearch {
        mode: RetrievalModeView::Lexical,
        filter: Some(filter),
        ..
    } = &request.criteria
    else {
        panic!("expected default lexical text search")
    };
    let QueryExpression::AllOf { children } = &filter.expression else {
        panic!("expected both relationship filters")
    };
    assert_eq!(children.len(), 2);
    for (id, child) in children.iter().enumerate() {
        let QueryExpression::Relationship { relationship } = &child.expression else {
            panic!("expected a relationship")
        };
        assert_eq!(
            relationship.selection.record_key.to_string(),
            format!("actions:{id:016}")
        );
    }
    let (resolved, seed) =
        resolve_similar(&options.filter_options, &service, None, "Guardian").unwrap();
    assert_eq!(seed.to_string(), "actions:0000000000000002");
    assert_eq!(resolved.predicate.as_ref(), Some(filter));
    assert!(resolved.generation.is_some());
    assert_eq!(resolved.generation, request.expected_artifact_generation);

    publish(["Guardian", "Armor", "Stunned"]);
    let execution = ReadExecutionContext::uncancellable();
    let search = service.search_page(request, &execution).unwrap_err();
    let parts = service
        .similarity_parts(
            SimilarityPartsRequest {
                seed: SimilaritySeed::root(seed),
                search_profile: None,
                expected_artifact_generation: resolved.generation.clone(),
            },
            &execution,
        )
        .unwrap_err();
    let query = service
        .resolve_record_with_generation("Guardian".into(), resolved.predicate, resolved.generation)
        .unwrap_err();
    for error in [search, parts, query] {
        assert_eq!(
            error.into_app_error().code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }
}
