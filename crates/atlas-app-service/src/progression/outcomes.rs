//! User-facing restrictions shared by both directions and embedded routes.
use super::{proficiency_rank_label, proficiency_subject_label, qualification};
use atlas_domain::{
    GrantComparison, GrantExpression, OutcomeCondition as Condition, OutcomeDuration,
    OutcomeSelection, ProficiencyOutcome,
};
use atlas_record::progression::{ProficiencyChoice, STANDARD_SKILLS};

fn class_name(guard: &Condition) -> Option<String> {
    match guard {
        Condition::Grant(GrantExpression::Option {
            family: atlas_domain::GrantOption::Class,
            value,
            ..
        }) => Some(qualification::option_label(value)),
        _ => None,
    }
}

fn condition(value: &Condition) -> Option<String> {
    Some(match value {
        Condition::RelatedToProphecy => {
            "the skill relates to the prophecy you worked out with your GM".into()
        }
        Condition::PriorRank {
            subject,
            comparison,
            rank,
        } => condition(&Condition::Rank {
            skill: proficiency_subject_label(subject).into_owned(),
            comparison: *comparison,
            rank: *rank,
        })?,
        Condition::ClassFeatureRank { subject, rank } => format!(
            "a class feature grants you {} proficiency in {}",
            proficiency_rank_label(*rank).to_lowercase(),
            proficiency_subject_label(subject)
        ),
        Condition::PriorSelection { .. } => {
            "you chose this save for either of your earlier Paths to Perfection".into()
        }
        Condition::Rank {
            skill,
            comparison,
            rank,
        } => {
            let skill = STANDARD_SKILLS
                .iter()
                .copied()
                .find(|s| s.eq_ignore_ascii_case(skill))
                .unwrap_or(skill);
            let rank = rank
                .map(proficiency_rank_label)
                .unwrap_or("Untrained")
                .to_ascii_lowercase();
            match (comparison, rank.as_str()) {
                (GrantComparison::AtMost, "untrained") => format!("you’re untrained in {skill}"),
                (GrantComparison::AtLeast, "legendary") => format!("you’re legendary in {skill}"),
                (GrantComparison::Exact, "expert") => format!("you’re an expert in {skill}"),
                (GrantComparison::Exact, "master") => format!("you’re a master in {skill}"),
                (GrantComparison::Exact, _) => format!("you’re {rank} in {skill}"),
                (GrantComparison::AtLeast, _) => format!("you’re at least {rank} in {skill}"),
                (GrantComparison::AtMost, _) => format!("your rank in {skill} is {rank} or lower"),
                (GrantComparison::Above, _) => format!("your rank in {skill} is above {rank}"),
                (GrantComparison::Below, _) => format!("your rank in {skill} is below {rank}"),
            }
        }
        Condition::All(children) | Condition::Any(children) => {
            let sep = if matches!(value, Condition::All(_)) {
                " and "
            } else {
                " or "
            };
            if matches!(value, Condition::Any(_))
                && children.len() > 1
                && let Some(names) = children.iter().map(class_name).collect::<Option<Vec<_>>>()
            {
                let (last, rest) = names.split_last()?;
                return Some(format!("your class is {} or {last}", rest.join(", ")));
            }
            let parts = children
                .iter()
                .map(|child| {
                    let label = condition(child)?;
                    Some(if matches!(child, Condition::All(_) | Condition::Any(_)) {
                        format!("({label})")
                    } else {
                        label
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            if parts.is_empty() {
                return None;
            }
            parts.join(sep)
        }
        Condition::Not(child) if matches!(child.as_ref(), Condition::PriorSelection { .. }) => {
            "you chose a different save for Path to Perfection".into()
        }
        Condition::Not(_) => return None,
        Condition::Grant(GrantExpression::Option {
            family: atlas_domain::GrantOption::Runtime,
            value,
            ..
        }) if value == "parent:granter:slug:crossblooded-evolution" => {
            "you gained this bloodline through Crossblooded Evolution".into()
        }
        Condition::Grant(GrantExpression::Option {
            family: atlas_domain::GrantOption::Enhancement,
            value,
            ..
        }) if value == "automaton-lore" => "you have the Automaton Lore enhancement".into(),
        Condition::Grant(GrantExpression::Option { value, .. }) if value == "grants-hunt-prey" => {
            "you already have Hunt Prey".into()
        }
        Condition::Grant(GrantExpression::Option { value, .. }) if value == "qi-spells" => {
            "you have qi spells".into()
        }
        Condition::Grant(GrantExpression::Option { value, .. })
            if value == "fey-influence:unicorn" =>
        {
            "you chose the unicorn influence".into()
        }

        Condition::Grant(expr @ GrantExpression::Level { .. }) => {
            format!("you’re {}", qualification::outcome_guard(expr)?)
        }
        Condition::Grant(expr) => qualification::outcome_guard(expr)?,
    })
}

const CHECK_CONDITION: &str = "Check the original description for when this proficiency applies.";

fn restriction(guard: &Condition) -> String {
    match guard {
        Condition::Grant(GrantExpression::Choice {
            label_token: Some(token),
            parent: None,
            ..
        }) if matches!(
            token.as_str(),
            "PF2E.SpecificRule.WardenHuman.Fortitude" | "PF2E.SpecificRule.WardenHuman.MediumArmor"
        ) =>
        {
            Some("You can choose this as your heritage benefit.".into())
        }
        Condition::Not(child) if !matches!(child.as_ref(), Condition::PriorSelection { .. }) => {
            condition(child).map(|text| format!("Doesn’t apply if {text}."))
        }
        _ => condition(guard).map(|text| format!("Applies if {text}.")),
    }
    .unwrap_or_else(|| CHECK_CONDITION.to_owned())
}

// A selected alternative already establishes an OR containing that exact
// choice. Other guards and conjunctions still need their own explanation.
fn selected_branch(guard: &Condition, outcome: &ProficiencyOutcome) -> bool {
    match guard {
        Condition::Grant(GrantExpression::Choice {
            producer, option, ..
        }) => Some(*producer) == outcome.producer && Some(*option) == outcome.option,
        Condition::Any(parts) => parts.iter().any(|part| selected_branch(part, outcome)),
        _ => false,
    }
}

pub(super) fn notes(
    outcome: &ProficiencyOutcome,
    choice: Option<&ProficiencyChoice>,
) -> Vec<String> {
    let mut notes = Vec::new();
    let name = proficiency_subject_label(&outcome.subject);
    if let Some(from) = outcome.increase_from {
        return vec![format!(
            "You can use this skill increase only on the Lore subcategory you chose. It can raise that skill from {} to {}.",
            proficiency_rank_label(from),
            proficiency_rank_label(outcome.rank)
        )];
    }
    if matches!(
        outcome.subject,
        atlas_domain::ProficiencySubject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore
        }
    ) {
        return vec![match &outcome.eligibility {
            Some(guard) => condition(guard)
                .map(|text| {
                    format!("If {text}, choose a different Lore skill to become trained in.")
                })
                .unwrap_or_else(|| CHECK_CONDITION.into()),
            None => "Choose a new Lore subcategory to become trained in.".into(),
        }];
    }
    if let Some(pick) = outcome.daily_tome_pick {
        let position = if pick == 1 { "first" } else { "second" };
        let mut notes = vec![format!(
            "During daily preparations, choose {name} as the {position} of two different skills."
        )];
        if outcome.activation.is_some() {
            match outcome.rank {
                atlas_domain::ProficiencyRank::Master => {
                    notes.push("Requires the tome’s adept benefit.".into())
                }
                atlas_domain::ProficiencyRank::Legendary => {
                    notes.push("Requires the tome’s paragon benefit.".into())
                }
                _ => {}
            }
        }
        notes.push("You keep this rank while carrying the tome, until your next daily preparations. It can’t qualify you for a skill increase or a permanent option.".into());
        return notes;
    }
    if let Some(parent) = &outcome.expires_with {
        return vec![format!(
            "When you use {parent} during daily preparations, you can also choose {name} if you’re already trained in it. You become an expert in {name} until your next daily preparations."
        )];
    }
    let selected = matches!(
        outcome.selection,
        OutcomeSelection::Named | OutcomeSelection::Open
    );
    match (choice, &outcome.eligibility, selected) {
        (Some(ProficiencyChoice::OptionLabel { token, tradition }), guard, _) => {
            if let Some(label) = qualification::choice_label(token) {
                // The two Sky Dragon entries share a caption but grant
                // different skills. Keep the tradition from the same option.
                notes.push(match (token.as_str(), tradition.as_deref()) {
                    ("PF2E.Dragon.Sky", Some(magic @ ("arcane" | "divine"))) => {
                        format!("{label} ({magic})")
                    }
                    (
                        "PF2E.TraitArcane" | "PF2E.TraitDivine" | "PF2E.TraitOccult"
                        | "PF2E.TraitPrimal",
                        _,
                    ) => format!("If you choose the {} tradition.", label.to_lowercase()),
                    _ => label.to_owned(),
                });
            } else {
                notes.push(
                    "Check the original description for which choice grants this skill.".into(),
                );
            }
            if let Some(guard) = guard {
                notes.push(restriction(guard));
            }
        }
        (
            _,
            Some(Condition::Rank {
                skill,
                comparison: GrantComparison::Exact,
                rank,
            }),
            true,
        ) if skill.eq_ignore_ascii_case(&name) => {
            let position = match choice {
                Some(ProficiencyChoice::FirstSkill) => " as your first skill",
                Some(ProficiencyChoice::SecondSkill) => " as your second skill",
                _ => "",
            };
            let prior = match rank {
                None => "untrained",
                Some(atlas_domain::ProficiencyRank::Trained) => "trained",
                Some(atlas_domain::ProficiencyRank::Expert) => "an expert",
                Some(atlas_domain::ProficiencyRank::Master) => "a master",
                Some(atlas_domain::ProficiencyRank::Legendary) => "legendary",
            };
            notes.push(format!(
                "You can choose {name}{position} if you’re {prior} in it."
            ));
        }
        (_, Some(guard), true) => notes.push(
            condition(guard)
                .map(|text| format!("You can choose {name} if {text}."))
                .unwrap_or_else(|| CHECK_CONDITION.into()),
        ),
        (_, Some(guard), false) => notes.push(restriction(guard)),
        (_, None, true) if outcome.level.is_some() => {
            notes.push(format!("Applies if you chose {name}."))
        }
        (_, None, true) => notes.push(format!("You can choose {name}.")),
        _ => {}
    }
    if let Some(guard) = &outcome.availability
        && outcome.eligibility.is_none()
    {
        notes.push(restriction(guard));
    }
    if let Some(guard) = &outcome.activation
        && !selected_branch(guard, outcome)
    {
        notes.push(restriction(guard));
    }
    if outcome.duration == OutcomeDuration::Temporary {
        notes.push("Lasts until your next daily preparations.".into());
    }
    notes
}

use atlas_domain::{
    Advancement, Capability, CapabilityGuard as Guard, ChangeOperation as Operation, DeferredGrant,
    SpellAdvancementEffect as Spell,
};

pub(super) fn target_label(target: &Capability) -> String {
    if let Capability::ClassFeature { reference } = target {
        return reference
            .trim_start_matches("Compendium.pf2e.classfeatures.Item.")
            .to_owned();
    }
    let mut label = target.search_term();
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase()
    }
    label
}

pub(super) fn deferred_notes(grant: &DeferredGrant, producer: Option<&str>) -> Vec<String> {
    let mut notes = vec![match (producer, grant.selector) {
        (Some(name), Some(_)) => {
            format!("You can choose this benefit if you previously gained {name}.")
        }
        (Some(name), None) => format!("Applies if you previously gained {name}."),
        _ => "Depends on an earlier selection.".to_owned(),
    }];
    if grant.excludes.is_some() {
        notes.push("You can’t choose a benefit you already have.".into());
    }
    notes
}

pub(super) fn change_notes(effect: &Advancement) -> (&'static str, Vec<String>) {
    let mut notes = vec![];
    let verb = match effect {
        Advancement::Capability(c) => {
            if let Some(g) = &c.condition {
                notes.push(match g{
                    Guard::AncestryGivesLowLightVision=>"If your ancestry already gives you low-light vision.",
                    Guard::AncestryLacksLowLightVision=>"If your ancestry doesn’t give you low-light vision.",
                    Guard::RagingWithLowLightVision=>"Only while raging and only if you have low-light vision.",
                    Guard::Raging=>"Only while raging.",
                    Guard::Fuath=>"If you’re a fuath gremlin.",
                    Guard::HaniverOrSecondFuathSelection=>"If you’re a haniver gremlin or you take this feat a second time as a fuath gremlin.",
                    Guard::HasIncredibleInvestiture=>"If you have Incredible Investiture.",
                    Guard::LacksIncredibleInvestiture=>"If you don’t have Incredible Investiture.",
                    Guard::Witch=>"For a witch’s familiar.",
                    Guard::CommonOrAccessibleLanguage=>"Choose a common language or one you have access to. You know it until your next daily preparations. It can’t qualify you for a permanent option.",
                }.into());
            }
            match &c.operation {
                Operation::InheritCategory { category } => {
                    let subject = atlas_domain::ProficiencySubject::ClassCategory {
                        category: *category,
                    };
                    notes.push(format!(
                        "Uses your proficiency with {}.",
                        proficiency_subject_label(&subject)
                    ));
                    "Matches proficiency"
                }
                Operation::Grant => "Grants",
                Operation::Choose { .. } => "Offers a choice",
                Operation::SpeedFloor { feet } => {
                    notes.push(format!("At least {feet} feet."));
                    "Grants"
                }
                Operation::BaseCapacity { count } => {
                    notes.push(format!("Raises the base limit to {count}."));
                    "Raises the limit"
                }
                Operation::AdditionalCapacity { count } => {
                    notes.push(format!("Adds {count} abilities to the base limit."));
                    "Increases capacity"
                }
                Operation::Suppress => "Removes",
                Operation::Replace { with } => {
                    notes.push(format!("You gain {with} instead."));
                    "Replaces"
                }
            }
        }
        Advancement::Spell(s) => {
            let note = match s.effect {
                Spell::SpellbookCantrips { count } => {
                    format!("Add {count} common arcane cantrips of your choice to your spellbook.")
                }
                Spell::PrepareCantrips { count } => {
                    format!("Prepare {count} cantrips from your spellbook each day.")
                }
                Spell::RepertoireCantrips { .. }
                | Spell::SpellbookAdditions { .. }
                | Spell::RepertoireAdditions { .. }
                | Spell::InnateCantrip { .. }
                | Spell::SlotCapacity { .. }
                | Spell::UnresolvedSchedule => s.written.clone(),
                Spell::SpellSlot { rank, count } => format!("{count} rank-{rank} spell slot."),
                Spell::SignatureSpell { ordinal } => {
                    format!("Choose signature spell {ordinal} from your repertoire.")
                }
            };
            notes.push(note);
            if let Some(source) = &s.journal {
                notes.push(source.heading.clone());
            }
            "Spellcasting benefit"
        }
    };
    (verb, notes)
}

pub(super) fn diagnostic(reason: atlas_record::progression::ProficiencyIssue) -> &'static str {
    use atlas_record::progression::ProficiencyIssue::*;
    match reason {
        Conflict => {
            "The proficiency rules disagree. Check the original description before relying on this benefit."
        }
        MissingSelection => {
            "The skill choice for this benefit couldn’t be verified. Check the original description."
        }
        UnboundTarget => {
            "The skill affected by this benefit couldn’t be identified. Check the original description."
        }
        UnsupportedCondition => {
            "This proficiency has additional conditions. Check the original description."
        }
        UnsupportedEffect => "Check the original description for how this skill changes.",
        MissingWitness => "The source doesn’t confirm this proficiency change.",
    }
}

pub(super) fn choice_summary(options: &[(String, &ProficiencyOutcome)]) -> Option<String> {
    use atlas_domain::{ProficiencyRank::*, ProficiencySubject};
    let (_, first) = options.first()?;
    if let Some(parent) = &first.expires_with
        && options
            .iter()
            .all(|(_, o)| o.expires_with == first.expires_with && o.rank == Expert)
    {
        return Some(format!(
            "During daily preparations, {parent} trains you in one skill. You can also become an expert in one skill you’re already trained in. Both benefits last until your next daily preparations."
        ));
    }
    if options.len() != 4 {
        return None;
    }
    let mut skills = std::collections::BTreeMap::<_, Vec<_>>::new();
    for (_, row) in options {
        let ProficiencySubject::Skill { name } = &row.subject else {
            return None;
        };
        let Some(Condition::Rank {
            skill,
            comparison: GrantComparison::Exact,
            rank,
        }) = &row.eligibility
        else {
            return None;
        };
        if skill != name
            || row.level.is_some()
            || row.duration != OutcomeDuration::Permanent
            || row.selection != OutcomeSelection::Named
            || !matches!((row.rank, rank), (Trained, None) | (Expert, Some(Trained)))
        {
            return None;
        }
        // A selected skill at rank zero or one satisfies the parent's
        // “at most trained in either skill” gate on its own.
        if let Some(available) = &row.availability {
            let Condition::Any(branches) = available else {
                return None;
            };
            if !branches.contains(&Condition::Rank {
                skill: skill.clone(),
                comparison: GrantComparison::AtMost,
                rank: Some(Trained),
            }) {
                return None;
            }
        }
        if let Some(guard) = &row.activation
            && !matches!(guard, Condition::Grant(GrantExpression::Choice { producer, option, .. })
                if Some(*producer) == row.producer && Some(*option) == row.option)
        {
            return None;
        }
        skills.entry(name).or_default().push(row.rank);
    }
    let mut values = skills.into_iter();
    let (a, left) = values.next()?;
    let (b, right) = values.next()?;
    if values.next().is_some()
        || ![left, right]
            .iter()
            .all(|r| r.contains(&Trained) && r.contains(&Expert))
    {
        return None;
    }
    Some(format!(
        "Choose {a} or {b}. You become trained in the skill you choose, or an expert if you’re already trained in it."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_domain::{GrantOption, ProficiencyRank, ProficiencySubject};

    #[test]
    fn names_the_bloodline_exception_and_preserves_unknown_negations() {
        let exception = |slug: &str| {
            Condition::Not(Box::new(Condition::Grant(GrantExpression::Option {
                family: GrantOption::Runtime,
                value: slug.into(),
                producer: None,
                label_token: None,
            })))
        };
        assert_eq!(
            restriction(&exception("parent:granter:slug:crossblooded-evolution")),
            "Doesn’t apply if you gained this bloodline through Crossblooded Evolution."
        );
        assert_eq!(restriction(&exception("unknown")), CHECK_CONDITION);
    }

    #[test]
    fn only_suppress_an_activation_implied_by_the_exact_selection() {
        let mut outcome = ProficiencyOutcome::fixed(
            "/system/rules/2".into(),
            ProficiencySubject::Skill {
                name: "Arcana".into(),
            },
            ProficiencyRank::Trained,
        );
        outcome.producer = Some(0);
        outcome.option = Some(1);
        let choice = |producer, option| {
            Condition::Grant(GrantExpression::Choice {
                producer,
                option,
                value: "arcana".into(),
                label_token: None,
                label: None,
                parent: None,
            })
        };
        let alternatives = vec![choice(0, 0), choice(0, 1)];
        assert!(selected_branch(
            &Condition::Any(alternatives.clone()),
            &outcome
        ));
        assert!(!selected_branch(&Condition::All(alternatives), &outcome));
        assert!(!selected_branch(&choice(1, 1), &outcome));
        assert!(!selected_branch(&choice(0, 0), &outcome));
    }
}
