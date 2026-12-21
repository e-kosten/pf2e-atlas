//! Translate declaration predicates into static route conditions. A roll option
//! test is evidence about the grant check, never evidence that it passed.
use super::{ProficiencySubject, subjects::named_skill};
use crate::source_record::{ItemSourceView, SourceBackedRecord, class_choices};
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition as Condition, GrantComparison, GrantOption,
    UnsupportedGrantReason as Reason,
};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{
        PredicateStatement as Statement, SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaRollOptionSchemaSuboptions as Suboptions, StringOrNumber,
        StringOrNumberOrObject,
    },
};

pub(super) fn interpret(
    rules: &super::RuleInputs<'_>,
    item: ItemSourceView<'_>,
    statements: &[Statement],
    target: Option<&str>,
) -> Condition {
    let record = rules.record;
    let parser = Predicate {
        record,
        item,
        rules,
    };
    let condition = parser.group(
        statements,
        0,
        &mut Walk {
            path: vec![],
            remaining: 256,
        },
    );
    // Only positive, standalone branch tests can inherit an authored grant
    // passage. A negation or an unrelated runtime effect is left intact.
    if let Condition::Test(GuardTest::Unsupported { reason }) = &condition
        && let [Statement::String(option)] = statements
        && let Some(title) =
            target.and_then(|uuid| uuid.strip_prefix("Compendium.pf2e.actionspf2e.Item."))
        && let Some(branch) = super::access::qualification::authored_branch(record, reason, title)
        && let Some((_, value)) = option.split_once(':')
        && let Some(resolved) = branch_option(rules, branch, value)
    {
        return resolved;
    }
    condition
}

/// The source-local identity of a positive guard, excluding captions. A
/// choice includes its entire chain of earlier prompts, from child to root.
#[derive(PartialEq, Eq)]
pub(super) enum Selection<'a> {
    Class(&'a str),
    Junction(&'a str),
    Choice(Vec<(usize, usize, &'a str)>),
}

pub(super) fn selection(mut guard: &Condition, mut before: usize) -> Option<Selection<'_>> {
    if let Condition::Test(GuardTest::Option {
        family,
        value,
        producer: None,
        ..
    }) = guard
    {
        return match family {
            GrantOption::Class => Some(Selection::Class(value)),
            GrantOption::Junction => Some(Selection::Junction(value)),
            _ => None,
        };
    }
    let mut bindings = Vec::new();
    while let Condition::Test(GuardTest::Choice {
        producer,
        option,
        value,
        parent,
        ..
    }) = guard
    {
        if *producer >= before {
            return None;
        }
        bindings.push((*producer, *option, value.as_str()));
        let Some(parent) = parent else {
            return Some(Selection::Choice(bindings));
        };
        before = *producer;
        guard = parent;
    }
    None
}

fn branch_option(
    rules: &super::RuleInputs<'_>,
    branch: super::access::qualification::AuthoredBranch,
    slug: &str,
) -> Option<Condition> {
    use super::access::qualification::AuthoredBranch;
    use atlas_foundry_model::{
        SourceValue,
        generated::{JSONValue, SourceFromSchemaAELikeSchemaMode as Mode},
    };
    let (family, paths): (_, &[&str]) = match branch {
        AuthoredBranch::Evolution => (GrantOption::Evolution, &["flags.system.surki.evolutions"]),
        AuthoredBranch::Enhancement => (
            GrantOption::Enhancement,
            &[
                "flags.system.automaton.enhancements.lesser",
                "flags.system.automaton.enhancements.greater",
            ],
        ),
    };
    let mut matching = None;
    let mut seen = std::collections::BTreeSet::new();
    for (index, rule) in rules.indexed() {
        let RuleSource::ActiveEffectLike(add) = rule else {
            continue;
        };
        if !add
            .path
            .as_value()
            .is_some_and(|path| paths.contains(&path.as_str()))
            || add.mode.as_value() != Some(&Mode::Add)
        {
            continue;
        }
        let Some(JSONValue::Object(SourceValue::Object(fields))) = add.value.as_value() else {
            continue;
        };
        let string = |key: &str| {
            let mut matches = fields.fields().iter().filter(|(name, _)| name == key);
            let (_, SourceValue::String(s)) = matches.next()? else {
                return None;
            };
            matches.next().is_none().then_some(s)
        };
        if string("value")?.as_str() != slug {
            continue;
        }
        if !seen.insert(add.path.as_value()?) {
            return None;
        }
        let label = string("label")?;
        if !class_choices::unconditional(
            &add.ignored,
            &add.predicate,
            &add.requires_equipped,
            &add.requires_investment,
        ) || add.spinoff.as_value().is_some_and(|s| !s.is_empty())
        {
            return None;
        }
        if let Some((_, previous)) = matching {
            if previous != label {
                return None;
            }
        } else {
            matching = Some((index, label))
        }
    }
    let (producer, label) = matching?;
    Some(Condition::Test(GuardTest::Option {
        family,
        value: slug.to_owned(),
        producer: Some(producer),
        label_token: Some(label.clone()),
    }))
}

struct Predicate<'a> {
    record: &'a SourceBackedRecord,
    item: ItemSourceView<'a>,
    rules: &'a super::RuleInputs<'a>,
}

// Producer predicates can reference each other. Bound the total expansion as
// well as its depth so that a branching cycle cannot produce an unbounded tree.
struct Walk {
    path: Vec<usize>,
    remaining: usize,
}

impl Predicate<'_> {
    fn group(&self, statements: &[Statement], depth: usize, walk: &mut Walk) -> Condition {
        if let [statement] = statements {
            return self.parse(statement, depth, walk);
        }
        Condition::All(
            statements
                .iter()
                .map(|s| self.parse(s, depth, walk))
                .collect(),
        )
    }

    fn parse(&self, statement: &Statement, depth: usize, walk: &mut Walk) -> Condition {
        if depth > 24 || walk.remaining == 0 {
            return Condition::Test(GuardTest::Unsupported {
                reason: Reason::PredicateLimit,
            });
        }
        walk.remaining -= 1;
        let mut nested = |s| self.parse(s, depth + 1, walk);
        let comparison = |value: Option<&(String, StringOrNumber)>, op| {
            let Some((key, StringOrNumber::Number(number))) = value else {
                return Condition::Test(GuardTest::Unsupported {
                    reason: Reason::DynamicOperand,
                });
            };
            numeric(key, number.as_u64(), op)
        };
        use GrantComparison::*;
        match statement {
            Statement::String(option) => self.atom(option, depth, walk),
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
            _ => Condition::Test(GuardTest::Unsupported {
                reason: Reason::PredicateOperator,
            }),
        }
    }

    fn atom(&self, option: &str, depth: usize, walk: &mut Walk) -> Condition {
        let item = self.item;
        if let Some((key, n)) = option.rsplit_once(':')
            && (key == "self:level" || key.starts_with("skill:") && key.ends_with(":rank"))
            && let Ok(number) = n.parse::<u64>()
            && number.to_string() == n
        {
            return numeric(key, Some(number), GrantComparison::Exact);
        }
        let (prefix, slug) = option.split_once(':').unwrap_or(("", option));
        match self.choice(option) {
            Ok(Some(binding)) => {
                if walk.path.contains(&binding.producer) {
                    return Condition::Test(GuardTest::Unsupported {
                        reason: Reason::CyclicChoice,
                    });
                }
                walk.path.push(binding.producer);
                let parent = binding
                    .parent
                    .map(|predicate| Box::new(self.group(predicate, depth + 1, walk)));
                walk.path.pop();
                return Condition::Test(GuardTest::Choice {
                    producer: binding.producer,
                    option: binding.option,
                    value: binding.value.to_owned(),
                    label_token: binding.label.map(str::to_owned),
                    label: None,
                    parent,
                });
            }
            Err(reason) => return Condition::Test(GuardTest::Unsupported { reason }),
            Ok(None) => {}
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
                            || variant_membership(self.record, name, selection)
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
            return Condition::Test(GuardTest::Option {
                label_token: None,
                family,
                value: slug.into(),
                producer: None,
            });
        }
        if matches!(prefix, "evolution" | "enhancement") && valid_slug(slug) {
            return Condition::Test(GuardTest::Unsupported {
                reason: if prefix == "evolution" {
                    Reason::EvolutionBranch
                } else {
                    Reason::EnhancementBranch
                },
            });
        }
        if let Some(producer) = self.roll_option(option) {
            return Condition::Test(GuardTest::Option {
                label_token: None,
                family: GrantOption::Runtime,
                value: option.into(),
                producer: Some(producer),
            });
        }
        Condition::Test(GuardTest::Unsupported {
            reason: Reason::RollOption,
        })
    }

    /// Direct roll options name a prompt even when nested prompts share a flag.
    /// An interpolated RollOption is safe only with one writer for its flag.
    fn choice(&self, token: &str) -> Result<Option<Binding<'_>>, Reason> {
        let mut selected = None;
        for (index, source) in self.rules.indexed() {
            let RuleSource::ChoiceSet(choice) = source else {
                continue;
            };
            let value = match &choice.roll_option {
                SourcePresence::Value(prefix) => {
                    let Some(value) = token.strip_prefix(prefix).and_then(|s| s.strip_prefix(':'))
                    else {
                        continue;
                    };
                    value
                }
                SourcePresence::Missing if valid_slug(token) => {
                    let Some(flag) = choice.flag.as_value() else {
                        continue;
                    };
                    let binding = format!("{{item|flags.system.rulesSelections.{flag}}}");
                    if self.roll_option(&binding).is_none() {
                        continue;
                    }
                    if self.rules.prompt(flag).map(|(i, _)| i) != Some(index) {
                        return Err(Reason::AmbiguousFlag);
                    }
                    token
                }
                _ => continue,
            };
            if !valid_slug(value) {
                continue;
            }
            if !class_choices::unconditional(
                &choice.ignored,
                &SourcePresence::Missing,
                &choice.requires_equipped,
                &choice.requires_investment,
            ) || choice.spinoff.as_value().is_some_and(|s| !s.is_empty())
            {
                return Err(Reason::InactiveChoice);
            }
            let Some(Choices::Array(options)) = choice.choices.as_value() else {
                return Err(Reason::DynamicChoice);
            };
            let parent = match &choice.predicate {
                SourcePresence::Missing => None,
                SourcePresence::Value(statements) => {
                    (!statements.is_empty()).then_some(statements.as_slice())
                }
                _ => return Err(Reason::InvalidChoicePredicate),
            };
            for (option, entry) in options.iter().enumerate() {
                let Some(StringOrNumberOrObject::String(literal)) = entry.value.as_value() else {
                    continue;
                };
                if literal != value {
                    continue;
                }
                if selected.is_some() {
                    return Err(Reason::AmbiguousChoice);
                }
                // The entry's own availability test restricts selection. Only the
                // producer predicate determines which prompts precede this one.
                selected = Some(Binding {
                    producer: index,
                    option,
                    value: literal,
                    label: entry.label.as_value().map(String::as_str),
                    parent,
                });
            }
        }
        Ok(selected)
    }

    fn roll_option(&self, token: &str) -> Option<usize> {
        let mut producers = self.rules.indexed().filter_map(|(index, rule)| {
            let RuleSource::RollOption(roll) = rule else {
                return None;
            };
            if roll.ignored.as_value() == Some(&true) {
                return None;
            }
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
}

struct Binding<'a> {
    producer: usize,
    option: usize,
    value: &'a str,
    label: Option<&'a str>,
    parent: Option<&'a [Statement]>,
}

fn numeric(key: &str, value: Option<u64>, comparison: GrantComparison) -> Condition {
    if key == "self:level"
        && let Some(level) = value.and_then(|n| u8::try_from(n).ok())
    {
        return Condition::Test(GuardTest::Level { comparison, level });
    }
    if let Some(slug) = key
        .strip_prefix("skill:")
        .and_then(|s| s.strip_suffix(":rank"))
        && let Some(ProficiencySubject::Skill { name }) = named_skill(slug)
        && name.to_ascii_lowercase() == slug
        && let Some(rank) = value.and_then(atlas_domain::ProficiencyState::from_value)
    {
        return Condition::Test(GuardTest::PriorRank {
            subject: ProficiencySubject::Skill { name },
            comparison,
            rank,
        });
    }
    Condition::Test(GuardTest::Unsupported {
        reason: Reason::NumericOperand,
    })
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

/// Walk the local decisions referenced by a condition, including the
/// availability of nested prompts. A prompt's parent is not a Boolean child
/// of the grant predicate.
pub(super) fn selections<'a>(
    condition: &'a Condition,
    visit: &mut impl FnMut(usize, usize, Option<&'a Condition>),
) {
    condition.visit(&mut String::new(), 0, false, &mut |node, _, _, _| {
        if let Condition::Test(GuardTest::Choice {
            producer,
            option,
            parent,
            ..
        }) = node
        {
            if let Some(parent) = parent {
                selections(parent, visit);
            }
            visit(*producer, *option, parent.as_deref());
        }
    });
}

/// The eligibility of a positively selected option restricts the same
/// branch as the award. Do not promote it to a global condition across
/// alternatives or negation.
pub(super) fn activation(
    rules: &super::RuleInputs<'_>,
    condition: Option<&Condition>,
    before: Option<usize>,
) -> super::qualification::Activation {
    use super::qualification::Activation;
    let Some(predicate) = condition else {
        return Activation::Unconditional;
    };
    let mut required = Vec::new();
    let mut supported = true;
    selections(predicate, &mut |producer, option, _| {
        let Some(literal) = rules
            .literal_options(producer)
            .and_then(|entries| entries.get(option))
            .and_then(|entry| rules.checked_literal(entry))
        else {
            supported = false;
            return;
        };
        supported &= before.is_none_or(|consumer| producer < consumer);
        if let Some(guard) = literal.eligibility {
            required.push(guard);
        }
    });
    if !supported {
        return Activation::Indeterminate;
    }
    if required.is_empty() {
        return Activation::prepare(condition);
    }
    if !matches!(predicate, Condition::Test(GuardTest::Choice { .. })) {
        return Activation::Indeterminate;
    }
    required.push(predicate.clone());
    Activation::prepare(Some(&Condition::All(required)))
}
