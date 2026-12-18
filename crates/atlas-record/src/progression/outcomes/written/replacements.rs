//! Resolve an automatic-training fallback against the actual awards in its paragraph.
use super::*;
use OutcomeSelection::Fixed;
use ReplacementScope::{Affected, Whole};
use grants::Location;

fn referent(rest: &str) -> Option<&str> {
    let conditional = rest.strip_prefix("If you ")?;
    let conditional = conditional.strip_prefix("would ").unwrap_or(conditional);
    let (reference, result) = conditional
        .strip_prefix("automatically become trained in ")
        .or_else(|| conditional.strip_prefix("automatically be trained in "))?
        .rsplit_once(", you ")?;
    let award = result.strip_prefix("instead ").unwrap_or(result);
    let target = award
        .strip_prefix("become trained in ")
        .or_else(|| award.strip_prefix("gain the trained rank in "))?;
    matches!(
        target,
        "a skill of your choice" | "another skill of your choice"
    )
    .then(|| {
        reference
            .strip_suffix(" (from your background or class, for example)")
            .unwrap_or(reference)
    })
}

fn training(sentence: &str) -> Option<&str> {
    [
        "You gain the trained proficiency rank in ",
        "You gain the trained proficiency in ",
        "You're trained in ",
        "You are trained in ",
        "You become trained in ",
    ]
    .into_iter()
    .find_map(|p| sentence.strip_prefix(p))
}

pub(super) fn ordinary(p: &ProficiencyOutcome) -> bool {
    p.rank == Trained
        && p.level.is_none()
        && p.activation.is_none()
        && p.availability.is_none()
        && p.lifetime == atlas_domain::GrantLifetime::Permanent
        && p.increase_from().is_none()
}

fn fixed(evidence: &SourceDecisions, subject: &Subject) -> Option<Location> {
    let mut candidates = evidence.grants.located().filter(|(i, p)| {
        p.subject == *subject
            && p.selection == Fixed
            && ordinary(p)
            && evidence.grants.independent(*i)
    });
    let (i, _) = candidates.next()?;
    candidates.next().is_none().then_some(i)
}

/// A named pair must be exactly one source prompt. Preserve its option order
/// and its eligibility tests rather than synthesizing options from text.
fn named_pair(evidence: &SourceDecisions, names: &str) -> Option<Vec<Location>> {
    let (a, b) = names.split_once(" or ")?;
    let subjects = [named_skill(a)?, named_skill(b)?];
    if subjects[0] == subjects[1] {
        return None;
    }
    let indices = evidence
        .grants
        .located()
        .filter_map(|(i, p)| {
            (subjects.contains(&p.subject) && p.selection == Named && ordinary(p)).then_some(i)
        })
        .collect::<Vec<_>>();
    let &[x, y] = indices.as_slice() else {
        return None;
    };
    let p = &evidence.grants[x];
    let q = &evidence.grants[y];
    (p.subject != q.subject
        && p.field == q.field
        && p.producer == q.producer
        && p.option != q.option
        && evidence
            .grants
            .iter()
            .filter(|r| r.field == p.field && r.producer == p.producer)
            .count()
            == 2)
        .then_some(indices)
}

struct Awards {
    indices: Vec<Location>,
    scope: ReplacementScope,
    target: String,
}

fn pair(
    context: &Context<'_>,
    evidence: &mut SourceDecisions,
    names: &str,
    clause: &str,
    table: Option<&table::Binding>,
) -> Option<Awards> {
    if let Some((base, options)) = names.split_once(" and either ").or_else(|| {
        names
            .strip_prefix("either ")?
            .split_once(", and ")
            .map(|(options, base)| (base, options))
    }) {
        let mut indices = vec![fixed(evidence, &named_skill(base)?)?];
        indices.extend(named_pair(evidence, options)?);
        return Some(Awards {
            indices,
            scope: Affected,
            target: format!("{base} or the skill you chose ({options})"),
        });
    }
    if let Some(binding) = table.filter(|t| t.target == names) {
        // Keep the entire option together, even when only one skill is affected.
        return Some(Awards {
            indices: evidence
                .grants
                .located()
                .filter_map(|(i, p)| (p.producer == Some(binding.producer)).then_some(i))
                .collect(),
            scope: Affected,
            target: format!("one of {names}"),
        });
    }
    let (a, b) = names.split_once(" and ")?;
    let subjects = [named_skill(a)?, named_skill(b)?];
    if subjects[0] == subjects[1] {
        return None;
    }
    let indices = match subjects.each_ref().map(|s| fixed(evidence, s)) {
        [Some(x), Some(y)] => vec![x, y],
        // A complete independent written award can supply a missing pair.
        // Never broaden a partial or conditional structured declaration.
        [None, None]
            if !evidence
                .grants
                .iter()
                .any(|p| subjects.contains(&p.subject))
                && !context.disputed_target(evidence, false, |s| subjects.contains(s)) =>
        {
            for s in &subjects {
                evidence.grants.fixed(grant(clause, s.clone(), Trained));
            }
            vec![
                fixed(evidence, &subjects[0])?,
                fixed(evidence, &subjects[1])?,
            ]
        }
        _ => return None,
    };
    Some(Awards {
        indices,
        scope: Affected,
        target: format!("{a} or {b}"),
    })
}

pub(super) fn has_fixed_anchor(prefix: &str, rest: &str, evidence: &SourceDecisions) -> bool {
    let Some((clause, _)) = sentence(rest) else {
        return false;
    };
    let previous = prefix
        .trim_end()
        .trim_end_matches('.')
        .rsplit(". ")
        .next()
        .and_then(training);
    let Some(name) = referent(clause) else {
        return false;
    };
    previous == Some(name)
        && named_skill(name)
            .and_then(|s| fixed(evidence, &s))
            .is_some()
}

pub(super) fn automatic(
    context: &Context<'_>,
    prefix: &str,
    rest: &str,
    key: &str,
    evidence: &mut SourceDecisions,
    table: Option<&table::Binding>,
) {
    let Some((first, tail)) = sentence(rest) else {
        return;
    };
    let Some(target) = referent(first) else {
        return;
    };
    let Some(previous) = prefix
        .trim_end()
        .strip_suffix('.')
        .and_then(|p| p.rsplit(". ").next())
    else {
        return;
    };
    let before = training(previous);
    let Some(clause) = rest.strip_suffix(tail).map(str::trim_end) else {
        return;
    };
    if !independent_tail(tail) {
        return;
    }
    let resolved = match target {
        "one of these skills" | "one of those skills" => {
            before.and_then(|names| pair(context, evidence, names, previous, table))
        }
        "both these skills" => {
            let Some((_, options)) = previous.split_once("become trained in your choice of ")
            else {
                return;
            };
            if let Some(indices) = named_pair(evidence, options) {
                Some(Awards {
                    indices,
                    scope: Whole,
                    target: format!("both {}", options.replace(" or ", " and ")),
                })
            } else {
                // A choice targeting different skills or ranks cannot
                // establish this award. Isolate the affected prompt.
                let subjects = options
                    .split(" or ")
                    .filter_map(named_skill)
                    .collect::<Vec<_>>();
                let fields = evidence
                    .grants
                    .iter()
                    .filter(|p| p.selection == Named && subjects.contains(&p.subject))
                    .map(|p| p.field.clone())
                    .collect::<Vec<_>>();
                if let [field, ..] = fields.as_slice()
                    && fields.iter().all(|f| f == field)
                {
                    conflict(&mut evidence.diagnostics, field.clone());
                    evidence.grants.retain(|p| p.field != *field);
                }
                return;
            }
        }
        name => {
            let Some(name) = (if matches!(name, "this skill" | "it") {
                before
            } else {
                Some(name)
            }) else {
                return;
            };
            named_skill(name)
                .and_then(|s| fixed(evidence, &s))
                .map(|i| Awards {
                    indices: vec![i],
                    scope: Whole,
                    target: name.into(),
                })
        }
    };
    let Some(Awards {
        indices,
        scope,
        target,
    }) = resolved
    else {
        return;
    };
    let mut subjects = Vec::new();
    for i in &indices {
        let p = &evidence.grants[*i];
        if matches!(p.subject, Subject::Skill { .. }) && !subjects.contains(&p.subject) {
            subjects.push(p.subject.clone());
        }
    }
    let affected = scope == Affected;
    let (change, mut substitute) = replacement(
        clause,
        Trained,
        subjects,
        scope,
        format!("you would automatically become trained in {target}"),
    );
    if affected {
        // Unselected options are not awarded. They remain possible targets,
        // unlike mandatory skills shared by every selection.
        substitute.members = members()
            .filter(|m| {
                !indices.iter().any(|i| {
                    let p = &evidence.grants[*i];
                    p.selection == Fixed
                        && matches!(&p.subject,Subject::Skill{name} if *name==m.name)
                })
            })
            .collect();
    }
    let picks = if indices
        .iter()
        .any(|&i| evidence.grants[i].selection == Named)
    {
        Picks::One
    } else {
        Picks::Fixed
    };
    if evidence
        .grants
        .join(key, &indices, picks, std::convert::identity)
    {
        evidence
            .grants
            .substitute(key, Picks::One, change, vec![substitute]);
    }
}

/// The trigger tests the rank in the original subject, never the
/// substitute the player chooses. A semicolon and adjacent sentences can
/// express exactly the same prior-training condition.
pub(super) fn prior_training(
    context: &Context<'_>,
    rest: &str,
    key: &str,
    evidence: &mut SourceDecisions,
) -> Option<()> {
    let (first, next) = sentence(rest)?;
    let (previous, condition, tail) = if let Some((award, condition)) = first
        .split_once("; if ")
        .or_else(|| first.split_once(", if "))
    {
        (award, condition, next)
    } else {
        let (conditional, tail) = sentence(next)?;
        (first, conditional.strip_prefix("If ")?, tail)
    };
    let names = training(previous)?;
    let trigger = condition
        .strip_prefix("you were already trained in ")
        .or_else(|| condition.strip_prefix("you are already trained in "))
        .or_else(|| condition.strip_prefix("you're already trained in "))?;
    let (target, result) = trigger.split_once(", you ")?;
    let target = target
        .strip_suffix(" (from your background or class, for example)")
        .or_else(|| target.strip_suffix(" from another source"))
        .unwrap_or(target);
    let result = result.strip_prefix("instead ").unwrap_or(result);
    let result = result.strip_suffix(" instead").unwrap_or(result);
    if !matches!(
        result,
        "become trained in a skill of your choice"
            | "become trained in another skill of your choice"
            | "become trained in the skill of your choice"
    ) {
        return None;
    }
    let clause = span(rest, tail)?;
    let mut indices = Vec::new();
    let mut additions = Vec::new();
    let (subjects, picks, reference) =
        if matches!(target, "both of these skills" | "both skills" | "these") {
            let list = names.strip_prefix("your choice of ").unwrap_or(names);
            let subjects = super::direct::named_list(list)?;
            if subjects.len() != 2 && target != "these" {
                return None;
            }
            if context.disputed_target(evidence, true, |s| subjects.contains(s)) {
                return None;
            }
            let present = evidence
                .grants
                .located()
                .filter(|(_, p)| subjects.contains(&p.subject))
                .collect::<Vec<_>>();
            if present.is_empty() {
                for (i, s) in subjects.iter().enumerate() {
                    let mut p = grant(clause, s.clone(), Trained);
                    p.selection = Named;
                    p.option = Some(i);
                    additions.push(p);
                }
            } else {
                let producer = present[0].1.producer?;
                if !subjects
                    .iter()
                    .all(|s| present.iter().filter(|(_, p)| p.subject == *s).count() == 1)
                    || present.iter().any(|(_, p)| {
                        p.producer != Some(producer)
                            || p.selection != Named
                            || !ordinary(p)
                            || p.eligibility.is_some()
                            || p.decision.is_some()
                    })
                {
                    return None;
                }
                indices.extend(present.into_iter().map(|(i, _)| i));
            }
            (
                subjects,
                Picks::One,
                list.replace(", or ", ", and ").replace(" or ", " and "),
            )
        } else {
            let target = if matches!(target, "it" | "this skill") {
                names
            } else {
                target
            };
            let s = subject(target)?;
            // A joint sentence can grant a skill alongside a feat, Lore or
            // proficiencies in equipment. The condition must name this award.
            let sibling_lore = names
                .strip_prefix(target)
                .and_then(|tail| tail.strip_prefix(" and "))
                .and_then(subject)
                .filter(|s| matches!(s, Subject::Lore { .. }));
            let simultaneous = names.strip_prefix(target).is_some_and(|tail| {
                tail.strip_prefix(" and gain the ")
                    .or_else(|| tail.strip_prefix(", and you gain the "))
                    .is_some_and(|award| award.ends_with(" skill feat"))
                    || tail.starts_with(" and learn the ") && tail.ends_with(" language")
            }) || names.rsplit_once(", and ").is_some_and(|(other, last)| {
                last == target && other.ends_with("class DC") && !other.contains(" or ")
            });
            if names != target && !simultaneous && sibling_lore.is_none() {
                return None;
            }
            if context.disputed_target(evidence, false, |x| *x == s) {
                return None;
            }
            if let Some(i) = fixed(evidence, &s) {
                indices.push(i);
            } else if evidence.grants.iter().any(|r| r.subject == s) {
                return None;
            } else {
                additions.push(grant(clause, s.clone(), Trained));
            }
            if let Some(lore) = sibling_lore
                && !evidence.grants.iter().any(|p| p.subject == lore)
                && !context.disputed_target(evidence, false, |x| *x == lore)
            {
                evidence.grants.fixed(grant(clause, lore, Trained));
            }
            (vec![s], Picks::Fixed, target.to_owned())
        };
    if evidence.grants.join(key, &indices, picks, |mut rows| {
        rows.extend(additions);
        rows
    }) {
        substitute_prior(evidence, key, clause, subjects, &reference);
    }
    Some(())
}
pub(super) fn substitute_prior(
    evidence: &mut SourceDecisions,
    key: &str,
    clause: &str,
    subjects: Vec<Subject>,
    reference: &str,
) {
    let mut guards = subjects
        .iter()
        .map(|s| prior(s, GrantComparison::AtLeast, Ranked(Trained)))
        .collect::<Vec<_>>();
    let (change, mut other) = replacement(
        clause,
        Trained,
        subjects,
        Whole,
        format!("you’re already trained in {reference}"),
    );
    other.availability = if guards.len() == 1 {
        guards.pop()
    } else {
        Some(OutcomeCondition::All(guards))
    };
    evidence
        .grants
        .substitute(key, Picks::One, change, vec![other]);
}
