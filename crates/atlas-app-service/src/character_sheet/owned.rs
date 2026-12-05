use super::*;
use atlas_foundry_model::generated::ItemSourcePF2e;
use atlas_record::source_record::{ItemSourceView, SourceNodeView};
use normalize::{ImportOccurrence, ImportPlacement, NormalizedImport};

pub(super) fn row_for_item(item: ItemSourceView<'_>, fallback: &str) -> SheetRowView {
    let label = SourceNodeView::Item(item)
        .name()
        .value()
        .map_or(fallback, String::as_str);
    let quantity = item.item_quantity().value();
    let facts = quantity
        .map(|value| role_fact(SheetFactRole::Quantity, "Quantity", value))
        .into_iter()
        .collect();
    row(label, facts)
}

/// Import-only facts decorate the normalized occurrences. The evidence may
/// describe an item, but only the model places that item in the current sheet.
pub(super) fn project_import(sections: &mut [SheetSectionView], model: &NormalizedImport) {
    let mut evidence = HashMap::new();
    for section in sections.iter_mut().filter(|section| {
        matches!(
            section.kind,
            SheetSectionKind::Inventory | SheetSectionKind::Progression
        )
    }) {
        for group in &mut section.groups {
            for row in group.rows.extract_if(.., |row| row.occurrence_id.is_some()) {
                if let Some(id) = &row.occurrence_id {
                    evidence.insert(id.clone(), row);
                }
            }
        }
    }

    let mut weapons = Vec::new();
    let mut armor = Vec::new();
    let mut containers = Vec::new();
    let mut gear = Vec::new();
    let mut advancement = BTreeMap::<i64, Vec<_>>::new();
    let mut specials = Vec::new();
    for entry in &model.occurrences {
        let mut source = || evidence.remove(&entry.id);
        match &entry.placement {
            ImportPlacement::Weapon => weapons.push(import_row(model, entry, source())),
            ImportPlacement::Armor => armor.push(import_row(model, entry, source())),
            ImportPlacement::Container(key) => {
                let mut metadata = import_row(model, entry, source());
                metadata.kind = Some(SheetRowKind::ContainerMetadata);
                metadata.label = "Container".into();
                containers.push((entry, key.as_str(), metadata));
            }
            ImportPlacement::Gear => gear.push((entry, import_row(model, entry, source()))),
            ImportPlacement::Feat(declared_level) => {
                let mut row = import_row(model, entry, source());
                let level = feat_taken_level(model, entry).unwrap_or(*declared_level);
                set_fact(
                    &mut row,
                    role_fact(SheetFactRole::AcquiredLevel, "Acquired at level", level),
                );
                advancement.entry(level).or_default().push(row);
            }
            ImportPlacement::Special => specials.push(import_row(model, entry, source())),
            ImportPlacement::Other => {}
        }
    }
    for section in sections {
        match section.kind {
            SheetSectionKind::Inventory => {
                let mut groups = vec![
                    typed_group(
                        SheetGroupKind::Weapons,
                        "Weapons",
                        std::mem::take(&mut weapons),
                    ),
                    typed_group(
                        SheetGroupKind::Armor,
                        "Armor & shields",
                        std::mem::take(&mut armor),
                    ),
                ];
                groups.extend(contained_items(
                    model,
                    std::mem::take(&mut containers),
                    std::mem::take(&mut gear),
                ));
                section.groups.retain(|group| {
                    matches!(
                        group.kind,
                        Some(SheetGroupKind::Coins | SheetGroupKind::Formulas)
                    )
                });
                groups.append(&mut section.groups);
                *section = super::section(SheetSectionKind::Inventory, groups);
            }
            SheetSectionKind::Progression => {
                let mut groups = std::mem::take(&mut advancement)
                    .into_iter()
                    .map(|(level, rows)| {
                        typed_group(SheetGroupKind::Advancement, format!("Level {level}"), rows)
                    })
                    .collect::<Vec<_>>();
                groups.push(typed_group(
                    SheetGroupKind::SpecialAbilities,
                    "Special abilities",
                    std::mem::take(&mut specials),
                ));
                section
                    .groups
                    .retain(|group| group.kind == Some(SheetGroupKind::AbilityBoosts));
                groups.append(&mut section.groups);
                *section = super::section(SheetSectionKind::Progression, groups);
            }
            _ => {}
        }
    }
}

fn contained_items(
    model: &NormalizedImport,
    containers: Vec<(&ImportOccurrence, &str, SheetRowView)>,
    gear: Vec<(&ImportOccurrence, SheetRowView)>,
) -> Vec<SheetGroupView> {
    let mut counts = HashMap::new();
    for (entry, _, _) in &containers {
        *counts.entry(imported_label(model, entry)).or_insert(0usize) += 1;
    }
    let mut ordinals = HashMap::new();
    let mut groups = vec![typed_group(SheetGroupKind::Gear, "Loose gear", Vec::new())];
    let mut positions = HashMap::new();
    for (entry, key, metadata) in containers {
        let name = imported_label(model, entry);
        let label = if counts[name] > 1 {
            let ordinal = ordinals.entry(name).or_insert(0usize);
            *ordinal += 1;
            format!("{name} ({ordinal})")
        } else {
            name.into()
        };
        let mut group = typed_group(SheetGroupKind::Container, label, vec![metadata]);
        group.container_id = Some(key.to_owned());
        positions.insert(entry.id.as_str(), groups.len());
        groups.push(group);
    }
    for (entry, row) in gear {
        let index = match &entry.parent {
            None => 0,
            Some(id) => *positions.entry(id).or_insert_with(|| {
                let key = id.strip_prefix("container-").unwrap_or(id);
                let mut group = typed_group(
                    SheetGroupKind::Container,
                    format!("Unresolved container ({key})"),
                    Vec::new(),
                );
                group.container_id = Some(key.to_owned());
                groups.push(group);
                groups.len() - 1
            }),
        };
        groups[index].rows.push(row);
    }
    groups
}

fn import_row(
    model: &NormalizedImport,
    entry: &ImportOccurrence,
    source: Option<SheetRowView>,
) -> SheetRowView {
    let mut row = imported_item(model, entry).map_or_else(
        || row(&entry.label, Vec::new()),
        |item| row_for_item(ItemSourceView::from(item), &entry.label),
    );
    let typed_facts = std::mem::take(&mut row.facts);
    if let Some(source) = source {
        row.facts = source.facts;
        row.kind = source.kind;
    }
    for fact in typed_facts {
        set_fact(&mut row, fact);
    }
    if let Some(choice) = &entry.choice {
        set_fact(&mut row, role_fact(SheetFactRole::Choice, "Choice", choice));
    }
    if matches!(
        imported_item(model, entry),
        Some(ItemSourcePF2e::ShieldSource(_))
    ) {
        row.kind = Some(SheetRowKind::Shield);
    }
    row.occurrence_id = Some(entry.id.clone());
    row.record_key.clone_from(&entry.record_key);
    row.ability_key.clone_from(&entry.ability_key);
    row
}

fn set_fact(row: &mut SheetRowView, fact: SheetFactView) {
    if let Some(existing) = row
        .facts
        .iter_mut()
        .find(|existing| existing.role == fact.role && existing.label == fact.label)
    {
        *existing = fact;
    } else {
        row.facts.push(fact);
    }
}

fn feat_taken_level(model: &NormalizedImport, entry: &ImportOccurrence) -> Option<i64> {
    let ItemSourcePF2e::FeatSource(feat) = imported_item(model, entry)? else {
        return None;
    };
    feat.system
        .as_value()?
        .level
        .as_value()?
        .taken
        .as_value()?
        .as_i64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::SourcePresence;
    use serde_json::json;

    #[test]
    fn typed_items_and_occurrences_own_sheet_membership_and_placement() {
        let export = read_sheet(
            &json!({
                "success": true,
                "build": {
                    "name": "Scout",
                    "level": 3,
                    "weapons": [{"name":"Dagger","qty":1}],
                    "equipment": [["Rope",1,"Not Invested"]],
                    "equipmentContainers": {"0": {"containerName":"Backpack","backpack":true}},
                    "feats": [["Fleet",null,"General Feat",3]]
                }
            })
            .to_string(),
        )
        .unwrap();
        let mut evidence = project_groups(&export, None, None, SheetLayout::Browser)
            .unwrap()
            .sections;
        let mut model = normalize::pathbuilder(&export, None, None).unwrap();
        let weapon_index = model
            .occurrences
            .iter()
            .find(|entry| entry.id == "weapon-0")
            .unwrap()
            .item_index
            .unwrap();
        let SourcePresence::Value(items) = &mut model.actor.items else {
            panic!("missing owned items");
        };
        let ItemSourcePF2e::WeaponSource(weapon) = &mut items[weapon_index] else {
            panic!("missing typed weapon");
        };
        let SourcePresence::Value(system) = &mut weapon.system else {
            panic!("missing weapon data");
        };
        system.quantity = SourcePresence::Value(9.into());
        model
            .occurrences
            .iter_mut()
            .find(|entry| entry.id == "gear-0")
            .unwrap()
            .parent = Some("container-0".into());
        model.occurrences.retain(|entry| entry.id != "feat-0");

        project_import(&mut evidence, &model);
        let groups = |kind| {
            &evidence
                .iter()
                .find(|section| section.kind == kind)
                .unwrap()
                .groups
        };
        let inventory = groups(SheetSectionKind::Inventory);
        let weapon = &inventory
            .iter()
            .find(|group| group.kind == Some(SheetGroupKind::Weapons))
            .unwrap()
            .rows[0];
        assert!(
            weapon
                .facts
                .iter()
                .any(|fact| fact.role == Some(SheetFactRole::Quantity) && fact.value == "9")
        );
        let backpack = inventory
            .iter()
            .find(|group| group.container_id.as_deref() == Some("0"))
            .unwrap();
        assert_eq!(backpack.rows[1].label, "Rope");
        assert!(groups(SheetSectionKind::Progression).is_empty());
    }
}
