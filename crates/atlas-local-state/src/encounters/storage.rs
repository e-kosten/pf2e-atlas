use atlas_domain::ReorderPlacement;
use rand::random;
use rusqlite::{Connection, OptionalExtension, params};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::model::{
    AddEncounterParticipant, AddEncounterParticipantCondition, ConditionDuration,
    ConditionDurationUnit, ConditionTiming, ConditionTurnEvent, Encounter, EncounterParticipant,
    EncounterParticipantCondition, EncounterWithParticipants, NewEncounter, ParticipantKind,
    ParticipantSide, ParticipantVariant, ReorderEncounterParticipant, UpdateEncounter,
    UpdateEncounterParticipant, UpdateEncounterParticipantCondition,
};
use crate::slug::validate_slug;
use crate::{LocalStateError, LocalStateResult};

pub(crate) fn insert_encounter(
    connection: &Connection,
    owner_id: i64,
    encounter: NewEncounter,
) -> LocalStateResult<String> {
    validate_slug(&encounter.slug)?;
    let slug = encounter.slug;
    let now = now_rfc3339()?;
    for _ in 0..5 {
        let encounter_key = new_encounter_key();
        let result = connection.execute(
            "INSERT INTO encounters (
                encounter_key, slug, name, description, note, archived,
                round_number, current_turn_participant_key, created_at, updated_at, owner_id
             )
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 1, NULL, ?6, ?6, ?7)",
            params![
                encounter_key,
                slug,
                encounter.name,
                encounter.description,
                encounter.note,
                now,
                owner_id,
            ],
        );
        match result {
            Ok(_) => {
                super::tags::insert(
                    connection,
                    connection.last_insert_rowid(),
                    &crate::normalize_saved_tags(encounter.tags),
                )?;
                return Ok(encounter_key);
            }
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                if slug_exists(connection, owner_id, &slug)? {
                    return Err(LocalStateError::EncounterAlreadyExists(slug));
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err(LocalStateError::EncounterKeyAllocationFailed)
}

pub(crate) fn list(connection: &Connection, owner_id: i64) -> LocalStateResult<Vec<Encounter>> {
    let mut statement = connection.prepare(
        "SELECT encounter_key, slug, name, description, note, archived, round_number,
                current_turn_participant_key, created_at, updated_at, revision, difficulty_party_level, difficulty_party_size, round_duration_seconds
         FROM encounters
         WHERE owner_id = ?1
         ORDER BY updated_at DESC, slug ASC",
    )?;
    let rows = statement.query_map([owner_id], encounter_from_row)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub(crate) fn list_with_participant_counts(
    connection: &Connection,
    owner_id: i64,
) -> LocalStateResult<Vec<super::EncounterWithParticipantCount>> {
    let mut statement = connection.prepare(
        "SELECT encounter.encounter_key, encounter.slug, encounter.name, encounter.description,
                encounter.note, encounter.archived, encounter.round_number,
                encounter.current_turn_participant_key, encounter.created_at, encounter.updated_at,
                encounter.revision, encounter.difficulty_party_level, encounter.difficulty_party_size, encounter.round_duration_seconds,
                COUNT(participant.id),
                MAX(CASE WHEN participant.participant_key = encounter.current_turn_participant_key
                         THEN participant.display_name END)
         FROM encounters encounter
         LEFT JOIN encounter_participants participant ON participant.encounter_id = encounter.id
         WHERE encounter.owner_id = ?1
         GROUP BY encounter.id
         ORDER BY encounter.updated_at DESC, encounter.slug ASC",
    )?;
    let mut tags = super::tags::for_directory(connection, owner_id)?;
    let rows = statement.query_map([owner_id], |row| {
        let encounter = encounter_from_row(row)?;
        Ok(super::EncounterWithParticipantCount {
            tags: tags.remove(&encounter.encounter_key).unwrap_or_default(),
            encounter,
            participant_count: row.get(14)?,
            current_turn_participant_name: row.get(15)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub(crate) fn get(
    connection: &Connection,
    owner_id: i64,
    encounter_ref: &str,
) -> LocalStateResult<Option<Encounter>> {
    connection
        .query_row(
            "SELECT encounter_key, slug, name, description, note, archived, round_number,
                    current_turn_participant_key, created_at, updated_at, revision, difficulty_party_level, difficulty_party_size, round_duration_seconds
             FROM encounters
             WHERE owner_id = ?2 AND (encounter_key = ?1 OR slug = ?1)",
            params![encounter_ref, owner_id],
            encounter_from_row,
        )
        .optional()
        .map_err(Into::into)
}

pub(crate) fn get_with_participants(
    connection: &Connection,
    owner_id: i64,
    encounter_ref: &str,
) -> LocalStateResult<Option<EncounterWithParticipants>> {
    let Some(encounter) = get(connection, owner_id, encounter_ref)? else {
        return Ok(None);
    };
    let participants = participants(connection, owner_id, &encounter.encounter_key)?;
    Ok(Some(EncounterWithParticipants {
        encounter,
        participants,
    }))
}

pub(crate) fn update_encounter(
    connection: &Connection,
    owner_id: i64,
    encounter: UpdateEncounter,
) -> LocalStateResult<bool> {
    validate_slug(&encounter.slug)?;
    if encounter
        .round_duration_seconds
        .is_some_and(|v| !(1..=86400).contains(&v))
    {
        return Err(LocalStateError::InvalidRollRequest(
            "Round duration must be between 1 and 86400 seconds",
        ));
    }
    let now = now_rfc3339()?;
    let result = connection.query_row(
        "UPDATE encounters
         SET slug = ?1, name = ?2, description = ?3, note = ?4, archived = ?5, updated_at = ?6, revision = revision + 1,round_duration_seconds=COALESCE(?8,round_duration_seconds)
         WHERE encounter_key = ?7 AND owner_id = ?9 RETURNING id",
        params![
            encounter.slug,
            encounter.name,
            encounter.description,
            encounter.note,
            encounter.archived,
            now,
            encounter.encounter_key,
            encounter.round_duration_seconds,
            owner_id,
        ],
        |row| row.get::<_, i64>(0),
    ).optional();
    match result {
        Ok(Some(id)) => {
            if let Some(tags) = encounter.tags {
                connection.execute("DELETE FROM encounter_tags WHERE encounter_id=?1", [id])?;
                super::tags::insert(connection, id, &crate::normalize_saved_tags(tags))?;
            }
            Ok(true)
        }
        Ok(None) => Ok(false),
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err(LocalStateError::EncounterAlreadyExists(encounter.slug))
        }
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn delete(
    connection: &Connection,
    owner_id: i64,
    encounter_key: &str,
) -> LocalStateResult<Option<String>> {
    Ok(connection
        .query_row(
            "DELETE FROM encounters WHERE owner_id = ?2 AND encounter_key = ?1 RETURNING slug",
            params![encounter_key, owner_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Pristine source-derived rows may complete initialization without becoming edited state.
pub(super) fn initialize_participant_hp(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
    current_hp: Option<i64>,
) -> LocalStateResult<()> {
    let changed = connection.execute(
        "UPDATE encounter_participants SET current_hp=?2 WHERE participant_key=?1 AND revision=0 AND hp_origin='derived_pristine' AND current_hp IS max_hp
         AND EXISTS (
             SELECT 1 FROM encounters
             WHERE id = encounter_participants.encounter_id AND owner_id = ?3
         )",
        params![participant_key, current_hp, owner_id],
    )?;
    if changed != 1 {
        return Err(LocalStateError::InvalidRollRequest(
            "participant is no longer pristine for initialization",
        ));
    }
    super::recovery::capture_baseline(connection, owner_id, participant_key)
}

pub(crate) fn add_participant(
    connection: &Connection,
    owner_id: i64,
    encounter_ref: &str,
    participant: AddEncounterParticipant,
) -> LocalStateResult<String> {
    let Some(encounter_id) = encounter_id(connection, owner_id, encounter_ref)? else {
        return Err(LocalStateError::EncounterNotFound(
            encounter_ref.to_string(),
        ));
    };
    let now = now_rfc3339()?;
    if let Some(key) = &participant.record_key {
        crate::references::retain(
            connection,
            &key.to_string(),
            participant
                .record_title_snapshot
                .as_deref()
                .unwrap_or(&participant.display_name),
        )?;
    }
    let position = next_position(connection, encounter_id)?;
    let initiative_order = next_initiative_order(connection, encounter_id, participant.initiative)?;
    for _ in 0..5 {
        let participant_key = new_participant_key();
        let result = connection.execute(
            "INSERT INTO encounter_participants (
                encounter_id, participant_key, record_key, participant_kind, participant_variant, position,
                display_name, record_title_snapshot, record_kind_snapshot, side,
                initiative, initiative_order, max_hp, current_hp, temporary_hp,
                defeated, hidden, note, created_at, updated_at, hp_origin, variant_origin, track_dying, level_override
             )
             VALUES (?1, ?2, ?3, ?4, ?19, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, 0, ?15, ?16, ?16, ?17, ?18, ?20, ?21)",
            params![
                encounter_id,
                participant_key,
                participant.record_key.as_ref().map(|key| key.to_string()),
                participant.participant_kind.as_str(),
                position,
                participant.display_name,
                participant.record_title_snapshot,
                participant.record_kind_snapshot,
                participant.side.as_str(),
                participant.initiative,
                initiative_order,
                participant.max_hp,
                participant.current_hp,
                participant.temporary_hp,
                participant.note,
                now,
                participant.hp_origin.as_str(),
                participant.variant_origin.as_str(),
                participant.participant_variant.as_str(),
                participant.participant_kind == ParticipantKind::Pc,
                participant.level_override,
            ],
        );
        match result {
            Ok(_) => {
                let id = connection.last_insert_rowid();
                for resource in &participant.spell_resources {
                    connection.execute("INSERT INTO encounter_spell_resources(participant_id,resource_key,capacity,remaining,undo_remaining) VALUES(?1,?2,?3,?3,NULL)", params![id, resource.key, resource.capacity])?;
                }
                super::recovery::capture_baseline(connection, owner_id, &participant_key)?;
                touch_encounter(connection, encounter_id)?;
                return Ok(participant_key);
            }
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == rusqlite::ErrorCode::ConstraintViolation => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(LocalStateError::ParticipantKeyAllocationFailed)
}

pub(crate) fn update_participant(
    connection: &Connection,
    owner_id: i64,
    participant: UpdateEncounterParticipant,
) -> LocalStateResult<bool> {
    let Some((encounter_id, old_initiative)) =
        participant_owner_and_initiative(connection, owner_id, &participant.participant_key)?
    else {
        return Ok(false);
    };
    let actual_revision: i64 = connection.query_row(
        "SELECT revision FROM encounter_participants WHERE participant_key = ?1",
        [&participant.participant_key],
        |row| row.get(0),
    )?;
    if actual_revision != participant.expected_revision {
        return Err(LocalStateError::StaleParticipantRevision {
            participant_key: participant.participant_key,
            expected_revision: participant.expected_revision,
            actual_revision,
        });
    }
    let initiative_order = if old_initiative == participant.initiative {
        current_initiative_order(connection, &participant.participant_key)?
    } else {
        next_initiative_order(connection, encounter_id, participant.initiative)?
    };
    let now = now_rfc3339()?;
    let updated = connection.execute(
        "UPDATE encounter_participants
         SET display_name = ?1, side = ?2, participant_variant = ?3,
             initiative = ?4, initiative_order = ?5, max_hp = ?6, current_hp = ?7,
             temporary_hp = ?8, defeated = ?9, hidden = ?10, note = ?11, updated_at = ?12, hp_origin = ?14, variant_origin = ?15,
             hazard_disabled = ?17, revision = revision + 1
         WHERE participant_key = ?13 AND revision = ?16",
        params![
            participant.display_name,
            participant.side.as_str(),
            participant.participant_variant.as_str(),
            participant.initiative,
            initiative_order,
            participant.max_hp,
            participant.current_hp,
            participant.temporary_hp,
            participant.defeated,
            participant.hidden,
            participant.note,
            now,
            participant.participant_key,
            participant.hp_origin.as_str(),
            participant.variant_origin.as_str(),
            participant.expected_revision,
            participant.hazard_disabled,
        ],
    )?;
    if updated > 0 {
        compact_initiative_order(connection, encounter_id, old_initiative)?;
        compact_initiative_order(connection, encounter_id, participant.initiative)?;
        touch_encounter(connection, encounter_id)?;
    }
    Ok(updated > 0)
}

pub(crate) fn reorder_participant(
    connection: &Connection,
    owner_id: i64,
    reorder: ReorderEncounterParticipant,
) -> LocalStateResult<bool> {
    let Some((encounter_id, old_initiative)) =
        participant_owner_and_initiative(connection, owner_id, &reorder.participant_key)?
    else {
        return Ok(false);
    };
    let Some((target_encounter_id, target_initiative)) =
        participant_owner_and_initiative(connection, owner_id, &reorder.target_participant_key)?
    else {
        return Err(LocalStateError::ParticipantNotFound(
            reorder.target_participant_key,
        ));
    };
    if encounter_id != target_encounter_id {
        return Err(LocalStateError::ParticipantNotFound(
            reorder.target_participant_key,
        ));
    }
    if reorder.participant_key == reorder.target_participant_key {
        return Ok(true);
    }

    if target_initiative.is_none()
        && participant(connection, owner_id, &reorder.participant_key)?
            .is_some_and(|row| row.participant_kind == ParticipantKind::InitiativeEntry)
    {
        return Err(LocalStateError::InvalidRollRequest(
            "Custom turns require an initiative value",
        ));
    }

    let mut keys = if target_initiative.is_some() {
        participant_keys_for_initiative(connection, encounter_id, target_initiative)?
    } else {
        participant_keys_for_unset_initiative(connection, encounter_id)?
    };
    keys.retain(|key| key != &reorder.participant_key);
    let Some(target_index) = keys
        .iter()
        .position(|key| key == &reorder.target_participant_key)
    else {
        return Err(LocalStateError::ParticipantNotFound(
            reorder.target_participant_key,
        ));
    };
    let insert_index = match reorder.placement {
        ReorderPlacement::Before => target_index,
        ReorderPlacement::After => target_index + 1,
    };
    keys.insert(insert_index, reorder.participant_key.clone());
    connection.execute(
        "UPDATE encounter_participants SET initiative_order = ?1 WHERE participant_key = ?2",
        params![9_999_999_i64, reorder.participant_key],
    )?;
    connection.execute(
        "UPDATE encounter_participants SET initiative = ?1, revision = revision + 1, updated_at = ?3 WHERE participant_key = ?2",
        params![target_initiative, reorder.participant_key, now_rfc3339()?],
    )?;
    write_initiative_order(connection, &keys)?;
    if old_initiative != target_initiative {
        compact_initiative_order(connection, encounter_id, old_initiative)?;
    }
    touch_encounter(connection, encounter_id)?;
    Ok(true)
}

pub(crate) fn remove_participant(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
) -> LocalStateResult<bool> {
    let Some((encounter_id, initiative)) =
        participant_owner_and_initiative(connection, owner_id, participant_key)?
    else {
        return Ok(false);
    };
    connection.execute(
        "UPDATE encounters SET current_turn_participant_key=NULL WHERE id=?1 AND current_turn_participant_key=?2",
        params![encounter_id, participant_key],
    )?;
    let removed = connection.execute(
        "DELETE FROM encounter_participants WHERE participant_key = ?1",
        params![participant_key],
    )?;
    if removed > 0 {
        compact_positions(connection, encounter_id)?;
        compact_initiative_order(connection, encounter_id, initiative)?;
        touch_encounter(connection, encounter_id)?;
    }
    Ok(removed > 0)
}

pub(crate) fn add_condition(
    connection: &Connection,
    owner_id: i64,
    condition: AddEncounterParticipantCondition,
) -> LocalStateResult<i64> {
    let Some((participant_id, encounter_id)) =
        participant_and_encounter_id(connection, owner_id, &condition.participant_key)?
    else {
        return Err(LocalStateError::ParticipantNotFound(
            condition.participant_key,
        ));
    };
    let initiative_entry: bool = connection.query_row(
        "SELECT participant_kind = 'initiative_entry' FROM encounter_participants WHERE id=?1",
        [participant_id],
        |row| row.get(0),
    )?;
    if initiative_entry {
        return Err(LocalStateError::InvalidRollRequest(
            "Custom turns do not have conditions",
        ));
    }
    if let Some(source_participant_key) = &condition.source_participant_key
        && participant_encounter_id(connection, owner_id, source_participant_key)?
            != Some(encounter_id)
    {
        return Err(LocalStateError::ParticipantNotFound(
            source_participant_key.clone(),
        ));
    }
    validate_scope_members(connection, owner_id, encounter_id, &condition.scope)?;
    let now = now_rfc3339()?;
    connection.execute(
        "INSERT INTO encounter_participant_conditions (
            participant_id, condition_key, name, value, source_participant_key,
            duration_amount, duration_unit, duration_anchor_key, duration_event, note, scope_json, extra_action_json, immunity_override, created_at, updated_at, parameters_json, origin_json, duration_remaining_seconds
         )
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15, ?16, ?17)",
        params![
            participant_id,
            condition.condition_key,
            condition.name,
            condition.value,
            condition.source_participant_key,
            condition.duration.as_ref().map(|d| d.amount),
            condition.duration.as_ref().map(|d| d.unit.as_str()),
            condition.duration.as_ref().and_then(|d| d.timing.as_ref()).map(|t| t.participant_key.as_str()),
            condition.duration.as_ref().and_then(|d| d.timing.as_ref()).map(|t| t.event.as_str()),
            condition.note,
            serde_json::to_string(&condition.scope)?,
            serde_json::to_string(&condition.extra_action)?,
            condition.immunity_override,
            now,
            serde_json::to_string(&condition.parameters)?,
            condition.origin.as_ref().map(serde_json::to_string).transpose()?,
            condition.duration.as_ref().and_then(|d|d.remaining_seconds),
        ],
    )?;
    let condition_id = connection.last_insert_rowid();
    touch_encounter(connection, encounter_id)?;
    Ok(condition_id)
}

pub(crate) fn update_condition(
    connection: &Connection,
    owner_id: i64,
    condition: UpdateEncounterParticipantCondition,
) -> LocalStateResult<bool> {
    let Some((participant_id, encounter_id)) = condition_owner(
        connection,
        owner_id,
        &condition.participant_key,
        condition.condition_id,
    )?
    else {
        return Ok(false);
    };
    let (encounter_key, actual_revision): (String, i64) = connection.query_row(
        "SELECT encounter_key,revision FROM encounters WHERE id=?1",
        [encounter_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if condition.expected_encounter_revision != actual_revision {
        return Err(LocalStateError::StaleEncounterRevision {
            encounter_key,
            expected_revision: condition.expected_encounter_revision,
            actual_revision,
        });
    }
    if let Some(source_participant_key) = &condition.source_participant_key
        && participant_encounter_id(connection, owner_id, source_participant_key)?
            != Some(encounter_id)
    {
        return Err(LocalStateError::ParticipantNotFound(
            source_participant_key.clone(),
        ));
    }
    validate_scope_members(connection, owner_id, encounter_id, &condition.scope)?;
    let now = now_rfc3339()?;
    let updated = connection.execute(
        "UPDATE encounter_participant_conditions
         SET condition_key = ?1, name = ?2, value = ?3, source_participant_key = ?4,
             duration_amount = ?5, duration_unit = ?6, duration_anchor_key = ?7, duration_event = ?8, note = ?9, scope_json = ?10, extra_action_json = ?11, immunity_override = ?12, updated_at = ?13, parameters_json = ?16, origin_json = ?17, duration_remaining_seconds = ?18
         WHERE id = ?14 AND participant_id = ?15",
        params![
            condition.condition_key,
            condition.name,
            condition.value,
            condition.source_participant_key,
            condition.duration.as_ref().map(|d| d.amount),
            condition.duration.as_ref().map(|d| d.unit.as_str()),
            condition.duration.as_ref().and_then(|d| d.timing.as_ref()).map(|t| t.participant_key.as_str()),
            condition.duration.as_ref().and_then(|d| d.timing.as_ref()).map(|t| t.event.as_str()),
            condition.note,
            serde_json::to_string(&condition.scope)?,
            serde_json::to_string(&condition.extra_action)?,
            condition.immunity_override,
            now,
            condition.condition_id,
            participant_id,
            serde_json::to_string(&condition.parameters)?,
            condition.origin.as_ref().map(serde_json::to_string).transpose()?,
            condition.duration.as_ref().and_then(|d|d.remaining_seconds),
        ],
    )?;
    if updated > 0 {
        touch_encounter(connection, encounter_id)?;
    }
    Ok(updated > 0)
}

pub(crate) fn remove_condition(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
    condition_id: i64,
) -> LocalStateResult<bool> {
    let Some((participant_id, encounter_id)) =
        condition_owner(connection, owner_id, participant_key, condition_id)?
    else {
        return Ok(false);
    };
    let removed = connection.execute(
        "DELETE FROM encounter_participant_conditions WHERE id = ?1 AND participant_id = ?2",
        params![condition_id, participant_id],
    )?;
    if removed > 0 {
        touch_encounter(connection, encounter_id)?;
    }
    Ok(removed > 0)
}

pub(crate) fn set_turn_state(
    connection: &Connection,
    owner_id: i64,
    encounter_ref: &str,
    participant_key: Option<&str>,
    round_number: Option<i64>,
) -> LocalStateResult<bool> {
    let Some(encounter_id) = encounter_id(connection, owner_id, encounter_ref)? else {
        return Err(LocalStateError::EncounterNotFound(
            encounter_ref.to_string(),
        ));
    };
    if let Some(participant_key) = participant_key
        && participant_encounter_id(connection, owner_id, participant_key)? != Some(encounter_id)
    {
        return Err(LocalStateError::ParticipantNotFound(
            participant_key.to_string(),
        ));
    }
    let now = now_rfc3339()?;
    connection.execute(
        "UPDATE encounters
         SET current_turn_participant_key = ?1, round_number = COALESCE(?2, round_number),
             updated_at = ?3, revision = revision + 1
         WHERE id = ?4",
        params![
            participant_key,
            round_number.map(|round| round.max(1)),
            now,
            encounter_id
        ],
    )?;
    Ok(true)
}

pub(super) fn participants(
    connection: &Connection,
    owner_id: i64,
    encounter_key: &str,
) -> LocalStateResult<Vec<EncounterParticipant>> {
    participants_at_schema(connection, owner_id, encounter_key, true)
}

pub(super) fn participants_at_schema(
    connection: &Connection,
    owner_id: i64,
    encounter_key: &str,
    has_adjustments: bool,
) -> LocalStateResult<Vec<EncounterParticipant>> {
    let mut statement = connection.prepare(
        "SELECT participant.participant_key, participant.record_key, participant.participant_kind,
                participant.participant_variant, participant.position, participant.display_name,
                participant.record_title_snapshot, participant.record_kind_snapshot, participant.side, participant.initiative,
                participant.initiative_order, participant.max_hp, participant.current_hp,
                participant.temporary_hp, participant.defeated, participant.hidden,
                participant.note, participant.created_at, participant.updated_at, participant.hp_origin, participant.variant_origin, participant.revision, participant.hazard_disabled, participant.track_dying, participant.mortality, participant.level_override, participant.base_death_threshold, participant.turn_resources_json
         FROM encounter_participants participant
         JOIN encounters encounter ON encounter.id = participant.encounter_id
         WHERE encounter.encounter_key = ?1 AND encounter.owner_id = ?2
         ORDER BY
           participant.initiative IS NULL ASC,
           participant.initiative DESC,
           participant.initiative_order ASC,
           participant.position ASC",
    )?;
    let rows = statement.query_map(params![encounter_key, owner_id], participant_from_row)?;
    let mut participants = rows.collect::<Result<Vec<_>, _>>()?;
    if participants.is_empty() {
        return Ok(participants);
    }
    let mut abilities =
        super::ability_state::read_for_encounter(connection, owner_id, encounter_key)?;
    let mut conditions = conditions_for_encounter(connection, owner_id, encounter_key)?;
    let mut precedence =
        super::persistent_precedence::read_for_encounter(connection, owner_id, encounter_key)?;
    let mut expended =
        super::spell_resources::read_expended_for_encounter(connection, owner_id, encounter_key)?;
    let mut resources =
        super::spell_resources::read_for_encounter(connection, owner_id, encounter_key)?;
    let mut trackers =
        super::manual_trackers::read_for_encounter(connection, owner_id, encounter_key)?;
    let mut adjustments = if has_adjustments {
        super::adjustments::read_for_encounter(connection, owner_id, encounter_key)?
    } else {
        Default::default()
    };
    for participant in &mut participants {
        let key = &participant.participant_key;
        participant.adjustments = adjustments.remove(key).unwrap_or_default();
        participant.manual_trackers = trackers.remove(key).unwrap_or_default();
        participant.ability_states = abilities.remove(key).unwrap_or_default();
        participant.conditions = conditions.remove(key).unwrap_or_default();
        participant.persistent_precedence = precedence.remove(key).unwrap_or_default();
        participant.expended_spells = expended.remove(key).unwrap_or_default();
        participant.spell_resources = resources.remove(key).unwrap_or_default();
    }
    Ok(participants)
}

fn stored_enum_error(index: usize, error: LocalStateError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(error))
}

pub(super) fn encounter_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Encounter> {
    let archived = match row.get::<_, i64>(5)? {
        0 => false,
        1 => true,
        value => {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                5,
                rusqlite::types::Type::Integer,
                Box::new(LocalStateError::UnsupportedMetadata {
                    key: "archived",
                    value: value.to_string(),
                }),
            ));
        }
    };
    Ok(Encounter {
        difficulty_reference: super::EncounterDifficultyReference {
            party_level: row.get(11)?,
            party_size: row.get(12)?,
        },
        round_duration_seconds: row.get(13)?,
        revision: row.get(10)?,
        encounter_key: row.get(0)?,
        slug: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        note: row.get(4)?,
        archived,
        round_number: row.get(6)?,
        current_turn_participant_key: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn participant_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EncounterParticipant> {
    let participant_kind: String = row.get(2)?;
    let participant_variant: String = row.get(3)?;
    let side: String = row.get(8)?;
    let turn_resources = row
        .get::<_, Option<String>>(27)?
        .map(|json| {
            super::receipt_codec::decode(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    27,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    Ok(EncounterParticipant {
        turn_resources,
        manual_trackers: Vec::new(),
        adjustments: Vec::new(),
        persistent_precedence: Vec::new(),
        track_dying: row.get(23)?,
        level_override: row.get(25)?,
        base_death_threshold: row.get(26)?,
        mortality: match row.get::<_, String>(24)?.as_str() {
            "alive" => super::MortalityState::Alive,
            "dead" => super::MortalityState::Dead,
            _ => return Err(rusqlite::Error::InvalidQuery),
        },
        spell_resources: Vec::new(),
        expended_spells: Vec::new(),
        revision: row.get(21)?,
        participant_key: row.get(0)?,
        record_key: row.get(1)?,
        participant_kind: ParticipantKind::from_str(&participant_kind)
            .map_err(|error| stored_enum_error(2, error))?,
        participant_variant: ParticipantVariant::from_str(&participant_variant)
            .map_err(|error| stored_enum_error(3, error))?,
        position: row.get(4)?,
        display_name: row.get(5)?,
        record_title_snapshot: row.get(6)?,
        record_kind_snapshot: row.get(7)?,
        side: ParticipantSide::from_str(&side).map_err(|error| stored_enum_error(8, error))?,
        initiative: row.get(9)?,
        initiative_order: row.get(10)?,
        max_hp: row.get(11)?,
        current_hp: row.get(12)?,
        temporary_hp: row.get(13)?,
        defeated: row.get(14)?,
        hazard_disabled: row.get(22)?,
        hidden: row.get(15)?,
        note: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
        hp_origin: crate::ParticipantHpOrigin::from_str(&row.get::<_, String>(19)?)
            .map_err(|error| stored_enum_error(19, error))?,
        variant_origin: crate::ParticipantVariantOrigin::from_str(&row.get::<_, String>(20)?)
            .map_err(|error| stored_enum_error(20, error))?,
        ability_states: vec![],
        conditions: Vec::new(),
    })
}

pub(crate) fn participant(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
) -> LocalStateResult<Option<EncounterParticipant>> {
    let mut statement = connection.prepare(
        "SELECT participant.participant_key, participant.record_key, participant.participant_kind,
                participant.participant_variant, participant.position, participant.display_name,
                participant.record_title_snapshot, participant.record_kind_snapshot, participant.side, participant.initiative,
                participant.initiative_order, participant.max_hp, participant.current_hp,
                participant.temporary_hp, participant.defeated, participant.hidden,
                participant.note, participant.created_at, participant.updated_at, participant.hp_origin, participant.variant_origin, participant.revision, participant.hazard_disabled, participant.track_dying, participant.mortality, participant.level_override, participant.base_death_threshold, participant.turn_resources_json
         FROM encounter_participants participant
         JOIN encounters encounter ON encounter.id = participant.encounter_id
         WHERE participant.participant_key = ?1 AND encounter.owner_id = ?2",
    )?;
    let Some(mut participant) = statement
        .query_row(params![participant_key, owner_id], participant_from_row)
        .optional()?
    else {
        return Ok(None);
    };
    participant.adjustments = super::adjustments::read(connection, owner_id, participant_key)?;
    participant.manual_trackers =
        super::manual_trackers::read(connection, owner_id, participant_key)?;
    participant.ability_states = super::ability_state::read(connection, owner_id, participant_key)?;
    participant.conditions = participant_conditions(connection, participant_key)?;
    participant.expended_spells =
        super::spell_resources::read_expended(connection, owner_id, participant_key)?;
    participant.spell_resources =
        super::spell_resources::read(connection, owner_id, participant_key)?;
    participant.persistent_precedence =
        super::persistent_precedence::read(connection, owner_id, participant_key)?;
    Ok(Some(participant))
}

fn participant_conditions(
    connection: &Connection,
    participant_key: &str,
) -> LocalStateResult<Vec<EncounterParticipantCondition>> {
    let mut statement = connection.prepare(
        "SELECT condition.id, condition.condition_key, condition.name, condition.value,
                condition.source_participant_key, condition.duration_amount, condition.duration_unit, condition.duration_anchor_key, condition.duration_event, condition.note,
                condition.scope_json, condition.extra_action_json, condition.immunity_override, condition.created_at, condition.updated_at, condition.parameters_json, condition.origin_json, condition.duration_remaining_seconds
         FROM encounter_participant_conditions condition
         JOIN encounter_participants participant ON participant.id = condition.participant_id
         WHERE participant.participant_key = ?1
         ORDER BY condition.created_at ASC, condition.id ASC",
    )?;
    let rows = statement.query_map(params![participant_key], condition_from_row)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn conditions_for_encounter(
    connection: &Connection,
    owner_id: i64,
    encounter: &str,
) -> LocalStateResult<std::collections::BTreeMap<String, Vec<EncounterParticipantCondition>>> {
    let mut statement = connection.prepare("SELECT c.id,c.condition_key,c.name,c.value,c.source_participant_key,c.duration_amount,c.duration_unit,c.duration_anchor_key,c.duration_event,c.note,c.scope_json,c.extra_action_json,c.immunity_override,c.created_at,c.updated_at,c.parameters_json,c.origin_json,c.duration_remaining_seconds,p.participant_key FROM encounter_participants p JOIN encounter_participant_conditions c ON c.participant_id=p.id WHERE p.encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?2) ORDER BY p.participant_key,c.created_at,c.id")?;
    let rows = statement.query_map(params![encounter, owner_id], |row| {
        Ok((row.get::<_, String>(18)?, condition_from_row(row)?))
    })?;
    let mut grouped =
        std::collections::BTreeMap::<String, Vec<EncounterParticipantCondition>>::new();
    for row in rows {
        let (key, condition) = row?;
        grouped.entry(key).or_default().push(condition);
    }
    Ok(grouped)
}

fn decode_context<T: serde::de::DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn condition_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EncounterParticipantCondition> {
    Ok(EncounterParticipantCondition {
        condition_id: row.get(0)?,
        condition_key: row.get(1)?,
        name: row.get(2)?,
        value: row.get(3)?,
        source_participant_key: row.get(4)?,
        duration: match row.get::<_, Option<i64>>(5)? {
            None => None,
            Some(amount) => Some(ConditionDuration {
                remaining_seconds: row.get(17)?,
                amount,
                unit: match row.get::<_, String>(6)?.as_str() {
                    "rounds" => ConditionDurationUnit::Rounds,
                    "minutes" => ConditionDurationUnit::Minutes,
                    "hours" => ConditionDurationUnit::Hours,
                    "days" => ConditionDurationUnit::Days,
                    _ => return Err(rusqlite::Error::InvalidQuery),
                },
                timing: match row.get::<_, Option<String>>(7)? {
                    None => None,
                    Some(participant_key) => Some(ConditionTiming {
                        participant_key,
                        event: match row.get::<_, String>(8)?.as_str() {
                            "start" => ConditionTurnEvent::Start,
                            "end" => ConditionTurnEvent::End,
                            _ => return Err(rusqlite::Error::InvalidQuery),
                        },
                    }),
                },
            }),
        },
        note: row.get(9)?,
        scope: decode_context(row, 10)?,
        extra_action: decode_context(row, 11)?,
        immunity_override: row.get(12)?,
        parameters: decode_context(row, 15)?,
        origin: row
            .get::<_, Option<String>>(16)?
            .map(|text| {
                serde_json::from_str(&text).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        16,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })
            })
            .transpose()?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub(crate) fn condition(
    connection: &Connection,
    owner_id: i64,
    condition_id: i64,
) -> LocalStateResult<Option<EncounterParticipantCondition>> {
    connection
        .query_row(
            "SELECT id, condition_key, name, value, source_participant_key,
                duration_amount, duration_unit, duration_anchor_key, duration_event, note, scope_json, extra_action_json, immunity_override, created_at, updated_at, parameters_json, origin_json, duration_remaining_seconds
         FROM encounter_participant_conditions
         WHERE id = ?1 AND EXISTS (
             SELECT 1 FROM encounter_participants participant
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE participant.id = encounter_participant_conditions.participant_id
               AND encounter.owner_id = ?2
         )",
            params![condition_id, owner_id],
            condition_from_row,
        )
        .optional()
        .map_err(Into::into)
}

pub(super) fn encounter_id(
    connection: &Connection,
    owner_id: i64,
    encounter_ref: &str,
) -> rusqlite::Result<Option<i64>> {
    connection
        .query_row(
            "SELECT id FROM encounters WHERE owner_id = ?2 AND (encounter_key = ?1 OR slug = ?1)",
            params![encounter_ref, owner_id],
            |row| row.get(0),
        )
        .optional()
}

fn participant_encounter_id(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
) -> rusqlite::Result<Option<i64>> {
    connection
        .query_row(
            "SELECT participant.encounter_id FROM encounter_participants participant
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE participant.participant_key = ?1 AND encounter.owner_id = ?2",
            params![participant_key, owner_id],
            |row| row.get(0),
        )
        .optional()
}

fn participant_and_encounter_id(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
) -> rusqlite::Result<Option<(i64, i64)>> {
    connection
        .query_row(
            "SELECT participant.id, participant.encounter_id
             FROM encounter_participants participant
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE participant.participant_key = ?1 AND encounter.owner_id = ?2",
            params![participant_key, owner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

fn condition_owner(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
    condition_id: i64,
) -> rusqlite::Result<Option<(i64, i64)>> {
    connection
        .query_row(
            "SELECT condition.participant_id, participant.encounter_id
             FROM encounter_participant_conditions condition
             JOIN encounter_participants participant ON participant.id = condition.participant_id
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE condition.id = ?1 AND participant.participant_key = ?2 AND encounter.owner_id = ?3",
            params![condition_id, participant_key, owner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

fn participant_owner_and_initiative(
    connection: &Connection,
    owner_id: i64,
    participant_key: &str,
) -> rusqlite::Result<Option<(i64, Option<i64>)>> {
    connection
        .query_row(
            "SELECT participant.encounter_id, participant.initiative
             FROM encounter_participants participant
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE participant.participant_key = ?1 AND encounter.owner_id = ?2",
            params![participant_key, owner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

fn current_initiative_order(
    connection: &Connection,
    participant_key: &str,
) -> rusqlite::Result<i64> {
    connection.query_row(
        "SELECT initiative_order FROM encounter_participants WHERE participant_key = ?1",
        params![participant_key],
        |row| row.get(0),
    )
}

fn next_position(connection: &Connection, encounter_id: i64) -> rusqlite::Result<i64> {
    let max_position: Option<i64> = connection.query_row(
        "SELECT MAX(position) FROM encounter_participants WHERE encounter_id = ?1",
        params![encounter_id],
        |row| row.get(0),
    )?;
    Ok(max_position.map_or(1, |position| position + 1))
}

pub(super) fn next_initiative_order(
    connection: &Connection,
    encounter_id: i64,
    initiative: Option<i64>,
) -> rusqlite::Result<i64> {
    let max_order: Option<i64> = connection.query_row(
        "SELECT MAX(initiative_order)
         FROM encounter_participants
         WHERE encounter_id = ?1 AND initiative IS ?2 AND initiative_order > 0",
        params![encounter_id, initiative],
        |row| row.get(0),
    )?;
    Ok(max_order.map_or(1, |order| order + 1))
}

fn compact_positions(connection: &Connection, encounter_id: i64) -> rusqlite::Result<()> {
    let keys = participant_keys_for_order(
        connection,
        encounter_id,
        "ORDER BY position ASC, participant_key ASC",
    )?;
    for (index, key) in keys.iter().enumerate() {
        connection.execute(
            "UPDATE encounter_participants SET position = ?1, revision = revision + 1 WHERE participant_key = ?2 AND position != ?1",
            params![i64::try_from(index + 1).unwrap_or(i64::MAX), key],
        )?;
    }
    Ok(())
}

fn compact_initiative_order(
    connection: &Connection,
    encounter_id: i64,
    initiative: Option<i64>,
) -> rusqlite::Result<()> {
    let keys = if initiative.is_some() {
        participant_keys_for_initiative(connection, encounter_id, initiative)?
    } else {
        participant_keys_for_unset_initiative(connection, encounter_id)?
    };
    write_initiative_order(connection, &keys)
}

fn write_initiative_order(connection: &Connection, keys: &[String]) -> rusqlite::Result<()> {
    for (index, key) in keys.iter().enumerate() {
        connection.execute(
            "UPDATE encounter_participants SET initiative_order = ?1,
                revision = revision + CASE WHEN initiative_order = ?3 THEN 0 ELSE 1 END
             WHERE participant_key = ?2",
            params![
                1_000_000_i64 + i64::try_from(index + 1).unwrap_or(i64::MAX),
                key,
                i64::try_from(index + 1).unwrap_or(i64::MAX)
            ],
        )?;
    }
    for (index, key) in keys.iter().enumerate() {
        connection.execute(
            "UPDATE encounter_participants SET initiative_order = ?1 WHERE participant_key = ?2",
            params![i64::try_from(index + 1).unwrap_or(i64::MAX), key],
        )?;
    }
    Ok(())
}

fn participant_keys_for_initiative(
    connection: &Connection,
    encounter_id: i64,
    initiative: Option<i64>,
) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT participant_key
         FROM encounter_participants
         WHERE encounter_id = ?1 AND initiative = ?2
         ORDER BY initiative_order ASC, position ASC, participant_key ASC",
    )?;
    statement
        .query_map(params![encounter_id, initiative], |row| row.get(0))?
        .collect()
}

fn participant_keys_for_unset_initiative(
    connection: &Connection,
    encounter_id: i64,
) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT participant_key
         FROM encounter_participants
         WHERE encounter_id = ?1 AND initiative IS NULL
         ORDER BY initiative_order ASC, position ASC, participant_key ASC",
    )?;
    statement
        .query_map(params![encounter_id], |row| row.get(0))?
        .collect()
}

fn participant_keys_for_order(
    connection: &Connection,
    encounter_id: i64,
    order_clause: &str,
) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(&format!(
        "SELECT participant_key FROM encounter_participants WHERE encounter_id = ?1 {order_clause}"
    ))?;
    statement
        .query_map(params![encounter_id], |row| row.get(0))?
        .collect()
}

fn slug_exists(connection: &Connection, owner_id: i64, slug: &str) -> rusqlite::Result<bool> {
    connection
        .query_row(
            "SELECT 1 FROM encounters WHERE owner_id = ?2 AND slug = ?1",
            params![slug, owner_id],
            |_row| Ok(()),
        )
        .optional()
        .map(|value| value.is_some())
}

fn touch_encounter(connection: &Connection, encounter_id: i64) -> LocalStateResult<()> {
    connection.execute(
        "UPDATE encounters SET updated_at = ?1, revision = revision + 1 WHERE id = ?2",
        params![now_rfc3339()?, encounter_id],
    )?;
    Ok(())
}

fn new_encounter_key() -> String {
    format!("encounter_{:016x}", random::<u64>())
}

pub(super) fn new_participant_key() -> String {
    format!("participant_{:016x}", random::<u64>())
}

pub(super) fn now_rfc3339() -> LocalStateResult<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(Into::into)
}

/// Applied only inside the locked turn transaction, from its canonical snapshot.
pub(crate) fn update_duration_amount(
    connection: &Connection,
    owner_id: i64,
    encounter_key: &str,
    condition_id: i64,
    amount: i64,
) -> LocalStateResult<()> {
    let changed = connection.execute(
        "UPDATE encounter_participant_conditions
         SET duration_amount=CASE WHEN duration_unit='rounds' THEN ?1 ELSE duration_amount END,
             duration_remaining_seconds=CASE WHEN duration_unit='rounds' THEN NULL ELSE ?1 END,
             updated_at=?2
         WHERE id=?3 AND EXISTS (
             SELECT 1 FROM encounter_participants participant
             JOIN encounters encounter ON encounter.id = participant.encounter_id
             WHERE participant.id = encounter_participant_conditions.participant_id
               AND encounter.encounter_key = ?4 AND encounter.owner_id = ?5
         )",
        params![
            amount,
            now_rfc3339()?,
            condition_id,
            encounter_key,
            owner_id
        ],
    )?;
    if changed == 0 {
        return Err(LocalStateError::InvalidRollRequest(
            "condition is no longer in this encounter",
        ));
    }
    Ok(())
}

fn validate_scope_members(
    connection: &Connection,
    owner_id: i64,
    encounter_id: i64,
    scope: &super::ConditionScope,
) -> LocalStateResult<()> {
    if let super::ConditionScope::SelectedParticipants { participant_keys } = scope {
        for key in participant_keys {
            if participant_encounter_id(connection, owner_id, key)? != Some(encounter_id) {
                return Err(LocalStateError::ParticipantNotFound(key.clone()));
            }
        }
    }
    Ok(())
}
