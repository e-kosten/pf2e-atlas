use super::tables::{Ranges, bundled_options};
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition, Choice, Domain, GrantOption, OptionTerms, OutcomeSelection, OutcomeTiming,
    OutcomeTrigger, ProficiencyRank, Slot, Step,
};

fn feat() -> RecordKey {
    RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap()
}

#[derive(Clone)]
struct Award {
    effect: Effect,
    timing: OutcomeTiming,
    members: Vec<atlas_domain::SkillBinding>,
    activation: Option<Guard>,
    availability: Option<Guard>,
}

impl Award {
    fn focused(&self) -> Vec<String> {
        choice(1, vec![self.clone()]).focused(0)
    }
}

#[derive(Clone)]
struct Fixture {
    picks: u8,
    distinct: bool,
    replacement: Option<atlas_domain::ProficiencyReplacement>,
    effects: Vec<Award>,
}

impl Fixture {
    fn grant(&self) -> Grant {
        let slots = self
            .effects
            .iter()
            .map(|row| Slot {
                producer: row.effect.producer,
                position: row.effect.pick(),
                optional: false,
                availability: row.availability.clone(),
                domain: Domain::Proficiency(row.members.clone()),
            })
            .collect();
        let steps = self
            .effects
            .iter()
            .enumerate()
            .map(|(i, row)| Step {
                slot: Some(i),
                ..step(0, vec![row.clone()])
            })
            .collect();
        grant(
            vec![OptionTerms {
                picks: self.picks,
                distinct: self.distinct,
                replacement: self.replacement.clone(),
                slots,
            }],
            steps,
        )
    }
    fn focused(&self, index: usize) -> Vec<String> {
        let grant = self.grant();
        let rank = only(&grant).effects[index].outcomes().next().unwrap();
        focused_notes(&feat(), &rank)
    }
}

fn focused_notes(owner: &RecordKey, row: &atlas_domain::BoundRank) -> Vec<String> {
    super::super::notes(
        owner,
        &row.effect,
        &row.context,
        &row.condition,
        &Default::default(),
    )
}

fn only(grant: &Grant) -> Alternative<'_> {
    grant.rank_options().next().unwrap()
}

fn award(name: &str, selection: OutcomeSelection) -> Award {
    subject_award(Subject::Skill { name: name.into() }, selection)
}

fn subject_award(subject: Subject, selection: OutcomeSelection) -> Award {
    let mut effect = Effect::fixed("/system/rules/1".into(), subject, ProficiencyRank::Trained);
    effect.selection = selection;
    Award {
        effect,
        members: vec![],
        activation: None,
        availability: None,
        timing: OutcomeTiming {
            trigger: OutcomeTrigger::Acquisition,
            earliest_level: None,
        },
    }
}
fn choice(picks: u8, effects: Vec<Award>) -> Fixture {
    Fixture {
        picks,
        distinct: false,
        effects,
        replacement: None,
    }
}
fn wording(group: &Fixture, table: bool) -> (Option<String>, Vec<String>) {
    rendered_wording(&only(&group.grant()), table)
}

fn rendered_wording(group: &Alternative<'_>, table: bool) -> (Option<String>, Vec<String>) {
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
            b.activation = Some(feature("vindicator"));
            mixed.effects.push(b);
        }
    }
    let first = mixed.grant();
    assert_eq!(
        assigned_increases(&only(&first))
            .map(|r| r.value)
            .as_deref(),
        Some(
            "Choose from Crafting and Society. Increase one trained skill to expert and a different expert skill to master."
        )
    );
    let notes = describe_conditions(
        &feat(),
        &only(&first),
        false,
        &assigned_increases(&only(&first)).unwrap().covered,
        &Default::default(),
    );
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("Vindicator"), "{notes:?}");
    mixed.effects.pop();
    assert_eq!(
        assigned_increases(&only(&mixed.grant())).unwrap().value,
        "Choose two different skills. Increase one expert skill to master (Society). Increase one trained skill to expert (Crafting, Society)."
    );
    assert!(transitions(&only(&mixed.grant())).is_none());
    mixed.effects.push(award("Nature", OutcomeSelection::Fixed));
    assert!(
        assigned_increases(&only(&mixed.grant()))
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
        b.members.push(atlas_domain::SkillBinding {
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
    let note = replacement_summary(&only(&pair.grant())).unwrap().value;
    pair.effects.reverse();
    assert_eq!(
        replacement_summary(&only(&pair.grant())).unwrap().value,
        note
    );
    assert!(note.find("Option 1").unwrap() < note.find("Option 2").unwrap());
}
#[test]
fn incomplete_membership_does_not_create_an_exclusion() {
    let mut b = award("Athletics", OutcomeSelection::Open);
    b.members.push(atlas_domain::SkillBinding {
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
    mixed.effects[0].activation = Some(feature("divine-defense"));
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

fn inherited_track(start: Option<u8>, name: &str) -> Vec<Award> {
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

fn project_ranges(group: &Fixture) -> Option<Ranges> {
    let routes = Routes(
        group
            .effects
            .iter()
            .enumerate()
            .map(|(i, _)| Some(i.to_string()))
            .collect(),
    );
    effective_ranks(&only(&group.grant()), &routes)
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
        if level == 8 {
            assert_eq!(
                ranges.summary.as_deref(),
                Some("Master from level 8 · Legendary from level 15")
            );
        }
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
fn inherited_background_uses_acquisition_without_assuming_a_level() {
    let mut group = choice(0, inherited_track(None, "Boneyard Lore"));
    let ranges = project_ranges(&group).unwrap();
    assert_eq!(ranges.summary.as_deref(), Some("Trained when acquired"));
    assert_eq!(ranges.table.label, "Boneyard Lore ranks");
    assert_eq!(ranges.table.columns, ["When", "Rank"]);
    assert_eq!(
        ranges
            .table
            .rows
            .iter()
            .map(|row| row.cells[0].text.as_str())
            .collect::<Vec<_>>(),
        ["When acquired", "Level 3", "Level 7", "Level 15"]
    );
    assert!(ranges.folded_routes.is_empty());
    assert_eq!(ranges.table.rows[0].cells[1].route_id.as_deref(), Some("0"));
    group.effects[1].timing.earliest_level = None;
    assert!(project_ranges(&group).is_none());
}

#[test]
fn inherited_schedules_keep_options_distinct_and_require_comparable_stages() {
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
    group.effects[6].activation = Some(feature("conditional"));
    assert!(project_ranges(&group).is_none());
    group.effects[6].activation = None;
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
        prior_choice_summary(&feat(), &only(&group.grant())).unwrap(),
        format!("{when}, choose Deception or Stealth to become an expert in.")
    );
    assert!(wording(&group, false).1.is_empty());
    for (branch, name) in group.effects.iter().zip(["Deception", "Stealth"]) {
        let focused = branch.focused();
        assert_eq!(focused, [format!("{when}, you can choose {name}.")]);
    }

    let mut temporary = group.clone();
    temporary.effects[1].effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    assert!(prior_choice_summary(&feat(), &only(&temporary.grant())).is_none());
    group.effects[1].effect.eligibility = None;
    assert!(prior_choice_summary(&feat(), &only(&group.grant())).is_none());
}

#[test]
fn prior_rank_applies_to_the_selected_skill_unless_a_different_subject_is_bound() {
    let mut skill = award("Deception", OutcomeSelection::Open);
    skill.effect.subject = Subject::SkillGroup {
        group: atlas_domain::SkillGroup::AnySkill,
    };
    skill.effect.rank = ProficiencyRank::Legendary;
    skill.members.push(atlas_domain::SkillBinding {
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
        let text = group.focused(0).join(" ");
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
    let table = options(&only(&group.grant()), &routes).unwrap();
    assert_eq!(table.columns, ["Choice", "Trained skill", "Trained Lore"]);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[1].cells[0].text, "Second");
    assert_eq!(
        table
            .rows
            .iter()
            .flat_map(|row| row.cells.iter().skip(1))
            .map(|cell| cell.route_id.as_deref())
            .collect::<Vec<_>>(),
        [Some("0"), Some("1"), Some("2"), Some("3")]
    );
    assert_eq!(table.rows[1].cells[2].text, "Sailing Lore");
    group.effects[2].effect.producer = Some(3);
    assert!(bundled_options(&only(&group.grant()), &Routes(vec![])).is_none());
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
    other.availability = Some(Guard::Test(GuardTest::PriorRank {
        subject: arcana.clone(),
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    }));
    other.members.push(atlas_domain::SkillBinding {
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
        replacement_summary(&only(&group.grant()))
            .map(|r| r.value)
            .as_deref(),
        Some("If you’re already trained in Arcana, become trained in another skill instead.")
    );
    assert_eq!(
        group.focused(0),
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
        assert_eq!(branch.focused(), [restriction]);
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
    one.activation = Some(Guard::All(vec![minimum.clone(), feature("divine-defense")]));
    let mut two = one.clone();
    two.effect.level = Some(15);
    two.activation = Some(feature("vindicator"));
    let group = choice(0, vec![one.clone(), two]);
    let notes = wording(&group, false).1;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].matches("13").count(), 1);
    assert!(notes[0].contains("Divine Defense"));
    assert!(notes[1].contains("15") && notes[1].contains("Vindicator"));
    let reverse = one.focused().join(" ");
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
                None,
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
    named.activation = Some(feature("divine-defense"));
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
    let activation = Some(Guard::Test(GuardTest::ClassFeatureRank {
        class: None,
        subject: category(Light),
        rank: ProficiencyRank::Expert,
    }));
    assert_eq!(
        super::super::notes(
            &feat(),
            &p,
            &super::super::tests::context(),
            &activation,
            &Default::default()
        ),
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
            later.activation = Some(feature("divine-defense"));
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
    let armor = group.grant();
    let rendered = armor_options(&feat(), &only(&armor), &routes).unwrap();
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
    assert!(armor_options(&feat(), &only(&unrelated.grant()), &routes).is_none());
    unrelated = group.clone();
    unrelated.effects[1].effect.level = Some(12);
    assert!(armor_options(&feat(), &only(&unrelated.grant()), &routes).is_none());
    let projected = describe_conditions(
        &feat(),
        &only(&armor),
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
    let reverse = group.focused(1);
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
    assert_eq!(lore.focused(), provider);
    lore.effect.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    let daily = lore.focused().join(" ");
    assert!(!daily.contains("when you took the feat"));
    assert!(daily.contains("daily preparations"));
    lore.effect.lifetime = atlas_domain::GrantLifetime::Permanent;
    lore.effect.eligibility = None;
    let mut group = choice(1, vec![lore]);
    group.replacement = Some(atlas_domain::ProficiencyReplacement {
        scope: atlas_domain::ReplacementScope::Whole,
        subjects: ["Spirit Lore", "Haunt Lore"]
            .map(|name| Subject::Lore { name: name.into() })
            .into(),
        condition: "you’re already trained in both Spirit Lore and Haunt Lore".into(),
    });
    assert_eq!(
        group.focused(0),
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
        skill.members = ["Athletics", "Medicine"]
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
    pair.effects[1].activation = Some(feature("divine-defense"));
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
    start.members.push(atlas_domain::SkillBinding {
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
        later.focused(),
        [restriction, "Applies if you chose Nature."]
    );
    start.effect.decision = Some(Decision::GameMaster);
    start.effect.restrictions = vec!["The GM chooses a skill the entity knows well.".into()];
    let gm = choice(1, vec![start.clone()]);
    assert_eq!(
        wording(&gm, false).0.as_deref(),
        Some("You become trained in one skill.")
    );
    assert_eq!(start.focused(), start.effect.restrictions);
}

#[test]
fn consumed_terms_belong_to_one_role_and_one_occurrence() {
    let mut offered = award("Medicine", OutcomeSelection::Named);
    let test = Guard::Test(GuardTest::PriorRank {
        subject: offered.effect.subject.clone(),
        comparison: GrantComparison::Exact,
        rank: ProficiencyState::Untrained,
    });
    offered.activation = Some(test.clone());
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
        second.effect.eligibility = Some(Guard::All(terms.clone().into()));
        let choice = choice(1, vec![offered.clone(), second.clone()]);
        let decision = choice.grant();
        let table = comparison(&only(&decision), &Routes(Vec::new())).unwrap();
        let first = branch_conditions(&only(&decision).effects[0], &table.covered);
        assert!(first.is_empty());
        let second = branch_conditions(&only(&decision).effects[1], &table.covered);
        assert_eq!(second.len(), 2);
        assert!(second.contains(&(GuardRole::Eligibility, feature("divine-defense"))));
        assert!(second.contains(&(GuardRole::Activation, test.clone())));
        let mut invalid = choice.clone();
        invalid.effects.push(invalid.effects[0].clone());
        assert!(comparison(&only(&invalid.grant()), &Routes(Vec::new())).is_none());
        let untouched = branch_conditions(&only(&invalid.grant()).effects[1], &table.covered);
        assert_eq!(untouched.len(), 2);
        assert!(untouched.contains(&(GuardRole::Eligibility, Guard::All(terms.into()))));
        assert!(untouched.contains(&(GuardRole::Activation, test.clone())));
    }
}

fn terms(producer: Option<usize>, picks: u8) -> OptionTerms {
    OptionTerms {
        picks,
        distinct: false,
        replacement: None,
        slots: vec![Slot {
            producer,
            position: None,
            optional: false,
            availability: None,
            domain: Domain::Proficiency(vec![]),
        }],
    }
}

fn step(option: usize, mut ranks: Vec<Award>) -> Step {
    Step {
        timing: ranks[0].timing,
        condition: ranks[0].activation.take(),
        option: Some(option),
        slot: Some(0),
        effects: ranks
            .into_iter()
            .map(|row| atlas_domain::Effect::Proficiency(Box::new(row.effect)))
            .collect(),
    }
}

fn grant(options: Vec<OptionTerms>, steps: Vec<Step>) -> Grant {
    Grant {
        key: "training".into(),
        equipment: vec![],
        inherited_from: None,
        choice: Some(Choice { options }),
        prompts: vec![],
        steps,
    }
}

#[test]
fn a_secondary_award_retains_its_independent_requirements() {
    let mut other = award("Medicine", OutcomeSelection::Open);
    other.activation = Some(feature("vindicator"));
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
    let mut secondary = terms(None, 1);
    secondary.slots[0].availability =
        Some(Guard::All(vec![feature("divine-defense"), prerequisite]));
    secondary.replacement = Some(atlas_domain::ProficiencyReplacement {
        subjects: vec![original],
        scope: atlas_domain::ReplacementScope::Whole,
        condition: "you’re already trained in Arcana".into(),
    });
    let grant = grant(
        vec![terms(None, 0), secondary],
        vec![
            step(0, vec![award("Arcana", OutcomeSelection::Fixed)]),
            step(1, vec![other]),
        ],
    );
    let alternative = grant.rank_options().nth(1).unwrap();
    let bound = grant
        .rank_occurrence(&grant.steps[1], alternative.effects[0].effect, None)
        .unwrap();
    for notes in [
        alternative_notes(&feat(), &alternative, &Default::default()),
        focused_notes(&feat(), &bound),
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
    let mut pactbinder = 0;
    let mut captivator = 0;
    let mut alternatives = 0;
    let mut picks = std::collections::BTreeMap::new();
    let mut medicine = Vec::new();
    for pack in report.as_object().unwrap().values() {
        for (owner, entry) in pack.as_object().unwrap() {
            let key = RecordKey::parse(owner).unwrap();
            let decisions: Vec<Grant> = serde_json::from_value(entry["grants"].clone()).unwrap();
            for grant in decisions {
                let options: Vec<_> = grant.rank_options().collect();
                if options.len() > 1 {
                    alternatives += 1;
                    for alternative in &options[1..] {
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
                    pactbinder += 1;
                    let base = &options[0];
                    let (summary, conditions) = rendered_wording(base, false);
                    assert!(summary.unwrap().contains("Diplomacy"));
                    assert!(conditions.is_empty(), "{conditions:?}");
                }
                if owner == "feats-srd:IrxtH1BFlUOS0DnQ" && options[0].picks == 1 {
                    captivator += 1;
                    let table = comparison(&options[0], &Routes(vec![])).unwrap();
                    assert_eq!(table.value.rows.len(), 2);
                    assert_eq!(table.value.columns, ["Skill", "If untrained", "If trained"]);
                }
                assert_eq!(
                    options.iter().map(|o| o.effects.len()).sum::<usize>(),
                    grant.ranks().count()
                );
                for (_, step, p) in grant.ranks() {
                    let option = step.option.unwrap_or_default();
                    let branch = grant.rank(step, p).unwrap();
                    for (i, expected) in branch.outcomes().enumerate() {
                        let member = (!branch.members.is_empty()).then_some(i);
                        let bound = grant.rank_occurrence(step, p, member).unwrap();
                        assert_eq!(bound, expected, "{owner}");
                        assert_eq!(bound.context.grant_key, grant.key);
                        assert_eq!(bound.context.alternative, option);
                        assert_eq!(&bound.context.replacement, options[option].replacement);
                        let Some(position) = p.pick() else {
                            continue;
                        };
                        if !matches!(bound.effect.subject, Subject::Skill { .. }) {
                            continue;
                        }
                        let notes = focused_notes(&key, &bound).join(" ");
                        let label = if position == 1 {
                            "first skill"
                        } else {
                            "second skill"
                        };
                        assert!(notes.contains(label), "{owner} {notes}");
                        if owner == "feats-srd:jTOxxy19o2VRJTbH"
                            && bound.effect.rank == ProficiencyRank::Expert
                            && subject(&bound.effect.subject) == "Medicine"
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
    assert_eq!(pactbinder, 1, "expected one Pactbinder summary");
    assert_eq!(captivator, 1, "expected one Captivator skill table");
    assert_eq!(medicine, [1, 2]);
}

#[test]
fn skill_lore_and_feat_links_follow_the_selected_option_in_either_order() {
    let mut steps = Vec::new();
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
        let mut ranks = vec![];
        for subject in [
            Subject::Skill { name: name.into() },
            Subject::Lore { name: topic.into() },
        ] {
            let mut part = subject_award(subject, OutcomeSelection::Named);
            part.effect.producer = Some(3);
            part.effect.option = Some(option);
            ranks.push(part);
        }
        let mut stage = step(0, ranks);
        stage.effects.push(atlas_domain::Effect::Receive(Box::new(
            atlas_domain::Receipt {
                target: RecordKey::parse(feat).unwrap(),
                field: "/system/rules/1".into(),
                occurrence: None,
                lane: atlas_domain::ReceiptLane::Declared,
                role: atlas_domain::ReceiptRole::Conditional,
                spell: None,
                contributor: None,
                substitution: None,
                declaration: None,
            },
        )));
        steps.push(stage);
    }
    let mut paired = grant(vec![terms(Some(3), 1)], steps);
    let route = |key: &RecordKey| {
        Ok(atlas_app_model::ProgressionGrantCellView {
            text: key.to_string(),
            feature: None,
            route_id: None,
            accessible_label: None,
        })
    };
    let render = |a: &Grant| {
        let routes = Routes(
            a.ranks()
                .enumerate()
                .map(|(i, _)| Some(format!("route-{i}")))
                .collect(),
        );
        tables::paired_table(a, &routes, route).unwrap()
    };
    let shown = render(&paired).unwrap();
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
    let mut reversed = paired.clone();
    reversed.steps.reverse();
    let reordered = render(&reversed).unwrap();
    for (index, row) in reordered.rows.iter().enumerate() {
        let original = &shown.rows[1 - index];
        assert_eq!(row.cells[2], original.cells[2]);
        for position in 0..2 {
            assert_eq!(row.cells[position].text, original.cells[position].text);
            assert_eq!(
                row.cells[position].route_id,
                Some(format!("route-{}", 2 * index + position))
            );
        }
    }
    paired.steps[0].effects.pop();
    let partial = render(&paired).unwrap();
    assert_eq!(partial.rows[0].cells[2].text, "—");
    assert_eq!(partial.rows[1], shown.rows[1]);
    let atlas_domain::Effect::Proficiency(row) = &mut paired.steps[0].effects[0] else {
        unreachable!()
    };
    row.selection = OutcomeSelection::Fixed;
    assert!(render(&paired).is_none());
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
    unrelated.activation = Some(feature("divine-defense"));
    let grant = grant(
        vec![terms(Some(3), 1), terms(Some(3), 1)],
        vec![
            step(0, vec![checked, ordinary.clone()]),
            step(0, vec![unrelated]),
            step(1, vec![substitute]),
        ],
    );
    let block = RankBlock::new(grant, |address| {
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
    });
    assert_eq!(
        block
            .routes
            .0
            .iter()
            .filter_map(Option::as_deref)
            .collect::<Vec<_>>(),
        ["exact", "fixed", "unrelated", "other"]
    );
    let group = &block.grant.rank_options().next().unwrap();
    let routes = &block.routes;
    let table = options(group, routes).unwrap();
    assert_eq!(table.rows[0].cells[0].route_id.as_deref(), Some("exact"));
    assert!(
        rendered_wording(group, true)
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
    for threshold in [13, 15] {
        expert.activation = Some(Guard::Any(vec![Guard::All(vec![
            Guard::Test(GuardTest::ClassFeatureRank {
                class: None,
                subject: category(Unarmored),
                rank,
            }),
            Guard::Test(GuardTest::Level {
                comparison: GrantComparison::AtLeast,
                level: threshold,
            }),
        ])]));
        for effects in [
            vec![expert.clone(), trained.clone()],
            vec![trained.clone(), expert.clone()],
        ] {
            assert_eq!(
                tables::armor_training_level(&only(&choice(0, effects).grant())),
                Some(threshold)
            );
        }
    }
    trained.effect.subject = Subject::Skill {
        name: "Deception".into(),
    };
    assert_eq!(
        tables::armor_training_level(&only(&choice(0, vec![trained, expert]).grant())),
        None
    );
}
