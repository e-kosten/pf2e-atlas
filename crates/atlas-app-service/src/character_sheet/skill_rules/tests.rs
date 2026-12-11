use super::*;
use crate::character_sheet::{SheetEvidence, owned, prepare_import, prepare_sheet, read_sheet};
use atlas_app_model::{CharacterSheetView, SheetGroupKind, SheetRowView};
use atlas_foundry_model::{SourceContext, generated::ActorSourcePF2e, parse_actor_source_pf2e};
use atlas_search::test_support::{
    ReferencePreparation, hash, input, open_input_fixture, record, reference_inventory_identity,
};
use serde_json::{Value, json};

fn skill<'a>(sheet: &'a CharacterSheetView, name: &str) -> &'a SheetRowView {
    sheet
        .sections
        .iter()
        .flat_map(|section| &section.groups)
        .filter(|group| {
            matches!(
                group.kind,
                Some(SheetGroupKind::Skills | SheetGroupKind::Lore)
            )
        })
        .flat_map(|group| &group.rows)
        .find(|row| row.label == name)
        .unwrap_or_else(|| panic!("missing skill {name}"))
}

fn fact<'a>(row: &'a SheetRowView, label: &str) -> Option<&'a str> {
    row.facts
        .iter()
        .find(|fact| fact.label == label)
        .map(|fact| fact.value.as_str())
}

fn reported<'a>(sheet: &'a CharacterSheetView, name: &str) -> &'a SheetRowView {
    sheet
        .sections
        .iter()
        .flat_map(|section| &section.groups)
        .find(|group| group.label == "Pathbuilder reported modifiers")
        .unwrap()
        .rows
        .iter()
        .find(|row| row.label == name)
        .unwrap()
}

fn note<'a>(row: &'a SheetRowView, label: &str) -> Option<&'a str> {
    row.facts
        .iter()
        .find(|fact| fact.label == label)?
        .note
        .as_deref()
}

fn authored(items: Vec<Value>, level: Option<i64>, strength: i64) -> CharacterSheetView {
    authored_with_catalog(items, level, strength, None)
}

fn authored_with_catalog(
    items: Vec<Value>,
    level: Option<i64>,
    strength: i64,
    retrieval: Option<&atlas_search::AtlasRetrievalService>,
) -> CharacterSheetView {
    let details = level.map_or_else(|| json!({}), |level| json!({"level":{"value":level}}));
    let source = json!({
        "_id": "checkedActor0001", "type":"character", "name":"Atlas",
        "system":{"details":details,"abilities":{"dex":{"mod":4},"str":{"mod":strength},"int":{"mod":2}},
                  "skills":{"acrobatics":{"rank":0},"athletics":{"rank":1}}},
        "items":items,
    });
    let ActorSourcePF2e::CharacterSource(actor) = parse_actor_source_pf2e(
        SourceContext::new("actor", "fixture", ""),
        source.to_string().as_bytes(),
    )
    .unwrap() else {
        panic!("character")
    };
    let items = actor
        .items
        .as_value()
        .unwrap()
        .iter()
        .map(|item| {
            let item = ItemSourceView::from(item);
            owned::Occurrence {
                item: Some(item),
                label: atlas_record::source_record::SourceNodeView::Item(item)
                    .name()
                    .value()
                    .unwrap()
                    .clone(),
                ..Default::default()
            }
        })
        .collect();
    prepare_sheet(
        &actor,
        SheetEvidence {
            authored: true,
            items,
            ..Default::default()
        },
        retrieval,
    )
    .unwrap()
}

fn feat(name: &str, rules: Value) -> Value {
    json!({"name":name,"type":"feat","system":{"category":"general","level":{"value":3},"rules":rules}})
}

fn gear(name: &str, usage: &str, equipped: Value, value: i64) -> Value {
    json!({"name": name,"type":"equipment","system": {
        "usage":{"value":usage},"equipped":equipped,"quantity":1,
        "identification":{"status":"identified"},"traits":{"value":["invested","magical"]},
        "rules":[{"key":"FlatModifier","type":"item","selector":["acrobatics","dex-skill-check"],"value":value}]
    }})
}

fn armor(name: &str, traits: Value, equipped: Value) -> Value {
    json!({"name":name,"type":"armor","system":{"strength":3,"checkPenalty":-2,
        "traits":{"value":traits},"equipped":equipped,"quantity":1}})
}

#[test]
fn resolves_proficiency_with_rank_and_preserves_missing_inputs() {
    let provider = feat(
        "Any source name",
        json!([
            {"key":"FlatModifier","selector":"skill-check","type":"proficiency",
             "value":"@actor.level + clamp(-2,floor((@actor.level - 7) / 2),0)"},
            {"key":"FlatModifier","selector":"acrobatics","type":"proficiency","value":60,
             "predicate":[{"not":"action:tumble-through"}]},
        ]),
    );
    for (level, expected) in [
        (3, "+5"),
        (4, "+6"),
        (5, "+8"),
        (6, "+9"),
        (7, "+11"),
        (20, "+24"),
    ] {
        let sheet = authored(vec![provider.clone()], Some(level), 0);
        assert_eq!(
            skill(&sheet, "Acrobatics").summary_value.as_deref(),
            Some(expected),
            "level {level}"
        );
        assert_eq!(
            note(skill(&sheet, "Acrobatics"), "Proficiency"),
            Some("Any source name")
        );
        assert_eq!(
            fact(skill(&sheet, "Athletics"), "Proficiency"),
            Some(format!("+{}", level + 2).as_str())
        );
    }
    let sheet = authored(vec![], None, 0);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+4")
    );
    assert_eq!(fact(skill(&sheet, "Acrobatics"), "Proficiency"), Some("+0"));
    assert_eq!(skill(&sheet, "Athletics").summary_value, None);
    assert_eq!(
        fact(skill(&sheet, "Athletics"), "Modifier unavailable"),
        Some("Character level is unavailable.")
    );
    assert_eq!(
        fact(skill(&sheet, "Acrobatics"), "Total modifier"),
        Some("+4")
    );
}

#[test]
fn equipment_stacks_by_type_and_signed_direction_after_instance_checks() {
    let worn = json!({"carryType":"worn","inSlot":true,"invested":true});
    let sheet = authored(
        vec![
            feat(
                "Proficiency source",
                json!([{"key":"FlatModifier","selector":"skill-check","type":"proficiency",
            "predicate":["proficiency:untrained"],"value":2}]),
            ),
            gear(
                "Strong boots",
                "wornshoes",
                json!({"carryType":"stowed","invested":true}),
                2,
            ),
            gear("Strong boots", "wornshoes", worn.clone(), 2),
            gear("Weaker belt", "worn", worn.clone(), 1),
            gear(
                "Wrong slot",
                "wornshoes",
                json!({"carryType":"worn","inSlot":false,"invested":true}),
                8,
            ),
            gear(
                "Held in one hand",
                "held-in-two-hands",
                json!({"carryType":"held","handsHeld":1,"invested":true}),
                9,
            ),
            gear(
                "Explicitly uninvested",
                "worn",
                json!({"carryType":"worn","invested":false}),
                10,
            ),
            gear("Small penalty", "worn", worn.clone(), -1),
            gear("Larger penalty", "worn", worn, -2),
            armor(
                "Worn uninvested armor",
                json!(["invested"]),
                json!({"carryType":"worn","inSlot":true,"invested":false}),
            ),
        ],
        Some(5),
        1,
    );
    let acrobatics = skill(&sheet, "Acrobatics");
    assert_eq!(acrobatics.summary_value.as_deref(), Some("+4"));
    assert_eq!(fact(acrobatics, "Base modifier"), Some("+6"));
    assert_eq!(fact(acrobatics, "Item bonus"), Some("+2"));
    assert_eq!(note(acrobatics, "Item bonus"), Some("Strong boots"));
    assert_eq!(fact(acrobatics, "Item penalty"), Some("-2"));
    assert_eq!(note(acrobatics, "Item penalty"), Some("Larger penalty"));
    assert_eq!(fact(acrobatics, "Armor check penalty"), Some("-2"));
    assert_eq!(
        note(acrobatics, "Armor check penalty"),
        Some("Worn uninvested armor")
    );
}

#[test]
fn armor_uses_strength_flexible_and_noisy_and_marks_meaningful_gaps() {
    let worn = json!({"carryType":"worn","inSlot":true});
    let chain = armor("Chain Mail", json!(["flexible", "noisy"]), worn.clone());
    let weak = authored(vec![chain.clone()], Some(5), 2);
    assert_eq!(
        skill(&weak, "Acrobatics").summary_value.as_deref(),
        Some("+4")
    );
    assert_eq!(skill(&weak, "Stealth").summary_value.as_deref(), Some("+2"));

    let adjusted = feat(
        "Armored Stealth",
        json!([
            {"key":"RollOption","domain":"stealth","option":"armor:ignore-noisy-penalty"},
            {"key":"AdjustModifier","selector":"stealth-check","slug":"armor-check-penalty",
             "mode":"add","predicate":[{"not":"armor:trait:noisy"}],"value":"max(@actor.system.skills.stealth.rank - 1,0)"},
            {"key":"AdjustModifier","selector":"stealth-check","slug":"armor-check-penalty","mode":"downgrade","value":0},
        ]),
    );
    let strong = authored(vec![chain, adjusted.clone()], Some(5), 3);
    assert_eq!(
        skill(&strong, "Stealth").summary_value.as_deref(),
        Some("+4")
    );
    let unknown = authored(
        vec![armor("Plain suit", json!([]), worn), adjusted],
        Some(5),
        1,
    );
    assert_eq!(
        skill(&unknown, "Stealth").summary_value.as_deref(),
        Some("+4 subtotal")
    );
    assert_eq!(
        fact(skill(&unknown, "Stealth"), "Armor check penalty unverified"),
        Some("Plain suit")
    );

    let weaker = gear("Unknown weaker source", "worn", json!({"invested":true}), 1);
    let equipped = gear(
        "Actual bonus",
        "worn",
        json!({"carryType":"worn","invested":true}),
        2,
    );
    let sheet = authored(vec![weaker, equipped], Some(5), 3);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+6")
    );
}

#[test]
fn pathbuilder_reconciles_checked_grants_inventory_state_and_reported_bonuses() {
    let mut works = feat(
        "Untrained Improvisation",
        json!([
            {"key":"FlatModifier","selector":"skill-check","type":"proficiency",
             "value":"@actor.level + clamp(-2,floor((@actor.level-7)/2),0)"}
        ]),
    );
    works["_id"] = json!("modFeat000000001");
    let mut grants = feat(
        "Clever Improviser",
        json!([
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Untrained Improvisation"}
        ]),
    );
    grants["_id"] = json!("modFeat000000002");
    let mut boots = gear(
        "Daredevil Boots",
        "wornshoes",
        json!({"carryType":"worn","inSlot":true,"invested":true}),
        2,
    );
    boots["_id"] = json!("modGear000000001");
    let mut worn_armor = armor(
        "Checked armor",
        json!(["noisy"]),
        json!({"carryType":"stowed"}),
    );
    worn_armor["_id"] = json!("modGear000000002");
    let mut feature = feat(
        "Independent feature",
        json!([
            {"key":"FlatModifier","selector":["arcana","sailors-lore"],"type":"proficiency","value":8}
        ]),
    );
    feature["_id"] = json!("modFeat000000003");
    feature["system"]["category"] = json!("classfeature");
    let wrong_link =
        json!({"_id":"modAction0000001","type":"action","name":"Other rule","system":{}});
    let mut index = input(
        vec![
            record("feats-srd", "Item", works),
            record("feats-srd", "Item", grants),
            record("feats-srd", "Item", feature),
            record("feats-srd", "Item", wrong_link),
            record("equipment-srd", "Item", boots),
            record("equipment-srd", "Item", worn_armor),
        ],
        false,
    );
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    index.context.reference_preparation = Some(ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: ["feats-srd", "equipment-srd"]
            .map(|pack| (pack.into(), Some("pf2e".into())))
            .into(),
        recipe: "test/v1".into(),
        input_hash: hash(b"checked-sheet-skill-rules"),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    });
    let (retrieval, _artifact) = open_input_fixture(index).unwrap();
    let mut json = json!({"success":true,"build": {
        "name":"Atlas","level":7,"abilities":{"dex":18,"int":14,"str":14},
        "proficiencies":{"acrobatics":0,"arcana":0},"lores":[["Road",0],["Sailor’s",0]],
        "specials":["Independent feature"],"spellCasters":[],
        "feats":[["Clever Improviser",null,"Ancestry Feat",5],
                 ["Untrained Improvisation",null,"General Feat",9]],
        "equipment":[["Daredevil Boots",1,"Invested"],["Rope",1],["Chalk",1,"bag"]],
        "equipmentContainers":{"bag":{"containerName":"Backpack"}},
        "armor":[{"name":"Checked armor","qty":1,"worn":true}],
        "mods":{"Acrobatics":{"Item Bonus":2},"Stealth":{"Base modifier":100,"Rank":20}}
    }});
    let project = |json: &Value| {
        let bytes = json.to_string();
        let mut reference = crate::pathbuilder::preview(&bytes).unwrap().reference;
        reference
            .abilities
            .iter_mut()
            .find(|ability| ability.label == "Independent feature")
            .unwrap()
            .manual = Some("feats-srd:modAction0000001".parse().unwrap());
        prepare_import(
            &read_sheet(&bytes).unwrap(),
            &bytes,
            Some(&reference),
            Some(&retrieval),
        )
        .unwrap()
    };
    let sheet = project(&json);
    assert_eq!(
        note(skill(&sheet, "Arcana"), "Proficiency"),
        Some("Independent feature")
    );
    let acrobatics = skill(&sheet, "Acrobatics");
    assert_eq!(acrobatics.summary_value.as_deref(), Some("+11"));
    assert_eq!(fact(acrobatics, "Base modifier"), Some("+11"));
    assert_eq!(fact(acrobatics, "Armor check penalty"), Some("-2"));
    assert_eq!(
        note(acrobatics, "Armor check penalty"),
        Some("Checked armor")
    );
    assert_eq!(fact(acrobatics, "Item bonus"), Some("+2"));
    assert_eq!(note(acrobatics, "Item bonus"), Some("Daredevil Boots"));
    assert_eq!(fact(acrobatics, "Item Bonus"), None);
    assert_eq!(fact(acrobatics, "Total modifier"), Some("+11"));
    assert_eq!(
        fact(reported(&sheet, "Acrobatics"), "Item Bonus"),
        Some("+2")
    );
    assert_eq!(
        skill(&sheet, "Sailor’s Lore").summary_value.as_deref(),
        Some("+10")
    );
    assert_eq!(
        skill(&sheet, "Road Lore").summary_value.as_deref(),
        Some("+9")
    );
    assert_eq!(skill(&sheet, "Stealth").summary_value, None);
    assert_eq!(
        fact(reported(&sheet, "Stealth"), "Base modifier"),
        Some("+100")
    );

    json["build"]["equipment"][0] = json!(["Daredevil Boots", 1, "bag", "Invested"]);
    let stowed = project(&json);
    assert_eq!(
        skill(&stowed, "Acrobatics").summary_value.as_deref(),
        Some("+9 subtotal")
    );
    assert_eq!(
        fact(
            skill(&stowed, "Acrobatics"),
            "Atlas couldn’t confirm if the character equipped",
        ),
        Some("Daredevil Boots")
    );
    let details = &skill(&stowed, "Acrobatics").facts;
    let subtotal = details
        .iter()
        .position(|fact| fact.role == Some(SheetFactRole::Primary))
        .unwrap();
    assert_eq!(details[subtotal].label, "Verified subtotal");
    assert_eq!(details[subtotal].value, "+9");
    let equipment = &details[subtotal + 1];
    assert_eq!(equipment.role, Some(SheetFactRole::Sentence));
    assert_eq!(
        equipment.navigation.as_ref().unwrap().target.record_key,
        "equipment-srd:modGear000000001"
    );

    json["build"]["equipment"][0] = json!(["Daredevil Boots", 1, "Not Invested"]);
    json["build"]["armor"][0]["worn"] = json!(false);
    let uninvested = project(&json);
    assert_eq!(
        skill(&uninvested, "Acrobatics").summary_value.as_deref(),
        Some("+11")
    );
    assert_eq!(fact(skill(&uninvested, "Acrobatics"), "Item bonus"), None);
    assert_eq!(
        fact(skill(&uninvested, "Acrobatics"), "Armor check penalty"),
        None
    );

    let mut owner = feat(
        "Clever Improviser",
        json!([
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Untrained Improvisation","flag":"improvise"}
        ]),
    );
    owner["_id"] = json!("owned00000000001");
    owner["flags"] =
        json!({"pf2e":{"itemGrants":{"improvise":{"id":"owned00000000002","onDelete":"detach"}}}});
    let mut child = feat(
        "Untrained Improvisation",
        json!([
            {"key":"FlatModifier","selector":"skill-check","type":"proficiency","value":1}
        ]),
    );
    child["_id"] = json!("owned00000000002");
    child["flags"] = json!({"pf2e":{"grantedBy":{"id":"owned00000000001","onDelete":"cascade"}}});
    let pregen = authored_with_catalog(vec![owner, child], Some(7), 2, Some(&retrieval));
    assert_eq!(
        skill(&pregen, "Acrobatics").summary_value.as_deref(),
        Some("+5")
    );
}

#[test]
fn unknown_alternate_armor_is_order_independent_and_zero_quantity_cannot_apply() {
    let worn = armor(
        "Worn armor",
        json!([]),
        json!({"carryType":"worn","inSlot":true}),
    );
    let mut maybe = armor("Unplaced clothing", json!([]), json!({}));
    maybe["system"]["checkPenalty"] = json!(0);
    for equipment in [vec![worn.clone(), maybe.clone()], vec![maybe, worn.clone()]] {
        let sheet = authored(equipment, Some(5), 1);
        assert_eq!(
            skill(&sheet, "Acrobatics").summary_value.as_deref(),
            Some("+4 subtotal")
        );
    }
    let mut absent = worn;
    absent["system"]["quantity"] = json!(0);
    let sheet = authored(vec![absent], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+4")
    );
}

#[test]
fn armor_adjustments_use_rank_and_skip_action_only_rules() {
    let armor = armor(
        "Checked armor",
        json!([]),
        json!({"carryType":"worn","inSlot":true}),
    );
    let provider = feat(
        "Rank adjustments",
        json!([
            {"key":"AdjustModifier","slug":"armor-check-penalty","selector":"athletics","predicate":["proficiency:trained"],"suppress":true},
            {"key":"AdjustModifier","slug":"armor-check-penalty","selector":"acrobatics","predicate":["action:tumble-through"],"suppress":true},
            {"key":"RollOption","domain":"acrobatics","option":"armor:ignore-check-penalty","predicate":[{"not":"action:tumble-through"}]},
            {"key":"RollOption","domain":"stealth","option":"armor:ignore-check-penalty","predicate":[{"or":["target:swimming","toggle:armor-adjustment"]}]},
        ]),
    );
    let sheet = authored(vec![armor, provider], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Athletics").summary_value.as_deref(),
        Some("+8 subtotal")
    );
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+2")
    );
    assert_eq!(
        skill(&sheet, "Stealth").summary_value.as_deref(),
        Some("+4 subtotal")
    );
}

#[test]
fn verified_held_item_uses_one_modifier_when_its_slug_collides() {
    let mut held = gear(
        "Held bonus",
        "held-in-two-hands",
        json!({"carryType":"held","handsHeld":2,"invested":true}),
        3,
    );
    held["system"]["rules"][0]["label"] = json!("Sailor’s Aid");
    let proficiency = feat(
        "Other bonus",
        json!([
            {"key":"FlatModifier","slug":"sailors-aid","selector":"acrobatics","type":"proficiency","value":2}
        ]),
    );
    let sheet = authored(vec![held, proficiency], Some(5), 2);
    let acrobatics = skill(&sheet, "Acrobatics");
    assert_eq!(acrobatics.summary_value.as_deref(), Some("+7"));
    assert_eq!(fact(acrobatics, "Item bonus"), Some("+3"));
    assert_eq!(note(acrobatics, "Item bonus"), Some("Held bonus"));
    assert_eq!(fact(acrobatics, "Proficiency"), Some("+0"));
}

#[test]
fn authored_containment_overrides_stale_worn_state() {
    let mut boots = gear(
        "Worn boots",
        "wornshoes",
        json!({"carryType":"worn","inSlot":true,"invested":true}),
        2,
    );
    boots["system"]
        .as_object_mut()
        .unwrap()
        .remove("identification");
    boots["system"]["containerId"] = json!("lorePouch0000001");
    let pouch = json!({"_id":"lorePouch0000001","type":"backpack","name":"Pouch",
        "system":{"stowing":false,"containerId":"gearPack00000001"}});
    let mut bag = json!({"_id":"gearPack00000001","type":"backpack","name":"Backpack",
        "system":{"stowing":true}});
    let sheet = authored(vec![boots.clone(), pouch.clone(), bag.clone()], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+4")
    );
    bag["system"]["stowing"] = json!(false);
    let sheet = authored(vec![boots, pouch, bag], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+6")
    );
}

#[test]
fn lore_uses_its_authored_slug_before_its_display_label() {
    let lore = json!({"type":"lore","name":"Proven Great Voyage",
        "system":{"slug":"Sailor’s","proficient":{"value":0}}});
    let feature = feat(
        "Sailor",
        json!([
            {"key":"FlatModifier","selector":"sailors-lore","type":"proficiency","value":3},
        ]),
    );
    let sheet = authored(vec![lore, feature], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Proven Great Voyage")
            .summary_value
            .as_deref(),
        Some("+5")
    );
}

#[test]
fn shared_slug_uncertainty_can_replace_a_different_modifier_type() {
    let mut worn = gear(
        "Worn item",
        "wornshoes",
        json!({"carryType":"worn","inSlot":true,"invested":true}),
        2,
    );
    worn["system"]["rules"][0]["slug"] = json!("shared");
    let mut uncertain = gear("Unplaced item", "wornshoes", json!({"invested":true}), 3);
    uncertain["system"]["rules"][0] = json!({"key":"FlatModifier","slug":"shared","selector":"athletics","type":"proficiency","value":3});
    worn["system"]["rules"][0]["selector"] = json!("athletics");
    let sheet = authored(vec![worn, uncertain.clone()], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Athletics").summary_value.as_deref(),
        Some("+10 subtotal")
    );

    uncertain["system"]["rules"][0] = json!({"key":"FlatModifier","slug":"shared","selector":"acrobatics","type":"item","value":2});
    let feature = feat(
        "Feature",
        json!([
            {"key":"FlatModifier","slug":"shared","selector":"acrobatics","type":"proficiency","value":3},
        ]),
    );
    let sheet = authored(vec![uncertain, feature], Some(5), 1);
    assert_eq!(
        skill(&sheet, "Acrobatics").summary_value.as_deref(),
        Some("+7")
    );
}

#[test]
fn unresolved_modifiers_can_change_the_total_together() {
    let baseline = feat(
        "Steady practice",
        json!([{"key":"FlatModifier","selector":"acrobatics","type":"proficiency","value":4}]),
    );
    let mut worn = gear(
        "Worn item",
        "wornshoes",
        json!({"carryType":"worn","inSlot":true,"invested":true}),
        2,
    );
    worn["system"]["rules"][0]["slug"] = json!("shared");
    let mut replacement = gear(
        "First unplaced item",
        "wornshoes",
        json!({"invested":true}),
        6,
    );
    replacement["system"]["rules"][0]["slug"] = json!("shared");
    replacement["system"]["rules"][0]["type"] = json!("proficiency");
    let other = gear(
        "Second unplaced item",
        "wornshoes",
        json!({"invested":true}),
        2,
    );

    for one in [replacement.clone(), other.clone()] {
        let sheet = authored(vec![baseline.clone(), worn.clone(), one], Some(5), 1);
        assert_eq!(
            skill(&sheet, "Acrobatics").summary_value.as_deref(),
            Some("+10")
        );
    }
    let mut equipped = [replacement.clone(), other.clone()];
    for item in &mut equipped {
        item["system"]["equipped"] = json!({"carryType":"worn","inSlot":true,"invested":true});
    }
    let confirmed = authored(
        vec![
            baseline.clone(),
            worn.clone(),
            equipped[0].clone(),
            equipped[1].clone(),
        ],
        Some(5),
        1,
    );
    assert_eq!(
        skill(&confirmed, "Acrobatics").summary_value.as_deref(),
        Some("+12")
    );

    let mut weak = other.clone();
    weak["system"]["rules"][0]["type"] = json!("proficiency");
    weak["system"]["rules"][0]["value"] = json!(1);
    let unaffected = authored(
        vec![baseline.clone(), worn.clone(), replacement.clone(), weak],
        Some(5),
        1,
    );
    assert_eq!(
        skill(&unaffected, "Acrobatics").summary_value.as_deref(),
        Some("+10")
    );

    let sheet = authored(vec![baseline, worn, replacement, other], Some(5), 1);
    let acrobatics = skill(&sheet, "Acrobatics");
    assert_eq!(acrobatics.summary_value.as_deref(), Some("+10 subtotal"));
    assert_eq!(
        acrobatics
            .facts
            .iter()
            .filter(|fact| fact.role == Some(SheetFactRole::Sentence))
            .map(|fact| fact.value.as_str())
            .collect::<Vec<_>>(),
        ["First unplaced item", "Second unplaced item"],
    );
}

#[test]
fn uncertainty_copy_distinguishes_known_equipped_state_from_unknown_investment() {
    let boots = gear(
        "Known worn boots",
        "wornshoes",
        json!({"carryType":"worn","inSlot":true}),
        2,
    );
    let sheet = authored(vec![boots], Some(5), 1);
    let acrobatics = skill(&sheet, "Acrobatics");
    assert_eq!(acrobatics.summary_value.as_deref(), Some("+4 subtotal"));
    assert_eq!(
        fact(acrobatics, "Atlas couldn’t verify the bonus from"),
        Some("Known worn boots")
    );
}
