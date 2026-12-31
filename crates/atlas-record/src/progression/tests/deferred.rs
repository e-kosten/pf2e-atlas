use super::*;
use atlas_domain::DeferredGrantScope;

fn feature(id: &str, name: &str, level: u8, tag: &str, rules: Value) -> SourceBackedRecord {
    record(
        "classfeatures",
        json!({"_id":id,"name":name,"type":"feat","system":{
            "level":{"value":level},"category":"classfeature","rules":rules,
            "traits":{"value":["alchemist"],"otherTags":[tag]}
        }}),
    )
}

#[test]
fn advanced_vials_resolves_each_earlier_field_and_withholds_ambiguous_or_inactive_bindings() {
    let consumer = feature(
        "X9oHc6wtyJB7gFzK",
        "Advanced Vials",
        11,
        "",
        json!([{"key":"GrantItem","uuid":"{actor|flags.system.alchemist.advancedVials}"}]),
    );
    let supply = |name: &str| {
        json!({"key":"ActiveEffectLike","mode":"override","path":"flags.system.alchemist",
            "value":{"advancedVials":format!("Compendium.pf2e.classfeatures.Item.Advanced Vials ({name})")}
        })
    };
    let bomber = feature(
        "7JbiaZ8bxODM5mzS",
        "Bomber",
        1,
        "alchemist-research-field",
        json!([supply("Bomber")]),
    );
    let target = feature(
        "5FnyPYPaRbJthT3I",
        "Advanced Vials (Bomber)",
        11,
        "",
        json!([]),
    );
    let other = feature(
        "FieldProvider002",
        "Toxicologist",
        1,
        "alchemist-research-field",
        json!([supply("Toxicologist")]),
    );
    let other_target = feature(
        "FieldAdvVials002",
        "Advanced Vials (Toxicologist)",
        11,
        "",
        json!([]),
    );
    let read = |records: &[&SourceBackedRecord]| {
        let mut prep = DeferredGrantPreparation::default();
        prep.observe(&crate::progression::RuleInputs::read(&consumer));
        for item in records {
            prep.observe(&crate::progression::RuleInputs::read(item));
        }
        prep.finish(&[(consumer.key().clone(), Some(11))].into())
            .remove(consumer.key())
            .unwrap_or_default()
    };
    let rows = read(&[&target, &other, &bomber, &other_target]);
    assert_eq!(rows, read(&[&other_target, &bomber, &other, &target]));
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| {
        &row.receipt.target == other_target.key()
            && &row.receipt.contributor.as_ref().unwrap().producer == other.key()
    }));
    let grant = rows
        .iter()
        .find(|r| &r.receipt.contributor.as_ref().unwrap().producer == bomber.key())
        .unwrap();
    assert_eq!(&grant.receipt.target, target.key());
    assert_eq!(grant.receipt.field, "/system/rules/0/uuid");
    assert_eq!(
        grant.receipt.contributor.as_ref().unwrap().producer_field,
        "/system/rules/0/value/advancedVials"
    );
    assert_eq!(
        grant.receipt.contributor.as_ref().unwrap().scope,
        DeferredGrantScope::ResearchField
    );
    assert_eq!(grant.timing.earliest_level, Some(11));
    let mut ordered = DeferredGrantPreparation::default();
    for item in [&consumer, &target, &bomber] {
        ordered.observe(&crate::progression::RuleInputs::read(item));
    }
    let dates =
        |a, b| ordered.finish(&[(consumer.key().clone(), a), (bomber.key().clone(), b)].into());
    assert_eq!(
        dates(Some(12), Some(10))[consumer.key()][0]
            .timing
            .earliest_level,
        Some(12)
    );
    assert!(dates(Some(10), Some(12)).is_empty());
    assert!(dates(Some(10), Some(10)).is_empty());
    assert!(dates(Some(12), None).is_empty());
    assert!(dates(None, Some(1)).is_empty());
    assert!(ordered.finish(&Default::default()).is_empty());
    let duplicate = feature(
        "VialNameClash001",
        "Advanced Vials (Bomber)",
        11,
        "",
        json!([]),
    );
    assert_eq!(
        read(&[&bomber, &target, &duplicate, &other, &other_target]),
        read(&[&other, &other_target])
    );
    for (path, survives) in [
        ("flags.system.alchemist.advancedVials", false),
        ("flags.system.alchemist.advancedVials.target", false),
        ("flags.system.alchemist", false),
        ("flags.system", false),
        ("flags.system.alchemist.fieldDiscovery", true),
        ("flags.system.alchemist.advancedVialsExtra", true),
    ] {
        let bad = json!({"key":"ActiveEffectLike","mode":"invalid","path":path,"value":1});
        let contested = feature(
            "7JbiaZ8bxODM5mzS",
            "Bomber",
            1,
            "alchemist-research-field",
            json!([supply("Bomber"), bad]),
        );
        let rules = crate::progression::RuleInputs::read(&contested);
        assert!(rules.slots[1].is_none());
        assert_eq!(
            read(&[&target, &contested]).len(),
            usize::from(survives),
            "{path}"
        );
    }
    let mut gated = supply("Bomber");
    gated["predicate"] = json!(["feature:other"]);
    for (level, rules) in [
        (1, json!([gated])),
        (1, json!([supply("Bomber"), supply("Bomber")])),
        (12, json!([supply("Bomber")])),
    ] {
        let bad = feature(
            "7JbiaZ8bxODM5mzS",
            "Bomber",
            level,
            "alchemist-research-field",
            rules,
        );
        assert!(read(&[&target, &bad]).is_empty());
    }
    assert!(read(&[&bomber]).is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_deferred_grants_keep_way_doctrine_and_implement_evidence() {
    use crate::source_content::ContentReferenceTarget;
    use crate::source_record::SourceReferenceIndex;
    use sha2::{Digest, Sha256};
    use std::path::Path;
    fn inventory(
        path: &Path,
        pack: &str,
        prep: &mut DeferredGrantPreparation,
        resolver: &mut SourceReferenceIndex,
    ) {
        if path.is_dir() {
            for child in std::fs::read_dir(path).unwrap() {
                inventory(&child.unwrap().path(), pack, prep, resolver)
            }
        } else if path.extension().is_some_and(|ext| ext == "json") {
            let value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            if matches!(value["type"].as_str(), Some("feat" | "action")) {
                let source = record(pack, value);
                resolver.insert_source(source.key(), source.source());
                prep.observe(&crate::progression::RuleInputs::read(&source));
            }
        }
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut prep = DeferredGrantPreparation::default();
    let mut resolver = SourceReferenceIndex::default();
    for (dir, pack) in [
        ("class-features", "classfeatures"),
        ("actions", "actionspf2e"),
        (
            "feats/archetype/gunslinger/practiced-reloads.json",
            "feats-srd",
        ),
        (
            "feats/archetype/gunslinger/slingers-readiness.json",
            "feats-srd",
        ),
        (
            "feats/archetype/thaumaturge/implement-initiate.json",
            "feats-srd",
        ),
        (
            "feats/class/thaumaturge/level-18/intense-implement.json",
            "feats-srd",
        ),
    ] {
        inventory(&root.join(dir), pack, &mut prep, &mut resolver)
    }
    let mut classes = class_sources::ClassPreparation::default();
    for entry in std::fs::read_dir(root.join("classes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let bytes = std::fs::read(path).unwrap();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        let links = value["system"]["items"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(id, slot)| {
                let uuid = slot["uuid"].as_str()?;
                let ContentReferenceTarget::Record { key } =
                    resolver.resolve_global_reference(uuid)?.target
                else {
                    return None;
                };
                Some(ProficiencyLink {
                    field: format!("/system/items/{id}/uuid"),
                    target: Some(key),
                    authored: uuid.into(),
                    occurrence: None,
                })
            })
            .collect::<Vec<_>>();
        classes.observe_slots(
            &record("classes", value),
            &format!("{:x}", Sha256::digest(bytes)),
            &links,
        );
    }
    let slots = classes.opportunities();
    let rows = prep.finish(&slots);
    assert_eq!(rows.len(), 18);
    assert_eq!(rows.values().map(Vec::len).sum::<usize>(), 101);
    assert_eq!(rows, prep.finish(&slots));
    let grants = |provider: &str| rows.get(&RecordKey::parse(provider).unwrap()).unwrap();
    for (provider, level, pick) in [
        ("classfeatures:Obm4ItMIIr0whYeO", 7, true),
        ("classfeatures:ZEUxZ4Ta1kDPHiq5", 11, false),
        ("classfeatures:QEtgbY8N2V4wTbsI", 17, true),
        ("feats-srd:yRRM1dsY6jakEMaC", 18, false),
    ] {
        let rows = grants(provider);
        assert_eq!(rows.len(), 11, "{provider}");
        let mut parts = vec![];
        crate::progression::awards::attach_receipts(&mut parts, vec![], rows, &[]).unwrap();
        assert_eq!(parts.len(), 1);
        let part = &parts[0];
        assert!(part.valid());
        assert_eq!(
            part.grant.choice.as_ref().map(|c| c.options[0].picks),
            pick.then_some(1),
            "{provider}"
        );
        assert!(rows.iter().all(|r| r.timing.earliest_level == Some(level)));
    }
    let vials = grants("classfeatures:X9oHc6wtyJB7gFzK");
    assert_eq!(vials.len(), 4);
    assert!(vials.iter().all(|r| r.timing.earliest_level == Some(11)
        && r.receipt.contributor.as_ref().unwrap().scope == DeferredGrantScope::ResearchField));
    assert_eq!(
        vials
            .iter()
            .map(|r| &r.receipt.target)
            .collect::<BTreeSet<_>>()
            .len(),
        4
    );
    for (id, count) in [
        ("classfeatures:Qejo7FUWQtPTpgWH", 2),
        ("classfeatures:urBGOPrUwBmkixAo", 2),
        ("feats-srd:JxSxCTJOOayIdO4B", 5),
        ("classfeatures:3JLW5vPshsJf3nCY", 6),
        ("classfeatures:yc9RuXXxmZ9YidH6", 6),
        ("feats-srd:mrM07U3MyElcLEx4", 11),
    ] {
        assert_eq!(grants(id).len(), count, "{id}")
    }
    assert!(grants("classfeatures:Obm4ItMIIr0whYeO").iter().all(|r| {
        r.receipt.contributor.as_ref().unwrap().selector == Some(1)
            && r.receipt.contributor.as_ref().unwrap().scope
                == DeferredGrantScope::ThaumaturgeImplement
    }));
    assert!(grants("classfeatures:QEtgbY8N2V4wTbsI").iter().all(|r| {
        r.receipt.contributor.as_ref().unwrap().selector == Some(0)
            && r.receipt.contributor.as_ref().unwrap().scope == DeferredGrantScope::AdeptBenefit
    }));
    // Pinned implement, benefit and exclusion from the source records.
    // Reading the prior slug from Second Adept itself would hide swapped exclusions.
    let implements = [
        ("PoclGJ7BCEyIuqJe", "l3X6D8uMlt2y6vGS", "amulet"),
        ("DK1LCE5pd0YCY11c", "4xDghsFgGldaNj9Y", "bell"),
        ("X1xuYSTJ7ojsoLxY", "ZOlDwzTQ9PDJsJSR", "censer"),
        ("1vgFGSnn0DIBmK7j", "T6p6lZnGupq3CX6A", "chalice"),
        ("AltwHU7hCqTwpn48", "QK5ojonup9AQBg4O", "lantern"),
        ("N6KvTbaRsphc0Ymb", "AEibGHmDzLiqGR0F", "mirror"),
        ("DhdLzrcMvB93Rjmt", "EkNT2EhbClDQJUAG", "regalia"),
        ("84GDSAXaMKMTg2IT", "mzKV3lHPni85EMFM", "shield"),
        ("MyN1cQgE0HsLF20e", "gR8ODlO6au0laXo4", "tome"),
        ("pDxdE8S8QJV2PGiB", "pax1pnWW5XFYO0Eg", "wand"),
        ("YiDkrwaxiF7Gao7y", "XcuyDpn8L4HltRjW", "weapon"),
    ]
    .map(|(producer, target, slug)| {
        let key = |id: &str| RecordKey::parse(&format!("classfeatures:{id}")).unwrap();
        (key(producer), key(target), format!("adept-benefit-{slug}"))
    });
    let adept = grants("classfeatures:Obm4ItMIIr0whYeO");
    let second = grants("classfeatures:ZEUxZ4Ta1kDPHiq5");
    for (producer, target, slug) in &implements {
        assert!(
            adept.iter().any(|row| {
                &row.receipt.contributor.as_ref().unwrap().producer == producer
                    && &row.receipt.target == target
            }),
            "{slug}"
        );
    }

    // Exhaust both acquisition orders and either level-seven upgrade.
    let mut cases = 0;
    for first in &implements {
        for next in implements.iter().filter(|next| next.0 != first.0) {
            for (upgraded, remaining) in [(&first.2, &next.1), (&next.2, &first.1)] {
                let available = second
                    .iter()
                    .filter(|row| {
                        use atlas_domain::{ActivationCondition as C, GrantOption};
                        let Some(C::Not(inner)) = &row.condition else {
                            panic!("missing exclusion for {}", row.receipt.target)
                        };
                        let C::Test(GuardTest::Option {
                            family: GrantOption::Feature,
                            value,
                            ..
                        }) = inner.as_ref()
                        else {
                            panic!("incorrect exclusion for {}", row.receipt.target)
                        };
                        let producer = &row.receipt.contributor.as_ref().unwrap().producer;
                        (producer == &first.0 || producer == &next.0) && value != upgraded
                    })
                    .map(|row| &row.receipt.target)
                    .collect::<Vec<_>>();
                assert_eq!(
                    available,
                    [remaining],
                    "acquired {}, {} then upgraded {}",
                    first.2,
                    next.2,
                    upgraded
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 220);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_second_adept_matches_the_effective_feature_slug() {
    let second = record("classfeatures", fixture("class-features/second-adept"));
    let shield = record("classfeatures", fixture("class-features/shield"));
    let slots = std::collections::BTreeMap::from([(second.key().clone(), Some(11))]);
    let count = |slug: &str| {
        let mut target = fixture("class-features/thaumaturge/adept-benefit-shield");
        target["system"]["slug"] = json!(slug);
        let target = record("classfeatures", target);
        let mut prep = DeferredGrantPreparation::default();
        for item in [&second, &shield, &target] {
            prep.observe(&RuleInputs::read(item));
        }
        prep.finish(&slots).get(second.key()).map_or(0, Vec::len)
    };
    assert_eq!(count("adept-benefit-shield"), 1);
    assert_eq!(count("a-different-feature"), 0);

    let mut bypass = fixture("class-features/second-adept");
    bypass["system"]["rules"][1]["uuid"] = json!("{actor|flags.system.thaumaturge.adeptChoices}");
    let mut raw = DeferredGrantPreparation::default();
    for item in [
        &record("classfeatures", bypass),
        &shield,
        &record(
            "classfeatures",
            fixture("class-features/thaumaturge/adept-benefit-shield"),
        ),
    ] {
        raw.observe(&RuleInputs::read(item));
    }
    assert!(raw.finish(&slots).is_empty());

    // Missing slug evidence cannot turn an unscheduled feature into a feat.
    let mut invalid = fixture("class-features/second-adept");
    invalid["system"]["slug"] = json!("");
    let mut prep = DeferredGrantPreparation::default();
    for item in [
        record("classfeatures", invalid),
        shield,
        record(
            "classfeatures",
            fixture("class-features/thaumaturge/adept-benefit-shield"),
        ),
    ] {
        prep.observe(&RuleInputs::read(&item));
    }
    assert!(prep.finish(&Default::default()).is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_paragon_uses_the_adept_implement() {
    let paragon = record("classfeatures", fixture("class-features/implement-paragon"));
    let bell = record(
        "classfeatures",
        fixture("class-features/thaumaturge/paragon-benefit-bell"),
    );
    let shield = record(
        "classfeatures",
        fixture("class-features/thaumaturge/paragon-benefit-shield"),
    );
    let slots = std::collections::BTreeMap::from([(paragon.key().clone(), Some(17))]);
    for (name, expected) in [("Shield", vec![shield.key()]), ("Bell", vec![])] {
        let mut adept = fixture("class-features/thaumaturge/adept-benefit-shield");
        adept["system"]["rules"][0]["value"]["value"] = json!(format!(
            "Compendium.pf2e.classfeatures.Item.Paragon Benefit ({name})"
        ));
        let writer = record("classfeatures", adept);
        let mut prep = DeferredGrantPreparation::default();
        for item in [&paragon, &bell, &shield, &writer] {
            prep.observe(&RuleInputs::read(item));
        }
        assert_eq!(
            prep.finish(&slots)
                .get(paragon.key())
                .into_iter()
                .flatten()
                .map(|row| &row.receipt.target)
                .collect::<Vec<_>>(),
            expected,
            "{name}"
        );
    }
}
