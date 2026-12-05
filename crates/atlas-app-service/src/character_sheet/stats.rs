use super::*;
use crate::{
    definitions::{HelpContext, record_navigation},
    presentation::{attribute_label, source_token},
};
use atlas_app_model::{ReferenceDestinationView, ReferenceHelpView};
use atlas_domain::{DefinitionKey, DefinitionNamespace};
use atlas_foundry_model::generated::ItemSourcePF2e;
use checks::{AttributeValue, Checks, SAVES, SKILLS};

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

fn key_ability(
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

pub(super) fn project(
    sheet: &PathbuilderSheet,
    retrieval: Option<&AtlasRetrievalService>,
    layout: SheetLayout<'_>,
    output: &mut SheetGroups,
) -> AppServiceResult<()> {
    use atlas_app_model::CharacterSection::{
        Identity as IdentitySection, Statistics as StatsSection,
    };
    if layout.includes_sheet() {
        let identity = Identity::read(sheet, retrieval)?;
        let stats = statistics(sheet);
        if layout.selected(IdentitySection) {
            output
                .context
                .insert(IdentitySection, identity.clone().into_context());
        }
        if layout.selected(StatsSection) {
            output
                .context
                .insert(StatsSection, stats.clone().into_context());
        }
        let mut stats = stats;
        stats.defenses.extend(identity.resistances);
        let mut details = identity.details.rows;
        details.extend(identity.key_ability);
        details.extend(identity.languages);
        details.extend(identity.biography);
        output.sections.extend(stats.sheet(details));
    } else {
        if layout.selected(IdentitySection) {
            output.context.insert(
                IdentitySection,
                Identity::read(sheet, retrieval)?.into_context(),
            );
        }
        if layout.selected(StatsSection) {
            output
                .context
                .insert(StatsSection, statistics(sheet).into_context());
        }
    }
    Ok(())
}

pub(super) fn prepared_import(
    sheet: &PathbuilderSheet,
    retrieval: Option<&AtlasRetrievalService>,
    mechanics: &pregen::ActorMechanics,
    normalized: &normalize::NormalizedImport,
) -> AppServiceResult<[SheetSectionView; 2]> {
    let mut stats = import_statistics(sheet, Some((mechanics, normalized)));
    if let Some(resistances) = text_list(&sheet.resistances) {
        stats
            .defenses
            .push(compact_row("Resistances", Some(resistances), Vec::new()));
    }
    let profile = prepared_identity(sheet, normalized, retrieval)?;
    Ok(stats.sheet(profile))
}

fn prepared_identity(
    sheet: &PathbuilderSheet,
    normalized: &normalize::NormalizedImport,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<SheetRowView>> {
    let mut profile = Vec::new();
    for (label, id, raw) in [
        ("Ancestry", "ancestry", &sheet.ancestry),
        ("Heritage", "heritage", &sheet.heritage),
        ("Class", "class", &sheet.class),
        ("Background", "background", &sheet.background),
        ("Deity", "deity", &sheet.deity),
    ] {
        if let Some(occurrence) = normalized.occurrences.iter().find(|entry| entry.id == id) {
            profile.push(profile_item(
                label,
                imported_label(normalized, occurrence),
                occurrence.record_key.clone(),
                retrieval,
            ));
        } else if let Some(raw) = biography(raw).filter(|raw| !raw.trim().is_empty()) {
            profile.push(profile_item(label, &raw, None, retrieval));
        }
    }
    let details = normalized
        .actor
        .system
        .as_value()
        .and_then(|system| system.details.as_value());
    let ability = details
        .and_then(|details| details.keyability.as_value()?.value.as_value())
        .and_then(source_token);
    profile.extend(key_ability(
        ability
            .as_deref()
            .or_else(|| value(&sheet.key_ability).map(String::as_str)),
        retrieval,
    )?);
    let known_languages = details
        .and_then(|details| details.languages.as_value()?.value.as_value())
        .map(Vec::as_slice)
        .unwrap_or_default();
    let languages = prepared_languages(known_languages, values(&sheet.languages));
    let typed_age = details.and_then(|details| details.age.as_value()?.value.as_value());
    let typed_gender = details.and_then(|details| details.gender.as_value()?.value.as_value());
    for (label, text) in [
        (
            "Languages",
            (!languages.is_empty()).then(|| languages.join(", ")),
        ),
        (
            "Size",
            shown(&sheet.size_name).or_else(|| shown(&sheet.size)),
        ),
        ("Age", typed_age.cloned().or_else(|| biography(&sheet.age))),
        (
            "Gender",
            typed_gender.cloned().or_else(|| biography(&sheet.gender)),
        ),
    ] {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            profile.push(compact_row(label, Some(text), Vec::new()));
        }
    }
    Ok(profile)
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

fn statistics(sheet: &PathbuilderSheet) -> Checks {
    import_statistics(sheet, None)
}

fn import_statistics(
    sheet: &PathbuilderSheet,
    prepared: Option<(&pregen::ActorMechanics, &normalize::NormalizedImport)>,
) -> Checks {
    let mechanics = prepared.map(|(mechanics, _)| mechanics);
    let ability_values =
        value(&sheet.abilities).map_or([AttributeValue::default(); 6], |abilities| {
            let scores = [
                &abilities.str,
                &abilities.dex,
                &abilities.con,
                &abilities.int,
                &abilities.wis,
                &abilities.cha,
            ];
            std::array::from_fn(|index| {
                let score = value(scores[index]).copied();
                AttributeValue {
                    score,
                    modifier: mechanics.map_or_else(
                        || score.and_then(super::preparation::score_modifier),
                        |mechanics| mechanics.abilities[index],
                    ),
                }
            })
        });
    let mut vitals = Vec::new();
    if let Some(ac) = value(&sheet.ac_total) {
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
        vitals.push(compact_row("AC", shown(&ac.ac_total), facts));
    }
    if let Some(attributes) = value(&sheet.attributes) {
        let mut hp_facts = vec![fact_value(
            "Max HP",
            mechanics
                .map_or_else(
                    || super::preparation::imported_max_hp(sheet),
                    |mechanics| mechanics.status.max_hp.map(|hp| hp.value),
                )
                .map_or_else(|| "Unavailable".into(), |hp| hp.to_string()),
        )];
        add_facts(
            &mut hp_facts,
            [
                ("Ancestry", shown(&attributes.ancestry_hp)),
                ("Class per level", shown(&attributes.class_hp)),
                (
                    "Constitution per level",
                    ability_values[2]
                        .modifier
                        .map(|modifier| format!("{modifier:+}")),
                ),
                ("Bonus", signed(&attributes.bonus_hp)),
                ("Bonus per level", signed(&attributes.bonus_hp_per_level)),
            ],
        );
        vitals.push(compact_row(
            "Max HP",
            Some(hp_facts[0].value.clone()),
            hp_facts,
        ));
        let total_speed = value(&attributes.speed)
            .zip(value(&attributes.speed_bonus))
            .and_then(|(base, bonus)| base.checked_add(*bonus));
        let mut speed = Vec::new();
        add_facts(
            &mut speed,
            [
                ("Total", total_speed.map(|speed| format!("{speed} ft."))),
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
        if !speed.is_empty() {
            vitals.push(compact_row(
                "Speed",
                total_speed.map(|speed| format!("{speed} ft.")),
                speed,
            ));
        }
    }
    let mut labels = std::collections::HashSet::new();
    let ranks = value(&sheet.proficiencies);
    let level = mechanics.map_or(Some(sheet.level), |mechanics| mechanics.level);
    let mut prepare = |(key, label, ability): (&'static str, &'static str, usize),
                       prepared_rank| {
        let rank_value = ranks
            .and_then(|ranks| ranks.get(key))
            .and_then(value)
            .copied()
            .filter(|rank| mechanics.is_none() || !matches!(rank, 0 | 2 | 4 | 6 | 8));
        let rank_value = rank_value.or(prepared_rank);
        let entry = proficiency_row(
            sheet,
            label,
            level,
            rank_value,
            ability_values[ability].modifier,
        );
        if entry.facts.is_empty() {
            return None;
        }
        labels.insert(label.to_owned());
        Some(entry)
    };
    let skills = std::array::from_fn(|index| {
        prepare(
            SKILLS[index],
            mechanics
                .and_then(|m| m.skill_ranks[index])
                .and_then(|rank| rank.checked_mul(2)),
        )
    });
    let saves = SAVES
        .into_iter()
        .enumerate()
        .filter_map(|(index, def)| {
            prepare(
                def,
                mechanics
                    .and_then(|m| m.save_ranks[index])
                    .and_then(|rank| rank.checked_mul(2)),
            )
        })
        .collect();
    let lores: Vec<_> = if let Some((_, normalized)) = prepared {
        prepared_lores(sheet, normalized, level, ability_values[3].modifier)
    } else {
        values(&sheet.lores)
            .map(|(name, rank)| {
                let label = if name.trim().is_empty() {
                    "Unnamed Lore".into()
                } else {
                    format!("{name} Lore")
                };
                proficiency_row(
                    sheet,
                    &label,
                    level,
                    Some(*rank),
                    ability_values[3].modifier,
                )
            })
            .collect()
    };
    labels.extend(lores.iter().map(|row| row.label.clone()));
    let mut other_bonuses = Vec::new();
    for (label, bonuses) in value(&sheet.mods).into_iter().flatten() {
        if !labels.contains(label) {
            other_bonuses.push(row(label, bonus_facts(value(bonuses))));
        }
    }
    Checks {
        attributes: ability_values,
        defenses: vitals,
        saves,
        skills,
        lores,
        bonuses: other_bonuses,
    }
}

fn prepared_lores(
    sheet: &PathbuilderSheet,
    normalized: &normalize::NormalizedImport,
    level: Option<i64>,
    intelligence: Option<i64>,
) -> Vec<SheetRowView> {
    let unsupported_ranks: HashMap<_, _> = normalize::indexed_values(&sheet.lores)
        .filter_map(|(index, (_, rank))| {
            (!matches!(*rank, 0 | 2 | 4 | 6 | 8)).then_some((index, *rank))
        })
        .collect();
    normalized
        .occurrences
        .iter()
        .filter_map(|occurrence| {
            let ItemSourcePF2e::LoreSource(lore) = imported_item(normalized, occurrence)? else {
                return None;
            };
            let rank = lore
                .system
                .as_value()
                .and_then(|system| system.proficient.as_value()?.value.as_value()?.as_i64())
                .and_then(|rank| rank.checked_mul(2));
            let rank = rank.or_else(|| {
                // The original export keeps nonstandard values the typed source cannot express.
                let index = occurrence.id.strip_prefix("lore-")?.parse().ok()?;
                unsupported_ranks.get(&index).copied()
            });
            let mut row = proficiency_row(
                sheet,
                imported_label(normalized, occurrence),
                level,
                rank,
                intelligence,
            );
            row.occurrence_id = Some(occurrence.id.clone());
            Some(row)
        })
        .collect()
}

pub(super) fn proficiencies(sheet: &PathbuilderSheet) -> Vec<SheetGroupView> {
    let mut rows = Vec::new();
    for (key, score) in value(&sheet.proficiencies).into_iter().flatten() {
        if !SKILLS
            .iter()
            .chain(&SAVES)
            .any(|(known, _, _)| known == key)
            && let Some(score) = value(score)
        {
            rows.push(compact_row(
                proficiency_label(key),
                Some(rank(*score)),
                Vec::new(),
            ));
        }
    }
    for (label, entries) in value(&sheet.specific_proficiencies).into_iter().flatten() {
        if let Some(entries) = text_list(entries) {
            rows.push(row(
                proficiency_label(label),
                vec![fact_value("Specific proficiencies", entries)],
            ));
        }
    }
    rows.sort_by_cached_key(|row| normalize_record_name(&row.label));
    let mut proficiencies = group("Other proficiencies", rows);
    proficiencies.kind = Some(SheetGroupKind::Proficiencies);
    vec![proficiencies]
}

fn proficiency_row(
    sheet: &PathbuilderSheet,
    label: &str,
    level: Option<i64>,
    rank_value: Option<i64>,
    modifier: Option<i64>,
) -> SheetRowView {
    let mut facts = Vec::new();
    // The rank alone does not establish an untrained proficiency bonus.
    // For example, Untrained Improvisation can contribute the character's level.
    let (proficiency, base) =
        super::preparation::check_components(level, rank_value, modifier, false);
    if let Some(base) = base {
        facts.push(fact_value("Base modifier", format!("{base:+}")));
    }
    if let Some(rank_value) = rank_value {
        facts.push(fact_value("Rank", rank(rank_value)));
    } else if modifier.is_some() {
        facts.push(fact_value("Rank", "Unavailable"));
    }
    if let Some(proficiency) = proficiency {
        facts.push(fact_value("Proficiency", format!("{proficiency:+}")));
    }
    if let Some(modifier) = modifier {
        facts.push(fact_value("Ability modifier", format!("{modifier:+}")));
    }
    let bonuses = value(&sheet.mods)
        .and_then(|mods| mods.get(label))
        .and_then(value);
    facts.extend(bonus_facts(bonuses));
    let summary = base
        .or(modifier)
        .map_or_else(|| "—".into(), |value| format!("{value:+}"));
    compact_row(label, Some(summary), facts)
}

fn bonus_facts(
    bonuses: Option<&std::collections::BTreeMap<String, ImportedField<i64>>>,
) -> Vec<SheetFactView> {
    bonuses
        .into_iter()
        .flatten()
        .filter_map(|(label, number)| signed(number).map(|number| fact_value(label, number)))
        .collect()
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
        let sheet = read_sheet(&json.to_string()).unwrap();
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
        let prepared = prepared_identity(&sheet, &adapted, None).unwrap();
        let summary = |label| {
            prepared
                .iter()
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
        let sheet = read_sheet(&json.to_string()).unwrap();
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

        let mechanics = pregen::prepare_mechanics(&adapted.actor, false);
        let prepared = import_statistics(&sheet, Some((&mechanics, &adapted))).lores;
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
