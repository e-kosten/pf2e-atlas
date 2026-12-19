//! User-facing restrictions shared by both directions and embedded routes.
use super::{proficiency_rank_label, proficiency_subject_label, qualification};
use atlas_domain::ProficiencyDecision;
use atlas_domain::{
    GrantComparison, GrantExpression, OutcomeCondition as Condition, OutcomeSelection,
    ProficiencyOutcome, ProficiencySubject, RecordKey, SkillGroup,
};

fn lifetime_note(p: &ProficiencyOutcome) -> Option<String> {
    use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger, ScopedPermission};
    let GrantLifetime::Temporary {
        trigger,
        expires,
        permission,
        prohibited,
    } = &p.lifetime
    else {
        return None;
    };
    let start = match trigger {
        OutcomeTrigger::DailyPreparations if p.selection != OutcomeSelection::Automatic => {
            "Choose during daily preparations. "
        }
        _ => "",
    };
    let end = match expires {
        Expiration::Minutes { minutes } => format!(
            "The benefit lasts for {minutes} minute{}.",
            if *minutes == 1 { "" } else { "s" }
        ),
        Expiration::NextDailyPreparations => {
            "The benefit lasts until your next daily preparations.".into()
        }
        Expiration::WithSource { .. } if *trigger == OutcomeTrigger::DailyPreparations => {
            "Both benefits last until your next daily preparations.".into()
        }
        Expiration::WithSource { source } => format!("The benefit ends with {source}."),
        Expiration::WhileActive | Expiration::Unknown if !p.restrictions.is_empty() => {
            String::new()
        }
        Expiration::WhileActive | Expiration::Unknown => "The benefit is temporary.".into(),
    };
    let mut note = format!("{start}{end}");
    if let Some(ScopedPermission::DependentSelection {
        level_divisor: 2, ..
    }) = permission
    {
        note.push_str(" You also gain a temporary skill feat requiring the new rank in the chosen skill. Use half your level for that feat’s level requirement.");
    }
    use atlas_domain::ProhibitedUse::*;
    match (
        prohibited.contains(&PermanentOption),
        prohibited.contains(&SkillIncrease),
    ) {
        (true, true) => note
            .push_str(" This rank can’t qualify you for a skill increase or a permanent option."),
        (true, false) => note.push_str(" This rank can’t qualify you for permanent options."),
        (false, true) => note.push_str(" This rank can’t qualify you for a skill increase."),
        _ => {}
    }
    (!note.trim().is_empty()).then(|| note.trim().to_owned())
}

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

type Records =
    std::collections::BTreeMap<atlas_domain::RecordKey, atlas_domain::SourceRecordSummary>;

fn earlier_selection(
    providers: &[String],
    value: &str,
    selected: bool,
    records: &Records,
) -> Option<String> {
    let names = providers
        .iter()
        .map(|key| {
            let key = atlas_domain::RecordKey::parse(key).ok()?;
            records.get(&key).map(super::record_title)
        })
        .collect::<Option<Vec<_>>>()?;
    let (last, rest) = names.split_last()?;
    let source = if rest.is_empty() {
        last.clone()
    } else {
        format!("{} or {last}", rest.join(", "))
    };
    let action = if selected { "chose" } else { "didn’t choose" };
    Some(format!(
        "you {action} {} for {source}",
        qualification::option_label(value)
    ))
}

fn condition(value: &Condition, records: &Records) -> Option<String> {
    Some(match value {
        Condition::DifferentPick { .. } => "you chose a different skill first".into(),
        Condition::ClassFeatureRank {
            subject,
            rank,
            class,
        } => format!(
            "a {}class feature grants you {} proficiency in {}",
            class.as_ref().map(|s| format!("{s} ")).unwrap_or_default(),
            proficiency_rank_label(*rank).to_lowercase(),
            proficiency_subject_label(subject)
        ),
        Condition::PriorSelection {
            providers, value, ..
        } => earlier_selection(providers, value, true, records)?,
        Condition::PriorRank {
            subject,
            comparison,
            rank,
        } => {
            let skill = proficiency_subject_label(subject);
            let rank = rank
                .earned()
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
                    let label = condition(child, records)?;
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
        Condition::Not(child) => {
            let Condition::PriorSelection {
                providers, value, ..
            } = child.as_ref()
            else {
                return None;
            };
            earlier_selection(providers, value, false, records)?
        }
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

fn restriction(guard: &Condition, records: &Records) -> String {
    match guard {
        Condition::Not(child) if !matches!(child.as_ref(), Condition::PriorSelection { .. }) => {
            condition(child, records).map(|text| format!("Doesn’t apply if {text}."))
        }
        _ => condition(guard, records).map(|text| format!("Applies if {text}.")),
    }
    .unwrap_or_else(|| CHECK_CONDITION.to_owned())
}

fn option_label(token: &str, tradition: Option<&str>) -> Option<String> {
    let label = qualification::choice_label(token)?;
    Some(match (token, tradition) {
        ("PF2E.Dragon.Sky", Some(magic @ ("arcane" | "divine"))) => {
            format!("{label} ({magic})")
        }
        ("PF2E.TraitArcane" | "PF2E.TraitDivine" | "PF2E.TraitOccult" | "PF2E.TraitPrimal", _) => {
            format!("If you choose the {} tradition.", label.to_lowercase())
        }
        _ => label.to_owned(),
    })
}

// Only collapse a checked exclusion of this exact skill from the first
// pick. Other negations keep their own wording or remain unresolved.
fn second_pick_rank(outcome: &ProficiencyOutcome) -> Option<&Condition> {
    let Some(Condition::All(terms)) = &outcome.eligibility else {
        return None;
    };
    let [
        rank @ Condition::PriorRank { subject, .. },
        Condition::Not(first),
    ] = terms.as_slice()
    else {
        return None;
    };
    let Condition::Grant(GrantExpression::Choice {
        producer,
        option,
        parent: None,
        ..
    }) = first.as_ref()
    else {
        return None;
    };
    (outcome.pick() == Some(2)
        && *producer < outcome.producer?
        && *option == outcome.option?
        && *subject == outcome.subject)
        .then_some(rank)
}

/// A stage already states this minimum. Drop it only as a positive
/// conjunct. Disjunctions and negations must retain the complete predicate.
fn remaining_condition(guard: &Condition, effect: &ProficiencyOutcome) -> Option<Condition> {
    match guard {
        Condition::Grant(GrantExpression::Level {
            comparison: GrantComparison::AtLeast,
            level,
        }) if Some(*level) == effect.level => None,
        Condition::All(terms) => {
            let mut remaining = terms
                .iter()
                .filter_map(|term| remaining_condition(term, effect))
                .collect::<Vec<_>>();
            match remaining.len() {
                0 => None,
                1 => remaining.pop(),
                _ => Some(Condition::All(remaining)),
            }
        }
        _ if guard.implied_by(effect) => None,
        _ => Some(guard.clone()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EligibilityView {
    Focused,
    Award,
    Schedule,
}

/// A single acquisition test can require several existing proficiencies.
fn prior_training(test: &Condition) -> Option<String> {
    let Condition::All(terms) = test else {
        return None;
    };
    let names = terms.iter().map(|term| {
        let Condition::PriorRank {
            subject,
            comparison: GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Trained),
        } = term else { return None };
        Some(proficiency_subject_label(subject))
    }).collect::<Option<Vec<_>>>()?;
    (!names.is_empty()).then(|| names.join(" and "))
}

/// A named award can test one skill before the choice, even when it awards
/// a different skill. Keep the tested subject separate from the destination.
fn prior_skill_choice(p: &ProficiencyOutcome) -> Option<(&str, atlas_domain::ProficiencyRank)> {
    let Condition::PriorRank {
        subject: ProficiencySubject::Skill { name },
        comparison: GrantComparison::AtLeast,
        rank: atlas_domain::ProficiencyState::Ranked(rank),
    } = p.eligibility.as_ref()?
    else {
        return None;
    };
    (p.selection == OutcomeSelection::Named
        && matches!(p.subject, ProficiencySubject::Skill { .. })
        && matches!(p.lifetime, atlas_domain::GrantLifetime::Permanent)
        && p.level.is_none()
        && p.stage.is_none()
        && p.decision.is_none()
        && p.replacement.is_none()
        && p.increase_from().is_none())
    .then_some((name, *rank))
}

fn prior_choice_condition(
    owner: &RecordKey,
    (name, rank): (&str, atlas_domain::ProficiencyRank),
) -> String {
    let when = match owner.pack().as_str() {
        "feats-srd" => "when you took this feat",
        _ => "when you gained this benefit",
    };
    let prior = grants::standing(atlas_domain::ProficiencyState::Ranked(rank));
    format!("If you were already {prior} in {name} {when}")
}

/// A permanent option determined by prior training is resolved once. Later
/// ranks inherit that decision, even after the first rank changes the answer.
fn initial_eligibility(
    owner: &RecordKey,
    effect: &ProficiencyOutcome,
    test: &Condition,
    view: EligibilityView,
) -> Option<String> {
    if !matches!(effect.lifetime, atlas_domain::GrantLifetime::Permanent) {
        return None;
    }
    let when = match owner.pack().as_str() {
        "feats-srd" => "when you took the feat",
        _ => "when you gained this benefit",
    };
    let (test, negation) = match test {
        Condition::Not(term) if matches!(**term, Condition::PriorRank { .. }) => {
            (term.as_ref(), "not ")
        }
        _ => (test, ""),
    };
    let (tests, join) = match test {
        Condition::All(tests) => (tests.as_slice(), " and "),
        Condition::Any(tests) => (tests.as_slice(), " or "),
        guard => (std::slice::from_ref(guard), ""),
    };
    let automatic = effect.selection == OutcomeSelection::Automatic
        && ((effect.producer.is_some() && effect.option.is_some())
            || matches!(effect.subject, ProficiencySubject::ClassCategory { .. }));
    let lore = effect.selection == OutcomeSelection::Open
        && matches!(
            effect.subject,
            ProficiencySubject::SkillGroup {
                group: SkillGroup::AnyLore
            }
        )
        && effect.decision.is_none()
        && effect.level.is_none()
        && effect.rank == atlas_domain::ProficiencyRank::Trained;
    if tests.is_empty() || !(automatic || lore) {
        return None;
    }
    if automatic
        && negation.is_empty()
        && view == EligibilityView::Focused
        && let Some(names) = prior_training(test)
    {
        return Some(format!(
            "Applies if you were already trained in {names} {when}."
        ));
    }
    let requirements = tests
        .iter()
        .map(|term| {
            let Condition::PriorRank {
                subject,
                comparison,
                rank,
            } = term
            else {
                return None;
            };
            if lore && !matches!(subject, ProficiencySubject::Lore { .. }) {
                return None;
            }
            let name = if automatic
                && view != EligibilityView::Focused
                && subject == &effect.subject
                && tests.len() == 1
            {
                "it".into()
            } else {
                proficiency_subject_label(subject)
            };
            let standing = grants::standing(*rank);
            match comparison {
                GrantComparison::Exact => Some(format!("{standing} in {name}")),
                GrantComparison::AtMost if *rank == atlas_domain::ProficiencyState::Untrained => {
                    Some(format!("untrained in {name}"))
                }
                GrantComparison::AtLeast
                    if *rank
                        == atlas_domain::ProficiencyState::Ranked(
                            atlas_domain::ProficiencyRank::Trained,
                        ) =>
                {
                    Some(format!("already trained in {name}"))
                }
                GrantComparison::AtLeast => Some(format!("at least {standing} in {name}")),
                _ => None,
            }
        })
        .collect::<Option<Vec<_>>>()?
        .join(join);
    let test = format!("you were {negation}{requirements} {when}");
    Some(if lore {
        format!("If {test}, you also become trained in a Lore skill of your choice.")
    } else if view == EligibilityView::Focused {
        format!("Applies if {test}.")
    } else if view == EligibilityView::Award {
        format!(
            "You become {} in {} if {test}.",
            grants::standing(atlas_domain::ProficiencyState::Ranked(effect.rank)),
            proficiency_subject_label(&effect.subject)
        )
    } else {
        format!(
            "You gain proficiency in {} if {test}.",
            proficiency_subject_label(&effect.subject)
        )
    })
}

// A focused skill can rule out all but one of the original choices.
// Keep the authored condition for the full pool and for ambiguous choices.
fn selected_training(availability: &Condition) -> Option<String> {
    let Condition::Any(options) = availability else {
        return None;
    };
    let [Condition::All(guards)] = options.as_slice() else {
        return None;
    };
    let (choice, prior) = match guards.as_slice() {
        [
            Condition::Grant(choice @ GrantExpression::Choice { .. }),
            prior,
        ]
        | [
            prior,
            Condition::Grant(choice @ GrantExpression::Choice { .. }),
        ] => (choice, prior),
        _ => return None,
    };
    let Condition::PriorRank {
        subject,
        comparison: GrantComparison::AtLeast,
        rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Trained),
    } = prior
    else {
        return None;
    };
    Some(format!(
        "{} and you’re already trained in {}",
        qualification::outcome_guard(choice)?,
        proficiency_subject_label(subject)
    ))
}

fn replacement_note(
    replacement: &atlas_domain::ProficiencyReplacement,
    effect: &ProficiencyOutcome,
    count: u8,
) -> String {
    let when = &replacement.condition;
    let prior = match &effect.eligibility {
        Some(Condition::PriorRank {
            subject,
            comparison: GrantComparison::Exact,
            rank,
        }) if *subject == effect.subject => Some(grants::standing(*rank)),
        _ => None,
    };
    if effect.selection == OutcomeSelection::Named {
        return format!(
            "If {when}, you can become {} in {} instead.",
            grants::standing(atlas_domain::ProficiencyState::Ranked(effect.rank)),
            proficiency_subject_label(&effect.subject)
        );
    }
    if let atlas_domain::ProficiencySubject::Skill { name } = &effect.subject {
        let selected = effect.availability.as_ref().and_then(selected_training);
        let when = selected.as_deref().unwrap_or(when);
        let eligibility = prior
            .map(|rank| format!(" and you’re {rank} in {name}"))
            .unwrap_or_default();
        let partner = match (count, prior) {
            (2, Some(rank)) => format!(" and one other skill you’re {rank} in"),
            (2, None) => " and one other skill".into(),
            _ => String::new(),
        };
        return format!("If {when}{eligibility}, you can choose {name}{partner} instead.");
    }
    let skill = match (count, &replacement.scope) {
        (1, _)
            if matches!(
                effect.subject,
                ProficiencySubject::SkillGroup {
                    group: SkillGroup::AnyLore
                }
            ) =>
        {
            "another Lore skill"
        }
        (2, atlas_domain::ReplacementScope::Whole) => "two other skills",
        _ => "another skill",
    };
    let qualifier = prior
        .map(|rank| format!(" you’re {rank} in"))
        .unwrap_or_default();
    let rank = grants::standing(atlas_domain::ProficiencyState::Ranked(effect.rank));
    format!("If {when}, become {rank} in {skill}{qualifier} instead.")
}

fn substitution_note(pair: &atlas_domain::FeatSubstitution, records: &Records) -> String {
    let feat = records
        .get(&pair.replacement)
        .map(super::record_title)
        .unwrap_or_else(|| "the replacement feat".into());
    format!(
        "If {}, you gain this training along with {feat}.",
        pair.condition
    )
}

pub(super) fn notes(
    owner: &RecordKey,
    outcome: &ProficiencyOutcome,
    records: &Records,
) -> Vec<String> {
    let mut notes = outcome.restrictions.clone();
    if let Some(pair) = &outcome.with_replacement {
        notes.push(substitution_note(pair, records));
    }
    let choice = outcome.decision.as_ref();
    let name = proficiency_subject_label(&outcome.subject);
    if let Some(replacement) = &outcome.replacement {
        let count = match choice {
            Some(ProficiencyDecision::Pick { count, .. }) => *count,
            _ => 1,
        };
        notes.push(replacement_note(replacement, outcome, count));
        notes.extend(lifetime_note(outcome));
        return notes;
    }
    if let Some(stage) = &outcome.stage {
        let pick = match outcome.pick() {
            Some(1) => "first",
            Some(2) => "second",
            _ => "chosen",
        };
        notes.push(format!("Choose {name} as the {pick} skill."));
        if !stage.label.is_empty() {
            let gates = stage
                .requires
                .iter()
                .map(|g| g.label.as_str())
                .chain([stage.label.as_str()])
                .collect::<Vec<_>>();
            notes.push(format!("Requires {}.", gates.join(" and ")));
        }
        notes.extend(lifetime_note(outcome));
        return notes;
    }
    if let Some(parent) = outcome.lifetime.parent() {
        notes.push(format!("When you use {parent}."));
    }
    if matches!(
        outcome.subject,
        atlas_domain::ProficiencySubject::SkillGroup { .. }
    ) && outcome.increase_from().is_some()
    {
        notes.push("Use this increase on the Lore skill you chose.".into());
    }
    let selected = matches!(
        outcome.selection,
        OutcomeSelection::Named | OutcomeSelection::Open
    );
    let second = second_pick_rank(outcome);
    let eligibility = second
        .or(outcome.eligibility.as_ref())
        .and_then(|c| remaining_condition(c, outcome));
    match (choice, eligibility.as_ref(), selected) {
        (Some(ProficiencyDecision::LoreAlternative { restriction }), _, _) => {
            notes.push(format!("Choose {name} or {restriction}."))
        }
        (Some(ProficiencyDecision::GameMaster), guard, _) => {
            if outcome.restrictions.is_empty() {
                notes.push("The GM chooses the skill.".into());
            }
            if let Some(guard) = guard {
                notes.push(restriction(guard, records));
            }
        }
        (Some(ProficiencyDecision::OptionLabel { token, tradition }), guard, _) => {
            if let Some(label) = option_label(token, tradition.as_deref()) {
                notes.push(label);
            } else {
                notes.push(
                    "Check the original description for which choice grants this skill.".into(),
                );
            }
            if let Some(guard) = guard {
                notes.push(restriction(guard, records));
            }
        }
        (
            _,
            Some(Condition::PriorRank {
                subject: atlas_domain::ProficiencySubject::Skill { name: skill },
                comparison: GrantComparison::Exact,
                rank,
            }),
            true,
        ) if skill.eq_ignore_ascii_case(&name) => {
            let position = match choice {
                Some(ProficiencyDecision::Pick { position: 1, .. }) => " as your first skill",
                Some(ProficiencyDecision::Pick { position: 2, .. }) => " as your second skill",
                _ => "",
            };
            let prior = grants::standing(*rank);
            if second.is_some() {
                notes.push(format!(
                    "You can choose {name} as your second skill if you’re {prior} in it and chose a different skill first."
                ));
            } else {
                notes.push(format!(
                    "You can choose {name}{position} if you’re {prior} in it."
                ));
            }
        }
        (
            _,
            Some(Condition::PriorRank {
                subject,
                comparison: GrantComparison::Exact,
                rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Expert),
            }),
            true,
        ) if matches!(
            subject,
            atlas_domain::ProficiencySubject::SavingThrow { .. }
        ) && subject == &outcome.subject =>
        {
            notes.push(format!(
                "You can choose {name} if you’re already an expert in them."
            ));
        }
        (_, Some(guard), selected) => notes.push(
            initial_eligibility(owner, outcome, guard, EligibilityView::Focused).unwrap_or_else(
                || {
                    if let Some(test) = prior_skill_choice(outcome) {
                        let when = prior_choice_condition(owner, test);
                        format!("{when}, you can choose {name}.")
                    } else if selected {
                        condition(guard, records)
                            .map(|text| format!("You can choose {name} if {text}."))
                            .unwrap_or_else(|| CHECK_CONDITION.into())
                    } else {
                        restriction(guard, records)
                    }
                },
            ),
        ),
        (_, None, true)
            if outcome.selection == OutcomeSelection::Named && !outcome.restrictions.is_empty() => {
        }
        (_, None, true)
            if outcome.increase_from().is_some()
                && matches!(outcome.subject, ProficiencySubject::SkillGroup { .. }) => {}
        (_, None, true)
            if matches!(
                outcome.subject,
                ProficiencySubject::SkillGroup {
                    group: SkillGroup::AnyLore
                }
            ) && outcome.level.is_some() =>
        {
            notes.push("Applies to the Lore skill you chose.".into())
        }
        (_, None, true) if outcome.level.is_some() => {
            notes.push(format!("Applies if you chose {name}."))
        }
        (_, None, true) => notes.push(format!("You can choose {name}.")),
        _ => {}
    }
    for guard in [&outcome.availability, &outcome.activation]
        .into_iter()
        .flatten()
    {
        if let Some(other) = remaining_condition(guard, outcome) {
            notes.push(restriction(&other, records));
        }
    }
    if let Some(summary) = lifetime_note(outcome) {
        notes.push(summary);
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
                notes.push(match g {
                    Guard::PriorVision { ancestry_low_light, prior_low_light, repeat, otherwise, exclude_darkvision } => {
                        let mut tests = vec![];
                        if *prior_low_light {
                            tests.push(if *otherwise { "you don’t already have low-light vision" } else { "you already have low-light vision" });
                        } else if *ancestry_low_light {
                            tests.push(if *otherwise { "your ancestry doesn’t give you low-light vision" } else { "your ancestry already gives you low-light vision" });
                        }
                        if *repeat {
                            tests.push(if *otherwise { "this is your first selection" } else if *ancestry_low_light {
                                "you take this feat a second time because your ancestry grants neither low-light vision nor darkvision"
                            } else { "you take this feat a second time" });
                        }
                        let exclusion = match exclude_darkvision {
                            Some(atlas_domain::DarkvisionExclusion::Ancestry) => " Your ancestry must not already grant darkvision.",
                            Some(atlas_domain::DarkvisionExclusion::Any) => " You must not already have darkvision.",
                            None => "",
                        };
                        format!("If {}.{exclusion}", tests.join(if *otherwise { " and " } else { " or " }))
                    }
                    Guard::RagingWithLowLightVision=>"Only while raging and only if you have low-light vision.".into(),
                    Guard::Raging=>"Only while raging.".into(),
                    Guard::Heritage{name,or_repeat_for:Some(prior)}=>format!("If you’re a {name} or you take this feat a second time as a {prior}."),
                    Guard::Heritage{name,or_repeat_for:None}=>format!("If you’re a {name}."),
                    Guard::Feat{name,present:true}=>format!("If you have {name}."),
                    Guard::Feat{name,present:false}=>format!("If you don’t have {name}."),
                    Guard::Witch=>"For a witch’s familiar.".into(),
                    Guard::CommonOrAccessibleLanguage=>"Choose a common language or one you have access to. You know it until your next daily preparations. It can’t qualify you for a permanent option.".into(),
                });
            }
            if let Some(feet) = c.imprecise_range_feet {
                notes.push(format!("Imprecise within {feet} feet."));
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

pub(super) fn diagnostic(
    reason: atlas_record::progression::ProficiencyIssue,
) -> Option<&'static str> {
    use atlas_record::progression::ProficiencyIssue::*;
    Some(match reason {
        Conflict => return None,
        MissingSelection => {
            "The skill choice for this benefit couldn’t be verified. Check the original description."
        }
        UnboundTarget => {
            "The skill affected by this benefit couldn’t be identified. Check the original description."
        }
        UnsupportedCondition => {
            "This proficiency has additional conditions. Check the original description."
        }
        UnsupportedEffect => "Check the original description for how this proficiency changes.",
        MissingWitness => "The source doesn’t confirm this proficiency change.",
    })
}

mod presentation;
pub(super) use presentation::{presentation, section};
mod grants;
pub(super) use grants::grant_view;

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_domain::{GrantOption, ProficiencyRank, ProficiencySubject};

    #[test]
    fn focused_substitute_names_the_only_qualifying_choice() {
        let skill = |name: &str| ProficiencySubject::Skill { name: name.into() };
        let mut p = ProficiencyOutcome::fixed(
            "/system/rules/0".into(),
            skill("Arcana"),
            ProficiencyRank::Trained,
        );
        p.selection = OutcomeSelection::Open;
        p.replacement = Some(atlas_domain::ProficiencyReplacement {
            subjects: vec![skill("Arcana"), skill("Religion")],
            scope: atlas_domain::ReplacementScope::Whole,
            condition: "you’re already trained in the selected skill".into(),
        });
        let branch = |token: &str| {
            Condition::All(vec![
                Condition::Grant(GrantExpression::Choice {
                    producer: 0,
                    option: 1,
                    value: "religion".into(),
                    label_token: Some(token.into()),
                    label: None,
                    parent: None,
                }),
                Condition::PriorRank {
                    subject: skill("Religion"),
                    comparison: GrantComparison::AtLeast,
                    rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
                },
            ])
        };
        let owner = RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap();
        let show = |p: &ProficiencyOutcome| notes(&owner, p, &Records::new());
        p.availability = Some(Condition::Any(vec![branch("PF2E.TraitDivine")]));
        assert_eq!(
            show(&p),
            [
                "If you choose Divine and you’re already trained in Religion, you can choose Arcana instead."
            ]
        );
        let expected = show(&p);
        let Condition::All(mut guards) = branch("PF2E.TraitDivine") else {
            unreachable!()
        };
        guards.reverse();
        p.availability = Some(Condition::Any(vec![Condition::All(guards)]));
        assert_eq!(show(&p), expected);
        let general =
            ["If you’re already trained in the selected skill, you can choose Arcana instead."];
        p.availability = Some(Condition::Any(vec![branch("PF2E.Unknown")]));
        assert_eq!(show(&p), general);
        p.availability = Some(Condition::Any(vec![
            branch("PF2E.TraitDivine"),
            branch("PF2E.Unknown"),
        ]));
        assert_eq!(show(&p), general);
    }

    #[test]
    fn gm_choice_does_not_offer_the_player_a_second_choice() {
        let mut p = ProficiencyOutcome::fixed(
            "/system/rules/1".into(),
            ProficiencySubject::Skill {
                name: "Nature".into(),
            },
            ProficiencyRank::Trained,
        );
        p.selection = OutcomeSelection::Open;
        p.decision = Some(ProficiencyDecision::GameMaster);
        p.restrictions = vec!["The GM chooses a skill.".into()];
        assert_eq!(
            notes(
                &RecordKey::parse("backgrounds:0123456789ABCDEF").unwrap(),
                &p,
                &Records::new()
            ),
            p.restrictions
        );
    }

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
            restriction(
                &exception("parent:granter:slug:crossblooded-evolution"),
                &Records::new()
            ),
            "Doesn’t apply if you gained this bloodline through Crossblooded Evolution."
        );
        assert_eq!(
            restriction(&exception("unknown"), &Records::new()),
            CHECK_CONDITION
        );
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
        assert!(Condition::Any(alternatives.clone()).implied_by(&outcome));
        assert!(!Condition::All(alternatives).implied_by(&outcome));
        assert!(!choice(1, 1).implied_by(&outcome));
        assert!(!choice(0, 0).implied_by(&outcome));
    }
}
