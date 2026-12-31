use crate::test_support::{fixture_paths as paths, publish_input};
use crate::*;
use serde_json::json;
#[test]
fn startup_backfills_filter_catalog_without_source_or_inference() {
    assert_projection_backfill(true, false);
}

#[test]
fn startup_backfills_lexical_rows_without_source_or_inference() {
    assert_projection_backfill(false, true);
}

#[test]
fn startup_backfills_query_and_lexical_rows_together() {
    assert_projection_backfill(true, true);
}

fn assert_projection_backfill(query_changed: bool, lexical_changed: bool) {
    use atlas_local_state::*;
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let record = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({
            "_id":"testCreature1000","type":"npc","name":"Test Creature",
            "system":{"details":{"publicNotes":"<h2>Frozen Grave</h2><p>A patient guardian.</p>"},"abilities":{"str":{"mod":0}},"skills":{"athletics":{"base":25}}},
            "items":[{"_id":"dddddddddddddddd","name":"Flame Lance","type":"spell",
                "system":{"traits":{"value":["fire"]}}}]
        }),
    );
    let input = atlas_search::test_support::input(vec![record], true);
    publish_input(&paths.index_path, &input).unwrap();
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let state = LocalStateWrite::for_local(&write).unwrap();
    let list = state
        .saved_lists()
        .create(NewSavedList {
            slug: "kept-list".into(),
            name: "Kept list".into(),
            description: Some("Personal notes".into()),
            tags: vec!["campaign".into()],
        })
        .unwrap();
    let key = input.records[0].record.key().clone();
    state
        .saved_lists()
        .add_resolved_item(
            &list.list_key,
            ResolvedSavedListItem {
                record_key: key.clone(),
                title_snapshot: "Test Creature".into(),
                kind_snapshot: Some("creature".into()),
                note: Some("Use next session".into()),
            },
        )
        .unwrap();
    let encounter = Encounter {
        round_duration_seconds: 6,
        encounter_key: "historical-encounter".into(),
        slug: "kept-encounter".into(),
        name: "Kept encounter".into(),
        description: None,
        note: Some("In progress".into()),
        archived: false,
        round_number: 1,
        current_turn_participant_key: None,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        revision: 0,
        difficulty_reference: Default::default(),
    };
    write
        .connection()
        .execute(
            "INSERT INTO encounters(encounter_key,slug,name,note,archived,created_at,updated_at,owner_id)
         VALUES (?1,?2,?3,?4,?5,?6,?7,(SELECT id FROM principals WHERE principal_key='local'))",
            rusqlite::params![
                encounter.encounter_key,
                encounter.slug,
                encounter.name,
                encounter.note,
                encounter.archived,
                encounter.created_at,
                encounter.updated_at
            ],
        )
        .unwrap();
    write
        .connection()
        .execute(
            "INSERT INTO encounter_participants (
            encounter_id,participant_key,record_key,participant_kind,participant_variant,
            position,display_name,record_title_snapshot,record_kind_snapshot,side,
            initiative,initiative_order,max_hp,current_hp,temporary_hp,note,
            hp_origin,variant_origin,created_at,updated_at)
         SELECT id,'kept-participant',?2,'creature','elite',0,'Wounded creature',
            'Test Creature','creature','enemy',21,1,40,13,5,'Do not reset HP',
            'explicit','explicit','before','before'
         FROM encounters WHERE encounter_key=?1",
            rusqlite::params![encounter.encounter_key, key.to_string()],
        )
        .unwrap();
    let participant_rows =
        |connection: &rusqlite::Connection| {
            let mut statement = connection.prepare(
            "SELECT participant_key,record_key,participant_kind,participant_variant,position,
             display_name,record_title_snapshot,record_kind_snapshot,side,initiative,
             initiative_order,max_hp,current_hp,temporary_hp,defeated,hidden,note,
             hp_origin,variant_origin,created_at,updated_at,revision
             FROM encounter_participants ORDER BY participant_key"
        ).unwrap();
            let column_count = statement.column_count();
            statement
                .query_map([], |row| {
                    (0..column_count)
                        .map(|column| row.get::<_, rusqlite::types::Value>(column))
                        .collect::<rusqlite::Result<Vec<_>>>()
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
    let saved_list = state
        .saved_lists()
        .get_with_items(&list.list_key)
        .unwrap()
        .unwrap();
    let saved_participants = participant_rows(write.connection());
    let model = &input.context.search_profiles[0];
    let unit = &input.semantic_units[0];
    let id: i64 = write.connection().query_row(
        "SELECT input_id FROM embedding_inputs i JOIN embedding_models m USING(model_id) WHERE m.identity_json=? AND lower(hex(i.input_hash))=?",
        (serde_json::to_string(model).unwrap(),&unit.input_hash), |row| row.get(0),
    ).unwrap();
    let bytes = unit
        .vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect::<Vec<_>>();
    let hash = atlas_search::test_support::hash(&bytes);
    let hash = (0..hash.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hash[offset..offset + 2], 16).unwrap())
        .collect::<Vec<_>>();
    write.connection().execute(
        "INSERT INTO pending_embedding_values(input_id,vector,vector_hash,cached_at) VALUES(?,?,?,0)",
        rusqlite::params![id,bytes,hash],
    ).unwrap();
    // Inspect each retained occurrence across metadata refresh.
    let stored_vectors = crate::test_support::occurrence_vector_bits;
    let vectors_before = stored_vectors(write.connection());
    assert!(!vectors_before.is_empty());
    let before = write.reference_revision().unwrap();
    if query_changed {
        assert_eq!(
            write
                .connection()
                .execute(
                    "UPDATE actor_projection SET ability_str=9,skill_athletics_modifier=11",
                    []
                )
                .unwrap(),
            1
        );
        write
            .connection()
            .execute(
                "UPDATE artifact_context SET query_catalog_sha256=zeroblob(32)",
                [],
            )
            .unwrap();
    }
    if lexical_changed {
        write
            .connection()
            .execute(
                "UPDATE lexical_units SET identity_terms='obsolete inherited name',input_hash=printf('%064x',unit_id)",
                [],
            )
            .unwrap();
        write.connection().execute(
            "INSERT INTO verified_aliases(record_id,alias,alias_lookup_key,evidence_json) SELECT record_id,'Snow Keeper','snow keeper','\"source redirect\"' FROM records",
            [],
        ).unwrap();
        write
            .connection()
            .execute(
                "UPDATE lexical_units SET alias_terms='Snow Keeper' WHERE unit_kind='root_name'",
                [],
            )
            .unwrap();
    }
    let json: String = write
        .connection()
        .query_row("SELECT context_json FROM artifact_context", [], |row| {
            row.get(0)
        })
        .unwrap();
    let mut context: atlas_index::SourceArtifactBuildContext = serde_json::from_str(&json).unwrap();
    if query_changed {
        context.query_catalog_version = atlas_index::query::QUERY_CAPABILITY_VERSION - 1;
    }
    if lexical_changed {
        context.lexical_selection_version = "curated-lexical/v1".into();
    }
    let json = serde_json::to_string(&context).unwrap();
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET context_hash=?1,context_json=?2",
            [atlas_search::test_support::hash(json.as_bytes()), json],
        )
        .unwrap();

    write.commit().unwrap();
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root.clone()),
            embedding_cache_root: Some(paths.embedding_cache_root.clone()),
            index_path: Some(paths.index_path.clone()),
        },
        ..Default::default()
    })
    .unwrap();
    assert!(runtime.upgrade_workspace_if_present().unwrap());
    let expected_revision = before + 1;
    assert_eq!(
        runtime
            .read_workspace()
            .unwrap()
            .reference_revision()
            .unwrap(),
        expected_revision
    );
    assert!(!runtime.upgrade_workspace_if_present().unwrap());
    {
        let read = workspace.read(crate::WORKSPACE_SCHEMA_VERSION).unwrap();
        let state = LocalStateRead::for_local(&read).unwrap();
        assert_eq!(
            state
                .saved_lists()
                .get_with_items(&list.list_key)
                .unwrap()
                .unwrap(),
            saved_list
        );
        assert_eq!(participant_rows(read.connection()), saved_participants);
        let saved_encounter = state
            .encounters()
            .get_with_participants(&encounter.encounter_key)
            .unwrap()
            .unwrap();
        assert_eq!(saved_encounter.encounter, encounter);
        assert!(!saved_encounter.participants[0].hazard_disabled);
        assert_eq!(stored_vectors(read.connection()), vectors_before);
        assert_eq!(read.reference_revision().unwrap(), expected_revision);
        for phrase in ["Test Creature", "Flame Lance", "Frozen Grave"]
            .into_iter()
            .chain(lexical_changed.then_some("Snow Keeper"))
        {
            let matches: i64 = read
                .connection()
                .query_row(
                    "SELECT count(*) FROM lexical_fts WHERE lexical_fts MATCH ?",
                    [phrase],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(matches > 0, "missing migrated FTS match: {phrase}");
        }
        let reader = runtime.open_index().unwrap();
        let query =
            atlas_index::validate_query(&atlas_domain::QueryPredicate::boolean(true)).unwrap();
        for phrase in ["Test Creature", "Frozen Grave"]
            .into_iter()
            .chain(lexical_changed.then_some("Snow Keeper"))
        {
            let matches = reader
                .lexical_candidates(
                    phrase,
                    &query,
                    None,
                    atlas_domain::SearchContentScope::Core,
                    100,
                )
                .unwrap();
            assert!(!matches.is_empty(), "missing rebuilt Core match: {phrase}");
            assert!(matches.iter().all(|hit| hit.location.record == key));
        }
        assert!(
            reader
                .lexical_candidates(
                    "Flame Lance",
                    &query,
                    None,
                    atlas_domain::SearchContentScope::Core,
                    100,
                )
                .unwrap()
                .is_empty(),
            "a creature's carried spell is not Core lexical content"
        );
        if lexical_changed {
            let aliases: i64 = read.connection().query_row(
            "SELECT count(*) FROM lexical_units WHERE unit_kind='root_alias' AND alias_terms='Snow Keeper'",
            [], |row| row.get(0),
        ).unwrap();
            assert_eq!(aliases, 1);
        }
        let cached: Vec<u8> = read.connection().query_row(
            "SELECT p.vector FROM pending_embedding_values p JOIN embedding_inputs i USING(input_id) JOIN embedding_models m USING(model_id) WHERE m.identity_json=? AND lower(hex(i.input_hash))=?",
            (serde_json::to_string(model).unwrap(),&unit.input_hash),|row|row.get(0),
        ).unwrap();
        assert_eq!(
            cached,
            unit.vector
                .iter()
                .flat_map(|value| value.to_le_bytes())
                .collect::<Vec<_>>()
        );
    }
    assert!(!paths.source_root.exists());
    {
        let read = workspace.read(crate::WORKSPACE_SCHEMA_VERSION).unwrap();
        let facts: (i64, i64) = read
            .connection()
            .query_row(
                "SELECT ability_str,skill_athletics_modifier FROM actor_projection",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(facts, (0, 25));
    }
    assert!(!paths.embedding_cache_root.exists());
    assert!(!runtime.has_query_inference());
    // A current-version catalog with a bad fingerprint is corruption.
    let write = workspace.write(crate::WORKSPACE_SCHEMA_VERSION).unwrap();
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET query_catalog_sha256=zeroblob(32)",
            [],
        )
        .unwrap();
    write.commit().unwrap();
    let error = runtime.upgrade_workspace_if_present().unwrap_err();
    assert!(
        error
            .to_string()
            .contains("filter catalog differs from executable bindings"),
        "{error}"
    );
    assert_eq!(
        workspace
            .read(crate::WORKSPACE_SCHEMA_VERSION)
            .unwrap()
            .reference_revision()
            .unwrap(),
        before + 1
    );
}
#[test]
fn stored_vector_runtime_needs_no_query_model_but_full_mode_does() {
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
    let validation = runtime
        .validate_index_report(ReferenceTarget::Full)
        .unwrap();
    assert_eq!(validation.roots, 1);
    assert_eq!(validation.checked_snapshots, 1);
    assert_eq!(validation.semantic_units, 1);
    let statistics = runtime
        .check_index_report(ReferenceTarget::Records)
        .unwrap();
    assert_eq!(statistics.records, 1);
    assert_eq!(statistics.product_records, 1);
    assert_eq!(statistics.semantic_units, 1);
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
            .expect("a stored-only runtime cannot infer queries")
            .kind(),
        atlas_search::SearchErrorKind::VectorReadinessRequired
    );
    let reader = runtime.open_index().unwrap();
    let metadata = runtime.search_profile_readiness(&reader.context().search_profiles);
    assert_eq!(metadata.len(), 1);
    assert!(metadata[0].stored_vectors);
    assert!(!metadata[0].assets_ready);
    assert!(!metadata[0].usable);
    assert!(!runtime.has_query_inference());
}
#[test]
fn unsupported_runtime_default_fails_without_opening_assets_or_artifacts() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let result = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root),
            embedding_cache_root: Some(paths.embedding_cache_root),
            index_path: Some(paths.index_path),
        },
        default_search_profile: Some(atlas_domain::SearchProfileId::new("unknown")),
        ..Default::default()
    });
    let error = result.err().expect("unknown runtime default must fail");
    assert_eq!(
        error.kind(),
        &crate::RuntimeErrorKind::UnsupportedSearchProfile
    );
    assert!(error.to_string().contains("unknown"));
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[test]
fn search_default_uses_workspace_preference_and_explicit_override_on_the_admitted_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let base = atlas_domain::SearchProfileId::new("bge-base");
    let gemma = atlas_domain::SearchProfileId::new("embeddinggemma");
    let options = AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            index_path: Some(paths.index_path.clone()),
            ..Default::default()
        },
        ..Default::default()
    };
    let runtime = AtlasRuntime::resolve(options.clone()).unwrap();
    let input = atlas_search::test_support::input_with_both_profiles(vec![
        atlas_search::test_support::record(
            "items",
            "Item",
            serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","name":"Wand","type":"equipment"}),
        ),
    ]);
    let workspace = crate::initialize_workspace(&paths.index_path).unwrap();
    atlas_index::test_support::publish_input_in(
        &workspace,
        crate::WORKSPACE_SCHEMA_VERSION,
        &input,
    )
    .unwrap();

    let first = runtime.read_workspace().unwrap();
    assert_eq!(first.retrieval().default_search_profile(), &base);
    let write = workspace.write(crate::WORKSPACE_SCHEMA_VERSION).unwrap();
    let revision = write.reference_revision().unwrap();
    atlas_index::set_preferred_search_profile(write.connection(), Some(&gemma)).unwrap();
    write.commit().unwrap();
    let next = runtime.read_workspace().unwrap();
    assert_eq!(first.retrieval().default_search_profile(), &base);
    assert_eq!(next.retrieval().default_search_profile(), &gemma);
    assert_eq!(
        next.retrieval().artifact_instance().reference_revision(),
        revision
    );
    drop((first, next));

    let explicit = AtlasRuntime::resolve(AtlasRuntimeOptions {
        default_search_profile: Some(base.clone()),
        ..options
    })
    .unwrap();
    assert_eq!(
        explicit
            .read_workspace()
            .unwrap()
            .retrieval()
            .default_search_profile(),
        &base
    );
}

#[test]
fn current_reference_startup_and_reading_continue_during_publisher_preparation() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let record = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({"_id":"testCreature1000","type":"npc","name":"Test Creature"}),
    );
    publish_input(
        &paths.index_path,
        &atlas_search::test_support::input(vec![record], true),
    )
    .unwrap();
    let workspace = atlas_storage::Workspace::at(&paths.index_path).unwrap();
    let before = workspace
        .read(crate::WORKSPACE_SCHEMA_VERSION)
        .unwrap()
        .reference_revision()
        .unwrap();
    let _publisher = workspace.update_owner().unwrap();
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root),
            embedding_cache_root: Some(paths.embedding_cache_root),
            index_path: Some(paths.index_path),
        },
        ..Default::default()
    })
    .unwrap();
    assert!(!runtime.upgrade_workspace_if_present().unwrap());
    assert_eq!(
        runtime
            .read_workspace()
            .unwrap()
            .reference_revision()
            .unwrap(),
        before
    );
}

#[test]
fn desktop_upgrade_preserves_new_guard_contention_after_probe() {
    let home = tempfile::tempdir().unwrap();
    let paths = paths(home.path());
    let runtime = AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            source_root: Some(paths.source_root),
            embedding_cache_root: Some(paths.embedding_cache_root),
            index_path: Some(paths.index_path.clone()),
        },
        ..Default::default()
    })
    .unwrap();
    let workspace = initialize_workspace(&paths.index_path).unwrap();
    for setup in [false, true] {
        let probe = runtime.check_workspace_if_present();
        assert!(probe.is_ok());
        let check = || {
            assert_eq!(
                runtime
                    .upgrade_desktop_workspace(|_| panic!("must not upgrade while busy"))
                    .unwrap_err()
                    .kind(),
                &RuntimeErrorKind::WorkspaceBusy
            )
        };
        if setup {
            let _guard = workspace.setup_guard().unwrap();
            check()
        } else {
            let _guard = workspace.service_guard().unwrap();
            check()
        }
    }
}
