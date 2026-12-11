use super::*;
use atlas_app_model::{
    RecordNavigationView, ReferenceDestinationView, ReferenceHelpView, SheetShieldView,
};
use atlas_foundry_model::generated::EquippedDataCarryType;
use atlas_record::source_record::{ItemSourceView, SourceNodeView, foundry_slug};

#[derive(Default)]
pub(super) struct Occurrence<'a> {
    pub(super) item: Option<ItemSourceView<'a>>,
    pub(super) definition: Option<ItemSourceView<'a>>,
    pub(super) imported_worn: Option<bool>,
    pub(super) id: String,
    pub(super) label: String,
    pub(super) navigation: Option<RecordNavigationView>,
    pub(super) record_key: Option<RecordKey>,
    pub(super) ability_key: Option<String>,
    pub(super) parent: Option<String>,
    pub(super) placement: Placement,
    pub(super) facts: Vec<SheetFactView>,
    pub(super) strike: Option<atlas_app_model::SheetStrikeView>,
    pub(super) rendered_as_activity: bool,
    pub(super) active_shield: Option<bool>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Placement {
    #[default]
    Typed,
    StructuralChild,
    Weapon,
    Armor,
    Container,
    Gear,
    Feat(Option<i64>),
    Special,
}

pub(super) struct Lore {
    pub(super) display: SheetRowView,
    pub(super) rank: Option<i64>,
    pub(super) slug: String,
}

#[derive(Default)]
pub(super) struct Rows {
    pub(super) profile: Vec<SheetRowView>,
    pub(super) lore: Vec<Lore>,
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
        let physical = item.map(inventory::physical).unwrap_or_default();
        let mut display = entry.to_row(&physical);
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
            let mut slug = foundry_slug(
                lore.system
                    .as_value()
                    .and_then(|system| system.slug.as_value())
                    .unwrap_or(&display.label),
            );
            if !slug.split('-').any(|part| part == "lore") {
                slug.push_str("-lore");
            }
            output.lore.push(Lore {
                display,
                rank,
                slug,
            });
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
            if let Some(level) = acquisition.or(level) {
                output.advancement.entry(level).or_default().push(display);
            } else {
                output.feats.push(display);
            }
            continue;
        }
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
                let id = entry
                    .id
                    .strip_prefix("container-")
                    .unwrap_or(&entry.id)
                    .to_owned();
                output.containers.push((entry.id, id, display));
            }
            _ if parent.is_some() => output.gear.push((parent, display)),
            (Some(Item::WeaponSource(_)), _) | (_, Placement::Weapon) => {
                let presentation = entry.strike.or_else(|| {
                    if matches!(
                        physical.carry,
                        Some(EquippedDataCarryType::Held | EquippedDataCarryType::Worn)
                    ) {
                        super::strikes::base(item?)
                    } else {
                        None
                    }
                });
                if let Some(presentation) = presentation {
                    let mut strike = row(&display.label, Vec::new());
                    strike.strike = Some(presentation);
                    strike.navigation.clone_from(&display.navigation);
                    strike.record_key.clone_from(&display.record_key);
                    strike.action_cost = Some(crate::presentation::casting_cost("1"));
                    output.strikes.push(strike);
                }
                output.weapons.push(display);
            }
            (Some(Item::ArmorSource(_) | Item::ShieldSource(_)), _) | (_, Placement::Armor) => {
                output.armor.push(display);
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
    fn to_row(&self, physical: &inventory::PhysicalFacts<'_>) -> SheetRowView {
        let mut display = row(&self.label, self.facts.clone());
        display.occurrence_id = Some(self.id.clone());
        display.navigation.clone_from(&self.navigation);
        display.record_key.clone_from(&self.record_key);
        display.ability_key.clone_from(&self.ability_key);
        let mut material = inventory::EquipmentMaterial::default();
        if let Some(item) = self.item {
            let (mut typed, typed_material) = inventory::typed_item_facts(item);
            material = typed_material;
            if let Some(name) = SourceNodeView::Item(item).name().value() {
                display.label.clone_from(name);
            }
            if let Some(quantity) = item.item_quantity().value() {
                typed.push(role_fact(SheetFactRole::Quantity, "Quantity", quantity));
            }
            if let Some(bulk) = item.physical_bulk().value() {
                typed.push(inventory::bulk_fact("Bulk", bulk));
            }
            if let Some(capacity) = physical.capacity {
                typed.push(fact_value("Capacity", capacity));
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
                typed.push(role_fact(SheetFactRole::State, "Carry", label));
            }
            display.facts.retain(|source| {
                !typed.iter().any(|fact| {
                    source.label == fact.label
                        && (source.role == fact.role
                            || source.role == Some(SheetFactRole::ItemDefinition))
                })
            });
            display.facts.extend(typed);
            if matches!(item, ItemSourceView::ShieldSource(_)) {
                display.kind = Some(SheetRowKind::Shield);
            }
        }
        if matches!(self.placement, Placement::Weapon | Placement::Armor)
            || matches!(
                self.item,
                Some(
                    ItemSourceView::WeaponSource(_)
                        | ItemSourceView::ArmorSource(_)
                        | ItemSourceView::ShieldSource(_)
                )
            )
        {
            inventory::summarize_equipment(&mut display, material);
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
        groups.extend(inventory::container_groups(
            std::mem::take(&mut self.containers),
            std::mem::take(&mut self.gear),
            inventory::ContainerLayout::Sheet,
        ));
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

    pub(super) fn place_features(
        &mut self,
        mut placements: HashMap<String, progression::imported_features::ImportedFeature>,
        actions: &mut Vec<SheetRowView>,
        fingerprint: &str,
    ) -> Vec<SheetRowView> {
        use progression::imported_features::ImportedFeature;
        let mut remaining = Vec::new();
        let mut profile_choices = Vec::new();
        let mut special_counts = HashMap::new();
        for row in &self.specials {
            *special_counts.entry(row.label.clone()).or_insert(0) += 1;
        }
        for mut row in std::mem::take(&mut self.specials) {
            match row
                .occurrence_id
                .as_ref()
                .and_then(|id| placements.remove(id))
            {
                Some(ImportedFeature::Scheduled { level, rule }) => {
                    if special_counts.get(&row.label) == Some(&1)
                        && self.advancement.get(&level).is_some_and(|rows| {
                            rows.iter()
                                .filter(|other| {
                                    other.record_key.as_ref() == Some(&rule)
                                        && other.label == row.label
                                        && other.facts.iter().any(|fact| {
                                            fact.role == Some(SheetFactRole::Category)
                                                && fact.value == "Awarded Feat"
                                        })
                                        && !other
                                            .facts
                                            .iter()
                                            .any(|fact| fact.role == Some(SheetFactRole::Choice))
                                })
                                .count()
                                == 1
                        })
                    {
                        continue;
                    }
                    row.navigation = Some(crate::definitions::record_navigation(
                        rule,
                        Vec::new(),
                        fingerprint,
                    ));
                    set_fact(
                        &mut row,
                        role_fact(SheetFactRole::Category, "Type", "Class feature"),
                    );
                    self.advancement.entry(level).or_default().push(row);
                }
                Some(ImportedFeature::Action { rule, cost }) => {
                    row.navigation = Some(crate::definitions::record_navigation(
                        rule,
                        Vec::new(),
                        fingerprint,
                    ));
                    row.action_cost = cost;
                    actions.push(row);
                }
                Some(ImportedFeature::Choice { chooser, rule }) => {
                    let value = std::mem::replace(&mut row.label, chooser);
                    row.summary_value = Some(value);
                    row.summary_help = Some(ReferenceHelpView {
                        definition_key: None,
                        destination: ReferenceDestinationView::Record {
                            navigation: crate::definitions::record_navigation(
                                rule,
                                Vec::new(),
                                fingerprint,
                            )
                            .into(),
                        },
                    });
                    row.navigation = None;
                    row.record_key = None;
                    profile_choices.push(row);
                }
                None => remaining.push(row),
            }
        }
        self.specials = remaining;
        profile_choices
    }

    pub(super) fn progression(&mut self, imported: bool) -> Vec<SheetGroupView> {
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
                if imported {
                    "Other imported features"
                } else {
                    "Special abilities"
                },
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
