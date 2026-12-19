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
    pub restricted_lore: BTreeSet<String>,
    pub occurrences: BTreeMap<RecordKey, BTreeMap<String, String>>,
}

#[derive(Default)]
pub struct OutcomePage {
    pub grants: Vec<atlas_domain::ProficiencyGrant>,
    pub entries: Vec<OutcomePath>,
    pub has_more: bool,
    pub diagnostics: Vec<atlas_record::progression::ProficiencyDiagnostic>,
    pub unresolved: Vec<atlas_domain::SpellAdvancement>,
}

pub struct OutcomePath {
    /// Computed over every matching witness of a reverse provider before paging.
    pub broad_only: bool,
    pub timing: atlas_domain::OutcomeTiming,
    pub record: RecordKey,
    pub subject: String,
    pub ordinal: usize,
    pub outcome: atlas_domain::ProgressionOutcome,
}

pub struct DeclaredGrantPath {
    pub substitution: Option<atlas_record::progression::CheckedSubstitution>,
    pub occurrence: Option<String>,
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
             SELECT e.target_subject,NULL,NULL FROM progression_outcomes e
             WHERE e.operation<>'deferred_grant' {grant_target}"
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
        if subject.is_none() {
            evidence.restricted_lore = self.restricted_lore(None)?;
        }
        Ok(evidence)
    }

    pub fn lore_increases_restricted(&self, name: &str) -> Result<bool, IndexError> {
        let trained = atlas_record::progression::skill_rank_subject_key(
            atlas_domain::ProficiencySubject::Lore { name: name.into() },
            atlas_domain::ProficiencyRank::Trained,
        )?;
        Ok(self.restricted_lore(Some(&trained))?.contains(name))
    }

    // The finder checks all training declarations in a batch. A focused read
    // needs only the Trained witnesses, even when visiting a higher rank.
    fn restricted_lore(&self, trained: Option<&str>) -> Result<BTreeSet<String>, IndexError> {
        let scope = if trained.is_some() {
            "AND o.target_subject=?1"
        } else {
            ""
        };
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&format!(
            "SELECT r.key, o.target_subject FROM progression_outcomes o
             JOIN records r ON r.record_id=o.owner_record_id
             WHERE o.rank=1 AND o.subject LIKE '% lore' AND o.field_path LIKE '/system/rules/%' {scope}",
        ))?;
        let mut sources = BTreeMap::<RecordKey, Vec<String>>::new();
        let mut rows = stmt.query(rusqlite::params_from_iter(trained))?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(1)?;
            if let Some((atlas_domain::ProficiencySubject::Lore { name }, _)) =
                atlas_record::progression::skill_rank(&key)
            {
                sources
                    .entry(indexed_key(row.get(0)?)?)
                    .or_default()
                    .push(name);
            }
        }
        let mut restricted = BTreeSet::new();
        for batch in sources.keys().cloned().collect::<Vec<_>>().chunks(256) {
            for record in self.read_source_records(batch)? {
                for name in &sources[record.key()] {
                    if atlas_record::progression::restricts_increases(&record, name) {
                        restricted.insert(name.clone());
                    }
                }
            }
        }
        Ok(restricted)
    }

    pub fn attribute_modifiers(
        &self,
        attribute: atlas_record::progression::Attribute,
    ) -> Result<BTreeMap<i8, String>, IndexError> {
        // Canonical attribute keys begin with the serialized attribute. Bound
        // the indexed scan to siblings, then validate each complete identity.
        let pattern = format!(r#"{{"attribute":{},*"#, serde_json::to_string(&attribute)?);
        self.count_statement();
        let mut statement=self.native()?.prepare_cached("SELECT DISTINCT source_subject FROM progression_edges WHERE source_subject GLOB ? AND kind='prerequisite'")?;
        let mut modifiers = BTreeMap::new();
        for row in statement.query_map([pattern], |row| row.get::<_, String>(0))? {
            let key = row?;
            if let Some((other, minimum)) = atlas_record::progression::attribute_minimum(&key)
                && other == attribute
            {
                modifiers.insert(minimum, key);
            }
        }
        Ok(modifiers)
    }

    pub fn has_progression_subject(&self, subject: &str) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(
                "SELECT 1 WHERE
             EXISTS(SELECT 1 FROM progression_edges WHERE source_subject=?1)
             OR EXISTS(SELECT 1 FROM progression_outcomes WHERE target_subject=?1 AND operation<>'deferred_grant')",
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

    pub fn read_outcome_paths(
        &self,
        record: Option<&RecordKey>,
        subject: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<OutcomePage, IndexError> {
        query_limit(limit)?;
        match (record, subject) {
            (Some(key), None) => self.provider_outcomes(key, offset, limit),
            (None, Some(key)) => {
                let (witnesses, has_more) = self.outcome_witnesses(key, false, offset, limit)?;
                Ok(OutcomePage {
                    entries: self.resolve_outcomes(witnesses)?,
                    has_more,
                    ..Default::default()
                })
            }
            _ => Err(IndexError::Invalid(
                "outcome path requires one anchor".into(),
            )),
        }
    }

    pub(crate) fn outcome_witnesses(
        &self,
        anchor: &str,
        forward: bool,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<crate::progression_outcomes::Witness>, bool), IndexError> {
        let (neighbor, filter, priority) = if forward {
            (
                "e.target_subject",
                "r.key=?1 AND e.operation NOT IN ('proficiency_floor','proficiency_increase')",
                "0",
            )
        } else {
            (
                "r.key",
                "e.target_subject=?1",
                "e.selection='open' AND e.rank IS NOT NULL",
            )
        };
        self.count_statement();
        let sql=format!("WITH edges AS MATERIALIZED (
            SELECT {neighbor} AS neighbor,r.key AS owner,e.target_subject,
                   e.ordinal,e.operation,e.binding_json,e.timing,e.earliest_level,r.level,r.name_lookup_key,{priority} AS broad
            FROM progression_outcomes e JOIN records r ON r.record_id=e.owner_record_id
            WHERE {filter}
        ), neighbors AS (
            SELECT neighbor,level,name_lookup_key,min(broad) AS broad_only FROM edges
            GROUP BY neighbor,level,name_lookup_key
            ORDER BY broad_only,level IS NULL,level,name_lookup_key,neighbor LIMIT ?2 OFFSET ?3
        )
        SELECT e.owner,e.ordinal,e.target_subject,e.operation,e.binding_json,p.broad_only,e.timing,e.earliest_level
        FROM neighbors p JOIN edges e USING(neighbor)
        ORDER BY p.broad_only,p.level IS NULL,p.level,p.name_lookup_key,p.neighbor,e.ordinal");
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut entries = statement
            .query_map(
                params![anchor, limit + 1, offset],
                crate::progression_outcomes::Witness::read,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        let n = entries
            .chunk_by(|a, b| {
                if forward {
                    a.target == b.target
                } else {
                    a.owner == b.owner
                }
            })
            .take(limit)
            .map(<[_]>::len)
            .sum();
        let more = entries.len() > n;
        entries.truncate(n);
        Ok((entries, more))
    }

    pub fn read_declared_grant_paths(
        &self,
        anchor: &RecordKey,
        direction: SourceRelationshipDirection,
        checked: &[crate::CheckedProgressionGrant],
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
        let reviewed = self.reviewed_substitutions(Some(std::slice::from_ref(anchor)))?;
        let grants = declared_grant_relation("?4");
        let checked = serde_json::to_string(
            &checked
                .iter()
                .map(|grant| (&grant.evidence.record, &grant.evidence.field, &grant.target))
                .collect::<Vec<_>>(),
        )?;
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&format!(
            "WITH edges AS MATERIALIZED (
                 SELECT {far}.key AS neighbor,s.key AS owner,o.field_path AS field,
                        {far}.level,{far}.name_lookup_key,o.ordinal,o.occurrence_id,o.occurrence_path
                 {grants} AND o.occurrence_id NOT IN (SELECT value FROM json_each(?6)) AND {near}.key=?1 AND NOT EXISTS (
                   SELECT 1 FROM json_each(?5) checked
                   WHERE json_extract(checked.value,'$[0]')=s.key
                     AND json_extract(checked.value,'$[1]')=o.field_path
                     AND json_extract(checked.value,'$[2]')=t.key
                 )
                 UNION ALL
                 SELECT {far}.key,s.key,o.field_path,{far}.level,{far}.name_lookup_key,o.ordinal,o.occurrence_id,o.occurrence_path
                 FROM relationship_occurrences o JOIN records s ON s.record_id=o.record_id
                 JOIN records t ON t.record_id=o.target_record_id
                 WHERE o.occurrence_id IN (SELECT value FROM json_each(?7)) AND o.origin='content' AND {near}.key=?1
             ),
             neighbors AS (
                 SELECT DISTINCT neighbor,level,name_lookup_key FROM edges
                 ORDER BY level IS NULL,level,name_lookup_key,neighbor LIMIT ?2 OFFSET ?3
             )
             SELECT e.neighbor,e.owner,e.field,e.occurrence_id,e.occurrence_path FROM neighbors p JOIN edges e USING(neighbor)
             ORDER BY p.level IS NULL,p.level,p.name_lookup_key,p.neighbor,e.ordinal"
        ))?;
        let rows = statement.query_map(
            params![
                anchor.to_string(),
                requested,
                offset,
                pack_systems,
                checked,
                serde_json::to_string(&reviewed.excluded())?,
                serde_json::to_string(&reviewed.occurrences())?
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )?;
        let entries = rows.collect::<Result<Vec<_>, _>>()?;
        let grouped = entries.chunk_by(|a, b| a.0 == b.0);
        let has_more = grouped.clone().count() > limit;
        let entries = grouped
            .take(limit)
            .flatten()
            .map(|(record, owner, field, id, path)| {
                Ok(DeclaredGrantPath {
                    substitution: reviewed.admitted.get(id).cloned(),
                    occurrence: path.clone(),
                    record: indexed_key(record.clone())?,
                    owner: indexed_key(owner.clone())?,
                    field: field.clone(),
                })
            })
            .collect::<Result<_, IndexError>>()?;
        Ok(ProgressionPage { entries, has_more })
    }
}

pub(crate) fn declared_grant_relation(packs: &str) -> String {
    let admitted = declared_grant_constraints(packs);
    format!(
        "FROM relationship_occurrences o
         JOIN records s ON s.record_id=o.record_id
         JOIN records t ON t.record_id=o.target_record_id
         WHERE {admitted}"
    )
}

/// Enumerate only DeclaredGrant occurrences through the owner/origin/kind index.
pub(crate) fn batched_declared_grant_relation(packs: &str) -> String {
    let admitted = declared_grant_constraints(packs);
    format!(
        "FROM records s
         CROSS JOIN relationship_occurrences o ON o.record_id=s.record_id
         CROSS JOIN records t ON t.record_id=o.target_record_id
         WHERE {admitted}"
    )
}

fn declared_grant_constraints(packs: &str) -> String {
    format!(
        "o.kind='DeclaredGrant' AND o.origin='structured'
           AND o.resolution='resolved_record' AND o.owners_json='[]' AND s.record_id<>t.record_id
           AND s.document_kind<>'Macro' AND t.document_kind<>'Macro'
           AND NOT EXISTS(SELECT 1 FROM json_each({packs}) policy
             WHERE policy.key IN (s.pack_id,t.pack_id) AND policy.value IS NOT 'pf2e')"
    )
}
