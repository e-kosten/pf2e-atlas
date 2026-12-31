//! One spell consequence, carried either by an exact receipt or by an advancement.
//! The containing grant owns provider, timing, earlier answers and source location.
use crate::SpellTradition;
use serde::{Deserialize, Serialize};

macro_rules! terms {
    ($name:ident { $($variant:ident $({$($field:ident : $ty:ty),+})?),+ $(,)? }) => {
        #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        pub enum $name { $($variant $({$($field : $ty),+})?),+ }
    };
}

terms!(SpellOrigin {
    Class { tradition: SpellTradition },
    Archetype { tradition: SpellTradition },
    Innate { tradition: SpellTradition },
    Granted { tradition: SpellTradition },
    PreviousCastingSource, SelectedTradition, Unknown
});
terms!(SpellRecipient {
    Caster,
    Familiar,
    Eidolon
});
terms!(SpellRank {
    Cantrip, Exact { rank: u8 }, Through { maximum: u8 }, EachAvailable,
    Highest { offset: u8 }, HalfLevelUp,
    Heightening { initial: u8, first_level: u8, interval: u8, increment: u8, maximum: u8 }, SameAsReplaced, SlotMinus { ranks:u8 }, Printed, Unspecified
});
terms!(SpellTrigger {
    Acquisition, Level, NewRank, OrdinarySlot, LevelWithLearning, LearningSuccess,
    DailyPreparations, Retraining, Attunement, Dispersal, Cast, FirstFocus, Recovery, Substitution { minutes: u8 }
});
terms!(SpellDuration {
    Lasting,
    WhileAttuned,
    UntilPreparation,
    OneCast,
    Unknown
});
terms!(SpellPool {
    Named,
    Curriculum,
    CurriculumAndBranch,
    CurriculumAndSin,
    ElementTrait,
    Common,
    CommonOrAccess,
    CommonOrLearned,
    Known,
    Prepared,
    AvailableSlots,
    ChosenSource,
    None
});
terms!(SpellChange {
    List,
    LearnPermission,
    Learned,
    Book,
    Repertoire,
    Familiar,
    Dirge,
    Signature,
    Preparation,
    Capacity,
    Focus,
    FocusPool,
    Innate,
    Casting,
    Substitution,
    Swap,
    Heighten,
    Recall,
    Exchange,
    Restriction,
    Withdrawal,
    Unknown
});
terms!(SpellAmount {
    Add { count: u8 }, Total { count: u8 }, Minimum { count: u8 }, Within { count: u8 },
    Choose { minimum: u8, maximum: u8, distinct: bool },
    Replace { count: u8 }, Exchange { input: u8, output: u8 }, Permission
});
terms!(SpellLimit {
    None, InitialSchool, AdvancedSchool, CurriculumSlot, NewCurriculumRank,
    Muse, Composition, ProtectedCantrip, OncePerDayEach, AtWill,
    PerDay { count:u8 }, OncePerHour, PerWeek { count:u8 }, EveryTenMinutes, SingleUse,
    SharedDailyChoice, PreparedDailyChoice, PreparedCantripChoice, DailyChoice { picks:u8 }, FocusChoice,
    RepertoireRequired, UnspecifiedFrequency, RepertoireChoice { picks:u8 }, RepertoireAddition, ApparitionAddition, DailyCast, AccessibleFocusChoice,
    ExcludeHighest { count: u8 }, RankTen, OncePerRank, InterruptedRetainsOriginal,
    SameRankIncludingCantrip, TwoPreparedOneCast, NoDuration, CriticalFailureAsFailure,
    TwoRanksBelow, QualificationOnly, SummonOrIncarnate, NoCost, Refocus, FocusCost { points:u8 }, SuccessfulCheckAndInstruction, PriorSelection,
    SignatureVersions, SameRankInputs { maximum_increase: u8 }, OneSlotOnly,
    FocusCap { maximum: u8 }, RequiresAttunement, Creed, Channel, BothFonts, Combination, Reservoir, KnownVersion, MissingVersion, Halcyon, EvenLevel, Cold, SpellAttack, InnateChoice, CovenChoice, ListOnly, RestrictedCast, Medic, FocusGrant,
    AncestryInnate, LizardfolkTradition, OtherTradition, AtMost, RetrainingOnly,
    MindOnly, FlexibleCollection, FixedCantrip, CantripChoice, Order, Conflux, StudiousSpell, Grave, Link, HexChoice, Hex, FamiliarChoice, Gift, Bloodline, AdvancedBloodline, GreaterBloodline, Dirge, Familiar, FeyGift, DestroyThrall,
    PrimaryApparition, PsiRecovery, AttunedSignature, MysteryGift, InitialRevelation,
    AdvancedRevelation, GreaterRevelation, DivineAccess, FontPermission, MysterySlot,
    DomainSpell, AdvancedDomain, ApparitionSlot, Disputed
});

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellRule {
    pub origin: SpellOrigin,
    pub recipient: SpellRecipient,
    pub change: SpellChange,
    pub trigger: SpellTrigger,
    pub duration: SpellDuration,
    pub pool: SpellPool,
    pub amount: SpellAmount,
    pub listed_rank: SpellRank,
    pub learned_rank: SpellRank,
    pub cast_rank: SpellRank,
    pub slot_rank: SpellRank,
    pub limit: SpellLimit,
}

impl SpellRule {
    /// A spontaneous caster can learn a heightened version at the new slot rank.
    pub fn candidate_rank(self) -> SpellRank {
        if (self.trigger == SpellTrigger::OrdinarySlot || self.limit == SpellLimit::Cold)
            && let SpellRank::Exact { rank } = self.learned_rank
        {
            SpellRank::Through { maximum: rank }
        } else {
            self.learned_rank
        }
    }
    pub fn picks(self) -> Option<u8> {
        if let SpellAmount::Choose { maximum, .. } = self.amount {
            Some(maximum)
        } else {
            None
        }
    }
    /// Some named choices share an allowance across printed ranks.
    /// Keep each member's actual rank on the individual receipt.
    pub fn selection_rank(self) -> SpellRank {
        match self.limit {
            SpellLimit::SharedDailyChoice
            | SpellLimit::PreparedDailyChoice
            | SpellLimit::DailyChoice { .. }
            | SpellLimit::AccessibleFocusChoice
            | SpellLimit::FocusChoice => SpellRank::Unspecified,
            _ => self.listed_rank,
        }
    }
    pub fn is_list_pick(self) -> bool {
        matches!(
            self.pool,
            SpellPool::Common | SpellPool::CommonOrAccess | SpellPool::CommonOrLearned
        ) && self.picks().is_some()
    }
    pub fn tradition(self) -> Option<SpellTradition> {
        match self.origin {
            SpellOrigin::Class { tradition }
            | SpellOrigin::Granted { tradition }
            | SpellOrigin::Archetype { tradition }
            | SpellOrigin::Innate { tradition } => Some(tradition),
            _ => None,
        }
    }
}
impl SpellChange {
    pub const NAMES: &'static [&'static str] = &[
        "list",
        "learn_permission",
        "learned",
        "book",
        "repertoire",
        "familiar",
        "dirge",
        "signature",
        "preparation",
        "capacity",
        "focus",
        "focus_pool",
        "innate",
        "casting",
        "substitution",
        "swap",
        "heighten",
        "recall",
        "exchange",
        "restriction",
        "withdrawal",
    ];
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::List => "list",
            Self::LearnPermission => "learn_permission",
            Self::Learned => "learned",
            Self::Book => "book",
            Self::Repertoire => "repertoire",
            Self::Familiar => "familiar",
            Self::Dirge => "dirge",
            Self::Signature => "signature",
            Self::Preparation => "preparation",
            Self::Capacity => "capacity",
            Self::Focus => "focus",
            Self::FocusPool => "focus_pool",
            Self::Innate => "innate",
            Self::Casting => "casting",
            Self::Substitution => "substitution",
            Self::Swap => "swap",
            Self::Heighten => "heighten",
            Self::Recall => "recall",
            Self::Exchange => "exchange",
            Self::Restriction => "restriction",
            Self::Withdrawal => "withdrawal",
            Self::Unknown => return None,
        })
    }
}

/// Semantic reference to one decision. Members supplied by a selected branch
/// or sin share the parent's budget, even though each has its own witness.
/// A consumer binds the actual occurrence if the provider is taken twice.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellSelection {
    pub owner: crate::RecordKey,
    pub field: String,
    pub pool: SpellPool,
    pub rank: SpellRank,
    pub amount: SpellAmount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub extension: Option<crate::RecordKey>,
}

impl SpellSelection {
    pub fn same_budget(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.field == other.field
            && self.pool == other.pool
            && self.rank == other.rank
            && self.amount == other.amount
    }
}
