//! Skip empty families when reading many first-page witnesses together.
//! These tests are conservative. A positive answer always uses the same
//! authorized, paged reader as opening an individual record.
use super::*;

#[derive(Clone)]
pub struct DirectionProbe {
    pub(super) owner: RecordKey,
    pub declared: bool,
    pub incoming_outcomes: bool,
    pub companion_choices: bool,
    pub companion_provider: bool,
    pub(in crate::progression_paths) facts: (bool, bool),
}

impl SqliteIndexReader {
    pub(super) fn direction_probes(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, DirectionProbe>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let sql = format!(
            "WITH endpoints AS MATERIALIZED (
            SELECT json_extract(step.value,'$.source') AS source,
                   json_extract(step.value,'$.target') AS target
            FROM record_progression p, json_each(p.companions_json) c,
                 json_each(c.value,'$[1].paths') path, json_each(path.value) step
            WHERE p.part=0 AND p.companions_json IS NOT NULL
        )
        SELECT r.key,
               EXISTS(SELECT 1 FROM progression_edges e WHERE e.kind='award'
                      AND e.lane='declared' AND e.source_record_id=r.record_id)
               OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.kind='award'
                      AND e.lane='declared' AND e.target_record_id=r.record_id),
               EXISTS(SELECT 1 FROM progression_outcomes e WHERE e.target_subject=r.key
                      AND e.operation<>'spell_receipt'),
               EXISTS(SELECT 1 FROM endpoints e WHERE r.key IN (e.source, e.target)),
               EXISTS(SELECT 1 FROM record_progression p
                      WHERE p.record_id=r.record_id AND p.part=0 AND p.companions_json IS NOT NULL),
               {}
        FROM json_each(?1) k CROSS JOIN records r ON r.key=k.value",
            facts::LOCAL_FACTS
        );
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query([serde_json::to_string(keys)?])?;
        let mut result = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let owner = indexed_key(row.get(0)?)?;
            result.insert(
                owner.clone(),
                DirectionProbe {
                    owner,
                    declared: row.get(1)?,
                    incoming_outcomes: row.get(2)?,
                    companion_choices: row.get(3)?,
                    companion_provider: row.get(4)?,
                    facts: (row.get(5)?, row.get(6)?),
                },
            );
        }
        Ok(result)
    }
}
