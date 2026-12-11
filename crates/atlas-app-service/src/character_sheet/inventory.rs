use super::*;
use crate::pathbuilder_sheet::{
    ImportedArmor, ImportedContainer, ImportedEquipment, ImportedWeapon,
};
use atlas_app_model::SheetEquipmentSummaryView;
use atlas_domain::RecordKind;
use atlas_foundry_model::{
    FoundryDocumentSource, SourcePresence,
    generated::{EquippedData, EquippedDataCarryType, IdentificationStatus, ItemSourcePF2e},
};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct PhysicalFacts<'a> {
    pub(super) parent: Option<&'a str>,
    pub(super) carry: Option<EquippedDataCarryType>,
    pub(super) equipped: Option<&'a EquippedData>,
    pub(super) identified: Option<bool>,
    pub(super) identification_omitted: bool,
    pub(super) capacity: Option<&'a serde_json::Number>,
}

pub(super) fn physical(item: ItemSourceView<'_>) -> PhysicalFacts<'_> {
    macro_rules! physical {
        ($source:expr) => {
            $source
                .system
                .as_value()
                .map_or_else(PhysicalFacts::default, |system| PhysicalFacts {
                    parent: system.container_id.as_value().map(String::as_str),
                    carry: system
                        .equipped
                        .as_value()
                        .and_then(|equipped| equipped.carry_type.as_value())
                        .copied(),
                    equipped: system.equipped.as_value(),
                    identified: system
                        .identification
                        .as_value()
                        .and_then(|data| data.status.as_value())
                        .map(|status| *status == IdentificationStatus::Identified),
                    identification_omitted: match &system.identification {
                        SourcePresence::Missing => true,
                        SourcePresence::Value(data) => {
                            matches!(data.status, SourcePresence::Missing)
                        }
                        _ => false,
                    },
                    capacity: None,
                })
        };
    }
    use ItemSourceView as Item;
    match item {
        Item::AmmoSource(source) => physical!(source),
        Item::ArmorSource(source) => physical!(source),
        Item::BookSource(source) => physical!(source),
        Item::ConsumableSource(source) => physical!(source),
        Item::ContainerSource(source) => {
            let mut facts = physical!(source);
            facts.capacity = source
                .system
                .as_value()
                .and_then(|system| system.bulk.as_value()?.capacity.as_value());
            facts
        }
        Item::EquipmentSource(source) => physical!(source),
        Item::ShieldSource(source) => physical!(source),
        Item::WeaponSource(source) => physical!(source),
        Item::TreasureSource(source) => PhysicalFacts {
            parent: source
                .system
                .as_value()
                .and_then(|system| system.container_id.as_value())
                .map(String::as_str),
            ..PhysicalFacts::default()
        },
        _ => PhysicalFacts::default(),
    }
}

pub(super) enum DefinitionLabels {
    Sheet,
    Report,
}

pub(super) fn definition_facts(
    item: &ItemSourcePF2e,
    labels: DefinitionLabels,
) -> Vec<SheetFactView> {
    let (bulk_label, capacity_label, hardness_label, hp_label) = match labels {
        DefinitionLabels::Sheet => (
            "Bulk",
            "Capacity",
            "Reference hardness",
            "Reference maximum HP",
        ),
        DefinitionLabels::Report => (
            "Base item Bulk",
            "Base container capacity",
            "Base shield Hardness",
            "Base shield maximum HP",
        ),
    };
    let view = ItemSourceView::from(item);
    let shield = match item {
        ItemSourcePF2e::ShieldSource(shield) => shield.system.as_value(),
        _ => None,
    };
    let mut facts = Vec::new();
    if let Some(bulk) = view.physical_bulk().value() {
        let mut fact = bulk_fact(bulk_label, bulk);
        fact.role = Some(SheetFactRole::ItemDefinition);
        facts.push(fact);
    }
    add_role_facts(
        &mut facts,
        [
            (
                SheetFactRole::ItemDefinition,
                capacity_label,
                physical(view).capacity.map(ToString::to_string),
            ),
            (
                SheetFactRole::ItemDefinition,
                hardness_label,
                shield
                    .and_then(|system| system.hardness.as_value())
                    .map(ToString::to_string),
            ),
            (
                SheetFactRole::ItemDefinition,
                hp_label,
                shield
                    .and_then(|system| system.hp.as_value()?.max.as_value())
                    .map(ToString::to_string),
            ),
        ],
    );
    facts
}

pub(super) fn bulk_fact(label: &str, bulk: &serde_json::Number) -> SheetFactView {
    let mut fact = fact_value(label, bulk);
    if bulk.as_f64() == Some(0.1) {
        fact.display_value = Some("L".into());
    }
    fact
}

pub(super) fn summarize_equipment(row: &mut SheetRowView, material: EquipmentMaterial) {
    let take = |facts: &mut Vec<SheetFactView>, label: &str| {
        facts
            .iter()
            .position(|fact| fact.label == label)
            .map(|index| facts.remove(index).value)
    };
    let facts = &mut row.facts;
    let carried_worn = facts
        .iter()
        .any(|fact| fact.label == "Carry" && fact.value == "Worn");
    if let Some(index) = facts.iter().position(|fact| fact.label == "Worn") {
        if carried_worn && facts[index].value == "Yes" {
            facts.remove(index);
        } else {
            let worn = &mut facts[index];
            worn.role = Some(SheetFactRole::State);
            worn.display_value = Some(
                if worn.value == "Yes" {
                    "Worn"
                } else {
                    "Not worn"
                }
                .into(),
            );
        }
    }
    let base = take(facts, "Base weapon")
        .or_else(|| take(facts, "Base armor"))
        .filter(|base| !base.eq_ignore_ascii_case(&row.label));
    let potency = take(facts, "Potency").filter(|value| value != "+0");
    let fundamental = take(facts, "Striking").or_else(|| take(facts, "Resilient"));
    if material.kind.is_some() {
        take(facts, "Material");
    }
    if material.grade.is_some() {
        take(facts, "Grade");
    }
    let kind = material.kind.map(|kind| kind.replace('-', " "));
    let material = match (kind, material.grade) {
        (Some(kind), Some(grade)) => Some(format!("{grade}-grade {}", kind.to_lowercase())),
        (kind, grade) => kind.or(grade),
    };
    let identity = [potency, fundamental.map(|value| value.to_lowercase()), base]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let runes = take(facts, "Runes");
    let other_runes = take(facts, "Other runes");
    let properties = [runes, other_runes, material]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    if !identity.is_empty() || !properties.is_empty() {
        row.equipment_summary = Some(SheetEquipmentSummaryView {
            identity: (!identity.is_empty()).then_some(identity),
            properties: (!properties.is_empty()).then_some(properties),
        });
    }
}

#[derive(Default)]
pub(super) struct EquipmentMaterial {
    kind: Option<String>,
    grade: Option<String>,
}

impl EquipmentMaterial {
    fn from_source(
        kind: Option<&impl serde::Serialize>,
        grade: Option<&impl serde::Serialize>,
    ) -> Self {
        let label = |value: Option<String>| value.map(|value| sentence_case(&value));
        Self {
            kind: label(kind.and_then(crate::presentation::source_token)),
            grade: label(grade.and_then(crate::presentation::source_token)),
        }
    }
}

pub(super) fn typed_item_facts(
    item: ItemSourceView<'_>,
) -> (Vec<SheetFactView>, EquipmentMaterial) {
    let mut facts = Vec::new();
    let mut equipment_material = EquipmentMaterial::default();
    match item {
        ItemSourceView::WeaponSource(weapon) => {
            if let Some(system) = weapon.system.as_value() {
                if let Some(material) = system.material.as_value() {
                    equipment_material = EquipmentMaterial::from_source(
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
                    equipment_material = EquipmentMaterial::from_source(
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
    (facts, equipment_material)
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
pub(super) enum ItemAdmission {
    Report,
    Checked,
}

pub(super) type CheckedItems = HashMap<RecordKey, Option<Box<ItemSourcePF2e>>>;

pub(super) struct ItemResolver<'a> {
    retrieval: Option<&'a AtlasRetrievalService>,
    matches: HashMap<(ItemAdmission, String, Vec<&'static str>), Option<RecordKey>>,
    checked: CheckedItems,
}

impl<'a> ItemResolver<'a> {
    pub(super) fn new(retrieval: Option<&'a AtlasRetrievalService>) -> Self {
        Self {
            retrieval,
            matches: HashMap::new(),
            checked: HashMap::new(),
        }
    }

    pub(super) fn prefetch<'b>(
        &mut self,
        keys: impl Iterator<Item = &'b RecordKey>,
    ) -> AppServiceResult<()> {
        if let Some(retrieval) = self.retrieval {
            let keys: Vec<_> = keys
                .filter(|key| retrieval.is_pf2e_record(key))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for batch in keys.chunks(256) {
                for record in retrieval.read_source_records(batch)? {
                    let key = record.key().clone();
                    if let Some(item) = into_item(record) {
                        self.checked.insert(key, Some(item));
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn into_checked(self) -> CheckedItems {
        self.checked
    }

    pub(super) fn item(&self, key: &RecordKey) -> Option<&ItemSourcePF2e> {
        self.checked.get(key)?.as_deref()
    }

    pub(super) fn family(&self, key: &RecordKey) -> Option<&'static str> {
        Some(ItemSourceView::from(self.item(key)?).family())
    }

    pub(super) fn find(
        &mut self,
        label: &str,
        families: &[&'static str],
        admission: ItemAdmission,
    ) -> AppServiceResult<Option<RecordKey>> {
        let Some(retrieval) = self.retrieval else {
            return Ok(None);
        };
        let report = admission == ItemAdmission::Report;
        if report && label.trim().is_empty() {
            return Ok(None);
        }
        let lookup = (admission, normalize_record_name(label), families.to_vec());
        if let Some(result) = self.matches.get(&lookup) {
            return Ok(result.clone());
        }
        let requires_equipment = report || families.is_empty();
        let candidate = unique_pf2e_record(retrieval, label, |summary| {
            (!requires_equipment || summary.record_kind.as_value() == Some(&RecordKind::Equipment))
                && (families.is_empty()
                    || summary
                        .source_type
                        .as_value()
                        .is_some_and(|family| families.contains(&family.as_str())))
        })?;
        let target = if let Some(candidate) = candidate {
            if !self.checked.contains_key(&candidate) {
                let item = retrieval
                    .read_source_records(std::slice::from_ref(&candidate))?
                    .into_iter()
                    .next()
                    .and_then(into_item);
                self.checked.insert(candidate.clone(), item);
            }
            (report
                || self
                    .family(&candidate)
                    .is_some_and(|family| families.is_empty() || families.contains(&family)))
            .then_some(candidate)
        } else {
            None
        };
        self.matches.insert(lookup, target.clone());
        Ok(target)
    }

    fn link_for_report(
        &mut self,
        row: &mut SheetRowView,
        label: &str,
        families: &[&'static str],
    ) -> AppServiceResult<bool> {
        row.record_key = self.find(label, families, ItemAdmission::Report)?;
        let Some(item) = row.record_key.as_ref().and_then(|key| self.item(key)) else {
            return Ok(false);
        };
        row.facts
            .extend(definition_facts(item, DefinitionLabels::Report));
        Ok(matches!(item, ItemSourcePF2e::ShieldSource(_)))
    }
}

fn into_item(record: SourceBackedRecord) -> Option<Box<ItemSourcePF2e>> {
    match record.into_source() {
        FoundryDocumentSource::Item(item) => Some(item),
        _ => None,
    }
}

pub(super) fn sheet_weapon_facts(weapon: &ImportedWeapon) -> Vec<SheetFactView> {
    let mut facts = weapon_quantity(weapon);
    add_weapon_metadata(&mut facts, weapon, literal_material);
    facts
}

fn weapon_quantity(weapon: &ImportedWeapon) -> Vec<SheetFactView> {
    shown(&weapon.quantity)
        .map(|quantity| role_fact(SheetFactRole::Quantity, "Quantity", quantity))
        .into_iter()
        .collect()
}

fn report_weapon_facts(weapon: &ImportedWeapon) -> Vec<SheetFactView> {
    let mut facts = weapon_quantity(weapon);
    add_role_facts(
        &mut facts,
        [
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
    add_weapon_metadata(&mut facts, weapon, title_case);
    facts
}

fn literal_material(field: &ImportedField<String>) -> Option<String> {
    value(field).filter(|text| !text.trim().is_empty()).cloned()
}

fn add_weapon_metadata(
    facts: &mut Vec<SheetFactView>,
    weapon: &ImportedWeapon,
    material_label: fn(&ImportedField<String>) -> Option<String>,
) {
    add_facts(
        facts,
        [
            ("Base weapon", shown(&weapon.name)),
            ("Proficiency", title_case(&weapon.proficiency)),
            ("Potency", signed(&weapon.potency)),
            ("Striking", title_case(&weapon.striking)),
            ("Material", material_label(&weapon.material)),
            ("Grade", material_label(&weapon.grade)),
            ("Runes", text_list(&weapon.runes)),
            ("Increased dice", yes_no(&weapon.increased_dice)),
            ("Inventor weapon", yes_no(&weapon.is_inventor)),
        ],
    );
}

pub(super) fn sheet_armor_facts(worn: &ImportedArmor) -> Vec<SheetFactView> {
    armor_facts(worn, literal_material)
}

fn armor_facts(
    worn: &ImportedArmor,
    material_label: fn(&ImportedField<String>) -> Option<String>,
) -> Vec<SheetFactView> {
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
            ("Material", material_label(&worn.material)),
            ("Grade", material_label(&worn.grade)),
            ("Runes", text_list(&worn.runes)),
        ],
    );
    facts
}

pub(super) fn sheet_container_facts(
    container: &ImportedContainer,
    label: &str,
) -> Vec<SheetFactView> {
    let name = normalize_record_name(label);
    let stem = name
        .split_once(" (")
        .map_or(name.as_str(), |(stem, _)| stem);
    let extradimensional = value(&container.bag_of_holding) == Some(&true);
    let names_storage = matches!(stem, "spacious pouch" | "bag of holding");
    [
        (
            extradimensional && !names_storage,
            "Extradimensional storage",
        ),
        (
            value(&container.backpack) == Some(&true)
                && !extradimensional
                && !names_storage
                && !name.split_whitespace().any(|word| word == "backpack"),
            "Backpack",
        ),
        (
            value(&container.augmentations) == Some(&true) && name != "augmentations",
            "Augmentations",
        ),
    ]
    .into_iter()
    .filter(|(show, _)| *show)
    .map(|(_, description)| role_fact(SheetFactRole::Category, "Container type", description))
    .collect()
}

fn container_facts(container: &ImportedContainer) -> Vec<SheetFactView> {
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

pub(super) fn equipment_report_name<'a>(
    base: &'a ImportedField<String>,
    display: &'a ImportedField<String>,
    fallback: &'a str,
) -> &'a str {
    name(display, name(base, fallback))
}

pub(super) fn imported_gear(entry: &ImportedEquipment) -> (&str, i64, Option<&str>, &str) {
    let (label, quantity, container, state) = entry.parts();
    (label, quantity, container, state.unwrap_or_default())
}

pub(super) fn container_name(container: &ImportedContainer) -> &str {
    name(&container.container_name, "Unnamed container")
}

pub(super) fn equipment(
    sheet: &PathbuilderSheet,
    links: &mut ItemResolver<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    let mut weapons = Vec::new();
    for (index, weapon) in crate::pathbuilder_sheet::indexed_values(&sheet.weapons) {
        let facts = report_weapon_facts(weapon);
        let base = name(&weapon.name, "");
        let mut item = row(
            equipment_report_name(&weapon.name, &weapon.display, "Unnamed weapon"),
            facts,
        );
        item.occurrence_id = Some(format!("weapon-{index}"));
        links.link_for_report(&mut item, base, &["weapon"])?;
        weapons.push(item);
    }
    let mut armor = Vec::new();
    for (index, worn) in crate::pathbuilder_sheet::indexed_values(&sheet.armor) {
        let facts = armor_facts(worn, title_case);
        let base = name(&worn.name, "");
        let mut item = row(
            equipment_report_name(&worn.name, &worn.display, "Unnamed armor"),
            facts,
        );
        item.occurrence_id = Some(format!("armor-{index}"));
        let shield = links.link_for_report(&mut item, base, &["armor", "shield"])?;
        if shield {
            item.kind = Some(SheetRowKind::Shield);
        }
        armor.push(item);
    }

    let mut containers = Vec::new();
    for (id, container) in value(&sheet.equipment_containers).into_iter().flatten() {
        if let Some(container) = value(container) {
            let label = container_name(container);
            let mut metadata = row(label, container_facts(container));
            metadata.occurrence_id = Some(format!("container-{id}"));
            links.link_for_report(&mut metadata, label, &[])?;
            containers.push((id.clone(), id.clone(), metadata));
        }
    }
    let mut gear = Vec::new();
    for (index, entry) in crate::pathbuilder_sheet::indexed_values(&sheet.equipment) {
        let (label, quantity, container, state) = imported_gear(entry);
        let mut item = row(label, gear_facts(quantity, state));
        item.occurrence_id = Some(format!("gear-{index}"));
        links.link_for_report(&mut item, label, &[])?;
        gear.push((container.map(str::to_owned), item));
    }

    let mut groups = vec![
        typed_group(SheetGroupKind::Weapons, "Weapons", weapons),
        typed_group(SheetGroupKind::Armor, "Armor & shields", armor),
    ];
    groups.extend(container_groups(containers, gear, ContainerLayout::Report));
    Ok(groups)
}

pub(super) enum ContainerLayout {
    Report,
    Sheet,
}

pub(super) fn container_display_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let names: Vec<_> = names.into_iter().collect();
    let mut counts = HashMap::new();
    for name in &names {
        *counts.entry(*name).or_insert(0usize) += 1;
    }
    let mut ordinals = HashMap::new();
    names
        .into_iter()
        .map(|name| {
            if counts[name] > 1 {
                let ordinal = ordinals.entry(name).or_insert(0usize);
                *ordinal += 1;
                format!("{name} ({ordinal})")
            } else {
                name.to_owned()
            }
        })
        .collect()
}

pub(super) fn container_groups(
    containers: Vec<(String, String, SheetRowView)>,
    mut gear: Vec<(Option<String>, SheetRowView)>,
    layout: ContainerLayout,
) -> Vec<SheetGroupView> {
    let labels = container_display_names(
        containers
            .iter()
            .map(|(_, _, metadata)| metadata.label.as_str()),
    );
    let mut indices = HashMap::new();
    let sheet = matches!(layout, ContainerLayout::Sheet);
    let loose_label = if sheet { "Gear" } else { "Loose gear" };
    let mut groups = vec![typed_group(SheetGroupKind::Gear, loose_label, Vec::new())];
    for ((parent, id, mut metadata), label) in containers.into_iter().zip(labels) {
        metadata.label = "Container".into();
        metadata.kind = Some(SheetRowKind::ContainerMetadata);
        indices.entry(parent).or_insert(groups.len());
        let mut group = typed_group(SheetGroupKind::Container, label, vec![metadata]);
        group.container_id = Some(id);
        groups.push(group);
    }

    // The sheet sorts unresolved containers by parent ID. The source report
    // lists them in first-use order. The sort preserves item order within each.
    if sheet {
        gear.sort_by(|(left, _), (right, _)| left.cmp(right));
    }
    for (parent, row) in gear {
        let index = parent.map_or(0, |parent| {
            *indices.entry(parent).or_insert_with_key(|parent| {
                let id = if sheet {
                    parent.strip_prefix("container-").unwrap_or(parent)
                } else {
                    parent
                };
                let mut group = typed_group(
                    SheetGroupKind::Container,
                    format!("Unresolved container ({id})"),
                    Vec::new(),
                );
                group.container_id = Some(id.to_owned());
                groups.push(group);
                groups.len() - 1
            })
        });
        groups[index].rows.push(row);
    }
    groups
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
) -> impl Iterator<Item = (Option<&str>, impl Iterator<Item = &String>)> {
    values(&sheet.formula).map(|formulas| {
        let category = value(&formulas.kind)
            .map(String::as_str)
            .filter(|kind| !kind.is_empty());
        (category, values(&formulas.known))
    })
}

pub(super) fn formula_label(kind: Option<&str>) -> String {
    kind.map_or_else(
        || "Known formulas".to_owned(),
        |kind| format!("Known formulas · {}", sentence_case(kind)),
    )
}

pub(super) fn sheet_formulas(
    sheet: &PathbuilderSheet,
    links: &mut ItemResolver<'_>,
) -> AppServiceResult<Vec<(String, Vec<SheetRowView>)>> {
    formula_groups(sheet, |label| {
        let mut recipe = row(label, Vec::new());
        recipe.record_key = links.find(label, &[], ItemAdmission::Checked)?;
        Ok(recipe)
    })
}

pub(super) fn report_formulas(
    sheet: &PathbuilderSheet,
    links: &mut ItemResolver<'_>,
) -> AppServiceResult<Vec<(String, Vec<SheetRowView>)>> {
    formula_groups(sheet, |label| {
        let mut recipe = row(label, Vec::new());
        links.link_for_report(&mut recipe, label, &[])?;
        Ok(recipe)
    })
}

fn formula_groups(
    sheet: &PathbuilderSheet,
    mut recipe: impl FnMut(&str) -> AppServiceResult<SheetRowView>,
) -> AppServiceResult<Vec<(String, Vec<SheetRowView>)>> {
    formula_entries(sheet)
        .map(|(title, labels)| {
            let rows = labels
                .map(|label| recipe(label))
                .collect::<AppServiceResult<_>>()?;
            Ok((formula_label(title), rows))
        })
        .collect()
}

pub(super) fn damage_type(value: &str) -> &str {
    match value {
        "B" => "Bludgeoning",
        "P" => "Piercing",
        "S" => "Slashing",
        "B, P or S" => "Bludgeoning, piercing, or slashing",
        label => label,
    }
}
