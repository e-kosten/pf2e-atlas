use super::*;
use rusqlite::params;

#[test]
fn restore_reserves_deleted_condition_ids_and_preserves_creation_baseline()
-> crate::LocalStateResult<()> {
    let source = fixture("export-condition-history")?;
    let participant = source
        .encounters()
        .add_participant("test", creature("Goblin", Some(12), 24))?;
    let live = source
        .encounters()
        .add_condition(event_condition(&participant.participant_key, "live"))?
        .condition_id;
    let deleted = source
        .encounters()
        .add_condition(event_condition(&participant.participant_key, "deleted"))?
        .condition_id;
    source
        .encounters()
        .remove_condition(&participant.participant_key, deleted)?;
    let source_db = source.connection()?;
    source_db.execute(
        "INSERT INTO encounter_condition_applications(encounter_id,participant_key,application_id,grant_slot,condition_id)
         SELECT id,?1,'deleted','slot',?2 FROM encounters WHERE slug='test'",
        params![participant.participant_key, deleted],
    )?;
    let mut document = EncountersRead::from_connection(&source_db, 1).export_document("test")?;
    let bytes = document.encode()?;
    let target = TestStore::temporary("import-condition-history")?;
    let mut db = target.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let imported = writer.import_document(EncounterDocument::read(bytes.as_slice())?, None)?;
    let restored = writer
        .get_with_participants(&imported.encounter_key)?
        .unwrap();
    let copy = &restored.participants[0];
    assert_ne!(copy.participant_key, participant.participant_key);
    assert_eq!(copy.current_hp, Some(24));
    let baseline = writer.participant_baseline(&copy.participant_key)?.unwrap();
    assert_eq!(baseline.current_hp, Some(24));
    assert!(baseline.conditions.is_empty());
    let (history, availability): (i64, String) = tx.query_row(
        "SELECT a.condition_id,r.availability FROM encounter_condition_applications a
         JOIN encounter_participants p USING(participant_key) JOIN record_identity r ON r.key=p.record_key",
        [], |row| Ok((row.get(0)?, row.get(1)?)))?;
    assert_eq!(availability, "unavailable");
    assert_eq!(copy.conditions.len(), 1);
    assert_ne!(copy.conditions[0].condition_id, history);
    let next = writer
        .add_condition(event_condition(&copy.participant_key, "later"))?
        .condition_id;
    assert!(next > history);
    tx.commit()?;
    assert_eq!(
        source
            .encounters()
            .get_with_participants("test")?
            .unwrap()
            .participants[0]
            .conditions[0]
            .condition_id,
        live
    );
    Ok(())
}

#[test]
fn import_failure_leaves_no_identity_or_encounter_and_can_be_retried() -> crate::LocalStateResult<()>
{
    let source = fixture("export-rollback")?;
    source
        .encounters()
        .add_participant("test", creature("Goblin", None, 24))?;
    let source_db = source.connection()?;
    let bytes = EncountersRead::from_connection(&source_db, 1)
        .export_document("test")?
        .encode()?;
    let target = TestStore::temporary("import-rollback")?;
    let mut db = target.connection()?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TRIGGER reject_baseline BEFORE INSERT ON encounter_participant_baselines
        BEGIN SELECT RAISE(ABORT, 'injected portability failure'); END;",
    )?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let error = writer
        .import_document(EncounterDocument::read(bytes.as_slice())?, None)
        .unwrap_err();
    assert!(
        error.to_string().contains("injected portability failure"),
        "{error}"
    );
    assert!(writer.list()?.is_empty());
    assert_eq!(
        tx.query_row("SELECT COUNT(*) FROM record_identity", [], |row| row
            .get::<_, i64>(0))?,
        0
    );
    tx.execute_batch("DROP TRIGGER reject_baseline;")?;
    writer.import_document(EncounterDocument::read(bytes.as_slice())?, None)?;
    tx.commit()?;
    assert!(target.encounters().get_with_participants("test")?.is_some());
    Ok(())
}

#[test]
fn rejects_out_of_range_order_before_creating_a_copy() -> crate::LocalStateResult<()> {
    let source = fixture("export-invalid-order")?;
    source
        .encounters()
        .add_participant("test", creature("Goblin", Some(10), 24))?;
    let mut db = source.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let bytes = writer.export_document("test")?.encode()?;
    let mut json: serde_json::Value = serde_json::from_slice(&bytes)?;
    json["snapshot"]["participants"][0]["initiative_order"] = i64::MAX.into();
    let malformed = serde_json::to_vec(&json)?;
    let error = EncounterDocument::read(malformed.as_slice()).unwrap_err();
    assert!(
        error.to_string().contains("invalid saved participant"),
        "{error}"
    );
    let direct: EncounterDocument = serde_json::from_slice(&malformed)?;
    let error = writer
        .import_document(direct, Some("copy".into()))
        .unwrap_err();
    assert!(
        error.to_string().contains("invalid saved participant"),
        "{error}"
    );
    assert_eq!(writer.list()?.len(), 1);
    Ok(())
}

#[test]
fn tagged_encounter_copy_uses_v5_and_untagged_export_keeps_the_v4_shape()
-> crate::LocalStateResult<()> {
    let source = fixture("export-tags")?;
    let mut db = source.connection()?;
    let tx = db.transaction()?;
    let owner = EncountersWrite::from_connection(&tx, 1);
    let old: serde_json::Value = serde_json::from_slice(&owner.export_document("test")?.encode()?)?;
    assert_eq!(old["version"], 4);
    assert!(old.get("tags").is_none());
    let original = owner.create(NewEncounter {
        slug: "tagged".into(),
        name: "Keep".into(),
        description: None,
        note: None,
        tags: vec!["Campaign".into(), "  Forest ".into()],
    })?;
    let bytes = owner.export_document(&original.encounter_key)?.encode()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(value["version"], 5);
    assert_eq!(value["tags"], serde_json::json!(["Campaign", "Forest"]));
    assert!(value["snapshot"]["encounter"].get("tags").is_none());
    let copy = owner.import_document(
        EncounterDocument::read(bytes.as_slice())?,
        Some("copy".into()),
    )?;
    assert_ne!(copy.encounter_key, original.encounter_key);
    assert_eq!(owner.tags(&copy.encounter_key)?, ["Campaign", "Forest"]);
    for (version, tags) in [
        (4, vec!["Campaign"]),
        (4, vec![]),
        (5, vec!["Campaign", "campaign"]),
        (5, vec![" "]),
        (5, vec![" space "]),
    ] {
        let mut bad = value.clone();
        bad["version"] = version.into();
        bad["tags"] = serde_json::json!(tags);
        assert!(
            EncounterDocument::read(serde_json::to_vec(&bad)?.as_slice()).is_err(),
            "v{version} tags={tags:?}"
        );
    }
    let mut missing_tags = old;
    missing_tags["version"] = 5.into();
    assert!(EncounterDocument::read(missing_tags.to_string().as_bytes()).is_err());
    Ok(())
}

#[test]
fn portability_inventory_covers_current_encounter_tables() -> crate::LocalStateResult<()> {
    let source = fixture("encounter-portability-schema")?;
    let db = source.connection()?;
    let mut query = db.prepare(
        "SELECT name FROM sqlite_schema WHERE type='table'
        AND (name='encounters' OR name GLOB 'encounter_*') ORDER BY name",
    )?;
    let names = query
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        names,
        [
            "encounter_ability_states",
            "encounter_adjustments",
            "encounter_boundary_claims",
            "encounter_command_receipts",
            "encounter_condition_applications",
            // A copied encounter has its own identity. Workspace recovery carries creation history.
            "encounter_creation_receipts",
            "encounter_expended_spells",
            "encounter_manual_trackers",
            "encounter_outgoing_turns",
            "encounter_participant_baselines",
            "encounter_participant_conditions",
            "encounter_participants",
            // The PC link is captured by whole-workspace recovery only.
            "encounter_pc_characters",
            "encounter_pending_consequences",
            "encounter_persistent_precedence",
            "encounter_spell_resources",
            "encounter_tags",
            "encounters",
        ],
        "review exchange coverage when a saved encounter table changes"
    );
    Ok(())
}

#[test]
fn copy_remaps_pending_decisions_and_preserves_source_bound_receipts() -> crate::LocalStateResult<()>
{
    let source = fixture("portable-pending")?;
    let actor = source
        .encounters()
        .add_participant("test", creature("Actor", Some(12), 24))?;
    let enemy = source
        .encounters()
        .add_participant("test", creature("Enemy", Some(10), 15))?;
    let snapshot = source.encounters().get_with_participants("test")?.unwrap();
    let key = &snapshot.encounter.encounter_key;
    let mut actor_change = ParticipantEventChange::preserving(&actor);
    actor_change.current_hp = Some(0);
    let pending = SavedPendingConsequence {
        consequence_key: "original:hp-lifecycle".into(),
        consequence: PendingConsequence::HpLifecycle {
            participant_key: actor.participant_key.clone(),
            before_hp: 24,
            after_hp: 0,
            damage_amount: 24,
            was_dying: 0,
            was_wounded: 0,
            was_doomed: 0,
            context: SavedHpEventContext {
                responsible_participant_key: Some(enemy.participant_key.clone()),
                ..Default::default()
            },
        },
    };
    let intent =
        serde_json::json!({"action":"persistent_damage","draft_intent_v1":"opaque-source-hash"});
    source.encounters().apply_condition_event(
        key,
        "original",
        &intent,
        snapshot.encounter.revision,
        PreparedConditionEvent {
            participant_changes: vec![actor_change],
            pending: vec![pending],
            ..Default::default()
        },
    )?;
    let mut db = source.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let bytes = writer.export_document(key)?.encode()?;
    let copy = writer.import_document(
        EncounterDocument::read(bytes.as_slice())?,
        Some("copy".into()),
    )?;
    let copy_key = &copy.encounter_key;
    let restored = writer.get_with_participants(copy_key)?.unwrap();
    let saved = writer.pending_condition_consequences(copy_key)?;
    let [decision] = saved.as_slice() else {
        panic!("expected pending HP decision")
    };
    let PendingConsequence::HpLifecycle {
        participant_key,
        context,
        ..
    } = &decision.consequence
    else {
        panic!("expected HP lifecycle");
    };
    assert_eq!(participant_key, &restored.participants[0].participant_key);
    assert_ne!(participant_key, &actor.participant_key);
    assert_eq!(
        context.responsible_participant_key.as_ref(),
        Some(&restored.participants[1].participant_key)
    );
    let recovered = writer
        .condition_event_receipt(copy_key, "original", &intent)?
        .unwrap();
    assert_eq!(recovered.encounter_key, *copy_key);
    assert_eq!(recovered.pending, saved);
    assert!(matches!(
        writer.condition_event_receipt(
            copy_key,
            "original",
            &serde_json::json!({"action":"different"})
        ),
        Err(crate::LocalStateError::InvalidRollRequest(_))
    ));
    assert_eq!(
        writer
            .participant_baseline(participant_key)?
            .unwrap()
            .current_hp,
        Some(24)
    );
    assert_eq!(restored.participants[0].current_hp, Some(0));
    tx.commit()?;
    Ok(())
}

#[test]
fn tracker_order_survives_updates_recovery_and_export_restore() -> crate::LocalStateResult<()> {
    let store = fixture("portable-tracker-order")?;
    let actor = store
        .encounters()
        .add_participant("test", creature("Actor", Some(12), 24))?;
    let mut db = store.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let encounter = writer.get("test")?.unwrap();
    let key = &encounter.encounter_key;
    let tracker = |key: &str, name: &str| ManualTracker {
        tracker_key: key.into(),
        name: name.into(),
        duration: ConditionDuration {
            amount: 2,
            unit: ConditionDurationUnit::Rounds,
            timing: Some(ConditionTiming {
                participant_key: actor.participant_key.clone(),
                event: ConditionTurnEvent::End,
            }),
            remaining_seconds: None,
        },
        progress: TrackerProgress::Rounds(2),
    };
    let save = |tracker_key: &str, value: Option<ManualTracker>| {
        writer.save_manual_tracker(
            key,
            &ManualTrackerChange {
                participant_key: actor.participant_key.clone(),
                tracker_key: tracker_key.into(),
                value,
            },
        )
    };
    let trackers = |key: &str| -> crate::LocalStateResult<Vec<String>> {
        Ok(writer.get_with_participants(key)?.unwrap().participants[0]
            .manual_trackers
            .iter()
            .map(|tracker| tracker.name.clone())
            .collect())
    };

    save("z", Some(tracker("z", "First")))?;
    save("a", Some(tracker("a", "Second")))?;
    let mut renamed = tracker("z", "Renamed");
    renamed.progress = TrackerProgress::Rounds(1);
    save("z", Some(renamed))?;
    assert_eq!(trackers(key)?, ["Renamed", "Second"]);
    save("z", None)?;
    save("z", Some(tracker("z", "Re-added")))?;
    assert_eq!(trackers(key)?, ["Second", "Re-added"]);

    let snapshot = writer.get_with_participants(key)?.unwrap();
    let mut gameplay = ParticipantGameplay::from(&snapshot.participants[0]);
    gameplay.manual_trackers.reverse();
    writer.apply_recovery(ApplyEncounterRecovery {
        encounter_key: key,
        expected_revision: snapshot.encounter.revision,
        reset_encounter: false,
        end_turn: false,
        replacements: &[(actor.participant_key.clone(), gameplay)],
    })?;
    assert_eq!(trackers(key)?, ["Re-added", "Second"]);

    let bytes = writer.export_document(key)?.encode()?;
    let copied = writer.import_document(
        EncounterDocument::read(bytes.as_slice())?,
        Some("tracker-order-copy".into()),
    )?;
    assert_eq!(trackers(&copied.encounter_key)?, ["Re-added", "Second"]);
    Ok(())
}

#[test]
fn record_additions_are_scoped_to_the_owner_and_canonical_key() -> crate::LocalStateResult<()> {
    let store = fixture("record-add-owner")?;
    let mut connection = store.connection()?;
    let tx = connection.transaction()?;
    let local = EncountersWrite::from_connection(&tx, 1);
    let foreign = EncountersWrite::from_connection(&tx, 2);
    let key = local.get("test")?.unwrap().encounter_key;
    let intent = serde_json::json!({"record_ref":"goblin"});
    local.save_record_addition_receipt(&key, "batch", &intent)?;
    assert!(local.record_addition_committed(&key, "batch", &intent)?);
    for wrong in [
        foreign.record_addition_committed(&key, "batch", &intent),
        local.record_addition_committed("test", "batch", &intent),
    ] {
        assert!(matches!(
            wrong,
            Err(crate::LocalStateError::EncounterNotFound(_))
        ));
    }
    assert!(matches!(
        foreign.save_record_addition_receipt(&key, "other", &intent),
        Err(crate::LocalStateError::EncounterNotFound(_))
    ));
    assert!(!local.record_addition_committed(&key, "other", &intent)?);
    Ok(())
}

#[test]
fn creation_receipts_remain_with_the_owner_after_copy_and_deletion() -> crate::LocalStateResult<()>
{
    let store = fixture("create-and-add-owner")?;
    let mut connection = store.connection()?;
    let tx = connection.transaction()?;
    let local = EncountersWrite::from_connection(&tx, 1);
    let foreign = EncountersWrite::from_connection(&tx, 2);
    let key = local.get("test")?.unwrap().encounter_key;
    let digest = "a".repeat(64);
    assert!(matches!(
        foreign.save_creation_receipt("same", &digest, &key),
        Err(crate::LocalStateError::EncounterNotFound(_))
    ));
    local.save_creation_receipt("same", &digest, &key)?;
    assert_eq!(foreign.creation_receipt("same", &digest)?, None);
    assert!(matches!(
        local.creation_receipt("same", &"b".repeat(64)),
        Err(crate::LocalStateError::RecordAdditionConflict)
    ));

    let exported = local.export_document(&key)?.encode()?;
    assert!(!String::from_utf8_lossy(&exported).contains(&digest));
    let copy = local.import_document(
        EncounterDocument::read(exported.as_slice())?,
        Some("copy".into()),
    )?;
    assert_ne!(key, copy.encounter_key);
    assert!(local.delete(&key)?.is_some());
    assert_eq!(local.creation_receipt("same", &digest)?, Some(key));
    Ok(())
}

#[test]
fn legacy_encounter_import_maps_each_saved_phase_and_exports_v4() -> crate::LocalStateResult<()> {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/encounter-v1.json"))?;
    let target = TestStore::temporary("legacy-archive-membership")?;
    let mut db = target.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    for version in [1, 2] {
        for phase in ["draft", "running", "complete", "archived"] {
            let mut old = fixture.clone();
            old["version"] = version.into();
            old["snapshot"]["encounter"]["status"] = phase.into();
            let imported = writer.import_document(
                EncounterDocument::read(old.to_string().as_bytes())?,
                Some(format!("copy-{version}-{phase}")),
            )?;
            assert_eq!(imported.archived, phase == "archived");
            assert_eq!((imported.revision, imported.round_number), (8, 3));
            let new: serde_json::Value = serde_json::from_slice(
                &writer.export_document(&imported.encounter_key)?.encode()?,
            )?;
            assert_eq!(new["version"], 4);
            let frozen = new.pointer("/outgoing/turn/snapshot/encounter").unwrap();
            assert_eq!(frozen["revision"], 6);
            for (root, archived) in [
                (&new["snapshot"]["encounter"], phase == "archived"),
                (frozen, false),
            ] {
                assert!(root.get("status").is_none());
                assert_eq!(root["archived"], archived, "v{version} {phase}");
            }
        }
    }
    Ok(())
}

#[test]
fn encounter_file_version_requires_matching_live_and_frozen_archive_fields() {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/encounter-v1.json")).unwrap();
    for path in ["/snapshot/encounter", "/outgoing/turn/snapshot/encounter"] {
        for replacement in [
            serde_json::json!({"status":"typo"}),
            serde_json::json!({"status":"draft","archived":false}),
            serde_json::json!({"archived":false}),
            serde_json::json!({}),
        ] {
            let mut value = document.clone();
            let root = value.pointer_mut(path).unwrap().as_object_mut().unwrap();
            root.remove("status");
            root.extend(replacement.as_object().unwrap().clone());
            assert!(
                EncounterDocument::read(value.to_string().as_bytes()).is_err(),
                "{path} {replacement}"
            );
        }
    }
    for version in [3, 4] {
        for upgraded in [
            None,
            Some("/snapshot/encounter"),
            Some("/outgoing/turn/snapshot/encounter"),
        ] {
            let mut value = document.clone();
            value["version"] = version.into();
            if let Some(path) = upgraded {
                let root = value.pointer_mut(path).unwrap().as_object_mut().unwrap();
                root.remove("status");
                root.insert("archived".into(), false.into());
            }
            let error = EncounterDocument::read(value.to_string().as_bytes()).unwrap_err();
            assert!(
                error.to_string().contains("archive membership"),
                "v{version} upgraded={upgraded:?} {error}"
            );
        }
    }
}

#[test]
fn encounter_fingerprints_cover_live_and_frozen_notes_and_reject_unrelated_records()
-> crate::LocalStateResult<()> {
    let mut historical = EncounterDocument::read(
        include_bytes!("../../tests/fixtures/encounter-v1.json").as_slice(),
    )?;
    let mut value: serde_json::Value = serde_json::from_slice(&historical.encode()?)?;
    let store = fixture("note-fingerprints")?;
    let participant = store
        .encounters()
        .add_participant("test", creature("Goblin", Some(12), 24))?;
    let mut row = serde_json::to_value(participant)?;
    row["note"] = "[In play](record:spells:live)".into();
    value["snapshot"]["participants"] = serde_json::json!([row]);
    row["note"] = "[Last turn](record:spells:frozen)".into();
    value["outgoing"]["turn"]["snapshot"]["participants"] = serde_json::json!([row]);
    value["outgoing"]["turn"]["snapshot"]["encounter"]["note"] =
        "[Hazard](record:hazards:trap)".into();
    let sources = serde_json::json!([
        {"record_key": "spells:live", "content_hash": "live"},
        {"record_key": "spells:frozen", "content_hash": "frozen"},
        {"record_key": "hazards:trap", "content_hash": "trap"}
    ]);
    value["version"] = 3.into();
    let participant_sources =
        serde_json::json!([{"record_key": "actors:goblinWarrior", "content_hash": "goblin"}]);
    value["record_sources"] = participant_sources.clone();
    let mut old = EncounterDocument::read(value.to_string().as_bytes())?;
    let reexport: serde_json::Value = serde_json::from_slice(&old.encode()?)?;
    assert_eq!(reexport["version"], 4);
    assert_eq!(reexport["record_sources"], participant_sources);

    value["record_sources"] = sources.clone();
    assert!(
        EncounterDocument::read(value.to_string().as_bytes()).is_err(),
        "v3 only supports participant fingerprints"
    );

    value["version"] = 4.into();
    let mut document = EncounterDocument::read(value.to_string().as_bytes())?;
    assert_eq!(
        serde_json::to_value(document.record_keys()?)?,
        serde_json::json!([
            "actors:goblinWarrior",
            "hazards:trap",
            "spells:frozen",
            "spells:live"
        ])
    );
    let encoded: serde_json::Value = serde_json::from_slice(&document.encode()?)?;
    assert_eq!(encoded["version"], 4);
    assert_eq!(encoded["record_sources"], sources);

    for (invalid_key, expected) in [
        ("spells:unrelated", "no matching encounter record"),
        ("spells:frozen", "duplicate reference fingerprint"),
    ] {
        value["record_sources"][0]["record_key"] = invalid_key.into();
        let error = EncounterDocument::read(value.to_string().as_bytes()).unwrap_err();
        assert!(
            error.to_string().contains(expected),
            "{invalid_key} {error}"
        );
    }
    Ok(())
}

#[test]
fn direct_document_encode_and_import_check_the_declared_membership_version()
-> crate::LocalStateResult<()> {
    let fixture = include_str!("../../tests/fixtures/encounter-v1.json");
    let target = TestStore::temporary("direct-document-membership")?;
    let mut db = target.connection()?;
    let tx = db.transaction()?;
    let writer = EncountersWrite::from_connection(&tx, 1);
    let mut invalid: serde_json::Value = serde_json::from_str(fixture)?;
    invalid["version"] = 3.into();
    let mut wrong: EncounterDocument = serde_json::from_value(invalid)?;
    assert!(wrong.encode().is_err());
    assert!(writer.import_document(wrong, None).is_err());
    assert!(writer.list()?.is_empty());

    let mut old: EncounterDocument = serde_json::from_str(fixture)?;
    let encoded: serde_json::Value = serde_json::from_slice(&old.encode()?)?;
    assert_eq!(encoded["version"], 4);
    assert_eq!(encoded["snapshot"]["encounter"]["archived"], true);
    let old: EncounterDocument = serde_json::from_str(fixture)?;
    let copy = writer.import_document(old, None)?;
    let copied_turn: String = tx.query_row(
        "SELECT payload_json FROM encounter_outgoing_turns t JOIN encounters e ON e.id=t.encounter_id WHERE e.encounter_key=?1",
        [&copy.encounter_key], |row| row.get(0),
    )?;
    let stored: serde_json::Value = serde_json::from_str(&copied_turn)?;
    let root = &stored["payload"]["snapshot"]["encounter"];
    assert_eq!(root["archived"], false);
    assert!(root.get("status").is_none());
    Ok(())
}
