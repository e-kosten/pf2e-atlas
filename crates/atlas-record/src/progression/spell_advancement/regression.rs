use super::*;
use crate::progression::class_sources::{ClassCasting, DailyCasting};
use atlas_domain::{
    ActivationCondition, GuardTest, ProtectedSpellOrigin, RepertoireGrant as Entry,
    SpellBenefit as B, SpellChange as Change, SpellContribution, SpellOperation as Op,
    SpellRank as Rank, SpellTrigger as Trigger,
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

fn terms(stage: &SpellAdvancement) -> SpellContribution {
    let Effect::Contribution { rule } = stage.effect else {
        panic!("{stage:?}")
    };
    rule
}

fn pinned_feat_rules(
    path: &str,
    level: u8,
) -> Vec<(SpellContribution, atlas_domain::OutcomeTrigger)> {
    pinned_rules("feats-srd", &format!("feats/class/{path}"), Some(level))
}

fn pinned_grants(pack: &str, path: &str) -> Vec<Grant> {
    use sha2::{Digest, Sha256};
    let file = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
        .join(format!("packs/pf2e/{path}.json"));
    let bytes = std::fs::read(file).unwrap();
    let record = crate::progression::tests::record(pack, serde_json::from_slice(&bytes).unwrap());
    sources::check(
        pinned(),
        record.key(),
        &format!("{:x}", Sha256::digest(&bytes)),
    )
    .unwrap()
    .expect("reviewed provider");
    let mut grants = Vec::new();
    let mut unresolved = Vec::new();
    pinned().benefits(&record, None, &mut grants, &mut unresolved);
    assert!(unresolved.is_empty());
    grants
}

#[test]
#[ignore = "requires the pinned source"]
fn adaptive_adept_has_one_grant_guarded_by_the_earlier_tradition() {
    let grants = pinned_grants("feats-srd", "feats/ancestry/human/level-5/adaptive-adept");
    let [selection] = grants.as_slice() else {
        panic!("expected a single choice and three consequences")
    };
    assert_eq!(selection.steps.len(), 7);
    let answers = selection
        .steps
        .iter()
        .take(4)
        .map(|step| {
            let Some(ActivationCondition::Test(GuardTest::PriorSelection {
                providers,
                flag,
                value,
            })) = &step.condition
            else {
                panic!()
            };
            assert_eq!(providers, &["feats-srd:X9tKWtQrAcmn26Nv"]);
            assert_eq!(flag, "alternate-tradition");
            value.as_str()
        })
        .collect::<Vec<_>>();
    assert_eq!(answers, ["arcane", "divine", "occult", "primal"]);
}

#[test]
#[ignore = "requires the pinned source"]
fn font_has_one_capacity_total_at_each_milestone() {
    use atlas_domain::{Effect as Outcome, OutcomeTrigger::*};
    let grants = pinned_grants("classfeatures", "class-features/divine-font");
    let slots: Vec<_> = grants
        .iter()
        .flat_map(|g| &g.steps)
        .map(|step| {
            let [Outcome::Advancement(a)] = step.effects.as_slice() else {
                panic!()
            };
            let Advancement::Spell(s) = a.as_ref() else {
                panic!()
            };
            let Effect::FontSlots {
                count,
                permission: atlas_domain::FontPermission::DeityChoice,
            } = s.effect
            else {
                panic!()
            };
            (step.timing.earliest_level, step.timing.trigger, count)
        })
        .collect();
    assert_eq!(
        slots,
        [
            (Some(1), Acquisition, 4),
            (Some(5), Level, 5),
            (Some(15), Level, 6)
        ]
    );
}

fn pinned_rules(
    pack: &str,
    path: &str,
    level: Option<u8>,
) -> Vec<(SpellContribution, atlas_domain::OutcomeTrigger)> {
    let grants = pinned_grants(pack, path);
    grants
        .into_iter()
        .flat_map(|grant| grant.steps)
        .map(|step| {
            if let Some(expected) = level {
                assert_eq!(step.timing.earliest_level, Some(expected));
            }
            let [atlas_domain::Effect::Advancement(advancement)] = &step.effects[..] else {
                panic!("expected a spell benefit for {path}")
            };
            let Advancement::Spell(spell) = advancement.as_ref() else {
                panic!("expected a spell benefit for {path}")
            };
            (terms(spell), step.timing.trigger)
        })
        .collect()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn focus_capacity_counts_all_attuned_apparitions_or_only_the_primary_ones() {
    use atlas_domain::OutcomeTrigger;
    let circle = pinned_feat_rules("animist/level-1/circle-of-spirits", 1);
    let medium = pinned_rules("classfeatures", "class-features/medium", Some(9));
    for (rows, primary_only, trigger, timing) in [
        (
            circle,
            false,
            Trigger::Acquisition,
            OutcomeTrigger::Acquisition,
        ),
        (medium, true, Trigger::Level, OutcomeTrigger::Level),
    ] {
        let mut pools = rows
            .into_iter()
            .filter(|(rule, _)| rule.operation.change() == Change::FocusPool);
        let (rule, when) = pools.next().unwrap();
        assert!(pools.next().is_none());
        assert_eq!(when, timing);
        assert_eq!(rule.trigger, trigger);
        assert_eq!(
            rule.operation,
            Op::PoolByApparitions {
                maximum: 3,
                primary_only
            }
        );
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn grimoire_use_qualifies_daily_preparation_without_requiring_continued_equipment() {
    use atlas_domain::{OutcomeTrigger, SpellDuration};
    for (path, rank) in [
        ("endless-grimoire", 1),
        ("endless-grimoire-greater", 3),
        ("endless-grimoire-major", 5),
        ("endless-grimoire-true", 7),
        ("dullahan-codex", 7),
    ] {
        let rows = pinned_rules("equipment-srd", &format!("equipment/{path}"), None);
        let [(rule, OutcomeTrigger::DailyPreparations)] = &rows[..] else {
            panic!("{path}: {rows:?}")
        };
        assert_eq!(rule.duration, SpellDuration::UntilPreparation);
        assert!(
            matches!(rule.operation,Op::Preparation{slot_rank:Rank::Exact{rank:actual},..} if actual==rank)
        );
        assert!(matches!(
            rule.operation,
            Op::Preparation {
                limit: atlas_domain::PreparationTerms::GrimoirePreparation,
                ..
            }
        ));
    }
}

#[test]
fn explicit_durations_survive_daily_preparation_defaults() {
    let mut event: sources::Supplement = serde_json::from_value(serde_json::json!({
        "text": "An explicitly limited use", "trigger":{"kind":"daily_preparations"},
        "duration":{"kind":"one_cast"}, "operation":{"kind":"permit_recovery"}
    }))
    .unwrap();
    use atlas_domain::{SpellDuration, SpellOrigin::PreviousCastingSource};
    assert_eq!(
        event.terms(PreviousCastingSource).duration,
        SpellDuration::OneCast
    );
    event.duration = None;
    assert_eq!(
        event.terms(PreviousCastingSource).duration,
        SpellDuration::UntilPreparation
    );
}

pub(super) fn summoning_slots() -> [SpellContribution; 2] {
    [
        ("summoner/level-6/master-summoner", 6),
        ("summoner/level-20/legendary-summoner", 20),
    ]
    .map(|(path, level)| {
        let rows = pinned_feat_rules(path, level);
        let [(rule, atlas_domain::OutcomeTrigger::DailyPreparations)] = &rows[..] else {
            panic!("expected one daily preparation benefit for {path}: {rows:?}")
        };
        *rule
    })
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn master_summoner_exchanges_slots_and_legendary_only_increases_cast_rank() {
    let [exchange, cast] = summoning_slots();
    for rule in [exchange, cast] {
        assert_eq!(rule.trigger, Trigger::DailyPreparations);
    }
    assert_eq!(exchange.operation, Op::SplitSummoningSlot { output: 2 });
    assert_eq!(
        cast.operation,
        Op::HeightenSummoningSlot {
            slot_rank: Rank::Exact { rank: 9 },
            cast_rank: Rank::Exact { rank: 10 }
        }
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn spell_mastery_prepares_the_same_four_choices_in_restricted_slots() {
    use atlas_domain::{OutcomeTrigger as When, SpellAmount, SpellOrigin, SpellPool};
    let rows = pinned_feat_rules("wizard/level-20/spell-mastery", 20);
    assert_eq!(rows.len(), 4);
    let benefit = |change, trigger, timing| {
        let (rule, when) = rows
            .iter()
            .find(|(rule, _)| rule.operation.change() == change && rule.trigger == trigger)
            .unwrap();
        assert_eq!(*when, timing);
        assert_eq!(
            rule.origin,
            SpellOrigin::Class {
                tradition: SpellTradition::Arcane
            }
        );
        *rule
    };
    let choice = benefit(Change::Preparation, Trigger::Acquisition, When::Acquisition);
    assert!(matches!(
        choice.operation,
        Op::ChoosePreparation {
            pool: SpellPool::Spellbook,
            count: 4,
            learned_rank: Rank::Through { maximum: 9 },
            limit: atlas_domain::PreparationTerms::DistinctRanks,
            ..
        }
    ));
    assert!(choice.pick().is_none());
    let prepared = benefit(
        Change::Preparation,
        Trigger::DailyPreparations,
        When::DailyPreparations,
    );
    let slots = benefit(Change::Capacity, Trigger::Acquisition, When::Acquisition);
    assert!(matches!(
        prepared.operation,
        Op::Preparation {
            pool: SpellPool::ChosenSource,
            amount: SpellAmount::Total { count: 4 },
            limit: atlas_domain::PreparationTerms::SelectedSpells,
            ..
        }
    ));
    assert_eq!(
        slots.operation,
        Op::AdditionalSlots {
            pool: SpellPool::ChosenSource,
            count: 4,
            slot_rank: Rank::Printed,
            limit: atlas_domain::CapacityTerms::SelectedSpells
        }
    );
    for rule in [prepared, slots] {
        assert_eq!(rule.operation.picks(), None);
    }
    let swap = benefit(
        Change::Swap,
        Trigger::RetrainingDays { days: 7 },
        When::Event,
    );

    assert!(matches!(
        swap.operation,
        Op::Swap {
            pool: SpellPool::ChosenSource,
            limit: atlas_domain::SwapTerms::DistinctRanks,
            ..
        }
    ));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn learning_restricts_failed_retries_without_awarding_the_spell_on_attempt() {
    let record = crate::progression::tests::record(
        "actionspf2e",
        serde_json::json!({"_id":"Q5iIYCFdqJFM31GW","name":"Learn a Spell","type":"action","system":{}}),
    );
    let mut grants = Vec::new();
    pinned().benefits(&record, None, &mut grants, &mut Vec::new());
    let rows = stages(grants);
    assert_eq!(rows.len(), 2);
    let attempt = terms(&rows[0].0);
    let success = terms(&rows[1].0);
    assert_eq!(attempt.operation.change(), Change::LearnPermission);
    assert!(matches!(
        attempt.operation,
        Op::LearnPermission {
            limit: atlas_domain::LearnPermissionTerms::RetryAfterLevelGain,
            ..
        }
    ));
    assert_eq!(success.operation.change(), Change::Learned);
    assert_eq!(success.trigger, Trigger::LearningSuccess);
    assert!(matches!(
        success.operation,
        Op::Learned {
            limit: atlas_domain::LearnedTerms::SuccessfulCheckAndInstruction,
            ..
        }
    ));
}

fn prepared_rules(feature: &str) -> Vec<Effect> {
    let record = crate::progression::tests::record(
        "classfeatures",
        serde_json::json!({"_id":feature.split_once(':').unwrap().1,"name":"Spellcasting","type":"feat","system":{"level":{"value":1}}}),
    );
    let mut schedule = table(feature);
    schedule.mode = CastingMode::Prepared;
    let mut grants = Vec::new();
    pinned().benefits(&record, Some(&schedule), &mut grants, &mut Vec::new());
    stages(grants)
        .into_iter()
        .map(|(stage, _)| stage.effect)
        .collect()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn prepared_access_and_learning_are_conjunctive_except_for_starting_dirge_choices() {
    use atlas_domain::SpellPool as Pool;
    let additions = prepared_rules("classfeatures:1qt9KS6pCqXK8NQd")
        .into_iter()
        .filter_map(|effect| effect.pick())
        .filter(|rule| rule.change == Change::Dirge)
        .collect::<Vec<_>>();
    assert_eq!(additions.len(), 21);
    assert!(
        additions[..2]
            .iter()
            .all(|rule| rule.trigger == Trigger::Acquisition && rule.pool == Pool::CommonOrAccess)
    );
    assert!(
        additions[2..]
            .iter()
            .all(|rule| rule.trigger == Trigger::Level
                && rule.pool == Pool::CommonOrAccessAndLearned)
    );
    for feature in [
        "classfeatures:AvNbdGSOTWNRgcxs",
        "classfeatures:b8pnRxGuNzG0buuh",
        "classfeatures:h825m7hd9qDO3369",
    ] {
        assert_eq!(
            prepared_rules(feature)
                .iter()
                .filter(|e| matches!(e, Effect::PrepareFromList))
                .count(),
            1
        );
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn witches_teach_the_familiar_without_also_learning_the_spell_themselves() {
    use atlas_domain::{SpellOrigin, SpellRecipient};
    let casting = prepared_rules("classfeatures:zT6QiTMxxj8JYoN9");
    assert!(
        casting
            .iter()
            .all(|effect| !matches!(effect,Effect::Contribution{rule} if rule.operation.change()==Change::Learned))
    );
    assert!(
        casting
            .iter()
            .filter_map(Effect::pick)
            .any(|rule| rule.change == Change::Familiar
                && rule.recipient == SpellRecipient::Familiar
                && rule.trigger == Trigger::Level)
    );
    let learning = prepared_rules("classfeatures:yksPhweBZYVCsE1A")
        .into_iter()
        .filter_map(|effect| {
            if let Effect::Contribution { rule } = effect {
                Some(rule)
            } else {
                None
            }
        })
        .filter(|rule| rule.operation.change() == Change::Learned)
        .collect::<Vec<_>>();
    assert_eq!(learning.len(), 2);
    assert!(
        learning
            .iter()
            .all(|rule| rule.recipient == SpellRecipient::Familiar
                && rule.origin == SpellOrigin::SelectedTradition
                && rule.trigger == Trigger::LearningSuccess)
    );
    assert!(learning.iter().any(|rule| matches!(
        rule.operation,
        Op::Learned {
            limit: atlas_domain::LearnedTerms::ConsumeWrittenSpell { minutes: 60 },
            ..
        }
    )));
    assert!(learning.iter().any(|rule| matches!(
        rule.operation,
        Op::Learned {
            limit: atlas_domain::LearnedTerms::OtherWitchFamiliar,
            ..
        }
    )));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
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
        pinned().benefits(&record, Some(&table(feature)), &mut grants, &mut Vec::new());
        let rows = stages(grants);
        for t in [
            SpellTradition::Arcane,
            SpellTradition::Divine,
            SpellTradition::Occult,
            SpellTradition::Primal,
        ] {
            let changes = rows
                .iter()
                .filter(|(stage, _)| stage.tradition == Some(t))
                .filter_map(|(stage, _)| match stage.effect {
                    Effect::SwapOnLearning { protected } => {
                        Some((Trigger::LevelWithLearning, protected))
                    }
                    Effect::RetrainRepertoire { protected } => {
                        Some((Trigger::Retraining, protected))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                changes,
                [
                    (Trigger::LevelWithLearning, Some(origin)),
                    (Trigger::Retraining, Some(origin))
                ]
            );
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn gifts_keep_the_learning_rank_separate_from_the_printed_rank() {
    let nymph = pinned()
        .source(&key("classfeatures:5Wxjghw7lHuCxjZz"))
        .unwrap();
    let (gift, _) = nymph.member(&key("spells-srd:b515AZlB0sridKSq")).unwrap();
    assert!(matches!(
        gift,
        B::RepertoireEntry {
            grant: Entry::Gift,
            learned_rank: Rank::Exact { rank: 2 },
            ..
        }
    ));
    assert_eq!(nymph.tradition, Some(SpellTradition::Primal));
    let phoenix = pinned()
        .source(&key("classfeatures:TWR1wbPJuCLnGdFZ"))
        .unwrap();
    let (cleanse, level) = phoenix.member(&key("spells-srd:SUKaxVZW2TlM8lu0")).unwrap();
    let B::RepertoireEntry {
        listed_rank,
        learned_rank,
        ..
    } = cleanse
    else {
        panic!()
    };
    assert_eq!(
        (listed_rank, learned_rank, level),
        (Rank::Exact { rank: 2 }, Rank::Exact { rank: 4 }, Some(7))
    );
    let flames = pinned()
        .source(&key("classfeatures:GTSvbFb36InvuH0w"))
        .unwrap();
    let (gift, _) = flames.member(&key("spells-srd:sxQZ6yqTn0czJxVd")).unwrap();
    assert!(matches!(
        gift,
        B::RepertoireEntry {
            grant: Entry::MysteryGift,
            learned_rank: Rank::Exact { rank: 3 },
            ..
        }
    ));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_order_magic_uses_explored_orders_once_each() {
    use crate::progression::{
        RuleInputs, awards::attach_receipts, decisions::Decisions, tests::record,
    };
    use sha2::{Digest, Sha256};
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut prep = pinned().clone();
    prep.order_explorer = None;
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
    let selection = prep.selection(magic.key(), &tempest.receipt).unwrap();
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
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn school_options_share_the_same_pick_as_the_feats_direct_options() {
    let base = key("feats-srd:Af7vcTToxetHThj4");
    let upgrade = key("feats-srd:UTgVD8LwSjFVMlqc");
    let original = pinned().source(&base).unwrap();
    let extra = pinned().source(&upgrade).unwrap();
    assert_eq!(original.resolved.spells.len(), 74);
    assert_eq!(extra.resolved.spells.len(), 85);
    assert!(
        original
            .resolved
            .spells
            .iter()
            .all(|k| extra.resolved.spells.contains(k))
    );
    let shared = key("spells-srd:0jadeyQIItIuRgeH");
    assert_eq!(extra.resolved.indirect[&shared].len(), 2);
    assert!(original.member(&shared).is_none());
    for spell in &extra.resolved.spells {
        let (rule, level) = extra.member(spell).unwrap();
        assert_eq!(
            rule.choice_terms(),
            Some((
                atlas_domain::SpellPool::Named,
                Rank::Unspecified,
                sources::choose(1)
            ))
        );
        assert!(matches!(
            rule,
            B::Innate {
                cast_rank: Rank::HalfLevelUp,
                ..
            }
        ));
        assert_eq!(level, Some(14));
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
        let prep = pinned();
        let (mut grants, mut unresolved) = prep.grants(&record);
        prep.benefits(&record, None, &mut grants, &mut unresolved);
        assert!(unresolved.is_empty());
        stages(grants)
    };
    let archer = read("archetype/eldritch-archer/eldritch-archer-dedication");
    assert_eq!(archer.len(), 4);
    for (stage, condition) in archer {
        let rule = stage.effect.pick().unwrap();
        assert_eq!(rule.trigger, Trigger::WithoutSlotCasting);
        assert_eq!(rule.filter, atlas_domain::SpellListFilter::SpellAttack);
        assert!(condition.is_some());
    }
    let gunner = read("archetype/beast-gunner/level-6/beast-gunner-dedication");
    for t in [SpellTradition::Arcane, SpellTradition::Primal] {
        let rows = gunner
            .iter()
            .filter(|(s, _)| s.tradition == Some(t))
            .map(|(s, c)| {
                assert!(c.is_some());
                s.effect.pick().unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|r| r.trigger == Trigger::Acquisition
            && r.filter == atlas_domain::SpellListFilter::SpellAttack));
        for change in [Change::Preparation, Change::Repertoire] {
            assert!(rows.iter().any(|r| r.trigger == Trigger::PriorSlotCasting
                && r.change == change
                && r.filter == atlas_domain::SpellListFilter::Ordinary
                && r.count == 1));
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
        if let Effect::Contribution { rule } = s.effect {
            match s.mode.unwrap() {
                CastingMode::Prepared => {
                    assert_eq!(rule.operation.change(), Change::Capacity);
                    assert!(matches!(
                        rule.operation,
                        Op::AdditionalSlots {
                            slot_rank: Rank::Cantrip,
                            ..
                        }
                    ));
                }
                CastingMode::Repertoire => {
                    assert_eq!(rule.operation.change(), Change::Repertoire);
                    assert_eq!(rule.operation.picks(), Some(2));
                }
            }
        } else {
            panic!("expected a typed cantrip award");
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
        let (grants, unresolved) = pinned().grants(&record);
        assert!(unresolved.is_empty());
        stages(grants)
    };
    let prophet = read("prophet-of-kalistrade/prophet-of-kalistrade-dedication");
    assert_eq!(prophet.len(), 1);
    let rule = prophet[0].0.effect.pick().unwrap();
    assert_eq!(rule.trigger, Trigger::WithoutSlotCasting);
    assert_eq!(rule.pool, Pool::Common);
    assert_eq!(rule.learned_rank, Rank::Cantrip);
    assert_eq!(rule.count, 2);
    assert_eq!(rule.filter, atlas_domain::SpellListFilter::Ordinary);
    assert!(prophet[0].1.is_some());
    let named = pinned().source(&key("feats-srd:OGCb4N1RL0w6JkR8")).unwrap();
    for target in ["spells-srd:Qw3fnUlaUbnn7ipC", "spells-srd:OhD2Z6rIGGD5ocZA"] {
        let (choice, _) = named.member(&key(target)).unwrap();
        assert!(matches!(
            choice,
            B::RepertoireEntry {
                trigger: Trigger::WithoutSlotCasting,
                ..
            }
        ));
        assert_eq!(
            choice.choice_terms(),
            Some((Pool::Named, Rank::Cantrip, sources::choose(1)))
        );
    }
    let bloodrager = read("bloodrager/bloodrager-dedication");
    assert_eq!(bloodrager.len(), 2);
    for (spell, _) in bloodrager {
        let rule = spell.effect.pick().unwrap();
        assert_eq!(rule.trigger, Trigger::Acquisition);
        assert_eq!(rule.learned_rank, Rank::Cantrip);
        assert_eq!(rule.pool, Pool::CommonOrAccess);
        assert_eq!(rule.count, 2);
        assert_eq!(
            rule.filter,
            atlas_domain::SpellListFilter::MinimumSpellAttacks { count: 1 }
        );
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
            let rule = spell.effect.pick().unwrap();
            assert!(guard.is_some());
            assert_eq!(rule.filter, atlas_domain::SpellListFilter::Ordinary);
            assert_eq!(rule.pool, Pool::CommonOrAccess);
            assert_eq!(rule.learned_rank, Rank::Cantrip);
            assert_eq!(rule.count, 1);
            branches.push((
                rule.trigger,
                rule.change,
                match spell.effect {
                    Effect::Contribution { rule } => rule.origin,
                    Effect::RepertoireAdditions { .. } => SpellOrigin::Archetype {
                        tradition: spell.tradition.unwrap(),
                    },
                    _ => panic!(),
                },
                spell.mode.unwrap(),
            ));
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

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn preparation_and_repertoire_alternatives_keep_their_casting_modes() {
    for (pack, path) in [
        (
            "familiar-abilities",
            "familiar-abilities/cantrip-connection",
        ),
        (
            "feats-srd",
            "feats/archetype/midnight-illusionist/level-2/midnight-illusionist-dedication",
        ),
    ] {
        let rows = stages(pinned_grants(pack, path));
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows.iter()
                .filter(|(s, _)| s.mode == Some(CastingMode::Prepared))
                .count(),
            1
        );
        for (stage, _) in rows {
            let op = terms(&stage).operation;
            match op {
                Op::Preparation { .. } => assert_eq!(stage.mode, Some(CastingMode::Prepared)),
                Op::LearnPermission { .. } if pack == "feats-srd" => {
                    assert_eq!(stage.mode, Some(CastingMode::Repertoire))
                }
                Op::ChooseRepertoire {
                    learned_rank: Rank::Cantrip,
                    limit: atlas_domain::RepertoireTerms::RetrainingOnly,
                    ..
                } if pack == "familiar-abilities" => {
                    assert_eq!(stage.mode, Some(CastingMode::Repertoire));
                    assert_eq!(op.picks(), Some(1));
                }
                _ => panic!("unexpected {op:?} on {path}"),
            }
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn speaker_spells_use_the_same_permanent_answer_across_providers() {
    let prep = pinned();
    for (owner, split, count, picks) in [
        ("feats-srd:gVCP5lZEWviHMGdV", 1, 2, None),
        ("feats-srd:J7j6sSIdkwMwoZTx", 2, 4, None),
        ("feats-srd:Ekk2iEYMAXYT3EK2", 4, 6, Some(1)),
    ] {
        let owner = key(owner);
        let row = prep.source(&owner).unwrap();
        let dependencies = prep.dependencies(row);
        let [SpellDependency::PriorSelection { flag, members }] = dependencies.as_slice() else {
            panic!("missing speaker prompt")
        };
        assert_eq!(flag, "centaur-speaker");
        assert_eq!(members.len(), count);
        for (i, target) in row.resolved.spells.iter().enumerate() {
            let (branch, tradition) = if i < split {
                ("faithspeaker", SpellTradition::Divine)
            } else {
                ("greenspeaker", SpellTradition::Primal)
            };
            assert_eq!(members[target], branch);
            assert_eq!(row.member_tradition(target), Some(tradition));
            assert_eq!(
                row.member(target)
                    .unwrap()
                    .0
                    .choice_terms()
                    .map(|(_, _, m)| match m {
                        atlas_domain::SpellAmount::Choose { maximum, .. } => maximum,
                        _ => panic!(),
                    }),
                picks
            );
        }
    }
}

#[test]
#[ignore = "requires the pinned source"]
fn list_offers_and_preparation_exchanges_preserve_their_restrictions() {
    use atlas_domain::{PreparedSource, SpellRecipient};
    let offers = stages(pinned_grants(
        "feats-srd",
        "feats/archetype/godling/assume-godhood",
    ));
    let [(offer, _)] = offers.as_slice() else {
        panic!("one offer to followers")
    };
    let rule = terms(offer);
    assert_eq!(rule.recipient, SpellRecipient::Follower);
    assert_eq!(rule.operation.picks(), Some(3));
    assert_eq!(
        rule.operation,
        Op::OfferFromOtherLists {
            excluded_list: SpellTradition::Divine,
            first_rank: 1,
            middle_minimum: 2,
            middle_maximum: 3
        }
    );
    let boon = stages(pinned_grants(
        "boons-and-curses",
        "boons-and-curses/nethys-major-boon",
    ));
    assert_eq!(boon.len(), 2);
    for mode in [CastingMode::Prepared, CastingMode::Repertoire] {
        let (branch, _) = boon.iter().find(|(b, _)| b.mode == Some(mode)).unwrap();
        assert_eq!(terms(branch).trigger, Trigger::ConcentrateAction);
        assert!(matches!(
            (mode, terms(branch).operation),
            (CastingMode::Prepared, Op::Substitution { .. })
                | (CastingMode::Repertoire, Op::Swap { .. })
        ));
    }
    let summon = stages(pinned_grants(
        "feats-srd",
        "feats/class/witch/level-4/rites-of-convocation",
    ));
    let [(exchange, _)] = summon.as_slice() else {
        panic!("one open choice")
    };
    assert_eq!(exchange.affected_spell, None);
    assert_eq!(
        terms(exchange).trigger,
        Trigger::Substitution { minutes: 10 }
    );
    assert_eq!(
        terms(exchange).operation,
        Op::ReplacePrepared {
            source: PreparedSource::WitchSummon
        }
    );
    assert_eq!(terms(exchange).operation.picks(), Some(1));
    let rites = stages(pinned_grants(
        "feats-srd",
        "feats/class/witch/level-14/rites-of-transfiguration",
    ));
    let [(rite, _)] = rites.as_slice() else {
        panic!("one exchange")
    };
    assert_eq!(
        rite.affected_spell,
        Some(key("spells-srd:dN8QBNuTiaBHCKUe"))
    );
    assert_eq!(terms(rite).trigger, Trigger::Substitution { minutes: 10 });
    assert_eq!(
        terms(rite).operation,
        Op::ReplacePrepared {
            source: PreparedSource::WitchSlot { minimum_rank: 6 }
        }
    );
}
