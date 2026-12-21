//! Possible proficiency floors for discovery. Qualification at grant time must still
//! establish a fact under every admissible selection.
use atlas_domain::GuardTest;
#[cfg(test)]
mod audit;
pub(super) mod background;
mod catalog;
pub use catalog::symbolic_providers;
mod choices;
mod paired;
pub use paired::PairedAward;
pub(crate) use reviewed::evidence::{PromptRef, prompt_flag};
mod conditions;
pub(super) mod creation;
pub use creation::{
    CreationInput, CreationProjection, CreationSupplement, StartingGroup, StartingOption,
};
mod defense;
mod grants;
pub(super) use grants::{Decisions, Picks};
mod increases;
pub(super) mod lore;
mod proficiencies;
mod reviewed;
pub(super) use reviewed::{CATALOG, evidence::admission};

pub(super) mod clauses;
mod scheduled_picks;
mod support;
pub(super) mod temporary;
#[cfg(test)]
mod training_tests;
pub use support::{ProficiencySupport, restricted_lore};

use super::{
    ProficiencyRank, ProficiencySubject, RuleInputs, STANDARD_SKILLS, awards,
    subjects::{initial_training, named_skill, numeric_rank, supported_upgrade},
};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{ActorSave, GrantComparison};
use atlas_foundry_model::{
    RuleSource, SourcePresence, SourceValue,
    generated::{
        ActiveEffectLikeRule, ChoiceSetConfig, ChoiceSetRule, JSONValue, PredicateInput,
        PredicateStatement as Statement, SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaChoiceSetSchemaChoicesAlternative1EntryPickableThing as Entry,
        SourceFromSchemaRollOptionSchemaSuboptions as Suboptions,
        SourceFromSchemaRollOptionSchemaToggleable as Toggle, StringOrNumberOrObject as Value,
    },
};

pub use atlas_domain::{
    ActivationCondition, OutcomeDuration, OutcomeSelection, ProficiencyOutcome,
};

/// Source evidence before a decision owns a slot and step. Only the effect
/// itself becomes a rank payload when the grant is admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PendingRank {
    pub(super) effect: ProficiencyOutcome,
    pub(super) members: Vec<atlas_domain::SkillBinding>,
    pub(super) availability: Option<ActivationCondition>,
    pub(super) activation: Option<ActivationCondition>,
    pub(super) optional_choice: bool,
}

impl PendingRank {
    pub(super) fn fixed(field: String, subject: ProficiencySubject, rank: ProficiencyRank) -> Self {
        Self {
            effect: ProficiencyOutcome::fixed(field, subject, rank),
            members: vec![],
            availability: None,
            activation: None,
            optional_choice: false,
        }
    }
}

struct Context<'a> {
    record: &'a SourceBackedRecord,
    item: ItemSourceView<'a>,
    rules: &'a RuleInputs<'a>,
}

impl Context<'_> {
    fn description(&self) -> Option<&str> {
        support::description(self.record)
    }

    fn upgrade(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        activation: Option<ActivationCondition>,
    ) -> Option<Vec<PendingRank>> {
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
                if level.is_none()
                    && rank == ProficiencyRank::Expert
                    && clauses::disputed_expertise(self.record, &subject)
                {
                    continue;
                }
                let mut row = PendingRank::fixed(field.clone(), subject.clone(), rank);
                row.effect.level = level;
                row.activation = activation.clone();
                self.bind_activation(index, &mut row)?;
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ProficiencyIssue {
    Conflict,
    MissingSelection,
    UnboundTarget,
    UnsupportedCondition,
    UnsupportedEffect,
    MissingWitness,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ProficiencyDiagnostic {
    pub field: String,
    pub reason: ProficiencyIssue,
}

use atlas_domain::ProficiencyDecision;

#[derive(Clone, Default, Debug)]
pub struct ProficiencyEvidence {
    pub paired_awards: Vec<PairedAward>,
    /// A written training choice and the exact feat awarded simultaneously.
    pub coawards: Vec<(atlas_domain::RecordKey, String)>,
    pub grants: Vec<atlas_domain::Grant>,
    pub diagnostics: Vec<ProficiencyDiagnostic>,
}

#[cfg(test)]
impl ProficiencyEvidence {
    /// Exercise the same prepared binding as indexed reads, also retaining
    /// symbolic Lore where the source test has no concrete lookup row.
    pub(super) fn bindings(&self) -> Vec<atlas_domain::BoundRank> {
        let mut rows = vec![];
        for grant in &self.grants {
            for (_, step, p) in grant.ranks() {
                let members = grant.rank(step, p).unwrap().members;
                for i in 0..members.len().max(1) {
                    rows.push(
                        grant
                            .rank_occurrence(step, p, (!members.is_empty()).then_some(i))
                            .unwrap(),
                    );
                }
            }
        }
        rows
    }
}

/// Source branches are reconciled before any member is bound.
#[derive(Default)]
pub(super) struct SourceDecisions {
    pub(super) grants: Decisions,
    pub(super) diagnostics: Vec<ProficiencyDiagnostic>,
}
fn selected_skill() -> ProficiencySubject {
    ProficiencySubject::SkillGroup {
        group: atlas_domain::SkillGroup::AnySkill,
    }
}
fn members() -> impl Iterator<Item = atlas_domain::SkillBinding> {
    STANDARD_SKILLS
        .iter()
        .enumerate()
        .map(|(i, name)| atlas_domain::SkillBinding {
            name: (*name).into(),
            option: Some(i),
        })
}
pub(super) mod links;
pub use links::ProficiencyLink;
mod substitutions;
pub use substitutions::{
    CheckedSubstitution, SubstitutionClaim, SubstitutionDecision, feat_substitutions,
};

pub fn proficiency_evidence(record: &SourceBackedRecord) -> ProficiencyEvidence {
    ProficiencySupport::default()
        .interpret_with_links(&RuleInputs::read(record), &[], &CreationInput::read(record))
        .0
}
fn interpret(
    rules: &RuleInputs<'_>,
    support: &ProficiencySupport,
    links: &[ProficiencyLink],
    creation: &CreationInput<'_>,
) -> ProficiencyEvidence {
    let record = rules.record;
    let mut evidence = SourceDecisions::default();
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return evidence.finish(super::timing::provider_level(record));
    };
    if !matches!(
        item,
        ItemSourceView::FeatSource(_)
            | ItemSourceView::HeritageSource(_)
            | ItemSourceView::AncestrySource(_)
            | ItemSourceView::BackgroundSource(_)
            | ItemSourceView::ClassSource(_)
    ) {
        return evidence.finish(super::timing::provider_level(record));
    }
    // An unreadable catalog may contain an exclusion on an otherwise valid rule.
    // Never publish that rule as an unrestricted award.
    if catalog::GRANTS.is_err() || reviewed::CATALOG.is_err() {
        evidence.diagnostics.push(ProficiencyDiagnostic {
            field: "/system".into(),
            reason: ProficiencyIssue::MissingWitness,
        });
        return evidence.finish(super::timing::provider_level(record));
    }
    let context = Context {
        record,
        item,
        rules,
    };
    let training = context.training();
    let qualified = context.qualified_choice(&mut evidence);
    let mut candidates = Vec::new();
    let mut schedule = scheduled_picks::Schedule::default();
    let mut daily = None;
    let increases = context.review().and_then(|review| match &review.rule {
        reviewed::evidence::Rule::ExactIncreases { flags } => Some((flags, &review.clause)),
        _ => None,
    });
    let mut pair = [Vec::new(), Vec::new()];
    let mut mirrors = Vec::new();
    for (index, rule) in rules.indexed() {
        let RuleSource::ActiveEffectLike(effect) = rule else {
            continue;
        };
        let Some(path) = effect.path.as_value() else {
            continue;
        };
        if !path.starts_with("system.skills.") && awards::binding_flag(path).is_none() {
            continue;
        }
        if qualified.as_ref().is_some_and(|q| q.excludes(index, path)) {
            continue;
        }
        if training.as_ref().is_some_and(|claim| claim.excludes(index))
            && prompt_flag(path).is_some()
        {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: format!("/system/rules/{index}"),
                reason: ProficiencyIssue::Conflict,
            });
            continue;
        }
        if context.lore_mirror(path, effect) {
            mirrors.push(index);
            continue;
        }
        if context.daily_consumer(path) {
            let (_, _, consumers) =
                daily.get_or_insert_with(|| (candidates.len(), index, Vec::new()));
            consumers.push((index, effect.as_ref(), path.as_str()));
            continue;
        }
        if let Some((flags, _)) = increases
            && let Some(flag) = reviewed::skill_flag(path)
            && let Some(slot) = flags.iter().position(|name| name == flag)
        {
            pair[slot].push((index, effect.as_ref(), path.as_str()));
            continue;
        }
        if increases.is_some() && prompt_flag(path).is_some() {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: format!("/system/rules/{index}"),
                reason: ProficiencyIssue::MissingWitness,
            });
            continue;
        }
        match context.rows(index, effect, path, &mut evidence.diagnostics) {
            Ok(mut rows) => {
                if qualified
                    .as_ref()
                    .is_some_and(|q| !q.apply(index, &mut rows))
                {
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field: format!("/system/rules/{index}"),
                        reason: ProficiencyIssue::Conflict,
                    });
                    continue;
                }
                if training
                    .as_ref()
                    .is_some_and(|claim| claim.rejects(index, &rows))
                    || training.as_ref().is_some_and(|claim| claim.excludes(index))
                        && !rows.iter().all(|r| {
                            r.effect.written.is_some()
                                && matches!(
                                    r.activation,
                                    Some(ActivationCondition::Test(GuardTest::Option {
                                        family: atlas_domain::GrantOption::Enhancement
                                            | atlas_domain::GrantOption::Runtime,
                                        ..
                                    }))
                                )
                        })
                {
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field: format!("/system/rules/{index}"),
                        reason: ProficiencyIssue::Conflict,
                    });
                    continue;
                }
                if let Some(position) = context.schedule_position(path) {
                    schedule.collect(position, rows);
                    continue;
                }
                // Resolve prompt relationships before publishing any of these
                // rules. A later fixed grant must not jump ahead of a choice.
                candidates.extend(rows.into_iter().map(|row| (index, row)));
            }
            Err(reason) if path.starts_with("system.skills.") => {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: format!("/system/rules/{index}"),
                    reason,
                })
            }
            Err(_) => {}
        }
    }
    if let Some((position, index, consumers)) = daily
        && let Some(row) = context.daily_effect(consumers, &mut evidence.diagnostics)
    {
        candidates.insert(position, (index, row));
    }
    schedule.publish(&mut evidence);
    let pairs = context.linked_prompts(&candidates);
    for (_, row) in candidates {
        context.bind_rule(row, &pairs, &mut evidence);
    }
    proficiencies::append_rules(&context, &mut evidence);
    proficiencies::append(item, creation, &mut evidence.grants);
    let initial = initial_training(rules, item, creation);
    evidence.grants.append(initial.grants);
    evidence.diagnostics.extend(initial.diagnostics);
    if let Some((_, clause)) = increases {
        context.exact_increases(clause, pair, &mut evidence);
    }
    context.written_lore(support, links, &mut evidence, &mirrors, creation);
    context.reviewed_grants(&mut evidence);
    if let Some(claim) = training {
        claim.apply(&context, &mut evidence)
    }
    support.reconcile(&context, links, &mut evidence);
    evidence.grants.retain_mut(|row| {
        if row.effect.field.starts_with("/system/rules/")
            && row.effect.lifetime.supports_permanent_training()
            && let Some(name) = match &row.effect.subject {
                ProficiencySubject::Skill { name } => Some(name.as_str()),
                s if *s == selected_skill() => Some(""),
                _ => None,
            }
            && temporary::limited(record, name, row.effect.producer.is_some())
        {
            row.effect.lifetime = atlas_domain::GrantLifetime::Unknown;
        }
        if conditions::check_activation(row) {
            return true;
        }
        if !evidence
            .diagnostics
            .iter()
            .any(|d| d.field == row.effect.field)
        {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: row.effect.field.clone(),
                reason: ProficiencyIssue::UnsupportedCondition,
            });
        }
        false
    });
    for row in evidence.grants.iter_mut() {
        if let Some(condition) = &row.activation {
            row.effect.level = row.effect.level.max(required_level(condition));
        }
    }
    let mut result = evidence.finish(super::timing::provider_level(record));
    context.complete_choices(&mut result, links, support);
    result.coawards = grants::coawards(rules, &result);
    result
}

/// Project only thresholds required by every route through a conjunction.
/// The complete condition remains attached to the outcome for explanation.
fn required_level(condition: &ActivationCondition) -> Option<u8> {
    match condition {
        ActivationCondition::Test(GuardTest::Level { comparison, level }) => match comparison {
            GrantComparison::AtLeast | GrantComparison::Exact => Some(*level),
            GrantComparison::Above => level.checked_add(1),
            _ => None,
        },
        ActivationCondition::All(terms) => terms.iter().filter_map(required_level).max(),
        _ => None,
    }
}

fn member<'a>(object: &'a atlas_foundry_model::SourceObject, key: &str) -> Option<&'a SourceValue> {
    let mut matched = object.fields().iter().filter(|(name, _)| name == key);
    let (_, value) = matched.next()?;
    matched.next().is_none().then_some(value)
}

impl Context<'_> {
    fn bind_rule(
        &self,
        mut row: PendingRank,
        paired: &[[usize; 2]],
        evidence: &mut SourceDecisions,
    ) {
        use OutcomeSelection::{Named, Open};
        if row.effect.decision.is_none() {
            row.effect.decision = self.choice(&row.effect);
        }
        let (key, kind) = if let Some(producer) = row.effect.producer {
            let pair = paired.iter().find(|pair| pair.contains(&producer));
            if let Some([first, second]) = pair {
                if paired
                    .iter()
                    .any(|other| other[0] == *first && other[1] != *second)
                {
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field: row.effect.field,
                        reason: ProficiencyIssue::Conflict,
                    });
                    return;
                }
                row.effect.decision =
                    Picks::DistinctPair.locator(if producer == *first { 1 } else { 2 });
            }
            let first = pair.map_or(producer, |p| p[0]);
            let kind = if pair.is_some() {
                Picks::DistinctPair
            } else if matches!(row.effect.selection, Named | Open) {
                Picks::One
            } else {
                Picks::Fixed
            };
            (format!("/system/rules/{first}:choice"), kind)
        } else if row.effect.selection == Named
            && let Some(ActivationCondition::Test(GuardTest::Option {
                family: atlas_domain::GrantOption::Enhancement,
                value,
                ..
            })) = &row.activation
        {
            (format!("enhancement/{value}"), Picks::One)
        } else if matches!(row.effect.selection, Named | Open) {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: row.effect.field,
                reason: ProficiencyIssue::MissingWitness,
            });
            return;
        } else {
            (grants::fixed_key(&row.effect), Picks::Fixed)
        };
        evidence.grants.contribute(key, kind, row);
    }

    fn rows(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
        diagnostics: &mut Vec<ProficiencyDiagnostic>,
    ) -> Result<Vec<PendingRank>, ProficiencyIssue> {
        use ProficiencyIssue::*;
        if !super::subjects::supported_fields(rule) {
            return Err(UnsupportedCondition);
        }
        if path.starts_with("system.skills.") && !path.ends_with(".rank") {
            return self.lore(index, rule).ok_or(UnboundTarget);
        }
        if let Some(rows) = self.reviewed(index, rule, path, diagnostics) {
            return rows;
        }
        if super::subjects::supported_rank_change(
            rule,
            atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaMode::Add,
        ) {
            return self.increase(index, rule, path).ok_or(UnsupportedEffect);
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
