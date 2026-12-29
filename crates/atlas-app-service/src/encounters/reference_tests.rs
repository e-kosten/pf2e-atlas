use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
use atlas_app_model::*;
use atlas_search::test_support::{input, prepare_input_fixture, prepare_source_fixture, record};
use serde_json::json;

#[test]
fn addressed_condition_formula_includes_the_creatures_authored_condition_value() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({
                            "_id":"inherentActor001","name":"Inherent stupefied","type":"npc",
                            "system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"hp":{"max":50}},"traits":{"value":[]}},
                            "items":[{"_id":"inherentStup0001","name":"Stupefied","type":"condition","system":{"slug":"stupefied","value":{"isValued":true,"value":4}}}]
                        }),
                    ),
                    record(
                        "conditionitems",
                        "Item",
                        json!({
                            "_id":"e1XGnhKNSQIm5IXg","name":"Stupefied","type":"condition",
                            "system":{"slug":"stupefied","value":{"isValued":true,"value":1},"description":{"value":"<p>@Check[flat|showDC:all|dc:resolve(5+@item.badge.value)]</p>"}}
                        }),
                    ),
                ],
                false,
            )?)
        },
    ));
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Authored condition formula".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                record_ref: "actors:inherentActor001".into(),
                quantity: 1,
                participant_variant: None,
                initiative: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let participant_key = current.participants[0].participant_key.clone();
    f.worker
        .add_encounter_participant_condition(
            &encounter.slug,
            &participant_key,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: "temporary-stupefied".into(),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: current.revision,
                condition_ref: Some("conditionitems:e1XGnhKNSQIm5IXg".into()),
                name: None,
                value: Some(2),
                source_participant_key: None,
                duration: None,
                note: None,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let saved = &current.participants[0].conditions[0];
    assert_eq!(saved.value, Some(2));
    let request = EncounterReferenceRequest {
        expected_encounter_revision: None,
        artifact_generation: current.artifact_generation.unwrap(),
        condition_id: Some(saved.condition_id),
        selection: RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: "conditionitems:e1XGnhKNSQIm5IXg".into(),
            owners: vec![],
            fields: vec![],
            passage: None,
            spell_rank: None,
            source_fingerprint: None,
        }
        .into_selection(),
    };
    for include_section_rendering in [false, true] {
        let view = f
            .worker
            .encounter_reference(
                &encounter.slug,
                &participant_key,
                request.clone(),
                include_section_rendering,
            )
            .unwrap();
        let field = view
            .presentation
            .content
            .iter()
            .find(|field| {
                matches!(&field.body,
                    PreparedFieldBodyView::Html { html, .. } if html.contains("DC 9 flat check")
                )
            })
            .expect("condition check uses its effective value");
        assert_eq!(field.section_rendering.is_some(), include_section_rendering);
        if let Some(rendering) = &field.section_rendering {
            assert!(rendering.html.contains("DC 9 flat check"));
            assert!(rendering.html.contains("data-atlas-source-section"));
        }
    }
}

#[test]
fn selected_reference_preserves_local_documents_and_composes_current_participant_facts() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Local caster","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"ac":{"value":22},"hp":{"max":60}}},"items":[
        {"_id":"eeeeeeeeeeeeeeee","name":"Staff casting","type":"spellcastingEntry","system":{"description":{"value":""},"spelldc":{"dc":33,"value":23},"prepared":{"value":"spontaneous"},"tradition":{"value":"arcane"}}},
        {"_id":"ssssssssssssssss","name":"Local Fireball","type":"spell","system":{"description":{"value":"<p>Customized spell prose.</p>"},"level":{"value":3},"location":{"value":"eeeeeeeeeeeeeeee","heightenedLevel":5},"range":{"value":"500 feet"},"traits":{"value":[]},"damage":{"local":{"formula":"10d6","type":"fire"}}}},
        {"_id":"wwwwwwwwwwwwwwww","name":"Customized staff","type":"weapon","_stats":{"compendiumSource":"Compendium.pf2e.equipment.Item.oooooooooooooooo"},"system":{"description":{"value":"<p>Customized equipment prose.</p>"},"usage":{"value":"held-in-one-hand"},"price":{"value":{"gp":900}},"bulk":{"value":1},"runes":{"potency":1,"striking":1,"property":[]}}},
        {"_id":"cccccccccccccccc","name":"Local claw","type":"melee","system":{"bonus":{"value":12},"damageRolls":{"main":{"damage":"1d6+4","damageType":"slashing"}},"description":{"value":"<p>Local claw prose.</p>"}}}
    ]});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("actors", "Actor", source.clone()),
                    record(
                        "equipment",
                        "Item",
                        json!({"_id":"oooooooooooooooo","name":"Catalog staff","type":"weapon","system":{"description":{"value":"<p>Catalog prose.</p>"},"price":{"value":{"gp":800}}}}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Selected references".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let current = f
        .worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "actors:aaaaaaaaaaaaaaaa".into(),
                quantity: 2,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let generation = current.artifact_generation.unwrap();
    let participant = &current.participants[0];
    let request = |id: &str| EncounterReferenceRequest {
        expected_encounter_revision: None,
        condition_id: None,
        artifact_generation: generation.clone(),
        selection: RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: "actors:aaaaaaaaaaaaaaaa".into(),
            owners: vec![atlas_domain::OwnedContentLocator {
                collection: "/items".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable(id.into()),
            }],
            fields: vec![],
            passage: None,
            source_fingerprint: None,
        }
        .into_selection(),
    };
    let selected_request = request("wwwwwwwwwwwwwwww");
    let selected_encounter = encounter.slug.clone();
    let selected_participant = participant.participant_key.clone();
    let (physical, metrics) = f
        .worker
        .with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |workspace| {
                workspace.retrieval().reset_read_metrics();
                let physical = super::reference::read_encounter_reference(
                    workspace,
                    &selected_encounter,
                    &selected_participant,
                    selected_request,
                    false,
                )?;
                Ok((physical, workspace.retrieval().read_metrics()))
            },
        )
        .unwrap();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    assert_eq!(physical.presentation.identity.title, "Customized staff");
    let RecordBodyView::PhysicalReference(local) = &physical.presentation.body else {
        panic!("selected physical reference")
    };
    assert_eq!(
        local.price.value.as_ref().unwrap().gp.value,
        Some(900.into())
    );
    let serialized = serde_json::to_string(&physical).unwrap();
    assert!(serialized.contains("Customized equipment prose"));
    assert!(!serialized.contains("Catalog prose"));
    let origin = physical
        .relationships
        .iter()
        .find(|r| r.kind == "CompendiumProvenance")
        .unwrap();
    assert_eq!(
        origin.destination.record_target().unwrap().record_key,
        "equipment:oooooooooooooooo"
    );
    assert!(
        origin
            .destination
            .record_target()
            .unwrap()
            .owners
            .is_empty()
    );
    let mut update = super::tests::update(participant);
    update.participant_variant = Some(EncounterParticipantVariantView::Elite);
    {
        let participant_key = participant.participant_key.clone();
        f.worker
            .update_encounter_participant(&encounter.slug, &participant_key, update)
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
            &encounter.slug,
            &participant.participant_key,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: format!(
                    "fixture-reference_tests-130-{}",
                    f.worker.encounter(&encounter.slug).unwrap().revision
                ),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: f.worker.encounter(&encounter.slug).unwrap().revision,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                condition_ref: Some("conditionitems:TBSHQspnbcqxsmjL".into()),
                name: None,
                value: Some(1),
                source_participant_key: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
    let updated = f.worker.encounter(&encounter.slug).unwrap();
    let RecordBodyView::Creature(actor) =
        &updated.participants[0].presentation.as_ref().unwrap().body
    else {
        panic!("actor")
    };
    let activities = actor.activities.value.as_ref().unwrap();
    for (id, index) in [
        ("eeeeeeeeeeeeeeee", 0),
        ("ssssssssssssssss", 1),
        ("cccccccccccccccc", 3),
    ] {
        let selected = f
            .worker
            .encounter_reference(
                &encounter.slug,
                &participant.participant_key,
                request(id),
                false,
            )
            .unwrap();
        assert_eq!(f.worker.last_read_metrics().source_body_decodes, 1);
        assert_eq!(
            selected.selected.owners,
            request(id).selection.address.owners
        );
        match selected.presentation.body {
            RecordBodyView::Activity(entry) => {
                assert_eq!(entry.attack, activities[index].attack);
                if entry.kind == ActorActivityKindView::Strike {
                    assert_eq!(entry.attack.value, Some(13.into()));
                    assert!(entry.attack.adjustment.is_some());
                } else {
                    let spells = entry.casting_context.unwrap().spells.value.unwrap();
                    assert_eq!(spells.len(), 1);
                    assert_eq!(spells[0], activities[1]);
                }
            }
            RecordBodyView::Spell(spell) => {
                assert_eq!(
                    spell.damage.value.unwrap()[0].formula.value.as_deref(),
                    Some("(10d6)+4")
                );
                let notes = spell.runtime_notes.unwrap();
                assert_eq!(notes, activities[index].notes);
            }
            _ => panic!("selected family"),
        }
    }
    let twin = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &updated.participants[1].participant_key,
            request("cccccccccccccccc"),
            false,
        )
        .unwrap();
    assert_eq!(f.worker.last_read_metrics().source_body_decodes, 1);
    let RecordBodyView::Activity(twin) = twin.presentation.body else {
        panic!("twin strike")
    };
    assert_eq!(twin.attack.value, Some(12.into()));
    assert_eq!(f.worker.encounter(&encounter.slug).unwrap(), updated);
    let mut stale = request("eeeeeeeeeeeeeeee");
    stale.artifact_generation = "old-generation".into();
    let error = f
        .worker
        .encounter_reference(&encounter.slug, &participant.participant_key, stale, false)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
    assert_eq!(
        error.recoverable_action,
        Some(AppRecoverableAction::ReloadRecord)
    );
    assert_eq!(
        error.details,
        Some(json!({
            "expected_artifact_generation": "old-generation",
            "actual_artifact_generation": generation,
        }))
    );
    let mut foreign = request("eeeeeeeeeeeeeeee");
    foreign.selection.address.record_key = "equipment:oooooooooooooooo".into();
    assert!(
        f.worker
            .encounter_reference(
                &encounter.slug,
                &participant.participant_key,
                foreign,
                false
            )
            .unwrap_err()
            .to_string()
            .contains("does not belong")
    );
    assert!(
        f.worker
            .encounter_reference(
                &encounter.slug,
                "missing-participant",
                request("eeeeeeeeeeeeeeee"),
                false
            )
            .is_err()
    );
    assert!(
        f.worker
            .encounter_reference(
                &encounter.slug,
                &participant.participant_key,
                request("missing-owner"),
                false
            )
            .is_err()
    );
    let root = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            EncounterReferenceRequest {
                expected_encounter_revision: None,
                condition_id: None,
                artifact_generation: generation,
                selection: RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: None,
                    spell_rank: None,
                    record_key: "actors:aaaaaaaaaaaaaaaa".into(),
                    owners: vec![],
                    fields: vec![],
                    passage: None,
                    source_fingerprint: None,
                }
                .into_selection(),
            },
            false,
        )
        .unwrap();
    assert_eq!(
        root.presentation.body,
        updated.participants[0].presentation.as_ref().unwrap().body
    );
}

#[test]
fn restarted_encounter_reference_requires_reload_when_only_full_build_context_changes() {
    let service = |revision: &'static str| {
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                let mut built = input(
                    vec![record(
                        "actors",
                        "Actor",
                        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Stable actor","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"ac":{"value":22},"hp":{"max":60}}},"items":[{"_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Stable ability","system":{"description":{"value":"<p>Unchanged ability prose.</p>"}}}]}),
                    )],
                    false,
                );
                built.context.source_revision = Some(revision.into());
                let generation = built.context.preparation_sha256()?;
                for record in &mut built.records {
                    record.preparation_context_hash = generation.clone();
                }
                Ok(prepare_input_fixture(built)?)
            },
        ))
    };
    let a = service("revision-a");
    let encounter = a
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Generation recovery".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let current = a
        .worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "actors:aaaaaaaaaaaaaaaa".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| a.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let generation_a = current.artifact_generation.unwrap();
    let participant_key = current.participants[0].participant_key.clone();
    let request_a = EncounterReferenceRequest {
        expected_encounter_revision: None,
        condition_id: None,
        artifact_generation: generation_a.clone(),
        selection: RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: "actors:aaaaaaaaaaaaaaaa".into(),
            owners: vec![atlas_domain::OwnedContentLocator {
                collection: "/items".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable("bbbbbbbbbbbbbbbb".into()),
            }],
            fields: vec![],
            passage: None,
            source_fingerprint: None,
        }
        .into_selection(),
    };
    let selected_a = a
        .worker
        .encounter_reference(&encounter.slug, &participant_key, request_a.clone(), false)
        .unwrap();
    assert_eq!(selected_a.presentation.identity.title, "Stable ability");
    let fingerprint_a = a
        .worker
        .with_retrieval(&crate::ReadExecutionContext::uncancellable(), |r| {
            Ok(r.source_fingerprint().to_owned())
        })
        .unwrap();
    let mut updated = input(
        vec![record(
            "actors",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Stable actor","system":{"details":{"level":{"value":5}},"attributes":{"adjustment":null,"ac":{"value":22},"hp":{"max":60}}},"items":[{"_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Stable ability","system":{"description":{"value":"<p>Unchanged ability prose.</p>"}}}]}),
        )],
        false,
    );
    updated.context.source_revision = Some("revision-b".into());
    let hash = updated.context.preparation_sha256().unwrap();
    for record in &mut updated.records {
        record.preparation_context_hash = hash.clone();
    }
    crate::test_support::publish_input(a.worker.workspace_path(), &updated).unwrap();
    let b = &a;
    let (generation_b, fingerprint_b) = b
        .worker
        .with_retrieval(&crate::ReadExecutionContext::uncancellable(), |r| {
            r.reset_read_metrics();
            Ok((r.artifact_generation()?, r.source_fingerprint().to_owned()))
        })
        .unwrap();
    assert_ne!(generation_a, generation_b);
    assert_eq!(fingerprint_a, fingerprint_b);

    let lookup_encounter = encounter.slug.clone();
    let lookup_participant = participant_key.clone();
    let lookup_request = request_a.clone();
    let (error, metrics) = b
        .worker
        .with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |workspace| {
                let error = super::reference::read_encounter_reference(
                    workspace,
                    &lookup_encounter,
                    &lookup_participant,
                    lookup_request,
                    false,
                )
                .unwrap_err()
                .into_app_error();
                Ok((error, workspace.retrieval().read_metrics()))
            },
        )
        .unwrap();
    assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
    assert_eq!(
        error.details,
        Some(json!({
            "expected_artifact_generation": generation_a,
            "actual_artifact_generation": generation_b,
        }))
    );
    assert_eq!(error.retryable, Some(false));
    assert_eq!(
        error.recoverable_action,
        Some(AppRecoverableAction::ReloadRecord)
    );
    assert_eq!(
        metrics.source_body_decodes, 0,
        "generation conflict is rejected before selecting the owned document",
    );

    let refreshed = b.worker.encounter(&encounter.slug).unwrap();
    let mut request_b = request_a;
    request_b.artifact_generation = refreshed.artifact_generation.unwrap();
    let selected_b = b
        .worker
        .encounter_reference(&encounter.slug, &participant_key, request_b.clone(), false)
        .unwrap();
    assert_eq!(
        selected_b.selected.owners,
        request_b.selection.address.owners
    );
    assert_eq!(selected_b.presentation.identity.title, "Stable ability");

    request_b.selection.address.owners[0].identity =
        atlas_domain::OwnedContentIdentity::SnapshotLocal { index: 0 };
    request_b.selection.address.source_fingerprint = Some("old-source-fingerprint".into());
    let navigation_error = b
        .worker
        .encounter_reference(&encounter.slug, &participant_key, request_b, false)
        .unwrap_err()
        .into_app_error();
    assert_eq!(navigation_error.code, AppErrorCode::InvalidRequest);
    assert!(
        navigation_error
            .message
            .contains("snapshot-local navigation")
    );
    assert_eq!(navigation_error.recoverable_action, None);
}

#[test]
fn contextual_reference_uses_current_actor_level_and_effective_condition_value() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"contextActor0001","name":"Context creature","type":"npc","system":{"details":{"level":{"value":7},"publicNotes":"<p>@Damage[(ceil(@actor.level/2))d6[healing]]</p>"},"attributes":{"adjustment":null,"ac":{"value":22},"hp":{"max":60}},"traits":{"value":[],"rarity":"common"}},"items":[{"_id":"consumable000001","type":"consumable","name":"Scroll","system":{"description":{"value":"<p>@Damage[1d4[fire]]</p>"},"spell":{"_id":"nestedspell00001","type":"spell","name":"Stored spell","system":{"level":{"value":1},"description":{"value":"<p>@Damage[(@item.rank + 1d6)[fire]]</p>"}}}}},{"_id":"ownedWeapon00001","type":"weapon","name":"Fitted weapon","system":{"subitems":[{"_id":"ownedFitting0001","type":"equipment","name":"Fitted part","system":{"description":{"value":"<p>@Damage[1d6[fire]]</p>"}}}]}}]}),
                    ),
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"contextUnknown01","name":"Unknown adjustment","type":"npc","system":{"details":{"level":{"value":7},"publicNotes":"<p>@Damage[(ceil(@actor.level/2))d6[healing]]</p>"},"attributes":{"adjustment":"unsupported","ac":{"value":22},"hp":{"max":60}}}}),
                    ),
                    record(
                        "conditionitems",
                        "Item",
                        json!({"_id":"e1XGnhKNSQIm5IXg","name":"Stupefied","type":"condition","system":{"value":{"value":1,"isValued":true},"description":{"value":"<p>@Check[flat|showDC:all|dc:resolve(5+@item.badge.value)] with a DC equal to 5 + your stupefied value.</p>"}}}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Context formulas".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    f.worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "actors:contextActor0001".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let participant = &current.participants[0];
    let request = EncounterReferenceRequest {
        expected_encounter_revision: None,
        condition_id: None,
        artifact_generation: current.artifact_generation.clone().unwrap(),
        selection: RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: "actors:contextActor0001".into(),
            owners: vec![],
            fields: vec![],
            passage: None,
            spell_rank: None,
            source_fingerprint: None,
        }
        .into_selection(),
    };
    let selected = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            request.clone(),
            false,
        )
        .unwrap();
    let get_roll = |view: &RecordDetailView| {
        view.presentation
            .content
            .iter()
            .find_map(|f| match &f.body {
                PreparedFieldBodyView::Html { controls, .. } => {
                    controls.iter().find_map(|c| match &c.control {
                        ContentControlKindView::Damage { roll, .. } => roll.clone(),
                        _ => None,
                    })
                }
                _ => None,
            })
            .unwrap()
    };
    let old = get_roll(&selected);
    assert!(old.encounter.is_some());
    assert!(f.worker.roll_content(old.clone()).is_ok());
    let owner = |collection: &str, id: &str| atlas_domain::OwnedContentLocator {
        collection: collection.into(),
        identity: atlas_domain::OwnedContentIdentity::Stable(id.into()),
    };
    let mut item = request.clone();
    item.selection.address.owners = vec![owner("/items", "consumable000001")];
    let literal = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            item.clone(),
            false,
        )
        .unwrap();
    let mut forged = get_roll(&literal);
    assert!(forged.encounter.is_some());
    assert!(f.worker.roll_content(forged.clone()).is_ok());
    forged.encounter.as_mut().unwrap().participant_revision += 1;
    assert!(f.worker.roll_content(forged).is_err());

    item.selection
        .address
        .owners
        .push(owner("/system/spell", "nestedspell00001"));
    item.selection.spell_rank = Some(1);
    let stored = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            record_key: item.selection.address.record_key.clone(),
            owners: item.selection.address.owners.clone(),
            fields: vec![],
            passage: None,
            spell_rank: Some(1),
            source_fingerprint: None,
            expected_artifact_generation: None,
        })
        .unwrap();
    let mut nested = get_roll(&stored);
    assert!(f.worker.roll_content(nested.clone()).is_ok());
    nested.encounter = old.encounter.clone();
    let rejected = f.worker.roll_content(nested).unwrap_err().into_app_error();
    let reader_error = f
        .worker
        .encounter_reference(&encounter.slug, &participant.participant_key, item, false)
        .unwrap_err()
        .into_app_error();
    assert_eq!(rejected.message, reader_error.message);
    assert!(rejected.message.contains("selected spell"));
    let canonical = f
        .worker
        .with_retrieval(&crate::ReadExecutionContext::uncancellable(), |r| {
            Ok(
                r.read_attributed_content(&[atlas_record::source_content::SourceContentLocator {
                    record: "actors:contextActor0001".parse().unwrap(),
                    owners: vec![],
                    field: "/system/details/publicNotes".into(),
                }])?
                .content
                .fields[0]
                    .html
                    .clone()
                    .unwrap(),
            )
        })
        .unwrap();
    let section = atlas_record::source_record::select_prepared_html_sections(&canonical)
        .unwrap()
        .remove(0);
    let mut passage_request = request.clone();
    passage_request.selection.fields = vec!["/system/details/publicNotes".into()];
    passage_request.selection.passage = Some(atlas_domain::SourcePassageAddress::HtmlSection {
        prepared_html_sha256: atlas_search::test_support::hash(canonical.as_bytes()),
        canonical_text_sha256: atlas_search::test_support::hash(section.text.as_bytes()),
        selection_version: atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION.into(),
        section_ordinal: 0,
        label: section.label,
        chunk_bytes: atlas_domain::SourceByteRange {
            start: 0,
            end: section.text.len(),
        },
    });
    let mut update = super::tests::update(participant);
    update.participant_variant = Some(EncounterParticipantVariantView::Weak);
    f.worker
        .update_encounter_participant(&encounter.slug, &participant.participant_key, update)
        .unwrap();
    assert!(
        f.worker.roll_content(old).is_err(),
        "changed participant revision cannot reuse its old offer"
    );
    let updated = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            request.clone(),
            false,
        )
        .unwrap();
    let mut nested_part = request.clone();
    nested_part.selection.address.owners = vec![
        owner("/items", "ownedWeapon00001"),
        owner("/system/subitems", "ownedFitting0001"),
    ];
    let nested = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            nested_part,
            false,
        )
        .unwrap();
    let nested_roll = get_roll(&nested);
    assert!(nested_roll.encounter.is_none());
    assert_eq!(
        f.worker.roll_content(nested_roll).unwrap().components[0]
            .outcome
            .formula,
        "1d6"
    );
    let outcome = f.worker.roll_content(get_roll(&updated)).unwrap();
    assert!((3..=18).contains(&outcome.components[0].outcome.total));
    let addressed = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            passage_request,
            false,
        )
        .unwrap();
    let addressed_html = addressed
        .presentation
        .content
        .iter()
        .find_map(|field| match &field.body {
            PreparedFieldBodyView::Html { html, .. } => Some(html.as_str()),
            _ => None,
        })
        .unwrap();
    assert!(addressed_html.contains("data-atlas-passage-target"));
    assert!(addressed_html.contains(">4d6</span>"));
    let damage_label = |view: &RecordDetailView| {
        view.presentation.content.iter().find_map(|field| {
            let PreparedFieldBodyView::Html { controls, .. } = &field.body else {
                return None;
            };
            controls.iter().find_map(|control| match &control.control {
                ContentControlKindView::Damage {
                    encounter_damage: Some(damage),
                    ..
                } => damage.label.as_ref().map(|label| label.formula.clone()),
                _ => None,
            })
        })
    };
    assert_eq!(damage_label(&addressed).as_deref(), Some("3d6"));
    let current = f.worker.encounter(&encounter.slug).unwrap();
    f.worker
        .add_encounter_participant_condition(
            &encounter.slug,
            &participant.participant_key,
            AddEncounterParticipantConditionRequest {
                expected_reference_revision: None,
                request_id: "context-stupefied".into(),
                event_intent: Default::default(),
                decisions: Default::default(),
                expected_encounter_revision: current.revision,
                scope: Default::default(),
                extra_action: Default::default(),
                immunity_override: false,
                parameters: Default::default(),
                origin: None,
                condition_ref: Some("conditionitems:e1XGnhKNSQIm5IXg".into()),
                name: None,
                value: Some(2),
                source_participant_key: None,
                duration: None,
                note: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let condition = &current.participants[0].conditions[0];
    let mut request = request;
    request.condition_id = Some(condition.condition_id);
    request.selection.address.record_key = condition.condition_key.clone().unwrap();
    let selected = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &participant.participant_key,
            request.clone(),
            false,
        )
        .unwrap();
    let text = selected
        .presentation
        .content
        .iter()
        .find_map(|f| match &f.body {
            PreparedFieldBodyView::Html { html, .. } => Some(html),
            _ => None,
        })
        .unwrap();
    assert!(text.contains("DC 7 flat check"));
    assert!(!text.contains("your stupefied value"));
    request.condition_id = Some(condition.condition_id + 999);
    assert!(
        f.worker
            .encounter_reference(
                &encounter.slug,
                &participant.participant_key,
                request,
                false
            )
            .is_err()
    );
    let generic = f
        .worker
        .record_detail("conditionitems:e1XGnhKNSQIm5IXg")
        .unwrap();
    let generic = serde_json::to_string(&generic.presentation.content).unwrap();
    assert!(generic.contains("5 + your stupefied value"));
    assert!(!generic.contains("DC 6"));
    f.worker
        .add_encounter_record_participant(
            &encounter.slug,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: "actors:contextUnknown01".into(),
                quantity: 1,
                initiative: None,
            },
        )
        .unwrap();
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let fallback = current
        .participants
        .iter()
        .find(|p| p.record_key.as_deref() == Some("actors:contextUnknown01"))
        .unwrap();
    let fallback = f
        .worker
        .encounter_reference(
            &encounter.slug,
            &fallback.participant_key,
            EncounterReferenceRequest {
                expected_encounter_revision: None,
                condition_id: None,
                artifact_generation: current.artifact_generation.unwrap(),
                selection: RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: None,
                    record_key: "actors:contextUnknown01".into(),
                    owners: vec![],
                    fields: vec![],
                    passage: None,
                    spell_rank: None,
                    source_fingerprint: None,
                }
                .into_selection(),
            },
            false,
        )
        .unwrap();
    assert_eq!(damage_label(&fallback).as_deref(), Some("4d6"));
    assert!(f.worker.roll_content(get_roll(&fallback)).is_ok());
}

#[test]
fn inline_dcs_follow_the_checked_participant_and_preserve_authored_checks() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({
                            "_id":"exampleWarWraith","name":"War Wraith","type":"npc",
                            "system":{"details":{"level":{"value":9}},"attributes":{"adjustment":null,"hp":{"max":130}},"traits":{"value":[]}},
                            "items":[{
                                "_id":"gripOfFearAction","name":"Grip of Fear","type":"action",
                                "system":{"description":{"value":concat!(
                                    "<p>The target attempts a @Check[will|dc:28|basic|showDC:all] save.</p>",
                                    "<p>@Check[fortitude,will|dc:28|adjustment:0,2|showDC:all] ",
                                    "@Check[will|dc:25|immutable:false|showDC:all] ",
                                    "@Check[flat|dc:11|showDC:all] ",
                                    "@Check[will|dc:28|showDC:none] ",
                                    "<b>@Check[will|dc:28|showDC:all]{Resist the curse}</b> ",
                                    "@Check[will|dc:resolve(28)|showDC:all].</p>",
                                    "<p>@Damage[9d6[mental]|immutable] damage. ",
                                    "@Damage[3d10[mental]|options:item:frequency:limited|shortLabel] mental damage. ",
                                    "@Damage[15d6[piercing]|traits:area-damage,item:frequency:limited] piercing damage. ",
                                    "<b>@Damage[1d6[mental]]{Custom damage}</b>.</p>"
                                )}}
                            }]
                        }),
                    ),
                    record(
                        "conditionitems",
                        "Item",
                        json!({
                            "_id":"TBSHQspnbcqxsmjL","name":"Frightened","type":"condition",
                            "system":{"slug":"frightened","value":{"isValued":true,"value":1}}
                        }),
                    ),
                    record(
                        "conditionitems",
                        "Item",
                        json!({
                            "_id":"fesd1n5eVhpCSS18","name":"Sickened","type":"condition",
                            "system":{"slug":"sickened","value":{"isValued":true,"value":1}}
                        }),
                    ),
                    record(
                        "conditionitems",
                        "Item",
                        json!({
                            "_id":"e1XGnhKNSQIm5IXg","name":"Stupefied","type":"condition",
                            "system":{"slug":"stupefied","value":{"isValued":true,"value":1}}
                        }),
                    ),
                ],
                false,
            )?)
        },
    ));
    let encounter = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Inline DCs".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let record_key = "actors:exampleWarWraith";
    for (quantity, participant_variant) in
        [(2, None), (1, Some(EncounterParticipantVariantView::Elite))]
    {
        f.worker
            .add_encounter_record_participant(
                &encounter.slug,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    record_ref: record_key.into(),
                    quantity,
                    participant_variant,
                    initiative: None,
                },
            )
            .unwrap();
    }
    let before = f.worker.encounter(&encounter.slug).unwrap();
    let mut normal = before
        .participants
        .iter()
        .filter(|entry| entry.participant_variant == EncounterParticipantVariantView::Normal);
    let conditioned = &normal.next().unwrap().participant_key;
    let other = &normal.next().unwrap().participant_key;
    let elite = &before
        .participants
        .iter()
        .find(|entry| entry.participant_variant == EncounterParticipantVariantView::Elite)
        .unwrap()
        .participant_key;
    for (who, condition, value) in [
        (conditioned, "TBSHQspnbcqxsmjL", 2),
        (conditioned, "fesd1n5eVhpCSS18", 1),
        (other, "e1XGnhKNSQIm5IXg", 2),
        (elite, "TBSHQspnbcqxsmjL", 2),
    ] {
        let revision = f.worker.encounter(&encounter.slug).unwrap().revision;
        f.worker
            .add_encounter_participant_condition(
                &encounter.slug,
                who,
                AddEncounterParticipantConditionRequest {
                    expected_reference_revision: None,
                    request_id: crate::test_support::next_request_id(),
                    event_intent: Default::default(),
                    decisions: Default::default(),
                    expected_encounter_revision: revision,
                    condition_ref: Some(format!("conditionitems:{condition}")),
                    name: None,
                    value: Some(value),
                    source_participant_key: None,
                    duration: None,
                    note: None,
                    scope: Default::default(),
                    extra_action: Default::default(),
                    immunity_override: false,
                    parameters: Default::default(),
                    origin: None,
                },
            )
            .unwrap();
    }
    let current = f.worker.encounter(&encounter.slug).unwrap();
    let reading = EmbeddedReadingRequest {
        include_section_rendering: true,
        parent: EmbeddedReadingParent {
            record_key: record_key.into(),
        },
        artifact_generation: current.artifact_generation.unwrap(),
        selection: EmbeddedReadingSelection::Abilities {
            group: None,
            cursor: None,
            target: None,
        },
    };
    let fields = |view: EmbeddedReadingBatchView| view.entries.into_iter().next().unwrap();
    let get_checks = |content: &[PreparedContentFieldView]| {
        content
            .iter()
            .flat_map(|field| match &field.body {
                PreparedFieldBodyView::Html { controls, .. } => controls.as_slice(),
                _ => &[],
            })
            .filter_map(|control| match &control.control {
                ContentControlKindView::Check { inline_dc, .. } => Some(inline_dc.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let static_entry = fields(f.worker.embedded_reading(reading.clone()).unwrap());
    assert!(
        get_checks(&static_entry.content)
            .iter()
            .all(Option::is_none)
    );
    let selected_reading = |revision| EncounterEmbeddedReadingRequest {
        expected_encounter_revision: revision,
        reading: reading.clone(),
    };
    let read = |who| {
        fields(
            f.worker
                .encounter_embedded_reading(
                    &encounter.slug,
                    who,
                    selected_reading(current.revision),
                    &crate::ReadExecutionContext::uncancellable(),
                )
                .unwrap(),
        )
    };
    let active = read(conditioned);
    let clean = read(other);
    let elite_reading = read(elite);
    let inline_rolls = |content: &[PreparedContentFieldView]| {
        content
            .iter()
            .flat_map(|field| match &field.body {
                PreparedFieldBodyView::Html { controls, .. } => controls.as_slice(),
                _ => &[],
            })
            .filter_map(|control| match &control.control {
                ContentControlKindView::Damage {
                    roll: Some(roll),
                    literal: Some(literal),
                    encounter_damage,
                    ..
                } => Some((
                    roll.clone(),
                    literal.components[0].formula.clone(),
                    encounter_damage.clone(),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let normal = inline_rolls(&active.content);
    let stateless = inline_rolls(&static_entry.content);
    assert_eq!(stateless[0].1, "9d6");
    assert!(stateless[0].0.encounter.is_none());
    assert_eq!(normal[0].1, "9d6");
    assert!(normal[0].0.encounter.is_some());
    let adjusted = inline_rolls(&elite_reading.content);
    for ((offer, prepared, damage), formula) in
        adjusted.iter().zip(["9d6+2", "3d10+4", "15d6+4", "1d6+2"])
    {
        assert_eq!(prepared, formula);
        assert_eq!(
            f.worker.roll_content(offer.clone()).unwrap().components[0]
                .outcome
                .formula,
            formula
        );
        if let Some(label) = damage.as_ref().unwrap().label.as_ref() {
            assert_eq!(label.formula, formula);
        }
    }
    assert_eq!(adjusted.len(), 4);
    assert!(
        adjusted[1]
            .2
            .as_ref()
            .unwrap()
            .label
            .as_ref()
            .unwrap()
            .after
            .is_empty()
    );
    assert!(adjusted[3].2.as_ref().unwrap().label.is_none());
    let checks = get_checks(&active.content);
    let first = checks[0].as_ref().unwrap();
    assert_eq!(first.label.as_deref(), Some("DC 26 basic Will save"));
    assert_eq!(first.values[0].printed, 28);
    assert_eq!(first.values[0].effective, Some(26));
    assert_eq!(
        first
            .modifiers
            .iter()
            .map(|modifier| (modifier.label.as_str(), modifier.value))
            .collect::<Vec<_>>(),
        [("Frightened", -2)]
    );
    assert_eq!(
        checks[1]
            .as_ref()
            .unwrap()
            .values
            .iter()
            .map(|value| value.effective)
            .collect::<Vec<_>>(),
        [Some(26), Some(28)]
    );
    assert!(checks[2..5].iter().all(Option::is_none));
    assert!(checks[5].as_ref().unwrap().label.is_none());
    assert_eq!(checks[5].as_ref().unwrap().values[0].effective, Some(26));
    assert!(checks[6].is_none());
    assert_eq!(
        get_checks(&clean.content)[0].as_ref().unwrap().values[0].effective,
        Some(28)
    );
    let elite_checks = get_checks(&read(elite).content);
    let elite_dc = elite_checks[0].as_ref().unwrap();
    assert_eq!(elite_dc.values[0].effective, Some(28));
    assert_eq!(
        elite_dc
            .modifiers
            .iter()
            .map(|modifier| (modifier.label.as_str(), modifier.value))
            .collect::<Vec<_>>(),
        [("Elite", 2), ("Frightened", -2)],
    );
    assert_eq!(
        active.content[0].section_rendering,
        static_entry.content[0].section_rendering
    );

    let request = |revision| EncounterReferenceRequest {
        expected_encounter_revision: Some(revision),
        condition_id: None,
        artifact_generation: reading.artifact_generation.clone(),
        selection: RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: record_key.into(),
            owners: active.navigation.owners.clone(),
            fields: vec![],
            passage: None,
            spell_rank: None,
            source_fingerprint: active.navigation.source_fingerprint.clone(),
        }
        .into_selection(),
    };
    let detail = f
        .worker
        .encounter_reference(
            &encounter.slug,
            conditioned,
            request(current.revision),
            true,
        )
        .unwrap();
    assert_eq!(get_checks(&detail.presentation.content), checks);
    let stale_read = f.worker.encounter_embedded_reading(
        &encounter.slug,
        conditioned,
        selected_reading(before.revision),
        &crate::ReadExecutionContext::uncancellable(),
    );
    assert_eq!(
        stale_read.unwrap_err().into_app_error().code,
        AppErrorCode::EncounterTurnConflict
    );
    let stale_reference = f.worker.encounter_reference(
        &encounter.slug,
        conditioned,
        request(before.revision),
        false,
    );
    assert_eq!(
        stale_reference.unwrap_err().into_app_error().code,
        AppErrorCode::EncounterTurnConflict
    );
}
