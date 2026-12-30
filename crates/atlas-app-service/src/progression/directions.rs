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
const OCCURRENCES: usize = 512;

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
                    target.visit_scope.is_none()
                        && records.get(*key).is_some_and(|r| {
                            r.source_type.as_value().is_none_or(|s| s != "ancestry")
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
                budget: Budget {
                    bytes: RESPONSE_BYTES - size - MAX_VISITS * 160,
                    left: OCCURRENCES,
                },
            };
            for (key, target) in keys.iter().zip(request.visits) {
                cancel.check()?;
                let evidence = if !records.contains_key(key) {
                    None
                } else {
                    match batch.member(key, target.visit_scope.as_deref()) {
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
        key: &RecordKey,
        scope: Option<&str>,
    ) -> AppServiceResult<ProgressionDirectionEvidence> {
        let mut reader = match self.incoming.remove(key) {
            Some(catalog) => choices::ChoiceProjection::with_catalog(self.retrieval, catalog),
            None => choices::ChoiceProjection::focused(self.retrieval, Some(key), true)?,
        };
        let resolution = paths::record_with_origins(&mut reader, key, scope, &mut self.origins)?;
        let visit = ResolvedVisit {
            projection: Some(reader),
            resolution: Some(resolution),
        };
        let alternate = if scope.is_none()
            && let Some(catalog) = self.outgoing.remove(key)
        {
            let mut reader = choices::ChoiceProjection::with_catalog(self.retrieval, catalog);
            let resolution = paths::record(&mut reader, key, None)?;
            Some(ResolvedVisit {
                projection: Some(reader),
                resolution: Some(resolution),
            })
        } else {
            None
        };
        let owner = alternate.as_ref().unwrap_or(&visit);
        let restricted = owner
            .binding()
            .is_some_and(choices::RecordBinding::ancestry_only);
        let mut evidence = ProgressionDirectionEvidence::default();
        if self.budget.available() {
            let prerequisites = if restricted {
                vec![]
            } else {
                self.requirements.tree(key).0
            };
            let result = ProgressionResult::Prerequisites { prerequisites };
            let ProgressionResult::Prerequisites { prerequisites } = annotated(owner, key, result)?
            else {
                unreachable!()
            };
            evidence.prerequisites = self.budget.take(prerequisites);
        }
        if self.budget.available() {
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
                unreachable!()
            };
            page.prompts.clear();
            evidence.required_by = self.budget.take(page);
        }
        if self.budget.available() {
            evidence.incoming = self.budget.take(graph_page(
                self.retrieval,
                &visit,
                key,
                ProgressionPathDirection::Incoming,
            )?);
        }
        self.cancel.check()?;
        if self.budget.available() {
            evidence.outgoing = self.budget.take(graph_page(
                self.retrieval,
                owner,
                key,
                ProgressionPathDirection::Outgoing,
            )?);
        }
        Ok(evidence)
    }
}

fn annotated(
    visit: &ResolvedVisit<'_>,
    key: &RecordKey,
    mut result: ProgressionResult,
) -> AppServiceResult<ProgressionResult> {
    visit
        .choices(key, false)
        .ok_or_else(choices::invalid)?
        .annotate(&mut result, true)?;
    Ok(result)
}

fn graph_page(
    retrieval: &AtlasRetrievalService,
    visit: &ResolvedVisit<'_>,
    key: &RecordKey,
    direction: ProgressionPathDirection,
) -> AppServiceResult<ProgressionDirectionGraph> {
    let options = visit.graph(graph::Options {
        browse_selections: true,
        native_pools: true,
        witnesses_only: true,
        ..Default::default()
    });
    let mut page = graph::record_paths(retrieval, key, direction, 0, None, PAGE_SIZE, options)?;
    visit
        .choices(key, false)
        .ok_or_else(choices::invalid)?
        .graph(direction, 0, None, &mut page)?;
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
        unreachable!()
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

// Reserve space for the echoed request and omit a whole family if it cannot
// fit. A large first family cannot consume another visit's entire budget.
struct Budget {
    bytes: usize,
    left: usize,
}
impl Budget {
    fn available(&self) -> bool {
        self.left > 0 && self.bytes > 0
    }
    fn take<T: Serialize + Witnesses>(&mut self, value: T) -> Option<T> {
        let cost = value.cost();
        let size = serde_json::to_vec(&value).ok()?.len();
        if cost > self.left.min(128) || size > self.bytes.min(96 * 1024) {
            return None;
        }
        self.left -= cost;
        self.bytes -= size;
        Some(value)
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
        let mut budget = Budget { bytes, left: 2 };
        assert!(budget.take(tree.clone()).is_none());
        assert_eq!((budget.bytes, budget.left), (bytes, 2));
        budget.left = 3;
        budget.bytes -= 1;
        assert!(budget.take(tree.clone()).is_none());
        assert!(budget.take(tree[0].children().to_vec()).is_some());
        assert_eq!(budget.left, 1);
    }
}
