use super::*;
use crate::{
    definitions::{HelpContext, record_navigation},
    presentation::{attribute_label, source_token},
};
use atlas_app_model::{ReferenceDestinationView, ReferenceHelpView};
use atlas_domain::{DefinitionKey, DefinitionNamespace};
use checks::{AttributeValue, Checks, SAVES, SKILLS, ability_modifier_fact};

fn identity(
    sheet: &PathbuilderSheet,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<SheetGroupView> {
    let mut rows = Vec::new();
    for (label, field, source_type) in [
        ("Ancestry", &sheet.ancestry, "ancestry"),
        ("Heritage", &sheet.heritage, "heritage"),
        ("Class", &sheet.class, "class"),
        ("Background", &sheet.background, "background"),
    ] {
        let Some(name) = value(field)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        let key = retrieval
            .map(|retrieval| {
                unique_pf2e_record(retrieval, name, |record| {
                    record
                        .source_type
                        .as_value()
                        .is_some_and(|kind| kind == source_type)
                })
            })
            .transpose()?
            .flatten();
        rows.push(profile_item(label, name, key, retrieval));
    }
    Ok(group("Character details", rows))
}

fn profile_item(
    label: &str,
    name: &str,
    record_key: Option<RecordKey>,
    retrieval: Option<&AtlasRetrievalService>,
) -> SheetRowView {
    let mut row = compact_row(label, Some(name.to_owned()), Vec::new());
    row.summary_help = record_key
        .zip(retrieval)
        .map(|(key, retrieval)| ReferenceHelpView {
            definition_key: None,
            destination: ReferenceDestinationView::Record {
                navigation: record_navigation(key, vec![], retrieval.source_fingerprint()).into(),
            },
        });
    row
}

pub(super) fn key_ability(
    ability: Option<&str>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Option<SheetRowView>> {
    let Some(ability) = ability.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let mut row = compact_row(
        "Key ability",
        Some(attribute_label(ability).to_owned()),
        Vec::new(),
    );
    if let Some(retrieval) = retrieval
        && let Ok(key) = DefinitionKey::new(DefinitionNamespace::Ability, ability.to_owned())
    {
        row.summary_help = HelpContext::load(retrieval, [key.clone()].into())?.help(&key);
    }
    Ok(Some(row))
}

#[derive(Clone)]
struct Identity {
    details: SheetGroupView,
    key_ability: Option<SheetRowView>,
    languages: Option<SheetRowView>,
    resistances: Option<SheetRowView>,
    biography: Vec<SheetRowView>,
}

impl Identity {
    fn read(
        sheet: &PathbuilderSheet,
        retrieval: Option<&AtlasRetrievalService>,
    ) -> AppServiceResult<Self> {
        let languages = values(&sheet.languages)
            .filter(|language| !language.trim().eq_ignore_ascii_case("None selected"))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let row = |label, value: Option<String>| {
            value
                .filter(|s| !s.is_empty())
                .map(|v| compact_row(label, Some(v), Vec::new()))
        };
        Ok(Self {
            details: identity(sheet, retrieval)?,
            key_ability: key_ability(value(&sheet.key_ability).map(String::as_str), retrieval)?,
            languages: row("Languages", Some(languages)),
            resistances: row("Resistances", text_list(&sheet.resistances)),
            biography: [
                (
                    "Size",
                    shown(&sheet.size_name).or_else(|| shown(&sheet.size)),
                ),
                ("Age", biography(&sheet.age)),
                ("Gender", biography(&sheet.gender)),
                ("Deity", biography(&sheet.deity)),
            ]
            .into_iter()
            .filter_map(|(label, v)| row(label, v))
            .collect(),
        })
    }
    fn into_context(mut self) -> Vec<SheetGroupView> {
        self.details.rows.extend(self.key_ability);
        let rows = self
            .languages
            .into_iter()
            .chain(self.resistances)
            .chain(self.biography)
            .collect();
        vec![self.details, group("Background & details", rows)]
    }
}

pub(super) fn identity_context(
    sheet: &PathbuilderSheet,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    Ok(Identity::read(sheet, retrieval)?.into_context())
}

pub(super) fn statistics_context(sheet: &PathbuilderSheet) -> Vec<SheetGroupView> {
    statistics(sheet).into_context()
}

#[derive(Default)]
pub(super) struct ImportChecks {
    pub(super) scores: [Option<i64>; 6],
    pub(super) hp: Option<normalize::ImportHitPointInputs>,
    pub(super) armor_class: Option<i64>,
    pub(super) save_ranks: [Option<i64>; SAVES.len()],
    pub(super) nonstandard_skills: [Option<i64>; SKILLS.len()],
    pub(super) nonstandard_saves: [Option<i64>; SAVES.len()],
    pub(super) nonstandard_lore: HashMap<String, i64>,
    pub(super) bonuses: BTreeMap<String, Vec<SheetFactView>>,
}

pub(super) fn import_checks(
    sheet: &PathbuilderSheet,
    normalized: &normalize::NormalizedImport,
) -> ImportChecks {
    let ranks = value(&sheet.proficiencies);
    let nonstandard_rank = |key| {
        ranks
            .and_then(|ranks| value(ranks.get(key)?))
            .copied()
            .filter(|rank| !matches!(rank, 0 | 2 | 4 | 6 | 8))
    };
    ImportChecks {
        scores: ability_scores(sheet),
        hp: value(&sheet.attributes).map(|_| normalized.hp),
        armor_class: normalized.armor_class,
        save_ranks: normalized.save_ranks,
        nonstandard_skills: SKILLS.map(|(key, _, _)| nonstandard_rank(key)),
        nonstandard_saves: SAVES.map(|(key, _, _)| nonstandard_rank(key)),
        nonstandard_lore: crate::pathbuilder_sheet::indexed_values(&sheet.lores)
            .filter(|(_, (_, rank))| !matches!(rank, 0 | 2 | 4 | 6 | 8))
            .map(|(index, (_, rank))| (format!("lore-{index}"), *rank))
            .collect(),
        bonuses: value(&sheet.mods)
            .into_iter()
            .flatten()
            .map(|(label, bonuses)| (label.clone(), bonus_facts(value(bonuses))))
            .collect(),
    }
}

pub(super) fn import_profile_extras(
    sheet: &PathbuilderSheet,
    actor: &atlas_foundry_model::generated::CharacterSource,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<SheetRowView>> {
    let mut profile = Vec::new();
    let details = actor
        .system
        .as_value()
        .and_then(|system| system.details.as_value());
    if details
        .and_then(|details| details.keyability.as_value()?.value.as_value())
        .is_none()
    {
        profile.extend(key_ability(
            value(&sheet.key_ability).map(String::as_str),
            retrieval,
        )?);
    }
    let languages = prepared_languages(
        details
            .and_then(|details| details.languages.as_value()?.value.as_value())
            .map(Vec::as_slice)
            .unwrap_or_default(),
        values(&sheet.languages),
    );
    if !languages.is_empty() {
        profile.push(compact_row(
            "Languages",
            Some(languages.join(", ")),
            Vec::new(),
        ));
    }
    if let Some(size) = shown(&sheet.size_name)
        .or_else(|| shown(&sheet.size))
        .filter(|size| !size.is_empty())
    {
        profile.push(compact_row("Size", Some(size), Vec::new()));
    }
    Ok(profile)
}

fn ability_scores(sheet: &PathbuilderSheet) -> [Option<i64>; 6] {
    value(&sheet.abilities).map_or([None; 6], |a| {
        [&a.str, &a.dex, &a.con, &a.int, &a.wis, &a.cha].map(|score| value(score).copied())
    })
}

fn prepared_languages<'a>(
    known: &[atlas_foundry_model::generated::Language],
    raw: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let mut unused: Vec<_> = known.iter().map(Some).collect();
    let mut labels = Vec::new();
    for label in raw.filter(|label| !label.trim().eq_ignore_ascii_case("None selected")) {
        if let Some(language) = normalize::language(label) {
            // Matching source spelling is display evidence for the same modeled value.
            if let Some(slot) = unused.iter_mut().find(|slot| **slot == Some(&language)) {
                *slot = None;
                labels.push(label.clone());
            }
        } else {
            labels.push(label.clone());
        }
    }
    labels.extend(
        unused
            .into_iter()
            .flatten()
            .filter_map(source_token)
            .map(|id| sentence_case(&id.replace('-', " "))),
    );
    labels
}

pub(super) fn import_defenses(sheet: &PathbuilderSheet) -> Vec<SheetRowView> {
    let mut rows: Vec<_> = armor_class(sheet).into_iter().collect();
    if let Some(resistances) = text_list(&sheet.resistances) {
        rows.push(compact_row("Resistances", Some(resistances), Vec::new()));
    }
    rows
}

fn defenses(sheet: &PathbuilderSheet, hp: Option<SheetRowView>) -> Vec<SheetRowView> {
    armor_class(sheet)
        .into_iter()
        .chain(hp.filter(|_| value(&sheet.attributes).is_some()))
        .chain(import_movement(sheet))
        .collect()
}

fn armor_class(sheet: &PathbuilderSheet) -> Option<SheetRowView> {
    let ac = value(&sheet.ac_total)?;
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            ("Total", shown(&ac.ac_total)),
            ("Proficiency", signed(&ac.ac_prof_bonus)),
            ("Ability", signed(&ac.ac_ability_bonus)),
            ("Item", signed(&ac.ac_item_bonus)),
            ("Shield bonus", signed(&ac.shield_bonus)),
        ],
    );
    let mut row = compact_row("AC", shown(&ac.ac_total), facts);
    row.kind = Some(SheetRowKind::ArmorClass);
    Some(row)
}

pub(super) fn import_movement(sheet: &PathbuilderSheet) -> Option<SheetRowView> {
    let attributes = value(&sheet.attributes)?;
    let total = value(&attributes.speed)
        .zip(value(&attributes.speed_bonus))
        .and_then(|(base, bonus)| base.checked_add(*bonus))
        .map(|speed| format!("{speed} ft."));
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            ("Total", total.clone()),
            (
                "Base",
                value(&attributes.speed).map(|speed| format!("{speed} ft.")),
            ),
            (
                "Bonus",
                value(&attributes.speed_bonus).map(|bonus| format!("{bonus:+} ft.")),
            ),
        ],
    );
    (!facts.is_empty()).then(|| compact_row("Speed", total, facts))
}

pub(super) fn hp_row(
    parts: normalize::ImportHitPointInputs,
    max_hp: Option<i64>,
    constitution: Option<i64>,
) -> SheetRowView {
    let total = max_hp.map_or_else(|| "Unavailable".into(), |hp| hp.to_string());
    let mut facts = vec![fact_value("Max HP", &total)];
    add_facts(
        &mut facts,
        [
            ("Ancestry", parts.ancestry.map(|value| value.to_string())),
            (
                "Class per level",
                parts.class_per_level.map(|value| value.to_string()),
            ),
            (
                "Constitution per level",
                constitution.map(|value| format!("{value:+}")),
            ),
            ("Bonus", parts.bonus.map(|value| format!("{value:+}"))),
            (
                "Bonus per level",
                parts.bonus_per_level.map(|value| format!("{value:+}")),
            ),
        ],
    );
    let mut row = compact_row("Max HP", Some(total), facts);
    row.kind = Some(SheetRowKind::MaximumHitPoints);
    row
}

pub(super) fn exported_attributes(sheet: &PathbuilderSheet) -> [AttributeValue; 6] {
    ability_scores(sheet).map(|score| AttributeValue {
        score,
        modifier: score.and_then(preparation::score_modifier),
    })
}

fn statistics(sheet: &PathbuilderSheet) -> Checks {
    let attributes = exported_attributes(sheet);
    let hp = normalize::hit_point_inputs(sheet).map(|parts| {
        hp_row(
            parts,
            preparation::imported_max_hp(sheet),
            attributes[2].modifier,
        )
    });
    let ExportedChecks {
        skills,
        saves,
        lores,
        bonuses,
    } = exported_checks(sheet, attributes.map(|ability| ability.modifier));
    Checks {
        attributes,
        defenses: defenses(sheet, hp),
        saves: SAVES
            .into_iter()
            .zip(saves)
            .filter_map(|((_, label, ability), saved)| Some(saved?.to_row(label, ability)))
            .collect(),
        skills: std::array::from_fn(|index| {
            let (_, label, ability) = SKILLS[index];
            skills[index]
                .as_ref()
                .map(|check| check.to_row(label, ability))
        }),
        lores: lores
            .into_iter()
            .map(|(name, check)| check.to_row(&lore_label(name), 3))
            .collect(),
        bonuses: bonuses
            .into_iter()
            .map(|(label, bonuses)| row(label, bonuses.into_iter().map(bonus_fact).collect()))
            .collect(),
    }
}

pub(super) struct ExportedChecks<'a> {
    pub(super) skills: [Option<ExportedCheck<'a>>; SKILLS.len()],
    pub(super) saves: [Option<ExportedCheck<'a>>; SAVES.len()],
    pub(super) lores: Vec<(&'a str, ExportedCheck<'a>)>,
    pub(super) bonuses: BTreeMap<&'a str, Vec<(&'a str, i64)>>,
}

pub(super) fn exported_checks(
    sheet: &PathbuilderSheet,
    modifiers: [Option<i64>; 6],
) -> ExportedChecks<'_> {
    let mut labels = std::collections::HashSet::new();
    let ranks = value(&sheet.proficiencies);
    let mods = value(&sheet.mods);
    let facts = |label: &str, ability: usize, rank| {
        let modifier = modifiers[ability];
        let (proficiency, base) =
            preparation::check_components(Some(sheet.level), rank, modifier, false);
        let bonuses =
            known_bonuses(mods.and_then(|mods| mods.get(label)).and_then(value)).collect();
        ExportedCheck {
            rank,
            modifier,
            proficiency,
            base,
            bonuses,
        }
    };
    let mut prepare = |(key, label, ability): (&str, &str, usize)| {
        let rank = ranks
            .and_then(|ranks| ranks.get(key))
            .and_then(value)
            .copied();
        let entry = facts(label, ability, rank);
        if rank.is_none() && entry.modifier.is_none() && entry.bonuses.is_empty() {
            return None;
        }
        labels.insert(label.to_owned());
        Some(entry)
    };
    let skills = SKILLS.map(&mut prepare);
    let saves = SAVES.map(prepare);
    let lores = values(&sheet.lores)
        .map(|(name, rank)| {
            let label = lore_label(name);
            let check = facts(&label, 3, Some(*rank));
            labels.insert(label);
            (name.as_str(), check)
        })
        .collect();
    let bonuses = mods
        .into_iter()
        .flatten()
        .filter(|(label, _)| !labels.contains(*label))
        .map(|(label, bonuses)| (label.as_str(), known_bonuses(value(bonuses)).collect()))
        .collect();
    ExportedChecks {
        skills,
        saves,
        lores,
        bonuses,
    }
}

pub(super) fn lore_label(name: &str) -> String {
    if name.trim().is_empty() {
        "Unnamed Lore".into()
    } else {
        format!("{name} Lore")
    }
}

pub(super) fn proficiencies(sheet: &PathbuilderSheet) -> Vec<SheetGroupView> {
    let mut rows: Vec<_> = other_proficiency_ranks(sheet)
        .map(|(key, score)| compact_row(proficiency_label(key), Some(rank(score)), Vec::new()))
        .collect();
    for (label, entries) in value(&sheet.specific_proficiencies).into_iter().flatten() {
        if let Some(entries) = text_list(entries) {
            rows.push(row(
                proficiency_label(label),
                vec![fact_value("Specific proficiencies", entries)],
            ));
        }
    }
    rows.sort_by_cached_key(|row| normalize_record_name(&row.label));
    vec![typed_group(
        SheetGroupKind::Proficiencies,
        "Other proficiencies",
        rows,
    )]
}

pub(super) fn other_proficiency_ranks(
    sheet: &PathbuilderSheet,
) -> impl Iterator<Item = (&str, i64)> {
    value(&sheet.proficiencies)
        .into_iter()
        .flatten()
        .filter(|(key, _)| {
            !SKILLS
                .iter()
                .chain(&SAVES)
                .any(|(known, _, _)| known == *key)
        })
        .filter_map(|(key, score)| Some((key.as_str(), *value(score)?)))
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ExportedCheck<'a> {
    rank: Option<i64>,
    modifier: Option<i64>,
    proficiency: Option<i64>,
    base: Option<i64>,
    bonuses: Vec<(&'a str, i64)>,
}

impl ExportedCheck<'_> {
    fn to_row(&self, label: &str, ability: usize) -> SheetRowView {
        let mut facts = Vec::new();
        if let Some(base) = self.base {
            facts.push(role_fact(
                SheetFactRole::BaseModifier,
                "Base modifier",
                format!("{base:+}"),
            ));
        }
        if let Some(rank_value) = self.rank {
            facts.push(role_fact(SheetFactRole::Rank, "Rank", rank(rank_value)));
        } else if self.modifier.is_some() {
            facts.push(role_fact(SheetFactRole::Rank, "Rank", "Unavailable"));
        }
        if let Some(proficiency) = self.proficiency {
            facts.push(fact_value("Proficiency", format!("{proficiency:+}")));
        }
        if let Some(modifier) = self.modifier {
            facts.push(ability_modifier_fact(ability, modifier));
        }
        facts.extend(self.bonuses.iter().copied().map(bonus_fact));
        let summary = self
            .base
            .or(self.modifier)
            .map_or_else(|| "—".into(), |value| format!("{value:+}"));
        compact_row(label, Some(summary), facts)
    }
}

fn known_bonuses(
    bonuses: Option<&std::collections::BTreeMap<String, ImportedField<i64>>>,
) -> impl Iterator<Item = (&str, i64)> {
    bonuses
        .into_iter()
        .flatten()
        .filter_map(|(label, number)| Some((label.as_str(), *value(number)?)))
}

fn bonus_fact((label, number): (&str, i64)) -> SheetFactView {
    fact_value(label, format!("{number:+}"))
}

fn bonus_facts(
    bonuses: Option<&std::collections::BTreeMap<String, ImportedField<i64>>>,
) -> Vec<SheetFactView> {
    known_bonuses(bonuses).map(bonus_fact).collect()
}

fn biography(field: &ImportedField<String>) -> Option<String> {
    value(field)
        .filter(|value| !value.trim().eq_ignore_ascii_case("Not set"))
        .cloned()
}

pub(super) fn proficiency_label(key: &str) -> String {
    match key {
        "classDC" => "Class DC",
        "castingArcane" => "Arcane casting",
        "castingDivine" => "Divine casting",
        "castingOccult" => "Occult casting",
        "castingPrimal" => "Primal casting",
        "unarmored" => "Unarmored defense",
        "heavy" => "Heavy armor",
        "medium" => "Medium armor",
        "light" => "Light armor",
        "advanced" => "Advanced weapons",
        "martial" => "Martial weapons",
        "simple" => "Simple weapons",
        "unarmed" => "Unarmed attacks",
        "computers" => "Computers",
        "piloting" => "Piloting",
        _ => key,
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{
        SourcePresence,
        generated::{ItemSourcePF2e, Language},
    };
    use serde_json::json;

    #[test]
    fn profile_uses_typed_identity_and_languages_alongside_source_only_labels() {
        let json = json!({
            "build": {
                "name": "Atlas",
                "level": 4,
                "class": "Wizard",
                "age": "34",
                "languages": ["Common", "Clockwork Gloss"],
            },
        });
        let source = json.to_string();
        let sheet = read_sheet(&source).unwrap();
        let mut adapted = normalize::pathbuilder(&sheet, None, None).unwrap();
        let SourcePresence::Value(owned) = &mut adapted.actor.items else {
            panic!("normalized owned items");
        };
        let ItemSourcePF2e::ClassSource(class) = &mut owned[0] else {
            panic!("normalized class");
        };
        class.name = SourcePresence::Value("Sorcerer".into());
        let SourcePresence::Value(system) = &mut adapted.actor.system else {
            panic!("normalized system");
        };
        let SourcePresence::Value(details) = &mut system.details else {
            panic!("normalized details");
        };
        let SourcePresence::Value(age) = &mut details.age else {
            panic!("normalized age");
        };
        age.value = SourcePresence::Value("43".into());
        let SourcePresence::Value(languages) = &mut details.languages else {
            panic!("normalized languages");
        };
        languages.value = SourcePresence::Value(vec![Language::Dwarven]);
        let prepared =
            super::super::prepare_normalized_import(&sheet, &adapted, &source, None, None).unwrap();
        let summary = |label| {
            prepared
                .sections
                .iter()
                .filter(|section| section.kind == SheetSectionKind::Profile)
                .flat_map(|section| &section.groups)
                .flat_map(|group| &group.rows)
                .find(|row| row.label == label)
                .and_then(|row| row.summary_value.as_deref())
        };
        assert_eq!(summary("Class"), Some("Sorcerer"));
        assert_eq!(summary("Age"), Some("43"));
        assert_eq!(summary("Languages"), Some("Clockwork Gloss, Dwarven"));
        let cli = Identity::read(&sheet, None).unwrap();
        assert_eq!(cli.details.rows[0].summary_value.as_deref(), Some("Wizard"));
        assert_eq!(
            cli.languages.unwrap().summary_value.as_deref(),
            Some("Common, Clockwork Gloss")
        );
    }

    #[test]
    fn browser_lore_uses_typed_ranks_and_keeps_nonstandard_ranks_in_evidence() {
        let json = json!({
            "build": {
                "name": "Atlas", "level": 4, "abilities": {"int": 14},
                "lores": [["Archives", 2], null, ["Workshop", 3]],
            },
        });
        let source = json.to_string();
        let sheet = read_sheet(&source).unwrap();
        let mut adapted = normalize::pathbuilder(&sheet, None, None).unwrap();
        let SourcePresence::Value(owned) = &mut adapted.actor.items else {
            panic!("normalized owned items");
        };
        let ItemSourcePF2e::LoreSource(lore) = &mut owned[0] else {
            panic!("normalized Lore");
        };
        let SourcePresence::Value(system) = &mut lore.system else {
            panic!("normalized Lore system");
        };
        let SourcePresence::Value(proficient) = &mut system.proficient else {
            panic!("normalized Lore rank");
        };
        proficient.value = SourcePresence::Value(3.into());

        let sheet_view =
            super::super::prepare_normalized_import(&sheet, &adapted, &source, None, None).unwrap();
        let prepared = &sheet_view
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|group| group.label == "Lore")
            .unwrap()
            .rows;
        assert_eq!(prepared[0].label, "Archives Lore");
        assert_eq!(prepared[0].occurrence_id.as_deref(), Some("lore-0"));
        assert_eq!(prepared[0].summary_value.as_deref(), Some("+12"));
        assert!(
            prepared[0]
                .facts
                .iter()
                .any(|fact| fact.label == "Rank" && fact.value == "Master")
        );
        assert_eq!(prepared[1].occurrence_id.as_deref(), Some("lore-2"));
        assert!(
            prepared[1]
                .facts
                .iter()
                .any(|fact| fact.label == "Rank" && fact.value == "Imported rank 3")
        );
        let cli = statistics(&sheet).lores;
        assert_eq!(cli[0].summary_value.as_deref(), Some("+8"));
    }
}

#[cfg(test)]
mod duplicate_lore_tests {
    use super::*;

    #[test]
    fn duplicate_lore_preserves_one_reported_bonus_and_its_raw_cli_values() {
        let source = serde_json::json!({
            "build": {"name":"Atlas","level":4,"abilities":{"int":14},
                "lores":[["Archives",2],["Archives",4]],
                "mods":{"Archives Lore":{"Item bonus":1}}}
        })
        .to_string();
        let sheet = read_sheet(&source).unwrap();
        let prepared = super::super::prepare_import(&sheet, &source, None, None).unwrap();
        let lore = prepared
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|group| group.label == "Lore")
            .unwrap();
        assert_eq!(lore.rows.len(), 2);
        assert_ne!(lore.rows[0].occurrence_id, lore.rows[1].occurrence_id);
        assert!(
            lore.rows
                .iter()
                .all(|row| { row.facts.iter().all(|fact| fact.label != "Item bonus") })
        );
        let group = prepared
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|group| group.label == "Pathbuilder reported modifiers")
            .unwrap();
        assert_eq!(group.rows.len(), 1);
        assert_eq!(group.rows[0].label, "Archives Lore");
        assert_eq!(group.rows[0].facts[0].label, "Item bonus");
        assert_eq!(group.rows[0].facts[0].value, "+1");
        assert!(group.rows[0].facts[0].role.is_none());
        let cli = statistics(&sheet).lores;
        assert_eq!(cli.len(), 2);
        assert!(cli.iter().all(|row| {
            row.facts
                .iter()
                .any(|fact| fact.label == "Item bonus" && fact.value == "+1")
        }));
    }
}
