//! Condition event preparation and durable commit. No source I/O follows a write.
use super::conditions::{ConditionRule, condition_rule_for_key};
use super::event_execution::{EncounterEvent, Target, execute, receipt_request};
use super::rules::events::{ConditionConsequence, ConditionConsequences, plan_condition_change};
use super::rules::hp_events::HpEventInput;
use super::{timing, workflow};
use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::*;
use atlas_local_state::{
    ConditionEventChange, ConditionOrigin, ConditionParameters, EncounterWithParticipants,
    PendingConsequence,
};

struct Prepared {
    source_conditions: super::rules::source_conditions::SourceConditions,
    encounter_key: String,
    request_id: String,
    expected_revision: i64,
    reference_revision: Option<u64>,
    consequences: ConditionConsequences,
    prone_prevented: Option<(String, String)>,
    persistent_precedence: Option<PersistentDamagePrecedenceView>,
}
impl AtlasAppService {
    pub fn set_encounter_life_settings(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: SetEncounterLifeSettingsRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let intent = serde_json::json!({"action":"life_settings","participant_key":participant_key,"request":request});
        execute(
            self,
            encounter_ref,
            &request.request_id.clone(),
            &intent,
            |target| self.try_life_settings(target, participant_key, request, &intent),
        )
    }

    fn try_life_settings(
        &self,
        target: Target<'_>,
        participant_key: &str,
        request: SetEncounterLifeSettingsRequest,
        intent: &serde_json::Value,
    ) -> AppServiceResult<atlas_local_state::EncounterEventReceipt> {
        let snapshot = target.snapshot(self, request.expected_encounter_revision)?;
        let participant = snapshot
            .participants
            .iter()
            .find(|p| p.participant_key == participant_key)
            .ok_or_else(|| AppServiceError::invalid_request("participant no longer exists"))?;
        if participant.participant_kind == atlas_local_state::ParticipantKind::InitiativeEntry {
            return Err(AppServiceError::invalid_request(
                "Custom turns do not have life settings",
            ));
        }
        if participant.participant_kind == atlas_local_state::ParticipantKind::Hazard
            && request.track_dying
        {
            return Err(AppServiceError::invalid_request(
                "hazards do not track dying",
            ));
        }
        let mut reference_revision = None;
        let mut changes = if let Some(context) = request.knockout_context.clone() {
            if !request.track_dying || participant.current_hp != Some(0) {
                return Err(AppServiceError::invalid_request(
                    "Knockout requires 0 HP and dying tracking",
                ));
            }
            let subject = workflow::condition_subject_context(self, participant)?;
            reference_revision = subject.reference_revision;
            if super::rules::causes::condition_causes(participant, None, &subject.source_conditions)
                .known_presence(ConditionRule::Petrified)?
            {
                return Err(AppServiceError::invalid_request(
                    "At 0 HP, a petrified statue is destroyed. Mark it dead.",
                ));
            }
            workflow::validate_condition_subject(
                &subject,
                Some(ConditionRule::Dying.definition().record_key),
                false,
            )?;
            super::rules::hp_events::plan_knockout(
                participant,
                &subject.source_conditions,
                &super::hp_events::hp_context_for_subject(context, &subject),
                &request.request_id,
            )?
        } else {
            atlas_local_state::PreparedConditionEvent::default()
        };
        let mut update = changes
            .participant_changes
            .pop()
            .unwrap_or_else(|| atlas_local_state::ParticipantEventChange::preserving(participant));
        update.track_dying = request.track_dying;
        if request.knockout_context.is_none()
            && let Some(mortality) = request.mortality
        {
            update.mortality = match mortality {
                MortalityStateView::Alive => atlas_local_state::MortalityState::Alive,
                MortalityStateView::Dead => atlas_local_state::MortalityState::Dead,
            };
        }
        if let Some(level) = request.level_override {
            if level.value.is_some_and(|value| {
                !(-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&value)
            }) {
                return Err(AppServiceError::invalid_request(
                    "Level must be a safe integer",
                ));
            }
            update.level_override = level.value;
        }
        if let Some(threshold) = request.base_death_threshold {
            if !(1..=9_007_199_254_740_991).contains(&threshold) {
                return Err(AppServiceError::invalid_request(
                    "Death threshold must be a positive safe integer",
                ));
            }
            update.base_death_threshold = threshold;
        }

        if request.knockout_context.is_some()
            || request.mortality.is_some()
            || request.track_dying != participant.track_dying
        {
            changes.resolved_pending_keys.extend(
                self.with_state(|session| {
                    Ok(session
                        .local_state()?
                        .encounters()
                        .pending_condition_consequences(&snapshot.encounter.encounter_key)?)
                })?
                .into_iter()
                .filter_map(|pending| match pending.consequence {
                    PendingConsequence::HpLifecycle {
                        participant_key: key,
                        ..
                    }
                    | PendingConsequence::InitiativePlacement {
                        participant_key: key,
                        ..
                    } if key == participant_key => Some(pending.consequence_key),
                    _ => None,
                }),
            );
        }
        changes.participant_changes.push(update);

        EncounterEvent {
            condition_sources: &[],
            encounter_key: &snapshot.encounter.encounter_key,
            request_id: &request.request_id,
            intent,
            expected_revision: request.expected_encounter_revision,
            reference_revision,
            participant_revision: None,
        }
        .commit(self, changes)
    }
    pub(super) fn commit_condition_add(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        mut request: AddEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let expected_reference = request.expected_reference_revision.take();
        let intent = serde_json::json!({"action":"add_condition","request":receipt_request(&request, "participant_key", participant_key)});
        execute(
            self,
            encounter_ref,
            &request.request_id.clone(),
            &intent,
            |target| {
                let prepared = prepare_confirmed(self, expected_reference, || {
                    prepare_add(self, target, participant_key, request)
                })?;
                commit(self, prepared, &intent)
            },
        )
    }
    pub fn preview_encounter_condition_add(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: AddEncounterParticipantConditionRequest,
    ) -> AppServiceResult<ConditionEventPreviewView> {
        prepare_add(
            self,
            Target::Reference(encounter_ref),
            participant_key,
            request,
        )
        .map(preview)
    }
    pub(super) fn commit_condition_update(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        condition_id: i64,
        mut request: UpdateEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let expected_reference = request.expected_reference_revision.take();
        let intent = serde_json::json!({"action":"patch_condition","participant_key":participant_key,"request":receipt_request(&request, "condition_id", condition_id)});
        execute(
            self,
            encounter_ref,
            &request.request_id.clone(),
            &intent,
            |target| {
                let prepared = prepare_confirmed(self, expected_reference, || {
                    prepare_update(self, target, participant_key, condition_id, request)
                })?;
                commit(self, prepared, &intent)
            },
        )
    }
    pub fn preview_encounter_condition_update(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        condition_id: i64,
        request: UpdateEncounterParticipantConditionRequest,
    ) -> AppServiceResult<ConditionEventPreviewView> {
        prepare_update(
            self,
            Target::Reference(encounter_ref),
            participant_key,
            condition_id,
            request,
        )
        .map(preview)
    }
    pub(super) fn commit_condition_remove(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        condition_id: i64,
        request: RemoveEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let intent = serde_json::json!({"action":"remove_condition","participant_key":participant_key,"condition_id":condition_id,"request":request});
        execute(
            self,
            encounter_ref,
            &request.request_id.clone(),
            &intent,
            |target| {
                self.try_condition_remove(target, participant_key, condition_id, request, &intent)
            },
        )
    }

    fn try_condition_remove(
        &self,
        target: Target<'_>,
        participant_key: &str,
        condition_id: i64,
        request: RemoveEncounterParticipantConditionRequest,
        intent: &serde_json::Value,
    ) -> AppServiceResult<atlas_local_state::EncounterEventReceipt> {
        let snapshot = target.snapshot(self, request.expected_encounter_revision)?;
        let selected = workflow::condition_in_snapshot(&snapshot, participant_key, condition_id)?;
        let participant = snapshot
            .participants
            .iter()
            .find(|p| p.participant_key == participant_key)
            .ok_or_else(|| AppServiceError::invalid_request("participant no longer exists"))?;
        let subject = if selected.condition_key.is_none() {
            workflow::ConditionSubjectContext::from_saved(participant)
        } else {
            workflow::condition_subject_context(self, participant)?
        };
        let mut consequences = plan_condition_change(
            participant,
            &subject.source_conditions,
            ConditionEventChange::Remove {
                participant_key: participant_key.into(),
                condition_id,
            },
            request.intent == ConditionRemovalIntentView::RemoveEffect,
            true,
            subject.level,
            &request.request_id,
        )?;
        if request.intent == ConditionRemovalIntentView::RemoveEffect
            && snapshot.encounter.current_turn_participant_key.as_deref()
                == Some(participant.participant_key.as_str())
        {
            super::rules::stunned_arrival::apply(
                participant,
                &subject.source_conditions,
                &mut consequences,
            )?;
        }
        commit(
            self,
            Prepared {
                source_conditions: subject.source_conditions,
                encounter_key: snapshot.encounter.encounter_key,
                request_id: request.request_id,
                expected_revision: request.expected_encounter_revision,
                reference_revision: subject.reference_revision,
                consequences,
                prone_prevented: None,
                persistent_precedence: None,
            },
            intent,
        )
    }
    pub fn pending_encounter_condition_consequences(
        &self,
        encounter_ref: &str,
        expected_revision: Option<i64>,
    ) -> AppServiceResult<Vec<PendingConditionConsequenceView>> {
        self.with_state(|session| {
            let encounter = session
                .local_state()?
                .encounters()
                .get(encounter_ref)?
                .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
            super::review::check_saved(&encounter, encounter_ref, expected_revision)?;
            let store = session.local_state()?.encounters();
            let mut pending = store
                .pending_condition_consequences(&encounter.encounter_key)?
                .into_iter()
                .filter_map(|pending| match pending.consequence {
                    PendingConsequence::DrainedHpLoss {
                        participant_key,
                        magnitude_increase,
                    } => Some(PendingConditionConsequenceView {
                        display_condition_id: None,
                        consequence_key: pending.consequence_key,
                        participant_key,
                        magnitude_increase,
                    }),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if !pending.is_empty() {
                let roster = store
                    .get_with_participants(&encounter.encounter_key)?
                    .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
                for participant in roster.participants {
                    let mut conditions = participant.conditions.iter().filter(|c| {
                        c.condition_key.as_deref()
                            == Some(ConditionRule::Drained.definition().record_key)
                    });
                    let mut losses = pending
                        .iter_mut()
                        .filter(|row| row.participant_key == participant.participant_key);
                    if let (Some(condition), None, Some(loss), None) = (
                        conditions.next(),
                        conditions.next(),
                        losses.next(),
                        losses.next(),
                    ) {
                        loss.display_condition_id = Some(condition.condition_id);
                    }
                }
            }
            Ok(pending)
        })
    }
    pub fn resolve_encounter_drained_consequence(
        &self,
        encounter_ref: &str,
        request: ResolveDrainedConsequenceRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        let intent = serde_json::json!({"action":"resolve_drained","request":request});
        execute(
            self,
            encounter_ref,
            &request.request_id,
            &intent,
            |target| {
                let prepared = prepare_drained(self, target, &request)?;
                EncounterEvent {
                    condition_sources: &[(
                        &prepared.subject.participant.participant_key,
                        &prepared.subject.source_conditions,
                    )],
                    encounter_key: &prepared.encounter_key,
                    request_id: &request.request_id,
                    intent: &intent,
                    expected_revision: request.expected_encounter_revision,
                    reference_revision: prepared.subject.reference_revision,
                    participant_revision: None,
                }
                .commit(self, prepared.changes)
            },
        )
    }
    pub fn preview_encounter_drained_consequence(
        &self,
        encounter_ref: &str,
        request: ResolveDrainedConsequenceRequest,
    ) -> AppServiceResult<ConditionHpChangeView> {
        prepare_drained(self, Target::Reference(encounter_ref), &request)
            .map(|prepared| prepared.hp_change)
    }
}
struct PreparedDrained {
    encounter_key: String,
    changes: atlas_local_state::PreparedConditionEvent,
    hp_change: ConditionHpChangeView,
    subject: workflow::ConditionSubjectContext,
}

fn prepare_drained(
    service: &AtlasAppService,
    target: Target<'_>,
    request: &ResolveDrainedConsequenceRequest,
) -> AppServiceResult<PreparedDrained> {
    if !(-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&request.level) {
        return Err(AppServiceError::invalid_request(
            "Level must be a safe integer",
        ));
    }
    let snapshot = target.snapshot(service, request.expected_encounter_revision)?;
    let pending = service
        .with_state(|session| {
            Ok(session
                .local_state()?
                .encounters()
                .pending_condition_consequences(&snapshot.encounter.encounter_key)?)
        })?
        .into_iter()
        .find(|p| p.consequence_key == request.consequence_key)
        .ok_or_else(|| AppServiceError::invalid_request("pending consequence no longer exists"))?;
    let PendingConsequence::DrainedHpLoss {
        participant_key,
        magnitude_increase,
    } = pending.consequence
    else {
        return Err(AppServiceError::invalid_request(
            "selected consequence is not Drained HP loss",
        ));
    };
    let participant = snapshot
        .participants
        .iter()
        .find(|p| p.participant_key == participant_key)
        .ok_or_else(|| AppServiceError::invalid_request("participant no longer exists"))?;
    let amount = super::rules::condition_hp_loss(
        ConditionRule::Drained,
        magnitude_increase,
        Some(request.level),
    )
    .ok_or_else(|| {
        AppServiceError::invalid_request("Drained HP loss exceeds the supported range")
    })?;
    let subject = workflow::condition_subject_context(service, participant)?;
    let mut changes = if request.apply_hp_loss {
        super::rules::hp_events::plan_hp_event(
            participant,
            &subject.source_conditions,
            &HpEventInput::DirectLoss { amount },
            &Default::default(),
            None,
            &request.request_id,
        )?
    } else {
        atlas_local_state::PreparedConditionEvent {
            participant_changes: vec![atlas_local_state::ParticipantEventChange::preserving(
                participant,
            )],
            ..Default::default()
        }
    };
    if let Some(update) = changes.participant_changes.first_mut() {
        update.level_override = Some(request.level);
    }
    changes
        .resolved_pending_keys
        .push(request.consequence_key.clone());

    let mut after = participant.clone();
    after.level_override = Some(request.level);
    let preview = ConditionHpChangeView {
        current_before: participant.current_hp,
        current_after: changes
            .participant_changes
            .first()
            .and_then(|change| change.current_hp),
        maximum_before: super::rules::effective_hp_maximum(
            participant,
            &subject.source_conditions,
            participant.level_override,
        ),
        maximum_after: super::rules::effective_hp_maximum(
            &after,
            &subject.source_conditions,
            Some(request.level),
        ),
    };
    Ok(PreparedDrained {
        encounter_key: snapshot.encounter.encounter_key,
        changes,
        hp_change: preview,
        subject,
    })
}

fn check_reference_revision(expected: u64, actual: u64) -> AppServiceResult<()> {
    if expected != actual {
        return Err(AppServiceError::artifact_generation_changed(
            &expected.to_string(),
            &actual.to_string(),
            AppRecoverableAction::RefreshResults,
        ));
    }
    Ok(())
}

fn preparation_reference_revision(
    subject: Option<u64>,
    definition: Option<u64>,
) -> AppServiceResult<Option<u64>> {
    if let (Some(subject), Some(definition)) = (subject, definition) {
        check_reference_revision(subject, definition)?;
    }
    Ok(subject.or(definition))
}

fn prepare_confirmed(
    service: &AtlasAppService,
    expected_reference: Option<u64>,
    prepare: impl FnOnce() -> AppServiceResult<Prepared>,
) -> AppServiceResult<Prepared> {
    let Some(expected) = expected_reference else {
        return prepare();
    };
    let check_current = || {
        service.with_state(|state| check_reference_revision(expected, state.reference_revision()?))
    };
    check_current()?;
    let prepared = prepare();
    if prepared.is_err() {
        // Report a concurrent publication before a source-dependent validation error.
        check_current()?;
    }
    let prepared = prepared?;
    let actual = prepared.reference_revision.ok_or_else(|| {
        AppServiceError::invalid_request("this condition preview does not use reference data")
    })?;
    check_reference_revision(expected, actual)?;
    Ok(prepared)
}

fn commit(
    service: &AtlasAppService,
    prepared: Prepared,
    intent: &serde_json::Value,
) -> AppServiceResult<atlas_local_state::EncounterEventReceipt> {
    EncounterEvent {
        condition_sources: &[(
            &prepared.consequences.participant_key,
            &prepared.source_conditions,
        )],
        encounter_key: &prepared.encounter_key,
        request_id: &prepared.request_id,
        intent,
        expected_revision: prepared.expected_revision,
        reference_revision: prepared.reference_revision,
        participant_revision: None,
    }
    .commit(service, prepared.consequences.changes)
}

fn preview(prepared: Prepared) -> ConditionEventPreviewView {
    let mut consequences = vec![];
    if let Some((participant_key, reason)) = prepared.prone_prevented {
        consequences.push(ConditionEventConsequenceView::PronePrevented {
            participant_key,
            reason,
        });
    }
    consequences.extend(prepared.consequences.effects.into_iter().map(|effect| {
        let participant_key = prepared.consequences.participant_key.clone();
        match effect {
            ConditionConsequence::StunnedActionsLost {
                before,
                after,
                stunned_after,
            } => ConditionEventConsequenceView::StunnedActionsLost {
                participant_key,
                before,
                after,
                stunned_after,
            },
            ConditionConsequence::DirectHpLoss(amount) => {
                ConditionEventConsequenceView::DirectHpLoss {
                    participant_key,
                    amount,
                }
            }
            ConditionConsequence::BecomeProne => {
                ConditionEventConsequenceView::BecomeProne { participant_key }
            }
            ConditionConsequence::DropHeldItems => {
                ConditionEventConsequenceView::DropHeldItems { participant_key }
            }
            ConditionConsequence::DrainedLevelRequired(magnitude_increase) => {
                ConditionEventConsequenceView::DrainedLevelRequired {
                    participant_key,
                    magnitude_increase,
                }
            }
        }
    }));
    ConditionEventPreviewView {
        persistent_precedence: prepared.persistent_precedence,
        hp_change: prepared.consequences.hp_change,
        encounter_key: prepared.encounter_key,
        encounter_revision: prepared.expected_revision,
        reference_revision: prepared.reference_revision,
        consequences,
    }
}
fn prepare_add(
    service: &AtlasAppService,
    target: Target<'_>,
    participant_key: &str,
    request: AddEncounterParticipantConditionRequest,
) -> AppServiceResult<Prepared> {
    let snapshot = target.snapshot(service, request.expected_encounter_revision)?;
    let subject = if request.condition_ref.is_none() {
        custom_condition_subject(&snapshot, participant_key)?
    } else {
        workflow::condition_subject_context(
            service,
            &custom_condition_subject(&snapshot, participant_key)?.participant,
        )?
    };
    let (condition, reference_revision) =
        workflow::prepare_condition_input(service, request.condition_ref, request.name)?;
    let reference_revision =
        preparation_reference_revision(subject.reference_revision, reference_revision)?;
    workflow::validate_condition_subject(
        &subject,
        condition.key.as_deref(),
        request.immunity_override,
    )?;
    let scope = workflow::condition_scope_input(request.scope, &snapshot)?;
    let extra_action = workflow::condition_extra_action_input(request.extra_action)?;
    workflow::validate_condition_parameters(condition.key.as_deref(), &scope, &extra_action)?;
    validate_value(
        condition.key.as_deref(),
        request.value,
        request.duration.is_some(),
    )?;
    let mut parameters = parameters_input(
        request.parameters,
        condition.key.as_deref(),
        &snapshot,
        participant_key,
        None,
        &request.request_id,
    )?;
    hydrate_broken_threshold(&mut parameters, &subject.facts, request.immunity_override)?;
    let origin = origin_input(
        request.origin,
        &request.request_id,
        request.source_participant_key.as_deref(),
        &snapshot,
    )?;
    if let Some(source) = request.source_participant_key.as_deref()
        && !snapshot.participants.iter().any(|p| {
            p.participant_key == source
                && p.participant_kind != atlas_local_state::ParticipantKind::InitiativeEntry
        })
    {
        return Err(AppServiceError::invalid_request(
            "Choose an actor as the condition source",
        ));
    }
    let input = atlas_local_state::AddEncounterParticipantCondition {
        participant_key: participant_key.to_owned(),
        condition_key: condition.key,
        name: condition.name,
        value: request.value,
        source_participant_key: request.source_participant_key,
        scope,
        extra_action,
        immunity_override: request.immunity_override,
        parameters,
        origin: Some(origin),
        duration: timing::duration_input(request.duration, None, &snapshot)?,
        note: request.note,
    };
    let prone_prevented = prone_exception(&subject, request.decisions.keep_upright);
    let change = ConditionEventChange::Add(input);
    let (persistent_precedence, selection) = super::rules::persistent_damage::prepare_precedence(
        &subject.participant,
        &change,
        request.decisions.persistent_precedence.as_deref(),
    )?;
    let mut consequences = plan_condition_change(
        &subject.participant,
        &subject.source_conditions,
        change,
        request.event_intent == ConditionEventIntentView::Apply,
        prone_prevented.is_some(),
        subject.level,
        &request.request_id,
    )?;
    if request.event_intent == ConditionEventIntentView::Apply
        && snapshot.encounter.current_turn_participant_key.as_deref()
            == Some(subject.participant.participant_key.as_str())
    {
        super::rules::stunned_arrival::apply(
            &subject.participant,
            &subject.source_conditions,
            &mut consequences,
        )?;
    }
    consequences.changes.precedence_changes.extend(selection);
    Ok(Prepared {
        source_conditions: subject.source_conditions,
        persistent_precedence,
        encounter_key: snapshot.encounter.encounter_key,
        request_id: request.request_id,
        expected_revision: request.expected_encounter_revision,
        reference_revision,
        consequences,
        prone_prevented,
    })
}
fn prepare_update(
    service: &AtlasAppService,
    target: Target<'_>,
    participant_key: &str,
    condition_id: i64,
    request: UpdateEncounterParticipantConditionRequest,
) -> AppServiceResult<Prepared> {
    let snapshot = target.snapshot(service, request.expected_encounter_revision)?;
    let existing = workflow::condition_in_snapshot(&snapshot, participant_key, condition_id)?;
    let subject = if request.condition_ref.is_none() && existing.condition_key.is_none() {
        custom_condition_subject(&snapshot, participant_key)?
    } else {
        workflow::condition_subject_context(
            service,
            &custom_condition_subject(&snapshot, participant_key)?.participant,
        )?
    };
    let (condition, reference_revision) = if let Some(reference) = request.condition_ref {
        workflow::prepare_condition_input(service, Some(reference), None)?
    } else {
        (
            workflow::ConditionInput {
                key: existing.condition_key.clone(),
                name: request
                    .name
                    .as_deref()
                    .unwrap_or(&existing.name)
                    .trim()
                    .into(),
            },
            None,
        )
    };
    if condition.name.is_empty() {
        return Err(AppServiceError::invalid_request(
            "condition name must not be empty",
        ));
    }
    let reference_revision =
        preparation_reference_revision(subject.reference_revision, reference_revision)?;
    let immunity_override = request
        .immunity_override
        .unwrap_or(existing.immunity_override);
    if request.event_intent == ConditionEventIntentView::Apply
        || condition.key != existing.condition_key
        || immunity_override != existing.immunity_override
    {
        workflow::validate_condition_subject(
            &subject,
            condition.key.as_deref(),
            immunity_override,
        )?;
    }
    let scope = match request.scope {
        Some(scope) => workflow::condition_scope_input(scope, &snapshot)?,
        None => existing.scope.clone(),
    };
    let extra_action = match request.extra_action {
        Some(action) => workflow::condition_extra_action_input(action)?,
        None => existing.extra_action.clone(),
    };
    workflow::validate_condition_parameters(condition.key.as_deref(), &scope, &extra_action)?;
    let value = request.value.unwrap_or(existing.value);
    let has_duration = request
        .duration
        .as_ref()
        .map_or(existing.duration.is_some(), Option::is_some);
    // Legacy unknown magnitudes remain editable until a caller supplies a new value.
    if !(request.value.is_none()
        && existing.value.is_none()
        && existing.condition_key == condition.key)
    {
        validate_value(condition.key.as_deref(), value, has_duration)?;
    }
    let same_rule = condition_rule_for_key(condition.key.as_deref())
        == condition_rule_for_key(existing.condition_key.as_deref());
    let parameters = match request.parameters {
        None if same_rule => existing.parameters.clone(),
        None if existing.parameters != ConditionParameters::None => {
            return Err(AppServiceError::invalid_request(
                "Specify parameters when changing this condition's rule",
            ));
        }
        input => {
            let mut parameters = parameters_input(
                input.unwrap_or_default(),
                condition.key.as_deref(),
                &snapshot,
                participant_key,
                Some(&existing),
                &request.request_id,
            )?;
            hydrate_broken_threshold(&mut parameters, &subject.facts, immunity_override)?;
            parameters
        }
    };
    let source_changed = request.source_participant_key.is_some();
    let source_participant_key = request
        .source_participant_key
        .unwrap_or_else(|| existing.source_participant_key.clone());
    let mut origin = if let Some(provided) = request.origin {
        let prior = existing.origin.as_ref().ok_or_else(|| {
            AppServiceError::invalid_request("this condition has no recorded application origin")
        })?;
        if prior.application_id != provided.application_id
            || prior.grant_slot != provided.grant_slot
        {
            return Err(AppServiceError::invalid_request(
                "condition application identity cannot be changed",
            ));
        }
        Some(origin_input(
            Some(provided),
            &request.request_id,
            source_participant_key.as_deref(),
            &snapshot,
        )?)
    } else {
        existing.origin.clone()
    };
    if source_changed && let Some(origin) = &mut origin {
        origin.participant_key = source_participant_key.clone();
    }
    if let Some(source) = source_participant_key.as_deref()
        && !snapshot.participants.iter().any(|p| {
            p.participant_key == source
                && p.participant_kind != atlas_local_state::ParticipantKind::InitiativeEntry
        })
    {
        return Err(AppServiceError::invalid_request(
            "Choose an actor as the condition source",
        ));
    }
    let input = atlas_local_state::UpdateEncounterParticipantCondition {
        expected_encounter_revision: request.expected_encounter_revision,
        participant_key: participant_key.into(),
        condition_id,
        condition_key: condition.key,
        name: condition.name,
        value,
        source_participant_key,
        scope,
        extra_action,
        immunity_override,
        parameters,
        origin,
        duration: match request.duration {
            Some(edit) => timing::duration_input(edit, existing.duration.as_ref(), &snapshot)?,
            None => existing.duration,
        },
        note: request.note.unwrap_or(existing.note),
    };
    let prone_prevented = prone_exception(&subject, request.decisions.keep_upright);
    let change = ConditionEventChange::Replace(input);
    let (persistent_precedence, selection) = super::rules::persistent_damage::prepare_precedence(
        &subject.participant,
        &change,
        request.decisions.persistent_precedence.as_deref(),
    )?;
    let mut consequences = plan_condition_change(
        &subject.participant,
        &subject.source_conditions,
        change,
        request.event_intent == ConditionEventIntentView::Apply,
        prone_prevented.is_some(),
        subject.level,
        &request.request_id,
    )?;
    if request.event_intent == ConditionEventIntentView::Apply
        && snapshot.encounter.current_turn_participant_key.as_deref()
            == Some(subject.participant.participant_key.as_str())
    {
        super::rules::stunned_arrival::apply(
            &subject.participant,
            &subject.source_conditions,
            &mut consequences,
        )?;
    }
    consequences.changes.precedence_changes.extend(selection);
    Ok(Prepared {
        source_conditions: subject.source_conditions,
        persistent_precedence,
        encounter_key: snapshot.encounter.encounter_key,
        request_id: request.request_id,
        expected_revision: request.expected_encounter_revision,
        reference_revision,
        consequences,
        prone_prevented,
    })
}
fn validate_value(
    key: Option<&str>,
    value: Option<i64>,
    has_duration: bool,
) -> AppServiceResult<()> {
    let rule = condition_rule_for_key(key);
    if key
        .and_then(super::conditions::modeled_condition_by_ref)
        .is_some_and(|condition| condition.has_value)
        && rule != Some(ConditionRule::Stunned)
        && value.is_none()
    {
        return Err(AppServiceError::invalid_request(
            "condition requires a positive value",
        ));
    }
    if value.is_some_and(|v| v < 1) {
        return Err(AppServiceError::invalid_request(
            "condition value must be positive",
        ));
    }
    if value.is_some_and(|v| v > 9_007_199_254_740_991) {
        return Err(AppServiceError::invalid_request(
            "condition value must be a safe integer",
        ));
    }
    if rule == Some(ConditionRule::Stunned) && value.is_some() && has_duration {
        return Err(AppServiceError::invalid_request(
            "Stunned uses an action value or a duration",
        ));
    }
    Ok(())
}
fn origin_input(
    input: Option<ConditionOriginView>,
    request_id: &str,
    source: Option<&str>,
    snapshot: &EncounterWithParticipants,
) -> AppServiceResult<ConditionOrigin> {
    let origin = match input {
        Some(input) => ConditionOrigin {
            application_id: input.application_id,
            grant_slot: input.grant_slot,
            participant_key: input.participant_key,
            record_key: input.record_key,
            activity_id: input.activity_id,
            artifact_generation: input.artifact_generation,
        },
        None => ConditionOrigin {
            application_id: request_id.into(),
            grant_slot: "condition".into(),
            participant_key: source.map(str::to_owned),
            record_key: None,
            activity_id: None,
            artifact_generation: None,
        },
    };
    if origin.application_id.trim().is_empty() || origin.grant_slot.trim().is_empty() {
        return Err(AppServiceError::invalid_request(
            "condition origin requires an application and grant identity",
        ));
    }
    if origin.participant_key.as_ref().is_some_and(|key| {
        !snapshot
            .participants
            .iter()
            .any(|p| &p.participant_key == key)
    }) {
        return Err(AppServiceError::invalid_request(
            "condition origin participant must belong to this encounter",
        ));
    }
    Ok(origin)
}
fn parameters_input(
    input: ConditionParametersInputView,
    key: Option<&str>,
    snapshot: &EncounterWithParticipants,
    participant_key: &str,
    existing: Option<&atlas_local_state::EncounterParticipantCondition>,
    request_id: &str,
) -> AppServiceResult<ConditionParameters> {
    let rule = condition_rule_for_key(key);
    if matches!(
        rule,
        Some(
            ConditionRule::Helpful
                | ConditionRule::Friendly
                | ConditionRule::Indifferent
                | ConditionRule::Unfriendly
                | ConditionRule::Hostile
        )
    ) {
        return match input {
            ConditionParametersInputView::Attitude | ConditionParametersInputView::None => {
                Ok(ConditionParameters::Attitude)
            }
            _ => Err(AppServiceError::invalid_request(
                "These parameters do not apply to an attitude condition",
            )),
        };
    }
    match (rule, input) {
        (Some(ConditionRule::Fleeing), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Fleeing { subject: None })
        }
        (Some(ConditionRule::Fleeing), ConditionParametersInputView::Fleeing { subject }) => {
            let subject = subject
                .map(|subject| match subject {
                    ConditionSubjectView::Participant { participant_key } => {
                        if !snapshot.participants.iter().any(|participant| {
                            participant.participant_key == participant_key
                                && participant.participant_kind
                                    != atlas_local_state::ParticipantKind::InitiativeEntry
                        }) {
                            return Err(AppServiceError::invalid_request(
                                "Choose a source of flight in this encounter",
                            ));
                        }
                        Ok(atlas_local_state::ConditionSubject::Participant { participant_key })
                    }
                    ConditionSubjectView::Other { description } => {
                        let description = description.trim();
                        if description.is_empty() || description.chars().count() > 512 {
                            return Err(AppServiceError::invalid_request(
                                "Name the source of flight in 1 to 512 characters",
                            ));
                        }
                        Ok(atlas_local_state::ConditionSubject::Other {
                            description: description.into(),
                        })
                    }
                })
                .transpose()?;
            Ok(ConditionParameters::Fleeing { subject })
        }
        (Some(ConditionRule::Fascinated), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Fascinated { subject: None })
        }
        (Some(ConditionRule::Fascinated), ConditionParametersInputView::Fascinated { subject }) => {
            let subject = subject
                .map(|subject| match subject {
                    ConditionSubjectView::Participant { participant_key } => {
                        if !snapshot.participants.iter().any(|participant| {
                            participant.participant_key == participant_key
                                && participant.participant_kind
                                    != atlas_local_state::ParticipantKind::InitiativeEntry
                        }) {
                            return Err(AppServiceError::invalid_request(
                                "Choose a fascination subject in this encounter",
                            ));
                        }
                        Ok(atlas_local_state::ConditionSubject::Participant { participant_key })
                    }
                    ConditionSubjectView::Other { description } => {
                        let description = description.trim();
                        if description.is_empty() || description.chars().count() > 512 {
                            return Err(AppServiceError::invalid_request(
                                "Name the fascination subject in 1 to 512 characters",
                            ));
                        }
                        Ok(atlas_local_state::ConditionSubject::Other {
                            description: description.into(),
                        })
                    }
                })
                .transpose()?;
            Ok(ConditionParameters::Fascinated { subject })
        }
        (Some(ConditionRule::Frightened), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Frightened {
                recovery: atlas_local_state::FrightenedRecovery::EndTurn { minimum: 0 },
            })
        }
        (
            Some(ConditionRule::Frightened),
            ConditionParametersInputView::Frightened { recovery },
        ) => Ok(ConditionParameters::Frightened {
            recovery: match recovery {
                FrightenedRecoveryView::EndTurn { minimum } if minimum >= 0 => {
                    atlas_local_state::FrightenedRecovery::EndTurn { minimum }
                }
                FrightenedRecoveryView::EndTurn { .. } => {
                    return Err(AppServiceError::invalid_request(
                        "Frightened minimum must be nonnegative",
                    ));
                }
                FrightenedRecoveryView::Held => atlas_local_state::FrightenedRecovery::Held,
                FrightenedRecoveryView::SourceDependent => {
                    atlas_local_state::FrightenedRecovery::SourceDependent
                }
            },
        }),
        (Some(ConditionRule::Broken), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Broken { threshold: None })
        }
        (Some(ConditionRule::Broken), ConditionParametersInputView::Broken { threshold }) => {
            if threshold.is_some_and(|value| value < 0) {
                return Err(AppServiceError::invalid_request(
                    "Broken threshold must be nonnegative",
                ));
            }
            Ok(ConditionParameters::Broken { threshold })
        }
        (
            Some(ConditionRule::PersistentDamage),
            ConditionParametersInputView::PersistentDamage {
                formula,
                damage_type,
                multiplier,
                recovery,
            },
        ) => {
            let formula = formula
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
            let damage_type = damage_type.filter(|value| !value.is_empty());
            if formula.as_ref().is_some_and(|value| value.len() > 512) {
                return Err(AppServiceError::invalid_request(
                    "Damage formula is too long",
                ));
            }
            if damage_type.as_ref().is_some_and(|value| {
                !super::conditions::condition_catalog()
                    .damage_types
                    .iter()
                    .any(|kind| &kind.value == value)
            }) {
                return Err(AppServiceError::invalid_request(
                    "select a supported damage type",
                ));
            }
            let multiplier = match multiplier {
                DamageMultiplierView::Normal => atlas_local_state::DamageMultiplier::Normal,
                DamageMultiplierView::Double => atlas_local_state::DamageMultiplier::Double,
                DamageMultiplierView::Half => atlas_local_state::DamageMultiplier::Half,
            };
            let recovery = match recovery {
                PersistentRecoveryView::Standard => atlas_local_state::PersistentRecovery::Standard,
                PersistentRecoveryView::Specified { dc } if (1..=100).contains(&dc) => {
                    atlas_local_state::PersistentRecovery::Specified { dc }
                }
                PersistentRecoveryView::Specified { .. } => {
                    return Err(AppServiceError::invalid_request(
                        "recovery DC must be between 1 and 100",
                    ));
                }
                PersistentRecoveryView::SourceDependent => {
                    atlas_local_state::PersistentRecovery::SourceDependent
                }
            };
            let (Some(formula), Some(damage_type)) = (&formula, &damage_type) else {
                return Ok(ConditionParameters::PersistentDamageReminder {
                    formula,
                    damage_type,
                    multiplier,
                    recovery,
                });
            };
            atlas_dice::prepare(formula)
                .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
            let canonical_episode = snapshot
                .participants
                .iter()
                .find(|p| p.participant_key == participant_key)
                .and_then(|p| {
                    p.conditions
                        .iter()
                        .filter(|c| existing.is_none_or(|old| old.condition_id != c.condition_id))
                        .find_map(|c| match &c.parameters {
                            ConditionParameters::PersistentDamage {
                                damage_type: kind,
                                episode_id,
                                ..
                            } if kind == damage_type => Some(episode_id.clone()),
                            _ => None,
                        })
                })
                .or_else(|| {
                    existing.and_then(|c| match &c.parameters {
                        ConditionParameters::PersistentDamage {
                            damage_type: kind,
                            episode_id,
                            ..
                        } if kind == damage_type => Some(episode_id.clone()),
                        _ => None,
                    })
                })
                .unwrap_or_else(|| format!("{request_id}:{damage_type}"));
            Ok(ConditionParameters::PersistentDamage {
                formula: formula.clone(),
                damage_type: damage_type.clone(),
                multiplier,
                recovery,
                episode_id: canonical_episode,
            })
        }
        (Some(ConditionRule::PersistentDamage), _) => Err(AppServiceError::invalid_request(
            "Persistent Damage requires a damage formula and type",
        )),
        (Some(ConditionRule::Sickened), ConditionParametersInputView::Sickened { recovery_dc }) => {
            if recovery_dc.is_some_and(|dc| dc < 1) {
                return Err(AppServiceError::invalid_request(
                    "recovery DC must be positive",
                ));
            }
            Ok(ConditionParameters::Sickened { recovery_dc })
        }
        (Some(ConditionRule::Sickened), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Sickened { recovery_dc: None })
        }
        (
            Some(ConditionRule::Unconscious),
            ConditionParametersInputView::Unconscious { waking },
        ) => Ok(ConditionParameters::Unconscious {
            waking: match waking {
                WakingRuleView::Normal => atlas_local_state::WakingRule::Normal,
                WakingRuleView::SourceControlled => atlas_local_state::WakingRule::SourceControlled,
            },
        }),
        (Some(ConditionRule::Unconscious), ConditionParametersInputView::None) => {
            Ok(ConditionParameters::Unconscious {
                waking: atlas_local_state::WakingRule::Normal,
            })
        }
        (_, ConditionParametersInputView::None) => Ok(ConditionParameters::None),
        _ => Err(AppServiceError::invalid_request(
            "condition parameters do not match the selected condition",
        )),
    }
}

pub(super) fn prone_exception(
    subject: &workflow::ConditionSubjectContext,
    keep_upright: bool,
) -> Option<(String, String)> {
    if keep_upright {
        return Some((
            subject.participant.participant_key.clone(),
            "Kept upright by explicit table decision.".into(),
        ));
    }
    let prone = super::conditions::modeled_condition_by_rule(ConditionRule::Prone)?;
    match super::rules::condition_applicability(
        prone,
        &subject.participant,
        &subject.facts,
        &subject.source_conditions,
    ) {
        Some(EncounterConditionEligibilityView::Immune { reason }) => {
            Some((subject.participant.participant_key.clone(), reason))
        }
        _ => None,
    }
}

fn hydrate_broken_threshold(
    parameters: &mut ConditionParameters,
    facts: &super::rules::ConditionApplicabilityFacts,
    immunity_override: bool,
) -> AppServiceResult<()> {
    if let ConditionParameters::Broken { threshold } = parameters {
        if facts.broken_threshold_known_absent && !immunity_override {
            return Err(AppServiceError::invalid_request(
                "This object has no Broken Threshold",
            ));
        }
        let source = facts
            .broken_threshold
            .as_ref()
            .and_then(serde_json::Number::as_i64);
        if source.is_some() && threshold.is_some() && source != *threshold {
            return Err(AppServiceError::invalid_request(
                "The entered Broken Threshold differs from the source",
            ));
        }
        *threshold = source.or(*threshold);
    }
    Ok(())
}

fn custom_condition_subject(
    snapshot: &EncounterWithParticipants,
    participant_key: &str,
) -> AppServiceResult<workflow::ConditionSubjectContext> {
    let participant = snapshot
        .participants
        .iter()
        .find(|participant| participant.participant_key == participant_key)
        .cloned()
        .ok_or_else(|| {
            AppServiceError::new(
                AppErrorCode::EncounterParticipantNotFound,
                "Encounter participant was not found",
            )
        })?;
    Ok(workflow::ConditionSubjectContext::from_saved(&participant))
}

#[cfg(test)]
mod lifecycle_event_tests {
    use super::*;
    fn fixture() -> (AtlasAppService, String, String) {
        let worker = crate::test_support::encounter_fixture_worker().worker;
        let encounter = worker
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Lifecycle".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter;
        worker
            .seed_linked_pc(&encounter.encounter_key, "PC", Some(10), Some(10), None)
            .unwrap();
        let detail = worker.encounter(&encounter.encounter_key).unwrap();
        let participant = detail.participants[0].participant_key.clone();
        (worker, encounter.encounter_key, participant)
    }
    fn add(
        worker: &AtlasAppService,
        key: &str,
        participant: &str,
        rule: ConditionRule,
        id: &str,
        value: Option<i64>,
        intent: ConditionEventIntentView,
    ) {
        let request = condition_request(
            worker.encounter(key).unwrap().revision,
            rule,
            id,
            value,
            intent,
        );
        worker
            .add_encounter_participant_condition(key, participant, request)
            .unwrap();
    }

    fn condition_request(
        revision: i64,
        rule: ConditionRule,
        id: &str,
        value: Option<i64>,
        intent: ConditionEventIntentView,
    ) -> AddEncounterParticipantConditionRequest {
        let definition = super::super::conditions::modeled_condition_by_rule(rule).unwrap();
        AddEncounterParticipantConditionRequest {
            expected_reference_revision: None,
            request_id: id.into(),
            expected_encounter_revision: revision,
            event_intent: intent,
            decisions: Default::default(),
            condition_ref: Some(definition.condition_ref.into()),
            name: None,
            value,
            source_participant_key: None,
            scope: Default::default(),
            extra_action: Default::default(),
            immunity_override: false,
            parameters: Default::default(),
            origin: None,
            duration: None,
            note: None,
        }
    }
    #[test]
    fn note_correction_preserves_a_condition_after_its_subject_becomes_immune() {
        use atlas_search::test_support::{input, record};
        use serde_json::json;

        let fixture = crate::test_support::encounter_fixture_worker();
        let worker = &fixture.worker;
        let encounter = worker
            .create_encounter(serde_json::from_value(json!({"name": "Immunity change"})).unwrap())
            .unwrap()
            .encounter;
        let key = &encounter.encounter_key;
        worker
            .add_encounter_record_participant(
                key,
                serde_json::from_value(json!({
                    "request_id": "subject", "record_ref": "actors:testCreature1000", "quantity": 1
                }))
                .unwrap(),
            )
            .unwrap();
        let detail = worker.encounter(key).unwrap();
        let participant = &detail.participants[0].participant_key;
        add(
            worker,
            key,
            participant,
            ConditionRule::Drained,
            "initial",
            Some(1),
            ConditionEventIntentView::Apply,
        );
        let saved = worker.encounter(key).unwrap();
        let condition_id = saved.participants[0].conditions[0].condition_id;
        let updated = input(
            vec![record(
                "actors",
                "Actor",
                json!({
                    "_id": "testCreature1000", "type": "npc", "name": "Immune creature",
                    "system": {
                        "details": {"level": {"value": 5}},
                        "attributes": {"hp": {"max": 60}, "immunities": [{"type": "drained"}]}
                    }
                }),
            )],
            false,
        );
        crate::test_support::publish_input(worker.workspace_path(), &updated).unwrap();

        let update: UpdateEncounterParticipantConditionRequest = serde_json::from_value(json!({
            "request_id": "correct-note", "expected_encounter_revision": saved.revision,
            "note": "Revised note"
        }))
        .unwrap();
        let mut apply = update.clone();
        apply.event_intent = ConditionEventIntentView::Apply;
        let error = worker
            .preview_encounter_condition_update(key, participant, condition_id, apply)
            .unwrap_err();
        assert!(error.into_app_error().message.contains("Immune to drained"));
        worker
            .update_encounter_participant_condition(key, participant, condition_id, update)
            .unwrap();
        let updated = worker.encounter(key).unwrap();
        let subject = &updated.participants[0];
        assert_eq!(subject.current_hp, saved.participants[0].current_hp);
        assert_eq!(subject.conditions[0].note.as_deref(), Some("Revised note"));
        assert!(!subject.conditions[0].immunity_override);
    }
    #[test]
    fn stale_drained_preview_blocks_save_without_an_encounter_edit() {
        use atlas_search::test_support::{input, record};
        use serde_json::json;

        let f = crate::test_support::encounter_fixture_worker();
        let worker = &f.worker;
        let key = worker
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Drained preview".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
            .encounter_key;
        worker
            .add_encounter_record_participant(
                &key,
                AddEncounterRecordParticipantRequest {
                    request_id: crate::test_support::next_request_id(),
                    creature_scenario: None,
                    record_ref: "actors:testCreature1000".into(),
                    quantity: 1,
                    initiative: None,
                    participant_variant: None,
                },
            )
            .unwrap();
        let before = worker.encounter(&key).unwrap();
        let participant = &before.participants[0].participant_key;
        let drained =
            super::super::conditions::modeled_condition_by_rule(ConditionRule::Drained).unwrap();
        let mut request: AddEncounterParticipantConditionRequest = serde_json::from_value(json!({
            "request_id": "apply-drained",
            "expected_encounter_revision": before.revision,
            "condition_ref": drained.condition_ref,
            "value": 2,
        }))
        .unwrap();
        let old = worker
            .preview_encounter_condition_add(&key, participant, request.clone())
            .unwrap();
        assert_eq!(old.hp_change.unwrap().current_after, Some(50));

        let publish_level = |level| {
            let updated = input(
                vec![record(
                    "actors",
                    "Actor",
                    json!({"_id":"testCreature1000","type":"npc","name":"Updated creature","system":{"details":{"level":{"value":level}},"attributes":{"adjustment":null,"hp":{"max":60}}}}),
                )],
                false,
            );
            crate::test_support::publish_input(worker.workspace_path(), &updated).unwrap();
        };
        publish_level(6);
        let unchanged = worker.encounter(&key).unwrap();
        assert_eq!(unchanged.revision, before.revision);
        request.expected_reference_revision = Some(old.reference_revision.unwrap());
        let stale = worker
            .add_encounter_participant_condition(&key, participant, request.clone())
            .unwrap_err();
        assert_eq!(
            stale.into_app_error().code,
            AppErrorCode::ArtifactGenerationChanged
        );
        let unchanged = worker.encounter(&key).unwrap();
        assert_eq!(unchanged.revision, before.revision);
        assert_eq!(unchanged.participants[0].current_hp, Some(60));
        assert!(unchanged.participants[0].conditions.is_empty());

        request.expected_reference_revision = None;
        let fresh = worker
            .preview_encounter_condition_add(&key, participant, request.clone())
            .unwrap();
        assert_eq!(fresh.hp_change.unwrap().current_after, Some(48));

        request.expected_reference_revision = Some(fresh.reference_revision.unwrap());
        assert_ne!(request.expected_reference_revision, old.reference_revision);
        worker
            .add_encounter_participant_condition(&key, participant, request.clone())
            .unwrap();
        let saved = worker.encounter(&key).unwrap();
        assert_eq!(saved.participants[0].current_hp, Some(48));

        let condition_id = saved.participants[0].conditions[0].condition_id;
        let mut update: UpdateEncounterParticipantConditionRequest =
            serde_json::from_value(json!({
                "request_id": "update-drained",
                "expected_encounter_revision": saved.revision,
                "name": "Drained",
                "value": 3,
            }))
            .unwrap();
        let update_preview = worker
            .preview_encounter_condition_update(&key, participant, condition_id, update.clone())
            .unwrap();
        update.expected_reference_revision = Some(update_preview.reference_revision.unwrap());

        publish_level(7);
        worker
            .add_encounter_participant_condition(&key, participant, request.clone())
            .unwrap();
        request.expected_reference_revision = None;
        worker
            .add_encounter_participant_condition(&key, participant, request)
            .unwrap();
        let stale_update = worker
            .update_encounter_participant_condition(&key, participant, condition_id, update)
            .unwrap_err();
        assert_eq!(
            stale_update.into_app_error().code,
            AppErrorCode::ArtifactGenerationChanged
        );
        let replayed = worker.encounter(&key).unwrap();
        assert_eq!(replayed.revision, saved.revision);
        assert_eq!(replayed.participants[0].current_hp, Some(48));
    }

    #[test]
    fn unsafe_condition_values_are_rejected_before_persistence() {
        let (worker, key, participant) = fixture();
        let before = worker.encounter(&key).unwrap();
        for value in [9_007_199_254_740_992, i64::MAX] {
            let request = condition_request(
                before.revision,
                ConditionRule::Frightened,
                &format!("unsafe-value-{value}"),
                Some(value),
                ConditionEventIntentView::Apply,
            );
            let error = worker
                .add_encounter_participant_condition(&key, &participant, request)
                .unwrap_err();
            assert_eq!(
                error.app_error().code,
                AppErrorCode::InvalidRequest,
                "{value}"
            );
            assert!(
                error.app_error().message.contains("safe integer"),
                "{value}: {error}"
            );
            let after = worker.encounter(&key).unwrap();
            assert_eq!(after.revision, before.revision);
            assert!(after.participants[0].conditions.is_empty());
        }
    }
    #[test]
    fn repeated_and_detached_drained_losses_remain_separate_from_the_hp_queue() {
        let (worker, key, participant) = fixture();
        let losses = || {
            worker
                .pending_encounter_condition_consequences(&key, None)
                .unwrap()
        };
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Drained,
            "first",
            Some(1),
            ConditionEventIntentView::Apply,
        );
        let single = losses();
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].magnitude_increase, 1);
        assert_eq!(
            single[0].display_condition_id,
            Some(worker.encounter(&key).unwrap().participants[0].conditions[0].condition_id)
        );
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Drained,
            "second",
            Some(3),
            ConditionEventIntentView::Apply,
        );
        let repeated = losses();
        assert_eq!(repeated.len(), 2);
        let mut increments = repeated
            .iter()
            .map(|row| row.magnitude_increase)
            .collect::<Vec<_>>();
        increments.sort_unstable();
        assert_eq!(increments, [1, 2]);
        assert_ne!(repeated[0].consequence_key, repeated[1].consequence_key);
        assert!(
            repeated
                .iter()
                .all(|loss| loss.display_condition_id.is_none())
        );
        let rows = worker
            .encounter(&key)
            .unwrap()
            .participants
            .remove(0)
            .conditions;
        for row in rows {
            worker
                .remove_encounter_participant_condition(
                    &key,
                    &participant,
                    row.condition_id,
                    RemoveEncounterParticipantConditionRequest {
                        request_id: format!("detach-{}", row.condition_id),
                        expected_encounter_revision: worker
                            .encounter_revision(&key)
                            .unwrap()
                            .revision,
                        intent: ConditionRemovalIntentView::RemoveEffect,
                    },
                )
                .unwrap();
        }
        assert_eq!(losses(), repeated);
        assert!(
            worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn missing_level_defers_drained_loss_and_resolution_retry_never_charges_twice() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Drained,
            "drained",
            Some(2),
            ConditionEventIntentView::Apply,
        );
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].current_hp,
            Some(10)
        );
        let pending = worker
            .pending_encounter_condition_consequences(&key, None)
            .unwrap();
        assert_eq!(pending.len(), 1);
        let request = ResolveDrainedConsequenceRequest {
            apply_hp_loss: true,
            request_id: "resolve-drained".into(),
            expected_encounter_revision: worker.encounter(&key).unwrap().revision,
            consequence_key: pending[0].consequence_key.clone(),
            level: 3,
        };
        worker
            .resolve_encounter_drained_consequence(&key, request.clone())
            .unwrap();
        worker
            .resolve_encounter_drained_consequence(&key, request)
            .unwrap();
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].current_hp,
            Some(4)
        );
        assert!(
            worker
                .pending_encounter_condition_consequences(&key, None)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn independent_unconscious_sources_create_one_lasting_prone_and_removal_does_not_undo_it() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Unconscious,
            "sleep-one",
            None,
            ConditionEventIntentView::Apply,
        );
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Unconscious,
            "sleep-two",
            None,
            ConditionEventIntentView::Apply,
        );
        let detail = worker.encounter(&key).unwrap();
        let rows = &detail.participants[0].conditions;
        let unconscious =
            super::super::conditions::modeled_condition_by_rule(ConditionRule::Unconscious)
                .unwrap()
                .condition_ref;
        let prone = super::super::conditions::modeled_condition_by_rule(ConditionRule::Prone)
            .unwrap()
            .condition_ref;
        assert_eq!(
            rows.iter()
                .filter(|c| c.condition_key.as_deref() == Some(prone))
                .count(),
            1
        );
        let id = rows
            .iter()
            .find(|c| c.condition_key.as_deref() == Some(unconscious))
            .unwrap()
            .condition_id;
        worker
            .remove_encounter_participant_condition(
                &key,
                &participant,
                id,
                RemoveEncounterParticipantConditionRequest {
                    request_id: "remove-sleep".into(),
                    expected_encounter_revision: detail.revision,
                    intent: ConditionRemovalIntentView::RemoveEffect,
                },
            )
            .unwrap();
        let detail = worker.encounter(&key).unwrap();
        let rows = &detail.participants[0].conditions;
        assert_eq!(
            rows.iter()
                .filter(|c| c.condition_key.as_deref() == Some(unconscious))
                .count(),
            1
        );
        assert_eq!(
            rows.iter()
                .filter(|c| c.condition_key.as_deref() == Some(prone))
                .count(),
            1
        );
    }
    #[test]
    fn correcting_unconscious_does_not_replay_initial_prone() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Unconscious,
            "correct-sleep",
            None,
            ConditionEventIntentView::Correction,
        );
        let detail = worker.encounter(&key).unwrap();
        let rows = &detail.participants[0].conditions;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].condition_key.as_deref(),
            Some(ConditionRule::Unconscious.definition().record_key)
        );
    }
    #[test]
    fn applying_doomed_at_death_threshold_dies_atomically_without_an_invalid_temporary_row() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Doomed,
            "doomed-four",
            Some(4),
            ConditionEventIntentView::Apply,
        );
        let detail = worker.encounter(&key).unwrap();
        assert_eq!(detail.participants[0].mortality, MortalityStateView::Dead);
        assert!(detail.participants[0].conditions.is_empty());
    }
    #[test]
    fn drained_loss_to_zero_keeps_pending_knockout_without_repeating_the_charge() {
        let (worker, key, participant) = fixture();
        worker
            .set_encounter_life_settings(
                &key,
                &participant,
                SetEncounterLifeSettingsRequest {
                    knockout_context: None,
                    mortality: None,
                    request_id: "level".into(),
                    expected_encounter_revision: worker.encounter(&key).unwrap().revision,
                    track_dying: true,
                    level_override: Some(LevelOverrideInputView { value: Some(10) }),
                    base_death_threshold: None,
                },
            )
            .unwrap();
        let request = condition_request(
            worker.encounter(&key).unwrap().revision,
            ConditionRule::Drained,
            "drain-to-zero",
            Some(1),
            ConditionEventIntentView::Apply,
        );
        worker
            .add_encounter_participant_condition(&key, &participant, request.clone())
            .unwrap();
        let revision = worker.encounter(&key).unwrap().revision;
        worker
            .add_encounter_participant_condition(&key, &participant, request)
            .unwrap();
        assert_eq!(worker.encounter(&key).unwrap().revision, revision);
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].current_hp,
            Some(0)
        );
        assert_eq!(
            worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn actual_dying_removal_increases_wounded_but_correction_does_not() {
        for (suffix, intent, expected) in [
            ("effect", ConditionRemovalIntentView::RemoveEffect, Some(1)),
            ("correction", ConditionRemovalIntentView::Correction, None),
        ] {
            let (worker, key, participant) = fixture();
            add(
                &worker,
                &key,
                &participant,
                ConditionRule::Dying,
                "dying",
                Some(1),
                ConditionEventIntentView::Correction,
            );
            let detail = worker.encounter(&key).unwrap();
            let id = detail.participants[0].conditions[0].condition_id;
            worker
                .remove_encounter_participant_condition(
                    &key,
                    &participant,
                    id,
                    RemoveEncounterParticipantConditionRequest {
                        request_id: format!("remove-{suffix}"),
                        expected_encounter_revision: detail.revision,
                        intent,
                    },
                )
                .unwrap();
            let wounded =
                super::super::conditions::modeled_condition_by_rule(ConditionRule::Wounded)
                    .unwrap()
                    .condition_ref;
            assert_eq!(
                worker.encounter(&key).unwrap().participants[0]
                    .conditions
                    .iter()
                    .find(|condition| condition.condition_key.as_deref() == Some(wounded))
                    .map(|condition| condition.value.unwrap()),
                expected
            );
        }
    }
    #[test]
    fn pc_attitude_can_be_recorded_without_source_confirmation() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Helpful,
            "pc-attitude",
            None,
            ConditionEventIntentView::Apply,
        );
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].conditions[0].parameters,
            ConditionParametersView::Attitude
        );
    }
    #[test]
    fn unknown_numeric_sources_do_not_block_unrelated_application_or_removal() {
        for unknown_rule in [
            ConditionRule::Drained,
            ConditionRule::Dying,
            ConditionRule::Doomed,
        ] {
            let (worker, key, participant) = fixture();
            let definition =
                super::super::conditions::modeled_condition_by_rule(unknown_rule).unwrap();
            let condition = worker
                .with_write(|session| {
                    Ok(session.local_state()?.encounters().add_condition(
                        atlas_local_state::AddEncounterParticipantCondition {
                            participant_key: participant.clone(),
                            condition_key: Some(definition.condition_ref.into()),
                            name: definition.name.into(),
                            value: None,
                            source_participant_key: None,
                            scope: Default::default(),
                            extra_action: Default::default(),
                            immunity_override: false,
                            parameters: Default::default(),
                            origin: None,
                            duration: None,
                            note: None,
                        },
                    )?)
                })
                .unwrap();
            add(
                &worker,
                &key,
                &participant,
                ConditionRule::Unconscious,
                "unrelated-unconscious",
                None,
                ConditionEventIntentView::Apply,
            );
            add(
                &worker,
                &key,
                &participant,
                ConditionRule::Frightened,
                "unrelated-frightened",
                Some(2),
                ConditionEventIntentView::Apply,
            );
            let detail = worker.encounter(&key).unwrap();
            assert_eq!(detail.participants[0].current_hp, Some(10));
            assert_eq!(detail.participants[0].mortality, MortalityStateView::Alive);
            assert!(
                detail.participants[0]
                    .conditions
                    .iter()
                    .any(|row| row.condition_id == condition.condition_id && row.value.is_none())
            );
            worker
                .update_encounter_participant_condition(
                    &key,
                    &participant,
                    condition.condition_id,
                    UpdateEncounterParticipantConditionRequest {
                        expected_reference_revision: None,
                        request_id: "note-only-unknown".into(),
                        event_intent: ConditionEventIntentView::Apply,
                        decisions: Default::default(),
                        expected_encounter_revision: detail.revision,
                        condition_ref: None,
                        name: Some(definition.name.into()),
                        value: None,
                        source_participant_key: None,
                        scope: None,
                        extra_action: None,
                        immunity_override: None,
                        parameters: None,
                        origin: None,
                        duration: None,
                        note: Some(Some("Retained unknown magnitude".into())),
                    },
                )
                .unwrap();
            let edited = worker.encounter(&key).unwrap();
            let row = edited.participants[0]
                .conditions
                .iter()
                .find(|c| c.condition_id == condition.condition_id)
                .unwrap();
            assert_eq!(row.note.as_deref(), Some("Retained unknown magnitude"));
            assert_eq!(row.value, None);
            if unknown_rule == ConditionRule::Drained {
                add(
                    &worker,
                    &key,
                    &participant,
                    ConditionRule::Drained,
                    "known-stronger-drained",
                    Some(3),
                    ConditionEventIntentView::Correction,
                );
                add(
                    &worker,
                    &key,
                    &participant,
                    ConditionRule::Drained,
                    "dominated-drained",
                    Some(1),
                    ConditionEventIntentView::Apply,
                );
                let detail = worker.encounter(&key).unwrap();
                worker
                    .remove_encounter_participant_condition(
                        &key,
                        &participant,
                        condition.condition_id,
                        RemoveEncounterParticipantConditionRequest {
                            request_id: "remove-unknown-drained".into(),
                            expected_encounter_revision: detail.revision,
                            intent: ConditionRemovalIntentView::RemoveEffect,
                        },
                    )
                    .unwrap();
                assert_eq!(
                    worker.encounter(&key).unwrap().participants[0].current_hp,
                    Some(10)
                );
            }
        }
    }
    #[test]
    fn fascinated_subject_is_typed_scoped_and_independent_of_causal_origin() {
        let (worker, key, participant) = fixture();
        worker
            .seed_linked_pc(&key, "Originator", None, None, None)
            .unwrap();
        let origin = worker.encounter(&key).unwrap().participants[1]
            .participant_key
            .clone();
        let definition =
            super::super::conditions::modeled_condition_by_rule(ConditionRule::Fascinated).unwrap();
        let request = |id: &str, parameters| AddEncounterParticipantConditionRequest {
            expected_reference_revision: None,
            request_id: id.into(),
            expected_encounter_revision: worker.encounter(&key).unwrap().revision,
            event_intent: ConditionEventIntentView::Apply,
            decisions: Default::default(),
            condition_ref: Some(definition.condition_ref.into()),
            name: None,
            value: None,
            source_participant_key: Some(origin.clone()),
            scope: Default::default(),
            extra_action: Default::default(),
            immunity_override: false,
            parameters,
            origin: None,
            duration: None,
            note: None,
        };
        assert!(
            worker
                .add_encounter_participant_condition(
                    &key,
                    &participant,
                    request(
                        "outside-subject",
                        ConditionParametersInputView::Fascinated {
                            subject: Some(ConditionSubjectView::Participant {
                                participant_key: "other-encounter".into()
                            })
                        }
                    )
                )
                .is_err()
        );
        assert!(
            worker
                .add_encounter_participant_condition(
                    &key,
                    &participant,
                    request(
                        "empty-subject",
                        ConditionParametersInputView::Fascinated {
                            subject: Some(ConditionSubjectView::Other {
                                description: "  ".into()
                            })
                        }
                    )
                )
                .is_err()
        );
        worker
            .add_encounter_participant_condition(
                &key,
                &participant,
                request("unknown-subject", Default::default()),
            )
            .unwrap();
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].conditions[0].parameters,
            ConditionParametersView::Fascinated { subject: None }
        );
        worker
            .add_encounter_participant_condition(
                &key,
                &participant,
                request(
                    "object-subject",
                    ConditionParametersInputView::Fascinated {
                        subject: Some(ConditionSubjectView::Other {
                            description: "  the lantern  ".into(),
                        }),
                    },
                ),
            )
            .unwrap();
        let detail = worker.encounter(&key).unwrap();
        let source = &detail.participants[0].conditions[1];
        assert_eq!(
            source.parameters,
            ConditionParametersView::Fascinated {
                subject: Some(ConditionSubjectView::Other {
                    description: "the lantern".into()
                })
            }
        );
        assert_eq!(source.source_participant_key, Some(origin));
    }
    #[test]
    fn manual_hp_projection_preview_and_healing_use_the_same_drained_maximum() {
        let (worker, key, participant) = fixture();
        let mut settings = SetEncounterLifeSettingsRequest {
            request_id: "level".into(),
            expected_encounter_revision: worker.encounter(&key).unwrap().revision,
            track_dying: true,
            mortality: None,
            level_override: Some(LevelOverrideInputView { value: Some(3) }),
            base_death_threshold: None,
            knockout_context: None,
        };
        worker
            .set_encounter_life_settings(&key, &participant, settings.clone())
            .unwrap();
        let request = condition_request(
            worker.encounter(&key).unwrap().revision,
            ConditionRule::Drained,
            "drain",
            Some(2),
            ConditionEventIntentView::Apply,
        );
        let preview = worker
            .preview_encounter_condition_add(&key, &participant, request.clone())
            .unwrap()
            .hp_change
            .unwrap();
        assert_eq!(
            (preview.current_after, preview.maximum_after),
            (Some(4), Some(4))
        );
        worker
            .add_encounter_participant_condition(&key, &participant, request)
            .unwrap();
        let detail = worker.encounter(&key).unwrap();
        let actor = &detail.participants[0];
        assert_eq!(actor.max_hp, Some(10));
        assert_eq!(actor.current_hp, Some(4));
        assert_eq!(
            actor
                .effective_max_hp
                .value
                .as_ref()
                .and_then(serde_json::Number::as_i64),
            Some(4)
        );
        let adjustment = actor.effective_max_hp.adjustment.as_ref().unwrap();
        assert_eq!(adjustment.authored.as_i64(), Some(10));
        assert_eq!(adjustment.applied[0].value, -6);
        settings.request_id = "lower-drained-level".into();
        settings.expected_encounter_revision = detail.revision;
        settings.level_override = Some(LevelOverrideInputView { value: Some(1) });
        worker
            .set_encounter_life_settings(&key, &participant, settings)
            .unwrap();
        let actor = worker.encounter(&key).unwrap().participants.remove(0);
        assert_eq!(actor.current_hp, Some(4));
        assert_eq!(
            actor
                .effective_max_hp
                .value
                .as_ref()
                .and_then(serde_json::Number::as_i64),
            Some(8)
        );
        worker
            .apply_encounter_hp_action(
                &key,
                &participant,
                ApplyEncounterHpActionRequest {
                    request_id: "heal-to-cap".into(),
                    expected_revision: actor.revision,
                    action: EncounterHpAction::Heal {
                        amount: "10".into(),
                    },
                    context: None,
                },
            )
            .unwrap();
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].current_hp,
            Some(8)
        );
    }
    #[test]
    fn missing_level_drained_preview_is_read_only_and_correction_does_not_charge_hp() {
        let (worker, key, participant) = fixture();
        add(
            &worker,
            &key,
            &participant,
            ConditionRule::Drained,
            "unknown-drain",
            Some(2),
            ConditionEventIntentView::Apply,
        );
        let detail = worker.encounter(&key).unwrap();
        assert!(detail.participants[0].effective_max_hp.value.is_none());
        assert_eq!(
            detail.participants[0]
                .effective_max_hp
                .adjustment
                .as_ref()
                .unwrap()
                .authored
                .as_i64(),
            Some(10)
        );
        assert!(
            worker
                .apply_encounter_hp_action(
                    &key,
                    &participant,
                    ApplyEncounterHpActionRequest {
                        request_id: "unknown-cap-heal".into(),
                        expected_revision: detail.participants[0].revision,
                        action: EncounterHpAction::Heal { amount: "1".into() },
                        context: None,
                    }
                )
                .is_err()
        );
        let pending = worker
            .pending_encounter_condition_consequences(&key, None)
            .unwrap()
            .remove(0);
        let mut request = ResolveDrainedConsequenceRequest {
            request_id: "level-loss".into(),
            expected_encounter_revision: detail.revision,
            consequence_key: pending.consequence_key,
            level: 3,
            apply_hp_loss: true,
        };
        let preview = worker
            .preview_encounter_drained_consequence(&key, request.clone())
            .unwrap();
        assert_eq!(preview.current_after, Some(4));
        assert_eq!(preview.maximum_after, Some(4));
        assert_eq!(worker.encounter(&key).unwrap().revision, detail.revision);
        assert_eq!(
            worker.encounter(&key).unwrap().participants[0].current_hp,
            Some(10)
        );
        request.apply_hp_loss = false;
        worker
            .resolve_encounter_drained_consequence(&key, request.clone())
            .unwrap();
        worker
            .resolve_encounter_drained_consequence(&key, request)
            .unwrap();
        let after = worker.encounter(&key).unwrap();
        assert_eq!(after.participants[0].current_hp, Some(10));
        assert_eq!(after.participants[0].level_override, Some(3));
        assert_eq!(
            after.participants[0]
                .effective_max_hp
                .value
                .as_ref()
                .and_then(serde_json::Number::as_i64),
            Some(4)
        );
        assert!(
            worker
                .pending_encounter_condition_consequences(&key, None)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn start_tracking_at_zero_applies_knockout_once_without_repeating_damage() {
        let (worker, key, participant) = fixture();
        let settings =
            |id: &str, revision, track_dying, knockout_context| SetEncounterLifeSettingsRequest {
                request_id: id.into(),
                expected_encounter_revision: revision,
                track_dying,
                knockout_context,
                mortality: None,
                level_override: None,
                base_death_threshold: None,
            };
        worker
            .set_encounter_life_settings(
                &key,
                &participant,
                settings(
                    "disable",
                    worker.encounter(&key).unwrap().revision,
                    false,
                    None,
                ),
            )
            .unwrap();
        let p = worker.encounter(&key).unwrap().participants.remove(0);
        worker
            .apply_encounter_hp_action(
                &key,
                &participant,
                ApplyEncounterHpActionRequest {
                    request_id: "damage".into(),
                    expected_revision: p.revision,
                    action: EncounterHpAction::Damage {
                        amount: "10".into(),
                    },
                    context: None,
                },
            )
            .unwrap();
        let detail = worker.encounter(&key).unwrap();
        assert!(detail.participants[0].defeated);
        let normal = detail.participants[0]
            .knockout_options
            .iter()
            .find(|option| option.label == "Normal")
            .unwrap()
            .context
            .clone();
        let request = settings("start-dying", detail.revision, true, Some(normal));
        worker
            .set_encounter_life_settings(&key, &participant, request.clone())
            .unwrap();
        worker
            .set_encounter_life_settings(&key, &participant, request)
            .unwrap();
        let actor = worker.encounter(&key).unwrap().participants.remove(0);
        assert!(actor.track_dying);
        assert!(!actor.defeated);
        assert_eq!(actor.mortality, MortalityStateView::Alive);
        assert_eq!(actor.current_hp, Some(0));
        let dying =
            super::super::conditions::modeled_condition_by_rule(ConditionRule::Dying).unwrap();
        assert_eq!(
            actor
                .conditions
                .iter()
                .find(|c| c.condition_key.as_deref() == Some(dying.condition_ref))
                .unwrap()
                .value,
            Some(1)
        );
        assert!(
            worker
                .pending_encounter_hp_lifecycle(&key, Default::default())
                .unwrap()
                .is_empty()
        );
    }
}
