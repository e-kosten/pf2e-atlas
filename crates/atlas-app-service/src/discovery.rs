//! Product editor metadata decorates, but never replaces, the executable catalog.
use atlas_app_model::{
    FilterChoiceView, FilterCollectionControlView, FilterControlView, FilterEditorFieldView,
    FilterEditorGroupView, FilterEditorView, FilterOperandView, FilterOperatorView,
};
use atlas_domain::query::{
    ATTRIBUTE_PREREQUISITES, CASTING_PREREQUISITE_SPELL, PROFICIENCY_GRANTS,
    PROGRESSION_EFFECT_CONTRIBUTOR, PROGRESSION_EFFECT_TARGET, PROGRESSION_EFFECTS,
    SKILL_PREREQUISITES,
};
use atlas_domain::{QueryCapability, QueryFieldDefinition, QueryFieldType, QueryLiteral};
use std::collections::BTreeMap;

const COMMON: [&str; 4] = ["kind", "level_or_rank", "rarity", "traits"];
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ProductGroup {
    Common,
    Creatures,
    Defenses,
    Movement,
    Languages,
    Embedded,
    Hazards,
    Equipment,
    Spells,
    Feats,
    Ancestries,
    Heritages,
    Backgrounds,
    Classes,
    Deities,
    Effects,
    Afflictions,
    Campaign,
    Other,
    Source,
}
impl ProductGroup {
    fn metadata(self) -> (&'static str, &'static str) {
        match self {
            Self::Common => ("common", "Common"),
            Self::Creatures => ("creatures", "Creatures"),
            Self::Defenses => ("defenses", "Defenses"),
            Self::Movement => ("movement", "Movement and senses"),
            Self::Languages => ("languages", "Languages"),
            Self::Embedded => ("embedded", "Embedded records"),
            Self::Hazards => ("hazards", "Hazards"),
            Self::Equipment => ("equipment", "Equipment"),
            Self::Spells => ("spells", "Spells"),
            Self::Feats => ("feats", "Feats"),
            Self::Ancestries => ("ancestries", "Ancestries"),
            Self::Heritages => ("heritages", "Heritages"),
            Self::Backgrounds => ("backgrounds", "Backgrounds"),
            Self::Classes => ("classes", "Classes"),
            Self::Deities => ("deities", "Deities"),
            Self::Effects => ("effects", "Effects"),
            Self::Afflictions => ("afflictions", "Afflictions"),
            Self::Campaign => ("campaign", "Campaign features"),
            Self::Other => ("other", "Other reference fields"),
            Self::Source => ("source", "Source"),
        }
    }
}
// Only these product groups currently contain executable fields. The CLI contract
// test compares this directory to the complete grouped editor.
const DIRECTORY: &[ProductGroup] = &[
    ProductGroup::Common,
    ProductGroup::Creatures,
    ProductGroup::Defenses,
    ProductGroup::Movement,
    ProductGroup::Languages,
    ProductGroup::Embedded,
    ProductGroup::Hazards,
    ProductGroup::Equipment,
    ProductGroup::Spells,
    ProductGroup::Feats,
    ProductGroup::Ancestries,
    ProductGroup::Heritages,
    ProductGroup::Backgrounds,
    ProductGroup::Classes,
    ProductGroup::Deities,
    ProductGroup::Effects,
    ProductGroup::Campaign,
    ProductGroup::Source,
];

pub fn filter_group_names() -> impl Iterator<Item = (&'static str, &'static str)> {
    DIRECTORY.iter().map(|group| group.metadata())
}

pub fn filter_group_fields(
    id: &str,
) -> crate::AppServiceResult<Option<(&'static str, Vec<QueryFieldDefinition>)>> {
    let Some((_, label)) = filter_group_names().find(|(group, _)| *group == id) else {
        return Ok(None);
    };
    let mut catalog = atlas_search::discover_filter_fields()?;
    select_filter_group(&mut catalog, id);
    Ok(Some((label, catalog.fields)))
}

pub(crate) fn select_filter_group(catalog: &mut QueryCapability, id: &str) -> bool {
    catalog
        .fields
        .retain(|field| visible_field(field) && product_group(field).metadata().0 == id);
    !catalog.fields.is_empty()
}

pub(crate) fn visible_field(field: &QueryFieldDefinition) -> bool {
    // Technical binding; ancestry has a separate slug control.
    field.path != "heritage.ancestry.uuid"
}

fn actor_metric(
    metric: atlas_search::ActorFilterMetric,
    label: &str,
) -> atlas_app_model::FilterActorMetric {
    use atlas_app_model::{FilterMetricKind::*, FilterMetricMeasure::*};
    use atlas_search::ActorFilterMetric as Metric;
    let (kind, entity, measure) = match metric {
        Metric::AbilityModifier(key) => (Ability, key, Modifier),
        Metric::SkillModifier(key) => (Skill, key, Modifier),
        Metric::SkillRank(key) => (Skill, key, Rank),
    };
    let suffix = match measure {
        Modifier => " Modifier",
        Rank => " Rank",
    };
    atlas_app_model::FilterActorMetric {
        kind,
        entity: entity.into(),
        measure,
        entity_label: label.strip_suffix(suffix).unwrap_or(label).into(),
    }
}

pub(crate) fn filter_editor_view(
    catalog: QueryCapability,
    artifact_generation: String,
    relationship_clauses: Vec<atlas_app_model::RelationshipClausePresentationView>,
) -> crate::AppServiceResult<FilterEditorView> {
    let metrics = atlas_search::actor_filter_metrics()?;
    let mut groups = BTreeMap::<ProductGroup, FilterEditorGroupView>::new();
    for definition in catalog.fields.into_iter().filter(visible_field) {
        let group = product_group(&definition);
        let control = match definition.field_type {
            QueryFieldType::String => FilterControlView::Text,
            QueryFieldType::Number => FilterControlView::Numeric,
            QueryFieldType::Boolean => FilterControlView::Boolean,
            QueryFieldType::Set => FilterControlView::Set,
            QueryFieldType::Collection => FilterControlView::Collection,
        };
        let label = definition.label.clone();
        let mut choices: Vec<_> = definition
            .choices
            .iter()
            .map(|value| {
                if definition.id == "kind" {
                    return crate::kind_choices::choice(value, &[]);
                }
                FilterChoiceView {
                    value: QueryLiteral::String(value.clone()),
                    label: field_choice_label(&definition.path, value)
                        .unwrap_or_else(|| words(value)),
                    parent_kind: None,
                    search_aliases: vec![],
                    help: None,
                }
            })
            .chain(if definition.field_type == QueryFieldType::Boolean {
                vec![
                    FilterChoiceView {
                        parent_kind: None,
                        search_aliases: vec![],
                        help: None,
                        value: QueryLiteral::Boolean(true),
                        label: "Yes".into(),
                    },
                    FilterChoiceView {
                        parent_kind: None,
                        search_aliases: vec![],
                        help: None,
                        value: QueryLiteral::Boolean(false),
                        label: "No".into(),
                    },
                ]
            } else {
                vec![]
            })
            .collect();
        if definition.path == "rarity" {
            let rarity_order = ["common", "uncommon", "rare", "unique"];
            choices.sort_by_key(|choice| {
                rarity_order
                    .iter()
                    .position(|rarity| matches!(&choice.value, QueryLiteral::String(value) if value == rarity))
                    .unwrap_or(rarity_order.len())
            });
        }
        if definition.path == "physical.usage" {
            choices = crate::physical_labels::USAGES
                .iter()
                .map(|(value, label)| FilterChoiceView {
                    parent_kind: None,
                    search_aliases: vec![],
                    help: None,
                    value: QueryLiteral::String((*value).into()),
                    label: (*label).into(),
                })
                .collect();
        }
        let operators = definition
            .operators
            .iter()
            .map(|operator| operator_view(operator))
            .collect::<crate::AppServiceResult<Vec<_>>>()?;
        let help = match definition.id.as_str() {
            "has_description" => Some("Includes a record’s own description, creature background, or journal text. Carried spells, equipment, and other embedded mechanics don’t count.".into()),
            "background.restricted_attribute_boosts" => Some("An attribute offered by a fixed or limited-choice boost.".into()),
            "background.has_free_attribute_boost" => Some("A standard boost slot that offers all six attributes.".into()),
            "background.skill_training" => Some("Includes starting skills granted directly or available as a choice. Some choices have restrictions.".into()),
            "class.key_attributes" => Some("Uses attributes on the base class. Class feature choices are separate.".into()),
            "hazard.disable_skills" => Some("Uses skill checks tagged in the visible Disable section.".into()),
            "spell.cast_range" => Some("Uses explicit distances. Touch alternatives can also match Has touch range.".into()),
            "spell.recorded_defenses" | "spell.saving_throws" => Some("Uses Foundry’s recorded saves and passive defenses, including the AC default for Attack spells. Checks written only in the description are outside these fields.".into()),
            "spell.deals_damage" | "spell.heals_hp" | "spell.damage_types" => Some("Uses recorded effects at base rank, including casting forms.".into()),
            "spell.duration.kind" => Some("Uses the base spell’s listed duration.".into()),
            id if id.starts_with("spell.duration.") => Some("Compares fixed durations at base rank.".into()),
            id if id.starts_with("spell.maximum_duration.") => Some("Compares explicit ‘up to’ limits at base rank.".into()),
            "source.document_kind" => Some("Source document classification; use Kind for reference categories.".into()),
            _ => None,
        };
        let collection_control = match definition.id.as_str() {
            SKILL_PREREQUISITES => Some(FilterCollectionControlView {
                category_field_id: format!("{SKILL_PREREQUISITES}[].skill"),
                amount_field_id: Some(format!("{SKILL_PREREQUISITES}[].rank")),
                qualifier_field_id: None,
            }),
            ATTRIBUTE_PREREQUISITES => Some(FilterCollectionControlView {
                category_field_id: format!("{ATTRIBUTE_PREREQUISITES}[].attribute"),
                amount_field_id: Some(format!("{ATTRIBUTE_PREREQUISITES}[].minimum")),
                qualifier_field_id: None,
            }),
            "movement.speeds" => Some(FilterCollectionControlView {
                category_field_id: "movement.speeds[].type".into(),
                amount_field_id: Some("movement.speeds[].feet".into()),
                qualifier_field_id: None,
            }),
            "defenses.weaknesses" | "defenses.resistances" => Some(FilterCollectionControlView {
                category_field_id: format!("{}[].type", definition.id),
                amount_field_id: Some(format!("{}[].value", definition.id)),
                qualifier_field_id: None,
            }),
            "senses" => Some(FilterCollectionControlView {
                category_field_id: "senses[].type".into(),
                amount_field_id: Some("senses[].range".into()),
                qualifier_field_id: Some("senses[].acuity".into()),
            }),
            "defenses.immunities" | "spell.damage" => Some(FilterCollectionControlView {
                category_field_id: format!("{}[].type", definition.id),
                amount_field_id: None,
                qualifier_field_id: None,
            }),
            _ => None,
        };
        let (label, unit_fields) = match definition.id.rsplit_once('.') {
            Some(("effect.duration", unit)) if EFFECT_DURATION_UNITS.contains(&unit) => (
                "Duration".into(),
                duration_unit_fields("effect.duration", EFFECT_DURATION_UNITS),
            ),
            Some((path @ ("spell.duration" | "spell.maximum_duration"), unit))
                if SPELL_DURATION_UNITS.contains(&unit) =>
            {
                (label, duration_unit_fields(path, SPELL_DURATION_UNITS))
            }
            _ => (label, Vec::new()),
        };
        let field = FilterEditorFieldView {
            applicable: true,
            unit_fields,
            short_choices: matches!(
                definition.id.as_str(),
                "kind" | "rarity" | "progression_effects[].operation"
            ) || (!choices.is_empty() && choices.len() <= 12),
            allow_custom_values: (definition.id == "actions"
                || definition.id == "proficiency_grants[].subject"
                || definition.id == PROGRESSION_EFFECT_TARGET
                || definition.id == PROGRESSION_EFFECT_CONTRIBUTOR
                || definition.id == "deity.favored_weapons"
                || definition.id == atlas_domain::query::RECORD_KEY
                || definition.id == CASTING_PREREQUISITE_SPELL)
                .then_some(false),
            existing_only: definition.scope.is_none()
                && matches!(
                    definition.id.as_str(),
                    "spell.defense.save" | "spell.damage" | "spell.duration_text"
                ),
            contextual_label: (definition.id == "campaign_feature.category").then(|| {
                atlas_app_model::FilterContextualLabel {
                    menu: "Category".into(),
                    row: "Feature category".into(),
                }
            }),
            actor_metric: metrics
                .get(definition.id.as_str())
                .map(|metric| actor_metric(*metric, &label)),
            definition,
            control,
            label,
            help,
            choices,
            operators,
            collection_control,
        };
        groups
            .entry(group)
            .or_insert_with(|| {
                let (id, label) = group.metadata();
                FilterEditorGroupView {
                    id: id.into(),
                    label: label.into(),
                    fields: vec![],
                }
            })
            .fields
            .push(field);
    }
    for group in groups.values_mut() {
        group.fields.sort_by(|a, b| {
            let order = |id: &str| {
                COMMON
                    .iter()
                    .position(|common| common == &id)
                    .unwrap_or(COMMON.len())
            };
            order(&a.definition.id)
                .cmp(&order(&b.definition.id))
                .then(a.label.cmp(&b.label))
                .then(a.definition.id.cmp(&b.definition.id))
        });
    }

    Ok(FilterEditorView {
        artifact_generation,
        relationship_clauses,
        progression_from_records: Vec::new(),
        catalog_version: catalog.version,
        limits: catalog.limits,
        groups: groups.into_values().collect(),
        common_field_ids: COMMON.into_iter().map(str::to_owned).collect(),
        search_toolbar: None,
        sense_qualifiers: None,
    })
}
fn product_group(d: &QueryFieldDefinition) -> ProductGroup {
    if d.id == atlas_domain::query::RECORD_KEY || COMMON.contains(&d.id.as_str()) {
        return ProductGroup::Common;
    }
    let path = d.scope.as_deref().unwrap_or(&d.path);
    if path.starts_with("embedded.") {
        return ProductGroup::Embedded;
    }
    if path == "languages" {
        return ProductGroup::Languages;
    }
    if matches!(
        path,
        "movement.speeds" | "senses" | "movement.land" | "perception"
    ) {
        return ProductGroup::Movement;
    }
    if matches!(
        path,
        "defenses.ac"
            | "defenses.hp.maximum"
            | "defenses.immunities"
            | "defenses.weaknesses"
            | "defenses.resistances"
    ) || path.starts_with("defenses.saves.")
    {
        return ProductGroup::Defenses;
    }
    match path.split('.').next().unwrap_or("") {
        "body" | "abilities" | "skills" | "actions" => ProductGroup::Creatures,
        "level" | "has_description" | "has_prerequisites" | "has_dependents"
        | "has_progression" | PROFICIENCY_GRANTS | PROGRESSION_EFFECTS => ProductGroup::Common,
        "hazard" => ProductGroup::Hazards,
        "physical" | "ammo" | "weapon" | "armor" | "shield" | "consumable" | "equipment"
        | "backpack" | "treasure" => ProductGroup::Equipment,
        "spell" => ProductGroup::Spells,
        "feat" | "action" => ProductGroup::Feats,
        "ancestry" => ProductGroup::Ancestries,
        "heritage" => ProductGroup::Heritages,
        "background" => ProductGroup::Backgrounds,
        "class" => ProductGroup::Classes,
        "deity" => ProductGroup::Deities,
        "effect" | "condition" => ProductGroup::Effects,
        "affliction" => ProductGroup::Afflictions,
        "campaign_feature" => ProductGroup::Campaign,
        "source" | "publication" => ProductGroup::Source,
        _ => ProductGroup::Other,
    }
}
pub(crate) fn field_choice_label(path: &str, value: &str) -> Option<String> {
    let label = match (path, value) {
        ("operation", "grant") => "Grants",
        ("operation", "choose") => "Offers a choice",
        ("operation", "inherit_category") => "Uses another proficiency rank",
        ("operation", "speed_floor") => "Sets a minimum Speed",
        ("operation", "base_capacity") => "Sets base capacity",
        ("operation", "additional_capacity") => "Adds capacity",
        ("operation", "suppress") => "Suppresses",
        ("operation", "replace") => "Replaces",
        ("operation", "spellbook_cantrips") => "Adds cantrips to a spellbook",
        ("operation", "prepare_cantrips") => "Prepares cantrips",
        ("operation", "repertoire_cantrips") => "Adds cantrips to a repertoire",
        ("operation", "spellbook_additions") => "Adds spells to a spellbook",
        ("operation", "repertoire_additions") => "Adds spells to a repertoire",
        ("operation", "spell_slot") => "Grants a spell slot",
        ("operation", "slot_capacity") => "Changes spell slot capacity",
        ("operation", "innate_cantrip") => "Grants an innate cantrip",
        ("operation", "signature_spell") => "Adds a signature spell",
        ("operation", "spell_rule") => "Changes spellcasting",
        ("operation", "spell_receipt") => "Names a spell benefit",
        ("operation", "deferred_grant") => "Grants after an earlier choice",
        ("timing", "acquisition") => "When acquired",
        ("timing", "level") => "At a later level",
        ("timing", "daily_preparations") => "During daily preparations",
        ("timing", "event") => "During an event",
        ("timing", "unknown") => "Unknown",
        ("selection", "fixed") => "Specified by the source",
        ("selection", "automatic") => "Determined by a condition",
        ("selection", "named") => "Choose from a list",
        ("selection", "open") => "Open choice",
        ("kind", _) => return Some(crate::projection::kind_label(value)),
        (
            "background.restricted_attribute_boosts"
            | "ancestry.default_boosts"
            | "ancestry.default_flaws"
            | "class.key_attributes",
            _,
        ) => crate::presentation::attribute_label(value),
        ("deity.favored_weapons", _) => return Some(crate::physical_labels::base_type(value)),
        ("ancestry.vision", "low-light-vision") => "Low-light vision",
        ("spell.cast_actions", "one_action") => "1 action",
        ("spell.cast_actions", "two_actions") => "2 actions",
        ("spell.cast_actions", "three_actions") => "3 actions",
        ("spell.cast_actions", "free") => "Free action",
        ("spell.cast_actions", "reaction") => "Reaction",
        ("spell.cast_actions", "longer") => "Longer casts",
        ("spell.recorded_defenses", "ac") => "AC",
        ("spell.recorded_defenses", "no_defense") => "No recorded defense",
        ("spell.saving_throws", "no_save") => "No recorded save",
        ("spell.duration.kind", "maximum") => "Up to a limit",
        ("spell.duration.kind", "conditional") => "Varies or conditional",
        ("spell.duration.kind", "unlisted") => "No listed duration",
        _ => return None,
    };
    Some(label.to_owned())
}

const EFFECT_DURATION_UNITS: &[&str] = &["rounds", "minutes", "hours", "days"];
const SPELL_DURATION_UNITS: &[&str] = &[
    "minutes", "rounds", "hours", "days", "weeks", "months", "years",
];

fn duration_unit_fields(prefix: &str, units: &[&str]) -> Vec<atlas_app_model::FilterUnitFieldView> {
    units
        .iter()
        .map(|unit| atlas_app_model::FilterUnitFieldView {
            field_id: format!("{prefix}.{unit}"),
            unit: (*unit).into(),
        })
        .collect()
}

pub(crate) fn words(value: &str) -> String {
    let spaced = value.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
fn operator_view(operator: &str) -> crate::AppServiceResult<FilterOperatorView> {
    use FilterOperandView::{List, Predicate, Range, Scalar, State};
    let (label, operand) = match operator {
        "eq" => ("is", Scalar),
        "neq" => ("is not", Scalar),
        "in" => ("is any of", List),
        "lt" => ("below", Scalar),
        "lte" => ("at most", Scalar),
        "gt" => ("above", Scalar),
        "gte" => ("at least", Scalar),
        "between" => ("between", Range),
        "includes" => ("includes", Scalar),
        "includes_any" => ("includes any", List),
        "includes_all" => ("includes all", List),
        "excludes_any" => ("excludes any", List),
        "exists" => ("has a matching entry", Predicate),
        "state" => ("availability is", State),
        _ => {
            return Err(crate::AppServiceError::new(
                atlas_app_model::AppErrorCode::InternalError,
                format!("Executable operator {operator} has no editor operand contract"),
            ));
        }
    };
    Ok(FilterOperatorView {
        operator: operator.into(),
        label: label.into(),
        operand,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn unsupported_catalog_operator_has_no_fallback_operand() {
        let error = super::operator_view("new_operator")
            .unwrap_err()
            .into_app_error();
        assert_eq!(error.code, atlas_app_model::AppErrorCode::InternalError);
        assert!(error.message.contains("new_operator"));
    }
}
