//! Drain admitted frames in manifest order. Each batch finishes both lexical
//! and semantic publication before the next batch is read.
use super::{
    AdmittedFrame, AttributedNativeInput, PREPARATION_REUSE_BATCH, Preparation,
    PreparationBatchOverlap, PreparationProgress, PreparedContent, embedding, index,
    prepare_content,
};
use crate::{
    IngestError, SourceEnrichmentReport, build::default_audience, references::ReferenceBuild,
};
use atlas_domain::RecordKey;
use atlas_embedding::TextEmbeddingTokenizer;
use atlas_index::{
    BuildFrameCursor, BuildFrameOffset, BuildFrameStream, PreparedRecordInput, PublicationSpool,
    SourceArtifactDiagnostic,
};
use atlas_record::progression::{
    ProgressionIndex, RuleInputs,
    companions::{CompanionEvidence, catalogs as companion_catalogs},
};
use atlas_record::source_record::{
    SourceBackedRecord, SourceContentOutcome, SourceContentStatus, SourceReferenceIndex,
    SourceRelationshipKind, select_record_search, source_owned_document_count,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct RecordInputs {
    pub active: BTreeSet<RecordKey>,
    pub progression_index: ProgressionIndex,
    pub admitted_offsets: Vec<Vec<BuildFrameOffset>>,
    pub by_record: BTreeMap<RecordKey, Vec<String>>,
}

pub(super) struct RecordOutput {
    pub native_inputs: BuildFrameStream<AttributedNativeInput>,
    pub context_shortened: usize,
    pub reused_sections: usize,
    pub document_units: usize,
}

impl Preparation<'_> {
    pub(super) fn write_records(
        &mut self,
        inputs: RecordInputs,
        resolver: &SourceReferenceIndex,
        admitted_reader: BuildFrameCursor<AdmittedFrame>,
        spool: &mut PublicationSpool,
        reference_build: &mut ReferenceBuild<'_>,
    ) -> Result<RecordOutput, IngestError> {
        let RecordInputs {
            active,
            progression_index,
            admitted_offsets,
            by_record,
        } = inputs;
        let manifest = self.inputs.source().manifest();
        let options = self.inputs.options();
        let reuse = self.reuse;
        let catalog = self.catalog;
        let work = &mut self.work;
        let report = &mut self.report;
        let preparation_hash = &self.preparation_hash;
        let audience = spool.context().audience;
        let tokenizer = options
            .search_profiles
            .first()
            .map(|c| TextEmbeddingTokenizer::load_baseline(&c.cache_root))
            .transpose()
            .map_err(embedding)?;
        let mut native_inputs = BuildFrameStream::new_in(self.scratch).map_err(index)?;
        let mut context_shortened = 0usize;
        let mut reused_sections = 0usize;
        let mut document_units = 0usize;
        let companions = companion_catalogs()
            .map_err(|error| index(atlas_index::IndexError::Invalid(error.to_owned())))?;
        let verify_companions = spool.context().source_revision.as_deref()
            == Some(atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT)
            && spool
                .context()
                .reference_preparation
                .as_ref()
                .and_then(|preparation| preparation.source_package.as_deref())
                == Some("pf2e");
        let companion_keys = companions
            .values()
            .flat_map(|catalog| catalog.keys())
            .collect::<BTreeSet<_>>();
        let mut companion_evidence = BTreeMap::new();
        let mut access = atlas_record::progression::access::AccessPreparation::default();
        let mut record_progress = PreparationProgress::start(
            "prepare_search_records",
            "Preparing records for search",
            "records",
            active.len(),
        );
        let mut prepared_records = 0;
        let consume_batch =
            |batch: &mut Vec<AdmittedFrame>| -> Result<(), atlas_index::IndexError> {
                work.largest_admitted_batch = work.largest_admitted_batch.max(batch.len());
                let count = batch.len();
                let mut prepared = Vec::with_capacity(count);
                for (position, mut frame) in batch.drain(..).enumerate() {
                    let PreparedContent {
                        record,
                        content,
                        relationships,
                        reused,
                    } = prepare_content(&mut frame, catalog, resolver, preparation_hash, audience)?;
                    let rules = RuleInputs::read(&record);
                    if verify_companions
                        && companion_keys.contains(record.key())
                        && let Some(evidence) = CompanionEvidence::from_record(
                            &rules,
                            relationships
                                .iter()
                                .filter(|link| {
                                    link.kind == SourceRelationshipKind::DeclaredGrant
                                        && link.locator.owners.is_empty()
                                })
                                .map(|link| (link.locator.field.as_str(), &link.resolution)),
                        )
                    {
                        companion_evidence.insert(record.key().clone(), evidence);
                    }
                    report.reused_preparations += usize::from(reused);
                    work.main_fresh_preparations += usize::from(!reused);
                    count_prepared(report, &record, &content, relationships.len());
                    work.selection_calls += 1;
                    let selection = select_record_search(
                        &record,
                        &content,
                        default_audience(),
                        &frame.label,
                        &spool.context().used_trait_labels,
                    )
                    .map_err(|error| atlas_index::IndexError::Invalid(error.to_string()))?;
                    let progression = if atlas_index::reference_pack_applies(
                        spool.context().reference_preparation.as_ref(),
                        "pf2e",
                        &frame.pack,
                    ) {
                        access
                            .observe(&rules, &frame.hash, &content, &relationships)
                            .map_err(atlas_index::IndexError::Invalid)?;
                        atlas_record::progression::prepare(
                            &rules,
                            &frame.path,
                            &progression_index,
                            &content,
                        )
                    } else {
                        None
                    };
                    prepared.push(PreparedRecordInput {
                        source: atlas_index::SourceArtifactRecordInput {
                            record,
                            source_path: frame.path,
                            content_hash: frame.hash,
                            preparation_context_hash: preparation_hash.clone(),
                            content,
                            relationships,
                            progression,
                            diagnostics: frame
                                .diagnostics
                                .into_iter()
                                .map(|d| SourceArtifactDiagnostic {
                                    owners: None,
                                    field: Some(d.json_path.clone()),
                                    stage: "admission".into(),
                                    code: "unparseable_source_field".into(),
                                    message: d.to_string(),
                                    source_diagnostic: Some(d),
                                })
                                .collect(),
                        },
                        selection,
                        lexical: Vec::new(),
                    });
                    let overlap = PreparationBatchOverlap {
                        admitted_records: count - position - 1,
                        prepared_records: prepared.len(),
                        ..Default::default()
                    };
                    if overlap.total() > work.largest_content_overlap.total() {
                        work.largest_content_overlap = overlap;
                    }
                }
                let requests = if tokenizer.is_some() && options.reuse_passage_layouts {
                    prepared
                        .iter()
                        .map(|frame| &frame.selection.root)
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                work.reusable_layout_read_calls += requests.len();
                work.reusable_layout_read_batches += usize::from(!requests.is_empty());
                let layouts = if requests.is_empty() {
                    prepared.iter().map(|_| Vec::new()).collect()
                } else {
                    reuse.read_layouts(&requests)?
                };
                let overlap = PreparationBatchOverlap {
                    prepared_records: prepared.len(),
                    layout_roots: layouts.iter().filter(|r| !r.is_empty()).count(),
                    ..Default::default()
                };
                if overlap.total() > work.largest_semantic_overlap.total() {
                    work.largest_semantic_overlap = overlap;
                }
                for (mut frame, layouts) in prepared.into_iter().zip(layouts) {
                    let aliases = by_record
                        .get(&frame.selection.root)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]);
                    frame.lexical = atlas_index::project_lexical_units(&frame.selection, aliases);
                    for unit in &frame.lexical {
                        spool.lexical.push(unit)?;
                    }
                    frame
                        .selection
                        .identity_optional
                        .extend(aliases.iter().cloned());
                    if let Some(tokenizer) = &tokenizer {
                        reused_sections += crate::index_build_input::semantic_units(
                            &frame.selection,
                            tokenizer,
                            &mut |attribution, input| {
                                native_inputs
                                    .push(&AttributedNativeInput {
                                        input: input.into(),
                                        attribution,
                                    })
                                    .map_err(index)?;
                                document_units += 1;
                                Ok(())
                            },
                            &mut context_shortened,
                            &layouts,
                        )
                        .map_err(|e| atlas_index::IndexError::Invalid(e.to_string()))?;
                    }
                    reference_build
                        .observe_record(&frame.source.record)
                        .map_err(|error| atlas_index::IndexError::Invalid(error.to_string()))?;
                    spool.push_record(frame)?;
                    prepared_records += 1;
                    record_progress.advance(prepared_records);
                }
                Ok(())
            };
        let admitted_reads = drain_batches(
            manifest,
            admitted_reader,
            admitted_offsets,
            active,
            consume_batch,
        )?;
        for key in &access.unbound_selectors {
            tracing::warn!(target:"atlas_build_diagnostic",stage="feat_access",record=%key,"Unbound selector restriction. Skipping multiclass pool");
        }
        let (routes, missing_owners, unavailable) = access
            .routes()
            .map_err(atlas_index::IndexError::from)
            .map_err(index)?;
        tracing::info!(target: "atlas_build_diagnostic", stage="feat_access", rows=routes.len(), missing_owners, unavailable, "Prepared exact access paths");
        for route in routes {
            spool.feat_access.push(&route).map_err(index)?;
        }
        if verify_companions {
            for (capability, catalog) in companions {
                catalog.validate(&companion_evidence).map_err(|error| {
                    index(atlas_index::IndexError::Invalid(format!(
                        "{capability:?}: {error}"
                    )))
                })?;
            }
        }

        work.admitted_record_reads = admitted_reads;

        Ok(RecordOutput {
            native_inputs,
            context_shortened,
            reused_sections,
            document_units,
        })
    }
}

fn count_prepared(
    report: &mut SourceEnrichmentReport,
    record: &SourceBackedRecord,
    content: &[SourceContentOutcome],
    relationships: usize,
) {
    report.owned_nodes += source_owned_document_count(record);
    report.relationships += relationships;
    for outcome in content {
        let state = match &outcome.status {
            SourceContentStatus::Prepared(p) => {
                report.references += p.references.len();
                for d in &p.diagnostics {
                    *report
                        .content_diagnostics
                        .entry(format!("{:?}", d.code))
                        .or_default() += 1;
                }
                "prepared"
            }
            SourceContentStatus::FormatUnavailable { .. } => "format_unavailable",
            SourceContentStatus::UnsupportedFormat { .. } => "unsupported_format",
            SourceContentStatus::PreparationFailed { .. } => "preparation_failed",
        };
        *report.content_outcomes.entry(state.into()).or_default() += 1;
    }
}

fn drain_batches(
    manifest: &crate::source::ParsedManifest,
    mut admitted_reader: BuildFrameCursor<AdmittedFrame>,
    admitted_offsets: Vec<Vec<BuildFrameOffset>>,
    active: BTreeSet<RecordKey>,
    mut consume_batch: impl FnMut(&mut Vec<AdmittedFrame>) -> Result<(), atlas_index::IndexError>,
) -> Result<usize, IngestError> {
    let mut batch = Vec::with_capacity(PREPARATION_REUSE_BATCH);
    let mut admitted_reads = 0;
    for (position, offsets) in admitted_offsets.into_iter().enumerate() {
        let pack = &manifest.manifest.packs[position];
        for offset in offsets {
            let frame = admitted_reader.read_at(offset).map_err(index)?;
            admitted_reads += 1;
            if frame.pack != pack.name || frame.label != pack.label {
                return Err(index(atlas_index::IndexError::Invalid(
                    "admitted pack binding differs".into(),
                )));
            }
            if !active.contains(&frame.key) {
                continue;
            }
            batch.push(frame);
            if batch.len() == PREPARATION_REUSE_BATCH {
                consume_batch(&mut batch).map_err(index)?;
            }
        }
    }
    consume_batch(&mut batch).map_err(index)?;
    Ok(admitted_reads)
}
