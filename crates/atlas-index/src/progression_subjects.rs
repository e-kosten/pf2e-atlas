//! Graph-only paths for typed subjects and general declared-grant evidence.
use crate::{
    IndexError, PrerequisiteDependent, ProgressionPage, SourceRelationshipDirection,
    SourceRelationshipRequest, SqliteIndexReader,
    progression::{indexed_key, page, query_limit},
};
use atlas_domain::{CompanionCapability, RecordKey};
use atlas_record::progression::companions::{CompanionEvidence, CompanionProvider, catalogs};
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct ProgressionSubjectEvidence {
    pub subjects: BTreeSet<String>,
    pub occurrences: BTreeMap<RecordKey, BTreeMap<String, String>>,
}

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
    pub fn companion_providers(
        &self,
        capabilities: &BTreeSet<CompanionCapability>,
    ) -> Result<BTreeMap<CompanionCapability, Vec<CompanionProvider>>, IndexError> {
        if capabilities.is_empty() {
            return Ok(BTreeMap::new());
        }
        let selected = catalogs()
            .map_err(|error| IndexError::Invalid(error.into()))?
            .iter()
            .filter(|(capability, _)| capabilities.contains(capability))
            .collect::<Vec<_>>();
        let preparation = self.context().reference_preparation.as_ref();
        let keys = selected
            .iter()
            .flat_map(|(_, catalog)| catalog.keys())
            .filter(|key| crate::reference_pack_applies(preparation, "pf2e", key.pack().as_str()))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let declared_sources = selected
            .iter()
            .flat_map(|(_, catalog)| catalog.declared_sources())
            .collect::<BTreeSet<_>>();
        let readable = self
            .read_summaries(&keys)?
            .records
            .into_iter()
            .filter_map(|record| record.name.as_value().is_some().then_some(record.key))
            .collect::<BTreeSet<_>>();
        let mut evidence = BTreeMap::new();
        for record in self.read_source_records(&keys)? {
            if !readable.contains(record.key()) {
                continue;
            }
            let relationships = if declared_sources.contains(record.key()) {
                self.read_non_content_relationships(&SourceRelationshipRequest {
                    record: record.key().clone(),
                    owners: Some(vec![]),
                    fields: vec![],
                    direction: SourceRelationshipDirection::Outgoing,
                    limit: 128,
                })?
                .occurrences
            } else {
                Vec::new()
            };
            if let Some(facts) = CompanionEvidence::from_record(
                &record,
                relationships
                    .iter()
                    .filter(|link| link.kind == "DeclaredGrant")
                    .map(|link| (link.locator.field.as_str(), &link.resolution)),
            ) {
                evidence.insert(record.key().clone(), facts);
            }
        }
        Ok(selected
            .into_iter()
            .map(|(capability, catalog)| (*capability, catalog.providers(&evidence)))
            .collect())
    }

    pub fn progression_subject_evidence(
        &self,
        subject: Option<&str>,
    ) -> Result<ProgressionSubjectEvidence, IndexError> {
        let (subject_source, grant_target) = match subject {
            Some(_) => ("AND source_subject=?1", "AND target_subject=?1"),
            None => ("", ""),
        };
        let query = format!(
            "SELECT e.source_subject,r.key,e.occurrence_path
             FROM progression_edges e JOIN records r ON r.record_id=e.owner_record_id
             WHERE e.kind='prerequisite' AND e.source_subject IS NOT NULL {subject_source}
             UNION
             SELECT e.target_subject,NULL,NULL FROM progression_edges e
             WHERE e.kind='skill_grant' AND e.target_subject IS NOT NULL {grant_target}"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&query)?;
        let mut rows = statement.query(rusqlite::params_from_iter(subject))?;
        let mut evidence = ProgressionSubjectEvidence::default();
        while let Some(row) = rows.next()? {
            let key = row.get::<_, String>(0)?;
            if let Some(owner) = row.get::<_, Option<String>>(1)? {
                let path = row.get::<_, String>(2)?;
                evidence
                    .occurrences
                    .entry(indexed_key(owner)?)
                    .or_default()
                    .insert(path, key.clone());
            }
            evidence.subjects.insert(key);
        }
        Ok(evidence)
    }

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
        let grants = declared_grant_relation("?4");
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&format!(
            "SELECT {far}.key,s.key,o.field_path
             {grants} AND {near}.key=?1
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

pub(crate) fn declared_grant_relation(packs: &str) -> String {
    format!(
        "FROM relationship_occurrences o
         JOIN records s ON s.record_id=o.record_id
         JOIN records t ON t.record_id=o.target_record_id
         WHERE o.kind='DeclaredGrant' AND o.origin='structured'
           AND o.resolution='resolved_record' AND o.owners_json='[]' AND s.record_id<>t.record_id
           AND s.document_kind<>'Macro' AND t.document_kind<>'Macro'
           AND NOT EXISTS(SELECT 1 FROM json_each({packs}) policy
             WHERE policy.key IN (s.pack_id,t.pack_id) AND policy.value IS NOT 'pf2e')"
    )
}
