//! User-facing restrictions shared by both directions and embedded routes.
use super::{proficiency_rank_label, proficiency_subject_label, qualification};
use atlas_domain::{
    GrantComparison, GrantExpression, OutcomeCondition as Condition, OutcomeDuration,
    OutcomeSelection, ProficiencyOutcome,
};

fn condition(value: &Condition) -> String {
    match value {
        Condition::PriorRank {
            subject,
            comparison,
            rank,
        } => condition(&Condition::Rank {
            skill: proficiency_subject_label(subject).into_owned(),
            comparison: *comparison,
            rank: *rank,
        }),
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
            let degree = match comparison {
                GrantComparison::Exact => "",
                GrantComparison::AtLeast => "at least ",
                GrantComparison::AtMost => "at most ",
                GrantComparison::Above => "above ",
                GrantComparison::Below => "below ",
            };
            let rank = rank
                .map(proficiency_rank_label)
                .unwrap_or("Untrained")
                .to_ascii_lowercase();
            if rank == "untrained" && *comparison == GrantComparison::AtMost {
                return format!("you’re untrained in {skill}");
            }
            format!("you’re {degree}{rank} in {skill}")
        }
        Condition::All(children) | Condition::Any(children) => {
            let sep = if matches!(value, Condition::All(_)) {
                " and "
            } else {
                " or "
            };
            children
                .iter()
                .map(|child| {
                    let label = condition(child);
                    if matches!(child, Condition::All(_) | Condition::Any(_)) {
                        format!("({label})")
                    } else {
                        label
                    }
                })
                .collect::<Vec<_>>()
                .join(sep)
        }
        Condition::Not(child) if matches!(child.as_ref(), Condition::PriorSelection { .. }) => {
            "you chose a different save for Path to Perfection".into()
        }
        Condition::Not(child) => format!("the following condition is false ({})", condition(child)),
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

        Condition::Grant(expr) => qualification::outcome_guard(expr)
            .unwrap_or_else(|| "the source condition applies".into()),
    }
}

pub(super) fn notes(outcome: &ProficiencyOutcome) -> Vec<String> {
    let mut notes = Vec::new();
    let name = proficiency_subject_label(&outcome.subject);
    if let Some(pick) = outcome.daily_tome_pick {
        let mut notes = vec![format!(
            "During daily preparations, choose two different skills. {name} can be your {} choice.",
            if pick == 1 { "first" } else { "second" }
        )];
        if let Some(activation) = &outcome.activation {
            notes.push(format!("Applies if {}.", condition(activation)));
        }
        notes.push("This lasts until your next daily preparations while you carry the tome. It can’t qualify you for a skill increase or a permanent option.".into());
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
    match (&outcome.eligibility, selected) {
        (
            Some(Condition::Rank {
                skill,
                comparison: GrantComparison::Exact,
                rank: Some(atlas_domain::ProficiencyRank::Trained),
            }),
            true,
        ) if skill == &*name && outcome.rank == atlas_domain::ProficiencyRank::Expert => {
            notes.push(format!(
                "If you’re trained in {name}, you can choose it to become an expert."
            ));
        }
        (Some(guard), true) => {
            notes.push(format!("You can choose {name} if {}.", condition(guard)))
        }
        (Some(guard), false) => notes.push(format!("Applies if {}.", condition(guard))),
        (None, true) if outcome.level.is_some() => {
            notes.push(format!("Applies if you chose {name}."))
        }
        (None, true) => notes.push(format!("You can choose {name}.")),
        _ => {}
    }
    if let Some(guard) = &outcome.availability
        && outcome.eligibility.is_none()
    {
        notes.push(format!("Available if {}.", condition(guard)));
    }
    if let Some(guard) = &outcome.activation
        && !matches!(guard,Condition::Grant(GrantExpression::Choice{producer,option,..}) if Some(*producer)==outcome.producer && Some(*option)==outcome.option)
    {
        notes.push(format!("Applies if {}.", condition(guard)));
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
