//! Bounded direct awards and one-rank increases. Only explicit transitions
//! establish input ranks. Becoming an expert by itself grants a minimum.
use super::*;
use atlas_domain::ProficiencyChange;

pub(super) fn named_list(list: &str) -> Option<Vec<Subject>> {
    let items = ordinary::parse(list, list)?.subjects;
    (items.len() >= 2 && items.iter().all(|s| matches!(s, Subject::Skill { .. }))).then_some(items)
}

fn increase(row: &mut ProficiencyOutcome) {
    row.change = ProficiencyChange::IncreaseOne;
    row.eligibility = Some(prior(
        &row.subject,
        GrantComparison::Exact,
        row.rank.preceding(),
    ));
}

fn increase_choices(
    context: &Context<'_>,
    body: &str,
    clause: &str,
    key: &str,
    evidence: &mut SourceDecisions,
) -> Option<()> {
    let instruction = body
        .strip_prefix("You increase your proficiency ")
        .or_else(|| body.strip_prefix("Increase your proficiency "))?;
    let instruction = instruction.strip_prefix("rank ").unwrap_or(instruction);
    if let Some(list) = instruction.strip_prefix("in one of ").and_then(|s| {
        s.strip_suffix(" from expert to master and in another from trained to expert")
    }) {
        let choices = named_list(list)?;
        if context.overlaps_choice(evidence, &choices) {
            return None;
        }
        for (position, rank) in [(1, ProficiencyRank::Master), (2, Expert)] {
            for (i, subject) in choices.iter().enumerate() {
                let mut row = grant(clause, subject.clone(), rank);

                row.selection = Named;
                row.option = Some(i);
                row.decision = Picks::DistinctPair.locator(position);
                increase(&mut row);
                evidence
                    .grants
                    .contribute(key.into(), Picks::DistinctPair, row);
            }
        }
        return Some(());
    }
    let (rank, targets) = [
        ("from trained to expert in ", Expert),
        ("from expert to master in ", ProficiencyRank::Master),
        ("from master to legendary in ", ProficiencyRank::Legendary),
    ]
    .into_iter()
    .find_map(|(prefix, rank)| instruction.strip_prefix(prefix).map(|tail| (rank, tail)))?;
    let (fixed, options) =
        if let Some((name, list)) = targets.split_once(" and in one of the following: ") {
            (named_skill(name)?, named_list(list)?)
        } else {
            (named_skill(targets)?, Vec::new())
        };
    if options.contains(&fixed) {
        return None;
    }
    // Reconcile an existing minimum in place. All the named rows must be
    // witnesses of one complete prompt, including its option predicates.
    let mut positions = Vec::new();
    let mut producer = None;
    for subject in std::iter::once(&fixed).chain(&options) {
        let mut found = evidence
            .grants
            .located()
            .filter(|(_, p)| &p.subject == subject);
        let (index, p) = found.next()?;
        if found.next().is_some()
            || p.rank != rank
            || p.level.is_some()
            || p.written.is_some()
            || p.availability.is_some()
            || p.activation.is_some()
            || !p.lifetime.supports_permanent_training()
            || p.eligibility.as_ref().is_some_and(|guard| {
                guard != &prior(subject, GrantComparison::Exact, rank.preceding())
            })
        {
            return None;
        }
        if subject == &fixed {
            if p.selection != OutcomeSelection::Fixed {
                return None;
            }
        } else if p.selection != Named
            || p.option.is_none()
            || producer
                .replace(p.producer?)
                .is_some_and(|i| Some(i) != p.producer)
        {
            return None;
        }
        positions.push(index);
    }
    if producer.is_some()
        && evidence
            .grants
            .iter()
            .filter(|p| p.producer == producer)
            .count()
            != options.len()
    {
        return None;
    }
    let picks = if options.is_empty() {
        Picks::Fixed
    } else {
        Picks::One
    };
    if !evidence.grants.join(key, &positions, picks, |mut rows| {
        for row in &mut rows {
            row.written = Some(clause.into());
            increase(row);
        }
        rows
    }) {
        return None;
    }
    Some(())
}

fn expert_targets(body: &str) -> Option<(&str, Option<u8>)> {
    if let Some(level) = body.strip_prefix("At ") {
        let (n, target) = level.split_once(" level, you gain expert proficiency in ")?;
        let i = n.trim_end_matches(char::is_alphabetic).parse::<u8>().ok()?;
        if !(1..=20).contains(&i) {
            return None;
        }
        let suffix = match i {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        };
        return (format!("{i}{suffix}") == n).then_some((target, Some(i)));
    }
    let target = [
        "You become an expert in ",
        "You also become an expert in ",
        "You gain expert proficiency in ",
    ]
    .into_iter()
    .find_map(|p| body.strip_prefix(p))?;
    Some((target, None))
}

/// A structured rank cannot establish unconditional expertise when the
/// next sentence explicitly qualifies the same award.
pub(in crate::progression) fn disputed_expertise(
    record: &SourceBackedRecord,
    skill: &Subject,
) -> bool {
    let Some(text) = support::description(record) else {
        return false;
    };
    text.split("<p>").any(|paragraph| {
        let paragraph = paragraph.split("</p>").next().unwrap_or_default().trim();
        std::iter::once(0)
            .chain(paragraph.match_indices(". ").map(|(i, _)| i + 2))
            .any(|start| {
                let Some((body, tail)) = sentence(&paragraph[start..]) else {
                    return false;
                };
                let Some((names, None)) = expert_targets(body) else {
                    return false;
                };
                names
                    .split(" and ")
                    .any(|name| subject(name).as_ref() == Some(skill))
                    && sentence(tail)
                        .is_some_and(|(body, _)| qualifies_previous(&body.to_ascii_lowercase()))
            })
    })
}

// A stated destination is a floor even when phrased as “increases to”.
// Only a stated source rank can establish a single-step increase.
fn rank_award(text: &str, clause: &str) -> Option<Vec<ProficiencyOutcome>> {
    let text = text.strip_prefix("In addition, ").unwrap_or(text);
    let (target, rank) = if let Some(award) = text
        .strip_prefix("your proficiency rank in ")
        .or_else(|| text.strip_prefix("Your proficiency rank in "))
    {
        let (name, rank) = award.split_once(" increases to ")?;
        (subject(name)?, parse::rank_word(rank)?)
    } else if let Some(award) = text
        .strip_prefix("you gain ")
        .or_else(|| text.strip_prefix("You gain "))
    {
        let (rank, name) = award.split_once(" proficiency in ")?;
        (subject(name)?, parse::rank_word(rank)?)
    } else {
        let award = text
            .strip_prefix("You also become ")
            .or_else(|| text.strip_prefix("You become "))?;
        let (base, upgrade) = award.split_once(" or become ")?;
        let (upgrade, prior_rank) = upgrade.split_once(" if you were already ")?;
        let (rank, base) = parse::rank_prefix(base)?;
        let (higher, upgrade) = parse::rank_prefix(upgrade)?;
        let target = subject(base.strip_prefix("in ")?)?;
        if target != subject(upgrade.strip_prefix("in ")?)?
            || parse::rank_word(prior_rank)? != rank
            || higher.preceding() != Ranked(rank)
        {
            return None;
        }
        return Some(
            [
                (rank, GrantComparison::Below),
                (higher, GrantComparison::AtLeast),
            ]
            .map(|(result, op)| {
                let mut row = grant(clause, target.clone(), result);
                row.selection = Automatic;
                row.activation = Some(prior(&target, op, Ranked(rank)));
                row
            })
            .into(),
        );
    };
    matches!(target, Subject::Lore { .. }).then(|| vec![grant(clause, target, rank)])
}

// When the original rank is already met, some grants offer a finite
// alternative or a lower rank in a different Lore skill. Require every
// option, including each input rank, before admitting the substitution.
fn ranked_replacement(
    first: &str,
    rest: &str,
    tail: &str,
) -> Option<(
    ProficiencyOutcome,
    atlas_domain::ProficiencyReplacement,
    Vec<ProficiencyOutcome>,
)> {
    let award = first.strip_prefix("You become ").or_else(|| {
        let (dc, award) = first
            .strip_prefix("Your proficiency in ")?
            .split_once(", and you become ")?;
        let (class, rank) = dc.split_once(" class DC increases to ")?;
        parse::rank_word(rank)?;
        class.chars().all(char::is_alphabetic).then_some(award)
    })?;
    let (rank_text, name) = award.split_once(" in ")?;
    let rank = parse::rank_word(rank_text.trim_start_matches("an ").trim_start_matches("a "))?;
    let base = subject(name)?;
    let (condition, next) = sentence(tail)?;
    let (guard, options) = condition
        .strip_prefix("If you")?
        .split_once(", you instead become ")?;
    let guard = guard
        .strip_prefix("'re already ")
        .or_else(|| guard.strip_prefix(" were already "))?;
    let test = format!("{rank_text} in {name}");
    if guard != test && guard != rank_text {
        return None;
    }
    let clause = span(rest, next)?;
    let mut rows = Vec::new();
    if let Some(list) = options.strip_prefix("trained in your choice of ") {
        let (a, b) = list.split_once(" or ")?;
        let (a, b) = (subject(a)?, subject(b)?);
        if a == b || a == base || b == base {
            return None;
        }
        for (i, s) in [a, b].into_iter().enumerate() {
            let mut row = grant(clause, s, Trained);
            row.selection = Named;
            row.option = Some(i);
            rows.push(row);
        }
    } else {
        if !matches!(base, Subject::Lore { .. }) {
            return None;
        }
        let (higher, last) = options.rsplit_once(" or ")?;
        if last != "trained in another Lore skill of your choice" {
            return None;
        }
        let target = Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        };
        let mut expected = rank;
        for item in higher.trim_end_matches(',').split(", ") {
            let (result, from) = item.split_once(" in another Lore skill you're ")?;
            let parse =
                |s: &str| parse::rank_word(s.trim_start_matches("an ").trim_start_matches("a "));
            let from = parse(from.strip_suffix(" in")?)?;
            if parse(result)? != expected || Ranked(from) != expected.preceding() {
                return None;
            }
            let mut row = grant(clause, target.clone(), expected);
            row.eligibility = Some(prior(&target, GrantComparison::Exact, Ranked(from)));
            rows.push(row);
            expected = from;
        }
        if expected != Trained {
            return None;
        }
        rows.push(grant(clause, target, Trained));
        for p in &mut rows {
            p.selection = Open;
        }
    }
    for p in &mut rows {
        p.availability = Some(prior(&base, GrantComparison::AtLeast, Ranked(rank)));
    }
    let change = atlas_domain::ProficiencyReplacement {
        subjects: vec![base.clone()],
        scope: ReplacementScope::Whole,
        condition: format!("you’re already {test}"),
    };
    Some((grant(clause, base, rank), change, rows))
}

impl Context<'_> {
    pub(super) fn direct_award(&self, rest: &str, key: &str, evidence: &mut SourceDecisions) {
        let Some((first, tail)) = sentence(rest) else {
            return;
        };
        if let Some((base, change, rows)) = ranked_replacement(first, rest, tail) {
            if !self.disputed_target(evidence, false, |s| s == &base.subject)
                && !self.overlaps_choice(
                    evidence,
                    &rows.iter().map(|p| p.subject.clone()).collect::<Vec<_>>(),
                )
            {
                bind(evidence, key, vec![base], Some((change, rows)));
            }
            return;
        }
        let Some(clause) = span(rest, tail) else {
            return;
        };
        if let Some(award) = rank_award(first, clause) {
            let target = &award[0].subject;
            if !self.disputed_target(evidence, false, |s| s == target)
                && !evidence.grants.iter().any(|p| &p.subject == target)
            {
                evidence.grants.declare(key.into(), Picks::Fixed, award);
            }
            return;
        }
        if first.contains("increase your proficiency")
            || first.starts_with("Increase your proficiency")
        {
            increase_choices(self, first, clause, key, evidence);
            return;
        }
        let first = if let Some(review) = self.review()
            && review.clause == clause
            && let reviewed::evidence::Rule::IndependentClause { award } = &review.rule
        {
            award.as_str()
        } else {
            first
        };
        let Some((targets, level)) = expert_targets(first) else {
            return;
        };
        let mut award = Vec::new();
        let mut substitute = None;
        if let Some((name, trigger)) =
            targets.split_once(", or in another trained skill if you were already expert in ")
        {
            if level.is_some() || trigger != name {
                return;
            }
            let Some(skill) = named_skill(name) else {
                return;
            };
            award.push(grant(clause, skill.clone(), Expert));
            let (change, mut p) = replacement(
                clause,
                Expert,
                vec![skill.clone()],
                ReplacementScope::Whole,
                format!("you’re already an expert in {name}"),
                selected_skill(),
            );
            p.availability = Some(prior(&skill, GrantComparison::AtLeast, Ranked(Expert)));
            p.eligibility = Some(prior(&p.subject, GrantComparison::Exact, Ranked(Trained)));
            substitute = Some((change, vec![p]));
        } else {
            for name in targets.split(" and ") {
                let Some(s) = subject(name) else { return };
                if award.len() == 2 || award.iter().any(|p| p.subject == s) {
                    return;
                }
                let mut row = grant(clause, s, Expert);
                row.level = level;
                award.push(row);
            }
        }
        if substitute.is_some()
            && evidence
                .grants
                .iter()
                .any(|p| p.subject == selected_skill())
        {
            return;
        }
        bind(evidence, key, award, substitute);
    }
}

fn bind(
    evidence: &mut SourceDecisions,
    key: &str,
    award: Vec<ProficiencyOutcome>,
    substitute: Option<(
        atlas_domain::ProficiencyReplacement,
        Vec<ProficiencyOutcome>,
    )>,
) {
    // A matching source field can own later stages as well. Keep that
    // schedule intact and verify the whole clause before changing any key.
    let mut existing = vec![];
    let mut additions = vec![];
    for row in award {
        let mut matches = evidence
            .grants
            .located()
            .filter(|(_, p)| p.subject == row.subject && p.level == row.level);
        if let Some((i, p)) = matches.next() {
            if matches.next().is_some()
                || p.rank != row.rank
                || p.selection != OutcomeSelection::Fixed
                || p.activation.is_some()
                || p.eligibility.is_some()
                || p.availability.is_some()
            {
                return;
            }
            existing.push(i);
        } else {
            additions.push(row);
        }
    }
    if substitute.is_none() && additions.is_empty() && existing.len() == 1 {
        return;
    }
    if evidence
        .grants
        .join(key, &existing, Picks::Fixed, |mut rows| {
            rows.extend(additions);
            rows
        })
        && let Some((change, p)) = substitute
    {
        evidence.grants.substitute(key, Picks::One, change, p);
    }
}
