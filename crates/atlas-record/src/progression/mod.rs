//! Root character-building progression prepared against a complete source inventory.
pub mod access;
pub mod awards;
mod binding;
pub mod capabilities;
pub mod grants;
pub mod qualification;
use awards::GrantSelection;
mod build_condition;
mod class_choice;
pub mod class_sources;
pub mod companions;
pub mod decisions;
mod spell_list;
pub use spell_list::{qualify_spell_pool, spell_choice_predicate, spell_list_predicate};
mod deferred;
pub mod facts;
pub use deferred::DeferredGrantPreparation;
mod grant_predicate;
mod rules;
pub use rules::RuleInputs;
mod identity;
pub use identity::{
    ProgressionSubject, attribute_minimum, build_condition, build_condition_key, capability,
    capability_key, companion_capability, companion_subject_key, legacy_subject_candidate,
    legacy_subject_key, proficiency_rank, selected_class_option, skill_rank,
    skill_rank_subject_key,
};
pub mod feat_slots;
mod mappings;
mod outcomes;
mod parse;
pub mod timing;
pub use outcomes::{
    ActivationCondition, CheckedSubstitution, CreationInput, CreationProjection,
    CreationSupplement, OutcomeDuration, OutcomeSelection, PairedAward, ProficiencyDiagnostic,
    ProficiencyEvidence, ProficiencyIssue, ProficiencyLink, ProficiencyOutcome, ProficiencySupport,
    StartingGroup, StartingOption, SubstitutionDecision, proficiency_evidence, restricted_lore,
};
mod spell_advancement;
pub use spell_advancement::{
    SpellAdvancementPreparation, SpellDependency, SpellLearning, SpellSelector,
};
mod subjects;
use subjects::Declaration;
use subjects::declared_grant_condition;
pub use subjects::{AwardSkills, FixedSkillGrant, SkillChoiceGrant};
#[cfg(test)]
mod tests;
mod title;

use crate::source_content::{PreparedSourceContent, SourceContentLocator, prepared_plain_text};
use crate::source_record::{
    ItemSourceView, SourceBackedRecord, SourceContentOutcome, SourceContentRole,
    SourceContentStatus, SourceFieldView, SourceNodeView,
};
pub use atlas_domain::{
    AttackScope, BuildCondition, BuildFact, CastingRequirement, ChampionReactionEffect,
    CharacterRequirement, CompanionQualification, ConditionReference, CountRequirement,
    CountedBuildFacts, DivineRequirement, Element, ElementalPhilosophy, ItemChoiceRequirement,
    KitsuneForm, MagaambyanBranch, NecromancerSelector, QualifiedCompanionRequirement,
    QualifiedProficiencySubject, SelectionRequirement, TraditionSelector, UnarmedAttack,
    Werecreature,
};
pub use atlas_domain::{
    Attribute, CastingCriterion, CastingMode, CompanionAttackName, CompanionKind, DistinctSkillSet,
    DivineFont, InnateSpellOrigin, NamedSpellAccess, ProficiencyRank, ProficiencySubject,
    RankComparison, SelectedClassOption, SkillGroup, SpellGrant, SpellQualification,
    SpellTradition, TraditionSkillSource,
};
use atlas_domain::{CompanionCapability, RecordKey, TraitKey};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{FeatSystemSourceCategory, JSONValue, SourceFromSchemaAELikeSchemaMode},
};
use class_choice::ClassChoice;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use title::normalize_title;

/// Compiled temporary effects and restrictions participate in setup freshness.
const GRANT_REVIEWS: &str = include_str!(concat!(env!("OUT_DIR"), "/grants.json"));

const GRANT_EVIDENCE: &str = include_str!(concat!(env!("OUT_DIR"), "/grant_evidence.json"));
const MAPPING_INPUT: &str = include_str!(concat!(env!("OUT_DIR"), "/prerequisite_mappings.json"));
static MAPPINGS: std::sync::LazyLock<Result<PrerequisiteMappings, String>> =
    std::sync::LazyLock::new(|| {
        serde_json::from_str(MAPPING_INPUT)
            .map_err(|err| format!("invalid bundled prerequisite mappings: {err}"))
    });

/// Canonical inputs in reference fingerprint order. Preparation reads the
/// same bytes lazily, without hashing TOML formatting or filesystem order.
pub const REFERENCE_INPUTS: [&str; 7] = [
    companions::CATALOG,
    MAPPING_INPUT,
    GRANT_EVIDENCE,
    GRANT_REVIEWS,
    decisions::DECLARATIONS,
    feat_slots::DECLARATIONS,
    spell_advancement::DECLARATIONS,
];

/// Identifies a reviewed mind for labeling an existing grant pool. Membership
/// alone never establishes that the grants survived source verification.
pub fn is_psychic_mind(key: &RecordKey) -> bool {
    matches!(
        outcomes::CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get(key))
            .and_then(|entry| entry.psychic.as_ref()),
        Some(outcomes::admission::Psychic::Mind { .. })
    )
}

/// The compiled catalog used by source preparation and contributor diagnostics.
pub fn prerequisite_mappings() -> Result<&'static PrerequisiteMappings, &'static str> {
    MAPPINGS.as_ref().map_err(String::as_str)
}

pub use mappings::PrerequisiteMappings;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionRecord {
    /// Separate source clauses are cumulative.
    pub requirements: Vec<PrerequisiteClause>,
    pub ancestry_access: Vec<AncestryFeatAccess>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrerequisiteClause {
    pub locator: SourceContentLocator,
    pub expression: EntryCondition,
}

pub type EntryCondition = atlas_domain::Condition<EntryTest>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryTest {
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
        evidence: CastingEvidence,
    },
    Companion {
        capability: CompanionCapability,
        label: String,
    },
    BuildCondition {
        condition: BuildCondition,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name_range: Option<TextRange>,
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
    QualifiedIdentity,
}

impl PrerequisiteEvidence {
    // Extra conditions on these identities appear as sibling leaves. A
    // qualified reference to a feature or action alone proves less.
    fn qualified(key: &RecordKey) -> Self {
        match key.pack().as_str() {
            "feats-srd" | "classes" | "heritages" => Self::QualifiedIdentity,
            _ => Self::QualifiedTitle,
        }
    }
}

/// Presentation and source spans for one casting prerequisite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastingEvidence {
    Standard,
    Authored {
        label: String,
    },
    NamedSpell {
        name: String,
        operand_range: TextRange,
        text_range: TextRange,
        label: Option<String>,
    },
}

/// Byte offsets in the unmodified authored plain-text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

pub trait EntryConditionExt {
    fn linked_record(&self) -> Option<(&RecordKey, Option<TextRange>)>;
    fn subject_context<'a>(&self, owner: &'a RecordKey) -> Option<&'a RecordKey>;
    fn progression_subject(
        &self,
        owner: &RecordKey,
    ) -> Result<Option<ProgressionSubject<'_>>, serde_json::Error>;
}

mod skills;
pub use skills::STANDARD_SKILLS;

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
        mut visit: impl FnMut(&'a EntryCondition, &str, usize, bool),
    ) {
        self.expression.visit(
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
    class_choices: Vec<class_choice::Selector>,
    item_choices: Vec<ItemChoiceRequirement>,
    philosophy: bool,
    assurance_skill_choice: bool,
    verified_example: bool,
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
    declarations: &'static BTreeMap<RecordKey, Vec<mappings::Clause>>,
    candidates: BTreeMap<String, Vec<ProgressionCandidate>>,
    excluded: BTreeSet<String>,
}

impl ProgressionCandidate {
    pub fn from_record(record: &SourceBackedRecord, source_path: &str) -> Option<Self> {
        Self::read(record, source_path, None)
    }

    pub fn from_rules(rules: &RuleInputs<'_>, source_path: &str) -> Option<Self> {
        Self::read(rules.record, source_path, Some(rules))
    }

    fn read(
        record: &SourceBackedRecord,
        source_path: &str,
        prepared: Option<&RuleInputs<'_>>,
    ) -> Option<Self> {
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
        let expected = build_condition::expected_choices(record.key(), item);
        let assurance = name == "Assurance";
        let decoded = (prepared.is_none() && (assurance || !expected.is_empty()))
            .then(|| RuleInputs::read(record));
        let rules = prepared.or(decoded.as_ref());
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
            assurance_skill_choice: assurance && rules.is_some_and(has_assurance_skill_choice),
            verified_example: binding::matches_example(record, item),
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
            item_choices: rules
                .map(|rules| build_condition::declared_choices(rules, expected))
                .unwrap_or_default(),
            philosophy: matches!(item, ItemSourceView::DeitySource(deity)
                if deity.system.as_value().is_some_and(|system| system.category.as_value()
                    == Some(&atlas_foundry_model::generated::DeityCategory::Philosophy))),
            spell_traits,
        })
    }
}

impl ProgressionIndex {
    pub fn new() -> Result<Self, &'static str> {
        decisions::validate()?;
        feat_slots::validate()?;
        let mappings = prerequisite_mappings()?;
        Ok(Self {
            mappings: &mappings.mappings,
            declarations: &mappings.records,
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

    fn resolve_class_choice<const N: usize>(
        &self,
        titles: [&str; N],
        selector: class_choice::Selector,
    ) -> Option<&ProgressionCandidate> {
        if titles.iter().any(|title| self.excluded.contains(*title)) {
            return None;
        }
        let mut candidates = titles
            .into_iter()
            .filter_map(|title| self.candidates.get(title))
            .flatten()
            .filter(|candidate| candidate.class_choices.contains(&selector));
        let candidate = candidates.next()?;
        (!candidates.any(|other| other.key != candidate.key)).then_some(candidate)
    }

    fn mapped_candidate(&self, mapping: &mappings::Alias) -> Option<&ProgressionCandidate> {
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
        mapping: Option<&mappings::Alias>,
        name: &str,
        qualification: Option<SpellQualification>,
    ) -> Option<&ProgressionCandidate> {
        let is_spell = |candidate: &ProgressionCandidate| {
            candidate.family == "spell" && candidate.key.pack().as_str() == "spells-srd"
        };
        let candidate = if let Some(mapping) = mapping {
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

fn has_assurance_skill_choice(rules: &RuleInputs<'_>) -> bool {
    use atlas_foundry_model::generated::SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetConfig;
    rules.pending("assurance").is_some_and(|(_, choice)| {
        choice
            .flag
            .as_value()
            .is_some_and(|flag| flag == "assurance")
            && matches!(choice.choices.as_value(), Some(ChoiceSetConfig(config))
                if config.config.as_value().is_some_and(|value| value == "skills"))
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
    rules: &RuleInputs<'_>,
    source_path: &str,
    index: &ProgressionIndex,
    content: &[SourceContentOutcome],
) -> Option<ProgressionRecord> {
    let record = rules.record;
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
        let declarations = index.declarations.get(record.key());
        for prepared in content.iter().filter_map(binding::root) {
            let Some(raw) = record.authored_content_at(&prepared.locator).value() else {
                continue;
            };
            let Some(visible) = clause_text(prepared) else {
                continue;
            };
            if visible.trim().is_empty() {
                continue;
            }
            let declaration =
                declarations.and_then(|rows| rows.iter().find(|row| row.clause == raw));
            let parser = parse::ClauseParser {
                source: raw,
                visible: &visible,
                references: &prepared.references,
                owner: record.key(),
                owner_archetype: archetype_folder(source_path),
                owner_class_traits,
                owner_traits: item.traits().value().unwrap_or_default(),
                declaration,
                index,
            };
            requirements.push(PrerequisiteClause {
                locator: prepared.locator.clone(),
                expression: if declaration.is_some_and(|d| !binding::verified(d, record, content)) {
                    EntryCondition::Test(EntryTest::Unresolved {
                        text: visible.trim().to_owned(),
                    })
                } else {
                    parser.parse()
                },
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
    let ancestry_access = ancestry_feat_access(rules, item, content);
    (!requirements.is_empty() || !ancestry_access.is_empty()).then_some(ProgressionRecord {
        requirements,
        ancestry_access,
    })
}

fn ancestry_feat_access(
    rules: &RuleInputs<'_>,
    item: ItemSourceView<'_>,
    content: &[SourceContentOutcome],
) -> Vec<AncestryFeatAccess> {
    if item.family() != "heritage" {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, rule) in rules.indexed() {
        let RuleSource::ActiveEffectLike(rule) = rule else {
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
                    record: rules.record.key().clone(),
                    owners: Vec::new(),
                    field: format!("/system/rules/{index}/value"),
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
