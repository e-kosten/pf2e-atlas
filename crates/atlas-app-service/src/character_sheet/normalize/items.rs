use super::{
    ImportOccurrence, ImportPlacement, ability, ability_key, checked_item, indexed_values,
    normalization_error, rank_for, source_context, str_value, text,
};
use crate::{
    AppServiceResult,
    character_sheet::{
        ability_identity, fact_value, inventory, progression, row, unique_pf2e_record, value,
    },
    pathbuilder_sheet::{ImportedCaster, ImportedEquipment, ImportedSpellRank, PathbuilderSheet},
};
use atlas_app_model::{SheetFactView, SheetRowView};
use atlas_domain::{RecordKey, RecordKind, normalize_record_name};
use atlas_foundry_model::{
    FoundryDocumentSource,
    generated::{
        ArmorRuneSourcePropertyEntry, ItemMaterialSourceGrade, ItemMaterialSourceType,
        ItemSourcePF2e, ModularConfigDamageType,
        SpecificShieldDataIntegratedRunesOmitPropertyEntry, WeaponMaterialSourceType,
    },
    parse_item_source_pf2e,
};
use atlas_local_state::{PcAbility, PcAbilityKind, PcReference};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord};
use atlas_search::AtlasRetrievalService;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};

const GEAR: &[&str] = &[
    "ammo",
    "armor",
    "backpack",
    "book",
    "consumable",
    "equipment",
    "kit",
    "shield",
    "treasure",
    "weapon",
];

pub(super) struct OwnedImport {
    pub(super) items: Vec<ItemSourcePF2e>,
    pub(super) occurrences: Vec<ImportOccurrence>,
    pub(super) checked: HashMap<RecordKey, SourceBackedRecord>,
    pub(super) formulas: Vec<(String, Vec<SheetRowView>)>,
}

pub(super) fn normalize(
    sheet: &PathbuilderSheet,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<OwnedImport> {
    let mut importer = Items::new(reference, retrieval)?;
    for (family, field) in [
        ("ancestry", &sheet.ancestry),
        ("heritage", &sheet.heritage),
        ("class", &sheet.class),
        ("background", &sheet.background),
        ("deity", &sheet.deity),
    ] {
        let Some(label) = text(field).filter(|label| !label.eq_ignore_ascii_case("not set")) else {
            continue;
        };
        let mut entry = ImportOccurrence::new(family.into(), label);
        entry.record_key = importer.find(label, &[family])?;
        importer.push(entry, Some(family), Map::new())?;
    }
    for (index, (label, proficiency)) in indexed_values(&sheet.lores) {
        let label =
            str_value(label).map_or_else(|| "Unnamed Lore".into(), |name| format!("{name} Lore"));
        let entry = ImportOccurrence::new(format!("lore-{index}"), &label);
        let system = rank_for(*proficiency).map_or_else(Map::new, |rank| {
            Map::from_iter([("proficient".into(), json!({"value": rank}))])
        });
        importer.push(entry, Some("lore"), system)?;
    }
    for (index, feat) in indexed_values(&sheet.feats) {
        let (kind, family) = if feat.category == "Heritage" {
            (PcAbilityKind::Heritage, "heritage")
        } else {
            (PcAbilityKind::Feat, "feat")
        };
        let (mut entry, _) = importer.ability(
            format!("feat-{index}"),
            &feat.name,
            kind,
            feat.choice.as_deref(),
        );
        entry.choice = feat.choice.clone();
        entry.placement = ImportPlacement::Feat(feat.level);
        entry.facts = progression::feat_facts(feat);
        let mut system = Map::new();
        if family == "feat" {
            // The export provides the acquisition level. Item level and Foundry
            // slot IDs describe different facts and stay absent here.
            system.insert("level".into(), json!({"taken": feat.level}));
            let category = feat.category.to_ascii_lowercase();
            if matches!(
                category.as_str(),
                "ancestry" | "class" | "general" | "skill" | "bonus"
            ) {
                system.insert("category".into(), json!(category));
            }
        }
        importer.push(entry, Some(family), system)?;
    }
    for (index, label) in indexed_values(&sheet.specials) {
        let (mut entry, checked) = importer.ability(
            format!("special-{index}"),
            label,
            PcAbilityKind::Special,
            None,
        );
        entry.placement = ImportPlacement::Special;
        // A special label can refer to any kind of rule. Preserve the link
        // without activating or manufacturing a condition, effect or grant.
        let family = checked.filter(|family| matches!(*family, "action" | "feat"));
        importer.push(entry, family, Map::new())?;
    }
    importer.equipment(sheet)?;
    importer.spellcasting(sheet)?;
    let formulas = importer.formulas(sheet)?;
    Ok(OwnedImport {
        items: importer.owned,
        occurrences: importer.occurrences,
        checked: importer.checked,
        formulas,
    })
}

type AbilityIdentity = (PcAbilityKind, String, String);

struct Items<'a> {
    retrieval: Option<&'a AtlasRetrievalService>,
    owned: Vec<ItemSourcePF2e>,
    occurrences: Vec<ImportOccurrence>,
    abilities: HashMap<AbilityIdentity, &'a PcAbility>,
    checked: HashMap<RecordKey, SourceBackedRecord>,
    matches: HashMap<(String, Vec<&'static str>), Option<RecordKey>>,
}

impl<'a> Items<'a> {
    fn new(
        reference: Option<&'a PcReference>,
        retrieval: Option<&'a AtlasRetrievalService>,
    ) -> AppServiceResult<Self> {
        let abilities: HashMap<_, _> = reference
            .into_iter()
            .flat_map(|reference| &reference.abilities)
            .map(|ability| {
                (
                    ability_identity(ability.kind, &ability.label, ability.choice.as_deref()),
                    ability,
                )
            })
            .collect();
        let mut checked = HashMap::new();
        if let Some(retrieval) = retrieval {
            let keys = abilities
                .values()
                .filter_map(|ability| ability.record_key())
                .filter(|key| retrieval.is_pf2e_record(key))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            for batch in keys.chunks(256) {
                checked.extend(
                    retrieval
                        .read_source_records(batch)?
                        .into_iter()
                        .filter(|record| matches!(record.source(), FoundryDocumentSource::Item(_)))
                        .map(|record| (record.key().clone(), record)),
                );
            }
        }
        Ok(Self {
            retrieval,
            owned: Vec::new(),
            occurrences: Vec::new(),
            abilities,
            checked,
            matches: HashMap::new(),
        })
    }

    fn ability(
        &self,
        id: String,
        label: &str,
        kind: PcAbilityKind,
        choice: Option<&str>,
    ) -> (ImportOccurrence, Option<&'static str>) {
        let mut entry = ImportOccurrence::new(id, label);
        let mut checked = None;
        if let Some(ability) = self.abilities.get(&ability_identity(kind, label, choice)) {
            entry.ability_key = Some(ability.key.clone());
            if let Some(key) = ability.record_key() {
                checked = self.checked_family(key);
                if checked.is_some() {
                    entry.record_key = Some(key.clone());
                }
            }
        }
        (entry, checked)
    }

    fn find(
        &mut self,
        label: &str,
        families: &[&'static str],
    ) -> AppServiceResult<Option<RecordKey>> {
        let Some(retrieval) = self.retrieval else {
            return Ok(None);
        };
        let key = (normalize_record_name(label), families.to_vec());
        if let Some(target) = self.matches.get(&key) {
            return Ok(target.clone());
        }
        let candidate = unique_pf2e_record(retrieval, label, |summary| {
            if families.is_empty() {
                summary.record_kind.as_value() == Some(&RecordKind::Equipment)
            } else {
                summary
                    .source_type
                    .as_value()
                    .is_some_and(|family| families.contains(&family.as_str()))
            }
        })?;
        let target = if let Some(candidate) = candidate {
            if !self.checked.contains_key(&candidate)
                && let Some(record) = retrieval
                    .read_source_records(std::slice::from_ref(&candidate))?
                    .into_iter()
                    .next()
                && matches!(record.source(), FoundryDocumentSource::Item(_))
            {
                self.checked.insert(candidate.clone(), record);
            }
            self.checked_family(&candidate)
                .is_some_and(|family| families.is_empty() || families.contains(&family))
                .then_some(candidate)
        } else {
            None
        };
        self.matches.insert(key, target.clone());
        Ok(target)
    }

    fn family(&self, entry: &ImportOccurrence) -> Option<&'static str> {
        self.checked_family(entry.record_key.as_ref()?)
    }

    fn checked_family(&self, key: &RecordKey) -> Option<&'static str> {
        Some(ItemSourceView::from(checked_item(&self.checked, key)?).family())
    }

    fn formulas(
        &mut self,
        sheet: &PathbuilderSheet,
    ) -> AppServiceResult<Vec<(String, Vec<SheetRowView>)>> {
        inventory::formula_entries(sheet)
            .map(|(title, labels)| {
                let rows = labels
                    .map(|label| {
                        let key = self.find(label, &[])?;
                        let facts = key
                            .as_ref()
                            .and_then(|key| checked_item(&self.checked, key))
                            .map_or_else(Vec::new, inventory::definition_facts);
                        let mut row = row(label, facts);
                        row.record_key = key;
                        Ok(row)
                    })
                    .collect::<AppServiceResult<_>>()?;
                Ok((title, rows))
            })
            .collect()
    }

    fn push(
        &mut self,
        mut entry: ImportOccurrence,
        family: Option<&str>,
        system: Map<String, Value>,
    ) -> AppServiceResult<()> {
        if let Some(family) = family {
            entry.facts.retain(|fact| {
                let modeled = match fact.label.as_str() {
                    "Quantity" => system.get("quantity"),
                    "Material" => system
                        .get("material")
                        .and_then(|material| material.get("type")),
                    "Grade" => system
                        .get("material")
                        .and_then(|material| material.get("grade")),
                    "Potency" => system.get("runes").and_then(|runes| runes.get("potency")),
                    "Striking" => system.get("runes").and_then(|runes| runes.get("striking")),
                    "Resilient" => system.get("runes").and_then(|runes| runes.get("resilient")),
                    "Runes" => system.get("runes").and_then(|runes| runes.get("property")),
                    "State" => system
                        .get("equipped")
                        .and_then(|state| state.get("invested")),
                    _ => None,
                };
                modeled.is_none()
            });
            let mut item = json!({"type": family, "name": entry.label});
            if !system.is_empty() {
                item["system"] = Value::Object(system);
            }
            let item = parse_item_source_pf2e(source_context(), item.to_string().as_bytes())
                .map_err(|_| normalization_error())?;
            entry.item_index = Some(self.owned.len());
            self.owned.push(item);
        }
        self.occurrences.push(entry);
        Ok(())
    }

    fn equipment(&mut self, sheet: &PathbuilderSheet) -> AppServiceResult<()> {
        for (index, weapon) in indexed_values(&sheet.weapons) {
            let base = text(&weapon.name);
            let name = text(&weapon.display).or(base).unwrap_or("Unnamed weapon");
            let mut entry = ImportOccurrence::new(format!("weapon-{index}"), name);
            entry.placement = ImportPlacement::Weapon;
            entry.facts = inventory::weapon_facts(weapon);
            if let Some(base) = base {
                entry.record_key = self.find(base, &["weapon"])?;
            }
            let mut system = quantity(value(&weapon.quantity).copied());
            let mut damage = Map::new();
            if let Some(die) = text(&weapon.die).and_then(weapon_die) {
                damage.insert("die".into(), json!(die));
            }
            if let Some(damage_type) = text(&weapon.damage_type).and_then(weapon_damage_type) {
                damage.insert("damageType".into(), damage_type);
            }
            // Signed damage modifiers and the total dice count are exported
            // outcomes, so importing them as base item data would double-count.
            if !damage.is_empty() {
                system.insert("damage".into(), Value::Object(damage));
            }
            add_material::<WeaponMaterialSourceType>(
                &mut system,
                text(&weapon.material),
                text(&weapon.grade),
            );
            let runes = runes::<SpecificShieldDataIntegratedRunesOmitPropertyEntry>(
                &mut entry.facts,
                value(&weapon.potency).copied(),
                "striking",
                text(&weapon.striking).and_then(striking),
                crate::character_sheet::values(&weapon.runes).map(String::as_str),
            );
            if !runes.is_empty() {
                system.insert("runes".into(), Value::Object(runes));
            }
            self.push(entry, Some("weapon"), system)?;
        }
        for (index, armor) in indexed_values(&sheet.armor) {
            let base = text(&armor.name);
            let name = text(&armor.display).or(base).unwrap_or("Unnamed armor");
            let mut entry = ImportOccurrence::new(format!("armor-{index}"), name);
            entry.placement = ImportPlacement::Armor;
            entry.facts = inventory::armor_facts(armor);
            let exported_shield =
                text(&armor.proficiency).is_some_and(|name| name.eq_ignore_ascii_case("shield"));
            if let Some(base) = base {
                let families: &[_] = if exported_shield {
                    &["shield"]
                } else {
                    &["armor", "shield"]
                };
                entry.record_key = self.find(base, families)?;
            }
            entry.worn = value(&armor.worn).copied();
            let shield = self.family(&entry) == Some("shield") || exported_shield;
            let mut system = quantity(value(&armor.quantity).copied());
            let family = if shield {
                "shield"
            } else {
                if entry.worn == Some(true) {
                    system.insert(
                        "equipped".into(),
                        json!({"carryType": "worn", "inSlot": true}),
                    );
                }
                if let Some(category) = text(&armor.proficiency)
                    .filter(|name| matches!(*name, "unarmored" | "light" | "medium" | "heavy"))
                {
                    system.insert("category".into(), json!(category));
                }
                add_material::<ItemMaterialSourceType>(
                    &mut system,
                    text(&armor.material),
                    text(&armor.grade),
                );
                let runes = runes::<ArmorRuneSourcePropertyEntry>(
                    &mut entry.facts,
                    value(&armor.potency).copied(),
                    "resilient",
                    text(&armor.resilient).and_then(resilient),
                    crate::character_sheet::values(&armor.runes).map(String::as_str),
                );
                if !runes.is_empty() {
                    system.insert("runes".into(), Value::Object(runes));
                }
                "armor"
            };
            self.push(entry, Some(family), system)?;
        }
        if let Some(containers) = value(&sheet.equipment_containers) {
            for (key, raw) in containers {
                let Some(container) = value(raw) else {
                    continue;
                };
                let label = text(&container.container_name).unwrap_or("Unnamed container");
                let mut entry = ImportOccurrence::new(container_id(key), label);
                entry.placement = ImportPlacement::Container;
                entry.facts = inventory::container_facts(container);
                entry.record_key = self.find(label, &["backpack"])?;
                let physical = self.family(&entry).is_some()
                    || value(&container.backpack) == Some(&true)
                    || value(&container.bag_of_holding) == Some(&true);
                self.push(entry, physical.then_some("backpack"), Map::new())?;
            }
        }
        for (index, item) in indexed_values(&sheet.equipment) {
            let (label, amount, container, invested) = match item {
                ImportedEquipment::InContainer(label, amount, container, invested) => {
                    (label, *amount, Some(container_id(container)), invested)
                }
                ImportedEquipment::Uncontained(label, amount, invested) => {
                    (label, *amount, None, invested)
                }
            };
            let mut entry = ImportOccurrence::new(format!("gear-{index}"), label);
            entry.placement = ImportPlacement::Gear;
            entry.facts = inventory::gear_facts(amount, invested);
            entry.record_key = self.find(label, GEAR)?;
            entry.parent = container;
            let mut system = quantity(Some(amount));
            let family = self.family(&entry);
            if matches!(family, Some("armor" | "equipment" | "weapon")) {
                let investment = match invested.as_str() {
                    "Invested" => Some(true),
                    "Not Invested" => Some(false),
                    _ => None,
                };
                if let Some(investment) = investment {
                    system.insert("equipped".into(), json!({"invested": investment}));
                }
            }
            self.push(entry, family, system)?;
        }
        Ok(())
    }

    fn spellcasting(&mut self, sheet: &PathbuilderSheet) -> AppServiceResult<()> {
        for (index, caster) in indexed_values(&sheet.spell_casters) {
            let id = format!("caster-{index}");
            let label = text(&caster.name).unwrap_or("Unnamed caster");
            let entry = ImportOccurrence::new(id.clone(), label);
            self.push(entry, Some("spellcastingEntry"), caster_system(caster))?;
            let known_start = self.occurrences.len();
            self.spell_rows(&id, "known", indexed_values(&caster.spells), known_start)?;
            self.spell_rows(
                &id,
                "prepared",
                indexed_values(&caster.prepared),
                known_start,
            )?;
        }
        if let Some(traditions) = value(&sheet.focus) {
            for (tradition_index, (tradition, casting)) in traditions.iter().enumerate() {
                let Some(casting) = value(casting) else {
                    continue;
                };
                for (caster_index, (attribute, raw)) in casting.iter().enumerate() {
                    let Some(caster) = value(raw) else { continue };
                    let id = format!("focus-caster-{tradition_index}-{caster_index}");
                    let label = format!("{tradition} focus · {attribute}");
                    let mut system =
                        Map::from_iter([("prepared".into(), json!({"value": "focus"}))]);
                    casting_details(
                        &mut system,
                        Some(tradition),
                        ability_key(attribute),
                        value(&caster.proficiency).copied(),
                    );
                    self.push(
                        ImportOccurrence::new(id.clone(), &label),
                        Some("spellcastingEntry"),
                        system,
                    )?;
                    for (key, list, rank) in [
                        ("cantrip", &caster.focus_cantrips, Some(0)),
                        ("spell", &caster.focus_spells, None),
                    ] {
                        for (index, label) in indexed_values(list) {
                            let (mut entry, _) = self.ability(
                                format!("{id}-{key}-{index}"),
                                label,
                                PcAbilityKind::FocusSpell,
                                None,
                            );
                            entry.parent = Some(id.clone());
                            entry.rank = rank;
                            self.push(entry, Some("spell"), Map::new())?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn spell_rows<'b>(
        &mut self,
        caster: &str,
        list: &str,
        rows: impl Iterator<Item = (usize, &'b ImportedSpellRank)>,
        known_start: usize,
    ) -> AppServiceResult<()> {
        let known_end = self.occurrences.len();
        let mut prepared_only = HashMap::new();
        for (row_index, row) in rows {
            let rank = value(&row.spell_level).copied();
            for (index, label) in indexed_values(&row.list) {
                if str_value(label).is_none() {
                    continue;
                }
                let (mut entry, _) = self.ability(
                    format!("{caster}-{list}-{row_index}-{index}"),
                    label,
                    PcAbilityKind::Spell,
                    None,
                );
                entry.parent = Some(caster.to_owned());
                entry.rank = rank;
                entry.prepared = list == "prepared";
                if entry.prepared {
                    let normalized_label = normalize_record_name(label);
                    let mut candidates = self.occurrences[known_start..known_end]
                        .iter()
                        .filter(|known| normalize_record_name(&known.label) == normalized_label)
                        .peekable();
                    let prepared_only_row = candidates.peek().is_none();
                    let mut matching = candidates
                        .filter(|known| known.rank == rank && known.record_key == entry.record_key);
                    let first = matching.next();
                    if matching.next().is_none() {
                        entry.item_index = first.and_then(|known| known.item_index);
                    }
                    if prepared_only_row {
                        let identity = (rank, normalized_label, entry.record_key.clone());
                        match prepared_only.entry(identity) {
                            std::collections::hash_map::Entry::Occupied(existing) => {
                                entry.item_index = Some(*existing.get());
                            }
                            std::collections::hash_map::Entry::Vacant(new) => {
                                new.insert(self.owned.len());
                                self.push(entry, Some("spell"), spell_system(rank))?;
                                continue;
                            }
                        }
                    }
                    self.occurrences.push(entry);
                } else {
                    self.push(entry, Some("spell"), spell_system(rank))?;
                }
            }
        }
        Ok(())
    }
}

fn spell_system(rank: Option<i64>) -> Map<String, Value> {
    // The rank in the caster's collection can differ from the rule's base rank.
    rank.filter(|rank| (1..=10).contains(rank))
        .map(|rank| Map::from_iter([("location".into(), json!({"heightenedLevel": rank}))]))
        .unwrap_or_default()
}

fn container_id(key: &str) -> String {
    format!("container-{key}")
}

fn quantity(amount: Option<i64>) -> Map<String, Value> {
    amount
        .into_iter()
        .map(|amount| ("quantity".into(), json!(amount)))
        .collect()
}

fn weapon_die(formula: &str) -> Option<&str> {
    let (count, _) = formula.split_once('d')?;
    if !count.is_empty() && !count.parse::<u16>().is_ok_and(|count| count > 0) {
        return None;
    }
    let die = &formula[count.len()..];
    matches!(die, "d4" | "d6" | "d8" | "d10" | "d12").then_some(die)
}

fn weapon_damage_type(value: &str) -> Option<Value> {
    let value = match value {
        "B" => "bludgeoning".into(),
        "P" => "piercing".into(),
        "S" => "slashing".into(),
        _ => value.to_ascii_lowercase(),
    };
    known::<ModularConfigDamageType>(&value)
}

fn known<T: DeserializeOwned>(value: &str) -> Option<Value> {
    let value = Value::String(value.trim().to_owned());
    serde_json::from_value::<T>(value.clone()).ok()?;
    Some(value)
}

fn add_material<T: DeserializeOwned>(
    system: &mut Map<String, Value>,
    kind: Option<&str>,
    grade: Option<&str>,
) {
    let mut fields = Map::new();
    if let Some(kind) =
        kind.and_then(|kind| known::<T>(&kind.to_ascii_lowercase().replace(' ', "-")))
    {
        fields.insert("type".into(), kind);
    }
    if let Some(grade) =
        grade.and_then(|grade| known::<ItemMaterialSourceGrade>(&grade.to_ascii_lowercase()))
    {
        fields.insert("grade".into(), grade);
    }
    if !fields.is_empty() {
        system.insert("material".into(), Value::Object(fields));
    }
}

fn runes<'a, T: DeserializeOwned>(
    facts: &mut Vec<SheetFactView>,
    potency: Option<i64>,
    bonus_kind: &str,
    bonus: Option<u8>,
    property: impl Iterator<Item = &'a str>,
) -> Map<String, Value> {
    let mut runes = Map::new();
    if let Some(potency) = potency.filter(|n| (0..=4).contains(n)) {
        runes.insert("potency".into(), json!(potency));
    }
    if let Some(bonus) = bonus {
        runes.insert(bonus_kind.into(), json!(bonus));
    }
    let mut typed = Vec::new();
    let mut unrecognized = Vec::new();
    for rune in property {
        if let Some(value) = known::<T>(rune) {
            typed.push(value);
        } else {
            unrecognized.push(rune);
        }
    }
    if !typed.is_empty() {
        runes.insert("property".into(), Value::Array(typed));
        if !unrecognized.is_empty() {
            facts.push(fact_value("Other runes", unrecognized.join(", ")));
        }
    }
    runes
}

fn striking(value: &str) -> Option<u8> {
    match value.to_ascii_lowercase().replace(' ', "").as_str() {
        "striking" => Some(1),
        "greaterstriking" => Some(2),
        "majorstriking" => Some(3),
        _ => None,
    }
}

fn resilient(value: &str) -> Option<u8> {
    match value.to_ascii_lowercase().replace(' ', "").as_str() {
        "resilient" => Some(1),
        "greaterresilient" => Some(2),
        "majorresilient" => Some(3),
        _ => None,
    }
}

fn caster_system(caster: &ImportedCaster) -> Map<String, Value> {
    let mut system = Map::new();
    casting_details(
        &mut system,
        text(&caster.magic_tradition),
        ability(&caster.ability),
        value(&caster.proficiency).copied(),
    );
    let mode = if value(&caster.innate) == Some(&true) {
        Some("innate")
    } else {
        text(&caster.spellcasting_type).filter(|mode| {
            matches!(
                *mode,
                "prepared" | "spontaneous" | "focus" | "innate" | "items" | "ritual"
            )
        })
    };
    if let Some(mode) = mode {
        system.insert("prepared".into(), json!({"value": mode}));
    }
    let slots: Map<_, _> = indexed_values(&caster.per_day)
        .filter(|(rank, slots)| *rank <= 10 && **slots >= 0)
        .map(|(rank, slots)| (format!("slot{rank}"), json!({"max": slots})))
        .collect();
    if !slots.is_empty() {
        system.insert("slots".into(), Value::Object(slots));
    }
    system
}

fn casting_details(
    system: &mut Map<String, Value>,
    tradition: Option<&str>,
    attribute: Option<&str>,
    proficiency: Option<i64>,
) {
    if let Some(tradition) =
        tradition.filter(|name| matches!(*name, "arcane" | "divine" | "occult" | "primal"))
    {
        system.insert("tradition".into(), json!({"value": tradition}));
    }
    if let Some(attribute) = attribute {
        system.insert("ability".into(), json!({"value": attribute}));
    }
    if let Some(rank) = proficiency.and_then(rank_for) {
        system.insert("proficiency".into(), json!({"value": rank}));
    }
}
