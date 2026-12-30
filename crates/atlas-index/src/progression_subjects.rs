//! Graph-only paths for typed subjects and general declared-grant evidence.
use crate::{
    IndexError, PrerequisiteDependent, ProgressionPage, SourceRelationshipDirection,
    SqliteIndexReader,
    progression::{indexed_key, page, query_limit},
};
use atlas_domain::{CompanionCapability, RecordKey};
use atlas_record::progression::companions::CompanionProvider;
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
    pub grants: BTreeMap<usize, atlas_domain::Grant>,
    /// A concrete provider rank's (part, step, effect) points at its exact
    /// entry. Open and symbolic branches have no individual forward link.
    pub rank_routes: BTreeMap<atlas_domain::EffectAddress, usize>,
    pub entries: Vec<OutcomePath>,
    pub contributions: Vec<OutcomePath>,
    pub has_more: bool,
    pub diagnostics: Vec<atlas_record::progression::ProficiencyDiagnostic>,
    pub unresolved: Vec<atlas_domain::SpellAdvancement>,
}

pub struct OutcomePath {
    pub address: atlas_domain::EffectAddress,
    /// The declared occurrence is shared by ordinary and contributor reads.
    pub declaration_support: Vec<String>,
    /// A focused member retains the terms from its exact decision slot.
    pub picks: Option<u8>,
    pub inherited_from: Option<RecordKey>,
    pub prompts: Vec<atlas_domain::Prompt>,
    /// Computed over every matching witness of a reverse provider before paging.
    pub broad_only: bool,
    pub timing: atlas_domain::OutcomeTiming,
    pub record: RecordKey,
    pub subject: String,
    pub ordinal: usize,
    pub outcome: atlas_domain::Effect,
    pub rank_context: Option<atlas_domain::RankContext>,
    pub condition: Option<atlas_domain::ActivationCondition>,
}

pub enum CompanionAnchor<'a> {
    Provider(&'a RecordKey),
    Capability(CompanionCapability),
}

pub struct CompanionChoice {
    pub step: atlas_record::progression::companions::RouteStep,
    pub restriction: Option<String>,
}

impl CompanionChoice {
    pub fn neighbor(&self, direction: SourceRelationshipDirection) -> &RecordKey {
        match direction {
            SourceRelationshipDirection::Incoming => &self.step.source,
            SourceRelationshipDirection::Outgoing => &self.step.target,
        }
    }
}

impl SqliteIndexReader {
    /// Resolve annotations only for terminal grants in this page. An earlier
    /// choice's restrictions do not belong to every way of getting the feat.
    pub fn companion_grant_notes(
        &self,
        targets: &BTreeSet<&RecordKey>,
    ) -> Result<BTreeMap<(RecordKey, RecordKey), String>, IndexError> {
        self.count_statement();
        let mut query=self.native()?.prepare_cached(
            "SELECT c.value FROM record_progression p, json_each(p.companions_json) c
             WHERE p.part=0 AND p.companions_json IS NOT NULL
               AND p.record_id IN (SELECT record_id FROM records WHERE key IN (SELECT value FROM json_each(?1)))"
        )?;
        let mut rows = query.query([serde_json::to_string(targets)?])?;
        let mut notes = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let (_, provider): (CompanionCapability, CompanionProvider) =
                serde_json::from_str(&row.get::<_, String>(0)?)?;
            for step in provider.paths.iter().filter_map(|path| path.last()) {
                if step.kind == atlas_record::progression::companions::RouteKind::Grant
                    && let Some(note) = provider.notes.get(&step.source)
                {
                    notes.insert((step.source.clone(), step.target.clone()), note.clone());
                }
            }
        }
        Ok(notes)
    }

    pub fn companion_providers(
        &self,
        capabilities: &BTreeSet<CompanionCapability>,
    ) -> Result<BTreeMap<CompanionCapability, Vec<CompanionProvider>>, IndexError> {
        if capabilities.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.count_statement();
        let mut result = capabilities
            .iter()
            .map(|&c| (c, Vec::new()))
            .collect::<BTreeMap<_, _>>();
        let mut stmt = self.native()?.prepare_cached("SELECT value FROM record_progression p, json_each(p.companions_json)
           WHERE p.part=0 AND p.companions_json IS NOT NULL AND json_extract(value,'$[0]') IN (SELECT value FROM json_each(?1)) ORDER BY p.record_id")?;
        let mut rows = stmt.query([serde_json::to_string(capabilities)?])?;
        while let Some(row) = rows.next()? {
            let (cap, provider): (CompanionCapability, CompanionProvider) =
                serde_json::from_str(&row.get::<_, String>(0)?)?;
            result.entry(cap).or_default().push(provider);
        }
        Ok(result)
    }

    /// Select adjacent choices from the published paths. Native class choices
    /// already have their own access occurrences. Do not promote the other
    /// choices to ordinary offers, which would change qualification and Search.
    pub fn companion_choices(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        offset: usize,
        limit: usize,
        catalog: Option<&crate::BuildCatalog>,
    ) -> Result<ProgressionPage<CompanionChoice>, IndexError> {
        let endpoint = match direction {
            SourceRelationshipDirection::Outgoing => "$.source",
            SourceRelationshipDirection::Incoming => "$.target",
        };
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT DISTINCT step.value,
                json_extract(c.value, '$[1].notes.' || json_quote(json_extract(step.value,'$.source')))
             FROM record_progression p, json_each(p.companions_json) c,
                  json_each(c.value, '$[1].paths') path, json_each(path.value) step
             WHERE p.part=0 AND p.companions_json IS NOT NULL
               AND json_extract(step.value, ?1)=?2
               AND json_extract(step.value,'$.kind') IN ('Choice','SpecialChoice')
               AND json_extract(step.value,?5) NOT IN (SELECT value FROM json_each(?6))
               AND NOT EXISTS (
                 SELECT 1 FROM progression_edges e
                 WHERE e.kind='feat_access'
                   AND e.source_record_id=(SELECT record_id FROM records WHERE key=json_extract(step.value,'$.source'))
                   AND e.target_record_id=(SELECT record_id FROM records WHERE key=json_extract(step.value,'$.target'))
                   AND json_extract(e.mechanism_json,'$.kind')='class_option')
             ORDER BY 1,2 LIMIT ?3 OFFSET ?4",
        )?;
        let mut rows = stmt.query(params![
            endpoint,
            key.to_string(),
            query_limit(limit)?,
            offset,
            if endpoint == "$.source" {
                "$.target"
            } else {
                "$.source"
            },
            serde_json::to_string(
                &catalog
                    .map(|c| c.represented(key, direction).0)
                    .unwrap_or_default()
            )?
        ])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            entries.push(CompanionChoice {
                step: serde_json::from_str(&row.get::<_, String>(0)?)?,
                restriction: row.get(1)?,
            });
        }
        Ok(page(entries, limit))
    }

    /// Choose immediate providers before loading summaries, using the same
    /// special, level and title order as the explicit evidence directory.
    pub fn companion_page(
        &self,
        anchor: CompanionAnchor<'_>,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<(CompanionCapability, CompanionProvider)>, IndexError> {
        let (filter, value) = match anchor {
            CompanionAnchor::Provider(key) => ("r.key=?1", key.to_string()),
            CompanionAnchor::Capability(cap) => (
                "json_extract(c.value,'$[0]')=json_extract(?1,'$')",
                serde_json::to_string(&cap)?,
            ),
        };
        let sql = format!(
            "SELECT c.value FROM records r JOIN record_progression p USING(record_id),
              json_each(p.companions_json) c
              WHERE p.part=0 AND p.companions_json IS NOT NULL AND {filter}
              ORDER BY json_extract(c.value,'$[1].special'),r.level,r.name,r.record_id,c.key
              LIMIT ?2 OFFSET ?3"
        );
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params![value, query_limit(limit)?, offset])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            entries.push(serde_json::from_str(&row.get::<_, String>(0)?)?);
        }
        Ok(page(entries, limit))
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
             WHERE e.operation NOT IN ('deferred_grant','spell_receipt') {grant_target}"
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
        Ok(self.restricted_lore(Some(name))?.contains(name))
    }

    fn restricted_lore(&self, name: Option<&str>) -> Result<BTreeSet<String>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT s.value FROM record_progression p,json_each(p.restrictions_json) s
           WHERE p.part=0 AND p.restrictions_json IS NOT NULL AND (?1 IS NULL OR s.value=?1)",
        )?;
        Ok(stmt
            .query_map([name], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    pub fn attribute_modifiers(
        &self,
        attribute: atlas_record::progression::Attribute,
    ) -> Result<BTreeMap<i8, String>, IndexError> {
        // Canonical attribute keys begin with the serialized attribute. Bound
        // the indexed scan to siblings, then validate each complete identity.
        let pattern = format!(r#"{{"attribute":{},*"#, serde_json::to_string(&attribute)?);
        self.count_statement();
        let mut statement = self.native()?.prepare_cached("SELECT DISTINCT source_subject FROM progression_edges WHERE source_subject GLOB ? AND kind='prerequisite'")?;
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
             OR EXISTS(SELECT 1 FROM progression_outcomes WHERE target_subject=?1 AND operation NOT IN ('deferred_grant','spell_receipt'))",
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
            (Some(key), None) => {
                let mut page = self.provider_outcomes(key, offset, limit)?;
                let (rows, more) = self.contributed_outcomes(key, None, offset, limit)?;
                page.contributions = rows;
                page.has_more |= more;
                Ok(page)
            }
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
        let (neighbor, filter, priority, join) = if forward {
            (
                "e.target_subject",
                "r.key=?1 AND e.rank IS NULL AND e.operation NOT IN ('deferred_grant','spell_receipt')",
                "0",
                "e.target_subject=p.neighbor",
            )
        } else {
            (
                "e.owner_record_id",
                "e.target_subject=?1",
                "e.selection='open' AND e.rank IS NOT NULL",
                "e.owner_record_id=p.neighbor",
            )
        };
        // A combined declaration belongs to the declared lane before counting
        // in either direction. The independent Search projection includes it.
        let scope="e.operation<>'spell_receipt' AND (e.operation<>'deferred_grant' OR NOT EXISTS (
            SELECT 1 FROM progression_edges a WHERE a.kind='award' AND a.owner_record_id=e.owner_record_id
             AND a.grant_part=e.grant_part AND a.step_index=e.step_index AND a.effect_index=e.effect_index
             AND a.member_index=e.member_index AND a.lane='declared'))";
        self.count_statement();
        let sql=format!("WITH neighbors AS MATERIALIZED (
            SELECT {neighbor} AS neighbor,r.level,r.name_lookup_key,MIN({priority}) AS broad_only,
              {stable_key} AS stable_key
            FROM progression_outcomes e JOIN records r ON r.record_id=e.owner_record_id
            WHERE {filter} AND {scope}
            GROUP BY {neighbor}
            ORDER BY broad_only,r.level IS NULL,r.level,r.name_lookup_key,stable_key LIMIT ?2 OFFSET ?3
        )
        SELECT r.key,e.ordinal,e.target_subject,e.operation,p.broad_only,e.timing,e.earliest_level,
               e.grant_part,e.step_index,e.effect_index,e.member_index,e.field_path,e.producer,e.option_index,e.selection,c.key,a.role,e.spell_benefit
        FROM neighbors p JOIN progression_outcomes e ON {join} JOIN records r ON r.record_id=e.owner_record_id
        LEFT JOIN progression_edges a ON a.kind='award' AND a.owner_record_id=e.owner_record_id AND a.grant_part=e.grant_part
           AND a.step_index=e.step_index AND a.effect_index=e.effect_index AND a.member_index=e.member_index
        LEFT JOIN records c ON c.record_id=a.contributor_record_id
        WHERE {filter} AND {scope}
        ORDER BY p.broad_only,p.level IS NULL,p.level,p.name_lookup_key,p.stable_key,e.ordinal",
        stable_key=if forward{"e.target_subject"}else{"r.key"});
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
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<crate::ProgressionAward>, IndexError> {
        query_limit(limit)?;
        let (entries, has_more) =
            self.incident_awards(anchor, direction, "e.lane='declared'", offset, limit)?;
        Ok(ProgressionPage { entries, has_more })
    }
}
