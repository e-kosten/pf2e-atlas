//! Select complete display units, then resolve addressed effects in one snapshot.
use super::*;
use crate::{
    OutcomePage, OutcomePath, SqliteIndexReader,
    prepared_progression::{bodies, decode_list},
    progression::indexed_key,
};
use atlas_domain::ProgressionOutcome;
use atlas_record::progression::grants::{Choice, Grant};
use rusqlite::OptionalExtension;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Witness {
    broad_only: bool,
    timing: OutcomeTiming,
    pub owner: RecordKey,
    ordinal: usize,
    pub target: String,
    operation: String,
    address: Address,
}

impl Witness {
    pub(crate) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let key: String = row.get(0)?;
        Ok(Self {
            owner: RecordKey::parse(&key).map_err(|_| rusqlite::Error::InvalidQuery)?,
            ordinal: row.get(1)?,
            target: row.get(2)?,
            operation: row.get(3)?,
            broad_only: row.get(4)?,
            timing: read_timing(row, 5)?,
            address: Address::read(row, 7)?,
        })
    }
    fn resolve(self, grant: &Grant, choices: &[Choice]) -> Result<OutcomePath, IndexError> {
        let step = grant.steps.get(self.address.step).ok_or_else(stale)?;
        if step.timing != self.timing {
            return Err(stale());
        }
        let outcome = match step.effects.get(self.address.effect).ok_or_else(stale)? {
            Effect::Proficiency(p) => {
                let branch = grant.rank(choices, step, p).ok_or_else(stale)?;
                let index = match (branch.effect.members.is_empty(), self.address.member) {
                    (true, -1) => 0,
                    (false, n) if n >= 0 => n as usize,
                    _ => return Err(stale()),
                };
                let rank = branch.at(index).ok_or_else(stale)?;
                if proficiency_operation(&rank) != self.operation
                    || skill_rank_subject_key(rank.subject.clone(), rank.rank)? != self.target
                {
                    return Err(stale());
                }
                let rank = grant
                    .rank_occurrence(choices, step, rank)
                    .ok_or_else(stale)?;
                ProgressionOutcome::Proficiency(Box::new(rank))
            }
            Effect::Advancement(value) => {
                if operation(value) != Some(&self.operation)
                    || progression::capability_key(value.target())? != self.target
                {
                    return Err(stale());
                }
                ProgressionOutcome::Advancement(step.advancement(value).ok_or_else(stale)?)
            }
            Effect::Receive(receipt) => {
                let binding = receipt
                    .binding(&self.owner, step.timing)
                    .ok_or_else(stale)?;
                if self.operation != DEFERRED_GRANT
                    || binding.provider != self.owner
                    || binding.target.to_string() != self.target
                {
                    return Err(stale());
                }
                ProgressionOutcome::Deferred(binding)
            }
        };
        Ok(OutcomePath {
            record: self.owner,
            ordinal: self.ordinal,
            broad_only: self.broad_only,
            subject: self.target,
            timing: self.timing,
            outcome,
        })
    }
}

impl SqliteIndexReader {
    pub(crate) fn provider_outcomes(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<OutcomePage, IndexError> {
        let mut page = OutcomePage::default();
        self.count_statement();
        let header = self.native()?.prepare_cached(
            "SELECT p.record_id,p.choices_json,CASE WHEN ?2=0 THEN p.diagnostics_json END,
              CASE WHEN ?2=0 THEN p.unresolved_json END,
              (SELECT count(*) FROM record_progression g WHERE g.record_id=p.record_id AND g.part>0 AND g.has_proficiency=1)
             FROM records r JOIN record_progression p ON p.record_id=r.record_id AND p.part=0 WHERE r.key=?1")?
            .query_row(params![key.to_string(), offset], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, usize>(4)?,
                ))
            }).optional()?;
        let Some((id, choices, diagnostics, unresolved, count)) = header else {
            return Ok(page);
        };
        page.diagnostics = decode_list(diagnostics)?;
        page.unresolved = decode_list(unresolved)?;
        if offset < count {
            page.choices = decode_list(choices)?;
            self.count_statement();
            let mut grants = self.native()?.prepare_cached(
                "SELECT part,grant_json FROM record_progression WHERE record_id=? AND part>0 AND has_proficiency=1 ORDER BY part LIMIT ? OFFSET ?")?;
            let mut rows = grants.query(params![id, limit, offset])?;
            while let Some(row) = rows.next()? {
                let grant: Grant =
                    serde_json::from_str(row.get_ref(1)?.as_str().map_err(|_| stale())?)?;
                page.grants.insert(row.get(0)?, grant);
            }
            self.count_statement();
            let mut stmt = self.native()?.prepare_cached(
                "SELECT ?1,ordinal,target_subject,operation,0,timing,earliest_level,grant_part,step_index,effect_index,member_index
                 FROM progression_outcomes WHERE owner_record_id=?2 AND rank IS NOT NULL AND member_index=-1
                    AND grant_part IN (SELECT value FROM json_each(?3)) ORDER BY ordinal")?;
            let parts = page.grants.keys().collect::<Vec<_>>();
            for witness in stmt.query_map(
                params![key.to_string(), id, serde_json::to_string(&parts)?],
                Witness::read,
            )? {
                let witness = witness?;
                let a = witness.address;
                let grant = page.grants.get(&a.part).ok_or_else(stale)?;
                page.rank_routes
                    .insert((a.part, a.step, a.effect), page.entries.len());
                page.entries.push(witness.resolve(grant, &page.choices)?);
            }
            if offset.saturating_add(limit) < count {
                page.has_more = true;
                return Ok(page);
            }
        }
        let remaining = limit - page.grants.len();
        let (hits, more) = self.outcome_witnesses(
            &key.to_string(),
            true,
            offset.saturating_sub(count),
            remaining,
        )?;
        page.has_more = more;
        page.entries.extend(self.resolve_outcomes(hits)?);
        Ok(page)
    }

    pub(crate) fn resolve_outcomes(
        &self,
        witnesses: Vec<Witness>,
    ) -> Result<Vec<OutcomePath>, IndexError> {
        if witnesses.is_empty() {
            return Ok(vec![]);
        }
        let keys = witnesses
            .iter()
            .map(|w| (w.owner.clone(), w.address.part))
            .collect();
        self.count_statement();
        let grants = bodies(self.native()?, &keys)?;
        let owners = grants
            .iter()
            .filter_map(|((key, _), grant)| grant.choice.map(|_| key))
            .collect::<BTreeSet<_>>();
        let mut choices = BTreeMap::<RecordKey, Vec<Choice>>::new();
        if !owners.is_empty() {
            self.count_statement();
            let mut stmt = self.native()?.prepare_cached("SELECT r.key,p.choices_json FROM json_each(?1) ids JOIN records r ON r.key=ids.value
               JOIN record_progression p ON p.record_id=r.record_id AND p.part=0")?;
            let mut rows = stmt.query([serde_json::to_string(&owners)?])?;
            while let Some(row) = rows.next()? {
                choices.insert(indexed_key(row.get(0)?)?, decode_list(row.get(1)?)?);
            }
        }
        witnesses
            .into_iter()
            .map(|w| {
                let grant = grants
                    .get(&(w.owner.clone(), w.address.part))
                    .ok_or_else(stale)?;
                let definitions = choices.get(&w.owner).map_or(&[][..], Vec::as_slice);
                w.resolve(grant, definitions)
            })
            .collect()
    }
}
