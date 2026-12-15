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

#[derive(Debug, PartialEq, Eq)]
pub struct FixedSkillGrant {
    pub field: String,
    pub subject: ProficiencySubject,
    pub rank: ProficiencyRank,
}

pub fn fixed_skill_grants(record: &SourceBackedRecord) -> Vec<FixedSkillGrant> {
    skill_grants_at_award(record, &[])
}

pub fn skill_grants_at_award(
    record: &SourceBackedRecord,
    choices: &[atlas_domain::GrantChoice],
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
            if rule.mode.as_value() != Some(&Mode::Upgrade)
                || rule.spinoff.as_value().is_some_and(|slug| !slug.is_empty())
                || !class_choices::unconditional(
                    &rule.ignored,
                    &rule.predicate,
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
            let Some(subject) = rule.path.as_value().and_then(|path| {
                let value = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
                named_skill(value).or_else(|| {
                    super::awards::grants_selected_skill(item, index, value, choices).then_some(
                        ProficiencySubject::SkillGroup {
                            group: atlas_domain::SkillGroup::AnySkill,
                        },
                    )
                })
            }) else {
                continue;
            };
            let Some(JSONValue::Number(rank)) = rule.value.as_value() else {
                continue;
            };
            let Some(rank) = numeric_rank(rank.as_u64()) else {
                continue;
            };
            grants.push(FixedSkillGrant {
                field,
                subject,
                rank,
            });
        }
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
    pub allow_duplicate: Option<bool>,
    pub choices: Vec<atlas_domain::GrantChoice>,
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
        SourcePresence::Value(statements) => Some(interpret(record, item, statements)),
        _ => return None,
    };
    let duplicate = flag(&grant.allow_duplicate)?.unwrap_or(true);
    let choices = grant
        .preselect_choices
        .as_value()
        .map(|map| super::awards::selections(item, index, &map.entries))
        .unwrap_or_default();
    Some(CheckedDeclaredGrant {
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
