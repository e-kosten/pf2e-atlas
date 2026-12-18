//! Source boundaries used by background slots, Lore and qualification.
use super::ProficiencySubject as Subject;
use super::*;
use crate::progression::parse;

pub(super) fn subject(name: &str) -> Option<Subject> {
    match parse::proficiency_subject(name)? {
        s @ (Subject::Skill { .. } | Subject::Lore { .. }) => Some(s),
        _ => None,
    }
}
/// Split once at a sentence boundary. Leave the remainder intact so
/// two-sentence branches and the checked evidence use the same text.
pub(in crate::progression) fn sentence(rest: &str) -> Option<(&str, &str)> {
    if let Some((body, tail)) = rest.split_once(". ") {
        return Some((body, tail));
    }
    rest.strip_suffix('.').map(|body| (body, ""))
}

/// A second sentence can limit the preceding grant. Admit only a fresh
/// award, action or check with its own object, scoped to this paragraph.
pub(in crate::progression) fn independent_tail(tail: &str) -> bool {
    let tail = tail.split("</p>").next().unwrap_or_default().trim();
    if tail.is_empty() {
        return true;
    }
    let Some((body, _)) = sentence(tail) else {
        return false;
    };
    let text = body.to_ascii_lowercase();
    let text = text
        .strip_prefix("in addition, ")
        .or_else(|| text.strip_prefix("additionally, "))
        .or_else(|| text.strip_prefix("finally, "))
        .unwrap_or(&text);

    // A subsequent statement with its own subject can coexist with the
    // award. References to the award, time limits and elliptical fragments
    // cannot establish an unconditional grant.
    // A limit on the use of a separately granted feat or bonus belongs
    // to that award. Do not apply it to the preceding training.
    let main = text.split_once(", you ").map_or(text, |(_, verb)| verb);
    let object = main
        .strip_prefix("you ")
        .unwrap_or(main)
        .strip_prefix("gain ");
    if object
        .is_some_and(|s| (s.contains(" feat") || s.contains(" bonus")) && !qualifies_previous(s))
    {
        return true;
    }
    // A separate rule about feats or equipment has its own subject.
    if text.starts_with("this feat counts as ")
        || text
            .split_once(" feats ")
            .is_some_and(|(quantifier, rest)| {
                !quantifier.contains(' ')
                    && !rest.contains("skill")
                    && !rest.contains("rank")
                    && !rest.contains("proficiency")
            })
    {
        return true;
    }
    if qualifies_previous(text)
        || [
            "it ", "this ", "that ", "only ", "until ", "while ", "for ", "during ",
        ]
        .iter()
        .any(|start| text.starts_with(start))
        || [
            "these ranks",
            "that rank",
            "that training",
            "that proficiency",
            "that expertise",
            "these proficiencies",
            "you lose ",
            "you retain ",
            "your proficiency returns",
            "use it only",
            "you must be",
            "you cease ",
            "this applies",
        ]
        .iter()
        .any(|term| text.contains(term))
    {
        return false;
    }
    if let Some((threshold, change)) = text
        .strip_prefix("at ")
        .and_then(|s| s.split_once(" level"))
    {
        return threshold
            .trim_end_matches(char::is_alphabetic)
            .parse::<u8>()
            .is_ok()
            && (change
                .trim_start_matches(',')
                .trim_start()
                .starts_with("you ")
                || change.starts_with(", if you gain "));
    }
    if text.contains("proficiency")
        && !text.contains("proficiency bonus")
        && !text.contains(" in any weapon increases ")
    {
        return false;
    }
    let independent = |clause: &str| {
        let Some(action) = clause.strip_prefix("you ") else {
            return false;
        };
        let action = action.strip_prefix("also ").unwrap_or(action);
        !action.starts_with("can use it ")
            && !action.starts_with("can use that ")
            && !action.starts_with("are only ")
            && !action.starts_with("are instead ")
            && !action.starts_with("instead ")
            && action.split_whitespace().count() >= 2
    };
    let check_result = text.split_once(", ").is_some_and(|(condition, result)| {
        condition.starts_with("if you ")
            && (condition.contains(" check") || condition.contains(" roll "))
            && !result.starts_with("you become ")
            && !result.contains("trained")
            && !result.contains("until ")
    });
    check_result
        || independent(text)
        || text.starts_with("you're ")
        || text.starts_with("choose ")
        || text.starts_with("select ")
        || text.starts_with("when ") && text.contains(", your ") && text.contains(" bonus")
        || text
            .split_once(", ")
            .is_some_and(|(_, clause)| independent(clause))
        || text.contains(" gains the ") && text.contains(" trait")
        || text.contains(" grants you a ") && text.contains(" bonus")
}

/// With a separate rank witness, require evidence that the next sentence
/// actually refers back to the award before rejecting that witness.
pub(in crate::progression) fn qualifies_previous(text: &str) -> bool {
    [
        "this proficiency",
        "this training",
        "this benefit",
        "this skill",
        "this expertise",
        "this rank",
        "this lasts",
        "this applies",
        "this increase",
    ]
    .iter()
    .any(|s| text.contains(s))
        || text.contains("remain trained")
        || text.contains("remain an expert")
        || text.contains("are trained for ")
        || text.contains("training ends")
        || text.contains("training lasts")
        || text.strip_prefix("you can use ").is_some_and(|tail| {
            let scope = tail.split([',', ';']).next().unwrap_or_default();
            scope.contains(" only ") || scope.contains(" until ")
        })
        || text.starts_with("you can only use ")
        || text.starts_with("it lasts ")
}
fn expert_targets(body: &str) -> Option<&str> {
    [
        "You become an expert in ",
        "You also become an expert in ",
        "You gain expert proficiency in ",
    ]
    .into_iter()
    .find_map(|p| body.strip_prefix(p))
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
                let Some(names) = expert_targets(body) else {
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
