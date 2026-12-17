//! Data-only contributions. Each entry is scoped to one owner’s description
//! and, where applicable, the specific effect or linked source it qualifies.
use atlas_domain::{ProficiencyRank, RecordKey};
use serde::{Deserialize, Serialize};

pub type Catalog = std::collections::BTreeMap<RecordKey, Review>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reason: String,
    pub clause: String,
    pub rule: Rule,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Rule {
    SkillChoice {
        skills: Vec<String>,
        picks: u8,
        rank: ProficiencyRank,
        effect: Option<usize>,
        conflict: Option<usize>,
        replacement: String,
        prior: Option<ProficiencyRank>,
        required: Option<ProficiencyRank>,
        shared: Option<String>,
        #[serde(default)]
        additional: bool,
    },
    LoreSchedule {
        names: Vec<String>,
        picks: u8,
        stages: Vec<Stage>,
    },
    ConditionalPicks {
        group: atlas_domain::SkillGroup,
        picks: u8,
    },
    TrainingPicks {
        effects: [usize; 3],
    },
    LoreIncreases {
        title: String,
        repeat: String,
    },
    NamedLore {
        name: String,
    },
    ExactIncreases {
        effects: [usize; 2],
    },
    UntrainedChoice {
        effect: usize,
    },
    OtherSkill {
        effect: usize,
        skills: [String; 2],
    },
    TrainedOrExpert {
        skill: String,
        alternatives: [String; 2],
    },
    GuardedSkill {
        effects: Vec<GuardedSkill>,
        enhancement: Option<String>,
    },
    DailyParent {
        parent: RecordKey,
        name: String,
    },
    ActionSkills {
        effect: usize,
        action: RecordKey,
        group: atlas_domain::SkillGroup,
        digest: String,
        lore: String,
        formula: String,
    },
    DailyPicks {
        restriction: String,
        picks: [Pick; 2],
        gates: Vec<Gate>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuardedSkill {
    pub effect: usize,
    pub skill: String,
    pub rank: ProficiencyRank,
    pub guard: String,
    pub above: Option<u64>,
    #[serde(default)]
    pub conflict: bool,
    #[serde(default)]
    pub expert_if_trained: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub flag: String,
    pub option: String,
    pub expert: u8,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    pub rank: ProficiencyRank,
    pub option: String,
    pub benefit: String,
    pub second_level: Option<u8>,
    pub feature: Witness,
    pub selector: Witness,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Witness {
    pub record: RecordKey,
    pub clause: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub level: Option<u8>,
    pub rank: ProficiencyRank,
}
