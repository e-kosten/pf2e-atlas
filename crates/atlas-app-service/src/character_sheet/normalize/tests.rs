use super::{NormalizedImport, manual, pathbuilder};
use crate::pathbuilder_sheet::read_sheet;
use atlas_foundry_model::{
    SourcePresence,
    generated::{ItemSourcePF2e, Language},
};
use serde_json::json;

fn import(build: serde_json::Value) -> NormalizedImport {
    let source = json!({"success": true, "build": build}).to_string();
    pathbuilder(&read_sheet(&source).unwrap(), None, None).unwrap()
}

#[test]
fn sparse_manual_character_keeps_missing_level_and_owned_fields() {
    let actor = manual("Manual", None).unwrap();
    assert_eq!(actor.name.as_value().map(String::as_str), Some("Manual"));
    assert_eq!(actor.system, SourcePresence::Missing);
    assert_eq!(actor.items, SourcePresence::Missing);
    assert_eq!(actor._id, SourcePresence::Missing);
}

#[test]
fn import_uses_foundry_skill_ranks_and_keeps_snapshot_totals_as_evidence() {
    let imported = import(json!({
        "name": "Partial", "level": 4, "abilities": {"con": 14},
        "proficiencies": {"arcana": 8, "athletics": 0, "crafting": 3, "fortitude": 4},
        "acTotal": {"acTotal": 23},
        "attributes": {"ancestryhp": 6, "classhp": 8, "bonushp": 0},
        "languages": ["Common", "Unresolved"],
        "age": "42", "keyability": "con",
    }));
    let system = imported.actor.system.as_value().unwrap();
    let skills = system.skills.as_value().unwrap();
    let rank = |skill: &SourcePresence<_>| {
        skill.as_value().and_then(|data: &atlas_foundry_model::generated::CharacterSystemSourceSkillsPartialAcrobatics| {
            data.rank.as_value()?.as_i64()
        })
    };
    assert_eq!(rank(&skills.arcana), Some(4));
    assert_eq!(rank(&skills.athletics), Some(0));
    assert_eq!(skills.crafting, SourcePresence::Missing);
    assert_eq!(skills.stealth, SourcePresence::Missing);
    assert_eq!(system.attributes, SourcePresence::Missing);
    assert_eq!(imported.save_ranks, [None, Some(2), None, None]);
    assert_eq!(imported.armor_class, Some(23));
    assert_eq!(imported.hp.ancestry, Some(6));
    assert_eq!(imported.hp.class_per_level, Some(8));
    assert_eq!(imported.hp.bonus, Some(0));
    assert_eq!(imported.hp.bonus_per_level, None);
    let abilities = system.abilities.as_value().unwrap();
    assert_eq!(
        abilities
            .con
            .as_value()
            .unwrap()
            .r#mod
            .as_value()
            .unwrap()
            .as_i64(),
        Some(2)
    );
    assert_eq!(abilities.str, SourcePresence::Missing);
    let details = system.details.as_value().unwrap();
    let languages = details
        .languages
        .as_value()
        .unwrap()
        .value
        .as_value()
        .unwrap();
    assert_eq!(languages, &[Language::Common]);
}

#[test]
fn duplicate_typed_feats_and_unresolved_gear_have_independent_source_occurrences() {
    let imported = import(json!({
        "name": "Packed", "level": 3,
        "equipmentContainers": {
            "0": {"containerName": "Pack", "backpack": true},
            "pouch": {"containerName": "Pack", "backpack": true}
        },
        "equipment": [null, ["Custom token", 1, "0", "Not Invested"], ["Custom token", 1, "0", "Not Invested"]],
        "armor": [{"name": "Armor", "qty": 1, "pot": 1, "worn": true}],
        "feats": [null, ["Assurance", "Arcana", "Skill", 3], ["Assurance", "Arcana", "Skill", 3]],
    }));
    let owned = imported.actor.items.as_value().unwrap();
    let occurrence = |id: &str| {
        imported
            .occurrences
            .iter()
            .find(|entry| entry.id == id)
            .unwrap()
    };
    let first = occurrence("feat-1");
    let second = occurrence("feat-2");
    assert_ne!(first.item_index, second.item_index);
    for entry in [first, second] {
        let ItemSourcePF2e::FeatSource(feat) = &owned[entry.item_index.unwrap()] else {
            panic!("expected an owned feat")
        };
        let level = feat.system.as_value().unwrap().level.as_value().unwrap();
        assert_eq!(level.taken.as_value().unwrap().as_i64(), Some(3));
        assert_eq!(level.value, SourcePresence::Missing);
        assert_eq!(feat.flags, SourcePresence::Missing);
    }
    let progression =
        super::super::owned::assemble(super::occurrences(&imported), None).progression();
    let feats = &progression[0].rows;
    assert_eq!(feats.len(), 2);
    for (feat, id) in feats.iter().zip(["feat-1", "feat-2"]) {
        assert_eq!(feat.occurrence_id.as_deref(), Some(id));
        assert!(
            feat.facts
                .iter()
                .any(|fact| fact.label == "Choice" && fact.value == "Arcana")
        );
    }
    for id in ["gear-1", "gear-2"] {
        let entry = occurrence(id);
        assert_eq!(entry.parent.as_deref(), Some("container-0"));
        assert_eq!(entry.label, "Custom token");
        assert_eq!(entry.item_index, None);
    }
    assert_ne!(
        occurrence("container-0").item_index,
        occurrence("container-pouch").item_index
    );
    let ItemSourcePF2e::ArmorSource(armor) = &owned[occurrence("armor-0").item_index.unwrap()]
    else {
        panic!("expected owned armor")
    };
    let system = armor.system.as_value().unwrap();
    assert_eq!(
        system.equipped.as_value().unwrap().in_slot,
        SourcePresence::Value(true)
    );
    assert_eq!(system.hp, SourcePresence::Missing);
}

#[test]
fn prepared_spell_occurrences_reuse_known_spells_and_keep_unlinked_spells() {
    let imported = import(json!({
        "name": "Caster", "level": 3,
        "spellCasters": [{
            "name": "Wizard", "magicTradition": "arcane", "spellcastingType": "prepared",
            "ability": "int", "proficiency": 2, "perDay": [0, 3, 2],
            "spells": [{"spellLevel": 1, "list": ["Force Barrage"]}],
            "prepared": [{"spellLevel": 1, "list": ["Force Barrage", "Force Barrage", "Custom"]}],
        }],
    }));
    let owned = imported.actor.items.as_value().unwrap();
    let ItemSourcePF2e::SpellcastingEntrySource(caster) = &owned[0] else {
        panic!("expected casting entry")
    };
    let slots = caster.system.as_value().unwrap().slots.as_value().unwrap();
    assert_eq!(
        slots
            .slot0
            .as_value()
            .unwrap()
            .max
            .as_value()
            .unwrap()
            .as_i64(),
        Some(0)
    );
    assert_eq!(
        slots
            .slot1
            .as_value()
            .unwrap()
            .max
            .as_value()
            .unwrap()
            .as_i64(),
        Some(3)
    );
    assert_eq!(
        slots.slot1.as_value().unwrap().value,
        SourcePresence::Missing
    );
    assert_eq!(owned.len(), 3);
    let known = imported
        .occurrences
        .iter()
        .find(|entry| entry.id == "caster-0-known-0-0")
        .unwrap();
    let prepared: Vec<_> = imported
        .occurrences
        .iter()
        .filter(|entry| entry.prepared)
        .collect();
    assert_eq!(prepared.len(), 3);
    assert_eq!(prepared[0].item_index, known.item_index);
    assert_eq!(prepared[1].item_index, known.item_index);
    assert_eq!(prepared[2].record_key, None);
    let ItemSourcePF2e::SpellSource(custom) = &owned[prepared[2].item_index.unwrap()] else {
        panic!("expected unlinked owned spell");
    };
    assert_eq!(custom.name.as_value().map(String::as_str), Some("Custom"));
    assert!(
        prepared
            .iter()
            .all(|entry| entry.parent.as_deref() == Some("caster-0"))
    );
}

#[test]
fn checked_prepared_only_spells_share_owned_items_by_caster_and_rank() {
    use atlas_search::test_support::{
        ReferencePreparation, hash, input, open_input_fixture, record, reference_inventory_identity,
    };

    let mut index = input(
        vec![record(
            "spells",
            "Item",
            json!({
                "_id": "testSpell0000001",
                "type": "spell",
                "name": "Force Barrage",
                "system": {"level": {"value": 1}},
            }),
        )],
        false,
    );
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    index.context.reference_preparation = Some(ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: [("spells".into(), Some("pf2e".into()))].into(),
        recipe: "test/v1".into(),
        input_hash: hash(b"normalization-spell-test"),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    });
    let (retrieval, _artifact) = open_input_fixture(index).unwrap();
    let source = json!({
        "success": true,
        "build": {
            "name": "Caster",
            "level": 4,
            "feats": [],
            "specials": [],
            "spellCasters": [
                {"name": "Prepared-only", "spells": [],
                 "prepared": [{"spellLevel": 1, "list": ["Force Barrage", "force barrage"]},
                              {"spellLevel": 2, "list": ["Force Barrage"]}]},
                {"name": "Ambiguous", "spells": [{"spellLevel": 1, "list": ["Force Barrage", "Force Barrage"]}],
                 "prepared": [{"spellLevel": 1, "list": ["Force Barrage"]}]},
            ],
        }
    })
    .to_string();
    let sheet = read_sheet(&source).unwrap();
    let mut reference = crate::pathbuilder::preview(&source).unwrap().reference;
    for ability in &mut reference.abilities {
        ability.automatic = Some("spells:testSpell0000001".parse().unwrap());
    }
    let adapted = pathbuilder(&sheet, Some(&reference), Some(&retrieval)).unwrap();
    let occurrences = &adapted.occurrences;
    let occurrence = |id: &str| occurrences.iter().find(|entry| entry.id == id).unwrap();
    let owned = adapted.actor.items.as_value().unwrap();

    let first = occurrence("caster-0-prepared-0-0");
    let duplicate = occurrence("caster-0-prepared-0-1");
    assert_eq!(first.item_index, duplicate.item_index);
    assert_eq!(duplicate.label, "force barrage");
    assert_ne!(
        first.item_index,
        occurrence("caster-0-prepared-1-0").item_index
    );
    let ItemSourcePF2e::SpellSource(first_owned) = &owned[first.item_index.unwrap()] else {
        panic!("expected sparse owned spell");
    };
    assert_eq!(first_owned._id, SourcePresence::Missing);
    assert_eq!(
        first_owned.system.as_value().unwrap().level,
        SourcePresence::Missing
    );
    let ambiguous = occurrence("caster-1-prepared-0-0");
    assert_eq!(ambiguous.item_index, None);
    assert_ne!(
        occurrence("caster-1-known-0-0").item_index,
        occurrence("caster-1-known-0-1").item_index,
    );
}

#[test]
fn weapon_normalization_preserves_owned_runes_and_leaves_out_computed_attack() {
    let source = json!({"success": true, "build": {
        "name": "Martial", "level": 4,
        "weapons": [{
            "name": "Longsword", "qty": 1, "attack": 13, "die": "2d8", "damageType": "S",
            "damageBonus": 4, "pot": 1, "str": "Striking", "mat": "Cold Iron",
            "grade": "Low", "runes": ["flaming", "custom Rune"]
        }],
    }})
    .to_string();
    let parsed = read_sheet(&source).unwrap();
    let mut imported = pathbuilder(&parsed, None, None).unwrap();
    let owned = imported.actor.items.as_value().unwrap();
    let ItemSourcePF2e::WeaponSource(weapon) = &owned[0] else {
        panic!("expected owned weapon");
    };
    let system = weapon.system.as_value().unwrap();
    let damage = system.damage.as_value().unwrap();
    assert_eq!(
        damage.die,
        SourcePresence::Value(atlas_foundry_model::generated::WeaponDamageDie::D8)
    );
    assert_eq!(
        damage.damage_type,
        SourcePresence::Value(atlas_foundry_model::generated::ModularConfigDamageType::Slashing)
    );
    assert_eq!(damage.dice, SourcePresence::Missing);
    assert_eq!(damage.modifier, SourcePresence::Missing);
    assert_eq!(system.bonus, SourcePresence::Missing);
    assert_eq!(system.equipped, SourcePresence::Missing);
    let runes = system.runes.as_value().unwrap();
    assert_eq!(runes.striking.as_value().unwrap().as_i64(), Some(1));
    assert_eq!(runes.property.as_value().unwrap().len(), 1);
    let material = system.material.as_value().unwrap();
    assert_eq!(
        material.r#type,
        SourcePresence::Value(atlas_foundry_model::generated::WeaponMaterialSourceType::ColdIron)
    );
    let SourcePresence::Value(owned) = &mut imported.actor.items else {
        panic!("expected owned items");
    };
    let ItemSourcePF2e::WeaponSource(weapon) = &mut owned[0] else {
        panic!("expected owned weapon");
    };
    let SourcePresence::Value(system) = &mut weapon.system else {
        panic!("expected owned weapon system");
    };
    let SourcePresence::Value(runes) = &mut system.runes else {
        panic!("expected owned runes");
    };
    runes.potency = SourcePresence::Value(2.into());
    let sheet =
        super::super::prepare_normalized_import(&parsed, &imported, &source, None, None).unwrap();
    let row = |group| {
        &sheet
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|item| item.label == group)
            .unwrap()
            .rows[0]
    };
    let weapon = row("Weapons").equipment_summary.as_ref().unwrap();
    assert_eq!(weapon.identity.as_deref(), Some("+2 striking"));
    assert_eq!(
        weapon.properties.as_deref(),
        Some("flaming · custom Rune · Low-grade cold iron")
    );
    let strike = row("Strikes").strike.as_ref().unwrap();
    assert!(
        strike
            .damage
            .iter()
            .any(|fact| fact.label == "Weapon damage" && fact.value == "2d8+4 slashing")
    );
}

#[test]
fn an_equipment_name_cannot_supply_a_definition_for_an_imported_container() {
    use atlas_app_model::{SheetFactRole, SheetGroupKind};
    use atlas_search::test_support::{
        ReferencePreparation, hash, input, open_input_fixture, record, reference_inventory_identity,
    };

    let mut index = input(
        vec![
            record(
                "equipment",
                "Item",
                json!({
                    "_id": "testCloth0000000", "type": "equipment", "name": "Field Pack",
                    "system": {"bulk": {"value": 97}},
                }),
            ),
            record(
                "equipment",
                "Item",
                json!({
                    "_id": "testPack00000000", "type": "backpack", "name": "Scout Pack",
                    "system": {"bulk": {"value": 0.1, "capacity": 4}},
                }),
            ),
        ],
        false,
    );
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    index.context.reference_preparation = Some(ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: [("equipment".into(), Some("pf2e".into()))].into(),
        recipe: "test/v1".into(),
        input_hash: hash(b"normalization-container-test"),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    });
    let (retrieval, _artifact) = open_input_fixture(index).unwrap();
    let source = json!({"success": true, "build": {
        "name": "Scout", "level": 1, "feats": [], "specials": [], "spellCasters": [],
        "equipmentContainers": {
            "field": {"containerName": "Field Pack", "backpack": true},
            "scout": {"containerName": "Scout Pack", "backpack": true},
        },
    }})
    .to_string();
    let parsed = read_sheet(&source).unwrap();
    let sheet = super::super::prepare_import(&parsed, &source, None, Some(&retrieval)).unwrap();
    let metadata = |name: &str| {
        &sheet
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|group| group.kind == Some(SheetGroupKind::Container) && group.label == name)
            .unwrap()
            .rows[0]
    };
    let field = metadata("Field Pack");
    assert!(field.record_key.is_none());
    assert!(
        !field
            .facts
            .iter()
            .any(|fact| fact.role == Some(SheetFactRole::ItemDefinition))
    );
    let scout = metadata("Scout Pack");
    assert_eq!(
        scout.record_key.as_ref().unwrap().to_string(),
        "equipment:testPack00000000"
    );
    assert!(
        scout
            .facts
            .iter()
            .any(|fact| fact.role == Some(SheetFactRole::ItemDefinition)
                && fact.label == "Capacity"
                && fact.value == "4")
    );
    assert!(scout.facts.iter().any(|fact| fact.label == "Bulk"
        && fact.role == Some(SheetFactRole::ItemDefinition)
        && fact.display_value.as_deref() == Some("L")));
}

#[test]
fn checked_shield_definition_does_not_supply_owned_durability_or_carry_state() {
    use atlas_search::test_support::{
        ReferencePreparation, hash, input, open_input_fixture, record, reference_inventory_identity,
    };

    let mut index = input(
        vec![record(
            "equipment",
            "Item",
            json!({
                "_id": "testedShield0000",
                "type": "shield",
                "name": "Shared Shield",
                "system": {
                    "hp": {"max": 30, "value": 22},
                    "hardness": 6,
                    "quantity": 17,
                    "equipped": {"carryType": "held", "handsHeld": 1}
                }
            }),
        )],
        false,
    );
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    index.context.reference_preparation = Some(ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: [("equipment".into(), Some("pf2e".into()))].into(),
        recipe: "test/v1".into(),
        input_hash: hash(b"normalization-test"),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    });
    let (retrieval, _artifact) = open_input_fixture(index).unwrap();
    let sheet = read_sheet(
        &json!({
            "success": true,
            "build": {
                "name": "Defender", "level": 2,
                "armor": [{"name": "Shared Shield", "qty": 1, "worn": true}]
            }
        })
        .to_string(),
    )
    .unwrap();
    let imported = pathbuilder(&sheet, None, Some(&retrieval)).unwrap();
    let occurrence = &imported.occurrences[0];
    assert_eq!(occurrence.worn, Some(true));
    assert_eq!(
        occurrence
            .record_key
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some("equipment:testedShield0000")
    );
    let owned = imported.actor.items.as_value().unwrap();
    let ItemSourcePF2e::ShieldSource(shield) = &owned[occurrence.item_index.unwrap()] else {
        panic!("expected typed owned shield");
    };
    assert_eq!(shield._id, SourcePresence::Missing);
    assert_eq!(shield.flags, SourcePresence::Missing);
    let system = shield.system.as_value().unwrap();
    assert_eq!(system.quantity.as_value().unwrap().as_i64(), Some(1));
    assert_eq!(system.hp, SourcePresence::Missing);
    assert_eq!(system.hardness, SourcePresence::Missing);
    assert_eq!(system.equipped, SourcePresence::Missing);
    let shield = super::super::owned::active_shield(&super::occurrences(&imported)).unwrap();
    assert_eq!(shield.name, "Shared Shield");
    assert_eq!(shield.current_hp, None);
    let ambiguous = json!({
        "build": {"name":"Defender","level":2,"armor":[
            {"name":"Shared Shield","qty":1,"worn":true},
            {"name":"Unlinked Shield","prof":"shield","qty":1,"worn":true}
        ]}
    })
    .to_string();
    let ambiguous = pathbuilder(&read_sheet(&ambiguous).unwrap(), None, Some(&retrieval)).unwrap();
    assert!(super::super::owned::active_shield(&super::occurrences(&ambiguous)).is_none());
}

#[test]
fn typed_level_drives_sheet_hp_while_the_original_export_stays_at_its_level() {
    let source = json!({
        "build": {"name":"Defender","level":2,"abilities":{"con":14},
            "attributes":{"ancestryhp":8,"classhp":10,"bonushp":0,"bonushpPerLevel":0}}
    })
    .to_string();
    let sheet = read_sheet(&source).unwrap();
    let mut model = pathbuilder(&sheet, None, None).unwrap();
    let update = |model: &NormalizedImport| {
        super::super::prepare_normalized_import(&sheet, model, &source, None, None).unwrap()
    };
    let baseline = update(&model);
    assert_eq!(baseline.status.max_hp.unwrap().value, 32);
    let SourcePresence::Value(system) = &mut model.actor.system else {
        panic!("system")
    };
    let SourcePresence::Value(details) = &mut system.details else {
        panic!("details")
    };
    let SourcePresence::Value(level) = &mut details.level else {
        panic!("level")
    };
    level.value = SourcePresence::Value(3.into());
    let updated = update(&model);
    assert_eq!(sheet.level, 2);
    assert_eq!(updated.level, Some(3));
    assert_eq!(updated.status.max_hp.unwrap().value, 44);
    assert!(
        updated
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .flat_map(|group| &group.rows)
            .any(|row| row.label == "Max HP" && row.summary_value.as_deref() == Some("44"))
    );
}
