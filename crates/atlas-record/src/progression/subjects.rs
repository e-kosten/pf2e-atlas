use atlas_domain::GuardTest;
pub(super) mod background;
use super::grant_predicate::{Selection, interpret, selection};
use super::{
    ProficiencyDiagnostic, ProficiencyIssue, ProficiencyOutcome, ProficiencyRank,
    ProficiencySubject, STANDARD_SKILLS,
};
use crate::source_content::SourceContentLocator;
use crate::source_record::{ItemSourceView, SourceNodeView, class_choices};
use atlas_domain::{ActivationCondition, RecordKey, UnsupportedGrantReason};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{
        ActiveEffectLikeRule, SourceFromSchemaAELikeSchemaMode as Mode,
        SourceFromSchemaAELikeSchemaPhase as Phase,
    },
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FixedSkillGrant {
    /// The earlier choice that makes this skill certain on this receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<usize>,
    pub field: String,
    pub subject: ProficiencySubject,
    pub rank: ProficiencyRank,
}

/// A producer guarantees one of these skills, never all of them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SkillChoiceGrant {
    /// Absent for a written choice without a Foundry selection rule.
    pub producer: Option<usize>,
    pub options: Vec<ProficiencySubject>,
    pub rank: ProficiencyRank,
    pub field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AwardSkills {
    pub fixed: Vec<FixedSkillGrant>,
    pub choices: Vec<SkillChoiceGrant>,
    /// Two guaranteed positions of one distinct selection. A skipped optional
    /// position supplies no premise and cannot force its sibling.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pairs: Vec<[SkillChoiceGrant; 2]>,
    pub passage: Option<SourceContentLocator>,
}

/// Take premises only from reconciled awards. A possible search result does not
/// establish a necessary premise, even when the destination skill matches.
pub(in crate::progression) fn coaward_training(
    rules: &super::RuleInputs<'_>,
    grant: &Declaration,
    field: &str,
    target: &RecordKey,
    name: &str,
    evidence: &super::ProficiencyEvidence,
    received: Option<u8>,
) -> AwardSkills {
    let record = rules.record;
    if !matches!(SourceNodeView::from(record.source()),SourceNodeView::Item(item) if !item.is_physical())
    {
        return AwardSkills::default();
    }
    let rechecked = match grant.evaluation {
        Evaluation::Unresolved => return AwardSkills::default(),
        Evaluation::OnGrant => false,
        Evaluation::Rechecked => true,
    };
    if grant.in_memory_only == Some(true) || !grant.plain_award || !grant.activation.supported() {
        return AwardSkills::default();
    }
    let guard = match (&grant.condition, grant.rule_index) {
        (None, _) if !rechecked => None,
        (Some(expr), Some(index)) => {
            let Some(guard) = selection(expr, index) else {
                return AwardSkills::default();
            };
            if !rechecked && matches!(guard, Selection::Junction(_)) {
                return AwardSkills::default();
            }
            Some(guard)
        }
        _ => return AwardSkills::default(),
    };
    let written = (!rechecked)
        .then(|| {
            super::access::qualification::training_at_grant(
                rules,
                field,
                target,
                name,
                grant.condition.as_ref(),
            )
        })
        .flatten();
    let coaward = evidence
        .coawards
        .iter()
        .find(|(recipient, _)| recipient == target)
        .filter(|_| {
            !rechecked
                && grant.condition.is_none()
                && super::access::qualification::unique_declaration(
                    rules,
                    Some(target),
                    name,
                    field,
                )
        })
        .map(|(_, key)| key.as_str());
    let mut training = prepared_skills(
        evidence,
        grant.rule_index,
        guard,
        rechecked,
        coaward,
        received,
        matches!(
            SourceNodeView::from(record.source()),
            SourceNodeView::Item(ItemSourceView::BackgroundSource(_))
        ),
    );
    if let Some((skill, passage)) = written {
        let found = training.fixed.iter().any(|g| g.subject == skill.subject);
        if found {
            training.passage = Some(passage);
        } else if !evidence
            .grants
            .iter()
            .flat_map(|g| g.branches())
            .any(|(_, b)| b.effect.subject == skill.subject || b.effect.activation.is_some())
            && evidence.diagnostics.is_empty()
        {
            training.fixed.push(skill);
            training.passage = Some(passage);
        } else {
            // A conflicting written branch cannot establish the disputed skill.
            training.fixed.retain(|fixed| {
                !evidence
                    .grants
                    .iter()
                    .flat_map(|g| g.branches())
                    .any(|(_, b)| b.effect.field == fixed.field && b.effect.activation.is_some())
            });
        }
    }
    training
}

fn rule_index(field: &str) -> Option<usize> {
    field.strip_prefix("/system/rules/")?.parse().ok()
}

/// Training is guaranteed under either branch if taking the replacement
/// itself requires the exact original skill at or above that same rank.
pub(super) fn guaranteed_alternative(
    grant: &atlas_domain::ProficiencyGrant,
) -> Option<&atlas_domain::ProficiencyAlternative> {
    use atlas_domain::{GrantComparison, ProficiencyState};
    if grant.inherited_from.is_some() {
        return None;
    }
    let [base, rest @ ..] = grant.alternatives.as_slice() else {
        return None;
    };
    if rest.is_empty() {
        return Some(base);
    }
    let [original] = base.effects.as_slice() else {
        return None;
    };
    let row = &original.effect;
    if base.picks != 0 || row.selection != atlas_domain::OutcomeSelection::Fixed {
        return None;
    }
    for alternative in rest {
        let replacement = alternative.replacement.as_ref()?;
        if replacement.subjects.as_slice() != std::slice::from_ref(&row.subject)
            || alternative.effects.is_empty()
        {
            return None;
        }
        for branch in &alternative.effects {
            let ActivationCondition::Test(GuardTest::PriorRank {
                subject,
                comparison: GrantComparison::AtLeast,
                rank: ProficiencyState::Ranked(rank),
            }) = branch.effect.availability.as_ref()?
            else {
                return None;
            };
            if subject != &row.subject || rank < &row.rank {
                return None;
            }
        }
    }
    Some(base)
}

fn available_at_receipt(
    branch: &atlas_domain::ProficiencyBranch,
    evidence: &super::ProficiencyEvidence,
    received: Option<u8>,
    same_event: bool,
) -> bool {
    let row = &branch.effect;
    row.lifetime.supports_permanent_training()
        && row.change == atlas_domain::ProficiencyChange::GrantMinimum
        && row.stage.is_none()
        && row.with_replacement.is_none()
        && (row.level.is_none() || received.is_some())
        && (same_event
            || super::timing::on_receipt(received, row.level, branch.timing).trigger
                == atlas_domain::OutcomeTrigger::Acquisition)
        && !evidence
            .diagnostics
            .iter()
            .any(|d| d.field == row.field && d.reason == ProficiencyIssue::Conflict)
}

/// Keep the two admitted domains separate. They are finite standard skills,
/// and each concrete assignment must respect the distinct-position constraint.
fn distinct_training(
    result: &mut AwardSkills,
    alternative: &atlas_domain::ProficiencyAlternative,
    before: Option<usize>,
    received: Option<u8>,
    evidence: &super::ProficiencyEvidence,
) {
    if alternative.picks != 2 {
        return;
    }
    let mut slots: [Option<SkillChoiceGrant>; 2] = [None, None];
    let first = alternative
        .effects
        .iter()
        .find(|b| b.effect.pick() == Some(1))
        .and_then(|b| b.effect.producer);
    for branch in &alternative.effects {
        let row = &branch.effect;
        let Some(position @ 1..=2) = row.pick() else {
            return;
        };
        if row.optional_choice {
            continue;
        }
        let valid_guard = match &row.eligibility {
            None => true,
            Some(ActivationCondition::Test(GuardTest::DifferentPick { producer })) => {
                position == 2 && Some(*producer) == first
            }
            _ => false,
        };
        if !valid_guard
            || row.activation.is_some()
            || row.availability.is_some()
            || row.earlier_pick.is_some()
            || !row.restrictions.is_empty()
            || before.is_some_and(|end| rule_index(&row.field).is_none_or(|index| index >= end))
            || !available_at_receipt(branch, evidence, received, false)
        {
            return;
        }
        let slot = slots[usize::from(position - 1)].get_or_insert_with(|| SkillChoiceGrant {
            field: row.field.clone(),
            producer: row.producer,
            rank: row.rank,
            options: vec![],
        });
        if slot.rank != row.rank || slot.producer != row.producer || slot.field != row.field {
            return;
        }
        for outcome in branch.outcomes() {
            if !matches!(&outcome.subject, ProficiencySubject::Skill{name} if STANDARD_SKILLS.contains(&name.as_str()))
                || slot.options.contains(&outcome.subject)
            {
                return;
            }
            slot.options.push(outcome.subject);
        }
        if slot.options.is_empty() {
            return;
        }
    }
    match slots {
        [Some(first), Some(second)] => result.pairs.push([first, second]),
        [Some(required), None] | [None, Some(required)] => result.choices.push(required),
        _ => {}
    }
}

fn prepared_skills(
    evidence: &super::ProficiencyEvidence,
    before: Option<usize>,
    guard: Option<Selection<'_>>,
    rechecked: bool,
    coaward: Option<&str>,
    received: Option<u8>,
    background: bool,
) -> AwardSkills {
    use atlas_domain::{ActivationCondition, ProficiencyDecision};
    let mut result = AwardSkills::default();
    for grant in &evidence.grants {
        let Some(alternative) = guaranteed_alternative(grant) else {
            continue;
        };
        if alternative.distinct {
            if !rechecked {
                distinct_training(&mut result, alternative, before, received, evidence);
            }
            continue;
        }
        let mut options = Vec::new();
        let mut complete = true;
        let Some(first) = alternative.effects.first().map(|b| &b.effect) else {
            continue;
        };
        for branch in &alternative.effects {
            let row = &branch.effect;
            // A rechecked junction can establish the same active junction at
            // the award, even though its calendar date is unknown. Never use
            // that as evidence for a neighboring branch or permanent stage.
            let same_event = rechecked
                && row.level.is_none()
                && guard.is_some()
                && row
                    .activation
                    .as_ref()
                    .and_then(|expr| selection(expr, rule_index(&row.field)?))
                    == guard;
            // Reviewed background qualifications narrow the possible
            // members of a mandatory named choice. Check every member,
            // even when a restriction would narrow the available set.
            let qualified_choice = background
                && guard.is_none()
                && alternative.picks == 1
                && row.selection == atlas_domain::OutcomeSelection::Named
                && row.option.is_some()
                && row.written.is_some()
                && row.restrictions == first.restrictions;
            if !available_at_receipt(branch, evidence, received, same_event)
                || (!row.restrictions.is_empty() && !qualified_choice)
            {
                complete = false;
                continue;
            }
            let index = rule_index(&row.field);
            let earlier = before.is_none_or(|end| index.is_some_and(|i| i < end));
            // A selected literal confirms an option and its exact parent. It does
            // not establish a neighboring prompt or a later upgrade of that option.
            if let Some(Selection::Choice(chain)) = &guard
                && let Some((producer, option, _)) = chain.first()
                && row.producer == Some(*producer)
                && row.option == Some(*option)
                && (earlier || rechecked)
                && row.activation.is_none()
                && match &row.availability {
                    None => chain.len() == 1,
                    Some(parent) => {
                        matches!(selection(parent,*producer),Some(Selection::Choice(ancestors)) if ancestors==chain[1..])
                    }
                }
                && (row.eligibility.is_none()
                    || matches!(&row.eligibility, Some(ActivationCondition::Test(GuardTest::PriorRank{subject,..})) if subject==&row.subject))
            {
                result.fixed.push(FixedSkillGrant {
                    producer: row.producer,
                    field: row.field.clone(),
                    subject: row.subject.clone(),
                    rank: row.rank,
                });
                complete = false;
                continue;
            }
            // A skip is a viable outcome unless this exact receipt is guarded by a selection.
            if row.optional_choice {
                complete = false;
                continue;
            }
            if let Some(eligibility) = &row.eligibility {
                // An Untrained -> Trained step and the corresponding upgrade
                // retain a Trained floor. The later rank is never a guarantee.
                let ActivationCondition::Test(GuardTest::PriorRank {
                    subject,
                    comparison: atlas_domain::GrantComparison::Exact,
                    rank,
                }) = eligibility
                else {
                    complete = false;
                    continue;
                };
                let base = GuardTest::PriorRank {
                    subject: subject.clone(),
                    comparison: atlas_domain::GrantComparison::Exact,
                    rank: atlas_domain::ProficiencyState::Untrained,
                };
                if subject != &row.subject || alternative.picks != 1
                    || !alternative.effects.iter().any(|other| {
                        other.effect.subject == row.subject
                            && other.effect.option == row.option
                            && other.effect.rank == ProficiencyRank::Trained
                            && matches!(&other.effect.eligibility, Some(ActivationCondition::Test(test)) if test == &base)
                    }) {
                    complete = false;
                    continue;
                }
                if *rank != atlas_domain::ProficiencyState::Untrained {
                    continue;
                }
            }
            let conditional = match &row.activation {
                None if !rechecked && row.availability.is_none() => false,
                Some(expr)
                    if guard.is_some()
                        && (rechecked || earlier)
                        && index.and_then(|i| selection(expr, i)) == guard =>
                {
                    true
                }
                _ => {
                    complete = false;
                    continue;
                }
            };
            if conditional || alternative.picks == 0 {
                result.fixed.push(FixedSkillGrant {
                    producer: row.producer,
                    field: row.field.clone(),
                    subject: row.subject.clone(),
                    rank: row.rank,
                });
                continue;
            }
            if alternative.picks != 1
                || row.rank != first.rank
                || first.producer != row.producer
                || (row.producer.is_some() && !earlier)
                || (row.producer.is_none()
                    && row
                        .decision
                        .as_ref()
                        .is_some_and(|d| matches!(d, ProficiencyDecision::OptionLabel { .. }))
                    && coaward != Some(grant.key.as_str()))
            {
                complete = false;
                continue;
            }
            options.extend(branch.outcomes().map(|r| r.subject));
            if matches!(
                row.decision,
                Some(ProficiencyDecision::LoreAlternative { .. })
            ) {
                options.push(ProficiencySubject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnyLore,
                });
            }
        }
        if complete && !options.is_empty() {
            result.choices.push(SkillChoiceGrant {
                producer: first.producer,
                options,
                rank: first.rank,
                field: if first.producer.is_none() {
                    super::access::description().into()
                } else {
                    first.field.clone()
                },
            });
        }
    }
    result
}

pub(super) fn supported_fields(rule: &ActiveEffectLikeRule) -> bool {
    matches!(rule.test_domains, SourcePresence::Missing)
        && rule.additional_fields.fields().is_empty()
}

pub(super) fn supported_upgrade(rule: &ActiveEffectLikeRule) -> bool {
    supported_rank_change(rule, Mode::Upgrade)
}

pub(super) fn supported_rank_change(rule: &ActiveEffectLikeRule, mode: Mode) -> bool {
    rule.mode.as_value() == Some(&mode)
        && rule.spinoff.as_value().is_none_or(String::is_empty)
        && class_choices::unconditional(
            &rule.ignored,
            &SourcePresence::Missing,
            &rule.requires_equipped,
            &rule.requires_investment,
        )
        && matches!(
            rule.phase,
            SourcePresence::Missing | SourcePresence::Value(Phase::ApplyAEs | Phase::BeforeDerived)
        )
}

/// Initial training has two consumers. Discovery needs every possibility,
/// while an award can only rely on the guaranteed part of the same declaration.
pub(super) fn initial_training(
    rules: &super::RuleInputs<'_>,
    item: ItemSourceView<'_>,
    creation: &super::outcomes::CreationInput<'_>,
) -> super::outcomes::SourceDecisions {
    let mut result = super::outcomes::SourceDecisions::default();
    let skills = creation.skills.value();
    let lore = creation.lore.value().unwrap_or_default();
    let mut slots = Vec::new();
    for (index, skill) in skills.into_iter().flatten().enumerate() {
        if let Some(name) = super::outcomes::creation::skill_name(skill)
            && let Some(subject) = named_skill(&name)
        {
            let mut row = ProficiencyOutcome::fixed(
                format!("/system/trainedSkills/value/{index}"),
                subject,
                ProficiencyRank::Trained,
            );
            if super::outcomes::temporary::limited(rules.record, &name, false) {
                row.lifetime = atlas_domain::GrantLifetime::Unknown;
            }
            slots.push(row);
        }
    }
    if matches!(item, ItemSourceView::BackgroundSource(_)) {
        return background::reconcile(rules, lore, slots);
    }
    for row in slots {
        result.grants.fixed(row);
    }
    result
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Declaration {
    pub rule_index: Option<usize>,
    pub allow_duplicate: Option<bool>,
    pub choices: Vec<super::GrantSelection>,
    pub(super) plain_award: bool,
    pub condition: Option<ActivationCondition>,
    pub activation: super::qualification::Activation,
    pub evaluation: Evaluation,
    pub reevaluate_on_update: Option<bool>,
    pub in_memory_only: Option<bool>,
}

use atlas_domain::ProgressionGrantTriggerTiming as Evaluation;

/// Explicit reevaluation needs a valid predicate, even when the
/// in-memory default would otherwise imply reevaluation.
fn evaluation(
    reevaluate: Option<bool>,
    in_memory: Option<bool>,
    condition: Option<&ActivationCondition>,
) -> Evaluation {
    if reevaluate == Some(true)
        && matches!(
            condition,
            None | Some(ActivationCondition::Test(GuardTest::Unsupported {
                reason: UnsupportedGrantReason::GrantActivation
            }))
        )
    {
        Evaluation::Unresolved
    } else if in_memory == Some(true) || reevaluate == Some(true) {
        Evaluation::Rechecked
    } else {
        Evaluation::OnGrant
    }
}

/// Interpret a condition only at the exact authored GrantItem declaration.
/// A missing result leaves coverage unknown. A checked declaration may have no condition.
pub(super) fn declared_grant_condition(
    rules: &super::RuleInputs<'_>,
    field: &str,
) -> Option<Declaration> {
    let record = rules.record;
    if crate::source_record::declares_feature_at(record, field) {
        return Some(Declaration {
            rule_index: None,
            allow_duplicate: None,
            choices: Vec::new(),
            plain_award: true,
            condition: None,
            activation: super::qualification::Activation::Unconditional,
            evaluation: Evaluation::OnGrant,
            reevaluate_on_update: None,
            in_memory_only: None,
        });
    }
    let index: usize = field
        .strip_prefix("/system/rules/")?
        .strip_suffix("/uuid")?
        .parse()
        .ok()?;
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return None;
    };
    let RuleSource::GrantItem(grant) = rules.slots.get(index)?.as_ref()? else {
        return None;
    };
    let flag = |input: &SourcePresence<bool>| match input {
        SourcePresence::Missing => Some(None),
        SourcePresence::Value(value) => Some(Some(*value)),
        _ => None,
    };
    let reevaluate_on_update = flag(&grant.reevaluate_on_update)?;
    let in_memory_only = flag(&grant.in_memory_only)?;
    let active = class_choices::unconditional(
        &grant.ignored,
        &SourcePresence::Missing,
        &grant.requires_equipped,
        &grant.requires_investment,
    );
    let condition = match &grant.predicate {
        _ if !active || grant.spinoff.as_value().is_some_and(|s| !s.is_empty()) => {
            Some(ActivationCondition::Test(GuardTest::Unsupported {
                reason: UnsupportedGrantReason::GrantActivation,
            }))
        }
        SourcePresence::Missing => None,
        SourcePresence::Value(statements) if statements.is_empty() => None,
        SourcePresence::Value(statements) => Some(interpret(
            rules,
            item,
            statements,
            grant.uuid.as_value().map(String::as_str),
        )),
        _ => return None,
    };
    let duplicate = flag(&grant.allow_duplicate)?.unwrap_or(true);
    let mut choices = grant
        .preselect_choices
        .as_value()
        .map(|map| super::awards::selections(rules, index, &map.entries, condition.as_ref()))
        .unwrap_or_default();
    if let [single] = choices.as_mut_slice()
        && let Some(uuid) = grant.uuid.as_value()
    {
        single.read_qualifier(rules, uuid, field);
    }
    // Preserve the predicate for display even if the tested choice could
    // not have been made when this rule ran.
    let evaluation = evaluation(reevaluate_on_update, in_memory_only, condition.as_ref());
    let mut activation = super::qualification::Activation::prepare(condition.as_ref());
    if let Some(predicate) = &condition {
        super::grant_predicate::selections(predicate, &mut |producer, option, _| {
            if (evaluation == Evaluation::OnGrant && producer >= index)
                || rules
                    .literal_options(producer)
                    .and_then(|entries| entries.get(option))
                    .and_then(|entry| rules.checked_literal(entry))
                    .is_none()
            {
                activation = super::qualification::Activation::Indeterminate;
            }
        });
    }
    Some(Declaration {
        rule_index: Some(index),
        allow_duplicate: Some(
            in_memory_only == Some(true) || (reevaluate_on_update != Some(true) && duplicate),
        ),
        choices,
        plain_award: (matches!(grant.alterations, SourcePresence::Missing)
            || grant.alterations.as_value().is_some_and(Vec::is_empty))
            && matches!(
                grant.nest_under_granter,
                SourcePresence::Missing | SourcePresence::Value(false)
            )
            && matches!(
                grant.preselect_choices,
                SourcePresence::Missing | SourcePresence::Value(_)
            )
            && grant.additional_fields.fields().is_empty(),
        activation,
        evaluation,
        condition,
        in_memory_only,
        reevaluate_on_update,
    })
}

pub(super) fn numeric_rank(rank: Option<u64>) -> Option<ProficiencyRank> {
    atlas_domain::ProficiencyState::from_value(rank?)?.earned()
}

pub(super) fn named_skill(value: &str) -> Option<ProficiencySubject> {
    STANDARD_SKILLS
        .iter()
        .find(|name| name.eq_ignore_ascii_case(value))
        .map(|name| ProficiencySubject::Skill {
            name: (*name).into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_actual_stage_must_have_arrived_and_a_pick_must_be_required() {
        use atlas_domain::{
            OutcomeTiming, OutcomeTrigger, ProficiencyAlternative, ProficiencyBranch,
            ProficiencyGrant,
        };
        let fact = |received, level, optional_choice, trigger| {
            let mut effect = ProficiencyOutcome::fixed(
                "/system/rules/1".into(),
                ProficiencySubject::Skill {
                    name: "Arcana".into(),
                },
                ProficiencyRank::Trained,
            );
            effect.level = level;
            effect.optional_choice = optional_choice;
            let grant = ProficiencyGrant {
                key: "source".into(),
                inherited_from: None,
                equipment: vec![],
                alternatives: vec![ProficiencyAlternative {
                    picks: 0,
                    distinct: false,
                    replacement: None,
                    effects: vec![ProficiencyBranch {
                        effect,
                        timing: OutcomeTiming {
                            trigger,
                            earliest_level: Some(15),
                        },
                    }],
                }],
            };
            let evidence = super::super::ProficiencyEvidence {
                grants: vec![grant],
                ..Default::default()
            };
            !prepared_skills(&evidence, Some(2), None, false, None, received, false)
                .fixed
                .is_empty()
        };
        for (received, stage, expected) in [
            (Some(12), Some(15), false),
            (Some(16), Some(15), true),
            (None, Some(15), false),
            (Some(2), None, true),
        ] {
            let trigger = if stage.is_some() {
                OutcomeTrigger::Level
            } else {
                OutcomeTrigger::Acquisition
            };
            assert_eq!(fact(received, stage, false, trigger), expected);
            assert!(!fact(received, stage, true, trigger));
            assert!(!fact(received, stage, false, OutcomeTrigger::Unknown));
        }
    }
    use crate::progression::{proficiency_evidence, tests::record};
    use serde_json::json;
    #[test]
    fn a_linked_background_slot_does_not_prove_independent_training() {
        for (name, statement, count) in [
            ("Boneyard Lore", "You're trained in Society.", 0),
            ("Sailing Lore", "You're trained in Society.", 0),
            (
                "Boneyard Lore",
                "You're trained in the Society skill and the Boneyard Lore skill.",
                1,
            ),
            (
                "Sailing Lore",
                "You're trained in the Society skill and the Sailing Lore skill.",
                1,
            ),
        ] {
            let text = format!(
                "<p>You gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] feat for Boneyard Lore.</p><p>{statement}</p>"
            );
            let doc = record(
                "backgrounds",
                json!({"_id":"LoreBackground01","type":"background","name":"Sample","system":{"trainedSkills":{"value":[],"lore":[name]},"description":{"value":text},"rules":[]}}),
            );
            let grants = prepared_skills(
                &proficiency_evidence(&doc),
                None,
                None,
                false,
                None,
                Some(1),
                true,
            );
            assert_eq!(
                grants
                    .fixed
                    .iter()
                    .filter(|g| matches!(g.subject, ProficiencySubject::Lore { .. }))
                    .count(),
                count,
                "{statement}"
            );
            assert_eq!(grants.fixed.len(), count + 1, "{statement}");
            let evidence = proficiency_evidence(&doc);
            assert_eq!(evidence.bindings().len(), count + 1);
            assert!(
                evidence
                    .bindings()
                    .iter()
                    .any(|r| Some(r.subject.clone()) == named_skill("society"))
            );
        }
    }
    #[test]
    fn unsupported_rank_inputs_do_not_prove_co_awards() {
        for field in ["testDomains", "unsupportedField"] {
            for guard in [None, Some(json!([])), Some(json!(["class:rogue"]))] {
                let mut rule = json!({"key":"ActiveEffectLike","path":"system.skills.society.rank","mode":"upgrade","value":2});
                rule[field] = json!(["all"]);
                if let Some(predicate) = guard {
                    rule["predicate"] = predicate
                }
                let source = record(
                    "feats-srd",
                    json!({"_id":"EvidenceCheck001","type":"feat","name":"Sample","system":{"rules":[rule,{"key":"ActiveEffectLike","path":"system.skills.athletics.rank","mode":"upgrade","value":1},{"key":"ActiveEffectLike","path":"system.skills.society.rank","mode":"upgrade","value":1}]}}),
                );
                let grants = prepared_skills(
                    &proficiency_evidence(&source),
                    Some(2),
                    None,
                    false,
                    None,
                    None,
                    false,
                );
                let rows = proficiency_evidence(&source).bindings();
                assert_eq!(grants.fixed.len(), 2);
                assert_eq!(rows.len(), 2);
                assert!(
                    grants
                        .fixed
                        .iter()
                        .all(|g| g.rank == ProficiencyRank::Trained)
                );
                assert!(rows.iter().all(|g| g.rank == ProficiencyRank::Trained));
                assert_eq!(grants.fixed[0].subject, rows[0].subject);
                assert_eq!(Some(rows[0].subject.clone()), named_skill("athletics"));
            }
        }
    }
}
