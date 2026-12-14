use super::{Comparison, Condition, Expression, Timing, occurrence};
use atlas_app_model::{ProgressionGrantOption as OptionKind, ProgressionRank};
use atlas_record::progression::{DeclaredGrantCondition as Input, GrantComparison, GrantOption};

fn comparison(op: GrantComparison) -> Comparison {
    match op {
        GrantComparison::Exact => Comparison::Exact,
        GrantComparison::AtLeast => Comparison::AtLeast,
        GrantComparison::Above => Comparison::Above,
        GrantComparison::Below => Comparison::Below,
        GrantComparison::AtMost => Comparison::AtMost,
    }
}
pub(super) fn project(input: Input) -> Expression {
    match input {
        Input::All(values) => Expression::All {
            children: values.into_iter().map(project).collect(),
        },
        Input::Any(values) => Expression::Any {
            children: values.into_iter().map(project).collect(),
        },
        Input::Not(value) => Expression::Not {
            child: Box::new(project(*value)),
        },
        Input::SkillRank {
            skill,
            comparison: op,
            rank,
        } => Expression::SkillRank {
            skill,
            comparison: comparison(op),
            rank: occurrence::rank(rank),
        },
        Input::Level {
            level,
            comparison: op,
        } => Expression::Level {
            level,
            comparison: comparison(op),
        },
        Input::Option {
            family,
            value,
            producer,
        } => Expression::Option {
            value,
            producer,
            family: match family {
                GrantOption::Class => OptionKind::Class,
                GrantOption::Feat => OptionKind::Feat,
                GrantOption::Feature => OptionKind::Feature,
                GrantOption::Heritage => OptionKind::Heritage,
                GrantOption::Familiar => OptionKind::Familiar,
                GrantOption::Choice => OptionKind::Choice,
                GrantOption::Junction => OptionKind::Junction,
                GrantOption::Runtime => OptionKind::Runtime,
            },
        },
        Input::Unsupported { reason } => Expression::Unsupported {
            reason: reason.into(),
        },
    }
}

pub(super) fn legacy(expr: &Expression) -> Condition {
    match expr {
        Expression::SkillRank {
            skill,
            rank,
            comparison,
        } if *comparison == Comparison::AtLeast
            || (*comparison == Comparison::Exact && *rank == ProgressionRank::Legendary) =>
        {
            Condition::SkillRank {
                skill: skill.clone(),
                minimum: *rank,
            }
        }
        _ => Condition::Unmodeled {},
    }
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
fn label(value: &str) -> String {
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
fn text(expr: &Expression) -> Option<String> {
    match expr {
        Expression::Level { level, comparison } => {
            Some(format!("{}level {level}", comparator(*comparison)))
        }
        Expression::SkillRank {
            skill,
            rank,
            comparison,
        } => {
            let prefix = if *rank == ProgressionRank::Legendary && *comparison == Comparison::Exact
            {
                ""
            } else {
                comparator(*comparison)
            };
            Some(format!("{prefix}{} in {skill}", label(rank.as_str())))
        }
        Expression::Option { value, family, .. } => {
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
            if *family == OptionKind::Choice && value == "granted" {
                return Some("you choose to receive the item".into());
            }
            let value = label(value);
            Some(match family {
                OptionKind::Class => format!("your class is {value}"),
                OptionKind::Feat => format!("you have the {value} feat"),
                OptionKind::Feature => format!("you have the {value} feature"),
                OptionKind::Heritage => format!("your heritage is {value}"),
                OptionKind::Familiar => "you have a familiar".into(),
                OptionKind::Choice => format!("you select {value}"),
                OptionKind::Junction => format!("you select the {value} junction"),
                OptionKind::Runtime => return None,
            })
        }
        Expression::All { children } | Expression::Any { children } if !children.is_empty() => {
            let op = if matches!(expr, Expression::All { .. }) {
                " and "
            } else {
                " or "
            };
            let parts = children
                .iter()
                .map(|child| {
                    let text = text(child)?;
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
        Expression::Not { child } => Some(format!("unless {}", text(child)?)),
        _ => None,
    }
}

pub(super) fn description(expr: &Expression, timing: Timing) -> Option<String> {
    let condition = text(expr)?;
    let prefix = match (timing, expr) {
        (Timing::Unresolved, _) => "Grant condition ·",
        (_, Expression::Not { .. }) => "Granted",
        (
            Timing::Rechecked,
            Expression::SkillRank {
                rank: ProgressionRank::Legendary,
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

fn skill_floor(node: &super::Requirement, skill: &str) -> u8 {
    let floors = node.children.iter().map(|child| skill_floor(child, skill));
    match node.kind {
        super::Kind::AllOf => floors.max().unwrap_or(0),
        super::Kind::AnyOf => floors.min().unwrap_or(0),
        _ => match &node.fact {
            Some(super::Fact::Proficiency {
                subject: super::ProgressionProficiencySubjectView::Skill { name },
                minimum,
                ..
            }) if name == skill => *minimum as u8 + 1,
            _ => 0,
        },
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
            Expression::Not { child }
                if matches!(
                    **child,
                    Expression::SkillRank { .. }
                        | Expression::Level { .. }
                        | Expression::Option { .. }
                ) =>
            {
                facts.push((child, true))
            }
            Expression::Level { .. } | Expression::SkillRank { .. } | Expression::Option { .. } => {
                facts.push((expr, false))
            }
            _ => return false,
        }
    }
    let matches = |candidate: u8, op: Comparison, value: u8| match op {
        Comparison::Exact => candidate == value,
        Comparison::AtLeast => candidate >= value,
        Comparison::Above => candidate > value,
        Comparison::Below => candidate < value,
        Comparison::AtMost => candidate <= value,
    };
    facts.iter().all(|(atom,negative)| match atom {
        Expression::SkillRank{skill,..}=>{
            let minimum=provider.iter().map(|premise|skill_floor(premise,skill)).max().unwrap_or(0);
            (minimum..=4).any(|n|facts.iter().all(|(test,neg)|match test {
                Expression::SkillRank{skill:other,rank,comparison} if skill==other=>matches(n,*comparison,*rank as u8+1)!=*neg,
                _=>true
            }))
        }
        Expression::Level{..}=>(0..=u8::MAX).any(|n|facts.iter().all(|(test,neg)|match test {
            Expression::Level{level,comparison}=>matches(n,*comparison,*level)!=*neg,
            _=>true
        })),
        Expression::Option{family,producer,..}=>facts.iter().all(|(other,neg)|{
            if other==atom {return neg==negative;}
            *negative || *neg || !matches!(other,Expression::Option{family:kind,producer:source,..} if kind==family && (matches!(kind,OptionKind::Class|OptionKind::Heritage) || (matches!(kind,OptionKind::Choice) && producer==source)))
        }),
        _=>false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_contradictions_do_not_establish_a_skill() {
        let skill = Expression::SkillRank {
            skill: "Society".into(),
            rank: ProgressionRank::Trained,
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
    fn rank_constraints_keep_their_bounds_and_legacy_meaning() {
        let exact = |rank| Expression::SkillRank {
            skill: "Intimidation".into(),
            rank,
            comparison: Comparison::Exact,
        };
        let master = exact(ProgressionRank::Master);
        let legendary = exact(ProgressionRank::Legendary);
        assert!(matches!(legacy(&master), Condition::Unmodeled {}));
        assert!(matches!(
            legacy(&legendary),
            Condition::SkillRank {
                minimum: ProgressionRank::Legendary,
                ..
            }
        ));
        assert_eq!(
            description(&legendary, Timing::Rechecked).unwrap(),
            "Granted at Legendary in Intimidation"
        );
        let either = Expression::Any {
            children: vec![master.clone(), legendary.clone()],
        };
        assert!(consistent(&either));
        assert!(matches!(legacy(&either), Condition::Unmodeled {}));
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
}
