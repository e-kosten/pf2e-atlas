//! Background training is often split between initial slots, a prompt and
//! prose. A single printed list is one selection, even if automation lists
//! some of its members as fixed slots.
use super::*;

use crate::progression::{
    access::description,
    outcomes::{Decisions, Picks, SourceDecisions, lore, written},
    parse::proficiency_subject,
};
use ProficiencySubject::{Lore, Skill};
use atlas_domain::ProficiencyDecision;

#[derive(Debug)]
struct Training<'a> {
    clause: &'a str,
    subjects: Vec<ProficiencySubject>,
    alternative: Option<&'a str>,
    restricted_by_history: bool,
}

impl Training<'_> {
    fn is_choice(&self) -> bool {
        self.subjects.len() > 1 || self.alternative.is_some()
    }

    fn emit(&self, field: String, key: String, grants: &mut Decisions) {
        let rows = self.subjects.iter().enumerate().map(|(i, subject)| {
            let mut row =
                ProficiencyOutcome::fixed(field.clone(), subject.clone(), ProficiencyRank::Trained);
            row.written = Some(self.clause.into());
            if self.restricted_by_history {
                row.restrictions
                    .push("Choose a Lore skill that fits your history.".into());
            }
            if self.is_choice() {
                row.selection = OutcomeSelection::Named;
                if let Some(restriction) = self.alternative {
                    row.decision = Some(ProficiencyDecision::LoreAlternative {
                        restriction: restriction.into(),
                    });
                } else {
                    row.option = Some(i);
                }
            }
            row
        });
        grants.declare(
            key,
            if self.is_choice() {
                Picks::One
            } else {
                Picks::Fixed
            },
            rows,
        );
    }
}

fn unqualified(name: &str) -> &str {
    let name = name.strip_prefix("the ").unwrap_or(name);
    name.strip_suffix(" skill")
        .or_else(|| name.strip_suffix(" skills"))
        .unwrap_or(name)
}

fn subject(name: &str) -> Option<ProficiencySubject> {
    match proficiency_subject(unqualified(name))? {
        s @ (Skill { .. } | Lore { .. }) => Some(s),
        _ => None,
    }
}

/// Keep the unnamed alternative as a restriction. An example inside a
/// restricted pool never becomes another concrete destination.
fn alternative(s: &str) -> Option<&str> {
    let restriction = [
        "a Lore skill associated with ",
        "another similar Lore skill associated with ",
        "the Lore skill for ",
        "a Lore skill related to ",
        "a Lore skill related either to ",
    ]
    .into_iter()
    .find_map(|p| s.strip_prefix(p))?;
    let restriction = if let Some((scope, example)) = restriction.split_once(" (such as ") {
        let Lore { .. } = subject(example.strip_suffix(')')?)? else {
            return None;
        };
        scope
    } else {
        restriction
    };
    if restriction.is_empty()
        || !restriction
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
        || restriction.split_whitespace().any(|w| {
            matches!(
                w,
                "or" | "if"
                    | "until"
                    | "while"
                    | "when"
                    | "for"
                    | "only"
                    | "unless"
                    | "during"
                    | "and"
            )
        })
    {
        return None;
    }
    Some(s)
}

fn parse<'a>(clause: &'a str, body: &'a str) -> Option<Training<'a>> {
    let printed_choice = body.starts_with("your choice of ") || body.starts_with("either ");
    let body = body.strip_prefix("your choice of ").unwrap_or(body);
    let body = body.strip_prefix("either ").unwrap_or(body);
    let list = body.strip_prefix("one of the following ");
    let mut restricted_by_history = false;
    let body = if let Some(list) = list {
        let (kind, list) = list.split_once(": ")?;
        let kind = if let Some((domain, qualifier)) = kind.split_once(", ") {
            if !matches!(qualifier, "as fits your history" | "as befits your history") {
                return None;
            }
            restricted_by_history = true;
            domain
                .strip_suffix(" associated with a profession")
                .unwrap_or(domain)
        } else {
            kind
        };
        if !kind.eq_ignore_ascii_case("lore skills") {
            return None;
        }
        list
    } else {
        body
    };
    let Some((first, last)) = body
        .rsplit_once(" or ")
        .or_else(|| body.split_once(" (or "))
    else {
        if printed_choice || list.is_some() {
            return None;
        }
        return Some(Training {
            clause,
            restricted_by_history,
            subjects: vec![subject(body)?],
            alternative: None,
        });
    };
    let first = first.trim_end_matches(',');
    let last = if body.contains(" (or ") {
        last.strip_suffix(')')?
    } else {
        last
    };
    if let Some(restriction) = alternative(last) {
        let named @ Lore { .. } = subject(first)? else {
            return None;
        };
        return Some(Training {
            clause,
            subjects: vec![named],
            restricted_by_history,
            alternative: Some(restriction),
        });
    }
    let end = subject(last)?;
    if list.is_some() && !matches!(end, Lore { .. }) {
        return None;
    }
    let mut subjects = Vec::new();
    for item in first.split(", ").chain([last]) {
        let s = subject(item).or_else(|| {
            // The noun can be shared by the entire list, as in
            // “Darklands, Desert, or Jungle Lore”.
            if !matches!(end, Lore { .. }) || first.contains(" Lore") || !first.contains(", ") {
                return None;
            }
            subject(&format!("{item} Lore"))
        })?;
        if matches!(s, Lore { .. }) != matches!(end, Lore { .. }) || subjects.contains(&s) {
            return None;
        }
        subjects.push(s);
    }
    Some(Training {
        clause,
        subjects,
        restricted_by_history,
        alternative: None,
    })
}

fn parts(body: &str) -> impl Iterator<Item = &str> {
    // A disjunction between two bundles cannot be split into separate
    // choices. A pair of independent awards has at most one conjunction.
    let bundled = body.matches(" and ").count() > 1 && body.contains(" or ");
    body.split(" and ")
        .filter(move |_| !bundled)
        .flat_map(|s| s.split(" as well as "))
        .flat_map(|s| s.split(", plus "))
        .map(|s| s.trim_end_matches(','))
        .map(|s| s.strip_prefix("you're trained in ").unwrap_or(s))
}

/// A training clause can share the subject of a preceding feat award.
fn training_body(text: &str) -> Option<&str> {
    if let Some(body) = [
        "You're trained in ",
        "You're also trained in ",
        "You are trained in ",
        "You are also trained in ",
        "You become trained in ",
    ]
    .into_iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    {
        return Some(body);
    }
    let (_, tail) = text
        .strip_prefix("You gain the @UUID[")?
        .split_once("] skill feat")?;
    tail.strip_prefix(" and are trained in ")
        .or_else(|| tail.strip_prefix(", are trained in "))
}

/// An explicit slot is independent evidence for training. An unknown
/// continuation alone does not negate it, but a continuation qualifying
/// that training must keep the corresponding slot out of permanent proof.
fn qualifies_training(after: &str) -> bool {
    let first = written::sentence(after)
        .map_or(after, |(text, _)| text)
        .to_ascii_lowercase();
    written::qualifies_previous(&first)
        || ["proficiency", "that training", "that skill", "these skills"]
            .iter()
            .any(|term| first.contains(term))
        || first.contains("only") && (first.contains("trained") || first.contains("can use"))
}

/// Accept a run of direct training declarations at the beginning of
/// a paragraph. A conditional introduction is not a simultaneous award.
fn statements(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    text.split("<p>").flat_map(|p| {
        let mut remaining = p.split("</p>").next().unwrap_or_default().trim();
        if let Some(attributes) =
            remaining.strip_prefix("Choose two attribute boosts. One must be to ")
            && let Some((_, tail)) = attributes.split_once(", and one is a free attribute boost. ")
        {
            remaining = tail;
        }
        std::iter::from_fn(move || {
            let (sentence, after) = written::sentence(remaining)?;
            let body = training_body(sentence)?;
            let clause = &remaining[..=sentence.len()];
            remaining = after;
            Some((clause, body, after))
        })
    })
}

pub(in crate::progression) fn confirms_skill_choice(
    text: &str,
    choices: &[ProficiencySubject],
) -> bool {
    statements(text)
        .filter(|(_, _, after)| written::independent_tail(after))
        .flat_map(|(clause, body, _)| parts(body).filter_map(move |s| parse(clause, s)))
        .filter(|award| {
            award.is_choice()
                && award.subjects.len() == choices.len()
                && award.subjects.iter().all(|s| choices.contains(s))
        })
        .count()
        == 1
}

fn conflict(result: &mut SourceDecisions, field: &str) {
    result.diagnostics.push(ProficiencyDiagnostic {
        field: field.to_owned(),
        reason: ProficiencyIssue::Conflict,
    });
}

pub(super) fn reconcile(
    record: &SourceBackedRecord,
    item: ItemSourceView<'_>,
    lore_slots: &[String],
    skills: Vec<ProficiencyOutcome>,
) -> SourceDecisions {
    let mut result = SourceDecisions::default();
    let text = record
        .authored_content_at(&SourceContentLocator {
            record: record.key().clone(),
            owners: vec![],
            field: description().into(),
        })
        .value()
        .unwrap_or_default();
    let linked = lore::linked_background_slot(text, lore_slots);
    let only_skill = match skills.as_slice() {
        [s] => match &s.subject {
            Skill { name } => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    };
    let statements = statements(text)
        .flat_map(|(clause, body, after)| parts(body).map(move |s| (clause, s, after)))
        .collect::<Vec<_>>();
    // A qualified sentence is still evidence about which slots are
    // disputed. Its structured mirrors must not become permanent proof.
    let (mut parsed, mut limited) = (Vec::new(), Vec::new());
    for &(clause, body, after) in &statements {
        if let Some(claim) = parse(clause, body) {
            if written::independent_tail(after) {
                parsed.push(claim);
            } else if claim.is_choice() || qualifies_training(after) {
                limited.extend(claim.subjects);
            }
        }
    }
    let mut slots = Vec::new();
    for (index, name) in lore_slots.iter().enumerate() {
        if Some(index) == linked {
            continue;
        }
        let field = format!("/system/trainedSkills/lore/{index}");
        let Some(subject @ Lore { .. }) = subject(name) else {
            conflict(&mut result, &field);
            continue;
        };
        let mut row = ProficiencyOutcome::fixed(field, subject, ProficiencyRank::Trained);
        let mut relevant = statements
            .iter()
            .filter(|(_, s, after)| written::independent_tail(after) && s.contains(" Lore"))
            .copied();
        if let Some((clause, _, _)) = relevant.next()
            && relevant.next().is_none()
            && let Some(corrected) = lore::correction(record, name, clause)
        {
            if lore_slots.len() != 1
                || !only_skill.is_some_and(|s| {
                    clause == format!("You're trained in the {s} skill and the {corrected} skill.")
                })
            {
                conflict(&mut result, &row.field);
                continue;
            }
            let Some(corrected) = proficiency_subject(corrected) else {
                conflict(&mut result, &row.field);
                continue;
            };
            row.subject = corrected;
            row.written = Some(clause.into());
        }
        slots.push(row);
    }
    slots.extend(skills);
    slots.retain(|row| {
        if limited.contains(&row.subject) {
            conflict(&mut result, &row.field);
            return false;
        }
        true
    });

    // Structured rank writes have their own verified conditions and
    // prompt ordering. Do not introduce a second unconditional choice.
    let rules = std::cell::LazyCell::new(|| class_choices::rules(item).unwrap_or_default());
    for (i, claim) in parsed.iter().enumerate() {
        let is_lore = matches!(claim.subjects[0], Lore { .. });
        let slot = slots
            .iter()
            .find(|slot| claim.subjects.contains(&slot.subject));
        if !claim.is_choice() && slot.is_some() {
            continue;
        }
        if !is_lore
            && rules.iter().enumerate().any(|(index, rule)| {
                let RuleSource::ActiveEffectLike(rule) = rule else {
                    return false;
                };
                rule.path
                    .as_value()
                    .and_then(|p| p.strip_prefix("system.skills.")?.strip_suffix(".rank"))
                    .is_some_and(|p| {
                        let overlaps = |name: &str| {
                            named_skill(name).is_some_and(|s| claim.subjects.contains(&s))
                        };
                        if !p.starts_with('{') {
                            return overlaps(p);
                        }
                        // Unknown object paths still need the checked prompt
                        // reader. A disjoint literal prompt is independent.
                        crate::progression::awards::producer(item, index, p)
                            .is_none_or(|(_, names)| names.iter().any(|name| overlaps(name)))
                    })
            })
        {
            continue;
        }
        let field = if claim.alternative.is_some()
            && let Some(row) = slot
        {
            row.field.clone()
        } else {
            description().into()
        };
        if is_lore
            && (!claim.is_choice() || claim.alternative.is_some())
            && !lore_slots.is_empty()
            && slot.is_none()
        {
            continue;
        }
        slots.retain(|slot| !claim.subjects.contains(&slot.subject));
        if parsed
            .iter()
            .filter(|p| p.subjects == claim.subjects)
            .count()
            != 1
        {
            conflict(&mut result, &field);
            continue;
        }
        let key = format!("{}:training:{i}", description());
        claim.emit(field, key, &mut result.grants);
    }
    for row in slots {
        if let Lore { name } = &row.subject {
            let unverified = statements.iter().any(|(_, s, after)| {
                (s.contains(name)
                    && ((!written::independent_tail(after) && s.contains("either "))
                        || s.contains(" or ")
                        || s.contains(" (or ")))
                    || (lore_slots.len() == 1
                        && (s.contains(" Lore skill or ")
                            || s.contains(" Lore skill, or ")
                            || s.contains(" Lore (or ")))
            });
            let wrong_subject = parsed.iter().any(|p| {
                matches!(p.subjects[0], Lore { .. })
                    && !p.is_choice()
                    && !p.subjects.contains(&row.subject)
            });
            if unverified || (wrong_subject && lore_slots.len() == 1) {
                conflict(&mut result, &row.field);
                continue;
            }
        }
        result.grants.fixed(row);
    }
    result
}
