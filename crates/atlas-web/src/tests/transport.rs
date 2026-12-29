use super::*;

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
        response.headers()[crate::compatibility::HEADER],
        crate::compatibility::CONTRACT
    );
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["api_contract"],
        crate::compatibility::CONTRACT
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
                    .header(crate::compatibility::HEADER, "old-frontend")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(
            response.headers()[crate::compatibility::HEADER],
            crate::compatibility::CONTRACT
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
                .header(crate::compatibility::HEADER, crate::compatibility::CONTRACT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.headers()[crate::compatibility::HEADER],
        crate::compatibility::CONTRACT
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
        let response = crate::error::WebError(error.clone()).into_response();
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
    for request in [
        Request::post("/api/records/detail")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"record_key":"actions:aaaaaaaaaaaaaaaa"}"#))
            .unwrap(),
        Request::get("/api/readiness").body(Body::empty()).unwrap(),
    ] {
        let path = request.uri().to_string();
        let response = router_with_state(fixture.state(0))
            .oneshot(request)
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
async fn malformed_url_parameters_return_app_errors() {
    let fixture = Fixture::without_reference();
    for (method, path) in [
        (
            Method::PATCH,
            "/api/encounters/example/participants/example/conditions/9223372036854775808",
        ),
        (Method::GET, "/api/lists?include_archived=maybe"),
        (Method::GET, "/api/lists/%FF/header"),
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

    let (_, list) = fixture
        .json(Method::POST, &format!("{list}/filter"), Some(json!({})))
        .await;
    assert_eq!(list["list"]["name"], "Research");
    let (_, note) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(note["note"], "fixture note");
    assert_eq!(fixture.service.encounter(&ambush_key).unwrap(), detail);
}
