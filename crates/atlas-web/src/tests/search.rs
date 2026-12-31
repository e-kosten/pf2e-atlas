use super::*;

#[tokio::test]
async fn stateless_search_route_carries_criteria_and_generation_and_rejects_stale_reads() {
    let fixture = Fixture::new();
    let (status,first)=fixture.json(Method::POST,"/api/search/page",Some(json!({"criteria":{"kind":"list_records","filter":null},"page":{"number":1,"size":2}}))).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["mode"]["kind"], "list_records");
    assert_eq!(first["rows"].as_array().unwrap().len(), 2);
    let generation = first["artifact_generation"].clone();
    let mut request = json!({"criteria":{"kind":"text_search","query":"Test Action","filter":null,"mode":"lexical"},"page":{"number":2,"size":1},"expected_artifact_generation":generation});
    let (status, body) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["page"]["number"], 2);
    assert_eq!(body["page"]["total"], 2);
    assert_eq!(body["rows"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["mode"],
        json!({"kind":"text_search","query":"Test Action","mode":"lexical"})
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
    let (status, explicit) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{explicit}");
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
    let (status, evidence) = fixture
        .json(Method::POST, "/api/search/page", Some(request.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{evidence}");
    assert_eq!(evidence["result_detail"], "evidence");
    for page in [&explicit, &compact, &evidence] {
        assert_eq!(page["rows"].as_array().unwrap().len(), 1);
        assert_eq!(page["rows"][0]["record"]["record_key"], ACTION);
    }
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
    let mut keys = body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["record"]["record_key"].as_str().unwrap())
        .collect::<Vec<_>>();
    keys.sort_unstable();
    assert_eq!(keys, [ACTION, SECOND_ACTION]);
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
        assert_eq!(response.get("action"), Some(&expected), "{query} {filter}");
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
        assert_eq!(response.get("action"), Some(&expected), "{query}");
    }
}

#[tokio::test]
async fn search_page_bounds_and_lexical_defaults_match_the_request_contract() {
    let fixture = Fixture::new();
    let text = json!({"kind":"text_search", "query":"Lantern Signals", "mode":"lexical"});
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
        assert_eq!(page["page"]["total"], 1);
        assert_eq!(page["rows"][0]["record"]["record_key"], ACTION);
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
    let(status,body)=fixture.json(Method::POST,"/api/filters/values",Some(json!({"kind":"vocabulary","scope":{"kind":"artifact"},"field_id":"traits","limit":20,"context":{"kind":"filtered","filter":null,"text":"dragon"}}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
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
        assert_eq!(body["code"], "invalid_request", "{body}");
    }
}

#[tokio::test]
async fn picker_uses_contextual_counts_or_same_generation_vocabulary() {
    let fixture = Fixture::new();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    let request = |text: Option<&str>, limit: usize| {
        json!({
            "kind":"picker", "field_id":"source.pack.id", "text":"actions",
            "selected_values":["retained"], "offset":0, "limit":limit,
            "context":{"kind":"filtered","expected_artifact_generation":generation,"text":text},
        })
    };
    let (status, body) = fixture
        .json(Method::POST, "/api/filters/values", Some(request(None, 10)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["kind"], "contextual");
    assert_eq!(body["artifact_generation"], generation);
    assert_eq!(body["outcome"]["status"], "available");
    let option = &body["outcome"]["value"]["options"][0];
    assert_eq!(option["value"], "actions");
    assert_eq!(option["distinct_roots"], 2);
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/filters/values",
            Some(request(Some("fire"), 10)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["kind"], "vocabulary");
    assert_eq!(body["artifact_generation"], generation);
    assert_eq!(body["scope"]["kind"], "artifact");
    assert_eq!(body["values"]["selected_values"], json!(["retained"]));
    assert_eq!(body["values"]["options"][0]["value"], "actions");
    let (status, _) = fixture
        .json(
            Method::POST,
            "/api/filters/values",
            Some(request(Some("fire"), 0)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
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
    assert_eq!(body["outcome"]["value"]["options"][0]["value"], "actions");
}
