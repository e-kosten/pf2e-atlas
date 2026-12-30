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
    assert!(reader.read_metrics().sql_statements <= 22);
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
            assert!(offer.members.is_subset(&pool.members));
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
            .filter(|(r, c)| c.is_none() && receipt.repeats_prior_spell(r))
            .collect();
        assert_eq!(matches.len(), usize::from(guard.is_some()));
        if let Some((earlier, _)) = matches.first() {
            matched += 1;
            assert!(!earlier.repeats_prior_spell(&receipt));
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
            assert!(!receipt.repeats_prior_spell(&changed));
            let mut changed = earlier.clone();
            changed
                .contributor
                .as_mut()
                .unwrap()
                .producer_field
                .push_str("/2");
            assert!(!receipt.repeats_prior_spell(&changed));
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
            ("local alternatives", 29),
            ("non-record", 2),
            ("local collection", 28),
            ("ancestry permission", 5),
            ("via class feature", 3),
            ("shared collection", 18),
            ("direct prompt", 89)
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
    let mut selections = 0;
    let mut additions = BTreeMap::new();
    let mut new_immediate = 0;
    let mut immediate = Vec::new();
    let mut ranks = BTreeMap::<_, Vec<_>>::new();
    let mut by_member = BTreeMap::new();
    for tradition in super::spells::TRADITIONS {
        let key = PoolKey::Spells(tradition);
        let pools = reader
            .progression_pools(&BuildCatalog::default(), PoolQuery::Pool(&key))
            .unwrap();
        let pool = &pools.pools[&key];
        let search = |scope| {
            let query = crate::query::validate_query(
                &atlas_record::progression::spell_list_predicate(tradition, scope),
            )
            .unwrap();
            let sort = ResultSort::attribute(SortField::Name, SortDirection::Asc);
            let page = reader.eligible_keys(&query, None, sort, 0, 1024).unwrap();
            assert_eq!(page.keys.len(), page.total);
            page.keys.into_iter().collect::<BTreeSet<_>>()
        };
        assert_eq!(search(None), pool.members);
        let cantrips = search(Some(false));
        let common = search(Some(true));
        for offer in &pool.offers {
            let spelling = offer.spell.as_ref().unwrap();
            let Advancement::Spell(benefit) = &spelling.advancement else {
                assert_eq!(pool.members, offer.members);
                continue;
            };
            if matches!(benefit.effect, Benefit::Rule { .. }) {
                *additions.entry(offer.provider.clone()).or_insert(0usize) += 1;
                new_immediate += usize::from(spelling.is_immediate());
            } else {
                selections += 1;
            }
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
            {
                let reverse = by_member.entry(member.clone()).or_insert_with(|| {
                    reader
                        .progression_pools(&BuildCatalog::default(), PoolQuery::Record(member))
                        .unwrap()
                });
                let matched = reverse.pools[&key]
                    .offers
                    .iter()
                    .filter(|o| {
                        o.members.contains(member)
                            && o.spell.as_ref().is_some_and(PoolSpell::is_immediate)
                    })
                    .filter(|other| {
                        other.provider == offer.provider && other.source == offer.source
                    })
                    .collect::<Vec<_>>();
                assert_eq!(matched.len(), usize::from(spelling.is_immediate()));
                if let [route] = matched.as_slice() {
                    assert_eq!(route.members, offer.members);
                    assert_eq!(
                        route.conditional_members.contains(member),
                        offer.conditional_members.contains(member)
                    );
                    assert_eq!(route.spell, offer.spell);
                }
            }
            if let Some(trigger) = &spelling.trigger {
                let Benefit::SpellSlot { rank, .. } = trigger.effect else {
                    panic!("expected rank")
                };
                assert!(!offer.members.is_empty());
                assert!(offer.members.is_disjoint(&cantrips));
                assert!(
                    offer
                        .members
                        .iter()
                        .all(|member| pool.level(member) == Some(rank))
                );
                assert_eq!(spelling.is_immediate(), trigger.level.is_none());
                let via = spelling.via.as_ref().unwrap_or(&offer.provider);
                ranks
                    .entry(via.clone())
                    .or_default()
                    .push((rank, trigger.level));
            } else if let Benefit::Rule { rule } = benefit.effect {
                use atlas_domain::{SpellPool, SpellRank};
                assert_eq!(spelling.is_immediate(), benefit.level.is_none());
                assert!(rule.is_list_pick());
                assert!(!offer.members.is_empty());
                assert!(offer.conditional_members.is_subset(&offer.members));
                let expected: BTreeSet<_> = pool
                    .members
                    .iter()
                    .filter(|m| match rule.candidate_rank() {
                        SpellRank::Cantrip => cantrips.contains(*m),
                        SpellRank::Exact { rank } => {
                            !cantrips.contains(*m) && pool.level(m) == Some(rank)
                        }
                        SpellRank::Through { maximum } => {
                            !cantrips.contains(*m) && pool.level(m).is_some_and(|r| r <= maximum)
                        }
                        _ => panic!("unhandled candidate rank"),
                    })
                    .cloned()
                    .collect();
                if rule.pool == SpellPool::Common {
                    assert!(offer.members.is_subset(&expected));
                    assert!(offer.conditional_members.is_empty());
                } else {
                    assert_eq!(offer.members, expected);
                }
            } else {
                assert!(spelling.is_immediate());
                let expected = if matches!(benefit.effect, Benefit::SpellbookCantrips { .. }) {
                    &common
                } else {
                    &cantrips
                };
                assert_eq!(offer.members, *expected);
            }
        }
    }
    assert_eq!(selections, 20);
    assert_eq!(immediate.len(), 10 + new_immediate);
    assert_eq!(additions[&id("classfeatures:S6WW4Yyg4XonXGHD")], 21);
    assert_eq!(additions[&id("classfeatures:fEOj0eOBe34qYdAa")], 19);
    assert_eq!(additions.values().sum::<usize>(), 44);
    assert_eq!(new_immediate, 8);
    let providers = immediate
        .iter()
        .map(|offer| offer.provider.clone())
        .collect();
    let forward = reader.immediate_spell_offers(&providers).unwrap();
    assert_eq!(forward.len(), immediate.len());
    assert!(immediate.iter().all(|offer| forward.contains(offer)));
    assert_eq!(ranks.len(), 2);
    for provider in ["feats-srd:NSyzjkDdQU2A75mX", "feats-srd:SHUfHzElHZPXJFiP"] {
        let ranks = ranks.get_mut(&id(provider)).unwrap();
        ranks.sort();
        assert_eq!(
            *ranks,
            vec![
                (1, None),
                (2, Some(6)),
                (3, Some(8)),
                (4, None),
                (5, Some(14)),
                (6, Some(16)),
                (7, None),
                (8, Some(20))
            ]
        );
    }
}
