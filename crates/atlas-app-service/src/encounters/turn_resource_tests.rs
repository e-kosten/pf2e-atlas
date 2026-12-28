use crate::test_support::{FixtureWorker, encounter_fixture_worker};
use atlas_app_model::*;
fn fixture() -> (FixtureWorker, String, String, String) {
    let f = encounter_fixture_worker();
    let key = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Resources".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter
        .encounter_key;
    for (name, initiative) in [("A", 20), ("B", 10)] {
        f.worker
            .add_encounter_manual_participant(
                &key,
                AddEncounterManualParticipantRequest {
                    display_name: name.into(),
                    max_hp: Some(20),
                    current_hp: Some(20),
                    initiative: Some(initiative),
                },
            )
            .unwrap();
    }
    let detail = f.worker.encounter(&key).unwrap();
    let a = detail.participants[0].participant_key.clone();
    let b = detail.participants[1].participant_key.clone();
    (f, key, a, b)
}
fn add(f: &FixtureWorker, key: &str, name: &str, value: Option<i64>) -> i64 {
    let definition = super::conditions::condition_catalog()
        .conditions
        .into_iter()
        .find(|c| c.name == name)
        .unwrap();
    f.worker
        .with_write(|session| {
            Ok(session.local_state()?.encounters().add_condition(
                atlas_local_state::AddEncounterParticipantCondition {
                    participant_key: key.into(),
                    condition_key: Some(definition.condition_ref),
                    name: name.into(),
                    value,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    source_participant_key: None,
                    duration: None,
                    note: None,
                },
            )?)
        })
        .unwrap()
        .condition_id
}
fn next(f: &FixtureWorker, key: &str, id: &str) -> AdvanceEncounterTurnRequest {
    let request = AdvanceEncounterTurnRequest {
        request_id: id.into(),
        expected_revision: f.worker.encounter(key).unwrap().revision,
    };
    f.worker
        .advance_encounter_turn(key, request.clone())
        .unwrap();
    request
}
fn change(
    f: &FixtureWorker,
    key: &str,
    p: &str,
    id: &str,
    action: TurnResourceAction,
) -> UpdateTurnResourcesRequest {
    let detail = f.worker.encounter(key).unwrap();
    let participant = detail
        .participants
        .iter()
        .find(|v| v.participant_key == p)
        .unwrap();
    let request = UpdateTurnResourcesRequest {
        request_id: id.into(),
        expected_encounter_revision: detail.revision,
        turn_key: participant
            .turn_resources
            .as_ref()
            .and_then(|v| v.turn_key.clone()),
        action,
    };
    f.worker
        .update_turn_resources(key, p, request.clone())
        .unwrap();
    request
}
fn resources(f: &FixtureWorker, key: &str, p: &str) -> TurnResourcesView {
    f.worker
        .encounter(key)
        .unwrap()
        .participants
        .into_iter()
        .find(|v| v.participant_key == p)
        .unwrap()
        .turn_resources
        .unwrap()
}

#[test]
fn turn_preparation_cannot_retarget_a_reassigned_slug() {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let executor = crate::executor::RetrievalExecutor::from_fixture_workers(1, 16);
    let f = crate::test_support::fixture_worker_with_executor(executor.clone());
    let create = |name: &str| {
        f.worker
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: name.into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
    };
    let a = create("Preparing source encounter");
    let b = create("Other encounter");
    f.worker
        .add_encounter_record_participant(
            &a.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                record_ref: "Test Creature 1".into(),
                quantity: 1,
                initiative: Some(20),
                participant_variant: None,
            },
        )
        .unwrap();
    f.worker
        .add_encounter_manual_participant(
            &b.encounter_key,
            AddEncounterManualParticipantRequest {
                display_name: "Other PC".into(),
                max_hp: Some(20),
                current_hp: Some(20),
                initiative: Some(10),
            },
        )
        .unwrap();
    let rename = |encounter: &EncounterSummaryView, slug: &str| {
        f.worker
            .update_encounter(
                &encounter.encounter_key,
                UpdateEncounterRequest {
                    tags: None,
                    round_duration_seconds: None,
                    slug: Some(FieldEdit {
                        expected: encounter.slug.clone(),
                        value: slug.into(),
                    }),
                    name: None,
                    description: None,
                    note: None,
                    archived: None,
                },
            )
            .unwrap();
    };
    f.worker
        .edit_encounter_metadata(
            &a.encounter_key,
            None,
            Some(Some("Initial metadata change".into())),
            None,
            None,
        )
        .unwrap();
    let saved = |key: &str| {
        f.worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get_with_participants(key)?
                    .unwrap())
            })
            .unwrap()
    };
    let expected_revision = saved(&a.encounter_key).encounter.revision;
    let (entered, ready) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let blocker_executor = executor.clone();
    let blocker = thread::spawn(move || {
        blocker_executor.submit(crate::ReadExecutionContext::uncancellable(), move |_| {
            entered.send(()).unwrap();
            held.recv_timeout(Duration::from_secs(10)).unwrap();
            Ok(())
        })
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    executor.fail_after_submissions(1);
    let advancing = f.worker.clone();
    let slug = a.slug.clone();
    let advance = thread::spawn(move || {
        advancing.advance_encounter_turn(
            &slug,
            AdvanceEncounterTurnRequest {
                request_id: "prepared-slug".into(),
                expected_revision,
            },
        )
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while executor.remaining_submission_budget() != Some(0) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    let admitted = executor.remaining_submission_budget() == Some(0);
    if admitted {
        rename(&a, "renamed-source-encounter");
        rename(&b, &a.slug);
    }
    let before = saved(&b.encounter_key);
    release.send(()).unwrap();
    blocker.join().unwrap().unwrap();
    let result = advance.join().unwrap();
    assert!(
        admitted,
        "turn source preparation must reach the held retrieval worker"
    );
    assert_eq!(before.encounter.revision, expected_revision);
    let error = result.unwrap_err().into_app_error();
    assert_eq!(error.code, AppErrorCode::EncounterTurnConflict);
    assert_eq!(error.details.unwrap()["encounter_key"], a.encounter_key);
    assert_eq!(
        saved(&b.encounter_key),
        before,
        "the replacement slug owner stays untouched"
    );
}

#[test]
fn selection_does_not_invent_a_past_allocation_or_regain_resources() {
    let (f, key, a, _) = fixture();
    assert_eq!(resources(&f, &key, &a).regular_remaining, None);
    f.worker
        .set_encounter_turn(
            &key,
            SetEncounterTurnRequest {
                participant_key: a.clone(),
            },
        )
        .unwrap();
    assert_eq!(resources(&f, &key, &a).regular_remaining, None);
}
#[test]
fn stunned_consumption_and_allocation_are_atomic_and_retries_never_refill_spent_actions() {
    let (f, key, a, _) = fixture();
    add(&f, &a, "Stunned", Some(2));
    let advance = next(&f, &key, "start-a");
    let initial = resources(&f, &key, &a);
    assert_eq!(
        (initial.regular_total, initial.regular_remaining),
        (Some(1), Some(1))
    );
    assert_eq!(initial.reactions_remaining, Some(1));
    assert!(
        f.worker.encounter(&key).unwrap().participants[0]
            .conditions
            .is_empty()
    );
    let spend = change(
        &f,
        &key,
        &a,
        "spend-a",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    f.worker.update_turn_resources(&key, &a, spend).unwrap();
    f.worker.advance_encounter_turn(&key, advance).unwrap();
    assert_eq!(
        (
            resources(&f, &key, &a).regular_total,
            resources(&f, &key, &a).regular_remaining
        ),
        (Some(1), Some(0))
    );
    assert!(!resources(&f, &key, &a).start_results.is_empty());
    assert!(
        f.worker
            .update_turn_resources(
                &key,
                &a,
                UpdateTurnResourcesRequest {
                    request_id: "refill-disallowed".into(),
                    expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
                    turn_key: resources(&f, &key, &a).turn_key,
                    action: TurnResourceAction::Regain
                }
            )
            .is_err()
    );
}
#[test]
fn an_early_reaction_is_explicit_and_does_not_start_a_turn() {
    let (f, key, _, b) = fixture();
    next(&f, &key, "a1");
    let initial = resources(&f, &key, &b);
    assert!(initial.can_grant_reaction);
    assert_eq!(initial.reactions_remaining, None);
    let grant = change(&f, &key, &b, "early-b", TurnResourceAction::GrantReaction);
    let granted = resources(&f, &key, &b);
    assert!(!granted.can_grant_reaction);
    assert_eq!(granted.reactions_remaining, Some(1));
    assert_eq!(granted.regular_total, None);
    assert!(!granted.can_edit_actions);

    let spent = change(
        &f,
        &key,
        &b,
        "early-b-spent",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Reaction,
        },
    );
    assert_eq!(resources(&f, &key, &b).reactions_remaining, Some(0));
    // Retrying the original grant recovers its receipt without refilling stock.
    f.worker.update_turn_resources(&key, &b, grant).unwrap();
    assert_eq!(resources(&f, &key, &b).reactions_remaining, Some(0));
    let second_grant = UpdateTurnResourcesRequest {
        request_id: "another-early-b".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        turn_key: resources(&f, &key, &b).turn_key,
        action: TurnResourceAction::GrantReaction,
    };
    assert!(
        f.worker
            .update_turn_resources(&key, &b, second_grant)
            .is_err()
    );

    next(&f, &key, "b1");
    let started = resources(&f, &key, &b);
    assert_eq!(started.regular_remaining, Some(3));
    assert_eq!(started.reactions_remaining, Some(1));
    assert!(!started.can_grant_reaction);
    // An old pre-turn control cannot spend the newly refreshed reaction.
    let stale = UpdateTurnResourcesRequest {
        request_id: "stale-early-b".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        ..spent
    };
    assert!(f.worker.update_turn_resources(&key, &b, stale).is_err());
    assert_eq!(resources(&f, &key, &b).reactions_remaining, Some(1));
}

#[test]
fn an_early_reaction_does_not_block_regaining_actions_after_manual_turn_selection() {
    let (f, key, a, _) = fixture();
    change(&f, &key, &a, "early-a", TurnResourceAction::GrantReaction);
    f.worker
        .set_encounter_turn(
            &key,
            SetEncounterTurnRequest {
                participant_key: a.clone(),
            },
        )
        .unwrap();
    assert_eq!(resources(&f, &key, &a).regular_remaining, None);
    change(&f, &key, &a, "regain-a", TurnResourceAction::Regain);
    let started = resources(&f, &key, &a);
    assert_eq!(started.regular_remaining, Some(3));
    assert_eq!(started.reactions_remaining, Some(1));
    assert!(!started.can_grant_reaction);
}

#[test]
fn granting_an_early_reaction_does_not_consume_stunned_or_bypass_its_restriction() {
    let (f, key, _, b) = fixture();
    add(&f, &b, "Stunned", Some(1));
    next(&f, &key, "a1");
    change(&f, &key, &b, "early-b", TurnResourceAction::GrantReaction);
    let granted = resources(&f, &key, &b);
    assert_eq!(granted.reactions_remaining, Some(1));
    assert!(!granted.can_spend_reactions.available);
    assert_eq!(granted.forecast.adjusted_value, Some(2));
    assert!(granted.start_results.is_empty());
    let spend = UpdateTurnResourcesRequest {
        request_id: "stunned-early-b".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        turn_key: granted.turn_key,
        action: TurnResourceAction::Spend {
            resource: TurnResourceKind::Reaction,
        },
    };
    assert!(f.worker.update_turn_resources(&key, &b, spend).is_err());
    next(&f, &key, "b1");
    let started = resources(&f, &key, &b);
    assert_eq!(started.regular_remaining, Some(2));
    assert!(started.can_spend_reactions.available);
    assert_eq!(started.reactions_remaining, Some(1));
}

#[test]
fn reactions_can_be_spent_off_turn_and_only_their_owners_regain_refills_them() {
    let (f, key, a, b) = fixture();
    next(&f, &key, "a1");
    next(&f, &key, "b1");
    change(
        &f,
        &key,
        &a,
        "react-a",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Reaction,
        },
    );
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(0));
    assert_eq!(resources(&f, &key, &b).reactions_remaining, Some(1));
    next(&f, &key, "a2");
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(1));
}
#[test]
fn mid_turn_quickened_changes_the_forecast_without_granting_an_immediate_action() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    add(&f, &a, "Quickened", None);
    let current = resources(&f, &key, &a);
    assert_eq!(current.regular_total, Some(3));
    assert_eq!(current.extra_total, Some(0));
    assert_eq!(current.forecast.adjusted_value, Some(4));
    next(&f, &key, "b1");
    next(&f, &key, "a2");
    assert_eq!(resources(&f, &key, &a).extra_remaining, Some(1));
}

#[test]
fn mid_turn_stun_consumes_only_recorded_remaining_actions_and_does_not_refill_after_clearing() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    change(
        &f,
        &key,
        &a,
        "spent",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    let condition_id = add(&f, &a, "Stunned", Some(1));
    f.worker
        .apply_condition_lifecycle(
            &key,
            ApplyConditionLifecycleRequest {
                request_id: "resolve-stun".into(),
                expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
                participant_key: a.clone(),
                boundary_key: None,
                action: ConditionLifecycleActionView::StunnedActionsLost {
                    condition_id,
                    actions_lost: 1,
                },
            },
        )
        .unwrap();
    assert_eq!(
        (
            resources(&f, &key, &a).regular_total,
            resources(&f, &key, &a).regular_remaining
        ),
        (Some(3), Some(1))
    );
    assert!(resources(&f, &key, &a).can_spend_actions.available);
    assert!(
        f.worker.encounter(&key).unwrap().participants[0]
            .conditions
            .is_empty()
    );
}
#[test]
fn ending_a_turn_discards_actions_without_spending_the_reaction() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    next(&f, &key, "b1");
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(0));
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(1));
    assert!(!resources(&f, &key, &a).can_spend_actions.available);
}

#[test]
fn a_condition_blocks_permission_without_erasing_reaction_stock() {
    let (f, key, a, _) = fixture();
    add(&f, &a, "Stunned", Some(4));
    next(&f, &key, "start-stunned");
    let blocked = resources(&f, &key, &a);
    assert_eq!(blocked.regular_remaining, Some(0));
    assert_eq!(blocked.reactions_remaining, Some(1));
    assert!(!blocked.can_spend_reactions.available);
    let condition = f.worker.encounter(&key).unwrap().participants[0].conditions[0].condition_id;
    f.worker
        .with_write(|session| {
            session
                .local_state()?
                .encounters()
                .remove_condition(&a, condition)?;
            Ok(())
        })
        .unwrap();
    assert!(resources(&f, &key, &a).can_spend_reactions.available);
    change(
        &f,
        &key,
        &a,
        "react",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Reaction,
        },
    );
    let stunned = add(&f, &a, "Stunned", Some(1));
    assert!(!resources(&f, &key, &a).can_spend_reactions.available);
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(0));
    f.worker
        .with_write(|session| {
            session
                .local_state()?
                .encounters()
                .remove_condition(&a, stunned)?;
            Ok(())
        })
        .unwrap();
    assert!(resources(&f, &key, &a).can_spend_reactions.available);
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(0));
}
#[test]
fn stale_turn_identity_and_off_turn_action_corrections_do_not_change_resources() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    let first = resources(&f, &key, &a);
    next(&f, &key, "b1");
    let off_turn = UpdateTurnResourcesRequest {
        request_id: "wrong-position".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        turn_key: first.turn_key.clone(),
        action: TurnResourceAction::Correct {
            resource: TurnResourceKind::Action,
            remaining: 2,
        },
    };
    let before = f.worker.encounter(&key).unwrap();
    assert!(f.worker.update_turn_resources(&key, &a, off_turn).is_err());
    assert_eq!(f.worker.encounter(&key).unwrap(), before);
    next(&f, &key, "a2");
    let stale = UpdateTurnResourcesRequest {
        request_id: "old-turn".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        turn_key: first.turn_key,
        action: TurnResourceAction::Spend {
            resource: TurnResourceKind::Reaction,
        },
    };
    let before = f.worker.encounter(&key).unwrap();
    assert!(f.worker.update_turn_resources(&key, &a, stale).is_err());
    assert_eq!(f.worker.encounter(&key).unwrap(), before);
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(3));
    assert_eq!(resources(&f, &key, &a).reactions_remaining, Some(1));
}
#[test]
fn new_mid_turn_stun_can_resolve_after_start_turn_stun_without_replaying_either_loss() {
    let (f, key, a, _) = fixture();
    add(&f, &a, "Stunned", Some(1));
    next(&f, &key, "a1");
    let condition_id = add(&f, &a, "Stunned", Some(1));
    let request = ApplyConditionLifecycleRequest {
        request_id: "mid-turn-after-regain".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        participant_key: a.clone(),
        boundary_key: None,
        action: ConditionLifecycleActionView::StunnedActionsLost {
            condition_id,
            actions_lost: 1,
        },
    };
    f.worker
        .apply_condition_lifecycle(&key, request.clone())
        .unwrap();
    f.worker.apply_condition_lifecycle(&key, request).unwrap();
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(1));
    assert_eq!(resources(&f, &key, &a).start_results.len(), 2);
    let TurnActionCalculationView::ThisTurn {
        count: Some(count),
        changes,
    } = resources(&f, &key, &a).action_calculation
    else {
        panic!("missing recorded allocation")
    };
    assert_eq!(count.adjusted_value, Some(2));
    assert_eq!(count.adjustments[0].label, "Stunned 1");
    assert_eq!(
        changes.len(),
        1,
        "matching retry must not repeat the automatic loss"
    );
    assert_eq!(changes[0].label, "Stunned 1");
    assert_eq!(changes[0].value, -1);
    assert_eq!(
        resources(&f, &key, &a).start_results[0],
        TurnResourceResultView {
            condition_name: "Stunned".into(),
            condition_ref: super::conditions::ConditionRule::Stunned
                .definition()
                .record_key
                .into(),
            outcome: "1 cleared".into(),
        }
    );
}

fn application(
    f: &FixtureWorker,
    key: &str,
    value: i64,
    intent: ConditionEventIntentView,
    id: &str,
) -> AddEncounterParticipantConditionRequest {
    AddEncounterParticipantConditionRequest {
        expected_reference_revision: None,
        request_id: id.into(),
        expected_encounter_revision: f.worker.encounter(key).unwrap().revision,
        event_intent: intent,
        decisions: Default::default(),
        condition_ref: Some(
            super::conditions::condition_catalog()
                .conditions
                .into_iter()
                .find(|c| c.name == "Stunned")
                .unwrap()
                .condition_ref,
        ),
        name: None,
        value: Some(value),
        source_participant_key: None,
        scope: Default::default(),
        extra_action: Default::default(),
        immunity_override: false,
        parameters: Default::default(),
        origin: None,
        duration: None,
        note: Some("Source note".into()),
    }
}
#[test]
fn consumed_stunned_application_rejects_a_new_request_for_the_same_origin() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    let mut request = application(
        &f,
        &key,
        1,
        ConditionEventIntentView::Apply,
        "consume-origin",
    );
    request.origin = Some(ConditionOriginView {
        application_id: "same-effect".into(),
        grant_slot: "condition".into(),
        participant_key: None,
        record_key: None,
        activity_id: None,
        artifact_generation: None,
    });
    f.worker
        .add_encounter_participant_condition(&key, &a, request.clone())
        .unwrap();
    let after = f.worker.encounter(&key).unwrap();
    assert!(after.participants[0].conditions.is_empty());
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(2));
    f.worker
        .add_encounter_participant_condition(&key, &a, request.clone())
        .unwrap();
    assert_eq!(f.worker.encounter(&key).unwrap(), after);

    request.request_id = "replay-origin".into();
    request.expected_encounter_revision = after.revision;
    assert!(
        f.worker
            .add_encounter_participant_condition(&key, &a, request)
            .is_err()
    );
    assert_eq!(f.worker.encounter(&key).unwrap(), after);
}

#[test]
fn applying_stunned_mid_turn_previews_and_commits_the_same_remaining_loss_once() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    let request = application(&f, &key, 2, ConditionEventIntentView::Apply, "stun-arrival");
    let before = f.worker.encounter(&key).unwrap();
    let preview = f
        .worker
        .preview_encounter_condition_add(&key, &a, request.clone())
        .unwrap();
    assert!(
        preview
            .consequences
            .contains(&ConditionEventConsequenceView::StunnedActionsLost {
                participant_key: a.clone(),
                before: 3,
                after: 1,
                stunned_after: Some(0)
            })
    );
    assert_eq!(f.worker.encounter(&key).unwrap(), before);
    f.worker
        .add_encounter_participant_condition(&key, &a, request.clone())
        .unwrap();
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    let d = f.worker.encounter(&key).unwrap();
    assert!(d.participants[0].conditions.is_empty());
    let r = resources(&f, &key, &a);
    assert_eq!(r.regular_remaining, Some(1));
    assert_eq!(r.reactions_remaining, Some(1));
    assert_eq!(
        r.start_results,
        [TurnResourceResultView {
            condition_name: "Stunned".into(),
            condition_ref: super::conditions::ConditionRule::Stunned
                .definition()
                .record_key
                .into(),
            outcome: "2 cleared".into(),
        }]
    );
}
#[test]
fn arrival_uses_only_remaining_actions_and_keeps_the_unconsumed_source_faithfully() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    change(
        &f,
        &key,
        &a,
        "spend1",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    change(
        &f,
        &key,
        &a,
        "spend2",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    let request = application(&f, &key, 2, ConditionEventIntentView::Apply, "part-stun");
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    let d = f.worker.encounter(&key).unwrap();
    let c = &d.participants[0].conditions[0];
    assert!(c.condition_id > 0);
    assert_eq!(c.value, Some(1));
    assert_eq!(c.note.as_deref(), Some("Source note"));
    assert_eq!(c.origin.as_ref().unwrap().application_id, "part-stun");
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(0));
    assert!(!resources(&f, &key, &a).can_spend_reactions.available);
    next(&f, &key, "b1");
    next(&f, &key, "a2");
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(2));
}
#[test]
fn off_turn_arrival_and_correction_do_not_consume_current_resources() {
    let (f, key, a, b) = fixture();
    next(&f, &key, "a1");
    let request = application(
        &f,
        &key,
        2,
        ConditionEventIntentView::Correction,
        "stun-correction",
    );
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(3));
    next(&f, &key, "b1");
    let request = application(
        &f,
        &key,
        3,
        ConditionEventIntentView::Apply,
        "off-turn-stun",
    );
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(0));
    assert_eq!(resources(&f, &key, &b).regular_remaining, Some(3));
    assert_eq!(
        f.worker.encounter(&key).unwrap().participants[0]
            .conditions
            .len(),
        2
    );
}

#[test]
fn unknown_next_turn_slowed_does_not_block_known_current_stunned_loss() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    add(&f, &a, "Slowed", None);
    let request = application(
        &f,
        &key,
        2,
        ConditionEventIntentView::Apply,
        "stun-with-unknown-slowed",
    );
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    let r = resources(&f, &key, &a);
    assert_eq!(r.regular_remaining, Some(1));
    assert_eq!(r.forecast.adjusted_value, None);
    let d = f.worker.encounter(&key).unwrap();
    assert_eq!(d.participants[0].conditions.len(), 1);
    assert_eq!(d.participants[0].conditions[0].name, "Slowed");
    assert_eq!(d.participants[0].conditions[0].value, None);
}

#[test]
fn applying_an_updated_stunned_source_preserves_its_identity_and_edited_metadata() {
    let (f, key, a, _) = fixture();
    next(&f, &key, "a1");
    change(
        &f,
        &key,
        &a,
        "spent-1",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    change(
        &f,
        &key,
        &a,
        "spent-2",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    let request = application(
        &f,
        &key,
        1,
        ConditionEventIntentView::Correction,
        "original-stun",
    );
    f.worker
        .add_encounter_participant_condition(&key, &a, request)
        .unwrap();
    let condition_id = f.worker.encounter(&key).unwrap().participants[0].conditions[0].condition_id;
    // Updating the note or correcting the magnitude cannot consume the last action.
    for (id, field) in [
        ("annotate-stun", serde_json::json!({"note":"observed"})),
        ("correct-stun", serde_json::json!({"value":2})),
    ] {
        let mut fields = serde_json::json!({
            "request_id": id,
            "expected_encounter_revision": f.worker.encounter(&key).unwrap().revision,
        });
        fields
            .as_object_mut()
            .unwrap()
            .extend(field.as_object().unwrap().clone());
        let patch: UpdateEncounterParticipantConditionRequest =
            serde_json::from_value(fields).unwrap();
        let preview = f
            .worker
            .preview_encounter_condition_update(&key, &a, condition_id, patch.clone())
            .unwrap();
        assert!(preview.consequences.is_empty());
        f.worker
            .update_encounter_participant_condition(&key, &a, condition_id, patch)
            .unwrap();
        assert_eq!(resources(&f, &key, &a).regular_remaining, Some(1));
    }
    let request = UpdateEncounterParticipantConditionRequest {
        expected_reference_revision: None,
        request_id: "updated-stun".into(),
        expected_encounter_revision: f.worker.encounter(&key).unwrap().revision,
        event_intent: ConditionEventIntentView::Apply,
        decisions: Default::default(),
        condition_ref: None,
        name: Some("Stunned".into()),
        value: Some(Some(3)),
        source_participant_key: None,
        scope: None,
        extra_action: None,
        immunity_override: None,
        parameters: None,
        origin: None,
        duration: None,
        note: Some(Some("Edited source note".into())),
    };
    let preview = f
        .worker
        .preview_encounter_condition_update(&key, &a, condition_id, request.clone())
        .unwrap();
    assert!(
        preview
            .consequences
            .contains(&ConditionEventConsequenceView::StunnedActionsLost {
                participant_key: a.clone(),
                before: 1,
                after: 0,
                stunned_after: Some(2)
            })
    );
    f.worker
        .update_encounter_participant_condition(&key, &a, condition_id, request.clone())
        .unwrap();
    f.worker
        .update_encounter_participant_condition(&key, &a, condition_id, request)
        .unwrap();
    let d = f.worker.encounter(&key).unwrap();
    let c = &d.participants[0].conditions[0];
    assert_eq!(c.condition_id, condition_id);
    assert_eq!(c.value, Some(2));
    assert_eq!(c.note.as_deref(), Some("Edited source note"));
    assert_eq!(c.origin.as_ref().unwrap().application_id, "original-stun");
    assert_eq!(resources(&f, &key, &a).regular_remaining, Some(0));
}

fn source_condition_fixture(items: serde_json::Value) -> (FixtureWorker, String, String) {
    use crate::executor::RetrievalExecutor;
    use atlas_search::test_support::{prepare_source_fixture, record};
    use serde_json::json;
    let f = crate::test_support::fixture_worker_with_executor(
        RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
            let mut records = vec![record(
                "actors",
                "Actor",
                json!({
                    "_id":"aaaaaaaaaaaaaaaa", "type":"npc", "name":"Generic source creature",
                    "system":{"details":{"level":{"value":1}},"traits":{"value":[]},
                        "attributes":{"adjustment":null,"hp":{"max":20},"immunities":[]}},
                    "items":items
                }),
            )];
            for rule in [
                super::conditions::ConditionRule::Slowed,
                super::conditions::ConditionRule::Quickened,
            ] {
                let definition = rule.definition();
                let key = atlas_domain::RecordKey::parse(definition.record_key).unwrap();
                records.push(record("conditionitems", "Item", json!({
                    "_id":key.id().as_str(),"type":"condition","name":definition.name,
                    "system":{"slug":definition.slug,"value":{"isValued":definition.has_value,"value":definition.default_value}}
                })));
            }
            Ok(prepare_source_fixture(records, false)?)
        }),
    );
    let key = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Inherent conditions".into(),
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
                participant_variant: None,
                record_ref: "actors:aaaaaaaaaaaaaaaa".into(),
                quantity: 1,
                initiative: Some(20),
            },
        )
        .unwrap();
    let participant = f.worker.encounter(&key).unwrap().participants[0]
        .participant_key
        .clone();
    (f, key, participant)
}

#[test]
fn inherent_slowed_and_temporary_slowed_share_one_allocation_without_saving_duplicate_causes() {
    use serde_json::json;
    for items in [
        json!([{"_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Renamed source ability",
            "system":{"actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"Compendium.pf2e.conditionitems.Item.Slowed"}]}}]),
        json!([{"_id":"bbbbbbbbbbbbbbbb","type":"condition","name":"Owned Slowed",
            "system":{"slug":"slowed","value":{"isValued":true,"value":1}}}]),
    ] {
        let (f, key, p) = source_condition_fixture(items);
        let initial = resources(&f, &key, &p);
        assert_eq!(initial.forecast.adjusted_value, Some(2));
        assert_eq!(
            f.worker.encounter(&key).unwrap().participants[0]
                .inherent_conditions
                .as_ref()
                .unwrap()
                .entries[0]
                .value,
            Some(1)
        );
        assert!(
            f.worker.encounter(&key).unwrap().participants[0]
                .conditions
                .is_empty()
        );
        next(&f, &key, "source-first");
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(2));
        let equal_source = add(&f, &p, "Slowed", Some(1));
        assert_eq!(resources(&f, &key, &p).forecast.adjusted_value, Some(2));
        next(&f, &key, "source-equal");
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(2));
        f.worker
            .with_write(|session| {
                session
                    .local_state()?
                    .encounters()
                    .remove_condition(&p, equal_source)?;
                Ok(())
            })
            .unwrap();
        let temporary = add(&f, &p, "Slowed", Some(2));
        assert_eq!(resources(&f, &key, &p).forecast.adjusted_value, Some(1));
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(2));
        next(&f, &key, "source-second");
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(1));
        f.worker
            .with_write(|session| {
                session
                    .local_state()?
                    .encounters()
                    .remove_condition(&p, temporary)?;
                Ok(())
            })
            .unwrap();
        assert_eq!(resources(&f, &key, &p).forecast.adjusted_value, Some(2));
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(1));
        let advance = next(&f, &key, "source-third");
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(2));
        change(
            &f,
            &key,
            &p,
            "source-spend",
            TurnResourceAction::Spend {
                resource: TurnResourceKind::Action,
            },
        );
        f.worker.advance_encounter_turn(&key, advance).unwrap();
        assert_eq!(resources(&f, &key, &p).regular_remaining, Some(1));
        assert!(
            f.worker.encounter(&key).unwrap().participants[0]
                .conditions
                .is_empty()
        );
    }
}

#[test]
fn inherent_slowed_and_turn_start_stunned_overlap_without_an_additional_action_loss() {
    use serde_json::json;
    for (stunned, remaining, stunned_after, outcome) in [
        (1, 2, None, "1 cleared"),
        (2, 1, None, "2 cleared"),
        (4, 0, Some(1), "4 → 1"),
    ] {
        let (f, key, p) = source_condition_fixture(json!([{
            "_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Generic slow ability",
            "system":{"actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"Compendium.pf2e.conditionitems.Item.Slowed"}]}
        }]));
        add(&f, &p, "Stunned", Some(stunned));
        next(&f, &key, "source-stunned-overlap");
        let current = resources(&f, &key, &p);
        assert_eq!(current.regular_total, Some(remaining));
        assert_eq!(current.regular_remaining, Some(remaining));
        assert_eq!(current.extra_remaining, Some(0));
        assert_eq!(current.start_results.len(), 1);
        assert_eq!(current.start_results[0].condition_name, "Stunned");
        assert_eq!(current.start_results[0].outcome, outcome);
        let TurnActionCalculationView::ThisTurn {
            count: Some(count), ..
        } = &current.action_calculation
        else {
            panic!("missing turn-start calculation")
        };
        assert_eq!(count.adjusted_value, Some(remaining));
        assert_eq!(count.adjustments[0].label, format!("Stunned {stunned}"));
        assert_eq!(count.suppressed_adjustments[0].label, "Slowed 1");
        let detail = f.worker.encounter(&key).unwrap();
        assert_eq!(
            detail.participants[0]
                .conditions
                .iter()
                .find(|condition| condition.name == "Stunned")
                .and_then(|condition| condition.value),
            stunned_after
        );
        assert_eq!(
            detail.participants[0]
                .inherent_conditions
                .as_ref()
                .unwrap()
                .entries[0]
                .value,
            Some(1)
        );
    }
}

#[test]
fn current_action_calculation_retains_regain_facts_until_turn_end() {
    use serde_json::json;
    let (f, key, p) = source_condition_fixture(json!([{
        "_id":"bbbbbbbbbbbbbbbb","type":"condition","name":"Inherent Slowed",
        "system":{"slug":"slowed","value":{"isValued":true,"value":1}}
    }]));
    f.worker
        .add_encounter_manual_participant(
            &key,
            AddEncounterManualParticipantRequest {
                display_name: "Other participant".into(),
                max_hp: Some(20),
                current_hp: Some(20),
                initiative: Some(10),
            },
        )
        .unwrap();
    add(&f, &p, "Stunned", Some(1));
    next(&f, &key, "calculation-start");
    let allocation = resources(&f, &key, &p).action_calculation;
    add(&f, &p, "Slowed", Some(2));
    let updated = resources(&f, &key, &p);
    assert_eq!(updated.forecast.adjusted_value, Some(1));
    assert_eq!(updated.action_calculation, allocation);
    change(
        &f,
        &key,
        &p,
        "calculation-spend",
        TurnResourceAction::Spend {
            resource: TurnResourceKind::Action,
        },
    );
    assert_eq!(resources(&f, &key, &p).action_calculation, allocation);
    next(&f, &key, "calculation-end");
    let off_turn = resources(&f, &key, &p);
    let TurnActionCalculationView::NextTurn { count } = off_turn.action_calculation else {
        panic!("ended turns must show the live forecast")
    };
    assert_eq!(count.adjusted_value, Some(1));
    assert_eq!(count.adjustments[0].label, "Slowed 2");
    assert!(count.adjustments.iter().all(|row| row.source != "stunned"));
}

#[test]
fn inherent_quickened_is_included_when_stunned_consumes_turn_start_actions() {
    use serde_json::json;
    let (f, key, p) = source_condition_fixture(json!([{
        "_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Swift Steps",
        "system":{"actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"Compendium.pf2e.conditionitems.Item.Quickened"}]}
    }]));
    assert_eq!(resources(&f, &key, &p).forecast.adjusted_value, Some(4));
    add(&f, &p, "Stunned", Some(3));
    next(&f, &key, "source-stunned");
    let current = resources(&f, &key, &p);
    assert_eq!(current.regular_remaining, Some(1));
    assert_eq!(current.extra_remaining, Some(0));
    assert_eq!(current.forecast.adjusted_value, Some(4));
    assert!(matches!(
        current.extra_uses.as_slice(),
        [ConditionExtraActionView::Unspecified]
    ));
    assert!(
        f.worker.encounter(&key).unwrap().participants[0]
            .conditions
            .is_empty()
    );
}
