use super::event_execution::{EncounterEvent, Target, execute_receipt};
use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::{
    DamageMultiplierView, PersistentDamageGroupView, PersistentDamageSourceView,
};
use atlas_app_model::{PersistentRecoveryResultView, RecoverPersistentDamageRequest};
use atlas_local_state::{
    ConditionEventChange, ConditionEventOutcome, EncounterEventReceipt, PreparedConditionEvent,
};
use atlas_local_state::{ConditionParameters, DamageMultiplier};

impl AtlasAppService {
    pub fn persistent_damage_review(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        boundary_key: Option<&str>,
        guard: super::EncounterReviewGuard,
    ) -> AppServiceResult<atlas_app_model::PersistentReviewView> {
        let key = participant_key.to_owned();
        let boundary = boundary_key.map(str::to_owned);
        self.with_encounter_review(
            encounter_ref,
            guard,
            move |session, snapshot| {
                let store = session.local_state()?.encounters();
                let participant_key = key.as_str();
                let boundary_key = boundary.as_deref();
                let participant = super::review::subject(snapshot, participant_key)?;
                let boundary = super::outgoing_turns::boundary(
                    &store,
                    &snapshot.encounter.encounter_key,
                    boundary_key,
                    participant_key,
                )?;
                let round = boundary
                    .as_ref()
                    .map_or(snapshot.encounter.round_number, |saved| {
                        saved.snapshot.encounter.round_number
                    });
                let claims = store.boundary_claims(
                    &snapshot.encounter.encounter_key,
                    participant_key,
                    round,
                )?;
                let damage_result = store
                    .boundary_receipt(
                        &snapshot.encounter.encounter_key,
                        &boundary_claim(
                            participant,
                            round,
                            atlas_local_state::EncounterBoundaryKind::PersistentDamage,
                            "",
                        ),
                    )?
                    .map(super::persistent_damage_resolution::damage_view)
                    .transpose()?;
                let mut recovery_results = vec![];
                for claim in &claims {
                    if claim.kind == atlas_local_state::EncounterBoundaryKind::PersistentRecovery
                        && let Some(receipt) =
                            store.boundary_receipt(&snapshot.encounter.encounter_key, claim)?
                    {
                        let mut matching = receipt;
                        matching.outcomes.retain(|outcome| {
                            matches!(
                                outcome,
                                ConditionEventOutcome::PersistentRecovery { episode_id, .. }
                                    if episode_id == &claim.scope_key
                            )
                        });
                        recovery_results.push(recovery_view(matching)?);
                    }
                }

                let saved = SavedDamageReview {
                    key,
                    boundary,
                    round,
                    claims,
                    damage_result,
                    recovery_results,
                };
                Ok((saved, participant.record_key.is_some()))
            },
            project_damage_review,
        )
    }

    pub fn recover_persistent_damage(
        &self,
        encounter_ref: &str,
        request: RecoverPersistentDamageRequest,
    ) -> AppServiceResult<PersistentRecoveryResultView> {
        let intent = serde_json::json!({"action": "persistent_recovery", "request": request});
        execute_receipt(self, encounter_ref, &request.request_id, &intent, |key| {
            self.with_write(|session| recover_in(session, key, &request, &intent))
        })
        .and_then(recovery_view)
    }
}

struct SavedDamageReview {
    key: String,
    boundary: Option<atlas_local_state::SavedOutgoingTurn>,
    round: i64,
    claims: Vec<atlas_local_state::EncounterBoundaryClaim>,
    damage_result: Option<atlas_app_model::PersistentDamageResultView>,
    recovery_results: Vec<PersistentRecoveryResultView>,
}

fn project_damage_review(
    snapshot: atlas_local_state::EncounterWithParticipants,
    saved: SavedDamageReview,
    reference: Result<Option<&mut atlas_runtime::WorkspaceRead>, atlas_runtime::RuntimeError>,
) -> AppServiceResult<atlas_app_model::PersistentReviewView> {
    let SavedDamageReview {
        key,
        boundary,
        round,
        claims,
        damage_result,
        recovery_results,
    } = saved;
    let participant = super::review::subject(&snapshot, &key)?;
    let frozen = boundary
        .as_ref()
        .map(|saved| super::outgoing_turns::frozen_participant(saved, participant))
        .transpose()?;
    let active = active_damage_subject(frozen.as_ref().unwrap_or(participant), participant);
    let (record, source_conditions) = match (&participant.record_key, reference) {
        (None, _) => (None, Default::default()),
        (Some(key), Ok(Some(session))) => {
            let retrieval = session.retrieval_mut();
            super::hydration::resolve_record_ref(retrieval, key)
                .and_then(|record| {
                    let conditions =
                        super::hydration::source_conditions(&record.source, retrieval)?;
                    Ok((Some(record.source), conditions))
                })
                .unwrap_or_else(|_| {
                    (
                        None,
                        super::rules::source_conditions::SourceConditions::unavailable(),
                    )
                })
        }
        (Some(_), _) => (
            None,
            super::rules::source_conditions::SourceConditions::unavailable(),
        ),
    };
    let recorded = frozen.as_ref().unwrap_or(participant);
    let episodes = super::rules::persistent_damage::participant_groups(recorded)
        .into_iter()
        .map(|group| {
            let recovered = claims.contains(&boundary_claim(
                recorded,
                round,
                atlas_local_state::EncounterBoundaryKind::PersistentRecovery,
                group.episode_id,
            ));
            let damage_ready = damage_result.as_ref().is_some_and(|result| {
                result
                    .groups
                    .iter()
                    .any(|result| result.episode_id == group.episode_id)
            });
            let damage_resolution = match super::rules::damage::persistent_protection(
                record.as_ref(),
                participant,
                &source_conditions,
                group.damage_type,
            ) {
                Ok(p) => atlas_app_model::PersistentDamageResolutionView::Known {
                    protection: atlas_app_model::PersistentDamageProtectionView {
                        immune: p.immune,
                        weakness: p.weakness,
                        resistance: p.resistance,
                    },
                },
                Err(reason) => atlas_app_model::PersistentDamageResolutionView::Table { reason },
            };
            atlas_app_model::PersistentEpisodeReviewView {
                episode_id: group.episode_id.into(),
                damage_resolution,
                end_turn_recovery_available: !recovered,
                end_turn_recovery_unavailable_reason: recovered
                    .then(|| "Recovery already recorded for this turn.".into()),
                end_turn_roll_available: !recovered && damage_ready,
                end_turn_roll_unavailable_reason: if recovered {
                    Some("Recovery already recorded for this turn.".into())
                } else if !damage_ready {
                    Some("Record this turn’s damage before rolling recovery.".into())
                } else {
                    None
                },
            }
        })
        .collect();
    Ok(atlas_app_model::PersistentReviewView {
        damage_types: super::conditions::damage_types(),
        encounter_revision: snapshot.encounter.revision,
        damage_groups: group_views(&active, participant, record.as_ref(), &source_conditions),
        round_number: round,
        damage_applied: claims.contains(&boundary_claim(
            recorded,
            round,
            atlas_local_state::EncounterBoundaryKind::PersistentDamage,
            "",
        )),
        episodes,
        damage_result,
        recovery_results,
    })
}

fn recover_in(
    session: &atlas_runtime::WorkspaceWrite,
    key: &str,
    request: &RecoverPersistentDamageRequest,
    intent: &serde_json::Value,
) -> AppServiceResult<EncounterEventReceipt> {
    let store = session.local_state()?.encounters();
    if let Some(receipt) = store.condition_event_receipt(key, &request.request_id, intent)? {
        return Ok(receipt);
    }
    let snapshot = Target::Key(key).checked_roster(&store, request.expected_encounter_revision)?;
    let encounter = &snapshot.encounter;
    let participant = snapshot
        .participants
        .iter()
        .find(|p| p.participant_key == request.participant_key)
        .ok_or_else(|| {
            AppServiceError::invalid_request("Participant is no longer in this encounter")
        })?;
    let current_participant = participant;
    let boundary = super::outgoing_turns::boundary(
        &store,
        &encounter.encounter_key,
        request.boundary_key.as_deref(),
        &request.participant_key,
    )?;
    let frozen = boundary
        .as_ref()
        .map(|saved| super::outgoing_turns::frozen_participant(saved, current_participant))
        .transpose()?;
    let participant = frozen.as_ref().unwrap_or(current_participant);
    let round = boundary.as_ref().map_or(encounter.round_number, |saved| {
        saved.snapshot.encounter.round_number
    });
    let groups = super::rules::persistent_damage::participant_groups(participant);
    let group = groups
        .iter()
        .find(|group| group.episode_id == request.episode_id)
        .ok_or_else(|| {
            AppServiceError::invalid_request("This persistent damage episode has ended")
        })?;
    let clearing = request.resolution == atlas_app_model::PersistentRecoveryResolution::Clear;
    let dc = if clearing {
        None
    } else {
        let source = group.selected_source;
        let dc = request
            .dc_override
            .or_else(|| super::rules::persistent_damage::recovery_dc(source));
        if dc.is_none() {
            return Err(AppServiceError::invalid_request("Enter the recovery DC"));
        }
        if dc.is_some_and(|dc| !(0..=100).contains(&dc)) {
            return Err(AppServiceError::invalid_request(
                "Recovery DC must be between 0 and 100",
            ));
        }
        dc
    };
    if !clearing && request.mode == atlas_app_model::PersistentRecoveryMode::EndTurn {
        let damage = store
            .boundary_receipt(
                &encounter.encounter_key,
                &boundary_claim(
                    participant,
                    round,
                    atlas_local_state::EncounterBoundaryKind::PersistentDamage,
                    "",
                ),
            )?
            .map(super::persistent_damage_resolution::damage_view)
            .transpose()?;
        if !damage.is_some_and(|result| {
            result
                .groups
                .iter()
                .any(|outcome| outcome.episode_id == request.episode_id)
        }) {
            return Err(AppServiceError::invalid_request(
                "Resolve this episode's damage before recovery",
            ));
        }
    }
    // Explicit recovery is GM-triggered and independent of initiative. Only
    // an end-turn resolution claims that turn's recovery; request receipts
    // still deduplicate retries for either mode.
    let claims = if !clearing && request.mode == atlas_app_model::PersistentRecoveryMode::EndTurn {
        vec![boundary_claim(
            participant,
            round,
            atlas_local_state::EncounterBoundaryKind::PersistentRecovery,
            group.episode_id,
        )]
    } else {
        vec![]
    };
    let event = EncounterEvent {
        condition_sources: &[],
        encounter_key: &encounter.encounter_key,
        request_id: &request.request_id,
        intent,
        expected_revision: request.expected_encounter_revision,
        reference_revision: None,
        participant_revision: None,
    };
    let boundary = atlas_local_state::ConditionEventBoundary {
        claims: &claims,
        outgoing_boundary_key: request.boundary_key.as_deref(),
    };
    event.evaluate_in(session, boundary, || {
        let roll = if dc.is_some_and(|dc| (2..=20).contains(&dc)) {
            Some(atlas_dice::roll("1d20")?)
        } else {
            None
        };
        let result = roll.as_ref().map(|roll| i64::from(roll.total));
        let success =
            clearing || dc.is_some_and(|dc| dc <= 1 || result.is_some_and(|value| value >= dc));
        let mut condition_changes = Vec::new();
        if success {
            for source in &group.sources {
                let still_active = current_participant.conditions.iter().any(|current| {
                    current.condition_id == source.condition_id
                        && matches!(
                            &current.parameters,
                            ConditionParameters::PersistentDamage { episode_id, .. }
                                if episode_id == group.episode_id
                        )
                });
                if still_active {
                    condition_changes.push(ConditionEventChange::Remove {
                        participant_key: participant.participant_key.clone(),
                        condition_id: source.condition_id,
                    });
                }
            }
        }
        Ok(PreparedConditionEvent {
            condition_changes,
            outcomes: vec![ConditionEventOutcome::PersistentRecovery {
                episode_id: group.episode_id.into(),
                damage_type: group.damage_type.into(),
                dc,
                roll,
                success,
            }],
            ..Default::default()
        })
    })
}

pub(super) fn boundary_claim(
    participant: &atlas_local_state::EncounterParticipant,
    round_number: i64,
    kind: atlas_local_state::EncounterBoundaryKind,
    scope_key: &str,
) -> atlas_local_state::EncounterBoundaryClaim {
    atlas_local_state::EncounterBoundaryClaim {
        participant_key: participant.participant_key.clone(),
        round_number,
        kind,
        scope_key: scope_key.into(),
    }
}

fn recovery_view(receipt: EncounterEventReceipt) -> AppServiceResult<PersistentRecoveryResultView> {
    let outcome = receipt
        .outcomes
        .into_iter()
        .find_map(|outcome| match outcome {
            ConditionEventOutcome::PersistentRecovery {
                episode_id,
                damage_type,
                dc,
                roll,
                success,
            } => Some(PersistentRecoveryResultView {
                encounter_key: receipt.encounter_key.clone(),
                request_id: receipt.request_id.clone(),
                episode_id,
                damage_type,
                dc,
                roll,
                success,
            }),
            _ => None,
        });
    outcome.ok_or_else(|| AppServiceError::invalid_request("Recovery result is unavailable"))
}

pub(super) fn active_damage_subject(
    recorded: &atlas_local_state::EncounterParticipant,
    current: &atlas_local_state::EncounterParticipant,
) -> atlas_local_state::EncounterParticipant {
    let mut subject = recorded.clone();
    subject.conditions.retain(|source| {
        !matches!(source.parameters, ConditionParameters::PersistentDamage { .. })
            || current.conditions.iter().any(|condition| condition.condition_id == source.condition_id
                && matches!((&source.parameters, &condition.parameters),
                    (ConditionParameters::PersistentDamage {episode_id: old, ..}, ConditionParameters::PersistentDamage {episode_id: live, ..}) if old == live))
    });
    subject
}

pub(super) fn group_views(
    participant: &atlas_local_state::EncounterParticipant,
    protection_subject: &atlas_local_state::EncounterParticipant,
    record: Option<&atlas_record::source_record::SourceBackedRecord>,
    sources: &super::rules::source_conditions::SourceConditions,
) -> Vec<PersistentDamageGroupView> {
    super::rules::persistent_damage::participant_groups(participant)
        .into_iter()
        .map(|group| PersistentDamageGroupView {
            immunity_note: super::rules::damage::persistent_protection(
                record,
                protection_subject,
                sources,
                group.damage_type,
            )
            .is_ok_and(|protection| protection.immune)
            .then(|| format!("Immune to {}", group.damage_type)),
            episode_id: group.episode_id.into(),
            damage_type: group.damage_type.into(),
            selected_source_id: group.selected_source.condition_id,
            sources: group
                .sources
                .into_iter()
                .filter_map(|condition| {
                    let ConditionParameters::PersistentDamage {
                        formula,
                        multiplier,
                        ..
                    } = &condition.parameters
                    else {
                        return None;
                    };
                    Some(PersistentDamageSourceView {
                        condition_id: condition.condition_id,
                        formula: formula.clone(),
                        roll_preview: atlas_dice::prepare(formula)
                            .ok()
                            .and_then(|dice| dice.preview_expression().ok()),
                        multiplier: match multiplier {
                            DamageMultiplier::Normal => DamageMultiplierView::Normal,
                            DamageMultiplier::Double => DamageMultiplierView::Double,
                            DamageMultiplier::Half => DamageMultiplierView::Half,
                        },
                        recovery_dc: super::rules::persistent_damage::recovery_dc(condition),
                    })
                })
                .collect(),
        })
        .collect()
}
