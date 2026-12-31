use super::super::conditions::{ConditionRule, modeled_condition_by_rule};
use super::*;
fn fixture() -> (AtlasAppService, String, String) {
    let worker = crate::test_support::encounter_fixture_worker().worker;
    let encounter = worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "HP lifecycle".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    worker
        .seed_linked_pc(&encounter.encounter_key, "PC", Some(10), Some(10), None)
        .unwrap();
    let participant = worker
        .encounter(&encounter.encounter_key)
        .unwrap()
        .participants[0]
        .participant_key
        .clone();
    (worker, encounter.encounter_key, participant)
}
fn saved_participant(
    worker: &AtlasAppService,
    key: &str,
) -> atlas_local_state::EncounterParticipant {
    worker
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(key)?
                .unwrap()
                .participants
                .remove(0))
        })
        .unwrap()
}

fn add(
    worker: &AtlasAppService,
    key: &str,
    participant: &str,
    rule: ConditionRule,
    id: &str,
    value: Option<i64>,
    parameters: ConditionParametersInputView,
) {
    let definition = modeled_condition_by_rule(rule).unwrap();
    worker
        .add_encounter_participant_condition(
            key,
            participant,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: id.into(),
                expected_encounter_revision: worker.encounter(key).unwrap().revision,
                event_intent: ConditionEventIntentView::Correction,
                decisions: Default::default(),
                condition_ref: Some(definition.condition_ref.into()),
                name: None,
                value,
                source_participant_key: None,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters,
                origin: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
}
fn event(
    worker: &AtlasAppService,
    key: &str,
    participant: &str,
    id: &str,
    input: HpEventInput,
    context: HpEventContextView,
) {
    worker
        .apply_encounter_hp_action(
            key,
            participant,
            ApplyEncounterHpActionRequest {
                request_id: id.into(),
                expected_revision: worker
                    .encounter(key)
                    .unwrap()
                    .participants
                    .iter()
                    .find(|p| p.participant_key == participant)
                    .unwrap()
                    .revision,
                action: match input {
                    HpEventInput::ResolvedDamage { amount } => EncounterHpAction::Damage {
                        amount: amount.to_string(),
                    },
                    HpEventInput::ResolvedHealing { amount } => EncounterHpAction::Heal {
                        amount: amount.to_string(),
                    },
                    HpEventInput::DirectLoss { .. } => {
                        panic!("Direct loss is an internal consequence, not a product HP action")
                    }
                },
                context: Some(context),
            },
        )
        .unwrap();
}
#[test]
fn unknown_knockout_facts_apply_hp_once_then_resume_lifecycle_without_damage() {
    let (worker, key, participant) = fixture();
    let request = ApplyEncounterHpActionRequest {
        request_id: "damage".into(),
        expected_revision: worker.encounter(&key).unwrap().participants[0].revision,
        action: EncounterHpAction::Damage {
            amount: "12".into(),
        },
        context: None,
    };
    worker
        .apply_encounter_hp_action(&key, &participant, request.clone())
        .unwrap();
    worker
        .apply_encounter_hp_action(&key, &participant, request)
        .unwrap();
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].current_hp, Some(0));
    assert!(!detail.participants[0].defeated);
    let pending = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap();
    assert_eq!(pending.len(), 1);
    let resolve = ResolveEncounterHpLifecycleRequest {
        resolution: HpLifecycleResolutionView::Apply,
        request_id: "resolve".into(),
        expected_encounter_revision: detail.revision,
        consequence_key: pending[0].consequence_key.clone(),
        context: HpEventContextView {
            lethality: Some(DamageLethalityView::Lethal),
            critical: Some(false),
            responsible_participant_key: Some(participant.clone()),
            ..Default::default()
        },
    };
    worker
        .resolve_encounter_hp_lifecycle(&key, resolve.clone())
        .unwrap();
    worker
        .resolve_encounter_hp_lifecycle(&key, resolve)
        .unwrap();
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].current_hp, Some(0));
    let dying = modeled_condition_by_rule(ConditionRule::Dying)
        .unwrap()
        .condition_ref;
    assert_eq!(
        detail.participants[0]
            .conditions
            .iter()
            .find(|c| c.condition_key.as_deref() == Some(dying))
            .unwrap()
            .value,
        Some(1)
    );
    assert!(
        worker
            .pending_encounter_hp_lifecycle(&key, Default::default())
            .unwrap()
            .is_empty()
    );
}
#[test]
fn positive_hp_healing_clears_dying_increases_wounded_and_preserves_source_controlled_sleep_and_prone()
 {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "knockout",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Lethal),
            critical: Some(false),
            responsible_participant_key: Some(participant.clone()),
            ..Default::default()
        },
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Unconscious,
        "deep-sleep",
        None,
        ConditionParametersInputView::Unconscious {
            waking: WakingRuleView::SourceControlled,
        },
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Wounded,
        "wounded-one",
        Some(1),
        Default::default(),
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Wounded,
        "wounded-three",
        Some(3),
        Default::default(),
    );
    event(
        &worker,
        &key,
        &participant,
        "healing",
        HpEventInput::ResolvedHealing { amount: 1 },
        Default::default(),
    );
    let detail = worker.encounter(&key).unwrap();
    let rows = &detail.participants[0].conditions;
    let key_for = |rule| modeled_condition_by_rule(rule).unwrap().condition_ref;
    assert!(
        !rows
            .iter()
            .any(|c| c.condition_key.as_deref() == Some(key_for(ConditionRule::Dying)))
    );
    let sleep = rows
        .iter()
        .filter(|c| c.condition_key.as_deref() == Some(key_for(ConditionRule::Unconscious)))
        .map(|c| &c.parameters)
        .collect::<Vec<_>>();
    assert_eq!(
        sleep,
        [&ConditionParametersView::Unconscious {
            waking: WakingRuleView::SourceControlled
        }]
    );
    assert!(
        rows.iter()
            .any(|c| c.condition_key.as_deref() == Some(key_for(ConditionRule::Prone)))
    );
    let wounded = rows
        .iter()
        .filter(|c| c.condition_key.as_deref() == Some(key_for(ConditionRule::Wounded)))
        .collect::<Vec<_>>();
    assert_eq!(wounded.len(), 2);
    assert!(wounded.iter().all(|c| c.value == Some(4)));
    assert_eq!(detail.participants[0].current_hp, Some(1));
}
fn lifecycle(
    worker: &AtlasAppService,
    key: &str,
    participant: &str,
    id: &str,
    action: ConditionLifecycleActionView,
) -> ConditionLifecycleResultView {
    worker
        .apply_condition_lifecycle(
            key,
            ApplyConditionLifecycleRequest {
                boundary_key: None,
                request_id: id.into(),
                expected_encounter_revision: worker.encounter(key).unwrap().revision,
                participant_key: participant.into(),
                action,
            },
        )
        .unwrap()
}
#[test]
fn dying_recovery_normalizes_all_sources_and_new_request_cannot_repeat_boundary() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "zero",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Lethal),
            critical: Some(false),
            keep_current_initiative: Some(true),
            ..Default::default()
        },
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Dying,
        "second-dying",
        Some(2),
        Default::default(),
    );
    let request = ApplyConditionLifecycleRequest {
        boundary_key: None,
        request_id: "recovery".into(),
        expected_encounter_revision: worker.encounter(&key).unwrap().revision,
        participant_key: participant.clone(),
        action: ConditionLifecycleActionView::DyingRecovery {
            check: LifecycleCheckInputView::TableDegree {
                degree: CheckDegreeView::CriticalSuccess,
            },
        },
    };
    let first = worker
        .apply_condition_lifecycle(&key, request.clone())
        .unwrap();
    assert_eq!(
        worker.apply_condition_lifecycle(&key, request).unwrap(),
        first
    );
    let detail = worker.encounter(&key).unwrap();
    let rule = |rule| modeled_condition_by_rule(rule).unwrap().condition_ref;
    assert!(!detail.participants[0].conditions.iter().any(|condition| {
        condition.condition_key.as_deref() == Some(rule(ConditionRule::Dying))
    }));
    assert!(detail.participants[0].conditions.iter().any(|condition| {
        condition.condition_key.as_deref() == Some(rule(ConditionRule::Wounded))
            && condition.value == Some(1)
    }));
    let retry = |revision| {
        worker
            .apply_condition_lifecycle(
                &key,
                ApplyConditionLifecycleRequest {
                    boundary_key: None,
                    request_id: "second-recovery".into(),
                    expected_encounter_revision: revision,
                    participant_key: participant.clone(),
                    action: ConditionLifecycleActionView::DyingRecovery {
                        check: LifecycleCheckInputView::Roll,
                    },
                },
            )
            .unwrap_err()
            .into_app_error()
            .code
    };
    assert_eq!(retry(detail.revision), AppErrorCode::InvalidRequest);
    // Restore eligibility so only the already claimed round blocks another recovery.
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Dying,
        "restore-dying",
        Some(1),
        Default::default(),
    );
    let restored = worker.encounter(&key).unwrap();
    assert_eq!(
        retry(restored.revision),
        AppErrorCode::EncounterTurnConflict
    );
    assert_eq!(worker.encounter(&key).unwrap(), restored);
}
#[test]
fn retch_changes_selected_source_and_preserves_other_source_and_receipt() {
    let (worker, key, participant) = fixture();
    for (id, value) in [("sick-two", 2), ("sick-three", 3)] {
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Sickened,
            id,
            Some(value),
            ConditionParametersInputView::Sickened {
                recovery_dc: Some(20),
            },
        );
    }
    let detail = worker.encounter(&key).unwrap();
    let selected = detail.participants[0].conditions[0].condition_id;
    let request = ApplyConditionLifecycleRequest {
        boundary_key: None,
        request_id: "retch".into(),
        expected_encounter_revision: detail.revision,
        participant_key: participant.clone(),
        action: ConditionLifecycleActionView::Retch {
            condition_id: selected,
            check: LifecycleCheckInputView::TableDegree {
                degree: CheckDegreeView::Success,
            },
        },
    };
    let result = worker
        .apply_condition_lifecycle(&key, request.clone())
        .unwrap();
    assert_eq!(
        worker.apply_condition_lifecycle(&key, request).unwrap(),
        result
    );
    assert_eq!(result.check.unwrap().dc, Some(20));
    let detail = worker.encounter(&key).unwrap();
    assert!(
        detail.participants[0]
            .conditions
            .iter()
            .any(|condition| condition.condition_id == selected && condition.value == Some(1))
    );
    assert!(
        detail.participants[0]
            .conditions
            .iter()
            .any(|condition| condition.condition_id != selected && condition.value == Some(3))
    );
}
#[test]
fn simultaneous_stunned_reduction_cannot_reveal_old_lower_source() {
    let (worker, key, participant) = fixture();
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Stunned,
        "stun-two",
        Some(2),
        Default::default(),
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Stunned,
        "stun-three",
        Some(3),
        Default::default(),
    );
    let selected = worker.encounter(&key).unwrap().participants[0].conditions[0].condition_id;
    lifecycle(
        &worker,
        &key,
        &participant,
        "consume",
        ConditionLifecycleActionView::StunnedActionsLost {
            condition_id: selected,
            actions_lost: 3,
        },
    );
    assert!(
        worker.encounter(&key).unwrap().participants[0]
            .conditions
            .is_empty()
    );
}
#[test]
fn confused_damage_recovery_consumes_the_opportunity_for_either_table_outcome() {
    for (degree, remaining) in [(CheckDegreeView::Success, 0), (CheckDegreeView::Failure, 2)] {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Confused,
            "confusion-one",
            None,
            Default::default(),
        );
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Confused,
            "confusion-two",
            None,
            Default::default(),
        );
        event(
            &worker,
            &key,
            &participant,
            "attack",
            HpEventInput::ResolvedDamage { amount: 1 },
            HpEventContextView {
                attack_or_spell_damage: Some(true),
                ..Default::default()
            },
        );
        let offers = || {
            worker
                .condition_lifecycle_actions(&key, &participant, None, Default::default())
                .unwrap()
                .actions
                .into_iter()
                .filter_map(|offer| match offer.action {
                    ConditionRecoveryOfferView::ConfusedDamageRecovery {
                        consequence_key,
                        source_condition_ids,
                        ..
                    } => Some((consequence_key, source_condition_ids)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let actions = offers();
        assert_eq!(actions.len(), 1);
        let (consequence_key, condition_ids) = &actions[0];
        assert_eq!(condition_ids.len(), 2);
        lifecycle(
            &worker,
            &key,
            &participant,
            "confused-recovery",
            ConditionLifecycleActionView::ConfusedDamageRecovery {
                consequence_key: consequence_key.clone(),
                check: Some(LifecycleCheckInputView::TableDegree { degree }),
            },
        );
        assert!(offers().is_empty());
        let detail = worker.encounter(&key).unwrap();
        assert_eq!(detail.participants[0].conditions.len(), remaining);
    }
}
#[test]
fn frightened_end_turn_respects_held_source_and_independent_floor() {
    let (worker, key, participant) = fixture();
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Frightened,
        "fear-normal",
        Some(3),
        ConditionParametersInputView::Frightened {
            recovery: FrightenedRecoveryView::EndTurn { minimum: 2 },
        },
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Frightened,
        "fear-held",
        Some(2),
        ConditionParametersInputView::Frightened {
            recovery: FrightenedRecoveryView::Held,
        },
    );
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Frightened,
        "at-floor",
        Some(2),
        ConditionParametersInputView::Frightened {
            recovery: FrightenedRecoveryView::EndTurn { minimum: 2 },
        },
    );
    lifecycle(
        &worker,
        &key,
        &participant,
        "end-turn",
        ConditionLifecycleActionView::FrightenedEndTurn,
    );
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].conditions.len(), 3);
    assert!(
        detail.participants[0]
            .conditions
            .iter()
            .all(|condition| condition.value == Some(2))
    );
    let retry = worker.apply_condition_lifecycle(
        &key,
        ApplyConditionLifecycleRequest {
            boundary_key: None,
            request_id: "another-end-turn".into(),
            expected_encounter_revision: detail.revision,
            participant_key: participant,
            action: ConditionLifecycleActionView::FrightenedEndTurn,
        },
    );
    assert_eq!(
        retry.unwrap_err().app_error().code,
        AppErrorCode::EncounterTurnConflict
    );
}

#[test]
fn broken_crossing_has_one_damage_change_and_petrified_dies_without_dying() {
    let (worker, key, participant) = fixture();
    let mut saved = saved_participant(&worker, &key);
    saved.participant_kind = atlas_local_state::ParticipantKind::Hazard;
    saved.track_dying = false;
    let changes = rules::hp_events::plan_hp_event(
        &saved,
        &Default::default(),
        &HpEventInput::ResolvedDamage { amount: 6 },
        &SavedHpEventContext {
            broken_threshold: Some(5),
            ..Default::default()
        },
        Some(10),
        "hazard-damage",
    )
    .unwrap();
    assert_eq!(changes.participant_changes.len(), 1);
    assert_eq!(changes.participant_changes[0].current_hp, Some(4));
    assert!(changes.condition_changes.iter().any(|change|matches!(change,atlas_local_state::ConditionEventChange::Add(input) if matches!(input.parameters,atlas_local_state::ConditionParameters::Broken{threshold:Some(5)}))));
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Petrified,
        "stone",
        None,
        Default::default(),
    );
    event(
        &worker,
        &key,
        &participant,
        "destroyed",
        HpEventInput::ResolvedDamage { amount: 10 },
        Default::default(),
    );
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].mortality, MortalityStateView::Dead);
    let dying = modeled_condition_by_rule(ConditionRule::Dying)
        .unwrap()
        .condition_ref;
    assert!(
        !detail.participants[0]
            .conditions
            .iter()
            .any(|condition| condition.condition_key.as_deref() == Some(dying))
    );
}

#[test]
fn recovery_outcome_preserves_rule_error_and_rolls_back_without_receipt() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "zero",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Lethal),
            critical: Some(false),
            keep_current_initiative: Some(true),
            ..Default::default()
        },
    );
    // Saved state can contain unknown counters; recovery must explain the actual issue.
    let wounded = worker
        .with_write(|session| {
            Ok(session.local_state()?.encounters().add_condition(
                atlas_local_state::AddEncounterParticipantCondition {
                    participant_key: participant.clone(),
                    condition_key: Some(
                        modeled_condition_by_rule(ConditionRule::Wounded)
                            .unwrap()
                            .condition_ref
                            .into(),
                    ),
                    name: "Wounded".into(),
                    value: None,
                    source_participant_key: None,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    duration: None,
                    note: None,
                },
            )?)
        })
        .unwrap();
    let snapshot = || {
        worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get_with_participants(&key)?
                    .unwrap())
            })
            .unwrap()
    };
    let before = snapshot();
    let mut request = ApplyConditionLifecycleRequest {
        boundary_key: None,
        request_id: "recover-with-unknown-wounded".into(),
        expected_encounter_revision: before.encounter.revision,
        participant_key: participant.clone(),
        action: ConditionLifecycleActionView::DyingRecovery {
            check: LifecycleCheckInputView::TableDegree {
                degree: CheckDegreeView::Success,
            },
        },
    };
    let intent = serde_json::json!({"action":"condition_lifecycle","request":request});
    let error = worker
        .apply_condition_lifecycle(&key, request.clone())
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert_eq!(
        error.message,
        "Set the Wounded value before resolving this event."
    );
    assert_eq!(snapshot(), before);
    worker
        .with_state(|session| {
            let store = session.local_state()?.encounters();
            assert!(
                store
                    .condition_event_receipt(&key, &request.request_id, &intent)?
                    .is_none()
            );
            assert!(
                store
                    .boundary_claims(&key, &participant, before.encounter.round_number)?
                    .is_empty()
            );
            Ok(())
        })
        .unwrap();
    worker
        .with_write(|session| {
            assert!(
                session
                    .local_state()?
                    .encounters()
                    .remove_condition(&participant, wounded.condition_id)?
            );
            Ok(())
        })
        .unwrap();
    request.expected_encounter_revision = snapshot().encounter.revision;
    let first = worker
        .apply_condition_lifecycle(&key, request.clone())
        .unwrap();
    assert_eq!(
        worker.apply_condition_lifecycle(&key, request).unwrap(),
        first
    );
}

#[test]
fn unknown_existing_mortality_counter_is_not_zero() {
    let (worker, key, participant) = fixture();
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Dying,
        "dying",
        Some(1),
        Default::default(),
    );
    let mut saved = saved_participant(&worker, &key);
    saved.conditions[0].value = None;
    let result = rules::hp_events::plan_hp_event(
        &saved,
        &Default::default(),
        &HpEventInput::ResolvedDamage { amount: 10 },
        &SavedHpEventContext {
            lethality: Some(atlas_local_state::DamageLethality::Lethal),
            critical: Some(false),
            keep_current_initiative: Some(true),
            ..Default::default()
        },
        Some(10),
        "unknown-counter",
    )
    .expect_err("unknown Dying must reject damage");
    assert_eq!(result.app_error().code, AppErrorCode::InvalidRequest);
    assert!(result.app_error().message.contains("Dying"), "{result}");
}
#[test]
fn known_prone_immunity_prevents_knockout_prone_but_not_unconscious() {
    let (worker, key, _) = fixture();
    let participant = saved_participant(&worker, &key);
    let subject = workflow::ConditionSubjectContext {
        source_conditions: Default::default(),
        participant: participant.clone(),
        facts: rules::ConditionApplicabilityFacts {
            immunities: vec![rules::ConditionImmunity {
                slug: "prone".into(),
                coverage: rules::ImmunityCoverage::Unconditional,
            }]
            .into(),
            ..Default::default()
        },
        reference_revision: None,
        level: None,
        fortitude: None,
    };
    let context = hp_context_for_subject(
        HpEventContextView {
            lethality: Some(DamageLethalityView::Nonlethal),
            keep_current_initiative: Some(true),
            ..Default::default()
        },
        &subject,
    );
    let changes = rules::hp_events::plan_hp_event(
        &participant,
        &subject.source_conditions,
        &HpEventInput::ResolvedDamage { amount: 10 },
        &context,
        Some(10),
        "immune-prone",
    )
    .unwrap();
    let added = |rule| {
        changes.condition_changes.iter().any(|change|matches!(change,atlas_local_state::ConditionEventChange::Add(input) if input.condition_key.as_deref()==Some(modeled_condition_by_rule(rule).unwrap().condition_ref)))
    };
    assert!(added(ConditionRule::Unconscious));
    assert!(!added(ConditionRule::Prone));
}
#[test]
fn healing_wakes_stable_creature_and_natural_healing_preserves_sleep() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "nonlethal",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Nonlethal),
            keep_current_initiative: Some(true),
            ..Default::default()
        },
    );
    let unconscious = ConditionRule::Unconscious.definition().record_key;
    assert!(
        worker.encounter(&key).unwrap().participants[0]
            .conditions
            .iter()
            .any(|c| c.condition_key.as_deref() == Some(unconscious))
    );
    event(
        &worker,
        &key,
        &participant,
        "stable-heal",
        HpEventInput::ResolvedHealing { amount: 1 },
        Default::default(),
    );
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].current_hp, Some(1));
    assert!(!detail.participants[0].conditions.iter().any(|condition| {
        condition.condition_key.as_deref()
            == Some(ConditionRule::Unconscious.definition().record_key)
    }));
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Unconscious,
        "sleep",
        None,
        Default::default(),
    );
    event(
        &worker,
        &key,
        &participant,
        "natural-heal",
        HpEventInput::ResolvedHealing { amount: 1 },
        HpEventContextView {
            natural_rest_healing: Some(true),
            ..Default::default()
        },
    );
    let healed = worker.encounter(&key).unwrap();
    assert_eq!(healed.participants[0].current_hp, Some(2));
    assert!(
        healed.participants[0]
            .conditions
            .iter()
            .any(|c| c.condition_key.as_deref() == Some(unconscious))
    );
}
#[test]
fn healing_retires_pending_knockout_without_inventing_dying() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "old-knockout",
        HpEventInput::ResolvedDamage { amount: 10 },
        Default::default(),
    );
    let old = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap()
        .remove(0)
        .consequence_key;
    event(
        &worker,
        &key,
        &participant,
        "later-heal",
        HpEventInput::ResolvedHealing { amount: 2 },
        Default::default(),
    );
    assert!(
        worker
            .pending_encounter_hp_lifecycle(&key, Default::default())
            .unwrap()
            .is_empty()
    );
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].current_hp, Some(2));
    assert!(detail.participants[0].conditions.is_empty());
    event(
        &worker,
        &key,
        &participant,
        "new-knockout",
        HpEventInput::ResolvedDamage { amount: 2 },
        Default::default(),
    );
    let pending = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert_ne!(pending[0].consequence_key, old);
}

#[test]
fn exact_hp_correction_retires_old_knockout_permanently_but_temp_hp_does_not() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "knockout",
        HpEventInput::ResolvedDamage { amount: 10 },
        Default::default(),
    );
    for (id, action, should_remain) in [
        (
            "temp",
            EncounterHpAction::SetTemporary { input: "5".into() },
            true,
        ),
        (
            "correct-hp",
            EncounterHpAction::SetCurrent {
                input: Some("3".into()),
            },
            false,
        ),
        (
            "correct-back-zero",
            EncounterHpAction::SetCurrent {
                input: Some("0".into()),
            },
            false,
        ),
    ] {
        worker
            .apply_encounter_hp_action(
                &key,
                &participant,
                ApplyEncounterHpActionRequest {
                    request_id: id.into(),
                    expected_revision: worker.encounter(&key).unwrap().participants[0].revision,
                    action,
                    context: None,
                },
            )
            .unwrap();
        assert_eq!(
            !worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .is_empty(),
            should_remain
        );
    }
}

#[test]
fn dying_wounded_and_doomed_edits_retire_the_old_knockout() {
    for rule in [
        ConditionRule::Dying,
        ConditionRule::Wounded,
        ConditionRule::Doomed,
    ] {
        let (worker, key, participant) = fixture();
        event(
            &worker,
            &key,
            &participant,
            "knockout",
            HpEventInput::ResolvedDamage { amount: 10 },
            Default::default(),
        );
        assert_eq!(
            worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .len(),
            1
        );
        add(
            &worker,
            &key,
            &participant,
            rule,
            "correct-condition",
            Some(1),
            ConditionParametersInputView::None,
        );
        assert!(
            worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .is_empty()
        );
        worker
            .with_state(|session| {
                assert!(
                    session
                        .local_state()?
                        .encounters()
                        .pending_condition_consequences(&key)?
                        .is_empty()
                );
                Ok(())
            })
            .unwrap();
    }
}

#[test]
fn legacy_stale_knockout_is_hidden_on_read_and_retired_by_the_next_write() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "knockout",
        HpEventInput::ResolvedDamage { amount: 10 },
        Default::default(),
    );
    worker
        .with_write(|session| {
            let store = session.local_state()?.encounters();
            let snapshot = store.get_with_participants(&key)?.unwrap();
            let mut change =
                atlas_local_state::ParticipantEventChange::preserving(&snapshot.participants[0]);
            change.current_hp = Some(3);
            store.apply_condition_event(
                &key,
                "legacy-hp-correction",
                &serde_json::json!({}),
                snapshot.encounter.revision,
                atlas_local_state::PreparedConditionEvent {
                    participant_changes: vec![change],
                    ..Default::default()
                },
            )?;
            Ok(())
        })
        .unwrap();
    assert!(
        worker
            .pending_encounter_hp_lifecycle(&key, Default::default())
            .unwrap()
            .is_empty()
    );
    worker
        .with_state(|session| {
            assert_eq!(
                session
                    .local_state()?
                    .encounters()
                    .pending_condition_consequences(&key)?
                    .len(),
                1
            );
            Ok(())
        })
        .unwrap();
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Frightened,
        "unrelated-condition",
        Some(1),
        ConditionParametersInputView::None,
    );
    worker
        .with_state(|session| {
            assert!(
                session
                    .local_state()?
                    .encounters()
                    .pending_condition_consequences(&key)?
                    .is_empty()
            );
            Ok(())
        })
        .unwrap();
    assert_eq!(
        worker.encounter(&key).unwrap().participants[0].current_hp,
        Some(3)
    );
}
#[test]
fn retch_without_known_facts_accepts_table_outcome_but_cannot_roll() {
    let (worker, key, participant) = fixture();
    add(
        &worker,
        &key,
        &participant,
        ConditionRule::Sickened,
        "sick",
        Some(2),
        Default::default(),
    );
    let detail = worker.encounter(&key).unwrap();
    let id = detail.participants[0].conditions[0].condition_id;
    let action = |check| ConditionLifecycleActionView::Retch {
        condition_id: id,
        check,
    };
    let error = worker
        .apply_condition_lifecycle(
            &key,
            ApplyConditionLifecycleRequest {
                boundary_key: None,
                request_id: "missing-facts".into(),
                expected_encounter_revision: detail.revision,
                participant_key: participant.clone(),
                action: action(LifecycleCheckInputView::Roll),
            },
        )
        .unwrap_err();
    assert!(
        error.app_error().message.contains("known recovery DC"),
        "{error}"
    );
    let result = lifecycle(
        &worker,
        &key,
        &participant,
        "failed-retch",
        action(LifecycleCheckInputView::TableDegree {
            degree: CheckDegreeView::Failure,
        }),
    );
    assert_eq!(result.check.unwrap().degree, CheckDegreeView::Failure);
    assert_eq!(
        worker.encounter(&key).unwrap().participants[0].conditions[0].value,
        Some(2)
    );
}

#[test]
fn direct_broken_entry_caps_once_and_never_raises_hp() {
    let (worker, key, _) = fixture();
    let mut participant = saved_participant(&worker, &key);
    participant.participant_kind = atlas_local_state::ParticipantKind::Hazard;
    let definition = modeled_condition_by_rule(ConditionRule::Broken).unwrap();
    for (before, after) in [(20, 10), (5, 5)] {
        participant.current_hp = Some(before);
        let input = atlas_local_state::AddEncounterParticipantCondition {
            participant_key: participant.participant_key.clone(),
            condition_key: Some(definition.condition_ref.into()),
            name: definition.name.into(),
            value: None,
            source_participant_key: None,
            scope: Default::default(),
            extra_action: Default::default(),
            immunity_override: false,
            parameters: atlas_local_state::ConditionParameters::Broken {
                threshold: Some(10),
            },
            origin: None,
            duration: None,
            note: None,
        };
        let planned = rules::events::plan_condition_change(
            &participant,
            crate::encounters::rules::source_conditions::SourceConditions::empty(),
            atlas_local_state::ConditionEventChange::Add(input),
            true,
            false,
            None,
            "direct-broken",
        )
        .unwrap();
        assert!(planned.changes.participant_changes.len() <= 1);
        assert_eq!(
            planned
                .changes
                .participant_changes
                .first()
                .map_or(participant.current_hp, |change| change.current_hp),
            Some(after)
        );
    }
}
#[test]
fn pending_apply_rejects_contradiction_and_preserves_recorded_choices_when_omitted() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "recorded-lethal",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Lethal),
            enemy_source: Some(false),
            responsible_participant_key: Some(participant.clone()),
            keep_current_initiative: Some(true),
            keep_upright: Some(true),
            base_death_threshold: Some(5),
            attack_or_spell_damage: Some(false),
            natural_rest_healing: Some(false),
            ..Default::default()
        },
    );
    let pending = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap()
        .remove(0);
    let request = |id: &str, context| ResolveEncounterHpLifecycleRequest {
        resolution: HpLifecycleResolutionView::Apply,
        request_id: id.into(),
        expected_encounter_revision: worker.encounter(&key).unwrap().revision,
        consequence_key: pending.consequence_key.clone(),
        context,
    };
    for (id, field, context) in [
        (
            "contradict-lethality",
            "damage lethality",
            HpEventContextView {
                lethality: Some(DamageLethalityView::Nonlethal),
                ..Default::default()
            },
        ),
        (
            "contradict-upright",
            "upright decision",
            HpEventContextView {
                critical: Some(false),
                keep_upright: Some(false),
                ..Default::default()
            },
        ),
        (
            "contradict-enemy",
            "enemy source",
            HpEventContextView {
                critical: Some(false),
                enemy_source: Some(true),
                ..Default::default()
            },
        ),
        (
            "contradict-threshold",
            "death threshold",
            HpEventContextView {
                critical: Some(false),
                base_death_threshold: Some(4),
                ..Default::default()
            },
        ),
        (
            "contradict-waking-qualification",
            "healing qualification",
            HpEventContextView {
                critical: Some(false),
                natural_rest_healing: Some(true),
                ..Default::default()
            },
        ),
        (
            "contradict-damage-kind",
            "damage qualification",
            HpEventContextView {
                critical: Some(false),
                attack_or_spell_damage: Some(true),
                ..Default::default()
            },
        ),
    ] {
        let error = worker
            .resolve_encounter_hp_lifecycle(&key, request(id, context))
            .unwrap_err();
        assert_eq!(error.app_error().code, AppErrorCode::InvalidRequest, "{id}");
        assert!(error.app_error().message.contains(field), "{id}: {error}");
    }
    let omitted = request(
        "fill-critical",
        HpEventContextView {
            critical: Some(false),
            ..Default::default()
        },
    );
    let preview = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap()
        .into_iter()
        .find(|p| p.consequence_key == omitted.consequence_key)
        .unwrap();
    assert_eq!(
        preview.required_facts,
        [HpLifecycleRequiredFactView::Critical]
    );
    assert_eq!(
        preview.context.responsible_participant_key,
        Some(participant.clone())
    );
    assert_eq!(preview.context.enemy_source, Some(false));
    assert_eq!(preview.context.natural_rest_healing, Some(false));
    assert_eq!(preview.context.lethality, Some(DamageLethalityView::Lethal));
    assert_eq!(preview.context.keep_upright, Some(true));
    assert_eq!(preview.context.keep_current_initiative, Some(true));
    assert_eq!(preview.context.base_death_threshold, Some(5));
    assert_eq!(preview.context.attack_or_spell_damage, Some(false));
    worker
        .resolve_encounter_hp_lifecycle(&key, omitted.clone())
        .unwrap();
    worker
        .resolve_encounter_hp_lifecycle(&key, omitted)
        .unwrap();
    let detail = worker.encounter(&key).unwrap();
    assert_eq!(detail.participants[0].current_hp, Some(0));
    let rule = |rule| modeled_condition_by_rule(rule).unwrap().condition_ref;
    assert!(detail.participants[0].conditions.iter().any(|condition| {
        condition.condition_key.as_deref() == Some(rule(ConditionRule::Dying))
            && condition.value == Some(1)
    }));
    assert!(!detail.participants[0].conditions.iter().any(|condition| {
        condition.condition_key.as_deref() == Some(rule(ConditionRule::Prone))
    }));
    assert!(
        worker
            .pending_encounter_hp_lifecycle(&key, Default::default())
            .unwrap()
            .is_empty()
    );
}
#[test]
fn initiative_choice_can_be_edited_without_replaying_hp() {
    let (worker, key, participant) = fixture();
    event(
        &worker,
        &key,
        &participant,
        "known-knockout",
        HpEventInput::ResolvedDamage { amount: 10 },
        HpEventContextView {
            lethality: Some(DamageLethalityView::Nonlethal),
            keep_current_initiative: Some(false),
            keep_upright: Some(true),
            ..Default::default()
        },
    );
    let pending = worker
        .pending_encounter_hp_lifecycle(&key, Default::default())
        .unwrap()
        .remove(0);
    assert!(pending.initiative_only);
    let request = ResolveEncounterHpLifecycleRequest {
        resolution: HpLifecycleResolutionView::Apply,
        request_id: "change-initiative".into(),
        expected_encounter_revision: worker.encounter(&key).unwrap().revision,
        consequence_key: pending.consequence_key,
        context: HpEventContextView {
            keep_current_initiative: Some(true),
            ..Default::default()
        },
    };
    worker
        .resolve_encounter_hp_lifecycle(&key, request)
        .unwrap();
    assert!(
        worker
            .pending_encounter_hp_lifecycle(&key, Default::default())
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        worker.encounter(&key).unwrap().participants[0].current_hp,
        Some(0)
    );
}

#[test]
fn matching_damage_retry_recovers_a_commit_after_the_initial_receipt_miss() {
    let (worker, key, participant) = fixture();
    let before = worker.encounter(&key).unwrap();
    let request = ApplyEncounterHpActionRequest {
        request_id: "racing-damage".into(),
        expected_revision: before.participants[0].revision,
        action: EncounterHpAction::Damage { amount: "3".into() },
        context: None,
    };
    let mut committed = None;
    let retry = worker
        .record_hp_amount("hp-lifecycle", &participant, request.clone(), || {
            committed = Some(
                worker
                    .apply_encounter_hp_action(&key, &participant, request)
                    .unwrap(),
            );
        })
        .unwrap();
    assert_eq!(retry, committed.unwrap());
    assert_eq!(retry.encounter_key, key);
    let after = worker.encounter(&key).unwrap();
    assert_eq!(after.participants[0].current_hp, Some(7));
    assert_eq!(after.revision, before.revision + 1);
}

#[test]
fn damage_retry_conflicts_with_different_intent_and_keeps_ordinary_stale_errors() {
    let (worker, key, participant) = fixture();
    let request = ApplyEncounterHpActionRequest {
        request_id: "damage".into(),
        expected_revision: worker.encounter(&key).unwrap().participants[0].revision,
        action: EncounterHpAction::Damage { amount: "3".into() },
        context: None,
    };
    let conflict = worker
        .record_hp_amount(&key, &participant, request.clone(), || {
            worker
                .apply_encounter_hp_action(
                    &key,
                    &participant,
                    ApplyEncounterHpActionRequest {
                        action: EncounterHpAction::Damage { amount: "1".into() },
                        ..request.clone()
                    },
                )
                .unwrap();
        })
        .unwrap_err()
        .into_app_error();
    assert_eq!(conflict.code, AppErrorCode::InvalidRequest);
    assert!(conflict.message.contains("different intent"));
    let stale = worker
        .apply_encounter_hp_action(
            &key,
            &participant,
            ApplyEncounterHpActionRequest {
                request_id: "unrelated".into(),
                ..request
            },
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(stale.code, AppErrorCode::EncounterParticipantConflict);
    assert_eq!(
        worker.encounter(&key).unwrap().participants[0].current_hp,
        Some(9)
    );
}
