//! Direct reads for the progression finder and requirement-rooted workspace.
use super::{
    PAGE_SIZE, RequirementLabel, directory, finder_requirement_labels, graph, navigation,
    record_title,
};
use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppErrorCode, AppRecoverableAction, ProgressionBrowseCategory as Category,
    ProgressionFinderInput, ProgressionFinderRequest, ProgressionFinderView,
    ProgressionGraphPageView, ProgressionMatchView, ProgressionPathDirection, ProgressionSubject,
    ProgressionSubjectRead, ProgressionSubjectRequest, ProgressionSubjectResponse,
    ProgressionSubjectResult, ProgressionSubjectView,
};
use atlas_domain::{
    CompanionCapability, QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, RecordKey,
    SourceRecordSummary, normalize_record_name,
};
use atlas_record::progression::EntryTest;
use atlas_record::progression::{
    ProficiencyRank, ProficiencySubject, STANDARD_SKILLS, companion_capability, proficiency_rank,
    skill_rank, skill_rank_subject_key,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

impl AtlasAppService {
    pub fn find_progression_subjects(
        &self,
        request: ProgressionFinderRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionFinderView> {
        check_offset(request.offset, PAGE_SIZE)?;
        self.with_retrieval(execution, move |retrieval| {
            let generation = check_generation(retrieval, &request.artifact_generation)?;
            let mut groups = Vec::new();
            let (matches, next_offset) = match request.input {
                ProgressionFinderInput::Browse { category } => {
                    if request.offset != 0 {
                        return Err(AppServiceError::invalid_request(
                            "Browse directories are complete.",
                        ));
                    }
                    let matches = match category {
                        Category::Skills => standard_skills()?,
                        Category::Companions => companion_nodes(true)?
                            .into_iter()
                            .map(|node| ProgressionMatchView::Subject {
                                node: Box::new(node),
                                description: None,
                            })
                            .collect(),
                        _ => {
                            groups = directory::build(retrieval, category)?;
                            if category == Category::Ancestries {
                                super::choices::totals::directory(
                                    &super::choices::ChoiceProjection::focused(
                                        retrieval, None, false,
                                    )?,
                                    &mut groups,
                                )?;
                            }
                            Vec::new()
                        }
                    };
                    (matches, None)
                }
                ProgressionFinderInput::Search {
                    text,
                    omit_spellcasting_indexes,
                } => find(retrieval, &text, request.offset, omit_spellcasting_indexes)?,
            };
            Ok(ProgressionFinderView {
                artifact_generation: generation,
                matches,
                directory: groups,
                next_offset,
            })
        })
    }

    pub fn progression_subject(
        &self,
        request: ProgressionSubjectRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionSubjectResponse> {
        if let ProgressionSubjectRead::Connections { offset, .. } = &request.read {
            check_offset(*offset, graph::REQUIREMENT_PAGE_SIZE)?;
        }
        self.with_retrieval(execution, move |retrieval| {
            let generation = check_generation(retrieval, &request.artifact_generation)?;
            if let ProgressionSubjectRead::TraditionSpellPaths { offset } = request.read {
                let result =
                    super::collections::spell_paths::tradition(retrieval, &request, offset)?;
                return Ok(ProgressionSubjectResponse {
                    visit_scope: None,
                    artifact_generation: generation,
                    canonical_key: None,
                    key: request.key,
                    result,
                });
            }
            if let Some(result) = super::paths::context(retrieval, &request)? {
                return Ok(ProgressionSubjectResponse {
                    visit_scope: request.visit_scope,
                    artifact_generation: generation,
                    canonical_key: None,
                    key: request.key,
                    result,
                });
            }
            let canonical_key = resolve_legacy_key(retrieval, &request.key)?;
            let mut request = request;
            let original = canonical_key
                .as_ref()
                .map(|key| std::mem::replace(&mut request.key, key.clone()));
            let choice = matches!(
                request.read,
                ProgressionSubjectRead::ChoiceOverview { .. }
                    | ProgressionSubjectRead::SpellPaths { .. }
                    | ProgressionSubjectRead::ChoiceMembers { .. }
                    | ProgressionSubjectRead::ChoiceSources { .. }
                    | ProgressionSubjectRead::ChoiceOptions { .. }
            );
            let pool = if choice {
                super::collections::key(&request.key)?
            } else {
                None
            };
            let mut projection = super::choices::ChoiceProjection::focused(
                retrieval,
                None,
                matches!(pool, Some(atlas_search::PoolKey::Ancestry(_)))
                    || choice && request.key == atlas_domain::BuildChoice::Ancestry.id(),
            )?;
            let mut result = if choice {
                let reader = &mut projection;
                if super::collections::slots::is_key(&request.key) {
                    super::collections::slots::read(reader, &request)?
                } else if super::paths::selector::is_key(&request.key) {
                    super::paths::selector::read(reader, &request)?
                } else if let Some(key) = pool {
                    super::collections::read(reader, key, &request)?
                } else {
                    super::paths::choice(reader, &request)?
                }
            } else if let Some(result) = super::collections::spell_subject(&projection, &request)? {
                result
            } else if let Some(result) = super::facts::subject(&projection, &request)? {
                result
            } else {
                if request.visit_scope.is_some() {
                    return Err(AppServiceError::invalid_request(
                        "Invalid requirement context.",
                    ));
                }
                subject_result(retrieval, &request)?
            };
            // The member and its route can be identical in two slots from
            // one source. Bind every returned row to the checked page owner.
            use ProgressionSubjectResult::{ChoiceMembers, ChoiceOptions, ChoiceOverview};
            if let ChoiceOverview {
                options: Some(page),
                ..
            }
            | ChoiceMembers { page, .. }
            | ChoiceOptions { page, .. } = &mut result
                && let Some(step) = page.step.as_ref().filter(|step| !step.offer.is_empty())
            {
                for entry in &mut page.entries {
                    entry.member_offer = Some(step.offer.clone());
                }
            }
            super::choices::totals::subject(&projection, &mut result)?;
            Ok(ProgressionSubjectResponse {
                visit_scope: request.visit_scope,
                artifact_generation: generation,
                canonical_key,
                key: original.unwrap_or(request.key),
                result,
            })
        })
    }
}

pub(super) fn subject_overview(
    retrieval: &AtlasRetrievalService,
    visit: &graph::SubjectVisit<'_>,
    incoming: ProgressionGraphPageView,
    outgoing: ProgressionGraphPageView,
) -> AppServiceResult<ProgressionSubjectResult> {
    let candidate = resolve_requirement(retrieval, visit)?;
    let titles = super::record_summaries(retrieval, &candidate.context_owner)?;
    let context = candidate.context(&titles);
    Ok(ProgressionSubjectResult::Overview {
        spellcasting_index: is_spellcasting_index(visit.key),
        attribute: attribute_context(retrieval, visit.key)?.map(Box::new),
        general_companion: general_companion(candidate.node.fact.as_ref())?,
        node: Box::new(candidate.into_node(retrieval)),
        context,
        incoming: Box::new(incoming),
        outgoing: Box::new(outgoing),
    })
}

pub(super) fn subject_result(
    retrieval: &AtlasRetrievalService,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    let key = &request.key;
    let result = match request.read.clone() {
        ProgressionSubjectRead::Overview {} => {
            let visit = graph::subject_visit(retrieval, key, None)?.ok_or_else(not_found)?;
            subject_overview(
                retrieval,
                &visit,
                graph::subject_paths(&visit, ProgressionPathDirection::Incoming, 0)?,
                graph::subject_paths(&visit, ProgressionPathDirection::Outgoing, 0)?,
            )?
        }
        ProgressionSubjectRead::Connections {
            direction,
            offset,
            scope,
        } => ProgressionSubjectResult::Connections {
            direction,
            offset,
            scope,
            page: graph::requirement_page(retrieval, key, direction, offset, scope)?,
        },
        _ => return Err(AppServiceError::invalid_request("Expected a requirement.")),
    };
    Ok(result)
}

fn is_spellcasting_index(key: &str) -> bool {
    matches!(
        atlas_record::progression::capability(key),
        Some(
            atlas_domain::Capability::Spellcasting { .. }
                | atlas_domain::Capability::SpellcastingRule
        )
    )
}

pub(super) fn check_generation(
    retrieval: &AtlasRetrievalService,
    expected: &str,
) -> AppServiceResult<String> {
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

fn check_offset(offset: usize, page_size: usize) -> AppServiceResult<()> {
    if !offset.is_multiple_of(page_size) || offset > u32::MAX as usize - page_size {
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

fn find(
    retrieval: &mut AtlasRetrievalService,
    text: &str,
    offset: usize,
    omit_spellcasting_indexes: bool,
) -> AppServiceResult<(Vec<ProgressionMatchView>, Option<usize>)> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 180 {
        return Err(AppServiceError::invalid_request(
            "Enter a progression subject name of up to 180 characters.",
        ));
    }
    let normalized = normalize_record_name(text);
    let mut matches = Vec::new();
    let candidates = requirement_candidates(retrieval, None)?;
    let mut skill_groups = BTreeMap::<_, Vec<_>>::new();
    let companions = companion_nodes(false)?
        .into_iter()
        .map(RequirementCandidate::new);
    for candidate in candidates.into_values().chain(companions) {
        let ProgressionSubject::Requirement { key } = &candidate.node.subject else {
            continue;
        };
        if omit_spellcasting_indexes && is_spellcasting_index(key) {
            continue;
        }
        if let Some((skill, _)) = skill_rank(key) {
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
            matches.push((
                tier,
                node_label,
                FinderMatch::Requirement(Box::new(candidate)),
            ));
        }
    }
    for ((tier, label), mut ranks) in skill_groups {
        ranks.sort_by_key(|node| match &node.subject {
            ProgressionSubject::Requirement { key } => {
                skill_rank(key).map(|(_, rank)| rank_index(rank))
            }
            _ => None,
        });
        matches.push((
            tier,
            label.clone(),
            FinderMatch::Skill(ProgressionMatchView::Skill { label, ranks }),
        ));
    }
    matches.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));

    let mut ranked = retrieval
        .ranked_record_names(text, &has_progression())?
        .into_iter()
        .map(|(tier, key)| (tier, FinderMatch::Record(key)))
        .collect::<Vec<_>>();
    // Preserve the lane and stable within-tier order before applying the mixed offset.
    ranked.extend(matches.into_iter().map(|(tier, _, view)| (tier, view)));
    ranked.sort_by_key(|(tier, _)| *tier);
    let next = (ranked.len() > offset + PAGE_SIZE).then_some(offset + PAGE_SIZE);
    let selected = ranked
        .into_iter()
        .skip(offset)
        .take(PAGE_SIZE)
        .collect::<Vec<_>>();
    let summaries = super::record_summaries(
        retrieval,
        selected.iter().filter_map(|(_, matched)| match matched {
            FinderMatch::Record(key) => Some(key),
            FinderMatch::Requirement(candidate) => candidate.context_owner.as_ref(),
            FinderMatch::Skill(_) => None,
        }),
    )?;
    let page = selected
        .into_iter()
        .map(|(_, matched)| match matched {
            FinderMatch::Record(key) => summaries
                .get(&key)
                .map(|summary| record_match(retrieval, summary))
                .ok_or_else(|| {
                    atlas_search::SearchError::artifact_contract_violation(format!(
                        "missing progression search summary for {key}"
                    ))
                }),
            FinderMatch::Requirement(candidate) => Ok(candidate.into_match(retrieval, &summaries)),
            FinderMatch::Skill(view) => Ok(view),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((page, next))
}

enum FinderMatch {
    Record(RecordKey),
    Requirement(Box<RequirementCandidate>),
    Skill(ProgressionMatchView),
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

fn record_match(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> ProgressionMatchView {
    let node = graph::record_node(retrieval, record);
    let description = node
        .identity
        .as_ref()
        .map(|identity| format!("{} · {}", identity.kind, identity.source));
    ProgressionMatchView::Subject {
        node: Box::new(node),
        description,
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

fn ranks(skill: &ProficiencySubject) -> AppServiceResult<Vec<ProgressionSubjectView>> {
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
    node: ProgressionSubjectView,
    context_owner: Option<RecordKey>,
    linked_record: Option<RecordKey>,
    names: BTreeSet<String>,
}

impl RequirementCandidate {
    fn new(node: ProgressionSubjectView) -> Self {
        let mut names = BTreeSet::from([node.label.clone()]);
        if let Some(atlas_app_model::ProgressionRequirementBody::Companion { capability }) =
            &node.fact
        {
            names.insert(companion_label(*capability).to_owned());
        }
        Self {
            node,
            context_owner: None,
            linked_record: None,
            names,
        }
    }

    fn context(&self, summaries: &BTreeMap<RecordKey, SourceRecordSummary>) -> Option<String> {
        self.context_owner
            .as_ref()
            .and_then(|key| summaries.get(key))
            .map(record_title)
    }

    fn into_node(mut self, retrieval: &AtlasRetrievalService) -> ProgressionSubjectView {
        self.node.navigation = self
            .linked_record
            .as_ref()
            .map(|key| navigation(key, retrieval));
        self.node
    }

    fn into_match(
        self,
        retrieval: &AtlasRetrievalService,
        summaries: &BTreeMap<RecordKey, SourceRecordSummary>,
    ) -> ProgressionMatchView {
        let kind = match &self.node.fact {
            Some(
                atlas_app_model::ProgressionRequirementBody::Proficiency { .. }
                | atlas_app_model::ProgressionRequirementBody::DistinctSkills { .. },
            ) => "Proficiency requirement",
            Some(atlas_app_model::ProgressionRequirementBody::Companion { .. }) => {
                "Companion requirement"
            }
            _ => "Requirement",
        };
        let description = self
            .context(summaries)
            .map_or_else(|| kind.to_owned(), |context| format!("{kind} · {context}"));
        ProgressionMatchView::Subject {
            node: Box::new(self.into_node(retrieval)),
            description: Some(description),
        }
    }
}

fn general_companion(
    fact: Option<&atlas_app_model::ProgressionRequirementBody>,
) -> AppServiceResult<Option<Box<ProgressionSubjectView>>> {
    use atlas_app_model::ProgressionRequirementBody;
    use atlas_domain::{CompanionCapability, CompanionKind};
    let Some(ProgressionRequirementBody::Condition {
        condition:
            atlas_domain::BuildCondition::QualifiedCompanion(
                atlas_domain::QualifiedCompanionRequirement::Has {
                    companion,
                    qualification: Some(_),
                },
            ),
    }) = fact
    else {
        return Ok(None);
    };
    let capability = match companion {
        CompanionKind::Animal => CompanionCapability::AnimalCompanion,
        CompanionKind::Construct => CompanionCapability::ConstructCompanion,
        _ => return Ok(None),
    };
    // These canonical subjects always resolve, even without a local provider.
    graph::companion_node(capability).map(Box::new).map(Some)
}

fn companion_label(capability: atlas_domain::CompanionCapability) -> &'static str {
    use atlas_domain::CompanionCapability::*;
    match capability {
        Familiar => "Familiar",
        AnimalCompanion => "Animal companion",
        ConstructCompanion => "Construct companion",
    }
}

fn companion_nodes(browse: bool) -> AppServiceResult<Vec<ProgressionSubjectView>> {
    [
        CompanionCapability::Familiar,
        CompanionCapability::AnimalCompanion,
        CompanionCapability::ConstructCompanion,
    ]
    .iter()
    .map(|capability| {
        let mut node = graph::companion_node(*capability)?;
        if browse {
            node.label = companion_label(*capability).to_owned();
        }
        Ok(node)
    })
    .collect()
}

fn attribute_context(
    retrieval: &AtlasRetrievalService,
    key: &str,
) -> AppServiceResult<Option<atlas_app_model::ProgressionAttributeView>> {
    let Some((attribute, minimum)) = atlas_record::progression::attribute_minimum(key) else {
        return Ok(None);
    };
    let mut modifiers = retrieval.attribute_modifiers(attribute)?;
    modifiers.insert(minimum, key.into());
    Ok(Some(atlas_app_model::ProgressionAttributeView {
        title: format!("{} prerequisites", super::attribute_name(attribute)),
        minimum,
        modifiers: modifiers
            .into_iter()
            .map(|(minimum, key)| atlas_app_model::ProgressionModifierView { minimum, key })
            .collect(),
    }))
}

/// Historical spell/element keys each project to exactly one possible
/// destination. Require a byte-for-byte witness at an indexed leaf there.
/// Never treat a user-supplied owner or spell qualifier as a new fact.
fn resolve_legacy_key(
    retrieval: &AtlasRetrievalService,
    request: &str,
) -> AppServiceResult<Option<String>> {
    use atlas_record::progression::{legacy_subject_candidate, legacy_subject_key};
    if request.len() > 4096 {
        return Err(not_found());
    }
    let Some(key) = legacy_subject_candidate(request) else {
        return Ok(None);
    };
    let evidence = retrieval.progression_subject_evidence(Some(&key))?;
    let owners = evidence.occurrences.keys().cloned().collect::<Vec<_>>();
    for (owner, record) in retrieval.read_progressions(&owners)? {
        let Some(paths) = evidence.occurrences.get(&owner) else {
            continue;
        };
        for (index, clause) in record.requirements.iter().enumerate() {
            let mut witnessed = false;
            clause.visit_nodes(index, |expression, path, _, _| {
                if paths.contains_key(path)
                    && legacy_subject_key(&owner, expression).as_deref() == Some(request)
                {
                    witnessed = true;
                }
            });
            if witnessed {
                return Ok(Some(key));
            }
        }
    }
    Err(not_found())
}

fn resolve_requirement(
    retrieval: &AtlasRetrievalService,
    visit: &graph::SubjectVisit<'_>,
) -> AppServiceResult<RequirementCandidate> {
    let key = visit.key;
    if let Some((attribute, minimum)) = atlas_record::progression::attribute_minimum(key) {
        let expression =
            atlas_record::progression::EntryCondition::Test(EntryTest::AttributeMinimum {
                attribute,
                minimum,
            });
        return Ok(RequirementCandidate::new(ProgressionSubjectView {
            related: vec![],
            spell_search: None,
            visit_scope: None,
            option_count: None,
            qualifications: Vec::new(),
            facts: Vec::new(),
            subject: ProgressionSubject::Requirement { key: key.into() },
            identity: None,
            label: format!("{} {minimum:+}", super::attribute_name(attribute)),
            fact: Some(super::requirement_facts::body(&expression)),
            level: None,
            navigation: None,
        }));
    }
    if let Some((skill, rank)) = proficiency_rank(key) {
        return Ok(RequirementCandidate::new(graph::rank_node(
            key, &skill, rank,
        )));
    }
    if let Some(capability) = companion_capability(key) {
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
    let mut candidates = BTreeMap::new();
    let mut skills = BTreeMap::<_, ProficiencySubject>::new();
    // Resolve virtual subjects once per key, even when many leaves use them.
    let mut authored = evidence.subjects;
    authored.retain(|key| {
        if let Some((skill, rank)) = skill_rank(key) {
            if matches!(&skill,ProficiencySubject::Lore{name} if evidence.restricted_lore.contains(name)){
               candidates.insert(key.clone(), RequirementCandidate::new(graph::rank_node(key,&skill,rank)));
               return false;
            }
            skills.insert(skill_name(&skill).to_owned(), skill);
            return false;
        }
        if let Some((subject, rank)) = proficiency_rank(key) {
            candidates.insert(
                key.clone(),
                RequirementCandidate::new(graph::rank_node(key, &subject, rank)),
            );
            return false;
        }
        companion_capability(key).is_none()
    });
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
            if let ProgressionSubject::Requirement { key } = &node.subject {
                candidates.insert(key.clone(), RequirementCandidate::new(node));
            }
        }
    }
    let mut occurrences = evidence.occurrences;
    for paths in occurrences.values_mut() {
        paths.retain(|_, key| authored.contains(key));
    }
    occurrences.retain(|_, paths| !paths.is_empty());
    for (owner, key, label) in finder_requirement_labels(retrieval, &occurrences)? {
        let candidate = accumulate_requirement(&mut candidates, &key, label);
        candidate.context_owner = owner;
    }
    for key in authored {
        if let Some(target) = atlas_record::progression::capability(&key) {
            candidates.entry(key.clone()).or_insert_with(|| {
                RequirementCandidate::new(graph::capability_node(&key, &target))
            });
        }
    }
    Ok(candidates)
}

fn accumulate_requirement<'a>(
    candidates: &'a mut BTreeMap<String, RequirementCandidate>,
    key: &str,
    node: RequirementLabel,
) -> &'a mut RequirementCandidate {
    let label = format!(
        "{}{}",
        node.label,
        node.link_suffix.as_deref().unwrap_or_default()
    );
    let candidate = candidates.entry(key.to_owned()).or_insert_with(|| {
        let mut candidate = RequirementCandidate::new(ProgressionSubjectView {
            related: vec![],
            spell_search: None,
            visit_scope: None,
            option_count: None,
            qualifications: Vec::new(),
            facts: Vec::new(),
            identity: None,
            subject: ProgressionSubject::Requirement {
                key: key.to_owned(),
            },

            label: label.clone(),
            level: None,
            navigation: None,
            fact: node.fact,
        });
        candidate.linked_record = node.target.clone();
        candidate
    });
    candidate.names.insert(label);
    candidate.names.extend(node.alias);
    if node.target.is_some() {
        candidate.names.insert(node.label);
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::super::open_graph_fixture;
    use super::*;
    use atlas_search::test_support::record;
    use serde_json::json;

    #[test]
    fn a_renamed_spell_is_findable_under_both_names_with_its_access_condition() {
        // The abbreviated prerequisite fixture also owns a pinned spell benefit.
        let mut dedication = record(
            "feats-srd",
            "Item",
            json!({
                "_id":"5Cm2TYHzoO2DbQNM","type":"feat","name":"Reanimator Dedication",
                "system":{"category":"class","level":{"value":2},
                    "description":{"value":"<p>@UUID[Compendium.pf2e.spells-srd.Item.Summon Undead]</p>"},
                    "prerequisites":{"value":[
                    {"value":"able to cast animate dead with a spell slot"}
                ]}}
            }),
        );
        dedication.content_hash =
            "d92e3a84a1a34042229708c5bcf4c7a31710c3ff0add545361030bae3dff2cef".into();
        let (mut reader, _artifact) = open_graph_fixture(vec![
            record(
                "spells-srd",
                "Item",
                json!({
                    "_id":"9WGeBwIIbbUuWKq0","type":"spell","name":"Summon Undead",
                    "system":{"level":{"value":1},"traits":{"value":["concentrate","manipulate","summon"],"traditions":["arcane","divine","occult"]}}
                }),
            ),
            dedication,
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"OtherSummon00001","type":"feat","name":"Other Summoner",
                    "system":{"category":"class","prerequisites":{"value":[
                        {"value":"ability to cast summon undead"}
                    ]}}
                }),
            ),
        ]);
        let mut matches = |query| {
            find(&mut reader, query, 0, false)
                .unwrap()
                .0
                .into_iter()
                .filter_map(|m| match m {
                    ProgressionMatchView::Subject { node, .. }
                        if matches!(node.subject, ProgressionSubject::Requirement { .. }) =>
                    {
                        Some(node.label)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let slot = "Can cast Summon Undead from a spell slot";
        assert_eq!(matches("Summon Undead"), ["Can cast Summon Undead", slot]);
        assert_eq!(matches("animate dead"), [slot]);
    }

    #[test]
    fn shared_subjects_retain_every_witness_and_only_admit_verified_old_links() {
        use atlas_app_model::ProgressionRequirementBody as Body;
        use atlas_domain::{CastingRequirement, SpellQualification};
        use atlas_record::progression::legacy_subject_key;
        let shield = "spells-srd:TVKNbcgTee19PXZR";
        for reverse in [false, true] {
            let mut entries = vec![record(
                "spells-srd",
                "Item",
                json!({
                    "_id":"TVKNbcgTee19PXZR","type":"spell","name":"Shield",
                    "system":{"traits":{"value":["cantrip"]}}
                }),
            )];
            let mut old_keys = Vec::new();
            for (index, clause) in [
                "ability to cast shield",
                "you can cast the shield cantrip",
                "exactly one kinetic element",
                "exactly one kinetic element",
                "two or more kinetic elements",
            ]
            .iter()
            .enumerate()
            {
                let id = format!("feat{:012}", if reverse { 4 - index } else { index });
                old_keys.push(format!("feats-srd:{id}").parse::<RecordKey>().unwrap());
                entries.push(record(
                    "feats-srd",
                    "Item",
                    json!({
                        "_id":id, "type":"feat","name":format!("Example {index}"),
                        "system":{"category":"class","traits":{"value":["kineticist"]},
                            "prerequisites":{"value":[{"value":clause}]}}
                    }),
                ));
            }
            let (reader, _artifact) = open_graph_fixture(entries);
            let subjects = requirement_candidates(&reader, None).unwrap();
            let previous = |i: usize| {
                let owner = &old_keys[i];
                let clause = &reader
                    .read_progression(owner)
                    .unwrap()
                    .unwrap()
                    .requirements[0];
                legacy_subject_key(owner, &clause.expression).unwrap()
            };
            let resolve = |old: &str| resolve_legacy_key(&reader, old).unwrap().unwrap();
            let old = previous(1);
            let spell = resolve(&old);
            assert!(resolve_legacy_key(&reader, &spell).unwrap().is_none());
            let candidate = &subjects[&spell];
            assert_eq!(candidate.node.label, "Can cast Shield");
            assert!(candidate.names.contains("Can cast the Shield cantrip"));
            assert!(matches!(
                &candidate.node.fact,
                Some(Body::Casting {
                    requirement: CastingRequirement::NamedSpell {
                        qualification: None,
                        ..
                    }
                })
            ));
            let page = |key: &str, direction| {
                graph::requirement_page(&reader, key, direction, 0, None).unwrap()
            };
            let incoming = page(&spell, ProgressionPathDirection::Incoming);
            assert_eq!(incoming.links.len(), 1);
            assert_eq!(
                incoming.links[0].neighbor.subject,
                ProgressionSubject::Record {
                    record_key: shield.into()
                }
            );
            let outgoing = page(&spell, ProgressionPathDirection::Outgoing);
            assert_eq!(outgoing.dependents.len(), 2);
            let mut qualifiers = Vec::new();
            for dependent in outgoing.dependents {
                let leaf = &dependent.requirements[0];
                assert_eq!(leaf.subject_key.as_ref(), Some(&spell));
                assert_eq!(leaf.label, "Can cast Shield");
                assert!(leaf.source_location.is_some());
                let Body::Casting {
                    requirement: CastingRequirement::NamedSpell { qualification, .. },
                } = &leaf.body
                else {
                    panic!("expected spell evidence")
                };
                qualifiers.push(*qualification);
            }
            assert!(qualifiers.contains(&None));
            assert!(qualifiers.contains(&Some(SpellQualification::Cantrip)));
            let one = resolve(&previous(2));
            assert_eq!(one, resolve(&previous(3)));
            assert_ne!(one, resolve(&previous(4)));
            assert!(subjects[&one].context_owner.is_none());
            assert_eq!(
                page(&one, ProgressionPathDirection::Outgoing)
                    .dependents
                    .len(),
                2
            );
            for fabricated in [
                old.replace("cantrip", "focus"),
                format!("{old} "),
                previous(2).replace(&old_keys[2].to_string(), &old_keys[4].to_string()),
            ] {
                assert_eq!(
                    resolve_legacy_key(&reader, &fabricated)
                        .unwrap_err()
                        .into_app_error()
                        .code,
                    AppErrorCode::RecordNotFound
                );
            }
        }
    }

    #[test]
    fn only_direct_qualified_companions_link_to_a_general_subject() {
        use atlas_app_model::ProgressionRequirementBody as Fact;
        use atlas_domain::CompanionQualification as Qualification;
        use atlas_domain::{CompanionCapability, CompanionKind::*};
        let condition = |companion, qualification| Fact::Condition {
            condition: atlas_domain::BuildCondition::QualifiedCompanion(
                atlas_domain::QualifiedCompanionRequirement::Has {
                    companion,
                    qualification,
                },
            ),
        };
        let horse = condition(Animal, Some(Qualification::Horse {}));
        assert_eq!(
            *general_companion(Some(&horse)).unwrap().unwrap(),
            graph::companion_node(CompanionCapability::AnimalCompanion).unwrap()
        );
        let construct = condition(Construct, Some(Qualification::Advanced {}));
        assert_eq!(
            *general_companion(Some(&construct)).unwrap().unwrap(),
            graph::companion_node(CompanionCapability::ConstructCompanion).unwrap()
        );
        for fact in [
            condition(Animal, None),
            condition(Pet, Some(Qualification::Wings {})),
            condition(Eidolon, Some(Qualification::Wings {})),
            condition(DragonAnimal, Some(Qualification::Mature {})),
            Fact::AnyOf {
                children: [horse, construct]
                    .into_iter()
                    .enumerate()
                    .map(|(index, body)| {
                        serde_json::from_value(
                            json!({"body":body,"label":"Companion","path":format!("/{index}")}),
                        )
                        .unwrap()
                    })
                    .collect(),
            },
        ] {
            assert!(general_companion(Some(&fact)).unwrap().is_none());
        }
    }

    #[test]
    fn short_companion_names_rank_with_exact_records_before_prefixes_and_do_not_repeat() {
        let entries = (0..=PAGE_SIZE).map(|n| {
            let title = if n == 0 { "Familiar".to_owned() } else { format!("Familiar option {n}") };
            record("feats-srd", "Item", json!({
                "_id": format!("feat{n:012}"), "type": "feat", "name": title,
                "system": {"category":"skill","prerequisites":{"value":[{"value":"trained in Medicine"}]}}
            }))
        }).collect();
        let (mut retrieval, _artifact) = open_graph_fixture(entries);
        let mut labels = |query, offset| {
            let (page, more) = find(&mut retrieval, query, offset, false).unwrap();
            let names = page
                .into_iter()
                .map(|entry| match entry {
                    ProgressionMatchView::Subject { node, .. } => node.label,
                    _ => panic!("expected a subject"),
                })
                .collect::<Vec<_>>();
            (names, more)
        };
        let (first, next) = labels("familiar", 0);
        assert_eq!(&first[..2], ["Familiar", "A familiar"]);
        assert_eq!(next, Some(PAGE_SIZE));
        assert_eq!(first.len(), PAGE_SIZE);
        let (rest, end) = labels("familiar", next.unwrap());
        assert_eq!(end, None);
        assert_eq!(rest.len(), 2);
        assert_eq!(
            first.into_iter().chain(rest).collect::<BTreeSet<_>>().len(),
            PAGE_SIZE + 2
        );
        for (query, expected) in [
            ("a familiar", "A familiar"),
            ("animal companion", "An animal companion"),
            ("construct companion", "A construct companion"),
        ] {
            assert_eq!(labels(query, 0).0[0], expected);
        }
    }

    #[test]
    fn spell_indexes_are_not_proficiencies_or_spell_lists() {
        for tradition in ["arcane", "divine", "occult", "primal"] {
            let subject = format!(
                r#"{{"kind":"capability","target":{{"kind":"spellcasting","tradition":"{tradition}"}}}}"#
            );
            assert!(is_spellcasting_index(&subject));
            assert!(!is_spellcasting_index(
                &subject.replace("spellcasting", "spell_list")
            ));
        }
        assert!(is_spellcasting_index(
            r#"{"kind":"capability","target":{"kind":"spellcasting_rule"}}"#
        ));
        assert!(!is_spellcasting_index(
            r#"{"kind":"proficiency","minimum":"expert","subject":{"kind":"spellcasting"}}"#
        ));
    }
}
