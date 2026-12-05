use super::*;
use crate::{
    pathbuilder_sheet::ImportedSpellRank,
    presentation::{attribute_label, source_token},
};
use atlas_app_model::{SheetSpellRankView, SheetSpellView};
use atlas_foundry_model::generated::{
    ItemSourcePF2e, SpellSlotData, SpellcastingEntrySource, SpellcastingEntrySystemSource,
};
use std::collections::BTreeMap;

pub(super) fn groups(
    sheet: &PathbuilderSheet,
    abilities: &AbilityKeys<'_>,
    normalized: Option<&normalize::NormalizedImport>,
) -> Vec<SheetGroupView> {
    let mut groups = Vec::new();
    if let Some(points) = value(&sheet.focus_points).filter(|points| **points != 0) {
        groups.push(typed_group(
            SheetGroupKind::FocusPool,
            "Focus pool",
            vec![compact_row("Points", Some(points.to_string()), Vec::new())],
        ));
    }
    for (index, caster) in normalize::indexed_values(&sheet.spell_casters) {
        let caster_id = format!("caster-{index}");
        let typed_entry = caster_entry(normalized, &caster_id);
        let imported = CastingFacts::from_entry(typed_entry);
        let mut ranks = BTreeMap::<Option<i64>, SheetSpellRankView>::new();
        let mut mapped_ranks = [false; 11];
        if let Some(entry) = typed_entry {
            for (index, slot) in casting_slots(entry) {
                if let Some(max) = slot.max.as_value().and_then(serde_json::Number::as_i64) {
                    mapped_ranks[usize::from(index)] = true;
                    if max != 0 {
                        let rank = Some(i64::from(index));
                        ranks.entry(rank).or_insert_with(|| empty_rank(rank)).slots = Some(max);
                    }
                }
            }
        }
        // Keep unusual ranks and quantities in their source evidence.
        for (index, slots) in normalize::indexed_values(&caster.per_day) {
            if *slots != 0 && !mapped_ranks.get(index).copied().unwrap_or(false) {
                let rank = Some(index as i64);
                ranks
                    .entry(rank)
                    .or_insert_with(|| empty_rank(rank))
                    .slots
                    .get_or_insert(*slots);
            }
        }
        if let Some(normalized) = normalized {
            for spell in caster_spells(normalized, &caster_id) {
                let group = ranks
                    .entry(spell.rank)
                    .or_insert_with(|| empty_rank(spell.rank));
                let label = if spell.prepared {
                    &spell.label
                } else {
                    imported_label(normalized, spell)
                };
                let mut view = occurrence(label);
                view.ability_key.clone_from(&spell.ability_key);
                if spell.prepared {
                    group.prepared.push(view);
                } else {
                    group.known.push(view);
                }
            }
        } else {
            for (source, prepared) in [(&caster.spells, false), (&caster.prepared, true)] {
                for entry in values(source) {
                    let Some(spells) = nonempty_list(entry) else {
                        continue;
                    };
                    let rank = value(&entry.spell_level).copied();
                    let group = ranks.entry(rank).or_insert_with(|| empty_rank(rank));
                    let list = if prepared {
                        &mut group.prepared
                    } else {
                        &mut group.known
                    };
                    list.extend(spells);
                }
            }
        }
        let mut ranks = ranks.into_iter().collect::<Vec<_>>();
        ranks.sort_by_key(|(rank, _)| rank.unwrap_or(i64::MAX));
        let has_magic = !ranks.is_empty()
            || imported.preparation.as_deref() == Some("innate")
            || value(&caster.innate) == Some(&true)
            || value(&caster.focus_points).is_some_and(|points| *points != 0);
        if !has_magic {
            continue;
        }
        let mut facts = Vec::new();
        add_facts(
            &mut facts,
            [
                (
                    "Tradition",
                    imported
                        .tradition
                        .as_deref()
                        .map(sentence_case)
                        .or_else(|| title_case(&caster.magic_tradition)),
                ),
                (
                    "Casting type",
                    imported
                        .preparation
                        .as_deref()
                        .map(sentence_case)
                        .or_else(|| title_case(&caster.spellcasting_type)),
                ),
                (
                    "Key ability",
                    imported
                        .key_ability
                        .as_deref()
                        .map(attribute_label)
                        .map(str::to_owned)
                        .or_else(|| source_label(&caster.ability, attribute_label)),
                ),
                (
                    "Proficiency",
                    imported
                        .proficiency
                        .map(rank)
                        .or_else(|| value(&caster.proficiency).map(|value| rank(*value))),
                ),
                ("Focus points", shown(&caster.focus_points)),
                ("Innate", yes_no(&caster.innate)),
            ],
        );
        let title = typed_entry
            .and_then(|entry| entry.name.as_value())
            .map(String::as_str)
            .unwrap_or_else(|| name(&caster.name, "Unnamed caster"));
        let mut caster = summary(title, facts);
        caster.spell_ranks = ranks
            .into_iter()
            .map(|(_, mut rank)| {
                rank.known = count_spells(rank.known, abilities, PcAbilityKind::Spell);
                rank.prepared = count_spells(rank.prepared, abilities, PcAbilityKind::Spell);
                rank
            })
            .collect();
        groups.push(caster);
    }

    for (tradition_index, (tradition, casting)) in
        value(&sheet.focus).into_iter().flatten().enumerate()
    {
        for (caster_index, (ability, focus)) in value(casting).into_iter().flatten().enumerate() {
            let Some(focus) = value(focus) else { continue };
            let caster_id = format!("focus-caster-{tradition_index}-{caster_index}");
            let imported = CastingFacts::from_entry(caster_entry(normalized, &caster_id));
            let ranks = [
                ("Focus cantrips", Some(0), &focus.focus_cantrips),
                ("Focus spells", None, &focus.focus_spells),
            ]
            .into_iter()
            .filter_map(|(label, rank, field)| {
                let spells = match normalized {
                    Some(model) => caster_spells(model, &caster_id)
                        .filter(|spell| spell.rank == rank)
                        .map(|spell| {
                            let mut view = occurrence(imported_label(model, spell));
                            view.ability_key.clone_from(&spell.ability_key);
                            view
                        })
                        .collect(),
                    None => values(field)
                        .map(|spell| occurrence(spell))
                        .collect::<Vec<_>>(),
                };
                let known = count_spells(spells, abilities, PcAbilityKind::FocusSpell);
                (!known.is_empty()).then(|| SheetSpellRankView {
                    label: label.into(),
                    slots: None,
                    remaining_slots: None,
                    known,
                    prepared: Vec::new(),
                })
            })
            .collect::<Vec<_>>();
            if ranks.is_empty() {
                continue;
            }
            let mut facts = Vec::new();
            add_facts(
                &mut facts,
                [
                    ("Ability bonus", signed(&focus.ability_bonus)),
                    (
                        "Proficiency",
                        imported
                            .proficiency
                            .map(rank)
                            .or_else(|| value(&focus.proficiency).map(|value| rank(*value))),
                    ),
                    ("Item bonus", signed(&focus.item_bonus)),
                ],
            );
            let title = format!(
                "{} focus · {}",
                sentence_case(imported.tradition.as_deref().unwrap_or(tradition)),
                attribute_label(imported.key_ability.as_deref().unwrap_or(ability))
            );
            let mut group = summary(&title, facts);
            group.spell_ranks = ranks;
            groups.push(group);
        }
    }
    groups
}

fn caster_entry<'a>(
    normalized: Option<&'a normalize::NormalizedImport>,
    caster_id: &str,
) -> Option<&'a SpellcastingEntrySource> {
    let model = normalized?;
    let occurrence = model
        .occurrences
        .iter()
        .find(|entry| entry.id == caster_id)?;
    match imported_item(model, occurrence)? {
        ItemSourcePF2e::SpellcastingEntrySource(entry) => Some(entry),
        _ => None,
    }
}

#[derive(Default)]
struct CastingFacts {
    tradition: Option<String>,
    preparation: Option<String>,
    key_ability: Option<String>,
    // Presentation ranks use proficiency bonuses rather than Foundry's ranks.
    proficiency: Option<i64>,
}

impl CastingFacts {
    fn from_entry(entry: Option<&SpellcastingEntrySource>) -> Self {
        let Some(SpellcastingEntrySystemSource {
            tradition,
            prepared,
            ability,
            proficiency,
            ..
        }) = entry.and_then(|entry| entry.system.as_value())
        else {
            return Self::default();
        };
        Self {
            tradition: tradition
                .as_value()
                .and_then(|fact| fact.value.as_value())
                .and_then(source_token),
            preparation: prepared
                .as_value()
                .and_then(|fact| fact.value.as_value())
                .and_then(source_token),
            key_ability: ability
                .as_value()
                .and_then(|fact| fact.value.as_value())
                .and_then(source_token),
            proficiency: proficiency
                .as_value()
                .and_then(|fact| fact.value.as_value())
                .and_then(serde_json::Number::as_i64)
                .and_then(|rank| rank.checked_mul(2)),
        }
    }
}

fn caster_spells<'a>(
    model: &'a normalize::NormalizedImport,
    caster: &'a str,
) -> impl Iterator<Item = &'a normalize::ImportOccurrence> {
    model
        .occurrences
        .iter()
        .filter(move |item| item.parent.as_deref() == Some(caster))
}

pub(super) fn casting_slots(
    entry: &SpellcastingEntrySource,
) -> impl Iterator<Item = (u8, &SpellSlotData)> {
    entry
        .system
        .as_value()
        .and_then(|system| system.slots.as_value())
        .into_iter()
        .flat_map(|slots| {
            [
                &slots.slot0,
                &slots.slot1,
                &slots.slot2,
                &slots.slot3,
                &slots.slot4,
                &slots.slot5,
                &slots.slot6,
                &slots.slot7,
                &slots.slot8,
                &slots.slot9,
                &slots.slot10,
            ]
            .into_iter()
            .zip(0u8..)
            .filter_map(|(slot, rank)| Some((rank, slot.as_value()?)))
        })
}

fn nonempty_list(entry: &ImportedSpellRank) -> Option<Vec<SheetSpellView>> {
    let spells: Vec<_> = values(&entry.list)
        .filter(|spell| !spell.trim().is_empty())
        .map(|spell| occurrence(spell))
        .collect();
    (!spells.is_empty()).then_some(spells)
}

fn occurrence(spell: &str) -> SheetSpellView {
    SheetSpellView {
        label: spell.to_owned(),
        count: 1,
        ability_key: None,
        navigation: None,
        expended: None,
    }
}

fn count_spells(
    spells: impl IntoIterator<Item = SheetSpellView>,
    abilities: &AbilityKeys<'_>,
    kind: PcAbilityKind,
) -> Vec<SheetSpellView> {
    let mut positions = HashMap::<(String, Option<String>), usize>::new();
    let mut unique = Vec::<SheetSpellView>::new();
    for mut spell in spells {
        if spell.ability_key.is_none() {
            spell.ability_key = abilities
                .get(&ability_identity(kind, &spell.label, None))
                .map(|key| (*key).to_owned());
        }
        if spell.navigation.is_some() || spell.expended.is_some() {
            unique.push(spell);
            continue;
        }
        let key = (spell.label.clone(), spell.ability_key.clone());
        match positions.entry(key) {
            std::collections::hash_map::Entry::Occupied(position) => {
                unique[*position.get()].count += spell.count;
            }
            std::collections::hash_map::Entry::Vacant(position) => {
                position.insert(unique.len());
                unique.push(spell);
            }
        }
    }
    unique
}

pub(super) fn empty_rank(rank: Option<i64>) -> SheetSpellRankView {
    let label = match rank {
        Some(0) => "Cantrips".into(),
        Some(rank) => format!("Rank {rank}"),
        None => "Rank unavailable".into(),
    };
    SheetSpellRankView {
        label,
        slots: None,
        remaining_slots: None,
        known: Vec::new(),
        prepared: Vec::new(),
    }
}

pub(super) fn comparison_rows(
    ranks: &[SheetSpellRankView],
) -> impl Iterator<Item = SheetRowView> + '_ {
    ranks.iter().flat_map(|rank| {
        let slots = rank
            .slots
            .map(|count| row(&rank.label, vec![fact_value("Slots", count)]));
        slots.into_iter().chain(
            [("Known", &rank.known), ("Prepared", &rank.prepared)]
                .into_iter()
                .flat_map(move |(list, spells)| {
                    spells.iter().flat_map(move |spell| {
                        std::iter::repeat_with(move || {
                            row(
                                &spell.label,
                                vec![fact_value("Rank", &rank.label), fact_value("List", list)],
                            )
                        })
                        .take(spell.count)
                    })
                }),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{
        SourcePresence,
        generated::{
            SpellCollectionTypeSourceValue, SpellcastingEntrySystemSourceAbilityValue,
            SpellcastingEntrySystemSourceTraditionValue,
        },
    };
    use serde_json::json;

    #[test]
    fn magic_uses_typed_casting_facts_and_groups_identical_prepared_slots() {
        let json = json!({
            "build": {
                "name": "Atlas",
                "level": 4,
                "spellCasters": [{
                    "name": "Caster", "magicTradition": "arcane", "spellcastingType": "prepared",
                    "ability": "int", "proficiency": 2, "perDay": [0, 3],
                    "spells": [{"spellLevel": 1, "list": ["Force Barrage"]}],
                    "prepared": [{"spellLevel": 1, "list": ["Force Barrage", "Force Barrage"]}]
                }],
            },
        });
        let sheet = read_sheet(&json.to_string()).unwrap();
        let mut adapted = normalize::pathbuilder(&sheet, None, None).unwrap();
        let SourcePresence::Value(owned) = &mut adapted.actor.items else {
            panic!("normalized owned items");
        };
        let ItemSourcePF2e::SpellcastingEntrySource(entry) = &mut owned[0] else {
            panic!("normalized casting entry");
        };
        let SourcePresence::Value(system) = &mut entry.system else {
            panic!("normalized casting details");
        };
        let SourcePresence::Value(typed_ability) = &mut system.ability else {
            panic!("normalized ability");
        };
        typed_ability.value = SourcePresence::Value(SpellcastingEntrySystemSourceAbilityValue::Cha);
        let SourcePresence::Value(typed_tradition) = &mut system.tradition else {
            panic!("normalized tradition");
        };
        typed_tradition.value =
            SourcePresence::Value(SpellcastingEntrySystemSourceTraditionValue::Occult);
        let SourcePresence::Value(typed_preparation) = &mut system.prepared else {
            panic!("normalized preparation");
        };
        typed_preparation.value =
            SourcePresence::Value(SpellCollectionTypeSourceValue::Spontaneous);
        let SourcePresence::Value(typed_proficiency) = &mut system.proficiency else {
            panic!("normalized rank");
        };
        typed_proficiency.value = SourcePresence::Value(3.into());

        let abilities = AbilityKeys::new();
        let read = groups(&sheet, &abilities, Some(&adapted));
        let summary = |label| {
            read[0]
                .rows
                .iter()
                .find(|row| row.label == label)
                .and_then(|row| row.summary_value.as_deref())
        };
        assert_eq!(summary("Key ability"), Some("Charisma"));
        assert_eq!(summary("Tradition"), Some("Occult"));
        assert_eq!(summary("Casting type"), Some("Spontaneous"));
        assert_eq!(summary("Proficiency"), Some("Master"));
        assert_eq!(read[0].spell_ranks[0].prepared.len(), 1);
        assert_eq!(read[0].spell_ranks[0].prepared[0].count, 2);
        assert_eq!(
            adapted
                .occurrences
                .iter()
                .filter(|entry| entry.prepared)
                .count(),
            2
        );
        let cli = groups(&sheet, &abilities, None);
        assert_eq!(
            cli[0]
                .rows
                .iter()
                .find(|row| row.label == "Key ability")
                .and_then(|row| row.summary_value.as_deref()),
            Some("Intelligence")
        );
    }
}
