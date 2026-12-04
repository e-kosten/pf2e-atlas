//! Untargeted Foundry inline DC modifiers for the encounter participant.

use super::super::stat_block::AbilityDomain;
use super::condition_effects::{Context, Target, modifiers};
use super::modifiers::{Modifier, ModifierType, modifier_can_change};
use super::source_conditions::SourceConditions;
use atlas_local_state::{EncounterParticipant, ParticipantVariantOrigin};

pub(crate) struct InlineDcModifiers {
    pub value: Option<i64>,
    pub applied: Vec<Modifier>,
}

pub(in crate::encounters) fn inline_dc_modifiers(
    participant: &EncounterParticipant,
    sources: &SourceConditions,
    adjustment_applicable: bool,
) -> InlineDcModifiers {
    let mut uncertain = adjustment_applicable
        && participant.variant_origin == ParticipantVariantOrigin::InheritedUnknown;
    let mut value = serde_json::Number::from(0);
    let mut applied = Vec::new();
    let mut suppressed = Vec::new();
    let context = Context {
        target: Target::InlineDc,
        ability: AbilityDomain::Absent,
        initiative: false,
        auditory: Some(false),
    };
    if adjustment_applicable && !uncertain {
        let adjustment = participant.participant_variant;
        let delta = super::super::mechanics::npc_adjustment_delta(adjustment);
        if delta != 0 {
            super::projection::apply_modifier(
                &mut value,
                &mut applied,
                &mut suppressed,
                Modifier {
                    source: "npc-adjustment".into(),
                    label: format!("{adjustment:?}"),
                    modifier_type: ModifierType::Adjustment,
                    value: delta,
                },
            );
        }
    }

    let causes = super::causes::condition_causes(participant, None, sources);
    for cause in causes.active {
        for (modifier_type, amount) in modifiers(cause.rule, cause.value, None, &context) {
            if let Some(amount) = amount {
                super::projection::apply_modifier(
                    &mut value,
                    &mut applied,
                    &mut suppressed,
                    Modifier {
                        source: cause.source.explanation_key(),
                        label: cause.source.name().into(),
                        modifier_type,
                        value: amount,
                    },
                );
            } else {
                uncertain = true;
            }
        }
    }
    uncertain |= causes.uncertain.into_iter().any(|cause| {
        modifiers(cause.rule, cause.value, None, &context)
            .any(|(kind, value)| modifier_can_change(&applied, kind, value))
    });
    InlineDcModifiers {
        value: if uncertain { None } else { value.as_i64() },
        applied,
    }
}
