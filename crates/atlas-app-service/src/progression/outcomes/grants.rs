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
    GrantComparison, OutcomeCondition as Guard, OutcomeDuration,
    ProficiencyAlternative as Alternative, ProficiencyDecision as Decision,
    ProficiencyGrant as Grant, ProficiencyOutcome as Effect, ProficiencyState,
    ProficiencySubject as Subject, ProgressionOutcome, RecordKey,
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
struct Routes<'a>(Vec<(&'a Effect, String)>);
impl Routes<'_> {
    fn destination(&self, effect: &Effect) -> Cell {
        let mut result = cell(rank(effect.rank));
        result.route_id = self
            .0
            .iter()
            .find(|(p, _)| {
                p.rank == effect.rank
                    && p.subject == effect.subject
                    && p.level == effect.level
                    && p.option == effect.option
            })
            .map(|(_, id)| id.clone());
        result.accessible_label = Some(format!("{} in {}", result.text, subject(&effect.subject)));
        result
    }
}

fn prior(p: &Effect) -> Option<(&Subject, GrantComparison, ProficiencyState)> {
    let guard = p.eligibility.as_ref().or(p.activation.as_ref())?;
    let guard = match guard {
        Guard::All(terms) => match terms.as_slice() {
            [rank @ Guard::PriorRank { .. }, Guard::DifferentPick { .. }]
            | [Guard::DifferentPick { .. }, rank @ Guard::PriorRank { .. }] => rank,
            _ => return None,
        },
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

fn comparison(grant: &Alternative, routes: &Routes) -> Option<Table> {
    let mut choices = BTreeMap::new();
    let mut columns = BTreeMap::new();
    for b in &grant.effects {
        let p = &b.effect;
        let (skill, GrantComparison::Exact, from) = prior(p)? else {
            return None;
        };
        if skill != &p.subject
            || p.level.is_some()
            || !b.effect.members.is_empty()
            || p.decision.is_some()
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

fn options(grant: &Alternative, routes: &Routes) -> Option<Table> {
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

fn transitions(grant: &Alternative) -> Option<Table> {
    if grant.picks != 1 {
        return None;
    }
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
        if let Some(existing) = rows.insert(from.earned(), (label.clone(), dest))
            && existing != (label, dest)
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
    grant: &Alternative,
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
) -> crate::AppServiceResult<Option<Table>> {
    let mut stages = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut features = BTreeSet::new();
    let open = grant.effects.iter().any(|b| !b.effect.members.is_empty())
        || matches!(
            grant.effects[0].effect.subject,
            Subject::RestrictedLore { .. }
        );
    for b in &grant.effects {
        let time = b.timing;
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
            |l| match earliest {
                Some(e) if e > l && effects.iter().all(|p| p.stage.is_none()) => {
                    format!("When acquired (level {l} benefit)")
                }
                _ => format!("Level {l}"),
            },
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
                (Some(l), Some(e)) => {
                    format!("{} · Level {e} or later (requires level {l})", stage.label)
                }
                (Some(l), None) => format!("{} · Requires level {l}", stage.label),
                (None, Some(l)) => format!("{} · Level {l} or later", stage.label),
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

fn pick_label(choice: &Alternative) -> String {
    match (choice.picks, choice.distinct) {
        (1, _) => "one skill".into(),
        (2, true) => "two different skills".into(),
        (2, false) => "two skills".into(),
        (n, true) => format!("{n} different skills"),
        (n, false) => format!("{n} skills"),
    }
}

fn shared_prior(choice: &Alternative) -> Option<ProficiencyState> {
    let (_, GrantComparison::Exact, from) = prior(&choice.effects.first()?.effect)? else {
        return None;
    };
    choice
        .effects
        .iter()
        .all(|b| prior(&b.effect) == Some((&b.effect.subject, GrantComparison::Exact, from)))
        .then_some(from)
}

/// A pair of specified increases is an assignment, not a menu of
/// transitions. Only collapse the rows if both positions have the same pool.
fn assigned_increases(choice: &Alternative) -> Option<String> {
    if choice.picks != 2 || !choice.distinct {
        return None;
    }
    let mut fixed = Vec::new();
    let mut domains = [BTreeSet::new(), BTreeSet::new()];
    let mut ranks = [None, None];
    for b in &choice.effects {
        let p = &b.effect;
        if p.pick().is_none()
            && p.selection == atlas_domain::OutcomeSelection::Fixed
            && prior(p).is_none()
            && p.level.is_none()
        {
            fixed.push(format!(
                "Become {} in {}. ",
                standing(ProficiencyState::Ranked(p.rank)),
                subject(&p.subject)
            ));
            continue;
        }
        let i = usize::from(p.pick()?.checked_sub(1)?);
        let slot = ranks.get_mut(i)?;
        let from = p.increase_from()?;
        if p.level.is_some()
            || prior(p) != Some((&p.subject, GrantComparison::Exact, from))
            || slot
                .replace((from, p.rank))
                .is_some_and(|old| old != (from, p.rank))
        {
            return None;
        }
        match &p.subject {
            Subject::Skill { name } => {
                domains[i].insert(name.as_str());
            }
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnySkill,
            } if !p.members.is_empty() => {
                domains[i].extend(p.members.iter().map(|m| m.name.as_str()));
            }
            _ => return None,
        }
    }
    let [Some(a), Some(b)] = ranks else {
        return None;
    };
    let fixed = fixed.concat();
    if domains[0] != domains[1] {
        let list = |i: usize| domains[i].iter().copied().collect::<Vec<_>>().join(", ");
        return Some(format!(
            "{fixed}Choose two different skills. Increase one {} skill to {} ({}). Increase one {} skill to {} ({}).",
            state(a.0).to_lowercase(),
            rank(a.1).to_lowercase(),
            list(0),
            state(b.0).to_lowercase(),
            rank(b.1).to_lowercase(),
            list(1)
        ));
    }
    let (a, b) = if a.1 < b.1 { (a, b) } else { (b, a) };
    if a == b {
        return None;
    }
    let pool = if choice.effects.iter().all(|b| b.effect.members.is_empty()) {
        let labels = domains[0].iter().copied().collect::<Vec<_>>();
        let (last, others) = labels.split_last()?;
        let names = if let [first] = others {
            format!("{first} and {last}")
        } else {
            format!("{}, and {last}", others.join(", "))
        };
        format!("Choose from {names}. ")
    } else {
        String::new()
    };
    Some(format!(
        "{fixed}{pool}Increase one {} skill to {} and a different {} skill to {}.",
        state(a.0).to_lowercase(),
        rank(a.1).to_lowercase(),
        state(b.0).to_lowercase(),
        rank(b.1).to_lowercase()
    ))
}

fn replacement_summary(choice: &Alternative) -> Option<String> {
    let change = choice.replacement.as_ref()?;
    if choice.picks == 2 {
        let position = |i| {
            choice
                .effects
                .iter()
                .find(|b| b.effect.pick() == Some(i))
                .map(|b| &b.effect)
        };
        let first = position(1)?;
        let second = position(2)?;
        let qualification = |p: &Effect| prior(p).map(|(_, c, r)| (c, r));
        if qualification(first) != qualification(second)
            || first.rank != second.rank
            || first.members != second.members
        {
            let describe = |p: &Effect| {
                let skill = if p.members.is_empty() {
                    subject(&p.subject).into_owned()
                } else if first.members == second.members {
                    "one skill".into()
                } else {
                    format!(
                        "one of {}",
                        p.members
                            .iter()
                            .map(|m| m.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let requirement = match prior(p) {
                    Some((s, GrantComparison::Exact, r)) if s == &p.subject => {
                        format!(" you’re {} in", standing(r))
                    }
                    _ => String::new(),
                };
                format!(
                    "become {} in {skill}{requirement}",
                    standing(ProficiencyState::Ranked(p.rank))
                )
            };
            return Some(format!(
                "If {}, choose two different skills instead. For the first, {}. For the second, {}.",
                change.condition,
                describe(first),
                describe(second)
            ));
        }
    }
    Some(super::replacement_note(
        change,
        &choice.effects.first()?.effect,
        choice.picks,
    ))
}

fn summary(choice: &Alternative, table: bool) -> Option<String> {
    use atlas_domain::OutcomeSelection::{Fixed, Named};
    if choice.picks == 2 && choice.effects.iter().any(|b| b.effect.selection == Fixed) {
        let mut selected = choice.clone();
        selected.effects.retain(|b| b.effect.selection != Fixed);
        let fixed = choice
            .effects
            .iter()
            .filter(|b| b.effect.selection == Fixed)
            .map(|b| {
                format!(
                    "Become {} in {}. ",
                    standing(ProficiencyState::Ranked(b.effect.rank)),
                    subject(&b.effect.subject)
                )
            })
            .collect::<String>();
        return Some(format!("{fixed}{}", summary(&selected, table)?));
    }
    let first = &choice.effects.first()?.effect;
    let qualifier = shared_prior(choice)
        .map(|s| format!(" you’re {} in", standing(s)))
        .unwrap_or_default();
    if matches!(first.subject, Subject::RestrictedLore { .. }) {
        let names = choice
            .effects
            .iter()
            .map(|b| subject(&b.effect.subject))
            .collect::<BTreeSet<_>>();
        return Some(format!(
            "{}.",
            names.into_iter().collect::<Vec<_>>().join(" and ")
        ));
    }
    if !first.members.is_empty() {
        let count = pick_label(choice);
        if first.increase_from().is_some() {
            return Some(if choice.picks > 1 {
                format!("Choose {count}. Increase each by one rank as shown.")
            } else {
                "Increase one skill by one rank.".into()
            });
        }
        if table {
            return Some(format!("Choose {count}."));
        }
        let rank = standing(ProficiencyState::Ranked(first.rank));
        if matches!(first.decision, Some(Decision::GameMaster)) {
            return Some(format!("You become {rank} in the skill the GM selects."));
        }
        let award = format!("{rank} in {count}{qualifier}.");
        return Some(match first.lifetime.parent() {
            Some(parent) => format!("When you use {parent}, become {award}"),
            None => format!("Become {award}"),
        });
    }
    if choice.picks == 0 {
        return None;
    }
    if choice.picks > 1 {
        let count = match first.subject {
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::UndeadLore,
            } if choice.distinct => "two different types of undead".into(),
            _ => pick_label(choice),
        };
        return Some(format!("Choose {count}."));
    }
    let mut fixed = vec![];
    let mut named = vec![];
    for branch in &choice.effects {
        let p = &branch.effect;
        let names = match p.selection {
            Fixed => &mut fixed,
            Named => &mut named,
            _ => continue,
        };
        let label = subject(&p.subject);
        if !names.contains(&label) {
            names.push(label)
        }
    }
    if !fixed.is_empty() && !named.is_empty() {
        let options = match named.as_slice() {
            [a, b] => format!("either {a} or {b}"),
            [rest @ .., last] => format!("one of {}, or {last}", rest.join(", ")),
            _ => return None,
        };
        let targets = format!("{} and {options}", fixed.join(" and "));
        if let Some(from) = first.increase_from()
            && choice
                .effects
                .iter()
                .all(|b| b.effect.increase_from() == Some(from))
        {
            return Some(format!(
                "Increase your proficiency in {targets} from {} to {}.",
                state(from).to_lowercase(),
                rank(first.rank).to_lowercase()
            ));
        }
        let rank = standing(ProficiencyState::Ranked(first.rank));
        return Some(format!("Become {rank} in {targets}."));
    }
    if choice.effects.len() <= 1 || first.decision.is_some() {
        return None;
    }
    let noun = match first.subject {
        Subject::SavingThrow { .. }
            if choice
                .effects
                .iter()
                .all(|b| matches!(b.effect.subject, Subject::SavingThrow { .. })) =>
        {
            "saving throw"
        }
        Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        } => "Lore skill",
        Subject::Skill { .. } | Subject::Lore { .. } => "skill",
        _ => "option",
    };
    Some(format!("Choose one {noun}{qualifier}."))
}

// Resolve eligibility and activation independently. A comparison table
// accounts only for the predicate that supplied its own input rank.
fn branch_guards(p: &Effect, prior_shown: bool) -> Vec<Guard> {
    let mut guards = Vec::new();
    for (guard, covered) in [
        (&p.availability, false),
        (&p.eligibility, prior_shown),
        (&p.activation, prior_shown && p.eligibility.is_none()),
    ] {
        if !covered
            && let Some(other) = guard
                .as_ref()
                .and_then(|g| super::remaining_condition(g, p))
            && !guards.contains(&other)
        {
            guards.push(other);
        }
    }
    guards
}

fn describe_conditions(
    choice: &Alternative,
    has_table: bool,
    prior_in_table: bool,
    summary: bool,
) -> Vec<String> {
    let mut notes = Vec::new();
    let mut add = |note: String| {
        if !notes.contains(&note) {
            notes.push(note)
        }
    };
    let first = &choice.effects[0].effect;
    let open = !first.members.is_empty();
    let shared = summary && shared_prior(choice).is_some() && (open || choice.effects.len() > 1);
    let by_effect = choice
        .effects
        .iter()
        .map(|b| branch_guards(&b.effect, prior_in_table || shared))
        .collect::<Vec<_>>();
    for (i, b) in choice.effects.iter().enumerate() {
        let p = &b.effect;
        if p.increase_from().is_some()
            && matches!(
                p.subject,
                Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnyLore
                }
            )
        {
            add("Use each increase on the same Lore skill you chose.".into());
        }
        for text in &p.restrictions {
            add(text.clone())
        }
        if let Some(text) = lifetime_note(p) {
            add(text)
        }
        if p.stage.is_some() {
            continue;
        }
        if !has_table {
            if matches!(p.decision, Some(Decision::GameMaster))
                && !open
                && p.restrictions.is_empty()
            {
                add("The GM chooses the skill.".into());
            }
            if let Some(Decision::LoreAlternative { restriction }) = &p.decision {
                add(format!("You can instead choose {restriction}."));
            }
        }
        let label = subject(&p.subject);
        let when = p
            .level
            .filter(|_| !has_table)
            .map(|l| format!(" at level {l}"))
            .unwrap_or_default();
        let explicit_level = !when.is_empty();
        let mut level_shown = false;
        for guard in &by_effect[i] {
            if !explicit_level
                && by_effect
                    .iter()
                    .all(|conditions| conditions.contains(guard))
            {
                if i == 0 {
                    add(restriction(guard));
                }
            } else if let Some(text) = condition(guard) {
                let stage = if level_shown { "" } else { &when };
                add(format!(
                    "{} in {label}{stage} applies if {text}.",
                    rank(p.rank)
                ));
                level_shown = true;
            } else {
                add(format!(
                    "{} in {label} — {}",
                    rank(p.rank),
                    restriction(guard)
                ));
            }
        }
        if explicit_level && !level_shown
            || !has_table && matches!(p.subject, Subject::RestrictedLore { .. })
        {
            add(format!("{} proficiency{when}.", rank(p.rank)));
        }
    }
    notes
}

pub(in crate::progression) fn grant_view(
    key: &RecordKey,
    grant: Grant,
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
    let choice = &grant.alternatives[0];
    let browse_skills = grant.branches().any(|(_, b)| !b.effect.members.is_empty());
    let assignment = assigned_increases(choice);
    let assigned = assignment.is_some();
    let rank_table = if assigned {
        None
    } else if choice.effects.iter().all(|b| !b.effect.members.is_empty()) {
        transitions(choice)
    } else {
        comparison(choice, &routes)
    };
    let prior_in_table = assigned || rank_table.is_some();
    let table = match rank_table.or_else(|| options(choice, &routes)) {
        Some(t) => Some(t),
        None => schedule(choice, &routes, retrieval)?,
    };
    let summary = assignment.or_else(|| summary(choice, table.is_some()));
    let mut notes = describe_conditions(choice, table.is_some(), prior_in_table, summary.is_some());
    notes.extend(grant.alternatives.iter().filter_map(replacement_summary));
    let mut seen = Vec::new();
    let destinations = routes
        .0
        .iter()
        .filter(|(p, _)| {
            let key = (&p.subject, p.rank);
            if seen.contains(&key) {
                return false;
            }
            seen.push(key);
            true
        })
        .filter(|(_, id)| {
            !table
                .iter()
                .flat_map(|t| &t.rows)
                .flat_map(|r| &r.cells)
                .any(|c| c.route_id.as_ref() == Some(id))
        })
        .map(|(_, id)| id.clone())
        .collect();
    Ok(View {
        id: format!("{key}:{}", grant.key),
        heading: super::section(atlas_app_model::ProgressionOutcomeSectionKind::Proficiencies),
        summary,
        notes,
        table,
        destinations,
        browse_skills,
        grant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_domain::{
        GrantExpression, GrantOption, OutcomeSelection, OutcomeTiming, OutcomeTrigger,
        ProficiencyBranch, ProficiencyRank,
    };

    fn award(name: &str, selection: OutcomeSelection) -> ProficiencyBranch {
        let mut effect = Effect::fixed(
            "/system/rules/1".into(),
            Subject::Skill { name: name.into() },
            ProficiencyRank::Trained,
        );
        effect.selection = selection;
        ProficiencyBranch {
            effect,
            timing: OutcomeTiming {
                trigger: OutcomeTrigger::Acquisition,
                earliest_level: None,
            },
        }
    }
    fn choice(picks: u8, effects: Vec<ProficiencyBranch>) -> Alternative {
        Alternative {
            picks,
            distinct: false,
            effects,
            replacement: None,
        }
    }
    fn feature(name: &str) -> Guard {
        Guard::Grant(GrantExpression::Option {
            family: GrantOption::Feature,
            value: name.into(),
            producer: None,
            label_token: None,
        })
    }

    #[test]
    fn position_assignments_require_matching_domains_and_keep_other_guards() {
        let mut mixed = choice(2, vec![]);
        mixed.distinct = true;
        for (position, rank) in [(2, ProficiencyRank::Expert), (1, ProficiencyRank::Master)] {
            for skill in ["Society", "Crafting"] {
                let mut b = award(skill, OutcomeSelection::Named);
                let p = &mut b.effect;
                p.rank = rank;
                p.decision = Some(Decision::Pick { position, count: 2 });
                p.change = atlas_domain::ProficiencyChange::IncreaseOne;
                p.eligibility = Some(Guard::PriorRank {
                    subject: p.subject.clone(),
                    comparison: GrantComparison::Exact,
                    rank: rank.preceding(),
                });
                p.activation = Some(feature("vindicator"));
                mixed.effects.push(b);
            }
        }
        assert_eq!(
            assigned_increases(&mixed).as_deref(),
            Some(
                "Choose from Crafting and Society. Increase one trained skill to expert and a different expert skill to master."
            )
        );
        assert_eq!(describe_conditions(&mixed, false, true, true).len(), 1);
        mixed.effects.pop();
        assert_eq!(
            assigned_increases(&mixed).unwrap(),
            "Choose two different skills. Increase one expert skill to master (Society). Increase one trained skill to expert (Crafting, Society)."
        );
        assert!(transitions(&mixed).is_none());
        mixed.effects.push(award("Nature", OutcomeSelection::Fixed));
        assert!(
            assigned_increases(&mixed)
                .unwrap()
                .starts_with("Become trained in Nature. Choose two different skills.")
        );
    }
    #[test]
    fn fixed_awards_survive_open_picks_in_either_order() {
        let mut pair = choice(2, vec![award("Nature", OutcomeSelection::Fixed)]);
        pair.distinct = true;
        for position in [1, 2] {
            let mut b = award("Athletics", OutcomeSelection::Open);
            b.effect.members.push(atlas_domain::SkillBinding {
                name: format!("Option {position}"),
                option: None,
            });
            b.effect.subject = Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnySkill,
            };
            b.effect.decision = Some(Decision::Pick { position, count: 2 });
            pair.effects.push(b);
        }
        for _ in 0..2 {
            assert_eq!(
                summary(&pair, false).unwrap(),
                "Become trained in Nature. Become trained in two different skills."
            );
            pair.effects.reverse();
        }
        pair.effects.retain(|b| b.effect.pick().is_some());
        pair.replacement = Some(atlas_domain::ProficiencyReplacement {
            condition: "you qualify".into(),
            subjects: vec![pair.effects[0].effect.subject.clone()],
            scope: atlas_domain::ReplacementScope::Whole,
        });
        let note = replacement_summary(&pair).unwrap();
        assert!(note.find("Option 1").unwrap() < note.find("Option 2").unwrap());
    }
    #[test]
    fn incomplete_membership_does_not_create_an_exclusion() {
        let mut b = award("Athletics", OutcomeSelection::Open);
        b.effect.members.push(atlas_domain::SkillBinding {
            name: "Athletics".into(),
            option: Some(0),
        });
        b.effect.subject = Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnySkill,
        };
        let mut group = choice(1, vec![b]);
        assert!(describe_conditions(&group, false, false, true).is_empty());
        group.effects[0]
            .effect
            .restrictions
            .push("Choose a physical skill.".into());
        assert_eq!(
            describe_conditions(&group, false, false, true),
            ["Choose a physical skill."]
        );
    }

    #[test]
    fn simultaneous_awards_preserve_the_scope_of_a_named_choice() {
        use OutcomeSelection::{Fixed, Named};
        let fixed = choice(0, vec![award("Arcana", Fixed), award("Diplomacy", Fixed)]);
        assert_eq!(summary(&fixed, false), None);
        let mixed = choice(
            1,
            vec![
                award("Nature", Named),
                award("Survival", Fixed),
                award("Occultism", Named),
            ],
        );
        assert_eq!(
            summary(&mixed, false).as_deref(),
            Some("Become trained in Survival and either Nature or Occultism.")
        );
        let mut pair = choice(
            2,
            vec![
                award("Nature", Named),
                award("Medicine", Named),
                award("Arcana", Named),
            ],
        );
        assert_eq!(summary(&pair, false).as_deref(), Some("Choose two skills."));
        pair.distinct = true;
        assert_eq!(
            summary(&pair, false).as_deref(),
            Some("Choose two different skills.")
        );
    }

    #[test]
    fn an_increase_names_the_input_rank_for_both_required_and_selected_skills() {
        use OutcomeSelection::{Fixed, Named};
        let mut mixed = choice(
            1,
            vec![
                award("Medicine", Named),
                award("Deception", Fixed),
                award("Survival", Named),
            ],
        );
        for branch in &mut mixed.effects {
            branch.effect.rank = ProficiencyRank::Expert;
            branch.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
        }
        assert_eq!(
            summary(&mixed, false).as_deref(),
            Some(
                "Increase your proficiency in Deception and either Medicine or Survival from trained to expert."
            )
        );
    }

    #[test]
    fn repeated_destinations_retain_both_gates_and_their_independent_levels() {
        let mut one = award("Arcana", OutcomeSelection::Fixed);
        one.effect.level = Some(13);
        let minimum = Guard::Grant(GrantExpression::Level {
            level: 13,
            comparison: GrantComparison::AtLeast,
        });
        one.effect.activation = Some(Guard::All(vec![minimum.clone(), feature("divine-defense")]));
        let mut two = one.clone();
        two.effect.level = Some(15);
        two.effect.activation = Some(feature("vindicator"));
        let group = choice(0, vec![one.clone(), two]);
        let notes = describe_conditions(&group, false, false, false);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].matches("13").count(), 1);
        assert!(notes[0].contains("Divine Defense"));
        assert!(notes[1].contains("15") && notes[1].contains("Vindicator"));
        let reverse = super::super::notes(&one.effect).join(" ");
        assert!(!reverse.contains("13") && reverse.contains("Divine Defense"));
        for guard in [
            Guard::Any(vec![minimum.clone(), feature("divine-defense")]),
            Guard::Not(Box::new(minimum)),
        ] {
            assert_eq!(
                super::super::remaining_condition(&guard, &one.effect),
                Some(guard)
            );
        }
    }

    #[test]
    fn eligibility_never_masks_an_independent_activation() {
        let mut named = award("Religion", OutcomeSelection::Named);
        named.effect.eligibility = Some(Guard::PriorRank {
            subject: named.effect.subject.clone(),
            comparison: GrantComparison::Exact,
            rank: ProficiencyState::Untrained,
        });
        named.effect.activation = Some(feature("divine-defense"));
        let notes = describe_conditions(&choice(1, vec![named]), false, false, false).join(" ");
        assert!(notes.contains("untrained") && notes.contains("Divine Defense"));
    }
}
