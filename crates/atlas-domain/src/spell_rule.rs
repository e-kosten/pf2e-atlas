//! One spell consequence, carried either by an exact receipt or by an advancement.
//! The containing grant owns provider, timing, earlier answers and source location.
use crate::SpellTradition;
use serde::{Deserialize, Serialize};

macro_rules! terms {
    ($name:ident { $($variant:ident $({$($(#[$check:meta])* $field:ident : $ty:ty),+})?),+ $(,)? }) => {
        #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        pub enum $name { $($variant $({$($(#[$check])* $field : $ty),+})?),+ }
    };
}

pub(super) fn positive<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    std::num::NonZeroU8::deserialize(d).map(std::num::NonZeroU8::get)
}

pub(super) fn ranked<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match u8::deserialize(d)? {
        rank @ 1..=10 => Ok(rank),
        _ => Err(serde::de::Error::custom(
            "expected a spell rank from 1 to 10",
        )),
    }
}

terms!(SpellOrigin {
    Class { tradition: SpellTradition },
    Archetype { tradition: SpellTradition },
    Innate { tradition: SpellTradition },
    Granted { tradition: SpellTradition },
    PreviousCastingSource, SelectedTradition, Unknown
});
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellRecipient {
    Caster,
    Follower,
    Ally,
    Familiar,
    Eidolon,
}
terms!(SpellRank { Unspecified,
    Arcana { #[serde(deserialize_with = "ranked")] base:u8,#[serde(deserialize_with = "ranked")] master:u8,#[serde(deserialize_with = "ranked")] legendary:u8 },
    BloodMagic { #[serde(deserialize_with = "ranked")] base:u8, #[serde(deserialize_with = "ranked")] surging:u8, #[serde(deserialize_with = "ranked")] exultant:u8 },
    Cantrip, CantripOrFirst, Exact { #[serde(deserialize_with = "ranked")] rank: u8 }, Through { #[serde(deserialize_with = "ranked")] maximum: u8 }, EachAvailable,
    Highest { offset: u8 }, HalfLevelUp, HalfLevelMinus { #[serde(deserialize_with = "positive")] ranks: u8 },
    Heightening { #[serde(deserialize_with = "ranked")] initial: u8, #[serde(deserialize_with = "positive")] first_level: u8, #[serde(deserialize_with = "positive")] interval: u8, #[serde(deserialize_with = "positive")] increment: u8, #[serde(deserialize_with = "ranked")] maximum: u8 }, SameAsReplaced, SlotMinus { #[serde(deserialize_with = "positive")] ranks:u8 }, Printed
});
terms!(SpellTrigger {
    Acquisition, WithoutSlotCasting, PriorSlotCasting, Level, NewRank, OrdinarySlot, LevelWithLearning, LearningSuccess,
    AfterHarvestBlood { #[serde(deserialize_with = "positive")] per_hour:u8 }, AbsorbSpell, ConcentrateAction, DomainClaim { #[serde(deserialize_with = "positive")] maximum:u8 }, PsychicDuelStart,
    DailyPreparations, Retraining, RetrainingDays { #[serde(deserialize_with = "positive")] days:u8 }, Attunement, Dispersal, Cast, FirstFocus, Recovery, Substitution { minutes: u8 }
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
    Minutes { #[serde(deserialize_with = "positive")] minutes:u8 },
    UntilReusePreparationOrDay,
    Unknown
});
impl SpellDuration {
    pub fn requires_item(self) -> bool {
        matches!(self, Self::Item { .. })
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellPool {
    None,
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
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellChange {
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
    Unknown,
}
terms!(SpellAmount { Permission,
    Add { #[serde(deserialize_with = "positive")] count: u8 }, Total { #[serde(deserialize_with = "positive")] count: u8 }, Within { #[serde(deserialize_with = "positive")] count: u8 },
    Choose { minimum: u8, #[serde(deserialize_with = "positive")] maximum: u8, distinct: bool },
    Replace { #[serde(deserialize_with = "positive")] count: u8 }, Exchange { #[serde(deserialize_with = "positive")] input: u8, #[serde(deserialize_with = "positive")] output: u8 }, Refill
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
    #[serde(deserialize_with = "ranked")]
    pub rank: u8,
    #[serde(deserialize_with = "positive")]
    pub daily: u8,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub minutes: Option<u16>,
}

// Only restrictions which affect the selectable list or its qualification.
// Per-spell uses and other consequences belong to the grant itself.
terms!(SpellListFilter {
    Ordinary, SpellAttack, MinimumSpellAttacks { #[serde(deserialize_with = "positive")] count:u8 }, Cold, FeyGift,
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
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudySource {
    Spellbook,
    Dirge,
    Familiar,
    Keepsake,
}
terms!(BookStudy {
    Cantrips, FirstRank, Level { #[serde(deserialize_with = "ranked")] maximum:u8 },
    Slot { #[serde(deserialize_with = "ranked")] rank:u8 }, UpToSlot { #[serde(deserialize_with = "ranked")] rank:u8 }, Keepsake { #[serde(deserialize_with = "ranked")] slot:u8, #[serde(deserialize_with = "ranked")] maximum:u8 }
});
terms!(RepertoireStudy {
    Cantrips, WithoutSlots, FirstRank, OrdinarySlot { #[serde(deserialize_with = "ranked")] rank:u8 },
    Slot { #[serde(deserialize_with = "ranked")] rank:u8 }, TenthRank
});
terms!(RankStudy {
    Book { store:StudySource, lower:bool }, Repertoire { filter:SpellListFilter }
});
// Focus spells heighten automatically. Pool changes are separate advancements.
terms!(FocusSpell {
    InitialSchool, AdvancedSchool, Composition, ProtectedCantrip,
    Hex, HexChoice, Conflux, Order, OrderChoice, Link, Grave,
    Bloodline, AdvancedBloodline, GreaterBloodline,
    InitialRevelation, AdvancedRevelation, GreaterRevelation, PrimaryApparition,
    DomainSpell, AdvancedDomain, AlternateDomain,
    FervorFocus, FocusChoice, AccessibleFocusChoice,
    Grant { recipient:SpellRecipient, duration:SpellDuration }
});
terms!(SubstitutionTerms { FontPermission, InterruptedRetainsOriginal, None, OptionalExtension { #[serde(deserialize_with = "positive")] minutes:u8, #[serde(deserialize_with = "positive")] reuse_minutes:u8 }, PriorSelection, Refocus });
terms!(CastingTerms { AtWill, DailyCast, DistinctRanks, EffectDuration { #[serde(deserialize_with = "positive")] minutes:u8 }, ExcludeHighest { #[serde(deserialize_with = "positive")] count: u8 }, NoCost, NoDuration, None, OncePerDayEach, OncePerHour, OptionalExtension { #[serde(deserialize_with = "positive")] minutes:u8, #[serde(deserialize_with = "positive")] reuse_minutes:u8 }, PerDay { #[serde(deserialize_with = "positive")] count:u8 }, PriorSelection, SharedEidolonUses, SingleUse });
terms!(RepertoireTerms { AncestryInnate, AtMost, CannotRetain, DivineAccess, ExcludeHighest { #[serde(deserialize_with = "positive")] count: u8 }, MentalNotKnown { #[serde(deserialize_with = "positive")] daily:u8, #[serde(deserialize_with = "positive")] minutes:u8 }, MissingVersion, None, OncePerRank, Reservoir, RetrainingOnly });
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestrictionTerms {
    FlexibleCollection,
    LizardfolkTradition,
    NoFutureCasting,
    NoRefocusDuringRest,
    PointsCommittedUntilUseOrExpiry,
    RequiredSchool,
    PriorSelection,
    QualificationOnly,
    RankTen,
}
terms!(RecallTerms { AtMost, ExcludeHighest { #[serde(deserialize_with = "positive")] count: u8 }, None, OncePerDayEach, OncePerHour, OncePerRank, SingleUse, TwoRanksBelow });
terms!(HeightenTerms { EveryTenMinutes, ExcludeHighest { #[serde(deserialize_with = "positive")] count: u8 }, HeightenedGrant, None, OptionalEffects { #[serde(deserialize_with = "ranked")] rank:u8 }, PerDay { #[serde(deserialize_with = "positive")] count:u8 }, PriorSelection });
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureTerms {
    AttunedSignature,
    Halcyon,
    KnownVersion,
    None,
    SignatureVersions,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearnPermissionTerms {
    CriticalFailureAsFailure,
    FeyGift,
    None,
    RetryAfterLevelGain,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListTerms {
    DivineAccess,
    Fervor,
    Halcyon,
    ListOnly,
    None,
    PriorSelection,
}
terms!(SwapTerms { DistinctRanks, None, PerDay { #[serde(deserialize_with = "positive")] count:u8 }, PriorSelection, ProtectedRepertoire { origin: ProtectedSpellOrigin }, ReplacedSpell { class_grant: bool }, RetainSameTradition, SelectedSpells });
terms!(CapacityTerms { AtMost, Creed, CurriculumSlot, ExcludeHighest { #[serde(deserialize_with = "positive")] count: u8 }, Halcyon, Keepsake, MindOnly, MysterySlot, None, RankTen, RestrictedCast, SelectedSpells, SlotPermission });
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationTerms {
    DistinctRanks,
    FontPermission,
    GrimoirePreparation,
    NoDuration,
    None,
    SelectedSpells,
    TwoPreparedOneCast,
    TwoRanksBelow,
}
terms!(LearnedTerms { ConsumeWrittenSpell { #[serde(deserialize_with = "positive")] minutes:u8 }, Halcyon, None, OtherWitchFamiliar, SuccessfulCheckAndInstruction });
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalTerms {
    None,
    PriorSelection,
    RequiresAttunement,
}
terms!(PointRecovery { DestroyThrall, EveryTenMinutes, None, OncePerHour, PerDay { #[serde(deserialize_with = "positive")] count:u8 }, PsiRecovery, Refocus, RefocusAfterSpending });
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusRefill {
    DailyRefill,
    None,
    Refocus,
    RefocusWithBond,
    SingleUse,
}

// Exchange one preparation for the named target at the surrendered rank.
terms!(PreparedSource {
    KnownSpell,
    WitchSlot { #[serde(deserialize_with = "ranked")] minimum_rank: u8 },
    // Choose one summon spell on your tradition's list. The surrendered
    // witch slot must meet the chosen spell's minimum rank.
    WitchSummon
});
// A contribution to existing casting, independent of the containing grant's
// origin and cadence. Choices count distinct spells unless a range is given.
// A focus spell automatically heightens. A pool increase never teaches one.
// Blending exchanges same-rank slots for one higher slot. Splitting converts
// one slot for summoning at its rank. Combination uses two preparations.
terms!(SpellOperation {
    Substitution { pool: SpellPool, amount: SpellAmount, slot_rank: SpellRank, cast_rank: SpellRank, limit: SubstitutionTerms },
    ReplacePrepared { source: PreparedSource },
    Casting { pool: SpellPool, cast_rank: SpellRank, limit: CastingTerms },
    AdditionalCastings { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool, cast_rank: SpellRank, limit: CastingTerms },
    CastChoice { amount: SpellAmount, pool: SpellPool, learned_rank: SpellRank, cast_rank: SpellRank, limit: CastingTerms },
    ChooseCasting { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool, learned_rank: SpellRank, cast_rank: SpellRank, filter: SpellListFilter, uses: crate::InnateUses },
    CastBattleForm { pool: SpellPool, slot_rank: SpellRank, cast_rank: SpellRank, #[serde(deserialize_with = "positive")] daily: u8 },
    HeightenSummoningSlot { slot_rank: SpellRank, cast_rank: SpellRank },
    ExtendCasting { #[serde(deserialize_with = "positive")] count: u8, limit: CastingTerms },
    CastPriorList { pool: SpellPool, listed_rank: SpellRank },
    ReserveSlot { #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank, learned_rank: SpellRank },
    CastListed { amount: SpellAmount, pool: SpellPool, listed_rank: SpellRank, limit: CastingTerms },
    ChooseSpellAttack { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool, slot_rank: SpellRank },
    CastBelowSlot { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool, cast_rank: SpellRank },
    FocusCost { #[serde(deserialize_with = "positive")] points: u8, cast_rank: SpellRank, pool: SpellPool },
    CastApparition { slot_rank: SpellRank, cast_rank: SpellRank },
    ChooseInnate { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, learned_rank: SpellRank, cast_rank: SpellRank, uses: crate::InnateUses, filter: SpellListFilter },
    ChooseAncestryTradition { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, uses: crate::InnateUses },
    GrantInnate { pool: SpellPool, cast_rank: SpellRank, uses: crate::InnateUses, #[serde(deserialize_with = "positive")] count: u8 },
    AllowInnate { pool: SpellPool, cast_rank: SpellRank, uses: crate::InnateUses },
    GainFocusRole { role: FocusSpell },
    ChooseFocus { role: FocusSpell, #[serde(deserialize_with = "positive")] count: u8 },
    PriorFocus { amount: SpellAmount },
    DisputedFocusChoice { #[serde(deserialize_with = "positive")] count: u8 },
    GainFocus { #[serde(deserialize_with = "positive")] count: u8 },
    PrimaryApparitions { amount: SpellAmount },
    AllowFocus { role: FocusSpell },
    ElementalFocus { listed_rank: SpellRank, role: FocusSpell },
    Repertoire { pool: SpellPool, amount: SpellAmount, learned_rank: SpellRank, limit: RepertoireTerms },
    ChooseRepertoire { pool: SpellPool, amount: SpellAmount, learned_rank: SpellRank, limit: RepertoireTerms },
    Attunements { #[serde(deserialize_with = "positive")] count: u8 },
    Restriction { pool: SpellPool, slot_rank: SpellRank, limit: RestrictionTerms },
    ConstantEffect { pool: SpellPool, cast_rank: SpellRank },
    Recall { pool: SpellPool, amount: SpellAmount, slot_rank: SpellRank, limit: RecallTerms },
    Heighten { pool: SpellPool, amount: SpellAmount, cast_rank: SpellRank, limit: HeightenTerms },
    Signature { pool: SpellPool, amount: SpellAmount, listed_rank: SpellRank, learned_rank: SpellRank, limit: SignatureTerms },
    LearnPermission { pool: SpellPool, limit: LearnPermissionTerms },
    StartPool { #[serde(deserialize_with = "positive")] count: u8, #[serde(deserialize_with = "positive")] maximum: u8 },
    Refocus,
    RefillPool { method: FocusRefill },
    RecoverPoints { #[serde(deserialize_with = "positive")] count: u8, method: PointRecovery },
    PoolByApparitions { #[serde(deserialize_with = "positive")] maximum: u8, primary_only: bool },
    IncreasePool { #[serde(deserialize_with = "positive")] count: u8, #[serde(deserialize_with = "positive")] maximum: u8 },
    TemporaryPoints { #[serde(deserialize_with = "positive")] count: u8, frequency: PointRecovery },
    PoolBySpells { #[serde(deserialize_with = "positive")] maximum: u8 },
    StartWithRefocus { #[serde(deserialize_with = "positive")] count: u8 },
    PermitRecovery,
    // One at the first rank, one in the middle band and one at any rank.
    OfferFromOtherLists { excluded_list: SpellTradition, #[serde(deserialize_with = "ranked")] first_rank: u8, #[serde(deserialize_with = "ranked")] middle_minimum: u8, #[serde(deserialize_with = "ranked")] middle_maximum: u8 },
    List { pool: SpellPool, amount: SpellAmount, listed_rank: SpellRank, limit: ListTerms },
    TeachFamiliar { #[serde(deserialize_with = "positive")] count: u8 },
    Familiar { pool: SpellPool, learned_rank: SpellRank, #[serde(deserialize_with = "positive")] count: u8 },
    Swap { pool: SpellPool, amount: SpellAmount, listed_rank: SpellRank, learned_rank: SpellRank, cast_rank: SpellRank, limit: SwapTerms },
    EvenLevelInnateSwap { #[serde(deserialize_with = "positive")] count: u8, #[serde(deserialize_with = "positive")] ranks_below: u8 },
    AdditionalSlots { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank, limit: CapacityTerms },
    TotalSlots { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank, limit: CapacityTerms },
    LiftSlotLimit,
    ReplaceSlots { #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank, #[serde(deserialize_with = "positive")] next_lower: u8 },
    ChoosePreparation { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank, learned_rank: SpellRank, limit: PreparationTerms },
    Preparation { pool: SpellPool, amount: SpellAmount, slot_rank: SpellRank, limit: PreparationTerms },
    ChangePreparation { pool: SpellPool, amount: SpellAmount, slot_rank: SpellRank, cast_rank: SpellRank, limit: PreparationTerms },
    Book { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool, learned_rank: SpellRank, store: StudySource },
    CopyRepertoire,
    AddToBook { #[serde(deserialize_with = "positive")] count: u8, pool: SpellPool },
    LearnSpells { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8, learned_rank: SpellRank, limit: LearnedTerms },
    LearnBelowHighest { #[serde(deserialize_with = "positive")] count: u8, #[serde(deserialize_with = "positive")] exclude: u8, slot_rank: SpellRank },
    LearnOnDeath { pool: SpellPool, #[serde(deserialize_with = "positive")] count: u8 },
    Learned { pool: SpellPool, limit: LearnedTerms },
    LoseSlots { #[serde(deserialize_with = "positive")] count: u8, slot_rank: SpellRank },
    Withdrawal { pool: SpellPool, limit: WithdrawalTerms },
    SplitSummoningSlot { #[serde(deserialize_with = "positive")] output: u8 },
    CombineSpells { #[serde(deserialize_with = "positive")] ranks_below: u8 },
    BlendSlots { #[serde(deserialize_with = "positive")] input: u8, #[serde(deserialize_with = "positive")] maximum_increase: u8 },
    SlotForCantrips { #[serde(deserialize_with = "positive")] cantrips: u8 },
    Unresolved,
});
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellContribution {
    pub origin: SpellOrigin,
    pub recipient: SpellRecipient,
    pub trigger: SpellTrigger,
    pub duration: SpellDuration,
    pub operation: SpellOperation,
}
impl SpellOperation {
    pub fn change(self) -> SpellChange {
        use SpellOperation::*;
        match self {
            Substitution { .. } | ReplacePrepared { .. } => SpellChange::Substitution,
            Casting { .. }
            | AdditionalCastings { .. }
            | CastChoice { .. }
            | ChooseCasting { .. }
            | CastBattleForm { .. }
            | HeightenSummoningSlot { .. }
            | ExtendCasting { .. }
            | CastPriorList { .. }
            | ReserveSlot { .. }
            | CastListed { .. }
            | ChooseSpellAttack { .. }
            | CastBelowSlot { .. }
            | FocusCost { .. }
            | CastApparition { .. } => SpellChange::Casting,
            ChooseInnate { .. }
            | ChooseAncestryTradition { .. }
            | GrantInnate { .. }
            | AllowInnate { .. } => SpellChange::Innate,
            GainFocusRole { .. }
            | ChooseFocus { .. }
            | PriorFocus { .. }
            | DisputedFocusChoice { .. }
            | GainFocus { .. }
            | PrimaryApparitions { .. }
            | AllowFocus { .. }
            | ElementalFocus { .. } => SpellChange::Focus,
            Repertoire { .. } | ChooseRepertoire { .. } | Attunements { .. } => {
                SpellChange::Repertoire
            }
            Restriction { .. } | ConstantEffect { .. } => SpellChange::Restriction,
            Recall { .. } => SpellChange::Recall,
            Heighten { .. } => SpellChange::Heighten,
            Signature { .. } => SpellChange::Signature,
            LearnPermission { .. } => SpellChange::LearnPermission,
            StartPool { .. }
            | Refocus
            | RefillPool { .. }
            | RecoverPoints { .. }
            | PoolByApparitions { .. }
            | IncreasePool { .. }
            | TemporaryPoints { .. }
            | PoolBySpells { .. }
            | StartWithRefocus { .. }
            | PermitRecovery => SpellChange::FocusPool,
            OfferFromOtherLists { .. } | List { .. } => SpellChange::List,
            TeachFamiliar { .. } | Familiar { .. } => SpellChange::Familiar,
            Swap { .. } | EvenLevelInnateSwap { .. } => SpellChange::Swap,
            AdditionalSlots { .. } | TotalSlots { .. } | LiftSlotLimit | ReplaceSlots { .. } => {
                SpellChange::Capacity
            }
            ChoosePreparation { .. } | Preparation { .. } | ChangePreparation { .. } => {
                SpellChange::Preparation
            }
            Book { .. } | CopyRepertoire | AddToBook { .. } => SpellChange::Book,
            LearnSpells { .. }
            | LearnBelowHighest { .. }
            | LearnOnDeath { .. }
            | Learned { .. } => SpellChange::Learned,
            LoseSlots { .. } | Withdrawal { .. } => SpellChange::Withdrawal,
            SplitSummoningSlot { .. }
            | CombineSpells { .. }
            | BlendSlots { .. }
            | SlotForCantrips { .. } => SpellChange::Exchange,
            Unresolved => SpellChange::Unknown,
        }
    }
    pub fn picks(self) -> Option<u8> {
        use SpellOperation::*;
        match self {
            ChooseInnate { count, .. }
            | ChooseAncestryTradition { count, .. }
            | ChooseFocus { count, .. }
            | DisputedFocusChoice { count, .. }
            | ChooseCasting { count, .. }
            | ChooseSpellAttack { count, .. }
            | ChoosePreparation { count, .. }
            | LearnSpells { count, .. }
            | Book { count, .. }
            | Familiar { count, .. } => Some(count),
            PrimaryApparitions {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | PriorFocus {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | CastListed {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | CastChoice {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | List {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | Signature {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | Substitution {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            }
            | ChooseRepertoire {
                amount: SpellAmount::Choose { maximum, .. },
                ..
            } => Some(maximum),
            OfferFromOtherLists { .. } => Some(3),
            ReplacePrepared {
                source: PreparedSource::WitchSummon,
            } => Some(1),
            _ => None,
        }
    }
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
            Self::Contribution { rule } => return rule.pick(),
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
impl SpellContribution {
    pub fn pick(self) -> Option<SpellPick> {
        use SpellListFilter::Ordinary;
        use SpellOperation::*;
        let (pool, learned_rank, filter) = match self.operation {
            ChooseInnate {
                pool,
                learned_rank,
                filter,
                ..
            }
            | ChooseCasting {
                pool,
                learned_rank,
                filter,
                ..
            } => (pool, learned_rank, filter),
            ChooseAncestryTradition { pool, .. } => (pool, SpellRank::Cantrip, Ordinary),
            Familiar {
                pool, learned_rank, ..
            }
            | Book {
                pool, learned_rank, ..
            }
            | ChooseRepertoire {
                pool, learned_rank, ..
            }
            | ChoosePreparation {
                pool, learned_rank, ..
            } => (pool, learned_rank, Ordinary),
            _ => return None,
        };
        if !matches!(
            pool,
            SpellPool::Common
                | SpellPool::CommonOrAccess
                | SpellPool::CommonOrAccessAndLearned
                | SpellPool::CommonOrLearned
                | SpellPool::CommonOrLearnedOrAccess
        ) || !matches!(
            learned_rank,
            SpellRank::Exact { .. }
                | SpellRank::Cantrip
                | SpellRank::Through { .. }
                | SpellRank::CantripOrFirst
        ) {
            return None;
        }
        Some(SpellPick {
            change: self.operation.change(),
            pool,
            learned_rank,
            count: self.operation.picks()?,
            trigger: self.trigger,
            filter,
            recipient: self.recipient,
        })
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
