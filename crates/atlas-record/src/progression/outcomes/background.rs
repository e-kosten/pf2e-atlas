//! Initial background training and bounded Lore alternatives.
use super::ProficiencySubject as Subject;
use super::*;
use OutcomeSelection::Open;
use ProficiencySubject::Lore;
use atlas_domain::ProficiencyDecision;

#[derive(Debug)]
pub(in crate::progression) struct Training<'a> {
    clause: &'a str,
    pub(in crate::progression) subjects: Vec<ProficiencySubject>,
    pub(in crate::progression) alternative: Option<&'a str>,
    restricted_by_history: bool,
    picks: Picks,
}

impl Training<'_> {
    pub(in crate::progression) fn is_choice(&self) -> bool {
        self.picks != Picks::Fixed
    }

    pub(in crate::progression) fn emit(&self, field: String, key: String, grants: &mut Decisions) {
        let rows = self.subjects.iter().enumerate().map(|(i, subject)| {
            let mut row =
                ProficiencyOutcome::fixed(field.clone(), subject.clone(), ProficiencyRank::Trained);
            row.written = Some(self.clause.into());
            if self.restricted_by_history {
                row.restrictions
                    .push("Choose a Lore skill that fits your history.".into());
            }
            if matches!(subject, Subject::SkillGroup { .. }) {
                row.selection = Open;
                row.decision = self.picks.locator(i as u8 + 1);
            } else if self.is_choice() {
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
        grants.declare(key, self.picks, rows);
    }
}

fn unqualified(name: &str) -> &str {
    let name = name.strip_prefix("the ").unwrap_or(name);
    name.strip_suffix(" skill")
        .or_else(|| name.strip_suffix(" skills"))
        .unwrap_or(name)
}

pub(in crate::progression) fn subject(name: &str) -> Option<ProficiencySubject> {
    clauses::subject(unqualified(name))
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

#[cfg(test)]
#[test]
fn open_lore_requires_a_complete_slot() {
    assert_eq!(open_lore("a lore skill of your choice"), Some(Picks::One));
    assert_eq!(
        open_lore("two Lore skills of your choice"),
        Some(Picks::DistinctPair)
    );
    assert!(open_lore("a lore skill of your choice while in town").is_none());
    assert!(open_lore("a lore skill of your choice or Diplomacy").is_none());
}

fn open_lore(s: &str) -> Option<Picks> {
    if s.eq_ignore_ascii_case("two Lore skills of your choice") {
        return Some(Picks::DistinctPair);
    }
    [
        "a Lore skill of your choice",
        "one Lore skill of your choice",
        "any one Lore skill of your choice",
    ]
    .iter()
    .any(|phrase| s.eq_ignore_ascii_case(phrase))
    .then_some(Picks::One)
}

pub(in crate::progression) fn parse<'a>(clause: &'a str, body: &'a str) -> Option<Training<'a>> {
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
        let (subjects, picks) = if let Some(picks) = open_lore(body) {
            let lore = Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore,
            };
            let count = if picks == Picks::DistinctPair { 2 } else { 1 };
            (vec![lore; count], picks)
        } else {
            (vec![subject(body)?], Picks::Fixed)
        };
        return Some(Training {
            clause,
            restricted_by_history,
            subjects,
            picks,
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
            picks: Picks::One,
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
        picks: Picks::One,
        clause,
        subjects,
        restricted_by_history,
        alternative: None,
    })
}

// An unrelated second predicate cannot qualify the original award.
// A reference to that rank or training is a reason to keep the entire
// phrase opaque, even if the training prefix would parse in isolation.
pub(in crate::progression) fn parts(body: &str) -> impl Iterator<Item = &str> {
    let body = match body.split_once(" and you ") {
        Some((head, coaward)) if clauses::independent_tail(&format!("You {coaward}.")) => {
            head.trim_end_matches(',')
        }
        Some(_) => "",
        None => body,
    };
    // A disjunction between bundles cannot be split into separate choices.
    let bundled = body.matches(" and ").count() > 1 && body.contains(" or ");
    body.split(" and ")
        .flat_map(|s| {
            // A final open pick may be the last training item before
            // another predicate. Never split a finite list on its commas.
            let pair = s
                .split_once(", ")
                .filter(|(first, tail)| subject(first).is_some() && open_lore(tail).is_some());
            std::iter::once(pair.map_or(s, |(head, _)| head)).chain(pair.map(|(_, tail)| tail))
        })
        .filter(move |_| !bundled)
        .flat_map(|s| s.split(" as well as "))
        .flat_map(|s| s.split(", plus "))
        .map(|s| s.trim_end_matches(','))
        .map(|s| s.strip_prefix("you're trained in ").unwrap_or(s))
}

/// A training clause can share the subject of a preceding feat award.
pub(in crate::progression) fn training_body(text: &str) -> Option<&str> {
    if let Some(body) = [
        "You're trained in ",
        "You're also trained in ",
        "You are trained in ",
        "You are also trained in ",
        "You become trained in ",
        "You also become trained in ",
        "You gain the trained proficiency rank in ",
        "You gain the trained proficiency in ",
    ]
    .into_iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    {
        return Some(body);
    }
    if let Some((linked, award)) = text
        .strip_prefix("You ")?
        .split_once(" and become trained in ")
        && linked.ends_with(']')
        && linked.contains("@UUID[")
        && !linked.contains([',', ';'])
        && !linked
            .split_whitespace()
            .any(|w| matches!(w, "if" | "while" | "until" | "only" | "when" | "unless"))
    {
        return Some(award);
    }
    let (_, tail) = text
        .strip_prefix("You gain the @UUID[")?
        .split_once("] skill feat")?;
    tail.strip_prefix(" and are trained in ")
        .or_else(|| tail.strip_prefix(", are trained in "))
}
