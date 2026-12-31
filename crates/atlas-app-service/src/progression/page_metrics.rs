//! Compare pinned-corpus query counts against the same first page on a prior revision.
use super::*;
use atlas_app_model::{
    ProgressionDirectionEvidence, ProgressionDirectionGraph, ProgressionDirectionRequest,
    ProgressionDirectionTarget as Target, ProgressionDirectionVisit, ProgressionSubject,
    ProgressionSubjectRead, ProgressionSubjectRequest, ProgressionSubjectResult,
};
use atlas_record::progression::class_sources::CLASSES;

#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn audit_selected_page_reads() {
    let path =
        std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").expect("ATLAS_AUDIT_INDEX"));
    let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(path),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let reader = AtlasRetrievalService::from_index(
        runtime.open_index().unwrap(),
        atlas_domain::SearchProfileId::new("bge-base"),
    );
    for (id, expected_grants, max_decodes, open_only) in [
        ("classfeatures:oADE2kM43wpF7MT5", 1, 5, true),
        ("feats-srd:7UDWeLq8OAL04gHR", 1, 1, true),
        ("feats-srd:QnB5ArlO4wlRXQ2E", 2, 1, false),
        ("feats-srd:AJHMnoK9Xp1DTj4g", 1, 1, false), // Clan Lore
        ("feats-srd:3urmaBBJ1obyU90b", 1, 2, false), // inherited schedule
        ("feats-srd:oQ6EZRFXbHWCx08C", 2, 2, false), // prior training and connected record
    ] {
        reader.reset_read_metrics();
        let page = graph::record_paths(
            &reader,
            &RecordKey::parse(id).unwrap(),
            ProgressionPathDirection::Outgoing,
            0,
            Some(atlas_app_model::ProgressionConnectionScope::Outcomes),
            LIST_PAGE_SIZE,
            Default::default(),
        )
        .unwrap();
        let metrics = reader.read_metrics();
        eprintln!(
            "{id} grant bytes={} reads={metrics:?}",
            serde_json::to_vec(&page).unwrap().len()
        );
        assert_eq!(page.grants.len(), expected_grants);
        assert!(metrics.source_body_decodes <= max_decodes);
        assert!(metrics.summary_batches <= 1);
        assert!(page.next_offset.is_none());
        if id == "feats-srd:3urmaBBJ1obyU90b" {
            let levels = page
                .links
                .iter()
                .filter_map(|link| {
                    use atlas_app_model::{ProgressionPathAccessKind, ProgressionPathAccessView};
                    let ProgressionPathAccessView::Relation(route) = &link.route else {
                        return None;
                    };
                    let ProgressionPathAccessKind::Effect { outcome } = &route.kind else {
                        return None;
                    };
                    let atlas_domain::Effect::Proficiency(p) = &outcome.effect else {
                        return None;
                    };
                    Some((p.level, route.level))
                })
                .collect::<Vec<_>>();
            assert_eq!(
                levels,
                [
                    (None, None),
                    (Some(3), Some(8)),
                    (Some(7), Some(8)),
                    (Some(15), Some(15))
                ]
            );
        }
        if open_only {
            assert!(page.links.is_empty());
        }
    }
    const WRESTLER: &str = "feats-srd:5npovgLMUlvtot2J";
    for (id, pool) in [
        (
            WRESTLER,
            atlas_app_model::ProgressionAccessPoolKind::ArchetypeFeats,
        ),
        (
            "classes:8zn3cD6GSmoo1LW4",
            atlas_app_model::ProgressionAccessPoolKind::ClassFeats,
        ),
        (
            "feats-srd:lyD6eXl4wc7Pq61q",
            atlas_app_model::ProgressionAccessPoolKind::ArchetypeFeats,
        ),
        (
            "feats-srd:U6rhukKZTA3TLWvf",
            atlas_app_model::ProgressionAccessPoolKind::ArchetypeFeats,
        ),
    ] {
        let key = RecordKey::parse(id).unwrap();
        let record = reader
            .get_records(GetRecordsRequest {
                record_keys: std::slice::from_ref(&key),
            })
            .unwrap()
            .records
            .pop()
            .unwrap();
        reader.reset_read_metrics();
        let graph = graph::record_paths(
            &reader,
            &key,
            ProgressionPathDirection::Outgoing,
            0,
            Some(atlas_app_model::ProgressionConnectionScope::Records),
            LIST_PAGE_SIZE,
            Default::default(),
        )
        .unwrap();
        eprintln!(
            "{id} graph entries={} reads={:?}",
            graph.record_routes.len(),
            reader.read_metrics()
        );
        let graph_reads = reader.read_metrics();
        assert_eq!(graph_reads.summary_batches, 1);
        assert!(graph_reads.prepared_content_batches <= 1);
        let read = |full| {
            reader.reset_read_metrics();
            let started = std::time::Instant::now();
            let list = access::from_pool(
                &mut access::Projection::new(&reader, full, Default::default()),
                &record,
                pool,
                0,
                LIST_PAGE_SIZE,
            )
            .unwrap();
            let elapsed = started.elapsed();
            let count = list.entries.len();
            let bytes = serde_json::to_vec(&list).unwrap().len();
            let reads = reader.read_metrics();
            eprintln!(
                "{id} full={full} entries={count} bytes={bytes} reads={reads:?} elapsed={elapsed:?}"
            );
            assert!(reads.summary_batches <= 2);
            assert!(reads.prepared_content_batches <= 1);
            assert!(count > 0 && count <= LIST_PAGE_SIZE);
            (list, reads)
        };
        let (_, compact_reads) = read(false);
        let (full, full_reads) = read(true);
        assert_eq!(compact_reads, full_reads, "evidence must not add queries");
        if id == WRESTLER {
            let mut nonempty = 0;
            let mut matched = 0;
            for entry in &full.entries {
                let atlas_app_model::ProgressionRequirementCoverage::Included {
                    tree,
                    witnesses,
                    ..
                } = &entry.requirements
                else {
                    panic!("missing ordinary requirements")
                };
                nonempty += usize::from(!tree.is_empty());
                matched += witnesses.len();
            }
            assert_eq!((nonempty, matched), (12, 11));
        }
    }
}

#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn evidence_skips_choice_preparation_and_visits_share_one_scan_per_read() {
    use crate::executor::RetrievalExecutor;
    use serde_json::json;
    let options = atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(
                std::env::var_os("ATLAS_AUDIT_INDEX")
                    .expect("ATLAS_AUDIT_INDEX")
                    .into(),
            ),
            ..Default::default()
        },
        ..Default::default()
    };
    let command = AtlasAppService::fixture_command(options.clone()).unwrap();
    let runtime = atlas_runtime::AtlasRuntime::resolve(options).unwrap();
    let pool = AtlasAppService::fixture_pool(RetrievalExecutor::start(runtime.into()).unwrap());
    let read = |service: &AtlasAppService, id: &str, read, choices| {
        service
            .read_progression_page(
                ProgressionRecordInput::Key(RecordKey::parse(id).unwrap()),
                read,
                None,
                PageOptions {
                    include_build_choices: choices,
                    include_option_counts: choices,
                    include_access_dependents: !choices,
                    ..Default::default()
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
    };
    let evidence = || ProgressionRead::SearchMatches {
        filter: serde_json::from_value(json!({
            "kind":"progression_from", "record_key":"feats-srd:HkbP5zbN2meRiP7w",
            "link_types":["offers"], "mode":"direct"
        }))
        .unwrap(),
        number: 1,
    };
    let weapon = "spells-srd:sUr5KCpeE6AXfvPp";
    let expected = serde_json::to_value(read(&command, weapon, evidence(), false)).unwrap();
    assert_eq!(
        expected["result"]["actions"][0]["contributor"],
        "classfeatures:8dAm3ULUqaK4N5a7"
    );
    for flags in [true, false] {
        let result = read(&pool, weapon, evidence(), flags);
        let metrics = pool.last_read_metrics();
        eprintln!("evidence choices={flags} {metrics:?}");
        assert_eq!(metrics.selector_catalog_scans, 0);
        assert_eq!(serde_json::to_value(result).unwrap(), expected);
    }
    for id in [
        "feats-srd:HkbP5zbN2meRiP7w",
        weapon,
        "classfeatures:8dAm3ULUqaK4N5a7",
    ] {
        let graph = || ProgressionRead::GraphRoot {};
        let expected = serde_json::to_value(read(&command, id, graph(), true)).unwrap();
        for _ in 0..2 {
            let result = read(&pool, id, graph(), true);
            let metrics = pool.last_read_metrics();
            eprintln!("{id} {metrics:?}");
            assert_eq!(metrics.selector_catalog_scans, 1);
            assert!(metrics.selector_catalog_rows > 0);
            assert_eq!(serde_json::to_value(result).unwrap(), expected);
        }
    }
}

// Visible members after adding Fighter's level-seven General feat options.
// Preserve the exact records even when display order changes on a new pin.
const FIGHTER_MEMBERS: [&str; 21] = [
    "sMm0UfYxEPpq2Yzd",
    "t3btih0O5RUwWynt",
    "urQZwmzg2kS53vd5",
    "N8Xz5fuW6o7GW124",
    "c9fHUSI5lRdXu1Ic",
    "Ux73dmoF8KnavyUD",
    "gUqvezs2zzoTXFAI",
    "KpFetnUqTiweypZk",
    "C0Tcelg3BAPhML6J",
    "2kwXTUjYYhoAGySr",
    "sMCpihnBEpx18GBD",
    "xQMz6eDgX75WX2ce",
    "P9HCz0uR6xPHuw72",
    "5ttqjN59TWIMImc3",
    "WC4xLBGmBsdOdHWu",
    "jDdOqFmZLwE4dblQ",
    "BqceQIKE0lwIS98s",
    "NMbOfl885pn0Yzu9",
    "ASy9AKEIRxPYUi5o",
    "3G8xUlgCjRmRJNfP",
    "d8AjCqU30z7IOpos",
];

fn fighter_targets(
    reader: &AtlasRetrievalService,
    service: &AtlasAppService,
    level: u8,
    ids: &[&str],
) -> Vec<Target> {
    let fighter = CLASSES.iter().find(|c| c.slug == "fighter").unwrap();
    let class = RecordKey::parse(&format!("classes:{}", fighter.id)).unwrap();
    let levels = reader
        .class_schedule(&class)
        .unwrap()
        .unwrap()
        .general_levels
        .value
        .unwrap();
    let pos = levels.iter().position(|&n| n == level).unwrap();
    let link = scheduled_link(
        &class,
        atlas_app_model::ClassScheduleKind::GeneralFeat,
        level,
        pos,
    )
    .unwrap()
    .unwrap();
    let ProgressionSubject::Choice { key } = link.subject else {
        unreachable!()
    };
    let members = ids
        .iter()
        .map(|id| format!("feats-srd:{id}"))
        .collect::<Vec<_>>();
    let response = service
        .progression_subject(
            ProgressionSubjectRequest {
                key,
                visit_scope: None,
                artifact_generation: reader.artifact_generation().unwrap(),
                read: ProgressionSubjectRead::ChoiceMembers {
                    members: members.clone(),
                },
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    let ProgressionSubjectResult::ChoiceMembers { page, .. } = response.result else {
        unreachable!()
    };
    let mut scopes = page
        .entries
        .into_iter()
        .map(|entry| {
            (
                entry.navigation.record_key,
                entry.actions[0].visit_scope.clone().unwrap(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    members
        .into_iter()
        .map(|record_key| Target {
            visit_scope: Some(scopes.remove(&record_key).unwrap()),
            record_key,
        })
        .collect()
}

#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn audit_graph_directions() {
    use crate::executor::RetrievalExecutor;
    let path = std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap());
    let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(path),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let snapshot = runtime.read_workspace().unwrap();
    let reader = snapshot.retrieval();
    let generation = reader.artifact_generation().unwrap();
    let executor = RetrievalExecutor::start(runtime.into()).unwrap();
    let service = AtlasAppService::fixture_pool(executor.clone());
    let targets = fighter_targets(reader, &service, 7, &FIGHTER_MEMBERS);
    let other = fighter_targets(reader, &service, 11, &FIGHTER_MEMBERS[..1]);
    drop(snapshot);
    let batch = |targets: &[Target]| {
        executor.fail_after_submissions(1);
        let start = std::time::Instant::now();
        let response = service
            .progression_graph_directions(
                ProgressionDirectionRequest {
                    artifact_generation: generation.clone(),
                    visits: targets.to_vec(),
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap();
        let elapsed = start.elapsed();
        assert_eq!(executor.remaining_submission_budget(), Some(0));
        assert_eq!(response.artifact_generation, generation);
        assert_eq!(response.visits.len(), targets.len());
        for (visit, target) in response.visits.iter().zip(targets) {
            assert_eq!(visit.record_key, target.record_key);
            assert_eq!(visit.visit_scope, target.visit_scope);
        }
        let bytes = serde_json::to_vec(&response).unwrap().len();
        let metrics = service.last_read_metrics();
        eprintln!(
            "directions {} visits {bytes} bytes {elapsed:?} {metrics:?}",
            targets.len()
        );
        assert!(bytes <= 512 * 1024);
        assert_eq!(metrics.selector_catalog_scans, 1);
        (response.visits, metrics)
    };
    for (family, max_statements, ids) in [
        (
            "Gate",
            240,
            &[
                "classfeatures:X11Y3T1IzmtNqGMV",
                "classfeatures:dEm00L1XFXFCH2wS",
                "classfeatures:PfeDtJBJdUun0THS",
                "classfeatures:21JjdNW0RQ2LfaH3",
                "classfeatures:MvunDFH8Karxee0t",
                "classfeatures:8X8db58vKx21L0Dr",
            ][..],
        ),
        (
            "Bloodline",
            155,
            &[
                "classfeatures:3qqvnC2U8W26yae7",
                "classfeatures:vhW3glAaEfq2DKrw",
                "classfeatures:w5koctOVrEcpxTIq",
                "classfeatures:o39zQMIdERWtmBSB",
                "classfeatures:ZHabYxSgYK0XbjhM",
                "classfeatures:RXRnJcG4XSabZ35a",
            ][..],
        ),
        (
            "ancestry",
            135,
            &[
                "feats-srd:kCO4r8NOm8E2T3eH",
                "feats-srd:NIUSBGMmdqhkYtmo",
                "ancestries:PgKmsA2aKdbLU6O0",
            ][..],
        ),
    ] {
        let mut siblings = ids
            .iter()
            .map(|key| Target {
                record_key: (*key).into(),
                visit_scope: None,
            })
            .collect::<Vec<_>>();
        eprintln!("unscoped {family}");
        let (visits, metrics) = batch(&siblings);
        siblings.reverse();
        let (mut reverse, reverse_metrics) = batch(&siblings);
        reverse.reverse();
        assert_eq!(visits, reverse);
        assert_eq!(metrics, reverse_metrics);
        assert_eq!(metrics.native_ancestry_scans, 1);
        assert_eq!(metrics.provider_pool_probes, 2);
        assert!(metrics.sql_statements <= max_statements);
        for visit in &visits {
            executor.fail_after_submissions(4);
            compare_full_reader(&service, &generation, visit);
        }
    }
    let (one, small) = batch(&targets[..1]);
    let (all, large) = batch(&targets);
    assert_eq!(one, all[..1]);
    for (metrics, count) in [(small, 1), (large, 21)] {
        assert_eq!(metrics.native_ancestry_scans, 1);
        assert_eq!(metrics.class_schedule_reads, 1);
        assert_eq!(metrics.feat_slot_pool_loads, 1);
        assert_eq!(metrics.provider_pool_probes, 1);
        assert_eq!(metrics.provider_pool_loads, 0);
        assert_eq!(metrics.selector_slot_queries, 1);
        assert_eq!(metrics.source_body_decodes, 0);
        assert_eq!(metrics.progression_path_pages, count * 2);
    }
    assert_eq!(small.selector_catalog_rows, large.selector_catalog_rows);
    assert_eq!(small.selector_slot_rows, large.selector_slot_rows);
    assert!(large.sql_statements <= 470);
    assert!(large.summary_batches <= 43);
    assert!(large.prepared_content_batches <= 7);
    assert!(all.iter().all(complete));
    let mut reversed = targets.clone();
    reversed.reverse();
    let (mut backwards, backwards_metrics) = batch(&reversed);
    backwards.reverse();
    assert_eq!(all, backwards);
    assert_eq!(large, backwards_metrics);
    let (eleven, _) = batch(&other);
    let pair = [targets[0].clone(), other[0].clone()];
    let (both, metrics) = batch(&pair);
    assert_eq!(metrics.feat_slot_pool_loads, 2);
    assert_eq!(metrics.class_schedule_reads, 2);
    assert_eq!(metrics.native_ancestry_scans, 1);
    assert_eq!(metrics.provider_pool_probes, 1);
    assert_eq!(both, [one[0].clone(), eleven[0].clone()]);
    assert_ne!(one[0].evidence, eleven[0].evidence);
    let (opposite, _) = batch(&[pair[1].clone(), pair[0].clone()]);
    assert_eq!(both.into_iter().rev().collect::<Vec<_>>(), opposite);

    let mut mixed = vec![targets[0].clone()];
    mixed.extend(CLASSES.iter().take(9).map(|class| Target {
        record_key: format!("classes:{}", class.id),
        visit_scope: None,
    }));
    mixed.extend_from_slice(&targets[1..]);
    // Even after all work is spent, a wrong member scope is unavailable,
    // while a valid member with omitted families still has evidence.
    mixed.push(Target {
        record_key: targets[0].record_key.clone(),
        visit_scope: targets[1].visit_scope.clone(),
    });
    mixed.push(Target {
        record_key: "feats-srd:prerequisite9999".into(),
        visit_scope: None,
    });
    assert_eq!(mixed.len(), 32);
    let (truncated, metrics) = batch(&mixed);
    assert_eq!(truncated[0], one[0]);
    assert!(truncated[..30].iter().all(|v| v.evidence.is_some()));
    assert_eq!(truncated[29].evidence, Some(Default::default()));
    assert!(truncated[30..].iter().all(|v| v.evidence.is_none()));
    assert!(metrics.progression_path_pages <= 16);
    assert!(metrics.provider_pool_loads <= 14);
    assert!(metrics.sql_statements <= 450);

    // The incoming native ancestry offer needs a different catalog from the
    // outgoing view of a plain feat.
    let (plain, plain_metrics) = batch(&[Target {
        record_key: "feats-srd:kCO4r8NOm8E2T3eH".into(),
        visit_scope: None,
    }]);
    assert_eq!(plain_metrics.provider_pool_probes, 2);
    assert!(complete(&plain[0]));
    let reverse = plain[0]
        .evidence
        .as_ref()
        .unwrap()
        .incoming
        .as_ref()
        .unwrap();
    assert!(
        reverse
            .decisions
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .any(|choice| matches!(choice.subject, ProgressionSubject::Pool { .. }))
    );
    for visits in [&all, &eleven, &plain] {
        let start = std::time::Instant::now();
        let mut sql = 0;
        for visit in visits {
            executor.fail_after_submissions(4);
            sql += compare_full_reader(&service, &generation, visit);
            assert_eq!(executor.remaining_submission_budget(), Some(0));
        }
        eprintln!(
            "four full first pages for {} addresses {sql} statements {:?}",
            visits.len(),
            start.elapsed()
        );
        if visits.len() == 21 {
            assert!(large.sql_statements < sql / 2);
        }
    }
}

fn complete(visit: &ProgressionDirectionVisit) -> bool {
    visit.evidence.as_ref().is_some_and(|e| {
        e.prerequisites.is_some()
            && e.required_by.is_some()
            && e.incoming.is_some()
            && e.outgoing.is_some()
    })
}

fn compare_full_reader(
    service: &AtlasAppService,
    generation: &str,
    visit: &ProgressionDirectionVisit,
) -> usize {
    let mut sql = 0;
    let mut read = |read| {
        let result = service
            .record_progression(
                ProgressionRequest {
                    artifact_generation: generation.into(),
                    record_key: visit.record_key.clone(),
                    visit_scope: visit.visit_scope.clone(),
                    list_page: false,
                    read,
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .result;
        sql += service.last_read_metrics().sql_statements;
        result
    };
    let ProgressionResult::Prerequisites { prerequisites } =
        read(ProgressionRead::Prerequisites {})
    else {
        unreachable!()
    };
    let ProgressionResult::RequiredBy { mut page } =
        read(ProgressionRead::RequiredBy { offset: 0 })
    else {
        unreachable!()
    };
    page.prompts.clear();
    let mut graph = |direction| {
        let ProgressionResult::Graph { mut page, .. } = read(ProgressionRead::Graph {
            direction,
            offset: 0,
            scope: None,
        }) else {
            unreachable!()
        };
        // Direction witnesses omit grant blocks. Keep the exact outcome and
        // occurrence, dropping only its pointer into the omitted blocks.
        for link in &mut page.links {
            if let atlas_app_model::ProgressionPathAccessView::Relation(relation) = &mut link.route
                && let atlas_app_model::ProgressionPathAccessKind::Effect { outcome } =
                    &mut relation.kind
            {
                outcome.grant_id = None;
            }
        }
        if let Some(decisions) = &mut page.decisions {
            decisions.qualifications.clear();
            if let Some(options) = &mut decisions.direct_options {
                options.instructions.clear();
                options.prompts.clear();
            }
        }
        ProgressionDirectionGraph {
            links: page.links,
            contributions: page.contributions,
            facts: page.facts,
            record_routes: page.record_routes,
            decisions: page.decisions,
            next_offset: page.next_offset,
        }
    };
    let expected = ProgressionDirectionEvidence {
        prerequisites: Some(prerequisites),
        required_by: Some(page),
        incoming: Some(graph(ProgressionPathDirection::Incoming)),
        outgoing: Some(graph(ProgressionPathDirection::Outgoing)),
    };
    fn without_counts(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("option_count");
                fields.values_mut().for_each(without_counts);
            }
            serde_json::Value::Array(list) => list.iter_mut().for_each(without_counts),
            _ => {}
        }
    }
    let mut expected = serde_json::to_value(expected).unwrap();
    let mut actual = serde_json::to_value(&visit.evidence).unwrap();
    without_counts(&mut actual);
    without_counts(&mut expected);
    for field in ["prerequisites", "required_by", "incoming", "outgoing"] {
        // The Draconic Bloodline's outgoing family exceeds the atomic 96 KiB
        // limit even after dropping counts. Its other three families must fit.
        if field == "outgoing" && visit.record_key == "classfeatures:ZHabYxSgYK0XbjhM" {
            assert!(serde_json::to_vec(&expected[field]).unwrap().len() > 96 * 1024);
            assert!(actual[field].is_null());
            continue;
        }
        assert_eq!(
            actual[field], expected[field],
            "{} {field}",
            visit.record_key
        );
    }
    sql
}
