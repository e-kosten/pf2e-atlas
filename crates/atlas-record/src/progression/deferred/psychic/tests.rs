use crate::progression::{
    DeferredGrantPreparation, RuleInputs,
    awards::{GrantPart, attach_receipts},
    grants::collect_prompts,
    tests::{record, visit},
};
use atlas_domain::{
    ActivationCondition, ContributionMember, DeferredGrantScope, Domain, GuardTest, ReceiptRole,
    RecordKey,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

const DREAM: &str = "classfeatures:8dAm3ULUqaK4N5a7";
const DEVELOPMENT: &str = "feats-srd:HkbP5zbN2meRiP7w";
const DEDICATION: &str = "feats-srd:OW3W2vMARiojda7e";
const SHIELD: &str = "spells-srd:TVKNbcgTee19PXZR";
const FIGMENT: &str = "spells-srd:0zU8CPejjQFnhZFI";
const WEAPON: &str = "spells-srd:sUr5KCpeE6AXfvPp";

type Inventory = BTreeMap<String, Value>;

#[test]
fn decoded_bindings_preserve_the_host_prior_prompt_and_member_role() {
    use atlas_domain::{Contributor, PriorPrompt, Receipt, ReceiptLane};
    let mind = RecordKey::parse(DREAM).unwrap();
    let input = Contributor {
        producer: mind.clone(),
        producer_field: "/system/rules/7/value/1/value".into(),
        scope: DeferredGrantScope::PsychicDedication,
        option: "flags.system.psychic.dedication.psiCantrips".into(),
        selector: Some(1),
        prior: Some(PriorPrompt {
            owner: mind,
            field: "/system/rules/8/choices".into(),
            flag: "dedicationCantrip".into(),
        }),
        member: Some(ContributionMember::Standard),
    };
    let mut receipt = Receipt {
        target: RecordKey::parse(SHIELD).unwrap(),
        field: "/system/rules/1/choices".into(),
        occurrence: None,
        lane: ReceiptLane::Outcome,
        role: ReceiptRole::Offer,
        contributor: Some(input),
        substitution: None,
        declaration: None,
    };
    let excludes = |provider: &str, value: &str| {
        ActivationCondition::Not(Box::new(ActivationCondition::Test(
            GuardTest::PriorSelection {
                providers: vec![provider.into()],
                flag: "dedicationCantrip".into(),
                value: value.into(),
            },
        )))
    };
    let guard = excludes(DREAM, "shield");
    let valid = |receipt: &Receipt, condition: Option<&ActivationCondition>| {
        super::valid_member(receipt.contributor.as_ref().unwrap(), receipt, condition)
    };
    assert!(valid(&receipt, Some(&guard)));
    assert!(!valid(&receipt, None));
    assert!(!valid(&receipt, Some(&excludes(DREAM, "figment"))));
    assert!(!valid(&receipt, Some(&excludes(DEVELOPMENT, "shield"))));
    for (field, value) in [
        ("/prior/owner", json!(DEVELOPMENT)),
        ("/prior/flag", json!("consciousMind")),
        ("/prior/field", json!("/system/rules/7/choices")),
        ("/producer", json!("classfeatures:rvpTsj9epRuNH3uB")),
        ("/producer_field", json!("/system/rules/7/value/3/value")),
        ("/producer_field", json!("/system/rules/7/value/1/label")),
        ("/selector", json!(8)),
        ("/member", json!("surface")),
    ] {
        let mut altered = serde_json::to_value(&receipt).unwrap();
        *altered["contributor"].pointer_mut(field).unwrap() = value;
        let changed = serde_json::from_value(altered).unwrap();
        assert!(!valid(&changed, Some(&guard)), "{field}");
    }
    receipt.target = RecordKey::parse(WEAPON).unwrap();
    let contribution = receipt.contributor.as_mut().unwrap();
    contribution.member = Some(ContributionMember::Surface);
    contribution.producer_field = "/system/rules/7/value/2/value".into();
    assert!(valid(&receipt, None));
    assert!(!valid(&receipt, Some(&guard)));
    receipt.target = RecordKey::parse("spells-srd:nUSi2B7RhIKjaiXQ").unwrap();
    assert!(!valid(&receipt, None));
}

fn inventory() -> Inventory {
    let root = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut all = Inventory::new();
    for (path, pack) in [
        ("feats/archetype/psychic", "feats-srd"),
        ("class-features", "classfeatures"),
        ("spells", "spells-srd"),
    ] {
        visit(&root.join(path), &mut |_, item| {
            let key = format!("{pack}:{}", item["_id"].as_str().unwrap());
            let include = match pack {
                "classfeatures" => item["system"]["traits"]["otherTags"]
                    .as_array()
                    .is_some_and(|tags| {
                        tags.contains(&json!("psychic-conscious-mind"))
                            && !tags.contains(&json!("class-archetype"))
                    }),
                "spells-srd" => item["system"]["traits"]["value"]
                    .as_array()
                    .is_some_and(|traits| traits.contains(&json!("cantrip"))),
                _ => matches!(key.as_str(), DEDICATION | DEVELOPMENT),
            };
            if include {
                assert!(all.insert(key, item).is_none());
            }
        });
    }
    all
}

fn awards(items: &Inventory, duplicate: Option<&str>) -> Vec<super::Award> {
    let mut prep = DeferredGrantPreparation::default();
    for (key, source) in items {
        let rec = record(key.split_once(':').unwrap().0, source.clone());
        let rules = RuleInputs::read(&rec);
        prep.observe(&rules);
        if duplicate == Some(key) {
            prep.observe(&rules);
        }
    }
    prep.finish(&BTreeMap::new())
        .remove(&RecordKey::parse(DEVELOPMENT).unwrap())
        .unwrap_or_default()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_development_consumes_the_selected_minds_two_standards_and_surface() {
    let items = inventory();
    let rows = awards(&items, None);
    for (mind, source) in items
        .iter()
        .filter(|(k, _)| k.starts_with("classfeatures:"))
    {
        let targets = rows
            .iter()
            .filter_map(|row| {
                let input = row.receipt.contributor.as_ref()?;
                (input.producer.to_string() == *mind).then_some(&row.receipt.target)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            targets.len(),
            3,
            "Review {} ({mind}) against its cantrip writer, prompt and targets {targets:?}",
            source["name"]
        );
    }
    assert_eq!(rows.len(), 18);
    let provider = record("feats-srd", items[DEVELOPMENT].clone());
    let mut parts = Vec::new();
    attach_receipts(&mut parts, vec![], &rows, &[]).unwrap();
    assert!(collect_prompts(&RuleInputs::read(&provider), &mut parts).is_empty());
    assert_eq!(parts.len(), 1);
    let decoded: GrantPart =
        serde_json::from_slice(&serde_json::to_vec(&parts[0]).unwrap()).unwrap();
    assert!(decoded.valid());
    let grant = &decoded.grant;
    assert!(grant.prompts.is_empty());
    let terms = &grant.choice.as_ref().unwrap().options;
    assert_eq!(terms.len(), 1);
    assert_eq!(terms[0].picks, 1);
    assert_eq!(terms[0].slots.len(), 1);
    assert_eq!(terms[0].slots[0].producer, Some(1));
    assert_eq!(terms[0].slots[0].domain, Domain::ContributedRecords);
    let contributions = grant.contributions();
    assert_eq!(contributions.len(), 6);
    for group in contributions {
        assert_eq!(group.members.len(), 3);
        for ((step, effect), body, receipt) in group.members {
            assert_eq!(effect, 0);
            assert_eq!(body.slot, Some(0));
            assert_eq!(body.option, Some(0));
            assert_eq!(body.condition, rows[step].condition);
            assert_eq!(receipt, &rows[step].receipt);
            assert_eq!(
                receipt.contributor.as_ref().unwrap().producer,
                group.input.producer
            );
        }
    }
    let mut groups = BTreeMap::new();
    for row in &rows {
        let input = row.receipt.contributor.as_ref().unwrap();
        assert_eq!(input.scope, DeferredGrantScope::PsychicDedication);
        assert_eq!(input.selector, Some(1));
        assert_eq!(row.receipt.field, "/system/rules/1/choices");
        assert_eq!(row.receipt.role, ReceiptRole::Offer);
        assert_eq!(row.timing.earliest_level, Some(6));
        let mind = input.producer.to_string();
        let prior = input.prior.as_ref().unwrap();
        assert_eq!(prior.owner, input.producer);
        assert_eq!(prior.flag, "dedicationCantrip");
        assert_eq!(
            items[&mind].pointer(&prior.field).unwrap(),
            &json!(super::POOL)
        );
        let member = items[&mind]
            .pointer(&input.producer_field)
            .unwrap()
            .as_str()
            .unwrap();
        let excluded = match input.member.unwrap() {
            ContributionMember::Standard => {
                assert_eq!(
                    row.condition,
                    Some(ActivationCondition::Not(Box::new(
                        ActivationCondition::Test(GuardTest::PriorSelection {
                            providers: vec![mind.clone()],
                            flag: prior.flag.clone(),
                            value: member.into(),
                        })
                    )))
                );
                Some(member)
            }
            ContributionMember::Surface => {
                assert!(row.condition.is_none());
                None
            }
        };
        groups
            .entry(mind)
            .or_insert_with(Vec::new)
            .push((row.receipt.target.to_string(), excluded));
    }
    assert_eq!(groups.len(), 6);
    for (owner, group) in &groups {
        assert_eq!(group.len(), 3, "{owner}");
        assert_eq!(group.iter().filter(|(_, guard)| guard.is_none()).count(), 1);
    }
    let mut eye = groups["classfeatures:rvpTsj9epRuNH3uB"].clone();
    eye.sort();
    assert_eq!(
        eye,
        vec![
            ("spells-srd:cNnHV97gPqxJ3Rrr".to_string(), None),
            (
                "spells-srd:gpzpAAAJ1Lza2JVl".to_string(),
                Some("detect-magic")
            ),
            ("spells-srd:izcxFQFwf3woCnFs".to_string(), Some("guidance")),
        ]
    );
    for (prior, mut expected) in [
        ("shield", vec![FIGMENT, WEAPON]),
        ("figment", vec![SHIELD, WEAPON]),
    ] {
        let mut available = groups[DREAM]
            .iter()
            .filter_map(|(key, guard)| (*guard != Some(prior)).then_some(key.as_str()))
            .collect::<Vec<_>>();
        available.sort();
        expected.sort();
        assert_eq!(available, expected);
    }
    assert!(
        !rows
            .iter()
            .any(|row| row.receipt.target.to_string() == "spells-srd:nUSi2B7RhIKjaiXQ")
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_development_withholds_only_the_unsupported_input() {
    let mut items = inventory();
    items.retain(|key, _| {
        matches!(
            key.as_str(),
            DEVELOPMENT | DEDICATION | DREAM | SHIELD | FIGMENT | WEAPON
        )
    });
    assert_eq!(awards(&items, None).len(), 3);
    for owner in [DREAM, DEDICATION, DEVELOPMENT] {
        assert!(awards(&items, Some(owner)).is_empty(), "{owner}");
    }
    let mut shifted = items.clone();
    for owner in [DREAM, DEDICATION, DEVELOPMENT] {
        shifted.get_mut(owner).unwrap()["system"]["rules"]
            .as_array_mut()
            .unwrap()
            .insert(
                0,
                json!({"key":"ActiveEffectLike","path":"unrelated","mode":"invalid"}),
            );
    }
    let moved = awards(&shifted, None);
    assert_eq!(moved.len(), 3);
    for row in moved {
        assert_eq!(row.receipt.field, "/system/rules/2/choices");
        let input = row.receipt.contributor.unwrap();
        assert_eq!(input.selector, Some(2));
        assert_eq!(input.prior.unwrap().field, "/system/rules/9/choices");
        assert!(input.producer_field.starts_with("/system/rules/8/value/"));
    }
    let mut conflict = items.clone();
    conflict.get_mut(DREAM).unwrap()["system"]["rules"].as_array_mut().unwrap()
        .push(json!({"key":"ActiveEffectLike","path":"flags.system.psychic.dedication","mode":"invalid"}));
    assert!(awards(&conflict, None).is_empty());
    for (owner, path, replacement) in [
        (DEVELOPMENT, "/system/rules/1/rollOption", json!("other")),
        (DEVELOPMENT, "/system/rules/2/value", json!("amped")),
        (
            DEVELOPMENT,
            "/system/description/value",
            json!("Old wording"),
        ),
        (
            DEDICATION,
            "/system/rules/1/choices/filter/1/not",
            json!("item:tag:other"),
        ),
        (DEDICATION, "/system/rules/2/uuid", json!("other")),
        (
            DREAM,
            "/system/traits/otherTags",
            json!(["psychic-conscious-mind", "class-archetype"]),
        ),
        (
            DREAM,
            "/system/rules/7/value/2/predicate/0",
            json!("feat:other"),
        ),
        (
            DREAM,
            "/system/rules/7/value/1/predicate/0/not",
            json!("selected-psi-cantrip:figment"),
        ),
        (DREAM, "/system/rules/7/value/2/value", json!("astral-rain")),
        (DREAM, "/system/rules/8/flag", json!("differentCantrip")),
    ] {
        let mut changed = items.clone();
        *changed.get_mut(owner).unwrap().pointer_mut(path).unwrap() = replacement;
        assert!(awards(&changed, None).is_empty(), "{owner} {path}");
    }
    assert_eq!(awards(&items, Some(WEAPON)).len(), 2);
    for (field, value) in [
        ("slug", json!("astral-rain")),
        ("traits", json!({"value":["psychic"]})),
        ("level", json!({"value":2})),
    ] {
        let mut changed = items.clone();
        changed.get_mut(WEAPON).unwrap()["system"][field] = value;
        assert_eq!(awards(&changed, None).len(), 2, "{field}");
    }
    let mut collision = items[WEAPON].clone();
    collision["_id"] = json!("OtherWeapon00001");
    items.insert("spells-srd:OtherWeapon00001".into(), collision);
    assert_eq!(awards(&items, None).len(), 2);
    items.remove(WEAPON);
    assert_eq!(awards(&items, None).len(), 2);
}
