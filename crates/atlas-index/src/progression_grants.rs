//! One directed award lookup. Page neighbors first and load only the
//! addressed effects of the visible occurrences in a second batch.
use crate::{
    IndexError, ProgressionAccessKind, SourceRelationshipDirection, SqliteIndexReader,
    prepared_progression::bodies, progression::indexed_key, reference_pack_applies,
};
use atlas_domain::{DeferredGrant, RecordKey};
use atlas_record::{
    progression::{
        awards::{PreparedReceipt, ReceiptLane},
        grants::Effect,
    },
    source_content::SourceContentLocator,
};
use rusqlite::{Row, params};

#[derive(Debug, PartialEq, Eq)]
pub struct ProgressionAward {
    pub owner: RecordKey,
    pub receipt: PreparedReceipt,
    pub earlier: Option<DeferredGrant>,
    pub(crate) edge: i64,
}

impl ProgressionAward {
    pub fn public_id(&self) -> String {
        format!("grant:{}", self.receipt.field)
    }

    pub fn neighbor(&self, direction: SourceRelationshipDirection) -> &RecordKey {
        match direction {
            SourceRelationshipDirection::Incoming => &self.owner,
            SourceRelationshipDirection::Outgoing => &self.receipt.target,
        }
    }

    pub fn evidence(&self) -> SourceContentLocator {
        SourceContentLocator {
            record: self.owner.clone(),
            owners: vec![],
            field: self.receipt.field.clone(),
        }
    }

    pub fn access_kind(&self) -> Option<ProgressionAccessKind> {
        match self.receipt.lane {
            ReceiptLane::Fixed => Some(ProgressionAccessKind::FixedGrant),
            ReceiptLane::Scheduled => Some(ProgressionAccessKind::ScheduledGrant),
            _ => None,
        }
    }
}

struct AwardWitness {
    neighbor: RecordKey,
    target: RecordKey,
    lane: String,
    role: Option<String>,
    field: String,
    occurrence: Option<String>,
    address: (RecordKey, usize, usize, usize),
    edge: i64,
}

fn witness(row: &Row<'_>) -> Result<AwardWitness, IndexError> {
    Ok(AwardWitness {
        neighbor: indexed_key(row.get(0)?)?,
        address: (
            indexed_key(row.get(1)?)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
        ),
        edge: row.get(5)?,
        target: indexed_key(row.get(6)?)?,
        lane: row.get(7)?,
        role: row.get(8)?,
        field: row.get(9)?,
        occurrence: row.get(10)?,
    })
}

impl SqliteIndexReader {
    pub(crate) fn progression_pack_applies(&self, key: &RecordKey) -> bool {
        reference_pack_applies(
            self.context().reference_preparation.as_ref(),
            "pf2e",
            key.pack().as_str(),
        )
    }

    pub(super) fn incident_awards(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        lane: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<ProgressionAward>, bool), IndexError> {
        let (near, far) = match direction {
            SourceRelationshipDirection::Incoming => ("target_record_id", "source_record_id"),
            SourceRelationshipDirection::Outgoing => ("source_record_id", "target_record_id"),
        };
        let requested = limit.saturating_add(1).min(i64::MAX as usize);
        let sql=format!(
            "WITH edges AS MATERIALIZED (
                SELECT other.key neighbor,source.key owner,e.grant_part,e.step_index,e.effect_index,e.edge_id,
                       other.level,other.name_lookup_key,e.ordinal,destination.key AS target,
                       e.lane,e.role,e.field_path,e.occurrence_path
                FROM progression_edges e JOIN records other ON other.record_id=e.{far}
                JOIN records source ON source.record_id=e.source_record_id
                JOIN records destination ON destination.record_id=e.target_record_id
                WHERE e.kind='award' AND e.{near}=(SELECT record_id FROM records WHERE key=?1) AND {lane}
            ), visible AS (
                SELECT DISTINCT neighbor,level,name_lookup_key FROM edges
                ORDER BY level IS NULL,level,name_lookup_key,neighbor LIMIT ?2 OFFSET ?3
            )
            SELECT e.neighbor,e.owner,e.grant_part,e.step_index,e.effect_index,e.edge_id,
                   e.target,e.lane,e.role,e.field_path,e.occurrence_path
            FROM visible v JOIN edges e ON e.neighbor=v.neighbor
            ORDER BY v.level IS NULL,v.level,v.name_lookup_key,v.neighbor,e.ordinal");
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params![key.to_string(), requested, offset])?;
        let mut selected = Vec::new();
        let mut groups = 0;
        while let Some(row) = rows.next()? {
            let current = witness(row)?;
            if selected
                .last()
                .is_none_or(|previous: &AwardWitness| previous.neighbor != current.neighbor)
            {
                groups += 1;
                if groups > limit {
                    break;
                }
            }
            selected.push(current);
        }
        Ok((self.awards(selected)?, groups > limit))
    }

    fn awards(&self, witnesses: Vec<AwardWitness>) -> Result<Vec<ProgressionAward>, IndexError> {
        if witnesses.is_empty() {
            return Ok(Vec::new());
        }
        let keys = witnesses
            .iter()
            .map(|w| (w.address.0.clone(), w.address.1))
            .collect();
        self.count_statement();
        let grants = bodies(self.native()?, &keys)?;
        let mut seen = std::collections::BTreeSet::new();
        witnesses
            .into_iter()
            .map(|w| {
                let (owner, part, step, effect) = w.address;
                let invalid = || IndexError::Invalid("unresolved or repeated award witness".into());
                let (key, grant) = grants.get_key_value(&(owner, part)).ok_or_else(invalid)?;
                if !seen.insert((key, step, effect)) {
                    return Err(invalid());
                }
                let step = grant.steps.get(step).ok_or_else(invalid)?;
                let Some(Effect::Receive(award)) = step.effects.get(effect) else {
                    return Err(invalid());
                };
                let receipt = award.at(step);
                if receipt.target != w.target
                    || receipt.lane.as_str() != w.lane
                    || receipt.role.as_str() != w.role.as_deref()
                    || receipt.field != w.field
                    || receipt.occurrence != w.occurrence
                {
                    return Err(IndexError::Invalid(
                        "addressed receipt disagrees with its award witness".into(),
                    ));
                }
                Ok(ProgressionAward {
                    owner: key.0.clone(),
                    earlier: award.binding(&key.0, step.timing),
                    receipt,
                    edge: w.edge,
                })
            })
            .collect()
    }

    /// The pool picker needs membership alone. Do not decode the bodies of
    /// all class features just to advertise the pool.
    pub fn progression_grant_kinds(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<ProgressionAccessKind>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT DISTINCT lane FROM progression_edges WHERE kind='award' AND lane IN ('fixed','scheduled')
             AND source_record_id=(SELECT record_id FROM records WHERE key=?1)")?;
        let values =
            stmt.query_map([key.to_string()], |row| match row.get_ref(0)?.as_str()? {
                "fixed" => Ok(ProgressionAccessKind::FixedGrant),
                "scheduled" => Ok(ProgressionAccessKind::ScheduledGrant),
                _ => Err(rusqlite::Error::InvalidQuery),
            })?;
        Ok(values.collect::<Result<_, _>>()?)
    }

    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
    ) -> Result<Vec<ProgressionAward>, IndexError> {
        let (mut awards, _) = self.incident_awards(
            key,
            direction,
            "e.lane IN ('fixed','scheduled')",
            0,
            usize::MAX,
        )?;
        awards.sort_by_key(|a| a.edge);
        Ok(awards)
    }

    pub(crate) fn progression_grants_by_id(
        &self,
        ids: &[i64],
    ) -> Result<Vec<ProgressionAward>, IndexError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT t.key,s.key,e.grant_part,e.step_index,e.effect_index,e.edge_id,
                    t.key,e.lane,e.role,e.field_path,e.occurrence_path
             FROM json_each(?1) ids JOIN progression_edges e ON e.edge_id=ids.value
             JOIN records s ON s.record_id=e.source_record_id
             JOIN records t ON t.record_id=e.target_record_id
             WHERE e.kind='award' AND e.lane IN ('fixed','scheduled') ORDER BY ids.key",
        )?;
        let mut rows = statement.query([serde_json::to_string(ids)?])?;
        let mut selected = Vec::new();
        while let Some(row) = rows.next()? {
            selected.push(witness(row)?);
        }
        if selected.len() != ids.len() {
            return Err(IndexError::Invalid("missing progression award".into()));
        }
        self.awards(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SourceRelationshipDirection::{Incoming, Outgoing},
        test_support::open_reader,
    };

    #[test]
    #[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
    fn fighter_schedule_and_substituted_heritage_use_only_prepared_awards() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = open_reader(&path).unwrap();
        let fighter = "classes:8zn3cD6GSmoo1LW4".parse().unwrap();
        let strike: RecordKey = "classfeatures:hmShTfPOcTaKgbf4".parse().unwrap();
        reader.reset_read_metrics();
        assert!(
            reader
                .progression_class_feat_levels(&fighter)
                .unwrap()
                .contains(&1)
        );
        let checked = reader
            .checked_progression_grants(&fighter, Outgoing)
            .unwrap();
        assert!(checked.iter().any(|grant| grant.access_kind()
            == Some(ProgressionAccessKind::ScheduledGrant)
            && grant.receipt.target == strike
            && grant.receipt.level == Some(1)
            && grant.receipt.field == "/system/items/EYY9w/uuid"));
        let owner = RecordKey::parse("heritages:PQuJEYI0UFl8W7fH").unwrap();
        let first = reader
            .read_declared_grant_paths(&owner, Outgoing, 0, 1)
            .unwrap();
        let second = reader
            .read_declared_grant_paths(&owner, Outgoing, 1, 1)
            .unwrap();
        assert!(first.has_more && !second.has_more);
        assert_ne!(
            first.entries[0].receipt.target,
            second.entries[0].receipt.target
        );
        for entry in first.entries.iter().chain(&second.entries) {
            let pair = entry.receipt.terms.substitution.as_ref().unwrap();
            assert_eq!(
                entry.receipt.occurrence.is_some(),
                entry.receipt.target == pair.replacement
            );
            let reverse = reader
                .read_declared_grant_paths(&entry.receipt.target, Incoming, 0, 50)
                .unwrap();
            let matches = reverse
                .entries
                .iter()
                .filter(|p| p.owner == owner)
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].receipt, entry.receipt);
        }
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }
}
