//! The first supported opportunity, independent of actual character eligibility.
use crate::source_record::SourceBackedRecord;
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition as Condition, Advancement, GrantOption, OutcomeDuration, OutcomeTiming,
    OutcomeTrigger as Trigger, ProficiencyOutcome,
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

/// Compose a specific receipt with a benefit. The provider's printed level
/// is not a stage and cannot constrain a granted earlier receipt.
pub fn on_receipt(
    received: Option<u8>,
    stage: Option<u8>,
    intrinsic: OutcomeTiming,
) -> OutcomeTiming {
    match intrinsic.trigger {
        Trigger::Unknown => intrinsic,
        Trigger::Event | Trigger::DailyPreparations => OutcomeTiming {
            trigger: intrinsic.trigger,
            earliest_level: received.map(|level| level.max(stage.unwrap_or_default())),
        },
        Trigger::Acquisition | Trigger::Level => match received {
            Some(level) => direct(Some(level), stage),
            None => OutcomeTiming {
                trigger: intrinsic.trigger,
                earliest_level: None,
            },
        },
    }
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
        Condition::Test(GuardTest::Choice { parent, .. }) => {
            parent.as_deref().is_none_or(prompt_guard)
        }
        Condition::Test(GuardTest::Level { .. }) => true,
        Condition::Test(GuardTest::Option { family, .. }) => {
            matches!(family, GrantOption::Class | GrantOption::Heritage)
        }
        Condition::All(terms) => terms.iter().all(|term| local(term, subject)),
        Condition::Any(terms) => {
            !terms.is_empty()
                && terms.iter().all(|c| {
                    matches!(c, Condition::Test(GuardTest::Choice { .. })) && local(c, subject)
                })
        }
        Condition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { name: skill },
            comparison,
            ..
        }) => {
            *comparison == atlas_domain::GrantComparison::Exact
                && matches!(subject,atlas_domain::ProficiencySubject::Skill{name} if name.eq_ignore_ascii_case(skill))
        }
        Condition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::SkillGroup { .. },
            ..
        }) => false,
        Condition::Test(GuardTest::PriorRank { .. })
        | Condition::Test(GuardTest::DifferentPick { .. })
        | Condition::Test(GuardTest::PriorSelection { .. }) => true,
        _ => false,
    }
}

fn prompt_guard(g: &Condition) -> bool {
    match g {
        Condition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { .. },
            ..
        }) => true,
        Condition::Any(children) | Condition::All(children) => {
            !children.is_empty() && children.iter().all(prompt_guard)
        }
        _ => false,
    }
}

/// Before resolving same-provider dependencies. Consumers use the finalized branch timing.
pub(super) fn initial_proficiency(provider: Option<u8>, row: &ProficiencyOutcome) -> OutcomeTiming {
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
        return direct(provider.max(row.rank.skill_increase_minimum()), row.level);
    }
    direct(provider, row.level)
}

// Only an unconditional rank on the same provider can date an upgrade
// gated by another subject. Read validated grants before applying changes.
pub(super) fn resolve_prior_ranks(grants: &mut [atlas_domain::ProficiencyGrant]) {
    use atlas_domain::GrantComparison;
    let mut updates = Vec::new();
    for (index, grant) in grants.iter().enumerate() {
        for (alternative, group) in grant.alternatives.iter().enumerate() {
            for (position, branch) in group.effects.iter().enumerate() {
                let row = &branch.effect;
                let (
                    Some(Condition::Test(GuardTest::PriorRank {
                        subject,
                        comparison,
                        rank,
                    })),
                    Some(start),
                ) = (&row.eligibility, branch.timing.earliest_level)
                else {
                    continue;
                };
                if subject == &row.subject || row.lifetime.duration() != OutcomeDuration::Temporary
                {
                    continue;
                }
                let level = match comparison {
                    GrantComparison::AtLeast | GrantComparison::Exact if rank.value() > 0 => {
                        supported_level(
                            grants,
                            subject,
                            rank.value(),
                            *comparison == GrantComparison::Exact,
                            start,
                        )
                    }
                    GrantComparison::Above => {
                        supported_level(grants, subject, rank.value() + 1, false, start)
                    }
                    _ => continue,
                };
                updates.push((index, alternative, position, level));
            }
        }
    }
    for (i, a, p, level) in updates {
        grants[i].alternatives[a].effects[p].timing.earliest_level = level;
    }
}

fn supported_level(
    grants: &[atlas_domain::ProficiencyGrant],
    subject: &atlas_domain::ProficiencySubject,
    minimum: u8,
    exact: bool,
    start: u8,
) -> Option<u8> {
    use atlas_domain::OutcomeSelection;
    let mut schedules = grants.iter().filter(|g| {
        g.branches().any(|(_, b)| {
            &b.effect.subject == subject
                && b.effect.lifetime.duration() == OutcomeDuration::Permanent
        })
    });
    let schedule = schedules.next()?;
    let [base] = schedule.alternatives.as_slice() else {
        return None;
    };
    if schedules.next().is_some() || base.picks != 0 {
        return None;
    }
    let mut first = None;
    let mut higher = None;
    for branch in base.effects.iter().filter(|b| &b.effect.subject == subject) {
        let p = &branch.effect;
        if p.selection != OutcomeSelection::Fixed
            || p.lifetime.duration() != OutcomeDuration::Permanent
            || p.stage.is_some()
            || p.decision.is_some()
            || p.availability.is_some()
            || p.eligibility.is_some()
            || p.activation.is_some()
            || !p.restrictions.is_empty()
            || !matches!(branch.timing.trigger, Trigger::Level | Trigger::Acquisition)
        {
            return None;
        }
        let level = branch.timing.earliest_level?;
        if let Some(required) = p.increase_from()
            && !base.effects.iter().any(|prior| {
                prior.effect.subject == *subject
                    && required == atlas_domain::ProficiencyState::Ranked(prior.effect.rank)
                    && prior.timing.earliest_level.is_some_and(|l| l <= level)
            })
        {
            return None;
        }
        if p.rank.value() >= minimum {
            first = Some(first.map_or(level, |old: u8| old.min(level)))
        }
        if p.rank.value() > minimum {
            higher = Some(higher.map_or(level, |old: u8| old.min(level)))
        }
    }
    let level = start.max(first?);
    // At a late acquisition several stages can coincide. The highest wins.
    (!exact || higher.is_none_or(|next| level < next)).then_some(level)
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

#[cfg(test)]
mod tests {
    #[test]
    fn only_an_independent_stage_constrains_a_receipt() {
        let standalone = super::direct(Some(10), None);
        for (receipt, stage, want, trigger) in [
            (Some(12), None, Some(12), super::Trigger::Acquisition),
            (Some(4), None, Some(4), super::Trigger::Acquisition),
            (Some(4), Some(7), Some(7), super::Trigger::Level),
            (Some(12), Some(7), Some(12), super::Trigger::Acquisition),
            (None, Some(7), None, super::Trigger::Acquisition),
        ] {
            assert_eq!(
                super::on_receipt(receipt, stage, standalone),
                super::OutcomeTiming {
                    trigger,
                    earliest_level: want
                }
            );
        }
        assert_eq!(standalone.earliest_level, Some(10));
    }

    use super::*;
    #[test]
    fn exact_rank_opportunities_need_a_unique_unconditional_window() {
        use atlas_domain::{
            ProficiencyAlternative, ProficiencyBranch, ProficiencyGrant, ProficiencyRank::*,
            ProficiencySubject,
        };
        let subject = ProficiencySubject::Lore {
            name: "Sailing Lore".into(),
        };
        let stage = |rank, level| ProficiencyBranch {
            effect: ProficiencyOutcome::fixed("test".into(), subject.clone(), rank),
            timing: direct(Some(4), Some(level)),
        };
        let mut source = ProficiencyGrant {
            equipment: vec![],
            key: "schedule".into(),
            inherited_from: None,
            alternatives: vec![ProficiencyAlternative {
                picks: 0,
                distinct: false,
                replacement: None,
                effects: vec![stage(Legendary, 15), stage(Master, 7)],
            }],
        };
        let at = |grants: &[ProficiencyGrant], start| {
            supported_level(grants, &subject, Master.value(), true, start)
        };
        assert_eq!(at(&[source.clone(), source.clone()], 4), None);
        let get = |source: &ProficiencyGrant, start| at(std::slice::from_ref(source), start);
        assert_eq!(get(&source, 4), Some(7));
        assert_eq!(get(&source, 9), Some(9));
        assert_eq!(get(&source, 15), None);
        source.alternatives[0].effects[1].timing.earliest_level = Some(15);
        assert_eq!(get(&source, 4), None);
        source.alternatives[0].effects[1] = stage(Master, 7);
        source.alternatives[0].effects[1].effect.availability =
            Some(Condition::Test(GuardTest::DifferentPick { producer: 1 }));
        assert_eq!(get(&source, 4), None);
    }

    #[test]
    fn lore_recheck_does_not_inherit_the_initial_grant_date() {
        let mut row = ProficiencyOutcome::fixed(
            "lore".into(),
            atlas_domain::ProficiencySubject::Lore {
                name: "Bardic Lore".into(),
            },
            atlas_domain::ProficiencyRank::Trained,
        );
        assert_eq!(initial_proficiency(Some(1), &row), direct(Some(1), None));
        row.rank = atlas_domain::ProficiencyRank::Expert;
        row.activation = Some(Condition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill {
                name: "Occultism".into(),
            },
            comparison: atlas_domain::GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Legendary),
        }));
        assert_eq!(initial_proficiency(Some(1), &row), unknown());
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
            initial_proficiency(Some(2), &row),
            OutcomeTiming {
                trigger: Trigger::Acquisition,
                earliest_level: Some(2)
            }
        );
        row.activation = Some(Condition::Test(GuardTest::Choice {
            producer: 0,
            option: 1,
            value: "deception-expert".into(),
            label_token: None,
            label: None,
            parent: Some(Box::new(Condition::Any(
                ["Deception", "Diplomacy"]
                    .map(|skill| {
                        Condition::Test(GuardTest::PriorRank {
                            subject: atlas_domain::ProficiencySubject::Skill { name: skill.into() },
                            comparison: atlas_domain::GrantComparison::AtMost,
                            rank: atlas_domain::ProficiencyState::Ranked(
                                atlas_domain::ProficiencyRank::Trained,
                            ),
                        })
                    })
                    .into(),
            ))),
        }));
        assert_eq!(initial_proficiency(Some(2), &row), direct(Some(2), None));
        row.lifetime = atlas_domain::GrantLifetime::Temporary {
            trigger: Trigger::Unknown,
            expires: atlas_domain::Expiration::Unknown,
            prohibited: vec![],
            permission: None,
        };
        assert_eq!(initial_proficiency(Some(2), &row), unknown());
        row.lifetime = atlas_domain::GrantLifetime::event(atlas_domain::Expiration::Unknown);
        row.activation = Some(Condition::Test(GuardTest::Option {
            family: GrantOption::Feature,
            value: "adept".into(),
            producer: None,
            label_token: None,
        }));
        assert_eq!(
            initial_proficiency(Some(2), &row),
            OutcomeTiming {
                trigger: Trigger::Event,
                earliest_level: None
            }
        );
    }
}
