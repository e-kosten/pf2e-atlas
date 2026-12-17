//! Bounded direct awards and one-rank increases. Only explicit transitions
//! establish input ranks. Becoming an expert by itself grants a minimum.
use super::*;
use atlas_domain::ProficiencyChange;

fn named_list(list: &str) -> Option<Vec<Subject>> {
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
        if !evidence.effects.is_empty() || !evidence.diagnostics.is_empty() {
            return None;
        }
        for (position, rank) in [(1, ProficiencyRank::Master), (2, Expert)] {
            for (i, subject) in choices.iter().enumerate() {
                let mut row = grant(clause, subject.clone(), rank);
                row.grant_key = Some(key.into());
                row.selection = Named;
                row.option = Some(i);
                row.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
                increase(&mut row);
                evidence.effects.push(row);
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
            .effects
            .iter()
            .enumerate()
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
            .effects
            .iter()
            .filter(|p| p.producer == producer)
            .count()
            != options.len()
    {
        return None;
    }
    for i in positions {
        let row = &mut evidence.effects[i];
        row.grant_key = Some(key.into());
        row.written = Some(clause.into());
        increase(row);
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
    // An independent choice, check bonus or substitution follows the
    // award. Never discard arbitrary trailing conditions.
    for join in [", and you choose ", " and gain a +", " and can use "] {
        if let Some((name, other)) = target.split_once(join) {
            if other.is_empty()
                || [
                    " if ",
                    " while ",
                    " unless ",
                    " until ",
                    " only ",
                    " for the duration",
                ]
                .iter()
                .any(|s| other.contains(s))
            {
                return None;
            }
            return Some((name, None));
        }
    }
    Some((target, None))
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
            increase_choices(first, clause, key, evidence);
            return;
        }
        let Some((targets, level)) = expert_targets(first) else {
            return;
        };
        let mut award = Vec::new();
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
            let mut p = replacement(
                clause,
                key,
                Expert,
                vec![skill.clone()],
                ReplacementScope::Whole,
                format!("you’re already an expert in {name}"),
            );
            p.availability = Some(prior(&skill, GrantComparison::AtLeast, Ranked(Expert)));
            p.eligibility = Some(prior(&p.subject, GrantComparison::Exact, Ranked(Trained)));
            award.push(p);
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
        if award.iter().any(|p| p.selection == Open)
            && evidence
                .effects
                .iter()
                .any(|p| p.subject == selected_skill())
        {
            return;
        }
        // A matching source field can own later stages as well. Keep that
        // schedule intact and verify the whole clause before changing any key.
        let mut existing = vec![];
        let mut additions = vec![];
        for mut row in award {
            let mut matches = evidence
                .effects
                .iter()
                .enumerate()
                .filter(|(_, p)| p.subject == row.subject && p.level == row.level);
            if let Some((i, p)) = matches.next() {
                if matches.next().is_some()
                    || p.rank != Expert
                    || p.selection != OutcomeSelection::Fixed
                    || p.activation.is_some()
                    || p.eligibility.is_some()
                    || p.availability.is_some()
                    || p.grant_key.is_some()
                {
                    return;
                }
                existing.push(i);
            } else {
                row.grant_key = Some(key.into());
                additions.push(row);
            }
        }
        if additions.is_empty() && existing.len() == 1 {
            return;
        }
        for index in existing {
            let p = &evidence.effects[index];
            let staged = evidence.effects.iter().any(|other| {
                other.field == p.field && other.subject == p.subject && other.level != p.level
            });
            if !staged {
                evidence.effects[index].grant_key = Some(key.into());
            }
        }
        evidence.effects.extend(additions);
    }
}
