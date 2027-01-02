mod contributions;
use super::paths::contributions::Input;
use super::{
    companion_record, dependents, display_level, navigation, occurrence, path_page,
    proficiency_rank_label, project_matched_page, qualification, record_summaries, record_title,
    requirement_facts,
};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    ProgressionConnectionScope as Scope, ProgressionGraphLinkView, ProgressionGraphPageView,
    ProgressionPathAccessKind, ProgressionPathAccessView, ProgressionPathDirection,
    ProgressionRelatedSubjectView, ProgressionRouteEvidenceKind, ProgressionSubject,
    ProgressionSubjectView,
};
use atlas_domain::GuardTest;
use atlas_domain::{Capability, CompanionCapability, Effect, RecordKey, SourceRecordSummary};
use atlas_record::{
    progression::{
        ProficiencyRank, ProficiencySubject, STANDARD_SKILLS, companion_capability,
        companion_subject_key, skill_rank, skill_rank_subject_key,
    },
    source_content::SourceContentLocator,
};
use atlas_search::{AtlasRetrievalService, CompanionAnchor, SourceRelationshipDirection};
pub(super) use contributions::contribution_links;
use std::collections::{BTreeMap, BTreeSet};

use ProgressionSubject::{Record, Requirement};

pub(super) const REQUIREMENT_PAGE_SIZE: usize = 100;

fn directions(direction: ProgressionPathDirection) -> SourceRelationshipDirection {
    match direction {
        ProgressionPathDirection::Incoming => SourceRelationshipDirection::Incoming,
        ProgressionPathDirection::Outgoing => SourceRelationshipDirection::Outgoing,
    }
}

pub(super) fn requirement_page(
    retrieval: &AtlasRetrievalService,
    key: &str,
    direction: ProgressionPathDirection,
    offset: usize,
    scope: Option<Scope>,
) -> AppServiceResult<ProgressionGraphPageView> {
    let visit = subject_visit(retrieval, key, scope)?
        .ok_or_else(|| AppServiceError::invalid_request("Invalid progression subject."))?;
    subject_paths(&visit, direction, offset)
}

/// Admission and both sides of a subject overview share the same checked
/// rank. An indexed subject can exist without supporting ordinary increases.
pub(super) struct SubjectVisit<'a> {
    retrieval: &'a AtlasRetrievalService,
    pub(super) key: &'a str,
    scope: Option<Scope>,
    ordinary_rank: Option<(ProficiencySubject, ProficiencyRank)>,
}

pub(super) fn subject_visit<'a>(
    retrieval: &'a AtlasRetrievalService,
    key: &'a str,
    scope: Option<Scope>,
) -> AppServiceResult<Option<SubjectVisit<'a>>> {
    if key.len() > 4096 {
        return Ok(None);
    }
    let mut visit = SubjectVisit {
        retrieval,
        key,
        scope,
        ordinary_rank: None,
    };
    let indexed = retrieval.has_progression_subject(key)?;
    let allow_steps = scope.is_none_or(|scope| scope == Scope::RankChanges);
    if indexed && !allow_steps {
        return Ok(Some(visit));
    }
    let Some((subject, rank)) = skill_rank(key) else {
        return Ok((indexed
            || companion_capability(key).is_some()
            || atlas_record::progression::attribute_minimum(key).is_some())
        .then_some(visit));
    };
    match &subject {
        ProficiencySubject::Skill { name } => {
            if !indexed && !STANDARD_SKILLS.contains(&name.as_str()) {
                return Ok(None);
            }
        }
        ProficiencySubject::Lore { name } => {
            if retrieval.lore_increases_restricted(name)? {
                return Ok(indexed.then_some(visit));
            }
            if !indexed && !has_other_rank(retrieval, &subject, rank)? {
                return Ok(None);
            }
        }
        _ => return Ok(indexed.then_some(visit)),
    }
    if allow_steps {
        visit.ordinary_rank = Some((subject, rank));
    }
    Ok(Some(visit))
}

fn has_other_rank(
    retrieval: &AtlasRetrievalService,
    subject: &ProficiencySubject,
    current: ProficiencyRank,
) -> AppServiceResult<bool> {
    for rank in [
        ProficiencyRank::Trained,
        ProficiencyRank::Expert,
        ProficiencyRank::Master,
        ProficiencyRank::Legendary,
    ] {
        if rank == current {
            continue;
        }
        let candidate = skill_rank_subject_key(subject.clone(), rank).map_err(invalid_artifact)?;
        if retrieval.has_progression_subject(&candidate)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Options<'a> {
    pub spell_source: Option<&'a super::choices::RecordBinding>,
    pub choices: Option<&'a atlas_search::BuildCatalog>,
    pub contributions: Option<&'a super::paths::Contributions>,
    pub selection: Option<&'a std::collections::BTreeSet<RecordKey>>,
    pub membership_only: bool,
    pub ancestry_only: bool,
    pub input: Option<Input>,
    pub browse_selections: bool,
    pub native_pools: bool,
    pub witnesses_only: bool,
    pub skip_casting: bool,
}

pub(super) fn record_paths(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    direction: ProgressionPathDirection,
    offset: usize,
    scope: Option<Scope>,
    limit: usize,
    options: Options<'_>,
) -> AppServiceResult<ProgressionGraphPageView> {
    if !retrieval.is_pf2e_record(key) {
        return Ok(ProgressionGraphPageView::default());
    }
    let mut response = ProgressionGraphPageView::default();
    let outgoing = direction == ProgressionPathDirection::Outgoing;
    let ancestry_only = options.ancestry_only;
    let scope = if ancestry_only && outgoing {
        if scope.is_some_and(|s| s != Scope::NativeAncestry) {
            return Ok(response);
        }
        Some(Scope::NativeAncestry)
    } else {
        scope
    };
    let mut selection = super::page::Selection::default();
    if scope == Some(Scope::Requirements) && direction == ProgressionPathDirection::Outgoing {
        let page = dependents(retrieval, key, offset, limit)?;
        response.next_offset = page.next_offset;
        response.dependents = page.entries;
        return Ok(response);
    }
    if scope.is_none_or(|scope| scope == Scope::Records) {
        let paths = path_page(retrieval, key, direction, offset, limit, options)?;
        response.next_offset = paths.next_offset;
        response.prompts = paths.prompts;
        response.record_routes = paths.entries;
    }
    let source_direction = directions(direction);
    let probe = options
        .choices
        .and_then(|catalog| catalog.direction_probe(key));
    let benefits = direction == ProgressionPathDirection::Incoming || !options.membership_only;
    if options.choices.is_none() && scope.is_none_or(|scope| scope == Scope::NativeAncestry) {
        let native = retrieval.native_ancestry_connections(key, source_direction, offset, limit)?;
        if native.has_more {
            response.next_offset = Some(offset + limit);
        }
        let records = record_summaries(
            retrieval,
            native.entries.iter().map(|entry| &entry.neighbor),
        )?;
        for entry in native.entries {
            let Some(record) = records.get(&entry.neighbor) else {
                continue;
            };
            if ancestry_only && outgoing && entry.feat.is_none() {
                continue;
            }
            let neighbor = record_node(retrieval, record);
            let connection = match entry.feat {
                Some(feat) => {
                    let label = retrieval.trait_label(&feat.trait_key);
                    let mut route = occurrence::native_ancestry(
                        &feat,
                        &entry.heritage,
                        label.filter(|_| options.native_pools),
                    );
                    if !options.native_pools
                        && let Some(label) = label
                    {
                        route.notes.push(format!("{label} ancestry feat pool"));
                    }
                    ProgressionGraphLinkView {
                        contribution: None,
                        neighbor,
                        route: ProgressionPathAccessView::Access(Box::new(route)),
                    }
                }
                None => link(
                    neighbor,
                    ProgressionPathAccessKind::HeritageChoice {},
                    if direction == ProgressionPathDirection::Incoming {
                        "Heritage of"
                    } else {
                        "Heritage choice"
                    },
                    None,
                    Origin::Field(evidence(entry.heritage, "/system/ancestry/uuid".into())),
                    Vec::new(),
                    retrieval,
                ),
            };
            response.links.push(connection);
        }
        selection.summaries.extend(records);
    }
    if benefits
        && scope.is_none_or(|scope| scope == Scope::DeclaredGrants)
        && probe.is_none_or(|p| p.declared)
    {
        let declared = retrieval.read_declared_grant_paths(key, source_direction, offset, limit)?;
        if declared.has_more {
            response.next_offset = Some(offset + limit);
        }
        if !declared.entries.is_empty() {
            let records = record_summaries(
                retrieval,
                declared
                    .entries
                    .iter()
                    .flat_map(|p| {
                        std::iter::once(p.neighbor(source_direction))
                            .chain(
                                p.award
                                    .receipt
                                    .contributor
                                    .iter()
                                    .flat_map(|c| [&c.producer, &p.owner]),
                            )
                            .chain(
                                p.award
                                    .receipt
                                    .substitution
                                    .as_ref()
                                    .map(|pair| &pair.original),
                            )
                    })
                    .chain((direction == ProgressionPathDirection::Incoming).then_some(key)),
            )?;
            let grant_notes = retrieval.companion_grant_notes(
                &declared
                    .entries
                    .iter()
                    .map(|p| &p.award.receipt.target)
                    .collect(),
            )?;
            // The page groups receipts by neighbor. Supporting witnesses describe
            // the same award and don't warrant a second declaration label.
            let repeated = declared
                .entries
                .chunk_by(|a, b| a.neighbor(source_direction) == b.neighbor(source_direction))
                .filter(|group| group.len() > 1)
                .map(|group| group[0].neighbor(source_direction).clone())
                .collect::<BTreeSet<_>>();
            for path in declared.entries {
                let Some(record) = records.get(path.neighbor(source_direction)) else {
                    continue;
                };
                let receipt = &path.award.receipt;
                if outgoing
                    && options
                        .contributions
                        .is_some_and(|filter| !filter.permits_receipt(receipt))
                {
                    continue;
                }
                let printed_level = records.get(&receipt.target).and_then(display_level);
                let mut fields = vec![receipt.field.clone()];
                fields.extend(path.award.proof.supporting.iter().cloned());
                let identity = declaration_identity(receipt, &path.award.proof.supporting);
                let witnesses = fields.into_iter().map(|field| {
                    let occurrence = (field == atlas_record::progression::access::description())
                        .then_some(receipt.occurrence.as_deref())
                        .flatten();
                    occurrence::evidence_view(
                        ProgressionRouteEvidenceKind::Grant,
                        &evidence(path.owner.clone(), field),
                        occurrence,
                    )
                });
                let offered = receipt.role == atlas_domain::ReceiptRole::Offer;
                let mut route = occurrence::occurrence(
                    &path.owner,
                    &receipt.target,
                    &identity,
                    printed_level,
                    atlas_app_model::ProgressionAccessMechanismView::DeclaredGrant {},
                    path.award.timing.earliest_level.map(|level| {
                        if offered {
                            atlas_app_model::ProgressionRouteLevelView::Offered { level }
                        } else {
                            atlas_app_model::ProgressionRouteLevelView::Granted { level }
                        }
                    }),
                    witnesses,
                );
                if let Some(note) = grant_notes.get(&(path.owner.clone(), receipt.target.clone())) {
                    route.notes.push(note.clone());
                }
                if offered {
                    route.kind = atlas_app_model::ProgressionAccessRole::Offer;
                    route.label = "Choice".into();
                } else if repeated.contains(&record.key) {
                    if receipt.field.starts_with("/system/items/") {
                        route.label = "Listed item".into();
                    } else if receipt.field.starts_with("/system/rules/") {
                        route.label = "Grant rule".into();
                    }
                }
                let contribution =
                    contributions::context(retrieval, &records, &path.owner, receipt, None)?;
                selection.terms.insert(
                    route.id.clone(),
                    super::page::Terms::Award(Box::new(path.award)),
                );
                response.links.push(ProgressionGraphLinkView {
                    contribution,
                    neighbor: record_node(retrieval, record),
                    route: ProgressionPathAccessView::Access(Box::new(route)),
                });
            }
            selection.summaries.extend(records);
        }
    }
    // A reduced member supplies inputs to other providers even when the
    // ordinary benefits of that member do not apply on this path.
    if (benefits || options.input.is_some())
        && scope.is_none_or(|scope| scope == Scope::Outcomes)
        && (outgoing || probe.is_none_or(|p| p.incoming_outcomes))
    {
        let incoming = direction == ProgressionPathDirection::Incoming;
        // The scoped class List already receives its totals via ClassAdvancement.
        // Graph inspectors show changes and paths without a full casting table.
        if benefits && !incoming && offset == 0 && !options.witnesses_only && !options.skip_casting
        {
            response.casting = crate::presentation::class_reader::casting::for_record(
                retrieval,
                key,
                scope.is_none(),
            )?;
        }
        let anchor = key.to_string();
        let mut page = retrieval.read_outcome_paths(
            (!incoming).then_some(key),
            incoming.then_some(anchor.as_str()),
            offset,
            limit,
        )?;
        if page.has_more {
            response.next_offset = Some(offset + limit);
        }
        if let Some(input) = options.input
            && !incoming
        {
            page.contributions.retain(|path| input.permits(path));
        }
        response.contributions = contribution_links(
            retrieval,
            std::mem::take(&mut page.contributions),
            &mut response.prompts,
        )?;
        if !benefits {
            page = Default::default();
        }
        if options.witnesses_only {
            page.diagnostics.clear();
            page.unresolved.clear();
            page.grants.clear();
        }
        for diagnostic in page.diagnostics {
            let Some(text) = super::outcomes::diagnostic(diagnostic.reason) else {
                continue;
            };
            response.source_notes.push(source_note(
                key,
                diagnostic.field,
                text.into(),
                atlas_app_model::ProgressionOutcomeSectionKind::Proficiencies,
            ));
        }
        for schedule in page.unresolved {
            response.source_notes.push(source_note(
                key,
                schedule.field,
                format!(
                    "{} Check the cited spellcasting rules for the exact schedule.",
                    schedule.written
                ),
                atlas_app_model::ProgressionOutcomeSectionKind::Spellcasting,
            ));
        }
        let mut keys = outcome_keys(&page.entries)?;
        let mut blocks = Vec::with_capacity(page.grants.len());
        for (part, mut grant) in page.grants {
            super::page::include_prompts(
                &mut response.prompts,
                key,
                std::mem::take(&mut grant.prompts),
            );
            if grant.ranks().next().is_none() {
                let mut block =
                    contributions::block(key, part, grant, &page.entries, &page.rank_routes)?;
                if !incoming && let Some(filter) = options.contributions {
                    let rejected = page
                        .entries
                        .iter()
                        .filter(|path| !filter.permits(&path.outcome))
                        .map(outcome_id)
                        .collect::<BTreeSet<_>>();
                    block.destinations.retain(|id| !rejected.contains(id));
                    for step in &mut block.grant.steps {
                        step.effects.retain(|effect| filter.permits(effect));
                    }
                    block.grant.steps.retain(|step| !step.effects.is_empty());
                }
                if !block.destinations.is_empty() {
                    response.grants.push(block);
                }
                continue;
            }
            let block = super::outcomes::RankBlock::new(grant, |(s, e)| {
                page.rank_routes
                    .get(&atlas_domain::EffectAddress(part, s, e))
                    .map(|&i| outcome_id(&page.entries[i]))
            });
            keys.extend(block.grant.inherited_from.iter().cloned());
            keys.extend(block.grant.equipment.iter().map(|e| e.record.clone()));
            for step in &block.grant.steps {
                for effect in &step.effects {
                    match effect {
                        atlas_domain::Effect::Receive(r) => {
                            keys.insert(r.target.clone());
                        }
                        atlas_domain::Effect::Proficiency(rank) => {
                            let view = block
                                .grant
                                .rank(step, rank)
                                .ok_or_else(|| invalid_artifact("missing rank slot"))?;
                            effect_keys(rank, view.activation, view.availability, &mut keys)?;
                        }
                        _ => {}
                    }
                }
            }
            blocks.push(block);
        }
        for p in &page.entries {
            if let Effect::Receive(g) = &p.outcome {
                keys.extend(g.contributor.iter().map(|e| e.producer.clone()));
                keys.insert(p.record.clone());
                keys.insert(g.target.clone());
            }
        }
        if !incoming && let Some(filter) = options.contributions {
            filter.include_spell_input(&mut keys);
        }
        let records = record_summaries(retrieval, keys.iter())?;
        for block in blocks {
            response.grants.push(super::outcomes::grant_view(
                key, block, retrieval, &records,
            )?);
        }
        let covered = response
            .grants
            .iter()
            .map(|grant| grant.id.as_str())
            .collect::<BTreeSet<_>>();
        let mut entries = page.entries;
        if !incoming {
            // These inputs are an unordered pool. Keep decision, role and member
            // order, but display groups by name instead of Foundry record key.
            for decision in entries.chunk_by_mut(|a, b| {
                matches!((&a.outcome, &b.outcome), (Effect::Receive(x), Effect::Receive(y))
                    if x.field == y.field && x.contributor.is_some() && y.contributor.is_some())
            }) {
                if decision.len() > 1 {
                    decision.sort_by_cached_key(|path| match &path.outcome {
                        Effect::Receive(r) => r.contributor.as_ref().map(|input| {
                            (
                                records.get(&input.producer).map(record_title),
                                input.producer.clone(),
                            )
                        }),
                        _ => None,
                    });
                }
            }
        }
        if !incoming && !options.witnesses_only {
            use atlas_domain::{CapabilityGuard, Condition, GuardTest};
            for path in &entries {
                if let Some(Condition::Test(GuardTest::Capability {
                    test: CapabilityGuard::ClassTradition { source, .. },
                })) = &path.condition
                    && let Effect::Advancement(change) = &path.outcome
                {
                    response.source_notes.push(source_note(
                        key,
                        change.field().to_owned(),
                        super::outcomes::list_instruction(*source),
                        atlas_app_model::ProgressionOutcomeSectionKind::Spellcasting,
                    ));
                    // One prior choice determines the base list on this feature.
                    break;
                }
            }
        }
        for mut path in entries {
            if !incoming
                && options
                    .contributions
                    .is_some_and(|filter| !filter.permits(&path.outcome))
            {
                continue;
            }
            super::page::include_prompts(
                &mut response.prompts,
                &path.record,
                std::mem::take(&mut path.prompts),
            );
            let neighbor = match &path.outcome {
                Effect::Proficiency(g) => rank_node(&path.subject, &g.subject, g.rank),
                Effect::Advancement(a) => capability_node(&path.subject, &a.target()),
                Effect::Receive(g) => {
                    let Some(record) = records.get(if incoming { &path.record } else { &g.target })
                    else {
                        continue;
                    };
                    record_node(retrieval, record)
                }
            };
            response.links.push(outcome_link(
                neighbor,
                path,
                &records,
                retrieval,
                &covered,
                if incoming {
                    None
                } else {
                    options.contributions
                },
            )?);
        }
    }
    if benefits
        && scope.is_none_or(|s| s == Scope::CompanionAccess)
        && probe.is_none_or(|p| p.companion_choices)
    {
        let choices =
            retrieval.companion_choices(key, source_direction, offset, limit, options.choices)?;
        if choices.has_more {
            response.next_offset = Some(offset + limit);
        }
        let records = record_summaries(
            retrieval,
            choices
                .entries
                .iter()
                .map(|entry| entry.neighbor(source_direction)),
        )?;
        for entry in choices.entries {
            let Some(record) = records.get(entry.neighbor(source_direction)) else {
                continue;
            };
            let step = entry.step;
            let restriction = entry.restriction;
            let choice = super::companion_edge(step.kind);
            let mut notes: Vec<_> = restriction.into_iter().collect();
            if let atlas_app_model::CompanionEdgeView::SpecialChoice { level } = choice {
                notes.push(format!("Select as a level {level} class feat without the druid or Leaf Order requirements."));
            } else if let Some(limit) = step.selection_limit() {
                notes.push(limit.to_owned());
            }
            response.links.push(link(
                record_node(retrieval, record),
                ProgressionPathAccessKind::CompanionChoice { choice },
                "Companion choice",
                None,
                Origin::Pair(&key.to_string()),
                notes,
                retrieval,
            ));
        }
    }
    if benefits
        && direction == ProgressionPathDirection::Outgoing
        && scope.is_none_or(|scope| scope == Scope::CompanionAccess)
        && probe.is_none_or(|p| p.companion_provider)
    {
        companion_links(
            retrieval,
            CompanionAnchor::Provider(key),
            &key.to_string(),
            offset,
            limit,
            &mut response,
        )?;
    }
    let offered = options
        .spell_source
        .filter(|_| outgoing)
        .zip(options.choices)
        .map(|(binding, catalog)| {
            super::choices::spell_source::resolve(retrieval, catalog, binding, &selection)
        })
        .transpose()?;
    let checked = qualification::project(
        retrieval,
        response
            .links
            .iter_mut()
            .filter_map(|link| match &mut link.route {
                ProgressionPathAccessView::Access(route) => Some(route.as_mut()),
                ProgressionPathAccessView::Relation(_) => None,
            }),
        selection,
    )?;
    if let Some(offers) = offered {
        offers.project(&mut response);
    }
    for (owner, prompts) in checked.prompts {
        super::page::include_prompts(&mut response.prompts, owner, prompts);
    }
    Ok(response)
}

pub(super) fn subject_paths(
    visit: &SubjectVisit<'_>,
    direction: ProgressionPathDirection,
    offset: usize,
) -> AppServiceResult<ProgressionGraphPageView> {
    subject_paths_limit(visit, direction, offset, REQUIREMENT_PAGE_SIZE)
}

/// A List page can reserve places for additional, verified fact providers.
/// Here both the limit and the offset refer only to the ordinary stream.
pub(super) fn subject_paths_limit(
    visit: &SubjectVisit<'_>,
    direction: ProgressionPathDirection,
    offset: usize,
    limit: usize,
) -> AppServiceResult<ProgressionGraphPageView> {
    let mut response = ProgressionGraphPageView::default();
    let retrieval = visit.retrieval;
    let key = visit.key;
    let scope = visit.scope;
    let rank_change = visit
        .ordinary_rank
        .as_ref()
        .and_then(|(subject, rank)| rank_step(*rank, direction).map(|step| (subject, step)));
    // Reserve a place for the rank change in the first page's row budget.
    let rank_rows = usize::from(rank_change.is_some());
    let first_rank_row = if offset == 0 { rank_rows } else { 0 };
    let page_size = limit - first_rank_row;
    let record_offset = offset.saturating_sub(rank_rows);
    if direction == ProgressionPathDirection::Outgoing
        && scope.is_none_or(|scope| scope == Scope::Requirements)
    {
        let dependents = retrieval.read_subject_dependents(key, record_offset, page_size)?;
        let projected = project_matched_page(
            retrieval,
            dependents
                .entries
                .into_iter()
                .map(|entry| (entry.record_key, entry.leaf_paths))
                .collect(),
            offset + first_rank_row,
            dependents.has_more,
            Some(key),
        )?;
        response.dependents = projected.entries;
        response.next_offset = projected.next_offset;
    } else if direction == ProgressionPathDirection::Incoming {
        if offset == 0 && scope.is_none_or(|scope| scope == Scope::References) {
            let references = retrieval.read_subject_references(key)?;
            for record in record_summaries(retrieval, references.iter())?.into_values() {
                response.links.push(link(
                    record_node(retrieval, &record),
                    ProgressionPathAccessKind::Reference {},
                    "Referenced record",
                    None,
                    Origin::Pair(key),
                    Vec::new(),
                    retrieval,
                ));
            }
        }
        if scope.is_none_or(|scope| scope == Scope::CompanionAccess)
            && let Some(capability) = companion_capability(key)
        {
            companion_links(
                retrieval,
                CompanionAnchor::Capability(capability),
                key,
                offset,
                page_size,
                &mut response,
            )?;
        }
        if (atlas_record::progression::proficiency_rank(key).is_some()
            || atlas_record::progression::capability(key).is_some())
            && scope.is_none_or(|scope| scope == Scope::Outcomes)
        {
            let mut paths =
                retrieval.read_outcome_paths(None, Some(key), record_offset, page_size.max(1))?;
            // The rank transition can consume the last remaining List slot.
            // Probe for continuation without advancing the outcome stream.
            if page_size == 0 {
                paths.has_more = !paths.entries.is_empty();
                paths.entries.clear();
            }
            if paths.has_more {
                response.next_offset = Some(offset + limit);
            }
            let mut keys = outcome_keys(&paths.entries)?;
            keys.extend(paths.entries.iter().map(|p| p.record.clone()));
            let records = record_summaries(retrieval, keys.iter())?;
            for mut path in paths.entries {
                if let Some(record) = records.get(&path.record) {
                    super::page::include_prompts(
                        &mut response.prompts,
                        &path.record,
                        std::mem::take(&mut path.prompts),
                    );
                    response.links.push(outcome_link(
                        record_node(retrieval, record),
                        path,
                        &records,
                        retrieval,
                        &BTreeSet::new(),
                        None,
                    )?);
                }
            }
        }
    }

    if offset == 0
        && let Some((subject, (adjacent, level))) = rank_change
    {
        let adjacent_key =
            skill_rank_subject_key(subject.clone(), adjacent).map_err(invalid_artifact)?;
        response.links.push(link(
            rank_node(&adjacent_key, subject, adjacent),
            ProgressionPathAccessKind::RankIncrease {},
            "Standard skill increase",
            level,
            Origin::Pair(key),
            Vec::new(),
            retrieval,
        ));
    }
    Ok(response)
}

fn rank_step(
    rank: ProficiencyRank,
    direction: ProgressionPathDirection,
) -> Option<(ProficiencyRank, Option<u8>)> {
    use ProficiencyRank::{Expert, Legendary, Master, Trained};
    use ProgressionPathDirection::{Incoming, Outgoing};
    let (from, to) = match (rank, direction) {
        (Expert, Incoming) | (Trained, Outgoing) => (Trained, Expert),
        (Master, Incoming) | (Expert, Outgoing) => (Expert, Master),
        (Legendary, Incoming) | (Master, Outgoing) => (Master, Legendary),
        (Trained, Incoming) | (Legendary, Outgoing) => return None,
    };
    Some((
        if direction == Incoming { from } else { to },
        to.skill_increase_minimum(),
    ))
}

pub(super) fn rank_node(
    key: &str,
    subject: &ProficiencySubject,
    rank: ProficiencyRank,
) -> ProgressionSubjectView {
    let name = super::proficiency_subject_label(subject);
    ProgressionSubjectView {
        related: vec![],
        spell_search: None,
        visit_scope: None,
        option_count: None,
        qualifications: Vec::new(),
        facts: Vec::new(),
        identity: None,
        subject: Requirement { key: key.into() },
        label: format!("{} in {name}", proficiency_rank_label(rank)),
        level: None,
        navigation: None,
        fact: Some(requirement_facts::proficiency(subject, rank)),
    }
}

pub(super) fn capability_node(key: &str, target: &Capability) -> ProgressionSubjectView {
    ProgressionSubjectView {
        related: vec![],
        spell_search: crate::presentation::class_reader::spell_search::browse(target),
        visit_scope: None,
        option_count: None,
        qualifications: Vec::new(),
        facts: Vec::new(),
        identity: None,
        subject: Requirement { key: key.into() },
        label: super::outcomes::target_label(target),
        level: None,
        navigation: None,
        fact: None,
    }
}

fn source_note(
    owner: &RecordKey,
    field: String,
    text: String,
    heading: atlas_app_model::ProgressionOutcomeSectionKind,
) -> atlas_app_model::ProgressionSourceNoteView {
    atlas_app_model::ProgressionSourceNoteView {
        location: crate::projection::content_location(evidence(owner.clone(), field)),
        text,
        heading: super::outcomes::section(heading),
    }
}

fn declaration_identity(receipt: &atlas_domain::Receipt, supporting: &[String]) -> String {
    let mut id = format!("declared-grant:{}", receipt.field);
    for field in supporting {
        id.push('|');
        id.push_str(field);
    }
    if let Some(at) = &receipt.occurrence {
        id.push_str(at);
    }
    id
}

pub(super) fn outcome_id(path: &atlas_search::OutcomePath) -> String {
    if let Effect::Receive(r) = &path.outcome
        && r.lane == atlas_domain::ReceiptLane::Declared
    {
        return occurrence::occurrence_id(
            &path.record.to_string(),
            &path.subject,
            &declaration_identity(r, &path.declaration_support),
        );
    }
    format!("outcome:{}:{}:{}", path.record, path.ordinal, path.subject)
}

// Gather referenced records before rendering a page, including compact grants
// that have no concrete outgoing route.
fn outcome_keys(paths: &[atlas_search::OutcomePath]) -> AppServiceResult<BTreeSet<RecordKey>> {
    let mut keys = BTreeSet::new();
    for path in paths {
        keys.extend(path.inherited_from.iter().cloned());
        if let (Effect::Proficiency(p), Some(context)) = (&path.outcome, &path.rank_context) {
            effect_keys(p, &path.condition, &context.availability, &mut keys)?;
        }
    }
    Ok(keys)
}

pub(super) fn prior_selection_keys(
    guard: &atlas_domain::ActivationCondition,
    keys: &mut BTreeSet<RecordKey>,
) -> AppServiceResult<()> {
    use atlas_domain::ActivationCondition as Condition;
    match guard {
        Condition::Test(GuardTest::PriorSelection { providers, .. }) => {
            for key in providers {
                keys.insert(RecordKey::parse(key).map_err(invalid_artifact)?);
            }
        }
        Condition::All(terms) | Condition::Any(terms) => {
            for term in terms {
                prior_selection_keys(term, keys)?;
            }
        }
        Condition::Not(child) => prior_selection_keys(child, keys)?,
        _ => {}
    }
    Ok(())
}

fn effect_keys(
    p: &atlas_domain::ProficiencyOutcome,
    activation: &Option<atlas_domain::ActivationCondition>,
    availability: &Option<atlas_domain::ActivationCondition>,
    keys: &mut BTreeSet<RecordKey>,
) -> AppServiceResult<()> {
    if let Some(pair) = &p.with_replacement {
        keys.insert(pair.replacement.clone());
    }
    for guard in [&p.eligibility, activation, availability]
        .into_iter()
        .flatten()
    {
        prior_selection_keys(guard, keys)?;
    }
    if let Some(feature) = p.stage.as_ref().and_then(|s| s.feature.as_ref()) {
        keys.insert(RecordKey::parse(feature).map_err(invalid_artifact)?);
    }
    Ok(())
}

fn outcome_link(
    neighbor: ProgressionSubjectView,
    path: atlas_search::OutcomePath,
    records: &BTreeMap<RecordKey, SourceRecordSummary>,
    retrieval: &AtlasRetrievalService,
    covered: &BTreeSet<&str>,
    filter: Option<&super::paths::Contributions>,
) -> AppServiceResult<ProgressionGraphLinkView> {
    let contribution = match &path.outcome {
        Effect::Receive(r) => {
            contributions::context(retrieval, records, &path.record, r, path.picks)?
        }
        _ => None,
    };
    let (label, level, field, mut notes, selection) = match (&path.outcome, &path.rank_context) {
        (Effect::Proficiency(p), Some(context)) => (
            "Grants proficiency",
            // The effect preserves the source threshold. Route labels refer
            // to when this provider can actually supply the scheduled rank.
            match (p.level, path.timing.trigger) {
                (Some(_), atlas_domain::OutcomeTrigger::Acquisition) => path.timing.earliest_level,
                _ => p.level,
            },
            p.field.clone(),
            super::outcomes::notes(&path.record, p, context, &path.condition, records),
            p.selection,
        ),
        (Effect::Advancement(a), None) => {
            let (verb, notes) = super::outcomes::change_notes(
                a,
                path.condition.as_ref(),
                matches!(neighbor.subject, Requirement { .. }),
            );
            (
                verb,
                a.scheduled_level(path.timing),
                a.field().to_owned(),
                notes,
                a.selection(path.condition.as_ref()),
            )
        }
        (Effect::Receive(g), None) => {
            let earlier = g
                .contributor
                .as_ref()
                .ok_or_else(|| invalid_artifact("missing earlier choice on indexed receipt"))?;
            let producer = records.get(&earlier.producer).map(record_title);
            (
                if g.role == atlas_domain::ReceiptRole::Offer {
                    "Offers"
                } else {
                    "Conditionally grants"
                },
                path.timing.earliest_level,
                g.field.clone(),
                super::outcomes::deferred_notes(earlier, producer.as_deref()),
                g.role
                    .contributed_selection()
                    .ok_or_else(|| invalid_artifact("invalid contribution role"))?,
            )
        }
        _ => return Err(invalid_artifact("rank context disagrees with its effect").into()),
    };
    let id = outcome_id(&path);
    let inherited_from = if matches!(neighbor.subject, Record { .. })
        && let Some(source) = &path.inherited_from
    {
        let record = records.get(source).ok_or_else(|| {
            invalid_artifact(format!("Missing inherited proficiency source {source}"))
        })?;
        Some(record_node(retrieval, record))
    } else {
        None
    };
    let (spell_input, prior_terms) = filter.and_then(|f| f.spell_input(&path.outcome)).unzip();
    if let Some(input) = &spell_input
        && let Some(note) =
            super::outcomes::bound_spell_note(&path.record, input, &path.outcome, records)
    {
        notes = vec![note];
        notes.extend(prior_terms.flatten());
    }
    let spell_address = if matches!(&path.outcome, Effect::Advancement(effect) if matches!(effect.as_ref(), atlas_domain::Advancement::Spell(_)))
    {
        let atlas_domain::EffectAddress(part, step, effect) = path.address;
        Some(format!("{}/{part}/{step}/{effect}", path.record))
    } else {
        None
    };
    let outcome = Box::new(atlas_app_model::ProgressionOutcomeView {
        spell_input,
        spell_address,
        spell_search: crate::presentation::class_reader::spell_search::cantrips(&path.outcome),
        inherited_from,
        grant_id: path
            .rank_context
            .as_ref()
            .map(|context| format!("{}:{}", path.record, context.grant_key))
            .or_else(|| contribution.as_ref().map(|c| c.decision_id.clone()))
            .filter(|id| covered.contains(id.as_str())),
        selection,
        presentation: super::outcomes::presentation(&path, &id),
        timing: path.timing,
        effect: path.outcome,
        rank_context: path.rank_context,
        condition: path.condition,
    });
    let kind = ProgressionPathAccessKind::Effect { outcome };
    let mut result = link(
        neighbor,
        kind,
        label,
        level,
        Origin::Outcome(id, evidence(path.record, field)),
        notes,
        retrieval,
    );
    result.contribution = contribution;
    Ok(result)
}

pub(super) fn companion_node(
    capability: CompanionCapability,
) -> AppServiceResult<ProgressionSubjectView> {
    let label = match capability {
        CompanionCapability::Familiar => "A familiar",
        CompanionCapability::AnimalCompanion => "An animal companion",
        CompanionCapability::ConstructCompanion => "A construct companion",
    };
    let key = companion_subject_key(capability).map_err(invalid_artifact)?;
    Ok(ProgressionSubjectView {
        related: vec![],
        spell_search: None,
        visit_scope: None,
        option_count: None,
        qualifications: Vec::new(),
        facts: Vec::new(),
        identity: None,
        subject: Requirement { key },
        label: label.into(),
        level: None,
        navigation: None,
        fact: Some(atlas_app_model::ProgressionRequirementBody::Companion { capability }),
    })
}

fn companion_links(
    retrieval: &AtlasRetrievalService,
    anchor: CompanionAnchor<'_>,
    owner: &str,
    offset: usize,
    limit: usize,
    response: &mut ProgressionGraphPageView,
) -> AppServiceResult<()> {
    let incoming = matches!(anchor, CompanionAnchor::Capability(_));
    let page = retrieval.companion_page(anchor, offset, limit)?;
    if page.has_more {
        response.next_offset = Some(offset + limit);
    }
    let records = record_summaries(
        retrieval,
        page.entries.iter().map(|(_, provider)| &provider.key),
    )?;
    for (capability, provider) in page.entries {
        let Some(summary) = records.get(&provider.key) else {
            continue;
        };
        let Some(record) = companion_record(retrieval, summary, &provider) else {
            continue;
        };
        let neighbor = if incoming {
            record_node(retrieval, summary)
        } else {
            companion_node(capability)?
        };
        response.links.push(link(
            neighbor,
            ProgressionPathAccessKind::CompanionAccess {
                companion_provider: Box::new(record),
            },
            if provider.special {
                "Special companion access"
            } else {
                "Companion access"
            },
            None,
            Origin::Pair(owner),
            vec![],
            retrieval,
        ));
    }
    Ok(())
}

pub(super) fn record_node(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> ProgressionSubjectView {
    ProgressionSubjectView {
        related: vec![],
        spell_search: None,
        visit_scope: None,
        option_count: None,
        qualifications: Vec::new(),
        facts: Vec::new(),
        identity: Some(super::record_identity(record)),
        subject: Record {
            record_key: record.key.to_string(),
        },
        label: record_title(record),
        level: display_level(record),
        navigation: Some(navigation(&record.key, retrieval)),
        fact: None,
    }
}

fn evidence(record: RecordKey, field: String) -> SourceContentLocator {
    SourceContentLocator {
        record,
        field,
        owners: Vec::new(),
    }
}

/// A declaration has a source field. Inferred relationships are identified
/// by their two subjects, in either traversal direction.
enum Origin<'a> {
    Field(SourceContentLocator),
    Outcome(String, SourceContentLocator),
    Pair(&'a str),
}

fn link(
    neighbor: ProgressionSubjectView,
    kind: ProgressionPathAccessKind,
    label: &str,
    level: Option<u8>,
    origin: Origin<'_>,
    notes: Vec<String>,
    retrieval: &AtlasRetrievalService,
) -> ProgressionGraphLinkView {
    let (id, evidence) = match origin {
        Origin::Outcome(id, locator) => (id, Some(locator)),
        Origin::Field(source) => (
            format!("{kind:?}:{}:{}", source.record, source.field),
            Some(source),
        ),
        Origin::Pair(anchor) => {
            let other = match &neighbor.subject {
                Record { record_key } => record_key.as_str(),
                Requirement { key }
                | atlas_app_model::ProgressionSubject::Pool { key }
                | atlas_app_model::ProgressionSubject::Choice { key } => key.as_str(),
            };
            let mut pair = [anchor, other];
            pair.sort_unstable();
            let [a, b] = pair;
            let name = match &kind {
                ProgressionPathAccessKind::CompanionAccess { .. } => "CompanionAccess".to_owned(),
                _ => format!("{kind:?}"),
            };
            (format!("{name}:{}:{a}{b}", a.len()), None)
        }
    };
    let evidence_location = evidence.clone().map(crate::projection::content_location);
    ProgressionGraphLinkView {
        contribution: None,
        neighbor,
        route: ProgressionPathAccessView::Relation(Box::new(ProgressionRelatedSubjectView {
            id,
            kind,
            label: label.into(),
            level,
            evidence: evidence.map(|locator| {
                let mut destination = crate::definitions::record_navigation(
                    locator.record,
                    locator.owners,
                    retrieval.source_fingerprint(),
                );
                if matches!(
                    locator.field.as_str(),
                    "/system/description/value" | "/text/content"
                ) {
                    destination.field = Some(locator.field);
                }
                destination
            }),
            evidence_location,
            notes,
        })),
    }
}

pub(super) fn invalid_artifact(error: impl ToString) -> atlas_search::SearchError {
    atlas_search::SearchError::artifact_contract_violation(error.to_string())
}

/// A graph route carries its own provider heading, even on a continuation.
/// Use the admitted provider record and its checked occurrences.
pub(super) fn section_headings(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    page: &mut ProgressionGraphPageView,
) {
    use atlas_app_model::ProgressionAccessMechanismView as Mechanism;
    let heritage = record
        .source_type
        .as_value()
        .is_some_and(|kind| kind == "heritage");
    let dedication = super::directory::is_archetype(record);
    let links = page
        .links
        .iter_mut()
        .filter_map(|link| match &mut link.route {
            ProgressionPathAccessView::Access(route) => Some(route.as_mut()),
            ProgressionPathAccessView::Relation(_) => None,
        });
    for route in links.chain(
        page.record_routes
            .iter_mut()
            .flat_map(|row| &mut row.routes),
    ) {
        route.section_heading = match &route.mechanism {
            Mechanism::AncestryFeat { trait_key, .. } if heritage => Some(format!(
                "{} feats",
                retrieval.trait_label(trait_key).unwrap_or(trait_key)
            )),
            Mechanism::FixedGrant {} => route
                .award
                .as_ref()
                .filter(|award| award.receipt.spell.is_some())
                .and_then(|_| {
                    super::qualification::spell_heading(
                        &record.key,
                        retrieval.spell_selector(&record.key).ok().flatten(),
                    )
                })
                .or_else(|| dedication.then(|| "Granted by the dedication".to_owned())),
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::open_graph_fixture;
    use atlas_search::test_support::{input, open_input_fixture, record};
    use serde_json::json;

    #[test]
    fn earlier_selection_notes_resolve_the_referenced_providers_in_declared_order() {
        use atlas_domain::{
            ActivationCondition as Guard, ProficiencyOutcome, ProficiencyRank, ProficiencySubject,
        };
        let data = input(["Woodland Training", "Coastal Training"].into_iter().enumerate().map(|(i,name)| {
            record("feats-srd","Item",json!({"_id":format!("PriorChoice0000{i}"),"type":"feat","name":name,"system":{}}))
        }).collect(),false);
        let providers = data
            .records
            .iter()
            .map(|item| item.record.key().to_string())
            .collect();
        let (retrieval, _artifact) = open_input_fixture(data).unwrap();
        let mut effect = ProficiencyOutcome::fixed(
            "/system/rules/1".into(),
            ProficiencySubject::Skill {
                name: "Survival".into(),
            },
            ProficiencyRank::Expert,
        );
        let owner = RecordKey::parse("feats-srd:0123456789ABCDEF").unwrap();
        let previous = Guard::Test(GuardTest::PriorSelection {
            providers,
            flag: "training".into(),
            value: "survival".into(),
        });
        effect.eligibility = Some(Guard::Not(Box::new(previous.clone())));
        let mut keys = BTreeSet::new();
        let context = super::super::outcomes::tests::context();
        effect_keys(&effect, &None, &context.availability, &mut keys).unwrap();
        let records = record_summaries(&retrieval, keys.iter()).unwrap();
        assert_eq!(
            super::super::outcomes::notes(&owner, &effect, &context, &None, &records),
            ["Applies if you didn’t choose Survival for Woodland Training or Coastal Training."]
        );
        effect.eligibility = Some(previous);
        assert_eq!(
            super::super::outcomes::notes(&owner, &effect, &context, &None, &records),
            ["Applies if you chose Survival for Woodland Training or Coastal Training."]
        );
        assert_eq!(
            super::super::outcomes::notes(&owner, &effect, &context, &None, &BTreeMap::new()),
            ["Check the original description for when this proficiency applies."]
        );
    }

    #[test]
    fn declared_routes_preserve_distinct_levels_and_repeat_identity_in_both_directions() {
        use atlas_app_model::ProgressionRouteLevelView as Level;
        let grant =
            json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Quickened Casting"});
        let records = vec![
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"udGP9jMEOyipkA7n","name":"Spell Acceleration","type":"feat","system":{
                        "category":"class","level":{"value":12},"rules":[grant],
                        "prerequisites":{"value":[{"value":"Time Mage Dedication"}]}
                    }
                }),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"z2ptq23nNBOeEI7H","name":"Quickened Casting","type":"feat",
                    "system":{"category":"class","level":{"value":10},"rules":[]}
                }),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"RepeatProvider01","name":"Another source","type":"feat",
                    "system":{"category":"class","level":{"value":8},"rules":[grant,grant]}
                }),
            ),
        ];
        let provider = records[0].record.key().clone();
        let target = records[1].record.key().clone();
        let (reader, _artifact) = open_graph_fixture(records);
        reader.reset_read_metrics();
        let read = |key, direction, offset| {
            record_paths(
                &reader,
                key,
                direction,
                offset,
                Some(Scope::DeclaredGrants),
                1,
                Default::default(),
            )
            .unwrap()
        };
        let forward = read(&provider, ProgressionPathDirection::Outgoing, 0);
        let occurrence = forward.links[0].route.occurrence().unwrap();
        assert_eq!(occurrence.printed_level, Some(10));
        assert_eq!(occurrence.distinct_printed_level(), Some(10));
        assert_eq!(occurrence.route_level, Some(Level::Granted { level: 12 }));
        assert_eq!(
            occurrence.evidence[0].location.field,
            "/system/rules/0/uuid"
        );
        let reverse = read(&target, ProgressionPathDirection::Incoming, 0);
        assert_eq!(reverse.links.len(), 2);
        for link in &reverse.links {
            assert_eq!(link.route.occurrence().unwrap().label, "Grant rule");
        }
        assert_ne!(reverse.links[0].route.id(), reverse.links[1].route.id());
        assert_eq!(reverse.next_offset, Some(1));
        let second = read(&target, ProgressionPathDirection::Incoming, 1);
        assert_eq!(second.links.len(), 1);
        assert_eq!(second.links[0].route.occurrence().unwrap(), occurrence);
        assert_eq!(second.next_offset, None);
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }

    #[test]
    fn capability_links_share_one_identity_and_do_not_create_skill_steps() {
        let records = vec![
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"ExampleSight0001","type":"feat","name":"Clear sight",
                    "system":{"rules":[{"key":"Sense","selector":"darkvision","predicate":["self:effect:rage"]}]}
                }),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"G1BPXzTzrUE4IndV","type":"feat","name":"Defy the Darkness",
                    "system":{"category":"ancestry","level":{"value":5},"prerequisites":{"value":[{"value":"darkvision"}]}}
                }),
            ),
        ];
        let key = records[0].record.key().clone();
        let (retrieval, _artifact) = open_graph_fixture(records);
        let page = record_paths(
            &retrieval,
            &key,
            ProgressionPathDirection::Outgoing,
            0,
            Some(Scope::Outcomes),
            10,
            Default::default(),
        )
        .unwrap();
        assert_eq!(page.links.len(), 1);
        let forward = &page.links[0];
        assert_eq!(forward.neighbor.label, "Darkvision");
        let Requirement { key } = &forward.neighbor.subject else {
            panic!("missing virtual capability")
        };
        let reverse =
            requirement_page(&retrieval, key, ProgressionPathDirection::Incoming, 0, None).unwrap();
        assert_eq!(reverse.links.len(), 1);
        assert_eq!(forward.route.id(), reverse.links[0].route.id());
        assert_eq!(forward.route, reverse.links[0].route);
        let ProgressionPathAccessView::Relation(route) = &forward.route else {
            panic!("missing condition")
        };
        assert_eq!(route.notes, ["Only while raging."]);
        let encoded = serde_json::to_value(route).unwrap();
        assert_eq!(encoded["outcome"]["effect"]["kind"], "advancement");
        assert_eq!(
            encoded["outcome"]["effect"]["value"]["value"]["lifetime"]["kind"],
            "temporary"
        );
        let outgoing =
            requirement_page(&retrieval, key, ProgressionPathDirection::Outgoing, 0, None).unwrap();
        assert!(outgoing.links.is_empty());
        assert_eq!(outgoing.dependents.len(), 1);
        assert_eq!(outgoing.dependents[0].title, "Defy the Darkness");
        assert_eq!(
            key,
            r#"{"condition":{"kind":"character","requirement":{"kind":"sense","sense":"darkvision"}},"kind":"build_condition"}"#
        );
    }

    #[test]
    fn focused_lore_reads_share_only_the_requested_training_evidence() {
        use ProficiencyRank::{Expert, Master, Trained};
        use ProgressionPathDirection::{Incoming, Outgoing};

        let key = |name: &str, rank| {
            skill_rank_subject_key(ProficiencySubject::Lore { name: name.into() }, rank).unwrap()
        };
        let records = ["Acting", "Bardic", "Warfare", "Forest", "Cave", "Sea"].into_iter()
                .enumerate()
                .map(|(index, skill)| {
                    if skill == "Acting" {
                        return record("backgrounds", "Item", json!({
                            "_id": "ActingTraining01", "type":"background", "name":"Unremarkable",
                            "system":{"trainedSkills":{"lore":["Acting Lore"],"value":[]}}
                        }));
                    }
                    let restricted = skill == "Bardic";
                    let description = if restricted {
                        "You gain training, and you can't increase your proficiency in Bardic Lore by any other means."
                    } else { "You gain training." };
                    let rank = if restricted {
                        "match(when(gte(@actor.system.skills.occultism.rank, 4), 2),1)"
                    } else {
                        "match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)"
                    };
                    record("feats-srd", "Item", json!({
                        "_id": if restricted { "uVXEZblPRuCyPRua".to_owned() } else { format!("LoreSource{index:06}") },
                        "type":"feat", "name":if restricted { "Bardic Lore".to_owned() } else { format!("{skill} Training") },
                        "system":{
                            "description":{"value":description},
                            "rules":[{"key":"ActiveEffectLike","mode":"override",
                               "path":format!("system.skills.{}-lore", skill.to_ascii_lowercase()),
                               "value":{"rank":rank}}]
                        }
                    }))
                }).collect();
        let (reader, _fixture) = open_graph_fixture(records);
        let all = reader.progression_subject_evidence(None).unwrap();
        assert_eq!(all.restricted_lore, BTreeSet::from(["Bardic Lore".into()]));
        let acting = key("Acting Lore", Expert);
        for (name, expected) in [("Bardic Lore", 0), ("Warfare Lore", 1)] {
            reader.reset_read_metrics();
            let subject = key(name, Expert);
            let visit = subject_visit(&reader, &subject, Some(Scope::RankChanges))
                .unwrap()
                .unwrap();
            for direction in [Incoming, Outgoing] {
                assert_eq!(
                    subject_paths(&visit, direction, 0).unwrap().links.len(),
                    expected
                );
            }
            assert_eq!(reader.read_metrics().source_body_decodes, 0);
        }
        assert!(
            subject_visit(&reader, &key("Bardic Lore", Master), None)
                .unwrap()
                .is_none()
        );
        reader.reset_read_metrics();
        assert!(
            subject_visit(&reader, &key("Absent Lore", Trained), None)
                .unwrap()
                .is_none()
        );
        let warfare = key("Warfare Lore", Expert);
        assert!(
            subject_visit(&reader, &warfare, Some(Scope::Outcomes))
                .unwrap()
                .is_some()
        );
        assert!(!reader.has_progression_subject(&acting).unwrap());
        let virtual_rank = subject_visit(&reader, &acting, None).unwrap().unwrap();
        for direction in [Incoming, Outgoing] {
            assert_eq!(
                subject_paths(&virtual_rank, direction, 0)
                    .unwrap()
                    .links
                    .len(),
                1
            );
        }
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }

    #[test]
    fn requirement_pages_count_rank_changes_and_keep_every_grant_path() {
        let records = (0..101)
            .map(|n| {
                let rule = json!({
                    "key": "ActiveEffectLike", "mode": "upgrade",
                    "path": "system.skills.medicine.rank", "value": 2
                });
                let rules = if n == 0 {
                    vec![rule.clone(), rule]
                } else {
                    vec![rule]
                };
                record(
                    "feats",
                    "Item",
                    json!({
                        "_id": format!("feat{n:012}"), "type": "feat",
                        "name": format!("Training {n:03}"),
                        "system": {
                            "category": "skill",
                            "prerequisites": {"value":[{"value":"expert in Medicine"}]},
                            "rules": rules
                        }
                    }),
                )
            })
            .collect::<Vec<_>>();
        let (retrieval, _artifact) = open_graph_fixture(records);
        let key = skill_rank_subject_key(
            ProficiencySubject::Skill {
                name: "Medicine".into(),
            },
            ProficiencyRank::Expert,
        )
        .unwrap();

        let incoming = requirement_page(
            &retrieval,
            &key,
            ProgressionPathDirection::Incoming,
            0,
            None,
        )
        .unwrap();
        assert_eq!(incoming.links.len(), 101);
        assert_eq!(incoming.links[0].neighbor.label, "Training 000");
        assert_eq!(incoming.links[1].neighbor.label, "Training 000");
        assert_ne!(incoming.links[0].route.id(), incoming.links[1].route.id());
        assert_eq!(incoming.links[99].neighbor.label, "Training 098");
        assert_eq!(incoming.links[100].neighbor.label, "Trained in Medicine");
        assert_eq!(incoming.next_offset, Some(100));
        let more = requirement_page(
            &retrieval,
            &key,
            ProgressionPathDirection::Incoming,
            incoming.next_offset.unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(more.links.len(), 2);
        assert_eq!(more.links[0].neighbor.label, "Training 099");
        assert_eq!(more.links[1].neighbor.label, "Training 100");
        assert_eq!(more.next_offset, None);

        let outgoing = requirement_page(
            &retrieval,
            &key,
            ProgressionPathDirection::Outgoing,
            0,
            None,
        )
        .unwrap();
        assert_eq!(outgoing.links[0].neighbor.label, "Master in Medicine");
        assert_eq!(outgoing.dependents.len(), 99);
        assert_eq!(outgoing.dependents[98].title, "Training 098");
        assert_eq!(outgoing.next_offset, Some(100));
        let more = requirement_page(
            &retrieval,
            &key,
            ProgressionPathDirection::Outgoing,
            outgoing.next_offset.unwrap(),
            None,
        )
        .unwrap();
        assert!(more.links.is_empty());
        assert_eq!(more.dependents.len(), 2);
        assert_eq!(more.dependents[0].title, "Training 099");
        assert_eq!(more.dependents[1].title, "Training 100");
        assert_eq!(more.next_offset, None);
    }

    #[test]
    fn special_companion_access_preserves_the_provider_restriction_in_both_directions() {
        let provider = record(
            "boons-and-curses",
            "Item",
            json!({"_id": "Ks1HaYEuSRybaq8U", "type": "feat", "name": "Calistria - Moderate Boon",
                   "system": {"category": "deityboon"}}),
        );
        let provider_key = provider.record.key().clone();
        let (retrieval, _artifact) = open_graph_fixture(vec![provider]);
        let familiar = companion_subject_key(CompanionCapability::Familiar).unwrap();
        let providers = requirement_page(
            &retrieval,
            &familiar,
            ProgressionPathDirection::Incoming,
            0,
            None,
        )
        .unwrap();
        let capabilities = record_paths(
            &retrieval,
            &provider_key,
            ProgressionPathDirection::Outgoing,
            0,
            None,
            super::super::PAGE_SIZE,
            Default::default(),
        )
        .unwrap();
        for (paths, neighbor) in [
            (providers, "Calistria - Moderate Boon"),
            (capabilities, "A familiar"),
        ] {
            let route = &paths
                .links
                .iter()
                .find(|link| link.neighbor.label == neighbor)
                .unwrap()
                .route;
            let ProgressionPathAccessView::Relation(route) = route else {
                panic!("expected companion link")
            };
            let ProgressionPathAccessKind::CompanionAccess {
                companion_provider: provider,
            } = &route.kind
            else {
                panic!("expected companion provider")
            };
            assert!(provider.incoming.is_none());
            assert!(route.notes.is_empty());
            assert_eq!(route.label, "Special companion access");
            assert_eq!(
                provider.label.as_deref(),
                Some("While in Calistria’s grace")
            );
        }
    }

    #[test]
    fn skill_expansion_matches_exact_leaves_and_returns_fixed_providers() {
        let records = vec![
            record(
                "feats",
                "Item",
                json!({
                    "_id":"medicdedication1","type":"feat","name":"Medic Dedication",
                    "system":{
                        "category":"skill","level":{"value":2},
                        "prerequisites":{"value":[{"value":"trained in Medicine or Nature"}]},
                        "rules":[{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.medicine.rank","value":2},
                                 {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":2,
                                  "predicate":["conditional"]}]
                    }
                }),
            ),
            record(
                "feats",
                "Item",
                json!({
                    "_id":"byanyskill000001","type":"feat","name":"Generic Training",
                    "system":{"category":"skill","prerequisites":{"value":[{"value":"trained in at least one skill"}]}}
                }),
            ),
            record(
                "feats",
                "Item",
                json!({
                    "_id":"clinictraining01","type":"feat","name":"Clinic Training",
                    "system":{
                        "category":"skill","level":{"value":2},
                        "prerequisites":{"value":[{"value":"trained in Medicine"},{"value":"expert in Nature"}]}
                    }
                }),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"studentofwater01","type":"feat","name":"Student of Water",
                    "system":{"category":"class","rules":[{
                        "key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.watersprint00001",
                        "predicate":[{"gte":["skill:athletics:rank",3]}]
                    }]}
                }),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"watersprint00001","type":"feat","name":"Water Sprint",
                    "system":{"category":"class"}
                }),
            ),
        ];
        let (retrieval, _artifact) = open_graph_fixture(records);
        let skill = ProficiencySubject::Skill {
            name: "Medicine".into(),
        };
        let trained = skill_rank_subject_key(skill.clone(), ProficiencyRank::Trained).unwrap();
        let expert = skill_rank_subject_key(skill, ProficiencyRank::Expert).unwrap();
        let forward = requirement_page(
            &retrieval,
            &trained,
            ProgressionPathDirection::Outgoing,
            0,
            None,
        )
        .unwrap();
        assert_eq!(forward.dependents.len(), 2);
        let entry = forward
            .dependents
            .iter()
            .find(|entry| entry.title == "Medic Dedication")
            .unwrap();
        assert_eq!(entry.witnesses.len(), 1);
        assert!(entry.witnesses[0].alternative);
        assert!(entry.condensable_match.is_none());
        let clinic = forward
            .dependents
            .iter()
            .find(|entry| entry.title == "Clinic Training")
            .unwrap();
        assert_eq!(
            clinic.condensable_match.as_ref(),
            Some(&clinic.witnesses[0].path)
        );
        assert_eq!(
            clinic.requirements[0].children()[1].label,
            "Expert in Nature"
        );
        assert!(forward.links.iter().any(|link| {
            link.neighbor.label == "Expert in Medicine"
                && matches!(&link.route, ProgressionPathAccessView::Relation(route) if route.kind == ProgressionPathAccessKind::RankIncrease {})
        }));
        let backward = requirement_page(
            &retrieval,
            &expert,
            ProgressionPathDirection::Incoming,
            0,
            None,
        )
        .unwrap();
        assert!(backward.links.iter().any(|link| {
            link.neighbor.label == "Medic Dedication"
                && matches!(&link.route, ProgressionPathAccessView::Relation(route) if matches!(route.outcome().map(|o|&o.effect), Some(atlas_domain::Effect::Proficiency(..))))
        }));
        assert!(backward.links.iter().any(|link| {
            link.neighbor.label == "Trained in Medicine"
                && matches!(&link.route, ProgressionPathAccessView::Relation(route) if route.kind == ProgressionPathAccessKind::RankIncrease {})
        }));
        let medic = RecordKey::parse("feats:medicdedication1").unwrap();
        let granted = record_paths(
            &retrieval,
            &medic,
            ProgressionPathDirection::Outgoing,
            0,
            None,
            super::super::PAGE_SIZE,
            Default::default(),
        )
        .unwrap();
        assert_eq!(
            granted
                .links
                .iter()
                .map(|link| link.neighbor.label.as_str())
                .collect::<Vec<_>>(),
            ["Expert in Medicine"]
        );
        let incoming_grant = backward
            .links
            .iter()
            .find(|link| link.neighbor.label == "Medic Dedication")
            .unwrap();
        assert_eq!(incoming_grant.route.id(), granted.links[0].route.id());
        let ProgressionPathAccessView::Relation(incoming) = &incoming_grant.route else {
            panic!("expected a focused effect")
        };
        let ProgressionPathAccessView::Relation(outgoing) = &granted.links[0].route else {
            panic!("expected a granted effect")
        };
        let focused = incoming.outcome().unwrap();
        let provider = outgoing.outcome().unwrap();
        assert_eq!(focused.grant_id, None);
        assert_eq!(
            provider.grant_id.as_deref(),
            Some(granted.grants[0].id.as_str())
        );
        let context = focused.rank_context.as_ref().unwrap();
        assert_eq!(provider.rank_context.as_ref(), Some(context));
        assert_eq!(context.grant_key, granted.grants[0].grant.key);
        assert_eq!(context.alternative, 0);
        assert_eq!(focused.effect, provider.effect);
        assert_eq!(focused.condition, provider.condition);
        let from_trained = forward
            .links
            .iter()
            .find(|link| link.neighbor.label == "Expert in Medicine")
            .unwrap();
        let to_expert = backward
            .links
            .iter()
            .find(|link| link.neighbor.label == "Trained in Medicine")
            .unwrap();
        assert_eq!(from_trained.route.id(), to_expert.route.id());
        let admitted = |key: &str| subject_visit(&retrieval, key, None).unwrap().is_some();
        let made_up = skill_rank_subject_key(
            ProficiencySubject::Skill {
                name: "Imaginary".into(),
            },
            ProficiencyRank::Trained,
        )
        .unwrap();
        assert!(!admitted(&made_up));
        assert!(!admitted("{"));
        let empty_attribute = r#"{"attribute":"charisma","kind":"attribute_minimum","minimum":6}"#;
        assert!(admitted(empty_attribute));
        assert!(!admitted(&empty_attribute.replace(":6", ":-1")));
        assert!(!admitted(&empty_attribute.replace("charisma", "speed")));
        assert!(!admitted(&empty_attribute.replace(":6", ": 6")));
        assert!(admitted(&expert));
        for (key, direction, neighbor) in [
            (
                "feats-srd:studentofwater01",
                ProgressionPathDirection::Outgoing,
                "Water Sprint",
            ),
            (
                "feats-srd:watersprint00001",
                ProgressionPathDirection::Incoming,
                "Student of Water",
            ),
        ] {
            let key = RecordKey::parse(key).unwrap();
            let paths = record_paths(
                &retrieval,
                &key,
                direction,
                0,
                None,
                super::super::PAGE_SIZE,
                Default::default(),
            )
            .unwrap();
            let grant = paths
                .links
                .iter()
                .find(|link| link.neighbor.label == neighbor)
                .unwrap();
            let occurrence = grant.route.occurrence().unwrap();
            assert_eq!(
                occurrence.kind,
                atlas_app_model::ProgressionAccessRole::DeclaredGrant
            );
            assert!(occurrence.notes.is_empty());
            let rule = occurrence
                .award
                .as_ref()
                .expect("missing grant declaration");
            assert!(
                matches!(rule.condition.as_ref(), Some(atlas_domain::ActivationCondition::Test(GuardTest::PriorRank{subject:atlas_domain::ProficiencySubject::Skill{name:skill}, rank:atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Master), comparison:atlas_domain::GrantComparison::AtLeast})) if skill=="Athletics")
            );
            assert!(grant.route.id().ends_with("/system/rules/0/uuid"));
        }
    }
}
