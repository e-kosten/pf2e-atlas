//! Resolve an automatic-training fallback against the actual awards in its paragraph.
use super::*;
use OutcomeSelection::Fixed;
use ReplacementScope::{Affected, Whole};
use grants::Location;

fn referent(rest: &str) -> Option<&str> {
    let conditional = rest.strip_prefix("If you ")?;
    let (reference, result) = conditional
        .strip_prefix("would ")
        .unwrap_or(conditional)
        .strip_prefix("automatically become trained in ")?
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

fn ordinary(p: &ProficiencyOutcome) -> bool {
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

fn pair(evidence: &mut SourceDecisions, names: &str, clause: &str) -> Option<Awards> {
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
    if names.starts_with("the two skills of your ") {
        // One pick (e.g. a clan) determines two skills. A replacement
        // concerns one of the two results for the very same option.
        let mut pairs = std::collections::BTreeMap::<_, Vec<_>>::new();
        let mut producer = None;
        for (i, p) in evidence.grants.located().filter(|(_, p)| {
            matches!(p.subject, Subject::Skill { .. }) && p.selection == Named && ordinary(p)
        }) {
            if producer
                .replace(p.producer?)
                .is_some_and(|previous| Some(previous) != p.producer)
            {
                return None;
            }
            pairs.entry(p.option?).or_default().push(i);
        }
        let two_awards = |v: &Vec<Location>| {
            let [a, b] = v.as_slice() else { return false };
            let first = &evidence.grants[*a];
            let second = &evidence.grants[*b];
            first.subject != second.subject && first.field != second.field
        };
        if pairs.is_empty() || !pairs.values().all(two_awards) {
            return None;
        }
        return Some(Awards {
            indices: pairs.into_values().flatten().collect(),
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
                && !evidence
                    .diagnostics
                    .iter()
                    .any(|d| d.field.starts_with("/system/rules/")) =>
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

pub(super) fn automatic(prefix: &str, rest: &str, key: &str, evidence: &mut SourceDecisions) {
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
    let separate_feat = tail
        .strip_prefix("If you're trained in ")
        .and_then(|s| s.split_once(", you also gain the @UUID["))
        .is_some_and(|(skill, link)| {
            named_skill(skill).is_some()
                && link.starts_with("Compendium.pf2e.feats-srd.Item.")
                && link.ends_with("] skill feat.")
        });
    // The fallback can be followed by another benefit in the paragraph.
    // Require an independent action, check, language or further training.
    let separate_benefit = [
        "You also get ",
        "You're also trained in ",
        "You know ",
        "You can sustain ",
        "You can ignore ",
        "When you ",
        "The first time ",
    ]
    .iter()
    .any(|prefix| tail.starts_with(prefix))
        || tail.starts_with("As ") && tail.contains(", you also ");
    if span(rest, tail).is_none() && !separate_feat && !separate_benefit {
        return;
    }
    let resolved = match target {
        "one of these skills" | "one of those skills" => {
            before.and_then(|names| pair(evidence, names, previous))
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
            let Some(name) = (if name == "this skill" {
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
        if !subjects.contains(&p.subject) {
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
