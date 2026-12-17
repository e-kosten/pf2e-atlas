//! The first supported opportunity, independent of actual character eligibility.
use crate::source_record::SourceBackedRecord;
use atlas_domain::{
    Advancement, GrantExpression, GrantOption, OutcomeCondition as Condition, OutcomeDuration,
    OutcomeTiming, OutcomeTrigger as Trigger, ProficiencyOutcome,
};

pub fn provider_level(record: &SourceBackedRecord) -> Option<u8> {
    use crate::source_record::{ItemSourceView, SourceNodeView};
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    // A boon may have a zero placeholder and no level of acquisition.
    super::access::feat_level(feat.system.as_value()?).filter(|level| *level > 0)
}

fn opportunity(provider: Option<u8>, stage: Option<u8>, trigger: Trigger) -> OutcomeTiming {
    OutcomeTiming {
        trigger,
        earliest_level: provider.max(stage),
    }
}

fn direct(provider: Option<u8>, stage: Option<u8>) -> OutcomeTiming {
    opportunity(
        provider,
        stage,
        if stage.is_some() && stage > provider {
            Trigger::Level
        } else {
            Trigger::Acquisition
        },
    )
}

// Eligibility at a choice is separate from an ongoing activation. In
// particular a Lore skill that improves when another skill becomes legendary
// does not have a known upgrade date just because the feat has a level.
fn local(condition: &Condition, subject: &atlas_domain::ProficiencySubject) -> bool {
    match condition {
        Condition::Grant(GrantExpression::Choice { parent, .. }) => {
            parent.as_deref().is_none_or(prompt_guard)
        }
        Condition::Grant(GrantExpression::Level { .. }) => true,
        Condition::Grant(GrantExpression::Option { family, .. }) => {
            matches!(family, GrantOption::Class | GrantOption::Heritage)
        }
        Condition::All(terms) => terms.iter().all(|term| local(term, subject)),
        Condition::Any(terms) => {
            !terms.is_empty()
                && terms.iter().all(|c| {
                    matches!(c, Condition::Grant(GrantExpression::Choice { .. }))
                        && local(c, subject)
                })
        }
        Condition::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { name: skill },
            comparison,
            ..
        } => {
            *comparison == atlas_domain::GrantComparison::Exact
                && matches!(subject,atlas_domain::ProficiencySubject::Skill{name} if name.eq_ignore_ascii_case(skill))
        }
        Condition::PriorRank {
            subject: atlas_domain::ProficiencySubject::SkillGroup { .. },
            ..
        } => false,
        Condition::PriorRank { .. }
        | Condition::DifferentPick { .. }
        | Condition::PriorSelection { .. } => true,
        _ => false,
    }
}

fn prompt_guard(g: &GrantExpression) -> bool {
    match g {
        GrantExpression::SkillRank { .. } => true,
        GrantExpression::Any { children } | GrantExpression::All { children } => {
            !children.is_empty() && children.iter().all(prompt_guard)
        }
        _ => false,
    }
}

pub fn proficiency(provider: Option<u8>, row: &ProficiencyOutcome) -> OutcomeTiming {
    if let Some(stage) = &row.stage
        && stage.selector.is_some()
        && let atlas_domain::GrantLifetime::Temporary { trigger, .. } = &row.lifetime
    {
        let earliest_level = stage.selector_level.and_then(|level| {
            stage.requires.iter().try_fold(
                provider.max(row.level).unwrap_or_default().max(level),
                |bound, gate| gate.level.map(|l| bound.max(l)),
            )
        });
        return OutcomeTiming {
            trigger: *trigger,
            earliest_level,
        };
    }
    let unresolved = row
        .activation
        .as_ref()
        .is_some_and(|c| !c.implied_by(row) && !local(c, &row.subject));
    if let atlas_domain::GrantLifetime::Temporary { trigger, .. } = &row.lifetime {
        return match trigger {
            Trigger::Unknown => unknown(),
            _ if unresolved => OutcomeTiming {
                trigger: *trigger,
                earliest_level: None,
            },
            _ => opportunity(provider, row.level, *trigger),
        };
    }
    if unresolved || row.lifetime.duration() == OutcomeDuration::Unknown {
        return unknown();
    }
    if row.increase_from().is_some()
        && matches!(
            row.subject,
            atlas_domain::ProficiencySubject::Skill { .. }
                | atlas_domain::ProficiencySubject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnySkill
                }
        )
    {
        let minimum = match row.rank {
            atlas_domain::ProficiencyRank::Master => Some(7),
            atlas_domain::ProficiencyRank::Legendary => Some(15),
            _ => None,
        };
        return direct(provider.max(minimum), row.level);
    }
    direct(provider, row.level)
}

fn unknown() -> OutcomeTiming {
    OutcomeTiming {
        trigger: Trigger::Unknown,
        earliest_level: None,
    }
}

pub fn advancement(provider: Option<u8>, effect: &Advancement) -> OutcomeTiming {
    match effect {
        Advancement::Spell(s) => OutcomeTiming {
            trigger: Trigger::Unknown,
            earliest_level: s.level,
        },
        Advancement::Capability(c) => match &c.lifetime {
            atlas_domain::GrantLifetime::Permanent => direct(provider, c.level),
            atlas_domain::GrantLifetime::Temporary {
                trigger: Trigger::Unknown,
                ..
            }
            | atlas_domain::GrantLifetime::Unknown => unknown(),
            atlas_domain::GrantLifetime::Temporary {
                trigger,
                expires: atlas_domain::Expiration::WhileActive,
                ..
            } => OutcomeTiming {
                trigger: *trigger,
                earliest_level: None,
            },
            atlas_domain::GrantLifetime::Temporary { trigger, .. } => {
                opportunity(provider, c.level, *trigger)
            }
        },
    }
}

pub fn deferred(level: Option<u8>) -> OutcomeTiming {
    if level.is_some() {
        opportunity(None, level, Trigger::Level)
    } else {
        unknown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lore_recheck_does_not_inherit_the_initial_grant_date() {
        let mut row = ProficiencyOutcome::fixed(
            "lore".into(),
            atlas_domain::ProficiencySubject::Lore {
                name: "Bardic Lore".into(),
            },
            atlas_domain::ProficiencyRank::Trained,
        );
        assert_eq!(proficiency(Some(1), &row), direct(Some(1), None));
        row.rank = atlas_domain::ProficiencyRank::Expert;
        row.activation = Some(Condition::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill {
                name: "Occultism".into(),
            },
            comparison: atlas_domain::GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Legendary),
        });
        assert_eq!(proficiency(Some(1), &row), unknown());
    }
    #[test]
    fn distinguish_provider_stage_and_unknown_conditions() {
        assert_eq!(direct(Some(9), Some(5)).earliest_level, Some(9));
        assert_eq!(
            direct(None, Some(5)),
            OutcomeTiming {
                trigger: Trigger::Level,
                earliest_level: Some(5)
            }
        );
        assert_eq!(direct(None, None).earliest_level, None);
        let mut row = ProficiencyOutcome::fixed(
            "skill".into(),
            atlas_domain::ProficiencySubject::Perception,
            atlas_domain::ProficiencyRank::Expert,
        );
        assert_eq!(
            proficiency(Some(2), &row),
            OutcomeTiming {
                trigger: Trigger::Acquisition,
                earliest_level: Some(2)
            }
        );
        row.activation = Some(Condition::Grant(GrantExpression::Choice {
            producer: 0,
            option: 1,
            value: "deception-expert".into(),
            label_token: None,
            label: None,
            parent: Some(Box::new(GrantExpression::Any {
                children: ["Deception", "Diplomacy"]
                    .map(|skill| GrantExpression::SkillRank {
                        skill: skill.into(),
                        comparison: atlas_domain::GrantComparison::AtMost,
                        rank: atlas_domain::ProficiencyState::Ranked(
                            atlas_domain::ProficiencyRank::Trained,
                        ),
                    })
                    .into(),
            })),
        }));
        assert_eq!(proficiency(Some(2), &row), direct(Some(2), None));
        row.lifetime = atlas_domain::GrantLifetime::Temporary {
            trigger: Trigger::Unknown,
            expires: atlas_domain::Expiration::Unknown,
            prohibited: vec![],
            permission: None,
        };
        assert_eq!(proficiency(Some(2), &row), unknown());
        row.lifetime = atlas_domain::GrantLifetime::event(atlas_domain::Expiration::Unknown);
        row.activation = Some(Condition::Grant(GrantExpression::Option {
            family: GrantOption::Feature,
            value: "adept".into(),
            producer: None,
            label_token: None,
        }));
        assert_eq!(
            proficiency(Some(2), &row),
            OutcomeTiming {
                trigger: Trigger::Event,
                earliest_level: None
            }
        );
    }
}
