use super::{Body, Fixture, Method, Request, ServiceExt, StatusCode, json};
use crate::compatibility::{CONTRACT, HEADER};

#[tokio::test]
async fn retired_and_mixed_pc_inputs_never_create_a_character_participant_or_receipt() {
    let fixture = Fixture::new();
    let (encounter, _) = fixture.seed_ambush();
    let route = format!("/api/encounters/{encounter}/participants");
    let before = fixture.service.encounter(&encounter).unwrap();
    let characters = fixture.service.characters().unwrap();
    let parties = fixture.service.parties().unwrap();
    let source = json!({"kind":"manual","name":"New PC","level":3,"max_hp":17});
    let valid = json!({"request_id":"pc-same-id","expected_encounter_revision":before.revision,"source":source});
    let router = fixture.router();
    for paired in [false, true] {
        for (path, change) in [
            (
                "manual",
                json!({"display_name":"Unlinked","max_hp":20,"current_hp":10}),
            ),
            (
                "character",
                json!({"party":{"party_key":"unknown","expected_revision":0}}),
            ),
            ("character", json!({"party":null})),
            (
                "character",
                json!({"source":{"kind":"pathbuilder","json":"{}","expected_artifact_generation":"old"}}),
            ),
            (
                "character",
                json!({"source":{"kind":"manual","name":"New PC","character_key":"pc"}}),
            ),
            (
                "character",
                json!({"source":{"kind":"existing","character_key":"pc","expected_character_revision":0,"name":"New PC"}}),
            ),
            (
                "character",
                json!({"source":{"kind":"existing","character_key":"pc"}}),
            ),
            ("character", json!({"expected_encounter_revision":null})),
        ] {
            let mut payload = if path == "manual" {
                json!({})
            } else {
                valid.clone()
            };
            payload
                .as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            let mut request = Request::builder()
                .method(Method::POST)
                .uri(format!("{route}/{path}"))
                .header("content-type", "application/json");
            if paired {
                request = request.header(HEADER, CONTRACT);
            }
            let response = router
                .clone()
                .oneshot(request.body(Body::from(payload.to_string())).unwrap())
                .await
                .unwrap();
            if path == "manual" {
                assert!(matches!(
                    response.status(),
                    StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
                ));
            } else {
                assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{payload}");
            }
        }
    }
    assert_eq!(fixture.service.encounter(&encounter).unwrap(), before);
    assert_eq!(fixture.service.characters().unwrap(), characters);
    assert_eq!(fixture.service.parties().unwrap(), parties);
    let path = format!("{route}/character");
    let (status, result) = fixture.json(Method::POST, &path, Some(valid.clone())).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(result["available"], true);
    assert_eq!(
        fixture.json(Method::POST, &path, Some(valid)).await.1,
        result
    );
    assert_eq!(
        fixture
            .service
            .encounter(&encounter)
            .unwrap()
            .participants
            .len(),
        before.participants.len() + 1
    );
    assert_eq!(
        fixture.service.characters().unwrap().characters.len(),
        characters.characters.len() + 1
    );
}
