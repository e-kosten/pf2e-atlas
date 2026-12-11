mod innate;

use super::*;
use crate::pathbuilder_sheet::{CasterSource, indexed_values};
use crate::presentation::{attribute_label, source_token};
use atlas_app_model::{
    ActorActivityKindView, ActorActivityView, RecordNavigationView, SheetCastingMode,
    SheetCastingStatisticView, SheetCastingStatisticsView, SheetInnateUsesView,
    SheetSpellCapacityKind, SheetSpellRankView, SheetSpellView, SheetTotalBasis, SheetTotalView,
};
use atlas_foundry_model::generated::{
    ItemSourcePF2e, SpellSlotData, SpellcastingEntrySource, SpellcastingEntrySystemSource,
};
use atlas_record::source_record::{
    ItemSourceView, SourceBackedRecord, SourceNodeView, casting_slot_fields,
};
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
    focus_context: Option<(String, String)>,
    show_without_spells: bool,
    base_input: Option<CastingBaseInput>,
}

struct SpellOccurrence {
    rank: Option<i64>,
    prepared: bool,
    spell: SheetSpellView,
}

pub(super) fn assemble(
    groups: &mut Vec<SheetGroupView>,
    casters: Vec<Caster<'_>>,
    mechanics: Option<&pregen::ActorMechanics>,
) {
    let sheet = mechanics.is_some();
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
        let mode = if caster.focus {
            SheetCastingMode::Focus
        } else {
            casting_mode(caster.entry, &typed)
        };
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
        if sheet && let Some((tradition, attribute)) = caster.focus_context {
            add_facts(
                &mut facts,
                [
                    ("Tradition", Some(tradition)),
                    ("Casting attribute", Some(attribute)),
                ],
            );
        }
        let mut group = summary(&caster.label, facts);
        group.casting_mode = sheet.then_some(mode);
        if let (Some(mechanics), Some(input)) = (mechanics, caster.base_input) {
            group.casting_statistics = input.prepare(mechanics, groups.len());
            if mode == SheetCastingMode::Innate && group.casting_statistics.is_some() {
                let effective = Some(rank(input.rank));
                if let Some(proficiency) =
                    group.rows.iter_mut().find(|row| row.label == "Proficiency")
                {
                    proficiency.summary_value = effective;
                } else {
                    group
                        .rows
                        .push(compact_row("Proficiency", effective, Vec::new()));
                }
            }
        }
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
            .map(|(number, mut rank)| {
                if sheet {
                    if mode == SheetCastingMode::Focus && !caster.focus {
                        rank.label = match number {
                            Some(0) => "Focus cantrips".into(),
                            Some(rank) => format!("Rank {rank} focus spells"),
                            None => "Focus spells".into(),
                        };
                    }
                    rank.capacity_kind = match (mode, number) {
                        (SheetCastingMode::Prepared | SheetCastingMode::Flexible, Some(0)) => rank
                            .slots
                            .filter(|slots| *slots > 0)
                            .map(|_| SheetSpellCapacityKind::CantripPreparations),
                        (
                            SheetCastingMode::Prepared
                            | SheetCastingMode::Flexible
                            | SheetCastingMode::Spontaneous,
                            Some(1..=10),
                        ) => Some(SheetSpellCapacityKind::Slots),
                        _ => None,
                    };
                }
                rank.known = compact_occurrences(rank.known);
                rank.prepared = compact_occurrences(rank.prepared);
                rank
            })
            .collect();
        groups.push(group);
    }
}

struct CastingBaseInput {
    attribute: usize,
    rank: i64,
    reported_attribute_bonus: Option<i64>,
}

impl CastingBaseInput {
    fn new(attribute: &str, rank: i64, reported_attribute_bonus: Option<i64>) -> Option<Self> {
        let attribute = match attribute {
            "str" => 0,
            "dex" => 1,
            "con" => 2,
            "int" => 3,
            "wis" => 4,
            "cha" => 5,
            _ => return None,
        };
        Some(Self {
            attribute,
            rank,
            reported_attribute_bonus,
        })
    }

    fn prepare(
        &self,
        mechanics: &pregen::ActorMechanics,
        group_index: usize,
    ) -> Option<SheetCastingStatisticsView> {
        let actor_bonus = mechanics.abilities[self.attribute];
        if actor_bonus
            .zip(self.reported_attribute_bonus)
            .is_some_and(|(a, b)| a != b)
        {
            return None;
        }
        let ability = actor_bonus.or(self.reported_attribute_bonus)?;
        let level = mechanics.level.filter(|level| (0..=20).contains(level));
        let (proficiency, attack) =
            preparation::check_components(level, Some(self.rank), Some(ability), false);
        let attack = attack?;
        let proficiency = proficiency?;
        let mut facts = vec![
            fact_value(
                checks::ATTRIBUTE_LABELS[self.attribute],
                format!("{ability:+}"),
            ),
            fact_value("Proficiency", format!("{proficiency:+}")),
        ];
        let statistic = |name, value, facts| SheetCastingStatisticView {
            occurrence_id: format!("Magic-{group_index}-{name}"),
            total: SheetTotalView {
                value,
                basis: SheetTotalBasis::Base,
            },
            facts,
        };
        let attack_view = statistic("spell-attack", attack, facts.clone());
        let dc = attack.checked_add(10).map(|value| {
            facts.insert(0, fact_value("Base DC", "10"));
            statistic("spell-dc", value, facts)
        });
        Some(SheetCastingStatisticsView {
            attack: Some(attack_view),
            dc,
        })
    }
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

fn casting_mode(entry: Option<&SpellcastingEntrySource>, facts: &CastingFacts) -> SheetCastingMode {
    match facts.preparation.as_deref() {
        Some("prepared") if entry.is_some_and(uses_rank_pool) => SheetCastingMode::Flexible,
        Some("prepared") => SheetCastingMode::Prepared,
        Some("spontaneous") => SheetCastingMode::Spontaneous,
        Some("innate") => SheetCastingMode::Innate,
        Some("focus") => SheetCastingMode::Focus,
        _ => SheetCastingMode::Other,
    }
}

pub(super) fn finish_sheet(sections: &mut [SheetSectionView], authored: bool) {
    if let Some(magic) = sections
        .iter_mut()
        .find(|section| section.kind == SheetSectionKind::Magic)
    {
        let has_pool = magic
            .groups
            .iter()
            .any(|group| group.kind == Some(SheetGroupKind::FocusPool));
        for group in &mut magic.groups {
            let Some(mode) = group.casting_mode else {
                continue;
            };
            let special = matches!(mode, SheetCastingMode::Focus | SheetCastingMode::Innate);
            // Allocate IDs before hiding repeated facts so subsequent rows retain their addresses.
            group.rows.retain(|row| {
                !(has_pool && row.label == "Focus points"
                    || special && matches!(row.label.as_str(), "Innate" | "Casting type"))
            });
            for row in &mut group.rows {
                if row.label == "Focus points" {
                    row.label = "Recorded focus points".into();
                }
            }
        }
    }
    if authored {
        place_published_focus_pool(sections);
    }
}

fn place_published_focus_pool(sections: &mut [SheetSectionView]) {
    let Some(magic) = sections.iter().position(|section| {
        section.kind == SheetSectionKind::Magic
            && section.groups.iter().any(|group| {
                group.casting_mode == Some(SheetCastingMode::Focus) && !group.spell_ranks.is_empty()
            })
    }) else {
        return;
    };
    let Some(profile) = sections
        .iter_mut()
        .find(|section| section.kind == SheetSectionKind::Profile)
    else {
        return;
    };
    let Some(group) = profile
        .groups
        .iter_mut()
        .find(|group| group.label == "Character details")
    else {
        return;
    };
    let Some(index) = group
        .rows
        .iter()
        .position(|row| row.label == "Focus Points")
    else {
        return;
    };
    let points = group.rows.remove(index);
    profile.groups.retain(|group| !group.rows.is_empty());
    sections[magic].groups.push(typed_group(
        SheetGroupKind::FocusPool,
        "Recorded focus points",
        vec![points],
    ));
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
    assemble(
        &mut groups,
        sheet
            .casters()
            .map(|caster| {
                let spells = caster
                    .spells()
                    .filter(|spell| spell.focus() || !spell.label.trim().is_empty())
                    .map(|spell| {
                        let kind = if spell.focus() {
                            PcAbilityKind::FocusSpell
                        } else {
                            PcAbilityKind::Spell
                        };
                        source_spell(
                            spell.label,
                            spell.rank,
                            spell.prepared(),
                            Some(abilities),
                            kind,
                        )
                    })
                    .collect();
                ImportedCasterSummary::from_source(caster).into_view(None, spells)
            })
            .collect(),
        None,
    );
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
    // Normalization emits a casting record for each source in this same order.
    let entries: Vec<_> = sheet
        .casters()
        .zip(&model.casting)
        .map(|(source, casting)| {
            let entry = match imported_item(model, &model.occurrences[casting.entry]) {
                Some(ItemSourcePF2e::SpellcastingEntrySource(entry)) => Some(entry.as_ref()),
                _ => None,
            };
            (source, casting, entry, CastingFacts::from_entry(entry))
        })
        .collect();
    let innate_rank = innate::RankEvidence::from_import(
        sheet,
        entries
            .iter()
            .filter_map(|(source, _, _, typed)| match source {
                CasterSource::Ranked { source, .. } => Some((*source, typed)),
                CasterSource::Focus { .. } => None,
            }),
    );
    entries
        .into_iter()
        .map(|(source, casting, entry, typed)| {
            let spells = model.occurrences[casting.spells.clone()]
                .iter()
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
                            innate_uses: None,
                        },
                    }
                })
                .collect();
            let mut caster = casting.summary.clone().into_view(entry, spells);
            caster.base_input = match source {
                CasterSource::Ranked { source, .. } => match casting_mode(entry, &typed) {
                    SheetCastingMode::Prepared
                    | SheetCastingMode::Flexible
                    | SheetCastingMode::Spontaneous => typed
                        .key_ability
                        .as_deref()
                        .zip(typed.proficiency)
                        .and_then(|(attribute, rank)| CastingBaseInput::new(attribute, rank, None)),
                    SheetCastingMode::Innate => innate_rank.prepare(sheet.level, source),
                    _ => None,
                },
                CasterSource::Focus {
                    tradition,
                    attribute,
                    source,
                    ..
                } => {
                    let reported_rank = value(&source.proficiency).copied();
                    if matches!(tradition, "arcane" | "divine" | "occult" | "primal")
                        && typed
                            .key_ability
                            .as_deref()
                            .is_none_or(|key| key == attribute)
                        && typed
                            .tradition
                            .as_deref()
                            .is_none_or(|name| name == tradition)
                        && typed
                            .proficiency
                            .zip(reported_rank)
                            .is_none_or(|(a, b)| a == b)
                    {
                        typed.proficiency.or(reported_rank).and_then(|rank| {
                            CastingBaseInput::new(
                                attribute,
                                rank,
                                value(&source.ability_bonus).copied(),
                            )
                        })
                    } else {
                        None
                    }
                }
            };
            caster
        })
        .collect()
}

#[derive(Clone, Default)]
pub(super) struct ImportedCasterSummary {
    label: String,
    focus: Option<(String, String)>,
    facts: Vec<SheetFactView>,
    extra_capacity: Vec<(i64, i64)>,
    show_without_spells: bool,
}

impl ImportedCasterSummary {
    pub(super) fn from_source(caster: CasterSource<'_>) -> Self {
        let mut facts = Vec::new();
        match caster {
            CasterSource::Ranked { source, .. } => {
                add_facts(
                    &mut facts,
                    [
                        ("Tradition", title_case(&source.magic_tradition)),
                        ("Casting type", title_case(&source.spellcasting_type)),
                        (
                            "Key ability",
                            source_label(&source.ability, attribute_label),
                        ),
                        (
                            "Proficiency",
                            value(&source.proficiency).map(|value| rank(*value)),
                        ),
                        ("Focus points", shown(&source.focus_points)),
                        ("Innate", yes_no(&source.innate)),
                    ],
                );
                Self {
                    label: name(&source.name, "Unnamed caster").to_owned(),
                    facts,
                    extra_capacity: indexed_values(&source.per_day)
                        .map(|(rank, slots)| (rank as i64, *slots))
                        .collect(),
                    show_without_spells: value(&source.innate) == Some(&true)
                        || value(&source.focus_points).is_some_and(|points| *points != 0),
                    ..Self::default()
                }
            }
            CasterSource::Focus {
                tradition,
                attribute,
                source,
                ..
            } => {
                add_facts(
                    &mut facts,
                    [
                        ("Ability bonus", signed(&source.ability_bonus)),
                        (
                            "Proficiency",
                            value(&source.proficiency).map(|value| rank(*value)),
                        ),
                        ("Item bonus", signed(&source.item_bonus)),
                    ],
                );
                Self {
                    focus: Some((tradition.to_owned(), attribute.to_owned())),
                    facts,
                    ..Self::default()
                }
            }
        }
    }

    fn into_view(
        self,
        entry: Option<&SpellcastingEntrySource>,
        spells: Vec<SpellOccurrence>,
    ) -> Caster<'_> {
        let typed = CastingFacts::from_entry(entry);
        let focus_context = self.focus.map(|(tradition, attribute)| {
            (
                sentence_case(typed.tradition.as_deref().unwrap_or(&tradition)),
                attribute_label(typed.key_ability.as_deref().unwrap_or(&attribute)).into(),
            )
        });
        let label = if let Some((tradition, attribute)) = &focus_context {
            format!("{tradition} focus · {attribute}")
        } else {
            entry
                .and_then(|entry| entry.name.as_value())
                .cloned()
                .unwrap_or(self.label)
        };
        Caster {
            label,
            entry,
            facts: self.facts,
            extra_capacity: self.extra_capacity,
            spells,
            show_without_spells: self.show_without_spells,
            focus: focus_context.is_some(),
            focus_context,
            ..Caster::default()
        }
    }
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
            innate_uses: None,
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
        let mut header = pregen::activity_row(activity);
        // Foundry builds PC totals during preparation. These item fields carry NPC totals.
        header
            .facts
            .retain(|fact| !matches!(fact.label.as_str(), "Attack" | "DC" | "Focus pool"));
        casters.push(Caster {
            label: activity.title.clone(),
            entry,
            header: Some(header),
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
        let innate_uses = if innate && !cantrip {
            innate_usage(record.node_at(&spell.navigation.owners))
        } else {
            None
        };
        let expended = innate_uses.and_then(|uses| uses.remaining.map(|remaining| remaining == 0));
        for rank in ranks {
            let mut occurrence = published_spell(
                spell,
                if cantrip { Some(0) } else { rank },
                rank,
                false,
                expended,
            );
            occurrence.spell.innate_uses = innate_uses;
            occurrences.push(occurrence);
        }
    }
    occurrences
}

fn innate_usage(spell: Option<SourceNodeView<'_>>) -> Option<SheetInnateUsesView> {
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
    let count = |value: &serde_json::Number| u32::try_from(value.as_u64()?).ok();
    let remaining = uses.value.as_value().and_then(count);
    let maximum = uses.max.as_value().and_then(count);
    (remaining.is_some() || maximum.is_some()).then_some(SheetInnateUsesView { remaining, maximum })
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
            innate_uses: None,
        },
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
            casting_slot_fields(slots)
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
        capacity_kind: None,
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
    fn projects_capacity_by_casting_mode_while_preserving_reported_counts() {
        let json = serde_json::json!({
            "success": true,
            "build": {
                "name": "Atlas", "level": 4,
                "spellCasters": [
                    {"name":"Prepared", "spellcastingType":"prepared", "perDay":[5,2],
                     "spells":[{"spellLevel":0,"list":["Light"]}]},
                    {"name":"Spontaneous", "spellcastingType":"spontaneous", "perDay":[5,2],
                     "spells":[{"spellLevel":0,"list":["Light"]}]},
                    {"name":"Innate", "spellcastingType":"innate", "innate":true, "perDay":[0,2],
                     "spells":[{"spellLevel":0,"list":["Light"]},{"spellLevel":1,"list":["Fear"]}]}
                ],
            },
        });
        let sheet = read_sheet(&json.to_string()).unwrap();
        let model = normalize::pathbuilder(&sheet, None, None).unwrap();
        let mut browser = Vec::new();
        let mechanics = pregen::prepare_mechanics(&model.actor, false);
        assemble(&mut browser, imported(&sheet, &model), Some(&mechanics));
        let mut sections = vec![section(SheetSectionKind::Magic, browser)];
        assign_occurrence_ids(&mut sections);
        finish_sheet(&mut sections, false);
        let prepared = &sections[0].groups;
        assert_eq!(
            prepared[0].spell_ranks[0].capacity_kind,
            Some(SheetSpellCapacityKind::CantripPreparations)
        );
        assert_eq!(
            prepared[0].spell_ranks[1].capacity_kind,
            Some(SheetSpellCapacityKind::Slots)
        );
        assert!(prepared[1].spell_ranks[0].capacity_kind.is_none());
        assert_eq!(
            prepared[1].spell_ranks[1].capacity_kind,
            Some(SheetSpellCapacityKind::Slots)
        );
        assert!(
            prepared[2]
                .spell_ranks
                .iter()
                .all(|rank| rank.capacity_kind.is_none())
        );
        assert!(prepared[2].spell_ranks[1].known[0].innate_uses.is_none());
        assert!(prepared[2].rows.iter().all(|row| row.label != "Innate"));

        let report = groups(&sheet, &AbilityKeys::new());
        assert_eq!(report[2].spell_ranks[1].slots, Some(2));
        assert!(report.iter().all(|group| group.casting_mode.is_none()));
        assert!(report[2].spell_ranks[1].capacity_kind.is_none());
    }

    #[test]
    fn moves_published_focus_after_assigning_original_occurrence_ids() {
        let mut focus = group(
            "Focus entry",
            vec![compact_row("Tradition", Some("Occult".into()), Vec::new())],
        );
        focus.casting_mode = Some(SheetCastingMode::Focus);
        focus.spell_ranks.push(empty_rank(Some(1)));
        let mut sections = vec![
            section(
                SheetSectionKind::Profile,
                vec![group(
                    "Character details",
                    vec![
                        compact_row("Focus Points", Some("1".into()), Vec::new()),
                        compact_row("Resolve", Some("2".into()), Vec::new()),
                    ],
                )],
            ),
            section(SheetSectionKind::Magic, vec![focus]),
        ];
        assign_occurrence_ids(&mut sections);
        let focus_id = sections[0].groups[0].rows[0].occurrence_id.clone();
        let resolve_id = sections[0].groups[0].rows[1].occurrence_id.clone();
        place_published_focus_pool(&mut sections);

        assert_eq!(sections[0].groups[0].rows[0].occurrence_id, resolve_id);
        assert_eq!(sections[1].groups[0].label, "Focus entry");
        assert_eq!(sections[1].groups[1].rows[0].occurrence_id, focus_id);
        assert_eq!(
            sections[1].groups[1].rows[0].summary_value.as_deref(),
            Some("1")
        );
    }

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
        let mut read = Vec::new();
        let mechanics = pregen::prepare_mechanics(&adapted.actor, false);
        assemble(&mut read, imported(&sheet, &adapted), Some(&mechanics));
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
