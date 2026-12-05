//! Graph-only paths for typed subjects and general declared-grant evidence.
use crate::{
    IndexError, PrerequisiteDependent, ProgressionPage, SourceRelationshipDirection,
    SqliteIndexReader,
    progression::{indexed_key, page, query_limit},
};
use atlas_domain::RecordKey;
use rusqlite::params;

pub struct SkillGrantPath {
    pub record: RecordKey,
    pub subject: String,
    pub field: String,
}

pub struct DeclaredGrantPath {
    pub record: RecordKey,
    pub owner: RecordKey,
    pub field: String,
}

impl SqliteIndexReader {
    pub fn has_progression_subject(&self, subject: &str) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(
                "SELECT 1 WHERE
             EXISTS(SELECT 1 FROM progression_edges WHERE source_subject=?1)
             OR EXISTS(SELECT 1 FROM progression_edges WHERE target_subject=?1)",
            )?
            .exists([subject])?)
    }

    pub fn read_subject_dependents(
        &self,
        subject: &str,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, IndexError> {
        let requested = query_limit(limit)?;
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT r.key,json_group_array(e.occurrence_path ORDER BY e.ordinal)
             FROM progression_edges e JOIN records r ON r.record_id=e.target_record_id
             WHERE e.kind='prerequisite' AND e.source_subject=?1
             GROUP BY r.record_id ORDER BY r.level IS NULL,r.level,r.name_lookup_key,r.key
             LIMIT ?2 OFFSET ?3",
        )?;
        let rows = statement.query_map(params![subject, requested, offset], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let entries = rows
            .map(|row| {
                let (key, paths) = row?;
                Ok(PrerequisiteDependent {
                    record_key: indexed_key(key)?,
                    leaf_paths: serde_json::from_str(&paths)?,
                })
            })
            .collect::<Result<_, IndexError>>()?;
        Ok(page(entries, limit))
    }

    pub fn read_subject_references(&self, subject: &str) -> Result<Vec<RecordKey>, IndexError> {
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT DISTINCT r.key FROM progression_edges e
             JOIN records r ON r.record_id=e.referenced_record_id
             WHERE e.kind='prerequisite' AND e.source_subject=?1 ORDER BY r.key",
        )?;
        statement
            .query_map([subject], |row| row.get::<_, String>(0))?
            .map(|row| indexed_key(row?))
            .collect()
    }

    pub fn read_skill_grant_paths(
        &self,
        record: Option<&RecordKey>,
        subject: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<SkillGrantPath>, IndexError> {
        let requested = query_limit(limit)?;
        self.count_statement();
        let predicate = if record.is_some() {
            "r.key=?1"
        } else {
            "e.target_subject=?1"
        };
        let mut statement = self.native()?.prepare_cached(&format!(
            "SELECT r.key,e.target_subject,e.field_path FROM progression_edges e
             JOIN records r ON r.record_id=e.source_record_id
             WHERE e.kind='skill_grant' AND {predicate}
             ORDER BY r.level IS NULL,r.level,r.name_lookup_key,r.key,e.ordinal
             LIMIT ?2 OFFSET ?3",
        ))?;
        let anchor = record
            .map(ToString::to_string)
            .or_else(|| subject.map(str::to_owned))
            .ok_or_else(|| IndexError::Invalid("skill grant path requires an anchor".into()))?;
        let rows = statement.query_map(params![anchor, requested, offset], |row| {
            Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?))
        })?;
        let entries = rows
            .map(|row| {
                let (record, subject, field) = row?;
                Ok(SkillGrantPath {
                    record: indexed_key(record)?,
                    subject,
                    field,
                })
            })
            .collect::<Result<_, IndexError>>()?;
        Ok(page(entries, limit))
    }

    pub fn read_declared_grant_paths(
        &self,
        anchor: &RecordKey,
        direction: SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<DeclaredGrantPath>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(policy) = self
            .context()
            .reference_preparation
            .as_ref()
            .filter(|policy| policy.source_package.as_deref() == Some("pf2e"))
        else {
            return Ok(page(Vec::new(), limit));
        };
        let pack_systems = serde_json::to_string(&policy.pack_systems)?;
        let (near, far) = match direction {
            SourceRelationshipDirection::Incoming => ("t", "s"),
            SourceRelationshipDirection::Outgoing => ("s", "t"),
        };
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&format!(
            "SELECT {far}.key,s.key,o.field_path
             FROM relationship_occurrences o
             JOIN records s ON s.record_id=o.record_id
             JOIN records t ON t.record_id=o.target_record_id
             WHERE {near}.key=?1 AND o.kind='DeclaredGrant' AND o.origin='structured'
               AND o.resolution='resolved_record' AND o.owners_json='[]' AND s.record_id<>t.record_id
               AND s.document_kind<>'Macro' AND t.document_kind<>'Macro'
               AND NOT EXISTS(
                   SELECT 1 FROM progression_edges e
                   WHERE e.kind='spell_access' AND e.source_record_id=s.record_id
                     AND e.target_record_id=t.record_id
                     AND json_extract(e.mechanism_json,'$.mechanism.supporting_rule.record')=s.key
                     AND json_extract(e.mechanism_json,'$.mechanism.supporting_rule.field')=o.field_path
               )
               AND NOT EXISTS(SELECT 1 FROM json_each(?4) policy
                 WHERE policy.key IN (s.pack_id,t.pack_id) AND policy.value IS NOT 'pf2e')
             ORDER BY {far}.level IS NULL,{far}.level,{far}.name_lookup_key,{far}.key,o.ordinal
             LIMIT ?2 OFFSET ?3",
        ))?;
        let rows = statement.query_map(
            params![anchor.to_string(), requested, offset, pack_systems],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                ))
            },
        )?;
        let entries = rows
            .map(|row| {
                let (record, owner, field) = row?;
                Ok(DeclaredGrantPath {
                    record: indexed_key(record)?,
                    owner: indexed_key(owner)?,
                    field,
                })
            })
            .collect::<Result<_, IndexError>>()?;
        Ok(page(entries, limit))
    }
}
