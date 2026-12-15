use super::super::tests::{all, any, requirement};
use super::*;
use atlas_search::test_support::{input, open_input_fixture, record};
use serde_json::json;

#[test]
fn feature_needs_the_exact_unqualified_record_and_a_strictly_earlier_level() {
    let provider = RecordKey::parse("classes:8zn3cD6GSmoo1LW4").unwrap();
    let feature = "classfeatures:GJKJafDGuX4BeAeN";
    let support = Support {
        fact: Established::Feature {
            key: RecordKey::parse(feature).unwrap(),
            name: "Bravery".into(),
        },
        level: 3,
        location: SourceContentLocator {
            record: provider,
            owners: vec![],
            field: "/system/items/bravery/uuid".into(),
        },
    };
    let clause = |key: &str, qualification| {
        requirement(
            "Bravery",
            Fact::Record {
                record_key: key.into(),
                qualification,
            },
        )
    };
    let plain = clause(feature, ProgressionRecordQualification::Plain);
    assert!(support.matches(&plain, 8));
    assert!(!support.matches(&plain, 3));
    assert!(!support.matches(&plain, 2));
    assert!(!support.matches(
        &clause(feature, ProgressionRecordQualification::QualifiedIdentity),
        8
    ));
    assert!(!support.matches(
        &clause(
            "classfeatures:hmShTfPOcTaKgbf4",
            ProgressionRecordQualification::Plain
        ),
        8
    ));
}

#[test]
fn a_choice_or_dependent_feature_does_not_follow_from_the_schedule_alone() {
    let feature = |rules, prerequisites| {
        record(
            "classfeatures",
            "Item",
            json!({
                "_id":"GJKJafDGuX4BeAeN", "type":"feat", "name":"Bravery",
                "system":{"category":"classfeature","level":{"value":3}, "prerequisites":{"value":prerequisites},"rules":rules}
            }),
        )
    };
    let fixed = feature(json!([]), json!([]));
    assert_eq!(fixed_class_feature(&fixed.record, 3), Some("Bravery"));
    assert_eq!(fixed_class_feature(&fixed.record, 4), None);
    assert_eq!(
        fixed_class_feature(
            &feature(
                json!([{"key":"ChoiceSet","choices":[{"label":"A","value":"a"}]}]),
                json!([])
            )
            .record,
            3
        ),
        None
    );
    assert_eq!(
        fixed_class_feature(&feature(json!([]), json!([{"value":"fighter"}])).record, 3),
        None
    );
}

#[test]
fn history_never_covers_possession_and_only_surviving_branches_explain_it() {
    let class = record(
        "classes",
        "Item",
        json!({
            "_id":"bYDXk9HUMKOuym9h", "name":"Witch", "type":"class",
            "system":{"trainedSkills":{"value":["arcana"]}}
        }),
    );
    let key = class.record.key().clone();
    let mut entry = Entry::default();
    entry.training(&class.record);
    entry.0.entry(key.clone()).or_default().push(Support {
        fact: Established::EarlierGrant {
            key: RecordKey::parse("classfeatures:yksPhweBZYVCsE1A").unwrap(),
            name: "Familiar (Witch)".into(),
            capability: CompanionCapability::Familiar,
        },
        level: 1,
        location: SourceContentLocator {
            record: key.clone(),
            owners: vec![],
            field: "/system/items/familiar/uuid".into(),
        },
    });
    let (reader, _artifact) = open_input_fixture(input(vec![class], false)).unwrap();
    let route = Occurrence {
        kind: ProgressionAccessRole::Offer,
        provider: key.to_string(),
        target: "feats-srd:N7dTFxpjXGn4ddq8".into(),
        mechanism: Mechanism::ClassFeat {},
        route_level: Some(Level::Printed {}),
        printed_level: Some(2),
        id: "offer".into(),
        label: String::new(),
        notes: vec![],
        grant_choices: vec![],
        allow_duplicate: None,
        evidence: vec![],
        qualification: None,
    };
    let skill = |minimum| {
        requirement(
            "arcana",
            Fact::Proficiency {
                subject: ProficiencySubject::Skill {
                    name: "Arcana".into(),
                },
                minimum,
                rank_label: "rank".into(),
            },
        )
    };
    let trained = skill(ProficiencyRank::Trained);
    let familiar = requirement(
        "familiar",
        Fact::Companion {
            capability: CompanionCapability::Familiar,
        },
    );
    let check = |node, route: &Occurrence, policy| {
        let mut result = qualify(route, &[], &[node], None, None, &AwardSkills::default());
        result.prerequisite_policy = policy;
        let independent = result.route_requirements.clone();
        entry.apply(&reader, &key, route, &mut result);
        assert_eq!(result.route_requirements, independent);
        result
    };
    let first = Occurrence {
        printed_level: Some(1),
        ..route.clone()
    };
    let first_result = check(
        all("both", vec![trained.clone(), familiar.clone()]),
        &first,
        Policy::Applies,
    );
    assert_eq!(first_result.entry_evidence.len(), 1);
    assert_eq!(first_result.entry_evidence[0].kind, Kind::StartingSkill);
    assert_eq!(
        first_result.at_normal_entry().applicable(),
        std::slice::from_ref(&familiar)
    );
    let history = check(familiar.clone(), &route, Policy::Applies);
    assert_eq!(history.normal_entry, None);
    assert_eq!(history.entry_evidence[0].kind, Kind::PriorCompanionGrant);
    let both = check(
        all("both", vec![trained.clone(), familiar.clone()]),
        &route,
        Policy::Applies,
    );
    assert_eq!(
        both.at_normal_entry().applicable(),
        std::slice::from_ref(&familiar)
    );
    assert_eq!(both.entry_evidence.len(), 2);
    let either = check(
        any("either", vec![trained.clone(), familiar]),
        &route,
        Policy::Applies,
    );
    assert_eq!(either.normal_entry, Some(Residual::Covered));
    assert_eq!(either.entry_evidence.len(), 1);
    assert_eq!(either.entry_evidence[0].kind, Kind::StartingSkill);
    assert_eq!(either.entry_evidence[0].path, "arcana");
    assert_eq!(
        check(skill(ProficiencyRank::Expert), &route, Policy::Applies).normal_entry,
        None
    );
    for policy in [Policy::Waived, Policy::Unresolved] {
        assert_eq!(check(trained.clone(), &route, policy).normal_entry, None);
    }
    for level in [
        None,
        Some(Level::Granted { level: 2 }),
        Some(Level::Offered { level: 2 }),
    ] {
        assert_eq!(
            check(
                trained.clone(),
                &Occurrence {
                    route_level: level,
                    ..route.clone()
                },
                Policy::Applies
            )
            .normal_entry,
            None
        );
    }
}
