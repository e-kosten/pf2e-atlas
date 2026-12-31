use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
use atlas_app_model::*;
use atlas_search::test_support::{prepare_source_fixture, record};
use serde_json::json;

fn casting_fixture(items: serde_json::Value) -> (crate::test_support::FixtureWorker, String) {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster",
        "system":{"details":{"level":{"value":5}},"resources":{"focus":{"max":2,"value":0}}},"items":items});
    casting_source_fixture(source, 1)
}

fn casting_source_fixture(
    source: serde_json::Value,
    quantity: u32,
) -> (crate::test_support::FixtureWorker, String) {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![record("actors", "Actor", source.clone())],
                false,
            )?)
        },
    ));
    let encounter = fixture
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Resource policies".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    fixture
        .worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "actors:aaaaaaaaaaaaaaaa".into(),
                quantity,
                initiative: None,
            },
        )
        .unwrap();
    (fixture, encounter.slug)
}

fn cast_spell(
    fixture: &crate::test_support::FixtureWorker,
    encounter: &str,
    title: &str,
    rank: u8,
) -> crate::AppServiceResult<EncounterMutationView> {
    let current = fixture.worker.encounter(encounter).unwrap();
    let participant = &current.participants[0];
    let mut selection = participant
        .spellcasting
        .as_ref()
        .unwrap()
        .spells
        .iter()
        .find(|spell| spell.title == title)
        .unwrap()
        .navigation
        .clone();
    selection.spell_rank = Some(rank);
    fixture.worker.apply_encounter_spell_action(
        encounter,
        &participant.participant_key,
        ApplyEncounterSpellActionRequest {
            expected_revision: participant.revision,
            action: EncounterSpellAction::Cast { selection },
        },
    )
}

fn assert_invalid_spell(result: crate::AppServiceResult<EncounterMutationView>, reason: &str) {
    let error = result.unwrap_err().into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert!(
        error.message.contains(reason),
        "expected {reason:?}, got {error:?}"
    );
}

fn remaining_for(participant: &EncounterParticipantView, title: &str, rank: u8) -> i64 {
    let catalog = participant.spellcasting.as_ref().unwrap();
    let key = catalog
        .spells
        .iter()
        .find(|s| s.title == title)
        .unwrap()
        .ranks
        .iter()
        .find(|r| r.rank == rank)
        .unwrap()
        .resource_key
        .as_ref()
        .unwrap();
    catalog
        .resources
        .iter()
        .find(|r| &r.key == key)
        .unwrap()
        .remaining
}

#[test]
fn casting_one_prepared_rank_preserves_other_preparations() {
    let (fixture, encounter) = casting_fixture(json!([
        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"prepared"},"slots":{
            "slot1":{"max":1,"prepared":[{"id":"ssssssssssssssss","expended":true}]},
            "slot3":{"max":1,"prepared":false},
            "slot10":{"max":2,"prepared":[{"id":"ssssssssssssssss","expended":true},{"id":"ssssssssssssssss","expended":false}]}}}},
        {"_id":"ssssssssssssssss","name":"Heal","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee"}}}
    ]));
    let before = fixture.worker.encounter(&encounter).unwrap();
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "Heal", 3),
        "No tracked resource for this rank",
    );
    assert_eq!(fixture.worker.encounter(&encounter).unwrap(), before);
    cast_spell(&fixture, &encounter, "Heal", 10).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    let participant = &current.participants[0];
    assert_eq!(remaining_for(participant, "Heal", 10), 1);
    assert_eq!(remaining_for(participant, "Heal", 1), 1);
    assert!(
        participant
            .spellcasting
            .as_ref()
            .unwrap()
            .resources
            .iter()
            .any(|r| {
                r.key == "16:eeeeeeeeeeeeeeee/2:10/16:ssssssssssssssss" && r.capacity == 2
            })
    );
    cast_spell(&fixture, &encounter, "Heal", 10).unwrap();
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "Heal", 10),
        "No uses remaining",
    );
    cast_spell(&fixture, &encounter, "Heal", 1).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(remaining_for(&current.participants[0], "Heal", 1), 0);
}

fn focus_items() -> serde_json::Value {
    json!([
        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"focus"}}},
        {"_id":"ffffffffffffffff","type":"spellcastingEntry","system":{"prepared":{"value":"focus"}}},
        {"_id":"ssssssssssssssss","name":"First focus","type":"spell","system":{"level":{"value":1},"traits":{"value":["focus"]},"location":{"value":"eeeeeeeeeeeeeeee"}}},
        {"_id":"tttttttttttttttt","name":"Second focus","type":"spell","system":{"level":{"value":1},"traits":{"value":["focus"]},"location":{"value":"ffffffffffffffff"}}},
        {"_id":"cccccccccccccccc","name":"Focus cantrip","type":"spell","system":{"level":{"value":1},"traits":{"value":["focus","cantrip"]},"location":{"value":"eeeeeeeeeeeeeeee"}}}
    ])
}

#[test]
fn focus_casts_share_the_participants_pool_across_entries() {
    let (fixture, encounter) = casting_fixture(focus_items());
    cast_spell(&fixture, &encounter, "First focus", 3).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(
        remaining_for(&current.participants[0], "Second focus", 3),
        1
    );
    cast_spell(&fixture, &encounter, "Second focus", 3).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(remaining_for(&current.participants[0], "First focus", 3), 0);
}

#[test]
fn focus_pool_survives_an_unavailable_rank_and_overrides() {
    let items = focus_items();
    let (fixture, encounter) = casting_source_fixture(
        json!({
            "_id":"aaaaaaaaaaaaaaaa", "type":"npc", "name":"Caster",
            "system":{"attributes":{"adjustment":null,"hp":{"max":50}},"resources":{"focus":{"max":2,"value":0}}},
            "items":items
        }),
        1,
    );
    let worker = &fixture.worker;
    let set_level = |level| {
        let current = worker.encounter(&encounter).unwrap();
        worker
            .set_encounter_life_settings(
                &encounter,
                &current.participants[0].participant_key,
                SetEncounterLifeSettingsRequest {
                    request_id: crate::test_support::next_request_id(),
                    expected_encounter_revision: current.revision,
                    track_dying: false,
                    level_override: Some(LevelOverrideInputView { value: level }),
                    base_death_threshold: None,
                    knockout_context: None,
                    mortality: None,
                },
            )
            .unwrap();
    };
    let focus_remaining = || {
        let current = worker.encounter(&encounter).unwrap();
        let resources = &current.participants[0]
            .spellcasting
            .as_ref()
            .unwrap()
            .resources;
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0].key, "focus");
        resources[0].remaining
    };
    assert_eq!(focus_remaining(), 2);
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "First focus", 5),
        "No tracked resource for this rank",
    );
    set_level(Some(9));
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "First focus", 4),
        "No tracked resource for this rank",
    );
    cast_spell(&fixture, &encounter, "First focus", 5).unwrap();
    set_level(Some(8));
    assert_eq!(focus_remaining(), 1);
    assert_eq!(
        remaining_for(
            &worker.encounter(&encounter).unwrap().participants[0],
            "First focus",
            4
        ),
        1
    );
    set_level(None);
    assert_eq!(focus_remaining(), 1);
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "First focus", 4),
        "No tracked resource for this rank",
    );
    let current = worker.encounter(&encounter).unwrap();
    worker
        .apply_encounter_recovery(
            &encounter,
            ApplyEncounterRecoveryRequest {
                expected_encounter_revision: current.revision,
                action: EncounterRecoveryAction::RestOvernight {
                    healing_mode: OvernightHealingMode::Natural,
                    participants: vec![OvernightParticipantInput {
                        participant_key: current.participants[0].participant_key.clone(),
                        healing: Some(0),
                    }],
                },
            },
        )
        .unwrap();
    assert_eq!(focus_remaining(), 2);
}

#[test]
fn cantrip_cast_preserves_exhausted_resources_without_mutating_state() {
    let (fixture, encounter) = casting_fixture(focus_items());
    cast_spell(&fixture, &encounter, "First focus", 3).unwrap();
    cast_spell(&fixture, &encounter, "Second focus", 3).unwrap();
    let before = fixture.worker.encounter(&encounter).unwrap();
    cast_spell(&fixture, &encounter, "Focus cantrip", 3).unwrap();
    let after = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(remaining_for(&before.participants[0], "First focus", 3), 0);
    assert_eq!(after, before);
}

#[test]
fn spontaneous_heightening_requires_signature_or_known_rank() {
    let (fixture, encounter) = casting_fixture(json!([
        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"spontaneous"},"slots":{"slot1":{"max":2},"slot3":{"max":2}}}},
        {"_id":"ssssssssssssssss","name":"Signature","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","signature":true}}},
        {"_id":"tttttttttttttttt","name":"Ordinary","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee"}}}
    ]));
    let before = fixture.worker.encounter(&encounter).unwrap();
    assert_invalid_spell(
        cast_spell(&fixture, &encounter, "Ordinary", 3),
        "No tracked resource for this rank",
    );
    let rejected = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(rejected, before);
    cast_spell(&fixture, &encounter, "Signature", 3).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(remaining_for(&current.participants[0], "Signature", 3), 1);
    assert_eq!(remaining_for(&current.participants[0], "Ordinary", 1), 2);
    cast_spell(&fixture, &encounter, "Ordinary", 1).unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    assert_eq!(remaining_for(&current.participants[0], "Signature", 1), 1);
}

#[test]
fn recorded_use_is_persistent_shared_within_entry_and_isolated_between_participants() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","system":{"details":{"level":{"value":5}},"attributes":{"hp":{"max":60}}},"items":[
        {"_id":"eeeeeeeeeeeeeeee","name":"Arcane spells","type":"spellcastingEntry","system":{"prepared":{"value":"spontaneous"},"tradition":{"value":"arcane"},"slots":{"slot3":{"max":2,"value":0}}}},
        {"_id":"ssssssssssssssss","name":"Fireball","type":"spell","system":{"level":{"value":3},"location":{"value":"eeeeeeeeeeeeeeee"}}},
        {"_id":"tttttttttttttttt","name":"Other spell","type":"spell","system":{"level":{"value":3},"location":{"value":"eeeeeeeeeeeeeeee"}}}
    ]});
    let (f, encounter) = casting_source_fixture(source, 2);
    let read = || f.worker.encounter(&encounter).unwrap();
    let current = read();
    let p = &current.participants[0];
    let catalog = p.spellcasting.as_ref().unwrap();
    assert_eq!(catalog.resources.len(), 1);
    assert_eq!(catalog.resources[0].remaining, 2); // Full allotment, not source's zero remaining.
    let key = catalog.resources[0].key.clone();
    let spell = |title: &str| {
        catalog
            .spells
            .iter()
            .find(|s| s.title == title)
            .unwrap()
            .navigation
            .clone()
    };
    let mut selection = spell("Fireball");
    selection.spell_rank = Some(3);
    let cast = |revision, selection| {
        f.worker.apply_encounter_spell_action(
            &encounter,
            &p.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: revision,
                action: EncounterSpellAction::Cast { selection },
            },
        )
    };
    let mut stale = selection.clone();
    stale.source_fingerprint = Some("0".repeat(64));
    assert_invalid_spell(cast(p.revision, stale), "Spell source changed");
    assert_eq!(
        read().participants[0].revision,
        p.revision,
        "stale source cannot debit"
    );
    cast(p.revision, selection.clone()).unwrap();
    assert_eq!(
        cast(p.revision, selection.clone())
            .unwrap_err()
            .app_error()
            .code,
        AppErrorCode::EncounterParticipantConflict
    ); // stale must not spend twice
    let next = read();
    assert_eq!(remaining_for(&next.participants[0], "Fireball", 3), 1);
    assert_eq!(remaining_for(&next.participants[1], "Fireball", 3), 2);
    let mut other = spell("Other spell");
    other.spell_rank = Some(3);
    cast(next.participants[0].revision, other).unwrap();
    let empty = read();
    assert_eq!(remaining_for(&empty.participants[0], "Fireball", 3), 0);
    assert_invalid_spell(
        cast(empty.participants[0].revision, selection),
        "No uses remaining",
    );
    f.worker
        .apply_encounter_spell_action(
            &encounter,
            &p.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: empty.participants[0].revision,
                action: EncounterSpellAction::Undo {
                    resource_key: key.clone(),
                },
            },
        )
        .unwrap();
    let undone = read();
    assert_eq!(remaining_for(&undone.participants[0], "Fireball", 3), 1);
    assert!(
        !undone.participants[0]
            .spellcasting
            .as_ref()
            .unwrap()
            .resources[0]
            .can_undo
    );
    f.worker
        .apply_encounter_spell_action(
            &encounter,
            &p.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: undone.participants[0].revision,
                action: EncounterSpellAction::SetEntryResources {
                    entry_id: "eeeeeeeeeeeeeeee".into(),
                    remaining: [(key, 2)].into(),
                },
            },
        )
        .unwrap();
    assert_eq!(remaining_for(&read().participants[0], "Fireball", 3), 2);
}

#[test]
fn missing_innate_counts_use_rank_independent_markers_without_inventing_limits() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Innate caster","system":{"details":{"level":{"value":9}}},"items":[
        {"_id":"eeeeeeeeeeeeeeee","name":"Innate spells","type":"spellcastingEntry","system":{"prepared":{"value":"innate"}}},
        {"_id":"ssssssssssssssss","name":"Spell (At Will)","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","heightenedLevel":5}}},
        {"_id":"tttttttttttttttt","name":"Limited spell","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","uses":{"max":3,"value":0}}}}
    ]});
    let (f, encounter) = casting_source_fixture(source, 2);
    let read = || f.worker.encounter(&encounter).unwrap();
    let initial = read();
    let participant = &initial.participants[0];
    let catalog = participant.spellcasting.as_ref().unwrap();
    assert_eq!(catalog.resources.len(), 1);
    assert_eq!(catalog.resources[0].remaining, 3);
    let spell = catalog
        .spells
        .iter()
        .find(|s| s.title == "Spell (At Will)")
        .unwrap();
    assert_eq!(spell.expended, Some(false));
    assert!(spell.ranks.iter().any(|r| r.rank == 5));
    assert!(spell.ranks.iter().all(|r| r.resource_key.is_none()));
    let mut selection = spell.navigation.clone();
    selection.spell_rank = Some(5);
    let mark = |revision, selection, expended| {
        f.worker.apply_encounter_spell_action(
            &encounter,
            &participant.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: revision,
                action: EncounterSpellAction::SetExpended {
                    selection,
                    expended,
                },
            },
        )
    };
    mark(participant.revision, selection.clone(), true).unwrap();
    assert_eq!(
        mark(participant.revision, selection.clone(), false)
            .unwrap_err()
            .app_error()
            .code,
        AppErrorCode::EncounterParticipantConflict
    );
    let marked = read();
    let find_marker = |p: &EncounterParticipantView| {
        p.spellcasting
            .as_ref()
            .unwrap()
            .spells
            .iter()
            .find(|s| s.title == "Spell (At Will)")
            .unwrap()
            .expended
    };
    assert_eq!(find_marker(&marked.participants[0]), Some(true));
    assert_eq!(find_marker(&marked.participants[1]), Some(false));
    assert_eq!(
        marked.participants[0]
            .spellcasting
            .as_ref()
            .unwrap()
            .resources[0]
            .remaining,
        3
    );
    selection.spell_rank = Some(2);
    mark(marked.participants[0].revision, selection, false).unwrap();
    let restored = read();
    assert_eq!(find_marker(&restored.participants[0]), Some(false));
    let limited = catalog
        .spells
        .iter()
        .find(|s| s.title == "Limited spell")
        .unwrap();
    assert_eq!(limited.expended, None);
    assert_invalid_spell(
        mark(
            restored.participants[0].revision,
            limited.navigation.clone(),
            true,
        ),
        "does not use an expenditure marker",
    );
}

#[test]
fn resource_editor_saves_one_complete_entry_atomically() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","system":{"details":{"level":{"value":5}}},"items":[
        {"_id":"eeeeeeeeeeeeeeee","name":"Innate spells","type":"spellcastingEntry","system":{"prepared":{"value":"innate"}}},
        {"_id":"ssssssssssssssss","name":"First","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","uses":{"max":3}}}},
        {"_id":"tttttttttttttttt","name":"Second","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","uses":{"max":2}}}}
    ]});
    let (f, encounter) = casting_source_fixture(source, 1);
    let read = || f.worker.encounter(&encounter).unwrap();
    let initial = read();
    let p = &initial.participants[0];
    let resources = &p.spellcasting.as_ref().unwrap().resources;
    let save = |remaining| {
        f.worker.apply_encounter_spell_action(
            &encounter,
            &p.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: p.revision,
                action: EncounterSpellAction::SetEntryResources {
                    entry_id: "eeeeeeeeeeeeeeee".into(),
                    remaining,
                },
            },
        )
    };
    let invalid = [
        (resources[0].key.clone(), 0),
        (resources[1].key.clone(), 100),
    ]
    .into();
    assert_invalid_spell(save(invalid), "capacity");
    assert_eq!(read(), initial);
    assert_invalid_spell(
        save([(resources[0].key.clone(), 0)].into()),
        "Resource entries changed",
    );
    assert_eq!(read(), initial);
    let valid = resources.iter().map(|r| (r.key.clone(), 1)).collect();
    save(valid).unwrap();
    let saved = read();
    assert_eq!(
        saved.participants[0]
            .spellcasting
            .as_ref()
            .unwrap()
            .resources
            .iter()
            .map(|resource| (&resource.key, resource.remaining))
            .collect::<Vec<_>>(),
        [(&resources[0].key, 1), (&resources[1].key, 1)]
    );
    assert_eq!(saved.participants[0].revision, p.revision + 1);
    assert_eq!(
        save(
            resources
                .iter()
                .map(|r| (r.key.clone(), r.capacity))
                .collect()
        )
        .unwrap_err()
        .app_error()
        .code,
        AppErrorCode::EncounterParticipantConflict
    );
    assert_eq!(read(), saved);
}

#[test]
fn defeated_projects_cast_restriction_but_allows_recording_table_use() {
    let (fixture, encounter) = casting_fixture(focus_items());
    let initial = fixture.worker.encounter(&encounter).unwrap();
    let mut update = super::tests::update(&initial.participants[0]);
    update.defeated = Some(true);
    fixture
        .worker
        .update_encounter_participant(&encounter, &initial.participants[0].participant_key, update)
        .unwrap();
    let current = fixture.worker.encounter(&encounter).unwrap();
    let p = &current.participants[0];
    assert!(initial.participants[0].cast_unavailable_reason.is_none());
    assert_eq!(
        p.cast_unavailable_reason.as_deref(),
        Some("Marked defeated.")
    );
    assert_eq!(remaining_for(p, "First focus", 3), 2);
    cast_spell(&fixture, &encounter, "First focus", 3).unwrap();
    let after = fixture.worker.encounter(&encounter).unwrap();
    assert!(after.participants[0].defeated);
    assert_eq!(remaining_for(&after.participants[0], "First focus", 3), 1);
}

fn casting_reminder_fixture() -> (crate::test_support::FixtureWorker, String) {
    casting_fixture(json!([
        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"spontaneous"},"slots":{"slot1":{"max":2}}}},
        {"_id":"ssssssssssssssss","name":"Test spell","type":"spell","system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee"},"time":{"value":"2"},"traits":{"value":["manipulate","auditory","concentrate"]}}}
    ]))
}
fn add_casting_condition(
    fixture: &crate::test_support::FixtureWorker,
    encounter: &str,
    rule: super::conditions::ConditionRule,
    value: Option<i64>,
) -> i64 {
    fixture
        .worker
        .with_write(|workspace| {
            let store = workspace.local_state()?.encounters();
            let snapshot = store.get_with_participants(encounter)?.unwrap();
            let definition = super::conditions::modeled_condition_by_rule(rule).unwrap();
            Ok(store
                .add_condition(atlas_local_state::AddEncounterParticipantCondition {
                    participant_key: snapshot.participants[0].participant_key.clone(),
                    condition_key: Some(definition.condition_ref.into()),
                    name: definition.name.into(),
                    value,
                    source_participant_key: None,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                    duration: None,
                    note: None,
                })?
                .condition_id)
        })
        .unwrap()
}
fn casting_reminder_request(
    fixture: &crate::test_support::FixtureWorker,
    encounter: &str,
) -> EncounterCastingRemindersRequest {
    let current = fixture.worker.encounter(encounter).unwrap();
    let participant = &current.participants[0];
    let mut selection = participant.spellcasting.as_ref().unwrap().spells[0]
        .navigation
        .clone();
    selection.spell_rank = Some(1);
    EncounterCastingRemindersRequest {
        participant_key: participant.participant_key.clone(),
        selection,
    }
}

#[test]
fn selected_rank_controls_manipulate_in_the_reader_and_casting_reminders() {
    use super::conditions::ConditionRule;
    let (fixture, encounter) = casting_fixture(json!([
        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"spontaneous"},"slots":{"slot1":{"max":2},"slot3":{"max":2}}}},
        {"_id":"ssssssssssssssss","name":"Test spell","type":"spell","system":{
            "level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","signature":true},
            "time":{"value":"2"},"traits":{"value":[]},
            "heightening":{"type":"fixed","levels":{"3":{"traits":{"value":["manipulate"]}}}}
        }}
    ]));
    add_casting_condition(&fixture, &encounter, ConditionRule::Grabbed, None);
    let current = fixture.worker.encounter(&encounter).unwrap();
    for rank in [1, 3] {
        let mut request = casting_reminder_request(&fixture, &encounter);
        request.selection.spell_rank = Some(rank);
        let reader = fixture
            .worker
            .encounter_reference(
                &encounter,
                &request.participant_key,
                EncounterReferenceRequest {
                    expected_encounter_revision: None,
                    condition_id: None,
                    artifact_generation: current.artifact_generation.clone().unwrap(),
                    selection: RecordSelection {
                        address: RecordAddress {
                            record_key: request.selection.record_key.clone(),
                            owners: request.selection.owners.clone(),
                            source_fingerprint: request.selection.source_fingerprint.clone(),
                        },
                        spell_rank: Some(rank),
                        fields: vec![],
                        passage: None,
                    },
                },
                false,
            )
            .unwrap();
        let has_manipulate = reader
            .presentation
            .identity
            .traits
            .iter()
            .any(|badge| badge.value == "manipulate");
        let reminders = fixture
            .worker
            .encounter_casting_reminders(&encounter, request)
            .unwrap();
        assert_eq!(has_manipulate, rank == 3);
        assert_eq!(
            reminders
                .advisories
                .iter()
                .any(|advisory| advisory.reason == "DC 5 flat check or the spell is disrupted"),
            rank == 3
        );
    }
}

#[test]
fn ordinary_cast_advisories_are_grouped_consequences_not_context_questions() {
    use super::conditions::ConditionRule;
    let (fixture, encounter) = casting_reminder_fixture();
    add_casting_condition(&fixture, &encounter, ConditionRule::Stupefied, Some(3));
    add_casting_condition(&fixture, &encounter, ConditionRule::Grabbed, None);
    let request = casting_reminder_request(&fixture, &encounter);
    let preview = fixture
        .worker
        .encounter_casting_reminders(&encounter, request)
        .unwrap();
    assert_eq!(preview.advisories.len(), 1);
    assert_eq!(
        preview.advisories[0].reason,
        "DC 8 flat check or the spell is disrupted"
    );
    assert!(preview.advisories[0].label.contains("Grabbed"));
    assert!(preview.advisories[0].label.contains("Stupefied"));
}

#[test]
fn confusion_guidance_stays_with_its_condition_without_hiding_casting_checks() {
    use super::conditions::ConditionRule;
    let (fixture, encounter) = casting_reminder_fixture();
    let confused = add_casting_condition(&fixture, &encounter, ConditionRule::Confused, None);
    add_casting_condition(&fixture, &encounter, ConditionRule::Stupefied, Some(2));
    let preview = fixture
        .worker
        .encounter_casting_reminders(&encounter, casting_reminder_request(&fixture, &encounter))
        .unwrap();
    assert_eq!(preview.advisories.len(), 1);
    assert_eq!(
        preview.advisories[0].reason,
        "DC 7 flat check or the spell is disrupted"
    );

    let snapshot = fixture.worker.encounter(&encounter).unwrap();
    let RecordBodyView::Creature(actor) =
        &snapshot.participants[0].presentation.as_ref().unwrap().body
    else {
        panic!("expected creature presentation");
    };
    let condition = snapshot.participants[0]
        .conditions
        .iter()
        .find(|row| row.condition_id == confused)
        .unwrap();
    assert_eq!(
        condition.guidance,
        ["Randomly attacks with Strikes or offensive cantrips."]
    );
    assert_eq!(
        actor.runtime.as_ref().unwrap().casting_hint.as_deref(),
        Some("Spellcasting requires a DC 7 flat check.")
    );
}

#[test]
fn casting_advisory_read_survives_last_use_without_weakening_mutation_guards() {
    use super::conditions::ConditionRule;
    let (fixture, encounter) = casting_reminder_fixture();
    add_casting_condition(&fixture, &encounter, ConditionRule::Stupefied, Some(1));
    let before = fixture
        .worker
        .encounter_casting_reminders(&encounter, casting_reminder_request(&fixture, &encounter))
        .unwrap();
    for _ in 0..2 {
        cast_spell(&fixture, &encounter, "Test spell", 1).unwrap();
    }
    let current = fixture.worker.encounter(&encounter).unwrap();
    let participant = &current.participants[0];
    let request = casting_reminder_request(&fixture, &encounter);
    let after = fixture
        .worker
        .encounter_casting_reminders(&encounter, request.clone())
        .unwrap();
    assert_eq!(after.advisories, before.advisories);
    assert_eq!(
        after.advisories[0].reason,
        "DC 6 flat check or the spell is disrupted"
    );
    assert_eq!(remaining_for(participant, "Test spell", 1), 0);
    assert_invalid_spell(
        fixture.worker.apply_encounter_spell_action(
            &encounter,
            &participant.participant_key,
            ApplyEncounterSpellActionRequest {
                expected_revision: participant.revision,
                action: EncounterSpellAction::Cast {
                    selection: request.selection,
                },
            },
        ),
        "No uses remaining",
    );
    assert_eq!(
        fixture.worker.encounter(&encounter).unwrap(),
        current,
        "advice reads and rejected casts cannot mutate resources"
    );
}
