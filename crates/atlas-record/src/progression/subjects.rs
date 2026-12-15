use super::grant_predicate::interpret;
use super::{
    BuildCondition, BuildFact, PrerequisiteExpression, ProficiencyRank, ProficiencySubject,
    STANDARD_SKILLS, SelectionRequirement,
};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{CompanionCapability, GrantExpression, RecordKey, UnsupportedGrantReason};
use atlas_foundry_model::{
    RuleSource, SourceContext, SourcePresence,
    generated::{
        JSONValue, SourceFromSchemaAELikeSchemaMode as Mode,
        SourceFromSchemaAELikeSchemaPhase as Phase,
    },
};
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub enum ProgressionSubject<'a> {
    Record(&'a RecordKey),
    Requirement(String),
}

impl PrerequisiteExpression {
    /// Groups and unresolved prose keep their identity within the owning expression.
    pub fn progression_subject(
        &self,
        owner: &RecordKey,
    ) -> Result<Option<ProgressionSubject<'_>>, serde_json::Error> {
        use PrerequisiteExpression as Expr;
        match self {
            Expr::AllOf { .. } | Expr::AnyOf { .. } | Expr::Unresolved { .. } => Ok(None),
            Expr::Record { record_key, .. } => Ok(Some(ProgressionSubject::Record(record_key))),
            _ => {
                let mut value = serde_json::to_value(self)?;
                semantic_fields(&mut value);
                if let Expr::BuildCondition { condition, .. } = self
                    && requires_owner(condition)
                    && let Value::Object(fields) = &mut value
                {
                    fields.insert("context_owner".into(), Value::String(owner.to_string()));
                }
                Ok(Some(ProgressionSubject::Requirement(
                    serde_json::to_string(&value)?,
                )))
            }
        }
    }
}

pub fn skill_rank_subject_key(
    subject: ProficiencySubject,
    minimum: ProficiencyRank,
) -> Result<String, serde_json::Error> {
    let mut value = serde_json::to_value(PrerequisiteExpression::Proficiency { subject, minimum })?;
    semantic_fields(&mut value);
    serde_json::to_string(&value)
}

pub fn companion_subject_key(capability: CompanionCapability) -> Result<String, serde_json::Error> {
    let mut value = serde_json::to_value(PrerequisiteExpression::Companion {
        capability,
        label: String::new(),
    })?;
    semantic_fields(&mut value);
    serde_json::to_string(&value)
}

fn semantic_fields(value: &mut Value) {
    if let Value::Object(fields) = value {
        for metadata in ["label", "name_range", "operand_range", "text_range"] {
            fields.remove(metadata);
        }
        if fields.contains_key("record_key") {
            fields.remove("name");
        }
        for (key, value) in fields {
            semantic_fields(value);
            if let Value::Array(items) = value {
                for item in &mut *items {
                    semantic_fields(item);
                }
                if matches!(
                    key.as_str(),
                    "any_of"
                        | "traditions"
                        | "accepted_philosophies"
                        | "traits"
                        | "options"
                        | "bases"
                        | "groups"
                ) {
                    items.sort_by_cached_key(Value::to_string);
                    items.dedup();
                }
            }
        }
    }
}

fn requires_owner(condition: &BuildCondition) -> bool {
    matches!(
        condition,
        BuildCondition::Selection(SelectionRequirement::KineticElementCount { .. })
            | BuildCondition::Fact(BuildFact::Count {
                subjects: super::CountedBuildFacts::OtherArchetypeClassFeats { .. },
                ..
            })
    )
}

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

#[derive(Default, Clone)]
pub struct AwardSkills {
    pub fixed: Vec<FixedSkillGrant>,
    pub choices: Vec<SkillChoiceGrant>,
}

pub fn fixed_skill_grants(record: &SourceBackedRecord) -> Vec<FixedSkillGrant> {
    skill_grants(record, None, None, None)
}

pub fn skill_grants_at_award(record: &SourceBackedRecord, before: Option<usize>) -> AwardSkills {
    let mut choices = Vec::new();
    let fixed = skill_grants(record, Some(&mut choices), before, None);
    AwardSkills { fixed, choices }
}

/// For a rechecked grant only an upgrade active under the very same
/// selection can establish training. Acquisition facts do not carry over.
pub fn skill_grants_while_selected(
    record: &SourceBackedRecord,
    condition: &GrantExpression,
) -> Vec<FixedSkillGrant> {
    let GrantExpression::Option {
        family: atlas_domain::GrantOption::Junction,
        value,
        ..
    } = condition
    else {
        return Vec::new();
    };
    skill_grants(record, None, None, Some(&format!("junction:{value}")))
}

fn skill_grants(
    record: &SourceBackedRecord,
    mut choices: Option<&mut Vec<SkillChoiceGrant>>,
    before: Option<usize>,
    while_selected: Option<&str>,
) -> Vec<FixedSkillGrant> {
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return Vec::new();
    };
    // Foundry gates physical-item rules on carry state even with equip and invest flags disabled.
    if item.is_physical() {
        return Vec::new();
    }
    let mut grants = Vec::new();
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
            let predicate = if let Some(expected) = while_selected {
                if !matches!(rule.predicate.as_value().map(Vec::as_slice),Some([atlas_foundry_model::generated::PredicateStatement::String(actual)]) if actual==expected)
                {
                    continue;
                }
                &SourcePresence::Missing
            } else {
                &rule.predicate
            };
            if rule.mode.as_value() != Some(&Mode::Upgrade)
                || rule.spinoff.as_value().is_some_and(|slug| !slug.is_empty())
                || !class_choices::unconditional(
                    &rule.ignored,
                    predicate,
                    &rule.requires_equipped,
                    &rule.requires_investment,
                )
                || !matches!(
                    rule.phase,
                    SourcePresence::Missing
                        | SourcePresence::Value(Phase::ApplyAEs | Phase::BeforeDerived)
                )
            {
                continue;
            }
            let Some(binding) = rule
                .path
                .as_value()
                .and_then(|path| path.strip_prefix("system.skills.")?.strip_suffix(".rank"))
            else {
                continue;
            };
            let Some(JSONValue::Number(rank)) = rule.value.as_value() else {
                continue;
            };
            let Some(rank) = numeric_rank(rank.as_u64()) else {
                continue;
            };
            // Fixed co-awards are simultaneous. A dynamic binding must already
            // exist when the rule that consumes it is reached.
            if let Some(subject) = named_skill(binding) {
                grants.push(FixedSkillGrant {
                    field,
                    subject,
                    rank,
                });
            } else if let Some(choices) = choices.as_deref_mut()
                && before.is_none_or(|award| index < award)
                && let Some((producer, values)) = super::awards::producer(item, index, binding)
                && let Some(options) = values
                    .iter()
                    .map(|s| named_skill(s))
                    .collect::<Option<Vec<_>>>()
                && !options.is_empty()
            {
                choices.push(SkillChoiceGrant {
                    producer,
                    options,
                    rank,
                    field,
                });
            }
        }
    }
    if while_selected.is_some() {
        return grants;
    }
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
    grants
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
