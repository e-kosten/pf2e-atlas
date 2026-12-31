use super::*;
mod bindings;
mod inventory;
mod parity;
// Reconstruct the valid dependent visits from the pinned domains, independently
// of ChoiceScope::matches. A spell-source deity never stands alone or supplies worship.
impl ChoiceProjection<'_> {
    pub(in crate::progression) fn audit_domains(
        &self,
        route: &BuildRoute,
    ) -> Vec<(ChoiceScope, BTreeSet<RecordKey>)> {
        let choice = route.decision.choice.unwrap();
        let base = ChoiceScope::offered(&self.catalog, route, choice);
        if route.decision.mode != Terms::SpellSource || choice != BuildChoice::Deity {
            return vec![(base, route.candidates.clone())];
        }
        assert!(base.active(&self.catalog).is_err());
        let mysteries = self
            .catalog
            .from_provider(&route.provider)
            .find(|r| {
                r.decision.mode == Terms::SpellSource
                    && r.decision.choice == Some(BuildChoice::Mystery)
            })
            .unwrap();
        mysteries
            .candidates
            .iter()
            .map(|parent| {
                let scope = ChoiceScope {
                    prior: Some(parent.clone()),
                    ..base.clone()
                };
                let expected = route
                    .candidates
                    .iter()
                    .filter(|k| bindings::qualified(&self.catalog, route, &scope, k))
                    .cloned()
                    .collect::<BTreeSet<_>>();
                assert!(!expected.is_empty() && expected.len() < route.candidates.len());
                (scope, expected)
            })
            .collect()
    }
}

fn answer_scope(row: &ProgressionAccessEntryView) -> Option<String> {
    assert!(row.actions.len() <= 1);
    row.actions
        .first()
        .map(crate::progression::collections::decision_scope)
}
fn key(key: &str) -> RecordKey {
    RecordKey::parse(key).unwrap()
}

#[test]
fn shared_members_count_when_alone_but_always_belong_to_the_decision() {
    use atlas_record::progression::decisions::Decision;
    let provider = key("feats:provider");
    let choices = BTreeSet::from([key("features:a"), key("features:b")]);
    let mut catalog = BuildCatalog::default();
    catalog.routes.push(
        BuildRoute {
            provider: provider.clone(),
            decision: Decision {
                choice: Some(BuildChoice::Muse),
                mode: Terms::Reduced,
                picks: 1,
                via: None,
                level: None,
                positions: vec![0],
            },
            candidates: choices.clone(),
        }
        .into(),
    );
    let mut ordinary = BuildOptions {
        elective: choices.clone(),
        ..Default::default()
    };
    let only = totals::destinations(&catalog, &provider, Some(&ordinary), None);
    assert_eq!(only.total, 2);
    assert!(only.direct.is_empty());
    assert_eq!(only.shared[&BuildChoice::Muse][0].candidates, choices);
    ordinary.elective.extend([key("feats:a"), key("feats:b")]);
    let mixed = totals::destinations(&catalog, &provider, Some(&ordinary), None);
    assert_eq!(mixed.total, 3);
    assert!(mixed.direct.is_empty());
    assert_eq!(mixed.shared.len(), 1);
}
#[test]
fn canonical_scopes_keep_bindings_separate() {
    let scope = ChoiceScope {
        route: None,
        prior: None,
        choice: BuildChoice::Deity,
        provider: Some(key("feats:provider")),
        member: Some(key("deities:a")),
        fact: Some("individual-deity".into()),
    };
    let canonical = scope.encode().unwrap();
    assert_eq!(ChoiceScope::parse(&canonical).unwrap(), scope);
    let mut boundary = ChoiceScope {
        fact: Some(String::new()),
        ..scope
    };
    let available = 4096 - boundary.encode().unwrap().len();
    boundary.fact = Some("x".repeat(available));
    assert_eq!(
        ChoiceScope::parse(&boundary.encode().unwrap()).unwrap(),
        boundary
    );
    boundary.fact = Some("x".repeat(available + 1));
    for invalid in [
        "v1:{}".to_owned(),
        canonical.replacen("v1:", "v2:", 1),
        format!("{canonical} "),
        boundary.encode().unwrap(),
    ] {
        assert_eq!(
            ChoiceScope::parse(&invalid)
                .unwrap_err()
                .into_app_error()
                .code,
            atlas_app_model::AppErrorCode::InvalidRequest
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_build_choices() {
    let retrieval = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let catalog = &retrieval.build_catalog(None, None, true).unwrap();
    // Search offers include additions to a spell list, even though these
    // never ask the player to choose a spell. Named cantrip choices do.
    let spells = [
        ("deities:BNycwu3I21dTh4D9", 0),       // Sarenrae
        ("feats-srd:OW3W2vMARiojda7e", 12),    // Psychic Dedication
        ("feats-srd:HkbP5zbN2meRiP7w", 18),    // Psi Development
        ("feats-srd:KgD26HpSrKyciB8f", 18),    // Parallel Breakthrough
        ("classfeatures:8dAm3ULUqaK4N5a7", 0), // The Tangible Dream's fixed class awards
    ];
    let selected = retrieval
        .build_options(&spells.iter().map(|(id, _)| key(id)).collect())
        .unwrap();
    for (id, expected) in spells {
        let offers = selected
            .get(&key(id))
            .into_iter()
            .flat_map(|row| &row.elective)
            .filter(|target| target.pack().as_str() == "spells-srd")
            .count();
        assert_eq!(offers, expected, "{id}");
    }
    let examples = [
        ("Cackle", "feats-srd:0BR61rW4JFOfO7T7", 0),
        ("Reach Spell", "feats-srd:BWomK7EVY0WXxWgh", 1),
        ("Cauldron", "feats-srd:zUtdBd3IbM7UX0AD", 2),
        ("Witch's Armaments", "feats-srd:XHaxSBOaFMnBbBKt", 6),
        ("Old-Blood", "heritages:PbXqlzRdQbKLQx1R", 2),
        ("Courtly Graces", "feats-srd:JtjnFsOToBLnSRO9", 1),
        ("Streetwise", "feats-srd:X2jGFfLU5qI5XVot", 3),
        ("Medic", "feats-srd:MJg24e9fJd7OASvF", 5),
        ("Treat Condition", "feats-srd:rfnEcjxIFqwlJwJT", 2),
        ("Caveclimber", "heritages:5A1wMPdzN1OWE4cY", 0),
        ("Dragonscaled", "heritages:P8BP1un5BTrwXoBy", 7),
        ("Adopted", "feats-srd:ihN8gkHSdPG9Trte", 54),
        ("Adaptive Anadi", "heritages:7gGcpQMqnZhBDZLI", 4),
        ("Remnants", "feats-srd:XphnZlPp7jEqeyeo", 30),
        ("Cultural", "feats-srd:Z56DtGBd3AcZOCeG", 54),
        ("Elemental", "feats-srd:IUQPZnHQYQbnxFzo", 24),
        ("Runtsage", "feats-srd:qUZnrueC2a0zf95N", 41),
        ("Runelord", "classfeatures:HYTaibaCGE85rhbZ", 7),
        ("Summoner", "feats-srd:SwzPqEsLzZpNufvm", 9),
        ("Commander", "feats-srd:e9iVLfL7KIfUG3NV", 6),
        ("Order Explorer", "feats-srd:9onf3uGvZRnNLPR6", 2),
        ("Cleric", "feats-srd:smCDaPlpRDA47xjK", 7),
        ("Enigma", "classfeatures:4ripp6EfdVpS0d60", 7),
        ("Basic Synergy", "feats-srd:TC6zELq2BOqVfgMh", 15),
        ("Makari", "heritages:e6ykfotynKPzR2PT", 5),
        ("Born of Elements", "heritages:RXn2y7QVHVB0XHr8", 9),
        ("Beast Trainer", "feats-srd:wtTye8OrC9cuK7YP", 3),
    ];
    let ordinary = retrieval
        .build_options(&examples.iter().map(|(_, id, _)| key(id)).collect())
        .unwrap();
    let mut failures = Vec::new();
    for (name, id, expected) in examples {
        let k = key(id);
        let counted = totals::destinations(catalog, &k, ordinary.get(&k), None);
        if counted.total != expected {
            failures.push(format!(
                "{name} has {} expected {expected}, {} shared, {} direct",
                counted.total,
                counted.shared.len(),
                counted.direct.len()
            ))
        }
    }
    for (id, choice, count) in [
        ("feats-srd:smCDaPlpRDA47xjK", BuildChoice::Deity, 476),
        ("classfeatures:ONKUKCdsbGwhVoUb", BuildChoice::Deity, 458),
        ("feats-srd:qvWmW5JWpVBDyGqe", BuildChoice::Ikon, 21),
        ("feats-srd:9onf3uGvZRnNLPR6", BuildChoice::Order, 9),
        ("feats-srd:SwzPqEsLzZpNufvm", BuildChoice::Eidolon, 15),
        ("feats-srd:JIpjpZ8VneQomkZw", BuildChoice::Innovation, 3),
        ("feats-srd:e9iVLfL7KIfUG3NV", BuildChoice::Tactics, 15),
    ] {
        let provider = key(id);
        let route = catalog
            .from_provider(&provider)
            .find(|r| r.decision.choice == Some(choice));
        let found = route.map_or(0, |r| r.candidates.len());
        if found != count {
            failures.push(format!("{choice:?} has {found}, expected {count}"))
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        catalog
            .routes
            .iter()
            .all(|r| !r.candidates.contains(&r.provider))
    );
    let conservator = key("backgrounds:Ods1qOZ8CTCru8XQ");
    let pair = &catalog.paired[&conservator];
    assert_eq!(pair[&key("feats-srd:ASy9AKEIRxPYUi5o")], "Crafting");
    assert_eq!(pair[&key("feats-srd:W6Gl9ePmItfDHji0")], "Thievery");
    let weapon = key("classfeatures:bok3P78CMchFibxC");
    let blunt = key("classfeatures:O3r84Uv6HytaSIbX");
    let terms = qualifications::qualifications(
        catalog,
        catalog.from_provider(&weapon).next().unwrap(),
        &blunt,
    );
    assert_eq!(
        terms,
        ["Requires a ranged weapon. Incompatible with a thrown weapon or an advanced weapon."]
    );
    let wizard = key("classfeatures:xYYhJtGhFSWNifcO");
    assert_eq!(
        catalog
            .from_provider(&wizard)
            .next()
            .unwrap()
            .candidates
            .len(),
        5
    );
    let initial = key("classfeatures:IDBB44egwiQ4qZNh");
    let first = catalog.from_provider(&initial).next().unwrap();
    assert_eq!(
        totals::destinations(
            catalog,
            &key("classfeatures:X11Y3T1IzmtNqGMV"),
            None,
            Some(first)
        )
        .direct
        .len(),
        4
    );
    let excluded = key("feats-srd:EOmTf95t03y4IGdp");
    let reverse = ChoiceProjection::focused(&retrieval, Some(&excluded), false).unwrap();
    for data in [catalog, &reverse.catalog] {
        let mut checked = 0;
        for r in data
            .routes
            .iter()
            .filter(|r| matches!(r.decision.mode, Terms::Fury | Terms::InstinctAbility))
        {
            checked += 1;
            assert!(!r.candidates.contains(&excluded));
        }
        assert_eq!(checked, 2);
    }
    let air = key("classfeatures:vEiENk0IzuzRQesp");
    let gate = catalog
        .from_provider(&air)
        .find(|r| r.decision.choice == Some(BuildChoice::Gate))
        .unwrap();
    for element in &gate.candidates {
        let filtered = totals::destinations(catalog, element, None, Some(gate));
        assert!(!filtered.direct.is_empty());
        assert!(
            filtered
                .direct
                .iter()
                .all(|k| catalog.level(k).unwrap() <= 5)
        );
    }
    let provider = key("feats-srd:9onf3uGvZRnNLPR6");
    let order = catalog
        .from_provider(&provider)
        .find(|r| r.decision.choice == Some(BuildChoice::Order))
        .unwrap();
    let orders = order.candidates.clone();
    let starts = retrieval.build_options(&orders).unwrap();
    for member in orders {
        let selections = totals::destinations(catalog, &member, starts.get(&member), Some(order));
        // Spore and Cultivation ordinarily grant Leshy Familiar,
        // whose prerequisite names Leaf Order only.
        let confirmed = usize::from(!matches!(
            member.to_string().as_str(),
            "classfeatures:IiYUhFGqq2Nw0b5Y" | "classfeatures:X0k3njLOLX0322Po"
        ));
        assert_eq!(selections.direct.len(), confirmed, "{member}");
        if member == key("classfeatures:u4nlOzPj2WHkIj9l") {
            assert_eq!(
                selections.direct,
                BTreeSet::from([key("feats-srd:7y1BCJLrdk9mKXlc")])
            );
        }
        assert_eq!(
            selections.total,
            totals::destinations(catalog, &member, starts.get(&member), None).total + confirmed
        );
    }
    let elf = key("ancestries:PgKmsA2aKdbLU6O0");
    assert_eq!(catalog.native[&elf].len(), 50);
    assert_eq!(catalog.first_level[&elf], 22);
    let enigma = key("classfeatures:4ripp6EfdVpS0d60");
    assert_eq!(
        totals::destinations(
            catalog,
            &enigma,
            ordinary.get(&enigma),
            Some(
                catalog
                    .routes
                    .iter()
                    .find(|r| r.decision.mode == Terms::Reduced && r.candidates.contains(&enigma))
                    .unwrap()
            )
        )
        .total,
        8
    );
    let scope = ChoiceScope {
        route: None,
        prior: None,
        choice: BuildChoice::Deity,
        provider: None,
        member: None,
        fact: Some(atlas_search::facts::INDIVIDUAL.into()),
    };
    let routes = scope.routes(catalog);
    assert!(routes.len() >= 6);
    for r in routes {
        assert_eq!(scope.candidates(catalog, r).len(), 419)
    }
}

#[test]
fn sibling_routes_round_trip_without_counting_the_same_choice_twice() {
    use atlas_record::progression::decisions::Decision;
    let provider = key("classes:provider");
    let mut catalog = BuildCatalog::default();
    for position in 0..2 {
        catalog.routes.push(
            BuildRoute {
                provider: provider.clone(),
                decision: Decision {
                    choice: Some(BuildChoice::Muse),
                    mode: Terms::Standard,
                    positions: vec![position],
                    via: None,
                    picks: 1,
                    level: None,
                },
                candidates: BTreeSet::from([key("features:a"), key("features:b")]),
            }
            .into(),
        );
    }
    let summary = totals::destinations(&catalog, &provider, None, None);
    assert_eq!(summary.total, 1);
    assert!(summary.direct.is_empty());
    for route in &catalog.routes {
        let mut scope = ChoiceScope {
            choice: BuildChoice::Muse,
            provider: Some(provider.clone()),
            member: None,
            fact: None,
            prior: None,
            route: ChoiceScope::discriminator(&catalog, route),
        };
        let parsed = ChoiceScope::parse(&scope.encode().unwrap()).unwrap();
        assert_eq!(parsed.active(&catalog).unwrap().decision, route.decision);
        scope.route = None;
        assert!(scope.active(&catalog).is_err());
        scope.route = Some(Decision {
            picks: 0,
            ..route.decision.clone()
        });
        assert!(scope.active(&catalog).is_err());
    }
    // An empty sibling still distinguishes the single available offer.
    std::sync::Arc::make_mut(&mut catalog.routes[1])
        .candidates
        .clear();
    let only = totals::destinations(&catalog, &provider, None, None);
    assert!(only.direct.is_empty());
    assert_eq!(only.total, 2);
    let route = only.shared[&BuildChoice::Muse][0];
    let scope = ChoiceScope::offered(&catalog, route, BuildChoice::Muse);
    assert_eq!(scope.active(&catalog).unwrap().decision, route.decision);
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_choice_pages_and_measure_batches() {
    use std::time::Instant;
    let reader = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    reader.reset_read_metrics();
    let start = Instant::now();
    let projection = ChoiceProjection::new(&reader).unwrap();
    eprintln!("catalog {:?} {:?}", start.elapsed(), reader.read_metrics());
    let catalog = &projection.catalog;
    let mut routes = BTreeSet::new();
    for route in &catalog.routes {
        if matches!(route.decision.mode, Terms::Individual | Terms::Languages) {
            continue;
        }
        assert!(
            !route.candidates.is_empty(),
            "{} {:?}",
            route.provider,
            route.decision
        );
        let Some(choice) = route.decision.choice else {
            continue;
        };
        for (scope, members) in projection.audit_domains(route) {
            assert_eq!(scope.choice, choice);
            assert!(routes.insert(scope.encode().unwrap()));
            assert_eq!(scope.active(catalog).unwrap().decision, route.decision);
            assert_eq!(scope.candidates(catalog, route), members);
            for target in &route.candidates {
                let reverse = ChoiceScope {
                    member: Some(target.clone()),
                    ..scope.clone()
                };
                assert_eq!(
                    reverse.active(catalog).is_ok(),
                    members.contains(target),
                    "{target}"
                );
            }
        }
    }
    for (provider, choice, expected) in [
        ("feats-srd:smCDaPlpRDA47xjK", BuildChoice::Deity, 476),
        ("feats-srd:9onf3uGvZRnNLPR6", BuildChoice::Order, 9),
        ("feats-srd:dIH771mt4PcVTyAs", BuildChoice::Muse, 6),
        ("feats-srd:ihN8gkHSdPG9Trte", BuildChoice::Ancestry, 54),
    ] {
        let scope = ChoiceScope {
            choice,
            provider: Some(key(provider)),
            member: None,
            fact: None,
            prior: None,
            route: None,
        };
        reader.reset_read_metrics();
        let start = Instant::now();
        let projection =
            ChoiceProjection::focused(&reader, None, choice == BuildChoice::Ancestry).unwrap();
        let route = scope.active(&projection.catalog).unwrap();
        assert_eq!(scope.active(catalog).unwrap().candidates, route.candidates);
        eprintln!(
            "focused {choice:?} {:?} {:?}",
            start.elapsed(),
            reader.read_metrics()
        );
        let mut offset = 0;
        let mut seen = BTreeSet::new();
        loop {
            reader.reset_read_metrics();
            let start = Instant::now();
            let page = candidate_page(
                &projection,
                &route.candidates,
                CandidateSource::Shared(route, &scope, &projection.answers),
                offset,
                true,
            )
            .unwrap();
            let metrics = reader.read_metrics();
            eprintln!(
                "{choice:?} offset={offset} rows={} bytes={} elapsed={:?} {metrics:?}",
                page.entries.len(),
                serde_json::to_vec(&page).unwrap().len(),
                start.elapsed()
            );
            assert!(metrics.sql_statements < 72, "{metrics:?}");
            for entry in page.entries {
                assert!(seen.insert(key(&entry.navigation.record_key)));
                if entry.title == "Enigma" {
                    assert_eq!(entry.option_count, Some(8))
                }
                if entry.title == "Elf" {
                    assert_eq!(entry.option_count, Some(50));
                    assert!(matches!(
                        entry.actions[0].subject,
                        ProgressionSubject::Pool { .. }
                    ));
                    assert_eq!(entry.actions[0].title, "Elf feats")
                }
                let visit =
                    ChoiceScope::parse(&answer_scope(&entry).expect("missing answer scope"))
                        .unwrap();
                assert_eq!(visit.member, Some(key(&entry.navigation.record_key)));
                assert_eq!(visit.active(catalog).unwrap().provider, route.provider);
            }
            let Some(next) = page.next_offset else { break };
            assert_eq!(next, offset + LIST_PAGE_SIZE);
            offset = next;
        }
        assert_eq!(seen.len(), expected);
        assert_eq!(seen, route.candidates);
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn overlapping_local_decisions_retain_distinct_evidence_on_one_member() {
    let reader = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let route = projection
        .catalog
        .routes
        .iter()
        .find(|r| r.decision.choice.is_none() && !r.candidates.is_empty())
        .unwrap();
    let member = route.candidates.first().unwrap().clone();
    let mut additional = route.as_ref().clone();
    additional.decision.positions = vec![9999];
    let page = candidate_page(
        &projection,
        &BTreeSet::from([member]),
        CandidateSource::Local(&[route, &additional]),
        0,
        true,
    )
    .unwrap();
    let [row] = page.entries.as_slice() else {
        panic!("expected one member")
    };
    let [first, second] = row.routes.as_slice() else {
        panic!("expected both decisions")
    };
    assert_ne!(first.id, second.id);
    assert_eq!(second.evidence[0].location.field, "/system/rules/9999");
    assert_eq!(first.target, second.target);
}
