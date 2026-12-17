//! A higher defense rank can follow a class feature or a pre-existing rank.
//! The source rule identifies the affected armor. Its text supplies the
//! breadth of the trigger, which is sometimes only partially automated.
use super::*;
use OutcomeCondition as Condition;
use ProficiencyRank::*;
use atlas_domain::{
    ClassProficiency::{self, *},
    ProficiencyState,
};
use atlas_foundry_model::generated::StringOrNumber;

const FOLLOW_MEDIUM: &str = "You are trained in heavy armor. Whenever you gain a class feature that grants you expert or greater proficiency in medium armor, you also gain that proficiency in heavy armor.";
const FOLLOW_LIGHT: &str = "When you gain light armor expertise, you also gain expert proficiency in medium armor, and when you gain light armor mastery, you also gain master proficiency in medium armor.";
const FOLLOW_ARMOR: &str = "You become trained in medium and heavy armor. Whenever you gain a class feature that grants you expert or greater proficiency in any armor (but not unarmored defense), you also gain that proficiency rank in the armor types granted to you by this feat.";
const EXISTING_EXPERT: &str = "If you have expert proficiency in any armor or unarmored defense, you also gain expert proficiency in medium and heavy armor.";

fn subject(category: ClassProficiency) -> ProficiencySubject {
    ProficiencySubject::ClassCategory { category }
}

fn expertise_predicate(group: &[Statement]) -> bool {
    let [Statement::Disjunction(or)] = group else {
        return false;
    };
    let Some(terms) = or.or.as_value() else {
        return false;
    };
    let expert_in = |key: &str| {
        terms.iter().any(|term| {
            let Statement::GreaterThanEqualTo(gt) = term else {
                return false;
            };
            gt.additional_fields.fields().is_empty()
                && matches!(
                    gt.gte.as_value(),
                    Some((name, StringOrNumber::Number(n))) if name == key && n.as_u64() == Some(2)
                )
        })
    };
    or.additional_fields.fields().is_empty()
        && terms.len() == 2
        && expert_in("defense:light:rank")
        && expert_in("defense:unarmored:rank")
}

fn has_sentence(text: &str, clause: &str) -> bool {
    text.match_indices(clause).any(|(pos, _)| {
        let before = text[..pos].trim_end();
        before.is_empty() || before.ends_with(['>', '.'])
    })
}

pub(super) fn inherited(
    context: &Context<'_>,
    field: &str,
    path: &str,
    value: &JSONValue,
    predicate: &SourcePresence<Vec<Statement>>,
) -> Option<Vec<ProficiencyOutcome>> {
    let target = match path {
        "system.proficiencies.defenses.heavy.rank" => Heavy,
        "system.proficiencies.defenses.medium.rank" => Medium,
        _ => return None,
    };
    let text = context.description()?;
    enum Trigger<'a> {
        Feature(Option<&'a str>),
        Prior,
    }
    let mut trigger = Trigger::Feature(None);
    let (bases, ranks, clause): (&[ClassProficiency], &[ProficiencyRank], String) =
        match (value, predicate) {
            (JSONValue::String(v), SourcePresence::Missing)
                if v == "@actor.system.proficiencies.defenses.medium.rank" && target == Heavy =>
            {
                (
                    &[Medium],
                    &[Trained, Expert, Master, Legendary],
                    FOLLOW_MEDIUM.into(),
                )
            }
            (JSONValue::String(v), SourcePresence::Missing)
                if v == "@actor.system.proficiencies.defenses.light.rank" =>
            {
                if target == Medium
                    && has_sentence(text, FOLLOW_LIGHT)
                    && text.contains("You're trained in your deity's divine skill and medium armor")
                {
                    (&[Light], &[Trained, Expert, Master], FOLLOW_LIGHT.into())
                } else {
                    // Initial training here has its own independent subfeature.
                    (
                        &[Light, Medium, Heavy],
                        &[Expert, Master, Legendary],
                        FOLLOW_ARMOR.into(),
                    )
                }
            }
            (JSONValue::String(v), SourcePresence::Value(terms))
                if target == Heavy
                    && v == "ternary(gte(@actor.level,19),3,ternary(gte(@actor.level,13),2,1))" =>
            {
                // The formula bounds supported ranks. The text requires a
                // corresponding class feature, not just a character level.
                let [Statement::String(flag)] = terms.as_slice() else {
                    return None;
                };
                let owner = flag.strip_prefix("class:")?;
                if owner.is_empty() || !owner.bytes().all(|c| c.is_ascii_lowercase()) {
                    return None;
                }
                trigger = Trigger::Feature(Some(owner));
                (
                    &[Medium],
                    &[Expert, Master],
                    FOLLOW_MEDIUM.replace("a class feature", &format!("a {owner} class feature")),
                )
            }
            (JSONValue::Number(n), SourcePresence::Value(terms))
                if n.as_u64() == Some(2) && expertise_predicate(terms) =>
            {
                trigger = Trigger::Prior;
                (
                    &[Light, Medium, Heavy, Unarmored],
                    &[Expert],
                    EXISTING_EXPERT.into(),
                )
            }
            _ => return None,
        };
    if !has_sentence(text, &clause) {
        return None;
    }
    let mut results = Vec::new();
    for &rank in ranks {
        let mut row = ProficiencyOutcome::fixed(field.into(), subject(target), rank);
        row.written = Some(clause.clone());
        if rank != Trained {
            // Requiring the new rank in the very same target cannot justify
            // its award. Other triggers must predate this outcome.
            let mut triggers = bases
                .iter()
                .filter(|&&base| base != target)
                .map(|&base| match trigger {
                    Trigger::Prior => Condition::PriorRank {
                        subject: subject(base),
                        rank: ProficiencyState::Ranked(rank),
                        comparison: GrantComparison::AtLeast,
                    },
                    Trigger::Feature(class) => Condition::ClassFeatureRank {
                        class: class.map(str::to_owned),
                        subject: subject(base),
                        rank,
                    },
                })
                .collect::<Vec<_>>();
            row.selection = OutcomeSelection::Automatic;
            row.activation = Some(if triggers.len() == 1 {
                triggers.pop()?
            } else {
                Condition::Any(triggers)
            });
        }
        results.push(row);
    }
    Some(results)
}
