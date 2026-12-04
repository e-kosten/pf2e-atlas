//! Shared pure encounter rules. Durable state and presentation are adapted at the edges.
pub(super) mod capabilities;
pub(super) mod gm_adjustments;
pub(crate) mod inline_dc;
pub(crate) mod modifiers;
pub(in crate::encounters) mod overnight;
mod projection;
pub(in crate::encounters) mod senses;
pub(super) use projection::{
    effective_hp_maximum, effective_level, effective_participant_level, hp_maximum_stat,
    participant_runtime_block, project_initiative, project_participant,
    resolve_condition_subject_hints,
};
mod applicability;
pub(super) use applicability::{
    ConditionApplicabilityFacts, ConditionImmunity, ConditionImmunityFacts, ImmunityCoverage,
    condition_applicability,
};
mod source_facts;
pub(crate) use source_facts::inline_damage_limited;
pub(super) use source_facts::{authored_stat_baseline, source_applicability};
pub(super) mod source_ability_state;
pub(super) mod source_conditions;

pub(crate) mod causes;

pub(super) mod action_context;

pub(super) mod persistent_damage;

pub(super) mod events;
pub(super) mod stunned_arrival;

pub(super) mod relationships;

#[cfg(test)]
mod numerical_tests;

#[cfg(test)]
mod spell_damage_tests;

pub(super) mod hp_events;

pub(super) mod damage;

pub(super) mod lifecycle;

pub(crate) use modifiers::attack_progression;

pub(in crate::encounters) mod sensory_context;

mod condition_effects;

pub(super) use condition_effects::hp_loss as condition_hp_loss;

mod effective_immunities;
mod hazard_sickened;

#[cfg(test)]
mod lifecycle_sources_tests;
