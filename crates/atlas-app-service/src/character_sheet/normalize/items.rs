use super::{
    ImportOccurrence, ImportedCasting, ability, ability_key, indexed_values, normalization_error,
    rank_for, source_context, str_value, text,
};
use crate::{
    AppServiceResult,
    character_sheet::{
        ability_identity, fact_value,
        inventory::{self, CheckedItems, ItemAdmission, ItemResolver},
        owned::Placement,
        progression, strikes, value,
    },
    pathbuilder_sheet::{CasterSource, ImportedCaster, ImportedEquipment, PathbuilderSheet},
};
use atlas_app_model::{SheetFactRole, SheetFactView, SheetRowView};
use atlas_domain::{RecordKey, normalize_record_name};
use atlas_foundry_model::{
    generated::{
        ArmorRuneSourcePropertyEntry, ItemMaterialSourceGrade, ItemMaterialSourceType,
        ItemSourcePF2e, ModularConfigDamageType,
        SpecificShieldDataIntegratedRunesOmitPropertyEntry, WeaponMaterialSourceType,
    },
    parse_item_source_pf2e,
};
use atlas_local_state::{PcAbility, PcAbilityKind, PcReference};
use atlas_search::AtlasRetrievalService;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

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
    pub(super) casting: Vec<ImportedCasting>,
    pub(super) checked: CheckedItems,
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
        let authored = &feat.authored;
        let kind = authored.kind();
        let family = if kind == PcAbilityKind::Heritage {
            "heritage"
        } else {
            "feat"
        };
        let (mut entry, _) = importer.ability(
            format!("feat-{index}"),
            &authored.name,
            kind,
            authored.choice.as_deref(),
        );
        entry.placement = Placement::Feat(authored.acquired_level());
        entry.facts = progression::feat_facts(feat);
        let mut system = Map::new();
        if family == "feat" {
            // The export provides the acquisition level. Item level and Foundry
            // slot IDs describe different facts and stay absent here.
            if let Some(level) = authored.acquired_level() {
                system.insert("level".into(), json!({"taken": level}));
            }
            let category = authored.category.to_ascii_lowercase();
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
        entry.placement = Placement::Special;
        // A special label can refer to any kind of rule. Preserve the link
        // without activating or manufacturing a condition, effect or grant.
        let family = checked.filter(|family| matches!(*family, "action" | "feat"));
        importer.push(entry, family, Map::new())?;
    }
    importer.equipment(sheet)?;
    let casting = importer.spellcasting(sheet)?;
    let formulas = inventory::sheet_formulas(sheet, &mut importer.resolver)?;
    Ok(OwnedImport {
        items: importer.owned,
        occurrences: importer.occurrences,
        casting,
        checked: importer.resolver.into_checked(),
        formulas,
    })
}

type AbilityIdentity = (PcAbilityKind, String, String);

struct Items<'a> {
    resolver: ItemResolver<'a>,
    owned: Vec<ItemSourcePF2e>,
    occurrences: Vec<ImportOccurrence>,
    abilities: HashMap<AbilityIdentity, &'a PcAbility>,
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
        let mut resolver = ItemResolver::new(retrieval);
        resolver.prefetch(
            abilities
                .values()
                .filter_map(|ability| ability.record_key()),
        )?;
        Ok(Self {
            resolver,
            owned: Vec::new(),
            occurrences: Vec::new(),
            abilities,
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
                checked = self.resolver.family(key);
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
        self.resolver.find(label, families, ItemAdmission::Checked)
    }

    fn family(&self, entry: &ImportOccurrence) -> Option<&'static str> {
        self.resolver.family(entry.record_key.as_ref()?)
    }

    fn push(
        &mut self,
        mut entry: ImportOccurrence,
        family: Option<&str>,
        system: Map<String, Value>,
    ) -> AppServiceResult<()> {
        if let Some(family) = family {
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
            entry.placement = Placement::Weapon;
            entry.facts = inventory::sheet_weapon_facts(weapon);
            if let Some(base) = base {
                entry.record_key = self.find(base, &["weapon"])?;
            }
            let definition = entry
                .record_key
                .as_ref()
                .and_then(|key| self.resolver.item(key))
                .map(atlas_record::source_record::ItemSourceView::from);
            let die = strikes::WeaponDie::from_export(weapon);
            let striking = text(&weapon.striking).and_then(striking);
            let damage_type = text(&weapon.damage_type).and_then(weapon_damage_type);
            entry.strike = strikes::imported(
                weapon,
                &die,
                definition,
                striking,
                damage_type.as_ref().and_then(Value::as_str),
            );
            let mut system = quantity(value(&weapon.quantity).copied());
            let mut damage = Map::new();
            if let Some(die) = die.token() {
                damage.insert("die".into(), json!(die));
            }
            if let Some(damage_type) = damage_type {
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
                striking,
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
            entry.placement = Placement::Armor;
            entry.facts = inventory::sheet_armor_facts(armor);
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
                entry.placement = Placement::Container;
                entry.facts = inventory::sheet_container_facts(container, label);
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
            entry.placement = Placement::Gear;
            entry.facts = inventory::gear_facts(amount, invested);
            entry.record_key = self.find(label, GEAR)?;
            entry.parent = container;
            let mut system = quantity(Some(amount));
            let family = self.family(&entry);
            if family == Some("kit") {
                entry
                    .facts
                    .retain(|fact| fact.role != Some(SheetFactRole::Quantity));
            }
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

    fn spellcasting(&mut self, sheet: &PathbuilderSheet) -> AppServiceResult<Vec<ImportedCasting>> {
        let mut casting = Vec::new();
        for caster in sheet.casters() {
            let id = caster.id();
            let (label, system) = match caster {
                CasterSource::Ranked { source, .. } => (
                    text(&source.name).unwrap_or("Unnamed caster").to_owned(),
                    caster_system(source),
                ),
                CasterSource::Focus {
                    tradition,
                    attribute,
                    source,
                    ..
                } => {
                    let mut system =
                        Map::from_iter([("prepared".into(), json!({"value": "focus"}))]);
                    casting_details(
                        &mut system,
                        Some(tradition),
                        ability_key(attribute),
                        value(&source.proficiency).copied(),
                    );
                    (format!("{tradition} focus · {attribute}"), system)
                }
            };
            let entry = self.occurrences.len();
            self.push(
                ImportOccurrence::new(id.clone(), &label),
                Some("spellcastingEntry"),
                system,
            )?;
            let spell_start = self.occurrences.len();
            let mut known_end = None;
            let mut prepared_only = HashMap::new();
            for spell in caster.spells() {
                if !spell.focus() && str_value(spell.label).is_none() {
                    continue;
                }
                let kind = if spell.focus() {
                    PcAbilityKind::FocusSpell
                } else {
                    PcAbilityKind::Spell
                };
                let (mut occurrence, _) = self.ability(spell.id(&id), spell.label, kind, None);
                occurrence.parent = Some(id.clone());
                occurrence.rank = spell.rank;
                occurrence.prepared = spell.prepared();
                if !occurrence.prepared {
                    self.push(occurrence, Some("spell"), spell_system(spell.rank))?;
                    continue;
                }
                let end = *known_end.get_or_insert(self.occurrences.len());
                let normalized_label = normalize_record_name(spell.label);
                let mut candidates = self.occurrences[spell_start..end]
                    .iter()
                    .filter(|known| normalize_record_name(&known.label) == normalized_label)
                    .peekable();
                let prepared_only_row = candidates.peek().is_none();
                let mut matching = candidates.filter(|known| {
                    known.rank == spell.rank && known.record_key == occurrence.record_key
                });
                let first = matching.next();
                if matching.next().is_none() {
                    occurrence.item_index = first.and_then(|known| known.item_index);
                }
                if prepared_only_row {
                    let identity = (spell.rank, normalized_label, occurrence.record_key.clone());
                    match prepared_only.entry(identity) {
                        std::collections::hash_map::Entry::Occupied(existing) => {
                            occurrence.item_index = Some(*existing.get());
                        }
                        std::collections::hash_map::Entry::Vacant(new) => {
                            new.insert(self.owned.len());
                            self.push(occurrence, Some("spell"), spell_system(spell.rank))?;
                            continue;
                        }
                    }
                }
                self.occurrences.push(occurrence);
            }
            casting.push(ImportedCasting {
                summary: crate::character_sheet::magic::ImportedCasterSummary::from_source(caster),
                entry,
                spells: spell_start..self.occurrences.len(),
            });
        }
        Ok(casting)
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
