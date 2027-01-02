//! Bounded product preparation; rich developer inspection has a separate lifetime.
#[cfg(test)]
use crate::BuildArtifactOptions;
use crate::{
    CapturedBuildInputs, IngestError, SourceEnrichmentReport, SourceFingerprint,
    index_build_input::DocumentAttribution, source::localization::LocalizationCatalog,
};
use atlas_domain::RecordKey;
use atlas_embedding::PreparedNativeInput;
use atlas_index::{BuildFrameStream, IndexBuildPack, PublicationSpool, ReferenceReuseReader};
use atlas_record::source_record::{
    SourceBackedRecord, SourceContentOutcome, SourceReferenceIndex, SourceRelationshipOccurrence,
    prepare_record_content, resolve_source_relationships,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

mod admission;
mod inventory;
mod records;

/// Input identity and accounting shared across phases. Phase-specific payloads
/// move between stages, so a completed phase cannot retain its working set.
struct Preparation<'a> {
    inputs: &'a CapturedBuildInputs,
    reuse: &'a ReferenceReuseReader,
    scratch: &'a std::path::Path,
    catalog: &'a LocalizationCatalog,
    preparation_hash: String,
    work: PreparationWork,
    report: SourceEnrichmentReport,
}

fn index(error: atlas_index::IndexError) -> IngestError {
    IngestError::ArtifactWriteFailed(error.to_string())
}
fn embedding(error: atlas_embedding_contract::EmbeddingError) -> IngestError {
    IngestError::DocumentEmbeddingFailed(error.to_string())
}
#[derive(Serialize, Deserialize)]
struct PreviousPreparation {
    hash: String,
    content: Vec<SourceContentOutcome>,
    relationships: Vec<SourceRelationshipOccurrence>,
}
#[derive(Serialize, Deserialize)]
struct AdmittedFrame {
    key: RecordKey,
    pack: String,
    label: String,
    path: String,
    hash: String,
    snapshot: String,
    diagnostics: Vec<atlas_foundry_model::SourceDiagnostic>,
    previous: Option<PreviousPreparation>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct AttributedNativeInput {
    pub input: PreparedNativeInput,
    pub attribution: DocumentAttribution,
}
/// Rich source and prepared-record batches drain before the next batch is read.
const PREPARATION_REUSE_BATCH: usize = 32;

struct PreparationProgress {
    phase: &'static str,
    message: &'static str,
    unit: &'static str,
    total: usize,
    last_report: Instant,
}

impl PreparationProgress {
    fn start(phase: &'static str, message: &'static str, unit: &'static str, total: usize) -> Self {
        let mut progress = Self {
            phase,
            message,
            unit,
            total,
            last_report: Instant::now(),
        };
        progress.report(0);
        progress
    }

    fn advance(&mut self, current: usize) {
        if current == self.total || self.last_report.elapsed() >= Duration::from_millis(250) {
            self.report(current);
        }
    }

    fn report(&mut self, current: usize) {
        tracing::info!(
            target: "atlas_progress",
            phase = self.phase,
            message = self.message,
            current = current as u64,
            total = self.total as u64,
            unit = self.unit
        );
        self.last_report = Instant::now();
    }
}

/// Simultaneously owned batch payloads at a read/processing boundary. These
/// counts exclude compact metadata and one record's processing temporaries.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PreparationBatchOverlap {
    pub raw_sources: usize,
    pub retained_records: usize,
    pub admitted_records: usize,
    pub prepared_records: usize,
    pub layout_roots: usize,
}
impl PreparationBatchOverlap {
    fn total(self) -> usize {
        self.raw_sources
            + self.retained_records
            + self.admitted_records
            + self.prepared_records
            + self.layout_roots
    }
}

/// Observed work/byte counters, separate from process allocation measurements.
#[derive(Debug, Default)]
pub(crate) struct PreparationWork {
    pub selection_calls: usize,
    pub captured_document_reads: usize,
    pub admitted_record_reads: usize,
    pub alias_journal_reads: usize,
    pub alias_journal_fresh_preparations: usize,
    pub alias_journal_reused_preparations: usize,
    pub main_fresh_preparations: usize,
    pub largest_admitted_batch: usize,
    pub largest_content_overlap: PreparationBatchOverlap,
    pub reusable_record_read_calls: usize,
    pub reusable_record_read_batches: usize,
    pub reusable_layout_read_calls: usize,
    pub reusable_layout_read_batches: usize,
    pub largest_admission_batch_source_bytes: usize,
    pub largest_admission_overlap: PreparationBatchOverlap,
    pub largest_semantic_overlap: PreparationBatchOverlap,
    pub largest_source_bytes: usize,
    pub largest_admitted_frame_bytes: u64,
    pub largest_prepared_frame_bytes: u64,
}
pub(crate) struct PreparedSourceBuild {
    pub spool: PublicationSpool,
    pub native_inputs: BuildFrameStream<AttributedNativeInput>,
    pub source_report: SourceEnrichmentReport,
    pub fingerprint: SourceFingerprint,
    pub context_shortened: usize,
    pub reused_sections: usize,
    pub document_units: usize,
    #[cfg(test)]
    pub work: PreparationWork,
    // Field order closes every child stream before its fixture-owned directory.
    #[cfg(test)]
    _scratch: Option<tempfile::TempDir>,
}

pub(crate) fn prepare(
    inputs: &CapturedBuildInputs,
    reuse: &ReferenceReuseReader,
    scratch: &std::path::Path,
) -> Result<PreparedSourceBuild, IngestError> {
    let options = inputs.options();
    let capture = inputs.source();
    capture.require_complete_packs()?;
    let catalog = LocalizationCatalog::load_captured(
        &options.source_root,
        &options.locale,
        options.manifest_path.as_deref(),
        Some(capture),
    )?;
    if !capture
        .paths(
            &options
                .source_root
                .join("packs/pf2e/class-features/spell-repertoire.json"),
        )
        .is_empty()
    {
        atlas_record::progression::SpellAdvancementPreparation::verify_repertoire(|key| {
            catalog.english_value(key)
        })
        .map_err(IngestError::SourceSelectionFailed)?;
    }
    let fingerprint = capture.fingerprint.clone();
    let mut context = crate::build::build_context(inputs, &catalog)?;
    let mut reference_build =
        crate::references::ReferenceBuild::new(inputs, &catalog, scratch, &context)?;
    let preparation_hash = context.preparation_sha256().map_err(index)?;
    let manifest = capture.manifest();
    let packs = manifest
        .manifest
        .packs
        .iter()
        .map(|p| IndexBuildPack {
            pack_id: p.name.clone(),
            label: p.label.clone(),
            document_kind: p.document_type.clone(),
            declared_path: p.path.clone(),
        })
        .collect::<Vec<_>>();

    let mut preparation = Preparation {
        inputs,
        reuse,
        scratch,
        catalog: &catalog,
        preparation_hash,
        work: PreparationWork::default(),
        report: SourceEnrichmentReport::default(),
    };
    let admission::Admission {
        admitted,
        admitted_offsets,
        observations,
    } = preparation.admit(&context, &packs)?;
    let inventory::Resolved {
        resolver,
        progression_index,
        active,
        aliases,
    } = observations.resolve(&packs, &mut context, &mut preparation.report)?;
    let inventory = atlas_index::CompleteSourceInventory::checked(
        &context.source_fingerprint,
        packs.iter().map(|p| p.pack_id.clone()),
        packs.iter().map(|p| p.pack_id.clone()),
    )
    .map_err(index)?;
    let mut spool =
        PublicationSpool::new_in(scratch, context, packs, inventory, reuse.expected().clone())
            .map_err(index)?;

    let mut admitted_reader = admitted.cursor().map_err(index)?;
    let by_record = aliases.prepare(
        &mut preparation,
        &resolver,
        &mut admitted_reader,
        &mut spool,
    )?;
    let records::RecordOutput {
        native_inputs,
        context_shortened,
        reused_sections,
        document_units,
    } = preparation.write_records(
        records::RecordInputs {
            admitted_offsets,
            active,
            progression_index,
            by_record,
        },
        &resolver,
        admitted_reader,
        &mut spool,
        &mut reference_build,
    )?;
    let Preparation {
        mut work, report, ..
    } = preparation;
    work.largest_admitted_frame_bytes = admitted.max_frame_bytes();
    let usage = admitted
        .file_usage()
        .map_err(index)?
        .combine(spool.file_usage().map_err(index)?)
        .map_err(index)?
        .combine(native_inputs.file_usage().map_err(index)?)
        .map_err(index)?;
    tracing::info!(target:"atlas_build_diagnostic",stage="admission_publication_overlap",file_bytes=usage.file_bytes,allocated_bytes=usage.allocated_bytes.unwrap_or(0),allocated_bytes_known=usage.allocated_bytes.is_some(),"Observed indexed admission and final publication files");
    drop(admitted);
    tracing::info!(target: "atlas_progress", phase = "prepare_reference_catalog", "Preparing the reference catalog");
    reference_build.publish_catalog(&mut spool, &resolver)?;
    let trait_context = spool.context().clone();
    crate::traits::prepare_traits_stream(&catalog, &trait_context, &resolver, &mut |definition| {
        spool.traits.push(&definition).map_err(index)
    })?;
    work.largest_prepared_frame_bytes = spool.max_record_frame_bytes();
    tracing::info!(target:"atlas_build_diagnostic",phase="source_preparation",captured_document_reads=work.captured_document_reads,admitted_record_reads=work.admitted_record_reads,alias_journal_reads=work.alias_journal_reads,alias_journal_fresh_preparations=work.alias_journal_fresh_preparations,alias_journal_reused_preparations=work.alias_journal_reused_preparations,main_fresh_preparations=work.main_fresh_preparations,largest_admitted_batch=work.largest_admitted_batch,content_overlap_admitted_records=work.largest_content_overlap.admitted_records,content_overlap_prepared_records=work.largest_content_overlap.prepared_records,structural_reuse_record_batch=PREPARATION_REUSE_BATCH,reusable_record_read_batches=work.reusable_record_read_batches,reusable_layout_read_calls=work.reusable_layout_read_calls,reusable_layout_read_batches=work.reusable_layout_read_batches,largest_admission_batch_source_bytes=work.largest_admission_batch_source_bytes,admission_overlap_raw_sources=work.largest_admission_overlap.raw_sources,admission_overlap_retained_records=work.largest_admission_overlap.retained_records,semantic_overlap_prepared_records=work.largest_semantic_overlap.prepared_records,semantic_overlap_layout_roots=work.largest_semantic_overlap.layout_roots,selection_calls=work.selection_calls,reusable_record_read_calls=work.reusable_record_read_calls,largest_source_bytes=work.largest_source_bytes,largest_admitted_frame_bytes=work.largest_admitted_frame_bytes,largest_prepared_frame_bytes=work.largest_prepared_frame_bytes,record_frames=spool.record_count(),native_input_frames=native_inputs.len(),"Observed source preparation work and frame sizes");
    Ok(PreparedSourceBuild {
        spool,
        native_inputs,
        source_report: report,
        fingerprint,
        context_shortened,
        reused_sections,
        document_units,
        #[cfg(test)]
        work,
        #[cfg(test)]
        _scratch: None,
    })
}

struct PreparedContent {
    record: SourceBackedRecord,
    content: Vec<SourceContentOutcome>,
    relationships: Vec<SourceRelationshipOccurrence>,
    reused: bool,
}

fn prepare_content(
    frame: &mut AdmittedFrame,
    catalog: &LocalizationCatalog,
    resolver: &SourceReferenceIndex,
    preparation_hash: &str,
    audience: atlas_record::source_content::ContentAudience,
) -> Result<PreparedContent, atlas_index::IndexError> {
    let source = atlas_foundry_model::decode_snapshot(frame.snapshot.as_bytes())?;
    let record = SourceBackedRecord::new(&frame.pack, source)
        .map_err(|_| atlas_index::IndexError::Invalid("admitted identity differs".into()))?;
    if record.key() != &frame.key {
        return Err(atlas_index::IndexError::Invalid(
            "admitted snapshot root differs".into(),
        ));
    }
    let relationships = resolve_source_relationships(&record, Some(resolver));
    let (content, reused) = match frame.previous.take() {
        Some(previous)
            if previous.hash == preparation_hash
                && previous.relationships == relationships
                && crate::source_enrichment::references_unchanged(&previous.content, resolver) =>
        {
            (previous.content, true)
        }
        _ => (
            prepare_record_content(&record, audience, Some(catalog), Some(resolver)),
            false,
        ),
    };
    Ok(PreparedContent {
        record,
        content,
        relationships,
        reused,
    })
}

/// Tests exercise the product preparation path against a genuine temporary
/// workspace. Reuse is available only from its previously published artifact.
#[cfg(test)]
pub(crate) fn prepare_fixture(
    options: &BuildArtifactOptions,
) -> Result<PreparedSourceBuild, IngestError> {
    let workspace =
        atlas_index::test_support::initialize_workspace(&options.output_path).map_err(index)?;
    let reuse = ReferenceReuseReader::new(
        &workspace,
        atlas_index::test_support::TEST_WORKSPACE_SCHEMA_VERSION,
    )
    .map_err(index)?;
    // Preparation-only fixtures can survive a later publication to the same
    // workspace. Their directory is not an abandoned production attempt.
    let scratch =
        tempfile::tempdir().map_err(|e| IngestError::ArtifactWriteFailed(e.to_string()))?;
    let inputs = CapturedBuildInputs::capture(options.clone())?;
    let mut prepared = prepare(&inputs, &reuse, scratch.path())?;
    prepared._scratch = Some(scratch);
    Ok(prepared)
}

#[cfg(test)]
mod tests;
