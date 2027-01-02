//! First-page witnesses for visible records. One admitted snapshot per batch.
//! Only the drawing knows which occurrences are already present.
use super::*;
use atlas_app_model::{
    ProgressionDirectionEvidence, ProgressionDirectionGraph, ProgressionDirectionRequest,
    ProgressionDirectionResponse, ProgressionDirectionVisit, ProgressionSubject,
};
use serde::Serialize;

const MAX_VISITS: usize = 32;
const REQUEST_BYTES: usize = 192 * 1024;
const RESPONSE_BYTES: usize = 512 * 1024;
const BATCH_WORK: usize = 512;
const VISIT_WORK: usize = BATCH_WORK / 2;
const FAMILY_WORK: usize = 128;
const FAMILY_BYTES: usize = 96 * 1024;

fn targets(request: &ProgressionDirectionRequest) -> AppServiceResult<(Vec<RecordKey>, usize)> {
    let invalid = || AppServiceError::invalid_request("Invalid graph direction request.");
    let size = serde_json::to_vec(request).map_err(|_| invalid())?.len();
    if request.visits.is_empty()
        || request.visits.len() > MAX_VISITS
        || request.artifact_generation.is_empty()
        || size > REQUEST_BYTES
    {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    let keys = request
        .visits
        .iter()
        .map(|target| {
            let key = RecordKey::parse(&target.record_key).map_err(|_| invalid())?;
            if key.to_string() != target.record_key
                || target.record_key.len() > 4096
                || target
                    .visit_scope
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 4096)
                || !seen.insert((&target.record_key, &target.visit_scope))
            {
                return Err(invalid());
            }
            Ok(key)
        })
        .collect::<AppServiceResult<_>>()?;
    Ok((keys, size))
}

impl AtlasAppService {
    pub fn progression_graph_directions(
        &self,
        request: ProgressionDirectionRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionDirectionResponse> {
        execution.check()?;
        let (keys, size) = targets(&request)?;
        let cancel = execution.clone();
        self.with_retrieval(execution, move |retrieval| {
            let artifact_generation =
                workspace::check_generation(retrieval, &request.artifact_generation)?;
            let records = record_summaries(retrieval, keys.iter())?;
            let roots = records.keys().cloned().collect::<Vec<_>>();
            let mut visits = Vec::with_capacity(keys.len());
            let requirements = RequirementProjection::load(retrieval, &roots)?;
            let dependents = retrieval.first_prerequisite_pages(&roots, PAGE_SIZE)?;
            cancel.check()?;
            let incoming = retrieval.direction_catalogs(&roots, true)?;
            let plain = keys
                .iter()
                .zip(&request.visits)
                .filter(|(key, target)| {
                    records.get(*key).is_some_and(|record| {
                        !ResolvedVisit::needs_ancestry(record, target.visit_scope.as_deref())
                    })
                })
                .map(|(key, _)| key.clone())
                .collect::<BTreeSet<_>>();
            let outgoing =
                retrieval.direction_catalogs(&plain.iter().cloned().collect::<Vec<_>>(), false)?;
            let mut batch = Batch {
                retrieval,
                cancel: &cancel,
                requirements,
                dependents,
                incoming,
                outgoing,
                origins: Default::default(),
                budget: Budget::new(size),
            };
            for (index, target) in request.visits.into_iter().enumerate() {
                cancel.check()?;
                let key = &keys[index];
                let evidence = if let Some(record) = records.get(key) {
                    let has_later_scope = keys[index + 1..].contains(key);
                    match batch.member(record, target.visit_scope.as_deref(), has_later_scope) {
                        Ok(result) => Some(result),
                        Err(error)
                            if matches!(
                                error.app_error().code,
                                AppErrorCode::InvalidRequest | AppErrorCode::RecordNotFound
                            ) =>
                        {
                            None
                        }
                        Err(error) => return Err(error),
                    }
                } else {
                    None
                };
                visits.push(ProgressionDirectionVisit {
                    record_key: target.record_key,
                    visit_scope: target.visit_scope,
                    evidence,
                });
            }
            cancel.check()?;
            Ok(ProgressionDirectionResponse {
                artifact_generation,
                visits,
            })
        })
    }
}

// All mutable answer and filtering state belongs to a single member. Only
// prepared domains and slot proofs survive until the next member of this read.
struct Batch<'a> {
    retrieval: &'a AtlasRetrievalService,
    cancel: &'a ReadExecutionContext,
    requirements: RequirementProjection<'a>,
    dependents:
        BTreeMap<RecordKey, atlas_search::ProgressionPage<atlas_search::PrerequisiteDependent>>,
    incoming: BTreeMap<RecordKey, atlas_search::BuildCatalog>,
    outgoing: BTreeMap<RecordKey, atlas_search::BuildCatalog>,
    origins: collections::slots::Origins,
    budget: Budget,
}
impl Batch<'_> {
    fn member(
        &mut self,
        record: &SourceRecordSummary,
        scope: Option<&str>,
        has_later_scope: bool,
    ) -> AppServiceResult<ProgressionDirectionEvidence> {
        let key = &record.key;
        // A second binding needs private filters, but starts with the same
        // focused routes, selector membership and native ancestry data.
        let catalog = if has_later_scope {
            self.incoming.get(key).cloned()
        } else {
            self.incoming.remove(key)
        }
        .ok_or_else(|| graph::invalid_artifact("missing direction catalog"))?;
        let mut bind = |catalog| {
            ResolvedVisit::bind(
                choices::ChoiceProjection::with_catalog(self.retrieval, catalog),
                key,
                scope,
                &mut self.origins,
            )
        };
        let visit = bind(catalog)?;
        let alternate = if scope.is_none() {
            self.outgoing.remove(key).map(bind).transpose()?
        } else {
            None
        };
        let owner = alternate.as_ref().unwrap_or(&visit);
        let restricted = owner
            .binding()
            .is_some_and(choices::RecordBinding::ancestry_only);
        self.budget.start_visit();
        self.cancel.check()?;
        let prerequisites = self.budget.project(|| {
            let prerequisites = if restricted {
                vec![]
            } else {
                self.requirements.tree(key).0
            };
            let result = ProgressionResult::Prerequisites { prerequisites };
            let ProgressionResult::Prerequisites { prerequisites } = annotated(owner, key, result)?
            else {
                return Err(graph::invalid_artifact(
                    "direction annotation changed prerequisites result kind",
                )
                .into());
            };
            Ok(prerequisites)
        })?;
        self.cancel.check()?;
        let required_by = self.budget.project(|| {
            let page = if let Some(dep) = self.dependents.get(key).filter(|_| !restricted) {
                project_page(
                    self.retrieval,
                    dep.entries
                        .iter()
                        .map(|entry| (entry.record_key.clone(), entry.leaf_paths.clone()))
                        .collect(),
                    0,
                    dep.has_more,
                )?
            } else {
                Default::default()
            };
            let ProgressionResult::RequiredBy { mut page } =
                annotated(owner, key, ProgressionResult::RequiredBy { page })?
            else {
                return Err(graph::invalid_artifact(
                    "direction annotation changed dependents result kind",
                )
                .into());
            };
            page.prompts.clear();
            Ok(page)
        })?;
        self.cancel.check()?;
        let incoming = self.budget.project(|| {
            graph_page(
                self.retrieval,
                &visit,
                record,
                ProgressionPathDirection::Incoming,
            )
        })?;
        self.cancel.check()?;
        let outgoing = self.budget.project(|| {
            graph_page(
                self.retrieval,
                owner,
                record,
                ProgressionPathDirection::Outgoing,
            )
        })?;
        Ok(ProgressionDirectionEvidence {
            prerequisites,
            required_by,
            incoming,
            outgoing,
        })
    }
}

fn annotated(
    visit: &ResolvedVisit<'_>,
    key: &RecordKey,
    mut result: ProgressionResult,
) -> AppServiceResult<ProgressionResult> {
    visit
        .choices(key, false, true)
        .ok_or_else(choices::invalid)?
        .annotate(&mut result, true)?;
    Ok(result)
}

fn graph_page(
    retrieval: &AtlasRetrievalService,
    visit: &ResolvedVisit<'_>,
    record: &SourceRecordSummary,
    direction: ProgressionPathDirection,
) -> AppServiceResult<ProgressionDirectionGraph> {
    let key = &record.key;
    let options = visit.graph(graph::Options {
        browse_selections: true,
        native_pools: true,
        witnesses_only: true,
        ..Default::default()
    });
    let mut page = graph::record_paths(retrieval, key, direction, 0, None, PAGE_SIZE, options)?;
    visit
        .choices(key, false, true)
        .ok_or_else(choices::invalid)?
        .graph(direction, 0, None, &mut page)?;
    if direction == ProgressionPathDirection::Outgoing {
        graph::section_headings(retrieval, record, &mut page);
    }
    let result = ProgressionResult::Graph {
        subject: ProgressionSubject::Record {
            record_key: key.to_string(),
        },
        direction,
        offset: 0,
        scope: None,
        page,
    };
    let ProgressionResult::Graph { mut page, .. } = annotated(visit, key, result)? else {
        return Err(
            graph::invalid_artifact("direction annotation changed graph page result kind").into(),
        );
    };
    if let Some(decisions) = page.decisions.as_mut() {
        decisions.qualifications.clear();
        if let Some(options) = decisions.direct_options.as_mut() {
            options.instructions.clear();
            options.prompts.clear();
        }
    }
    Ok(ProgressionDirectionGraph {
        links: page.links,
        contributions: page.contributions,
        facts: page.facts,
        record_routes: page.record_routes,
        decisions: page.decisions,
        next_offset: page.next_offset,
    })
}

// Count graph occurrences, including nested actions and clauses. An array of
// labels, evidence locators or source coordinates is not another graph action.
trait Witnesses {
    fn cost(&self) -> usize;
}
fn clauses(tree: &[ProgressionRequirementView]) -> usize {
    tree.iter().map(|node| 1 + clauses(node.children())).sum()
}
impl Witnesses for Vec<ProgressionRequirementView> {
    fn cost(&self) -> usize {
        clauses(self)
    }
}
fn rows(entries: &[ProgressionEntryView]) -> usize {
    entries
        .iter()
        .map(|row| {
            row.routes.len().max(1)
                + row.actions.len()
                + row.facts.len()
                + clauses(&row.requirements)
        })
        .sum()
}
impl Witnesses for ProgressionPageView {
    fn cost(&self) -> usize {
        rows(&self.entries)
    }
}
impl Witnesses for ProgressionDirectionGraph {
    fn cost(&self) -> usize {
        let mut total = self.links.len()
            + self.contributions.len()
            + self.facts.len()
            + rows(&self.record_routes);
        if let Some(d) = &self.decisions {
            total +=
                d.scheduled.values().map(Vec::len).sum::<usize>() + d.choices.len() + d.facts.len();
            if let Some(page) = &d.direct_options {
                for entry in &page.entries {
                    total += entry.routes.len().max(1) + entry.actions.len() + entry.facts.len();
                    if let atlas_app_model::ProgressionRequirementCoverage::Included {
                        tree, ..
                    } = &entry.requirements
                    {
                        total += clauses(tree);
                    }
                }
            }
        }
        total
    }
}

// A visit must still prove its scope when no family can run. The resulting
// empty evidence object lets the client distinguish omissions from bad scopes.
struct Budget {
    bytes: usize,
    work: usize,
    visit_work: usize,
}

impl Budget {
    fn new(request_bytes: usize) -> Self {
        Self {
            // Echo each address, leaving room for field names and envelopes.
            bytes: RESPONSE_BYTES - request_bytes - MAX_VISITS * 160,
            work: BATCH_WORK,
            visit_work: 0,
        }
    }

    fn start_visit(&mut self) {
        self.visit_work = VISIT_WORK;
    }

    fn project<T: Serialize + Witnesses>(
        &mut self,
        build: impl FnOnce() -> AppServiceResult<T>,
    ) -> AppServiceResult<Option<T>> {
        if self.work.min(self.visit_work) < FAMILY_WORK || self.bytes == 0 {
            return Ok(None);
        }
        // Reserve the whole first page before hydration. Failed, oversized and
        // omitted pages keep their charge. Even a successful empty probe costs
        // one unit. One costly visit cannot spend the entire batch.
        self.work -= FAMILY_WORK;
        self.visit_work -= FAMILY_WORK;
        let value = build()?;
        let cost = value.cost().max(1);
        if cost > FAMILY_WORK {
            return Ok(None);
        }
        let limit = self.bytes.min(FAMILY_BYTES);
        let mut remaining = ByteLimit(limit);
        if serde_json::to_writer(&mut remaining, &value).is_err() {
            return Ok(None);
        }
        self.bytes -= limit - remaining.0;
        self.work += FAMILY_WORK - cost;
        self.visit_work += FAMILY_WORK - cost;
        Ok(Some(value))
    }
}

// Stop counting as soon as an atomic family no longer fits, without allocating
// a second copy of a potentially large graph.
struct ByteLimit(usize);
impl std::io::Write for ByteLimit {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or(std::io::ErrorKind::WriteZero)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_app_model::ProgressionDirectionTarget;

    #[test]
    fn limits_apply_to_distinct_visits_and_encoded_scope_bytes() {
        let mut request = ProgressionDirectionRequest {
            artifact_generation: "g".into(),
            visits: vec![],
        };
        assert!(targets(&request).is_err());
        for i in 0..=MAX_VISITS {
            request.visits.push(ProgressionDirectionTarget {
                record_key: "feats-srd:prerequisite0001".into(),
                visit_scope: Some(format!("scope-{i}")),
            });
            assert_eq!(targets(&request).is_ok(), i < MAX_VISITS);
        }
        request.visits.pop();
        request.visits[1].visit_scope = Some("scope-0".into());
        assert!(targets(&request).is_err(), "duplicate record and scope");
        request.visits[1].visit_scope = Some("x".repeat(4096));
        targets(&request).unwrap();
        request.visits[1].visit_scope.as_mut().unwrap().push('x');
        assert!(targets(&request).is_err());
        request.visits[1].visit_scope = Some("scope-1".into());
        targets(&request).unwrap();
        for row in &mut request.visits {
            row.visit_scope
                .as_mut()
                .unwrap()
                .push_str(&"\"".repeat(4000));
        }
        assert!(targets(&request).is_err());
    }

    #[test]
    fn budgets_preserve_whole_trees_and_allow_smaller_later_families() {
        let tree: Vec<ProgressionRequirementView> = serde_json::from_value(serde_json::json!([
            {"label":"Both","path":"1","body":{"kind":"all_of","children":[
                {"label":"One","path":"1.0","body":{"kind":"unavailable"}},
                {"label":"Two","path":"1.1","body":{"kind":"unavailable"}}
            ]}}
        ]))
        .unwrap();
        assert_eq!(tree.cost(), 3);
        let bytes = serde_json::to_vec(&tree).unwrap().len();
        let mut budget = Budget::new(0);
        budget.start_visit();
        budget.bytes = bytes - 1;
        assert!(budget.project(|| Ok(tree.clone())).unwrap().is_none());
        assert_eq!(
            (budget.bytes, budget.work),
            (bytes - 1, BATCH_WORK - FAMILY_WORK)
        );
        let smaller = tree[0].children().to_vec();
        assert_eq!(
            budget.project(|| Ok(smaller.clone())).unwrap(),
            Some(smaller)
        );
        assert_eq!(budget.work, BATCH_WORK - FAMILY_WORK - 2);
    }

    #[test]
    fn oversized_families_spend_work_before_another_projection_starts() {
        let leaf: ProgressionRequirementView = serde_json::from_value(serde_json::json!({
            "label":"One","path":"1","body":{"kind":"unavailable"}
        }))
        .unwrap();
        let mut budget = Budget::new(0);
        let bytes = budget.bytes;
        for _ in 0..2 {
            budget.start_visit();
            for _ in 0..2 {
                assert!(
                    budget
                        .project(|| Ok(vec![leaf.clone(); FAMILY_WORK + 1]))
                        .unwrap()
                        .is_none()
                );
            }
            assert!(
                budget
                    .project::<ProgressionPageView>(|| panic!("visit exhausted"))
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!((budget.work, budget.bytes), (0, bytes));
        budget.start_visit();
        assert!(
            budget
                .project::<ProgressionPageView>(|| panic!("batch exhausted"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_rejected_projection_keeps_its_charge_and_empty_pages_are_not_free() {
        let mut budget = Budget::new(0);
        budget.start_visit();
        assert!(
            budget
                .project::<ProgressionPageView>(|| Err(choices::invalid()))
                .is_err()
        );
        budget.start_visit();
        assert!(
            budget
                .project(|| Ok(ProgressionPageView::default()))
                .unwrap()
                .is_some()
        );
        assert_eq!(budget.work, BATCH_WORK - FAMILY_WORK - 1);
    }
}
