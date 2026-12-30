use super::*;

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
    check_graph_directions(&fixture, generation).await;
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
                "read": {"kind": "graph_root"},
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

    let mut graph = json!({
        "record_key": "feats:prerequisite0003", "artifact_generation": generation,
        "read":{"kind":"graph_root"}
    });
    let (status, graph_root) = fixture
        .json(
            Method::POST,
            "/api/records/progression",
            Some(graph.clone()),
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
            "workspace_header": {"has_progression": true,"option_count":1},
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
    assert_eq!(dependent["option_count"], 1);
    let request = json!({
        "record_key":"feats:prerequisite0001","artifact_generation": generation,
        "list_page":true,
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

    assert_eq!(
        graph_root["result"]["workspace_header"]["option_count"],
        listed["option_count"]
    );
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
async fn progression_browser_preserves_the_familiar_requirement_without_a_companion_directory() {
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
        let request = json!({"record_key":key,"artifact_generation":detail["artifact_generation"],"read":{"kind":kind}});
        let (status, view) = fixture
            .json(Method::POST, "/api/records/progression", Some(request))
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        assert!(view.get("companion_acquisition").is_none());
        assert_eq!(view["result"]["prerequisites"].as_array().unwrap().len(), 1);
        assert_eq!(view["result"]["prerequisites"][0]["label"], "a familiar");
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

    let read = |read| {
        fixture.json(
            Method::POST,
            "/api/records/progression",
            Some(request(ACTION, generation, read)),
        )
    };
    let (status, composite) = read(json!({"kind":"available_through"})).await;
    assert_eq!(status, StatusCode::OK, "{composite}");
    for section in ["access_providers", "ancestry_routes"] {
        let (status, focused) = read(json!({"kind":section,"offset":0})).await;
        assert_eq!(status, StatusCode::OK, "{focused}");
        assert_eq!(focused["result"]["kind"], section);
        assert_eq!(focused["result"]["page"]["entries"], json!([]));
        assert_eq!(composite["result"][section], focused["result"]["page"]);
    }

    for obsolete in [
        "browse_selections",
        "include_option_counts",
        "omit_companion_acquisition",
        "include_prerequisite_branches",
    ] {
        let mut body = request(ACTION, generation, json!({"kind":"overview"}));
        body[obsolete] = json!(true);
        let (status, response) = fixture
            .json(Method::POST, "/api/records/progression", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{response}");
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

    let arcane = r#"{"kind":"capability","target":{"kind":"spell_list","tradition":"arcane"}}"#;
    for (field, valid, invalid) in [
        (
            "omit_spellcasting_indexes",
            json!({"kind":"search","text":"spellcasting"}),
            json!({"kind":"browse","category":"skills"}),
        ),
        (
            "list_order",
            json!({"kind":"spell_paths","offset":0}),
            json!({"kind":"tradition_spell_paths","offset":0}),
        ),
    ] {
        for (mut input, value, expected) in [
            (valid.clone(), json!(true), StatusCode::CONFLICT),
            (valid.clone(), json!(false), StatusCode::CONFLICT),
            (valid, json!(null), StatusCode::BAD_REQUEST),
            (invalid, json!(true), StatusCode::BAD_REQUEST),
        ] {
            input[field] = value;
            let (path, body) = if field == "list_order" {
                (
                    "/api/progression/subject",
                    json!({"key":arcane,"artifact_generation":"stale","read":input}),
                )
            } else {
                (
                    "/api/progression/find",
                    json!({"input":input,"artifact_generation":"stale","offset":0}),
                )
            };
            let (status, response) = fixture.json(Method::POST, path, Some(body)).await;
            assert_eq!(status, expected, "{input} {response}");
        }
    }
    let (missing,_) = fixture.json(Method::POST,"/api/progression/subject",Some(json!({"key":arcane,"artifact_generation":generation,"read":{"kind":"tradition_spell_paths","offset":0}}))).await;
    assert_eq!(missing, StatusCode::BAD_REQUEST);
    // This fixture lacks a PF2e pack policy. A stale generation distinguishes
    // a decoded request from invalid scope rejected at the HTTP boundary.
    for (kind, key, scope, expected) in [
        ("tradition_spell_paths", arcane, None, StatusCode::CONFLICT),
        (
            "tradition_spell_paths",
            arcane,
            Some(json!(null)),
            StatusCode::BAD_REQUEST,
        ),
        (
            "tradition_spell_paths",
            arcane,
            Some(json!("offer")),
            StatusCode::BAD_REQUEST,
        ),
        (
            "spell_paths",
            arcane,
            Some(json!(null)),
            StatusCode::CONFLICT,
        ),
        (
            "connections",
            trained_medicine,
            Some(json!(null)),
            StatusCode::CONFLICT,
        ),
        (
            "connections",
            trained_medicine,
            Some(json!("visit")),
            StatusCode::CONFLICT,
        ),
    ] {
        let mut req =
            json!({"key":key,"artifact_generation":"stale","read":{"kind":kind,"offset":0}});
        if kind == "connections" {
            req["read"]["direction"] = json!("outgoing");
        }
        if let Some(scope) = scope {
            req["visit_scope"] = scope;
        }
        let (status, data) = fixture
            .json(Method::POST, "/api/progression/subject", Some(req.clone()))
            .await;
        assert_eq!(status, expected, "{req} {data}");
    }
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
async fn progression_access_pages_check_list_budget_and_generation() {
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
    let read = |list_page, offset, generation| {
        fixture.json(
            Method::POST,
            "/api/records/progression",
            Some(json!({
                "record_key":key, "artifact_generation":generation, "list_page":list_page,
                "read":{"kind":"access_providers","offset":offset},
            })),
        )
    };
    for (list_page, offset, expected) in [
        (false, 12, StatusCode::OK),
        (true, 12, StatusCode::BAD_REQUEST),
        (true, 72, StatusCode::OK),
    ] {
        let (status, view) = read(list_page, offset, generation).await;
        assert_eq!(status, expected, "{view}");
        if status == StatusCode::OK {
            assert_eq!(view["result"]["kind"], "access_providers");
            assert_eq!(view["result"]["page"]["entries"], json!([]));
        }
    }
    let stale = json!("stale-generation");
    let (status, view) = read(true, 0, &stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{view}");
    for list in [false, true] {
        let (status,view)=fixture.json(Method::POST,"/api/records/progression",Some(json!({
            "record_key":key,"artifact_generation":generation,"list_page":list,"read":{"kind":"overview"}
        }))).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        assert_eq!(view["result"].get("family").is_some(), list);
        if list {
            assert_eq!(view["result"]["family"]["kind"], "ancestry");
        }
    }
}

async fn check_graph_directions(fixture: &Fixture, generation: &serde_json::Value) {
    let path = "/api/progression/graph-directions";
    let owner = "feats:prerequisite0003";
    let visits = json!([
        {"record_key":owner},
        {"record_key":owner,"visit_scope":"not-a-visit"},
        {"record_key":"feats:prerequisite9999"},
        {"record_key":"feats:prerequisite0004"}
    ]);
    let (status, body) = fixture
        .json(
            Method::POST,
            path,
            Some(json!({"artifact_generation":generation,"visits":visits})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(&body["artifact_generation"], generation);
    let rows = body["visits"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["record_key"], visits[i]["record_key"]);
        assert_eq!(row["visit_scope"], visits[i]["visit_scope"]);
    }
    for row in &rows[1..=2] {
        assert!(row.get("evidence").is_none(), "{row}");
    }
    let first = &rows[0]["evidence"];
    assert!(!first["prerequisites"].as_array().unwrap().is_empty());
    assert_eq!(
        first["required_by"]["entries"][0]["navigation"]["record_key"],
        "feats:prerequisite0004"
    );
    assert_eq!(rows[3]["evidence"]["required_by"]["entries"], json!([]));
    for direction in ["incoming", "outgoing"] {
        assert!(first[direction]["links"].is_array());
        assert!(first[direction].get("grants").is_none());
    }
    for invalid in [
        json!([]),
        json!([visits[0], visits[0]]),
        json!([{"record_key":"invalid"}]),
        json!([{"record_key":owner,"visit_scope":"x".repeat(4097)}]),
        json!([{"record_key":owner,"bogus":true}]),
    ] {
        let (status, response) = fixture
            .json(
                Method::POST,
                path,
                Some(json!({"artifact_generation":generation,"visits":invalid})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{response}");
    }
    let (status, _) = fixture
        .json(
            Method::POST,
            path,
            Some(json!({"artifact_generation":"stale","visits":visits})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}
