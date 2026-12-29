//! Condition source inputs and explicit saved-event contracts.
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionParametersView {
    Fleeing {
        #[cfg_attr(feature = "openapi", schema(required))]
        subject: Option<ConditionSubjectView>,
    },
    Fascinated {
        #[cfg_attr(feature = "openapi", schema(required))]
        subject: Option<ConditionSubjectView>,
    },
    Attitude,
    Frightened {
        recovery: crate::FrightenedRecoveryView,
    },
    Broken {
        #[cfg_attr(feature = "openapi", schema(required))]
        threshold: Option<i64>,
    },
    #[default]
    None,
    PersistentDamageReminder {
        #[cfg_attr(feature = "openapi", schema(required))]
        formula: Option<String>,
        #[cfg_attr(feature = "openapi", schema(required))]
        damage_type: Option<String>,
        multiplier: DamageMultiplierView,
        recovery: PersistentRecoveryView,
    },
    PersistentDamage {
        formula: String,
        damage_type: String,
        multiplier: DamageMultiplierView,
        recovery: PersistentRecoveryView,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        episode_id: Option<String>,
    },
    Sickened {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        recovery_dc: Option<i64>,
    },
    Unconscious {
        waking: WakingRuleView,
    },
}
/// Editable parameters exclude resolved persistent-episode identity and admission state.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionParametersInputView {
    Fleeing {
        subject: Option<ConditionSubjectView>,
    },
    Fascinated {
        subject: Option<ConditionSubjectView>,
    },
    Attitude,
    Frightened {
        recovery: crate::FrightenedRecoveryView,
    },
    Broken {
        threshold: Option<i64>,
    },
    #[default]
    None,
    PersistentDamage {
        formula: Option<String>,
        damage_type: Option<String>,
        multiplier: DamageMultiplierView,
        recovery: PersistentRecoveryView,
    },
    Sickened {
        #[serde(skip_serializing_if = "Option::is_none")]
        recovery_dc: Option<i64>,
    },
    Unconscious {
        waking: WakingRuleView,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageMultiplierView {
    Normal,
    Double,
    Half,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PersistentRecoveryView {
    Standard,
    Specified { dc: i64 },
    SourceDependent,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakingRuleView {
    Normal,
    SourceControlled,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionOriginView {
    pub application_id: String,
    pub grant_slot: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub participant_key: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub record_key: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub activity_id: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub artifact_generation: Option<String>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MortalityStateView {
    Alive,
    Dead,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConditionEventIntentView {
    #[default]
    Apply,
    Correction,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConditionRemovalIntentView {
    #[default]
    RemoveEffect,
    Correction,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveEncounterParticipantConditionRequest {
    pub request_id: String,
    pub expected_encounter_revision: i64,
    pub intent: ConditionRemovalIntentView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionEditorKindView {
    Fleeing,
    Fascinated,
    Attitude,
    Frightened,
    Broken,
    Ordinary,
    PersistentDamage,
    Stunned,
    Sickened,
    Unconscious,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterDamageTypeView {
    pub value: String,
    pub label: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionHpChangeView {
    #[cfg_attr(feature = "openapi", schema(required))]
    pub current_before: Option<i64>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub current_after: Option<i64>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub maximum_before: Option<i64>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub maximum_after: Option<i64>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionEventPreviewView {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub persistent_precedence: Option<PersistentDamagePrecedenceView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub hp_change: Option<ConditionHpChangeView>,
    pub encounter_key: String,
    pub encounter_revision: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub reference_revision: Option<u64>,
    pub consequences: Vec<ConditionEventConsequenceView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionEventConsequenceView {
    StunnedActionsLost {
        participant_key: String,
        before: i64,
        after: i64,
        #[cfg_attr(feature = "openapi", schema(required))]
        stunned_after: Option<i64>,
    },
    PronePrevented {
        participant_key: String,
        reason: String,
    },
    DropHeldItems {
        participant_key: String,
    },
    DirectHpLoss {
        participant_key: String,
        amount: i64,
    },
    BecomeProne {
        participant_key: String,
    },
    DrainedLevelRequired {
        participant_key: String,
        magnitude_increase: i64,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveDrainedConsequenceRequest {
    pub apply_hp_loss: bool,
    pub request_id: String,
    pub expected_encounter_revision: i64,
    pub consequence_key: String,
    pub level: i64,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingConditionConsequenceView {
    /// Place an unambiguous pending loss next to the live Drained row.
    /// Historical events only identify their participant, not a condition ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub display_condition_id: Option<i64>,
    pub consequence_key: String,
    pub participant_key: String,
    pub magnitude_increase: i64,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetEncounterLifeSettingsRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub knockout_context: Option<crate::HpEventContextView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mortality: Option<MortalityStateView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_override: Option<LevelOverrideInputView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_death_threshold: Option<i64>,
    pub request_id: String,
    pub expected_encounter_revision: i64,
    pub track_dying: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ConditionApplicationDecisionsView {
    #[serde(default)]
    pub keep_upright: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistent_precedence: Option<Vec<PersistentDamageSourceRefView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PersistentDamageSourceRefView {
    Edited,
    Existing { condition_id: i64 },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistentDamagePrecedenceView {
    pub damage_type: String,
    pub sources: Vec<PersistentDamagePrecedenceEntryView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistentDamagePrecedenceEntryView {
    pub source: PersistentDamageSourceRefView,
    pub formula: String,
    pub multiplier: DamageMultiplierView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelOverrideInputView {
    pub value: Option<i64>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionSubjectView {
    Participant { participant_key: String },
    Other { description: String },
}
