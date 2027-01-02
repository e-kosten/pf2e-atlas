use super::*;
use crate::test_support::{occurrence_vector_bits, sql_rows};
use crate::{AtlasPathOverrides, AtlasRuntime, AtlasRuntimeOptions, WorkspaceArchive};
use flate2::read::GzDecoder;
use std::io::Read;

const LEDGER: &str = "SELECT version,name,checksum FROM schema_migrations ORDER BY version";
const BASELINE_CHECKSUM: &str = "5e0abae6ea6364eeb0408bab544fdafb2f1e25ecc6d341908a6cedb69928009e";
const TRAITS: &str = "SELECT * FROM trait_members ORDER BY value,record_key,owners_json";
const PROOFS: &str = "SELECT record_id,recipe,json_remove(digests_json,'$.trait_associations') FROM reference_component_digests ORDER BY record_id";

fn load_fixture(path: &Path, bytes: &[u8]) -> Workspace {
    register_extensions().unwrap();
    let mut data = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut data).unwrap();
    std::fs::write(path, data).unwrap();
    Workspace::existing(path).unwrap()
}

fn schema_42(path: &Path) -> Workspace {
    let workspace = load_fixture(
        path,
        include_bytes!("../tests/fixtures/schema-42.sqlite.gz"),
    );
    assert_eq!(
        workspace.check_migration_history(RELEASE_HISTORY).unwrap(),
        42
    );
    workspace
}

fn release_history_through(version: u32) -> MigrationHistory<'static> {
    let end = RELEASE_HISTORY
        .migrations
        .partition_point(|migration| migration.version <= version);
    MigrationHistory {
        migrations: &RELEASE_HISTORY.migrations[..end],
        ..RELEASE_HISTORY
    }
}

fn archive_path(workspace: &Workspace) -> std::path::PathBuf {
    workspace
        .path()
        .with_file_name("workspace.sqlite.upgrade-archive.json")
}

fn runtime(workspace: &Workspace) -> AtlasRuntime {
    AtlasRuntime::resolve(AtlasRuntimeOptions {
        overrides: AtlasPathOverrides {
            index_path: Some(workspace.path().into()),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap()
}

fn archived_json(archive: WorkspaceArchive) -> serde_json::Value {
    let mut data = Vec::new();
    archive.write(&mut data).unwrap();
    serde_json::from_slice(&data).unwrap()
}

fn expect_new_reference_storage(
    tables: &mut std::collections::BTreeMap<String, Vec<Vec<rusqlite::types::Value>>>,
) {
    use rusqlite::types::Value::{Null, Text};
    let missing = Text("missing".into());
    for (table, columns) in [
        ("actor_projection", vec![missing.clone()]),
        (
            "deity_projection",
            vec![
                missing.clone(),
                Null,
                missing.clone(),
                missing.clone(),
                missing.clone(),
                Null,
                missing.clone(),
            ],
        ),
        (
            "spell_projection",
            vec![
                missing.clone(),
                Null,
                missing.clone(),
                Null,
                missing.clone(),
                missing.clone(),
                Null,
                Null,
                Null,
                Null,
                missing,
            ],
        ),
    ] {
        for row in tables.get_mut(table).unwrap() {
            row.extend_from_slice(&columns);
        }
    }
    for name in [
        "ancestry_default_boosts",
        "ancestry_default_flaws",
        "ancestry_projection",
        "background_projection",
        "background_restricted_boosts",
        "background_skill_training",
        "class_key_attributes",
        "class_projection",
        "deity_divine_skills",
        "deity_favored_weapons",
        "deity_sanctification_options",
        "hazard_disable_skills",
        "progression_edges",
        "progression_outcomes",
        "record_progression",
        "spell_filter_cast_actions",
        "spell_filter_defenses",
        "spell_filter_effects",
    ] {
        assert_eq!(tables.insert(name.into(), vec![]), None);
    }
}

#[test]
fn schema_42_migrates_in_place_and_archives_only_saved_work() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    let write = workspace.write(42).unwrap();
    write.connection().execute_batch(
        "INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at)
            VALUES(17,1,'kept-list','kept','Retained list','before','before');
         INSERT INTO saved_list_items(list_id,record_key,position,note,record_title_snapshot,added_at,updated_at)
            SELECT 17,key,0,'Kept note',last_known_name,'before','before' FROM record_identity LIMIT 1;
         INSERT INTO parties(party_key,owner_id,name) VALUES('kept-party',1,'Retained party');
         INSERT INTO party_members(member_key,party_key,position,name,level)
            VALUES('kept-member','kept-party',0,'Retained member',2);
         INSERT INTO encounters(owner_id,encounter_key,slug,name,status,created_at,updated_at)
            VALUES(1,'running','running','Running encounter','running','before','before'),
                  (1,'archived','archived','Archived encounter','archived','before','before'),
                  (1,'draft','draft','Draft encounter','draft','before','before'),
                  (1,'complete','complete','Complete encounter','complete','before','before');
         DELETE FROM reference_component_digests WHERE record_id=(SELECT min(record_id) FROM records);",
    ).unwrap();
    write.commit().unwrap();

    let before = workspace.read(42).unwrap();
    assert!(WorkspaceArchive::capture(&before).is_err());
    let key = before.workspace_key().unwrap();
    let revision = before.reference_revision().unwrap();
    let members = sql_rows(before.connection(), TRAITS);
    assert!(!members.is_empty());
    let proofs = sql_rows(before.connection(), PROOFS);
    assert!(!proofs.is_empty());
    let ledger = sql_rows(before.connection(), LEDGER);
    assert_eq!(
        ledger[0][2],
        rusqlite::types::Value::Text(BASELINE_CHECKSUM.into())
    );
    let mut reference_rows =
        atlas_index::test_support::reference_preservation_rows(before.connection()).unwrap();
    reference_rows.remove("trait_references");
    reference_rows.remove("reference_component_digests");
    for list in reference_rows.get_mut("saved_lists").unwrap() {
        list.push(rusqlite::types::Value::Integer(0));
    }
    for encounter in reference_rows.get_mut("encounters").unwrap() {
        let phase = encounter.remove(7);
        encounter.push((phase == rusqlite::types::Value::Text("archived".into())).into());
    }
    drop(before);

    let archive_file = archive_path(&workspace);
    std::fs::write(&archive_file, "older archive").unwrap();
    initialize_workspace(workspace.path()).unwrap();
    assert!(!workspace.upgrade_backup_path().exists());
    let after = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(after.workspace_key().unwrap(), key);
    assert_eq!(after.reference_revision().unwrap(), revision);
    assert_eq!(sql_rows(after.connection(), TRAITS), members);
    assert_eq!(sql_rows(after.connection(), PROOFS), proofs);
    assert_eq!(sql_rows(after.connection(), LEDGER)[0], ledger[0]);
    let mut migrated =
        atlas_index::test_support::reference_preservation_rows(after.connection()).unwrap();
    migrated.remove("workspace_settings");
    assert_eq!(migrated.remove("encounter_adjustments"), Some(Vec::new()));
    migrated.remove("reference_component_digests");
    assert_eq!(reference_rows.remove("party_members").unwrap().len(), 1);
    assert_eq!(migrated.remove("encounter_pc_characters"), Some(vec![]));
    assert_eq!(migrated.remove("character_creation_receipts"), Some(vec![]));
    assert_eq!(migrated.remove("encounter_creation_receipts"), Some(vec![]));
    assert_eq!(migrated.remove("encounter_tags"), Some(vec![]));
    assert_eq!(
        migrated.remove("party_character_memberships"),
        Some(vec![vec![
            "kept-party".to_owned().into(),
            "kept-member".to_owned().into(),
            0.into()
        ]])
    );
    assert_eq!(
        migrated.remove("characters"),
        Some(vec![vec![
            "kept-member".to_owned().into(),
            1.into(),
            "Retained member".to_owned().into(),
            2.into(),
            0.into(),
            rusqlite::types::Value::Null,
            rusqlite::types::Value::Null
        ]])
    );
    expect_new_reference_storage(&mut reference_rows);
    let changed: Vec<_> = reference_rows
        .keys()
        .chain(migrated.keys())
        .filter(|key| reference_rows.get(*key) != migrated.get(*key))
        .collect();
    assert!(changed.is_empty(), "changed tables: {changed:?}");
    assert_eq!(
        atlas_index::classify_reference_upgrade(after.connection()).unwrap(),
        atlas_index::ReferenceUpgrade::SourceReplacement
    );
    drop(after);

    let bytes = std::fs::read(&archive_file).unwrap();
    let archive = WorkspaceArchive::read(bytes.as_slice()).unwrap();
    let source = runtime(&workspace);
    let preserved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(preserved["version"], "1.1");
    let phases: Vec<_> = preserved["saved"]["owners"][0]["encounters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let root = &row["snapshot"]["encounter"];
            assert!(root.get("archived").is_none());
            root["status"].as_str().unwrap()
        })
        .collect();
    assert_eq!(phases, ["archived", "complete", "draft", "running"]);
    assert_eq!(
        preserved["saved"]["owners"][0]["parties"][0]["members"][0]["key"],
        "kept-member"
    );
    assert_eq!(
        archived_json(source.capture_workspace_archive().unwrap())["version"],
        "7.0"
    );
    let target = initialize_workspace(directory.path().join("restore.sqlite")).unwrap();
    let target = runtime(&target);
    let preflight = target.preflight_workspace_restore().unwrap();
    target
        .restore_workspace_archive(&archive, &preflight, false)
        .unwrap();
    assert_eq!(
        archived_json(source.capture_workspace_archive().unwrap()),
        archived_json(target.capture_workspace_archive().unwrap())
    );

    initialize_workspace(workspace.path()).unwrap();
    assert_eq!(std::fs::read(archive_file).unwrap(), bytes);
}

#[test]
fn schema_43_archive_migration_preserves_list_and_reference_revision() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    workspace
        .migrate_history(
            MigrationHistory {
                migrations: &RELEASE_HISTORY.migrations[..2],
                ..RELEASE_HISTORY
            },
            |_| Ok(()),
        )
        .unwrap();
    let write = workspace.write(43).unwrap();
    write
        .connection()
        .execute(
            "INSERT INTO saved_lists(owner_id,list_key,slug,name,revision,created_at,updated_at)
         VALUES(1,'list_earlier_arc','earlier-arc','Earlier arc',6,'created','updated')",
            [],
        )
        .unwrap();
    write.commit().unwrap();
    let before = workspace.read(43).unwrap();
    let revision = before.reference_revision().unwrap();
    let reference =
        atlas_index::test_support::reference_preservation_rows(before.connection()).unwrap();
    drop(before);

    initialize_workspace(workspace.path()).unwrap();
    let after = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(after.reference_revision().unwrap(), revision);
    let mut expected = reference;
    assert_eq!(expected.remove("party_members"), Some(vec![]));
    for table in [
        "characters",
        "party_character_memberships",
        "encounter_pc_characters",
        "character_creation_receipts",
        "encounter_creation_receipts",
        "encounter_tags",
    ] {
        expected.insert(table.into(), vec![]);
    }
    for list in expected.get_mut("saved_lists").unwrap() {
        list.push(rusqlite::types::Value::Integer(0));
    }
    expected.insert("encounter_adjustments".into(), vec![]);
    expect_new_reference_storage(&mut expected);
    assert_eq!(
        atlas_index::test_support::reference_preservation_rows(after.connection()).unwrap(),
        expected
    );
    let backup: serde_json::Value =
        serde_json::from_slice(&std::fs::read(archive_path(&workspace)).unwrap()).unwrap();
    assert_eq!(backup["version"], "1.1");
    let lists = backup["saved"]["owners"][0]["lists"].as_array().unwrap();
    assert!(lists.iter().any(|list| list["key"] == "list_earlier_arc"
        && list["revision"] == 6
        && list.get("archived").is_none()));
}

#[test]
fn schema_44_upgrade_preserves_active_participant_and_conditions() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(directory.path().join("workspace.sqlite")).unwrap();
    register_extensions().unwrap();
    workspace
        .migrate_history(
            atlas_storage::MigrationHistory {
                migrations: &RELEASE_HISTORY.migrations[..3],
                baseline_provenance: RELEASE_HISTORY.baseline_provenance,
            },
            |_| Ok(()),
        )
        .unwrap();
    let write = workspace.write(44).unwrap();
    write.connection().execute_batch(
        "INSERT INTO encounters(id,owner_id,encounter_key,slug,name,status,round_number,created_at,updated_at)
            VALUES(17,1,'migration-encounter','migration-encounter','Encounter','running',2,'before','before');
         INSERT INTO encounter_participants(id,encounter_id,participant_key,participant_kind,position,display_name,
            side,initiative,initiative_order,created_at,updated_at)
            VALUES(22,17,'actor','pc',1,'Hero','pc',15,1,'before','before');
         UPDATE encounters SET current_turn_participant_key='actor' WHERE id=17;
         INSERT INTO saved_lists(owner_id,list_key,slug,name,revision,created_at,updated_at,archived)
            VALUES(1,'archived-list','archived-list','Archived list',6,'before','before',1);
         INSERT INTO encounter_participant_conditions(id,participant_id,name,created_at,updated_at)
            VALUES(31,22,'GM condition','before','before');",
    ).unwrap();
    write.commit().unwrap();

    initialize_workspace(workspace.path()).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let backup: serde_json::Value =
        serde_json::from_slice(&std::fs::read(archive_path(&workspace)).unwrap()).unwrap();
    assert_eq!(backup["version"], "2.0");
    assert_eq!(
        sql_rows(
            read.connection(),
            "SELECT archived FROM saved_lists WHERE list_key='archived-list'"
        ),
        vec![vec![rusqlite::types::Value::Integer(1)]]
    );
    let current = sql_rows(read.connection(),
        "SELECT current_turn_participant_key, round_number, p.id, c.id, c.name
         FROM encounters e JOIN encounter_participants p ON p.participant_key=e.current_turn_participant_key
         JOIN encounter_participant_conditions c ON c.participant_id=p.id");
    use rusqlite::types::Value::{Integer, Text};
    assert_eq!(
        current,
        vec![vec![
            Text("actor".into()),
            Integer(2),
            Integer(22),
            Integer(31),
            Text("GM condition".into())
        ]]
    );
}

fn publish_schema_42_reference_fixture(
    workspace: &Workspace,
    input: &atlas_index::IndexBuildInput,
) {
    // Supply the current publisher's empty targets during fixture construction,
    // then remove them before testing the authentic schema 42 table inventory.
    let projection_tables = [
        "background_projection",
        "ancestry_projection",
        "class_projection",
    ];
    {
        let write = workspace.write(42).unwrap();
        for table in projection_tables {
            write
                .connection()
                .execute_batch(&format!("CREATE TABLE {table}(root_record_id INTEGER)"))
                .unwrap();
        }
        for schema in [
            include_str!("../../atlas-index/src/record_progression.sql"),
            include_str!("../../atlas-index/src/progression_edges.sql"),
            include_str!("../../atlas-index/src/progression_outcomes.sql"),
            include_str!("../../atlas-index/src/prepared_progression.sql"),
            include_str!("../../atlas-index/src/progression_contributors.sql"),
            include_str!("../../atlas-index/src/spell_benefits.sql"),
        ] {
            write.connection().execute_batch(schema).unwrap();
        }
        write.commit().unwrap();
    }
    atlas_index::test_support::publish_input_in(workspace, 42, input).unwrap();
    let write = workspace.write(42).unwrap();
    for table in projection_tables.into_iter().chain([
        "record_progression",
        "progression_edges",
        "progression_outcomes",
    ]) {
        let count: usize = write
            .connection()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
        write
            .connection()
            .execute_batch(&format!("DROP TABLE {table}"))
            .unwrap();
    }
    write.commit().unwrap();
}

#[test]
fn schema_42_vector_bytes_and_generation_survive_upgrade() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    let input = atlas_search::test_support::input_with_both_profiles(vec![
        atlas_search::test_support::record(
            "actors",
            "Actor",
            serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","name":"Goblin","type":"npc","system":{"traits":{"value":["goblin"]}}}),
        ),
    ]);
    publish_schema_42_reference_fixture(&workspace, &input);
    let read = workspace.read(42).unwrap();
    let vectors = occurrence_vector_bits(read.connection());
    assert_eq!(vectors.len(), 2);
    let revision = read.reference_revision().unwrap();
    drop(read);
    initialize_workspace(workspace.path()).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(occurrence_vector_bits(read.connection()), vectors);
    assert_eq!(read.reference_revision().unwrap(), revision);
}

#[test]
fn schema_54_upgrade_rebuilds_cast_actions_from_stored_forms() {
    use serde_json::json;

    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(directory.path().join("workspace.sqlite")).unwrap();
    register_extensions().unwrap();
    let previous_history = release_history_through(54);
    workspace
        .migrate_history(previous_history, |_| Ok(()))
        .unwrap();
    assert_eq!(
        workspace.check_migration_history(previous_history).unwrap(),
        54
    );

    // Use the current fixture publisher, then restore the previous schema and
    // reference versions before entering the normal workspace upgrade path.
    let write = workspace.write(54).unwrap();
    for schema in [
        include_str!("../../atlas-index/src/spell_cast_actions.sql"),
        include_str!("../../atlas-index/src/progression_edges.sql"),
        include_str!("../../atlas-index/src/progression_outcomes.sql"),
        include_str!("../../atlas-index/src/prepared_progression.sql"),
        include_str!("../../atlas-index/src/progression_contributors.sql"),
        include_str!("../../atlas-index/src/spell_benefits.sql"),
    ] {
        write.connection().execute_batch(schema).unwrap();
    }
    write.commit().unwrap();
    let input = atlas_search::test_support::input_with_both_profiles(vec![
        atlas_search::test_support::record(
            "items",
            "Item",
            json!({
                "_id":"cccccccccccccccc","name":"Mixed cast","type":"spell",
                "system":{"time":{"value":"2 rounds"},"overlays":{
                    "short":{"overlayType":"override","system":{"time":{"value":"2"}}}
                }}
            }),
        ),
    ]);
    atlas_index::test_support::publish_input_in(&workspace, 54, &input).unwrap();
    let write = workspace.write(54).unwrap();
    write
        .connection()
        .execute_batch(
            "DROP TABLE spell_filter_cast_actions;
         DROP TABLE progression_outcomes;
         DROP TABLE progression_edges;
         DROP TABLE record_progression;
         CREATE TABLE record_progression(record_id INTEGER PRIMARY KEY REFERENCES records(record_id) ON DELETE CASCADE,
           requirements_json TEXT,ancestry_access_json TEXT) STRICT;
         ALTER TABLE spell_projection DROP COLUMN cast_actions_state;
         INSERT INTO saved_lists(owner_id,list_key,slug,name,created_at,updated_at)
             VALUES(1,'retained-list','retained','Retained list','before','before');",
        )
        .unwrap();
    let mut prior_context = input.context.clone();
    prior_context.query_catalog_version = 21;
    prior_context.query_projection_version = "authored-query/v7".into();
    write.connection().execute(
        "UPDATE artifact_context SET query_catalog_sha256=zeroblob(32),context_json=?1,context_hash=?2",
        [serde_json::to_string(&prior_context).unwrap(), prior_context.sha256().unwrap()],
    ).unwrap();
    write.commit().unwrap();

    let read = workspace.read(54).unwrap();
    let vectors = occurrence_vector_bits(read.connection());
    let legacy_sql = "SELECT casting_form FROM spell_projection WHERE casting_form='two_rounds'";
    let legacy_facts = sql_rows(read.connection(), legacy_sql);
    assert_eq!(legacy_facts.len(), 1);
    assert_eq!(vectors.len(), 2);
    drop(read);

    initialize_workspace(workspace.path()).unwrap();
    assert!(workspace.check_migration_history(previous_history).is_err());
    WorkspaceArchive::read(std::fs::File::open(archive_path(&workspace)).unwrap()).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(
        atlas_index::classify_reference_upgrade(read.connection()).unwrap(),
        atlas_index::ReferenceUpgrade::QueryProjections
    );
    drop(read);
    assert!(
        atlas_index::ensure_reference_projections(&workspace, WORKSPACE_SCHEMA_VERSION).unwrap()
    );

    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let connection = read.connection();
    assert_eq!(
        sql_rows(
            connection,
            "SELECT value FROM spell_filter_cast_actions WHERE matches=1 ORDER BY value"
        ),
        vec![
            vec![String::from("longer").into()],
            vec![String::from("two_actions").into()]
        ]
    );
    assert_eq!(sql_rows(connection, legacy_sql), legacy_facts);
    assert_eq!(occurrence_vector_bits(connection), vectors);
    assert_eq!(
        sql_rows(
            connection,
            "SELECT name FROM saved_lists WHERE list_key='retained-list'"
        ),
        vec![vec![String::from("Retained list").into()]]
    );
}

#[test]
fn workspace_upgrade_checks_source_context_and_keeps_migration_atomic() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    let original = workspace.read(42).unwrap();
    let ledger = sql_rows(original.connection(), LEDGER);
    let revision = original.reference_revision().unwrap();
    drop(original);

    let archive_file = archive_path(&workspace);
    std::fs::create_dir(&archive_file).unwrap();
    assert!(
        initialize_workspace(workspace.path())
            .unwrap_err()
            .to_string()
            .contains("could not capture upgrade archive")
    );
    std::fs::remove_dir(&archive_file).unwrap();

    let write = workspace.write(42).unwrap();
    write
        .connection()
        .execute("UPDATE artifact_context SET context_json='{}'", [])
        .unwrap();
    write.commit().unwrap();
    assert!(
        initialize_workspace(workspace.path())
            .unwrap_err()
            .to_string()
            .contains("stored context checksum mismatch")
    );
    WorkspaceArchive::read(std::fs::File::open(&archive_file).unwrap()).unwrap();
    let original = workspace.read(42).unwrap();
    assert_eq!(original.reference_revision().unwrap(), revision);
    assert_eq!(sql_rows(original.connection(), LEDGER), ledger);
    assert_eq!(
        sql_rows(
            original.connection(),
            "SELECT name FROM sqlite_schema WHERE name IN ('workspace_settings','trait_references')"
        ),
        vec![vec![rusqlite::types::Value::Text(
            "trait_references".into()
        )]]
    );
}

#[test]
fn schema_42_authenticates_the_ledger_before_capturing() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    let write = workspace.write(42).unwrap();
    write
        .connection()
        .execute("UPDATE schema_migrations SET checksum=?", ["0".repeat(64)])
        .unwrap();
    write.commit().unwrap();
    let archive_file = archive_path(&workspace);
    std::fs::write(&archive_file, "retained archive").unwrap();
    let error = initialize_workspace(workspace.path()).unwrap_err();
    assert!(
        error.to_string().contains("applied migration 42 differs"),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(archive_file).unwrap(),
        "retained archive"
    );
    assert!(workspace.read(42).is_ok());
}

#[test]
fn migration_retains_recognized_retired_proofs() {
    for legacy in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let workspace = schema_42(&directory.path().join("workspace.sqlite"));
        let write = workspace.write(42).unwrap();
        let c = write.connection();
        let proofs = sql_rows(
            c,
            "SELECT * FROM reference_component_digests ORDER BY record_id",
        );
        if legacy {
            let mut context = atlas_index::read_stored_reference_context(c)
                .unwrap()
                .unwrap();
            context.source_contract =
                "6bf64da835272af22c53db729cb28d18a87e8dee999c11b154fb3e772befdeb8".into();
            c.execute(
                "UPDATE artifact_context SET context_json=?,context_hash=?",
                rusqlite::params![
                    serde_json::to_string(&context).unwrap(),
                    context.sha256().unwrap()
                ],
            )
            .unwrap();
        }
        write.commit().unwrap();
        initialize_workspace(workspace.path()).unwrap();
        let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
        assert_eq!(
            atlas_index::classify_reference_upgrade(read.connection()).unwrap(),
            atlas_index::ReferenceUpgrade::SourceReplacement
        );
        assert_eq!(
            sql_rows(
                read.connection(),
                "SELECT * FROM reference_component_digests ORDER BY record_id"
            ),
            proofs
        );
        WorkspaceArchive::read(std::fs::File::open(archive_path(&workspace)).unwrap()).unwrap();
    }
}

#[test]
fn schema_42_rejects_corruption_under_the_current_source_contract() {
    let input = atlas_search::test_support::input_with_both_profiles(vec![
        atlas_search::test_support::record(
            "actions",
            "Item",
            serde_json::json!({
                "_id": "aaaaaaaaaaaaaaaa",
                "name": "Demoralize",
                "type": "action",
                "system": {"traits": {"value": ["auditory", "emotion", "fear", "mental"]}}
            }),
        ),
    ]);
    for (corrupt, expected_error) in [
        (
            "UPDATE trait_members SET source_label='corrupt label'",
            "trait memberships differ",
        ),
        (
            "UPDATE record_bodies SET snapshot=X'00'",
            "Repair the reference data",
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let workspace = schema_42(&directory.path().join("workspace.sqlite"));
        publish_schema_42_reference_fixture(&workspace, &input);
        let write = workspace.write(42).unwrap();
        let ledger = sql_rows(write.connection(), LEDGER);
        let revision = write.reference_revision().unwrap();
        assert!(write.connection().execute(corrupt, []).unwrap() > 0);
        write.commit().unwrap();
        let error = initialize_workspace(workspace.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected_error), "{error}");
        let read = workspace.read(42).unwrap();
        assert_eq!(read.reference_revision().unwrap(), revision);
        assert_eq!(sql_rows(read.connection(), LEDGER), ledger);
        WorkspaceArchive::read(std::fs::File::open(archive_path(&workspace)).unwrap()).unwrap();
    }
}

#[test]
fn schema_41_is_refused_before_capture() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = load_fixture(
        &directory.path().join("workspace.sqlite"),
        include_bytes!("../tests/fixtures/schema-41.sqlite.gz"),
    );
    let original = std::fs::read(workspace.path()).unwrap();
    let error = initialize_workspace(workspace.path()).unwrap_err();
    assert!(
        error.to_string().contains("must be upgraded to schema 42"),
        "{error}"
    );
    assert_eq!(std::fs::read(workspace.path()).unwrap(), original);
    assert!(!archive_path(&workspace).exists());
    assert!(!workspace.upgrade_backup_path().exists());
}

#[test]
fn domain_fixture_has_the_runtime_release_schema_and_ledger() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = initialize_workspace(directory.path().join("runtime.sqlite")).unwrap();
    let domain =
        atlas_index::test_support::initialize_workspace(directory.path().join("domain.sqlite"))
            .unwrap();
    let runtime = runtime.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(
        runtime
            .connection()
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name GLOB 'encounter*'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        18,
    );
    let domain = domain.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let schema = "SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name";
    assert_eq!(
        sql_rows(runtime.connection(), schema),
        sql_rows(domain.connection(), schema)
    );
    assert_eq!(
        sql_rows(runtime.connection(), LEDGER),
        sql_rows(domain.connection(), LEDGER)
    );
}

fn workspace_at_schema(path: &Path, version: u32) -> Workspace {
    register_extensions().unwrap();
    let workspace = Workspace::at(path).unwrap();
    let migrations = RELEASE_HISTORY
        .migrations
        .split_at(
            RELEASE_HISTORY
                .migrations
                .partition_point(|step| step.version <= version),
        )
        .0;
    workspace
        .migrate_history(
            MigrationHistory {
                migrations,
                ..RELEASE_HISTORY
            },
            |_| Ok(()),
        )
        .unwrap();
    workspace
}

#[test]
fn schema_45_upgrade_captures_party_before_reference_tables_exist() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = workspace_at_schema(&directory.path().join("workspace.sqlite"), 45);
    let write = workspace.write(45).unwrap();
    write.connection().execute_batch(
        "INSERT INTO parties(owner_id,party_key,name,revision) VALUES(1,'stable-party','Party',2);
         INSERT INTO party_members(member_key,party_key,position,name,level)
             VALUES('stable-member','stable-party',0,'PC',7);",
    ).unwrap();
    write.commit().unwrap();

    initialize_workspace(workspace.path()).unwrap();
    let backup: serde_json::Value =
        serde_json::from_slice(&std::fs::read(archive_path(&workspace)).unwrap()).unwrap();
    assert_eq!(backup["version"], "1.1");
    assert_eq!(
        backup["saved"]["owners"][0]["parties"][0]["members"][0]["key"],
        "stable-member"
    );
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let store = atlas_local_state::LocalStateRead::for_local(&read).unwrap();
    let party = store.parties().get("stable-party").unwrap();
    assert_eq!(party.revision, 2);
    assert_eq!(party.members[0].level, Some(7));
    assert!(
        store
            .characters()
            .get("stable-member")
            .unwrap()
            .reference
            .is_none()
    );
}

#[test]
fn schema_46_promotes_party_members_and_preserves_encounter_state() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = workspace_at_schema(&directory.path().join("workspace.sqlite"), 46);
    let write = workspace.write(46).unwrap();
    let ledger = sql_rows(write.connection(), LEDGER);
    write
        .connection()
        .execute_batch(
            "INSERT INTO parties(party_key,owner_id,name,revision) VALUES('old-party',1,'Party',2);
         INSERT INTO party_members(member_key,party_key,position,name,level)
         VALUES('old-pc','old-party',0,'Same name',7),('other-pc','old-party',1,'Same name',NULL);",
        )
        .unwrap();
    let state = atlas_local_state::LocalStateWrite::for_local(&write).unwrap();
    let key = "existing-fight";
    write
        .connection()
        .execute(
            "INSERT INTO encounters(owner_id,encounter_key,slug,name,status,created_at,updated_at)
         VALUES(1,?1,?1,'Existing fight','complete','before','before')",
            [key],
        )
        .unwrap();
    let pc = state
        .encounters()
        .add_participant(key, old_combatant())
        .unwrap();
    let adjustment = atlas_local_state::EncounterAdjustment {
        adjustment_key: "gm-armor".into(),
        target: atlas_domain::AdjustmentTarget::ArmorClass,
        name: "Armor loss".into(),
        amount: -2,
        modifier_type: atlas_domain::AdjustmentModifierType::Stacks,
        timing: None,
    };
    let adjustment_intent = serde_json::json!({"action": "gm_adjustment"});
    write.connection().execute(
        "INSERT INTO encounter_adjustments(participant_key,adjustment_key,payload_json,position)
         VALUES (?1,'gm-armor',?2,1)",
        rusqlite::params![pc.participant_key, serde_json::json!({"version":1,"payload":adjustment}).to_string()],
    ).unwrap();
    write.connection().execute(
        "INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,receipt_json)
         SELECT id,'event','gm-adjustment',?2,?3 FROM encounters WHERE encounter_key=?1",
        rusqlite::params![key, adjustment_intent.to_string(), serde_json::json!({"version":1,"payload":{
            "encounter_key":key,"request_id":"gm-adjustment","added_condition_ids":[],"outcomes":[],"pending":[]
        }}).to_string()],
    ).unwrap();
    write.commit().unwrap();
    initialize_workspace(workspace.path()).unwrap();
    let mut backup: serde_json::Value =
        serde_json::from_slice(&std::fs::read(archive_path(&workspace)).unwrap()).unwrap();
    assert_eq!(backup["version"], "3.0");
    let migrated = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let applied = sql_rows(migrated.connection(), LEDGER);
    assert_eq!(
        applied.len(),
        ledger.len() + (WORKSPACE_SCHEMA_VERSION - 46) as usize
    );
    assert_eq!(applied[..ledger.len()], ledger);
    assert_eq!(
        applied[ledger.len()][0],
        rusqlite::types::Value::Integer(47)
    );
    assert_eq!(
        applied.last().unwrap()[0],
        rusqlite::types::Value::Integer(i64::from(WORKSPACE_SCHEMA_VERSION))
    );

    let state = atlas_local_state::LocalStateRead::for_local(&migrated).unwrap();
    let party = state.parties().get("old-party").unwrap();
    assert_eq!(party.revision, 2);
    assert_eq!(
        party
            .members
            .iter()
            .map(|member| (member.character_key.as_str(), member.level))
            .collect::<Vec<_>>(),
        [("old-pc", Some(7)), ("other-pc", None)]
    );
    assert!(
        state
            .characters()
            .get("old-pc")
            .unwrap()
            .reference
            .is_none()
    );
    assert!(
        state
            .characters()
            .encounter_character(key, &pc.participant_key)
            .unwrap()
            .is_none()
    );
    let saved = state
        .encounters()
        .get_with_participants(key)
        .unwrap()
        .unwrap();
    assert_eq!(saved.participants[0].current_hp, Some(23));
    assert_eq!(saved.participants[0].initiative, Some(12));
    assert_eq!(saved.participants[0].display_name, "Old combat name");
    assert_eq!(
        saved.participants[0].adjustments.as_slice(),
        std::slice::from_ref(&adjustment)
    );
    assert!(
        state
            .encounters()
            .condition_event_receipt(key, "gm-adjustment", &adjustment_intent)
            .unwrap()
            .is_some()
    );
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let add_turn_receipt = "INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,boundary_key) SELECT id,'turn',?2,'{}','migration-test-boundary' FROM encounters WHERE encounter_key=?1";
    write
        .connection()
        .execute(add_turn_receipt, [key, "first-turn-receipt"])
        .unwrap();
    let duplicate_boundary = write
        .connection()
        .execute(add_turn_receipt, [key, "second-turn-receipt"])
        .unwrap_err();
    assert_eq!(
        duplicate_boundary.sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    );
    drop(write);
    // The release upgrade has no member-owned reference tables. A preview archive
    // can still carry the earlier member-owned links in its version 3 payload.
    backup["saved"]["owners"][0]["pc"] = serde_json::json!({
        "members": [{
            "member_key": "old-pc",
            "reference": {"abilities": [{
                "key": "a".repeat(64), "kind": "feat", "label": "Selected feat",
                "choice": "Chosen option", "automatic": null, "ambiguous": false,
                "manual": "feats:testfeat00000001"
            }]}
        }],
        "associations": [{"participant_key": pc.participant_key, "member_key": "old-pc"}]
    });
    backup["saved"]["references"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "key": "feats:testfeat00000001",
            "last_known_name": "Selected feat"
        }));
    let mut duplicate = backup.clone();
    let references = duplicate["saved"]["owners"][0]["pc"]["members"]
        .as_array_mut()
        .unwrap();
    references.push(references[0].clone());
    assert!(
        WorkspaceArchive::read(duplicate.to_string().as_bytes())
            .err()
            .is_some_and(|message| message.contains("duplicate legacy PC reference"))
    );
    let target = initialize_workspace(directory.path().join("restore-preview.sqlite")).unwrap();
    let target = runtime(&target);
    let preflight = target.preflight_workspace_restore().unwrap();
    target
        .restore_workspace_archive(
            &WorkspaceArchive::read(backup.to_string().as_bytes()).unwrap(),
            &preflight,
            false,
        )
        .unwrap();
    let read = target.read_state().unwrap();
    let restored = read
        .local_state()
        .unwrap()
        .encounters()
        .get_with_participants(key)
        .unwrap()
        .unwrap();
    assert_eq!(restored.participants[0].adjustments, [adjustment]);
    let state = read.local_state().unwrap();
    let reference = state.characters().get("old-pc").unwrap().reference.unwrap();
    let ability = &reference.abilities[0];
    assert_eq!(ability.choice.as_deref(), Some("Chosen option"));
    assert_eq!(
        ability.manual.as_ref().unwrap().to_string(),
        "feats:testfeat00000001"
    );
    assert_eq!(
        state
            .characters()
            .encounter_character(key, &pc.participant_key)
            .unwrap()
            .as_deref(),
        Some("old-pc")
    );
}

#[test]
fn schema_47_upgrade_keeps_legacy_archive_shape_and_character_history() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    workspace
        .migrate_history(
            MigrationHistory {
                migrations: &RELEASE_HISTORY.migrations[..RELEASE_HISTORY
                    .migrations
                    .partition_point(|m| m.version <= 47)],
                ..RELEASE_HISTORY
            },
            |_| Ok(()),
        )
        .unwrap();
    let write = workspace.write(47).unwrap();
    write.connection().execute_batch(
        r#"INSERT INTO characters(character_key,owner_id,name,level,revision,reference_payload)
            VALUES('kept-character',1,'Kept Character',7,3,'{"abilities":[]}');
           INSERT INTO character_creation_receipts(owner_id,request_id,intent_digest,character_key)
            VALUES(1,'old-import','aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','kept-character');"#,
    ).unwrap();
    write.commit().unwrap();
    let read = workspace.read(47).unwrap();
    let revision = read.reference_revision().unwrap();
    let corpus = sql_rows(read.connection(), TRAITS);
    drop(read);

    initialize_workspace(workspace.path()).unwrap();
    assert!(workspace.read(47).is_err());
    let upgraded = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(upgraded.reference_revision().unwrap(), revision);
    assert_eq!(sql_rows(upgraded.connection(), TRAITS), corpus);
    let chars = atlas_local_state::LocalStateRead::for_local(&upgraded)
        .unwrap()
        .characters();
    assert!(
        chars
            .pathbuilder_source("kept-character")
            .unwrap()
            .is_none()
    );

    let before = std::fs::read(archive_path(&workspace)).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(saved["version"], "4.0");
    assert_eq!(
        saved["saved"]["owners"][0]["pc"],
        serde_json::json!({
            "characters": [{
                "character_key": "kept-character", "name": "Kept Character", "level": 7,
                "revision": 3, "reference": {"abilities":[]}
            }],
            "creation_receipts": [{
                "request_id": "old-import", "intent_digest": "a".repeat(64), "character_key": "kept-character"
            }]
        })
    );
    assert_eq!(
        archived_json(WorkspaceArchive::capture(&upgraded).unwrap()),
        saved
    );
    let restored = WorkspaceArchive::read(before.as_slice()).unwrap();
    let destination = initialize_workspace(directory.path().join("restored.sqlite")).unwrap();
    let destination = runtime(&destination);
    let preflight = destination.preflight_workspace_restore().unwrap();
    destination
        .restore_workspace_archive(&restored, &preflight, false)
        .unwrap();
    assert_eq!(
        archived_json(destination.capture_workspace_archive().unwrap()),
        saved
    );
}

fn old_combatant() -> atlas_local_state::AddEncounterParticipant {
    atlas_local_state::AddEncounterParticipant {
        level_override: Some(7),
        spell_resources: vec![],
        participant_variant: atlas_local_state::ParticipantVariant::Normal,
        hp_origin: atlas_local_state::ParticipantHpOrigin::Explicit,
        variant_origin: atlas_local_state::ParticipantVariantOrigin::Explicit,
        record_key: None,
        participant_kind: atlas_local_state::ParticipantKind::Pc,
        display_name: "Old combat name".into(),
        record_title_snapshot: None,
        record_kind_snapshot: None,
        side: atlas_local_state::ParticipantSide::Pc,
        initiative: Some(12),
        max_hp: Some(35),
        current_hp: Some(23),
        temporary_hp: 0,
        note: None,
    }
}

#[test]
fn schema_48_upgrade_preserves_all_receipts_and_boundary_children() {
    use atlas_local_state::LocalStateWrite;
    let directory = tempfile::tempdir().unwrap();
    let workspace = workspace_at_schema(&directory.path().join("workspace.sqlite"), 48);
    let write = workspace.write(48).unwrap();
    let ledger = sql_rows(write.connection(), LEDGER);
    let encounters = LocalStateWrite::for_local(&write).unwrap().encounters();
    let key = "migration";
    write
        .connection()
        .execute(
            "INSERT INTO encounters(owner_id,encounter_key,slug,name,status,created_at,updated_at)
         VALUES(1,?1,?1,'Migration','archived','before','before')",
            [key],
        )
        .unwrap();
    let actor = encounters.add_participant(key, old_combatant()).unwrap();
    let pc = &actor.participant_key;
    let intent = serde_json::json!({"turn":"next"});
    let digest = serde_json::json!({"digest": "a".repeat(64)});
    let start_id = "start:old-boundary";
    let frozen = serde_json::json!({"version":1,"payload":{
        "boundary_key":"old-boundary","next_participant_key":pc, "snapshot":{
            "encounter":{"revision":1,"encounter_key":key,"slug":key,"name":"Migration","status":"running",
                "round_number":1,"created_at":"before","updated_at":"before"},
            "participants":[actor]
        }
    }});
    let db = write.connection();
    db.execute("INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,boundary_key)
        VALUES (1,'turn','old-turn',?1,'old-boundary')", [intent.to_string()]).unwrap();
    db.execute("INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,receipt_json)
        VALUES (1,'event',?1,?2,?3)", rusqlite::params![start_id,intent.to_string(),
        serde_json::json!({"version":1,"payload":{"encounter_key":key,"request_id":start_id,
            "added_condition_ids":[],"outcomes":[],"pending":[]}}).to_string()]).unwrap();
    db.execute("INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,receipt_json)
        VALUES (1,'pc_addition','add-pc',?1,?2)", rusqlite::params![digest.to_string(),
        serde_json::json!({"version":1,"payload":{"characters":["historical-character"],"participants":[pc]}}).to_string()]).unwrap();
    db.execute("INSERT INTO encounter_boundary_claims(encounter_id,participant_key,round_number,kind,scope_key,request_id)
        VALUES (1,?1,1,'turn_start','turn-start',?2)", [pc.as_str(),start_id]).unwrap();
    db.execute(
        "INSERT INTO encounter_outgoing_turns(encounter_id,request_id,payload_json,requires_review)
        VALUES (1,'old-turn',?1,1)",
        [frozen.to_string()],
    )
    .unwrap();
    let tables = [
        "SELECT * FROM encounter_command_receipts ORDER BY encounter_id,family,request_id",
        "SELECT * FROM encounter_boundary_claims",
        "SELECT encounter_id,request_id,requires_review,receipt_family FROM encounter_outgoing_turns",
        "SELECT * FROM pragma_index_list('encounter_command_receipts') ORDER BY name",
    ];
    let rows = tables.map(|query| sql_rows(write.connection(), query));
    assert_eq!((rows[0].len(), rows[1].len(), rows[2].len()), (3, 1, 1));
    write.commit().unwrap();

    initialize_workspace(workspace.path()).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let applied = sql_rows(read.connection(), LEDGER);
    assert_eq!(
        applied.len(),
        ledger.len() + (WORKSPACE_SCHEMA_VERSION - 48) as usize
    );
    assert_eq!(applied[..ledger.len()], ledger);
    assert_eq!(tables.map(|query| sql_rows(read.connection(), query)), rows);
    assert!(sql_rows(read.connection(), "PRAGMA foreign_key_check").is_empty());
    let backup = std::fs::read(archive_path(&workspace)).unwrap();
    let mut original: serde_json::Value = serde_json::from_slice(&backup).unwrap();
    let old = &mut original["saved"]["owners"][0]["encounters"][0];
    for (pointer, phase, archived) in [
        ("/snapshot/encounter", "archived", true),
        ("/outgoing/turn/snapshot/encounter", "running", false),
    ] {
        let root = old.pointer_mut(pointer).unwrap().as_object_mut().unwrap();
        assert_eq!(root.remove("status").unwrap(), phase);
        assert!(root.insert("archived".into(), archived.into()).is_none());
    }
    original["version"] = "7.0".into();
    assert_eq!(
        archived_json(WorkspaceArchive::capture(&read).unwrap()),
        original
    );
    drop(read);
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let encounters = LocalStateWrite::for_local(&write).unwrap().encounters();
    assert!(
        encounters
            .condition_event_receipt(key, start_id, &intent)
            .unwrap()
            .is_some()
    );
    assert!(
        encounters
            .pc_addition_receipt(key, "add-pc", &[Some(&digest)])
            .unwrap()
            .is_some()
    );
    assert!(
        !encounters
            .record_addition_committed(key, start_id, &intent)
            .unwrap()
    );
    encounters
        .save_record_addition_receipt(key, start_id, &intent)
        .unwrap();
    let doc = encounters.export_document(key).unwrap();
    let copy = encounters
        .import_document(doc, Some("copied".into()))
        .unwrap()
        .encounter_key;
    let copied_start = format!(
        "start:{}",
        encounters
            .latest_outgoing_turn(&copy)
            .unwrap()
            .unwrap()
            .boundary_key
    );
    assert_ne!(copied_start, start_id);
    assert!(
        encounters
            .condition_event_receipt(&copy, &copied_start, &intent)
            .unwrap()
            .is_some()
    );
    assert!(
        encounters
            .record_addition_committed(&copy, start_id, &intent)
            .unwrap()
    );
    assert!(
        !encounters
            .record_addition_committed(&copy, &copied_start, &intent)
            .unwrap()
    );
}

#[test]
fn schema_50_rejects_corrupt_frozen_membership_before_replacing_backup_or_live_state() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = workspace_at_schema(&directory.path().join("workspace.sqlite"), 50);
    let write = workspace.write(50).unwrap();
    let db = write.connection();
    db.execute_batch(
        "INSERT INTO encounters(id,owner_id,encounter_key,slug,name,status,created_at,updated_at)
         VALUES(1,1,'fight','fight','Fight','archived','before','before');
         INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,boundary_key)
         VALUES(1,'turn','old-turn','{}','old-boundary');",
    ).unwrap();
    write.commit().unwrap();
    let backup = archive_path(&workspace);
    std::fs::write(&backup, b"previous backup").unwrap();
    for (fields, version, expected_error) in [
        (
            r#""status":"complete","archived":true"#,
            1,
            "both status and archived",
        ),
        (
            r#""status":"complete","status":"archived""#,
            1,
            "duplicate encounter metadata field",
        ),
        (
            r#""archived":true,"archived":false"#,
            1,
            "duplicate encounter metadata field",
        ),
        (r#""status":"other""#, 1, "unknown variant"),
        (r#""revision_marker":1"#, 1, "missing field"),
        (r#""status":"complete""#, 2, "receipt version 2"),
    ] {
        // Build raw JSON so duplicate field names survive all the way to SQLite.
        let payload = r#"{"version":VERSION,"payload":{"boundary_key":"old-boundary","next_participant_key":null,
            "snapshot":{"encounter":{"revision":2,"encounter_key":"fight","slug":"fight","name":"Fight",
            FIELDS,"round_number":3,"created_at":"before","updated_at":"before"},"participants":[]}}}"#
            .replace("VERSION", &version.to_string()).replace("FIELDS", fields);
        let write = workspace.write(50).unwrap();
        write.connection().execute(
            "INSERT INTO encounter_outgoing_turns(encounter_id,request_id,payload_json,requires_review)
             VALUES(1,'old-turn',?1,0) ON CONFLICT(encounter_id) DO UPDATE SET payload_json=excluded.payload_json",
            [&payload],
        ).unwrap();
        write.commit().unwrap();
        let error = initialize_workspace(workspace.path())
            .unwrap_err()
            .to_string();
        assert!(error.to_lowercase().contains(expected_error), "{error}");
        assert_eq!(std::fs::read(&backup).unwrap(), b"previous backup");
        // The SQL guard must also roll back when another ledger consumer has its own capture step.
        assert!(
            workspace
                .migrate_history_with_capture(RELEASE_HISTORY, |_| Ok(()), |_| Ok(()))
                .is_err()
        );
        let old = workspace.read(50).unwrap();
        let (phase, frozen): (String,String) = old.connection().query_row(
            "SELECT e.status,t.payload_json FROM encounters e JOIN encounter_outgoing_turns t ON e.id=t.encounter_id",
            [], |row| Ok((row.get(0)?,row.get(1)?)),
        ).unwrap();
        assert_eq!(phase, "archived");
        assert_eq!(frozen, payload);
    }
}

#[test]
fn schema_56_moves_only_generated_progression_relationships() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(55), |_| Ok(()))
        .unwrap();
    let write = workspace.write(55).unwrap();
    write.connection().execute_batch(
        "INSERT INTO saved_lists(owner_id,list_key,slug,name,revision,created_at,updated_at)
           VALUES(1,'list_graph_upgrade','graph-upgrade','Graph upgrade',3,'created','updated');
         INSERT INTO relationship_occurrences(record_id,owners_json,field_path,ordinal,origin,kind,resolution)
         SELECT record_id,'[]','/system/prerequisites',91,'structured','Prerequisite','unresolved' FROM records LIMIT 1;
         INSERT INTO relationship_occurrences(record_id,owners_json,field_path,ordinal,origin,kind,resolution)
         SELECT record_id,'[]','/system/items',92,'structured','FeatAccess','unresolved' FROM records LIMIT 1;
         INSERT INTO relationship_occurrences(record_id,owners_json,field_path,ordinal,origin,kind,resolution)
         SELECT record_id,'[]','/system/items',93,'structured','DeclaredGrant','unresolved' FROM records LIMIT 1;",
    ).unwrap();
    let declared: usize = write
        .connection()
        .query_row(
            "SELECT count(*) FROM relationship_occurrences WHERE kind='DeclaredGrant'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let legacy: usize = write.connection().query_row(
        "SELECT count(*) FROM relationship_occurrences WHERE kind IN ('Prerequisite','FeatAccess')",
        [], |row| row.get(0),
    ).unwrap();
    assert!(legacy >= 2 && declared >= 1);
    write.commit().unwrap();

    initialize_workspace(workspace.path()).unwrap();
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let connection = read.connection();
    assert_eq!(connection.query_row(
        "SELECT count(*) FROM relationship_occurrences WHERE kind IN ('Prerequisite','FeatAccess')",
        [], |row| row.get::<_, usize>(0),
    ).unwrap(), 0);
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM relationship_occurrences WHERE kind='DeclaredGrant'",
                [],
                |row| row.get::<_, usize>(0),
            )
            .unwrap(),
        declared
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT revision FROM saved_lists WHERE list_key='list_graph_upgrade'",
                [],
                |row| row.get::<_, u32>(0),
            )
            .unwrap(),
        3
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM progression_edges", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert!(archive_path(&workspace).is_file());
}

#[test]
fn schema_56_upgrade_adds_empty_tags_after_capturing_the_old_archive() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = workspace_at_schema(&directory.path().join("workspace.sqlite"), 56);
    let write = workspace.write(56).unwrap();
    write.connection().execute_batch(
        "INSERT INTO encounters(owner_id,encounter_key,slug,name,archived,round_number,revision,created_at,updated_at)
         VALUES(1,'enc_keep','keep','Keep',1,4,7,'created','updated');
         INSERT INTO saved_lists(owner_id,list_key,slug,name,created_at,updated_at)
         VALUES(1,'list_keep','keep','Keep','created','updated');
         INSERT INTO saved_list_tags(list_id,tag,created_at) SELECT id,'Prep','created' FROM saved_lists;",
    ).unwrap();
    write.commit().unwrap();
    let failure = workspace
        .migrate_history_with_capture(
            RELEASE_HISTORY,
            |snapshot| crate::workspace_archive::capture_upgrade_archive(&workspace, snapshot),
            |db| {
                assert!(sql_rows(db, "SELECT * FROM encounter_tags").is_empty());
                Err(atlas_storage::StorageError::Migration(
                    "injected rejection".into(),
                ))
            },
        )
        .unwrap_err();
    assert!(failure.to_string().contains("injected rejection"));
    let before = workspace.read(56).unwrap();
    assert!(
        sql_rows(
            before.connection(),
            "SELECT name FROM sqlite_schema WHERE name='encounter_tags'"
        )
        .is_empty()
    );
    let revision = before.reference_revision().unwrap();
    drop(before);
    let backup = std::fs::read(archive_path(&workspace)).unwrap();
    WorkspaceArchive::read(backup.as_slice()).unwrap();
    let original: serde_json::Value = serde_json::from_slice(&backup).unwrap();
    assert_eq!(original["version"], "7.0");
    assert!(
        original["saved"]["owners"][0]["encounters"][0]
            .get("tags")
            .is_none()
    );
    initialize_workspace(workspace.path()).unwrap();
    assert!(workspace.read(56).is_err());
    let after = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    assert_eq!(after.reference_revision().unwrap(), revision);
    let encounters = atlas_local_state::LocalStateRead::for_local(&after)
        .unwrap()
        .encounters();
    assert!(encounters.tags("enc_keep").unwrap().is_empty());
    let saved = encounters.get("enc_keep").unwrap().unwrap();
    assert!(saved.archived);
    assert_eq!((saved.round_number, saved.revision), (4, 7));
    assert_eq!(
        archived_json(WorkspaceArchive::capture(&after).unwrap()),
        original
    );
}

fn seed_saved_list(db: &rusqlite::Connection) {
    db.execute(
        "INSERT INTO saved_lists(owner_id,list_key,slug,name,revision,created_at,updated_at)
         VALUES(1,'list_progression','progression','Progression',3,'created','updated')",
        [],
    )
    .unwrap();
}

fn assert_check_failed(error: rusqlite::Error, case: &str) {
    assert_eq!(
        error.sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK,
        "{case}: {error}"
    );
}

#[test]
fn schema_58_keeps_record_edges_and_retires_only_the_old_grants() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = schema_42(&directory.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(57), |_| Ok(()))
        .unwrap();
    let write = workspace.write(57).unwrap();
    let db = write.connection();
    db.execute_batch(
        "INSERT INTO progression_edges(kind,owner_record_id,source_subject,target_record_id,field_path,occurrence_path,ordinal)
         SELECT 'prerequisite',record_id,'subject',record_id,'/system/prerequisites','/0',0 FROM records LIMIT 1;
         INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,mechanism_json,ordinal)
         SELECT 'feat_access',min(record_id),min(record_id),max(record_id),'/system/items','{}',0 FROM records;
         INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_subject,field_path,ordinal)
         SELECT 'skill_grant',record_id,record_id,'subject','/system/rules/0',1 FROM records LIMIT 1;"
    ).unwrap();
    let retained="SELECT edge_id,kind,owner_record_id,source_record_id,source_subject,target_record_id,
            referenced_record_id,field_path,occurrence_path,ordinal,mechanism_json FROM progression_edges
            WHERE kind IN ('prerequisite','feat_access') ORDER BY edge_id";
    let before = sql_rows(db, retained);
    assert_eq!(before.len(), 2);
    seed_saved_list(db);
    let saved = sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key");
    write.commit().unwrap();

    workspace
        .migrate_history(release_history_through(58), |_| Ok(()))
        .unwrap();
    assert!(workspace.read(57).is_err());
    let read = workspace.read(58).unwrap();
    let db = read.connection();
    assert_eq!(sql_rows(db, retained), before);
    assert_eq!(
        sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key"),
        saved
    );
    assert!(sql_rows(db, "SELECT * FROM progression_outcomes").is_empty());
    assert!(
        sql_rows(
            db,
            "SELECT * FROM progression_edges WHERE kind='skill_grant'"
        )
        .is_empty()
    );
    assert!(sql_rows(db, "PRAGMA foreign_key_check").is_empty());
    drop(read);
    let write = workspace.write(58).unwrap();
    for rank in 0..=5 {
        let inserted=write.connection().execute(
            "INSERT INTO progression_outcomes(owner_record_id,ordinal,field_path,target_subject,operation,subject,rank,selection,duration,timing)
             SELECT record_id,?1,'/system/description/value','skill','proficiency_increase','skill',?1,'open','temporary','event' FROM records LIMIT 1",
            [rank]);
        if (1..=4).contains(&rank) {
            assert_eq!(inserted.unwrap(), 1);
        } else {
            assert_check_failed(inserted.unwrap_err(), &format!("rank {rank}"));
        }
    }
}

#[test]
fn schema_58_failure_after_edge_replacement_rolls_back_and_supports_retry_and_restore() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = schema_42(&dir.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(57), |_| Ok(()))
        .unwrap();
    let write = workspace.write(57).unwrap();
    seed_saved_list(write.connection());
    // Fail at the last index, after the old table has been dropped.
    write.connection().execute_batch(
        "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_subject,field_path,ordinal)
         SELECT 'skill_grant',record_id,record_id,'subject','/system/rules/0',1 FROM records LIMIT 1;
         CREATE INDEX progression_outcomes_proficiency ON records(name);"
    ).unwrap();
    let before = sql_rows(write.connection(), "SELECT * FROM progression_edges");
    assert_eq!(before.len(), 1);
    write.commit().unwrap();
    let failure = initialize_workspace(workspace.path()).err().unwrap();
    assert!(
        failure
            .to_string()
            .contains("progression_outcomes_proficiency"),
        "{failure}"
    );
    let archive =
        WorkspaceArchive::read(std::fs::File::open(archive_path(&workspace)).unwrap()).unwrap();
    let write = workspace.write(57).unwrap();
    assert_eq!(
        sql_rows(write.connection(), "SELECT * FROM progression_edges"),
        before
    );
    assert!(
        sql_rows(
            write.connection(),
            "SELECT name FROM sqlite_schema WHERE name='progression_outcomes'"
        )
        .is_empty()
    );
    write
        .connection()
        .execute_batch("DROP INDEX progression_outcomes_proficiency;")
        .unwrap();
    write.commit().unwrap();
    let upgraded = initialize_workspace(workspace.path()).unwrap();
    let restored = runtime(&initialize_workspace(dir.path().join("restore.sqlite")).unwrap());
    let preflight = restored.preflight_workspace_restore().unwrap();
    restored
        .restore_workspace_archive(&archive, &preflight, false)
        .unwrap();
    let recovered = archived_json(restored.capture_workspace_archive().unwrap());
    let list = &recovered["saved"]["owners"][0]["lists"][0];
    assert_eq!(list["key"], "list_progression");
    assert_eq!(list["revision"], 3);
    assert_eq!(
        archived_json(runtime(&upgraded).capture_workspace_archive().unwrap()),
        recovered
    );
}

#[test]
fn schema_59_replaces_all_lookup_addresses_atomically_and_preserves_saved_work() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = schema_42(&dir.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(58), |_| Ok(()))
        .unwrap();
    let write = workspace.write(58).unwrap();
    let db = write.connection();
    db.execute_batch(
        "DELETE FROM record_progression;
         INSERT INTO record_progression(record_id,requirements_json,ancestry_access_json)
         SELECT min(record_id),'[{}]','[]' FROM records;
         INSERT INTO record_progression(record_id,requirements_json)
         SELECT max(record_id),'[]' FROM records;
         INSERT INTO progression_edges(kind,owner_record_id,source_subject,target_record_id,field_path,occurrence_path,ordinal)
         SELECT 'prerequisite',record_id,'subject',record_id,'/system/prerequisites','/0',0 FROM records LIMIT 1;
         INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,mechanism_json,ordinal)
         SELECT 'feat_access',min(record_id),min(record_id),max(record_id),'/system/items','{}',0 FROM records;
         INSERT INTO progression_outcomes(owner_record_id,ordinal,field_path,target_subject,operation,subject,selection,duration,timing,binding_json)
         SELECT min(record_id),0,'/system/rules/0/uuid','target','deferred_grant','target','automatic','permanent','event','{}' FROM records;
         CREATE INDEX progression_award_address ON records(name);"
    ).unwrap();
    seed_saved_list(db);
    let saved = sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key");
    let ids = sql_rows(db, "SELECT * FROM record_identity ORDER BY id");
    let links = "SELECT edge_id,kind,owner_record_id,source_record_id,source_subject,target_record_id,mechanism_json FROM progression_edges ORDER BY edge_id";
    let retained = sql_rows(db, links);
    let bodies = sql_rows(db, "SELECT * FROM record_progression ORDER BY record_id");
    write.commit().unwrap();
    let failure = initialize_workspace(workspace.path()).err().unwrap();
    assert!(
        failure.to_string().contains("progression_award_address"),
        "{failure}"
    );
    let write = workspace.write(58).unwrap();
    let db = write.connection();
    assert_eq!(
        sql_rows(db, "SELECT * FROM record_progression ORDER BY record_id"),
        bodies
    );
    assert_eq!(sql_rows(db, links), retained);
    assert_eq!(
        sql_rows(db, "SELECT binding_json FROM progression_outcomes").len(),
        1
    );
    db.execute_batch("DROP INDEX progression_award_address;")
        .unwrap();
    write.commit().unwrap();

    initialize_workspace(workspace.path()).unwrap();
    assert!(archive_path(&workspace).is_file());
    assert!(workspace.read(58).is_err());
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let db = write.connection();
    assert_eq!(sql_rows(db, links), retained);
    assert_eq!(
        sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key"),
        saved
    );
    assert_eq!(
        sql_rows(db, "SELECT * FROM record_identity ORDER BY id"),
        ids
    );
    assert!(sql_rows(db, "SELECT * FROM progression_outcomes").is_empty());
    assert_eq!(sql_rows(db, "SELECT * FROM record_progression").len(), 1);
    assert_eq!(sql_rows(db,"SELECT * FROM record_progression WHERE part=0 AND requirements_json='[{}]' AND ancestry_access_json IS NULL").len(),1);
    for invalid in ["null", "{}", "[]", "false", "broken"] {
        let error = db
            .execute("UPDATE record_progression SET choices_json=?", [invalid])
            .unwrap_err();
        if invalid == "broken" {
            assert!(error.to_string().contains("malformed JSON"), "{error}");
        } else {
            assert_check_failed(error, invalid);
        }
    }
    assert_check_failed(
        db.execute("UPDATE record_progression SET part=1", [])
            .unwrap_err(),
        "grant without payload",
    );
    assert!(sql_rows(db, "PRAGMA foreign_key_check").is_empty());
}

#[test]
fn schema_60_preserves_unbound_awards_and_saved_work_on_rollback_and_retry() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = schema_42(&dir.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(59), |_| Ok(()))
        .unwrap();
    let write = workspace.write(59).unwrap();
    let db = write.connection();
    db.execute_batch("INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,ordinal,role,lane,grant_part,step_index,effect_index,member_index)
        SELECT 'award',min(record_id),min(record_id),max(record_id),'/system/rules/0/uuid',0,'offers','outcome',1,0,0,-1 FROM records;
        CREATE INDEX progression_awards_contributed_by ON records(name);").unwrap();
    seed_saved_list(db);
    let saved = sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key");
    let ids = sql_rows(db, "SELECT * FROM record_identity ORDER BY id");
    write.commit().unwrap();
    let failure = initialize_workspace(workspace.path()).err().unwrap();
    assert!(
        failure
            .to_string()
            .contains("progression_awards_contributed_by"),
        "{failure}"
    );
    let write = workspace.write(59).unwrap();
    let db = write.connection();
    assert!(
        db.prepare("SELECT contributor_record_id FROM progression_edges")
            .is_err()
    );
    db.execute_batch("DROP INDEX progression_awards_contributed_by")
        .unwrap();
    write.commit().unwrap();
    initialize_workspace(workspace.path()).unwrap();
    assert!(archive_path(&workspace).is_file());
    assert!(workspace.read(59).is_err());
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let db = write.connection();
    assert_eq!(
        sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key"),
        saved
    );
    assert_eq!(
        sql_rows(db, "SELECT * FROM record_identity ORDER BY id"),
        ids
    );
    assert_eq!(sql_rows(db,"SELECT ordinal FROM progression_edges WHERE kind='award' AND contributor_record_id IS NULL").len(),1);
    for endpoint in ["source_record_id", "target_record_id"] {
        let error = db.execute(&format!("UPDATE progression_edges SET contributor_record_id={endpoint} WHERE kind='award'"),[]).unwrap_err();
        assert_check_failed(error, endpoint);
    }
    assert_eq!(db.execute(
        "UPDATE progression_edges SET contributor_record_id=(
            SELECT min(record_id) FROM records WHERE record_id NOT IN (source_record_id,target_record_id)
        ) WHERE kind='award'",[]).unwrap(),1);
    assert_eq!(sql_rows(db,"SELECT contributor_record_id FROM progression_edges WHERE kind='award' AND contributor_record_id IS NOT NULL").len(),1);
    assert!(sql_rows(db, "PRAGMA foreign_key_check").is_empty());
}

#[test]
fn schema_61_preserves_generated_rows_until_refresh_and_rolls_back_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = schema_42(&dir.path().join("workspace.sqlite"));
    workspace
        .migrate_history(release_history_through(60), |_| Ok(()))
        .unwrap();
    let write = workspace.write(60).unwrap();
    let db = write.connection();
    db.execute_batch("INSERT INTO progression_outcomes(owner_record_id,ordinal,field_path,target_subject,operation,subject,selection,duration,timing,grant_part,step_index,effect_index,member_index)
        SELECT min(record_id),0,'/system/rules/0','darkvision','grant','darkvision','fixed','permanent','acquisition',1,0,0,-1 FROM records;
        CREATE INDEX progression_spell_benefits ON records(name);").unwrap();
    let saved = sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key");
    let ids = sql_rows(db, "SELECT * FROM record_identity ORDER BY id");
    let old = sql_rows(db, "SELECT * FROM progression_outcomes");
    write.commit().unwrap();
    let failure = initialize_workspace(workspace.path()).err().unwrap();
    assert!(
        failure.to_string().contains("progression_spell_benefits"),
        "{failure}"
    );
    let write = workspace.write(60).unwrap();
    let db = write.connection();
    assert_eq!(sql_rows(db, "SELECT * FROM progression_outcomes"), old);
    assert!(
        db.prepare("SELECT spell_benefit FROM progression_outcomes")
            .is_err()
    );
    db.execute_batch("DROP INDEX progression_spell_benefits")
        .unwrap();
    write.commit().unwrap();
    initialize_workspace(workspace.path()).unwrap();
    assert!(archive_path(&workspace).is_file());
    assert!(workspace.read(60).is_err());
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let db = write.connection();
    assert_eq!(
        sql_rows(db, "SELECT * FROM saved_lists ORDER BY list_key"),
        saved
    );
    assert_eq!(
        sql_rows(db, "SELECT * FROM record_identity ORDER BY id"),
        ids
    );
    assert_eq!(sql_rows(db,"SELECT ordinal FROM progression_outcomes WHERE spell_benefit IS NULL AND subject='darkvision'").len(),1);
    assert!(
        db.execute(
            "UPDATE progression_outcomes SET operation='spell_receipt'",
            []
        )
        .is_err()
    );
    assert!(
        db.execute(
            "UPDATE progression_outcomes SET spell_benefit='unreviewed'",
            []
        )
        .is_err()
    );
    assert!(sql_rows(db, "PRAGMA foreign_key_check").is_empty());
}
