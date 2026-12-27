use crate::test_support::encounter_fixture_worker;
use atlas_app_model::*;

#[test]
fn encounter_index_counts_saved_participants_without_reference_reads() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Counted".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 2,
                initiative: None,
            },
        )
        .unwrap();
    f.worker
        .add_encounter_manual_participant(
            &encounter.encounter_key,
            AddEncounterManualParticipantRequest {
                display_name: "Manual PC".into(),
                max_hp: None,
                current_hp: None,
                initiative: None,
            },
        )
        .unwrap();
    let empty = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Empty".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    atlas_search::test_support::invalidate_reference(
        f.worker.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    executor.fail_after_submissions(0);
    let settings = f
        .worker
        .encounter_settings(&encounter.encounter_key)
        .unwrap();
    assert_eq!(settings.encounter.name, encounter.name);
    assert_eq!(settings.encounter.encounter_key, encounter.encounter_key);
    assert!(settings.revision > 0);
    let index = f.worker.encounters().unwrap();
    assert_eq!(index.encounters.len(), 2);
    assert_eq!(
        index
            .encounters
            .iter()
            .find(|e| e.encounter_key == encounter.encounter_key)
            .unwrap()
            .participant_count,
        3
    );
    assert_eq!(
        index
            .encounters
            .iter()
            .find(|e| e.encounter_key == empty.encounter_key)
            .unwrap()
            .participant_count,
        0
    );
}

#[test]
fn source_free_manual_encounter_never_opens_missing_reference_artifact() {
    let path = crate::test_support::fixture_workspace_path();
    atlas_runtime::initialize_workspace(&path).unwrap();
    let worker = crate::AtlasAppService::new(
        crate::service::RetrievalBackend::command(
            crate::service::CommandRetrievalMode::NoQueryInference,
        ),
        atlas_runtime::AtlasRuntimeOptions {
            default_search_profile: Some(atlas_domain::SearchProfileId::new("bge-base")),
            path_mode: atlas_runtime::AtlasPathMode::Global,
            overrides: atlas_runtime::AtlasPathOverrides {
                index_path: Some(path),
                ..Default::default()
            },
        },
    )
    .unwrap();
    assert!(worker.record_detail("actors:testCreature1000").is_err());
    let encounter = worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Source free".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let detail = worker
        .add_encounter_manual_participant(
            &encounter.encounter_key,
            AddEncounterManualParticipantRequest {
                display_name: "Manual PC".into(),
                max_hp: Some(0),
                current_hp: Some(0),
                initiative: None,
            },
        )
        .and_then(|receipt| worker.encounter(&receipt.encounter_key))
        .unwrap();
    let preview = worker
        .preview_encounter_difficulty(
            &encounter.encounter_key,
            PreviewEncounterDifficultyRequest {
                addition: None,
                expected_revision: detail.revision,
                reference: EncounterDifficultyReferenceInput {
                    party_level: Some(5),
                    party_size: Some(4),
                },
            },
        )
        .unwrap();
    assert_eq!(preview.total_xp, Some(0));
    assert_eq!(preview.party_level, Some(5));
    assert_eq!(detail.artifact_generation, None);
    assert_eq!(
        detail.participants[0].status,
        EncounterParticipantStatusView::Manual
    );
    assert_eq!(detail.participants[0].current_hp, Some(0));
    let mut invalid = worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap()
        .unwrap()
        .participants
        .remove(0);
    invalid.participant_kind = atlas_local_state::ParticipantKind::Creature;
    invalid.record_key = Some("invalid source address".into());
    let projected = super::projection::encounter_detail_from_records(
        worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get_with_participants(&encounter.encounter_key)?)
            })
            .unwrap()
            .unwrap()
            .encounter,
        vec![],
        vec![invalid],
        None,
        Default::default(),
        Default::default(),
        &super::EncounterReadDetail::Full,
    );
    assert!(projected.artifact_generation.is_none());
    assert_eq!(
        projected.participants[0].status,
        EncounterParticipantStatusView::Unresolved
    );
    assert!(projected.participants[0].presentation.is_none());
}

#[test]
fn quantity_add_returns_receipt_when_any_postcommit_retrieval_would_fail() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Atomic quantity".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    // The resolved source is the only permitted retrieval; hydration would fail.
    executor.fail_after_submissions(1);
    let receipt = f
        .worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 3,
                initiative: Some(20),
            },
        )
        .unwrap();
    assert_eq!(receipt.encounter_key, encounter.encounter_key);
    let persisted = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&receipt.encounter_key)?)
        })
        .unwrap()
        .unwrap();
    assert_eq!(persisted.participants.len(), 3);
    assert!(
        persisted
            .participants
            .iter()
            .all(|p| p.current_hp == Some(60))
    );
    assert_eq!(
        f.worker
            .encounter(&receipt.encounter_key)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::QueryFailed
    );
}

#[test]
fn derived_edit_receipt_and_stale_guard_do_not_run_postcommit_hydration() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Revision guard".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let initial = f
        .worker
        .encounter(&encounter.encounter_key)
        .unwrap()
        .participants
        .remove(0);
    let mut deliberate = update(&initial);
    deliberate.participant_variant = Some(EncounterParticipantVariantView::Elite);
    deliberate.side = Some(EncounterParticipantSideView::Ally);
    executor.fail_after_submissions(1);
    let receipt = f
        .worker
        .update_encounter_participant(
            &encounter.encounter_key,
            &initial.participant_key,
            deliberate,
        )
        .unwrap();
    assert_eq!(receipt.encounter_key, encounter.encounter_key);
    let before = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap()
        .unwrap();
    assert_eq!(before.participants[0].max_hp, Some(80));
    assert_eq!(
        before.participants[0].side,
        atlas_local_state::ParticipantSide::Ally
    );
    assert_eq!(
        before.participants[0].hp_origin,
        atlas_local_state::ParticipantHpOrigin::DerivedPristine
    );
    let stale = hp_edit(&initial, EncounterHpAction::UseDerivedMaximum);
    let error = f
        .worker
        .apply_encounter_hp_action(&encounter.encounter_key, &initial.participant_key, stale)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::EncounterParticipantConflict);
    assert_eq!(error.retryable, Some(false));
    assert_eq!(
        error.details.unwrap()["actual_revision"],
        serde_json::json!(before.participants[0].revision)
    );
    assert_eq!(
        f.worker
            .with_state(|session| Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?))
            .unwrap()
            .unwrap(),
        before
    );
}

#[test]
fn invalid_source_and_failed_derivation_leave_local_state_unchanged() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Precommit validation".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let before = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap()
        .unwrap();
    assert!(
        f.worker
            .add_encounter_record_participant(
                &encounter.encounter_key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    participant_variant: None,
                    record_ref: "Test Action 1".into(),
                    quantity: 2,
                    initiative: None,
                }
            )
            .is_err()
    );
    assert_eq!(
        f.worker
            .with_state(|session| Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?))
            .unwrap()
            .unwrap(),
        before
    );
    f.worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let participant = f
        .worker
        .encounter(&encounter.encounter_key)
        .unwrap()
        .participants
        .remove(0);
    let before = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap()
        .unwrap();
    let request = hp_edit(&participant, EncounterHpAction::UseDerivedMaximum);
    executor.fail_after_submissions(0);
    assert_eq!(
        f.worker
            .apply_encounter_hp_action(
                &encounter.encounter_key,
                &participant.participant_key,
                request
            )
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::QueryFailed
    );
    assert_eq!(
        f.worker
            .with_state(|session| Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?))
            .unwrap()
            .unwrap(),
        before
    );
}

#[test]
fn reference_independent_mutations_commit_with_unavailable_artifact() {
    let f = encounter_fixture_worker();
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Unavailable reads".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: Some(20),
            },
        )
        .unwrap();
    let initial = f
        .worker
        .encounter(&encounter.encounter_key)
        .unwrap()
        .participants
        .remove(0);
    atlas_search::test_support::invalidate_reference(
        f.worker.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    let worker = &f.worker;
    let degraded = worker.encounter(&encounter.encounter_key).unwrap();
    assert!(degraded.reference_error.is_some());
    assert_eq!(
        degraded.participants[0].status,
        EncounterParticipantStatusView::Unchecked
    );
    assert_eq!(degraded.artifact_generation, None);
    let key = encounter.encounter_key.clone();
    let assert_receipt = |receipt: EncounterMutationView| assert_eq!(receipt.encounter_key, key);
    assert_receipt(
        worker
            .update_encounter(
                &key,
                UpdateEncounterRequest {
                    tags: None,
                    round_duration_seconds: None,
                    slug: None,
                    name: None,
                    description: Some(FieldEdit {
                        expected: encounter.description,
                        value: Some("Updated".into()),
                    }),
                    note: None,
                    archived: Some(FieldEdit {
                        expected: encounter.archived,
                        value: true,
                    }),
                },
            )
            .unwrap(),
    );
    assert_receipt(
        worker
            .add_encounter_manual_participant(
                &key,
                AddEncounterManualParticipantRequest {
                    display_name: "Manual".into(),
                    max_hp: Some(10),
                    current_hp: Some(10),
                    initiative: Some(15),
                },
            )
            .unwrap(),
    );
    let edit = hp_edit(
        &initial,
        EncounterHpAction::SetCurrent {
            input: hp_value(32).input,
        },
    );
    assert_receipt(
        worker
            .apply_encounter_hp_action(&key, &initial.participant_key, edit)
            .unwrap(),
    );
    assert_receipt(
        worker
            .add_encounter_participant_condition(
                &key,
                &initial.participant_key,
                AddEncounterParticipantConditionRequest {
                    expected_reference_revision: None,
                    request_id: format!(
                        "fixture-tests-367-{}",
                        worker
                            .with_state(|session| Ok(session
                                .local_state()?
                                .encounters()
                                .get(&key)?
                                .unwrap()
                                .revision))
                            .unwrap()
                    ),
                    event_intent: Default::default(),
                    decisions: Default::default(),
                    expected_encounter_revision: worker
                        .with_state(|session| {
                            Ok(session
                                .local_state()?
                                .encounters()
                                .get(&key)?
                                .unwrap()
                                .revision)
                        })
                        .unwrap(),
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    condition_ref: None,
                    name: Some("Custom".into()),
                    value: Some(1),
                    source_participant_key: None,
                    duration: None,
                    note: None,
                },
            )
            .unwrap(),
    );
    let local = worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&key)?)
        })
        .unwrap()
        .unwrap();
    let condition_id = local.participants[0].conditions[0].condition_id;
    let manual_key = local.participants[1].participant_key.clone();
    assert_receipt(
        worker
            .update_encounter_participant_condition(
                &key,
                &initial.participant_key,
                condition_id,
                UpdateEncounterParticipantConditionRequest {
                    expected_reference_revision: None,
                    request_id: "fixture-tests-403".into(),
                    event_intent: Default::default(),
                    decisions: Default::default(),
                    scope: None,
                    extra_action: None,
                    immunity_override: None,
                    parameters: None,
                    origin: None,
                    expected_encounter_revision: local.encounter.revision,
                    condition_ref: None,
                    name: Some("Changed".into()),
                    value: Some(Some(2)),
                    source_participant_key: None,
                    duration: None,
                    note: None,
                },
            )
            .unwrap(),
    );
    assert_receipt(
        worker
            .remove_encounter_participant_condition(
                &key,
                &initial.participant_key,
                condition_id,
                RemoveEncounterParticipantConditionRequest {
                    request_id: "fixture-remove".into(),
                    expected_encounter_revision: worker
                        .with_state(|session| {
                            Ok(session
                                .local_state()?
                                .encounters()
                                .get(&key)?
                                .unwrap()
                                .revision)
                        })
                        .unwrap(),
                    intent: ConditionRemovalIntentView::RemoveEffect,
                },
            )
            .unwrap(),
    );
    assert_receipt(
        worker
            .reorder_encounter_participant(
                &key,
                ReorderEncounterParticipantRequest {
                    participant_key: manual_key.clone(),
                    target_participant_key: initial.participant_key.clone(),
                    placement: atlas_domain::ReorderPlacement::Before,
                },
            )
            .unwrap(),
    );
    assert_receipt(
        worker
            .set_encounter_turn(
                &key,
                SetEncounterTurnRequest {
                    participant_key: initial.participant_key.clone(),
                },
            )
            .unwrap(),
    );
    assert_receipt(
        worker
            .remove_encounter_participant(&key, &manual_key)
            .unwrap(),
    );
    let persisted = worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&key)?)
        })
        .unwrap()
        .unwrap();
    assert_eq!(persisted.participants.len(), 1);
    assert_eq!(persisted.participants[0].current_hp, Some(32));
    assert_eq!(
        persisted.encounter.current_turn_participant_key,
        Some(initial.participant_key)
    );
    let degraded = worker.encounter(&key).unwrap();
    assert_eq!(degraded.participants[0].current_hp, Some(32));
    assert!(degraded.difficulty.total_xp.is_none());
}

#[test]
fn encounter_exchange_preserves_note_links_without_reference_data() {
    let f = crate::test_support::fixture_worker();
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Offline".into(),
            description: None,
            note: Some("[Fountain](record:locations:fountain)".into()),
        })
        .unwrap()
        .encounter;
    atlas_search::test_support::invalidate_reference(
        f.worker.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    let bytes = f.worker.export_encounter(&encounter.encounter_key).unwrap();
    let document: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["version"], 4);
    assert_eq!(document["record_sources"], serde_json::json!([]));
    assert!(document["source_fingerprint"].is_null());
    let copy = f
        .worker
        .import_encounter(bytes.as_slice(), Some("offline-copy".into()))
        .unwrap();
    assert!(!copy.reference_checked);
    assert_eq!(
        serde_json::to_value(copy.missing_records).unwrap(),
        serde_json::json!(["locations:fountain"])
    );
    assert!(copy.changed_records.is_empty());
    assert!(copy.source_changed.is_none());
}

#[test]
fn empty_list_import_remains_available_without_reference() {
    let f = crate::test_support::fixture_worker();
    atlas_search::test_support::invalidate_reference(
        f.worker.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    let imported = f
        .worker
        .import_saved_list(ImportSavedListRequest {
            document: SavedListExportDocumentView {
                format: "pf2e-atlas.saved-list".into(),
                version: 2,
                exported_at: "now".into(),
                list: SavedListExportListView {
                    id: "empty-import".into(),
                    name: "Empty import".into(),
                    description: None,
                    tags: vec![],
                },
                items: vec![],
            },
            id: None,
            replace: false,
        })
        .unwrap();
    assert_eq!(
        imported.resolution,
        ImportedListResolutionView::Checked {
            active_count: 0,
            unresolved_count: 0
        }
    );
    assert!(
        f.worker
            .saved_list_snapshot(
                "empty-import",
                Some(atlas_domain::ResultSort::Random { seed: 4 })
            )
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        f.worker
            .saved_list("empty-import")
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn list_import_preserves_exported_snapshots_without_retrieval_workers() {
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    executor.fail_after_submissions(0);
    let imported = f
        .worker
        .import_saved_list(ImportSavedListRequest {
            document: SavedListExportDocumentView {
                format: "pf2e-atlas.saved-list".into(),
                version: 2,
                exported_at: "now".into(),
                list: SavedListExportListView {
                    id: "imported".into(),
                    name: "Imported".into(),
                    description: None,
                    tags: vec![],
                },
                items: ["actors:testCreature1000", "actors:missing00000000"]
                    .into_iter()
                    .map(|key| SavedListExportItemView {
                        record_key: key.into(),
                        note: None,
                        snapshot: SavedListItemSnapshotView {
                            title: "Snapshot".into(),
                            kind: Some("creature".into()),
                        },
                    })
                    .collect(),
            },
            id: None,
            replace: false,
        })
        .unwrap();
    assert_eq!(
        imported.resolution,
        ImportedListResolutionView::Checked {
            active_count: 1,
            unresolved_count: 1
        }
    );
    let persisted = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .saved_lists()
                .get_with_items("imported")?)
        })
        .unwrap()
        .unwrap();
    assert_eq!(persisted.items[0].record_title_snapshot, "Snapshot");
    assert_eq!(persisted.items[1].record_title_snapshot, "Snapshot");
    assert_eq!(
        f.worker.export_saved_list("imported").unwrap().items.len(),
        2
    );
}

fn hazard(p: &EncounterParticipantView) -> &HazardPresentationView {
    let RecordBodyView::Hazard(h) = &p.presentation.as_ref().unwrap().body else {
        panic!("hazard presentation")
    };
    h
}

pub(super) fn update(p: &EncounterParticipantView) -> UpdateEncounterParticipantEdit {
    UpdateEncounterParticipantEdit {
        expected_revision: p.revision,
        ..Default::default()
    }
}

fn hp_edit(
    p: &EncounterParticipantView,
    action: EncounterHpAction,
) -> ApplyEncounterHpActionRequest {
    ApplyEncounterHpActionRequest {
        request_id: format!("test-hp-edit-{}", p.revision),
        expected_revision: p.revision,
        action,
        context: None,
    }
}

fn hp_value(value: i64) -> EncounterHpValueInput {
    EncounterHpValueInput {
        input: Some(value.to_string()),
    }
}

// Imported or legacy current HP may be outside the table correction clamp.
fn seed_stored_hp(
    worker: &crate::AtlasAppService,
    encounter_key: &str,
    participant_key: &str,
    current_hp: i64,
    explicit_maximum: Option<i64>,
) {
    worker
        .with_write(|session| {
            let store = session.local_state()?.encounters();
            let detail = store.get_with_participants(encounter_key)?.unwrap();
            let saved = detail
                .participants
                .iter()
                .find(|p| p.participant_key == participant_key)
                .unwrap();
            store.update_participant(atlas_local_state::UpdateEncounterParticipant {
                expected_revision: saved.revision,
                participant_key: participant_key.to_owned(),
                display_name: saved.display_name.clone(),
                side: saved.side,
                participant_variant: saved.participant_variant,
                hp_origin: if explicit_maximum.is_some() {
                    atlas_local_state::ParticipantHpOrigin::Explicit
                } else {
                    saved.hp_origin
                },
                variant_origin: saved.variant_origin,
                initiative: saved.initiative,
                max_hp: explicit_maximum.or(saved.max_hp),
                current_hp: Some(current_hp),
                temporary_hp: saved.temporary_hp,
                defeated: saved.defeated,
                hazard_disabled: saved.hazard_disabled,
                hidden: saved.hidden,
                note: saved.note.clone(),
            })?;
            Ok(())
        })
        .unwrap();
}

fn actor(p: &EncounterParticipantView) -> &ActorPresentationView {
    match &p.presentation.as_ref().unwrap().body {
        RecordBodyView::Creature(a) => a,
        RecordBodyView::Hazard(h) => &h.actor,
        _ => panic!("actor presentation"),
    }
}
fn authored_arithmetic_baseline(source: serde_json::Value) -> super::mechanics::StatBlockView {
    let input = atlas_search::test_support::record("actors", "Actor", source);
    super::rules::authored_stat_baseline(&input.record, &"a".repeat(64), None).unwrap()
}

fn worker_arithmetic_baseline(worker: &crate::AtlasAppService) -> super::mechanics::StatBlockView {
    worker
        .with_workspace(&crate::ReadExecutionContext::uncancellable(), |workspace| {
            let retrieval = workspace.retrieval_mut();
            let key = atlas_domain::RecordKey::parse("actors:testCreature1000").unwrap();
            let detail = retrieval
                .get_record(atlas_search::GetRecordRequest {
                    record_key: &key,
                    selected_content: &[],
                })?
                .unwrap();
            Ok(super::rules::authored_stat_baseline(
                &detail.source,
                retrieval.source_fingerprint(),
                None,
            )
            .unwrap())
        })
        .unwrap()
}

#[test]
fn repeated_participants_share_authored_baselines_and_load_source_only_on_request() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Shared authored baseline".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let initial = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 3,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let mut change = update(&initial.participants[0]);
    change.participant_variant = Some(EncounterParticipantVariantView::Elite);
    {
        let participant_key = initial.participants[0].participant_key.clone();
        f.worker
            .update_encounter_participant(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    f.worker
        .add_encounter_participant_condition(
            &e.encounter_key,
            &initial.participants[0].participant_key,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: format!(
                    "fixture-tests-665-{}",
                    f.worker.encounter(&e.encounter_key).unwrap().revision
                ),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: f.worker.encounter(&e.encounter_key).unwrap().revision,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                condition_ref: Some("conditionitems:fesd1n5eVhpCSS18".into()),
                name: None,
                value: Some(1),
                source_participant_key: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
    f.worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Hazard 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let lookup_for_conditions = e.encounter_key.clone();
    let lookup = e.encounter_key.clone();
    let (detail, metrics, authored, baselines) = f
        .worker
        .with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |workspace| {
                workspace.retrieval().reset_read_metrics();
                crate::presentation::actor::authored_projection_count(true);
                super::mechanics::baseline_count(true);
                let snapshot = workspace
                    .local_state()?
                    .encounters()
                    .get_with_participants(&lookup)?
                    .unwrap();
                let detail = super::projection::encounter_detail_view(
                    workspace.retrieval_mut(),
                    snapshot.encounter,
                    vec![],
                    snapshot.participants,
                    &super::EncounterReadDetail::Full,
                )?;
                Ok((
                    detail,
                    workspace.retrieval().read_metrics(),
                    crate::presentation::actor::authored_projection_count(false),
                    super::mechanics::baseline_count(false),
                ))
            },
        )
        .unwrap();
    assert!(detail.artifact_generation.is_some());
    assert_eq!(metrics.source_body_decodes, 2);
    assert_eq!(metrics.prepared_content_batches, 0);
    assert_eq!((authored, baselines), (2, 2));
    let participants = f
        .worker
        .with_state(move |session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&lookup_for_conditions)?
                .unwrap()
                .participants)
        })
        .unwrap();
    let conditions =
        super::hydration::read_condition_subjects(&f.worker, participants.iter()).unwrap();
    assert_eq!(conditions.len(), participants.len());
    assert_eq!(f.worker.last_read_metrics().source_body_decodes, 2);
    let compact = f
        .worker
        .encounter_projected(
            &e.encounter_key,
            Default::default(),
            super::EncounterReadDetail::Compact,
        )
        .unwrap();
    assert_eq!(compact.difficulty, detail.difficulty);
    for (row, full) in compact.participants.iter().zip(&detail.participants) {
        assert!(row.presentation.is_none());
        assert!(row.spellcasting.is_none());
        assert!(row.ability_states.is_none());
        assert!(row.turn_resources.is_none());
        assert_eq!(
            (&row.status, &row.effective_max_hp, row.current_hp),
            (&full.status, &full.effective_max_hp, full.current_hp)
        );
    }
    let selected = f
        .worker
        .encounter_projected(
            &e.encounter_key,
            Default::default(),
            super::EncounterReadDetail::Participant(detail.participants[0].participant_key.clone()),
        )
        .unwrap();
    assert_eq!(selected.participants, detail.participants[..1]);
    assert_eq!(
        selected.encounter.participant_count,
        detail.encounter.participant_count
    );
    let context = f
        .worker
        .encounter_addition_context(&e.encounter_key)
        .unwrap();
    assert_eq!(
        (context.difficulty, context.artifact_generation),
        (
            detail.difficulty.clone(),
            detail.artifact_generation.clone()
        )
    );
    assert_eq!(
        f.worker
            .encounter_revision(&e.encounter_key)
            .unwrap()
            .revision,
        detail.revision
    );

    assert!(
        detail
            .participants
            .iter()
            .all(|p| p.presentation.as_ref().unwrap().content.is_empty())
    );
    assert_eq!(
        actor(&detail.participants[0]).armor_class.value,
        Some(23.into())
    );
    assert_eq!(
        actor(&detail.participants[1]).armor_class.value,
        Some(22.into())
    );
    assert_eq!(
        actor(&detail.participants[2]).armor_class.value,
        Some(22.into())
    );
    assert_eq!(
        (detail.participants[0].max_hp, detail.participants[1].max_hp),
        (Some(80), Some(60))
    );
    assert_eq!(
        hazard(&detail.participants[3]).hardness.value,
        Some(8.into())
    );
    let source_request = RecordDetailRequest {
        include_build_choices: false,
        include_section_rendering: false,
        expected_artifact_generation: None,
        spell_rank: None,
        record_key: detail.participants[0].record_key.clone().unwrap(),
        owners: vec![],
        fields: vec!["/system/details/publicNotes".into()],
        passage: None,
        source_fingerprint: None,
    };
    let (source, metrics) = f
        .worker
        .with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |workspace| {
                workspace.retrieval().reset_read_metrics();
                let (_, source) = crate::records::read_record_detail(
                    workspace.retrieval_mut(),
                    source_request.into_selection(),
                    false,
                )?;
                Ok((source, workspace.retrieval().read_metrics()))
            },
        )
        .unwrap();
    assert_eq!(metrics.source_body_decodes, 1);
    assert_eq!(metrics.prepared_content_batches, 1);
    assert_eq!(source.presentation.content.len(), 1);
    let PreparedFieldBodyView::Html { html, .. } = &source.presentation.content[0].body else {
        panic!("prepared HTML")
    };
    assert!(html.contains("Creature prose"));

    let workspace = atlas_runtime::Workspace::existing(f.worker.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let hazard_key = participants[3].record_key.as_deref().unwrap();
    assert_eq!(write.connection().execute(
        "DELETE FROM record_bodies WHERE record_id=(SELECT record_id FROM records WHERE key=?1)",
        [hazard_key],
    ).unwrap(), 1);
    write.commit().unwrap();
    let with_unavailable =
        super::hydration::read_condition_subjects(&f.worker, participants.iter()).unwrap();
    for participant in &participants[..3] {
        let before = &conditions[&participant.participant_key];
        let after = &with_unavailable[&participant.participant_key];
        assert_eq!(after.unavailable_reason, before.unavailable_reason);
        assert_eq!(
            after.immunities.authored_complete,
            before.immunities.authored_complete
        );
    }
    assert_eq!(
        with_unavailable[&participants[3].participant_key]
            .unavailable_reason
            .as_deref(),
        Some("Source conditions are unavailable.")
    );
}

#[test]
fn strike_status_penalties_preserve_strongest_and_suppressed_explanations_in_both_orders() {
    for conditions in [
        [
            ("conditionitems:TBSHQspnbcqxsmjL", 2),
            ("conditionitems:fesd1n5eVhpCSS18", 1),
        ],
        [
            ("conditionitems:fesd1n5eVhpCSS18", 1),
            ("conditionitems:TBSHQspnbcqxsmjL", 2),
        ],
    ] {
        let f = encounter_fixture_worker();
        let e = f
            .worker
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Strike explanations".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter;
        let detail = f
            .worker
            .add_encounter_record_participant(
                &e.encounter_key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    participant_variant: None,
                    record_ref: "Test Creature 1".into(),
                    quantity: 1,
                    initiative: None,
                },
            )
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .unwrap();
        for (reference, value) in conditions {
            f.worker
                .add_encounter_participant_condition(
                    &e.encounter_key,
                    &detail.participants[0].participant_key,
                    AddEncounterParticipantConditionRequest {
                        expected_reference_revision: None,
                        request_id: format!(
                            "fixture-tests-816-{}",
                            f.worker.encounter(&e.encounter_key).unwrap().revision
                        ),
                        event_intent: Default::default(),
                        decisions: Default::default(),
                        expected_encounter_revision: f
                            .worker
                            .encounter(&e.encounter_key)
                            .unwrap()
                            .revision,
                        scope: Default::default(),
                        extra_action: Default::default(),
                        immunity_override: false,
                        parameters: Default::default(),
                        origin: None,
                        condition_ref: Some(reference.into()),
                        name: None,
                        value: Some(value),
                        source_participant_key: None,
                        duration: None,
                        note: None,
                    },
                )
                .unwrap();
        }
        let detail = f.worker.encounter(&e.encounter_key).unwrap();
        let attack = &actor(&detail.participants[0])
            .activities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .find(|a| a.title == "Claw")
            .unwrap()
            .attack;
        assert_eq!(attack.value, Some(10.into()));
        let explanation = attack.adjustment.as_ref().unwrap();
        assert_eq!(explanation.authored, serde_json::Number::from(12));
        assert_eq!(
            explanation
                .applied
                .iter()
                .map(|m| m.value)
                .collect::<Vec<_>>(),
            vec![-2]
        );
        assert_eq!(
            explanation
                .suppressed
                .iter()
                .map(|m| m.value)
                .collect::<Vec<_>>(),
            vec![-1]
        );
        assert!(
            explanation
                .applied
                .iter()
                .chain(&explanation.suppressed)
                .all(|m| m.modifier_type == StatModifierTypeView::Status && !m.source.is_empty())
        );
    }
}

#[test]
fn composed_strike_keeps_suppressed_only_explanation_without_inventing_an_applied_effect() {
    let f = encounter_fixture_worker();
    let authored = f
        .worker
        .record_detail("actors:testCreature1000")
        .unwrap()
        .presentation;
    let mut workspace = worker_arithmetic_baseline(&f.worker);
    workspace
        .activities
        .iter_mut()
        .find(|a| a.label == "Claw")
        .unwrap()
        .rolls[0]
        .suppressed_modifiers
        .push(super::mechanics::Modifier {
            source: "Frightened".into(),
            label: "Frightened".into(),
            modifier_type: super::mechanics::ModifierType::Status,
            value: -1,
        });
    let composed = crate::presentation::compose_participant(authored, &workspace, false);
    let RecordBodyView::Creature(actor) = composed.body else {
        panic!("creature")
    };
    let attack = &actor
        .activities
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|a| a.title == "Claw")
        .unwrap()
        .attack;
    assert_eq!(attack.value, Some(12.into()));
    let explanation = attack.adjustment.as_ref().unwrap();
    assert!(explanation.applied.is_empty());
    assert_eq!(explanation.suppressed.len(), 1);
    assert_eq!(explanation.suppressed[0].source, "Frightened");
    assert_eq!(explanation.suppressed[0].value, -1);
}
#[test]
fn encounter_projection_keeps_semantic_statistics_and_authored_context() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Semantic actor".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let a = actor(&d.participants[0]);
    assert_eq!(a.armor_class.value, Some(22.into()));
    assert_eq!(a.saves.fortitude.value, Some(15.into()));
    assert_eq!(
        a.abilities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .find(|value| value.key == "str")
            .unwrap()
            .modifier
            .value,
        Some(4.into())
    );
    assert_eq!(
        a.skills
            .value
            .as_ref()
            .unwrap()
            .iter()
            .find(|value| value.key == "athletics")
            .unwrap()
            .modifier
            .value,
        Some(9.into())
    );
    assert_eq!(a.land_speed.value, Some(25.into()));
    assert!(a.runtime.as_ref().unwrap().action_budget.is_some());
    let arcana = a
        .skills
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|skill| skill.key == "arcana")
        .unwrap();
    let alternate = &arcana.conditional.value.as_ref().unwrap()[0];
    assert_eq!(arcana.modifier.value, Some(7.into()));
    assert_eq!(alternate.modifier.value, Some(11.into()));
    assert_eq!(alternate.label.value.as_deref(), Some("Identifying spells"));
    let athletics = a
        .skills
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|skill| skill.key == "athletics")
        .unwrap();
    assert!(athletics.conditional.value.is_none());
    let authored = d.participants[0].presentation.clone().unwrap();
    let block = worker_arithmetic_baseline(&f.worker);
    let unresolved = crate::presentation::compose_participant(authored, &block, true);
    let RecordBodyView::Creature(unresolved) = unresolved.body else {
        panic!("expected creature presentation");
    };
    let alternate = &unresolved
        .skills
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|skill| skill.key == "arcana")
        .unwrap()
        .conditional
        .value
        .as_ref()
        .unwrap()[0]
        .modifier;
    assert_eq!(alternate.state, atlas_domain::QueryFieldState::Missing);
    assert_eq!(alternate.value, None);
    assert_eq!(alternate.adjustment.as_ref().unwrap().authored, 11.into());
    assert!(
        a.activities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .any(|v| v.title == "Breath Weapon")
    );
}

#[test]
fn alternate_skill_value_includes_weak_and_condition_adjustments() {
    let f = encounter_fixture_worker();
    let key = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Alternate skills".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter
        .encounter_key;
    f.worker
        .add_encounter_record_participant(
            &key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: Some(EncounterParticipantVariantView::Weak),
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let detail = f.worker.encounter(&key).unwrap();
    let participant = &detail.participants[0];
    f.worker
        .add_encounter_participant_condition(
            &key,
            &participant.participant_key,
            AddEncounterParticipantConditionRequest {
                condition_ref: Some(
                    super::conditions::ConditionRule::Frightened
                        .definition()
                        .record_key
                        .into(),
                ),
                value: Some(1),
                expected_reference_revision: None,
                request_id: crate::test_support::next_request_id(),
                expected_encounter_revision: detail.revision,
                event_intent: Default::default(),
                decisions: Default::default(),
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                name: None,
                source_participant_key: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
    let adjusted = f.worker.encounter(&key).unwrap();
    let skills = actor(&adjusted.participants[0])
        .skills
        .value
        .as_ref()
        .unwrap();
    let arcana = skills.iter().find(|skill| skill.key == "arcana").unwrap();
    let alternate = &arcana.conditional.value.as_ref().unwrap()[0].modifier;
    assert_eq!(arcana.modifier.value, Some(4.into()));
    assert_eq!(alternate.value, Some(8.into()));
    assert_eq!(
        arcana.conditional.value.as_ref().unwrap()[1].modifier.value,
        Some(3.into())
    );
    let calculation = alternate.adjustment.as_ref().unwrap();
    assert_eq!(calculation.authored, 11.into());
    assert_eq!(
        calculation
            .applied
            .iter()
            .map(|modifier| modifier.value)
            .collect::<Vec<_>>(),
        [-2, -1]
    );
}

#[test]
fn derived_capacity_changes_clamp_valid_damage_at_zero_and_preserve_manual_outliers() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "HP boundaries".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let mut change = update(&d.participants[0]);
    change.participant_variant = Some(EncounterParticipantVariantView::Elite);
    let p = {
        let participant_key = d.participants[0].participant_key.clone();
        f.worker
            .update_encounter_participant(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    let change = hp_edit(
        &p,
        EncounterHpAction::SetCurrent {
            input: hp_value(3).input,
        },
    );
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .apply_encounter_hp_action(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    let mut change = update(&p);
    change.participant_variant = Some(EncounterParticipantVariantView::Normal);
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .update_encounter_participant(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(60), Some(0)));
    for current in [400, -5] {
        let p = f
            .worker
            .encounter(&e.encounter_key)
            .unwrap()
            .participants
            .remove(0);
        seed_stored_hp(
            &f.worker,
            &e.encounter_key,
            &p.participant_key,
            current,
            None,
        );
        let p = f
            .worker
            .encounter(&e.encounter_key)
            .unwrap()
            .participants
            .remove(0);
        let mut change = update(&p);
        change.participant_variant = Some(EncounterParticipantVariantView::Elite);
        let p = {
            let participant_key = p.participant_key.clone();
            f.worker
                .update_encounter_participant(&e.encounter_key, &participant_key, change)
                .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
                .map(|detail| {
                    detail
                        .participants
                        .into_iter()
                        .find(|p| p.participant_key == participant_key)
                        .unwrap()
                })
        }
        .unwrap();
        assert_eq!(p.current_hp, Some(current));
    }
}

#[test]
fn known_normal_hp_does_not_require_level_and_runtime_level_uses_foundry_bounds() {
    use atlas_local_state::ParticipantVariant;
    let input = atlas_search::test_support::record(
        "actors",
        "Actor",
        serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":{"adjustment":null,"hp":{"max":60}}}}),
    );
    assert_eq!(
        super::mechanics::effective_max(&input.record, Some(ParticipantVariant::Normal)),
        Some(60)
    );
    assert_eq!(
        super::mechanics::effective_max(&input.record, Some(ParticipantVariant::Elite)),
        None
    );
    for (level, variant, expected) in [
        (i64::MIN, ParticipantVariant::Normal, -1),
        (-5, ParticipantVariant::Elite, 1),
        (0, ParticipantVariant::Elite, 2),
        (1, ParticipantVariant::Weak, -1),
        (i64::MAX, ParticipantVariant::Normal, 100),
        (200, ParticipantVariant::Elite, 101),
        (200, ParticipantVariant::Weak, 99),
    ] {
        assert_eq!(
            super::mechanics::adjusted_npc_level(level, variant),
            expected
        );
    }
}
#[test]
fn derived_hp_follows_pristine_variant_then_preserves_damage_and_explicit_capacity() {
    let f = encounter_fixture_worker();
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "HP policy".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let detail = f
        .worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let p = &detail.participants[0];
    assert_eq!((p.max_hp, p.current_hp), (Some(60), Some(60)));
    assert_eq!(p.hp_origin, "derived_pristine");
    assert_eq!(p.variant_origin, "inherited_known");
    let mut change = update(p);
    change.participant_variant = Some(EncounterParticipantVariantView::Elite);
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .update_encounter_participant(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(80), Some(80)));
    let block = actor(&p);
    assert_eq!(
        block.armor_class.value.clone().unwrap(),
        serde_json::Number::from(24)
    );
    assert_eq!(
        block
            .activities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .find(|a| a.title == "Claw")
            .unwrap()
            .damage
            .value
            .as_ref()
            .unwrap()[0]
            .formula
            .value
            .as_deref()
            .unwrap(),
        "(1d6+4)+2"
    );
    let arcana = block
        .skills
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|skill| skill.key == "arcana")
        .unwrap();
    let alternate = &arcana.conditional.value.as_ref().unwrap()[0];
    assert_eq!(arcana.modifier.value, Some(9.into()));
    assert_eq!(alternate.modifier.value, Some(13.into()));
    assert_eq!(alternate.label.value.as_deref(), Some("Identifying spells"));
    let change = hp_edit(
        &p,
        EncounterHpAction::SetValues {
            current: Some(hp_value(55)),
            maximum: None,
            temporary: Some("9".into()),
        },
    );
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .apply_encounter_hp_action(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!(p.hp_origin, "derived_edited");
    let mut change = update(&p);
    change.participant_variant = Some(EncounterParticipantVariantView::Weak);
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .update_encounter_participant(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!(
        (p.max_hp, p.current_hp, p.temporary_hp),
        (Some(45), Some(20), 9)
    );
    let participant_key = p.participant_key;
    seed_stored_hp(
        &f.worker,
        &encounter.encounter_key,
        &participant_key,
        -5,
        Some(200),
    );
    let p = f
        .worker
        .encounter(&encounter.encounter_key)
        .unwrap()
        .participants
        .into_iter()
        .find(|p| p.participant_key == participant_key)
        .unwrap();
    assert_eq!(p.hp_origin, "explicit");
    let mut change = update(&p);
    change.participant_variant = Some(EncounterParticipantVariantView::Normal);
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .update_encounter_participant(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(200), Some(-5)));
    let read = f.worker.encounter(&encounter.encounter_key).unwrap();
    assert_eq!(
        (read.participants[0].max_hp, read.participants[0].current_hp),
        (Some(200), Some(-5))
    );
}

#[test]
fn same_value_hp_edit_is_preserved_and_manual_hp_is_never_clamped() {
    let f = encounter_fixture_worker();
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Manual HP".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let detail = f
        .worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let change = hp_edit(
        &detail.participants[0],
        EncounterHpAction::SetCurrent {
            input: detail.participants[0].current_hp.map(|hp| hp.to_string()),
        },
    );
    let p = {
        let participant_key = detail.participants[0].participant_key.clone();
        f.worker
            .apply_encounter_hp_action(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!(p.hp_origin, "derived_edited");
    let change = hp_edit(
        &p,
        EncounterHpAction::SetCurrent {
            input: hp_value(400).input,
        },
    );
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .apply_encounter_hp_action(&encounter.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!(p.current_hp, Some(400));
    let detail = f
        .worker
        .add_encounter_manual_participant(
            &encounter.encounter_key,
            AddEncounterManualParticipantRequest {
                display_name: "PC".into(),
                max_hp: Some(10),
                current_hp: Some(-2),
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let p = detail
        .participants
        .iter()
        .find(|p| p.display_name == "PC")
        .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(10), Some(-2)));
    assert_eq!(p.hp_origin, "explicit");
}

#[test]
fn hp_numeric_policy_does_not_coerce_fractional_or_unsigned_out_of_range_values() {
    for n in [
        serde_json::Number::from(u64::MAX),
        serde_json::Number::from_f64(1.5).unwrap(),
    ] {
        assert_eq!(super::mechanics::integer(&n), None);
    }
    assert_eq!(
        super::mechanics::integer(&serde_json::Number::from(i64::MAX)),
        Some(i64::MAX)
    );
    assert_eq!(
        super::mechanics::integer(&serde_json::Number::from_f64(60.0).unwrap()),
        Some(60)
    );
}

#[test]
fn inherited_elite_applies_once_and_unrecognized_adjustment_defaults_to_normal() {
    use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
    use atlas_search::test_support::{open_source_fixture, record};
    use serde_json::json;
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(open_source_fixture(
            vec![
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"elite00000000000","name":"Elite source","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":"elite","hp":{"max":60},"ac":{"value":22}}}}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"unknown000000000","name":"Unknown adjustment","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":"bad","hp":{"max":60}}}}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"fraction00000000","name":"Fractional HP","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"hp":{"max":60.5}}}}),
                ),
            ],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Source adjustment".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let add = |name: &str| {
        f.worker
            .add_encounter_record_participant(
                &e.encounter_key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    participant_variant: None,
                    record_ref: name.into(),
                    quantity: 1,
                    initiative: None,
                },
            )
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .unwrap()
    };
    let detail = add("Elite source");
    let p = &detail.participants[0];
    assert_eq!((p.max_hp, p.current_hp), (Some(80), Some(80)));
    assert_eq!(
        p.participant_variant,
        EncounterParticipantVariantView::Elite
    );
    assert_eq!(
        actor(p).armor_class.value.clone().unwrap(),
        serde_json::Number::from(24)
    );
    f.worker
        .update_encounter(
            &e.encounter_key,
            UpdateEncounterRequest {
                tags: None,
                round_duration_seconds: None,
                slug: None,
                name: None,
                description: None,
                note: None,
                archived: Some(FieldEdit {
                    expected: e.archived,
                    value: true,
                }),
            },
        )
        .unwrap();
    let mut change = update(p);
    change.participant_variant = Some(EncounterParticipantVariantView::Normal);
    let p = {
        let participant_key = p.participant_key.clone();
        f.worker
            .update_encounter_participant(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(60), Some(60)));
    assert_eq!(p.hp_origin, "derived_pristine");
    let detail = add("Unknown adjustment");
    let p = detail
        .participants
        .iter()
        .find(|p| p.display_name == "Unknown adjustment")
        .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (Some(60), Some(60)));
    assert_eq!(p.variant_origin, "default_unadjusted");
    let detail = add("Fractional HP");
    let p = detail
        .participants
        .iter()
        .find(|p| p.display_name == "Fractional HP")
        .unwrap();
    assert_eq!((p.max_hp, p.current_hp), (None, None));
}

#[test]
fn conditions_stack_known_penalties_and_preserve_unapplied_context() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Conditions".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let detail = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let key = detail.participants[0].participant_key.clone();
    for (reference, value) in [
        ("conditionitems:TBSHQspnbcqxsmjL", 2),
        ("conditionitems:fesd1n5eVhpCSS18", 1),
    ] {
        f.worker
            .add_encounter_participant_condition(
                &e.encounter_key,
                &key,
                AddEncounterParticipantConditionRequest {
                    expected_reference_revision: None,
                    request_id: format!(
                        "fixture-tests-1566-{}",
                        f.worker.encounter(&e.encounter_key).unwrap().revision
                    ),
                    event_intent: Default::default(),
                    decisions: Default::default(),
                    expected_encounter_revision: f
                        .worker
                        .encounter(&e.encounter_key)
                        .unwrap()
                        .revision,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    condition_ref: Some(reference.into()),
                    name: None,
                    value: Some(value),
                    source_participant_key: None,
                    duration: None,
                    note: None,
                },
            )
            .unwrap();
    }
    let detail = f.worker.encounter(&e.encounter_key).unwrap();
    let block = actor(&detail.participants[0]);
    let ac = &block.armor_class;
    assert_eq!(ac.value.clone().unwrap(), serde_json::Number::from(20));
    assert_eq!(ac.adjustment.as_ref().unwrap().suppressed.len(), 1);
    assert_eq!(
        block
            .activities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .find(|a| a.title == "Claw")
            .unwrap()
            .attack
            .value
            .clone()
            .unwrap(),
        serde_json::Number::from(10)
    );
    assert!(
        block
            .activities
            .value
            .as_ref()
            .unwrap()
            .iter()
            .any(|a| a.title == "Breath Weapon"
                && a.attack.value.is_none()
                && a.damage.value.is_none())
    );
}

#[test]
fn movement_restrictions_do_not_compound_across_sources_or_depend_on_order() {
    use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
    use atlas_search::test_support::{open_source_fixture, record};
    use serde_json::{Number, json};
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(open_source_fixture([30i64, i64::MAX,4,0].into_iter().enumerate().map(|(i,speed)| record("actors","Actor",json!({"_id":format!("speed{i:011}"),"type":"npc","name":format!("Speed {speed}"),"system":{"attributes":{"adjustment":null,"speed":{"value":speed,"otherSpeeds":[]}}}}))).collect(),false)?)
        },
    ));
    for (baseline, expected) in [
        (30i64, 20i64),
        (i64::MAX, 9_223_372_036_854_775_797),
        (4, 5),
        (0, 0),
    ] {
        for immobilized_order in [None, Some(0), Some(2)] {
            let encounter = f
                .worker
                .create_encounter(CreateEncounterRequest {
                    tags: vec![],
                    name: format!("Movement {baseline} {immobilized_order:?}"),
                    description: None,
                    note: None,
                })
                .unwrap()
                .encounter;
            let detail = f
                .worker
                .add_encounter_record_participant(
                    &encounter.encounter_key,
                    AddEncounterRecordParticipantRequest {
                        request_id: crate::test_support::next_request_id(),
                        creature_scenario: None,
                        participant_variant: None,
                        record_ref: format!("Speed {baseline}"),
                        quantity: 3,
                        initiative: None,
                    },
                )
                .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
                .unwrap();
            let participants = detail.participants;
            let mut conditions = vec![
                "conditionitems:D5mg6Tc7Jzrj6ro7",
                "conditionitems:D5mg6Tc7Jzrj6ro7",
            ];
            if let Some(position) = immobilized_order {
                conditions.insert(position, "conditionitems:eIcWbB5o3pP6OIMe");
            }
            for (i, condition) in conditions.iter().enumerate() {
                f.worker
                    .add_encounter_participant_condition(
                        &encounter.encounter_key,
                        &participants[0].participant_key,
                        AddEncounterParticipantConditionRequest {
                            expected_reference_revision: None,
                            request_id: format!(
                                "fixture-tests-1664-{}",
                                f.worker
                                    .encounter(&encounter.encounter_key)
                                    .unwrap()
                                    .revision
                            ),
                            event_intent: Default::default(),
                            decisions: Default::default(),
                            expected_encounter_revision: f
                                .worker
                                .encounter(&encounter.encounter_key)
                                .unwrap()
                                .revision,
                            scope: Default::default(),
                            extra_action: Default::default(),
                            immunity_override: false,
                            parameters: Default::default(),
                            origin: None,
                            condition_ref: Some((*condition).into()),
                            name: None,
                            value: None,
                            source_participant_key: Some(
                                participants[1 + i % 2].participant_key.clone(),
                            ),
                            duration: None,
                            note: None,
                        },
                    )
                    .unwrap();
            }
            let detail = f.worker.encounter(&encounter.encounter_key).unwrap();
            let participant = &detail.participants[0];
            let block = actor(participant);
            let speed = &block.land_speed;
            assert_eq!(
                speed
                    .adjustment
                    .as_ref()
                    .map(|a| a.authored.clone())
                    .or_else(|| speed.value.clone())
                    .unwrap(),
                Number::from(baseline)
            );
            assert_eq!(
                speed.value.clone().unwrap(),
                Number::from(expected),
                "{baseline} {immobilized_order:?}"
            );
            assert_eq!(speed.adjustment.as_ref().unwrap().notes.len(), 1);

            assert_eq!(
                participant
                    .conditions
                    .iter()
                    .filter(
                        |c| c.condition_key.as_deref() == Some("conditionitems:D5mg6Tc7Jzrj6ro7")
                    )
                    .count(),
                2
            );
        }
    }
}

#[test]
fn artifact_rebuild_does_not_reinitialize_capacity_or_current_hp() {
    use crate::test_support::publish_input;
    use atlas_search::test_support::{input, record};
    use serde_json::json;
    let before = encounter_fixture_worker();
    let e = before
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Rebuild".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = before
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| before.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let change = hp_edit(
        &d.participants[0],
        EncounterHpAction::SetValues {
            current: Some(hp_value(17)),
            maximum: None,
            temporary: Some("4".into()),
        },
    );
    {
        let participant_key = d.participants[0].participant_key.clone();
        before
            .worker
            .apply_encounter_hp_action(&e.encounter_key, &participant_key, change)
            .and_then(|receipt| before.worker.encounter(&receipt.encounter_key))
            .map(|detail| {
                detail
                    .participants
                    .into_iter()
                    .find(|p| p.participant_key == participant_key)
                    .unwrap()
            })
    }
    .unwrap();
    let updated = input(
        vec![record(
            "actors",
            "Actor",
            json!({"_id":"testCreature1000","type":"npc","name":"Updated creature","system":{"details":{"level":{"value":6}},"attributes":{"adjustment":null,"hp":{"max":120},"ac":{"value":24}}}}),
        )],
        false,
    );
    publish_input(before.worker.workspace_path(), &updated).unwrap();
    let d = before.worker.encounter(&e.encounter_key).unwrap();
    let p = &d.participants[0];
    assert_eq!(
        (p.max_hp, p.current_hp, p.temporary_hp),
        (Some(60), Some(17), 4)
    );
    assert_eq!(p.hp_origin, "derived_edited");
    assert_eq!(p.record.as_ref().unwrap().title, "Updated creature");
    assert_eq!(
        actor(p).maximum_hp.value.clone().unwrap(),
        // Encounter presentation follows the retained capacity, not a source rebuild.
        serde_json::Number::from(60)
    );
}

#[test]
fn hazard_uses_authored_hp_hardness_and_stealth_without_npc_adjustments() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Hazard".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Hazard 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let p = &d.participants[0];
    assert_eq!((p.max_hp, p.current_hp), (Some(40), Some(40)));
    assert_eq!(
        hazard(p).hardness.value.clone().unwrap(),
        serde_json::Number::from(8)
    );
    assert_eq!(
        hazard(p).stealth.value.clone().unwrap(),
        serde_json::Number::from(12)
    );
    assert!(p.turn_resources.is_none());
    assert!(p.inherent_conditions.as_ref().unwrap().entries.is_empty());
    let mut change = update(p);
    change.participant_variant = Some(EncounterParticipantVariantView::Elite);
    let error = f
        .worker
        .update_encounter_participant(&e.encounter_key, &p.participant_key, change)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    let after = f.worker.encounter(&e.encounter_key).unwrap();
    assert_eq!(after.revision, d.revision);
    let p = &after.participants[0];
    assert_eq!((p.max_hp, p.current_hp), (Some(40), Some(40)));
    assert_eq!(
        actor(p).armor_class.value.clone().unwrap(),
        serde_json::Number::from(18)
    );
}

#[test]
fn lore_and_nondamaging_casting_entries_keep_authored_mechanics() {
    let block = authored_arithmetic_baseline(
        serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{"_id":"bbbbbbbbbbbbbbbb","type":"lore","name":"Sailing Lore","system":{"mod":{"value":14},"variants":{"storm":{"label":"Storm navigation","options":"Only while navigating a storm"}}}},{"_id":"cccccccccccccccc","type":"spellcastingEntry","name":"Arcane Spells","system":{"description":{"value":"<p>Cast authored spells</p>"}}}]}),
    );
    let lore = block
        .values
        .iter()
        .find(|v| v.label == "Sailing Lore")
        .unwrap();
    assert_eq!(lore.base_value, serde_json::Number::from(14));
    let casting = block
        .activities
        .iter()
        .find(|a| a.label == "Arcane Spells")
        .unwrap();
    assert!(casting.rolls.is_empty() && casting.damage.is_empty());
    assert_eq!(casting.navigation.owners.len(), 1);
}

#[test]
fn nondamaging_owned_effects_keep_checked_navigation() {
    let block = authored_arithmetic_baseline(
        serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{"type":"effect","name":"Aura","system":{"description":{"value":"<p>Authored effect</p>"}}}]}),
    );
    let effect = &block.activities[0];
    assert_eq!(effect.label, "Aura");
    assert!(effect.rolls.is_empty() && effect.damage.is_empty());
    assert_eq!(effect.navigation.source_fingerprint, Some("a".repeat(64)));
}

#[test]
fn omitted_adjustment_under_known_attributes_defaults_local_hp_without_rewriting_source() {
    use atlas_local_state::{ParticipantVariant, ParticipantVariantOrigin};
    use atlas_record::source_record::{SourceFieldView, SourceQueryView};
    for (attributes, origin, max) in [
        (
            serde_json::json!({"hp":{"max":20}}),
            ParticipantVariantOrigin::DefaultUnadjusted,
            Some(20),
        ),
        (
            serde_json::json!({"adjustment":"bad","hp":{"max":20}}),
            ParticipantVariantOrigin::InheritedUnknown,
            None,
        ),
        (
            serde_json::Value::Null,
            ParticipantVariantOrigin::InheritedUnknown,
            None,
        ),
    ] {
        let input = atlas_search::test_support::record(
            "actors",
            "Actor",
            serde_json::json!({"_id":"LHHgGSs0ELCR4CYK","type":"npc","name":"Ghoul","system":{"attributes":attributes}}),
        );
        let (variant, actual_origin) = super::mechanics::initial_variant(&input.record);
        assert_eq!(actual_origin, origin);
        assert_eq!(super::mechanics::effective_max(&input.record, variant), max);
        if origin == ParticipantVariantOrigin::DefaultUnadjusted {
            assert_eq!(variant, Some(ParticipantVariant::Normal));
            assert!(matches!(
                SourceQueryView::new(input.record.source(), "actors", "")
                    .actor()
                    .authored_adjustment(),
                SourceFieldView::Missing
            ));
        }
    }
    let executor = crate::executor::RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(atlas_search::test_support::open_source_fixture(
            vec![atlas_search::test_support::record(
                "actors",
                "Actor",
                serde_json::json!({"_id":"LHHgGSs0ELCR4CYK","type":"npc","name":"Ghoul","system":{"attributes":{"hp":{"max":20}}}}),
            )],
            false,
        )?)
    });
    let f = crate::test_support::fixture_worker_with_executor(executor);
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Default adjustment".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Ghoul".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    assert_eq!(
        (d.participants[0].max_hp, d.participants[0].current_hp),
        (Some(20), Some(20))
    );
    assert_eq!(d.participants[0].variant_origin, "default_unadjusted");
}

#[test]
#[ignore = "requires the pinned source corpus; run explicitly for cutover evidence"]
fn corpus_npc_adjustment_defaults_preserve_typed_ghoul_hp() {
    use atlas_foundry_model::{SourceContext, admit_document_source};
    use atlas_local_state::ParticipantVariantOrigin;
    use atlas_record::source_record::SourceBackedRecord;
    let source = std::path::PathBuf::from(
        std::env::var("ATLAS_PF2E_SOURCE")
            .expect("set ATLAS_PF2E_SOURCE to the pinned source export"),
    )
    .join("packs/pf2e");
    let mut pending = vec![source.clone()];
    let (mut total, mut defaults, mut inherited, mut unknown) = (0, 0, 0, 0);
    let mut ghoul = None;
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let raw: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if raw["type"] != "npc" {
            continue;
        }
        let pack = path
            .strip_prefix(&source)
            .unwrap()
            .components()
            .next()
            .unwrap()
            .as_os_str()
            .to_str()
            .unwrap();
        let admitted = admit_document_source(
            "Actor",
            SourceContext::new(pack, path.to_str().unwrap(), "$"),
            &bytes,
        )
        .unwrap()
        .model
        .unwrap();
        let record = SourceBackedRecord::new(pack, admitted).unwrap();
        let (variant, origin) = super::mechanics::initial_variant(&record);
        let max = super::mechanics::effective_max(&record, variant);
        total += 1;
        match origin {
            ParticipantVariantOrigin::DefaultUnadjusted => {
                defaults += 1;
                assert!(max.is_some(), "{}", record.key());
            }
            ParticipantVariantOrigin::InheritedKnown => inherited += 1,
            ParticipantVariantOrigin::InheritedUnknown => unknown += 1,
            ParticipantVariantOrigin::Explicit => panic!("source initialization is never explicit"),
        }
        if record.key().to_string() == "pathfinder-bestiary:LHHgGSs0ELCR4CYK" {
            ghoul = Some((origin, max));
        }
    }
    assert_eq!((total, defaults, inherited, unknown), (6442, 6143, 296, 3));
    assert_eq!(
        ghoul,
        Some((ParticipantVariantOrigin::DefaultUnadjusted, Some(20)))
    );
    eprintln!(
        "NPC defaults: roots={total} default_unadjusted={defaults} inherited={inherited} unknown={unknown}; actual Ghoul HP=20"
    );
}

#[test]
fn custom_condition_note_stays_on_its_exact_row_once() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Condition notes".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let p = f
        .worker
        .encounter(&e.encounter_key)
        .unwrap()
        .participants
        .remove(0)
        .participant_key;
    for reference in [
        Some("conditionitems:MIRkyAjyBeXivMa7"),
        Some("conditionitems:MIRkyAjyBeXivMa7"),
        Some("conditionitems:i3OJZU2nk64Df3xm"),
        Some("conditionitems:XgEqL1kFApUbl5Z2"),
        None,
    ] {
        f.worker
            .add_encounter_participant_condition(
                &e.encounter_key,
                &p,
                AddEncounterParticipantConditionRequest {
                    expected_reference_revision: None,
                    request_id: format!(
                        "fixture-tests-2082-{}",
                        f.worker.encounter(&e.encounter_key).unwrap().revision
                    ),
                    event_intent: Default::default(),
                    decisions: Default::default(),
                    expected_encounter_revision: f
                        .worker
                        .encounter(&e.encounter_key)
                        .unwrap()
                        .revision,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    condition_ref: reference.map(Into::into),
                    name: reference.is_none().then(|| "Enfeebled".into()),
                    value: Some(1),
                    source_participant_key: None,
                    duration: None,
                    note: reference.is_none().then(|| "Custom source context".into()),
                },
            )
            .unwrap();
    }
    let detail = f.worker.encounter(&e.encounter_key).unwrap();
    let participant = &detail.participants[0];
    let expected = [None, None, None, None, Some("Custom source context")];
    assert_eq!(participant.conditions.len(), expected.len());
    for (condition, note) in participant.conditions.iter().zip(expected) {
        assert_eq!(condition.note.as_deref(), note);
        assert!(condition.guidance.is_empty());
    }
}

#[test]
fn manual_participants_keep_exact_condition_notes_without_authored_statistics() {
    let f = encounter_fixture_worker();
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Manual condition notes".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_manual_participant(
            &e.encounter_key,
            AddEncounterManualParticipantRequest {
                display_name: "PC".into(),
                max_hp: None,
                current_hp: None,
                initiative: None,
            },
        )
        .unwrap();
    let p = f
        .worker
        .encounter(&e.encounter_key)
        .unwrap()
        .participants
        .remove(0)
        .participant_key;
    f.worker
        .add_encounter_participant_condition(
            &e.encounter_key,
            &p,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: format!(
                    "fixture-tests-2180-{}",
                    f.worker.encounter(&e.encounter_key).unwrap().revision
                ),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: f.worker.encounter(&e.encounter_key).unwrap().revision,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                condition_ref: None,
                name: Some("Custom condition".into()),
                value: None,
                source_participant_key: None,
                duration: None,
                note: Some("Custom source context".into()),
            },
        )
        .unwrap();
    let detail = f.worker.encounter(&e.encounter_key).unwrap();
    let participant = &detail.participants[0];
    let [condition] = participant.conditions.as_slice() else {
        panic!("expected one saved condition");
    };
    assert_eq!(condition.name, "Custom condition");
    assert_eq!(condition.note.as_deref(), Some("Custom source context"));
    assert!(condition.guidance.is_empty());
}

#[test]
fn strike_rolls_are_stateless_and_use_checked_effective_damage() {
    let f = encounter_fixture_worker();
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Strike rolls".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.encounter_key).unwrap();
    let p = &current.participants[0];
    let mut elite = update(p);
    elite.participant_variant = Some(EncounterParticipantVariantView::Elite);
    f.worker
        .update_encounter_participant(&encounter.encounter_key, &p.participant_key, elite)
        .unwrap();
    f.worker
        .add_encounter_participant_condition(
            &encounter.encounter_key,
            &p.participant_key,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: format!(
                    "fixture-tests-2252-{}",
                    f.worker
                        .encounter(&encounter.encounter_key)
                        .unwrap()
                        .revision
                ),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: f
                    .worker
                    .encounter(&encounter.encounter_key)
                    .unwrap()
                    .revision,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                condition_ref: Some("conditionitems:MIRkyAjyBeXivMa7".into()),
                name: None,
                value: Some(3),
                source_participant_key: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.encounter_key).unwrap();
    let p = &current.participants[0];
    let activity = actor(p)
        .activities
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|a| a.title == "Claw")
        .unwrap();
    assert_eq!(
        activity.damage.value.as_ref().unwrap()[0]
            .formula
            .value
            .as_deref(),
        Some("(1d6+4)-1")
    );
    assert_eq!(
        activity
            .attack_options
            .iter()
            .map(|a| a.modifier)
            .collect::<Vec<_>>(),
        [11, 6, 1]
    );
    let mut baseline = worker_arithmetic_baseline(&f.worker);
    let local = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap()
        .unwrap()
        .participants
        .remove(0);
    let strike = baseline
        .activities
        .iter_mut()
        .find(|a| a.label == "Claw")
        .unwrap();
    let mut secondary = strike.damage[0].clone();
    secondary.damage_id = "fire".into();
    secondary.formula = "1d4".into();
    secondary.damage_type = Some("fire".into());
    secondary.ability = super::stat_block::AbilityDomain::Absent;
    strike.damage.push(secondary);
    for (traits, attack, damage) in [
        (vec![], 11, Some("(1d6+4)-1")),
        (vec!["finesse"], 14, Some("(1d6+4)-1")),
        (vec!["range-60"], 14, Some("(1d6+4)+2")),
        (vec!["range-60", "brutal"], 11, Some("(1d6+4)+2")),
        (vec!["thrown-20"], 14, Some("(1d6+4)-1")),
    ] {
        let strike = baseline
            .activities
            .iter_mut()
            .find(|a| a.label == "Claw")
            .unwrap();
        strike.is_ranged = Some(
            traits
                .iter()
                .any(|t| t.starts_with("range-") || t.starts_with("thrown-")),
        );
        let typed = authored_arithmetic_baseline(
            serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{"_id":"bbbbbbbbbbbbbbbb","type":"melee","system":{"range":if strike.is_ranged == Some(true) {serde_json::json!({"increment":60,"max":null})} else {serde_json::Value::Null},"traits":{"value":traits},"damageRolls":{"first":{"damage":"1d6+4","damageType":"slashing"}}}}]}),
        );
        strike.traits = traits.into_iter().map(str::to_owned).collect();
        strike.attack_ability = typed.activities[0].attack_ability;
        strike.traits_known = typed.activities[0].traits_known;
        strike.damage[0].ability = typed.activities[0].damage[0].ability;
        let effective = super::rules::project_participant(&local, &baseline, true, &[]);
        let strike = effective
            .activities
            .iter()
            .find(|a| a.label == "Claw")
            .unwrap();
        assert_eq!(strike.rolls[0].adjusted_value.as_i64(), Some(attack));
        assert_eq!(strike.damage[0].adjusted_formula.as_deref(), damage);
        assert_eq!(strike.damage[1].adjusted_formula, None);
    }
    let no_damage = authored_arithmetic_baseline(
        serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{"_id":"bbbbbbbbbbbbbbbb","type":"melee","name":"Tongue","system":{"bonus":{"value":27},"traits":{"value":["reach-15"]},"damageRolls":{"empty":{"damage":"","damageType":"bludgeoning"}}}}]}),
    );
    for variant in [
        atlas_local_state::ParticipantVariant::Normal,
        atlas_local_state::ParticipantVariant::Elite,
        atlas_local_state::ParticipantVariant::Weak,
    ] {
        let mut local = local.clone();
        local.participant_variant = variant;
        let effective = super::rules::project_participant(&local, &no_damage, true, &[]);
        assert!(effective.activities[0].damage.is_empty());
    }
    let request = RollEncounterStrikeRequest {
        request_id: "damage-one".into(),
        expected_revision: f
            .worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get(&encounter.encounter_key)?)
            })
            .unwrap()
            .unwrap()
            .revision,
        participant_key: p.participant_key.clone(),
        expected_participant_revision: p.revision,
        reference: EncounterReferenceRequest {
            expected_encounter_revision: None,
            condition_id: None,
            artifact_generation: current.artifact_generation.clone().unwrap(),
            selection: RecordDetailRequest {
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: None,
                record_key: activity.navigation.record_key.clone(),
                owners: activity.navigation.owners.clone(),
                fields: vec![],
                passage: None,
                source_fingerprint: None,
            }
            .into_selection(),
        },
        action: StrikeRollAction::Damage {},
    };
    let workspace = atlas_runtime::initialize_workspace(f.worker.workspace_path()).unwrap();
    let before = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let receipt_count: i64 = write
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM encounter_command_receipts",
            [],
            |row| row.get(0),
        )
        .unwrap();
    write.connection().execute_batch("CREATE TRIGGER reject_command_receipt BEFORE INSERT ON encounter_command_receipts BEGIN SELECT RAISE(ABORT,'display-only roll wrote receipt'); END;").unwrap();
    write.commit().unwrap();
    let rolled = f
        .worker
        .roll_encounter_strike(&encounter.encounter_key, request.clone())
        .unwrap();
    let StrikeRollResult::Damage { damage, .. } = rolled.result else {
        panic!("expected a damage roll")
    };
    assert_eq!(damage.len(), 1);
    assert_eq!(damage[0].formula.as_deref(), Some("(1d6+4)-1"));
    assert!((4..=9).contains(&damage[0].outcome.as_ref().unwrap().total));
    // Reusing a display correlation ID neither recovers an old result nor conflicts.
    for (mode, formula) in [
        (RollMode::Normal, "1d20+321"),
        (RollMode::Fortune, "2d20kh1+321"),
        (RollMode::Misfortune, "2d20kl1+321"),
    ] {
        let mut attack = request.clone();
        attack.action = StrikeRollAction::Attack {
            attack_number: 1,
            mode: mode.clone(),
            modifier_override: Some(321),
        };
        let roll = f
            .worker
            .roll_encounter_strike(&encounter.encounter_key, attack)
            .unwrap();
        let StrikeRollResult::Attack {
            attack,
            attack_modifier,
        } = roll.result
        else {
            panic!("expected an attack roll")
        };
        assert_eq!(attack_modifier, 321);
        assert_eq!(attack.formula, formula);
        let atlas_dice::RollExpression::Binary { left, .. } = attack.expression else {
            panic!("expected the attack modifier to be added to a die roll")
        };
        let atlas_dice::RollExpression::Dice { dice, total } = *left else {
            panic!("expected d20 outcomes")
        };
        assert_eq!(dice.len(), if mode == RollMode::Normal { 1 } else { 2 });
        assert!(dice.iter().all(|die| die.sides == 20));
        assert_eq!(dice.iter().filter(|die| die.kept).count(), 1);
        let kept = match mode {
            RollMode::Normal => dice[0].value,
            RollMode::Fortune => dice.iter().map(|die| die.value).max().unwrap(),
            RollMode::Misfortune => dice.iter().map(|die| die.value).min().unwrap(),
        };
        assert_eq!(total, kept);
        assert_eq!(attack.total, kept + 321);
    }
    let after = f
        .worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(&encounter.encounter_key)?)
        })
        .unwrap();
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(after).unwrap()
    );
    let read = workspace
        .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let count: i64 = read
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM encounter_command_receipts",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, receipt_count);
    drop(read);
    let mut stale_encounter = request.clone();
    stale_encounter.expected_revision -= 1;
    assert!(
        f.worker
            .roll_encounter_strike(&encounter.encounter_key, stale_encounter)
            .is_err()
    );
    let mut edit = update(p);
    edit.note = Some(Some("Changed after rolling".into()));
    f.worker
        .update_encounter_participant(&encounter.encounter_key, &p.participant_key, edit)
        .unwrap();
    assert!(
        f.worker
            .roll_encounter_strike(&encounter.encounter_key, request)
            .is_err()
    );
}

#[test]
fn disabled_hazard_preserves_state_and_next_turn_continues_from_its_position() {
    let f = encounter_fixture_worker();
    let key = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Disabled hazard".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter
        .encounter_key;
    for (reference, initiative) in [
        ("Test Creature 1", 30),
        ("Test Hazard 1", 20),
        ("Test Creature 1", 10),
    ] {
        f.worker
            .add_encounter_record_participant(
                &key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    participant_variant: None,
                    record_ref: reference.into(),
                    quantity: 1,
                    initiative: Some(initiative),
                },
            )
            .unwrap();
    }
    let initial = f.worker.encounter(&key).unwrap();
    let mut disabled = update(&initial.participants[1]);
    disabled.hazard_disabled = Some(true);
    f.worker
        .update_encounter_participant(
            &key,
            &initial.participants[1].participant_key,
            disabled.clone(),
        )
        .unwrap();
    assert!(
        f.worker
            .update_encounter_participant(&key, &initial.participants[1].participant_key, disabled)
            .is_err(),
        "Stale replacement cannot overwrite state"
    );
    let detail = f.worker.encounter(&key).unwrap();
    assert!(detail.participants[1].hazard_disabled);
    assert_eq!(
        detail.participants[1].current_hp,
        initial.participants[1].current_hp
    );
    assert_eq!(
        detail.participants[1].conditions,
        initial.participants[1].conditions
    );
    assert!(!detail.participants[1].defeated);
    let mut snapshot = f
        .worker
        .with_state(|s| Ok(s.local_state()?.encounters().get_with_participants(&key)?))
        .unwrap()
        .unwrap();
    snapshot.encounter.current_turn_participant_key =
        Some(snapshot.participants[1].participant_key.clone());
    let removed = super::turns::next_turn_after_removed(
        &snapshot.participants,
        &snapshot.participants[1].participant_key,
        snapshot.encounter.round_number,
    )
    .unwrap();
    assert_eq!(
        removed.participant_key.as_deref(),
        Some(snapshot.participants[2].participant_key.as_str())
    );
    let next = super::turns::next_turn(&snapshot);
    assert_eq!(
        next.participant_key.as_deref(),
        Some(snapshot.participants[2].participant_key.as_str())
    );
    assert_eq!(next.round_number, snapshot.encounter.round_number);
    let mut activate = update(&detail.participants[1]);
    activate.hazard_disabled = Some(false);
    f.worker
        .update_encounter_participant(&key, &detail.participants[1].participant_key, activate)
        .unwrap();
    let after = f.worker.encounter(&key).unwrap();
    assert!(!after.participants[1].hazard_disabled);
    assert_eq!(
        after.participants[1].current_hp,
        initial.participants[1].current_hp
    );
    let mut invalid_hazard = update(&after.participants[1]);
    invalid_hazard.defeated = Some(true);
    assert!(
        f.worker
            .update_encounter_participant(
                &key,
                &after.participants[1].participant_key,
                invalid_hazard
            )
            .is_err()
    );
    let hazard_key = after.participants[1].participant_key.clone();
    for action in [
        EncounterHpAction::Damage {
            amount: "9999".into(),
        },
        EncounterHpAction::Heal { amount: "1".into() },
    ] {
        let current = f.worker.encounter(&key).unwrap();
        let hazard = &current.participants[1];
        f.worker
            .apply_encounter_hp_action(
                &key,
                &hazard_key,
                ApplyEncounterHpActionRequest {
                    request_id: crate::test_support::next_request_id(),
                    context: None,
                    expected_revision: hazard.revision,
                    action,
                },
            )
            .unwrap();
        let changed = f.worker.encounter(&key).unwrap();
        assert!(changed.participants[1].hazard_disabled);
        assert!(!changed.participants[1].defeated);
    }
    let healed = f.worker.encounter(&key).unwrap();
    assert_eq!(healed.participants[1].current_hp, Some(1));
    let mut activate = update(&healed.participants[1]);
    activate.hazard_disabled = Some(false);
    f.worker
        .update_encounter_participant(&key, &healed.participants[1].participant_key, activate)
        .unwrap();
    let active = f.worker.encounter(&key).unwrap();
    assert_eq!(active.participants[1].current_hp, Some(1));
    assert!(!active.participants[1].hazard_disabled);
    let mut invalid = update(&after.participants[0]);
    invalid.hazard_disabled = Some(true);
    assert!(
        f.worker
            .update_encounter_participant(&key, &after.participants[0].participant_key, invalid)
            .is_err()
    );
}

#[test]
fn strike_range_uses_authored_range_instead_of_trait_spelling() {
    for (range, expected) in [
        (
            Some(serde_json::json!({"increment":60,"max":null})),
            Some(true),
        ),
        (Some(serde_json::Value::Null), Some(false)),
        (Some(serde_json::json!(42)), None),
        (None, Some(false)),
    ] {
        let mut system = serde_json::json!({"bonus":{"value":10},"traits":{"value":["range-60"]}});
        if let Some(range) = range {
            system["range"] = range;
        }
        let block = authored_arithmetic_baseline(
            serde_json::json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{"_id":"bbbbbbbbbbbbbbbb","type":"melee","name":"Strike","system":system}]}),
        );
        assert_eq!(block.activities[0].is_ranged, expected);
    }
}

#[test]
fn add_adjustment_replaces_inherited_variant_and_initializes_each_copy_once() {
    use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
    use atlas_search::test_support::{open_source_fixture, record};
    use serde_json::json;
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(open_source_fixture(
            vec![
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"elite00000000000","name":"Elite source","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":"elite","hp":{"max":60},"ac":{"value":22}}}}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"unknown000000000","name":"Unknown adjustment","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":"bad","hp":{"max":60},"ac":{"value":22}}}}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"unknownhp0000000","name":"Unknown HP","type":"npc","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"hp":{"max":"unknown"}}}}),
                ),
                record(
                    "hazards",
                    "Actor",
                    json!({"_id":"hazard0000000000","name":"Trap","type":"hazard","system":{"details":{"level":{"value":5}},"attributes":{"hp":{"max":60}}}}),
                ),
            ],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    for (key, expected) in [
        (
            "actors:elite00000000000",
            Some(EncounterParticipantVariantView::Elite),
        ),
        (
            "actors:unknown000000000",
            Some(EncounterParticipantVariantView::Normal),
        ),
        (
            "actors:unknownhp0000000",
            Some(EncounterParticipantVariantView::Normal),
        ),
        ("hazards:hazard0000000000", None),
    ] {
        assert_eq!(
            f.worker.record_detail(key).unwrap().encounter_adjustment,
            expected
        );
    }

    for (index, (name, expected_name, choice, hp, variant, origin, ac)) in [
        (
            "Elite source",
            "Elite source",
            None,
            Some(80),
            EncounterParticipantVariantView::Elite,
            "inherited_known",
            Some(24),
        ),
        (
            "Elite source",
            "source",
            Some(EncounterParticipantVariantView::Normal),
            Some(60),
            EncounterParticipantVariantView::Normal,
            "explicit",
            Some(22),
        ),
        (
            "Elite source",
            "Elite source",
            Some(EncounterParticipantVariantView::Elite),
            Some(80),
            EncounterParticipantVariantView::Elite,
            "explicit",
            Some(24),
        ),
        (
            "Elite source",
            "Weak source",
            Some(EncounterParticipantVariantView::Weak),
            Some(45),
            EncounterParticipantVariantView::Weak,
            "explicit",
            Some(20),
        ),
        (
            "Unknown adjustment",
            "Unknown adjustment",
            None,
            Some(60),
            EncounterParticipantVariantView::Normal,
            "default_unadjusted",
            Some(22),
        ),
        (
            "Unknown adjustment",
            "Unknown adjustment",
            Some(EncounterParticipantVariantView::Normal),
            Some(60),
            EncounterParticipantVariantView::Normal,
            "explicit",
            Some(22),
        ),
        (
            "Unknown HP",
            "Elite Unknown HP",
            Some(EncounterParticipantVariantView::Elite),
            None,
            EncounterParticipantVariantView::Elite,
            "explicit",
            None,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let e = f
            .worker
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: format!("Add adjustment {index}"),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter;
        let receipt = f
            .worker
            .add_encounter_record_participant(
                &e.encounter_key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    record_ref: name.into(),
                    quantity: 2,
                    initiative: Some(17),
                    participant_variant: choice,
                },
            )
            .unwrap();
        let detail = f.worker.encounter(&receipt.encounter_key).unwrap();
        assert_eq!(detail.participants.len(), 2);
        for (index, p) in detail.participants.iter().enumerate() {
            assert_eq!(p.display_name, format!("{expected_name} {}", index + 1));
            assert_eq!(
                (p.max_hp, p.current_hp, p.temporary_hp),
                (hp, hp, 0),
                "{name} {choice:?}"
            );
            assert_eq!(p.participant_variant, variant);
            assert_eq!(p.variant_origin, origin);
            assert_eq!(p.initiative, Some(17));
            assert_eq!(
                actor(p).armor_class.value.as_ref().and_then(|n| n.as_i64()),
                ac
            );
        }
    }
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Hazard adjustment rejection".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    assert!(
        f.worker
            .add_encounter_record_participant(
                &e.encounter_key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    record_ref: "Trap".into(),
                    quantity: 2,
                    initiative: None,
                    participant_variant: Some(EncounterParticipantVariantView::Elite)
                }
            )
            .is_err()
    );
    assert!(
        f.worker
            .encounter(&e.encounter_key)
            .unwrap()
            .participants
            .is_empty()
    );
    f.worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                record_ref: "Trap".into(),
                quantity: 1,
                initiative: None,
                participant_variant: None,
            },
        )
        .unwrap();
    assert_eq!(
        f.worker.encounter(&e.encounter_key).unwrap().participants[0].current_hp,
        Some(60)
    );
}

#[test]
fn initiative_entry_takes_a_turn_without_actor_resources_and_round_trips() {
    let f = encounter_fixture_worker();
    let worker = &f.worker;
    let encounter = worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Ritual".into(),
            description: None,
            note: None,
        })
        .unwrap();
    let key = &encounter.encounter.encounter_key;
    let add = AddEncounterInitiativeEntryRequest {
        request_id: "add-ritual-entry".into(),
        expected_revision: worker.encounter(key).unwrap().revision,
        display_name: "Lair action · Void Font".into(),
        initiative: 20,
        note: Some("**Trigger** [Harm](record:spells:harm)".into()),
    };
    worker
        .add_encounter_initiative_entry(key, add.clone())
        .unwrap();
    worker.add_encounter_initiative_entry(key, add).unwrap();
    assert_eq!(worker.encounter(key).unwrap().participants.len(), 1);
    worker
        .add_encounter_manual_participant(
            key,
            AddEncounterManualParticipantRequest {
                display_name: "PC".into(),
                max_hp: None,
                current_hp: None,
                initiative: Some(20),
            },
        )
        .unwrap();
    let snapshot = worker.encounter(key).unwrap();
    let entry = snapshot
        .participants
        .iter()
        .find(|p| p.participant_kind == EncounterParticipantKindView::InitiativeEntry)
        .unwrap();
    assert!(entry.turn_resources.is_none());
    let entry_key = &entry.participant_key;
    assert_eq!(
        worker
            .update_encounter_participant(
                key,
                entry_key,
                UpdateEncounterParticipantEdit {
                    expected_revision: entry.revision,
                    display_name: Some(" \t".into()),
                    ..Default::default()
                },
            )
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest,
    );
    worker
        .advance_encounter_turn(
            key,
            AdvanceEncounterTurnRequest {
                request_id: "initiative-entry-test".into(),
                expected_revision: snapshot.revision,
            },
        )
        .unwrap();
    let active = worker.encounter(key).unwrap();
    assert_eq!(
        active.current_turn_participant_key.as_ref(),
        Some(entry_key)
    );
    let data = worker.export_encounter(key).unwrap();
    let mut invalid: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let entry_doc = invalid["snapshot"]["participants"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["participant_key"] == *entry_key)
        .unwrap();
    entry_doc["display_name"] = " ".into();
    assert!(
        worker
            .import_encounter(
                serde_json::to_vec(&invalid).unwrap().as_slice(),
                Some("nameless-ritual".into()),
            )
            .unwrap_err()
            .to_string()
            .contains("custom turns require a name")
    );
    let imported = worker
        .import_encounter(data.as_slice(), Some("ritual-copy".into()))
        .unwrap();
    let copy = worker.encounter(&imported.encounter_key).unwrap();
    let row = copy
        .participants
        .iter()
        .find(|p| p.participant_kind == EncounterParticipantKindView::InitiativeEntry)
        .unwrap();
    assert_eq!(
        copy.current_turn_participant_key.as_ref(),
        Some(&row.participant_key)
    );
    assert_eq!(row.initiative, Some(20));
    assert_eq!(row.note, entry.note);
    let actors = worker.encounter_initiative_options(key).unwrap();
    assert_eq!(actors.participants.len(), 1);
    let actor_key = &actors.participants[0].participant_key;
    let advance = |request_id: &str| {
        worker
            .advance_encounter_turn(
                key,
                AdvanceEncounterTurnRequest {
                    request_id: request_id.into(),
                    expected_revision: worker.encounter(key).unwrap().revision,
                },
            )
            .unwrap();
        worker.encounter(key).unwrap()
    };
    assert_eq!(
        advance("continue-to-actor")
            .current_turn_participant_key
            .as_ref(),
        Some(actor_key)
    );
    let wrapped = advance("wrap-to-ritual");
    assert_eq!(
        wrapped.current_turn_participant_key.as_ref(),
        Some(entry_key)
    );
    assert_eq!(wrapped.encounter.round_number, 2);
    worker.remove_encounter_participant(key, entry_key).unwrap();
    assert_eq!(
        worker
            .encounter(key)
            .unwrap()
            .current_turn_participant_key
            .as_ref(),
        Some(actor_key)
    );

    worker
        .apply_encounter_recovery(
            &imported.encounter_key,
            ApplyEncounterRecoveryRequest {
                expected_encounter_revision: copy.revision,
                action: EncounterRecoveryAction::ResetEncounter,
            },
        )
        .unwrap();
    let reset = worker.encounter(&imported.encounter_key).unwrap();
    let reset_entry = reset
        .participants
        .iter()
        .find(|p| p.participant_key == row.participant_key)
        .unwrap();
    assert_eq!(reset_entry.initiative, Some(20));
}

#[test]
fn creature_recall_knowledge_preserves_skills_when_effective_level_is_unknown() {
    use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
    use atlas_local_state::{ParticipantVariant, ParticipantVariantOrigin};
    use atlas_search::test_support::{open_source_fixture, record};
    use serde_json::json;

    let source = json!({
        "_id":"recallcreature01", "type":"npc", "name":"Mixed creature",
        "system":{
            "details":{"level":{"value":8}},
            "traits":{"rarity":"uncommon","value":["beast","construct","mindless"]}
        }
    });
    let baseline = authored_arithmetic_baseline(source.clone());
    let level_less = json!({
        "_id":"recallleveless01", "type":"npc", "name":"Creature with no source level",
        "system":{"traits":{"rarity":"uncommon","value":["construct"]}}
    });
    let mut overridden = authored_arithmetic_baseline(level_less.clone());
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(open_source_fixture(
                vec![
                    record("actors", "Actor", source.clone()),
                    record("actors", "Actor", level_less.clone()),
                ],
                false,
            )?)
        },
    ));
    let key = "actors:recallcreature01";
    let authored = fixture.worker.record_detail(key).unwrap().presentation;
    let mut unresolved = baseline;
    unresolved.adjusted_level = super::rules::effective_level(
        None,
        ParticipantVariant::Normal,
        ParticipantVariantOrigin::InheritedUnknown,
        unresolved.level.as_ref(),
        true,
    );
    let composed = crate::presentation::compose_participant(authored, &unresolved, true);
    let RecordBodyView::Creature(actor) = composed.body else {
        panic!("creature presentation");
    };
    let recall = actor.recall_knowledge.unwrap();
    let skills: Vec<_> = recall
        .skills
        .iter()
        .map(|skill| skill.value.as_str())
        .collect();
    assert_eq!(skills, ["arcana", "crafting", "nature"]);
    assert!(recall.dc.is_none());
    assert!(serde_json::to_value(recall).unwrap().get("dc").is_none());

    let level_less = fixture
        .worker
        .record_detail("actors:recallleveless01")
        .unwrap();
    assert!(overridden.level.is_none());
    overridden.adjusted_level = super::rules::effective_level(
        Some(9),
        ParticipantVariant::Normal,
        ParticipantVariantOrigin::Explicit,
        overridden.level.as_ref(),
        true,
    );
    let composed =
        crate::presentation::compose_participant(level_less.presentation, &overridden, false);
    let RecordBodyView::Creature(actor) = composed.body else {
        panic!("creature presentation");
    };
    assert_eq!(actor.recall_knowledge.unwrap().dc.unwrap().value, 28);

    let record = fixture.worker.record_detail(key).unwrap();
    let RecordBodyView::Creature(actor) = record.presentation.body else {
        panic!("creature presentation");
    };
    assert_eq!(actor.recall_knowledge.unwrap().dc.unwrap().value, 26);
}

#[test]
fn matching_next_turn_recovers_a_commit_after_the_initial_receipt_miss() {
    let fixture = encounter_fixture_worker();
    let service = &fixture.worker;
    let created = service
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Concurrent turns".into(),
            description: None,
            note: None,
        })
        .unwrap();
    let key = &created.encounter.encounter_key;
    service
        .add_encounter_manual_participant(
            key,
            AddEncounterManualParticipantRequest {
                display_name: "PC".into(),
                max_hp: None,
                current_hp: None,
                initiative: Some(20),
            },
        )
        .unwrap();
    let request = AdvanceEncounterTurnRequest {
        request_id: "racing-next-turn".into(),
        expected_revision: service.encounter(key).unwrap().revision,
    };
    let mut committed = None;
    let recovered = service
        .advance_encounter_turn_impl("concurrent-turns", request.clone(), || {
            committed = Some(service.advance_encounter_turn(key, request).unwrap());
        })
        .unwrap();
    assert_eq!(recovered, committed.unwrap());
    assert_eq!(recovered.encounter_key, *key);
    assert_eq!(service.encounter(key).unwrap().encounter.round_number, 1);
}
