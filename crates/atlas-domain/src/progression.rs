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
    RestrictedLore { restriction: String },
    SkillGroup { group: SkillGroup },
    TraditionSkill { source: TraditionSkillSource },
    Perception,
    SavingThrow { save: ActorSave },
    ClassCategory { category: ClassProficiency },
    MartialFirearms,
    Spellcasting,
    ClassDc { class: String },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRoutePrerequisitePolicy {
    Applies,
    Waived,
    Adjusted,
    Unresolved,
}

impl From<ClassProficiency> for ProficiencySubject {
    fn from(category: ClassProficiency) -> Self {
        Self::ClassCategory { category }
    }
}

impl From<ActorSave> for ProficiencySubject {
    fn from(save: ActorSave) -> Self {
        Self::SavingThrow { save }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillGroup {
    AnySkill,
    AnyLore,
    TerrainLore,
    UndeadLore,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectedClassOption {
    AnimisticPractice,
    ChampionCause,
    DruidOrder,
    OracleMystery,
    RogueRacket,
    BardMuse,
    MagusHybridStudy,
    AlchemistResearchField,
    PsychicSubconsciousMind,
    ClericDoctrine,
    InvestigatorMethodology,
    InventorInnovation,
    ClassArchetype,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivineFont {
    Heal,
    Harm,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraditionSelector {
    SorcererBloodline,
    WitchPatron,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KitsuneForm {
    Fox,
    Tailless,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemChoiceRequirement {
    SwimmingAnimalAquatic,
    IruxiFangs,
    IruxiClaw,
    IruxiTail,
    TsukumogamiMetalOrCeramic,
    WitchLivingHair,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Werecreature {
    Werebat,
    Werebear,
    Wereboar,
    Werecrocodile,
    Weremoose,
    Wererat,
    Wereshark,
    Weretiger,
    Werewolf,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Element {
    Air,
    Earth,
    Fire,
    Metal,
    Water,
    Wood,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ElementalPhilosophy {
    ElementalCycle,
    InnerSeaElementalism,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NecromancerSelector {
    GrimFascination,
    FatalMethod,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MagaambyanBranch {
    CascadeBearers,
    EmeraldBoughs,
    RainScribes,
    TempestSunMages,
    Uzunjati,
}

impl Element {
    pub fn philosophies(self) -> &'static [ElementalPhilosophy] {
        use ElementalPhilosophy::{ElementalCycle, InnerSeaElementalism};
        match self {
            Self::Air => &[InnerSeaElementalism],
            Self::Metal | Self::Wood => &[ElementalCycle],
            Self::Earth | Self::Fire | Self::Water => &[ElementalCycle, InnerSeaElementalism],
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackScope {
    Build,
    Permanent,
    WerecreatureAnimal,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnarmedAttack {
    Antler,
    Claw,
    Fangs,
    Horn,
    Jaws,
    NagajiVenomousSpit,
    Quill,
    Tail,
    Talon,
    Tongue,
    Tusk,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChampionReactionEffect {
    Any,
    AllyResistanceToEnemyDamage,
    ExtraStrikeDamage,
}

/// Build requirements that need neither a source span nor a catalog translation.
/// The prepared fact and the public condition use the same tagged values.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BuildCapability {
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
