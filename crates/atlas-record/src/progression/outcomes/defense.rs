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
use reviewed::evidence::{Armor, Review, Rule};

#[cfg(test)]
mod tests;

fn class_rank(category: ClassProficiency, rank: ProficiencyRank, class: Option<&str>) -> Condition {
    Condition::ClassFeatureRank {
        class: class.map(str::to_owned),
        subject: subject(category),
        rank,
    }
}

fn propagation(
    target: ClassProficiency,
    rank: ProficiencyRank,
    unarmored_expert_level: u8,
) -> Condition {
    let mut triggers = [Light, Medium, Heavy]
        .into_iter()
        .filter(|&category| category != target)
        .map(|category| class_rank(category, rank, None))
        .collect::<Vec<_>>();
    if rank == Expert {
        triggers.push(Condition::All(vec![
            class_rank(Unarmored, Expert, None),
            Condition::Grant(GrantExpression::Level {
                comparison: GrantComparison::AtLeast,
                level: unarmored_expert_level,
            }),
        ]));
    }
    Condition::Any(triggers)
}

/// A single summary can describe all upgrades only when each category follows
/// the same class features. Reuse the activation builder to check the whole
/// schedule, including the alternative level gate for unarmored expertise.
pub fn armor_training_level(grant: &atlas_domain::ProficiencyGrant) -> Option<u8> {
    let [choice] = grant.alternatives.as_slice() else {
        return None;
    };
    let (groups, remainder) = choice.effects.as_chunks::<4>();
    if choice.picks != 0 || !remainder.is_empty() {
        return None;
    }
    let Condition::Any(conditions) = groups.first()?[1].effect.activation.as_ref()? else {
        return None;
    };
    let level = conditions.iter().find_map(|c| {
        let Condition::All(guards) = c else {
            return None;
        };
        guards.iter().find_map(|g| match g {
            Condition::Grant(GrantExpression::Level { level, .. }) => Some(*level),
            _ => None,
        })
    })?;
    for group in groups {
        let first = &group[0].effect;
        let ProficiencySubject::ClassCategory {
            category: target @ (Light | Medium | Heavy),
        } = first.subject
        else {
            return None;
        };
        for (stage, rank) in group.iter().zip([Trained, Expert, Master, Legendary]) {
            let p = &stage.effect;
            if p.subject != first.subject
                || p.rank != rank
                || p.eligibility != first.eligibility
                || p.level.is_some()
                || p.availability.is_some()
                || !p.restrictions.is_empty()
                || p.activation != (rank != Trained).then(|| propagation(target, rank, level))
            {
                return None;
            }
        }
    }
    Some(level)
}

/// A reviewed schedule owns only the category paths that it supplies. Do
/// not also report the corresponding automation as an unsupported effect.
pub(super) fn reserved(context: &Context<'_>, path: &str) -> bool {
    let category = match path {
        "system.proficiencies.defenses.light.rank" => Light,
        "system.proficiencies.defenses.medium.rank" => Medium,
        "system.proficiencies.defenses.heavy.rank" => Heavy,
        _ => return false,
    };
    matches!(context.review().map(|r| &r.rule),
        Some(Rule::ArmorTraining { base, additional, .. })
            if base.iter().chain(additional).any(|target|
                matches!(target, Armor::Category(c) if *c == category)))
}

/// Keep the qualifying armor at acquisition separate from later class features.
/// Specific suits are linked details of this award, never category-wide ranks.
pub(super) fn training(
    review: &'static Review,
    grants: &mut Decisions,
    supported: impl Fn(&'static atlas_domain::RecordKey) -> bool,
) -> bool {
    let Rule::ArmorTraining {
        base,
        additional,
        requires,
        unarmored_expert_level,
    } = &review.rule
    else {
        return false;
    };
    let prior = Condition::All(
        requires
            .iter()
            .map(|&category| Condition::PriorRank {
                subject: subject(category),
                rank: ProficiencyState::Ranked(Trained),
                comparison: GrantComparison::AtLeast,
            })
            .collect(),
    );
    let mut rows = Vec::new();
    let mut equipment = Vec::new();
    let mut verified = true;
    let field = super::super::access::description();
    for (targets, eligibility) in [(base, None), (additional, Some(prior))] {
        for armor in targets {
            match armor {
                Armor::Piece { record, .. } => {
                    if supported(record) {
                        equipment.push(atlas_domain::ProficiencyEquipment {
                            record: record.clone(),
                            eligibility: eligibility.clone(),
                        });
                    } else {
                        verified = false;
                    }
                }
                Armor::Category(category) => {
                    for rank in [Trained, Expert, Master, Legendary] {
                        let mut row =
                            ProficiencyOutcome::fixed(field.into(), subject(*category), rank);
                        row.written = Some(review.clause.clone());
                        row.eligibility.clone_from(&eligibility);
                        if rank != Trained || eligibility.is_some() {
                            row.selection = OutcomeSelection::Automatic;
                        }
                        if rank != Trained {
                            row.activation =
                                Some(propagation(*category, rank, *unarmored_expert_level));
                        }
                        rows.push(row);
                    }
                }
            }
        }
    }
    grants.with_equipment(format!("{field}:armor"), Picks::Fixed, rows, equipment);
    verified
}

// The automation either copies the rank or schedules its upper bound.
// Only the written clause identifies the class-feature trigger.
fn follow_medium(class: Option<&str>) -> String {
    let qualifier = class.map_or_else(String::new, |name| format!("{name} "));
    format!(
        "You are trained in heavy armor. Whenever you gain a {qualifier}class feature that grants you expert or greater proficiency in medium armor, you also gain that proficiency in heavy armor."
    )
}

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
                    follow_medium(None),
                )
            }
            (JSONValue::String(v), SourcePresence::Missing)
                if v == "@actor.system.proficiencies.defenses.light.rank" =>
            {
                if target == Medium
                    && reviewed::sentence(text, FOLLOW_LIGHT).is_some()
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
                (&[Medium], &[Expert, Master], follow_medium(Some(owner)))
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
    reviewed::sentence(text, &clause)?;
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
                    Trigger::Feature(class) => class_rank(base, rank, class),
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
