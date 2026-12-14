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
    for (id, pool) in [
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
        // Loremaster needs one batch for the offer journal and a separate
        // batch for the qualified prerequisite spans. Both are page-scoped.
        let field_batches = if id == atlas_record::progression::access::qualification::LOREMASTER {
            2
        } else {
            1
        };
        reader.reset_read_metrics();
        let graph = graph::record_paths(
            &reader,
            &key,
            ProgressionPathDirection::Outgoing,
            0,
            Some(atlas_app_model::ProgressionConnectionScope::Records),
            LIST_PAGE_SIZE,
        )
        .unwrap();
        eprintln!(
            "{id} graph entries={} reads={:?}",
            graph.record_routes.len(),
            reader.read_metrics()
        );
        let graph_reads = reader.read_metrics();
        assert_eq!(graph_reads.summary_batches, 1);
        assert!(graph_reads.prepared_content_batches <= field_batches);
        reader.reset_read_metrics();
        let list = access::feat_groups(
            &reader,
            &record,
            pool,
            ProgressionFeatGroupSelection::Any {},
            0,
            LIST_PAGE_SIZE,
        )
        .unwrap();
        let count = list
            .groups
            .iter()
            .map(|group| group.entries.len())
            .sum::<usize>();
        eprintln!(
            "{id} list entries={count} reads={:?}",
            reader.read_metrics()
        );
        let list_reads = reader.read_metrics();
        assert!(list_reads.summary_batches <= 2);
        assert!(list_reads.prepared_content_batches <= field_batches);
        assert!(count > 0 && count <= LIST_PAGE_SIZE);
    }
}
