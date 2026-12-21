use super::parse_where;
use super::tests::{database, result};
use crate::foundation_tests::record;
use atlas_record::source_content::{ContentAudience, ContentVisibilityRule};
use atlas_record::source_record::prepare_record_content;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn fixtures(records: Vec<(&str, Value)>) -> Connection {
    let db = database();
    let mut ids = crate::projections::ProjectionIds::default();
    for (index, (kind, mut raw)) in records.into_iter().enumerate() {
        let id = i64::try_from(index + 1).unwrap();
        raw["_id"] = json!(format!("{id:016}"));
        raw["name"] = json!(format!("Fixture {id}"));
        let mut input = record("test", kind, raw);
        input.content = prepare_record_content(
            &input.record,
            ContentAudience {
                include_gm: false,
                include_owner: false,
                implicit_check_dc: ContentVisibilityRule::Gm,
            },
            None,
            None,
        );
        db.execute(
            "INSERT INTO record_identity(id,key,availability) VALUES(?,?,'available')",
            params![id, input.record.key().to_string()],
        )
        .unwrap();
        let creation = atlas_record::progression::CreationInput::read(&input.record);
        let prepared = creation.project(
            creation
                .authored(
                    &atlas_record::progression::RuleInputs::read(&input.record),
                    None,
                )
                .as_ref(),
            &[],
        );
        for row in crate::projections::root_rows(&input, "Test", id, &mut ids, &prepared).unwrap() {
            row.insert(&db).unwrap();
        }
    }
    db
}

#[test]
fn backgrounds_combine_skill_and_boost_options_with_nested_or() {
    let free = json!({"value":["str","dex","con","int","wis","cha"]});
    let direct = json!({"value":["medicine"]});
    let choice = json!({
        "key":"ChoiceSet","flag":"training",
        "choices":[
            {"label":"Medicine","value":{"skill":"medicine"},"predicate":["skill:medicine:rank:0"]},
            {"label":"Society","value":{"skill":"society"}}
        ]
    });
    let upgrade = json!({
        "key":"ActiveEffectLike","mode":"upgrade","value":1,
        "path":"system.skills.{item|flags.system.rulesSelections.training.skill}.rank"
    });
    let db = fixtures(vec![
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["cha","int"]},"1":free},"trainedSkills":direct}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["int","wis"]},"1":free},"trainedSkills":{"value":[]},"rules":[choice,upgrade]}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["cha"]},"1":{"value":[]}},"trainedSkills":direct}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["str","wis"]}},"trainedSkills":direct}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["cha"]}},"trainedSkills":{"value":[]},"rules":[choice,choice,upgrade]}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":["cha"]},"1":{"value":null}}}}),
        ),
        (
            "Item",
            json!({"type":"background","system":{"boosts":{"0":{"value":null},"1":free}}}),
        ),
    ]);
    assert_eq!(
        result(&db, "'cha' in background.restricted_attribute_boosts"),
        vec![1, 3, 5]
    );
    assert_eq!(
        result(&db, "background.has_free_attribute_boost == true"),
        vec![1, 2, 7]
    );
    assert_eq!(
        result(&db, "background.has_free_attribute_boost == false"),
        vec![3, 4, 5]
    );
    assert_eq!(
        result(&db, "'medicine' in background.skill_training"),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        result(&db, "'society' in background.skill_training"),
        vec![2]
    );
    assert_eq!(
        result(
            &db,
            "kind == 'background' && 'medicine' in background.skill_training && ('cha' in background.restricted_attribute_boosts || background.has_free_attribute_boost == true)"
        ),
        vec![1, 2, 3]
    );
}

#[test]
fn ancestries_classes_and_deities_use_authored_family_facts() {
    let db = fixtures(vec![
        (
            "Item",
            json!({"type":"ancestry","system":{"vision":"darkvision","speed":25,"hp":8,"alternateAncestryBoosts":["cha","con"],"boosts":{"0":{"value":["str"]},"1":{"value":["str","dex","con","int","wis","cha"]}},"flaws":{"0":{"value":["int"]}}}}),
        ),
        (
            "Item",
            json!({"type":"class","system":{"keyAbility":{"value":["str","dex"]},"attacks":{"martial":2},"defenses":{"heavy":0}}}),
        ),
        (
            "Item",
            json!({"type":"class","system":{"keyAbility":{"value":[]},"defenses":{"heavy":1}}}),
        ),
        (
            "Item",
            json!({"type":"deity","system":{"category":"deity","skill":["religion"],"weapons":["longsword"],"sanctification":{"modal":"can","what":["holy","unholy"]}}}),
        ),
        (
            "Item",
            json!({"type":"deity","system":{"category":"pantheon","sanctification":null}}),
        ),
        (
            "Item",
            json!({"type":"deity","system":{"sanctification":{"modal":"must","what":["holy"]}}}),
        ),
        ("Item", json!({"type":"deity","system":{}})),
    ]);
    assert_eq!(
        result(
            &db,
            "ancestry.vision == 'darkvision' && ancestry.land_speed >= 25 && ancestry.starting_hp == 8 && 'str' in ancestry.default_boosts && 'int' in ancestry.default_flaws"
        ),
        vec![1]
    );
    assert_eq!(
        result(&db, "'cha' in ancestry.default_boosts"),
        Vec::<i64>::new()
    );
    assert_eq!(
        result(
            &db,
            "'dex' in class.key_attributes && class.starting_proficiency.martial_weapons == 'expert' && class.starting_proficiency.heavy_armor == 'untrained'"
        ),
        vec![2]
    );
    assert_eq!(
        result(&db, "class.starting_proficiency.heavy_armor == 'trained'"),
        vec![3]
    );
    assert_eq!(
        result(
            &db,
            "'longsword' in deity.favored_weapons && 'religion' in deity.divine_skills && deity.category == 'deity' && deity.sanctification.requirement == 'optional' && 'unholy' in deity.sanctification.options"
        ),
        vec![4]
    );
    assert_eq!(
        result(&db, "deity.sanctification.requirement == 'none'"),
        vec![5]
    );
    assert_eq!(
        result(
            &db,
            "deity.sanctification.requirement == 'required' && 'holy' in deity.sanctification.options"
        ),
        vec![6]
    );
    assert_eq!(
        result(
            &db,
            "availability['deity.sanctification.requirement'] == 'missing'"
        ),
        vec![7]
    );
}

#[test]
fn hazard_skills_come_from_visible_disable_checks_only() {
    let db = fixtures(vec![
        (
            "Actor",
            json!({"type":"hazard","system":{"details":{
                "disable":"<p>@Check[type:arcana,nature,thievery|dc:20] or Medicine prose.</p><p data-visibility='gm'>@Check[religion|dc:22]</p>",
                "routine":"<p>@Check[athletics|dc:22]</p>"
            }}}),
        ),
        (
            "Actor",
            json!({"type":"hazard","system":{"details":{"disable":"<p data-visibility='gm'>@Check[religion|dc:22]</p>"}}}),
        ),
        (
            "Actor",
            json!({"type":"hazard","system":{"details":{"disable":""}}}),
        ),
        ("Actor", json!({"type":"hazard","system":{"details":{}}})),
    ]);
    for skill in ["arcana", "nature", "thievery"] {
        assert_eq!(
            result(&db, &format!("'{skill}' in hazard.disable_skills")),
            vec![1]
        );
    }
    for skill in ["athletics", "religion", "medicine"] {
        assert!(result(&db, &format!("'{skill}' in hazard.disable_skills")).is_empty());
    }
    assert_eq!(
        result(&db, "availability['hazard.disable_skills'] == 'value'"),
        vec![1, 2, 3]
    );
    assert_eq!(
        result(&db, "availability['hazard.disable_skills'] == 'missing'"),
        vec![4]
    );
}

#[test]
fn casting_range_distinguishes_touch_distance_and_unknown_in_both_scopes() {
    let mixed = json!({"_id":"mixed00000000000","type":"spell","system":{"range":{"value":"touch or 30 feet"}}});
    let db = fixtures(vec![
        (
            "Item",
            json!({"type":"spell","system":{"range":{"value":"Touch"}}}),
        ),
        (
            "Item",
            json!({"type":"spell","system":{"range":{"value":"1 mile"}}}),
        ),
        ("Item", mixed.clone()),
        (
            "Item",
            json!({"type":"spell","system":{"range":{"value":"30 feet (burst only)"}}}),
        ),
        ("Actor", json!({"type":"npc","items":[mixed]})),
        (
            "Item",
            json!({"type":"spell","system":{"range":{"value":""}}}),
        ),
    ]);
    assert_eq!(result(&db, "spell.touch_range == true"), vec![1, 3]);
    assert_eq!(result(&db, "spell.touch_range == false"), vec![2]);
    assert_eq!(result(&db, "spell.cast_range >= 30"), vec![2, 3]);
    assert_eq!(
        result(
            &db,
            "embedded.spells.exists(s, s.spell.cast_range == 30 && s.spell.touch_range == true)"
        ),
        vec![5]
    );
}

fn spell(system: Value) -> (&'static str, Value) {
    ("Item", json!({"type":"spell","system":system}))
}

#[test]
fn spell_cast_actions_match_listed_costs_from_base_and_override_forms() {
    let db = fixtures(vec![
        spell(json!({"time":{"value":"1"}})),
        spell(json!({"time":{"value":"2"},"level":{"value":2}})),
        spell(json!({"time":{"value":"3"}})),
        spell(json!({"time":{"value":"1 or 2"}})),
        spell(json!({"time":{"value":"1 to 3"}})),
        spell(json!({"time":{"value":"2 or 3"}})),
        spell(json!({"time":{"value":"0"}})),
        spell(json!({"time":{"value":"Reaction"}})),
        spell(json!({"time":{"value":"1 minute"}})),
        spell(json!({"time":{"value":"2 to 2 rounds"},"overlays":{
            "short":{"overlayType":"override","system":{"time":{"value":"2 to 3"}}},
            "long":{"overlayType":"override","system":{"time":{}}}
        }})),
        spell(
            json!({"time":{"value":"2"},"overlays":{"unknown":{"overlayType":"override","system":18}}}),
        ),
        spell(json!({"time":{"value":"1 action when targeted"}})),
        spell(json!({})),
        spell(json!({"time":{"value":"1 minute"},"ritual":{}})),
        spell(json!({"time":{"value":"1 or 3"}})),
    ]);

    for (query, expected) in [
        ("'one_action' in spell.cast_actions", vec![1, 4, 5, 15]),
        (
            "'two_actions' in spell.cast_actions",
            vec![2, 4, 5, 6, 10, 11],
        ),
        (
            "'three_actions' in spell.cast_actions",
            vec![3, 5, 6, 10, 15],
        ),
        (
            "'one_action' in spell.cast_actions || 'two_actions' in spell.cast_actions",
            vec![1, 2, 4, 5, 6, 10, 11, 15],
        ),
        (
            "'one_action' in spell.cast_actions && 'two_actions' in spell.cast_actions",
            vec![4, 5],
        ),
        (
            "!('three_actions' in spell.cast_actions)",
            vec![1, 2, 4, 7, 8, 9],
        ),
        ("'free' in spell.cast_actions", vec![7]),
        ("'reaction' in spell.cast_actions", vec![8]),
        ("'longer' in spell.cast_actions", vec![9, 10]),
        (
            "'longer' in spell.cast_actions && !('one_action' in spell.cast_actions)",
            vec![9, 10],
        ),
        (
            "'two_actions' in spell.cast_actions && spell.rank == 2",
            vec![2],
        ),
        ("spell.casting_form == 'one_or_two'", vec![4]),
        ("spell.casting_form == 'two_actions'", vec![2, 11]),
        ("availability['spell.cast_actions'] == 'invalid'", vec![12]),
        ("availability['spell.cast_actions'] == 'missing'", vec![13]),
        (
            "availability['spell.cast_actions'] == 'not_applicable'",
            vec![14],
        ),
    ] {
        assert_eq!(result(&db, query), expected, "{query}");
    }

    let query =
        parse_where("spell.casting_form == 'one_or_two' || spell.casting_form == 'one_to_three'")
            .unwrap();
    let counts = crate::discovery::field_values(
        &db,
        None,
        &crate::discovery::QueryValuesRequest {
            only_matching: true,
            field: "spell.cast_actions".into(),
            clause_id: None,
            query,
            context: Default::default(),
            text: None,
            offset: 0,
            limit: 20,
        },
    )
    .unwrap();
    let atlas_domain::QueryFacetOutcome::Available { value } = counts else {
        panic!("expected counts for available spell casting options");
    };
    let count = |choice: &str| {
        value
            .options
            .iter()
            .find(|entry| entry.value == atlas_domain::QueryLiteral::String(choice.to_owned()))
            .unwrap()
            .distinct_roots
    };
    assert_eq!(count("one_action"), 2);
    assert_eq!(count("two_actions"), 2);
    assert_eq!(count("three_actions"), 1);
}

#[test]
fn spell_defense_filters_preserve_foundry_defaults_and_unknown_members() {
    let db = fixtures(vec![
        spell(json!({"ritual":null,"defense":null,"traits":{"value":["attack"]}})),
        spell(
            json!({"ritual":null,"defense":{"save":{"statistic":"fortitude"}},
                     "traits":{"value":["attack"]}}),
        ),
        spell(
            json!({"ritual":null,"defense":{"passive":{"statistic":"reflex-dc"}},
                     "traits":{"value":["attack"]}}),
        ),
        spell(json!({"ritual":null,"defense":null,"traits":{"value":[]}})),
        spell(json!({"ritual":{},"defense":null,"traits":{"value":["attack"]}})),
        spell(
            json!({"ritual":null,"defense":{"save":{"statistic":"fortitude"}},
                     "traits":{"value":[]},"overlays":{"unknown":{"overlayType":"override","system":18}}}),
        ),
        spell(json!({"ritual":null,"defense":42,"traits":{"value":[]}})),
    ]);

    assert_eq!(result(&db, "'ac' in spell.recorded_defenses"), vec![1, 2]);
    assert_eq!(
        result(&db, "'fortitude' in spell.recorded_defenses"),
        vec![2, 6]
    );
    assert_eq!(
        result(&db, "'no_save' in spell.saving_throws"),
        vec![1, 3, 4]
    );
    assert_eq!(
        result(&db, "'no_defense' in spell.recorded_defenses"),
        vec![4]
    );
    assert_eq!(
        result(
            &db,
            "'fortitude' in spell.recorded_defenses && !('reflex' in spell.recorded_defenses)"
        ),
        vec![2],
    );
    assert_eq!(result(&db, "spell.defense.save == 'fortitude'"), vec![2, 6],);
    assert_eq!(
        result(&db, "availability['spell.recorded_defenses'] == 'invalid'"),
        vec![7]
    );

    let query =
        parse_where("!('reflex' in spell.recorded_defenses || 'will' in spell.recorded_defenses)")
            .unwrap();
    let counts = crate::discovery::field_values(
        &db,
        None,
        &crate::discovery::QueryValuesRequest {
            only_matching: true,
            field: "spell.recorded_defenses".into(),
            clause_id: None,
            query,
            context: Default::default(),
            text: None,
            offset: 0,
            limit: 20,
        },
    )
    .unwrap();
    let atlas_domain::QueryFacetOutcome::Available { value } = counts else {
        panic!("expected counts for available defense values");
    };
    let count = |choice: &str| {
        value
            .options
            .iter()
            .find(|entry| entry.value == atlas_domain::QueryLiteral::String(choice.to_owned()))
            .unwrap()
            .distinct_roots
    };
    assert_eq!(count("ac"), 2);
    assert_eq!(count("fortitude"), 1);
    assert!(parse_where("embedded.spells.exists(s, 'ac' in s.spell.recorded_defenses)").is_err());
}

#[test]
fn spell_effect_filters_use_effective_entries_and_preserve_legacy_base_predicates() {
    let db = fixtures(vec![
        spell(
            json!({"damage":{},"overlays":{"one":{"overlayType":"override",
            "system":{"damage":{"ray":{"formula":"2d6","type":"fire"}}}}}}),
        ),
        spell(
            json!({"damage":{"heal":{"formula":"1d8","type":"vitality","kinds":["damage","healing"]}}}),
        ),
        spell(
            json!({"damage":{"heal":{"formula":"1d8","type":"fire","kinds":["healing"]},
                               "hit":{"formula":"1d6","type":"cold","kinds":["damage"]}}}),
        ),
        spell(
            json!({"damage":{"heal":{"formula":"1d8","type":"untyped","kinds":["healing"]}},
                     "defense":{"save":{"statistic":"fortitude"}}}),
        ),
        spell(json!({"damage":{},"overlays":{"unknown":{"overlayType":"override","system":18}}})),
        spell(json!({"damage":{}})),
        spell(
            json!({"damage":{"same":{"formula":"1d8","type":"fire","kinds":["healing"]}},
                     "overlays":{"one":{"overlayType":"override",
                         "system":{"damage":{"same":{"kinds":["damage"]}}}}}}),
        ),
    ]);

    assert_eq!(result(&db, "spell.deals_damage == true"), vec![1, 2, 3, 7]);
    assert_eq!(result(&db, "spell.heals_hp == true"), vec![2, 3, 4, 7]);
    assert_eq!(result(&db, "spell.deals_damage == false"), vec![4, 6]);
    assert_eq!(
        result(
            &db,
            "spell.deals_damage == true && 'fire' in spell.damage_types"
        ),
        vec![1, 7]
    );
    assert_eq!(
        result(&db, "spell.damage.exists(d, d.type == 'fire')"),
        vec![3, 7]
    );
}

#[test]
fn spell_duration_filters_compare_fixed_values_caps_and_calendar_units_independently() {
    let duration =
        |value, sustained| spell(json!({"duration":{"value":value,"sustained":sustained}}));
    let db = fixtures(vec![
        duration("1 hour", false),
        duration("up to 10 minutes", false),
        duration("until the end of your next turn", false),
        duration("", true),
        duration("sustained up to 1 minute", true),
        duration("1 minute or 8 hours", false),
        duration("2 months", false),
        duration("unlimited", false),
        duration("1 minute", true),
    ]);

    assert_eq!(
        result(
            &db,
            "spell.duration.minutes >= 10 && spell.sustained == false"
        ),
        vec![1]
    );
    assert_eq!(
        result(&db, "spell.maximum_duration.minutes >= 1"),
        vec![2, 5]
    );
    assert_eq!(
        result(&db, "spell.duration.kind == 'until_next_turn'"),
        vec![3]
    );
    assert_eq!(
        result(
            &db,
            "spell.duration.kind == 'unlisted' && spell.sustained == true"
        ),
        vec![4]
    );
    assert_eq!(result(&db, "spell.duration.kind == 'conditional'"), vec![6]);
    assert_eq!(result(&db, "spell.duration.months >= 2"), vec![7]);
    assert_eq!(result(&db, "spell.duration_text == 'unlimited'"), vec![8]);
    assert_eq!(
        result(
            &db,
            "spell.duration.rounds == 10 && spell.sustained == true"
        ),
        vec![9]
    );
}
