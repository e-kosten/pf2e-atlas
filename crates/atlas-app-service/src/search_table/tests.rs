use super::*;
use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
use atlas_app_model::SearchTableFacts;
use atlas_search::test_support::{open_source_fixture, record};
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
    assert_eq!(table_kind_for_scope(&[]), None);
}

#[test]
fn table_page_preserves_key_order_and_projects_the_same_source_generation() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(open_source_fixture(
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
                table_kind: SearchTableKind::Equipment,
                record_keys: record_keys.clone(),
                expected_artifact_generation,
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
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
    assert!(table_keys(&vec!["equipment:tableWeapon00001".into(); MAX_ROWS + 1]).is_err());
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
    let SourceNodeView::Item(item) = SourceNodeView::from(&source) else {
        panic!("expected a background item");
    };
    let key = RecordKey::parse("backgrounds:testBackground00").unwrap();
    let SearchTableFacts::Backgrounds {
        boosts,
        trained_skills,
        skill_choices,
        lore,
    } = facts::table_facts(SearchTableKind::Backgrounds, item, &key, None).unwrap()
    else {
        panic!("expected background facts");
    };
    assert_eq!(boosts.len(), 2);
    assert_eq!(boosts[0].attributes[0].label, "Intelligence");
    assert!(!boosts[0].free);
    assert!(boosts[1].free);
    assert_eq!(trained_skills.len(), 1);
    assert_eq!(trained_skills[0].label, "Arcana");
    assert_eq!(skill_choices.len(), 1);
    assert_eq!(skill_choices[0].skills.len(), 2);
    assert!(skill_choices[0].conditional);
    assert_eq!(lore, ["Academia Lore"]);
}
