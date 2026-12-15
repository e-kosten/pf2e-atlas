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
    WerecreatureAnimalSizeExcept {
        excluded: PhysicalSystemSourceSize,
    },
    WerecreatureAnimalSpeed {
        movement: LabeledSpeedType,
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
        name_range: TextRange,
    },
    #[serde(untagged)]
    Capability(atlas_domain::BuildCapability),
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

pub use atlas_domain::{AttackScope, ChampionReactionEffect, UnarmedAttack};
