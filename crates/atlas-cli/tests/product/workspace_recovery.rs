use atlas_runtime::{WORKSPACE_SCHEMA_VERSION, Workspace, initialize_workspace};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn workspace_command(db: &Path, action: &str, file: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["workspace", action, "--index"])
        .arg(db)
        .arg(file)
        .args(extra)
        .output()
        .unwrap()
}

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn failure(output: Output, message: &str) {
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(message),
        "{output:?}"
    );
}

fn write_archive(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn read_archive(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/workspace-archive-1.0.json")).unwrap()
}

#[test]
fn frozen_archive_restores_edits_exports_and_restores_offline() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.sqlite");
    let dest = temp.path().join("destination.sqlite");
    let original = temp.path().join("original.json");
    let unstaged = temp.path().join("absent").join("archive.json");
    let exported = temp.path().join("exported.json");
    let reexported = temp.path().join("reexported.json");
    write_archive(&original, &fixture());
    failure(
        workspace_command(&source, "restore", &original, &[]),
        "atlas setup",
    );
    assert!(!source.exists());
    let workspace = initialize_workspace(&source).unwrap();
    initialize_workspace(&dest).unwrap();

    success(workspace_command(&source, "restore", &original, &[]));
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    write.connection().execute(
        "UPDATE saved_lists SET name='Edited fixture', revision=5 WHERE list_key='recovery-fixture'", [],
    ).unwrap();
    write
        .connection()
        .execute(
            "INSERT INTO record_identity(key,last_known_name,availability)
             VALUES('spells:harm',NULL,'unavailable')",
            [],
        )
        .unwrap();
    let description = "## Ritual\n\n[Harm](record:spells:harm) [Unknown](record:spells:mistyped)";
    write
        .connection()
        .execute(
            "UPDATE saved_lists SET description=?1 WHERE list_key='recovery-fixture'",
            [description],
        )
        .unwrap();
    write.commit().unwrap();
    failure(
        workspace_command(&source, "export", &unstaged, &[]),
        "Cannot stage",
    );
    assert!(!unstaged.exists());
    success(workspace_command(&source, "export", &exported, &[]));
    let actual = read_archive(&exported);
    assert_eq!(actual["version"], "1.1");
    assert_eq!(
        actual["saved"]["owners"][0]["lists"][0]["name"],
        "Edited fixture"
    );
    assert_eq!(actual["saved"]["owners"][0]["lists"][0]["revision"], 5);
    assert_eq!(
        actual["saved"]["owners"][0]["lists"][0]["description"],
        description
    );
    assert_eq!(actual["saved"]["condition_floor"], 100);
    assert!(
        actual["saved"]["references"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reference| reference["key"] == "spells:harm")
    );
    assert!(
        !actual["saved"]["references"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reference| reference["key"] == "spells:mistyped")
    );
    failure(
        workspace_command(&source, "export", &exported, &[]),
        "Cannot publish",
    );
    assert_eq!(read_archive(&exported), actual);
    success(workspace_command(&dest, "restore", &exported, &[]));
    success(workspace_command(&dest, "export", &reexported, &[]));
    assert_eq!(read_archive(&reexported), actual);
    failure(
        workspace_command(&dest, "restore", &exported, &[]),
        "already contains saved state",
    );
}

#[test]
fn legacy_blank_titles_survive_recovery_and_allow_unrelated_edits_and_repairs() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("workspace.sqlite");
    initialize_workspace(&db).unwrap();
    let input = temp.path().join("legacy.json");
    let mut archive: Value =
        serde_json::from_str(include_str!("../fixtures/workspace-archive-rich-1.0.json")).unwrap();
    let owner = &mut archive["saved"]["owners"][1];
    owner["lists"][0]["name"] = " ".into();
    owner["encounters"][0]["snapshot"]["encounter"]["name"] = "\t".into();
    write_archive(&input, &archive);
    success(workspace_command(&db, "restore", &input, &[]));

    for (collection, slug, blank, path) in [
        ("lists", "shared", " ", "/list"),
        ("encounters", "live", "\t", "/snapshot/encounter"),
    ] {
        let command = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_atlas"))
                .arg(collection)
                .args(args)
                .arg("--index")
                .arg(&db)
                .output()
                .unwrap()
        };
        let exported = || {
            let output = command(&["export", slug]);
            assert!(output.status.success(), "{output:?}");
            let document: Value = serde_json::from_slice(&output.stdout).unwrap();
            document.pointer(path).unwrap().clone()
        };
        assert_eq!(exported()["name"], blank);
        success(command(&["edit", slug, "--description", "New description"]));
        let edited = exported();
        assert_eq!(edited["description"], "New description");
        assert_eq!(edited["name"], blank);
        success(command(&["edit", slug, "--name", "Repaired"]));
        assert_eq!(exported()["name"], "Repaired");
    }
}

#[test]
fn restored_signed_positions_preserve_order_and_allow_compaction() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("workspace.sqlite");
    initialize_workspace(&db).unwrap();
    let input = temp.path().join("input.json");
    let exported = temp.path().join("exported.json");
    let mut archive = fixture();
    let mut items = vec![];
    for (key, position) in [("actions:a", 0), ("actions:b", 1), ("actions:c", 99)] {
        archive["saved"]["references"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"key":key,"last_known_name":key}));
        items.push(serde_json::json!({"record_key":key, "position":position, "note":key,
            "record_title_snapshot":key,"added_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"}));
    }
    archive["saved"]["owners"][0]["lists"][0]["items"] = Value::Array(items);
    let mut invalid = archive.clone();
    invalid["saved"]["owners"][0]["lists"][0]["items"][2]["position"] = 1.into();
    write_archive(&input, &invalid);
    failure(
        workspace_command(&db, "restore", &input, &[]),
        "duplicate list position",
    );
    write_archive(&input, &archive);
    success(workspace_command(&db, "restore", &input, &[]));
    success(
        Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["lists", "remove", "fixture", "actions:c", "--index"])
            .arg(&db)
            .output()
            .unwrap(),
    );
    success(workspace_command(&db, "export", &exported, &[]));
    let result = read_archive(&exported);
    let list = &result["saved"]["owners"][0]["lists"][0];
    assert_eq!(list["revision"], 5);
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for (item, (key, pos)) in items.iter().zip([("actions:a", 1), ("actions:b", 2)]) {
        assert_eq!(item["record_key"], key);
        assert_eq!(item["position"], pos);
        assert_eq!(item["note"], key);
    }
}

#[test]
fn archived_lists_survive_workspace_recovery_and_can_be_restored_from_the_cli() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace.sqlite");
    initialize_workspace(&workspace).unwrap();
    let input = temp.path().join("archive.json");
    let exported = temp.path().join("exported.json");
    let archive: Value =
        serde_json::from_str(include_str!("../fixtures/workspace-archive-2.0.json")).unwrap();

    let mut incompatible = archive.clone();
    incompatible["version"] = "1.0".into();
    write_archive(&input, &incompatible);
    failure(
        workspace_command(&workspace, "restore", &input, &[]),
        "Archived lists require workspace archive version 2.0",
    );
    write_archive(&input, &archive);
    success(workspace_command(&workspace, "restore", &input, &[]));
    success(workspace_command(&workspace, "export", &exported, &[]));
    assert_eq!(read_archive(&exported), archive);

    let lists = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .arg("lists")
            .args(args)
            .arg("--json")
            .arg("--index")
            .arg(&workspace)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["status"], "ok");
        response["data"].clone()
    };
    assert_eq!(lists(&["list"])["lists"], serde_json::json!([]));
    let archived = lists(&["list", "--include-archived"]);
    assert_eq!(archived["lists"][0]["archived"], true);
    let restored = lists(&["edit", "fixture", "--restore"]);
    assert_eq!(restored["list"]["list_key"], "recovery-fixture");
    assert_eq!(restored["list"]["archived"], false);
    assert_eq!(lists(&["list"])["lists"][0], restored["list"]);

    let again = lists(&["edit", "fixture", "--archive"]);
    assert_eq!(again["list"]["archived"], true);
    assert_eq!(lists(&["list"])["lists"], serde_json::json!([]));
}

#[test]
fn major_minor_admission_and_conflicting_configuration_leave_no_partial_restore() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("destination.sqlite");
    let input = temp.path().join("archive.json");
    let workspace = initialize_workspace(&db).unwrap();
    let mut archive = fixture();
    write_archive(
        &input,
        &serde_json::json!({
            "format": "pf2e-atlas-workspace",
            "version": "9.0",
            "future_saved_state": {}
        }),
    );
    failure(
        workspace_command(&db, "restore", &input, &[]),
        "Unsupported workspace archive version 9.0",
    );
    archive["version"] = "1.10".into();
    archive["saved"]["owners"][0]["lists"][0]["future_display_hint"] = "ignored".into();
    write_archive(&input, &archive);
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    atlas_index::write_requested_reference_config(
        &write,
        &atlas_index::RequestedReferenceConfig {
            source_root: "/fixture/source".into(),
            manifest_path: None,
            indexing_locale: "en".into(),
            search_profiles: vec![],
        },
    )
    .unwrap();
    write.commit().unwrap();
    failure(
        workspace_command(&db, "restore", &input, &[]),
        "--replace-reference-config",
    );
    failure(
        workspace_command(&db, "restore", &input, &["--replace-reference-config"]),
        "requires interactive confirmation",
    );
    let read = Workspace::existing(&db)
        .unwrap()
        .read(WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let count: i64 = read
        .connection()
        .query_row("SELECT count(*) FROM saved_lists", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
    assert!(
        atlas_index::read_requested_reference_config(&read)
            .unwrap()
            .is_some()
    );
    drop(read);
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    atlas_index::clear_requested_reference_config(&write).unwrap();
    write.commit().unwrap();
    success(workspace_command(&db, "restore", &input, &[]));
}

#[test]
fn all_owner_recovery_preserves_saved_archive_statuses_and_rolls_back_late_failure() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.sqlite");
    let dest = temp.path().join("dest.sqlite");
    let exported = temp.path().join("exported.json");
    let recovered = temp.path().join("recovered.json");
    let from = initialize_workspace(&source).unwrap();
    let to = initialize_workspace(&dest).unwrap();
    let write = from.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    write.connection().execute_batch(r#"
        INSERT INTO principals(principal_key,name) VALUES('guest','Guest');
        INSERT INTO parties(party_key,owner_id,name,revision)
            SELECT 'guest-party',id,'Guests',7 FROM principals WHERE principal_key='guest';
        INSERT INTO characters(character_key,owner_id,name,level) SELECT 'pc-two',id,'Second',5 FROM principals WHERE principal_key='guest';
        INSERT INTO characters(character_key,owner_id,name,level) SELECT 'pc-one',id,'First',5 FROM principals WHERE principal_key='guest';
        INSERT INTO party_character_memberships(party_key,character_key,position) VALUES('guest-party','pc-two',9),('guest-party','pc-one',3);
        INSERT INTO record_identity(key,last_known_name,availability)
            VALUES('bestiary:aaaaaaaaaaaaaaaa',NULL,'unavailable');
        INSERT INTO saved_lists(owner_id,list_key,slug,name,revision,created_at,updated_at,archived)
            SELECT id,principal_key || '-list','shared','Shared',3,'created','updated',principal_key='guest'
            FROM principals;
        INSERT INTO saved_list_items(list_id,record_key,position,note,record_title_snapshot,added_at,updated_at)
            SELECT id,'bestiary:aaaaaaaaaaaaaaaa',13,'Keep this note','Saved title','added','edited'
            FROM saved_lists WHERE list_key='guest-list';
        INSERT INTO encounters(owner_id,encounter_key,slug,name,archived,round_number,created_at,updated_at,revision)
            SELECT id,'enc-running','live','Live',0,4,'created','updated',8
            FROM principals WHERE principal_key='guest';
        INSERT INTO encounters(owner_id,encounter_key,slug,name,archived,round_number,created_at,updated_at)
            SELECT id,'enc-archived','enc-running','Archived',1,6,'created','updated'
            FROM principals WHERE principal_key='guest';
        INSERT INTO encounter_participants(encounter_id,participant_key,record_key,participant_kind,
                    position,display_name,initiative,initiative_order,created_at,updated_at)
            SELECT id,'saved-participant','bestiary:aaaaaaaaaaaaaaaa','creature',3,'Saved creature',15,1,'created','updated'
            FROM encounters WHERE encounter_key='enc-running';
        INSERT INTO encounter_participants(encounter_id,participant_key,participant_kind,side,
                    position,display_name,initiative,initiative_order,note,created_at,updated_at)
            SELECT id,'saved-custom-turn','initiative_entry','neutral',4,'Lair action',20,2,
                '**Trigger**','created','updated'
            FROM encounters WHERE encounter_key='enc-running';
        UPDATE encounters SET current_turn_participant_key='saved-participant' WHERE encounter_key='enc-running';
        INSERT INTO encounter_pending_consequences(encounter_id,consequence_key,participant_key,payload_json)
            SELECT id,'pending','saved-participant',
                '{"version":1,"payload":{"kind":"broken_hp_threshold","participant_key":"saved-participant"}}'
            FROM encounters WHERE encounter_key='enc-running';
        INSERT INTO encounter_command_receipts(encounter_id,family,request_id,intent_json,receipt_json)
            SELECT id,'event','request-1','{"example":"unchanged"}',
                '{"version":1,"payload":{"encounter_key":"enc-running","request_id":"request-1","added_condition_ids":[45],"outcomes":[],"pending":[]}}'
            FROM encounters WHERE encounter_key='enc-running';
        INSERT INTO encounter_manual_trackers(participant_key,tracker_key,payload_json,position)
            VALUES('saved-participant','tracker-1',
                '{"version":1,"payload":{"tracker_key":"tracker-1","name":"Countdown","duration":{"amount":2,"unit":"rounds","timing":null},"progress":{"unit":"rounds","remaining":2}}}',12);
        INSERT INTO sqlite_sequence(name,seq) VALUES('encounter_participant_conditions',73);
    "#).unwrap();
    atlas_index::write_requested_reference_config(
        &write,
        &atlas_index::RequestedReferenceConfig {
            source_root: "/fixture/source".into(),
            manifest_path: None,
            indexing_locale: "en".into(),
            search_profiles: vec![],
        },
    )
    .unwrap();
    write.commit().unwrap();
    success(workspace_command(&source, "export", &exported, &[]));
    let original = read_archive(&exported);
    assert_eq!(
        original["saved"]["owners"][0]["encounters"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(original["saved"]["condition_floor"], 73);
    assert_eq!(original["version"], "7.0");
    assert_eq!(original["saved"]["owners"][0]["lists"][0]["archived"], true);
    assert!(
        original["saved"]["owners"][0]["encounters"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|encounter| encounter["snapshot"]["participants"].as_array().unwrap())
            .any(
                |participant| participant["participant_kind"] == "initiative_entry"
                    && participant["note"] == "**Trigger**"
            )
    );
    assert!(
        original["saved"]["owners"][1]["lists"][0]
            .get("archived")
            .is_none()
    );

    let mut malformed = original.clone();
    malformed["saved"]["owners"][0]["lists"][0]["archived"] = "yes".into();
    write_archive(&recovered, &malformed);
    failure(
        workspace_command(&dest, "restore", &recovered, &[]),
        "expected a boolean",
    );

    let mut incompatible = original.clone();
    let encounters = incompatible["saved"]["owners"][0]["encounters"]
        .as_array_mut()
        .unwrap();
    encounters[0]["snapshot"]["encounter"]["archived"] = "yes".into();
    write_archive(&recovered, &incompatible);
    failure(
        workspace_command(&dest, "restore", &recovered, &[]),
        "boolean",
    );
    fs::remove_file(&recovered).unwrap();

    let write = to.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    write
        .connection()
        .execute_batch(
            "CREATE TABLE injected_late_failure(list_id INTEGER REFERENCES saved_lists(id)
             DEFERRABLE INITIALLY DEFERRED);
         CREATE TRIGGER reject_config AFTER INSERT ON requested_reference_config
         BEGIN INSERT INTO injected_late_failure VALUES(-1); END;",
        )
        .unwrap();
    write.commit().unwrap();
    failure(
        workspace_command(&dest, "restore", &exported, &[]),
        "failed foreign key validation",
    );
    success(workspace_command(&dest, "export", &recovered, &[]));
    let after_failure = read_archive(&recovered);
    assert_eq!(
        after_failure["saved"]["owners"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        after_failure["saved"]["owners"][0]["lists"],
        serde_json::json!([])
    );
    assert_eq!(after_failure["saved"]["references"], serde_json::json!([]));
    assert_eq!(after_failure["saved"]["condition_floor"], 0);
    assert!(after_failure["reference_config"].is_null());

    let write = to.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    write
        .connection()
        .execute_batch("DROP TRIGGER reject_config; DROP TABLE injected_late_failure;")
        .unwrap();
    write.commit().unwrap();
    success(workspace_command(&dest, "restore", &exported, &[]));
    fs::remove_file(&recovered).unwrap();
    success(workspace_command(&dest, "export", &recovered, &[]));
    assert_eq!(read_archive(&recovered), original);
    let write = to.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    let next: i64 = write.connection().query_row(
        "INSERT INTO encounter_participant_conditions(participant_id,name,created_at,updated_at)
         SELECT id,'New condition','created','updated' FROM encounter_participants
         WHERE participant_key='saved-participant' RETURNING id",
        [], |row| row.get(0),
    ).unwrap();
    assert_eq!(next, 74);
}

#[test]
fn recovery_collects_record_links_from_current_and_outgoing_encounter_notes() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("workspace.sqlite");
    let input = temp.path().join("before.json");
    let output = temp.path().join("after.json");
    let mut archive: Value =
        serde_json::from_str(include_str!("../fixtures/workspace-archive-rich-1.0.json")).unwrap();
    let encounter = &mut archive["saved"]["owners"][1]["encounters"][0];
    let current = "# Gatehouse\n\n[Watch](record:actions:watch)";
    let previous = "[Bell](record:equipment:bell)";
    encounter["snapshot"]["encounter"]["note"] = current.into();
    encounter["outgoing"]["turn"]["snapshot"]["encounter"]["note"] = previous.into();
    write_archive(&input, &archive);
    let workspace = initialize_workspace(&db).unwrap();
    success(workspace_command(&db, "restore", &input, &[]));
    let write = workspace.write(WORKSPACE_SCHEMA_VERSION).unwrap();
    for key in ["actions:watch", "equipment:bell"] {
        write
            .connection()
            .execute(
                "INSERT INTO record_identity(key,availability) VALUES(?1,'unavailable')",
                [key],
            )
            .unwrap();
    }
    write.commit().unwrap();
    success(workspace_command(&db, "export", &output, &[]));
    let restored = read_archive(&output);
    let references = restored["saved"]["references"].as_array().unwrap();
    for key in ["actions:watch", "equipment:bell"] {
        assert!(references.iter().any(|reference| reference["key"] == key));
    }
    let encounter = &restored["saved"]["owners"][1]["encounters"][0];
    assert_eq!(encounter["snapshot"]["encounter"]["note"], current);
    assert_eq!(
        encounter["outgoing"]["turn"]["snapshot"]["encounter"]["note"],
        previous
    );
}

#[test]
fn rich_sample_round_trips_and_retries_through_the_app_offline() {
    use atlas_app_model::{AdvanceEncounterTurnRequest, UpdateEncounterManualTrackerRequest};

    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("workspace.sqlite");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/workspace-archive-rich-1.0.json");
    let reexported = temp.path().join("reexported.json");
    initialize_workspace(&db).unwrap();

    success(workspace_command(&db, "restore", &sample, &[]));
    let app = sample_app(&db);
    let encounter_key = "enc-running";
    let detail = app.encounter(encounter_key).unwrap();
    assert_eq!(detail.encounter.name, "Ambush at the old sluice");
    assert_eq!(app.parties().unwrap().parties[0].name, "Lantern Company");
    assert!(
        app.encounter_turn_review(encounter_key)
            .unwrap()
            .outgoing
            .is_some()
    );
    let participant = &detail.participants[0];
    let tracker = &participant.manual_trackers[0];
    assert_eq!(tracker.name, "Sluice opens");
    assert!(tracker.timing_available);
    assert_eq!(tracker.remaining_rounds, 2);

    let archive = read_archive(&sample);
    let receipts = archive["saved"]["owners"][1]["encounters"][0]["receipts"]
        .as_array()
        .unwrap();
    let intent = |request_id: &str| {
        receipts
            .iter()
            .find(|row| row["request_id"] == request_id)
            .unwrap()["intent"]
            .clone()
    };
    let mut tracker_request = intent("add-sluice-countdown")["request"].clone();
    let target = tracker_request
        .as_object_mut()
        .unwrap()
        .remove("participant_key")
        .unwrap();
    assert_eq!(target, participant.participant_key);
    app.update_encounter_manual_tracker(
        encounter_key,
        &participant.participant_key,
        serde_json::from_value::<UpdateEncounterManualTrackerRequest>(tracker_request).unwrap(),
    )
    .unwrap();
    app.advance_encounter_turn(
        encounter_key,
        serde_json::from_value::<AdvanceEncounterTurnRequest>(intent("advance-round-four"))
            .unwrap(),
    )
    .unwrap();

    success(workspace_command(&db, "export", &reexported, &[]));
    let mut expected = read_archive(&sample);
    expected["version"] = "7.0".into();
    for owner in expected["saved"]["owners"].as_array_mut().unwrap() {
        for encounter in owner["encounters"].as_array_mut().unwrap() {
            for path in ["/snapshot/encounter", "/outgoing/turn/snapshot/encounter"] {
                if let Some(root) = encounter.pointer_mut(path).and_then(Value::as_object_mut) {
                    let old_status = root.remove("status").unwrap();
                    root.insert("archived".into(), Value::Bool(old_status == "archived"));
                }
            }
        }
        let mut characters = Vec::new();
        let mut memberships = Vec::new();
        for party in owner["parties"].as_array_mut().unwrap() {
            let members = std::mem::take(party["members"].as_array_mut().unwrap());
            for member in members {
                characters.push(serde_json::json!({"character_key":member["key"],"name":member["name"],"level":member["level"],"revision":0,"reference":null}));
                memberships.push(serde_json::json!({"party_key":party["key"],"character_key":member["key"],"position":member["position"]}));
            }
        }
        if !characters.is_empty() {
            characters.sort_by(|a, b| {
                a["character_key"]
                    .as_str()
                    .cmp(&b["character_key"].as_str())
            });
            memberships.sort_by(|a, b| {
                (a["party_key"].as_str(), a["position"].as_i64())
                    .cmp(&(b["party_key"].as_str(), b["position"].as_i64()))
            });
            owner["pc"] = serde_json::json!({"characters":characters,"memberships":memberships});
        }
    }
    assert_eq!(expected, read_archive(&reexported));
}

fn sample_app(db: &Path) -> atlas_app_service::AtlasAppService {
    use atlas_app_service::{AppServiceRetrievalMode, AtlasAppService, AtlasAppServiceOptions};
    AtlasAppService::start(AtlasAppServiceOptions {
        default_search_profile: None,
        path_mode: atlas_runtime::AtlasPathMode::Global,
        source_root: None,
        embedding_cache_root: None,
        index_path: Some(db.to_owned()),
        retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
    })
    .unwrap()
}

#[test]
fn extreme_order_is_archive_only_and_remains_editable_after_restore() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("source.sqlite");
    let target = dir.path().join("target.sqlite");
    let workspace = initialize_workspace(&db).unwrap();
    initialize_workspace(&target).unwrap();
    let input = dir.path().join("input.json");
    let mut archive: Value =
        serde_json::from_str(include_str!("../fixtures/workspace-archive-rich-1.0.json")).unwrap();
    let owner = &mut archive["saved"]["owners"][1];
    let list = &mut owner["lists"][0];
    list["items"][0]["position"] = i64::MIN.into();
    list["items"][1]["position"] = i64::MAX.into();
    let encounter = &mut owner["encounters"][0];
    let actor = &mut encounter["snapshot"]["participants"][0];
    actor["position"] = (i64::MAX - 1).into();
    actor["initiative_order"] = (i64::MAX - 1).into();
    encounter["tracker_positions"]["saved-participant"][0] = i64::MAX.into();
    write_archive(&input, &archive);
    success(workspace_command(&db, "restore", &input, &[]));
    let cli = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(args)
            .arg("--index")
            .arg(&db)
            .arg("--json")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        let body: Value = serde_json::from_slice(&out.stdout).unwrap();
        body["data"].clone()
    };
    let keys = ["spells:bbbbbbbbbbbbbbbb", "bestiary:aaaaaaaaaaaaaaaa"];
    for args in [
        &["lists", "show", "shared", "--no-records"][..],
        &["lists", "show", "shared"][..],
    ] {
        let list = cli(args);
        let items = list["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        for (row, key) in items.iter().zip(keys) {
            assert_eq!(row["record_key"], key);
            assert!(row.get("position").is_none());
        }
        assert_eq!(items[1]["note"], "Keep this note");
    }
    for detail in ["standard", "full"] {
        let view = cli(&["encounters", "show", "live", "--detail", detail]);
        let p = &view["participants"][0];
        assert_eq!(p["participant_key"], "saved-participant");
        assert_eq!(p["initiative"], 15);
        assert!(p.get("position").is_none());
        assert!(p.get("initiative_order").is_none());
    }

    // The display reads must not have compacted or rounded anything.
    let read = workspace.read(WORKSPACE_SCHEMA_VERSION).unwrap();
    let db_read = read.connection();
    let positions = db_read.prepare("SELECT position,typeof(position) FROM saved_list_items WHERE list_id=(SELECT id FROM saved_lists WHERE list_key='local-list') ORDER BY position").unwrap().query_map([],|r|Ok((r.get::<_,i64>(0)?, r.get::<_,String>(1)?))).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert_eq!(
        positions,
        [(i64::MIN, "integer".into()), (i64::MAX, "integer".into())]
    );
    let saved = db_read.query_row("SELECT p.position,p.initiative_order,t.position,typeof(p.position),typeof(p.initiative_order),typeof(t.position) FROM encounter_participants p JOIN encounter_manual_trackers t USING(participant_key) WHERE p.participant_key='saved-participant'",[],|r|Ok((r.get::<_,i64>(0)?, r.get::<_,i64>(1)?, r.get::<_,i64>(2)?,r.get::<_,String>(3)?, r.get::<_,String>(4)?, r.get::<_,String>(5)?))).unwrap();
    assert_eq!(
        saved,
        (
            i64::MAX - 1,
            i64::MAX - 1,
            i64::MAX,
            "integer".into(),
            "integer".into(),
            "integer".into()
        )
    );

    drop(read);
    sample_app(&db)
        .reorder_saved_list_item(
            "shared",
            atlas_app_model::ReorderSavedListItemRequest {
                record_ref: keys[1].into(),
                target_record_ref: keys[0].into(),
                placement: atlas_domain::ReorderPlacement::Before,
            },
        )
        .unwrap();
    cli(&["lists", "note", "shared", keys[1], "--text", "Edited"]);
    cli(&["lists", "remove", "shared", keys[0]]);
    let exported = dir.path().join("export.json");
    let after = dir.path().join("after.json");
    success(workspace_command(&db, "export", &exported, &[]));
    success(workspace_command(&target, "restore", &exported, &[]));
    success(workspace_command(&target, "export", &after, &[]));
    let result = read_archive(&after);
    assert_eq!(result, read_archive(&exported));
    let local = result["saved"]["owners"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["key"] == "local")
        .unwrap();
    let items = &local["lists"][0]["items"];
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["record_key"], keys[1]);
    assert_eq!(items[0]["position"], 1);
    assert_eq!(items[0]["note"], "Edited");

    let live = local["encounters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["snapshot"]["encounter"]["slug"] == "live")
        .unwrap();
    assert_eq!(
        live["snapshot"]["participants"][0]["initiative_order"],
        i64::MAX - 1
    );
    assert_eq!(live["tracker_positions"]["saved-participant"][0], i64::MAX);
}
