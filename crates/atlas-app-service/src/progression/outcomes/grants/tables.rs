//! Grant tables and their links to concrete proficiency routes.
use super::super::{EligibilityView, Records, initial_eligibility, option_label, prior_training};
use super::{
    Alternative, Decision, Effect, GrantComparison, Guard, GuardRole, ProficiencyState, Rendered,
    Subject, graph, prior, rank, render, restriction, state, subject,
};
use crate::progression::{navigation, record_title};
use atlas_app_model::{
    ProgressionGrantCellView as Cell, ProgressionGrantRowView as Row,
    ProgressionGrantTableView as Table,
};
use atlas_domain::{OutcomeDuration, RecordKey};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

fn cell(text: impl Into<String>) -> Cell {
    Cell {
        text: text.into(),
        route_id: None,
        feature: None,
        accessible_label: None,
    }
}
/// The table displays the primary alternative. Each link follows its
/// original branch index even if its row changes position.
pub(super) struct Routes(pub(super) Vec<Option<String>>);
impl Routes {
    fn destination(&self, index: usize, effect: &Effect) -> Cell {
        let mut result = cell(rank(effect.rank));
        result.route_id = self.0.get(index).cloned().flatten();
        result.accessible_label = Some(format!("{} in {}", result.text, subject(&effect.subject)));
        result
    }
}

pub(super) fn comparison<'a>(
    grant: &'a Alternative,
    routes: &Routes,
) -> Option<Rendered<'a, Table>> {
    render(|covered| {
        let mut choices = BTreeMap::new();
        let mut columns = BTreeMap::new();
        for (index, b) in grant.effects.iter().enumerate() {
            let p = &b.effect;
            let test = prior(p)?;
            if test.comparison != GrantComparison::Exact {
                return None;
            }
            test.express(covered);
            let (skill, from) = (test.subject, test.from);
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
            if options.insert(key, routes.destination(index, p)).is_some() {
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
    })
}

// When each option awards several proficiencies together, put its
// destinations on one row. A single award shared by many options is clearer
// the other way around, with all the matching choices next to one link.
pub(super) fn bundled_options(grant: &Alternative, routes: &Routes) -> Option<Table> {
    let first = &grant.effects.first()?.effect;
    first.producer?;
    let mut options = BTreeMap::<_, Vec<(usize, &Effect)>>::new();
    for (index, branch) in grant.effects.iter().enumerate() {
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
        options.entry(p.option?).or_default().push((index, p));
    }
    let mut rows = Vec::new();
    let mut columns = Vec::new();
    for effects in options.values() {
        let Some(Decision::OptionLabel { token, tradition }) = &effects[0].1.decision else {
            return None;
        };
        if effects.len() < 2
            || effects
                .iter()
                .any(|(_, p)| p.decision != effects[0].1.decision)
        {
            return None;
        }
        let mut cells = vec![cell(option_label(token, tradition.as_deref())?)];
        let mut headers = vec!["Choice".into()];
        for &(index, p) in effects {
            let kind = match p.subject {
                Subject::Skill { .. } => "skill",
                Subject::Lore { .. } => "Lore",
                _ => return None,
            };
            headers.push(format!("{} {kind}", rank(p.rank)));
            let mut dest = routes.destination(index, p);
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

pub(super) fn options(grant: &Alternative, routes: &Routes) -> Option<Table> {
    if let Some(table) = bundled_options(grant, routes) {
        return Some(table);
    }
    let mut groups = BTreeMap::new();
    for (index, b) in grant.effects.iter().enumerate() {
        let p = &b.effect;
        let Some(Decision::OptionLabel { token, tradition }) = &p.decision else {
            return None;
        };
        let label = option_label(token, tradition.as_deref())?;
        let (dest, labels) = groups
            .entry((subject(&p.subject), p.rank))
            .or_insert_with(|| (routes.destination(index, p), BTreeSet::new()));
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

pub(super) fn transitions<'a>(grant: &'a Alternative) -> Option<Rendered<'a, Table>> {
    render(|covered| {
        if grant.picks != 1 {
            return None;
        }
        let mut rows = BTreeMap::new();
        let mut minimum = false;
        for b in &grant.effects {
            let p = &b.effect;
            let test = prior(p)?;
            test.express(covered);
            let (skill, comparison, from) = (test.subject, test.comparison, test.from);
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
    })
}

// A verified source can supply several ranks before this provider is
// available. A range describes the rank reached, never a new indexed grant.
pub(super) struct Ranges {
    pub(super) table: Table,
    pub(super) subject: Option<String>,
    pub(super) folded_routes: Vec<String>,
}

pub(super) fn effective_ranks(choice: &Alternative, routes: &Routes) -> Option<Ranges> {
    use atlas_domain::{OutcomeTrigger, ProficiencyChange};
    let mut tracks = BTreeMap::<String, Vec<(usize, &atlas_domain::ProficiencyBranch)>>::new();
    for (index, branch) in choice.effects.iter().enumerate() {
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
        if let Some((_, previous)) = track.last() {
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
        track.push((index, branch));
    }

    // Keep options in separate columns only if their full stage boundaries agree.
    let (label, first) = tracks.first_key_value()?;
    if first.len() < 2
        || tracks.values().any(|track| {
            track.len() != first.len()
                || track.iter().zip(first).any(|((_, a), (_, b))| {
                    a.timing != b.timing || a.effect.level != b.effect.level
                })
        })
    {
        return None;
    }
    let single = (tracks.len() == 1).then(|| match first[0].1.effect.subject {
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
    for (i, (_, stage)) in first.iter().enumerate() {
        let start = stage.timing.earliest_level?;
        if first.get(i + 1).and_then(|(_, b)| b.timing.earliest_level) == Some(start)
            || changes.last().is_some_and(|&(last, _)| {
                tracks
                    .values()
                    .all(|t| t[last].1.effect.rank == t[i].1.effect.rank)
            })
        {
            for track in tracks.values() {
                folded_routes.extend(routes.destination(track[i].0, &track[i].1.effect).route_id);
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
        cells.extend(
            tracks
                .values()
                .map(|t| routes.destination(t[i].0, &t[i].1.effect)),
        );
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

const ARMOR: [atlas_domain::ClassProficiency; 3] = {
    use atlas_domain::ClassProficiency::*;
    [Light, Medium, Heavy]
};

pub(super) fn schedule(
    grant: &Alternative,
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
    records: &Records,
) -> crate::AppServiceResult<Option<Table>> {
    let mut stages = BTreeMap::new();
    let mut names = BTreeMap::new();
    let open = grant.effects.iter().any(|b| !b.effect.members.is_empty())
        || matches!(
            grant.effects[0].effect.subject,
            Subject::RestrictedLore { .. }
        );
    for (index, b) in grant.effects.iter().enumerate() {
        let time = b.timing;
        let p = &b.effect;
        if !open {
            let order = ARMOR
                .iter()
                .position(|c| p.subject == Subject::ClassCategory { category: *c });
            names.insert((order, subject(&p.subject)), &p.subject);
        }
        stages
            .entry((p.rank, p.level, time.earliest_level))
            .or_insert_with(Vec::new)
            .push((index, p));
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
        columns.extend(names.keys().map(|(_, label)| label.to_string()));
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
                Some(e) if e > l && effects.iter().all(|(_, p)| p.stage.is_none()) => {
                    format!("When acquired (level {l} benefit)")
                }
                _ => format!("Level {l}"),
            },
        ));
        if let Some(stage) = &effects[0].1.stage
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
            for (_, effect) in effects {
                current[usize::from(effect.pick().unwrap_or(1) - 1)] = Some(r);
            }
            cells.extend(current.iter().map(|r| cell(r.map(rank).unwrap_or("—"))));
        } else {
            for name in names.values() {
                let dest = effects
                    .iter()
                    .find(|(_, p)| &p.subject == *name)
                    .map(|(index, p)| routes.destination(*index, p))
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

pub(super) fn armor_options<'a>(
    owner: &RecordKey,
    choice: &'a Alternative,
    routes: &Routes,
) -> Option<Rendered<'a, Table>> {
    render(|covered| {
        // A checked selector emits an acquisition and upgrade together per
        // option. Preserve the source option for links, order rows by armor.
        let pairs = choice.effects.as_chunks::<2>().0;
        if choice.effects.len() != ARMOR.len() * 2 {
            return None;
        }
        let producer = pairs[0][0].effect.producer?;
        let level = pairs[0][1].effect.level?;
        let mut rows = BTreeMap::new();
        for (index, [base, later]) in pairs.iter().enumerate() {
            let (base, later) = (&base.effect, &later.effect);
            let order = ARMOR
                .iter()
                .position(|&category| base.subject == Subject::ClassCategory { category })?;
            if base.level.is_some()
                || later.level != Some(level)
                || base.subject != later.subject
                || base.eligibility != later.eligibility
                || base.option? != later.option?
                || [base, later].iter().any(|p| {
                    p.selection != atlas_domain::OutcomeSelection::Automatic
                        || p.producer != Some(producer)
                        || p.stage.is_some()
                        || p.lifetime != base.lifetime
                })
            {
                return None;
            }
            let when = initial_eligibility(
                owner,
                base,
                base.eligibility.as_ref()?,
                EligibilityView::StartingRank,
            )?;
            covered.express(GuardRole::Eligibility, base.eligibility.as_ref()?);
            covered.express(GuardRole::Eligibility, later.eligibility.as_ref()?);
            rows.insert(
                order,
                Row {
                    cells: vec![
                        cell(when),
                        cell(subject(&base.subject)),
                        routes.destination(2 * index, base),
                        routes.destination(2 * index + 1, later),
                    ],
                },
            );
        }
        if rows.len() != ARMOR.len() {
            return None;
        }
        Some(Table {
            label: "Armor proficiency".into(),
            columns: vec![
                "Starting proficiency".into(),
                "Armor".into(),
                "When acquired".into(),
                format!("Level {level}"),
            ],
            rows: rows.into_values().collect(),
        })
    })
}

/// Additive training has a separate class-feature trigger for unarmored
/// defense. Display the level from the same prepared test as the rank.
pub(super) fn armor_training_level(choice: &Alternative) -> Option<u8> {
    use atlas_domain::{ClassProficiency::Unarmored, GuardTest, ProficiencyRank::Expert};
    if !choice.effects.iter().all(|b| matches!(b.effect.subject,Subject::ClassCategory { category } if ARMOR.contains(&category))) {
        return None;
    }
    let expert = choice
        .effects
        .iter()
        .map(|b| &b.effect)
        .find(|p| p.rank == Expert)?;
    let Guard::Any(triggers) = expert.activation.as_ref()? else {
        return None;
    };
    triggers.iter().find_map(|term| {
        let Guard::All(terms) = term else {
            return None;
        };
        match terms.as_slice() {
            [
                Guard::Test(GuardTest::ClassFeatureRank {
                    subject:
                        Subject::ClassCategory {
                            category: Unarmored,
                        },
                    rank: Expert,
                    class: None,
                }),
                Guard::Test(GuardTest::Level {
                    comparison: GrantComparison::AtLeast,
                    level,
                }),
            ] => Some(*level),
            _ => None,
        }
    })
}

pub(super) fn armor_training(
    grant: &super::Grant,
    routes: &Routes,
    retrieval: &AtlasRetrievalService,
    records: &Records,
) -> crate::AppServiceResult<Table> {
    let mut rows = vec![];
    let mut add = |armor: Cell, eligibility: Option<&Guard>| {
        let when = match eligibility {
            None => "When acquired".into(),
            Some(test) => prior_training(test)
                .map(|s| format!("If already trained in {s} when acquired"))
                .unwrap_or_else(|| restriction(test, records)),
        };
        rows.push(Row {
            cells: vec![armor, cell(when)],
        });
    };
    for (index, branch) in grant.alternatives[0].effects.iter().enumerate() {
        let p = &branch.effect;
        if p.rank != atlas_domain::ProficiencyRank::Trained {
            continue;
        }
        let mut armor = routes.destination(index, p);
        armor.text = subject(&p.subject).into_owned();
        add(armor, p.eligibility.as_ref());
    }
    for piece in &grant.equipment {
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

/// A skill and its accompanying feat are consequences of the same option.
/// Keep Lore on its own row with that skill, even if two rows reach the same rank.
pub(super) fn paired_options(
    alternative: &Alternative,
    routes: &Routes,
    paired: &BTreeMap<(usize, usize), RecordKey>,
    retrieval: &AtlasRetrievalService,
    records: &Records,
) -> crate::AppServiceResult<Option<Table>> {
    paired_table(alternative, routes, paired, |target| {
        let feat = records
            .get(target)
            .ok_or_else(|| graph::invalid_artifact(format!("Missing paired feat {target}")))?;
        let mut link = cell(record_title(feat));
        link.feature = Some(navigation(target, retrieval));
        Ok(link)
    })
}

pub(super) fn paired_table(
    alternative: &Alternative,
    routes: &Routes,
    paired: &BTreeMap<(usize, usize), RecordKey>,
    mut destination: impl FnMut(&RecordKey) -> crate::AppServiceResult<Cell>,
) -> crate::AppServiceResult<Option<Table>> {
    if paired.is_empty() || alternative.picks != 1 || alternative.replacement.is_some() {
        return Ok(None);
    }
    let mut choices = Vec::<((usize, usize), Vec<(usize, &Effect)>)>::new();
    for (index, b) in alternative.effects.iter().enumerate() {
        let p = &b.effect;
        let (Some(producer), Some(option)) = (p.producer, p.option) else {
            return Ok(None);
        };
        let key = (producer, option);
        if p.selection != atlas_domain::OutcomeSelection::Named || p.with_replacement.is_some() {
            return Ok(None);
        }
        if let Some((_, effects)) = choices.iter_mut().find(|(k, _)| *k == key) {
            effects.push((index, p));
        } else {
            choices.push((key, vec![(index, p)]));
        }
    }
    let mut rows = vec![];
    let mut columns = vec![];
    if !choices.iter().any(|(key, _)| paired.contains_key(key)) {
        return Ok(None);
    }
    for (key, effects) in choices {
        let mut cells = vec![];
        let mut labels = vec![];
        for (index, p) in effects {
            let kind = match p.subject {
                Subject::Skill { .. } => "skill",
                Subject::Lore { .. } => "Lore",
                _ => return Ok(None),
            };
            labels.push(format!("{} {kind}", rank(p.rank)));
            let mut dest = routes.destination(index, p);
            dest.text = subject(&p.subject).into_owned();
            cells.push(dest);
        }
        labels.push("Skill feat".into());
        cells.push(match paired.get(&key) {
            Some(target) => destination(target)?,
            None => cell("—"),
        });
        if columns.is_empty() {
            columns = labels;
        } else if columns != labels {
            return Ok(None);
        }
        rows.push(Row { cells });
    }
    Ok(Some(Table {
        label: "Skills and feats by choice".into(),
        columns,
        rows,
    }))
}
