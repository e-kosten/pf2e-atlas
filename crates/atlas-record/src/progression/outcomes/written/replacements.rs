//! Bind prior-rank and simultaneous training replacements to the specific awards they affect.
use super::*;
use OutcomeSelection::Fixed;
use ReplacementScope::{Affected, Whole};
use grants::Location;
use ordinary::training_body as training;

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
        selected_skill(),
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

// The correction is restricted to an otherwise ordinary, verified prompt.
// A repaired option takes the normal path and fails the stale-evidence audit.
impl Context<'_> {
    pub(in crate::progression::outcomes) fn corrected_options(
        &self,
        field: &str,
        producer: usize,
        prompt: &ChoiceSetRule,
        entries: &[Entry],
    ) -> Option<Vec<ProficiencyOutcome>> {
        let review = self.review()?;
        let reviewed::evidence::Rule::MiskeyedOption {
            flag,
            field: misplaced,
            skill,
        } = &review.rule
        else {
            return None;
        };
        let text = self.description()?;
        if prompt.flag.as_value() != Some(flag)
            || !class_choices::pending_choice(prompt)
            || text.matches(&review.clause).count() != 1
            || reviewed::sentence(text, &review.clause).is_none()
        {
            return None;
        }
        let (award, _) = review.clause.split_once("; ")?;
        let expected = ordinary::parse(&review.clause, training(award)?)?.subjects;

        if entries.len() != expected.len() {
            return None;
        }
        entries
            .iter()
            .zip(expected)
            .enumerate()
            .map(|(i, (entry, subject))| {
                let Subject::Skill { name } = &subject else {
                    return None;
                };
                let slug = match (&entry.value, entry.additional_fields.fields()) {
                    (SourcePresence::Missing, [(key, SourceValue::String(slug))])
                        if skill == name && key == misplaced =>
                    {
                        slug
                    }
                    (SourcePresence::Value(Value::String(slug)), []) => slug,
                    _ => return None,
                };
                if *slug != name.to_ascii_lowercase()
                    || entry.label.as_value()? != &format!("PF2E.Skill.{name}")
                    || !matches!(entry.predicate, SourcePresence::Missing)
                {
                    return None;
                }
                let mut row = ProficiencyOutcome::fixed(field.into(), subject, Trained);
                self.bind(&mut row, producer, i, prompt, entry)?;
                row.written = Some(review.clause.clone());
                Some(row)
            })
            .collect()
    }
}

enum Trigger<'a> {
    One(&'a str),
    All { both: bool },
    Each,
}

struct Substitution<'a> {
    clause: &'a str,
    names: &'a str,
    trigger: Trigger<'a>,
    target: Subject,
}

fn prior_target(text: &str) -> Option<&str> {
    let text = text
        .strip_prefix("you were ")
        .or_else(|| text.strip_prefix("you are "))
        .or_else(|| text.strip_prefix("you're "))
        .unwrap_or(text);
    let target = text.strip_prefix("already trained")?;
    if target.is_empty() {
        return Some("it");
    }
    let target = target.strip_prefix(" in ")?;
    Some(
        target
            .strip_suffix(" (from your background or class, for example)")
            .or_else(|| target.strip_suffix(" from another source"))
            .unwrap_or(target),
    )
}

fn replacement_target(name: &str) -> Option<Subject> {
    match name {
        "another skill"
        | "another skill of your choice"
        | "a skill of your choice"
        | "the skill of your choice"
        | "a different skill of your choice"
        | "another skill of your choosing" => Some(selected_skill()),
        "a new Lore skill of your choice"
        | "another Lore skill of your choice"
        | "another Lore skill" => Some(Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        }),
        _ => None,
    }
}

fn independent_coaward(tail: &str) -> bool {
    let tail = tail.strip_prefix(',').unwrap_or(tail);
    let Some(other) = tail.strip_prefix(" and ") else {
        return false;
    };
    let action = other.strip_prefix("you ").unwrap_or(other);
    matches!(
        action.split_whitespace().next(),
        Some("gain" | "learn" | "can")
    ) && independent_tail(&format!("You {action}."))
}

// Preserve each original subject until the guard is attached. A parenthesis
// can put the substitute first without changing which rank is tested.
fn substitution(rest: &str) -> Option<Substitution<'_>> {
    let (first, next) = sentence(rest)?;
    if let Some((base, alternative)) = first.split_once(" (or ") {
        let (alternative, coaward) = alternative.split_once(')')?;
        if !coaward.is_empty() && !independent_coaward(coaward) {
            return None;
        }
        let (other, guard) = alternative.split_once(" if ")?;
        return Some(Substitution {
            clause: span(rest, next)?,
            names: training(base)?,
            trigger: Trigger::One(prior_target(guard)?),
            target: replacement_target(other.trim_end_matches(','))?,
        });
    }
    let inline = ["; if ", "; for ", ", if "]
        .into_iter()
        .find_map(|marker| first.find(marker).map(|i| (&first[..i], &first[i + 2..])));
    let (award, condition, tail) = if let Some((award, condition)) = inline {
        (award, condition, next)
    } else {
        let (condition, tail) = sentence(next)?;
        (first, condition, tail)
    };
    let (guard, other) = condition.split_once(", you ")?;
    let other = other
        .strip_prefix("instead ")
        .unwrap_or(other)
        .strip_prefix("become trained in ")?;
    let other = other.strip_suffix(" instead").unwrap_or(other);
    let target = if other == "an additional skill of your choice"
        && award.ends_with(" and another skill of your choice")
    {
        selected_skill()
    } else {
        replacement_target(other)?
    };
    let trigger = if let Some(guard) = guard
        .strip_prefix("if ")
        .or_else(|| guard.strip_prefix("If "))
    {
        match prior_target(guard)? {
            "both of these skills" | "both skills" => Trigger::All { both: true },
            "these" => Trigger::All { both: false },
            name => Trigger::One(name),
        }
    } else {
        let each = guard
            .strip_prefix("for ")
            .or_else(|| guard.strip_prefix("For "))?;
        let which = each
            .strip_prefix("each ")
            .or_else(|| each.strip_prefix("either "))?;
        if which != "of these skills in which you were already trained"
            || target != selected_skill()
        {
            return None;
        }
        Trigger::Each
    };
    let names = training(award).or_else(|| {
        award
            .strip_prefix("Pick ")?
            .strip_suffix("; you become trained in this skill")
    })?;
    Some(Substitution {
        clause: span(rest, tail)?,
        names,
        trigger,
        target,
    })
}

fn plain_training(
    evidence: &SourceDecisions,
    s: &Subject,
    clause: &str,
) -> Option<(Vec<Location>, Vec<ProficiencyOutcome>)> {
    if let Some(i) = fixed(evidence, s) {
        Some((vec![i], Vec::new()))
    } else if evidence.grants.iter().any(|r| r.subject == *s) {
        None
    } else {
        Some((Vec::new(), vec![grant(clause, s.clone(), Trained)]))
    }
}

fn choice_indices(evidence: &SourceDecisions, subjects: &[Subject]) -> Option<Vec<Location>> {
    let present = evidence
        .grants
        .located()
        .filter(|(_, p)| subjects.contains(&p.subject))
        .collect::<Vec<_>>();
    if present.is_empty() {
        return Some(Vec::new());
    }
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
    Some(present.into_iter().map(|(i, _)| i).collect())
}

fn trained_in(s: &Subject) -> OutcomeCondition {
    prior(s, GrantComparison::AtLeast, Ranked(Trained))
}

// With two simultaneous awards each skill has its own substitute. A prior
// rank in an unselected option cannot trigger either replacement.
fn each_skill(
    context: &Context<'_>,
    evidence: &mut SourceDecisions,
    names: &str,
    key: &str,
    clause: &str,
) -> Option<()> {
    let (a, b) = names.split_once(" and ")?;
    let first = named_skill(a)?;
    let second = named_skill(b);
    let choice = b
        .strip_prefix("your choice of ")
        .and_then(super::direct::named_list);
    if second.as_ref() == Some(&first) || choice.as_ref().is_some_and(|v| v.contains(&first)) {
        return None;
    }
    if second.is_none()
        && choice.is_none()
        && !b
            .strip_prefix("your ")
            .is_some_and(|s| s.ends_with("'s associated skill") && !s.contains(" or "))
    {
        return None;
    }
    let fixed_subjects = std::iter::once(first).chain(second).collect::<Vec<_>>();
    let restrict = |other: &mut ProficiencyOutcome| {
        other.members.retain(|m| {
            !fixed_subjects
                .iter()
                .any(|s| matches!(s,Subject::Skill{name} if *name==m.name))
        });
    };
    for (position, s) in fixed_subjects.iter().enumerate() {
        if context.disputed_target(evidence, false, |x| x == s) {
            continue;
        }
        let Some((indices, additions)) = plain_training(evidence, s, clause) else {
            continue;
        };
        let part = format!("{key}:award:{position}");
        if !evidence
            .grants
            .join(&part, &indices, Picks::Fixed, |mut rows| {
                rows.extend(additions);
                rows
            })
        {
            continue;
        }
        let Subject::Skill { name } = s else {
            return None;
        };
        let (change, mut other) = replacement(
            clause,
            Trained,
            vec![s.clone()],
            Whole,
            format!("you’re already trained in {name}"),
            selected_skill(),
        );
        other.availability = Some(trained_in(s));
        restrict(&mut other);
        evidence
            .grants
            .substitute(&part, Picks::One, change, vec![other]);
    }
    if let Some(subjects) = choice {
        let indices = choice_indices(evidence, &subjects)?;
        let guards = indices
            .iter()
            .map(|&i| {
                let p = &evidence.grants[i];
                let producer = p.producer?;
                let option = p.option?;
                let RuleSource::ChoiceSet(prompt) = context.rules.get(producer)?.as_ref()? else {
                    return None;
                };
                let Choices::Array(entries) = prompt.choices.as_value()? else {
                    return None;
                };
                let Value::String(value) = entries.get(option)?.value.as_value()? else {
                    return None;
                };
                if named_skill(value)? != p.subject {
                    return None;
                }
                let selected = GrantExpression::Choice {
                    producer,
                    option,
                    value: value.clone(),
                    label_token: None,
                    label: None,
                    parent: None,
                };
                Some((
                    p.subject.clone(),
                    OutcomeCondition::All(vec![
                        OutcomeCondition::Grant(selected),
                        trained_in(&p.subject),
                    ]),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        if guards.len() != subjects.len()
            || !evidence
                .grants
                .join(key, &indices, Picks::One, std::convert::identity)
        {
            return None;
        }
        let (change, mut other) = replacement(
            clause,
            Trained,
            subjects,
            Whole,
            "you’re already trained in the skill you chose".into(),
            selected_skill(),
        );
        // All alternatives outside the prompt share one guard. An unchosen
        // option is also a valid substitute, but cannot replace itself.
        let eligible = |except: Option<&Subject>| {
            OutcomeCondition::Any(
                guards
                    .iter()
                    .filter(|(s, _)| Some(s) != except)
                    .map(|(_, g)| g.clone())
                    .collect(),
            )
        };
        other.availability = Some(eligible(None));
        restrict(&mut other);
        let mut rows = Vec::new();
        for (s, _) in &guards {
            let Subject::Skill { name } = s else {
                return None;
            };
            let mut row = other.clone();
            row.members = members().filter(|m| &m.name == name).collect();
            row.availability = Some(eligible(Some(s)));
            rows.push(row);
        }
        if !other.members.is_empty() {
            rows.insert(0, other);
        }
        evidence.grants.substitute(key, Picks::One, change, rows);
    }
    Some(())
}

pub(super) fn prior_training(
    context: &Context<'_>,
    rest: &str,
    key: &str,
    evidence: &mut SourceDecisions,
) -> Option<()> {
    let Substitution {
        clause,
        names,
        trigger,
        target,
    } = substitution(rest)?;
    let mut bonus = None;
    let (subjects, picks, reference, indices, additions) = match trigger {
        Trigger::Each => return each_skill(context, evidence, names, key, clause),
        Trigger::All { both } => {
            let list = names.strip_prefix("your choice of ").unwrap_or(names);
            let subjects = ordinary::parse(clause, list)?.subjects;
            if subjects.len() < 2
                || (both && subjects.len() != 2)
                || context.disputed_target(evidence, true, |s| subjects.contains(s))
            {
                return None;
            }
            let indices = choice_indices(evidence, &subjects)?;
            let mut additions = Vec::new();
            if indices.is_empty() {
                for (i, s) in subjects.iter().enumerate() {
                    let mut p = grant(clause, s.clone(), Trained);
                    p.selection = Named;
                    p.option = Some(i);
                    additions.push(p);
                }
            }
            let prefix = if both { "both " } else { "" };
            let reference = format!(
                "{prefix}{}",
                list.replace(", or ", ", and ").replace(" or ", " and ")
            );
            (subjects, Picks::One, reference, indices, additions)
        }
        Trigger::One(original) => {
            let original = if matches!(original, "it" | "this skill" | "that skill") {
                names
            } else {
                original
            };
            let s = ordinary::subject(original)?;

            let sibling_lore = names
                .strip_prefix(original)
                .and_then(|tail| tail.strip_prefix(" and "))
                .and_then(subject)
                .filter(|s| matches!(s, Subject::Lore { .. }));
            let sibling = names.strip_prefix(original);
            if sibling == Some(" and another skill of your choice")
                && matches!(s, Subject::Skill { .. })
                && !evidence
                    .grants
                    .iter()
                    .any(|p| p.subject == selected_skill())
            {
                let mut row = grant(clause, selected_skill(), Trained);
                row.selection = Open;
                row.members
                    .retain(|m| !matches!(&s,Subject::Skill{name} if *name==m.name));
                bonus = Some(row);
            }
            let simultaneous = bonus.is_some()
                || sibling.is_some_and(independent_coaward)
                || names.rsplit_once(" and ").is_some_and(|(other, last)| {
                    last == original
                        && other.trim_end_matches(',').ends_with("class DC")
                        && !other.contains(" or ")
                });
            if !simultaneous
                && sibling_lore.is_none()
                && ordinary::subject(names).as_ref() != Some(&s)
            {
                return None;
            }
            if context.disputed_target(evidence, false, |x| *x == s) {
                return None;
            }
            let (indices, additions) = plain_training(evidence, &s, clause)?;
            if let Some(lore) = sibling_lore
                && !evidence.grants.iter().any(|p| p.subject == lore)
                && !context.disputed_target(evidence, false, |x| *x == lore)
            {
                evidence.grants.fixed(grant(clause, lore, Trained));
            }
            (
                vec![s],
                Picks::Fixed,
                original.to_owned(),
                indices,
                additions,
            )
        }
    };
    if target != selected_skill() && subjects.iter().any(|s| !matches!(s, Subject::Lore { .. })) {
        return None;
    }
    if evidence.grants.join(key, &indices, picks, |mut rows| {
        rows.extend(additions);
        rows
    }) {
        substitute_prior(evidence, key, clause, subjects, &reference, target);
        if let Some(other) = bonus {
            evidence
                .grants
                .declare(format!("{key}:additional"), Picks::One, [other]);
        }
    }
    Some(())
}
pub(super) fn substitute_prior(
    evidence: &mut SourceDecisions,
    key: &str,
    clause: &str,
    subjects: Vec<Subject>,
    reference: &str,
    target: Subject,
) {
    let mut guards = subjects.iter().map(trained_in).collect::<Vec<_>>();
    let (change, mut other) = replacement(
        clause,
        Trained,
        subjects,
        Whole,
        format!("you’re already trained in {reference}"),
        target,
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

#[cfg(test)]
mod tests;
