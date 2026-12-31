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
        for member in &pool.members {
            expected_reverse
                .entry(member.clone())
                .or_default()
                .insert(key.clone());
        }
        if let PoolKey::Decision(choice) = key {
            canonical += pool.members.len();
            for offer in &pool.offers {
                let PoolSource::Decision(d) = &offer.source else {
                    panic!()
                };
                let route = reader
                    .catalog
                    .from_provider(&offer.provider)
                    .find(|r| r.decision == *d)
                    .unwrap();
                assert_eq!(offer.members, route.candidates);
                for (scope, members) in reader.audit_domains(route) {
                    assert_eq!(scope.choice, *choice);
                    let link = choices::link(&scope, Some(route), None).unwrap();
                    qualified += walk_choice(&reader, offer, &link, &members);
                    published += 1;
                }
            }
            continue;
        }
        let general = Visit::bind(&reader, key, &pools, None).unwrap();
        canonical += walk(&reader, &general, &pool.members);
        let mut offset = 0;
        let mut sources = 0;
        let mut catalogs = BTreeMap::new();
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
                // Independently compare the public steps for ordinary access
                // to the same catalog. A source's immediate award is local.
                if let Some(cap) = catalog_cap(offer)
                    && !offer.members.is_empty()
                {
                    let step = link.step.as_ref().unwrap();
                    let domain = (&offer.members, &offer.conditional_members, cap);
                    if let Some((pool_id, origin)) =
                        catalogs.insert(domain, (step.pool.clone(), step.offer.clone()))
                    {
                        assert_eq!(pool_id, step.pool, "{key:?} {}", offer.provider);
                        assert_ne!(origin, step.offer, "{key:?} {}", offer.provider);
                    }
                }
                if link.role == ProgressionLinkRole::Comparison
                    || source.through.is_some()
                    || offer.spell.as_ref().is_some_and(|s| !s.is_selection())
                {
                    let forged = Route::offer(offer).unwrap().scope(key).unwrap();
                    assert!(
                        Visit::bind(&reader, key, &pools, forged.as_deref()).is_err(),
                        "{key:?}"
                    );
                }
                if link.role == ProgressionLinkRole::Comparison {
                    qualified += walk_choice(&reader, offer, &link, &offer.members);
                    sources += 1;
                    published += 1;
                    continue;
                }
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
    audit_reverse_links(&reader, &pools, &expected_reverse);
    eprintln!(
        "{} pools, {canonical} memberships, {} reverse records, {published} sources, {qualified} qualified rows. {} sources on largest page cost {} SQL statements.",
        pools.pools.len(),
        actual.len(),
        largest.0,
        largest.1
    );
    assert!(largest.0 > 5 && largest.1 < largest.0);
}

// Outer None denotes an independent role or a special eligibility rule.
// The inner limit comes from the declaration, before any browsing filter.
fn catalog_cap(offer: &PoolOffer) -> Option<Option<u8>> {
    use atlas_domain::AccessSelection;
    use atlas_record::progression::{access::AccessMechanism, decisions::Terms::*};
    match &offer.source {
        PoolSource::Native | PoolSource::Heritage(_) => Some(None),
        PoolSource::Decision(d) => match d.mode {
            Adopted | Adaptive | Previous | Remnants | Cultural | Goblin | Oread | Skill
            | Officer => Some(None),
            General | Fury | InstinctAbility | Wizard | Monk => Some(Some(1)),
            AdvancedGeneral => Some(Some(7)),
            _ => None,
        },
        PoolSource::Selector { mechanism, .. } => match mechanism.as_ref() {
            AccessMechanism::Selectable {
                selection: AccessSelection::GeneralFeat { level, .. },
                ..
            } => Some(Some(*level)),
            _ => None,
        },
        _ => None,
    }
}

fn walk_choice(
    reader: &ChoiceProjection<'_>,
    offer: &PoolOffer,
    link: &ProgressionLinkView,
    expected: &BTreeSet<RecordKey>,
) -> usize {
    let ProgressionSubject::Choice { key } = &link.subject else {
        panic!()
    };
    let mut seen = BTreeSet::new();
    loop {
        let request = ProgressionSubjectRequest {
            visit_scope: link.visit_scope.clone(),
            artifact_generation: reader.artifact_generation().unwrap(),
            key: key.clone(),
            read: ProgressionSubjectRead::ChoiceOptions { offset: seen.len() },
        };
        let result = if crate::progression::paths::selector::is_key(key) {
            crate::progression::paths::selector::read(reader, &request)
        } else {
            choices::subject(reader, &request)
        };
        let ProgressionSubjectResult::ChoiceOptions { page, .. } =
            result.unwrap_or_else(|e| panic!("{} {:?} {e:?}", offer.provider, request.visit_scope))
        else {
            panic!()
        };
        if let Some(step) = &link.step {
            assert_eq!(page.step.as_deref(), Some(step.as_ref()));
        }
        for row in page.entries {
            assert!(seen.insert(RecordKey::parse(&row.navigation.record_key).unwrap()));
            assert!(
                !row.routes.is_empty()
                    && row
                        .routes
                        .iter()
                        .all(|r| r.provider == offer.provider.to_string())
            );
        }
        let Some(next) = page.next_offset else { break };
        assert_eq!(next, seen.len());
    }
    assert_eq!(&seen, expected, "{key} {}", offer.provider);
    seen.len()
}

fn id(s: &ProgressionSubject) -> &str {
    match s {
        ProgressionSubject::Record { record_key } => record_key,
        ProgressionSubject::Pool { key }
        | ProgressionSubject::Choice { key }
        | ProgressionSubject::Requirement { key } => key,
    }
}

// The public forward inventory supplies the expected offer sets, independently
// of the record-side owner classification. Resolve every returned trace and
// compare in both directions, including members beyond the first page.
fn audit_reverse_links(
    reader: &ChoiceProjection<'_>,
    pools: &PoolCatalog,
    members: &BTreeMap<RecordKey, BTreeSet<PoolKey>>,
) {
    use atlas_domain::AccessSelection;
    use atlas_record::progression::access::AccessMechanism;
    let offers = RecordOffers::load(reader, PoolQuery::All).unwrap();
    let mut expected = BTreeMap::<RecordKey, BTreeMap<String, BTreeSet<String>>>::new();
    for (key, pool) in &pools.pools {
        for offer in &pool.offers {
            match &offer.source {
                PoolSource::Decision(d) if d.choice.is_some_and(|c| c != BuildChoice::Ancestry) => {
                    continue;
                }
                PoolSource::Spell { .. } if !offer.spell.as_ref().unwrap().is_selection() => {
                    continue;
                }
                PoolSource::Selector { mechanism, .. }
                    if matches!(
                        **mechanism,
                        AccessMechanism::Selectable {
                            selection: AccessSelection::OwnClassFeat { .. }
                                | AccessSelection::ApplicableAncestryFeat { .. },
                            ..
                        }
                    ) =>
                {
                    let provider = offer.provider.to_string();
                    for member in &offer.members {
                        expected
                            .entry(member.clone())
                            .or_default()
                            .entry(provider.clone())
                            .or_default()
                            .insert(provider.clone());
                    }
                    continue;
                }
                _ => {}
            }
            let step = super::super::steps::collection(
                key,
                offer,
                &Inputs::default(),
                &offer.members,
                levels::maximum(offer),
            )
            .unwrap();
            for member in &offer.members {
                expected
                    .entry(member.clone())
                    .or_default()
                    .entry(step.pool.clone())
                    .or_default()
                    .insert(step.offer.clone());
            }
        }
    }
    let mut checked = 0;
    for member in members.keys() {
        let mut wanted = expected.remove(member).unwrap_or_default();
        for link in offers
            .reverse(reader, member)
            .unwrap_or_else(|e| panic!("{member} {e:?}"))
        {
            let step = link.step.as_ref().unwrap();
            checked += 1;
            if let ProgressionSubject::Choice { key } = &link.subject {
                assert!(crate::progression::paths::selector::is_key(key));
                assert_eq!(
                    wanted.remove(&step.provider),
                    Some(BTreeSet::from([step.provider.clone()])),
                    "{member}"
                );
                continue;
            }
            let key = key(id(&link.subject)).unwrap().unwrap();
            let visit = Visit::bind(reader, &key, pools, link.visit_scope.as_deref())
                .unwrap_or_else(|e| panic!("{member} {key:?} {e:?}"));
            assert_eq!(visit.route.member.as_ref(), Some(member));
            assert!(visit.members().contains(member));
            let active = visit.step().unwrap().unwrap();
            assert_eq!(active.pool, step.pool);
            assert_eq!(active.offer, step.offer);
            let group = wanted
                .remove(&step.pool)
                .unwrap_or_else(|| panic!("extra {member} {key:?}"));
            if group.len() == 1 {
                assert!(group.contains(&step.offer));
                assert!(visit.active.is_some());
            } else {
                assert!(
                    visit.group.is_some() && visit.active.is_none() && step.provider.is_empty()
                );
            }
        }
        assert!(
            wanted.is_empty(),
            "missing inverse for {member}: {wanted:?}"
        );
    }
    assert!(expected.is_empty());
    eprintln!(
        "Verified {checked} public reverse choices across {} records",
        members.len()
    );
}

// Compare the public collection visits with independently partitioned source
// witnesses. One target can be selectable at multiple offered levels.
pub(in crate::progression) fn check_level_partitions(
    retrieval: &atlas_search::AtlasRetrievalService,
    mut observe: impl FnMut(&ProgressionAccessOccurrenceView),
) -> usize {
    let reader = ChoiceProjection::new(retrieval).unwrap();
    let pools = reader
        .progression_pools(&reader.catalog, PoolQuery::All)
        .unwrap();
    let mut checked = 0;
    for (key, pool) in &pools.pools {
        if !matches!(
            key,
            PoolKey::Class(_) | PoolKey::Ancestry(_) | PoolKey::Archetype(_)
        ) {
            continue;
        }
        let mut expected = BTreeMap::<Option<u8>, BTreeSet<RecordKey>>::new();
        for member in &pool.members {
            let mut offered = false;
            for route in pool
                .offers
                .iter()
                .filter(|o| matches!(o.source, PoolSource::Archetype))
                .filter_map(|o| o.witnesses.get(member))
                .flatten()
            {
                expected
                    .entry(Some(route.fact.mechanism.level()))
                    .or_default()
                    .insert(member.clone());
                offered = true;
            }
            if !offered {
                expected
                    .entry(pool.level(member))
                    .or_default()
                    .insert(member.clone());
            }
        }
        let all = Visit::bind(&reader, key, &pools, None).unwrap();
        let mut offset = 0;
        let mut seen = BTreeSet::new();
        loop {
            let page = all.options(&reader, offset, false).unwrap();
            for entry in page.entries {
                assert!(seen.insert(RecordKey::parse(&entry.navigation.record_key).unwrap()));
                for witness in entry.routes {
                    observe(&witness);
                }
            }
            let Some(next) = page.next_offset else { break };
            assert_eq!(next, offset + LIST_PAGE_SIZE);
            offset = next;
        }
        assert_eq!(seen, pool.members, "{key:?}");
        for (level, members) in expected {
            let exact = level.map_or(levels::Exact::Unlisted, levels::Exact::At);
            let scope = Route {
                exact: Some(exact),
                ..Default::default()
            }
            .scope(key)
            .unwrap();
            let visit = Visit::bind(&reader, key, &pools, scope.as_deref()).unwrap();
            checked += walk(&reader, &visit, &members);
        }
    }
    checked
}

pub(in crate::progression) fn level_page(
    retrieval: &atlas_search::AtlasRetrievalService,
    key: PoolKey,
    level: Option<Option<u8>>,
) -> ProgressionAccessPageView {
    let reader = ChoiceProjection::new(retrieval).unwrap();
    let pools = reader
        .progression_pools(&reader.catalog, PoolQuery::Pool(&key))
        .unwrap();
    let route = Route {
        exact: level.map(|level| level.map_or(levels::Exact::Unlisted, levels::Exact::At)),
        ..Default::default()
    };
    let scope = route.scope(&key).unwrap();
    Visit::bind(&reader, &key, &pools, scope.as_deref())
        .unwrap()
        .options(&reader, 0, false)
        .unwrap()
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn wizard_book_pages_hydrate_only_the_current_visit() {
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let reader = ChoiceProjection::new(&retrieval).unwrap();
    let pools = reader
        .progression_pools(&reader.catalog, PoolQuery::All)
        .unwrap();
    let (key, offer) = pools
        .pools
        .iter()
        .find_map(|(key, pool)| {
            pool.offers
                .iter()
                .find(|offer| {
                    offer.provider.to_string() == "classfeatures:S6WW4Yyg4XonXGHD"
                        && offer.members.len() == 134
                })
                .map(|offer| (key, offer))
        })
        .unwrap();
    for (query, offset, expected) in [
        ("", 0, 72),
        ("", 72, 62),
        ("fire", 0, 1),
        ("nonexistentxyz", 0, 0),
    ] {
        let mut route = Route::offer(offer).unwrap();
        if !query.is_empty() {
            route.spells.insert("spell_name".into(), query.into());
        }
        let scope = route.scope(key).unwrap();
        retrieval.reset_read_metrics();
        let started = std::time::Instant::now();
        let visit = Visit::bind(&reader, key, &pools, scope.as_deref()).unwrap();
        let page = visit.options(&reader, offset, true).unwrap();
        let elapsed = started.elapsed();
        let metrics = retrieval.read_metrics();
        let bytes = serde_json::to_vec(&page).unwrap().len();
        eprintln!(
            "wizard book query={query:?} offset={offset} rows={} bytes={bytes} elapsed={elapsed:?} {metrics:?}",
            page.entries.len()
        );
        assert_eq!(page.entries.len(), expected);
        assert_eq!(metrics.source_body_decodes, 0);
        assert!(metrics.sql_statements < LIST_PAGE_SIZE);
    }
}
