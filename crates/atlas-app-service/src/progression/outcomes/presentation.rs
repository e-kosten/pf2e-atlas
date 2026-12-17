//! Group only paths with checked common source context. The page may contain
//! just one destination of a choice, including on reverse reads.
use super::{option_label, proficiency_rank_label, restriction};
use atlas_app_model::{
    ProgressionOutcomeLayout as Layout, ProgressionOutcomePresentation as Presentation,
};
use atlas_domain::ProficiencyDecision;
use atlas_domain::{
    Advancement, Capability, ChangeOperation as Operation, GrantComparison, GrantExpression,
    OutcomeCondition as Condition, OutcomeDuration, OutcomeSelection, ProficiencyOutcome,
    ProficiencyRank::*, ProficiencySubject, ProgressionOutcome as Effect,
};
use atlas_search::OutcomePath;

fn headings(effect: &Effect) -> (&'static str, &'static str) {
    let available = "Available through";
    match effect {
        Effect::Deferred(g) if g.selector.is_some() => {
            ("Feature choices", "Conditional choices from")
        }
        Effect::Deferred(_) => ("Granted features", "Conditional grants from"),
        Effect::Proficiency(_) => ("Proficiencies", available),
        Effect::Advancement(Advancement::Spell(_)) => ("Spellcasting", "Spellcasting changes"),
        Effect::Advancement(Advancement::Capability(c)) => match &c.operation {
            Operation::Suppress => ("Removed features", "Removed by"),
            Operation::Replace { .. } => ("Replaced features", "Replaced by"),
            _ => match c.target {
                Capability::WeaponProficiency { .. } => ("Proficiencies", "Proficiency changes"),
                Capability::Sense { .. } => ("Senses", available),
                Capability::Language { .. } | Capability::LanguageChoice => {
                    ("Languages", available)
                }
                Capability::Speed { .. } => ("Speeds", "Speed changes"),
                Capability::FamiliarAbilities => ("Familiar abilities", "Familiar ability limits"),
                Capability::InvestedItems => ("Invested item limit", "Investment limits"),
                Capability::ClassFeature { .. } => ("Granted features", available),
                Capability::Spellcasting { .. } => ("Spellcasting", "Spellcasting changes"),
            },
        },
    }
}

fn comparison(options: &[&ProficiencyOutcome]) -> Option<()> {
    if options.len() != 4 {
        return None;
    }
    let mut skills = std::collections::BTreeMap::<_, Vec<_>>::new();
    for row in options {
        let ProficiencySubject::Skill { name } = &row.subject else {
            return None;
        };
        let Some(Condition::PriorRank {
            subject: ProficiencySubject::Skill { name: skill },
            comparison: GrantComparison::Exact,
            rank,
        }) = &row.eligibility
        else {
            return None;
        };
        if skill != name
            || row.level.is_some()
            || row.lifetime.duration() != OutcomeDuration::Permanent
            || row.selection != OutcomeSelection::Named
            || !matches!(
                (row.rank, rank.earned()),
                (Trained, None) | (Expert, Some(Trained))
            )
        {
            return None;
        }
        // A selected skill at rank zero or one satisfies the parent's
        // “at most trained in either skill” gate on its own.
        if let Some(available) = &row.availability {
            let Condition::Any(branches) = available else {
                return None;
            };
            if !branches.contains(&Condition::PriorRank {
                subject: ProficiencySubject::Skill {
                    name: skill.clone(),
                },
                comparison: GrantComparison::AtMost,
                rank: atlas_domain::ProficiencyState::Ranked(Trained),
            }) {
                return None;
            }
        }
        if let Some(guard) = &row.activation
            && !matches!(guard, Condition::Grant(GrantExpression::Choice { producer, option, .. })
                if Some(*producer) == row.producer && Some(*option) == row.option)
        {
            return None;
        }
        skills.entry(name).or_default().push(row.rank);
    }
    let mut values = skills.into_iter();
    let (_, left) = values.next()?;
    let (_, right) = values.next()?;
    if values.next().is_some()
        || ![left, right]
            .iter()
            .all(|r| r.contains(&Trained) && r.contains(&Expert))
    {
        return None;
    }

    Some(())
}

fn stage(level: Option<u8>) -> String {
    level.map_or_else(|| "When acquired".into(), |n| format!("Level {n}"))
}

pub(in crate::progression) fn presentation(path: &OutcomePath, id: &str) -> Presentation {
    let (heading, reverse) = headings(&path.outcome);
    let mut view = Presentation {
        heading: heading.into(),
        reverse_heading: reverse.into(),
        group_id: id.into(),
        order: path.ordinal,
        summary: None,
        layout: Layout::Single,
    };
    match &path.outcome {
        Effect::Proficiency(p) => {
            if let ProficiencySubject::Skill { name } = &p.subject {
                skill(&mut view, path, p, name);
            } else if matches!(p.subject, ProficiencySubject::SkillGroup { .. })
                && (p.increase_from().is_some() || p.eligibility.is_none())
            {
                view.order = p.level.unwrap_or_default().into();
                view.group_id = format!("{}:lore:{}", path.record, p.field);
                view.layout = Layout::Schedule {
                    stage: stage(p.level),
                };
            }
        }
        Effect::Advancement(Advancement::Capability(c))
            if matches!(c.operation, Operation::AdditionalCapacity { .. }) =>
        {
            view.group_id = format!("{}:capacity:{}", path.record, c.field);
            view.order = c.level.unwrap_or_default().into();
            view.layout = Layout::Schedule {
                stage: stage(c.level),
            };
        }
        _ => (),
    }
    view
}

fn skill(view: &mut Presentation, path: &OutcomePath, p: &ProficiencyOutcome, name: &str) {
    let Some(producer) = p.producer else {
        if let Some(summary) = super::lifetime_note(p) {
            // The written choice is shared. Its rank branches are ordered
            // stages in the same disclosure group.
            view.group_id = format!("{}:{}:skills", path.record, p.field);
            view.summary = Some(summary);
            let from = match &p.eligibility {
                Some(Condition::PriorRank {
                    rank, comparison, ..
                }) => format!(
                    "{}{}",
                    rank.earned()
                        .map(proficiency_rank_label)
                        .unwrap_or("Untrained"),
                    if *comparison == GrantComparison::AtLeast {
                        " or better"
                    } else {
                        ""
                    }
                ),
                _ => return,
            };
            view.layout = Layout::Skills {
                stage: format!("{from} → {}", proficiency_rank_label(p.rank)),
            };
            view.order = usize::from(p.rank.value());
        }
        return;
    };
    let owner = &path.record;
    let rank = proficiency_rank_label(p.rank);
    let prompt = format!("{owner}:choice:{producer}");
    if p.requires_carried.as_deref() == Some("tome")
        && let Some(pick) = p.pick()
    {
        view.group_id = tome_id(path);
        view.summary=Some("During daily preparations, choose two different skills. You must carry the tome to keep these ranks. They last until your next daily preparations and can’t qualify you for a skill increase or a permanent option.".into());
        let position = if pick == 1 {
            "First skill"
        } else {
            "Second skill"
        };
        let requirement = match p.rank {
            Trained => "".into(),
            Expert => format!(" at level {}", p.level.unwrap_or_default()),
            Master if let Some(level) = p.level => {
                format!(" with the adept benefit at level {level}")
            }
            Master => " with the adept benefit".into(),
            Legendary => " with the paragon benefit".into(),
        };
        view.order = usize::from(pick) * 10 + usize::from(p.rank.value());
        view.layout = Layout::Skills {
            stage: format!("{position} · {rank}{requirement}"),
        };
        return;
    }
    if let Some(ProficiencyDecision::OptionLabel { token, tradition }) = &p.decision
        && let Some(option) = option_label(token, tradition.as_deref())
    {
        let restrictions = [&p.eligibility, &p.availability, &p.activation]
            .into_iter()
            .flatten()
            .map(restriction)
            .collect();
        // Combine only alternatives with identical guards, except for the
        // option coordinate. Use the first equivalent source ordinal as ID.
        let canonical = path
            .provider_effects
            .iter()
            .position(|effect| {
                let Effect::Proficiency(other) = effect else {
                    return false;
                };
                let mut candidate = other.as_ref().clone();
                candidate.option = p.option;
                candidate.decision.clone_from(&p.decision);
                candidate == *p
            })
            .unwrap_or(path.ordinal);
        view.group_id = format!("{prompt}:option:{canonical}");
        view.layout = Layout::Alternatives {
            option,
            restrictions,
        };
        return;
    }
    let siblings = path
        .provider_effects
        .iter()
        .filter_map(|e| match e {
            Effect::Proficiency(o) if o.producer == Some(producer) => Some(o.as_ref()),
            _ => None,
        })
        .collect::<Vec<_>>();
    if p.selection == OutcomeSelection::Named && comparison(&siblings).is_some() {
        view.group_id = prompt;
        view.summary = Some("Choose one skill".into());
        view.layout = Layout::Comparison {
            skill: name.into(),
            rank: rank.into(),
            if_trained: p.rank == Expert,
        };
        return;
    }
    if p.selection != OutcomeSelection::Open || p.activation.is_some() || p.availability.is_some() {
        return;
    }
    let position = match p.decision {
        Some(ProficiencyDecision::Pick { position: 1, .. }) => "first ",
        Some(ProficiencyDecision::Pick { position: 2, .. }) => "second ",
        _ => "",
    };
    let second = super::second_pick_rank(p);
    let prior = match second.or(p.eligibility.as_ref()) {
        Some(Condition::PriorRank {
            subject: ProficiencySubject::Skill { name: skill },
            comparison: GrantComparison::Exact,
            rank,
        }) if skill == name => Some(
            rank.earned()
                .map(proficiency_rank_label)
                .unwrap_or("Untrained"),
        ),
        None => None,
        _ => return,
    };
    let stage = if let Some(parent) = p.lifetime.parent() {
        view.summary = Some(
            if matches!(
                p.lifetime,
                atlas_domain::GrantLifetime::Temporary {
                    trigger: atlas_domain::OutcomeTrigger::DailyPreparations,
                    ..
                }
            ) {
                format!(
                    "During daily preparations, {parent} trains you in one skill. You can also become an expert in one skill you’re already trained in. Both benefits last until your next daily preparations."
                )
            } else {
                format!(
                    "When you choose a skill with {parent}, you can also become an expert in one skill you’re already trained in. This benefit ends with {parent}."
                )
            },
        );
        "Expert in one trained skill".into()
    } else if let Some(prior) = prior {
        let prior = prior.to_lowercase();
        view.summary = super::lifetime_note(p);
        let pick = if second.is_some() {
            "a different ".into()
        } else if position.is_empty() {
            "one ".into()
        } else {
            format!("your {position}")
        };
        let description = if prior == "untrained" {
            "untrained skill".into()
        } else {
            format!("skill at {prior} rank")
        };
        format!("Choose {pick}{description} · {rank}")
    } else if let Some(level) = p.level {
        format!("Level {level} · {rank} in the same skill")
    } else {
        format!("Choose one skill · {rank}")
    };
    view.group_id = if p.increase_from().is_some() {
        format!("{prompt}:rank:{rank}")
    } else {
        prompt
    };
    view.order = producer * 256 + usize::from(p.level.unwrap_or_default());
    view.layout = Layout::Skills { stage };
}

fn tome_id(path: &OutcomePath) -> String {
    format!("{}:tome", path.record)
}

/// The record interpreter validates each of the eight pick/rank combinations.
/// Only summarize the schedule when all are present in the provider replay.
/// An implement choice remains a condition even at its printed level.
pub(in crate::progression) fn tome_schedule(
    path: &OutcomePath,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> crate::AppServiceResult<Option<atlas_app_model::ProgressionSkillScheduleView>> {
    use super::super::{display_level, graph, navigation, record_title};
    use atlas_app_model::{ProgressionSkillScheduleView, ProgressionSkillStepView};
    // Each validated stage is repeated across skills. A partial or
    // inconsistent stage cannot describe a two-choice schedule.
    let mut stages = std::collections::BTreeMap::new();
    for effect in path.provider_effects.iter() {
        let Effect::Proficiency(row) = effect else {
            continue;
        };
        if row.requires_carried.as_deref() != Some("tome") {
            continue;
        }
        let Some(pick) = row.pick() else {
            return Ok(None);
        };
        let (level, subjects) = stages
            .entry((pick, row.rank.value()))
            .or_insert_with(|| (row.level, std::collections::BTreeSet::new()));
        let ProficiencySubject::Skill { name } = &row.subject else {
            return Ok(None);
        };
        if *level != row.level || !subjects.insert(name) {
            return Ok(None);
        }
    }
    if stages.len() != 8
        || stages
            .values()
            .any(|(_, subjects)| subjects.len() != atlas_record::progression::STANDARD_SKILLS.len())
    {
        return Ok(None);
    }
    let keys = atlas_record::progression::ProficiencySupport::dependencies(&path.record)
        .iter()
        .copied()
        .map(atlas_domain::RecordKey::parse)
        .collect::<Result<Vec<_>, _>>()
        .map_err(graph::invalid_artifact)?;
    let [adept_key, paragon_key, choose_adept, choose_paragon] = keys.as_slice() else {
        return Ok(None);
    };
    let records = graph::summaries(retrieval, keys.iter())?;
    let lookup = |key: &atlas_domain::RecordKey, name: &str| {
        records.get(key).filter(|s| record_title(s) == name)
    };
    let adept = lookup(adept_key, "Adept Benefit (Tome)");
    let paragon = lookup(paragon_key, "Paragon Benefit (Tome)");
    let upgrades = match (
        lookup(choose_adept, "Implement Adept").and_then(display_level),
        lookup(choose_paragon, "Implement Paragon").and_then(display_level),
    ) {
        (Some(a), Some(p)) => format!(
            "You can choose Tome for Implement Adept as early as level {a}. At level {p}, you can choose Tome for Implement Paragon if it already has the adept benefit."
        ),
        _ => "You can choose Tome for Implement Adept. To choose it for Implement Paragon, it must already have the adept benefit.".into(),
    };
    let mut steps = Vec::new();
    let mut current = [Trained; 2];
    for rank in [Trained, Expert, Master, Legendary] {
        let mut changes = std::collections::BTreeMap::<Option<u8>, Vec<usize>>::new();
        for (slot, pick) in [1, 2].into_iter().enumerate() {
            let Some((level, _)) = stages.get(&(pick, rank.value())) else {
                return Ok(None);
            };
            changes.entry(*level).or_default().push(slot);
        }
        for (level, slots) in changes {
            for slot in slots {
                current[slot] = rank;
            }
            let (when, feature) = match (rank, level) {
                (Trained, None) => ("Initiate".into(), None),
                (Expert, Some(n)) => (format!("Level {n}"), None),
                (Master, None) => ("Adept".into(), adept),
                (Master, Some(n)) => (format!("Adept, level {n}"), None),
                (Legendary, None) => ("Paragon".into(), paragon),
                _ => return Ok(None),
            };
            steps.push(ProgressionSkillStepView {
                when,
                first: proficiency_rank_label(current[0]).into(),
                second: proficiency_rank_label(current[1]).into(),
                feature: feature.map(|f| navigation(&f.key, retrieval)),
            });
        }
    }
    Ok(Some(ProgressionSkillScheduleView {
        group_id: tome_id(path),
        steps,
        upgrades,
    }))
}
