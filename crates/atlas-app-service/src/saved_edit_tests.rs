use atlas_app_model::{
    AddSavedListItemRequest, AppErrorCode, CreateEncounterRequest, CreateSavedListRequest,
    FieldEdit, RemoveSavedListItemRequest, ReorderSavedListItemRequest, UpdateEncounterRequest,
    UpdateSavedListItemNoteRequest, UpdateSavedListRequest,
};

use crate::AtlasAppService;
use crate::test_support::fixture_worker;

fn edit<T>(expected: T, value: T) -> FieldEdit<T> {
    FieldEdit { expected, value }
}

fn list_fixture(worker: &AtlasAppService) -> String {
    worker
        .create_saved_list(CreateSavedListRequest {
            first_item: None,
            slug: Some("planning".into()),
            name: "Planning".into(),
            description: Some("Existing description".into()),
            tags: vec!["Next".into(), "Élite".into()],
        })
        .unwrap()
        .list
        .list_key
}

const FIRST: &str = "actions:testAction100000";
const SECOND: &str = "actions:testAction200000";

fn add_note(worker: &AtlasAppService, list_ref: &str, record_ref: &str, note: Option<&str>) {
    worker
        .add_saved_list_item(
            list_ref,
            AddSavedListItemRequest {
                record_ref: record_ref.into(),
                note: note.map(str::to_owned),
            },
        )
        .unwrap();
}

fn note_patch(expected: Option<&str>, value: Option<&str>) -> UpdateSavedListItemNoteRequest {
    UpdateSavedListItemNoteRequest {
        note: edit(expected.map(str::to_owned), value.map(str::to_owned)),
    }
}

#[test]
fn single_and_batch_adds_snapshot_the_kind_shown_on_the_result() {
    use atlas_app_model::{BatchAddSavedListItemsRequest, BatchSavedListItemInput};
    let worker = fixture_worker().worker;
    let list = list_fixture(&worker);
    add_note(&worker, &list, FIRST, None);
    let batch = worker
        .add_saved_list_items(BatchAddSavedListItemsRequest {
            list_ref: list.clone(),
            items: [FIRST, SECOND]
                .map(|record_ref| BatchSavedListItemInput {
                    record_ref: record_ref.into(),
                    note: None,
                })
                .to_vec(),
        })
        .unwrap();
    assert_eq!(batch.added_count, 1);
    let snapshot = worker.saved_list_snapshot(&list, None).unwrap();
    assert_eq!(snapshot.items.len(), 2);
    for item in snapshot.items {
        assert_eq!(item.snapshot.kind.as_deref(), Some("action"));
    }
}

#[test]
fn list_note_save_merges_with_reorder_and_unrelated_edits() {
    let worker = fixture_worker().worker;
    let key = list_fixture(&worker);
    add_note(&worker, &key, FIRST, Some("Original"));
    add_note(&worker, &key, SECOND, None);
    let draft = note_patch(Some("Original"), Some("First draft"));

    worker
        .reorder_saved_list_item(
            &key,
            ReorderSavedListItemRequest {
                record_ref: SECOND.into(),
                target_record_ref: FIRST.into(),
                placement: atlas_domain::ReorderPlacement::Before,
            },
        )
        .unwrap();
    worker
        .update_saved_list_item_note(&key, SECOND, note_patch(None, Some("Second note")))
        .unwrap();
    worker
        .edit_saved_list_metadata(&key, Some("renamed".into()), None, None, None, None)
        .unwrap();
    let saved = worker
        .update_saved_list_item_note(&key, FIRST, draft)
        .unwrap();
    assert_eq!(saved.slug, "renamed");
    let current = worker.saved_list_snapshot(&key, None).unwrap();
    assert_eq!(
        current
            .items
            .iter()
            .map(|item| (item.record_key.as_str(), item.note.as_deref()))
            .collect::<Vec<_>>(),
        [(SECOND, Some("Second note")), (FIRST, Some("First draft"))]
    );
    worker
        .reorder_saved_list_item(
            &key,
            ReorderSavedListItemRequest {
                record_ref: FIRST.into(),
                target_record_ref: SECOND.into(),
                placement: atlas_domain::ReorderPlacement::Before,
            },
        )
        .unwrap();
    let reordered = worker.saved_list_snapshot(&key, None).unwrap();
    assert_eq!(reordered.items[0].note.as_deref(), Some("First draft"));
}

#[test]
fn list_note_conflict_and_missing_entry_do_not_mutate_saved_state() {
    let worker = fixture_worker().worker;
    let key = list_fixture(&worker);
    add_note(&worker, &key, FIRST, None);
    worker
        .update_saved_list_item_note(&key, FIRST, note_patch(None, Some("Winning note")))
        .unwrap();
    let stale = note_patch(None, Some("Winning note"));
    let error = worker
        .update_saved_list_item_note(&key, FIRST, stale.clone())
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::SavedEditConflict);
    assert_eq!(
        error.details.unwrap()["fields"],
        serde_json::json!(["note"])
    );
    let remove = || {
        worker
            .remove_saved_list_item(
                &key,
                RemoveSavedListItemRequest {
                    record_ref: FIRST.into(),
                },
            )
            .unwrap();
    };
    remove();
    for error in [
        worker.saved_list_item_note(&key, FIRST).unwrap_err(),
        worker
            .update_saved_list_item_note(&key, FIRST, stale.clone())
            .unwrap_err(),
    ] {
        assert_eq!(
            error.into_app_error().code,
            AppErrorCode::SavedListItemNotFound
        );
    }
    assert!(
        worker
            .saved_list_snapshot(&key, None)
            .unwrap()
            .items
            .is_empty()
    );
    add_note(&worker, &key, FIRST, Some("Re-added note"));
    assert_eq!(
        worker
            .update_saved_list_item_note(&key, FIRST, stale.clone())
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::SavedEditConflict,
    );
    assert_eq!(
        worker
            .saved_list_item_note(&key, FIRST)
            .unwrap()
            .note
            .as_deref(),
        Some("Re-added note")
    );
    remove();
    add_note(&worker, &key, FIRST, None);
    assert_eq!(
        worker
            .update_saved_list_item_note(&key, FIRST, stale)
            .unwrap()
            .note
            .as_deref(),
        Some("Winning note"),
    );
}

#[test]
fn list_metadata_saves_merge_disjoint_fields_and_reject_partial_conflicts() {
    let worker = fixture_worker().worker;
    let key = list_fixture(&worker);
    let request = || UpdateSavedListRequest {
        slug: None,
        name: None,
        description: None,
        tags: None,
        archived: None,
    };
    worker
        .update_saved_list(
            &key,
            UpdateSavedListRequest {
                description: Some(edit(Some("Existing description".into()), None)),
                ..request()
            },
        )
        .unwrap();
    let current = worker
        .update_saved_list(
            &key,
            UpdateSavedListRequest {
                name: Some(edit("Planning".into(), "Planning session".into())),
                ..request()
            },
        )
        .unwrap()
        .list;
    assert_eq!(current.description, None);

    let saved = || {
        worker
            .with_state(|session| Ok(session.local_state()?.saved_lists().get(&key)?.unwrap()))
            .unwrap()
    };
    let before_conflict = saved();
    let error = worker
        .update_saved_list(
            &key,
            UpdateSavedListRequest {
                name: Some(edit("Planning".into(), "Other name".into())),
                tags: Some(edit(current.tags.clone(), vec![])),
                ..request()
            },
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::SavedEditConflict);
    assert_eq!(
        error.details.unwrap()["fields"],
        serde_json::json!(["name"])
    );
    assert_eq!(saved(), before_conflict);

    worker
        .update_saved_list(
            &key,
            UpdateSavedListRequest {
                tags: Some(edit(
                    current.tags,
                    vec![" Élite ".into(), "Next".into(), "next".into()],
                )),
                ..request()
            },
        )
        .unwrap();
    worker.update_saved_list(&key, request()).unwrap();
    assert_eq!(saved(), before_conflict);
}

#[test]
fn encounter_metadata_patches_preserve_other_fields_and_validate_atomically() {
    let worker = fixture_worker().worker;
    let original = worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Bridge patrol".into(),
            description: Some("Bridge".into()),
            note: Some("Keep this note".into()),
        })
        .unwrap()
        .encounter;
    let request = || UpdateEncounterRequest {
        tags: None,
        round_duration_seconds: None,
        slug: None,
        name: None,
        description: None,
        note: None,
        archived: None,
    };
    worker
        .update_encounter(
            &original.encounter_key,
            UpdateEncounterRequest {
                archived: Some(edit(original.archived, true)),
                ..request()
            },
        )
        .unwrap();
    worker
        .update_encounter(
            &original.encounter_key,
            UpdateEncounterRequest {
                name: Some(edit(original.name.clone(), "Forest patrol".into())),
                note: Some(edit(Some("Keep this note".into()), None)),
                ..request()
            },
        )
        .unwrap();

    let saved = || {
        worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get(&original.encounter_key)?
                    .unwrap())
            })
            .unwrap()
    };
    let before_conflict = saved();
    assert!(before_conflict.archived);
    assert_eq!(before_conflict.name, "Forest patrol");
    assert_eq!(before_conflict.description.as_deref(), Some("Bridge"));
    assert_eq!(before_conflict.note, None);
    let error = worker
        .update_encounter(
            &original.encounter_key,
            UpdateEncounterRequest {
                archived: Some(edit(original.archived, true)),
                description: Some(edit(Some("Bridge".into()), None)),
                ..request()
            },
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::SavedEditConflict);
    assert_eq!(
        error.details.unwrap()["fields"],
        serde_json::json!(["archived"])
    );
    assert_eq!(saved(), before_conflict);

    let error = worker
        .update_encounter(
            &original.encounter_key,
            UpdateEncounterRequest {
                description: Some(edit(Some("Bridge".into()), None)),
                round_duration_seconds: Some(edit(original.round_duration_seconds, 0)),
                ..request()
            },
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert_eq!(saved(), before_conflict);
    worker
        .update_encounter(&original.encounter_key, request())
        .unwrap();
    assert_eq!(saved(), before_conflict);
}

#[test]
fn concurrent_equivalent_names_create_one_list_and_identify_the_winner() {
    let service = fixture_worker().worker;
    let barrier = std::sync::Barrier::new(2);
    let mut results = std::thread::scope(|threads| {
        let create = |name: &str| {
            barrier.wait();
            service.create_saved_list(CreateSavedListRequest {
                first_item: None,
                name: name.into(),
                slug: None,
                description: None,
                tags: vec![],
            })
        };
        let a = threads.spawn(move || create("Session prep"));
        let b = threads.spawn(move || create(" SESSION PREP "));
        [a.join().unwrap(), b.join().unwrap()]
    });
    results.sort_by_key(Result::is_err);
    let [success, conflict] = results;
    let list = success.unwrap().list;
    let error = conflict.unwrap_err().into_app_error();
    assert_eq!(error.code, AppErrorCode::SavedListNameConflict);
    assert_eq!(error.details.unwrap()["list_key"], list.list_key);
    let saved = service.saved_lists(true).unwrap().lists;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].list_key, list.list_key);
    assert_eq!(saved[0].name, list.name);
    assert_eq!(saved[0].slug, list.slug);
}
