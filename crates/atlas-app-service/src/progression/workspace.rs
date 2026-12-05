//! Direct reads for the progression finder and requirement-rooted workspace.
use super::{PAGE_SIZE, RequirementProjection, graph, record_title};
use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppErrorCode, AppRecoverableAction, ProgressionBrowseCategory as Category,
    ProgressionFinderInput, ProgressionFinderRequest, ProgressionFinderView,
    ProgressionGraphNodeView, ProgressionGraphSubject, ProgressionMatchView,
    ProgressionPathDirection, ProgressionRequirementView, ProgressionSubjectRead,
    ProgressionSubjectRequest, ProgressionSubjectResult, ProgressionSubjectView,
};
use atlas_domain::{
    LexicalFields, LexicalMatch, LexicalOptions, QueryCompare, QueryExpression, QueryLiteral,
    QueryPredicate, QuerySetMatch, RecordKey, SearchResultDetail, SourceRecordSummary,
    normalize_record_name,
};
use atlas_record::progression::{
    ProficiencyRank, ProficiencySubject, STANDARD_SKILLS, companions::catalogs,
    skill_rank_subject_key,
};
use atlas_search::{
    AtlasRetrievalService, GetRecordsRequest, ListRecordsRequest, MAX_SEARCH_PAGE_SIZE,
    RetrievalMode, SearchPage, TextSearchRequest,
};
use std::collections::{BTreeMap, BTreeSet};

impl AtlasAppService {
    pub fn find_progression_subjects(
        &self,
        request: ProgressionFinderRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionFinderView> {
        check_offset(request.offset)?;
        self.with_retrieval(execution, move |retrieval| {
            let generation = check_generation(retrieval, &request.artifact_generation)?;
            let (matches, next_offset) = match request.input {
                ProgressionFinderInput::Browse { category } => {
                    browse(retrieval, category, request.offset)?
                }
                ProgressionFinderInput::Search { text } => find(retrieval, &text, request.offset)?,
            };
            Ok(ProgressionFinderView {
                artifact_generation: generation,
                matches,
                next_offset,
            })
        })
    }

    pub fn progression_subject(
        &self,
        request: ProgressionSubjectRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionSubjectView> {
        if let ProgressionSubjectRead::Connections { offset, .. } = &request.read {
            check_offset(*offset)?;
        }
        self.with_retrieval(execution, move |retrieval| {
            let generation = check_generation(retrieval, &request.artifact_generation)?;
            let key = request.key;
            let subject = ProgressionGraphSubject::Requirement { key: key.clone() };
            let result = match request.read {
                ProgressionSubjectRead::Overview {} => {
                    let candidate = resolve_requirement(retrieval, &key)?;
                    ProgressionSubjectResult::Overview {
                        node: Box::new(candidate.node),
                        context: candidate.context,
                        incoming: graph::page(
                            retrieval,
                            &subject,
                            ProgressionPathDirection::Incoming,
                            0,
                        )?,
                        outgoing: graph::page(
                            retrieval,
                            &subject,
                            ProgressionPathDirection::Outgoing,
                            0,
                        )?,
                    }
                }
                ProgressionSubjectRead::Connections { direction, offset } => {
                    ProgressionSubjectResult::Connections {
                        direction,
                        offset,
                        page: graph::page(retrieval, &subject, direction, offset)?,
                    }
                }
            };
            Ok(ProgressionSubjectView {
                artifact_generation: generation,
                key,
                result,
            })
        })
    }
}

fn check_generation(retrieval: &AtlasRetrievalService, expected: &str) -> AppServiceResult<String> {
    let generation = retrieval.artifact_generation()?;
    if expected != generation {
        return Err(AppServiceError::artifact_generation_changed(
            expected,
            &generation,
            AppRecoverableAction::ReloadRecord,
        ));
    }
    Ok(generation)
}

fn check_offset(offset: usize) -> AppServiceResult<()> {
    if !offset.is_multiple_of(PAGE_SIZE) || offset > u32::MAX as usize - PAGE_SIZE {
        return Err(AppServiceError::invalid_request(
            "Invalid progression page.",
        ));
    }
    Ok(())
}

fn not_found() -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::RecordNotFound,
        "Progression subject not found.",
    )
}

fn has_progression() -> QueryPredicate {
    QueryPredicate::new(QueryExpression::Compare {
        field: "has_progression".to_owned(),
        op: QueryCompare::Eq,
        value: QueryLiteral::Boolean(true),
    })
}

fn browse(
    retrieval: &AtlasRetrievalService,
    category: Category,
    offset: usize,
) -> AppServiceResult<(Vec<ProgressionMatchView>, Option<usize>)> {
    let condition = match category {
        Category::Skills => {
            return Ok((standard_skills()?.into_iter().skip(offset).collect(), None));
        }
        Category::Companions => {
            let results = companion_candidates()?
                .into_iter()
                .skip(offset)
                .map(|candidate| ProgressionMatchView::Subject {
                    node: Box::new(candidate.node),
                    description: None,
                });
            return Ok((results.collect(), None));
        }
        Category::Classes => QueryExpression::Compare {
            field: "kind".into(),
            op: QueryCompare::Eq,
            value: QueryLiteral::String("class".into()),
        },
        Category::Ancestries => QueryExpression::In {
            field: "kind".into(),
            values: ["ancestry", "heritage"]
                .into_iter()
                .map(|kind| QueryLiteral::String(kind.into()))
                .collect(),
        },
        Category::Archetypes => QueryExpression::SetMatch {
            field: "traits".into(),
            op: QuerySetMatch::IncludesAny,
            values: vec!["dedication".into(), "class-archetype".into()],
        },
    };
    let filter = QueryPredicate::new(QueryExpression::AllOf {
        children: vec![has_progression(), QueryPredicate::new(condition)],
    });
    let include_kind = category != Category::Classes;
    let page_size = if include_kind {
        PAGE_SIZE
    } else {
        // The class directory fits in one read. Keep its offsets aligned
        // with the finder contract if a larger corpus needs another page.
        MAX_SEARCH_PAGE_SIZE as usize / PAGE_SIZE * PAGE_SIZE
    };
    let page_start = offset / page_size * page_size;
    let page = SearchPage::new((page_start / page_size + 1) as u32, page_size as u32)?;
    let result = retrieval.list_records(ListRecordsRequest::new(Some(&filter), page))?;
    Ok((
        result
            .records
            .iter()
            .skip(offset - page_start)
            .map(|record| record_match(retrieval, record, include_kind))
            .collect(),
        result.page.has_more.then_some(page_start + page_size),
    ))
}

fn find(
    retrieval: &mut AtlasRetrievalService,
    text: &str,
    offset: usize,
) -> AppServiceResult<(Vec<ProgressionMatchView>, Option<usize>)> {
    let normalized = normalize_record_name(text);
    if normalized.is_empty() || normalized.len() > 256 {
        return Err(AppServiceError::invalid_request(
            "Enter a progression subject name of up to 256 bytes.",
        ));
    }
    let mut matches = Vec::new();
    let candidates = requirement_candidates(retrieval, None)?;
    let mut skill_groups = BTreeMap::<_, Vec<_>>::new();
    for candidate in candidates.into_values().chain(companion_candidates()?) {
        let ProgressionGraphSubject::Requirement { key } = &candidate.node.subject else {
            continue;
        };
        if let Some((skill, _)) = graph::skill_rank(key) {
            let name = skill_name(&skill);
            if let Some(tier) = name_match(&normalized, &normalize_record_name(name)) {
                let group = skill_groups.entry((tier, name.to_owned())).or_default();
                group.push(candidate.node);
                continue;
            }
        }
        if let Some(tier) = candidate
            .names
            .iter()
            .filter_map(|name| name_match(&normalized, &normalize_record_name(name)))
            .min()
        {
            let node_label = candidate.node.label.clone();
            matches.push((tier, node_label, candidate.into_match()));
        }
    }
    for ((tier, label), mut ranks) in skill_groups {
        ranks.sort_by_key(|node| match &node.subject {
            ProgressionGraphSubject::Requirement { key } => {
                graph::skill_rank(key).map(|(_, rank)| rank_index(rank))
            }
            _ => None,
        });
        matches.push((
            tier,
            label.clone(),
            ProgressionMatchView::Skill { label, ranks },
        ));
    }
    matches.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));

    let filter = has_progression();
    let mut record_matches = Vec::new();
    let mut number = 1;
    let needs = offset + PAGE_SIZE + 1;
    let more_records = loop {
        let page = SearchPage::new(number, 100)?;
        let mut request = TextSearchRequest::new(text, page);
        request.mode = RetrievalMode::Fts;
        request.filter = Some(&filter);
        request.result_detail = SearchResultDetail::Records;
        request.lexical = LexicalOptions {
            fields: LexicalFields::RecordNames,
            matching: LexicalMatch::LastTokenPrefix,
        };
        let result = retrieval.search_text(request)?;
        record_matches.extend(result.records.iter().map(|hit| {
            (
                hit.name_match_tier.unwrap_or(3),
                record_match(retrieval, &hit.record, true),
            )
        }));
        if !result.page.has_more || record_matches.len() >= needs {
            break result.page.has_more;
        }
        number += 1;
    };
    // Stable within each tier so paging the record lane does not reorder its matches.
    record_matches.extend(matches.into_iter().map(|(tier, _, view)| (tier, view)));
    record_matches.sort_by_key(|(tier, _)| *tier);
    let (page, next) = paginate(
        record_matches.into_iter().map(|(_, view)| view).collect(),
        offset,
    );
    Ok((
        page,
        next.or_else(|| more_records.then_some(offset + PAGE_SIZE)),
    ))
}

fn name_match(query: &str, name: &str) -> Option<u8> {
    if name == query {
        Some(0)
    } else if name.starts_with(query) {
        Some(2)
    } else if query
        .split_whitespace()
        .all(|part| name.split_whitespace().any(|word| word.starts_with(part)))
    {
        Some(3)
    } else {
        None
    }
}

fn paginate(
    matches: Vec<ProgressionMatchView>,
    offset: usize,
) -> (Vec<ProgressionMatchView>, Option<usize>) {
    let next = (matches.len() > offset + PAGE_SIZE).then_some(offset + PAGE_SIZE);
    (
        matches.into_iter().skip(offset).take(PAGE_SIZE).collect(),
        next,
    )
}

fn record_match(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    include_kind: bool,
) -> ProgressionMatchView {
    let source = record
        .publication_title
        .as_value()
        .unwrap_or(&record.pack_label);
    let description = if include_kind {
        let kind = crate::projection::kind_label(
            record
                .root_kind
                .as_deref()
                .or_else(|| record.source_type.as_value().map(String::as_str))
                .unwrap_or("record"),
        );
        format!("{kind} · {source}")
    } else {
        source.clone()
    };
    ProgressionMatchView::Subject {
        node: Box::new(graph::record_node(retrieval, record)),
        description: Some(description),
    }
}

const RANKS: [ProficiencyRank; 4] = [
    ProficiencyRank::Trained,
    ProficiencyRank::Expert,
    ProficiencyRank::Master,
    ProficiencyRank::Legendary,
];

fn skill_name(skill: &ProficiencySubject) -> &str {
    match skill {
        ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => name,
        _ => "",
    }
}

fn rank_index(rank: ProficiencyRank) -> usize {
    RANKS
        .iter()
        .position(|candidate| *candidate == rank)
        .unwrap_or_default()
}

fn ranks(skill: &ProficiencySubject) -> AppServiceResult<Vec<ProgressionGraphNodeView>> {
    RANKS
        .into_iter()
        .map(|rank| {
            let key =
                skill_rank_subject_key(skill.clone(), rank).map_err(graph::invalid_artifact)?;
            Ok(graph::rank_node(&key, skill, rank))
        })
        .collect()
}

fn standard_skills() -> AppServiceResult<Vec<ProgressionMatchView>> {
    STANDARD_SKILLS
        .iter()
        .map(|name| {
            Ok(ProgressionMatchView::Skill {
                label: (*name).to_owned(),
                ranks: ranks(&ProficiencySubject::Skill {
                    name: (*name).to_owned(),
                })?,
            })
        })
        .collect()
}

struct RequirementCandidate {
    node: ProgressionGraphNodeView,
    context: Option<String>,
    names: BTreeSet<String>,
}

impl RequirementCandidate {
    fn new(node: ProgressionGraphNodeView) -> Self {
        let names = BTreeSet::from([node.label.clone()]);
        Self {
            node,
            context: None,
            names,
        }
    }

    fn into_match(self) -> ProgressionMatchView {
        let kind = match self.node.kind {
            atlas_app_model::ProgressionRequirementKind::Proficiency => "Proficiency requirement",
            atlas_app_model::ProgressionRequirementKind::Companion => "Companion requirement",
            _ => "Requirement",
        };
        let description = self
            .context
            .map_or_else(|| kind.to_owned(), |context| format!("{kind} · {context}"));
        ProgressionMatchView::Subject {
            node: Box::new(self.node),
            description: Some(description),
        }
    }
}

fn companion_candidates() -> AppServiceResult<Vec<RequirementCandidate>> {
    catalogs()
        .map_err(graph::invalid_artifact)?
        .keys()
        .map(|capability| {
            Ok(RequirementCandidate::new(graph::companion_node(
                *capability,
            )?))
        })
        .collect()
}

fn resolve_requirement(
    retrieval: &AtlasRetrievalService,
    key: &str,
) -> AppServiceResult<RequirementCandidate> {
    if !graph::known_subject(retrieval, key)? {
        return Err(not_found());
    }
    if let Some((skill, rank)) = graph::skill_rank(key) {
        return Ok(RequirementCandidate::new(graph::rank_node(
            key, &skill, rank,
        )));
    }
    if let Some(capability) = graph::companion_capability(key) {
        return Ok(RequirementCandidate::new(graph::companion_node(
            capability,
        )?));
    }
    requirement_candidates(retrieval, Some(key))?
        .remove(key)
        .ok_or_else(not_found)
}

fn requirement_candidates(
    retrieval: &AtlasRetrievalService,
    subject: Option<&str>,
) -> AppServiceResult<BTreeMap<String, RequirementCandidate>> {
    let evidence = retrieval.progression_subject_evidence(subject)?;
    let owners = evidence
        .values()
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let projection = RequirementProjection::load(retrieval, &owners)?;
    let mut candidates = BTreeMap::new();
    let mut skills = BTreeMap::<_, ProficiencySubject>::new();
    for key in evidence.keys() {
        if let Some((skill, _)) = graph::skill_rank(key) {
            skills.insert(skill_name(&skill).to_owned(), skill);
        }
    }
    if subject.is_none() {
        for name in STANDARD_SKILLS {
            skills.insert(
                (*name).to_owned(),
                ProficiencySubject::Skill {
                    name: (*name).to_owned(),
                },
            );
        }
    }
    for skill in skills.into_values() {
        for node in ranks(&skill)? {
            if let ProgressionGraphSubject::Requirement { key } = &node.subject {
                candidates.insert(key.clone(), RequirementCandidate::new(node));
            }
        }
    }
    let mut contexts = BTreeMap::<_, RecordKey>::new();
    for owner in owners {
        let (nodes, _) = projection.tree(&owner);
        let mut remaining = nodes.iter().collect::<Vec<_>>();
        while let Some(node) = remaining.pop() {
            remaining.extend(&node.children);
            let Some(key) = node.subject_key.as_deref() else {
                continue;
            };
            if !evidence.contains_key(key) || graph::companion_capability(key).is_some() {
                continue;
            }
            accumulate_requirement(&mut candidates, key, node);
            if owner_dependent(key) {
                contexts.insert(key.to_owned(), owner.clone());
            }
        }
    }
    let context_keys = contexts
        .values()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let titles = retrieval
        .get_records(GetRecordsRequest {
            record_keys: &context_keys,
        })?
        .records
        .into_iter()
        .map(|record| (record.key.clone(), record_title(&record)))
        .collect::<BTreeMap<_, _>>();
    for (key, owner) in contexts {
        if let Some(candidate) = candidates.get_mut(&key) {
            candidate.context = titles.get(&owner).cloned();
        }
    }
    Ok(candidates)
}

fn owner_dependent(key: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(key)
        .is_ok_and(|value| value.get("context_owner").is_some())
}

fn accumulate_requirement(
    candidates: &mut BTreeMap<String, RequirementCandidate>,
    key: &str,
    node: &ProgressionRequirementView,
) {
    let label = format!(
        "{}{}",
        node.label,
        node.link_suffix.as_deref().unwrap_or_default()
    );
    let candidate = candidates.entry(key.to_owned()).or_insert_with(|| {
        RequirementCandidate::new(ProgressionGraphNodeView {
            subject: ProgressionGraphSubject::Requirement {
                key: key.to_owned(),
            },
            kind: node.kind,
            label: label.clone(),
            level: None,
            navigation: node.navigation.clone(),
        })
    });
    candidate.names.insert(label);
    if node.navigation.is_some() {
        candidate.names.insert(node.label.clone());
    }
}
