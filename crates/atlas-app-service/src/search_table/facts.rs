use crate::presentation::{self, hazard_readouts};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    AppErrorCode, ReferenceValueView, SearchTableBoost, SearchTableExcerpt, SearchTableFacts,
    SearchTableKind, SearchTableRulesText, SearchTableSkillChoice,
};
use atlas_domain::RecordKey;
use atlas_foundry_model::{ActorSourcePF2e, generated::PhysicalSystemSourceApexAttribute};
use atlas_record::source_content::{
    ContentReferenceResolver, PublicTableRules, SourceContentLocator, hazard_disable_locator,
    public_description_excerpt, public_feat_prerequisites, public_hazard_disable,
};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use serde::Serialize;

pub(super) fn table_facts(
    kind: SearchTableKind,
    source: &SourceBackedRecord,
    unit_price_cp: Option<f64>,
    labels: &dyn ContentReferenceResolver,
    bounded: &[SourceContentLocator],
) -> AppServiceResult<SearchTableFacts> {
    use ItemSourceView::*;
    let node = SourceNodeView::from(source.source());
    match (kind, node) {
        (SearchTableKind::Creatures, SourceNodeView::Actor(ActorSourcePF2e::NPCSource(_))) => {
            Ok(presentation::actor::table_creature_facts(node))
        }
        (SearchTableKind::Hazards, SourceNodeView::Actor(ActorSourcePF2e::HazardSource(_))) => {
            let stealth = hazard_readouts::authored_stealth(node);
            let disable = if bounded.contains(&hazard_disable_locator(source)) {
                PublicTableRules::SeeRecord
            } else {
                public_hazard_disable(source, Some(labels))
            };
            Ok(SearchTableFacts::Hazards {
                complex: hazard_readouts::authored_complexity(node),
                detection_dc: hazard_readouts::detection_dc(&stealth),
                stealth,
                disable: table_rules(disable),
            })
        }
        (SearchTableKind::Feats, SourceNodeView::Item(item @ FeatSource(_))) => {
            Ok(SearchTableFacts::Feats {
                action_cost: presentation::item_action_cost(item),
                prerequisites: table_rules(public_feat_prerequisites(source)),
            })
        }
        (SearchTableKind::Ancestries, SourceNodeView::Item(AncestrySource(ancestry))) => {
            let basics = presentation::ancestry_basics(ancestry);
            Ok(SearchTableFacts::Ancestries {
                hit_points: basics.hit_points,
                speed: basics.speed,
                size: basics.size,
                vision: basics.vision,
                boosts: basics.boosts,
                flaws: basics.flaws,
            })
        }
        (_, SourceNodeView::Item(item)) => item_facts(kind, item, source.key(), unit_price_cp),
        _ => Err(inconsistent_kind()),
    }
}

pub(super) fn item_facts(
    kind: SearchTableKind,
    item: ItemSourceView<'_>,
    key: &RecordKey,
    unit_price_cp: Option<f64>,
) -> AppServiceResult<SearchTableFacts> {
    use ItemSourceView::*;
    match (kind, item) {
        (SearchTableKind::Spells, SpellSource(_)) => Ok(SearchTableFacts::Spells {
            rank: item.spell_rank().value().cloned(),
            cast: nonempty(item.spell_casting_time().value())
                .map(crate::presentation::casting_cost),
            traditions: item
                .spell_traditions()
                .value()
                .unwrap_or_default()
                .iter()
                .filter_map(label)
                .collect(),
            range: nonempty(item.spell_range().value()).map(str::to_owned),
        }),
        (SearchTableKind::Equipment, _) => {
            let (category, group) = match item {
                WeaponSource(_) => (
                    item.weapon_category().value().and_then(label),
                    item.weapon_group().value().and_then(label),
                ),
                ArmorSource(_) => (
                    item.armor_category().value().and_then(label),
                    item.armor_group().value().and_then(label),
                ),
                ConsumableSource(_) => (item.consumable_category().value().and_then(label), None),
                TreasureSource(treasure) => (
                    treasure
                        .system
                        .as_value()
                        .and_then(|system| system.category.as_value())
                        .and_then(label),
                    None,
                ),
                _ => (None, None),
            };
            Ok(SearchTableFacts::Equipment {
                category,
                group,
                unit_price: unit_price_cp.map(crate::result_order::unit_price_label),
                bulk: item
                    .physical_bulk()
                    .value()
                    .and_then(serde_json::Number::as_f64),
            })
        }
        (SearchTableKind::Backgrounds, BackgroundSource(source)) => {
            let system = source.system.as_value();
            let boosts = system
                .and_then(|system| system.boosts.as_value())
                .map(|boosts| {
                    boosts
                        .indexed_fields
                        .entries
                        .iter()
                        .filter_map(|(_, slot)| {
                            let choices = slot
                                .value
                                .as_value()
                                .filter(|choices| !choices.is_empty())?;
                            Some(SearchTableBoost {
                                attributes: choices.iter().filter_map(attribute).collect(),
                                free: is_free(choices),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let training = system.and_then(|system| system.trained_skills.as_value());
            let trained_skills = training
                .and_then(|skills| skills.value.as_value())
                .map(|skills| skills.iter().filter_map(label).collect())
                .unwrap_or_default();
            let skill_choices = item
                .background_skill_choices(key)
                .into_iter()
                .map(|choice| SearchTableSkillChoice {
                    skills: choice.skills.iter().filter_map(label).collect(),
                    conditional: choice.conditional,
                })
                .collect();
            let lore = training
                .and_then(|skills| skills.lore.as_value())
                .cloned()
                .unwrap_or_default();
            Ok(SearchTableFacts::Backgrounds {
                boosts,
                trained_skills,
                skill_choices,
                lore,
            })
        }
        _ => Err(inconsistent_kind()),
    }
}

fn inconsistent_kind() -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::ArtifactIncompatible,
        "A table row's kind is inconsistent with its checked source record",
    )
}

fn table_rules(rules: PublicTableRules) -> Option<SearchTableRulesText> {
    match rules {
        PublicTableRules::Missing => None,
        PublicTableRules::SeeRecord => Some(SearchTableRulesText::SeeRecord),
        PublicTableRules::Text { text, truncated } => {
            Some(SearchTableRulesText::Text { text, truncated })
        }
    }
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

fn label(value: &impl Serialize) -> Option<ReferenceValueView> {
    let token = crate::presentation::source_token(value)?;
    let readable = crate::discovery::words(&token);
    Some(ReferenceValueView {
        value: token,
        label: readable,
        help: None,
    })
}

fn attribute(value: &PhysicalSystemSourceApexAttribute) -> Option<ReferenceValueView> {
    let value = crate::presentation::source_token(value)?;
    let label = crate::presentation::attribute_label(&value).to_owned();
    Some(ReferenceValueView {
        value,
        label,
        help: None,
    })
}

fn is_free(values: &[PhysicalSystemSourceApexAttribute]) -> bool {
    use PhysicalSystemSourceApexAttribute::*;
    [Str, Dex, Con, Int, Wis, Cha]
        .iter()
        .all(|attribute| values.contains(attribute))
}

pub(super) fn table_excerpt(
    kind: SearchTableKind,
    source: &SourceBackedRecord,
) -> Option<SearchTableExcerpt> {
    if matches!(
        kind,
        SearchTableKind::Creatures | SearchTableKind::Ancestries
    ) {
        return None;
    }
    let (text, truncated) = public_description_excerpt(source)?;
    Some(SearchTableExcerpt { text, truncated })
}
