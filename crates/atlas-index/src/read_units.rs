//! Native FTS/vector queries use one executable-owned eligibility relation.
use crate::{
    IndexError, SourceLexicalUnitKind, SourceUnitLocation, SqliteIndexReader,
    query::{RootScope, ValidatedQuery, compile_root_membership},
};
use atlas_domain::{LexicalFields, LexicalMatch, LexicalOptions, OwnedContentLocator};
use atlas_domain::{RecordKey, SearchContentScope, SourcePassageAddress};
use rusqlite::{OptionalExtension, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(crate) const NAME_LOOKUP_SQL: &str = "SELECT r.key,NULL,NULL FROM records r WHERE r.document_kind<>'Macro' AND r.name_state='value' AND r.name_lookup_key=?1 UNION ALL SELECT r.key,a.alias,a.evidence_json FROM verified_aliases a JOIN records r ON r.record_id=a.record_id WHERE r.document_kind<>'Macro' AND a.alias_lookup_key=?1 ORDER BY 1,2";

fn lexical_content_sql(scope: SearchContentScope) -> &'static str {
    match scope {
        SearchContentScope::All => "",
        SearchContentScope::Core => " AND lu.unit_id IN (SELECT unit_id FROM core_lexical_units)",
    }
}

pub(crate) fn semantic_content_sql(scope: SearchContentScope) -> &'static str {
    match scope {
        SearchContentScope::All => "",
        SearchContentScope::Core => {
            " AND su.location_id IN (SELECT location_id FROM core_semantic_locations)"
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLexicalHit {
    pub location: SourceUnitLocation,
    pub rank: f64,
    pub exact_label: bool,
    pub label: Option<String>,
    pub unit_kind: crate::SourceLexicalUnitKind,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLexicalRootHit {
    pub name_starts_with_query: bool,
    pub record: RecordKey,
    pub best_rank: f64,
    pub witnesses: Vec<SourceLexicalHit>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceVectorHit {
    pub location: SourceUnitLocation,
    pub distance: f64,
}

#[derive(Clone, Copy)]
pub struct SourceVectorCandidateRequest<'a> {
    pub profile: &'a atlas_domain::SearchProfileId,
    pub vector: &'a [f32],
    pub query: &'a ValidatedQuery,
    pub keys: Option<&'a [RecordKey]>,
    pub exclude: Option<&'a RecordKey>,
    pub content_scope: SearchContentScope,
    pub limit: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceKeyPage {
    pub keys: Vec<RecordKey>,
    pub total: usize,
}
#[derive(Debug, Clone)]
pub struct SourceIdentityMatch {
    pub key: RecordKey,
    pub alias: Option<String>,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExactJournalPages {
    pub pages: Vec<(OwnedContentLocator, String)>,
    pub additional_count: usize,
}
#[derive(Debug, Clone)]
pub struct JournalTitleMatch {
    pub journal: RecordKey,
    pub locator: OwnedContentLocator,
    pub title: String,
    pub unit_id: i64,
}

#[derive(Debug, Clone)]
pub struct SourceRemasterPair {
    pub legacy: RecordKey,
    pub remaster: RecordKey,
    pub provenance: Option<atlas_record::source_content::SourceContentLocator>,
}
#[derive(Debug, Clone)]
pub struct SourceIdentityVector {
    pub model: crate::SourceSearchProfileIdentity,
    pub vector: Vec<f32>,
}

pub(crate) fn eligible_sql(
    query: &ValidatedQuery,
    keys: Option<&[RecordKey]>,
    reader: Option<&SqliteIndexReader>,
) -> Result<(String, Vec<Value>), IndexError> {
    eligible_record_field_sql(query, keys, reader, "record_id")
}

pub(crate) fn eligible_record_keys_sql(
    query: &ValidatedQuery,
    keys: Option<&[RecordKey]>,
    reader: Option<&SqliteIndexReader>,
) -> Result<(String, Vec<Value>), IndexError> {
    eligible_record_field_sql(query, keys, reader, "key")
}

fn eligible_record_field_sql(
    query: &ValidatedQuery,
    keys: Option<&[RecordKey]>,
    reader: Option<&SqliteIndexReader>,
    field: &'static str,
) -> Result<(String, Vec<Value>), IndexError> {
    let (predicate, params) = eligible_record_predicate_sql(query, keys, reader, RootScope::Broad)?;
    Ok((
        format!("SELECT r.{field} FROM records r WHERE {predicate}"),
        params,
    ))
}

pub(crate) fn eligible_record_predicate_sql(
    query: &ValidatedQuery,
    keys: Option<&[RecordKey]>,
    reader: Option<&SqliteIndexReader>,
    scope: RootScope,
) -> Result<(String, Vec<Value>), IndexError> {
    let scope = if keys.is_some() {
        RootScope::Candidate
    } else {
        scope
    };
    let (expression, mut params) = compile_root_membership(query, reader, scope)?;
    let mut sql = format!("r.document_kind<>'Macro' AND ({expression})");
    if let Some(keys) = keys {
        if keys.is_empty() {
            sql.push_str(" AND 0");
        } else {
            let parameter = params.len() + 1;
            sql.push_str(&format!(
                " AND r.key IN (SELECT value FROM json_each(?{parameter}))"
            ));
            params.push(Value::Text(serde_json::to_string(
                &keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
            )?));
        }
    }
    Ok((sql, params))
}

pub(crate) fn parse_key(s: String) -> Result<RecordKey, IndexError> {
    RecordKey::parse(&s).map_err(|e| IndexError::Invalid(e.to_string()))
}
pub(crate) const SEMANTIC_LOCATION_COLUMNS: &str = "su.unit_id,r.key,coalesce(ss.owners_json,'[]'),ss.field_path,ss.address_kind,ss.prepared_html_sha256,ss.body_hash,ss.selection_version,ss.section_ordinal,ss.section_label,ss.byte_length,sl.chunk_start,sl.chunk_end,su.unit_kind,sl.chunk_ordinal AS location_chunk_ordinal,(sl.record_id=su.record_id AND ((sl.section_id IS NULL AND su.unit_kind='identity') OR (sl.section_id IS NOT NULL AND ss.section_id IS NOT NULL AND ss.record_id=su.record_id AND su.unit_kind='passage'))) AS location_owner_valid";
pub(crate) const LEXICAL_LOCATION_COLUMNS: &str = "lu.unit_id,r.key,coalesce(lu.owners_json,ss.owners_json),ss.field_path,ss.address_kind,ss.prepared_html_sha256,ss.body_hash,ss.selection_version,ss.section_ordinal,ss.section_label,ss.byte_length,CASE WHEN ss.section_id IS NOT NULL THEN 0 END,ss.byte_length,lu.unit_kind,CASE WHEN ss.section_id IS NOT NULL THEN 0 END AS location_chunk_ordinal,(lu.section_id IS NULL OR (ss.section_id IS NOT NULL AND ss.record_id=lu.record_id)) AS location_owner_valid";
pub(crate) const LOCATION_WIDTH: usize = 16;
pub(crate) fn location(row: &rusqlite::Row<'_>) -> rusqlite::Result<SourceUnitLocation> {
    location_at(row, 0)
}
pub(crate) fn location_at(
    row: &rusqlite::Row<'_>,
    offset: usize,
) -> rusqlite::Result<SourceUnitLocation> {
    let decode = |e: Box<dyn std::error::Error + Send + Sync>| {
        rusqlite::Error::FromSqlConversionFailure(offset, rusqlite::types::Type::Text, e)
    };
    let invalid = |message: &str| decode(Box::new(IndexError::Invalid(message.into())));
    if !row.get::<_, bool>(offset + 15)? {
        return Err(invalid("unit canonical section ownership is invalid"));
    }
    let key: String = row.get(offset + 1)?;
    let owners: String = row.get(offset + 2)?;
    let owners = serde_json::from_str::<Vec<OwnedContentLocator>>(&owners)
        .map_err(|e| decode(Box::new(e)))?;
    let field: Option<String> = row.get(offset + 3)?;
    let kind: String = row.get(offset + 13)?;
    let section_kind: Option<String> = row.get(offset + 4)?;
    let address = if let Some(section_kind) = section_kind {
        if !matches!(kind.as_str(), "passage" | "heading" | "definition_label") {
            return Err(invalid("non-section unit points to a canonical section"));
        }
        let range = crate::semantic_locations::range(row, offset + 11, offset + 12)?;
        let extent: usize = row.get(offset + 10)?;
        if row.get::<_, Option<usize>>(offset + 14)?.is_none()
            || field.is_none()
            || range.start > range.end
            || range.end > extent
            || range.start == range.end
        {
            return Err(invalid("unit range exceeds its canonical section"));
        }
        Some(
            crate::selected_sections::address(
                section_kind,
                row.get(offset + 5)?,
                row.get(offset + 6)?,
                row.get(offset + 7)?,
                row.get(offset + 8)?,
                row.get(offset + 9)?,
                range,
            )
            .map_err(|e| decode(Box::new(e)))?,
        )
    } else {
        match kind.as_str() {
            "identity"
                if row.get::<_, Option<usize>>(offset + 14)? == Some(0)
                    && owners.is_empty()
                    && field.is_none()
                    && row.get::<_, Option<usize>>(offset + 11)?.is_none()
                    && row.get::<_, Option<usize>>(offset + 12)?.is_none() =>
            {
                Some(SourcePassageAddress::Identity {})
            }
            "root_name" | "root_alias" | "owned_name" if field.is_none() => None,
            _ => return Err(invalid("unit canonical section is unavailable")),
        }
    };
    Ok(SourceUnitLocation {
        unit_id: row.get(offset)?,
        record: RecordKey::parse(&key).map_err(|e| decode(Box::new(e)))?,
        owners,
        field,
        address,
    })
}
impl SqliteIndexReader {
    /// Match whole page titles against checked owned-name units.
    /// A catalogue bounds which stable page IDs can participate in promotion.
    pub fn journal_title_matches(
        &self,
        journals: &[&RecordKey],
        catalog: Option<&[(&RecordKey, &str)]>,
        text: &str,
        scope: SearchContentScope,
    ) -> Result<Vec<JournalTitleMatch>, IndexError> {
        if journals.is_empty() {
            return Ok(vec![]);
        }
        let normalized = normalized_label_query(text);
        let keys =
            serde_json::to_string(journals).map_err(|e| IndexError::Invalid(e.to_string()))?;
        let catalog = catalog
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| IndexError::Invalid(e.to_string()))?;
        let sql = format!(
            "SELECT r.key, lu.owners_json, lu.definition_terms, lu.unit_id
             FROM records r JOIN lexical_units lu ON lu.record_id=r.record_id
             WHERE r.key IN (SELECT value FROM json_each(?1))
               AND r.document_kind='JournalEntry' AND lu.unit_kind='owned_name' {}
               AND (?2 IS NULL OR (
                   EXISTS (
                       SELECT 1 FROM json_each(?2) reviewed
                       WHERE r.key=json_extract(reviewed.value, '$[0]')
                         AND json_extract(lu.owners_json, '$[0].identity.Stable')
                           =json_extract(reviewed.value, '$[1]')
                   ) AND EXISTS (
                       SELECT 1 FROM prepared_content body
                       WHERE body.record_id=lu.record_id AND body.owners_json=lu.owners_json
                         AND body.field_path='/text/content' AND body.published=1
                         AND body.outcome='prepared'
                   )
               ))
             ORDER BY r.key,
                 json_extract(lu.owners_json, '$[0].identity.SnapshotLocal.index') ASC NULLS LAST,
                 lu.owners_json, lu.unit_id",
            lexical_content_sql(scope)
        );
        self.count_statement();
        let mut statement = self.native()?.prepare(&sql)?;
        let mut rows = statement.query(rusqlite::params![keys, catalog])?;
        let mut matches = Vec::new();
        while let Some(row) = rows.next()? {
            let title: String = row.get(2)?;
            if atlas_domain::normalize_record_name(&title) != normalized {
                continue;
            }
            let owners: Vec<OwnedContentLocator> = serde_json::from_str(&row.get::<_, String>(1)?)
                .map_err(|e| IndexError::Invalid(e.to_string()))?;
            let Ok([locator]) = <[_; 1]>::try_from(owners) else {
                continue;
            };
            if locator.collection != "/pages" {
                continue;
            }
            matches.push(JournalTitleMatch {
                journal: parse_key(row.get(0)?)?,
                locator,
                title,
                unit_id: row.get(3)?,
            });
        }
        Ok(matches)
    }
    /// Contextual links on visible journal roots. Exclude promoted destinations
    /// before computing both the link limit and overflow count.
    pub fn exact_journal_pages(
        &self,
        journals: &[&RecordKey],
        text: &str,
        scope: SearchContentScope,
        promoted_units: &[i64],
    ) -> Result<BTreeMap<RecordKey, ExactJournalPages>, IndexError> {
        let mut matches = BTreeMap::<RecordKey, ExactJournalPages>::new();
        let mut previous = None;
        for JournalTitleMatch {
            journal,
            locator,
            title,
            unit_id,
        } in self.journal_title_matches(journals, None, text, scope)?
        {
            if promoted_units.contains(&unit_id)
                || previous
                    .as_ref()
                    .is_some_and(|(key, page)| key == &journal && page == &locator)
            {
                continue;
            }
            previous = Some((journal.clone(), locator.clone()));
            let entry = matches.entry(journal).or_default();
            if entry.pages.len() < 3 {
                entry.pages.push((locator, title));
            } else {
                entry.additional_count += 1;
            }
        }
        Ok(matches)
    }
    /// Names for selected owner addresses, using the existing lexical projection.
    /// Search summaries and match captions do not decode source snapshots.
    pub fn owned_search_labels(
        &self,
        locations: &[SourceUnitLocation],
    ) -> Result<Vec<(RecordKey, Vec<OwnedContentLocator>, String)>, IndexError> {
        if locations.is_empty() {
            return Ok(vec![]);
        }
        if locations.len() > 256 {
            return Err(IndexError::Invalid(
                "label batch exceeds 256 addresses".into(),
            ));
        }
        let sql = format!(
            "WITH requested(key,owners) AS (VALUES {}) SELECT r.key,lu.owners_json,lu.definition_terms FROM requested q JOIN records r ON r.key=q.key JOIN lexical_units lu ON lu.record_id=r.record_id AND lu.owners_json=q.owners WHERE lu.unit_kind='owned_name' ORDER BY lu.unit_id",
            vec!["(?,?)"; locations.len()].join(",")
        );
        let mut params = Vec::with_capacity(locations.len() * 2);
        for location in locations {
            params.push(location.record.to_string());
            params.push(
                serde_json::to_string(&location.owners)
                    .map_err(|e| IndexError::Invalid(e.to_string()))?,
            );
        }
        self.count_statement();
        let mut statement = self.native()?.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(params), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (key, owners, label) = row?;
            Ok((
                parse_key(key)?,
                serde_json::from_str(&owners).map_err(|e| IndexError::Invalid(e.to_string()))?,
                label,
            ))
        })
        .collect()
    }

    pub fn has_eligible_record(&self, query: &ValidatedQuery) -> Result<bool, IndexError> {
        let (eligible, params) = eligible_sql(query, None, Some(self))?;
        self.count_statement();
        Ok(self.native()?.query_row(
            &format!("SELECT EXISTS({eligible})"),
            params_from_iter(params),
            |row| row.get(0),
        )?)
    }

    pub fn eligible_keys(
        &self,
        query: &ValidatedQuery,
        keys: Option<&[RecordKey]>,

        sort: atlas_domain::ResultSort,
        offset: usize,
        limit: usize,
    ) -> Result<SourceKeyPage, IndexError> {
        if limit > 1024 {
            return Err(IndexError::Invalid("browse page exceeds 1024 roots".into()));
        }
        sort.validate()
            .map_err(|message| IndexError::Invalid(message.into()))?;
        let order = if matches!(sort, atlas_domain::ResultSort::Random { .. }) {
            None
        } else {
            Some(crate::result_order::attribute_order(&sort)?)
        };
        let (eligible, mut params) = eligible_sql(query, keys, Some(self))?;
        let c = self.native()?;
        if let atlas_domain::ResultSort::Random { seed } = sort {
            self.count_statement();
            let mut statement = c.prepare(&format!(
                "SELECT key FROM records WHERE record_id IN ({eligible})"
            ))?;
            let mut keys = statement
                .query_map(params_from_iter(params.iter()), |r| r.get::<_, String>(0))?
                .map(|key| parse_key(key?))
                .collect::<Result<Vec<_>, _>>()?;
            let total = keys.len();
            crate::result_order::random_order(&mut keys, seed);
            return Ok(SourceKeyPage {
                keys: keys.into_iter().skip(offset).take(limit).collect(),
                total,
            });
        }
        let order = order.ok_or_else(|| IndexError::Invalid("missing attribute order".into()))?;
        params.push(Value::Integer(
            i64::try_from(limit).map_err(|e| IndexError::Invalid(e.to_string()))?,
        ));
        params.push(Value::Integer(
            i64::try_from(offset).map_err(|e| IndexError::Invalid(e.to_string()))?,
        ));
        // Reuse the same admitted roots for count and page. The left join
        // preserves the total when the requested page has no rows.
        let sql = format!(
            "WITH eligible AS MATERIALIZED ({eligible}),
             page(record_id) AS (
                 SELECT r.record_id FROM eligible e JOIN records r USING(record_id)
                 ORDER BY {order} LIMIT ? OFFSET ?
             ),
             totals AS (SELECT count(*) AS total FROM eligible)
             SELECT r.key,totals.total
             FROM totals LEFT JOIN page ON TRUE LEFT JOIN records r USING(record_id)
             ORDER BY {order}"
        );
        self.count_statement();
        let mut statement = c.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(params.iter()))?;
        let mut total = 0;
        let mut keys = Vec::new();
        while let Some(row) = rows.next()? {
            total = row.get::<_, usize>(1)?;
            if let Some(key) = row.get::<_, Option<String>>(0)? {
                keys.push(parse_key(key)?);
            }
        }
        Ok(SourceKeyPage { keys, total })
    }

    pub fn lexical_candidates(
        &self,
        text: &str,
        query: &ValidatedQuery,
        keys: Option<&[RecordKey]>,
        content_scope: SearchContentScope,
        limit: usize,
    ) -> Result<Vec<SourceLexicalHit>, IndexError> {
        if limit > 65536 {
            return Err(IndexError::Invalid(
                "lexical candidate window exceeds 65536 units".into(),
            ));
        }
        let expression = literal_fts_query(text)?;
        if expression.is_empty() {
            return Ok(Vec::new());
        }
        let (eligible, mut params) = eligible_sql(query, keys, Some(self))?;
        let mut all = Vec::new();
        all.append(&mut params);
        let term_param = all.len() + 1;
        all.push(Value::Text(expression));
        all.push(Value::Integer(limit as i64));
        let limit_param = all.len();
        let content_sql = lexical_content_sql(content_scope);
        let sql = format!(
            "WITH eligible AS ({eligible}) SELECT {LEXICAL_LOCATION_COLUMNS},bm25(lexical_fts,10.0,8.0,1.0,6.0) AS lexical_rank,CASE WHEN lu.unit_kind='root_alias' THEN lu.alias_terms ELSE lu.identity_terms END AS witness_identity_terms,lu.definition_terms AS witness_definition_terms,r.name_state AS witness_name_state FROM lexical_fts JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid JOIN records r ON r.record_id=lu.record_id LEFT JOIN selected_sections ss ON ss.section_id=lu.section_id AND ss.record_id=lu.record_id WHERE lexical_fts MATCH ?{term_param} AND lu.record_id IN (SELECT record_id FROM eligible){content_sql} ORDER BY lexical_rank,lu.unit_id LIMIT ?{limit_param}"
        );
        let c = self.native()?;
        self.count_statement();
        let mut statement = c.prepare(&sql)?;
        Ok(statement
            .query_map(params_from_iter(all.iter()), |r| lexical_hit(r, Some(text)))?
            .collect::<Result<Vec<_>, _>>()?)
    }
    pub fn vector_candidates(
        &self,
        request: SourceVectorCandidateRequest<'_>,
    ) -> Result<Vec<SourceVectorHit>, IndexError> {
        let SourceVectorCandidateRequest {
            profile,
            vector,
            query,
            keys,
            exclude,
            content_scope,
            limit,
        } = request;
        if limit == 0 || limit > 4096 {
            return Err(IndexError::Invalid(
                "sqlite-vec candidate window must be 1..=4096".into(),
            ));
        }
        let model = self.context().search_profile(profile)?;
        let table = crate::schema::native_vector_table(model)?;
        crate::validation::check_vector(vector, model.dimensions)?;
        self.require_vectors()?;
        let (mut eligible, mut params) = eligible_sql(query, keys, Some(self))?;
        if let Some(exclude) = exclude {
            eligible.push_str(&format!(" AND r.key<>?{}", params.len() + 1));
            params.push(Value::Text(exclude.to_string()));
        }
        let mut all = params;
        let profile_param = all.len() + 1;
        all.push(Value::Text(profile.to_string()));
        let vector_param = all.len() + 1;
        all.push(Value::Blob(vector_bytes(vector)));
        let limit_param = all.len() + 1;
        all.push(Value::Integer(limit as i64));
        let content_sql = semantic_content_sql(content_scope);
        let units = format!(
            "SELECT su.unit_id FROM semantic_units su WHERE su.profile_id=?{profile_param} AND su.record_id IN (SELECT record_id FROM eligible){content_sql}"
        );
        let sql = format!(
            "WITH eligible AS ({eligible}) {}",
            crate::similarity_candidates::selection_sql(&table, &units, vector_param, limit_param)
        );
        self.count_knn();
        let c = self.native()?;
        self.count_statement();
        let mut statement = c.prepare(&sql)?;
        Ok(statement
            .query_map(params_from_iter(all.iter()), |r| {
                Ok(SourceVectorHit {
                    location: location(r)?,
                    distance: r.get("distance")?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?)
    }
    pub fn seed_identity_vector(
        &self,
        profile: &atlas_domain::SearchProfileId,
        key: &RecordKey,
    ) -> Result<Option<SourceIdentityVector>, IndexError> {
        let model = self.context().search_profile(profile)?;
        let table = crate::schema::native_vector_table(model)?;
        self.require_vectors()?;
        let c = self.native()?;
        self.count_statement();
        let bytes:Option<Vec<u8>>=c.query_row(&format!("SELECT sv.embedding FROM {table} sv JOIN semantic_units su ON su.input_id=sv.input_id JOIN records r ON r.record_id=su.record_id WHERE r.key=? AND su.profile_id=? AND r.document_kind<>'Macro' AND su.unit_kind='identity'"),rusqlite::params![key.to_string(),profile.as_str()],|r|r.get(0)).optional()?;
        bytes
            .map(|b| {
                let vector = decode_vector(&b)?;
                crate::validation::check_vector(&vector, model.dimensions)?;
                Ok(SourceIdentityVector {
                    model: model.clone(),
                    vector,
                })
            })
            .transpose()
    }
    /// Authored labels only, for the bounded spelling vocabulary of this snapshot.
    pub fn search_spelling_names(&self, limit: u32) -> Result<Vec<String>, IndexError> {
        let c = self.native()?;
        self.count_statement();
        let mut statement = c.prepare(
            "SELECT name FROM records WHERE name_state='value' AND document_kind<>'Macro'
             UNION SELECT a.alias FROM verified_aliases a JOIN records r USING(record_id)
             WHERE r.document_kind<>'Macro' ORDER BY 1 LIMIT ?",
        )?;
        Ok(statement
            .query_map([limit], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }

    /// Check the ordinary literal lexical criteria without ranking or hydrating a page.
    pub fn has_literal_search_match(
        &self,
        text: &str,
        query: &ValidatedQuery,
        content_scope: SearchContentScope,
    ) -> Result<bool, IndexError> {
        let expression = literal_fts_query(text)?;
        if expression.is_empty() {
            return Ok(false);
        }
        let (eligible, mut params) = eligible_sql(query, None, Some(self))?;
        params.push(Value::Text(expression));
        let placeholder = params.len();
        let content = lexical_content_sql(content_scope);
        let c = self.native()?;
        self.count_statement();
        Ok(c.query_row(
            &format!(
                "WITH eligible AS ({eligible}) SELECT EXISTS(
                     SELECT 1 FROM lexical_fts
                     JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid
                     WHERE lexical_fts MATCH ?{placeholder}
                     AND lu.record_id IN (SELECT record_id FROM eligible){content}
                 )"
            ),
            params_from_iter(&params),
            |row| row.get(0),
        )?)
    }

    pub fn lookup_name_or_alias(&self, text: &str) -> Result<Vec<SourceIdentityMatch>, IndexError> {
        let key = atlas_domain::normalize_record_name(text);
        let c = self.native()?;
        self.count_statement();
        let mut statement = c.prepare(NAME_LOOKUP_SQL)?;
        let values = statement
            .query_map([&key], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        values
            .into_iter()
            .map(|(key, alias, evidence)| {
                Ok(SourceIdentityMatch {
                    key: parse_key(key)?,
                    alias,
                    evidence: evidence.map(|s| serde_json::from_str(&s)).transpose()?,
                })
            })
            .collect()
    }
    /// Read authored names and keys for a bounded Item pack lookup.
    /// An extra row lets the caller detect a result that exceeded its bound.
    pub fn item_names_in_pack(
        &self,
        pack: &str,
        limit: usize,
    ) -> Result<Option<Vec<(RecordKey, String)>>, IndexError> {
        if !(1..=256).contains(&limit) {
            return Err(IndexError::Limit(
                "item name lookup limit must be 1..=256".into(),
            ));
        }
        let c = self.native()?;
        self.count_statement();
        let mut statement = c.prepare(
            "SELECT key,name FROM records WHERE pack_id=? AND document_kind='Item' AND name_state='value' LIMIT ?",
        )?;
        let rows = statement
            .query_map(rusqlite::params![pack, (limit + 1) as i64], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if rows.len() > limit {
            return Ok(None);
        }
        rows.into_iter()
            .map(|(key, name)| Ok((parse_key(key)?, name)))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Bounded indexed candidates; the caller verifies the declared name convention and typed category/group.
    pub fn variant_candidates(
        &self,
        pack: &str,
        family: &str,
        base_prefix: &str,
        limit: usize,
    ) -> Result<Vec<RecordKey>, IndexError> {
        if limit == 0 || limit > 256 {
            return Err(IndexError::Invalid(
                "variant candidate limit must be 1..=256".into(),
            ));
        }
        let prefix = atlas_domain::normalize_record_name(base_prefix);
        let upper = format!("{prefix}\u{10ffff}");
        let c = self.native()?;
        self.count_statement();
        let mut statement=c.prepare("SELECT key FROM records WHERE pack_id=? AND source_type=? AND document_kind<>'Macro' AND name_lookup_key>=? AND name_lookup_key<? ORDER BY name_lookup_key,key LIMIT ?")?;
        statement
            .query_map(
                rusqlite::params![pack, family, prefix, upper, limit as i64],
                |r| r.get::<_, String>(0),
            )?
            .map(|r| parse_key(r?))
            .collect()
    }
}
pub(crate) fn vector_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|n| n.to_le_bytes()).collect()
}
pub(crate) fn decode_vector(bytes: &[u8]) -> Result<Vec<f32>, IndexError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(IndexError::Invalid("vector blob is not f32-aligned".into()));
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}
pub fn validate_lexical_text(text: &str) -> Result<(), crate::LexicalQueryError> {
    if text.len() > 16_384 {
        return Err(crate::LexicalQueryError::LexicalTextTooLong);
    }
    if !text
        .bytes()
        .filter(|b| *b == b'"')
        .count()
        .is_multiple_of(2)
    {
        return Err(crate::LexicalQueryError::UnclosedPhrase);
    }
    Ok(())
}

/// Interpret in-progress input as literal words. FTS5 tokenizes each quoted
/// string and applies the suffix outside the quotes to its final token.
fn prefix_fts_query(text: &str) -> Result<String, crate::LexicalQueryError> {
    if text.len() > 16_384 {
        return Err(crate::LexicalQueryError::LexicalTextTooLong);
    }
    let mut terms = text
        .split(|c: char| c.is_whitespace() || c == '\0')
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .map(quote_fts_term)
        .collect::<Vec<_>>();
    // Normalization preserves an unfinished decomposed/accented last word.
    let expanding = !text.ends_with(char::is_whitespace)
        && atlas_domain::normalize_record_name(text).ends_with(char::is_alphanumeric);
    if expanding && let Some(last) = terms.last_mut() {
        last.push('*');
    }
    Ok(terms.join(" AND "))
}

fn quote_fts_term(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

fn literal_fts_query(text: &str) -> Result<String, crate::LexicalQueryError> {
    validate_lexical_text(text)?;
    let mut terms = Vec::new();
    let mut buffer = String::new();
    let mut quoted = false;
    for c in text.chars() {
        if c == '"' {
            if !buffer.trim().is_empty() {
                terms.push(std::mem::take(&mut buffer));
            }
            quoted = !quoted;
        } else if c.is_whitespace() && !quoted {
            if !buffer.is_empty() {
                terms.push(std::mem::take(&mut buffer));
            }
        } else {
            buffer.push(c);
        }
    }
    if !buffer.trim().is_empty() {
        terms.push(buffer);
    }
    Ok(terms
        .into_iter()
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .map(|s| quote_fts_term(&s))
        .collect::<Vec<_>>()
        .join(" AND "))
}

fn lexical_label(
    row: &rusqlite::Row<'_>,
    kind: &str,
    text: &str,
) -> rusqlite::Result<(Option<String>, bool)> {
    let identity: String = row.get("witness_identity_terms")?;
    let definition: String = row.get("witness_definition_terms")?;
    let name_state: String = row.get("witness_name_state")?;
    let label = match kind {
        "root_name" | "root_alias" if name_state == "value" => Some(identity.as_str()),
        "owned_name" | "heading" | "definition_label" => Some(definition.as_str()),
        _ => None,
    };
    let exact_label = label.is_some_and(|label| {
        atlas_domain::normalize_record_name(label) == normalized_label_query(text)
    });
    Ok((label.map(str::to_owned), exact_label))
}

fn normalized_label_query(text: &str) -> String {
    let comparison = text.trim();
    let comparison = comparison
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .filter(|s| !s.contains('"'))
        .unwrap_or(comparison);
    atlas_domain::normalize_record_name(comparison)
}

fn lexical_hit(
    row: &rusqlite::Row<'_>,
    evidence_text: Option<&str>,
) -> rusqlite::Result<SourceLexicalHit> {
    let location = location(row)?;
    let kind: String = row.get(13)?;
    let (label, exact_label) = match evidence_text {
        Some(text) => lexical_label(row, &kind, text)?,
        None => (None, false),
    };
    Ok(SourceLexicalHit {
        location,
        rank: row.get("lexical_rank")?,
        exact_label,
        label,
        unit_kind: serde_json::from_str(&format!("\"{kind}\"")).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(6, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}
impl SqliteIndexReader {
    /// All matching product keys in a domain-owned relation within this snapshot.
    pub fn matching_member_keys(
        &self,
        query: &ValidatedQuery,
        membership: &atlas_storage::RecordMembership<'_>,
        text: Option<&str>,
    ) -> Result<Vec<RecordKey>, IndexError> {
        let (predicate, mut params) =
            eligible_record_predicate_sql(query, None, Some(self), RootScope::Candidate)?;
        let connection = self.native()?;
        let membership = membership.contains_sql(connection)?;
        let eligible =
            format!("SELECT r.record_id FROM records r WHERE {membership} AND {predicate}");
        let sql = if let Some(text) = text {
            let expression = literal_fts_query(text)?;
            if expression.is_empty() {
                return Ok(vec![]);
            }
            params.push(Value::Text(expression));
            format!(
                "WITH eligible AS ({eligible})
                SELECT DISTINCT r.key FROM lexical_fts
                JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid
                JOIN records r ON r.record_id=lu.record_id
                WHERE lexical_fts MATCH ?{} AND r.record_id IN (SELECT record_id FROM eligible)",
                params.len()
            )
        } else {
            format!("SELECT r.key FROM records r WHERE r.record_id IN ({eligible})")
        };
        self.count_statement();
        let mut statement = connection.prepare(&sql)?;
        statement
            .query_map(params_from_iter(&params), |row| row.get::<_, String>(0))?
            .map(|row| parse_key(row?))
            .collect()
    }

    /// Exhaustive lexical root membership. Only retained witnesses are bounded.
    pub fn lexical_root_candidates(
        &self,
        text: &str,
        query: &ValidatedQuery,
        keys: Option<&[RecordKey]>,
        content_scope: SearchContentScope,
        options: LexicalOptions,
        include_evidence: bool,
    ) -> Result<Vec<SourceLexicalRootHit>, IndexError> {
        self.lexical_root_candidates_excluding(
            text,
            query,
            keys,
            content_scope,
            options,
            include_evidence,
            &[],
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "shares the ordinary lexical request and a bounded unit exclusion"
    )]
    pub fn lexical_root_candidates_excluding(
        &self,
        text: &str,
        query: &ValidatedQuery,
        keys: Option<&[RecordKey]>,
        content_scope: SearchContentScope,
        options: LexicalOptions,
        include_evidence: bool,
        excluded_units: &[i64],
    ) -> Result<Vec<SourceLexicalRootHit>, IndexError> {
        let expression = match options.matching {
            LexicalMatch::CompleteTerms => literal_fts_query(text)?,
            LexicalMatch::LastTokenPrefix => prefix_fts_query(text)?,
        };
        if expression.is_empty() {
            return Ok(vec![]);
        }
        let name_only = options.fields == LexicalFields::RecordNames;
        let (expression, unit_filter) = if name_only {
            (
                format!("{{identity_terms alias_terms}} : ({expression})"),
                " AND lu.unit_kind IN ('root_name','root_alias')",
            )
        } else {
            (expression, "")
        };
        let content_sql = lexical_content_sql(content_scope);
        let c = self.native()?;
        // Skip eligibility setup on an empty name lane. Reviewed labels are
        // checked separately by the caller, including ones FTS cannot rank.
        if name_only {
            let sql = format!(
                "SELECT 1 FROM lexical_fts JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid
                 WHERE lexical_fts MATCH ?1{content_sql}{unit_filter} LIMIT 1"
            );
            self.count_statement();
            if !c.prepare_cached(&sql)?.exists([&expression])? {
                return Ok(Vec::new());
            }
        }
        let (eligible, mut params) =
            eligible_record_predicate_sql(query, keys, Some(self), RootScope::Candidate)?;
        let text_param = params.len() + 1;
        params.push(Value::Text(expression));
        let name_prefix = if name_only {
            params.push(Value::Text(atlas_domain::normalize_record_name(text)));
            format!("instr(r.name_lookup_key, ?{}) = 1", params.len())
        } else {
            "0".to_string()
        };
        let exclusion = if excluded_units.is_empty() {
            String::new()
        } else {
            params.push(Value::Text(
                serde_json::to_string(excluded_units)
                    .map_err(|e| IndexError::Invalid(e.to_string()))?,
            ));
            format!(
                " AND lu.unit_id NOT IN (SELECT value FROM json_each(?{}))",
                params.len()
            )
        };
        let sql = format!(
            "SELECT {LEXICAL_LOCATION_COLUMNS},bm25(lexical_fts,10.0,8.0,1.0,6.0) AS lexical_rank,CASE WHEN lu.unit_kind='root_alias' THEN lu.alias_terms ELSE lu.identity_terms END AS witness_identity_terms,lu.definition_terms AS witness_definition_terms,r.name_state AS witness_name_state, {name_prefix} AS name_starts_with_query FROM lexical_fts JOIN lexical_units lu ON lu.unit_id=lexical_fts.rowid JOIN records r ON r.record_id=lu.record_id LEFT JOIN selected_sections ss ON ss.section_id=lu.section_id AND ss.record_id=lu.record_id WHERE lexical_fts MATCH ?{text_param} AND ({eligible}){content_sql}{unit_filter}{exclusion} ORDER BY lexical_rank,lu.unit_id"
        );
        self.count_statement();
        let mut statement = c.prepare(&sql)?;
        let mut roots = std::collections::BTreeMap::<RecordKey, SourceLexicalRootHit>::new();
        let mut rows = statement.query(params_from_iter(&params))?;
        while let Some(row) = rows.next()? {
            let hit = lexical_hit(row, include_evidence.then_some(text))?;
            let name_starts_with_query: Option<bool> = row.get("name_starts_with_query")?;
            let rank = weighted_lexical_rank(&hit);
            let root =
                roots
                    .entry(hit.location.record.clone())
                    .or_insert_with(|| SourceLexicalRootHit {
                        record: hit.location.record.clone(),
                        name_starts_with_query: name_starts_with_query.unwrap_or(false),
                        best_rank: rank,
                        witnesses: vec![],
                    });
            root.best_rank = root.best_rank.min(rank);
            if !include_evidence {
                continue;
            }
            root.witnesses.push(hit);
            root.witnesses.sort_by(|a, b| {
                lexical_witness_priority(a)
                    .cmp(&lexical_witness_priority(b))
                    .then_with(|| a.rank.total_cmp(&b.rank))
                    .then_with(|| a.location.unit_id.cmp(&b.location.unit_id))
            });
            root.witnesses.truncate(3);
        }
        let mut values = roots.into_values().collect::<Vec<_>>();
        values.sort_by(|a, b| {
            a.best_rank
                .total_cmp(&b.best_rank)
                .then_with(|| a.record.cmp(&b.record))
        });
        Ok(values)
    }
    pub fn read_remaster_links(
        &self,
        seed: &RecordKey,
    ) -> Result<Vec<SourceRemasterPair>, IndexError> {
        let c = self.native()?;
        self.count_statement();
        let mut s=c.prepare("SELECT l.key,m.key,p.evidence_json FROM remaster_pairs p JOIN records l ON l.record_id=p.legacy_record_id JOIN records m ON m.record_id=p.remaster_record_id WHERE l.document_kind<>'Macro' AND m.document_kind<>'Macro' AND (l.key=? OR m.key=?) ORDER BY l.key,m.key")?;
        s.query_map([seed.to_string(), seed.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .map(|r| {
            let (l, m, e) = r?;

            Ok(SourceRemasterPair {
                legacy: parse_key(l)?,
                remaster: parse_key(m)?,
                provenance: serde_json::from_str(&e)?,
            })
        })
        .collect()
    }
}

fn lexical_witness_priority(hit: &SourceLexicalHit) -> (u8, bool) {
    let tier = match hit.unit_kind {
        SourceLexicalUnitKind::RootName | SourceLexicalUnitKind::RootAlias if hit.exact_label => 0,
        SourceLexicalUnitKind::OwnedName if hit.exact_label => 1,
        SourceLexicalUnitKind::Heading => 2,
        SourceLexicalUnitKind::DefinitionLabel => 3,
        SourceLexicalUnitKind::RootName
        | SourceLexicalUnitKind::RootAlias
        | SourceLexicalUnitKind::OwnedName => 4,
    };
    (tier, !hit.exact_label)
}

/// Negative BM25: the minimum weighted rank is the strongest matching row.
fn weighted_lexical_rank(hit: &SourceLexicalHit) -> f64 {
    let weight = if !hit.location.owners.is_empty() {
        0.25
    } else if matches!(
        hit.unit_kind,
        SourceLexicalUnitKind::RootName | SourceLexicalUnitKind::RootAlias
    ) {
        1.0
    } else {
        0.5
    };
    hit.rank * weight
}
