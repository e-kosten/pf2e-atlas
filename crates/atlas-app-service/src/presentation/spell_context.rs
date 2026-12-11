//! Casting rank comes from a selected occurrence, not merely the spell's identity.
use super::*;
use atlas_foundry_model::SourcePresence;
use atlas_foundry_model::generated::*;
use atlas_record::source_record::casting_slot_fields;

fn override_rank(value: &SourcePresence<serde_json::Number>) -> Result<Option<u8>, ()> {
    match value {
        SourcePresence::Missing | SourcePresence::Null => Ok(None),
        SourcePresence::Value(value) => value
            .as_u64()
            .filter(|rank| (1..=10).contains(rank))
            .map(|rank| Some(rank as u8))
            .ok_or(()),
        SourcePresence::Invalid(_) => Err(()),
    }
}

pub(crate) fn base_rank(source: &SpellSource) -> Option<u8> {
    source
        .system
        .as_value()?
        .level
        .as_value()?
        .value
        .as_value()?
        .as_u64()
        .filter(|rank| (1..=10).contains(rank))
        .map(|rank| rank as u8)
}

pub(crate) enum CastingResolution {
    Plain(Option<u8>),
    Spell(SpellResolution),
}

impl CastingResolution {
    pub(crate) fn value(&self) -> Option<u8> {
        match self {
            Self::Plain(rank) => *rank,
            Self::Spell(spell) => match spell.rank {
                SpellRank::Selected { rank, .. } => Some(rank),
                _ => None,
            },
        }
    }

    pub(crate) fn unavailable(&self) -> bool {
        matches!(self, Self::Spell(spell) if matches!(spell.rank, SpellRank::NoActorLevel | SpellRank::Unavailable { .. }))
    }

    pub(crate) fn effective_spell(&self) -> Option<&SpellSource> {
        match self {
            Self::Spell(SpellResolution {
                rank: SpellRank::Selected { source, .. },
                ..
            }) => Some(source),
            _ => None,
        }
    }
}

pub(crate) struct SpellResolution {
    pub(crate) rank: SpellRank,
    offered: Vec<u8>,
    encounter_default: bool,
}

pub(crate) enum SpellRank {
    Unselected,
    NoActorLevel,
    Selected { rank: u8, source: Box<SpellSource> },
    Unavailable { rank: u8, reason: String },
}

impl SpellResolution {
    pub(crate) fn multiple(&self) -> bool {
        self.offered.len() > 1
    }

    pub(crate) fn navigation_rank(&self) -> Option<u8> {
        match self.offered.as_slice() {
            [rank] if !self.encounter_default => Some(*rank),
            _ => None,
        }
    }

    pub(crate) fn resolve(
        record: &SourceBackedRecord,
        source: &SpellSource,
        requested: Option<u8>,
        context: RankContext,
    ) -> crate::AppServiceResult<Self> {
        if let Some(rank) = requested
            && (!(1..=10).contains(&rank) || base_rank(source).is_some_and(|base| rank < base))
        {
            return Err(crate::AppServiceError::invalid_request(
                "Choose a spell rank from its original rank through 10.",
            ));
        }
        Ok(Self::resolve_rank(record, source, requested, context))
    }

    pub(crate) fn authored_default(record: &SourceBackedRecord, source: &SpellSource) -> Self {
        Self::resolve_rank(record, source, None, RankContext::Authored)
    }

    fn resolve_rank(
        record: &SourceBackedRecord,
        source: &SpellSource,
        requested: Option<u8>,
        context: RankContext,
    ) -> Self {
        let (offered, encounter_default) = rank_selection(record, source, context);
        let rank = match requested.or_else(|| (offered.len() == 1).then(|| offered[0])) {
            Some(rank) => match super::spell_rank::heighten(source, rank) {
                Ok(source) => SpellRank::Selected {
                    rank,
                    source: Box::new(source),
                },
                Err(reason) => SpellRank::Unavailable { rank, reason },
            },
            None if encounter_default => SpellRank::NoActorLevel,
            None => SpellRank::Unselected,
        };
        Self {
            rank,
            offered,
            encounter_default,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RankContext {
    Authored,
    Encounter(Option<i64>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RankBasis {
    Fixed(Vec<u8>),
    Automatic { base: u8, override_rank: Option<u8> },
    Unavailable,
}

impl RankBasis {
    pub(crate) fn ranks(&self, level: Option<f64>) -> Vec<u8> {
        match self {
            Self::Fixed(ranks) => ranks.clone(),
            Self::Automatic {
                base,
                override_rank,
            } => override_rank
                .or_else(|| level.map(|v| (v / 2.0).ceil().clamp(1.0, 10.0) as u8))
                .map(|rank| vec![rank.max(*base)])
                .unwrap_or_default(),
            Self::Unavailable => vec![],
        }
    }
}

pub(crate) fn ranks(record: &SourceBackedRecord, source: &SpellSource) -> Vec<u8> {
    rank_selection(record, source, RankContext::Authored).0
}

/// Returns the offered ranks and whether the encounter default uses live actor level.
pub(crate) fn rank_selection(
    record: &SourceBackedRecord,
    source: &SpellSource,
    context: RankContext,
) -> (Vec<u8>, bool) {
    // A consumable's nested spell has its own authored casting context.
    let mut direct_actor_spell = false;
    record.visit_immediate_actor_items(|_, _, item| {
        if let ItemSourceView::SpellSource(candidate) = item {
            direct_actor_spell |= std::ptr::eq(candidate, source);
        }
    });
    let parent = record.node_at(&[]).filter(|_| direct_actor_spell);
    let basis = rank_basis(record, source, direct_actor_spell);
    ranks_in_context(parent, basis, context)
}

pub(crate) fn actor_spell_rank_selection(
    record: &SourceBackedRecord,
    source: &SpellSource,
    entry: Option<&SpellcastingEntrySystemSource>,
    context: RankContext,
) -> (Vec<u8>, bool) {
    ranks_in_context(
        record.node_at(&[]),
        rank_basis_with_entry(source, true, entry),
        context,
    )
}

fn ranks_in_context(
    parent: Option<SourceNodeView<'_>>,
    basis: RankBasis,
    context: RankContext,
) -> (Vec<u8>, bool) {
    if let RankContext::Encounter(level) = context
        && matches!(
            parent,
            Some(SourceNodeView::Actor(ActorSourcePF2e::NPCSource(_)))
        )
        && matches!(basis, RankBasis::Automatic { .. })
    {
        return (basis.ranks(level.map(|level| level as f64)), true);
    }
    let level = parent.and_then(|parent| {
        SourceQueryView {
            source: parent,
            pack_id: "",
            pack_label: "",
        }
        .actor()
        .level()
        .value()
        .and_then(|n| n.as_f64())
    });
    (basis.ranks(level), false)
}

pub(crate) fn rank_basis(
    record: &SourceBackedRecord,
    source: &SpellSource,
    direct_actor_spell: bool,
) -> RankBasis {
    let entry = direct_actor_spell
        .then(|| authored_casting_entry(record, source))
        .flatten();
    rank_basis_with_entry(source, direct_actor_spell, entry)
}

fn authored_casting_entry<'a>(
    record: &'a SourceBackedRecord,
    source: &SpellSource,
) -> Option<&'a SpellcastingEntrySystemSource> {
    let entry_id = source
        .system
        .as_value()?
        .location
        .as_value()?
        .value
        .as_value()?;
    let mut matches = 0;
    let mut resolved = None;
    record.visit_immediate_actor_items(|_, _, item| {
        if let ItemSourceView::SpellcastingEntrySource(entry) = item
            && entry._id.as_value() == Some(entry_id)
        {
            matches += 1;
            resolved = entry.system.as_value();
        }
    });
    (matches == 1).then_some(resolved).flatten()
}

fn rank_basis_with_entry(
    source: &SpellSource,
    direct_actor_spell: bool,
    entry: Option<&SpellcastingEntrySystemSource>,
) -> RankBasis {
    let Some(base) = base_rank(source) else {
        return RankBasis::Unavailable;
    };
    let Some(system) = source.system.as_value() else {
        return RankBasis::Unavailable;
    };
    if !direct_actor_spell {
        return match system.location.as_value().map_or_else(
            || {
                if matches!(system.location, SourcePresence::Invalid(_)) {
                    Err(())
                } else {
                    Ok(None)
                }
            },
            |location| override_rank(&location.heightened_level),
        ) {
            Ok(rank) => RankBasis::Fixed(vec![rank.unwrap_or(base).max(base)]),
            Err(()) => RankBasis::Unavailable,
        };
    }
    if matches!(system.location, SourcePresence::Invalid(_)) {
        return RankBasis::Unavailable;
    }
    let location = system.location.as_value();
    let automatic = system
        .traits
        .as_value()
        .and_then(|t| t.value.as_value())
        .is_some_and(|traits| {
            traits
                .iter()
                .any(|t| matches!(t.as_str(), "cantrip" | "focus"))
        });
    if automatic {
        let rank = location.map_or(Ok(None), |l| override_rank(&l.auto_heighten_level));
        let rank = rank.and_then(|rank| {
            if rank.is_some() {
                return Ok(rank);
            }
            match entry.map(|e| &e.auto_heighten_level) {
                Some(SourcePresence::Value(value)) => override_rank(&value.value),
                Some(SourcePresence::Invalid(_)) => Err(()),
                _ => Ok(None),
            }
        });
        return match rank {
            Ok(override_rank) => RankBasis::Automatic {
                base,
                override_rank,
            },
            Err(()) => RankBasis::Unavailable,
        };
    }
    if let Some(entry) = entry
        && entry.prepared.as_value().and_then(|p| p.value.as_value())
            == Some(&SpellCollectionTypeSourceValue::Prepared)
        && let Some(slots) = entry.slots.as_value()
    {
        let mut ranks = vec![];
        for (rank, slot) in (0u8..).zip(casting_slot_fields(slots)) {
            if slot
                .as_value()
                .and_then(|s| s.prepared.as_value())
                .is_some_and(|slots| {
                    slots.iter().any(|s| {
                        s.id.as_value().is_some() && s.id.as_value() == source._id.as_value()
                    })
                })
            {
                ranks.push(rank.max(base));
            }
        }
        ranks.dedup();
        if !ranks.is_empty() {
            return RankBasis::Fixed(ranks);
        }
    }
    match location.map_or(Ok(None), |l| override_rank(&l.heightened_level)) {
        Ok(rank) => RankBasis::Fixed(vec![rank.unwrap_or(base).max(base)]),
        Err(()) => RankBasis::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_search::test_support::record;
    use serde_json::json;

    #[test]
    fn rejected_overrides_do_not_infer_casting_ranks() {
        for (traits, location, entry_override, expected) in [
            (
                json!(["cantrip"]),
                json!({"autoHeightenLevel":"broken"}),
                json!({"value":3}),
                vec![],
            ),
            (
                json!(["cantrip"]),
                json!({}),
                json!({"value":"broken"}),
                vec![],
            ),
            (
                json!(["cantrip"]),
                json!({"autoHeightenLevel":2.5}),
                json!({"value":3}),
                vec![],
            ),
            (
                json!([]),
                json!({"heightenedLevel":"broken"}),
                json!({}),
                vec![],
            ),
            (json!([]), json!({"heightenedLevel":11}), json!({}), vec![]),
            (json!(["cantrip"]), json!({}), json!({}), vec![5]),
            (
                json!(["cantrip"]),
                json!({"autoHeightenLevel":null}),
                json!({"value":3}),
                vec![3],
            ),
            (
                json!(["cantrip"]),
                json!({"autoHeightenLevel":4}),
                json!({"value":"broken"}),
                vec![4],
            ),
            (json!([]), json!({}), json!({}), vec![1]),
        ] {
            let mut location = location;
            location["value"] = json!("eeeeeeeeeeeeeeee");
            let input = record(
                "actors",
                "Actor",
                json!({
                    "_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"details":{"level":{"value":9}}},
                    "items":[
                        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"prepared":{"value":"innate"},"autoHeightenLevel":entry_override}},
                        {"_id":"ssssssssssssssss","type":"spell","system":{"level":{"value":1},"traits":{"value":traits},"location":location}}
                    ]
                }),
            );
            let mut visited = 0;
            input.record.visit_immediate_actor_items(|_, _, item| {
                if let ItemSourceView::SpellSource(spell) = item {
                    visited += 1;
                    assert_eq!(ranks(&input.record, spell), expected, "{location}");
                }
            });
            assert_eq!(visited, 1);
        }
    }
    #[test]
    fn unusable_casting_entries_and_nested_spells_keep_their_rank_fallbacks() {
        let input = record(
            "actors",
            "Actor",
            json!({
                "_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"details":{"level":{"value":9}}},
                "items":[
                    {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{
                        "prepared":{"value":"prepared"},
                        "slots":{"slot10":{"prepared":[{"id":"ssssssssssssssss"}]}}
                    }},
                    {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{}},
                    {"_id":"","type":"spellcastingEntry","system":{"autoHeightenLevel":{"value":10}}},
                    {"_id":"ssssssssssssssss","type":"spell","name":"Duplicate entry",
                        "system":{"level":{"value":1},"location":{"value":"eeeeeeeeeeeeeeee","heightenedLevel":3}}},
                    {"_id":"tttttttttttttttt","type":"spell","name":"Absent location",
                        "system":{"level":{"value":1},"traits":{"value":["cantrip"]}}},
                    {"_id":"uuuuuuuuuuuuuuuu","type":"spell","name":"Malformed location",
                        "system":{"level":{"value":1},"traits":{"value":["cantrip"]},"location":false}},
                    {"_id":"cccccccccccccccc","type":"consumable","system":{"spell":{
                        "_id":"nnnnnnnnnnnnnnnn","name":"Nested spell","type":"spell",
                        "system":{"level":{"value":1},"traits":{"value":["cantrip"]},
                            "location":{"value":"eeeeeeeeeeeeeeee","heightenedLevel":2}}
                    }}}
                ]
            }),
        );
        let mut visited = 0;
        input.record.visit_immediate_actor_items(|_, _, item| {
            let spell = match item {
                ItemSourceView::SpellSource(spell) => spell,
                ItemSourceView::ConsumableSource(item) => {
                    item.system.as_value().unwrap().spell.as_value().unwrap()
                }
                _ => return,
            };
            let expected = match spell.name.as_value().unwrap().as_str() {
                "Duplicate entry" => (vec![3], false),
                "Absent location" => (vec![4], true),
                "Malformed location" => (vec![], false),
                "Nested spell" => (vec![2], false),
                _ => panic!("unexpected spell"),
            };
            assert_eq!(
                rank_selection(&input.record, spell, RankContext::Encounter(Some(8))),
                expected
            );
            visited += 1;
        });
        assert_eq!(visited, 4);
    }

    #[test]
    fn live_automatic_ranks_keep_source_overrides_and_level_bounds() {
        for (spell_override, entry_override, level, expected) in [
            (None, None, Some(8), vec![4]),
            (None, None, Some(9), vec![5]),
            (None, None, None, vec![]),
            (None, None, Some(99), vec![10]),
            (None, None, Some(-1), vec![2]),
            (None, Some(6), None, vec![6]),
            (Some(3), Some(6), Some(9), vec![3]),
        ] {
            let input = record(
                "actors",
                "Actor",
                json!({
                    "_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"details":{"level":{"value":8}}},
                    "items":[
                        {"_id":"eeeeeeeeeeeeeeee","type":"spellcastingEntry","system":{"autoHeightenLevel":{"value":entry_override}}},
                        {"_id":"ssssssssssssssss","type":"spell","system":{"level":{"value":2},"traits":{"value":["cantrip"]},
                            "location":{"value":"eeeeeeeeeeeeeeee","autoHeightenLevel":spell_override}}}
                    ]
                }),
            );
            input.record.visit_immediate_actor_items(|_, _, item| {
                if let ItemSourceView::SpellSource(spell) = item {
                    assert_eq!(
                        rank_selection(&input.record, spell, RankContext::Encounter(level)),
                        (expected.clone(), true)
                    );
                }
            });
        }
    }
}
