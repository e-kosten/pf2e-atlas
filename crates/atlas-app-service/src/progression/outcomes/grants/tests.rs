use super::tables::{Ranges, bundled_options};
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition, GrantOption, OutcomeSelection, OutcomeTiming, OutcomeTrigger,
    ProficiencyBranch, ProficiencyRank,
};

fn feat() -> RecordKey {
    RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap()
}

fn award(name: &str, selection: OutcomeSelection) -> ProficiencyBranch {
    subject_award(Subject::Skill { name: name.into() }, selection)
}

fn subject_award(subject: Subject, selection: OutcomeSelection) -> ProficiencyBranch {
    let mut effect = Effect::fixed("/system/rules/1".into(), subject, ProficiencyRank::Trained);
    effect.selection = selection;
    ProficiencyBranch {
        effect,
        timing: OutcomeTiming {
            trigger: OutcomeTrigger::Acquisition,
            earliest_level: None,
        },
    }
}
fn choice(picks: u8, effects: Vec<ProficiencyBranch>) -> Alternative {
    Alternative {
        picks,
        distinct: false,
        effects,
        replacement: None,
    }
}
fn wording(group: &Alternative, table: bool) -> (Option<String>, Vec<String>) {
    let (text, covered) = summary(&feat(), group, table)
        .map(|rendered| (Some(rendered.value), rendered.covered))
        .unwrap_or_default();
    (
        text,
        describe_conditions(&feat(), group, table, &covered, &Default::default()),
    )
}

fn feature(name: &str) -> Guard {
    ActivationCondition::Test(GuardTest::Option {
        family: GrantOption::Feature,
        value: name.into(),
        producer: None,
        label_token: None,
    })
}

#[test]
fn position_assignments_require_matching_domains_and_keep_other_guards() {
    let mut mixed = choice(2, vec![]);
    mixed.distinct = true;
    for (position, rank) in [(2, ProficiencyRank::Expert), (1, ProficiencyRank::Master)] {
        for skill in ["Society", "Crafting"] {
            let mut b = award(skill, OutcomeSelection::Named);
            let p = &mut b.effect;
            p.rank = rank;
            p.decision = Some(Decision::Pick { position, count: 2 });
            p.change = atlas_domain::ProficiencyChange::IncreaseOne;
            p.eligibility = Some(Guard::Test(GuardTest::PriorRank {
                subject: p.subject.clone(),
                comparison: GrantComparison::Exact,
                rank: rank.preceding(),
            }));
            p.activation = Some(feature("vindicator"));
            mixed.effects.push(b);
        }
    }
    assert_eq!(
        assigned_increases(&mixed).map(|r| r.value).as_deref(),
        Some(
            "Choose from Crafting and Society. Increase one trained skill to expert and a different expert skill to master."
        )
    );
    assert_eq!(
        describe_conditions(
            &feat(),
            &mixed,
            false,
            &assigned_increases(&mixed).unwrap().covered,
            &Default::default()
        )
        .len(),
        1
    );
    mixed.effects.pop();
    assert_eq!(
        assigned_increases(&mixed).unwrap().value,
        "Choose two different skills. Increase one expert skill to master (Society). Increase one trained skill to expert (Crafting, Society)."
    );
    assert!(transitions(&mixed).is_none());
    mixed.effects.push(award("Nature", OutcomeSelection::Fixed));
    assert!(
        assigned_increases(&mixed)
            .unwrap()
            .value
            .starts_with("Become trained in Nature. Choose two different skills.")
    );
}
#[test]
fn fixed_awards_survive_open_picks_in_either_order() {
    let mut pair = choice(2, vec![award("Nature", OutcomeSelection::Fixed)]);
    pair.distinct = true;
    for position in [1, 2] {
        let mut b = award("Athletics", OutcomeSelection::Open);
        b.effect.members.push(atlas_domain::SkillBinding {
            name: format!("Option {position}"),
            option: None,
        });
        b.effect.subject = Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnySkill,
        };
        b.effect.decision = Some(Decision::Pick { position, count: 2 });
        pair.effects.push(b);
    }
    for _ in 0..2 {
        assert_eq!(
            wording(&pair, false).0.unwrap(),
            "Become trained in Nature. Become trained in two different skills."
        );
        pair.effects.reverse();
    }
    pair.effects.retain(|b| b.effect.pick().is_some());
    pair.replacement = Some(atlas_domain::ProficiencyReplacement {
        condition: "you qualify".into(),
        subjects: vec![pair.effects[0].effect.subject.clone()],
        scope: atlas_domain::ReplacementScope::Whole,
    });
    let note = replacement_summary(&pair).unwrap().value;
    assert!(note.find("Option 1").unwrap() < note.find("Option 2").unwrap());
}
#[test]
fn incomplete_membership_does_not_create_an_exclusion() {
    let mut b = award("Athletics", OutcomeSelection::Open);
    b.effect.members.push(atlas_domain::SkillBinding {
        name: "Athletics".into(),
        option: Some(0),
    });
    b.effect.subject = Subject::SkillGroup {
        group: atlas_domain::SkillGroup::AnySkill,
    };
    let mut group = choice(1, vec![b]);
    assert!(wording(&group, false).1.is_empty());
    group.effects[0]
        .effect
        .restrictions
        .push("Choose a physical skill.".into());
    assert_eq!(wording(&group, false).1, ["Choose a physical skill."]);
}

#[test]
fn simultaneous_awards_preserve_the_scope_of_a_named_choice() {
    use OutcomeSelection::{Fixed, Named};
    let fixed = choice(0, vec![award("Arcana", Fixed), award("Diplomacy", Fixed)]);
    assert_eq!(wording(&fixed, false).0, None);
    let mixed = choice(
        1,
        vec![
            award("Nature", Named),
            award("Survival", Fixed),
            award("Occultism", Named),
        ],
    );
    assert_eq!(
        wording(&mixed, false).0.as_deref(),
        Some("Become trained in Survival and either Nature or Occultism.")
    );
    let mut pair = choice(
        2,
        vec![
            award("Nature", Named),
            award("Medicine", Named),
            award("Arcana", Named),
        ],
    );
    assert_eq!(
        wording(&pair, false).0.as_deref(),
        Some("Choose two skills.")
    );
    pair.distinct = true;
    assert_eq!(
        wording(&pair, false).0.as_deref(),
        Some("Choose two different skills.")
    );
}

#[test]
fn an_increase_names_the_input_rank_for_both_required_and_selected_skills() {
    use OutcomeSelection::{Fixed, Named};
    let mut mixed = choice(
        1,
        vec![
            award("Medicine", Named),
            award("Deception", Fixed),
            award("Survival", Named),
        ],
    );
    for branch in &mut mixed.effects {
        branch.effect.rank = ProficiencyRank::Expert;
        branch.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
        branch.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
            subject: branch.effect.subject.clone(),
            comparison: GrantComparison::Exact,
            rank: ProficiencyRank::Expert.preceding(),
        }));
    }
    let (text, notes) = wording(&mixed, false);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        text.as_deref(),
        Some(
            "Increase your proficiency in Deception and either Medicine or Survival from trained to expert."
        )
    );
    // An independent activation and a check on a different skill both survive.
    mixed.effects[0].effect.activation = Some(feature("divine-defense"));
    if let Some(Guard::Test(GuardTest::PriorRank { subject, .. })) =
        &mut mixed.effects[2].effect.eligibility
    {
        *subject = Subject::Skill {
            name: "Nature".into(),
        };
    }
    let notes = wording(&mixed, false).1;
    assert_eq!(notes.len(), 2);
    assert!(notes[0].contains("Divine Defense"));
    assert!(notes[1].contains("Nature"));
}

fn inherited_track(start: Option<u8>, name: &str) -> Vec<ProficiencyBranch> {
    use ProficiencyRank::{Expert, Legendary, Master, Trained};
    [
        (None, Trained),
        (Some(3), Expert),
        (Some(7), Master),
        (Some(15), Legendary),
    ]
    .into_iter()
    .map(|(level, rank)| {
        let mut branch = award(name, OutcomeSelection::Fixed);
        branch.effect.subject = Subject::Lore { name: name.into() };
        branch.effect.level = level;
        branch.effect.rank = rank;
        if level.is_some() {
            branch.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
        }
        branch.timing = OutcomeTiming {
            earliest_level: start.max(level),
            trigger: if level > start {
                OutcomeTrigger::Level
            } else {
                OutcomeTrigger::Acquisition
            },
        };
        branch
    })
    .collect()
}

fn project_ranges(group: &Alternative) -> Option<Ranges> {
    let routes = Routes(
        group
            .effects
            .iter()
            .enumerate()
            .map(|(i, _)| Some(i.to_string()))
            .collect(),
    );
    effective_ranks(group, &routes)
}

#[test]
fn inherited_intervals_start_at_acquisition_and_link_to_the_resulting_rank() {
    for (level, first, rank, folded) in [
        (2, "2", "Trained", 0),
        (3, "3–6", "Expert", 1),
        (4, "4–6", "Expert", 1),
        (7, "7–14", "Master", 2),
        (8, "8–14", "Master", 2),
        (15, "15+", "Legendary", 3),
        (16, "16+", "Legendary", 3),
    ] {
        let group = choice(0, inherited_track(Some(level), "Hunting Lore"));
        let ranges = project_ranges(&group).unwrap();
        assert_eq!(ranges.subject.as_deref(), Some("Hunting Lore"));
        assert_eq!(ranges.table.columns, ["Character level", "Rank"]);
        assert_eq!(ranges.table.rows.len(), 4 - folded);
        assert_eq!(
            ranges.folded_routes,
            (0..folded).map(|i| i.to_string()).collect::<Vec<_>>()
        );
        let cells = &ranges.table.rows[0].cells;
        assert_eq!(cells[0].text, first);
        assert_eq!(cells[1].text, rank);
        assert_eq!(cells[1].route_id, Some(folded.to_string()));
        assert_eq!(ranges.table.rows.last().unwrap().cells[1].text, "Legendary");
    }
}

#[test]
fn inherited_schedules_keep_options_distinct_and_require_comparable_stages() {
    assert!(project_ranges(&choice(0, inherited_track(None, "Lore"))).is_none());
    let mut group = choice(1, vec![]);
    for (i, name) in ["Hunting Lore", "Sailing Lore"].into_iter().enumerate() {
        group.effects.extend(
            inherited_track(Some(4), name)
                .into_iter()
                .map(|mut branch| {
                    branch.effect.option = Some(i);
                    branch.effect.selection = OutcomeSelection::Named;
                    branch
                }),
        );
    }
    let ranges = project_ranges(&group).unwrap();
    assert_eq!(ranges.subject, None);
    assert_eq!(
        ranges.table.columns,
        ["Character level", "Hunting Lore", "Sailing Lore"]
    );
    assert_eq!(ranges.folded_routes, ["0", "4"]);
    assert_eq!(ranges.table.rows[0].cells[2].route_id.as_deref(), Some("5"));
    group.effects[6].effect.activation = Some(feature("conditional"));
    assert!(project_ranges(&group).is_none());
    group.effects[6].effect.activation = None;
    group.effects[6].effect.option = Some(0);
    assert!(project_ranges(&group).is_none());
    group.effects[6].effect.option = Some(1);
    group.effects[6].timing.earliest_level = Some(8);
    assert!(project_ranges(&group).is_none());
}

#[test]
fn a_later_confirmation_does_not_split_an_uninterrupted_rank() {
    let mut group = choice(0, inherited_track(Some(4), "Hunting Lore"));
    let mut repeated = group.effects[1].clone();
    repeated.effect.level = Some(5);
    repeated.effect.change = atlas_domain::ProficiencyChange::GrantMinimum;
    repeated.timing = OutcomeTiming {
        trigger: OutcomeTrigger::Level,
        earliest_level: Some(5),
    };
    group.effects.insert(2, repeated);
    let ranges = project_ranges(&group).unwrap();
    assert_eq!(ranges.folded_routes, ["0", "2"]);
    assert_eq!(ranges.table.rows[0].cells[0].text, "4–6");
}

#[test]
fn named_choices_share_an_acquisition_test_on_the_original_skill() {
    let effects = ["Deception", "Stealth"].map(|name| {
        let mut branch = award(name, OutcomeSelection::Named);
        branch.effect.rank = ProficiencyRank::Expert;
        branch.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
            subject: Subject::Skill {
                name: "Deception".into(),
            },
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
        }));
        branch
    });
    let mut group = choice(1, effects.into());
    let when = "If you were already trained in Deception when you took this feat";
    assert_eq!(
        prior_choice_summary(&feat(), &group).unwrap(),
        format!("{when}, choose Deception or Stealth to become an expert in.")
    );
    assert!(wording(&group, false).1.is_empty());
    for branch in &group.effects {
        let focused = super::super::notes(&feat(), &branch.effect, &Default::default());
        let name = subject(&branch.effect.subject);
        assert_eq!(focused, [format!("{when}, you can choose {name}.")]);
    }

    let mut temporary = group.clone();
    temporary.effects[1].effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    assert!(prior_choice_summary(&feat(), &temporary).is_none());
    group.effects[1].effect.eligibility = None;
    assert!(prior_choice_summary(&feat(), &group).is_none());
}

#[test]
fn prior_rank_applies_to_the_selected_skill_unless_a_different_subject_is_bound() {
    let mut skill = award("Deception", OutcomeSelection::Open);
    skill.effect.subject = Subject::SkillGroup {
        group: atlas_domain::SkillGroup::AnySkill,
    };
    skill.effect.rank = ProficiencyRank::Legendary;
    skill.effect.members.push(atlas_domain::SkillBinding {
        name: "Deception".into(),
        option: None,
    });
    for (comparison, qualifier) in [
        (GrantComparison::Exact, "you’re a master in"),
        (
            GrantComparison::AtLeast,
            "where your rank is master or higher",
        ),
        (
            GrantComparison::AtMost,
            "where your rank is master or lower",
        ),
    ] {
        skill.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
            subject: skill.effect.subject.clone(),
            comparison,
            rank: ProficiencyState::Ranked(ProficiencyRank::Master),
        }));
        let group = choice(1, vec![skill.clone()]);
        assert_eq!(
            wording(&group, false).0.unwrap(),
            format!("Become legendary in one skill {qualifier}.")
        );
        assert!(wording(&group, false).1.is_empty());
        let concrete = skill.outcomes().next().unwrap();
        let text = super::super::notes(&feat(), &concrete, &Default::default()).join(" ");
        assert!(
            text.contains("Deception") && text.contains("master"),
            "{text}"
        );
    }
    skill.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
        subject: Subject::Skill {
            name: "Arcana".into(),
        },
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    }));
    let group = choice(1, vec![skill]);
    assert_eq!(
        wording(&group, false).0.as_deref(),
        Some("Become legendary in one skill.")
    );
    let notes = wording(&group, false).1;
    assert_eq!(notes, ["Applies if you’re at least trained in Arcana."]);
}

#[test]
fn joint_options_keep_all_routes_including_a_skill_shared_by_both_options() {
    let mut group = choice(1, vec![]);
    for (option, label, lore) in [(0, "First", "Cave Lore"), (1, "Second", "Sailing Lore")] {
        for subject in [
            Subject::Skill {
                name: "Nature".into(),
            },
            Subject::Lore { name: lore.into() },
        ] {
            let mut row = award("Nature", OutcomeSelection::Named);
            row.effect.subject = subject;
            row.effect.producer = Some(2);
            row.effect.option = Some(option);
            row.effect.decision = Some(Decision::OptionLabel {
                token: label.into(),
                tradition: None,
            });
            group.effects.push(row);
        }
    }
    let routes = Routes(
        group
            .effects
            .iter()
            .enumerate()
            .map(|(i, _)| Some(i.to_string()))
            .collect(),
    );
    let table = options(&group, &routes).unwrap();
    assert_eq!(table.columns, ["Choice", "Trained skill", "Trained Lore"]);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[1].cells[0].text, "Second");
    assert_eq!(table.rows[1].cells[1].route_id.as_deref(), Some("2"));
    assert_eq!(table.rows[1].cells[2].text, "Sailing Lore");
    group.effects[2].effect.producer = Some(3);
    assert!(bundled_options(&group, &Routes(vec![])).is_none());
}

#[test]
fn a_replacement_preserves_the_trigger_on_the_original_skill_once() {
    let arcana = Subject::Skill {
        name: "Arcana".into(),
    };
    let mut other = award("Deception", OutcomeSelection::Open);
    other.effect.subject = Subject::SkillGroup {
        group: atlas_domain::SkillGroup::AnySkill,
    };
    other.effect.availability = Some(Guard::Test(GuardTest::PriorRank {
        subject: arcana.clone(),
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    }));
    other.effect.members.push(atlas_domain::SkillBinding {
        name: "Deception".into(),
        option: None,
    });
    let mut group = choice(1, vec![other]);
    group.replacement = Some(atlas_domain::ProficiencyReplacement {
        scope: atlas_domain::ReplacementScope::Whole,
        subjects: vec![arcana],
        condition: "you’re already trained in Arcana".into(),
    });
    assert_eq!(
        replacement_summary(&group).map(|r| r.value).as_deref(),
        Some("If you’re already trained in Arcana, become trained in another skill instead.")
    );
    let mut bound = group.effects[0].outcomes().next().unwrap();
    bound.replacement = group.replacement;
    assert_eq!(
        super::super::notes(&feat(), &bound, &Default::default()),
        ["If you’re already trained in Arcana, you can choose Deception instead."]
    );
}

#[test]
fn a_source_restriction_supplies_the_choice_on_both_sides() {
    let mut group = choice(
        1,
        vec![
            award("Arcana", OutcomeSelection::Named),
            award("Nature", OutcomeSelection::Named),
        ],
    );
    let restriction = "Use the skill associated with your tradition.";
    for branch in &mut group.effects {
        branch.effect.restrictions.push(restriction.into());
        assert_eq!(
            super::super::notes(&feat(), &branch.effect, &Default::default()),
            [restriction]
        );
    }
    assert_eq!(wording(&group, false).0, None);
    assert_eq!(wording(&group, false).1, [restriction]);
}

#[test]
fn repeated_destinations_retain_both_gates_and_their_independent_levels() {
    let mut one = award("Arcana", OutcomeSelection::Fixed);
    one.effect.level = Some(13);
    let minimum = ActivationCondition::Test(GuardTest::Level {
        level: 13,
        comparison: GrantComparison::AtLeast,
    });
    one.effect.activation = Some(Guard::All(vec![minimum.clone(), feature("divine-defense")]));
    let mut two = one.clone();
    two.effect.level = Some(15);
    two.effect.activation = Some(feature("vindicator"));
    let group = choice(0, vec![one.clone(), two]);
    let notes = wording(&group, false).1;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].matches("13").count(), 1);
    assert!(notes[0].contains("Divine Defense"));
    assert!(notes[1].contains("15") && notes[1].contains("Vindicator"));
    let reverse = super::super::notes(&feat(), &one.effect, &Default::default()).join(" ");
    assert!(!reverse.contains("13") && reverse.contains("Divine Defense"));
    for guard in [
        Guard::Any(vec![minimum.clone(), feature("divine-defense")]),
        Guard::Not(Box::new(minimum)),
    ] {
        assert_eq!(
            super::super::remaining_condition(
                &guard,
                &one.effect,
                GuardRole::Activation,
                &Coverage::default()
            ),
            Some(guard)
        );
    }
}

#[test]
fn eligibility_never_masks_an_independent_activation() {
    let mut named = award("Religion", OutcomeSelection::Named);
    named.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
        subject: named.effect.subject.clone(),
        comparison: GrantComparison::Exact,
        rank: ProficiencyState::Untrained,
    }));
    named.effect.activation = Some(feature("divine-defense"));
    let notes = wording(&choice(1, vec![named]), false).1.join(" ");
    assert!(notes.contains("untrained") && notes.contains("Divine Defense"));
}
#[test]
fn separate_initial_options_identify_the_resulting_rank() {
    let subject = Subject::Skill {
        name: "Society".into(),
    };
    let mut base = subject_award(subject.clone(), OutcomeSelection::Automatic);
    base.effect.producer = Some(0);
    base.effect.option = Some(0);
    base.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
        subject: subject.clone(),
        comparison: GrantComparison::AtMost,
        rank: ProficiencyState::Untrained,
    }));
    let mut upgrade = base.clone();
    upgrade.effect.rank = ProficiencyRank::Expert;
    upgrade.effect.option = Some(1);
    upgrade.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
        subject,
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    }));
    let group = choice(0, vec![base, upgrade]);
    assert_eq!(
        wording(&group, false).1,
        [
            "You become trained in Society if you were untrained in it when you took the feat.",
            "You become an expert in Society if you were already trained in it when you took the feat."
        ]
    );
}

#[test]
fn class_feature_training_keeps_the_acquisition_test_and_later_trigger_separate() {
    use atlas_domain::ClassProficiency::{Heavy, Light, Medium};
    let category = |category| Subject::ClassCategory { category };
    let mut p = Effect::fixed(
        "/system/description/value".into(),
        category(Heavy),
        ProficiencyRank::Expert,
    );
    p.selection = OutcomeSelection::Automatic;
    let prior = Guard::All(
        [Light, Medium]
            .map(|category| {
                Guard::Test(GuardTest::PriorRank {
                    subject: Subject::ClassCategory { category },
                    comparison: GrantComparison::AtLeast,
                    rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
                })
            })
            .into(),
    );
    assert_eq!(
        super::super::prior_training(&prior).as_deref(),
        Some("light armor and medium armor")
    );
    p.eligibility = Some(prior);
    p.activation = Some(Guard::Test(GuardTest::ClassFeatureRank {
        class: None,
        subject: category(Light),
        rank: ProficiencyRank::Expert,
    }));
    assert_eq!(
        super::super::notes(&feat(), &p, &Default::default()),
        [
            "Applies if you were already trained in light armor and medium armor when you took the feat.",
            "Applies if a class feature grants you expert proficiency in light armor."
        ]
    );
}

#[test]
fn eligibility_once_per_option_keeps_later_activation_and_focused_requirement() {
    use atlas_domain::ClassProficiency::{Heavy, Light, Medium};
    let category = |category| Subject::ClassCategory { category };
    let prior = |category_id, rank| {
        Guard::Test(GuardTest::PriorRank {
            subject: category(category_id),
            comparison: if rank == ProficiencyState::Untrained {
                GrantComparison::Exact
            } else {
                GrantComparison::AtLeast
            },
            rank,
        })
    };
    let trained = |s| prior(s, ProficiencyState::Ranked(ProficiencyRank::Trained));
    let untrained = |s| prior(s, ProficiencyState::Untrained);
    let mut group = choice(0, vec![]);
    for (option, (armor, eligibility)) in [
        (Light, untrained(Light)),
        (Medium, Guard::All(vec![trained(Light), untrained(Medium)])),
        (Heavy, Guard::All(vec![trained(Light), trained(Medium)])),
    ]
    .into_iter()
    .enumerate()
    {
        let mut start = subject_award(category(armor), OutcomeSelection::Automatic);
        start.effect.producer = Some(0);
        start.effect.option = Some(option);
        start.effect.eligibility = Some(eligibility);
        let mut later = start.clone();
        later.effect.level = Some(13);
        later.effect.rank = ProficiencyRank::Expert;
        later.timing = OutcomeTiming {
            trigger: OutcomeTrigger::Level,
            earliest_level: Some(13),
        };
        if option == 0 {
            later.effect.activation = Some(feature("divine-defense"));
        }
        group.effects.extend([start, later]);
    }
    let routes = Routes(
        group
            .effects
            .iter()
            .enumerate()
            .map(|(i, _)| Some(i.to_string()))
            .collect(),
    );
    let rendered = armor_options(&feat(), &group, &routes).unwrap();
    let table = rendered.value;
    assert_eq!(
        table.columns,
        ["Starting proficiency", "Armor", "When acquired", "Level 13"]
    );
    assert_eq!(
        table
            .rows
            .iter()
            .map(|r| r.cells[1].text.as_str())
            .collect::<Vec<_>>(),
        ["light armor", "medium armor", "heavy armor"]
    );
    for (i, row) in table.rows.iter().enumerate() {
        assert_eq!(row.cells[2].text, "Trained");
        assert_eq!(row.cells[2].route_id, Some((2 * i).to_string()));
        assert_eq!(row.cells[3].text, "Expert");
        assert_eq!(row.cells[3].route_id, Some((2 * i + 1).to_string()));
    }
    assert!(
        table.rows[0].cells[0]
            .text
            .contains("Untrained in light armor")
    );
    assert!(
        table.rows[1].cells[0]
            .text
            .contains("untrained in medium armor")
    );
    assert_eq!(
        table.rows[2].cells[0].text,
        "Trained in light armor and medium armor"
    );
    let mut unrelated = group.clone();
    unrelated.effects[1].effect.eligibility = None;
    assert!(armor_options(&feat(), &unrelated, &routes).is_none());
    unrelated = group.clone();
    unrelated.effects[1].effect.level = Some(12);
    assert!(armor_options(&feat(), &unrelated, &routes).is_none());
    let projected = describe_conditions(
        &feat(),
        &group,
        true,
        &rendered.covered,
        &Default::default(),
    );
    assert_eq!(projected.len(), 1);
    assert!(projected[0].contains("Divine Defense"));
    let notes = wording(&group, true).1;
    assert_eq!(notes.len(), 4, "{notes:?}");
    assert_eq!(
        notes
            .iter()
            .filter(|s| s.contains("when you took the feat"))
            .count(),
        3
    );
    assert!(
        notes
            .iter()
            .any(|s| s.contains("Expert in light armor") && s.contains("Divine Defense"))
    );
    assert!(notes.iter().any(|s| s.contains("heavy armor")
        && s.contains("light armor")
        && s.contains("medium armor")));
    let reverse = super::super::notes(&feat(), &group.effects[1].effect, &Default::default());
    assert_eq!(
        reverse[0],
        "Applies if you were untrained in light armor when you took the feat."
    );
    assert!(reverse[1].contains("Divine Defense"));

    // Acquiring a second instance of the grant at or above the threshold
    // still determines the option only once.
    for start in [1, 13, 15] {
        for b in &mut group.effects {
            b.timing.earliest_level = Some(start.max(b.effect.level.unwrap_or_default()));
            b.timing.trigger = if b.effect.level.is_some_and(|l| l > start) {
                OutcomeTrigger::Level
            } else {
                OutcomeTrigger::Acquisition
            };
        }
        assert_eq!(wording(&group, true).1, notes);
    }
}

#[test]
fn symbolic_lore_preserves_the_earlier_qualification_and_replacement_domain() {
    let mut lore = subject_award(
        Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        },
        OutcomeSelection::Open,
    );
    lore.effect.eligibility = Some(Guard::Test(GuardTest::PriorRank {
        subject: Subject::Lore {
            name: "Warfare Lore".into(),
        },
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    }));
    let group = choice(1, vec![lore.clone()]);
    let provider = wording(&group, false).1;
    assert_eq!(
        provider,
        [
            "If you were already trained in Warfare Lore when you took the feat, you also become trained in a Lore skill of your choice."
        ]
    );
    assert_eq!(
        super::super::notes(&feat(), &lore.effect, &Default::default()),
        provider
    );
    lore.effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    let daily = super::super::notes(&feat(), &lore.effect, &Default::default()).join(" ");
    assert!(!daily.contains("when you took the feat"));
    assert!(daily.contains("daily preparations"));
    lore.effect.lifetime = atlas_domain::GrantLifetime::Permanent;
    lore.effect.eligibility = None;
    lore.effect.replacement = Some(atlas_domain::ProficiencyReplacement {
        scope: atlas_domain::ReplacementScope::Whole,
        subjects: ["Spirit Lore", "Haunt Lore"]
            .map(|name| Subject::Lore { name: name.into() })
            .into(),
        condition: "you’re already trained in both Spirit Lore and Haunt Lore".into(),
    });
    assert_eq!(
        super::super::notes(&feat(), &lore.effect, &Default::default()),
        [
            "If you’re already trained in both Spirit Lore and Haunt Lore, become trained in another Lore skill instead."
        ]
    );
}

#[test]
fn a_distinct_training_summary_covers_its_rank_and_exclusion_only() {
    let mut pair = choice(2, vec![]);
    pair.distinct = true;
    for position in [1, 2] {
        let mut skill = subject_award(
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnySkill,
            },
            OutcomeSelection::Open,
        );
        let p = &mut skill.effect;
        p.members = ["Athletics", "Medicine"]
            .map(|name| atlas_domain::SkillBinding {
                name: name.into(),
                option: None,
            })
            .into();
        p.producer = Some(usize::from(position - 1));
        p.decision = Some(Decision::Pick { position, count: 2 });
        let untrained = Guard::Test(GuardTest::PriorRank {
            subject: p.subject.clone(),
            comparison: GrantComparison::Exact,
            rank: ProficiencyState::Untrained,
        });
        p.eligibility = Some(if position == 1 {
            untrained
        } else {
            Guard::All(vec![
                untrained,
                Guard::Test(GuardTest::DifferentPick { producer: 0 }),
            ])
        });
        pair.effects.push(skill);
    }
    assert_eq!(
        wording(&pair, false).0.as_deref(),
        Some("Become trained in two different skills you’re untrained in.")
    );
    assert!(wording(&pair, false).1.is_empty());
    pair.effects[1].effect.activation = Some(feature("divine-defense"));
    let notes = wording(&pair, false).1;
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("Divine Defense"));
}

#[test]
fn a_restricted_open_selection_has_one_instruction_and_keeps_its_original_subject() {
    let mut start = subject_award(
        Subject::SkillGroup {
            group: atlas_domain::SkillGroup::AnySkill,
        },
        OutcomeSelection::Open,
    );
    start.effect.members.push(atlas_domain::SkillBinding {
        name: "Nature".into(),
        option: Some(4),
    });
    let restriction = "Choose one other Intelligence- or Wisdom-based skill of your choice.";
    start.effect.restrictions.push(restriction.into());
    let mut later = start.clone();
    later.effect.level = Some(5);
    later.effect.rank = ProficiencyRank::Expert;
    later.timing = OutcomeTiming {
        trigger: OutcomeTrigger::Level,
        earliest_level: Some(5),
    };
    let group = choice(1, vec![start.clone(), later.clone()]);
    assert_eq!(wording(&group, true).0, None);
    assert_eq!(wording(&group, true).1, [restriction]);
    assert_eq!(
        super::super::notes(
            &feat(),
            &later.outcomes().next().unwrap(),
            &Default::default()
        ),
        [restriction, "Applies if you chose Nature."]
    );
    start.effect.decision = Some(Decision::GameMaster);
    start.effect.restrictions = vec!["The GM chooses a skill the entity knows well.".into()];
    let gm = choice(1, vec![start.clone()]);
    assert_eq!(
        wording(&gm, false).0.as_deref(),
        Some("You become trained in one skill.")
    );
    assert_eq!(
        super::super::notes(
            &feat(),
            &start.outcomes().next().unwrap(),
            &Default::default()
        ),
        start.effect.restrictions
    );
}

#[test]
fn consumed_terms_belong_to_one_role_and_one_occurrence() {
    let mut offered = award("Medicine", OutcomeSelection::Named);
    let test = Guard::Test(GuardTest::PriorRank {
        subject: offered.effect.subject.clone(),
        comparison: GrantComparison::Exact,
        rank: ProficiencyState::Untrained,
    });
    offered.effect.activation = Some(test.clone());
    let mut second = offered.clone();
    second.effect.rank = ProficiencyRank::Expert;
    let trained = Guard::Test(GuardTest::PriorRank {
        subject: second.effect.subject.clone(),
        comparison: GrantComparison::Exact,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    });
    for terms in [
        [trained.clone(), feature("divine-defense")],
        [feature("divine-defense"), trained.clone()],
    ] {
        second.effect.eligibility = Some(Guard::All(terms.into()));
        let choice = choice(1, vec![offered.clone(), second.clone()]);
        let table = comparison(&choice, &Routes(Vec::new())).unwrap();
        let first = branch_conditions(&choice.effects[0].effect, &table.covered);
        assert!(first.is_empty());
        let second = branch_conditions(&choice.effects[1].effect, &table.covered);
        assert_eq!(second.len(), 2);
        assert!(second.contains(&(GuardRole::Eligibility, feature("divine-defense"))));
        assert!(second.contains(&(GuardRole::Activation, test.clone())));
        let mut invalid = choice.clone();
        invalid.effects.push(invalid.effects[0].clone());
        assert!(comparison(&invalid, &Routes(Vec::new())).is_none());
        assert_eq!(
            branch_conditions(&invalid.effects[1].effect, &table.covered).len(),
            2
        );
    }
}

#[test]
fn a_secondary_award_retains_its_independent_requirements() {
    let mut other = award("Medicine", OutcomeSelection::Open);
    other.effect.activation = Some(feature("vindicator"));
    other
        .effect
        .restrictions
        .push("Choose from your tradition.".into());
    other.effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    let original = Subject::Skill {
        name: "Arcana".into(),
    };
    let prerequisite = Guard::Test(GuardTest::PriorRank {
        subject: original.clone(),
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    });
    other.effect.availability = Some(Guard::All(vec![feature("divine-defense"), prerequisite]));
    let mut secondary = choice(1, vec![other]);
    secondary.replacement = Some(atlas_domain::ProficiencyReplacement {
        subjects: vec![original],
        scope: atlas_domain::ReplacementScope::Whole,
        condition: "you’re already trained in Arcana".into(),
    });
    let grant = Grant {
        alternatives: vec![
            choice(0, vec![award("Arcana", OutcomeSelection::Fixed)]),
            secondary,
        ],
        key: "test".into(),
        inherited_from: None,
        equipment: vec![],
    };
    let alternative = &grant.alternatives[1];
    let mut choices = Vec::new();
    let prepared = PreparedGrant::training(grant.clone(), &mut choices);
    let bound = prepared
        .rank_occurrence(
            &choices,
            &prepared.steps[1],
            &alternative.effects[0].effect,
            None,
        )
        .unwrap();
    for notes in [
        alternative_notes(&feat(), alternative, &Default::default()),
        super::super::notes(&feat(), &bound, &Default::default()),
    ] {
        let text = notes.join(" ");
        for term in [
            "Arcana",
            "Vindicator",
            "Divine Defense",
            "Choose from your tradition.",
            "Choose during daily preparations.",
        ] {
            assert_eq!(text.matches(term).count(), 1, "{text}");
        }
    }
}

#[test]
#[ignore = "requires the pinned ATLAS_TRAINING_REPORT from audit_proficiency_sources"]
fn pinned_alternatives_and_focused_picks_keep_their_own_evidence() {
    let data = std::fs::read(std::env::var_os("ATLAS_TRAINING_REPORT").unwrap()).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let mut alternatives = 0;
    let mut picks = std::collections::BTreeMap::new();
    let mut medicine = Vec::new();
    for pack in report.as_object().unwrap().values() {
        for (owner, entry) in pack.as_object().unwrap() {
            let key = RecordKey::parse(owner).unwrap();
            let decisions: Vec<Grant> = serde_json::from_value(entry["grants"].clone()).unwrap();
            for evidence in decisions {
                let mut choices = Vec::new();
                let compiled = PreparedGrant::training(evidence.clone(), &mut choices);
                let grant = &evidence;
                if grant.alternatives.len() > 1 {
                    alternatives += 1;
                    for alternative in &grant.alternatives[1..] {
                        let notes = alternative_notes(&key, alternative, &Default::default());
                        let change = alternative.replacement.as_ref().unwrap();
                        let text = notes.join(" ");
                        assert_eq!(text.matches(&change.condition).count(), 1, "{key} {text}");
                        assert!(
                            !text.contains(super::super::CHECK_CONDITION),
                            "{key} {text}"
                        );
                    }
                }
                if owner == "feats-srd:uD8J9wAE3KB2w0Cf" {
                    let base = &grant.alternatives[0];
                    let (summary, conditions) = wording(base, false);
                    assert!(summary.unwrap().contains("Diplomacy"));
                    assert!(conditions.is_empty(), "{conditions:?}");
                }
                if owner == "feats-srd:IrxtH1BFlUOS0DnQ" && grant.alternatives[0].picks == 1 {
                    let table = comparison(&grant.alternatives[0], &Routes(vec![])).unwrap();
                    assert_eq!(table.value.rows.len(), 2);
                    assert_eq!(table.value.columns, ["Skill", "If untrained", "If trained"]);
                }
                for ((_, step, p), (option, branch)) in compiled.ranks().zip(evidence.branches()) {
                    assert_eq!(step.option.unwrap_or_default(), option);
                    let (_, members) = compiled.rank(&choices, step, p).unwrap();
                    assert_eq!(members, branch.effect.members);
                    for (i, expected) in branch.outcomes().enumerate() {
                        let member = (!members.is_empty()).then_some(i);
                        let bound = compiled.rank_occurrence(&choices, step, p, member).unwrap();
                        assert_eq!(bound.subject, expected.subject, "{owner}");
                        assert_eq!(bound.option, expected.option, "{owner}");
                        assert_eq!(bound.availability, expected.availability, "{owner}");
                        assert_eq!(bound.eligibility, expected.eligibility, "{owner}");
                        assert_eq!(bound.activation, expected.activation, "{owner}");
                        assert!(bound.members.is_empty());
                        assert_eq!(bound.grant_key.as_ref(), Some(&grant.key));
                        assert_eq!(bound.alternative, Some(option));
                        assert_eq!(bound.replacement, grant.alternatives[option].replacement);
                        let Some(position) = p.pick() else {
                            continue;
                        };
                        if !matches!(bound.subject, Subject::Skill { .. }) {
                            continue;
                        }
                        let notes =
                            super::super::notes(&key, &bound, &Default::default()).join(" ");
                        let label = if position == 1 {
                            "first skill"
                        } else {
                            "second skill"
                        };
                        assert!(notes.contains(label), "{owner} {notes}");
                        if owner == "feats-srd:jTOxxy19o2VRJTbH"
                            && bound.rank == ProficiencyRank::Expert
                            && subject(&bound.subject) == "Medicine"
                        {
                            medicine.push(position);
                            assert!(
                                notes.contains("instead") && notes.contains("Athletics"),
                                "{notes}"
                            );
                        }
                        *picks.entry(owner.to_owned()).or_insert(0usize) += 1;
                    }
                }
                let block = RankBlock::project(compiled, &choices, |_| None).unwrap();
                assert_eq!(block.grant, evidence, "{owner}");
            }
        }
    }
    assert_eq!(alternatives, 187);
    assert_eq!(picks["classfeatures:oADE2kM43wpF7MT5"], 128);
    for id in [
        "ciI4pld6HFRUjFB6",
        "XXAqMjml33jnQiDO",
        "Rfyhlyql1GSoDkI2",
        "c9rhGmKft1BVT4JO",
    ] {
        assert!(picks[&format!("feats-srd:{id}")] >= 2);
    }
    assert_eq!(medicine, [1, 2]);
}

#[test]
fn skill_lore_and_feat_links_follow_the_selected_option_in_either_order() {
    let mut paired = std::collections::BTreeMap::new();
    let mut alternative = choice(1, vec![]);
    for (option, name, topic, feat) in [
        (
            1,
            "Intimidation",
            "Underworld Lore",
            "feats-srd:xQMz6eDgX75WX2ce",
        ),
        (
            0,
            "Diplomacy",
            "Genealogy Lore",
            "feats-srd:KpFetnUqTiweypZk",
        ),
    ] {
        paired.insert((3, option), RecordKey::parse(feat).unwrap());
        for subject in [
            Subject::Skill { name: name.into() },
            Subject::Lore { name: topic.into() },
        ] {
            let mut part = subject_award(subject, OutcomeSelection::Named);
            part.effect.producer = Some(3);
            part.effect.option = Some(option);
            alternative.effects.push(part);
        }
    }
    let route = |key: &RecordKey| {
        Ok(atlas_app_model::ProgressionGrantCellView {
            text: key.to_string(),
            feature: None,
            route_id: None,
            accessible_label: None,
        })
    };
    let render = |a: &Alternative,
                  pairs: &std::collections::BTreeMap<(usize, usize), RecordKey>| {
        let routes = Routes(
            a.effects
                .iter()
                .enumerate()
                .map(|(i, _)| Some(format!("route-{i}")))
                .collect(),
        );
        tables::paired_table(a, &routes, pairs, route).unwrap()
    };
    let shown = render(&alternative, &paired).unwrap();
    assert_eq!(
        shown.rows[0]
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        [
            "Intimidation",
            "Underworld Lore",
            "feats-srd:xQMz6eDgX75WX2ce"
        ]
    );
    assert_eq!(
        shown.rows[1]
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["Diplomacy", "Genealogy Lore", "feats-srd:KpFetnUqTiweypZk"]
    );
    assert_eq!(shown.rows[0].cells[0].route_id.as_deref(), Some("route-0"));
    assert_eq!(shown.rows[1].cells[1].route_id.as_deref(), Some("route-3"));
    let target = paired.remove(&(3, 1)).unwrap();
    paired.insert((2, 1), target);
    let partial = render(&alternative, &paired).unwrap();
    assert_eq!(partial.rows[0].cells[2].text, "—");
    assert_eq!(partial.rows[1], shown.rows[1]);
    alternative.effects[0].effect.selection = OutcomeSelection::Fixed;
    assert!(render(&alternative, &paired).is_none());
}

#[test]
fn an_identical_destination_is_not_evidence_of_a_substitution() {
    let mut checked = award("Society", OutcomeSelection::Named);
    checked.effect.option = Some(1);
    checked.effect.producer = Some(3);
    checked.effect.with_replacement = Some(Box::new(atlas_domain::FeatSubstitution {
        original: RecordKey::parse("feats-srd:KpFetnUqTiweypZk").unwrap(),
        replacement: RecordKey::parse("feats-srd:xQMz6eDgX75WX2ce").unwrap(),
        condition: "you already have the original feat".into(),
    }));
    let label = Some(Decision::OptionLabel {
        token: "PF2E.TraitDivine".into(),
        tradition: None,
    });
    checked.effect.decision = label;
    let mut ordinary = checked.clone();
    ordinary.effect.with_replacement = None;
    let mut substitute = checked.clone();
    substitute.effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    let mut unrelated = checked.clone();
    unrelated.effect.activation = Some(feature("divine-defense"));
    let grant = Grant {
        key: "training".to_owned(),
        equipment: vec![],
        inherited_from: None,
        alternatives: vec![
            choice(1, vec![checked, ordinary.clone(), unrelated]),
            choice(1, vec![substitute]),
        ],
    };
    let mut choices = vec![];
    let prepared = PreparedGrant::training(grant, &mut choices);
    let block = RankBlock::project(prepared, &choices, |address| {
        Some(
            match address {
                (0, 0) => "exact",
                (0, 1) => "fixed",
                (1, 0) => "unrelated",
                (2, 0) => "other",
                _ => unreachable!(),
            }
            .to_owned(),
        )
    })
    .unwrap();
    assert_eq!(
        block
            .routes
            .0
            .iter()
            .filter_map(Option::as_deref)
            .collect::<Vec<_>>(),
        ["exact", "fixed", "unrelated", "other"]
    );
    let group = &block.grant.alternatives[0];
    let routes = &block.routes;
    let table = options(group, routes).unwrap();
    assert_eq!(table.rows[0].cells[0].route_id.as_deref(), Some("exact"));
    assert!(
        wording(group, true)
            .1
            .join(" ")
            .contains("you already have the original feat")
    );
    assert!(
        !wording(&choice(1, vec![ordinary]), false)
            .1
            .join(" ")
            .contains("the original feat")
    );
}

#[test]
fn armor_threshold_comes_from_the_prepared_guard() {
    use atlas_domain::ClassProficiency::{Light, Unarmored};
    let rank = ProficiencyRank::Expert;
    let category = |category| Subject::ClassCategory { category };
    let mut trained = subject_award(category(Light), OutcomeSelection::Fixed);
    let mut expert = trained.clone();
    expert.effect.rank = rank;
    expert.effect.activation = Some(Guard::Any(vec![Guard::All(vec![
        Guard::Test(GuardTest::ClassFeatureRank {
            class: None,
            subject: category(Unarmored),
            rank,
        }),
        Guard::Test(GuardTest::Level {
            comparison: GrantComparison::AtLeast,
            level: 15,
        }),
    ])]));
    let mut alternatives = choice(0, vec![expert.clone(), trained.clone()]);
    assert_eq!(tables::armor_training_level(&alternatives), Some(15));
    alternatives.effects.reverse();
    assert_eq!(tables::armor_training_level(&alternatives), Some(15));
    trained.effect.subject = Subject::Skill {
        name: "Deception".into(),
    };
    assert_eq!(
        tables::armor_training_level(&choice(0, vec![trained, expert])),
        None
    );
}
