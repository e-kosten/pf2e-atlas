//! Data-only contributions. Each entry is scoped to one owner’s description
//! and, where applicable, the specific effect or linked source it qualifies.
use atlas_domain::{ProficiencyRank, RecordKey};
use serde::{Deserialize, Serialize};

#[path = "admission.rs"]
pub mod admission;
#[path = "lore.rs"]
pub mod lore;

pub type Catalog = std::collections::BTreeMap<RecordKey, Entry>;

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
    ArmorRanks {
        targets: Vec<ArmorTarget>,
        from: Vec<atlas_domain::ClassProficiency>,
        through: ProficiencyRank,
        trigger: ArmorTrigger,
        training: ArmorTrainingSource,
    },
    ArmorTraining {
        base: Vec<Armor>,
        additional: Vec<Armor>,
        requires: Vec<atlas_domain::ClassProficiency>,
        unarmored_expert_level: u8,
    },
    MiskeyedOption {
        options: Vec<String>,
        skill: String,
        flag: String,
        field: String,
    },
    LoreIncreases {
        title: String,
        repeat: String,
    },
    NamedLore {
        name: String,
        /// The authored Lore subject in the unique declaration this rule replaces.
        replaces: String,
    },
    ExactIncreases {
        flags: [String; 2],
    },
    UntrainedChoice {
        flag: String,
    },
    PriorSelection {
        flag: String,
        token: String,
        exclude: bool,
        providers: Vec<RecordKey>,
    },
    GuardedSkill {
        effects: Vec<GuardedSkill>,
        enhancement: Option<String>,
    },
    DailyChoice {
        option: String,
        rank: ProficiencyRank,
        expiry: String,
        prohibited: Vec<atlas_domain::ProhibitedUse>,
        parent: Option<RecordKey>,
        name: Option<String>,
    },
    ActionSkills {
        action: RecordKey,
        group: atlas_domain::SkillGroup,
        digest: String,
        lore: String,
        formula: String,
    },
    DailyPicks {
        prohibited: Vec<atlas_domain::ProhibitedUse>,
        restriction: String,
        picks: [Pick; 2],
        gates: Vec<Gate>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Armor {
    Category(atlas_domain::ClassProficiency),
    Piece { record: RecordKey, name: String },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArmorTarget {
    pub category: atlas_domain::ClassProficiency,
    /// One complete ActiveEffectLike input, independent of its source ordinal.
    pub digest: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArmorTrainingSource {
    Shared,
    Separate { clause: String },
    Subfeature,
    None,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArmorTrigger {
    ClassFeature { class: Option<String> },
    PriorRank,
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

/// A reviewed correction and an award can share a provider. Only the award
/// owns the consumed decisions. Corrections run at their normal binding site.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub paired: Option<admission::PairedTraining>,
    pub lore: Option<lore::Binding>,
    pub capability: Option<admission::Capability>,
    pub selection: Option<admission::Selection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spells: Option<admission::Spells>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub psychic: Option<admission::Psychic>,
    pub review: Option<Review>,
    pub training: Option<Training>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Training {
    #[serde(default)]
    pub independent: Vec<IndependentTraining>,
    pub digest: String,
    pub award: Vec<Award>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndependentTraining {
    pub flag: String,
    pub requires: ProficiencyRank,
    pub rank: ProficiencyRank,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(untagged, deny_unknown_fields)]
pub enum AwardKey {
    Description(String),
    Producer { prompt: String },
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(untagged, deny_unknown_fields)]
pub enum Claim {
    Unique(String),
    Repeated { path: String, occurrence: usize },
}

impl Claim {
    pub fn path(&self) -> &str {
        match self {
            Self::Unique(path) | Self::Repeated { path, .. } => path,
        }
    }
}

/// A reference names a producer and, for an object-valued choice, a member.
/// Consumers still check which members are meaningful in their own domain.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct PromptRef<'a> {
    pub flag: &'a str,
    pub member: Option<&'a str>,
}

impl<'a> PromptRef<'a> {
    pub fn parse(expression: &'a str) -> Option<Self> {
        let path = expression.strip_prefix("{item|flags.")?.strip_suffix('}')?;
        let path = path
            .strip_prefix("system.rulesSelections.")
            .or_else(|| path.strip_prefix("pf2e.rulesSelections."))?;
        let (flag, member) = path
            .split_once('.')
            .map_or((path, None), |(f, m)| (f, Some(m)));
        let valid = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        };
        (valid(flag) && member.is_none_or(valid)).then_some(Self { flag, member })
    }

    pub fn skill_path(path: &'a str) -> Option<Self> {
        Self::parse(path.strip_prefix("system.skills.")?.strip_suffix(".rank")?)
    }
}

pub fn prompt_flag(path: &str) -> Option<&str> {
    Some(
        PromptRef::skill_path(path)
            .or_else(|| PromptRef::parse(path.strip_prefix("system.skills.").unwrap_or(path)))?
            .flag,
    )
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct TrainingConflict {
    pub skill: String,
    pub clause: String,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Award {
    pub conflict: Option<TrainingConflict>,
    pub original_uuid: Option<String>,
    pub with_replacement: Option<atlas_domain::FeatSubstitution>,
    pub key: AwardKey,
    pub clause: String,
    #[serde(default)]
    pub claim: Vec<Claim>,
    #[serde(default)]
    pub prompts: Vec<String>,
    #[serde(default)]
    pub picks: u8,
    pub when: Option<Threshold>,
    #[serde(default)]
    pub test: Vec<String>,
    /// Omission retains the verified structured award.
    #[serde(default)]
    pub grant: Vec<Lesson>,
    pub fallback: Option<Fallback>,
    #[serde(default)]
    pub options: Vec<Bundle>,
    /// A simultaneous grant whose prerequisite can use this entire choice.
    pub coaward: Option<RecordKey>,
    pub restriction: Option<String>,
}

impl Award {
    /// The written option itself determines one named skill or Lore.
    pub fn written_choice(&self) -> bool {
        self.claim.is_empty() && !self.options.is_empty()
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Fallback {
    pub condition: String,
    #[serde(default)]
    pub affected: bool,
    #[serde(default)]
    pub selected: bool,
    pub subjects: Option<Vec<String>>,
    pub when: Option<Threshold>,
    pub picks: Option<u8>,
    /// The usual replacement is training in a different standard skill.
    #[serde(default)]
    pub grant: Vec<Lesson>,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Threshold {
    Untrained,
    Trained,
    Expert,
    Master,
    Legendary,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LessonRank {
    TrainedOrExpert,
    #[serde(untagged)]
    Fixed(ProficiencyRank),
}

impl Default for LessonRank {
    fn default() -> Self {
        Self::Fixed(ProficiencyRank::Trained)
    }
}
impl LessonRank {
    pub fn base(self) -> ProficiencyRank {
        match self {
            Self::TrainedOrExpert => ProficiencyRank::Trained,
            Self::Fixed(rank) => rank,
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub subjects: Vec<String>,
    #[serde(default)]
    pub rank: LessonRank,
    pub selection: Option<atlas_domain::OutcomeSelection>,
    pub level: Option<u8>,
    #[serde(default)]
    pub increase: bool,
    pub position: Option<u8>,
    pub source: Option<usize>,
    pub prompt: Option<String>,
    pub option: Option<usize>,
    #[serde(default)]
    pub then: Vec<Stage>,
    pub requires: Option<Threshold>,
    pub also_trained: Option<String>,
    pub different: Option<String>,
    pub active: Option<Threshold>,
    pub comparison: Option<atlas_domain::GrantComparison>,
    pub except: Option<Vec<String>>,
    #[serde(default)]
    pub restrictions: Vec<String>,
    #[serde(default)]
    pub structured: bool,
    pub clause: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub rank: ProficiencyRank,
    pub level: u8,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub label: String,
    pub subjects: Vec<String>,
}
