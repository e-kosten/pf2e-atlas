//! A training opportunity has two independent witnesses. The selected member
//! supplies the actual skill and the route specifies which benefits survive.
use super::{Member, Terms};
use atlas_domain::{
    ActivationCondition as Guard, BuildChoice, GrantLifetime, GrantOption, GuardTest,
    OutcomeSelection, ProficiencyChange, ProficiencyDecision, ProficiencyOutcome, ProficiencyRank,
    ProficiencySubject,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Selection {
    Fixed,
    Alternative,
    Tradition(String),
    Junction,
    Style,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Training {
    pub family: BuildChoice,
    pub name: String,
    pub selection: Selection,
}

pub fn has_training(choice: BuildChoice) -> bool {
    use BuildChoice::*;
    matches!(
        choice,
        Order
            | Bloodline
            | Patron
            | Mystery
            | Way
            | Eidolon
            | Style
            | Gate
            | Methodology
            | Root
            | Racket
            | SpellcastingArchetype
    )
}

fn accepts_condition(choice: BuildChoice, guard: Option<&Guard>) -> bool {
    match (choice, guard) {
        (_, None) => true,
        (BuildChoice::Order, Some(Guard::Not(inner))) => matches!(inner.as_ref(),
            Guard::Test(GuardTest::Option{family:GrantOption::Feat,value,producer:None,..})
            if value.starts_with("order-explorer:")),
        (BuildChoice::Bloodline, Some(Guard::Not(inner))) => matches!(inner.as_ref(),
            Guard::Test(GuardTest::Option{family:GrantOption::Runtime,value,producer:None,..})
            if value=="parent:granter:slug:crossblooded-evolution"),
        // A style's rule is gated on the class. Swashbuckler Dedication
        // separately grants a choice of Acrobatics or the associated skill.
        (
            BuildChoice::Style,
            Some(Guard::Test(GuardTest::Option {
                family: GrantOption::Class,
                value,
                producer: None,
                ..
            })),
        ) => value == "swashbuckler",
        (
            BuildChoice::Gate,
            Some(Guard::Test(GuardTest::Option {
                family: GrantOption::Junction,
                value,
                producer: None,
                ..
            })),
        ) => value.ends_with(":skill"),
        _ => false,
    }
}

/// Resolve the checked outcome at its actual grant address. An open option,
/// such as the fallback for already having the skill, is not an association.
pub fn from_outcome(
    family: BuildChoice,
    guard: Option<&Guard>,
    effect: &ProficiencyOutcome,
) -> Option<Training> {
    let ProficiencySubject::Skill { name } = &effect.subject else {
        return None;
    };
    if !has_training(family)
        || !accepts_condition(family, guard)
        || effect.change != ProficiencyChange::GrantMinimum
        || effect.rank != ProficiencyRank::Trained
        || effect.lifetime != GrantLifetime::Permanent
        || !effect.restrictions.is_empty()
        || effect.stage.is_some()
        || effect.with_replacement.is_some()
        || effect.eligibility.is_some()
    {
        return None;
    }
    let selection = match (effect.selection, &effect.decision) {
        (
            OutcomeSelection::Named,
            Some(ProficiencyDecision::OptionLabel {
                tradition: Some(t), ..
            }),
        ) => Selection::Tradition(t.clone()),
        (OutcomeSelection::Named, None) => Selection::Alternative,
        (OutcomeSelection::Automatic, None) if family == BuildChoice::Gate => Selection::Junction,
        (OutcomeSelection::Fixed | OutcomeSelection::Automatic, None) => Selection::Fixed,
        _ => return None,
    };
    Some(Training {
        family,
        name: name.clone(),
        selection,
    })
}

/// These limited grants come from the dedication's own reviewed clause.
/// In particular the witch's tradition and the patron's listed skill can differ.
pub fn effective(
    family: BuildChoice,
    mode: Terms,
    data: &Member,
    published: &[Training],
) -> Vec<Training> {
    use BuildChoice::*;
    if !data.families.contains(&family) {
        return vec![];
    }
    match mode {
        Terms::Standard => {}
        Terms::Reduced if matches!(family, Order | Bloodline | Mystery | Way | Eidolon | Style) => {
        }
        Terms::Reduced if family == Patron => {
            let Some(tradition) = &data.tradition else {
                return vec![];
            };
            let skill = match tradition.as_str() {
                "arcane" => "Arcana",
                "divine" => "Religion",
                "occult" => "Occultism",
                "primal" => "Nature",
                _ => return vec![],
            };
            return vec![Training {
                family,
                name: skill.to_owned(),
                selection: Selection::Tradition(tradition.clone()),
            }];
        }
        _ => return vec![],
    }
    let mut skills: Vec<_> = published
        .iter()
        .filter(|t| t.family == family)
        .cloned()
        .collect();
    if family == Style && mode == Terms::Reduced && !skills.is_empty() {
        for t in &mut skills {
            t.selection = Selection::Style
        }
        if !skills.iter().any(|t| t.name == "Acrobatics") {
            skills.push(Training {
                family,
                name: "Acrobatics".into(),
                selection: Selection::Style,
            });
        }
    }
    skills
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_permanent_award_with_checked_conditions_can_name_the_associated_skill() {
        let mut effect = ProficiencyOutcome::fixed(
            "/system/rules/0".into(),
            ProficiencySubject::Skill {
                name: "Diplomacy".into(),
            },
            ProficiencyRank::Trained,
        );
        let order = BuildChoice::Order;
        assert!(from_outcome(order, None, &effect).is_some());
        let unknown = Guard::Test(GuardTest::Level {
            comparison: atlas_domain::GrantComparison::AtLeast,
            level: 5,
        });
        assert!(from_outcome(order, Some(&unknown), &effect).is_none());
        effect.selection = OutcomeSelection::Open;
        assert!(from_outcome(order, None, &effect).is_none());
        effect.selection = OutcomeSelection::Fixed;
        effect.lifetime = GrantLifetime::Unknown;
        assert!(from_outcome(order, None, &effect).is_none());
    }

    #[test]
    fn reduced_benefits_are_explicit_and_never_inherited_by_borrowing() {
        for (family, excluded) in [
            (BuildChoice::Bloodline, Terms::Borrowed),
            (BuildChoice::Order, Terms::AdditionalOrder),
        ] {
            let member = Member {
                families: vec![family],
                ..Default::default()
            };
            let skills = [Training {
                family,
                name: "Diplomacy".into(),
                selection: Selection::Fixed,
            }];
            assert_eq!(effective(family, Terms::Reduced, &member, &skills), skills);
            assert!(effective(family, excluded, &member, &skills).is_empty());
        }
    }
}
