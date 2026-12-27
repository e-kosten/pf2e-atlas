//! Semantic entry requirements. The record owning an occurrence keeps its authored
//! text, citations and evidence separately.
use crate::{
    AttackScope, CastingCriterion, ChampionReactionEffect, CompanionAttackName, CompanionKind,
    DivineFont, Element, ElementalPhilosophy, ItemChoiceRequirement, KitsuneForm, MagaambyanBranch,
    Movement, NamedSpellAccess, NecromancerSelector, ProficiencyRank, RecordKey,
    SelectedClassOption, SpellQualification, SpellTradition, TraditionSelector, TraitKey,
    UnarmedAttack, Werecreature,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "requirement", rename_all = "snake_case")]
pub enum BuildCondition {
    Selection(SelectionRequirement),
    Divine(DivineRequirement),
    Character(CharacterRequirement),
    QualifiedProficiency {
        subject: QualifiedProficiencySubject,
        minimum: ProficiencyRank,
    },
    QualifiedCompanion(QualifiedCompanionRequirement),
    Fact(BuildFact),
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QualifiedProficiencySubject {
    WeaponBase {
        base: String,
    },
    ArmorBases {
        any_of: Vec<String>,
    },
    AnyWeapon,
    AnyWeaponOrUnarmed,
    WeaponsInGroups {
        any_of: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        usage: Option<String>,
    },
    WeaponsByBaseOrGroup {
        #[cfg_attr(feature = "openapi", schema(min_items = 3, max_items = 3))]
        bases: [String; 3],
        #[cfg_attr(feature = "openapi", schema(min_items = 2, max_items = 2))]
        groups: [String; 2],
    },
    /// The effective proficiency of the weapon selected through Unconventional Weaponry.
    UnconventionalWeaponrySelection,
    AnySavingThrow,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QualifiedCompanionRequirement {
    /// The companion kind and qualification must be satisfied by the same companion.
    Has {
        companion: CompanionKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        qualification: Option<CompanionQualification>,
    },
    /// Counts distinct owned companions, including those that are currently inactive.
    Count {
        companion: CompanionKind,
        count: CountRequirement,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionQualification {
    Mature,
    Advanced,
    NimbleOrSavage,
    Specialized,
    MinimumSize { size: Size },
    Horse,
    Wings,
    UnarmedAttackName { any_of: Vec<CompanionAttackName> },
    UnarmedAttackTrait { any_of: Vec<TraitKey> },
    DamagingSupportBenefit,
    MountSpecialAbility,
}

impl BuildCondition {
    /// Identity-dependent clauses can abstain when the source target was excluded.
    pub fn uses_record_resolution(&self) -> bool {
        self.referenced_record().is_some()
            || matches!(
                self,
                Self::Divine(DivineRequirement::DoesNotWorship { .. })
                    | Self::Selection(
                        SelectionRequirement::HeritageExcept { .. }
                            | SelectionRequirement::HeritageOfAncestry { .. }
                    )
                    | Self::Fact(
                        BuildFact::LacksAction { .. }
                            | BuildFact::Count {
                                subjects: CountedBuildFacts::OwnedRecords { .. }
                                    | CountedBuildFacts::OtherArchetypeClassFeats { .. },
                                ..
                            }
                    )
            )
    }

    /// A matching record on the current path does not establish its selected value.
    pub fn linked_choice_requires_qualification(&self) -> bool {
        matches!(
            self,
            Self::Selection(
                SelectionRequirement::ItemChoice { .. }
                    | SelectionRequirement::ClassOption { .. }
                    | SelectionRequirement::NecromancerOption { .. }
            ) | Self::Fact(BuildFact::AssuranceInRecallKnowledgeSkill { .. })
        )
    }

    /// An occurrence can link this record only if it also has a written name.
    pub fn referenced_record(&self) -> Option<&RecordKey> {
        match self {
            Self::Selection(
                SelectionRequirement::NecromancerOption { option, .. }
                | SelectionRequirement::ClassOption { option, .. },
            ) => Some(&option.record_key),
            Self::Selection(SelectionRequirement::ItemChoice { source, .. }) => Some(source),
            Self::Divine(
                DivineRequirement::SelectedDeity { deity } | DivineRequirement::Worships { deity },
            ) => Some(&deity.record_key),
            Self::Divine(DivineRequirement::FollowsPhilosophy { philosophy }) => {
                Some(&philosophy.record_key)
            }
            Self::Fact(BuildFact::AssuranceInRecallKnowledgeSkill { assurance, .. }) => {
                Some(assurance)
            }
            _ => None,
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionReference {
    pub record_key: RecordKey,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SelectionRequirement {
    Werecreature {
        werecreature_type: Werecreature,
    },
    ElementalPhilosophy {
        element: Element,
        accepted_philosophies: Vec<ElementalPhilosophy>,
    },
    KineticElementCount {
        count: CountRequirement,
    },
    NecromancerOption {
        selector: NecromancerSelector,
        option: ConditionReference,
    },
    /// Branch selected through Magaambyan Attendant Dedication.
    MagaambyanAffiliation {
        branch: MagaambyanBranch,
    },
    VersatileHeritage,
    HeritageExcept {
        excluded: RecordKey,
    },
    HeritageOfAncestry {
        ancestry: RecordKey,
    },
    KitsuneAlternateForm {
        form: KitsuneForm,
    },
    ItemChoice {
        source: RecordKey,
        choice: ItemChoiceRequirement,
    },
    ClassOption {
        selector: SelectedClassOption,
        option: ConditionReference,
    },
    AnyOracleMystery,
    Tradition {
        selector: TraditionSelector,
        any_of: Vec<SpellTradition>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CountRequirement {
    Exactly { count: u8 },
    AtLeast { count: u8 },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DivineRequirement {
    FollowsADeity,
    NoPatronDeity,
    SelectedDeity { deity: ConditionReference },
    Worships { deity: ConditionReference },
    FollowsPhilosophy { philosophy: ConditionReference },
    DoesNotWorship { deity: RecordKey },
    HasFont { font: DivineFont },
    DeityOffersFont { font: DivineFont },
    DeityOffersBothFonts,
    DeityListsSanctification,
    IsSanctified { sanctification: Sanctification },
    LacksSanctification { sanctification: Sanctification },
    NeitherSanctification,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CharacterRequirement {
    Sense { sense: String },
    Size { size: Size },
    HasSpeed { movement: Movement },
    LacksSpeed { movement: Movement },
    MinimumSpeed { movement: Movement, feet: u16 },
    Language { language: String },
    LanguageCount { minimum: u8 },
    MaximumBaseClassHpPerLevel { hit_points: u8 },
    Trait { trait_key: TraitKey },
    KnownDiacriticRunes { count: CountRequirement },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BuildFact {
    WerecreatureAnimalSizeExcept {
        excluded: Size,
    },
    WerecreatureAnimalSpeed {
        movement: Movement,
    },
    LacksTraits {
        traits: Vec<TraitKey>,
    },
    LacksAction {
        action: RecordKey,
    },
    Count {
        subjects: CountedBuildFacts,
        count: CountRequirement,
    },
    /// One skill witnesses the proficiency, skill use and recorded feat choice.
    AssuranceInRecallKnowledgeSkill {
        assurance: RecordKey,
        minimum: ProficiencyRank,
    },
    UnarmedAttack {
        scope: AttackScope,
        any_of: Vec<UnarmedAttack>,
    },
    /// One Strike has poison damage and a Nagaji heritage or ancestry feat origin.
    PoisonStrikeFromNagajiHeritageOrFeat {},
    WerecreatureAnimalLandSpeedOnly {},
    PermanentWings {},
    LacksDiseaseAndPoisonImmunity {},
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
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CountedBuildFacts {
    OwnedRecords {
        options: Vec<RecordKey>,
    },
    /// Counts other acquired class feats from this verified access pool.
    OtherArchetypeClassFeats {
        dedication: RecordKey,
        candidate: RecordKey,
    },
    OwnedFeatsWithTraits {
        traits: Vec<TraitKey>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        category: Option<FeatCategory>,
    },
    AnimistStances,
    AvailableStances,
    AncestryFeatPools,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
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
        #[cfg_attr(feature = "openapi", schema(required))]
        qualification: Option<SpellQualification>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        access: Option<NamedSpellAccess>,
    },
    Qualified {
        criterion: CastingCriterion,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sanctification {
    Holy,
    Unholy,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Tiny,
    #[serde(rename = "sm")]
    Small,
    #[serde(rename = "med")]
    Medium,
    #[serde(rename = "lg")]
    Large,
    Huge,
    #[serde(rename = "grg")]
    Gargantuan,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeatCategory {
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
