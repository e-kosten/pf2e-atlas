//! Background training is often split between initial slots, a prompt and
//! prose. A single printed list is one selection, even if automation lists
//! some of its members as fixed slots.
use super::*;

use crate::progression::{
    access::description,
    outcomes::{
        SourceDecisions,
        background::{mixed, parse, parts, subject, training_body},
        clauses, lore,
    },
    parse::proficiency_subject,
};
use ProficiencySubject::{Lore, Skill};

/// An explicit slot is independent evidence for training. An unknown
/// continuation alone does not negate it, but a continuation qualifying
/// that training must keep the corresponding slot out of permanent proof.
fn qualifies_training(after: &str) -> bool {
    let first = clauses::sentence(after)
        .map_or(after, |(text, _)| text)
        .to_ascii_lowercase();
    clauses::qualifies_previous(&first)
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
            let (sentence, after) = clauses::sentence(remaining)?;
            let body = training_body(sentence)?;
            let clause = &remaining[..=sentence.len()];
            remaining = after;
            Some((clause, body, after))
        })
    })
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
    let text = crate::progression::access::description_text(record).unwrap_or_default();
    let reviewed = lore::binding(record);
    let alternative = reviewed.and_then(|b| b.alternative.as_ref());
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
        let claim = if let Some(a) = alternative.filter(|a| {
            a.clause == clause && body.contains(&a.name) && body.contains(&a.restriction)
        }) {
            mixed(clause, &a.name, &a.restriction)
        } else {
            parse(clause, body)
        };
        if let Some(claim) = claim {
            if clauses::independent_tail(after) {
                parsed.push(claim);
            } else if claim.is_choice() || qualifies_training(after) {
                limited.extend(claim.subjects);
            }
        }
    }
    let mut slots = Vec::new();
    for (index, name) in lore_slots.iter().enumerate() {
        let field = format!("/system/trainedSkills/lore/{index}");
        let Some(subject @ Lore { .. }) = subject(name) else {
            conflict(&mut result, &field);
            continue;
        };
        // A typed slot can mirror an inherited award or a named alternative.
        // Require independent training before using such a slot as fixed proof.
        if !parsed.iter().any(|p| p.subjects.contains(&subject)) {
            if alternative.is_some_and(|a| a.name == *name) {
                conflict(&mut result, &field);
                continue;
            }
            let inherited = reviewed.and_then(|b| b.inherit.as_ref());
            if inherited.is_some_and(|b| b.topics.contains(name))
                || (text.contains("Additional Lore")
                    && !inherited.is_some_and(|b| {
                        text.matches("Additional Lore").count() == 1
                            && text.contains(&b.clause)
                            && b.topics.iter().any(|topic| lore_slots.contains(topic))
                    }))
            {
                continue;
            }
        }
        let mut row = ProficiencyOutcome::fixed(field, subject, ProficiencyRank::Trained);
        let mut relevant = statements
            .iter()
            .filter(|(_, s, after)| clauses::independent_tail(after) && s.contains(" Lore"))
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
        let is_lore = !matches!(claim.subjects[0], Skill { .. });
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
                    && ((!clauses::independent_tail(after) && s.contains("either "))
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
