use crate::{ProficiencyRank, TraitKey};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellTradition {
    Arcane,
    Divine,
    Occult,
    Primal,
}

impl SpellTradition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arcane => "arcane",
            Self::Primal => "primal",
            Self::Occult => "occult",
            Self::Divine => "divine",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellQualification {
    Cantrip,
    Focus,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NamedSpellAccess {
    InRepertoire,
    FromSpellSlot,
    Granted { grant: SpellGrant },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastingCriterion {
    ClassSpellList {
        #[cfg_attr(feature = "openapi", schema(min_items = 2, max_items = 2))]
        traditions: [SpellTradition; 2],
    },
    ClassCastingTradition {
        #[cfg_attr(feature = "openapi", schema(min_items = 2, max_items = 2))]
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

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastingMode {
    Prepared,
    Repertoire,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RankComparison {
    Exact,
    AtLeast,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InnateSpellOrigin {
    pub ancestry: TraitKey,
    pub heritage_allowed: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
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
