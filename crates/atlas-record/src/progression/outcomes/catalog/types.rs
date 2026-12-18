//! A reviewed sentence either qualifies an existing choice or contributes a
//! temporary grant. The source discriminator is independent of display text.
use atlas_domain::{
    Expiration, GrantComparison, OutcomeTrigger, ProficiencyRank, ProhibitedUse, RecordKey,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Catalog = BTreeMap<RecordKey, Review>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reason: String,
    pub field: String,
    pub digest: String,
    pub clause: String,
    pub restrictions: Vec<String>,
    pub effect: Effect,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    QualifyChoice {
        /// Literal options or the standard skills configuration when omitted.
        eligible: Option<Vec<String>>,
        flag: String,
        producer: usize,
        #[serde(default)]
        gm: bool,
        /// A finite automation list implements a broader restricted choice.
        #[serde(default)]
        open: bool,
    },
    Temporary {
        key: String,
        target: Target,
        trigger: OutcomeTrigger,
        expires: Expiration,
        #[serde(default)]
        prohibited: Vec<ProhibitedUse>,
        paired_skill_feat_divisor: Option<u8>,
        ranks: Ranks,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    OneSkill {
        eligible: Option<Vec<String>>,
    },
    // Each joint award has its own source-local identity.
    AllNamedSkills {
        grants: BTreeMap<String, String>,
    },
    OneLore {
        #[serde(default)]
        gm: bool,
    },
    NamedLore {
        alternatives: Vec<String>,
    },
    // A whole set attached to another choice, not a pick from that set.
    LoreGroup {
        restriction: String,
    },
    RestrictedLore {
        distinct: bool,
        picks: Vec<String>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ranks {
    Increase { cap: ProficiencyRank },
    Floors { branches: Vec<Branch> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub rank: ProficiencyRank,
    pub level: Option<u8>,
    pub prior: Option<Prior>,
    pub restriction: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prior {
    pub lore: Option<String>,
    pub comparison: GrantComparison,
    pub rank: u8,
}
