use atlas_app_model::{AppErrorCode, SearchPageRequest};
use atlas_app_service::{AppServiceRetrievalMode, AtlasAppService, ReadExecutionContext};
use atlas_domain::SimilaritySeed;
use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas_domain::{QueryPredicate, RecordKey, SourcePassageAddress};
use atlas_embedding::TextEmbedder;
use atlas_embedding_contract::{
    EmbeddingModelId, EmbeddingRuntimeConfig, hash_document_embedding_input,
};
use atlas_record::source_record::select_record_search;
use serde_json::json;

use atlas_search::test_support::{audience, input, prepare_input_fixture, record};
use atlas_search::{
    ConfigurableSimilarRequest, RecordScope, RetrievalMode, SearchPage, TextSearchRequest,
};

fn local_model_config() -> EmbeddingRuntimeConfig {
    if let Some(cache) = std::env::var_os("ATLAS_TEST_MODEL_CACHE") {
        return EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, PathBuf::from(cache));
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|parent| {
            EmbeddingRuntimeConfig::new(
                EmbeddingModelId::BgeBaseEnV15,
                parent.join(".cache/hf-models"),
            )
        })
        .find(|config| config.model_dir().join("onnx/model.onnx").is_file())
        .expect("this ignored native test requires the verified local BGE asset cache")
}

#[test]
#[ignore = "requires the pinned local BGE model and native runtime; run explicitly"]
fn actual_bge_prepared_queries_support_filtered_pages_and_stored_similarity() {
    let config = local_model_config();
    let model_dir = config.model_dir();
    let mut model = TextEmbedder::load_from_model_dir(config.model_spec(), &model_dir)
        .expect("pinned assets must validate before native inference");
    let mut fixture = input(
        (0..4)
            .map(|level| {
                record(
                    "items",
                    "Item",
                    json!({
                        "_id": format!("{level:016}"),
                        "name": format!("Ghoul fixture {level}"),
                        "type": "effect",
                        "system": {"level": {"value": level}, "traits": {"value": []}}
                    }),
                )
            })
            .collect(),
        true,
    );
    // This fixture has only root identity units. Replace synthetic fixture
    // vectors and token metadata with actual pinned document inference.
    assert_eq!(fixture.semantic_units.len(), 4);
    for unit in &mut fixture.semantic_units {
        assert!(matches!(unit.address, SourcePassageAddress::Identity {}));
        let source = fixture
            .records
            .iter()
            .find(|record| record.record.key() == &unit.record)
            .unwrap();
        let text = select_record_search(
            &source.record,
            &source.content,
            audience(),
            "items",
            &BTreeMap::new(),
        )
        .unwrap()
        .identity_required;
        unit.input_token_count = model.tokenizer().validate_document_input(&text).unwrap();
        unit.input_hash = hash_document_embedding_input(&text);
        unit.vector = model.embed_document(&text).unwrap();
    }
    let artifact = prepare_input_fixture(fixture).unwrap();
    let inference = atlas_embedding::SharedQueryInference::new(&config.cache_root);
    let filter: QueryPredicate = serde_json::from_value(json!({
        "kind":"compare", "field":"level", "op":"gte", "value":1
    }))
    .unwrap();
    let eligible = (1..4)
        .map(|id| RecordKey::parse(&format!("items:{id:016}")).unwrap())
        .collect::<Vec<_>>();

    for mode in [RetrievalMode::Vector, RetrievalMode::Hybrid] {
        let mut previous_key = None;
        for number in [1, 2] {
            let profile = atlas_domain::SearchProfileId::new("bge-base");
            let stored = atlas_index::SourceSearchProfileIdentity::from_spec(
                atlas_embedding_contract::search_profile(&profile).unwrap(),
            );
            let prepared =
                atlas_search::PreparedQueryEmbedding::prepare(&inference, stored, "Ghoul").unwrap();
            let mut service = atlas_search::AtlasRetrievalService::from_index(
                atlas_index::test_support::open_reader(artifact.path()).unwrap(),
                profile,
                Some(prepared),
            )
            .unwrap();
            let result = service
                .search_text(TextSearchRequest {
                    lexical: Default::default(),
                    result_detail: atlas_domain::SearchResultDetail::Evidence,
                    content_scope: atlas_domain::SearchContentScope::All,
                    sort: atlas_domain::ResultSort::Relevance {},
                    ranking: Default::default(),
                    search_profile: None,
                    query: "Ghoul",
                    mode,
                    filter: Some(&filter),
                    scope: RecordScope::All,
                    page: SearchPage::new(number, 1).unwrap(),
                })
                .unwrap();
            assert_eq!(result.records.len(), 1);
            assert_eq!(result.page.total, 3);
            assert_eq!(result.page.next_page, Some(number + 1));
            assert!(!result.coverage.exhaustive);
            assert_eq!(result.coverage.candidate_roots, 3);
            assert!(eligible.contains(&result.records[0].record.key));
            assert_ne!(previous_key.as_ref(), Some(&result.records[0].record.key));
            previous_key = Some(result.records[0].record.key.clone());
        }
    }

    let mut service = atlas_search::AtlasRetrievalService::from_index(
        atlas_index::test_support::open_reader(artifact.path()).unwrap(),
        atlas_domain::SearchProfileId::new("bge-base"),
        None,
    )
    .unwrap();
    let lexical = service
        .search_text(TextSearchRequest {
            lexical: Default::default(),
            result_detail: atlas_domain::SearchResultDetail::Evidence,
            content_scope: atlas_domain::SearchContentScope::All,
            sort: atlas_domain::ResultSort::Relevance {},
            ranking: Default::default(),
            search_profile: None,
            query: "Ghoul",
            mode: RetrievalMode::Fts,
            filter: Some(&filter),
            scope: RecordScope::All,
            page: SearchPage::first(10).unwrap(),
        })
        .unwrap();
    assert_eq!(lexical.page.total, 3);
    assert!(lexical.coverage.exhaustive);
    let mut lexical_keys = lexical
        .records
        .iter()
        .map(|row| row.record.key.clone())
        .collect::<Vec<_>>();
    lexical_keys.sort();
    assert_eq!(lexical_keys, eligible);

    let seed = &eligible[0];
    let similar = service
        .configurable_similar(ConfigurableSimilarRequest {
            filter: Some(&filter),
            page: SearchPage::first(10).unwrap(),
            seed: &SimilaritySeed::root(seed.clone()),
            options: &atlas_domain::SimilarityOptions::Baseline {},
            source_sections: None,
            content_scope: atlas_domain::SearchContentScope::All,
            search_profile: None,
            scope: RecordScope::All,
            sort: atlas_domain::ResultSort::Relevance {},
            result_detail: atlas_domain::SearchResultDetail::Evidence,
            cancelled: None,
        })
        .unwrap()
        .unwrap();
    assert_eq!(&similar.seed.key, seed);
    assert_eq!(similar.results.page.total, 2);
    assert!(!similar.results.coverage.exhaustive);
    let mut similar_keys = similar
        .results
        .records
        .iter()
        .map(|row| row.record.key.clone())
        .collect::<Vec<_>>();
    similar_keys.sort();
    assert_eq!(similar_keys, eligible[1..]);
}

#[test]
fn query_capable_command_and_pool_report_missing_query_assets_from_runtime() {
    let artifact = prepare_input_fixture(input(
        vec![record(
            "items",
            "Item",
            json!({"_id":"testAction100000","type":"action","name":"Test action"}),
        )],
        true,
    ))
    .unwrap();
    atlas_runtime::initialize_workspace(artifact.path()).unwrap();
    let request = |mode| atlas_app_model::SearchResultsRequest {
        include_journal_pages: None,
        include_summary_definitions: true,
        result_detail: atlas_app_model::SearchResultDetail::Evidence,
        connection_scope: None,
        sort: None,
        ranking: None,
        search_profile: None,
        criteria: atlas_app_model::SearchCriteria::TextSearch {
            lexical: None,
            search_content: None,
            query: "Test action".into(),
            filter: None,
            mode,
        },
        page: SearchPageRequest {
            number: 1,
            size: 10,
        },
        expected_artifact_generation: None,
    };
    for capability in [
        AppServiceRetrievalMode::OnDemandEmbeddings,
        AppServiceRetrievalMode::FullPool,
    ] {
        let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
            overrides: atlas_runtime::AtlasPathOverrides {
                index_path: Some(artifact.path()),
                embedding_cache_root: Some(artifact.path().with_file_name("missing-model-assets")),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root));
        let service = AtlasAppService::from_runtime(runtime.into(), capability).unwrap();
        for mode in [
            atlas_app_model::RetrievalModeView::Semantic,
            atlas_app_model::RetrievalModeView::Hybrid,
        ] {
            let error = service
                .search_page(request(mode), &ReadExecutionContext::uncancellable())
                .unwrap_err()
                .into_app_error();
            assert_eq!(error.code, AppErrorCode::EmbeddingModelUnavailable);
            assert_ne!(
                error.message,
                "query embeddings are unavailable in this runtime mode"
            );
        }
    }
}
