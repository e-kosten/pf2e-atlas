use super::*;
use crate::LocalStateResult;
use rusqlite::params;

fn orders(snapshot: &EncounterWithParticipants) -> Vec<(&str, Option<i64>, i64, i64)> {
    snapshot
        .participants
        .iter()
        .map(|p| {
            (
                p.display_name.as_str(),
                p.initiative,
                p.initiative_order,
                p.revision,
            )
        })
        .collect()
}

#[test]
fn sparse_drag_compacts_only_affected_groups_and_preserves_turn() -> LocalStateResult<()> {
    let store = fixture("sparse-drag")?;
    let mut db = store.connection()?;
    let tx = db.transaction()?;
    let write = EncountersWrite::from_connection(&tx, 1);
    let mut keys = vec![];
    for (name, value, order) in [
        ("A", Some(10), 1),
        ("B", Some(10), 1_000_001),
        ("C", Some(10), 9_999_999),
        ("D", None, 9_999_999),
        ("E", Some(1), i64::MAX - 1),
    ] {
        let p = write.add_participant("test", creature(name, value, 20))?;
        tx.execute(
            "UPDATE encounter_participants SET initiative_order=?1 WHERE participant_key=?2",
            params![order, p.participant_key],
        )?;
        keys.push(p.participant_key);
    }
    write.set_current_turn("test", Some(&keys[1]))?;
    let drag = |from: usize, to: usize, placement| {
        write.reorder_participant(ReorderEncounterParticipant {
            participant_key: keys[from].clone(),
            target_participant_key: keys[to].clone(),
            placement,
        })
    };
    drag(1, 0, ReorderPlacement::Before)?;
    let after = write.get_with_participants("test")?.unwrap();
    assert_eq!(
        orders(&after),
        [
            ("B", Some(10), 1, 2),
            ("A", Some(10), 2, 1),
            ("C", Some(10), 3, 1),
            ("E", Some(1), i64::MAX - 1, 0),
            ("D", None, 9_999_999, 0)
        ]
    );
    drag(0, 3, ReorderPlacement::After)?;
    let after = write.get_with_participants("test")?.unwrap();
    assert_eq!(
        orders(&after),
        [
            ("B", Some(10), 1, 2),
            ("C", Some(10), 2, 2),
            ("E", Some(1), i64::MAX - 1, 0),
            ("D", None, 1, 1),
            ("A", None, 2, 3)
        ]
    );
    assert_eq!(
        after.encounter.current_turn_participant_key,
        Some(keys[1].clone())
    );
    Ok(())
}

#[test]
fn quantity_reserves_positions_and_ties_before_initializing_any_copy() -> LocalStateResult<()> {
    for (position, tie) in [
        (i64::MAX - 2, 1),
        (1, i64::MAX - 2),
        (i64::MAX - 2, i64::MAX - 2),
    ] {
        let store = fixture("batch-append")?;
        let mut db = store.connection()?;
        let tx = db.transaction()?;
        let write = EncountersWrite::from_connection(&tx, 1);
        let first = write.add_participant("test", creature("A", None, 20))?;
        tx.execute("UPDATE encounter_participants SET position=?1, initiative_order=?2 WHERE participant_key=?3",params![position,tie,first.participant_key])?;
        let added = write.add_participants(
            "test",
            ["B", "C"]
                .into_iter()
                .map(|name| AddEncounterParticipant {
                    hp_origin: crate::ParticipantHpOrigin::DerivedPristine,
                    ..creature(name, None, 20)
                })
                .collect(),
        )?;
        let after = write.get_with_participants("test")?.unwrap();
        assert_eq!(
            added
                .iter()
                .map(|p| (p.display_name.as_str(), p.position, p.initiative_order))
                .collect::<Vec<_>>(),
            [("B", 2, 2), ("C", 3, 3)],
            "position={position} tie={tie}"
        );
        assert_eq!(after.participants[1..], added);
        for copy in &added {
            assert_eq!(copy.revision, 0);
            write.initialize_participant_hp(&copy.participant_key, Some(18))?;
        }
        assert_eq!(
            write.get_with_participants("test")?.unwrap().participants[1..]
                .iter()
                .map(|p| p.current_hp)
                .collect::<Vec<_>>(),
            [Some(18), Some(18)]
        );
    }
    Ok(())
}

#[test]
fn append_compacts_exhausted_sequences_without_replacing_identities() -> LocalStateResult<()> {
    let store = fixture("exhausted-append")?;
    let mut db = store.connection()?;
    let tx = db.transaction()?;
    let write = EncountersWrite::from_connection(&tx, 1);
    let a = write.add_participant("test", creature("A", None, 20))?;
    tx.execute("UPDATE encounter_participants SET position=?1,initiative_order=?1 WHERE participant_key=?2",params![i64::MAX-1,a.participant_key])?;
    let b = write.add_participant("test", creature("B", None, 20))?;
    let after = write.get_with_participants("test")?.unwrap();
    assert_eq!(orders(&after), [("A", None, 1, 2), ("B", None, 2, 0)]);
    assert_eq!(after.participants[0].participant_key, a.participant_key);
    assert_eq!(after.participants[0].position, 1);
    assert_eq!(b.position, 2);

    let tracker = |key: &str| ManualTrackerChange {
        participant_key: a.participant_key.clone(),
        tracker_key: key.into(),
        value: Some(ManualTracker {
            tracker_key: key.into(),
            name: key.into(),
            duration: ConditionDuration {
                amount: 1,
                unit: ConditionDurationUnit::Rounds,
                timing: None,
                remaining_seconds: None,
            },
            progress: TrackerProgress::Rounds(1),
        }),
    };
    let key = &after.encounter.encounter_key;
    write.save_manual_tracker(key, &tracker("z"))?;
    tx.execute(
        "UPDATE encounter_manual_trackers SET position=?1",
        [i64::MAX],
    )?;
    write.save_manual_tracker(key, &tracker("z"))?;
    assert_eq!(
        tx.query_row("SELECT position FROM encounter_manual_trackers", [], |r| {
            r.get::<_, i64>(0)
        })?,
        i64::MAX
    );
    write.save_manual_tracker(key, &tracker("a"))?;
    let rows = tx.prepare("SELECT tracker_key,position,typeof(position) FROM encounter_manual_trackers ORDER BY position")?.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?)))?.collect::<Result<Vec<_>,_>>()?;
    assert_eq!(
        rows,
        [
            ("z".into(), 1, "integer".into()),
            ("a".into(), 2, "integer".into())
        ]
    );
    Ok(())
}

#[test]
fn recovery_compacts_before_reinserting_the_preserved_last_member() -> LocalStateResult<()> {
    let store = fixture("exhausted-recovery")?;
    let mut db = store.connection()?;
    let tx = db.transaction()?;
    let write = EncountersWrite::from_connection(&tx, 1);
    let a = write.add_participant("test", creature("A", Some(10), 20))?;
    let b = write.add_participant("test", creature("B", Some(10), 20))?;
    let c = write.add_participant("test", creature("C", Some(10), 20))?;
    tx.execute(
        "UPDATE encounter_participants SET initiative=20 WHERE participant_key=?1",
        [&a.participant_key],
    )?;
    tx.execute(
        "UPDATE encounter_participants SET initiative_order=?1 WHERE participant_key=?2",
        params![i64::MAX - 1, c.participant_key],
    )?;
    let before = write.get("test")?.unwrap();
    let replacements =
        [a, b, c].map(|p| (p.participant_key.clone(), ParticipantGameplay::from(&p)));
    write.apply_recovery(ApplyEncounterRecovery {
        encounter_key: &before.encounter_key,
        expected_revision: before.revision,
        reset_encounter: true,
        end_turn: true,
        replacements: &replacements,
    })?;
    let after = write.get_with_participants("test")?.unwrap();
    assert_eq!(
        orders(&after),
        [
            ("B", Some(10), 1, 2),
            ("C", Some(10), 2, 2),
            ("A", Some(10), 3, 1)
        ]
    );
    Ok(())
}

#[test]
fn revision_exhaustion_rolls_back_the_entire_action() -> LocalStateResult<()> {
    let store = fixture("exhausted-revisions")?;
    let mut db = store.connection()?;
    let tx = db.transaction()?;
    let write = EncountersWrite::from_connection(&tx, 1);
    write.add_participant("test", creature("A", None, 20))?;
    tx.execute("UPDATE encounters SET revision=?1", [i64::MAX - 1])?;
    let before = write.get_with_participants("test")?.unwrap();
    assert!(matches!(
        write.add_participant("test", creature("B", None, 20)),
        Err(crate::LocalStateError::SavedRange("encounter revision"))
    ));
    assert_eq!(write.get_with_participants("test")?.unwrap(), before);
    tx.execute("UPDATE encounters SET revision=1", [])?;
    tx.execute(
        "UPDATE encounter_participants SET revision=?1",
        [i64::MAX - 1],
    )?;
    let before = write.get_with_participants("test")?.unwrap();
    let mut change = edit(&before.participants[0]);
    change.note = Some("Must not persist".into());
    assert!(matches!(
        write.update_participant(change),
        Err(crate::LocalStateError::SavedRange("encounter revision"))
    ));
    assert_eq!(write.get_with_participants("test")?.unwrap(), before);
    assert!(matches!(
        write.set_turn_state("test", None, i64::MAX),
        Err(crate::LocalStateError::SavedRange("round number"))
    ));
    assert_eq!(write.get_with_participants("test")?.unwrap(), before);
    Ok(())
}
