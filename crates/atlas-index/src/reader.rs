//! Read-only artifact handles. Summary queries never decode source bodies.
use crate::{
    ArtifactInstance, IndexError, SourceArtifactBuildContext, codec::gunzip, numeric::SourceNumber,
};
use atlas_domain::{
    RecordKey, RecordKind, SourceLevelBasis, SourceQueryFact, SourceRecordSummary,
    query::QueryFieldState,
};
use atlas_foundry_model::{SNAPSHOT_VERSION, decode_snapshot};
use atlas_record::source_record::SourceBackedRecord;
use rusqlite::{Connection as NativeConnection, OptionalExtension};
use std::path::Path;

pub struct SqliteIndexReader {
    context: SourceArtifactBuildContext,
    context_hash: String,
    instance: ArtifactInstance,
    session: atlas_storage::ReadSession,
    vector_error: Option<String>,
    pub(crate) selectors: std::cell::OnceCell<crate::progression_paths::SelectorCatalog>,
    #[cfg(any(test, feature = "read-metrics"))]
    read_metrics: std::cell::Cell<SourceReadMetrics>,
}
/// Opt-in counts of executed read statements and checked source decodes.
#[cfg(any(test, feature = "read-metrics"))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceReadMetrics {
    pub selector_catalog_scans: usize,
    pub selector_catalog_rows: usize,
    pub selector_slot_queries: usize,
    pub selector_slot_rows: usize,
    pub native_ancestry_scans: usize,
    pub class_schedule_reads: usize,
    pub feat_slot_pool_loads: usize,
    pub provider_pool_probes: usize,
    pub provider_pool_loads: usize,
    pub progression_path_pages: usize,
    pub knn_queries: usize,
    pub sql_statements: usize,
    pub source_body_decodes: usize,
    pub prepared_content_batches: usize,
    pub non_content_relationship_queries: usize,
    pub summary_batches: usize,
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct SourceReadCapabilities {
    pub search_profiles: Vec<atlas_domain::SearchProfileId>,
    pub lexical: bool,
    pub semantic: bool,
    pub vector_unavailable_reason: Option<String>,
}
#[derive(Debug, serde::Serialize)]
pub struct SourceCheckCounts {
    pub records: usize,
    pub product_records: usize,
    pub lexical_units: usize,
    pub semantic_units: usize,
}

const CHECK_COUNTS: &str = "SELECT (SELECT count(*) FROM records),
    (SELECT count(*) FROM records WHERE document_kind <> 'Macro'),
    (SELECT count(*) FROM lexical_units), (SELECT count(*) FROM semantic_units)";

impl SourceCheckCounts {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            records: row.get(0)?,
            product_records: row.get(1)?,
            lexical_units: row.get(2)?,
            semantic_units: row.get(3)?,
        })
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SourceArtifactStatistics {
    pub search_profiles: Vec<SourceProfileStatistics>,
    pub records: usize,
    pub product_records: usize,
    pub packs: usize,
    pub prepared_fields: usize,
    pub relationships: usize,
    pub lexical_units: usize,
    pub semantic_units: usize,
    pub snapshot_bytes: u64,
    pub prepared_html_bytes: u64,
    pub artifact_bytes: u64,
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct SourceProfileStatistics {
    pub profile_id: atlas_domain::SearchProfileId,
    pub semantic_units: usize,
    pub dimensions: usize,
}
#[derive(Debug, Clone)]
pub struct SourceSummaryBatch {
    pub records: Vec<SourceRecordSummary>,
    pub missing: Vec<RecordKey>,
}

impl SqliteIndexReader {
    #[cfg(any(test, feature = "read-metrics"))]
    pub fn read_metrics(&self) -> SourceReadMetrics {
        self.read_metrics.get()
    }
    #[cfg(any(test, feature = "read-metrics"))]
    pub fn reset_read_metrics(&self) {
        self.read_metrics.set(SourceReadMetrics::default());
    }
    #[cfg(any(test, feature = "read-metrics"))]
    pub(crate) fn count_content_batch(&self) {
        let mut m = self.read_metrics.get();
        m.prepared_content_batches += 1;
        self.read_metrics.set(m);
    }

    #[cfg(any(test, feature = "read-metrics"))]
    pub(crate) fn count_non_content_relationship_query(&self) {
        let mut metrics = self.read_metrics.get();
        metrics.non_content_relationship_queries += 1;
        self.read_metrics.set(metrics);
    }

    #[cfg(any(test, feature = "read-metrics"))]
    pub(crate) fn record_progression_read(&self, update: impl FnOnce(&mut SourceReadMetrics)) {
        let mut metrics = self.read_metrics.get();
        update(&mut metrics);
        self.read_metrics.set(metrics);
    }

    pub(crate) fn count_statement(&self) {
        #[cfg(any(test, feature = "read-metrics"))]
        {
            let mut m = self.read_metrics.get();
            m.sql_statements += 1;
            self.read_metrics.set(m);
        }
    }
    pub(crate) fn count_knn(&self) {
        #[cfg(any(test, feature = "read-metrics"))]
        {
            let mut m = self.read_metrics.get();
            m.knn_queries += 1;
            self.read_metrics.set(m);
        }
    }
    pub fn from_session(session: atlas_storage::ReadSession) -> Result<Self, IndexError> {
        let (context, context_hash) = crate::validation::validate_open(session.connection())?;
        Self::with_context(session, context, context_hash)
    }

    /// Open rich record detail without admitting filter or vector projections.
    pub fn from_session_for_record_detail(
        session: atlas_storage::ReadSession,
    ) -> Result<Self, IndexError> {
        let (context, hash) = record_projection_metadata(session.connection())?;
        if context.content_interpretation_version
            != atlas_record::source_content::CONTENT_INTERPRETATION_VERSION
            || context.content_selection_version
                != atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION
            || context.selected_sections_recipe != crate::SELECTED_SECTIONS_RECIPE
            || context.relationship_policy != crate::input::RELATIONSHIP_POLICY_VERSION
            || context.asset_policy != crate::input::ASSET_POLICY_VERSION
            || context.progression_recipe != crate::PROGRESSION_RECIPE
            || context.remaster_inputs_identity
                != atlas_record::remaster::remaster_inputs_identity()
        {
            return Err(IndexError::Unsupported(
                "record detail projection contract identity".into(),
            ));
        }
        Self::with_context(session, context, hash)
    }

    fn with_context(
        session: atlas_storage::ReadSession,
        context: SourceArtifactBuildContext,
        context_hash: String,
    ) -> Result<Self, IndexError> {
        let vector_error = atlas_sqlite_vec::register_sqlite_vec_auto_extension()
            .err()
            .map(|e| e.to_string());
        let instance =
            ArtifactInstance::new(session.workspace_key()?, session.reference_revision()?);
        Ok(Self {
            context,
            context_hash,
            instance,
            session,
            vector_error,
            selectors: Default::default(),
            #[cfg(any(test, feature = "read-metrics"))]
            read_metrics: std::cell::Cell::new(SourceReadMetrics::default()),
        })
    }
    /// Bounded canonical product keys for shell completion; never decodes bodies.
    pub fn complete_record_keys(&self, prefix: &str) -> Result<Vec<String>, IndexError> {
        let mut statement = self.session.connection().prepare(
            "SELECT key FROM records WHERE document_kind <> 'Macro' AND key >= ?1 AND key < ?1 || char(1114111) ORDER BY key LIMIT 100",
        )?;
        Ok(statement
            .query_map([prefix], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?)
    }

    pub fn workspace_session(&self) -> &atlas_storage::ReadSession {
        &self.session
    }
    pub fn path(&self) -> &Path {
        self.session.path()
    }
    pub fn context(&self) -> &SourceArtifactBuildContext {
        &self.context
    }
    /// Complete context digest verified from the exact admitted artifact bytes.
    pub fn context_sha256(&self) -> &str {
        &self.context_hash
    }
    /// Identity of the workspace revision visible to this bounded operation.
    pub fn artifact_instance(&self) -> &ArtifactInstance {
        &self.instance
    }
    pub fn capabilities(&self) -> SourceReadCapabilities {
        let reason = if self.context.search_profiles.is_empty() {
            Some("artifact has no semantic vectors".into())
        } else {
            self.vector_error.clone()
        };
        SourceReadCapabilities {
            search_profiles: self
                .context
                .search_profiles
                .iter()
                .map(|p| p.profile_id.clone())
                .collect(),
            lexical: true,
            semantic: reason.is_none(),
            vector_unavailable_reason: reason,
        }
    }
    pub fn require_vectors(&self) -> Result<(), IndexError> {
        let capabilities = self.capabilities();
        if let Some(reason) = capabilities.vector_unavailable_reason {
            return Err(IndexError::Unavailable(reason));
        }
        Ok(())
    }
    /// Check that each advertised profile has at least one usable stored vector.
    /// Deep validation separately audits coverage and the contents of every vector.
    pub fn has_stored_vectors(&self) -> Result<bool, IndexError> {
        if self.context.search_profiles.is_empty() {
            return Ok(false);
        }
        self.require_vectors()?;
        for model in &self.context.search_profiles {
            let table = crate::schema::native_vector_table(model)?;
            self.count_statement();
            let sql = format!(
                "SELECT 1 FROM {table} v JOIN semantic_units u USING(input_id)
                               WHERE u.profile_id=? LIMIT 1"
            );
            if !self
                .session
                .connection()
                .prepare(&sql)?
                .exists([model.profile_id.as_str()])?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn check_counts(&self) -> Result<SourceCheckCounts, IndexError> {
        self.count_statement();
        Ok(self
            .session
            .connection()
            .query_row(CHECK_COUNTS, [], SourceCheckCounts::from_row)?)
    }

    pub fn statistics(&self) -> Result<SourceArtifactStatistics, IndexError> {
        let c = self.native()?;
        self.count_statement();
        let query = format!("SELECT counts.*, (SELECT count(*) FROM packs),
            (SELECT count(*) FROM prepared_content), (SELECT count(*) FROM relationship_occurrences),
            (SELECT coalesce(sum(length(snapshot)),0) FROM record_bodies),
            (SELECT coalesce(sum(length(html_gzip)),0) FROM prepared_content)
            FROM ({CHECK_COUNTS}) AS counts");
        let mut stats = c.query_row(&query, [], |row| {
            let counts = SourceCheckCounts::from_row(row)?;
            Ok(SourceArtifactStatistics {
                records: counts.records,
                product_records: counts.product_records,
                lexical_units: counts.lexical_units,
                semantic_units: counts.semantic_units,
                packs: row.get(4)?,
                prepared_fields: row.get(5)?,
                relationships: row.get(6)?,
                snapshot_bytes: row.get(7)?,
                prepared_html_bytes: row.get(8)?,
                artifact_bytes: 0,
                search_profiles: vec![],
            })
        })?;
        for profile in &self.context.search_profiles {
            self.count_statement();
            let count: usize = c.query_row(
                "SELECT count(*) FROM semantic_units WHERE profile_id=?",
                [profile.profile_id.as_str()],
                |row| row.get(0),
            )?;
            stats.search_profiles.push(SourceProfileStatistics {
                profile_id: profile.profile_id.clone(),
                semantic_units: count,
                dimensions: profile.dimensions,
            });
        }
        self.count_statement();
        let pages: u64 = c.query_row("PRAGMA page_count", [], |r| r.get(0))?;
        self.count_statement();
        let page_size: u64 = c.query_row("PRAGMA page_size", [], |r| r.get(0))?;
        stats.artifact_bytes = pages
            .checked_mul(page_size)
            .ok_or_else(|| IndexError::Invalid("artifact size overflow".into()))?;
        Ok(stats)
    }
    pub(crate) fn native(&self) -> Result<&NativeConnection, IndexError> {
        Ok(self.session.connection())
    }
    pub fn read_summary(&self, key: &RecordKey) -> Result<Option<SourceRecordSummary>, IndexError> {
        Ok(self
            .read_summaries(std::slice::from_ref(key))?
            .records
            .into_iter()
            .next())
    }
    pub fn read_summaries(&self, keys: &[RecordKey]) -> Result<SourceSummaryBatch, IndexError> {
        self.read_summaries_selected(keys, false)
    }
    /// Compare only the requested titles with the complete vocabulary. The
    /// boolean distinguishes names that collide even within the same pack.
    pub fn record_title_collisions(
        &self,
        keys: &[RecordKey],
    ) -> Result<std::collections::BTreeMap<String, bool>, IndexError> {
        if keys.is_empty() {
            return Ok(Default::default());
        }
        self.count_statement();
        let mut statement = self.session.connection().prepare_cached(
            "SELECT r.key, max(other.pack_id = r.pack_id)
             FROM json_each(?1) k JOIN records r ON r.key=k.value
             JOIN records other ON other.name_state='value'
               AND other.name_lookup_key=r.name_lookup_key AND other.key<>r.key
               AND other.publication_title IS r.publication_title
             GROUP BY r.key",
        )?;
        Ok(statement
            .query_map([serde_json::to_string(keys)?], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<Result<_, _>>()?)
    }
    /// Developer provenance inspection includes excluded tooling documents.
    pub fn read_summary_for_inspection(
        &self,
        key: &RecordKey,
    ) -> Result<Option<SourceRecordSummary>, IndexError> {
        Ok(self
            .read_summaries_selected(std::slice::from_ref(key), true)?
            .records
            .into_iter()
            .next())
    }
    fn read_summaries_selected(
        &self,
        keys: &[RecordKey],
        developer: bool,
    ) -> Result<SourceSummaryBatch, IndexError> {
        let batch = read_summaries(self.session.connection(), keys, developer)?;
        if !keys.is_empty() {
            self.count_statement();
            #[cfg(any(test, feature = "read-metrics"))]
            {
                let mut m = self.read_metrics.get();
                m.summary_batches += 1;
                self.read_metrics.set(m);
            }
        }
        Ok(batch)
    }
    pub fn read_source_record(
        &self,
        key: &RecordKey,
    ) -> Result<Option<SourceBackedRecord>, IndexError> {
        self.read_body(key, false)
    }
    /// Read at most 256 unique product snapshots in one SQL statement.
    pub fn read_source_records(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<SourceBackedRecord>, IndexError> {
        if !keys.is_empty() && keys.len() <= 256 {
            self.count_statement();
        }
        let records = read_product_source_records(self.session.connection(), keys)?;
        #[cfg(any(test, feature = "read-metrics"))]
        {
            let mut metrics = self.read_metrics.get();
            metrics.source_body_decodes += records.len();
            self.read_metrics.set(metrics);
        }
        Ok(records)
    }
    /// Exact checked snapshot inspection remains a developer operation, including Macro sources.
    pub fn read_source_record_for_inspection(
        &self,
        key: &RecordKey,
    ) -> Result<Option<SourceBackedRecord>, IndexError> {
        self.read_body(key, true)
    }
    fn read_body(
        &self,
        key: &RecordKey,
        developer: bool,
    ) -> Result<Option<SourceBackedRecord>, IndexError> {
        self.count_statement();
        let row = read_body_row(self.session.connection(), key, developer)?;
        row.map(|(pack, stored, version, encoding, bytes)| {
            self.decode_body(key, pack, stored, version, encoding, bytes)
        })
        .transpose()
    }
    fn decode_body(
        &self,
        key: &RecordKey,
        pack: String,
        stored: String,
        version: i64,
        encoding: String,
        bytes: Vec<u8>,
    ) -> Result<SourceBackedRecord, IndexError> {
        let record = decode_body(key, pack, stored, version, encoding, bytes)?;
        #[cfg(any(test, feature = "read-metrics"))]
        {
            let mut m = self.read_metrics.get();
            m.source_body_decodes += 1;
            self.read_metrics.set(m);
        }
        Ok(record)
    }
}

type BodyRow = (String, String, i64, String, Vec<u8>);

fn read_body_row(
    connection: &NativeConnection,
    key: &RecordKey,
    developer: bool,
) -> Result<Option<BodyRow>, IndexError> {
    Ok(connection.query_row(
        "SELECT r.pack_id,r.key,b.codec_version,b.encoding,b.snapshot FROM records r JOIN record_bodies b ON b.record_id=r.record_id WHERE r.key=? AND (? OR r.document_kind<>'Macro')",
        rusqlite::params![key.to_string(), developer],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    ).optional()?)
}

fn decode_body(
    key: &RecordKey,
    pack: String,
    stored: String,
    version: i64,
    encoding: String,
    bytes: Vec<u8>,
) -> Result<SourceBackedRecord, IndexError> {
    if version != i64::from(SNAPSHOT_VERSION) || encoding != "gzip6" {
        return Err(IndexError::Unsupported(
            "source snapshot codec identity".into(),
        ));
    }
    let source = decode_snapshot(&gunzip(&bytes)?)?;
    let record = SourceBackedRecord::new(&pack, source)
        .map_err(|e| IndexError::Invalid(format!("source identity {:?}", e.reason)))?;
    if record.key() != key || stored != key.to_string() {
        return Err(IndexError::Invalid(
            "snapshot identity disagrees with record row".into(),
        ));
    }
    Ok(record)
}

/// Read up to 256 checked snapshots within a caller's admitted transaction.
pub fn read_product_source_records(
    connection: &NativeConnection,
    keys: &[RecordKey],
) -> Result<Vec<SourceBackedRecord>, IndexError> {
    if keys.len() > 256 {
        return Err(IndexError::Limit(
            "source snapshot batch exceeds 256 records".into(),
        ));
    }
    if keys.is_empty() {
        return Ok(vec![]);
    }
    let placeholders = vec!["?"; keys.len()].join(",");
    let sql = format!(
        "SELECT r.pack_id,r.key,b.codec_version,b.encoding,b.snapshot FROM records r JOIN record_bodies b ON b.record_id=r.record_id WHERE r.key IN ({placeholders}) AND r.document_kind<>'Macro' ORDER BY r.key"
    );
    let parameters = keys.iter().map(ToString::to_string).collect::<Vec<_>>();
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(rusqlite::params_from_iter(parameters), |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Vec<u8>>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (pack, stored, version, encoding, bytes) = row?;
        let key = stored
            .parse()
            .map_err(|error| IndexError::Invalid(format!("source row identity: {error}")))?;
        decode_body(&key, pack, stored, version, encoding, bytes)
    })
    .collect()
}

/// Read one checked product body in the caller's already-admitted transaction.
pub fn read_product_source_record(
    connection: &NativeConnection,
    key: &RecordKey,
) -> Result<Option<SourceBackedRecord>, IndexError> {
    read_body_row(connection, key, false)?
        .map(|(pack, stored, version, encoding, bytes)| {
            decode_body(key, pack, stored, version, encoding, bytes)
        })
        .transpose()
}
const SUMMARY_COLUMNS: &str = "r.key,p.label AS pack_label,r.document_kind,r.source_path,r.content_hash,r.name_state,r.name,r.source_type_state,r.source_type,r.record_kind_state,r.record_kind,r.rarity_state,r.rarity,r.traits_state,(SELECT json_group_array(value) FROM (SELECT value FROM trait_members t WHERE t.record_key=r.key AND t.owners_json='[]' ORDER BY value)) AS traits_json,CASE WHEN r.source_type='spell' THEN sp.rank_state ELSE r.level_state END AS level_state,CASE WHEN r.source_type='spell' THEN sp.rank ELSE r.level END AS level,CASE WHEN r.source_type='spell' THEN sp.ritual_state ELSE 'not_applicable' END AS ritual_state,sp.ritual,r.size_state,r.size,r.publication_title_state,r.publication_title,r.publication_remaster_state,r.publication_remaster FROM records r JOIN packs p ON p.pack_id=r.pack_id LEFT JOIN spell_projection sp ON sp.root_record_id=r.record_id";
struct SummaryRow {
    key: String,
    pack_label: String,
    document_kind: String,
    source_path: String,
    content_hash: String,
    name_state: String,
    name: Option<String>,
    source_type_state: String,
    source_type: Option<String>,
    root_kind: Option<String>,
    record_kind_state: String,
    record_kind: Option<String>,
    rarity_state: String,
    rarity: Option<String>,
    traits_state: String,
    traits_json: String,
    level_state: String,
    level: Option<SourceNumber>,
    ritual_state: String,
    ritual: Option<i64>,
    size_state: String,
    size: Option<String>,
    publication_title_state: String,
    publication_title: Option<String>,
    publication_remaster_state: String,
    publication_remaster: Option<i64>,
}
pub(crate) fn field_state(value: &str) -> Result<QueryFieldState, IndexError> {
    match value {
        "value" => Ok(QueryFieldState::Value),
        "missing" => Ok(QueryFieldState::Missing),
        "null" => Ok(QueryFieldState::Null),
        "invalid" => Ok(QueryFieldState::Invalid),
        "not_applicable" => Ok(QueryFieldState::NotApplicable),
        _ => Err(IndexError::Invalid(format!("unknown field state {value}"))),
    }
}
fn fact<T>(state: &str, value: Option<T>) -> Result<SourceQueryFact<T>, IndexError> {
    let fact = SourceQueryFact {
        state: field_state(state)?,
        value,
    };
    if !fact.is_valid() {
        return Err(IndexError::Invalid(
            "summary field availability/value mismatch".into(),
        ));
    }
    Ok(fact)
}
impl SummaryRow {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            key: row.get("key")?,
            pack_label: row.get("pack_label")?,
            document_kind: row.get("document_kind")?,
            source_path: row.get("source_path")?,
            content_hash: row.get("content_hash")?,
            name_state: row.get("name_state")?,
            name: row.get("name")?,
            source_type_state: row.get("source_type_state")?,
            source_type: row.get("source_type")?,
            root_kind: row.get("root_kind")?,
            record_kind_state: row.get("record_kind_state")?,
            record_kind: row.get("record_kind")?,
            rarity_state: row.get("rarity_state")?,
            rarity: row.get("rarity")?,
            traits_state: row.get("traits_state")?,
            traits_json: row.get("traits_json")?,
            level_state: row.get("level_state")?,
            level: row.get("level")?,
            ritual_state: row.get("ritual_state")?,
            ritual: row.get("ritual")?,
            size_state: row.get("size_state")?,
            size: row.get("size")?,
            publication_title_state: row.get("publication_title_state")?,
            publication_title: row.get("publication_title")?,
            publication_remaster_state: row.get("publication_remaster_state")?,
            publication_remaster: row.get("publication_remaster")?,
        })
    }
    fn summary(self) -> Result<SourceRecordSummary, IndexError> {
        let level_basis = if self.source_type.as_deref() == Some("spell") {
            Some(SourceLevelBasis::SpellRank)
        } else if self.level_state != "not_applicable" {
            Some(if self.document_kind == "Actor" {
                SourceLevelBasis::ActorLevel
            } else {
                SourceLevelBasis::ItemLevel
            })
        } else {
            None
        };
        let kind = self
            .record_kind
            .map(|s| {
                s.parse::<RecordKind>()
                    .map_err(|e| IndexError::Invalid(e.to_string()))
            })
            .transpose()?;
        let traits = if self.traits_state == "value" {
            Some(serde_json::from_str(&self.traits_json)?)
        } else {
            None
        };
        Ok(SourceRecordSummary {
            key: RecordKey::parse(&self.key).map_err(|e| IndexError::Invalid(e.to_string()))?,
            pack_label: self.pack_label,
            document_kind: self.document_kind,
            name: fact(&self.name_state, self.name)?,
            source_type: fact(&self.source_type_state, self.source_type)?,
            root_kind: self.root_kind,
            record_kind: fact(&self.record_kind_state, kind)?,
            level: fact(&self.level_state, self.level.map(|n| n.0))?,
            level_basis,
            spell_ritual: fact(&self.ritual_state, self.ritual.map(|n| n != 0))?,
            rarity: fact(&self.rarity_state, self.rarity)?,
            traits: fact(&self.traits_state, traits)?,
            size: fact(&self.size_state, self.size)?,
            publication_title: fact(&self.publication_title_state, self.publication_title)?,
            publication_remaster: fact(
                &self.publication_remaster_state,
                self.publication_remaster.map(|n| n != 0),
            )?,
            source_path: self.source_path,
            content_hash: self.content_hash,
        })
    }
}

/// Check the exact record projection independently of filter and vector storage.
pub fn record_projection_context(
    connection: &rusqlite::Connection,
) -> Result<SourceArtifactBuildContext, IndexError> {
    Ok(record_projection_metadata(connection)?.0)
}

fn record_projection_metadata(
    connection: &rusqlite::Connection,
) -> Result<(SourceArtifactBuildContext, String), IndexError> {
    let (context, hash) = crate::component_upgrade::read_stored_reference_metadata(connection)?
        .ok_or_else(|| IndexError::Unavailable("reference data has not been built".into()))?;
    if context.snapshot_version != atlas_foundry_model::SNAPSHOT_VERSION
        || context.source_contract != atlas_foundry_model::SOURCE_CONTRACT_ID
        || context.localization_policy != crate::input::LOCALIZATION_POLICY_VERSION
    {
        return Err(IndexError::Unsupported(
            "record projection contract identity".into(),
        ));
    }
    Ok((context, hash))
}

/// Read product summaries in the caller's already-admitted transaction.
pub fn read_product_summaries(
    connection: &rusqlite::Connection,
    keys: &[RecordKey],
) -> Result<SourceSummaryBatch, IndexError> {
    read_summaries(connection, keys, false)
}

fn read_summaries(
    connection: &rusqlite::Connection,
    keys: &[RecordKey],
    developer: bool,
) -> Result<SourceSummaryBatch, IndexError> {
    if keys.len() > 1024 {
        return Err(IndexError::Invalid(
            "summary batch exceeds 1024 keys".into(),
        ));
    }
    if keys.is_empty() {
        return Ok(SourceSummaryBatch {
            records: Vec::new(),
            missing: Vec::new(),
        });
    }
    let sql = format!(
        "SELECT {} AS root_kind, {SUMMARY_COLUMNS} WHERE {} r.key IN ({})",
        crate::query::root_kind::CLASSIFICATION_SQL,
        if developer {
            ""
        } else {
            "r.document_kind<>'Macro' AND"
        },
        vec!["?"; keys.len()].join(",")
    );
    let parameters = keys.iter().map(ToString::to_string).collect::<Vec<_>>();
    let rows = connection
        .prepare(&sql)?
        .query_map(rusqlite::params_from_iter(&parameters), SummaryRow::read)?
        .collect::<Result<Vec<_>, _>>()?;
    let values = rows
        .into_iter()
        .map(SummaryRow::summary)
        .collect::<Result<Vec<_>, _>>()?;
    let map = values
        .into_iter()
        .map(|s| (s.key.clone(), s))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut records = Vec::new();
    let mut missing = Vec::new();
    for key in keys {
        if let Some(s) = map.get(key) {
            records.push(s.clone());
        } else {
            missing.push(key.clone());
        }
    }
    Ok(SourceSummaryBatch { records, missing })
}
