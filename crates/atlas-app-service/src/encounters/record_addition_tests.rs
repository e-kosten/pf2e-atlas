use crate::test_support::encounter_fixture_worker;
use atlas_app_model::*;

fn restore_without_references(
    service: &crate::AtlasAppService,
    destination: &tempfile::TempDir,
) -> crate::AtlasAppService {
    let mut archive = Vec::new();
    service
        .runtime
        .capture_workspace_archive()
        .unwrap()
        .write(&mut archive)
        .unwrap();
    let target = destination.path().join("restored.sqlite");
    atlas_runtime::initialize_workspace(&target).unwrap();
    let restored = crate::AtlasAppService::start(crate::AtlasAppServiceOptions {
        index_path: Some(target),
        retrieval_mode: crate::AppServiceRetrievalMode::OnDemandNoQueryInference,
        ..Default::default()
    })
    .unwrap();
    let read_archive = atlas_runtime::WorkspaceArchive::read(archive.as_slice()).unwrap();
    let preflight = restored.runtime.preflight_workspace_restore().unwrap();
    restored
        .runtime
        .restore_workspace_archive(&read_archive, &preflight, false)
        .unwrap();
    restored
}

#[test]
fn record_addition_replays_one_batch_through_concurrency_removal_and_exchange() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(2, 16);
    let service = crate::test_support::fixture_worker_with_executor(executor.clone()).worker;
    let encounter = |name: &str| {
        service
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: name.into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
    };
    let first = encounter("First roster");
    let second = encounter("Second roster");
    let request = AddEncounterRecordParticipantRequest {
        request_id: "same-request".into(),
        record_ref: "Test Creature 1".into(),
        creature_scenario: None,
        participant_variant: None,
        initiative: Some(12),
        quantity: 3,
    };
    let key = &first.encounter_key;
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|threads| {
        let add = || {
            barrier.wait();
            service
                .add_encounter_record_participant(key, request.clone())
                .unwrap()
        };
        let first = threads.spawn(add);
        let second = threads.spawn(add);
        [first.join().unwrap(), second.join().unwrap()]
    });
    let roster = service.encounter(key).unwrap().participants;
    let keys = roster
        .into_iter()
        .map(|p| p.participant_key)
        .collect::<Vec<_>>();
    assert_eq!(keys.len(), 3);
    assert!(
        results
            .iter()
            .all(|r| r.encounter_key == *key && r.request_id == request.request_id)
    );
    assert_eq!(
        results
            .iter()
            .filter_map(|r| r.participant_keys.as_ref())
            .collect::<Vec<_>>(),
        vec![&keys]
    );
    let changed = AddEncounterRecordParticipantRequest {
        quantity: 1,
        ..request.clone()
    };
    assert_eq!(
        service
            .add_encounter_record_participant(key, changed)
            .unwrap_err()
            .app_error()
            .code,
        AppErrorCode::EncounterAdditionConflict
    );
    let fresh = AddEncounterRecordParticipantRequest {
        request_id: "intentional-second-batch".into(),
        ..request.clone()
    };
    service
        .add_encounter_record_participant(key, fresh)
        .unwrap();
    service
        .add_encounter_record_participant(&second.encounter_key, request.clone())
        .unwrap();
    let all = service.encounter(key).unwrap().participants;
    assert_eq!(all.len(), 6);
    assert_eq!(
        service
            .encounter(&second.encounter_key)
            .unwrap()
            .participants
            .len(),
        3
    );
    for p in all {
        service
            .remove_encounter_participant(key, &p.participant_key)
            .unwrap();
    }
    let encoded = service.export_encounter(key).unwrap();
    let copy = service
        .import_encounter(encoded.as_slice(), Some("portable-copy".into()))
        .unwrap();
    let destination = tempfile::tempdir().unwrap();
    let restored = restore_without_references(&service, &destination);
    // No reference data exists in the restored workspace. The fixture executor also rejects
    // any later reference preparation, to catch accidental hydration on a replay.
    executor.fail_after_submissions(0);
    for dest in [key, &copy.encounter_key] {
        for svc in [&service, &restored] {
            let replay = svc
                .add_encounter_record_participant(dest, request.clone())
                .unwrap();
            assert_eq!(replay.encounter_key, *dest);
            assert!(replay.participant_keys.is_none());
            assert_eq!(
                svc.encounters()
                    .unwrap()
                    .encounters
                    .iter()
                    .find(|row| row.encounter_key == *dest)
                    .unwrap()
                    .participant_count,
                0
            );
        }
    }
}

fn execute_trigger_sql(workspace: &atlas_runtime::Workspace, sql: &str) {
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write.connection().execute_batch(sql).unwrap();
    write.commit().unwrap();
}

#[test]
fn failed_record_addition_saves_neither_participants_nor_a_receipt() {
    let service = encounter_fixture_worker().worker;
    let encounter = service
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Batch rollback".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let key = &encounter.encounter_key;
    let request = AddEncounterRecordParticipantRequest {
        request_id: "retry-after-rollback".into(),
        record_ref: "Test Hazard 1".into(),
        quantity: 3,
        participant_variant: None,
        initiative: None,
        creature_scenario: None,
    };
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let invalid = AddEncounterRecordParticipantRequest {
        quantity: 0,
        ..request.clone()
    };
    assert_eq!(
        service
            .add_encounter_record_participant(key, invalid)
            .unwrap_err()
            .app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
    execute_trigger_sql(
        &workspace,
        "CREATE TRIGGER stop_addition BEFORE INSERT ON encounter_command_receipts WHEN NEW.family='record_addition' BEGIN SELECT RAISE(ABORT,'test rollback'); END;",
    );
    let error = service
        .add_encounter_record_participant(key, request.clone())
        .unwrap_err();
    assert_eq!(error.app_error().code, AppErrorCode::InternalError);
    assert!(
        error.app_error().message.contains("test rollback"),
        "{error}"
    );
    assert!(service.encounter(key).unwrap().participants.is_empty());
    execute_trigger_sql(&workspace, "DROP TRIGGER stop_addition");
    service
        .add_encounter_record_participant(key, request)
        .unwrap();
    assert_eq!(service.encounter(key).unwrap().participants.len(), 3);
}

#[test]
fn draft_encounter_creation_rolls_back_the_batch_and_replays_concurrent_submissions() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(2, 16);
    let service = crate::test_support::fixture_worker_with_executor(executor).worker;
    let preview = service
        .preview_draft_encounter_addition(EncounterDifficultyAddition {
            creature_scenario: None,
            record_ref: "Test Hazard 1".into(),
            quantity: 2,
            participant_variant: None,
        })
        .unwrap();
    let request = CreateEncounterWithAdditionRequest {
        tags: vec![],
        name: "Passage".into(),
        expected_artifact_generation: preview.artifact_generation,
        addition: AddEncounterRecordParticipantRequest {
            request_id: "confirm-passage".into(),
            record_ref: "Test Hazard 1".into(),
            quantity: 2,
            participant_variant: None,
            initiative: None,
            creature_scenario: None,
        },
    };
    let before = service.encounters().unwrap();
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    execute_trigger_sql(
        &workspace,
        "CREATE TRIGGER stop_creation BEFORE INSERT ON encounter_creation_receipts BEGIN SELECT RAISE(ABORT,'receipt failure'); END;",
    );
    let error = service
        .create_encounter_with_addition(request.clone())
        .unwrap_err();
    assert_eq!(error.app_error().code, AppErrorCode::InternalError);
    assert!(
        error.app_error().message.contains("receipt failure"),
        "{error}"
    );
    assert_eq!(service.encounters().unwrap(), before);
    execute_trigger_sql(&workspace, "DROP TRIGGER stop_creation");
    let barrier = std::sync::Barrier::new(2);
    let [first, second] = std::thread::scope(|threads| {
        let submit = || {
            barrier.wait();
            service
                .create_encounter_with_addition(request.clone())
                .unwrap()
        };
        let a = threads.spawn(submit);
        let b = threads.spawn(submit);
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(first, second);
    assert_eq!(
        service
            .encounter(&first.encounter_key)
            .unwrap()
            .participants
            .len(),
        2
    );
    // Untagged submissions must replay receipts written before tag support.
    let legacy_digest = crate::characters::intent_digest(&(
        request.name.trim(),
        &request.addition,
        &request.expected_artifact_generation,
    ))
    .unwrap();
    let recorded = service
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .creation_receipt(&request.addition.request_id, &legacy_digest)?)
        })
        .unwrap();
    assert_eq!(recorded.as_deref(), Some(first.encounter_key.as_str()));
    let tagged = CreateEncounterWithAdditionRequest {
        tags: vec!["Keep".into(), " Ruins ".into(), "ruins".into()],
        name: "Watchtower".into(),
        addition: AddEncounterRecordParticipantRequest {
            request_id: "confirm-watchtower".into(),
            ..request.addition.clone()
        },
        ..request.clone()
    };
    let created = service
        .create_encounter_with_addition(tagged.clone())
        .unwrap();
    service.delete_encounter(&first.encounter_key).unwrap();
    let destination = tempfile::tempdir().unwrap();
    let restored = restore_without_references(&service, &destination);
    let mut retry = tagged;
    retry.tags = vec!["Ruins".into(), "Keep".into()];
    assert_eq!(
        restored.create_encounter_with_addition(retry).unwrap(),
        created
    );
    let deleted = restored
        .create_encounter_with_addition(request.clone())
        .unwrap();
    assert_eq!(deleted.encounter_key, first.encounter_key);
    assert!(!deleted.available);
    let rows = restored.encounters().unwrap().encounters;
    let row = rows
        .iter()
        .find(|row| row.encounter_key == created.encounter_key)
        .unwrap();
    assert_eq!(row.tags, ["Keep", "Ruins"]);
    assert_eq!(row.participant_count, 2);
    assert!(
        !rows
            .iter()
            .any(|row| row.encounter_key == first.encounter_key)
    );
    let changed = CreateEncounterWithAdditionRequest {
        name: "Other passage".into(),
        ..request
    };
    assert_eq!(
        service
            .create_encounter_with_addition(changed)
            .unwrap_err()
            .app_error()
            .code,
        AppErrorCode::EncounterAdditionConflict
    );
}
