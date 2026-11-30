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
    for invalid in [
        request(json!([WEAPON, WEAPON])),
        request(json!(unique_keys)),
        request(json!([ACTION])),
        request(json!(["invalid-key"])),
        json!({"table_kind": "equipment", "record_keys": [WEAPON]}),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/search/table", Some(invalid))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    let mut stale = request(json!([WEAPON]));
    stale["expected_artifact_generation"] = json!("previous-generation");
    let (status, body) = fixture
        .json(Method::POST, "/api/search/table", Some(stale))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "artifact_generation_changed");
}
