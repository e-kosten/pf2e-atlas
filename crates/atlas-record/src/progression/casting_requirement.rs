use super::{ProficiencyRank, TextRange};
use atlas_domain::{RecordKey, TraitKey};
pub use atlas_foundry_model::generated::PatchSpellOverlayOverrideSystemTraitsTraditionsEntry as SpellTradition;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastingRequirement {
    FocusPool,
    SpellSlots,
    Spells,
    FocusSpells,
    SpellcastingClassFeature,
    NamedSpell {
        record_key: RecordKey,
        name: String,
        qualification: Option<SpellQualification>,
        operand_range: TextRange,
        text_range: TextRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        access: Option<NamedSpellAccess>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Qualified {
        criterion: CastingCriterion,
        label: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellQualification {
    Cantrip,
    Focus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NamedSpellAccess {
    InRepertoire,
    FromSpellSlot,
    Granted { grant: SpellGrant },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastingCriterion {
    ClassSpellList {
        traditions: [SpellTradition; 2],
    },
    ClassCastingTradition {
        traditions: [SpellTradition; 2],
    },
    ClassRepertoire,
    UniformDailyPreparation,
    Mode {
        mode: CastingMode,
    },
    CastTradition {
        traditions: Vec<SpellTradition>,
    },
    CastRank {
        rank: u8,
        comparison: RankComparison,
        from_slots: bool,
    },
    CastWithTrait {
        any_of: Vec<TraitKey>,
    },
    InnateSpell {
        traditions: Vec<SpellTradition>,
        origin: Option<InnateSpellOrigin>,
    },
    /// A qualifying innate grant and an owned focus spell share an effective tradition.
    InnateSharesFocusTradition {
        origin: InnateSpellOrigin,
    },
    GrantedSpell {
        grant: SpellGrant,
    },
    CanLeadKnownRitual,
    HasSpellbook,
    SpellAttackAndDcProficiency {
        minimum: ProficiencyRank,
    },
    SummonInSpellbookOrRepertoire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastingMode {
    Prepared,
    Repertoire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RankComparison {
    Exact,
    AtLeast,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InnateSpellOrigin {
    pub ancestry: TraitKey,
    pub heritage_allowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellGrant {
    Bloodline,
    Curriculum,
    Devotion,
    Domain,
    InitialRevelation,
    Order,
    Warden,
}
