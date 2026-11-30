//! Requirements evaluated against a character's build immediately before selection.
use super::{CountRequirement, ProficiencyRank, TextRange};
use atlas_domain::{RecordKey, TraitKey};
use atlas_foundry_model::generated::{
    FeatSystemSourceCategory, LabeledSpeedType, PhysicalSystemSourceSize,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BuildFact {
    UnarmedAttack {
        scope: AttackScope,
        any_of: Vec<UnarmedAttack>,
    },
    /// One Strike has poison damage and a Nagaji heritage or ancestry feat origin.
    PoisonStrikeFromNagajiHeritageOrFeat,
    WerecreatureAnimalSizeExcept {
        excluded: PhysicalSystemSourceSize,
    },
    WerecreatureAnimalSpeed {
        movement: LabeledSpeedType,
    },
    WerecreatureAnimalLandSpeedOnly,
    PermanentWings,
    LacksDiseaseAndPoisonImmunity,
    LacksTraits {
        traits: Vec<TraitKey>,
    },
    LacksAction {
        action: RecordKey,
    },
    SpeakWithAnimalType,
    AdvancedAlchemy,
    RageDamageTypeChangesWithInstinct,
    ChampionReaction {
        effect: ChampionReactionEffect,
    },
    DeityFavoredWeaponIsSimpleOrUnarmed,
    DeityFavoredWeaponProficiency {
        minimum: ProficiencyRank,
    },
    DeityDivineSkillProficiency {
        minimum: ProficiencyRank,
    },
    WorshipsPsychopompUsher,
    InitialDeedDrawsWeapon,
    InitialInnovationModification,
    KineticAuraStanceImpulse,
    AncestryWeaponAccessFromFeat,
    SneakAttackDice {
        minimum_d6: u8,
    },
    PreciseStrikeFinisherDice {
        minimum_d6: u8,
    },
    ImplementGrantsReaction,
    Count {
        subjects: CountedBuildFacts,
        count: CountRequirement,
    },
    /// One skill witnesses the proficiency, skill use and recorded feat choice.
    AssuranceInRecallKnowledgeSkill {
        assurance: RecordKey,
        minimum: ProficiencyRank,
        name_range: TextRange,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackScope {
    Build,
    Permanent,
    WerecreatureAnimal,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChampionReactionEffect {
    Any,
    AllyResistanceToEnemyDamage,
    ExtraStrikeDamage,
}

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
        category: Option<FeatSystemSourceCategory>,
    },
    AnimistStances,
    AvailableStances,
    AncestryFeatPools,
}
