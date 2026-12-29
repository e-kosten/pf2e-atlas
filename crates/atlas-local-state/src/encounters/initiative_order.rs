//! Apply the logical tie edits in request order, then persist just the final assignments.
use super::{
    EncounterParticipant, ParticipantGameplay, ParticipantKind, ReorderEncounterParticipant,
    storage,
};
use crate::{LocalStateError, LocalStateResult, revision};
use atlas_domain::ReorderPlacement;
use rusqlite::{Connection, params};
use std::collections::HashMap;

type Initiative = Option<i64>;

struct Entry {
    key: String,
    fixed: bool,
    original: (Initiative, i64),
    initiative: Initiative,
    order: i64,
    initial_revision: i64,
    revision: i64,
    edited: bool,
}

impl Entry {
    fn moved(&self) -> bool {
        self.original != (self.initiative, self.order)
    }

    fn edit(&mut self) -> LocalStateResult<()> {
        self.revision = revision::encounter(self.revision, 1)?;
        self.edited = true;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct InitiativeOrder {
    entries: Vec<Entry>,
    by_key: HashMap<String, usize>,
    // NULL is a real group here, even though SQLite's UNIQUE constraint ignores it.
    groups: HashMap<Initiative, Vec<usize>>,
}

impl InitiativeOrder {
    pub(super) fn from_roster(roster: &[EncounterParticipant]) -> Self {
        let mut order = Self::default();
        for p in roster {
            order.push(
                p.participant_key.clone(),
                p.participant_kind == ParticipantKind::InitiativeEntry,
                p.initiative,
                p.initiative_order,
                p.revision,
            );
        }
        order
    }

    /// The caller has already checked ownership. Avoid hydration for a single edit.
    pub(super) fn load(db: &Connection, encounter_id: i64) -> LocalStateResult<Self> {
        let mut statement = db.prepare(
            "SELECT participant_key, participant_kind = 'initiative_entry', initiative, initiative_order, revision
             FROM encounter_participants WHERE encounter_id=?1 ORDER BY initiative DESC, initiative_order, position"
        )?;
        let mut rows = statement.query([encounter_id])?;
        let mut order = Self::default();
        while let Some(row) = rows.next()? {
            order.push(
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            );
        }
        Ok(order)
    }

    fn push(
        &mut self,
        key: String,
        fixed: bool,
        initiative: Initiative,
        order: i64,
        revision: i64,
    ) {
        let index = self.entries.len();
        self.by_key.insert(key.clone(), index);
        self.groups.entry(initiative).or_default().push(index);
        self.entries.push(Entry {
            key,
            fixed,
            original: (initiative, order),
            initiative,
            order,
            initial_revision: revision,
            revision,
            edited: false,
        });
    }

    pub(super) fn index(&self, key: &str) -> LocalStateResult<usize> {
        self.by_key
            .get(key)
            .copied()
            .ok_or_else(|| LocalStateError::ParticipantNotFound(key.into()))
    }

    pub(super) fn compact(&mut self, group: Initiative) -> LocalStateResult<()> {
        if let Some(indices) = self.groups.get(&group) {
            for (&index, slot) in indices.iter().zip(1_i64..) {
                let entry = &mut self.entries[index];
                if entry.order != slot {
                    entry.order = slot;
                    entry.revision = revision::encounter(entry.revision, 1)?;
                }
            }
        }
        Ok(())
    }

    fn member_slot(&mut self, index: usize) -> LocalStateResult<(&mut Vec<usize>, usize)> {
        let entry = &self.entries[index];
        let missing = || LocalStateError::ParticipantNotFound(entry.key.clone());
        let indices = self.groups.get_mut(&entry.initiative).ok_or_else(missing)?;
        let slot = indices
            .iter()
            .position(|&i| i == index)
            .ok_or_else(missing)?;
        Ok((indices, slot))
    }

    fn detach(&mut self, index: usize) -> LocalStateResult<()> {
        let (indices, slot) = self.member_slot(index)?;
        indices.remove(slot);
        Ok(())
    }

    fn append(&mut self, index: usize, group: Initiative) -> LocalStateResult<()> {
        let last = self
            .groups
            .get(&group)
            .and_then(|v| v.last())
            .map_or(0, |&i| self.entries[i].order);
        let slot = if let Some(next) = successor(last) {
            next
        } else {
            self.compact(group)?;
            next_after_compaction(self.groups[&group].len())?
        };
        self.entries[index].initiative = group;
        self.entries[index].order = slot;
        self.groups.entry(group).or_default().push(index);
        Ok(())
    }

    /// An ordinary participant edit has already incremented the selected revision.
    pub(super) fn change(&mut self, index: usize, target: Initiative) -> LocalStateResult<()> {
        let old = self.entries[index].initiative;
        if old != target {
            self.detach(index)?;
            self.append(index, target)?;
            self.compact(old)?;
        }
        self.compact(target)
    }

    pub(super) fn roll(&mut self, index: usize, total: i64) -> LocalStateResult<()> {
        self.entries[index].edit()?;
        self.change(index, Some(total))
    }

    pub(super) fn drag(&mut self, request: &ReorderEncounterParticipant) -> LocalStateResult<()> {
        let index = self.index(&request.participant_key)?;
        let target = self.index(&request.target_participant_key)?;
        let group = self.entries[target].initiative;
        if group.is_none() && self.entries[index].fixed {
            return Err(LocalStateError::InvalidRollRequest(
                "Custom turns require an initiative value",
            ));
        }
        let old = self.entries[index].initiative;
        self.detach(index)?;
        let (indices, at) = self.member_slot(target)?;
        indices.insert(
            at + usize::from(request.placement == ReorderPlacement::After),
            index,
        );
        // Drag edits the initiative and explicitly assigns a new placement, even
        // if its numeric rank is unchanged. Neither depends on the staging slot.
        let entry = &mut self.entries[index];
        entry.edit()?;
        entry.initiative = group;
        entry.order = 0;
        self.compact(group)?;
        if old != group {
            self.compact(old)?;
        }
        Ok(())
    }

    pub(super) fn recover(
        &mut self,
        replacements: &[(String, ParticipantGameplay)],
    ) -> LocalStateResult<()> {
        let mut moves = vec![];
        for (key, state) in replacements {
            let index = self.index(key)?;
            if self.entries[index].initiative != state.initiative {
                self.detach(index)?;
                moves.push((index, state.initiative));
            }
        }
        // Reserve all preserved positions before any append, including members
        // later in the request that an exhausted group may have to compact.
        for (index, group) in moves {
            self.append(index, group)?;
        }
        Ok(())
    }

    pub(super) fn save(self, db: &Connection) -> LocalStateResult<()> {
        // All admitted and final orders are positive. The participant table
        // allows negative orders, so each moving row gets a distinct free slot
        // independent of both groups. A savepoint encloses both passes.
        let mut stage = db.prepare_cached(
            "UPDATE encounter_participants SET initiative_order=?1 WHERE participant_key=?2",
        )?;
        for (slot, entry) in (1_i64..).zip(self.entries.iter().filter(|entry| entry.moved())) {
            stage.execute(params![-slot, entry.key])?;
        }
        let now = storage::now_rfc3339()?;
        let mut assign = db.prepare_cached(
            "UPDATE encounter_participants SET initiative=?1, initiative_order=?2,
             revision=?3, updated_at=COALESCE(?4,updated_at) WHERE participant_key=?5",
        )?;
        let mut revise = db.prepare_cached(
            "UPDATE encounter_participants SET revision=?1, updated_at=COALESCE(?2,updated_at) WHERE participant_key=?3"
        )?;
        for entry in self.entries {
            let edited_at = entry.edited.then_some(&now);
            if entry.moved() {
                assign.execute(params![
                    entry.initiative,
                    entry.order,
                    entry.revision,
                    edited_at,
                    entry.key
                ])?;
            } else if entry.revision != entry.initial_revision {
                revise.execute(params![entry.revision, edited_at, entry.key])?;
            }
        }
        Ok(())
    }
}

pub(super) fn successor(slot: i64) -> Option<i64> {
    slot.checked_add(1).filter(|&n| n < i64::MAX)
}

pub(super) fn next_after_compaction(count: usize) -> LocalStateResult<i64> {
    i64::try_from(count)
        .ok()
        .and_then(successor)
        .ok_or(LocalStateError::SavedRange("participant order"))
}
