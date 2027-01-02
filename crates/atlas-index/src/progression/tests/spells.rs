//! Isolated publications keep unrelated paths out of the traversal checks.
use super::*;
use atlas_domain::{ResultSort, SortDirection, SortField};

fn results(reader: &SqliteIndexReader, query: &str) -> Vec<String> {
    reader
        .eligible_keys(
            &crate::query::parse_where(query).unwrap(),
            None,
            ResultSort::attribute(SortField::Name, SortDirection::Asc),
            0,
            100,
        )
        .unwrap()
        .keys
        .into_iter()
        .map(|k| k.to_string())
        .collect()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn three_psychic_offers_do_not_import_the_class_roster() {
    let files = [
        ("classes", "classes/psychic"),
        ("classfeatures", "class-features/conscious-mind"),
        ("classfeatures", "class-features/the-tangible-dream"),
        ("feats-srd", "feats/archetype/psychic/psychic-dedication"),
        ("feats-srd", "feats/archetype/psychic/psi-development"),
        (
            "feats-srd",
            "feats/class/psychic/level-6/parallel-breakthrough",
        ),
        ("spells-srd", "spells/focus/imaginary-weapon"),
        ("spells-srd", "spells/focus/astral-rain"),
        ("spells-srd", "spells/focus/hologram-cage"),
        ("spells-srd", "spells/spells/cantrip/figment"),
        ("spells-srd", "spells/spells/cantrip/shield"),
    ];
    let (_dir, path) = build(&pinned_input(&files, None));
    crate::validate_artifact(&path).unwrap();
    let reader = crate::test_support::open_reader(&path).unwrap();
    let mind = "classfeatures:8dAm3ULUqaK4N5a7";
    let weapon = "spells-srd:sUr5KCpeE6AXfvPp";
    let rain = "spells-srd:nUSi2B7RhIKjaiXQ";
    let class = results(
        &reader,
        &format!("progression_from('{mind}', ['grants'], 'direct')"),
    );
    let cage = "spells-srd:wykbu2KW9tMBRySr";
    let figment = "spells-srd:0zU8CPejjQFnhZFI";
    let shield = "spells-srd:TVKNbcgTee19PXZR";
    assert_eq!(class, [rain, figment, cage, weapon, shield]);
    for (provider, expected) in [
        ("feats-srd:OW3W2vMARiojda7e", &[figment, shield][..]),
        ("feats-srd:HkbP5zbN2meRiP7w", &[figment, shield, weapon]),
        ("feats-srd:KgD26HpSrKyciB8f", &[figment, shield, weapon]),
    ] {
        let offered = results(
            &reader,
            &format!("progression_with('{mind}', 'offers', '{provider}')"),
        );
        let mut keys = offered.iter().map(String::as_str).collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(keys, expected, "{provider}");
        for depth in ["direct", "indirect", "any_depth"] {
            let from = results(
                &reader,
                &format!(
                    "progression_from('{provider}', ['offers','grants','conditional_grants'], '{depth}')"
                ),
            );
            assert!(
                !from.iter().any(|r| r == rain || r == cage),
                "{provider} {depth}"
            );
            if depth == "direct" {
                assert_eq!(
                    from.into_iter()
                        .filter(|r| r.starts_with("spells-srd:"))
                        .collect::<Vec<_>>(),
                    offered
                );
            }
        }
        // Psychic Dedication also grants training. It may occupy the first
        // display unit, while all spell options stay together on the next.
        let mut choices = Vec::new();
        let mut seen = BTreeSet::new();
        for offset in 0.. {
            let page = reader
                .read_outcome_paths(Some(&provider.parse().unwrap()), None, offset, 1)
                .unwrap();
            if page.grants.is_empty() {
                assert_eq!((provider, offset), ("feats-srd:HkbP5zbN2meRiP7w", 1));
                assert_eq!(page.entries.len(), 2); // Initial pool and Refocus permission.
                assert!(!page.has_more);
                break;
            }
            assert_eq!(page.grants.len(), 1, "{provider} offset {offset}");
            for (&part, grant) in &page.grants {
                assert!(seen.insert(part), "{provider} repeated part {part}");
                for group in grant.contributions() {
                    assert_eq!(page.entries.len(), group.members.len());
                    choices.push(group.members.len());
                }
            }
            if !page.has_more {
                break;
            }
        }
        assert_eq!(choices, [expected.len()]);
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn browse_membership_never_expands_a_pool_and_only_deity_lists_supply_offers() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let files = [
        (
            "feats-srd",
            "feats/class/shared-class-feats/level-2/cantrip-expansion",
        ),
        ("deities", "deities/core-gods/sarenrae"),
        ("spells-srd", "spells/spells/rank-3/fireball"),
        ("spells-srd", "spells/spells/cantrip/detect-magic"),
        ("classes", "classes/druid"),
        ("classfeatures", "class-features/druid-spellcasting"),
        ("classes", "classes/sorcerer"),
        ("classfeatures", "class-features/sorcerer-spellcasting"),
        ("classes", "classes/bard"),
        ("classfeatures", "class-features/bard-spellcasting"),
        ("spells-srd", "spells/spells/rank-3/lightning-bolt"),
        ("spells-srd", "spells/spells/cantrip/figment"),
    ];
    let expansion = "feats-srd:A7ofsoPva0UtjqrX";
    let fireball = "spells-srd:sxQZ6yqTn0czJxVd";
    let deity = "deities:BNycwu3I21dTh4D9";
    let input = |phase: usize| {
        let end = files.len() - usize::from(phase == 0);
        let mut source = pinned_input(&files[..end], None);
        let mut mutate = |index: usize, field: &str, value: serde_json::Value| {
            let (pack, name) = files[index];
            let mut item: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join(format!("{name}.json"))).unwrap())
                    .unwrap();
            *item.pointer_mut(field).unwrap() = value;
            let mut entry = record(pack, "Item", item);
            let slot = source
                .records
                .iter_mut()
                .find(|p| p.record.key() == entry.record.key())
                .unwrap();
            entry
                .preparation_context_hash
                .clone_from(&slot.preparation_context_hash);
            *slot = entry;
        };
        if phase >= 2 {
            mutate(3, "/system/traits/traditions", json!(["arcane"]));
        }
        if phase >= 3 {
            mutate(
                1,
                "/system/spells/3",
                // Retarget a valid offer, then withdraw it with a cantrip.
                if phase == 3 {
                    json!("Compendium.pf2e.spells-srd.Item.Lightning Bolt")
                } else {
                    json!("Compendium.pf2e.spells-srd.Item.Detect Magic")
                },
            );
        }
        resolve_fixture_references(&mut source);
        source
    };
    let (_dir, path) = build(&input(0));
    let mut snapshot = None;
    let mut edge_count = None;
    for phase in 0..5 {
        if phase > 0 {
            crate::test_support::publish_input(&path, &input(phase)).unwrap();
        }
        crate::validate_artifact(&path).unwrap();
        let reader = crate::test_support::open_reader(&path).unwrap();
        let spells = results(
            &reader,
            "kind == 'cantrip' && 'occult' in spell.traditions && spell.focus == false",
        );
        let detect = "spells-srd:gpzpAAAJ1Lza2JVl";
        let figment = "spells-srd:0zU8CPejjQFnhZFI";
        let expected = match phase {
            0 => vec![detect],
            1 => vec![detect, figment],
            _ => vec![figment],
        };
        assert_eq!(spells, expected, "phase {phase}");
        // A fixed list and a variable list share one target. Neither requires a
        // daily schedule (the chapter is absent) or expands with list membership.
        let druid = "classfeatures:b8pnRxGuNzG0buuh";
        let bard = "classfeatures:fEOj0eOBe34qYdAa";
        let sorcerer = "classfeatures:gmnx7e1g08bppbqt";
        for (tradition, owner) in [("primal", druid), ("occult", bard)] {
            for (selection, expected) in [("fixed", owner), ("automatic", sorcerer)] {
                assert_eq!(
                    results(
                        &reader,
                        &format!(
                            "progression_effects.exists(e, e.target == '{tradition} spells' && e.operation == 'grant' && e.selection == '{selection}')"
                        )
                    ),
                    [expected],
                );
            }
            let forward = reader
                .read_outcome_paths(Some(&owner.parse().unwrap()), None, 0, 1)
                .unwrap();
            assert!(!forward.has_more);
            let [path] = forward.entries.as_slice() else {
                panic!("expected one list for {owner}")
            };
            assert!(path.condition.is_none());
            assert_eq!(path.timing.earliest_level, Some(1));
            let reverse = reader
                .read_outcome_paths(None, Some(&path.subject), 0, 2)
                .unwrap();
            assert!(!reverse.has_more);
            assert_eq!(reverse.entries.len(), 2);
            assert_eq!(
                reverse
                    .entries
                    .iter()
                    .filter(|route| route.condition.is_some())
                    .count(),
                1
            );
            for route in &reverse.entries {
                assert_eq!(route.subject, path.subject);
                assert_eq!(
                    route.record.to_string(),
                    if route.condition.is_some() {
                        sorcerer
                    } else {
                        owner
                    }
                );
            }
        }
        for source in [expansion, druid, bard, sorcerer] {
            for depth in ["direct", "indirect", "any_depth"] {
                assert!(results(&reader,&format!("progression_from('{source}', ['offers','grants','conditional_grants'], '{depth}')")).is_empty());
            }
        }
        let edges = reader
            .native()
            .unwrap()
            .query_row("SELECT count(*) FROM progression_edges", [], |r| {
                r.get::<_, usize>(0)
            })
            .unwrap();
        let group = reader
            .read_outcome_paths(Some(&expansion.parse().unwrap()), None, 0, 1)
            .unwrap();
        assert_eq!(group.entries.len(), 1);
        let initial = *edge_count.get_or_insert(edges);
        assert_eq!(edges, initial - usize::from(phase == 4));
        let state = (
            group.entries[0].outcome.clone(),
            group.entries[0].condition.clone(),
        );
        assert_eq!(snapshot.get_or_insert_with(|| state.clone()), &state);
        let offers = results(
            &reader,
            &format!("progression_from('{deity}', ['offers'], 'direct')"),
        );
        match phase {
            3 => assert_eq!(offers, ["spells-srd:9AAkVUCwF6WVNNY2"]),
            4 => assert!(offers.is_empty()),
            _ => assert_eq!(offers, [fireball]),
        }
        assert!(
            results(
                &reader,
                &format!("progression_from('{deity}', ['grants'], 'direct')")
            )
            .is_empty()
        );
        assert!(
            !results(&reader, "'divine' in spell.traditions")
                .iter()
                .any(|s| s == fireball)
        );
    }
}
