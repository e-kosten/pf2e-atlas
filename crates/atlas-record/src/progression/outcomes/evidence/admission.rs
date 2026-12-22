//! Provider data shared by the declaration compiler and source reader.
use atlas_domain::ClassProficiency;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pool {
    GeneralTraining,
    NaturalAmbition,
    AncestralParagon,
    AdoptedAncestry,
    ElfAtavism,
    Multitalented,
    CombatFlexibility,
    ImprovedFlexibilityFirst,
    ImprovedFlexibilitySecond,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub pool: Pool,
    pub level: u8,
    pub description: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Capability {
    Weapon {
        weapon: String,
        category: ClassProficiency,
        clause: String,
    },
    Sense {
        sense: String,
        clause: String,
        condition: atlas_domain::CapabilityGuard,
    },
    Replacement {
        feature: String,
        with: String,
        clause: String,
    },
    DailyLanguage {
        clause: String,
        restriction: String,
    },
    Speed {
        movement: atlas_domain::Movement,
        floors: Vec<Floor>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Floor {
    pub feet: u16,
    pub heritage: String,
    pub clause: String,
    pub repeat: Option<Repeat>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub heritage: String,
    pub predicate: [String; 2],
    pub clause: String,
}

/// A single choice of a skill also awards the indicated feat and,
/// when specified, trains the matching Lore skill.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PairedTraining {
    pub flag: String,
    pub clause: String,
    #[serde(default)]
    pub missing_slug: bool,
    pub options: Vec<SkillAward>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillAward {
    pub skill: String,
    pub target: atlas_domain::RecordKey,
    pub uuid: String,
    pub lore: Option<String>,
}
