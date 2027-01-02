//! Source-backed spellcasting benefits. These describe a provider's contribution,
//! without adding up slots, choosing spells, or evaluating a character.
use crate::{CastingMode, OwnedContentLocator, RecordKey, SpellTradition};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellAdvancement {
    /// A modification of a particular named spell from this source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub affected_spell: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub varies_by_tradition: bool,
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
    /// Automatically use half the class level rounded up.
    HeightenCantrips,
    /// Use a known spell at its printed rank or higher until the next preparations.
    PrepareKnown {
        store: crate::StudySource,
    },
    /// Common list, or both prior access and successful learning.
    PrepareFromList,
    /// Successful instruction adds a spell independently of level.
    LearnInto {
        store: crate::StudySource,
    },
    /// One same-rank swap (including cantrips) on a level with learning.
    SwapOnLearning {
        #[cfg_attr(feature = "openapi", schema(required))]
        protected: Option<crate::ProtectedSpellOrigin>,
    },
    RetrainRepertoire {
        #[cfg_attr(feature = "openapi", schema(required))]
        protected: Option<crate::ProtectedSpellOrigin>,
    },
    LearnHeightenedUnlessSignature,
    /// One per available repertoire rank, heightenable down to printed rank.
    SignaturePerRank,
    ReassignSignatureAtSameRank,
    Adaptation {
        effect: crate::AdaptedSpell,
    },
    /// Total additional highest-rank cleric slots. Their allowed spells
    /// belong to the source's named receipts, independently of capacity.
    FontSlots {
        count: u8,
        permission: FontPermission,
    },
    Contribution {
        rule: crate::SpellContribution,
    },
    /// Daily preparation capacity and the eligible source, independent
    /// of how many cantrips were acquired on entering the archetype.
    PrepareCantrips {
        count: u8,
        pool: crate::SpellPool,
    },
    /// At each new spell rank granted by the same archetype.
    RankAdditions {
        study: crate::RankStudy,
        count: u8,
        pool: crate::SpellPool,
    },
    SpellbookAdditions {
        store: crate::StudySource,
        study: crate::BookStudy,
        count: u8,
        pool: crate::SpellPool,
    },
    RepertoireAdditions {
        study: crate::RepertoireStudy,
        count: u8,
        pool: crate::SpellPool,
        filter: crate::SpellListFilter,
    },
    SpellSlot {
        rank: u8,
        count: u8,
    },
    SlotCapacity {
        increase: u8,
        except_highest_ranks: u8,
    },
    SignatureSpell {
        ordinal: u8,
    },
    UnresolvedSchedule,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontPermission {
    /// Choose once if the deity permits both. Divine intervention can change the decision.
    DeityChoice,
    BattleAura,
}

impl SpellAdvancementEffect {
    /// A lasting permission and the result of exercising it are distinct.
    pub fn duration(&self) -> crate::SpellDuration {
        use crate::{AdaptedSpell as Adapt, SpellDuration::*};
        use SpellAdvancementEffect::*;
        match self {
            Contribution { rule } => rule.duration,
            PrepareKnown { .. }
            | PrepareFromList
            | Adaptation {
                effect: Adapt::PrepareAsClass,
            } => UntilPreparation,
            Adaptation {
                effect:
                    Adapt::ChooseOtherCantrip
                    | Adapt::ChooseCantripOrFirstFromPrior
                    | Adapt::ReplaceSameRank
                    | Adapt::ForbidHeighteningAndSignatureAtFirstRank,
            }
            | HeightenCantrips
            | LearnInto { .. }
            | SwapOnLearning { .. }
            | RetrainRepertoire { .. }
            | LearnHeightenedUnlessSignature
            | SignaturePerRank
            | ReassignSignatureAtSameRank
            | FontSlots { .. }
            | PrepareCantrips { .. }
            | RankAdditions { .. }
            | SpellbookAdditions { .. }
            | RepertoireAdditions { .. }
            | SpellSlot { .. }
            | SlotCapacity { .. }
            | SignatureSpell { .. } => Lasting,
            UnresolvedSchedule => Unknown,
        }
    }
}
