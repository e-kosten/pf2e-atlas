#![deny(unsafe_code)]

mod atomic_action;
mod characters;
pub use characters::{
    Character, CharacterParty, CharacterSaveIntent, CharacterSummary, CharactersRead,
    CharactersWrite, MAX_PC_ABILITIES, MAX_PC_ABILITY_LABEL, PathbuilderCharacter, PathbuilderFeat,
    PathbuilderImport, PathbuilderSource, PcAbility, PcAbilityKind, PcReference,
};
mod encounters;
mod error;
mod markdown;
mod parties;
pub use parties::{PartiesRead, PartiesWrite, Party, PartyMember, PartyMemberInput, PartySummary};
mod references;
mod revision;
mod saved_lists;
mod saved_tags;
pub use saved_tags::normalize_saved_tags;
mod slug;
mod store;
pub mod workspace_recovery;

pub use encounters::{
    AbilityStateChange, AbilityStateValue, AddEncounterParticipant,
    AddEncounterParticipantCondition, CheckDegree, ConditionAction, ConditionDuration,
    ConditionDurationUnit, ConditionEventBoundary, ConditionEventChange, ConditionEventOutcome,
    ConditionEventSource, ConditionExtraAction, ConditionOrigin, ConditionParameters,
    ConditionScope, ConditionSubject, ConditionTiming, ConditionTurnEvent,
    ConsumedConditionApplication, DamageLethality, DamageMultiplier, Encounter,
    EncounterBoundaryClaim, EncounterBoundaryKind, EncounterEventReceipt, EncounterParticipant,
    EncounterParticipantCondition, EncounterTurnState, EncounterTurnUpdate,
    EncounterWithParticipantCount, EncounterWithParticipants, EncountersRead, EncountersWrite,
    FrightenedRecovery, InitiativeRollReceipt, LifecycleCheckPurpose, MortalityState, NewEncounter,
    ParticipantAbilityState, ParticipantEventChange, ParticipantHpOrigin,
    ParticipantInitiativeRoll, ParticipantKind, ParticipantSide, ParticipantVariant,
    ParticipantVariantOrigin, PcAdditionReceipt, PendingConsequence, PersistentDamageOutcome,
    PersistentDamageProtection, PersistentPrecedenceChange, PersistentRecovery,
    PersistentSourcePrecedence, PreparedConditionEvent, ReorderEncounterParticipant,
    ResolvedInitiativeRoll, SavedHpEventContext, SavedPendingConsequence, SpellResource,
    UpdateEncounter, UpdateEncounterParticipant, UpdateEncounterParticipantCondition, WakingRule,
};
pub use encounters::{AdjustmentChange, AdjustmentTiming, EncounterAdjustment};
pub use encounters::{
    ApplyEncounterRecovery, EncounterDocument, EncounterRecordSource, ParticipantGameplay,
};
pub use encounters::{
    EncounterDifficultyReference, EncounterTurnReceipt, SavedOutgoingTurn, TurnActionAdjustment,
    TurnActionAllocation, TurnResourceEffect, TurnResources,
};
pub use encounters::{ManualTracker, ManualTrackerChange, TrackerProgress};
pub use error::{LocalStateError, LocalStateResult};
pub use saved_lists::{
    AddSavedListItemOutcome, HydratedSavedListItem, ImportSavedList, ImportSavedListItem,
    NewSavedList, ReorderSavedListItem, ResolvedSavedListItem, SavedList, SavedListItem,
    SavedListItemNote, SavedListItemSnapshot, SavedListItemStatus, SavedListWithItems,
    SavedListsRead, SavedListsWrite, UpdateSavedList, hydrate_saved_list_item,
};
pub use slug::derive_slug;
pub use store::{LocalStateRead, LocalStateWrite};
#[cfg(test)]
mod test_support;
#[cfg(test)]
use test_support::TestStore;
