use super::*;

#[tokio::test]
async fn draft_quantity_and_scenario_inputs_match_the_commit_contract() {
    let fixture = Fixture::new();
    let generation = fixture.service.readiness().artifact_generation.unwrap();
    for (case, (quantity, scenario, status)) in [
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
    ]
    .into_iter()
    .enumerate()
    {
        let mut addition =
            json!({"record_ref":ACTOR, "quantity":quantity, "creature_scenario":scenario});
        let (preview, body) = fixture
            .json(
                Method::POST,
                "/api/encounter-drafts/preview",
                Some(addition.clone()),
            )
            .await;
        assert_eq!(preview, status, "preview {addition}: {body}");
        addition["request_id"] = json!(format!("draft-{case}"));
        let request = json!({"name": format!("Draft {case}"), "expected_artifact_generation":generation, "addition":addition});
        let (saved, body) = fixture
            .json(Method::POST, "/api/encounter-drafts/create", Some(request))
            .await;
        assert_eq!(saved, status, "commit case {case}: {body}");
    }
}

#[tokio::test]
async fn draft_preview_can_be_abandoned_or_committed_once() {
    let fixture = Fixture::new();
    let directory = async || {
        let (status, body) = fixture.json(Method::GET, "/api/encounters", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    };
    let initial = directory().await;
    assert_eq!(initial["encounters"], json!([]));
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
    assert_eq!(initial, directory().await);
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
    let (status, deleted) = fixture.json(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    let (status, historical) = fixture
        .json(Method::POST, "/api/encounter-drafts/create", Some(request))
        .await;
    assert_eq!(status, StatusCode::OK, "{historical}");
    assert_eq!(historical["available"], false);
    assert_eq!(historical["encounter_key"], first["encounter_key"]);
    assert_eq!(initial, directory().await);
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
        .json(
            Method::GET,
            &format!("/api/encounters/{ambush_key}/participants/{kyra_key}/condition-definitions"),
            None,
        )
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
            &fixture
                .review_addition(&ambush_key, json!({"record_ref":ACTOR,"quantity":2}))
                .await
                .0,
            Some(json!({"request_id":"add-actor","record_ref":ACTOR,"quantity":2,"initiative":18})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
    let other = fixture.seed_pc(&ambush_key, "Valeros", 30, 25, 20);
    let participant_path = format!("{path}/participants/{kyra_key}");
    let detail = fixture.service.encounter(&ambush_key).unwrap();
    let request = participant_edit(
        detail
            .participants
            .iter()
            .find(|p| p.participant_key == kyra_key)
            .unwrap(),
        "Renamed Kyra",
    );
    let (status, body) = fixture
        .json(Method::PATCH, &participant_path, Some(request))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, receipt);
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
    let catalog = fixture
        .service
        .participant_encounter_condition_definitions(&ambush_key, &kyra_key, Default::default())
        .unwrap();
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
        assert_eq!(edited.note.as_deref(), Some("observed"));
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
    let spent = fixture.service.encounter(&ambush_key).unwrap();
    let resources = spent.participants[0].turn_resources.as_ref().unwrap();
    assert_eq!(resources.reactions_remaining, Some(0));
    assert_eq!(resources.regular_remaining, Some(3));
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
    let after = fixture.service.encounter("ambush").unwrap();
    assert_eq!(after.participants[0].current_hp, Some(8));
    request["request_id"] = json!("numeric-amount");
    request["expected_revision"] = json!(after.participants[0].revision);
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
    assert_eq!(
        preparation["recovery_draft"].get("roll"),
        Some(&Value::Null)
    );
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
    let after = fixture.service.encounter("ambush").unwrap();
    assert_eq!(after.participants[0].current_hp, Some(16));
}

#[tokio::test]
async fn encounter_embedded_reading_checks_the_participant_and_revision() {
    let fixture = Fixture::new();
    let (ambush_key, kyra_key) = fixture.seed_ambush();
    let path = format!("/api/encounters/{ambush_key}");
    let (status, body) = fixture
        .json(
            Method::POST,
            &fixture
                .review_addition(&ambush_key, json!({"record_ref":ACTOR,"quantity":1}))
                .await
                .0,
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
            &fixture
                .review_addition(&ambush_key, json!({"record_ref":caster,"quantity":2}))
                .await
                .0,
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
