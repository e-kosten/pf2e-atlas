use atlas_app_model::{
    ActorPresentationView, FactView, IwrEntryView, NumberFactView, PreparedContentFieldView,
    PreparedFieldBodyView, SheetGroupKind, SheetGroupView, SheetSectionKind,
};
use atlas_foundry_model::generated::{
    CharacterSource, CharacterSystemSource, PhysicalEquipmentFieldsUsage,
    SourceFromSchemaAfflictionStageSchemaEffects,
};
use atlas_record::source_content::ContentReferenceTarget;
use atlas_record::source_record::SourceReferenceIndex;
use atlas_search::AtlasRetrievalService;

use super::{
    AppServiceResult, SheetRowView, add_facts, attribute_index, compact_row, fact_value, group,
    number, rank, row, sentence_case, typed_group,
};
use crate::character_sheet::checks::{ATTRIBUTE_LABELS, SKILLS};

pub(in crate::character_sheet) fn authored_groups(
    actor: &CharacterSource,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<(SheetSectionKind, SheetGroupView)>> {
    let Some(system) = actor.system.as_value() else {
        return Ok(Vec::new());
    };
    let mut groups = Vec::new();

    if let Some(formulas) = system
        .crafting
        .as_value()
        .and_then(|crafting| crafting.formulas.as_value())
        .filter(|formulas| !formulas.is_empty())
    {
        groups.push((
            SheetSectionKind::Inventory,
            typed_group(
                SheetGroupKind::Formulas,
                "Known formulas",
                formula_rows(formulas, retrieval)?,
            ),
        ));
    }

    if let Some(attacks) = system
        .proficiencies
        .as_value()
        .and_then(|proficiencies| proficiencies.attacks.as_value())
        .filter(|attacks| !attacks.entries.is_empty())
    {
        let rows = attacks
            .entries
            .iter()
            .map(|(key, proficiency)| {
                let value = number(&proficiency.rank)
                    .filter(|rank| (0..=4).contains(rank))
                    .map_or_else(|| "Unavailable".into(), |value| rank(value * 2));
                compact_row(attack_label(key), Some(value), Vec::new())
            })
            .collect();
        groups.push((
            SheetSectionKind::Proficiencies,
            typed_group(SheetGroupKind::Proficiencies, "Other proficiencies", rows),
        ));
    }

    if let Some(boosts) = system
        .build
        .as_value()
        .and_then(|build| build.attributes.as_value())
        .and_then(|attributes| attributes.boosts.as_value())
    {
        let rows: Vec<_> = [
            (1, &boosts._1),
            (5, &boosts._5),
            (10, &boosts._10),
            (15, &boosts._15),
            (20, &boosts._20),
        ]
        .into_iter()
        .filter_map(|(level, choices)| {
            let values = choices
                .as_value()?
                .iter()
                .map(|attribute| ATTRIBUTE_LABELS[attribute_index(*attribute)])
                .collect::<Vec<_>>();
            (!values.is_empty()).then(|| {
                compact_row(
                    format!("Level {level} boosts"),
                    Some(values.join(", ")),
                    Vec::new(),
                )
            })
        })
        .collect();
        if !rows.is_empty() {
            groups.push((
                SheetSectionKind::Progression,
                typed_group(SheetGroupKind::AbilityBoosts, "Ability boosts", rows),
            ));
        }
    }

    if let Some(statistic) = system
        .initiative
        .as_value()
        .and_then(|initiative| initiative.statistic.as_value())
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        let label = SKILLS
            .iter()
            .find_map(|&(slug, label, _)| (slug == statistic).then_some(label))
            .map_or_else(
                || crate::physical_labels::base_type(statistic),
                str::to_owned,
            );
        groups.push((
            SheetSectionKind::Stats,
            group(
                "Initiative",
                vec![compact_row("Statistic", Some(label), Vec::new())],
            ),
        ));
    }
    Ok(groups)
}

fn attack_label(key: &str) -> String {
    if let Some(group) = key.strip_prefix("weapon-group-") {
        format!("{} group", crate::physical_labels::base_type(group))
    } else if let Some(base) = key.strip_prefix("weapon-base-") {
        crate::physical_labels::base_type(base)
    } else {
        crate::character_sheet::stats::proficiency_label(key)
    }
}

fn formula_rows(
    formulas: &SourceFromSchemaAfflictionStageSchemaEffects,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<SheetRowView>> {
    let mut resolved = std::collections::BTreeMap::new();
    let mut rows = Vec::with_capacity(formulas.len());
    for (index, formula) in formulas.iter().enumerate() {
        let uuid = formula.uuid.as_value().map(|uuid| uuid.trim());
        if let (Some(retrieval), Some(uuid)) = (retrieval, uuid)
            && let std::collections::btree_map::Entry::Vacant(entry) = resolved.entry(uuid)
        {
            let target = if let Some(expected) = SourceReferenceIndex::explicit_root_key(uuid)
                && retrieval.is_pf2e_record(&expected)
            {
                retrieval.resolve_source_root_reference(uuid)?.filter(|result| {
                    matches!(&result.target, ContentReferenceTarget::Record { key } if *key == expected)
                })
            } else {
                None
            };
            entry.insert(target);
        }
        if let Some((retrieval, result)) = retrieval.zip(
            uuid.and_then(|uuid| resolved.get(uuid))
                .and_then(Option::as_ref),
        ) && let ContentReferenceTarget::Record { key } = &result.target
            && matches!(
                result.item_family.as_deref(),
                Some(
                    "ammo"
                        | "armor"
                        | "backpack"
                        | "book"
                        | "consumable"
                        | "equipment"
                        | "kit"
                        | "shield"
                        | "treasure"
                        | "weapon"
                )
            )
        {
            let mut formula = row(
                result
                    .display_name
                    .clone()
                    .unwrap_or_else(|| format!("Formula {}", index + 1)),
                Vec::new(),
            );
            formula.navigation = Some(crate::definitions::record_navigation(
                key.clone(),
                Vec::new(),
                retrieval.source_fingerprint(),
            ));
            rows.push(formula);
        } else {
            // A positional label preserves an authored occurrence without exposing
            // unresolved world-local references or administrative fields.
            rows.push(compact_row(
                format!("Formula {}", index + 1),
                Some("Reference unavailable".into()),
                Vec::new(),
            ));
        }
    }
    Ok(rows)
}

pub(in crate::character_sheet) fn profile(
    system: Option<&CharacterSystemSource>,
) -> Vec<SheetRowView> {
    let mut rows = Vec::new();
    if let Some(details) = system.and_then(|system| system.details.as_value()) {
        let usage_value =
            |field: &atlas_foundry_model::SourcePresence<PhysicalEquipmentFieldsUsage>| {
                field
                    .as_value()?
                    .value
                    .as_value()
                    .filter(|value| !value.trim().is_empty())
                    .cloned()
            };
        rows.extend(
            [
                ("Age", usage_value(&details.age)),
                ("Gender", usage_value(&details.gender)),
                ("Height", usage_value(&details.height)),
                ("Weight", usage_value(&details.weight)),
                ("Ethnicity", usage_value(&details.ethnicity)),
                ("Nationality", usage_value(&details.nationality)),
            ]
            .into_iter()
            .filter_map(|(label, value)| Some(compact_row(label, Some(value?), Vec::new()))),
        );
        if let Some(xp) = details.xp.as_value() {
            amount_row(
                &mut rows,
                "Experience",
                xp.value.as_value(),
                xp.max.as_value(),
            );
        }
    }
    if let Some(resources) = system.and_then(|system| system.resources.as_value()) {
        if let Some(hero) = resources.hero_points.as_value() {
            amount_row(
                &mut rows,
                "Hero Points",
                hero.value.as_value(),
                hero.max.as_value(),
            );
        }
        for (label, resource) in [
            ("Focus Points", resources.focus.as_value()),
            ("Resolve", resources.resolve.as_value()),
            (
                "Infused Reagents",
                resources
                    .crafting
                    .as_value()
                    .and_then(|craft| craft.infused_reagents.as_value()),
            ),
        ] {
            if let Some(resource) = resource {
                amount_row(&mut rows, label, resource.value.as_value(), None);
            }
        }
    }
    rows
}

pub(super) fn published_profile(actor: &ActorPresentationView) -> Vec<SheetRowView> {
    let mut rows = Vec::new();
    if let Some(size) = &actor.size.value {
        rows.push(compact_row("Size", Some(size.label.clone()), Vec::new()));
    }
    if let Some(languages) = actor
        .languages
        .value
        .as_ref()
        .filter(|list| !list.is_empty())
    {
        rows.push(compact_row(
            "Languages",
            Some(
                languages
                    .iter()
                    .map(|language| language.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            Vec::new(),
        ));
    }
    append_text(&mut rows, "Language details", &actor.language_details);
    rows
}

pub(super) fn biography(
    record: &atlas_domain::RecordKey,
    content: &[PreparedContentFieldView],
    fingerprint: &str,
) -> Vec<SheetRowView> {
    content
        .iter()
        .filter_map(|field| {
            if &field.locator.record != record || !field.locator.owners.is_empty() {
                return None;
            }
            let label = match field
                .locator
                .field
                .strip_prefix("/system/details/biography/")?
            {
                "appearance" => "Appearance",
                "backstory" => "Backstory",
                "campaignNotes" => "Campaign notes",
                "allies" => "Allies",
                "enemies" => "Enemies",
                "organizations" => "Organizations",
                "birthPlace" => "Birthplace",
                "attitude" => "Attitude",
                "beliefs" => "Beliefs",
                "likes" => "Likes",
                "dislikes" => "Dislikes",
                "catchphrases" => "Catchphrases",
                _ => return None,
            };
            let readable = match &field.body {
                PreparedFieldBodyView::Html { html, controls, .. } => {
                    !html.trim().is_empty() || !controls.is_empty()
                }
                PreparedFieldBodyView::Plain { text } => !text.trim().is_empty(),
                _ => false,
            };
            if !readable {
                return None;
            }
            let mut entry = row(label, Vec::new());
            let mut navigation =
                crate::definitions::record_navigation(record.clone(), Vec::new(), fingerprint);
            navigation.field = Some(field.locator.field.clone());
            entry.navigation = Some(navigation);
            Some(entry)
        })
        .collect()
}

pub(super) fn defenses(actor: &ActorPresentationView) -> Vec<SheetRowView> {
    let mut rows = Vec::new();
    for (label, entries) in [
        ("Immunities", &actor.immunities),
        ("Weaknesses", &actor.weaknesses),
        ("Resistances", &actor.resistances),
    ] {
        if let Some(defense) = defense_row(label, entries) {
            rows.push(defense);
        }
    }
    for (label, value) in [
        ("Hardness", &actor.hardness),
        ("Ritual DC", &actor.ritual_difficulty_class),
    ] {
        if let Some(value) = number_text(value) {
            rows.push(compact_row(label, Some(value), Vec::new()));
        }
    }
    for (label, value) in [
        ("Perception details", &actor.perception_details),
        ("Armor Class notes", &actor.defense_notes.armor_class),
        ("Hit Point notes", &actor.defense_notes.hit_points),
        ("Save notes", &actor.defense_notes.all_saves),
        ("Fortitude notes", &actor.defense_notes.fortitude),
        ("Reflex notes", &actor.defense_notes.reflex),
        ("Will notes", &actor.defense_notes.will),
    ] {
        append_text(&mut rows, label, value);
    }
    let senses: Vec<_> = actor
        .senses
        .value
        .iter()
        .flatten()
        .filter_map(|sense| {
            let name = sense.sense.value.as_ref()?.label.clone();
            let mut facts = Vec::new();
            add_facts(
                &mut facts,
                [
                    ("Acuity", sense.acuity.value.clone()),
                    (
                        "Range",
                        number_text(&sense.range_feet).map(|feet| format!("{feet} ft.")),
                    ),
                ],
            );
            Some(row(name, facts))
        })
        .collect();
    rows.extend(senses);
    rows
}

pub(super) fn movement(actor: &ActorPresentationView) -> Vec<SheetRowView> {
    let land = actor
        .land_speed
        .value
        .as_ref()
        .map(|feet| format!("{feet} ft."));
    let mut facts = Vec::new();
    if let Some(land) = &land {
        facts.push(fact_value("Land", land));
    }
    facts.extend(actor.movement.value.iter().flatten().filter_map(|speed| {
        let label = speed.movement_type.value.as_deref()?;
        let value = speed.feet.value.as_ref()?;
        Some(fact_value(sentence_case(label), format!("{value} ft.")))
    }));
    let mut rows = Vec::new();
    if !facts.is_empty() {
        rows.push(compact_row("Speed", land, facts));
    }
    append_text(&mut rows, "Movement details", &actor.movement_details);
    rows
}

fn defense_row(label: &str, entries: &FactView<Vec<IwrEntryView>>) -> Option<SheetRowView> {
    let facts: Vec<_> = entries
        .value
        .iter()
        .flatten()
        .filter_map(|entry| {
            let name = sentence_case(&entry.damage_type.value.as_ref()?.label);
            let mut value = name.clone();
            if let Some(amount) = &entry.magnitude.value {
                value.push_str(&format!(" {amount}"));
            }
            for (qualifier, values) in [
                ("except", &entry.exceptions),
                ("double against", &entry.double_against),
            ] {
                if let Some(values) = values.value.as_ref().filter(|values| !values.is_empty()) {
                    value.push_str(&format!(" ({qualifier} {})", values.join(", ")));
                }
            }
            Some(fact_value(name, value))
        })
        .collect();
    if facts.is_empty() {
        return None;
    }
    let summary = facts
        .iter()
        .map(|fact| fact.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Some(compact_row(label, Some(summary), facts))
}

fn amount_row(
    rows: &mut Vec<SheetRowView>,
    label: &str,
    value: Option<&serde_json::Number>,
    max: Option<&serde_json::Number>,
) {
    let summary = match (value, max) {
        (Some(value), Some(max)) => format!("{value} / {max}"),
        (Some(value), None) => value.to_string(),
        (None, Some(max)) => format!("Maximum {max}"),
        (None, None) => return,
    };
    rows.push(compact_row(label, Some(summary), Vec::new()));
}

fn append_text(rows: &mut Vec<SheetRowView>, label: &str, value: &FactView<String>) {
    if let Some(value) = value
        .value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        rows.push(compact_row(label, Some(value.to_owned()), Vec::new()));
    }
}

fn number_text(fact: &NumberFactView) -> Option<String> {
    fact.value.as_ref().map(ToString::to_string)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use atlas_foundry_model::{
        FoundryDocumentSource, SourceContext, admit_document_source, generated::ActorSourcePF2e,
    };
    use atlas_search::test_support::{
        FixtureArtifact, ReferencePreparation, hash, input, open_input_fixture, record,
        reference_inventory_identity,
    };
    use serde_json::{Value, json};

    use super::*;

    fn character(value: &Value) -> Box<CharacterSource> {
        let source = admit_document_source(
            "Actor",
            SourceContext::new("paizo-pregens:fixture", "fixture.json", ""),
            &serde_json::to_vec(value).unwrap(),
        )
        .unwrap()
        .model
        .unwrap();
        let FoundryDocumentSource::Actor(source) = source else {
            panic!("actor")
        };
        let ActorSourcePF2e::CharacterSource(character) = *source else {
            panic!("character")
        };
        character
    }

    fn group_rows<'a>(
        groups: &'a [(SheetSectionKind, SheetGroupView)],
        section: SheetSectionKind,
        label: &str,
    ) -> &'a [SheetRowView] {
        groups
            .iter()
            .find(|(kind, group)| *kind == section && group.label == label)
            .map_or(&[], |(_, group)| &group.rows)
    }

    fn row_values(rows: &[SheetRowView]) -> Vec<(&str, Option<&str>)> {
        rows.iter()
            .map(|row| (row.label.as_str(), row.summary_value.as_deref()))
            .collect()
    }

    fn formula_fixture(
        items: impl IntoIterator<Item = (&'static str, Value)>,
    ) -> (AtlasRetrievalService, FixtureArtifact) {
        let mut fixture = input(
            items
                .into_iter()
                .map(|(pack, item)| record(pack, "Item", item))
                .collect(),
            false,
        );
        let (expected_entry_count, entry_keys_sha256) =
            reference_inventory_identity(std::iter::empty()).unwrap();
        fixture.context.reference_preparation = Some(ReferencePreparation {
            source_package: Some("pf2e".into()),
            pack_systems: [("sf-equipment".into(), Some("sf2e".into()))].into(),
            recipe: "test/v1".into(),
            input_hash: hash(b"character-formula-test"),
            coverage: atlas_search::ReferenceCoverage::Complete,
            expected_entry_count,
            entry_keys_sha256,
        });
        open_input_fixture(fixture).unwrap()
    }

    #[test]
    fn authored_formulas_keep_distinct_occurrences_and_open_only_checked_physical_roots() {
        let (retrieval, _artifact) = formula_fixture([
            (
                "equipment-srd",
                json!({"_id":"formulaSnare0001","name":"Snare formula","type":"consumable"}),
            ),
            (
                "equipment-srd",
                json!({"_id":"unrelatedFeat001","name":"Unrelated feat","type":"feat"}),
            ),
            (
                "sf-equipment",
                json!({"_id":"unrelatedTech001","name":"Unrelated tech","type":"consumable"}),
            ),
        ]);
        let actor = character(&json!({
            "name":"Formula keeper","type":"character","system":{"crafting":{"formulas":[
                {"uuid":"Compendium.pf2e.equipment-srd.Item.formulaSnare0001","deletable":true},
                {"uuid":"Compendium.pf2e.equipment-srd.Item.formulaSnare0001"},
                {"uuid":"Compendium.pf2e.equipment-srd.Item.unrelatedFeat001"},
                {"uuid":"Actor.PrivateOwner0001.Item.PrivateCraft0001"},
                {"uuid":"Compendium.pf2e.feats-srd.Item.formulaSnare0001"},
                {"uuid":"Compendium.pf2e.sf-equipment.Item.unrelatedTech001"},
                {"uuid":"Compendium.pf2e.equipment-srd.Item.Snare formula"}
            ]}}
        }));
        let groups = authored_groups(&actor, Some(&retrieval)).unwrap();
        let rows = group_rows(&groups, SheetSectionKind::Inventory, "Known formulas");
        assert_eq!(
            row_values(rows),
            [
                ("Snare formula", None),
                ("Snare formula", None),
                ("Formula 3", Some("Reference unavailable")),
                ("Formula 4", Some("Reference unavailable")),
                ("Formula 5", Some("Reference unavailable")),
                ("Formula 6", Some("Reference unavailable")),
                ("Formula 7", Some("Reference unavailable")),
            ]
        );
        assert!(rows[..2].iter().all(|row| {
            row.navigation.as_ref().is_some_and(|navigation| {
                navigation.record_key == "equipment-srd:formulaSnare0001"
                    && navigation.owners.is_empty()
            })
        }));
        assert!(rows[2..].iter().all(|row| row.navigation.is_none()));
        let rendered = serde_json::to_string(rows).unwrap();
        assert!(!rendered.contains("Private"));
        assert!(!rendered.contains("Unrelated"));
        assert!(!rendered.contains("deletable"));
    }

    #[test]
    fn authored_attack_overrides_initiative_and_boosts_have_player_labels() {
        let actor = character(&json!({
            "name":"Marksman","type":"character","system":{
                "proficiencies":{"attacks":{"weapon-group-firearm":{"rank":2,"custom":true},"simple":{"rank":1}}},
                "initiative":{"statistic":"stealth"},
                "build":{"attributes":{"boosts":{"1":["con","dex","str","cha"],"5":["wis","int"]}}}
            }
        }));
        let groups = authored_groups(&actor, None).unwrap();
        let proficiencies = row_values(group_rows(
            &groups,
            SheetSectionKind::Proficiencies,
            "Other proficiencies",
        ));
        assert!(proficiencies.contains(&("Firearm group", Some("Expert"))));
        assert!(proficiencies.contains(&("Simple weapons", Some("Trained"))));
        assert_eq!(
            row_values(group_rows(&groups, SheetSectionKind::Stats, "Initiative")),
            [("Statistic", Some("Stealth"))]
        );
        assert_eq!(
            row_values(group_rows(
                &groups,
                SheetSectionKind::Progression,
                "Ability boosts"
            )),
            [
                (
                    "Level 1 boosts",
                    Some("Constitution, Dexterity, Strength, Charisma")
                ),
                ("Level 5 boosts", Some("Wisdom, Intelligence")),
            ]
        );
    }

    #[test]
    fn pinned_takemiru_and_booker_kaar_keep_authored_sheet_facts() {
        let Some(root) = std::env::var_os("ATLAS_PF2E_SOURCE") else {
            return;
        };
        let packs = Path::new(&root).join("packs/pf2e");
        let read = |path: &str| -> Value {
            serde_json::from_slice(&std::fs::read(packs.join(path)).unwrap()).unwrap()
        };
        let formulas = [
            ("alarm-snare", "Alarm Snare", "AFX1V0Go9DqPWBlN"),
            ("biting-snare", "Biting Snare", "9EZb1hmSKOGrU4Cf"),
            ("hobbling-snare", "Hobbling Snare", "0lhh2l4kh3QrwYH9"),
            ("spike-snare", "Spike Snare", "3V2U720YhW2nyGVx"),
            (
                "stalker-bane-snare",
                "Stalker Bane Snare",
                "s9dtRS2SRTqzGdOF",
            ),
            ("trip-snare", "Trip Snare", "SWqzv0hYCIczICeR"),
            ("warning-snare", "Warning Snare", "XU8u9F3uoesGDjgM"),
        ];
        let (retrieval, _artifact) = formula_fixture(
            formulas
                .iter()
                .map(|(slug, _, _)| ("equipment-srd", read(&format!("equipment/{slug}.json")))),
        );
        let takemiru = character(&read("paizo-pregens/dinner-at-lionlodge/takemiru.json"));
        let groups = authored_groups(&takemiru, Some(&retrieval)).unwrap();
        let rows = group_rows(&groups, SheetSectionKind::Inventory, "Known formulas");
        assert_eq!(rows.len(), formulas.len());
        for (_, name, id) in formulas {
            assert!(rows.iter().any(|row| row.label == name
                && row.navigation.as_ref().is_some_and(|navigation| {
                    navigation.record_key == format!("equipment-srd:{id}")
                })));
        }
        assert!(!serde_json::to_string(rows).unwrap().contains("deletable"));

        let booker_kaar = character(&read("paizo-pregens/head-shot-the-rot/booker-kaar.json"));
        let groups = authored_groups(&booker_kaar, None).unwrap();
        assert!(
            row_values(group_rows(
                &groups,
                SheetSectionKind::Proficiencies,
                "Other proficiencies",
            ))
            .contains(&("Firearm group", Some("Expert")))
        );
        assert_eq!(
            row_values(group_rows(&groups, SheetSectionKind::Stats, "Initiative")),
            [("Statistic", Some("Perception"))]
        );
    }

    #[test]
    fn all_pinned_levelled_boosts_match_the_authored_choices() {
        let Some(root) = std::env::var_os("ATLAS_PF2E_SOURCE") else {
            return;
        };
        fn visit(path: &Path, counts: &mut (usize, usize)) {
            for entry in std::fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    visit(&path, counts);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "json") {
                    continue;
                }
                let raw: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                if raw["type"] != "character" {
                    continue;
                }
                let actor = character(&raw);
                let groups = authored_groups(&actor, None).unwrap();
                let actual = group_rows(&groups, SheetSectionKind::Progression, "Ability boosts");
                let mut expected = Vec::new();
                for level in ["1", "5", "10", "15", "20"] {
                    let Some(choices) = raw["system"]["build"]["attributes"]["boosts"][level]
                        .as_array()
                        .filter(|choices| !choices.is_empty())
                    else {
                        continue;
                    };
                    let choices = choices
                        .iter()
                        .map(|choice| match choice.as_str().unwrap() {
                            "str" => "Strength",
                            "dex" => "Dexterity",
                            "con" => "Constitution",
                            "int" => "Intelligence",
                            "wis" => "Wisdom",
                            "cha" => "Charisma",
                            other => panic!("unexpected ability in {}: {other}", path.display()),
                        })
                        .collect::<Vec<_>>();
                    expected.push((format!("Level {level} boosts"), Some(choices.join(", "))));
                }
                assert_eq!(
                    row_values(actual),
                    expected
                        .iter()
                        .map(|(label, value)| (label.as_str(), value.as_deref()))
                        .collect::<Vec<_>>(),
                    "{}",
                    path.display()
                );
                counts.0 += 1;
                counts.1 += expected.len();
            }
        }
        let mut counts = (0, 0);
        visit(
            &Path::new(&root).join("packs/pf2e/paizo-pregens"),
            &mut counts,
        );
        assert!(counts.0 > 0);
        assert!(counts.1 > counts.0);
        eprintln!(
            "checked {} levelled boost groups across {} pinned pregens",
            counts.1, counts.0
        );
    }
}
