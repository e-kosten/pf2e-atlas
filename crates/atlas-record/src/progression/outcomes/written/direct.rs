//! Bounded direct awards and one-rank increases. Only explicit transitions
//! establish input ranks. Becoming an expert by itself grants a minimum.
use super::*;
use atlas_domain::ProficiencyChange;

pub(super) fn named_list(list: &str) -> Option<Vec<Subject>> {
    let (items, last) = list
        .rsplit_once(", or ")
        .or_else(|| list.split_once(" or "))?;
    let mut out = Vec::new();
    for name in items.split(", ").chain([last]) {
        let s = named_skill(name)?;
        if out.contains(&s) {
            return None;
        }
        out.push(s);
    }
    Some(out)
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

impl Context<'_> {
    pub(super) fn direct_award(&self, rest: &str, key: &str, evidence: &mut SourceDecisions) {
        if !rest.starts_with("You ") && !rest.starts_with("At ") && !rest.starts_with("Increase ") {
            return;
        }
        let Some((first, tail)) = sentence(rest) else {
            return;
        };
        let Some(clause) = span(rest, tail) else {
            return;
        };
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
            );
            p.availability = Some(prior(&skill, GrantComparison::AtLeast, Ranked(Expert)));
            p.eligibility = Some(prior(&p.subject, GrantComparison::Exact, Ranked(Trained)));
            substitute = Some((change, p));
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
                    || p.rank != Expert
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
            evidence.grants.substitute(key, Picks::One, change, vec![p]);
        }
    }
}
