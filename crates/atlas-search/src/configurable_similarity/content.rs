//! Configured content comparisons keep the complete candidate union for recall
//! diagnostics. Only the requested page needs fully hydrated witnesses.
use super::{
    CANDIDATE_WINDOW, CandidateWorkBudget, CheckedSimilaritySource, ConfigurableSimilarRequest,
    ConfigurableSimilarResult, EvidenceIndices, MAX_CANDIDATE_UNITS, MAX_SEED_UNITS,
    PendingEvidence, SimilarityCandidateParts, SimilarityComparisonKey, SimilarityDiagnostics,
    SimilarityEvidence, group_units, prepare_similarity_evidence, selected_components,
};
use crate::{
    AtlasRetrievalService, SearchError, SearchErrorKind, TextSearchResult,
    similarity_scoring::Part, text::RankedRoot,
};
use atlas_domain::{
    CORE_SECTIONS_RECIPE, RecordKey, SIMILARITY_COMPONENT_RECIPE, SIMILARITY_RECIPE,
    SearchContentScope, SearchProfileId, SimilarityOptions, SimilarityPartSelector,
    SimilarityParts, SimilaritySourceSections,
};
use atlas_index::SourceSimilarityUnit;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::Instant,
};

struct SelectedSeed {
    units: Vec<SourceSimilarityUnit>,
    selectors: BTreeSet<SimilarityPartSelector>,
    candidate_identity: bool,
}

// Parts reference the selected units, and evidence indices reference those
// parts. These bindings stay valid for the whole comparison.
struct Comparison<'a> {
    request: &'a ConfigurableSimilarRequest<'a>,
    profile: &'a SearchProfileId,
    seed_units: &'a [SourceSimilarityUnit],
    seed_parts: &'a [Part<'a>],
    evidence_indices: Option<EvidenceIndices<'a>>,
    mode: SimilarityCandidateParts,
    candidate_identity: bool,
}

struct CandidateQuery {
    vector: Vec<f32>,
    role: Option<SimilarityComparisonKey>,
}

struct RankedContent {
    roots: Vec<RankedRoot>,
    pending: BTreeMap<RecordKey, PendingEvidence>,
    defer_average_pairs: bool,
}

struct ContentPage {
    results: TextSearchResult,
    evidence: Vec<(RecordKey, SimilarityEvidence)>,
}

impl AtlasRetrievalService {
    pub(super) fn compare_content<const REUSE: bool>(
        &self,
        request: &ConfigurableSimilarRequest<'_>,
        source: CheckedSimilaritySource,
        profile: &SearchProfileId,
        source_sections: SimilaritySourceSections,
        started: Instant,
    ) -> Result<ConfigurableSimilarResult, SearchError> {
        let CheckedSimilaritySource {
            record: seed,
            embedded_source,
        } = source;
        let inventory = self.index.similarity_parts(request.seed, Some(profile))?;
        let SelectedSeed {
            units: seed_units,
            selectors: selected,
            candidate_identity,
        } = self.select_content_seed(request, profile, &seed.key, &inventory, source_sections)?;
        let seed_parts = crate::similarity_scoring::parts(&seed_units)?;
        let comparison = Comparison {
            request,
            profile,
            seed_units: &seed_units,
            seed_parts: &seed_parts,
            evidence_indices: request
                .result_detail
                .includes_evidence()
                .then(|| EvidenceIndices::from_seed(&seed_parts, &seed_units)),
            mode: request.options.candidate_parts(),
            candidate_identity,
        };
        let mut diagnostics = SimilarityDiagnostics {
            seed_units: seed_units.len(),
            ..Default::default()
        };

        let keys =
            self.content_candidates::<REUSE>(&comparison, &seed.key, started, &mut diagnostics)?;
        let ranking = self.rank_content(&comparison, &keys, &mut diagnostics)?;
        let ContentPage { results, evidence } =
            self.content_page(&comparison, ranking, &mut diagnostics)?;
        diagnostics.timings.total_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
        Ok(ConfigurableSimilarResult {
            embedded_source,
            seed,
            results,
            evidence,
            effective: request.options.clone(),
            source_sections: Some(source_sections),
            content_scope: request.content_scope,
            candidate_identity,
            core_recipe: (source_sections == SimilaritySourceSections::Core
                || candidate_identity
                || request.content_scope == SearchContentScope::Core)
                .then(|| CORE_SECTIONS_RECIPE.into()),
            resolved_selectors: selected.into_iter().collect(),
            core: inventory
                .core
                .filter(|_| source_sections == SimilaritySourceSections::Core),
            recipe: if source_sections == SimilaritySourceSections::Core
                || candidate_identity
                || request.content_scope == SearchContentScope::Core
            {
                SIMILARITY_COMPONENT_RECIPE
            } else {
                SIMILARITY_RECIPE
            }
            .into(),
            role_recipe: inventory.role_recipe,
            diagnostics,
            candidate_keys: Some(keys),
        })
    }

    fn select_content_seed(
        &self,
        request: &ConfigurableSimilarRequest<'_>,
        profile: &SearchProfileId,
        seed: &RecordKey,
        inventory: &SimilarityParts,
        source_sections: SimilaritySourceSections,
    ) -> Result<SelectedSeed, SearchError> {
        let selected = selected_components(inventory, request.options, source_sections)?;
        if inventory
            .parts
            .iter()
            .any(|component| selected.contains(component.selector()) && !component.has_vectors())
        {
            return Err(SearchError::vector_readiness_required(
                "a selected comparison component has no stored vectors; refresh the sections inventory or update the reference workspace",
            ));
        }
        // Every selected component above has at least one vector. Reject oversized
        // inventories before binding their complete selector list in SQLite.
        if selected.len() > MAX_SEED_UNITS {
            return Err(SearchError::similarity_source_limit(MAX_SEED_UNITS));
        }
        let source_identity = inventory
            .parts
            .iter()
            .any(|component| component.is_identity() && selected.contains(component.selector()));
        let candidate_identity =
            source_identity || request.content_scope == SearchContentScope::Core;
        let mut seed_units = self
            .index
            .selected_similarity_units(
                profile,
                std::slice::from_ref(seed),
                Some(&selected.iter().cloned().collect::<Vec<_>>()),
                SearchContentScope::All,
                source_identity,
                MAX_SEED_UNITS,
            )
            .map_err(SearchError::similarity_source_read)?;
        seed_units.retain(|unit| selected.contains(unit.component.selector()));
        if selected.iter().any(|selector| {
            !seed_units
                .iter()
                .any(|unit| unit.component.selector() == selector)
        }) {
            return Err(SearchError::vector_readiness_required(
                "a selected comparison part has no stored vectors; refresh the parts inventory or update the reference workspace",
            ));
        }
        if seed_units.is_empty() {
            return Err(SearchError::new(
                SearchErrorKind::SimilarityNoContent,
                "This document has no indexed text to compare.",
            ));
        }

        Ok(SelectedSeed {
            units: seed_units,
            selectors: selected,
            candidate_identity,
        })
    }

    fn content_candidates<const REUSE: bool>(
        &self,
        comparison: &Comparison<'_>,
        seed: &RecordKey,
        started: Instant,
        diagnostics: &mut SimilarityDiagnostics,
    ) -> Result<Vec<RecordKey>, SearchError> {
        let request = comparison.request;
        let predicate = self.predicate(request.filter)?;
        let queries = comparison.queries()?;
        diagnostics.timings.seed_preparation_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
        let generation_started = std::time::Instant::now();
        // Every query comes from a bounded seed unit or one nonempty role/group
        // of those units. Thus queries <= 2*128 and their complete 256-hit union
        // contains at most 65,536 roots, before the actual-work budgets below.
        debug_assert!(queries.len() <= comparison.seed_units.len() * 2);
        let mut keys = BTreeSet::new();
        let mut candidate_operation = REUSE.then(|| self.index.configured_similarity_candidates());
        for CandidateQuery { vector, role } in queries {
            request.check()?;
            let input = atlas_index::SourceSimilarityCandidateRequest {
                profile: comparison.profile,
                vector: &vector,
                query: &predicate,
                keys: request.scope.keys(),
                exclude: Some(seed),
                comparison_key: role,
                content_scope: request.content_scope,
                include_identity: comparison.candidate_identity,
                limit: CANDIDATE_WINDOW,
            };
            let hits = match candidate_operation.as_mut() {
                Some(operation) => {
                    operation.candidates::<SearchError>(input, || request.check())?
                }
                None => self.index.similarity_candidates(input)?,
            };
            for hit in hits {
                keys.insert(hit.location.record);
            }
            diagnostics.knn_queries += 1;
        }
        #[cfg(feature = "read-metrics")]
        {
            diagnostics.eligibility = candidate_operation
                .as_ref()
                .map(|operation| operation.stats());
        }
        drop(candidate_operation);
        diagnostics.timings.candidate_generation_ms =
            Some(generation_started.elapsed().as_secs_f64() * 1000.0);

        Ok(keys.into_iter().collect())
    }

    fn rank_content(
        &self,
        comparison: &Comparison<'_>,
        keys: &[RecordKey],
        diagnostics: &mut SimilarityDiagnostics,
    ) -> Result<RankedContent, SearchError> {
        let request = comparison.request;
        let seed_parts = comparison.seed_parts;
        diagnostics.timings.vector_read_ms = Some(0.0);
        diagnostics.timings.scoring_ms = Some(0.0);
        let mut roots = Vec::new();
        let mut pending = BTreeMap::new();
        // Centroid ranking needs no representative pair. Recover one for each
        // displayed root once sorting and pagination have selected the page.
        let defer_average_pairs = request.result_detail
            == atlas_domain::SearchResultDetail::Compact
            && matches!(request.options, SimilarityOptions::ContentAverage { .. });
        let mut budget = CandidateWorkBudget::default();
        for batch in keys.chunks(128) {
            request.check()?;
            let remaining = budget.remaining_vectors()?;
            let reading_started = std::time::Instant::now();
            let units = self.index.similarity_units(
                comparison.profile,
                batch,
                request.content_scope,
                comparison.candidate_identity,
                remaining,
            )?;
            *diagnostics.timings.vector_read_ms.get_or_insert(0.0) +=
                reading_started.elapsed().as_secs_f64() * 1000.0;
            let scoring_started = std::time::Instant::now();
            budget.include(
                units.len(),
                comparison.seed_units.len(),
                seed_parts.len(),
                batch.len(),
                matches!(request.options, SimilarityOptions::Passages { .. }),
            )?;
            diagnostics.candidate_vectors = budget.vectors;
            for (key, units) in group_units(units) {
                request.check()?;
                let candidate_parts = crate::similarity_scoring::parts(&units)?;
                let score = match request.options {
                    SimilarityOptions::Passages { decay, .. } => {
                        Some(crate::similarity_scoring::passages(
                            seed_parts,
                            &candidate_parts,
                            comparison.mode,
                            *decay,
                            request.result_detail,
                            request.cancelled,
                        )?)
                    }
                    SimilarityOptions::ContentAverage { .. } => {
                        crate::similarity_scoring::content_average(
                            seed_parts,
                            &candidate_parts,
                            comparison.mode,
                            if defer_average_pairs {
                                atlas_domain::SearchResultDetail::Records
                            } else {
                                request.result_detail
                            },
                            request.cancelled,
                        )?
                    }
                    SimilarityOptions::Baseline {} => None,
                };
                let Some(score) = score else {
                    diagnostics.undefined_candidate_centroids += 1;
                    continue;
                };
                diagnostics.pairwise_comparisons += score.comparisons;
                diagnostics.undefined_candidate_centroids += score.undefined_centroids;
                if score.score <= 0.0 || score.comparable_parts == 0 {
                    continue;
                }
                roots.push(crate::text::RankedRoot {
                    key: key.clone(),
                    lexical_rank: None,
                    similarity: Some(score.score),
                    score: score.score,
                    tier: 3,
                    // Page selection needs ranks/summaries only. Recover seed and
                    // candidate witnesses together once the page is known.
                    witnesses: vec![],
                });
                if let Some(indices) = &comparison.evidence_indices
                    && !defer_average_pairs
                {
                    pending.insert(key, indices.pending(score, seed_parts.len())?);
                }
            }
            *diagnostics.timings.scoring_ms.get_or_insert(0.0) +=
                scoring_started.elapsed().as_secs_f64() * 1000.0;
        }
        roots.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.key.cmp(&b.key)));

        Ok(RankedContent {
            roots,
            pending,
            defer_average_pairs,
        })
    }

    fn content_page(
        &self,
        comparison: &Comparison<'_>,
        ranking: RankedContent,
        diagnostics: &mut SimilarityDiagnostics,
    ) -> Result<ContentPage, SearchError> {
        let RankedContent {
            roots,
            mut pending,
            defer_average_pairs,
        } = ranking;
        let request = comparison.request;
        let seed_parts = comparison.seed_parts;
        request.check()?;
        let hydration_started = std::time::Instant::now();
        let mut results = self.finish_results(
            comparison.profile,
            roots,
            request.page,
            Some(CANDIDATE_WINDOW),
            request.sort.clone(),
            request.result_detail,
        )?;
        let mut evidence = Vec::new();
        if let Some(indices) = &comparison.evidence_indices {
            if defer_average_pairs && !results.records.is_empty() {
                let keys = results
                    .records
                    .iter()
                    .map(|row| row.record.key.clone())
                    .collect::<Vec<_>>();
                let units = self.index.similarity_units(
                    comparison.profile,
                    &keys,
                    request.content_scope,
                    comparison.candidate_identity,
                    MAX_CANDIDATE_UNITS,
                )?;
                for (key, units) in group_units(units) {
                    request.check()?;
                    let candidate_parts = crate::similarity_scoring::parts(&units)?;
                    let score = crate::similarity_scoring::content_average(
                        seed_parts,
                        &candidate_parts,
                        comparison.mode,
                        request.result_detail,
                        request.cancelled,
                    )?
                    .ok_or_else(|| {
                        SearchError::artifact_contract_violation(
                            "ranked content average unavailable in the same snapshot",
                        )
                    })?;
                    diagnostics.pairwise_comparisons += score.comparisons;
                    pending.insert(key, indices.pending(score, seed_parts.len())?);
                }
            }
            for record in &results.records {
                request.check()?;
                if let Some(pending) = pending.remove(&record.record.key) {
                    evidence.push((
                        record.record.key.clone(),
                        prepare_similarity_evidence(pending, seed_parts, comparison.seed_units)?,
                    ));
                }
            }
            let mut witnesses = evidence
                .iter_mut()
                .flat_map(|(_, evidence)| {
                    evidence.pairs.iter_mut().flat_map(|pair| {
                        pair.seed
                            .iter_mut()
                            .chain(std::iter::once(&mut pair.candidate))
                    })
                })
                .collect::<Vec<_>>();
            self.hydrate_similarity_witnesses(&mut witnesses, request)?;
            // Compact consumers read the candidate from its representative pair.
            if request.result_detail == atlas_domain::SearchResultDetail::Evidence {
                for (key, evidence) in &evidence {
                    if let Some(record) = results
                        .records
                        .iter_mut()
                        .find(|record| &record.record.key == key)
                    {
                        record.matches = evidence
                            .pairs
                            .iter()
                            .map(|pair| pair.candidate.clone())
                            .collect();
                    }
                }
            }
        }
        diagnostics.timings.evidence_hydration_ms =
            Some(hydration_started.elapsed().as_secs_f64() * 1000.0);

        Ok(ContentPage { results, evidence })
    }
}

impl Comparison<'_> {
    fn queries(&self) -> Result<Vec<CandidateQuery>, SearchError> {
        let request = self.request;
        let mode = self.mode;
        let mut queries = self
            .seed_units
            .iter()
            .map(|unit| CandidateQuery {
                vector: unit.vector.clone(),
                role: (mode == SimilarityCandidateParts::Corresponding)
                    .then(|| unit.component.comparison_key()),
            })
            .collect::<Vec<_>>();
        if mode == SimilarityCandidateParts::Any {
            let average = crate::similarity_scoring::parts_centroid(self.seed_parts);
            if matches!(request.options, SimilarityOptions::ContentAverage { .. })
                && average.is_none()
            {
                return Err(SearchError::invalid_search_options(
                    "selected content has no defined average vector; use Passage matches or change the parts",
                ));
            }
            if let Some(average) = average {
                queries.push(CandidateQuery {
                    vector: average,
                    role: None,
                });
            }
        } else {
            let mut roles = BTreeMap::<SimilarityComparisonKey, Vec<Vec<f32>>>::new();
            for part in self.seed_parts {
                let vector = crate::similarity_scoring::part_centroid(part);
                if matches!(request.options, SimilarityOptions::ContentAverage { .. })
                    && vector.is_none()
                {
                    return Err(SearchError::invalid_search_options(
                        "a selected part has no defined average vector; use Passage matches or change the parts",
                    ));
                }
                if let Some(vector) = vector {
                    roles
                        .entry(part.metadata.comparison_key())
                        .or_default()
                        .push(vector);
                }
            }
            for (role, vectors) in roles {
                let average = crate::similarity_scoring::centroid(
                    vectors.iter().map(|vector| (vector.as_slice(), 1.0)),
                );
                if matches!(request.options, SimilarityOptions::ContentAverage { .. })
                    && average.is_none()
                {
                    return Err(SearchError::invalid_search_options(
                        "a selected content role has no defined average vector; use Passage matches or change the parts",
                    ));
                }
                if let Some(average) = average {
                    queries.push(CandidateQuery {
                        vector: average,
                        role: Some(role),
                    });
                }
            }
        }

        Ok(queries)
    }
}

impl<'a> EvidenceIndices<'a> {
    fn from_seed(seed_parts: &'a [Part<'_>], seed_units: &[SourceSimilarityUnit]) -> Self {
        let seed_part_indices = seed_parts
            .iter()
            .enumerate()
            .map(|(index, part)| (part.metadata.selector(), index))
            .collect::<BTreeMap<_, _>>();
        let seed_unit_indices = seed_units
            .iter()
            .enumerate()
            .map(|(index, unit)| {
                (
                    unit.location.as_ref().map(|location| location.unit_id),
                    index,
                )
            })
            .collect::<HashMap<_, _>>();
        EvidenceIndices {
            seed_parts: seed_part_indices,
            seed_units: seed_unit_indices,
        }
    }
}
