use super::*;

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
            .json(
                Method::POST,
                "/api/records/detail",
                Some(serde_json::json!({"record_key":record})),
            )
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
        assert_eq!(
            detail
                .get("equipment_family")
                .map(|family| family["id"].as_str().unwrap()),
            expected
        );
    }
}

#[tokio::test]
async fn retained_record_generation_precedes_source_lookup_and_fingerprint_checks() {
    let fixture = Fixture::new();
    let (status, current) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{current}");
    let generation = current["artifact_generation"].as_str().unwrap();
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
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({
                "record_key":"actions:missing000000000", "expected_artifact_generation":generation,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "record_not_found");
}

#[tokio::test]
async fn record_and_filter_routes_use_real_router_wiring() {
    let fixture = Fixture::new();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["record_key"], ACTION);
    assert_eq!(body["presentation"]["identity"]["title"], "Test Action 1");
    assert!(body.get("similarity_family").is_none());
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":ACTION,"include_similarity_family":true})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["similarity_family"], "rule");
    let (status, body) = fixture
        .json(Method::POST, "/api/filters/editor", Some(json!({})))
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
            "/api/filters/editor",
            Some(json!({"expected_artifact_generation":body["artifact_generation"],"expression":{"kind":"compare","field":"kind","op":"eq","value":"action"}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["excluded_field_ids"].is_array(), "{body}");
    assert!(body.get("groups").is_none());
    let(status,body)=fixture.json(Method::POST,"/api/records/detail",Some(json!({"record_key":ACTION,"embedded_path":[],"fields":[],"passage":null,"source_fingerprint":null}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["record_key"], ACTION);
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
    let flat: atlas_app_model::FlatCheckRollView = serde_json::from_value(body).unwrap();
    assert_eq!(flat.dc, 11);
    assert_eq!(flat.outcome.formula, "1d20");
    assert!((1..=20).contains(&flat.outcome.total));
    assert_eq!(flat.success, flat.outcome.total >= 11);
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
    assert_eq!(
        body["outcome"]["expression"]["dice"][0]["value"],
        body["outcome"]["total"]
    );
    assert_eq!(body["matches"].as_array().unwrap().len(), 1);
    let matched = &body["matches"][0];
    assert!(matched["title"].is_string());
    assert_eq!(matched["navigation"]["record_key"], TABLE);
    assert!(matched["content"].is_array());
    assert!(matched["relationships"].is_array());
    assert!(matched.get("presentation").is_none());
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
            &fixture
                .review_addition(&ambush_key, json!({"record_ref":ACTOR,"quantity":1}))
                .await
                .0,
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
    assert_eq!(body["result"].get("persistent_total"), Some(&Value::Null));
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
async fn related_request_transports_complete_selection_and_generation() {
    let fixture = Fixture::new();
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"record_key":ACTOR})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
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
async fn content_roll_reference_roll_transport_checks_the_request_shape() {
    let fixture = Fixture::new();
    let (status, detail) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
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
    assert_eq!(body["components"].as_array().unwrap().len(), 1);
    assert_eq!(body["components"][0]["outcome"]["formula"], "1d6");
    let mut tampered = offer.clone();
    tampered["authored_formula"] = json!("100d100");
    let mut stale = offer.clone();
    stale["source_fingerprint"] = json!("old");
    for (rejected, reason) in [
        (offer.clone(), "invalid JSON request body"),
        (json!({"offer": tampered}), "roll expression changed"),
        (json!({"offer": stale}), "source changed"),
    ] {
        let (status, body) = fixture
            .json(Method::POST, "/api/rolls/content", Some(rejected))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "invalid_request");
        assert!(
            body["message"].as_str().unwrap().contains(reason),
            "{reason}: {body}"
        );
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
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":key})),
        )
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
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail: atlas_app_model::RecordDetailView = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(body["remaster_relationships"]["kind"], "content");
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
            .json(
                Method::POST,
                "/api/records/detail",
                Some(serde_json::json!({"record_key":key})),
            )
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
}

#[tokio::test]
async fn unreadable_counterpart_evidence_does_not_prevent_reading_the_record() {
    let fixture = Fixture::with_remaster(true);
    fixture.corrupt_remaster_evidence();
    let (status, body) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(serde_json::json!({"record_key":ACTION})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["record"]["title"], "Test Action 1");
    assert_eq!(body["presentation"]["identity"]["edition"], "legacy");
    assert_eq!(body["remaster_relationships"]["kind"], "error");
    let _: atlas_app_model::RecordDetailView = serde_json::from_value(body).unwrap();
}
