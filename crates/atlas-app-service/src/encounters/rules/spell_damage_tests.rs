use super::super::conditions::ConditionRule;
use super::numerical_tests::{condition, participant};
use crate::presentation::spell_context::{RankContext, SpellRank, SpellResolution};
use atlas_local_state::ParticipantVariant;
use atlas_record::source_record::{ItemSourceView, SourceNodeView};
use serde_json::json;

fn source(
    apply_mod: serde_json::Value,
    formula: &str,
    ability: Option<i64>,
) -> atlas_record::source_record::SourceBackedRecord {
    let mut value = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","system":{"details":{"level":{"value":4}},"attributes":{"adjustment":null},"abilities":{}},"items":[
        {"_id":"bbbbbbbbbbbbbbbb","type":"spellcastingEntry","name":"Strength magic","system":{"ability":{"value":"str"},"spelldc":{"value":12,"dc":22}}},
        {"_id":"cccccccccccccccc","type":"spell","name":"Bolt","system":{"level":{"value":1},"location":{"value":"bbbbbbbbbbbbbbbb"},"traits":{"value":["attack"]},"ritual":null,"damage":{"first":{"formula":formula,"applyMod":apply_mod,"type":"fire","kinds":["damage"],"category":null}}}}
    ]});
    if let Some(value_mod) = ability {
        value["system"]["abilities"]["str"] = json!({"mod":value_mod});
    }
    atlas_search::test_support::record("actors", "Actor", value).record
}
#[test]
fn spell_ability_and_variant_apply_without_enfeebled_damage_penalty() {
    let source = source(json!(true), "1d6", Some(5));
    let baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
    let mut participant = participant();
    participant.participant_variant = ParticipantVariant::Elite;
    participant
        .conditions
        .push(condition(1, ConditionRule::Enfeebled, Some(2)));
    let projected = super::project_participant(&participant, &baseline, true, &[]);
    let damage = &projected
        .activities
        .iter()
        .find(|activity| activity.label == "Bolt")
        .unwrap()
        .damage[0];
    assert_eq!(damage.adjusted_formula.as_deref(), Some("(1d6)+9"));
    assert!(damage.unavailable_reason.is_none());
    assert_eq!(
        super::project_participant(&participant, &baseline, true, &[]),
        projected
    );
}
#[test]
fn missing_ability_or_unsupported_formula_never_produces_partial_total() {
    for (source, reason) in [
        (source(json!(true), "1d6", None), "Spellcasting ability"),
        (
            source(json!(true), "@actor.level+1d6", Some(5)),
            "damage formula",
        ),
    ] {
        let baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
        let projected = super::project_participant(&participant(), &baseline, true, &[]);
        let damage = &projected
            .activities
            .iter()
            .find(|activity| activity.label == "Bolt")
            .unwrap()
            .damage[0];
        assert!(
            damage
                .unavailable_reason
                .as_deref()
                .unwrap()
                .contains(reason)
        );
        assert!(damage.adjusted_formula.is_none());
    }
}
#[test]
fn false_apply_mod_does_not_require_an_ability() {
    let source = source(json!(false), "1d6", None);
    let baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
    let projected = super::project_participant(&participant(), &baseline, true, &[]);
    let damage = &projected
        .activities
        .iter()
        .find(|activity| activity.label == "Bolt")
        .unwrap()
        .damage[0];
    assert!(damage.unavailable_reason.is_none());
    assert!(damage.adjusted_formula.is_none());
}

#[test]
fn mixed_spell_damage_adjusts_after_heightening_and_preserves_healing_only() {
    use super::super::stat_block::DamageEffectKindView;

    let source = atlas_search::test_support::record("actors", "Actor", json!({
        "_id":"aaaaaaaaaaaaaaaa", "type":"npc", "name":"Healer",
        "system":{"details":{"level":{"value":4}},"attributes":{"adjustment":null}},
        "items":[
            {"_id":"bbbbbbbbbbbbbbbb","type":"spellcastingEntry","name":"Divine","system":{"ability":{"value":"wis"},"spelldc":{"value":12,"dc":22}}},
            {"_id":"cccccccccccccccc","type":"spell","name":"Heal","system":{
                "level":{"value":1},"location":{"value":"bbbbbbbbbbbbbbbb"},"traits":{"value":[]},"ritual":null,
                "damage":{"0":{"formula":"1d8","applyMod":false,"type":"vitality","kinds":["damage","healing"],"category":null},
                    "1":{"formula":"1d6","applyMod":false,"type":"untyped","kinds":["healing"],"category":null}},
                "heightening":{"type":"interval","interval":1,"damage":{"0":"1d8"}}
            }}
        ]
    })).record;
    let baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
    let spell = |block: &super::super::stat_block::StatBlockView| {
        block
            .activities
            .iter()
            .find(|activity| activity.label == "Heal")
            .unwrap()
            .clone()
    };
    let owners = spell(&baseline).navigation.owners;
    let mut actor = participant();
    for (rank, variant, expected) in [
        (1, ParticipantVariant::Elite, "(1d8)+4"),
        (2, ParticipantVariant::Elite, "(2d8)+4"),
        (2, ParticipantVariant::Weak, "(2d8)-4"),
    ] {
        actor.participant_variant = variant;
        let Some(SourceNodeView::Item(ItemSourceView::SpellSource(original))) =
            source.node_at(&owners)
        else {
            panic!("owned spell");
        };
        let resolution =
            SpellResolution::resolve(&source, original, Some(rank), RankContext::Authored).unwrap();
        let SpellRank::Selected {
            source: effective, ..
        } = resolution.rank
        else {
            panic!("effective spell");
        };
        let selected =
            super::authored_stat_baseline(&source, "fixture", Some((&owners, &effective))).unwrap();
        let projected = spell(&super::project_participant(&actor, &selected, true, &[]));
        assert_eq!(projected.damage[0].damage_id, "0");
        assert_eq!(projected.damage[0].effect_kind, DamageEffectKindView::Mixed);
        assert_eq!(
            projected.damage[0].adjusted_formula.as_deref(),
            Some(expected)
        );
        assert_eq!(projected.damage[1].damage_id, "1");
        assert_eq!(
            projected.damage[1].effect_kind,
            DamageEffectKindView::Healing
        );
        assert_eq!(projected.damage[1].adjusted_formula, None);
        assert_eq!(projected.damage[1].formula, "1d6");
        assert_eq!(projected.damage[1].unavailable_reason, None);
    }
}

#[test]
fn invalid_selected_rank_is_rejected_before_projecting_a_base_spell() {
    let source = source(json!(false), "1d6", Some(5));
    let baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
    let owners = &baseline
        .activities
        .iter()
        .find(|activity| activity.label == "Bolt")
        .unwrap()
        .navigation
        .owners;
    let Some(SourceNodeView::Item(ItemSourceView::SpellSource(original))) = source.node_at(owners)
    else {
        panic!("owned spell");
    };
    let error =
        SpellResolution::resolve(&source, original, Some(0), RankContext::Encounter(Some(4)))
            .err()
            .expect("invalid selected rank");
    assert_eq!(
        error.into_app_error().code,
        atlas_app_model::AppErrorCode::InvalidRequest
    );
}

#[test]
fn stupefied_changes_linked_checks_and_dcs_without_changing_untyped_damage() {
    for (ability, expected_damage) in [
        (None, Some("(1d6)+5")),
        (Some(json!({})), Some("(1d6)+5")),
        (Some(json!({"value":"cha"})), Some("(1d6)+5")),
        (Some(json!({"value":"int"})), Some("(1d6)+3")),
        (Some(json!({"value":""})), Some("(1d6)+5")),
        (Some(json!({"value":"invalid"})), None),
        (Some(json!({"value":null})), None),
        (Some(json!(null)), None),
    ] {
        let mut caster = json!({
            "_id":"aaaaaaaaaaaaaaaa", "type":"npc", "name":"Mental caster",
            "system":{"details":{"level":{"value":4}},"attributes":{"adjustment":null},"abilities":{"cha":{"mod":5},"int":{"mod":3}}},
            "items":[
                {"_id":"bbbbbbbbbbbbbbbb","type":"spellcastingEntry","name":"Magic","system":{"spelldc":{"value":12,"dc":22}}},
                {"_id":"cccccccccccccccc","type":"spell","name":"Bolt","system":{"level":{"value":1},"location":{"value":"bbbbbbbbbbbbbbbb"},"traits":{"value":["attack"]},"ritual":null,"damage":{"first":{"formula":"1d6","applyMod":true,"type":"fire","kinds":["damage"],"category":null}}}}
            ]
        });
        if let Some(ability) = ability {
            caster["items"][0]["system"]["ability"] = ability;
        }
        let source = atlas_search::test_support::record("actors", "Actor", caster).record;
        let mut baseline = super::authored_stat_baseline(&source, "fixture", None).unwrap();
        let mut p = participant();
        p.conditions = vec![condition(1, ConditionRule::Stupefied, Some(2))];
        let projected = super::project_participant(&p, &baseline, true, &[]);
        for activity in &projected.activities {
            if expected_damage.is_some() {
                assert!(activity.attack_unavailable.is_empty());
                assert!(activity.dc_unavailable.is_empty());
                assert_eq!(activity.rolls[0].adjusted_value.as_i64(), Some(10));
                assert_eq!(
                    activity
                        .difficulty_class
                        .as_ref()
                        .unwrap()
                        .adjusted_value
                        .as_i64(),
                    Some(20)
                );
            } else {
                assert!(!activity.attack_unavailable.is_empty());
                assert!(!activity.dc_unavailable.is_empty());
            }
        }
        let damage = &projected.activities[1].damage[0];
        assert_eq!(damage.adjusted_formula.as_deref(), expected_damage);
        assert_eq!(
            damage.unavailable_reason.is_none(),
            expected_damage.is_some()
        );

        p.conditions.clear();
        baseline.source_conditions =
            super::numerical_tests::uncertain_source(ConditionRule::Stupefied, Some(2));
        let projected = super::project_participant(&p, &baseline, true, &[]);
        let damage = &projected.activities[1].damage[0];
        assert_eq!(damage.adjusted_formula.as_deref(), expected_damage);
        assert_eq!(
            damage.unavailable_reason.is_none(),
            expected_damage.is_some()
        );
    }
}
