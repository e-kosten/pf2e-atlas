use super::*;
use crate::pathbuilder_sheet::{
    ImportedArmor, ImportedContainer, ImportedEquipment, ImportedWeapon,
};
use atlas_domain::RecordKind;
use atlas_foundry_model::{FoundryDocumentSource, generated::ItemSourcePF2e};
use atlas_record::source_record::ItemSourceView;

#[derive(Default)]
struct EquipmentDefinition {
    bulk: Option<String>,
    capacity: Option<String>,
    shield_hardness: Option<String>,
    shield_max_hp: Option<String>,
    shield: bool,
}

impl EquipmentDefinition {
    fn from_item(item: &ItemSourcePF2e) -> Self {
        let mut facts = Self {
            bulk: ItemSourceView::from(item)
                .physical_bulk()
                .value()
                .map(ToString::to_string),
            ..Self::default()
        };
        match item {
            ItemSourcePF2e::ContainerSource(container) => {
                facts.capacity = container
                    .system
                    .as_value()
                    .and_then(|s| s.bulk.as_value()?.capacity.as_value())
                    .map(ToString::to_string);
            }
            ItemSourcePF2e::ShieldSource(shield) => {
                facts.shield = true;
                if let Some(system) = shield.system.as_value() {
                    facts.shield_hardness = system.hardness.as_value().map(ToString::to_string);
                    facts.shield_max_hp = system
                        .hp
                        .as_value()
                        .and_then(|hp| hp.max.as_value())
                        .map(ToString::to_string);
                }
            }
            _ => {}
        }
        facts
    }
    fn append(&self, output: &mut Vec<SheetFactView>) {
        add_role_facts(
            output,
            [
                (
                    SheetFactRole::ItemDefinition,
                    "Base item Bulk",
                    self.bulk.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base container capacity",
                    self.capacity.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base shield Hardness",
                    self.shield_hardness.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base shield maximum HP",
                    self.shield_max_hp.clone(),
                ),
            ],
        );
    }
}

pub(super) fn definition_facts(item: &ItemSourcePF2e) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    EquipmentDefinition::from_item(item).append(&mut facts);
    facts
}

pub(super) fn typed_item_facts(item: ItemSourceView<'_>) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    match item {
        ItemSourceView::WeaponSource(weapon) => {
            if let Some(system) = weapon.system.as_value() {
                if let Some(material) = system.material.as_value() {
                    material_facts(
                        &mut facts,
                        material.r#type.as_value(),
                        material.grade.as_value(),
                    );
                }
                if let Some(runes) = system.runes.as_value() {
                    rune_facts(
                        &mut facts,
                        runes.potency.as_value(),
                        "Striking",
                        runes.striking.as_value(),
                        runes.property.as_value(),
                    );
                }
                investment_fact(&mut facts, system.equipped.as_value());
            }
        }
        ItemSourceView::ArmorSource(armor) => {
            if let Some(system) = armor.system.as_value() {
                if let Some(material) = system.material.as_value() {
                    material_facts(
                        &mut facts,
                        material.r#type.as_value(),
                        material.grade.as_value(),
                    );
                }
                if let Some(runes) = system.runes.as_value() {
                    rune_facts(
                        &mut facts,
                        runes.potency.as_value(),
                        "Resilient",
                        runes.resilient.as_value(),
                        runes.property.as_value(),
                    );
                }
                investment_fact(&mut facts, system.equipped.as_value());
            }
        }
        ItemSourceView::EquipmentSource(equipment) => {
            investment_fact(
                &mut facts,
                equipment
                    .system
                    .as_value()
                    .and_then(|system| system.equipped.as_value()),
            );
        }
        _ => {}
    }
    facts
}

fn investment_fact(
    facts: &mut Vec<SheetFactView>,
    equipped: Option<&atlas_foundry_model::generated::EquippedData>,
) {
    if let Some(invested) = equipped.and_then(|equipped| equipped.invested.as_value()) {
        facts.push(role_fact(
            SheetFactRole::State,
            "State",
            if *invested {
                "Invested"
            } else {
                "Not Invested"
            },
        ));
    }
}

fn material_facts(
    facts: &mut Vec<SheetFactView>,
    material: Option<&impl serde::Serialize>,
    grade: Option<&impl serde::Serialize>,
) {
    let token = |value: Option<String>| value.map(|value| sentence_case(&value));
    add_facts(
        facts,
        [
            (
                "Material",
                token(material.and_then(crate::presentation::source_token)),
            ),
            (
                "Grade",
                token(grade.and_then(crate::presentation::source_token)),
            ),
        ],
    );
}

fn rune_facts(
    facts: &mut Vec<SheetFactView>,
    potency: Option<&serde_json::Number>,
    tier_name: &str,
    tier: Option<&serde_json::Number>,
    property: Option<&Vec<impl serde::Serialize>>,
) {
    let tier = tier
        .and_then(serde_json::Number::as_u64)
        .and_then(|tier| match tier {
            1 => Some(tier_name.to_owned()),
            2 => Some(format!("Greater {}", tier_name.to_ascii_lowercase())),
            3 => Some(format!("Major {}", tier_name.to_ascii_lowercase())),
            _ => None,
        });
    let property = property
        .into_iter()
        .flatten()
        .filter_map(crate::presentation::source_token)
        .collect::<Vec<_>>();
    add_facts(
        facts,
        [
            (
                "Potency",
                potency
                    .and_then(serde_json::Number::as_i64)
                    .map(|value| format!("{value:+}")),
            ),
            (tier_name, tier),
            ("Runes", (!property.is_empty()).then(|| property.join(", "))),
        ],
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ItemFamily {
    Any,
    Weapon,
    Armor,
}

pub(super) struct ItemLinks<'a> {
    retrieval: Option<&'a AtlasRetrievalService>,
    matches: HashMap<(ItemFamily, String), Option<RecordKey>>,
    definitions: HashMap<RecordKey, EquipmentDefinition>,
}

impl<'a> ItemLinks<'a> {
    pub(super) fn new(retrieval: Option<&'a AtlasRetrievalService>) -> Self {
        Self {
            retrieval,
            matches: HashMap::new(),
            definitions: HashMap::new(),
        }
    }

    fn link(
        &mut self,
        row: &mut SheetRowView,
        family: ItemFamily,
        base: &str,
    ) -> AppServiceResult<bool> {
        let Some(retrieval) = self.retrieval else {
            return Ok(false);
        };
        if base.trim().is_empty() {
            return Ok(false);
        }
        let key = (family, normalize_record_name(base));
        if !self.matches.contains_key(&key) {
            let target = unique_pf2e_record(retrieval, base, |record| {
                record.record_kind.as_value() == Some(&RecordKind::Equipment)
                    && match family {
                        ItemFamily::Any => true,
                        ItemFamily::Weapon => record
                            .source_type
                            .as_value()
                            .is_some_and(|kind| kind == "weapon"),
                        ItemFamily::Armor => record
                            .source_type
                            .as_value()
                            .is_some_and(|kind| matches!(kind.as_str(), "armor" | "shield")),
                    }
            })?;
            self.matches.insert(key.clone(), target);
        }
        row.record_key.clone_from(&self.matches[&key]);
        let Some(record_key) = &row.record_key else {
            return Ok(false);
        };
        if !self.definitions.contains_key(record_key) {
            let facts = retrieval
                .read_source_records(std::slice::from_ref(record_key))?
                .first()
                .and_then(|source| match source.source() {
                    FoundryDocumentSource::Item(item) => Some(EquipmentDefinition::from_item(item)),
                    _ => None,
                })
                .unwrap_or_default();
            self.definitions.insert(record_key.clone(), facts);
        }
        let facts = &self.definitions[record_key];
        facts.append(&mut row.facts);
        Ok(facts.shield)
    }
}

pub(super) fn weapon_facts(weapon: &ImportedWeapon) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    add_role_facts(
        &mut facts,
        [
            (SheetFactRole::Quantity, "Quantity", shown(&weapon.quantity)),
            (SheetFactRole::Primary, "Attack", signed(&weapon.attack)),
            (SheetFactRole::Primary, "Damage die", shown(&weapon.die)),
            (
                SheetFactRole::Primary,
                "Damage type",
                source_label(&weapon.damage_type, damage_type),
            ),
            (
                SheetFactRole::Primary,
                "Damage bonus",
                signed(&weapon.damage_bonus),
            ),
        ],
    );
    add_facts(
        &mut facts,
        [
            ("Base weapon", shown(&weapon.name)),
            ("Proficiency", title_case(&weapon.proficiency)),
            ("Potency", signed(&weapon.potency)),
            ("Striking", title_case(&weapon.striking)),
            ("Material", title_case(&weapon.material)),
            ("Grade", title_case(&weapon.grade)),
            ("Runes", text_list(&weapon.runes)),
            ("Increased dice", yes_no(&weapon.increased_dice)),
            ("Inventor weapon", yes_no(&weapon.is_inventor)),
        ],
    );
    facts
}

pub(super) fn armor_facts(worn: &ImportedArmor) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    add_role_facts(
        &mut facts,
        [
            (SheetFactRole::Quantity, "Quantity", shown(&worn.quantity)),
            (SheetFactRole::Primary, "Worn", yes_no(&worn.worn)),
            (
                SheetFactRole::Primary,
                "Proficiency",
                title_case(&worn.proficiency),
            ),
        ],
    );
    add_facts(
        &mut facts,
        [
            ("Base armor", shown(&worn.name)),
            ("Potency", signed(&worn.potency)),
            ("Resilient", title_case(&worn.resilient)),
            ("Material", title_case(&worn.material)),
            ("Grade", title_case(&worn.grade)),
            ("Runes", text_list(&worn.runes)),
        ],
    );
    facts
}

pub(super) fn container_facts(container: &ImportedContainer) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            ("Bag of holding", yes_no(&container.bag_of_holding)),
            ("Backpack", yes_no(&container.backpack)),
            ("Augmentations", yes_no(&container.augmentations)),
        ],
    );
    facts
}

pub(super) fn gear_facts(quantity: i64, state: &str) -> Vec<SheetFactView> {
    let mut facts = vec![role_fact(SheetFactRole::Quantity, "Quantity", quantity)];
    if !state.is_empty() {
        facts.push(role_fact(SheetFactRole::State, "State", state));
    }
    facts
}

pub(super) fn equipment(
    sheet: &PathbuilderSheet,
    links: &mut ItemLinks<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    let mut weapons = Vec::new();
    for (index, weapon) in normalize::indexed_values(&sheet.weapons) {
        let facts = weapon_facts(weapon);
        let base = name(&weapon.name, "");
        let mut item = row(
            name(
                &weapon.display,
                if base.is_empty() {
                    "Unnamed weapon"
                } else {
                    base
                },
            ),
            facts,
        );
        item.occurrence_id = Some(format!("weapon-{index}"));
        links.link(&mut item, ItemFamily::Weapon, base)?;
        weapons.push(item);
    }
    let mut armor = Vec::new();
    for (index, worn) in normalize::indexed_values(&sheet.armor) {
        let facts = armor_facts(worn);
        let base = name(&worn.name, "");
        let mut item = row(
            name(
                &worn.display,
                if base.is_empty() {
                    "Unnamed armor"
                } else {
                    base
                },
            ),
            facts,
        );
        item.occurrence_id = Some(format!("armor-{index}"));
        let shield = links.link(&mut item, ItemFamily::Armor, base)?;
        if shield {
            item.kind = Some(SheetRowKind::Shield);
        }
        armor.push(item);
    }

    let mut groups = vec![
        typed_group(SheetGroupKind::Weapons, "Weapons", weapons),
        typed_group(SheetGroupKind::Armor, "Armor & shields", armor),
        typed_group(SheetGroupKind::Gear, "Loose gear", Vec::new()),
    ];
    let loose = groups.len() - 1;
    let mut container_indices = HashMap::new();
    let mut counts = HashMap::new();
    let mut ordinals = HashMap::new();
    let containers = value(&sheet.equipment_containers).into_iter().flatten();
    for (_, container) in containers.clone() {
        if let Some(container) = value(container) {
            *counts
                .entry(name(&container.container_name, "Unnamed container"))
                .or_insert(0) += 1;
        }
    }
    for (id, container) in containers {
        if let Some(container) = value(container) {
            let label = name(&container.container_name, "Unnamed container");
            let facts = container_facts(container);
            container_indices.insert(id.as_str(), groups.len());
            let display = if counts[label] > 1 {
                let ordinal = ordinals.entry(label).or_insert(0);
                *ordinal += 1;
                format!("{label} ({ordinal})")
            } else {
                label.to_owned()
            };
            let mut metadata = row("Container", facts);
            metadata.occurrence_id = Some(format!("container-{id}"));
            links.link(&mut metadata, ItemFamily::Any, label)?;
            metadata.kind = Some(SheetRowKind::ContainerMetadata);
            let mut container_group =
                typed_group(SheetGroupKind::Container, display, vec![metadata]);
            container_group.container_id = Some(id.clone());
            groups.push(container_group);
        }
    }
    for (index, entry) in normalize::indexed_values(&sheet.equipment) {
        let (label, quantity, container, state) = match entry {
            ImportedEquipment::InContainer(label, quantity, id, state) => {
                (label, quantity, Some(id.as_str()), state)
            }
            ImportedEquipment::Uncontained(label, quantity, state) => {
                (label, quantity, None, state)
            }
        };
        let facts = gear_facts(*quantity, state);
        let group_index = if let Some(id) = container {
            *container_indices.entry(id).or_insert_with(|| {
                let mut unresolved = typed_group(
                    SheetGroupKind::Container,
                    format!("Unresolved container ({id})"),
                    Vec::new(),
                );
                unresolved.container_id = Some(id.to_owned());
                groups.push(unresolved);
                groups.len() - 1
            })
        } else {
            loose
        };
        let mut item = row(label, facts);
        item.occurrence_id = Some(format!("gear-{index}"));
        links.link(&mut item, ItemFamily::Any, label)?;
        groups[group_index].rows.push(item);
    }

    Ok(groups)
}

fn coin_facts(sheet: &PathbuilderSheet) -> Option<Vec<SheetFactView>> {
    let money = value(&sheet.money)?;
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            ("pp", shown(&money.pp)),
            ("gp", shown(&money.gp)),
            ("sp", shown(&money.sp)),
            ("cp", shown(&money.cp)),
        ],
    );
    Some(facts)
}

pub(super) fn coin_rows(sheet: &PathbuilderSheet) -> Vec<SheetRowView> {
    coin_facts(sheet)
        .into_iter()
        .flatten()
        .map(|fact| compact_row(fact.label, Some(fact.value), Vec::new()))
        .collect()
}

pub(super) fn coins(sheet: &PathbuilderSheet) -> Option<SheetGroupView> {
    value(&sheet.money)?;
    Some(typed_group(
        SheetGroupKind::Coins,
        "Coins",
        coin_rows(sheet),
    ))
}

pub(super) fn formula_entries(
    sheet: &PathbuilderSheet,
) -> impl Iterator<Item = (String, impl Iterator<Item = &String>)> {
    values(&sheet.formula).map(|formulas| {
        let label = value(&formulas.kind)
            .filter(|kind| !kind.is_empty())
            .map_or_else(
                || "Known formulas".into(),
                |kind| format!("Known formulas · {}", sentence_case(kind)),
            );
        (label, values(&formulas.known))
    })
}

pub(super) fn formulas(
    sheet: &PathbuilderSheet,
    links: &mut ItemLinks<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    let mut groups = Vec::new();
    for (label, entries) in formula_entries(sheet) {
        let mut known = Vec::new();
        for label in entries {
            let mut formula = row(label, Vec::new());
            links.link(&mut formula, ItemFamily::Any, label)?;
            known.push(formula);
        }
        groups.push(typed_group(SheetGroupKind::Formulas, label, known));
    }
    Ok(groups)
}

fn damage_type(value: &str) -> &str {
    match value {
        "B" => "Bludgeoning",
        "P" => "Piercing",
        "S" => "Slashing",
        "B, P or S" => "Bludgeoning, piercing, or slashing",
        label => label,
    }
}
