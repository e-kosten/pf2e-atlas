use super::*;
mod report;
fn id(s: &str) -> RecordKey {
    s.parse().unwrap()
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn mixed_direction_catalogs_match_each_focused_read() {
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let keys = [
        "classfeatures:3qqvnC2U8W26yae7", // Aberrant Bloodline
        "classfeatures:VVMMJdIWL7fAsQf3", // Baba Yaga
        "classfeatures:X11Y3T1IzmtNqGMV", // Air Gate
        "classfeatures:dEm00L1XFXFCH2wS", // Earth Gate
        "feats-srd:ihN8gkHSdPG9Trte",     // Adopted Ancestry
        "feats-srd:kCO4r8NOm8E2T3eH",     // Nimble Elf
        "feats-srd:sMm0UfYxEPpq2Yzd",
    ]
    .map(id);
    let packs = reader.family_pack_policy().unwrap();
    let comparison = keys.iter().cloned().collect();
    for ancestry in [false, true] {
        let batch = reader.direction_catalogs(&keys, ancestry).unwrap();
        assert!(!batch[&keys[0]].training.is_empty());
        assert_ne!(batch[&keys[0]].training, batch[&keys[1]].training);
        for key in &keys {
            let owners = BTreeSet::from([key.clone()]);
            let focused = reader
                .build_catalog(Some(&owners), Some(key), ancestry)
                .unwrap();
            let actual = &batch[key];
            assert_eq!(actual.training, focused.training, "{key}");
            assert_eq!(actual.native, focused.native, "{key}");
            assert_eq!(actual.deferred, focused.deferred, "{key}");
            assert_eq!(
                actual.ordered(&comparison),
                focused.ordered(&comparison),
                "{key}"
            );
            assert_eq!(actual.routes.len(), focused.routes.len());
            for (a, b) in actual.routes.iter().zip(&focused.routes) {
                assert_eq!(a.provider, b.provider);
                assert_eq!(a.decision, b.decision);
                assert_eq!(a.candidates, b.candidates, "{key} via {}", a.provider);
            }
            let single = reader
                .probe_pools(&focused, packs.as_deref(), &owners)
                .unwrap()
                .probe_for(key);
            let probe = actual.pool_probe.as_ref().unwrap();
            assert_eq!(probe.offered, single.offered, "{key}");
            assert_eq!(probe.memberships, single.memberships, "{key}");
        }
    }
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn pool_inventory() {
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let catalog = reader.build_catalog(None, None, true).unwrap();
    reader.reset_read_metrics();
    let all = reader.progression_pools(&catalog, PoolQuery::All).unwrap();
    let dispositions = decisions(&catalog, &all);
    assert_eq!(all.pools.len(), 412);
    assert!(
        reader.read_metrics().sql_statements <= 22,
        "{:?}",
        reader.read_metrics()
    );
    assert_eq!(reader.read_metrics().source_body_decodes, 0);
    let class = |key: &str| PoolKey::Class(id(key));
    let wizard = class("classes:RwjIZzIxzPpUglnK");
    let fighter = class("classes:8zn3cD6GSmoo1LW4");
    let champion = class("classes:x8iwnpdLbfcoZkHA");
    let elf = PoolKey::Ancestry("elf".into());
    let human = PoolKey::Ancestry("human".into());
    let natural = id("feats-srd:PodajLVxqYSAqVox");
    let paragon = id("feats-srd:m7KjpkAAh9PptJsY");
    let wizard_dedication = id("feats-srd:oQ6EZRFXbHWCx08C");
    let bard = id("feats-srd:dIH771mt4PcVTyAs");
    let spells = reader
        .immediate_spell_offers(&[wizard_dedication.clone(), bard.clone()].into())
        .unwrap();
    assert_eq!(all.pools[&wizard].members.len(), 62);
    assert_eq!(all.pools[&elf].members.len(), 50);
    let ambition = reader.selection_domains(&natural).unwrap().remove(0);
    assert_eq!(ambition.members.len(), 212);
    assert_eq!(
        ambition.pools.values().map(BTreeSet::len).sum::<usize>(),
        235
    );
    assert_eq!(ambition.pools[&wizard].len(), 5);
    assert_eq!(ambition.pools[&fighter].len(), 10);
    assert_eq!(ambition.pools[&champion].len(), 14);
    let ancestry = reader.selection_domains(&paragon).unwrap().remove(0);
    assert_eq!(ancestry.members.len(), 531);
    assert!(ancestry.universal.is_empty());
    assert_eq!(ancestry.pools[&elf].len(), 22);
    assert_eq!(ancestry.pools[&human].len(), 19);
    assert_eq!(
        ancestry.pools[&PoolKey::Ancestry("aiuvarin".into())].len(),
        4
    );
    assert!(
        spells
            .iter()
            .any(|o| o.provider == wizard_dedication && o.members.len() == 50)
    );
    assert!(
        spells.iter().any(|o| o.provider == bard
            && o.members.len() == 40
            && o.conditional_members.len() == 4)
    );
    let aiuvarin = id("heritages:N36ZR4lh9eCazDaN");
    assert_eq!(
        ancestry.providers[&aiuvarin],
        BTreeSet::from([elf.clone(), PoolKey::Ancestry("aiuvarin".into())])
    );
    let reach = id("feats-srd:BWomK7EVY0WXxWgh");
    assert_eq!(
        all.memberships(&reach)
            .filter(|k| matches!(k, PoolKey::Class(_)))
            .count(),
        7
    );
    let air = id("spells-srd:W69zswpj0Trdy5rj");
    assert_eq!(
        all.memberships(&air).cloned().collect::<BTreeSet<_>>(),
        BTreeSet::from([
            PoolKey::Spells(SpellTradition::Arcane),
            PoolKey::Spells(SpellTradition::Divine),
            PoolKey::Spells(SpellTradition::Primal)
        ])
    );
    let shadow = id("feats-srd:C4m59yjuDmZLnTqu");
    for (provider, level) in [
        ("feats-srd:1AgirzUGkyDdmENy", 12),
        ("feats-srd:ncrNQcwm4gOQRAA3", 14),
    ] {
        let pool = &all.pools[&PoolKey::Archetype(id(provider))];
        assert!(
            pool.offers[0].witnesses[&shadow]
                .iter()
                .any(|w| w.fact.mechanism.level() == level)
        );
    }
    let flex = id("classfeatures:W2rwudMNcAxs8VoX");
    let slots = reader.selection_domains(&flex).unwrap();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].members.union(&slots[1].members).count(), 102);
    assert_eq!(slots[0].members.intersection(&slots[1].members).count(), 69);
    let sudden = id("feats-srd:qQt3CMrhLkUV1wCv");
    let single = BTreeSet::from([sudden.clone()]);
    let flat = reader
        .selection_pool_page(&flex, 0, 12, true, Some(&single))
        .unwrap();
    assert!(flat.entries.is_empty());
    let page = reader
        .selection_pool_page(&flex, 0, 12, false, Some(&single))
        .unwrap();
    assert!(!page.has_more);
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].len(), 2);
    // Finder reaches Sudden Charge through the two daily offers. Neither
    // direction should also expose a direct connection to the source.
    for (anchor, direction, other) in [
        (&flex, SourceRelationshipDirection::Outgoing, &sudden),
        (&sudden, SourceRelationshipDirection::Incoming, &flex),
    ] {
        for browse in [false, true] {
            let page = reader
                .read_progression_paths(anchor, direction, (0, 72), browse, Some(&catalog))
                .unwrap();
            assert!(!page.has_more);
            assert!(page.entries.iter().all(|e| e.record_key != *other));
        }
    }
    // Raw traversal retains both selection witnesses for the same feat.
    let mut offset = 0;
    loop {
        let graph = reader
            .read_progression_paths(
                &flex,
                SourceRelationshipDirection::Outgoing,
                (offset, 72),
                false,
                None,
            )
            .unwrap();
        if let Some(entry) = graph.entries.iter().find(|n| n.record_key == sudden) {
            assert_eq!(entry.routes.len(), 2);
            break;
        }
        assert!(graph.has_more && !graph.entries.is_empty());
        offset += graph.entries.len();
    }
    let allowed = &ambition.pools[&wizard];
    let first = reader
        .selection_pool_page(&natural, 0, 3, true, Some(allowed))
        .unwrap();
    let last = reader
        .selection_pool_page(&natural, 3, 3, true, Some(allowed))
        .unwrap();
    assert!(first.has_more && !last.has_more);
    assert_eq!(
        first
            .entries
            .into_iter()
            .chain(last.entries)
            .flatten()
            .map(|w| w.fact.target)
            .collect::<BTreeSet<_>>(),
        *allowed
    );
    let mut counts = (0, 0, 0, 0, 0);
    let mut reverse = BTreeMap::<RecordKey, BTreeSet<PoolKey>>::new();
    for (key, pool) in &all.pools {
        for member in &pool.members {
            reverse
                .entry(member.clone())
                .or_default()
                .insert(key.clone());
        }
        match key {
            PoolKey::Class(_) => counts.0 += 1,
            PoolKey::Ancestry(_) if !pool.members.is_empty() => counts.1 += 1,
            PoolKey::Archetype(_) => counts.2 += 1,
            _ => {}
        }
        let mut identities = BTreeSet::new();
        for offer in &pool.offers {
            let token = serde_json::to_string(&offer.source.identity()).unwrap();
            assert!(!token.contains("notes"));
            assert!(
                identities.insert((&offer.provider, token)),
                "{key:?} {}",
                offer.provider
            );
            if !super::spells::extends_tradition(offer) {
                assert!(
                    offer.members.is_subset(&pool.members),
                    "{key:?} {}",
                    offer.provider
                );
            }
            if let Some(selector) = &offer.selector {
                if offer.members == pool.members {
                    counts.3 += 1
                } else {
                    counts.4 += 1
                }
                let mut expected = BTreeSet::new();
                for offset in (0..).step_by(72) {
                    let page = reader
                        .class_feat_pool_page(
                            &selector.fact.target,
                            ClassFeatSelection::Multiclass(selector),
                            offset,
                            72,
                        )
                        .unwrap();
                    for member in page.entries {
                        assert!(
                            expected.insert(member),
                            "duplicate member at {offset} in {key:?}"
                        );
                    }
                    if !page.has_more {
                        break;
                    }
                }
                assert_eq!(expected, offer.members);
            }
        }
    }
    assert_eq!(counts, (29, 72, 234, 27, 28));
    let inverse = reader
        .progression_pool_memberships(&catalog, &reverse.keys().cloned().collect())
        .unwrap();
    assert!(inverse == reverse, "all reverse memberships");
    for record in [
        &reach,
        &air,
        &aiuvarin,
        &wizard_dedication,
        &natural,
        &paragon,
        &shadow,
        &id("feats-srd:TC6zELq2BOqVfgMh"),
    ] {
        let focused = reader
            .build_catalog(Some(&BTreeSet::from([record.clone()])), Some(record), false)
            .unwrap();
        reader.reset_read_metrics();
        let actual = reader
            .progression_pools(&focused, PoolQuery::Record(record))
            .unwrap();
        let expected = all
            .memberships(record)
            .chain(all.from_provider(record).map(|(key, _)| key))
            .collect::<BTreeSet<_>>();
        assert!(
            reader.read_metrics().sql_statements <= 26,
            "bounded joins for {record}"
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        assert_eq!(actual.pools.keys().collect::<BTreeSet<_>>(), expected);
        reader.reset_read_metrics();
        let offered = reader
            .progression_pools(&focused, PoolQuery::Provider(record))
            .unwrap();
        assert_eq!(
            offered.pools.keys().collect::<BTreeSet<_>>(),
            all.from_provider(record)
                .map(|(key, _)| key)
                .collect::<BTreeSet<_>>()
        );
        assert!(
            reader.read_metrics().sql_statements <= 26,
            "bounded offer joins for {record}"
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        for (key, pool) in &actual.pools {
            assert_eq!(pool.members, all.pools[key].members);
            assert!(pool.offers == all.pools[key].offers, "{key:?} via {record}");
        }
    }
    if let Some(path) = std::env::var_os("ATLAS_POOL_REPORT") {
        report::write(
            &reader,
            &catalog,
            &all,
            &dispositions,
            std::path::Path::new(&path),
        );
    }
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn all_checked_receipts_and_dependent_picks() {
    use atlas_domain::{DeferredGrantScope::*, Effect};
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let owners=reader.native().unwrap().prepare(
        "SELECT DISTINCT r.key FROM records r JOIN progression_outcomes o ON o.owner_record_id=r.record_id WHERE o.operation='deferred_grant'"
    ).unwrap().query_map([],|row|row.get::<_,String>(0)).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    let mut counts = BTreeMap::new();
    for owner in owners {
        let owner = id(&owner);
        let mut legacy = vec![];
        for offset in 0.. {
            let page = reader
                .read_outcome_paths(Some(&owner), None, offset, 1)
                .unwrap();
            for path in page.entries {
                if let Effect::Receive(receipt) = path.outcome
                    && receipt.contributor.is_some()
                {
                    legacy.push((*receipt, path.condition));
                }
            }
            if !page.has_more {
                break;
            }
        }
        for offset in 0.. {
            let page = reader
                .read_declared_grant_paths(&owner, SourceRelationshipDirection::Outgoing, offset, 1)
                .unwrap();
            assert!(
                !page.has_more || !page.entries.is_empty(),
                "{owner} at {offset}"
            );
            for path in page.entries {
                if path.award.receipt.contributor.is_some() {
                    legacy.push((path.award.receipt, path.award.condition));
                }
            }
            if !page.has_more {
                break;
            }
        }
        reader.reset_read_metrics();
        let receipts = reader.selection_receipts(&owner).unwrap();
        assert_eq!(reader.read_metrics().sql_statements, 2);
        assert_eq!(receipts.len(), legacy.len(), "{owner}");
        for receipt in &receipts {
            let index = legacy.iter().position(|r| r == receipt).unwrap();
            legacy.swap_remove(index);
        }
        for (receipt, _) in receipts {
            *counts
                .entry(receipt.contributor.unwrap().scope)
                .or_insert(0) += 1;
        }
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            (ResearchField, 12),
            (Doctrine, 12),
            (GunslingerWay, 22),
            (ThaumaturgeDedication, 11),
            (ThaumaturgeImplement, 11),
            (RemainingImplement, 11),
            (ThirdImplement, 11),
            (AdeptBenefit, 11),
            (PsychicFirstCantrip, 12),
            (PsychicDedication, 18),
            (DifferentMind, 18)
        ])
    );
    let later = reader
        .selection_receipts(&id("feats-srd:HkbP5zbN2meRiP7w"))
        .unwrap();
    let mut matched = 0;
    for (receipt, guard) in later {
        let producer = &receipt.contributor.as_ref().unwrap().producer;
        let prior = reader.contributed_receipts(producer).unwrap();
        assert_eq!(prior.len(), 8);
        let matches: Vec<_> = prior
            .iter()
            .filter(|(r, c)| c.is_none() && receipt.matches_prior_cantrip(r))
            .collect();
        assert_eq!(matches.len(), usize::from(guard.is_some()));
        if let Some((earlier, _)) = matches.first() {
            matched += 1;
            assert!(!earlier.matches_prior_cantrip(&receipt));
            let mut changed = earlier.clone();
            changed
                .contributor
                .as_mut()
                .unwrap()
                .prior
                .as_mut()
                .unwrap()
                .field
                .push_str("/1");
            assert!(!receipt.matches_prior_cantrip(&changed));
            let mut changed = earlier.clone();
            changed
                .contributor
                .as_mut()
                .unwrap()
                .producer_field
                .push_str("/2");
            assert!(!receipt.matches_prior_cantrip(&changed));
        }
    }
    assert_eq!(matched, 12);
}

fn decisions(catalog: &BuildCatalog, all: &PoolCatalog) -> Vec<&'static str> {
    // Every independent domain, direct prompt, intermediate and literal
    // declaration has an explicit disposition, including repeated uses.
    let mut kinds = BTreeMap::new();
    let mut dispositions = Vec::new();
    for route in &catalog.routes {
        let d = &route.decision;
        let actual = all
            .from_provider(&route.provider)
            .filter(|(_, o)| matches!(&o.source,PoolSource::Decision(other) if d==other))
            .collect::<Vec<_>>();
        let (category, expected) = match d.choice {
            Some(BuildChoice::Ancestry) => ("ancestry permission", route.candidates.len()),
            Some(
                BuildChoice::Deity
                | BuildChoice::Tactics
                | BuildChoice::Lesson
                | BuildChoice::SpellcastingArchetype,
            ) => {
                if catalog.routes.iter().any(|origin| {
                    origin.provider.pack().as_str() == "classes"
                        && origin.decision.via.as_ref() == Some(&route.provider)
                }) {
                    ("via class feature", 0)
                } else {
                    ("shared collection", 1)
                }
            }
            Some(_) => ("direct prompt", 0),
            None => match d.mode {
                Terms::Languages | Terms::Individual => ("non-record", 0),
                Terms::Specialization | Terms::Literal => ("local alternatives", 0),
                _ => ("local collection", 1),
            },
        };
        if d.mode == Terms::SpellSource {
            // Divine Access binds a mystery before narrowing the deity collection.
            assert_eq!(route.provider, id("classfeatures:iwAzV1IlQ2pMHQoB"));
            let expected = match d.choice {
                Some(BuildChoice::Mystery) => ("direct prompt", 11),
                Some(BuildChoice::Deity) => ("shared collection", 476),
                _ => panic!("unexpected spell source {d:?}"),
            };
            assert_eq!((category, route.candidates.len()), expected);
        } else if route.provider == id("classfeatures:AHMjKkIx21AoMc9W") {
            // Apparition Attunement is local to its provider.
            assert_eq!(
                (category, d.picks, route.candidates.len()),
                ("local alternatives", 2, 14)
            );
        }
        *kinds.entry(category).or_insert(0) += 1;
        dispositions.push(category);
        assert_eq!(actual.len(), expected, "{} {:?}", route.provider, d);
        for (key, offer) in actual {
            if d.choice == Some(BuildChoice::Ancestry) {
                let PoolKey::Ancestry(trait_name) = key else {
                    panic!("{key:?}")
                };
                assert!(
                    route
                        .candidates
                        .iter()
                        .any(|r| catalog.native_traits.get(r) == Some(trait_name))
                );
            } else {
                assert_eq!(offer.members, route.candidates, "{key:?} {d:?}");
            }
        }
    }
    assert_eq!(
        kinds,
        BTreeMap::from([
            ("local alternatives", 30),
            ("non-record", 2),
            ("local collection", 28),
            ("ancestry permission", 5),
            ("via class feature", 3),
            ("shared collection", 19),
            ("direct prompt", 90)
        ])
    );
    let count = |source: &str| {
        all.from_provider(&id(source)).find_map(|(_, offer)| {
            matches!(offer.source, PoolSource::Decision(_)).then_some(offer.members.len())
        })
    };
    assert_eq!(count("feats-srd:qUZnrueC2a0zf95N"), Some(41));
    assert_eq!(count("classfeatures:ONKUKCdsbGwhVoUb"), Some(458));
    assert_eq!(
        all.pools[&PoolKey::Decision(BuildChoice::Deity)]
            .members
            .len(),
        476
    );
    dispositions
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn legacy_catalog_and_selector_evidence() {
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let catalog = reader.build_catalog(None, None, true).unwrap();
    let all = reader.progression_pools(&catalog, PoolQuery::All).unwrap();
    let mut levels = BTreeMap::<_, BTreeSet<u8>>::new();
    let mut sources = vec![];
    for (key, pool) in &all.pools {
        if let PoolKey::Archetype(provider) = key {
            sources.push(provider.clone());
            continue;
        }
        let mut expected = BTreeSet::new();
        for offset in (0..).step_by(72) {
            let page = match key {
                PoolKey::Class(provider) => {
                    reader.class_feat_pool_page(provider, ClassFeatSelection::Native, offset, 72)
                }
                PoolKey::Ancestry(t) => {
                    reader.read_ancestry_feat_pool_level(t, FeatLevelSelection::Any, offset, 72)
                }
                _ => break,
            }
            .unwrap();
            for member in page.entries {
                assert!(
                    expected.insert(member),
                    "duplicate member at {offset} in {key:?}"
                );
            }
            if !page.has_more {
                break;
            }
        }
        if matches!(key, PoolKey::Class(_) | PoolKey::Ancestry(_)) {
            assert_eq!(expected, pool.members, "{key:?}");
        }
    }
    let mut journal = 0;
    for route in reader.feat_access_from_keys(&sources).unwrap() {
        let AccessMechanism::ArchetypeFeat { level, .. } = route.fact.mechanism else {
            continue;
        };
        levels
            .entry(route.fact.target.clone())
            .or_default()
            .insert(level);
        let pool = &all.pools[&PoolKey::Archetype(route.fact.source.record.clone())];
        assert!(pool.offers[0].witnesses[&route.fact.target].contains(&route));
        journal += 1;
    }
    assert_eq!(
        journal,
        all.pools
            .values()
            .flat_map(|p| &p.offers)
            .flat_map(|o| o.witnesses.values())
            .map(Vec::len)
            .sum::<usize>()
    );
    assert_eq!(levels.values().filter(|l| l.len() > 1).count(), 26);
    let terms = reader.selector_terms(None).unwrap();
    assert_eq!(terms.len(), 8);
    for term in terms {
        // Multi-slot Finder visits are separate destinations. Compare each
        // with the underlying candidate relation used by CLI and Search.
        let browse = !term.separate_offers();
        let key = term.source.record;
        let mut expected = vec![];
        for offset in (0..).step_by(72) {
            let page = reader
                .selection_pool_page(&key, offset, 72, browse, None)
                .unwrap();
            expected.extend(page.entries.into_iter().flatten());
            if !page.has_more {
                break;
            }
        }
        let domains = reader.selection_domains(&key).unwrap();
        assert_eq!(domains.len(), term.slots.len(), "{key}");
        for domain in domains {
            let members = expected
                .iter()
                .filter(|w| w.fact.mechanism == domain.mechanism)
                .map(|w| w.fact.target.clone())
                .collect::<BTreeSet<_>>();
            assert_eq!(domain.members, members, "{key}");
            for (pool, subset) in domain.pools {
                let offer=all.from_provider(&key).find_map(|(p,o)| {
                    matches!(&o.source, PoolSource::Selector{mechanism,..} if **mechanism==domain.mechanism && p==&pool).then_some(o)
                }).unwrap();
                assert_eq!(offer.members, subset, "{key} {pool:?}");
            }
        }
    }
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn spell_list_search_parity_and_trigger_witnesses() {
    use atlas_domain::{ResultSort, SortDirection, SortField, SpellAdvancementEffect as Benefit};
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let mut cohorts = BTreeMap::<_, (usize, usize)>::new();
    let mut immediate = Vec::new();
    let mut ranks = BTreeMap::<_, Vec<_>>::new();
    let mut by_member = BTreeMap::<_, Vec<_>>::new();
    let lists = super::spells::TRADITIONS.map(|tradition| {
        let key = PoolKey::Spells(tradition);
        let mut pools = reader
            .progression_pools(&BuildCatalog::default(), PoolQuery::Pool(&key))
            .unwrap();
        (tradition, pools.pools.remove(&key).unwrap())
    });
    // Compare the checked supplier, all ranks and off-list gifts as well
    // as ordinary members. A full list read must not leak unrelated offers.
    for provider in [
        "feats-srd:AvfswILmh3BwNbyR",
        "classfeatures:S6WW4Yyg4XonXGHD",
        "feats-srd:DBWfPOYZaupwo3rz",
    ]
    .map(id)
    {
        for query in [
            PoolQuery::Provider(&provider),
            PoolQuery::Overview(&provider),
        ] {
            let own = reader
                .progression_pools(&BuildCatalog::default(), query)
                .unwrap();
            for (tradition, pool) in &lists {
                let expected = pool
                    .offers
                    .iter()
                    .filter(|offer| offer.provider == provider);
                let actual = own.pools.get(&PoolKey::Spells(*tradition));
                if let Some(actual) = actual {
                    assert_eq!(actual.members, pool.members);
                    assert!(!actual.offers.is_empty());
                    assert!(
                        actual.offers.iter().eq(expected),
                        "{provider} {tradition:?}"
                    );
                } else {
                    assert_eq!(expected.count(), 0, "{provider} {tradition:?}");
                }
            }
        }
    }
    for (tradition, pool) in &lists {
        let tradition = *tradition;
        let key = PoolKey::Spells(tradition);
        let search = |predicate: atlas_domain::QueryPredicate| {
            let query = crate::query::validate_query(&predicate).unwrap();
            let sort = ResultSort::attribute(SortField::Name, SortDirection::Asc);
            let page = reader.eligible_keys(&query, None, sort, 0, 1024).unwrap();
            assert_eq!(page.keys.len(), page.total);
            page.keys.into_iter().collect::<BTreeSet<_>>()
        };
        let list = |scope| {
            search(atlas_record::progression::spell_list_predicate(
                tradition, scope,
            ))
        };
        assert_eq!(list(None), pool.members);
        if tradition == atlas_domain::SpellTradition::Primal {
            let calm = id("spells-srd:b515AZlB0sridKSq");
            assert!(!pool.members.contains(&calm));
            assert!(pool.offers.iter().any(|o| {
                o.provider == id("feats-srd:AvfswILmh3BwNbyR")
                    && o.conditional_members.contains(&calm)
                    && o.spell
                        .as_ref()
                        .and_then(|s| s.gifts.get(&calm))
                        .is_some_and(|gifts| {
                            gifts
                                .iter()
                                .any(|g| g.off_list && g.title.contains("Nymph"))
                        })
            }));
        }
        // Independent examples from the two source passages. A consistency
        // check over only emitted offers cannot detect an omitted choice.
        for (expected, provider, yes, no, conditional) in [
            (
                atlas_domain::SpellTradition::Primal,
                "feats-srd:tY9OothqtV3vMQUe",
                "spells-srd:kBhaPuzLUSwS6vVf",
                "spells-srd:izcxFQFwf3woCnFs",
                false,
            ),
            (
                atlas_domain::SpellTradition::Divine,
                "heritages:By1y7HCfVPgX2GmI",
                "spells-srd:izcxFQFwf3woCnFs",
                "spells-srd:4gBIw4IDrSfFHik4",
                true,
            ),
        ] {
            if tradition != expected {
                continue;
            }
            let mut choices = pool.offers.iter().filter(|o| o.provider == id(provider));
            let choice = choices.next().unwrap();
            assert!(choices.next().is_none());
            assert!(choice.members.contains(&id(yes)));
            assert!(!choice.members.contains(&id(no)));
            assert_eq!(choice.conditional_members.contains(&id(yes)), conditional);
        }
        let cantrips = list(Some(false));
        for offer in &pool.offers {
            let spelling = offer.spell.as_ref().unwrap();
            let Advancement::Spell(benefit) = &spelling.advancement else {
                assert_eq!(pool.members, offer.members);
                continue;
            };
            use atlas_domain::SpellOrigin;
            let origin = match benefit.effect {
                Benefit::Contribution { rule } => match rule.origin {
                    SpellOrigin::Class { .. } => "class",
                    SpellOrigin::Archetype { .. } if spelling.trigger.is_some() => "tier",
                    SpellOrigin::Archetype { .. } => "archetype",
                    SpellOrigin::PreviousCastingSource => "previous casting",
                    SpellOrigin::Innate { .. } => "innate",
                    SpellOrigin::Granted { .. } => "granted",
                    _ => panic!("unclassified pick {rule:?}"),
                },
                Benefit::SpellbookAdditions { .. } | Benefit::RepertoireAdditions { .. } => {
                    if spelling.trigger.is_some() {
                        "tier"
                    } else if benefit.archetype.is_some() {
                        "archetype"
                    } else {
                        "class"
                    }
                }
                Benefit::Adaptation { .. } => "granted",
                _ => panic!("untyped spell selection {:?}", benefit.effect),
            };
            let cohort = cohorts.entry(origin).or_default();
            cohort.0 += 1;
            cohort.1 += usize::from(spelling.is_immediate());
            // First and last members cover both directions, including
            // future-only offers which cannot be reached as present picks.
            if spelling.is_immediate() {
                immediate.push(offer.clone());
            }
            for member in offer
                .members
                .first()
                .into_iter()
                .chain(offer.members.last())
                .chain(offer.conditional_members.first())
                .chain(offer.members.difference(&pool.members).next())
            {
                by_member
                    .entry(member)
                    .or_default()
                    .push((key.clone(), offer));
            }
            if let Some(trigger) = &spelling.trigger {
                let Benefit::SpellSlot { rank, .. } = trigger.effect else {
                    panic!("expected rank")
                };
                assert!(!offer.members.is_empty());
                assert!(offer.members.is_disjoint(&cantrips));
                use atlas_domain::{BookStudy, RepertoireStudy};
                let actual = match benefit.effect {
                    Benefit::SpellbookAdditions {
                        study:
                            BookStudy::Slot { rank }
                            | BookStudy::UpToSlot { rank }
                            | BookStudy::Keepsake { slot: rank, .. },
                        ..
                    }
                    | Benefit::RepertoireAdditions {
                        study: RepertoireStudy::Slot { rank },
                        ..
                    } => rank,
                    _ => panic!("expected slot acquisition"),
                };
                assert_eq!(actual, rank);
                assert_eq!(spelling.is_immediate(), trigger.level.is_none());
                let via = spelling.via.as_ref().unwrap_or(&offer.provider);
                assert_eq!(&spelling.supplier.as_ref().unwrap().0, via);
                ranks
                    .entry(via.clone())
                    .or_default()
                    .push((rank, trigger.level));
            }
            if let Some(rule) = benefit.effect.pick() {
                use atlas_domain::{SpellPool, SpellRank};
                assert_eq!(
                    spelling.is_immediate(),
                    benefit.level.is_none()
                        && spelling.trigger.as_ref().is_none_or(|s| s.level.is_none())
                );

                assert!(!offer.members.is_empty());
                assert!(offer.conditional_members.is_subset(&offer.members));
                use atlas_domain::{QueryCompare, QueryExpression, QueryLiteral, QueryPredicate};
                let comparison = rule.candidate_rank();
                // Build expected kind and rarity independently of the rank-aware picker.
                let mut filters = vec![
                    QueryPredicate::new(QueryExpression::In {
                        field: "kind".into(),
                        values: vec![QueryLiteral::String(
                            if comparison == SpellRank::Cantrip {
                                "cantrip"
                            } else {
                                "spell"
                            }
                            .into(),
                        )],
                    }),
                    QueryPredicate::new(QueryExpression::Compare {
                        field: "spell.focus".into(),
                        op: QueryCompare::Eq,
                        value: QueryLiteral::Boolean(false),
                    }),
                    QueryPredicate::new(QueryExpression::SetMatch {
                        field: "spell.traditions".into(),
                        op: atlas_domain::QuerySetMatch::IncludesAny,
                        values: vec![tradition.as_str().into()],
                    }),
                ];
                if rule.pool == SpellPool::Common {
                    filters.push(QueryPredicate::new(QueryExpression::Compare {
                        field: "rarity".into(),
                        op: QueryCompare::Eq,
                        value: QueryLiteral::String("common".into()),
                    }));
                }
                atlas_record::progression::qualify_spell_pool(&mut filters, rule.filter);
                if comparison != SpellRank::Cantrip {
                    let (op, n) = match comparison {
                        SpellRank::Exact { rank } => (QueryCompare::Eq, rank),
                        SpellRank::Through { maximum } => (QueryCompare::Lte, maximum),
                        SpellRank::CantripOrFirst => (QueryCompare::Eq, 1),
                        _ => panic!("unhandled rank"),
                    };
                    filters.push(QueryPredicate::new(QueryExpression::Compare {
                        field: "spell.rank".into(),
                        op,
                        value: QueryLiteral::Number(n.into()),
                    }));
                }
                let mut expected = search(QueryPredicate::new(QueryExpression::AllOf {
                    children: filters,
                }));
                if comparison == SpellRank::CantripOrFirst {
                    expected.extend(search(atlas_record::progression::spell_list_predicate(
                        tradition,
                        Some(false),
                    )));
                }
                for (target, gifts) in &spelling.gifts {
                    let extra = expected.insert(target.clone());
                    assert!(!gifts.is_empty());
                    assert!(gifts.iter().all(|gift| gift.off_list == extra));
                    if extra {
                        assert!(offer.conditional_members.contains(target));
                    }
                }
                assert_eq!(offer.members, expected, "{}", offer.provider);
                if rule.pool == SpellPool::Common {
                    assert!(offer.conditional_members.is_empty());
                }
            }
        }
    }
    // Includes the eidolon’s daily choice and four wayfinder traditions. The second number is
    // the subset available immediately on acquisition, before leveling.
    assert_eq!(
        cohorts,
        BTreeMap::from([
            ("class", (395, 57)),
            ("tier", (344, 129)),
            ("archetype", (42, 42)),
            ("previous casting", (12, 12)),
            ("innate", (94, 74)),
            ("granted", (19, 19)),
        ])
    );
    for (source, expected) in [
        ("classfeatures:S6WW4Yyg4XonXGHD", 21),
        ("classfeatures:fEOj0eOBe34qYdAa", 19),
    ] {
        let provider = id(source);
        assert_eq!(
            lists
                .iter()
                .flat_map(|(_, pool)| &pool.offers)
                .filter(|o| o.provider == provider
                    && o.spell.as_ref().is_some_and(PoolSpell::is_selection))
                .count(),
            expected
        );
    }
    // Hold one reverse catalog at a time. A spell can be a candidate for
    // hundreds of offers, including future and off-list options.
    for (member, offers) in by_member {
        let reverse = reader
            .progression_pools(&BuildCatalog::default(), PoolQuery::Record(member))
            .unwrap();
        for (key, offer) in offers {
            let mut matched = reverse.pools[&key].offers.iter().filter(|other| {
                other.members.contains(member)
                    && other.provider == offer.provider
                    && other.source == offer.source
            });
            assert_eq!(matched.next(), Some(offer), "{member} {key:?}");
            assert!(matched.next().is_none());
        }
    }
    let providers = immediate
        .iter()
        .map(|offer| offer.provider.clone())
        .collect();
    let forward = reader.immediate_spell_offers(&providers).unwrap();
    assert_eq!(forward.len(), immediate.len());
    assert!(immediate.iter().all(|offer| forward.contains(offer)));
    let mut branches = BTreeMap::<_, usize>::new();
    for (provider, mut actual) in ranks {
        actual.sort();
        let count = actual.len() / 8;
        let expected = [
            (1, None),
            (2, Some(6)),
            (3, Some(8)),
            (4, None),
            (5, Some(14)),
            (6, Some(16)),
            (7, None),
            (8, Some(20)),
        ];
        assert_eq!(
            actual,
            expected
                .into_iter()
                .flat_map(|step| std::iter::repeat_n(step, count))
                .collect::<Vec<_>>(),
            "{provider}"
        );
        *branches.entry(count).or_default() += 1;
    }
    assert_eq!(branches, BTreeMap::from([(1, 10), (2, 2), (4, 6), (5, 1)]));
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS at the pinned source"]
fn dedication_choices_preserve_entry_history_and_ranked_permissions() {
    use atlas_domain::{SpellPool, SpellTradition};
    let reader =
        crate::test_support::open_reader(std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap())
            .unwrap();
    let choices = |provider: &str| {
        reader
            .immediate_spell_offers(&BTreeSet::from([id(provider)]))
            .unwrap()
            .into_iter()
            .filter(|o| o.spell.as_ref().unwrap().is_selection())
            .collect::<Vec<_>>()
    };

    let prophet = choices("feats-srd:OGCb4N1RL0w6JkR8");
    assert_eq!(prophet.len(), 1);
    assert!(
        prophet[0]
            .members
            .contains(&id("spells-srd:4gBIw4IDrSfFHik4"))
    ); // Daze
    let mage = choices("feats-srd:dkuY22d3yLUBcqhq");
    assert_eq!(mage.len(), 12);
    for key in ["spells-srd:m1vKX4xxWQJXfupu", "spells-srd:Einy9RNTGVq1kY3j"] {
        // Glowing Trail and Inside Ropes are uncommon occult cantrips.
        assert!(!prophet[0].members.contains(&id(key)));
        assert_eq!(mage.iter().filter(|offer| {
            matches!(&offer.spell.as_ref().unwrap().advancement, Advancement::Spell(s) if s.tradition == Some(SpellTradition::Occult))
                && offer.conditional_members.contains(&id(key))
        }).count(), 3);
    }

    let bloodrager = choices("feats-srd:EcyPTxSwtdqrOtxY");
    assert_eq!(bloodrager.len(), 2);
    for offer in bloodrager {
        // One attack is required across the pair, not on both picks.
        let Advancement::Spell(s) = &offer.spell.as_ref().unwrap().advancement else {
            panic!()
        };
        let pair = match s.tradition.unwrap() {
            SpellTradition::Arcane => {
                ["spells-srd:6DfLZBl8wKIV03Iq", "spells-srd:gpzpAAAJ1Lza2JVl"]
            }
            SpellTradition::Divine => {
                ["spells-srd:qwZBXN6zBoB9BHXE", "spells-srd:izcxFQFwf3woCnFs"]
            }
            _ => panic!(),
        };
        assert!(pair.iter().all(|key| offer.members.contains(&id(key))));
        assert!(!offer.conditional_members.is_empty());
    }

    for (tiers, pool) in [
        (
            [
                "feats-srd:QRqs9NIWeh0ONRSP",
                "feats-srd:LLhVVhDPv9Z8Kd1k",
                "feats-srd:Iqlv8dQHGweSNW7V",
            ],
            SpellPool::Common,
        ),
        (
            [
                "feats-srd:fVP8jX7yRUpyrcVO",
                "feats-srd:IZFw3Do0kBdgwZX0",
                "feats-srd:5NWZct5OvSiVvMn8",
            ],
            SpellPool::CommonOrLearned,
        ),
        (
            [
                "feats-srd:vqSLlUdEvkAPJIQM",
                "feats-srd:Px476getOIltCeg7",
                "feats-srd:WqAgDITfHmh1uGSm",
            ],
            SpellPool::CommonOrLearnedOrAccess,
        ),
    ] {
        for provider in tiers {
            let offers = choices(provider);
            assert!(!offers.is_empty(), "{provider}");
            for offer in offers {
                let witness = offer.spell.unwrap();
                assert!(witness.trigger.is_some());
                let Advancement::Spell(s) = witness.advancement else {
                    panic!()
                };
                let Some(rule) = s.effect.pick() else {
                    panic!()
                };
                assert_eq!(rule.pool, pool, "{provider}");
                assert_eq!(rule.filter, atlas_domain::SpellListFilter::Ordinary);
                assert_eq!(
                    offer.conditional_members.is_empty(),
                    pool == SpellPool::Common
                );
                assert!(
                    !s.written.contains("cantrip") && !s.written.contains("apparition"),
                    "{}",
                    s.written
                );
            }
        }
    }
}
