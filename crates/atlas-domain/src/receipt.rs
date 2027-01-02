//! A record awarded by a progression step, including the arguments passed to it.
use crate::{Contributor, FeatSubstitution, GrantChoice, ProgressionGrantTriggerTiming, RecordKey};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptLane {
    Scheduled,
    Fixed,
    Declared,
    Outcome,
}

impl ReceiptLane {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Fixed => "fixed",
            Self::Declared => "declared",
            Self::Outcome => "outcome",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptRole {
    Automatic,
    Conditional,
    Offer,
    DisplayOnly,
}

impl ReceiptRole {
    /// A selector may merely implement an automatic benefit.
    pub fn contributed_selection(self) -> Option<crate::OutcomeSelection> {
        match self {
            Self::Offer => Some(crate::OutcomeSelection::Named),
            Self::Conditional => Some(crate::OutcomeSelection::Automatic),
            _ => None,
        }
    }

    pub fn contribution_role(self) -> Option<crate::query::ContributionRole> {
        use crate::query::ContributionRole;
        match self {
            Self::Conditional => Some(ContributionRole::ConditionalGrants),
            Self::Offer => Some(ContributionRole::Offers),
            Self::Automatic | Self::DisplayOnly => None,
        }
    }

    pub fn as_str(self) -> Option<&'static str> {
        if self == Self::Automatic {
            return Some("grants");
        }
        self.contribution_role().map(|role| role.as_str())
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub target: RecordKey,
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub occurrence: Option<String>,
    pub lane: ReceiptLane,
    pub role: ReceiptRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributor: Option<Contributor>,
    /// The spell's printed rank and traditions remain properties of the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell: Option<SpellBenefit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub substitution: Option<FeatSubstitution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub declaration: Option<AwardDeclaration>,
}

impl Receipt {
    /// Does this Psi Development option share its exact mind-hosted
    /// member with the earlier standard cantrip offered at dedication?
    pub fn matches_prior_cantrip(&self, earlier: &Receipt) -> bool {
        use crate::{ContributionMember, DeferredGrantScope};
        let (Some(next), Some(first)) = (&self.contributor, &earlier.contributor) else {
            return false;
        };
        next.scope == DeferredGrantScope::PsychicDedication
            && first.scope == DeferredGrantScope::PsychicFirstCantrip
            && next.selector.is_some()
            && first.selector.is_none()
            && next.member == Some(ContributionMember::Standard)
            && first.member == next.member
            && next.producer == first.producer
            && next.producer_field == first.producer_field
            && next.option == first.option
            && next
                .prior
                .as_ref()
                .is_some_and(|prompt| prompt.owner == next.producer)
            && next.prior == first.prior
            && self.target == earlier.target
            && self.role == ReceiptRole::Offer
            && self.role == earlier.role
            && self.lane == ReceiptLane::Outcome
            && self.lane == earlier.lane
            && self.spell
                == Some(SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Standard,
                })
            && self.spell == earlier.spell
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwardDeclaration {
    /// The effective duplicate policy of a checked GrantItem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub allow_duplicate: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<GrantChoice>,
    pub evaluation: ProgressionGrantTriggerTiming,
    /// Authored flags. Omission differs from an explicit false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub in_memory_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub reevaluate_on_update: Option<bool>,
}

/// What this particular route supplies. List access is neither an extra
/// spell slot nor a choice of one item from the deity's list.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellBenefit {
    Focus {
        origin: crate::SpellOrigin,
        rank: crate::SpellRank,
        role: crate::FocusSpell,
    },
    Innate {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        cast_rank: crate::SpellRank,
        uses: InnateUses,
        recipient: crate::SpellRecipient,
        duration: crate::SpellDuration,
        trigger: crate::SpellTrigger,
    },
    /// A spellbook option at the listed rank. Later ranks open when the
    /// caster first gains that rank, separately from curriculum capacity.
    Curriculum {
        tradition: crate::SpellTradition,
        pool: crate::SpellPool,
        rank: crate::SpellRank,
    },
    /// The result of the existing cleric font decision. This permission
    /// consumes a restricted font slot, never a second choice of font.
    FontPreparation {
        font: crate::DivineFont,
    },
    /// Use this action without preparing the target. Sacrifice one
    /// preparation to cast the target once at the sacrificed rank.
    SacrificePreparation {
        action: RecordKey,
        minimum_remaining_slot: u8,
        minimum_prepared_rank: u8,
    },
    RepertoireEntry {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        learned_rank: crate::SpellRank,
        grant: RepertoireGrant,
        trigger: crate::SpellTrigger,
    },
    Study {
        origin: crate::SpellOrigin,
        learned_rank: crate::SpellRank,
        grant: StudyGrant,
        trigger: crate::SpellTrigger,
    },
    SpellList {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        access: ListAccess,
        trigger: crate::SpellTrigger,
    },
    Prepare {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        permission: PreparationGrant,
    },
    Substitute {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        replacement: Replacement,
    },
    Cast {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        cast_rank: crate::SpellRank,
        uses: CastGrant,
        recipient: crate::SpellRecipient,
        duration: crate::SpellDuration,
        trigger: crate::SpellTrigger,
    },
    HeightenGrant {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        cast_rank: crate::SpellRank,
    },
    SignatureIfKnown {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
    },
    FreeLearning {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        condition: crate::SpellItemUse,
    },
    RitualChoice {
        rank: u8,
        count: u8,
    },
    PsiCantrip {
        role: PsiCantripRole,
    },
    Repertoire {
        rank: u8,
    },
    Devotion {
        #[cfg_attr(feature = "openapi", schema(required))]
        requires_font: Option<crate::DivineFont>,
    },
    Ritual,
    ClericList {
        rank: u8,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PsiCantripRole {
    Standard,
    Surface,
    Deeper,
    Deepest,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
pub enum InnateUses {
    AtWill,
    SharedDaily,
    OncePerDayEach,
    EveryTenMinutes,
    OncePerHour,
    PerDay {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        count: u8,
    },
    PerWeek {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        count: u8,
    },
    SingleUse,
    UnspecifiedFrequency,
    ConvertedFocus,
    ConvertedFocusCantrip,
    DailyRoll {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        rolls: u8,
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        sides: u8,
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        face: u8,
    },
    DailyChoice {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        count: u8,
    },
    PreparedCantripChoice,
    PreparedDailyChoice,
    InnateChoice,
    PermanentSelfChoice {
        lower: crate::SpellUse,
        higher: crate::SpellUse,
    },
    PetSpell {
        hourly: bool,
    },
    MythicInnateChoice {
        #[serde(deserialize_with = "crate::spell_rule::ranked")]
        school_maximum: u8,
    },
    SharedInnateChoice {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        daily: u8,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
pub enum RepertoireGrant {
    Gift,
    MysteryGift,
    Muse,
    AttunedSignature,
    ApparitionAddition,
    RepertoireAddition,
    RepertoireChoice {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        count: u8,
    },
    FixedCantrip,
    CantripChoice,
    TemporaryRepertoire,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
pub enum CastGrant {
    RestrictedCast,
    DailyOneActionOnOwner,
    RepertoireRequired,
    OnDeath,
    DailyCast,
    Fervor,
    SlotFreeChoice,
    SlotFreeAlternative,
    FrequencyChoice {
        #[serde(deserialize_with = "crate::spell_rule::positive")]
        daily: u8,
    },
    Halcyon,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
pub enum PreparationGrant {
    Creed {
        slot: u8,
    },
    BattleFont,
    BothFonts,
    Restricted {
        cast_rank: crate::SpellRank,
    },
    Item {
        condition: crate::SpellItemUse,
        cast_rank: crate::SpellRank,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudyGrant {
    StudiousSpell,
    Keepsake,
    Familiar,
    FamiliarOffList,
    FamiliarChoice,
    Dirge,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListAccess {
    ListOnly,
    FocusAccess,
    CurriculumAccess,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Replacement {
    Channel,
    PreparedReplacement,
    TurnReplacement,
}
impl Replacement {
    pub fn trigger(self) -> crate::SpellTrigger {
        use crate::SpellTrigger::*;
        match self {
            Self::Channel => Cast,
            Self::TurnReplacement => Substitution { minutes: 0 },
            Self::PreparedReplacement => Substitution { minutes: 10 },
        }
    }
}
impl SpellBenefit {
    pub fn duration(&self) -> crate::SpellDuration {
        use crate::SpellDuration::*;
        match self {
            Self::Focus {
                role: crate::FocusSpell::Grant { duration, .. },
                ..
            } => *duration,
            Self::Focus {
                role: crate::FocusSpell::PrimaryApparition,
                ..
            } => WhileAttuned,
            Self::Focus { .. } => Lasting,
            Self::Innate { duration, .. } | Self::Cast { duration, .. } => *duration,
            Self::RepertoireEntry {
                grant: RepertoireGrant::AttunedSignature,
                ..
            } => WhileAttuned,
            Self::RepertoireEntry {
                grant: RepertoireGrant::TemporaryRepertoire,
                ..
            } => UntilReusePreparationOrDay,
            Self::FreeLearning { condition, .. }
            | Self::Prepare {
                permission: PreparationGrant::Item { condition, .. },
                ..
            } => Item {
                condition: *condition,
            },
            Self::Substitute {
                replacement: Replacement::Channel,
                ..
            } => OneCast,
            Self::Substitute { .. } | Self::Prepare { .. } => UntilPreparation,
            Self::RepertoireEntry { .. }
            | Self::Study { .. }
            | Self::SpellList { .. }
            | Self::HeightenGrant { .. }
            | Self::SignatureIfKnown { .. }
            | Self::RitualChoice { .. } => Lasting,
            Self::FontPreparation { .. } => UntilPreparation,
            Self::SacrificePreparation { .. } => OneCast,
            Self::Curriculum { .. }
            | Self::PsiCantrip { .. }
            | Self::Repertoire { .. }
            | Self::Devotion { .. }
            | Self::Ritual
            | Self::ClericList { .. } => Lasting,
        }
    }

    pub fn change(&self) -> crate::SpellChange {
        use crate::SpellChange::*;
        match self {
            Self::Study { grant, .. } => match grant {
                StudyGrant::Familiar | StudyGrant::FamiliarOffList | StudyGrant::FamiliarChoice => {
                    Familiar
                }
                StudyGrant::Dirge => Dirge,
                StudyGrant::StudiousSpell | StudyGrant::Keepsake => Book,
            },
            Self::SpellList { .. } => List,
            Self::Prepare { .. } => Preparation,
            Self::Cast { .. } => Casting,
            Self::Substitute { .. } => Substitution,
            Self::RitualChoice { .. } => Learned,
            Self::HeightenGrant { .. } => Heighten,
            Self::SignatureIfKnown { .. } => Signature,
            Self::FreeLearning { .. } => LearnPermission,
            Self::RepertoireEntry { .. } => Repertoire,
            Self::Curriculum { .. } => Book,
            Self::Innate { .. } => Innate,
            Self::FontPreparation { .. } => Preparation,
            Self::SacrificePreparation { .. } => Substitution,
            Self::ClericList { .. } => List,
            Self::Repertoire { .. } => Repertoire,
            Self::Focus { .. } | Self::PsiCantrip { .. } | Self::Devotion { .. } => Focus,
            Self::Ritual => Learned,
        }
    }

    /// The allowance belongs to the prompt. Every eligible receipt on
    /// that prompt must agree, including a branch extending its roster.
    pub fn choice_terms(&self) -> Option<(crate::SpellPool, crate::SpellRank, crate::SpellAmount)> {
        use crate::{FocusSpell as F, SpellAmount, SpellRank};
        use InnateUses as I;
        use RepertoireGrant as R;
        use SpellRank::Unspecified;
        let (pool, rank, count, distinct) = match self {
            Self::Innate {
                uses, listed_rank, ..
            } => match uses {
                I::DailyRoll { rolls, .. } => (crate::SpellPool::Named, Unspecified, *rolls, false),
                I::DailyChoice { count } => (crate::SpellPool::Named, Unspecified, *count, true),
                I::MythicInnateChoice { .. }
                | I::PetSpell { .. }
                | I::PreparedDailyChoice
                | I::SharedDaily => (crate::SpellPool::Named, Unspecified, 1, true),
                I::InnateChoice | I::SharedInnateChoice { .. } | I::PreparedCantripChoice => {
                    (crate::SpellPool::Named, *listed_rank, 1, true)
                }
                _ => return None,
            },
            Self::RitualChoice { count, .. } => {
                (crate::SpellPool::Named, Unspecified, *count, true)
            }
            Self::RepertoireEntry {
                grant: R::TemporaryRepertoire,
                ..
            }
            | Self::Cast {
                uses: CastGrant::SlotFreeChoice,
                ..
            } => (crate::SpellPool::Named, Unspecified, 1, true),
            Self::Cast {
                uses: CastGrant::FrequencyChoice { .. },
                listed_rank: rank,
                ..
            }
            | Self::RepertoireEntry {
                grant: R::CantripChoice,
                listed_rank: rank,
                ..
            }
            | Self::Study {
                grant: StudyGrant::FamiliarChoice,
                learned_rank: rank,
                ..
            } => (crate::SpellPool::Named, *rank, 1, true),
            Self::RepertoireEntry {
                grant: R::RepertoireChoice { count },
                listed_rank,
                ..
            } => (crate::SpellPool::Named, *listed_rank, *count, true),
            Self::Curriculum { pool, rank, .. } => {
                let count = match rank {
                    SpellRank::Exact { rank: 1 } => 2,
                    SpellRank::Cantrip | SpellRank::Exact { rank: 2..=10 } => 1,
                    _ => return None,
                };
                (*pool, *rank, count, true)
            }
            Self::Focus { role, rank, .. } => {
                let rank = match role {
                    F::FocusChoice | F::AccessibleFocusChoice => Unspecified,
                    F::DomainSpell
                    | F::AdvancedDomain
                    | F::AlternateDomain
                    | F::OrderChoice
                    | F::HexChoice => *rank,
                    _ => return None,
                };
                (crate::SpellPool::Named, rank, 1, true)
            }
            _ => return None,
        };
        Some((
            pool,
            rank,
            SpellAmount::Choose {
                minimum: count,
                maximum: count,
                distinct,
            },
        ))
    }
}
