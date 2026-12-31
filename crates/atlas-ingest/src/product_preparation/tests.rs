use super::*;
use atlas_embedding::TextEmbeddingTokenizer;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fs;

struct SourceFixture(tempfile::TempDir);
impl SourceFixture {
    fn new() -> Self {
        let fixture = Self(tempfile::tempdir().unwrap());
        fs::create_dir_all(fixture.0.path().join("packs/items")).unwrap();
        fs::create_dir_all(fixture.0.path().join("static/lang")).unwrap();
        fs::write(
            fixture.0.path().join("module.json"),
            r#"{"packs":[{"name":"items","label":"Items","type":"Item","path":"packs/items"}]}"#,
        )
        .unwrap();
        fixture.locale("Original localized text");
        fixture.document(
            "a",
            "aaaaaaaaaaaaaaaa",
            "Dependent",
            "<h2>Rules</h2><p>@UUID[Compendium.pf2e.items.Item.Target] @Localize[Rules]</p>",
        );
        fixture.document(
            "b",
            "bbbbbbbbbbbbbbbb",
            "Target",
            "<p>Original target body.</p>",
        );
        fixture
    }
    fn locale(&self, value: &str) {
        fs::write(
            self.0.path().join("static/lang/en.json"),
            serde_json::json!({"Rules":value}).to_string(),
        )
        .unwrap();
    }
    fn document(&self, path: &str, id: &str, name: &str, body: &str) {
        fs::write(self.0.path().join(format!("packs/items/{path}.json")),serde_json::json!({"_id":id,"name":name,"type":"effect","system":{"description":{"value":body}}}).to_string()).unwrap();
    }
    fn options(&self, name: &str) -> BuildArtifactOptions {
        BuildArtifactOptions {
            source_root: self.0.path().to_owned(),
            output_path: self.0.path().join(format!("{name}.sqlite")),
            manifest_path: None,
            locale: "en".into(),
            search_profiles: vec![],
            reuse_passage_layouts: true,
            embedding_batch_size: 8,
        }
    }
    fn build(&self, name: &str) {
        let options = self.options(name);
        let workspace =
            atlas_index::test_support::initialize_workspace(&options.output_path).unwrap();
        crate::build_artifact(
            &workspace,
            atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION,
            options,
        )
        .unwrap();
    }
}
fn components(path: &std::path::Path) -> Vec<(String, String)> {
    atlas_index::validate_artifact(path).unwrap();
    Connection::open(path).unwrap().prepare("SELECT r.key,d.digests_json FROM reference_component_digests d JOIN records r USING(record_id) ORDER BY r.key").unwrap().query_map([],|r|Ok((r.get(0)?,r.get(1)?))).unwrap().collect::<Result<_,_>>().unwrap()
}
#[test]
fn bounded_incremental_stream_matches_fresh_after_dependency_and_membership_changes() {
    let fixture = SourceFixture::new();
    fixture.build("incremental");
    let path = fixture.options("incremental").output_path;
    let c = Connection::open(&path).unwrap();
    c.execute_batch("INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at) VALUES(1,1,'kept','kept','Kept notes','now','now'); INSERT INTO saved_list_items(list_id,record_key,position,note,record_title_snapshot,added_at,updated_at) VALUES(1,'items:bbbbbbbbbbbbbbbb',0,'Retain target note','Target','now','now')").unwrap();
    let identity: i64 = c
        .query_row(
            "SELECT id FROM record_identity WHERE key='items:bbbbbbbbbbbbbbbb'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    for case in [
        "unchanged",
        "body",
        "add",
        "target removed",
        "reappear",
        "ambiguous name",
        "rename ambiguity",
        "locale",
        "renamed path",
        "changed key",
        "changed kind",
    ] {
        match case {
            "body" => fixture.document(
                "b",
                "bbbbbbbbbbbbbbbb",
                "Target",
                "<h2>Changed</h2><p>Changed body.</p>",
            ),
            "add" => fixture.document(
                "c",
                "cccccccccccccccc",
                "Other",
                "<p>Independent source.</p>",
            ),
            "target removed" => {
                fs::remove_file(fixture.0.path().join("packs/items/b.json")).unwrap()
            }
            "reappear" => {
                fixture.document("b", "bbbbbbbbbbbbbbbb", "Target", "<p>Returned body.</p>")
            }
            "ambiguous name" => {
                fixture.document("c", "cccccccccccccccc", "Target", "<p>Another target.</p>")
            }
            "rename ambiguity" => fixture.document(
                "c",
                "cccccccccccccccc",
                "Distinct",
                "<p>Another target.</p>",
            ),
            "locale" => fixture.locale("Changed localized text"),
            "renamed path" => fs::rename(
                fixture.0.path().join("packs/items/b.json"),
                fixture.0.path().join("packs/items/renamed.json"),
            )
            .unwrap(),
            "changed key" => fixture.document(
                "renamed",
                "ffffffffffffffff",
                "Target",
                "<p>New identity.</p>",
            ),
            "changed kind" => {
                fs::write(fixture.0.path().join("module.json"),r#"{"packs":[{"name":"items","label":"Items","type":"JournalEntry","path":"packs/items"}]}"#).unwrap();
                for (path, id) in [
                    ("a", "aaaaaaaaaaaaaaaa"),
                    ("renamed", "ffffffffffffffff"),
                    ("c", "cccccccccccccccc"),
                ] {
                    fs::write(
                        fixture.0.path().join(format!("packs/items/{path}.json")),
                        serde_json::json!({"_id":id,"name":"Changed document kind","pages":[]})
                            .to_string(),
                    )
                    .unwrap();
                }
            }
            _ => {}
        }
        fixture.build("incremental");
        fixture.build(case);
        assert_eq!(
            components(&path),
            components(&fixture.options(case).output_path),
            "{case}"
        );
        let saved: (String, String) = c
            .query_row(
                "SELECT l.name,i.note FROM saved_lists l JOIN saved_list_items i ON i.list_id=l.id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            saved,
            ("Kept notes".into(), "Retain target note".into()),
            "{case}"
        );
        assert_eq!(
            c.query_row(
                "SELECT id FROM record_identity WHERE key='items:bbbbbbbbbbbbbbbb'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            identity,
            "{case}"
        );
    }
}
#[test]
fn observed_preparation_counts_and_frame_sizes_are_separate_from_structural_window() {
    let fixture = SourceFixture::new();
    let small = prepare_fixture(&fixture.options("small-counters")).unwrap();
    assert_eq!(small.work.selection_calls, 2);
    assert_eq!(small.work.admitted_record_reads, 2);
    assert_eq!(small.work.main_fresh_preparations, 2);
    assert_eq!(small.work.alias_journal_reads, 0);
    assert_eq!(small.work.reusable_record_read_calls, 0);
    assert!(small.work.largest_source_bytes > 0);
    assert!(small.work.largest_prepared_frame_bytes > 0);
    assert_eq!(
        small.work.largest_prepared_frame_bytes,
        small.spool.max_record_frame_bytes()
    );
    for ordinal in 0..32 {
        fixture.document(
            &format!("extra{ordinal}"),
            &format!("{ordinal:016}"),
            "Independent",
            "<p>Same bounded source body.</p>",
        );
    }
    let large = prepare_fixture(&fixture.options("large-counters")).unwrap();
    assert_eq!(large.work.selection_calls, 34);
    assert_eq!(large.spool.record_count(), 34);
    assert_eq!(
        large.work.largest_prepared_frame_bytes,
        large.spool.max_record_frame_bytes()
    );
    assert!(
        large.work.largest_prepared_frame_bytes < small.work.largest_prepared_frame_bytes * 2,
        "a frame contains corpus-sized metadata"
    );
}

#[test]
fn changed_source_after_one_batch_discards_partial_frames_and_preserves_publication() {
    let fixture = SourceFixture::new();
    fixture.build("incremental");
    let options = fixture.options("incremental");
    let before = components(&options.output_path);
    let workspace = atlas_storage::Workspace::at(&options.output_path).unwrap();
    let schema = atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION;
    let reuse = ReferenceReuseReader::new(&workspace, schema).unwrap();
    let scratch = tempfile::tempdir().unwrap();

    // The final path sorts after a full batch of verified, addressable items.
    for i in 0..PREPARATION_REUSE_BATCH {
        fixture.document(&format!("item{i}"), &format!("{i:016}"), "Added", "Body");
    }
    fixture.document("z", "zzzzzzzzzzzzzzzz", "Last", "Original");
    let inputs = CapturedBuildInputs::capture(options.clone()).unwrap();
    fixture.document("z", "zzzzzzzzzzzzzzzz", "Last", "Changed after capture");
    let failure = prepare(&inputs, &reuse, scratch.path());
    assert!(
        matches!(failure, Err(IngestError::SourceUnavailable(message)) if message.contains("z.json"))
    );
    assert_eq!(fs::read_dir(scratch.path()).unwrap().count(), 0);
    assert_eq!(components(&options.output_path), before);

    let retry = CapturedBuildInputs::capture(options).unwrap();
    let prepared = prepare(&retry, &reuse, scratch.path()).unwrap();
    assert_eq!(prepared.source_report.reused_admissions, before.len());
    assert_eq!(prepared.spool.record_count(), PREPARATION_REUSE_BATCH + 3);
}

#[test]
fn stale_owned_metadata_cannot_remove_roots_or_advance_publication() {
    let fixture = SourceFixture::new();
    fixture.build("incremental");
    let options = fixture.options("incremental");
    fs::remove_file(fixture.0.path().join("packs/items/b.json")).unwrap();
    let prepared = prepare_fixture(&options).unwrap();
    fixture.document(
        "b",
        "bbbbbbbbbbbbbbbb",
        "Target",
        "<p>Restored before a newer publication.</p>",
    );
    fixture.build("incremental");
    let before = components(&options.output_path);
    let c = Connection::open(&options.output_path).unwrap();
    let revision: u64 = c
        .query_row("SELECT reference_revision FROM workspace", [], |r| r.get(0))
        .unwrap();
    let workspace = atlas_storage::Workspace::at(&options.output_path).unwrap();
    let schema = atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION;
    let owner = workspace.update_owner().unwrap();
    let scratch = atlas_index::BuildScratch::new(&owner).unwrap();
    let error = match atlas_index::PreparedPublication::new_in(
        &owner,
        schema,
        scratch.path(),
        prepared.spool,
    ) {
        Ok(_) => panic!("stale captured metadata was accepted"),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains("stale workspace revision"),
        "{error}"
    );
    assert_eq!(components(&options.output_path), before);
    assert_eq!(
        c.query_row("SELECT reference_revision FROM workspace", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        revision
    );
}

#[test]
fn ordinary_same_source_build_rejects_valid_but_unattested_retained_payload_changes() {
    for corruption in ["snapshot name", "prepared prose"] {
        let fixture = SourceFixture::new();
        fixture.build("attested");
        let options = fixture.options("attested");
        let c = Connection::open(&options.output_path).unwrap();
        c.execute_batch("INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at) VALUES(1,1,'kept','kept','Kept proof notes','now','now')").unwrap();
        let revision: u64 = c
            .query_row("SELECT reference_revision FROM workspace", [], |r| r.get(0))
            .unwrap();
        let context: (String, String) = c
            .query_row(
                "SELECT context_hash,context_json FROM artifact_context",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let proofs=c.prepare("SELECT record_id,recipe,digests_json FROM reference_component_digests ORDER BY record_id").unwrap().query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        let original_source = fs::read(fixture.0.path().join("packs/items/a.json")).unwrap();
        if corruption == "snapshot name" {
            let mut raw: serde_json::Value = serde_json::from_slice(&original_source).unwrap();
            raw["name"] = serde_json::json!("Altered cached name");
            let source = atlas_foundry_model::admit_document_source(
                "Item",
                atlas_foundry_model::SourceContext::new("fixture", "packs/items/a.json", "$"),
                &serde_json::to_vec(&raw).unwrap(),
            )
            .unwrap()
            .model
            .unwrap();
            c.execute("UPDATE record_bodies SET snapshot=? WHERE record_id=(SELECT record_id FROM records WHERE key='items:aaaaaaaaaaaaaaaa')",[atlas_index::test_support::altered_snapshot_for_fixture(&source).unwrap()]).unwrap();
        } else {
            atlas_index::test_support::alter_retained_html_for_fixture(
                &c,
                &"items:aaaaaaaaaaaaaaaa".parse().unwrap(),
                "/system/description/value",
                "Original localized text",
                "Altered cached prose",
            )
            .unwrap();
        }
        assert!(
            c.query_row("SELECT maintenance FROM workspace", [], |r| r
                .get::<_, Option<String>>(0))
                .unwrap()
                .is_none(),
            "fixture must exercise ordinary reuse, not maintenance recovery"
        );
        let workspace = atlas_storage::Workspace::at(&options.output_path).unwrap();
        let error = crate::build_artifact(
            &workspace,
            atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION,
            options.clone(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("component attestation"),
            "{corruption}: {error}"
        );
        assert_eq!(
            fs::read(fixture.0.path().join("packs/items/a.json")).unwrap(),
            original_source
        );
        assert_eq!(
            c.query_row("SELECT reference_revision FROM workspace", [], |r| r
                .get::<_, u64>(0))
                .unwrap(),
            revision
        );
        assert_eq!(
            c.query_row(
                "SELECT context_hash,context_json FROM artifact_context",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            )
            .unwrap(),
            context
        );
        let after=c.prepare("SELECT record_id,recipe,digests_json FROM reference_component_digests ORDER BY record_id").unwrap().query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        assert_eq!(after, proofs);
        assert_eq!(
            c.query_row("SELECT name FROM saved_lists WHERE id=1", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "Kept proof notes"
        );
        assert!(
            c.query_row("SELECT maintenance FROM workspace", [], |r| r
                .get::<_, Option<String>>(0))
                .unwrap()
                .is_none()
        );
    }
}

fn uniform_source(count: usize) -> SourceFixture {
    let fixture = SourceFixture::new();
    for name in ["a", "b"] {
        fs::remove_file(fixture.0.path().join(format!("packs/items/{name}.json"))).unwrap();
    }
    for ordinal in 0..count {
        fixture.document(
            &format!("root{ordinal:03}"),
            &format!("{ordinal:016x}"),
            "Independent",
            "<p>Same bounded source body.</p>",
        );
    }
    fixture
}

#[test]
fn production_admission_batches_count_real_sessions_and_bound_simultaneous_payloads() {
    for count in [1usize, 32, 129] {
        let fixture = uniform_source(count);
        fixture.build("prior");
        let options = fixture.options("prior");
        let workspace = atlas_storage::Workspace::at(&options.output_path).unwrap();
        let reuse = ReferenceReuseReader::new(
            &workspace,
            atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION,
        )
        .unwrap();
        let owner = workspace.update_owner().unwrap();
        let scratch = atlas_index::BuildScratch::new(&owner).unwrap();
        for subset in [false, true] {
            if subset {
                // With a single document, change it and exercise an empty reuse request.
                let first_changed = usize::from(count > 1);
                for ordinal in (first_changed..count).step_by(2) {
                    fixture.document(
                        &format!("root{ordinal:03}"),
                        &format!("{ordinal:016x}"),
                        "Independent",
                        "<p>Changed source body.</p>",
                    );
                }
            }
            let (prepared, connections) =
                atlas_storage::diagnostics::count_workspace_connections(|| {
                    prepare(
                        &CapturedBuildInputs::capture(options.clone())?,
                        &reuse,
                        scratch.path(),
                    )
                })
                .unwrap();
            let prepared = prepared.unwrap();
            let expected_records = match (count, subset) {
                (1, true) => 0,
                (_, true) => count.div_ceil(2),
                (_, false) => count,
            };
            let batches = if expected_records == 0 {
                0
            } else {
                count.div_ceil(PREPARATION_REUSE_BATCH)
            };
            assert_eq!(prepared.work.reusable_record_read_calls, expected_records);
            assert_eq!(prepared.work.reusable_record_read_batches, batches);
            assert_eq!(prepared.work.reusable_layout_read_calls, 0);
            assert_eq!(connections as usize, 1 + batches);
            assert_eq!(prepared.source_report.reused_admissions, expected_records);
            assert_eq!(prepared.spool.record_count(), count);
            assert_eq!(prepared.work.selection_calls, count);
            let overlap = prepared.work.largest_admission_overlap;
            assert_eq!(overlap.raw_sources, count.min(PREPARATION_REUSE_BATCH));
            assert_eq!(
                overlap.retained_records,
                expected_records.min(if subset { 16 } else { 32 })
            );
            assert_eq!(overlap.prepared_records, 0);
            assert_eq!(overlap.layout_roots, 0);
            assert!(
                prepared.work.largest_admission_batch_source_bytes
                    <= prepared.work.largest_source_bytes * PREPARATION_REUSE_BATCH
            );
            eprintln!(
                "admission_batches records={count} subset={subset} reads={expected_records} batches={batches} workspace_connections={} overlap={overlap:?}",
                connections
            );
        }
    }
}

fn tokenizer_only_options(fixture: &SourceFixture) -> BuildArtifactOptions {
    let shared = std::path::PathBuf::from(
        std::env::var_os("ATLAS_TEST_MODEL_CACHE").expect("set pinned tokenizer cache"),
    );
    // Validate the consumed asset through its normal owner before copying it.
    TextEmbeddingTokenizer::load_baseline(&shared).unwrap();
    let private = fixture.0.path().join("tokenizer-only");
    let source = atlas_embedding_contract::baseline_tokenizer_cache_file(&shared);
    let target = atlas_embedding_contract::baseline_tokenizer_cache_file(&private);
    fs::create_dir_all(target.local_path.parent().unwrap()).unwrap();
    fs::copy(source.local_path, &target.local_path).unwrap();
    let mut options = fixture.options("native-structure");
    options.search_profiles = vec![atlas_embedding_contract::EmbeddingRuntimeConfig::new(
        atlas_embedding_contract::EmbeddingModelId::BgeBaseEnV15,
        private,
    )];
    assert!(
        !options.search_profiles[0]
            .model_dir()
            .join("onnx/model.onnx")
            .exists()
    );
    options
}

#[test]
#[ignore = "requires the pinned tokenizer, no model weights"]
fn edited_passage_only_sends_new_inputs_to_inference() {
    let fixture = SourceFixture::new();
    let options = tokenizer_only_options(&fixture);
    let publish = || {
        let inputs = crate::build::publish_fixture_without_inference(&options).unwrap();
        let unique: BTreeMap<_, _> = inputs
            .iter()
            .map(|input| (input.input_sha256.clone(), input.token_count))
            .collect();
        assert_eq!(inputs.len(), unique.len(), "duplicate inference");
        unique
    };
    let first = publish();
    assert!(!first.is_empty());
    let read_values = |path: &std::path::Path| -> BTreeMap<String, (usize, String)> {
        atlas_index::validate_artifact(path).unwrap();
        Connection::open(path)
            .unwrap()
            .prepare(
                "SELECT lower(hex(input_hash)), token_count, hex(published_hash)
                      FROM embedding_inputs WHERE published_hash IS NOT NULL",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let original = read_values(&options.output_path);
    fixture.document(
        "b",
        "bbbbbbbbbbbbbbbb",
        "Target",
        "<p>Replacement prose about a blue lantern.</p>",
    );
    let inferred = publish();
    let edited = read_values(&options.output_path);
    assert!(!inferred.is_empty());
    assert_eq!(
        inferred,
        edited
            .iter()
            .filter(|(hash, _)| !original.contains_key(*hash))
            .map(|(hash, (tokens, _))| (hash.clone(), *tokens))
            .collect()
    );
    let retained: Vec<_> = edited
        .iter()
        .filter(|(hash, _)| original.contains_key(*hash))
        .collect();
    assert!(!retained.is_empty());
    for (hash, value) in retained {
        assert_eq!(&original[hash], value, "{hash}");
    }

    let fresh = fixture.options("native-fresh");
    let fresh = BuildArtifactOptions {
        output_path: fresh.output_path,
        ..options.clone()
    };
    crate::build::publish_fixture_without_inference(&fresh).unwrap();
    assert_eq!(edited, read_values(&fresh.output_path));
    assert!(publish().is_empty());
    assert_eq!(edited, read_values(&options.output_path));
}

fn prepared_frames(prepared: &PreparedSourceBuild) -> Vec<String> {
    let mut output = Vec::new();
    prepared
        .spool
        .records(&mut |frame| {
            output.push(serde_json::to_string(&(
                frame.snapshot,
                &frame.source.source_path,
                &frame.source.content_hash,
                &frame.source.preparation_context_hash,
                &frame.source.content,
                &frame.source.relationships,
                &frame.source.diagnostics,
                frame.selection,
                frame.lexical,
            ))?);
            Ok(())
        })
        .unwrap();
    output
}

#[test]
#[ignore = "requires pinned BGE tokenizer only; private structural publication, no weights/inference"]
fn production_layout_batches_preserve_preparation_and_bound_sessions() {
    for count in [1usize, 32, 129] {
        let fixture = uniform_source(count);
        let mut options = tokenizer_only_options(&fixture);
        crate::build::publish_fixture_without_inference(&options).unwrap();
        let workspace = atlas_storage::Workspace::at(&options.output_path).unwrap();
        let reuse = ReferenceReuseReader::new(
            &workspace,
            atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION,
        )
        .unwrap();
        let owner = workspace.update_owner().unwrap();
        let scratch = atlas_index::BuildScratch::new(&owner).unwrap();
        let mut expected = None;
        let mut expected_native = None;
        for layouts in [true, false] {
            options.reuse_passage_layouts = layouts;
            let (prepared, connections) =
                atlas_storage::diagnostics::count_workspace_connections(|| {
                    prepare(
                        &CapturedBuildInputs::capture(options.clone())?,
                        &reuse,
                        scratch.path(),
                    )
                })
                .unwrap();
            let prepared = prepared.unwrap();
            let batches = count.div_ceil(PREPARATION_REUSE_BATCH);
            assert_eq!(prepared.work.admitted_record_reads, count);
            assert_eq!(prepared.work.largest_admitted_batch, count.min(32));
            assert!(prepared.work.largest_content_overlap.total() <= 32);
            assert_eq!(prepared.work.alias_journal_reads, 0);
            assert_eq!(prepared.work.reusable_record_read_calls, count);
            assert_eq!(prepared.work.reusable_record_read_batches, batches);
            assert_eq!(
                prepared.work.reusable_layout_read_calls,
                if layouts { count } else { 0 }
            );
            assert_eq!(
                prepared.work.reusable_layout_read_batches,
                if layouts { batches } else { 0 }
            );
            assert_eq!(
                connections as usize,
                1 + batches + if layouts { batches } else { 0 }
            );
            assert_eq!(prepared.source_report.reused_admissions, count);
            assert_eq!(prepared.spool.record_count(), count);
            assert_eq!(prepared.reused_sections > 0, layouts);
            assert!(prepared.work.largest_semantic_overlap.raw_sources <= 32);
            assert!(prepared.work.largest_semantic_overlap.retained_records <= 32);
            assert_eq!(
                prepared.work.largest_semantic_overlap.prepared_records,
                count.min(32)
            );
            assert_eq!(
                prepared.work.largest_semantic_overlap.layout_roots,
                if layouts { count.min(32) } else { 0 }
            );
            assert!(prepared.work.largest_semantic_overlap.total() <= 64);
            let frames = prepared_frames(&prepared);
            if let Some(expected) = &expected {
                assert_eq!(&frames, expected);
            } else {
                expected = Some(frames);
            }
            let mut actual_native = Vec::new();
            prepared
                .native_inputs
                .visit(&mut |input| {
                    actual_native.push(serde_json::to_string(&input)?);
                    Ok(())
                })
                .unwrap();
            if let Some(expected) = &expected_native {
                assert_eq!(&actual_native, expected);
            } else {
                expected_native = Some(actual_native);
            }
            eprintln!(
                "layout_batches records={count} layouts={layouts} batches={batches} workspace_connections={} overlap={:?}",
                connections, prepared.work.largest_semantic_overlap
            );
        }
    }
}

#[test]
#[ignore = "requires pinned BGE tokenizer only; private structural publication, no weights/inference"]
fn excluded_changed_renamed_duplicates_do_not_read_corrupt_layouts_but_active_roots_do() {
    let fixture = uniform_source(3);
    let mut options = tokenizer_only_options(&fixture);
    crate::build::publish_fixture_without_inference(&options).unwrap();
    let c = Connection::open(&options.output_path).unwrap();
    assert_eq!(c.execute("UPDATE semantic_locations SET section_id=NULL,chunk_ordinal=NULL,chunk_start=NULL,chunk_end=NULL WHERE location_id=(SELECT min(su.location_id) FROM semantic_units su JOIN records r USING(record_id) WHERE r.key='items:0000000000000001' AND su.unit_kind='passage')", []).unwrap(),1);
    fixture.document(
        "root001",
        "0000000000000001",
        "Changed",
        "<p>Changed description.</p>",
    );
    fs::rename(
        fixture.0.path().join("packs/items/root001.json"),
        fixture.0.path().join("packs/items/renamed.json"),
    )
    .unwrap();
    fixture.document(
        "duplicate",
        "0000000000000001",
        "Duplicate",
        "<p>Collision evidence.</p>",
    );
    let prepared = prepare_fixture(&options).unwrap();
    assert_eq!(
        prepared
            .source_report
            .identity_unavailable
            .get("DuplicateId"),
        Some(&2)
    );
    assert_eq!(prepared.spool.record_count(), 2);
    assert_eq!(prepared.work.reusable_layout_read_calls, 2);
    assert!(prepared.reused_sections > 0);
    assert!(
        prepared_frames(&prepared)
            .iter()
            .all(|frame| !frame.contains("items:0000000000000001"))
    );
    fs::remove_file(fixture.0.path().join("packs/items/duplicate.json")).unwrap();
    let error = prepare_fixture(&options)
        .err()
        .expect("active corrupt layout must fail");
    assert!(
        error.to_string().contains("canonical section ownership"),
        "{error}"
    );
    options.reuse_passage_layouts = false;
    assert_eq!(prepare_fixture(&options).unwrap().spool.record_count(), 3);
    options.reuse_passage_layouts = true;
    options.search_profiles.clear();
    let no_profiles = prepare_fixture(&options).unwrap();
    assert_eq!(no_profiles.work.reusable_layout_read_calls, 0);
    assert_eq!(no_profiles.spool.record_count(), 3);
}

#[test]
fn admitted_and_prepared_streams_preserve_exact_utf8_snapshot_bytes_near_source_depth_limit() {
    let fixture = SourceFixture::new();
    let text = "Unicode 🐉 café, quotes \" and slash \\, newline\n\r\t; controls:\u{0000}\u{001f}";
    let leaf = serde_json::to_string(&text.repeat(128)).unwrap();
    let mut expected = BTreeMap::new();
    for (path, id, open, close) in [
        ("a", "aaaaaaaaaaaaaaaa", "[", "]"),
        ("b", "bbbbbbbbbbbbbbbb", "{\"x\":", "}"),
    ] {
        let base = serde_json::json!({"_id":id,"name":text,"type":"effect","system":{"description":{"value":text}}}).to_string();
        let future = format!("{}{leaf}{}", open.repeat(125), close.repeat(125));
        let bytes = format!("{},\"future\":{future}}}", &base[..base.len() - 1]);
        fs::write(
            fixture.0.path().join(format!("packs/items/{path}.json")),
            &bytes,
        )
        .unwrap();
        let admission = atlas_foundry_model::admit_document_source(
            "Item",
            atlas_foundry_model::SourceContext::new(
                "items",
                format!("packs/items/{path}.json"),
                "$",
            ),
            bytes.as_bytes(),
        )
        .unwrap();
        assert!(
            admission.diagnostics.is_empty(),
            "{:?}",
            admission.diagnostics
        );
        expected.insert(
            format!("items:{id}"),
            atlas_foundry_model::encode_snapshot(&admission.model.unwrap()).unwrap(),
        );
    }
    let prepared = prepare_fixture(&fixture.options("utf8-frames")).unwrap();
    // Large opaque snapshots should not expand into per-byte numeric JSON arrays.
    assert!(
        prepared.work.largest_prepared_frame_bytes
            < (expected.values().map(Vec::len).max().unwrap() * 2) as u64
    );
    let mut actual = BTreeMap::new();
    prepared
        .spool
        .records(&mut |frame| {
            let source = frame.source;
            let bytes = frame.snapshot.to_owned();
            assert_eq!(
                atlas_foundry_model::encode_snapshot(source.record.source())?,
                bytes
            );
            actual.insert(source.record.key().to_string(), bytes);
            Ok(())
        })
        .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn indexed_admission_preserves_many_interleaved_pack_bindings_with_bounded_handles() {
    #[cfg(unix)]
    const CHILD: &str = "ATLAS_TEST_INDEXED_ADMISSION_FD_CHILD";
    const COMPLETE: &str = "indexed admission: 257 declarations preserved under bounded handles";
    #[cfg(unix)]
    if std::env::var_os(CHILD).is_none() {
        // Constrain only this child, not the concurrent Rust test process. The
        // previous eager per-pack streams exceed this budget before preparation.
        let output = std::process::Command::new("sh")
            .args(["-c", "ulimit -n 64 && exec \"$1\" --exact product_preparation::tests::indexed_admission_preserves_many_interleaved_pack_bindings_with_bounded_handles --nocapture", "atlas-indexed-admission"])
            .arg(std::env::current_exe().unwrap()).env(CHILD, "1").output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{}\n{}\n{stderr}",
            output.status,
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(stderr.lines().any(|line| line == COMPLETE), "{stderr}");
        return;
    }
    let fixture = SourceFixture::new();
    let mut paths = BTreeMap::new();
    paths.insert(
        "packs/items",
        vec![
            ("a.json", "aaaaaaaaaaaaaaaa"),
            ("b.json", "bbbbbbbbbbbbbbbb"),
        ],
    );
    for (directory, file, id) in [
        ("packs/alpha", "c.json", "cccccccccccccccc"),
        ("packs/zeta", "d.json", "dddddddddddddddd"),
    ] {
        fs::create_dir_all(fixture.0.path().join(directory)).unwrap();
        fs::write(fixture.0.path().join(directory).join(file), serde_json::json!({"_id":id,"name":"Independent","type":"effect","system":{"description":{"value":"<p>Bounded source.</p>"}}}).to_string()).unwrap();
        paths.insert(directory, vec![(file, id)]);
    }
    let mut packs = Vec::new();
    let mut expected = Vec::new();
    for ordinal in (0..257).rev() {
        let path = ["packs/zeta", "packs/items", "packs/alpha"][ordinal % 3];
        let name = format!("binding{ordinal:03}");
        let label = format!("Declared label {ordinal}");
        packs.push(serde_json::json!({"name":name,"label":label,"type":"Item","path":path}));
        for (file, id) in &paths[path] {
            expected.push((
                name.clone(),
                format!("{path}/{file}"),
                format!("{name}:{id}"),
                label.clone(),
            ));
        }
    }
    fs::write(
        fixture.0.path().join("module.json"),
        serde_json::json!({"packs":packs}).to_string(),
    )
    .unwrap();
    let prepared = prepare_fixture(&fixture.options("many-packs")).unwrap();
    let mut actual = Vec::new();
    prepared
        .spool
        .records(&mut |frame| {
            actual.push((
                frame.source.record.key().pack().as_str().to_owned(),
                frame.source.source_path.clone(),
                frame.selection.root.to_string(),
                frame.selection.pack_label.clone(),
            ));
            Ok(())
        })
        .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(prepared.spool.pack_count(), 257);
    assert_eq!(prepared.work.captured_document_reads, 4);
    assert!(actual.len() > prepared.fingerprint.file_count);
    assert_eq!(prepared.work.admitted_record_reads, actual.len());
    assert_eq!(prepared.work.selection_calls, actual.len());
    assert_eq!(prepared.work.main_fresh_preparations, actual.len());
    assert_eq!(prepared.work.alias_journal_reads, 0);
    assert_eq!(prepared.work.largest_admitted_batch, 32);
    assert!(prepared.work.largest_content_overlap.total() <= 32);
    assert!(prepared.work.largest_semantic_overlap.total() <= 32);
    assert_eq!(prepared.work.reusable_layout_read_calls, 0);
    assert_eq!(prepared.work.largest_admission_overlap.raw_sources, 4);
    drop(prepared);
    fixture.build("many-packs");
    let published = Connection::open(fixture.options("many-packs").output_path)
        .unwrap()
        .prepare("SELECT key FROM records ORDER BY record_id")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        published,
        expected
            .iter()
            .map(|(_, _, key, _)| key.clone())
            .collect::<Vec<_>>()
    );
    eprintln!("{COMPLETE}");
}

#[test]
fn alias_journal_barrier_filters_duplicates_and_keeps_final_preparation_counts_and_dependencies() {
    let fixture = SourceFixture::new();
    fs::create_dir_all(fixture.0.path().join("packs/journals")).unwrap();
    fs::write(fixture.0.path().join("module.json"),serde_json::json!({"packs":[
        {"name":"journals","label":"Journals first","type":"JournalEntry","path":"packs/journals"},
        {"name":"items","label":"Items","type":"Item","path":"packs/items"}
    ]}).to_string()).unwrap();
    let journal = |file: &str, id: &str, alias: &str| {
        let body = format!(
            "<table><tr><th>Old</th><th>New</th></tr><tr><td>{alias}</td><td>@UUID[Compendium.pf2e.items.Item.bbbbbbbbbbbbbbbb]</td></tr></table>"
        );
        fs::write(fixture.0.path().join("packs/journals").join(file),serde_json::json!({
            "_id":id,"name":"Remaster Changes","pages":[{"_id":"ffffffffffffffff","name":"Changes","type":"text","text":{"format":1,"content":body}}]
        }).to_string()).unwrap();
    };
    journal("one.json", "cccccccccccccccc", "First old name");
    journal("two.json", "dddddddddddddddd", "Second old name");
    journal("duplicate-a.json", "eeeeeeeeeeeeeeee", "Excluded old name");
    journal("duplicate-b.json", "eeeeeeeeeeeeeeee", "Excluded old name");
    let options = fixture.options("journal-barrier");
    let fresh = prepare_fixture(&options).unwrap();
    assert_eq!(fresh.work.admitted_record_reads, 6);
    assert_eq!(fresh.work.alias_journal_reads, 2);
    assert_eq!(fresh.work.alias_journal_fresh_preparations, 2);
    assert_eq!(fresh.work.alias_journal_reused_preparations, 0);
    assert_eq!(fresh.work.main_fresh_preparations, 4);
    assert_eq!(fresh.work.selection_calls, 4);
    assert_eq!(
        fresh.source_report.identity_unavailable.get("DuplicateId"),
        Some(&2)
    );
    let mut aliases = Vec::new();
    fresh
        .spool
        .aliases
        .visit(&mut |alias| {
            aliases.push((alias.record.to_string(), alias.alias));
            Ok(())
        })
        .unwrap();
    assert_eq!(
        aliases,
        [
            (
                "items:bbbbbbbbbbbbbbbb".to_owned(),
                "First old name".to_owned()
            ),
            (
                "items:bbbbbbbbbbbbbbbb".to_owned(),
                "Second old name".to_owned()
            )
        ]
    );
    let expected = prepared_frames(&fresh);
    fixture.build("journal-barrier");
    let cached = prepare_fixture(&options).unwrap();
    assert_eq!(prepared_frames(&cached), expected);
    assert_eq!(cached.source_report.reused_preparations, 4);
    assert_eq!(cached.work.main_fresh_preparations, 0);
    assert_eq!(cached.work.alias_journal_fresh_preparations, 0);
    assert_eq!(cached.work.alias_journal_reused_preparations, 2);
    assert_eq!(
        cached.work.selection_calls, 4,
        "journal prepass does not repeat selection"
    );
    // The UUID remains valid, but its rendered target name changes. Both the
    // prepass and final slice must reject stale retained journal content.
    fixture.document(
        "b",
        "bbbbbbbbbbbbbbbb",
        "Renamed target",
        "<p>Changed target.</p>",
    );
    let changed = prepare_fixture(&options).unwrap();
    let independently_fresh = prepare_fixture(&fixture.options("journal-fresh")).unwrap();
    assert_eq!(
        prepared_frames(&changed),
        prepared_frames(&independently_fresh)
    );
    assert_eq!(changed.work.alias_journal_fresh_preparations, 2);
    assert_eq!(changed.work.alias_journal_reused_preparations, 0);
    assert_eq!(changed.work.selection_calls, 4);
    assert!(changed.work.largest_content_overlap.total() <= 32);
    assert!(changed.work.largest_semantic_overlap.total() <= 32);
}

#[test]
fn progression_reserves_an_excluded_namesake_before_resolving_plain_text() {
    let fixture = SourceFixture::new();
    fs::write(
        fixture.0.path().join("module.json"),
        serde_json::json!({
            "id": "pf2e",
            "version": atlas_foundry_model::generated::REFERENCE_SOURCE_VERSION,
            "packs": [{"name":"items","label":"Items","type":"Item","path":"packs/items"}],
        })
        .to_string(),
    )
    .unwrap();
    let write_feat = |name: &str, id: &str, title: &str, prerequisites: Vec<&str>| {
        fs::write(
            fixture.0.path().join(format!("packs/items/{name}.json")),
            serde_json::json!({
                "_id": id, "name": title, "type": "feat",
                "system": {
                    "category": "general",
                    "prerequisites": {"value": prerequisites.into_iter().map(|text| serde_json::json!({"value": text})).collect::<Vec<_>>()}
                }
            })
            .to_string(),
        )
        .unwrap();
    };
    write_feat("medicine", "cccccccccccccccc", "Battle Medicine", vec![]);
    write_feat(
        "dedication",
        "dddddddddddddddd",
        "Medic Dedication",
        vec!["Battle Medicine"],
    );
    let read_edges = || {
        let prepared = prepare_fixture(&fixture.options("progression")).unwrap();
        let mut output = None;
        prepared
            .spool
            .records(&mut |prepared| {
                if prepared.source.record.key().to_string() == "items:dddddddddddddddd" {
                    output = Some(
                        prepared
                            .source
                            .progression
                            .as_ref()
                            .unwrap()
                            .record_targets()
                            .iter()
                            .map(|link| link.target_key.to_string())
                            .collect::<Vec<_>>(),
                    );
                }
                Ok(())
            })
            .unwrap();
        output.unwrap()
    };
    assert_eq!(read_edges(), ["items:cccccccccccccccc"]);
    write_feat("excluded", "invalid", "Battle Medicine", vec![]);
    assert!(read_edges().is_empty());
}
