//! Root character-building progression prepared against a complete source inventory.
pub mod access;
mod build_condition;
mod build_facts;
mod casting_requirement;
mod class_choice;
pub mod class_sources;
pub mod companions;
mod grant_predicate;
mod mappings;
mod parse;
pub use grant_predicate::{DeclaredGrantCondition, GrantComparison, GrantOption};
mod subjects;
pub use subjects::{
    CheckedDeclaredGrant, FixedSkillGrant, ProgressionSubject, companion_subject_key,
    declared_grant_condition, fixed_skill_grants, skill_rank_subject_key,
};
#[cfg(test)]
mod tests;
mod title;

use crate::source_content::{PreparedSourceContent, SourceContentLocator, prepared_plain_text};
use crate::source_record::{
    ActorSave, ClassProficiency, ItemSourceView, SourceBackedRecord, SourceContentOutcome,
    SourceContentRole, SourceContentStatus, SourceFieldView, SourceNodeView,
};
use atlas_domain::{CompanionCapability, RecordKey, TraitKey};
use atlas_foundry_model::{
    RuleSource, SourceContext, SourcePresence,
    generated::{FeatSystemSourceCategory, JSONValue, SourceFromSchemaAELikeSchemaMode},
};
pub use build_condition::{
    BuildCondition, CharacterRequirement, CompanionAttackName, CompanionKind,
    CompanionQualification, ConditionReference, CountRequirement, DivineFont, DivineRequirement,
    Element, ElementalPhilosophy, ItemChoiceRequirement, KitsuneForm, MagaambyanBranch,
    NecromancerSelector, QualifiedCompanionRequirement, QualifiedProficiencySubject,
    SelectedClassOption, SelectionRequirement, TraditionSelector, Werecreature,
};
pub use build_facts::{
    AttackScope, BuildFact, ChampionReactionEffect, CountedBuildFacts, UnarmedAttack,
};
pub use casting_requirement::{
    CastingCriterion, CastingMode, CastingRequirement, InnateSpellOrigin, NamedSpellAccess,
    RankComparison, SpellGrant, SpellQualification, SpellTradition,
};
use class_choice::ClassChoice;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use title::normalize_title;

const MAPPING_INPUT: &str = include_str!(concat!(env!("OUT_DIR"), "/prerequisite_mappings.json"));
static MAPPINGS: std::sync::LazyLock<Result<PrerequisiteMappings, String>> =
    std::sync::LazyLock::new(|| {
        serde_json::from_str(MAPPING_INPUT)
            .map_err(|err| format!("invalid bundled prerequisite mappings: {err}"))
    });

/// Deterministic compiled catalog consumed by source preparation.
pub fn prerequisite_mapping_input() -> &'static str {
    MAPPING_INPUT
}

/// The compiled catalog used by source preparation and contributor diagnostics.
pub fn prerequisite_mappings() -> Result<&'static PrerequisiteMappings, &'static str> {
    MAPPINGS.as_ref().map_err(String::as_str)
}

pub use mappings::{PrerequisiteMappings, ScopedPrerequisiteMapping};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionRecord {
    /// Separate source clauses are cumulative.
    pub requirements: Vec<PrerequisiteClause>,
    pub ancestry_access: Vec<AncestryFeatAccess>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrerequisiteClause {
    pub locator: SourceContentLocator,
    pub expression: PrerequisiteExpression,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PrerequisiteExpression {
    AllOf {
        children: Vec<Self>,
    },
    AnyOf {
        children: Vec<Self>,
    },
    Record {
        record_key: RecordKey,
        label: String,
        evidence: PrerequisiteEvidence,
        text_range: Option<TextRange>,
    },
    Proficiency {
        subject: ProficiencySubject,
        minimum: ProficiencyRank,
    },
    /// Two different skills in the named set must meet the respective floors.
    DistinctSkillProficiencies {
        skills: DistinctSkillSet,
        minimums: [ProficiencyRank; 2],
    },
    AttributeMinimum {
        attribute: Attribute,
        minimum: i8,
    },
    Casting {
        requirement: CastingRequirement,
    },
    Companion {
        capability: CompanionCapability,
        label: String,
    },
    BuildCondition {
        condition: BuildCondition,
        label: String,
    },
    Unresolved {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrerequisiteEvidence {
    AuthoredReference,
    ReviewedMapping,
    ExactTitle,
    SameArchetypeDedication,
    QualifiedTitle,
}

/// Byte offsets in the unmodified authored plain-text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

impl PrerequisiteExpression {
    /// The exact destination and, for inline navigation, the written name.
    pub fn linked_record(&self) -> Option<(&RecordKey, Option<TextRange>)> {
        match self {
            Self::Record {
                record_key,
                text_range,
                ..
            } => Some((record_key, *text_range)),
            Self::Casting {
                requirement:
                    CastingRequirement::NamedSpell {
                        record_key,
                        text_range,
                        ..
                    },
            } => Some((record_key, Some(*text_range))),
            Self::BuildCondition { condition, .. } => condition.linked_record(),
            _ => None,
        }
    }
}

/// PF2e standard named skills used in prerequisite clauses.
pub const STANDARD_SKILLS: &[&str] = &[
    "Acrobatics",
    "Arcana",
    "Athletics",
    "Crafting",
    "Deception",
    "Diplomacy",
    "Intimidation",
    "Medicine",
    "Nature",
    "Occultism",
    "Performance",
    "Religion",
    "Society",
    "Stealth",
    "Survival",
    "Thievery",
];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillGroup {
    AnySkill,
    AnyLore,
    TerrainLore,
    RecallKnowledge,
    DecipherWriting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistinctSkillSet {
    ArcanaOrNature,
    MagicalTraditions,
}

/// A choice of tradition selects Arcana (arcane), Nature (primal), Occultism
/// (occult), or Religion (divine). Bloodrager only allows arcane or divine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraditionSkillSource {
    BloodragerTradition,
    SorcererBloodline,
    SummonerEidolon,
    WitchPatron,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProficiencyRank {
    Trained,
    Expert,
    Master,
    Legendary,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AncestryFeatAccess {
    pub trait_key: String,
    pub locator: SourceContentLocator,
}

pub struct PrerequisiteTarget<'a> {
    pub locator: &'a SourceContentLocator,
    pub leaf_path: String,
    pub target_key: &'a RecordKey,
}

impl PrerequisiteClause {
    /// Visits nodes in source order with their persisted occurrence path, depth
    /// within this clause and whether the node is below an AnyOf group.
    pub fn visit_nodes<'a>(
        &'a self,
        clause_index: usize,
        mut visit: impl FnMut(&'a PrerequisiteExpression, &str, usize, bool),
    ) {
        fn walk<'a>(
            expression: &'a PrerequisiteExpression,
            path: &mut String,
            depth: usize,
            alternative: bool,
            visit: &mut impl FnMut(&'a PrerequisiteExpression, &str, usize, bool),
        ) {
            visit(expression, path, depth, alternative);
            let children = match expression {
                PrerequisiteExpression::AllOf { children }
                | PrerequisiteExpression::AnyOf { children } => children,
                _ => return,
            };
            let alternative =
                alternative || matches!(expression, PrerequisiteExpression::AnyOf { .. });
            let parent_length = path.len();
            for (index, child) in children.iter().enumerate() {
                path.push_str(&format!("/children/{index}"));
                walk(child, path, depth + 1, alternative, visit);
                path.truncate(parent_length);
            }
        }

        walk(
            &self.expression,
            &mut format!("/requirements/{clause_index}/expression"),
            0,
            false,
            &mut visit,
        );
    }
}

impl ProgressionRecord {
    pub fn record_targets(&self) -> Vec<PrerequisiteTarget<'_>> {
        let mut targets = Vec::new();
        for (index, clause) in self.requirements.iter().enumerate() {
            clause.visit_nodes(index, |expression, path, _, _| {
                if let Some((target_key, _)) = expression.linked_record() {
                    targets.push(PrerequisiteTarget {
                        locator: &clause.locator,
                        leaf_path: path.to_owned(),
                        target_key,
                    });
                }
            });
        }
        targets
    }
}

#[derive(Debug)]
pub struct ProgressionCandidate {
    key: RecordKey,
    family: &'static str,
    class_feature: bool,
    name: String,
    archetype: Option<String>,
    dedication: bool,
    stance_feat: bool,
    skill_feat: bool,
    class_choices: Vec<&'static ClassChoice>,
    item_choices: Vec<ItemChoiceRequirement>,
    selected_class_options: Vec<SelectedClassOption>,
    philosophy: bool,
    assurance_skill_choice: bool,
    avowed_insight_heritage: bool,
    spell_traits: Option<SpellTraits>,
}

#[derive(Debug)]
struct SpellTraits {
    cantrip: bool,
    focus: bool,
}

/// Retains compact identity evidence only. Excluded Item titles reserve their
/// entire lookup key because an unavailable body cannot establish its family.
#[derive(Debug)]
pub struct ProgressionIndex {
    mappings: &'static BTreeMap<String, RecordKey>,
    scoped_mappings: &'static BTreeMap<RecordKey, BTreeMap<String, ScopedPrerequisiteMapping>>,
    candidates: BTreeMap<String, Vec<ProgressionCandidate>>,
    excluded: BTreeSet<String>,
}

impl ProgressionCandidate {
    pub fn from_record(record: &SourceBackedRecord, source_path: &str) -> Option<Self> {
        if !participates_in_title_lookup(record.key().pack().as_str()) {
            return None;
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return None;
        };
        let family = item.family();
        if !is_prerequisite_family(family) && !matches!(family, "action" | "spell") {
            return None;
        }
        let name = SourceNodeView::Item(item).name().value()?.to_owned();
        let class_feature = item
            .feat_category()
            .value()
            .is_some_and(|category| *category == FeatSystemSourceCategory::Classfeature);
        let dedication = item
            .traits()
            .value()
            .is_some_and(|values| values.iter().any(|trait_key| trait_key == "dedication"));
        let class_choices = if class_feature && record.key().pack().as_str() == "classfeatures" {
            ClassChoice::for_feature(item)
        } else {
            Vec::new()
        };
        let spell_traits = match item {
            ItemSourceView::SpellSource(spell)
                if matches!(spell.system, SourcePresence::Value(_))
                    && matches!(
                        item.spell_ritual(),
                        SourceFieldView::Missing | SourceFieldView::Value(false)
                    ) =>
            {
                Some(SpellTraits {
                    cantrip: item.spell_cantrip().value() == Some(true),
                    focus: item.spell_focus().value() == Some(true),
                })
            }
            _ => None,
        };
        Some(Self {
            key: record.key().clone(),
            family,
            class_feature,
            assurance_skill_choice: name == "Assurance" && has_assurance_skill_choice(item),
            avowed_insight_heritage: parse::mixed::supports_avowed_insight(record, item),
            name,
            archetype: archetype_folder(source_path).map(str::to_owned),
            dedication,
            skill_feat: item.feat_category().value() == Some(&FeatSystemSourceCategory::Skill),
            stance_feat: family == "feat"
                && item
                    .traits()
                    .value()
                    .is_some_and(|traits| traits.iter().any(|key| key == "stance")),
            class_choices,
            item_choices: ItemChoiceRequirement::declared_choices(record.key(), item),
            selected_class_options: if class_feature
                && record.key().pack().as_str() == "classfeatures"
            {
                SelectedClassOption::declared_tags(item)
            } else {
                Vec::new()
            },
            philosophy: matches!(item, ItemSourceView::DeitySource(deity)
                if deity.system.as_value().is_some_and(|system| system.category.as_value()
                    == Some(&atlas_foundry_model::generated::DeityCategory::Philosophy))),
            spell_traits,
        })
    }
}

impl ProgressionIndex {
    pub fn new() -> Result<Self, &'static str> {
        let mappings = prerequisite_mappings()?;
        Ok(Self {
            mappings: &mappings.mappings,
            scoped_mappings: &mappings.scoped,
            candidates: BTreeMap::new(),
            excluded: BTreeSet::new(),
        })
    }

    pub fn insert(&mut self, record: &SourceBackedRecord, source_path: &str) {
        if let Some(candidate) = ProgressionCandidate::from_record(record, source_path) {
            self.insert_candidate(candidate);
        }
    }

    pub fn insert_candidate(&mut self, candidate: ProgressionCandidate) {
        self.candidates
            .entry(normalize_title(&candidate.name))
            .or_default()
            .push(candidate);
    }

    pub fn exclude_name(&mut self, pack: &str, name: &str) {
        if participates_in_title_lookup(pack) {
            self.excluded.insert(normalize_title(name));
        }
    }

    fn resolve(&self, title: &str, qualification: Qualification) -> Option<&ProgressionCandidate> {
        self.unique_title(title, |candidate| qualification.accepts(candidate))
            .filter(|candidate| is_prerequisite_family(candidate.family))
    }

    fn unique_title(
        &self,
        title: &str,
        accepts: impl Fn(&ProgressionCandidate) -> bool,
    ) -> Option<&ProgressionCandidate> {
        let title = normalize_title(title);
        if self.excluded.contains(&title) {
            return None;
        }
        let mut candidates = self
            .candidates
            .get(&title)?
            .iter()
            .filter(|candidate| accepts(candidate));
        let candidate = candidates.next()?;
        candidates.next().is_none().then_some(candidate)
    }

    fn resolve_class_choice(
        &self,
        bare: &str,
        qualified: &str,
        choice: &ClassChoice,
    ) -> Option<&ProgressionCandidate> {
        let titles = [bare, qualified];
        if titles.iter().any(|title| self.excluded.contains(*title)) {
            return None;
        }
        let mut candidates = titles
            .into_iter()
            .filter_map(|title| self.candidates.get(title))
            .flatten()
            .filter(|candidate| candidate.class_choices.contains(&choice));
        let candidate = candidates.next()?;
        (!candidates.any(|other| other.key != candidate.key)).then_some(candidate)
    }

    fn scoped_mapping(&self, owner: &RecordKey, name: &str) -> Option<&ScopedPrerequisiteMapping> {
        self.scoped_mappings.get(owner)?.get(&normalize_title(name))
    }

    fn mapped_candidate(
        &self,
        mapping: &ScopedPrerequisiteMapping,
    ) -> Option<&ProgressionCandidate> {
        self.exact_title_key(&mapping.title, &mapping.target)
    }

    fn exact_title_key(&self, title: &str, key: &RecordKey) -> Option<&ProgressionCandidate> {
        self.candidates
            .get(&normalize_title(title))?
            .iter()
            .find(|candidate| &candidate.key == key)
    }

    fn resolve_spell(
        &self,
        owner: &RecordKey,
        name: &str,
        qualification: Option<SpellQualification>,
    ) -> Option<&ProgressionCandidate> {
        let is_spell = |candidate: &ProgressionCandidate| {
            candidate.family == "spell" && candidate.key.pack().as_str() == "spells-srd"
        };
        let candidate = if let Some(mapping) = self.scoped_mapping(owner, name) {
            self.mapped_candidate(mapping)
                .filter(|candidate| is_spell(candidate))?
        } else {
            self.unique_title(name, is_spell)?
        };
        let traits = candidate.spell_traits.as_ref()?;
        let qualified = match qualification {
            Some(SpellQualification::Cantrip) => traits.cantrip,
            Some(SpellQualification::Focus) => traits.focus,
            None => true,
        };
        qualified.then_some(candidate)
    }
}

fn has_assurance_skill_choice(item: ItemSourceView<'_>) -> bool {
    use crate::source_record::class_choices::{pending_choice, rules};
    use atlas_foundry_model::generated::SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetConfig;
    rules(item).is_some_and(|rules| {
        rules
            .iter()
            .filter(|rule| {
                matches!(rule, RuleSource::ChoiceSet(choice) if pending_choice(choice)
            && choice.flag.as_value().is_some_and(|flag| flag == "assurance")
            && matches!(choice.choices.as_value(), Some(ChoiceSetConfig(config))
                if config.config.as_value().is_some_and(|value| value == "skills")))
            })
            .count()
            == 1
    })
}

fn participates_in_title_lookup(pack: &str) -> bool {
    // Monster glossary reprints do not establish ambiguity in character options.
    pack != "bestiary-ability-glossary-srd"
}

fn archetype_folder(path: &str) -> Option<&str> {
    let (_, after) = path.split_once("/feats/archetype/")?;
    let (folder, _) = after.split_once('/')?;
    Some(folder)
}

fn is_prerequisite_family(family: &str) -> bool {
    matches!(
        family,
        "feat" | "heritage" | "ancestry" | "class" | "background" | "deity"
    )
}

#[derive(Clone, Copy)]
enum Qualification {
    Unqualified,
    Family(&'static str),
    ClassFeature,
}

impl Qualification {
    fn accepts(self, candidate: &ProgressionCandidate) -> bool {
        match self {
            Self::Unqualified => true,
            Self::Family(family) => candidate.family == family,
            Self::ClassFeature => candidate.family == "feat" && candidate.class_feature,
        }
    }
}

/// The visible prerequisite text used for interpretation and whole-clause fallback.
/// Standalone validation rebuilds prepared HTML and may omit the cached text.
pub fn clause_text(prepared: &PreparedSourceContent) -> Option<Cow<'_, str>> {
    if prepared.text.is_empty() {
        prepared_plain_text(&prepared.html).ok().map(Cow::Owned)
    } else {
        Some(Cow::Borrowed(prepared.text.as_str()))
    }
}

/// A complete written casting operand can stand beside an attribute threshold
/// even when source preparation cannot resolve that operand.
pub fn is_standalone_casting_operand(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let text = text.strip_prefix("the ").unwrap_or(&text);
    text.strip_prefix("ability to cast ")
        .is_some_and(|tail| !tail.is_empty())
}

pub fn prepare(
    record: &SourceBackedRecord,
    source_path: &str,
    index: &ProgressionIndex,
    content: &[SourceContentOutcome],
) -> Option<ProgressionRecord> {
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return None;
    };
    let mut requirements = Vec::new();
    if item.family() == "feat" {
        let owner_class_traits = if item
            .feat_category()
            .value()
            .is_some_and(|category| *category == FeatSystemSourceCategory::Class)
        {
            item.traits().value().unwrap_or_default()
        } else {
            &[]
        };
        for outcome in content {
            if outcome.role != SourceContentRole::Prerequisite
                || !outcome.locator().owners.is_empty()
            {
                continue;
            }
            let SourceContentStatus::Prepared(prepared) = &outcome.status else {
                continue;
            };
            let Some(raw) = record.authored_content_at(&prepared.locator).value() else {
                continue;
            };
            let Some(visible) = clause_text(prepared) else {
                continue;
            };
            if visible.trim().is_empty() {
                continue;
            }
            let parser = parse::ClauseParser {
                source: raw,
                visible: &visible,
                references: &prepared.references,
                owner: record.key(),
                owner_archetype: archetype_folder(source_path),
                owner_class_traits,
                owner_traits: item.traits().value().unwrap_or_default(),
                assurance_skill_scope: record.key().pack().as_str() == "feats-srd"
                    && record.key().id().as_str() == "H3I2X0f7v4EzwxuN"
                    && record
                        .authored_content_at(&SourceContentLocator {
                            record: record.key().clone(),
                            owners: Vec::new(),
                            field: "/system/prerequisites/value/0/value".into(),
                        })
                        .value()
                        .is_some_and(|text| {
                            text.eq_ignore_ascii_case(
                                "expert in a skill with the recall knowledge action",
                            )
                        }),
                index,
            };
            requirements.push(PrerequisiteClause {
                locator: prepared.locator.clone(),
                expression: parser.parse(),
            });
        }
    }
    requirements.sort_by_key(|clause| {
        clause
            .locator
            .field
            .split('/')
            .nth(4)
            .and_then(|index| index.parse::<usize>().ok())
    });
    let ancestry_access = ancestry_feat_access(record.key(), item, content);
    (!requirements.is_empty() || !ancestry_access.is_empty()).then_some(ProgressionRecord {
        requirements,
        ancestry_access,
    })
}

fn ancestry_feat_access(
    record: &RecordKey,
    item: ItemSourceView<'_>,
    content: &[SourceContentOutcome],
) -> Vec<AncestryFeatAccess> {
    if item.family() != "heritage" {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, raw) in item.rules().value().unwrap_or_default().iter().enumerate() {
        if raw
            .key
            .as_value()
            .is_none_or(|key| key != "ActiveEffectLike")
        {
            continue;
        }
        let field = format!("/system/rules/{index}");
        let Ok(RuleSource::ActiveEffectLike(rule)) = raw.interpret(SourceContext::new(
            record.to_string(),
            "progression",
            &field,
        )) else {
            continue;
        };
        let Some(JSONValue::String(value)) = rule.value.as_value() else {
            continue;
        };
        if !matches!(
            &rule.ignored,
            SourcePresence::Missing | SourcePresence::Value(false)
        ) || !matches!(&rule.predicate, SourcePresence::Missing)
            || !matches!(&rule.phase, SourcePresence::Missing)
            || !matches!(
                &rule.requires_equipped,
                SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
            )
            || !matches!(
                &rule.requires_investment,
                SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
            )
            || rule.mode.as_value() != Some(&SourceFromSchemaAELikeSchemaMode::Add)
            || rule
                .path
                .as_value()
                .is_none_or(|path| path != "system.details.ancestry.countsAs")
            || !is_feat_pool_trait(value)
        {
            continue;
        }
        if seen.insert(value.clone()) {
            output.push(AncestryFeatAccess {
                trait_key: value.clone(),
                locator: SourceContentLocator {
                    record: record.clone(),
                    owners: Vec::new(),
                    field: format!("{field}/value"),
                },
            });
        }
    }
    if item.heritage_versatile().value() == Some(true)
        && let Some(description) = content.iter().find_map(|outcome| {
            let SourceContentStatus::Prepared(prepared) = &outcome.status else {
                return None;
            };
            (outcome.role == SourceContentRole::Description
                && prepared.locator.owners.is_empty()
                && prepared.locator.field == "/system/description/value")
                .then_some(prepared)
        })
        && let Some(text) = clause_text(description)
    {
        for trait_key in authored_heritage_feat_pools(&text) {
            if seen.insert(trait_key.clone()) {
                output.push(AncestryFeatAccess {
                    trait_key,
                    locator: description.locator.clone(),
                });
            }
        }
    }
    output
}

fn is_feat_pool_trait(value: &str) -> bool {
    TraitKey::new(value).is_ok()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Interpret whole, positive feat-selection sentences used by versatile heritages.
/// Trait membership and the ancestry feat category are verified when applying
/// these declarations to the admitted corpus.
fn authored_heritage_feat_pools(description: &str) -> Vec<String> {
    let description = description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
        .replace('’', "'");
    description
        .split_inclusive(['.', '!', '?'])
        .filter_map(|sentence| {
            let sentence = sentence.trim().strip_suffix('.')?;
            let sentence = sentence.strip_prefix("in addition, ").unwrap_or(sentence);
            let (selection, shared_feat_suffix) = if let Some(selection) =
                sentence.strip_prefix("when you gain an ancestry feat, ")
            {
                (
                    selection.strip_suffix(" feats in addition to those from your ancestry")?,
                    true,
                )
            } else {
                let selection = sentence.strip_suffix(" whenever you gain an ancestry feat")?;
                let selection = selection
                    .strip_suffix(" and feats from your ancestry")
                    .or_else(|| {
                        selection.strip_suffix(" and feats from your other parent's ancestry")
                    })?;
                (selection.trim_end_matches(','), false)
            };
            let selection = selection
                .strip_prefix("you can choose from ")
                .or_else(|| selection.strip_prefix("you can select from "))?;
            selection
                .split(", ")
                .flat_map(|part| part.split(" and "))
                .map(|part| {
                    let key = if shared_feat_suffix {
                        part
                    } else {
                        part.strip_suffix(" feats")?
                    };
                    is_feat_pool_trait(key).then(|| key.to_owned())
                })
                .collect::<Option<Vec<_>>>()
        })
        .flatten()
        .collect()
}
