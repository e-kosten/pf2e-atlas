use super::*;

#[tokio::test]
async fn generated_list_urls_use_the_owned_allocator_and_keep_explicit_urls_strict() {
    let fixture = Fixture::without_reference();
    atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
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
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/lists", Some(request))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
    }
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"name":"New","slug":"session-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "saved_list_already_exists");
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
    let key = body["list"]["list_key"].as_str().unwrap();
    let (status, header) = fixture
        .json(Method::GET, &format!("/api/lists/{key}/header"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{header}");
    assert_eq!(header["tags"], json!([]));
    assert_eq!(header["description"], "Session prep");
    let path = format!("/api/lists/{research_key}");
    let (status, body) = fixture
        .json(Method::POST, &format!("{path}/filter"), Some(json!({})))
        .await;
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
    let (status, body) = fixture
        .json(Method::POST, "/api/lists/missing/filter", Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "saved_list_not_found");
}

#[tokio::test]
async fn archived_lists_are_opt_in_and_keep_their_owned_detail() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
    let path = format!("/api/lists/{research_key}");
    let (_, original) = fixture
        .json(Method::POST, &format!("{path}/filter"), Some(json!({})))
        .await;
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
    let (status, detail) = fixture
        .json(Method::POST, "/api/lists/research/filter", Some(json!({})))
        .await;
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
    for (placement, expected) in [
        ("after", [SECOND_ACTION, ACTION]),
        ("before", [ACTION, SECOND_ACTION]),
    ] {
        let mut reorder = request.clone();
        reorder["placement"] = json!(placement);
        let (status, body) = fixture.json(Method::POST, &path, Some(reorder)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["list_key"], research_key);
        assert_eq!(body["record_key"], ACTION);
        assert_eq!(body["outcome"], "reordered");
        let (status, detail) =
            read_resource(&fixture, "list", &format!("/api/lists/{research_key}")).await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        let keys = detail["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["record_key"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(keys, expected, "{placement}");
    }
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

async fn read_resource(fixture: &Fixture, domain: &str, path: &str) -> (StatusCode, Value) {
    if domain == "list" {
        fixture
            .json(Method::POST, &format!("{path}/filter"), Some(json!({})))
            .await
    } else {
        fixture.json(Method::GET, path, None).await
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
        let (ok, original) = read_resource(&fixture, domain, &path).await;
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
        let (_, saved) = read_resource(&fixture, domain, &path).await;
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
        let (ok, read) = read_resource(&fixture, domain, &by_slug).await;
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
        let (ok, still_present) = read_resource(&fixture, domain, &by_slug).await;
        assert_eq!(ok, StatusCode::OK);
        assert_eq!(still_present[domain][key_name], replacement_key);
    }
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
    assert_eq!(body.get("note"), Some(&Value::Null));
    let (status, body) = fixture.json(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.get("note"), Some(&Value::Null));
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
    let (status, list) =
        read_resource(&fixture, "list", &format!("/api/lists/{research_key}")).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["list"]["name"], "Research");
    assert_eq!(list["items"][0]["note"], "fixture note");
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
    let (status, body) = fixture
        .json(Method::POST, &format!("{path}/filter"), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["list"]["name"], "New name");
    assert_eq!(body["list"]["description"], "New description");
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
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["record_key"], ACTION);
    let (status, body) = fixture.json(
        Method::POST,
        "/api/search/page",
        Some(json!({"criteria":{"kind":"list_records","filter":null},"page":{"number":1,"size":10}})),
    ).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["record"]["record_key"] == ACTION)
    );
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
        if expected_status == StatusCode::OK {
            assert_eq!(body["values"]["options"][0]["value"], "fire");
        } else {
            assert_eq!(body["code"], "saved_list_not_found");
        }
    }
}

#[tokio::test]
async fn list_creation_preserves_the_committed_key_on_attachment_failure() {
    let fixture = Fixture::new();
    for invalid in [
        json!({"name":"Trip","items":[]}),
        json!({"name":"Trip","first_item":{"record_ref":ACTION,"unknown":true}}),
    ] {
        let (status, _) = fixture
            .json(Method::POST, "/api/lists", Some(invalid))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"name":"Trip","first_item":{"record_ref":"actions:missing000000000"}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["attachment"]["outcome"], "failed");
    let key = body["list"]["list_key"].as_str().unwrap();
    let path = format!("/api/lists/{key}/items");
    let item = json!({"record_ref":ACTION,"note":"Prep"});
    for outcome in ["added", "already_present"] {
        let (ok, receipt) = fixture.json(Method::POST, &path, Some(item.clone())).await;
        assert_eq!(ok, StatusCode::OK, "{receipt}");
        assert_eq!(receipt["list_key"], key);
        assert_eq!(receipt["outcome"], outcome);
    }
    let (status, view) = fixture
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"name":"Next trip","first_item":item})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["attachment"]["outcome"], "added");
    assert!(view["list"].get("item_count").is_none());
    let next = view["list"]["list_key"].as_str().unwrap();
    let (_, detail) = read_resource(&fixture, "list", &format!("/api/lists/{next}")).await;
    assert_eq!(detail["items"][0]["note"], "Prep");
    let offline = Fixture::without_reference();
    atlas_runtime::initialize_workspace(offline.service.workspace_path()).unwrap();
    let (status, view) = offline
        .json(
            Method::POST,
            "/api/lists",
            Some(json!({"name":"Offline","first_item":{"record_ref":ACTION}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["attachment"]["outcome"], "failed");
    assert!(view["list"]["list_key"].is_string());
}
