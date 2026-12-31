//! Exercise a small synthetic publication without the pinned source.
use super::*;
use crate::{PoolKey, PoolQuery};
use atlas_record::progression::access::selectable::Pool;

fn key(id: &str) -> RecordKey {
    format!("items:{id}").parse().unwrap()
}

#[test]
fn collections_are_independent_of_offers_and_selector_limits() {
    let (mut input, hash) = progression_fixture(BTreeMap::from([(
        "classfeatures".into(),
        Some("sf2e".into()),
    )]));
    let origin = key("paragonexample01");
    let mut records = vec![
        record(
            "items",
            "Item",
            json!({"_id":"dwarfexample0001","name":"Dwarf","type":"ancestry","system":{"traits":{"value":["dwarf","humanoid"]}}}),
        ),
        record(
            "items",
            "Item",
            json!({"_id":"heritageexact001","name":"Heritage","type":"heritage","system":{"ancestry":{"uuid":"Compendium.pf2e.items.Item.dwarfexample0001","slug":"dwarf","name":"Dwarf"},"traits":{"value":[]}}}),
        ),
    ];
    for (id, category, traits, level) in [
        ("paragonexample01", "general", vec!["general"], 3),
        ("skillfeatgeneral", "skill", vec!["general", "skill"], 7),
        ("dwarffeatexample", "ancestry", vec!["dwarf"], 1),
        ("lineageexample01", "ancestry", vec!["dwarf", "lineage"], 1),
        ("otherdwarffeat01", "ancestry", vec!["dwarf"], 5),
        ("universalsample1", "ancestry", vec!["ancestry"], 1),
        ("foreignexample01", "ancestry", vec!["dwarf"], 1),
    ] {
        let pack = if id.starts_with("foreign") {
            "classfeatures"
        } else {
            "items"
        };
        records.push(record(pack,"Item",json!({"_id":id,"name":id,"type":"feat","system":{"category":category,"traits":{"value":traits},"level":{"value":level}}})));
    }
    for r in &mut records {
        r.preparation_context_hash.clone_from(&hash);
    }
    input.records.extend(records);
    input.context.source_file_count = input.records.len();
    synchronize_fixture_terms(&mut input);
    let (_folder, path) = build(&input);
    // Write one checked selector to the synthetic publication only. The
    // corpus audit separately exercises its source identity and declaration.
    let slot = Pool::AncestralParagon;
    let terms = json!({"source":{"record":origin,"owners":[],"field":slot.field()},"slots":[slot.mechanism(3)]});
    Connection::open(&path).unwrap().execute(
        "INSERT INTO record_progression(record_id,part,selectors_json) SELECT record_id,0,?1 FROM records WHERE key=?2
         ON CONFLICT(record_id,part) DO UPDATE SET selectors_json=excluded.selectors_json",
        params![terms.to_string(),origin.to_string()]
    ).unwrap();
    let reader = crate::test_support::open_reader(&path).unwrap();
    // Different anchors within one snapshot share only the admitted selector data.
    let catalog = reader.build_catalog(None, None, true).unwrap();
    reader
        .build_catalog(Some(&BTreeSet::new()), Some(&origin), false)
        .unwrap();
    let metrics = reader.read_metrics();
    assert_eq!(metrics.selector_catalog_scans, 1);
    assert!(metrics.selector_catalog_rows > 0);
    let reopened = crate::test_support::open_reader(&path).unwrap();
    reopened.build_catalog(None, None, false).unwrap();
    assert_eq!(reopened.read_metrics().selector_catalog_scans, 1);
    let overlap = key("skillfeatgeneral");
    let offered = reader
        .progression_pools(&catalog, PoolQuery::Provider(&overlap))
        .unwrap();
    assert!(offered.pools.is_empty());
    let pools = reader
        .progression_pools(&catalog, PoolQuery::Record(&overlap))
        .unwrap();
    assert_eq!(
        pools
            .memberships(&overlap)
            .cloned()
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([PoolKey::General, PoolKey::Skill])
    );
    assert!(pools.pools[&PoolKey::General].offers.is_empty());
    let dwarf = PoolKey::Ancestry("dwarf".into());
    reader.reset_read_metrics();
    let directions = reader
        .direction_catalogs(&[origin.clone(), overlap.clone()], false)
        .unwrap();
    let member = &directions[&overlap];
    let joined = reader
        .progression_pools(member, PoolQuery::Record(&overlap))
        .unwrap();
    assert!(joined.pools.keys().eq(pools.pools.keys()));
    assert!(
        reader
            .progression_pools(member, PoolQuery::Provider(&overlap))
            .unwrap()
            .pools
            .is_empty()
    );
    let provider = reader
        .progression_pools(&directions[&origin], PoolQuery::Provider(&origin))
        .unwrap();
    assert_eq!(provider.pools.keys().collect::<Vec<_>>(), [&dwarf]);
    assert_eq!(reader.read_metrics().provider_pool_probes, 1);
    // A different owner cannot reuse the member's empty provider result.
    let other = reader
        .progression_pools(member, PoolQuery::Provider(&origin))
        .unwrap();
    assert!(other.pools.keys().eq(provider.pools.keys()));
    assert_eq!(reader.read_metrics().provider_pool_probes, 2);
    let pool = reader
        .progression_pools(&catalog, PoolQuery::Pool(&dwarf))
        .unwrap();
    let first = key("dwarffeatexample");
    let universal = key("universalsample1");
    assert_eq!(
        pool.pools[&dwarf].members,
        BTreeSet::from([
            first.clone(),
            key("lineageexample01"),
            key("otherdwarffeat01")
        ])
    );
    let selection = reader.selection_domains(&origin).unwrap().remove(0);
    assert_eq!(
        selection.members,
        BTreeSet::from([first.clone(), universal.clone()])
    );
    assert_eq!(selection.universal, BTreeSet::from([universal]));
    assert_eq!(selection.pools[&dwarf], BTreeSet::from([first]));
    assert_eq!(
        pool.from_provider(&origin).next().unwrap().1.members,
        selection.pools[&dwarf]
    );
    let empty = reader
        .selection_pool_page(&origin, 0, 1, true, Some(&BTreeSet::new()))
        .unwrap();
    assert!(empty.entries.is_empty() && !empty.has_more);
    assert!(reader.selection_receipts(&origin).unwrap().is_empty());
}
