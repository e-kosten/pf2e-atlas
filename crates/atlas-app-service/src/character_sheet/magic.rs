use super::*;
use crate::presentation::{attribute_label, source_token};
use atlas_app_model::{
    ActorActivityKindView, ActorActivityView, RecordNavigationView, SheetSpellRankView,
    SheetSpellView,
};
use atlas_foundry_model::generated::{
    ItemSourcePF2e, SpellSlotData, SpellcastingEntrySource, SpellcastingEntrySystemSource,
};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Caster<'a> {
    label: String,
    entry: Option<&'a SpellcastingEntrySource>,
    header: Option<SheetRowView>,
    facts: Vec<SheetFactView>,
    extra_capacity: Vec<(i64, i64)>,
    spells: Vec<SpellOccurrence>,
    focus: bool,
    show_without_spells: bool,
}

struct SpellOccurrence {
    rank: Option<i64>,
    prepared: bool,
    spell: SheetSpellView,
}

pub(super) fn assemble(casters: Vec<Caster<'_>>) -> Vec<SheetGroupView> {
    let mut groups = Vec::new();
    for caster in casters {
        let mut ranks = BTreeMap::new();
        for occurrence in caster.spells {
            let rank = bucket(&mut ranks, occurrence.rank, caster.focus);
            let list = if occurrence.prepared {
                &mut rank.prepared
            } else {
                &mut rank.known
            };
            list.push(occurrence.spell);
        }
        if let Some(entry) = caster.entry {
            let pooled = uses_rank_pool(entry);
            for (rank, slot) in casting_slots(entry) {
                let max = slot.max.as_value().and_then(serde_json::Number::as_i64);
                let remaining = (pooled && rank > 0)
                    .then(|| slot.value.as_value().and_then(serde_json::Number::as_i64))
                    .flatten();
                let key = Some(i64::from(rank));
                if ranks.contains_key(&key)
                    || max.is_some_and(|max| max != 0)
                    || remaining.is_some()
                {
                    let rank = bucket(&mut ranks, key, caster.focus);
                    rank.slots = max;
                    rank.remaining_slots = remaining;
                }
            }
        }
        for (rank, capacity) in caster.extra_capacity {
            if capacity != 0 {
                bucket(&mut ranks, Some(rank), caster.focus)
                    .slots
                    .get_or_insert(capacity);
            }
        }
        if ranks.is_empty() && !caster.show_without_spells {
            continue;
        }

        let typed = CastingFacts::from_entry(caster.entry);
        let mut facts = Vec::new();
        if !caster.focus {
            add_facts(
                &mut facts,
                [
                    ("Tradition", typed.tradition.as_deref().map(sentence_case)),
                    (
                        "Casting type",
                        typed.preparation.as_deref().map(sentence_case),
                    ),
                    (
                        "Key ability",
                        typed
                            .key_ability
                            .as_deref()
                            .map(attribute_label)
                            .map(str::to_owned),
                    ),
                ],
            );
        }
        add_facts(&mut facts, [("Proficiency", typed.proficiency.map(rank))]);
        for fact in caster.facts {
            if !facts.iter().any(|typed| typed.label == fact.label) {
                facts.push(fact);
            }
        }
        let mut group = summary(&caster.label, facts);
        if let Some(mut header) = caster.header {
            if typed.tradition.is_some() || typed.preparation.is_some() {
                header.facts.retain(|fact| {
                    !(fact.label == "Tradition" && typed.tradition.is_some()
                        || fact.label == "Preparation" && typed.preparation.is_some())
                });
            }
            group.rows.insert(0, header);
        }
        let mut ranks: Vec<_> = ranks.into_iter().collect();
        ranks.sort_by_key(|(rank, _)| rank.unwrap_or(i64::MAX));
        group.spell_ranks = ranks
            .into_iter()
            .map(|(_, mut rank)| {
                rank.known = compact_occurrences(rank.known);
                rank.prepared = compact_occurrences(rank.prepared);
                rank
            })
            .collect();
        groups.push(group);
    }
    groups
}

fn bucket(
    ranks: &mut BTreeMap<Option<i64>, SheetSpellRankView>,
    rank: Option<i64>,
    focus: bool,
) -> &mut SheetSpellRankView {
    ranks.entry(rank).or_insert_with(|| {
        let mut view = empty_rank(rank);
        if focus {
            view.label = if rank == Some(0) {
                "Focus cantrips"
            } else {
                "Focus spells"
            }
            .into();
        }
        view
    })
}

fn uses_rank_pool(entry: &SpellcastingEntrySource) -> bool {
    let Some(preparation) = entry
        .system
        .as_value()
        .and_then(|system| system.prepared.as_value())
    else {
        return false;
    };
    match preparation
        .value
        .as_value()
        .and_then(source_token)
        .as_deref()
    {
        Some("spontaneous") => true,
        Some("prepared") => preparation.flexible.as_value() == Some(&true),
        _ => false,
    }
}

// The CLI and comparison still present the original export's labels. Both
// browser loaders and this raw report supply occurrences to the rank assembler.
pub(super) fn groups(sheet: &PathbuilderSheet, abilities: &AbilityKeys<'_>) -> Vec<SheetGroupView> {
    let mut groups = focus_pool(sheet).into_iter().collect::<Vec<_>>();
    groups.extend(assemble(import_casters(sheet, None, Some(abilities))));
    groups
}

pub(super) fn focus_points(sheet: &PathbuilderSheet) -> Option<i64> {
    value(&sheet.focus_points)
        .copied()
        .filter(|points| *points != 0)
}

fn focus_pool(sheet: &PathbuilderSheet) -> Option<SheetGroupView> {
    Some(typed_group(
        SheetGroupKind::FocusPool,
        "Focus pool",
        vec![compact_row(
            "Points",
            Some(focus_points(sheet)?.to_string()),
            Vec::new(),
        )],
    ))
}

pub(super) fn imported<'a>(
    sheet: &PathbuilderSheet,
    model: &'a normalize::NormalizedImport,
) -> Vec<Caster<'a>> {
    import_casters(sheet, Some(model), None)
}

fn import_casters<'a>(
    sheet: &PathbuilderSheet,
    model: Option<&'a normalize::NormalizedImport>,
    abilities: Option<&AbilityKeys<'_>>,
) -> Vec<Caster<'a>> {
    let mut casters = Vec::new();
    for (index, caster) in normalize::indexed_values(&sheet.spell_casters) {
        let id = format!("caster-{index}");
        let entry = caster_entry(model, &id);
        let casts = match model {
            Some(model) => import_spells(model, &id, None).collect(),
            None => [(&caster.spells, false), (&caster.prepared, true)]
                .into_iter()
                .flat_map(|(ranks, prepared)| {
                    values(ranks).flat_map(move |rank| {
                        values(&rank.list)
                            .filter(|name| !name.trim().is_empty())
                            .map(move |name| {
                                source_spell(
                                    name,
                                    value(&rank.spell_level).copied(),
                                    prepared,
                                    abilities,
                                    PcAbilityKind::Spell,
                                )
                            })
                    })
                })
                .collect(),
        };
        let mut facts = Vec::new();
        add_facts(
            &mut facts,
            [
                ("Tradition", title_case(&caster.magic_tradition)),
                ("Casting type", title_case(&caster.spellcasting_type)),
                (
                    "Key ability",
                    source_label(&caster.ability, attribute_label),
                ),
                (
                    "Proficiency",
                    value(&caster.proficiency).map(|value| rank(*value)),
                ),
                ("Focus points", shown(&caster.focus_points)),
                ("Innate", yes_no(&caster.innate)),
            ],
        );
        casters.push(Caster {
            label: entry
                .and_then(|entry| entry.name.as_value())
                .map(String::as_str)
                .unwrap_or_else(|| name(&caster.name, "Unnamed caster"))
                .into(),
            entry,
            facts,
            extra_capacity: normalize::indexed_values(&caster.per_day)
                .map(|(rank, slots)| (rank as i64, *slots))
                .collect(),
            spells: casts,
            show_without_spells: value(&caster.innate) == Some(&true)
                || value(&caster.focus_points).is_some_and(|points| *points != 0),
            ..Default::default()
        });
    }
    for (tradition_index, (tradition, casting)) in
        value(&sheet.focus).into_iter().flatten().enumerate()
    {
        for (caster_index, (attribute, focus)) in value(casting).into_iter().flatten().enumerate() {
            let Some(focus) = value(focus) else {
                continue;
            };
            let id = format!("focus-caster-{tradition_index}-{caster_index}");
            let entry = caster_entry(model, &id);
            let typed = CastingFacts::from_entry(entry);
            let casts = match model {
                Some(model) => import_spells(model, &id, Some([Some(0), None])).collect(),
                None => [
                    (Some(0), &focus.focus_cantrips),
                    (None, &focus.focus_spells),
                ]
                .into_iter()
                .flat_map(|(rank, field)| {
                    values(field).map(move |name| {
                        source_spell(name, rank, false, abilities, PcAbilityKind::FocusSpell)
                    })
                })
                .collect(),
            };
            let mut facts = Vec::new();
            add_facts(
                &mut facts,
                [
                    ("Ability bonus", signed(&focus.ability_bonus)),
                    (
                        "Proficiency",
                        typed
                            .proficiency
                            .map(rank)
                            .or_else(|| value(&focus.proficiency).map(|value| rank(*value))),
                    ),
                    ("Item bonus", signed(&focus.item_bonus)),
                ],
            );
            casters.push(Caster {
                label: format!(
                    "{} focus · {}",
                    sentence_case(typed.tradition.as_deref().unwrap_or(tradition)),
                    attribute_label(typed.key_ability.as_deref().unwrap_or(attribute))
                ),
                facts,
                spells: casts,
                focus: true,
                ..Default::default()
            });
        }
    }
    casters
}

fn import_spells<'a>(
    model: &'a normalize::NormalizedImport,
    caster: &'a str,
    ranks: Option<[Option<i64>; 2]>,
) -> impl Iterator<Item = SpellOccurrence> + 'a {
    model
        .occurrences
        .iter()
        .filter(move |spell| {
            spell.parent.as_deref() == Some(caster)
                && ranks.is_none_or(|ranks| ranks.contains(&spell.rank))
        })
        .map(|spell| {
            let label = if spell.prepared {
                &spell.label
            } else {
                imported_label(model, spell)
            };
            SpellOccurrence {
                rank: spell.rank,
                prepared: spell.prepared,
                spell: SheetSpellView {
                    label: label.into(),
                    count: 1,
                    ability_key: spell.ability_key.clone(),
                    navigation: None,
                    expended: None,
                },
            }
        })
}

fn source_spell(
    label: &str,
    rank: Option<i64>,
    prepared: bool,
    abilities: Option<&AbilityKeys<'_>>,
    kind: PcAbilityKind,
) -> SpellOccurrence {
    SpellOccurrence {
        rank,
        prepared,
        spell: SheetSpellView {
            label: label.into(),
            count: 1,
            ability_key: abilities
                .and_then(|keys| keys.get(&ability_identity(kind, label, None)))
                .map(|key| (*key).into()),
            navigation: None,
            expended: None,
        },
    }
}

pub(super) fn published<'a>(
    record: &'a SourceBackedRecord,
    activities: &[&ActorActivityView],
) -> Vec<Caster<'a>> {
    let mut spells: Vec<_> = activities
        .iter()
        .copied()
        .filter(|activity| activity.kind == ActorActivityKindView::Spell)
        .collect();
    let mut casters = Vec::new();
    for activity in activities
        .iter()
        .copied()
        .filter(|activity| activity.kind == ActorActivityKindView::CastingEntry)
    {
        let entry = match record.node_at(&activity.navigation.owners) {
            Some(SourceNodeView::Item(ItemSourceView::SpellcastingEntrySource(entry))) => {
                Some(entry)
            }
            _ => None,
        };
        let known = spells.extract_if(.., |spell| {
            spell.casting_entry.as_ref() == Some(&activity.navigation)
        });
        casters.push(Caster {
            label: activity.title.clone(),
            entry,
            header: Some(pregen::activity_row(activity)),
            spells: published_occurrences(record, known, entry),
            show_without_spells: true,
            ..Default::default()
        });
    }
    casters.push(Caster {
        label: "Other spells".into(),
        spells: published_occurrences(record, spells, None),
        ..Default::default()
    });
    casters
}

fn published_occurrences<'a>(
    record: &SourceBackedRecord,
    spells: impl IntoIterator<Item = &'a ActorActivityView>,
    entry: Option<&SpellcastingEntrySource>,
) -> Vec<SpellOccurrence> {
    let mut occurrences = Vec::new();
    let innate = CastingFacts::from_entry(entry).preparation.as_deref() == Some("innate");
    for spell in spells {
        let cantrip = spell.traits.iter().any(|badge| badge.value == "cantrip");
        let base = spell
            .base_rank
            .value
            .as_ref()
            .and_then(serde_json::Number::as_u64)
            .and_then(|rank| u8::try_from(rank).ok());
        let known_rank = spell
            .authored_cast_rank
            .value
            .as_ref()
            .and_then(serde_json::Number::as_u64)
            .and_then(|rank| u8::try_from(rank).ok())
            .or(base)
            .filter(|rank| *rank <= 10)
            .or(spell.navigation.spell_rank);
        let owned = spell
            .navigation
            .owners
            .last()
            .and_then(|owner| match &owner.identity {
                atlas_domain::OwnedContentIdentity::Stable(id) => Some(id),
                _ => None,
            });
        let before = occurrences.len();
        if let Some(owned) = owned {
            for (rank, slot) in entry.into_iter().flat_map(casting_slots) {
                for prepared in slot
                    .prepared
                    .as_value()
                    .into_iter()
                    .flatten()
                    .filter(|prepared| prepared.id.as_value() == Some(owned))
                {
                    let reading_rank = if cantrip && rank == 0 {
                        spell
                            .navigation
                            .spell_rank
                            .or_else(|| spell.casting_ranks.first().copied())
                            .or(known_rank)
                    } else {
                        base.map(|base| rank.max(base))
                            .filter(|rank| (1..=10).contains(rank))
                    };
                    occurrences.push(published_spell(
                        spell,
                        Some(rank),
                        reading_rank,
                        true,
                        prepared.expended.as_value().copied(),
                    ));
                }
            }
        }
        // The authored slot ranks are independent occurrences. They do not
        // add a second known spell at each preparation rank.
        let ranks: Vec<_> = if occurrences.len() != before || spell.casting_ranks.is_empty() {
            vec![known_rank]
        } else {
            spell.casting_ranks.iter().copied().map(Some).collect()
        };
        let expended = if innate && !cantrip {
            innate_expended(record.node_at(&spell.navigation.owners))
        } else {
            None
        };
        for rank in ranks {
            occurrences.push(published_spell(
                spell,
                if cantrip { Some(0) } else { rank },
                rank,
                false,
                expended,
            ));
        }
    }
    occurrences
}

fn innate_expended(spell: Option<SourceNodeView<'_>>) -> Option<bool> {
    let SourceNodeView::Item(ItemSourceView::SpellSource(spell)) = spell? else {
        return None;
    };
    let uses = spell
        .system
        .as_value()?
        .location
        .as_value()?
        .uses
        .as_value()?;
    uses.value
        .as_value()?
        .as_u64()
        .map(|remaining| remaining == 0)
}

fn published_spell(
    spell: &ActorActivityView,
    rank: Option<u8>,
    reading_rank: Option<u8>,
    prepared: bool,
    expended: Option<bool>,
) -> SpellOccurrence {
    let navigation = RecordNavigationView {
        spell_rank: reading_rank,
        ..spell.navigation.clone()
    };
    SpellOccurrence {
        rank: rank.map(i64::from),
        prepared,
        spell: SheetSpellView {
            label: spell.title.clone(),
            count: 1,
            ability_key: None,
            navigation: Some(navigation),
            expended,
        },
    }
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

fn compact_occurrences(spells: Vec<SheetSpellView>) -> Vec<SheetSpellView> {
    let mut positions = HashMap::<(String, Option<String>), usize>::new();
    let mut unique = Vec::<SheetSpellView>::new();
    for spell in spells {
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
        let read = assemble(imported(&sheet, &adapted));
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
        let cli = groups(&sheet, &abilities);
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
