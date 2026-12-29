//! Atomic prepared condition events with recovery before revision checks.
use super::event_model::*;
use super::{EncountersRead, EncountersWrite, command_receipts, receipt_codec, storage};
use crate::{LocalStateError, LocalStateResult};
use rusqlite::{OptionalExtension, params};

impl EncountersRead<'_> {
    /// A guard for one event subject. The atomic application loads the full
    /// roster separately, after receipt and reference guards have passed.
    pub fn event_participant_revision(
        &self,
        encounter_key: &str,
        participant_key: &str,
    ) -> LocalStateResult<Option<i64>> {
        self.connection
            .query_row(
                "SELECT p.revision FROM encounters e
             LEFT JOIN encounter_participants p
               ON p.encounter_id = e.id AND p.participant_key = ?3
             WHERE e.owner_id = ?1 AND e.encounter_key = ?2",
                params![self.owner_id, encounter_key, participant_key],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| LocalStateError::EncounterNotFound(encounter_key.into()))
    }

    pub fn condition_event_receipt(
        &self,
        encounter_key: &str,
        request_id: &str,
        intent: &serde_json::Value,
    ) -> LocalStateResult<Option<EncounterEventReceipt>> {
        command_receipts::recover(
            self.connection,
            self.owner_id,
            encounter_key,
            command_receipts::Family::Event,
            request_id,
            &[Some(intent)],
        )?
        .map(command_receipts::StoredReceipt::event)
        .transpose()
    }
    pub fn boundary_receipt(
        &self,
        key: &str,
        claim: &EncounterBoundaryClaim,
    ) -> LocalStateResult<Option<EncounterEventReceipt>> {
        let payload:Option<String>=self.connection.query_row("SELECT r.receipt_json FROM encounter_boundary_claims c JOIN encounter_command_receipts r ON r.encounter_id=c.encounter_id AND r.family='event' AND r.request_id=c.request_id WHERE c.encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?6) AND c.participant_key=?2 AND c.round_number=?3 AND c.kind=?4 AND c.scope_key=?5",params![key,claim.participant_key,claim.round_number,claim.kind.as_str(),claim.scope_key,self.owner_id],|row|row.get(0)).optional()?;
        payload.map(|text| receipt_codec::decode(&text)).transpose()
    }
    pub fn boundary_claims(
        &self,
        key: &str,
        participant_key: &str,
        round_number: i64,
    ) -> LocalStateResult<Vec<EncounterBoundaryClaim>> {
        let mut statement=self.connection.prepare("SELECT kind,scope_key FROM encounter_boundary_claims WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?4) AND participant_key=?2 AND round_number=?3 ORDER BY kind,scope_key")?;
        let rows = statement.query_map(
            params![key, participant_key, round_number, self.owner_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        rows.map(|row| {
            let (kind, scope_key) = row?;
            let kind = match kind.as_str() {
                "persistent_damage" => EncounterBoundaryKind::PersistentDamage,
                "persistent_recovery" => EncounterBoundaryKind::PersistentRecovery,
                "turn_start" => EncounterBoundaryKind::TurnStart,
                "turn_end" => EncounterBoundaryKind::TurnEnd,
                _ => {
                    return Err(LocalStateError::IncompatibleSchema(
                        "unknown encounter boundary kind".into(),
                    ));
                }
            };
            Ok(EncounterBoundaryClaim {
                participant_key: participant_key.into(),
                round_number,
                kind,
                scope_key,
            })
        })
        .collect()
    }
    pub fn boundary_claimed(
        &self,
        key: &str,
        claim: &EncounterBoundaryClaim,
    ) -> LocalStateResult<bool> {
        Ok(self.connection.query_row("SELECT EXISTS(SELECT 1 FROM encounter_boundary_claims WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?6) AND participant_key=?2 AND round_number=?3 AND kind=?4 AND scope_key=?5)",params![key,claim.participant_key,claim.round_number,claim.kind.as_str(),claim.scope_key,self.owner_id],|row|row.get(0))?)
    }
    pub fn pending_condition_consequences(
        &self,
        encounter_key: &str,
    ) -> LocalStateResult<Vec<SavedPendingConsequence>> {
        let mut statement = self.connection.prepare("SELECT consequence_key,payload_json FROM encounter_pending_consequences WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?2) ORDER BY consequence_key")?;
        let rows = statement.query_map(params![encounter_key, self.owner_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (consequence_key, payload) = row?;
            Ok(SavedPendingConsequence {
                consequence_key,
                consequence: receipt_codec::decode(&payload)?,
            })
        })
        .collect()
    }
}
impl EncountersWrite<'_> {
    pub(super) fn next_participant_revision(
        &self,
        key: &str,
        participant: &str,
    ) -> LocalStateResult<i64> {
        let current = self
            .event_participant_revision(key, participant)?
            .ok_or_else(|| LocalStateError::ParticipantNotFound(participant.into()))?;
        crate::revision::encounter(current, 1)
    }

    /// Remove workflow-selected obsolete decisions as part of an already guarded write.
    pub fn remove_pending_condition_consequences(
        &self,
        encounter_key: &str,
        keys: &[&str],
    ) -> LocalStateResult<()> {
        for key in keys {
            self.connection.execute(
                "DELETE FROM encounter_pending_consequences WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?3) AND consequence_key=?2",
                params![encounter_key, key, self.owner_id],
            )?;
        }
        Ok(())
    }

    pub fn apply_condition_event(
        &self,
        encounter_key: &str,
        request_id: &str,
        intent: &serde_json::Value,
        expected_revision: i64,
        changes: PreparedConditionEvent,
    ) -> LocalStateResult<EncounterEventReceipt> {
        self.apply_condition_event_with(
            encounter_key,
            request_id,
            intent,
            expected_revision,
            || Ok(changes),
        )
    }
    /// Bounded pure evaluation after recovery and encounter guards, before writes.
    pub fn apply_condition_event_with(
        &self,
        encounter_key: &str,
        request_id: &str,
        intent: &serde_json::Value,
        expected_revision: i64,
        evaluate: impl FnOnce() -> LocalStateResult<PreparedConditionEvent>,
    ) -> LocalStateResult<EncounterEventReceipt> {
        self.apply_condition_event_with_claims(
            encounter_key,
            request_id,
            intent,
            expected_revision,
            ConditionEventBoundary {
                claims: &[],
                outgoing_boundary_key: None,
            },
            evaluate,
        )
    }
    pub fn apply_claimed_condition_event(
        &self,
        key: &str,
        id: &str,
        intent: &serde_json::Value,
        revision: i64,
        boundary: ConditionEventBoundary<'_>,
        changes: PreparedConditionEvent,
    ) -> LocalStateResult<EncounterEventReceipt> {
        self.apply_condition_event_with_claims(key, id, intent, revision, boundary, || Ok(changes))
    }
    pub fn apply_condition_event_with_claims(
        &self,
        encounter_key: &str,
        request_id: &str,
        intent: &serde_json::Value,
        expected_revision: i64,
        boundary: ConditionEventBoundary<'_>,
        evaluate: impl FnOnce() -> LocalStateResult<PreparedConditionEvent>,
    ) -> LocalStateResult<EncounterEventReceipt> {
        let ConditionEventBoundary {
            claims,
            outgoing_boundary_key,
        } = boundary;
        crate::atomic_action::run(self.connection, || {
            if let Some(receipt) =
                self.condition_event_receipt(encounter_key, request_id, intent)?
            {
                return Ok(receipt);
            }
            let snapshot =
                storage::get_with_participants(self.connection, self.owner_id, encounter_key)?
                    .ok_or_else(|| LocalStateError::EncounterNotFound(encounter_key.into()))?;
            if snapshot.encounter.encounter_key != encounter_key {
                return Err(LocalStateError::InvalidRollRequest(
                    "use the canonical encounter key",
                ));
            }
            if snapshot.encounter.revision != expected_revision {
                return Err(LocalStateError::StaleEncounterRevision {
                    encounter_key: encounter_key.into(),
                    expected_revision,
                    actual_revision: snapshot.encounter.revision,
                });
            }
            let outgoing = outgoing_boundary_key
                .map(|key| self.outgoing_turn(encounter_key, key))
                .transpose()?
                .flatten();
            if outgoing_boundary_key.is_some() && outgoing.is_none() {
                return Err(LocalStateError::InvalidRollRequest(
                    "outgoing boundary is no longer current",
                ));
            }
            for claim in claims {
                let archived = outgoing.as_ref().is_some_and(|saved| {
                    saved
                        .snapshot
                        .encounter
                        .current_turn_participant_key
                        .as_deref()
                        == Some(claim.participant_key.as_str())
                        && saved.snapshot.encounter.round_number == claim.round_number
                        && saved.next_participant_key.is_some()
                        && claim.kind != EncounterBoundaryKind::TurnStart
                });
                if (outgoing_boundary_key.is_some() && !archived)
                    || (outgoing_boundary_key.is_none()
                        && claim.round_number != snapshot.encounter.round_number)
                    || !snapshot
                        .participants
                        .iter()
                        .any(|p| p.participant_key == claim.participant_key)
                {
                    return Err(LocalStateError::InvalidRollRequest(
                        "boundary claim must identify the current turn or its saved outgoing boundary",
                    ));
                }
                if self.boundary_claimed(encounter_key, claim)? {
                    return Err(LocalStateError::EncounterBoundaryConflict);
                }
                self.connection.execute("INSERT INTO encounter_boundary_claims(encounter_id,participant_key,round_number,kind,scope_key,request_id) SELECT id,?2,?3,?4,?5,?6 FROM encounters WHERE encounter_key=?1 AND owner_id=?7",params![encounter_key,claim.participant_key,claim.round_number,claim.kind.as_str(),claim.scope_key,request_id,self.owner_id])?;
            }
            let changes = evaluate()?;
            for change in &changes.ability_states {
                let participant = snapshot
                    .participants
                    .iter()
                    .find(|participant| participant.participant_key == change.participant_key)
                    .ok_or_else(|| {
                        LocalStateError::ParticipantNotFound(change.participant_key.clone())
                    })?;
                if participant.revision != change.expected_revision {
                    return Err(LocalStateError::StaleParticipantRevision {
                        participant_key: change.participant_key.clone(),
                        expected_revision: change.expected_revision,
                        actual_revision: participant.revision,
                    });
                }
            }
            for change in &changes.participant_changes {
                let participant = snapshot
                    .participants
                    .iter()
                    .find(|p| p.participant_key == change.participant_key)
                    .ok_or_else(|| {
                        LocalStateError::ParticipantNotFound(change.participant_key.clone())
                    })?;
                if participant.revision != change.expected_revision {
                    return Err(LocalStateError::StaleParticipantRevision {
                        participant_key: change.participant_key.clone(),
                        expected_revision: change.expected_revision,
                        actual_revision: participant.revision,
                    });
                }
            }
            for application in changes.consumed_applications {
                if !snapshot
                    .participants
                    .iter()
                    .any(|p| p.participant_key == application.participant_key)
                {
                    return Err(LocalStateError::ParticipantNotFound(
                        application.participant_key,
                    ));
                }
                self.claim_condition_application(
                    encounter_key,
                    &application.participant_key,
                    &application.origin,
                    None,
                )?;
            }
            let mut added_condition_ids = Vec::new();
            for change in changes.condition_changes {
                match change {
                    ConditionEventChange::Add(condition) => {
                        if !snapshot
                            .participants
                            .iter()
                            .any(|p| p.participant_key == condition.participant_key)
                        {
                            return Err(LocalStateError::ParticipantNotFound(
                                condition.participant_key,
                            ));
                        }
                        let origin = condition.origin.clone();
                        let participant = condition.participant_key.clone();
                        let id = storage::add_condition(self.connection, self.owner_id, condition)?;
                        if let Some(origin) = origin {
                            self.claim_condition_application(
                                encounter_key,
                                &participant,
                                &origin,
                                Some(id),
                            )?;
                        }
                        added_condition_ids.push(id);
                    }
                    ConditionEventChange::Replace(mut condition) => {
                        // Earlier changes in this same event may already have touched the encounter.
                        condition.expected_encounter_revision =
                            storage::get(self.connection, self.owner_id, encounter_key)?
                                .ok_or_else(|| {
                                    LocalStateError::EncounterNotFound(encounter_key.into())
                                })?
                                .revision;
                        if !snapshot
                            .participants
                            .iter()
                            .any(|p| p.participant_key == condition.participant_key)
                        {
                            return Err(LocalStateError::ParticipantNotFound(
                                condition.participant_key,
                            ));
                        }
                        if !storage::update_condition(self.connection, self.owner_id, condition)? {
                            return Err(LocalStateError::InvalidRollRequest(
                                "condition no longer exists",
                            ));
                        }
                    }
                    ConditionEventChange::Remove {
                        participant_key,
                        condition_id,
                    } => {
                        if !snapshot
                            .participants
                            .iter()
                            .any(|p| p.participant_key == participant_key)
                        {
                            return Err(LocalStateError::ParticipantNotFound(participant_key));
                        }
                        if !storage::remove_condition(
                            self.connection,
                            self.owner_id,
                            &participant_key,
                            condition_id,
                        )? {
                            return Err(LocalStateError::InvalidRollRequest(
                                "condition no longer exists",
                            ));
                        }
                    }
                }
            }
            for change in &changes.adjustments {
                self.save_adjustment(encounter_key, change)?;
            }
            for change in &changes.manual_trackers {
                self.save_manual_tracker(encounter_key, change)?;
            }
            for change in &changes.ability_states {
                self.save_ability_state(encounter_key, change)?;
            }
            for resources in &changes.turn_resources {
                self.save_turn_resources(encounter_key, resources)?;
            }
            for change in changes.participant_changes {
                self.connection.execute("UPDATE encounter_participants SET current_hp=?2,temporary_hp=?3,track_dying=?4,mortality=?5,defeated=?6,hazard_disabled=?7,level_override=?8,base_death_threshold=?9,hp_origin=CASE WHEN current_hp IS NOT ?2 AND hp_origin='derived_pristine' THEN 'derived_edited' ELSE hp_origin END,revision=?12 WHERE participant_key=?1 AND encounter_id=(SELECT id FROM encounters WHERE encounter_key=?10 AND owner_id=?11)",params![change.participant_key,change.current_hp,change.temporary_hp,change.track_dying,match change.mortality {super::MortalityState::Alive=>"alive",super::MortalityState::Dead=>"dead"},change.defeated,change.hazard_disabled,change.level_override,change.base_death_threshold,encounter_key,self.owner_id,self.next_participant_revision(encounter_key,&change.participant_key)?])?;
            }
            for movement in changes.initiative_moves {
                if !snapshot
                    .participants
                    .iter()
                    .any(|p| p.participant_key == movement.participant_key)
                    || !snapshot
                        .participants
                        .iter()
                        .any(|p| p.participant_key == movement.target_participant_key)
                {
                    return Err(LocalStateError::InvalidRollRequest(
                        "initiative movement must stay in the event encounter",
                    ));
                }
                if !storage::reorder_participant(self.connection, self.owner_id, movement)? {
                    return Err(LocalStateError::InvalidRollRequest(
                        "initiative participant no longer exists",
                    ));
                }
            }
            for change in changes.precedence_changes {
                if !snapshot
                    .participants
                    .iter()
                    .any(|p| p.participant_key == change.participant_key)
                {
                    return Err(LocalStateError::ParticipantNotFound(change.participant_key));
                }
                let resolve = |source| match source {
                    ConditionEventSource::Existing(id) => Ok(id),
                    ConditionEventSource::Added(index) => added_condition_ids
                        .get(index)
                        .copied()
                        .ok_or(LocalStateError::InvalidRollRequest(
                            "event source addition is unavailable",
                        )),
                };
                let members = change
                    .sources
                    .into_iter()
                    .map(resolve)
                    .collect::<LocalStateResult<Vec<_>>>()?;
                super::persistent_precedence::write(
                    self.connection,
                    self.owner_id,
                    encounter_key,
                    &change.participant_key,
                    &super::PersistentSourcePrecedence {
                        episode_id: change.episode_id,
                        source_order: members,
                    },
                )?;
            }
            for pending in &changes.pending {
                let participant = match &pending.consequence {
                    PendingConsequence::BrokenHpThreshold { participant_key }
                    | PendingConsequence::ConfusedDamageRecovery {
                        participant_key, ..
                    }
                    | PendingConsequence::DrainedHpLoss {
                        participant_key, ..
                    }
                    | PendingConsequence::HpLifecycle {
                        participant_key, ..
                    }
                    | PendingConsequence::InitiativePlacement {
                        participant_key, ..
                    } => participant_key,
                };
                if !snapshot
                    .participants
                    .iter()
                    .any(|p| &p.participant_key == participant)
                {
                    return Err(LocalStateError::ParticipantNotFound(participant.clone()));
                }
                self.connection.execute("INSERT INTO encounter_pending_consequences(encounter_id,consequence_key,participant_key,payload_json) SELECT id,?2,?3,?4 FROM encounters WHERE encounter_key=?1 AND owner_id=?5",params![encounter_key,pending.consequence_key,participant,receipt_codec::encode(&pending.consequence)?,self.owner_id])?;
            }
            for key in changes.resolved_pending_keys {
                self.connection.execute("DELETE FROM encounter_pending_consequences WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?3) AND consequence_key=?2",params![encounter_key,key,self.owner_id])?;
            }
            let id = storage::encounter_id(self.connection, self.owner_id, encounter_key)?
                .ok_or_else(|| LocalStateError::EncounterNotFound(encounter_key.into()))?;
            storage::touch_encounter(self.connection, id)?;
            let receipt = EncounterEventReceipt {
                encounter_key: encounter_key.into(),
                request_id: request_id.into(),
                added_condition_ids,
                outcomes: changes.outcomes,
                pending: changes.pending,
            };
            command_receipts::insert(
                self.connection,
                self.owner_id,
                encounter_key,
                request_id,
                intent,
                command_receipts::Outcome::Event(&receipt),
            )?;
            Ok(receipt)
        })
    }

    fn claim_condition_application(
        &self,
        encounter_key: &str,
        participant_key: &str,
        origin: &super::ConditionOrigin,
        condition_id: Option<i64>,
    ) -> LocalStateResult<()> {
        let claimed: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM encounter_condition_applications WHERE encounter_id=(SELECT id FROM encounters WHERE encounter_key=?1 AND owner_id=?5) AND participant_key=?2 AND application_id=?3 AND grant_slot=?4)",
            params![encounter_key, participant_key, origin.application_id, origin.grant_slot,self.owner_id],
            |row| row.get(0),
        )?;
        if claimed {
            return Err(LocalStateError::InvalidRollRequest(
                "condition application was already committed",
            ));
        }
        self.connection.execute(
            "INSERT INTO encounter_condition_applications(encounter_id,participant_key,application_id,grant_slot,condition_id) SELECT id,?2,?3,?4,?5 FROM encounters WHERE encounter_key=?1 AND owner_id=?6",
            params![encounter_key, participant_key, origin.application_id, origin.grant_slot, condition_id,self.owner_id],
        )?;
        Ok(())
    }
}
