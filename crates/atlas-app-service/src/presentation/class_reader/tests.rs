use atlas_app_model::{RecordAddress, RecordBodyView, RecordDetailView, RecordSelection};
use atlas_record::progression::class_sources::CLASSES;
use atlas_search::test_support::{input, open_input_fixture, record};
use atlas_search::{AtlasRetrievalService, ListRecordsRequest, SearchPage};
use serde_json::json;

fn detail(retrieval: &AtlasRetrievalService, key: &str) -> RecordDetailView {
    crate::records::read_record_detail(
        retrieval,
        RecordSelection {
            address: RecordAddress {
                record_key: key.into(),
                owners: vec![],
                source_fingerprint: None,
            },
            spell_rank: None,
            fields: vec![],
            passage: None,
        },
        false,
    )
    .unwrap()
    .1
}

#[test]
fn class_feature_links_prefer_exact_lists_and_require_a_unique_class() {
    let class = |id: &str, name: &str, items| {
        record(
            "classes",
            "Item",
            json!({"_id":id,"name":name,"type":"class","system":{"items":items}}),
        )
    };
    let feature = |id: &str, label: &str, category, traits| {
        record(
            "classfeatures",
            "Item",
            json!({"_id":id,"name":label,"type":"feat","system":{
                "category":category,"traits":{"value":traits}
            }}),
        )
    };
    let grant = |id: &str| {
        json!({"name":"Listed feature","level":1,
            "uuid":format!("Compendium.pf2e.classfeatures.Item.{id}")})
    };
    let barbarian = CLASSES
        .iter()
        .find(|class| class.slug == "barbarian")
        .unwrap();
    let mut barbarian_class = class(
        barbarian.id,
        "Barbarian",
        json!({
            "first":grant("directFeature001"),
            "duplicate":grant("directFeature001"),
            "shared":grant("sharedFeature001"),
            "ordinary":grant("normalFeat000001"),
        }),
    );
    barbarian_class.content_hash = barbarian.sha256.into();
    let mut data = input(
        vec![
            barbarian_class,
            class(
                "wizardCustom0001",
                "Wizard",
                json!({"shared":grant("sharedFeature001")}),
            ),
            record(
                "classes",
                "Item",
                json!({
                    "_id":"fighterCustom001","name":"Fighter","type":"class",
                    "system":{"rules":[{"key":"GrantItem",
                        "uuid":"Compendium.pf2e.classfeatures.Item.directFeature001"}]}
                }),
            ),
            feature(
                "directFeature001",
                "Same name",
                "classfeature",
                ["wizard"].as_slice(),
            ),
            feature(
                "secondFeature001",
                "Same name",
                "classfeature",
                [].as_slice(),
            ),
            feature(
                "sharedFeature001",
                "Shared",
                "classfeature",
                ["barbarian"].as_slice(),
            ),
            feature(
                "normalFeat000001",
                "Class feat",
                "class",
                ["barbarian"].as_slice(),
            ),
            feature(
                "traitFeature0001",
                "Class option",
                "classfeature",
                ["barbarian"].as_slice(),
            ),
            feature(
                "mixedFeature0001",
                "Mixed",
                "classfeature",
                ["barbarian", "wizard"].as_slice(),
            ),
            feature(
                "extraFeature0001",
                "Archetype",
                "classfeature",
                ["barbarian", "archetype"].as_slice(),
            ),
            feature(
                "customFeature001",
                "Custom match",
                "classfeature",
                ["wizard"].as_slice(),
            ),
        ],
        false,
    );
    data.context.reference_preparation = Some(crate::progression::graph_preparation());
    let hash = data.context.preparation_sha256().unwrap();
    for entry in &mut data.records {
        entry.preparation_context_hash.clone_from(&hash);
    }
    let (retrieval, _artifact) = open_input_fixture(data).unwrap();

    for id in ["directFeature001", "traitFeature0001"] {
        let presentation = detail(&retrieval, &format!("classfeatures:{id}")).presentation;
        let link = presentation.class_feature_class.unwrap();
        assert_eq!(link.record_key, format!("classes:{}", barbarian.id), "{id}");
        assert_eq!(link.title, "Barbarian");
    }
    for id in [
        "secondFeature001",
        "sharedFeature001",
        "normalFeat000001",
        "mixedFeature0001",
        "extraFeature0001",
        "customFeature001",
    ] {
        let presentation = detail(&retrieval, &format!("classfeatures:{id}")).presentation;
        assert!(
            serde_json::to_value(presentation)
                .unwrap()
                .get("class_feature_class")
                .is_none(),
            "{id}"
        );
    }
}

#[test]
fn a_changed_spell_feature_is_rejected_before_class_search() {
    let mut data = input(
        vec![record(
            "classfeatures",
            "Item",
            json!({
                "_id":"AvNbdGSOTWNRgcxs","name":"Cleric Spellcasting","type":"feat",
                "system":{"category":"classfeature","description":{"value":"Edited rules"}}
            }),
        )],
        false,
    );
    data.context.reference_preparation = Some(crate::progression::graph_preparation());
    data.records[0].preparation_context_hash = data.context.preparation_sha256().unwrap();
    let error = open_input_fixture(data)
        .err()
        .expect("changed source was published");
    assert!(
        error
            .to_string()
            .contains("Spell source changed for classfeatures:AvNbdGSOTWNRgcxs"),
        "{error}"
    );
}

#[test]
fn class_spell_searches_apply_the_projected_filters_and_verify_feature_provenance() {
    let class = |slug: &str, name: &str, feature: &str| {
        let source = CLASSES.iter().find(|class| class.slug == slug).unwrap();
        let items = if feature.is_empty() {
            json!({})
        } else {
            json!({"spells":{
                "name":"Spellcasting","level":1,"uuid":format!("Compendium.pf2e.classfeatures.Item.{feature}")
            }})
        };
        let mut record = record(
            "classes",
            "Item",
            json!({"_id":source.id,"name":name,"type":"class","system":{"items":items}}),
        );
        record.content_hash = source.sha256.into();
        record
    };
    let mut wizard_feature = record(
        "classfeatures",
        "Item",
        json!({
            "_id":"S6WW4Yyg4XonXGHD","name":"Wizard Spellcasting","type":"feat",
            "system":{"category":"classfeature"}
        }),
    );
    wizard_feature.content_hash =
        "0ff83eab74738cf4c52cbd4e77dbbc29cf1f03bcd9dd407c67e8ccc1b443270f".into();
    let mut witch_feature = record(
        "classfeatures",
        "Item",
        json!({
            "_id":"zT6QiTMxxj8JYoN9","name":"Witch Spellcasting","type":"feat",
            "system":{"category":"classfeature"}
        }),
    );
    witch_feature.content_hash =
        "706b2c271a14b28009a026e42cce10be6fe40d3e47b1d7b27690e46f1bdbffd6".into();
    let spell = |id, name, traits, traditions| {
        json!({
            "_id":id,"name":name,"type":"spell","system":{
                "level":{"value":1},"traits":{"value":traits,"traditions":traditions}
            }
        })
    };
    let mut ritual = spell(
        "spellRitual00001",
        "Ritual",
        [].as_slice(),
        ["arcane"].as_slice(),
    );
    ritual["system"]["ritual"] = json!({"primary":{"check":"Arcana (expert)"}});
    let mut data = input(
        vec![
            class("wizard", "Wizard", "S6WW4Yyg4XonXGHD"),
            wizard_feature,
            class("witch", "Witch", "zT6QiTMxxj8JYoN9"),
            witch_feature,
            class("cleric", "Cleric", "AvNbdGSOTWNRgcxs"),
            // Without the referenced feature, the class alone cannot vouch for a list.
            class("ranger", "Ranger", ""),
            class("fighter", "Fighter", ""),
            record(
                "classes",
                "Item",
                json!({"_id":"wizardCustom0001","name":"Wizard","type":"class"}),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "spellCantrip0001",
                    "Arcane cantrip",
                    ["cantrip"].as_slice(),
                    ["arcane"].as_slice(),
                ),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "spellRegular0001",
                    "Arcane spell",
                    [].as_slice(),
                    ["arcane"].as_slice(),
                ),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "spellDivine00001",
                    "Divine spell",
                    [].as_slice(),
                    ["divine"].as_slice(),
                ),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "spellFocus000001",
                    "Wizard focus",
                    ["focus", "wizard"].as_slice(),
                    [].as_slice(),
                ),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "rangerFocus00001",
                    "Ranger focus",
                    ["focus", "ranger"].as_slice(),
                    [].as_slice(),
                ),
            ),
            record(
                "spells",
                "Item",
                spell(
                    "spellFocusCantrp",
                    "Wizard focus cantrip",
                    &["cantrip", "wizard"],
                    &[],
                ),
            ),
            record("spells", "Item", ritual),
        ],
        false,
    );
    data.context.reference_preparation = Some(crate::progression::graph_preparation());
    let hash = data.context.preparation_sha256().unwrap();
    for entry in &mut data.records {
        entry.preparation_context_hash.clone_from(&hash);
    }
    let (retrieval, _artifact) = open_input_fixture(data).unwrap();
    let search = |id| {
        let RecordBodyView::Class(view) = detail(&retrieval, &format!("classes:{id}"))
            .presentation
            .body
        else {
            panic!("expected class");
        };
        // Even a verified spell list on its own cannot supply a base table.
        assert!(view.advancement.casting.is_none());
        view.spell_search
    };
    let matching = |action: &atlas_app_model::ReferenceFilterActionView| {
        retrieval
            .list_records(ListRecordsRequest::new(
                Some(&action.predicate),
                SearchPage::first(10).unwrap(),
            ))
            .unwrap()
            .records
            .into_iter()
            .map(|record| record.name.as_value().unwrap().clone())
            .collect::<Vec<_>>()
    };
    let wizard = search("RwjIZzIxzPpUglnK").unwrap();
    assert_eq!(wizard.traditions[0].label, "Arcane spells");
    assert_eq!(
        matching(&wizard.traditions[0]),
        ["Arcane cantrip", "Arcane spell"]
    );
    assert_eq!(
        matching(&wizard.focus.unwrap()),
        ["Wizard focus", "Wizard focus cantrip"]
    );
    let witch = search("bYDXk9HUMKOuym9h").unwrap();
    assert_eq!(
        witch.tradition_choice.as_deref(),
        Some("Spells by patron tradition")
    );
    assert_eq!(witch.traditions.len(), 4);
    assert_eq!(matching(&witch.traditions[1]), ["Divine spell"]);
    let ranger = search("Yix76sfxrIlltSTJ").unwrap();
    assert!(ranger.traditions.is_empty());
    assert_eq!(matching(&ranger.focus.unwrap()), ["Ranger focus"]);
    for id in ["EizrWvUPMS67Pahd", "8zn3cD6GSmoo1LW4", "wizardCustom0001"] {
        assert!(search(id).is_none(), "{id}");
    }
}
