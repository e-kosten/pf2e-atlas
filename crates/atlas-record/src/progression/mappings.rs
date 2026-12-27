//! Build-time authoring types. A claim applies to one written field only.
use atlas_domain::{
    CompanionCapability, CompanionKind, DivineFont, ItemChoiceRequirement, ProficiencyRank,
    RecordKey, SelectedClassOption, SpellTradition, TraditionSelector,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, Serialize)]
pub struct PrerequisiteMappings {
    pub mappings: BTreeMap<String, RecordKey>,
    pub records: BTreeMap<RecordKey, Vec<Clause>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub clause: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aliases: BTreeMap<String, Alias>,
    pub require: Option<Operand>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Alias {
    pub target: RecordKey,
    pub title: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub target: RecordKey,
    pub title: String,
    pub ancestry: RecordKey,
    pub heading: String,
    pub paragraph: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Feat,
    SkillFeat,
    Heritage,
    Class,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Mature,
    Advanced,
    Specialized,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Slot,
    Focus,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operand {
    All {
        of: Vec<Self>,
    },
    Any {
        of: Vec<Self>,
    },
    Skill {
        skill: String,
        minimum: ProficiencyRank,
    },
    Text {
        parts: Vec<String>,
    },
    Record {
        target: RecordKey,
        title: String,
        family: Family,
        #[serde(default)]
        implicit: bool,
    },
    /// Open-ended condition with verified examples, never an exhaustive list.
    Examples {
        candidates: Vec<Example>,
    },
    Named {
        phrase: String,
        target: RecordKey,
    },
    Alias {
        phrase: String,
        #[serde(default)]
        at_start: bool,
    },
    Companion {
        companion: CompanionCapability,
        phrase: String,
    },
    CompanionStage {
        stage: Stage,
        companion: CompanionKind,
    },
    ClassOption {
        select: SelectedClassOption,
        target: RecordKey,
        title: String,
        phrase: String,
        operand: Option<String>,
    },
    Tradition {
        select: TraditionSelector,
        tradition: SpellTradition,
    },
    Font {
        font: DivineFont,
        phrase: String,
    },
    ItemChoice {
        choice: ItemChoiceRequirement,
        target: RecordKey,
        title: String,
    },
    SameSkill {
        target: RecordKey,
        title: String,
        minimum: ProficiencyRank,
        first_clause: String,
    },
    Spell {
        phrase: String,
        access: Access,
    },
}
