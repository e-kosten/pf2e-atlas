use std::collections::BTreeMap;

use atlas_app_model::{
    AppErrorCode, EncounterDetailView, EncounterParticipantConditionView,
    EncounterParticipantKindView, EncounterParticipantSideView, EncounterParticipantStatusView,
    EncounterParticipantVariantView, EncounterParticipantView, EncounterSummaryView,
    InherentConditionView, InherentConditionsView,
};
use atlas_local_state::{
    Encounter, EncounterParticipant, EncounterParticipantCondition, ParticipantKind,
    ParticipantSide, ParticipantVariant,
};

use crate::error::{AppServiceError, AppServiceResult};

use super::hydration::prepare_participant_records_for_read;
use super::rules::participant_runtime_block;
use super::rules::project_participant;

#[derive(Debug, Default)]
pub enum EncounterReadDetail {
    #[default]
    Full,
    Compact,
    Participant(String),
}

impl EncounterReadDetail {
    pub(super) fn validate(
        &self,
        roster: &atlas_local_state::EncounterWithParticipants,
    ) -> AppServiceResult<()> {
        if let Self::Participant(key) = self {
            super::review::subject(roster, key)?;
        }
        Ok(())
    }

    fn includes(&self, participant: &EncounterParticipant) -> bool {
        match self {
            Self::Participant(key) => key == &participant.participant_key,
            _ => true,
        }
    }
}

#[derive(Default)]
pub(super) struct RosterReferences {
    artifact_generation: Option<String>,
    records_by_key: BTreeMap<String, super::hydration::PreparedParticipantRecord>,
    presentations: BTreeMap<String, ParticipantPresentation>,
}

struct ParticipantPresentation {
    summary: atlas_app_model::RecordSummaryView,
    presentation: atlas_app_model::RecordPresentationView,
}

pub(super) fn encounter_detail_view(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    encounter: Encounter,
    tags: Vec<String>,
    participants: Vec<EncounterParticipant>,
    scope: &EncounterReadDetail,
    execution: &crate::ReadExecutionContext,
) -> AppServiceResult<EncounterDetailView> {
    let (artifact_generation, records_by_key) =
        prepare_participant_records_for_read(retrieval, &participants, execution)?;
    let mut presentations = BTreeMap::new();
    let selected_record = match scope {
        EncounterReadDetail::Participant(key) => participants
            .iter()
            .find(|row| row.participant_key == *key)
            .and_then(|row| row.record_key.as_ref()),
        _ => None,
    };
    for (key, record) in &records_by_key {
        execution.check()?;
        if matches!(scope, EncounterReadDetail::Compact)
            || matches!(scope, EncounterReadDetail::Participant(_)) && selected_record != Some(key)
        {
            continue;
        }
        let summary = crate::projection::localized_detail_summary_view(&record.detail, retrieval);
        let node = atlas_record::source_record::SourceQueryView::new(
            record.detail.source.source(),
            record.detail.source.key().pack().as_str(),
            "",
        )
        .source;
        let presentation = crate::presentation::record_presentation(
            &record.detail.source,
            node,
            &summary,
            &[],
            None,
            retrieval,
        )?;
        presentations.insert(
            key.clone(),
            ParticipantPresentation {
                summary,
                presentation,
            },
        );
    }
    let mut view = encounter_detail_from_records(
        encounter,
        tags,
        participants,
        RosterReferences {
            artifact_generation,
            records_by_key,
            presentations,
        },
        scope,
        execution,
    )?;
    crate::presentation::reference_help::annotate_many(
        view.participants
            .iter_mut()
            .filter_map(|participant| participant.presentation.as_mut()),
        retrieval,
    )?;
    Ok(view)
}

pub(super) fn encounter_detail_from_records(
    encounter: Encounter,
    tags: Vec<String>,
    participants: Vec<EncounterParticipant>,
    references: RosterReferences,
    scope: &EncounterReadDetail,
    execution: &crate::ReadExecutionContext,
) -> AppServiceResult<EncounterDetailView> {
    execution.check()?;
    let RosterReferences {
        artifact_generation,
        records_by_key,
        presentations,
    } = references;
    let condition_sources =
        super::hydration::roster_source_conditions(&participants, &records_by_key);
    let participant_count = participants.len() as u32;
    let current_turn_participant_key = encounter.current_turn_participant_key.clone();
    let current_turn_participant_name = current_turn_participant_key.as_ref().and_then(|key| {
        participants
            .iter()
            .find(|p| &p.participant_key == key)
            .map(|p| p.display_name.clone())
    });
    let note = encounter.note.clone();
    let difficulty =
        super::difficulty::project(encounter.difficulty_reference, &participants, |key| {
            records_by_key.get(key).map(|record| &record.detail)
        });
    let round_seconds = encounter.round_duration_seconds;
    Ok(EncounterDetailView {
        reference_error: None,
        difficulty,
        revision: encounter.revision,
        artifact_generation,
        encounter: encounter_summary(
            encounter,
            tags,
            participant_count,
            current_turn_participant_name,
        ),
        note,
        current_turn_participant_key: current_turn_participant_key.clone(),
        participants: participants
            .iter()
            .filter(|participant| scope.includes(participant))
            .map(|participant| {
                execution.check()?;
                let mut view = participant_view(
                    participant.clone(),
                    &records_by_key,
                    &presentations,
                    &participants,
                    &condition_sources,
                    round_seconds,
                    !matches!(scope, EncounterReadDetail::Compact),
                );
                if !matches!(scope, EncounterReadDetail::Compact) {
                    view.turn_resources = super::turn_resources::view(
                        participant,
                        current_turn_participant_key.as_deref(),
                        &super::hydration::participant_source_conditions(
                            participant,
                            &records_by_key,
                        ),
                    );
                }
                Ok(view)
            })
            .collect::<AppServiceResult<_>>()?,
    })
}

pub(super) fn encounter_summary(
    encounter: Encounter,
    tags: Vec<String>,
    participant_count: u32,
    current_turn_participant_name: Option<String>,
) -> EncounterSummaryView {
    EncounterSummaryView {
        tags,
        round_duration_seconds: encounter.round_duration_seconds,
        encounter_key: encounter.encounter_key,
        slug: encounter.slug,
        name: encounter.name,
        description: encounter.description,
        archived: encounter.archived,
        current_turn_participant_name,
        round_number: encounter.round_number,
        participant_count,
        created_at: encounter.created_at,
        updated_at: encounter.updated_at,
    }
}

fn participant_view(
    participant: EncounterParticipant,
    records_by_key: &BTreeMap<String, super::hydration::PreparedParticipantRecord>,
    presentations: &BTreeMap<String, ParticipantPresentation>,
    participants: &[EncounterParticipant],
    condition_sources: &BTreeMap<String, super::rules::source_conditions::SourceConditions>,
    round_seconds: i64,
    present: bool,
) -> EncounterParticipantView {
    let relationship_causes = super::rules::relationships::observer_defense_causes(
        &participant.participant_key,
        participants,
        condition_sources,
    );
    let record_detail = participant
        .record_key
        .as_ref()
        .and_then(|key| records_by_key.get(key));
    let presented = participant
        .record_key
        .as_ref()
        .and_then(|key| presentations.get(key));
    let stat_block = record_detail
        .and_then(|record| {
            record.arithmetic_baseline.as_ref().map(|baseline| {
                project_participant(
                    &participant,
                    baseline,
                    record.adjustment_applicable,
                    &relationship_causes,
                )
            })
        })
        .or_else(|| {
            (participant.participant_kind == ParticipantKind::Pc)
                .then(|| participant_runtime_block(&participant))
        })
        .map(|mut block| {
            super::rules::resolve_condition_subject_hints(&mut block, &participant, participants);
            block
        });
    let status = if matches!(
        participant.participant_kind,
        ParticipantKind::Pc | ParticipantKind::InitiativeEntry
    ) {
        EncounterParticipantStatusView::Manual
    } else if record_detail.is_some() {
        EncounterParticipantStatusView::Active
    } else {
        EncounterParticipantStatusView::Unresolved
    };
    let presentation = stat_block
        .as_ref()
        .and_then(|block| {
            presented.map(|r| {
                let adjustment_unknown = record_detail
                    .is_some_and(|record| record.adjustment_applicable)
                    && participant.variant_origin
                        == atlas_local_state::ParticipantVariantOrigin::InheritedUnknown;
                crate::presentation::compose_participant(
                    r.presentation.clone(),
                    block,
                    adjustment_unknown,
                )
            })
        })
        .or_else(|| {
            stat_block
                .as_ref()
                .filter(|_| present)
                .map(|block| crate::presentation::actor::manual_presentation(&participant, block))
        });
    let has_casting_hint = presentation.as_ref().is_some_and(|presentation| {
        let actor = match &presentation.body {
            atlas_app_model::RecordBodyView::Creature(actor) => actor.as_ref(),
            atlas_app_model::RecordBodyView::Hazard(hazard) => &hazard.actor,
            _ => return false,
        };
        actor
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.casting_hint.is_some())
    });
    let unknown = super::rules::source_conditions::SourceConditions::unavailable();
    let sources = condition_sources
        .get(&participant.participant_key)
        .unwrap_or(&unknown);
    let effective_max_hp = super::rules::hp_maximum_stat(
        &participant,
        sources,
        stat_block
            .as_ref()
            .and_then(|block| block.adjusted_level.as_ref())
            .and_then(serde_json::Number::as_i64),
    )
    .map(|stat| crate::presentation::actor::number_with_modifiers(&stat))
    .or_else(|| {
        stat_block.as_ref().and_then(|block| {
            block
                .values
                .iter()
                .find(|stat| stat.target == super::stat_block::StatisticTarget::HitPointMaximum)
                .map(|stat| crate::presentation::actor::number_with_uncertainty(stat, true))
        })
    })
    .unwrap_or_else(|| atlas_app_model::NumberFactView {
        state: atlas_domain::QueryFieldState::Missing,
        value: None,
        adjustment: participant
            .max_hp
            .map(|maximum| atlas_app_model::NumberAdjustmentView {
                authored: maximum.into(),
                applied: vec![],
                suppressed: vec![],
                notes: vec![atlas_app_model::RuntimeEffectNoteView {
                    source: "maximum-hp".into(),
                    label: "Maximum HP".into(),
                    reason: "Level or condition value needed.".into(),
                }],
            }),
    });
    let (knockout_options, knockout_unavailable_reason) = if present {
        let knockout_facts = record_detail
            .map(|record| {
                super::rules::source_applicability(
                    &record.detail.source,
                    participant.participant_kind == ParticipantKind::Hazard,
                )
            })
            .unwrap_or_default();
        let petrified_knockout = if participant.current_hp == Some(0) {
            match super::rules::causes::condition_causes(&participant, None, sources)
                .known_presence(super::conditions::ConditionRule::Petrified)
            {
                Ok(true) => Some("At 0 HP, a petrified statue is destroyed. Mark it dead.".into()),
                Err(_) => Some(
                    "Check whether Petrified applies before choosing a knockout outcome.".into(),
                ),
                Ok(false) => None,
            }
        } else {
            None
        };
        let mut knockout_unavailable_reason = petrified_knockout.or_else(|| {
            super::conditions::modeled_condition_by_rule(super::conditions::ConditionRule::Dying)
                .and_then(|dying| {
                    match super::rules::condition_applicability(
                        dying,
                        &participant,
                        &knockout_facts,
                        sources,
                    ) {
                        Some(atlas_app_model::EncounterConditionEligibilityView::Immune {
                            reason,
                        }) => Some(reason),
                        None => Some("Dying does not apply to this participant kind.".into()),
                        _ => None,
                    }
                })
        });
        let knockout_options = if knockout_unavailable_reason.is_none() {
            let choices = super::rules::hp_events::knockout_options(&participant, sources, None);
            knockout_unavailable_reason = choices.unavailable_reason;
            choices.options
        } else {
            vec![]
        };
        (knockout_options, knockout_unavailable_reason)
    } else {
        Default::default()
    };
    let inherent_conditions =
        inherent_condition_view(&participant, sources, stat_block.as_ref(), has_casting_hint);
    let (
        gm_adjustments,
        manual_trackers,
        ability_states,
        persistent_damage_groups,
        cast_unavailable_reason,
        spellcasting,
    ) = if present {
        (
            super::gm_adjustments::view(
                &participant,
                stat_block.as_ref(),
                participants,
                round_seconds,
            ),
            super::manual_trackers::views(&participant, participants, round_seconds),
            Some(super::ability_state::views(
                &participant,
                sources,
                stat_block
                    .as_ref()
                    .and_then(|block| block.adjusted_level.as_ref())
                    .and_then(serde_json::Number::as_i64),
            )),
            super::persistent_damage::group_views(
                &participant,
                &participant,
                record_detail.map(|record| &record.detail.source),
                sources,
            ),
            super::rules::capabilities::cannot_act_reason(&participant, sources).map(str::to_owned),
            record_detail.map(|record| {
                super::spell_catalog::catalog(
                    &record.detail.source,
                    &participant.spell_resources,
                    &participant.expended_spells,
                    Some(&record.source_fingerprint),
                    crate::presentation::spell_context::RankContext::Encounter(
                        stat_block
                            .as_ref()
                            .and_then(|block| block.adjusted_level.as_ref())
                            .and_then(serde_json::Number::as_i64),
                    ),
                )
            }),
        )
    } else {
        Default::default()
    };
    EncounterParticipantView {
        gm_adjustments,
        manual_trackers,
        ability_states,
        turn_resources: None,
        knockout_options,
        knockout_unavailable_reason,
        effective_max_hp,
        track_dying: participant.track_dying,
        level_override: participant.level_override,
        base_death_threshold: participant.base_death_threshold,
        mortality: match participant.mortality {
            atlas_local_state::MortalityState::Alive => atlas_app_model::MortalityStateView::Alive,
            atlas_local_state::MortalityState::Dead => atlas_app_model::MortalityStateView::Dead,
        },
        persistent_damage_groups,
        cast_unavailable_reason,
        spellcasting,
        revision: participant.revision,
        hp_origin: match participant.hp_origin {
            atlas_local_state::ParticipantHpOrigin::DerivedPristine => "derived_pristine",
            atlas_local_state::ParticipantHpOrigin::DerivedEdited => "derived_edited",
            atlas_local_state::ParticipantHpOrigin::Explicit => "explicit",
            atlas_local_state::ParticipantHpOrigin::Unknown => "unknown",
        }
        .into(),
        variant_origin: match participant.variant_origin {
            atlas_local_state::ParticipantVariantOrigin::DefaultUnadjusted => "default_unadjusted",
            atlas_local_state::ParticipantVariantOrigin::InheritedKnown => "inherited_known",
            atlas_local_state::ParticipantVariantOrigin::InheritedUnknown => "inherited_unknown",
            atlas_local_state::ParticipantVariantOrigin::Explicit => "explicit",
        }
        .into(),
        participant_key: participant.participant_key,
        record_key: participant.record_key,
        participant_kind: participant_kind(participant.participant_kind),
        participant_variant: participant_variant_view(participant.participant_variant),
        status,
        display_name: participant.display_name,
        side: participant_side_view(participant.side),
        initiative: participant.initiative,
        max_hp: participant.max_hp,
        current_hp: participant.current_hp,
        temporary_hp: participant.temporary_hp,
        defeated: participant.defeated,
        hazard_disabled: participant.hazard_disabled,
        hidden: participant.hidden,
        note: participant.note,
        inherent_conditions,
        conditions: participant
            .conditions
            .into_iter()
            .map(|c| {
                let guidance = condition_guidance(
                    stat_block.as_ref(),
                    &super::rules::causes::ConditionSourceKey::Saved(c.condition_id),
                    has_casting_hint,
                );
                condition_view(c, round_seconds, guidance)
            })
            .collect(),
        // Keep source identity when a missing arithmetic baseline prevents a
        // presentation, or an adjusted identity differs from the published one.
        record: presented
            .filter(|p| {
                presentation
                    .as_ref()
                    .is_none_or(|view| view.identity != p.summary)
            })
            .map(|p| p.summary.clone()),
        presentation,
    }
}

pub(super) fn encounter_not_found(encounter_ref: &str) -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::EncounterNotFound,
        format!("encounter `{encounter_ref}` was not found"),
    )
}

pub(super) fn participant_side(side: EncounterParticipantSideView) -> ParticipantSide {
    match side {
        EncounterParticipantSideView::Pc => ParticipantSide::Pc,
        EncounterParticipantSideView::Ally => ParticipantSide::Ally,
        EncounterParticipantSideView::Enemy => ParticipantSide::Enemy,
        EncounterParticipantSideView::Neutral => ParticipantSide::Neutral,
        EncounterParticipantSideView::Hazard => ParticipantSide::Hazard,
    }
}

pub(super) fn participant_side_view(side: ParticipantSide) -> EncounterParticipantSideView {
    match side {
        ParticipantSide::Pc => EncounterParticipantSideView::Pc,
        ParticipantSide::Ally => EncounterParticipantSideView::Ally,
        ParticipantSide::Enemy => EncounterParticipantSideView::Enemy,
        ParticipantSide::Neutral => EncounterParticipantSideView::Neutral,
        ParticipantSide::Hazard => EncounterParticipantSideView::Hazard,
    }
}

pub(super) fn participant_variant(variant: EncounterParticipantVariantView) -> ParticipantVariant {
    match variant {
        EncounterParticipantVariantView::Normal => ParticipantVariant::Normal,
        EncounterParticipantVariantView::Elite => ParticipantVariant::Elite,
        EncounterParticipantVariantView::Weak => ParticipantVariant::Weak,
    }
}

pub(super) fn participant_variant_view(
    variant: ParticipantVariant,
) -> EncounterParticipantVariantView {
    match variant {
        ParticipantVariant::Normal => EncounterParticipantVariantView::Normal,
        ParticipantVariant::Elite => EncounterParticipantVariantView::Elite,
        ParticipantVariant::Weak => EncounterParticipantVariantView::Weak,
    }
}

fn condition_guidance(
    block: Option<&super::stat_block::StatBlockView>,
    source: &super::rules::causes::ConditionSourceKey,
    has_casting_hint: bool,
) -> Vec<String> {
    let Some(block) = block else {
        return Vec::new();
    };
    let mut reasons = Vec::new();
    for guidance in block
        .condition_guidance
        .iter()
        .chain(block.casting_guidance.iter().filter(|_| !has_casting_hint))
        .filter(|guidance| guidance.source == *source)
    {
        if !reasons.contains(&guidance.reason) {
            reasons.push(guidance.reason.clone());
        }
    }
    reasons
}

fn inherent_condition_view(
    participant: &EncounterParticipant,
    sources: &super::rules::source_conditions::SourceConditions,
    block: Option<&super::stat_block::StatBlockView>,
    has_casting_hint: bool,
) -> Option<InherentConditionsView> {
    participant.record_key.as_ref().map(|key| {
        let active = sources.active_entries(participant);
        let unresolved = sources.unresolved_entries(participant);
        InherentConditionsView {
            unavailable_reason: sources.unavailable_reason.clone(),
            entries: active
                .iter()
                .chain(&unresolved)
                .copied()
                .chain(sources.entries.iter().filter(|condition| {
                    condition.override_identity.is_some()
                        && !active.contains(condition)
                        && !unresolved.contains(condition)
                }))
                .map(|condition| InherentConditionView {
                    unavailable_reason: condition.activation_unavailable.clone().or_else(|| {
                        if condition.override_identity.is_some() {
                            None
                        } else if unresolved.contains(&condition) {
                            Some("Activation needs context; check the source rule.".into())
                        } else if condition.rule.definition().has_value && condition.value.is_none()
                        {
                            Some("Source condition value is unavailable.".into())
                        } else {
                            None
                        }
                    }),
                    guidance: condition_guidance(
                        block,
                        &super::rules::causes::ConditionSource::Authored(
                            condition,
                            sources.source_fingerprint.as_deref(),
                            &participant.participant_key,
                        )
                        .key(),
                        has_casting_hint,
                    ),
                    name: condition.rule.definition().name.into(),
                    has_value: condition.rule.definition().has_value,
                    value: condition.manual_value(participant).or(condition.value),
                    editable_rule_ordinal: condition
                        .override_identity
                        .as_ref()
                        .and(condition.grant_ordinal),
                    condition_ref: condition.rule.definition().record_key.into(),
                    source_name: condition.source_label.clone(),
                    source: atlas_app_model::RecordNavigationView {
                        record_key: key.clone(),
                        owners: vec![condition.owner.clone()],
                        field: None,
                        passage: None,
                        spell_rank: None,
                        source_fingerprint: sources.source_fingerprint.clone(),
                    },
                })
                .collect(),
        }
    })
}

fn condition_view(
    condition: EncounterParticipantCondition,
    round_seconds: i64,
    guidance: Vec<String>,
) -> EncounterParticipantConditionView {
    EncounterParticipantConditionView {
        guidance,
        condition_id: condition.condition_id,
        condition_key: condition.condition_key,
        name: condition.name,
        value: condition.value,
        source_participant_key: condition.source_participant_key,
        scope: condition_scope_view(condition.scope),
        extra_action: condition_extra_action_view(condition.extra_action),
        immunity_override: condition.immunity_override,
        parameters: condition_parameters_view(condition.parameters),
        origin: condition.origin.map(condition_origin_view),
        duration: condition
            .duration
            .map(|d| super::timing::duration_view(d, round_seconds)),
        note: condition.note,
        created_at: condition.created_at,
        updated_at: condition.updated_at,
    }
}

fn participant_kind(kind: ParticipantKind) -> EncounterParticipantKindView {
    match kind {
        ParticipantKind::Creature => EncounterParticipantKindView::Creature,
        ParticipantKind::Hazard => EncounterParticipantKindView::Hazard,
        ParticipantKind::Pc => EncounterParticipantKindView::Pc,
        ParticipantKind::InitiativeEntry => EncounterParticipantKindView::InitiativeEntry,
    }
}

pub(super) fn condition_scope_view(
    value: atlas_local_state::ConditionScope,
) -> atlas_app_model::ConditionScopeView {
    match value {
        atlas_local_state::ConditionScope::Everyone => {
            atlas_app_model::ConditionScopeView::Everyone
        }
        atlas_local_state::ConditionScope::SelectedParticipants { participant_keys } => {
            atlas_app_model::ConditionScopeView::SelectedParticipants { participant_keys }
        }
    }
}

pub(super) fn condition_extra_action_view(
    value: atlas_local_state::ConditionExtraAction,
) -> atlas_app_model::ConditionExtraActionView {
    use atlas_app_model::{ConditionActionView as V, ConditionExtraActionView as View};
    use atlas_local_state::{ConditionAction as A, ConditionExtraAction as Local};
    match value {
        Local::Unspecified => View::Unspecified,
        Local::Unrestricted => View::Unrestricted,
        Local::Restricted { actions, guidance } => View::Restricted {
            actions: actions
                .into_iter()
                .map(|a| match a {
                    A::Stride => V::Stride,
                    A::Strike => V::Strike,
                    A::Step => V::Step,
                    A::Leap => V::Leap,
                    A::Stand => V::Stand,
                    A::Interact => V::Interact,
                    A::CastSpell => V::CastSpell,
                    A::Sustain => V::Sustain,
                    A::Escape => V::Escape,
                    A::Crawl => V::Crawl,
                    A::Fly => V::Fly,
                    A::Swim => V::Swim,
                    A::Climb => V::Climb,
                    A::Burrow => V::Burrow,
                })
                .collect(),
            guidance,
        },
    }
}

pub(super) fn condition_parameters_view(
    value: atlas_local_state::ConditionParameters,
) -> atlas_app_model::ConditionParametersView {
    use atlas_app_model::{
        ConditionParametersView as V, DamageMultiplierView as MV, PersistentRecoveryView as RV,
        WakingRuleView as WV,
    };
    use atlas_local_state::{
        ConditionParameters as L, DamageMultiplier as M, PersistentRecovery as R, WakingRule as W,
    };
    match value {
        L::Fleeing { subject } => V::Fleeing {
            subject: subject.map(|subject| match subject {
                atlas_local_state::ConditionSubject::Participant { participant_key } => {
                    atlas_app_model::ConditionSubjectView::Participant { participant_key }
                }
                atlas_local_state::ConditionSubject::Other { description } => {
                    atlas_app_model::ConditionSubjectView::Other { description }
                }
            }),
        },
        L::Fascinated { subject } => V::Fascinated {
            subject: subject.map(|subject| match subject {
                atlas_local_state::ConditionSubject::Participant { participant_key } => {
                    atlas_app_model::ConditionSubjectView::Participant { participant_key }
                }
                atlas_local_state::ConditionSubject::Other { description } => {
                    atlas_app_model::ConditionSubjectView::Other { description }
                }
            }),
        },
        L::Attitude => V::Attitude,
        L::None => V::None,
        L::Broken { threshold } => V::Broken { threshold },
        L::Frightened { recovery } => V::Frightened {
            recovery: match recovery {
                atlas_local_state::FrightenedRecovery::EndTurn { minimum } => {
                    atlas_app_model::FrightenedRecoveryView::EndTurn { minimum }
                }
                atlas_local_state::FrightenedRecovery::Held => {
                    atlas_app_model::FrightenedRecoveryView::Held
                }
                atlas_local_state::FrightenedRecovery::SourceDependent => {
                    atlas_app_model::FrightenedRecoveryView::SourceDependent
                }
            },
        },
        L::Sickened { recovery_dc } => V::Sickened { recovery_dc },
        L::Unconscious { waking } => V::Unconscious {
            waking: match waking {
                W::Normal => WV::Normal,
                W::SourceControlled => WV::SourceControlled,
            },
        },
        L::PersistentDamageReminder {
            formula,
            damage_type,
            multiplier,
            recovery,
        } => V::PersistentDamageReminder {
            formula,
            damage_type,
            multiplier: match multiplier {
                M::Normal => MV::Normal,
                M::Double => MV::Double,
                M::Half => MV::Half,
            },
            recovery: match recovery {
                R::Standard => RV::Standard,
                R::Specified { dc } => RV::Specified { dc },
                R::SourceDependent => RV::SourceDependent,
            },
        },
        L::PersistentDamage {
            formula,
            damage_type,
            multiplier,
            recovery,
            episode_id,
        } => V::PersistentDamage {
            formula,
            damage_type,
            multiplier: match multiplier {
                M::Normal => MV::Normal,
                M::Double => MV::Double,
                M::Half => MV::Half,
            },
            recovery: match recovery {
                R::Standard => RV::Standard,
                R::Specified { dc } => RV::Specified { dc },
                R::SourceDependent => RV::SourceDependent,
            },
            episode_id: Some(episode_id),
        },
    }
}
pub(super) fn condition_origin_view(
    value: atlas_local_state::ConditionOrigin,
) -> atlas_app_model::ConditionOriginView {
    atlas_app_model::ConditionOriginView {
        application_id: value.application_id,
        grant_slot: value.grant_slot,
        participant_key: value.participant_key,
        record_key: value.record_key,
        activity_id: value.activity_id,
        artifact_generation: value.artifact_generation,
    }
}
