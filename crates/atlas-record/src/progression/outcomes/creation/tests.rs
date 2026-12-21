use super::*;
use crate::progression::tests::record;
use serde_json::{Value, json};

fn background(system: Value) -> SourceBackedRecord {
    record(
        "backgrounds",
        json!({"type":"background","name":"Craftsperson","_id":"Craftsperson0001","system":system}),
    )
}

#[test]
fn direct_input_retains_empty_missing_null_and_invalid_training() {
    for (system, expected) in [
        (json!({}), "missing"),
        (json!({"trainedSkills":{"value":null}}), "null"),
        (
            json!({"trainedSkills":{"value":["not-a-skill"]}}),
            "invalid",
        ),
        (json!({"trainedSkills":{"value":[]}}), "empty"),
    ] {
        let owner = background(system);
        let input = CreationInput::read(&owner);
        let actual = match input.project(None, &[]).skill_training {
            Field::Value(names) if names.is_empty() => "empty",
            Field::Missing => "missing",
            Field::Null => "null",
            Field::Invalid(_) => "invalid",
            other => panic!("{other:?}"),
        };
        assert_eq!(actual, expected);
    }
}

#[test]
fn a_decline_is_distinct_from_a_required_choice_and_survives_projection() {
    for optional in [true, false] {
        let owner = background(json!({"rules":[
            {"key":"ChoiceSet","flag":"skill","allowNoSelection":optional,
              "choices":[{"value":"crafting"},{"value":"society"}]},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.pf2e.rulesSelections.skill}.rank","value":1}
        ]}));
        let input = CreationInput::read(&owner);
        let grants = proficiency_evidence(&owner).grants;
        assert!(
            input
                .authored(&crate::progression::RuleInputs::read(&owner), Some(&grants))
                .is_none()
        );
        assert!(matches!(
            input.project(None, &[]).skill_training,
            Field::Missing
        ));
        let authored = input
            .authored(&crate::progression::RuleInputs::read(&owner), None)
            .unwrap();
        let checked =
            StartingGroup::from_training(None, grants.iter().flat_map(|g| &g.alternatives));
        assert_eq!(checked, authored.groups);
        assert_eq!(checked.len(), 1);
        assert_eq!((checked[0].picks, checked[0].optional), (1, optional));
        for prepared in [
            input.project(None, grants.iter().flat_map(|g| &g.alternatives)),
            input.project(Some(&authored), &[]),
        ] {
            assert_eq!(
                prepared.skill_training.value().unwrap(),
                ["crafting", "society"]
            );
        }
    }
}

#[test]
fn prior_training_does_not_supply_the_initial_rank() {
    let candidate = named_skill("crafting").unwrap();
    let mut row =
        ProficiencyOutcome::fixed("test".into(), candidate.clone(), ProficiencyRank::Expert);
    let prior = ActivationCondition::Test(GuardTest::PriorRank {
        subject: candidate,
        comparison: GrantComparison::AtLeast,
        rank: ProficiencyState::Ranked(ProficiencyRank::Trained),
    });
    row.eligibility = Some(prior.clone());
    assert!(StartingOption::from_row(&row).is_none());
    row.eligibility = Some(ActivationCondition::Not(Box::new(prior)));
    row.change = ProficiencyChange::IncreaseOne;
    assert!(StartingOption::from_row(&row).is_none());
    row.rank = ProficiencyRank::Trained;
    assert!(StartingOption::from_row(&row).is_some());
    row.lifetime = atlas_domain::GrantLifetime::daily(vec![]);
    assert!(StartingOption::from_row(&row).is_none());
}

#[test]
fn unrecognized_lore_is_display_only_in_an_admitted_background() {
    let source = background(
        json!({"trainedSkills":{"value":["crafting"],"lore":["local trade", "", "regional customs", "Sailing Lore"]}}),
    );
    let input = CreationInput::read(&source);
    let grants = proficiency_evidence(&source).grants;
    let extra = input
        .authored(
            &crate::progression::RuleInputs::read(&source),
            Some(&grants),
        )
        .unwrap();
    assert_eq!(
        extra.lore,
        [(0, "local trade".into()), (1, "regional customs".into())]
    );
    let withheld = input
        .authored(&crate::progression::RuleInputs::read(&source), Some(&[]))
        .unwrap();
    assert_eq!(withheld.lore[2], (2, "Sailing Lore".into()));
    assert!(extra.groups.is_empty());
    assert!(StartingGroup::from_training(Some(&extra), &[]).is_empty());
}

#[test]
fn class_skill_choices_require_one_uncontested_prompt_before_a_starting_rank_write() {
    let choice = json!({"key":"ChoiceSet","flag":"skill","choices":[{"value":"athletics"}]});
    let rank = json!({"key":"ActiveEffectLike","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","mode":"upgrade","value":1});
    let read = |rules: Value| {
        let class = record(
            "classes",
            json!({"_id":"TestClass0000001","name":"Test","type":"class","system":{"rules":rules}}),
        );
        let inputs = RuleInputs::read(&class);
        let grants = proficiency_evidence(&class).grants;
        let choice = inputs.class_skill_choice(Some(&grants));
        assert_eq!(choice, inputs.class_skill_choice(None));
        choice
    };
    let other = json!({"key":"ChoiceSet","flag":"another","choices":123});
    assert_eq!(
        read(json!([choice, other, rank])),
        Some(vec!["athletics".to_owned()])
    );
    let mut selected = choice.clone();
    selected["selection"] = json!("athletics");
    let mut unknown = choice.clone();
    unknown["choices"][0]["value"] = json!("unknown");
    let mut early = rank.clone();
    early["phase"] = json!("beforeDerived");
    assert_eq!(
        read(json!([choice, early])),
        Some(vec!["athletics".to_owned()])
    );
    let mut optional = choice.clone();
    optional["allowNoSelection"] = json!(true);
    let mut conditional = choice.clone();
    conditional["choices"][0]["predicate"] = json!(["skill:athletics:rank:1"]);
    let mut later = rank.clone();
    later["phase"] = json!("beforeRoll");
    for rules in [
        json!([choice, {"key":"ChoiceSet","flag":"skill","choices":123}, rank]),
        json!([rank, choice]),
        json!([choice, choice, rank]),
        json!([selected, rank]),
        json!([unknown, rank]),
        json!([choice, later]),
        json!([conditional, rank]),
        json!([optional, rank]),
    ] {
        assert_eq!(read(rules.clone()), None, "{rules}");
    }
}
