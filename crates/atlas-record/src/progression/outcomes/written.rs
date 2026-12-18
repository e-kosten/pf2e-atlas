//! Exact, passive proficiency clauses supplement missing automation. A
//! declaration with conditions is never replaced by a less specific sentence.
mod direct;
mod picks;
mod replacements;
#[cfg(test)]
mod tests;

use super::*;
use crate::progression::{access, parse};
use OutcomeSelection::{Automatic, Named, Open};
use ProficiencyRank::{Expert, Trained};
use ProficiencyState::Ranked;
use ProficiencySubject as Subject;
#[cfg(test)]
use atlas_domain::SkillGroup;
use atlas_domain::{ProficiencyState, ReplacementScope};
use atlas_foundry_model::generated::AbilitySystemSourceActionTypeSourceFromSchemaValue::Passive;

fn prior(
    subject: &Subject,
    comparison: GrantComparison,
    rank: ProficiencyState,
) -> OutcomeCondition {
    OutcomeCondition::PriorRank {
        subject: subject.clone(),
        comparison,
        rank,
    }
}

fn subject(name: &str) -> Option<Subject> {
    match parse::proficiency_subject(name)? {
        s @ (Subject::Skill { .. } | Subject::Lore { .. }) => Some(s),
        _ => None,
    }
}

fn grant(span: &str, subject: Subject, rank: ProficiencyRank) -> ProficiencyOutcome {
    let mut row = ProficiencyOutcome::fixed(access::description().into(), subject, rank);
    if row.subject == selected_skill() {
        row.members = members().collect();
    }
    row.written = Some(span.into());
    row
}

fn replacement(
    clause: &str,
    rank: ProficiencyRank,
    subjects: Vec<Subject>,
    scope: ReplacementScope,
    condition: String,
) -> (atlas_domain::ProficiencyReplacement, ProficiencyOutcome) {
    let mut p = grant(clause, selected_skill(), rank);
    p.selection = Open;

    p.members.retain(|m| {
        !subjects
            .iter()
            .any(|s| matches!(s,Subject::Skill{name} if *name==m.name))
    });
    (
        atlas_domain::ProficiencyReplacement {
            subjects,
            scope,
            condition,
        },
        p,
    )
}

impl Context<'_> {
    pub(super) fn written_branches(&self, evidence: &mut SourceDecisions) {
        let pack = self.record.key().pack().as_str();
        let limited = match self.item {
            ItemSourceView::FeatSource(feat) if matches!(pack, "classfeatures" | "feats-srd") => {
                let Some(system) = feat.system.as_value() else {
                    return;
                };
                if system
                    .action_type
                    .as_value()
                    .and_then(|a| a.value.as_value())
                    != Some(&Passive)
                {
                    return;
                }
                system.frequency.as_value().is_some()
            }
            ItemSourceView::HeritageSource(_) if pack == "heritages" => false,
            _ => return,
        };
        let Some(text) = self.description() else {
            return;
        };
        if !limited {
            self.append_named_training(evidence);
        }
        if !limited && let Some(review) = self.review() {
            self.reviewed_choices(review, evidence);
        }
        let dedication = access::feat_facts(self.record).is_some_and(|(_, _, d, _)| d);

        // Only stand-alone sentences or whole adjacent sentence pairs in
        // ordinary paragraphs. In particular do not consume a conditional
        // prefix, a list of variants, a quoted fragment or a trailing proviso.
        for (paragraph_index, p) in text.split("<p>").skip(1).enumerate() {
            let Some((paragraph, _)) = p.split_once("</p>") else {
                continue;
            };
            for start in std::iter::once(0).chain(paragraph.match_indices(". ").map(|(i, _)| i + 2))
            {
                let rest = &paragraph[start..];
                let key = format!("{}:{paragraph_index}:{start}", access::description());
                // A passive feat can also include a limited-use action. Only
                // let its independent training clause qualify an existing
                // unconditional award, never synthesize an action benefit.
                if rest.starts_with("If you ")
                    && (!limited
                        || paragraph_index == 0
                            && replacements::has_fixed_anchor(&paragraph[..start], rest, evidence))
                {
                    replacements::automatic(&paragraph[..start], rest, &key, evidence);
                }
                if limited || pack == "heritages" {
                    continue;
                }
                self.direct_award(rest, &key, evidence);
                if pack != "feats-srd" {
                    continue;
                }
                if let Some((picks, batch)) = simple_training(rest).or_else(|| {
                    dedication
                        .then(|| training(rest))
                        .flatten()
                        .map(|batch| (Picks::One, batch))
                }) {
                    self.reconcile_training(picks, batch, evidence, paragraph_index, start)
                }
            }
        }
    }

    // A joint award may have different source support for each part. Reconcile
    // each automatic subject independently and each set of alternatives as a unit.
    fn reconcile_training(
        &self,
        selection: Picks,
        mut batch: Vec<ProficiencyOutcome>,
        evidence: &mut SourceDecisions,
        paragraph: usize,
        start: usize,
    ) {
        let mut part = 0;
        while !batch.is_empty() {
            let first = batch.remove(0);
            let mut group = vec![first];
            let (others, remaining) = batch.into_iter().partition::<Vec<_>, _>(|row| {
                row.selection == group[0].selection
                    && (row.selection != Automatic || row.subject == group[0].subject)
            });
            group.extend(others);
            let key = format!("{}:{paragraph}:{start}:{part}", access::description());
            part += 1;
            let picks = match group[0].selection {
                Named | Open => selection,
                _ => Picks::Fixed,
            };
            self.reconcile_group(key, picks, group, evidence);
            batch = remaining;
        }
    }

    fn reconcile_group(
        &self,
        key: String,
        picks: Picks,
        mut group: Vec<ProficiencyOutcome>,
        evidence: &mut SourceDecisions,
    ) {
        let selection = group[0].selection;
        let member = |subject: &Subject| group.iter().any(|g| &g.subject == subject);
        let overlaps = |row: &ProficiencyOutcome| {
            member(&row.subject) && (selection != Open || row.selection == Open)
        };
        // An unsupported rule for this target must not be bypassed by prose.
        // Diagnostics for unrelated effects should not suppress this grant.
        if evidence.diagnostics.iter().any(|d| {
            let Some(index) = d
                .field
                .strip_prefix("/system/rules/")
                .and_then(|index| index.parse::<usize>().ok())
            else {
                return false;
            };
            let Some(Some(RuleSource::ActiveEffectLike(rule))) = self.rules.get(index) else {
                return false;
            };
            let Some(path) = rule
                .path
                .as_value()
                .and_then(|p| p.strip_prefix("system.skills."))
            else {
                return false;
            };
            let binding = path.strip_suffix(".rank").unwrap_or(path);
            named_skill(binding).as_ref().is_some_and(member)
                || (selection != Automatic && binding.contains("{item|"))
        }) {
            return;
        }
        // The field, not a coincidentally similar choice elsewhere on the
        // record, binds the other alternatives to this declaration.
        let fields = evidence
            .grants
            .iter()
            .filter(|r| {
                overlaps(r) && r.selection == Named && r.field.starts_with("/system/rules/")
            })
            .map(|r| r.field.clone())
            .collect::<Vec<_>>();
        let mut disputed = Vec::new();
        let mut richer = false;
        let mut bases = Vec::new();
        for (index, row) in evidence.grants.located() {
            let related = if selection == Named && !fields.is_empty() {
                fields.contains(&row.field)
            } else {
                overlaps(row)
            };
            if !related {
                continue;
            }
            if row.lifetime != atlas_domain::GrantLifetime::Permanent
                || row.increase_from().is_some()
                || !row.field.starts_with("/system/rules/")
                || row.field.ends_with("/uuid")
                || row.level.is_some()
                || row.written.is_some()
            {
                richer = true;
                continue;
            }
            let guarded = row.activation.is_some()
                || row.eligibility.is_some()
                || row.availability.is_some()
                || row.decision.is_some();
            let compatible = member(&row.subject)
                && (selection == row.selection
                    || (selection == Automatic && row.selection == OutcomeSelection::Fixed))
                && (row.rank == Trained || (guarded && row.rank == Expert));
            if compatible {
                richer |= guarded || selection == Open;
                bases.push(index);
            } else {
                disputed.push(index);
            }
        }
        // Preserve the compatible intersection on disagreement. Do not
        // complete the prompt from text or weaken a structured predicate.
        if !disputed.is_empty() {
            for &index in &disputed {
                conflict(
                    &mut evidence.diagnostics,
                    evidence.grants[index].field.clone(),
                );
            }
            evidence.grants.withdraw(disputed);
            return;
        }
        if richer {
            return;
        }
        if bases.is_empty() {
            evidence.grants.declare(key, picks, group);
            return;
        }
        if group.iter().any(|row| {
            bases
                .iter()
                .filter(|&&i| evidence.grants[i].subject == row.subject)
                .count()
                != 1
        }) {
            for index in bases {
                conflict(
                    &mut evidence.diagnostics,
                    evidence.grants[index].field.clone(),
                );
            }
            return;
        }
        for &index in &bases {
            let base = &evidence.grants[index];
            for row in group.iter_mut().filter(|r| r.subject == base.subject) {
                row.producer = base.producer;
                row.option = base.option;
            }
            let Some(i) = group
                .iter()
                .position(|r| r.subject == base.subject && r.rank == Trained)
            else {
                return;
            };
            group[i].field.clone_from(&base.field);
        }
        evidence.grants.join(&key, &bases, picks, |_| group);
    }
}

fn conflict(diagnostics: &mut Vec<ProficiencyDiagnostic>, field: String) {
    let diagnostic = ProficiencyDiagnostic {
        field,
        reason: ProficiencyIssue::Conflict,
    };
    if !diagnostics.contains(&diagnostic) {
        diagnostics.push(diagnostic);
    }
}

/// Split once at a sentence boundary. Leave the remainder intact so
/// two-sentence branches and the checked evidence use the same text.
fn sentence(rest: &str) -> Option<(&str, &str)> {
    if let Some((body, tail)) = rest.split_once(". ") {
        return Some((body, tail));
    }
    rest.strip_suffix('.').map(|body| (body, ""))
}

fn span<'a>(rest: &'a str, tail: &str) -> Option<&'a str> {
    // A second sentence may qualify the first. Do not read an unsupported
    // duration, exception, or condition as a plain grant.
    let next_level = tail
        .strip_prefix("At ")
        .and_then(|s| s.split_once(" level"))
        .is_some_and(|(n, clause)| {
            n.trim_end_matches(char::is_alphabetic)
                .parse::<u8>()
                .is_ok()
                && (clause.starts_with(" you become ") || clause.starts_with(", if you gain "))
        });
    if !tail.is_empty()
        && !next_level
        && ![
            "You gain ",
            "You also gain ",
            "You become trained in ",
            "You also become trained in ",
            "You can use ",
            "You can always ",
            "You can spend ",
            "You have familiarity ",
            "Whenever your proficiency ",
            "Whenever you roll ",
            "You cast ",
            "When you get ",
            "In addition, ",
            "Additionally, ",
            "Finally, you gain ",
            "You incorporate ",
            "Many feats ",
            "When using a skill ",
            "While wearing ",
        ]
        .iter()
        .any(|p| tail.starts_with(p))
    {
        return None;
    }
    rest.strip_suffix(tail).map(str::trim_end)
}

fn simple_training(rest: &str) -> Option<(Picks, Vec<ProficiencyOutcome>)> {
    let (first, tail) = sentence(rest)?;
    let skill = first.strip_prefix("You become trained in ")?;
    let clause = span(rest, tail)?;
    if skill == "two skills of your choice" {
        return Some((
            Picks::DistinctPair,
            (1..=2)
                .map(|position| {
                    let mut p = grant(clause, selected_skill(), Trained);
                    p.selection = Open;
                    p.decision = Picks::DistinctPair.locator(position);
                    p
                })
                .collect(),
        ));
    }
    let name = skill.strip_suffix(", or become an expert if you were already trained")?;
    Some((
        Picks::Fixed,
        branch(clause, named_skill(name)?, Automatic, None, None).into(),
    ))
}
fn training(rest: &str) -> Option<Vec<ProficiencyOutcome>> {
    let (first, tail) = sentence(rest)?;
    if let Some(names) = first.strip_prefix("When you take this dedication, choose ") {
        let (effect, after) = sentence(tail)?;
        if effect
            != "You become trained in that skill, or you become expert if you were already trained"
        {
            return None;
        }
        let (items, last) = names.rsplit_once(", or ")?;
        let choices = items
            .split(", ")
            .chain([last])
            .map(named_skill)
            .collect::<Option<Vec<_>>>()?;
        return alternatives(span(rest, after)?, &choices, Named, false);
    }
    let independent = [
        "Regardless of your choice, you also either become trained in ",
        "Regardless of whether you choose an arcane or primal cantrip, you also either become trained in ",
    ]
    .into_iter()
    .find_map(|prefix| first.strip_prefix(prefix));
    if let Some(names) = independent {
        let (pair, guard) = names.split_once(", or an expert in one of ")?;
        let both = match guard {
            "these skills if you are already trained in both" => true,
            "those skills in which you were already trained" => false,
            _ => return None,
        };
        return with_pair(span(rest, tail)?, pair, vec![], both);
    }
    let text = first
        .strip_prefix("You become trained in ")
        .or_else(|| first.strip_prefix("You also become trained in "))?;
    if text
        == "one skill of your choice, or expert in a skill of your choice in which you were trained"
    {
        return Some(branch(span(rest, tail)?, selected_skill(), Open, None, None).into());
    }
    if let Some((names, test)) = text.split_once("; if you were already trained") {
        let written = span(rest, tail)?;
        return match test {
            ", you become an expert instead" | ", you become an expert" => {
                named(written, names, false)
            }
            " in either, you become an expert in that skill instead" if names.contains(" and ") => {
                named(written, names, false)
            }
            " in that skill, you become an expert instead" => {
                with_pair(written, names, vec![], false)
            }
            " in both these skills, you become an expert in one of them instead" => {
                with_pair(written, names, vec![], true)
            }
            " in the skill, you become an expert instead" => {
                let (choice, lore) = names.split_once(" and in ")?;
                let s = subject(lore)?;
                if !matches!(s, Subject::Lore { .. }) {
                    return None;
                }
                with_pair(written, choice, vec![grant(written, s, Trained)], false)
            }
            _ => None,
        };
    }
    if let Some(names) = [
        " or become an expert in it if you were already trained",
        " or become an expert if you were already trained in it",
        ", or expert if you were already trained",
        ", or an expert if you were already trained",
    ]
    .into_iter()
    .find_map(|suffix| text.strip_suffix(suffix))
    {
        return named(span(rest, tail)?, names, false);
    }

    let (test, after) = sentence(tail)?;
    match test {
        "If you were already trained, you become an expert instead" => {
            named(span(rest, after)?, text, false)
        }
        "If you are already trained in one or both of these skills, you become an expert in that skill" =>
        {
            let (extra, tail) = sentence(after)?;
            if extra
                != "If you are already an expert in both skills, you become trained in a skill of your choice"
            {
                return None;
            }
            named(span(rest, tail)?, text, true)
        }
        _ => None,
    }
}

fn named(span: &str, names: &str, fallback: bool) -> Option<Vec<ProficiencyOutcome>> {
    let mut rows = Vec::new();
    let (main, other) = names.split_once(" and ").map_or((names, None), |(a, b)| {
        (a, Some(b.strip_prefix("in ").unwrap_or(b)))
    });
    if main.contains(" or ") && !fallback {
        if let Some(name) = other {
            let s = subject(name)?;
            if !matches!(s, Subject::Lore { .. }) {
                return None;
            }
            rows.extend(branch(span, s, Automatic, None, None));
        }
        return with_pair(span, main, rows, false);
    }
    let a = subject(main)?;
    rows.extend(branch(span, a.clone(), Automatic, None, None));
    if let Some(name) = other {
        let b = subject(name)?;
        if a == b {
            return None;
        }
        if fallback {
            let guard = OutcomeCondition::All(
                [&a, &b]
                    .map(|s| prior(s, GrantComparison::AtLeast, Ranked(Expert)))
                    .into(),
            );
            let mut row = grant(span, selected_skill(), Trained);
            row.selection = Open;
            row.members.retain(|m| {
                ![&a, &b]
                    .into_iter()
                    .any(|s| matches!(s, Subject::Skill {name} if name == &m.name))
            });
            row.availability = Some(guard);
            rows.push(row);
        }
        rows.extend(branch(span, b, Automatic, None, None));
    } else if fallback {
        return None;
    }
    Some(rows)
}

fn with_pair(
    span: &str,
    main: &str,
    mut rows: Vec<ProficiencyOutcome>,
    both: bool,
) -> Option<Vec<ProficiencyOutcome>> {
    let pair = main
        .strip_prefix("your choice of ")
        .or_else(|| main.strip_prefix("either "))
        .unwrap_or(main);
    let (a, b) = pair.split_once(" or ")?;
    rows.extend(alternatives(
        span,
        &[named_skill(a)?, named_skill(b)?],
        Named,
        both,
    )?);
    Some(rows)
}

fn alternatives(
    span: &str,
    choices: &[Subject],
    selection: OutcomeSelection,
    both: bool,
) -> Option<Vec<ProficiencyOutcome>> {
    if choices.len() < 2 || (both && choices.len() != 2) {
        return None;
    }
    let mut rows = Vec::new();
    for (i, s) in choices.iter().enumerate() {
        if choices[..i].contains(s) {
            return None;
        }
        let other = both.then(|| prior(&choices[1 - i], GrantComparison::AtLeast, Ranked(Trained)));
        rows.extend(branch(span, s.clone(), selection, Some(i), other));
    }
    Some(rows)
}

fn branch(
    span: &str,
    subject: Subject,
    selection: OutcomeSelection,
    option: Option<usize>,
    other: Option<OutcomeCondition>,
) -> [ProficiencyOutcome; 2] {
    [Trained, Expert].map(|rank| {
        let mut row = grant(span, subject.clone(), rank);
        row.selection = selection;
        row.option = option;
        let test = prior(&subject, GrantComparison::Exact, rank.preceding());
        if selection == Automatic {
            row.activation = Some(test);
        } else {
            row.eligibility = Some(match (&other, rank) {
                (Some(other), Expert) => OutcomeCondition::All(vec![test, other.clone()]),
                _ => test,
            });
        }
        row
    })
}
