use super::{ACTION, Fixture, Method, StatusCode, Value, json};
use atlas_search::test_support::record;

const ARMOR: &str = "equipment:tablearmor000001";
const WEAPON: &str = "equipment:tableweapon00001";

fn fixture() -> Fixture {
    Fixture::with_reference_data(
        false,
        None,
        None,
        16,
        vec![
            record(
                "equipment",
                "Item",
                json!({
                    "_id": "tablearmor000001",
                    "type": "armor",
                    "name": "Zeta Armor",
                    "system": {
                        "category": "heavy",
                        "group": "plate",
                        "price": {"value": {"gp": 5}},
                        "description": {"value": "<p>Armored plates cover the wearer.</p>"}
                    }
                }),
            ),
            record(
                "equipment",
                "Item",
                json!({
                    "_id": "tableweapon00001",
                    "type": "weapon",
                    "name": "Alpha Sword",
                    "system": {
                        "category": "martial",
                        "group": "sword",
                        "price": {"value": {"sp": 4}, "per": 2},
                        "description": {
                            "value": "<p data-visibility='gm'>Secret.</p><p>A balanced blade.</p>",
                            "gm": "<p>More secrets.</p>"
                        }
                    }
                }),
            ),
        ],
    )
}

#[tokio::test]
async fn search_table_enriches_the_ranked_page_keys_with_typed_facts() {
    let fixture = fixture();
    let filter = json!({"kind": "in", "field": "kind", "values": ["all_equipment"]});
    let (status, editor) = fixture
        .json(
            Method::POST,
            "/api/filters/editor",
            Some(json!({"filter": filter, "include_search_toolbar": true})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{editor}");
    assert_eq!(editor["search_toolbar"]["table_kind"], "equipment");

    let (status, page) = fixture
        .json(
            Method::POST,
            "/api/search/page",
            Some(json!({
                "criteria": {"kind": "list_records", "filter": filter},
                "page": {"number": 1, "size": 2}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.get("table_kind").is_none());
    let keys: Vec<_> = page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["record"]["record_key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, [WEAPON, ARMOR]);

    let (status, table) = fixture
        .json(
            Method::POST,
            "/api/search/table",
            Some(json!({
                "table_kind": "equipment",
                "record_keys": keys,
                "expected_artifact_generation": page["artifact_generation"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{table}");
    assert_eq!(table["artifact_generation"], page["artifact_generation"]);
    assert_eq!(table["table_kind"], "equipment");
    let rows = table["rows"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["record_key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        keys
    );
    assert_eq!(rows[0]["facts"]["category"]["value"], "martial");
    assert_eq!(rows[0]["facts"]["group"]["value"], "sword");
    assert_eq!(rows[0]["excerpt"]["text"], "A balanced blade.");
    assert_eq!(rows[1]["facts"]["category"]["value"], "heavy");
    assert_eq!(rows[1]["facts"]["group"]["value"], "plate");
}

#[tokio::test]
async fn search_table_rejects_bad_batches_and_stale_generation() {
    let fixture = fixture();
    let (status, page) = fixture
        .json(
            Method::POST,
            "/api/search/page",
            Some(json!({
                "criteria": {"kind": "list_records", "filter": null},
                "page": {"number": 1, "size": 1}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let generation = &page["artifact_generation"];
    let request = |keys: Value| {
        json!({
            "table_kind": "equipment",
            "record_keys": keys,
            "expected_artifact_generation": generation
        })
    };
    let unique_keys: Vec<_> = (0..101).map(|i| format!("equipment:{i:016x}")).collect();
    for (invalid, reason) in [
        (request(json!([WEAPON, WEAPON])), "must be unique"),
        (request(json!(unique_keys)), "1 to 100"),
        (request(json!([ACTION])), "requested table"),
        (request(json!(["invalid-key"])), "Invalid table record key"),
        (
            json!({"table_kind": "equipment", "record_keys": [WEAPON]}),
            "expected_artifact_generation",
        ),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/search/table", Some(invalid))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
        assert!(
            body["message"].as_str().unwrap().contains(reason),
            "{reason}: {body}"
        );
    }

    let mut stale = request(json!([WEAPON]));
    stale["expected_artifact_generation"] = json!("previous-generation");
    let (status, body) = fixture
        .json(Method::POST, "/api/search/table", Some(stale))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "artifact_generation_changed");
}

#[tokio::test]
async fn comparison_tables_return_checked_root_facts_and_public_text() {
    let fixture = Fixture::with_reference_data(
        false,
        None,
        None,
        16,
        vec![
            record(
                "actors",
                "Actor",
                json!({
                    "_id": "tableCreature001", "type": "npc", "name": "Still Pool Hunter",
                    "system": {
                        "details": {"level": {"value": 0}},
                        "attributes": {
                            "ac": {"value": 15}, "hp": {"max": 12},
                            "speed": {"value": 0, "otherSpeeds": [
                                {"type": "swim", "value": 25}, {"type": "climb", "value": 10}
                            ]}
                        },
                        "saves": {"fortitude": {"value": 0}, "reflex": {"value": 4}, "will": {"value": -1}},
                        "traits": {"size": {"value": "sm"}}
                    }
                }),
            ),
            record(
                "actors",
                "Actor",
                json!({
                    "_id": "tableHazard00001", "type": "hazard", "name": "Rune Trap",
                    "system": {
                        "attributes": {"stealth": {"value": -1}},
                        "details": {
                            "isComplex": false,
                            "description": "<p>A metal plate conceals a rune.</p>",
                            "disable": "<p>@Check[type:thievery|dc:20|showDC:all] or @UUID[Compendium.pf2e.spells.Item.tableSpell000001].</p><p data-visibility='gm'>Secret.</p>"
                        }
                    }
                }),
            ),
            record(
                "spells",
                "Item",
                json!({
                    "_id": "tableSpell000001", "type": "spell", "name": "Suppress Rune"
                }),
            ),
            record(
                "feats",
                "Item",
                json!({
                    "_id": "tableFeat0000001", "type": "feat", "name": "Field Clinic",
                    "system": {
                        "category": "skill", "actionType": {"value": "reaction"},
                        "prerequisites": {"value": [{"value": "trained in Medicine or Nature"}, {"value": "Terrain Expertise"}]},
                        "description": {"value": "<p>You can treat injuries quickly.</p>"}
                    }
                }),
            ),
            record(
                "ancestries",
                "Item",
                json!({
                    "_id": "tableAncestry001", "type": "ancestry", "name": "Lake Folk",
                    "system": {
                        "hp": 8, "size": "med", "speed": 25, "vision": "low-light-vision",
                        "boosts": {"0": {"value": ["str","dex","con","int","wis","cha"]}, "1": {"value": ["str","dex"]}},
                        "flaws": {"0": {"value": ["con"]}}
                    }
                }),
            ),
        ],
    );

    for (scope, kind, key) in [
        ("creature", "creatures", "actors:tableCreature001"),
        ("hazard", "hazards", "actors:tableHazard00001"),
        ("skill_feat", "feats", "feats:tableFeat0000001"),
        ("ancestry", "ancestries", "ancestries:tableAncestry001"),
    ] {
        let filter = json!({"kind": "in", "field": "kind", "values": [scope]});
        let (status, editor) = fixture
            .json(
                Method::POST,
                "/api/filters/editor",
                Some(json!({
                    "filter": filter, "include_search_toolbar": true
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{editor}");
        assert_eq!(editor["search_toolbar"]["table_kind"], kind);

        let (status, page) = fixture
            .json(
                Method::POST,
                "/api/search/page",
                Some(json!({
                    "criteria": {"kind": "list_records", "filter": filter},
                    "page": {"number": 1, "size": 10}
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let keys: Vec<_> = page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["record"]["record_key"].as_str().unwrap())
            .collect();
        let position = keys.iter().position(|row_key| *row_key == key).unwrap();

        let (status, table) = fixture
            .json(
                Method::POST,
                "/api/search/table",
                Some(json!({
                    "table_kind": kind,
                    "record_keys": keys,
                    "expected_artifact_generation": page["artifact_generation"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{table}");
        let rows = table["rows"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row["record_key"].as_str().unwrap())
                .collect::<Vec<_>>(),
            keys
        );
        let row = &rows[position];
        let facts = &row["facts"];
        assert_eq!(facts["kind"], kind);
        match kind {
            "creatures" => {
                assert_eq!(facts["armor_class"]["value"], 15);
                assert_eq!(facts["saves"]["fortitude"]["value"], 0);
                assert_eq!(facts["saves"]["will"]["value"], -1);
                assert_eq!(facts["land_speed"]["value"], 0);
                assert_eq!(
                    facts["movement"]["value"][0]["movement_type"]["value"],
                    "swim"
                );
                assert_eq!(facts["movement"]["value"][0]["feet"]["value"], 25);
                assert_eq!(
                    facts["movement"]["value"][1]["movement_type"]["value"],
                    "climb"
                );
                assert_eq!(facts["movement"]["value"][1]["feet"]["value"], 10);
                assert!(row.get("excerpt").is_none());
            }
            "hazards" => {
                assert_eq!(facts["complex"]["value"], false);
                assert_eq!(facts["stealth"]["value"], -1);
                assert_eq!(facts["detection_dc"]["value"], 9);
                assert_eq!(
                    facts["disable"]["text"],
                    "DC 20 Thievery check or Suppress Rune."
                );
                assert_eq!(row["excerpt"]["text"], "A metal plate conceals a rune.");
            }
            "feats" => {
                assert_eq!(facts["action_cost"]["value"]["glyph"], "reaction");
                assert_eq!(
                    facts["prerequisites"]["text"],
                    "trained in Medicine or Nature\nTerrain Expertise"
                );
                assert_eq!(row["excerpt"]["text"], "You can treat injuries quickly.");
            }
            "ancestries" => {
                assert_eq!(facts["hit_points"]["value"], 8);
                assert_eq!(facts["vision"]["value"]["value"], "low-light-vision");
                assert_eq!(facts["boosts"]["value"][0]["free_choice"], true);
                assert_eq!(
                    facts["boosts"]["value"][1]["choices"]["value"][1]["value"],
                    "dex"
                );
                assert_eq!(
                    facts["flaws"]["value"][0]["choices"]["value"][0]["value"],
                    "con"
                );
                assert!(row.get("excerpt").is_none());
            }
            _ => unreachable!(),
        }

        let (status, error) = fixture
            .json(
                Method::POST,
                "/api/search/table",
                Some(json!({
                    "table_kind": "equipment",
                    "record_keys": keys,
                    "expected_artifact_generation": page["artifact_generation"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    }
}
