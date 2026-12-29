use crate::{executor::RetrievalExecutor, test_support::*};
use atlas_app_model::*;
use atlas_search::test_support::{prepare_source_fixture, record};
use serde_json::json;

const ACTOR: &str = "actors:testCreature1000";
fn request(generation: &str, selection: EmbeddedReadingSelection) -> EmbeddedReadingRequest {
    EmbeddedReadingRequest {
        include_section_rendering: false,
        parent: EmbeddedReadingParent {
            record_key: ACTOR.into(),
        },
        artifact_generation: generation.into(),
        selection,
    }
}

fn activity_address(navigation: &RecordNavigationView) -> EmbeddedActivityAddress {
    let [owner] = navigation.owners.as_slice() else {
        panic!("immediate owner")
    };
    EmbeddedActivityAddress {
        record_key: navigation.record_key.clone(),
        owner: owner.clone(),
        source_fingerprint: navigation.source_fingerprint.clone(),
    }
}

#[test]
fn finite_batches_decode_once_and_direct_late_targets_skip_predecessors() {
    let children: Vec<_> = (0..600).map(|i| json!({"type":"action","name":format!("Ability {i}"),"system":{"description":{"value":format!("<p>Owned {i} @UUID[Compendium.pf2e.actions.Item.testAction100000]</p>")}}})).collect();
    let source =
        json!({"_id":"testCreature1000","type":"npc","name":"Large actor","items":children});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("actors", "Actor", source.clone()),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"testAction100000","type":"action","name":"Target"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let RecordBodyView::Creature(actor) = &detail.presentation.body else {
        panic!("actor")
    };
    let last = actor.activities.value.as_ref().unwrap()[599]
        .navigation
        .clone();
    let first = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Abilities {
                group: None,
                cursor: None,
                target: None,
            },
        ))
        .unwrap();
    let metrics = f.worker.last_read_metrics();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    assert!(metrics.sql_statements <= 6, "{metrics:?}");
    assert_eq!(
        (first.total, first.start, first.end, first.entries.len()),
        (600, 0, 32, 32)
    );
    assert!(
        first
            .entries
            .iter()
            .flat_map(|entry| &entry.content)
            .all(|field| field.section_rendering.is_none())
    );
    let mut annotated_request = request(
        &detail.artifact_generation,
        EmbeddedReadingSelection::Activity {
            address: activity_address(&last),
        },
    );
    annotated_request.include_section_rendering = true;
    let annotated = f.worker.embedded_reading(annotated_request).unwrap();
    assert!(annotated.entries[0].content.iter().any(|field| {
        field
            .section_rendering
            .as_ref()
            .is_some_and(|rendering| rendering.html.contains("data-atlas-source-section"))
    }));
    assert!(first.previous.is_none());
    assert_eq!(first.next.as_ref().unwrap().offset, 32);
    for entry in &first.entries {
        assert_eq!(entry.relationships.len(), 1);
        assert_eq!(entry.relationships[0].ordinal, 0);
        assert_eq!(
            entry.relationships[0].source.owners,
            entry.navigation.owners
        );
        assert_eq!(
            entry.relationships[0].source_navigation.owners,
            entry.navigation.owners
        );
    }
    let late = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Abilities {
                group: None,
                cursor: None,
                target: Some(activity_address(&last)),
            },
        ))
        .unwrap();
    let metrics = f.worker.last_read_metrics();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    assert_eq!((late.start, late.end, late.entries.len()), (576, 600, 24));
    assert_eq!(late.entries.last().unwrap().navigation, last);
    assert_eq!(late.previous.unwrap().offset, 544);
    assert!(late.next.is_none());
    for generation in ["old", ""] {
        let error = f
            .worker
            .embedded_reading(request(
                generation,
                EmbeddedReadingSelection::Abilities {
                    group: None,
                    cursor: first.next.clone(),
                    target: None,
                },
            ))
            .unwrap_err()
            .into_app_error();
        assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
        assert_eq!(
            error.recoverable_action,
            Some(AppRecoverableAction::ReloadRecord)
        );
        assert_eq!(
            error.details,
            Some(json!({
                "expected_artifact_generation": generation,
                "actual_artifact_generation": detail.artifact_generation,
            }))
        );
    }
    let mut stale = last;
    stale.source_fingerprint = None;
    assert!(
        f.worker
            .embedded_reading(request(
                &detail.artifact_generation,
                EmbeddedReadingSelection::Activity {
                    address: activity_address(&stale)
                }
            ))
            .unwrap_err()
            .to_string()
            .contains("snapshot-local")
    );
    assert!(
        f.worker
            .embedded_reading(request(
                &detail.artifact_generation,
                EmbeddedReadingSelection::Abilities {
                    group: None,
                    cursor: Some(EmbeddedReadingCursor {
                        artifact_generation: detail.artifact_generation.clone(),
                        offset: 600
                    }),
                    target: None
                }
            ))
            .is_err()
    );
}

#[test]
fn heavy_reference_fields_are_explicitly_bounded_without_breaking_other_fields() {
    let heavy = "@UUID[Compendium.pf2e.actions.Item.testAction100000] ".repeat(1025);
    let source = json!({"_id":"testCreature1000","type":"npc","name":"Heavy actor","system":{"details":{"publicNotes":heavy}},"items":[{"_id":"heavy00000000000","type":"action","name":"Heavy","system":{"description":{"value":heavy}}},{"_id":"light00000000000","type":"action","name":"Light","system":{"description":{"value":"<p>@UUID[Compendium.pf2e.actions.Item.testAction100000]</p>"}}}]});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("actors", "Actor", source.clone()),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"testAction100000","type":"action","name":"Target"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    assert!(
        detail
            .presentation
            .content
            .iter()
            .any(|field| matches!(&field.body, PreparedFieldBodyView::Bounded { .. }))
    );
    assert!(detail.relationships_truncated);
    let root = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::ActorContent,
        ))
        .unwrap();
    assert!(
        root.entries[0]
            .content
            .iter()
            .any(|field| matches!(&field.body, PreparedFieldBodyView::Bounded { .. }))
    );
    assert!(root.entries[0].relationships.is_empty());
    let reading = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Abilities {
                group: None,
                cursor: None,
                target: None,
            },
        ))
        .unwrap();
    assert!(matches!(
        reading.entries[0].content[0].body,
        PreparedFieldBodyView::Bounded { .. }
    ));
    assert!(reading.entries[0].relationships.is_empty());
    assert!(matches!(
        reading.entries[1].content[0].body,
        PreparedFieldBodyView::Html { .. }
    ));
    assert_eq!(reading.entries[1].relationships.len(), 1);
}

#[test]
fn requested_strike_content_has_no_baseline_activity_facts_in_response() {
    let f = fixture_worker();
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let RecordBodyView::Creature(actor) = &detail.presentation.body else {
        panic!("actor")
    };
    let strike = actor
        .activities
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|a| a.kind == ActorActivityKindView::Strike)
        .unwrap();
    let reading = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Activity {
                address: activity_address(&strike.navigation),
            },
        ))
        .unwrap();
    assert_eq!(reading.entries.len(), 1);
    assert!(reading.previous.is_none() && reading.next.is_none());
    assert!(
        serde_json::to_string(&reading)
            .unwrap()
            .contains("Claw prose")
    );
    let entry = serde_json::to_value(&reading.entries[0]).unwrap();
    assert!(entry.get("attack").is_none() && entry.get("presentation").is_none());
}

#[test]
fn attributed_content_refuses_more_than_256_fields_and_missing_cache_has_no_prose_fallback() {
    use atlas_domain::RecordKey;
    use atlas_record::source_content::SourceContentLocator;
    let (retrieval, _artifact) = fixture_retrieval().unwrap();
    let key = RecordKey::parse(ACTOR).unwrap();
    let locator = SourceContentLocator {
        record: key.clone(),
        owners: vec![],
        field: "/system/details/publicNotes".into(),
    };
    assert!(
        retrieval
            .read_attributed_content(&vec![locator; 257])
            .unwrap_err()
            .to_string()
            .contains("256")
    );
    let detail = retrieval
        .get_record(atlas_search::GetRecordRequest {
            record_key: &key,
            selected_content: &[],
        })
        .unwrap()
        .unwrap();
    let selections = detail.source.node_at(&[]).unwrap().content_selections();
    let selected: Vec<_> = selections
        .into_iter()
        .filter(|selection| selection.field == "/system/details/publicNotes")
        .collect();
    assert!(!selected.is_empty());
    let error = crate::prepared_content::prepared_fields(
        &key,
        &[],
        &selected,
        &[],
        &[],
        retrieval.artifact_context().audience,
        &crate::prepared_content::PreparedContentContext::source(
            &retrieval,
            &detail.source,
            &[],
            None,
        ),
    )
    .unwrap_err();
    assert!(error.to_string().contains("no prepared outcome"));
}

#[test]
fn table_reading_batches_complete_text_and_checked_result_links() {
    let rows: Vec<_> = (0..34)
        .map(|i| {
            json!({
                "_id":format!("result{i:010}"), "type":"document", "range":[i+1,i+1],
                "description":format!("<p>Complete result {i}</p>"),
                "documentUuid":"Compendium.pf2e.items.Item.item000000000000"
            })
        })
        .collect();
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "tables",
                        "RollTable",
                        json!({"_id":"table00000000000","name":"Table","formula":"1d100","results":rows}),
                    ),
                    record(
                        "items",
                        "Item",
                        json!({"_id":"item000000000000","name":"Target","type":"equipment"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = fixture
        .worker
        .record_detail("tables:table00000000000")
        .unwrap();
    let mut request = EmbeddedReadingRequest {
        include_section_rendering: false,
        parent: EmbeddedReadingParent {
            record_key: detail.selected.record_key,
        },
        artifact_generation: detail.artifact_generation,
        selection: EmbeddedReadingSelection::TableResults { cursor: None },
    };
    let first = fixture.worker.embedded_reading(request.clone()).unwrap();
    assert_eq!(first.entries.len(), 32);
    assert_eq!(first.total, 34);
    for (index, entry) in first.entries.iter().enumerate() {
        assert!(entry.content.iter().any(|field| matches!(&field.body, PreparedFieldBodyView::Html { html, .. } if html == &format!("<p>Complete result {index}</p>"))));
    }
    assert!(first.entries[0].relationships.iter().any(|edge| {
        edge.kind == "TableResult"
            && edge
                .destination
                .record_target()
                .is_some_and(|target| target.record_key == "items:item000000000000")
    }));
    let metrics = fixture.worker.last_read_metrics();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    request.selection = EmbeddedReadingSelection::TableResults { cursor: first.next };
    let next = fixture.worker.embedded_reading(request.clone()).unwrap();
    assert_eq!(next.entries.len(), 2);
    assert!(next.next.is_none());
    assert_eq!((next.start, next.end), (32, 34));
    for (index, entry) in next.entries.iter().enumerate() {
        assert!(entry.content.iter().any(|field| matches!(&field.body, PreparedFieldBodyView::Html { html, .. } if html == &format!("<p>Complete result {}</p>", index + 32))));
    }
    let identities = first
        .entries
        .iter()
        .chain(&next.entries)
        .map(|entry| &entry.navigation)
        .collect::<Vec<_>>();
    for (index, identity) in identities.iter().enumerate() {
        assert!(!identities[..index].contains(identity));
    }
    request.artifact_generation = "stale".into();
    assert!(fixture.worker.embedded_reading(request).is_err());
}

#[test]
fn embedded_feat_prerequisites_keep_addresses_links_and_unavailable_members() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"testCreature1000","type":"npc","name":"Owner","items":[{"_id":"testFeat10000000","type":"feat","name":"Local feat","system":{"prerequisites":{"value":[{"value":"@UUID[Compendium.pf2e.actions.Item.testAction100000]{Target}"},{}]}}}]}),
                    ),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"testAction100000","type":"action","name":"Target"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let batch = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Abilities {
                group: None,
                cursor: None,
                target: None,
            },
        ))
        .unwrap();
    assert_eq!(batch.entries.len(), 1);
    let entry = &batch.entries[0];
    let fields: Vec<_> = entry
        .content
        .iter()
        .filter(|f| f.role == "prerequisite")
        .collect();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].locator.owners, entry.navigation.owners);
    assert_eq!(
        fields[0].locator.field,
        "/system/prerequisites/value/0/value"
    );
    assert_eq!(
        serde_json::to_value(&fields[0].locator).unwrap(),
        json!({
            "record": ACTOR,
            "embedded_path": [{"collection":"/items", "identity":{"Stable":"testFeat10000000"}}],
            "field": "/system/prerequisites/value/0/value",
        })
    );
    assert!(matches!(
        fields[1].body,
        PreparedFieldBodyView::Unavailable {
            state: atlas_domain::QueryFieldState::Missing
        }
    ));
    assert!(entry.relationships.iter().any(|r| {
        r.source.owners == entry.navigation.owners
            && r.source.field == fields[0].locator.field
            && r.destination
                .record_target()
                .is_some_and(|t| t.record_key == "actions:testAction100000")
    }));
}

#[test]
fn ability_groups_filter_before_paging_and_target_the_same_source_identity() {
    let children: Vec<_> = (0..100)
        .map(|i| {
            json!({
                "type":"action", "name":format!("Ability {i}"),
                "system":{"actionType":{"value":if i % 2 == 0 {"passive"} else {"action"}},
                  "category":"defensive", "description":{"value":format!("<p>Owned {i}</p>")}}
            })
        })
        .collect();
    let source =
        json!({"_id":"testCreature1000","type":"npc","name":"Grouped actor","items":children});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![record("actors", "Actor", source.clone())],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let RecordBodyView::Creature(actor) = &detail.presentation.body else {
        panic!("actor")
    };
    let activities = actor.activities.value.as_ref().unwrap();
    assert_eq!(
        activities[0].title, "Ability 0",
        "reading groups cannot reorder source-indexed runtime facts"
    );
    assert_eq!(activities[1].title, "Ability 1");
    let read = |cursor, target| {
        f.worker
            .embedded_reading(request(
                &detail.artifact_generation,
                EmbeddedReadingSelection::Abilities {
                    group: Some(ActorAbilityGroupView::Primary),
                    cursor,
                    target,
                },
            ))
            .unwrap()
    };
    let first = read(None, None);
    assert_eq!((first.total, first.start, first.end), (50, 0, 32));
    assert_eq!(first.entries[0].navigation, activities[1].navigation);
    assert_eq!(first.entries[31].navigation, activities[63].navigation);
    let next = read(first.next, None);
    assert_eq!((next.start, next.end), (32, 50));
    assert_eq!(
        next.entries.last().unwrap().navigation,
        activities[99].navigation
    );
    let target = read(None, Some(activity_address(&activities[99].navigation)));
    let single = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Activity {
                address: activity_address(&activities[99].navigation),
            },
        ))
        .unwrap();
    assert_eq!(single.entries[0].navigation, activities[99].navigation);
    let metrics = f.worker.last_read_metrics();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    assert_eq!(target.start, 32);
    assert_eq!(
        target.entries.last().unwrap().navigation,
        activities[99].navigation
    );
    assert!(
        f.worker
            .embedded_reading(request(
                &detail.artifact_generation,
                EmbeddedReadingSelection::Abilities {
                    group: Some(ActorAbilityGroupView::Supporting),
                    cursor: None,
                    target: Some(activity_address(&activities[99].navigation))
                }
            ))
            .is_err()
    );
}

#[test]
fn hazard_free_actions_and_reactions_share_exact_bounded_activation_reading() {
    let source = json!({"_id":"testCreature1000","type":"hazard","name":"Complex hazard",
    "items":[
        {"_id":"hazardFree1000000","type":"action","name":"Free activation","system":{"actionType":{"value":"free"},"description":{"value":"<p>Initial free effect</p>"}}},
        {"_id":"hazardAct10000000","type":"action","name":"Routine action","system":{"actionType":{"value":"action"},"actions":{"value":1},"description":{"value":"<p>Routine action effect</p>"}}},
        {"_id":"hazardReact10000","type":"action","name":"Reaction activation","system":{"actionType":{"value":"reaction"},"description":{"value":"<p>Reaction trigger and effect</p>"}}}
    ]});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![record("actors", "Actor", source.clone())],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let RecordBodyView::Hazard(hazard) = &detail.presentation.body else {
        panic!("hazard")
    };
    let activities = hazard.actor.activities.value.as_ref().unwrap();
    assert_eq!(
        activities
            .iter()
            .map(|a| a.ability_group)
            .collect::<Vec<_>>(),
        vec![
            Some(ActorAbilityGroupView::Activation),
            Some(ActorAbilityGroupView::Primary),
            Some(ActorAbilityGroupView::Activation)
        ]
    );
    let reading = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::Abilities {
                group: Some(ActorAbilityGroupView::Activation),
                cursor: None,
                target: None,
            },
        ))
        .unwrap();
    assert_eq!(reading.total, 2);
    assert_eq!(
        reading
            .entries
            .iter()
            .map(|e| &e.navigation)
            .collect::<Vec<_>>(),
        vec![&activities[0].navigation, &activities[2].navigation]
    );
    let selected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: ACTOR.into(),
            owners: activities[0].navigation.owners.clone(),
            spell_rank: None,
            fields: vec![],
            passage: None,
            source_fingerprint: activities[0].navigation.source_fingerprint.clone(),
        })
        .unwrap();
    let RecordBodyView::Activity(selected) = selected.presentation.body else {
        panic!("selected activity")
    };
    assert_eq!(
        selected.ability_group,
        Some(ActorAbilityGroupView::Activation)
    );
}

#[test]
fn actor_root_text_is_bounded_attributed_and_independent_of_owned_items() {
    let source = json!({"_id":"testCreature1000","type":"hazard","name":"Pillar",
    "system":{"details":{
        "description":"<p>Complete operating rules @UUID[Compendium.pf2e.actions.Item.testAction100000]</p>",
        "disable":"<p>Disable the pillar</p>","routine":"<p>Three strikes</p>",
        "reset":"<p>Reset after a minute</p>"
    }}});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("actors", "Actor", source.clone()),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"testAction100000","type":"action","name":"Target"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let reading = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::ActorContent,
        ))
        .unwrap();
    assert_eq!(reading.availability, atlas_domain::QueryFieldState::Value);
    assert_eq!((reading.total, reading.start, reading.end), (1, 0, 1));
    assert!(reading.next.is_none() && reading.previous.is_none());
    let entry = &reading.entries[0];
    assert!(entry.navigation.owners.is_empty());
    let roles: Vec<_> = entry
        .content
        .iter()
        .map(|field| field.role.as_str())
        .collect();
    assert_eq!(roles, ["description", "disable", "routine", "reset"]);
    assert!(
        entry
            .content
            .iter()
            .all(|field| field.locator.owners.is_empty())
    );
    assert_eq!(entry.relationships.len(), 1);
    assert!(entry.relationships[0].source.owners.is_empty());
    assert_eq!(
        entry.relationships[0].source.field,
        "/system/details/description"
    );
    let metrics = f.worker.last_read_metrics();
    assert_eq!(
        (
            metrics.source_body_decodes,
            metrics.prepared_content_batches
        ),
        (1, 1)
    );
    assert!(metrics.sql_statements <= 6, "{metrics:?}");
    let stale = request("stale", EmbeddedReadingSelection::ActorContent);
    assert_eq!(
        f.worker
            .embedded_reading(stale.clone())
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::ArtifactGenerationChanged
    );
    let mut invalid = serde_json::to_value(request(
        &detail.artifact_generation,
        EmbeddedReadingSelection::ActorContent,
    ))
    .unwrap();
    invalid["parent"]["field"] = json!("/system/details/routine");
    assert!(serde_json::from_value::<EmbeddedReadingRequest>(invalid).is_err());
}

#[test]
fn actor_root_text_uses_existing_visibility_and_keeps_plain_blurb() {
    let source = json!({"_id":"testCreature1000","type":"npc","name":"Reader",
        "system":{"details":{"publicNotes":"<p>Public lore</p>","privateNotes":"<p>Private lore</p>","blurb":"Authored summary"}}});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![record("actors", "Actor", source.clone())],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let reading = f
        .worker
        .embedded_reading(request(
            &detail.artifact_generation,
            EmbeddedReadingSelection::ActorContent,
        ))
        .unwrap();
    // The same admitted prepared selection and audience policy owns both surfaces.
    let expected: Vec<_> = detail
        .presentation
        .content
        .into_iter()
        .filter(|f| {
            f.role != "name"
                && !matches!(
                    f.body,
                    PreparedFieldBodyView::Unavailable {
                        state: atlas_domain::QueryFieldState::Missing
                            | atlas_domain::QueryFieldState::NotApplicable
                    }
                )
        })
        .collect();
    assert_eq!(reading.entries[0].content, expected);
    assert!(reading.entries[0].content.iter().any(|field| matches!(&field.body, PreparedFieldBodyView::Plain { text } if text == "Authored summary")));
}
