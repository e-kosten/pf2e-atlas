//! One verified read per physical file. Repeated declarations share those bytes,
//! but retain distinct admission contexts and manifest-ordered offsets.
use super::{
    AdmittedFrame, PREPARATION_REUSE_BATCH, Preparation, PreparationBatchOverlap,
    PreparationProgress, PreviousPreparation, index,
    inventory::{Envelope, Observations},
};
use crate::IngestError;
use atlas_domain::RecordKey;
use atlas_foundry_model::{
    FoundryDocumentSource, SourceAdmission, SourceContext, SourceValue, admit_document_source,
};
use atlas_index::{
    BuildFrameOffset, BuildFrameStream, IndexBuildPack, ReferenceReuseReader,
    SourceArtifactBuildContext, SourceArtifactDiagnostic,
};
use atlas_record::progression::ProgressionCandidate;
use atlas_record::source_record::{
    SourceBackedRecord, SourceNodeView, SourceReferenceIndex, source_record_key,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Admission {
    pub admitted: BuildFrameStream<AdmittedFrame>,
    pub admitted_offsets: Vec<Vec<BuildFrameOffset>>,
    pub observations: Observations,
}

impl Preparation<'_> {
    pub(super) fn admit(
        &mut self,
        context: &SourceArtifactBuildContext,
        packs: &[IndexBuildPack],
    ) -> Result<Admission, IngestError> {
        let options = self.inputs.options();
        let capture = self.inputs.source();
        let reuse = self.reuse;
        let work = &mut self.work;
        let report = &mut self.report;
        let reuse_preparation = reuse
            .preparation_matches(&self.preparation_hash)
            .map_err(index)?;
        let identities = reuse.identities().map_err(index)?;
        let mut bindings = BTreeMap::<std::path::PathBuf, Vec<usize>>::new();
        let mut admitted =
            BuildFrameStream::<AdmittedFrame>::new_in(self.scratch).map_err(index)?;
        let mut admitted_offsets = (0..packs.len()).map(|_| Vec::new()).collect::<Vec<_>>();
        let mut envelopes = (0..packs.len()).map(|_| Vec::new()).collect::<Vec<_>>();
        for (position, pack) in packs.iter().enumerate() {
            for path in capture.paths(&capture.pack(&pack.declared_path).0) {
                if path.extension().is_some_and(|s| s == "json")
                    && path.file_name().is_none_or(|s| s != "_folders.json")
                {
                    bindings.entry(path).or_default().push(position);
                }
            }
        }
        let bindings = bindings.into_iter().collect::<Vec<_>>();
        let mut file_progress = PreparationProgress::start(
            "admit_reference_source",
            "Reading source files",
            "files",
            bindings.len(),
        );
        let mut id_counts = BTreeMap::new();
        let mut excluded = Vec::new();
        for bindings in bindings.chunks(PREPARATION_REUSE_BATCH) {
            let mut owned = Vec::with_capacity(bindings.len());
            for (path, positions) in bindings {
                let path_relative =
                    crate::source::discovery::relative_source_path(&options.source_root, path);
                let source = capture.read_verified(path)?;
                work.captured_document_reads += 1;
                work.largest_source_bytes = work.largest_source_bytes.max(source.bytes.len());
                owned.push((path_relative, source.bytes, source.sha256, positions));
            }
            tracing::trace!(target:"atlas_build_diagnostic",stage="captured_document_batch",source_files=owned.len(),"Owned checked document batch");
            work.largest_admission_batch_source_bytes = work
                .largest_admission_batch_source_bytes
                .max(owned.iter().map(|(_, bytes, _, _)| bytes.len()).sum());
            let positions = owned
                .iter()
                .flat_map(|(_, _, _, positions)| positions.iter().copied())
                .collect::<BTreeSet<_>>();
            for position in positions {
                let pack = &packs[position];
                let captured = owned
                    .iter()
                    .filter(|(_, _, _, positions)| positions.contains(&position))
                    .map(|(path, bytes, hash, _)| {
                        let previous = identities
                            .get(&(pack.pack_id.clone(), path.clone()))
                            .filter(|old| {
                                old.content_hash == *hash && old.document_kind == pack.document_kind
                            })
                            .map(|old| old.key.clone());
                        (path.clone(), bytes.as_slice(), hash.clone(), previous)
                    })
                    .collect::<Vec<_>>();
                report.discovered_files += captured.len();
                let requests = captured
                    .iter()
                    .filter_map(|(_, _, _, key)| key.as_ref())
                    .collect::<Vec<_>>();
                work.reusable_record_read_calls += requests.len();
                work.reusable_record_read_batches += usize::from(!requests.is_empty());
                let previous = previous_batch(reuse, &requests, reuse_preparation)?;
                let overlap = PreparationBatchOverlap {
                    raw_sources: owned.len(),
                    retained_records: previous.iter().filter(|p| p.is_some()).count(),
                    ..Default::default()
                };
                if overlap.total() > work.largest_admission_overlap.total() {
                    work.largest_admission_overlap = overlap;
                }
                let mut previous = previous.into_iter();
                for (path_relative, bytes, hash, previous_key) in captured {
                    let previous = if previous_key.is_some() {
                        previous.next().flatten()
                    } else {
                        None
                    };
                    let AdmittedDocument {
                        admission,
                        reused,
                        previous_preparation,
                    } = match admit_document(pack, &path_relative, bytes, previous) {
                        Ok(value) => value,
                        Err(error) => {
                            report.quarantined_files += 1;
                            excluded.push(atlas_index::SourceExcludedInput {
                                pack: pack.pack_id.clone(),
                                path: path_relative,
                                reason: format!("Parse: {error}"),
                            });
                            continue;
                        }
                    };
                    report.retained_documents += 1;
                    report.reused_admissions += usize::from(reused);
                    report.admission_diagnostics += admission.diagnostics.len();
                    let (raw_ids, names) = envelope(&admission.raw);
                    for id in &raw_ids {
                        *id_counts
                            .entry((pack.pack_id.clone(), id.clone()))
                            .or_insert(0usize) += 1;
                    }
                    let partial = !admission.diagnostics.is_empty();
                    let mut observation = Envelope {
                        key: None,
                        pack: pack.pack_id.clone(),
                        kind: pack.document_kind.clone(),
                        path: path_relative.clone(),
                        names,
                        reason: None,
                        partial,
                        contribution: None,
                        labels: BTreeMap::new(),
                        alias_name: None,
                        family: None,
                        journal: None,
                        progression: None,
                    };
                    if let Some(source) = admission.model {
                        report.typed_documents += 1;
                        report.partial_documents += usize::from(partial);
                        match source_record_key(&pack.pack_id, &source) {
                            Ok(key) => {
                                let record = SourceBackedRecord::new(&pack.pack_id, source)
                                    .map_err(|e| {
                                        IngestError::SourceSelectionFailed(format!(
                                            "{:?}",
                                            e.reason
                                        ))
                                    })?;
                                observation.labels =
                                    crate::source::localization::record_trait_labels(
                                        &record,
                                        self.catalog,
                                    );
                                observation.contribution =
                                    Some(SourceReferenceIndex::contribution(&key, record.source()));
                                observation.key = Some(key.clone());
                                let snapshot = atlas_foundry_model::encode_snapshot(
                                    record.source(),
                                )
                                .map_err(|e| IngestError::SourceSelectionFailed(e.to_string()))?;
                                let snapshot = String::from_utf8(snapshot).map_err(|e| {
                                    IngestError::SourceSelectionFailed(e.to_string())
                                })?;
                                let node = SourceNodeView::from(record.source());
                                if node.document_kind() != "Macro" {
                                    observation.alias_name = node.name().value().cloned();
                                }
                                observation.family = node.source_type().value().map(str::to_owned);
                                if atlas_index::reference_pack_applies(
                                    context.reference_preparation.as_ref(),
                                    "pf2e",
                                    &pack.pack_id,
                                ) {
                                    observation.progression =
                                        ProgressionCandidate::from_record(&record, &path_relative);
                                }
                                let journal = node.document_kind() == "JournalEntry"
                                    && node
                                        .name()
                                        .value()
                                        .is_some_and(|name| name == "Remaster Changes");
                                let offset = admitted
                                    .push_indexed(&AdmittedFrame {
                                        key,
                                        pack: pack.pack_id.clone(),
                                        label: pack.label.clone(),
                                        path: path_relative,
                                        hash,
                                        snapshot,
                                        diagnostics: admission.diagnostics,
                                        previous: previous_preparation,
                                    })
                                    .map_err(index)?;
                                admitted_offsets[position].push(offset);
                                observation.journal = journal.then_some(offset);
                            }
                            Err(error) => observation.reason = Some(format!("{error:?}")),
                        }
                    } else {
                        report.raw_only_documents += 1;
                        observation.reason = Some("UnsupportedRoot".into());
                    }
                    envelopes[position].push(observation);
                }
            }
            file_progress.advance(work.captured_document_reads);
        }

        Ok(Admission {
            admitted,
            admitted_offsets,
            observations: Observations {
                envelopes,
                id_counts,
                excluded,
            },
        })
    }
}

fn envelope(raw: &SourceValue) -> (Vec<String>, Vec<String>) {
    let SourceValue::Object(raw) = raw else {
        return (Vec::new(), Vec::new());
    };
    let ids = raw
        .fields()
        .iter()
        .filter_map(|(name, value)| match (name.as_str(), value) {
            ("_id", SourceValue::String(value)) => Some(value.clone()),
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let names = raw
        .fields()
        .iter()
        .filter_map(|(name, value)| match (name.as_str(), value) {
            ("name", SourceValue::String(value)) => Some(value.clone()),
            _ => None,
        })
        .collect();
    (ids, names)
}

struct Retained {
    record: SourceBackedRecord,
    diagnostics: Vec<SourceArtifactDiagnostic>,
    preparation: Option<PreviousPreparation>,
}

fn previous_batch(
    reuse: &ReferenceReuseReader,
    requests: &[&RecordKey],
    reuse_preparation: bool,
) -> Result<Vec<Option<Retained>>, IngestError> {
    // When the preparation context differs, don't read any prepared payloads.
    if !reuse_preparation {
        return Ok(reuse
            .read_admissions(requests)
            .map_err(index)?
            .into_iter()
            .map(|old| {
                old.map(|old| Retained {
                    record: old.record,
                    diagnostics: old.diagnostics,
                    preparation: None,
                })
            })
            .collect());
    }
    Ok(reuse
        .read_records(requests)
        .map_err(index)?
        .into_iter()
        .map(|old| {
            old.map(|old| Retained {
                record: old.record,
                diagnostics: old.diagnostics,
                preparation: Some(PreviousPreparation {
                    hash: old.preparation_context_hash,
                    content: old.content,
                    relationships: old.relationships,
                }),
            })
        })
        .collect())
}

struct AdmittedDocument {
    admission: SourceAdmission<FoundryDocumentSource>,
    reused: bool,
    previous_preparation: Option<PreviousPreparation>,
}

fn admit_document(
    pack: &IndexBuildPack,
    path: &str,
    bytes: &[u8],
    previous: Option<Retained>,
) -> Result<AdmittedDocument, String> {
    if let Some(old) = previous.filter(|old| {
        old.diagnostics
            .iter()
            .all(|d| d.source_diagnostic.is_some())
    }) {
        return Ok(AdmittedDocument {
            admission: SourceAdmission {
                raw: atlas_foundry_model::parse_source_value(bytes)
                    .map_err(|error| error.to_string())?,
                model: Some(old.record.into_source()),
                diagnostics: old
                    .diagnostics
                    .into_iter()
                    .filter_map(|d| d.source_diagnostic)
                    .collect(),
            },
            reused: true,
            previous_preparation: old.preparation,
        });
    }
    let admission = admit_document_source(
        &pack.document_kind,
        SourceContext::new(format!("{}:{path}", pack.pack_id), path, "$"),
        bytes,
    )
    .map_err(|error| error.to_string())?;
    Ok(AdmittedDocument {
        admission,
        reused: false,
        previous_preparation: None,
    })
}
