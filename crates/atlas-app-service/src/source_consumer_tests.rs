use crate::{executor::RetrievalExecutor, test_support::*};
use atlas_app_model::*;
use atlas_search::test_support::{open_source_fixture, prepare_source_fixture, record};
use serde_json::json;

const ACTOR: &str = "actors:testCreature1000";

#[test]
fn standard_record_reads_skip_family_verification_and_exact_fields_keep_only_the_requested_content()
{
    let fixture =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 16, || {
            let records = [
            ("X345VfEx9DZwO47G", "Alloy Orb (Low-Grade)"),
            ("OOli8iQmLZoMOoG0", "Alloy Orb (Standard-Grade)"),
            ("tTrJnXJYt15arH6G", "Alloy Orb (Exquisite Standard-Grade)"),
            ("s0DffbZbYlav3mu1", "Alloy Orb (High-Grade)"),
            ("ECjche2BfpWHZ3vU", "Alloy Orb (Exquisite High-Grade)"),
        ].into_iter().map(|(id, name)| record("equipment-srd", "Item", json!({
            "_id":id, "name":name, "type":"consumable", "system":{
                "category":"other", "level":{"value":3}, "description":{"value":"<p>Orb rules.</p>"}
            }
        }))).collect();
            Ok(prepare_source_fixture(records, false)?)
        }));
    let mut request: RecordDetailRequest = serde_json::from_value(json!({
        "record_key":"equipment-srd:X345VfEx9DZwO47G"
    }))
    .unwrap();
    let (full, _) = fixture
        .worker
        .record_read_at(request.clone(), crate::RecordReadDetail::Full, vec![])
        .unwrap();
    assert_eq!(full.equipment_family.unwrap().id, "alloy-orb");
    assert_eq!(fixture.worker.last_read_metrics().source_body_decodes, 5);
    for detail in [
        crate::RecordReadDetail::Standard {
            include_grants: true,
        },
        crate::RecordReadDetail::Standard {
            include_grants: false,
        },
        crate::RecordReadDetail::Full,
    ] {
        if matches!(detail, crate::RecordReadDetail::Full) {
            request.fields = vec!["/system/description/value".into()];
        }
        let (reading, _) = fixture
            .worker
            .record_read_at(request.clone(), detail, vec![])
            .unwrap();
        assert_eq!(fixture.worker.last_read_metrics().source_body_decodes, 1);
        assert!(reading.equipment_family.is_none());
        if !request.fields.is_empty() {
            assert_eq!(reading.presentation.content.len(), 1);
            assert_eq!(
                reading.presentation.content[0].locator.field,
                "/system/description/value"
            );
        }
        assert!(reading.presentation.content.iter().any(|field| matches!(&field.body, PreparedFieldBodyView::Html { html, .. } if html.contains("Orb rules."))));
    }
}

#[test]
fn saved_list_reorder_keeps_unresolved_records_and_export_import_order() {
    let f = fixture_worker();
    let keys = [
        "actions:testAction100000",
        "actions:testAction200000",
        "actions:unavailable",
    ];
    f.worker
        .with_write(|session| {
            Ok(session
                .local_state()?
                .saved_lists()
                .import(atlas_local_state::ImportSavedList {
                    slug: "reorder".into(),
                    name: "Reorder".into(),
                    description: None,
                    tags: vec![],
                    replace: false,
                    items: keys
                        .iter()
                        .map(|key| atlas_local_state::ImportSavedListItem {
                            record_key: (*key).into(),
                            note: Some(format!("Note {key}")),
                            record_title_snapshot: format!("Snapshot {key}"),
                            record_kind_snapshot: Some("rule".into()),
                        })
                        .collect(),
                })?)
        })
        .unwrap();
    let receipt = f
        .worker
        .reorder_saved_list_item(
            "reorder",
            ReorderSavedListItemRequest {
                record_ref: keys[2].into(),
                target_record_ref: keys[0].into(),
                placement: atlas_domain::ReorderPlacement::Before,
            },
        )
        .unwrap();
    assert_eq!(receipt.outcome, SavedListItemMutationOutcomeView::Reordered);
    let view = f
        .worker
        .filter_saved_list(
            &receipt.list_key,
            serde_json::from_value(serde_json::json!({})).unwrap(),
        )
        .unwrap();
    assert_eq!(
        view.items
            .iter()
            .map(|item| item.record_key.as_str())
            .collect::<Vec<_>>(),
        [keys[2], keys[0], keys[1]]
    );
    assert_eq!(view.items[0].status, SavedListItemStatusView::Unresolved);
    assert_eq!(
        view.items[0].snapshot.title,
        format!("Snapshot {}", keys[2])
    );
    assert_eq!(view.items[0].note, Some(format!("Note {}", keys[2])));
    let mut export = f.worker.export_saved_list("reorder").unwrap();
    export.list.name = "Reorder copy".into();
    assert_eq!(
        export
            .items
            .iter()
            .map(|item| item.record_key.as_str())
            .collect::<Vec<_>>(),
        [keys[2], keys[0], keys[1]]
    );
    f.worker
        .import_saved_list(ImportSavedListRequest {
            document: export,
            id: Some("reorder-copy".into()),
            replace: false,
        })
        .unwrap();
    let copied = f
        .worker
        .filter_saved_list(
            "reorder-copy",
            serde_json::from_value(serde_json::json!({})).unwrap(),
        )
        .unwrap();
    assert_eq!(copied.items[0], view.items[0]);
    assert_eq!(
        copied
            .items
            .iter()
            .map(|item| (&item.record_key, &item.note))
            .collect::<Vec<_>>(),
        view.items
            .iter()
            .map(|item| (&item.record_key, &item.note))
            .collect::<Vec<_>>()
    );
    for (source, target) in [(keys[0], "actions:absent"), ("actions:absent", keys[0])] {
        let error = f
            .worker
            .reorder_saved_list_item(
                "reorder",
                ReorderSavedListItemRequest {
                    record_ref: source.into(),
                    target_record_ref: target.into(),
                    placement: atlas_domain::ReorderPlacement::After,
                },
            )
            .unwrap_err();
        assert_eq!(error.into_app_error().code, AppErrorCode::InvalidRequest);
        assert_eq!(
            f.worker
                .filter_saved_list(
                    "reorder",
                    serde_json::from_value(serde_json::json!({})).unwrap()
                )
                .unwrap(),
            view
        );
    }
}

#[test]
fn table_results_preserve_collection_states_and_have_one_authoritative_list() {
    use atlas_domain::QueryFieldState;
    for (results, expected, expected_count) in [
        (None, QueryFieldState::Missing, None),
        (Some(json!(null)), QueryFieldState::Null, None),
        (Some(json!(42)), QueryFieldState::Invalid, None),
        (Some(json!([])), QueryFieldState::Value, Some(0)),
        (
            Some(
                json!([{"_id":"aaaaaaaaaaaaaaaa","type":"text","range":[0,0],"weight":0,"description":"Zero result"}]),
            ),
            QueryFieldState::Value,
            Some(1),
        ),
    ] {
        let mut table = json!({"_id":"table00000000000","name":"Table","formula":""});
        if let Some(results) = results {
            table["results"] = results;
        }
        let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                Ok(prepare_source_fixture(
                    vec![record("tables", "RollTable", table.clone())],
                    false,
                )?)
            },
        ));
        let detail = f.worker.record_detail("tables:table00000000000").unwrap();
        let RecordBodyView::RollTable(body) = detail.presentation.body else {
            panic!("table")
        };
        assert_eq!(body.results.state, expected);
        assert_eq!(body.results.value.as_ref().map(Vec::len), expected_count);
        assert!(detail.presentation.owned.is_empty());
        assert_eq!(body.formula.value.as_deref(), Some(""));
        if let Some(links) = body.results.value
            && let Some(link) = links.first()
        {
            assert_eq!(links.len(), 1);
            assert_eq!(link.link.title, "Result 0");
            assert_eq!(link.link.navigation.owners.len(), 1);
            let selected = f
                .worker
                .record_detail_at(RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: None,
                    spell_rank: None,
                    record_key: link.link.navigation.record_key.clone(),
                    owners: link.link.navigation.owners.clone(),
                    fields: vec![],
                    passage: None,
                    source_fingerprint: link.link.navigation.source_fingerprint.clone(),
                })
                .unwrap();
            assert_eq!(selected.presentation.identity.title, "Result 0");
            let RecordBodyView::TableResult(result) = selected.presentation.body else {
                panic!("result")
            };
            assert_eq!(result.range.value.as_deref(), Some("0"));
            assert_eq!(result.weight.value, Some(0.into()));
        }
    }
}

#[test]
fn table_rows_serialize_only_meaningful_authored_names() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            let table = json!({
                "_id": "table00000000000", "name": "Supplies", "formula": "1d6",
                "results": [
                    {"type": "document", "range": [1, 1], "name": "Field antidote",
                     "documentUuid": "Compendium.pf2e.items.Item.item000000000000", "description": ""},
                    {"type": "document", "range": [2, 2], "name": "", "description": "Potion of Resistance"},
                    {"type": "text", "range": [3, 3], "name": "   "},
                    {"type": "text", "range": [4, 4], "name": null},
                    {"type": "text", "range": [5, 5], "name": 42},
                    {"type": "text", "range": [6, 6]}
                ]
            });
            Ok(prepare_source_fixture(
                vec![
                    record("tables", "RollTable", table),
                    record(
                        "items",
                        "Item",
                        json!({"_id": "item000000000000", "type": "consumable", "name": "Antidote (Greater)"}),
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
    let RecordBodyView::RollTable(table) = detail.presentation.body else {
        panic!("roll table")
    };
    let rows = table.results.value.unwrap();
    assert_eq!(rows.len(), 6);
    let first = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(first["authored_name"], "Field antidote");
    for row in &rows[1..] {
        assert!(
            serde_json::to_value(row)
                .unwrap()
                .get("authored_name")
                .is_none()
        );
    }
}

#[test]
fn physical_details_do_not_require_an_applicable_usage_field() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "items",
                        "Item",
                        json!({"_id":"shield0000000001","type":"shield","name":"Wovenwood Shield (Minor)","system":{"bulk":{"value":1},"price":{"value":{"gp":85}}}}),
                    ),
                    record(
                        "items",
                        "Item",
                        json!({"_id":"shield0000000002","type":"shield","name":"Wovenwood Shield (Moderate)","system":{"bulk":{"value":1},"price":{"value":{"gp":850}}}}),
                    ),
                    record(
                        "items",
                        "Item",
                        json!({"_id":"shield0000000003","type":"shield","name":"Unavailable Shield"}),
                    ),
                    record(
                        "items",
                        "Item",
                        json!({"_id":"armor00000000001","type":"armor","name":"Armor without usage","system":{"bulk":{"value":2},"price":{"value":{"gp":20}}}}),
                    ),
                    record(
                        "items",
                        "Item",
                        json!({"_id":"bg00000000000000","type":"background","name":"Reference Background","system":{"description":{"value":"<p>Reference prose</p>"}}}),
                    ),
                ],
                false,
            )?)
        },
    ));
    for (key, price, bulk) in [
        ("items:shield0000000001", 85, 1),
        ("items:shield0000000002", 850, 1),
        ("items:armor00000000001", 20, 2),
    ] {
        let detail = f.worker.record_detail(key).unwrap();
        let RecordBodyView::PhysicalReference(physical) = detail.presentation.body else {
            panic!("typed physical price applicability must select physical presentation");
        };
        assert_eq!(
            physical.usage.state,
            atlas_domain::QueryFieldState::NotApplicable
        );
        assert!(physical.usage.value.is_none());
        assert_eq!(
            physical.price.value.as_ref().unwrap().gp.value,
            Some(price.into())
        );
        assert_eq!(physical.bulk.value, Some(bulk.into()));
    }
    let unavailable = f.worker.record_detail("items:shield0000000003").unwrap();
    let RecordBodyView::PhysicalReference(physical) = unavailable.presentation.body else {
        panic!("missing system is an availability state, not a different family");
    };
    assert_eq!(physical.price.state, atlas_domain::QueryFieldState::Missing);
    assert_eq!(physical.bulk.state, atlas_domain::QueryFieldState::Missing);
    let reference = f.worker.record_detail("items:bg00000000000000").unwrap();
    assert_eq!(reference.presentation.body, RecordBodyView::Content);
    assert!(!reference.presentation.content.is_empty());
}

#[test]
fn spell_physical_and_roll_table_details_display_authored_facts() {
    let spell = json!({"_id":"spell00000000000","type":"spell","name":"Authored Spell","system":{"level":{"value":2},"time":{"value":"2"},"range":{"value":"60 feet"},"target":{"value":"one creature"},"duration":{"value":"1 minute","sustained":true},"description":{"value":"<p>Spell text</p>"}}});
    let physical = json!({"_id":"item000000000000","type":"equipment","name":"Authored Equipment","system":{"usage":{"value":"held-in-one-hand"},"bulk":{"value":1},"price":{"value":{"gp":12,"sp":5},"per":2},"description":{"value":"<p>Equipment text</p>"}}});
    let table = json!({"_id":"table00000000000","name":"Authored Table","formula":"1d4","results":[{"_id":"result0000000000","type":"document","range":[1,2],"weight":2,"documentUuid":"Compendium.pf2e.items.Item.item000000000000","description":"Equipment result"},{"_id":"result0000000001","type":"document","range":[3,4],"documentUuid":"Compendium.pf2e.macros.Macro.macro00000000000","description":"Tool macro"}]});
    let actor = json!({"_id":"actor00000000000","type":"npc","name":"Caster","items":[spell.clone(),physical.clone()]});
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        Ok(prepare_source_fixture(
            vec![
                record("spells", "Item", spell.clone()),
                record("items", "Item", physical.clone()),
                record("tables", "RollTable", table.clone()),
                record("actors", "Actor", actor.clone()),
                record(
                    "macros",
                    "Macro",
                    json!({"_id":"macro00000000000","type":"script","name":"Tool macro","command":"return;"}),
                ),
            ],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let spell = f.worker.record_detail("spells:spell00000000000").unwrap();
    let RecordBodyView::Spell(spell) = &spell.presentation.body else {
        panic!("spell family");
    };
    assert_eq!(
        spell.cast.value.as_ref().map(|cost| cost.label.as_str()),
        Some("2 actions")
    );
    assert_eq!(spell.range.value.as_deref(), Some("60 feet"));
    assert_eq!(spell.target.value.as_deref(), Some("one creature"));
    assert_eq!(spell.duration.value.as_deref(), Some("1 minute"));
    assert_eq!(spell.sustained.value, Some(true));
    let equipment = f.worker.record_detail("items:item000000000000").unwrap();
    let RecordBodyView::PhysicalReference(equipment) = &equipment.presentation.body else {
        panic!("physical family");
    };
    assert_eq!(
        equipment.price.value.as_ref().unwrap().gp.value,
        Some(12.into())
    );
    assert_eq!(
        equipment.price.value.as_ref().unwrap().sp.value,
        Some(5.into())
    );
    assert_eq!(equipment.bulk.value, Some(1.into()));
    let actor = f.worker.record_detail("actors:actor00000000000").unwrap();
    let activities = actor_body(&actor.presentation)
        .activities
        .value
        .as_ref()
        .unwrap();
    assert_eq!(activities.len(), 2);
    for kind in [ActorActivityKindView::Spell, ActorActivityKindView::Gear] {
        let activity = activities.iter().find(|a| a.kind == kind).unwrap();
        let detail = f
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: None,
                record_key: activity.navigation.record_key.clone(),
                owners: activity.navigation.owners.clone(),
                fields: vec![],
                passage: None,
                source_fingerprint: activity.navigation.source_fingerprint.clone(),
            })
            .unwrap();
        assert_eq!(detail.presentation.identity.title, activity.title);
        match (kind, &detail.presentation.body) {
            (ActorActivityKindView::Spell, RecordBodyView::Spell(s)) => {
                assert!(activity.action_cost.value.is_some());
                assert!(activity.usage.is_none());
                assert_eq!(s.range.value.as_deref(), Some("60 feet"));
            }
            (ActorActivityKindView::Gear, RecordBodyView::PhysicalReference(p)) => {
                assert!(activity.usage.is_some());
                assert_eq!(p.price.value.as_ref().unwrap().gp.value, Some(12.into()));
                assert_eq!(p.price.value.as_ref().unwrap().sp.value, Some(5.into()));
            }
            _ => panic!("selected child family"),
        }
    }
    let table = f.worker.record_detail("tables:table00000000000").unwrap();
    let RecordBodyView::RollTable(table_body) = &table.presentation.body else {
        panic!("table family");
    };
    assert_eq!(table_body.formula.value.as_deref(), Some("1d4"));
    assert!(table.presentation.owned.is_empty());
    let result = &table_body.results.value.as_ref().unwrap()[0];
    assert_eq!(result.link.title, "Result 1–2");
    let detail = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: result.link.navigation.record_key.clone(),
            owners: result.link.navigation.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: result.link.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    assert_eq!(detail.presentation.identity.title, "Result 1–2");
    let RecordBodyView::TableResult(result) = &detail.presentation.body else {
        panic!("result family");
    };
    assert_eq!(result.range.value.as_deref(), Some("1–2"));
    assert_eq!(result.weight.value, Some(2.into()));
    assert!(detail.relationships.iter().any(|r| {
        r.kind == "TableResult"
            && r.destination
                .record_target()
                .is_some_and(|t| t.record_key == "items:item000000000000")
    }));
    let result = &table_body.results.value.as_ref().unwrap()[1];
    let detail = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: result.link.navigation.record_key.clone(),
            owners: result.link.navigation.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: result.link.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    assert!(detail.relationships.is_empty());
    assert!(
        !serde_json::to_string(&detail)
            .unwrap()
            .contains("macro00000000000")
    );
}
fn actor_body(p: &RecordPresentationView) -> &ActorPresentationView {
    match &p.body {
        RecordBodyView::Creature(a) => a,
        RecordBodyView::Hazard(h) => &h.actor,
        _ => panic!("actor presentation expected"),
    }
}

#[test]
fn default_detail_batches_only_root_content_and_owned_navigation_loads_exact_field() {
    let f = fixture_worker();
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let metrics = f.worker.last_read_metrics();
    assert_eq!(metrics.source_body_decodes, 1);
    assert_eq!(metrics.prepared_content_batches, 1);
    let activity = actor_body(&detail.presentation)
        .activities
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|a| a.title == "Breath Weapon")
        .unwrap();
    let owned = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: true,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: ACTOR.into(),
            owners: activity.navigation.owners.clone(),
            fields: vec!["/system/description/value".into()],
            passage: None,
            source_fingerprint: activity.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    assert_eq!(owned.presentation.identity.title, "Breath Weapon");
    let html = owned
        .presentation
        .content
        .iter()
        .find_map(|f| match &f.body {
            PreparedFieldBodyView::Html { html, .. } => Some(html),
            _ => None,
        })
        .unwrap();
    assert!(html.contains("Ghoul Fever"));
    assert!(!html.contains("Creature prose"));
    let section = atlas_record::source_record::select_prepared_html_sections(html)
        .unwrap()
        .remove(0);
    let address = atlas_domain::SourcePassageAddress::HtmlSection {
        prepared_html_sha256: atlas_search::test_support::hash(html.as_bytes()),
        canonical_text_sha256: atlas_search::test_support::hash(section.text.as_bytes()),
        selection_version: atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION.into(),
        section_ordinal: section.section_ordinal,
        label: section.label,
        chunk_bytes: atlas_domain::SourceByteRange {
            start: 0,
            end: section.text.len(),
        },
    };
    let mut request = RecordDetailRequest {
        include_character_sheet: false,
        include_similarity_family: false,
        include_build_choices: false,
        include_section_rendering: true,
        expected_artifact_generation: None,
        spell_rank: None,
        record_key: ACTOR.into(),
        owners: activity.navigation.owners.clone(),
        fields: vec!["/system/description/value".into()],
        passage: Some(address),
        source_fingerprint: activity.navigation.source_fingerprint.clone(),
    };
    let selected = f.worker.record_detail_at(request.clone()).unwrap();
    assert!(selected.presentation.content.iter().any(|field| matches!(
        &field.body,
        PreparedFieldBodyView::Html { html, .. } if html.contains("data-atlas-passage-target")
    )));
    let annotated = selected
        .presentation
        .content
        .iter()
        .find_map(|field| field.section_rendering.as_ref())
        .unwrap();
    assert!(annotated.html.contains("data-atlas-passage-target"));
    assert!(annotated.html.contains("data-atlas-source-section=\"0\""));
    assert_eq!(
        annotated.selection_version,
        atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION
    );
    let mut full_field = request.clone();
    full_field.passage = None;
    let unchanged = f.worker.record_detail_at(full_field).unwrap();
    assert!(unchanged.presentation.content.iter().all(|field| !matches!(
        &field.body,
        PreparedFieldBodyView::Html { html, .. } if html.contains("data-atlas-passage-target")
    )));
    assert_eq!(unchanged.presentation.content, owned.presentation.content);
    assert!(unchanged.presentation.content.iter().all(|field| {
        field
            .section_rendering
            .as_ref()
            .is_none_or(|rendering| !rendering.html.contains("data-atlas-passage-target"))
    }));
    if let Some(atlas_domain::SourcePassageAddress::HtmlSection {
        canonical_text_sha256,
        ..
    }) = &mut request.passage
    {
        *canonical_text_sha256 = "stale".into();
    }
    assert!(
        f.worker
            .record_detail_at(request)
            .unwrap_err()
            .to_string()
            .contains("stale or invalid passage")
    );
    assert!(
        f.worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: None,
                record_key: ACTOR.into(),
                owners: activity.navigation.owners.clone(),
                fields: vec!["/system/details/publicNotes".into()],
                passage: None,
                source_fingerprint: None
            })
            .is_err()
    );
    let json = serde_json::to_value(&detail).unwrap().to_string();
    for developer_field in [
        "source_path",
        "content_hash",
        "admission_diagnostics",
        "raw_json",
    ] {
        assert!(!json.contains(developer_field));
    }
}

#[test]
fn large_owned_collection_does_not_eagerly_decode_child_html_and_unstable_navigation_is_bound() {
    let children = (0..600).map(|i|json!({"type":"action","name":format!("Ability {i}"),"system":{"description":{"value":format!("<p>Owned explanation {i}</p>")}}})).collect::<Vec<_>>();
    let source = json!({"_id":"testCreature1000","type":"npc","name":"Large creature","system":{"details":{"publicNotes":"<p>Only root prose</p>"}},"items":children});
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        Ok(prepare_source_fixture(
            vec![record("actors", "Actor", source.clone())],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let detail = f.worker.record_detail(ACTOR).unwrap();
    let metrics = f.worker.last_read_metrics();
    assert_eq!(metrics.source_body_decodes, 1);
    assert_eq!(metrics.prepared_content_batches, 1);
    let activities = actor_body(&detail.presentation)
        .activities
        .value
        .as_ref()
        .unwrap();
    assert_eq!(activities.len(), 600);
    let navigation = &activities[599].navigation;
    assert!(navigation.source_fingerprint.is_some());
    for fingerprint in [None, Some("different-build".into())] {
        assert!(
            f.worker
                .record_detail_at(RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: None,
                    spell_rank: None,
                    record_key: ACTOR.into(),
                    owners: navigation.owners.clone(),
                    fields: vec![],
                    passage: None,
                    source_fingerprint: fingerprint
                })
                .unwrap_err()
                .to_string()
                .contains("different artifact")
        );
    }
    let selected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: ACTOR.into(),
            owners: navigation.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: navigation.source_fingerprint.clone(),
        })
        .unwrap();
    assert_eq!(selected.presentation.identity.title, "Ability 599");
    let e = f
        .worker
        .create_encounter(CreateEncounterRequest {
            tags: vec![],
            name: "Large owned encounter".into(),
            description: None,
            note: None,
        })
        .unwrap()
        .encounter;
    let d = f
        .worker
        .add_encounter_record_participant(
            &e.encounter_key,
            AddEncounterRecordParticipantRequest {
                request_id: crate::test_support::next_request_id(),
                creature_scenario: None,
                participant_variant: None,
                record_ref: ACTOR.into(),
                quantity: 1,
                initiative: None,
            },
        )
        .and_then(|receipt| f.worker.encounter(&receipt.encounter_key))
        .unwrap();
    let activities = actor_body(d.participants[0].presentation.as_ref().unwrap())
        .activities
        .value
        .as_ref()
        .unwrap();
    assert_eq!(activities.len(), 600);
    assert!(
        activities
            .iter()
            .all(|a| a.navigation.source_fingerprint.is_some())
    );
    let nav = &activities[599].navigation;
    let reopened = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: nav.record_key.clone(),
            owners: nav.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: nav.source_fingerprint.clone(),
        })
        .unwrap();
    assert_eq!(reopened.presentation.identity.title, "Ability 599");
}

#[test]
fn list_results_are_body_free_and_only_product_summaries_are_serialized() {
    let f = fixture_worker();
    let result = f
        .worker
        .list_records(
            None,
            SearchPageRequest {
                number: 1,
                size: 20,
            },
        )
        .unwrap();
    assert_eq!(result.records.len(), 4);
    assert_eq!(f.worker.last_read_metrics().source_body_decodes, 0);
    let json = serde_json::to_value(result).unwrap().to_string();
    assert!(!json.contains("source_path"));
    assert!(!json.contains("content_hash"));
}

#[test]
fn missing_progression_from_retains_the_saved_list_and_allows_filter_recovery() {
    let f =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 16, || {
            Ok(prepare_source_fixture(
                vec![record(
                    "actions",
                    "Item",
                    json!({
                        "_id": "action0000000000", "type": "action", "name": "Saved action"
                    }),
                )],
                false,
            )?)
        }));
    let created = f
        .worker
        .create_saved_list(
            serde_json::from_value(json!({"name": "Prerequisite recovery"})).unwrap(),
        )
        .unwrap();
    let key = &created.list.list_key;
    f.worker
        .add_saved_list_item(
            key,
            serde_json::from_value(json!({"record_ref": "actions:action0000000000"})).unwrap(),
        )
        .unwrap();
    let sibling = json!({"kind": "compare", "field": "source.type", "op": "eq", "value": "action"});
    let filtered = f.worker.filter_saved_list(
        key,
        FilterSavedListRequest {
            sort: None,
            query: None,
            filter: Some(serde_json::from_value(json!({"kind": "all_of", "children": [
              {"kind": "progression_from", "record_key": "feats-srd:missing000000000", "link_types": ["prerequisites"], "mode": "indirect"},
              sibling.clone()
            ]})).unwrap()),
        },
    ).unwrap();
    assert_eq!(filtered.list.list_key, *key);
    assert_eq!(filtered.list.item_count, 1);
    assert!(filtered.items.is_empty());
    let error = filtered.reference_error.unwrap();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert!(error.message.contains("progression start"));
    let recovered = f
        .worker
        .filter_saved_list(
            key,
            FilterSavedListRequest {
                sort: None,
                query: None,
                filter: Some(serde_json::from_value(sibling).unwrap()),
            },
        )
        .unwrap();
    assert!(recovered.reference_error.is_none());
    assert_eq!(recovered.items[0].record_key, "actions:action0000000000");
}

#[test]
fn saved_lists_over_1024_batch_summaries_preserve_missing_snapshots_and_export_order() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        let records = (0..1030)
            .map(|i| {
                record(
                    "actions",
                    "Item",
                    json!({"_id":format!("{i:016}"),"type":"action","name":format!("Action {i}")}),
                )
            })
            .collect::<Vec<_>>();
        Ok(prepare_source_fixture(records, false)?)
    });
    let f = fixture_worker_with_executor(executor);
    let items = (0..1031)
        .map(|i| atlas_local_state::ImportSavedListItem {
            record_key: format!("actions:{i:016}"),
            note: Some(format!("Note {i}")),
            record_title_snapshot: format!("Saved action {i}"),
            record_kind_snapshot: Some("action".into()),
        })
        .collect();
    f.worker
        .with_write(|write| {
            Ok(write
                .local_state()?
                .saved_lists()
                .import(atlas_local_state::ImportSavedList {
                    slug: "large-list".into(),
                    name: "Large list".into(),
                    description: None,
                    tags: vec!["reference".into()],
                    items,
                    replace: false,
                })?)
        })
        .unwrap();
    let list = f
        .worker
        .filter_saved_list(
            "large-list",
            serde_json::from_value(serde_json::json!({})).unwrap(),
        )
        .unwrap();
    assert_eq!(
        list.items
            .iter()
            .map(|item| item.record_key.clone())
            .collect::<Vec<_>>(),
        (0..1031)
            .map(|index| format!("actions:{index:016}"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        list.items[..1030]
            .iter()
            .map(|item| item.record.as_ref().unwrap().title.clone())
            .collect::<Vec<_>>(),
        (0..1030)
            .map(|index| format!("Action {index}"))
            .collect::<Vec<_>>()
    );
    assert_eq!(list.items[1030].status, SavedListItemStatusView::Unresolved);
    assert_eq!(list.items[1030].snapshot.title, "Saved action 1030");
    let filtered = f
        .worker
        .filter_saved_list(
            "large-list",
            FilterSavedListRequest {
                sort: None,
                query: Some("\"Action 1029\"".into()),
                filter: None,
            },
        )
        .unwrap();
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].record_key, "actions:0000000000001029");
    let exhaustive = f
        .worker
        .filter_saved_list(
            "large-list",
            FilterSavedListRequest {
                sort: None,
                query: Some("Action".into()),
                filter: None,
            },
        )
        .unwrap();
    assert_eq!(exhaustive.items.len(), 1030);
    assert_eq!(
        exhaustive.items[1029].record_key,
        "actions:0000000000001029"
    );
    let mut export = f.worker.export_saved_list("large-list").unwrap();
    export.list.name = "Large list copy".into();
    assert_eq!(export.items[1029].record_key, "actions:0000000000001029");
    assert_eq!(export.items[1030].note.as_deref(), Some("Note 1030"));
    let imported = f
        .worker
        .import_saved_list(ImportSavedListRequest {
            document: export,
            id: Some("copied-list".into()),
            replace: false,
        })
        .unwrap();
    assert_eq!(
        imported.resolution,
        atlas_app_model::ImportedListResolutionView::Checked {
            active_count: 1030,
            unresolved_count: 1
        }
    );
    assert!(
        f.worker
            .delete_saved_list(&imported.list.list_key)
            .unwrap()
            .deleted
    );
}

#[test]
fn v1_replacement_is_rejected_and_v2_round_trips_without_reference() {
    let f = fixture_worker();
    let document = |key: &str| atlas_app_model::SavedListExportDocumentView {
        format: "pf2e-atlas.saved-list".into(),
        version: 2,
        exported_at: "2026-11-07T00:00:00Z".into(),
        list: atlas_app_model::SavedListExportListView {
            id: "portable".into(),
            name: "Portable".into(),
            description: None,
            tags: vec![],
        },
        items: [key, "actions:missing000000002"]
            .into_iter()
            .map(|key| atlas_app_model::SavedListExportItemView {
                record_key: key.into(),
                note: Some(format!("Note {key}")),
                snapshot: atlas_app_model::SavedListItemSnapshotView {
                    title: format!("Snapshot {key}"),
                    kind: None,
                },
            })
            .collect(),
    };
    atlas_search::test_support::invalidate_reference(
        f.worker.workspace_path(),
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
    )
    .unwrap();
    let original = document("actions:missing000000001");
    let result = f
        .worker
        .import_saved_list(ImportSavedListRequest {
            document: original.clone(),
            id: None,
            replace: false,
        })
        .unwrap();
    assert_eq!(
        result.resolution,
        atlas_app_model::ImportedListResolutionView::Unchecked
    );
    let snapshot = f.worker.saved_list_snapshot("portable", None).unwrap();
    assert_eq!(snapshot.items.len(), 2);
    assert!(
        snapshot
            .items
            .iter()
            .all(|item| item.status == atlas_app_model::SavedListItemStatusView::Unchecked)
    );
    assert!(
        f.worker
            .saved_list_snapshot(
                "portable",
                Some(atlas_domain::ResultSort::Random { seed: 4 })
            )
            .is_err()
    );
    let mut obsolete = document("actions:missing000000003");
    obsolete.version = 1;
    let error = f
        .worker
        .import_saved_list(ImportSavedListRequest {
            document: obsolete,
            id: None,
            replace: true,
        })
        .unwrap_err();
    assert_eq!(
        error.into_app_error().code,
        atlas_app_model::AppErrorCode::InvalidRequest
    );
    let saved = f
        .worker
        .filter_saved_list(
            "portable",
            serde_json::from_value(serde_json::json!({})).unwrap(),
        )
        .unwrap();
    assert!(saved.reference_error.is_some());
    assert_eq!(saved.items.len(), 2);
    assert!(
        saved
            .items
            .iter()
            .all(|item| item.status == SavedListItemStatusView::Unchecked)
    );
    assert!(
        f.worker
            .filter_saved_list(
                "portable",
                FilterSavedListRequest {
                    sort: None,
                    query: Some("Snapshot".into()),
                    filter: None,
                }
            )
            .is_err()
    );
    let exported = f.worker.export_saved_list("portable").unwrap();
    assert_eq!(exported.version, 2);
    assert_eq!(exported.items, original.items);
}

#[test]
fn editor_uses_shared_catalog_validation_and_rejects_unsupported_facet_removal() {
    let f = fixture_worker();
    let predicate:atlas_domain::QueryPredicate=serde_json::from_value(json!({"clause_id":"hp-choice","kind":"compare","field":"defenses.hp.maximum","op":"gte","value":50})).unwrap();
    assert!({
        let filter = predicate.clone();
        f.worker
            .with_retrieval(
                &crate::ReadExecutionContext::uncancellable(),
                move |reader| Ok(reader.validate_filter(&filter).is_ok()),
            )
            .unwrap()
    });
    let editor = f
        .worker
        .discover_filter_editor(DiscoverFilterEditorRequest {
            include_search_toolbar: false,
            expected_artifact_generation: None,
            filter: None,
        })
        .unwrap();
    let hp = editor
        .groups
        .iter()
        .flat_map(|g| &g.fields)
        .find(|f| f.definition.id == "defenses.hp.maximum")
        .unwrap();
    assert_eq!(hp.control, FilterControlView::Numeric);
    let invalid=serde_json::from_value(json!({"clause_id":"invalid-choice","kind":"compare","field":"invented.field","op":"gte","value":50})).unwrap();
    let validation = f
        .worker
        .with_retrieval(
            &crate::ReadExecutionContext::uncancellable(),
            move |reader| {
                Ok(reader
                    .validate_filter(&invalid)
                    .unwrap_err()
                    .query_error
                    .unwrap())
            },
        )
        .unwrap();
    assert_eq!(validation.field.as_deref(), Some("invented.field"));
    let disjunction:atlas_domain::QueryPredicate=serde_json::from_value(json!({"kind":"any_of","children":[predicate, {"clause_id":"level-choice","kind":"compare","field":"level","op":"gte","value":2}]})).unwrap();
    assert!({
        let filter = disjunction.clone();
        f.worker
            .with_retrieval(
                &crate::ReadExecutionContext::uncancellable(),
                move |reader| Ok(reader.validate_filter(&filter).is_ok()),
            )
            .unwrap()
    });
    let Err(error) = f
        .worker
        .discover_cli_filter_values(crate::CliFilterValuesRequest {
            field: crate::filter_field_definition("defenses.hp.maximum").unwrap(),
            text: None,
            offset: 0,
            limit: 50,
            context: atlas_app_model::FilterDiscoveryContext::Filtered {
                connection_scope: None,
                search_content: None,
                filter: Some(disjunction),
                spell_offer: None,
                text: None,
                search_profile: None,
                expected_artifact_generation: None,
            },
            clause_id: Some("hp-choice".into()),
        })
    else {
        panic!("expected rejection of a disjunctive facet")
    };
    let error = error.into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert!(error.message.contains("NonConjunctiveContext"), "{error:?}");
}

#[test]
fn explicitly_selected_empty_and_null_prose_keep_distinct_availability() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![record(
                "actions",
                "Item",
                json!({"_id":"empty00000000000","type":"action","name":"Empty prose","system":{"description":{"value":"","gm":null}}}),
            )],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let d = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: "actions:empty00000000000".into(),
            owners: vec![],
            fields: vec![
                "/system/description/value".into(),
                "/system/description/gm".into(),
            ],
            passage: None,
            source_fingerprint: None,
        })
        .unwrap();
    let fields = &d.presentation.content;
    assert!(
        matches!(&fields.iter().find(|f|f.locator.field.ends_with("/value")).unwrap().body,PreparedFieldBodyView::Html{html,controls,..}if html.is_empty()&&controls.is_empty())
    );
    assert!(matches!(
        &fields
            .iter()
            .find(|f| f.locator.field.ends_with("/gm"))
            .unwrap()
            .body,
        PreparedFieldBodyView::Unavailable {
            state: atlas_domain::QueryFieldState::Null
        }
    ));
}

#[test]
fn rebuilt_snapshot_rejects_navigation_to_a_reordered_unstable_child() {
    use atlas_search::test_support::{input, prepare_input_fixture};
    let make = |reverse: bool, fingerprint: char| {
        RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
            let mut children = vec![
                json!({"type":"action","name":"First","system":{"description":{"value":"<p>First prose</p>"}}}),
                json!({"type":"action","name":"Second","system":{"description":{"value":"<p>Second prose</p>"}}}),
            ];
            if reverse {
                children.reverse();
            }
            let mut data = input(
                vec![record(
                    "actors",
                    "Actor",
                    json!({"_id":"testCreature1000","type":"npc","name":"Reordered actor","items":children}),
                )],
                false,
            );
            atlas_search::test_support::set_input_source_fingerprint(
                &mut data,
                fingerprint.to_string().repeat(64),
            )?;
            let hash = data.context.preparation_sha256()?;
            for record in &mut data.records {
                record.preparation_context_hash = hash.clone();
            }
            Ok(prepare_input_fixture(data)?)
        })
    };
    let before = fixture_worker_with_executor(make(false, 'a'));
    let detail = before.worker.record_detail(ACTOR).unwrap();
    let nav = actor_body(&detail.presentation)
        .activities
        .value
        .as_ref()
        .unwrap()
        .iter()
        .find(|a| a.title == "First")
        .unwrap()
        .navigation
        .clone();
    let after = fixture_worker_with_executor(make(true, 'b'));
    let request = RecordDetailRequest {
        include_character_sheet: false,
        include_similarity_family: false,
        include_build_choices: false,
        include_section_rendering: false,
        expected_artifact_generation: None,
        spell_rank: None,
        record_key: nav.record_key,
        owners: nav.owners,
        fields: vec![],
        passage: None,
        source_fingerprint: nav.source_fingerprint,
    };
    assert!(
        after
            .worker
            .record_detail_at(request)
            .unwrap_err()
            .to_string()
            .contains("different artifact")
    );
    assert!(after.worker.record_detail(ACTOR).is_ok());
}

#[test]
fn editor_metadata_preserves_catalog_authority_and_orders_common_product_fields() {
    let f = fixture_worker();
    let catalog = crate::discover_filter_fields().unwrap();
    let editor = f
        .worker
        .discover_filter_editor(DiscoverFilterEditorRequest {
            include_search_toolbar: false,
            expected_artifact_generation: None,
            filter: None,
        })
        .unwrap();
    assert_eq!(
        editor.common_field_ids,
        ["kind", "level_or_rank", "rarity", "traits"]
    );
    assert_eq!(editor.groups[0].label, "Common");
    assert_eq!(
        editor.groups[0]
            .fields
            .iter()
            .filter(|field| field.definition.scope.is_none())
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Kind",
            "Level / Rank",
            "Rarity",
            "Traits",
            "Grants proficiency",
            "Has a description",
            "Has dependents",
            "Has prerequisites",
            "Has progression",
            "Level",
            "Progression effect"
        ]
    );
    let fields = editor
        .groups
        .iter()
        .flat_map(|g| &g.fields)
        .collect::<Vec<_>>();
    let product_definitions = catalog
        .fields
        .into_iter()
        .filter(|field| field.path != "heritage.ancestry.uuid")
        .collect::<Vec<_>>();
    assert_eq!(fields.len(), product_definitions.len());
    for definition in product_definitions {
        let field = fields
            .iter()
            .find(|f| f.definition.id == definition.id)
            .unwrap();
        assert_eq!(field.definition, definition);
        if definition.path == "rarity" {
            assert_eq!(
                field
                    .choices
                    .iter()
                    .map(|choice| choice.value.clone())
                    .collect::<Vec<_>>(),
                ["common", "uncommon", "rare", "unique"]
                    .map(|value| atlas_domain::QueryLiteral::String(value.into())),
                "{}",
                definition.id
            );
        }
        assert_eq!(
            field
                .operators
                .iter()
                .map(|op| &op.operator)
                .collect::<Vec<_>>(),
            definition.operators.iter().collect::<Vec<_>>()
        );
        for choice in definition
            .choices
            .iter()
            .filter(|_| definition.id != "kind")
        {
            assert!(
                field
                    .choices
                    .iter()
                    .any(|c| c.value == atlas_domain::QueryLiteral::String(choice.clone()))
            );
        }
    }
    let level = fields
        .iter()
        .find(|field| field.definition.id == "level")
        .unwrap();
    assert_eq!(level.label, "Level");
    for field in &editor.groups[0].fields {
        if matches!(field.definition.id.as_str(), "level" | "level_or_rank") {
            assert!(
                field.help.is_none(),
                "{} has help text",
                field.definition.id
            );
        }
    }
    assert_eq!(
        fields
            .iter()
            .find(|f| f.definition.id == "defenses.hp.maximum")
            .unwrap()
            .label,
        "Maximum HP"
    );
}

#[test]
fn app_discovery_unavailability_is_optional_but_malformed_targets_are_errors() {
    let f = fixture_worker();
    let predicate:atlas_domain::QueryPredicate=serde_json::from_value(json!({"kind":"any_of","children":[{"clause_id":"choice","kind":"compare","field":"rarity","op":"eq","value":"rare"},{"kind":"compare","field":"rarity","op":"eq","value":"common"}]})).unwrap();
    let context = FilterDiscoveryContext::Filtered {
        spell_offer: None,
        connection_scope: None,
        search_content: None,
        search_profile: None,
        expected_artifact_generation: None,
        filter: Some(predicate),
        text: Some("does not require an embedding".into()),
    };
    let outcome = f
        .worker
        .discover_filter_counts(
            DiscoverFilterCountsRequest {
                context: context.clone(),
                field_id: "rarity".into(),
                clause_id: Some("choice".into()),
                values: vec![atlas_domain::QueryLiteral::String("rare".into())],
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert!(matches!(
        outcome.counts,
        atlas_domain::QueryFacetOutcome::Unavailable {
            reason: atlas_domain::FacetUnavailableReason::NonConjunctiveContext
        }
    ));
    let values = f
        .worker
        .discover_filter_values(
            DiscoverFilterValuesRequest::Contextual {
                only_matching: false,
                context: Box::new(context.clone()),
                field_id: "rarity".into(),
                clause_id: Some("choice".into()),
                text: None,
                offset: 0,
                limit: 20,
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert!(matches!(
        values,
        FilterValueListView::Contextual {
            outcome: atlas_domain::QueryFacetOutcome::Unavailable {
                reason: atlas_domain::FacetUnavailableReason::NonConjunctiveContext
            },
            ..
        }
    ));
    let invalid = f
        .worker
        .discover_filter_counts(
            DiscoverFilterCountsRequest {
                context,
                field_id: "traits".into(),
                clause_id: Some("choice".into()),
                values: vec![atlas_domain::QueryLiteral::String("fire".into())],
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(invalid.code, AppErrorCode::FilterInvalid);
}

#[test]
fn explicit_option_counts_defer_text_without_inference_and_validate_literals_first() {
    let f = fixture_worker();
    let context = FilterDiscoveryContext::Filtered {
        spell_offer: None,
        connection_scope: None,
        search_content: None,
        search_profile: None,
        expected_artifact_generation: None,
        filter: None,
        text: Some("unavailable query model".into()),
    };
    let mut request = DiscoverFilterCountsRequest {
        context,
        field_id: "rarity".into(),
        clause_id: None,
        values: vec![atlas_domain::QueryLiteral::String("rare".into())],
    };
    let outcome = f
        .worker
        .discover_filter_counts(
            request.clone(),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert!(matches!(
        outcome.counts,
        atlas_domain::QueryFacetOutcome::Unavailable {
            reason: atlas_domain::FacetUnavailableReason::TextContext
        }
    ));
    request.values = vec![atlas_domain::QueryLiteral::Boolean(true)];
    let error = f
        .worker
        .discover_filter_counts(request, &crate::ReadExecutionContext::uncancellable())
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::FilterInvalid);
}

#[test]
fn vocabulary_uses_artifact_or_saved_membership_without_search_conditions_or_counts() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![
                record(
                    "items",
                    "Item",
                    json!({"_id":"fire000000000001","type":"effect","name":"Fire effect","system":{"traits":{"value":["fire"],"rarity":"common"}}}),
                ),
                record(
                    "items",
                    "Item",
                    json!({"_id":"cold000000000001","type":"effect","name":"Cold effect","system":{"traits":{"value":["cold"],"rarity":"common"}}}),
                ),
            ],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor.clone());
    for (slug, items) in [
        (
            "fire-list",
            vec![atlas_local_state::ImportSavedListItem {
                record_key: "items:fire000000000001".into(),
                note: None,
                record_title_snapshot: "Fire effect".into(),
                record_kind_snapshot: Some("effect".into()),
            }],
        ),
        ("empty-list", vec![]),
        (
            "unresolved-list",
            vec![atlas_local_state::ImportSavedListItem {
                record_key: "items:gone000000000001".into(),
                note: None,
                record_title_snapshot: "Gone effect".into(),
                record_kind_snapshot: Some("effect".into()),
            }],
        ),
    ] {
        f.worker
            .with_write(|write| {
                Ok(write.local_state()?.saved_lists().import(
                    atlas_local_state::ImportSavedList {
                        slug: slug.into(),
                        name: slug.into(),
                        description: None,
                        items,
                        tags: vec![],
                        replace: false,
                    },
                )?)
            })
            .unwrap();
    }
    let mut generation = String::new();
    for (scope, expected) in [
        (FilterVocabularyScope::Artifact, vec!["cold", "fire"]),
        (
            FilterVocabularyScope::SavedList {
                list_ref: "fire-list".into(),
            },
            vec!["fire"],
        ),
        (
            FilterVocabularyScope::SavedList {
                list_ref: "empty-list".into(),
            },
            vec![],
        ),
        (
            FilterVocabularyScope::SavedList {
                list_ref: "unresolved-list".into(),
            },
            vec![],
        ),
    ] {
        let response = f
            .worker
            .discover_filter_values(
                DiscoverFilterValuesRequest::Vocabulary {
                    expected_artifact_generation: None,
                    scope: scope.clone(),
                    field_id: "traits".into(),
                    text: None,
                    offset: 0,
                    limit: 20,
                    selected_values: vec![atlas_domain::QueryLiteral::String(
                        "selected-absent".into(),
                    )],
                },
                &crate::ReadExecutionContext::uncancellable(),
            )
            .unwrap();
        let FilterValueListView::Vocabulary {
            scope: actual_scope,
            artifact_generation,
            values,
            search_profile: None,
        } = response
        else {
            panic!("explicit vocabulary response")
        };
        assert_eq!(actual_scope, scope);
        assert!(!artifact_generation.is_empty());
        generation = artifact_generation;
        assert_eq!(values.total_values, expected.len() as u64);
        assert_eq!(
            values
                .options
                .iter()
                .map(|option| option.value.clone())
                .collect::<Vec<_>>(),
            expected
                .into_iter()
                .map(|value| atlas_domain::QueryLiteral::String(value.into()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            values.selected_values,
            [atlas_domain::QueryLiteral::String("selected-absent".into())]
        );
        let encoded = serde_json::to_value(values).unwrap().to_string();
        assert!(!encoded.contains("distinct_roots"));
    }
    let picker =
        |list: &str, query: Option<&str>, text: Option<&str>| DiscoverFilterValuesRequest::Picker {
            context: Box::new(atlas_app_model::FilterDiscoveryContext::SavedList {
                spell_offer: None,
                list_ref: list.into(),
                connection_scope: None,
                search_content: None,
                search_profile: None,
                text: query.map(str::to_owned),
                filter: None,
                expected_artifact_generation: Some(generation.clone()),
            }),
            field_id: "traits".into(),
            clause_id: None,
            text: text.map(str::to_owned),
            offset: 0,
            limit: 20,
            selected_values: vec![atlas_domain::QueryLiteral::String("retained".into())],
        };
    // A successful empty contextual page must not trigger vocabulary fallback.
    executor.fail_after_submissions(1);
    let result = f
        .worker
        .discover_filter_values(
            picker("fire-list", None, Some("missing")),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    let FilterValueListView::Contextual {
        outcome: atlas_domain::QueryFacetOutcome::Available { value },
        ..
    } = result
    else {
        panic!("expected a contextual page")
    };
    assert!(value.options.is_empty());
    assert_eq!(value.total_values, 0);
    assert_eq!(executor.remaining_submission_budget(), Some(0));
    // An unavailable context falls back within the same saved-state read.
    executor.fail_after_submissions(1);
    let result = f
        .worker
        .discover_filter_values(
            picker("fire-list", Some("dragon"), None),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    let FilterValueListView::Vocabulary {
        values,
        scope,
        search_profile: Some(_),
        artifact_generation,
    } = result
    else {
        panic!("expected fallback vocabulary")
    };
    assert_eq!(artifact_generation, generation);
    assert_eq!(
        scope,
        FilterVocabularyScope::SavedList {
            list_ref: "fire-list".into()
        }
    );
    assert_eq!(
        values.selected_values,
        [atlas_domain::QueryLiteral::String("retained".into())]
    );
    assert_eq!(values.options.len(), 1);
    assert_eq!(
        values.options[0].value,
        atlas_domain::QueryLiteral::String("fire".into())
    );
    assert_eq!(executor.remaining_submission_budget(), Some(0));

    // Counts and suggested values must fit in one admitted reference/saved-state read.
    // This bound would fail if a second read could observe a later membership.
    executor.fail_after_submissions(1);
    let answer = f
        .worker
        .discover_cli_filter_values(crate::CliFilterValuesRequest {
            field: crate::filter_field_definition("traits").unwrap(),
            context: atlas_app_model::FilterDiscoveryContext::SavedList {
                spell_offer: None,
                list_ref: "fire-list".into(),
                connection_scope: None,
                search_content: None,
                search_profile: None,
                text: None,
                filter: None,
                expected_artifact_generation: Some(generation.clone()),
            },
            clause_id: None,
            text: None,
            offset: 0,
            limit: 50,
        })
        .unwrap();
    assert_eq!(executor.remaining_submission_budget(), Some(0));
    assert_eq!(
        answer
            .counts
            .states
            .iter()
            .map(|s| s.distinct_roots)
            .sum::<u64>(),
        1
    );
    let options = answer.values.unwrap().options;
    assert_eq!(options.len(), 1);
    assert_eq!(
        options[0].value,
        atlas_domain::QueryLiteral::String("fire".into())
    );
    assert_eq!(options[0].distinct_roots, 1);

    crate::test_support::publish_input(
        f.worker.workspace_path(),
        &atlas_search::test_support::input(
            vec![record(
                "items",
                "Item",
                json!({"_id":"new0000000000000","type":"effect","name":"New effect"}),
            )],
            false,
        ),
    )
    .unwrap();
    // Generation rejection takes precedence over resolving a missing list.
    executor.fail_after_submissions(1);
    let error = f
        .worker
        .discover_filter_values(
            picker("missing-list", Some("dragon"), None),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
    executor.fail_after_submissions(1);
    let error = f
        .worker
        .discover_filter_values(
            DiscoverFilterValuesRequest::Vocabulary {
                scope: FilterVocabularyScope::Artifact,
                expected_artifact_generation: Some(generation),
                field_id: "traits".into(),
                text: None,
                offset: 1,
                limit: 20,
                selected_values: vec![],
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(
        error.code,
        atlas_app_model::AppErrorCode::ArtifactGenerationChanged
    );
}

#[test]
fn companion_prerequisite_catalog_exposes_one_feat_condition_and_five_categories() {
    use atlas_domain::query::{COMPANION_PREREQUISITE_CATEGORY, COMPANION_PREREQUISITES};

    let editor = crate::discovery::filter_editor_view(
        crate::discover_filter_fields().unwrap(),
        String::new(),
        vec![],
    )
    .unwrap();
    let feats = editor
        .groups
        .iter()
        .find(|group| group.id == "feats")
        .unwrap();
    let condition = feats
        .fields
        .iter()
        .find(|field| field.definition.id == COMPANION_PREREQUISITES)
        .unwrap();
    assert_eq!(condition.label, "Companion prerequisite");
    assert_eq!(condition.control, FilterControlView::Collection);
    let category = feats
        .fields
        .iter()
        .find(|field| field.definition.id == COMPANION_PREREQUISITE_CATEGORY)
        .unwrap();
    assert_eq!(
        category.definition.scope.as_deref(),
        Some(COMPANION_PREREQUISITES)
    );
    assert_eq!(
        category
            .choices
            .iter()
            .map(|choice| choice.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Animal companion",
            "Familiar",
            "Construct companion",
            "Eidolon",
            "Pet"
        ]
    );
}

#[test]
fn explicit_collections_share_grouping_and_movement_uses_feet() {
    let editor = crate::discovery::filter_editor_view(
        crate::discover_filter_fields().unwrap(),
        String::new(),
        vec![],
    )
    .unwrap();
    assert_eq!(
        editor.catalog_version,
        crate::discover_filter_fields().unwrap().version
    );
    let senses = editor
        .groups
        .iter()
        .flat_map(|group| &group.fields)
        .find(|field| field.definition.id == "senses")
        .unwrap();
    assert_eq!(
        serde_json::to_value(senses.collection_control.as_ref().unwrap()).unwrap(),
        serde_json::json!({
            "category_field_id": "senses[].type",
            "amount_field_id": "senses[].range",
            "qualifier_field_id": "senses[].acuity",
        })
    );
    let embedded = editor.groups.iter().find(|g| g.id == "embedded").unwrap();
    assert_eq!(
        embedded
            .fields
            .iter()
            .filter(|f| f.definition.scope.is_none())
            .count(),
        17
    );
    assert!(embedded.fields.iter().all(|f| {
        f.definition
            .scope
            .as_deref()
            .unwrap_or(&f.definition.path)
            .starts_with("embedded.")
    }));
    let fields = editor
        .groups
        .iter()
        .flat_map(|g| &g.fields)
        .collect::<Vec<_>>();
    let speed = fields
        .iter()
        .find(|f| f.definition.id == "movement.speeds")
        .unwrap();
    assert_eq!(
        speed
            .collection_control
            .as_ref()
            .unwrap()
            .amount_field_id
            .as_deref(),
        Some("movement.speeds[].feet")
    );
    let price = fields
        .iter()
        .find(|f| f.definition.id == "physical.unit_price_gp")
        .unwrap();
    assert_eq!(price.definition.units.as_deref(), Some("gp"));
    assert_eq!(price.label, "Unit Price (gp)");
    assert_eq!(
        fields
            .iter()
            .find(|f| f.definition.id == "embedded.spells")
            .unwrap()
            .label,
        "Spells"
    );
    assert_eq!(
        fields
            .iter()
            .find(|f| f.definition.id == "embedded.equipment")
            .unwrap()
            .label,
        "Equipment"
    );
}

#[test]
fn multi_field_projection_reopens_without_record_wide_edges_or_duplicate_fields() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            let action = json!({"_id":"action0000000000","type":"action","name":"Field selection","system":{
                "description":{"value":"<p>Main text</p>","gm":"<p>Hidden text</p>"},
                "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.actions.Item.target0000000000"}]
            }});
            Ok(prepare_source_fixture(
                vec![
                    record("actions", "Item", action.clone()),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"target0000000000","type":"action","name":"Target"}),
                    ),
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"reader0000000000","name":"Reader","type":"npc","items":[action]}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let value = "/system/description/value".to_owned();
    let gm = "/system/description/gm".to_owned();
    for (key, owners) in [
        ("actions:action0000000000", vec![]),
        (
            "actors:reader0000000000",
            vec![atlas_domain::OwnedContentLocator {
                collection: "/items".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable("action0000000000".into()),
            }],
        ),
    ] {
        let mut request = RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            record_key: key.into(),
            owners,
            fields: vec![],
            spell_rank: None,
            expected_artifact_generation: None,
            source_fingerprint: None,
            passage: None,
        };
        let full = fixture.worker.record_detail_at(request.clone()).unwrap();
        assert!(
            full.relationships
                .iter()
                .any(|edge| edge.kind == "DeclaredGrant")
        );
        request.fields = vec![gm.clone(), value.clone(), gm.clone()];
        let view = fixture.worker.record_detail_at(request.clone()).unwrap();
        assert!(
            view.relationships
                .iter()
                .all(|edge| edge.kind != "DeclaredGrant")
        );
        assert!(view.selected.field.is_none());
        assert_eq!(
            view.selected_fields
                .iter()
                .collect::<std::collections::BTreeSet<_>>(),
            [&gm, &value].into_iter().collect()
        );
        assert_eq!(view.selected_fields.len(), 2);
        request.fields = view.selected_fields.clone();
        request.expected_artifact_generation = Some(view.artifact_generation.clone());
        assert_eq!(
            fixture.worker.record_detail_at(request.clone()).unwrap(),
            view
        );
        request.fields = vec![gm.clone(), gm.clone()];
        let single = fixture.worker.record_detail_at(request.clone()).unwrap();
        assert_eq!(single.selected.field.as_deref(), Some(gm.as_str()));
        assert!(single.selected_fields.is_empty());
        request.expected_artifact_generation = Some("old".into());
        assert_eq!(
            fixture
                .worker
                .record_detail_at(request)
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }
}

#[test]
fn defenses_only_skips_unrelated_activities_and_edges_and_retains_defense_facts() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"defender00000001","name":"Defender","type":"npc","system":{"details":{"publicNotes":"<p>Authored rules.</p>"},"attributes":{"ac":{"value":22},"hp":{"max":44},"immunities":[{"type":"fire"}]}},"items":[
                            {"_id":"action0000000001","type":"action","name":"Ward","system":{"selfEffect":{"name":"Ward","uuid":"Compendium.pf2e.effects.Item.effect0000000001"}}},
                            {"_id":"strike0000000001","type":"melee","name":"Claw","system":{"attackEffects":{"value":["unresolved-poison"]}}}
                        ]}),
                    ),
                    record(
                        "effects",
                        "Item",
                        json!({"_id":"effect0000000001","type":"effect","name":"Ward"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let request = RecordDetailRequest {
        include_character_sheet: false,
        include_similarity_family: false,
        include_build_choices: false,
        include_section_rendering: false,
        record_key: "actors:defender00000001".into(),
        owners: vec![],
        fields: vec![],
        passage: None,
        spell_rank: None,
        source_fingerprint: None,
        expected_artifact_generation: None,
    };
    let full = fixture.worker.record_detail_at(request.clone()).unwrap();
    assert!(!full.presentation.content.is_empty());
    assert!(
        fixture
            .worker
            .last_read_metrics()
            .non_content_relationship_queries
            >= 2
    );
    let (section, _) = fixture
        .worker
        .record_read_at(
            request,
            crate::RecordReadDetail::Full,
            vec![crate::RecordReadSection::Defenses],
        )
        .unwrap();
    let work = fixture.worker.last_read_metrics();
    assert_eq!(
        (
            work.source_body_decodes,
            work.prepared_content_batches,
            work.non_content_relationship_queries
        ),
        (1, 0, 0)
    );
    assert_eq!(section.presentation.identity, full.presentation.identity);
    assert!(section.presentation.content.is_empty());
    let (RecordBodyView::Creature(focused), RecordBodyView::Creature(full)) =
        (section.presentation.body, full.presentation.body)
    else {
        panic!("expected creature");
    };
    assert!(
        full.activities
            .value
            .unwrap()
            .iter()
            .any(|a| a.self_effect.value.is_some())
    );
    assert!(focused.activities.value.is_none());
    assert_eq!(focused.armor_class.value, Some(22.into()));
    assert_eq!(focused.maximum_hp.value, Some(44.into()));
    assert_eq!(
        (
            focused.armor_class,
            focused.maximum_hp,
            focused.hardness,
            focused.defense_notes,
            focused.saves,
            focused.immunities,
            focused.weaknesses,
            focused.resistances
        ),
        (
            full.armor_class,
            full.maximum_hp,
            full.hardness,
            full.defense_notes,
            full.saves,
            full.immunities,
            full.weaknesses,
            full.resistances
        )
    );
}

#[test]
fn adaptation_is_a_whole_record_reference() {
    use crate::records::{LoadedRecordDetail, ReadingProjection, RecordReadSection};

    let fixture = |pack, id, name| {
        record(
            pack,
            "Actor",
            json!({
                "_id": id,
                "type": "npc",
                "name": name,
                "system": {"details": {"publicNotes": "<p>Fixture creature.</p>"}},
            }),
        )
    };
    let (retrieval, _artifact) = open_source_fixture(
        vec![
            fixture(
                "pfs-season-7-bestiary",
                "Boi0rYXIXLQ2gee5",
                "Naiad Water Defender",
            ),
            fixture("pathfinder-npc-core", "AdZ4EklEmpHViycl", "Gang Leader"),
            fixture(
                "pfs-season-7-bestiary",
                "rooOa7FSBuJhAm9Z",
                "Captain Conziva",
            ),
            fixture("pathfinder-npc-core", "XrXTfNGxEWLE9Qqb", "Bosun"),
        ],
        false,
    )
    .unwrap();
    let request: RecordDetailRequest =
        serde_json::from_value(json!({"record_key": "pfs-season-7-bestiary:Boi0rYXIXLQ2gee5"}))
            .unwrap();
    let selection = request.into_selection();
    let loaded = LoadedRecordDetail::load(&retrieval, &selection).unwrap();

    for projection in [
        ReadingProjection::Full,
        ReadingProjection::Standard {
            include_grants: false,
        },
    ] {
        let (record, _) = loaded
            .project_with_excerpt(selection.clone(), projection, false)
            .unwrap();
        let link = record.adapted_from.unwrap();
        assert_eq!(link.record_key, "pathfinder-npc-core:AdZ4EklEmpHViycl");
        assert_eq!(link.title, "Gang Leader");
    }

    let (record, _) = loaded
        .project_with_excerpt(
            selection,
            ReadingProjection::Sections(&[RecordReadSection::Defenses]),
            false,
        )
        .unwrap();
    assert!(
        serde_json::to_value(record)
            .unwrap()
            .get("adapted_from")
            .is_none()
    );

    for (key, base) in [
        ("pathfinder-npc-core:AdZ4EklEmpHViycl", None),
        (
            "pfs-season-7-bestiary:rooOa7FSBuJhAm9Z",
            Some("pathfinder-npc-core:XrXTfNGxEWLE9Qqb"),
        ),
    ] {
        let request: RecordDetailRequest =
            serde_json::from_value(json!({"record_key": key})).unwrap();
        let selection = request.into_selection();
        let (record, _) = LoadedRecordDetail::load(&retrieval, &selection)
            .unwrap()
            .project_with_excerpt(selection, ReadingProjection::Full, false)
            .unwrap();
        assert!(record.adapted_from.is_none());
        assert_eq!(
            record
                .named_creature_links
                .as_ref()
                .and_then(|links| links.base.as_ref())
                .map(|link| link.record_key.as_str()),
            base,
        );
        if base.is_none() {
            assert!(record.creature_family.is_none());
        }
    }
}
