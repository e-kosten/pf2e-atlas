use super::*;
use crate::AppServiceResult;
use crate::character_sheet::{inventory::ItemResolver, owned};
use atlas_domain::RecordKey;
use atlas_foundry_model::{
    RuleSource, SourceContext,
    generated::{FeatSystemSourceCategory, GrantItemRule},
};
use atlas_record::{
    source_content::ContentReferenceTarget,
    source_record::{SourceNodeView, foundry_slug},
};
use atlas_search::{AtlasRetrievalService, ResolveRecordRequest};
use equipment::Equipment;
use std::collections::{BTreeSet, HashMap};

struct Grant {
    uuid: String,
    flag: Option<String>,
}

fn authored_containers<'a>(
    items: &[owned::Occurrence<'a>],
) -> HashMap<&'a str, (bool, Option<&'a str>)> {
    items
        .iter()
        .filter_map(|entry| {
            let ItemSourceView::ContainerSource(container) = entry.item? else {
                return None;
            };
            let id = container._id.as_value()?;
            let system = container.system.as_value()?;
            let stowing = system.stowing.as_value().copied().unwrap_or(false);
            Some((
                id.as_str(),
                (stowing, system.container_id.as_value().map(String::as_str)),
            ))
        })
        .collect()
}

pub(in crate::character_sheet) fn collect(
    items: &[owned::Occurrence<'_>],
    level: Option<i64>,
    authored: bool,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Rules> {
    let mut output = Rules::default();
    let mut processed = BTreeSet::<RecordKey>::new();
    let mut grants = Vec::new();
    let mut matches = HashMap::new();
    let mut resolver = ItemResolver::new(retrieval);
    let generation = retrieval
        .map(AtlasRetrievalService::artifact_generation)
        .transpose()?;
    let containers = if authored {
        authored_containers(items)
    } else {
        HashMap::new()
    };

    for entry in items {
        if let Some(item) = entry.item.filter(|item| is_equipment(*item)) {
            let definition = if authored {
                Some(item)
            } else {
                entry.definition
            };
            let navigation = definition
                .zip(generation.as_deref())
                .and_then(|(_, generation)| {
                    let target = entry.navigation.clone().or_else(|| {
                        Some(crate::definitions::record_navigation(
                            entry.record_key.clone()?,
                            Vec::new(),
                            retrieval?.source_fingerprint(),
                        ))
                    })?;
                    Some(SheetFactNavigationView {
                        target,
                        artifact_generation: generation.to_owned(),
                    })
                });
            let state = Equipment::read(
                entry,
                item,
                definition.unwrap_or(item),
                !authored,
                &containers,
                navigation,
            );
            if matches!(item, ItemSourceView::ArmorSource(_)) {
                output
                    .armor
                    .consider(state.physical_armor_worn(), &entry.label, definition);
            }
            if let Some(definition) = definition {
                output.read(definition, &entry.label, level, Some(&state));
            }
            continue;
        }
        if authored {
            if let Some(item) = entry.item.filter(|item| is_character_option(*item)) {
                for source_id in [item.core_source_id(), item.compendium_source()]
                    .into_iter()
                    .filter_map(|field| field.value())
                {
                    if let Some(key) =
                        atlas_record::source_record::SourceReferenceIndex::explicit_root_key(
                            source_id,
                        )
                    {
                        processed.insert(key);
                    }
                }
                grants.extend(
                    output
                        .read(item, &entry.label, level, None)
                        .into_iter()
                        .map(|grant| (grant, Some(item))),
                );
            }
            continue;
        }
        let Some(retrieval) = retrieval else { continue };
        let special = entry.placement == owned::Placement::Special;
        let family = if special {
            "feat"
        } else if let Some(item) = entry.item.filter(|item| is_character_option(*item)) {
            item.family()
        } else {
            continue;
        };
        if matches!(entry.placement, owned::Placement::Feat(acquired) if level.zip(acquired).is_none_or(|(level, acquired)| acquired > level))
        {
            continue;
        }
        let cache_key = (family, normalize_record_name(&entry.label));
        let candidates = match matches.entry(cache_key) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(cache) => cache.insert(
                retrieval
                    .resolve_record(ResolveRecordRequest {
                        query: &entry.label,
                        filter: None,
                    })?
                    .into_iter()
                    .filter_map(|found| {
                        let record = found.record;
                        (retrieval.is_pf2e_record(&record.key)
                            && record
                                .source_type
                                .as_value()
                                .is_some_and(|kind| kind == family))
                        .then_some(record.key)
                    })
                    .collect::<Vec<_>>(),
            ),
        };
        if special {
            let to_load: Vec<_> = candidates
                .iter()
                .filter(|key| {
                    resolver.item(key).is_none() && entry.record_key.as_ref() != Some(*key)
                })
                .collect();
            resolver.prefetch(to_load.into_iter())?;
        }
        let eligible = |key: &RecordKey| {
            !special
                || imported_definition(entry, &resolver, key)
                    .is_some_and(|item| is_acquired_feature(item, level))
        };
        let mut checked = candidates.iter().filter(|key| eligible(key));
        let selected = entry
            .record_key
            .as_ref()
            .filter(|key| candidates.contains(key) && eligible(key))
            .or_else(|| checked.next().filter(|_| checked.next().is_none()));
        if let Some(key) = selected
            && processed.insert(key.clone())
        {
            if imported_definition(entry, &resolver, key).is_none() {
                resolver.prefetch(std::iter::once(key))?;
            }
            if let Some(item) = imported_definition(entry, &resolver, key) {
                grants.extend(
                    output
                        .read(item, &entry.label, level, None)
                        .into_iter()
                        .map(|grant| (grant, None)),
                );
            }
        }
    }

    if let Some(retrieval) = retrieval {
        let mut visited = BTreeSet::new();
        while let Some((grant, owner)) = grants.pop() {
            // Bound traversal of imported or user-authored content independently
            // of recursion depth and duplicate spellings of the same target.
            if visited.len() >= 128 {
                break;
            }
            let owner_id = owner.and_then(|item| SourceNodeView::Item(item).id().value());
            if !visited.insert((grant.uuid.clone(), owner_id)) {
                continue;
            }
            let Some(target) = retrieval.resolve_source_root_reference(&grant.uuid)? else {
                continue;
            };
            let ContentReferenceTarget::Record { key } = target.target else {
                continue;
            };
            if !retrieval.is_pf2e_record(&key)
                || !matches!(target.item_family.as_deref(), Some("feat" | "heritage"))
                || !processed.insert(key.clone())
            {
                continue;
            }
            if let Some((owner, owner_id)) = owner.zip(owner_id)
                && let Some(name) = target.display_name.as_deref()
                && has_owned_grant(items, owner, owner_id, name, grant.flag.as_deref())
            {
                continue;
            }
            resolver.prefetch(std::iter::once(&key))?;
            if let Some(item) = resolver.item(&key).map(ItemSourceView::from) {
                let label = target.display_name.as_deref().unwrap_or("Granted feature");
                grants.extend(
                    output
                        .read(item, label, level, None)
                        .into_iter()
                        .map(|grant| (grant, None)),
                );
            }
        }
    }
    Ok(output)
}

fn has_owned_grant(
    items: &[owned::Occurrence<'_>],
    owner: ItemSourceView<'_>,
    owner_id: &str,
    target_name: &str,
    flag: Option<&str>,
) -> bool {
    let name = normalize_record_name(target_name);
    let mut matching = items.iter().filter(|entry| {
        let Some(item) = entry.item.filter(|item| is_character_option(*item)) else {
            return false;
        };
        item.granted_by_id()
            .value()
            .is_some_and(|id| id == owner_id)
            && SourceNodeView::Item(item)
                .id()
                .value()
                .is_some_and(|id| owner.has_applied_grant(id, flag))
            && (flag.is_some() || normalize_record_name(&entry.label) == name)
    });
    matching.next().is_some() && matching.next().is_none()
}

fn imported_definition<'a>(
    entry: &'a owned::Occurrence<'a>,
    resolver: &'a ItemResolver<'_>,
    key: &RecordKey,
) -> Option<ItemSourceView<'a>> {
    if entry.record_key.as_ref() == Some(key)
        && let Some(definition) = entry.definition
    {
        return Some(definition);
    }
    resolver.item(key).map(ItemSourceView::from)
}

impl Rules {
    fn read(
        &mut self,
        item: ItemSourceView<'_>,
        source: &str,
        level: Option<i64>,
        equipment: Option<&Equipment<'_>>,
    ) -> Vec<Grant> {
        let context = FormulaContext {
            actor_level: level,
            item_level: item.item_level().value().and_then(|n| n.as_i64()),
            ..Default::default()
        };
        let mut grants = Vec::new();
        for rule in item.rules().value().into_iter().flatten() {
            if !rule.key.as_value().is_some_and(|key| {
                matches!(
                    key.as_str(),
                    "FlatModifier" | "GrantItem" | "RollOption" | "AdjustModifier"
                )
            }) {
                continue;
            }
            let Ok(rule) = rule.interpret(SourceContext::new(
                source,
                "character sheet",
                "$.system.rules",
            )) else {
                continue;
            };
            match rule {
                RuleSource::FlatModifier(rule) => {
                    if let Some(candidate) =
                        modifier(rule, source, &context, equipment, self.modifiers.len())
                    {
                        self.modifiers.push(candidate);
                    }
                }
                RuleSource::GrantItem(rule) if equipment.is_none() => {
                    if let Some(uuid) = fixed_grant(&rule) {
                        grants.push(Grant {
                            uuid: uuid.into(),
                            flag: rule.flag.as_value().cloned(),
                        });
                    }
                }
                RuleSource::RollOption(rule)
                    if equipment.is_none()
                        && passive(&rule.ignored, &rule.spinoff)
                        && rule.option.as_value().is_some_and(|option| {
                            matches!(
                                option.as_str(),
                                "armor:ignore-noisy-penalty" | "armor:ignore-check-penalty"
                            )
                        })
                        && rule.requires_equipped.as_value() != Some(&true)
                        && rule.requires_investment.as_value() != Some(&true) =>
                {
                    self.armor_options.push(*rule);
                }
                RuleSource::AdjustModifier(rule)
                    if passive(&rule.ignored, &rule.spinoff)
                        && rule
                            .slug
                            .as_value()
                            .is_some_and(|slug| slug == "armor-check-penalty")
                        && equipment.is_none_or(|state| {
                            state.activation(&rule.requires_equipped, &rule.requires_investment)
                                != Activation::Inactive
                        }) =>
                {
                    self.armor_adjustments.push(*rule);
                }
                _ => {}
            }
        }
        grants
    }
}

fn modifier(
    rule: Box<FlatModifierRule>,
    source: &str,
    context: &FormulaContext,
    equipment: Option<&Equipment<'_>>,
    order: usize,
) -> Option<Modifier> {
    let kind = *rule.r#type.as_value()?;
    if !matches!(kind, RawModifierType::Proficiency | RawModifierType::Item)
        || !passive(&rule.ignored, &rule.spinoff)
        || rule.battle_form.as_value() == Some(&true)
        || (kind == RawModifierType::Item && equipment.is_none())
    {
        return None;
    }
    let activation = equipment.map_or(Activation::Active, |state| {
        state.activation(&rule.requires_equipped, &rule.requires_investment)
    });
    let equipment_use_unverified = bool_field(&rule.requires_equipped, true) == Some(true)
        && equipment.is_some_and(|state| state.equipped().is_none());
    let value = number(&rule.value, context).and_then(|value| {
        let min = match &rule.min {
            SourcePresence::Value(min) => min.as_i64()?,
            SourcePresence::Missing => value,
            _ => return None,
        };
        let max = match &rule.max {
            SourcePresence::Value(max) => max.as_i64()?,
            SourcePresence::Missing => value,
            _ => return None,
        };
        // Missing bounds are the resolved value in Foundry's FlatModifier.
        Some(value.max(min).min(max))
    });
    let slug = rule.slug.as_value().cloned().unwrap_or_else(|| {
        let label = rule
            .label
            .as_value()
            .filter(|label| !label.starts_with("PF2E."))
            .map_or(source, String::as_str);
        foundry_slug(label)
    });
    // The built-in proficiency is a separate candidate, whose slug is owned
    // by the statistic. A source that reuses it must not erase the rank basis.
    if slug == "proficiency" {
        return None;
    }
    Some(Modifier {
        rule,
        kind,
        source: source.into(),
        navigation: equipment.and_then(|item| item.navigation.clone()),
        slug,
        activation,
        equipment_use_unverified,
        value,
        order,
    })
}

fn passive(ignored: &SourcePresence<bool>, spinoff: &SourcePresence<String>) -> bool {
    matches!(
        ignored,
        SourcePresence::Missing | SourcePresence::Value(false)
    ) && matches!(spinoff, SourcePresence::Missing)
}

fn fixed_grant(rule: &GrantItemRule) -> Option<&str> {
    if !passive(&rule.ignored, &rule.spinoff)
        || predicate(&rule.predicate, &|_| None) != Applicability::Applies
        || bool_field(&rule.requires_equipped, false) != Some(false)
        || bool_field(&rule.requires_investment, false) != Some(false)
        || bool_field(&rule.in_memory_only, false) != Some(false)
        || !matches!(rule.alterations, SourcePresence::Missing)
        || !matches!(rule.preselect_choices, SourcePresence::Missing)
        || !rule.additional_fields.fields().is_empty()
    {
        return None;
    }
    rule.uuid
        .as_value()
        .map(String::as_str)
        .filter(|uuid| uuid.starts_with("Compendium.pf2e.") && !uuid.contains(['{', '}']))
}

fn is_character_option(item: ItemSourceView<'_>) -> bool {
    matches!(
        item,
        ItemSourceView::FeatSource(_)
            | ItemSourceView::ClassSource(_)
            | ItemSourceView::AncestrySource(_)
            | ItemSourceView::HeritageSource(_)
            | ItemSourceView::BackgroundSource(_)
    )
}

fn is_acquired_feature(item: ItemSourceView<'_>, level: Option<i64>) -> bool {
    matches!(
        item.feat_category().value(),
        Some(FeatSystemSourceCategory::Classfeature | FeatSystemSourceCategory::Ancestryfeature)
    ) && item
        .item_level()
        .value()
        .and_then(|n| n.as_i64())
        .zip(level)
        .is_some_and(|(acquired, level)| acquired <= level)
}

fn is_equipment(item: ItemSourceView<'_>) -> bool {
    matches!(
        item,
        ItemSourceView::ArmorSource(_)
            | ItemSourceView::EquipmentSource(_)
            | ItemSourceView::WeaponSource(_)
            | ItemSourceView::ShieldSource(_)
            | ItemSourceView::BookSource(_)
            | ItemSourceView::ContainerSource(_)
    )
}
