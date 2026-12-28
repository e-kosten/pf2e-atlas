use super::*;
use atlas_domain::{OwnedContentIdentity, OwnedContentLocator};
use atlas_domain::{
    SourcePassageAddress,
    query::{QueryFieldState, QueryPredicate},
};
use atlas_foundry_model::{
    SNAPSHOT_VERSION, SOURCE_CONTRACT_ID, SourceContext, admit_document_source,
};
use atlas_record::{
    source_content::{CONTENT_INTERPRETATION_VERSION, ContentAudience, ContentVisibilityRule},
    source_record::{SOURCE_CONTENT_SELECTION_VERSION, SourceBackedRecord, prepare_record_content},
};
use rusqlite::Connection;
use serde_json::{Value, json};

#[test]
#[ignore = "requires the completed corpus artifact under ancestor scratch/ingest-validation"]
fn corpus_projection_and_selected_read_plans() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|p| {
            p.join("scratch/ingest-validation/full-lexical.sqlite")
                .is_file()
        })
        .ok_or("corpus artifact unavailable")?;
    let db = Connection::open_with_flags(
        root.join("scratch/ingest-validation/full-lexical.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let mut evidence = vec![];
    for (name, expression) in [
        (
            "actor-saves-iwr",
            "defenses.saves.reflex>=15 && defenses.resistances.exists(x,x.type=='fire')",
        ),
        (
            "same-child-spell",
            "embedded.spells.exists(i,i.spell.rank>=3 && 'fire' in i.traits)",
        ),
    ] {
        let query = parse_where(expression)?;
        let (sql, parameters) = crate::read_units::eligible_sql(&query, None, None)?;
        let rows = db
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?
            .query_map(rusqlite::params_from_iter(parameters), |r| {
                r.get::<_, String>(3)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        evidence.push(serde_json::json!({"name":name,"expression":expression,"plan":rows}));
    }
    for (name, sql, parameter) in [
        (
            "lexical-definition",
            "SELECT lu.unit_id FROM lexical_fts JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid JOIN records r ON r.record_id=lu.record_id WHERE lexical_fts MATCH ?1 AND r.document_kind<>'Macro' ORDER BY bm25(lexical_fts,10.0,8.0,1.0,6.0),lu.unit_id",
            "\"Ghoul Fever\"",
        ),
        ("exact-name", crate::read_units::NAME_LOOKUP_SQL, "ghoul"),
        (
            "selected-content",
            "SELECT c.html_gzip,c.interactions_json FROM prepared_content c JOIN records r USING(record_id) WHERE r.key=?1 AND c.owners_json='[]' AND c.field_path='/system/details/publicNotes' AND r.document_kind<>'Macro'",
            "bestiary-effects:1234567890123456",
        ),
    ] {
        let rows = db
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?
            .query_map([parameter], |r| r.get::<_, String>(3))?
            .collect::<Result<Vec<_>, _>>()?;
        evidence.push(serde_json::json!({"name":name,"plan":rows}));
    }
    std::fs::write(
        root.join("scratch/ingest-validation/query-plans.json"),
        serde_json::to_vec_pretty(&evidence)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&evidence)?);
    Ok(())
}
fn audience() -> ContentAudience {
    ContentAudience {
        include_gm: true,
        include_owner: true,
        implicit_check_dc: ContentVisibilityRule::All,
    }
}
fn context(n: usize, semantic: bool) -> SourceArtifactBuildContext {
    SourceArtifactBuildContext {
        reference_preparation: None,
        selected_sections_recipe: crate::SELECTED_SECTIONS_RECIPE.into(),

        admission: None,
        core_sections_recipe: atlas_domain::CORE_SECTIONS_RECIPE.into(),
        trait_policy: "trait-definition-centroid/v1".into(),
        format_version: ARTIFACT_FORMAT_VERSION,
        snapshot_version: SNAPSHOT_VERSION,
        source_contract: SOURCE_CONTRACT_ID.into(),
        source_revision: None,
        source_fingerprint: "a".repeat(64),
        source_file_count: n,
        indexing_locale: "en".into(),
        locale_catalog_sha256: "b".repeat(64),
        english_catalog_sha256: "b".repeat(64),
        used_trait_labels: std::collections::BTreeMap::new(),
        localization_policy: LOCALIZATION_POLICY_VERSION.into(),
        audience: audience(),
        content_interpretation_version: CONTENT_INTERPRETATION_VERSION.into(),
        content_selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
        asset_policy: ASSET_POLICY_VERSION.into(),
        relationship_policy: RELATIONSHIP_POLICY_VERSION.into(),
        remaster_inputs_identity: atlas_record::remaster::remaster_inputs_identity(),
        progression_recipe: crate::PROGRESSION_RECIPE.into(),
        query_projection_version: SOURCE_PROJECTION_VERSION.into(),
        query_catalog_version: query_capabilities().unwrap().version,
        lookup_version: SOURCE_LOOKUP_VERSION.into(),
        lexical_selection_version: LEXICAL_SELECTION_VERSION.into(),
        fts_tokenizer: "unicode61 remove_diacritics 2".into(),
        search_profiles: if semantic {
            vec![SourceSearchProfileIdentity::from_spec(
                atlas_embedding_contract::SEARCH_PROFILES[0],
            )]
        } else {
            vec![]
        },
    }
}
pub(super) fn record(pack: &str, kind: &str, v: Value) -> SourceArtifactRecordInput {
    let source = admit_document_source(
        kind,
        SourceContext::new(pack, "fixture", "$"),
        &serde_json::to_vec(&v).unwrap(),
    )
    .unwrap()
    .model
    .unwrap();
    let record = SourceBackedRecord::new(pack, source).unwrap();
    let content = prepare_record_content(&record, audience(), None, None);
    let relationships = atlas_record::source_record::resolve_source_relationships(&record, None);
    SourceArtifactRecordInput {
        record,
        source_path: format!("packs/{pack}/{}.json", v["_id"].as_str().unwrap()),
        content_hash: crate::codec::sha256(&serde_json::to_vec(&v).unwrap()),
        preparation_context_hash: String::new(),
        content,
        relationships,
        progression: None,
        diagnostics: vec![],
    }
}
pub(super) fn fixture(semantic: bool) -> IndexBuildInput {
    fixture_with_description(
        semantic,
        "<h2>Flame</h2><p>@Check[reflex|dc:20] Dragon breath.</p>",
    )
}
pub(super) fn fixture_with_description(semantic: bool, description: &str) -> IndexBuildInput {
    let records = vec![
        record(
            "actors",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"Dragon Guard","type":"npc","system":{"details":{"level":{"value":9}},"attributes":{"hp":{"max":80},"ac":{"value":24}},"traits":{"value":["dragon"],"rarity":"rare","size":{"value":"lg"}}}}),
        ),
        record(
            "items",
            "Item",
            json!({"_id":"bbbbbbbbbbbbbbbb","name":"Dragon Staff","type":"weapon","system":{"level":{"value":0},"traits":{"value":[],"rarity":"common"},"price":{"value":{"gp":2},"per":1},"bulk":{"value":1},"description":{"value":description}}}),
        ),
        record(
            "items",
            "Item",
            json!({"_id":"cccccccccccccccc","name":"Dragon Spell","type":"spell","system":{"level":{"value":3},"traits":{"value":["fire"],"rarity":"common","traditions":["arcane"]},"duration":{"sustained":false,"value":"1 minute"},"area":{"value":30,"type":"burst"}}}),
        ),
        record(
            "macros",
            "Macro",
            json!({"_id":"dddddddddddddddd","name":"Hidden Dragon","type":"script","command":"throw new Error()"}),
        ),
    ];
    let mut input = IndexBuildInput {
        inventory: crate::CompleteSourceInventory::checked(
            &"a".repeat(64),
            ["actors", "items", "macros"].map(str::to_owned),
            ["actors", "items", "macros"].map(str::to_owned),
        )
        .unwrap(),
        traits: vec![],
        context: context(records.len(), semantic),
        records,
        packs: vec![
            IndexBuildPack {
                pack_id: "actors".into(),
                label: "Actors".into(),
                document_kind: "Actor".into(),
                declared_path: "packs/actors".into(),
            },
            IndexBuildPack {
                pack_id: "items".into(),
                label: "Items".into(),
                document_kind: "Item".into(),
                declared_path: "packs/items".into(),
            },
            IndexBuildPack {
                pack_id: "macros".into(),
                label: "Macros".into(),
                document_kind: "Macro".into(),
                declared_path: "packs/macros".into(),
            },
        ],
        aliases: vec![],
        remaster_context: vec![],
        remaster_pairs: vec![],
        lexical_units: vec![],
        semantic_units: vec![],
    };
    let hash = input.context.preparation_sha256().unwrap();
    for (i, r) in input.records.iter_mut().enumerate() {
        r.preparation_context_hash = hash.clone();
        if i == 3 {
            continue;
        }
        let name = ["Dragon Guard", "Dragon Staff", "Dragon Spell"][i];
        input.lexical_units.push(SourceLexicalUnitInput {
            record: r.record.key().clone(),
            owners: vec![],
            field: None,
            address: None,
            kind: SourceLexicalUnitKind::RootName,
            identity_terms: name.into(),
            alias_terms: String::new(),
            structured_terms: String::new(),
            definition_terms: String::new(),
        });
        if semantic {
            let mut vector = vec![0.0; 768];
            vector[i] = 1.0;
            input.semantic_units.push(SourceSemanticUnitInput {
                profile_id: atlas_domain::SearchProfileId::new("bge-base"),
                record: r.record.key().clone(),
                owners: vec![],
                field: None,
                address: SourcePassageAddress::Identity {},
                chunk_ordinal: 0,
                input_token_count: 8,
                input_hash: crate::codec::sha256(name.as_bytes()),
                vector,
            });
        }
    }
    for r in &input.records {
        let selection = atlas_record::source_record::select_record_search(
            &r.record,
            &r.content,
            audience(),
            "Fixture",
            &std::collections::BTreeMap::new(),
        )
        .unwrap();
        for field in &selection.fields {
            for section in &field.sections {
                let range = atlas_domain::SourceByteRange {
                    start: 0,
                    end: section.text.len(),
                };
                let address = if let Some(hash) = &field.prepared_html_sha256 {
                    SourcePassageAddress::HtmlSection {
                        prepared_html_sha256: hash.clone(),
                        canonical_text_sha256: crate::codec::sha256(section.text.as_bytes()),
                        selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
                        section_ordinal: section.section_ordinal,
                        label: section.label.clone(),
                        chunk_bytes: range,
                    }
                } else {
                    SourcePassageAddress::PlainSection {
                        source_text_sha256: crate::codec::sha256(section.text.as_bytes()),
                        selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
                        section_ordinal: section.section_ordinal,
                        label: section.label.clone(),
                        chunk_bytes: range,
                    }
                };
                if section.is_lexical_definition() {
                    input.lexical_units.push(SourceLexicalUnitInput{record:r.record.key().clone(),owners:field.locator.owners.clone(),field:Some(field.locator.field.clone()),address:Some(address.clone()),kind:match section.kind{atlas_record::source_record::SourceSelectedSectionKind::Heading=>SourceLexicalUnitKind::Heading,atlas_record::source_record::SourceSelectedSectionKind::DefinitionLabel=>SourceLexicalUnitKind::DefinitionLabel,_=>unreachable!()},identity_terms:selection.identity_required.clone(),alias_terms:String::new(),structured_terms:String::new(),definition_terms:section.label.clone().unwrap()});
                }
                if semantic {
                    input.semantic_units.push(SourceSemanticUnitInput {
                        profile_id: atlas_domain::SearchProfileId::new("bge-base"),
                        record: r.record.key().clone(),
                        owners: field.locator.owners.clone(),
                        field: Some(field.locator.field.clone()),
                        address,
                        chunk_ordinal: 0,
                        input_token_count: 8,
                        input_hash: crate::codec::sha256(section.text.as_bytes()),
                        vector: input
                            .semantic_units
                            .iter()
                            .find(|u| u.record == *r.record.key())
                            .unwrap()
                            .vector
                            .clone(),
                    });
                }
            }
        }
    }
    synchronize_fixture_terms(&mut input);
    input
}
pub(super) fn synchronize_fixture_terms(input: &mut IndexBuildInput) {
    for r in &input.records {
        let selection = atlas_record::source_record::select_record_search(
            &r.record,
            &r.content,
            audience(),
            &input
                .packs
                .iter()
                .find(|p| p.pack_id == r.record.key().pack().as_str())
                .unwrap()
                .label,
            &input.context.used_trait_labels,
        )
        .unwrap();
        let aliases = input
            .aliases
            .iter()
            .filter(|alias| alias.record == *r.record.key())
            .map(|alias| alias.alias.clone())
            .collect::<Vec<_>>();
        input
            .lexical_units
            .retain(|unit| unit.record != *r.record.key());
        input
            .lexical_units
            .extend(crate::project_lexical_units(&selection, &aliases));
    }
}
pub(super) fn build(input: &IndexBuildInput) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("artifact.sqlite");
    crate::test_support::publish_input(&path, input).unwrap();
    (directory, path)
}

#[test]
fn disable_skill_projection_validates_and_replaces_prepared_outcomes() {
    use atlas_record::source_record::{SourceContentRole, SourceContentStatus};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.sqlite");
    let mut input = fixture(false);
    for (markup, preparation_failed, state, skills) in [
        (
            "<p>@Check[arcana|dc:20]</p>",
            false,
            "value",
            vec!["arcana"],
        ),
        (
            "<span data-visibility='none'>@Check[religion|dc:21]</span>",
            false,
            "value",
            vec![],
        ),
        (
            "<p>@Check[thievery|dc:22]</p>",
            false,
            "value",
            vec!["thievery"],
        ),
        ("<p>@Check[thievery|dc:22]</p>", true, "invalid", vec![]),
    ] {
        let mut hazard = record(
            "actors",
            "Actor",
            json!({
                "_id":"aaaaaaaaaaaaaaaa","name":"Ward","type":"hazard",
                "system":{"details":{"disable":markup}}
            }),
        );
        if preparation_failed {
            let disable = hazard
                .content
                .iter_mut()
                .find(|field| field.role == SourceContentRole::Disable)
                .unwrap();
            disable.status = SourceContentStatus::PreparationFailed {
                locator: disable.locator().clone(),
                message: "Fixture source could not be prepared".into(),
            };
        }
        hazard.preparation_context_hash = input.context.preparation_sha256().unwrap();
        input.records[0] = hazard;
        synchronize_fixture_terms(&mut input);
        crate::test_support::publish_input(&path, &input).unwrap();
        crate::validate_artifact(&path).unwrap();
        let workspace = atlas_storage::Workspace::at(&path).unwrap();
        let read = workspace
            .read(crate::test_support::TEST_WORKSPACE_SCHEMA_VERSION)
            .unwrap();
        let connection = read.connection();
        let actual: String = connection.query_row(
            "SELECT disable_skills_state FROM actor_projection JOIN records USING(record_id) WHERE name='Ward'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(actual, state);
        let actual = connection
            .prepare("SELECT value FROM hazard_disable_skills ORDER BY value")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(actual, skills);
    }
}

#[test]
fn publication_validation_observes_uncommitted_projection_and_fts_changes() {
    for (sql, expected_error) in [
        (
            "UPDATE records SET name='incorrect projection' WHERE record_id=1",
            "typed source projection mismatch",
        ),
        (
            "INSERT INTO lexical_fts(lexical_fts,rowid,identity_terms,alias_terms,structured_terms,definition_terms) SELECT 'delete',unit_id,identity_terms,alias_terms,structured_terms,definition_terms FROM lexical_units WHERE unit_id=1",
            "FTS postings",
        ),
    ] {
        let (_directory, path) = build(&fixture(false));
        let mut connection = Connection::open(&path).unwrap();
        let transaction = connection.transaction().unwrap();
        transaction.execute(sql, []).unwrap();
        let error = validate_reference(&transaction).unwrap_err();
        assert!(
            matches!(&error, IndexError::Invalid(message) if message.starts_with(expected_error)),
            "{error}",
        );
        assert!(!transaction.is_autocommit());
        transaction.rollback().unwrap();
        validate_reference(&connection).unwrap();
    }
}
#[test]
fn ritual_summary_preserves_indexed_identity_without_decoding_bodies() {
    for (ritual, state, value) in [
        (
            Some(json!({"primary":{"check":"Religion (expert)"}})),
            QueryFieldState::Value,
            Some(true),
        ),
        (Some(json!(null)), QueryFieldState::Value, Some(false)),
        (Some(json!(42)), QueryFieldState::Invalid, None),
        (None, QueryFieldState::Missing, None),
    ] {
        let mut input = fixture(false);
        let mut source = json!({"_id":"cccccccccccccccc","name":"Ritual","type":"spell","system":{"level":{"value":5}}});
        if let Some(ritual) = ritual {
            source["system"]["ritual"] = ritual;
        }
        let mut replacement = record("items", "Item", source);
        replacement.preparation_context_hash = input.records[2].preparation_context_hash.clone();
        input.records[2] = replacement;
        synchronize_fixture_terms(&mut input);
        let (_directory, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        let summary = reader
            .read_summary(input.records[2].record.key())
            .unwrap()
            .unwrap();
        assert_eq!(
            (summary.spell_ritual.state, summary.spell_ritual.value),
            (state, value)
        );
        assert_eq!(
            summary.record_kind.as_value(),
            Some(&atlas_domain::RecordKind::Spell)
        );
        let actor = reader
            .read_summary(input.records[0].record.key())
            .unwrap()
            .unwrap();
        assert_eq!(actor.spell_ritual.state, QueryFieldState::NotApplicable);
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }
}

#[test]
fn roundtrip_summary_content_and_macro_scope() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(&path).unwrap();
    for r in &input.records {
        let decoded = reader
            .read_source_record_for_inspection(r.record.key())
            .unwrap()
            .unwrap();
        assert_eq!(
            atlas_foundry_model::encode_snapshot(decoded.source()).unwrap(),
            atlas_foundry_model::encode_snapshot(r.record.source()).unwrap()
        );
    }
    let actor = reader
        .read_summary(input.records[0].record.key())
        .unwrap()
        .unwrap();
    assert_eq!(actor.level.as_value().unwrap().as_i64(), Some(9));
    assert_eq!(
        actor.traits.as_value().unwrap(),
        &vec!["dragon".to_string()]
    );
    let weapon = reader
        .read_summary(input.records[1].record.key())
        .unwrap()
        .unwrap();
    assert_eq!(weapon.level.as_value().unwrap().as_i64(), Some(0));
    assert_eq!(weapon.traits.state, QueryFieldState::Value);
    assert!(weapon.traits.as_value().unwrap().is_empty());
    let spell = reader
        .read_summary(input.records[2].record.key())
        .unwrap()
        .unwrap();
    assert_eq!(
        spell.level_basis,
        Some(atlas_domain::SourceLevelBasis::SpellRank)
    );
    assert_eq!(spell.level.as_value().unwrap().as_i64(), Some(3));
    assert!(
        reader
            .read_source_record(input.records[3].record.key())
            .unwrap()
            .is_none()
    );
    assert!(
        reader
            .read_summary(input.records[3].record.key())
            .unwrap()
            .is_none()
    );
    let content = reader
        .read_content_for_record(input.records[1].record.key(), 256)
        .unwrap();
    assert!(!content.truncated);
    assert!(content.fields.iter().any(|f| {
        f.html
            .as_deref()
            .is_some_and(|h| h.contains("data-atlas-interaction"))
    }));
    let all = validate_query(&QueryPredicate::boolean(true)).unwrap();
    assert_eq!(
        reader
            .eligible_keys(
                &all,
                None,
                atlas_domain::ResultSort::attribute(
                    atlas_domain::SortField::Name,
                    atlas_domain::SortDirection::Asc
                ),
                0,
                100
            )
            .unwrap()
            .keys
            .len(),
        3
    );
    assert_eq!(
        reader
            .lexical_root_candidates(
                "dragon",
                &all,
                None,
                atlas_domain::SearchContentScope::All,
                Default::default(),
                true
            )
            .unwrap()
            .len(),
        3
    );
}
#[test]
fn filtering_happens_before_vector_top_k_and_uses_numbered_bindings() {
    let input = fixture(true);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(path).unwrap();
    let query = parse_where("kind == 'spell'").unwrap();
    let hits = reader
        .vector_candidates(crate::SourceVectorCandidateRequest {
            profile: &atlas_domain::SearchProfileId::new("bge-base"),
            vector: &input.semantic_units[0].vector,
            query: &query,
            keys: None,
            exclude: None,
            content_scope: atlas_domain::SearchContentScope::All,
            limit: 1,
        })
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].location.record, *input.records[2].record.key());
    let lexical = reader
        .lexical_candidates(
            "dragon",
            &query,
            None,
            atlas_domain::SearchContentScope::All,
            10,
        )
        .unwrap();
    assert_eq!(lexical.len(), 1);
    assert_eq!(lexical[0].location.record, *input.records[2].record.key());
    let all = validate_query(&QueryPredicate::boolean(true)).unwrap();
    let scoped = reader
        .vector_candidates(crate::SourceVectorCandidateRequest {
            profile: &atlas_domain::SearchProfileId::new("bge-base"),
            vector: &input.semantic_units[0].vector,
            query: &all,
            keys: Some(std::slice::from_ref(input.records[1].record.key())),
            exclude: None,
            content_scope: atlas_domain::SearchContentScope::All,
            limit: 1,
        })
        .unwrap();
    assert_eq!(scoped[0].location.record, *input.records[1].record.key());
    assert!(
        reader
            .vector_candidates(crate::SourceVectorCandidateRequest {
                profile: &atlas_domain::SearchProfileId::new("bge-base"),
                vector: &input.semantic_units[0].vector,
                query: &all,
                keys: None,
                exclude: None,
                content_scope: atlas_domain::SearchContentScope::All,
                limit: 4097
            })
            .is_err()
    );
    let seed = reader
        .seed_identity_vector(
            &atlas_domain::SearchProfileId::new("bge-base"),
            &input.semantic_units[0].record,
        )
        .unwrap()
        .unwrap();
    assert_eq!(seed.vector, input.semantic_units[0].vector);
}
#[test]
fn corrupted_snapshot_does_not_force_summary_or_batched_content_decode() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(&path).unwrap();
    drop(reader);
    let c = Connection::open(&path).unwrap();
    c.execute("UPDATE record_bodies SET snapshot=x'00'", [])
        .unwrap();
    let reader = crate::test_support::open_reader(&path).unwrap();
    let batch = reader
        .read_summaries(
            &input
                .records
                .iter()
                .map(|r| r.record.key().clone())
                .collect::<Vec<_>>(),
        )
        .unwrap();
    assert_eq!(batch.records.len(), 3);
    assert_eq!(batch.missing.len(), 1);
    let fields = reader
        .read_content_for_record(input.records[1].record.key(), 256)
        .unwrap()
        .fields;
    let batch = reader
        .read_content(&fields.iter().map(|f| f.locator.clone()).collect::<Vec<_>>())
        .unwrap();
    assert_eq!(batch.fields.len(), fields.len());
    assert!(
        reader
            .read_source_record(input.records[1].record.key())
            .is_err()
    );
    assert!(validate_artifact(path).is_err());
}
#[test]
fn reference_validation_rejects_missing_reference_sidecar() {
    let mut input = fixture(false);
    let mut staff = record(
        "items",
        "Item",
        json!({"_id":"bbbbbbbbbbbbbbbb","name":"Dragon Staff","type":"weapon","system":{"level":{"value":0},"traits":{"value":[],"rarity":"common"},"description":{"value":"<p>See @UUID[Compendium.pf2e.items.Item.cccccccccccccccc]{Dragon Spell}.</p>"}}}),
    );
    staff.preparation_context_hash = input.context.preparation_sha256().unwrap();
    let key = staff.record.key().clone();
    input.records[1] = staff;
    input.lexical_units.retain(|u| u.field.is_none());
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    let db = Connection::open(&path).unwrap();
    let records = crate::collect_persisted_inputs_for_fixture(&db, &input.context).unwrap();
    assert!(records.iter().any(|r| r.record.key() == &key));
    db.execute_batch("SAVEPOINT reference_metadata").unwrap();
    assert_eq!(db.execute(
        r#"UPDATE prepared_content SET metadata_json=json_set(metadata_json,'$.status',json('{"PreparationFailed":"fixture"}')) WHERE outcome='prepared' AND record_id=(SELECT record_id FROM records WHERE key=?)"#,
        [key.to_string()],
    ).unwrap(), 1);
    assert!(crate::validate_reference(&db).is_err());
    db.execute_batch("ROLLBACK TO reference_metadata; RELEASE reference_metadata")
        .unwrap();
    let deleted = db.execute(
        "DELETE FROM relationship_occurrences WHERE origin='content' AND record_id=(SELECT record_id FROM records WHERE key=?)",
        [key.to_string()],
    ).unwrap();
    assert!(deleted > 0);
    assert!(crate::validate_artifact(&path).is_err());
}
#[test]
fn stale_contract_and_projection_corruption_require_rebuild() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    c.execute(
        "UPDATE actor_projection SET hp_maximum=81 WHERE record_id=1",
        [],
    )
    .unwrap();
    assert!(validate_artifact(&path).is_err());
    c.execute_batch("PRAGMA user_version=1").unwrap();
    assert!(matches!(
        crate::test_support::open_reader(path),
        Err(IndexError::Storage(_))
    ));
}
#[test]
fn numeric_domain_keeps_integer_precision_and_rejects_unrepresentable_unsigned() {
    use rusqlite::types::Value as Sql;
    for n in [i64::MIN, i64::MAX, 9_007_199_254_740_993i64] {
        assert_eq!(
            crate::numeric::numeric_value(&n.into()).unwrap(),
            Sql::Integer(n)
        );
    }
    for n in [i64::MAX as u64 + 1, u64::MAX] {
        assert!(crate::numeric::numeric_value(&n.into()).is_err());
    }
    assert_eq!(
        crate::numeric::numeric_value(&serde_json::Number::from_f64(0.25).unwrap()).unwrap(),
        Sql::Real(0.25)
    );
    let mut input = fixture(false);
    input.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Huge Level","type":"npc","system":{"details":{"level":{"value":9_007_199_254_740_993i64}}}}),
    );
    input.records[0].preparation_context_hash = input.context.preparation_sha256().unwrap();
    input.lexical_units[0].identity_terms = "Huge Level".into();
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    assert_eq!(
        crate::test_support::open_reader(path)
            .unwrap()
            .read_summary(input.records[0].record.key())
            .unwrap()
            .unwrap()
            .level
            .as_value()
            .unwrap()
            .as_i64(),
        Some(9_007_199_254_740_993)
    );
    for vector in [
        vec![f32::NAN; 768],
        vec![f32::INFINITY; 768],
        vec![0.0; 768],
        vec![1.0; 2],
    ] {
        assert!(crate::validation::check_vector(&vector, 768).is_err());
    }
}
#[test]
fn bounded_reader_reopens_after_maintenance_publication() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(&path).unwrap();
    let original = reader.artifact_instance().clone();
    let original_context = reader.context().clone();
    assert_eq!(
        reader
            .read_summary(input.records[0].record.key())
            .unwrap()
            .unwrap()
            .name
            .as_value()
            .unwrap(),
        "Dragon Guard"
    );
    drop(reader);
    let mut replacement = fixture(false);
    replacement.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Replacement","type":"npc"}),
    );
    replacement.records[0].preparation_context_hash =
        replacement.context.preparation_sha256().unwrap();
    replacement.lexical_units[0].identity_terms = "Replacement".into();
    synchronize_fixture_terms(&mut replacement);
    crate::test_support::publish_input(&path, &replacement).unwrap();
    let reader = crate::test_support::open_reader(&path).unwrap();
    assert_eq!(reader.context(), &original_context);
    assert_ne!(reader.artifact_instance(), &original);
    assert_eq!(
        reader
            .read_summary(input.records[0].record.key())
            .unwrap()
            .unwrap()
            .name
            .as_value()
            .unwrap(),
        "Replacement"
    );
}

#[test]
fn independently_opened_readers_share_one_artifact_instance() {
    let (_directory, path) = build(&fixture(false));
    let first = crate::test_support::open_reader(&path).unwrap();
    let second = crate::test_support::open_reader(&path).unwrap();
    assert_eq!(first.artifact_instance(), second.artifact_instance());
}

#[test]
fn prepared_cache_declared_policy_and_complete_coverage_are_checked() {
    for sql in [
        "DELETE FROM prepared_content WHERE record_id=2",
        "UPDATE prepared_content SET role='Notes' WHERE record_id=2",
        "UPDATE prepared_content SET visibility='None' WHERE record_id=2",
        "UPDATE prepared_content SET published=0 WHERE record_id=2",
        "UPDATE prepared_content SET outcome='unsupported_format',html_gzip=NULL,interactions_json='[]' WHERE record_id=2",
        "UPDATE prepared_content SET authored_markup_sha256=printf('%064d',0) WHERE record_id=2",
        "UPDATE prepared_content SET owners_json='[{\"collection\":\"items\",\"identity\":{\"SnapshotLocal\":{\"index\":99}}}]' WHERE record_id=2",
    ] {
        let input = fixture(false);
        let (_directory, path) = build(&input);
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        assert!(validate_artifact(path).is_err(), "{sql}");
    }
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    c.execute(
        "UPDATE prepared_content SET html_gzip=? WHERE record_id=2",
        [crate::codec::gzip(b"<script>alert(1)</script>").unwrap()],
    )
    .unwrap();
    assert!(validate_artifact(path).is_err());
}
#[test]
fn explicit_audit_rejects_fts_posting_and_semantic_tail_corruption() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    c.execute_batch("INSERT INTO lexical_fts(lexical_fts,rowid,identity_terms,alias_terms,structured_terms,definition_terms) SELECT 'delete',unit_id,identity_terms,alias_terms,structured_terms,definition_terms FROM lexical_units WHERE unit_id=1").unwrap();
    assert!(validate_artifact(path).is_err());
    let mut input = fixture(true);
    input.semantic_units.retain(|u| u.field.is_none());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("missing.sqlite");
    crate::test_support::publish_input(&path, &input).unwrap();
    assert!(validate_artifact(&path).is_err());
    let mut input = fixture(true);
    let unit = input
        .semantic_units
        .iter_mut()
        .find(|u| u.field.is_some())
        .unwrap();
    if let SourcePassageAddress::HtmlSection { chunk_bytes, .. } = &mut unit.address {
        chunk_bytes.end -= 1;
    }
    let path = directory.path().join("tail.sqlite");
    crate::test_support::publish_input(&path, &input).unwrap();
    assert!(validate_artifact(&path).is_err());
}

#[test]
fn reference_markers_and_sidecars_are_one_to_one_at_publication_and_selected_read() {
    use atlas_record::source_record::SourceReferenceIndex;
    let mut input = fixture(false);
    input.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Dragon Guard","system":{"details":{"publicNotes":"<p>@UUID[Compendium.pf2e.items.Item.bbbbbbbbbbbbbbbb]{Staff} @UUID[Compendium.pf2e.macros.Macro.dddddddddddddddd]{Tool} <a href='javascript:alert(1)'>Blocked</a> <a href='https://example.com'>External</a> @UUID[unresolved]</p>"}}}),
    );
    input.records[0].preparation_context_hash = input.context.preparation_sha256().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for r in &input.records {
        resolver.insert_source(r.record.key(), r.record.source());
    }
    input.records[0].content =
        prepare_record_content(&input.records[0].record, audience(), None, Some(&resolver));
    synchronize_fixture_terms(&mut input);
    let locator = input.records[0].content[0].locator().clone();
    for sql in [
        "DELETE FROM relationship_occurrences WHERE record_id=1 AND origin='content' AND ordinal=0",
        "UPDATE relationship_occurrences SET target_record_id=3 WHERE record_id=1 AND origin='content' AND ordinal=0",
        "UPDATE relationship_occurrences SET ordinal=9 WHERE record_id=1 AND origin='content' AND ordinal=0",
        "UPDATE relationship_occurrences SET authored_target='different authored target' WHERE record_id=1 AND origin='content' AND ordinal=0",
        "UPDATE relationship_occurrences SET occurrence_path='different path' WHERE record_id=1 AND origin='content' AND ordinal=0",
        "INSERT INTO relationship_occurrences(record_id,owners_json,field_path,ordinal,origin,kind,authored_target,occurrence_path,details_json,resolution,target_record_id,target_owners_json,target_url) SELECT record_id,owners_json,field_path,ordinal,origin,kind,authored_target,occurrence_path,details_json,resolution,target_record_id,target_owners_json,target_url FROM relationship_occurrences WHERE record_id=1 AND origin='content' AND ordinal=0",
    ] {
        let (_directory, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        assert!(reader.read_content(std::slice::from_ref(&locator)).is_ok());
        let relationships = reader
            .read_relationships(&SourceRelationshipRequest {
                record: locator.record.clone(),
                owners: None,
                fields: vec![],
                direction: SourceRelationshipDirection::Outgoing,
                limit: 10,
            })
            .unwrap();
        assert!(!relationships.occurrences.iter().any(|edge|matches!(&edge.resolution,atlas_record::source_content::ContentReferenceResolution::Resolved(atlas_record::source_content::ContentReferenceTarget::Record{key}) if key.pack().as_str()=="macros")));
        drop(reader);
        assert_eq!(
            Connection::open(&path).unwrap().execute(sql, []).unwrap(),
            1,
            "{sql}"
        );
        let reader = crate::test_support::open_reader(&path).unwrap();
        assert!(
            validate_artifact(&path).is_err(),
            "full validation accepted {sql}"
        );
        assert!(
            reader.read_content(std::slice::from_ref(&locator)).is_err(),
            "selected read accepted {sql}"
        );
        assert!(
            reader.read_content_for_record(&locator.record, 10).is_err(),
            "record content accepted {sql}"
        );
    }
    for (from, to) in [
        ("https://example.com", "https://different.example"),
        (
            "data-atlas-reference=\"0\"",
            "href=\"https://example.com\" data-atlas-reference=\"0\"",
        ),
        (
            "data-atlas-reference=\"4\"",
            "href=\"https://example.com\" data-atlas-reference=\"4\"",
        ),
    ] {
        let (_directory, path) = build(&input);
        let c = Connection::open(&path).unwrap();
        let compressed: Vec<u8> = c
            .query_row(
                "SELECT html_gzip FROM prepared_content WHERE record_id=1 AND outcome='prepared'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let html = String::from_utf8(crate::codec::gunzip(&compressed).unwrap()).unwrap();
        let changed = html.replace(from, to);
        assert_ne!(html, changed, "{from}");
        c.execute(
            "UPDATE prepared_content SET html_gzip=? WHERE record_id=1",
            [crate::codec::gzip(changed.as_bytes()).unwrap()],
        )
        .unwrap();
        assert!(validate_artifact(&path).is_err(), "{from}");
        assert!(
            crate::test_support::open_reader(&path)
                .unwrap()
                .read_content(std::slice::from_ref(&locator))
                .is_err(),
            "{from}"
        );
    }
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    let compressed: Vec<u8> = c
        .query_row(
            "SELECT html_gzip FROM prepared_content WHERE record_id=1 AND outcome='prepared'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let html = crate::codec::gunzip(&compressed).unwrap();
    let duplicated = [html.as_slice(), html.as_slice()].concat();
    c.execute(
        "UPDATE prepared_content SET html_gzip=? WHERE record_id=1",
        [crate::codec::gzip(&duplicated).unwrap()],
    )
    .unwrap();
    assert!(validate_artifact(&path).is_err());
    assert!(
        crate::test_support::open_reader(&path)
            .unwrap()
            .read_content(std::slice::from_ref(&locator))
            .is_err()
    );

    let (_directory, path) = build(&input);
    let original = validate_artifact(&path).unwrap();
    if let atlas_record::source_record::SourceContentStatus::Prepared(prepared) =
        &mut input.records[0].content[0].status
    {
        prepared.references.remove(0);
    } else {
        panic!("fixture expected prepared references");
    }
    assert!(crate::test_support::publish_input(&path, &input).is_err());
    assert_eq!(validate_artifact(&path).unwrap(), original);
}
#[test]
fn shallow_check_counts_skip_body_sizes_and_profile_statistics() {
    let (_directory, path) = build(&fixture(true));
    let rich = crate::test_support::open_reader(&path)
        .unwrap()
        .statistics()
        .unwrap();
    assert!(!rich.search_profiles.is_empty());
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "ALTER TABLE record_bodies RENAME COLUMN snapshot TO unavailable_snapshot;
                      ALTER TABLE prepared_content RENAME COLUMN html_gzip TO unavailable_html;",
    )
    .unwrap();
    drop(db);
    let reader = crate::test_support::open_reader(&path).unwrap();
    reader.reset_read_metrics();
    let counts = reader.check_counts().unwrap();
    assert_eq!(reader.read_metrics().sql_statements, 1);
    assert_eq!(
        (
            counts.records,
            counts.product_records,
            counts.lexical_units,
            counts.semantic_units
        ),
        (
            rich.records,
            rich.product_records,
            rich.lexical_units,
            rich.semantic_units
        )
    );
}

#[test]
fn shape_and_numeric_sql_constraints_reject_text_and_incoherent_states() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    for sql in [
        "UPDATE actor_projection SET hp_maximum='80' WHERE record_id=1",
        "UPDATE actor_projection SET hp_maximum=NULL WHERE record_id=1",
        "UPDATE records SET level_state='missing' WHERE record_id=1",
        "UPDATE spell_projection SET root_record_id=NULL WHERE root_record_id=3",
    ] {
        assert!(c.execute_batch(sql).is_err(), "{sql}");
    }
    assert_eq!(
        crate::test_support::open_reader(path)
            .unwrap()
            .statistics()
            .unwrap()
            .records,
        4
    );
}

#[test]
fn world_table_result_cannot_resolve_into_the_compendium_namespace() {
    use atlas_record::source_record::{SourceReferenceIndex, resolve_source_relationships};
    let mut input = fixture(false);
    input.records.push(record("tables","RollTable",json!({"_id":"tableaaaaaaaaaaa","name":"World Table","results":[{"_id":"resultaaaaaaaaaa","type":"document","documentUuid":"Compendium.pf2e.items.Item.bbbbbbbbbbbbbbbb"},{"_id":"resultbbbbbbbbbb","type":"document","documentUuid":"pf2e.items.bbbbbbbbbbbbbbbb"}]})));
    input.packs.push(IndexBuildPack {
        pack_id: "tables".into(),
        label: "Tables".into(),
        document_kind: "RollTable".into(),
        declared_path: "packs/tables".into(),
    });
    input.inventory = crate::CompleteSourceInventory::checked(
        &input.context.source_fingerprint,
        input.packs.iter().map(|p| p.pack_id.clone()),
        input.packs.iter().map(|p| p.pack_id.clone()),
    )
    .unwrap();
    input.context.source_file_count = input.records.len();
    let hash = input.context.preparation_sha256().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for record in &mut input.records {
        record.preparation_context_hash = hash.clone();
        resolver.insert_source(record.record.key(), record.record.source());
    }
    let table = &mut input.records[4];
    table.relationships = resolve_source_relationships(&table.record, Some(&resolver));
    assert!(matches!(
        table.relationships[0].resolution,
        atlas_record::source_content::ContentReferenceResolution::Resolved(_)
    ));
    assert_eq!(
        table.relationships[1].resolution,
        atlas_record::source_content::ContentReferenceResolution::Unresolved
    );
    input.lexical_units.push(SourceLexicalUnitInput {
        record: table.record.key().clone(),
        owners: vec![],
        field: None,
        address: None,
        kind: SourceLexicalUnitKind::RootName,
        identity_terms: String::new(),
        alias_terms: String::new(),
        structured_terms: String::new(),
        definition_terms: String::new(),
    });
    synchronize_fixture_terms(&mut input);
    for ordinal in [0, 1] {
        let (_directory, path) = build(&input);
        let connection = Connection::open(&path).unwrap();
        assert_eq!(connection.execute("UPDATE relationship_occurrences SET resolution='resolved_record',target_record_id=3 WHERE record_id=5 AND ordinal=?",[ordinal]).unwrap(),1);
        assert!(
            validate_artifact(&path).is_err(),
            "Pack/Document ordinal {ordinal}"
        );
    }
}

#[test]
fn offline_reference_reconstruction_does_not_promote_excluded_name_edges() {
    use atlas_record::source_content::ContentReferenceResolution;
    use atlas_record::source_record::{SourceReferenceIndex, resolve_source_relationships};
    let mut input = fixture(false);
    input.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Dragon Guard","_stats":{"compendiumSource":"Compendium.pf2e.actors.Actor.Dragon Guard"}}),
    );
    input.records[0].preparation_context_hash = input.context.preparation_sha256().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for record in &input.records {
        resolver.insert_source(record.record.key(), record.record.source());
    }
    let before = resolve_source_relationships(&input.records[0].record, Some(&resolver));
    assert!(
        matches!(
            before[0].resolution,
            ContentReferenceResolution::Resolved(_)
        ),
        "{before:?}"
    );
    // An unaddressable, excluded source name can have made this alias ambiguous
    // during the original build. The artifact stores the unresolved decision,
    // but deliberately does not store the excluded source or full manifest.
    resolver.exclude_root_name("actors", "Actor", "Dragon Guard");
    input.records[0].relationships =
        resolve_source_relationships(&input.records[0].record, Some(&resolver));
    assert_eq!(
        input.records[0].relationships[0].resolution,
        ContentReferenceResolution::Unresolved
    );
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    assert!(validate_artifact(path).is_ok());
}
#[test]
fn missing_vectors_and_wrong_model_identity_cannot_be_published() {
    let mut input = fixture(false);
    let directory = tempfile::tempdir().unwrap();
    input.semantic_units = fixture(true).semantic_units;
    assert!(
        crate::test_support::publish_input(directory.path().join("bad.sqlite"), &input).is_err()
    );
    let mut input = fixture(true);
    input.context.search_profiles.first_mut().unwrap().revision = "other".into();
    let hash = input.context.preparation_sha256().unwrap();
    for r in &mut input.records {
        r.preparation_context_hash = hash.clone();
    }
    assert!(
        crate::test_support::publish_input(directory.path().join("bad.sqlite"), &input).is_err()
    );
    let input = fixture(true);
    let (_directory, path) = build(&input);
    let c = Connection::open(&path).unwrap();
    let first = &input.semantic_units[0];
    let input_id: i64 = c
        .query_row(
            "SELECT su.input_id FROM semantic_units su JOIN records r USING(record_id) WHERE r.key=?1 AND su.profile_id=?2 AND su.unit_kind='identity'",
            rusqlite::params![first.record.to_string(), first.profile_id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        c.execute(
            &format!(
                "DELETE FROM {} WHERE input_id=?1",
                crate::schema::native_vector_table(&input.context.search_profiles[0]).unwrap()
            ),
            [input_id],
        )
        .unwrap(),
        1
    );
    assert!(validate_artifact(path).is_err());
}

#[test]
fn source_exclusion_is_inside_knn_and_lexical_labels_keep_source_kind() {
    let input = fixture(true);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(path).unwrap();
    let all = validate_query(&QueryPredicate::boolean(true)).unwrap();
    let hits = reader
        .vector_candidates(crate::SourceVectorCandidateRequest {
            profile: &atlas_domain::SearchProfileId::new("bge-base"),
            vector: &input.semantic_units[0].vector,
            query: &all,
            keys: None,
            exclude: Some(input.records[0].record.key()),
            content_scope: atlas_domain::SearchContentScope::All,
            limit: 1,
        })
        .unwrap();
    assert!(!hits.is_empty());
    assert!(
        hits.iter()
            .all(|h| h.location.record != *input.records[0].record.key())
    );
    let hits = reader
        .lexical_root_candidates(
            "Flame",
            &all,
            None,
            atlas_domain::SearchContentScope::All,
            Default::default(),
            true,
        )
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert!(
        hits[0]
            .witnesses
            .iter()
            .any(|w| w.exact_label && w.unit_kind == SourceLexicalUnitKind::Heading)
    );
}
#[test]
fn relationships_keep_source_owner_and_validate_owned_targets() {
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    use atlas_record::source_record::{SourceReferenceIndex, resolve_source_relationships};
    let mut input = fixture(false);
    input.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Dragon Guard","type":"npc","items":[{"_id":"eeeeeeeeeeeeeeee","name":"Owned Fire","type":"feat","flags":{"pf2e":{"itemGrants":{"ice":{"id":"ffffffffffffffff","onDelete":"detach"}}}},"system":{"description":{"value":"<p>@UUID[Compendium.pf2e.items.Item.bbbbbbbbbbbbbbbb]</p>"}}},{"_id":"ffffffffffffffff","name":"Owned Ice","type":"feat","flags":{"pf2e":{"grantedBy":{"id":"eeeeeeeeeeeeeeee"}}}}]}),
    );
    input.records[0].preparation_context_hash = input.context.preparation_sha256().unwrap();
    let mut references = SourceReferenceIndex::default();
    for r in &input.records {
        references.insert_source(r.record.key(), r.record.source());
    }
    input.records[0].content = prepare_record_content(
        &input.records[0].record,
        audience(),
        None,
        Some(&references),
    );
    input.records[0].relationships =
        resolve_source_relationships(&input.records[0].record, Some(&references));
    for (id, name) in [
        ("eeeeeeeeeeeeeeee", "Owned Fire"),
        ("ffffffffffffffff", "Owned Ice"),
    ] {
        input.lexical_units.push(SourceLexicalUnitInput {
            record: input.records[0].record.key().clone(),
            owners: vec![OwnedContentLocator {
                collection: "/items".into(),
                identity: OwnedContentIdentity::Stable(id.into()),
            }],
            field: None,
            address: None,
            kind: SourceLexicalUnitKind::OwnedName,
            identity_terms: "Dragon Guard".into(),
            alias_terms: String::new(),
            structured_terms: String::new(),
            definition_terms: name.into(),
        });
    }
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(&path).unwrap();
    let request = SourceRelationshipRequest {
        record: input.records[0].record.key().clone(),
        owners: None,
        fields: vec![],
        direction: SourceRelationshipDirection::Outgoing,
        limit: 100,
    };
    let bundle = reader.read_relationships(&request).unwrap();
    assert_eq!(bundle.occurrences.len(), 3);
    assert!(!bundle.truncated);
    assert!(
        bundle
            .occurrences
            .iter()
            .all(|r| r.locator.owners.len() == 1)
    );
    assert!(bundle.occurrences.iter().any(|r| matches!(
        r.resolution,
        ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode { .. })
    )));
    let incoming = reader
        .read_relationships(&SourceRelationshipRequest {
            record: input.records[1].record.key().clone(),
            owners: None,
            fields: vec![],
            direction: SourceRelationshipDirection::Incoming,
            limit: 100,
        })
        .unwrap();
    assert_eq!(incoming.occurrences.len(), 1);
    assert_eq!(
        incoming.occurrences[0].locator.record,
        *input.records[0].record.key()
    );
    let (_directory, wrong_path) = build(&input);
    let wrong = serde_json::to_string(&vec![OwnedContentLocator {
        collection: "/items".into(),
        identity: OwnedContentIdentity::Stable("ffffffffffffffff".into()),
    }])
    .unwrap();
    assert_eq!(Connection::open(&wrong_path).unwrap().execute("UPDATE relationship_occurrences SET target_owners_json=? WHERE origin='structured' AND kind='GrantedBy'",[wrong]).unwrap(),1);
    assert!(validate_artifact(wrong_path).is_err());

    for sql in [
        "UPDATE relationship_occurrences SET resolution='blocked',target_record_id=NULL,target_owners_json=NULL WHERE origin='structured' AND kind='GrantedBy'",
        "UPDATE relationship_occurrences SET resolution='unverified_url',target_record_id=NULL,target_owners_json=NULL,target_url='https://example.com' WHERE origin='structured' AND kind='GrantedBy'",
    ] {
        let (_directory, path) = build(&input);
        assert_eq!(
            Connection::open(&path).unwrap().execute(sql, []).unwrap(),
            1
        );
        assert!(validate_artifact(path).is_err(), "{sql}");
    }

    let c = Connection::open(&path).unwrap();
    c.execute("UPDATE relationship_occurrences SET target_owners_json='[]' WHERE resolution='resolved_owned'",[]).unwrap();
    // Empty owner-chain cannot pretend that a resolved child is a root.
    assert!(validate_artifact(path).is_err());
}
#[test]
fn failure_outcomes_and_projection_diagnostics_remain_developer_only() {
    use atlas_record::source_record::{SourceContentOutcome, SourceContentStatus};
    let mut input = fixture(false);
    input.records[2] = record(
        "items",
        "Item",
        json!({"_id":"cccccccccccccccc","name":"Dragon Spell","type":"spell","system":{"area":{"value":"30","type":"burst"}}}),
    );
    input.records[2].preparation_context_hash = input.context.preparation_sha256().unwrap();
    let original = std::mem::take(&mut input.records[1].content);
    for outcome in original {
        let locator = outcome.locator().clone();
        input.records[1].content.push(SourceContentOutcome {
            role: outcome.role,
            visibility: outcome.visibility,
            visibility_availability: outcome.visibility_availability,
            status: SourceContentStatus::PreparationFailed {
                locator,
                message: "synthetic preparation failure".into(),
            },
        });
    }
    input.lexical_units.retain(|u| u.field.is_none());
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(path).unwrap();
    let fields = reader
        .read_content_for_record(input.records[1].record.key(), 256)
        .unwrap();
    assert_eq!(fields.fields[0].outcome, "preparation_failed");
    assert!(fields.fields[0].html.is_none());
    let diagnostics = reader
        .inspect_diagnostics(input.records[1].record.key(), 100)
        .unwrap();
    assert!(diagnostics.iter().any(|d| d.code == "preparation_failed"));
    let diagnostics = reader
        .inspect_diagnostics(input.records[2].record.key(), 100)
        .unwrap();
    assert!(diagnostics.iter().any(|d| d.stage == "projection"));
    assert!(
        serde_json::to_value(
            reader
                .read_summary(input.records[2].record.key())
                .unwrap()
                .unwrap()
        )
        .unwrap()
        .get("diagnostics")
        .is_none()
    );
}

#[test]
fn read_counters_measure_batches_without_source_decodes() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let reader = crate::test_support::open_reader(path).unwrap();
    let keys = input.records[..3]
        .iter()
        .map(|r| r.record.key().clone())
        .collect::<Vec<_>>();
    let locators = input
        .records
        .iter()
        .flat_map(|r| r.content.iter().map(|c| c.locator().clone()))
        .collect::<Vec<_>>();
    reader.reset_read_metrics();
    reader.read_summaries(&keys).unwrap();
    reader.read_content(&locators).unwrap();
    let measured = reader.read_metrics();
    assert_eq!(measured.sql_statements, 3);
    assert_eq!(measured.summary_batches, 1);
    assert_eq!(measured.prepared_content_batches, 1);
    assert_eq!(measured.source_body_decodes, 0);
    reader.read_source_record(&keys[0]).unwrap();
    assert_eq!(reader.read_metrics().sql_statements, 4);
    assert_eq!(reader.read_metrics().source_body_decodes, 1);
    reader.reset_read_metrics();
    assert_eq!(reader.read_metrics(), SourceReadMetrics::default());
}

#[test]
fn lexical_terms_and_used_trait_labels_are_checked_against_source_policy() {
    for sql in [
        "UPDATE lexical_units SET alias_terms='invented alias' WHERE unit_id=1",
        "UPDATE lexical_units SET structured_terms='invented trait' WHERE unit_id=1",
        "UPDATE lexical_units SET identity_terms='invented owner' WHERE unit_id=2",
        "UPDATE lexical_units SET definition_terms='invented definition' WHERE unit_kind='root_name'",
    ] {
        let input = fixture(false);
        let (_directory, path) = build(&input);
        let c = Connection::open(&path).unwrap();
        c.execute_batch(sql).unwrap();
        assert!(validate_artifact(path).is_err(), "{sql}");
    }
    let mut input = fixture(false);
    input
        .context
        .used_trait_labels
        .insert("fire".into(), "Flame Trait".into());
    let hash = input.context.preparation_sha256().unwrap();
    for r in &mut input.records {
        r.preparation_context_hash = hash.clone();
    }
    synchronize_fixture_terms(&mut input);
    let (_directory, path) = build(&input);
    validate_artifact(path).unwrap();
    input
        .context
        .used_trait_labels
        .insert("".into(), "Broken".into());
    assert!(crate::writer::validate_context(&input.context).is_err());
}

#[test]
fn query_catalog_and_preparation_identity_require_current_artifacts() {
    let current = fixture(false);
    let (_directory, path) = build(&current);
    assert!(crate::test_support::open_reader(&path).is_ok());
    let mut old = current.context.clone();
    old.query_catalog_version = 1;
    assert!(crate::writer::validate_context(&old).is_err());
    old = current.context.clone();
    old.content_interpretation_version = "foundry-content/v4".into();
    assert!(crate::writer::validate_context(&old).is_err());
    let c = Connection::open(&path).unwrap();
    c.execute(
        "UPDATE artifact_context SET query_catalog_sha256=zeroblob(32)",
        [],
    )
    .unwrap();
    assert!(matches!(
        crate::test_support::open_reader(&path),
        Err(IndexError::Unsupported(_))
    ));
}

#[test]
fn incremental_spell_publication_updates_defense_duration_and_removed_casts() {
    let mut input = fixture(false);
    let update_spell = |input: &mut IndexBuildInput, system| {
        let mut spell = record(
            "items",
            "Item",
            json!({"_id":"cccccccccccccccc","name":"Dragon Spell","type":"spell","system":system}),
        );
        spell.preparation_context_hash = input.context.preparation_sha256().unwrap();
        input.records[2] = spell;
        synchronize_fixture_terms(input);
    };
    update_spell(
        &mut input,
        json!({
            "traits":{"value":["attack"]},"defense":null,"damage":{},
            "time":{"value":"2"},
            "duration":{"value":"10 minutes","sustained":false},
            "overlays":{"ray":{"overlayType":"override","system":{
                "time":{"value":"3"},
                "damage":{"one":{"formula":"2d6","type":"fire"}}
            }}}
        }),
    );
    let (_directory, path) = build(&input);
    let facts = || {
        let connection = Connection::open(&path).unwrap();
        connection
            .query_row(
                "SELECT f.matches,p.duration_seconds,
                (SELECT count(*) FROM spell_filter_effects e WHERE e.spell_id=p.id AND e.damage=1),
                (SELECT a.matches FROM spell_filter_cast_actions a WHERE a.spell_id=p.id AND a.value='three_actions')
             FROM spell_projection p JOIN spell_filter_defenses f ON f.spell_id=p.id
             WHERE f.value='ac'",
                [],
                |row| {
                    Ok((
                        row.get::<_, bool>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, bool>(3)?,
                    ))
                },
            )
            .unwrap()
    };
    assert_eq!(facts(), (true, 600, 1, true));

    update_spell(
        &mut input,
        json!({
            "traits":{"value":[]},"defense":null,"damage":{},
            "time":{"value":"2"},
            "duration":{"value":"1 hour","sustained":false}
        }),
    );
    crate::test_support::publish_input(&path, &input).unwrap();
    assert_eq!(facts(), (false, 3600, 0, false));
    crate::validate_artifact(&path).unwrap();
}

#[test]
fn incremental_publication_preserves_unchanged_rows_and_saved_references() {
    let input = fixture(true);
    let (_directory, path) = build(&input);
    let connection = Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TABLE write_audit(kind TEXT); CREATE TRIGGER audit_source AFTER UPDATE ON records BEGIN INSERT INTO write_audit VALUES('record'); END; CREATE TRIGGER audit_body AFTER INSERT ON record_bodies BEGIN INSERT INTO write_audit VALUES('body'); END; CREATE TRIGGER audit_unit AFTER UPDATE ON semantic_units BEGIN INSERT INTO write_audit VALUES('semantic'); END; CREATE TRIGGER audit_identity AFTER UPDATE ON record_identity BEGIN INSERT INTO write_audit VALUES('identity'); END;").unwrap();
    let removed_key = input.records[1].record.key().to_string();
    let identity: i64 = connection
        .query_row(
            "SELECT record_id FROM records WHERE key=?",
            [&removed_key],
            |r| r.get(0),
        )
        .unwrap();
    connection.execute("INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at) VALUES(1,1,'saved','saved','Saved','now','now')",[]).unwrap();
    connection.execute("INSERT INTO saved_list_items(list_id,record_key,position,record_title_snapshot,added_at,updated_at) VALUES(1,?,0,'Remembered staff','now','now')",[&removed_key]).unwrap();
    drop(connection);
    crate::test_support::publish_input(&path, &input).unwrap();
    let connection = Connection::open(&path).unwrap();
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM write_audit", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    drop(connection);
    let mut reduced = fixture(true);
    reduced.records.remove(1);
    reduced
        .lexical_units
        .retain(|u| u.record.to_string() != removed_key);
    reduced
        .semantic_units
        .retain(|u| u.record.to_string() != removed_key);
    crate::test_support::publish_input(&path, &reduced).unwrap();
    let connection = Connection::open(&path).unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT availability FROM record_identity WHERE id=?",
                [identity],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "unavailable"
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT record_title_snapshot FROM saved_list_items",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "Remembered staff"
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM write_audit WHERE kind IN ('record','body','semantic')",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    drop(connection);
    crate::test_support::publish_input(&path, &input).unwrap();
    let connection = Connection::open(&path).unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT record_id FROM records WHERE key=?",
                [&removed_key],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        identity
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM saved_list_items", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

pub(super) fn hidden_preparation_fixture() -> IndexBuildInput {
    let mut input = fixture(false);
    input.context.audience.include_gm = false;
    input.records[0] = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Dragon Guard","type":"npc","system":{"details":{"level":{"value":9},"privateNotes":"<p>@UUID[secret] @Check[reflex|dc:99]</p>"},"attributes":{"hp":{"max":80},"ac":{"value":24}},"traits":{"value":["dragon"],"rarity":"rare","size":{"value":"lg"}}}}),
    );
    for record in &mut input.records {
        record.preparation_context_hash = input.context.preparation_sha256().unwrap();
        record.content = prepare_record_content(&record.record, input.context.audience, None, None);
    }
    synchronize_fixture_terms(&mut input);
    input
}

#[test]
fn persisted_preparation_reconstructs_exact_publication_inputs_without_query_catalog() {
    let input = hidden_preparation_fixture();
    let (_directory, path) = build(&input);
    let connection = Connection::open(&path).unwrap();
    let hidden: usize = connection
        .query_row(
            "SELECT count(*) FROM prepared_content WHERE published=0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        hidden > 0,
        "fixture must exercise hidden preparation metadata"
    );
    connection
        .execute("UPDATE artifact_context SET query_catalog_sha256=NULL", [])
        .unwrap();
    let restored =
        crate::collect_persisted_inputs_for_fixture(&connection, &input.context).unwrap();
    assert_eq!(restored.len(), input.records.len());
    for original in &input.records {
        let restored = restored
            .iter()
            .find(|record| record.record.key() == original.record.key())
            .unwrap();
        assert_eq!(
            (
                &restored.record,
                &restored.source_path,
                &restored.content_hash,
                &restored.preparation_context_hash,
                &restored.content,
                &restored.relationships,
                &restored.diagnostics
            ),
            (
                &original.record,
                &original.source_path,
                &original.content_hash,
                &original.preparation_context_hash,
                &original.content,
                &original.relationships,
                &original.diagnostics
            ),
            "{}",
            original.record.key()
        );
    }
}

#[test]
fn physical_projection_keeps_price_state_and_amount_across_equipment_families() {
    for family in [
        "ammo",
        "armor",
        "backpack",
        "book",
        "consumable",
        "equipment",
        "shield",
        "treasure",
        "weapon",
    ] {
        let input = record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":family,"system":{"price":{"value":{"gp":2},"per":1},"bulk":{"value":1}}}),
        );
        let mut ids = crate::projections::ProjectionIds::default();
        let creation = atlas_record::progression::CreationInput::read(&input.record);
        let prepared = creation.project(
            creation
                .authored(
                    &atlas_record::progression::RuleInputs::read(&input.record),
                    None,
                )
                .as_ref(),
            &[],
        );
        let rows = crate::projections::root_rows(&input, "Items", 1, &mut ids, &prepared).unwrap();
        let physical = rows
            .iter()
            .find(|row| row.table == "physical_projection")
            .unwrap_or_else(|| panic!("missing physical row for {family}"));
        let column = physical
            .columns
            .iter()
            .position(|name| name == "price_per_item_cp_state")
            .unwrap();
        assert_eq!(
            physical.values[column],
            rusqlite::types::Value::Text("value".into()),
            "{family}"
        );
        let amount = physical
            .columns
            .iter()
            .position(|name| name == "price_per_item_cp")
            .unwrap();
        assert_eq!(
            physical.values[amount],
            rusqlite::types::Value::Real(200.0),
            "{family}"
        );
    }
}

#[test]
fn publication_preserves_projection_values_across_allocation_growth_and_reuse() {
    let mut input = fixture(false);
    let (_directory, path) = build(&input);
    let connection = Connection::open(&path).unwrap();
    let allocation = || {
        connection
            .query_row(
                "SELECT p.record_id,p.seed,p.end_id FROM projection_allocations p
                 JOIN records r USING(record_id) WHERE r.key='actors:aaaaaaaaaaaaaaaa'",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .unwrap()
    };
    let initial = allocation();
    let mut published = Vec::new();
    for price in [2, 3] {
        let items = (1..=2)
            .map(|n| {
                json!({"_id":format!("item{n:012}"),"name":"Guard Sword","type":"weapon",
                    "system":{"level":{"value":0},"group":"sword","price":{"value":{"gp":price},"per":3},
                    "bulk":{"value":1},"traits":{"value":["agile"],"rarity":"common"}}})
            })
            .collect::<Vec<_>>();
        let mut actor = record(
            "actors",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"Dragon Guard","type":"npc","items":items,
                "system":{"details":{"level":{"value":9}},"attributes":{"hp":{"max":80},"ac":{"value":24}},
                "traits":{"value":["dragon"],"rarity":"rare","size":{"value":"lg"}}}}),
        );
        actor.preparation_context_hash = input.context.preparation_sha256().unwrap();
        input.records[0] = actor;
        synchronize_fixture_terms(&mut input);
        crate::test_support::publish_input(&path, &input).unwrap();
        // The deep audit derives expected rows independently with the actual ID seed.
        validate_artifact(&path).unwrap();
        published.push(allocation());
    }
    assert_eq!(published[0].0, initial.0);
    assert!(published[0].1 > initial.1);
    assert!(published[0].2 - published[0].1 > initial.2 - initial.1);
    assert_eq!(published[1], published[0]);
}

#[test]
fn explicit_audit_rejects_invalid_typed_remaster_source() {
    for defect in ["record", "owner", "field"] {
        let mut next = fixture(false);
        let (_directory, path) = build(&next);
        let mut provenance = atlas_record::source_content::SourceContentLocator {
            record: next.records[1].record.key().clone(),
            owners: vec![],
            field: "/system/description/value".into(),
        };
        match defect {
            "record" => provenance.record = "missing:aaaaaaaaaaaaaaaa".parse().unwrap(),
            "owner" => provenance.owners.push(OwnedContentLocator {
                collection: "/items".into(),
                identity: OwnedContentIdentity::Stable("missingowner0001".into()),
            }),
            _ => provenance.field = "/missing".into(),
        }
        next.remaster_pairs.push(SourceRemasterPairInput {
            legacy: next.records[1].record.key().clone(),
            remaster: next.records[2].record.key().clone(),
            provenance: Some(provenance),
        });
        crate::test_support::publish_input(&path, &next).unwrap();
        assert!(validate_artifact(&path).is_err(), "{defect}");
    }
}

#[test]
fn reader_reports_the_digest_of_exact_stored_context_bytes() {
    let input = fixture(false);
    let (_directory, path) = build(&input);
    let workspace = atlas_storage::Workspace::at(&path).unwrap();
    let schema = crate::test_support::TEST_WORKSPACE_SCHEMA_VERSION;
    let write = workspace.write(schema).unwrap();
    let original: String = write
        .connection()
        .query_row(
            "SELECT context_json FROM artifact_context WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let stored_json = format!("\n{original}\n");
    let stored_digest = crate::codec::sha256(stored_json.as_bytes());
    write
        .connection()
        .execute(
            "UPDATE artifact_context SET context_json=?,context_hash=? WHERE singleton=1",
            rusqlite::params![stored_json, stored_digest],
        )
        .unwrap();
    write.commit().unwrap();
    // Ordinary admission authenticates the original JSON bytes, including whitespace.
    let reader = crate::SqliteIndexReader::from_session(workspace.read(schema).unwrap()).unwrap();
    let reported_digest = reader.context_sha256();
    assert_eq!(reported_digest, stored_digest);
    assert_ne!(reported_digest, reader.context().sha256().unwrap());
}

pub(crate) fn publish_remaster_projection(
    c: &rusqlite::Connection,
    input: &crate::IndexBuildInput,
) {
    for pair in &input.remaster_pairs {
        c.execute("INSERT INTO remaster_pairs SELECT l.record_id,r.record_id,? FROM records l,records r WHERE l.key=? AND r.key=?",rusqlite::params![serde_json::to_string(&pair.provenance).unwrap(),pair.legacy.to_string(),pair.remaster.to_string()]).unwrap();
    }
}

#[test]
fn shared_alias_preserves_both_exact_records_and_existing_evidence() {
    let mut input = fixture(false);
    for record in &input.records[1..3] {
        input.aliases.push(crate::SourceAliasInput {
            record: record.record.key().clone(),
            alias: "Old Name".into(),
            evidence: "journal:fixture".into(),
        });
    }
    synchronize_fixture_terms(&mut input);
    let (_dir, path) = build(&input);
    let reader = crate::test_support::open_reader(&path).unwrap();
    let matches = reader.lookup_name_or_alias("Old Name").unwrap();
    assert_eq!(matches.len(), 2);
    assert_eq!(
        matches
            .iter()
            .map(|m| m.key.clone())
            .collect::<std::collections::BTreeSet<_>>(),
        input.records[1..3]
            .iter()
            .map(|r| r.record.key().clone())
            .collect()
    );
    assert!(
        matches
            .iter()
            .all(|m| m.alias.as_deref() == Some("Old Name")
                && m.evidence.as_deref() == Some("journal:fixture"))
    );
}
