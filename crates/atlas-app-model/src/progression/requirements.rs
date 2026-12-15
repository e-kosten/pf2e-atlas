use atlas_domain::{
    AttackScope, Attribute, CastingCriterion, ChampionReactionEffect, CompanionAttackName,
    CompanionCapability, CompanionKind, DistinctSkillSet, DivineFont, Element, ElementalPhilosophy,
    ItemChoiceRequirement, KitsuneForm, MagaambyanBranch, NamedSpellAccess, NecromancerSelector,
    ProficiencyRank, ProficiencySubject, RankComparison, SelectedClassOption, SpellQualification,
    SpellTradition, TraditionSelector, UnarmedAttack, Werecreature,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRequirementBody {
    AllOf {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<super::ProgressionRequirementView>,
    },
    AnyOf {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<super::ProgressionRequirementView>,
    },
    AuthoredText {},
    Unavailable {},
    Record {
        record_key: String,
        qualification: super::ProgressionRecordQualification,
    },
    Proficiency {
        subject: ProficiencySubject,
        minimum: ProficiencyRank,
        rank_label: String,
    },
    DistinctSkills {
        skills: DistinctSkillSet,
        #[cfg_attr(feature = "openapi", schema(min_items = 2, max_items = 2))]
        minimums: [ProficiencyRank; 2],
    },
    AttributeMinimum {
        attribute: Attribute,
        minimum: i8,
    },
    Casting {
        requirement: ProgressionCastingRequirementView,
    },
    Companion {
        capability: CompanionCapability,
    },
    Condition {
        condition: ProgressionConditionView,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionCastingRequirementView {
    FocusPool {},
    SpellSlots {},
    Spells {},
    FocusSpells {},
    SpellcastingClassFeature {},
    NamedSpell {
        record_key: String,
        qualification: Option<SpellQualification>,
        access: Option<NamedSpellAccess>,
    },
    Qualified {
        criterion: CastingCriterion,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionConditionView {
    ClassIs {
        class: String,
    },
    ClassOption {
        selector: SelectedClassOption,
        record_key: String,
    },
    HeritageExcept {
        excluded: String,
    },
    Count {
        subjects: ProgressionCountSubjectsView,
        comparison: RankComparison,
        count: u8,
    },
    HasFont {
        font: DivineFont,
    },
    DeityOffersFont {
        font: DivineFont,
    },
    HasCompanion {
        companion: CompanionKind,
        qualification: Option<ProgressionCompanionQualificationView>,
    },
    CompanionCount {
        companion: CompanionKind,
        comparison: RankComparison,
        count: u8,
    },
    QualifiedProficiency {
        subject: ProgressionQualifiedSubject,
        minimum: ProficiencyRank,
    },
    Werecreature {
        werecreature_type: Werecreature,
    },
    ElementalPhilosophy {
        element: Element,
        accepted_philosophies: Vec<ElementalPhilosophy>,
    },
    KineticElementCount {
        comparison: RankComparison,
        count: u8,
    },
    NecromancerOption {
        selector: NecromancerSelector,
        record_key: String,
    },
    MagaambyanAffiliation {
        branch: MagaambyanBranch,
    },
    VersatileHeritage {},
    HeritageOfAncestry {
        ancestry: String,
    },
    KitsuneAlternateForm {
        form: KitsuneForm,
    },
    ItemChoice {
        source: String,
        choice: ItemChoiceRequirement,
    },
    AnyOracleMystery {},
    Tradition {
        selector: TraditionSelector,
        any_of: Vec<SpellTradition>,
    },
    Sense {
        sense: String,
    },
    Size {
        size: ProgressionSize,
    },
    HasSpeed {
        movement: ProgressionMovement,
    },
    LacksSpeed {
        movement: ProgressionMovement,
    },
    MinimumSpeed {
        movement: ProgressionMovement,
        feet: u16,
    },
    Language {
        language: String,
    },
    LanguageCount {
        minimum: u8,
    },
    MaximumBaseClassHpPerLevel {
        hit_points: u8,
    },
    Trait {
        trait_key: String,
    },
    KnownDiacriticRunes {
        comparison: RankComparison,
        count: u8,
    },
    FollowsADeity {},
    NoPatronDeity {},
    SelectedDeity {
        deity: String,
    },
    Worships {
        deity: String,
    },
    FollowsPhilosophy {
        philosophy: String,
    },
    DoesNotWorship {
        deity: String,
    },
    DeityOffersBothFonts {},
    DeityListsSanctification {},
    IsSanctified {
        sanctification: ProgressionSanctification,
    },
    LacksSanctification {
        sanctification: ProgressionSanctification,
    },
    NeitherSanctification {},
    UnarmedAttack {
        scope: AttackScope,
        any_of: Vec<UnarmedAttack>,
    },
    PoisonStrikeFromNagajiHeritageOrFeat {},
    WerecreatureAnimalSizeExcept {
        excluded: ProgressionSize,
    },
    WerecreatureAnimalSpeed {
        movement: ProgressionMovement,
    },
    WerecreatureAnimalLandSpeedOnly {},
    PermanentWings {},
    LacksDiseaseAndPoisonImmunity {},
    LacksTraits {
        traits: Vec<String>,
    },
    LacksAction {
        action: String,
    },
    SpeakWithAnimalType {},
    AdvancedAlchemy {},
    RageDamageTypeChangesWithInstinct {},
    ChampionReaction {
        effect: ChampionReactionEffect,
    },
    DeityFavoredWeaponIsSimpleOrUnarmed {},
    DeityFavoredWeaponProficiency {
        minimum: ProficiencyRank,
    },
    DeityDivineSkillProficiency {
        minimum: ProficiencyRank,
    },
    WorshipsPsychopompUsher {},
    InitialDeedDrawsWeapon {},
    InitialInnovationModification {},
    KineticAuraStanceImpulse {},
    AncestryWeaponAccessFromFeat {},
    SneakAttackDice {
        minimum_d6: u8,
    },
    PreciseStrikeFinisherDice {
        minimum_d6: u8,
    },
    ImplementGrantsReaction {},
    AssuranceInRecallKnowledgeSkill {
        assurance: String,
        minimum: ProficiencyRank,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionMovement {
    Burrow,
    Climb,
    Fly,
    Swim,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSanctification {
    Holy,
    Unholy,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionQualifiedSubject {
    WeaponBase {
        base: String,
    },
    ArmorBases {
        any_of: Vec<String>,
    },
    AnyWeapon {},
    AnyWeaponOrUnarmed {},
    WeaponsInGroups {
        any_of: Vec<String>,
        usage: Option<String>,
    },
    WeaponsByBaseOrGroup {
        bases: Vec<String>,
        groups: Vec<String>,
    },
    UnconventionalWeaponrySelection {},
    AnySavingThrow {},
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSize {
    Tiny,
    Small,
    Medium,
    Large,
    Huge,
    Gargantuan,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionCompanionQualificationView {
    Mature {},
    Advanced {},
    NimbleOrSavage {},
    Specialized {},
    MinimumSize { size: ProgressionSize },
    Horse {},
    Wings {},
    UnarmedAttackName { any_of: Vec<CompanionAttackName> },
    UnarmedAttackTrait { any_of: Vec<String> },
    DamagingSupportBenefit {},
    MountSpecialAbility {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionFeatCategory {
    Ancestry,
    AncestryFeature,
    Bonus,
    Calling,
    Class,
    ClassFeature,
    Curse,
    DeityBoon,
    General,
    PfsBoon,
    Skill,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionCountSubjectsView {
    OwnedRecords {
        options: Vec<String>,
    },
    OtherArchetypeClassFeats {
        dedication: String,
        candidate: String,
    },
    OwnedFeatsWithTraits {
        traits: Vec<String>,
        category: Option<ProgressionFeatCategory>,
    },
    AnimistStances {},
    AvailableStances {},
    AncestryFeatPools {},
}
