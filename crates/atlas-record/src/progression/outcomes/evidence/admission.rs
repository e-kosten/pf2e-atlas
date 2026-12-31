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

/// The reviewed meaning of the description. The rules still have to supply
/// the scoped selector and the exact pool entries during source preparation.
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Psychic {
    ConsciousMind {
        description: String,
    },
    ParallelBreakthrough {
        description: String,
    },
    Dedication {
        description: String,
    },
    Development {
        description: String,
        dedication: atlas_domain::RecordKey,
    },
    Mind {
        description: String,
        roster: Box<PsiRoster>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PsiRoster {
    pub standard: [SpellReference; 2],
    pub surface: SpellReference,
    pub deeper: SpellReference,
    pub deepest: SpellReference,
    /// In printed order, starting with rank 1.
    pub repertoire: [SpellReference; 9],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SpellReference {
    pub name: String,
    pub target: atlas_domain::RecordKey,
    /// Only supplied when the written list uses a rank above the spell's base.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_rank: Option<u8>,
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

/// Each written decision has one reviewed clause, independent of other grants
/// on the same record. All named alternatives must resolve before admission.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spells {
    pub description: String,
    pub level: u8,
    pub kind: SpellRule,
    /// If present, the written ritual must corroborate this exact GrantItem.
    pub ritual_rule: Option<usize>,
    pub restriction: Option<String>,
    #[serde(default)]
    pub targets: Vec<atlas_domain::RecordKey>,
    #[serde(default)]
    pub requires_font:
        std::collections::BTreeMap<atlas_domain::RecordKey, atlas_domain::DivineFont>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellRule {
    Devotion,
    DevotionChoice,
    ArcaneSense,
    LearnRitual,
    PsychicExpansion,
}
