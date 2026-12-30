use super::*;
use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
use atlas_app_model::SearchTableFacts;
use atlas_record::source_record::SourceNodeView;
use atlas_search::test_support::{prepare_source_fixture, record};
use serde_json::json;

#[test]
fn one_canonical_kind_family_must_cover_the_entire_scope() {
    for group in ["all_spells", "all_equipment"] {
        let children = root_kind::ROOT_KINDS
            .iter()
            .filter(|choice| choice.parent == Some(group))
            .map(|choice| choice.id)
            .collect::<Vec<_>>();
        let expected = if group == "all_spells" {
            SearchTableKind::Spells
        } else {
            SearchTableKind::Equipment
        };
        assert_eq!(table_kind_for_scope(&children), Some(expected));
        for child in children {
            assert_eq!(table_kind_for_scope(&[child]), Some(expected));
            assert_eq!(table_kind_for_scope(&[child, "background"]), None);
            assert_eq!(table_kind_for_scope(&[child, "creature"]), None);
        }
    }
    assert_eq!(
        table_kind_for_scope(&["background"]),
        Some(SearchTableKind::Backgrounds)
    );
    for (scope, expected) in [
        (&["creature"][..], SearchTableKind::Creatures),
        (&["ancestry"][..], SearchTableKind::Ancestries),
        (&["hazard"][..], SearchTableKind::Hazards),
        (
            &[
                "ancestry_feat",
                "class_feat",
                "general_feat",
                "skill_feat",
                "bonus_feat",
            ][..],
            SearchTableKind::Feats,
        ),
    ] {
        assert_eq!(table_kind_for_scope(scope), Some(expected));
    }
    for kind in [
        "ancestry_feature",
        "class_feature",
        "society_boon",
        "mythic_calling",
    ] {
        assert_eq!(table_kind_for_scope(&[kind]), None);
        assert_eq!(table_kind_for_scope(&["class_feat", kind]), None);
    }
    assert_eq!(table_kind_for_scope(&[]), None);
}

#[test]
fn table_page_preserves_key_order_and_projects_the_same_source_generation() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "equipment",
                        "Item",
                        json!({
                            "_id": "tableWeapon00001", "name": "Team Sword", "type": "weapon",
                            "system": {
                                "category": "martial", "group": "sword", "bulk": {"value": 0.1},
                                "price": {"value": {"gp": 1}, "per": 2},
                                "description": {"value":"<p data-visibility='gm'>Private.</p><p>Useful for testing. More here.</p>"}
                            }
                        }),
                    ),
                    record(
                        "equipment",
                        "Item",
                        json!({
                            "_id": "tableArmor000001", "name": "Team Armor", "type": "armor",
                            "system": {"category": "heavy", "group": "plate", "description": {"value":"<p>Sturdy armor.</p>"}}
                        }),
                    ),
                ],
                false,
            )?)
        },
    ));
    let expected_artifact_generation = f
        .worker
        .with_retrieval(&ReadExecutionContext::uncancellable(), |retrieval| {
            Ok(retrieval.artifact_generation()?)
        })
        .unwrap();
    let record_keys = vec![
        "equipment:tableWeapon00001".into(),
        "equipment:tableArmor000001".into(),
    ];
    let page = f
        .worker
        .search_table(
            SearchTableRequest {
                spell_offer: None,
                table_kind: SearchTableKind::Equipment,
                record_keys: record_keys.clone(),
                expected_artifact_generation: expected_artifact_generation.clone(),
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(page.artifact_generation, expected_artifact_generation);
    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.record_key.clone())
            .collect::<Vec<_>>(),
        record_keys
    );
    assert_eq!(
        page.rows[0].excerpt.as_ref().unwrap().text,
        "Useful for testing."
    );
    let SearchTableFacts::Equipment {
        category,
        group,
        unit_price,
        bulk,
    } = &page.rows[0].facts
    else {
        panic!("expected equipment facts");
    };
    assert_eq!(category.as_ref().unwrap().label, "Martial");
    assert_eq!(group.as_ref().unwrap().label, "Sword");
    assert_eq!(unit_price.as_deref(), Some("0.5 gp each"));
    assert_eq!(*bulk, Some(0.1));
}

#[test]
fn table_page_rejects_bad_or_duplicate_keys_before_retrieval() {
    let keys = [
        "equipment:tableWeapon00001".into(),
        "equipment:tableWeapon00001".into(),
    ];
    assert!(table_keys(&keys).is_err());
    assert!(table_keys(&["invalid".into()]).is_err());
    assert!(table_keys(&[]).is_err());
    let page = (0..101)
        .map(|i| format!("equipment:{i:016}"))
        .collect::<Vec<_>>();
    assert!(table_keys(&page[..100]).is_ok());
    assert!(table_keys(&page).is_err());
}

#[test]
fn background_table_keeps_authored_slots_and_conditional_training_choices() {
    use atlas_foundry_model::{SourceContext, admit_document_source};
    let bytes = serde_json::to_vec(&json!({
        "_id":"testBackground00",
        "type":"background",
        "system":{
            "boosts":{"0":{"value":["int","wis"]},"1":{"value":["str","dex","con","int","wis","cha"]}},
            "trainedSkills":{"value":["arcana"],"lore":["Academia Lore"]},
            "rules":[
                {"key":"ChoiceSet","flag":"skill","choices":[
                    {"label":"Performance","value":"performance"},
                    {"label":"Society","value":"society","predicate":["skill:society:rank:0"]}
                ]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","value":1}
            ]
        }
    })).unwrap();
    let source = admit_document_source("Item", SourceContext::new("test", "table", "$"), &bytes)
        .unwrap()
        .model
        .unwrap();
    let source =
        atlas_record::source_record::SourceBackedRecord::new("backgrounds", source).unwrap();
    let SourceNodeView::Item(item) = SourceNodeView::from(source.source()) else {
        panic!("expected a background item")
    };
    let creation = atlas_record::progression::CreationInput::read(&source);
    let supplement = creation.authored(&atlas_record::progression::RuleInputs::read(&source), None);
    let prepared = (supplement, Vec::new());
    let SearchTableFacts::Backgrounds {
        boosts,
        skill_groups,
        lore,
    } = facts::item_facts(SearchTableKind::Backgrounds, item, Some(&prepared), None).unwrap()
    else {
        panic!("expected background facts");
    };
    assert_eq!(boosts.len(), 2);
    assert_eq!(boosts[0].attributes[0].label, "Intelligence");
    assert!(!boosts[0].free);
    assert!(boosts[1].free);
    assert_eq!(skill_groups.len(), 2);
    assert_eq!(skill_groups[0].summary, "Arcana");
    assert_eq!(skill_groups[1].picks, 1);
    assert_eq!(skill_groups[1].options.len(), 2);
    assert!(skill_groups[1].options[0].eligibility.is_none());
    assert!(skill_groups[1].options[1].eligibility.is_some());
    assert!(
        skill_groups[1]
            .summary
            .starts_with("Choose Performance or Society if ")
    );
    let wire = serde_json::to_value(&skill_groups).unwrap();
    assert!(wire[1]["options"][0].get("eligibility").is_none());
    assert!(wire[1]["options"][1]["eligibility"].is_string());
    assert_eq!(lore, ["Academia Lore"]);
}

#[test]
fn hazard_table_defers_an_over_budget_field_in_one_content_batch() {
    let fixture =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 16, || {
            let hazards = [
                ("tableHazard00001", "Use a key.".into(), 0),
                (
                    "tableHazard00002",
                    "@UUID[Compendium.pf2e.Missing.Item.Missing]{option} ".repeat(1025),
                    -1,
                ),
            ];
            Ok(prepare_source_fixture(
                hazards
                    .into_iter()
                    .map(|(id, disable, stealth)| {
                        record(
                            "actors",
                            "Actor",
                            json!({
                                "_id": id, "name": id, "type": "hazard",
                                "system": {
                                    "attributes": {"stealth": {"value": stealth}},
                                    "details": {"disable": disable}
                                }
                            }),
                        )
                    })
                    .collect(),
                false,
            )?)
        }));
    let execution = ReadExecutionContext::uncancellable();
    let expected_artifact_generation = fixture
        .worker
        .with_retrieval(&execution, |retrieval| Ok(retrieval.artifact_generation()?))
        .unwrap();
    let request = SearchTableRequest {
        spell_offer: None,
        table_kind: SearchTableKind::Hazards,
        record_keys: vec![
            "actors:tableHazard00002".into(),
            "actors:tableHazard00001".into(),
        ],
        expected_artifact_generation,
    };
    let cancelled = ReadExecutionContext::tracked();
    cancelled.abandon();
    let error = fixture
        .worker
        .search_table(request.clone(), &cancelled)
        .unwrap_err();
    assert_eq!(
        error.into_app_error().code,
        AppErrorCode::OperationCancelled
    );

    let page = fixture.worker.search_table(request, &execution).unwrap();
    let metrics = fixture.worker.last_read_metrics();
    assert_eq!(metrics.prepared_content_batches, 1);
    assert_eq!(metrics.source_body_decodes, 2);
    assert_eq!(page.rows.len(), 2);
    for (row, (expected_dc, expected_disable)) in page.rows.iter().zip([
        (9, atlas_app_model::SearchTableRulesText::SeeRecord),
        (
            10,
            atlas_app_model::SearchTableRulesText::Text {
                text: "Use a key.".into(),
                truncated: false,
            },
        ),
    ]) {
        let SearchTableFacts::Hazards {
            detection_dc,
            disable,
            ..
        } = &row.facts
        else {
            panic!("expected hazard facts");
        };
        assert_eq!(detection_dc.value, Some(expected_dc.into()));
        assert_eq!(disable.as_ref(), Some(&expected_disable));
    }
}

#[test]
fn background_literals_keep_their_place_beside_admitted_training() {
    use atlas_foundry_model::{SourceContext, admit_document_source};
    let bytes = serde_json::to_vec(&json!({
        "_id":"testBackground00", "type":"background", "name":"Craftsperson",
        "system":{"trainedSkills":{"value":["crafting"],
          "lore":["local trade","","Sailing Lore","regional customs"]}}
    }))
    .unwrap();
    let source = admit_document_source("Item", SourceContext::new("test", "table", "$"), &bytes)
        .unwrap()
        .model
        .unwrap();
    let source =
        atlas_record::source_record::SourceBackedRecord::new("backgrounds", source).unwrap();
    let SourceNodeView::Item(item) = SourceNodeView::from(source.source()) else {
        unreachable!()
    };
    let input = atlas_record::progression::CreationInput::read(&source);
    let grants = atlas_record::progression::ProficiencySupport::default()
        .interpret_with_links(
            &atlas_record::progression::RuleInputs::read(&source),
            &[],
            &input,
        )
        .0
        .grants;
    let prepared = (
        input.authored(
            &atlas_record::progression::RuleInputs::read(&source),
            Some(&grants),
        ),
        grants,
    );
    let SearchTableFacts::Backgrounds {
        skill_groups, lore, ..
    } = facts::item_facts(SearchTableKind::Backgrounds, item, Some(&prepared), None).unwrap()
    else {
        unreachable!()
    };
    assert_eq!(skill_groups.len(), 1);
    assert_eq!(skill_groups[0].summary, "Crafting");
    assert_eq!(lore, ["local trade", "Sailing Lore", "regional customs"]);
}
