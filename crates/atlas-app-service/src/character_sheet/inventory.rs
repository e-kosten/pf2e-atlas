use super::*;
use crate::pathbuilder_sheet::ImportedEquipment;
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
    active_shields: Vec<Option<String>>,
}

impl<'a> ItemLinks<'a> {
    pub(super) fn new(retrieval: Option<&'a AtlasRetrievalService>) -> Self {
        Self {
            retrieval,
            matches: HashMap::new(),
            definitions: HashMap::new(),
            active_shields: Vec::new(),
        }
    }

    pub(super) fn active_shield(&self) -> Option<atlas_app_model::SheetShieldView> {
        let [Some(name)] = self.active_shields.as_slice() else {
            return None;
        };
        Some(atlas_app_model::SheetShieldView {
            name: name.clone(),
            current_hp: None,
            max_hp: None,
            hardness: None,
            broken_threshold: None,
            raised: None,
        })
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
        add_role_facts(
            &mut row.facts,
            [
                (
                    SheetFactRole::ItemDefinition,
                    "Base item Bulk",
                    facts.bulk.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base container capacity",
                    facts.capacity.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base shield Hardness",
                    facts.shield_hardness.clone(),
                ),
                (
                    SheetFactRole::ItemDefinition,
                    "Base shield maximum HP",
                    facts.shield_max_hp.clone(),
                ),
            ],
        );
        Ok(facts.shield)
    }
}

pub(super) fn equipment(
    sheet: &PathbuilderSheet,
    links: &mut ItemLinks<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    let mut weapons = Vec::new();
    for weapon in values(&sheet.weapons) {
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
        links.link(&mut item, ItemFamily::Weapon, base)?;
        weapons.push(item);
    }
    let mut armor = Vec::new();
    for worn in values(&sheet.armor) {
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
        let shield = links.link(&mut item, ItemFamily::Armor, base)?;
        if shield {
            item.kind = Some(SheetRowKind::Shield);
        }
        let shield_candidate = shield
            || value(&worn.proficiency)
                .is_some_and(|proficiency| proficiency.eq_ignore_ascii_case("shield"));
        if shield_candidate && value(&worn.worn) == Some(&true) {
            let particular = shield && value(&worn.quantity) == Some(&1);
            links
                .active_shields
                .push(particular.then(|| item.label.clone()));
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
            let mut facts = Vec::new();
            add_facts(
                &mut facts,
                [
                    ("Bag of holding", yes_no(&container.bag_of_holding)),
                    ("Backpack", yes_no(&container.backpack)),
                    ("Augmentations", yes_no(&container.augmentations)),
                ],
            );
            container_indices.insert(id.as_str(), groups.len());
            let display = if counts[label] > 1 {
                let ordinal = ordinals.entry(label).or_insert(0);
                *ordinal += 1;
                format!("{label} ({ordinal})")
            } else {
                label.to_owned()
            };
            let mut metadata = row("Container", facts);
            links.link(&mut metadata, ItemFamily::Any, label)?;
            metadata.kind = Some(SheetRowKind::ContainerMetadata);
            let mut container_group =
                typed_group(SheetGroupKind::Container, display, vec![metadata]);
            container_group.container_id = Some(id.clone());
            groups.push(container_group);
        }
    }
    for entry in values(&sheet.equipment) {
        let (label, quantity, container, state) = match entry {
            ImportedEquipment::InContainer(label, quantity, id, state) => {
                (label, quantity, Some(id.as_str()), state)
            }
            ImportedEquipment::Uncontained(label, quantity, state) => {
                (label, quantity, None, state)
            }
        };
        let mut facts = vec![role_fact(SheetFactRole::Quantity, "Quantity", quantity)];
        if !state.is_empty() {
            facts.push(role_fact(SheetFactRole::State, "State", state));
        }
        let index = if let Some(id) = container {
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
        links.link(&mut item, ItemFamily::Any, label)?;
        groups[index].rows.push(item);
    }

    Ok(groups)
}

pub(super) fn coins(sheet: &PathbuilderSheet) -> Option<SheetGroupView> {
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
    let mut coins = summary("Coins", facts);
    coins.kind = Some(SheetGroupKind::Coins);
    Some(coins)
}

pub(super) fn formulas(
    sheet: &PathbuilderSheet,
    links: &mut ItemLinks<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    let mut groups = Vec::new();
    for formulas in values(&sheet.formula) {
        let mut known = Vec::new();
        for label in values(&formulas.known) {
            let mut formula = row(label, Vec::new());
            links.link(&mut formula, ItemFamily::Any, label)?;
            known.push(formula);
        }
        let label = value(&formulas.kind)
            .filter(|kind| !kind.is_empty())
            .map_or_else(
                || "Known formulas".into(),
                |kind| format!("Known formulas · {}", sentence_case(kind)),
            );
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

pub(super) fn weapon_actions(sections: &mut [SheetSectionView]) -> SheetGroupView {
    let rows = sections
        .iter_mut()
        .find(|section| section.kind == SheetSectionKind::Inventory)
        .and_then(|section| {
            section
                .groups
                .iter_mut()
                .find(|group| group.kind == Some(SheetGroupKind::Weapons))
        })
        .into_iter()
        .flat_map(|group| &mut group.rows)
        .filter_map(|weapon| {
            let facts = weapon
                .facts
                .extract_if(.., |fact| fact.role == Some(SheetFactRole::Primary))
                .collect::<Vec<_>>();
            if facts.is_empty() {
                return None;
            }
            let mut strike = row(&weapon.label, facts);
            strike.action_cost = Some(crate::presentation::casting_cost("1"));
            strike.record_key.clone_from(&weapon.record_key);
            Some(strike)
        })
        .collect();
    group("Strikes", rows)
}
