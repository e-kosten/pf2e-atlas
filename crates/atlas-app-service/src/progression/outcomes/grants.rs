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
                    && p.producer == effect.producer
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

// When each option awards several proficiencies together, put its
// destinations on one row. A single award shared by many options is clearer
// the other way around, with all the matching choices next to one link.
fn bundled_options(grant: &Alternative, routes: &Routes) -> Option<Table> {
    let first = &grant.effects.first()?.effect;
    first.producer?;
    let mut options = BTreeMap::<_, Vec<&Effect>>::new();
    for branch in &grant.effects {
        let p = &branch.effect;
        if p.producer != first.producer
            || p.level.is_some()
            || p.stage.is_some()
            || p.lifetime != first.lifetime
            || p.eligibility.is_some()
            || p.activation.is_some()
            || p.availability.is_some()
            || p.increase_from().is_some()
            || !matches!(p.decision, Some(Decision::OptionLabel { .. }))
        {
            return None;
        }
        options.entry(p.option?).or_default().push(p);
    }
    let mut rows = Vec::new();
    let mut columns = Vec::new();
    for effects in options.values() {
        let Some(Decision::OptionLabel { token, tradition }) = &effects[0].decision else {
            return None;
        };
        if effects.len() < 2 || effects.iter().any(|p| p.decision != effects[0].decision) {
            return None;
        }
        let mut cells = vec![cell(option_label(token, tradition.as_deref())?)];
        let mut headers = vec!["Choice".into()];
        for p in effects {
            let kind = match p.subject {
                Subject::Skill { .. } => "skill",
                Subject::Lore { .. } => "Lore",
                _ => return None,
            };
            headers.push(format!("{} {kind}", rank(p.rank)));
            let mut dest = routes.destination(p);
            dest.text = subject(&p.subject).into_owned();
            cells.push(dest);
        }
        if columns.is_empty() {
            columns = headers;
        } else if columns != headers {
            return None;
        }
        rows.push(Row { cells });
    }
    let headers = columns
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let prior = columns[..index].iter().filter(|h| *h == label).count();
            if prior == 0 && !columns[index + 1..].contains(label) {
                label.clone()
            } else {
                format!("{label} {}", prior + 1)
            }
        })
        .collect();
    Some(Table {
        label: "Proficiencies by choice".into(),
        columns: headers,
        rows,
    })
}

fn options(grant: &Alternative, routes: &Routes) -> Option<Table> {
    if let Some(table) = bundled_options(grant, routes) {
        return Some(table);
    }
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

// A verified source can supply several ranks before this provider is
// available. A range describes the rank reached, never a new indexed grant.
struct Ranges {
    table: Table,
    subject: Option<String>,
    folded_routes: Vec<String>,
}

fn effective_ranks(choice: &Alternative, routes: &Routes) -> Option<Ranges> {
    use atlas_domain::{OutcomeTrigger, ProficiencyChange};
    let mut tracks = BTreeMap::<String, Vec<&atlas_domain::ProficiencyBranch>>::new();
    for branch in &choice.effects {
        let p = &branch.effect;
        if !matches!(
            branch.timing.trigger,
            OutcomeTrigger::Acquisition | OutcomeTrigger::Level
        ) || p.lifetime.duration() != OutcomeDuration::Permanent
            || p.stage.is_some()
            || p.decision.is_some()
            || !p.members.is_empty()
            || p.eligibility.is_some()
            || p.activation.is_some()
            || p.availability.is_some()
        {
            return None;
        }
        let track = tracks.entry(subject(&p.subject).into_owned()).or_default();
        if let Some(previous) = track.last() {
            let prior = &previous.effect;
            if prior.subject != p.subject
                || prior.option != p.option
                || prior.selection != p.selection
                || prior.producer != p.producer
                || prior.restrictions != p.restrictions
                || prior.level >= p.level
                || !(p.increase_from() == Some(ProficiencyState::Ranked(prior.rank))
                    || (p.change == ProficiencyChange::GrantMinimum && prior.rank == p.rank))
                || previous.timing.earliest_level? > branch.timing.earliest_level?
            {
                return None;
            }
        } else if branch.timing.trigger != OutcomeTrigger::Acquisition
            || p.change != ProficiencyChange::GrantMinimum
        {
            return None;
        }
        track.push(branch);
    }

    // Keep options in separate columns only if their full stage boundaries agree.
    let (label, first) = tracks.first_key_value()?;
    if first.len() < 2
        || tracks.values().any(|track| {
            track.len() != first.len()
                || track
                    .iter()
                    .zip(first)
                    .any(|(a, b)| a.timing != b.timing || a.effect.level != b.effect.level)
        })
    {
        return None;
    }
    let single = (tracks.len() == 1).then(|| match first[0].effect.subject {
        Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        } => "Chosen Lore skill".into(),
        _ => label.clone(),
    });
    let mut columns = vec!["Character level".into()];
    if single.is_some() {
        columns.push("Rank".into());
    } else {
        columns.extend(tracks.keys().cloned());
    }
    let mut rows = Vec::new();
    let mut folded_routes = Vec::new();
    // Keep the last stage at each attainable level, then drop redundant
    // confirmations of the same ranks without breaking the previous interval.
    let mut changes = Vec::<(usize, u8)>::new();
    for (i, stage) in first.iter().enumerate() {
        let start = stage.timing.earliest_level?;
        if first.get(i + 1).and_then(|b| b.timing.earliest_level) == Some(start)
            || changes.last().is_some_and(|&(last, _)| {
                tracks
                    .values()
                    .all(|t| t[last].effect.rank == t[i].effect.rank)
            })
        {
            for track in tracks.values() {
                folded_routes.extend(routes.destination(&track[i].effect).route_id);
            }
        } else {
            changes.push((i, start));
        }
    }
    for (index, &(i, start)) in changes.iter().enumerate() {
        let next = changes.get(index + 1).map(|(_, level)| *level);
        let interval = match next {
            None => format!("{start}+"),
            Some(end) if end - 1 == start => start.to_string(),
            Some(end) => format!("{start}–{}", end - 1),
        };
        let mut cells = vec![cell(interval)];
        cells.extend(tracks.values().map(|t| routes.destination(&t[i].effect)));
        rows.push(Row { cells });
    }
    Some(Ranges {
        table: Table {
            label: single
                .as_ref()
                .map_or_else(|| "Proficiency ranks".into(), |s| format!("{s} ranks")),
            columns,
            rows,
        },
        subject: single,
        folded_routes,
    })
}

fn schedule(
    grant: &Alternative,
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
    records: &super::Records,
) -> crate::AppServiceResult<Option<Table>> {
    let mut stages = BTreeMap::new();
    let mut names = BTreeSet::new();
    let open = grant.effects.iter().any(|b| !b.effect.members.is_empty())
        || matches!(
            grant.effects[0].effect.subject,
            Subject::RestrictedLore { .. }
        );
    for b in &grant.effects {
        let time = b.timing;
        let p = &b.effect;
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

fn shared_prior(choice: &Alternative) -> Option<(GrantComparison, ProficiencyState)> {
    // A qualified summary describes a single input rank for every pick.
    // A decision made by a third party, a mixed award or a separate
    // activation still needs its own explanation.
    if choice.picks == 0
        || choice.effects.iter().any(|b| {
            let p = &b.effect;
            p.eligibility.is_none()
                || p.increase_from().is_some()
                || p.selection == atlas_domain::OutcomeSelection::Fixed
                || matches!(p.subject, Subject::RestrictedLore { .. })
                || p.decision.is_some() && !(choice.distinct && p.pick().is_some())
        })
    {
        return None;
    }
    let (_, comparison, from) = prior(&choice.effects.first()?.effect)?;
    choice
        .effects
        .iter()
        .all(|b| prior(&b.effect) == Some((&b.effect.subject, comparison, from)))
        .then_some((comparison, from))
}

fn qualifier(comparison: GrantComparison, from: ProficiencyState) -> String {
    let rank = state(from).to_lowercase();
    match comparison {
        GrantComparison::Exact => format!(" you’re {} in", standing(from)),
        GrantComparison::AtLeast => format!(" where your rank is {rank} or higher"),
        GrantComparison::Above => format!(" where your rank is above {rank}"),
        GrantComparison::AtMost => format!(" where your rank is {rank} or lower"),
        GrantComparison::Below => format!(" where your rank is below {rank}"),
    }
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
    if choice.picks == 1 && choice.effects.len() > 1 {
        let effects = || choice.effects.iter().map(|b| &b.effect);
        if effects().all(|p| {
            p.selection == atlas_domain::OutcomeSelection::Named
                && p.rank == atlas_domain::ProficiencyRank::Trained
        }) {
            let options = effects()
                .map(|p| subject(&p.subject))
                .collect::<Vec<_>>()
                .join(" or ");
            return Some(format!(
                "If {}, become trained in {options} instead.",
                change.condition
            ));
        }
        if effects().all(|p| {
            matches!(
                p.subject,
                Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnyLore
                }
            )
        }) {
            let options = effects()
                .map(|p| {
                    let rank = standing(ProficiencyState::Ranked(p.rank));
                    match prior(p) {
                        Some((_, GrantComparison::Exact, from)) => {
                            format!("{rank} in a Lore skill you’re {} in", standing(from))
                        }
                        _ => format!("{rank} in a new Lore skill"),
                    }
                })
                .collect::<Vec<_>>()
                .join(" or ");
            return Some(format!(
                "If {}, become {options} instead.",
                change.condition
            ));
        }
    }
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

fn prior_choice_summary(owner: &RecordKey, choice: &Alternative) -> Option<String> {
    let first = &choice.effects.first()?.effect;
    let test = super::prior_skill_choice(first)?;
    if choice.picks != 1 || choice.replacement.is_some() {
        return None;
    }
    let mut names = Vec::new();
    for branch in &choice.effects {
        let p = &branch.effect;
        if super::prior_skill_choice(p)? != test || p.rank != first.rank {
            return None;
        }
        names.push(subject(&p.subject));
    }
    let options = match names.as_slice() {
        [a, b] => format!("{a} or {b}"),
        [rest @ .., last] if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        _ => return None,
    };
    let when = super::prior_choice_condition(owner, test);
    let rank = standing(ProficiencyState::Ranked(first.rank));
    Some(format!("{when}, choose {options} to become {rank} in."))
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
        .map(|(comparison, from)| qualifier(comparison, from))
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
        let rank = standing(ProficiencyState::Ranked(first.rank));
        if matches!(first.decision, Some(Decision::GameMaster)) {
            return Some(if table {
                "The GM selects the skill.".into()
            } else {
                if first.restrictions.is_empty() {
                    format!("You become {rank} in the skill the GM selects.")
                } else {
                    format!("You become {rank} in one skill.")
                }
            });
        }
        if table {
            // The source restriction identifies the pick and the schedule
            // gives its ranks. Do not repeat the same choice above the table.
            if choice.picks == 1
                && qualifier.is_empty()
                && !first.restrictions.is_empty()
                && choice.effects.iter().any(|b| b.effect.level.is_some())
                && choice
                    .effects
                    .iter()
                    .all(|b| b.effect.restrictions == first.restrictions)
            {
                return None;
            }
            return Some(format!("Choose {count}{qualifier}."));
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
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore,
            } if choice.distinct => "two different Lore skills".into(),
            _ => pick_label(choice),
        };
        return Some(format!("Choose {count}{qualifier}."));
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
    if choice.effects.len() <= 1
        || first.decision.is_some()
        || (!first.restrictions.is_empty()
            && choice.effects.iter().all(|b| {
                b.effect.selection == Named && b.effect.restrictions == first.restrictions
            }))
    {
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
        Subject::Lore { .. }
            if choice
                .effects
                .iter()
                .all(|b| matches!(b.effect.subject, Subject::Lore { .. })) =>
        {
            "Lore skill"
        }
        Subject::Skill { .. } | Subject::Lore { .. } => "skill",
        _ => "option",
    };
    Some(format!("Choose one {noun}{qualifier}."))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardRole {
    Availability,
    Eligibility,
    Activation,
}

// Only the role that supplied the rank is covered by a comparison or
// summary. Eligibility at selection and activation later need separate notes.
fn branch_conditions(p: &Effect, prior_shown: bool) -> Vec<(GuardRole, Guard)> {
    use GuardRole::*;
    let covered = prior(p).filter(|_| prior_shown).map(|_| {
        if p.eligibility.is_some() {
            Eligibility
        } else {
            Activation
        }
    });
    [
        (Availability, &p.availability),
        (Eligibility, &p.eligibility),
        (Activation, &p.activation),
    ]
    .into_iter()
    .filter(|(role, _)| Some(*role) != covered)
    .filter_map(|(role, guard)| Some((role, super::remaining_condition(guard.as_ref()?, p)?)))
    .collect()
}

fn describe_conditions(
    owner: &RecordKey,
    choice: &Alternative,
    has_table: bool,
    prior_shown: bool,
    summary: bool,
    records: &super::Records,
) -> Vec<String> {
    let mut notes = Vec::new();

    let first = &choice.effects[0].effect;
    let open = !first.members.is_empty();
    let shared = summary && shared_prior(choice).is_some();
    let by_effect = choice
        .effects
        .iter()
        .map(|b| branch_conditions(&b.effect, prior_shown || shared))
        .collect::<Vec<_>>();
    for (i, b) in choice.effects.iter().enumerate() {
        let p = &b.effect;
        let mut add = |note: String| {
            if !notes.contains(&note) {
                notes.push(note)
            }
        };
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
        for entry @ (role, guard) in &by_effect[i] {
            if *role == GuardRole::Eligibility
                && !explicit_level
                && let Some(note) = super::initial_eligibility(
                    owner,
                    p,
                    guard,
                    if has_table {
                        super::EligibilityView::Schedule
                    } else {
                        super::EligibilityView::Award
                    },
                )
            {
                let same_option = |other: &Effect| {
                    (has_table || other.rank == p.rank)
                        && other.subject == p.subject
                        && other.producer == p.producer
                        && other.option == p.option
                };
                if !choice.effects[..i]
                    .iter()
                    .enumerate()
                    .any(|(j, other)| same_option(&other.effect) && by_effect[j].contains(entry))
                {
                    notes.push(note);
                }
            } else if !explicit_level
                && by_effect
                    .iter()
                    .all(|conditions| conditions.contains(entry))
            {
                if i == 0 {
                    notes.push(restriction(guard, records));
                }
            } else if !explicit_level
                && choice.effects[..i].iter().enumerate().any(|(j, other)| {
                    let o = &other.effect;
                    o.subject == p.subject
                        && o.rank == p.rank
                        && o.option == p.option
                        && o.producer == p.producer
                        && o.level == p.level
                        && by_effect[j].contains(entry)
                })
            {
                continue;
            } else if let Some(text) = condition(guard, records) {
                let stage = if level_shown { "" } else { &when };
                notes.push(format!(
                    "{} in {label}{stage} applies if {text}.",
                    rank(p.rank)
                ));
                level_shown = true;
            } else {
                notes.push(format!(
                    "{} in {label} — {}",
                    rank(p.rank),
                    restriction(guard, records)
                ));
            }
        }
        if explicit_level && !level_shown
            || !has_table && matches!(p.subject, Subject::RestrictedLore { .. })
        {
            notes.push(format!("{} proficiency{when}.", rank(p.rank)));
        }
    }
    notes
}

fn armor_training(
    schedule: &atlas_record::progression::ArmorTrainingSchedule<'_>,
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
    records: &super::Records,
) -> crate::AppServiceResult<Table> {
    let mut rows = vec![];
    let mut add = |armor: Cell, eligibility: Option<&Guard>| {
        let when = match eligibility {
            None => "When acquired".into(),
            Some(test) => super::prior_training(test)
                .map(|s| format!("If already trained in {s} when acquired"))
                .unwrap_or_else(|| restriction(test, records)),
        };
        rows.push(Row {
            cells: vec![armor, cell(when)],
        });
    };
    for &p in &schedule.categories {
        let mut armor = routes.destination(p);
        armor.text = subject(&p.subject).into_owned();
        add(armor, p.eligibility.as_ref());
    }
    for piece in schedule.equipment {
        let record = records.get(&piece.record).ok_or_else(|| {
            graph::invalid_artifact(format!("Missing armor reference {}", piece.record))
        })?;
        let mut armor = cell(record_title(record));
        armor.feature = Some(navigation(&piece.record, retrieval));
        add(armor, piece.eligibility.as_ref());
    }
    Ok(Table {
        label: "Armor training".into(),
        columns: vec!["Armor".into(), "When you become trained".into()],
        rows,
    })
}

pub(in crate::progression) fn grant_view(
    key: &RecordKey,
    grant: Grant,
    paths: &[OutcomePath],
    retrieval: &AtlasRetrievalService,
    records: &super::Records,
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
    let mut inheritance = if let Some(origin) = &grant.inherited_from {
        let source = records.get(origin).ok_or_else(|| {
            graph::invalid_artifact(format!("Missing inherited proficiency source {origin}"))
        })?;
        Some(atlas_app_model::ProgressionInheritanceView {
            source: graph::record_node(retrieval, source),
            folded_routes: vec![],
            subject: None,
        })
    } else {
        None
    };
    let armor = atlas_record::progression::armor_training_schedule(key, &grant);
    let table = if let Some(schedule) = &armor {
        Some(armor_training(schedule, &routes, retrieval, records)?)
    } else if let Some(t) = rank_table.or_else(|| options(choice, &routes)) {
        Some(t)
    } else if let Some(source) = &mut inheritance
        && grant.alternatives.len() == 1
        && let Some(ranges) = effective_ranks(choice, &routes)
    {
        source.subject = ranges.subject;
        source.folded_routes = ranges.folded_routes;
        Some(ranges.table)
    } else {
        schedule(choice, &routes, retrieval, records)?
    };
    let prior_choice = if table.is_none() && !assigned {
        prior_choice_summary(key, choice)
    } else {
        None
    };
    let prior_shown = prior_in_table || prior_choice.is_some();
    let summary = assignment
        .or(prior_choice)
        .or_else(|| summary(choice, table.is_some()));
    let mut notes = if let Some(schedule) = armor {
        let level = schedule.unarmored_expert_level;
        vec![
            "When a class feature grants you expert or higher proficiency in any armor, you gain that rank in the armor granted by this feat.".into(),
            format!("From level {level}, you also become an expert in that armor if a class feature grants you expert proficiency in unarmored defense."),
        ]
    } else {
        describe_conditions(
            key,
            choice,
            table.is_some(),
            prior_shown,
            summary.is_some(),
            records,
        )
    };
    if let Some(pair) = choice
        .effects
        .first()
        .and_then(|b| b.effect.with_replacement.as_ref())
    {
        notes.insert(0, super::substitution_note(pair, records));
    }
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
            !inheritance
                .as_ref()
                .is_some_and(|s| s.folded_routes.contains(id))
                && !table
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
        inheritance,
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

    fn feat() -> RecordKey {
        RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap()
    }

    fn award(name: &str, selection: OutcomeSelection) -> ProficiencyBranch {
        subject_award(Subject::Skill { name: name.into() }, selection)
    }

    fn subject_award(subject: Subject, selection: OutcomeSelection) -> ProficiencyBranch {
        let mut effect = Effect::fixed("/system/rules/1".into(), subject, ProficiencyRank::Trained);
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
        assert_eq!(
            describe_conditions(&feat(), &mixed, false, true, true, &Default::default()).len(),
            1
        );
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
        assert!(
            describe_conditions(&feat(), &group, false, false, true, &Default::default())
                .is_empty()
        );
        group.effects[0]
            .effect
            .restrictions
            .push("Choose a physical skill.".into());
        assert_eq!(
            describe_conditions(&feat(), &group, false, false, true, &Default::default()),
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

    fn inherited_track(start: Option<u8>, name: &str) -> Vec<ProficiencyBranch> {
        use ProficiencyRank::{Expert, Legendary, Master, Trained};
        [
            (None, Trained),
            (Some(3), Expert),
            (Some(7), Master),
            (Some(15), Legendary),
        ]
        .into_iter()
        .map(|(level, rank)| {
            let mut branch = award(name, OutcomeSelection::Fixed);
            branch.effect.subject = Subject::Lore { name: name.into() };
            branch.effect.level = level;
            branch.effect.rank = rank;
            if level.is_some() {
                branch.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
            }
            branch.timing = OutcomeTiming {
                earliest_level: start.max(level),
                trigger: if level > start {
                    OutcomeTrigger::Level
                } else {
                    OutcomeTrigger::Acquisition
                },
            };
            branch
        })
        .collect()
    }

    fn project_ranges(group: &Alternative) -> Option<Ranges> {
        let routes = Routes(
            group
                .effects
                .iter()
                .enumerate()
                .map(|(i, b)| (&b.effect, i.to_string()))
                .collect(),
        );
        effective_ranks(group, &routes)
    }

    #[test]
    fn inherited_intervals_start_at_acquisition_and_link_to_the_resulting_rank() {
        for (level, first, rank, folded) in [
            (2, "2", "Trained", 0),
            (3, "3–6", "Expert", 1),
            (4, "4–6", "Expert", 1),
            (7, "7–14", "Master", 2),
            (8, "8–14", "Master", 2),
            (15, "15+", "Legendary", 3),
            (16, "16+", "Legendary", 3),
        ] {
            let group = choice(0, inherited_track(Some(level), "Hunting Lore"));
            let ranges = project_ranges(&group).unwrap();
            assert_eq!(ranges.subject.as_deref(), Some("Hunting Lore"));
            assert_eq!(ranges.table.columns, ["Character level", "Rank"]);
            assert_eq!(ranges.table.rows.len(), 4 - folded);
            assert_eq!(
                ranges.folded_routes,
                (0..folded).map(|i| i.to_string()).collect::<Vec<_>>()
            );
            let cells = &ranges.table.rows[0].cells;
            assert_eq!(cells[0].text, first);
            assert_eq!(cells[1].text, rank);
            assert_eq!(cells[1].route_id, Some(folded.to_string()));
            assert_eq!(ranges.table.rows.last().unwrap().cells[1].text, "Legendary");
        }
    }

    #[test]
    fn inherited_schedules_keep_options_distinct_and_require_comparable_stages() {
        assert!(project_ranges(&choice(0, inherited_track(None, "Lore"))).is_none());
        let mut group = choice(1, vec![]);
        for (i, name) in ["Hunting Lore", "Sailing Lore"].into_iter().enumerate() {
            group.effects.extend(
                inherited_track(Some(4), name)
                    .into_iter()
                    .map(|mut branch| {
                        branch.effect.option = Some(i);
                        branch.effect.selection = OutcomeSelection::Named;
                        branch
                    }),
            );
        }
        let ranges = project_ranges(&group).unwrap();
        assert_eq!(ranges.subject, None);
        assert_eq!(
            ranges.table.columns,
            ["Character level", "Hunting Lore", "Sailing Lore"]
        );
        assert_eq!(ranges.folded_routes, ["0", "4"]);
        assert_eq!(ranges.table.rows[0].cells[2].route_id.as_deref(), Some("5"));
        group.effects[6].effect.activation = Some(feature("conditional"));
        assert!(project_ranges(&group).is_none());
        group.effects[6].effect.activation = None;
        group.effects[6].effect.option = Some(0);
        assert!(project_ranges(&group).is_none());
        group.effects[6].effect.option = Some(1);
        group.effects[6].timing.earliest_level = Some(8);
        assert!(project_ranges(&group).is_none());
    }

    #[test]
    fn a_later_confirmation_does_not_split_an_uninterrupted_rank() {
        let mut group = choice(0, inherited_track(Some(4), "Hunting Lore"));
        let mut repeated = group.effects[1].clone();
        repeated.effect.level = Some(5);
        repeated.effect.change = atlas_domain::ProficiencyChange::GrantMinimum;
        repeated.timing = OutcomeTiming {
            trigger: OutcomeTrigger::Level,
            earliest_level: Some(5),
        };
        group.effects.insert(2, repeated);
        let ranges = project_ranges(&group).unwrap();
        assert_eq!(ranges.folded_routes, ["0", "2"]);
        assert_eq!(ranges.table.rows[0].cells[0].text, "4–6");
    }

    #[test]
    fn named_choices_share_an_acquisition_test_on_the_original_skill() {
        let effects = ["Deception", "Stealth"].map(|name| {
            let mut branch = award(name, OutcomeSelection::Named);
            branch.effect.rank = ProficiencyRank::Expert;
            branch.effect.eligibility = Some(Guard::PriorRank {
                subject: Subject::Skill {
                    name: "Deception".into(),
                },
                comparison: GrantComparison::AtLeast,
                rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
            });
            branch
        });
        let mut group = choice(1, effects.into());
        let when = "If you were already trained in Deception when you took this feat";
        assert_eq!(
            prior_choice_summary(&feat(), &group).unwrap(),
            format!("{when}, choose Deception or Stealth to become an expert in.")
        );
        assert!(
            describe_conditions(&feat(), &group, false, true, true, &Default::default()).is_empty()
        );
        for branch in &group.effects {
            let focused = super::super::notes(&feat(), &branch.effect, &Default::default());
            let name = subject(&branch.effect.subject);
            assert_eq!(focused, [format!("{when}, you can choose {name}.")]);
        }

        let mut temporary = group.clone();
        temporary.effects[1].effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
        assert!(prior_choice_summary(&feat(), &temporary).is_none());
        group.effects[1].effect.eligibility = None;
        assert!(prior_choice_summary(&feat(), &group).is_none());
    }

    #[test]
    fn prior_rank_applies_to_the_selected_skill_unless_a_different_subject_is_bound() {
        let mut skill = award("Deception", OutcomeSelection::Open);
        skill.effect.subject = Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnySkill,
        };
        skill.effect.rank = ProficiencyRank::Legendary;
        skill.effect.members.push(atlas_domain::SkillBinding {
            name: "Deception".into(),
            option: None,
        });
        for (comparison, qualifier) in [
            (GrantComparison::Exact, "you’re a master in"),
            (
                GrantComparison::AtLeast,
                "where your rank is master or higher",
            ),
            (
                GrantComparison::AtMost,
                "where your rank is master or lower",
            ),
        ] {
            skill.effect.eligibility = Some(Guard::PriorRank {
                subject: skill.effect.subject.clone(),
                comparison,
                rank: ProficiencyState::Ranked(ProficiencyRank::Master),
            });
            let group = choice(1, vec![skill.clone()]);
            assert_eq!(
                summary(&group, false).unwrap(),
                format!("Become legendary in one skill {qualifier}.")
            );
            assert!(
                describe_conditions(&feat(), &group, false, false, true, &Default::default())
                    .is_empty()
            );
            let concrete = skill.outcomes().next().unwrap();
            let text = super::super::notes(&feat(), &concrete, &Default::default()).join(" ");
            assert!(
                text.contains("Deception") && text.contains("master"),
                "{text}"
            );
        }
        skill.effect.eligibility = Some(Guard::PriorRank {
            subject: Subject::Skill {
                name: "Arcana".into(),
            },
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
        });
        let group = choice(1, vec![skill]);
        assert_eq!(
            summary(&group, false).as_deref(),
            Some("Become legendary in one skill.")
        );
        let notes = describe_conditions(&feat(), &group, false, false, true, &Default::default());
        assert_eq!(notes, ["Applies if you’re at least trained in Arcana."]);
    }

    #[test]
    fn joint_options_keep_all_routes_including_a_skill_shared_by_both_options() {
        let mut group = choice(1, vec![]);
        for (option, label, lore) in [(0, "First", "Cave Lore"), (1, "Second", "Sailing Lore")] {
            for subject in [
                Subject::Skill {
                    name: "Nature".into(),
                },
                Subject::Lore { name: lore.into() },
            ] {
                let mut row = award("Nature", OutcomeSelection::Named);
                row.effect.subject = subject;
                row.effect.producer = Some(2);
                row.effect.option = Some(option);
                row.effect.decision = Some(Decision::OptionLabel {
                    token: label.into(),
                    tradition: None,
                });
                group.effects.push(row);
            }
        }
        let routes = Routes(
            group
                .effects
                .iter()
                .enumerate()
                .map(|(i, b)| (&b.effect, i.to_string()))
                .collect(),
        );
        let table = options(&group, &routes).unwrap();
        assert_eq!(table.columns, ["Choice", "Trained skill", "Trained Lore"]);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1].cells[0].text, "Second");
        assert_eq!(table.rows[1].cells[1].route_id.as_deref(), Some("2"));
        assert_eq!(table.rows[1].cells[2].text, "Sailing Lore");
        group.effects[2].effect.producer = Some(3);
        assert!(bundled_options(&group, &Routes(vec![])).is_none());
    }

    #[test]
    fn a_replacement_preserves_the_trigger_on_the_original_skill_once() {
        let arcana = Subject::Skill {
            name: "Arcana".into(),
        };
        let mut other = award("Deception", OutcomeSelection::Open);
        other.effect.subject = Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnySkill,
        };
        other.effect.availability = Some(Guard::PriorRank {
            subject: arcana.clone(),
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
        });
        other.effect.members.push(atlas_domain::SkillBinding {
            name: "Deception".into(),
            option: None,
        });
        let mut group = choice(1, vec![other]);
        group.replacement = Some(atlas_domain::ProficiencyReplacement {
            scope: atlas_domain::ReplacementScope::Whole,
            subjects: vec![arcana],
            condition: "you’re already trained in Arcana".into(),
        });
        assert_eq!(
            replacement_summary(&group).as_deref(),
            Some("If you’re already trained in Arcana, become trained in another skill instead.")
        );
        let mut bound = group.effects[0].outcomes().next().unwrap();
        bound.replacement = group.replacement;
        assert_eq!(
            super::super::notes(&feat(), &bound, &Default::default()),
            ["If you’re already trained in Arcana, you can choose Deception instead."]
        );
    }

    #[test]
    fn a_source_restriction_supplies_the_choice_on_both_sides() {
        let mut group = choice(
            1,
            vec![
                award("Arcana", OutcomeSelection::Named),
                award("Nature", OutcomeSelection::Named),
            ],
        );
        let restriction = "Use the skill associated with your tradition.";
        for branch in &mut group.effects {
            branch.effect.restrictions.push(restriction.into());
            assert_eq!(
                super::super::notes(&feat(), &branch.effect, &Default::default()),
                [restriction]
            );
        }
        assert_eq!(summary(&group, false), None);
        assert_eq!(
            describe_conditions(&feat(), &group, false, false, false, &Default::default()),
            [restriction]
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
        let notes = describe_conditions(&feat(), &group, false, false, false, &Default::default());
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].matches("13").count(), 1);
        assert!(notes[0].contains("Divine Defense"));
        assert!(notes[1].contains("15") && notes[1].contains("Vindicator"));
        let reverse = super::super::notes(&feat(), &one.effect, &Default::default()).join(" ");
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
        let notes = describe_conditions(
            &feat(),
            &choice(1, vec![named]),
            false,
            false,
            false,
            &Default::default(),
        )
        .join(" ");
        assert!(notes.contains("untrained") && notes.contains("Divine Defense"));
    }
    #[test]
    fn separate_initial_options_identify_the_resulting_rank() {
        let subject = Subject::Skill {
            name: "Society".into(),
        };
        let mut base = subject_award(subject.clone(), OutcomeSelection::Automatic);
        base.effect.producer = Some(0);
        base.effect.option = Some(0);
        base.effect.eligibility = Some(Guard::PriorRank {
            subject: subject.clone(),
            comparison: GrantComparison::AtMost,
            rank: ProficiencyState::Untrained,
        });
        let mut upgrade = base.clone();
        upgrade.effect.rank = ProficiencyRank::Expert;
        upgrade.effect.option = Some(1);
        upgrade.effect.eligibility = Some(Guard::PriorRank {
            subject,
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
        });
        let group = choice(0, vec![base, upgrade]);
        assert_eq!(
            describe_conditions(&feat(), &group, false, false, false, &Default::default()),
            [
                "You become trained in Society if you were untrained in it when you took the feat.",
                "You become an expert in Society if you were already trained in it when you took the feat."
            ]
        );
    }

    #[test]
    fn class_feature_training_keeps_the_acquisition_test_and_later_trigger_separate() {
        use atlas_domain::ClassProficiency::{Heavy, Light, Medium};
        let category = |category| Subject::ClassCategory { category };
        let mut p = Effect::fixed(
            "/system/description/value".into(),
            category(Heavy),
            ProficiencyRank::Expert,
        );
        p.selection = OutcomeSelection::Automatic;
        let prior = Guard::All(
            [Light, Medium]
                .map(|category| Guard::PriorRank {
                    subject: Subject::ClassCategory { category },
                    comparison: GrantComparison::AtLeast,
                    rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
                })
                .into(),
        );
        assert_eq!(
            super::super::prior_training(&prior).as_deref(),
            Some("light armor and medium armor")
        );
        p.eligibility = Some(prior);
        p.activation = Some(Guard::ClassFeatureRank {
            class: None,
            subject: category(Light),
            rank: ProficiencyRank::Expert,
        });
        assert_eq!(
            super::super::notes(&feat(), &p, &Default::default()),
            [
                "Applies if you were already trained in light armor and medium armor when you took the feat.",
                "Applies if a class feature grants you expert proficiency in light armor."
            ]
        );
    }

    #[test]
    fn eligibility_once_per_option_keeps_later_activation_and_focused_requirement() {
        use atlas_domain::ClassProficiency::{Heavy, Light, Medium};
        let category = |category| Subject::ClassCategory { category };
        let prior = |category_id, rank| Guard::PriorRank {
            subject: category(category_id),
            comparison: if rank == ProficiencyState::Untrained {
                GrantComparison::Exact
            } else {
                GrantComparison::AtLeast
            },
            rank,
        };
        let trained = |s| prior(s, ProficiencyState::Ranked(ProficiencyRank::Trained));
        let untrained = |s| prior(s, ProficiencyState::Untrained);
        let mut group = choice(0, vec![]);
        for (option, (armor, eligibility)) in [
            (Light, untrained(Light)),
            (Medium, Guard::All(vec![trained(Light), untrained(Medium)])),
            (Heavy, Guard::All(vec![trained(Light), trained(Medium)])),
        ]
        .into_iter()
        .enumerate()
        {
            let mut start = subject_award(category(armor), OutcomeSelection::Automatic);
            start.effect.producer = Some(0);
            start.effect.option = Some(option);
            start.effect.eligibility = Some(eligibility);
            let mut later = start.clone();
            later.effect.level = Some(13);
            later.effect.rank = ProficiencyRank::Expert;
            later.timing = OutcomeTiming {
                trigger: OutcomeTrigger::Level,
                earliest_level: Some(13),
            };
            if option == 0 {
                later.effect.activation = Some(feature("divine-defense"));
            }
            group.effects.extend([start, later]);
        }
        let notes = describe_conditions(&feat(), &group, true, false, false, &Default::default());
        assert_eq!(notes.len(), 4, "{notes:?}");
        assert_eq!(
            notes
                .iter()
                .filter(|s| s.contains("when you took the feat"))
                .count(),
            3
        );
        assert!(
            notes
                .iter()
                .any(|s| s.contains("Expert in light armor") && s.contains("Divine Defense"))
        );
        assert!(notes.iter().any(|s| s.contains("heavy armor")
            && s.contains("light armor")
            && s.contains("medium armor")));
        let reverse = super::super::notes(&feat(), &group.effects[1].effect, &Default::default());
        assert_eq!(
            reverse[0],
            "Applies if you were untrained in light armor when you took the feat."
        );
        assert!(reverse[1].contains("Divine Defense"));

        // Acquiring a second instance of the grant at or above the threshold
        // still determines the option only once.
        for start in [1, 13, 15] {
            for b in &mut group.effects {
                b.timing.earliest_level = Some(start.max(b.effect.level.unwrap_or_default()));
                b.timing.trigger = if b.effect.level.is_some_and(|l| l > start) {
                    OutcomeTrigger::Level
                } else {
                    OutcomeTrigger::Acquisition
                };
            }
            assert_eq!(
                describe_conditions(&feat(), &group, true, false, false, &Default::default()),
                notes
            );
        }
    }

    #[test]
    fn symbolic_lore_preserves_the_earlier_qualification_and_replacement_domain() {
        let mut lore = subject_award(
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore,
            },
            OutcomeSelection::Open,
        );
        lore.effect.eligibility = Some(Guard::PriorRank {
            subject: Subject::Lore {
                name: "Warfare Lore".into(),
            },
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
        });
        let group = choice(1, vec![lore.clone()]);
        let provider =
            describe_conditions(&feat(), &group, false, false, false, &Default::default());
        assert_eq!(
            provider,
            [
                "If you were already trained in Warfare Lore when you took the feat, you also become trained in a Lore skill of your choice."
            ]
        );
        assert_eq!(
            super::super::notes(&feat(), &lore.effect, &Default::default()),
            provider
        );
        lore.effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
        let daily = super::super::notes(&feat(), &lore.effect, &Default::default()).join(" ");
        assert!(!daily.contains("when you took the feat"));
        assert!(daily.contains("daily preparations"));
        lore.effect.lifetime = atlas_domain::GrantLifetime::Permanent;
        lore.effect.eligibility = None;
        lore.effect.replacement = Some(atlas_domain::ProficiencyReplacement {
            scope: atlas_domain::ReplacementScope::Whole,
            subjects: ["Spirit Lore", "Haunt Lore"]
                .map(|name| Subject::Lore { name: name.into() })
                .into(),
            condition: "you’re already trained in both Spirit Lore and Haunt Lore".into(),
        });
        assert_eq!(
            super::super::notes(&feat(), &lore.effect, &Default::default()),
            [
                "If you’re already trained in both Spirit Lore and Haunt Lore, become trained in another Lore skill instead."
            ]
        );
    }

    #[test]
    fn a_distinct_training_summary_covers_its_rank_and_exclusion_only() {
        let mut pair = choice(2, vec![]);
        pair.distinct = true;
        for position in [1, 2] {
            let mut skill = subject_award(
                Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnySkill,
                },
                OutcomeSelection::Open,
            );
            let p = &mut skill.effect;
            p.members = ["Athletics", "Medicine"]
                .map(|name| atlas_domain::SkillBinding {
                    name: name.into(),
                    option: None,
                })
                .into();
            p.producer = Some(usize::from(position - 1));
            p.decision = Some(Decision::Pick { position, count: 2 });
            let untrained = Guard::PriorRank {
                subject: p.subject.clone(),
                comparison: GrantComparison::Exact,
                rank: ProficiencyState::Untrained,
            };
            p.eligibility = Some(if position == 1 {
                untrained
            } else {
                Guard::All(vec![untrained, Guard::DifferentPick { producer: 0 }])
            });
            pair.effects.push(skill);
        }
        assert_eq!(
            summary(&pair, false).as_deref(),
            Some("Become trained in two different skills you’re untrained in.")
        );
        assert!(
            describe_conditions(&feat(), &pair, false, false, true, &Default::default()).is_empty()
        );
        pair.effects[1].effect.activation = Some(feature("divine-defense"));
        let notes = describe_conditions(&feat(), &pair, false, false, true, &Default::default());
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("Divine Defense"));
    }

    #[test]
    fn a_restricted_open_selection_has_one_instruction_and_keeps_its_original_subject() {
        let mut start = subject_award(
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnySkill,
            },
            OutcomeSelection::Open,
        );
        start.effect.members.push(atlas_domain::SkillBinding {
            name: "Nature".into(),
            option: Some(4),
        });
        let restriction = "Choose one other Intelligence- or Wisdom-based skill of your choice.";
        start.effect.restrictions.push(restriction.into());
        let mut later = start.clone();
        later.effect.level = Some(5);
        later.effect.rank = ProficiencyRank::Expert;
        later.timing = OutcomeTiming {
            trigger: OutcomeTrigger::Level,
            earliest_level: Some(5),
        };
        let group = choice(1, vec![start.clone(), later.clone()]);
        assert_eq!(summary(&group, true), None);
        assert_eq!(
            describe_conditions(&feat(), &group, true, false, false, &Default::default()),
            [restriction]
        );
        assert_eq!(
            super::super::notes(
                &feat(),
                &later.outcomes().next().unwrap(),
                &Default::default()
            ),
            [restriction, "Applies if you chose Nature."]
        );
        start.effect.decision = Some(Decision::GameMaster);
        start.effect.restrictions = vec!["The GM chooses a skill the entity knows well.".into()];
        let gm = choice(1, vec![start.clone()]);
        assert_eq!(
            summary(&gm, false).as_deref(),
            Some("You become trained in one skill.")
        );
        assert_eq!(
            super::super::notes(
                &feat(),
                &start.outcomes().next().unwrap(),
                &Default::default()
            ),
            start.effect.restrictions
        );
    }
}
