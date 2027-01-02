//! User-facing restrictions shared by both directions and embedded routes.
use super::{proficiency_rank_label, proficiency_subject_label, qualification};
use atlas_domain::GuardTest;
use atlas_domain::ProficiencyDecision;
use atlas_domain::{
    ActivationCondition as Condition, GrantComparison, OutcomeSelection, ProficiencyOutcome,
    ProficiencySubject, RecordKey, SkillGroup,
};

pub(super) fn bound_spell_note(
    owner: &RecordKey,
    input: &atlas_app_model::ProgressionSpellInputView,
    effect: &atlas_domain::Effect,
    records: &std::collections::BTreeMap<RecordKey, atlas_domain::SourceRecordSummary>,
) -> Option<String> {
    use atlas_app_model::ProgressionSpellInputView::*;
    use atlas_domain::{Advancement, Effect, SpellAdvancementEffect, SpellChange};
    let Effect::Advancement(stage) = effect else {
        return None;
    };
    let Advancement::Spell(s) = stage.as_ref() else {
        return None;
    };

    let title = |key: &RecordKey| records.get(key).map(super::record_title);
    match input {
        PreparationSource { source, .. } => {
            let SpellAdvancementEffect::Contribution { rule } = s.effect else {
                return None;
            };
            let name = title(source)?;
            Some(match rule.operation.change() {
                SpellChange::Capacity => format!(
                    "One additional slot at each archetype rank except its two highest. Prepare only spells from {name} in these slots."
                ),
                SpellChange::Preparation
                    if matches!(
                        rule.operation,
                        atlas_domain::SpellOperation::Preparation {
                            slot_rank: atlas_domain::SpellRank::Cantrip,
                            ..
                        }
                    ) =>
                {
                    format!("You can also prepare the cantrip from {name}.")
                }
                SpellChange::Preparation => format!(
                    "You can also prepare spells from {name} as divine spells in archetype slots of the appropriate rank."
                ),
                _ => return None,
            })
        }
        OtherTradition {
            source,
            spell,
            from,
            cast_as,
            ..
        } => {
            use atlas_domain::AdaptedSpell::*;
            let SpellAdvancementEffect::Adaptation { effect } = s.effect else {
                return None;
            };
            let name = title(spell)?;
            let cast_as = cast_as.as_str();
            Some(match effect {
                ChooseCantripOrFirstFromPrior => {
                    format!(
                        "Choose a cantrip or rank-1 spell from the {} list used for {name}. Cast it as {cast_as}. You can’t prepare or learn the rank-1 spell heightened or make it a signature spell.",
                        from.as_str()
                    )
                }
                ChooseOtherCantrip => format!(
                    "Choose {name} from the {} list and cast it using the {cast_as} tradition. You can change traditions when swapping or retraining.",
                    from.as_str()
                ),
                ReplaceSameRank if source == owner => {
                    format!("Replace one cantrip in your repertoire with {name}.")
                }
                PrepareAsClass if source == owner => {
                    format!("You can prepare {name} using the {cast_as} tradition.")
                }
                _ => return None,
            })
        }
        AncestryInnate {
            spell,
            source,
            receipt,
            ..
        } => {
            let spell = title(spell)?;
            let source = title(source)?;
            if let Some(award) = receipt {
                if matches!(
                    award.spell,
                    Some(atlas_domain::SpellBenefit::Innate {
                        uses: atlas_domain::InnateUses::SharedDaily,
                        ..
                    })
                ) {
                    return Some(format!(
                        "{source} lets you choose {spell} when casting. Confirm whether this counts as gaining the spell before adding it to your repertoire."
                    ));
                }
                if award.role == atlas_domain::ReceiptRole::Offer {
                    return Some(format!(
                        "If you gained {spell} through {source}, add it to your repertoire."
                    ));
                }
            }
            Some(format!("Add {spell} from {source} to your repertoire."))
        }
    }
}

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

pub(super) fn class_name(guard: &Condition) -> Option<String> {
    match guard {
        Condition::Test(GuardTest::Option {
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

pub(super) fn condition(value: &Condition, records: &Records) -> Option<String> {
    Some(match value {
        Condition::Test(GuardTest::DifferentPick { .. }) => {
            "you chose a different skill first".into()
        }
        Condition::Test(GuardTest::ClassFeatureRank {
            subject,
            rank,
            class,
        }) => format!(
            "a {}class feature grants you {} proficiency in {}",
            class.as_ref().map(|s| format!("{s} ")).unwrap_or_default(),
            proficiency_rank_label(*rank).to_lowercase(),
            proficiency_subject_label(subject)
        ),
        Condition::Test(GuardTest::PriorSelection {
            providers, value, ..
        }) => earlier_selection(providers, value, true, records)?,
        Condition::Test(GuardTest::PriorRank {
            subject,
            comparison,
            rank,
        }) => {
            let skill = proficiency_subject_label(subject);
            use atlas_domain::{
                GrantComparison::*, ProficiencyRank::Legendary, ProficiencyState::*,
            };
            let label = grants::state(*rank).to_lowercase();
            match (comparison, rank) {
                (Exact, _) | (AtMost, Untrained) | (AtLeast, Ranked(Legendary)) => {
                    format!("you’re {} in {skill}", grants::standing(*rank))
                }
                (AtLeast, _) => format!("you’re at least {label} in {skill}"),
                (AtMost, _) => format!("your rank in {skill} is {label} or lower"),
                (Above, _) => format!("your rank in {skill} is above {label}"),
                (Below, _) => format!("your rank in {skill} is below {label}"),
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
            let Condition::Test(GuardTest::PriorSelection {
                providers, value, ..
            }) = child.as_ref()
            else {
                return None;
            };
            earlier_selection(providers, value, false, records)?
        }
        Condition::Test(GuardTest::Option {
            family: atlas_domain::GrantOption::Runtime,
            value,
            ..
        }) if value == "parent:granter:slug:crossblooded-evolution" => {
            "you gained this bloodline through Crossblooded Evolution".into()
        }
        Condition::Test(GuardTest::Option {
            family: atlas_domain::GrantOption::Enhancement,
            value,
            ..
        }) if value == "automaton-lore" => "you have the Automaton Lore enhancement".into(),
        Condition::Test(GuardTest::Option { value, .. }) if value == "grants-hunt-prey" => {
            "you already have Hunt Prey".into()
        }
        Condition::Test(GuardTest::Option { value, .. }) if value == "qi-spells" => {
            "you have qi spells".into()
        }
        Condition::Test(GuardTest::Option { value, .. }) if value == "fey-influence:unicorn" => {
            "you chose the unicorn influence".into()
        }

        expr @ Condition::Test(GuardTest::Level { .. }) => {
            format!("you’re {}", qualification::outcome_guard(expr)?)
        }
        expr => qualification::outcome_guard(expr)?,
    })
}

const CHECK_CONDITION: &str = "Check the original description for when this proficiency applies.";

fn restriction(guard: &Condition, records: &Records) -> String {
    match guard {
        Condition::Not(child)
            if !matches!(
                child.as_ref(),
                Condition::Test(GuardTest::PriorSelection { .. })
            ) =>
        {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardRole {
    Availability,
    Eligibility,
    Activation,
}

/// Drop only facts already expressed by the stage or pick. Never remove
/// a child from a disjunction or from inside a negation.
fn remaining_condition(
    guard: &Condition,
    effect: &ProficiencyOutcome,
    role: GuardRole,
    earlier_pick: Option<atlas_domain::SkillPickRef>,
    covered: &grants::Coverage<'_>,
) -> Option<Condition> {
    if covered.contains(role, guard) {
        return None;
    }
    match guard {
        Condition::Test(GuardTest::Level {
            comparison: GrantComparison::AtLeast,
            level,
        }) if Some(*level) == effect.level => None,
        Condition::All(terms) => {
            let mut remaining = terms
                .iter()
                .filter_map(|term| remaining_condition(term, effect, role, earlier_pick, covered))
                .collect::<Vec<_>>();
            match remaining.len() {
                0 => None,
                1 => remaining.pop(),
                _ => Some(Condition::All(remaining)),
            }
        }
        // Binding a verified DifferentPick produces an exclusion of the
        // same member from the earlier prompt. Only this positive conjunct
        // is covered by the second pick's wording.
        Condition::Not(first)
            if role == GuardRole::Eligibility
                && matches!(
                    effect.decision,
                    Some(ProficiencyDecision::Pick {
                        position: 2,
                        count: 2
                    })
                )
                && matches!((&effect.subject, first.as_ref()),
                    (ProficiencySubject::Skill {name}, Condition::Test(GuardTest::Choice{
                        producer, option, value, parent: None, label: None, label_token: None,
                    })) if earlier_pick.is_some_and(|pick|pick.producer==*producer && pick.option==Some(*option)) && value.eq_ignore_ascii_case(name)) =>
        {
            None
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
    StartingRank,
}

/// A single acquisition test can require several existing proficiencies.
fn prior_training(test: &Condition) -> Option<String> {
    let Condition::All(terms) = test else {
        return None;
    };
    let names = terms.iter().map(|term| {
        let Condition::Test(GuardTest::PriorRank{
            subject,
            comparison: GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Trained),
        }) = term else { return None };
        Some(proficiency_subject_label(subject))
    }).collect::<Option<Vec<_>>>()?;
    (!names.is_empty()).then(|| names.join(" and "))
}

/// A named award can test one skill before the choice, even when it awards
/// a different skill. Keep the tested subject separate from the destination.
fn prior_skill_choice(p: &ProficiencyOutcome) -> Option<(&str, atlas_domain::ProficiencyRank)> {
    let Condition::Test(GuardTest::PriorRank {
        subject: ProficiencySubject::Skill { name },
        comparison: GrantComparison::AtLeast,
        rank: atlas_domain::ProficiencyState::Ranked(rank),
    }) = p.eligibility.as_ref()?
    else {
        return None;
    };
    (p.selection == OutcomeSelection::Named
        && matches!(p.subject, ProficiencySubject::Skill { .. })
        && matches!(p.lifetime, atlas_domain::GrantLifetime::Permanent)
        && p.level.is_none()
        && p.stage.is_none()
        && p.decision.is_none()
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
        Condition::Not(term) if matches!(**term, Condition::Test(GuardTest::PriorRank { .. })) => {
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
        && matches!(
            view,
            EligibilityView::Focused | EligibilityView::StartingRank
        )
        && let Some(names) = prior_training(test)
    {
        return Some(if view == EligibilityView::StartingRank {
            format!("Trained in {names}")
        } else {
            format!("Applies if you were already trained in {names} {when}.")
        });
    }
    use atlas_domain::{GrantComparison::*, ProficiencyRank::Trained, ProficiencyState::*};
    let mut requirements = Vec::new();
    for term in tests {
        let Condition::Test(GuardTest::PriorRank {
            subject,
            comparison,
            rank,
        }) = term
        else {
            return None;
        };
        if lore && !matches!(subject, ProficiencySubject::Lore { .. }) {
            return None;
        }
        let name = if automatic
            && matches!(view, EligibilityView::Schedule | EligibilityView::Award)
            && subject == &effect.subject
            && tests.len() == 1
        {
            "it".into()
        } else {
            proficiency_subject_label(subject)
        };
        let prefix = match (comparison, rank) {
            (Exact, _) | (AtMost, Untrained) => "",
            (AtLeast, Ranked(Trained)) if view == EligibilityView::StartingRank => "",
            (AtLeast, Ranked(Trained)) => "already ",
            (AtLeast, _) => "at least ",
            _ => return None,
        };
        requirements.push(format!("{prefix}{} in {name}", grants::standing(*rank)));
    }
    let requirements = requirements.join(join);
    if view == EligibilityView::StartingRank {
        let mut label = format!("{negation}{requirements}");
        label.get_mut(..1)?.make_ascii_uppercase();
        return Some(label);
    }
    let test = format!("you were {negation}{requirements} {when}");
    Some(if lore {
        format!("If {test}, you also become trained in a Lore skill of your choice.")
    } else if view == EligibilityView::Focused {
        format!("Applies if {test}.")
    } else if view == EligibilityView::Award {
        format!(
            "You become {} in {} if {test}.",
            grants::standing(Ranked(effect.rank)),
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
        [choice @ Condition::Test(GuardTest::Choice { .. }), prior]
        | [prior, choice @ Condition::Test(GuardTest::Choice { .. })] => (choice, prior),
        _ => return None,
    };
    let Condition::Test(GuardTest::PriorRank {
        subject,
        comparison: GrantComparison::AtLeast,
        rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Trained),
    }) = prior
    else {
        return None;
    };
    Some(format!(
        "{} and you’re already trained in {}",
        qualification::outcome_guard(choice)?,
        proficiency_subject_label(subject)
    ))
}

fn exact_standing(effect: &ProficiencyOutcome, guard: Option<&Condition>) -> Option<&'static str> {
    match guard? {
        Condition::Test(GuardTest::PriorRank {
            subject,
            comparison: GrantComparison::Exact,
            rank,
        }) if *subject == effect.subject => Some(grants::standing(*rank)),
        _ => None,
    }
}

fn replacement_note<'a>(
    replacement: &atlas_domain::ProficiencyReplacement,
    effect: &'a ProficiencyOutcome,
    availability: &'a Option<Condition>,
    count: u8,
    covered: &mut grants::Coverage<'a>,
) -> String {
    let when = &replacement.condition;
    let prior = exact_standing(effect, effect.eligibility.as_ref());
    if effect.selection == OutcomeSelection::Named {
        return format!(
            "If {when}, you can become {} in {} instead.",
            grants::standing(atlas_domain::ProficiencyState::Ranked(effect.rank)),
            proficiency_subject_label(&effect.subject)
        );
    }
    if let Some(test) = effect.eligibility.as_ref().filter(|_| prior.is_some()) {
        covered.express(GuardRole::Eligibility, test);
    }
    if let atlas_domain::ProficiencySubject::Skill { name } = &effect.subject {
        let selected = availability.as_ref().and_then(selected_training);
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
    context: &atlas_domain::RankContext,
    activation: &Option<Condition>,
    records: &Records,
) -> Vec<String> {
    let mut notes = outcome.restrictions.clone();
    if context.optional_choice {
        notes.push("You can decline this choice.".into());
    }
    if let Some(pair) = &outcome.with_replacement {
        notes.push(substitution_note(pair, records));
    }
    let choice = outcome.decision.as_ref();
    let name = proficiency_subject_label(&outcome.subject);
    let mut covered = grants::Coverage::default();
    if let Some(replacement) = &context.replacement {
        covered.replacement_trigger(&context.availability, replacement);
        let count = match choice {
            Some(ProficiencyDecision::Pick { count, .. }) => *count,
            _ => 1,
        };
        notes.push(replacement_note(
            replacement,
            outcome,
            &context.availability,
            count,
            &mut covered,
        ));
    }
    if let Some(stage) = &outcome.stage
        && !stage.label.is_empty()
    {
        let gates = stage
            .requires
            .iter()
            .map(|g| g.label.as_str())
            .chain([stage.label.as_str()])
            .collect::<Vec<_>>();
        notes.push(format!("Requires {}.", gates.join(" and ")));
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
    let eligibility = outcome.eligibility.as_ref().and_then(|c| {
        remaining_condition(
            c,
            outcome,
            GuardRole::Eligibility,
            context.earlier_pick,
            &covered,
        )
    });
    match (choice, eligibility.as_ref(), selected) {
        (Some(ProficiencyDecision::Pick { position, count: 2 }), guard, true)
            if matches!(outcome.subject, ProficiencySubject::SkillGroup { .. }) =>
        {
            let kind = match outcome.subject {
                ProficiencySubject::SkillGroup {
                    group: SkillGroup::UndeadLore,
                } => "type of undead",
                ProficiencySubject::SkillGroup {
                    group: SkillGroup::AnyLore,
                } => "Lore skill",
                _ => "skill",
            };
            let pick = if *position == 1 {
                "your first"
            } else {
                "a different"
            };
            notes.push(format!("Choose {pick} {kind}."));
            if let Some(guard) = guard {
                notes.push(restriction(guard, records));
            }
        }
        (Some(ProficiencyDecision::Pick { position, count: 2 }), guard, true) => {
            let slot = if *position == 1 { "first" } else { "second" };
            let mut action = if outcome.level.is_some() {
                format!("Applies if you chose {name} as your {slot} skill")
            } else {
                format!("You can choose {name} as your {slot} skill")
            };
            let prior = exact_standing(outcome, guard);
            if let Some(rank) = prior {
                action.push_str(&format!(" if you’re {rank} in it"));
            }
            if *position == 2 {
                action.push_str(if prior.is_some() || outcome.level.is_some() {
                    " and chose a different skill first"
                } else {
                    " if you chose a different skill first"
                });
            }
            notes.push(format!("{action}."));
            if let Some(guard) = guard
                && prior.is_none()
            {
                notes.push(restriction(guard, records));
            }
        }
        (
            Some(ProficiencyDecision::LoreAlternative {
                restriction: alternative,
            }),
            guard,
            _,
        ) => {
            notes.push(format!("Choose {name} or {alternative}."));
            if let Some(test) = guard {
                notes.push(restriction(test, records));
            }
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
            Some(Condition::Test(GuardTest::PriorRank {
                subject: atlas_domain::ProficiencySubject::Skill { name: skill },
                comparison: GrantComparison::Exact,
                rank,
            })),
            true,
        ) if skill.eq_ignore_ascii_case(&name) => {
            let prior = grants::standing(*rank);
            notes.push(format!("You can choose {name} if you’re {prior} in it."));
        }
        (
            _,
            Some(Condition::Test(GuardTest::PriorRank {
                subject,
                comparison: GrantComparison::Exact,
                rank: atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Expert),
            })),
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
                    if context.replacement.is_none()
                        && let Some(test) = prior_skill_choice(outcome)
                    {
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
        (_, None, true) if context.replacement.is_some() => {}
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
    for (role, guard) in [
        (GuardRole::Availability, &context.availability),
        (GuardRole::Activation, activation),
    ] {
        if let Some(other) = guard
            .as_ref()
            .and_then(|g| remaining_condition(g, outcome, role, context.earlier_pick, &covered))
        {
            notes.push(restriction(&other, records));
        }
    }
    if let Some(summary) = lifetime_note(outcome) {
        notes.push(summary);
    }
    notes
}

use atlas_domain::{
    Advancement, Capability, CapabilityGuard as Guard, ChangeOperation as Operation, Contributor,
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

pub(super) fn deferred_notes(earlier: &Contributor, producer: Option<&str>) -> Vec<String> {
    use atlas_domain::DeferredGrantScope::*;
    let name = producer.unwrap_or("the earlier selection");
    vec![match earlier.scope {
        PsychicFirstCantrip => format!("If you select {name} at dedication."),
        DifferentMind => format!("Only if your conscious mind is different from {name}."),
        PsychicDedication => format!("With {name} selected at Psychic Dedication."),
        ThirdImplement => format!("Applies if {name} is your third implement."),
        RemainingImplement => {
            format!("Applies if {name} is the implement that doesn't yet have its adept benefit.")
        }
        _ => format!("Applies if you previously gained {name}."),
    }]
}

pub(super) fn tradition_source(source: atlas_domain::ClassTraditionSource) -> &'static str {
    use atlas_domain::ClassTraditionSource::*;
    match source {
        Bloodline => "bloodline",
        Patron => "patron",
        Eidolon => "eidolon",
    }
}

/// A feature has a single list determined by an earlier option. Keep that
/// instruction with the feature and on isolated edges. Incoming visits
/// need the exact tradition as well because they mix different providers.
pub(super) fn list_instruction(source: atlas_domain::ClassTraditionSource) -> String {
    format!(
        "Your {} determines which spell list you use.",
        tradition_source(source)
    )
}

fn spell_change_label(rule: atlas_domain::SpellContribution) -> &'static str {
    use atlas_domain::{FocusRefill, PointRecovery, SpellDuration as Duration, SpellOperation::*};
    match rule.operation {
        TemporaryPoints { .. } => "Temporary Focus Point",
        RefillPool {
            method: FocusRefill::RefocusWithBond,
        } => "Refocus with your bonded item",
        RefillPool {
            method: FocusRefill::Refocus,
        } => "Refocus to refill your pool",
        RefillPool {
            method: FocusRefill::DailyRefill,
        } => "Refill during daily preparations",
        RefillPool { .. } => "Refill your focus pool",
        RecoverPoints {
            method: PointRecovery::RefocusAfterSpending,
            ..
        } => "Recover spent Focus Points when you Refocus",
        Refocus => "Refocus",
        PermitRecovery | RecoverPoints { .. } => "Focus Point recovery",
        PoolBySpells { .. } => "Focus pool maximum",
        PoolByApparitions { .. } => "Focus pool",
        StartPool { .. } | StartWithRefocus { .. } => "Start a focus pool",
        IncreasePool { .. } => "Increase your focus pool",
        op if op.change() == atlas_domain::SpellChange::Casting => match rule.duration {
            Duration::UntilEndOfNextTurn => "Cast before your next turn ends",
            Duration::UntilRestored => "Cast until restored",
            _ => "Spellcasting benefit",
        },
        _ => "Spellcasting benefit",
    }
}

pub(super) fn change_notes(
    effect: &Advancement,
    condition: Option<&atlas_domain::ActivationCondition>,
    provider_view: bool,
) -> (&'static str, Vec<String>) {
    let mut notes = vec![];
    let verb = match effect {
        Advancement::Capability(c) => {
            if let Some(atlas_domain::Condition::Test(atlas_domain::GuardTest::Capability {
                test: g,
            })) = condition
            {
                notes.push(match g {
                    Guard::PriorVision {
                        ancestry_low_light,
                        prior_low_light,
                        repeat,
                        otherwise,
                        exclude_darkvision,
                    } => {
                        let mut tests = vec![];
                        if *prior_low_light {
                            tests.push(if *otherwise {
                                "you don’t already have low-light vision"
                            } else {
                                "you already have low-light vision"
                            });
                        } else if *ancestry_low_light {
                            tests.push(if *otherwise { "your ancestry doesn’t give you low-light vision" } else { "your ancestry already gives you low-light vision" });
                        }
                        if *repeat {
                            tests.push(if *otherwise {
                                "this is your first selection"
                            } else if *ancestry_low_light {
                                "you take this feat a second time because your ancestry grants neither low-light vision nor darkvision"
                            } else {
                                "you take this feat a second time"
                            });
                        }
                        let exclusion = match exclude_darkvision {
                            Some(atlas_domain::DarkvisionExclusion::Ancestry) => " Your ancestry must not already grant darkvision.",
                            Some(atlas_domain::DarkvisionExclusion::Any) => " You must not already have darkvision.",
                            None => "",
                        };
                        format!(
                            "If {}.{exclusion}",
                            tests.join(if *otherwise { " and " } else { " or " })
                        )
                    }
                    Guard::ClassTradition { source, .. } if provider_view => {
                        list_instruction(*source)
                    }
                    Guard::ClassTradition { source, tradition } => {
                        format!("If your {} gives you the {} tradition.", tradition_source(*source), tradition.as_str())
                    }
                    Guard::Restriction { text } => text.clone(),
                    Guard::Heritage {
                        name,
                        or_repeat_for: Some(prior),
                    } => format!("If you’re a {name} or you take this feat a second time as a {prior}."),
                    Guard::Heritage {
                        name,
                        or_repeat_for: None,
                    } => format!("If you’re a {name}."),
                    Guard::Feat {
                        name,
                        present: true,
                    } => format!("If you have {name}."),
                    Guard::Feat {
                        name,
                        present: false,
                    } => format!("If you don’t have {name}."),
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
                Operation::Grant if matches!(c.target, Capability::SpellList { .. }) => {
                    if condition.is_some() {
                        "Conditionally grants list access"
                    } else {
                        "Grants list access"
                    }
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
                Spell::Contribution { .. }
                | Spell::FontSlots { .. }
                | Spell::PrepareCantrips { .. } => s.written.clone(),
                Spell::SlotCapacity {
                    increase: 1,
                    except_highest_ranks: 2,
                } if (s.mode == Some(atlas_domain::CastingMode::Repertoire)
                    && s.archetype.is_some())
                    || matches!(
                        condition,
                        Some(atlas_domain::Condition::Test(
                            atlas_domain::GuardTest::Capability {
                                test: atlas_domain::CapabilityGuard::ClassTradition {
                                    source: atlas_domain::ClassTraditionSource::Patron,
                                    ..
                                }
                            }
                        ))
                    ) =>
                {
                    "Gain one additional slot at each archetype rank except the two highest.".into()
                }
                Spell::HeightenCantrips
                | Spell::PrepareKnown { .. }
                | Spell::PrepareFromList
                | Spell::LearnInto { .. }
                | Spell::SwapOnLearning { .. }
                | Spell::RetrainRepertoire { .. }
                | Spell::LearnHeightenedUnlessSignature
                | Spell::SignaturePerRank
                | Spell::ReassignSignatureAtSameRank
                | Spell::Adaptation { .. }
                | Spell::SpellbookAdditions { .. }
                | Spell::RepertoireAdditions { .. }
                | Spell::RankAdditions { .. }
                | Spell::SlotCapacity { .. }
                | Spell::UnresolvedSchedule => s.written.clone(),
                Spell::SpellSlot { rank, count } => format!("{count} rank-{rank} spell slot."),
                Spell::SignatureSpell { ordinal } => match ordinal {
                    1 => "Choose your first signature spell from this repertoire.".into(),
                    2 => "Choose your second signature spell from this repertoire.".into(),
                    3 => "Choose your third signature spell from this repertoire.".into(),
                    _ => s.written.clone(),
                },
            };
            notes.push(note);
            if let Some(source) = &s.journal {
                notes.push(source.heading.clone());
            }
            match s.effect {
                Spell::Contribution { rule } => spell_change_label(rule),
                Spell::FontSlots { .. } => "Restricted slots",
                _ => "Spellcasting benefit",
            }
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
pub(super) mod spells;
pub(super) use presentation::{presentation, section};
mod grants;
pub(super) use grants::{RankBlock, grant_view};

#[cfg(test)]
pub(super) mod tests;
