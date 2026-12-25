use super::*;
use crate::progression::qualification_audit::audit_reader;
use std::collections::BTreeMap;

// Walk the actual emitted addresses, including narrower providers, without
// rebuilding the same collection for every page on the same generation.
fn walk(reader: &ChoiceProjection<'_>, visit: &Visit<'_>, expected: &BTreeSet<RecordKey>) -> usize {
    let mut seen = BTreeSet::new();
    let mut offset = 0;
    loop {
        let page = visit
            .options(reader, offset, false)
            .unwrap_or_else(|e| panic!("{:?} at {offset} {e:?}", visit.key));
        assert!(page.entries.len() <= LIST_PAGE_SIZE);
        for row in page.entries {
            let key = RecordKey::parse(&row.navigation.record_key).unwrap();
            assert!(
                expected.contains(&key) && seen.insert(key.clone()),
                "{:?} {key}",
                visit.key
            );
            if let Some(offer) = visit.active {
                assert!(offer.members.contains(&key));
                assert!(
                    !row.routes.is_empty(),
                    "missing route {:?} {} {key}",
                    visit.key,
                    offer.provider
                );
                for route in &row.routes {
                    assert_eq!(route.target, key.to_string());
                    assert_eq!(route.provider, offer.provider.to_string());
                }
            }
        }
        let Some(next) = page.next_offset else { break };
        assert_eq!(next, offset + LIST_PAGE_SIZE);
        offset = next;
    }
    assert_eq!(&seen, expected, "{:?}", visit.key);
    seen.len()
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_pool_visits() {
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let reader = ChoiceProjection::new(&retrieval).unwrap();
    let pools = reader
        .progression_pools(&reader.catalog, PoolQuery::All)
        .unwrap();
    let mut expected_reverse = BTreeMap::<RecordKey, BTreeSet<PoolKey>>::new();
    let (mut published, mut canonical, mut qualified) = (0, 0, 0);
    let mut largest = (0, 0);
    for (key, pool) in &pools.pools {
        let general = Visit::bind(&reader, key, &pools, None).unwrap();
        canonical += walk(&reader, &general, &pool.members);
        for member in &pool.members {
            expected_reverse
                .entry(member.clone())
                .or_default()
                .insert(key.clone());
        }
        let mut offset = 0;
        let mut sources = 0;
        loop {
            retrieval.reset_read_metrics();
            let page = general
                .sources(&reader, offset, false)
                .unwrap_or_else(|e| panic!("{key:?} {e:?}"));
            let metrics = retrieval.read_metrics();
            if page.entries.len() > largest.0 {
                largest = (page.entries.len(), metrics.sql_statements);
            }
            for source in page.entries {
                let offer = &pool.offers[sources];
                assert_eq!(id(&source.provider.subject), offer.provider.to_string());
                let link = source.choice;
                let next = Visit::bind(&reader, key, &pools, link.visit_scope.as_deref())
                    .unwrap_or_else(|e| panic!("{key:?} {} {e:?}", offer.provider));
                assert_eq!(
                    link.option_count,
                    (!offer.members.is_empty()
                        && offer.spell.as_ref().is_none_or(|s| s.is_selection()))
                    .then_some(offer.members.len()),
                    "{key:?} {}",
                    offer.provider
                );
                assert_eq!(next.members(), &offer.members, "{key:?} {}", offer.provider);
                qualified += walk(&reader, &next, &offer.members);
                sources += 1;
                published += 1;
            }
            let Some(next) = page.next_offset else { break };
            assert_eq!(next, sources);
            offset = next;
        }
        assert_eq!(sources, pool.offers.len());
    }
    let keys = expected_reverse.keys().cloned().collect();
    let actual = reader
        .progression_pool_memberships(&reader.catalog, &keys)
        .unwrap();
    for (k, v) in &expected_reverse {
        assert_eq!(actual.get(k), Some(v), "{k}");
    }
    assert_eq!(actual.len(), expected_reverse.len());
    eprintln!(
        "{} pools, {canonical} memberships, {} reverse records, {published} sources, {qualified} qualified rows. {} sources on largest page cost {} SQL statements.",
        pools.pools.len(),
        actual.len(),
        largest.0,
        largest.1
    );
    assert!(largest.0 > 5 && largest.1 < largest.0);
}

fn id(s: &ProgressionSubject) -> &str {
    match s {
        ProgressionSubject::Record { record_key } => record_key,
        _ => panic!(),
    }
}
