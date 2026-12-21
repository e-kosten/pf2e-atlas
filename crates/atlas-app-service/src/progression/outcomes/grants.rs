//! Render one decision from its verified branches. Destination IDs point to
//! independent exact routes. No membership is inferred from the current page.
use super::super::graph;
use super::{
    GuardRole, condition, lifetime_note, proficiency_rank_label as rank,
    proficiency_subject_label as subject, restriction,
};
use atlas_app_model::ProgressionGrantView as View;
use atlas_domain::{
    ActivationCondition as Guard, GrantComparison, ProficiencyAlternative as Alternative,
    ProficiencyDecision as Decision, ProficiencyGrant as Grant, ProficiencyOutcome as Effect,
    ProficiencyState, ProficiencySubject as Subject, RecordKey,
};
use atlas_record::progression::grants::{Choice, Effect as PreparedEffect, Grant as PreparedGrant};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

mod tables;
use tables::{
    Routes, armor_options, armor_training, comparison, effective_ranks, options, schedule,
    transitions,
};

mod coverage;
pub(super) use coverage::Coverage;
use coverage::{Rendered, prior, render};

pub(super) fn state(s: ProficiencyState) -> &'static str {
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

fn pick_label(choice: &Alternative) -> String {
    match (choice.picks, choice.distinct) {
        (1, _) => "one skill".into(),
        (2, true) => "two different skills".into(),
        (2, false) => "two skills".into(),
        (n, true) => format!("{n} different skills"),
        (n, false) => format!("{n} skills"),
    }
}

fn shared_prior<'a>(
    choice: &'a Alternative,
    covered: &mut Coverage<'a>,
) -> Option<(GrantComparison, ProficiencyState)> {
    if choice.picks == 0 {
        return None;
    }
    let mut tests = Vec::new();
    for b in &choice.effects {
        let p = &b.effect;
        if p.selection == atlas_domain::OutcomeSelection::Fixed {
            if choice.picks == 2 {
                continue;
            }
            return None;
        }
        if p.increase_from().is_some()
            || matches!(p.subject, Subject::RestrictedLore { .. })
            || p.decision.is_some() && !(choice.distinct && p.pick().is_some())
        {
            return None;
        }
        let prior = prior(p)?;
        if prior.role != GuardRole::Eligibility {
            return None;
        }
        tests.push(prior);
    }
    let first = tests.first()?;
    let qualification = (first.comparison, first.from);
    if tests
        .iter()
        .any(|p| (p.comparison, p.from) != qualification)
    {
        return None;
    }
    for test in tests {
        test.express(covered);
    }
    Some(qualification)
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

fn fixed_award(effect: &Effect) -> String {
    let rank = standing(ProficiencyState::Ranked(effect.rank));
    format!("Become {rank} in {}. ", subject(&effect.subject))
}

/// A pair of specified increases is an assignment, not a menu of
/// transitions. Only collapse the rows if both positions have the same pool.
fn assigned_increases(choice: &Alternative) -> Option<Rendered<'_, String>> {
    render(|covered| {
        covered.distinct_pair(choice);

        if choice.picks != 2 || !choice.distinct {
            return None;
        }
        let mut fixed = String::new();
        let mut domains = [BTreeSet::new(), BTreeSet::new()];
        let mut ranks = [None, None];
        for b in &choice.effects {
            let p = &b.effect;
            if p.pick().is_none()
                && p.selection == atlas_domain::OutcomeSelection::Fixed
                && prior(p).is_none()
                && p.level.is_none()
            {
                fixed.push_str(&fixed_award(p));
                continue;
            }
            let i = usize::from(p.pick()?.checked_sub(1)?);
            let slot = ranks.get_mut(i)?;
            let from = p.increase_from()?;
            let test = prior(p)?;
            if p.level.is_some()
                || test.comparison != GrantComparison::Exact
                || test.from != from
                || slot
                    .replace((from, p.rank))
                    .is_some_and(|old| old != (from, p.rank))
            {
                return None;
            }
            test.express(covered);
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
    })
}

fn replacement_summary(choice: &Alternative) -> Option<Rendered<'_, String>> {
    render(|covered| {
        let change = choice.replacement.as_ref()?;
        for branch in &choice.effects {
            covered.replacement_trigger(&branch.effect, change);
        }
        covered.distinct_pair(choice);
        replacement_text(choice, covered)
    })
}

fn replacement_text<'a>(choice: &'a Alternative, covered: &mut Coverage<'a>) -> Option<String> {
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
                        Some(test) if test.comparison == GrantComparison::Exact => {
                            test.express(covered);
                            format!("{rank} in a Lore skill you’re {} in", standing(test.from))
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
        let qualification = |p: &Effect| prior(p).map(|test| (test.comparison, test.from));
        if qualification(first) != qualification(second)
            || first.rank != second.rank
            || first.members != second.members
        {
            let mut describe = |p: &'a Effect| {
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
                    Some(test) if test.comparison == GrantComparison::Exact => {
                        test.express(covered);
                        format!(" you’re {} in", standing(test.from))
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
    let first = &choice.effects.first()?.effect;
    let text = super::replacement_note(change, first, choice.picks, covered);
    if let Some(test) = &first.eligibility
        && covered.contains(GuardRole::Eligibility, test)
    {
        for other in &choice.effects[1..] {
            if let Some(other) = &other.effect.eligibility
                && other == test
            {
                covered.express(GuardRole::Eligibility, other);
            }
        }
    }
    Some(text)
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

fn summary<'a>(
    owner: &RecordKey,
    choice: &'a Alternative,
    table: bool,
) -> Option<Rendered<'a, String>> {
    render(|covered| {
        let mut text = String::new();
        if choice.picks == 2 {
            covered.distinct_pair(choice);
            for b in &choice.effects {
                if b.effect.selection == atlas_domain::OutcomeSelection::Fixed {
                    text.push_str(&fixed_award(&b.effect));
                }
            }
        }
        text.push_str(&summary_text(owner, choice, table, covered)?);
        Some(text)
    })
}

fn summary_text<'a>(
    owner: &RecordKey,
    choice: &'a Alternative,
    table: bool,
    covered: &mut Coverage<'a>,
) -> Option<String> {
    use atlas_domain::OutcomeSelection::{Fixed, Named};
    if !table && let Some(text) = prior_choice_summary(owner, choice) {
        for b in &choice.effects {
            covered.express(GuardRole::Eligibility, b.effect.eligibility.as_ref()?);
        }
        return Some(text);
    }
    let first = &choice
        .effects
        .iter()
        .find(|b| choice.picks != 2 || b.effect.selection != Fixed)?
        .effect;
    let mut qualification = || {
        shared_prior(choice, covered)
            .map(|(comparison, from)| qualifier(comparison, from))
            .unwrap_or_default()
    };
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
        let qualifier = qualification();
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
        return Some(format!("Choose {count}{}.", qualification()));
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
            for b in &choice.effects {
                if let Some(test) = prior(&b.effect)
                    && test.from == from
                    && test.comparison == GrantComparison::Exact
                {
                    test.express(covered);
                }
            }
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
    Some(format!("Choose one {noun}{}.", qualification()))
}

fn branch_conditions(p: &Effect, covered: &Coverage<'_>) -> Vec<(GuardRole, Guard)> {
    [
        (GuardRole::Availability, &p.availability),
        (GuardRole::Eligibility, &p.eligibility),
        (GuardRole::Activation, &p.activation),
    ]
    .into_iter()
    .filter_map(|(role, guard)| {
        Some((
            role,
            super::remaining_condition(guard.as_ref()?, p, role, covered)?,
        ))
    })
    .collect()
}

fn describe_conditions(
    owner: &RecordKey,
    choice: &Alternative,
    has_table: bool,
    covered: &Coverage,
    records: &super::Records,
) -> Vec<String> {
    let mut notes = Vec::new();

    let open = !choice.effects[0].effect.members.is_empty();
    let by_effect = choice
        .effects
        .iter()
        .map(|b| branch_conditions(&b.effect, covered))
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
        if let Some(pair) = &p.with_replacement {
            add(super::substitution_note(pair, records));
        }
        if p.optional_choice {
            add("You can decline this choice.".into());
        }
        for text in &p.restrictions {
            add(text.clone())
        }
        if let Some(text) = lifetime_note(p) {
            add(text)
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
            let repeated = |acquisition: bool| {
                choice.effects[..i].iter().enumerate().any(|(j, other)| {
                    let o = &other.effect;
                    o.subject == p.subject
                        && o.option == p.option
                        && o.producer == p.producer
                        && (acquisition || (o.rank == p.rank && o.level == p.level))
                        && by_effect[j].contains(entry)
                })
            };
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
                if !repeated(has_table) {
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
            } else if !explicit_level && repeated(false) {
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

fn alternative_notes(
    key: &RecordKey,
    choice: &Alternative,
    records: &super::Records,
) -> Vec<String> {
    let mut notes = vec![];
    let mut covered = Coverage::default();
    if let Some(text) = replacement_summary(choice).or_else(|| summary(key, choice, false)) {
        notes.push(text.value);
        covered.merge(text.covered);
    }
    notes.extend(describe_conditions(key, choice, false, &covered, records));
    notes
}

/// Resolve each route at its prepared step and effect before formatting
/// or sorting the table. The addresses never become part of the API.
pub(in crate::progression) struct RankBlock {
    pub grant: Grant,
    pub paired: BTreeMap<(usize, usize), RecordKey>,
    routes: Routes,
}

impl RankBlock {
    pub(in crate::progression) fn project(
        prepared: PreparedGrant,
        choices: &[Choice],
        route: impl Fn((usize, usize)) -> Option<String>,
    ) -> crate::AppServiceResult<Self> {
        let alternatives = prepared
            .rank_alternatives(choices)
            .ok_or_else(|| graph::invalid_artifact("Missing proficiency alternative"))?;
        let mut links = vec![vec![]; alternatives.len()];
        let mut paired = BTreeMap::new();
        for (address, step, p) in prepared.ranks() {
            links[step.option.unwrap_or(0)].push(route(address));
            if let Some(key) = p.producer.zip(p.option) {
                for effect in &step.effects {
                    if let PreparedEffect::Receive(receipt) = effect {
                        paired.insert(key, receipt.award.target.clone());
                    }
                }
            }
        }
        Ok(Self {
            grant: Grant {
                key: prepared.key,
                alternatives,
                inherited_from: prepared.inherited_from,
                equipment: prepared.equipment,
            },
            paired,
            routes: Routes(links.into_iter().flatten().collect()),
        })
    }
}

pub(in crate::progression) fn grant_view(
    key: &RecordKey,
    block: RankBlock,
    retrieval: &AtlasRetrievalService,
    records: &super::Records,
) -> crate::AppServiceResult<View> {
    let RankBlock {
        grant,
        paired,
        routes,
    } = block;
    let choice = &grant.alternatives[0];
    let browse_skills = grant.branches().any(|(_, b)| !b.effect.members.is_empty());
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
    let armor = tables::armor_training_level(choice);
    let mut covered = Coverage::default();
    let (table, headline) = if armor.is_some() {
        (
            Some(armor_training(&grant, &routes, retrieval, records)?),
            None,
        )
    } else if let Some(text) = assigned_increases(choice) {
        covered.merge(text.covered);
        (None, Some(text.value))
    } else if let Some(table) = armor_options(key, choice, &routes) {
        covered.merge(table.covered);
        (Some(table.value), None)
    } else if let Some(table) =
        tables::paired_options(choice, &routes, &paired, retrieval, records)?
    {
        (Some(table), None)
    } else {
        let rank_table = if choice.effects.iter().all(|b| !b.effect.members.is_empty()) {
            transitions(choice)
        } else {
            comparison(choice, &routes)
        };
        let table = if let Some(t) = rank_table {
            covered.merge(t.covered);
            Some(t.value)
        } else if let Some(t) = options(choice, &routes) {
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
        let text = summary(key, choice, table.is_some()).map(|text| {
            covered.merge(text.covered);
            text.value
        });
        (table, text)
    };
    let mut notes = if let Some(level) = armor {
        vec![
            "When a class feature grants you expert or higher proficiency in any armor, you gain that rank in the armor granted by this feat.".into(),
            format!("From level {level}, you also become an expert in that armor if a class feature grants you expert proficiency in unarmored defense."),
        ]
    } else {
        describe_conditions(key, choice, table.is_some(), &covered, records)
    };
    for alternative in grant.alternatives.iter().skip(1) {
        for note in alternative_notes(key, alternative, records) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }
    let mut seen = Vec::new();
    let destinations = grant
        .branches()
        .zip(&routes.0)
        .filter_map(|((_, b), id)| Some((&b.effect, id.as_ref()?)))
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
        summary: headline,
        notes,
        table,
        destinations,
        browse_skills,
        inheritance,
        grant,
    })
}

#[cfg(test)]
mod tests;
