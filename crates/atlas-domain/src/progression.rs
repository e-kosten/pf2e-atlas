//! Character-building values shared by prepared facts and progression reads.
use serde::{Deserialize, Serialize};

/// Named authored save, never an Army maneuver/morale substitute.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorSave {
    Fortitude,
    Reflex,
    Will,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassProficiency {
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
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProficiencySubject {
    Skill { name: String },
    Lore { name: String },
    SkillGroup { group: SkillGroup },
    TraditionSkill { source: TraditionSkillSource },
    Perception,
    SavingThrow { save: ActorSave },
    ClassCategory { category: ClassProficiency },
    MartialFirearms,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillGroup {
    AnySkill,
    AnyLore,
    TerrainLore,
    RecallKnowledge,
    DecipherWriting,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistinctSkillSet {
    ArcanaOrNature,
    MagicalTraditions,
}

/// A choice of tradition selects Arcana (arcane), Nature (primal), Occultism
/// (occult), or Religion (divine). Bloodrager only allows arcane or divine.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraditionSkillSource {
    BloodragerTradition,
    SorcererBloodline,
    SummonerEidolon,
    WitchPatron,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProficiencyRank {
    Trained,
    Expert,
    Master,
    Legendary,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attribute {
    Strength,
    Dexterity,
    Constitution,
    Intelligence,
    Wisdom,
    Charisma,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionKind {
    Animal,
    Construct,
    DragonAnimal,
    Eidolon,
    PhantomEidolon,
    /// The companion chosen through Beast Lord Dedication.
    United,
    Pet,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionAttackName {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectedClassOption {
    AnimisticPractice,
    ChampionCause,
    DruidOrder,
    OracleMystery,
    RogueRacket,
    ClassArchetype,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivineFont {
    Heal,
    Harm,
}
