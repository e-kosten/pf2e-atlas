//! Keep what the grant specifies separate from the evidence for applying it.
use super::{Declaration, STANDARD_SKILLS};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::GuardTest;
use atlas_domain::{ActivationCondition, GrantChoice};
use atlas_foundry_model::{
    RuleSource,
    generated::{
        ChoiceSetRule, SourceFromSchemaChoiceSetSchemaChoices as Choices, StringOrNumber,
        StringOrNumberOrObject,
    },
};

fn literal(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// Foundry derives an omitted flag from the rule slug or the containing item.
/// Restrict defaults to plain slugs whose camel-case conversion is unambiguous.
fn default_flag(item: ItemSourceView<'_>, rule: &ChoiceSetRule) -> Option<String> {
    let ItemSourceView::FeatSource(feat) = item else {
        return None;
    };
    let slug = rule
        .slug
        .as_value()
        .or_else(|| feat.system.as_value()?.slug.as_value());
    let name;
    let slug = if let Some(value) = slug {
        value.as_str()
    } else {
        let raw = SourceNodeView::Item(item).name().value()?;
        if !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        {
            return None;
        }
        name = crate::source_record::foundry_slug(raw);
        name.as_str()
    };
    if !slug
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit())
    {
        return None;
    }
    let mut parts = slug.split('-');
    let mut result = parts.next()?.to_owned();
    for part in parts {
        let mut chars = part.chars();
        result.push(chars.next()?.to_ascii_uppercase());
        result.push_str(chars.as_str());
    }
    Some(result)
}

pub(super) fn unique_producer<'a>(
    rules: impl Iterator<Item = (usize, &'a RuleSource)>,
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let (index, choice) = item_producer(rules, item, flag)?;
    class_choices::pending_item_selection(choice).then_some((index, choice))
}

pub(super) fn item_producer<'a>(
    rules: impl Iterator<Item = (usize, &'a RuleSource)>,
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let mut matches = rules.filter_map(|(i, rule)| match rule {
        RuleSource::ChoiceSet(c)
            if match c.flag.as_value() {
                Some(f) if !f.is_empty() => f == flag,
                _ => default_flag(item, c).as_deref() == Some(flag),
            } =>
        {
            Some((i, c))
        }
        _ => None,
    });
    let (i, c) = matches.next()?;
    (matches.next().is_none()
        && class_choices::pending_selection(c)
        && c.spinoff.as_value().is_none_or(String::is_empty))
    .then_some((i, c))
}

fn unique_choice<'a>(
    rules: &'a [RuleSource],
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let (i, c) = unique_producer(rules.iter().enumerate(), item, flag)?;
    class_choices::pending_on_branch(c).then_some((i, c))
}

pub(super) fn binding_flag(expression: &str) -> Option<&str> {
    let key = super::outcomes::PromptRef::parse(expression)?;
    key.member.is_none().then_some(key.flag)
}

pub(super) fn producer(
    item: ItemSourceView<'_>,
    index: usize,
    expression: &str,
) -> Option<(usize, Vec<String>)> {
    let rules = class_choices::rules(item)?;
    let (producer, c) = unique_choice(&rules, item, binding_flag(expression)?)?;
    if producer >= index || !class_choices::pending_choice(c) {
        return None;
    }
    let entries = match c.choices.as_value()? {
        Choices::Array(entries) if !entries.is_empty() => entries,
        Choices::ChoiceSetConfig(config)
            if config.config.as_value().is_some_and(|c| c == "skills") =>
        {
            return Some((
                producer,
                STANDARD_SKILLS
                    .iter()
                    .map(|v| v.to_ascii_lowercase())
                    .collect(),
            ));
        }
        _ => return None,
    };
    let mut values = Vec::new();
    for entry in entries {
        let StringOrNumberOrObject::String(v) = entry.value.as_value()? else {
            return None;
        };
        if !literal(v) || values.contains(v) {
            return None;
        }
        values.push(v.clone());
    }
    Some((producer, values))
}

/// The declared output survives a failed receiver check. Only verified
/// bindings support conclusions about what the receiving rule will consume.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GrantSelection {
    pub output: GrantChoice,
    receiver_matches: bool,
    written: Option<bool>,
}

impl GrantSelection {
    pub(super) fn read_qualifier(&mut self, source: &SourceBackedRecord, uuid: &str, field: &str) {
        use super::access::qualification::{WrittenSelection, written_selection};
        let GrantChoice::Literal { flag, value } = &self.output else {
            return;
        };
        let Some(written) = written_selection(source, uuid, field) else {
            return;
        };
        self.written = Some(match written {
            WrittenSelection::Literal(expected) => {
                expected.eq_ignore_ascii_case(&value.replace(['-', '_'], " "))
            }
            WrittenSelection::ChosenLore if value == "lore" => {
                self.output = GrantChoice::ChosenLore { flag: flag.clone() };
                true
            }
            WrittenSelection::ChosenLore => false,
        });
    }

    pub fn has_caption(&self) -> bool {
        self.written.unwrap_or(
            self.receiver_matches || matches!(self.output, GrantChoice::KineticElement { .. }),
        )
    }
    fn verified(&self) -> bool {
        self.receiver_matches && self.written != Some(false)
    }
}

fn kinetic_element(
    item: ItemSourceView<'_>,
    index: usize,
    expression: &str,
    condition: Option<&ActivationCondition>,
) -> Option<usize> {
    let rules = class_choices::rules(item)?;
    let (producer, c) = unique_choice(&rules, item, binding_flag(expression)?)?;
    let RuleSource::GrantItem(grant) = rules.get(index)? else {
        return None;
    };
    (producer < index
        && matches!(c.choices.as_value(),Some(Choices::String(path)) if path=="flags.system.kineticist.elements")
        && matches!(condition,Some(ActivationCondition::Test(GuardTest::Choice{producer:parent,value,parent:None,..})) if *parent < producer && value=="expand")
        && c.predicate.as_value().is_some_and(|p| !p.is_empty() && Some(p)==grant.predicate.as_value()))
        .then_some(producer)
}

pub(super) fn selections(
    item: ItemSourceView<'_>,
    index: usize,
    entries: &[(String, StringOrNumber)],
    condition: Option<&ActivationCondition>,
) -> Vec<GrantSelection> {
    entries
        .iter()
        .map(|(key, value)| {
            let flag = key.clone();
            let output = match value {
                StringOrNumber::String(value) if literal(value) => GrantChoice::Literal {
                    flag,
                    value: value.clone(),
                },
                StringOrNumber::String(value) => {
                    if let Some((producer, values)) = producer(item, index, value) {
                        GrantChoice::FromChoice {
                            flag,
                            producer,
                            values,
                        }
                    } else if let Some(producer) = kinetic_element(item, index, value, condition) {
                        GrantChoice::KineticElement { flag, producer }
                    } else {
                        GrantChoice::Unresolved { flag }
                    }
                }
                _ => GrantChoice::Unresolved { flag },
            };
            GrantSelection {
                output,
                receiver_matches: false,
                written: None,
            }
        })
        .collect()
}

fn accepts(choices: &Choices, value: &str) -> bool {
    match choices {
        Choices::Array(options) => {
            let mut matching = options.iter().filter(|option| {
                matches!(option.value.as_value(), Some(StringOrNumberOrObject::String(key)) if key == value)
            });
            matching.next().is_some() && matching.next().is_none()
        }
        Choices::ChoiceSetConfig(config)
            if config.config.as_value().is_some_and(|c| c == "skills") =>
        {
            STANDARD_SKILLS
                .iter()
                .any(|skill| skill.eq_ignore_ascii_case(value))
        }
        _ => false,
    }
}

impl Declaration {
    /// The receiver can confirm a binding. It cannot change the declared output.
    pub fn check_receiver(&mut self, target: &ReceiptReceiver) {
        for selection in &mut self.choices {
            let (flag, values) = match &selection.output {
                GrantChoice::Literal { flag, value } => (flag, std::slice::from_ref(value)),
                GrantChoice::FromChoice { flag, values, .. } => (flag, values.as_slice()),
                _ => continue,
            };
            selection.receiver_matches = target
                .choices
                .get(flag)
                .is_some_and(|options| values.iter().all(|v| accepts(options, v)));
        }
    }

    /// Called only for the sole complementary item and rule at a resolved endpoint.
    /// A scheduled or altered item, conditional activation or ambiguous selection
    /// cannot establish that both declarations concern the same award.
    pub fn corroborates(&self, provider: &SourceBackedRecord, field: &str) -> bool {
        if !self.plain_award
            || self.allow_duplicate != Some(false)
            || self.rechecks() != Some(false)
            || self.condition.is_some()
            || self.choices.is_empty()
            || !self
                .choices
                .iter()
                .all(|s| s.verified() && matches!(s.output, GrantChoice::Literal { .. }))
        {
            return false;
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(provider.source()) else {
            return false;
        };

        let matches = |k: &str, level: Option<u64>| {
            field
                == format!(
                    "/system/items/{}/uuid",
                    k.replace('~', "~0").replace('/', "~1")
                )
                && level == Some(1)
        };
        match item {
            ItemSourceView::BackgroundSource(src) => src
                .system
                .as_value()
                .and_then(|s| s.items.as_value())
                .is_some_and(|m| {
                    m.entries
                        .iter()
                        .any(|(k, e)| matches(k, e.level.as_value().and_then(|n| n.as_u64())))
                }),
            ItemSourceView::AncestrySource(src) => src
                .system
                .as_value()
                .and_then(|s| s.items.as_value())
                .is_some_and(|m| {
                    m.entries
                        .iter()
                        .any(|(k, e)| matches(k, e.level.as_value().and_then(|n| n.as_u64())))
                }),
            _ => false,
        }
    }
}

use super::{
    AwardSkills, ProficiencyEvidence, ProficiencyLink, SubstitutionDecision,
    access::{
        ClassSchedule,
        qualification::{self, AuthoredBranch, AuthoredPrerequisiteRule},
    },
    declared_grant_condition,
    qualification::Activation,
};
use crate::source_content::SourceContentLocator;
use atlas_domain::{DeferredGrant, FeatSubstitution, RecordKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Receiver checks require the unique pending prompts and the title of a
/// destination, never its entire record after source collection.
pub struct ReceiptReceiver {
    name: String,
    character: bool,
    choices: BTreeMap<String, Choices>,
}

impl ReceiptReceiver {
    pub fn from_source(record: &SourceBackedRecord) -> Option<Self> {
        let node = SourceNodeView::from(record.source());
        if matches!(node, SourceNodeView::Macro(_)) {
            return None;
        }
        let mut choices = BTreeMap::new();
        let mut character = false;
        if let SourceNodeView::Item(item) = node {
            character = matches!(
                (record.key().pack().as_str(), item),
                (
                    "feats-srd" | "classfeatures" | "ancestryfeatures",
                    ItemSourceView::FeatSource(_)
                ) | ("actionspf2e", ItemSourceView::AbilitySource(_))
            );
            if item.rules().value().is_some_and(|rules| {
                rules
                    .iter()
                    .any(|rule| rule.key.as_value().is_some_and(|key| key == "ChoiceSet"))
            }) && let Some(rules) = class_choices::rules(item)
            {
                for rule in &rules {
                    let RuleSource::ChoiceSet(choice) = rule else {
                        continue;
                    };
                    let Some(flag) = choice
                        .flag
                        .as_value()
                        .filter(|f| !f.is_empty())
                        .cloned()
                        .or_else(|| default_flag(item, choice))
                    else {
                        continue;
                    };
                    if let Some((_, checked)) = unique_choice(&rules, item, &flag)
                        && class_choices::pending_choice(checked)
                        && let Some(options) = checked.choices.as_value()
                    {
                        choices.insert(flag, options.clone());
                    }
                }
            }
        }
        Some(Self {
            name: node.name().value().cloned().unwrap_or_default(),
            character,
            choices,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptLane {
    Scheduled,
    Fixed,
    Declared,
    Outcome,
}

impl ReceiptLane {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Fixed => "fixed",
            Self::Declared => "declared",
            Self::Outcome => "outcome",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptRole {
    Automatic,
    Conditional,
    Offer,
    DisplayOnly,
}

impl ReceiptRole {
    pub fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Automatic => Some("grants"),
            Self::Conditional => Some("conditional_grants"),
            Self::Offer => Some("offers"),
            Self::DisplayOnly => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedReceipt {
    pub target: RecordKey,
    pub field: String,
    pub occurrence: Option<String>,
    pub supporting: Vec<String>,
    pub level: Option<u8>,
    pub lane: ReceiptLane,
    pub role: ReceiptRole,
    pub terms: ReceiptTerms,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptTerms {
    pub declaration: Option<Declaration>,
    pub substitution: Option<FeatSubstitution>,
    pub exception: Option<(AuthoredPrerequisiteRule, SourceContentLocator)>,
    pub branch: Option<AuthoredBranch>,
    /// Only the unique authored explanation of this exact resolved destination.
    pub passage: Option<(SourceContentLocator, String)>,
    pub training: AwardSkills,
}

impl PreparedReceipt {
    pub(super) fn addressed_to(&self, provider: &RecordKey, target: &RecordKey) -> bool {
        self.target == *target
            && self.terms.exception.as_ref().is_none_or(|(_, locator)| {
                locator.record == *provider
                    && locator.owners.is_empty()
                    && locator.field == super::access::description()
                    && self
                        .terms
                        .declaration
                        .as_ref()
                        .and_then(|d| d.rule_index)
                        .is_some_and(|index| self.field == format!("/system/rules/{index}/uuid"))
            })
    }

    pub fn timing(&self) -> atlas_domain::OutcomeTiming {
        use atlas_domain::OutcomeTrigger;
        let trigger = if self.lane == ReceiptLane::Scheduled {
            OutcomeTrigger::Level
        } else if self
            .terms
            .declaration
            .as_ref()
            .is_some_and(|d| !d.activation.supported())
        {
            OutcomeTrigger::Unknown
        } else if self
            .terms
            .declaration
            .as_ref()
            .is_some_and(|d| d.rechecks() == Some(true))
        {
            OutcomeTrigger::Event
        } else {
            OutcomeTrigger::Acquisition
        };
        atlas_domain::OutcomeTiming {
            trigger,
            earliest_level: self.level,
        }
    }
    pub fn earlier(grant: &DeferredGrant) -> Self {
        Self {
            target: grant.target.clone(),
            field: grant.field.clone(),
            occurrence: None,
            supporting: Vec::new(),
            level: grant.timing.earliest_level,
            lane: ReceiptLane::Outcome,
            role: if grant.input.selector.is_some() {
                ReceiptRole::Offer
            } else {
                ReceiptRole::Conditional
            },
            terms: ReceiptTerms::default(),
        }
    }
}

fn character_provider(source: &SourceBackedRecord) -> bool {
    let SourceNodeView::Item(item) = SourceNodeView::from(source.source()) else {
        return false;
    };
    matches!(
        (source.key().pack().as_str(), item),
        (
            "feats-srd" | "classfeatures" | "ancestryfeatures",
            ItemSourceView::FeatSource(_)
        ) | ("backgrounds", ItemSourceView::BackgroundSource(_))
            | ("ancestries", ItemSourceView::AncestrySource(_))
            | ("heritages", ItemSourceView::HeritageSource(_))
    )
}

impl Declaration {
    pub(super) fn permits_proof(&self) -> bool {
        self.plain_award
            && self.activation.supported()
            && self.in_memory_only != Some(true)
            && self.rechecks().is_some()
            && self.choices.iter().all(GrantSelection::verified)
    }
}

fn declaration_role(grant: &Declaration) -> ReceiptRole {
    if !grant.permits_proof() {
        return ReceiptRole::DisplayOnly;
    }
    match grant.activation {
        Activation::Unconditional => ReceiptRole::Automatic,
        Activation::Conditional { .. } => ReceiptRole::Conditional,
        Activation::Indeterminate | Activation::Impossible => ReceiptRole::DisplayOnly,
    }
}

/// A literal UUID prompt followed by a direct consumer selects a record.
/// Each option must resolve through its own written reference in the admitted
/// source universe. A nearby skill prompt cannot stand in for that selector.
struct SelectedRecord<'a> {
    field: String,
    producer: usize,
    option: usize,
    target: &'a RecordKey,
    path: &'a str,
    value: &'a str,
}

fn selected_records<'a, 'receiver>(
    provider: &SourceBackedRecord,
    links: &'a [ProficiencyLink],
    receiver: impl Fn(&RecordKey) -> Option<&'receiver ReceiptReceiver>,
) -> Vec<SelectedRecord<'a>> {
    use atlas_foundry_model::SourcePresence;
    let SourceNodeView::Item(item) = SourceNodeView::from(provider.source()) else {
        return vec![];
    };
    if !character_provider(provider)
        || !item.rules().value().is_some_and(|rules| {
            rules
                .iter()
                .any(|rule| rule.key.as_value().is_some_and(|key| key == "GrantItem"))
        })
    {
        return vec![];
    }
    let Some(rules) = class_choices::rules(item) else {
        return vec![];
    };
    let mut selected = vec![];
    for (index, rule) in rules.iter().enumerate() {
        let RuleSource::GrantItem(consumer) = rule else {
            continue;
        };
        let Some(flag) = consumer.uuid.as_value().and_then(|uuid| binding_flag(uuid)) else {
            continue;
        };
        let Some((producer, choice)) = unique_choice(&rules, item, flag) else {
            continue;
        };
        if producer >= index
            || !class_choices::pending_choice(choice)
            || !choice.additional_fields.fields().is_empty()
        {
            continue;
        }
        let Some(Choices::Array(options)) = choice.choices.as_value() else {
            continue;
        };
        let field = format!("/system/rules/{index}/uuid");
        if !declared_grant_condition(provider, &field)
            .is_some_and(|grant| declaration_role(&grant) == ReceiptRole::Automatic)
        {
            continue;
        }
        let mut seen = std::collections::BTreeSet::new();
        let values = options
            .iter()
            .enumerate()
            .map(|(option, entry)| {
                if !matches!(entry.predicate, SourcePresence::Missing)
                    || !entry.additional_fields.fields().is_empty()
                {
                    return None;
                }
                let StringOrNumberOrObject::String(uuid) = entry.value.as_value()? else {
                    return None;
                };
                let mut matches = links
                    .iter()
                    .filter(|link| link.occurrence.is_some() && &link.authored == uuid);
                let reference = matches.next()?;
                let target = reference.target.as_ref()?;
                if matches.next().is_some()
                    || !receiver(target)?.character
                    || target == provider.key()
                    || !seen.insert(target)
                {
                    return None;
                }
                Some(SelectedRecord {
                    field: field.clone(),
                    producer,
                    option,
                    target,
                    path: reference.occurrence.as_deref()?,
                    value: &reference.authored,
                })
            })
            .collect::<Option<Vec<_>>>();
        if let Some(values) = values {
            selected.extend(values);
        }
    }
    selected
}

/// Collect addressed awards only after reference resolution and review of
/// replacements. A failed replacement still reserves its automation.
pub fn prepare_receipts<'a>(
    provider: &SourceBackedRecord,
    links: &[ProficiencyLink],
    substitutions: &SubstitutionDecision,
    provider_level: Option<u8>,
    proficiency: &ProficiencyEvidence,
    schedule: Option<&ClassSchedule>,
    receiver: impl Fn(&RecordKey) -> Option<&'a ReceiptReceiver>,
) -> Vec<PreparedReceipt> {
    if matches!(
        SourceNodeView::from(provider.source()),
        SourceNodeView::Macro(_)
    ) {
        return Vec::new();
    }
    let mut results = Vec::new();
    let character = character_provider(provider);
    let mut add = |target: &RecordKey,
                   field: &str,
                   occurrence: Option<String>,
                   authored: &str,
                   pair: Option<&super::CheckedSubstitution>,
                   choice: Option<ActivationCondition>,
                   direct: bool| {
        let Some(recipient) = receiver(target) else {
            return;
        };
        if provider.key() == target {
            return;
        }
        let mut declaration = declared_grant_condition(provider, field);
        if let Some(grant) = &mut declaration {
            grant.check_receiver(recipient);
            if choice.is_some() {
                grant.condition = choice;
                grant.activation = Activation::prepare(grant.condition.as_ref());
            }
            grant.activation.restrict_to_provider(provider_level);
        }
        let mut terms = ReceiptTerms::default();
        let slot = schedule
            .into_iter()
            .flat_map(|s| &s.slots)
            .find(|slot| slot.field == field && &slot.target == target);
        let (lane, role, level) = if let Some(award) = pair {
            terms.substitution = Some(award.pair.clone());
            if &award.pair.replacement == target
                && let Some(skill) = &award.training
            {
                terms.training.fixed.push(skill.clone());
            }
            (
                ReceiptLane::Declared,
                ReceiptRole::Conditional,
                provider_level,
            )
        } else if let Some(slot) = slot {
            (ReceiptLane::Scheduled, ReceiptRole::Automatic, slot.level)
        } else {
            let fixed = provider.key().pack().as_str() == "feats-srd"
                && super::access::grants_fixed_feat(provider, field, authored);
            let role = declaration
                .as_ref()
                .filter(|_| fixed || (character && recipient.character))
                .map(declaration_role)
                .unwrap_or(ReceiptRole::DisplayOnly);
            let role = if direct && role == ReceiptRole::Conditional {
                ReceiptRole::Offer
            } else {
                role
            };
            let level = declaration
                .as_ref()
                .filter(|g| character && g.permits_proof())
                .and_then(|g| g.activation.opportunity(provider_level));
            (
                if fixed && role == ReceiptRole::Automatic {
                    ReceiptLane::Fixed
                } else {
                    ReceiptLane::Declared
                },
                role,
                level,
            )
        };
        if let Some(grant) = &declaration {
            if pair.is_none() && grant.rule_index.is_some() {
                terms.exception = qualification::grant_rule(
                    provider,
                    target,
                    &recipient.name,
                    field,
                    grant.condition.as_ref(),
                );
            }
            if pair.is_none() && character && target.pack().as_str() == "feats-srd" {
                terms.training = super::subjects::coaward_training(
                    provider,
                    grant,
                    field,
                    target,
                    &recipient.name,
                    proficiency,
                    level,
                );
            }
            if let Some(expr) = &grant.condition {
                if let ActivationCondition::Test(GuardTest::Unsupported { reason }) = expr {
                    terms.branch =
                        qualification::authored_branch(provider, reason, &recipient.name);
                }
                let mut passages = links.iter().filter(|link| {
                    link.target.as_ref() == Some(target) && link.occurrence.is_some()
                });
                if let (Some(link), None) = (passages.next(), passages.next())
                    && let Some(path) = &link.occurrence
                {
                    terms.passage = Some((
                        SourceContentLocator {
                            record: provider.key().clone(),
                            owners: vec![],
                            field: link.field.clone(),
                        },
                        path.clone(),
                    ));
                }
            }
        }
        terms.declaration = declaration;
        results.push(PreparedReceipt {
            target: target.clone(),
            field: field.to_owned(),
            occurrence,
            supporting: vec![],
            lane,
            role,
            level,
            terms,
        });
    };
    for (index, link) in links.iter().enumerate() {
        let Some(target) = link.target.as_ref() else {
            continue;
        };
        let pair = substitutions
            .admitted
            .as_ref()
            .and_then(|(original, replacement, award)| {
                (index == *original || index == *replacement).then_some(award)
            });
        if pair.is_none() && (substitutions.reserved.contains(&index) || link.occurrence.is_some())
        {
            continue;
        }
        add(
            target,
            &link.field,
            link.occurrence.clone(),
            &link.authored,
            pair,
            None,
            false,
        );
    }
    for pick in &proficiency.paired_awards {
        add(
            &pick.target,
            &pick.field,
            pick.occurrence.clone(),
            "",
            None,
            Some(ActivationCondition::Test(GuardTest::Choice {
                producer: pick.producer,
                option: pick.option,
                value: pick.value.clone(),
                label_token: Some(pick.value.clone()),
                label: None,
                parent: None,
            })),
            false,
        );
    }
    for pick in selected_records(provider, links, &receiver) {
        let label = receiver(pick.target)
            .map(|recipient| recipient.name.clone())
            .filter(|name| !name.is_empty());
        add(
            pick.target,
            &pick.field,
            Some(pick.path.into()),
            "",
            None,
            Some(ActivationCondition::Test(GuardTest::Choice {
                producer: pick.producer,
                option: pick.option,
                value: pick.value.into(),
                label_token: None,
                label,
                parent: None,
            })),
            true,
        );
    }
    // Two independent awards must survive even if their recipients agree.
    let mut endpoints = BTreeMap::<RecordKey, Vec<usize>>::new();
    for (i, receipt) in results.iter().enumerate() {
        endpoints.entry(receipt.target.clone()).or_default().push(i);
    }
    let mut merged = std::collections::BTreeSet::new();
    for indices in endpoints.values() {
        let [a, b] = indices.as_slice() else { continue };
        for (rule, item) in [(*a, *b), (*b, *a)] {
            if results[rule]
                .terms
                .declaration
                .as_ref()
                .is_some_and(|grant| grant.corroborates(provider, &results[item].field))
            {
                let field = results[item].field.clone();
                results[rule].supporting.push(field);
                merged.insert(item);
                break;
            }
        }
    }
    results
        .into_iter()
        .enumerate()
        .filter_map(|(i, receipt)| (!merged.contains(&i)).then_some(receipt))
        .collect()
}

#[cfg(test)]
mod tests;
