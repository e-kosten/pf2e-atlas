//! Compare pinned-corpus query counts against the same first page on a prior revision.
use super::*;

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
        None,
    )
    .unwrap();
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
        (WRESTLER, ProgressionFeatGroupPool::Archetype {}),
        (
            "classes:8zn3cD6GSmoo1LW4",
            ProgressionFeatGroupPool::Class {},
        ),
        (
            "feats-srd:lyD6eXl4wc7Pq61q",
            ProgressionFeatGroupPool::Archetype {},
        ),
        (
            "feats-srd:U6rhukKZTA3TLWvf",
            ProgressionFeatGroupPool::Archetype {},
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
            let list = access::feat_groups(
                &mut access::Projection::new(&reader, full, Default::default()),
                &record,
                pool.clone(),
                ProgressionFeatGroupSelection::Any {},
                0,
                LIST_PAGE_SIZE,
            )
            .unwrap();
            let elapsed = started.elapsed();
            let count = list
                .groups
                .iter()
                .map(|group| group.entries.len())
                .sum::<usize>();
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
            for entry in full.groups.iter().flat_map(|group| &group.entries) {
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
