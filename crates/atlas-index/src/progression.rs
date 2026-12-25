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

pub const PROGRESSION_RECIPE: &str = "record-progression/v19";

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
        self.read_prerequisite_dependents_excluding(key, offset, limit, &[])
    }

    pub fn read_prerequisite_dependents_excluding(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        excluded: &[RecordKey],
    ) -> Result<ProgressionPage<PrerequisiteDependent>, IndexError> {
        let requested = query_limit(limit)?;
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT r.key, json_group_array(e.occurrence_path ORDER BY e.ordinal)
            FROM records target
            JOIN progression_edges e ON e.source_record_id=target.record_id OR e.referenced_record_id=target.record_id
            JOIN records r ON r.record_id=e.target_record_id
            WHERE target.key=?1 AND e.kind='prerequisite'
              AND r.key NOT IN (SELECT value FROM json_each(?4))
            GROUP BY r.record_id
            ORDER BY r.level IS NULL, r.level, r.name_lookup_key, r.key
            LIMIT ?2 OFFSET ?3",
        )?;
        let rows = statement.query_map(
            params![
                key.to_string(),
                requested,
                offset,
                serde_json::to_string(excluded)?
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        let entries = rows
            .map(|row| {
                let (key, paths) = row?;
                Ok(PrerequisiteDependent {
                    record_key: indexed_key(key)?,
                    leaf_paths: serde_json::from_str(&paths)?,
                })
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        Ok(page(entries, limit))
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
    let projection = Projection::from_facts(facts)?;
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
    let projection = Projection::from_facts(facts)?;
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
mod tests {
    mod pools;
    mod spells;
    use super::*;
    use crate::foundation_tests::{build, fixture, record, synchronize_fixture_terms};
    use crate::{SourceRelationshipDirection, SourceRelationshipRequest};
    use atlas_domain::{QueryRecordSelection, QueryRelationship, QueryRelationshipDirection};
    use atlas_record::progression::RuleInputs;
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    use serde_json::json;

    #[test]
    fn progression_from_walk_keeps_nearest_mode_and_only_named_edges() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE records(record_id INTEGER PRIMARY KEY, key TEXT, document_kind TEXT);
             CREATE TABLE record_progression(
                 record_id INTEGER PRIMARY KEY, requirements_json TEXT, ancestry_access_json TEXT
             );
             CREATE TABLE relationship_occurrences(kind TEXT);",
        )
        .unwrap();
        db.execute_batch(concat!(
            include_str!("progression_edges.sql"),
            include_str!("progression_outcomes.sql"),
            include_str!("prepared_progression.sql"),
            include_str!("progression_contributors.sql")
        ))
        .unwrap();
        for id in 1..=12 {
            db.execute(
                "INSERT INTO records VALUES (?1, ?2, 'Item')",
                params![id, format!("feats:record{id:010}")],
            )
            .unwrap();
            let expression = match id {
                4 => json!({"kind": "any_of", "children": [
                    {"kind": "proficiency"},
                    {"kind": "all_of", "children": [{"kind":"record","evidence":"qualified_title"}]}
                ]}),
                5 => json!({"kind":"build_condition"}),
                6 => json!({"kind":"casting"}),
                12 => json!({"kind":"unresolved","text":"A requirement without a linked record"}),
                _ => json!({"kind":"record"}),
            };
            if id <= 7 || id == 12 {
                db.execute(
                    "INSERT INTO record_progression(record_id,part,requirements_json) VALUES (?1, 0, ?2)",
                    params![id, json!([{"expression": expression}]).to_string()],
                )
                .unwrap();
            }
        }
        db.execute(
            "INSERT INTO record_progression(record_id,part,ancestry_access_json) VALUES (8, 0, '[{}]')",
            [],
        )
        .unwrap();
        for (ordinal, (source, dependent)) in [
            (1, 2),
            (1, 2),
            (1, 3),
            (2, 3),
            (2, 4),
            (4, 1),
            (1, 5),
            (1, 6),
            (5, 7),
            (6, 7),
            (9, 6),
            (10, 5),
        ]
        .into_iter()
        .enumerate()
        {
            let path = if dependent == 4 {
                "/requirements/0/expression/children/1/children/0"
            } else {
                "/requirements/0/expression"
            };
            let is_qualified = matches!(dependent, 5 | 6);
            db.execute(
                "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,source_subject,
                   target_record_id,referenced_record_id,field_path,occurrence_path,ordinal)
                 VALUES ('prerequisite',?1,?2,?3,?1,?4,'/system/prerequisites',?5,?6)",
                params![
                    dependent, (!is_qualified).then_some(source),
                    is_qualified.then_some("qualified"), is_qualified.then_some(source), path, ordinal,
                ],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,
               field_path,ordinal,mechanism_json)
             VALUES('feat_access',8,8,11,'/system/rules',0,'{}')",
            [],
        )
        .unwrap();
        let ids = |query: &crate::ValidatedQuery| {
            let compiled = crate::query::compiler::compile_predicate(query, None).unwrap();
            assert!(compiled.proofs.is_empty());
            db.prepare(&format!(
                "SELECT r.record_id FROM records r WHERE ({}) ORDER BY r.record_id",
                compiled.expression
            ))
            .unwrap()
            .query_map(rusqlite::params_from_iter(compiled.parameters), |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        for (expression, expected) in [
            (
                r#"progression_from("feats:record0000000001", ["prerequisites"], "direct")"#,
                vec![2, 3],
            ),
            (
                r#"progression_from("feats:record0000000001", ["prerequisites"], "any_depth")"#,
                vec![2, 3, 4],
            ),
            (
                r#"progression_from("feats:record0000000001", ["prerequisites"], "indirect")"#,
                vec![4],
            ),
            ("has_prerequisites == true", vec![1, 2, 3, 4, 5, 6, 7, 12]),
            ("has_prerequisites == false", vec![8, 9, 10, 11]),
            ("has_dependents == true", vec![1, 2, 4, 5, 6, 9, 10]),
            ("has_dependents == false", vec![3, 7, 8, 11, 12]),
        ] {
            let query = crate::query::parse_where(expression).unwrap();
            assert_eq!(ids(&query), expected, "{expression}");
        }
        let anchors = crate::query::validate_query(&atlas_domain::QueryPredicate::new(
            atlas_domain::QueryExpression::ProgressionFromAnchor {
                link_types: [atlas_domain::ProgressionLinkType::Prerequisites].into(),
            },
        ))
        .unwrap();
        assert_eq!(ids(&anchors), vec![1, 2, 4, 5, 6]);
    }

    #[test]
    fn excluded_operand_replays_against_authored_span_not_presentation_label() {
        use atlas_record::progression::TextRange;
        let authored = "abyssal or carcharodon merfolk heritage";
        let expected = EntryCondition::Test(EntryTest::Record {
            record_key: "heritages:AbyssalMerfolk01".parse().unwrap(),
            label: "Abyssal Merfolk".into(),
            evidence: PrerequisiteEvidence::QualifiedIdentity,
            text_range: Some(TextRange {
                start: 0,
                end: "abyssal".len(),
            }),
        });
        let abstention = EntryCondition::Test(EntryTest::Unresolved {
            text: "abyssal".into(),
        });
        assert!(validates_expression(&abstention, &expected, Some(authored)));
        assert!(!validates_expression(
            &EntryCondition::Test(EntryTest::Unresolved {
                text: "carcharodon".into()
            }),
            &expected,
            Some(authored)
        ));
    }

    #[test]
    fn named_casting_replay_checks_access_and_allows_excluded_spell_abstention() {
        use atlas_record::progression::{NamedSpellAccess, ProgressionIndex, prepare};

        let text = "dispel magic in your spell repertoire";
        let owner = record(
            "feats-srd",
            "Item",
            json!({"_id":"dispelownerxxxxx", "name":"Dispel fixture", "type":"feat", "system":{
                "category":"class", "traits":{"value":["sorcerer"]},
                "prerequisites":{"value":[{"value":text}]}
            }}),
        );
        let spell = record(
            "spells-srd",
            "Item",
            json!({"_id":"dispelspellxxxxx", "name":"Dispel Magic", "type":"spell", "system":{}}),
        );
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&spell.record, &spell.source_path);
        let rules = RuleInputs::read(&owner.record);
        let replay = || prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        let replayed = replay();
        let clause = &replayed.requirements[0];
        let mut modified = clause.clone();
        let EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell { access, .. },
            ..
        }) = &mut modified.expression
        else {
            panic!("expected a named spell with an access qualifier");
        };
        assert_eq!(*access, Some(NamedSpellAccess::InRepertoire));
        *access = None;
        assert!(!validates_clause(
            &modified,
            clause,
            &owner.content,
            Some(text)
        ));

        index.exclude_name("spells-srd", "Dispel Magic");
        let excluded = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        assert!(excluded.record_targets().is_empty());
        assert!(validates_clause(
            &excluded.requirements[0],
            clause,
            &owner.content,
            Some(text)
        ));
    }

    #[test]
    fn compound_abstentions_keep_exact_text_when_standalone_replay_recovers_links() {
        use atlas_record::progression::{ProgressionIndex, prepare};
        for (clause, excluded) in [
            ("Alpha and Beta.", "Alpha"),
            ("Alpha, Beta, or Gamma.", "Alpha"),
            ("Shield Block and Beta.", "Beta"),
        ] {
            let owner = record(
                "items",
                "Item",
                json!({
                    "_id": "dependentxxxxxxx", "name": "Compound", "type": "feat", "system": {
                        "category": "skill", "prerequisites": {"value": [{"value": clause}]}
                    }
                }),
            );
            let mut index = ProgressionIndex::new().unwrap();
            for (pack, id, name) in [
                ("items", "aaaaaaaaaaaaaaaa", "Alpha"),
                ("items", "bbbbbbbbbbbbbbbb", "Beta"),
                ("items", "cccccccccccccccc", "Gamma"),
                ("feats-srd", "jM72TjJ965jocBV8", "Shield Block"),
            ] {
                let candidate = record(
                    pack,
                    "Item",
                    json!({
                        "_id": id, "name": name, "type": "feat", "system": {"category": "skill"}
                    }),
                );
                index.insert(&candidate.record, &candidate.source_path);
            }
            let rules = RuleInputs::read(&owner.record);
            let replayed = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
            assert!(replayed.record_targets().len() >= 2, "{clause}");
            index.exclude_name("items", excluded);
            let mut stored = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
            assert_eq!(
                stored.requirements[0].expression,
                EntryCondition::Test(EntryTest::Unresolved {
                    text: clause.into()
                })
            );
            assert!(validates_clause(
                &stored.requirements[0],
                &replayed.requirements[0],
                &owner.content,
                None,
            ));
            stored.requirements[0].expression = EntryCondition::Test(EntryTest::Unresolved {
                text: clause.trim_end_matches('.').into(),
            });
            assert!(!validates_clause(
                &stored.requirements[0],
                &replayed.requirements[0],
                &owner.content,
                None,
            ));
        }
    }

    #[test]
    fn older_progression_recipe_requires_source_preparation_with_passage_reuse() {
        let input = fixture(true);
        let (_dir, path) = build(&input);
        let c = Connection::open(&path).unwrap();
        let mut old = input.context.clone();
        old.progression_recipe = "record-progression/v12".into();
        let old_json = serde_json::to_string(&old).unwrap();
        c.execute(
            "UPDATE artifact_context SET context_hash=?1, context_json=?2",
            params![crate::codec::sha256(old_json.as_bytes()), old_json],
        )
        .unwrap();
        assert_eq!(
            crate::classify_reference_upgrade(&c).unwrap(),
            crate::ReferenceUpgrade::SourcePreparation,
        );
        assert!(crate::test_support::open_reader(&path).is_err());
        let workspace = atlas_storage::Workspace::at(&path).unwrap();
        let read = workspace
            .read(crate::test_support::TEST_WORKSPACE_SCHEMA_VERSION)
            .unwrap();
        assert!(
            !crate::read_reusable_passage_layouts(&read)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn deity_condition_replay_allows_authored_abstention_but_rejects_reversed_polarity() {
        use atlas_record::progression::{
            BuildCondition, ConditionReference, DivineRequirement, ProgressionIndex, TextRange,
            prepare,
        };
        let clause = "not a worshipper of Walkena.";
        let owner = record(
            "items",
            "Item",
            json!({"_id":"dependentxxxxxxx", "name":"Exclusion", "type":"feat", "system":{
                "category":"skill", "prerequisites":{"value":[{"value":clause}]}
            }}),
        );
        let deity = record(
            "deities",
            "Item",
            json!({"_id":"walkenaxxxxxxxxx", "name":"Walkena", "type":"deity", "system":{}}),
        );
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&deity.record, &deity.source_path);
        let rules = RuleInputs::read(&owner.record);
        let replayed = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        let edges = projected_edges(owner.record.key(), Some(&replayed)).unwrap();
        assert!(edges[0].source_subject.is_some());
        assert!(edges[0].referenced_record.is_none());
        index.exclude_name("deities", "Walkena");
        let stored = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        assert_eq!(
            stored.requirements[0].expression,
            EntryCondition::Test(EntryTest::Unresolved {
                text: clause.into()
            })
        );
        assert!(validates_clause(
            &stored.requirements[0],
            &replayed.requirements[0],
            &owner.content,
            Some(clause)
        ));

        let mut tampered = replayed.requirements[0].clone();
        let EntryCondition::Test(EntryTest::BuildCondition {
            condition,
            name_range,
            ..
        }) = &mut tampered.expression
        else {
            panic!("expected a typed deity exclusion");
        };
        *condition = BuildCondition::Divine(DivineRequirement::Worships {
            deity: ConditionReference {
                record_key: deity.record.key().clone(),
            },
        });
        *name_range = Some(TextRange { start: 20, end: 27 });
        assert!(!validates_clause(
            &tampered,
            &replayed.requirements[0],
            &owner.content,
            Some(clause)
        ));
    }

    #[test]
    fn casting_abstention_requires_the_exact_written_operand_and_other_branch() {
        use atlas_record::progression::{ProgressionIndex, prepare};
        let clause = "Charisma +2 or ability to cast fireball.";
        let owner = record(
            "items",
            "Item",
            json!({
                "_id": "dependentxxxxxxx", "name": "Compound", "type": "feat", "system": {
                    "category": "skill", "prerequisites": {"value": [{"value": clause}]}
                }
            }),
        );
        let spell = record(
            "spells-srd",
            "Item",
            json!({"_id": "sxQZ6yqTn0czJxVd", "name": "Fireball", "type": "spell", "system": {}}),
        );
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&spell.record, &spell.source_path);
        let rules = RuleInputs::read(&owner.record);
        let replayed = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        assert_eq!(replayed.record_targets().len(), 1);
        index.exclude_name("spells-srd", "Fireball");
        let mut stored = prepare(&rules, &owner.source_path, &index, &owner.content).unwrap();
        assert!(stored.record_targets().is_empty());
        let replay = |stored: &ProgressionRecord| {
            validates_clause(
                &stored.requirements[0],
                &replayed.requirements[0],
                &owner.content,
                Some(clause),
            )
        };
        assert!(replay(&stored));
        let EntryCondition::Any(children) = &mut stored.requirements[0].expression else {
            panic!("expected the existing partial alternative");
        };
        children[1] = EntryCondition::Test(EntryTest::Unresolved {
            text: "fireball".into(),
        });
        assert!(!replay(&stored));
        stored.requirements[0].expression = EntryCondition::Test(EntryTest::Unresolved {
            text: clause.into(),
        });
        assert!(!replay(&stored));
    }

    fn progression_fixture(
        pack_systems: BTreeMap<String, Option<String>>,
    ) -> (crate::IndexBuildInput, String) {
        let mut input = fixture(false);
        for pack in ["feats-srd", "classfeatures"] {
            input.packs.push(crate::IndexBuildPack {
                pack_id: pack.into(),
                label: pack.into(),
                document_kind: "Item".into(),
                declared_path: format!("packs/{pack}"),
            });
        }
        let packs: Vec<_> = input
            .packs
            .iter()
            .map(|pack| pack.pack_id.clone())
            .collect();
        input.inventory = crate::CompleteSourceInventory::checked(
            &input.context.source_fingerprint,
            packs.clone(),
            packs,
        )
        .unwrap();
        let (expected_entry_count, entry_keys_sha256) =
            crate::reference_inventory_identity(std::iter::empty()).unwrap();
        input.context.reference_preparation = Some(crate::ReferencePreparation {
            source_package: Some("pf2e".into()),
            pack_systems,
            recipe: "fixture-reference/v1".into(),
            input_hash: crate::codec::sha256(b"fixture references"),
            coverage: crate::ReferenceCoverage::TraitsOnly,
            expected_entry_count,
            entry_keys_sha256,
        });
        let preparation_hash = input.context.preparation_sha256().unwrap();
        for prepared in &mut input.records {
            prepared
                .preparation_context_hash
                .clone_from(&preparation_hash);
        }
        (input, preparation_hash)
    }

    #[test]
    fn exact_heritage_choices_and_native_feats_share_both_eligible_endpoints() {
        let (mut input, preparation_hash) = progression_fixture(BTreeMap::from([(
            "classfeatures".into(),
            Some("sf2e".into()),
        )]));
        let ancestry = "dwarfexample0001";
        let heritage = "heritageexact001";
        let sibling = "heritageexact000";
        let versatile = "heritagevers0010";
        let feat = "dwarffeatexample";
        let conflicting = "wrongparent00001";
        let unrelated = "broadfeatexample";
        let mut sources = Vec::new();
        sources.push(record(
            "items",
            "Item",
            json!({
                "_id": ancestry, "name": "Dwarf", "type": "ancestry",
                "system": { "traits": { "value": ["dwarf", "humanoid"] } }
            }),
        ));
        sources.push(record(
            "items",
            "Item",
            json!({
                "_id": "elfexample000001", "name": "Elf", "type": "ancestry",
                "system": { "traits": { "value": ["elf", "humanoid"] } }
            }),
        ));
        sources.push(record(
            "classfeatures",
            "Item",
            json!({
                "_id": "foreigndwarf0001", "name": "Dwarf", "type": "ancestry",
                "system": { "traits": { "value": ["dwarf"] } }
            }),
        ));
        for (id, slug, is_versatile) in [
            // The lowest heritage key is deliberately inserted second.
            (heritage, "dwarf", false),
            (sibling, "dwarf", false),
            (versatile, "dwarf", true),
            (conflicting, "elf", false),
        ] {
            sources.push(record("items", "Item", json!({
                "_id": id, "name": id, "type": "heritage",
                "system": {
                    "ancestry": if is_versatile { serde_json::Value::Null } else { json!({"uuid": format!("Compendium.pf2e.items.Item.{ancestry}"), "slug": slug, "name": "Dwarf"}) },
                    "traits": {"value": if is_versatile { vec!["versatile-heritage"] } else { vec![] }}
                }
            })));
        }
        let listed = "listedfeat000001";
        for (id, trait_key, level) in [
            (feat, "dwarf", json!(1.5)),
            (unrelated, "humanoid", json!(1.5)),
            (listed, "dwarf", json!(3)),
        ] {
            sources.push(record(
                "feats-srd",
                "Item",
                json!({
                    "_id": id, "name": id, "type": "feat",
                    "system": {"category": "ancestry", "level": {"value": level}, "traits": {"value": [trait_key]}}
                }),
            ));
        }
        for source in &mut sources {
            source.preparation_context_hash = preparation_hash.clone();
        }
        input.records.extend(sources);
        input.context.source_file_count = input.records.len();
        synchronize_fixture_terms(&mut input);
        let (_directory, artifact) = build(&input);
        let reader = crate::test_support::open_reader(&artifact).unwrap();
        let ancestry = format!("items:{ancestry}").parse::<RecordKey>().unwrap();
        let heritage = format!("items:{heritage}").parse::<RecordKey>().unwrap();
        let feat = format!("feats-srd:{feat}").parse::<RecordKey>().unwrap();
        let unrelated = format!("feats-srd:{unrelated}")
            .parse::<RecordKey>()
            .unwrap();
        let outward = reader
            .native_ancestry_connections(&ancestry, SourceRelationshipDirection::Outgoing, 0, 12)
            .unwrap();
        assert!(
            outward
                .entries
                .iter()
                .any(|edge| edge.neighbor == heritage && edge.feat.is_none())
        );
        let sibling = format!("items:{sibling}").parse::<RecordKey>().unwrap();
        let offer = outward
            .entries
            .iter()
            .find(|edge| edge.neighbor == feat)
            .unwrap();
        assert_eq!(offer.heritage, sibling);
        let membership = offer.feat.as_ref().unwrap();
        assert_eq!(membership.ancestry, ancestry);
        assert_eq!(membership.target, feat);
        assert_eq!(membership.trait_key, "dwarf");
        assert_eq!(
            reader.native_ancestry_feat_levels(&ancestry).unwrap(),
            vec![Some(3), None]
        );
        assert_eq!(
            reader.ancestry_feat_pool_levels("dwarf").unwrap(),
            vec![Some(3), None]
        );
        let heritage_pool = reader
            .read_ancestry_feat_pool_level("dwarf", FeatLevelSelection::Level(None), 0, 1)
            .unwrap();
        assert!(!heritage_pool.has_more);
        assert_eq!(heritage_pool.entries, vec![feat.clone()]);
        let unlisted = reader
            .native_ancestry_feat_page(&ancestry, FeatLevelSelection::Level(None), 0, 1)
            .unwrap();
        assert!(!unlisted.has_more);
        assert_eq!(unlisted.entries[0].neighbor, feat);
        assert_eq!(unlisted.entries[0].heritage, sibling);
        assert_eq!(unlisted.entries[0].feat, offer.feat);
        assert!(
            reader
                .native_ancestry_feat_page(&ancestry, FeatLevelSelection::Level(Some(1)), 0, 1)
                .unwrap()
                .entries
                .is_empty()
        );
        let listed = format!("feats-srd:{listed}").parse::<RecordKey>().unwrap();
        let heritage_any = reader
            .read_ancestry_feat_pool_level("dwarf", FeatLevelSelection::Any, 0, 12)
            .unwrap();
        assert_eq!(heritage_any.entries, [listed.clone(), feat.clone()]);
        let ancestry_any = reader
            .native_ancestry_feat_page(&ancestry, FeatLevelSelection::Any, 0, 12)
            .unwrap();
        assert_eq!(
            ancestry_any
                .entries
                .into_iter()
                .map(|entry| entry.neighbor)
                .collect::<Vec<_>>(),
            [listed, feat.clone()]
        );
        let scope = [
            ancestry.clone(),
            heritage.clone(),
            feat.clone(),
            unrelated.clone(),
        ];
        let matches = |predicate| {
            reader
                .eligible_keys(
                    &predicate,
                    Some(&scope),
                    atlas_domain::ResultSort::attribute(
                        atlas_domain::SortField::Name,
                        atlas_domain::SortDirection::Asc,
                    ),
                    0,
                    scope.len(),
                )
                .unwrap()
                .keys
        };
        for depth in ["direct", "any_depth", "indirect"] {
            let offers = crate::query::parse_where(&format!(
                "progression_from('{ancestry}', ['offers'], '{depth}')"
            ))
            .unwrap();
            let expected = if depth == "indirect" {
                vec![]
            } else {
                vec![feat.clone()]
            };
            assert_eq!(matches(offers), expected);
        }
        let anchors = crate::query::validate_query(
            &serde_json::from_value(json!({
                "kind": "progression_from_anchor", "link_types": ["offers"]
            }))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(matches(anchors), vec![ancestry.clone()]);
        assert!(
            reader
                .read_progression_paths(
                    &ancestry,
                    SourceRelationshipDirection::Outgoing,
                    (0, 12),
                    false,
                    None,
                    None
                )
                .unwrap()
                .entries
                .is_empty()
        );
        for endpoint in [heritage, sibling.clone(), feat.clone()] {
            assert!(reader.record_has_progression(&endpoint).unwrap());
            let inward = reader
                .native_ancestry_connections(
                    &endpoint,
                    SourceRelationshipDirection::Incoming,
                    0,
                    12,
                )
                .unwrap();
            assert_eq!(inward.entries.len(), 1);
            assert_eq!(inward.entries[0].neighbor, ancestry);
            if endpoint == feat {
                assert_eq!(inward.entries[0].heritage, sibling);
                assert_eq!(inward.entries[0].feat, offer.feat);
            } else {
                assert_eq!(inward.entries[0].heritage, endpoint);
                assert!(inward.entries[0].feat.is_none());
            }
        }
        assert!(reader.record_has_progression(&ancestry).unwrap());
        assert!(!reader.record_has_progression(&unrelated).unwrap());
        for key in [versatile, conflicting] {
            let key = format!("items:{key}").parse::<RecordKey>().unwrap();
            assert!(!reader.record_has_progression(&key).unwrap());
        }
        let mut competitor = record(
            "items",
            "Item",
            json!({
                "_id": "dwarfcompetitor1", "name": "Another Dwarf", "type": "ancestry",
                "system": { "traits": { "value": ["dwarf"] } }
            }),
        );
        competitor.preparation_context_hash = preparation_hash;
        input.records.push(competitor);
        input.context.source_file_count = input.records.len();
        synchronize_fixture_terms(&mut input);
        let (_directory, artifact) = build(&input);
        let reader = crate::test_support::open_reader(&artifact).unwrap();
        assert!(
            reader
                .native_ancestry_feat_levels(&ancestry)
                .unwrap()
                .is_empty()
        );
    }

    fn resolve_fixture_references(input: &mut crate::IndexBuildInput) {
        let mut resolver = atlas_record::source_record::SourceReferenceIndex::default();
        for source in &input.records {
            resolver.insert_source(source.record.key(), source.record.source());
        }
        for source in &mut input.records {
            source.content = atlas_record::source_record::prepare_record_content(
                &source.record,
                input.context.audience,
                None,
                Some(&resolver),
            );
            source.relationships = atlas_record::source_record::resolve_source_relationships(
                &source.record,
                Some(&resolver),
            );
        }
        input.context.source_file_count = input.records.len();
        synchronize_fixture_terms(input);
    }

    #[test]
    fn progression_from_projects_class_selections_only_in_search() {
        use atlas_domain::{
            ProgressionLinkType, QueryExpression, QueryPredicate, ResultSort, SortDirection,
            SortField,
        };
        use atlas_record::progression::ProgressionSubject;
        let option: RecordKey = "classfeatures:RuffianOption001".parse().unwrap();
        let direct: RecordKey = "feats-srd:RacketFeat000001".parse().unwrap();
        let indirect: RecordKey = "feats-srd:SecondFeat000001".parse().unwrap();
        for denied in [None, Some("classfeatures"), Some("feats-srd")] {
            let systems = denied
                .into_iter()
                .map(|pack| (pack.into(), Some("sf2e".into())))
                .collect();
            let (mut input, hash) = progression_fixture(systems);
            let mut choice = record(
                "classfeatures",
                "Item",
                json!({
                    "_id":option.id().as_str(), "type":"feat", "name":"Ruffian",
                    "system":{"category":"classfeature", "traits":{"value":["rogue"],"otherTags":["rogue-racket"]}}
                }),
            );
            choice.preparation_context_hash.clone_from(&hash);
            input.records.push(choice);
            for (key, name, clauses) in [
                (
                    &direct,
                    "First Feat",
                    json!([{"value":"Ruffian racket"},{"value":"Ruffian Rogue"}]),
                ),
                (&indirect, "Second Feat", json!([{"value":"First Feat"}])),
            ] {
                let mut feat = record(
                    "feats-srd",
                    "Item",
                    json!({
                        "_id":key.id().as_str(), "type":"feat", "name":name,
                        "system":{"category":"class","traits":{"value":["rogue"]},"prerequisites":{"value":clauses}}
                    }),
                );
                feat.preparation_context_hash.clone_from(&hash);
                input.records.push(feat);
            }
            input.context.source_file_count = input.records.len();
            synchronize_fixture_terms(&mut input);
            let (_dir, path) = build(&input);
            let reader = crate::test_support::open_reader(&path).unwrap();
            let search = |query: &crate::ValidatedQuery| {
                reader
                    .eligible_keys(
                        query,
                        None,
                        ResultSort::attribute(SortField::Name, SortDirection::Asc),
                        0,
                        10,
                    )
                    .unwrap()
                    .keys
            };
            let from = |links, depth| {
                let source = format!("progression_from('{option}', {links}, '{depth}')");
                search(&crate::query::parse_where(&source).unwrap())
            };
            let picker = crate::query::validate_query(&QueryPredicate::new(
                QueryExpression::ProgressionFromAnchor {
                    link_types: [ProgressionLinkType::Prerequisites].into(),
                },
            ))
            .unwrap();
            assert_eq!(search(&picker).contains(&option), denied.is_none());
            if denied.is_some() {
                assert!(from("['prerequisites']", "direct").is_empty());
                continue;
            }
            for (depth, expected) in [
                ("direct", vec![direct.clone()]),
                ("indirect", vec![indirect.clone()]),
                ("any_depth", vec![direct.clone(), indirect.clone()]),
            ] {
                reader.reset_read_metrics();
                assert_eq!(from("['prerequisites']", depth), expected);
                assert_eq!(reader.read_metrics().sql_statements, 1);
                assert_eq!(reader.read_metrics().source_body_decodes, 0);
                assert_eq!(from("['prerequisites','offers']", depth), expected);
            }
            assert!(from("['offers','grants','required_dedications']", "direct").is_empty());
            assert!(reader.record_has_progression(&option).unwrap());
            assert!(
                reader
                    .read_progression_paths(
                        &option,
                        SourceRelationshipDirection::Outgoing,
                        (0, 10),
                        false,
                        None,
                        None
                    )
                    .unwrap()
                    .entries
                    .is_empty()
            );
            let requirements = reader
                .read_progression(&direct)
                .unwrap()
                .unwrap()
                .requirements;
            let subject = |index: usize| {
                requirements[index]
                    .expression
                    .progression_subject(&direct)
                    .unwrap()
                    .unwrap()
            };
            let ProgressionSubject::Requirement(key) = subject(0) else {
                panic!("expected a selection")
            };
            assert_eq!(subject(1), ProgressionSubject::Requirement(key.clone()));
            assert_eq!(
                reader.read_subject_references(&key).unwrap(),
                std::slice::from_ref(&option)
            );
            let required = reader
                .read_prerequisite_dependents(&option, 0, 10)
                .unwrap()
                .entries;
            let dependents = reader.read_subject_dependents(&key, 0, 10).unwrap().entries;
            assert_eq!(required.len(), 1);
            assert_eq!(dependents.len(), 1);
            assert_eq!(required[0].record_key, direct);
            assert_eq!(dependents[0].record_key, direct);
            assert_eq!(required[0].leaf_paths, dependents[0].leaf_paths);
            assert_eq!(required[0].leaf_paths.len(), 2);
        }
    }

    fn pinned_input(files: &[(&str, &str)], drift: bool) -> crate::IndexBuildInput {
        let (mut input, hash) = progression_fixture(BTreeMap::new());
        let pin = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e");
        for &(pack, file) in files {
            let kind = if pack == "journals" {
                "JournalEntry"
            } else {
                "Item"
            };
            if !input.packs.iter().any(|p| p.pack_id == pack) {
                input.packs.push(crate::IndexBuildPack {
                    pack_id: pack.into(),
                    label: pack.into(),
                    document_kind: kind.into(),
                    declared_path: format!("packs/{pack}"),
                });
            }
            let bytes = std::fs::read(pin.join(format!("{file}.json"))).unwrap();
            let mut source: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if drift
                && (pack == "actionspf2e"
                    || matches!(
                        file,
                        "feats/skill/level-1/additional-lore" | "class-features/combat-flexibility"
                    ))
            {
                source["system"]["description"]["value"] = json!("<p>Changed action.</p>");
            }
            let mut prepared = record(pack, kind, source);
            // Class slots and casting features bind the original source bytes.
            if pack == "classes" || (pack == "classfeatures" && !drift) {
                prepared.content_hash = crate::codec::sha256(&bytes);
            }
            prepared.preparation_context_hash.clone_from(&hash);
            input.records.push(prepared);
        }
        let packs: Vec<_> = input.packs.iter().map(|p| p.pack_id.clone()).collect();
        input.inventory = crate::CompleteSourceInventory::checked(
            &input.context.source_fingerprint,
            packs.clone(),
            packs,
        )
        .unwrap();
        resolve_fixture_references(&mut input);
        input
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn class_slot_preparation_retains_familiar_acquisition_routes() {
        use atlas_domain::CompanionCapability::Familiar;
        let sources = [
            ("classes", "classes/witch"),
            ("classfeatures", "class-features/familiar-witch"),
        ];
        let witch = RecordKey::parse("classes:bYDXk9HUMKOuym9h").unwrap();
        let familiar = RecordKey::parse("classfeatures:yksPhweBZYVCsE1A").unwrap();
        for with_class in [true, false] {
            let files = if with_class {
                &sources[..]
            } else {
                &sources[1..]
            };
            let (_dir, path) = build(&pinned_input(files, false));
            let reader = crate::test_support::open_reader(&path).unwrap();
            if with_class {
                let schedule = reader.class_schedule(&witch).unwrap().unwrap();
                assert_eq!(schedule.ranks["advanced_weapons"].value, Some(0));
                assert_eq!(schedule.ranks["unarmed_attacks"].value, Some(1));
            }
            let providers = reader.companion_providers(&[Familiar].into()).unwrap();
            let provider = providers[&Familiar]
                .iter()
                .find(|p| p.key == familiar)
                .unwrap();
            assert_eq!(provider.paths.iter().any(|path| {
                matches!(path.as_slice(), [step] if step.source == witch && step.target == familiar)
            }), with_class);
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn all_selector_pools_support_compound_paged_membership() {
        use atlas_domain::{ResultSort, SortDirection, SortField};
        let input = pinned_input(
            &[
                ("ancestries", "ancestries/elf"),
                ("heritages", "heritages/elf/woodland-elf"),
                ("feats-srd", "feats/ancestry/elf/level-1/woodcraft"),
                (
                    "feats-srd",
                    "feats/ancestry/versatile-heritages/aiuvarin/elf-atavism",
                ),
                ("feats-srd", "feats/general/level-1/adopted-ancestry"),
                ("feats-srd", "feats/general/level-3/ancestral-paragon"),
                ("feats-srd", "feats/ancestry/human/level-1/general-training"),
                ("feats-srd", "feats/ancestry/human/level-1/natural-ambition"),
                ("feats-srd", "feats/ancestry/human/level-9/multitalented"),
                ("classfeatures", "class-features/combat-flexibility"),
                ("classfeatures", "class-features/improved-flexibility"),
            ],
            false,
        );
        let (_dir, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        let order = ResultSort::attribute(SortField::Name, SortDirection::Asc);
        let key = |s: &str| RecordKey::parse(s).unwrap();
        let elf = key("heritages:nW1gi13E62Feto2w");
        let woodcraft = key("feats-srd:Y1bEisU8jVCsIYk3");
        let providers = [
            (key("feats-srd:7BVl9lFf0wuTjBgM"), &elf),
            (key("feats-srd:ihN8gkHSdPG9Trte"), &woodcraft),
            (key("feats-srd:m7KjpkAAh9PptJsY"), &woodcraft),
        ];
        let roles =
            "['prerequisites','offers','grants','conditional_grants','required_dedications']";
        reader.reset_read_metrics();
        for (provider, target) in &providers {
            let pool = reader
                .selection_pool_page(provider, 0, 25, false, None)
                .unwrap();
            assert!(
                pool.entries
                    .iter()
                    .flatten()
                    .any(|entry| &entry.fact.target == *target),
                "{provider}"
            );
            let query = crate::query::parse_where(&format!(
                "has_progression==true && progression_from('{provider}',{roles},'any_depth')"
            ))
            .unwrap();
            let page = reader
                .eligible_keys(&query, None, order.clone(), 0, 25)
                .unwrap();
            assert!(page.keys.contains(target), "{provider}");
            let beyond = reader
                .eligible_keys(&query, None, order.clone(), 25, 25)
                .unwrap();
            assert!(beyond.keys.is_empty());
            assert_eq!(beyond.total, page.total);
        }
        let indirect =
            |i: usize| format!("progression_from('{}',{roles},'indirect')", providers[i].0);
        let query =
            crate::query::parse_where(&format!("{} || {}", indirect(0), indirect(1))).unwrap();
        reader.eligible_keys(&query, None, order, 0, 25).unwrap();
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn improved_flexibility_needs_both_checked_descriptions() {
        use atlas_record::progression::access::{AccessMechanism, selectable::Pool};
        let files = [
            ("classfeatures", "class-features/combat-flexibility"),
            ("classfeatures", "class-features/improved-flexibility"),
            ("feats-srd", "feats/class/fighter/level-1/double-slice"),
        ];
        let provider = "classfeatures:W2rwudMNcAxs8VoX".parse().unwrap();
        for (sources, drift, expected) in [
            (&files[..], false, true),
            (&files[1..], false, false),
            (&files[..], true, false),
        ] {
            let (_dir, path) = build(&pinned_input(sources, drift));
            let reader = crate::test_support::open_reader(&path).unwrap();
            let page = reader
                .selection_pool_page(&provider, 0, 1, false, None)
                .unwrap();
            assert!(!page.has_more);
            if expected {
                let pools = page.entries[0]
                    .iter()
                    .map(|r| match r.fact.mechanism {
                        AccessMechanism::Selectable { pool, .. } => pool,
                        _ => panic!("expected selectable route"),
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    pools,
                    [
                        Pool::ImprovedFlexibilityFirst,
                        Pool::ImprovedFlexibilitySecond
                    ]
                );
            } else {
                assert!(page.entries.is_empty());
            }
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn grants_page_atomically_and_reverse_prioritizes_named_sources() {
        let input = pinned_input(
            &[
                (
                    "feats-srd",
                    "feats/archetype/captivator/level-2/captivator-dedication",
                ),
                (
                    "feats-srd",
                    "feats/ancestry/samsaran/level-9/memory-of-skill",
                ),
                ("feats-srd", "feats/archetype/loremaster/quick-study"),
                (
                    "feats-srd",
                    "feats/archetype/pathfinder-agent/pathfinder-agent-dedication",
                ),
            ],
            false,
        );
        let (_dir, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        let named: RecordKey = "feats-srd:IrxtH1BFlUOS0DnQ".parse().unwrap();
        let broad: RecordKey = "feats-srd:7UDWeLq8OAL04gHR".parse().unwrap();
        let agent: RecordKey = "feats-srd:QnB5ArlO4wlRXQ2E".parse().unwrap();
        let lore: RecordKey = "feats-srd:aLJsBBZzlUK3G8MW".parse().unwrap();
        let read =
            |k: &RecordKey, offset| reader.read_outcome_paths(Some(k), None, offset, 1).unwrap();
        let page = read(&named, 0);
        assert_eq!(page.grants.len(), 1);
        assert_eq!(page.entries.len(), 4);
        assert_eq!(page.rank_routes.len(), 4);
        for (&atlas_domain::EffectAddress(part, step, index), &link) in &page.rank_routes {
            let grant = &page.grants[&part];
            let atlas_domain::Effect::Proficiency(rank) = &grant.steps[step].effects[index] else {
                panic!("link must address a rank")
            };
            let atlas_domain::Effect::Proficiency(linked) = &page.entries[link].outcome else {
                panic!("expected rank route")
            };
            assert_eq!((&rank.subject, rank.rank), (&linked.subject, linked.rank));
            assert_eq!(rank.option, linked.option);
        }
        assert!(page.has_more);
        let next = read(&named, 1);
        assert_eq!(next.entries.len(), 1);
        assert!(!next.has_more);
        let page = read(&broad, 0);
        assert_eq!(page.grants.values().next().unwrap().ranks().count(), 3);
        assert!(page.entries.is_empty() && !page.has_more);
        assert!(reader.record_has_progression(&lore).unwrap());
        let page = read(&lore, 0);
        assert_eq!(page.grants.len(), 1);
        assert!(page.entries.is_empty() && !page.has_more);
        let page = read(&agent, 0);
        assert!(page.has_more);
        let next = read(&agent, 1);
        assert!(!next.has_more);
        assert_ne!(page.grants.keys().next(), next.grants.keys().next());
        let target = atlas_record::progression::skill_rank_subject_key(
            atlas_domain::ProficiencySubject::Skill {
                name: "Deception".into(),
            },
            atlas_domain::ProficiencyRank::Expert,
        )
        .unwrap();
        let reverse = |offset| {
            reader
                .read_outcome_paths(None, Some(&target), offset, 1)
                .unwrap()
        };
        assert_eq!(reverse(0).entries[0].record, named);
        assert!(!reverse(0).entries[0].broad_only);
        assert!(reverse(1).entries[0].broad_only);
        assert!(reverse(1).has_more);
        assert_eq!(reverse(2).entries[0].record, broad);
        assert!(!reverse(2).has_more);
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn shared_prompts_survive_one_entry_reads_without_sibling_training() {
        use SourceRelationshipDirection::{Incoming, Outgoing};
        use atlas_domain::{
            ActivationCondition, Domain, GrantComparison, GuardTest, ProficiencyState,
            ProficiencySubject,
        };
        let input = pinned_input(
            &[
                (
                    "backgrounds",
                    "backgrounds/adventure-paths/shades-of-blood/stargazer",
                ),
                (
                    "backgrounds",
                    "backgrounds/adventure-paths/kingmaker/brevic-noble",
                ),
                ("feats-srd", "feats/skill/level-1/assurance"),
                ("feats-srd", "feats/skill/level-1/specialty-crafting"),
                ("feats-srd", "feats/skill/level-1/multilingual"),
                ("feats-srd", "feats/skill/level-1/underwater-marauder"),
                ("feats-srd", "feats/skill/level-1/terrain-expertise"),
                ("feats-srd", "feats/skill/level-1/group-impression"),
                ("feats-srd", "feats/skill/level-1/charming-liar"),
            ],
            false,
        );
        let (_dir, path) = build(&input);
        let stargazer: RecordKey = "backgrounds:HWOGbaRGXazklBMT".parse().unwrap();
        let noble: RecordKey = "backgrounds:U8347JbRAjhowP1q".parse().unwrap();
        let reader = crate::test_support::open_reader(&path).unwrap();
        let focus = reader
            .read_outcome_paths(Some(&stargazer), None, 0, 1)
            .unwrap();
        assert!(focus.has_more);
        assert_eq!(focus.grants.len(), 1);
        assert_eq!(focus.entries.len(), 3);
        for entry in &focus.entries {
            let atlas_domain::Effect::Proficiency(rank) = &entry.outcome else {
                panic!("expected a skill")
            };
            let page = reader
                .read_outcome_paths(None, Some(&entry.subject), 0, 1)
                .unwrap();
            assert_eq!(page.entries[0].record, stargazer);
            assert_eq!(page.entries[0].prompts, entry.prompts);
            let Domain::Literals(options) = &entry.prompts[0].domain else {
                panic!("expected skill alternatives")
            };
            let option = options[rank.option.unwrap()].as_ref().unwrap();
            assert_eq!(rank.eligibility, option.eligibility);
            assert!(
                matches!(&rank.subject,ProficiencySubject::Skill{name} if name.eq_ignore_ascii_case(&option.value))
            );
        }
        drop(reader);
        // The award page must not decode any sibling training to recover its prompt.
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            db.execute(
                r#"UPDATE record_progression SET grant_json='{"steps":[{}]}' WHERE part=1
            AND record_id IN (SELECT record_id FROM records WHERE key IN (?1,?2))"#,
                [stargazer.to_string(), noble.to_string()],
            )
            .unwrap(),
            2
        );
        let reader = crate::test_support::open_reader(&path).unwrap();
        for (key, count) in [(&stargazer, 1), (&noble, 6)] {
            let mut seen = BTreeSet::new();
            for offset in 0..count {
                reader.reset_read_metrics();
                let page = reader
                    .read_declared_grant_paths(key, Outgoing, offset, 1)
                    .unwrap();
                let [entry] = page.entries.as_slice() else {
                    panic!("missing entry for {key}")
                };
                assert_eq!(page.has_more, offset + 1 < count);
                let award = &entry.award;
                assert_eq!(reader.read_metrics().source_body_decodes, 0);
                assert!(reader.read_metrics().sql_statements <= 2);
                let [prompt] = award.prompts.as_slice() else {
                    panic!("missing prompt for {key}")
                };
                assert_eq!(prompt.producer, 0);
                let Domain::Literals(values) = &prompt.domain else {
                    panic!("expected literal prompt")
                };
                let tokens: Vec<_> = values
                    .iter()
                    .map(|v| v.as_ref().unwrap().value.as_str())
                    .collect();
                if key == &stargazer {
                    assert_eq!(tokens, ["arcana", "nature", "occultism"]);
                    let declaration = award.receipt.declaration.as_ref().unwrap();
                    assert!(
                        matches!(declaration.choices.as_slice(), [atlas_domain::GrantChoice::FromChoice { flag, producer:0, values }] if flag=="assurance" && *values==tokens)
                    );
                    for (entry, skill) in values.iter().zip(["Arcana", "Nature", "Occultism"]) {
                        assert_eq!(
                            entry.as_ref().unwrap().eligibility,
                            Some(ActivationCondition::Test(GuardTest::PriorRank {
                                subject: ProficiencySubject::Skill { name: skill.into() },
                                comparison: GrantComparison::Exact,
                                rank: ProficiencyState::Untrained,
                            }))
                        );
                    }
                } else {
                    assert_eq!(
                        tokens,
                        [
                            "garess", "lebeda", "lodovka", "medvyed", "orlovsky", "surtova"
                        ]
                    );
                    let Some(ActivationCondition::Test(GuardTest::Choice {
                        producer: 0,
                        option,
                        value,
                        ..
                    })) = &award.condition
                    else {
                        panic!("expected a lineage")
                    };
                    assert_eq!(*value, tokens[*option]);
                    assert!(seen.insert(*option));
                }
                let reverse = reader
                    .read_declared_grant_paths(&award.receipt.target, Incoming, 0, 1)
                    .unwrap();
                assert_eq!(reverse.entries[0].owner, *key);
                assert_eq!(reverse.entries[0].award, *award);
            }
        }
        drop(reader);
        // A missing definition or an unrelated producer at the same array offset
        // must not satisfy a shared reference. Local Astronomy Lore still resolves.
        let original: String = db
            .query_row(
                "SELECT choices_json FROM record_progression JOIN records USING(record_id)
                 WHERE part=0 AND key=?1",
                [stargazer.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let mut prompts: serde_json::Value = serde_json::from_str(&original).unwrap();
        let duplicate = serde_json::json!([prompts[0], prompts[0]]);
        prompts[0]["producer"] = 47.into();
        for mutation in [Some(duplicate.to_string()), Some(prompts.to_string()), None] {
            assert_eq!(
                db.execute(
                    "UPDATE record_progression SET choices_json=?2 WHERE part=0
                     AND record_id=(SELECT record_id FROM records WHERE key=?1)",
                    (stargazer.to_string(), mutation)
                )
                .unwrap(),
                1
            );
            let reader = crate::test_support::open_reader(&path).unwrap();
            assert!(
                reader
                    .read_declared_grant_paths(&stargazer, Outgoing, 0, 1)
                    .is_err()
            );
            let local = reader
                .read_outcome_paths(Some(&stargazer), None, 1, 1)
                .unwrap();
            assert_eq!(local.entries.len(), 1);
            assert!(local.entries[0].prompts.is_empty());
            let reverse = reader
                .read_outcome_paths(None, Some(&local.entries[0].subject), 0, 1)
                .unwrap();
            assert_eq!(reverse.entries[0].record, stargazer);
            assert!(reverse.entries[0].prompts.is_empty());
            assert!(
                matches!(&local.entries[0].outcome, atlas_domain::Effect::Proficiency(p) if matches!(&p.subject,ProficiencySubject::Lore{name} if name=="Astronomy Lore"))
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_schedule_replay_checks_journal_admission() {
        let files = [
            (
                "feats-srd",
                "feats/archetype/wizard/level-4/basic-wizard-spellcasting",
            ),
            ("journals", "journals/archetypes"),
        ];
        for (present, admitted) in [(true, true), (false, false), (true, false)] {
            let mut input = pinned_input(if present { &files } else { &files[..1] }, false);
            if present && !admitted {
                input
                    .context
                    .reference_preparation
                    .as_mut()
                    .unwrap()
                    .pack_systems
                    .insert("journals".into(), Some("sf2e".into()));
                let hash = input.context.preparation_sha256().unwrap();
                for prepared in &mut input.records {
                    prepared.preparation_context_hash.clone_from(&hash);
                }
            }
            let owner = input
                .records
                .iter()
                .find(|p| p.record.key().pack().as_str() == "feats-srd")
                .unwrap()
                .record
                .key()
                .clone();
            let (_dir, path) = build(&input);
            crate::validate_artifact(&path).unwrap();
            let reader = crate::test_support::open_reader(&path).unwrap();
            let page = reader.read_outcome_paths(Some(&owner), None, 0, 1).unwrap();
            assert_eq!(page.unresolved.is_empty(), admitted);
            let slots = |entries: &[crate::OutcomePath]| {
                entries.iter().filter(|row| matches!(
                &row.outcome, atlas_domain::Effect::Advancement(a) if matches!(a.as_ref(),atlas_domain::Advancement::Spell(s) if s.journal.is_some())
            )).count()
            };
            assert_eq!(slots(&page.entries) > 0, admitted);
            for row in page.entries {
                let reverse = reader
                    .read_outcome_paths(None, Some(&row.subject), 0, 1)
                    .unwrap();
                assert!(
                    reverse
                        .entries
                        .iter()
                        .any(|e| e.record == owner && e.outcome == row.outcome)
                );
            }
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_linked_evidence_refresh_replays_both_directions() {
        let files = [
            (
                "feats-srd",
                "feats/archetype/loremaster/loremaster-dedication",
            ),
            (
                "boons-and-curses",
                "boons-and-curses/nocticula-moderate-curse",
            ),
            ("actionspf2e", "actions/skill/decipher-writing"),
        ];
        let owner: RecordKey = "feats-srd:lyD6eXl4wc7Pq61q".parse().unwrap();
        let original = pinned_input(&files, false);
        let (_dir, path) = build(&original);
        let target = {
            let reader = crate::test_support::open_reader(&path).unwrap();
            let page = reader
                .read_outcome_paths(Some(&owner), None, 0, 10)
                .unwrap();
            page.entries
                .iter()
                .find(|e| e.subject.contains("expert"))
                .unwrap()
                .subject
                .clone()
        };
        let check = |db: &std::path::Path, supported: bool| {
            crate::validate_artifact(db).unwrap();
            let reader = crate::test_support::open_reader(db).unwrap();
            let page = reader
                .read_outcome_paths(Some(&owner), None, 0, 10)
                .unwrap();
            assert!(page.entries.iter().any(|e| e.subject.contains("trained")));
            assert_eq!(page.entries.iter().any(|e| e.subject == target), supported);
            assert!(!page.diagnostics.is_empty());
            let reverse = reader
                .read_outcome_paths(None, Some(&target), 0, 1)
                .unwrap();
            assert_eq!(reverse.entries.iter().any(|e| e.record == owner), supported);
            let nocticula = "boons-and-curses:6Cpm04jBSzSwe2oC".parse().unwrap();
            let page = reader
                .read_outcome_paths(Some(&nocticula), None, 0, 1)
                .unwrap();
            assert!(page.entries.is_empty());
            assert!(!page.diagnostics.is_empty());
        };
        check(&path, true);
        for (input, supported) in [
            (pinned_input(&files, true), false),
            (pinned_input(&files[..2], false), false),
            (original, true),
        ] {
            crate::test_support::publish_input(&path, &input).unwrap();
            check(&path, supported);
            let (_fresh, rebuilt) = build(&input);
            check(&rebuilt, supported);
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn linked_lore_refresh_includes_written_only_and_matching_automation() {
        let files = [
            (
                "feats-srd",
                "feats/archetype/wild-hunter/level-8/wild-hunter-dedication",
            ),
            ("feats-srd", "feats/ancestry/catfolk/level-1/catfolk-lore"),
            ("feats-srd", "feats/skill/level-1/additional-lore"),
        ];
        let original = pinned_input(&files, false);
        let (_dir, path) = build(&original);
        let targets = ["feats-srd:3urmaBBJ1obyU90b", "feats-srd:eqBWab1J5Be24YAl"].map(|id| {
            let key: RecordKey = id.parse().unwrap();
            let reader = crate::test_support::open_reader(&path).unwrap();
            let page = reader.read_outcome_paths(Some(&key), None, 0, 50).unwrap();
            let subject = page
                .entries
                .iter()
                .find(|e| e.subject.contains("expert") && e.subject.contains("Lore"))
                .unwrap()
                .subject
                .clone();
            (key, subject)
        });
        for (input, supported) in [
            (pinned_input(&files, true), false),
            (pinned_input(&files[..2], false), false),
            (original, true),
        ] {
            crate::test_support::publish_input(&path, &input).unwrap();
            crate::validate_artifact(&path).unwrap();
            let reader = crate::test_support::open_reader(&path).unwrap();
            for (key, subject) in &targets {
                let forward = reader.read_outcome_paths(Some(key), None, 0, 50).unwrap();
                let reverse = reader
                    .read_outcome_paths(None, Some(subject), 0, 10)
                    .unwrap();
                assert_eq!(
                    forward.entries.iter().any(|e| e.subject == *subject),
                    supported,
                    "{key}"
                );
                assert_eq!(
                    reverse.entries.iter().any(|e| e.record == *key),
                    supported,
                    "{key}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_selectable_membership_and_offer_levels_are_bidirectional() {
        use crate::ProgressionPathRoute::Access;
        use SourceRelationshipDirection::{Incoming, Outgoing};
        let input = pinned_input(
            &[
                ("feats-srd", "feats/general/level-3/ancestral-paragon"),
                ("feats-srd", "feats/general/level-1/adopted-ancestry"),
                ("ancestries", "ancestries/elf"),
                ("heritages", "heritages/elf/ancient-elf"),
                ("heritages", "heritages/versatile-heritages/hungerseed"),
                (
                    "feats-srd",
                    "feats/ancestry/versatile-heritages/hungerseed/hungry-eyes",
                ),
                (
                    "feats-srd",
                    "feats/ancestry/shared-ancestry-feats/level-1/caustic-nectar",
                ),
                ("feats-srd", "feats/ancestry/elf/level-17/demon-slayer"),
            ],
            false,
        );
        let (_dir, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        let id = |key: &str| format!("feats-srd:{key}").parse::<RecordKey>().unwrap();
        let paragon = id("m7KjpkAAh9PptJsY");
        for (target, valid) in [
            (id("iW62jmvNlR5Y9cv3"), true),
            (id("3wYqZuyaIredjSZ6"), false),
        ] {
            for (start, dir, end) in [(&paragon, Outgoing, &target), (&target, Incoming, &paragon)]
            {
                let page = reader
                    .read_progression_paths(start, dir, (0, 20), false, None, None)
                    .unwrap();
                assert_eq!(page.entries.iter().any(|e| &e.record_key == end), valid);
            }
        }
        let adoption = id("ihN8gkHSdPG9Trte");
        let slayer = id("OLa87RacjBfMIVEQ");
        for (start, dir, end) in [
            (&adoption, Outgoing, &slayer),
            (&slayer, Incoming, &adoption),
        ] {
            let page = reader
                .read_progression_paths(start, dir, (0, 20), false, None, None)
                .unwrap();
            let found = page.entries.iter().find(|e| &e.record_key == end).unwrap();
            assert!(
                found.routes.iter().any(|r| matches!(
                    r,
                    Access {
                        mechanism: Some(mechanism),
                        target_level: Some(17),
                        ..
                    } if matches!(mechanism.as_ref(), atlas_record::progression::access::AccessMechanism::Selectable { offered: false, .. })
                )),
                "{:?}",
                found.routes
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_ambition_uses_source_slugs_before_paging_and_search() {
        use SourceRelationshipDirection::{Incoming, Outgoing};
        use atlas_domain::{ResultSort, SortDirection, SortField};
        let mut input = pinned_input(
            &[
                ("feats-srd", "feats/ancestry/human/level-1/natural-ambition"),
                ("classes", "classes/bard"),
            ],
            false,
        );
        let provider: RecordKey = "feats-srd:PodajLVxqYSAqVox".parse().unwrap();
        let hash = input.context.preparation_sha256().unwrap();
        let mut expected = Vec::new();
        let mut membership = Vec::new();
        for (id, name, slug, allowed) in [
            (
                "AmbitionSample01",
                "Another Title",
                Some("bardic-lore"),
                false,
            ),
            (
                "AmbitionSample02",
                "Bardic Lore",
                Some("new-class-feat"),
                true,
            ),
            ("AmbitionSample03", "Leshy Familiar", None, false),
            ("AmbitionSample04", "Versatile Defense", None, true),
        ] {
            let mut feat = json!({
                "_id":id, "type":"feat", "name":name,
                "system":{"level":{"value":1}, "category":"class", "traits":{"value":["bard"]}}
            });
            if let Some(slug) = slug {
                feat["system"]["slug"] = json!(slug);
            }
            let mut prepared = record("feats-srd", "Item", feat);
            prepared.preparation_context_hash.clone_from(&hash);
            if allowed {
                expected.push(prepared.record.key().clone());
            }
            membership.push((prepared.record.key().clone(), allowed));
            input.records.push(prepared);
        }
        resolve_fixture_references(&mut input);
        let (_dir, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        // Exercise each focused read before materializing the complete pool.
        for (key, allowed) in membership {
            let reverse = reader
                .read_progression_paths(&key, Incoming, (0, 10), false, None, None)
                .unwrap();
            assert_eq!(
                reverse.entries.iter().any(|row| row.record_key == provider),
                allowed
            );
        }
        let outgoing = reader
            .read_progression_paths(&provider, Outgoing, (0, 10), false, None, None)
            .unwrap();
        assert_eq!(
            outgoing
                .entries
                .into_iter()
                .map(|row| row.record_key)
                .collect::<Vec<_>>(),
            expected
        );
        for (offset, key) in expected.iter().enumerate() {
            let page = reader
                .selection_pool_page(&provider, offset, 1, false, None)
                .unwrap();
            assert_eq!(&page.entries[0][0].fact.target, key);
            assert_eq!(page.has_more, offset == 0);
        }
        let filter = crate::query::parse_where(&format!(
            "progression_from('{provider}', ['offers'], 'direct')"
        ))
        .unwrap();
        let results = reader
            .eligible_keys(
                &filter,
                None,
                ResultSort::attribute(SortField::Name, SortDirection::Asc),
                0,
                10,
            )
            .unwrap();
        assert_eq!(results.keys, expected);
        assert!(reader.record_has_progression(&provider).unwrap());
    }

    #[test]
    fn mixed_providers_keep_all_witnesses_before_the_open_only_page() {
        let (mut input, hash) = progression_fixture(BTreeMap::new());
        for (id, name) in [
            ("trainingowner001", "A broad source"),
            ("trainingowner002", "Z mixed source"),
        ] {
            let mut rules = vec![
                json!({"key":"ChoiceSet","flag":"skill","choices":{"config":"skills","predicate":["skill:{choice|value}:rank:0"]}}),
                json!({"key":"ActiveEffectLike","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","mode":"upgrade","value":1}),
            ];
            if id == "trainingowner002" {
                rules.push(json!({"key":"ActiveEffectLike","path":"system.skills.deception.rank","mode":"upgrade","value":1}));
            }
            let mut prepared = record(
                "feats-srd",
                "Item",
                json!({"_id":id,"name":name,"type":"feat","system":{"category":"skill","level":{"value":1},"rules":rules,"traits":{"value":[]},"prerequisites":{"value":[]}}}),
            );
            prepared.preparation_context_hash.clone_from(&hash);
            input.records.push(prepared);
        }
        resolve_fixture_references(&mut input);
        let (_dir, path) = build(&input);
        let owner = RecordKey::parse("feats-srd:trainingowner002").unwrap();
        let target = atlas_record::progression::skill_rank_subject_key(
            atlas_domain::ProficiencySubject::Skill {
                name: "Deception".into(),
            },
            atlas_domain::ProficiencyRank::Trained,
        )
        .unwrap();
        {
            let reader = crate::test_support::open_reader(&path).unwrap();
            let first = reader
                .read_outcome_paths(None, Some(&target), 0, 1)
                .unwrap();
            assert!(first.has_more);
            assert_eq!(first.entries.len(), 2);
            assert!(
                first
                    .entries
                    .iter()
                    .all(|e| e.record == owner && !e.broad_only)
            );
            let second = reader
                .read_outcome_paths(None, Some(&target), 1, 1)
                .unwrap();
            assert!(!second.has_more);
            assert_eq!(second.entries.len(), 1);
            assert!(second.entries[0].broad_only);
            let forward = reader.read_outcome_paths(Some(&owner), None, 0, 1).unwrap();
            assert!(forward.has_more && forward.entries.is_empty());
            assert_eq!(forward.grants.len(), 1);
        }
        // A request for page two still verifies page one's witness and
        // rejects extra occurrences outside the projected grant spans.
        let db = Connection::open(&path).unwrap();
        let id: i64 = db
            .query_row(
                "SELECT record_id FROM records WHERE key=?1",
                [owner.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        db.execute_batch(
            "CREATE TEMP TABLE original AS SELECT * FROM progression_outcomes WHERE ordinal=0",
        )
        .unwrap();
        for mutation in [
            "UPDATE progression_outcomes SET target_subject='stale' WHERE ordinal=0 AND owner_record_id=?1",
            "INSERT INTO progression_outcomes(owner_record_id,ordinal,field_path,producer,option_index,target_subject,operation,subject,rank,selection,duration,level,grant_part,step_index,effect_index,member_index,timing,earliest_level)
            SELECT owner_record_id,999,field_path,producer,option_index,target_subject,operation,subject,rank,selection,duration,level,grant_part,step_index,999,member_index,timing,earliest_level FROM original WHERE owner_record_id=?1",
            "DELETE FROM progression_outcomes WHERE ordinal=0 AND owner_record_id=?1",
        ] {
            assert_eq!(db.execute(mutation,[id]).unwrap(),1);
            {
                let reader = crate::test_support::open_reader(&path).unwrap();
                assert!(reader.read_outcome_paths(Some(&owner), None, 1, 1).is_ok());
                assert!(crate::validation::validate_reference(&db).is_err());
            }
            db.execute("DELETE FROM progression_outcomes WHERE ordinal IN(0,999) AND owner_record_id=?1",[id]).unwrap();
            db.execute("INSERT INTO progression_outcomes SELECT * FROM original WHERE owner_record_id=?1",[id]).unwrap();
        }
    }

    #[test]
    fn refresh_withdraws_an_outcome_only_owner_atomically() {
        let providers = |withdraw: bool| {
            let (mut input, hash) = progression_fixture(BTreeMap::new());
            for (id, name) in [
                ("trainingowner001", "First Training"),
                ("trainingowner002", "Second Training"),
            ] {
                let mut rules = vec![
                    json!({"key":"ActiveEffectLike","path":"system.skills.deception.rank","mode":"upgrade","value":1}),
                ];
                if withdraw && id == "trainingowner001" {
                    rules.clear();
                }
                let mut prepared = record(
                    "feats-srd",
                    "Item",
                    json!({
                        "_id": id, "name": name, "type":"feat", "system":{
                            "category":"skill","level":{"value":1},"rules": rules,
                            "prerequisites":{"value":[]},"traits":{"value":[]}
                        }
                    }),
                );
                prepared.preparation_context_hash.clone_from(&hash);
                input.records.push(prepared);
            }
            resolve_fixture_references(&mut input);
            input
        };
        let (_dir, path) = build(&providers(false));
        let db = Connection::open(&path).unwrap();
        let owners = || {
            db.prepare("SELECT r.key FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
            JOIN record_progression p ON p.record_id=r.record_id AND p.part=0
            JOIN record_progression g ON g.record_id=r.record_id AND g.part=o.grant_part AND g.has_proficiency=1
            WHERE p.requirements_json IS NULL AND p.ancestry_access_json IS NULL AND o.subject='deception' ORDER BY r.key")
            .unwrap().query_map([],|row|row.get::<_,String>(0)).unwrap().collect::<Result<Vec<_>,_>>().unwrap()
        };
        let before = owners();
        assert_eq!(
            before,
            ["feats-srd:trainingowner001", "feats-srd:trainingowner002"]
        );
        let update = providers(true);
        db.execute_batch(
            "CREATE TRIGGER interrupt_refresh AFTER DELETE ON progression_outcomes
            BEGIN SELECT RAISE(ABORT,'interrupted refresh'); END;",
        )
        .unwrap();
        let error = crate::test_support::publish_input(&path, &update).unwrap_err();
        assert!(error.to_string().contains("interrupted refresh"), "{error}");
        assert_eq!(owners(), before);
        db.execute_batch(
            "DROP TRIGGER interrupt_refresh;
             CREATE TRIGGER late_loss AFTER UPDATE ON reference_component_digests
             BEGIN DELETE FROM progression_outcomes WHERE subject='deception'; END;",
        )
        .unwrap();
        let error = crate::test_support::publish_input(&path, &update).unwrap_err();
        assert!(error.to_string().contains("progression totals"), "{error}");
        assert_eq!(owners(), before);
        db.execute_batch("DROP TRIGGER late_loss").unwrap();
        crate::test_support::publish_input(&path, &update).unwrap();
        assert_eq!(owners(), ["feats-srd:trainingowner002"]);
    }

    #[test]
    fn progression_from_keeps_receipt_roles_distinct_for_saved_and_recursive_search() {
        use atlas_domain::{
            ProgressionLinkType, QueryExpression, QueryPredicate, ResultSort, SortDirection,
            SortField,
        };
        let (mut input, hash) = progression_fixture(BTreeMap::new());
        let uuid = |n| format!("Compendium.pf2e.feats-srd.Item.TestReceipt{n:05}");
        let key = |n| RecordKey::parse(&format!("feats-srd:TestReceipt{n:05}")).unwrap();
        let first = uuid(3);
        let second = uuid(4);
        let root = json!([
            {"key":"GrantItem","uuid":uuid(1)},
            {"key":"GrantItem","uuid":uuid(2),"reevaluateOnUpdate":true,
                "predicate":[{"gte":["skill:athletics:rank",3]}]},
            {"key":"ChoiceSet","flag":"feat","choices":[{"value":first},{"value":second}]},
            {"key":"GrantItem","uuid":"{item|flags.system.rulesSelections.feat}"},
            {"key":"GrantItem","uuid":uuid(5),"ignored":true},
            {"key":"GrantItem","uuid":uuid(6),"inMemoryOnly":true},
            {"key":"GrantItem","uuid":uuid(7),"predicate":["opaque:unknown"]},
            {"key":"GrantItem","uuid":uuid(8),"requiresEquipped":true},
            {"key":"GrantItem","uuid":uuid(99)}
        ]);
        for n in 0..=9 {
            let rules = match n {
                0 => root.clone(),
                2 => json!([{"key":"GrantItem","uuid":uuid(0)},{"key":"GrantItem","uuid":uuid(9)},
                          {"key":"GrantItem","uuid":uuid(1)}]),
                _ => json!([]),
            };
            let description = if n == 0 {
                format!("<p>You gain your choice of @UUID[{first}] or @UUID[{second}].</p>")
            } else {
                String::new()
            };
            let mut source = record(
                "feats-srd",
                "Item",
                json!({
                    "_id":key(n).id().as_str(),"type":"feat","name":format!("Training {n}"),"system":{
                        "category":"skill","level":{"value":2},"rules":rules,
                        "description":{"value":description}
                    }
                }),
            );
            source.preparation_context_hash.clone_from(&hash);
            input.records.push(source);
        }
        resolve_fixture_references(&mut input);
        let (_dir, path) = build(&input);
        // Add edge types whose authentic fixtures need a class archetype
        // journal or an entry tree. Test traversal independently of ingest.
        let db = Connection::open(&path).unwrap();
        db.execute(
            "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,occurrence_path,ordinal)
             SELECT 'prerequisite',t.record_id,s.record_id,t.record_id,'/system/prerequisites','/requirements/0',0
             FROM records s, records t WHERE s.key=? AND t.key=?",
            params![key(1).to_string(), key(7).to_string()],
        ).unwrap();
        db.execute(
            "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,mechanism_json,ordinal)
             SELECT 'feat_access',s.record_id,s.record_id,t.record_id,'/system/description/value',
             json_object('kind','class_archetype_dedication'),0
             FROM records s, records t WHERE s.key=? AND t.key=?",
            params![key(7).to_string(), key(8).to_string()],
        ).unwrap();
        drop(db);
        use ProgressionLinkType::{
            ConditionalGrants, Grants, Offers, Prerequisites, RequiredDedications,
        };
        let edges = [
            (0, 1, Grants),
            (0, 2, ConditionalGrants),
            (0, 3, Offers),
            (0, 4, Offers),
            (2, 0, Grants),
            (2, 9, Grants),
            (2, 1, Grants),
            (1, 7, Prerequisites),
            (7, 8, RequiredDedications),
        ];
        let reader = crate::test_support::open_reader(&path).unwrap();
        let keys = |query: &crate::ValidatedQuery, scope: Option<&[RecordKey]>| {
            reader
                .eligible_keys(
                    query,
                    scope,
                    ResultSort::attribute(SortField::Name, SortDirection::Asc),
                    0,
                    50,
                )
                .unwrap()
                .keys
        };
        let query = |types: &str, mode| {
            crate::query::parse_where(&format!("progression_from('{}',{types},'{mode}')", key(0)))
                .unwrap()
        };
        reader.reset_read_metrics();
        // The two-hop path to 9 needs both roles. The return edge to 0
        // never selects the anchor, and 1 is direct even when reachable via 2.
        for mask in 1..1 << ProgressionLinkType::ALL.len() {
            let selected = ProgressionLinkType::ALL
                .iter()
                .enumerate()
                .filter_map(|(index, &role)| (mask & (1 << index) != 0).then_some(role))
                .collect::<Vec<_>>();
            let types = serde_json::to_string(&selected).unwrap();
            let mut adjacency = BTreeMap::<_, BTreeSet<_>>::new();
            for &(from, to, role) in &edges {
                if selected.contains(&role) {
                    adjacency.entry(from).or_default().insert(to);
                }
            }
            let picker = crate::query::validate_query(&QueryPredicate::new(
                QueryExpression::ProgressionFromAnchor {
                    link_types: selected.iter().copied().collect(),
                },
            ))
            .unwrap();
            let scope = (0..=9).map(key).collect::<Vec<_>>();
            assert_eq!(
                keys(&picker, Some(&scope)),
                adjacency.keys().copied().map(key).collect::<Vec<_>>(),
                "{types}"
            );
            let direct = adjacency.get(&0).cloned().unwrap_or_default();
            let mut seen = BTreeSet::from([0]);
            let mut pending = vec![0];
            while let Some(source) = pending.pop() {
                for &next in adjacency.get(&source).into_iter().flatten() {
                    if seen.insert(next) {
                        pending.push(next);
                    }
                }
            }
            seen.remove(&0);
            for mode in ["direct", "indirect", "any_depth"] {
                let query = query(&types, mode);
                let mut expected = seen
                    .iter()
                    .copied()
                    .filter(|n| match mode {
                        "direct" => direct.contains(n),
                        "indirect" => !direct.contains(n),
                        _ => true,
                    })
                    .map(key)
                    .collect::<Vec<_>>();
                assert_eq!(keys(&query, None), expected, "{types} {mode}");
                let subset = [key(2), key(4), key(8)];
                expected.retain(|k| subset.contains(k));
                assert_eq!(keys(&query, Some(&subset)), expected, "{types} {mode}");
                assert!(keys(&query, Some(&[])).is_empty());
            }
        }
        let picker = crate::query::validate_query(&QueryPredicate::new(
            QueryExpression::ProgressionFromAnchor {
                link_types: [ProgressionLinkType::ConditionalGrants].into(),
            },
        ))
        .unwrap();
        assert!(keys(&picker, None).contains(&key(0)));
        assert!(!keys(&picker, None).contains(&key(2)));
        let conditional = query("['conditional_grants']", "direct");
        assert!(crate::query::compiler::compile_predicate(&conditional, None).is_err());
        let subset = atlas_storage::RecordMembership::bind(
            reader.native().unwrap(),
            "SELECT ?1 UNION ALL SELECT ?2",
            params![key(1).to_string(), key(2).to_string()],
        )
        .unwrap();
        for literal in [None, Some("Training")] {
            assert_eq!(
                reader
                    .matching_member_keys(&conditional, &subset, literal)
                    .unwrap(),
                [key(2)]
            );
        }
        assert!(
            reader
                .matching_member_keys(&conditional, &subset, Some("Missing"))
                .unwrap()
                .is_empty()
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        for n in [0, 1, 2, 3, 4, 9] {
            assert!(reader.record_has_progression(&key(n)).unwrap());
        }
        let display = reader
            .read_progression_paths(
                &key(0),
                SourceRelationshipDirection::Outgoing,
                (0, 10),
                false,
                None,
                None,
            )
            .unwrap();
        // Declared awards are rendered by their dedicated reader. The generic
        // Graph path cannot repeat them just because they became searchable.
        assert!(display.entries.is_empty());
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }

    #[test]
    fn progression_from_combines_a_named_requirement_with_a_checked_grant() {
        use crate::{ProgressionAccessKind, ProgressionPathRoute};
        let (mut input, preparation_hash) = progression_fixture(BTreeMap::new());
        for (id, name, level, prerequisites, rules, traits) in [
            (
                "jM72TjJ965jocBV8",
                "Shield Block",
                1,
                json!([]),
                json!([]),
                json!([]),
            ),
            (
                "featdedication01",
                "Shield Path Dedication",
                2,
                json!([{"value": "Shield Block"}]),
                json!([
                    {"key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.grantedfeat00001"},
                    {"key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.conditional00001",
                     "predicate": ["shield-raised"]},
                    {"key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.grantedfeat00001"}
                ]),
                json!(["archetype", "dedication"]),
            ),
            (
                "grantedfeat00001",
                "Granted Option",
                4,
                json!([]),
                json!([]),
                json!([]),
            ),
            (
                "ordinaryfeat0001",
                "Ordinary Feat",
                2,
                json!([]),
                json!([
                    {"key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.grantedfeat00001"}
                ]),
                json!([]),
            ),
            (
                "conditional00001",
                "Conditional Option",
                4,
                json!([]),
                json!([]),
                json!([]),
            ),
        ] {
            let mut prepared = record(
                "feats-srd",
                "Item",
                json!({
                    "_id": id, "name": name, "type": "feat", "system": {
                        "category": "skill", "level": {"value": level},
                        "prerequisites": {"value": prerequisites},
                        "rules": rules, "traits": {"value": traits}
                    }
                }),
            );
            prepared
                .preparation_context_hash
                .clone_from(&preparation_hash);
            input.records.push(prepared);
        }
        resolve_fixture_references(&mut input);
        let (_dir, path) = build(&input);
        let reader = crate::test_support::open_reader(&path).unwrap();
        let anchor = "feats-srd:featdedication01".parse().unwrap();
        let target: RecordKey = "feats-srd:grantedfeat00001".parse().unwrap();
        let root = &"feats-srd:jM72TjJ965jocBV8".parse().unwrap();
        let search = |key, types, depth| {
            let source = format!("progression_from('{key}', {types}, '{depth}') && level <= 4");
            let predicate = crate::query::parse_where(&source).unwrap();
            reader
                .eligible_keys(
                    &predicate,
                    None,
                    atlas_domain::ResultSort::attribute(
                        atlas_domain::SortField::Name,
                        atlas_domain::SortDirection::Asc,
                    ),
                    0,
                    10,
                )
                .unwrap()
                .keys
        };
        for types in ["['offers']", "['required_dedications']"] {
            assert!(search(&anchor, types, "direct").is_empty());
        }
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        assert!(
            reader
                .checked_progression_grants(root, SourceRelationshipDirection::Outgoing)
                .unwrap()
                .is_empty()
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        let facts = reader
            .checked_progression_grants(&anchor, SourceRelationshipDirection::Outgoing)
            .unwrap();
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        assert_eq!(
            facts
                .iter()
                .map(|grant| grant.award.receipt.field.as_str())
                .collect::<Vec<_>>(),
            ["/system/rules/0/uuid", "/system/rules/2/uuid"],
        );
        assert!(facts.iter().all(|grant| {
            grant.award.receipt.target == target
                && grant.access_kind() == Some(ProgressionAccessKind::FixedGrant)
                && grant.award.timing.earliest_level == Some(2)
                && grant.owner == anchor
        }));
        assert_eq!(
            facts,
            reader
                .checked_progression_grants(&anchor, SourceRelationshipDirection::Outgoing)
                .unwrap()
        );
        assert!(
            reader
                .checked_progression_grants(root, SourceRelationshipDirection::Outgoing)
                .unwrap()
                .is_empty()
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        assert_eq!(
            search(&anchor, "['grants']", "direct").as_slice(),
            std::slice::from_ref(&target)
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);

        let graph = reader
            .read_progression_paths(
                &anchor,
                SourceRelationshipDirection::Outgoing,
                (0, 10),
                false,
                None,
                None,
            )
            .unwrap();
        assert_eq!(graph.entries.len(), 1);
        assert_eq!(graph.entries[0].record_key, target);
        let [
            ProgressionPathRoute::Access {
                id: first,
                kind: ProgressionAccessKind::FixedGrant,
                receipt: Some(first_receipt),
                ..
            },
            ProgressionPathRoute::Access {
                id: second,
                kind: ProgressionAccessKind::FixedGrant,
                receipt: Some(second_receipt),
                ..
            },
        ] = graph.entries[0].routes.as_slice()
        else {
            panic!("expected both authored fixed-grant witnesses");
        };
        assert_ne!(first, second);
        assert_eq!(first_receipt.timing.earliest_level, Some(2));
        assert_eq!(second_receipt.timing.earliest_level, Some(2));
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        assert_eq!(
            reader
                .checked_progression_grants(&target, SourceRelationshipDirection::Incoming)
                .unwrap(),
            facts
        );

        for types in ["['grants']", "['prerequisites']"] {
            assert!(search(root, types, "indirect").is_empty());
        }
        assert_eq!(
            search(root, "['grants', 'prerequisites']", "indirect"),
            [target]
        );
    }

    #[test]
    fn checked_grants_reject_unsupported_endpoints_before_decoding() {
        for unsupported in [Some("feats-srd"), Some("classfeatures"), None] {
            let pack_systems = unsupported
                .map(|pack| (pack.into(), Some("sf2e".into())))
                .into_iter()
                .collect();
            let (mut input, preparation_hash) = progression_fixture(pack_systems);
            let (pack, document_kind) = if unsupported.is_none() {
                ("macros", "Macro")
            } else {
                ("classfeatures", "Item")
            };
            let uuid = format!("Compendium.pf2e.{pack}.{document_kind}.grantedfeat00001");
            let mut provider = record(
                "feats-srd",
                "Item",
                json!({
                    "_id": "featdedication01", "name": "Test Dedication", "type": "feat",
                    "system": {
                        "category": "skill", "level": {"value": 2},
                        "traits": {"value": ["archetype", "dedication"]},
                        "rules": [{
                            "key": "GrantItem",
                            "uuid": uuid
                        }]
                    }
                }),
            );
            let target_source = if document_kind == "Macro" {
                json!({
                    "_id": "grantedfeat00001", "name": "Macro",
                    "type": "script", "command": ""
                })
            } else {
                json!({
                    "_id": "grantedfeat00001", "name": "Granted Option", "type": "feat",
                    "system": {"category": "skill", "level": {"value": 4}}
                })
            };
            let mut target = record(pack, document_kind, target_source);
            provider
                .preparation_context_hash
                .clone_from(&preparation_hash);
            target
                .preparation_context_hash
                .clone_from(&preparation_hash);
            let provider_key = provider.record.key().clone();
            let target_key = target.record.key().clone();
            input.records.extend([provider, target]);
            resolve_fixture_references(&mut input);
            let provider = input
                .records
                .iter()
                .find(|source| source.record.key() == &provider_key)
                .unwrap();
            assert!(provider.relationships.iter().any(|grant| {
                grant.kind == atlas_record::source_record::SourceRelationshipKind::DeclaredGrant
                    && matches!(&grant.resolution, ContentReferenceResolution::Resolved(
                        ContentReferenceTarget::Record { key }
                    ) if key == &target_key)
            }));
            let (_dir, path) = build(&input);
            let reader = crate::test_support::open_reader(&path).unwrap();
            for (key, direction) in [
                (&provider_key, SourceRelationshipDirection::Outgoing),
                (&target_key, SourceRelationshipDirection::Incoming),
            ] {
                assert!(
                    reader
                        .checked_progression_grants(key, direction)
                        .unwrap()
                        .is_empty(),
                    "{unsupported:?} {document_kind}: {direction:?}",
                );
            }
            assert_eq!(reader.read_metrics().source_body_decodes, 0);
            assert!(!reader.record_has_progression(&provider_key).unwrap());
            let filter = crate::query::parse_where("has_progression == true").unwrap();
            assert!(
                reader
                    .eligible_keys(
                        &filter,
                        Some(&[provider_key, target_key]),
                        atlas_domain::ResultSort::attribute(
                            atlas_domain::SortField::Name,
                            atlas_domain::SortDirection::Asc,
                        ),
                        0,
                        2,
                    )
                    .unwrap()
                    .keys
                    .is_empty()
            );
        }
    }

    #[test]
    fn progression_connection_types_use_the_same_canonical_set_in_json_and_cel() {
        let from_json = serde_json::from_value::<atlas_domain::QueryPredicate>(json!({
            "kind": "progression_from",
            "record_key": "feats-srd:jM72TjJ965jocBV8",
            "link_types": ["grants", "offers", "grants"],
            "mode": "direct"
        }))
        .unwrap();
        let from_cel = crate::query::parse_where(
            "progression_from('feats-srd:jM72TjJ965jocBV8', ['offers', 'grants'], 'direct')",
        )
        .unwrap();
        assert_eq!(from_json.expression, from_cel.predicate().expression);
        assert_eq!(
            serde_json::to_value(from_json).unwrap()["link_types"],
            json!(["offers", "grants"])
        );
    }

    #[test]
    fn progression_connection_types_require_a_nonempty_list_of_known_roles() {
        for types in ["[]", "'prerequisites'", "['any']", "[4]"] {
            let source =
                format!("progression_from('feats-srd:jM72TjJ965jocBV8', {types}, 'direct')");
            assert_eq!(
                crate::query::parse_where(&source).unwrap_err().code,
                "progression_from"
            );
        }
        let empty_anchor = serde_json::from_value(json!({
            "kind": "progression_from_anchor",
            "link_types": []
        }))
        .unwrap();
        assert_eq!(
            crate::query::validate_query(&empty_anchor)
                .unwrap_err()
                .code,
            "progression_from"
        );
    }

    #[test]
    fn progression_reuses_record_edges_without_entering_ordinary_graph() {
        let (mut input, preparation_hash) = progression_fixture(BTreeMap::new());
        for (pack, id, name, level, prerequisites) in [
            (
                "feats-srd",
                "jM72TjJ965jocBV8",
                "Shield Block",
                1,
                json!([]),
            ),
            (
                "classfeatures",
                "eZNCckLzbH3GyncH",
                "Shield Block",
                1,
                json!([]),
            ),
            (
                "items",
                "dependentxxxxxxx",
                "Field Defender",
                2,
                json!([
                    {"value": "Shield Block"},
                    {"value": "trained in Medicine"},
                ]),
            ),
        ] {
            let mut prepared = record(
                pack,
                "Item",
                json!({
                    "_id": id, "name": name, "type": "feat", "system": {
                        "category": "skill", "level": {"value": level},
                        "prerequisites": {"value": prerequisites}
                    }
                }),
            );
            prepared.preparation_context_hash = input.context.preparation_sha256().unwrap();
            input.records.push(prepared);
        }
        input.context.source_file_count = input.records.len();
        synchronize_fixture_terms(&mut input);
        let (_dir, path) = build(&input);
        crate::validate_artifact(&path).unwrap();
        let target = "feats-srd:jM72TjJ965jocBV8".parse().unwrap();
        let dependant: RecordKey = "items:dependentxxxxxxx".parse().unwrap();
        let reader = crate::test_support::open_reader(&path).unwrap();
        assert!(reader.record_has_progression(&target).unwrap());
        assert!(reader.progression_prerequisite_dependents(&target).unwrap());
        assert!(reader.record_has_progression(&dependant).unwrap());
        assert!(
            !reader
                .progression_prerequisite_dependents(&dependant)
                .unwrap()
        );
        assert!(
            !reader
                .record_has_progression(&"classfeatures:eZNCckLzbH3GyncH".parse().unwrap())
                .unwrap()
        );
        let unlinked: RecordKey = "classfeatures:eZNCckLzbH3GyncH".parse().unwrap();
        let scope = [target.clone(), dependant.clone(), unlinked.clone()];
        let matching = |value| {
            let query = crate::query::parse_where(&format!("has_progression == {value}")).unwrap();
            reader
                .eligible_keys(
                    &query,
                    Some(&scope),
                    atlas_domain::ResultSort::attribute(
                        atlas_domain::SortField::Name,
                        atlas_domain::SortDirection::Asc,
                    ),
                    0,
                    12,
                )
                .unwrap()
                .keys
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(matching(true), [target.clone(), dependant.clone()].into());
        assert_eq!(matching(false), [unlinked].into());
        let progression = reader.read_progression(&dependant).unwrap().unwrap();
        assert_eq!(progression.requirements.len(), 2);
        assert!(matches!(
            progression.requirements[0].expression,
            EntryCondition::Test(EntryTest::Record {
                evidence: PrerequisiteEvidence::ReviewedMapping,
                ..
            })
        ));
        let page = reader.read_prerequisite_dependents(&target, 0, 1).unwrap();
        assert!(!page.has_more);
        assert_eq!(page.entries[0].record_key, dependant);
        assert_eq!(
            page.entries[0].leaf_paths,
            vec![progression.record_targets()[0].leaf_path.clone()]
        );
        let excluded = reader
            .read_prerequisite_dependents_excluding(&target, 0, 1, std::slice::from_ref(&dependant))
            .unwrap();
        assert!(excluded.entries.is_empty());
        assert!(!excluded.has_more);
        let query = QueryRelationship {
            direction: QueryRelationshipDirection::Incoming,
            selection: QueryRecordSelection {
                record_key: target.clone(),
                owners: vec![],
                field: None,
                passage: None,
                source_fingerprint: None,
                spell_rank: None,
            },
            include_contents: true,
        };
        assert!(!reader.has_related_records(&query).unwrap());
        let ordinary = reader
            .read_relationships(&SourceRelationshipRequest {
                record: target,
                owners: None,
                direction: SourceRelationshipDirection::Incoming,
                fields: vec![],
                limit: 1,
            })
            .unwrap();
        assert!(ordinary.occurrences.is_empty());
        drop(reader);

        let c = Connection::open(&path).unwrap();
        let occurrence: i64 = c
            .query_row(
                "SELECT edge_id FROM progression_edges WHERE kind='prerequisite' AND source_record_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let last = input.records.len() - 1;
        let mut linked_source = record(
            "items",
            "Item",
            json!({
                "_id": "dependentxxxxxxx", "name": "Field Defender", "type": "feat",
                "system": {
                    "category": "skill", "level": {"value": 2},
                    "prerequisites": {"value": [
                        {"value": "Shield Block"}, {"value": "trained in Medicine"}
                    ]},
                    "description": {"value": "<p>@UUID[Compendium.pf2e.items.Item.bbbbbbbbbbbbbbbb]{Dragon Staff}</p>"}
                }
            }),
        );
        let mut resolver = atlas_record::source_record::SourceReferenceIndex::default();
        for source in &input.records {
            resolver.insert_source(source.record.key(), source.record.source());
        }
        linked_source.content = atlas_record::source_record::prepare_record_content(
            &linked_source.record,
            input.context.audience,
            None,
            Some(&resolver),
        );
        linked_source.preparation_context_hash = preparation_hash;
        input.records[last] = linked_source;
        synchronize_fixture_terms(&mut input);
        crate::test_support::publish_input(&path, &input).unwrap();
        let stored: (usize, i64) = c
            .query_row(
                "SELECT (SELECT count(*) FROM relationship_occurrences WHERE origin='content'),
                    (SELECT edge_id FROM progression_edges WHERE kind='prerequisite' AND source_record_id IS NOT NULL)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(stored, (1, occurrence));
        crate::validate_artifact(&path).unwrap();

        let corrupted = c.unchecked_transaction().unwrap();
        corrupted.execute_batch(
            "UPDATE record_progression
             SET requirements_json = json_set(requirements_json, '$[0].expression',
                 json('{\"kind\":\"test\",\"value\":{\"kind\":\"unresolved\",\"text\":\"Shield Block\"}}'))
             WHERE part=0 AND record_id IN (SELECT owner_record_id FROM progression_edges WHERE kind='prerequisite');
             DELETE FROM progression_edges WHERE kind='prerequisite';",
        ).unwrap();
        let error = crate::validation::validate_reference(&corrupted).unwrap_err();
        assert!(
            error.to_string().contains("progression expression or edge"),
            "{error}"
        );
        corrupted.rollback().unwrap();

        c.execute(
            "UPDATE progression_edges SET occurrence_path='/wrong' WHERE kind='prerequisite'",
            [],
        )
        .unwrap();
        let error = crate::validate_artifact(&path).unwrap_err();
        assert!(
            error.to_string().contains("progression expression or edge"),
            "{error}"
        );
    }
}
