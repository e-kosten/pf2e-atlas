//! Render one decision from its verified branches. Destination IDs point to
//! independent exact routes. No membership is inferred from the current page.
use super::super::{graph, navigation, record_title};
use super::{
    condition, lifetime_note, option_label, proficiency_rank_label as rank,
    proficiency_subject_label as subject, restriction,
};
use atlas_app_model::{
    ProgressionGrantCellView as Cell, ProgressionGrantRowView as Row,
    ProgressionGrantTableView as Table, ProgressionGrantView as View,
};
use atlas_domain::{
    GrantComparison, OutcomeCondition as Guard, OutcomeDuration, OutcomeTiming,
    ProficiencyDecision as Decision, ProficiencyGrant as Grant, ProficiencyOutcome as Effect,
    ProficiencyState, ProficiencySubject as Subject, ProgressionOutcome, RecordKey,
};
use atlas_search::{AtlasRetrievalService, OutcomePath};
use std::collections::{BTreeMap, BTreeSet};

fn cell(text: impl Into<String>) -> Cell {
    Cell {
        text: text.into(),
        route_id: None,
        feature: None,
        accessible_label: None,
    }
}
fn note(view: &mut View, text: String) {
    if !view.notes.contains(&text) {
        view.notes.push(text);
    }
}

struct Routes<'a>(Vec<(&'a Effect, String)>);
impl Routes<'_> {
    fn destination(&self, effect: &Effect) -> Cell {
        let mut result = cell(rank(effect.rank));
        result.route_id = self
            .0
            .iter()
            .find(|(p, _)| p.rank == effect.rank && p.subject == effect.subject)
            .map(|(_, id)| id.clone());
        result.accessible_label = Some(format!("{} in {}", result.text, subject(&effect.subject)));
        result
    }
}

fn prior(p: &Effect) -> Option<(&Subject, GrantComparison, ProficiencyState)> {
    let guard = p.eligibility.as_ref().or(p.activation.as_ref())?;
    let guard = match guard {
        Guard::All(terms)
            if terms
                .iter()
                .any(|t| matches!(t, Guard::DifferentPick { .. })) =>
        {
            terms
                .iter()
                .find(|t| matches!(t, Guard::PriorRank { .. }))?
        }
        _ => guard,
    };
    if let Guard::PriorRank {
        subject,
        comparison,
        rank,
    } = guard
    {
        Some((subject, *comparison, *rank))
    } else {
        None
    }
}

fn state(s: ProficiencyState) -> &'static str {
    s.earned().map(rank).unwrap_or("Untrained")
}

pub(super) fn standing(s: ProficiencyState) -> &'static str {
    match s.earned() {
        None => "untrained",
        Some(atlas_domain::ProficiencyRank::Trained) => "trained",
        Some(atlas_domain::ProficiencyRank::Expert) => "an expert",
        Some(atlas_domain::ProficiencyRank::Master) => "a master",
        Some(atlas_domain::ProficiencyRank::Legendary) => "legendary",
    }
}

fn comparison(grant: &Grant, routes: &Routes) -> Option<Table> {
    let mut choices = BTreeMap::new();
    let mut columns = BTreeMap::new();
    for b in &grant.effects {
        let p = &b.effect;
        let (skill, GrantComparison::Exact, from) = prior(p)? else {
            return None;
        };
        if skill != &p.subject || p.level.is_some() || !b.members.is_empty() || p.decision.is_some()
        {
            return None;
        }
        let key = from.earned();
        columns.insert(key, format!("If {}", state(from).to_lowercase()));
        let options = choices.entry(subject(skill)).or_insert_with(BTreeMap::new);
        if options.insert(key, routes.destination(p)).is_some() {
            return None;
        }
    }
    if columns.len() < 2 || choices.values().any(|v| v.len() != columns.len()) {
        return None;
    }
    let mut headers = vec!["Skill".into()];
    headers.extend(columns.into_values());
    let rows = choices
        .into_iter()
        .map(|(name, values)| Row {
            cells: std::iter::once(cell(name))
                .chain(values.into_values())
                .collect(),
        })
        .collect();
    Some(Table {
        label: if grant.picks > 0 {
            "Choose one skill"
        } else {
            "Skill ranks"
        }
        .into(),
        columns: headers,
        rows,
    })
}

fn options(grant: &Grant, routes: &Routes) -> Option<Table> {
    let mut groups = BTreeMap::new();
    for b in &grant.effects {
        let p = &b.effect;
        let Some(Decision::OptionLabel { token, tradition }) = &p.decision else {
            return None;
        };
        let label = option_label(token, tradition.as_deref())?;
        let (dest, labels) = groups
            .entry((subject(&p.subject), p.rank))
            .or_insert_with(|| (routes.destination(p), BTreeSet::new()));
        dest.text = dest.accessible_label.clone()?;
        labels.insert(label);
    }
    let rows = groups
        .into_values()
        .map(|(dest, labels)| Row {
            cells: vec![
                dest,
                cell(labels.into_iter().collect::<Vec<_>>().join(", ")),
            ],
        })
        .collect();
    Some(Table {
        label: "Skill choices".into(),
        columns: vec!["Proficiency".into(), "Choice".into()],
        rows,
    })
}

fn transitions(grant: &Grant) -> Option<Table> {
    let mut rows = BTreeMap::new();
    let mut minimum = false;
    for b in &grant.effects {
        let p = &b.effect;
        let (skill, comparison, from) = prior(p)?;
        if skill != &p.subject || p.level.is_some() {
            return None;
        }
        let mut label = state(from).to_owned();
        match comparison {
            GrantComparison::Exact => {}
            GrantComparison::AtLeast => {
                minimum = true;
                label.push_str(" or higher");
            }
            GrantComparison::AtMost => label.push_str(" or lower"),
            _ => return None,
        }
        let dest = rank(p.rank);
        if let Some((_, existing)) = rows.insert(from.earned(), (label, dest))
            && existing != dest
        {
            return None;
        }
    }
    if rows.len() < 2 {
        return None;
    }
    let rows = rows
        .into_values()
        .map(|(before, after)| Row {
            cells: vec![cell(before), cell(after)],
        })
        .collect();
    Some(Table {
        label: "Skill ranks".into(),
        columns: vec![
            "Current rank".into(),
            if minimum {
                "Minimum rank".into()
            } else {
                "Granted rank".into()
            },
        ],
        rows,
    })
}

fn schedule(
    grant: &Grant,
    timing: &[OutcomeTiming],
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
) -> crate::AppServiceResult<Option<Table>> {
    let mut stages = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut features = BTreeSet::new();
    let open = grant.effects.iter().any(|b| !b.members.is_empty())
        || matches!(
            grant.effects[0].effect.subject,
            Subject::RestrictedLore { .. }
        );
    for (b, time) in grant.effects.iter().zip(timing) {
        let p = &b.effect;
        if let Some(stage) = &p.stage {
            for key in stage.feature.iter() {
                features.insert(RecordKey::parse(key).map_err(graph::invalid_artifact)?);
            }
        }
        if !open {
            names.insert(subject(&p.subject));
        }
        stages
            .entry((p.rank, p.level, time.earliest_level))
            .or_insert_with(Vec::new)
            .push(p);
    }
    if stages.len() < 2 || stages.keys().all(|(_, level, _)| level.is_none()) {
        return Ok(None);
    }
    let records = graph::summaries(retrieval, features.iter())?;
    let mut columns = vec!["When".into()];
    let mut rows = vec![];
    let count = usize::from(grant.picks.max(1));
    let mut current = vec![None; count];
    if open {
        for i in 0..count {
            columns.push(match (count, i) {
                (1, _) => "Rank".into(),
                (2, 0) => "First skill".into(),
                (2, 1) => "Second skill".into(),
                _ => format!("Skill {}", i + 1),
            });
        }
    } else {
        columns.extend(names.iter().map(ToString::to_string));
    }
    let mut linked = BTreeSet::new();
    for ((r, level, earliest), effects) in stages {
        let mut when = cell(level.map_or_else(
            || match grant.effects[0].effect.lifetime {
                atlas_domain::GrantLifetime::Temporary {
                    trigger: atlas_domain::OutcomeTrigger::DailyPreparations,
                    ..
                } => "Daily preparations".into(),
                atlas_domain::GrantLifetime::Temporary { .. } => "When active".into(),
                _ => "When acquired".into(),
            },
            |l| format!("Level {l}"),
        ));
        if let Some(stage) = &effects[0].stage
            && let Some(feature) = &stage.feature
        {
            let key = RecordKey::parse(feature).map_err(graph::invalid_artifact)?;
            let title = records
                .get(&key)
                .map(record_title)
                .unwrap_or_else(|| stage.label.clone());
            when.text = match (level, earliest) {
                (Some(l), Some(e)) if l == e => format!("{} · Level {l}", stage.label),
                (_, Some(l)) => format!("{} · Level {l} or later", stage.label),
                _ => stage.label.clone(),
            };
            if linked.insert(key.clone()) {
                when.feature = Some(navigation(&key, retrieval));
                when.accessible_label = Some(title);
            }
        }
        let mut cells = vec![when];
        if open {
            for effect in effects {
                current[usize::from(effect.pick().unwrap_or(1) - 1)] = Some(r);
            }
            cells.extend(current.iter().map(|r| cell(r.map(rank).unwrap_or("—"))));
        } else {
            for name in &names {
                let dest = effects
                    .iter()
                    .find(|p| subject(&p.subject) == *name)
                    .map(|p| routes.destination(p))
                    .unwrap_or_else(|| cell("—"));
                cells.push(dest);
            }
        }
        rows.push(Row { cells });
    }
    let temporary = grant.effects[0].effect.lifetime.duration() == OutcomeDuration::Temporary;
    Ok(Some(Table {
        label: if !grant.effects.iter().all(|b| {
            matches!(
                b.effect.subject,
                Subject::Skill { .. }
                    | Subject::SkillGroup { .. }
                    | Subject::Lore { .. }
                    | Subject::RestrictedLore { .. }
            )
        }) {
            "Proficiency ranks"
        } else if temporary {
            "Temporary skill ranks"
        } else {
            "Skill ranks"
        }
        .into(),
        columns,
        rows,
    }))
}

pub(in crate::progression) fn grant_view(
    key: &RecordKey,
    grant: Grant,
    timing: Vec<OutcomeTiming>,
    paths: &[OutcomePath],
    retrieval: &AtlasRetrievalService,
) -> crate::AppServiceResult<View> {
    let routes = Routes(
        paths
            .iter()
            .filter_map(|path| match &path.outcome {
                ProgressionOutcome::Proficiency(p) if p.grant_key.as_ref() == Some(&grant.key) => {
                    Some((p.as_ref(), graph::outcome_id(path)))
                }
                _ => None,
            })
            .collect(),
    );
    let browse_skills = grant.effects.iter().any(|b| !b.members.is_empty());
    let mut rank_table = comparison(&grant, &routes);
    if rank_table.is_none() && browse_skills {
        rank_table = transitions(&grant);
    }
    let represents_prior = rank_table.is_some();
    let mut table = rank_table.or_else(|| options(&grant, &routes));
    let scheduled = table.is_none();
    if scheduled {
        table = schedule(&grant, &timing, &routes, retrieval)?;
    }
    let mut seen = BTreeSet::new();
    let destinations = routes
        .0
        .iter()
        .filter(|(p, _)| seen.insert((subject(&p.subject), p.rank)))
        .filter(|(_, id)| {
            !table
                .iter()
                .flat_map(|t| &t.rows)
                .flat_map(|r| &r.cells)
                .any(|c| c.route_id.as_ref() == Some(id))
        })
        .map(|(_, id)| id.clone())
        .collect();
    let first = &grant.effects[0].effect;
    let mut notes = vec![];
    let restricted = matches!(first.subject, Subject::RestrictedLore { .. });
    let named = grant
        .effects
        .iter()
        .filter(|b| b.members.is_empty())
        .map(|b| &b.effect)
        .collect::<Vec<_>>();
    let same_prior = named
        .first()
        .and_then(|p| prior(p))
        .filter(|(_, comparison, from)| {
            *comparison == GrantComparison::Exact
                && named.iter().all(|p| {
                    prior(p) == Some((&p.subject, *comparison, *from)) && p.rank == first.rank
                })
        });
    let fallback = browse_skills && !named.is_empty();
    let summary = if restricted {
        let skills = grant
            .effects
            .iter()
            .map(|b| subject(&b.effect.subject))
            .collect::<BTreeSet<_>>();
        Some(format!(
            "{}.",
            skills.into_iter().collect::<Vec<_>>().join(" and ")
        ))
    } else if fallback {
        for branch in grant.effects.iter().filter(|b| !b.members.is_empty()) {
            if branch.effect.restrictions.is_empty()
                && let Some(guard) = &branch.effect.availability
                && let Some(when) = condition(guard)
            {
                notes.push(format!(
                    "If {when}, become {} in another skill of your choice instead.",
                    rank(branch.effect.rank).to_lowercase()
                ));
            }
        }
        let choice = match grant.picks {
            2 => "Choose two different skills from the list.",
            _ if same_prior.is_some_and(|(_, _, s)| s == ProficiencyState::Untrained) => {
                "Choose one of these skills you’re untrained in."
            }
            _ if named.len() > 1 => "Choose one of these skills.",
            _ => "",
        };
        (!choice.is_empty()).then(|| choice.into())
    } else if browse_skills {
        let count = if grant.picks == 2 {
            "two different skills"
        } else {
            "one skill"
        };
        if first.increase_from().is_some() && grant.picks > 1 {
            Some(format!(
                "Choose {count}. Increase each by one rank as shown."
            ))
        } else if first.increase_from().is_some() {
            Some("Increase one skill by one rank.".into())
        } else if table.is_some() {
            Some(format!("Choose {count}."))
        } else {
            let except = atlas_record::progression::STANDARD_SKILLS
                .iter()
                .filter(|s| {
                    !grant
                        .effects
                        .iter()
                        .flat_map(|b| &b.members)
                        .any(|m| m.name == **s)
                })
                .copied()
                .collect::<Vec<_>>();
            if !except.is_empty() && first.restrictions.is_empty() {
                notes.push(format!("Excludes {}.", except.join(", ")));
            }
            if matches!(first.decision, Some(Decision::GameMaster)) {
                Some(format!(
                    "You become {} in the skill the GM selects.",
                    standing(ProficiencyState::Ranked(first.rank))
                ))
            } else {
                let qualifier = prior(first)
                    .map(|(_, _, s)| format!(" you’re {} in", standing(s)))
                    .unwrap_or_default();
                let award = format!(
                    "{} in {count}{qualifier}.",
                    standing(ProficiencyState::Ranked(first.rank))
                );
                Some(match first.lifetime.parent() {
                    Some(parent) => format!("When you use {parent}, become {award}"),
                    None => format!("Become {award}"),
                })
            }
        }
    } else if grant.picks > 1 {
        Some(
            match first.subject {
                Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::UndeadLore,
                } => "Choose two different types of undead.",
                _ => "Choose two different skills.",
            }
            .into(),
        )
    } else if grant.picks == 1 && named.len() > 1 && first.decision.is_none() {
        let noun = match first.subject {
            Subject::SavingThrow { .. }
                if named
                    .iter()
                    .all(|p| matches!(p.subject, Subject::SavingThrow { .. })) =>
            {
                "saving throw"
            }
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore,
            } => "Lore skill",
            Subject::Skill { .. } | Subject::Lore { .. } => "skill",
            _ => "option",
        };
        let qualifier = same_prior
            .map(|(_, _, s)| format!(" you’re {} in", standing(s)))
            .unwrap_or_default();
        Some(format!("Choose one {noun}{qualifier}."))
    } else {
        None
    };
    let shared_prior = same_prior.is_some() && grant.picks == 1 && named.len() > 1;
    let mut view = View {
        id: format!("{key}:{}", grant.key),
        heading: "Proficiencies".into(),
        summary,
        notes,
        table,
        destinations,
        browse_skills,
        grant,
        timing,
    };
    let mut extra = vec![];
    if view.grant.effects.iter().any(|b| {
        b.effect.increase_from().is_some()
            && matches!(
                b.effect.subject,
                Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnyLore
                }
            )
    }) {
        extra.push("Use each increase on the same Lore skill you chose.".into());
    }
    for b in &view.grant.effects {
        let p = &b.effect;
        for text in &p.restrictions {
            extra.push(super::qualification_note(p, text, Some(view.grant.picks)));
        }
        extra.extend(lifetime_note(p));
        if p.stage.is_none() {
            if scheduled
                && view.table.is_some()
                && !browse_skills
                && let Some(guard) = &p.eligibility
            {
                let label = subject(&p.subject);
                extra.push(match condition(guard) {
                    Some(when) => format!("The ranks for {label} apply if {when}."),
                    None => format!("{label} — {}", super::CHECK_CONDITION),
                });
            }
            if let Some(c) = &p.availability
                && !fallback
                && (browse_skills || p.eligibility.is_none())
            {
                extra.push(restriction(c));
            }
            if let Some(c) = &p.activation
                && !(represents_prior && p.eligibility.is_none())
                && !c.implied_by(p)
                && (view.table.is_some() || p.eligibility.is_some())
            {
                extra.push(restriction(c));
            }
        }
        if view.table.is_none() {
            if let Some(Decision::GameMaster) = p.decision
                && p.restrictions.is_empty()
            {
                extra.push("The GM chooses the skill.".into());
            }
            if let Some(Decision::LoreAlternative { restriction }) = &p.decision {
                extra.push(format!("You can instead choose {restriction}."));
            }
            if let Some(c) = p.eligibility.as_ref().or(p.activation.as_ref())
                && !browse_skills
                && !shared_prior
                && !c.implied_by(p)
            {
                if let Some(text) = condition(c) {
                    extra.push(format!(
                        "{} in {} applies if {text}.",
                        rank(p.rank),
                        subject(&p.subject)
                    ));
                } else if p.eligibility.is_none() {
                    extra.push(restriction(c));
                }
            }
            if restricted || p.level.is_some() {
                let when = p
                    .level
                    .map_or_else(String::new, |l| format!(" at level {l}"));
                extra.push(format!("{} proficiency{when}.", rank(p.rank)));
            }
        }
    }
    for text in extra {
        note(&mut view, text);
    }
    Ok(view)
}
