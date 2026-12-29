use super::*;
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use std::cell::RefCell;

thread_local! {
    static STATEMENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}
fn trace_statements<T>(
    connection: &mut rusqlite::Connection,
    run: impl FnOnce(&mut rusqlite::Connection) -> crate::LocalStateResult<T>,
) -> crate::LocalStateResult<(T, Vec<String>)> {
    STATEMENTS.with(|statements| statements.borrow_mut().clear());
    connection.trace_v2(
        TraceEventCodes::SQLITE_TRACE_STMT,
        Some(|event: TraceEvent<'_>| {
            if let TraceEvent::Stmt(_, sql) = event {
                STATEMENTS.with(|statements| statements.borrow_mut().push(sql.into()));
            }
        }),
    )?;
    let result = run(connection);
    connection.trace_v2(TraceEventCodes::empty(), None::<fn(TraceEvent<'_>)>)?;
    Ok((result?, STATEMENTS.with(|statements| statements.take())))
}

fn measured_roster(
    connection: &mut rusqlite::Connection,
) -> crate::LocalStateResult<(EncounterWithParticipants, usize)> {
    let (roster, statements) = trace_statements(connection, |connection| {
        EncountersRead::from_connection(connection, 1).get_with_participants("test")
    })?;
    Ok((roster.unwrap(), statements.len()))
}

#[test]
fn roster_statement_count_depends_on_collections_instead_of_participant_count()
-> crate::LocalStateResult<()> {
    let store = fixture("roster-statements")?;
    let mut connection = store.connection()?;
    assert!(measured_roster(&mut connection)?.1 <= 2);
    let mut populated_statements = None;
    for count in 1..=40 {
        store
            .encounters()
            .add_participant("test", creature(&format!("Actor {count}"), Some(count), 20))?;
        if [1, 2, 8, 40].contains(&count) {
            let (roster, statements) = measured_roster(&mut connection)?;
            assert_eq!(roster.participants.len(), count as usize);
            assert!(
                statements <= 9,
                "roster size {count}: {statements} statements"
            );
            assert_eq!(
                statements,
                *populated_statements.get_or_insert(statements),
                "roster size {count}"
            );
        }
    }
    Ok(())
}

#[test]
fn participant_guard_and_hp_write_hydrate_a_single_roster() -> crate::LocalStateResult<()> {
    let store = fixture("hp-write-roster")?;
    for i in 1..=40 {
        store
            .encounters()
            .add_participant("test", creature(&format!("Actor {i}"), Some(i), 20))?;
    }
    let mut connection = store.connection()?;
    let snapshot = store.encounters().get_with_participants("test")?.unwrap();
    let actor = &snapshot.participants[0];
    let key = &snapshot.encounter.encounter_key;
    let mut change = ParticipantEventChange::preserving(actor);
    change.current_hp = Some(19);
    let intent = serde_json::json!({"apply":"damage"});
    let (_, statements) = trace_statements(&mut connection, |connection| {
        let tx = connection.transaction()?;
        let events = EncountersWrite::from_connection(&tx, 1);
        assert!(
            events
                .condition_event_receipt(key, "hit", &intent)?
                .is_none()
        );
        assert_eq!(
            events.event_participant_revision(key, &actor.participant_key)?,
            Some(actor.revision)
        );
        events.apply_condition_event(
            key,
            "hit",
            &intent,
            snapshot.encounter.revision,
            PreparedConditionEvent {
                participant_changes: vec![change],
                ..Default::default()
            },
        )?;
        tx.commit()?;
        Ok(())
    })?;
    let rosters = statements
        .iter()
        .filter(|sql| sql.contains("participant.initiative IS NULL ASC"))
        .count();
    assert_eq!(rosters, 1);
    assert_eq!(
        store
            .encounters()
            .get_with_participants("test")?
            .unwrap()
            .participants[0]
            .current_hp,
        Some(19)
    );
    Ok(())
}

#[test]
fn batched_roster_preserves_child_order_empty_values_and_other_encounter_isolation()
-> crate::LocalStateResult<()> {
    let store = fixture("roster-aggregates")?;
    let one = store
        .encounters()
        .add_participant("test", creature("One", Some(10), 20))?;
    let mut unknown = creature("Unknown", None, 0);
    unknown.max_hp = None;
    unknown.current_hp = None;
    let two = store.encounters().add_participant("test", unknown)?;
    let connection = store.connection()?;
    let owner = atlas_domain::OwnedContentLocator {
        collection: "items".into(),
        identity: atlas_domain::OwnedContentIdentity::Stable("aaaaaaaaaaaaaaaa".into()),
    };
    let ability = ParticipantAbilityState {
        owner: owner.clone(),
        rule_ordinal: Some(0),
        source_fingerprint: "kept-source".into(),
        declaration_identity: None,
        value: AbilityStateValue::Uses { remaining: 0 },
    };
    connection.execute(
        "INSERT INTO encounter_ability_states VALUES(?1,?2,0,?3)",
        rusqlite::params![
            one.participant_key,
            serde_json::to_string(&owner)?,
            super::super::receipt_codec::encode(&ability)?
        ],
    )?;
    let id: i64 = connection.query_row(
        "SELECT id FROM encounter_participants WHERE participant_key=?1",
        [&one.participant_key],
        |row| row.get(0),
    )?;
    for (condition, created) in [(91, "later"), (92, "earlier"), (93, "earlier")] {
        connection.execute("INSERT INTO encounter_participant_conditions(id,participant_id,name,value,created_at,updated_at) VALUES(?1,?2,'Independent',NULL,?3,?3)",rusqlite::params![condition,id,created])?;
    }
    connection.execute(
        "INSERT INTO encounter_persistent_precedence VALUES(?1,'z','[91,92]')",
        [id],
    )?;
    connection.execute(
        "INSERT INTO encounter_persistent_precedence VALUES(?1,'a','[]')",
        [id],
    )?;
    connection.execute(
        "INSERT INTO encounter_spell_resources VALUES(?1,'z',4,0,NULL)",
        [id],
    )?;
    connection.execute(
        "INSERT INTO encounter_spell_resources VALUES(?1,'a',1,1,0)",
        [id],
    )?;
    connection.execute("INSERT INTO encounter_expended_spells VALUES(?1,'z')", [id])?;
    connection.execute("INSERT INTO encounter_expended_spells VALUES(?1,'a')", [id])?;
    store.encounters().create(NewEncounter {
        tags: vec![],
        slug: "other".into(),
        name: "Other".into(),
        description: None,
        note: None,
    })?;
    let other = store
        .encounters()
        .add_participant("other", creature("Other", None, 20))?;
    connection.execute(
        "INSERT INTO encounter_ability_states VALUES(?1,'malformed',-1,'invalid')",
        [&other.participant_key],
    )?;
    assert!(
        EncountersRead::from_connection(&connection, 1)
            .get_with_participants("other")
            .is_err()
    );
    connection.execute("UPDATE encounter_participant_conditions SET duration_amount=1,duration_unit='minutes',duration_anchor_key=?1,duration_event='end',duration_remaining_seconds=7 WHERE id=91", [&one.participant_key])?;
    let trackers = ["a", "z"].map(|key| ManualTracker {
        tracker_key: key.into(),
        name: format!("Tracker {key}"),
        duration: ConditionDuration {
            amount: 1,
            unit: ConditionDurationUnit::Minutes,
            timing: Some(ConditionTiming {
                participant_key: one.participant_key.clone(),
                event: ConditionTurnEvent::End,
            }),
            remaining_seconds: None,
        },
        progress: TrackerProgress::Seconds(7),
    });
    for (position, tracker) in (1_i64..).zip(trackers.iter().rev()) {
        connection.execute(
            "INSERT INTO encounter_manual_trackers VALUES(?1,?2,?3,?4)",
            rusqlite::params![
                one.participant_key,
                tracker.tracker_key,
                super::super::receipt_codec::encode(tracker)?,
                position
            ],
        )?;
    }
    connection.execute(
        "INSERT INTO encounter_manual_trackers VALUES(?1,'invalid','not-json',1)",
        [&other.participant_key],
    )?;
    let roster = EncountersRead::from_connection(&connection, 1)
        .get_with_participants("test")?
        .unwrap();
    assert_eq!(
        roster
            .participants
            .iter()
            .map(|p| p.participant_key.as_str())
            .collect::<Vec<_>>(),
        vec![one.participant_key.as_str(), two.participant_key.as_str()]
    );
    let first = &roster.participants[0];
    assert_eq!(first.ability_states, vec![ability]);
    assert_eq!(
        first
            .conditions
            .iter()
            .map(|c| c.condition_id)
            .collect::<Vec<_>>(),
        vec![92, 93, 91]
    );
    assert!(first.conditions.iter().all(|c| c.value.is_none()));
    assert_eq!(
        first
            .conditions
            .iter()
            .find(|c| c.condition_id == 91)
            .unwrap()
            .duration
            .as_ref()
            .unwrap()
            .remaining_seconds,
        Some(7)
    );
    assert_eq!(
        first.manual_trackers,
        [trackers[1].clone(), trackers[0].clone()]
    );
    assert_eq!(
        first.persistent_precedence,
        vec![
            PersistentSourcePrecedence {
                episode_id: "a".into(),
                source_order: vec![]
            },
            PersistentSourcePrecedence {
                episode_id: "z".into(),
                source_order: vec![91, 92]
            }
        ]
    );
    assert_eq!(first.expended_spells, vec!["a", "z"]);
    assert_eq!(
        first.spell_resources,
        vec![
            SpellResource {
                key: "a".into(),
                capacity: 1,
                remaining: 1,
                undo_remaining: Some(0)
            },
            SpellResource {
                key: "z".into(),
                capacity: 4,
                remaining: 0,
                undo_remaining: None
            }
        ]
    );
    let empty = &roster.participants[1];
    assert!(empty.max_hp.is_none() && empty.current_hp.is_none() && empty.turn_resources.is_none());
    assert!(
        empty.manual_trackers.is_empty()
            && empty.ability_states.is_empty()
            && empty.conditions.is_empty()
            && empty.persistent_precedence.is_empty()
            && empty.expended_spells.is_empty()
            && empty.spell_resources.is_empty()
    );
    assert_eq!(
        super::super::storage::participant(&connection, 1, &one.participant_key)?.unwrap(),
        *first
    );
    Ok(())
}

#[test]
fn note_edits_leave_every_tie_untouched() -> crate::LocalStateResult<()> {
    let store = fixture("sparse-notes")?;
    let mut db = store.connection()?;
    for initiative in [None, Some(10)] {
        let a = store
            .encounters()
            .add_participant("test", creature("A", initiative, 20))?;
        let b = store
            .encounters()
            .add_participant("test", creature("B", initiative, 20))?;
        for order in [2, 27, 1_000_001] {
            db.execute(
                "UPDATE encounter_participants SET initiative_order=?1 WHERE participant_key=?2",
                rusqlite::params![order, b.participant_key],
            )?;
            let snapshot = store.encounters().get_with_participants("test")?.unwrap();
            let mut change = edit(
                snapshot
                    .participants
                    .iter()
                    .find(|p| p.participant_key == a.participant_key)
                    .unwrap(),
            );
            change.note = Some(format!("Order {order}"));
            let (_, statements) = trace_statements(&mut db, |db| {
                let tx = db.transaction()?;
                EncountersWrite::from_connection(&tx, 1).update_participant(change)?;
                tx.commit()?;
                Ok(())
            })?;
            assert!(
                statements
                    .iter()
                    .all(|s| !s.starts_with("UPDATE encounter_participants")
                        || !s.contains("initiative_order"))
            );
            let saved = store.encounters().get_with_participants("test")?.unwrap();
            let other = saved
                .participants
                .iter()
                .find(|p| p.participant_key == b.participant_key)
                .unwrap();
            assert_eq!((other.initiative_order, other.revision), (order, 0));
        }
    }
    Ok(())
}

#[test]
fn initiative_batch_writes_scale_with_changed_rows() -> crate::LocalStateResult<()> {
    let mut metrics = Vec::new();
    for count in [1, 40, 200] {
        let store = fixture(&format!("roll-count-{count}"))?;
        let mut db = store.connection()?;
        let mut batch = Vec::new();
        {
            let tx = db.transaction()?;
            let domain = EncountersWrite::from_connection(&tx, 1);
            for n in 0..count {
                let p =
                    domain.add_participant("test", creature(&format!("Actor {n}"), None, 20))?;
                batch.push(ResolvedInitiativeRoll {
                    participant_key: p.participant_key,
                    expected_revision: 0,
                    basis: "Perception".into(),
                    formula: "20".into(),
                });
            }
            tx.commit()?;
        }
        let before = store.encounters().get_with_participants("test")?.unwrap();
        let start = std::time::Instant::now();
        let (receipt, statements) = trace_statements(&mut db, |db| {
            let tx = db.transaction()?;
            let receipt = EncountersWrite::from_connection(&tx, 1).roll_initiative(
                &before.encounter.encounter_key,
                "roll",
                before.encounter.revision,
                &batch,
            )?;
            tx.commit()?;
            Ok(receipt)
        })?;
        let elapsed = start.elapsed();
        let writes = statements
            .iter()
            .filter(|s| {
                s.starts_with("UPDATE encounter_participants") && s.contains("initiative_order")
            })
            .count();
        eprintln!(
            "initiative {count}: {} statements, {writes} tie writes, {elapsed:?} elapsed with trace",
            statements.len()
        );
        let saved = store.encounters().get_with_participants("test")?.unwrap();
        assert_eq!(
            saved.encounter.revision,
            before.encounter.revision + count as i64
        );
        for (i, ((input, roll), p)) in batch
            .iter()
            .zip(receipt.rolls)
            .zip(saved.participants)
            .enumerate()
        {
            assert_eq!(input.participant_key, roll.participant_key);
            assert_eq!(p.participant_key, roll.participant_key);
            assert_eq!(
                (p.initiative, p.initiative_order, p.revision),
                (Some(20), i as i64 + 1, i as i64 + 1)
            );
        }
        let issued = statements
            .iter()
            .filter(|s| !s.starts_with("-- TRIGGER "))
            .count();
        metrics.push((count, writes, issued));
    }
    for (count, writes, statements) in metrics {
        assert!(
            writes <= 2 * count,
            "{writes} order writes for {count} rolls"
        );
        assert!(statements <= 2 * count + 20, "unexpected per-roll work");
    }
    Ok(())
}
