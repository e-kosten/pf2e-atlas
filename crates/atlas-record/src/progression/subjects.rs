use super::grant_predicate::{Selection, interpret, selection};
use super::{ProficiencyRank, ProficiencySubject, STANDARD_SKILLS};
use crate::source_content::SourceContentLocator;
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{GrantExpression, RecordKey, UnsupportedGrantReason};
use atlas_foundry_model::{
    RuleSource, SourceContext, SourcePresence,
    generated::{
        ActiveEffectLikeRule, JSONValue, SourceFromSchemaAELikeSchemaMode as Mode,
        SourceFromSchemaAELikeSchemaPhase as Phase,
    },
};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedSkillGrant {
    pub field: String,
    pub subject: ProficiencySubject,
    pub rank: ProficiencyRank,
}

/// A producer guarantees one of these skills, never all of them.
#[derive(Debug, Clone)]
pub struct SkillChoiceGrant {
    pub producer: usize,
    pub options: Vec<ProficiencySubject>,
    pub rank: ProficiencyRank,
    pub field: String,
}

#[derive(Default)]
pub struct AwardSkills {
    pub fixed: Vec<FixedSkillGrant>,
    pub choices: Vec<SkillChoiceGrant>,
    pub passage: Option<SourceContentLocator>,
}

/// Check training on this declaration only. At acquisition, an upgrade can be
/// simultaneous if it is unconditional, otherwise its binding must be earlier.
/// Reevaluation can only use upgrades still active under the same selection.
pub fn skill_grants_at_award(
    record: &SourceBackedRecord,
    grant: &CheckedDeclaredGrant,
    field: &str,
    target: &RecordKey,
    name: &str,
) -> AwardSkills {
    let Some(rechecked) = grant.rechecks() else {
        return AwardSkills::default();
    };
    let guard = match (&grant.condition, grant.rule_index) {
        (None, _) if !rechecked => None,
        (Some(condition), Some(before)) => {
            let Some(selected) = selection(condition, before) else {
                return AwardSkills::default();
            };
            if !rechecked && matches!(selected, Selection::Junction(_)) {
                return AwardSkills::default();
            }
            Some(selected)
        }
        _ => return AwardSkills::default(),
    };
    if grant.in_memory_only == Some(true) {
        return AwardSkills::default();
    }
    let prose = if rechecked {
        None
    } else {
        super::access::qualification::training_at_grant(
            record,
            field,
            target,
            name,
            grant.condition.as_ref(),
        )
    };
    skill_grants(
        record,
        Award {
            before: grant.rule_index,
            guard,
            rechecked,
            prose,
        },
    )
}

struct Award<'a> {
    before: Option<usize>,
    guard: Option<Selection<'a>>,
    rechecked: bool,
    prose: Option<(FixedSkillGrant, SourceContentLocator)>,
}

fn skill_grants(record: &SourceBackedRecord, award: Award<'_>) -> AwardSkills {
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return AwardSkills::default();
    };
    // Foundry gates physical-item rules on carry state even with equip and invest flags disabled.
    if item.is_physical() {
        return AwardSkills::default();
    }
    let rechecked = award.rechecked;
    let before = award.before;
    let mut training = AwardSkills::default();
    let grants = &mut training.fixed;
    let mut guarded = Vec::new();
    let written = award.prose.as_ref().map(|(grant, _)| &grant.subject);
    let mut written_skill_has_rule = false;
    if let Some(rules) = item.rules().value() {
        for (index, rule) in rules.iter().enumerate() {
            let field = format!("/system/rules/{index}");
            let Ok(RuleSource::ActiveEffectLike(rule)) = rule.interpret(SourceContext::new(
                record.key().to_string(),
                "checked source",
                &field,
            )) else {
                continue;
            };
            let Some(binding) = rule
                .path
                .as_value()
                .and_then(|path| path.strip_prefix("system.skills.")?.strip_suffix(".rank"))
            else {
                continue;
            };
            let skill = named_skill(binding);
            written_skill_has_rule |= written.is_some() && skill.as_ref() == written;
            let Some((rank, conditional)) = active_upgrade(record, item, &rule, index, &award)
            else {
                continue;
            };
            // Fixed co-awards are simultaneous. A dynamic binding must already
            // exist when the rule that consumes it is reached.
            if let Some(subject) = skill {
                let grant = FixedSkillGrant {
                    field,
                    subject,
                    rank,
                };
                if conditional {
                    guarded.push(grant);
                } else {
                    grants.push(grant);
                }
            } else if !rechecked
                && before.is_none_or(|award| index < award)
                && let Some((producer, values)) = super::awards::producer(item, index, binding)
                && let Some(options) = values
                    .iter()
                    .map(|s| named_skill(s))
                    .collect::<Option<Vec<_>>>()
                && !options.is_empty()
            {
                training.choices.push(SkillChoiceGrant {
                    producer,
                    options,
                    rank,
                    field,
                });
            }
        }
    }
    if rechecked {
        training.fixed = guarded;
        return training;
    }
    initial_training(item, grants);
    if let Some((written, passage)) = award.prose {
        // Do not use prose to bypass an inactive upgrade for this skill, or
        // to resolve disagreement about the selected branch. Independent
        // training (including other skill choices) retains its own evidence.
        if grants
            .iter()
            .chain(&guarded)
            .any(|g| g.subject == written.subject)
        {
            training.passage = Some(passage);
        } else if !guarded.is_empty() {
            return training;
        } else if !written_skill_has_rule {
            grants.push(written);
            training.passage = Some(passage);
        }
    }
    grants.extend(guarded);
    training
}

/// Return the guaranteed rank and whether it depends on the selected branch.
fn active_upgrade(
    record: &SourceBackedRecord,
    item: ItemSourceView<'_>,
    rule: &ActiveEffectLikeRule,
    index: usize,
    award: &Award<'_>,
) -> Option<(ProficiencyRank, bool)> {
    if !supported_upgrade(rule) || disputed_training(record, rule.path.as_value()?) {
        return None;
    }
    let JSONValue::Number(rank) = rule.value.as_value()? else {
        return None;
    };
    let rank = numeric_rank(rank.as_u64())?;
    let predicate = match &rule.predicate {
        SourcePresence::Missing => &[][..],
        SourcePresence::Value(statements) => statements.as_slice(),
        _ => return None,
    };
    if predicate.is_empty() {
        return (!award.rechecked).then_some((rank, false));
    }

    let expected = award.guard.as_ref()?;
    if (!award.rechecked && index >= award.before?)
        || !matches!(rule.test_domains, SourcePresence::Missing)
        || !rule.additional_fields.fields().is_empty()
    {
        return None;
    }
    let guard = interpret(record, item, predicate, None);
    (selection(&guard, index).as_ref() == Some(expected)).then_some((rank, true))
}

pub(super) fn supported_upgrade(rule: &ActiveEffectLikeRule) -> bool {
    supported_rank_change(rule, Mode::Upgrade)
}

/// Lizardfolk Lore's unconditional Nature effect disagrees with the
/// written choice of Nature or Occultism. Keep Survival independent.
pub(super) fn disputed_training(record: &SourceBackedRecord, path: &str) -> bool {
    record.key().pack().as_str() == "feats-srd"
        && record.key().id().as_str() == "FhCsnHjdIUyKteCM"
        && path == "system.skills.nature.rank"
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

pub(super) fn initial_training(item: ItemSourceView<'_>, grants: &mut Vec<FixedSkillGrant>) {
    let skills = match item {
        ItemSourceView::ClassSource(class) => class
            .system
            .as_value()
            .and_then(|system| system.trained_skills.as_value())
            .and_then(|training| training.value.as_value()),
        ItemSourceView::BackgroundSource(background) => background
            .system
            .as_value()
            .and_then(|system| system.trained_skills.as_value())
            .and_then(|training| {
                for (index, name) in training.lore.as_value().into_iter().flatten().enumerate() {
                    if let Some(subject @ ProficiencySubject::Lore { .. }) =
                        super::parse::proficiency_subject(name)
                    {
                        grants.push(FixedSkillGrant {
                            field: format!("/system/trainedSkills/lore/{index}"),
                            subject,
                            rank: ProficiencyRank::Trained,
                        });
                    }
                }
                training.value.as_value()
            }),
        _ => None,
    };
    for (index, skill) in skills.into_iter().flatten().enumerate() {
        if let Ok(Value::String(name)) = serde_json::to_value(skill)
            && let Some(subject) = named_skill(&name)
        {
            grants.push(FixedSkillGrant {
                field: format!("/system/trainedSkills/value/{index}"),
                subject,
                rank: ProficiencyRank::Trained,
            });
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CheckedDeclaredGrant {
    pub rule_index: Option<usize>,
    pub allow_duplicate: Option<bool>,
    pub choices: Vec<super::GrantSelection>,
    pub(super) plain_award: bool,
    pub condition: Option<GrantExpression>,
    pub reevaluate_on_update: Option<bool>,
    pub in_memory_only: Option<bool>,
}

impl CheckedDeclaredGrant {
    /// Foundry validates explicit reevaluation before applying the in-memory default.
    pub fn rechecks(&self) -> Option<bool> {
        if self.reevaluate_on_update == Some(true)
            && matches!(
                self.condition,
                None | Some(GrantExpression::Unsupported {
                    reason: UnsupportedGrantReason::GrantActivation
                })
            )
        {
            return None;
        }
        Some(self.in_memory_only == Some(true) || self.reevaluate_on_update == Some(true))
    }
}

/// Interpret a condition only at the exact authored GrantItem declaration.
/// A missing result leaves coverage unknown. A checked declaration may have no condition.
pub fn declared_grant_condition(
    record: &SourceBackedRecord,
    field: &str,
) -> Option<CheckedDeclaredGrant> {
    if crate::source_record::declares_feature_at(record, field) {
        return Some(CheckedDeclaredGrant {
            rule_index: None,
            allow_duplicate: None,
            choices: Vec::new(),
            plain_award: true,
            condition: None,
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
    let rule = item.rules().value()?.get(index)?;
    let RuleSource::GrantItem(grant) = rule
        .interpret(SourceContext::new(
            record.key().to_string(),
            "checked grant",
            field,
        ))
        .ok()?
    else {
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
            Some(GrantExpression::Unsupported {
                reason: UnsupportedGrantReason::GrantActivation,
            })
        }
        SourcePresence::Missing => None,
        SourcePresence::Value(statements) if statements.is_empty() => None,
        SourcePresence::Value(statements) => Some(interpret(
            record,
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
        .map(|map| super::awards::selections(item, index, &map.entries, condition.as_ref()))
        .unwrap_or_default();
    if let [single] = choices.as_mut_slice()
        && let Some(uuid) = grant.uuid.as_value()
    {
        single.read_qualifier(record, uuid, field);
    }
    Some(CheckedDeclaredGrant {
        rule_index: Some(index),
        allow_duplicate: Some(
            in_memory_only == Some(true) || (reevaluate_on_update != Some(true) && duplicate),
        ),
        choices,
        plain_award: grant.alterations.as_value().is_none_or(Vec::is_empty)
            && grant.nest_under_granter.as_value() != Some(&true),
        condition,
        in_memory_only,
        reevaluate_on_update,
    })
}

pub(super) fn numeric_rank(rank: Option<u64>) -> Option<ProficiencyRank> {
    match rank {
        Some(1) => Some(ProficiencyRank::Trained),
        Some(2) => Some(ProficiencyRank::Expert),
        Some(3) => Some(ProficiencyRank::Master),
        Some(4) => Some(ProficiencyRank::Legendary),
        _ => None,
    }
}

pub(super) fn named_skill(value: &str) -> Option<ProficiencySubject> {
    STANDARD_SKILLS
        .iter()
        .find(|name| name.eq_ignore_ascii_case(value))
        .map(|name| ProficiencySubject::Skill {
            name: (*name).into(),
        })
}
