use super::ProgressionRank;
use atlas_domain::CompanionCapability;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRequirementFactView {
    Record {
        record_key: String,
    },
    Proficiency {
        subject: ProgressionProficiencySubjectView,
        minimum: ProgressionRank,
        rank_label: String,
    },
    DistinctSkills {
        skills: ProgressionDistinctSkillSet,
        minimums: [ProgressionRank; 2],
    },
    AttributeMinimum {
        attribute: ProgressionAttribute,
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
    /// Readable source wording in the leaf label, without a mechanical interpretation.
    AuthoredText {},
    /// The prepared clause itself lacks an intact representation.
    Unresolved {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionProficiencySubjectView {
    Skill {
        name: String,
    },
    Lore {
        name: String,
    },
    SkillGroup {
        group: ProgressionSkillGroup,
    },
    TraditionSkill {
        source: ProgressionTraditionSkillSource,
    },
    Perception {},
    SavingThrow {
        save: ProgressionSave,
    },
    ClassCategory {
        category: ProgressionClassProficiency,
    },
    MartialFirearms {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSkillGroup {
    AnySkill,
    AnyLore,
    TerrainLore,
    RecallKnowledge,
    DecipherWriting,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionTraditionSkillSource {
    BloodragerTradition,
    SorcererBloodline,
    SummonerEidolon,
    WitchPatron,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSave {
    Fortitude,
    Reflex,
    Will,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionClassProficiency {
    Simple,
    Martial,
    Advanced,
    Unarmed,
    Unarmored,
    Light,
    Medium,
    Heavy,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionDistinctSkillSet {
    ArcanaOrNature,
    MagicalTraditions,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionAttribute {
    Strength,
    Dexterity,
    Constitution,
    Intelligence,
    Wisdom,
    Charisma,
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
        qualification: Option<ProgressionSpellQualification>,
        access: Option<ProgressionNamedSpellAccessView>,
    },
    ClassSpellList {
        traditions: [ProgressionSpellTradition; 2],
    },
    ClassCastingTradition {
        traditions: [ProgressionSpellTradition; 2],
    },
    ClassRepertoire {},
    UniformDailyPreparation {},
    Mode {
        mode: ProgressionCastingMode,
    },
    CastTradition {
        traditions: Vec<ProgressionSpellTradition>,
    },
    CastRank {
        rank: u8,
        comparison: ProgressionComparison,
        from_slots: bool,
    },
    CastWithTrait {
        any_of: Vec<String>,
    },
    InnateSpell {
        traditions: Vec<ProgressionSpellTradition>,
        origin: Option<ProgressionInnateOriginView>,
    },
    InnateSharesFocusTradition {
        origin: ProgressionInnateOriginView,
    },
    GrantedSpell {
        grant: ProgressionSpellGrant,
    },
    CanLeadKnownRitual {},
    HasSpellbook {},
    SpellAttackAndDcProficiency {
        minimum: ProgressionRank,
    },
    SummonInSpellbookOrRepertoire {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionNamedSpellAccessView {
    InRepertoire {},
    FromSpellSlot {},
    Granted { grant: ProgressionSpellGrant },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSpellQualification {
    Cantrip,
    Focus,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSpellTradition {
    Arcane,
    Divine,
    Occult,
    Primal,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionCastingMode {
    Prepared,
    Repertoire,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionComparison {
    Exact,
    AtLeast,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSpellGrant {
    Bloodline,
    Curriculum,
    Devotion,
    Domain,
    InitialRevelation,
    Order,
    Warden,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionInnateOriginView {
    pub ancestry: String,
    pub heritage_allowed: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionConditionView {
    ClassOption {
        selector: ProgressionClassOption,
        record_key: String,
    },
    HeritageExcept {
        excluded: String,
    },
    Count {
        subjects: ProgressionCountSubjectsView,
        comparison: ProgressionComparison,
        count: u8,
    },
    HasFont {
        font: ProgressionDivineFont,
    },
    DeityOffersFont {
        font: ProgressionDivineFont,
    },
    HasCompanion {
        companion: ProgressionCompanionKind,
        qualification: Option<ProgressionCompanionQualificationView>,
    },
    CompanionCount {
        companion: ProgressionCompanionKind,
        comparison: ProgressionComparison,
        count: u8,
    },
    PresentationOnly {
        family: ProgressionConditionFamily,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionClassOption {
    AnimisticPractice,
    ChampionCause,
    DruidOrder,
    OracleMystery,
    RogueRacket,
    ClassArchetype,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionDivineFont {
    Heal,
    Harm,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionCompanionKind {
    Animal,
    Construct,
    DragonAnimal,
    Eidolon,
    PhantomEidolon,
    United,
    Pet,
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
pub enum ProgressionCompanionAttack {
    Antlers,
    Claw,
    Fangs,
    Fist,
    Foot,
    Head,
    Hoof,
    Horn,
    Jaws,
    Pincer,
    Tail,
    Talon,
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
    MinimumSize {
        size: ProgressionCompanionSize,
    },
    Horse {},
    Wings {},
    UnarmedAttackName {
        any_of: Vec<ProgressionCompanionAttack>,
    },
    UnarmedAttackTrait {
        any_of: Vec<String>,
    },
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
