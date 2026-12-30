//! Source-backed spellcasting benefits. These describe a provider's contribution,
//! without adding up slots, choosing spells, or evaluating a character.
use crate::{CastingMode, OwnedContentLocator, RecordKey, SpellTradition};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellAdvancement {
    /// Authored field on the provider.
    pub field: String,
    /// A later level on a schedule. None means on acquisition or as specified by the effect.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub tradition: Option<SpellTradition>,
    /// Scope the contribution to the reviewed source of these slots or spells.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub archetype: Option<RecordKey>,
    /// Innate casting has no prepared or repertoire mode.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub mode: Option<CastingMode>,
    pub effect: SpellAdvancementEffect,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub journal: Option<SpellScheduleEvidence>,
    /// The source passage that supports this effect or describes an unresolved schedule.
    pub written: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellScheduleEvidence {
    pub record: RecordKey,
    pub page: OwnedContentLocator,
    pub field: String,
    pub heading: String,
    pub authored_target: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellAdvancementEffect {
    Rule {
        rule: crate::SpellRule,
    },
    SpellbookCantrips {
        count: u8,
    },
    PrepareCantrips {
        count: u8,
    },
    RepertoireCantrips {
        count: u8,
    },
    /// At each new spell rank granted by the same archetype.
    SpellbookAdditions {
        count: u8,
    },
    RepertoireAdditions {
        count: u8,
    },
    SpellSlot {
        rank: u8,
        count: u8,
    },
    SlotCapacity {
        increase: u8,
        except_highest_ranks: u8,
    },
    InnateCantrip {
        count: u8,
        at_will: bool,
    },
    SignatureSpell {
        ordinal: u8,
    },
    UnresolvedSchedule,
}
