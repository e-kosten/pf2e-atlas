use super::{ACTOR, Fixture, Method, StatusCode, json};

#[tokio::test]
async fn reviewed_additions_require_both_guards_and_replay_the_original_commit() {
    let fixture = Fixture::new();
    let (key, _) = fixture.seed_ambush();
    let snapshot = fixture.service.encounter(&key).unwrap();
    let input = json!({"record_ref":ACTOR,"quantity":2});
    let (path, comparison) = fixture.review_addition("ambush", input.clone()).await;
    assert_eq!(comparison["encounter_key"], key);
    assert_eq!(comparison["record_key"], ACTOR);
    assert_eq!(comparison["revision"], snapshot.revision);
    assert!(comparison["projected"].get("addition_generation").is_none());
    assert_eq!(
        comparison["projected"]["opposition"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let generation = comparison["artifact_generation"].as_str().unwrap();
    let destination = format!("/api/encounters/{key}");
    for (revision, source, expected) in [
        (snapshot.revision + 1, generation, "encounter_turn_conflict"),
        (snapshot.revision, "replaced", "artifact_generation_changed"),
    ] {
        let (status,error)=fixture.json(Method::POST,&format!("{destination}/addition-context"),Some(json!({
            "expected_revision":revision,"expected_artifact_generation":source,"addition":input
        }))).await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["code"], expected);
    }
    let old_preview =
        json!({"expected_revision":snapshot.revision,"reference":{},"addition":input});
    let (status, _) = fixture
        .json(
            Method::POST,
            &format!("{destination}/difficulty/preview"),
            Some(old_preview),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut command = input;
    command["request_id"] = json!("reviewed");
    for query in [
        String::new(),
        format!("?expected_revision={}", snapshot.revision),
        format!("?expected_artifact_generation={generation}"),
    ] {
        let (status, error) = fixture
            .json(
                Method::POST,
                &format!("{destination}/participants/record{query}"),
                Some(command.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    }
    for (stale, code) in [
        (
            path.replace(generation, "replaced"),
            "artifact_generation_changed",
        ),
        (
            path.replace(
                &format!("expected_revision={}", snapshot.revision),
                "expected_revision=0",
            ),
            "encounter_turn_conflict",
        ),
    ] {
        let (status, error) = fixture
            .json(Method::POST, &stale, Some(command.clone()))
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["code"], code);
    }
    assert_eq!(fixture.service.encounter(&key).unwrap(), snapshot);
    for _ in 0..2 {
        let (status, receipt) = fixture
            .json(Method::POST, &path, Some(command.clone()))
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
        assert_eq!(receipt["encounter_key"], key);
    }
    assert_eq!(
        fixture.service.encounter(&key).unwrap().participants.len(),
        3
    );
}

#[tokio::test]
async fn dependent_reads_guard_the_canonical_roster_and_linked_reference() {
    let fixture = Fixture::new();
    let (key, pc) = fixture.seed_ambush();
    let (path, _) = fixture
        .review_addition(&key, json!({"record_ref":ACTOR,"quantity":1}))
        .await;
    let (status, body) = fixture
        .json(
            Method::POST,
            &path,
            Some(json!({"record_ref":ACTOR,"quantity":1,"request_id":"linked-npc"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let view = fixture.service.encounter(&key).unwrap();
    let actor = &view
        .participants
        .iter()
        .find(|p| p.record_key.is_some())
        .unwrap()
        .participant_key;
    let generation = view.artifact_generation.as_deref().unwrap();
    let revision = view.revision;
    for relative in [
        format!("participants/{actor}/condition-definitions?"),
        format!("condition-lifecycle-actions?participant_key={actor}&"),
        format!("persistent-review?participant_key={actor}&"),
        "condition-consequences?".into(),
        "hp-lifecycle?".into(),
    ] {
        let linked = relative.contains(actor);
        let path = format!("/api/encounters/{key}/{relative}");
        let source = if linked {
            format!("&expected_artifact_generation={generation}")
        } else {
            String::new()
        };
        for stale in [
            format!("{path}expected_revision=0{source}"),
            format!("/api/encounters/ambush/{relative}expected_revision={revision}{source}"),
        ] {
            let (status, error) = fixture.json(Method::GET, &stale, None).await;
            assert_eq!(status, StatusCode::CONFLICT, "{stale} {error}");
            assert_eq!(error["code"], "encounter_turn_conflict");
        }
        let current = format!("{path}expected_revision={revision}");
        if linked {
            for stale in [
                current.clone(),
                format!("{current}&expected_artifact_generation=stale"),
            ] {
                let (status, error) = fixture.json(Method::GET, &stale, None).await;
                assert_eq!(status, StatusCode::CONFLICT, "{stale} {error}");
                assert_eq!(error["code"], "artifact_generation_changed");
            }
        }
        let (status, result) = fixture
            .json(Method::GET, &format!("{current}{source}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{current} {result}");
        if relative.starts_with("persistent-review") {
            assert!(
                result["damage_types"]
                    .as_array()
                    .is_some_and(|kinds| !kinds.is_empty())
            );
        }
    }
    let (status,result)=fixture.json(Method::GET,&format!("/api/encounters/{key}/participants/{pc}/condition-definitions?expected_revision={revision}"),None).await;
    assert_eq!(status, StatusCode::OK, "{result}");
}
