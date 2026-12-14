//! Translate declaration predicates into static route conditions. A roll option
//! test is evidence about the grant check, never evidence that it passed.
use super::{
    ProficiencyRank, ProficiencySubject,
    subjects::{named_skill, numeric_rank},
};
use crate::source_record::{ItemSourceView, SourceBackedRecord};
use atlas_foundry_model::{
    RuleSource, SourceContext,
    generated::{
        PredicateStatement as Statement, SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaRollOptionSchemaSuboptions as Suboptions, StringOrNumber,
        StringOrNumberOrObject,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantComparison {
    Exact,
    AtLeast,
    Above,
    Below,
    AtMost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantOption {
    Class,
    Feat,
    Feature,
    Heritage,
    Choice,
    Familiar,
    Junction,
    Runtime,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DeclaredGrantCondition {
    SkillRank {
        skill: String,
        comparison: GrantComparison,
        rank: ProficiencyRank,
    },
    Level {
        comparison: GrantComparison,
        level: u8,
    },
    Option {
        family: GrantOption,
        value: String,
        producer: Option<usize>,
    },
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Unsupported {
        reason: &'static str,
    },
}

use DeclaredGrantCondition as Condition;

pub(super) fn interpret(
    record: &SourceBackedRecord,
    item: ItemSourceView<'_>,
    statements: &[Statement],
) -> Condition {
    if let [statement] = statements {
        return parse(record, item, statement, 0);
    }
    Condition::All(
        statements
            .iter()
            .map(|s| parse(record, item, s, 0))
            .collect(),
    )
}

fn parse(
    record: &SourceBackedRecord,
    item: ItemSourceView<'_>,
    statement: &Statement,
    depth: usize,
) -> Condition {
    if depth > 24 {
        return Condition::Unsupported {
            reason: "predicate_depth",
        };
    }
    let nested = |s| parse(record, item, s, depth + 1);
    let comparison = |value: Option<&(String, StringOrNumber)>, op| {
        let Some((key, StringOrNumber::Number(number))) = value else {
            return Condition::Unsupported {
                reason: "dynamic_operand",
            };
        };
        numeric(key, number.as_u64(), op)
    };
    use GrantComparison::*;
    match statement {
        Statement::String(option) => atom(record, item, option),
        Statement::Conjunction(group)
            if group.additional_fields.fields().is_empty()
                && let Some(children) = group.and.as_value() =>
        {
            Condition::All(children.iter().map(nested).collect())
        }
        Statement::Disjunction(group)
            if group.additional_fields.fields().is_empty()
                && let Some(children) = group.or.as_value() =>
        {
            Condition::Any(children.iter().map(nested).collect())
        }
        Statement::Negation(group)
            if group.additional_fields.fields().is_empty()
                && let Some(child) = group.not.as_value() =>
        {
            Condition::Not(Box::new(nested(child)))
        }
        Statement::JointDenial(group)
            if group.additional_fields.fields().is_empty()
                && let Some(children) = group.nor.as_value() =>
        {
            Condition::Not(Box::new(Condition::Any(
                children.iter().map(nested).collect(),
            )))
        }
        Statement::GreaterThanEqualTo(c) if c.additional_fields.fields().is_empty() => {
            comparison(c.gte.as_value(), AtLeast)
        }
        Statement::GreaterThan(c) if c.additional_fields.fields().is_empty() => {
            comparison(c.gt.as_value(), Above)
        }
        Statement::LessThan(c) if c.additional_fields.fields().is_empty() => {
            comparison(c.lt.as_value(), Below)
        }
        Statement::LessThanEqualTo(c) if c.additional_fields.fields().is_empty() => {
            comparison(c.lte.as_value(), AtMost)
        }
        Statement::EqualTo(c) if c.additional_fields.fields().is_empty() => {
            comparison(c.eq.as_value(), Exact)
        }
        _ => Condition::Unsupported {
            reason: "predicate_operator",
        },
    }
}

fn numeric(key: &str, value: Option<u64>, comparison: GrantComparison) -> Condition {
    if key == "self:level"
        && let Some(level) = value.and_then(|n| u8::try_from(n).ok())
    {
        return Condition::Level { comparison, level };
    }
    if let Some(slug) = key
        .strip_prefix("skill:")
        .and_then(|s| s.strip_suffix(":rank"))
        && let Some(ProficiencySubject::Skill { name }) = named_skill(slug)
        && name.to_ascii_lowercase() == slug
        && let Some(rank) = numeric_rank(value)
    {
        return Condition::SkillRank {
            skill: name,
            comparison,
            rank,
        };
    }
    Condition::Unsupported {
        reason: "numeric_operand",
    }
}

fn atom(record: &SourceBackedRecord, item: ItemSourceView<'_>, option: &str) -> Condition {
    if let Some((key, n)) = option.rsplit_once(':')
        && (key == "self:level" || key.starts_with("skill:") && key.ends_with(":rank"))
        && let Ok(number) = n.parse::<u64>()
        && number.to_string() == n
    {
        return numeric(key, Some(number), GrantComparison::Exact);
    }
    let (prefix, slug) = option.split_once(':').unwrap_or(("", option));
    if let Some((producer, value)) = choice(item, option) {
        return Condition::Option {
            family: GrantOption::Choice,
            value,
            producer: Some(producer),
        };
    }
    let family = match prefix {
        "class" => GrantOption::Class,
        "feature" => GrantOption::Feature,
        "feat" => GrantOption::Feat,
        "heritage" => GrantOption::Heritage,
        "self" if slug == "has-familiar" => GrantOption::Familiar,
        "junction" if slug.ends_with(":skill") => GrantOption::Junction,
        _ => GrantOption::Runtime,
    };
    let scoped = match family {
        GrantOption::Feat if let Some((feat, selection)) = slug.split_once(':') => {
            let subject = crate::source_record::SourceNodeView::Item(item);
            valid_slug(feat)
                && valid_slug(selection)
                && subject.name().value().is_some_and(|name| {
                    crate::source_record::foundry_slug(name) == selection
                        || variant_membership(record, name, selection)
                })
        }
        GrantOption::Junction => slug.strip_suffix(":skill").is_some_and(|element| {
            crate::source_record::SourceNodeView::Item(item)
                .name()
                .value()
                .is_some_and(|name| {
                    crate::source_record::foundry_slug(name) == format!("{element}-gate")
                })
        }),
        _ => valid_slug(slug),
    };
    if family != GrantOption::Runtime && scoped {
        return Condition::Option {
            family,
            value: slug.into(),
            producer: None,
        };
    }
    if matches!(prefix, "evolution" | "enhancement") && valid_slug(slug) {
        return Condition::Unsupported {
            reason: if prefix == "evolution" {
                "evolution_branch"
            } else {
                "enhancement_branch"
            },
        };
    }
    if let Some(producer) = roll_option(item, option) {
        return Condition::Option {
            family: GrantOption::Runtime,
            value: option.into(),
            producer: Some(producer),
        };
    }
    Condition::Unsupported {
        reason: "roll_option",
    }
}

/// A variant can explicitly count as a member of the producer's selection.
fn variant_membership(record: &SourceBackedRecord, name: &str, selection: &str) -> bool {
    let field = crate::source_content::SourceContentLocator {
        record: record.key().clone(),
        owners: vec![],
        field: "/system/description/value".into(),
    };
    let Some(description) = record.authored_content_at(&field).value() else {
        return false;
    };
    let member = selection.replace('-', " ");
    let name = name.to_lowercase();
    description.to_lowercase().contains(&format!(
        "the {name} is a variant of the {member}. if you have the {name}, you count as a member of the {member},"
    ))
}

fn valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Bind an option to the exact producer and a literal choice. The flag alone
/// is not sufficient because nested prompts can reuse it.
fn choice(item: ItemSourceView<'_>, option: &str) -> Option<(usize, String)> {
    let rules = item.rules().value()?;
    let mut matches = rules.iter().enumerate().filter_map(|(index, rule)| {
        if rule.key.as_value()?.as_str() != "ChoiceSet" {
            return None;
        }
        let RuleSource::ChoiceSet(choice) = rule
            .interpret(SourceContext::new(
                "grant",
                "choice",
                format!("/system/rules/{index}"),
            ))
            .ok()?
        else {
            return None;
        };
        if choice.ignored.as_value() == Some(&true) {
            return None;
        }
        let value = if let Some(prefix) = choice.roll_option.as_value() {
            option.strip_prefix(prefix)?.strip_prefix(':')?
        } else {
            let flag = choice.flag.as_value()?;
            let binding = format!("{{item|flags.system.rulesSelections.{flag}}}");
            roll_option(item, &binding)?;
            option
        };
        let Choices::Array(options) = choice.choices.as_value()? else {
            return None;
        };
        let count=options.iter().filter(|entry|{
            matches!(entry.value.as_value(),Some(StringOrNumberOrObject::String(s)) if s==value)
        }).count();
        (count == 1 && valid_slug(value)).then(|| (index, value.to_owned()))
    });
    let selected = matches.next()?;
    matches.next().is_none().then_some(selected)
}

fn roll_option(item: ItemSourceView<'_>, token: &str) -> Option<usize> {
    let rules = item.rules().value()?;
    let mut producers = rules.iter().enumerate().filter_map(|(index, rule)| {
        if rule.key.as_value()?.as_str() != "RollOption" {
            return None;
        }
        let RuleSource::RollOption(roll) = rule
            .interpret(SourceContext::new(
                "grant",
                "option",
                format!("/system/rules/{index}"),
            ))
            .ok()?
        else {
            return None;
        };
        let key = roll.option.as_value()?;
        if key == token {
            return Some(index);
        }
        let value = token.strip_prefix(key)?.strip_prefix(':')?;
        let Suboptions::Array(choices) = roll.suboptions.as_value()? else {
            return None;
        };
        choices
            .iter()
            .any(|entry| entry.value.as_value().is_some_and(|s| s == value))
            .then_some(index)
    });
    let producer = producers.next()?;
    producers.next().is_none().then_some(producer)
}
