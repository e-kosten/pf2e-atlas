//! HP event preparation, receipt recovery and explicit pending lifecycle decisions.
use super::event_execution::{EncounterEvent, Target, execute, receipt_request};
use super::rules::hp_events::HpEventInput;
use super::{rules, workflow};
use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::*;
use atlas_local_state::{DamageLethality, PendingConsequence, SavedHpEventContext};
impl AtlasAppService {
    pub(super) fn record_hp_amount(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: ApplyEncounterHpActionRequest,
        #[cfg(test)] after_receipt_miss: impl FnOnce(),
    ) -> AppServiceResult<EncounterMutationView> {
        let request_id = request.request_id.clone();
        let intent = serde_json::json!({"action":"hp_table_entry","request":receipt_request(&request, "participant_key", participant_key)});
        execute(self, encounter_ref, &request_id, &intent, |target| {
            #[cfg(test)]
            after_receipt_miss();
            self.try_hp_amount(target, participant_key, request, &intent)
        })
    }

    fn try_hp_amount(
        &self,
        target: Target<'_>,
        participant_key: &str,
        request: ApplyEncounterHpActionRequest,
        intent: &serde_json::Value,
    ) -> AppServiceResult<atlas_local_state::EncounterEventReceipt> {
        let snapshot =
            self.with_state(|session| target.roster(&session.local_state()?.encounters()))?;
        let participant = snapshot
            .participants
            .iter()
            .find(|participant| participant.participant_key == participant_key)
            .ok_or_else(participant_not_found)?;
        if participant.revision != request.expected_revision {
            return Err(
                atlas_local_state::LocalStateError::StaleParticipantRevision {
                    participant_key: participant.participant_key.clone(),
                    expected_revision: request.expected_revision,
                    actual_revision: participant.revision,
                }
                .into(),
            );
        }
        let damage = matches!(request.action, EncounterHpAction::Damage { .. });
        let amount = match &request.action {
            EncounterHpAction::Damage { amount } | EncounterHpAction::Heal { amount } => {
                super::hp::formula_value(amount, false)?
            }
            _ => return Err(AppServiceError::invalid_request("select damage or healing")),
        };
        let damage = if amount < 0 { !damage } else { damage };
        let input = if damage {
            HpEventInput::ResolvedDamage {
                amount: amount.abs(),
            }
        } else {
            HpEventInput::ResolvedHealing {
                amount: amount.abs(),
            }
        };
        let subject = hp_subject_context(self, participant, &input)?;
        let context = request.context.unwrap_or_default();
        validate_context(&snapshot, &context)?;
        let effective_maximum =
            rules::effective_hp_maximum(participant, &subject.source_conditions, subject.level);
        if matches!(input, HpEventInput::ResolvedHealing { .. })
            && participant.max_hp.is_some()
            && effective_maximum.is_none()
        {
            return Err(AppServiceError::invalid_request(
                "Level or condition value needed to calculate maximum HP",
            ));
        }
        let changes = rules::hp_events::plan_hp_event(
            participant,
            &subject.source_conditions,
            &input,
            &hp_context_for_subject(context, &subject),
            effective_maximum,
            &request.request_id,
        )?;
        EncounterEvent {
            condition_sources: &[(&participant.participant_key, &subject.source_conditions)],
            encounter_key: &snapshot.encounter.encounter_key,
            request_id: &request.request_id,
            intent,
            expected_revision: snapshot.encounter.revision,
            reference_revision: subject.reference_revision,
            participant_revision: Some((participant_key, request.expected_revision)),
        }
        .commit(self, changes)
    }
    pub fn pending_encounter_hp_lifecycle(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<Vec<PendingHpLifecycleView>> {
        let (encounter, pending) = self.with_state(|session| {
            let encounter = session
                .local_state()?
                .encounters()
                .get_with_participants(encounter_ref)?
                .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
            let pending = session
                .local_state()?
                .encounters()
                .pending_condition_consequences(&encounter.encounter.encounter_key)?;
            Ok((encounter, pending))
        })?;
        let sources = prepare_hp_sources(self, &encounter.participants, &pending)?;
        Ok(pending
            .into_iter()
            .filter(|saved| {
                pending_hp_participant(&saved.consequence).is_none_or(|key| {
                    encounter
                        .participants
                        .iter()
                        .find(|p| p.participant_key == key)
                        .is_some_and(|p| {
                            rules::hp_events::pending_is_current(
                                p,
                                sources
                                    .get(key)
                                    .unwrap_or(rules::source_conditions::SourceConditions::empty()),
                                &saved.consequence,
                            )
                            .unwrap_or(true)
                        })
                })
            })
            .filter_map(|saved| match saved.consequence {
                PendingConsequence::HpLifecycle {
                    participant_key,
                    before_hp,
                    after_hp,
                    context,
                    was_dying,
                    ..
                } => {
                    let choices = encounter
                        .participants
                        .iter()
                        .find(|p| p.participant_key == participant_key)
                        .map(|p| {
                            rules::hp_events::knockout_options(
                                p,
                                sources
                                    .get(&participant_key)
                                    .unwrap_or(rules::source_conditions::SourceConditions::empty()),
                                Some(&context),
                            )
                        })
                        .unwrap_or_default();
                    Some(PendingHpLifecycleView {
                        unavailable_reason: choices.unavailable_reason,
                        knockout_options: choices.options,
                        required_facts: rules::hp_events::required_lifecycle_facts(
                            was_dying, &context,
                        ),
                        consequence_key: saved.consequence_key,
                        initiative_only: false,
                        participant_key,
                        before_hp,
                        after_hp,
                        context: hp_context_view(context),
                    })
                }
                PendingConsequence::InitiativePlacement {
                    participant_key,
                    before_hp,
                    after_hp,
                    context,
                } => Some(PendingHpLifecycleView {
                    unavailable_reason: None,
                    knockout_options: vec![],
                    initiative_only: true,
                    required_facts: vec![HpLifecycleRequiredFactView::ResponsibleParticipant],
                    consequence_key: saved.consequence_key,
                    participant_key,
                    before_hp,
                    after_hp,
                    context: hp_context_view(context),
                }),
                _ => None,
            })
            .collect())
    }

    pub fn preview_encounter_hp_lifecycle(
        &self,
        encounter_ref: &str,
        request: ResolveEncounterHpLifecycleRequest,
    ) -> AppServiceResult<PendingHpLifecycleView> {
        let pending = self.with_state(|session| {
            let encounter = session
                .local_state()?
                .encounters()
                .get(encounter_ref)?
                .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
            session
                .local_state()?
                .encounters()
                .pending_condition_consequences(&encounter.encounter_key)?
                .into_iter()
                .find(|p| p.consequence_key == request.consequence_key)
                .ok_or_else(|| {
                    AppServiceError::invalid_request("pending lifecycle decision no longer exists")
                })
        })?;
        let participants = self.with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .get_with_participants(encounter_ref)?
                .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?
                .participants)
        })?;
        let sources = prepare_hp_sources(self, &participants, std::slice::from_ref(&pending))?;
        let context = hp_context_input(request.context.clone());
        let correction = request.resolution == HpLifecycleResolutionView::KeepCurrentState;
        if !correction
            && pending_hp_participant(&pending.consequence).is_some_and(|key| {
                !participants
                    .iter()
                    .find(|p| p.participant_key == key)
                    .is_some_and(|p| {
                        rules::hp_events::pending_is_current(
                            p,
                            sources
                                .get(key)
                                .unwrap_or(rules::source_conditions::SourceConditions::empty()),
                            &pending.consequence,
                        )
                        .unwrap_or(true)
                    })
            })
        {
            return Err(AppServiceError::invalid_request(
                "This knockout is no longer current. Refresh the encounter.",
            ));
        }
        match pending.consequence {
            PendingConsequence::HpLifecycle {
                participant_key,
                before_hp,
                after_hp,
                was_dying,
                context: saved_context,
                ..
            } => {
                let context = if correction {
                    context
                } else {
                    rules::hp_events::merge_pending_context(&saved_context, &context)?
                };
                let choices = participants
                    .iter()
                    .find(|p| p.participant_key == participant_key)
                    .map(|p| {
                        rules::hp_events::knockout_options(
                            p,
                            sources
                                .get(&participant_key)
                                .unwrap_or(rules::source_conditions::SourceConditions::empty()),
                            Some(&context),
                        )
                    })
                    .unwrap_or_default();
                Ok(PendingHpLifecycleView {
                    unavailable_reason: choices.unavailable_reason,
                    knockout_options: choices.options,
                    consequence_key: pending.consequence_key,
                    participant_key,
                    before_hp,
                    after_hp,
                    initiative_only: false,
                    required_facts: if correction {
                        vec![]
                    } else {
                        rules::hp_events::required_lifecycle_facts(was_dying, &context)
                    },
                    context: hp_context_view(context),
                })
            }
            PendingConsequence::InitiativePlacement {
                participant_key,
                before_hp,
                after_hp,
                context: saved_context,
            } => {
                let context = if correction {
                    context
                } else {
                    rules::hp_events::merge_pending_context(&saved_context, &context)?
                };
                Ok(PendingHpLifecycleView {
                    unavailable_reason: None,
                    knockout_options: vec![],
                    consequence_key: pending.consequence_key,
                    participant_key,
                    before_hp,
                    after_hp,
                    initiative_only: true,
                    required_facts: if !correction
                        && context.responsible_participant_key.is_none()
                        && context.keep_current_initiative != Some(true)
                    {
                        vec![HpLifecycleRequiredFactView::ResponsibleParticipant]
                    } else {
                        vec![]
                    },
                    context: hp_context_view(context),
                })
            }
            _ => Err(AppServiceError::invalid_request(
                "selected consequence is not an HP lifecycle decision",
            )),
        }
    }
    pub fn resolve_encounter_hp_lifecycle(
        &self,
        encounter_ref: &str,
        request: ResolveEncounterHpLifecycleRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let intent = serde_json::json!({"action":"resolve_hp_lifecycle","request":request});
        execute(
            self,
            encounter_ref,
            &request.request_id.clone(),
            &intent,
            |target| self.try_hp_lifecycle(target, request, &intent),
        )
    }

    fn try_hp_lifecycle(
        &self,
        target: Target<'_>,
        request: ResolveEncounterHpLifecycleRequest,
        intent: &serde_json::Value,
    ) -> AppServiceResult<atlas_local_state::EncounterEventReceipt> {
        let (snapshot, pending) = self.with_state(|session| {
            let store = session.local_state()?.encounters();
            let snapshot = target.roster(&store)?;
            let pending = store
                .pending_condition_consequences(&snapshot.encounter.encounter_key)?
                .into_iter()
                .find(|p| p.consequence_key == request.consequence_key)
                .ok_or_else(|| {
                    AppServiceError::invalid_request("pending lifecycle decision no longer exists")
                })?;
            Ok((snapshot, pending))
        })?;
        let participant_key = match &pending.consequence {
            PendingConsequence::HpLifecycle {
                participant_key, ..
            }
            | PendingConsequence::InitiativePlacement {
                participant_key, ..
            } => participant_key,
            _ => {
                return Err(AppServiceError::invalid_request(
                    "selected consequence is not an HP lifecycle decision",
                ));
            }
        };
        let participant = snapshot
            .participants
            .iter()
            .find(|p| &p.participant_key == participant_key)
            .ok_or_else(participant_not_found)?;
        let subject = if request.resolution == HpLifecycleResolutionView::KeepCurrentState {
            workflow::ConditionSubjectContext::from_saved(participant)
        } else {
            workflow::condition_subject_context(self, participant)?
        };
        if request.resolution == HpLifecycleResolutionView::Apply
            && !rules::hp_events::pending_is_current(
                participant,
                &subject.source_conditions,
                &pending.consequence,
            )?
        {
            return Err(AppServiceError::invalid_request(
                "This knockout is no longer current. Refresh the encounter.",
            ));
        }
        validate_context(&snapshot, &request.context)?;
        let mut changes = if request.resolution == HpLifecycleResolutionView::KeepCurrentState {
            atlas_local_state::PreparedConditionEvent::default()
        } else if let PendingConsequence::InitiativePlacement {
            context: saved_context,
            ..
        } = &pending.consequence
        {
            let context = rules::hp_events::merge_pending_context(
                saved_context,
                &hp_context_input(request.context.clone()),
            )?;
            if context.keep_current_initiative == Some(true) {
                atlas_local_state::PreparedConditionEvent::default()
            } else {
                let source = context.responsible_participant_key.clone().ok_or_else(|| {
                    AppServiceError::invalid_request(
                        "select whose initiative the participant moves before",
                    )
                })?;
                atlas_local_state::PreparedConditionEvent {
                    initiative_moves: vec![atlas_local_state::ReorderEncounterParticipant {
                        participant_key: participant.participant_key.clone(),
                        target_participant_key: source,
                        placement: atlas_domain::ReorderPlacement::Before,
                    }],
                    ..Default::default()
                }
            }
        } else {
            rules::hp_events::resolve_pending_lifecycle(
                participant,
                &subject.source_conditions,
                &pending.consequence,
                &hp_context_for_subject(request.context, &subject),
                &request.request_id,
            )?
        };
        changes.resolved_pending_keys.push(request.consequence_key);
        EncounterEvent {
            condition_sources: &[(&participant.participant_key, &subject.source_conditions)],
            encounter_key: &snapshot.encounter.encounter_key,
            request_id: &request.request_id,
            intent,
            expected_revision: request.expected_encounter_revision,
            reference_revision: subject.reference_revision,
            participant_revision: None,
        }
        .commit(self, changes)
    }
}
fn prepare_hp_sources(
    service: &AtlasAppService,
    participants: &[atlas_local_state::EncounterParticipant],
    pending: &[atlas_local_state::SavedPendingConsequence],
) -> AppServiceResult<std::collections::BTreeMap<String, rules::source_conditions::SourceConditions>>
{
    let subjects = pending
        .iter()
        .filter_map(|saved| match &saved.consequence {
            PendingConsequence::HpLifecycle {
                participant_key, ..
            } => Some(participant_key.as_str()),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>();
    super::hydration::read_condition_subjects(
        service,
        participants
            .iter()
            .filter(|participant| subjects.contains(participant.participant_key.as_str())),
    )
}

fn pending_hp_participant(pending: &PendingConsequence) -> Option<&str> {
    match pending {
        PendingConsequence::HpLifecycle {
            participant_key, ..
        }
        | PendingConsequence::InitiativePlacement {
            participant_key, ..
        } => Some(participant_key),
        _ => None,
    }
}

/// Retire invalidated decisions inside the same write that changed their subject.
pub(super) fn retire_stale_hp_decisions(
    session: &atlas_runtime::WorkspaceWrite,
    encounter_key: &str,
    prepared_sources: &[(&str, &rules::source_conditions::SourceConditions)],
) -> AppServiceResult<()> {
    let store = session.local_state()?.encounters();
    let pending = store.pending_condition_consequences(encounter_key)?;
    if !pending
        .iter()
        .any(|saved| pending_hp_participant(&saved.consequence).is_some())
    {
        return Ok(());
    }
    let snapshot = store
        .get_with_participants(encounter_key)?
        .ok_or_else(|| super::projection::encounter_not_found(encounter_key))?;
    let obsolete = pending
        .iter()
        .filter_map(|saved| {
            let key = pending_hp_participant(&saved.consequence)?;
            let unknown = rules::source_conditions::SourceConditions::unavailable();
            let current = snapshot
                .participants
                .iter()
                .find(|p| p.participant_key == key)
                .is_some_and(|p| {
                    let sources = prepared_sources
                        .iter()
                        .find(|(prepared, _)| *prepared == key)
                        .map(|(_, sources)| *sources)
                        .unwrap_or_else(|| {
                            if p.record_key.is_none() {
                                rules::source_conditions::SourceConditions::empty()
                            } else {
                                &unknown
                            }
                        });
                    rules::hp_events::pending_is_current(p, sources, &saved.consequence)
                        .unwrap_or(true)
                });
            (!current).then_some(saved.consequence_key.as_str())
        })
        .collect::<Vec<_>>();
    store.remove_pending_condition_consequences(encounter_key, &obsolete)?;
    Ok(())
}

fn participant_not_found() -> AppServiceError {
    AppServiceError::new(
        atlas_app_model::AppErrorCode::EncounterParticipantNotFound,
        "Encounter participant was not found",
    )
}
fn validate_context(
    snapshot: &atlas_local_state::EncounterWithParticipants,
    context: &HpEventContextView,
) -> AppServiceResult<()> {
    if context
        .responsible_participant_key
        .as_ref()
        .is_some_and(|key| {
            !snapshot
                .participants
                .iter()
                .any(|p| &p.participant_key == key)
        })
    {
        return Err(AppServiceError::invalid_request(
            "responsible participant must belong to this encounter",
        ));
    }
    if context
        .base_death_threshold
        .is_some_and(|threshold| threshold < 1)
    {
        return Err(AppServiceError::invalid_request(
            "base death threshold must be positive",
        ));
    }
    Ok(())
}
pub(super) fn hp_subject_context(
    service: &AtlasAppService,
    participant: &atlas_local_state::EncounterParticipant,
    input: &HpEventInput,
) -> AppServiceResult<workflow::ConditionSubjectContext> {
    let source_healing = matches!(input, HpEventInput::ResolvedHealing { .. });
    let source_lifecycle = participant.track_dying
        || participant.participant_kind == atlas_local_state::ParticipantKind::Hazard
        || matches!(input, HpEventInput::DirectLoss { amount } | HpEventInput::ResolvedDamage { amount } if participant.current_hp.is_some_and(|hp| amount.saturating_sub(participant.temporary_hp) >= hp));
    let saved_recovery = participant.conditions.iter().any(|condition| {
        matches!(
            super::conditions::condition_rule_for_key(condition.condition_key.as_deref()),
            Some(
                super::conditions::ConditionRule::Unconscious
                    | super::conditions::ConditionRule::Confused
            )
        )
    });
    if participant.record_key.is_some() && (source_healing || source_lifecycle || saved_recovery) {
        workflow::condition_subject_context(service, participant)
    } else {
        Ok(workflow::ConditionSubjectContext::from_saved(participant))
    }
}

pub(super) fn hp_context_for_subject(
    mut value: HpEventContextView,
    subject: &workflow::ConditionSubjectContext,
) -> SavedHpEventContext {
    if super::condition_events::prone_exception(subject, value.keep_upright == Some(true)).is_some()
    {
        value.keep_upright = Some(true);
    }
    let mut context = hp_context_input(value);
    context.broken_threshold = subject
        .facts
        .broken_threshold
        .as_ref()
        .and_then(serde_json::Number::as_i64);
    context
}
pub(super) fn hp_context_input(value: HpEventContextView) -> SavedHpEventContext {
    SavedHpEventContext {
        keep_current_initiative: value.keep_current_initiative,
        keep_upright: value.keep_upright,
        natural_rest_healing: value.natural_rest_healing,
        attack_or_spell_damage: value.attack_or_spell_damage,
        broken_threshold: None,
        lethality: value.lethality.map(|v| match v {
            DamageLethalityView::Lethal => DamageLethality::Lethal,
            DamageLethalityView::Nonlethal => DamageLethality::Nonlethal,
        }),
        critical: value.critical,
        enemy_source: value.enemy_source,
        responsible_participant_key: value.responsible_participant_key,
        base_death_threshold: value.base_death_threshold,
    }
}
pub(super) fn hp_context_view(value: SavedHpEventContext) -> HpEventContextView {
    HpEventContextView {
        keep_current_initiative: value.keep_current_initiative,
        keep_upright: value.keep_upright,
        natural_rest_healing: value.natural_rest_healing,
        attack_or_spell_damage: value.attack_or_spell_damage,
        lethality: value.lethality.map(|v| match v {
            DamageLethality::Lethal => DamageLethalityView::Lethal,
            DamageLethality::Nonlethal => DamageLethalityView::Nonlethal,
        }),
        critical: value.critical,
        enemy_source: value.enemy_source,
        responsible_participant_key: value.responsible_participant_key,
        base_death_threshold: value.base_death_threshold,
    }
}

#[cfg(test)]
mod hp_lifecycle_tests;
