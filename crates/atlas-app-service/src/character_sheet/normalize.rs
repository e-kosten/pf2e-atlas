//! Read-time adaptation of saved or draft Pathbuilder facts to Foundry source types.

mod items;
#[cfg(test)]
mod tests;

use super::{
    checks::{SAVES, SKILLS},
    inventory, owned,
    preparation::score_modifier,
    value, values,
};
use crate::{
    AppServiceError, AppServiceResult,
    pathbuilder_sheet::{ImportedField, PathbuilderSheet},
};
use atlas_app_model::{AppErrorCode, SheetFactView, SheetRowView};
use atlas_domain::RecordKey;
use atlas_foundry_model::{
    ActorSourcePF2e, SourceContext, SourcePresence,
    generated::{CharacterSource, ItemSourcePF2e, Language},
    parse_actor_source_pf2e,
};
use atlas_local_state::PcReference;
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord};
use atlas_search::AtlasRetrievalService;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
pub(super) struct ImportHitPointInputs {
    pub(super) ancestry: Option<i64>,
    pub(super) class_per_level: Option<i64>,
    pub(super) bonus: Option<i64>,
    pub(super) bonus_per_level: Option<i64>,
}

/// The position in the source export identifies each occurrence within its character revision.
/// In particular, a checked compendium record can back several separate occurrences.
pub(super) struct ImportOccurrence {
    pub(super) id: String,
    pub(super) item_index: Option<usize>,
    pub(super) label: String,
    pub(super) record_key: Option<RecordKey>,
    pub(super) ability_key: Option<String>,
    pub(super) choice: Option<String>,
    pub(super) parent: Option<String>,
    pub(super) rank: Option<i64>,
    pub(super) prepared: bool,
    pub(super) worn: Option<bool>,
    pub(super) placement: ImportPlacement,
    pub(super) facts: Vec<SheetFactView>,
}

pub(super) enum ImportPlacement {
    Weapon,
    Armor,
    Container,
    Gear,
    Feat(i64),
    Special,
    Other,
}

impl ImportOccurrence {
    fn new(id: String, label: &str) -> Self {
        Self {
            id,
            item_index: None,
            label: label.to_owned(),
            record_key: None,
            ability_key: None,
            choice: None,
            parent: None,
            rank: None,
            prepared: false,
            worn: None,
            placement: ImportPlacement::Other,
            facts: Vec::new(),
        }
    }
}

pub(super) struct NormalizedImport {
    pub(super) actor: CharacterSource,
    pub(super) occurrences: Vec<ImportOccurrence>,
    checked: HashMap<RecordKey, SourceBackedRecord>,
    pub(super) formulas: Vec<(String, Vec<SheetRowView>)>,
    // The authored character shape has no slot for source-specific HP parts,
    // final AC, or the exported save and Perception ranks.
    pub(super) hp: ImportHitPointInputs,
    pub(super) armor_class: Option<i64>,
    pub(super) save_ranks: [Option<i64>; SAVES.len()],
}

impl NormalizedImport {
    pub(super) fn checked_item(&self, key: &RecordKey) -> Option<&ItemSourcePF2e> {
        checked_item(&self.checked, key)
    }
}

pub(super) fn occurrences(model: &NormalizedImport) -> Vec<owned::Occurrence<'_>> {
    use owned::Placement;

    model
        .occurrences
        .iter()
        .filter_map(|source| {
            let item = model
                .actor
                .items
                .as_value()
                .and_then(|items| items.get(source.item_index?))
                .map(ItemSourceView::from);
            // Magic owns both known and prepared export occurrences, including
            // ambiguous prepared entries with no owned item of their own.
            if matches!(
                item,
                Some(ItemSourceView::SpellSource(_) | ItemSourceView::SpellcastingEntrySource(_))
            ) || (item.is_none() && source.prepared)
            {
                return None;
            }
            let mut facts = source.facts.clone();
            let placement = match source.placement {
                ImportPlacement::Weapon => Placement::Weapon,
                ImportPlacement::Armor => Placement::Armor,
                ImportPlacement::Container => Placement::Container,
                ImportPlacement::Gear => Placement::Gear,
                ImportPlacement::Feat(level) => Placement::Feat(level),
                ImportPlacement::Special => Placement::Special,
                ImportPlacement::Other => Placement::Typed,
            };
            let definition = source
                .record_key
                .as_ref()
                .and_then(|key| model.checked_item(key));
            if matches!(
                placement,
                Placement::Weapon | Placement::Armor | Placement::Container | Placement::Gear
            ) && let Some(definition) = definition
            {
                facts.extend(inventory::definition_facts(definition));
            }
            let active_shield = (source.worn == Some(true)
                && matches!(item, Some(ItemSourceView::ShieldSource(_))))
            .then(|| {
                matches!(definition, Some(ItemSourcePF2e::ShieldSource(_)))
                    && item.and_then(|item| {
                        item.item_quantity()
                            .value()
                            .and_then(serde_json::Number::as_i64)
                    }) == Some(1)
            });
            Some(owned::Occurrence {
                item,
                id: source.id.clone(),
                label: source.label.clone(),
                navigation: None,
                record_key: source.record_key.clone(),
                ability_key: source.ability_key.clone(),
                parent: source.parent.clone(),
                placement,
                facts,
                rendered_as_activity: false,
                active_shield,
            })
        })
        .collect()
}

fn checked_item<'a>(
    checked: &'a HashMap<RecordKey, SourceBackedRecord>,
    key: &RecordKey,
) -> Option<&'a ItemSourcePF2e> {
    match checked.get(key)?.source() {
        atlas_foundry_model::FoundryDocumentSource::Item(item) => Some(item),
        _ => None,
    }
}

pub(super) fn manual(name: &str, level: Option<i64>) -> AppServiceResult<CharacterSource> {
    let mut details = Map::new();
    if let Some(level) = level {
        details.insert("level".into(), json!({"value": level}));
    }
    actor(name, details, Map::new())
}

pub(super) fn pathbuilder(
    sheet: &PathbuilderSheet,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<NormalizedImport> {
    const ABILITIES: [&str; 6] = ["str", "dex", "con", "int", "wis", "cha"];
    let ability_scores = value(&sheet.abilities).map_or([None; 6], |ability| {
        [
            &ability.str,
            &ability.dex,
            &ability.con,
            &ability.int,
            &ability.wis,
            &ability.cha,
        ]
        .map(|field| value(field).copied())
    });
    let abilities: Map<_, _> = ABILITIES
        .into_iter()
        .zip(ability_scores)
        .filter_map(|(key, score)| Some((key.into(), json!({"mod": score_modifier(score?)?}))))
        .collect();
    let skill_ranks: Map<_, _> = SKILLS
        .iter()
        .map(|&(key, _, _)| key)
        .chain(["computers", "piloting"])
        .filter_map(|key| Some((key.into(), json!({"rank": rank_at(sheet, key)?}))))
        .collect();
    let attack_ranks: Map<_, _> = ["simple", "martial", "advanced", "unarmed"]
        .into_iter()
        .filter_map(|key| Some((key.into(), json!({"rank": rank_at(sheet, key)?}))))
        .collect();

    let mut system = Map::new();
    if !abilities.is_empty() {
        system.insert("abilities".into(), Value::Object(abilities));
    }
    if !skill_ranks.is_empty() {
        system.insert("skills".into(), Value::Object(skill_ranks));
    }
    if !attack_ranks.is_empty() {
        system.insert("proficiencies".into(), json!({"attacks": attack_ranks}));
    }
    if let Some(boosts) = value(&sheet.abilities)
        .and_then(|abilities| value(&abilities.breakdown))
        .and_then(|breakdown| value(&breakdown.map_levelled_boosts))
    {
        let boosts: Map<_, _> = boosts
            .iter()
            .filter(|(level, _)| matches!(level.as_str(), "1" | "5" | "10" | "15" | "20"))
            .filter_map(|(level, list)| {
                let keys = value(list)?
                    .iter()
                    .map(|entry| ability(entry))
                    .collect::<Option<Vec<_>>>()?;
                Some((level.clone(), json!(keys)))
            })
            .collect();
        if !boosts.is_empty() {
            system.insert("build".into(), json!({"attributes": {"boosts": boosts}}));
        }
    }

    let mut details = Map::from_iter([("level".into(), json!({"value": sheet.level}))]);
    for (key, src) in [("age", &sheet.age), ("gender", &sheet.gender)] {
        if let Some(label) = text(src).filter(|label| !label.eq_ignore_ascii_case("not set")) {
            details.insert(key.into(), json!({"value": label}));
        }
    }
    if let Some(key) = ability(&sheet.key_ability) {
        details.insert("keyability".into(), json!({"value": key}));
    }
    if let Some(xp) = value(&sheet.xp) {
        details.insert("xp".into(), json!({"value": xp}));
    }
    // Only generated language identifiers enter the authored model. Original labels,
    // including custom languages, remain readable on the imported evidence.
    let languages: Vec<_> = values(&sheet.languages)
        .filter_map(|label| language(label))
        .collect();
    if !languages.is_empty() {
        details.insert("languages".into(), json!({"value": languages}));
    }
    let mut actor = actor(&sheet.name, details, system)?;
    let owned = items::normalize(sheet, reference, retrieval)?;
    actor.items = SourcePresence::Value(owned.items);

    Ok(NormalizedImport {
        actor,
        occurrences: owned.occurrences,
        checked: owned.checked,
        formulas: owned.formulas,
        hp: hit_point_inputs(sheet).unwrap_or_default(),
        armor_class: value(&sheet.ac_total)
            .and_then(|ac| value(&ac.ac_total))
            .copied(),
        save_ranks: SAVES.map(|(key, _, _)| rank_at(sheet, key)),
    })
}

pub(super) fn hit_point_inputs(sheet: &PathbuilderSheet) -> Option<ImportHitPointInputs> {
    let parts = value(&sheet.attributes)?;
    Some(ImportHitPointInputs {
        ancestry: value(&parts.ancestry_hp).copied(),
        class_per_level: value(&parts.class_hp).copied(),
        bonus: value(&parts.bonus_hp).copied(),
        bonus_per_level: value(&parts.bonus_hp_per_level).copied(),
    })
}

pub(super) fn language(label: &str) -> Option<Language> {
    let id = label.trim().to_ascii_lowercase().replace(' ', "-");
    serde_json::from_value(Value::String(id)).ok()
}

fn actor(
    name: &str,
    details: Map<String, Value>,
    mut system: Map<String, Value>,
) -> AppServiceResult<CharacterSource> {
    let mut document = json!({"type": "character", "name": name.trim()});
    if !details.is_empty() {
        system.insert("details".into(), Value::Object(details));
    }
    if !system.is_empty() {
        document["system"] = Value::Object(system);
    }
    match parse_actor_source_pf2e(source_context(), document.to_string().as_bytes()) {
        Ok(ActorSourcePF2e::CharacterSource(actor)) => Ok(*actor),
        _ => Err(normalization_error()),
    }
}

fn source_context() -> SourceContext {
    SourceContext::new("character-sheet", "read-time character", "$")
}

fn normalization_error() -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::InternalError,
        "Could not prepare the character source.",
    )
}

fn rank_at(sheet: &PathbuilderSheet, skill: &str) -> Option<i64> {
    let rank = *value(value(&sheet.proficiencies)?.get(skill)?)?;
    rank_for(rank)
}

fn rank_for(rank: i64) -> Option<i64> {
    match rank {
        0 | 2 | 4 | 6 | 8 => Some(rank / 2),
        _ => None,
    }
}

fn text(field: &ImportedField<String>) -> Option<&str> {
    str_value(value(field)?.as_str())
}

fn str_value(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()).then_some(text)
}

fn ability(field: &ImportedField<String>) -> Option<&str> {
    ability_key(text(field)?)
}

fn ability_key(key: &str) -> Option<&str> {
    match key {
        "str" | "dex" | "con" | "int" | "wis" | "cha" => Some(key),
        _ => None,
    }
}

/// Keep array positions even when the typed decoder could only read some rows.
pub(super) fn indexed_values<T>(
    field: &ImportedField<Vec<ImportedField<T>>>,
) -> impl Iterator<Item = (usize, &T)> {
    value(field)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, entry)| Some((index, value(entry)?)))
}
