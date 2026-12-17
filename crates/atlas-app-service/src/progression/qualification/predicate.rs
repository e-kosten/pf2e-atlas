pub(in crate::progression) mod choice_labels;
use super::{Comparison, Expression, Timing};
use atlas_domain::{GrantOption as OptionKind, ProficiencyRank, ProficiencySubject};

pub(super) fn project(mut expression: Expression) -> Expression {
    fn enrich(expr: &mut Expression) {
        match expr {
            Expression::All { children } | Expression::Any { children } => {
                children.iter_mut().for_each(enrich);
            }
            Expression::Not { child } => enrich(child),
            Expression::Choice {
                label,
                label_token,
                parent,
                ..
            } => {
                *label = label_token
                    .as_deref()
                    .and_then(choice_labels::label)
                    .map(str::to_owned);
                if let Some(parent) = parent {
                    enrich(parent);
                }
            }
            Expression::SkillRank { .. }
            | Expression::Level { .. }
            | Expression::Option { .. }
            | Expression::Unsupported { .. } => {}
        }
    }
    enrich(&mut expression);
    expression
}

fn comparator(op: Comparison) -> &'static str {
    match op {
        Comparison::Exact => "exactly ",
        Comparison::AtLeast => "at least ",
        Comparison::Above => "above ",
        Comparison::Below => "below ",
        Comparison::AtMost => "at most ",
    }
}
pub(in crate::progression) fn label(value: &str) -> String {
    value
        .split(':')
        .map(|part| {
            part.split('-')
                .map(|word| {
                    let mut chars = word.chars();
                    chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().to_string() + chars.as_str()
                    })
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}
// Only a chain of single positive bindings is a breadcrumb. A group or a
// negation stays in the typed predicate for the source reader.
fn choice_path(expr: &Expression) -> Option<String> {
    let Expression::Choice {
        label: Some(label),
        parent,
        ..
    } = expr
    else {
        return None;
    };
    let label = if label.ends_with(['.', '!', '?']) {
        format!("“{label}”")
    } else {
        label.clone()
    };
    match parent.as_deref() {
        None => Some(label),
        Some(previous) => Some(format!("{} → {label}", choice_path(previous)?)),
    }
}

pub(super) fn text(expr: &Expression, timing: Timing) -> Option<String> {
    let selected = |path: String| match timing {
        Timing::Rechecked => format!("you have {path} selected"),
        _ => format!("you choose {path}"),
    };
    match expr {
        Expression::Level { level, comparison } => {
            Some(format!("{}level {level}", comparator(*comparison)))
        }
        Expression::SkillRank {
            skill,
            rank,
            comparison,
        } => {
            let prefix = if rank.earned() == Some(ProficiencyRank::Legendary)
                && *comparison == Comparison::Exact
            {
                ""
            } else {
                comparator(*comparison)
            };
            Some(format!(
                "{prefix}{} in {skill}",
                rank.earned()
                    .map(super::super::proficiency_rank_label)
                    .unwrap_or("Untrained")
            ))
        }
        Expression::Choice { .. } => Some(selected(choice_path(expr)?)),
        Expression::Option {
            value,
            family,
            label_token,
            ..
        } => {
            if *family == OptionKind::Feat
                && let Some((feat, selection)) = value.split_once(':')
            {
                return Some(format!(
                    "you chose {} through {}",
                    label(selection),
                    label(feat)
                ));
            }
            if *family == OptionKind::Junction
                && let Some(element) = value.strip_suffix(":skill")
            {
                return Some(format!("you select the {} skill junction", label(element)));
            }
            let value = label(value);
            Some(match family {
                OptionKind::Class => format!("your class is {value}"),
                OptionKind::Feat => format!("you have the {value} feat"),
                OptionKind::Feature => format!("you have the {value} feature"),
                OptionKind::Heritage => format!("your heritage is {value}"),
                OptionKind::Familiar => "you have a familiar".into(),
                OptionKind::Junction => format!("you select the {value} junction"),
                OptionKind::Evolution | OptionKind::Enhancement => {
                    let caption = choice_labels::label(label_token.as_deref()?)?;
                    let branch = if *family == OptionKind::Evolution {
                        "evolution"
                    } else {
                        "enhancement"
                    };
                    format!("you have the {caption} {branch}")
                }
                OptionKind::Runtime => return None,
            })
        }
        Expression::All { children } | Expression::Any { children } if !children.is_empty() => {
            let op = if matches!(expr, Expression::All { .. }) {
                " and "
            } else {
                " or "
            };
            if children
                .iter()
                .all(|child| matches!(child, Expression::Choice { .. }))
            {
                let choices = children
                    .iter()
                    .map(choice_path)
                    .collect::<Option<Vec<_>>>()?;
                return Some(selected(choices.join(op)));
            }
            let parts = children
                .iter()
                .map(|child| {
                    let text = text(child, timing)?;
                    Some(
                        if matches!(child, Expression::All { .. } | Expression::Any { .. }) {
                            format!("({text})")
                        } else {
                            text
                        },
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            Some(parts.join(op))
        }
        Expression::Not { child } => Some(format!("not ({})", text(child, timing)?)),
        _ => None,
    }
}

pub(super) fn description(expr: &Expression, timing: Timing) -> Option<String> {
    let condition = match expr {
        Expression::Not { child } => {
            let clause = text(child, timing)?;
            match child.as_ref() {
                Expression::All { .. } | Expression::Any { .. } | Expression::Not { .. } => {
                    format!("unless ({clause})")
                }
                _ => format!("unless {clause}"),
            }
        }
        _ => text(expr, timing)?,
    };
    let prefix = match (timing, expr) {
        (Timing::Unresolved, _) => "Grant condition ·",
        (_, Expression::Not { .. }) => "Granted",
        (
            Timing::Rechecked,
            Expression::SkillRank {
                rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
                comparison: Comparison::Exact,
                ..
            },
        ) => "Granted at",
        (
            Timing::Rechecked,
            Expression::SkillRank {
                comparison: Comparison::AtLeast,
                ..
            }
            | Expression::Level {
                comparison: Comparison::AtLeast,
                ..
            },
        ) => "Granted when you reach",
        (Timing::Rechecked, Expression::SkillRank { .. } | Expression::Level { .. }) => {
            "Grant condition ·"
        }
        (Timing::OnGrant, Expression::SkillRank { .. } | Expression::Level { .. }) => {
            "Required when granted ·"
        }
        (Timing::Rechecked, _) => "Granted while",
        _ => "Granted if",
    };
    Some(format!("{prefix} {condition}"))
}

// A malformed or contradictory guard cannot establish any prerequisite.
pub(super) fn consistent(expr: &Expression) -> bool {
    permits_entry(expr, &[])
}

pub(super) fn permits_entry(expr: &Expression, provider: &[super::Requirement]) -> bool {
    check_branch(vec![expr], &mut Vec::new(), provider, &mut 256)
}

// Skill requirements are lower bounds. A single assignment using the highest
// permitted rank for each skill satisfies every satisfiable lower bound at
// once. Evaluating the intact tree preserves alternatives without expanding
// products of branches. Unknown operands cannot justify an extra deduction.
fn compatible(
    node: &super::Requirement,
    ceilings: &std::collections::BTreeMap<&str, u8>,
    budget: &mut usize,
) -> bool {
    use atlas_app_model::ProgressionRequirementBody as Body;
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match &node.body {
        Body::AllOf { children } => {
            !children.is_empty()
                && children
                    .iter()
                    .all(|child| compatible(child, ceilings, budget))
        }
        Body::AnyOf { children } => children
            .iter()
            .any(|child| compatible(child, ceilings, budget)),
        Body::Proficiency {
            subject: ProficiencySubject::Skill { name },
            minimum,
            ..
        } => ceilings
            .get(name.as_str())
            .is_none_or(|rank| *rank >= minimum.value()),
        Body::AttributeMinimum { .. } => true,
        Body::Record { qualification, .. } => qualification.is_identity(),
        _ => false,
    }
}

// Check alternatives under the same enclosing conditions. Refuse to prove
// anything from an over-budget expression or an unsupported negated group.
fn check_branch<'a>(
    mut pending: Vec<&'a Expression>,
    facts: &mut Vec<(&'a Expression, bool)>,
    provider: &[super::Requirement],
    budget: &mut usize,
) -> bool {
    while let Some(expr) = pending.pop() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        match expr {
            Expression::All { children } if !children.is_empty() && children.len() <= *budget => {
                pending.extend(children)
            }
            Expression::Any { children } if !children.is_empty() && children.len() <= *budget => {
                return children.iter().all(|child| {
                    let mut branch = pending.clone();
                    branch.push(child);
                    check_branch(branch, &mut facts.clone(), provider, budget)
                });
            }
            _ => {
                let (atom, negative) = match expr {
                    Expression::Not { child } => (child.as_ref(), true),
                    _ => (expr, false),
                };
                match atom {
                    Expression::Choice { parent, .. } => {
                        // Selecting a child requires its ancestors to be compatible
                        // in this branch. Excluding it says nothing about them.
                        // These checks stay local and never enter the proof tree.
                        let mut guard = parent.as_deref();
                        while let Some(binding) = guard {
                            let Expression::Choice { parent, .. } = binding else {
                                return false;
                            };
                            if !negative {
                                facts.push((binding, false));
                            }
                            guard = parent.as_deref();
                        }
                    }
                    Expression::SkillRank { .. }
                    | Expression::Level { .. }
                    | Expression::Option { .. } => {}
                    _ => return false,
                }
                facts.push((atom, negative));
            }
        }
    }
    let matches = |candidate: u8, op: Comparison, value: u8| match op {
        Comparison::Exact => candidate == value,
        Comparison::AtLeast => candidate >= value,
        Comparison::Above => candidate > value,
        Comparison::Below => candidate < value,
        Comparison::AtMost => candidate <= value,
    };
    let mut ceilings = std::collections::BTreeMap::new();
    let consistent = facts.iter().all(|(atom, negative)| match atom {
        Expression::SkillRank { skill, .. } => {
            // Intersect all comparisons, including exclusions, before testing
            // the provider.
            if ceilings.contains_key(skill.as_str()) {
                return true;
            }
            let highest = (0..=4).rev().find(|&n| {
                facts.iter().all(|(test, neg)| match test {
                    Expression::SkillRank {
                        skill: other,
                        rank,
                        comparison,
                    } if skill == other => matches(n, *comparison, rank.value()) != *neg,
                    _ => true,
                })
            });
            if let Some(n) = highest {
                ceilings.insert(skill.as_str(), n);
                true
            } else {
                false
            }
        }
        Expression::Level { .. } => (0..=u8::MAX).any(|n| {
            facts.iter().all(|(test, neg)| match test {
                Expression::Level { level, comparison } => matches(n, *comparison, *level) != *neg,
                _ => true,
            })
        }),
        Expression::Option { family, .. } => facts.iter().all(|(other, neg)| {
            if other == atom {
                return neg == negative;
            }
            *negative
                || *neg
                || !matches!(other, Expression::Option { family: kind, .. }
                if kind == family && matches!(kind, OptionKind::Class | OptionKind::Heritage))
        }),
        Expression::Choice {
            producer, option, ..
        } => facts.iter().all(|(other, neg)| match other {
            Expression::Choice {
                producer: source,
                option: value,
                ..
            } if producer == source => {
                if option == value {
                    neg == negative
                } else {
                    *negative || *neg
                }
            }
            _ => true,
        }),
        _ => false,
    });
    consistent
        && (ceilings.is_empty()
            || provider
                .iter()
                .all(|node| compatible(node, &ceilings, budget)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_contradictions_do_not_establish_a_skill() {
        let skill = Expression::SkillRank {
            skill: "Society".into(),
            rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
            comparison: Comparison::AtLeast,
        };
        let impossible = Expression::All {
            children: vec![
                skill,
                Expression::Level {
                    level: 12,
                    comparison: Comparison::Above,
                },
                Expression::All {
                    children: vec![Expression::Level {
                        level: 8,
                        comparison: Comparison::Below,
                    }],
                },
            ],
        };
        assert!(!consistent(&impossible));
    }

    #[test]
    fn rank_constraints_keep_exact_and_minimum_bounds_distinct() {
        let exact = |rank| Expression::SkillRank {
            skill: "Intimidation".into(),
            rank: atlas_domain::ProficiencyState::Ranked(rank),
            comparison: Comparison::Exact,
        };
        let master = exact(ProficiencyRank::Master);
        let legendary = exact(ProficiencyRank::Legendary);
        assert_eq!(
            description(&master, Timing::OnGrant).unwrap(),
            "Required when granted · exactly Master in Intimidation"
        );
        assert_eq!(
            description(
                &Expression::SkillRank {
                    skill: "Intimidation".into(),
                    rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Master),
                    comparison: Comparison::AtLeast,
                },
                Timing::OnGrant
            )
            .unwrap(),
            "Required when granted · at least Master in Intimidation"
        );
        assert_eq!(
            description(&legendary, Timing::Rechecked).unwrap(),
            "Granted at Legendary in Intimidation"
        );
        let either = Expression::Any {
            children: vec![master.clone(), legendary.clone()],
        };
        assert!(consistent(&either));
        assert!(!consistent(&Expression::All {
            children: vec![master.clone(), legendary]
        }));
        assert!(!consistent(&Expression::All {
            children: vec![
                master.clone(),
                Expression::Not {
                    child: Box::new(master)
                }
            ]
        }));
    }

    fn choice(producer: usize, token: &str, parent: Option<Expression>) -> Expression {
        Expression::Choice {
            producer,
            option: 0,
            value: "same".into(),
            label_token: Some(token.to_owned()),
            label: None,
            parent: parent.map(Box::new),
        }
    }

    #[test]
    fn choice_text_tracks_checked_labels_and_preserves_boolean_scope() {
        let family = choice(
            1,
            "PF2E.SpecificRule.SeasonOfGhosts.Background.Family",
            None,
        );
        let typical = choice(
            2,
            "PF2E.SpecificRule.SeasonOfGhosts.Background.Typical",
            Some(family),
        );
        let no_adjustment = choice(
            1,
            "PF2E.SpecificRule.SeasonOfGhosts.Background.NoAdjustment",
            None,
        );
        let expr = project(Expression::Any {
            children: vec![no_adjustment, typical],
        });
        assert_eq!(
            description(&expr, Timing::OnGrant).unwrap(),
            "Granted if you choose No Adjustment or Family → Typical"
        );
        let attack = choice(2, "PF2E.Check.Result.Degree.Attack.success", None);
        let check = choice(3, "PF2E.Check.Result.Degree.Check.success", None);
        let portal = choice(
            4,
            "PF2E.SpecificRule.Kineticist.KineticGate.ExpandThePortal.Label",
            None,
        );
        let mixed = project(Expression::All {
            children: vec![
                Expression::Any {
                    children: vec![attack, check],
                },
                portal,
            ],
        });
        assert!(consistent(&mixed));
        assert_eq!(
            description(&mixed, Timing::OnGrant).unwrap(),
            "Granted if (you choose Hit or Success) and you choose Expand the Portal"
        );
    }

    #[test]
    fn nested_selections_must_agree_with_other_prompts_and_exclusions() {
        let family = project(choice(1, "Family", None));
        let mut none = project(choice(1, "No Adjustment", None));
        if let Expression::Choice { option, .. } = &mut none {
            *option = 1;
        }
        let typical = project(choice(2, "Typical", Some(choice(1, "Family", None))));
        let another = Expression::Choice {
            producer: 3,
            option: 0,
            value: "child".into(),
            label_token: None,
            label: None,
            parent: Some(Box::new(none.clone())),
        };
        let negate = |expr| Expression::Not {
            child: Box::new(expr),
        };
        let with_skill = |one, two| Expression::All {
            children: vec![
                one,
                two,
                Expression::SkillRank {
                    skill: "Society".into(),
                    comparison: Comparison::AtLeast,
                    rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
                },
            ],
        };
        assert!(!consistent(&with_skill(none.clone(), typical.clone())));
        assert!(!consistent(&with_skill(
            typical.clone(),
            negate(family.clone())
        )));
        assert!(!consistent(&with_skill(another, typical.clone())));
        assert!(consistent(&with_skill(family, typical.clone())));
        assert!(consistent(&with_skill(
            negate(none.clone()),
            typical.clone()
        )));
        assert!(consistent(&with_skill(
            none.clone(),
            negate(typical.clone())
        )));
        assert!(consistent(&Expression::Any {
            children: vec![none, typical]
        }));
    }

    #[test]
    fn negated_groups_and_negated_branches_have_distinct_scope() {
        let x = || choice(1, "One", None);
        let y = || choice(2, "Two", None);
        let negate = |expr| Expression::Not {
            child: Box::new(expr),
        };
        let show = |expr| description(&project(expr), Timing::OnGrant).unwrap();
        assert_eq!(show(negate(x())), "Granted unless you choose One");
        assert_eq!(
            show(negate(Expression::All {
                children: vec![x(), y()]
            })),
            "Granted unless (you choose One and Two)"
        );
        assert_eq!(
            show(Expression::All {
                children: vec![negate(x()), y()]
            }),
            "Granted if not (you choose One) and you choose Two"
        );
        assert_eq!(
            show(Expression::Any {
                children: vec![
                    x(),
                    negate(Expression::All {
                        children: vec![x(), y()]
                    })
                ]
            }),
            "Granted if you choose One or not (you choose One and Two)"
        );
    }

    #[test]
    fn unsupported_paths_keep_the_source_identity_without_a_label_guess() {
        let unknown = project(choice(1, "PF2E.Unknown", None));
        assert!(
            matches!(&unknown, Expression::Choice {label:None,label_token:Some(key),..} if key=="PF2E.Unknown")
        );
        assert_eq!(description(&unknown, Timing::OnGrant), None);
        let scoped = project(choice(
            1,
            "Child",
            Some(Expression::Not {
                child: Box::new(choice(0, "Parent", None)),
            }),
        ));
        assert_eq!(description(&scoped, Timing::OnGrant), None);
        assert!(!consistent(&scoped));
        let literal = project(choice(1, "Keep it", None));
        assert_eq!(
            description(&literal, Timing::Rechecked).unwrap(),
            "Granted while you have Keep it selected"
        );
    }
}
