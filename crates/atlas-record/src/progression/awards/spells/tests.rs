use super::*;
use crate::progression::{
    DeferredGrantPreparation, RuleInputs, SpellAdvancementPreparation,
    awards::{attach_receipts, tests::prepare},
    tests::{fixture, record, visit},
};
use atlas_domain::{Advancement, DivineFont, Effect, SpellAdvancementEffect, SpellTradition};
use serde_json::json;

fn check_grants(awards: Vec<Award>) -> Vec<super::super::GrantPart> {
    let mut grants = vec![];
    attach_receipts(&mut grants, awards, &[], &[]).unwrap();
    for grant in &grants {
        assert!(grant.valid(), "invalid grant {:?}", grant.grant);
    }
    grants
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_written_spells_require_the_reviewed_owner_and_each_exact_target() {
    let targets = [
        "focus/shields-of-the-spirit",
        "focus/lay-on-hands",
        "focus/touch-of-the-void",
        "spells/cantrip/detect-magic",
        "rituals/harrowing",
    ]
    .map(|name| record("spells-srd", fixture(&format!("spells/{name}"))));
    let mut ordinary = fixture("spells/focus/lay-on-hands");
    ordinary["system"]["traits"]["value"] = json!(["champion"]);
    let owner = fixture("class-features/devotion-spells");
    let devotion = record("classfeatures", owner.clone());
    let choices = prepare(&devotion, &targets);
    assert_eq!(choices.len(), 3);
    assert!(
        prepare(
            &devotion,
            &[
                record("spells-srd", fixture("spells/focus/shields-of-the-spirit")),
                record("spells-srd", ordinary),
                record("spells-srd", fixture("spells/focus/touch-of-the-void"))
            ]
        )
        .is_empty()
    );
    assert!(
        prepare(&devotion, &targets[1..]).is_empty(),
        "no incomplete choice"
    );
    for (font, expected) in [
        (Some(vec![DivineFont::Heal]), vec![0, 1]),
        (Some(vec![DivineFont::Harm]), vec![0, 2]),
        (
            Some(vec![DivineFont::Heal, DivineFont::Harm]),
            vec![0, 1, 2],
        ),
        (None, vec![0]),
    ] {
        let eligible = choices
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                assert_eq!(a.receipt.role, ReceiptRole::Offer);
                assert!(a.receipt.declaration.is_none());
                assert_eq!(a.receipt.target, *targets[i].key());
                let Some(SpellBenefit::Devotion { requires_font }) = a.receipt.spell else {
                    panic!()
                };
                requires_font
                    .is_none_or(|f| font.as_ref().is_some_and(|allowed| allowed.contains(&f)))
                    .then_some(i)
            })
            .collect::<Vec<_>>();
        assert_eq!(eligible, expected);
    }
    let mut grants = check_grants(choices);
    assert_eq!(grants.len(), 1);
    let mut partial: Vec<_> = (0..3)
        .map(|i| {
            grants[0]
                .award(atlas_domain::EffectAddress(0, i, 0))
                .unwrap()
        })
        .collect();
    partial.pop();
    let mut incomplete = vec![];
    attach_receipts(&mut incomplete, partial, &[], &[]).unwrap();
    assert!(!incomplete[0].valid());
    let choice = grants[0].grant.choice.as_mut().unwrap();
    assert_eq!(choice.options[0].picks, 1);
    choice.options[0].picks = 2;
    assert!(!grants[0].valid());
    let mut changed = owner;
    changed["system"]["description"]["value"] = json!(format!(
        "{} Changed",
        changed["system"]["description"]["value"].as_str().unwrap()
    ));
    assert!(prepare(&record("classfeatures", changed), &targets).is_empty());

    for (path, i, benefit) in [
        (
            "archetype/blessed-one/blessed-one-dedication",
            1,
            SpellBenefit::Devotion {
                requires_font: None,
            },
        ),
        (
            "archetype/harrower/harrower-dedication",
            4,
            SpellBenefit::Ritual,
        ),
    ] {
        let owner = record("feats-srd", fixture(&format!("feats/{path}")));
        let awards = prepare(&owner, &targets);
        assert_eq!(awards.len(), 1, "{path}");
        let award = &awards[0];
        assert_eq!(award.receipt.target, *targets[i].key());
        assert_eq!(award.receipt.spell, Some(benefit));
        assert_eq!(award.receipt.lane, ReceiptLane::Fixed);
        assert_eq!(award.receipt.declaration.is_some(), i == 4);
        if i == 4 {
            assert_eq!(award.proof.supporting, [access::description()]);
        }
        check_grants(awards);
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_named_rituals_preserve_restrictions_and_require_every_target() {
    let targets = ["call-spirit", "commune"]
        .map(|name| record("spells-srd", fixture(&format!("spells/rituals/{name}"))));
    let owner = record(
        "feats-srd",
        fixture("feats/archetype/cultivator/ghost-path-epiphany"),
    );
    assert!(prepare(&owner, &targets[..1]).is_empty());
    let awards = prepare(&owner, &targets);
    assert_eq!(awards.len(), 2);
    for (award, target) in awards.iter().zip(&targets) {
        assert_eq!(&award.receipt.target, target.key());
        assert_eq!(award.receipt.spell, Some(SpellBenefit::Ritual));
        assert_eq!(award.receipt.role, ReceiptRole::Automatic);
        assert_eq!(award.timing.earliest_level, Some(10));
        assert_eq!(award.receipt.field, access::description());
        assert!(
            matches!(&award.condition, Some(ActivationCondition::Test(GuardTest::Capability {
            test: atlas_domain::CapabilityGuard::Restriction {text},
        })) if text.contains("undead or entities from the Void or the Netherworld"))
        );
    }
    let mut grants = check_grants(awards);
    grants[0].grant.steps[0].condition = None;
    assert!(!grants[0].valid());

    let chooser = record(
        "feats-srd",
        fixture("feats/archetype/harrower/harrow-ritualist"),
    );
    assert!(prepare(&chooser, &targets).is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_ritual_literals_need_both_the_reviewed_clause_and_verified_rule() {
    let targets = [record("spells-srd", fixture("spells/rituals/commune"))];
    let source = fixture("feats/archetype/geomancer/read-the-land");
    let awards = prepare(&record("feats-srd", source.clone()), &targets);
    let [award] = awards.as_slice() else {
        panic!("expected exactly one Commune")
    };
    assert_eq!(award.receipt.spell, Some(SpellBenefit::Ritual));
    assert_eq!(award.receipt.field, "/system/rules/0/uuid");
    assert_eq!(award.receipt.role, ReceiptRole::Automatic);
    assert!(award.condition.is_some());
    assert_eq!(award.proof.supporting, [access::description()]);
    check_grants(awards);
    let mut changed = source.clone();
    changed["system"]["description"]["value"] = json!("You know how to commune with the land.");
    let mut temporary = source;
    temporary["system"]["rules"][0]["inMemoryOnly"] = json!(true);
    for invalid in [changed, temporary] {
        let awards = prepare(&record("feats-srd", invalid), &targets);
        assert_eq!(awards.len(), 1);
        assert_eq!(awards[0].receipt.role, ReceiptRole::DisplayOnly);
        assert_eq!(awards[0].receipt.spell, None);
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_deity_lists_are_independent_of_base_rank_and_not_picks() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut prep = DeferredGrantPreparation::default();
    let mut ranks = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut expected = BTreeMap::new();
    for (path, pack) in [("deities", "deities"), ("spells", "spells-srd")] {
        visit(&root.join(path), &mut |_, item| {
            let name = item["name"].as_str().unwrap().to_string();
            let source = record(pack, item.clone());
            if pack == "deities" {
                if let Some(list) = item["system"]["spells"].as_object() {
                    for (rank, uuid) in list {
                        let spell = uuid
                            .as_str()
                            .unwrap()
                            .strip_prefix("Compendium.pf2e.spells-srd.Item.")
                            .unwrap();
                        expected.insert(
                            (source.key().clone(), rank.parse::<u8>().unwrap()),
                            spell.to_owned(),
                        );
                    }
                }
            } else {
                ranks.insert(
                    source.key().clone(),
                    item["system"]["level"]["value"].as_u64().unwrap() as u8,
                );
            }
            names.insert(source.key().clone(), name);
            prep.observe(&RuleInputs::read(&source));
        });
    }
    assert_eq!(expected.len(), 1478);
    let mut differences = 0;
    let mut lower = BTreeMap::new();
    for (key, awards) in prep.finish(&BTreeMap::new()) {
        for a in &awards {
            let Some(SpellBenefit::ClericList { rank }) = a.receipt.spell else {
                panic!()
            };
            let target = &a.receipt.target;
            assert_eq!(
                expected.remove(&(key.clone(), rank)).as_ref(),
                Some(&names[target])
            );
            assert_eq!(a.receipt.role, ReceiptRole::Offer);
            let base = ranks[target];
            differences += usize::from(rank != base);
            if rank < base {
                lower.insert(names[&key].clone(), (rank, base));
            }
        }
        let count = awards.len();
        let grants = check_grants(awards);
        assert_eq!(grants.len(), count);
        assert!(grants.iter().all(|g| g.grant.choice.is_none()));
    }
    assert!(expected.is_empty());
    assert_eq!(differences, 12);
    assert_eq!(
        lower,
        BTreeMap::from([
            ("The Last Breath".into(), (7, 9)),
            ("Arazni".into(), (5, 6))
        ])
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_cantrip_expansion_is_one_class_scoped_pool() {
    let mut item = fixture("feats/class/shared-class-feats/level-2/cantrip-expansion");
    let prep = crate::progression::spell_advancement::pinned();
    let mut grants = Vec::new();
    prep.benefits(
        &record("feats-srd", item.clone()),
        None,
        &mut grants,
        &mut vec![],
    );
    let mut psychic = grants
        .iter()
        .flat_map(|g| &g.steps)
        .filter(|s| s.condition == Some(super::psychic_class()));
    let step = psychic.next().unwrap();
    assert!(psychic.next().is_none());
    let [Effect::Advancement(a)] = step.effects.as_slice() else {
        panic!()
    };
    let Advancement::Spell(spell) = a.as_ref() else {
        panic!()
    };
    assert_eq!(spell.tradition, Some(SpellTradition::Occult));
    let SpellAdvancementEffect::Contribution { rule } = spell.effect else {
        panic!()
    };
    assert_eq!(rule.operation.picks(), Some(2));
    assert_eq!(
        rule.pick().unwrap().learned_rank,
        atlas_domain::SpellRank::Cantrip
    );
    item["system"]["traits"]["value"]
        .as_array_mut()
        .unwrap()
        .retain(|t| t != "psychic");
    let provider = record("feats-srd", item);
    let mut changed = SpellAdvancementPreparation::default();
    changed.observe(
        &crate::progression::RuleInputs::read(&provider),
        "changed",
        &Default::default(),
    );
    assert!(changed.finish().is_err());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_spell_targets_require_compatible_facts_and_structured_evidence() {
    let arcane = record("feats-srd", fixture("feats/skill/level-1/arcane-sense"));
    let mut detect = fixture("spells/spells/cantrip/detect-magic");
    let prep = crate::progression::spell_advancement::pinned();
    let reviewed = prep.source(arcane.key()).unwrap();
    let check = |doc| {
        let record = record("spells-srd", doc);
        let target = SpellTarget::read(&record).unwrap();
        let link = ProficiencyLink {
            field: "/system/description/value".into(),
            occurrence: Some("0".into()),
            authored: record.key().to_string(),
            target: Some(record.key().clone()),
        };
        prep.named(
            &arcane,
            &reviewed.source_hash,
            &[link],
            |key, benefit, _| key == record.key() && target.permits(benefit),
        )
    };
    let awards = check(detect.clone()).unwrap();
    assert_eq!(awards.len(), 1);
    let Some(SpellBenefit::Innate {
        uses: atlas_domain::InnateUses::AtWill,
        cast_rank,
        ..
    }) = awards[0].receipt.spell
    else {
        panic!("missing innate spell")
    };
    assert_eq!(
        cast_rank,
        atlas_domain::SpellRank::Arcana {
            base: 1,
            master: 3,
            legendary: 4
        }
    );
    detect["system"]["level"]["value"] = json!(2);
    assert!(check(detect).is_err());

    let mut owner = fixture("feats/archetype/harrower/harrower-dedication");
    let mut ritual = fixture("spells/rituals/harrowing");
    owner["system"]["rules"][1]["uuid"] = json!("Compendium.pf2e.spells-srd.Item.Missing");
    assert!(
        prepare(
            &record("feats-srd", owner),
            &[record("spells-srd", ritual.clone())]
        )
        .is_empty()
    );

    let mut deity = fixture("deities/alocer");
    deity["system"]["spells"] = json!({"1":"Compendium.pf2e.spells-srd.Item.Harrowing"});
    let mut prep = DeferredGrantPreparation::default();
    for source in [
        record("deities", deity),
        record("spells-srd", ritual.clone()),
    ] {
        prep.observe(&RuleInputs::read(&source));
    }
    assert!(prep.finish(&BTreeMap::new()).is_empty());

    ritual["system"]["ritual"] = json!(null);
    let owner = record(
        "feats-srd",
        fixture("feats/archetype/harrower/harrower-dedication"),
    );
    let target = record("spells-srd", ritual);
    let awards = prepare(&owner, std::slice::from_ref(&target));
    let [award] = awards.as_slice() else {
        panic!("the declared grant should survive loss of ritual evidence")
    };
    assert_eq!(&award.receipt.target, target.key());
    assert_eq!(award.receipt.field, "/system/rules/1/uuid");
    assert_eq!(award.receipt.spell, None);
}
