use super::*;
use atlas_app_model::{CharacterSheetResponse, SavePathbuilderPcRequest};

#[tokio::test]
async fn party_directory_roster_and_list_header_match_their_readers() {
    let fixture = Fixture::new();
    let (status, created) = fixture
        .json(
            Method::POST,
            "/api/characters",
            Some(json!({"request_id":"directory-pc","name":"Sage","level":7})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let pc = &created["character_key"];
    let (status, party) = fixture.json(
        Method::POST, "/api/parties",
        Some(json!({"name":"Team","members":[{"character_key":pc,"expected_character_revision":0}]})),
    ).await;
    assert_eq!(status, StatusCode::OK);
    let key = party["party_key"].as_str().unwrap();
    let (status, directory) = fixture.json(Method::GET, "/api/parties", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        directory["parties"],
        json!([{"party_key":key,"name":"Team","revision":party["revision"],"member_count":1}])
    );
    let path = format!("/api/characters/{}", pc.as_str().unwrap());
    let (status, _) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"expected_revision":0,"name":"Seer"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, renamed) = fixture
        .json(
            Method::PATCH,
            &format!("/api/parties/{key}/name"),
            Some(json!({"expected_revision":party["revision"],"name":"New team"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["members"][0]["level"], 7);
    assert_eq!(renamed["members"][0]["name"], "Seer");
    let (status, _) = fixture
        .json(
            Method::PATCH,
            &path,
            Some(json!({"expected_revision":1,"name":"Seer","level":null})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, roster) = fixture
        .json(Method::GET, &format!("/api/parties/{key}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(roster["members"][0].get("level").is_none());
    let (status, bulk) = fixture
        .json(Method::GET, "/api/parties/rosters", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bulk["parties"], json!([roster]));
    let (status, header) = fixture
        .json(Method::GET, "/api/lists/research/header", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header["list_key"], fixture.list_key);
    assert_eq!(header["item_count"], 1);
    assert!(header.get("items").is_none());
}

#[tokio::test]
async fn bulk_party_levels_require_an_explicit_value_and_reject_partial_writes() {
    let fixture = Fixture::new();
    let mut members = Vec::new();
    for name in ["Sage", "Rook"] {
        let (status, pc) = fixture
            .json(
                Method::POST,
                "/api/characters",
                Some(json!({"request_id": name, "name": name, "level": 5})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{pc}");
        members.push(json!({"character_key":pc["character_key"], "expected_character_revision":0}));
    }
    let (ok, party) = fixture
        .json(
            Method::POST,
            "/api/parties",
            Some(json!({"name":"Team", "members":members})),
        )
        .await;
    assert_eq!(ok, StatusCode::OK, "{party}");
    let path = format!("/api/parties/{}", party["party_key"].as_str().unwrap());
    let mut request =
        json!({"name":"Team","members":members,"expected_revision":party["revision"]});
    let (ok, unchanged) = fixture
        .json(Method::PATCH, &path, Some(request.clone()))
        .await;
    assert_eq!(ok, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["members"], party["members"]);

    request["expected_revision"] = unchanged["revision"].clone();
    let first_key = &members[0]["character_key"];
    let second_key = &members[1]["character_key"];
    let edit = |key: &Value, revision, level: Value| json!({"character_key":key, "expected_character_revision":revision,"level":level});
    for (invalid, expected) in [
        (members[1].clone(), StatusCode::BAD_REQUEST),
        (edit(second_key, 1, json!(null)), StatusCode::CONFLICT),
    ] {
        request["level_updates"] = json!([edit(first_key, 0, json!(9)), invalid]);
        assert_eq!(
            fixture
                .json(Method::PATCH, &path, Some(request.clone()))
                .await
                .0,
            expected
        );
        let (_, roster) = fixture.json(Method::GET, &path, None).await;
        assert_eq!(roster, unchanged);
        for member in &members {
            let pc_path = format!(
                "/api/characters/{}",
                member["character_key"].as_str().unwrap()
            );
            let (ok, pc) = fixture.json(Method::GET, &pc_path, None).await;
            assert_eq!(ok, StatusCode::OK, "{pc}");
            assert_eq!(pc["level"], 5);
            assert_eq!(pc["character_revision"], 0);
        }
    }
    request["level_updates"] = json!([
        edit(first_key, 0, json!(9)),
        edit(second_key, 0, json!(null))
    ]);
    let (ok, saved) = fixture.json(Method::PATCH, &path, Some(request)).await;
    assert_eq!(ok, StatusCode::OK, "{saved}");
    assert_eq!(saved["members"][0]["level"], 9);
    assert!(saved["members"][1].get("level").is_none());
}

#[tokio::test]
async fn sheet_wire_preserves_layout_roles_and_omits_absent_optional_fields() {
    let fixture = Fixture::new();
    let raw = json!({"success":true,"build":{
        "name":"Layout wire example","level":4,"class":"Wizard","abilities":{"int":18},
        "acTotal":{"acTotal":19},"proficiencies":{"reflex":2},
        "feats":[["Assurance","Athletics","Skill Feat",2]],
        "specials":[],"spellCasters":[],
        "equipment":[["Container",0,"bag","Custom state"]],
        "equipmentContainers":{"bag":{"containerName":"Backpack","backpack":false}},
        "weapons":[{"name":"Dagger","attack":0}]
    }})
    .to_string();
    let preview = fixture.service.preview_pathbuilder_pc(&raw, None).unwrap();
    let saved = fixture
        .service
        .save_pathbuilder_pc(SavePathbuilderPcRequest {
            request_id: "sheet-wire-layout".into(),
            json: raw,
            expected_artifact_generation: preview.artifact_generation,
            character_key: None,
            expected_character_revision: None,
            party: None,
            rule_links: Default::default(),
        })
        .unwrap();
    let (status, body) = fixture
        .json(
            Method::GET,
            &format!("/api/characters/{}/sheet", saved.character_key),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let decoded: CharacterSheetResponse = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(decoded.character_key, saved.character_key);
    let section = |kind| {
        body["sheet"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|section| section["kind"] == kind)
            .unwrap()
    };
    let stats: Vec<_> = section("stats")["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        stats,
        [
            "Attributes",
            "Defenses & movement",
            "Perception & saves",
            "Skills"
        ]
    );
    let attributes = &section("stats")["groups"][0];
    assert_eq!(attributes["kind"], "attributes");
    assert_eq!(attributes["rows"][0]["summary_value"], "+4");
    assert_eq!(attributes["rows"][0]["facts"][0]["value"], "18");
    assert_eq!(
        section("profile")["groups"][0]["rows"][0]["summary_value"],
        "Wizard"
    );
    let progression = &section("progression")["groups"][0];
    assert_eq!(progression["kind"], "advancement");
    assert_eq!(progression["label"], "Level 2");
    let feat = &progression["rows"][0];
    assert!(feat.get("kind").is_none());
    assert_eq!(
        feat["facts"][1],
        json!({"label":"Acquired at level","value":"2","role":"acquired_level"})
    );
    let inventory = section("inventory")["groups"].as_array().unwrap();
    let bag = inventory
        .iter()
        .find(|group| group["container_id"] == "bag")
        .unwrap();
    assert_eq!(bag["rows"][0]["kind"], "container_metadata");
    assert_eq!(
        bag["rows"][0]["facts"][0],
        json!({"label":"Backpack","value":"No"})
    );
    assert!(bag["rows"][1].get("kind").is_none());
    assert_eq!(
        bag["rows"][1]["facts"][0],
        json!({"label":"Quantity","value":"0","role":"quantity"})
    );
    assert_eq!(bag["rows"][1]["facts"][1]["role"], "state");
    let attack = &section("actions")["groups"][0]["rows"][0];
    assert_eq!(attack["label"], "Dagger");
    assert_eq!(attack["action_cost"]["glyph"], "one_action");
    assert_eq!(
        attack["facts"][0],
        json!({"label":"Attack","value":"+0","role":"primary"})
    );
}

#[tokio::test]
async fn manual_characters_use_the_sheet_without_inventing_level_or_vitals() {
    let fixture = Fixture::without_reference();
    atlas_runtime::initialize_workspace(fixture.service.workspace_path()).unwrap();
    for (input, level) in [
        (json!({"request_id":"name-only","name":"Fern"}), None),
        (
            json!({"request_id":"with-level","name":"Fern","level":7}),
            Some(7),
        ),
    ] {
        let (status, created) = fixture
            .json(Method::POST, "/api/characters", Some(input))
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let key = created["character_key"].as_str().unwrap();
        let (status, response) = fixture
            .json(Method::GET, &format!("/api/characters/{key}/sheet"), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let sheet = &response["sheet"];
        assert_eq!(sheet["name"], "Fern");
        assert_eq!(
            sheet.get("level").and_then(serde_json::Value::as_i64),
            level
        );
        assert_eq!(sheet.get("level").is_some(), level.is_some());
        assert_eq!(sheet["status"], json!({}));
        assert_eq!(sheet["sections"], json!([]));
    }
}

#[tokio::test]
async fn public_pregen_sheet_is_opt_in_and_bound_to_the_root_and_generation() {
    let actor = json!({
        "_id":"atlasPregen00001","name":"Fern the Pregen","type":"character",
        "system":{
            "details":{"level":{"value":5},"languages":{"value":["mwangi"]}},
            "attributes":{"hp":{"value":12,"temp":0}}
        },
        "items":[
            {"_id":"atlasAction00001","name":"Fern Action","type":"action",
                "flags":{"pf2e":{"grantedBy":{"id":"atlasFeat0000001","onDelete":"cascade"}}},
                "system":{"actionType":{"value":"reaction"},"description":{"value":"<p>Public action.</p>","gm":"<p>Hidden advice.</p>"}}},
            {"_id":"atlasFeat0000001","name":"Fern Feat","type":"feat","system":{"level":{"value":1,"taken":2},"location":"internalFeatLocation01"}},
            {"_id":"atlasCaster00001","name":"Fern Divine Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"prepared"},"tradition":{"value":"divine"},"spelldc":{"dc":19},
                "slots":{
                    "slot2":{"max":1,"prepared":[{"id":"atlasSpell000001"}]},
                    "slot3":{"max":1,"prepared":[{"id":"atlasSpell000001"}]}
                }
            }},
            {"_id":"atlasSpell000001","name":"Fern Spell","type":"spell","system":{
                "level":{"value":1},"location":{"value":"atlasCaster00001"},"traditions":{"value":["divine"]}
            }},
            {"_id":"atlasShield00001","name":"Fern Shield","type":"shield","system":{
                "equipped":{"carryType":"held","handsHeld":1},"hp":{"value":8,"max":20},"hardness":5
            }}
        ]
    });
    let fixture = Fixture::with_reference_data(
        false,
        None,
        Some(true),
        16,
        vec![
            atlas_search::test_support::record("paizo-pregens", "Actor", actor.clone()),
            atlas_search::test_support::record("actors", "Actor", actor),
        ],
    );
    let path = "/api/records/detail";
    let opted_in = "/api/records/detail?include_character_sheet=true";
    let body = json!({"record_key":"paizo-pregens:atlasPregen00001"});
    for target in [path, opted_in, path] {
        let (status, record) = fixture.json(Method::POST, target, Some(body.clone())).await;
        assert_eq!(status, StatusCode::OK);
        if target == opted_in {
            let sheet = &record["character_sheet"];
            assert_eq!(sheet["name"], "Fern the Pregen", "{record}");
            assert_eq!(sheet["status"]["current_hp"], 12);
            assert!(sheet["status"].get("max_hp").is_none());
            assert!(!sheet.to_string().contains("Hidden advice"));
            assert_eq!(sheet["status"]["shield"]["current_hp"], 8);
            assert_eq!(sheet["status"]["shield"]["broken_threshold"], 10);
            let sections = sheet["sections"].as_array().unwrap();
            let profile = sections
                .iter()
                .find(|entry| entry["kind"] == "profile")
                .unwrap();
            let languages = &profile["groups"][0]["rows"][0];
            assert_eq!(languages["label"], "Languages");
            let admitted =
                &record["presentation"]["body"]["value"]["languages"]["value"][0]["label"];
            assert!(admitted.is_string());
            assert_eq!(&languages["summary_value"], admitted);
            let actions = sections
                .iter()
                .find(|entry| entry["kind"] == "actions")
                .unwrap();
            assert_eq!(actions["groups"][0]["label"], "Reactions");
            assert_eq!(
                actions["groups"][0]["rows"][0]["action_cost"]["glyph"],
                "reaction"
            );
            assert_eq!(
                actions["groups"][0]["rows"][0]["granted_by"]["label"],
                "Fern Feat"
            );
            let feats = sections
                .iter()
                .find(|entry| entry["kind"] == "progression")
                .unwrap();
            assert_eq!(
                feats["groups"][0]["rows"][0]["facts"],
                json!([{"label":"Acquired at level","value":"2","role":"acquired_level"}])
            );
            let magic = sections
                .iter()
                .find(|entry| entry["kind"] == "magic")
                .unwrap();
            assert_eq!(magic["groups"][0]["label"], "Fern Divine Magic");
            let rows = magic["groups"][0]["rows"].as_array().unwrap();
            let ranks: Vec<_> = rows
                .iter()
                .filter(|row| row["label"] == "Fern Spell")
                .map(|row| row["navigation"]["spell_rank"].as_u64().unwrap())
                .collect();
            assert_eq!(ranks, vec![2, 3]);
        } else {
            assert!(record.get("character_sheet").is_none());
        }
        assert!(record.get("presentation").is_some());
    }
    let embedded = json!({
        "record_key":"paizo-pregens:atlasPregen00001",
        "embedded_path":[{"collection":"/items","identity":{"Stable":"atlasAction00001"}}]
    });
    let (status, record) = fixture.json(Method::POST, opted_in, Some(embedded)).await;
    assert_eq!(status, StatusCode::OK, "{record}");
    assert!(record.get("character_sheet").is_none());
    let other = json!({"record_key":"actors:atlasPregen00001"});
    let (status, record) = fixture.json(Method::POST, opted_in, Some(other)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(record.get("character_sheet").is_none());
    let stale = json!({
        "record_key":"paizo-pregens:atlasPregen00001",
        "expected_artifact_generation":"old-generation"
    });
    let (status, _) = fixture.json(Method::POST, opted_in, Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[test]
fn imported_sheet_reads_more_than_one_batch_of_mapped_action_costs() {
    let names = (0..257)
        .map(|index| format!("Sheet action {index:03}"))
        .collect::<Vec<_>>();
    let records = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            atlas_search::test_support::record(
                "actions",
                "Item",
                json!({
                    "_id": format!("sheetAction{index:05}"),
                    "name": name,
                    "type": "action",
                    "system": {"actionType":{"value":"action"},"actions":{"value":1}}
                }),
            )
        })
        .collect();
    let fixture = Fixture::with_reference_data(false, None, Some(true), 16, records);
    let source = json!({"success":true,"build":{
        "name":"Many actions",
        "level":1,
        "feats":[],
        "specials":names,
        "spellCasters":[]
    }})
    .to_string();
    let preview = fixture
        .service
        .preview_pathbuilder_pc(&source, None)
        .unwrap();
    let section = preview
        .sheet
        .sections
        .iter()
        .find(|section| section.kind == atlas_app_model::SheetSectionKind::Actions)
        .unwrap();
    let rows = &section.groups[0].rows;
    assert_eq!(rows.len(), 257);
    assert!(rows.iter().all(|row| {
        row.action_cost.as_ref().and_then(|cost| cost.glyph)
            == Some(atlas_app_model::ActionGlyphView::OneAction)
    }));
}
