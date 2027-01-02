use crate::progression::{
    DeferredGrantPreparation, RuleInputs,
    awards::{GrantPart, attach_receipts},
    grants::collect_prompts,
    tests::{record, visit},
};
use atlas_domain::{
    ActivationCondition, ContributionMember, DeferredGrantScope, Domain, GuardTest, OutcomeTrigger,
    PsiCantripRole, ReceiptLane, ReceiptRole, RecordKey, SpellBenefit,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

const DREAM: &str = "classfeatures:8dAm3ULUqaK4N5a7";
const DEVELOPMENT: &str = "feats-srd:HkbP5zbN2meRiP7w";
const DEDICATION: &str = "feats-srd:OW3W2vMARiojda7e";
const SHIELD: &str = "spells-srd:TVKNbcgTee19PXZR";
const FIGMENT: &str = "spells-srd:0zU8CPejjQFnhZFI";
const WEAPON: &str = "spells-srd:sUr5KCpeE6AXfvPp";
const CONSCIOUS: &str = "classfeatures:0fv6NVMZZ0peGL9e";
const PARALLEL: &str = "feats-srd:KgD26HpSrKyciB8f";
const RAIN: &str = "spells-srd:nUSi2B7RhIKjaiXQ";
const CAGE: &str = "spells-srd:wykbu2KW9tMBRySr";
const WHISPER: &str = "classfeatures:rdWWlqvxXgfWDaSO";
const SENDING: &str = "spells-srd:R9xqCBblkS5KE4y7";

type Inventory = BTreeMap<String, Value>;

#[test]
fn printed_roles_follow_their_own_headings_and_exclude_illustrations() {
    let spell = |name| format!("@UUID[Compendium.pf2e.spells-srd.Item.{name}]");
    let ranks = [
        "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th",
    ];
    let entries = ranks
        .map(|rank| format!("<li>{rank}: {}</li>", spell(rank)))
        .join("");
    let text = format!(
        "<p><strong>Granted Spells</strong></p><ul>{entries}</ul><hr>
         <p><strong>Standard Psi Cantrips</strong></p><p>{}</p>
         <p>For example, use {}.</p><p>{}</p>
         <p><strong>Unique Psi Cantrips</strong></p>
         <p>surface: {}</p><p>deeper: {}</p><p>deepest: {}</p>",
        spell("A"),
        spell("Outside"),
        spell("B"),
        spell("C"),
        spell("D"),
        spell("E")
    );
    let parse = |text: &str| super::proof::printed_roster(&scraper::Html::parse_fragment(text));
    let printed = parse(&text).unwrap();
    assert_eq!(printed.repertoire, ranks);
    assert_eq!(printed.standard, ["A", "B"]);
    assert_eq!(
        [printed.surface, printed.deeper, printed.deepest],
        ["C", "D", "E"]
    );
    for malformed in [
        text.replace("2nd:", "1st:"),
        text.replace("deeper:", "surface:"),
        text.replace("Item.B]", "Item.A]"),
        text.replace("Standard Psi Cantrips", "Other Spells"),
    ] {
        assert!(parse(&malformed).is_none());
    }
}

#[test]
fn decoded_bindings_preserve_the_host_prior_prompt_and_member_role() {
    use atlas_domain::{Contributor, PriorPrompt, Receipt};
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
        spell: Some(SpellBenefit::PsiCantrip {
            role: PsiCantripRole::Standard,
        }),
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
    let evidence = |target, role, slug: &str| {
        crate::progression::awards::spells::SpellProof::contributed(
            &RecordKey::parse(DREAM).unwrap(),
            &RecordKey::parse(target).unwrap(),
            SpellBenefit::PsiCantrip { role },
            slug.into(),
        )
    };
    let standard = evidence(SHIELD, PsiCantripRole::Standard, "shield");
    let surface = evidence(WEAPON, PsiCantripRole::Surface, "imaginary-weapon");
    let valid = |proof, receipt: &Receipt, condition: Option<&ActivationCondition>| {
        super::valid_member(
            proof,
            receipt.contributor.as_ref().unwrap(),
            receipt,
            condition,
        )
    };
    assert!(valid(&standard, &receipt, Some(&guard)));
    assert!(!valid(&standard, &receipt, None));
    assert!(!valid(
        &standard,
        &receipt,
        Some(&excludes(DREAM, "figment"))
    ));
    assert!(!valid(
        &standard,
        &receipt,
        Some(&excludes(DEVELOPMENT, "shield"))
    ));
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
        assert!(!valid(&standard, &changed, Some(&guard)), "{field}");
    }
    receipt.target = RecordKey::parse(WEAPON).unwrap();
    let contribution = receipt.contributor.as_mut().unwrap();
    contribution.member = Some(ContributionMember::Surface);
    contribution.producer_field = "/system/rules/7/value/2/value".into();
    assert!(!valid(&surface, &receipt, None));
    receipt.spell = Some(SpellBenefit::PsiCantrip {
        role: PsiCantripRole::Surface,
    });
    assert!(!valid(&standard, &receipt, None));
    assert!(valid(&surface, &receipt, None));
    assert!(!valid(&surface, &receipt, Some(&guard)));
    receipt.target = RecordKey::parse("spells-srd:nUSi2B7RhIKjaiXQ").unwrap();
    assert!(!valid(&surface, &receipt, None));
}

fn inventory() -> Inventory {
    let root = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut all = Inventory::new();
    for (path, pack) in [
        ("feats/archetype/psychic", "feats-srd"),
        ("feats/class/psychic/level-6", "feats-srd"),
        ("class-features", "classfeatures"),
        ("spells", "spells-srd"),
    ] {
        visit(&root.join(path), &mut |_, item| {
            let key = format!("{pack}:{}", item["_id"].as_str().unwrap());
            let include = match pack {
                "classfeatures" => {
                    key == CONSCIOUS
                        || item["system"]["traits"]["otherTags"]
                            .as_array()
                            .is_some_and(|tags| {
                                tags.contains(&json!("psychic-conscious-mind"))
                                    && !tags.contains(&json!("class-archetype"))
                            })
                }
                "spells-srd" => true,
                _ => matches!(key.as_str(), DEDICATION | DEVELOPMENT | PARALLEL),
            };
            if include {
                assert!(all.insert(key, item).is_none());
            }
        });
    }
    all
}

fn prepare(items: &Inventory, duplicate: Option<&str>) -> DeferredGrantPreparation {
    let mut prep = DeferredGrantPreparation::default();
    for (key, source) in items {
        let rec = record(key.split_once(':').unwrap().0, source.clone());
        let rules = RuleInputs::read(&rec);
        prep.observe(&rules);
        if duplicate == Some(key) {
            prep.observe(&rules);
        }
    }
    prep
}

fn awards(items: &Inventory, duplicate: Option<&str>) -> Vec<super::Award> {
    prepare(items, duplicate)
        .finish(&BTreeMap::new())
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
        .filter(|(k, _)| k.starts_with("classfeatures:") && *k != CONSCIOUS)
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
            .any(|row| row.receipt.target.to_string() == RAIN)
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
    let remaining_targets = |items: &Inventory, duplicate| {
        let mut keys = awards(items, duplicate)
            .into_iter()
            .map(|row| row.receipt.target.to_string())
            .collect::<Vec<_>>();
        keys.sort();
        keys
    };
    assert_eq!(remaining_targets(&items, Some(WEAPON)), [FIGMENT, SHIELD]);
    for (field, value) in [
        ("slug", json!("astral-rain")),
        ("traits", json!({"value":["psychic"]})),
        ("level", json!({"value":2})),
    ] {
        let mut changed = items.clone();
        changed.get_mut(WEAPON).unwrap()["system"][field] = value;
        assert_eq!(
            remaining_targets(&changed, None),
            [FIGMENT, SHIELD],
            "{field}"
        );
    }
    let mut collision = items[WEAPON].clone();
    collision["_id"] = json!("OtherWeapon00001");
    items.insert("spells-srd:OtherWeapon00001".into(), collision);
    assert_eq!(remaining_targets(&items, None), [FIGMENT, SHIELD]);
    items.remove(WEAPON);
    assert_eq!(remaining_targets(&items, None), [FIGMENT, SHIELD]);
}

fn class_slot() -> BTreeMap<RecordKey, Option<u8>> {
    use crate::progression::{ProficiencyLink, class_sources::ClassPreparation};
    use sha2::{Digest, Sha256};
    let root = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    let bytes = std::fs::read(root.join("packs/pf2e/classes/psychic.json")).unwrap();
    let source: Value = serde_json::from_slice(&bytes).unwrap();
    let uuid = "Compendium.pf2e.classfeatures.Item.Conscious Mind";
    let links = source["system"]["items"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, item)| item["uuid"] == uuid)
        .map(|(key, _)| ProficiencyLink {
            field: format!("/system/items/{key}/uuid"),
            target: Some(RecordKey::parse(CONSCIOUS).unwrap()),
            authored: uuid.into(),
            occurrence: None,
        })
        .collect::<Vec<_>>();
    let mut classes = ClassPreparation::default();
    classes.observe_slots(
        &record("classes", source),
        &format!("{:x}", Sha256::digest(bytes)),
        &links,
    );
    classes.opportunities()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_class_awards_follow_conscious_mind_only() {
    use PsiCantripRole::*;
    let mut items = inventory();
    items.retain(|key, _| !key.starts_with("feats-srd:"));
    let prepared = prepare(&items, None);
    assert!(prepared.finish(&BTreeMap::new()).is_empty());
    let all = prepared.finish(&class_slot());
    assert_eq!(all.len(), 6);
    for (mind, rows) in &all {
        assert_eq!(rows.len(), 14, "{mind}");
        let mut parts = Vec::new();
        attach_receipts(&mut parts, vec![], rows, &[]).unwrap();
        assert_eq!(parts.len(), 14);
        for part in &parts {
            let mut decoded: GrantPart =
                serde_json::from_slice(&serde_json::to_vec(part).unwrap()).unwrap();
            assert!(decoded.valid());
            assert!(decoded.grant.choice.is_none());
            let atlas_domain::Effect::Receive(receipt) = &mut decoded.grant.steps[0].effects[0]
            else {
                panic!("expected a spell receipt")
            };
            if receipt.spell == Some(SpellBenefit::PsiCantrip { role: Standard }) {
                receipt.spell = Some(SpellBenefit::PsiCantrip { role: Surface });
                assert!(
                    !decoded.valid(),
                    "a different first-level role must not survive decoding"
                );
            }
        }
        let mut roles = Vec::new();
        let mut ranks = Vec::new();
        for row in rows {
            let receipt = &row.receipt;
            assert_eq!(receipt.role, ReceiptRole::Automatic);
            assert_eq!(receipt.lane, ReceiptLane::Fixed);
            assert_eq!(receipt.field, "/system/description/value");
            assert!(receipt.contributor.is_none());
            assert!(matches!(&row.condition,
                Some(ActivationCondition::Test(GuardTest::Option {
                    family: atlas_domain::GrantOption::Class, value, ..
                })) if value == "psychic"));
            let level = row.timing.earliest_level.unwrap();
            assert_eq!(
                row.timing.trigger,
                if level == 1 {
                    OutcomeTrigger::Acquisition
                } else {
                    OutcomeTrigger::Level
                }
            );
            match receipt.spell.clone().unwrap() {
                SpellBenefit::PsiCantrip { role } => roles.push((role, level)),
                SpellBenefit::Repertoire { rank } => ranks.push((rank, level)),
                other => panic!("Unexpected benefit {other:?}"),
            }
        }
        assert_eq!(
            ranks,
            (1..=9).map(|rank| (rank, 2 * rank - 1)).collect::<Vec<_>>()
        );
        assert_eq!(roles.len(), 5);
        for expected in [(Standard, 1), (Surface, 1), (Deeper, 6), (Deepest, 10)] {
            let count = if expected.0 == Standard { 2 } else { 1 };
            assert_eq!(
                roles.iter().filter(|role| **role == expected).count(),
                count
            );
        }
    }
    let benefit = |mind, spell: &str| {
        all[&RecordKey::parse(mind).unwrap()]
            .iter()
            .find(|r| r.receipt.target.to_string() == spell)
            .unwrap()
            .receipt
            .spell
            .clone()
            .unwrap()
    };
    for (spell, role) in [
        (FIGMENT, Standard),
        (SHIELD, Standard),
        (WEAPON, Surface),
        (RAIN, Deeper),
        (CAGE, Deepest),
    ] {
        assert_eq!(benefit(DREAM, spell), SpellBenefit::PsiCantrip { role });
    }
    assert_eq!(items[SENDING]["system"]["level"]["value"], 5);
    assert_eq!(
        benefit(WHISPER, SENDING),
        SpellBenefit::Repertoire { rank: 6 }
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_first_and_parallel_prompts_have_their_own_domains() {
    let items = inventory();
    let all = prepare(&items, None).finish(&BTreeMap::new());
    assert_eq!(all.len(), 3);
    for (feat, scope, selector, count, level) in [
        (
            DEDICATION,
            DeferredGrantScope::PsychicFirstCantrip,
            None,
            2,
            2,
        ),
        (PARALLEL, DeferredGrantScope::DifferentMind, Some(0), 3, 6),
    ] {
        let rows = &all[&RecordKey::parse(feat).unwrap()];
        assert_eq!(rows.len(), 6 * count);
        let mut parts = Vec::new();
        attach_receipts(&mut parts, vec![], rows, &[]).unwrap();
        assert_eq!(parts.len(), 1);
        let mut part: GrantPart =
            serde_json::from_slice(&serde_json::to_vec(&parts[0]).unwrap()).unwrap();
        assert!(part.valid());
        let terms = &part.grant.choice.as_ref().unwrap().options;
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].picks, 1);
        assert_eq!(terms[0].slots.len(), 1);
        assert_eq!(terms[0].slots[0].producer, selector);
        assert_eq!(terms[0].slots[0].domain, Domain::ContributedRecords);
        let groups = part.grant.contributions();
        assert_eq!(groups.len(), 6);
        for group in groups {
            assert_eq!(group.members.len(), count);
        }
        let mut dream = Vec::new();
        for row in rows {
            let receipt = &row.receipt;
            assert!(row.condition.is_none());
            assert_eq!(row.timing.earliest_level, Some(level));
            let input = receipt.contributor.as_ref().unwrap();
            assert_eq!(input.scope, scope);
            assert_eq!(input.selector, selector);
            let mind = input.producer.to_string();
            if mind == DREAM {
                dream.push(receipt.target.to_string());
            }
            if feat == DEDICATION {
                let host = input.prior.as_ref().unwrap();
                assert_eq!(host.owner, input.producer);
                assert_eq!(items[&mind].pointer(&host.field), Some(&json!(super::POOL)));
                assert_eq!(input.member, Some(ContributionMember::Standard));
                assert_eq!(receipt.field, "/system/description/value");
            } else {
                assert!(input.prior.is_none());
                assert_eq!(input.producer_field, "/system/description/value");
                assert_eq!(receipt.field, "/system/rules/0/choices");
            }
        }
        dream.sort();
        assert_eq!(
            dream,
            if feat == DEDICATION {
                vec![FIGMENT, SHIELD]
            } else {
                vec![FIGMENT, SHIELD, WEAPON]
            }
        );
        part.grant.steps[0].timing.earliest_level = Some(level + 1);
        assert!(!part.valid());
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_psychic_inputs_are_independent_and_do_not_expand_traits() {
    let mut items = inventory();
    items.retain(|key, _| {
        matches!(
            key.as_str(),
            DREAM | CONSCIOUS | PARALLEL | DEDICATION | DEVELOPMENT | SHIELD | WEAPON | RAIN | CAGE
        )
    });
    let slots = class_slot();
    let counts = |items: &Inventory| {
        let all = prepare(items, None).finish(&slots);
        for rows in all.values() {
            assert!(
                !rows
                    .iter()
                    .any(|row| row.receipt.target.id().as_str() == "OtherSpell000001")
            );
        }
        [DREAM, PARALLEL, DEDICATION, DEVELOPMENT]
            .map(|key| all.get(&RecordKey::parse(key).unwrap()).map_or(0, Vec::len))
    };
    let mut unrelated = items[RAIN].clone();
    unrelated["name"] = json!("Another Occult Spell");
    unrelated["_id"] = json!("OtherSpell000001");
    items.insert("spells-srd:OtherSpell000001".into(), unrelated);
    assert_eq!(counts(&items), [4, 2, 1, 2]);
    for (owner, path, value, expected) in [
        (
            CONSCIOUS,
            "/system/rules/1/uuid",
            json!("other"),
            [0, 2, 1, 2],
        ),
        (
            CONSCIOUS,
            "/system/description/value",
            json!("changed"),
            [0, 2, 1, 2],
        ),
        (
            PARALLEL,
            "/system/rules/0/choices/filter/0/or/0",
            json!("item:slug:astral-rain"),
            [4, 0, 1, 2],
        ),
        (
            PARALLEL,
            "/system/rules/1/predicate/2",
            json!("item:slug:other"),
            [4, 0, 1, 2],
        ),
        (
            PARALLEL,
            "/system/description/value",
            json!("changed"),
            [4, 0, 1, 2],
        ),
        (
            DREAM,
            "/system/rules/8/flag",
            json!("changed"),
            [4, 2, 0, 0],
        ),
        (
            DREAM,
            "/system/description/value",
            json!("changed"),
            [0, 0, 0, 0],
        ),
        (
            DEDICATION,
            "/system/rules/2/uuid",
            json!("other"),
            [4, 2, 0, 0],
        ),
        (RAIN, "/system/level/value", json!(1), [3, 2, 1, 2]),
        (
            WEAPON,
            "/system/traits/value",
            json!(["cantrip"]),
            [3, 1, 1, 1],
        ),
    ] {
        let mut changed = items.clone();
        *changed.get_mut(owner).unwrap().pointer_mut(path).unwrap() = value;
        assert_eq!(counts(&changed), expected, "{owner} {path}");
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn required_mind_evidence_fails_before_publication_independently_of_target_availability() {
    let mut items = inventory();
    items.remove(SHIELD);
    prepare(&items, None).validate_rosters().unwrap();
    items.get_mut(DREAM).unwrap()["system"]["description"]["value"] = json!("changed");
    let error = prepare(&items, None).validate_rosters().unwrap_err();
    assert!(error.contains(DREAM));
}
