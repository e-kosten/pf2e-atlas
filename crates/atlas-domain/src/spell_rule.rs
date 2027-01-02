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
    Follower,
    Ally,
    Familiar,
    Eidolon
});
terms!(SpellRank {
    Arcana { base:u8,master:u8,legendary:u8 },
    BloodMagic { base:u8, surging:u8, exultant:u8 },
    Cantrip, CantripOrFirst, Exact { rank: u8 }, Through { maximum: u8 }, EachAvailable,
    Highest { offset: u8 }, HalfLevelUp, HalfLevelMinus { ranks: u8 },
    Heightening { initial: u8, first_level: u8, interval: u8, increment: u8, maximum: u8 }, SameAsReplaced, SlotMinus { ranks:u8 }, Printed, Unspecified
});
terms!(SpellTrigger {
    Acquisition, WithoutSlotCasting, PriorSlotCasting, Level, NewRank, OrdinarySlot, LevelWithLearning, LearningSuccess,
    AfterHarvestBlood { per_hour:u8 }, AbsorbSpell, DomainClaim { maximum:u8 }, PsychicDuelStart,
    DailyPreparations, Retraining, RetrainingDays { days:u8 }, Attunement, Dispersal, Cast, FirstFocus, Recovery, Substitution { minutes: u8 }
});
/// The condition on the item-supplied permission. A spell learned with
/// an item's help has its own lifetime, independent of this permission.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellItemUse {
    Worn,
    WornOrBonded,
    Held,
    Wielded,
    Resonant,
    Wayfinder,
    Orbiting,
    PlayingInstrument,
    Consultation,
    Preparation,
}
terms!(SpellDuration {
    Lasting,
    WhileAttuned,
    Item { condition: SpellItemUse },
    WithinTerritory,
    UntilEndOfTurn,
    UntilNextTurn,
    UntilEndOfNextTurn,
    UntilRestored,
    OneDay,
    UntilPreparation,
    OneCast,
    Minutes { minutes:u8 },
    UntilReusePreparationOrDay,
    Unknown
});
impl SpellDuration {
    pub fn requires_item(self) -> bool {
        matches!(self, Self::Item { .. })
    }
}

terms!(SpellPool {
    Named,
    Curriculum,
    CurriculumAndBranch,
    CurriculumAndSin,
    ElementTrait,
    Common,
    CommonOrAccess,
    CommonOrAccessAndLearned,
    CommonOrLearned,
    CommonOrLearnedOrAccess,
    Known,
    Spellbook,
    SpellbookOrRepertoire,
    ContractFolio,
    Familiar,
    Dirge,
    Keepsake,
    Prepared,
    AvailableSlots,
    DeitySpells,
    BondedApparition,
    RedMantisSchool,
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
    Replace { count: u8 }, Exchange { input: u8, output: u8 }, Refill, Temporary { count: u8 }, Permission
});
/// Exclusions apply to an acquisition source, not every copy of a spell.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedSpellOrigin {
    Bloodline,
    Link,
}

/// A mutually exclusive use of the same spell. The printed duration applies
/// when the selected option does not override it.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellUse {
    pub rank: u8,
    pub daily: u8,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub minutes: Option<u16>,
}

// Only restrictions which affect the selectable list or its qualification.
// Per-spell uses and other consequences belong to the grant itself.
terms!(SpellListFilter {
    Ordinary, SpellAttack, MinimumSpellAttacks { count:u8 }, Cold, FeyGift,
    BloodlineGiftPool, ConsciousMindGiftPool, MysteryGiftPool,
    IllusionOrMental, Damage { deals_damage:bool }
});
// The list used for the pick differs from the class tradition used to cast.
// All consequences refer to the same selection within this grant.
terms!(AdaptedSpell {
    ChooseOtherCantrip,
    ChooseCantripOrFirstFromPrior,
    PrepareAsClass,
    ReplaceSameRank,
    ForbidHeighteningAndSignatureAtFirstRank
});
impl AdaptedSpell {
    pub fn change(self) -> SpellChange {
        match self {
            Self::ChooseOtherCantrip | Self::ChooseCantripOrFirstFromPrior => {
                SpellChange::LearnPermission
            }
            Self::PrepareAsClass => SpellChange::Preparation,
            Self::ReplaceSameRank => SpellChange::Swap,
            Self::ForbidHeighteningAndSignatureAtFirstRank => SpellChange::Restriction,
        }
    }
}
terms!(StudySource {
    Spellbook,
    Dirge,
    Familiar,
    Keepsake
});
terms!(BookStudy {
    Cantrips, FirstRank, Level { maximum:u8 },
    Slot { rank:u8 }, UpToSlot { rank:u8 }, Keepsake { slot:u8, maximum:u8 }
});
terms!(RepertoireStudy {
    Cantrips, WithoutSlots, FirstRank, OrdinarySlot { rank:u8 },
    Slot { rank:u8 }, TenthRank
});
terms!(RankStudy {
    Book { store:StudySource, lower:bool }, Repertoire { filter:SpellListFilter }
});
terms!(SpellLimit {
    OptionalExtension { minutes:u8, reuse_minutes:u8 }, EffectDuration { minutes:u8 }, OptionalEffects { rank:u8 },
    CannotRetain, RetainSameTradition, SelectedSpells,
    FocusAccess, OnDeath, CurriculumAccess, ConvertedFocus, TemporaryRepertoire, HeightenedGrant,
    DailyRoll { rolls:u8, sides:u8, face:u8 }, FrequencyChoice { daily:u8 }, TurnReplacement,
    None, InitialSchool, AdvancedSchool, CurriculumSlot,
    Muse, Composition, ProtectedCantrip, OncePerDayEach, AtWill, AtWillDamage { deals_damage: bool }, NewRituals, ReplacedSpell { class_grant: bool },
    PerDay { count:u8 }, OncePerHour, PerWeek { count:u8 }, EveryTenMinutes, SingleUse,
    SharedDailyChoice, PreparedDailyChoice, PreparedCantripChoice, DailyChoice, FocusChoice,
    RepertoireRequired, UnspecifiedFrequency, RepertoireChoice, RepertoireAddition, ApparitionAddition, DailyCast, SlotFreeChoice, SlotFreeAlternative, Fervor, FervorFocus, AccessibleFocusChoice,
    ExcludeHighest { count: u8 }, RankTen, OncePerRank, InterruptedRetainsOriginal,
    ProtectedRepertoire { origin: ProtectedSpellOrigin }, DistinctRanks,
    PermanentSelfChoice { lower:SpellUse, higher:SpellUse }, SharedInnateChoice { daily:u8 },
    MythicInnateChoice { school_maximum:u8 }, BattleFont, ReplacementSlots { next_lower:u8 },
    SignatureBattleForm { daily:u8 }, TwoPreparedOneCast, NoDuration, CriticalFailureAsFailure,
    TwoRanksBelow, QualificationOnly, SummonOrIncarnate, NoCost, Refocus, RefocusWithBond, RefocusAfterSpending, DailyRefill, FocusCost { points:u8 }, SuccessfulCheckAndInstruction, RetryAfterLevelGain, PriorSelection,
    ConsumeWrittenSpell { minutes:u8 }, OtherWitchFamiliar,
    // Use this grimoire at preparation and already be able to prepare the stated rank.
    GrimoirePreparation,
    SignatureVersions, SameRankInputs { maximum_increase: u8 }, OneSlotOnly,
    // Take the greater of the focus spell count and the attuned apparition
    // count (optionally only primaries), then apply the maximum.
    FocusByApparitions { maximum: u8, primary_only: bool },
    FocusBySpells { maximum: u8 }, FocusCap { maximum: u8 }, RequiresAttunement, Creed, Channel, BothFonts, Combination, Reservoir, KnownVersion, MissingVersion, Halcyon, EvenLevel, SpellAttack, IllusionOrMental, PetSpell { hourly:bool }, MentalNotKnown { daily:u8, minutes:u8 }, InnateChoice, ListOnly, RestrictedCast, Medic, FocusGrant,
    AncestryInnate, LizardfolkTradition, AtMost, RetrainingOnly,
    MindOnly, FlexibleCollection, FixedCantrip, CantripChoice, Order, Conflux, StudiousSpell, Grave, Link, HexChoice, Hex, FamiliarChoice, Gift, Bloodline, AdvancedBloodline, GreaterBloodline, Dirge, Familiar, FeyGift, DestroyThrall,
    PrimaryApparition, PsiRecovery, AttunedSignature, MysteryGift, InitialRevelation,
    AdvancedRevelation, GreaterRevelation, DivineAccess, FontPermission, MysterySlot,
    ConvertedFocusCantrip, FreeLearning, Keepsake, PreparedReplacement, SlotPermission, SignatureIfKnown, SharedEidolonUses,
    DomainSpell, AlternateDomain, AdvancedDomain, ApparitionSlot, Disputed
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

/// A query projection of one resolved opportunity. It never gets stored or
/// used as a grant, and cannot turn an unresolved slot trigger into a pick.
#[derive(Clone, Copy, Debug)]
pub struct SpellPick {
    pub change: SpellChange,
    pub pool: SpellPool,
    pub recipient: SpellRecipient,
    pub learned_rank: SpellRank,
    pub trigger: SpellTrigger,
    pub filter: SpellListFilter,
    pub count: u8,
}
impl StudySource {
    pub fn destination(self) -> SpellChange {
        match self {
            Self::Spellbook | Self::Keepsake => SpellChange::Book,
            Self::Familiar => SpellChange::Familiar,
            Self::Dirge => SpellChange::Dirge,
        }
    }
}
impl crate::SpellAdvancementEffect {
    pub fn pick(&self) -> Option<SpellPick> {
        use SpellListFilter as Filter;
        use SpellRank as Rank;
        use SpellTrigger as When;
        let (change, pool, count, learned_rank, trigger, filter, recipient) = match *self {
            Self::SpellbookAdditions {
                store,
                study,
                pool,
                count,
            } => {
                let (rank, trigger) = match study {
                    BookStudy::Cantrips => (Rank::Cantrip, When::Acquisition),
                    BookStudy::FirstRank => (Rank::Exact { rank: 1 }, When::Acquisition),
                    BookStudy::Level { maximum } => (Rank::Through { maximum }, When::Level),
                    BookStudy::Slot { rank } => (Rank::Exact { rank }, When::NewRank),
                    BookStudy::UpToSlot { rank } => {
                        (Rank::Through { maximum: rank }, When::NewRank)
                    }
                    BookStudy::Keepsake { maximum, .. } => {
                        (Rank::Through { maximum }, When::NewRank)
                    }
                };
                let recipient = if store == StudySource::Familiar {
                    SpellRecipient::Familiar
                } else {
                    SpellRecipient::Caster
                };
                (
                    store.destination(),
                    pool,
                    count,
                    rank,
                    trigger,
                    Filter::Ordinary,
                    recipient,
                )
            }
            Self::RepertoireAdditions {
                study,
                pool,
                count,
                filter,
            } => {
                let (rank, trigger) = match study {
                    RepertoireStudy::Cantrips => (Rank::Cantrip, When::Acquisition),
                    RepertoireStudy::WithoutSlots => (Rank::Cantrip, When::WithoutSlotCasting),
                    RepertoireStudy::FirstRank => (Rank::Exact { rank: 1 }, When::Acquisition),
                    RepertoireStudy::TenthRank => (Rank::Exact { rank: 10 }, When::Acquisition),
                    RepertoireStudy::OrdinarySlot { rank } => {
                        (Rank::Exact { rank }, When::OrdinarySlot)
                    }
                    RepertoireStudy::Slot { rank } => (Rank::Exact { rank }, When::NewRank),
                };
                (
                    SpellChange::Repertoire,
                    pool,
                    count,
                    rank,
                    trigger,
                    filter,
                    SpellRecipient::Caster,
                )
            }
            Self::Adaptation {
                effect: AdaptedSpell::ChooseCantripOrFirstFromPrior,
            } => (
                SpellChange::LearnPermission,
                SpellPool::CommonOrAccess,
                1,
                Rank::CantripOrFirst,
                When::Acquisition,
                Filter::Ordinary,
                SpellRecipient::Caster,
            ),
            Self::Rule { rule } if rule.is_list_pick() => {
                let filter = match rule.limit {
                    SpellLimit::FeyGift => Filter::FeyGift,
                    SpellLimit::AtWillDamage { deals_damage } => Filter::Damage { deals_damage },
                    SpellLimit::IllusionOrMental => Filter::IllusionOrMental,
                    _ => Filter::Ordinary,
                };
                (
                    rule.change,
                    rule.pool,
                    rule.picks()?,
                    rule.learned_rank,
                    rule.trigger,
                    filter,
                    rule.recipient,
                )
            }
            _ => return None,
        };
        Some(SpellPick {
            change,
            pool,
            count,
            learned_rank,
            trigger,
            filter,
            recipient,
        })
    }
}
impl SpellPick {
    /// These additions recur each level, sharing one allowance across ranks.
    pub fn adds_each_level(self) -> bool {
        self.trigger == SpellTrigger::Level
            && matches!(
                self.change,
                SpellChange::Book | SpellChange::Dirge | SpellChange::Familiar
            )
    }

    /// A spontaneous caster can learn a heightened version at the new slot rank.
    pub fn candidate_rank(self) -> SpellRank {
        if (self.trigger == SpellTrigger::OrdinarySlot || self.filter == SpellListFilter::Cold)
            && let SpellRank::Exact { rank } = self.learned_rank
        {
            SpellRank::Through { maximum: rank }
        } else {
            self.learned_rank
        }
    }
    /// A rank on the graph is an acquisition rank. Only mixed choices and
    /// recurring book additions split their ordinary domain by printed rank.
    pub fn graph_rank(self) -> Option<(u8, bool)> {
        Some(match self.learned_rank {
            SpellRank::Cantrip => (0, false),
            SpellRank::CantripOrFirst => (1, true),
            SpellRank::Exact { rank } => (rank, false),
            SpellRank::Through { maximum } => (maximum, self.adds_each_level()),
            _ => return None,
        })
    }
}
impl SpellRule {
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
            SpellLimit::TemporaryRepertoire
            | SpellLimit::DailyRoll { .. }
            | SpellLimit::NewRituals
            | SpellLimit::PreparedDailyChoice
            | SpellLimit::DailyChoice
            | SpellLimit::SlotFreeChoice
            | SpellLimit::PetSpell { .. }
            | SpellLimit::MythicInnateChoice { .. }
            | SpellLimit::AccessibleFocusChoice
            | SpellLimit::FocusChoice => SpellRank::Unspecified,
            _ => self.listed_rank,
        }
    }
    pub fn is_list_pick(self) -> bool {
        matches!(
            self.pool,
            SpellPool::Common
                | SpellPool::CommonOrAccess
                | SpellPool::CommonOrAccessAndLearned
                | SpellPool::CommonOrLearned
                | SpellPool::CommonOrLearnedOrAccess
        ) && self.picks().is_some()
            && matches!(
                self.learned_rank,
                SpellRank::Exact { .. }
                    | SpellRank::Through { .. }
                    | SpellRank::Cantrip
                    | SpellRank::CantripOrFirst
            )
    }
    pub fn tradition(self) -> Option<SpellTradition> {
        self.origin.tradition()
    }
}
impl SpellOrigin {
    pub fn tradition(self) -> Option<SpellTradition> {
        match self {
            Self::Class { tradition }
            | Self::Granted { tradition }
            | Self::Archetype { tradition }
            | Self::Innate { tradition } => Some(tradition),
            _ => None,
        }
    }
}
impl SpellListFilter {
    pub fn includes_repertoire_gifts(self) -> bool {
        matches!(
            self,
            Self::BloodlineGiftPool | Self::ConsciousMindGiftPool | Self::MysteryGiftPool
        )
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

/// The initial and advanced spells share a domain. Source page IDs
/// identify entries in the Domains journal independently of their order.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellDomain {
    pub slug: String,
    pub page: String,
    pub initial: crate::RecordKey,
    pub advanced: crate::RecordKey,
}

/// One permitted occurrence of a repeated selection. Later occurrences
/// require the preceding answer from this same allowance.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellOccurrence {
    pub ordinal: u8,
    pub minimum_level: u8,
    pub exclude_previous: bool,
    /// A new selection can also heighten earlier answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub heighten_all_to: Option<u8>,
}

/// Consequence of a list selection, distinct from the borrowed source receipt.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SpellAdmission {
    Repertoire { class: crate::RecordKey, level: u8 },
    AlreadyGranted { provider: crate::RecordKey },
    Unresolved,
}

/// Semantic reference to one decision. Members supplied by a selected branch
/// or sin share the parent's budget, even though each has its own witness.
/// A consumer binds the actual occurrence if the provider is taken twice.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellSelection {
    /// Only occurrences permitting this specific member, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<SpellOccurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub admission: Option<SpellAdmission>,
    /// Records supplying an indirect member. These witnesses do not create
    /// additional picks or replace the provider's own decision identity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppliers: Vec<crate::RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub domain: Option<SpellDomain>,
    pub owner: crate::RecordKey,
    pub field: String,
    pub pool: SpellPool,
    pub rank: SpellRank,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub extension: Option<crate::RecordKey>,
}
