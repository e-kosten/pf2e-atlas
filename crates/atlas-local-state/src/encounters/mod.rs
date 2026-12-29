mod command_receipts;
pub(crate) mod creation_receipts;
pub(crate) mod portability;
mod tags;
pub use portability::{EncounterDocument, EncounterRecordSource};
mod adjustments;
mod countdown_order;
pub use adjustments::{AdjustmentChange, AdjustmentTiming, EncounterAdjustment};
mod manual_trackers;
pub use manual_trackers::{ManualTracker, ManualTrackerChange, TrackerProgress};
mod recovery;
pub use recovery::{ApplyEncounterRecovery, ParticipantGameplay};
mod ability_state;
pub use ability_state::{AbilityStateChange, AbilityStateValue, ParticipantAbilityState};
mod turn_resources;
pub use turn_resources::{
    TurnActionAdjustment, TurnActionAllocation, TurnResourceEffect, TurnResources,
};
mod outgoing_turns;
pub use outgoing_turns::{EncounterTurnReceipt, SavedOutgoingTurn};
mod persistent_precedence;
pub use persistent_precedence::PersistentSourcePrecedence;
mod event_model;
mod events;
pub use event_model::{
    CheckDegree, ConditionEventBoundary, ConditionEventChange, ConditionEventOutcome,
    ConditionEventSource, ConsumedConditionApplication, DamageLethality, EncounterBoundaryClaim,
    EncounterBoundaryKind, EncounterEventReceipt, LifecycleCheckPurpose, ParticipantEventChange,
    PendingConsequence, PersistentDamageOutcome, PersistentDamageProtection,
    PersistentPrecedenceChange, PreparedConditionEvent, SavedHpEventContext,
    SavedPendingConsequence,
};
mod condition_parameters;
pub use condition_parameters::{
    ConditionOrigin, ConditionParameters, ConditionSubject, DamageMultiplier, FrightenedRecovery,
    MortalityState, PersistentRecovery, WakingRule,
};
mod initiative_order;
mod initiative_rolls;
mod model;
mod receipt_codec;
pub use initiative_rolls::{
    InitiativeRollReceipt, ParticipantInitiativeRoll, ResolvedInitiativeRoll,
};
mod difficulty;
mod service;
mod storage;

pub use model::{
    AddEncounterParticipant, AddEncounterParticipantCondition, ConditionAction, ConditionDuration,
    ConditionDurationUnit, ConditionExtraAction, ConditionScope, ConditionTiming,
    ConditionTurnEvent, Encounter, EncounterDifficultyReference, EncounterParticipant,
    EncounterParticipantCondition, EncounterTurnState, EncounterTurnUpdate,
    EncounterWithParticipantCount, EncounterWithParticipants, NewEncounter, ParticipantHpOrigin,
    ParticipantKind, ParticipantSide, ParticipantVariant, ParticipantVariantOrigin,
    ReorderEncounterParticipant, SpellResource, UpdateEncounter, UpdateEncounterParticipant,
    UpdateEncounterParticipantCondition,
};
pub use service::{EncountersRead, EncountersWrite};

#[cfg(test)]
mod tests;

mod pc_additions;
mod spell_resources;
pub use pc_additions::PcAdditionReceipt;
