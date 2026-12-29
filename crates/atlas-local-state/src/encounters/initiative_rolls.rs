use std::collections::HashSet;

use atlas_dice::RollOutcome;
use serde::{Deserialize, Serialize};

use super::{EncountersWrite, initiative_order::InitiativeOrder, storage};
use crate::{LocalStateError, LocalStateResult};

/// Source resolution happens before entering the write transaction.
#[derive(Debug, Clone)]
pub struct ResolvedInitiativeRoll {
    pub participant_key: String,
    pub expected_revision: i64,
    pub basis: String,
    pub formula: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticipantInitiativeRoll {
    pub participant_key: String,
    pub display_name: String,
    pub basis: String,
    pub outcome: RollOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeRollReceipt {
    pub request_id: String,
    pub encounter_key: String,
    pub rolls: Vec<ParticipantInitiativeRoll>,
}

impl EncountersWrite<'_> {
    /// Roll and save the reviewed batch atomically, returning the outcomes for display.
    pub fn roll_initiative(
        &self,
        encounter_key: &str,
        request_id: &str,
        expected_revision: i64,
        resolved: &[ResolvedInitiativeRoll],
    ) -> LocalStateResult<InitiativeRollReceipt> {
        crate::atomic_action::run(self.connection, || {
            if request_id.is_empty() || request_id.len() > 128 {
                return Err(LocalStateError::InvalidRollRequest(
                    "request exceeds supported bounds",
                ));
            }
            let transaction = self.connection;
            let snapshot =
                storage::get_with_participants(transaction, self.owner_id, encounter_key)?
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
            if resolved.is_empty() || resolved.len() > 200 {
                return Err(LocalStateError::InvalidRollRequest(
                    "select between 1 and 200 participants",
                ));
            }
            let mut order = InitiativeOrder::from_roster(&snapshot.participants);
            let revision = crate::revision::encounter(expected_revision, resolved.len() as i64)?;
            let mut seen = HashSet::new();
            // Validate the entire batch before drawing any dice or changing tie order.
            let mut prepared = Vec::with_capacity(resolved.len());
            for input in resolved {
                if !seen.insert(&input.participant_key) {
                    return Err(LocalStateError::InvalidRollRequest(
                        "participant selected more than once",
                    ));
                }
                let index = order.index(&input.participant_key)?;
                let participant = &snapshot.participants[index];
                if participant.participant_kind == super::ParticipantKind::InitiativeEntry {
                    return Err(LocalStateError::InvalidRollRequest(
                        "Custom turns have a fixed initiative value",
                    ));
                }
                if participant.revision != input.expected_revision {
                    return Err(LocalStateError::StaleParticipantRevision {
                        participant_key: input.participant_key.clone(),
                        expected_revision: input.expected_revision,
                        actual_revision: participant.revision,
                    });
                }
                crate::revision::encounter(participant.revision, 1)?;
                prepared.push((index, atlas_dice::prepare(&input.formula)?));
            }
            let mut rolls = Vec::with_capacity(resolved.len());
            for (input, (index, prepared)) in resolved.iter().zip(prepared) {
                let outcome = prepared.roll()?;
                order.roll(index, i64::from(outcome.total))?;
                rolls.push(ParticipantInitiativeRoll {
                    participant_key: input.participant_key.clone(),
                    display_name: snapshot.participants[index].display_name.clone(),
                    basis: input.basis.clone(),
                    outcome,
                });
            }
            order.save(transaction)?;
            transaction.execute(
                "UPDATE encounters SET revision=?1, updated_at=?2 WHERE encounter_key=?3 AND owner_id=?4",
                rusqlite::params![revision, storage::now_rfc3339()?, encounter_key,self.owner_id],
            )?;
            Ok(InitiativeRollReceipt {
                request_id: request_id.into(),
                encounter_key: encounter_key.into(),
                rolls,
            })
        })
    }
}
