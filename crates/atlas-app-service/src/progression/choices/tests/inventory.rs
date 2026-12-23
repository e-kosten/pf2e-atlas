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
    let projection = ListProjection::new(&reader).unwrap();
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
        (cleric, &entire),
        (patron, &primary),
        (key("classfeatures:xYYhJtGhFSWNifcO"), &wizard),
        (key("classfeatures:k7M9jedvt31AJ5ZR"), &barbarian),
        (key("feats-srd:4T9HHOdTk3yVbeoO"), &barbarian),
        (key("feats-srd:qUZnrueC2a0zf95N"), &goblin),
    ] {
        let route = catalog.from_provider(&source).next().unwrap();
        assert_eq!(&route.candidates, expected, "{}", source);
        let reverse = |member: &RecordKey| {
            catalog
                .routes
                .iter()
                .any(|r| r.provider == source && r.candidates.contains(member))
        };
        assert!(expected.iter().all(reverse));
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
    let gate = key("classfeatures:IDBB44egwiQ4qZNh");
    let air = key("classfeatures:X11Y3T1IzmtNqGMV");
    let route = catalog.from_provider(&gate).next().unwrap();
    assert_eq!(
        totals::scoped(catalog, &air, None, Some(Terms::Standard), Some(route)).direct,
        first_air
    );
    assert_eq!(catalog.native[&key("ancestries:PgKmsA2aKdbLU6O0")], elf);
}
