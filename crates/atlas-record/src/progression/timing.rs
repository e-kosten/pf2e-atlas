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
pub(super) fn initial_proficiency(
    provider: Option<u8>,
    row: &ProficiencyOutcome,
    activation: Option<&Condition>,
) -> OutcomeTiming {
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
    let unresolved = activation.is_some_and(|c| !c.implied_by(row) && !local(c, &row.subject));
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
pub(super) fn resolve_prior_ranks(grants: &mut [atlas_domain::Grant]) {
    use atlas_domain::GrantComparison;
    let mut updates = Vec::new();
    for (index, grant) in grants.iter().enumerate() {
        for ((step, _), branch, row) in grant.ranks() {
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
            if subject == &row.subject || row.lifetime.duration() != OutcomeDuration::Temporary {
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
            updates.push((index, step, level));
        }
    }
    for (i, step, level) in updates {
        grants[i].steps[step].timing.earliest_level = level;
    }
}

fn supported_level(
    grants: &[atlas_domain::Grant],
    subject: &atlas_domain::ProficiencySubject,
    minimum: u8,
    exact: bool,
    start: u8,
) -> Option<u8> {
    use atlas_domain::OutcomeSelection;
    let mut schedules = grants.iter().filter(|g| {
        g.ranks().any(|(_, _, p)| {
            &p.subject == subject && p.lifetime.duration() == OutcomeDuration::Permanent
        })
    });
    let schedule = schedules.next()?;
    if schedules.next().is_some() || schedule.choice.is_some() {
        return None;
    }
    let mut first = None;
    let mut higher = None;
    for (_, branch, p) in schedule.ranks().filter(|(_, _, p)| &p.subject == subject) {
        if p.selection != OutcomeSelection::Fixed
            || p.lifetime.duration() != OutcomeDuration::Permanent
            || p.stage.is_some()
            || p.decision.is_some()
            || p.eligibility.is_some()
            || branch.condition.is_some()
            || !p.restrictions.is_empty()
            || !matches!(branch.timing.trigger, Trigger::Level | Trigger::Acquisition)
        {
            return None;
        }
        let level = branch.timing.earliest_level?;
        if let Some(required) = p.increase_from()
            && !schedule.ranks().any(|(_, prior, effect)| {
                effect.subject == *subject
                    && required == atlas_domain::ProficiencyState::Ranked(effect.rank)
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

/// An event can have a lower bound without becoming a level-up award.
pub(super) fn spell(
    trigger: atlas_domain::SpellTrigger,
    provider: Option<u8>,
    stage: Option<u8>,
) -> OutcomeTiming {
    use atlas_domain::SpellTrigger::*;
    match trigger {
        DailyPreparations => opportunity(provider, stage, Trigger::DailyPreparations),
        NewRank if stage.is_none() => opportunity(provider, None, Trigger::Event),
        Retraining
        | RetrainingDays { .. }
        | AfterHarvestBlood { .. }
        | AbsorbSpell
        | ConcentrateAction
        | DomainClaim { .. }
        | PsychicDuelStart
        | Substitution { .. }
        | Cast
        | Attunement
        | Dispersal
        | LearningSuccess
        | FirstFocus
        | Recovery
        | LevelWithLearning => opportunity(provider, stage, Trigger::Event),
        Acquisition | Level | NewRank | OrdinarySlot | PriorSlotCasting | WithoutSlotCasting => {
            direct(provider, stage)
        }
    }
}

pub fn advancement(provider: Option<u8>, effect: &Advancement) -> OutcomeTiming {
    use atlas_domain::SpellAdvancementEffect as Spell;
    match effect {
        Advancement::Spell(s)
            if matches!(
                s.effect,
                Spell::PrepareKnown { .. } | Spell::PrepareFromList
            ) =>
        {
            opportunity(provider, s.level, Trigger::DailyPreparations)
        }
        Advancement::Spell(s)
            if matches!(
                s.effect,
                Spell::SwapOnLearning { .. }
                    | Spell::RetrainRepertoire { .. }
                    | Spell::ReassignSignatureAtSameRank
                    | Spell::LearnInto { .. }
            ) =>
        {
            opportunity(provider, s.level, Trigger::Event)
        }
        Advancement::Spell(s)
            if matches!(
                s.effect,
                Spell::HeightenCantrips
                    | Spell::LearnHeightenedUnlessSignature
                    | Spell::SignaturePerRank
                    | Spell::FontSlots { .. }
            ) =>
        {
            direct(provider, s.level)
        }
        Advancement::Spell(s)
            if let atlas_domain::SpellAdvancementEffect::Contribution { rule } = s.effect =>
        {
            spell(rule.trigger, provider, s.level)
        }
        Advancement::Spell(s)
            if let atlas_domain::SpellAdvancementEffect::Adaptation { effect } = s.effect =>
        {
            if effect == atlas_domain::AdaptedSpell::PrepareAsClass {
                opportunity(provider, s.level, Trigger::DailyPreparations)
            } else {
                direct(provider, s.level)
            }
        }
        Advancement::Spell(s) if let Some(pick) = s.effect.pick() => {
            spell(pick.trigger, provider, s.level)
        }
        Advancement::Spell(s) if s.archetype.is_some() && provider.is_some() => {
            direct(provider, s.level)
        }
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
        use atlas_domain::{Effect, Grant, ProficiencyRank::*, ProficiencySubject, Step};
        let subject = ProficiencySubject::Lore {
            name: "Sailing Lore".into(),
        };
        let stage = |rank, level| Step {
            timing: direct(Some(4), Some(level)),
            condition: None,
            slot: None,
            option: None,
            effects: vec![Effect::Proficiency(Box::new(ProficiencyOutcome::fixed(
                "test".into(),
                subject.clone(),
                rank,
            )))],
        };
        let mut source = Grant {
            equipment: vec![],
            key: "schedule".into(),
            inherited_from: None,
            choice: None,
            prompts: vec![],
            steps: vec![stage(Legendary, 15), stage(Master, 7)],
        };
        let at = |grants: &[Grant], start| {
            supported_level(grants, &subject, Master.value(), true, start)
        };
        assert_eq!(at(&[source.clone(), source.clone()], 4), None);
        let get = |source: &Grant, start| at(std::slice::from_ref(source), start);
        assert_eq!(get(&source, 4), Some(7));
        assert_eq!(get(&source, 9), Some(9));
        assert_eq!(get(&source, 15), None);
        source.steps[1].timing.earliest_level = Some(15);
        assert_eq!(get(&source, 4), None);
        source.steps[1] = stage(Master, 7);
        source.steps[1].condition = Some(Condition::Test(GuardTest::DifferentPick { producer: 1 }));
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
        assert_eq!(
            initial_proficiency(Some(1), &row, None),
            direct(Some(1), None)
        );
        row.rank = atlas_domain::ProficiencyRank::Expert;
        let activation = Some(Condition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill {
                name: "Occultism".into(),
            },
            comparison: atlas_domain::GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Legendary),
        }));
        assert_eq!(
            initial_proficiency(Some(1), &row, activation.as_ref()),
            unknown()
        );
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
            initial_proficiency(Some(2), &row, None),
            OutcomeTiming {
                trigger: Trigger::Acquisition,
                earliest_level: Some(2)
            }
        );
        let activation = Some(Condition::Test(GuardTest::Choice {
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
        assert_eq!(
            initial_proficiency(Some(2), &row, activation.as_ref()),
            direct(Some(2), None)
        );
        row.lifetime = atlas_domain::GrantLifetime::Temporary {
            trigger: Trigger::Unknown,
            expires: atlas_domain::Expiration::Unknown,
            prohibited: vec![],
            permission: None,
        };
        assert_eq!(
            initial_proficiency(Some(2), &row, activation.as_ref()),
            unknown()
        );
        row.lifetime = atlas_domain::GrantLifetime::event(atlas_domain::Expiration::Unknown);
        let activation = Some(Condition::Test(GuardTest::Option {
            family: GrantOption::Feature,
            value: "adept".into(),
            producer: None,
            label_token: None,
        }));
        assert_eq!(
            initial_proficiency(Some(2), &row, activation.as_ref()),
            OutcomeTiming {
                trigger: Trigger::Event,
                earliest_level: None
            }
        );
    }
}
