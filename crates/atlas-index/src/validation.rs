//! Checked publication and explicit whole-artifact validation. Opening a reader is cheap.
use crate::{
    IndexError, SourceArtifactBuildContext, SourceArtifactRecordInput,
    codec::{checked_hash, gunzip, sha256},
    projections::{ProjectionIds, root_rows},
};
use atlas_domain::OwnedContentLocator;
use atlas_foundry_model::{SNAPSHOT_VERSION, decode_snapshot};
use atlas_record::{
    source_content::{
        ContentInteraction, PreparedSourceContent, SourceContentLocator, validate_prepared_markers,
        validate_prepared_reference_bindings,
    },
    source_record::{
        FieldAvailability, SourceBackedRecord, SourceContentOutcome, SourceContentStatus,
        SourceRelationshipKind, SourceRelationshipOccurrence,
    },
};
#[cfg(any(test, feature = "test-support"))]
use rusqlite::OpenFlags;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactValidationReport {
    pub roots: usize,
    pub checked_snapshots: usize,
    pub projection_rows: usize,
    pub prepared_fields: usize,
    pub relationships: usize,
    pub lexical_units: usize,
    pub semantic_units: usize,
    pub source_fingerprint: String,
}

pub(crate) fn validate_open(
    c: &Connection,
) -> Result<(SourceArtifactBuildContext, String), IndexError> {
    let (context, hash) = crate::component_upgrade::read_stored_reference_metadata(c)?
        .ok_or_else(|| IndexError::Unavailable("reference data has not been built".into()))?;
    validate_context_for_open(c, &context)?;
    Ok((context, hash))
}

pub(crate) fn validate_context_for_open(
    c: &Connection,
    context: &SourceArtifactBuildContext,
) -> Result<(), IndexError> {
    if context.search_profiles != context.canonical_profiles()? {
        return Err(bad("profile manifest must be canonical and duplicate-free"));
    }
    crate::writer::validate_context(context)?;
    // The runtime migration coordinator authenticates the ordered ledger. Do not
    // compare sqlite_master SQL text with fresh-baseline DDL: legitimate ALTER
    // migrations can have identical capabilities and different stored SQL.
    validate_catalog(c)?;
    validate_profile_storage(c, context)
}

pub(crate) fn validate_catalog(c: &Connection) -> Result<(), IndexError> {
    let actual: Option<Vec<u8>> = c.query_row(
        "SELECT CASE WHEN length(query_catalog_sha256)=32 THEN query_catalog_sha256 END FROM artifact_context WHERE singleton=1",
        [],
        |row| row.get(0),
    )?;
    if actual.as_deref() != Some(crate::catalog_fingerprint::current()?.as_slice()) {
        return Err(IndexError::Unsupported(
            "filter catalog differs from executable bindings".into(),
        ));
    }
    Ok(())
}

/// Test probes deliberately inspect committed state while product admission may
/// be closed. Production callers must validate their admitted session instead.
#[cfg(any(test, feature = "test-support"))]
pub fn validate_artifact(path: impl AsRef<Path>) -> Result<ArtifactValidationReport, IndexError> {
    atlas_sqlite_vec::register_sqlite_vec_auto_extension()
        .map_err(|e| IndexError::Operation(e.to_string()))?;
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.set_prepared_statement_cache_capacity(128);
    c.execute_batch("BEGIN DEFERRED")?;
    let schema: u32 = c.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if schema >= crate::NATIVE_TOKEN_COUNT_DIGEST_SCHEMA_VERSION {
        validate_reference_with_token_count_digests(&c)
    } else {
        validate_reference(&c)
    }
}

/// Audit the exact admitted reference, including proofs used only by ingest.
pub fn validate_reference_with_token_count_digests(
    c: &Connection,
) -> Result<ArtifactValidationReport, IndexError> {
    let report = validate_reference(c)?;
    let context = crate::read_stored_reference_context(c)?
        .ok_or_else(|| bad("published reference has no context"))?;
    crate::native_token_counts::audit(c, &context.search_profiles)?;
    Ok(report)
}

/// Validate the caller's exact snapshot, including uncommitted maintenance writes.
/// This does not start or commit a transaction or reopen the database by path.
pub fn validate_reference(c: &Connection) -> Result<ArtifactValidationReport, IndexError> {
    let (context, _) = validate_open(c)?;
    tracing::info!(target:"atlas_progress",phase="artifact_integrity","Checking database integrity");
    let integrity: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(IndexError::Invalid(format!(
            "SQLite integrity: {integrity}"
        )));
    }
    if c.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(IndexError::Invalid("foreign key violation".into()));
    }
    let mut remaster_sources = remaster_sources(c)?;
    let mut counts = BTreeMap::<&'static str, usize>::new();
    let mut roots = 0usize;
    let mut prepared_fields = 0;
    let mut relationships = 0;
    let mut root_query=c.prepare("SELECT r.record_id,r.key,r.pack_id,p.label,r.source_path,r.content_hash,b.codec_version,b.encoding,b.snapshot FROM records r JOIN packs p USING(pack_id) LEFT JOIN record_bodies b USING(record_id) ORDER BY r.record_id")?;
    // Retain only the existing resolver's compact checked identity/name index.
    // Alongside checked journal and selection evidence, later edge checks use
    // that same source-owner resolver instead of decoding a target per edge.
    let mut reference_index = atlas_record::source_record::SourceReferenceIndex::default();
    let abilities = crate::references::audit_catalog(c, &context)?;
    let mut trait_evidence = crate::traits::TraitEvidence::default();
    let mut progression_index = atlas_record::progression::ProgressionIndex::new()
        .map_err(|error| IndexError::Invalid(error.to_owned()))?;
    let mut outcomes = crate::prepared_progression::Preparation::default();
    let stored_progression = crate::progression::stored_roots(c)?;
    let total_roots = count(c, "records")?;
    {
        let mut cursor = root_query.query([])?;
        let mut checked = 0usize;
        while let Some(row) = cursor.next()? {
            let record = checked_record_row(row)?;
            trait_evidence.add_record(&record, context.audience)?;
            let occurrences = if crate::reference_pack_applies(
                context.reference_preparation.as_ref(),
                "pf2e",
                record.key().pack().as_str(),
            ) {
                let rules = outcomes.observe(&record, &row.get::<_, String>(5)?);
                if outcomes.needs_links(&record)? {
                    for ((_, owners, field), mut refs) in
                        crate::read_content::content_references_for_record(c, row.get(0)?)?
                    {
                        refs.sort_by_key(|r| r.ordinal);
                        let locator = atlas_record::source_content::SourceContentLocator {
                            record: record.key().clone(),
                            owners: serde_json::from_str(&owners)?,
                            field,
                        };
                        outcomes.observe_references(&record, &locator, &refs);
                    }
                    let mut links = Vec::new();
                    let mut stmt = c.prepare_cached(&format!("{} WHERE o.record_id=? AND o.origin='structured' AND o.kind='DeclaredGrant' ORDER BY o.ordinal",crate::read_content::RELATIONSHIP_SELECT))?;
                    for link in stmt.query_map(
                        [row.get::<_, i64>(0)?],
                        crate::read_content::relationship_row,
                    )? {
                        let link = link?;
                        links.push(SourceRelationshipOccurrence {
                            locator: link.locator,
                            kind: SourceRelationshipKind::DeclaredGrant,
                            availability: link
                                .details
                                .availability
                                .ok_or_else(|| bad("missing grant availability"))?,
                            authored_target: link.authored_target,
                            resolution: link.resolution,
                        });
                    }
                    outcomes.observe_links(&rules, &row.get::<_, String>(5)?, &links);
                }
                if let Some(candidate) = atlas_record::progression::ProgressionCandidate::from_rules(
                    &rules,
                    &row.get::<_, String>(4)?,
                ) {
                    progression_index.insert_candidate(candidate);
                }
                atlas_record::source_record::owned_action_localizations(&record, context.audience)
            } else {
                vec![]
            };
            crate::owned_abilities::validate_record(
                c,
                record.key(),
                abilities.project(occurrences),
            )?;
            reference_index.insert_source(record.key(), record.source());
            checked += 1;
            if checked.is_multiple_of(500) || checked == total_roots {
                tracing::info!(target:"atlas_progress",phase="artifact_reference_index",current=checked as u64,total=total_roots as u64,unit="records","Checking record identities");
            }
        }
    }
    trait_evidence.validate(c)?;
    let prepared_outcomes = outcomes.finish()?;
    let mut access = atlas_record::progression::access::AccessPreparation::default();
    let mut cursor = root_query.query([])?;
    while let Some(row) = cursor.next()? {
        roots += 1;
        let id: i64 = row.get(0)?;
        let key: String = row.get(1)?;
        let label: String = row.get(3)?;
        let path: String = row.get(4)?;
        let hash: String = row.get(5)?;
        if !checked_hash(&hash)
            || Path::new(&path).is_absolute()
            || path.is_empty()
            || Path::new(&path)
                .components()
                .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            return Err(IndexError::Invalid("invalid source provenance".into()));
        }
        let record = checked_record_row(row)?;
        if let Some(locators) = remaster_sources.remove(record.key()) {
            for locator in locators {
                if record.authored_content_at(&locator).value().is_none() {
                    return Err(bad("remaster provenance source field is unavailable"));
                }
            }
        }
        let (field_count, content) = validate_content(c, id, &record, &context)?;
        prepared_fields += field_count;
        let mut input = SourceArtifactRecordInput {
            record,
            source_path: path,
            content_hash: hash,
            preparation_context_hash: context.preparation_sha256()?,
            content,
            relationships: vec![],
            progression: None,
            diagnostics: vec![],
        };
        let (relationship_count, declared_grants) =
            validate_relationships(c, id, &input.record, &reference_index)?;
        input.relationships = declared_grants;
        relationships += relationship_count;
        let applies = crate::reference_pack_applies(
            context.reference_preparation.as_ref(),
            "pf2e",
            input.record.key().pack().as_str(),
        );
        let rules = atlas_record::progression::RuleInputs::read(&input.record);
        let expected_progression = if applies {
            access
                .observe(
                    &rules,
                    &input.content_hash,
                    &input.content,
                    &input.relationships,
                )
                .map_err(IndexError::Invalid)?;
            atlas_record::progression::prepare(
                &rules,
                &input.source_path,
                &progression_index,
                &input.content,
            )
        } else {
            None
        };
        let (outcomes, creation) =
            prepared_outcomes.project(&input, &rules, applies, &context.used_trait_labels)?;
        let (seed, end): (i64, i64) = c
            .query_row(
                "SELECT seed,end_id FROM projection_allocations WHERE record_id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                bad(format!(
                    "missing projection allocation for {}",
                    input.record.key()
                ))
            })?;
        let mut ids = ProjectionIds::seeded(seed);
        for expected in root_rows(&input, &label, id, &mut ids, &creation)? {
            let sql = format!(
                "SELECT count(*) FROM {} WHERE {}",
                expected.table,
                expected
                    .columns
                    .iter()
                    .zip(&expected.values)
                    .map(|(s, v)| match v {
                        rusqlite::types::Value::Integer(_) =>
                            format!("{s} IS ? AND typeof({s})='integer'"),
                        rusqlite::types::Value::Real(_) =>
                            format!("{s} IS ? AND typeof({s})='real'"),
                        _ => format!("{s} IS ?"),
                    })
                    .collect::<Vec<_>>()
                    .join(" AND ")
            );
            let count: i64 = c
                .prepare_cached(&sql)?
                .query_row(params_from_iter(&expected.values), |r| r.get(0))?;
            if count != 1 {
                return Err(IndexError::Invalid(format!(
                    "typed source projection mismatch: {} root {key}",
                    expected.table
                )));
            }
            *counts.entry(expected.table).or_default() += 1;
        }
        if ids.end() > end {
            return Err(bad("projection allocation overflow"));
        }
        validate_admission_diagnostics(c, id)?;
        if expected_progression.is_some()
            || !outcomes.is_empty()
            || stored_progression.contains(&id)
        {
            relationships += crate::progression::validate(
                c,
                id,
                &input.record,
                expected_progression.as_ref(),
                &outcomes,
                &input.content,
            )?;
        }
        crate::validation_units::validate_selection(
            c,
            id,
            &input.record,
            &context,
            &label,
            &input.content,
        )?;
        if roots.is_multiple_of(500) || roots == total_roots {
            tracing::info!(target:"atlas_progress",phase="artifact_coherence",current=roots as u64,total=total_roots as u64,unit="records","Checking records and search content");
        }
    }
    relationships += crate::feat_access::validate(c, access)?;
    for table in PROJECTION_TABLES {
        if count(c, table)? != counts.get(table).copied().unwrap_or(0) {
            return Err(IndexError::Invalid(format!(
                "extra/missing typed rows in {table}"
            )));
        }
    }
    crate::source_admission::validate_root_count(&context, roots)?;
    if roots != count(c, "record_bodies")? {
        return Err(IndexError::Invalid(
            "snapshot/root/source count mismatch".into(),
        ));
    }
    let product_count: usize = c.query_row(
        "SELECT count(*) FROM records WHERE document_kind<>'Macro'",
        [],
        |r| r.get(0),
    )?;
    let root_lexical:usize=c.query_row("SELECT count(*) FROM records r WHERE r.document_kind<>'Macro' AND (SELECT count(*) FROM lexical_units u WHERE u.record_id=r.record_id AND u.unit_kind='root_name' AND u.owners_json='[]' AND u.section_id IS NULL)=1",[],|r|r.get(0))?;
    if root_lexical != product_count {
        return Err(IndexError::Invalid(
            "lexical identity coverage is incomplete".into(),
        ));
    }
    tracing::info!(target:"atlas_progress",phase="artifact_fts_integrity","Checking text search index");
    validate_fts(c)?;
    tracing::info!(target:"atlas_progress",phase="artifact_vector_integrity","Checking semantic search index");
    validate_vectors(c, &context, product_count)?;
    validate_aliases(c)?;
    crate::remaster::validate(c)?;
    crate::component_digests::validate_present(c, &context)?;
    let mut urls=c.prepare("SELECT target_url FROM relationship_occurrences WHERE resolution IN ('resolved_url','unverified_url')")?;
    for url in urls.query_map([], |r| r.get::<_, String>(0))? {
        if !atlas_record::source_content::is_safe_content_url(&url?) {
            return Err(bad("relationship URL violates content policy"));
        }
    }
    Ok(ArtifactValidationReport {
        roots,
        checked_snapshots: roots,
        projection_rows: counts.values().sum(),
        prepared_fields,
        relationships,
        lexical_units: count(c, "lexical_units")?,
        semantic_units: count(c, "semantic_units")?,
        source_fingerprint: context.source_fingerprint,
    })
}
fn checked_record_row(row: &rusqlite::Row<'_>) -> Result<SourceBackedRecord, IndexError> {
    let key: String = row.get(1)?;
    let pack: String = row.get(2)?;
    let version: Option<i64> = row.get(6)?;
    let encoding: Option<String> = row.get(7)?;
    let body: Option<Vec<u8>> = row.get(8)?;
    if version != Some(i64::from(SNAPSHOT_VERSION)) || encoding.as_deref() != Some("gzip6") {
        return Err(bad(format!(
            "missing/unsupported checked snapshot for {key}"
        )));
    }
    let source = decode_snapshot(&gunzip(&body.ok_or_else(|| bad("missing snapshot"))?)?)?;
    let record = SourceBackedRecord::new(&pack, source)
        .map_err(|e| bad(format!("source identity {:?}", e.reason)))?;
    if record.key().to_string() != key {
        return Err(bad("body key differs from record row"));
    }
    Ok(record)
}
const PROJECTION_TABLES: &[&str] = &[
    "records",
    "actor_projection",
    "actor_items",
    "actor_iwr_entries",
    "actor_languages",
    "actor_speeds",
    "actor_senses",
    "spell_projection",
    "spell_traditions",
    "spell_damage_entries",
    "spell_filter_cast_actions",
    "spell_filter_defenses",
    "spell_filter_effects",
    "spell_damage_kinds",
    "physical_projection",
    "weapon_projection",
    "armor_projection",
    "shield_projection",
    "ability_projection",
    "heritage_projection",
    "effect_projection",
    "condition_projection",
    "deity_projection",
    "deity_domains",
    "deity_fonts",
    "background_projection",
    "background_restricted_boosts",
    "background_skill_training",
    "ancestry_projection",
    "ancestry_default_boosts",
    "ancestry_default_flaws",
    "class_projection",
    "class_key_attributes",
    "deity_favored_weapons",
    "deity_divine_skills",
    "deity_sanctification_options",
    "hazard_disable_skills",
];
fn count(c: &Connection, table: &str) -> Result<usize, IndexError> {
    Ok(c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
}
fn bad(message: impl Into<String>) -> IndexError {
    IndexError::Invalid(message.into())
}
fn owners(s: &str) -> Result<Vec<OwnedContentLocator>, IndexError> {
    Ok(serde_json::from_str(s)?)
}
fn validate_content(
    c: &Connection,
    id: i64,
    record: &SourceBackedRecord,
    context: &SourceArtifactBuildContext,
) -> Result<(usize, Vec<SourceContentOutcome>), IndexError> {
    let mut references = crate::read_content::content_references_for_record(c, id)?;
    let mut metadata_references = references
        .keys()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut expected = std::collections::BTreeMap::new();
    let mut owner_error = None;
    record.visit_content_selections(|owners, selection| {
        if selection.text.value().is_some()
            && !matches!(
                selection.format,
                atlas_record::source_record::SourceFieldView::Value(
                    atlas_record::source_record::SourceContentFormat::Plain
                )
            )
            && selection
                .visibility
                .value()
                .is_some_and(|v| crate::writer::permits(context.audience, v))
        {
            match serde_json::to_string(owners) {
                Ok(owners) => {
                    expected.insert((owners, selection.field.to_string()), selection);
                }
                Err(error) => owner_error = Some(error),
            }
        }
    });
    if let Some(error) = owner_error {
        return Err(error.into());
    }
    let preparation_hash = context.preparation_sha256()?;
    let mut content = Vec::new();
    let mut s=c.prepare("SELECT owners_json,field_path,authored_markup_sha256,preparation_context_hash,outcome,html_gzip,interactions_json,visibility,role,published,metadata_json FROM prepared_content WHERE record_id=?")?;
    let mut rows = s.query([id])?;
    let mut n = 0;
    while let Some(r) = rows.next()? {
        let chain = owners(&r.get::<_, String>(0)?)?;
        let field: String = r.get(1)?;
        let locator = SourceContentLocator {
            record: record.key().clone(),
            owners: chain,
            field,
        };
        let authored = record
            .authored_content_at(&locator)
            .value()
            .ok_or_else(|| bad("persisted content field is absent from DTO"))?;
        let hash: String = r.get(2)?;
        let preparation: String = r.get(3)?;
        if hash != sha256(authored.as_bytes()) || preparation != preparation_hash {
            return Err(bad("prepared cache input/context mismatch"));
        }
        let metadata: crate::persisted_inputs::PreparationMetadata =
            serde_json::from_str(&r.get::<_, String>(10)?)?;
        let reference_key = crate::read_content::content_reference_key(&locator)?;
        if metadata.is_prepared() {
            metadata_references.remove(&reference_key);
        }
        let outcome: String = r.get(4)?;
        let bytes: Option<Vec<u8>> = r.get(5)?;
        let controls: Vec<ContentInteraction> = serde_json::from_str(&r.get::<_, String>(6)?)?;
        let visibility: atlas_record::source_content::ContentVisibilityRule =
            serde_json::from_value(serde_json::Value::String(r.get(7)?))?;
        let role: atlas_record::source_record::SourceContentRole =
            serde_json::from_value(serde_json::Value::String(r.get(8)?))?;
        let (html, text) = if metadata.is_prepared() || outcome == "prepared" {
            let html = bytes
                .as_deref()
                .map(gunzip)
                .transpose()?
                .map(String::from_utf8)
                .transpose()
                .map_err(|e| bad(e.to_string()))?
                .unwrap_or_default();
            let text = atlas_record::source_content::prepared_plain_text(&html)
                .map_err(|e| bad(e.to_string()))?;
            (html, text)
        } else {
            (String::new(), String::new())
        };
        if !r.get::<_, bool>(9)? {
            if outcome == "prepared" {
                return Err(bad("unpublished content has prepared search HTML"));
            }
            continue;
        }
        n += 1;
        let field_references = references.remove(&reference_key).unwrap_or_default();
        let selection = expected
            .remove(&(
                serde_json::to_string(&locator.owners)?,
                locator.field.clone(),
            ))
            .ok_or_else(|| bad("unexpected prepared cache field"))?;
        if !crate::writer::permits(context.audience, visibility) {
            return Err(bad("hidden cache in product content"));
        }
        if selection.visibility.value() != Some(visibility) || role != selection.role {
            return Err(bad("cache declared role/visibility mismatch"));
        }
        use atlas_record::source_record::{SourceContentFormat, SourceFieldView};
        let correct_status = match selection.format {
            SourceFieldView::Value(SourceContentFormat::Html) => matches!(
                outcome.as_str(),
                "prepared" | "empty" | "preparation_failed"
            ),
            SourceFieldView::Value(SourceContentFormat::Plain) => false,
            SourceFieldView::Value(_) => outcome == "unsupported_format",
            _ => outcome == "format_unavailable",
        };
        if !correct_status {
            return Err(bad("cache outcome disagrees with authored format"));
        }
        match (outcome.as_str(), bytes) {
            ("prepared", Some(_)) => {
                validate_prepared_markers(&html, &controls).map_err(|e| bad(e.to_string()))?;
                validate_prepared_reference_bindings(&html, &locator, &hash, &field_references)
                    .map_err(|e| bad(e.to_string()))?;
                content.push(SourceContentOutcome {
                    role: selection.role,
                    visibility,
                    visibility_availability: FieldAvailability::Value,
                    status: SourceContentStatus::Prepared(Box::new(PreparedSourceContent {
                        locator,
                        interpretation_version: context.content_interpretation_version.clone(),
                        authored_markup_sha256: hash,
                        html,
                        text,
                        references: field_references,
                        interactions: controls,
                        diagnostics: Vec::new(),
                    })),
                });
            }
            ("prepared", None) => return Err(bad("missing prepared HTML")),
            (_, None) if controls.is_empty() && field_references.is_empty() => {
                // Disable queries distinguish a successfully prepared empty field from
                // one whose content could not be prepared.
                if role == atlas_record::source_record::SourceContentRole::Disable
                    && locator.owners.is_empty()
                {
                    let status = match outcome.as_str() {
                        "empty" if metadata.is_prepared() => {
                            SourceContentStatus::Prepared(Box::new(PreparedSourceContent {
                                locator,
                                interpretation_version: context
                                    .content_interpretation_version
                                    .clone(),
                                authored_markup_sha256: hash,
                                html,
                                text: String::new(),
                                references: Vec::new(),
                                interactions: Vec::new(),
                                diagnostics: Vec::new(),
                            }))
                        }
                        "format_unavailable" => SourceContentStatus::FormatUnavailable {
                            locator,
                            availability: selection.format.availability(),
                        },
                        "preparation_failed" => SourceContentStatus::PreparationFailed {
                            locator,
                            message: String::new(),
                        },
                        _ => return Err(bad("unexpected Disable cache outcome")),
                    };
                    content.push(SourceContentOutcome {
                        role,
                        visibility,
                        visibility_availability: FieldAvailability::Value,
                        status,
                    });
                }
            }
            _ => return Err(bad("failed cache has HTML or controls")),
        }
    }
    if !metadata_references.is_empty() {
        return Err(bad("persisted content references lack field metadata"));
    }
    if !references.is_empty() {
        return Err(bad("content reference has no selected prepared field"));
    }
    if !expected.is_empty() {
        return Err(bad("selected content cache coverage is incomplete"));
    }
    Ok((n, content))
}

fn validate_admission_diagnostics(c: &Connection, id: i64) -> Result<(), IndexError> {
    let mut statement = c.prepare(
        "SELECT owners_json,details_json FROM developer_diagnostics WHERE record_id=? AND stage='admission'",
    )?;
    let mut rows = statement.query([id])?;
    while let Some(row) = rows.next()? {
        if let Some(owners) = row.get::<_, Option<String>>(0)? {
            drop(serde_json::from_str::<Vec<OwnedContentLocator>>(&owners)?);
        }
        drop(serde_json::from_str::<
            crate::read_content::DiagnosticDetails,
        >(&row.get::<_, String>(1)?)?);
    }
    Ok(())
}
fn validate_relationships(
    c: &Connection,
    id: i64,
    record: &SourceBackedRecord,
    reference_index: &atlas_record::source_record::SourceReferenceIndex,
) -> Result<(usize, Vec<SourceRelationshipOccurrence>), IndexError> {
    use atlas_record::source_content::ContentReferenceResolution;
    let mut expected =
        atlas_record::source_record::resolve_source_relationships(record, Some(reference_index));
    let mut seen = vec![false; expected.len()];
    let mut statement = c.prepare(&format!(
        "{} WHERE o.record_id=? ORDER BY o.ordinal",
        crate::read_content::RELATIONSHIP_SELECT
    ))?;
    let mut n = 0;
    for stored in statement.query_map([id], crate::read_content::relationship_row)? {
        let stored = stored?;
        n += 1;
        if record.node_at(&stored.locator.owners).is_none() {
            return Err(bad("relationship owner is absent"));
        }
        if stored.origin == "content" {
            // Field-local complete coverage and digest binding were already
            // proved in validate_content; retain this shared kind decoder.
            crate::read_content::content_reference(stored)?;
            continue;
        }
        let source = expected
            .get_mut(stored.ordinal)
            .ok_or_else(|| bad("unexpected structured relationship"))?;
        if seen[stored.ordinal]
            || source.locator != stored.locator
            || source.authored_target != stored.authored_target
            || stored.details.availability.as_ref() != Some(&source.availability)
            || stored.details.reference_kind.is_some()
            || serde_json::to_value(source.kind)? != stored.kind
        {
            return Err(bad("structured edge attribution differs from typed source"));
        }
        // The build may have excluded unaddressable roots whose names would
        // otherwise look unique here. Do not promote an original unresolved
        // edge, but every stored resolved destination must match the existing
        // resolver reconstructed from admitted snapshot identities/names.
        if stored.resolution != ContentReferenceResolution::Unresolved
            && stored.resolution != source.resolution
        {
            return Err(bad(
                "resolved structured target differs from checked source resolver",
            ));
        }
        seen[stored.ordinal] = true;
        source.resolution = stored.resolution;
    }
    if seen.iter().any(|v| !*v) {
        return Err(bad("structured relationship coverage is incomplete"));
    }
    // Validate incoming owned targets with this already-decoded target root.
    let mut statement=c.prepare("SELECT target_owners_json FROM relationship_occurrences WHERE target_record_id=? AND resolution='resolved_owned'")?;
    for chain in statement.query_map([id], |r| r.get::<_, String>(0))? {
        let chain = owners(&chain?)?;
        if chain.is_empty() || record.node_at(&chain).is_none() {
            return Err(bad("relationship owned target is absent"));
        }
    }
    expected.retain(|source| {
        source.kind == SourceRelationshipKind::DeclaredGrant && source.locator.owners.is_empty()
    });
    Ok((n, expected))
}
fn validate_aliases(c: &Connection) -> Result<(), IndexError> {
    let mut s=c.prepare("SELECT a.alias,a.alias_lookup_key,a.evidence_json,r.document_kind FROM verified_aliases a JOIN records r USING(record_id)")?;
    for row in s.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })? {
        let (alias, key, evidence, kind) = row?;
        let evidence: String = serde_json::from_str(&evidence)?;
        if alias.trim().is_empty()
            || key != atlas_domain::normalize_record_name(&alias)
            || evidence.trim().is_empty()
            || kind == "Macro"
        {
            return Err(bad("invalid verified alias"));
        }
    }
    Ok(())
}
/// Full validation consumes all citations. Search suppression never calls this.
fn remaster_sources(
    c: &Connection,
) -> Result<
    BTreeMap<atlas_domain::RecordKey, Vec<atlas_record::source_content::SourceContentLocator>>,
    IndexError,
> {
    let mut sources = BTreeMap::<_, Vec<_>>::new();
    let mut statement = c.prepare("SELECT p.evidence_json,l.document_kind,r.document_kind FROM remaster_pairs p JOIN records l ON l.record_id=p.legacy_record_id JOIN records r ON r.record_id=p.remaster_record_id")?;
    for row in statement.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (json, legacy, remaster) = row?;
        if legacy == "Macro" || remaster == "Macro" {
            return Err(bad("remaster endpoint is not a product record"));
        }
        let Some(source): Option<atlas_record::source_content::SourceContentLocator> =
            serde_json::from_str(&json)?
        else {
            continue;
        };
        let exists: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM records WHERE key=? AND document_kind<>'Macro')",
            [source.record.to_string()],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(bad("remaster provenance source record is absent"));
        }
        sources
            .entry(source.record.clone())
            .or_default()
            .push(source);
    }
    Ok(sources)
}
fn validate_vectors(
    c: &Connection,
    context: &SourceArtifactBuildContext,
    product_count: usize,
) -> Result<(), IndexError> {
    crate::semantic_locations::validate(c)?;
    let invalid: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM semantic_units u JOIN embedding_inputs i USING(input_id) WHERE i.published_hash IS NULL) OR EXISTS(SELECT 1 FROM embedding_inputs i WHERE published_hash IS NOT NULL AND NOT EXISTS(SELECT 1 FROM semantic_units u WHERE u.input_id=i.input_id))",[],|r|r.get(0))?;
    if invalid {
        return Err(bad("published native consumer/registry coverage mismatch"));
    }
    for model in &context.search_profiles {
        let covered: usize = c.query_row("SELECT count(*) FROM records r WHERE r.document_kind<>'Macro' AND (SELECT count(*) FROM semantic_units s WHERE s.record_id=r.record_id AND s.unit_kind='identity' AND s.profile_id=?1)=1",[model.profile_id.as_str()],|r|r.get(0))?;
        if covered != product_count {
            return Err(bad("per-profile semantic identity coverage is incomplete"));
        }
        let table = crate::schema::native_vector_table(model)?;
        let identity = serde_json::to_string(model)?;
        let total: usize = c.query_row("SELECT count(*) FROM embedding_inputs i JOIN embedding_models m USING(model_id) WHERE m.identity_json=? AND i.published_hash IS NOT NULL",[&identity],|r|r.get(0))?;
        if count(c, &table)? != total {
            return Err(bad("native vector/input coverage mismatch"));
        }
        let expected = crate::native_values::expected_bytes(model)?;
        // LEFT JOIN and guarded payloads preserve missing/oversized-row failure
        // without allocating an untrusted BLOB before its geometry is checked.
        // Stream in input-ID order to avoid a sorter carrying numerical BLOBs.
        let mut statement = c.prepare(&format!("SELECT i.token_count,length(i.input_hash),CASE WHEN length(v.embedding)=?2 THEN v.embedding ELSE zeroblob(0) END,CASE WHEN length(i.published_hash)=32 THEN i.published_hash ELSE zeroblob(0) END FROM embedding_inputs i NOT INDEXED JOIN embedding_models m USING(model_id) LEFT JOIN {table} v USING(input_id) WHERE m.identity_json=?1 AND i.published_hash IS NOT NULL ORDER BY i.input_id"))?;
        let mut rows = statement.query(rusqlite::params![identity, expected])?;
        let mut checked = 0usize;
        while let Some(row) = rows.next()? {
            let tokens: usize = row.get(0)?;
            if tokens == 0 || tokens > model.token_limit || row.get::<_, usize>(1)? != 32 {
                return Err(bad("invalid native input metadata"));
            }
            let bytes: Vec<u8> = row.get(2)?;
            let checksum: Vec<u8> = row.get(3)?;
            crate::native_values::check_bytes(&bytes, &checksum, model)?;
            checked += 1;
            if checked.is_multiple_of(1000) || checked == total {
                tracing::info!(target:"atlas_progress",phase="artifact_vector_integrity",current=checked as u64,total=total as u64,unit="inputs",profile=%model.profile_id,"Checking search embeddings");
            }
        }
        if checked != total {
            return Err(bad("native validation coverage mismatch"));
        }
    }
    Ok(())
}
pub(crate) fn validate_profile_storage(
    c: &Connection,
    context: &SourceArtifactBuildContext,
) -> Result<(), IndexError> {
    validate_profile_storage_from(
        c,
        context,
        "SELECT p.profile_id,m.identity_json,NULL
         FROM search_profiles p LEFT JOIN embedding_models m USING(model_id) ORDER BY p.profile_id",
    )
}

fn validate_profile_storage_from(
    c: &Connection,
    context: &SourceArtifactBuildContext,
    sql: &str,
) -> Result<(), IndexError> {
    let mut statement = c.prepare(sql)?;
    let mut actual = Vec::new();
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let identity_json: Option<String> = row.get(1)?;
        let identity: crate::SourceSearchProfileIdentity = serde_json::from_str(
            &identity_json.ok_or_else(|| bad("active profile is missing its registered model"))?,
        )?;
        let legacy_dimensions: Option<usize> = row.get(2)?;
        if identity.profile_id.as_str() != row.get::<_, String>(0)?
            || legacy_dimensions.is_some_and(|dimensions| dimensions != identity.dimensions)
            || identity.dimensions == 0
        {
            return Err(bad("profile metadata identity mismatch"));
        }
        actual.push(identity);
    }
    if actual != context.canonical_profiles()? {
        return Err(bad("stored search profiles differ from complete manifest"));
    }
    let expected = context
        .search_profiles
        .iter()
        .map(crate::schema::native_vector_table)
        .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
    let actual = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND sql LIKE 'CREATE VIRTUAL TABLE%USING vec0%' ORDER BY name")?.query_map([], |row| row.get::<_,String>(0))?.collect::<Result<std::collections::BTreeSet<_>,_>>()?;
    if actual != expected {
        return Err(bad("profile vector table set differs from manifest"));
    }
    if expected.is_empty() && count(c, "semantic_units")? != 0 {
        return Err(bad("semantic storage exists without profiles"));
    }
    for model in &context.search_profiles {
        let table = crate::schema::native_vector_table(model)?;
        let sql: String = c.query_row(
            "SELECT sql FROM sqlite_master WHERE name=?",
            [&table],
            |row| row.get(0),
        )?;
        if sql != crate::schema::native_vector_ddl(model)? {
            return Err(bad(
                "profile vector table dimensions or distance policy differs",
            ));
        }
    }
    Ok(())
}
pub(crate) fn check_vector(vector: &[f32], dimensions: usize) -> Result<(), IndexError> {
    atlas_embedding_contract::validate_embedding_vector(vector, dimensions)
        .map_err(|error| bad(error.to_string()))
}
// Compare index postings against SQLite's own tokenizer output, without writing the artifact.
fn validate_fts(c: &Connection) -> Result<(), IndexError> {
    let mut expected = Connection::open_in_memory()?;
    expected.execute_batch("CREATE VIRTUAL TABLE expected_fts USING fts5(identity_terms,alias_terms,structured_terms,definition_terms,content='',tokenize='unicode61 remove_diacritics 2'); CREATE VIRTUAL TABLE expected_vocab USING fts5vocab(expected_fts,instance);")?;
    let transaction = expected.transaction()?;
    {
        let mut insert=transaction.prepare("INSERT INTO expected_fts(rowid,identity_terms,alias_terms,structured_terms,definition_terms) VALUES(?,?,?,?,?)")?;
        let mut s=c.prepare("SELECT unit_id,identity_terms,alias_terms,structured_terms,definition_terms FROM lexical_units")?;
        for row in s.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })? {
            let (id, a, b, d, e) = row?;
            insert.execute(rusqlite::params![id, a, b, d, e])?;
        }
    }
    transaction.commit()?;
    c.execute_batch(
        "CREATE VIRTUAL TABLE temp.actual_vocab USING fts5vocab(main,lexical_fts,instance);",
    )?;
    let mut actual =
        c.prepare("SELECT term,doc,col,offset FROM actual_vocab ORDER BY term,doc,col,offset")?;
    let mut wanted = expected
        .prepare("SELECT term,doc,col,offset FROM expected_vocab ORDER BY term,doc,col,offset")?;
    let mut a = actual.query([])?;
    let mut b = wanted.query([])?;
    loop {
        match (a.next()?, b.next()?) {
            (None, None) => break,
            (Some(a), Some(b)) => {
                let get = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, i64, String, i64)> {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                };
                if get(a)? != get(b)? {
                    return Err(bad("FTS postings mismatch"));
                }
            }
            _ => return Err(bad("FTS postings coverage mismatch")),
        }
    }
    Ok(())
}
