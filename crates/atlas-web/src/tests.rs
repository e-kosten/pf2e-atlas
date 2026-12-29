#[cfg(feature = "embedded-ui")]
use super::assets::WebAssets;
use super::router::router_with_state;
use super::service::{AtlasWebState, call_service};
use atlas_app_model::{AppError, AppErrorCode};
use atlas_app_service::AppServiceError;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tower::ServiceExt;
mod character_sheet;
mod definitions;
mod fixture;
mod read_abandonment_tests;
mod search_tables;
mod similarity_documents;
mod wire_conversion;
use fixture::{ACTION, ACTOR, Fixture, SECOND_ACTION, TABLE};

#[path = "../build_contract.rs"]
mod build_contract;

#[test]
fn browser_contract_uses_the_openapi_artifact_and_protocol_revision() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let contract = build_contract::load(&root).unwrap();
    assert_eq!(contract.identifier, super::compatibility::CONTRACT);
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

#[tokio::test]
async fn compatibility_handshake_is_available_without_service_capacity() {
    let fixture = Fixture::without_reference();
    assert_ne!(
        fixture.service.readiness().status,
        atlas_app_model::AppReadinessStatus::Ready
    );
    let app = router_with_state(fixture.state(0));
    let response = app
        .oneshot(
            Request::get("/api/compatibility")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[super::compatibility::HEADER],
        super::compatibility::CONTRACT
    );
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["api_contract"],
        super::compatibility::CONTRACT
    );
}

#[tokio::test]
async fn incompatible_requests_are_rejected_before_reads_or_mutations() {
    let fixture = Fixture::without_reference();
    for (method, path) in [
        (Method::GET, "/api/readiness"),
        (Method::POST, "/api/lists"),
    ] {
        let app = router_with_state(fixture.state(0));
        let response = app
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header(super::compatibility::HEADER, "old-frontend")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(
            response.headers()[super::compatibility::HEADER],
            super::compatibility::CONTRACT
        );
    }
}

#[tokio::test]
async fn matching_contract_reaches_the_service() {
    let fixture = Fixture::without_reference();
    let app = router_with_state(fixture.state(0));
    let response = app
        .oneshot(
            Request::get("/api/readiness")
                .header(super::compatibility::HEADER, super::compatibility::CONTRACT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.headers()[super::compatibility::HEADER],
        super::compatibility::CONTRACT
    );
}

#[tokio::test]
async fn app_errors_preserve_their_identity_and_details_in_http_responses() {
    for (code, expected) in [
        (AppErrorCode::InvalidRequest, StatusCode::BAD_REQUEST),
        (AppErrorCode::RecordResolutionMiss, StatusCode::BAD_REQUEST),
        (
            AppErrorCode::RecordResolutionAmbiguous,
            StatusCode::BAD_REQUEST,
        ),
        (
            AppErrorCode::ArtifactGenerationChanged,
            StatusCode::CONFLICT,
        ),
        (AppErrorCode::SavedListNotFound, StatusCode::NOT_FOUND),
        (AppErrorCode::SavedListAlreadyExists, StatusCode::CONFLICT),
        (
            AppErrorCode::ArtifactNotReady,
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            AppErrorCode::VectorReadinessRequired,
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (AppErrorCode::ServiceBusy, StatusCode::SERVICE_UNAVAILABLE),
        (
            AppErrorCode::OperationCancelled,
            StatusCode::REQUEST_TIMEOUT,
        ),
        (AppErrorCode::OperationTimeout, StatusCode::REQUEST_TIMEOUT),
        (
            AppErrorCode::InternalError,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (AppErrorCode::QueryFailed, StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let mut error = atlas_app_model::AppError::new(code, "Request could not complete")
            .with_details(json!({"request_id": "request-42"}));
        error.retryable = Some(false);
        let response = super::error::WebError(error.clone()).into_response();
        assert_eq!(response.status(), expected, "{code:?}");
        assert_eq!(response.headers()["content-type"], "application/json");
        let (_, body) = response_json(response).await;
        let actual: atlas_app_model::AppError = serde_json::from_value(body).unwrap();
        assert_eq!(actual, error, "{code:?}");
    }
}

#[tokio::test]
async fn call_service_preserves_successful_result() {
    let fixture = Fixture::without_reference();
    let value = call_service(fixture.state(64), |_| Ok::<_, AppServiceError>("ready"))
        .await
        .expect("successful app-service call should pass through");

    assert_eq!(value, "ready");
}

#[tokio::test]
async fn call_service_maps_service_error_to_http_envelope() {
    let fixture = Fixture::without_reference();
    let error = call_service(fixture.state(64), |_| {
        Err::<(), _>(AppServiceError::new(
            AppErrorCode::ArtifactGenerationChanged,
            "changed",
        ))
    })
    .await
    .expect_err("service errors should map to web errors");

    let response = error.into_response();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX)
        .await
        .expect("error body should be readable");
    let app_error: AppError =
        serde_json::from_slice(&body).expect("error body should be AppError JSON");

    assert_eq!(parts.status, StatusCode::CONFLICT);
    assert_eq!(app_error.code, AppErrorCode::ArtifactGenerationChanged);
    assert_eq!(app_error.message, "changed");
}

#[tokio::test]
async fn call_service_maps_panic_to_internal_error() {
    let fixture = Fixture::without_reference();
    let error = call_service(fixture.state(64), |_| -> Result<(), AppServiceError> {
        panic!("simulated app-service panic");
    })
    .await
    .expect_err("join errors should map to web errors");

    let response = error.into_response();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX)
        .await
        .expect("error body should be readable");
    let app_error: AppError =
        serde_json::from_slice(&body).expect("error body should be AppError JSON");

    assert_eq!(parts.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(app_error.code, AppErrorCode::InternalError);
}

#[tokio::test]
async fn routes_return_service_busy_when_web_backpressure_is_full() {
    let fixture = Fixture::without_reference();
    for path in ["/api/records/actions:aaaaaaaaaaaaaaaa", "/api/readiness"] {
        let app = router_with_state(fixture.state(0));
        let response = app
            .oneshot(
                Request::get(path)
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("route should respond");
        let (status, body) = response_json(response).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert_eq!(body["code"], "service_busy", "{path}");
        assert_eq!(body["retryable"], true, "{path}");
        assert!(
            body["message"]
                .as_str()
                .expect("message should be string")
                .contains("blocking service call limit is full"),
            "{path}",
        );
    }
}

#[tokio::test]
async fn readiness_route_returns_service_readiness() {
    let fixture = Fixture::new();
    let (status, body) = fixture.json(Method::GET, "/api/readiness", None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ready");
    assert_eq!(body["search_profiles"][0]["stored_vectors"], true);
    assert_eq!(body["search_profiles"][0]["assets_ready"], false);
    assert_eq!(body["search_profiles"][0]["usable"], false);
}

#[cfg(feature = "embedded-ui")]
#[tokio::test]
async fn root_serves_embedded_frontend_index() {
    let fixture = Fixture::without_reference();
    let app = fixture.router();
    let response = app
        .oneshot(
            Request::get("/")
                .body(Body::empty())
                .expect("request should build"),
        )
        .await
        .expect("route should respond");
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX)
        .await
        .expect("body should be readable");
    let body = String::from_utf8(body.to_vec()).expect("body should be UTF-8");

    assert_eq!(parts.status, StatusCode::OK);
    assert_eq!(
        parts.headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert_eq!(
        parts.headers.get(header::CACHE_CONTROL).unwrap(),
        "no-cache"
    );
    assert!(body.contains("<div id=\"root\"></div>"));
}

#[cfg(feature = "embedded-ui")]
#[tokio::test]
async fn frontend_routes_fall_back_to_index_but_missing_resources_do_not() {
    let fixture = Fixture::without_reference();
    let app = fixture.router();
    let response = app
        .clone()
        .oneshot(
            Request::get("/search")
                .body(Body::empty())
                .expect("request should build"),
        )
        .await
        .expect("route should respond");
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX)
        .await
        .expect("body should be readable");
    let body = String::from_utf8(body.to_vec()).expect("body should be UTF-8");

    assert_eq!(parts.status, StatusCode::OK);
    assert!(body.contains("<div id=\"root\"></div>"));

    for path in ["/api/no-such-route", "/assets/missing.js"] {
        let response = app
            .clone()
            .oneshot(
                Request::get(path)
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("route should respond");

        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[cfg(feature = "embedded-ui")]
#[tokio::test]
async fn embedded_frontend_assets_get_long_cache_headers() {
    let fixture = Fixture::without_reference();
    let asset_path = WebAssets::iter()
        .find(|path| path.starts_with("assets/") && path.ends_with(".js"))
        .expect("built frontend should include a JavaScript asset");
    let app = fixture.router();
    let response = app
        .oneshot(
            Request::get(format!("/{asset_path}"))
                .body(Body::empty())
                .expect("request should build"),
        )
        .await
        .expect("route should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/javascript; charset=utf-8"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        body.as_ref(),
        WebAssets::get(&asset_path).unwrap().data.as_ref()
    );
}

#[tokio::test]
async fn stateless_search_route_carries_criteria_and_generation_and_rejects_stale_reads() {
    let fixture = Fixture::new();
    let (status,first)=fixture.json(Method::POST,"/api/search/page",Some(json!({"criteria":{"kind":"list_records","filter":null},"page":{"number":1,"size":2}}))).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["mode"]["kind"], "list_records");
    assert_eq!(first["rows"].as_array().unwrap().len(), 2);
    let generation = first["artifact_generation"].clone();
    let mut request = json!({"criteria":{"kind":"text_search","query":"Flame","filter":null,"mode":"lexical"},"page":{"number":2,"size":1},"expected_artifact_generation":generation});
    let (status, body) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["page"]["number"], 2);
    assert_eq!(
        body["mode"],
        json!({"kind":"text_search","query":"Flame","mode":"lexical"})
    );
    request["expected_artifact_generation"] = json!("previous-generation");
    let (status, body) = fixture
        .json(Method::POST, "/api/search/page", Some(request))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "artifact_generation_changed");
    assert_eq!(
        body["details"],
        json!({"expected_artifact_generation":"previous-generation","actual_artifact_generation":generation})
    );
    assert_eq!(body["recoverable_action"], "refresh_results");
}

#[tokio::test]
async fn search_page_rejects_malformed_criteria_and_retired_window_routes() {
    let fixture = Fixture::new();
    for criteria in [
        json!({"kind":"text_search","query":"Record","mode":"unknown"}),
        json!({"kind":"list_records","filter":null,"search_content":"core"}),
        json!({"kind":"trait_references","trait_key":"trait:fire","query":null,"filter":null}),
        json!({"kind":"similar_traits","seed_trait_key":"trait:fire","filter":null}),
        json!({"kind":"text_search","query":"fire","filter":null,"mode":"lexical","source_sections":"core"}),
    ] {
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/search/page",
                Some(json!({"criteria":criteria,"page":{"number":1,"size":25}})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    for (path, payload) in [
        (
            "/api/search/page",
            json!({
                "criteria":{"kind":"list_records"},
                "page":{"number":1,"size":25},
                "connection_scope":{"parent":{"trait_key":"trait:fire"},"direction":"incoming","include_contents":true}
            }),
        ),
        (
            "/api/traits/records",
            json!({
                "trait_key":"trait:fire",
                "kind":"references",
                "page":{"number":1,"size":25},
                "expected_artifact_generation":fixture.service.readiness().artifact_generation.unwrap()
            }),
        ),
    ] {
        let (status, body) = fixture.json(Method::POST, path, Some(payload)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    for path in ["/api/result-windows", "/api/result-windows/1/page"] {
        let response = fixture
            .router()
            .oneshot(
                Request::post(path)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            if cfg!(feature = "embedded-ui") {
                StatusCode::METHOD_NOT_ALLOWED
            } else {
                StatusCode::NOT_FOUND
            }
        );
    }
}

#[tokio::test]
async fn omitted_and_explicit_records_return_the_same_page_without_match_evidence() {
    let fixture = Fixture::new();
    let request = json!({
        "criteria": { "kind": "text_search", "mode": "lexical", "query": "Lantern Signals" },
        "page": { "number": 1, "size": 5 }
    });
    let (status, implicit) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{implicit}");
    let mut request = request;
    request["result_detail"] = json!("records");
    let (_, explicit) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(implicit, explicit);
    assert_eq!(implicit["result_detail"], "records");
    request["result_detail"] = json!("compact");
    let (status, compact) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(compact["result_detail"], "compact");
    assert_eq!(compact["page"], explicit["page"]);
    request["result_detail"] = json!("evidence");
    let (_, evidence) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(evidence["result_detail"], "evidence");
    for (compact, full) in compact["rows"]
        .as_array()
        .unwrap()
        .iter()
        .zip(evidence["rows"].as_array().unwrap())
    {
        assert_eq!(compact["record"], full["record"]);
        let witnesses = full["matches"].as_array().unwrap();
        let best = witnesses
            .iter()
            .find(|w| !w["preview"].is_null())
            .or_else(|| witnesses.first());
        assert_eq!(
            compact["matches"].as_array().unwrap(),
            &best.into_iter().cloned().collect::<Vec<_>>()
        );
        assert!(compact.get("matching_sections").is_none());
    }
    assert_eq!(explicit["page"], evidence["page"]);
    assert_eq!(explicit["coverage"], evidence["coverage"]);
    assert_eq!(
        explicit["artifact_generation"],
        evidence["artifact_generation"]
    );
    let row = &explicit["rows"][0];
    assert_eq!(row["record"], evidence["rows"][0]["record"]);
    assert_eq!(row["matches"], json!([]));
    assert_eq!(row["relationship_evidence"], json!([]));
    assert!(row.get("matching_sections").is_none());
    assert!(row.get("similarity").is_none());
    assert!(
        !evidence["rows"][0]["matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for mode in ["hybrid", "semantic"] {
        request["criteria"]["mode"] = json!(mode);
        request["criteria"]["lexical"] = json!({"fields":"record_names"});
        let (status, body) = fixture
            .json(Method::POST, "/api/search/page", Some(request.clone()))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(
            body.to_string()
                .contains("Lexical options require lexical retrieval"),
            "{body}"
        );
    }
}

#[tokio::test]
async fn search_match_previews_use_the_structured_wire_contract() {
    let fixture = Fixture::new();
    for (label, preview) in [
        (
            "Lantern Colors",
            json!({"kind":"table","columns":["Color","Meaning"]}),
        ),
        (
            "Lantern Signals",
            json!({"kind":"text","blocks":["One flash means wait.","Two flashes mean go."],"truncated":false}),
        ),
        ("Lantern Warning", Value::Null),
    ] {
        let (status, body) = fixture.json(
            Method::POST,
            "/api/search/page",
            Some(json!({
                "criteria":{"kind":"text_search","query":format!("\"{label}\""),"mode":"lexical"},
                "result_detail":"evidence",
                "page":{"number":1,"size":10},
            }))
        ).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let row = body["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["record"]["record_key"] == ACTION)
            .unwrap();
        let matched = &row["matching_sections"][0];
        assert_eq!(matched["label"], label);
        assert_eq!(matched.get("preview"), Some(&preview), "{body}");
        assert!(matched.get("snippet").is_none());
        let round_trip: atlas_app_model::SearchMatchSectionView =
            serde_json::from_value(matched.clone()).unwrap();
        assert_eq!(round_trip.navigation.record_key, ACTION);
        assert!(round_trip.navigation.passage.is_some());
    }
}

#[tokio::test]
async fn description_filter_keeps_own_prose_through_the_search_route() {
    let fixture = Fixture::new();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/search/page",
            Some(json!({
                "criteria": {
                    "kind": "list_records",
                    "filter": {"kind":"compare","field":"has_description","op":"eq","value":true}
                },
                "page": {"number":1,"size":25}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["page"]["total"], 2);
    assert_eq!(body["rows"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn equipment_family_route_distinguishes_unknown_from_unverified() {
    let fixture = Fixture::new();
    for id in ["no-such-family", "Wondrous-Figurine"] {
        let (status, body) = fixture
            .json(Method::GET, &format!("/api/families/equipment/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["code"], "equipment_family_not_found");
    }
    let (status, body) = fixture
        .json(
            Method::GET,
            "/api/families/equipment/wondrous-figurine",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({"kind":"unavailable","name":"Wondrous Figurine"})
    );
}

#[tokio::test]
async fn equipment_family_route_and_record_header_share_exact_reviewed_membership() {
    let fixture = Fixture::with_jolt_coil();
    let key = "equipment-srd:0gxqSZhYdOeJhPrp";
    let (status, family) = fixture
        .json(Method::GET, "/api/families/equipment/jolt-coil", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{family}");
    assert_eq!(family["kind"], "content");
    assert_eq!(family["name"], "Jolt Coil");
    assert_eq!(family["groupings"], json!([]));
    assert_eq!(family["overviews"], json!([]));
    let keys: Vec<_> = family["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| choice["record"]["record_key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            key,
            "equipment-srd:auEm7vmpG9V8xpAJ",
            "equipment-srd:TucjFO5NQHvUUc7a"
        ]
    );
    assert_eq!(family["members"][0]["record"]["edition"], "remaster");

    for (record, expected) in [(key, Some("jolt-coil")), (ACTION, None)] {
        let (status, detail) = fixture
            .json(Method::GET, &format!("/api/records/{record}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        if let Some(id) = expected {
            assert_eq!(
                detail["equipment_family"],
                json!({"id":id,"name":"Jolt Coil"})
            );
        } else {
            assert!(detail.get("equipment_family").is_none());
        }
        let (status, related) = fixture.json(Method::POST, "/api/related", Some(json!({
            "selection": detail["selected"], "artifact_generation": detail["artifact_generation"]
        }))).await;
        assert_eq!(status, StatusCode::OK, "{related}");
        assert!(related.get("equipment_family_id").is_none());
        if expected.is_some() {
            assert_eq!(related["show_versions"], true);
        }
    }
}

#[tokio::test]
async fn family_header_identifies_root_field_but_not_owned_item() {
    let fixture = Fixture::with_jolt_coil();
    let key = "equipment-srd:0gxqSZhYdOeJhPrp";
    for (owners, expected) in [
        (json!([]), Some("jolt-coil")),
        (
            json!([{"collection":"/system/subitems","identity":{"Stable":"familychild00001"}}]),
            None,
        ),
    ] {
        let source_fingerprint =
            (!owners.as_array().unwrap().is_empty()).then_some(&fixture.source_fingerprint);
        let (status, detail) = fixture.json(Method::POST, "/api/records/detail", Some(json!({
            "record_key":key, "embedded_path":owners, "source_fingerprint":source_fingerprint,
            "fields":["/system/description/value"]
        }))).await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        assert_eq!(detail["equipment_family"]["id"].as_str(), expected);
    }
}

#[tokio::test]
async fn retained_record_generation_precedes_source_lookup_and_fingerprint_checks() {
    let fixture = Fixture::new();
    let (_, current) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    for mut request in [
        json!({"record_key":ACTION}),
        json!({"record_key":"actions:missing000000000"}),
        json!({"record_key":ACTOR,"embedded_path":[{"collection":"/items","identity":{"SnapshotLocal":{"index":0}}}],"source_fingerprint":"retired"}),
    ] {
        request["expected_artifact_generation"] = json!("retired-generation");
        let (status, body) = fixture
            .json(Method::POST, "/api/records/detail", Some(request))
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["code"], "artifact_generation_changed");
        assert_eq!(body["recoverable_action"], "reload_record");
    }
    let (status, body) = fixture.json(Method::POST, "/api/records/detail", Some(json!({
        "record_key":"actions:missing000000000", "expected_artifact_generation":current["artifact_generation"],
    }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "record_not_found");
}

#[tokio::test]
async fn search_toolbar_is_opt_in_and_projects_committed_kind() {
    let fixture = Fixture::new();
    let kind = json!({"kind":"in","field":"kind","values":["background"]});
    let request = json!({"filter":kind,"include_search_toolbar":true});
    let (status, body) = fixture
        .json(Method::POST, "/api/filters/editor", Some(request))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let toolbar = &body["search_toolbar"];
    assert_eq!(toolbar["kind_scope"], kind);
    assert_eq!(toolbar["has_refinements"], false);
    assert_eq!(
        toolbar["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field["field_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "kind",
            "rarity",
            "background.restricted_attribute_boosts",
            "background.skill_training"
        ]
    );

    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/filters/editor",
            Some(json!({"filter":kind})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("search_toolbar").is_none());
    assert_eq!(
        body["common_field_ids"],
        json!(["kind", "level_or_rank", "rarity", "traits"])
    );
}

#[tokio::test]
async fn record_and_filter_routes_use_real_router_wiring() {
    let fixture = Fixture::new();
    let (status, body) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["record_key"], ACTION);
    assert_eq!(body["presentation"]["identity"]["title"], "Test Action 1");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/filters/editor",
            Some(json!({"selected_field_ids":[]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["groups"].as_array().unwrap().iter().any(|group| {
        group["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["definition"]["id"] == "kind")
    }));
    let context = json!({"kind":"filtered","filter":null,"text":null});
    let(status,body)=fixture.json(Method::POST,"/api/filters/values",Some(json!({"kind":"contextual","context":context,"field_id":"source.pack.id","clause_id":null,"text":null,"offset":0,"limit":100}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"]["value"]["field"], "source.pack.id");
    assert!(
        body["outcome"]["value"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["value"] == "actions")
    );
    let(status,body)=fixture.json(Method::POST,"/api/filters/counts",Some(json!({"context":context,"field_id":"source.pack.id","clause_id":null,"values":["actions"]}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["counts"]["value"]["options"],
        json!([{"value":"actions","distinct_roots":2,"selected":false}])
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/filters/validate",
            Some(json!({"kind":"compare","field":"kind","op":"eq","value":"action"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["predicate"]["field"], "kind");
    let(status,body)=fixture.json(Method::POST,"/api/records/detail",Some(json!({"record_key":ACTION,"embedded_path":[],"fields":[],"passage":null,"source_fingerprint":null}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["record_key"], ACTION);
}

#[tokio::test]
async fn generated_list_urls_use_the_owned_allocator_and_keep_explicit_urls_strict() {
    let fixture = Fixture::new();
    for (name, slug) in [
        ("宝物", "untitled"),
        ("Session 1", "session-1"),
        ("Session-1", "session-1-2"),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/lists", Some(json!({"name":name})))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["list"]["name"], name);
        assert_eq!(body["list"]["slug"], slug);
    }
    for request in [
        json!({"name":" "}),
        json!({"name":"New","slug":null}),
        json!({"name":"New","slug":""}),
        json!({"name":"New","slug":"session-1"}),
    ] {
        let (status, _) = fixture
            .json(Method::POST, "/api/lists", Some(request))
            .await;
        assert!(status.is_client_error());
    }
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
async fn draft_quantity_and_scenario_inputs_match_the_commit_contract() {
    let fixture = Fixture::new();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    for (quantity, scenario, status) in [
        (json!(0), json!(null), StatusCode::BAD_REQUEST),
        (json!(1), json!(null), StatusCode::OK),
        (
            json!(50),
            json!({"artifact_generation":generation,"use_id":null,"expected":null}),
            StatusCode::OK,
        ),
        (json!(51), json!(null), StatusCode::BAD_REQUEST),
        (json!("1"), json!(null), StatusCode::BAD_REQUEST),
        (
            json!(1),
            json!({"artifact_generation":generation,"use_id":2}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let mut addition =
            json!({"record_ref":ACTOR, "quantity":quantity, "creature_scenario":scenario});
        let (preview, body) = fixture
            .json(
                Method::POST,
                "/api/encounter-drafts/preview",
                Some(addition.clone()),
            )
            .await;
        assert_eq!(preview, status, "{body}");
        addition["request_id"] = json!(format!("quantity-{quantity}"));
        let request = json!({"name": format!("Quantity {quantity}"), "expected_artifact_generation":generation, "addition":addition});
        let (saved, body) = fixture
            .json(Method::POST, "/api/encounter-drafts/create", Some(request))
            .await;
        assert_eq!(saved, status, "{body}");
    }
}

#[tokio::test]
async fn draft_preview_can_be_abandoned_or_committed_once() {
    let fixture = Fixture::new();
    let (_, initial) = fixture.json(Method::GET, "/api/encounters", None).await;
    let addition = json!({"record_ref":ACTOR, "quantity":2});
    let (status, preview) = fixture
        .json(
            Method::POST,
            "/api/encounter-drafts/preview",
            Some(addition.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["projected"]["opposition"].as_array().unwrap().len(),
        1
    );
    let (_, after_preview) = fixture.json(Method::GET, "/api/encounters", None).await;
    assert_eq!(initial, after_preview);
    let mut addition = addition;
    addition["request_id"] = json!("create-with-two");
    let request = json!({"name":"Patrol", "tags":[" Prep ", "prep", "Ruins"], "expected_artifact_generation":preview["artifact_generation"], "addition":addition});
    let mut blank = request.clone();
    blank["name"] = json!("  ");
    let (status, body) = fixture
        .json(Method::POST, "/api/encounter-drafts/create", Some(blank))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");
    let (status, first) = fixture
        .json(
            Method::POST,
            "/api/encounter-drafts/create",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (_, replay) = fixture
        .json(
            Method::POST,
            "/api/encounter-drafts/create",
            Some(request.clone()),
        )
        .await;
    assert_eq!(first, replay);
    let path = format!(
        "/api/encounters/{}",
        first["encounter_key"].as_str().unwrap()
    );
    let (_, roster) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(roster["participants"].as_array().unwrap().len(), 2);
    assert_eq!(roster["encounter"]["tags"], json!(["Prep", "Ruins"]));
    let mut changed = request.clone();
    changed["tags"] = json!(["Forest"]);
    let (status, _) = fixture
        .json(Method::POST, "/api/encounter-drafts/create", Some(changed))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({
                "tags":{"expected":["Prep","Ruins"],"value":["Updated"]}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut equivalent = request.clone();
    equivalent["tags"] = json!(["Ruins", "Prep"]);
    let (_, replay) = fixture
        .json(
            Method::POST,
            "/api/encounter-drafts/create",
            Some(equivalent),
        )
        .await;
    assert_eq!(first, replay);
    let (_, after) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(after["encounter"]["tags"], json!(["Updated"]));
    fixture.json(Method::DELETE, &path, None).await;
    let (_, historical) = fixture
        .json(Method::POST, "/api/encounter-drafts/create", Some(request))
        .await;
    assert_eq!(historical["available"], false);
    assert_eq!(historical["encounter_key"], first["encounter_key"]);
    let (_, after_delete) = fixture.json(Method::GET, "/api/encounters", None).await;
    assert_eq!(initial, after_delete);
}

#[tokio::test]
async fn saved_list_routes_use_real_router_wiring() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let (status, body) = fixture.json(Method::GET, "/api/lists", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["lists"][0]["list_key"], research_key);
    assert_eq!(body["lists"][0]["slug"], "research");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"slug":"encounters","name":"Encounters","description":"Session prep"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
    assert_eq!(body["list"]["slug"], "encounters");
    assert_eq!(body["list"]["tags"], json!([]));
    let path = format!("/api/lists/{research_key}");
    let (status, body) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items"][0]["record_key"], ACTION);
    assert_eq!(body["items"][0]["status"], "active");
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/filter"),
            Some(
                json!({"filter":{"kind":"in","clause_id":"kind","field":"kind","values":["action"]}}),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list"]["list_key"], research_key);
    assert_eq!(body["items"][0]["record_key"], ACTION);
    let(status,body)=fixture.json(Method::PATCH,&path,Some(json!({"slug":{"expected":"research","value":"renamed-research"},"name":{"expected":"Research","value":"Renamed Research"},"description":{"expected":null,"value":"Updated prep"}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list"]["list_key"], research_key);
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
    assert_eq!(body["list"]["slug"], "renamed-research");
    assert_eq!(body["list"]["name"], "Renamed Research");
    assert_eq!(body["list"]["description"], "Updated prep");
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/items"),
            Some(json!({"record_ref":SECOND_ACTION,"note":null})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list_key"], research_key);
    assert_eq!(body["slug"], "renamed-research");
    assert_eq!(body["record_key"], SECOND_ACTION);
    assert_eq!(body["outcome"], "added");
    let (status, body) = fixture
        .json(
            Method::DELETE,
            &format!("{path}/items"),
            Some(json!({"record_ref":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list_key"], research_key);
    assert_eq!(body["record_key"], ACTION);
    assert_eq!(body["outcome"], "removed");
    let (status, body) = fixture.json(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list_key"], research_key);
    assert_eq!(body["deleted"], true);
    let (status, body) = fixture.json(Method::GET, "/api/lists/missing", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "saved_list_not_found");
}

#[tokio::test]
async fn archived_lists_are_opt_in_and_keep_their_owned_detail() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let path = format!("/api/lists/{research_key}");
    let (_, original) = fixture.json(Method::GET, &path, None).await;
    let (status, archived) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"archived":{"expected":false,"value":true}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{archived}");
    assert_eq!(archived["list"]["archived"], true);
    let (status, index) = fixture.json(Method::GET, "/api/lists", None).await;
    assert_eq!(status, StatusCode::OK, "{index}");
    assert_eq!(index["lists"], json!([]));
    let (status, conflict) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"name":"  RESEARCH  "})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["code"], "saved_list_name_conflict");
    assert_eq!(
        conflict["details"],
        json!({
            "list_key": research_key, "slug": "research", "name": "Research", "archived": true
        })
    );

    let (status, index) = fixture
        .json(Method::GET, "/api/lists?include_archived=true", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{index}");
    assert_eq!(index["lists"], json!([archived["list"]]));
    let (status, detail) = fixture.json(Method::GET, "/api/lists/research", None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["items"], original["items"]);
    assert_eq!(detail["list"]["archived"], true);

    let (status, conflict) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({
                "name":{"expected":"Research","value":"Do not rename"},
                "archived":{"expected":false,"value":true}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["details"]["fields"], json!(["archived"]));

    let (status, restored) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"archived":{"expected":true,"value":false}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["list"]["name"], original["list"]["name"]);
    assert_eq!(restored["list"]["archived"], false);
    let (_, index) = fixture.json(Method::GET, "/api/lists", None).await;
    assert_eq!(index["lists"], json!([restored["list"]]));

    let (status, invalid) = fixture
        .json(Method::GET, "/api/lists?include_archived=maybe", None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(invalid["code"], "invalid_request");
}

#[tokio::test]
async fn encounter_tags_are_checked_across_settings_directory_and_roster() {
    let fixture = Fixture::new();
    let (status, original) = fixture
        .json(
            Method::POST,
            "/api/encounters",
            Some(json!({"name":"Temple","tags":[" Ruins ","", "Adventure", "ruins"]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{original}");
    let tags = json!(["Adventure", "Ruins"]);
    assert_eq!(original["encounter"]["tags"], tags);
    let key = original["encounter"]["encounter_key"].as_str().unwrap();
    let path = format!("/api/encounters/{key}");
    let (status, _) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"archived":{"expected":false,"value":true}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for endpoint in [path.clone(), format!("{path}/settings")] {
        let (_, view) = fixture.json(Method::GET, &endpoint, None).await;
        assert_eq!(view["encounter"]["tags"], tags);
        assert_eq!(view["encounter"]["archived"], true);
    }
    let (status, conflict) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({
                "tags":{"expected":[],"value":["new"]},"name":{"expected":"Temple","value":"Wrong"}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["details"]["fields"], json!(["tags"]));
    for (endpoint, method, payload) in [
        (
            "/api/encounters",
            Method::POST,
            json!({"name":"Invalid","tags":null}),
        ),
        (path.as_str(), Method::PATCH, json!({"tags":null})),
        (
            path.as_str(),
            Method::PATCH,
            json!({"tags":{"expected":tags,"value":null}}),
        ),
    ] {
        let (status, _) = fixture.json(method, endpoint, Some(payload)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (_, directory) = fixture.json(Method::GET, "/api/encounters", None).await;
    let row = directory["encounters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["encounter_key"] == key)
        .unwrap();
    assert_eq!(row["tags"], tags);
    assert_eq!(row["name"], "Temple");
    let (status, _) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"tags":{"expected":tags,"value":[]}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, final_view) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(final_view["encounter"]["tags"], json!([]));
}

#[tokio::test]
async fn encounter_routes_use_real_router_wiring() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let (status, body) = fixture.json(Method::GET, "/api/encounters", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounters"][0]["slug"], "ambush");
    let (status, body) = fixture
        .json(Method::GET, "/api/encounters/condition-definitions", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["condition_ref"] == "conditionitems:TBSHQspnbcqxsmjL")
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters",
            Some(json!({"name":"Boss Fight","description":"Climax","note":"Bring maps"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounter"]["slug"], "boss-fight");
    let path = format!("/api/encounters/{ambush_key}");
    let (status, body) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounter"]["encounter_key"], ambush_key);
    assert_eq!(body["participants"][0]["participant_key"], kyra_key);
    let receipt = json!({"encounter_key":ambush_key});
    let(status,body)=fixture.json(Method::PATCH,&path,Some(json!({"slug":{"expected":"ambush","value":"renamed-ambush"},"name":{"expected":"Ambush","value":"Renamed Ambush"},"description":{"expected":null,"value":"Updated"},"note":{"expected":null,"value":"Updated note"},"archived":{"expected":false,"value":true}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let path = format!("/api/encounters/{ambush_key}");
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/record"),
            Some(json!({"request_id":"add-actor","record_ref":ACTOR,"quantity":2,"initiative":18})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/manual"),
            Some(json!({"display_name":"Valeros","max_hp":30,"current_hp":25,"initiative":20})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let participant_path = format!("{path}/participants/{kyra_key}");
    let detail = fixture.service.encounter(&ambush_key).unwrap();
    let request = participant_edit(&detail.participants[0], "Renamed Kyra");
    let (status, body) = fixture
        .json(Method::PATCH, &participant_path, Some(request))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let other = &detail.participants[1].participant_key;
    for placement in ["before", "after"] {
        let (status, body) = fixture
            .json(
                Method::POST,
                &format!("{path}/participants/reorder"),
                Some(json!({
                    "participant_key": other,
                    "target_participant_key": kyra_key,
                    "placement": placement,
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, receipt);
    }
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/turn"),
            Some(json!({"participant_key":kyra_key})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let revision = fixture.service.encounter(&ambush_key).unwrap().revision;
    let(status,body)=fixture.json(Method::POST,&format!("{participant_path}/conditions"),Some(json!({"request_id":"apply-frightened","expected_encounter_revision":revision,"name":"Frightened","value":1,"duration":{"amount":2,"unit":"rounds","timing":{"participant_key":kyra_key,"event":"end"}}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let detail = fixture.service.encounter(&ambush_key).unwrap();
    let condition = &detail
        .participants
        .iter()
        .find(|p| p.participant_key == kyra_key)
        .unwrap()
        .conditions[0];
    let condition_path = format!("{participant_path}/conditions/{}", condition.condition_id);
    let update = json!({"request_id":"edit-frightened","expected_encounter_revision":detail.revision,"name":"Frightened","value":2,"duration":{"amount":1,"unit":"rounds","timing":{"participant_key":kyra_key,"event":"end"}}});
    for condition_id in [condition.condition_id, condition.condition_id + 1] {
        let mut request = update.clone();
        request["condition_id"] = json!(condition_id);
        let (status, body) = fixture
            .json(Method::PATCH, &condition_path, Some(request))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    assert_eq!(fixture.service.encounter(&ambush_key).unwrap(), detail);
    let (status, body) = fixture
        .json(Method::PATCH, &condition_path, Some(update.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let revision = fixture.service.encounter(&ambush_key).unwrap().revision;
    let mut update = update;
    update["expected_encounter_revision"] = json!(revision);
    update["request_id"] = json!("wrong-owner");
    let wrong = format!(
        "{path}/participants/wrong_participant/conditions/{}",
        condition.condition_id
    );
    let (status, body) = fixture.json(Method::PATCH, &wrong, Some(update)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "encounter_participant_not_found");
    let remove = json!({"request_id":"remove-frightened","expected_encounter_revision":revision,"intent":"remove_effect"});
    let (status, body) = fixture
        .json(Method::DELETE, &wrong, Some(remove.clone()))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "encounter_participant_not_found");
    let (status, body) = fixture
        .json(Method::DELETE, &condition_path, Some(remove))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let (status, body) = fixture.json(Method::DELETE, &participant_path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let (status, body) = fixture.json(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounter_key"], ambush_key);
    assert_eq!(body["deleted"], true);
    let (status, body) = fixture
        .json(Method::GET, "/api/encounters/missing", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "encounter_not_found");
}

#[tokio::test]
async fn condition_review_queries_and_lifecycle_json_use_typed_errors() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let base = format!("/api/encounters/{ambush_key}");
    for route in ["persistent-review", "condition-lifecycle-actions"] {
        for (suffix, expected, code) in [
            (String::new(), StatusCode::BAD_REQUEST, "invalid_request"),
            (
                "?participant_key=absent".into(),
                StatusCode::NOT_FOUND,
                "encounter_participant_not_found",
            ),
            (format!("?participant_key={kyra_key}"), StatusCode::OK, ""),
        ] {
            let (status, body) = fixture
                .json(Method::GET, &format!("{base}/{route}{suffix}"), None)
                .await;
            assert_eq!(status, expected, "{body}");
            if !status.is_success() {
                assert_eq!(body["code"], code);
            }
        }
    }
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{base}/condition-lifecycle"),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
}

#[tokio::test]
async fn documented_json_operations_return_app_errors_for_malformed_bodies() {
    let fixture = Fixture::without_reference();
    let router = fixture.router();
    let document = crate::openapi().unwrap();
    for (template, operations) in document["paths"].as_object().unwrap() {
        let path = template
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
        }
    }
}

#[tokio::test]
async fn sparse_condition_edits_preserve_values_and_bind_receipts_to_changes() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let encounter = || fixture.service.encounter(&ambush_key).unwrap();
    let base = format!(
        "/api/encounters/{}/participants/{}/conditions",
        ambush_key, kyra_key
    );
    let duration =
        json!({"unit":"minutes","amount":3,"timing":{"event":"end","participant_key":kyra_key}});
    let (status, body) = fixture.json(Method::POST, &base, Some(json!({
        "request_id":"add", "expected_encounter_revision":encounter().revision,
        "name":"Marked","value":2,"note":"original","source_participant_key":kyra_key,"duration":duration,
    }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = encounter();
    let original = &before.participants[0].conditions[0];
    let path = format!("{base}/{}", original.condition_id);
    let rename = json!({"request_id":"rename","expected_encounter_revision":before.revision,"name":"Marked by scout"});
    let (status, preview) = fixture
        .json(
            Method::POST,
            &format!("{path}/preview"),
            Some(rename.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["consequences"], json!([]));
    assert_eq!(encounter(), before);
    let (status, receipt) = fixture
        .json(Method::PATCH, &path, Some(rename.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let renamed = encounter();
    let condition = &renamed.participants[0].conditions[0];
    assert_eq!(condition.name, "Marked by scout");
    assert_eq!(condition.duration, original.duration);
    assert_eq!(condition.note, original.note);
    assert_eq!(condition.value, original.value);
    assert_eq!(
        condition.source_participant_key,
        original.source_participant_key
    );
    assert_eq!(condition.origin, original.origin);
    let (status, recovered) = fixture
        .json(Method::PATCH, &path, Some(rename.clone()))
        .await;
    assert_eq!((status, recovered), (StatusCode::OK, receipt));
    assert_eq!(encounter(), renamed);
    let mut other = rename.clone();
    other["note"] = Value::Null;
    let (status, error) = fixture.json(Method::PATCH, &path, Some(other)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error["message"].as_str().unwrap().contains("reused"));
    // A historical replacement receipt cannot establish whether absent fields were preserved.
    let legacy = json!({"action":"update_condition","participant_key":kyra_key,"request":{
        "condition_id": original.condition_id, "name":"Marked by scout", "request_id":"rename",
        "expected_encounter_revision":before.revision, "event_intent":"apply","decisions":{"keep_upright":false},
        "scope":{"kind":"everyone"},"extra_action":{"kind":"unspecified"},"parameters":{"kind":"none"},"immunity_override":false
    }});
    let workspace = atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    assert_eq!(
        write
            .connection()
            .execute(
                "UPDATE encounter_command_receipts SET intent_json=?1 WHERE request_id='rename'",
                [legacy.to_string()]
            )
            .unwrap(),
        1
    );
    write.commit().unwrap();
    let (status, error) = fixture.json(Method::PATCH, &path, Some(rename)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error["message"].as_str().unwrap().contains("reused"));
    assert_eq!(encounter(), renamed);
    let (status, body) = fixture.json(Method::PATCH, &path, Some(json!({
        "request_id":"clear", "expected_encounter_revision":renamed.revision, "duration":null, "note":null, "value":null, "source_participant_key":null,
    }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let after_clear = encounter();
    let cleared = &after_clear.participants[0].conditions[0];
    assert_eq!(cleared.name, condition.name);
    assert!(
        cleared.note.is_none()
            && cleared.duration.is_none()
            && cleared.value.is_none()
            && cleared.source_participant_key.is_none()
    );
    let (status, _) = fixture.json(Method::PATCH, &path, Some(json!({
        "request_id":"stale","expected_encounter_revision":renamed.revision, "note":"outdated",
    }))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(encounter(), after_clear);
}

#[tokio::test]
async fn sparse_modeled_condition_edits_keep_scope_parameters_and_application_identity() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let encounter = || fixture.service.encounter(&ambush_key).unwrap();
    let base = format!(
        "/api/encounters/{}/participants/{}/conditions",
        ambush_key, kyra_key
    );
    let catalog = fixture.service.encounter_condition_definitions().unwrap();
    for (name, settings) in [
        (
            "Off-Guard",
            json!({"scope":{"kind":"selected_participants","participant_keys":[kyra_key]}}),
        ),
        (
            "Fleeing",
            json!({"parameters":{"kind":"fleeing","subject":{"kind":"other","description":"Thunder"}}}),
        ),
        (
            "Quickened",
            json!({"extra_action":{"kind":"restricted","actions":["stride"],"guidance":"When in sunlight"}}),
        ),
    ] {
        let condition_ref = &catalog
            .conditions
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .condition_ref;
        let mut application = json!({"request_id":name, "expected_encounter_revision":encounter().revision, "condition_ref":condition_ref, "immunity_override":true});
        application
            .as_object_mut()
            .unwrap()
            .extend(settings.as_object().unwrap().clone());
        let (status, body) = fixture.json(Method::POST, &base, Some(application)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let before = encounter();
        let condition = before.participants[0]
            .conditions
            .iter()
            .find(|c| c.name == name)
            .unwrap();
        let path = format!("{base}/{}", condition.condition_id);
        let (status, body) = fixture.json(Method::PATCH, &path, Some(json!({"request_id":format!("edit-{name}"),"expected_encounter_revision":before.revision,"note":"observed"}))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let after = encounter();
        let edited = after.participants[0]
            .conditions
            .iter()
            .find(|c| c.condition_id == condition.condition_id)
            .unwrap();
        assert_eq!(edited.scope, condition.scope);
        assert_eq!(edited.extra_action, condition.extra_action);
        assert_eq!(edited.parameters, condition.parameters);
        assert_eq!(edited.origin, condition.origin);
        assert!(edited.immunity_override);
        let (status, error) = fixture.json(Method::PATCH, &path, Some(json!({"request_id":format!("retarget-{name}"),"expected_encounter_revision":after.revision,"origin":{"application_id":"different","grant_slot":"condition"}}))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(error["message"].as_str().unwrap().contains("identity"));
        assert_eq!(encounter(), after);
    }
}

fn participant_edit(participant: &atlas_app_model::EncounterParticipantView, name: &str) -> Value {
    json!({"expected_revision":participant.revision,"display_name":name})
}

#[tokio::test]
async fn saved_list_reorder_route_uses_path_identity_and_strict_placement() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let path = format!("/api/lists/{research_key}/items");
    let (status, body) = fixture
        .json(
            Method::POST,
            &path,
            Some(json!({"record_ref":SECOND_ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fixture.seed_signed_positions(&research_key);
    let request =
        json!({"record_ref":ACTION,"target_record_ref":SECOND_ACTION,"placement":"after"});
    let path = format!("{path}/reorder");
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list_key"], research_key);
    assert_eq!(body["record_key"], ACTION);
    assert_eq!(body["outcome"], "reordered");
    let (_, detail) = fixture
        .json(Method::GET, &format!("/api/lists/{research_key}"), None)
        .await;
    assert_eq!(detail["items"][0]["record_key"], SECOND_ACTION);
    let mut before = request.clone();
    before["placement"] = json!("before");
    let (status, body) = fixture.json(Method::POST, &path, Some(before)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, detail) = fixture
        .json(Method::GET, &format!("/api/lists/{research_key}"), None)
        .await;
    assert_eq!(detail["items"][0]["record_key"], ACTION);
    for invalid in [
        {
            let mut v = request.clone();
            v["placement"] = json!("above");
            v
        },
        {
            let mut v = request.clone();
            v.as_object_mut().unwrap().remove("target_record_ref");
            v
        },
        {
            let mut v = request;
            v["unexpected"] = json!(true);
            v
        },
    ] {
        let (status, body) = fixture.json(Method::POST, &path, Some(invalid)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
}

#[tokio::test]
async fn encounter_settings_returns_only_editor_fields_without_reference_data() {
    let fixture = Fixture::new();
    let (ambush_key, _) = fixture.seed_ambush();
    let path = format!("/api/encounters/{ambush_key}");
    let (_, detail) = fixture.json(Method::GET, &path, None).await;
    assert!(!detail["participants"].as_array().unwrap().is_empty());
    atlas_search::test_support::invalidate_reference(
        fixture.service.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    let mut expected = detail["encounter"].clone();
    for field in [
        "round_number",
        "current_turn_participant_name",
        "participant_count",
    ] {
        expected.as_object_mut().unwrap().remove(field);
    }
    let mut settings = json!({"encounter":expected, "revision": detail["revision"]});
    if let Some(note) = detail.get("note") {
        settings["note"] = note.clone()
    }
    for read in [
        &format!("{path}/settings"),
        "/api/encounters/ambush/settings",
    ] {
        let (ok, body) = fixture.json(Method::GET, read, None).await;
        assert_eq!(ok, StatusCode::OK, "{body}");
        assert_eq!(body, settings);
    }
}

#[tokio::test]
async fn blank_names_are_rejected_on_create_and_explicit_metadata_edits() {
    let fixture = Fixture::new();
    let (ambush_key, _) = fixture.seed_ambush();
    let research_key = fixture.seed_research();
    for (collection, domain, key) in [
        ("lists", "list", &research_key),
        ("encounters", "encounter", &ambush_key),
    ] {
        let collection = format!("/api/{collection}");
        let path = format!("{collection}/{key}");
        let (ok, original) = fixture.json(Method::GET, &path, None).await;
        assert_eq!(ok, StatusCode::OK);
        let (status, body) = fixture
            .json(Method::POST, &collection, Some(json!({"name":" \t"})))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
        for (expected, status, code) in [
            (
                json!("stale title"),
                StatusCode::CONFLICT,
                "saved_edit_conflict",
            ),
            (
                original[domain]["name"].clone(),
                StatusCode::BAD_REQUEST,
                "invalid_request",
            ),
        ] {
            let edit = json!({
                "name":{"expected":expected,"value":" \t"},
                "description":{"expected":original[domain]["description"],"value":"Changed"},
            });
            let (response, body) = fixture.json(Method::PATCH, &path, Some(edit)).await;
            assert_eq!(response, status, "{body}");
            assert_eq!(body["code"], code);
        }
        let (_, saved) = fixture.json(Method::GET, &path, None).await;
        assert_eq!(saved[domain], original[domain]);
    }
}

#[tokio::test]
async fn saved_metadata_edits_follow_keys_across_slug_reuse() {
    let fixture = Fixture::new();
    let (ambush_key, _) = fixture.seed_ambush();
    let research_key = fixture.seed_research();
    for (collection, domain, original, key_name, key) in [
        ("lists", "list", "research", "list_key", &research_key),
        (
            "encounters",
            "encounter",
            "ambush",
            "encounter_key",
            &ambush_key,
        ),
    ] {
        let base = format!("/api/{collection}");
        let by_slug = format!("{base}/{original}");
        let by_key = format!("{base}/{key}");
        let (ok, read) = fixture.json(Method::GET, &by_slug, None).await;
        assert_eq!(ok, StatusCode::OK);
        assert_eq!(read[domain][key_name], key.as_str());
        for invalid in [&by_slug, &format!("{base}/never-created")] {
            assert_eq!(
                fixture.json(Method::DELETE, invalid, None).await.0,
                StatusCode::NOT_FOUND
            );
        }
        let edit = json!({"slug": {"expected": original, "value": "renamed"}, "name": {"expected": read[domain]["name"], "value":"Renamed resource"}});
        let (miss, _) = fixture
            .json(Method::PATCH, &by_slug, Some(edit.clone()))
            .await;
        assert_eq!(miss, StatusCode::NOT_FOUND);
        assert_eq!(
            fixture.json(Method::PATCH, &by_key, Some(edit)).await.0,
            StatusCode::OK
        );
        let create = if collection == "lists" {
            json!({"name":"New list", "slug":original})
        } else {
            json!({"name": "Ambush"})
        };
        let (ok, new) = fixture.json(Method::POST, &base, Some(create)).await;
        assert_eq!(ok, StatusCode::OK, "{new}");
        let replacement_key = new[domain][key_name].as_str().unwrap();
        assert_ne!(replacement_key, key);
        assert_eq!(
            fixture.json(Method::DELETE, &by_slug, None).await.0,
            StatusCode::NOT_FOUND
        );
        let (ok, deleted) = fixture.json(Method::DELETE, &by_key, None).await;
        assert_eq!(ok, StatusCode::OK, "{deleted}");
        assert_eq!(deleted[key_name], key.as_str());
        assert_eq!(
            fixture.json(Method::DELETE, &by_key, None).await.0,
            StatusCode::NOT_FOUND
        );
        let (ok, still_present) = fixture.json(Method::GET, &by_slug, None).await;
        assert_eq!(ok, StatusCode::OK);
        assert_eq!(still_present[domain][key_name], replacement_key);
    }
}

#[tokio::test]
async fn exact_search_is_model_free_filtered_and_generation_bound() {
    let fixture = Fixture::with_exact_names();
    let path = "/api/search/exact";
    let (status, page) = fixture
        .json(
            Method::POST,
            path,
            Some(json!({"query":"  \"tEST  ACTION   1\" "})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 7);
    let matches = page["matches"].as_array().unwrap();
    assert_eq!(matches.len(), 5);
    assert_eq!(matches[0]["record"]["record_key"], ACTION);
    assert_eq!(matches[0]["match_kind"], "normalized_name");
    assert!(matches[1..].iter().all(|row| row["match_kind"] == "alias"));

    let (status, filtered) = fixture
        .json(Method::POST, path, Some(json!({
            "query":"Test Action 1",
            "filter":{"kind":"set_match","clause_id":"fire","field":"traits","op":"includes_any","values":["fire"]},
            "expected_artifact_generation":page["artifact_generation"],
        })))
        .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(filtered["total"], 1);
    assert_eq!(filtered["matches"][0]["record"]["record_key"], ACTION);

    let (status, missing) = fixture
        .json(
            Method::POST,
            path,
            Some(json!({"query":"test action","filter":null})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing}");
    assert_eq!(missing["matches"], json!([]));

    let (status, _) = fixture
        .json(
            Method::POST,
            path,
            Some(json!({
                "query":"Test Action 1",
                "expected_artifact_generation":"older-generation"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    for query in [" ".into(), "\"unclosed".into(), "x".repeat(16_385)] {
        let (status, body) = fixture
            .json(Method::POST, path, Some(json!({"query":query})))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn search_recovery_clears_filters_only_for_an_excluded_exact_match() {
    let fixture = Fixture::with_exact_names();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    let fire = json!({"kind":"set_match","field":"traits","op":"includes_any","values":["fire"]});
    let spell = json!({"kind":"in","field":"kind","values":["spell"]});
    for (query, filter, expected) in [
        ("Test Action 1", json!(null), json!(null)),
        ("Test Action 1", fire.clone(), json!(null)),
        (
            "Test Action 1",
            spell.clone(),
            json!({"kind":"clear_filters"}),
        ),
        ("Alternate 0", fire.clone(), json!({"kind":"clear_filters"})),
        (
            r#""Alternate 0""#,
            fire.clone(),
            json!({"kind":"clear_filters"}),
        ),
        ("Bremble", spell.clone(), json!(null)),
        (
            "Bremble",
            fire.clone(),
            json!({"kind":"spelling","queries":["Bramble"]}),
        ),
        ("Hnut Pery", fire, json!(null)),
        ("a missing record", spell, json!(null)),
    ] {
        let (status, response) = fixture
            .json(
                Method::POST,
                "/api/search/recovery",
                Some(json!({
                    "query": query, "filter": filter, "mode": "hybrid", "search_content":"all",
                    "include_journal_pages": true, "expected_artifact_generation": generation,
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["action"], expected, "{query} {filter}");
    }
    let (status, _) = fixture
        .json(
            Method::POST,
            "/api/search/recovery",
            Some(json!({
                "query":"Test Action 1", "mode":"hybrid","search_content":"all",
                "include_journal_pages":true,"expected_artifact_generation":"stale",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn search_recovery_offers_whole_queries_without_embeddings() {
    let fixture = Fixture::with_exact_names();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    for (query, mode, expected) in [
        (
            "Treaet Woudns",
            "hybrid",
            json!({"kind":"spelling","queries":["Treat Wounds"]}),
        ),
        (
            "spellls that let me tleeport",
            "hybrid",
            json!({"kind":"spelling","queries":["spells that let me teleport"]}),
        ),
        ("spellls that let me tleeport", "lexical", json!(null)),
        (
            "tleeport silently past Kyzvra",
            "hybrid",
            json!({"kind":"spelling","queries":["teleport silently past Kyzvra"]}),
        ),
        (
            "Bremble",
            "hybrid",
            json!({"kind":"spelling","queries":["Bramble","Brimble"]}),
        ),
        (
            "Lightning Blot",
            "hybrid",
            json!({"kind":"spelling","queries":["Lightning Bolt"]}),
        ),
        (
            "Ligthning Blot",
            "hybrid",
            json!({"kind":"spelling","queries":["Lightning Bolt"]}),
        ),
        (
            "Summon Fye",
            "hybrid",
            json!({"kind":"spelling","queries":["Summon Fey"]}),
        ),
        (
            "Faer",
            "hybrid",
            json!({"kind":"spelling","queries":["Fear"]}),
        ),
        ("Zorbt", "hybrid", json!(null)),
        ("Summon Fly", "hybrid", json!(null)),
        ("lightning ball", "hybrid", json!(null)),
        ("fye", "hybrid", json!(null)),
        ("an unfamiliar respec", "hybrid", json!(null)),
        (
            "Some prety long thing with a tpyo",
            "hybrid",
            json!({"kind":"spelling","queries":["Some pretty long thing with a typo","Some prey long thing with a typo","Some piety long thing with a typo"]}),
        ),
        (
            "build a new house with enough spce for our supplies",
            "hybrid",
            json!({"kind":"spelling","queries":[
                "build a new house with enough space for our supplies",
                "build a new house with enough spec for our supplies",
                "build a new house with enough spice for our supplies"
            ]}),
        ),
        (
            "\"enough\" spce \"for\"",
            "hybrid",
            json!({"kind":"spelling","queries":[
                "\"enough\" spec \"for\"", "\"enough\" space \"for\"", "\"enough\" spice \"for\""
            ]}),
        ),
        ("\"Treaet Woudns\"", "hybrid", json!(null)),
        ("actions:abcdefghijklmnop", "hybrid", json!(null)),
        ("a\u{301}tleeport", "hybrid", json!(null)),
        ("átleeport", "hybrid", json!(null)),
        ("find achem", "hybrid", json!(null)),
        ("tReAt Wounds", "hybrid", json!(null)),
    ] {
        let (status, response) = fixture
            .json(
                Method::POST,
                "/api/search/recovery",
                Some(json!({
                    "query":query, "mode":mode,"search_content":"all",
                    "include_journal_pages":true,"expected_artifact_generation":generation,
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["action"], expected, "{query}");
    }
}

#[tokio::test]
async fn search_page_bounds_and_lexical_defaults_match_the_request_contract() {
    let fixture = Fixture::new();
    let text = json!({"kind":"text_search", "query":"Record", "mode":"lexical"});
    let mut baseline = None;
    for lexical in [
        None,
        Some(json!(null)),
        Some(json!({"fields":"all","match":"complete_terms"})),
    ] {
        let mut criteria = text.clone();
        if let Some(value) = lexical {
            criteria["lexical"] = value;
        }
        let (status, page) = fixture
            .json(
                Method::POST,
                "/api/search/page",
                Some(json!({"criteria":criteria,"page":{"number":1,"size":100}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["result_detail"], "records");
        assert_eq!(baseline.get_or_insert_with(|| page.clone()), &page);
    }
    for (number, size, expected) in [
        (1, 1, StatusCode::OK),
        (0, 1, StatusCode::BAD_REQUEST),
        (1, 0, StatusCode::BAD_REQUEST),
        (1, 101, StatusCode::BAD_REQUEST),
    ] {
        let (status, page) = fixture
            .json(
                Method::POST,
                "/api/search/page",
                Some(json!({"criteria":text,"page":{"number":number,"size":size}})),
            )
            .await;
        assert_eq!(status, expected, "{page}");
    }
}

#[tokio::test]
async fn malformed_url_parameters_return_app_errors() {
    let fixture = Fixture::without_reference();
    for (method, path) in [
        (
            Method::PATCH,
            "/api/encounters/example/participants/example/conditions/9223372036854775808",
        ),
        (Method::GET, "/api/lists?include_archived=maybe"),
        (Method::GET, "/api/lists/%FF"),
    ] {
        let (status, body) = fixture.json(method, path, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request", "{body}");
    }
}

#[tokio::test]
async fn malformed_json_route_body_returns_app_error_envelope() {
    let fixture = Fixture::without_reference();
    let response = fixture
        .router()
        .oneshot(
            Request::post("/api/filters/editor")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{"))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("invalid JSON request body")
    );
}

#[tokio::test]
async fn participant_revision_is_required_and_stale_edits_return_409() {
    let fixture = Fixture::new();
    let (ambush_key, _) = fixture.seed_ambush();
    let detail = fixture.service.encounter("ambush").unwrap();
    let participant = &detail.participants[0];
    let path = format!(
        "/api/encounters/ambush/participants/{}",
        participant.participant_key
    );
    let mut request = participant_edit(participant, "Edited");
    request.as_object_mut().unwrap().remove("expected_revision");
    let (status, body) = fixture
        .json(Method::PATCH, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");
    request["expected_revision"] = json!(participant.revision - 1);
    let (status, body) = fixture
        .json(Method::PATCH, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "encounter_participant_conflict");
    request["expected_revision"] = json!(participant.revision);
    for body in [
        json!({"expected_revision":participant.revision,"participant_key":participant.participant_key}),
        json!({"expected_revision":participant.revision,"max_hp":99}),
        json!({"expected_revision":participant.revision,"display_name":null}),
        json!([
            participant.revision,
            null,
            null,
            null,
            null,
            null,
            null,
            null,
            null
        ]),
    ] {
        let (status, body) = fixture.json(Method::PATCH, &path, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    assert_eq!(fixture.service.encounter("ambush").unwrap(), detail);
    request["initiative"] = json!(19);
    request["note"] = json!("Track this");
    let (status, body) = fixture.json(Method::PATCH, &path, Some(request)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"encounter_key":ambush_key}));
    let edited = fixture
        .service
        .encounter("ambush")
        .unwrap()
        .participants
        .remove(0);
    assert_eq!(edited.display_name, "Edited");
    assert_eq!(edited.initiative, Some(19));
    assert_eq!(edited.note.as_deref(), Some("Track this"));
    assert_eq!(edited.max_hp, participant.max_hp);
    assert_eq!(edited.current_hp, participant.current_hp);
    assert_eq!(edited.temporary_hp, participant.temporary_hp);
    assert_eq!(edited.variant_origin, participant.variant_origin);
    assert_eq!(edited.hp_origin, participant.hp_origin);
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"expected_revision":edited.revision,"initiative":null,"note":null})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cleared = fixture
        .service
        .encounter("ambush")
        .unwrap()
        .participants
        .remove(0);
    assert_eq!(cleared.initiative, None);
    assert_eq!(cleared.note, None);
    assert_eq!(cleared.display_name, "Edited");
}

#[tokio::test]
async fn participant_variant_patch_rejects_ineligible_actors_and_preserves_legacy_hp() {
    use atlas_app_model::EncounterParticipantVariantView;

    for kind in ["hazard", "pc"] {
        let fixture = Fixture::new();
        let (ambush_key, kyra_key) = fixture.seed_ambush();
        fixture.seed_legacy_variant(&kyra_key, kind);
        let path = format!("/api/encounters/{ambush_key}/participants/{kyra_key}");
        let read = || fixture.service.encounter(&ambush_key).unwrap();
        let original = read();
        let participant = &original.participants[0];
        for variant in ["elite", "weak"] {
            let (status, body) = fixture.json(Method::PATCH, &path, Some(json!({
                "expected_revision":participant.revision, "participant_variant":variant, "note":"Rejected"
            }))).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}: {body}");
            assert_eq!(body["code"], "invalid_request");
            let after = read();
            assert_eq!(after.revision, original.revision);
            assert_eq!(after.participants[0], *participant);
        }
        let (status, body) = fixture
            .json(
                Method::PATCH,
                &path,
                Some(json!({
                    "expected_revision":participant.revision, "note":"Legacy edit"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{kind}: {body}");
        let edited = read().participants.remove(0);
        assert_eq!(
            edited.participant_variant,
            EncounterParticipantVariantView::Elite
        );
        let (status, body) = fixture
            .json(
                Method::PATCH,
                &path,
                Some(json!({
                    "expected_revision":edited.revision, "participant_variant":"normal"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{kind}: {body}");
        let repaired = read().participants.remove(0);
        assert_eq!(
            repaired.participant_variant,
            EncounterParticipantVariantView::Normal
        );
        assert_eq!(repaired.hp_origin, "derived_edited");
        assert_eq!((repaired.max_hp, repaired.current_hp), (Some(43), Some(31)));
        assert_eq!(repaired.note.as_deref(), Some("Legacy edit"));
    }
}

#[tokio::test]
async fn turn_review_and_advance_use_explicit_revision_path_and_typed_failures() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let (status, review) = fixture
        .json(Method::GET, "/api/encounters/ambush/turn-review", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{review}");
    assert_eq!(review["next_participant_key"], kyra_key);
    let request = json!({"request_id":"next","expected_revision":review["expected_revision"]});
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/advance",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounter_key"], ambush_key);
    let boundary_key = body["boundary_key"].as_str().unwrap();
    assert!(boundary_key.starts_with("turn_"));
    let (status, retry) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/advance",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{retry}");
    assert_eq!(retry, body);
    let (status, next_review) = fixture
        .json(Method::GET, "/api/encounters/ambush/turn-review", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{next_review}");
    let (status, next) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/advance",
            Some(json!({"request_id":"next-boundary","expected_revision":next_review["expected_revision"]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{next}");
    assert_ne!(next["boundary_key"], body["boundary_key"]);
    let (status, superseded_retry) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/advance",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{superseded_retry}");
    assert_eq!(superseded_retry, body);
    let mut stale = request;
    stale["request_id"] = json!("next-stale");
    let (status, body) = fixture
        .json(Method::POST, "/api/encounters/ambush/advance", Some(stale))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "encounter_turn_conflict");
    for body in [
        json!({}),
        json!({"request_id":"bad","expected_revision":null}),
        json!({"request_id":"bad","expected_revision":1.5}),
        json!({"request_id":"bad","expected_revision":7,"encounter_ref":"spoof"}),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/encounters/ambush/advance", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    let (status, body) = fixture
        .json(Method::POST, "/api/encounters/ambush/turn", Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn turn_resource_route_preserves_intent_and_uses_participant_path_identity() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let review = fixture.service.encounter_turn_review("ambush").unwrap();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/advance",
            Some(json!({"request_id":"start","expected_revision":review.expected_revision})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail = fixture.service.encounter("ambush").unwrap();
    let turn_key = detail.participants[0]
        .turn_resources
        .as_ref()
        .unwrap()
        .turn_key
        .clone();
    let path = format!("/api/encounters/ambush/participants/{kyra_key}/turn-resources");
    let mut request = json!({"request_id":"manual-reaction","turn_key":turn_key,"expected_encounter_revision":detail.revision,"action":{"kind":"spend","resource":"reaction"}});
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"encounter_key":ambush_key}));
    request["request_id"] = json!("stale-reaction");
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "encounter_turn_conflict");
    request["action"] = json!({"kind":"spend","resource":"anything"});
    let (status, body) = fixture.json(Method::POST, &path, Some(request)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn hp_actions_require_explicit_contract_and_use_path_identity_and_receipt() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let detail = fixture.service.encounter("ambush").unwrap();
    let path = format!("/api/encounters/ambush/participants/{kyra_key}/hp");
    let mut request = json!({"request_id":"hp-action","action":{"kind":"damage","amount":"10+2"}});
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");
    request["expected_revision"] = json!(detail.participants[0].revision - 1);
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "encounter_participant_conflict");
    request["expected_revision"] = json!(detail.participants[0].revision);
    let (status, body) = fixture
        .json(Method::POST, &path, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"encounter_key":ambush_key}));
    assert_eq!(
        fixture.service.encounter("ambush").unwrap().participants[0].current_hp,
        Some(8)
    );
    // A retry may use the stable key instead of the slug. The body and path
    // identity still have to match the committed event.
    let canonical = format!("/api/encounters/{ambush_key}/participants/{kyra_key}/hp");
    let (status, replay) = fixture
        .json(Method::POST, &canonical, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay, body);
    request["action"] = json!({"kind":"damage","amount":"3"});
    let (status, conflict) = fixture
        .json(Method::POST, &canonical, Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{conflict}");
    assert_eq!(conflict["code"], "invalid_request");
    assert_eq!(
        fixture.service.encounter("ambush").unwrap().participants[0].current_hp,
        Some(8)
    );
    request["action"] = json!({"kind":"damage","amount":12});
    let (status, body) = fixture.json(Method::POST, &path, Some(request)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");
}

#[tokio::test]
async fn persistent_preparation_routes_round_trip_a_browser_draft() {
    let fixture = Fixture::new();
    let (_, kyra_key) = fixture.seed_ambush();
    let participant = &kyra_key;
    let revision = fixture.service.encounter("ambush").unwrap().revision;
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("/api/encounters/ambush/participants/{participant}/conditions"),
            Some(json!({
                "request_id": "persistent-condition",
                "expected_encounter_revision": revision,
                "condition_ref": "conditionitems:lDVqvLKA6eF3Df60",
                "parameters": {
                    "kind": "persistent_damage", "formula": "1d6", "damage_type": "fire",
                    "multiplier": "normal", "recovery": {"kind": "standard"}
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = fixture.service.encounter("ambush").unwrap();
    let episode = &before.participants[0].persistent_damage_groups[0].episode_id;
    let group = json!({"episode_id": episode, "damage": {"kind": "table_result", "amount": 4}});
    let (status, preparation) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/persistent-preparation",
            Some(json!({
                "request_id": "review-recovery",
                "expected_encounter_revision": before.revision,
                "participant_key": participant,
                "groups": [group.clone()],
                "recovery": {"episode_id": episode, "dc_override": 0}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preparation}");
    assert_eq!(
        preparation["recovery_draft"]["context"]["participant_key"],
        *participant
    );
    assert_eq!(preparation["recovery_draft"]["dc"], 0);
    assert!(preparation["recovery_draft"]["roll"].is_null());
    assert_eq!(
        fixture.service.encounter("ambush").unwrap().revision,
        before.revision
    );
    let mut apply = json!({
        "request_id": "apply-recovery-draft",
        "expected_encounter_revision": before.revision,
        "participant_key": participant,
        "groups": [group],
        "recoveries": [{"kind": "prepared", "episode_id": episode, "request_id": "review-recovery"}],
        "context": {}
    });
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/persistent-damage",
            Some(apply.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    apply["recoveries"][0] = json!({
        "kind": "prepared", "episode_id": episode, "draft": preparation["recovery_draft"]
    });
    let (status, committed) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/persistent-damage",
            Some(apply.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{committed}");
    assert_eq!(committed["total"], 4);
    let (status, replay) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/persistent-damage",
            Some(apply),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay, committed);
}

#[tokio::test]
async fn dice_routes_forward_typed_requests_and_conflicts() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/flat-check",
            Some(json!({"dc":11})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["dc"], 11);
    assert_eq!(body["outcome"]["formula"], "1d20");
    assert_eq!(
        body["success"].as_bool().unwrap(),
        body["outcome"]["total"].as_i64().unwrap() >= 11
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/flat-check",
            Some(json!({"dc":"bad"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, options) = fixture
        .json(Method::GET, "/api/encounters/ambush/initiative", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{options}");
    assert_eq!(options["encounter_key"], ambush_key);
    let detail = fixture.service.encounter("ambush").unwrap();
    let(status,body)=fixture.json(Method::POST,"/api/encounters/ambush/initiative",Some(json!({"request_id":"initiative-id","artifact_generation":null,"expected_revision":detail.revision,"participants":[{"participant_key":kyra_key,"expected_revision":detail.participants[0].revision,"statistic":"manual","modifier_override":2,"mode":"normal"}]}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request_id"], "initiative-id");
    let selection = json!({"address":{"record_key":TABLE,"embedded_path":[],"source_fingerprint":null},"fields":[],"passage":null});
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/table",
            Some(json!({"selection":selection,"artifact_generation":generation})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!((1..=2).contains(&body["outcome"]["total"].as_i64().unwrap()));
    assert!(
        (1..=2).contains(
            &body["outcome"]["expression"]["dice"][0]["value"]
                .as_i64()
                .unwrap()
        )
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/table",
            Some(json!({"selection":selection,"artifact_generation":"old"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "artifact_generation_changed");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/participants/record",
            Some(json!({"request_id":"add-actor","record_ref":ACTOR,"quantity":1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail = fixture.service.encounter("ambush").unwrap();
    let actor = detail
        .participants
        .iter()
        .find(|p| p.record_key.as_deref() == Some(ACTOR))
        .unwrap();
    let reference = json!({"artifact_generation":generation,"selection":{"address":{"record_key":ACTOR,"embedded_path":[{"collection":"/items","identity":{"SnapshotLocal":{"index":0}}}],"source_fingerprint":fixture.source_fingerprint},"fields":[],"passage":null}});
    let (status, options) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/strike-options",
            Some(json!({"participant_key":actor.participant_key,"reference":reference})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{options}");
    assert_eq!(options["title"], "Claw");
    let mut strike = json!({"participant_key":actor.participant_key,"reference":reference,"request_id":"strike-id","expected_revision":detail.revision,"expected_participant_revision":actor.revision-1,"action":{"kind":"attack","attack_number":2,"mode":"fortune","modifier_override":null}});
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/strike-rolls",
            Some(strike.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "encounter_participant_conflict");
    strike["expected_participant_revision"] = json!(actor.revision);
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/strike-rolls",
            Some(strike.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request_id"], "strike-id");
    assert_eq!(body["participant_key"], actor.participant_key);
    assert_eq!(body["result"]["kind"], "attack");
    assert_eq!(body["result"]["attack_modifier"], 3);
    assert_eq!(body["result"]["attack"]["formula"], "2d20kh1+3");
    assert!(body["result"].get("damage").is_none());

    let mut mixed = strike.clone();
    mixed["action"] = json!({"kind":"damage","attack_number":2,"mode":"fortune"});
    let mut old_envelope = strike.clone();
    old_envelope["roll_kind"] = json!("attack");
    let mut mixed_attack = strike.clone();
    mixed_attack["action"]["damage"] = json!([]);
    let mut incomplete_attack = strike.clone();
    incomplete_attack["action"] = json!({"kind":"attack","mode":"normal"});
    for request in [mixed, old_envelope, mixed_attack, incomplete_attack] {
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/encounters/ambush/strike-rolls",
                Some(request),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }

    let mut bad_number = strike.clone();
    bad_number["action"]["attack_number"] = json!(4);
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/missing/strike-rolls",
            Some(bad_number),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["message"], "Choose attack 1, 2 or 3");

    let mut damage = strike;
    damage["action"] = json!({"kind":"damage"});
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/strike-rolls",
            Some(damage),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["kind"], "damage");
    assert!(body["result"].get("attack").is_none());
    assert_eq!(body["result"]["damage"][0]["formula"], "1d6+2");
    assert_eq!(
        body["result"]["damage_totals"][0]["damage_type"],
        "slashing"
    );
    assert!(body["result"]["persistent_total"].is_null());
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters/ambush/strike-rolls",
            Some(json!({"request_id":"incomplete"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn filter_discovery_transport_keeps_explicit_vocabulary_and_optional_unavailability() {
    let fixture = Fixture::new();
    fixture.seed_research();
    let(status,body)=fixture.json(Method::POST,"/api/filters/values",Some(json!({"kind":"vocabulary","scope":{"kind":"saved_list","list_ref":"research"},"field_id":"traits","text":"fire","limit":20,"selected_values":["retained"]}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["kind"], "vocabulary");
    assert_eq!(body["scope"]["list_ref"], "research");
    assert_eq!(body["values"]["selected_values"][0], "retained");
    assert!(body["values"].get("count_basis").is_none());
    let(status,body)=fixture.json(Method::POST,"/api/filters/counts",Some(json!({"context":{"kind":"filtered","filter":{"kind":"not","predicate":{"kind":"all_of","children":[{"kind":"set_match","clause_id":"negative-condition","field":"traits","op":"includes_any","values":["fire"]}]}},"text":null},"field_id":"traits","clause_id":"negative-condition","values":["fire"]}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["counts"]["status"], "unavailable");
    let(status,_)=fixture.json(Method::POST,"/api/filters/values",Some(json!({"kind":"vocabulary","scope":{"kind":"artifact"},"field_id":"traits","limit":20,"context":{"kind":"filtered","filter":null,"text":"dragon"}}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn related_request_transports_complete_selection_and_generation() {
    let fixture = Fixture::new();
    let (_, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":ACTOR})),
        )
        .await;
    let selection = json!({"record_key":ACTOR,"embedded_path":[{"collection":"/items","identity":{"SnapshotLocal":{"index":0}}}],"field":"/system/description/value","passage":null,"source_fingerprint":fixture.source_fingerprint});
    let generation = detail["artifact_generation"].clone();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/related",
            Some(json!({"selection":selection,"artifact_generation":generation})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["selection"], selection);
    assert_eq!(body["artifact_generation"], generation);
    assert_eq!(body["references"]["kind"], "empty");
    for fingerprint in [Value::Null, json!("stale-source")] {
        let mut stale = selection.clone();
        stale["source_fingerprint"] = fingerprint;
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/related",
                Some(json!({"selection":stale,"artifact_generation":generation})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/related",
            Some(json!({"selection":selection})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn progression_transport_projects_both_directions_and_alternative_witness() {
    let make_feat = |id, name, requirements, level| {
        atlas_search::test_support::record(
            "feats",
            "Item",
            json!({"_id":id,"type":"feat","name":name,"system":{
                "category":"general","level":{"value":level},"prerequisites":{"value":requirements},
                "description":{"value":"<p>Fixture rules.</p>"}
            }}),
        )
    };
    let seed = make_feat("prerequisite0001", "Battle Medicine", json!([]), 1);
    let alternative = make_feat("prerequisite0002", "Steady Hands", json!([]), 1);
    let dependent = make_feat(
        "prerequisite0003",
        "Emergency Medic",
        json!([{"value":"Battle Medicine or Steady Hands"},{"value":"trained in Medicine"}]),
        2,
    );
    let follow_up = make_feat(
        "prerequisite0004",
        "Aftercare",
        json!([{"value":"Emergency Medic"}]),
        4,
    );
    let training = atlas_search::test_support::record(
        "feats",
        "Item",
        json!({
            "_id":"trainingGrant001","name":"Skilled","type":"feat",
            "system":{"category":"general","level":{"value":1},"rules":[
              {"key":"ChoiceSet","rollOption":"benefit","choices":[{"value":"armor"},{"value":"save"}]},
              {"key":"ActiveEffectLike","mode":"upgrade","path":"system.saves.fortitude.rank","value":2,"predicate":["benefit:save"]}
            ]}
        }),
    );
    let fixture = Fixture::with_reference_data(
        false,
        None,
        Some(true),
        16,
        vec![seed, alternative, dependent, follow_up, training],
    );

    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":"feats:prerequisite0003"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(
        detail["progression"]["inline_links"][0]["text"],
        "Battle Medicine"
    );
    let generation = &detail["artifact_generation"];
    let (status, grant) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
               "record_key":"feats:trainingGrant001","artifact_generation":generation,
               "read":{"kind":"graph","direction":"outgoing","scope":"outcomes","offset":0}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{grant}");
    let route = &grant["result"]["page"]["links"][0]["route"];
    let outcome = &route["outcome"];
    assert_eq!(outcome["selection"], "named", "{grant}");
    let rank = &outcome["effect"]["value"];
    assert_eq!(rank["selection"], outcome["selection"]);
    assert_eq!(outcome["rank_context"]["alternative"], 0);
    assert!(rank.get("alternative").is_none());
    assert!(rank.get("grant_key").is_none());
    assert_eq!(route["kind"], "effect");
    type Relation = atlas_app_model::ProgressionRelatedSubjectView;
    serde_json::from_value::<Relation>(route.clone()).unwrap();
    let mut wrong = route.clone();
    wrong["kind"] = json!("reference");
    assert!(serde_json::from_value::<Relation>(wrong).is_err());
    let mut null = route.clone();
    null["outcome"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<Relation>(null).is_err());
    let mut missing = route.clone();
    missing.as_object_mut().unwrap().remove("outcome");
    assert!(
        serde_json::from_value::<atlas_app_model::ProgressionRelatedSubjectView>(missing).is_err()
    );
    assert_eq!(outcome["effect"]["value"]["option"], 1);
    assert_eq!(
        outcome["timing"],
        json!({"trigger":"acquisition","earliest_level":1})
    );
    assert!(outcome["presentation"].get("timing").is_none());
    assert!(route.get("presentation").is_none());
    let (status, forward) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key": "feats:prerequisite0003",
                "artifact_generation": generation,
                "read": {"kind": "overview"},
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{forward}");
    assert!(forward.get("prerequisite_branches").is_none());
    let overview = &forward["result"];
    let cumulative = &overview["prerequisites"][0];
    assert_eq!(cumulative["body"]["kind"], "all_of");
    let alternatives = &cumulative["body"]["children"][0];
    assert_eq!(alternatives["body"]["kind"], "any_of");
    assert_eq!(
        cumulative["body"]["children"][1]["label"],
        "Trained in Medicine"
    );
    let follow_up = &overview["required_by"]["entries"][0];
    assert_eq!(follow_up["title"], "Aftercare");
    assert!(follow_up.get("has_prerequisite_dependents").is_none());
    assert_eq!(follow_up["requirements"][0]["has_prerequisites"], true);
    let (status, branch) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key": "feats:prerequisite0004", "artifact_generation": generation,
                "read": {"kind": "graph_root"}, "include_prerequisite_branches": true,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{branch}");
    assert_eq!(branch["result"]["prerequisites"][0]["shareable"], true);
    // Emergency Medic includes an alternative, so the server cannot
    // supply a list of interchangeable mandatory leaves.
    assert_eq!(branch["prerequisite_branches"], json!([]));
    assert!(
        alternatives["body"]["children"][0]
            .get("has_prerequisites")
            .is_none()
    );

    let (status, graph_root) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key": "feats:prerequisite0003",
                "artifact_generation": generation,
                "read": {"kind": "graph_root"},
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{graph_root}");
    assert_eq!(
        graph_root["record"]["navigation"]["record_key"],
        "feats:prerequisite0003"
    );
    assert_eq!(&graph_root["artifact_generation"], generation);
    assert_eq!(
        graph_root["result"],
        json!({
            "kind": "graph_root",
            "workspace_header": {"has_progression": true},
            "prerequisites": overview["prerequisites"],
        })
    );

    let (status, reverse) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key": "feats:prerequisite0001",
                "artifact_generation": generation,
                "read": {"kind": "required_by", "offset": 0},
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reverse}");
    assert_eq!(reverse["result"]["kind"], "required_by");
    let dependent = &reverse["result"]["page"]["entries"][0];
    assert_eq!(dependent["title"], "Emergency Medic");
    assert_eq!(dependent["level"], 2);
    assert_eq!(dependent["has_prerequisite_dependents"], true);
    assert_eq!(dependent["witnesses"][0]["alternative"], true);
    assert_eq!(
        dependent["witnesses"][0]["path"],
        alternatives["body"]["children"][0]["path"]
    );
    assert!(dependent.get("condensable_match").is_none());
    assert!(dependent.get("option_count").is_none());
    let request = json!({
        "record_key":"feats:prerequisite0001","artifact_generation": generation,
        "include_build_choices":true,"include_option_counts":true,"list_page":true,
        "read":{"kind":"required_by","offset":0}
    });
    let (status, counted) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{counted}");
    let listed = &counted["result"]["page"]["entries"][0];
    assert_eq!(listed["title"], "Emergency Medic");
    assert_eq!(listed["option_count"], 1);

    // The same dependent has a different witness on the other alternative.
    let mut other = request.clone();
    other["record_key"] = json!("feats:prerequisite0002");
    let (status, alternate) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(other.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{alternate}");
    let from_steady_hands = &alternate["result"]["page"]["entries"][0];
    assert_eq!(from_steady_hands["title"], listed["title"]);
    assert_eq!(
        from_steady_hands["witnesses"][0]["path"],
        alternatives["body"]["children"][1]["path"]
    );
    assert_ne!(
        from_steady_hands["witnesses"][0]["path"],
        dependent["witnesses"][0]["path"]
    );
    other["read"]["offset"] = json!(72);
    let (status, end) = fixture
        .json(Method::POST, "/api/records/progression", Some(other))
        .await;
    assert_eq!(status, StatusCode::OK, "{end}");
    assert_eq!(end["result"]["page"]["entries"], json!([]));

    let mut graph = json!({
        "record_key": "feats:prerequisite0003", "artifact_generation": generation,
        "include_build_choices":true,"include_option_counts":true,
        "include_prerequisite_branches":true, "read":{"kind":"graph_root"}
    });
    let (status, root) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(graph.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{root}");
    let header = &root["result"]["workspace_header"];
    assert_eq!(header["has_progression"], true);
    assert_eq!(header["option_count"], listed["option_count"]);
    graph["visit_scope"] = json!("v1:{}");
    let (status, _) = fixture
        .json(Method::POST, "/api/records/progression", Some(graph))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for (field, value) in [
        ("include_build_choices", json!(false)),
        ("visit_scope", json!("v1:{}")),
        ("read", json!({"kind":"direct_options","offset":1})),
    ] {
        let mut rejected = request.clone();
        rejected[field] = value;
        let (status, response) = fixture
            .json(Method::POST, "/api/records/progression", Some(rejected))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {response}");
    }
    let mut stale = request.clone();
    stale["artifact_generation"] = json!("outdated");
    let (status, error) = fixture
        .json(Method::POST, "/api/records/progression", Some(stale))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "artifact_generation_changed");

    let (status, revisited) = fixture
        .json(Method::POST, "/api/records/progression", Some(request))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revisited, counted);
}

#[tokio::test]
async fn progression_directory_opt_out_preserves_the_familiar_requirement() {
    use atlas_record::progression::{ProgressionIndex, prepare};
    use atlas_search::test_support::record;
    let provider = record(
        "feats-srd",
        "Item",
        json!({
            "_id":"bcxIg7wi8ZAhvhOD","type":"feat","name":"Familiar",
            "system":{"category":"class","level":{"value":1}}
        }),
    );
    let mut dependent = record(
        "feats-srd",
        "Item",
        json!({
            "_id":"familiarfixture1","type":"feat","name":"Enhanced Familiar",
            "system":{"category":"class","level":{"value":2},"prerequisites":{"value":[{"value":"a familiar"}]}}
        }),
    );
    let mut index = ProgressionIndex::new().unwrap();
    for entry in [&provider, &dependent] {
        index.insert(&entry.record, &entry.source_path);
    }
    dependent.progression = prepare(
        &atlas_record::progression::RuleInputs::read(&dependent.record),
        &dependent.source_path,
        &index,
        &dependent.content,
    );
    let fixture =
        Fixture::with_reference_data(false, None, Some(true), 16, vec![provider, dependent]);
    let key = "feats-srd:familiarfixture1";
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":key})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    for kind in ["overview", "graph_root", "prerequisites"] {
        let mut expected = None;
        for omit in [None, Some(false), Some(true)] {
            let mut request = json!({"record_key":key,"artifact_generation":detail["artifact_generation"],"read":{"kind":kind}});
            if let Some(value) = omit {
                request["omit_companion_acquisition"] = json!(value);
            }
            let (status, mut view) = fixture
                .json(Method::POST, "/api/records/progression", Some(request))
                .await;
            assert_eq!(status, StatusCode::OK, "{view}");
            let directory = view
                .as_object_mut()
                .unwrap()
                .remove("companion_acquisition");
            if omit == Some(true) {
                assert!(directory.is_none());
            } else {
                assert_eq!(
                    directory.expect("default directory")[0]["providers"][0]["record"]["navigation"]
                        ["record_key"],
                    "feats-srd:bcxIg7wi8ZAhvhOD"
                );
            }
            assert_eq!(view["result"]["prerequisites"].as_array().unwrap().len(), 1);
            assert_eq!(expected.get_or_insert_with(|| view.clone()), &view);
        }
    }
}

#[tokio::test]
async fn progression_transport_checks_root_and_generation() {
    let fixture = Fixture::new();
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert!(detail.get("progression").is_none());
    let generation = &detail["artifact_generation"];
    let request = |key, generation, read| {
        json!({
            "record_key": key, "artifact_generation": generation, "read": read,
        })
    };

    let (status, view) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(request(ACTION, generation, json!({"kind":"overview"}))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["result"]["required_by"], json!({"entries":[]}));
    assert_eq!(view["result"]["prerequisites"], json!([]));
    assert_eq!(view["record"]["navigation"]["record_key"], ACTION);

    // Browsing choices changes only the decision that precedes an access pool.
    // Omission and explicit booleans all preserve unrelated ordinary reads.
    for choice in [json!(false), json!(true), Value::Null] {
        let mut body = request(ACTION, generation, json!({"kind":"overview"}));
        body["browse_selections"] = choice.clone();
        let (status, response) = fixture
            .json(Method::POST, "/api/records/progression", Some(body))
            .await;
        if choice.is_null() {
            assert_eq!(status, StatusCode::BAD_REQUEST, "{response}");
        } else {
            assert_eq!(status, StatusCode::OK, "{response}");
            assert_eq!(response, view);
        }
    }

    let (status, empty_graph_root) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(request(ACTION, generation, json!({"kind":"graph_root"}))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{empty_graph_root}");
    assert_eq!(
        empty_graph_root["result"],
        json!({
            "kind": "graph_root",
            "workspace_header": {"has_progression": false},
            "prerequisites": [],
        })
    );

    for (length, expected) in [(180, StatusCode::OK), (181, StatusCode::BAD_REQUEST)] {
        let (status, view) = fixture
            .json(
                Method::POST,
                "/api/progression/find",
                Some(json!({
                    "artifact_generation": generation,
                    "offset": 0,
                    "input": {"kind":"search", "text":"é".repeat(length)}
                })),
            )
            .await;
        assert_eq!(status, expected, "{view}");
    }

    let graph = |offset| json!({"kind":"graph", "direction":"outgoing", "offset":offset});
    let (status, view) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(request(ACTION, generation, graph(0))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(
        view["result"]["subject"],
        json!({"kind":"record", "record_key":ACTION})
    );

    let trained_medicine = r#"{"kind":"proficiency","minimum":"trained","subject":{"kind":"skill","name":"Medicine"}}"#;
    let (status, view) = fixture
        .json(
            Method::POST,
            "/api/progression/subject",
            Some(json!({
                "key": trained_medicine,
                "artifact_generation": generation,
                "read": {"kind":"connections", "direction":"outgoing", "offset":0}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(
        view["result"]["page"]["links"][0]["neighbor"]["label"],
        "Expert in Medicine"
    );
    assert!(
        view["result"]["page"]["links"][0]["route"]
            .get("outcome")
            .is_none()
    );

    for (offset, expected) in [(100, StatusCode::OK), (12, StatusCode::BAD_REQUEST)] {
        let (status, view) = fixture
            .json(
                Method::POST,
                "/api/progression/subject",
                Some(json!({
                    "key": trained_medicine,
                    "artifact_generation": generation,
                    "read": {"kind":"connections", "direction":"outgoing", "offset": offset}
                })),
            )
            .await;
        assert_eq!(status, expected, "{view}");
    }

    for (key, generation, read, expected) in [
        (
            ACTION,
            &json!("stale-generation"),
            json!({"kind":"overview"}),
            StatusCode::CONFLICT,
        ),
        (
            ACTION,
            &json!("stale-generation"),
            json!({"kind":"graph_root"}),
            StatusCode::CONFLICT,
        ),
        (
            ACTION,
            generation,
            json!({"kind":"graph_root","offset":0}),
            StatusCode::BAD_REQUEST,
        ),
        (
            ACTION,
            &json!("stale-generation"),
            graph(0),
            StatusCode::CONFLICT,
        ),
        (
            ACTION,
            generation,
            json!({"kind":"graph", "subject":{"kind":"record", "record_key":"feats:another000000001"},
                   "direction":"outgoing", "offset":0}),
            StatusCode::BAD_REQUEST,
        ),
        (ACTION, generation, graph(1), StatusCode::BAD_REQUEST),
        (
            ACTION,
            generation,
            json!({"kind":"pool", "pool":{"kind":"ancestry","trait_key":"elf"},"offset":0}),
            StatusCode::BAD_REQUEST,
        ),
        (
            ACTION,
            generation,
            json!({"kind":"required_by","offset":1}),
            StatusCode::BAD_REQUEST,
        ),
        (
            ACTION,
            generation,
            json!({"kind":"available_through","offset":12}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "feats:nonexistentxxxxx",
            generation,
            json!({"kind":"prerequisites"}),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/records/progression",
                Some(request(key, generation, read)),
            )
            .await;
        assert_eq!(status, expected, "{body}");
    }
}

#[tokio::test]
async fn progression_grouped_reads_check_selection_policy_and_generation() {
    let ancestry = atlas_search::test_support::record(
        "ancestries",
        "Item",
        json!({"_id":"dwarfexample0001","type":"ancestry","name":"Dwarf",
            "system":{"traits":{"value":["dwarf"]}}}),
    );
    let key = ancestry.record.key().to_string();
    let fixture = Fixture::with_reference_data(false, None, Some(true), 16, vec![ancestry]);
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key": key})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let generation = &detail["artifact_generation"];
    let read = |list_page, selection, offset, generation| {
        fixture.json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key":key,
                "artifact_generation":generation,
                "list_page":list_page,
                "read":{"kind":"feat_groups","pool":{"kind":"ancestry"},
                    "selection":selection,"offset":offset},
            })),
        )
    };

    for (list_page, offset, expected) in [
        (false, 12, StatusCode::OK),
        (true, 12, StatusCode::BAD_REQUEST),
        (true, 72, StatusCode::OK),
    ] {
        let (status, view) = read(list_page, json!({"kind":"any"}), offset, generation).await;
        assert_eq!(status, expected, "{view}");
        if status == StatusCode::OK {
            assert_eq!(
                view["result"],
                json!({
                    "kind": "feat_groups",
                    "pool": {"kind": "ancestry"},
                    "selection": {"kind": "any"},
                    "offset": offset,
                    "page": {"groups": []}
                })
            );
        }
    }
    let (status, view) = read(true, json!({"kind":"unlisted"}), 0, generation).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["result"]["selection"], json!({"kind":"unlisted"}));
    let (status, view) = read(true, json!({"kind":"any","level":1}), 0, generation).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{view}");
    let stale = json!("stale-generation");
    let (status, view) = read(true, json!({"kind":"level","level":1}), 0, &stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{view}");
}

#[tokio::test]
async fn progression_composite_access_uses_the_same_first_pages_as_focused_reads() {
    let fixture = Fixture::new();
    let (_, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key": ACTION})),
        )
        .await;
    let read = |read| {
        fixture.json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key":ACTION,
                "artifact_generation": detail["artifact_generation"],
                "read": read,
            })),
        )
    };
    let (status, composite) = read(json!({"kind":"available_through"})).await;
    assert_eq!(status, StatusCode::OK, "{composite}");
    for section in ["access_providers", "ancestry_routes"] {
        let (status, focused) = read(json!({"kind":section,"offset":0})).await;
        assert_eq!(status, StatusCode::OK, "{focused}");
        assert_eq!(focused["result"]["kind"], section);
        assert_eq!(composite["result"][section], focused["result"]["page"]);
    }
}

#[tokio::test]
async fn similar_page_transport_carries_exact_seed_and_body_free_summary() {
    let fixture = Fixture::new();
    let(status,body)=fixture.json(Method::POST,"/api/search/page",Some(json!({"criteria":{"kind":"similar_records","seed_record_key":ACTION,"filter":null},"page":{"number":2,"size":1}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["mode"]["kind"], "similar_records");
    assert_eq!(body["mode"]["seed"]["record_key"], ACTION);
    assert!(body["mode"]["seed"].get("presentation").is_none());
    assert!(body["mode"].get("source").is_none());
    assert_eq!(body["page"]["number"], 2);
}

#[tokio::test]
async fn list_note_routes_take_identity_from_path_and_preserve_explicit_clear() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let path = format!("/api/lists/{research_key}/items/{ACTION}/note");
    let (status, body) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note"], "fixture note");
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"note":{"expected":"fixture note","value":"Purpose"}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list_key"], research_key);
    assert_eq!(body["record_key"], ACTION);
    assert_eq!(body["note"], "Purpose");
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"note":{"expected":"fixture note","value":"Stale"}})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "saved_edit_conflict");
    assert_eq!(body["details"]["fields"], json!(["note"]));
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"note":{"expected":"Purpose","value":null}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["note"].is_null());
    let (_, body) = fixture.json(Method::GET, &path, None).await;
    assert!(body["note"].is_null());
    let (status, _) = fixture
        .json(
            Method::DELETE,
            &format!("/api/lists/{research_key}/items"),
            Some(json!({"record_ref":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for (method, request) in [
        (Method::GET, None),
        (
            Method::PATCH,
            Some(json!({"note":{"expected":null,"value":"Removed"}})),
        ),
    ] {
        let (status, body) = fixture.json(method, &path, request).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["code"], "saved_list_item_not_found");
    }
}

#[tokio::test]
async fn saved_edit_routes_reject_blind_and_malformed_updates_without_a_compatibility_header() {
    let fixture = Fixture::new();
    let (ambush_key, _) = fixture.seed_ambush();
    let research_key = fixture.seed_research();
    let before = fixture.service.encounter(&ambush_key).unwrap();
    for (path, request) in [
        (
            format!("/api/lists/{research_key}"),
            json!({"name":"Overwrite","slug":"research","tags":[]}),
        ),
        (
            format!("/api/encounters/{ambush_key}"),
            json!({"name":"Overwrite","slug":"ambush"}),
        ),
        (
            format!("/api/encounters/{ambush_key}"),
            json!({"status":{"expected":"draft","value":"running"}, "note":{"expected":null,"value":"Should not be written"}}),
        ),
        (
            format!("/api/lists/{research_key}/items/{ACTION}/note"),
            json!({"note":null}),
        ),
        (
            format!("/api/lists/{research_key}/items/{ACTION}/note"),
            json!({"note":["fixture note",null]}),
        ),
        (
            format!("/api/lists/{research_key}/items/{ACTION}/note"),
            json!([{"expected":"fixture note","value":null}]),
        ),
    ] {
        let (status, body) = fixture.json(Method::PATCH, &path, Some(request)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
        assert_eq!(body["code"], "invalid_request");
    }
    let after = fixture.service.encounter(&ambush_key).unwrap();
    assert_eq!(before.revision, after.revision);
    assert_eq!(before.note, after.note);
}

#[tokio::test]
async fn routes_reject_retired_body_targets_before_writing() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let research_key = fixture.seed_research();
    let list = format!("/api/lists/{research_key}");
    let encounter = format!("/api/encounters/{ambush_key}");
    let participant = format!("{encounter}/participants/{kyra_key}");
    let detail = fixture.service.encounter(&ambush_key).unwrap();

    for (method, path, key, matching, valid) in [
        (
            Method::PATCH,
            list.clone(),
            "list_key",
            &research_key,
            json!({"name":{"expected":"Research","value":"Changed"}}),
        ),
        (
            Method::PATCH,
            format!("{list}/items/{ACTION}/note"),
            "list_ref",
            &research_key,
            json!({"note":{"expected":"fixture note","value":null}}),
        ),
        (
            Method::PATCH,
            encounter,
            "encounter_key",
            &ambush_key,
            json!({"name":{"expected":"Ambush","value":"Changed"}}),
        ),
        (
            Method::PATCH,
            participant,
            "participant_key",
            &kyra_key,
            participant_edit(&detail.participants[0], "Changed"),
        ),
    ] {
        for value in [matching.as_str(), "different-target"] {
            let mut request = valid.clone();
            request[key] = json!(value);
            let (status, body) = fixture.json(method.clone(), &path, Some(request)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
            assert_eq!(body["code"], "invalid_request");
        }
    }

    let path = format!("{list}/items/{ACTION}/note");
    for value in [ACTION, SECOND_ACTION] {
        let request = json!({"record_key":value,"note":{"expected":"fixture note","value":null}});
        let (status, body) = fixture.json(Method::PATCH, &path, Some(request)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    let (_, list) = fixture.json(Method::GET, &list, None).await;
    assert_eq!(list["list"]["name"], "Research");
    let (_, note) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(note["note"], "fixture note");
    assert_eq!(fixture.service.encounter(&ambush_key).unwrap(), detail);
}

#[tokio::test]
async fn list_settings_patches_merge_disjoint_fields_and_reject_stale_batches() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let path = format!("/api/lists/{research_key}");
    for patch in [
        json!({"name":{"expected":"Research","value":"New name"}}),
        json!({"description":{"expected":null,"value":"New description"}}),
    ] {
        let (status, body) = fixture.json(Method::PATCH, &path, Some(patch)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({

                "name":{"expected":"Research","value":"Stale name"},
                "description":{"expected":"New description","value":null}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["details"]["fields"], json!(["name"]));
    let (status, body) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list"]["name"], "New name");
    assert_eq!(body["list"]["description"], "New description");
}

#[tokio::test]
async fn similarity_inventory_route_preserves_typed_seed_profile_and_generation() {
    let fixture = Fixture::new();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    let seed = json!({"kind":"record","record_key":ACTION});
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/search/similarity/parts",
            Some(json!({"seed":seed,"search_profile":"bge-base","expected_artifact_generation":generation})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["search_profile"], "bge-base");
    assert_eq!(body["seed"], seed);
    assert_eq!(body["artifact_generation"], generation);
    assert_eq!(body["supports_corresponding_parts"], true);
    let (status, body)=fixture.json(Method::POST,"/api/search/similarity/parts",Some(json!({"seed":{"kind":"record","record_key":ACTION},"search_profile":"embeddinggemma","expected_artifact_generation":generation}))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "vector_readiness_required");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/search/similarity/parts",
            Some(json!({"seed":seed,"expected_artifact_generation":"previous-generation"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "artifact_generation_changed");
}

#[tokio::test]
async fn similarity_inventory_route_rejects_invalid_seeds() {
    let fixture = Fixture::new();
    for seed in [
        json!({"kind":"record","record_key":ACTION,"text":"invented selection"}),
        json!({"kind":"trait","trait_key":"trait:fire"}),
    ] {
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/search/similarity/parts",
                Some(json!({"seed":seed})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn content_roll_reference_roll_transport_checks_the_request_shape() {
    let fixture = Fixture::new();
    let (status, detail) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let offer = detail["presentation"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|field| field["body"]["controls"].as_array())
        .flatten()
        .find_map(|control| {
            control["control"]
                .get("roll")
                .filter(|roll| !roll.is_null())
        })
        .unwrap();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/content",
            Some(json!({"offer": offer})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["components"].is_array());
    let mut tampered = offer.clone();
    tampered["authored_formula"] = json!("100d100");
    let mut stale = offer.clone();
    stale["source_fingerprint"] = json!("old");
    for rejected in [
        offer.clone(),
        json!({"offer": tampered}),
        json!({"offer": stale}),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/rolls/content", Some(rejected))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn embedded_reading_accepts_a_root_address_and_rejects_read_options_on_it() {
    let fixture = Fixture::new();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    let mut request = json!({
        "parent": {"record_key": ACTOR},
        "artifact_generation": generation,
        "selection": {"kind": "actor_content"},
    });
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/records/embedded-reading",
            Some(request.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["parent"]["record_key"], ACTOR);
    assert_eq!(body["parent"]["embedded_path"], json!([]));
    request["parent"]["field"] = json!("/system/details/publicNotes");
    let (status, body) = fixture
        .json(Method::POST, "/api/records/embedded-reading", Some(request))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

async fn response_json(response: Response) -> (StatusCode, Value) {
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn source_free_saved_state_works_without_reference_readiness() {
    let fixture = Fixture::without_reference();
    let workspace = atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute_batch(
            "UPDATE principals SET id = 7 WHERE principal_key = 'local';
         INSERT INTO principals VALUES (1, 'other', 'Other');
         INSERT INTO saved_lists(owner_id,list_key,slug,name,created_at,updated_at)
         VALUES (1,'foreign-list','offline','Other list','now','now');
         INSERT INTO encounters(owner_id,encounter_key,slug,name,archived,created_at,updated_at)
         VALUES (1,'foreign-encounter','offline','Other encounter',0,'now','now');",
        )
        .unwrap();
    write.commit().unwrap();
    assert_ne!(
        fixture.service.readiness().status,
        atlas_app_model::AppReadinessStatus::Ready
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"slug":"offline","name":"Offline"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list"]["slug"], "offline");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/encounters",
            Some(json!({"name":"Offline"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["encounter"]["slug"], "offline");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/parties",
            Some(json!({"name":"Offline party","members":[]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let read = workspace
        .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let owners: (i64, i64, i64) = read
        .connection()
        .query_row(
            "SELECT (SELECT owner_id FROM saved_lists WHERE name='Offline'),
                (SELECT owner_id FROM encounters WHERE name='Offline'),
                (SELECT owner_id FROM parties WHERE name='Offline party')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(owners, (7, 7, 7));
    let(status,body)=fixture.json(Method::POST,"/api/search/page",Some(json!({"criteria":{"kind":"list_records","filter":null},"page":{"number":1,"size":10}}))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "index_unavailable");
}

#[tokio::test]
async fn missing_local_principal_blocks_saved_access_but_not_reference_reads() {
    let fixture = Fixture::new();
    let workspace = atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute(
            "UPDATE principals SET principal_key = 'other' WHERE principal_key = 'local'",
            [],
        )
        .unwrap();
    write.commit().unwrap();

    let (status, body) = fixture.json(Method::GET, "/api/lists", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body["code"], "internal_error");
    let (status, body) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = fixture.json(
        Method::POST,
        "/api/search/page",
        Some(json!({"criteria":{"kind":"list_records","filter":null},"page":{"number":1,"size":10}})),
    ).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn saved_list_vocabulary_respects_ownership() {
    let fixture = Fixture::new();
    fixture.seed_research();
    let workspace = atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute_batch(
            "INSERT INTO principals VALUES (7, 'other', 'Other');
         INSERT INTO saved_lists(owner_id,list_key,slug,name,created_at,updated_at)
         VALUES (7,'foreign-list','research','Other research','now','now');",
        )
        .unwrap();
    write.commit().unwrap();

    for (list_ref, expected_status) in [
        ("research", StatusCode::OK),
        ("foreign-list", StatusCode::NOT_FOUND),
    ] {
        let (status, body) = fixture
            .json(
                Method::POST,
                "/api/filters/values",
                Some(
                    json!({"kind":"vocabulary","scope":{"kind":"saved_list","list_ref":list_ref},
                        "field_id":"traits","text":"fire","limit":20}),
                ),
            )
            .await;
        assert_eq!(status, expected_status, "{body}");
    }
}

#[tokio::test]
async fn discovery_rejects_record_text_before_model_work_and_keeps_value_name_search() {
    let fixture = Fixture::new();
    for search_content in ["core", "all"] {
        let context =
            json!({"kind":"filtered","filter":null,"text":"fire","search_content":search_content});
        let request = json!({"kind":"contextual","context":context,"field_id":"source.pack.id","clause_id":null,"text":null,"offset":0,"limit":10,"only_matching":true});
        let (status, body) = fixture
            .json(Method::POST, "/api/filters/values", Some(request.clone()))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["outcome"],
            json!({"status":"unavailable","reason":"text_context"})
        );
        let(status,body)=fixture.json(Method::POST,"/api/filters/counts",Some(json!({"context":context,"field_id":"source.pack.id","clause_id":null,"values":["actions"]}))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["counts"],
            json!({"status":"unavailable","reason":"text_context"})
        );
        let mut invalid = request;
        invalid["limit"] = json!(0);
        let (status, _) = fixture
            .json(Method::POST, "/api/filters/values", Some(invalid))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let context = json!({"kind":"filtered","filter":null,"text":"  "});
    let(status,body)=fixture.json(Method::POST,"/api/filters/values",Some(json!({"kind":"contextual","context":context,"field_id":"source.pack.id","clause_id":null,"text":"actions","offset":0,"limit":10,"only_matching":true}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"]["status"], "available");
    assert_eq!(body["outcome"]["value"]["exhaustive"], true);
    assert!(
        !body["outcome"]["value"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn journal_link_is_typed_on_whole_records_and_omitted_for_field_reads() {
    use atlas_search::test_support::record;
    let journal = record(
        "journals",
        "JournalEntry",
        json!({
            "_id":"45SK8rdbbxvEHfMn","name":"Ancestries","pages":[{
                "_id":"ancestrypage0001","name":"Elf","type":"text",
                "text":{"format":1,"content":"<p>Elf rules</p>"}
            }]
        }),
    );
    let ancestry = record(
        "ancestries",
        "Item",
        json!({
            "_id":"ancestryitem0001","type":"ancestry","name":"Elf",
            "system":{"description":{"value":"<p><em>@UUID[Compendium.pf2e.journals.JournalEntry.45SK8rdbbxvEHfMn.JournalEntryPage.ancestrypage0001]{Elf}</em></p>"}}
        }),
    );
    let fixture = Fixture::with_reference_data(false, None, None, 16, vec![journal, ancestry]);
    let read = |fields| {
        fixture.json(
            Method::POST,
            "/api/records/detail",
            Some(json!({
                "record_key":"ancestries:ancestryitem0001", "fields":fields
            })),
        )
    };
    let (status, whole) = read(json!([])).await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    let link = &whole["presentation"]["journal_link"];
    assert_eq!(link["kind"], "ancestry");
    assert_eq!(link["label"], "Elf");
    assert_eq!(link["source"]["field"], "/system/description/value");
    assert_eq!(link["ordinal"], 0);
    assert_eq!(
        link["navigation"]["record_key"],
        "journals:45SK8rdbbxvEHfMn"
    );
    assert_eq!(
        link["navigation"]["embedded_path"],
        json!([{"collection":"/pages","identity":{"Stable":"ancestrypage0001"}}])
    );
    let (status, focused) = read(json!(["/system/description/value"])).await;
    assert_eq!(status, StatusCode::OK, "{focused}");
    assert!(focused["presentation"].get("journal_link").is_none());
}

#[tokio::test]
async fn journal_detail_embeds_the_sole_page_with_its_original_address() {
    let fixture = Fixture::with_remaster(true);
    let key = "journals:editionjournal01";
    let (status, root) = fixture
        .json(Method::GET, &format!("/api/records/{key}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{root}");
    assert_eq!(root["selected"]["embedded_path"], json!([]));
    let journal = &root["presentation"]["body"]["value"];
    let entry = &journal["pages"]["value"][0];
    assert_eq!(entry.get("parent_index"), Some(&Value::Null));
    assert_eq!(entry["is_heading_only"], false);
    let page_path = &entry["link"]["navigation"]["embedded_path"];
    assert_eq!(page_path[0]["identity"]["Stable"], "editionpage00001");
    let (status, page) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key": key, "embedded_path": page_path})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let fields = &journal["inline_page"]["content"];
    assert_eq!(fields, &page["presentation"]["content"]);
    assert_eq!(fields[0]["locator"]["embedded_path"], *page_path);
    assert_eq!(fields[0]["locator"]["field"], "/text/content");
}

#[tokio::test]
async fn compact_remaster_context_crosses_record_and_related_http_with_exact_journal_navigation() {
    let fixture = Fixture::with_remaster(true);
    let (status, body) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail: atlas_app_model::RecordDetailView = serde_json::from_value(body.clone()).unwrap();
    let relationship = &body["remaster_relationships"]["content"]["relationships"][0];
    assert_eq!(relationship["label"], "Replaced by");
    assert_eq!(
        relationship["parts"][0]["navigation"]["record_key"],
        SECOND_ACTION
    );
    assert!(
        body["remaster_relationships"]["content"]
            .get("declarations")
            .is_none()
    );
    let navigation = &relationship["explanation_links"][0]["navigation"];
    assert_eq!(navigation["record_key"], "journals:editionjournal01");
    assert_eq!(navigation["field"], "/text/content");
    assert_eq!(
        navigation["embedded_path"][0]["identity"]["Stable"],
        "editionpage00001"
    );
    let (status,related)=fixture.json(Method::POST,"/api/related",Some(json!({"selection":detail.selected,"artifact_generation":detail.artifact_generation}))).await;
    assert_eq!(status, StatusCode::OK, "{related}");
    let decoded: atlas_app_model::RelatedRecordsView = serde_json::from_value(related).unwrap();
    assert!(detail.has_remaster_versions);
    assert_eq!(decoded.selection, detail.selected);
    let (status,journal)=fixture.json(Method::POST,"/api/records/detail",Some(json!({"record_key":navigation["record_key"],"embedded_path":navigation["embedded_path"],"fields":[navigation["field"]]}))).await;
    assert_eq!(status, StatusCode::OK, "{journal}");
}

#[tokio::test]
async fn publication_edition_crosses_real_http_for_known_and_unknown_sources() {
    let fixture = Fixture::new();
    for (key, expected) in [
        (ACTION, Some("legacy")),
        (SECOND_ACTION, Some("remaster")),
        (ACTOR, None),
    ] {
        let (status, body) = fixture
            .json(Method::GET, &format!("/api/records/{key}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        for identity in [&body["record"], &body["presentation"]["identity"]] {
            assert_eq!(identity.get("edition").and_then(Value::as_str), expected);
            if expected.is_none() {
                assert!(identity.get("edition").is_none());
            }
        }
        let _: atlas_app_model::RecordDetailView = serde_json::from_value(body).unwrap();
    }
    let paired = Fixture::with_remaster(true);
    let (status, body) = paired
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["remaster_relationships"]["kind"], "content");
    assert_eq!(
        body["remaster_relationships"]["content"]["relationships"][0]["parts"][0]["navigation"]["record_key"],
        SECOND_ACTION
    );
    assert_eq!(
        body["remaster_relationships"]["content"]["relationships"][0]["explanation_links"][0]["navigation"]
            ["record_key"],
        "journals:editionjournal01"
    );
}

#[tokio::test]
async fn unreadable_counterpart_evidence_does_not_prevent_reading_the_record() {
    let fixture = Fixture::with_remaster(true);
    fixture.corrupt_remaster_evidence();
    let (status, body) = fixture
        .json(Method::GET, &format!("/api/records/{ACTION}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["title"], "Test Action 1");
    assert_eq!(body["presentation"]["identity"]["edition"], "legacy");
    assert_eq!(body["remaster_relationships"]["kind"], "error");
    let _: atlas_app_model::RecordDetailView = serde_json::from_value(body).unwrap();
}

#[tokio::test]
async fn encounter_embedded_reading_checks_the_participant_and_revision() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let path = format!("/api/encounters/{ambush_key}");
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/record"),
            Some(json!({"request_id":"reader-npc","record_ref":ACTOR,"quantity":1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail = fixture.service.encounter(&ambush_key).unwrap();
    let creature = detail
        .participants
        .iter()
        .find(|participant| participant.record_key.as_deref() == Some(ACTOR))
        .unwrap();
    let reading = json!({
        "expected_encounter_revision": detail.revision,
        "reading": {
            "parent": {"record_key": ACTOR},
            "artifact_generation": detail.artifact_generation,
            "selection": {"kind":"actor_content"},
        }
    });
    let participant_path = format!("{path}/participants/{}", creature.participant_key);
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{participant_path}/embedded-reading"),
            Some(reading.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let batch: atlas_app_model::EmbeddedReadingBatchView = serde_json::from_value(body).unwrap();
    assert_eq!(batch.parent.record_key, ACTOR);
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/{kyra_key}/embedded-reading"),
            Some(reading.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let mut stale = reading;
    stale["expected_encounter_revision"] = json!(detail.revision - 1);
    let (status, body) = fixture
        .json(
            Method::POST,
            &format!("{participant_path}/embedded-reading"),
            Some(stale),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "encounter_turn_conflict");
}

#[tokio::test]
async fn encounter_default_spell_rank_follows_level_in_references_rolls_and_casts() {
    let caster = "actors:rankcaster000001";
    let owner = json!({"collection":"/items","identity":{"Stable":"rankspell0000001"}});
    let fixture = Fixture::with_reference_data(
        false,
        None,
        None,
        16,
        vec![atlas_search::test_support::record(
            "actors",
            "Actor",
            json!({
                "_id":"rankcaster000001","type":"npc","name":"Rank caster",
                "system":{"details":{"level":{"value":8}},"attributes":{"adjustment":null,"hp":{"max":80}}},
                "items":[
                    {"_id":"rankentry0000001","type":"spellcastingEntry","name":"Innate spells",
                     "system":{"prepared":{"value":"innate"},"spelldc":{"value":18,"dc":26}}},
                    {"_id":"rankspell0000001","type":"spell","name":"Test lance",
                     "system":{"level":{"value":1},"traits":{"value":["cantrip","attack"]},"location":{"value":"rankentry0000001"},
                         "damage":{"main":{"formula":"2d4","type":"spirit"}},
                         "heightening":{"type":"interval","interval":1,"damage":{"main":"1d4"}},
                         "description":{"value":"<p>@Damage[(@item.rank)d4[spirit]] and [[/r 1d4 #Literal]].</p>"}}
                    },
                    {"_id":"rankbroken000001","type":"spell","name":"Unsupported preview",
                     "system":{"level":{"value":1},"traits":{"value":[]},"location":{"value":"rankentry0000001"},
                         "heightening":{"type":"fixed","levels":{"2":{"description":{"value":"Changed text"}}}},
                         "description":{"value":"<p>[[/r 1d4 #Literal]].</p>"}}
                    }
                ]
            }),
        )],
    );
    let (ambush_key, _) = fixture.seed_ambush();
    let path = format!("/api/encounters/{ambush_key}");
    let (_, added) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/record"),
            Some(json!({"request_id":"rank-caster","record_ref":caster,"quantity":2})),
        )
        .await;
    let current = || fixture.service.encounter(&ambush_key).unwrap();
    let before = current();
    let mut copies = before
        .participants
        .iter()
        .filter(|p| p.record_key.as_deref() == Some(caster));
    let participant = copies
        .next()
        .unwrap_or_else(|| panic!("missing caster: {added}"));
    let second = copies.next().unwrap();
    let subject = format!("{path}/participants/{}", participant.participant_key);
    let reference = format!("{subject}/reference");
    let selection = |id: &Value, rank: Option<u8>| {
        let snapshot = current();
        let mut selection = json!({"address":{"record_key":caster,"embedded_path":[id]}});
        if let Some(rank) = rank {
            selection["spell_rank"] = json!(rank);
        }
        json!({"expected_encounter_revision":snapshot.revision,"artifact_generation":snapshot.artifact_generation,"selection":selection})
    };
    let active_roll = |fields: &Value, kind| -> Value {
        fields
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|field| field["body"]["controls"].as_array().into_iter().flatten())
            .map(|entry| &entry["control"])
            .find(|control| control["kind"] == kind)
            .unwrap()["roll"]
            .clone()
    };

    let (status, normal) = fixture
        .json(Method::POST, &reference, Some(selection(&owner, None)))
        .await;
    assert_eq!(status, StatusCode::OK, "{normal}");
    assert_eq!(normal["selected"]["spell_rank"], 4);
    let stale = active_roll(&normal["presentation"]["content"], "command");
    assert_eq!(stale["spell_rank"], 4);
    assert_eq!(
        stale["encounter"]["participant_revision"],
        participant.revision
    );
    let (status, body) = fixture
        .json(
            Method::PATCH,
            &subject,
            Some(json!({"expected_revision":participant.revision,"participant_variant":"elite"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, elite) = fixture
        .json(Method::POST, &reference, Some(selection(&owner, None)))
        .await;
    assert_eq!(status, StatusCode::OK, "{elite}");
    assert_eq!(elite["selected"]["spell_rank"], 5);
    let spell = &elite["presentation"]["body"]["value"];
    assert_eq!(spell["runtime_attack"]["state"], "value");
    assert_eq!(spell["runtime_attack"]["value"], 20);
    assert_eq!(spell["runtime_difficulty_class"]["state"], "value");
    assert_eq!(spell["runtime_difficulty_class"]["value"], 28);
    let (status, explicit) = fixture
        .json(Method::POST, &reference, Some(selection(&owner, Some(4))))
        .await;
    assert_eq!(status, StatusCode::OK, "{explicit}");
    assert_eq!(explicit["selected"]["spell_rank"], 4);
    let (_, unchanged) = fixture
        .json(
            Method::POST,
            &format!("{path}/participants/{}/reference", second.participant_key),
            Some(selection(&owner, None)),
        )
        .await;
    assert_eq!(unchanged["selected"]["spell_rank"], 4);

    let unsupported_owner = json!({"collection":"/items","identity":{"Stable":"rankbroken000001"}});
    let (status, unsupported) = fixture
        .json(
            Method::POST,
            &reference,
            Some(selection(&unsupported_owner, Some(2))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unsupported}");
    assert_eq!(
        unsupported["presentation"]["body"]["value"]["rank"]["state"],
        "missing"
    );
    assert_eq!(
        unsupported["presentation"]["body"]["value"]["base_rank"]["value"],
        1
    );
    assert!(active_roll(&unsupported["presentation"]["content"], "command").is_null());

    let snapshot = current();
    let request = json!({
        "expected_encounter_revision":snapshot.revision,
        "reading":{"parent":{"record_key":caster},"artifact_generation":snapshot.artifact_generation,
            "selection":{"kind":"activity","address":{"record_key":caster,"owner":owner}}}
    });
    let (status, batch) = fixture
        .json(
            Method::POST,
            &format!("{subject}/embedded-reading"),
            Some(request),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    assert!(
        batch["entries"][0]["navigation"]
            .get("spell_rank")
            .is_none()
    );
    let offer = active_roll(&batch["entries"][0]["content"], "damage");
    assert_eq!(offer["spell_rank"], 5);
    assert_eq!(
        offer,
        active_roll(&elite["presentation"]["content"], "damage")
    );
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/content",
            Some(json!({"offer":offer})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["components"][0]["outcome"]["formula"], "5d4+2");
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/rolls/content",
            Some(json!({"offer":stale})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let current_caster = snapshot
        .participants
        .iter()
        .find(|p| p.participant_key == participant.participant_key)
        .unwrap();
    let casting = current_caster.spellcasting.as_ref().unwrap();
    let mut cast_selection = casting
        .spells
        .iter()
        .find(|spell| spell.title == "Test lance")
        .unwrap()
        .navigation
        .clone();
    for (rank, expected) in [
        (
            explicit["selected"]["spell_rank"].as_u64().unwrap(),
            StatusCode::BAD_REQUEST,
        ),
        (
            elite["selected"]["spell_rank"].as_u64().unwrap(),
            StatusCode::OK,
        ),
    ] {
        cast_selection.spell_rank = Some(rank as u8);
        let (status, body) = fixture.json(Method::POST, &format!("{subject}/spells"),
            Some(json!({"expected_revision":current_caster.revision,"action":{"kind":"cast","selection":cast_selection}}))).await;
        assert_eq!(status, expected, "{body}");
        if expected == StatusCode::BAD_REQUEST {
            assert_eq!(body["message"], "No tracked resource for this rank");
        }
    }
}
