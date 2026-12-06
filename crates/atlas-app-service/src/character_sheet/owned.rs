use super::*;
use atlas_app_model::{
    RecordNavigationView, ReferenceDestinationView, ReferenceHelpView, SheetShieldView,
};
use atlas_foundry_model::generated::EquippedDataCarryType;
use atlas_record::source_record::{ItemSourceView, SourceNodeView};

#[derive(Default)]
pub(super) struct Occurrence<'a> {
    pub(super) item: Option<ItemSourceView<'a>>,
    pub(super) id: String,
    pub(super) label: String,
    pub(super) navigation: Option<RecordNavigationView>,
    pub(super) record_key: Option<RecordKey>,
    pub(super) ability_key: Option<String>,
    pub(super) parent: Option<String>,
    pub(super) placement: Placement,
    pub(super) facts: Vec<SheetFactView>,
    pub(super) rendered_as_activity: bool,
    pub(super) active_shield: Option<bool>,
}

#[derive(Default)]
pub(super) enum Placement {
    #[default]
    Typed,
    StructuralChild,
    Weapon,
    Armor,
    Container,
    Gear,
    Feat(i64),
    Special,
}

#[derive(Default)]
pub(super) struct Rows {
    pub(super) profile: Vec<SheetRowView>,
    pub(super) lore: Vec<(SheetRowView, Option<i64>)>,
    pub(super) strikes: Vec<SheetRowView>,
    feats: Vec<SheetRowView>,
    advancement: BTreeMap<i64, Vec<SheetRowView>>,
    specials: Vec<SheetRowView>,
    effects: Vec<SheetRowView>,
    other: Vec<SheetRowView>,
    weapons: Vec<SheetRowView>,
    armor: Vec<SheetRowView>,
    ammunition: Vec<SheetRowView>,
    nested: Vec<SheetRowView>,
    gear: Vec<(Option<String>, SheetRowView)>,
    containers: Vec<(String, String, SheetRowView)>,
}

pub(super) fn assemble(items: Vec<Occurrence<'_>>, fingerprint: Option<&str>) -> Rows {
    use ItemSourceView as Item;
    let mut output = Rows::default();
    for entry in items {
        let item = entry.item;
        let mut display = entry.to_row();
        let label = display.label.clone();
        if matches!(entry.placement, Placement::Typed)
            && let Some(role) = item.and_then(identity_label)
        {
            display.label = role.into();
            display.summary_value = Some(label);
            display.summary_help = display
                .navigation
                .take()
                .or_else(|| {
                    Some(crate::definitions::record_navigation(
                        display.record_key.clone()?,
                        Vec::new(),
                        fingerprint?,
                    ))
                })
                .map(|navigation| ReferenceHelpView {
                    definition_key: None,
                    destination: ReferenceDestinationView::Record {
                        navigation: navigation.into(),
                    },
                });
            display.record_key = None;
            output.profile.push(display);
            continue;
        }
        if let Some(Item::LoreSource(lore)) = item {
            // The character's prepared Lore statistic is shown inline.
            display.navigation = None;
            display.record_key = None;
            display.ability_key = None;
            let rank = lore
                .system
                .as_value()
                .and_then(|system| system.proficient.as_value()?.value.as_value()?.as_i64());
            output.lore.push((display, rank));
            continue;
        }
        if matches!(entry.placement, Placement::StructuralChild) {
            output.nested.push(display);
            continue;
        }
        if matches!(
            item,
            Some(Item::SpellSource(_) | Item::SpellcastingEntrySource(_))
        ) {
            if !entry.rendered_as_activity {
                output.other.push(display);
            }
            continue;
        }
        if entry.rendered_as_activity {
            continue;
        }
        if matches!(entry.placement, Placement::Special) {
            output.specials.push(display);
            continue;
        }
        let acquisition = match item {
            Some(Item::FeatSource(feat)) => feat
                .system
                .as_value()
                .and_then(|system| system.level.as_value()?.taken.as_value()?.as_i64()),
            _ => None,
        };
        if let Some(level) = acquisition {
            set_fact(
                &mut display,
                role_fact(SheetFactRole::AcquiredLevel, "Acquired at level", level),
            );
        }
        if let Placement::Feat(level) = entry.placement {
            output
                .advancement
                .entry(acquisition.unwrap_or(level))
                .or_default()
                .push(display);
            continue;
        }
        let physical = item.map(pregen::physical).unwrap_or_default();
        let parent = entry.parent;
        if matches!(entry.placement, Placement::Gear) {
            output.gear.push((parent, display));
            continue;
        }
        match (item, entry.placement) {
            (Some(Item::FeatSource(_)), _) => output.feats.push(display),
            (
                Some(Item::ConditionSource(_) | Item::EffectSource(_) | Item::AfflictionSource(_)),
                _,
            ) => {
                if let Some(value) = item.and_then(Item::authored_condition_value) {
                    display.facts.push(fact_value("Value", value));
                }
                output.effects.push(display);
            }
            (Some(Item::ContainerSource(_)), _) | (_, Placement::Container) => {
                if let Some(parent) = parent {
                    display.facts.push(fact_value("Parent container", parent));
                }
                display.kind = Some(SheetRowKind::ContainerMetadata);
                let id = entry
                    .id
                    .strip_prefix("container-")
                    .unwrap_or(&entry.id)
                    .to_owned();
                output.containers.push((entry.id, id, display));
            }
            _ if parent.is_some() => output.gear.push((parent, display)),
            (Some(Item::WeaponSource(_)), _) | (_, Placement::Weapon) => {
                let mut strike_facts: Vec<_> = display
                    .facts
                    .extract_if(.., |fact| fact.role == Some(SheetFactRole::Primary))
                    .collect();
                if strike_facts.is_empty()
                    && matches!(
                        physical.carry,
                        Some(EquippedDataCarryType::Held | EquippedDataCarryType::Worn)
                    )
                    && let Some(item) = item
                    && let (Some(dice), Some(faces)) = (
                        item.weapon_damage_dice().value(),
                        item.weapon_damage_die_faces().value(),
                    )
                    && dice.as_u64().is_some_and(|dice| dice > 0)
                {
                    let kind = item
                        .weapon_damage_type()
                        .value()
                        .and_then(crate::presentation::source_token)
                        .unwrap_or_default();
                    strike_facts.push(fact_value(
                        "Base damage",
                        format!("{dice}d{faces} {kind}").trim(),
                    ));
                }
                if !strike_facts.is_empty() {
                    let mut strike = row(&display.label, strike_facts);
                    strike.navigation.clone_from(&display.navigation);
                    strike.record_key.clone_from(&display.record_key);
                    strike.action_cost = Some(crate::presentation::casting_cost("1"));
                    output.strikes.push(strike);
                }
                output.weapons.push(display);
            }
            (Some(Item::ArmorSource(_) | Item::ShieldSource(_)), _) | (_, Placement::Armor) => {
                output.armor.push(display)
            }
            (Some(Item::AmmoSource(_)), _) => output.ammunition.push(display),
            (
                Some(
                    Item::BookSource(_)
                    | Item::EquipmentSource(_)
                    | Item::ConsumableSource(_)
                    | Item::KitSource(_)
                    | Item::TreasureSource(_),
                ),
                _,
            ) => {
                output.gear.push((None, display));
            }
            _ => output.other.push(display),
        }
    }
    output
}

impl Occurrence<'_> {
    fn to_row(&self) -> SheetRowView {
        let mut display = row(&self.label, self.facts.clone());
        display.occurrence_id = Some(self.id.clone());
        display.navigation.clone_from(&self.navigation);
        display.record_key.clone_from(&self.record_key);
        display.ability_key.clone_from(&self.ability_key);
        if let Some(item) = self.item {
            for fact in inventory::typed_item_facts(item) {
                set_fact(&mut display, fact);
            }
            if let Some(name) = SourceNodeView::Item(item).name().value() {
                display.label.clone_from(name);
            }
            if let Some(quantity) = item.item_quantity().value() {
                set_fact(
                    &mut display,
                    role_fact(SheetFactRole::Quantity, "Quantity", quantity),
                );
            }
            if let Some(bulk) = item.physical_bulk().value() {
                set_fact(&mut display, fact_value("Bulk", bulk));
            }
            let physical = pregen::physical(item);
            if let Some(capacity) = physical.capacity {
                set_fact(&mut display, fact_value("Capacity", capacity));
            }
            if let Some(carry) = physical.carry {
                let label = match carry {
                    EquippedDataCarryType::Held => "Held",
                    EquippedDataCarryType::Worn => "Worn",
                    EquippedDataCarryType::Stowed => "Stowed",
                    EquippedDataCarryType::Dropped => "Dropped",
                    EquippedDataCarryType::Attached => "Attached",
                    EquippedDataCarryType::Implanted => "Implanted",
                    EquippedDataCarryType::Installed => "Installed",
                };
                set_fact(
                    &mut display,
                    role_fact(SheetFactRole::State, "Carry", label),
                );
            }
            if matches!(item, ItemSourceView::ShieldSource(_)) {
                display.kind = Some(SheetRowKind::Shield);
            }
        }
        display
    }
}

fn identity_label(item: ItemSourceView<'_>) -> Option<&'static str> {
    use ItemSourceView as Item;
    match item {
        Item::AncestrySource(_) => Some("Ancestry"),
        Item::HeritageSource(_) => Some("Heritage"),
        Item::ClassSource(_) => Some("Class"),
        Item::BackgroundSource(_) => Some("Background"),
        Item::DeitySource(_) => Some("Deity"),
        _ => None,
    }
}

impl Rows {
    pub(super) fn inventory(&mut self) -> Vec<SheetGroupView> {
        let mut groups = vec![
            typed_group(
                SheetGroupKind::Weapons,
                "Weapons",
                std::mem::take(&mut self.weapons),
            ),
            typed_group(
                SheetGroupKind::Armor,
                "Armor & shields",
                std::mem::take(&mut self.armor),
            ),
            typed_group(
                SheetGroupKind::Gear,
                "Ammunition",
                std::mem::take(&mut self.ammunition),
            ),
        ];
        let containers = std::mem::take(&mut self.containers);
        let mut counts = HashMap::new();
        for (_, _, metadata) in &containers {
            *counts.entry(metadata.label.clone()).or_insert(0usize) += 1;
        }
        let mut ordinals = HashMap::new();
        let mut by_parent = HashMap::<_, Vec<_>>::new();
        let mut loose = Vec::new();
        let known: std::collections::HashSet<_> =
            containers.iter().map(|(key, _, _)| key.as_str()).collect();
        let mut unresolved = BTreeMap::<_, Vec<_>>::new();
        for (parent, row) in std::mem::take(&mut self.gear) {
            match parent {
                Some(parent) if known.contains(parent.as_str()) => {
                    by_parent.entry(parent).or_default().push(row)
                }
                Some(parent) => unresolved.entry(parent).or_default().push(row),
                None => loose.push(row),
            }
        }
        groups.push(typed_group(SheetGroupKind::Gear, "Gear", loose));
        for (parent, id, mut metadata) in containers {
            let name = std::mem::replace(&mut metadata.label, "Container".into());
            let label = if counts[&name] > 1 {
                let ordinal = ordinals.entry(name.clone()).or_insert(0usize);
                *ordinal += 1;
                format!("{name} ({ordinal})")
            } else {
                name
            };
            let mut rows = vec![metadata];
            rows.extend(by_parent.remove(&parent).into_iter().flatten());
            let mut group = typed_group(SheetGroupKind::Container, label, rows);
            group.container_id = Some(id);
            groups.push(group);
        }
        for (parent, rows) in unresolved {
            let id = parent.strip_prefix("container-").unwrap_or(&parent);
            let mut group = typed_group(
                SheetGroupKind::Container,
                format!("Unresolved container ({id})"),
                rows,
            );
            group.container_id = Some(id.to_owned());
            groups.push(group);
        }
        groups.push(typed_group(
            SheetGroupKind::Gear,
            "Contained items",
            std::mem::take(&mut self.nested),
        ));
        groups
    }

    pub(super) fn actions(&mut self, definitions: Vec<SheetRowView>) -> Vec<SheetRowView> {
        let by_ability: HashMap<_, _> = definitions
            .iter()
            .enumerate()
            .filter_map(|(index, row)| Some((row.ability_key.as_deref()?, index)))
            .collect();
        let mut used = std::collections::HashSet::new();
        let mut actions = Vec::new();
        self.specials.retain(|entry| {
            let Some(&index) = entry
                .ability_key
                .as_deref()
                .and_then(|key| by_ability.get(key))
            else {
                return true;
            };
            let mut action = definitions[index].clone();
            action.label.clone_from(&entry.label);
            action.occurrence_id.clone_from(&entry.occurrence_id);
            used.insert(index);
            actions.push(action);
            false
        });
        actions.extend(
            definitions
                .into_iter()
                .enumerate()
                .filter_map(|(index, row)| (!used.contains(&index)).then_some(row)),
        );
        actions
    }

    pub(super) fn progression(&mut self) -> Vec<SheetGroupView> {
        let mut groups: Vec<_> = std::mem::take(&mut self.advancement)
            .into_iter()
            .map(|(level, rows)| {
                typed_group(SheetGroupKind::Advancement, format!("Level {level}"), rows)
            })
            .collect();
        groups.extend([
            group("Feats & features", std::mem::take(&mut self.feats)),
            typed_group(
                SheetGroupKind::SpecialAbilities,
                "Special abilities",
                std::mem::take(&mut self.specials),
            ),
            group("Effects & conditions", std::mem::take(&mut self.effects)),
            group("Other entries", std::mem::take(&mut self.other)),
        ]);
        groups
    }
}

pub(super) fn active_shield(items: &[Occurrence<'_>]) -> Option<SheetShieldView> {
    let mut held = items
        .iter()
        .filter(|entry| !matches!(entry.placement, Placement::StructuralChild))
        .filter_map(|entry| {
            let ItemSourceView::ShieldSource(shield) = entry.item? else {
                return None;
            };
            let system = shield.system.as_value()?;
            let equipped = system.equipped.as_value();
            let checked_held = equipped.is_some_and(|equipped| {
                equipped.carry_type.as_value() == Some(&EquippedDataCarryType::Held)
                    && equipped
                        .hands_held
                        .as_value()
                        .and_then(serde_json::Number::as_i64)
                        .is_some_and(|hands| hands > 0)
                    && matches!(
                        system.container_id,
                        atlas_foundry_model::SourcePresence::Missing
                            | atlas_foundry_model::SourcePresence::Null
                    )
            });
            let confirmed = entry.active_shield.or(checked_held.then_some(true))?;
            Some((entry, system, confirmed))
        });
    let (entry, system, confirmed) = held.next()?;
    if held.next().is_some() || !confirmed {
        return None;
    }
    let hp = system.hp.as_value();
    let max_hp = hp
        .and_then(|hp| hp.max.as_value()?.as_i64())
        .filter(|max| *max > 0);
    Some(SheetShieldView {
        name: entry.label.clone(),
        current_hp: hp.and_then(|hp| hp.value.as_value()?.as_i64()),
        max_hp,
        hardness: system
            .hardness
            .as_value()
            .and_then(serde_json::Number::as_i64),
        broken_threshold: max_hp.map(|hp| hp.div_euclid(2)),
        raised: None,
    })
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
