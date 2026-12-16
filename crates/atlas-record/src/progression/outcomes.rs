//! Possible proficiency floors for discovery. Qualification at grant time must still
//! establish a fact under every admissible selection (see skill_grants_at_award).
mod choices;
mod conditions;
mod lore;
mod proficiencies;
mod reviewed;
mod tome;

use super::{
    ProficiencyRank, ProficiencySubject, STANDARD_SKILLS, awards,
    subjects::{initial_training, named_skill, numeric_rank, supported_upgrade},
};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{ActorSave, GrantComparison, GrantExpression};
use atlas_foundry_model::{
    RuleSource, SourceContext, SourcePresence, SourceValue,
    generated::{
        ActiveEffectLikeRule, ChoiceSetConfig, ChoiceSetRule, JSONValue, PredicateInput,
        PredicateStatement as Statement, SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaChoiceSetSchemaChoicesAlternative1EntryPickableThing as Entry,
        SourceFromSchemaRollOptionSchemaSuboptions as Suboptions,
        SourceFromSchemaRollOptionSchemaToggleable as Toggle, StringOrNumberOrObject as Value,
    },
};

pub use atlas_domain::{OutcomeCondition, OutcomeDuration, OutcomeSelection, ProficiencyOutcome};

struct Context<'a> {
    record: &'a SourceBackedRecord,
    item: ItemSourceView<'a>,
    rules: &'a [Option<RuleSource>],
}

impl Context<'_> {
    fn description(&self) -> Option<&str> {
        self.record
            .authored_content_at(&crate::source_content::SourceContentLocator {
                record: self.record.key().clone(),
                owners: vec![],
                field: "/system/description/value".into(),
            })
            .value()
    }

    fn upgrade(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        activation: Option<OutcomeCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let path = rule.path.as_value()?;
        let value = rule.value.as_value()?;
        let field = format!("/system/rules/{index}");

        let Some(binding) = path
            .strip_prefix("system.skills.")
            .and_then(|path| path.strip_suffix(".rank"))
        else {
            return self.selected_path(index, path, value, &field, activation);
        };

        if let Some(subject) = named_skill(binding) {
            if let JSONValue::String(expr) = value
                && let Some(flag) = awards::binding_flag(expr)
                    .or_else(|| expr.strip_prefix("@item.flags.system.rulesSelections."))
            {
                return self.automatic(index, flag, &field, subject, activation);
            }
            let mut outcomes = Vec::new();
            for (level, rank) in stages(value)? {
                let mut row = ProficiencyOutcome::fixed(field.clone(), subject.clone(), rank);
                row.level = level;
                row.activation = activation.clone();
                if let Some(OutcomeCondition::Grant(GrantExpression::Choice {
                    producer,
                    option,
                    ..
                })) = &activation
                {
                    let RuleSource::ChoiceSet(prompt) = self.rules.get(*producer)?.as_ref()? else {
                        return None;
                    };
                    if *producer >= index || !class_choices::pending_on_branch(prompt) {
                        return None;
                    }
                    let Choices::Array(entries) = prompt.choices.as_value()? else {
                        return None;
                    };
                    self.bind(&mut row, *producer, *option, prompt, entries.get(*option)?)?;
                } else if activation.is_some() {
                    row.selection = OutcomeSelection::Automatic;
                }
                outcomes.push(row);
            }
            Some(outcomes)
        } else {
            self.selected_skill(index, binding, value, &field, activation)
        }
    }
}

/// Exact, monotone schedules only. Expressions are never executed.
fn stages(value: &JSONValue) -> Option<Vec<(Option<u8>, ProficiencyRank)>> {
    use ProficiencyRank::*;
    let stages = match value {
        JSONValue::Number(n) => vec![(None, numeric_rank(n.as_u64())?)],
        JSONValue::String(text) => match text.as_str() {
            "ternary(gte(@actor.level,17),3,2)" => vec![(None, Expert), (Some(17), Master)],
            "ternary(gte(@actor.level,5),2,1)" => vec![(None, Trained), (Some(5), Expert)],
            "ternary(gte(@actor.level,3),2,1)" => vec![(None, Trained), (Some(3), Expert)],
            "ternary(gte(@actor.level,15),4,ternary(gte(@actor.level,7),3,2))" => {
                vec![(None, Expert), (Some(7), Master), (Some(15), Legendary)]
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(stages)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProficiencyIssue {
    Conflict,
    MissingSelection,
    UnboundTarget,
    UnsupportedCondition,
    UnsupportedEffect,
    MissingWitness,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyDiagnostic {
    pub field: String,
    pub reason: ProficiencyIssue,
}

/// A source choice whose identity is not the skill it awards. Captions
/// are resolved when reading the page, never used to match an outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProficiencyChoice {
    OptionLabel {
        token: String,
        tradition: Option<String>,
    },
    FirstSkill,
    SecondSkill,
}

#[derive(Default, Debug)]
pub struct ProficiencyEvidence {
    pub choices: std::collections::BTreeMap<usize, ProficiencyChoice>,
    pub outcomes: Vec<ProficiencyOutcome>,
    pub diagnostics: Vec<ProficiencyDiagnostic>,
}

pub fn proficiency_outcomes(record: &SourceBackedRecord) -> Vec<ProficiencyOutcome> {
    proficiency_evidence(record).outcomes
}

pub fn proficiency_evidence(record: &SourceBackedRecord) -> ProficiencyEvidence {
    let mut evidence = ProficiencyEvidence::default();
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return evidence;
    };
    if !matches!(
        item,
        ItemSourceView::FeatSource(_)
            | ItemSourceView::HeritageSource(_)
            | ItemSourceView::AncestrySource(_)
            | ItemSourceView::BackgroundSource(_)
            | ItemSourceView::ClassSource(_)
    ) {
        return evidence;
    }
    let rules = item
        .rules()
        .value()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, rule)| {
            if !matches!(
                rule.key.as_value().map(String::as_str),
                Some("ActiveEffectLike" | "ChoiceSet" | "RollOption")
            ) {
                return None;
            }
            rule.interpret(SourceContext::new(
                record.key().to_string(),
                "proficiency evidence",
                format!("$.system.rules[{index}]"),
            ))
            .ok()
        })
        .collect::<Vec<_>>();
    let context = Context {
        record,
        item,
        rules: &rules,
    };
    for (index, rule) in rules.iter().enumerate() {
        let Some(RuleSource::ActiveEffectLike(effect)) = rule else {
            continue;
        };
        let Some(path) = effect.path.as_value() else {
            continue;
        };
        if !path.starts_with("system.skills.") && awards::binding_flag(path).is_none() {
            continue;
        }
        match context.rows(index, effect, path) {
            Ok(rows) => evidence.outcomes.extend(rows),
            Err(reason) if path.starts_with("system.skills.") => {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: format!("/system/rules/{index}"),
                    reason,
                })
            }
            Err(_) => {}
        }
    }
    proficiencies::append_rules(&context, &mut evidence);
    let results = &mut evidence.outcomes;
    proficiencies::append(item, results);
    let mut initial = vec![];
    initial_training(item, &mut initial);
    results.extend(
        initial
            .into_iter()
            .map(|g| ProficiencyOutcome::fixed(g.field, g.subject, g.rank)),
    );
    context.written(&mut evidence);
    context.written_lore(&mut evidence);
    for (ordinal, row) in evidence.outcomes.iter_mut().enumerate() {
        if let Some(choice) = context.choice(row) {
            evidence.choices.insert(ordinal, choice);
        }
        if let Some(condition) = &row.activation {
            row.level = row.level.max(required_level(condition));
        }
    }
    evidence
}

/// Project only thresholds required by every route through a conjunction.
/// The complete condition remains attached to the outcome for explanation.
fn required_level(condition: &OutcomeCondition) -> Option<u8> {
    match condition {
        OutcomeCondition::Grant(GrantExpression::Level { comparison, level }) => match comparison {
            GrantComparison::AtLeast | GrantComparison::Exact => Some(*level),
            GrantComparison::Above => level.checked_add(1),
            _ => None,
        },
        OutcomeCondition::All(terms) => terms.iter().filter_map(required_level).max(),
        _ => None,
    }
}

fn member<'a>(object: &'a atlas_foundry_model::SourceObject, key: &str) -> Option<&'a SourceValue> {
    let mut matched = object.fields().iter().filter(|(name, _)| name == key);
    let (_, value) = matched.next()?;
    matched.next().is_none().then_some(value)
}

impl Context<'_> {
    fn rows(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
    ) -> Result<Vec<ProficiencyOutcome>, ProficiencyIssue> {
        use ProficiencyIssue::*;
        if !matches!(rule.test_domains, SourcePresence::Missing)
            || !rule.additional_fields.fields().is_empty()
        {
            return Err(UnsupportedCondition);
        }
        if super::subjects::disputed_training(self.record, path) {
            return Err(Conflict);
        }
        if path.starts_with("system.skills.") && !path.ends_with(".rank") {
            return self.lore(index, rule).ok_or(UnboundTarget);
        }
        if let Some(rows) = self.reviewed(index, rule, path) {
            return rows;
        }
        if !supported_upgrade(rule) {
            return Err(UnsupportedEffect);
        }
        let activation = self
            .condition(&rule.predicate, None)
            .ok_or(UnsupportedCondition)?;
        let rows = self.upgrade(index, rule, activation).ok_or_else(|| {
            if path.contains("{item|") {
                MissingSelection
            } else if path.contains('{') {
                UnboundTarget
            } else {
                UnsupportedEffect
            }
        })?;
        if rows.is_empty() {
            return Err(MissingSelection);
        }
        Ok(rows)
    }
}
