use std::collections::BTreeMap;

use atlas_app_model::{
    ActorActivityKindView, ActorActivityView, SheetGroupView, SheetSpellRankView, SheetSpellView,
};
use atlas_domain::OwnedContentLocator;
use atlas_foundry_model::generated::SpellSlotData;
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};

use super::{activity_row, group, number};

pub(super) fn project(
    record: &SourceBackedRecord,
    activities: &[&ActorActivityView],
) -> Vec<SheetGroupView> {
    let entries = activities
        .iter()
        .copied()
        .filter(|activity| activity.kind == ActorActivityKindView::CastingEntry);
    let mut spells: Vec<_> = activities
        .iter()
        .copied()
        .filter(|activity| activity.kind == ActorActivityKindView::Spell)
        .collect();
    let mut groups = Vec::new();
    for entry in entries {
        let slots = casting_slots(record, &entry.navigation.owners);
        let mut casting = group(&entry.title, vec![activity_row(entry)]);
        casting.spell_ranks = ranked_spells(
            spells.extract_if(.., |spell| {
                spell.casting_entry.as_ref() == Some(&entry.navigation)
            }),
            &slots,
        );
        groups.push(casting);
    }
    let mut other = group("Other spells", Vec::new());
    other.spell_ranks = ranked_spells(spells, &[]);
    groups.push(other);
    groups
}

fn casting_slots<'a>(
    record: &'a SourceBackedRecord,
    owners: &[OwnedContentLocator],
) -> Vec<(u8, &'a SpellSlotData)> {
    let Some(SourceNodeView::Item(ItemSourceView::SpellcastingEntrySource(entry))) =
        record.node_at(owners)
    else {
        return Vec::new();
    };
    crate::character_sheet::magic::casting_slots(entry).collect()
}

fn ranked_spells<'a>(
    spells: impl IntoIterator<Item = &'a ActorActivityView>,
    slots: &[(u8, &SpellSlotData)],
) -> Vec<SheetSpellRankView> {
    let mut buckets = BTreeMap::new();
    for spell in spells {
        let cantrip = spell.traits.iter().any(|badge| badge.value == "cantrip");
        let sources = spell
            .authored_cast_rank
            .value
            .as_ref()
            .or(spell.base_rank.value.as_ref())
            .and_then(|value| value.as_u64())
            .and_then(|value| u8::try_from(value).ok())
            .filter(|rank| *rank <= 10);
        let known_rank = sources.or(spell.navigation.spell_rank);
        let identity = spell
            .navigation
            .owners
            .last()
            .and_then(|locator| match &locator.identity {
                atlas_domain::OwnedContentIdentity::Stable(id) => Some(id),
                _ => None,
            });
        let mut has_preparations = false;
        if let Some(spell_id) = identity {
            for (rank, slot) in slots {
                let Some(prepared) = slot.prepared.as_value() else {
                    continue;
                };
                for prepared in prepared
                    .iter()
                    .filter(|prepared| prepared.id.as_value() == Some(spell_id))
                {
                    has_preparations = true;
                    let destination = if cantrip && *rank == 0 {
                        spell
                            .navigation
                            .spell_rank
                            .or_else(|| spell.casting_ranks.first().copied())
                            .or(known_rank)
                    } else {
                        // Preserve the authored slot location while opening
                        // at the same legal rank as the checked record reader.
                        spell
                            .base_rank
                            .value
                            .as_ref()
                            .and_then(|base| base.as_u64())
                            .and_then(|base| u8::try_from(base).ok())
                            .map(|base| (*rank).max(base))
                            .filter(|rank| (1..=10).contains(rank))
                    };
                    spell_bucket(&mut buckets, Some(*rank))
                        .prepared
                        .push(spell_occurrence(
                            spell,
                            destination,
                            prepared.expended.as_value().copied(),
                        ));
                }
            }
        }
        // Slot ranks are exact prepared occurrences, not additional spells
        // known at those ranks.
        let known_ranks: Vec<_> = if has_preparations || spell.casting_ranks.is_empty() {
            vec![known_rank]
        } else {
            spell.casting_ranks.iter().copied().map(Some).collect()
        };
        for rank in known_ranks {
            let placement = if cantrip { Some(0) } else { rank };
            spell_bucket(&mut buckets, placement)
                .known
                .push(spell_occurrence(spell, rank, None));
        }
    }
    for (rank, slot) in slots {
        let maximum = number(&slot.max);
        let remaining = number(&slot.value);
        let existing_rank = buckets.contains_key(&Some(*rank));
        if existing_rank
            || maximum.is_some_and(|max| max > 0)
            || remaining.is_some_and(|remaining| remaining > 0)
        {
            let bucket = spell_bucket(&mut buckets, Some(*rank));
            bucket.slots = maximum;
            bucket.remaining_slots = remaining;
        }
    }
    let mut ranks: Vec<_> = buckets.into_iter().collect();
    ranks.sort_by_key(|(rank, _)| rank.unwrap_or(u8::MAX));
    ranks.into_iter().map(|(_, bucket)| bucket).collect()
}

fn spell_bucket(
    ranks: &mut BTreeMap<Option<u8>, SheetSpellRankView>,
    rank: Option<u8>,
) -> &mut SheetSpellRankView {
    ranks
        .entry(rank)
        .or_insert_with(|| crate::character_sheet::magic::empty_rank(rank.map(i64::from)))
}

fn spell_occurrence(
    spell: &ActorActivityView,
    rank: Option<u8>,
    expended: Option<bool>,
) -> SheetSpellView {
    let mut navigation = spell.navigation.clone();
    navigation.spell_rank = rank;
    SheetSpellView {
        label: spell.title.clone(),
        count: 1,
        ability_key: None,
        navigation: Some(navigation),
        expended,
    }
}
