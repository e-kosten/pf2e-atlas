use crate::*;
use atlas_embedding_contract::{EmbeddingRuntimeConfig, required_embedding_model_cache_files};
use atlas_runtime::test_support::{fixture_paths as paths, open_reader, publish_input};
use atlas_runtime::{
    AtlasPathMode, AtlasPathOverrides, AtlasRuntime, AtlasRuntimeOptions, ReferenceTarget,
    ResolvedAtlasPaths, WORKSPACE_SCHEMA_VERSION,
};
use serde_json::json;
use std::fs;

fn source(paths: &ResolvedAtlasPaths) {
    fs::create_dir_all(paths.source_root.join("packs/items")).unwrap();
    fs::create_dir_all(paths.source_root.join("static/lang")).unwrap();
    fs::write(paths.source_root.join("static/lang/en.json"), "{}").unwrap();
    fs::write(
        paths.source_root.join("module.json"),
        r#"{"packs":[{"name":"items","label":"Items","type":"Item","path":"packs/items"}]}"#,
    )
    .unwrap();
    fs::write(paths.source_root.join("packs/items/one.json"),r#"{"_id":"aaaaaaaaaaaaaaaa","name":"One","type":"effect","system":{"level":{"value":1},"description":{"value":"<h2>First definition</h2><p>Some prose.</p>"}}}"#).unwrap();
}
#[test]
fn seed_build_modes_refuse_the_wrong_workspace_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            index_path: Some(paths.index_path.clone()),
            embedding_cache_root: Some(paths.embedding_cache_root),
            source_root: Some(paths.source_root),
        },
        ..Default::default()
    })
    .unwrap();
    let maintenance = AtlasMaintenance::new(&runtime);
    assert!(
        maintenance
            .verify_local_embedding_seeds(&[], SeedVerification::AddToExisting)
            .unwrap_err()
            .contains("existing workspace")
    );
    assert!(!paths.index_path.exists());
    fs::write(&paths.index_path, b"unchanged").unwrap();
    assert!(
        maintenance
            .verify_local_embedding_seeds(&[], SeedVerification::CompleteCoverage)
            .unwrap_err()
            .contains("new workspace")
    );
    assert!(
        maintenance
            .refresh_embedding_seeds(Vec::new(), &[], &[])
            .unwrap_err()
            .contains("new workspace")
    );
    for strict in [false, true] {
        let options = SetupOptions {
            search_profiles: vec![atlas_domain::SearchProfileId::new("bge-base")],
            ..Default::default()
        };
        assert!(
            maintenance
                .audit_embedding_seed(options, strict)
                .unwrap_err()
                .contains("fresh workspace")
        );
    }
    assert_eq!(fs::read(&paths.index_path).unwrap(), b"unchanged");
}

fn options(check: bool) -> SetupOptions {
    SetupOptions {
        target: ReferenceTarget::Records,
        check,
        offline: true,
        ..Default::default()
    }
}

#[test]
#[ignore = "requires the verified BGE model cache; small native setup/force regression"]
fn forced_setup_resplits_passages_without_disabling_vector_reuse() {
    let directory = tempfile::tempdir().unwrap();
    let mut paths = paths(directory.path());
    paths.embedding_cache_root = std::env::var_os("ATLAS_TEST_MODEL_CACHE")
        .expect("set ATLAS_TEST_MODEL_CACHE")
        .into();
    source(&paths);
    let setup_options = SetupOptions {
        target: ReferenceTarget::Full,
        search_profiles: vec![atlas_domain::SearchProfileId::new("bge-base")],
        ..options(false)
    };
    let initial = crate::setup::ensure_setup(&paths, setup_options.clone());
    assert!(initial.ready, "{initial:?}");
    let before = open_reader(&paths.index_path)
        .unwrap()
        .statistics()
        .unwrap();
    let c = rusqlite::Connection::open(&paths.index_path).unwrap();
    c.execute("UPDATE semantic_locations SET section_id=NULL,chunk_ordinal=NULL,chunk_start=NULL,chunk_end=NULL WHERE location_id=(SELECT min(location_id) FROM semantic_units WHERE unit_kind='passage')", []).unwrap();
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert!(atlas_index::read_reusable_passage_layouts(&read).is_err());
    drop(read);
    drop(c);
    let forced = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            force_rebuild: true,
            ..setup_options
        },
    );
    assert!(forced.ready, "{forced:?}");
    let build = forced.build.unwrap();
    assert_eq!(build.inferred_inputs, 0);
    assert!(build.reused_inputs > 0);
    let after = open_reader(&paths.index_path)
        .unwrap()
        .statistics()
        .unwrap();
    assert_eq!(after.records, before.records);
    assert_eq!(after.semantic_units, before.semantic_units);
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert!(
        !atlas_index::read_reusable_passage_layouts(&read)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn setup_reprepares_known_old_content_policy_but_readers_remain_blocked_until_publication() {
    for previous in [
        "foundry-content/v6",
        "foundry-content/v10",
        "foundry-content/v11",
        "foundry-content/v12",
        "foundry-content/v15",
        "foundry-content/v16",
        "foundry-content/v17",
        "foundry-content/v18",
        "foundry-content/v19",
        "foundry-content/v20",
    ] {
        let directory = tempfile::tempdir().unwrap();
        let paths = paths(directory.path());
        source(&paths);
        assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
        let current_content_policy = open_reader(&paths.index_path)
            .unwrap()
            .context()
            .content_interpretation_version
            .clone();
        let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
        let before = workspace
            .read(WORKSPACE_SCHEMA_VERSION)
            .unwrap()
            .reference_revision()
            .unwrap();
        atlas_index::test_support::set_content_interpretation_version(
            &paths.index_path,
            WORKSPACE_SCHEMA_VERSION,
            previous,
        )
        .unwrap();
        assert!(
            !atlas_index::ensure_reference_projections(&workspace, WORKSPACE_SCHEMA_VERSION)
                .unwrap()
        );
        assert!(open_reader(&paths.index_path).is_err());
        let check = crate::setup::ensure_setup(&paths, options(true));
        assert!(!check.ready);
        assert!(open_reader(&paths.index_path).is_err());
        let rebuilt = crate::setup::ensure_setup(&paths, options(false));
        assert!(rebuilt.ready, "{:?}", rebuilt.actions);
        assert!(rebuilt.build.is_some());
        let reader = open_reader(&paths.index_path).unwrap();
        assert_eq!(
            reader.workspace_session().reference_revision().unwrap(),
            before + 1
        );
        assert_eq!(
            reader.context().content_interpretation_version,
            current_content_policy
        );
        assert!(!paths.embedding_cache_root.exists());
    }
}

#[test]
fn stale_build_configuration_is_rejected_before_reading_source() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let original =
        crate::source_configuration::resolve_configuration(&paths, &options(false), None).unwrap();
    let newer = crate::source_configuration::resolve_configuration(
        &paths,
        &SetupOptions {
            locale: Some("fr".into()),
            ..options(false)
        },
        None,
    )
    .unwrap();
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let error = atlas_ingest::build_artifact(
        &workspace,
        WORKSPACE_SCHEMA_VERSION,
        atlas_ingest::BuildArtifactOptions {
            source_root: original.source_root,
            output_path: paths.index_path.clone(),
            manifest_path: original.manifest_path,
            locale: original.indexing_locale,
            search_profiles: vec![],
            reuse_passage_layouts: true,
            embedding_batch_size: 32,
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("configuration changed before the build started"),
        "{error}"
    );
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(
        atlas_index::read_requested_reference_config(&read).unwrap(),
        Some(newer)
    );
    assert_eq!(read.reference_revision().unwrap(), 0);
    assert!(!paths.source_root.exists());
    assert!(!paths.embedding_cache_root.exists());
}
#[test]
fn setup_chooses_metadata_refresh_or_one_source_publication() {
    for action in ["metadata", "force", "source edit", "manual"] {
        let directory = tempfile::tempdir().unwrap();
        let paths = paths(directory.path());
        source(&paths);
        assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
        let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
        let mut context = open_reader(&paths.index_path).unwrap().context().clone();
        context.core_sections_recipe.clear();
        let before = {
            let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
            write
                .connection()
                .execute(
                    "UPDATE artifact_context SET context_json=?,context_hash=?",
                    rusqlite::params![
                        serde_json::to_string(&context).unwrap(),
                        context.sha256().unwrap()
                    ],
                )
                .unwrap();
            let revision = write.reference_revision().unwrap();
            write.commit().unwrap();
            revision
        };
        assert!(!crate::setup::ensure_setup(&paths, options(true)).ready);
        assert_eq!(
            workspace
                .read(WORKSPACE_SCHEMA_VERSION)
                .unwrap()
                .reference_revision()
                .unwrap(),
            before
        );
        if action == "source edit" {
            fs::write(
                paths.source_root.join("packs/items/one.json"),
                r#"{"_id":"aaaaaaaaaaaaaaaa","name":"Changed","type":"effect"}"#,
            )
            .unwrap();
        }
        if action == "manual" {
            let config =
                crate::source_configuration::resolve_configuration(&paths, &options(false), None)
                    .unwrap();
            assert_eq!(
                workspace
                    .read(WORKSPACE_SCHEMA_VERSION)
                    .unwrap()
                    .reference_revision()
                    .unwrap(),
                before
            );
            atlas_ingest::build_artifact(
                &workspace,
                WORKSPACE_SCHEMA_VERSION,
                atlas_ingest::BuildArtifactOptions {
                    source_root: config.source_root,
                    output_path: paths.index_path.clone(),
                    manifest_path: config.manifest_path,
                    locale: config.indexing_locale,
                    search_profiles: vec![],
                    reuse_passage_layouts: true,
                    embedding_batch_size: 32,
                },
            )
            .unwrap();
        } else {
            let report = crate::setup::ensure_setup(
                &paths,
                SetupOptions {
                    force_rebuild: action == "force",
                    ..options(false)
                },
            );
            assert!(report.ready, "{action}: {:?}", report.actions);
            assert_eq!(report.build.is_some(), action != "metadata", "{action}");
        }
        assert_eq!(
            workspace
                .read(WORKSPACE_SCHEMA_VERSION)
                .unwrap()
                .reference_revision()
                .unwrap(),
            before + 1,
            "{action}"
        );
        assert!(open_reader(&paths.index_path).is_ok());
    }
}

#[test]
fn owned_build_inputs_keep_captured_manifest_and_reject_unconsumed_source_changes() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    crate::source_configuration::resolve_configuration(&paths, &options(false), None).unwrap();
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let build_options = atlas_ingest::BuildArtifactOptions {
        source_root: paths.source_root.clone(),
        output_path: paths.index_path.clone(),
        manifest_path: None,
        locale: "en".into(),
        search_profiles: vec![],
        reuse_passage_layouts: true,
        embedding_batch_size: 32,
    };
    let manifest_path = paths.source_root.join("module.json");
    let manifest = fs::read(&manifest_path).unwrap();
    let captured = atlas_ingest::CapturedBuildInputs::capture(build_options.clone()).unwrap();
    let fingerprint = captured.fingerprint().clone();
    fs::write(&manifest_path, "invalid after capture").unwrap();
    let report = captured
        .build(&workspace, WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    assert_eq!(report.source_fingerprint, fingerprint.value);
    let before = workspace
        .read(WORKSPACE_SCHEMA_VERSION)
        .unwrap()
        .reference_revision()
        .unwrap();
    fs::write(&manifest_path, manifest).unwrap();
    let captured = atlas_ingest::CapturedBuildInputs::capture(build_options).unwrap();
    fs::write(
        paths.source_root.join("packs/items/one.json"),
        r#"{"_id":"aaaaaaaaaaaaaaaa","name":"Changed","type":"effect"}"#,
    )
    .unwrap();
    let error = captured
        .build(&workspace, WORKSPACE_SCHEMA_VERSION)
        .unwrap_err();
    assert!(
        error.to_string().contains("source changed after capture"),
        "{error}"
    );
    assert_eq!(
        workspace
            .read(WORKSPACE_SCHEMA_VERSION)
            .unwrap()
            .reference_revision()
            .unwrap(),
        before
    );
    assert_eq!(
        open_reader(&paths.index_path)
            .unwrap()
            .context()
            .source_fingerprint,
        fingerprint.value
    );
}

#[test]
fn explicit_setup_freshness_tracks_actual_bytes_and_preserves_locale() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    source(&paths);
    fs::write(paths.source_root.join("static/lang/fr.json"), "{}").unwrap();
    let report = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            locale: Some("fr".into()),
            ..options(false)
        },
    );
    assert!(report.ready, "{:?}", report.actions);
    assert!(report.build.is_some());
    assert_eq!(
        open_reader(&paths.index_path)
            .unwrap()
            .context()
            .indexing_locale,
        "fr"
    );
    let report = crate::setup::ensure_setup(&paths, options(true));
    assert!(report.ready);
    assert!(report.build.is_none());
    let changed_locale = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            locale: Some("en".into()),
            ..options(true)
        },
    );
    assert!(changed_locale.actions.iter().any(
        |a| a.kind == SetupActionKind::BuildIndex && a.cause == Some(SetupCause::LocaleChanged)
    ));

    fs::write(
        paths.source_root.join("packs/items/one.json"),
        r#"{"_id":"aaaaaaaaaaaaaaaa","name":"Two","type":"effect"}"#,
    )
    .unwrap();
    let report = crate::setup::ensure_setup(&paths, options(true));
    assert!(!report.ready);
    assert!(
        report
            .actions
            .iter()
            .any(|a| a.kind == SetupActionKind::BuildIndex
                && a.status == SetupActionStatus::Planned
                && a.cause == Some(SetupCause::SourceChanged))
    );
    let report = crate::setup::ensure_setup(&paths, options(false));
    assert!(report.ready);
    assert!(report.build.is_some());
    assert_eq!(
        open_reader(&paths.index_path)
            .unwrap()
            .context()
            .indexing_locale,
        "fr"
    );
    fs::write(
        paths.source_root.join("static/lang/en.json"),
        r#"{"changed":true}"#,
    )
    .unwrap();
    assert!(!crate::setup::ensure_setup(&paths, options(true)).ready);
}
#[test]
fn failed_rebuild_preserves_prior_artifact_and_product_reads_need_no_source() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let (generation, context, record) = {
        let reader = open_reader(&paths.index_path).unwrap();
        (
            reader.artifact_instance().generation(),
            reader.context().clone(),
            reader
                .read_source_record(&"items:aaaaaaaaaaaaaaaa".parse().unwrap())
                .unwrap(),
        )
    };
    fs::write(paths.source_root.join("module.json"), "invalid").unwrap();
    let report = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            force_rebuild: true,
            ..options(false)
        },
    );
    assert_eq!(report.exit_code_class(), SetupExitClass::RuntimeFailure);
    {
        let reader = open_reader(&paths.index_path).unwrap();
        assert_eq!(reader.artifact_instance().generation(), generation);
        assert_eq!(reader.context(), &context);
        assert_eq!(
            reader
                .read_source_record(&"items:aaaaaaaaaaaaaaaa".parse().unwrap())
                .unwrap(),
            record
        );
    }
    fs::remove_dir_all(&paths.source_root).unwrap();
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        default_search_profile: None,
        path_mode: AtlasPathMode::Global,
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root),
            embedding_cache_root: Some(paths.embedding_cache_root),
            index_path: Some(paths.index_path),
        },
    })
    .unwrap();
    let runtime =
        runtime.with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root));
    let service = runtime.read_workspace().unwrap();
    let result = service
        .retrieval()
        .list_records(atlas_search::ListRecordsRequest::new(
            None,
            atlas_search::SearchPage::default(),
        ))
        .unwrap();
    assert_eq!(result.total, 1);
    assert!(matches!(
        runtime.check_index_report(ReferenceTarget::Full),
        Err(atlas_runtime::IndexDiagnosticError::MissingVectors)
    ));
    assert!(service.retrieval().query_profile(None).is_err());
}
#[test]
fn stale_progression_recipe_blocks_reference_reads_until_setup_can_retry() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);

    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let list = atlas_local_state::LocalStateWrite::for_local(&write)
        .unwrap()
        .saved_lists()
        .create(atlas_local_state::NewSavedList {
            slug: "kept".into(),
            name: "Kept".into(),
            description: None,
            tags: vec![],
        })
        .unwrap();
    let mut context = atlas_index::read_stored_reference_context(write.connection())
        .unwrap()
        .unwrap();
    context.progression_recipe = "record-progression/v14".into();
    let json = serde_json::to_string(&context).unwrap();
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET context_hash=?1,context_json=?2",
            [atlas_search::test_support::hash(json.as_bytes()), json],
        )
        .unwrap();
    let before = write.reference_revision().unwrap();
    write.commit().unwrap();

    let stale = crate::setup::ensure_setup(&paths, options(true));
    assert!(
        stale
            .actions
            .iter()
            .any(|a| a.kind == SetupActionKind::BuildIndex
                && a.cause == Some(SetupCause::PreparationChanged))
    );
    let manifest = paths.source_root.join("module.json");
    fs::write(&manifest, "invalid JSON").unwrap();
    let failed = crate::setup::ensure_setup(&paths, options(false));
    assert!(!failed.ready);
    assert!(atlas_runtime::open_workspace_index(&paths.index_path).is_err());
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(read.reference_revision().unwrap(), before);
    drop(read);

    source(&paths);
    let retried = crate::setup::ensure_setup(&paths, options(false));
    assert!(retried.ready, "{retried:?}");
    let reader = atlas_runtime::open_workspace_index(&paths.index_path).unwrap();
    assert_eq!(
        reader.context().progression_recipe,
        atlas_index::PROGRESSION_RECIPE
    );
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert!(read.reference_revision().unwrap() > before);
    let kept = atlas_local_state::LocalStateRead::for_local(&read)
        .unwrap()
        .saved_lists()
        .get_with_items(&list.list_key)
        .unwrap()
        .unwrap();
    assert_eq!(kept.list.list_key, list.list_key);
    assert_eq!(kept.list.name, list.name);
}

#[test]
fn all_required_model_assets_are_verified_without_inference_or_download() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let check = SetupOptions {
        target: ReferenceTarget::Full,
        check: true,
        offline: true,
        ..Default::default()
    };
    let keyword = crate::setup::ensure_setup(&paths, check.clone());
    assert!(keyword.ready);
    assert!(keyword.search_profiles.is_empty());

    let explicit = SetupOptions {
        search_profiles: vec![atlas_domain::SearchProfileId::new("bge-base")],
        ..check
    };
    let report = crate::setup::ensure_setup(&paths, explicit.clone());
    assert_eq!(report.search_profiles[0].missing_files.len(), 5);
    assert!(!report.ready);
    let config = EmbeddingRuntimeConfig::new(
        atlas_embedding_contract::EmbeddingModelId::BgeBaseEnV15,
        &paths.embedding_cache_root,
    );
    for asset in required_embedding_model_cache_files(&config) {
        fs::create_dir_all(asset.local_path.parent().unwrap()).unwrap();
        fs::write(asset.local_path, b"corrupted cached bytes").unwrap();
    }
    let report = crate::setup::ensure_setup(&paths, explicit);
    assert!(report.search_profiles[0].missing_files.is_empty());
    assert!(
        !report.search_profiles[0].ready,
        "presence is insufficient without checksum verification"
    );
}
#[test]
fn missing_native_assets_and_unstored_profile_have_distinct_errors() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    let record = atlas_search::test_support::record(
        "items",
        "Item",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"One","type":"effect"}),
    );
    publish_input(
        &paths.index_path,
        &atlas_search::test_support::input(vec![record], true),
    )
    .unwrap();
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        default_search_profile: Some(atlas_domain::SearchProfileId::new("bge-base")),
        path_mode: AtlasPathMode::Global,
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root),
            embedding_cache_root: Some(paths.embedding_cache_root),
            index_path: Some(paths.index_path),
        },
    })
    .unwrap();
    let runtime =
        runtime.with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root));
    assert_eq!(
        runtime
            .prepare_query(
                runtime
                    .read_workspace()
                    .unwrap()
                    .retrieval()
                    .query_profile(None)
                    .unwrap(),
                "test query"
            )
            .err()
            .expect("missing model assets must prevent query inference")
            .kind(),
        atlas_search::SearchErrorKind::EmbeddingUnavailable
    );
    let stale_override = AtlasRuntime::resolve(AtlasRuntimeOptions {
        default_search_profile: Some(atlas_domain::SearchProfileId::new("embeddinggemma")),
        overrides: AtlasPathOverrides {
            index_path: Some(runtime.index_path().into()),
            embedding_cache_root: Some(runtime.embedding_cache_root().into()),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let stale_override = stale_override
        .with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root));
    assert!(stale_override.read_workspace().is_ok());
    assert_eq!(
        stale_override
            .warm_default_search_profile()
            .unwrap_err()
            .kind(),
        atlas_search::SearchErrorKind::VectorReadinessRequired
    );
    let reader = runtime.open_index().unwrap();
    let status = runtime.search_profile_readiness(&reader.context().search_profiles);
    assert_eq!(status.len(), 1);
    assert!(!status[0].usable && !status[0].assets_ready);
}

#[test]
fn incompatible_database_is_not_replaced_by_setup() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    source(&paths);
    fs::write(&paths.index_path, b"old incompatible artifact").unwrap();
    let report = crate::setup::ensure_setup(&paths, options(true));
    assert!(!report.ready);
    let report = crate::setup::ensure_setup(&paths, options(false));
    assert!(!report.ready);
    assert!(report.build.is_none());
    assert_eq!(
        fs::read(&paths.index_path).unwrap(),
        b"old incompatible artifact"
    );
}

#[test]
fn invalid_profile_selection_cannot_fetch_assets_or_replace_the_artifact() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(dir.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let original = fs::read(&paths.index_path).unwrap();
    for ids in [vec!["bge-base", "bge-base"], vec!["unknown"]] {
        let report = crate::setup::ensure_setup(
            &paths,
            SetupOptions {
                target: ReferenceTarget::Full,
                search_profiles: ids
                    .into_iter()
                    .map(atlas_domain::SearchProfileId::new)
                    .collect(),
                check: false,
                offline: false,
                force_rebuild: true,
                ..Default::default()
            },
        );
        assert!(!report.ready);
        assert!(report.build.is_none());
        assert!(
            report
                .actions
                .iter()
                .chain(report.checks.iter())
                .any(|action| action.status == SetupActionStatus::Failed)
        );
        assert!(
            !report
                .actions
                .iter()
                .any(|action| action.kind == SetupActionKind::FetchSource)
        );
        assert!(!paths.embedding_cache_root.exists());
        assert_eq!(fs::read(&paths.index_path).unwrap(), original);
    }
}

#[test]
fn omitted_setup_preserves_requested_single_or_both_profiles_before_asset_work() {
    for gemma_only in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let paths = paths(directory.path());
        let record = atlas_search::test_support::record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"One","type":"effect"}),
        );
        let mut input = atlas_search::test_support::input_with_both_profiles(vec![record]);
        if gemma_only {
            input
                .context
                .search_profiles
                .retain(|p| p.profile_id.as_str() == "embeddinggemma");
            input
                .semantic_units
                .retain(|p| p.profile_id.as_str() == "embeddinggemma");
        }
        publish_input(&paths.index_path, &input).unwrap();
        let expected = input
            .context
            .search_profiles
            .iter()
            .map(|p| p.profile_id.clone())
            .collect::<Vec<_>>();
        let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
        let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
        atlas_index::write_requested_reference_config(
            &write,
            &atlas_index::RequestedReferenceConfig {
                source_root: paths.source_root.clone(),
                manifest_path: None,
                indexing_locale: "en".into(),
                search_profiles: expected.clone(),
            },
        )
        .unwrap();
        write.commit().unwrap();
        let report = crate::setup::ensure_setup(
            &paths,
            SetupOptions {
                check: true,
                offline: true,
                ..Default::default()
            },
        );
        assert_eq!(
            report
                .search_profiles
                .iter()
                .map(|p| p.profile_id.clone())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(!paths.embedding_cache_root.exists());
        let reader = open_reader(&paths.index_path).unwrap();
        assert_eq!(
            reader.context().search_profiles,
            input.context.search_profiles
        );
    }
}

#[test]
#[ignore = "requires verified local Gemma assets; bounded query/session recovery"]
fn actual_gemma_only_implicit_default_retains_query_usability_after_disk_assets_disappear() {
    use atlas_embedding_contract::EmbeddingModelId;
    let cache = std::env::var_os("ATLAS_TEST_MODEL_CACHE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .map(|p| p.join(".cache/hf-models"))
                .find(|p| {
                    EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, p)
                        .model_dir()
                        .join("onnx/model.onnx_data")
                        .is_file()
                })
                .expect("set ATLAS_TEST_MODEL_CACHE to the verified Gemma cache")
        });
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let isolated = EmbeddingRuntimeConfig::new(
        EmbeddingModelId::EmbeddingGemma300M,
        &paths.embedding_cache_root,
    );
    let source = EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, cache);
    for file in required_embedding_model_cache_files(&isolated) {
        fs::create_dir_all(file.local_path.parent().unwrap()).unwrap();
        fs::copy(source.model_dir().join(file.source_path), file.local_path).unwrap();
    }
    let mut input = atlas_search::test_support::input_with_both_profiles(vec![
        atlas_search::test_support::record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"One","type":"effect"}),
        ),
    ]);
    input
        .context
        .search_profiles
        .retain(|p| p.profile_id.as_str() == "embeddinggemma");
    input
        .semantic_units
        .retain(|p| p.profile_id.as_str() == "embeddinggemma");
    publish_input(&paths.index_path, &input).unwrap();
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            index_path: Some(paths.index_path),
            embedding_cache_root: Some(paths.embedding_cache_root.clone()),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let runtime =
        runtime.with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root));
    let profile = runtime
        .read_workspace()
        .unwrap()
        .retrieval()
        .query_profile(None)
        .unwrap();
    let prepared = runtime
        .prepare_query(profile.clone(), "forest guardian")
        .unwrap();
    let mut operation = runtime.read_workspace().unwrap();
    operation.retrieval_mut().bind_query(prepared).unwrap();
    let retrieval = operation.retrieval();
    assert_eq!(
        retrieval.default_search_profile().as_str(),
        "embeddinggemma"
    );
    let ready = runtime.search_profile_readiness(&input.context.search_profiles);
    assert_eq!(ready.len(), 1);
    assert!(ready[0].assets_ready && ready[0].usable);
    fs::remove_dir_all(isolated.model_dir()).unwrap();
    let retained = runtime.search_profile_readiness(&input.context.search_profiles);
    assert!(!retained[0].assets_ready);
    assert!(
        retained[0].usable,
        "loaded verified session survives unlinking its private disk view"
    );
    // Preparation validates the native vector against the admitted dimensions.
    assert_eq!(input.context.search_profiles[0].dimensions, 768);
    let retained_query = runtime.prepare_query(profile, "forest guardian").unwrap();
    runtime
        .read_workspace()
        .unwrap()
        .retrieval_mut()
        .bind_query(retained_query)
        .unwrap();
    assert!(
        !atlas_embedding_contract::EmbeddingRuntimeConfig::new(
            EmbeddingModelId::BgeBaseEnV15,
            paths.embedding_cache_root
        )
        .model_dir()
        .exists()
    );
}

#[test]
fn check_retains_both_missing_model_and_profile_repair_causes() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    for offline in [false, true] {
        let report = crate::setup::ensure_setup(
            &paths,
            SetupOptions {
                check: true,
                offline,
                search_profiles: vec![atlas_domain::SearchProfileId::new("bge-base")],
                ..Default::default()
            },
        );
        assert_eq!(report.exit_code_class(), SetupExitClass::NotReady);
        assert_eq!(
            report.actions.iter().map(|a| a.cause).collect::<Vec<_>>(),
            [
                Some(if offline {
                    SetupCause::Offline
                } else {
                    SetupCause::ModelUnavailable
                }),
                Some(SetupCause::ProfilesChanged)
            ]
        );
        assert!(
            open_reader(&paths.index_path)
                .unwrap()
                .context()
                .search_profiles
                .is_empty()
        );
        assert!(!paths.embedding_cache_root.exists());
    }
}

#[test]
fn fresh_omitted_setup_selects_base_without_installing_during_check() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let report = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            check: true,
            offline: true,
            ..Default::default()
        },
    );
    assert_eq!(report.search_profiles.len(), 1);
    assert_eq!(report.search_profiles[0].profile_id.as_str(), "bge-base");
    assert!(!paths.embedding_cache_root.exists());
}

#[test]
fn incompatible_supplied_source_preserves_published_reference_and_saved_state() {
    use atlas_local_state::{LocalStateRead, LocalStateWrite, NewEncounter, NewSavedList};
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    LocalStateWrite::for_local(&write)
        .unwrap()
        .saved_lists()
        .create(NewSavedList {
            slug: "keep".into(),
            name: "Keep".into(),
            description: None,
            tags: vec![],
        })
        .unwrap();
    LocalStateWrite::for_local(&write)
        .unwrap()
        .encounters()
        .create(NewEncounter {
            tags: vec![],
            slug: "keep-encounter".into(),
            name: "Keep encounter".into(),
            description: None,
            note: None,
        })
        .unwrap();
    write.commit().unwrap();
    let before = workspace
        .read(WORKSPACE_SCHEMA_VERSION)
        .unwrap()
        .reference_revision()
        .unwrap();
    let manifest = paths.source_root.join("module.json");
    let mismatched = r#"{"id":"pf2e","version":"7.9.1","packs":[]}"#;
    fs::write(&manifest, mismatched).unwrap();
    for check in [true, false] {
        let mut opts = options(check);
        opts.offline = false;
        let report = crate::setup::ensure_setup(&paths, opts);
        assert!(!report.ready);
        assert!(report.readiness.source.reason.unwrap().contains("7.9.1"));
        assert!(
            !report
                .actions
                .iter()
                .any(|a| a.kind == SetupActionKind::FetchSource)
        );
        assert_eq!(fs::read_to_string(&manifest).unwrap(), mismatched);
    }
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(read.reference_revision().unwrap(), before);
    assert_eq!(
        LocalStateRead::for_local(&read)
            .unwrap()
            .saved_lists()
            .list(true)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        LocalStateRead::for_local(&read)
            .unwrap()
            .encounters()
            .list()
            .unwrap()
            .len(),
        1
    );
    assert!(atlas_runtime::open_workspace_index(&paths.index_path).is_ok());
}

#[test]
fn missing_managed_source_in_check_or_offline_mode_is_never_created() {
    for (check, offline) in [(true, false), (false, true)] {
        let temp = tempfile::tempdir().unwrap();
        let mut paths = paths(temp.path());
        paths.source_root_explicit = false;
        paths.managed_source_root = paths.source_root.clone();
        let mut opts = options(check);
        opts.offline = offline;
        let report = crate::setup::ensure_setup(&paths, opts);
        assert!(!report.ready);
        assert!(!paths.source_root.exists());
        assert!(
            report
                .actions
                .iter()
                .any(|a| a.kind == SetupActionKind::FetchSource
                    && a.cause
                        == Some(if offline {
                            SetupCause::Offline
                        } else {
                            SetupCause::SourceUnavailable
                        })
                    && a.status
                        == if offline {
                            SetupActionStatus::Blocked
                        } else {
                            SetupActionStatus::Planned
                        })
        );
    }
}

#[test]
fn setup_reprepares_prerequisites_from_old_selection_policy() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    fs::write(paths.source_root.join("packs/items/one.json"), r#"{"_id":"aaaaaaaaaaaaaaaa","name":"Feat","type":"feat","system":{"prerequisites":{"value":[{"value":"<strong>expert</strong> in Medicine"}]}}}"#).unwrap();
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    atlas_index::test_support::set_content_selection_version(
        &paths.index_path,
        WORKSPACE_SCHEMA_VERSION,
        "structural-source-sections/v2",
    )
    .unwrap();
    assert!(open_reader(&paths.index_path).is_err());
    assert!(!crate::setup::ensure_setup(&paths, options(true)).ready);
    let rebuilt = crate::setup::ensure_setup(&paths, options(false));
    assert!(rebuilt.ready, "{:?}", rebuilt.actions);
    assert!(rebuilt.build.is_some());
    let reader = open_reader(&paths.index_path).unwrap();
    assert_eq!(
        reader.context().content_selection_version,
        "structural-source-sections/v4"
    );
    let report = atlas_index::validate_reference(reader.workspace_session().connection()).unwrap();
    assert_eq!(report.prepared_fields, 1);
}

#[test]
fn explicit_setup_replaces_prior_model_and_preserves_saved_state() {
    use atlas_local_state::{LocalStateRead, LocalStateWrite, NewEncounter, NewSavedList};
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let state = LocalStateWrite::for_local(&write).unwrap();
    let list = state
        .saved_lists()
        .create(NewSavedList {
            slug: "keep-upgrade".into(),
            name: "Keep through model upgrade".into(),
            description: Some("Personal notes".into()),
            tags: vec!["campaign".into()],
        })
        .unwrap();
    let encounter = state
        .encounters()
        .create(NewEncounter {
            tags: vec![],
            slug: "keep-upgrade".into(),
            name: "Active encounter".into(),
            description: None,
            note: Some("Do not reset".into()),
        })
        .unwrap();
    let mut context = atlas_index::read_stored_reference_context(write.connection())
        .unwrap()
        .unwrap();
    context.source_contract =
        "6bf64da835272af22c53db729cb28d18a87e8dee999c11b154fb3e772befdeb8".into();
    let json = serde_json::to_string(&context).unwrap();
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET context_hash=?1,context_json=?2",
            [atlas_search::test_support::hash(json.as_bytes()), json],
        )
        .unwrap();
    let before = write.reference_revision().unwrap();
    write.commit().unwrap();
    assert!(atlas_runtime::open_workspace_index(&paths.index_path).is_err());
    assert!(!crate::setup::ensure_setup(&paths, options(true)).ready);
    // An unsuccessful preparation retains the old publication and saved domains.
    fs::write(
        paths.source_root.join("packs/items/one.json"),
        "invalid JSON",
    )
    .unwrap();
    assert!(!crate::setup::ensure_setup(&paths, options(false)).ready);
    assert_eq!(
        workspace
            .read(WORKSPACE_SCHEMA_VERSION)
            .unwrap()
            .reference_revision()
            .unwrap(),
        before
    );
    source(&paths);
    let report = crate::setup::ensure_setup(&paths, options(false));
    assert!(report.ready, "{report:?}");
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert!(read.reference_revision().unwrap() > before);
    let state = LocalStateRead::for_local(&read).unwrap();
    assert_eq!(state.saved_lists().list(true).unwrap(), vec![list]);
    assert_eq!(state.encounters().list().unwrap(), vec![encounter]);
    assert_eq!(
        atlas_index::read_stored_reference_context(read.connection())
            .unwrap()
            .unwrap()
            .source_contract,
        atlas_foundry_model::SOURCE_CONTRACT_ID
    );
    drop(read);
    assert!(atlas_runtime::open_workspace_index(&paths.index_path).is_ok());
}

#[test]
fn setup_check_plans_missing_glossary_coverage_without_publishing() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let mut context = atlas_index::read_stored_reference_context(write.connection())
        .unwrap()
        .unwrap();
    let fingerprint = context.source_fingerprint.clone();
    context.reference_preparation = None;
    let json = serde_json::to_string(&context).unwrap();
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET context_hash=?1,context_json=?2",
            [atlas_search::test_support::hash(json.as_bytes()), json],
        )
        .unwrap();
    let revision = write.reference_revision().unwrap();
    write.commit().unwrap();

    let check = crate::setup::ensure_setup(&paths, options(true));
    assert!(!check.ready);
    assert!(
        check
            .actions
            .iter()
            .any(|action| action.kind == SetupActionKind::BuildIndex
                && action.status == SetupActionStatus::Planned)
    );
    assert_eq!(
        workspace
            .read(WORKSPACE_SCHEMA_VERSION)
            .unwrap()
            .reference_revision()
            .unwrap(),
        revision
    );

    let rebuilt = crate::setup::ensure_setup(&paths, options(false));
    assert!(rebuilt.ready, "{rebuilt:?}");
    assert!(rebuilt.build.is_some());
    let reader = open_reader(&paths.index_path).unwrap();
    assert_eq!(
        reader.reference_coverage(),
        atlas_index::ReferenceCoverage::Complete
    );
    assert_eq!(reader.context().source_fingerprint, fingerprint);
    assert!(!paths.embedding_cache_root.exists());
}

#[test]
fn setup_uses_bundled_supplement_without_creating_or_reading_a_disk_cache() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    source(&paths);
    let cache = directory.path().join("reference-supplements");
    assert!(!crate::setup::ensure_setup(&paths, options(true)).ready);
    assert!(!cache.exists());
    let built = crate::setup::ensure_setup(&paths, options(false));
    assert!(built.ready && built.build.is_some(), "{built:?}");
    assert!(!cache.exists());

    fs::write(&cache, b"unrelated old cache contents").unwrap();
    for check in [true, false] {
        let report = crate::setup::ensure_setup(&paths, options(check));
        assert!(report.ready && report.build.is_none(), "{report:?}");
        assert_eq!(fs::read(&cache).unwrap(), b"unrelated old cache contents");
    }
}

#[test]
fn failed_managed_acquisition_preserves_valid_intent_and_an_older_readable_publication() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = paths(dir.path());
    source(&paths);
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    let original = paths.source_root.clone();
    let before = open_reader(&paths.index_path)
        .unwrap()
        .artifact_instance()
        .generation();
    // Prevent acquisition before network access while retaining a valid requested path.
    let blocked = dir.path().join("blocked-cache");
    fs::write(&blocked, "unavailable directory").unwrap();
    paths.managed_source_root =
        blocked.join(atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT);
    paths.source_root.clone_from(&paths.managed_source_root);
    let failed = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            offline: false,
            ..options(false)
        },
    );
    assert!(!failed.ready);
    assert!(
        failed
            .actions
            .iter()
            .any(|action| action.kind == SetupActionKind::FetchSource
                && action.status == SetupActionStatus::Failed)
    );
    let reader = open_reader(&paths.index_path).unwrap();
    assert_eq!(reader.artifact_instance().generation(), before);
    let request = atlas_index::read_requested_reference_config(reader.workspace_session())
        .unwrap()
        .unwrap();
    assert_eq!(request.source_root, paths.managed_source_root);
    assert!(crate::source_acquisition::validate(&request.source_root).is_err());
    drop(reader);
    paths.source_root = original;
    let missing = crate::setup::ensure_setup(
        &paths,
        SetupOptions {
            locale: Some("fr".into()),
            ..options(false)
        },
    );
    assert!(!missing.ready);
    let reader = open_reader(&paths.index_path).unwrap();
    assert_eq!(reader.artifact_instance().generation(), before);
    assert_eq!(
        atlas_index::read_requested_reference_config(reader.workspace_session())
            .unwrap()
            .unwrap()
            .indexing_locale,
        "fr"
    );
    drop(reader);
    fs::write(paths.source_root.join("static/lang/fr.json"), "{}").unwrap();
    assert!(crate::setup::ensure_setup(&paths, options(false)).ready);
    assert_eq!(
        open_reader(&paths.index_path)
            .unwrap()
            .context()
            .indexing_locale,
        "fr"
    );
}
