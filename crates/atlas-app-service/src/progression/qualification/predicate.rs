use atlas_domain::GuardTest;
pub(in crate::progression) mod choice_labels;
use super::{Comparison, Expression, Timing};
use atlas_domain::{GrantOption as OptionKind, ProficiencyRank};

pub(super) fn project(mut expression: Expression) -> Expression {
    fn enrich(expr: &mut Expression) {
        match expr {
            Expression::All(children) | Expression::Any(children) => {
                children.iter_mut().for_each(enrich);
            }
            Expression::Not(child) => enrich(child),
            Expression::Test(GuardTest::Choice {
                label,
                label_token,
                parent,
                ..
            }) => {
                if let Some(token) = label_token {
                    *label = choice_labels::label(token).map(str::to_owned);
                }
                if let Some(parent) = parent {
                    enrich(parent);
                }
            }
            Expression::Test(_) => {}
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
    let Expression::Test(GuardTest::Choice {
        label: Some(label),
        parent,
        ..
    }) = expr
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
        Expression::Test(GuardTest::Level { level, comparison }) => {
            Some(format!("{}level {level}", comparator(*comparison)))
        }
        Expression::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { name: skill },
            rank,
            comparison,
        }) => {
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
        Expression::Test(GuardTest::Choice { .. }) => Some(selected(choice_path(expr)?)),
        Expression::Test(GuardTest::Capability {
            test: atlas_domain::CapabilityGuard::ClassTradition { source, tradition },
        }) => Some(format!(
            "your {} gives you the {} tradition",
            super::super::outcomes::tradition_source(*source),
            tradition.as_str()
        )),
        Expression::Test(GuardTest::Option {
            value,
            family,
            label_token,
            ..
        }) => {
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
        Expression::All(children) | Expression::Any(children) if !children.is_empty() => {
            let op = if matches!(expr, Expression::All(_)) {
                " and "
            } else {
                " or "
            };
            if children
                .iter()
                .all(|child| matches!(child, Expression::Test(GuardTest::Choice { .. })))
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
                        if matches!(child, Expression::All(_) | Expression::Any(_)) {
                            format!("({text})")
                        } else {
                            text
                        },
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            Some(parts.join(op))
        }
        Expression::Not(child) => Some(format!("not ({})", text(child, timing)?)),
        _ => None,
    }
}

pub(super) fn description(expr: &Expression, timing: Timing) -> Option<String> {
    let condition = match expr {
        Expression::Not(child) => {
            let clause = text(child, timing)?;
            match child.as_ref() {
                Expression::All(_) | Expression::Any(_) | Expression::Not(_) => {
                    format!("unless ({clause})")
                }
                _ => format!("unless {clause}"),
            }
        }
        _ => text(expr, timing)?,
    };
    let prefix = match (timing, expr) {
        (Timing::Unresolved, _) => "Grant condition ·",
        (_, Expression::Not(_)) => "Granted",
        (
            Timing::Rechecked,
            Expression::Test(GuardTest::PriorRank {
                rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
                comparison: Comparison::Exact,
                ..
            }),
        ) => "Granted at",
        (
            Timing::Rechecked,
            Expression::Test(GuardTest::PriorRank {
                comparison: Comparison::AtLeast,
                ..
            })
            | Expression::Test(GuardTest::Level {
                comparison: Comparison::AtLeast,
                ..
            }),
        ) => "Granted when you reach",
        (
            Timing::Rechecked,
            Expression::Test(GuardTest::PriorRank { .. })
            | Expression::Test(GuardTest::Level { .. }),
        ) => "Grant condition ·",
        (
            Timing::OnGrant,
            Expression::Test(GuardTest::PriorRank { .. })
            | Expression::Test(GuardTest::Level { .. }),
        ) => "Required when granted ·",
        (Timing::Rechecked, _) => "Granted while",
        _ => "Granted if",
    };
    Some(format!("{prefix} {condition}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn consistent(expression: &Expression) -> bool {
        atlas_record::progression::qualification::Activation::prepare(Some(expression)).supported()
    }
    #[test]
    fn nested_contradictions_do_not_establish_a_skill() {
        let skill = Expression::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill {
                name: "Society".into(),
            },
            rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
            comparison: Comparison::AtLeast,
        });
        let impossible = Expression::All(vec![
            skill,
            Expression::Test(GuardTest::Level {
                level: 12,
                comparison: Comparison::Above,
            }),
            Expression::All(vec![Expression::Test(GuardTest::Level {
                level: 8,
                comparison: Comparison::Below,
            })]),
        ]);
        use atlas_record::progression::qualification::Activation;
        assert_eq!(
            Activation::prepare(Some(&impossible)),
            Activation::Impossible
        );
    }

    #[test]
    fn rank_constraints_keep_exact_and_minimum_bounds_distinct() {
        let required = |rank, comparison| {
            Expression::Test(GuardTest::PriorRank {
                subject: atlas_domain::ProficiencySubject::Skill {
                    name: "Intimidation".into(),
                },
                rank: atlas_domain::ProficiencyState::Ranked(rank),
                comparison,
            })
        };
        let master = required(ProficiencyRank::Master, Comparison::Exact);
        let minimum = required(ProficiencyRank::Master, Comparison::AtLeast);
        let legendary = required(ProficiencyRank::Legendary, Comparison::Exact);
        assert_eq!(
            description(&master, Timing::OnGrant).unwrap(),
            "Required when granted · exactly Master in Intimidation"
        );
        assert_eq!(
            description(&minimum, Timing::OnGrant).unwrap(),
            "Required when granted · at least Master in Intimidation"
        );
        assert_eq!(
            description(&legendary, Timing::Rechecked).unwrap(),
            "Granted at Legendary in Intimidation"
        );
        assert!(consistent(&Expression::All(vec![
            minimum,
            legendary.clone()
        ])));
        let either = Expression::Any(vec![master.clone(), legendary.clone()]);
        assert!(consistent(&either));
        assert!(!consistent(&Expression::All(vec![
            master.clone(),
            legendary
        ])));
        assert!(!consistent(&Expression::All(vec![
            master.clone(),
            Expression::Not(Box::new(master))
        ])));
    }

    fn choice(producer: usize, token: &str, parent: Option<Expression>) -> Expression {
        Expression::Test(GuardTest::Choice {
            producer,
            option: 0,
            value: "same".into(),
            label_token: Some(token.to_owned()),
            label: None,
            parent: parent.map(Box::new),
        })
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
        let expr = project(Expression::Any(vec![no_adjustment, typical]));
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
        let mixed = project(Expression::All(vec![
            Expression::Any(vec![attack, check]),
            portal,
        ]));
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
        if let Expression::Test(GuardTest::Choice { option, .. }) = &mut none {
            *option = 1;
        }
        let typical = project(choice(2, "Typical", Some(choice(1, "Family", None))));
        let another = Expression::Test(GuardTest::Choice {
            producer: 3,
            option: 0,
            value: "child".into(),
            label_token: None,
            label: None,
            parent: Some(Box::new(none.clone())),
        });
        let negate = |expr| Expression::Not(Box::new(expr));
        let with_skill = |one, two| {
            Expression::All(vec![
                one,
                two,
                Expression::Test(GuardTest::PriorRank {
                    subject: atlas_domain::ProficiencySubject::Skill {
                        name: "Society".into(),
                    },
                    comparison: Comparison::AtLeast,
                    rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
                }),
            ])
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
        assert!(consistent(&Expression::Any(vec![none, typical])));
    }

    #[test]
    fn negated_groups_and_negated_branches_have_distinct_scope() {
        let x = || choice(1, "One", None);
        let y = || choice(2, "Two", None);
        let negate = |expr| Expression::Not(Box::new(expr));
        let show = |expr| description(&project(expr), Timing::OnGrant).unwrap();
        assert_eq!(show(negate(x())), "Granted unless you choose One");
        assert_eq!(
            show(negate(Expression::All(vec![x(), y()]))),
            "Granted unless (you choose One and Two)"
        );
        assert_eq!(
            show(Expression::All(vec![negate(x()), y()])),
            "Granted if not (you choose One) and you choose Two"
        );
        assert_eq!(
            show(Expression::Any(vec![
                x(),
                negate(Expression::All(vec![x(), y()]))
            ])),
            "Granted if you choose One or not (you choose One and Two)"
        );
    }

    #[test]
    fn unsupported_paths_keep_the_source_identity_without_a_label_guess() {
        let unknown = project(choice(1, "PF2E.Unknown", None));
        assert!(
            matches!(&unknown, Expression::Test(GuardTest::Choice{label:None,label_token:Some(key),..}) if key=="PF2E.Unknown")
        );
        assert_eq!(description(&unknown, Timing::OnGrant), None);
        let scoped = project(choice(
            1,
            "Child",
            Some(Expression::Not(Box::new(choice(0, "Parent", None)))),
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
