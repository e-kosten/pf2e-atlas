//! Keep what the grant specifies separate from the evidence for applying it.
use super::{Declaration, RuleInputs, STANDARD_SKILLS};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::GuardTest;
use atlas_domain::{ActivationCondition, GrantChoice};
use atlas_foundry_model::{
    RuleSource,
    generated::{
        SourceFromSchemaChoiceSetSchemaChoices as Choices, StringOrNumber, StringOrNumberOrObject,
    },
};

fn literal(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub(super) fn binding_flag(expression: &str) -> Option<&str> {
    let key = super::outcomes::PromptRef::parse(expression)?;
    key.member.is_none().then_some(key.flag)
}

pub(super) fn producer(
    rules: &RuleInputs<'_>,
    index: usize,
    expression: &str,
) -> Option<(usize, Vec<String>)> {
    let (producer, c) = rules.pending(binding_flag(expression)?)?;
    if producer >= index || !c.additional_fields.fields().is_empty() {
        return None;
    }
    let entries = rules.literal_options(producer)?;
    if entries.is_empty() {
        return None;
    }
    let mut values = Vec::new();
    for entry in entries {
        let v = &entry.as_ref()?.value;
        if !literal(v) || values.contains(v) {
            return None;
        }
        values.push(v.clone());
    }
    Some((producer, values))
}

/// The declared output survives a failed receiver check. Only verified
/// bindings support conclusions about what the receiving rule will consume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GrantSelection {
    pub output: GrantChoice,
    receiver_matches: bool,
    written: Option<bool>,
}

impl GrantSelection {
    pub(super) fn read_qualifier(&mut self, rules: &RuleInputs<'_>, uuid: &str, field: &str) {
        use super::access::qualification::{WrittenSelection, written_selection};
        let GrantChoice::Literal { flag, value } = &self.output else {
            return;
        };
        let Some(written) = written_selection(rules, uuid, field) else {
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

    pub(super) fn has_caption(&self) -> bool {
        self.written.unwrap_or(
            self.receiver_matches || matches!(self.output, GrantChoice::KineticElement { .. }),
        )
    }
    fn verified(&self) -> bool {
        self.receiver_matches && self.written != Some(false)
    }
}

fn kinetic_element(
    rules: &RuleInputs<'_>,
    index: usize,
    expression: &str,
    condition: Option<&ActivationCondition>,
) -> Option<usize> {
    let (producer, c) = rules.prompt(binding_flag(expression)?)?;
    if !class_choices::pending_on_branch(c) {
        return None;
    }
    let RuleSource::GrantItem(grant) = rules.slots.get(index)?.as_ref()? else {
        return None;
    };
    (producer < index
        && matches!(c.choices.as_value(),Some(Choices::String(path)) if path=="flags.system.kineticist.elements")
        && matches!(condition,Some(ActivationCondition::Test(GuardTest::Choice{producer:parent,value,parent:None,..})) if *parent < producer && value=="expand")
        && c.predicate.as_value().is_some_and(|p| !p.is_empty() && Some(p)==grant.predicate.as_value()))
        .then_some(producer)
}

pub(super) fn selections(
    rules: &RuleInputs<'_>,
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
                    if let Some((producer, values)) = producer(rules, index, value) {
                        GrantChoice::FromChoice {
                            flag,
                            producer,
                            values,
                        }
                    } else if let Some(producer) = kinetic_element(rules, index, value, condition) {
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
}

impl Award {
    /// Called only for the sole complementary item and rule at a resolved endpoint.
    /// A scheduled or altered item, conditional activation or ambiguous selection
    /// cannot establish that both declarations concern the same award.
    fn corroborates(&self, provider: &SourceBackedRecord, field: &str) -> bool {
        let Some(d) = &self.receipt.declaration else {
            return false;
        };
        if !self.proof.declaration.as_ref().is_some_and(|p| p.verified)
            || d.allow_duplicate != Some(false)
            || d.evaluation != atlas_domain::ProgressionGrantTriggerTiming::OnGrant
            || self.condition.is_some()
            || d.choices.is_empty()
            || !d
                .choices
                .iter()
                .all(|s| matches!(s, GrantChoice::Literal { .. }))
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
use atlas_domain::{
    AwardDeclaration, OutcomeTiming, OutcomeTrigger, Receipt, ReceiptLane, ReceiptRole, RecordKey,
};
mod parts;
pub(super) mod spells;
pub use parts::{GrantPart, attach_receipts};
use serde::{Deserialize, Serialize};
pub(super) use spells::spell_award;
use std::collections::BTreeMap;

/// Keep only destination identity, spell facts and pending prompts after collection.
pub struct ReceiptReceiver {
    name: String,
    character: bool,
    spell: Option<spells::SpellTarget>,
    choices: BTreeMap<String, Choices>,
}

impl ReceiptReceiver {
    pub fn permits_spell(
        &self,
        benefit: atlas_domain::SpellBenefit,
        written_name: Option<&str>,
    ) -> bool {
        written_name.is_none_or(|name| self.name.eq_ignore_ascii_case(name))
            && self.spell.as_ref().is_some_and(|s| s.permits(benefit))
    }
    pub fn from_source(rules: &RuleInputs<'_>) -> Option<Self> {
        let record = rules.record;
        let node = SourceNodeView::from(record.source());
        if matches!(node, SourceNodeView::Macro(_)) {
            return None;
        }
        let mut choices = BTreeMap::new();
        let mut character = false;
        let spell = spells::SpellTarget::read(record);
        if let SourceNodeView::Item(item) = node {
            character = matches!(
                (record.key().pack().as_str(), item),
                (
                    "feats-srd" | "classfeatures" | "ancestryfeatures",
                    ItemSourceView::FeatSource(_)
                ) | ("actionspf2e", ItemSourceView::AbilitySource(_))
            );
            for flag in rules.flags() {
                if let Some((_, checked)) = rules.pending(flag)
                    && let Some(options) = checked.choices.as_value()
                {
                    choices.insert(flag.clone(), options.clone());
                }
            }
        }
        Some(Self {
            name: node.name().value().cloned().unwrap_or_default(),
            character,
            spell,
            choices,
        })
    }
}

/// A selected record effect with its own step context and private proof.
/// Only the grant and its sparse proof are persisted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Award {
    pub prompts: Vec<atlas_domain::Prompt>,
    pub receipt: Receipt,
    pub timing: OutcomeTiming,
    pub condition: Option<ActivationCondition>,
    pub proof: ReceiptEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationProof {
    pub rule_index: Option<usize>,
    pub activation: Activation,
    pub verified: bool,
    pub captions: Vec<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptEvidence {
    /// Recovered from the owning grant at read time, never serialized per member.
    #[serde(skip)]
    pub spell_option: Option<(usize, usize, u8, bool)>,
    /// A separate grant alongside a named choice for the same operation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alongside_choice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_selection: Option<atlas_domain::SpellSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_tradition: Option<atlas_domain::SpellTradition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_terms: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) spell: Option<spells::SpellProof>,
    pub declaration: Option<DeclarationProof>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supporting: Vec<String>,
    pub exception: Option<(AuthoredPrerequisiteRule, SourceContentLocator)>,
    pub branch: Option<AuthoredBranch>,
    /// Only the unique authored explanation of this exact resolved destination.
    pub passage: Option<(SourceContentLocator, String)>,
    pub training: AwardSkills,
}

impl ReceiptEvidence {
    pub(super) fn for_feat(
        rules: &RuleInputs<'_>,
        grant: &Declaration,
        field: &str,
        target: &RecordKey,
        name: &str,
        training: Option<&ProficiencyEvidence>,
        received: Option<u8>,
    ) -> Self {
        let unique = qualification::unique_declaration(rules, Some(target), name, field);
        let passage = if unique && !name.is_empty() {
            rules.declaration_text()
        } else {
            None
        };
        let condition = grant.condition.as_ref();
        let exception =
            passage
                .filter(|_| grant.rule_index.is_some())
                .and_then(|(locator, html)| {
                    qualification::grant_rule(html, name, condition)
                        .map(|rule| (rule, locator.clone()))
                });
        let training = training
            .map(|evidence| {
                let written = passage.and_then(|(locator, html)| {
                    qualification::training_at_grant(html, locator.clone(), name, condition)
                });
                super::subjects::coaward_training(
                    rules.record,
                    grant,
                    target,
                    unique,
                    written,
                    evidence,
                    received,
                )
            })
            .unwrap_or_default();
        Self {
            exception,
            training,
            ..Self::default()
        }
    }
}

impl Award {
    pub(super) fn addressed_to(&self, provider: &RecordKey, target: &RecordKey) -> bool {
        self.receipt.target == *target
            && self
                .proof
                .spell
                .as_ref()
                .is_none_or(|proof| proof.owner == *provider)
            && self.proof.exception.as_ref().is_none_or(|(_, locator)| {
                locator.record == *provider
                    && locator.owners.is_empty()
                    && locator.field == super::access::description()
                    && self
                        .proof
                        .declaration
                        .as_ref()
                        .and_then(|d| d.rule_index)
                        .is_some_and(|index| {
                            self.receipt.field == format!("/system/rules/{index}/uuid")
                        })
            })
    }

    fn timing(
        lane: ReceiptLane,
        level: Option<u8>,
        declaration: Option<&Declaration>,
    ) -> OutcomeTiming {
        let trigger = if lane == ReceiptLane::Scheduled {
            OutcomeTrigger::Level
        } else {
            use atlas_domain::ProgressionGrantTriggerTiming as Evaluation;
            match declaration {
                Some(d) if !d.activation.supported() || d.evaluation == Evaluation::Unresolved => {
                    OutcomeTrigger::Unknown
                }
                Some(d) if d.evaluation == Evaluation::Rechecked => OutcomeTrigger::Event,
                _ => OutcomeTrigger::Acquisition,
            }
        };
        OutcomeTiming {
            trigger,
            earliest_level: level,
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
            && self.evaluation != atlas_domain::ProgressionGrantTriggerTiming::Unresolved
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
    declaration: Declaration,
    field: String,
    producer: usize,
    option: usize,
    target: &'a RecordKey,
    path: &'a str,
    value: &'a str,
}

fn selected_records<'a, 'receiver>(
    rules: &RuleInputs<'_>,
    links: &'a [ProficiencyLink],
    receiver: impl Fn(&RecordKey) -> Option<&'receiver ReceiptReceiver>,
) -> Vec<SelectedRecord<'a>> {
    use atlas_foundry_model::SourcePresence;
    let provider = rules.record;
    if !character_provider(provider) {
        return vec![];
    }
    let mut selected = vec![];
    for (index, rule) in rules.indexed() {
        let RuleSource::GrantItem(consumer) = rule else {
            continue;
        };
        let Some(flag) = consumer.uuid.as_value().and_then(|uuid| binding_flag(uuid)) else {
            continue;
        };
        let Some((producer, choice)) = rules.pending(flag) else {
            continue;
        };
        if producer >= index || !choice.additional_fields.fields().is_empty() {
            continue;
        }
        let Some(Choices::Array(options)) = choice.choices.as_value() else {
            continue;
        };
        let field = format!("/system/rules/{index}/uuid");
        let Some(declaration) = declared_grant_condition(rules, &field)
            .filter(|grant| declaration_role(grant) == ReceiptRole::Automatic)
        else {
            continue;
        };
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
                    declaration: declaration.clone(),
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
    rules: &RuleInputs<'_>,
    links: &[ProficiencyLink],
    substitutions: &SubstitutionDecision,
    provider_level: Option<u8>,
    proficiency: &ProficiencyEvidence,
    schedule: Option<&ClassSchedule>,
    receiver: impl Fn(&RecordKey) -> Option<&'a ReceiptReceiver>,
) -> Vec<Award> {
    let provider = rules.record;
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
                   direct: Option<Declaration>| {
        let Some(recipient) = receiver(target) else {
            return;
        };
        if provider.key() == target {
            return;
        }
        let offer = direct.is_some();
        let mut declaration = direct.or_else(|| declared_grant_condition(rules, field));
        if let Some(grant) = &mut declaration {
            grant.check_receiver(recipient);
            if choice.is_some() {
                grant.condition = choice;
                grant.activation = Activation::prepare(grant.condition.as_ref());
            }
            grant.activation.restrict_to_provider(provider_level);
        }
        let mut terms = ReceiptEvidence::default();
        let slot = schedule
            .into_iter()
            .flat_map(|s| &s.slots)
            .find(|slot| slot.field == field && &slot.target == target);
        let (lane, role, level) = if let Some(award) = pair {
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
                && super::access::grants_fixed_feat(rules, field, authored);
            let role = declaration
                .as_ref()
                .filter(|_| fixed || (character && recipient.character))
                .map(declaration_role)
                .unwrap_or(ReceiptRole::DisplayOnly);
            let role = if offer && role == ReceiptRole::Conditional {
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
            if pair.is_none() && target.pack().as_str() == "feats-srd" {
                terms = ReceiptEvidence::for_feat(
                    rules,
                    grant,
                    field,
                    target,
                    &recipient.name,
                    character.then_some(proficiency),
                    level,
                );
            }
            if let Some(expr) = &grant.condition {
                if let ActivationCondition::Test(GuardTest::Unsupported { reason }) = expr {
                    terms.branch = qualification::authored_branch(rules, reason, &recipient.name);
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
        let timing = Award::timing(lane, level, declaration.as_ref());
        let mut condition = None;
        let declaration = declaration.map(|d| {
            let verified = d.permits_proof();
            condition = d.condition;
            terms.declaration = Some(DeclarationProof {
                rule_index: d.rule_index,
                activation: d.activation,
                verified,
                captions: d.choices.iter().map(GrantSelection::has_caption).collect(),
            });
            AwardDeclaration {
                allow_duplicate: d.allow_duplicate,
                choices: d.choices.into_iter().map(|item| item.output).collect(),
                evaluation: d.evaluation,
                in_memory_only: d.in_memory_only,
                reevaluate_on_update: d.reevaluate_on_update,
            }
        });
        results.push(Award {
            prompts: vec![],
            receipt: Receipt {
                target: target.clone(),
                field: field.to_owned(),
                occurrence,
                lane,
                role,
                declaration,
                spell: None,
                contributor: None,
                substitution: pair.map(|p| p.pair.clone()),
            },
            timing,
            condition,
            proof: terms,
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
            None,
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
            None,
        );
    }
    for pick in selected_records(rules, links, &receiver) {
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
            Some(pick.declaration),
        );
    }
    spells::written(provider, links, &mut results, |key, benefit| {
        receiver(key)
            .and_then(|r| r.spell.as_ref())
            .is_some_and(|spell| spell.permits(benefit))
    });
    // Two independent awards must survive even if their recipients agree.
    let mut endpoints = BTreeMap::<RecordKey, Vec<usize>>::new();
    for (i, receipt) in results.iter().enumerate() {
        endpoints
            .entry(receipt.receipt.target.clone())
            .or_default()
            .push(i);
    }
    let mut merged = std::collections::BTreeSet::new();
    for indices in endpoints.values() {
        let [a, b] = indices.as_slice() else { continue };
        for (rule, item) in [(*a, *b), (*b, *a)] {
            if results[rule].corroborates(provider, &results[item].receipt.field) {
                let field = results[item].receipt.field.clone();
                results[rule].proof.supporting.push(field);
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
pub(super) mod tests;
