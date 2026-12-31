use super::*;
use crate::progression::class_sources::{ClassCasting, DailyCasting};
use atlas_domain::{
    ActivationCondition, GuardTest, ProtectedSpellOrigin, SpellChange as Change,
    SpellLimit as Limit, SpellRank as Rank, SpellRule, SpellTrigger as Trigger,
};

fn key(s: &str) -> RecordKey {
    RecordKey::parse(s).unwrap()
}
fn table(feature: &str) -> ClassCasting {
    use crate::progression::class_sources::DailyTotal;
    let total = DailyTotal {
        count: 1,
        apparition: None,
        marks: String::new(),
        printed: None,
    };
    ClassCasting {
        feature: key(feature),
        mode: CastingMode::Repertoire,
        levels: std::array::from_fn(|i| DailyCasting {
            level: (i + 1) as u8,
            cantrips: total.clone(),
            slots: vec![total.clone()],
        }),
        rules: vec![],
        written_notes: String::new(),
    }
}

fn stages(grants: Vec<Grant>) -> Vec<(SpellAdvancement, Option<ActivationCondition>)> {
    grants
        .into_iter()
        .flat_map(|g| g.steps)
        .flat_map(|s| {
            s.effects.into_iter().map(move |e| {
                let atlas_domain::Effect::Advancement(a) = e else {
                    panic!()
                };
                let Advancement::Spell(spell) = *a else {
                    panic!()
                };
                (spell, s.condition.clone())
            })
        })
        .collect()
}

fn terms(stage: &SpellAdvancement) -> SpellRule {
    let Effect::Rule { rule } = stage.effect else {
        panic!("{stage:?}")
    };
    rule
}

#[test]
fn learning_restricts_failed_retries_without_awarding_the_spell_on_attempt() {
    let record = crate::progression::tests::record(
        "actionspf2e",
        serde_json::json!({"_id":"Q5iIYCFdqJFM31GW","name":"Learn a Spell","type":"action","system":{}}),
    );
    let mut grants = Vec::new();
    SpellAdvancementPreparation::default().benefits(&record, None, &mut grants, &mut Vec::new());
    let rows = stages(grants);
    assert_eq!(rows.len(), 2);
    let attempt = terms(&rows[0].0);
    let success = terms(&rows[1].0);
    assert_eq!(attempt.change, Change::LearnPermission);
    assert_eq!(attempt.limit, Limit::RetryAfterLevelGain);
    assert_eq!(success.change, Change::Learned);
    assert_eq!(success.trigger, Trigger::LearningSuccess);
    assert_eq!(success.limit, Limit::SuccessfulCheckAndInstruction);
}

fn prepared_rules(feature: &str) -> Vec<SpellRule> {
    let record = crate::progression::tests::record(
        "classfeatures",
        serde_json::json!({"_id":feature.split_once(':').unwrap().1,"name":"Spellcasting","type":"feat","system":{"level":{"value":1}}}),
    );
    let mut schedule = table(feature);
    schedule.mode = CastingMode::Prepared;
    let mut grants = Vec::new();
    SpellAdvancementPreparation::default().benefits(
        &record,
        Some(&schedule),
        &mut grants,
        &mut Vec::new(),
    );
    stages(grants)
        .into_iter()
        .map(|(stage, _)| terms(&stage))
        .collect()
}

#[test]
fn prepared_access_and_learning_are_conjunctive_except_for_starting_dirge_choices() {
    use atlas_domain::SpellPool as Pool;
    let additions = prepared_rules("classfeatures:1qt9KS6pCqXK8NQd")
        .into_iter()
        .filter(|rule| rule.change == Change::Dirge)
        .collect::<Vec<_>>();
    assert_eq!(additions.len(), 21);
    assert!(
        additions[..2]
            .iter()
            .all(|rule| rule.trigger == Trigger::Acquisition
                && rule.pool == Pool::CommonOrAccess
                && rule.is_list_pick())
    );
    assert!(
        additions[2..]
            .iter()
            .all(|rule| rule.trigger == Trigger::Level
                && rule.pool == Pool::CommonOrAccessAndLearned
                && rule.is_list_pick())
    );
    for feature in [
        "classfeatures:AvNbdGSOTWNRgcxs",
        "classfeatures:b8pnRxGuNzG0buuh",
        "classfeatures:h825m7hd9qDO3369",
    ] {
        let preparation = prepared_rules(feature)
            .into_iter()
            .find(|rule| rule.change == Change::Preparation)
            .unwrap();
        assert_eq!(preparation.pool, Pool::CommonOrAccessAndLearned);
        assert!(!preparation.is_list_pick());
    }
}

#[test]
fn witches_teach_the_familiar_without_also_learning_the_spell_themselves() {
    use atlas_domain::{SpellOrigin, SpellRecipient};
    let casting = prepared_rules("classfeatures:zT6QiTMxxj8JYoN9");
    assert!(casting.iter().all(|rule| rule.change != Change::Learned));
    assert!(casting.iter().any(|rule| rule.change == Change::Familiar
        && rule.recipient == SpellRecipient::Familiar
        && rule.trigger == Trigger::Level));
    let learning = prepared_rules("classfeatures:yksPhweBZYVCsE1A")
        .into_iter()
        .filter(|rule| rule.change == Change::Learned)
        .collect::<Vec<_>>();
    assert_eq!(learning.len(), 2);
    assert!(
        learning
            .iter()
            .all(|rule| rule.recipient == SpellRecipient::Familiar
                && rule.origin == SpellOrigin::SelectedTradition
                && rule.trigger == Trigger::LearningSuccess)
    );
    assert!(
        learning
            .iter()
            .any(|rule| rule.limit == Limit::ConsumeWrittenSpell { minutes: 60 })
    );
    assert!(
        learning
            .iter()
            .any(|rule| rule.limit == Limit::OtherWitchFamiliar)
    );
}

#[test]
fn swaps_and_retraining_are_scoped_to_the_original_source() {
    for (feature, origin) in [
        (
            "classfeatures:gmnx7e1g08bppbqt",
            ProtectedSpellOrigin::Bloodline,
        ),
        ("classfeatures:gWcN75VNpSZ4FqNb", ProtectedSpellOrigin::Link),
    ] {
        let record = crate::progression::tests::record(
            "classfeatures",
            serde_json::json!({"_id":feature.split_once(':').unwrap().1,"name":"Spellcasting","type":"feat","system":{"level":{"value":1}}}),
        );
        let mut grants = Vec::new();
        SpellAdvancementPreparation::default().benefits(
            &record,
            Some(&table(feature)),
            &mut grants,
            &mut Vec::new(),
        );
        let rows = stages(grants);
        for t in [
            SpellTradition::Arcane,
            SpellTradition::Divine,
            SpellTradition::Occult,
            SpellTradition::Primal,
        ] {
            for trigger in [Trigger::Retraining, Trigger::LevelWithLearning] {
                let swaps = rows
                    .iter()
                    .filter_map(|(stage, _)| {
                        let rule = terms(stage);
                        (stage.tradition == Some(t)
                            && rule.change == Change::Swap
                            && rule.trigger == trigger)
                            .then_some(rule)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(swaps.len(), 1);
                assert_eq!(swaps[0].limit, Limit::ProtectedRepertoire { origin });
            }
        }
    }
}

#[test]
fn gifts_require_the_exact_rank_and_bloodline_tradition() {
    let nymph = key("classfeatures:5Wxjghw7lHuCxjZz");
    let calm = key("spells-srd:b515AZlB0sridKSq");
    let eligible = |tradition, rank| {
        SpellAdvancementPreparation::repertoire_gifts(
            &calm,
            Limit::BloodlineGiftPool,
            tradition,
            Rank::Exact { rank },
        )
        .any(|(provider, _)| provider == &nymph)
    };
    assert!(eligible(SpellTradition::Primal, 2));
    assert!(!eligible(SpellTradition::Occult, 2));
    assert!(!eligible(SpellTradition::Primal, 3));
    assert!(
        SpellAdvancementPreparation::gift_traditions(&calm).any(|t| t == SpellTradition::Primal)
    );
}

#[test]
fn repertoire_gifts_only_extend_the_matching_class_option_at_the_learned_rank() {
    use SpellTradition::{Divine, Occult};
    let fireball = key("spells-srd:sxQZ6yqTn0czJxVd");
    for (pool, tradition, other, source) in [
        (
            Limit::ConsciousMindGiftPool,
            Occult,
            Divine,
            "classfeatures:5tSR0WzMPFn5s3Xs",
        ),
        (
            Limit::MysteryGiftPool,
            Divine,
            Occult,
            "classfeatures:GTSvbFb36InvuH0w",
        ),
    ] {
        let member = |pool, tradition, rank| {
            SpellAdvancementPreparation::repertoire_gifts(
                &fireball,
                pool,
                tradition,
                Rank::Exact { rank },
            )
            .any(|(provider, _)| provider == &key(source))
        };
        assert!(member(pool, tradition, 3));
        assert!(!member(pool, tradition, 4));
        assert!(!member(pool, other, 3));
        assert!(!member(Limit::BloodlineGiftPool, tradition, 3));
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_order_magic_uses_explored_orders_once_each() {
    use crate::progression::{
        RuleInputs,
        awards::attach_receipts,
        decisions::Decisions,
        tests::{record, visit},
    };
    use sha2::{Digest, Sha256};
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut prep = SpellAdvancementPreparation::default();
    let mut decisions = Decisions::default();
    let load = |path: &str| {
        let bytes = std::fs::read(root.join(format!("feats/class/druid/{path}.json"))).unwrap();
        (
            record("feats-srd", serde_json::from_slice(&bytes).unwrap()),
            format!("{:x}", Sha256::digest(bytes)),
        )
    };
    let (explorer, digest) = load("level-2/order-explorer");
    let (magic, hash) = load("level-4/order-magic");
    let storm = key("classfeatures:acqqlYmti8D9QJi0");
    let surge = key("spells-srd:ho1jSoYKrHUNnM90");
    visit(&root.join("class-features"), &mut |path, value| {
        if !value["system"]["traits"]["otherTags"]
            .as_array()
            .is_some_and(|tags| tags.iter().any(|tag| tag == "druid-order"))
        {
            return;
        }
        let order = record("classfeatures", value);
        let hash = format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()));
        prep.observe(&RuleInputs::read(&order), &hash, &decisions);
    });
    assert_eq!(prep.orders.len(), 9);
    let prompt = RuleInputs::read(&explorer);
    decisions.observe(&prompt, "stale");
    prep.observe(&prompt, &digest, &decisions);
    assert!(prep.named(&magic, &hash, &[], |_, _, _| true).is_err());
    decisions.observe(&prompt, &digest);
    prep.observe(&prompt, &digest, &decisions);
    assert!(
        prep.named(&explorer, &digest, &[], |_, _, _| true)
            .unwrap()
            .is_empty()
    );
    let awards = prep.named(&magic, &hash, &[], |_, _, _| true).unwrap();
    assert_eq!(awards.len(), 8);
    let tempest = awards.iter().find(|a| a.receipt.target == surge).unwrap();
    let selected = |k: &RecordKey| {
        ActivationCondition::Test(GuardTest::PriorSelection {
            providers: vec![k.to_string()],
            flag: "order".into(),
            value: "storm-order".into(),
        })
    };
    assert_eq!(
        tempest.condition,
        Some(ActivationCondition::All(vec![
            selected(explorer.key()),
            ActivationCondition::Not(Box::new(selected(magic.key()))),
        ]))
    );
    let selection = SpellAdvancementPreparation::selection(magic.key(), &tempest.receipt).unwrap();
    assert_eq!(selection.suppliers, [storm]);
    assert_eq!(tempest.timing.earliest_level, Some(4));
    let shared = awards
        .iter()
        .find(|a| a.receipt.target == key("spells-srd:vQuwLqtFFYt0K15N"))
        .unwrap();
    assert!(
        matches!(&shared.condition, Some(ActivationCondition::Any(branches)) if branches.len()==2)
    );
    let mut grants = vec![];
    attach_receipts(&mut grants, awards, &[], &[]).unwrap();
    assert_eq!(grants.len(), 1);
    assert!(grants[0].valid());
    assert_eq!(grants[0].grant.choice.as_ref().unwrap().options[0].picks, 1);
}

#[test]
fn school_options_share_the_same_pick_as_the_feats_direct_options() {
    let base = key("feats-srd:Af7vcTToxetHThj4");
    let upgrade = key("feats-srd:UTgVD8LwSjFVMlqc");
    let original = sources::source(&base).unwrap();
    let extra = sources::source(&upgrade).unwrap();
    assert_eq!(original.spells.len(), 74);
    assert_eq!(extra.spells.len(), 85);
    assert!(original.spells.iter().all(|k| extra.spells.contains(k)));
    let shared = key("spells-srd:0jadeyQIItIuRgeH");
    assert_eq!(extra.indirect[&shared].len(), 2);
    assert!(original.member(&shared).is_none());
    for spell in &extra.spells {
        let (rule, level) = extra.member(spell).unwrap();
        assert_eq!(rule.picks(), Some(1));
        assert_eq!(rule.selection_rank(), Rank::Unspecified);
        assert_eq!(rule.cast_rank, Rank::HalfLevelUp);
        assert_eq!(level, 14);
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_entry_guards_and_class_expansion_keep_distinct_benefits() {
    let read = |path: &str| {
        let f = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/feats")
            .join(format!("{path}.json"));
        let record = crate::progression::tests::record(
            "feats-srd",
            serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap(),
        );
        let prep = SpellAdvancementPreparation::default();
        let (mut grants, mut unresolved) = prep.grants(&record);
        prep.benefits(&record, None, &mut grants, &mut unresolved);
        assert!(unresolved.is_empty());
        stages(grants)
    };
    let archer = read("archetype/eldritch-archer/eldritch-archer-dedication");
    assert_eq!(archer.len(), 4);
    for (stage, condition) in archer {
        let rule = terms(&stage);
        assert_eq!(rule.trigger, Trigger::WithoutSlotCasting);
        assert_eq!(rule.limit, Limit::SpellAttack);
        assert!(condition.is_some());
    }
    let gunner = read("archetype/beast-gunner/level-6/beast-gunner-dedication");
    for t in [SpellTradition::Arcane, SpellTradition::Primal] {
        let rows = gunner
            .iter()
            .filter(|(s, _)| s.tradition == Some(t))
            .map(|(s, c)| {
                assert!(c.is_some());
                terms(s)
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .any(|r| r.trigger == Trigger::Acquisition && r.limit == Limit::SpellAttack)
        );
        for change in [Change::Preparation, Change::Repertoire] {
            assert!(rows.iter().any(|r| r.trigger == Trigger::PriorSlotCasting
                && r.change == change
                && r.limit == Limit::None
                && r.picks() == Some(1)));
        }
    }
    let expansion = read("class/shared-class-feats/level-2/cantrip-expansion");
    let mut classes = std::collections::BTreeSet::new();
    for (s, guard) in expansion {
        let condition = guard.unwrap();
        condition.visit(&mut String::new(), 0, false, &mut |c, _, _, _| {
            if let ActivationCondition::Test(GuardTest::Option {
                family: atlas_domain::GrantOption::Class,
                value,
                ..
            }) = c
            {
                classes.insert(value.clone());
            }
        });
        if let Effect::Rule { rule } = s.effect {
            match s.mode.unwrap() {
                CastingMode::Prepared => {
                    assert_eq!(rule.change, Change::Capacity);
                    assert_eq!(rule.slot_rank, Rank::Cantrip);
                }
                CastingMode::Repertoire => {
                    assert_eq!(rule.change, Change::Repertoire);
                    assert_eq!(rule.picks(), Some(2));
                }
            }
        } else {
            assert_eq!(s.effect, Effect::RepertoireCantrips { count: 2 });
        }
    }
    assert_eq!(
        classes,
        [
            "bard", "cleric", "magus", "oracle", "psychic", "sorcerer", "witch", "wizard"
        ]
        .map(str::to_owned)
        .into()
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn dedication_cantrips_keep_casting_history_separate_from_access_and_attack_limits() {
    use atlas_domain::{SpellOrigin, SpellPool as Pool};
    let read = |path: &str| {
        let file = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/feats/archetype")
            .join(format!("{path}.json"));
        let record = crate::progression::tests::record(
            "feats-srd",
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap(),
        );
        let (grants, unresolved) = SpellAdvancementPreparation::default().grants(&record);
        assert!(unresolved.is_empty());
        stages(grants)
    };
    let prophet = read("prophet-of-kalistrade/prophet-of-kalistrade-dedication");
    assert_eq!(prophet.len(), 1);
    let rule = terms(&prophet[0].0);
    assert_eq!(rule.trigger, Trigger::WithoutSlotCasting);
    assert_eq!(rule.pool, Pool::Common);
    assert_eq!(rule.learned_rank, Rank::Cantrip);
    assert_eq!(rule.picks(), Some(2));
    assert_eq!(rule.limit, Limit::None);
    assert!(prophet[0].1.is_some());
    let named = sources::source(&key("feats-srd:OGCb4N1RL0w6JkR8")).unwrap();
    for target in ["spells-srd:Qw3fnUlaUbnn7ipC", "spells-srd:OhD2Z6rIGGD5ocZA"] {
        let (choice, _) = named.member(&key(target)).unwrap();
        assert_eq!(choice.trigger, Trigger::WithoutSlotCasting);
        assert_eq!(choice.pool, Pool::Named);
        assert_eq!(choice.picks(), Some(1));
    }
    let bloodrager = read("bloodrager/bloodrager-dedication");
    assert_eq!(bloodrager.len(), 2);
    for (spell, _) in bloodrager {
        let rule = terms(&spell);
        assert_eq!(rule.trigger, Trigger::Acquisition);
        assert_eq!(rule.learned_rank, Rank::Cantrip);
        assert_eq!(rule.pool, Pool::CommonOrAccess);
        assert_eq!(rule.picks(), Some(2));
        assert_eq!(rule.limit, Limit::MinimumSpellAttacks { count: 1 });
        assert!(!spell.written.contains("New ranks"));
    }
    let mage = read("cathartic-mage/cathartic-mage-dedication");
    assert_eq!(mage.len(), 12);
    for tradition in [
        SpellTradition::Arcane,
        SpellTradition::Divine,
        SpellTradition::Occult,
        SpellTradition::Primal,
    ] {
        let mut branches = vec![];
        for (spell, guard) in mage.iter().filter(|(s, _)| s.tradition == Some(tradition)) {
            let rule = terms(spell);
            assert!(guard.is_some());
            assert_eq!(rule.limit, Limit::None);
            assert_eq!(rule.pool, Pool::CommonOrAccess);
            assert_eq!(rule.learned_rank, Rank::Cantrip);
            assert_eq!(rule.picks(), Some(1));
            branches.push((rule.trigger, rule.change, rule.origin, spell.mode.unwrap()));
        }
        assert_eq!(branches.len(), 3);
        assert!(branches.contains(&(
            Trigger::WithoutSlotCasting,
            Change::Repertoire,
            SpellOrigin::Archetype { tradition },
            CastingMode::Repertoire
        )));
        for (mode, change) in [
            (CastingMode::Prepared, Change::Preparation),
            (CastingMode::Repertoire, Change::Repertoire),
        ] {
            assert!(branches.contains(&(
                Trigger::PriorSlotCasting,
                change,
                SpellOrigin::PreviousCastingSource,
                mode
            )));
        }
    }
}
