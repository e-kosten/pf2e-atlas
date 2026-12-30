use super::*;
use crate::test_support::publish_input;
use atlas_app_model::{CreateEncounterRequest, SearchPageRequest};
use atlas_embedding_contract::{EmbeddingError, QueryInference};
use atlas_search::test_support::{FixtureArtifact, input, prepare_input_fixture, record};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestInference<F>(F);

impl<F: Fn() -> Vec<f32> + Send + Sync> QueryInference for TestInference<F> {
    fn embed_query(
        &self,
        _: &atlas_domain::SearchProfileId,
        _: &str,
    ) -> Result<Vec<f32>, EmbeddingError> {
        Ok(self.0())
    }

    fn preload(&self, _: &atlas_domain::SearchProfileId) -> Result<(), EmbeddingError> {
        panic!("startup must not preload models")
    }

    fn loaded_profiles(&self) -> Vec<atlas_domain::SearchProfileId> {
        vec![]
    }
}

pub(super) fn start(options: AtlasAppServiceOptions) -> AppServiceResult<AtlasAppService> {
    let runtime = AtlasRuntime::resolve(runtime_options(&options))?;
    let runtime = if options.retrieval_mode.requires_query_inference() {
        runtime.with_query_inference(|_| TestInference(|| panic!("unexpected inference")))
    } else {
        runtime
    };
    AtlasAppService::from_runtime(Arc::new(runtime), options.retrieval_mode)
}

fn command(artifact: &FixtureArtifact) -> AtlasAppService {
    atlas_runtime::initialize_workspace(artifact.path()).unwrap();
    AtlasAppService::start(AtlasAppServiceOptions {
        index_path: Some(artifact.path()),
        embedding_cache_root: Some(artifact.path().with_file_name("missing-model-assets")),
        retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn app_service_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AtlasAppService>();
}

#[test]
fn command_reads_see_new_revision_and_preserve_saved_state() {
    let source = |name: &str| {
        input(
            vec![record(
                "items",
                "Item",
                json!({"_id":"testAction100000","type":"action","name":name}),
            )],
            false,
        )
    };
    let artifact = prepare_input_fixture(source("Original")).unwrap();
    let service = command(&artifact);
    let saved = service
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Saved".into(),
            description: None,
            note: None,
        })
        .unwrap();
    let before = service.record_detail("items:testAction100000").unwrap();
    let mut replacement = source("Replacement");
    replacement.context.search_profiles.clear();
    publish_input(artifact.path(), &replacement).unwrap();
    let after = service.record_detail("items:testAction100000").unwrap();
    assert_eq!(after.record.title, "Replacement");
    assert_ne!(before.artifact_generation, after.artifact_generation);
    assert_eq!(
        service
            .encounter(&saved.encounter.encounter_key)
            .unwrap()
            .encounter
            .name,
        "Saved"
    );
}

#[test]
fn source_free_commands_work_in_empty_workspace_without_model_assets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.sqlite");
    atlas_runtime::initialize_workspace(&path).unwrap();
    let service = AtlasAppService::start(AtlasAppServiceOptions {
        index_path: Some(path),
        embedding_cache_root: Some(dir.path().join("missing-assets")),
        retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
        ..Default::default()
    })
    .unwrap();
    service
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Empty source".into(),
            description: None,
            note: None,
        })
        .unwrap();
    assert!(service.saved_lists(false).unwrap().lists.is_empty());
}

#[test]
fn sole_gemma_manifest_resolves_omitted_requests_and_readiness_without_model_assets() {
    let mut input = atlas_search::test_support::input_with_both_profiles(
        (0..2)
            .map(|i| {
                record(
                    "items",
                    "Item",
                    json!({"_id":format!("{i:016}"),"name":format!("Record {i}"),"type":"effect"}),
                )
            })
            .collect(),
    );
    input
        .context
        .search_profiles
        .retain(|p| p.profile_id.as_str() == "embeddinggemma");
    input
        .semantic_units
        .retain(|p| p.profile_id.as_str() == "embeddinggemma");
    let artifact = prepare_input_fixture(input).unwrap();
    let service = command(&artifact);
    let readiness = service.readiness();
    assert_eq!(readiness.status, atlas_app_model::AppReadinessStatus::Ready);
    assert_eq!(readiness.default_search_profile.as_str(), "embeddinggemma");
    assert_eq!(readiness.search_profiles.len(), 1);
    assert_eq!(readiness.search_profiles[0].id.as_str(), "embeddinggemma");
    assert!(readiness.search_profiles[0].stored_vectors);
    assert!(!readiness.search_profiles[0].assets_ready);
    assert!(!readiness.search_profiles[0].usable);
    let inventory = service
        .similarity_parts(
            atlas_app_model::SimilarityPartsRequest {
                seed: atlas_domain::SimilaritySeed::root("items:0000000000000000".parse().unwrap()),
                search_profile: None,
                expected_artifact_generation: readiness.artifact_generation.clone(),
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(inventory.search_profile.as_str(), "embeddinggemma");
    assert!(!inventory.parts.is_empty());
    let page = service
        .search_page(
            atlas_app_model::SearchResultsRequest {
                spell_offer: None,
                include_journal_pages: None,
                include_summary_definitions: true,
                result_detail: atlas_app_model::SearchResultDetail::Evidence,
                connection_scope: None,
                sort: None,

                ranking: None,
                search_profile: None,
                criteria: atlas_app_model::SearchCriteria::SimilarRecords {
                    search_content: None,
                    source_sections: None,
                    seed_record_key: "items:0000000000000000".into(),
                    embedded_path: vec![],
                    source_fingerprint: None,
                    similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
                    filter: None,
                },
                page: SearchPageRequest {
                    number: 1,
                    size: 10,
                },
                expected_artifact_generation: readiness.artifact_generation.clone(),
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(page.search_profile.as_str(), "embeddinggemma");
    assert!(!page.rows.is_empty());
    assert_eq!(
        Some(page.artifact_generation),
        readiness.artifact_generation
    );
}

#[test]
fn no_query_command_supports_lexical_search_and_explicitly_prohibits_query_inference() {
    let artifact = query_artifact();
    let service = command(&artifact);
    let lexical = service
        .search_page(
            text_request(atlas_app_model::RetrievalModeView::Lexical),
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(lexical.rows.len(), 1);
    for mode in [
        atlas_app_model::RetrievalModeView::Semantic,
        atlas_app_model::RetrievalModeView::Hybrid,
    ] {
        let error = service
            .search_page(text_request(mode), &ReadExecutionContext::uncancellable())
            .unwrap_err()
            .into_app_error();
        assert_eq!(error.code, AppErrorCode::VectorReadinessRequired);
        assert_eq!(
            error.message,
            "query embeddings are unavailable in this runtime mode"
        );
    }
}

fn text_request(mode: atlas_app_model::RetrievalModeView) -> atlas_app_model::SearchResultsRequest {
    atlas_app_model::SearchResultsRequest {
        spell_offer: None,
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
    }
}

#[test]
fn service_rejects_a_mode_without_the_matching_query_capability() {
    for mode in [
        AppServiceRetrievalMode::OnDemandEmbeddings,
        AppServiceRetrievalMode::FullPool,
    ] {
        let result = AtlasAppService::start(AtlasAppServiceOptions {
            retrieval_mode: mode,
            ..Default::default()
        });
        assert_eq!(
            result.err().unwrap().into_app_error().code,
            AppErrorCode::InvalidRequest
        );
    }
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions::default())
        .unwrap()
        .with_query_inference(|_| TestInference(|| panic!("unexpected inference")));
    let result = AtlasAppService::from_runtime(
        Arc::new(runtime),
        AppServiceRetrievalMode::OnDemandNoQueryInference,
    );
    assert_eq!(
        result.err().unwrap().into_app_error().code,
        AppErrorCode::InvalidRequest
    );
}

fn query_artifact() -> FixtureArtifact {
    prepare_input_fixture(input(
        vec![record(
            "items",
            "Item",
            json!({"_id":"testAction100000","type":"action","name":"Test action"}),
        )],
        true,
    ))
    .unwrap()
}

fn query_service(
    artifact: &FixtureArtifact,
    mode: AppServiceRetrievalMode,
    infer: impl Fn() -> Vec<f32> + Send + Sync + 'static,
) -> AtlasAppService {
    atlas_runtime::initialize_workspace(artifact.path()).unwrap();
    let options = AtlasAppServiceOptions {
        index_path: Some(artifact.path()),
        embedding_cache_root: Some(artifact.path().with_file_name("models")),
        retrieval_mode: mode,
        ..Default::default()
    };
    let runtime = AtlasRuntime::resolve(runtime_options(&options))
        .unwrap()
        .with_query_inference(|path| {
            assert_eq!(Some(path), options.embedding_cache_root.as_deref());
            TestInference(infer)
        });
    AtlasAppService::from_runtime(Arc::new(runtime), mode).unwrap()
}

#[test]
fn lexical_and_blank_queries_skip_the_provider_in_command_and_pool() {
    let artifact = query_artifact();
    for capability in [
        AppServiceRetrievalMode::OnDemandEmbeddings,
        AppServiceRetrievalMode::FullPool,
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let service = query_service(&artifact, capability, move || {
            count.fetch_add(1, Ordering::Relaxed);
            vec![]
        });
        let execution = ReadExecutionContext::uncancellable();
        service
            .search_page(
                text_request(atlas_app_model::RetrievalModeView::Lexical),
                &execution,
            )
            .unwrap();
        let mut blank = text_request(atlas_app_model::RetrievalModeView::Semantic);
        if let atlas_app_model::SearchCriteria::TextSearch { query, .. } = &mut blank.criteria {
            *query = " ".into();
        }
        assert_eq!(
            service
                .search_page(blank, &execution)
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::InvalidRequest
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn semantic_page_uses_one_preflight_and_one_consuming_snapshot() {
    let artifact = query_artifact();
    let service = query_service(&artifact, AppServiceRetrievalMode::FullPool, || {
        let mut vector = vec![0.0; 768];
        vector[0] = 1.0;
        vector
    });
    let RetrievalBackend::Pooled(pool) = &service.retrieval else {
        panic!("requires pool")
    };
    pool.fail_after_submissions(2);
    service
        .search_page(
            text_request(atlas_app_model::RetrievalModeView::Semantic),
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(pool.remaining_submission_budget(), Some(0));
}

#[test]
fn publishing_while_inference_is_paused_invalidates_the_requested_generation() {
    use std::{
        sync::{Mutex, mpsc},
        time::Duration,
    };
    for parent_only in [false, true] {
        let source = |name, semantic| {
            input(
                vec![record(
                    "items",
                    "Item",
                    json!({
                        "_id":"testAction100000", "type":"action", "name":name
                    }),
                )],
                semantic,
            )
        };
        let artifact = prepare_input_fixture(source("Original", true)).unwrap();
        let (entered, started) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let resume = Mutex::new(resume);
        let timeout = Duration::from_secs(15);
        let service = query_service(&artifact, AppServiceRetrievalMode::FullPool, move || {
            entered.send(()).unwrap();
            resume.lock().unwrap().recv_timeout(timeout).unwrap();
            let mut vector = vec![0.0; 768];
            vector[0] = 1.0;
            vector
        });
        let mut request = text_request(atlas_app_model::RetrievalModeView::Semantic);
        request.expected_artifact_generation =
            Some(service.readiness().artifact_generation.unwrap());
        if parent_only {
            request.connection_scope = Some(atlas_app_model::SearchConnectionScope {
                parent: Box::new(atlas_app_model::StaticSearchContext {
                    spell_offer: None,
                    expected_artifact_generation: request.expected_artifact_generation.take(),
                    filter: None,
                    list_ref: None,
                    connection_scope: None,
                    incomplete: false,
                    exclude_clause_id: None,
                }),
                direction: atlas_domain::QueryRelationshipDirection::Incoming,
                include_contents: true,
            });
        }
        let handle = std::thread::spawn(move || {
            service.search_page(request, &ReadExecutionContext::uncancellable())
        });
        started
            .recv_timeout(timeout)
            .expect("query must reach the provider");
        // Publication drains admitted readers. It must finish before inference returns.
        let replacement = source("Replacement", false);
        publish_input(artifact.path(), &replacement).unwrap();
        release.send(()).unwrap();
        let error = handle.join().unwrap().unwrap_err().into_app_error();
        assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
    }
}

#[test]
fn abandonment_during_inference_does_not_return_a_ranked_page() {
    let artifact = query_artifact();
    let execution = ReadExecutionContext::tracked();
    let stop = execution.clone();
    let service = query_service(
        &artifact,
        AppServiceRetrievalMode::OnDemandEmbeddings,
        move || {
            stop.abandon();
            let mut vector = vec![0.0; 768];
            vector[0] = 1.0;
            vector
        },
    );
    let error = service
        .search_page(
            text_request(atlas_app_model::RetrievalModeView::Hybrid),
            &execution,
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::OperationCancelled);
}
