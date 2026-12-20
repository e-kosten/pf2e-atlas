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
        assert!(input.authored(&owner, Some(&grants)).is_none());
        assert!(matches!(
            input.project(None, &[]).skill_training,
            Field::Missing
        ));
        let authored = input.authored(&owner, None).unwrap();
        let checked = StartingGroup::for_background(None, &grants);
        assert_eq!(checked, authored.groups);
        assert_eq!(checked.len(), 1);
        assert_eq!((checked[0].picks, checked[0].optional), (1, optional));
        for prepared in [
            input.project(None, &grants),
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
    let extra = input.authored(&source, Some(&grants)).unwrap();
    assert_eq!(
        extra.lore,
        [(0, "local trade".into()), (1, "regional customs".into())]
    );
    let withheld = input.authored(&source, Some(&[])).unwrap();
    assert_eq!(withheld.lore[2], (2, "Sailing Lore".into()));
    assert!(extra.groups.is_empty());
    assert!(StartingGroup::for_background(Some(&extra), &[]).is_empty());
}
