use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{GrantOption, ProficiencyRank, ProficiencySubject};

pub(in crate::progression) fn context() -> atlas_domain::RankContext {
    atlas_domain::RankContext {
        grant_key: "training".into(),
        alternative: 0,
        optional_choice: false,
        earlier_pick: None,
        replacement: None,
        availability: None,
    }
}

#[test]
fn focused_substitute_names_the_only_qualifying_choice() {
    let skill = |name: &str| ProficiencySubject::Skill { name: name.into() };
    let mut p = ProficiencyOutcome::fixed(
        "/system/rules/0".into(),
        skill("Arcana"),
        ProficiencyRank::Trained,
    );
    p.selection = OutcomeSelection::Open;
    let mut terms = context();
    terms.replacement = Some(atlas_domain::ProficiencyReplacement {
        subjects: vec![skill("Arcana"), skill("Religion")],
        scope: atlas_domain::ReplacementScope::Whole,
        condition: "you’re already trained in the selected skill".into(),
    });
    let branch = |token: &str| {
        Condition::All(vec![
            Condition::Test(GuardTest::Choice {
                producer: 0,
                option: 1,
                value: "religion".into(),
                label_token: Some(token.into()),
                label: None,
                parent: None,
            }),
            Condition::Test(GuardTest::PriorRank {
                subject: skill("Religion"),
                comparison: GrantComparison::AtLeast,
                rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
            }),
        ])
    };
    let owner = RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap();
    let show = |p: &ProficiencyOutcome, terms: &atlas_domain::RankContext| {
        notes(&owner, p, terms, &None, &Records::new())
    };
    terms.availability = Some(Condition::Any(vec![branch("PF2E.TraitDivine")]));
    let expected = [
        "If you choose Divine and you’re already trained in Religion, you can choose Arcana instead.",
    ];
    assert_eq!(show(&p, &terms), expected);
    let Condition::All(mut guards) = branch("PF2E.TraitDivine") else {
        unreachable!()
    };
    guards.reverse();
    terms.availability = Some(Condition::Any(vec![Condition::All(guards)]));
    assert_eq!(show(&p, &terms), expected);
    let general =
        ["If you’re already trained in the selected skill, you can choose Arcana instead."];
    terms.availability = Some(Condition::Any(vec![branch("PF2E.Unknown")]));
    assert_eq!(show(&p, &terms), general);
    terms.availability = Some(Condition::Any(vec![
        branch("PF2E.TraitDivine"),
        branch("PF2E.Unknown"),
    ]));
    assert_eq!(show(&p, &terms), general);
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
            &context(),
            &None,
            &Records::new()
        ),
        p.restrictions
    );
}

#[test]
fn names_the_bloodline_exception_and_preserves_unknown_negations() {
    let exception = |slug: &str| {
        Condition::Not(Box::new(Condition::Test(GuardTest::Option {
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
        Condition::Test(GuardTest::Choice {
            producer,
            option,
            value: "arcana".into(),
            label_token: None,
            label: None,
            parent: None,
        })
    };
    let alternatives = vec![choice(0, 0), choice(0, 1)];
    let any = Condition::Any(alternatives.clone());
    let all = Condition::All(alternatives);
    let remaining = |guard: &Condition| {
        remaining_condition(
            guard,
            &outcome,
            GuardRole::Activation,
            None,
            &grants::Coverage::default(),
        )
    };
    assert!(any.implied_by(&outcome));
    assert_eq!(remaining(&any), None);
    assert!(!all.implied_by(&outcome));
    assert_eq!(remaining(&all), Some(choice(0, 0)));
    assert!(!choice(1, 1).implied_by(&outcome));
    assert!(!choice(0, 0).implied_by(&outcome));
}

#[test]
fn focused_pick_uses_the_position_even_without_a_starting_rank() {
    let owner = RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap();
    let show = |p: &ProficiencyOutcome, terms: &atlas_domain::RankContext| {
        notes(&owner, p, terms, &None, &Records::new())
    };
    let mut p = ProficiencyOutcome::fixed(
        "/system/rules/2".into(),
        ProficiencySubject::Skill {
            name: "Medicine".into(),
        },
        ProficiencyRank::Trained,
    );
    p.selection = OutcomeSelection::Open;
    p.producer = Some(0);
    p.option = Some(4);
    p.decision = Some(ProficiencyDecision::Pick {
        position: 1,
        count: 2,
    });
    let mut terms = context();
    assert_eq!(
        show(&p, &terms),
        ["You can choose Medicine as your first skill."]
    );

    p.producer = Some(2);
    p.decision = Some(ProficiencyDecision::Pick {
        position: 2,
        count: 2,
    });
    let excluded = |producer, option| {
        Condition::Not(Box::new(Condition::Test(GuardTest::Choice {
            producer,
            option,
            value: "medicine".into(),
            label_token: None,
            label: None,
            parent: None,
        })))
    };
    terms.earlier_pick = Some(atlas_domain::SkillPickRef {
        producer: 0,
        option: Some(4),
    });
    p.eligibility = Some(excluded(0, 4));
    assert_eq!(
        show(&p, &terms),
        ["You can choose Medicine as your second skill if you chose a different skill first."]
    );
    let rank = Condition::Test(GuardTest::PriorRank {
        subject: p.subject.clone(),
        comparison: GrantComparison::Exact,
        rank: atlas_domain::ProficiencyState::Untrained,
    });
    for checks in [
        [rank.clone(), excluded(0, 4)],
        [excluded(0, 4), rank.clone()],
    ] {
        p.eligibility = Some(Condition::All(checks.into()));
        assert_eq!(
            show(&p, &terms),
            [
                "You can choose Medicine as your second skill if you’re untrained in it and chose a different skill first."
            ]
        );
    }
    for guard in [
        excluded(0, 3),
        // Producer 1 also precedes this pick. It belongs to another prompt.
        excluded(1, 4),
        excluded(2, 4),
        Condition::Any(vec![excluded(0, 4), rank]),
        Condition::Not(Box::new(excluded(0, 4))),
    ] {
        assert_eq!(
            remaining_condition(
                &guard,
                &p,
                GuardRole::Eligibility,
                terms.earlier_pick,
                &grants::Coverage::default()
            ),
            Some(guard)
        );
    }
    assert_eq!(
        remaining_condition(
            &excluded(0, 4),
            &p,
            GuardRole::Activation,
            terms.earlier_pick,
            &grants::Coverage::default()
        ),
        Some(excluded(0, 4))
    );
}
