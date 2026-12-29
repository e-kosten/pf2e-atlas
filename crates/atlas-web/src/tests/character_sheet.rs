use super::*;
use atlas_app_model::{CharacterSheetResponse, SavePathbuilderPcRequest};

#[tokio::test]
async fn party_directory_roster_and_list_header_match_their_readers() {
    let fixture = Fixture::new();
    let research_key = fixture.seed_research();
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
            &format!("/api/parties/{key}"),
            Some(json!({"expected_revision":party["revision"],"edit":{"kind":"rename","name":"New team"}})),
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
    assert_eq!(header["list_key"], research_key);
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
        json!({"expected_revision":party["revision"],"edit":{"kind":"reorder","members":members}});
    for bad in [
        json!({"expected_revision":party["revision"],"name":"obsolete","members":members}),
        json!({"expected_revision":party["revision"],"edit":{"kind":"rename","name":"mixed","members":members}}),
    ] {
        assert_eq!(
            fixture.json(Method::PATCH, &path, Some(bad)).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(fixture.json(Method::GET, &path, None).await.1, party);
    }
    let (ok, unchanged) = fixture
        .json(Method::PATCH, &path, Some(request.clone()))
        .await;
    assert_eq!(ok, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["members"], party["members"]);

    request["expected_revision"] = unchanged["revision"].clone();
    request["edit"] = json!({"kind":"set_levels"});
    let first_key = &members[0]["character_key"];
    let second_key = &members[1]["character_key"];
    let edit = |key: &Value, revision, level: Value| json!({"character_key":key, "expected_character_revision":revision,"level":level});
    for (invalid, expected) in [
        (members[1].clone(), StatusCode::BAD_REQUEST),
        (edit(second_key, 1, json!(null)), StatusCode::CONFLICT),
    ] {
        request["edit"]["updates"] = json!([edit(first_key, 0, json!(9)), invalid]);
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
    request["edit"]["updates"] = json!([
        edit(first_key, 0, json!(9)),
        edit(second_key, 0, json!(null))
    ]);
    let (ok, saved) = fixture.json(Method::PATCH, &path, Some(request)).await;
    assert_eq!(ok, StatusCode::OK, "{saved}");
    assert_eq!(saved["members"][0]["level"], 9);
    assert!(saved["members"][1].get("level").is_none());
}

#[tokio::test]
async fn sheet_keeps_specific_proficiencies_and_companion_occurrences_distinct() {
    let fixture = Fixture::new();
    let raw = json!({"success":true,"build":{
        "name":"Handler","level":8,
        "proficiencies":{
            "martial":6,"advanced":4,"unarmed":0,"simple":3,"heavy":2,
            "castingArcane":4,"campaignRank":7,"athletics":2
        },
        "specificProficiencies":{
            "advanced":["Hammer"],
            "martial":["Hammer","Hammer"],
            "medium":["Recorded exception","  "]
        },
        "pets":[
            {"name":"Switchback","type":"Animal Companion","animal":"Wolf",
             "mature":true,"incredible":true,"incredibleType":"Nimble",
             "specializations":["Ambusher","Tracker"],"armor":"Light Barding"},
            {"name":"Purl","type":"Familiar","animal":"Silvery spider"},
            {"name":"Purl","incredible":false,"incredibleType":"Recorded choice"},
            {"mature":false},
            {"name":"  "}
        ],
        "feats":[],"specials":[],"spellCasters":[]
    }})
    .to_string();
    let preview = fixture
        .service
        .preview_pathbuilder_pc(&raw, None, None)
        .unwrap();
    let saved = fixture
        .service
        .save_pathbuilder_pc(SavePathbuilderPcRequest {
            request_id: "structured-secondary-sheet".into(),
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
    assert_eq!(status, StatusCode::OK, "{body}");
    let section = |kind| {
        body["sheet"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|section| section["kind"] == kind)
            .unwrap()["groups"]
            .as_array()
            .unwrap()
    };
    let proficiencies = section("proficiencies");
    assert_eq!(
        proficiencies
            .iter()
            .map(|group| group["label"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "Weapons & unarmed",
            "Armor",
            "Class & spellcasting",
            "Other"
        ],
    );
    let weapons = proficiencies[0]["rows"].as_array().unwrap();
    assert_eq!(
        weapons
            .iter()
            .map(|row| row["label"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "Advanced weapons",
            "Hammer",
            "Martial weapons",
            "Hammer",
            "Hammer",
            "Simple weapons",
            "Unarmed attacks"
        ],
    );
    for (index, category) in [
        (1, "Advanced weapons"),
        (3, "Martial weapons"),
        (4, "Martial weapons"),
    ] {
        assert!(weapons[index].get("summary_value").is_none());
        assert_eq!(
            weapons[index]["facts"],
            json!([{"label":"Specific to","value":category,"display_value":"","role":"category"}]),
        );
    }
    let anchors = |rows: &[Value]| {
        rows.iter()
            .map(|row| row["occurrence_id"].as_str().unwrap().to_owned())
            .collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(anchors(weapons).len(), weapons.len());
    assert_eq!(weapons[0]["summary_value"], "Expert");
    assert_eq!(weapons[2]["summary_value"], "Master");
    assert_eq!(weapons[5]["summary_value"], "Imported rank 3");
    assert_eq!(weapons[6]["summary_value"], "Untrained");
    let exception = &proficiencies[1]["rows"][1];
    assert_eq!(exception["label"], "Recorded exception");
    assert_eq!(exception["facts"][0]["value"], "Medium armor");
    assert!(exception["facts"][0].get("display_value").is_none());
    assert!(exception.get("summary_value").is_none());
    assert_eq!(proficiencies[2]["rows"][0]["label"], "Arcane casting");
    assert_eq!(
        proficiencies[3]["rows"][0]["summary_value"],
        "Imported rank 7"
    );

    let companions = section("companions")[0]["rows"].as_array().unwrap();
    assert_eq!(companions.len(), 4);
    assert_eq!(anchors(companions).len(), companions.len());
    assert_eq!(companions[0]["summary_value"], "Wolf · Animal companion");
    assert_eq!(
        companions[0]["facts"],
        json!([
            {"label":"Advancement","value":"Mature · Incredible (Nimble)","role":"primary"},
            {"label":"Specializations","value":"Ambusher, Tracker"},
            {"label":"Armor","value":"Light Barding"}
        ])
    );
    assert_eq!(companions[1]["summary_value"], "Silvery spider · Familiar");
    assert_eq!(companions[1]["facts"], json!([]));
    assert_eq!(
        companions[2]["facts"],
        json!([
            {"label":"Incredible","value":"No"},
            {"label":"Recorded variant","value":"Recorded choice"}
        ])
    );
    assert_eq!(companions[3]["label"], "Unnamed companion");
}

#[tokio::test]
async fn imported_casting_base_statistics_match_preview_and_saved_sheet() {
    let fixture = Fixture::new();
    let raw = json!({"success":true,"build":{
        "name":"Casting wire example","level":20,"abilities":{"int":24,"cha":18},
        "feats":[],"specials":[],
        "proficiencies":{"occult":8},"focusPoints":2,
        "focus":{"occult":{
            "int":{"abilityBonus":7,"proficiency":8,"itemBonus":1,"focusSpells":["Life Boost"]},
            "cha":{"abilityBonus":3,"proficiency":8,"focusSpells":["Nudge Fate"]}
        }},
        "spellCasters":[
            {"name":"Witch","magicTradition":"occult","ability":"int","proficiency":8,
             "spellcastingType":"prepared","spells":[{"spellLevel":1,"list":["Force Barrage"]}]},
            {"name":"Innate","magicTradition":"occult","ability":"cha","proficiency":2,
             "spellcastingType":"innate","spells":[{"spellLevel":1,"list":["Charm"]}]}
        ]
    }})
    .to_string();
    let (status, preview) = fixture
        .json(
            Method::POST,
            "/api/characters/pathbuilder/preview",
            Some(json!({"json":raw})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let saved = fixture
        .service
        .save_pathbuilder_pc(SavePathbuilderPcRequest {
            request_id: "casting-wire".into(),
            json: raw,
            expected_artifact_generation: preview["artifact_generation"].as_str().unwrap().into(),
            character_key: None,
            expected_character_revision: None,
            party: None,
            rule_links: Default::default(),
        })
        .unwrap();
    let (status, read) = fixture
        .json(
            Method::GET,
            &format!("/api/characters/{}/sheet", saved.character_key),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let magic = |body: &serde_json::Value| {
        body["sheet"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|section| section["kind"] == "magic")
            .unwrap()["groups"]
            .clone()
    };
    assert_eq!(magic(&preview), magic(&read));
    let groups = magic(&read);
    let groups = groups.as_array().unwrap();
    let witch = &groups[1]["casting_statistics"];
    assert_eq!(witch["attack"]["total"], json!({"value":35,"basis":"base"}));
    assert_eq!(
        witch["attack"]["facts"],
        json!([
            {"label":"Intelligence","value":"+7"},
            {"label":"Proficiency","value":"+28"}
        ])
    );
    assert_eq!(witch["dc"]["total"], json!({"value":45,"basis":"base"}));
    assert_eq!(
        witch["dc"]["facts"][0],
        json!({"label":"Base DC","value":"10"})
    );
    assert_ne!(
        witch["attack"]["occurrence_id"],
        witch["dc"]["occurrence_id"]
    );
    let innate = &groups[2];
    assert_eq!(
        innate["casting_statistics"]["attack"]["total"],
        json!({"value":32,"basis":"base"})
    );
    assert_eq!(
        innate["casting_statistics"]["dc"]["total"],
        json!({"value":42,"basis":"base"})
    );
    assert_eq!(
        innate["casting_statistics"]["attack"]["facts"],
        json!([
            {"label":"Charisma","value":"+4"}, {"label":"Proficiency","value":"+28"}
        ])
    );
    assert!(
        innate["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| { row["label"] == "Proficiency" && row["summary_value"] == "Legendary" })
    );
    let focus = |attribute| {
        groups
            .iter()
            .find(|group| {
                group["casting_mode"] == "focus"
                    && group["rows"].as_array().unwrap().iter().any(|row| {
                        row["label"] == "Casting attribute" && row["summary_value"] == attribute
                    })
            })
            .unwrap()
    };
    assert!(focus("Charisma").get("casting_statistics").is_none());
    assert_eq!(
        focus("Intelligence")["casting_statistics"]["dc"]["total"]["value"],
        45
    );
    assert!(
        focus("Intelligence")["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| { row["label"] == "Item bonus" && row["summary_value"] == "+1" })
    );
}

#[tokio::test]
async fn sheet_wire_preserves_layout_roles_and_omits_absent_optional_fields() {
    let fixture = Fixture::new();
    let raw = json!({"success":true,"build":{
        "name":"Layout wire example","level":4,"class":"Wizard",
        "abilities":{"int":18,"breakdown":{
            "ancestryFree":["INT"],
            "ancestryFlaws":["str"],
            "backgroundBoosts":["wisdom","con"],
            "mapLevelledBoosts":{"1":["dex","int"],"3":["wis","Campaign choice, optional"],"5":["Strength"],"03":["con"],"10":["cha"],"special":["Custom"]}
        }},
        "acTotal":{"acTotal":19},"proficiencies":{"reflex":2},
        "attributes":{"speed":0,"speedBonus":0},
        "feats":[["Assurance","Athletics","Skill Feat",2]],
        "specials":[],"spellCasters":[],
        "equipment":[["Container",0,"bag","Custom state"]],
        "equipmentContainers":{
            "bag":{"containerName":"Backpack","backpack":false,"bagOfHolding":false},
            "custom":{"containerName":"Field Satchel","bagOfHolding":true},
            "pouch":{"containerName":"Spacious Pouch (Type III)","bagOfHolding":true},
            "legacy":{"containerName":"Bag of Holding (Type II)","bagOfHolding":true},
            "pack":{"containerName":"Scouting Kit","backpack":true},
            "mods":{"containerName":"Installed Gear","augmentations":true}
        },
        "weapons":[{"name":"Dagger","attack":0}]
    }})
    .to_string();
    let preview = fixture
        .service
        .preview_pathbuilder_pc(&raw, None, None)
        .unwrap();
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
        ["Attributes", "Defenses", "Perception & saves", "Skills"]
    );
    let attributes = &section("stats")["groups"][0];
    assert_eq!(attributes["kind"], "attributes");
    assert_eq!(attributes["rows"][0]["summary_value"], "+4");
    assert_eq!(attributes["rows"][0]["facts"][0]["value"], "18");
    assert_eq!(
        section("profile")["groups"][0]["rows"][0]["summary_value"],
        "Wizard"
    );
    let progression_groups = section("progression")["groups"].as_array().unwrap();
    let progression = &progression_groups[0];
    assert_eq!(progression["kind"], "advancement");
    assert_eq!(progression["label"], "Level 2");
    let feat = &progression["rows"][0];
    assert!(feat.get("kind").is_none());
    assert_eq!(
        feat["facts"][1],
        json!({"label":"Acquired at level","value":"2","role":"acquired_level"})
    );
    let boosts = progression_groups
        .iter()
        .find(|group| group["kind"] == "ability_boosts")
        .unwrap();
    let boost = |label| {
        boosts["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["label"] == label)
            .unwrap()["summary_value"]
            .as_str()
            .unwrap()
    };
    assert_eq!(boost("Free ancestry boosts"), "Intelligence");
    assert_eq!(boost("Ancestry flaws"), "Strength");
    assert_eq!(boost("Background boosts"), "Wisdom, Constitution");
    assert_eq!(boost("Level 1 boosts"), "Dexterity, Intelligence");
    assert_eq!(boost("Level 3 boosts"), "Wisdom, Campaign choice, optional");
    assert_eq!(boost("Level 5 boosts"), "Strength");
    assert_eq!(boost("Level 03 boosts"), "Constitution");
    assert_eq!(boost("Level special boosts"), "Custom");
    assert_eq!(
        boosts["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["label"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "Free ancestry boosts",
            "Ancestry flaws",
            "Background boosts",
            "Level 1 boosts",
            "Level 03 boosts",
            "Level 3 boosts",
            "Level 5 boosts",
            "Level 10 boosts",
            "Level special boosts"
        ],
    );
    let inventory = section("inventory")["groups"].as_array().unwrap();
    let container = |id| {
        inventory
            .iter()
            .find(|group| group["container_id"] == id)
            .unwrap()
    };
    let bag = container("bag");
    assert_eq!(bag["rows"][0]["kind"], "container_metadata");
    for id in ["bag", "pouch", "legacy"] {
        assert_eq!(container(id)["rows"][0]["facts"], json!([]), "{id}");
    }
    for (id, description) in [
        ("custom", "Extradimensional storage"),
        ("pack", "Backpack"),
        ("mods", "Augmentations"),
    ] {
        assert_eq!(
            container(id)["rows"][0]["facts"],
            json!([{"label":"Container type","value":description,"role":"category"}]),
        );
    }
    assert!(bag["rows"][1].get("kind").is_none());
    assert_eq!(
        bag["rows"][1]["facts"][0],
        json!({"label":"Quantity","value":"0","role":"quantity"})
    );
    assert_eq!(bag["rows"][1]["facts"][1]["role"], "state");
    let movement = &body["sheet"]["status"]["movement"][0];
    assert_eq!(movement["label"], "Speed");
    assert_eq!(movement["summary_value"], "0 ft.");
    assert_eq!(movement["occurrence_id"], "movement-0");
    let attack = &section("actions")["groups"][0]["rows"][0];
    assert_eq!(attack["label"], "Dagger");
    assert_eq!(attack["action_cost"]["glyph"], "one_action");
    assert_eq!(attack["strike"], json!({"attack":0,"damage":[]}));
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
            "details":{"level":{"value":5},"languages":{"value":["mwangi"]},
                "biography":{
                    "appearance":"<p>A green cloak embroidered with fern leaves.</p>",
                    "visibility":{"appearance":true}
                }
            },
            "attributes":{"hp":{"value":12,"temp":0},"resistances":[{"type":"physical","value":4}]}
        },
        "items":[
            {"_id":"atlasAction00001","name":"Fern Action","type":"action",
                "flags":{"pf2e":{"grantedBy":{"id":"atlasFeat0000001","onDelete":"cascade"}}},
                "system":{"actionType":{"value":"reaction"},"description":{"value":"<p>Public action.</p>","gm":"<p>Hidden advice.</p>"}}},
            {"_id":"atlasFeat0000001","name":"Fern Feat","type":"feat","system":{"level":{"value":1,"taken":2},"location":"internalFeatLocation01"}},
            {"_id":"atlasCaster00001","name":"Fern Divine Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"prepared"},"tradition":{"value":"divine"},"spelldc":{"dc":19},
                "slots":{
                    "slot1":{"max":2,"value":0,"prepared":[{"id":"atlasSpell000002","expended":false},{"id":"atlasSpell000002","expended":true}]},
                    "slot2":{"max":1,"prepared":[{"id":"atlasSpell000001"}]},
                    "slot3":{"max":1,"prepared":[{"id":"atlasSpell000001"}]}
                }
            }},
            {"_id":"atlasSpell000001","name":"Fern Spell","type":"spell","system":{
                "level":{"value":1},"location":{"value":"atlasCaster00001"},"traditions":{"value":["divine"]}
            }},
            {"_id":"atlasSpell000002","name":"Fern Higher Spell","type":"spell","system":{
                "level":{"value":2},"location":{"value":"atlasCaster00001"},"traditions":{"value":["divine"]},
                "description":{"value":"<p>Exact contents of the higher spell.</p>"}
            }},
            {"_id":"atlasCaster00002","name":"Fern Spontaneous Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"spontaneous"},"tradition":{"value":"occult"},
                "slots":{"slot1":{"max":3,"value":0},"slot2":{"max":2}}
            }},
            {"_id":"atlasCaster00003","name":"Fern Flexible Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"prepared","flexible":true},"tradition":{"value":"arcane"},
                "slots":{"slot1":{"max":2,"value":1}}
            }},
            {"_id":"atlasCaster00004","name":"Fern Innate Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"innate"},"tradition":{"value":"primal"},
                "slots":{"slot1":{"max":3,"value":0}}
            }},
            {"_id":"innateUsed000001","name":"Fern Spent Innate","type":"spell","system":{
                "level":{"value":1},"location":{"value":"atlasCaster00004","uses":{"max":1,"value":0}}
            }},
            {"_id":"innateOpen000001","name":"Fern Ready Innate","type":"spell","system":{
                "level":{"value":1},"location":{"value":"atlasCaster00004","uses":{"max":2,"value":1}}
            }},
            {"_id":"innateUnknown001","name":"Fern Unknown Innate","type":"spell","system":{
                "level":{"value":1},"location":{"value":"atlasCaster00004","uses":{"max":1}}
            }},
            {"_id":"atlasShield00001","name":"Fern Shield","type":"shield","system":{
                "equipped":{"carryType":"held","handsHeld":1},"hp":{"value":8,"max":20},"hardness":5
            }},
            {"_id":"atlasAmmo0000001","name":"Fern Bolts","type":"ammo","system":{
                "quantity":10,"bulk":{"value":0},"identification":{"status":"identified"}
            }},
            {"_id":"atlasBook0000001","name":"Fern Field Guide","type":"book","system":{
                "quantity":3,"price":{"value":{"gp":1}}
            }},
            {"_id":"atlasPack0000001","name":"Fern Backpack","type":"backpack","system":{
                "bulk":{"capacity":4,"value":0.1}
            }},
            {"_id":"atlasBow00000001","name":"Fern Hand Crossbow","type":"weapon","system":{
                "containerId":"atlasPack0000001","equipped":{"carryType":"stowed"},
                "runes":{"potency":2,"striking":1,"property":["fearsome"]},
                "damage":{"dice":1,"die":"d6","damageType":"piercing"}
            }},
            {"_id":"atlasSword000001","name":"Fern Worn Sword","type":"weapon","system":{
                "equipped":{"carryType":"worn"},"runes":{"potency":1},
                "damage":{"dice":1,"die":"d8","damageType":"slashing"}
            }},
            {"_id":"atlasDeity000001","name":"Fern Deity","type":"deity","system":{}},
            {"_id":"atlasHidden00001","name":"Undisclosed Fern Gear","type":"equipment","system":{
                "quantity":1,"identification":{"status":"unidentified"}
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
    for opted_in in [false, true, false] {
        let mut body = json!({"record_key":"paizo-pregens:atlasPregen00001"});
        if opted_in {
            body["include_character_sheet"] = json!(true);
        }
        let (status, record) = fixture.json(Method::POST, path, Some(body)).await;
        assert_eq!(status, StatusCode::OK);
        if opted_in {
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
            let languages = profile["groups"][0]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["label"] == "Languages")
                .unwrap();
            assert_eq!(languages["label"], "Languages");
            let admitted =
                &record["presentation"]["body"]["value"]["languages"]["value"][0]["label"];
            assert!(admitted.is_string());
            assert_eq!(&languages["summary_value"], admitted);
            let biography = profile["groups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|group| group["label"] == "Biography")
                .unwrap();
            let entry = &biography["rows"][0];
            assert_eq!(entry["label"], "Appearance");
            let path_to_fact = &entry["navigation"];
            let (status, field) = fixture
                .json(
                    Method::POST,
                    path,
                    Some(json!({
                        "record_key": path_to_fact["record_key"],
                        "embedded_path": path_to_fact["embedded_path"],
                        "fields": [path_to_fact["field"]],
                        "source_fingerprint": path_to_fact["source_fingerprint"],
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{field}");
            assert!(
                field
                    .to_string()
                    .contains("A green cloak embroidered with fern leaves.")
            );
            let serialized = sheet.to_string();
            assert!(!serialized.contains("Undisclosed Fern Gear"));
            let rows = sections.iter().flat_map(|section| {
                section["groups"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|group| group["rows"].as_array().unwrap().iter())
            });
            let rows = rows.collect::<Vec<_>>();
            let inventory = sections
                .iter()
                .find(|section| section["kind"] == "inventory")
                .unwrap()["groups"]
                .as_array()
                .unwrap();
            let group_row = |group, label| {
                inventory
                    .iter()
                    .find(|entry| entry["label"] == group)
                    .unwrap()["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|row| row["label"] == label)
                    .unwrap()
            };
            let crossbow = group_row("Fern Backpack", "Fern Hand Crossbow");
            assert_eq!(
                crossbow["equipment_summary"],
                json!({"identity":"+2 striking","properties":"fearsome"})
            );
            let worn = group_row("Weapons", "Fern Worn Sword");
            assert_eq!(worn["equipment_summary"]["identity"], "+1");
            assert!(
                worn["facts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|fact| { fact["role"] == "state" && fact["value"] == "Worn" })
            );
            let strike = rows
                .iter()
                .find(|row| row["label"] == "Fern Worn Sword" && row.get("strike").is_some())
                .unwrap();
            assert_eq!(strike["strike"]["damage"][0]["label"], "Base damage");
            assert_eq!(strike["strike"]["damage"][0]["value"], "1d8 slashing");
            assert!(rows.iter().all(|row| {
                row["label"] != "Fern Hand Crossbow" || row.get("strike").is_none()
            }));
            for (name, source_id) in [
                ("Fern Bolts", "atlasAmmo0000001"),
                ("Fern Deity", "atlasDeity000001"),
            ] {
                let destinations = rows
                    .iter()
                    .filter(|row| {
                        let encoded = row.to_string();
                        encoded.contains(name) && encoded.contains(source_id)
                    })
                    .count();
                assert_eq!(destinations, 1, "{name} needs one exact sheet destination");
            }
            for (label, quantity) in [("Fern Bolts", "10"), ("Fern Field Guide", "3")] {
                let owned = rows.iter().find(|row| row["label"] == label).unwrap();
                assert!(
                    owned["facts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|fact| { fact["role"] == "quantity" && fact["value"] == quantity }),
                    "{label} should show quantity {quantity}: {owned}"
                );
            }
            let book = rows
                .iter()
                .find(|row| row["label"] == "Fern Field Guide")
                .unwrap();
            let navigation = &book["navigation"];
            let (status, exact_book) = fixture
                .json(
                    Method::POST,
                    path,
                    Some(json!({
                        "record_key": navigation["record_key"],
                        "embedded_path": navigation["embedded_path"],
                        "source_fingerprint": navigation["source_fingerprint"],
                    })),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{exact_book}");
            assert_eq!(
                exact_book["presentation"]["body"]["value"]["quantity"]["value"],
                3
            );
            let defenses = sections
                .iter()
                .find(|section| section["kind"] == "stats")
                .unwrap();
            let resistance = defenses["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|group| group["rows"].as_array().unwrap())
                .find(|row| row["label"] == "Resistances")
                .unwrap();
            assert_eq!(resistance["summary_value"], "Physical 4");
            let actions = sections
                .iter()
                .find(|entry| entry["kind"] == "actions")
                .unwrap();
            let reactions = actions["groups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|group| group["label"] == "Reactions")
                .unwrap();
            assert_eq!(reactions["rows"][0]["action_cost"]["glyph"], "reaction");
            assert_eq!(reactions["rows"][0]["granted_by"]["label"], "Fern Feat");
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
            let ranks_for = |label: &str| {
                magic["groups"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|group| group["label"] == label)
                    .unwrap()["spell_ranks"]
                    .as_array()
                    .unwrap()
            };
            let divine = magic["groups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|group| group["label"] == "Fern Divine Magic")
                .unwrap();
            assert_eq!(divine["casting_mode"], "prepared");
            assert!(divine["rows"][0]["navigation"].is_object());
            assert!(
                !divine["rows"][0]["facts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|fact| fact["label"] == "DC" || fact["label"] == "Attack")
            );
            let spell_ranks = ranks_for("Fern Divine Magic");
            let ranks: Vec<_> = spell_ranks
                .iter()
                .flat_map(|rank| rank["prepared"].as_array().unwrap())
                .filter(|row| row["label"] == "Fern Spell")
                .map(|row| row["navigation"]["spell_rank"].as_u64().unwrap())
                .collect();
            assert_eq!(ranks, vec![2, 3]);
            let authored_slot = spell_ranks
                .iter()
                .find(|rank| rank["label"] == "Rank 1")
                .unwrap();
            assert_eq!(authored_slot["slots"], 2);
            assert!(authored_slot.get("remaining_slots").is_none());
            let spontaneous = ranks_for("Fern Spontaneous Magic");
            assert_eq!(spontaneous[0]["slots"], 3);
            assert_eq!(spontaneous[0]["remaining_slots"], 0);
            assert_eq!(spontaneous[1]["slots"], 2);
            assert!(spontaneous[1].get("remaining_slots").is_none());
            let flexible = ranks_for("Fern Flexible Magic");
            assert_eq!(flexible[0]["slots"], 2);
            assert_eq!(flexible[0]["remaining_slots"], 1);
            let innate = ranks_for("Fern Innate Magic");
            assert!(innate[0].get("remaining_slots").is_none());
            assert!(innate[0].get("capacity_kind").is_none());
            let known = innate[0]["known"].as_array().unwrap();
            for (label, expended) in [
                ("Fern Spent Innate", Some(true)),
                ("Fern Ready Innate", Some(false)),
                ("Fern Unknown Innate", None),
            ] {
                let spell = known.iter().find(|spell| spell["label"] == label).unwrap();
                assert_eq!(
                    spell.get("expended").and_then(serde_json::Value::as_bool),
                    expended
                );
                match label {
                    "Fern Spent Innate" => {
                        assert_eq!(spell["innate_uses"], json!({"maximum":1,"remaining":0}))
                    }
                    "Fern Ready Innate" => {
                        assert_eq!(spell["innate_uses"], json!({"maximum":2,"remaining":1}))
                    }
                    _ => assert_eq!(spell["innate_uses"], json!({"maximum":1})),
                }
            }
            let preparations = authored_slot["prepared"].as_array().unwrap();
            assert_eq!(preparations.len(), 2);
            for (preparation, expended) in preparations.iter().zip([false, true]) {
                assert_eq!(preparation["label"], "Fern Higher Spell");
                assert_eq!(preparation["expended"], expended);
                assert_eq!(preparation["navigation"]["spell_rank"], 2);
                let navigation = &preparation["navigation"];
                let destination = json!({
                    "record_key": navigation["record_key"],
                    "embedded_path": navigation["embedded_path"],
                    "source_fingerprint": navigation["source_fingerprint"],
                    "spell_rank": navigation["spell_rank"],
                });
                let (status, exact) = fixture.json(Method::POST, path, Some(destination)).await;
                assert_eq!(status, StatusCode::OK, "{exact}");
                assert!(
                    exact
                        .to_string()
                        .contains("Exact contents of the higher spell.")
                );
            }
        } else {
            assert!(record.get("character_sheet").is_none());
        }
        assert!(record.get("presentation").is_some());
    }
    let embedded = json!({"include_character_sheet":true,
        "record_key":"paizo-pregens:atlasPregen00001",
        "embedded_path":[{"collection":"/items","identity":{"Stable":"atlasAction00001"}}]
    });
    let (status, record) = fixture.json(Method::POST, path, Some(embedded)).await;
    assert_eq!(status, StatusCode::OK, "{record}");
    assert!(record.get("character_sheet").is_none());
    let other = json!({"include_character_sheet":true,"record_key":"actors:atlasPregen00001"});
    let (status, record) = fixture.json(Method::POST, path, Some(other)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(record.get("character_sheet").is_none());
    let stale = json!({"include_character_sheet":true,
        "record_key":"paizo-pregens:atlasPregen00001",
        "expected_artifact_generation":"old-generation"
    });
    let (status, _) = fixture.json(Method::POST, path, Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn equivalent_foundry_and_pathbuilder_inputs_prepare_the_same_sheet_facts() {
    use atlas_search::test_support::record;

    let actor = json!({
        "_id":"atlasParity00001","name":"Parity","type":"character",
        "system":{
            "details":{"level":{"value":1}},
            "abilities":{"str":{"mod":4},"dex":{"mod":2},"con":{"mod":2},
                        "int":{"mod":0},"wis":{"mod":1},"cha":{"mod":0}},
            "skills":{"athletics":{"rank":1}}
        },
        "items":[
            {"_id":"atlasAncestry001","name":"Human","type":"ancestry","system":{"hp":8}},
            {"_id":"atlasClass000001","name":"Barbarian","type":"class",
                "system":{"hp":12,"savingThrows":{"fortitude":2,"reflex":1,"will":1},"perception":2}},
            {"_id":"parityBackpack01","name":"Parity Backpack","type":"backpack","system":{}},
            {"_id":"parityRope000001","name":"Parity Rope","type":"equipment",
                "system":{"quantity":2,"containerId":"parityBackpack01"}},
            {"_id":"parityLore000001","name":"Scouting Lore","type":"lore",
                "system":{"proficient":{"value":1}}},
            {"_id":"parityCaster0001","name":"Parity Magic","type":"spellcastingEntry","system":{
                "prepared":{"value":"prepared"},"ability":{"value":"wis"},
                "tradition":{"value":"divine"},"proficiency":{"value":1},
                "slots":{"slot1":{"max":2,"prepared":[
                    {"id":"paritySpell00001"},{"id":"paritySpell00001"}
                ]}}
            }},
            {"_id":"paritySpell00001","name":"Parity Barrage","type":"spell","system":{
                "location":{"value":"parityCaster0001"},"level":{"value":1},
                "traditions":{"value":["divine"]}
            }}
        ]
    });
    let mut altered_actor = actor.clone();
    altered_actor["_id"] = json!("atlasParity00002");
    altered_actor["items"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|item| item["_id"] == "parityRope000001")
        .unwrap()["system"]["quantity"] = json!(6);
    let fixture = Fixture::with_reference_data(
        false,
        None,
        Some(true),
        16,
        vec![
            record("paizo-pregens", "Actor", actor),
            record("paizo-pregens", "Actor", altered_actor),
            record(
                "equipment",
                "Item",
                json!({"_id":"parityPackDef001","name":"Parity Backpack","type":"backpack"}),
            ),
            record(
                "equipment",
                "Item",
                json!({"_id":"parityGearDef001","name":"Parity Rope","type":"equipment"}),
            ),
            record(
                "spells",
                "Item",
                json!({"_id":"paritySpellDef01","name":"Parity Barrage","type":"spell","system":{"level":{"value":1},"traditions":{"value":["divine"]}}}),
            ),
        ],
    );
    let (status, pregen) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"include_character_sheet":true,"record_key":"paizo-pregens:atlasParity00001"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pregen}");
    let mut export = json!({"success":true,"build":{
        "name":"Parity","level":1,
        "ancestry":"Human","class":"Barbarian",
        "abilities":{"str":18,"dex":14,"con":14,"int":10,"wis":12,"cha":10},
        "attributes":{"ancestryhp":8,"classhp":12,"bonushp":0,"bonushpPerLevel":0},
        "proficiencies":{"athletics":2,"fortitude":4,"reflex":2,"will":2,"perception":4},
        "feats":[],"specials":[],"lores":[["Scouting",2]],
        "equipmentContainers":{"pack":{"containerName":"Parity Backpack","backpack":true}},
        "equipment":[["Parity Rope",2,"pack",""]],
        "spellCasters":[{"name":"Parity Magic","magicTradition":"divine",
            "spellcastingType":"prepared","ability":"wis","proficiency":2,
            "perDay":[0,2],"spells":[{"spellLevel":1,"list":["Parity Barrage"]}],
            "prepared":[{"spellLevel":1,"list":["Parity Barrage","Parity Barrage"]}]
        }]
    }});
    let preview_path = "/api/characters/pathbuilder/preview";
    let (status, preview) = fixture
        .json(
            Method::POST,
            preview_path,
            Some(json!({"json":export.to_string()})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let matching = &preview["sheet"];
    let pregen = &pregen["character_sheet"];

    fn group<'a>(sheet: &'a Value, kind: &str, label: &str) -> &'a Value {
        sheet["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|section| section["kind"] == kind)
            .unwrap()["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|group| group["label"] == label)
            .unwrap()
    }

    fn rope(sheet: &Value) -> &Value {
        let backpack = group(sheet, "inventory", "Parity Backpack");
        assert_eq!(backpack["kind"], "container");
        assert_eq!(backpack["rows"][0]["kind"], "container_metadata");
        backpack["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["label"] == "Parity Rope")
            .unwrap()
    }

    fn quantity(row: &Value) -> &Value {
        &row["facts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|fact| fact["role"] == "quantity")
            .unwrap()["value"]
    }

    fn rank_one(sheet: &Value) -> &Value {
        group(sheet, "magic", "Parity Magic")["spell_ranks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rank| rank["label"] == "Rank 1")
            .unwrap()
    }

    fn spell_count(rank: &Value, list: &str) -> u64 {
        rank[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|spell| {
                assert_eq!(spell["label"], "Parity Barrage");
                spell["count"].as_u64().unwrap()
            })
            .sum()
    }

    let statistic = |sheet: &Value, label: &str| -> Value {
        sheet["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|section| section["kind"] == "stats")
            .unwrap()["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|group| group["rows"].as_array().unwrap().iter())
            .find(|row| row["label"] == label)
            .unwrap()["summary_value"]
            .clone()
    };
    for (label, expected) in [
        ("Strength", "+4"),
        ("Athletics", "+7"),
        ("Fortitude", "+7"),
        ("Perception", "+6"),
    ] {
        assert_eq!(statistic(pregen, label), expected);
        assert_eq!(statistic(matching, label), expected);
    }
    assert_eq!(pregen["status"]["max_hp"]["value"], 22);
    assert_eq!(matching["status"]["max_hp"]["value"], 22);
    assert!(matching["status"].get("current_hp").is_none());
    for sheet in [pregen, matching] {
        assert_eq!(quantity(rope(sheet)), "2");
        let lore = &group(sheet, "stats", "Lore")["rows"][0];
        assert_eq!(lore["label"], "Scouting Lore");
        assert_eq!(lore["summary_value"], "+3");
        assert!(lore["occurrence_id"].as_str().is_some());
        for destination in ["navigation", "record_key", "ability_key"] {
            assert!(
                lore.get(destination).is_none(),
                "unexpected Lore {destination}"
            );
        }
        assert!(
            lore["facts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|fact| fact["label"] == "Rank" && fact["value"] == "Trained")
        );
        assert!(
            lore["facts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|fact| fact["label"] == "Intelligence modifier" && fact["value"] == "+0")
        );
        let magic = rank_one(sheet);
        assert_eq!(magic["slots"], 2);
        assert_eq!(spell_count(magic, "known"), 1);
        assert_eq!(spell_count(magic, "prepared"), 2);
    }
    assert_eq!(
        rope(pregen)["navigation"]["embedded_path"][0]["identity"]["Stable"],
        "parityRope000001"
    );
    assert_eq!(rope(matching)["record_key"], "equipment:parityGearDef001");
    let published_spell = &rank_one(pregen)["known"][0]["navigation"];
    assert_eq!(
        published_spell["embedded_path"][0]["identity"]["Stable"],
        "paritySpell00001"
    );
    assert_eq!(published_spell["spell_rank"], 1);
    let imported_spell = &rank_one(matching)["known"][0];
    assert!(
        preview["sections"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|section| section["abilities"].as_array().unwrap())
            .any(
                |ability| ability["ability_key"] == imported_spell["ability_key"]
                    && ability["record_key"] == "spells:paritySpellDef01"
            )
    );

    export["build"]["abilities"]["con"] = json!(16);
    export["build"]["equipment"][0][1] = json!(4);
    export["build"]["spellCasters"][0]["prepared"][0]["list"] = json!(["Parity Barrage"]);
    let (status, changed) = fixture
        .json(
            Method::POST,
            preview_path,
            Some(json!({"json":export.to_string()})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["sheet"]["status"]["max_hp"]["value"], 23);
    assert_eq!(quantity(rope(&changed["sheet"])), "4");
    assert_eq!(spell_count(rank_one(&changed["sheet"]), "prepared"), 1);

    let (status, changed) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"include_character_sheet":true,"record_key":"paizo-pregens:atlasParity00002"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(quantity(rope(&changed["character_sheet"])), "6");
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
        .preview_pathbuilder_pc(&source, None, None)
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

#[tokio::test]
async fn skill_uncertainty_names_link_only_to_one_exact_checked_item() {
    fn boots(id: &str, name: &str, selector: &str) -> Value {
        json!({
            "_id":id, "type":"equipment", "name":name,
            "system":{
                "quantity":1,"usage":{"value":"wornshoes"},
                "traits":{"value":["invested"]},
                "equipped":{"invested":true},
                "identification":{"status":"identified"},
                "rules":[{"key":"FlatModifier","selector":selector,"type":"item","value":2}],
                "description":{"value":"<p>These boots help with the named check.</p>"}
            }
        })
    }
    fn uncertainty<'a>(sheet: &'a Value, skill: &str) -> &'a Value {
        sheet["sections"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|section| section["groups"].as_array().unwrap())
            .find(|group| group["kind"] == "skills")
            .unwrap()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["label"] == skill)
            .unwrap()["facts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|fact| fact["role"] == "sentence")
            .unwrap()
    }

    let rule = boots("skillBoots000001", "Fixture Daredevil Boots", "acrobatics");
    let actor = json!({
        "_id":"skillActor000001","type":"character","name":"Link Pregen",
        "system":{"details":{"level":{"value":5}},"abilities":{"dex":{"mod":4}},
            "skills":{"acrobatics":{"rank":0},"stealth":{"rank":0}}},
        "items":[rule.clone(),
            boots("skillBoots000002", "Twin Boots", "stealth"),
            boots("skillBoots000003", "Twin Boots", "stealth")]
    });
    let fixture = Fixture::with_reference_data(
        false,
        None,
        Some(true),
        16,
        vec![
            atlas_search::test_support::record("equipment-srd", "Item", rule),
            atlas_search::test_support::record("paizo-pregens", "Actor", actor),
        ],
    );
    let (status, response) = fixture
        .json(
            Method::POST,
            "/api/records/detail",
            Some(json!({"include_character_sheet":true,"record_key":"paizo-pregens:skillActor000001"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let sheet = &response["character_sheet"];
    let owned = uncertainty(sheet, "Acrobatics");
    assert_eq!(owned["value"], "Fixture Daredevil Boots");
    assert_eq!(
        owned["navigation"]["target"]["record_key"],
        "paizo-pregens:skillActor000001"
    );
    assert_eq!(
        owned["navigation"]["target"]["embedded_path"][0]["identity"],
        json!({"Stable":"skillBoots000001"})
    );
    assert_eq!(
        owned["navigation"]["artifact_generation"],
        response["artifact_generation"]
    );
    let twins = uncertainty(sheet, "Stealth");
    assert_eq!(twins["value"], "Twin Boots");
    assert!(twins.get("navigation").is_none());

    let source = json!({"success":true,"build":{
        "name":"Pathbuilder link", "level":5, "abilities":{"dex":18},
        "proficiencies":{"acrobatics":0},"feats":[],"specials":[],"spellCasters":[],
        "equipment":[["Fixture Daredevil Boots",1,"pack","Invested"]],
        "equipmentContainers":{"pack":{"containerName":"A Backpack"}},
        "mods":{"Acrobatics":{"Item Bonus":2,"Total modifier":99}}
    }});
    let (status, response) = fixture
        .json(
            Method::POST,
            "/api/characters/pathbuilder/preview",
            Some(json!({"json":source.to_string()})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let imported = uncertainty(&response["sheet"], "Acrobatics");
    assert_eq!(imported["value"], "Fixture Daredevil Boots");
    assert_eq!(
        imported["label"],
        "Atlas couldn’t confirm if the character equipped"
    );
    assert_eq!(
        imported["navigation"]["target"]["record_key"],
        "equipment-srd:skillBoots000001"
    );
    assert_eq!(imported["navigation"]["target"]["embedded_path"], json!([]));
    assert_eq!(
        imported["navigation"]["artifact_generation"],
        response["artifact_generation"]
    );
    let (status, saved) = fixture
        .json(
            Method::POST,
            "/api/characters/pathbuilder",
            Some(json!({
                "json":source.to_string(),"request_id":"save-equipment-link",
                "expected_artifact_generation":response["artifact_generation"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, saved_sheet) = fixture
        .json(
            Method::GET,
            &format!(
                "/api/characters/{}/sheet",
                saved["character_key"].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved_sheet}");
    assert_eq!(uncertainty(&saved_sheet["sheet"], "Acrobatics"), imported);
}
