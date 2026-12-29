use super::*;
use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
use atlas_search::test_support::{open_source_fixture, prepare_source_fixture, record};
use serde_json::json;

fn actor(p: &RecordPresentationView) -> &ActorPresentationView {
    let RecordBodyView::Creature(a) = &p.body else {
        panic!("creature");
    };
    a
}

#[test]
fn optional_spell_structures_distinguish_missing_leaf_from_unavailable_system() {
    for (system, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!(42)), QueryFieldState::Invalid),
        (Some(json!({})), QueryFieldState::NotApplicable),
        (
            Some(json!({"heightening":null,"overlays":null})),
            QueryFieldState::Null,
        ),
        (
            Some(json!({"heightening":42,"overlays":42})),
            QueryFieldState::Invalid,
        ),
    ] {
        let mut value = json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell"});
        if let Some(system) = system {
            value["system"] = system;
        }
        let input = record("spells", "Item", value);
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        assert_eq!(spell.heightening.state, expected);
        assert_eq!(spell.forms.state, expected);
        if expected == QueryFieldState::NotApplicable {
            assert!(matches!(
                source.system.as_value().unwrap().heightening,
                atlas_foundry_model::SourcePresence::Missing
            ));
            assert!(matches!(
                source.system.as_value().unwrap().overlays,
                atlas_foundry_model::SourcePresence::Missing
            ));
        }
    }
}

#[test]
fn equipment_reference_facts_preserve_source_dice_zero_and_table_meaning() {
    let project = |kind: &str, system: serde_json::Value| {
        let input = record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":kind,"system":system}),
        );
        let SourceNodeView::Item(item) =
            SourceQueryView::new(input.record.source(), "items", "").source
        else {
            panic!("item")
        };
        physical(item)
    };
    let weapon = project(
        "weapon",
        json!({"damage":{"dice":1,"die":"d8","damageType":"slashing"},"range":null,"maxRange":60,"reload":{"value":null},"splashDamage":{"value":null},"runes":{"potency":0,"striking":0,"property":[]}}),
    );
    let Some(PhysicalDetailsView::Weapon(w)) = weapon.details else {
        panic!("weapon")
    };
    let d = w.damage.value.unwrap();
    assert_eq!(d.dice.value.unwrap().as_i64(), Some(1));
    assert_eq!(d.die.value.as_deref(), Some("d8"));
    assert_eq!(
        d.damage_type.value.as_ref().map(|v| v.value.as_str()),
        Some("slashing")
    );
    assert_eq!(d.modifier.state, QueryFieldState::Missing);
    assert_eq!(w.range_increment.state, QueryFieldState::NotApplicable);
    assert_eq!(w.maximum_range.value, Some(60.into()));
    assert_eq!(w.reload.state, QueryFieldState::NotApplicable);
    assert_eq!(w.splash_damage.state, QueryFieldState::NotApplicable);
    let armor = project(
        "armor",
        json!({"acBonus":6,"dexCap":0,"checkPenalty":-3,"speedPenalty":-10,"strength":null}),
    );
    let Some(PhysicalDetailsView::Armor(a)) = armor.details else {
        panic!("armor")
    };
    assert_eq!(a.dex_cap.value.unwrap().as_i64(), Some(0));
    assert_eq!(a.check_penalty.value.unwrap().as_i64(), Some(-3));
    assert_eq!(a.strength.state, QueryFieldState::NotApplicable);
    let weapon = project("weapon", json!({"reload":null}));
    let Some(PhysicalDetailsView::Weapon(w)) = weapon.details else {
        panic!("weapon")
    };
    assert_eq!(w.reload.state, QueryFieldState::Null);
    assert_eq!(w.range_increment.state, QueryFieldState::Missing);
    for (table_hardness, expected) in [(5, true), (9, false)] {
        let html = format!(
            "<p>Keep the complete rule.</p><table><tr><th>Hardness</th><th>HP</th><th>BT</th></tr><tr><td>{table_hardness}</td><td>20</td><td>13</td></tr></table>"
        );
        let shield = project(
            "shield",
            json!({"acBonus":2,"hardness":5,"hp":{"max":20,"value":14},"description":{"value":html}}),
        );
        let Some(PhysicalDetailsView::Shield(s)) = shield.details else {
            panic!("shield")
        };
        assert_eq!(s.durability_in_table, expected);
        assert_eq!(s.hit_points.value.unwrap().as_i64(), Some(20));
        assert_eq!(s.ac_bonus.value.unwrap().as_i64(), Some(2));
        // BT13 is authored, not replaced with half HP; no BT calculation exists here.
    }
    let kit = project(
        "kit",
        json!({"price":{"value":{"sp":15}},"items":{"first":{"name":"Rope","quantity":2,"items":null}}}),
    );
    assert_eq!(
        kit.price.value.unwrap().sp.value.unwrap().as_i64(),
        Some(15)
    );
    let Some(PhysicalDetailsView::Kit(k)) = kit.details else {
        panic!("kit")
    };
    let entries = k.items.value.unwrap();
    assert_eq!(
        entries[0].quantity.value.as_ref().unwrap(),
        &serde_json::Number::from(2)
    );
    assert_eq!(entries[0].items.state, QueryFieldState::Null);
    let unavailable = project("weapon", json!(null));
    let Some(PhysicalDetailsView::Weapon(w)) = unavailable.details else {
        panic!("weapon")
    };
    assert_eq!(w.damage.state, QueryFieldState::Null);
}

#[test]
fn physical_prices_preserve_parent_and_currency_availability_without_mutating_source() {
    for (price, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!(42)), QueryFieldState::Invalid),
        (Some(json!({"value":null})), QueryFieldState::Null),
        (Some(json!({"value":42})), QueryFieldState::Invalid),
        (
            Some(json!({"value":{"gp":0,"sp":null,"cp":"bad"}})),
            QueryFieldState::Value,
        ),
        (Some(json!({"value":{}})), QueryFieldState::Value),
    ] {
        let mut system = json!({"level":{"value":0}});
        if let Some(price) = price {
            system["price"] = price;
        }
        let input = record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"equipment","system":system}),
        );
        let node = SourceQueryView::new(input.record.source(), "items", "").source;
        let SourceNodeView::Item(item) = node else {
            panic!("item")
        };
        let authored = item.physical_price();
        let physical = physical(item);
        assert_eq!(physical.price.state, expected);
        assert_eq!(
            physical.price.state,
            field_state(authored.and_then(|p| (&p.value).into()).availability())
        );
        if let Some(price) = physical.price.value {
            assert_eq!(price.pp.state, QueryFieldState::Missing);
            if system["price"]["value"].get("gp").is_some() {
                assert_eq!(price.gp.value, Some(0.into()));
                assert_eq!(price.sp.state, QueryFieldState::Null);
                assert_eq!(price.cp.state, QueryFieldState::Invalid);
                assert_eq!(
                    authored
                        .value()
                        .unwrap()
                        .value
                        .as_value()
                        .unwrap()
                        .gp
                        .as_value()
                        .and_then(|n| n.as_i64()),
                    Some(0)
                );
            } else {
                assert_eq!(price.gp.state, QueryFieldState::Missing);
            }
        }
    }
}

#[test]
fn classification_uses_typed_rank_and_level_including_zero_and_unavailable() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "items",
                        "Item",
                        json!({"_id":"aaaaaaaaaaaaaaaa","type":"equipment","name":"Zero Level","system":{"level":{"value":0}}}),
                    ),
                    record(
                        "spells",
                        "Item",
                        json!({"_id":"bbbbbbbbbbbbbbbb","type":"spell","name":"Unavailable Rank","system":{"level":{"value":null}}}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let zero = f.worker.record_detail("items:aaaaaaaaaaaaaaaa").unwrap();
    assert_eq!(zero.presentation.classification, "General Equipment 0");
    let unavailable = f.worker.record_detail("spells:bbbbbbbbbbbbbbbb").unwrap();
    assert_eq!(
        unavailable.presentation.classification,
        "Spell · rank unavailable"
    );
}

#[test]
fn optional_spell_baselines_omit_absent_or_blank_text_only_under_a_known_system() {
    for system in [
        json!({}),
        json!({"requirements":null,"cost":null,"location":null}),
        json!({"requirements":"","cost":{"value":""},"location":{"value":""}}),
        json!({"requirements":" \n\t ","cost":{"value":"\t "},"location":{"value":" \n"}}),
    ] {
        let authored_requirement = system
            .get("requirements")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let input = record(
            "spells",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","system":system}),
        );
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        assert!(spell.requirements.is_none());
        assert!(spell.cost.is_none());
        assert!(spell.casting_entry.is_none());
        assert_eq!(
            SourceFieldView::from(&source.system)
                .and_then(|s| (&s.requirements).into())
                .value()
                .map(String::as_str),
            authored_requirement.as_deref()
        );
    }
    for (system, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!(42)), QueryFieldState::Invalid),
        (
            Some(json!({"requirements":42,"cost":{"value":42},"location":{"value":42}})),
            QueryFieldState::Invalid,
        ),
    ] {
        let mut value = json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell"});
        if let Some(system) = system {
            value["system"] = system;
        }
        let input = record("spells", "Item", value);
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        for fact in [spell.requirements, spell.cost, spell.casting_entry] {
            let fact = fact.expect("unavailable parents and invalid fields remain explicit");
            assert_eq!(fact.state, expected);
        }
    }
    for value in ["0", "false", " 2 gp "] {
        let input = record(
            "spells",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","system":{"requirements":value,"cost":{"value":value},"location":{"value":value}}}),
        );
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        for fact in [spell.requirements, spell.cost, spell.casting_entry] {
            let fact = fact.expect("nonempty authored values remain explicit");
            assert_eq!(fact.state, QueryFieldState::Value);
            assert_eq!(fact.value.as_deref(), Some(value));
        }
    }
}

#[test]
fn baseline_spell_area_omits_only_explicit_null_under_a_known_system() {
    for (system, expected) in [
        (None, Some(QueryFieldState::Missing)),
        (Some(json!(null)), Some(QueryFieldState::Null)),
        (Some(json!(42)), Some(QueryFieldState::Invalid)),
        (Some(json!({})), Some(QueryFieldState::Missing)),
        (
            Some(
                json!({"area":null,"overlays":{"form":{"overlayType":"override","system":{"area":null}}}}),
            ),
            None,
        ),
        (Some(json!({"area":42})), Some(QueryFieldState::Invalid)),
        (
            Some(json!({"area":{"type":"emanation","value":30}})),
            Some(QueryFieldState::Value),
        ),
    ] {
        let mut value = json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell"});
        if let Some(system) = system {
            value["system"] = system;
        }
        let input = record("spells", "Item", value);
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        assert_eq!(spell.area.as_ref().map(|area| area.state), expected);
        if expected.is_none() {
            assert_eq!(
                SourceFieldView::from(&source.system)
                    .and_then(|system| (&system.area).into())
                    .availability(),
                atlas_record::source_record::FieldAvailability::Null
            );
            assert_eq!(
                spell.forms.value.as_ref().unwrap()[0]
                    .changes
                    .value
                    .as_ref()
                    .unwrap()
                    .area
                    .state,
                QueryFieldState::Null,
                "baseline no-area omission must not omit a form's explicit clear"
            );
        }
    }
}

#[test]
fn baseline_spell_defense_omits_only_explicit_null_under_a_known_system() {
    for (system, expected) in [
        (None, Some(QueryFieldState::Missing)),
        (Some(json!(null)), Some(QueryFieldState::Null)),
        (Some(json!(42)), Some(QueryFieldState::Invalid)),
        (Some(json!({})), Some(QueryFieldState::Missing)),
        (
            Some(
                json!({"defense":null,"overlays":{"form":{"overlayType":"override","system":{"defense":null}}}}),
            ),
            None,
        ),
        (Some(json!({"defense":42})), Some(QueryFieldState::Invalid)),
        (
            Some(json!({"defense":{"save":{"statistic":"reflex","basic":true}}})),
            Some(QueryFieldState::Value),
        ),
    ] {
        let mut value = json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell"});
        if let Some(system) = system {
            value["system"] = system;
        }
        let input = record("spells", "Item", value);
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        assert_eq!(
            spell.defense.as_ref().map(|defense| defense.state),
            expected
        );
        if expected.is_none() {
            assert_eq!(
                SourceFieldView::from(&source.system)
                    .and_then(|system| (&system.defense).into())
                    .availability(),
                atlas_record::source_record::FieldAvailability::Null
            );
            assert_eq!(
                spell.forms.value.as_ref().unwrap()[0]
                    .changes
                    .value
                    .as_ref()
                    .unwrap()
                    .defense
                    .state,
                QueryFieldState::Null,
                "baseline no-defense omission must not omit a form's explicit clear"
            );
        }
    }
}

#[test]
fn authored_action_costs_are_typed_without_guessing_from_prose() {
    for (time, glyph, label) in [
        ("1", Some(ActionGlyphView::OneAction), "1 action"),
        ("2", Some(ActionGlyphView::TwoActions), "2 actions"),
        ("3", Some(ActionGlyphView::ThreeActions), "3 actions"),
        (" Reaction ", Some(ActionGlyphView::Reaction), "reaction"),
        ("0", Some(ActionGlyphView::FreeAction), "free action"),
        ("1 to 3", None, "1 to 3 actions"),
        ("1 minute", None, "1 minute"),
        ("2 to 2 rounds", None, "2 to 2 rounds"),
    ] {
        let input = record(
            "spells",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","system":{"time":{"value":time}}}),
        );
        let SourceNodeView::Item(item @ ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let spell = spell::authored_spell(source);
        assert_eq!(spell.cast, item_action_cost(item));
        assert_eq!(
            spell.cast.value,
            Some(ActionCostView {
                glyph,
                label: label.into()
            })
        );
        assert!(item_usage(item).is_none());
    }
    for (kind, count, glyph, state) in [
        (
            "action",
            json!(1),
            Some(ActionGlyphView::OneAction),
            QueryFieldState::Value,
        ),
        (
            "action",
            json!(2),
            Some(ActionGlyphView::TwoActions),
            QueryFieldState::Value,
        ),
        (
            "action",
            json!(3),
            Some(ActionGlyphView::ThreeActions),
            QueryFieldState::Value,
        ),
        ("action", json!(4), None, QueryFieldState::Invalid),
        (
            "action",
            json!(1.0),
            Some(ActionGlyphView::OneAction),
            QueryFieldState::Value,
        ),
        ("action", json!(null), None, QueryFieldState::Null),
        ("action", json!("bad"), None, QueryFieldState::Invalid),
        (
            "free",
            json!(null),
            Some(ActionGlyphView::FreeAction),
            QueryFieldState::Value,
        ),
        (
            "reaction",
            json!(null),
            Some(ActionGlyphView::Reaction),
            QueryFieldState::Value,
        ),
        ("passive", json!(null), None, QueryFieldState::Value),
    ] {
        let input = record(
            "actions",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"action","system":{"actionType":{"value":kind},"actions":{"value":count}}}),
        );
        let SourceNodeView::Item(item) =
            SourceQueryView::new(input.record.source(), "actions", "").source
        else {
            panic!("item")
        };
        let cost = item_action_cost(item);
        assert_eq!(cost.state, state);
        assert_eq!(cost.value.as_ref().and_then(|v| v.glyph), glyph);
        if kind == "passive" {
            assert_eq!(cost.value.unwrap().label, "passive");
        }
    }
    for (system, state) in [
        (json!({}), QueryFieldState::Missing),
        (json!({"actionType":null}), QueryFieldState::Null),
        (
            json!({"actionType":{"value":"bad"}}),
            QueryFieldState::Invalid,
        ),
    ] {
        let input = record(
            "actions",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"action","system":system}),
        );
        let SourceNodeView::Item(item) =
            SourceQueryView::new(input.record.source(), "actions", "").source
        else {
            panic!("item")
        };
        assert_eq!(item_action_cost(item).state, state);
    }
}
#[test]
fn actor_collection_availability_is_independent_of_zero_and_empty() {
    for (items, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!([])), QueryFieldState::Value),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!(17)), QueryFieldState::Invalid),
    ] {
        let mut source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"skills":{},"abilities":null,"attributes":{"speed":{"value":0,"otherSpeeds":[]}}}});
        if let Some(items) = items {
            source["items"] = items;
        }
        let input = record("actors", "Actor", source);
        let node = SourceQueryView::new(input.record.source(), "actors", "").source;
        let a = actor::authored_actor(&input.record, node, "fixture", None);
        assert_eq!(a.activities.state, expected);
        assert_eq!(a.skills.state, QueryFieldState::Value);
        assert!(a.skills.value.unwrap().is_empty());
        assert_eq!(a.abilities.state, QueryFieldState::Null);
        assert_eq!(a.land_speed.value, Some(0.into()));
        assert_eq!(a.movement.value, Some(vec![]));
    }
}
#[test]
fn creature_land_speed_omits_an_explicit_null_leaf_in_the_reader() {
    for (speed, expected) in [
        (
            json!({"value":null,"otherSpeeds":[{"type":"fly","value":60}]}),
            QueryFieldState::NotApplicable,
        ),
        (
            json!({"value":null,"otherSpeeds":[]}),
            QueryFieldState::NotApplicable,
        ),
        (json!({"value":0,"otherSpeeds":[]}), QueryFieldState::Value),
        (json!(null), QueryFieldState::Null),
        (json!({"otherSpeeds":[]}), QueryFieldState::Missing),
        (json!({"value":"unknown"}), QueryFieldState::Invalid),
    ] {
        let input = record(
            "actors",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":{"speed":speed}}}),
        );
        let node = SourceQueryView::new(input.record.source(), "actors", "").source;
        let actor = actor::authored_actor(&input.record, node, "fixture", None);
        assert_eq!(actor.land_speed.state, expected, "{speed}");
        assert_eq!(
            actor.land_speed.value.as_ref(),
            speed.get("value").and_then(serde_json::Value::as_number),
            "{speed}"
        );
    }
}

#[test]
fn custom_iwr_qualifiers_use_the_authored_label_without_evaluating_predicates() {
    let input = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":{"immunities":[{"type":"fire","exceptions":[{"label":"silver weapons","definition":["damage:material:silver"]}]}],"weaknesses":[{"type":"cold","value":2,"exceptions":[{"label":"while sheltered","definition":["sheltered"]}]}],"resistances":[{"type":"all-damage","value":10,"exceptions":[{"label":"blessed silver","definition":["damage:material:silver","blessed"]}],"doubleVs":[{"label":"unholy fire","definition":["damage:type:fire","unholy"]}]}]}}}),
    );
    let node = SourceQueryView::new(input.record.source(), "actors", "").source;
    let a = actor::authored_actor(&input.record, node, "fixture", None);
    assert_eq!(
        a.immunities.value.unwrap()[0].exceptions.value,
        Some(vec!["silver weapons".into()])
    );
    assert_eq!(
        a.weaknesses.value.unwrap()[0].exceptions.value,
        Some(vec!["while sheltered".into()])
    );
    let r = a.resistances.value.unwrap();
    assert_eq!(r[0].exceptions.value, Some(vec!["blessed silver".into()]));
    assert_eq!(r[0].double_against.value, Some(vec!["unholy fire".into()]));
}
#[test]
fn duplicate_casting_ids_preserve_ambiguous_authored_association() {
    let entry = json!({"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","name":"Same entry"});
    let input = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[entry.clone(),entry,{"_id":"ssssssssssssssss","type":"spell","system":{"location":{"value":"eeeeeeeeeeeeeeee"}}}]}),
    );
    let node = SourceQueryView::new(input.record.source(), "actors", "").source;
    let a = actor::authored_actor(&input.record, node, "fixture", None);
    let activity = &a.activities.value.unwrap()[2];
    assert_eq!(
        activity.association.value.as_deref(),
        Some("eeeeeeeeeeeeeeee")
    );
    assert!(activity.casting_entry.is_none());
}
#[test]
fn authored_iwr_preserves_qualifiers_zero_and_unavailable_members() {
    let input = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":{"hp":{"max":0},"immunities":[],"weaknesses":null,"resistances":[{"type":"all-damage","value":10,"exceptions":["force","ghost-touch","vitality"],"doubleVs":["non-magical"]},{"type":"cold","value":"broken"}]},"saves":{"will":{"value":0}}}}),
    );
    let node = SourceQueryView::new(input.record.source(), "actors", "").source;
    let a = actor::authored_actor(&input.record, node, "fixture", None);
    assert_eq!(a.maximum_hp.value, Some(0.into()));
    assert_eq!(a.saves.will.value, Some(0.into()));
    assert_eq!(a.saves.reflex.state, QueryFieldState::Missing);
    assert_eq!(a.immunities.value, Some(vec![]));
    assert_eq!(a.weaknesses.state, QueryFieldState::Null);
    let r = a.resistances.value.unwrap();
    assert_eq!(
        r[0].damage_type.value.as_ref().map(|v| v.value.as_str()),
        Some("all-damage")
    );
    assert_eq!(r[0].magnitude.value, Some(10.into()));
    assert_eq!(
        r[0].exceptions.value,
        Some(vec![
            "force".into(),
            "ghost-touch".into(),
            "vitality".into()
        ])
    );
    assert_eq!(r[0].double_against.value, Some(vec!["non-magical".into()]));
    assert_eq!(r[1].magnitude.state, QueryFieldState::Invalid);
}
#[test]
fn spells_preserve_authored_damage_forms_and_interval_without_evaluating() {
    let input = record(
        "spells",
        "Item",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Heal","type":"spell","system":{"level":{"value":1},"time":{"value":"1 to 3"},"range":{"value":"varies"},"traits":{"value":["healing","vitality"],"traditions":["divine","primal"]},"duration":{"value":"","sustained":false},"area":{"type":"emanation","value":30},"defense":{"save":{"statistic":"fortitude","basic":true}},"damage":{"main":{"formula":"1d8","type":"vitality","kinds":["damage","healing"],"category":null,"materials":[],"applyMod":false}},"heightening":{"type":"interval","interval":1,"damage":{"main":"1d8"}},"overlays":{"living":{"name":"Against living","overlayType":"override","sort":1,"system":{"heightening":{"damage":{"main":"1d8+8"}},"defense":null,"time":{"value":"2"},"traits":{"value":["healing"],"traditions":["divine"]}}}}}}),
    );
    let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
        SourceQueryView::new(input.record.source(), "spells", "").source
    else {
        panic!("spell");
    };
    let s = spell::authored_spell(source);
    assert_eq!(
        s.cast.value.as_ref().map(|v| v.label.as_str()),
        Some("1 to 3 actions")
    );
    assert_eq!(
        s.area
            .as_ref()
            .unwrap()
            .value
            .as_ref()
            .unwrap()
            .size
            .value
            .as_deref(),
        Some("30 feet")
    );
    assert_eq!(
        s.defense
            .as_ref()
            .unwrap()
            .value
            .as_ref()
            .unwrap()
            .basic
            .value,
        Some(true)
    );
    assert_eq!(s.sustained.value, Some(false));
    let damage = &s.damage.value.unwrap()[0];
    assert_eq!(damage.formula.value.as_deref(), Some("1d8"));
    assert_eq!(
        damage.damage_type.value.as_ref().map(|v| v.value.as_str()),
        Some("vitality")
    );
    assert_eq!(
        damage.kinds.value,
        Some(vec!["damage".into(), "healing".into()])
    );
    assert_eq!(damage.apply_modifier.value, Some(false));
    let SpellHeighteningView::Interval {
        interval, damage, ..
    } = s.heightening.value.unwrap()
    else {
        panic!("interval");
    };
    assert_eq!(interval.value, Some(1.into()));
    assert_eq!(
        damage.value.unwrap()[0].formula.value.as_deref(),
        Some("1d8")
    );
    let form = &s.forms.value.unwrap()[0];
    let changes = form.changes.value.as_ref().unwrap();
    assert_eq!(changes.defense.state, QueryFieldState::Null);
    assert_eq!(
        changes.cast.value.as_ref().map(|v| v.label.as_str()),
        Some("2 actions")
    );
    assert_eq!(changes.traits.value, Some(vec!["healing".into()]));
    assert_eq!(changes.range.state, QueryFieldState::Missing);
    assert_eq!(
        changes
            .heightening
            .value
            .as_ref()
            .unwrap()
            .damage
            .value
            .as_ref()
            .unwrap()[0]
            .formula
            .value
            .as_deref(),
        Some("1d8+8")
    );
    assert_eq!(
        changes.heightening.value.as_ref().unwrap().interval.state,
        QueryFieldState::Missing
    );
}
#[test]
fn fixed_heightening_keeps_rank_patch_and_invalid_enclosing_states() {
    let input = record(
        "spells",
        "Item",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","system":{"heightening":{"type":"fixed","levels":{"3":{"range":{"value":"120 feet"},"damage":{"main":{"formula":"4d6","type":"fire","category":null,"materials":[]}}},"5":null}}}}),
    );
    let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
        SourceQueryView::new(input.record.source(), "spells", "").source
    else {
        panic!("spell");
    };
    let s = spell::authored_spell(source);
    let SpellHeighteningView::Fixed { levels } = s.heightening.value.unwrap() else {
        panic!("fixed");
    };
    let levels = levels.value.unwrap();
    assert_eq!(levels.len(), 2);
    assert_eq!(levels[0].rank, 3);
    let changes = levels[0].changes.value.as_ref().unwrap();
    assert_eq!(changes.range.value.as_deref(), Some("120 feet"));
    assert_eq!(
        changes.damage.value.as_ref().unwrap()[0]
            .formula
            .value
            .as_deref(),
        Some("4d6")
    );
    assert_eq!(levels[1].changes.state, QueryFieldState::Null);
    let input = record(
        "spells",
        "Item",
        json!({"_id":"bbbbbbbbbbbbbbbb","type":"spell","system":17}),
    );
    let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
        SourceQueryView::new(input.record.source(), "spells", "").source
    else {
        panic!("spell");
    };
    let s = spell::authored_spell(source);
    assert_eq!(s.range.state, QueryFieldState::Invalid);
    assert_eq!(s.damage.state, QueryFieldState::Invalid);
    assert_eq!(s.rank.state, QueryFieldState::Invalid);
}
#[test]
fn selected_local_spell_and_casting_entry_keep_customization_and_typed_association() {
    let spell = json!({"_id":"ssssssssssssssss","type":"spell","name":"Local Fireball","system":{"level":{"value":3},"time":{"value":"2"},"location":{"value":"eeeeeeeeeeeeeeee","heightenedLevel":6},"range":{"value":"250 feet"},"damage":{"custom":{"formula":"12d6","type":"fire","category":null,"materials":[]}}}});
    let actor_source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","items":[{"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","name":"Arcane Prepared Spells","system":{"spelldc":{"dc":33,"value":23},"prepared":{"value":"prepared"},"tradition":{"value":"arcane"}}},spell]});
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        Ok(prepare_source_fixture(
            vec![record("actors", "Actor", actor_source.clone())],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let d = f.worker.record_detail("actors:aaaaaaaaaaaaaaaa").unwrap();
    let a = actor(&d.presentation);
    let local = &a.activities.value.as_ref().unwrap()[1];
    assert_eq!(
        local.casting_entry.as_ref().unwrap(),
        &a.activities.value.as_ref().unwrap()[0].navigation
    );
    assert_eq!(
        a.activities.value.as_ref().unwrap()[0].attack.value,
        Some(23.into())
    );
    assert_eq!(
        a.activities.value.as_ref().unwrap()[0]
            .difficulty_class
            .value,
        Some(33.into())
    );
    let selected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: local.navigation.record_key.clone(),
            owners: local.navigation.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: local.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    assert_eq!(selected.record.title, "Caster");
    assert_eq!(selected.presentation.identity.title, "Local Fireball");
    assert_eq!(selected.presentation.classification, "Spell 6");
    let RecordBodyView::Spell(s) = selected.presentation.body else {
        panic!("owned spell");
    };
    assert_eq!(s.authored_cast_rank.value, Some(6.into()));
    assert_eq!(
        s.damage.value.unwrap()[0].formula.value.as_deref(),
        Some("12d6")
    );
    let entry = &a.activities.value.as_ref().unwrap()[0];
    let selected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: entry.navigation.record_key.clone(),
            owners: entry.navigation.owners.clone(),
            fields: vec![],
            passage: None,
            source_fingerprint: entry.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    let RecordBodyView::Activity(entry) = selected.presentation.body else {
        panic!("owned casting entry");
    };
    assert_eq!(entry.attack.value, Some(23.into()));
    assert_eq!(entry.difficulty_class.value, Some(33.into()));
    assert_eq!(entry.preparation.value.as_deref(), Some("prepared"));
    assert_eq!(
        entry
            .casting_tradition
            .value
            .as_ref()
            .map(|v| v.value.as_str()),
        Some("arcane")
    );
    assert_eq!(selected.presentation.identity.kind_label, "Spellcasting");
    let context = entry.casting_context.unwrap();
    assert_eq!(context.parent_title, "Caster");
    assert!(context.parent.owners.is_empty());
    let members = context.spells.value.unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].title, "Local Fireball");
    assert_eq!(members[0].base_rank.value, Some(3.into()));
    assert_eq!(members[0].authored_cast_rank.value, Some(6.into()));
    assert_eq!(members[0].navigation, local.navigation);
    assert_eq!(
        members[0].damage.value.as_ref().unwrap()[0]
            .formula
            .value
            .as_deref(),
        Some("12d6")
    );
    assert!(
        a.activities.value.as_ref().unwrap()[0]
            .casting_context
            .is_none()
    );
}

#[test]
fn hazard_primary_defense_presence_requires_known_hp_and_ac_and_preserves_zero_saves() {
    for (system, state, presence) in [
        (
            json!({"attributes":{"hp":{"max":0},"ac":{"value":0}},"saves":{"will":{"value":0}}}),
            QueryFieldState::Value,
            Some(false),
        ),
        (
            json!({"attributes":{"hp":{"max":0},"ac":{"value":null}},"saves":{"will":{"value":0}}}),
            QueryFieldState::Value,
            Some(false),
        ),
        (
            json!({"attributes":{"hp":{"max":null},"ac":{"value":0}}}),
            QueryFieldState::Null,
            None,
        ),
        (
            json!({"attributes":{"hp":{"max":1},"ac":{"value":0}}}),
            QueryFieldState::Value,
            Some(true),
        ),
        (
            json!({"attributes":{"hp":{"max":0},"ac":{"value":14}}}),
            QueryFieldState::Value,
            Some(true),
        ),
        (
            json!({"attributes":{"hp":{"max":0}}}),
            QueryFieldState::Missing,
            None,
        ),
        (
            json!({"attributes":{"hp":{"max":0},"ac":null}}),
            QueryFieldState::Null,
            None,
        ),
        (
            json!({"attributes":{"hp":{"max":0},"ac":{"value":"broken"}}}),
            QueryFieldState::Invalid,
            None,
        ),
        (json!(null), QueryFieldState::Null, None),
    ] {
        let input = record(
            "hazards",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"hazard","system":system}),
        );
        let node = SourceQueryView::new(input.record.source(), "hazards", "").source;
        let defense = hazard_defense_block(node);
        assert_eq!(defense.state, state);
        assert_eq!(defense.value, presence);
        if presence == Some(false) {
            let authored = actor::authored_actor(&input.record, node, "fixture", None);
            assert_eq!(
                authored.armor_class.value,
                system["attributes"]["ac"]["value"].as_number().cloned(),
            );
            assert_eq!(authored.maximum_hp.value, Some(0.into()));
            assert_eq!(authored.saves.will.value, Some(0.into()));
        }
    }
}

#[test]
fn hazard_save_omission_requires_the_complete_known_zero_blank_detail_shape() {
    let baseline = json!({"attributes":{"hp":{"max":0},"ac":{"value":0}},"saves":{"fortitude":{"value":0,"saveDetail":""},"reflex":{"value":0,"saveDetail":" \n"},"will":{"value":0,"saveDetail":""}}});
    let mut cases = vec![(baseline.clone(), false)];
    for value in [json!(null), json!(42), json!("resistance to magic")] {
        let mut system = baseline.clone();
        system["saves"]["will"]["saveDetail"] = value;
        cases.push((system, true));
    }
    let mut system = baseline.clone();
    system["saves"]["will"]
        .as_object_mut()
        .unwrap()
        .remove("saveDetail");
    cases.push((system, true));
    for value in [json!(1), json!(null), json!("broken")] {
        let mut system = baseline.clone();
        system["saves"]["will"]["value"] = value;
        cases.push((system, true));
    }
    for value in [json!(1), json!(null)] {
        let mut system = baseline.clone();
        system["attributes"]["hp"]["max"] = value;
        cases.push((system, true));
    }
    let mut no_saves = baseline.clone();
    for save in ["fortitude", "reflex", "will"] {
        no_saves["saves"][save]["value"] = json!(null);
    }
    cases.push((no_saves, false));
    for (system, expected) in cases {
        let input = record(
            "hazards",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"hazard","system":system}),
        );
        let node = SourceQueryView::new(input.record.source(), "hazards", "").source;
        assert_eq!(hazard_show_saves(node), expected);
        let actor = actor::authored_actor(&input.record, node, "fixture", None);
        for (name, fact) in [
            ("fortitude", actor.saves.fortitude),
            ("reflex", actor.saves.reflex),
            ("will", actor.saves.will),
        ] {
            if system["saves"][name]["value"].is_null() {
                assert_eq!(fact.state, QueryFieldState::NotApplicable, "{name}");
            } else if let Some(value) = system["saves"][name]["value"].as_number() {
                assert_eq!(fact.value.as_ref(), Some(value), "{name}");
            }
        }
    }
}

#[test]
fn encounter_save_adjustments_restore_an_omitted_legacy_hazard_block() {
    use crate::encounters::mechanics::{StatBlockView, StatValueView};
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![record(
                "hazards",
                "Actor",
                json!({"_id":"aaaaaaaaaaaaaaaa","name":"Haunt","type":"hazard","system":{"attributes":{"hp":{"max":0},"ac":{"value":0}},"saves":{"fortitude":{"value":0,"saveDetail":""},"reflex":{"value":0,"saveDetail":""},"will":{"value":0,"saveDetail":""}}}}),
            )],
            false,
        ).unwrap())
    });
    let fixture = fixture_worker_with_executor(executor);
    let detail = fixture
        .worker
        .record_detail("hazards:aaaaaaaaaaaaaaaa")
        .unwrap();
    let RecordBodyView::Hazard(authored) = &detail.presentation.body else {
        panic!("hazard")
    };
    assert!(!authored.show_saves);
    for (effective, explanation, expected) in [(0, false, false), (1, false, true), (0, true, true)]
    {
        let block = StatBlockView {
            source_conditions: Default::default(),
            senses_known: false,
            senses: vec![],
            sense_facts: vec![],
            contextual_armor_class: vec![],
            level: None,
            adjusted_level: None,
            replacements: vec![],
            unresolved_stats: vec![],
            values: vec![StatValueView {
                notes: vec![],
                ability: None,
                target: crate::encounters::mechanics::StatisticTarget::Save(
                    crate::encounters::mechanics::StatisticSave::Will,
                ),
                label: "Will".into(),
                base_value: 0.into(),
                adjusted_value: effective.into(),
                modifiers: vec![],
                suppressed_modifiers: if explanation {
                    vec![crate::encounters::mechanics::Modifier {
                        source: "test".into(),
                        label: "Suppressed effect".into(),
                        modifier_type: crate::encounters::mechanics::ModifierType::Status,
                        value: 1,
                    }]
                } else {
                    vec![]
                },
            }],
            speeds: vec![],
            action_budget: None,
            activities: vec![],
            condition_guidance: vec![],
            casting_guidance: None,
        };
        let composed = compose_participant(detail.presentation.clone(), &block, false);
        let RecordBodyView::Hazard(hazard) = composed.body else {
            panic!("hazard")
        };
        assert_eq!(hazard.show_saves, expected);
        assert_eq!(hazard.actor.saves.will.value, Some(effective.into()));
    }
}

#[test]
fn hazard_readouts_follow_effective_and_unresolved_participant_statistics() {
    use crate::encounters::mechanics::{StatBlockView, StatValueView, StatisticTarget};
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![
                record(
                    "hazards",
                    "Actor",
                    json!({"_id":"aaaaaaaaaaaaaaaa","name":"Trap","type":"hazard","system":{"attributes":{"hp":{"max":25},"stealth":{"value":8}}}}),
                ),
                record(
                    "hazards",
                    "Actor",
                    json!({
                        "_id":"bbbbbbbbbbbbbbbb","name":"Haunt","type":"hazard",
                        "system":{
                            "attributes":{"hp":{"max":0},"ac":{"value":null},"stealth":{"value":null}},
                            "saves":{"fortitude":{"value":null},"reflex":{"value":0},"will":{"value":9}},
                            "details":{"isComplex":true}
                        }
                    }),
                ),
            ],
            false,
        ).unwrap())
    });
    let fixture = fixture_worker_with_executor(executor);
    let absent = fixture
        .worker
        .record_detail("hazards:bbbbbbbbbbbbbbbb")
        .unwrap();
    let RecordBodyView::Hazard(absent) = absent.presentation.body else {
        panic!("hazard")
    };
    assert_eq!(absent.defense_block.value, Some(false));
    assert_eq!(absent.actor.armor_class.state, QueryFieldState::Null);
    assert_eq!(absent.stealth.state, QueryFieldState::NotApplicable);
    assert_eq!(absent.detection_dc.state, QueryFieldState::NotApplicable);
    assert!(absent.show_saves);
    assert_eq!(
        absent.actor.saves.fortitude.state,
        QueryFieldState::NotApplicable
    );
    assert_eq!(absent.actor.saves.reflex.value, Some(0.into()));
    let detail = fixture
        .worker
        .record_detail("hazards:aaaaaaaaaaaaaaaa")
        .unwrap();
    let RecordBodyView::Hazard(authored) = &detail.presentation.body else {
        panic!("hazard")
    };
    assert_eq!(authored.detection_dc.value, Some(18.into()));
    assert_eq!(authored.broken_threshold.value, Some(12.into()));
    let mut block = StatBlockView {
        source_conditions: Default::default(),
        level: None,
        adjusted_level: None,
        values: [
            (StatisticTarget::HazardStealth, 8, 15),
            (StatisticTarget::HitPointMaximum, 25, 41),
        ]
        .into_iter()
        .map(|(target, base, adjusted)| StatValueView {
            target,
            label: "Adjusted statistic".into(),
            ability: None,
            base_value: base.into(),
            adjusted_value: adjusted.into(),
            modifiers: vec![],
            suppressed_modifiers: vec![],
            notes: vec![],
        })
        .collect(),
        replacements: vec![],
        unresolved_stats: vec![],
        senses: vec![],
        senses_known: false,
        sense_facts: vec![],
        contextual_armor_class: vec![],
        speeds: vec![],
        action_budget: None,
        activities: vec![],
        condition_guidance: vec![],
        casting_guidance: None,
    };
    let RecordBodyView::Hazard(effective) =
        compose_participant(detail.presentation.clone(), &block, false).body
    else {
        panic!("hazard")
    };
    assert_eq!(effective.detection_dc.value, Some(25.into()));
    assert_eq!(effective.broken_threshold.value, Some(20.into()));
    block.values.clear();
    block.unresolved_stats = vec![
        StatisticTarget::HazardStealth,
        StatisticTarget::HitPointMaximum,
    ];
    let RecordBodyView::Hazard(unresolved) =
        compose_participant(detail.presentation, &block, false).body
    else {
        panic!("hazard")
    };
    assert_eq!(unresolved.detection_dc.state, QueryFieldState::Missing);
    assert_eq!(unresolved.detection_dc.value, None);
    assert_eq!(unresolved.broken_threshold.state, QueryFieldState::Missing);
    assert_eq!(unresolved.broken_threshold.value, None);
}

#[test]
fn selected_duplicate_casting_entry_does_not_guess_members_and_rejects_stale_owner() {
    let entry = json!({"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","name":"Duplicate entry","system":{"spelldc":{"dc":25,"value":15}}});
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","items":[entry.clone(),entry,{"_id":"ssssssssssssssss","type":"spell","name":"Unresolved local spell","system":{"level":{"value":2},"location":{"value":"eeeeeeeeeeeeeeee"}}}]});
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        Ok(prepare_source_fixture(
            vec![record("actors", "Actor", source.clone())],
            false,
        )?)
    });
    let fixture = fixture_worker_with_executor(executor);
    let root = fixture
        .worker
        .record_detail("actors:aaaaaaaaaaaaaaaa")
        .unwrap();
    let activities = actor(&root.presentation).activities.value.as_ref().unwrap();
    assert!(activities[2].casting_entry.is_none());
    let navigation = &activities[0].navigation;
    let request = RecordDetailRequest {
        include_character_sheet: false,
        include_similarity_family: false,
        include_build_choices: false,
        include_section_rendering: false,
        expected_artifact_generation: None,
        spell_rank: None,
        record_key: navigation.record_key.clone(),
        owners: navigation.owners.clone(),
        fields: vec![],
        passage: None,
        source_fingerprint: navigation.source_fingerprint.clone(),
    };
    assert!(request.source_fingerprint.is_some());
    let selected = fixture.worker.record_detail_at(request.clone()).unwrap();
    let RecordBodyView::Activity(entry) = selected.presentation.body else {
        panic!("entry");
    };
    assert!(
        entry
            .casting_context
            .unwrap()
            .spells
            .value
            .unwrap()
            .is_empty()
    );
    let stale = RecordDetailRequest {
        include_character_sheet: false,
        include_similarity_family: false,
        include_build_choices: false,
        include_section_rendering: false,
        expected_artifact_generation: None,
        spell_rank: None,
        source_fingerprint: Some("previous-snapshot".into()),
        ..request
    };
    assert!(fixture.worker.record_detail_at(stale).is_err());
}

#[test]
fn activity_reference_details_use_selected_body_and_declared_content_not_names() {
    let items = json!([
        {"_id":"aaaaaaaaaaaaaaa1","type":"melee","name":"Staff","system":{"description":{"value":"","gm":""},"bonus":{"value":10},"damageRolls":{"one":{"damage":"1d4+2","damageType":"bludgeoning"}}}},
        {"_id":"aaaaaaaaaaaaaaa2","type":"melee","name":"Staff","system":{"description":{"value":"<p>Knocks the target back.</p>"}}},
        {"_id":"aaaaaaaaaaaaaaa3","type":"action","name":"Custom action","system":{"description":{"value":"<p>Additional action rules.</p>"}}},
        {"_id":"aaaaaaaaaaaaaaa4","type":"action","name":"Custom action","system":{"description":{"value":" \n\t "}}},
        {"_id":"aaaaaaaaaaaaaaa5","type":"weapon","name":"Staff","system":{"description":{"value":""}}},
        {"_id":"aaaaaaaaaaaaaaa6","type":"spell","name":"Spell","system":{"description":{"value":""},"level":{"value":1}}},
        {"_id":"aaaaaaaaaaaaaaa7","type":"melee","name":"Unknown description","system":{}},
        {"_id":"aaaaaaaaaaaaaaa8","type":"action","name":"Custom null body","system":{"description":{"value":null}}},
        {"_id":"aaaaaaaaaaaaaaa9","type":"action","name":"Custom invalid body","system":{"description":{"value":42}}},
        {"_id":"aaaaaaaaaaaaaa10","type":"melee","name":"Unavailable system","system":42},
        {"_id":"aaaaaaaaaaaaaa11","type":"melee","name":"Markup only","system":{"description":{"value":"<p></p>"}}},
        {"_id":"aaaaaaaaaaaaaa12","type":"melee","name":"GM details","system":{"description":{"value":"","gm":"<p>Additional GM detail.</p>"}}},
        {"_id":"aaaaaaaaaaaaaa13","type":"spellcastingEntry","name":"Spellcasting","system":{"description":{"value":""}}}
    ]);
    let input = record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":items}),
    );
    let body = actor::authored_actor(
        &input.record,
        input.record.node_at(&[]).unwrap(),
        "fixture",
        None,
    );
    let activities = body.activities.value.unwrap();
    assert_eq!(activities.len(), 13);
    let flags = activities
        .iter()
        .map(|activity| activity.has_reference_details)
        .collect::<Vec<_>>();
    assert_eq!(
        flags,
        [
            false, true, true, false, true, true, true, true, true, true, true, true, true
        ]
    );
    assert_eq!(activities[0].title, activities[1].title);
    assert_eq!(activities[2].title, activities[3].title);
    assert_eq!(activities[0].title, activities[4].title);
}

#[test]
fn reference_details_flag_agrees_with_actual_selected_spell_and_physical_dispatch() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[
        {"_id":"bbbbbbbbbbbbbbbb","type":"melee","name":"Staff","system":{"description":{"value":""}}},
        {"_id":"cccccccccccccccc","type":"weapon","name":"Staff","system":{"description":{"value":""}}},
        {"_id":"dddddddddddddddd","type":"spell","name":"Spell","system":{"description":{"value":""},"level":{"value":1}}}
    ]});
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
        Ok(prepare_source_fixture(
            vec![record("actors", "Actor", source.clone())],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let parent = f.worker.record_detail("actors:aaaaaaaaaaaaaaaa").unwrap();
    let activities = actor(&parent.presentation)
        .activities
        .value
        .as_ref()
        .unwrap();
    for (index, activity) in activities.iter().enumerate() {
        let selected = f
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: None,
                record_key: activity.navigation.record_key.clone(),
                owners: activity.navigation.owners.clone(),
                fields: vec![],
                passage: None,
                source_fingerprint: activity.navigation.source_fingerprint.clone(),
            })
            .unwrap();
        match (index, selected.presentation.body) {
            (0, RecordBodyView::Activity(summary)) => {
                assert!(!activity.has_reference_details);
                assert!(!summary.has_reference_details);
            }
            (1, RecordBodyView::PhysicalReference(_)) | (2, RecordBodyView::Spell(_)) => {
                assert!(activity.has_reference_details)
            }
            _ => panic!("selected body diverged from reference-details policy"),
        }
    }
}

#[test]
fn heightened_identity_uses_effective_traits_without_rewriting_source() {
    let source = json!({"_id":"aaaaaaaaaaaaaaaa","name":"Local spell","type":"spell","system":{
        "level":{"value":1},"traits":{"value":["fire"],"rarity":"common"},
        "description":{"value":"<p>@Check[will|dc:20] save.</p>"},"range":{"value":"30 feet"},"heightening":{"type":"fixed","levels":{
            "3":{"traits":{"value":["cold","secret"],"rarity":"rare"},"range":{"value":"60 feet"}}
        }}
    }});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![record("spells", "Item", source.clone())],
                false,
            )?)
        },
    ));
    let projected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: "spells:aaaaaaaaaaaaaaaa".into(),
            spell_rank: Some(3),
            owners: vec![],
            fields: vec![],
            passage: None,
            source_fingerprint: None,
        })
        .unwrap();
    assert_eq!(
        projected
            .presentation
            .identity
            .rarity
            .as_ref()
            .map(|v| v.value.as_str()),
        Some("rare")
    );
    assert_eq!(
        projected
            .presentation
            .identity
            .traits
            .iter()
            .map(|t| t.value.as_str())
            .collect::<Vec<_>>(),
        vec!["cold", "secret"]
    );
    let PreparedFieldBodyView::Html { html, controls, .. } =
        &projected.presentation.content[0].body
    else {
        panic!("html")
    };
    assert!(html.contains("DC 20 secret Will save"));
    let ContentControlKindView::Check {
        details: Some(details),
        ..
    } = &controls[0].control
    else {
        panic!("check details")
    };
    assert_eq!(
        details
            .traits
            .iter()
            .map(|t| t.value.as_str())
            .collect::<Vec<_>>(),
        ["cold", "secret"]
    );
    let original = f.worker.record_detail("spells:aaaaaaaaaaaaaaaa").unwrap();
    assert_eq!(
        original
            .presentation
            .identity
            .rarity
            .as_ref()
            .map(|v| v.value.as_str()),
        Some("common")
    );
    assert_eq!(original.presentation.identity.traits[0].value, "fire");
}

#[test]
fn unsupported_heightening_is_visible_and_does_not_claim_effective_rank() {
    for heightening in [
        json!({"type":"interval","interval":1,"area":2.5}),
        json!({"type":"fixed","levels":{"3":{"description":{"value":"Changed description"}}}}),
    ] {
        let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","name":"Spell","system":{
            "level":{"value":1},"area":{"type":"burst","value":10},"heightening":heightening
        }});
        let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                Ok(prepare_source_fixture(
                    vec![record("spells", "Item", source.clone())],
                    false,
                )?)
            },
        ));
        let projected = f
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                record_key: "spells:aaaaaaaaaaaaaaaa".into(),
                spell_rank: Some(3),
                owners: vec![],
                fields: vec![],
                passage: None,
                source_fingerprint: None,
            })
            .unwrap();
        assert_eq!(projected.selected.spell_rank, None);
        let RecordBodyView::Spell(spell) = projected.presentation.body else {
            panic!("spell")
        };
        assert_eq!(spell.rank.value, Some(1.into()));
        assert!(spell.rank_note.unwrap().contains("preview is unavailable"));
    }
}

#[test]
fn reference_defense_notes_preserve_qualifiers_without_changing_statistics() {
    let input = record(
        "actors",
        "Actor",
        json!({
            "_id":"aaaaaaaaaaaaaaaa", "type":"npc",
            "system": {"attributes": {
                "ac":{"value":25,"details":"21 while broken"},
                "hp":{"max":80,"details":"void healing"},
                "allSaves":{"value":"+2 status vs. magic"}},
                "saves":{"fortitude":{"value":10,"saveDetail":"-2 without heartstone"},
                         "reflex":{"value":0,"saveDetail":""},"will":{"value":8,"saveDetail":42}}}
        }),
    );
    let body = actor::authored_actor(
        &input.record,
        input.record.node_at(&[]).unwrap(),
        "fixture",
        None,
    );
    assert_eq!(body.armor_class.value, Some(25.into()));
    assert_eq!(body.saves.fortitude.value, Some(10.into()));
    assert_eq!(
        body.defense_notes.armor_class.value.as_deref(),
        Some("21 while broken")
    );
    assert_eq!(
        body.defense_notes.hit_points.value.as_deref(),
        Some("void healing")
    );
    assert_eq!(
        body.defense_notes.all_saves.value.as_deref(),
        Some("+2 status vs. magic")
    );
    assert_eq!(
        body.defense_notes.fortitude.value.as_deref(),
        Some("-2 without heartstone")
    );
    assert_eq!(body.defense_notes.reflex.value.as_deref(), Some(""));
    assert_eq!(body.defense_notes.will.state, QueryFieldState::Invalid);
}

#[test]
fn reference_frequency_uses_capacity_not_remaining_uses_and_preserves_invalid_interval() {
    for (interval, expected) in [
        (json!("PT1M"), QueryFieldState::Value),
        (json!("invented"), QueryFieldState::Invalid),
    ] {
        let input = record(
            "actors",
            "Actor",
            json!({
                "_id":"aaaaaaaaaaaaaaaa","type":"npc", "items":[{
                    "_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Ward",
                    "system":{"frequency":{"max":3,"value":0,"per":interval}}
                }]
            }),
        );
        let body = actor::authored_actor(
            &input.record,
            input.record.node_at(&[]).unwrap(),
            "fixture",
            None,
        );
        let activities = body.activities.value.unwrap();
        let frequency = activities[0].frequency.value.as_ref().unwrap();
        assert_eq!(frequency.maximum.value, Some(3.into()));
        assert_eq!(frequency.interval.state, expected);
        if expected == QueryFieldState::Value {
            assert_eq!(frequency.interval.value.as_deref(), Some("minute"));
        }
    }
}

#[test]
fn reference_frequency_marks_only_matching_standalone_prose_as_duplicate() {
    for (maximum, interval, description, expected) in [
        (
            1,
            "day",
            "<p><strong>Frequency</strong> once per day</p>",
            Some(true),
        ),
        (
            1,
            "day",
            "<p><strong>Trigger</strong> You fail a save.</p><p><strong>Frequency</strong> Once per day.</p>",
            Some(true),
        ),
        (
            1,
            "round",
            "<p><strong>Frequency</strong> once per round;</p>",
            Some(true),
        ),
        (
            1,
            "PT10M",
            "<p><strong>Frequency</strong> once every 10 minutes</p>",
            Some(true),
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> 1/day.</p>",
            Some(true),
        ),
        (
            1,
            "PT1H",
            "<p><strong>Frequency</strong> one per hour</p>",
            Some(true),
        ),
        (
            3,
            "day",
            "<p><strong>Frequency</strong> three times a day</p>",
            Some(true),
        ),
        (
            3,
            "P1Y",
            "<p><strong>Frequency</strong> 3 times per year</p>",
            Some(true),
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> once per hour</p>",
            None,
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> twice per day</p>",
            None,
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> once per day per gem</p>",
            None,
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> once per day; see text</p>",
            None,
        ),
        (1, "day", "<p>Once per day, you can whistle.</p>", None),
        (
            1,
            "day",
            "<p><strong>Effect</strong> You can act <strong>Frequency</strong> once per day.</p>",
            None,
        ),
        (
            1,
            "day",
            "<p data-visibility='none'><strong>Frequency</strong> once per day</p><p>Effect</p>",
            None,
        ),
        (
            1,
            "day",
            "<div data-visibility='owner'><p><strong>Frequency</strong> once per day</p></div><p>Effect</p>",
            None,
        ),
        (
            1,
            "day",
            "<object><p><strong>Frequency</strong> once per day</p></object><p>Effect</p>",
            None,
        ),
        (
            1,
            "day",
            "<!-- <p><strong>Frequency</strong> once per day</p> -->",
            None,
        ),
        (
            1,
            "day",
            "<p><strong>Frequency</strong> once per day</p><p><strong>Frequency</strong> twice per day</p>",
            None,
        ),
    ] {
        let input = record(
            "actors",
            "Actor",
            json!({
                "_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[{
                    "_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Soul Scream",
                    "system":{
                        "frequency":{"max":maximum,"value":0,"per":interval},
                        "description":{"value":description}
                    }
                }]
            }),
        );
        let body = actor::authored_actor(
            &input.record,
            input.record.node_at(&[]).unwrap(),
            "fixture",
            None,
        );
        let activities = body.activities.value.unwrap();
        let frequency = activities[0].frequency.value.as_ref().unwrap();
        assert_eq!(frequency.repeats_description, expected, "{description}");
        assert_eq!(frequency.maximum.value, Some(maximum.into()));
    }
}

#[test]
fn reference_casting_capacity_requires_focus_context_and_ritual_dc_stays_separate() {
    let input = record(
        "actors",
        "Actor",
        json!({
            "_id":"aaaaaaaaaaaaaaaa","type":"npc",
            "system":{"traits":{"size":{"value":"lg"}},"attributes":{"hardness":{"value":0}},
                "resources":{"focus":{"max":3,"value":0}},"spellcasting":{"rituals":{"dc":23}}},
            "items":[
                {"_id":"bbbbbbbbbbbbbbbb","type":"spellcastingEntry","system":{"prepared":{"value":"focus"},"spelldc":{"dc":27}}},
                {"_id":"cccccccccccccccc","type":"spellcastingEntry","system":{"prepared":{"value":"innate"},"spelldc":{"dc":25}}}
            ]
        }),
    );
    let body = actor::authored_actor(
        &input.record,
        input.record.node_at(&[]).unwrap(),
        "fixture",
        None,
    );
    assert_eq!(
        body.size.value.as_ref().map(|v| v.value.as_str()),
        Some("lg")
    );
    assert_eq!(body.hardness.value, Some(0.into()));
    assert_eq!(body.ritual_difficulty_class.value, Some(23.into()));
    let activities = body.activities.value.unwrap();
    assert_eq!(activities[0].focus_capacity.value, Some(3.into()));
    assert_eq!(activities[0].difficulty_class.value, Some(27.into()));
    assert_eq!(
        activities[1].focus_capacity.state,
        QueryFieldState::NotApplicable
    );
    assert_eq!(activities[1].difficulty_class.value, Some(25.into()));
}

#[test]
fn reference_optional_actor_facts_keep_missing_null_invalid_and_zero_distinct() {
    for (hardness, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!("bad")), QueryFieldState::Invalid),
        (Some(json!({"value":0})), QueryFieldState::Value),
        (Some(json!({"value":8})), QueryFieldState::Value),
        (Some(json!({"value":null})), QueryFieldState::Null),
        (Some(json!({"value":"bad"})), QueryFieldState::Invalid),
        (Some(json!({})), QueryFieldState::Missing),
        (Some(json!(8)), QueryFieldState::Invalid),
    ] {
        let mut attrs = json!({});
        if let Some(value) = hardness {
            attrs["hardness"] = value;
        }
        let input = record(
            "actors",
            "Actor",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":attrs}}),
        );
        let body = actor::authored_actor(
            &input.record,
            input.record.node_at(&[]).unwrap(),
            "fixture",
            None,
        );
        assert_eq!(body.hardness.state, expected);
        if let Some(value) = attrs["hardness"]["value"].as_i64() {
            assert_eq!(body.hardness.value, Some(value.into()));
        }
        assert_eq!(body.ritual_difficulty_class.state, QueryFieldState::Missing);
        assert_eq!(body.size.state, QueryFieldState::Missing);
    }
}

#[test]
fn reference_self_effect_navigation_survives_storage_and_selected_activity_reading() {
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","items":[
                            {"_id":"cccccccccccccccc","type":"action","name":"Ward","system":{"selfEffect":{"name":"Ward effect","uuid":"Compendium.pf2e.effects.Item.bbbbbbbbbbbbbbbb"}}},
                            {"_id":"dddddddddddddddd","type":"melee","system":{"attackEffects":{"value":["unresolved-poison"]}}}
                        ]}),
                    ),
                    record(
                        "effects",
                        "Item",
                        json!({"_id":"bbbbbbbbbbbbbbbb","type":"effect","name":"Effect: Ward"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail("actors:aaaaaaaaaaaaaaaa").unwrap();
    let activities = actor(&detail.presentation)
        .activities
        .value
        .as_ref()
        .unwrap();
    let effect = activities[0].self_effect.value.as_ref().unwrap();
    assert_eq!(
        effect.navigation.as_ref().unwrap().record_key,
        "effects:bbbbbbbbbbbbbbbb"
    );
    assert_eq!(
        activities[1].strike_effects.value.as_ref().unwrap()[0]
            .authored_target
            .value
            .as_deref(),
        Some("unresolved-poison")
    );
    let selected = f
        .worker
        .record_detail_at(atlas_app_model::RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: "actors:aaaaaaaaaaaaaaaa".into(),
            owners: activities[0].navigation.owners.clone(),
            spell_rank: None,
            fields: vec![],
            passage: None,
            source_fingerprint: activities[0].navigation.source_fingerprint.clone(),
        })
        .unwrap();
    let RecordBodyView::Activity(selected) = selected.presentation.body else {
        panic!("activity")
    };
    assert_eq!(
        selected.self_effect.value.unwrap().navigation,
        effect.navigation
    );
}

#[test]
fn spell_subtype_labels_match_root_and_embedded_records_at_selected_ranks() {
    let ritual = json!({"_id":"ssssssssssssssss","name":"Resurrect","type":"spell","system":{
        "level":{"value":5},"ritual":{"primary":{"check":"Religion (expert)"},"secondary":{"casters":2,"checks":"Medicine, Society"}}
    }});
    let cantrip = json!({"_id":"cccccccccccccccc","name":"Dirge of Doom","type":"spell","system":{
        "level":{"value":3},"traits":{"value":["bard","cantrip","composition"],"traditions":[]},"ritual":null
    }});
    let focus = json!({"_id":"ffffffffffffffff","name":"Lay on Hands","type":"spell","system":{
        "level":{"value":1},"traits":{"value":["champion","focus"],"traditions":[]},"ritual":null
    }});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("spells", "Item", ritual.clone()),
                    record("spells", "Item", cantrip.clone()),
                    record("spells", "Item", focus.clone()),
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster","items":[ritual,cantrip,focus]}),
                    ),
                ],
                false,
            )?)
        },
    ));
    for (id, root_kind, label, base_rank) in [
        ("ssssssssssssssss", "ritual", "Ritual", 5),
        ("cccccccccccccccc", "cantrip", "Cantrip", 3),
        ("ffffffffffffffff", "focus_spell", "Focus", 1),
    ] {
        let root_key = format!("spells:{id}");
        let owner = OwnedContentLocator {
            collection: "/items".into(),
            identity: atlas_domain::OwnedContentIdentity::Stable(id.into()),
        };
        for (key, owners, selector) in [
            (root_key.as_str(), vec![], root_kind),
            ("actors:aaaaaaaaaaaaaaaa", vec![owner], "spell"),
        ] {
            for rank in [None, Some(6)] {
                let detail = f
                    .worker
                    .record_detail_at(RecordDetailRequest {
                        include_character_sheet: false,
                        include_similarity_family: false,
                        include_build_choices: false,
                        include_section_rendering: false,
                        expected_artifact_generation: None,
                        record_key: key.into(),
                        spell_rank: rank,
                        owners: owners.clone(),
                        fields: vec![],
                        passage: None,
                        source_fingerprint: None,
                    })
                    .unwrap();
                let identity = &detail.presentation.identity;
                assert_eq!(identity.kind.as_deref(), Some(selector));
                assert_eq!(identity.kind_label, label);
                assert_eq!(identity.source_type.as_deref(), Some("spell"));
                assert_eq!(
                    identity.parent_kind.as_deref(),
                    owners.is_empty().then_some("all_spells")
                );
                assert_eq!(
                    detail.presentation.classification,
                    format!("{label} {}", rank.unwrap_or(base_rank))
                );
                assert_eq!(identity.record_key, key);
            }
        }
    }
}

#[test]
fn ritual_casting_preserves_compound_checks_zero_casters_and_unavailability() {
    for (ritual, expected) in [
        (
            json!({"primary":{"check":"Religion (expert) or Occultism (master)"},"secondary":{"casters":0,"checks":"Medicine; Society"}}),
            QueryFieldState::Value,
        ),
        (json!(null), QueryFieldState::NotApplicable),
        (json!(42), QueryFieldState::Invalid),
    ] {
        let input = record(
            "spells",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"spell","system":{"ritual":ritual,"counteraction":true}}),
        );
        let SourceNodeView::Item(ItemSourceView::SpellSource(source)) =
            SourceQueryView::new(input.record.source(), "spells", "").source
        else {
            panic!("spell")
        };
        let view = spell::authored_spell(source);
        assert_eq!(view.ritual.state, expected);
        assert_eq!(view.counteraction.value, Some(true));
        if let Some(ritual) = view.ritual.value {
            assert_eq!(
                ritual.primary_check.value.as_deref(),
                Some("Religion (expert) or Occultism (master)")
            );
            assert_eq!(ritual.secondary_casters.value, Some(0.into()));
            assert_eq!(
                ritual.secondary_checks.value.as_deref(),
                Some("Medicine; Society")
            );
        }
    }
}

#[test]
fn effect_reference_duration_handles_special_units_and_invalid_timed_amounts() {
    for (unit, value, expected, state) in [
        (
            "encounter",
            -1,
            Some("Until the encounter ends"),
            QueryFieldState::Value,
        ),
        ("unlimited", -1, Some("Unlimited"), QueryFieldState::Value),
        ("rounds", 1, Some("1 round"), QueryFieldState::Value),
        ("minutes", 2, Some("2 minutes"), QueryFieldState::Value),
        ("rounds", -1, None, QueryFieldState::Invalid),
    ] {
        let input = record(
            "effects",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"effect","system":{"duration":{"unit":unit,"value":value,"sustained":true,"expiry":"turn-end"}}}),
        );
        let SourceNodeView::Item(item) =
            SourceQueryView::new(input.record.source(), "effects", "").source
        else {
            panic!("item")
        };
        let view = item_reference::effect_duration(item).value.unwrap();
        assert_eq!(view.duration.state, state);
        assert_eq!(view.duration.value.as_deref(), expected);
        assert_eq!(view.sustained.value, Some(true));
        assert_eq!(
            view.expiry.value.as_deref(),
            if matches!(unit, "encounter" | "unlimited") {
                None
            } else {
                Some("At the end of the turn")
            }
        );
    }
}

#[test]
fn feat_prerequisites_preserve_alternatives_and_missing_members() {
    let input = record(
        "feats",
        "Item",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"feat","system":{"prerequisites":{"value":[{"value":"trained in Medicine"},{"value":"Battle Medicine or Medic Dedication"},{}]}}}),
    );
    let SourceNodeView::Item(item) =
        SourceQueryView::new(input.record.source(), "feats", "").source
    else {
        panic!("item")
    };
    let view: Vec<_> = SourceNodeView::Item(item)
        .content_selections()
        .into_iter()
        .filter(|s| s.role == atlas_record::source_record::SourceContentRole::Prerequisite)
        .collect();
    assert_eq!(view.len(), 3);
    assert_eq!(
        view[0].text.value().map(String::as_str),
        Some("trained in Medicine")
    );
    assert_eq!(
        view[1].text.value().map(String::as_str),
        Some("Battle Medicine or Medic Dedication")
    );
    assert!(matches!(view[2].text, SourceFieldView::Missing));
    assert_eq!(view[2].field, "/system/prerequisites/value/2/value");
}

#[test]
fn rich_prerequisites_are_prepared_attributed_and_keep_unavailable_entries() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "feats",
                        "Item",
                        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Prerequisite test","type":"feat","system":{"prerequisites":{"value":[
                            {"value":"@UUID[Compendium.pf2e.feats.Item.bbbbbbbbbbbbbbbb]{Battle Medicine} or trained in Medicine"},
                            {"value":"<script>bad()</script><strong>expert</strong> in Medicine"}, {}, {"value":null}, {"value":42}, {"value":""}
                        ]}}}),
                    ),
                    record(
                        "feats",
                        "Item",
                        json!({"_id":"bbbbbbbbbbbbbbbb","name":"Battle Medicine","type":"feat","system":{}}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let detail = fixture
        .worker
        .record_detail("feats:aaaaaaaaaaaaaaaa")
        .unwrap();
    let fields: Vec<_> = detail
        .presentation
        .content
        .iter()
        .filter(|f| f.role == "prerequisite")
        .collect();
    assert_eq!(fields.len(), 6);
    for (i, field) in fields.iter().enumerate() {
        assert_eq!(
            field.locator.field,
            format!("/system/prerequisites/value/{i}/value")
        );
    }
    let PreparedFieldBodyView::Html { html, .. } = &fields[0].body else {
        panic!("prepared prerequisite")
    };
    assert!(html.contains("Battle Medicine"));
    assert!(html.contains("or trained in Medicine"));
    assert!(!html.contains("@UUID"));
    assert!(detail.relationships.iter().any(|r| {
        r.destination
            .record_target()
            .is_some_and(|t| t.record_key == "feats:bbbbbbbbbbbbbbbb")
    }));
    let PreparedFieldBodyView::Html { html, .. } = &fields[1].body else {
        panic!("prepared HTML")
    };
    assert!(html.contains("<strong>expert</strong>"));
    assert!(!html.contains("<script"));
    for (index, expected) in [
        (2, QueryFieldState::Missing),
        (3, QueryFieldState::Null),
        (4, QueryFieldState::Invalid),
    ] {
        assert!(
            matches!(fields[index].body, PreparedFieldBodyView::Unavailable { state } if state == expected)
        );
    }
}

#[test]
fn journal_page_collections_distinguish_empty_missing_null_and_invalid() {
    for (pages, expected) in [
        (Some(json!([])), QueryFieldState::Value),
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!(42)), QueryFieldState::Invalid),
    ] {
        let mut journal = json!({"_id":"aaaaaaaaaaaaaaaa","name":"Journal"});
        if let Some(pages) = pages {
            journal["pages"] = pages;
        }
        let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                Ok(prepare_source_fixture(
                    vec![record("journals", "JournalEntry", journal.clone())],
                    false,
                )?)
            },
        ));
        let detail = fixture
            .worker
            .record_detail("journals:aaaaaaaaaaaaaaaa")
            .unwrap();
        let RecordBodyView::Journal(view) = detail.presentation.body else {
            panic!("journal")
        };
        assert_eq!(view.pages.state, expected);
        if expected == QueryFieldState::Value {
            assert!(view.pages.value.unwrap().is_empty());
        }
    }
}

#[test]
fn unavailable_prerequisite_collections_remain_visible_in_selected_reference() {
    for (prerequisites, expected) in [
        (None, QueryFieldState::Missing),
        (Some(json!(null)), QueryFieldState::Null),
        (Some(json!({"value":42})), QueryFieldState::Invalid),
    ] {
        let mut system = json!({});
        if let Some(value) = prerequisites {
            system["prerequisites"] = value;
        }
        let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                Ok(prepare_source_fixture(
                    vec![record(
                        "feats",
                        "Item",
                        json!({"_id":"aaaaaaaaaaaaaaaa","type":"feat","name":"Unavailable requirements","system":system}),
                    )],
                    false,
                )?)
            },
        ));
        let detail = fixture
            .worker
            .record_detail("feats:aaaaaaaaaaaaaaaa")
            .unwrap();
        let field = detail
            .presentation
            .content
            .iter()
            .find(|f| f.role == "prerequisite")
            .unwrap();
        assert_eq!(field.locator.field, "/system/prerequisites/value");
        assert!(
            matches!(field.body, PreparedFieldBodyView::Unavailable { state } if state == expected)
        );
    }
}

#[test]
fn consumable_spell_navigation_keeps_exact_nested_identity_and_authored_rank() {
    for nested in [false, true] {
        let item = json!({"_id":"cccccccccccccccc","name":"Custom wand","type":"consumable","system":{
            "category":"wand","spell":{"_id":"ssssssssssssssss","name":"Customized Heal","type":"spell","system":{
                "level":{"value":1},"traits":{"value":["cantrip"]},"location":{"heightenedLevel":2},"description":{"value":"Local customization"}
            }}
        }});
        let value = if nested {
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"details":{"level":{"value":20}}},"items":[item]})
        } else {
            item
        };
        let input = record("test", if nested { "Actor" } else { "Item" }, value);
        let mut selected = vec![];
        if nested {
            input.record.visit_immediate_actor_items(|_, owner, _| {
                selected.push(owner.clone());
            });
        }
        let Some(SourceNodeView::Item(ItemSourceView::ConsumableSource(source))) =
            input.record.node_at(&selected)
        else {
            panic!("consumable")
        };
        let link = consumable_spell(&input.record, source, &selected, "fingerprint")
            .value
            .unwrap();
        assert_eq!(link.title, "Customized Heal");
        assert_eq!(link.navigation.spell_rank, Some(2));
        assert_eq!(link.navigation.owners.len(), selected.len() + 1);
        let SourceNodeView::Item(ItemSourceView::SpellSource(spell)) =
            input.record.node_at(&link.navigation.owners).unwrap()
        else {
            panic!("spell")
        };
        assert_eq!(spell_context::ranks(&input.record, spell), vec![2]);
        assert_eq!(spell_context::base_rank(spell), Some(1));
    }
}

#[test]
fn empty_scroll_has_no_invented_spell_link() {
    let input = record(
        "test",
        "Item",
        json!({"_id":"cccccccccccccccc","type":"consumable","system":{"category":"scroll","spell":null}}),
    );
    let Some(SourceNodeView::Item(ItemSourceView::ConsumableSource(source))) =
        input.record.node_at(&[])
    else {
        panic!("consumable")
    };
    assert!(
        consumable_spell(&input.record, source, &[], "fingerprint")
            .value
            .is_none()
    );
}

#[test]
fn selected_kind_labels_describe_documents_without_changing_source_identifiers() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Owner","type":"npc","system":{"details":{"level":{"value":4}}},"items":[
                            {"_id":"bbbbbbbbbbbbbbbb","name":"Tool","type":"equipment","system":{"level":{"value":0}}},
                            {"_id":"cccccccccccccccc","name":"Activity","type":"action"},
                            {"_id":"dddddddddddddddd","name":"Casting","type":"spellcastingEntry"},
                            {"_id":"eeeeeeeeeeeeeeee","name":"Campaign feature","type":"campaignFeature"}
                        ]}),
                    ),
                    record(
                        "tables",
                        "RollTable",
                        json!({"_id":"ffffffffffffffff","name":"Table","formula":"1d1","results":[{"_id":"gggggggggggggggg","type":"text","description":"Result","range":[1,1]}]}),
                    ),
                    record(
                        "journals",
                        "JournalEntry",
                        json!({"_id":"hhhhhhhhhhhhhhhh","name":"Journal","pages":[{"_id":"iiiiiiiiiiiiiiii","name":"Document","type":"pdf","src":"manual.pdf"}]}),
                    ),
                    record(
                        "features",
                        "Item",
                        json!({"_id":"jjjjjjjjjjjjjjjj","name":"Feature","type":"campaignFeature"}),
                    ),
                ],
                false,
            )?)
        },
    ));
    for (key, kind, source_type, label) in [
        (
            "actors:aaaaaaaaaaaaaaaa",
            "creature",
            Some("npc"),
            "Creature",
        ),
        ("tables:ffffffffffffffff", "roll_table", None, "Roll Table"),
        ("journals:hhhhhhhhhhhhhhhh", "journal", None, "Journal"),
        (
            "features:jjjjjjjjjjjjjjjj",
            "kingdom_and_warfare",
            Some("campaignFeature"),
            "Kingdom and warfare",
        ),
    ] {
        let detail = fixture.worker.record_detail(key).unwrap();
        assert_eq!(detail.presentation.identity.kind.as_deref(), Some(kind));
        assert_eq!(
            detail.presentation.identity.source_type.as_deref(),
            source_type
        );
        assert_eq!(detail.record.record_key, key);
        assert_eq!(detail.presentation.identity.kind_label, label);
        assert!(detail.presentation.classification.starts_with(label));
    }
    for (key, collection, id, raw, label, classification) in [
        (
            "actors:aaaaaaaaaaaaaaaa",
            "/items",
            "bbbbbbbbbbbbbbbb",
            "equipment",
            "Equipment",
            "Equipment 0",
        ),
        (
            "actors:aaaaaaaaaaaaaaaa",
            "/items",
            "cccccccccccccccc",
            "action",
            "Ability",
            "Ability",
        ),
        (
            "actors:aaaaaaaaaaaaaaaa",
            "/items",
            "dddddddddddddddd",
            "spellcastingEntry",
            "Spellcasting",
            "Spellcasting",
        ),
        (
            "actors:aaaaaaaaaaaaaaaa",
            "/items",
            "eeeeeeeeeeeeeeee",
            "campaignFeature",
            "Campaign feature",
            "Campaign feature · level unavailable",
        ),
        (
            "tables:ffffffffffffffff",
            "/results",
            "gggggggggggggggg",
            "TableResult",
            "Table Result",
            "Table Result",
        ),
        (
            "journals:hhhhhhhhhhhhhhhh",
            "/pages",
            "iiiiiiiiiiiiiiii",
            "pdf",
            "Journal page",
            "Journal page",
        ),
    ] {
        let detail = fixture
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                record_key: key.into(),
                spell_rank: None,
                owners: vec![atlas_domain::OwnedContentLocator {
                    collection: collection.into(),
                    identity: atlas_domain::OwnedContentIdentity::Stable(id.into()),
                }],
                fields: vec![],
                passage: None,
                source_fingerprint: None,
            })
            .unwrap();
        assert_eq!(detail.presentation.identity.kind.as_deref(), Some(raw));
        assert_eq!(
            detail.presentation.identity.source_type.as_deref(),
            Some(raw)
        );
        assert_eq!(detail.presentation.identity.kind_label, label);
        assert_eq!(detail.presentation.classification, classification);
        assert_eq!(detail.record.record_key, key);
    }
}

#[test]
fn reference_profiles_keep_choices_and_unavailable_source_distinct() {
    let project = |kind: &str, system: serde_json::Value| {
        let input = record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":kind,"system":system}),
        );
        if kind == "class" {
            let key = input.record.key().clone();
            let (retrieval, _artifact) = open_source_fixture(vec![input], false).unwrap();
            return class_reader::profile(&retrieval, &key).unwrap().unwrap();
        }
        let SourceNodeView::Item(item) =
            SourceQueryView::new(input.record.source(), "items", "").source
        else {
            panic!("item");
        };
        reference_profiles::item(item).unwrap()
    };
    let RecordBodyView::Ancestry(v) = project(
        "ancestry",
        json!({"hp":10,"speed":0,"boosts":{"first":{"value":["con","wis"]}},"languages":{"value":[]},"vision":"darkvision"}),
    ) else {
        panic!("ancestry");
    };
    assert_eq!(v.hit_points.value.unwrap().as_u64(), Some(10));
    assert_eq!(v.speed.value.unwrap().as_u64(), Some(0));
    assert_eq!(
        v.boosts.value.unwrap()[0].choices.value,
        Some(vec![
            ReferenceValueView {
                value: "con".into(),
                label: "Constitution".into(),
                help: None,
            },
            ReferenceValueView {
                value: "wis".into(),
                label: "Wisdom".into(),
                help: None,
            },
        ])
    );
    assert_eq!(v.languages.value, Some(vec![]));
    assert_eq!(v.reach.state, QueryFieldState::Missing);
    let RecordBodyView::Class(v) = project(
        "class",
        json!({"savingThrows":{"fortitude":0,"reflex":null,"will":9}}),
    ) else {
        panic!("class");
    };
    assert_eq!(v.fortitude.value.as_deref(), Some("Untrained"));
    assert_eq!(v.reflex.state, QueryFieldState::Null);
    assert_eq!(v.will.state, QueryFieldState::Invalid);
    let RecordBodyView::Deity(v) = project(
        "deity",
        json!({"font":[],"sanctification":{"modal":"must","what":["unholy"]}}),
    ) else {
        panic!("deity");
    };
    assert_eq!(v.fonts.value, Some(vec![]));
    assert_eq!(
        v.sanctification.value.unwrap().requirement.value.as_deref(),
        Some("must")
    );
    for (system, state) in [
        (json!(null), QueryFieldState::Null),
        (json!(42), QueryFieldState::Invalid),
    ] {
        let RecordBodyView::Ancestry(v) = project("ancestry", system) else {
            panic!("ancestry");
        };
        assert_eq!(v.hit_points.state, state);
        assert_eq!(v.boosts.state, state);
    }
}

#[test]
fn class_reference_combines_feature_levels_and_elective_schedules() {
    let input = record(
        "classes",
        "Item",
        json!({
            "_id":"aaaaaaaaaaaaaaaa", "name":"Example", "type":"class",
            "system":{
                "items":{
                    "feat":{"name":"Listed feature","uuid":"Compendium.pf2e.classfeatures.Item.example","level":3},
                    "grant":{"name":"Earlier feature","uuid":"Compendium.pf2e.classfeatures.Item.earlier","level":0},
                    "unknown":{"name":"Unplaced feature","uuid":"Compendium.pf2e.classfeatures.Item.unknown"}
                },
                "classFeatLevels":{"value":[2,4,2]}, "generalFeatLevels":{"value":[3]},
                "skillIncreaseLevels":{"value":[3]}, "skillFeatLevels":{"value":[]},
                "ancestryFeatLevels":null
            }
        }),
    );
    let key = input.record.key().clone();
    let (retrieval, _artifact) = open_source_fixture(vec![input], false).unwrap();
    let RecordBodyView::Class(view) = class_reader::profile(&retrieval, &key).unwrap().unwrap()
    else {
        panic!("class")
    };
    let advancement = view.advancement;
    assert_eq!(
        advancement
            .levels
            .iter()
            .map(|row| row.level)
            .collect::<Vec<_>>(),
        [0, 2, 3, 4]
    );
    assert_eq!(
        advancement.levels[1]
            .choices
            .iter()
            .map(|choice| choice.kind)
            .collect::<Vec<_>>(),
        [ClassScheduleKind::ClassFeat]
    );
    assert_eq!(
        advancement.levels[2]
            .choices
            .iter()
            .map(|choice| choice.kind)
            .collect::<Vec<_>>(),
        [
            ClassScheduleKind::GeneralFeat,
            ClassScheduleKind::SkillIncrease
        ]
    );
    assert_eq!(
        advancement.levels[2].features[0]
            .grant
            .name
            .value
            .as_deref(),
        Some("Listed feature")
    );
    assert_eq!(
        advancement.unplaced_features[0].grant.name.value.as_deref(),
        Some("Unplaced feature")
    );
    assert_eq!(
        advancement.unavailable_schedules,
        [ClassUnavailableScheduleView {
            kind: ClassScheduleKind::AncestryFeat,
            state: QueryFieldState::Null,
        }]
    );
}

#[test]
fn modified_gunslinger_keeps_authored_weapon_training_and_omits_canonical_feat_search() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            let rules: Vec<_> = ["simple", "martial", "advanced"]
                .into_iter()
                .map(|category| {
                    json!({
                        "key":"MartialProficiency",
                        "definition":[format!("item:category:{category}"), {
                            "or":["item:group:firearm","item:group:crossbow"]
                        }],
                        "value":1
                    })
                })
                .collect();
            Ok(prepare_source_fixture(
                vec![record(
                    "classes",
                    "Item",
                    json!({
                        "_id":"Z9li154CPNmun29Q",
                        "name":"Gunslinger",
                        "type":"class",
                        "system":{
                            "description":{"value":"<p>Modified class.</p>"},
                            "attacks":{"other":{"name":"Simple Firearms, Martial Firearms","rank":2}},
                            "classFeatLevels":{"value":[2]},
                            "skillFeatLevels":{"value":[2]},
                            "rules":rules
                        }
                    }),
                )],
                false,
            )?)
        },
    ));
    let detail = fixture
        .worker
        .record_detail("classes:Z9li154CPNmun29Q")
        .unwrap();
    let RecordBodyView::Class(view) = detail.presentation.body else {
        panic!("class");
    };
    assert_eq!(
        view.other_weapons.value.as_deref(),
        Some("Simple Firearms, Martial Firearms")
    );
    assert_eq!(view.other_weapon_rank.value.as_deref(), Some("Expert"));
    assert_eq!(view.weapon_exceptions.len(), 3);
    assert!(
        view.weapon_exceptions
            .iter()
            .all(|item| item.rank == "Trained")
    );
    assert!(view.feat_search.is_none());
    let choices = &view.advancement.levels[0].choices;
    assert_eq!(choices[0].kind, ClassScheduleKind::ClassFeat);
    assert!(choices[0].search.is_none());
    assert_eq!(choices[1].kind, ClassScheduleKind::SkillFeat);
    assert!(choices[1].search.is_none());
    assert!(choices.iter().all(|c| c.progression.is_none()));
}

#[test]
fn reference_profile_links_use_exact_source_identity_and_granted_spell_rank() {
    let (retrieval, _artifact)=open_source_fixture(vec![
        record("spells","Item",json!({"_id":"aaaaaaaaaaaaaaaa","name":"Fireball","type":"spell","system":{"level":{"value":3}}})),
        record("other","Item",json!({"_id":"bbbbbbbbbbbbbbbb","name":"Fireball","type":"spell"})),
    ],false).unwrap();
    let input = record(
        "deities",
        "Item",
        json!({"_id":"cccccccccccccccc","type":"deity","system":{"spells":{"5":"Compendium.pf2e.spells.Item.Fireball","7":"Compendium.pf2e.absent.Item.Fireball"}}}),
    );
    let SourceNodeView::Item(item) =
        SourceQueryView::new(input.record.source(), "deities", "").source
    else {
        panic!("deity");
    };
    let mut body = reference_profiles::item(item).unwrap();
    reference_profiles::resolve_links(&mut body, &retrieval).unwrap();
    let RecordBodyView::Deity(v) = body else {
        panic!("deity");
    };
    let spells = v.spells.value.unwrap();
    let matched = spells
        .iter()
        .find(|spell| spell.level.value.as_ref().unwrap().as_u64() == Some(5))
        .unwrap();
    assert_eq!(
        matched.navigation.as_ref().unwrap().record_key,
        "spells:aaaaaaaaaaaaaaaa"
    );
    assert_eq!(matched.navigation.as_ref().unwrap().spell_rank, Some(5));
    assert_eq!(matched.name.value.as_deref(), Some("Fireball"));
    assert!(
        spells
            .iter()
            .find(|spell| spell.level.value.as_ref().unwrap().as_u64() == Some(7))
            .unwrap()
            .navigation
            .is_none()
    );
}

#[test]
fn campaign_prerequisites_share_attributed_content_selection() {
    let input = record(
        "campaign",
        "Item",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"campaignFeature","system":{"prerequisites":{"value":[{"value":"Loyalty 14"},{"value":"trained in Politics"}]},"actionType":{"value":"passive"},"frequency":{"max":2,"per":"day"}}}),
    );
    let node = SourceQueryView::new(input.record.source(), "campaign", "").source;
    let selected = node
        .content_selections()
        .into_iter()
        .filter(|field| field.role == atlas_record::source_record::SourceContentRole::Prerequisite)
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].field, "/system/prerequisites/value/0/value");
    assert_eq!(
        selected[1].text.value().map(String::as_str),
        Some("trained in Politics")
    );
    let SourceNodeView::Item(item) = node else {
        panic!("item");
    };
    assert!(matches!(
        selected_item_body(item),
        SelectedItemBody::Activity { .. }
    ));
    let activity = actor::authored_activity(
        item,
        RecordNavigationView {
            record_key: "campaign:aaaaaaaaaaaaaaaa".into(),
            owners: vec![],
            spell_rank: None,
            field: None,
            passage: None,
            source_fingerprint: None,
        },
    );
    assert_eq!(
        activity
            .frequency
            .value
            .unwrap()
            .maximum
            .value
            .unwrap()
            .as_u64(),
        Some(2)
    );
}

#[test]
fn reference_profiles_use_vehicle_defenses_and_army_maximum_not_current_hp() {
    let input = record(
        "vehicles",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"vehicle","system":{"attributes":{"ac":{"value":10},"hp":{"value":3,"max":16},"hardness":5,"collisionDC":{"value":14},"collisionDamage":{"value":"2d4"}},"details":{"crew":"1 pilot","speed":"swim 20 feet (rowed)","price":15}}}),
    );
    let node = SourceQueryView::new(input.record.source(), "vehicles", "").source;
    let RecordBodyView::Vehicle(v) = reference_profiles::actor(&input.record, node).unwrap() else {
        panic!("vehicle");
    };
    assert_eq!(v.defenses.armor_class.value.unwrap().as_u64(), Some(10));
    assert_eq!(v.defenses.hit_points.value.unwrap().as_u64(), Some(16));
    assert_eq!(v.collision_damage.value.as_deref(), Some("2d4"));
    let input = record(
        "armies",
        "Actor",
        json!({"_id":"bbbbbbbbbbbbbbbb","type":"army","system":{"attributes":{"hp":{"value":1,"max":4,"routThreshold":2}},"weapons":{"melee":{"name":"Weapons","potency":0},"ranged":null}}}),
    );
    let node = SourceQueryView::new(input.record.source(), "armies", "").source;
    let RecordBodyView::Army(v) = reference_profiles::actor(&input.record, node).unwrap() else {
        panic!("army");
    };
    assert_eq!(v.hit_points.value.unwrap().as_u64(), Some(4));
    assert_eq!(v.rout_threshold.value.unwrap().as_u64(), Some(2));
    assert_eq!(v.ranged_weapon.state, QueryFieldState::Null);
}

#[test]
fn creature_reading_preserves_supplied_movement_languages_and_exact_owned_effects() {
    let npc = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Source creature",
    "system":{"attributes":{"speed":{"value":20,"details":"suction","otherSpeeds":[{"type":"climb","value":20}]}},"details":{"languages":{"value":["common"]}}},
    "items":[
      {"_id":"passive0000000000","name":"Passive ward","type":"action","system":{"actionType":{"value":"passive"},"category":"defensive"}},
      {"_id":"aura000000000000","name":"Offensive aura","type":"action","system":{"actionType":{"value":"passive"},"category":"offensive"}},
      {"_id":"reaction00000000","name":"React","type":"action","system":{"actionType":{"value":"reaction"},"category":"defensive"}},
      {"_id":"active00000000000","name":"Siphon Life","type":"action","system":{"slug":"siphon-life","actionType":{"value":"action"},"actions":{"value":1},"category":"offensive"}},
      {"_id":"unknown000000000","name":"Unclassified","type":"action","system":{}},
      {"_id":"duplicate0000000","name":"First copy","type":"action","system":{"slug":"ambiguous"}},
      {"_id":"duplicate0000001","name":"Second copy","type":"action","system":{"slug":"ambiguous"}},
      {"_id":"strike0000000000","name":"Hand","type":"melee","system":{"range":{"increment":100,"max":null},"attackEffects":{"value":["siphon-life","ambiguous","unresolved"]}}}
    ]});
    let pc = json!({"_id":"bbbbbbbbbbbbbbbb","type":"character","name":"Character",
      "system":{"details":{"languages":{"value":["aklo","common"]}}}});
    let f = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        move || {
            Ok(prepare_source_fixture(
                vec![
                    record("actors", "Actor", npc.clone()),
                    record("actors", "Actor", pc.clone()),
                ],
                false,
            )?)
        },
    ));
    let detail = f.worker.record_detail("actors:aaaaaaaaaaaaaaaa").unwrap();
    let RecordBodyView::Creature(actor) = &detail.presentation.body else {
        panic!("actor")
    };
    assert_eq!(actor.movement_details.value.as_deref(), Some("suction"));
    let activities = actor.activities.value.as_ref().unwrap();
    assert_eq!(
        activities
            .iter()
            .take(5)
            .map(|a| a.ability_group)
            .collect::<Vec<_>>(),
        vec![
            Some(ActorAbilityGroupView::Supporting),
            Some(ActorAbilityGroupView::Primary),
            Some(ActorAbilityGroupView::Reaction),
            Some(ActorAbilityGroupView::Primary),
            Some(ActorAbilityGroupView::Unclassified)
        ]
    );
    assert_eq!(
        activities[1].title, "Offensive aura",
        "source order is retained"
    );
    assert_eq!(activities[3].title, "Siphon Life");
    assert!(
        activities[3].reading_order < activities[1].reading_order,
        "active choices precede offensive passives in the reading group"
    );
    let range = activities[7].strike_range.value.as_ref().unwrap();
    assert_eq!(range.increment.value, Some(100.into()));
    assert_eq!(
        range.maximum.state,
        atlas_domain::QueryFieldState::NotApplicable
    );
    let effects = activities[7].strike_effects.value.as_ref().unwrap();
    assert_eq!(effects[0].name.value.as_deref(), Some("Siphon Life"));
    assert_eq!(
        effects[0].navigation.as_ref(),
        Some(&activities[3].navigation)
    );
    assert_eq!(
        effects[1].authored_target.value.as_deref(),
        Some("ambiguous")
    );
    assert!(effects[1].navigation.is_none());
    assert!(effects[2].navigation.is_none());
    let selected = f
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: "actors:aaaaaaaaaaaaaaaa".into(),
            owners: activities[7].navigation.owners.clone(),
            spell_rank: None,
            fields: vec![],
            passage: None,
            source_fingerprint: activities[7].navigation.source_fingerprint.clone(),
        })
        .unwrap();
    let RecordBodyView::Activity(strike) = selected.presentation.body else {
        panic!("strike")
    };
    assert_eq!(strike.strike_effects.value, Some(effects.clone()));
    assert_eq!(strike.strike_range.value.as_ref(), Some(range));
    let character = f.worker.record_detail("actors:bbbbbbbbbbbbbbbb").unwrap();
    let RecordBodyView::Creature(character) = character.presentation.body else {
        panic!("character")
    };
    assert_eq!(
        character.languages.value,
        Some(
            ["aklo", "common"]
                .into_iter()
                .map(|value| ReferenceValueView {
                    value: value.into(),
                    label: value.into(),
                    help: None,
                })
                .collect()
        )
    );
    assert_eq!(character.maximum_hp.state, QueryFieldState::NotApplicable);
    assert_eq!(character.maximum_hp.value, None);
}

#[test]
fn parity_skill_qualifications_keep_boolean_context_and_unavailable_fields() {
    let input = record(
        "test",
        "Actor",
        json!({"_id":"actor00000000000","type":"npc","system":{"skills":{"arcana":{"base":9,"special":[
            {"base":13,"label":"Magic","predicate":["identify-magic",{"or":["target:trait:undead",{"not":"target:trait:living"}]}]},
            {"base":15,"label":"Incomplete","predicate":[{"or":["magic"],"unexpected":true}]},
            {"base":10,"label":"No predicate"},
            {"base":11,"label":"Null predicate","predicate":null},
            {"base":12,"label":"Blank predicate","predicate":[" "]}
        ]}}}}),
    );
    let body = actor::authored_actor(
        &input.record,
        input.record.node_at(&[]).unwrap(),
        "fixture",
        None,
    );
    let values = body.skills.value.unwrap()[0]
        .conditional
        .value
        .clone()
        .unwrap();
    assert_eq!(
        values[0].qualification.value.as_deref(),
        Some("all of (identify-magic; any of (target:trait:undead; not (target:trait:living)))")
    );
    assert_eq!(values[1].qualification.state, QueryFieldState::Invalid);
    assert_eq!(values[2].qualification.state, QueryFieldState::Missing);
    assert_eq!(values[3].qualification.state, QueryFieldState::Null);
    assert_eq!(values[4].qualification.state, QueryFieldState::Invalid);
}

#[test]
fn parity_consumable_details_keep_meaningful_intrinsic_facts() {
    let input = record(
        "test",
        "Item",
        json!({"_id":"item000000000000","type":"consumable","system":{"baseItem":"alchemical-bomb","hp":{"max":12},"hardness":3,"uses":{"autoDestroy":false,"value":2,"max":3}}}),
    );
    let SourceNodeView::Item(item) = input.record.node_at(&[]).unwrap() else {
        panic!("item")
    };
    let view = item_reference::consumable(item).unwrap();
    let base = physical(item).base_type.value.unwrap();
    assert_eq!(base.value, "alchemical-bomb");
    assert_eq!(base.label, "Alchemical Bomb");
    assert_eq!(view.maximum_hp.value, Some(12.into()));
    assert_eq!(view.hardness.value, Some(3.into()));
    assert_eq!(view.auto_destroy.value, Some(false));
    assert_eq!(view.source_uses.value, Some(2.into()));
}

#[test]
fn embedded_publication_edition_uses_its_own_source_metadata() {
    for (publication, expected) in [
        (
            json!({"remaster":false}),
            Some(atlas_app_model::RecordEditionView::Legacy),
        ),
        (
            json!({"remaster":true}),
            Some(atlas_app_model::RecordEditionView::Remaster),
        ),
        (json!({}), None),
        (json!({"remaster":null}), None),
        (json!({"remaster":"true"}), None),
    ] {
        let source = json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Actor",
            "system":{"details":{"publication":{"remaster":true}}},
            "items":[{"_id":"bbbbbbbbbbbbbbbb","name":"Local action","type":"action",
                "system":{"publication":publication,"description":{"value":"<p>Action.</p>"}}}]});
        let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
            Ok(prepare_source_fixture(
                vec![record("actors", "Actor", source.clone())],
                false,
            )?)
        });
        let f = fixture_worker_with_executor(executor);
        let selected = f
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: None,
                record_key: "actors:aaaaaaaaaaaaaaaa".into(),
                owners: vec![OwnedContentLocator {
                    collection: "/items".into(),
                    identity: atlas_domain::OwnedContentIdentity::Stable("bbbbbbbbbbbbbbbb".into()),
                }],
                fields: vec![],
                passage: None,
                source_fingerprint: None,
            })
            .unwrap();
        assert_eq!(
            selected.record.edition,
            Some(atlas_app_model::RecordEditionView::Remaster)
        );
        assert_eq!(selected.presentation.identity.edition, expected);
        assert!(matches!(
            selected.remaster_relationships,
            atlas_app_model::RelatedCategoryView::Empty
        ));
    }
}

#[test]
fn strike_effect_links_use_owned_items_before_the_exact_glossary() {
    use atlas_search::test_support::{
        ReferencePreparation, hash, input, prepare_input_fixture, reference_inventory_identity,
    };
    const GLOSSARY: &str = "bestiary-ability-glossary-srd";
    const ACTOR: &str = "actors:actor00000000001";
    let worker = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            let mut records = vec![record(
                "actors",
                "Actor",
                json!({
                    "_id": "actor00000000001", "type": "npc", "name": "Necrohusk",
                    "items": [
                        {"type":"action","name":"Vile Innards","system":{"slug":null}},
                        {"_id":"alias00000000001","type":"action","name":"Renamed Ability","system":{"slug":"original-name"}},
                        {"_id":"draft00000000001","type":"consumable","name":"Bottled Fog","system":{}},
                        {"_id":"first00000000001","type":"action","name":"Ambiguous"},
                        {"_id":"second0000000001","type":"action","name":"First Copy","system":{"slug":"duplicate"}},
                        {"_id":"third00000000001","type":"action","name":"Second Copy","system":{"slug":"duplicate"}},
                        {"_id":"wrong00000000001","type":"action","name":"Malformed","system":{"slug":3}},
                        {"_id":"cond000000000001","type":"condition","name":"Renamed Condition","system":{"slug":"off-guard"}},
                        {"_id":"fist000000000001","type":"melee","name":"Grab","system":{"slug":"grab"}},
                        {"_id":"strike0000000001","type":"melee","name":"Ichor Spit","system":{"attackEffects":{"value":[
                            "Vile Innards","OriginalName","bottled-fog","grab","Grab","duplicate",
                            "glossary-collision","unrelated","ambiguous","malformed","vile-innards","off-guard"
                        ]}}}
                    ]
                }),
            )];
            for (pack, id, name) in [
                (GLOSSARY, "grab000000000001", "Grab"),
                (GLOSSARY, "duplicate0000001", "Duplicate"),
                (GLOSSARY, "vile000000000002", "Vile Innards"),
                (GLOSSARY, "collision0000001", "Glossary Collision"),
                (GLOSSARY, "collision0000002", "Glossary-Collision"),
                (
                    "bestiary-family-ability-glossary",
                    "other00000000001",
                    "Unrelated",
                ),
            ] {
                records.push(record(
                    pack,
                    "Item",
                    json!({
                        "_id":id,"type":"action","name":name,"system":{}
                    }),
                ));
            }
            let mut data = input(records, false);
            let (expected_entry_count, entry_keys_sha256) =
                reference_inventory_identity(std::iter::empty())?;
            data.context.reference_preparation = Some(ReferencePreparation {
                source_package: Some("pf2e".into()),
                pack_systems: Default::default(),
                recipe: "test".into(),
                input_hash: hash(b"test"),
                coverage: atlas_search::ReferenceCoverage::Complete,
                expected_entry_count,
                entry_keys_sha256,
            });
            Ok(prepare_input_fixture(data)?)
        },
    ));
    let detail = worker.worker.record_detail(ACTOR).unwrap();
    let activities = actor(&detail.presentation)
        .activities
        .value
        .as_ref()
        .unwrap();
    let strike = activities.iter().find(|a| a.title == "Ichor Spit").unwrap();
    let effects = strike.strike_effects.value.as_ref().unwrap();
    let expected = [
        ("Vile Innards", "Vile Innards", Some(ACTOR)),
        ("OriginalName", "Renamed Ability", Some(ACTOR)),
        ("bottled-fog", "Bottled Fog", Some(ACTOR)),
        (
            "grab",
            "Grab",
            Some("bestiary-ability-glossary-srd:grab000000000001"),
        ),
        ("Grab", "Grab", None),
        ("duplicate", "duplicate", None),
        ("glossary-collision", "glossary-collision", None),
        ("unrelated", "unrelated", None),
        ("ambiguous", "ambiguous", None),
        ("malformed", "malformed", None),
        ("vile-innards", "Vile Innards", Some(ACTOR)),
        ("off-guard", "Renamed Condition", Some(ACTOR)),
    ];
    assert_eq!(
        effects
            .iter()
            .map(|e| (
                e.authored_target.value.as_deref().unwrap(),
                e.name.value.as_deref().unwrap(),
                e.navigation.as_ref().map(|n| n.record_key.as_str()),
            ))
            .collect::<Vec<_>>(),
        expected,
    );
    assert_eq!(
        effects[0].navigation.as_ref(),
        Some(
            &activities
                .iter()
                .find(|a| a.title == "Vile Innards")
                .unwrap()
                .navigation
        )
    );
    assert!(
        effects[0]
            .navigation
            .as_ref()
            .unwrap()
            .source_fingerprint
            .is_some()
    );
    assert!(effects[3].navigation.as_ref().unwrap().owners.is_empty());
    let selected = worker
        .worker
        .record_detail_at(RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            record_key: ACTOR.into(),
            owners: strike.navigation.owners.clone(),
            spell_rank: None,
            fields: vec![],
            passage: None,
            source_fingerprint: strike.navigation.source_fingerprint.clone(),
        })
        .unwrap();
    let RecordBodyView::Activity(selected) = selected.presentation.body else {
        panic!("expected selected strike");
    };
    assert_eq!(selected.strike_effects, strike.strike_effects);
}

#[test]
fn journal_outline_groups_in_authored_order_without_readdressing_ordinal_pages() {
    let page = |name: &str, sort: i64, level: u8, html: &str| {
        json!({"name":name, "sort":sort, "title":{"show":true, "level":level},
            "type":"text","text":{"format":1,"content":html}})
    };
    let mut hidden = page("Hidden body title", 10, 2, "");
    hidden["title"]["show"] = json!(false);
    let mut markdown = page("Markdown", 12, 2, "");
    markdown["text"] = json!({"format":2, "markdown":"some source"});
    let pages = vec![
        page("Elf", 2, 2, "Elf"),
        page("Common", 1, 1, "  "),
        page("Dwarf", 2, 2, "Dwarf"),
        page("Running the Game", 3, 1, "<p>Sources: GM Core</p>"),
        page("Simple DCs", 4, 2, "DCs"),
        page("Image", 5, 2, "<img src='example.png'>"),
        page("Detail", 6, 3, "detail"),
        page(
            "Reference",
            7,
            2,
            "@UUID[Compendium.pf2e.journals.JournalEntry.aaaaaaaaaaaaaaaa]",
        ),
        page("Detail", 8, 3, "detail"),
        hidden,
        page("Detail", 11, 3, "detail"),
        markdown,
        page("Detail", 13, 3, "detail"),
        page("Empty standalone", 14, 1, ""),
    ];
    let input = record(
        "journals",
        "JournalEntry",
        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Journal","pages":pages}),
    );
    let entries = journal::contents(&input.record, "snapshot").value.unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|e| (e.link.title.as_str(), e.parent_index))
            .collect::<Vec<_>>(),
        [
            ("Common", None),
            ("Elf", Some(0)),
            ("Dwarf", Some(0)),
            ("Running the Game", None),
            ("Simple DCs", Some(3)),
            ("Image", Some(3)),
            ("Detail", Some(5)),
            ("Reference", Some(3)),
            ("Detail", Some(7)),
            ("Hidden body title", Some(3)),
            ("Detail", Some(9)),
            ("Markdown", Some(3)),
            ("Detail", Some(11)),
            ("Empty standalone", None),
        ]
    );
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.is_heading_only)
            .map(|e| e.link.title.as_str())
            .collect::<Vec<_>>(),
        ["Common"]
    );
    assert_eq!(
        entries[0].link.navigation.owners[0].identity,
        atlas_domain::OwnedContentIdentity::SnapshotLocal { index: 1 }
    );
    assert_eq!(
        entries[0].link.navigation.source_fingerprint.as_deref(),
        Some("snapshot")
    );
}

#[test]
fn sole_journal_page_reuses_the_exact_read_and_keeps_root_ownership() {
    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "journals",
                        "JournalEntry",
                        json!({"_id":"aaaaaaaaaaaaaaaa","name":"Card","pages":[
                            {"name":"Card","type":"text","title":{"show":false,"level":1},"text":{"format":1,"content":"<h1>Outcome</h1><p>@UUID[Compendium.pf2e.actions.Item.bbbbbbbbbbbbbbbb]</p>"}}
                        ]}),
                    ),
                    record(
                        "actions",
                        "Item",
                        json!({"_id":"bbbbbbbbbbbbbbbb","name":"An Action","type":"action"}),
                    ),
                    record(
                        "journals",
                        "JournalEntry",
                        json!({"_id":"cccccccccccccccc","name":"Art","pages":[
                            {"_id":"dddddddddddddddd", "name":"Painting","type":"image","image":{"caption":"Landscape"},"src":"paint.webp"}
                        ]}),
                    ),
                ],
                false,
            )?)
        },
    ));
    let request: RecordDetailRequest = serde_json::from_value(
        json!({"record_key":"journals:aaaaaaaaaaaaaaaa","include_section_rendering":true}),
    )
    .unwrap();
    for (detail, should_inline) in [
        (crate::RecordReadDetail::Summary, false),
        (
            crate::RecordReadDetail::Standard {
                include_grants: false,
            },
            true,
        ),
        (crate::RecordReadDetail::Full, true),
    ] {
        let (root, _) = fixture
            .worker
            .record_read_at(request.clone(), detail, vec![])
            .unwrap();
        assert_eq!(fixture.worker.last_read_metrics().source_body_decodes, 1);
        assert!(root.selected.owners.is_empty());
        assert!(root.presentation.content.is_empty());
        assert!(root.relationships.is_empty());
        let RecordBodyView::Journal(journal) = root.presentation.body else {
            panic!("journal")
        };
        assert_eq!(journal.inline_page.is_some(), should_inline);
        let Some(inline) = journal.inline_page else {
            continue;
        };
        let entries = journal.pages.value.unwrap();
        let navigation = &entries[0].link.navigation;
        assert!(navigation.source_fingerprint.is_some());
        let child = fixture
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                owners: navigation.owners.clone(),
                source_fingerprint: navigation.source_fingerprint.clone(),
                ..request.clone()
            })
            .unwrap();
        assert_eq!(child.selected, *navigation);
        assert_eq!(
            child.presentation.body,
            RecordBodyView::JournalPage(Box::new(inline.page))
        );
        assert_eq!(child.presentation.content, inline.content);
        assert!(
            inline
                .content
                .iter()
                .any(|f| f.locator.owners == navigation.owners && f.section_rendering.is_some())
        );
        assert!(inline.relationships.iter().any(|r| {
            r.destination
                .record_target()
                .is_some_and(|n| n.record_key == "actions:bbbbbbbbbbbbbbbb")
        }));
        assert_eq!(child.relationships, inline.relationships);
        assert_eq!(
            child.relationships_truncated,
            inline.relationships_truncated
        );
    }
    let art = fixture
        .worker
        .record_detail("journals:cccccccccccccccc")
        .unwrap();
    let RecordBodyView::Journal(journal) = art.presentation.body else {
        panic!("journal")
    };
    let inline = journal.inline_page.unwrap();
    assert_eq!(
        inline.page.media_notice.as_deref(),
        Some("Media preview unavailable (image).")
    );
    assert!(inline.content.iter().any(
        |field| matches!(&field.body, PreparedFieldBodyView::Plain { text } if text == "Landscape")
    ));
}

#[test]
fn creature_identification_shows_known_dc_or_skills_and_excludes_other_actors() {
    let f =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 16, || {
            Ok(prepare_source_fixture(
                [
                    (
                        "recallbrainchild",
                        "npc",
                        json!({"rarity":"rare","value":["illusion","mental"]}),
                    ),
                    ("recallnorarity01", "npc", json!({"value":["construct"]})),
                    (
                        "recallcharacter1",
                        "character",
                        json!({"rarity":"common","value":["humanoid"]}),
                    ),
                ]
                .into_iter()
                .map(|(id, kind, traits)| {
                    record(
                        "actors",
                        "Actor",
                        json!({"_id":id,"name":id,"type":kind,"system":{
                            "details":{"level":{"value":11}},
                            "traits":traits
                        }}),
                    )
                })
                .collect(),
                false,
            )?)
        }));
    let detail = f.worker.record_detail("actors:recallbrainchild").unwrap();
    let recall = actor(&detail.presentation)
        .recall_knowledge
        .as_ref()
        .unwrap();
    assert!(recall.skills.is_empty());
    assert_eq!(recall.dc.as_ref().unwrap().value, 33);

    let detail = f.worker.record_detail("actors:recallnorarity01").unwrap();
    let recall = actor(&detail.presentation)
        .recall_knowledge
        .as_ref()
        .unwrap();
    assert_eq!(recall.skills.len(), 2);
    assert!(recall.dc.is_none());

    let detail = f.worker.record_detail("actors:recallcharacter1").unwrap();
    let actor = actor(&detail.presentation);
    assert!(actor.recall_knowledge.is_none());
    assert!(
        serde_json::to_value(actor)
            .unwrap()
            .get("recall_knowledge")
            .is_none()
    );
}
