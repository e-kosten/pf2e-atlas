//! Independent oracle for the pinned corpus. Inspect the source packs
//! directly, without relying on prepared selector membership or row counts.
use super::*;
use serde_json::Value;
use std::path::Path;

fn visit(dir: &Path, check: &mut impl FnMut(Value)) {
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.is_dir() {
            visit(&path, check)
        } else if path.extension().is_some_and(|s| s == "json") {
            let doc: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            if doc["system"].is_object() {
                check(doc)
            }
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX and ATLAS_PF2E_SOURCE"]
fn audit_independent_choice_sets() {
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let pin =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let projection = ChoiceProjection::new(&reader).unwrap();
    let catalog = &projection.catalog;
    let mut deities = BTreeSet::new();
    let mut pantheons = BTreeSet::new();
    let mut covenants = BTreeSet::new();
    visit(&pin.join("deities"), &mut |doc| {
        let record = key(&format!("deities:{}", doc["_id"].as_str().unwrap()));
        match doc["system"]["category"].as_str().unwrap() {
            "deity" => deities.insert(record),
            "pantheon" => pantheons.insert(record),
            "covenant" => covenants.insert(record),
            "philosophy" => false,
            other => panic!("unreviewed category {other}"),
        };
    });
    let mut summoner = BTreeSet::new();
    let mut wizard = BTreeSet::new();
    let mut barbarian = BTreeSet::new();
    let mut goblin = BTreeSet::new();
    let mut first_air = BTreeSet::new();
    let mut elf = BTreeSet::new();
    visit(&pin.join("feats"), &mut |doc| {
        let system = &doc["system"];
        let tags = &system["traits"]["value"];
        let has = |name: &str| {
            tags.as_array()
                .is_some_and(|values| values.iter().any(|v| v == name))
        };
        let id = key(&format!("feats-srd:{}", doc["_id"].as_str().unwrap()));
        if system["category"] == "class"
            && matches!(system["level"]["value"].as_u64(), Some(1 | 2))
            && has("summoner")
            && !has("tandem")
        {
            summoner.insert(id.clone());
        }
        if system["category"] == "ancestry" {
            if has("goblin") {
                goblin.insert(id.clone());
            }
            if has("elf") {
                elf.insert(id.clone());
            }
        }
        if system["level"]["value"] == 1 && system["category"] == "class" {
            if has("wizard") {
                wizard.insert(id.clone());
            }
            if has("barbarian") && doc["name"] != "Draconic Arrogance" {
                barbarian.insert(id.clone());
            }
            if has("impulse") && has("air") && !has("composite") {
                first_air.insert(id);
            }
        }
    });
    let cleric = key("feats-srd:smCDaPlpRDA47xjK");
    let patron = key("classfeatures:ONKUKCdsbGwhVoUb");
    let primary = deities.union(&pantheons).cloned().collect::<BTreeSet<_>>();
    let entire = primary.union(&covenants).cloned().collect::<BTreeSet<_>>();
    for (source, expected) in [
        (key("feats-srd:TC6zELq2BOqVfgMh"), &summoner),
        (cleric, &entire),
        (patron, &primary),
        (key("classfeatures:xYYhJtGhFSWNifcO"), &wizard),
        (key("classfeatures:k7M9jedvt31AJ5ZR"), &barbarian),
        (key("feats-srd:4T9HHOdTk3yVbeoO"), &barbarian),
        (key("feats-srd:qUZnrueC2a0zf95N"), &goblin),
    ] {
        let route = catalog.from_provider(&source).next().unwrap();
        assert_eq!(&route.candidates, expected, "{}", source);
        if route.decision.choice == Some(BuildChoice::Deity) {
            let scope = ChoiceScope {
                choice: BuildChoice::Deity,
                provider: Some(source.clone()),
                member: None,
                prior: None,
                route: None,
                fact: Some(atlas_search::facts::INDIVIDUAL.into()),
            };
            assert_eq!(scope.candidates(catalog, route), deities);
        }
    }
    // A prompt resolving an earlier heritage and a temporary effect are
    // not additional decisions. The other spell prompts are lasting picks.
    for k in [
        "feats-srd:RDObXSPRehPF09cm",
        "feat-effects:ik5QuOpF0IO275Nm",
    ] {
        assert!(catalog.from_provider(&key(k)).next().is_none());
    }
    // Parallel Breakthrough's authored award supplies the whole choice and
    // its required mind. It must not also have an unqualified literal path.
    assert!(
        catalog
            .from_provider(&key("feats-srd:KgD26HpSrKyciB8f"))
            .next()
            .is_none()
    );
    let spell_routes = [
        ("heritages:e6ykfotynKPzR2PT", 2, 1),
        ("heritages:RXn2y7QVHVB0XHr8", 8, 1),
        ("feats-srd:2HeRmbcHcsRMccir", 22, 1),
        ("feats-srd:Ekk2iEYMAXYT3EK2", 6, 1),
        ("feats-srd:Dq4JSejEdCzGNeTc", 7, 1),
        ("feats-srd:UsJtnrqWOs7puRZa", 4, 1),
        ("feats-srd:t6GBBIwX7hvvxYyV", 12, 1),
        ("feats-srd:esKk5XrnlqRayDPG", 6, 2),
        ("feats-srd:UKYO5kiOnCY1hgCD", 6, 2),
        ("feats-srd:IJa7dQvH3HLCBUhC", 6, 2),
    ];
    for (provider, count, picks) in spell_routes {
        let provider = key(provider);
        let r = catalog.from_provider(&provider).next().unwrap();
        assert_eq!(r.candidates.len(), count, "{provider}");
        assert_eq!(r.decision.picks, picks);
        assert!(!labels(r).is_empty());
        for spell in &r.candidates {
            assert_eq!(spell.pack().as_str(), "spells-srd");
            let focused = ChoiceProjection::focused(&reader, Some(spell), false).unwrap();
            assert!(
                focused
                    .catalog
                    .from_provider(&provider)
                    .any(|route| route.candidates.contains(spell))
            );
        }
    }
    let makari = key("heritages:e6ykfotynKPzR2PT");
    assert_eq!(
        catalog.from_provider(&makari).next().unwrap().candidates,
        BTreeSet::from([
            key("spells-srd:qwZBXN6zBoB9BHXE"),
            key("spells-srd:RA7VKcen3p56rVyZ")
        ])
    );
    let gate = key("classfeatures:IDBB44egwiQ4qZNh");
    let air = key("classfeatures:X11Y3T1IzmtNqGMV");
    let route = catalog.from_provider(&gate).next().unwrap();
    assert_eq!(
        totals::destinations(catalog, &air, None, Some(route)).direct,
        first_air
    );
    assert_eq!(catalog.native[&key("ancestries:PgKmsA2aKdbLU6O0")], elf);
}

// Reconstruct the full declared domain independently of the index joins.
// The record audit verifies the source digests. Here the declarations are
// the provider inventory, not a list recovered from the rendered rows.
#[test]
#[ignore = "requires ATLAS_AUDIT_INDEX and ATLAS_PF2E_SOURCE"]
fn audit_declared_memberships() {
    use atlas_record::progression::decisions::{DECLARATIONS, FaithKind};
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let catalog = reader.build_catalog(None, None, true).unwrap();
    let source = Path::new(&std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let declarations: BTreeMap<String, Value> = serde_json::from_str(DECLARATIONS).unwrap();
    let mut local = BTreeMap::<String, BTreeSet<RecordKey>>::new();
    let mut ancestries = BTreeMap::new();
    // The Rune Magic curriculum is also elective, but only the answers of
    // the school's sin prompt belong to the Runelord specialization.
    let mut features = BTreeMap::new();
    visit(&source.join("class-features"), &mut |doc| {
        features.insert(
            key(&format!("classfeatures:{}", doc["_id"].as_str().unwrap())),
            doc,
        );
    });
    let mut collect = |pack: &str, doc: &Value, mode: &str| {
        local
            .entry(mode.into())
            .or_default()
            .insert(key(&format!("{pack}:{}", doc["_id"].as_str().unwrap())));
    };
    visit(&source.join("ancestries"), &mut |doc| {
        let k = key(&format!("ancestries:{}", doc["_id"].as_str().unwrap()));
        ancestries.insert(k, doc["system"].clone());
    });
    visit(
        &source.join("heritages"),
        &mut |doc| match doc["system"]["ancestry"]["slug"].as_str() {
            Some("surki") => collect("heritages", &doc, "surki"),
            Some("goblin") => collect("heritages", &doc, "goblin_heritage"),
            _ => {}
        },
    );
    visit(&source.join("feats"), &mut |doc| {
        let system = &doc["system"];
        let has = |name: &str| {
            system["traits"]["value"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|v| v == name))
        };
        let mut offer = |mode: &str| collect("feats-srd", &doc, mode);
        let level = system["level"]["value"].as_u64().unwrap();
        let category = system["category"].as_str().unwrap_or_default();
        if has("lineage") && has("nephilim") {
            offer("lineage");
        }
        // Derive the expected pools from the pin independently of the
        // prepared projections. Ordinary skill feats can fill either pick.
        let listed_skill = matches!(
            doc["_id"].as_str(),
            Some("IxgBnW2L8MpJBUG2" | "mbmjj0LKVuI4Zl81")
        );
        if category == "skill" || listed_skill {
            offer("skill");
        }
        if category == "general" || (category == "skill" && !has("archetype")) {
            offer("officer");
            if level == 1 {
                offer("general");
            }
            if (1..=7).contains(&level) {
                offer("advanced_general");
            }
        }
        if category == "ancestry" {
            for tag in ["goblin", "oread"] {
                if has(tag) {
                    offer(tag);
                }
            }
            if level == 1 && has("kashrishi") {
                offer("kashrishi");
            }
        }
        if category != "class" {
            return;
        }
        if has("dedication") {
            offer("dedication");
            if has("multiclass") {
                offer("multiclass");
            }
        }
        if level == 1 {
            for tag in ["evolution", "monk", "wizard"] {
                if has(tag) {
                    offer(tag);
                }
            }
            if has("wizard") && has("spellshape") {
                offer("spellshape");
            }
            if has("barbarian") && doc["_id"] != "EOmTf95t03y4IGdp" {
                offer("fury");
                offer("instinct_ability");
            }
        }
        if level <= 2 {
            if has("kineticist") {
                offer("kinetic");
            }
            if has("summoner") && !has("tandem") {
                offer("synergy");
            }
        }
        if has("impulse") && !has("composite") {
            for tag in ["earth", "air", "fire", "metal", "water", "wood"] {
                if has(tag) {
                    offer(&format!("{tag}_impulse"));
                }
            }
        }
    });
    let mut n = 0;
    for (provider, decl) in &declarations {
        let provider = key(provider);
        let declared: Vec<Decision> = serde_json::from_value(decl["routes"].clone()).unwrap();
        for decision in declared {
            n += 1;
            let prepared = catalog
                .from_provider(&provider)
                .find(|r| r.decision == decision)
                .unwrap_or_else(|| panic!("missing {provider} {decision:?}"));
            let mut expected: BTreeSet<_> = match decision.choice {
                Some(BuildChoice::Ancestry) => ancestries
                    .iter()
                    .filter(|(k, doc)| {
                        if !catalog.native.contains_key(k) {
                            return false;
                        }
                        let rarity = &doc["traits"]["rarity"];
                        let humanoid = doc["traits"]["value"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|tag| tag == "humanoid");
                        match decision.mode {
                            Terms::Adaptive => {
                                humanoid && rarity == "common" && doc["size"] == "med"
                            }
                            Terms::Remnants => {
                                humanoid && (rarity == "common" || rarity == "uncommon")
                            }
                            _ => true,
                        }
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
                Some(family) => catalog
                    .members
                    .iter()
                    .filter(|(k, m)| {
                        if !m.families.contains(&family) {
                            return false;
                        }
                        if decision.mode == Terms::Patron
                            && m.faith
                                .as_ref()
                                .is_some_and(|f| f.kind == FaithKind::Covenant)
                        {
                            return false;
                        }
                        if family == BuildChoice::Tactics {
                            return m
                                .tactic_tier
                                .is_some_and(|tier| tier <= decision.level.unwrap_or_default());
                        }
                        decision
                            .level
                            .is_none_or(|max| catalog.level(k).is_some_and(|n| n <= max))
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
                None => match decision.mode {
                    Terms::Literal => decl["targets"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(|k| key(k))
                        .collect(),
                    Terms::Armor => catalog
                        .members
                        .iter()
                        .filter(|(k, m)| m.armor_modification && catalog.level(k) == Some(1))
                        .map(|(k, _)| k.clone())
                        .collect(),
                    Terms::Specialization => {
                        let school = decision.via.as_ref().unwrap_or(&provider);
                        let mut answers = BTreeSet::new();
                        for &position in &decision.positions {
                            let rule = &features[school]["system"]["rules"][position];
                            assert_eq!(rule["key"], "ChoiceSet");
                            for option in rule["choices"].as_array().unwrap() {
                                let name = option["value"]
                                    .as_str()
                                    .unwrap()
                                    .strip_prefix("Compendium.pf2e.classfeatures.Item.")
                                    .unwrap();
                                let mut targets =
                                    features.iter().filter(|(_, doc)| doc["name"] == name);
                                let (k, _) = targets.next().unwrap();
                                assert!(targets.next().is_none());
                                assert!(answers.insert(k.clone()));
                            }
                        }
                        answers
                    }
                    Terms::Languages | Terms::Individual => BTreeSet::new(),
                    mode => local[serde_json::to_value(mode).unwrap().as_str().unwrap()].clone(),
                },
            };
            expected.remove(&provider);
            let differences = expected
                .symmetric_difference(&prepared.candidates)
                .take(8)
                .collect::<Vec<_>>();
            assert!(
                differences.is_empty(),
                "{provider} {decision:?} {} expected, {} prepared, {differences:?}",
                expected.len(),
                prepared.candidates.len()
            );
        }
    }
    assert_eq!(catalog.routes.len(), n);
    eprintln!(
        "{n} verified declarations on {} providers",
        declarations.len()
    );
}
