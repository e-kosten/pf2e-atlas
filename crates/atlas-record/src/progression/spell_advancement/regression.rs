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
