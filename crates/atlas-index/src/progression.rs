//! Source-backed progression expressions and their generated graph edges.
use atlas_record::progression::{EntryConditionExt, EntryTest};

use crate::{IndexError, SqliteIndexReader, progression_families::ANCESTRY_FEAT_LEVEL};
use atlas_domain::RecordKey;
use atlas_record::progression::{
    AncestryFeatAccess, CastingRequirement, EntryCondition, PrerequisiteClause,
    PrerequisiteEvidence, ProgressionRecord, ProgressionSubject, is_standalone_casting_operand,
};
use atlas_record::source_record::{SourceBackedRecord, SourceContentOutcome, SourceContentStatus};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet};

pub const PROGRESSION_RECIPE: &str = "record-progression/v30";

pub struct ProgressionPage<T> {
    pub entries: Vec<T>,
    pub has_more: bool,
}

#[derive(Clone, Copy, Default)]
pub struct PrerequisiteBranches {
    pub has_prerequisites: bool,
    pub has_dependents: bool,
}

pub struct PrerequisiteDependent {
    pub record_key: RecordKey,
    pub leaf_paths: Vec<String>,
}

// Filter real ancestry feat roots by exact published trait membership before paging.
const ANCESTRY_FEAT_MATCH: &str = "r.source_type='feat' AND EXISTS(
    SELECT 1 FROM ability_projection ability
    WHERE ability.root_record_id=r.record_id AND ability.category='ancestry'
)";
const CURRENT_SYSTEM_PACK: &str = "NOT EXISTS(
    SELECT 1 FROM json_each(?2) scope WHERE scope.key=r.pack_id AND scope.value IS NOT 'pf2e'
)";
pub(crate) const ROOT_ANCESTRY_TRAIT_MEMBER: &str = "tm.owners_json='[]' AND tm.lookup_member=1";
const ANCESTRY_FEAT_POOL_FROM: &str = "FROM trait_members tm
    JOIN records r ON r.key=tm.record_key
    WHERE tm.value=?1 AND tm.owners_json='[]' AND tm.lookup_member=1";
pub(crate) const HAS_PREREQUISITES: &str = "EXISTS(
    SELECT 1 FROM record_progression p
    WHERE p.record_id=r.record_id AND p.part=0 AND p.requirements_json IS NOT NULL
)";
pub(crate) const HAS_PREREQUISITE_DEPENDENTS: &str = "EXISTS(
    SELECT 1 FROM progression_edges e WHERE e.kind='prerequisite'
    AND (e.source_record_id=r.record_id OR e.referenced_record_id=r.record_id)
)";

pub(super) fn indexed_key(raw: String) -> Result<RecordKey, IndexError> {
    raw.parse()
        .map_err(|error| IndexError::Invalid(format!("progression record key: {error}")))
}

pub(super) fn query_limit(limit: usize) -> Result<usize, IndexError> {
    if !(1..=100).contains(&limit) {
        return Err(IndexError::Invalid(
            "progression page must contain 1..=100 records".into(),
        ));
    }
    Ok(limit + 1)
}

pub(super) fn page<T>(mut entries: Vec<T>, limit: usize) -> ProgressionPage<T> {
    let has_more = entries.len() > limit;
    entries.truncate(limit);
    ProgressionPage { entries, has_more }
}

#[derive(Debug, Clone, Copy)]
pub enum FeatLevelSelection {
    Any,
    Level(Option<u8>),
}

impl SqliteIndexReader {
    pub fn read_progression(
        &self,
        key: &RecordKey,
    ) -> Result<Option<ProgressionRecord>, IndexError> {
        self.count_statement();
        read_persisted(
            self.native()?,
            "SELECT p.requirements_json,p.ancestry_access_json
             FROM record_progression p JOIN records r USING(record_id) WHERE p.part=0 AND (p.requirements_json IS NOT NULL OR p.ancestry_access_json IS NOT NULL) AND r.key=?",
            [key.to_string()],
        )
    }

    pub fn read_progressions(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, ProgressionRecord>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT r.key,p.requirements_json,p.ancestry_access_json
             FROM record_progression p JOIN records r USING(record_id)
             WHERE p.part=0 AND (p.requirements_json IS NOT NULL OR p.ancestry_access_json IS NOT NULL) AND r.key IN (SELECT value FROM json_each(?1))",
        )?;
        let rows = statement.query_map([serde_json::to_string(keys)?], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (key, requirements, ancestry) = row?;
            Ok((
                indexed_key(key)?,
                decode_progression(requirements.as_deref(), ancestry.as_deref())?,
            ))
        })
        .collect()
    }

    pub fn prerequisite_branches(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, PrerequisiteBranches>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let keys = serde_json::to_string(keys)?;
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&format!(
            "SELECT r.key,
                {HAS_PREREQUISITES},
                {HAS_PREREQUISITE_DEPENDENTS}
             FROM records r WHERE r.key IN (SELECT value FROM json_each(?1))",
        ))?;
        let rows = statement.query_map([keys], |row| {
            Ok((
                row.get(0)?,
                PrerequisiteBranches {
                    has_prerequisites: row.get(1)?,
                    has_dependents: row.get(2)?,
                },
            ))
        })?;
        rows.map(|row| {
            let (key, branches) = row?;
            Ok((indexed_key(key)?, branches))
        })
        .collect()
    }

    pub fn read_prerequisite_dependents(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, IndexError> {
        Ok(self
            .prerequisite_pages(std::slice::from_ref(key), offset, limit)?
            .remove(key)
            .unwrap_or_else(|| page(Vec::new(), limit)))
    }

    /// Apply the bound to each requested prerequisite, retaining each leaf's
    /// authored order even when a dependent refers to more than one key.
    pub fn prerequisite_pages(
        &self,
        keys: &[RecordKey],
        offset: usize,
        limit: usize,
    ) -> Result<BTreeMap<RecordKey, ProgressionPage<PrerequisiteDependent>>, IndexError> {
        let requested = query_limit(limit)?;
        self.count_statement();
        let mut statement=self.native()?.prepare_cached(
            "SELECT input.value, pair.value ->> 0, pair.value ->> 1
             FROM json_each(?1) input CROSS JOIN json_each((
               SELECT json_group_array(json_array(key,json(paths))) FROM (
                 SELECT r.key, json_group_array(e.occurrence_path ORDER BY e.ordinal) paths
                 FROM records target
                 JOIN progression_edges e ON e.source_record_id=target.record_id OR e.referenced_record_id=target.record_id
                 JOIN records r ON r.record_id=e.target_record_id
                 WHERE target.key=input.value AND e.kind='prerequisite'
                 GROUP BY r.record_id
                 ORDER BY r.level IS NULL, r.level, r.name_lookup_key, r.key
                 LIMIT ?2 OFFSET ?3
               )
             )) pair ORDER BY input.key,pair.key"
        )?;
        let mut rows = statement.query(params![serde_json::to_string(keys)?, requested, offset])?;
        let mut result = BTreeMap::<_, Vec<_>>::new();
        while let Some(row) = rows.next()? {
            result
                .entry(indexed_key(row.get(0)?)?)
                .or_default()
                .push(PrerequisiteDependent {
                    record_key: indexed_key(row.get(1)?)?,
                    leaf_paths: serde_json::from_str(&row.get::<_, String>(2)?)?,
                });
        }
        Ok(result
            .into_iter()
            .map(|(key, entries)| (key, page(entries, limit)))
            .collect())
    }

    pub fn read_ancestry_feat_pool(
        &self,
        trait_key: &str,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, IndexError> {
        self.read_progression_keys(
            &format!(
                "SELECT r.key
                {ANCESTRY_FEAT_POOL_FROM} AND {ANCESTRY_FEAT_MATCH} AND {CURRENT_SYSTEM_PACK}
                ORDER BY r.level IS NULL, r.level, r.name_lookup_key, r.key LIMIT ?3 OFFSET ?4"
            ),
            trait_key,
            offset,
            limit,
            None,
        )
    }

    pub fn read_ancestry_feat_pool_level(
        &self,
        trait_key: &str,
        selection: FeatLevelSelection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, IndexError> {
        let (filter, level) = match selection {
            FeatLevelSelection::Any => (String::new(), None),
            FeatLevelSelection::Level(level) => {
                (format!("AND ({ANCESTRY_FEAT_LEVEL}) IS ?5"), Some(level))
            }
        };
        self.read_progression_keys(
            &format!(
                "SELECT r.key
                {ANCESTRY_FEAT_POOL_FROM} AND {ANCESTRY_FEAT_MATCH} AND {CURRENT_SYSTEM_PACK}
                {filter} ORDER BY ({ANCESTRY_FEAT_LEVEL}) NULLS LAST, r.name_lookup_key, r.key
                LIMIT ?3 OFFSET ?4"
            ),
            trait_key,
            offset,
            limit,
            level,
        )
    }

    pub fn ancestry_feat_pool_levels(
        &self,
        trait_key: &str,
    ) -> Result<Vec<Option<u8>>, IndexError> {
        let Some(packs) = self.ancestry_feat_pool_packs()? else {
            return Ok(Vec::new());
        };
        self.count_statement();
        let conn = self.native()?;
        let mut statement = conn.prepare_cached(&format!(
            "SELECT DISTINCT {ANCESTRY_FEAT_LEVEL} AS level
             {ANCESTRY_FEAT_POOL_FROM} AND {ANCESTRY_FEAT_MATCH} AND {CURRENT_SYSTEM_PACK}
             ORDER BY level NULLS LAST"
        ))?;
        let levels = statement.query_map(params![trait_key, packs], |row| row.get(0))?;
        Ok(levels.collect::<Result<_, _>>()?)
    }

    fn ancestry_feat_pool_packs(&self) -> Result<Option<String>, IndexError> {
        self.context()
            .reference_preparation
            .as_ref()
            .filter(|p| p.source_package.as_deref() == Some("pf2e"))
            .map(|preparation| serde_json::to_string(&preparation.pack_systems))
            .transpose()
            .map_err(Into::into)
    }

    pub fn read_ancestry_feat_access(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        include_evidence: bool,
    ) -> Result<ProgressionPage<(RecordKey, Vec<AncestryFeatAccess>)>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(packs) = self.ancestry_feat_pool_packs()? else {
            return Ok(page(Vec::new(), limit));
        };
        self.count_statement();
        let connection = self.native()?;
        let matches = "tm.value=json_extract(access.value,'$.trait_key') AND tm.record_key=?1";
        let statement_sql = format!(
            "WITH providers AS MATERIALIZED (
                SELECT heritage.key, heritage.name_lookup_key, pool.ancestry_access_json
                FROM record_progression pool
                JOIN records heritage ON heritage.record_id=pool.record_id
                JOIN records r ON r.key=?1
                WHERE pool.part=0 AND pool.ancestry_access_json IS NOT NULL
                  AND {ANCESTRY_FEAT_MATCH} AND {CURRENT_SYSTEM_PACK}
                  AND EXISTS (
                      SELECT 1 FROM json_each(pool.ancestry_access_json) access
                      JOIN trait_members tm ON {matches}
                      WHERE {ROOT_ANCESTRY_TRAIT_MEMBER}
                  )
                ORDER BY heritage.name_lookup_key, heritage.key LIMIT ?3 OFFSET ?4
             )
             SELECT provider.key, CASE WHEN ?5 THEN (
                SELECT json_group_array(json(access.value))
                FROM json_each(provider.ancestry_access_json) access
                WHERE EXISTS (
                    SELECT 1 FROM trait_members tm
                    WHERE {matches} AND {ROOT_ANCESTRY_TRAIT_MEMBER}
                )
             ) ELSE '[]' END
             FROM providers provider ORDER BY provider.name_lookup_key, provider.key"
        );
        let mut statement = connection.prepare_cached(&statement_sql)?;
        let mut rows = statement.query(params![
            key.to_string(),
            packs,
            requested,
            offset,
            include_evidence
        ])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let json: String = row.get(1)?;
            entries.push((indexed_key(row.get(0)?)?, serde_json::from_str(&json)?));
        }
        Ok(page(entries, limit))
    }

    fn read_progression_keys(
        &self,
        sql: &str,
        input: &str,
        offset: usize,
        limit: usize,
        level: Option<Option<u8>>,
    ) -> Result<ProgressionPage<RecordKey>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(packs) = self.ancestry_feat_pool_packs()? else {
            return Ok(page(Vec::new(), limit));
        };
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(sql)?;
        let rows = if let Some(level) = level {
            statement.query(params![input, packs, requested, offset, level])?
        } else {
            statement.query(params![input, packs, requested, offset])?
        };
        let mut rows = rows;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            entries.push(indexed_key(row.get(0)?)?);
        }
        Ok(page(entries, limit))
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ProgressionEdge {
    is_class_option: bool,
    search_family: Option<String>,
    search_members: Option<String>,
    source_record: Option<RecordKey>,
    source_subject: Option<String>,
    referenced_record: Option<RecordKey>,
    field: String,
    occurrence_path: Option<String>,
}

fn projected_edges(
    key: &RecordKey,
    progression: Option<&ProgressionRecord>,
) -> Result<Vec<ProgressionEdge>, IndexError> {
    let mut edges = Vec::new();
    for (index, clause) in progression
        .into_iter()
        .flat_map(|record| &record.requirements)
        .enumerate()
    {
        if clause.locator.record != *key || !clause.locator.owners.is_empty() {
            return Err(IndexError::Invalid(
                "progression occurrence has an invalid owner".into(),
            ));
        }
        let mut leaves = Ok(());
        clause.visit_nodes(index, |expression, path, _, _| {
            if leaves.is_err() {
                return;
            }
            leaves = (|| {
                let Some(subject) = expression.progression_subject(key)? else {
                    return Ok(());
                };
                let (source_record, source_subject, referenced_record) = match subject {
                    ProgressionSubject::Record(source) => (Some(source.clone()), None, None),
                    ProgressionSubject::Requirement(subject) => (
                        None,
                        Some(subject),
                        expression
                            .linked_record()
                            .map(|(reference, _)| reference.clone()),
                    ),
                };
                if source_record.as_ref() == Some(key) || referenced_record.as_ref() == Some(key) {
                    return Err(IndexError::Invalid(
                        "progression occurrence references its own record".into(),
                    ));
                }
                let (search_family, search_members) =
                    crate::query::prerequisite_members(expression)
                        .map(|(k, v)| (k.to_owned(), v))
                        .unzip();
                edges.push(ProgressionEdge {
                    is_class_option: referenced_record.as_ref().is_some_and(|key| {
                        source_subject
                            .as_deref()
                            .and_then(atlas_record::progression::selected_class_option)
                            .as_ref()
                            == Some(key)
                    }),
                    search_family,
                    search_members,
                    source_record,
                    source_subject,
                    referenced_record,
                    field: clause.locator.field.clone(),
                    occurrence_path: Some(path.into()),
                });
                Ok(())
            })();
        });
        leaves?;
    }
    Ok(edges)
}

pub(crate) fn stored_roots(c: &Connection) -> Result<BTreeSet<i64>, IndexError> {
    let mut statement = c.prepare(
        "SELECT record_id FROM record_progression
         UNION SELECT owner_record_id FROM progression_edges WHERE kind IN ('prerequisite','award')
         UNION SELECT owner_record_id FROM progression_outcomes",
    )?;
    Ok(statement
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

const READ_PROGRESSION_BY_ID: &str = "SELECT requirements_json,ancestry_access_json
    FROM record_progression WHERE record_id=? AND part=0 AND (requirements_json IS NOT NULL OR ancestry_access_json IS NOT NULL)";

fn read_persisted(
    c: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Option<ProgressionRecord>, IndexError> {
    let columns = c
        .prepare_cached(sql)?
        .query_row(params, |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
            ))
        })
        .optional()?;
    columns
        .map(|(requirements, ancestry)| {
            decode_progression(requirements.as_deref(), ancestry.as_deref())
        })
        .transpose()
}

fn decode_progression(
    requirements: Option<&str>,
    ancestry: Option<&str>,
) -> Result<ProgressionRecord, IndexError> {
    Ok(ProgressionRecord {
        requirements: requirements
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default(),
        ancestry_access: ancestry
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default(),
    })
}

fn read_edges(c: &Connection, id: i64) -> Result<Vec<ProgressionEdge>, IndexError> {
    let mut stmt = c.prepare_cached("SELECT e.ordinal,s.key,e.source_subject,ref.key,e.field_path,e.occurrence_path,e.search_family,e.search_members_json,e.is_class_option
         FROM progression_edges e
         LEFT JOIN record_identity s ON s.id=e.source_record_id
         LEFT JOIN record_identity ref ON ref.id=e.referenced_record_id
         WHERE e.owner_record_id=? AND e.kind='prerequisite' ORDER BY e.ordinal")?;
    let mut rows = stmt.query([id])?;
    let mut result = vec![];
    while let Some(row) = rows.next()? {
        if row.get::<_, usize>(0)? != result.len() {
            return Err(IndexError::Invalid("invalid prerequisite order".into()));
        }
        result.push(ProgressionEdge {
            source_record: row
                .get::<_, Option<String>>(1)?
                .map(indexed_key)
                .transpose()?,
            source_subject: row.get(2)?,
            referenced_record: row
                .get::<_, Option<String>>(3)?
                .map(indexed_key)
                .transpose()?,
            field: row.get(4)?,
            occurrence_path: row.get(5)?,
            search_family: row.get(6)?,
            search_members: row.get(7)?,
            is_class_option: row.get(8)?,
        });
    }
    Ok(result)
}

use crate::prepared_progression::{Facts, Sections};
use crate::progression_outcomes::Projection;

fn sections_match(
    c: &Connection,
    id: i64,
    has_header: bool,
    facts: &Facts,
) -> Result<bool, IndexError> {
    let mut stmt = c.prepare_cached("SELECT part,choices_json,diagnostics_json,restrictions_json,unresolved_json,companions_json,
       selectors_json,membership_json,advancement_json,creation_json,grant_json,has_proficiency
       FROM record_progression WHERE record_id=? ORDER BY part")?;
    let mut rows = stmt.query([id])?;
    if has_header || !facts.is_empty() {
        let Some(r) = rows.next()? else {
            return Ok(false);
        };
        let stored = Sections {
            choices: r.get(1)?,
            diagnostics: r.get(2)?,
            restrictions: r.get(3)?,
            unresolved: r.get(4)?,
            companions: r.get(5)?,
            selectors: r.get(6)?,
            membership: r.get(7)?,
            advancement: r.get(8)?,
            creation: r.get(9)?,
        };
        if r.get::<_, usize>(0)? != 0 || stored != facts.sections {
            return Ok(false);
        }
    }
    for (index, grant) in facts.grants.iter().enumerate() {
        let Some(r) = rows.next()? else {
            return Ok(false);
        };
        if r.get::<_, usize>(0)? != index + 1
            || r.get::<_, bool>(11)? != grant.grant.has_proficiency()
            || r.get_ref(10)?
                .as_bytes()
                .map_err(|_| IndexError::Invalid("invalid grant document".into()))?
                != serde_json::to_vec(grant)?
        {
            return Ok(false);
        }
    }
    Ok(rows.next()?.is_none())
}

fn write_parts(
    c: &Connection,
    id: i64,
    base: Option<&ProgressionRecord>,
    facts: &Facts,
) -> Result<(), IndexError> {
    c.execute("DELETE FROM record_progression WHERE record_id=?", [id])?;
    if base.is_none() && facts.is_empty() {
        return Ok(());
    }
    let requirements = base
        .filter(|p| !p.requirements.is_empty())
        .map(|p| serde_json::to_string(&p.requirements))
        .transpose()?;
    let ancestry = base
        .filter(|p| !p.ancestry_access.is_empty())
        .map(|p| serde_json::to_string(&p.ancestry_access))
        .transpose()?;
    let h = &facts.sections;
    c.prepare_cached("INSERT INTO record_progression(record_id,part,requirements_json,ancestry_access_json,choices_json,
        diagnostics_json,restrictions_json,unresolved_json,companions_json,selectors_json,membership_json,advancement_json,creation_json)
        VALUES (?,0,?,?,?,?,?,?,?,?,?,?,?)")?.execute(params![id,requirements,ancestry,h.choices,h.diagnostics,h.restrictions,h.unresolved,h.companions,
           h.selectors,h.membership,h.advancement,h.creation])?;
    let mut insert = c.prepare_cached("INSERT INTO record_progression(record_id,part,grant_json,has_proficiency) VALUES (?,?,?,?)")?;
    for (index, grant) in facts.grants.iter().enumerate() {
        insert.execute(params![
            id,
            index + 1,
            serde_json::to_string(grant)?,
            grant.grant.has_proficiency()
        ])?;
    }
    Ok(())
}

/// Compare owner counts after pruning and the final access writes. A late
/// delete can otherwise invalidate a root that already passed its row check.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Published {
    header: usize,
    grants: usize,
    requirements: usize,
    awards: usize,
    outcomes: usize,
}

pub(crate) fn verify_publication(
    c: &Connection,
    mut expected: BTreeMap<i64, Published>,
) -> Result<(), IndexError> {
    let mut query = c.prepare(
        "WITH counts(owner,header,grants,requirements,awards,outcomes) AS (
           SELECT record_id, SUM(part=0), SUM(part>0),0,0,0
             FROM record_progression GROUP BY record_id
           UNION ALL
           SELECT owner_record_id,0,0,SUM(kind='prerequisite'),SUM(kind='award'),0
             FROM progression_edges WHERE kind IN ('award','prerequisite') GROUP BY owner_record_id
           UNION ALL
           SELECT owner_record_id,0,0,0,0,COUNT(*)
             FROM progression_outcomes GROUP BY owner_record_id)
         SELECT owner,SUM(header),SUM(grants),SUM(requirements),SUM(awards),SUM(outcomes)
           FROM counts GROUP BY owner",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let owner = row.get::<_, i64>(0)?;
        let actual = Published {
            header: row.get(1)?,
            grants: row.get(2)?,
            requirements: row.get(3)?,
            awards: row.get(4)?,
            outcomes: row.get(5)?,
        };
        if expected.remove(&owner) != Some(actual) {
            return Err(IndexError::Invalid(format!(
                "progression totals differ for record {owner}"
            )));
        }
    }
    if !expected.is_empty() {
        return Err(IndexError::Invalid(
            "missing published progression owners".into(),
        ));
    }
    Ok(())
}

pub(crate) fn replace(
    c: &Connection,
    ids: &BTreeMap<RecordKey, i64>,
    id: i64,
    key: &RecordKey,
    had_progression: bool,
    progression: Option<&ProgressionRecord>,
    facts: &Facts,
) -> Result<Option<Published>, IndexError> {
    if progression.is_none() && facts.is_empty() && !had_progression {
        return Ok(None);
    }
    let expected = projected_edges(key, progression)?;
    let projection = Projection::from_facts(facts)
        .map_err(|err| IndexError::Invalid(format!("Progression on {key}: {err}")))?;
    let same_parts = had_progression
        && read_persisted(c, READ_PROGRESSION_BY_ID, [id])?.as_ref() == progression
        && sections_match(c, id, progression.is_some(), facts)?;
    if !same_parts {
        write_parts(c, id, progression, facts)?;
    }
    let same_links = had_progression && read_edges(c, id)? == expected;
    if !same_links {
        c.execute(
            "DELETE FROM progression_edges WHERE owner_record_id=? AND kind='prerequisite'",
            [id],
        )?;
        let mut insert = c.prepare_cached("INSERT INTO progression_edges(kind,owner_record_id,source_record_id,source_subject,
            target_record_id,referenced_record_id,field_path,occurrence_path,ordinal,search_family,search_members_json,is_class_option)
            VALUES ('prerequisite',?1,?2,?3,?1,?4,?5,?6,?7,?8,?9,?10)")?;
        let record_id = |key: &RecordKey| crate::writer::product_id(ids, key);
        for (ordinal, e) in expected.iter().enumerate() {
            insert.execute(params![
                id,
                e.source_record.as_ref().map(record_id).transpose()?,
                e.source_subject,
                e.referenced_record.as_ref().map(record_id).transpose()?,
                e.field,
                e.occurrence_path,
                ordinal,
                e.search_family,
                e.search_members,
                e.is_class_option
            ])?;
        }
    }
    let same_projection = had_progression && projection.matches(c, id)?;
    if !same_projection {
        projection.replace(c, id, ids)?;
    }
    if (!same_parts
        && (read_persisted(c, READ_PROGRESSION_BY_ID, [id])?.as_ref() != progression
            || !sections_match(c, id, progression.is_some(), facts)?))
        || (!same_links && read_edges(c, id)? != expected)
        || (!same_projection && !projection.matches(c, id)?)
    {
        return Err(IndexError::Invalid(format!(
            "progression publication mismatch for {key}"
        )));
    }
    Ok(
        (progression.is_some() || !facts.is_empty()).then_some(Published {
            header: 1,
            grants: facts.grants.len(),
            requirements: expected.len(),
            awards: projection.awards(),
            outcomes: projection.len() - projection.awards(),
        }),
    )
}

// The published resolver intentionally omits excluded source envelopes. An
// abstention from source preparation remains an abstention during standalone
// validation. It cannot justify publishing a new or differently resolved edge.
fn validates_expression(
    stored: &EntryCondition,
    replayed: &EntryCondition,
    authored: Option<&str>,
) -> bool {
    match (stored, replayed) {
        (EntryCondition::All(children), EntryCondition::All(expected))
        | (EntryCondition::Any(children), EntryCondition::Any(expected)) => {
            children.len() == expected.len()
                && children
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| validates_expression(a, b, authored))
        }
        (EntryCondition::Test(EntryTest::Unresolved { text }), expected)
            if contains_unreviewed_record(expected) =>
        {
            let written = expected.linked_record().and_then(|(_, range)| {
                let range = range?;
                authored?.get(range.start..range.end)
            });
            written == Some(text.as_str())
                || matches!(expected, EntryCondition::Test(EntryTest::Record{ label, .. }) if text == label)
        }
        _ => stored == replayed,
    }
}

fn contains_unreviewed_record(expression: &EntryCondition) -> bool {
    match expression {
        EntryCondition::Test(EntryTest::Record { evidence, .. }) => {
            *evidence != PrerequisiteEvidence::ReviewedMapping
        }
        EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell { .. },
            ..
        }) => true,
        EntryCondition::Test(EntryTest::BuildCondition { condition, .. }) => {
            condition.uses_record_resolution()
        }
        EntryCondition::All(children) | EntryCondition::Any(children) => {
            children.iter().any(contains_unreviewed_record)
        }
        _ => false,
    }
}

fn validates_clause(
    stored: &PrerequisiteClause,
    replayed: &PrerequisiteClause,
    content: &[SourceContentOutcome],
    authored: Option<&str>,
) -> bool {
    if stored.locator != replayed.locator {
        return false;
    }
    if let Some(authored) = authored
        && let Some(operand) = partial_casting_operand(&replayed.expression, authored)
    {
        if let EntryCondition::Any(children) = &stored.expression
            && let EntryCondition::Any(expected) = &replayed.expression
            && children.len() == expected.len()
        {
            return children.iter().zip(expected).enumerate().all(|(i, (a, b))| {
                a == b
                    || (i == operand.0
                        && matches!(a, EntryCondition::Test(EntryTest::Unresolved{ text }) if text == operand.1))
            });
        }
        return false;
    }
    if let EntryCondition::Test(EntryTest::Unresolved{ text }) = &stored.expression
        && contains_unreviewed_record(&replayed.expression)
        // An excluded name can prevent a whole clause from resolving. Exact
        // reviewed keys are unaffected and cannot justify this fallback.
        && content
            .iter()
            .find_map(|outcome| match &outcome.status {
                SourceContentStatus::Prepared(prepared) if prepared.locator == stored.locator => {
                    atlas_record::progression::clause_text(prepared)
                }
                _ => None,
            })
            .is_some_and(|visible| text == visible.trim())
    {
        return true;
    }
    validates_expression(&stored.expression, &replayed.expression, authored)
}

/// An excluded spell can leave the casting operand unresolved, while the
/// earlier parser still retains the independent attribute threshold.
fn partial_casting_operand<'a>(
    expression: &EntryCondition,
    authored: &'a str,
) -> Option<(usize, &'a str)> {
    let EntryCondition::Any(children) = expression else {
        return None;
    };
    let ([
        EntryCondition::Test(EntryTest::AttributeMinimum { .. }),
        casting,
    ]
    | [
        casting,
        EntryCondition::Test(EntryTest::AttributeMinimum { .. }),
    ]) = children.as_slice()
    else {
        return None;
    };
    let EntryCondition::Test(EntryTest::Casting {
        requirement: CastingRequirement::NamedSpell { .. },
        evidence: atlas_record::progression::CastingEvidence::NamedSpell { operand_range, .. },
    }) = casting
    else {
        return None;
    };
    let text = authored.get(operand_range.start..operand_range.end)?;
    let index = usize::from(matches!(
        children[0],
        EntryCondition::Test(EntryTest::AttributeMinimum { .. })
    ));
    is_standalone_casting_operand(text).then_some((index, text))
}

pub(crate) fn validate(
    c: &Connection,
    id: i64,
    record: &SourceBackedRecord,
    expected: Option<&ProgressionRecord>,
    facts: &Facts,
    content: &[SourceContentOutcome],
) -> Result<usize, IndexError> {
    let stored = read_persisted(c, READ_PROGRESSION_BY_ID, [id])?;
    let matches = match (stored.as_ref(), expected) {
        (None, None) => true,
        (Some(stored), Some(expected)) => {
            stored.ancestry_access == expected.ancestry_access
                && stored.requirements.len() == expected.requirements.len()
                && stored
                    .requirements
                    .iter()
                    .zip(&expected.requirements)
                    .all(|(a, b)| {
                        validates_clause(
                            a,
                            b,
                            content,
                            record.authored_content_at(&a.locator).value(),
                        )
                    })
        }
        _ => false,
    };
    let edges = read_edges(c, id)?;
    let projection = Projection::from_facts(facts)
        .map_err(|err| IndexError::Invalid(format!("Progression on {}: {err}", record.key())))?;
    if !matches
        || projected_edges(record.key(), stored.as_ref())? != edges
        || !sections_match(c, id, stored.is_some(), facts)?
        || !projection.matches(c, id)?
    {
        return Err(IndexError::Invalid(
            "published progression expression or edge evidence differs".into(),
        ));
    }
    Ok(edges.len() + projection.len())
}

#[cfg(test)]
mod tests;
