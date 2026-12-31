use super::*;

#[test]
fn browser_contract_uses_the_openapi_artifact_and_protocol_revision() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let contract = build_contract::load(&root).unwrap();
    assert_eq!(contract.identifier, crate::compatibility::CONTRACT);
    assert_eq!(
        contract.watched_paths,
        [
            root.join(build_contract::METADATA),
            root.join(build_contract::SCHEMA)
        ]
    );
}

#[test]
fn strike_roll_schema_separates_attack_and_damage_fields() {
    let document = crate::openapi().unwrap();
    let schemas = &document["components"]["schemas"];
    let request = &schemas["RollEncounterStrikeRequest"];
    assert_eq!(request["additionalProperties"], false);
    assert!(
        request["required"]
            .as_array()
            .unwrap()
            .contains(&json!("action"))
    );
    assert!(request["properties"].get("attack_number").is_none());

    let action = &schemas["StrikeRollAction"];
    let attack = &action["oneOf"][0];
    let damage = &action["oneOf"][1];
    assert_eq!(attack["properties"]["kind"]["enum"], json!(["attack"]));
    assert_eq!(attack["properties"]["attack_number"]["minimum"], 1);
    assert_eq!(attack["properties"]["attack_number"]["maximum"], 3);
    assert_eq!(
        damage["properties"],
        json!({"kind":{"type":"string","enum":["damage"]}})
    );

    let result = &schemas["StrikeRollResult"];
    let attack = &result["oneOf"][0];
    let damage = &result["oneOf"][1];
    assert_eq!(attack["properties"]["kind"]["enum"], json!(["attack"]));
    assert_eq!(damage["properties"]["kind"]["enum"], json!(["damage"]));
    assert!(
        attack["required"]
            .as_array()
            .unwrap()
            .contains(&json!("attack_modifier"))
    );
    assert!(attack["properties"].get("damage").is_none());
    assert!(
        damage["required"]
            .as_array()
            .unwrap()
            .contains(&json!("persistent_total"))
    );
    assert!(damage["properties"].get("attack_modifier").is_none());
}

#[test]
fn difficulty_reference_accepts_omission_and_emits_explicit_nulls() {
    use atlas_app_model::{
        EncounterDifficultyReferenceView, PreviewEncounterDifficultyRequest,
        SetEncounterDifficultyRequest,
    };

    for (reference, expected) in [
        (json!({}), (None, None)),
        (
            json!({"party_level": null, "party_size": null}),
            (None, None),
        ),
        (
            json!({"party_level": 5, "party_size": 4}),
            (Some(5), Some(4)),
        ),
    ] {
        let body = json!({"expected_revision": 1, "reference": reference});
        let save: SetEncounterDifficultyRequest = serde_json::from_value(body.clone()).unwrap();
        let preview: PreviewEncounterDifficultyRequest = serde_json::from_value(body).unwrap();
        assert_eq!(
            (save.reference.party_level, save.reference.party_size),
            expected
        );
        assert_eq!(preview.reference, save.reference);
    }

    assert_eq!(
        serde_json::to_value(EncounterDifficultyReferenceView::default()).unwrap(),
        json!({"party_level": null, "party_size": null})
    );

    let document = crate::openapi().unwrap();
    let schemas = &document["components"]["schemas"];
    let input = &schemas["EncounterDifficultyReferenceInput"];
    let view = &schemas["EncounterDifficultyReferenceView"];
    assert!(input.get("required").is_none());
    assert_eq!(view["required"], json!(["party_level", "party_size"]));
    for field in ["party_level", "party_size"] {
        assert_eq!(
            input["properties"][field]["type"],
            json!(["integer", "null"])
        );
        assert_eq!(
            view["properties"][field]["type"],
            json!(["integer", "null"])
        );
    }
    for request in [
        "SetEncounterDifficultyRequest",
        "PreviewEncounterDifficultyRequest",
    ] {
        assert_eq!(
            schemas[request]["properties"]["reference"]["$ref"],
            "#/components/schemas/EncounterDifficultyReferenceInput"
        );
    }
}

#[test]
fn schema_preserves_wire_contract_edges() {
    let document = crate::openapi().unwrap();
    let schemas = &document["components"]["schemas"];
    for name in crate::router::CLOSED_TAGGED_SCHEMAS {
        for variant in schemas[name]["oneOf"].as_array().unwrap() {
            let keyword = if variant["allOf"].is_array() {
                "unevaluatedProperties"
            } else {
                "additionalProperties"
            };
            assert_eq!(variant[keyword], false, "{name}: {variant}");
        }
    }
    assert!(
        serde_json::from_value::<atlas_domain::ResultSort>(
            json!({"kind": "relevance", "extra": true})
        )
        .is_err()
    );
    assert_eq!(schemas["QueryPredicate"]["unevaluatedProperties"], false);
    let predicate = json!({"kind": "boolean_constant", "value": true, "clause_id": "fixture"});
    assert!(serde_json::from_value::<atlas_domain::QueryPredicate>(predicate.clone()).is_ok());
    let mut invalid = predicate;
    invalid["extra"] = json!(true);
    assert!(serde_json::from_value::<atlas_domain::QueryPredicate>(invalid).is_err());

    let fact = serde_json::to_value(atlas_app_model::FactView::<String> {
        state: atlas_domain::QueryFieldState::Missing,
        value: None,
    })
    .unwrap();
    assert_eq!(fact, json!({"state": "missing", "value": null}));
    let fact_schema = &schemas["FactView_String"];
    assert!(
        fact_schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("value"))
    );
    assert!(
        fact_schema["properties"]["value"]["anyOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|variant| variant["type"] == "null")
    );

    assert_eq!(
        schemas["CompatibilityConflict"]["additionalProperties"],
        false
    );
    assert!(
        schemas["AppError"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!("code"))
    );
    for (name, fields) in [
        ("AppReadinessView", &["artifact_generation"][..]),
        ("SavedListItemNoteView", &["note"][..]),
        (
            "EncounterParticipantConditionView",
            &["scope", "extra_action", "immunity_override", "parameters"][..],
        ),
        ("ConditionLifecycleResultView", &["check"][..]),
        (
            "LifecycleCheckResultView",
            &["dc", "modifier", "roll", "table_result"][..],
        ),
    ] {
        let required = schemas[name]["required"].as_array().unwrap();
        for field in fields {
            assert!(
                required.contains(&json!(field)),
                "{name}.{field} must be present"
            );
        }
    }
    // Optional input accepts null or omission. The corresponding response
    // omits a missing level and emits a number when present.
    let input = &schemas["CreateCharacterRequest"];
    assert!(
        !input["required"]
            .as_array()
            .unwrap()
            .contains(&json!("level"))
    );
    assert!(
        input["properties"]["level"]["type"]
            .as_array()
            .unwrap()
            .contains(&json!("null"))
    );
    for member in [
        json!({"name": "Scout"}),
        json!({"name": "Scout", "level": null}),
    ] {
        let mut member = member;
        member["request_id"] = json!("create-scout");
        let request =
            serde_json::from_value::<atlas_app_model::CreateCharacterRequest>(member).unwrap();
        assert_eq!(request.level, None);
    }
    let output = &schemas["PartyMemberView"];
    assert!(
        !output["required"]
            .as_array()
            .unwrap()
            .contains(&json!("level"))
    );
    assert_eq!(output["properties"]["level"]["type"], "integer");
    assert_eq!(
        serde_json::to_value(atlas_app_model::PartyMemberView {
            character_key: "scout".into(),
            character_revision: 0,
            imported: false,
            name: "Scout".into(),
            level: None,
        })
        .unwrap(),
        json!({"character_key": "scout", "character_revision":0,"imported":false,"name": "Scout"})
    );
    let hp_value = &schemas["EncounterHpValueInput"];
    assert!(
        hp_value["required"]
            .as_array()
            .unwrap()
            .contains(&json!("input"))
    );
    assert!(
        hp_value["properties"]["input"]["type"]
            .as_array()
            .unwrap()
            .contains(&json!("null"))
    );

    let note = &schemas["UpdateSavedListItemNoteRequest"];
    assert!(
        note["required"]
            .as_array()
            .unwrap()
            .contains(&json!("note"))
    );
    assert_eq!(
        note["properties"]["note"]["$ref"],
        "#/components/schemas/FieldEdit_Option_String"
    );
    assert!(note["properties"].get("list_ref").is_none());
    assert!(note["properties"].get("record_key").is_none());
    assert_eq!(note["additionalProperties"], false);
    let nullable_edit = &schemas["FieldEdit_Option_String"];
    assert_eq!(nullable_edit["additionalProperties"], false);
    for property in ["expected", "value"] {
        assert!(
            nullable_edit["required"]
                .as_array()
                .unwrap()
                .contains(&json!(property))
        );
        assert!(
            nullable_edit["properties"][property]["oneOf"]
                .as_array()
                .unwrap()
                .contains(&json!({"type": "null"}))
        );
    }
    let list_update = &schemas["UpdateSavedListRequest"];
    assert!(list_update.get("required").is_none());
    assert!(list_update["properties"].get("list_key").is_none());
    assert_eq!(list_update["additionalProperties"], false);
    assert_eq!(
        list_update["properties"]["description"],
        json!({"$ref": "#/components/schemas/FieldEdit_Option_String"})
    );
    for kind in ["set_current", "set_maximum"] {
        let action = schemas["EncounterHpAction"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|variant| variant["properties"]["kind"]["enum"] == json!([kind]))
            .unwrap();
        assert!(
            action["required"]
                .as_array()
                .unwrap()
                .contains(&json!("input"))
        );
        assert!(
            serde_json::from_value::<atlas_app_model::EncounterHpAction>(json!({"kind": kind}))
                .is_err()
        );
        assert!(
            serde_json::from_value::<atlas_app_model::EncounterHpAction>(
                json!({"kind": kind, "input": null})
            )
            .is_ok()
        );
    }
    let delete = &document["paths"]["/api/lists/{list_ref}/items"]["delete"];
    assert_eq!(
        delete["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RemoveSavedListItemRequest"
    );
    assert_eq!(
        delete["responses"]["409"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ConflictResponse"
    );
}

#[test]
fn shared_schema_uses_serde_input_and_output_shapes() {
    let document = crate::openapi().unwrap();
    let schemas = &document["components"]["schemas"];
    let input = &schemas["ConditionDurationViewInputSchema"];
    let output = &schemas["ConditionDurationView"];
    let nullable_duration = json!({"amount": 1, "unit": "rounds", "remaining_rounds": null});
    let duration: atlas_app_model::ConditionDurationView =
        serde_json::from_value(nullable_duration).unwrap();
    assert_eq!(
        serde_json::to_value(duration).unwrap(),
        json!({"amount": 1, "unit": "rounds", "timing": null})
    );
    assert!(
        !input["required"]
            .as_array()
            .unwrap()
            .contains(&json!("timing"))
    );
    assert!(
        output["required"]
            .as_array()
            .unwrap()
            .contains(&json!("timing"))
    );
    assert_eq!(
        input["properties"]["remaining_rounds"]["anyOf"][1]["type"],
        "null"
    );
    assert_eq!(output["properties"]["remaining_rounds"]["type"], "integer");

    let contains_ref = |schema: &serde_json::Value, name: &str| {
        schema
            .to_string()
            .contains(&format!("\"#/components/schemas/{name}\""))
    };
    assert!(contains_ref(
        &schemas["AddEncounterParticipantConditionRequest"]["properties"]["duration"],
        "ConditionDurationViewInputSchema"
    ));
    assert!(contains_ref(
        &schemas["EncounterParticipantConditionView"]["properties"]["duration"],
        "ConditionDurationView"
    ));
    assert!(contains_ref(
        &schemas["SearchCriteria"],
        "QueryPredicateInputSchema"
    ));
    assert!(contains_ref(
        &schemas["QueryExpressionInputSchema"],
        "QueryPredicateInputSchema"
    ));
    assert!(contains_ref(&schemas["QueryExpression"], "QueryPredicate"));
}

#[test]
fn encounter_and_party_input_schemas_match_nullable_fields_and_quantity_bounds() {
    let doc = crate::openapi().unwrap();
    let schemas = &doc["components"]["schemas"];
    for name in [
        "EncounterDifficultyAddition",
        "AddEncounterRecordParticipantRequest",
    ] {
        let q = &schemas[name]["properties"]["quantity"];
        assert_eq!(q["minimum"], 1);
        assert_eq!(q["maximum"], 50);
    }
    for (name, field, required) in [
        ("CharacterLevelUpdate", "level", true),
        ("EncounterDifficultyAddition", "creature_scenario", false),
        (
            "AddEncounterRecordParticipantRequest",
            "creature_scenario",
            false,
        ),
        ("CreatureScenarioContext", "use_id", false),
        ("CreatureScenarioContext", "expected", false),
        ("AddEncounterInitiativeEntryRequest", "note", false),
        (
            "EncounterReferenceRequest",
            "expected_encounter_revision",
            false,
        ),
        (
            "EncounterAdjustmentRequest",
            "expected_reference_revision",
            false,
        ),
        ("EncounterAdjustmentTimingInput", "remaining", false),
        ("EncounterAdjustmentInput", "timing", false),
    ] {
        let component = &schemas[name];
        let property = &component["properties"][field];
        let nullable = property["type"]
            .as_array()
            .is_some_and(|types| types.contains(&json!("null")))
            || ["oneOf", "anyOf"].iter().any(|kind| {
                property[kind]
                    .as_array()
                    .is_some_and(|variants| variants.iter().any(|v| v["type"] == "null"))
            });
        assert!(nullable, "{name}.{field}: {property}");
        assert_eq!(
            component["required"]
                .as_array()
                .is_some_and(|fields| fields.contains(&json!(field))),
            required,
            "{name}.{field}"
        );
    }
}

#[tokio::test]
async fn documented_json_operations_return_app_errors_for_malformed_bodies() {
    let fixture = Fixture::without_reference();
    let router = fixture.router();
    let document = crate::openapi().unwrap();
    assert!(
        document["paths"]["/api/filters/editor"]["post"]
            .pointer("/requestBody/content/application~1json")
            .is_some()
    );
    for (template, operations) in document["paths"].as_object().unwrap() {
        let mut path = template
            .split('/')
            .map(|segment| {
                if segment.starts_with('{') {
                    "1"
                } else {
                    segment
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        if template == "/api/encounters/{encounter_ref}/participants/record" {
            // The handler checks the query guards before reporting JSON errors.
            path.push_str("?expected_revision=1&expected_artifact_generation=fixture");
        }
        for (method, operation) in operations.as_object().unwrap() {
            if operation
                .pointer("/requestBody/content/application~1json")
                .is_none()
            {
                continue;
            }
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method.to_uppercase().as_str())
                        .uri(&path)
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from("{"))
                        .unwrap(),
                )
                .await
                .unwrap();
            let (status, error) = response_json(response).await;
            assert_eq!(
                (status, error["code"].as_str()),
                (StatusCode::BAD_REQUEST, Some("invalid_request")),
                "{method} {template}: {error}"
            );
            assert!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains("invalid JSON request body"),
                "{method} {template}: {error}"
            );
        }
    }
}

#[tokio::test]
async fn retired_routes_are_not_operations_and_the_old_catalog_slug_is_an_encounter() {
    let paths = crate::openapi().unwrap()["paths"].clone();
    let fixture = Fixture::new();
    for (method, template) in [
        (Method::GET, "/api/encounters/condition-definitions"),
        (
            Method::GET,
            "/api/encounters/{encounter_ref}/addition-context",
        ),
        (
            Method::GET,
            "/api/encounters/{encounter_ref}/condition-recoveries",
        ),
        (
            Method::POST,
            "/api/encounters/{encounter_ref}/hp-lifecycle/preview",
        ),
        (
            Method::POST,
            "/api/encounters/{encounter_ref}/participants/manual",
        ),
        (Method::POST, "/api/filters/validate"),
        (Method::GET, "/api/lists/{list_ref}"),
        (Method::PATCH, "/api/parties/{party_key}/name"),
        (Method::GET, "/api/records/{record_key}"),
        (Method::POST, "/api/traits/detail"),
    ] {
        assert!(
            paths[template]
                .get(method.as_str().to_lowercase())
                .is_none()
        );
        let path = template
            .replace("{encounter_ref}", "missing")
            .replace("{list_ref}", "missing")
            .replace("{record_key}", ACTION)
            .replace("{party_key}", "missing");
        let response = fixture
            .router()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(&path)
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            matches!(
                response.status(),
                StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
            ),
            "{path}: {}",
            response.status()
        );
    }
    assert_eq!(
        paths["/api/encounters/{encounter_ref}/addition-context"]["post"]["operationId"],
        "compareEncounterAddition"
    );
    let (ok, created) = fixture
        .json(
            Method::POST,
            "/api/encounters",
            Some(json!({"name":"Condition Definitions"})),
        )
        .await;
    assert_eq!(ok, StatusCode::OK, "{created}");
    let (ok, detail) = fixture
        .json(Method::GET, "/api/encounters/condition-definitions", None)
        .await;
    assert_eq!(ok, StatusCode::OK, "{detail}");
    assert_eq!(
        detail["encounter"]["encounter_key"],
        created["encounter"]["encounter_key"]
    );
}
