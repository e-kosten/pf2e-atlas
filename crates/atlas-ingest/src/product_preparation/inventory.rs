//! Resolve identities only after all declarations have been observed. This
//! excludes every duplicate before contributing names, aliases or progression.
use super::{AdmittedFrame, Preparation, index, prepare_content};
use crate::{IngestError, SourceEnrichmentReport};
use atlas_domain::RecordKey;
use atlas_index::{
    BuildFrameCursor, BuildFrameOffset, IndexBuildPack, PublicationSpool,
    SourceArtifactBuildContext, SourceExcludedInput,
};
use atlas_record::progression::{ProgressionCandidate, ProgressionIndex};
use atlas_record::source_record::{SourceReferenceContribution, SourceReferenceIndex};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Observations {
    pub envelopes: Vec<Vec<Envelope>>,
    pub id_counts: BTreeMap<(String, String), usize>,
    pub excluded: Vec<SourceExcludedInput>,
}

pub(super) struct Envelope {
    pub key: Option<RecordKey>,
    pub pack: String,
    pub kind: String,
    pub path: String,
    pub names: Vec<String>,
    pub reason: Option<String>,
    pub partial: bool,
    pub contribution: Option<SourceReferenceContribution>,
    pub labels: BTreeMap<String, String>,
    pub alias_name: Option<String>,
    pub family: Option<String>,
    pub journal: Option<BuildFrameOffset>,
    pub progression: Option<ProgressionCandidate>,
}

pub(super) struct Resolved {
    pub resolver: SourceReferenceIndex,
    pub progression_index: ProgressionIndex,
    pub active: BTreeSet<RecordKey>,
    pub aliases: AliasSources,
}

pub(super) struct AliasSources {
    names: BTreeMap<RecordKey, String>,
    families: BTreeMap<RecordKey, Option<String>>,
    journals: Vec<(RecordKey, BuildFrameOffset)>,
}

impl Observations {
    pub(super) fn resolve(
        self,
        packs: &[IndexBuildPack],
        context: &mut SourceArtifactBuildContext,
        report: &mut SourceEnrichmentReport,
    ) -> Result<Resolved, IngestError> {
        let Self {
            envelopes,
            id_counts,
            mut excluded,
        } = self;
        tracing::info!(target: "atlas_progress", phase = "resolve_reference_links", "Resolving reference links and aliases");
        let mut resolver = SourceReferenceIndex::default();
        let mut progression_index = ProgressionIndex::new()
            .map_err(|error| index(atlas_index::IndexError::Invalid(error.to_owned())))?;
        let mut active = BTreeSet::new();
        let mut names = BTreeMap::new();
        let mut families = BTreeMap::new();
        let mut journals = Vec::new();
        let mut partial_records = 0usize;
        for mut observation in envelopes.into_iter().flatten() {
            if let Some(key) = &observation.key
                && id_counts
                    .get(&(key.pack().as_str().to_owned(), key.id().as_str().to_owned()))
                    .copied()
                    .unwrap_or(0)
                    > 1
            {
                observation.reason = Some("DuplicateId".into());
            }
            if observation.reason.is_none() {
                if let Some(key) = observation.key {
                    if let Some(name) = observation.alias_name {
                        names.insert(key.clone(), name);
                    }
                    families.insert(key.clone(), observation.family);
                    if let Some(offset) = observation.journal {
                        journals.push((key.clone(), offset));
                    }
                    active.insert(key);
                    report.addressed_documents += 1;
                    partial_records += usize::from(observation.partial);
                    context.used_trait_labels.extend(observation.labels);
                }
                if let Some(contribution) = observation.contribution {
                    resolver.extend_contribution(contribution);
                }
                if let Some(candidate) = observation.progression {
                    progression_index.insert_candidate(candidate);
                }
            } else {
                for name in observation.names {
                    resolver.exclude_root_name(&observation.pack, &observation.kind, &name);
                    if observation.kind == "Item"
                        && atlas_index::reference_pack_applies(
                            context.reference_preparation.as_ref(),
                            "pf2e",
                            &observation.pack,
                        )
                    {
                        progression_index.exclude_name(&observation.pack, &name);
                    }
                }
                let reason = observation
                    .reason
                    .unwrap_or_else(|| "UnsupportedRoot".into());
                *report
                    .identity_unavailable
                    .entry(reason.clone())
                    .or_default() += 1;
                excluded.push(atlas_index::SourceExcludedInput {
                    pack: observation.pack,
                    path: observation.path,
                    reason,
                });
            }
        }
        if report.discovered_files > 0 && report.addressed_documents == 0 {
            return Err(IngestError::NoRecordsLoaded);
        }
        let order = packs
            .iter()
            .enumerate()
            .map(|(i, p)| (p.pack_id.as_str(), i))
            .collect::<BTreeMap<_, _>>();
        excluded.sort_by(|a, b| {
            (
                order.get(a.pack.as_str()),
                !a.reason.starts_with("Parse:"),
                &a.path,
            )
                .cmp(&(
                    order.get(b.pack.as_str()),
                    !b.reason.starts_with("Parse:"),
                    &b.path,
                ))
        });
        context.admission = Some(atlas_index::SourceAdmissionSummary {
            discovered_files: report.discovered_files,
            admitted_records: report.addressed_documents,
            partial_records,
            quarantined_files: report.quarantined_files,
            excluded_documents: report.retained_documents - report.addressed_documents,
            exclusions: excluded,
        });

        Ok(Resolved {
            resolver,
            progression_index,
            active,
            aliases: AliasSources {
                names,
                families,
                journals,
            },
        })
    }
}

impl AliasSources {
    /// Alias journals need the complete resolver but ordinary roots need aliases
    /// before lexical/identity selection. Read only those journals here, one rich
    /// record at a time; their content is deliberately prepared again in the final
    /// slice. Shared search selection still runs exactly once per active root.

    pub(super) fn prepare(
        self,
        preparation: &mut Preparation<'_>,
        resolver: &SourceReferenceIndex,
        admitted_reader: &mut BuildFrameCursor<AdmittedFrame>,
        spool: &mut PublicationSpool,
    ) -> Result<BTreeMap<RecordKey, Vec<String>>, IngestError> {
        let Self {
            names,
            families,
            journals,
        } = self;
        let capture = preparation.inputs.source();
        let options = preparation.inputs.options();
        let work = &mut preparation.work;
        let audience = spool.context().audience;
        let (aliases, pairs, contexts) = crate::source_aliases::extract_prepared_aliases(
            &names,
            &families,
            &mut |visitor| {
                for (key, offset) in &journals {
                    let mut frame = admitted_reader.read_at(*offset).map_err(index)?;
                    if &frame.key != key {
                        return Err(index(atlas_index::IndexError::Invalid(
                            "journal frame identity differs".into(),
                        )));
                    }
                    let content = prepare_content(
                        &mut frame,
                        preparation.catalog,
                        resolver,
                        &preparation.preparation_hash,
                        audience,
                    )
                    .map_err(index)?;
                    work.alias_journal_reads += 1;
                    work.alias_journal_fresh_preparations += usize::from(!content.reused);
                    work.alias_journal_reused_preparations += usize::from(content.reused);
                    visitor(&content.record, &content.content)?;
                }
                Ok(())
            },
            &options.source_root,
            capture,
        )?;
        let mut by_record = BTreeMap::<RecordKey, Vec<String>>::new();
        for alias in aliases {
            by_record
                .entry(alias.record.clone())
                .or_default()
                .push(alias.alias.clone());
            spool.aliases.push(&alias).map_err(index)?;
        }
        for context in contexts {
            spool.remaster_context.push(&context).map_err(index)?;
        }
        for pair in pairs {
            spool.remaster_pairs.push(&pair).map_err(index)?;
        }

        Ok(by_record)
    }
}
