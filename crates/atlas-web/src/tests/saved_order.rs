use super::{ACTION, Fixture, Method, SECOND_ACTION, StatusCode, json};

#[tokio::test]
async fn restored_order_is_visible_before_any_edit_without_exposing_the_integers() {
    let fixture = Fixture::new();
    let list = fixture.seed_research();
    fixture
        .service
        .add_saved_list_item(
            &list,
            atlas_app_model::AddSavedListItemRequest {
                record_ref: SECOND_ACTION.into(),
                note: None,
            },
        )
        .unwrap();
    let (key, actor) = fixture.seed_ambush();
    let workspace =
        atlas_runtime::initialize_workspace(fixture._directory.path().join("workspace.sqlite"))
            .unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let db = write.connection();
    db.execute(
        "UPDATE saved_list_items SET position=CASE WHEN position=1 THEN ?1 ELSE ?2 END",
        [i64::MIN, i64::MAX],
    )
    .unwrap();
    db.execute(
        "UPDATE encounter_participants SET position=?1,initiative_order=?2",
        [1_i64 << 53, i64::MAX - 1],
    )
    .unwrap();
    write.commit().unwrap();

    let (status, header) = fixture
        .json(Method::GET, &format!("/api/lists/{list}/header"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header["item_count"], 2);
    for (request, expected) in [
        (json!({}), vec![ACTION, SECOND_ACTION]),
        (
            json!({"filter":{"kind":"set_match","clause_id":"fire","field":"traits","op":"includes_any","values":["fire"]}}),
            vec![ACTION],
        ),
    ] {
        let (status, detail) = fixture
            .json(
                Method::POST,
                &format!("/api/lists/{list}/filter"),
                Some(request),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        let items = detail["items"].as_array().unwrap();
        assert_eq!(
            items
                .iter()
                .map(|row| row["record_key"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(items.iter().all(|row| row.get("position").is_none()));
        assert_eq!(items[0]["note"], "fixture note");
    }
    let (status, detail) = fixture
        .json(Method::GET, &format!("/api/encounters/{key}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let participant = &detail["participants"][0];
    assert_eq!(participant["participant_key"], actor);
    assert_eq!(participant["initiative"], 15);
    assert!(participant.get("position").is_none());
    assert!(participant.get("initiative_order").is_none());
}
