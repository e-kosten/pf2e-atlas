use atlas_domain::{
    Attribute, CastingCriterion, CompanionAttackName, CompanionCapability, CompanionKind,
    DistinctSkillSet, DivineFont, NamedSpellAccess, ProficiencyRank, ProficiencySubject,
    RankComparison, SelectedClassOption, SpellQualification,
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
    PresentationOnly {
        family: ProgressionConditionFamily,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionConditionFamily {
    Selection,
    Divine,
    Character,
    QualifiedProficiency,
    BuildFact,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionCompanionSize {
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
    MinimumSize { size: ProgressionCompanionSize },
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
