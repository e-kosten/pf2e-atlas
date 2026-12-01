mod access;

use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppErrorCode, AppRecoverableAction, CompanionAcquisitionView, CompanionOptionContextView,
    CompanionOptionView, CompanionProviderView, CompanionRouteView, ProgressionDirection,
    ProgressionEntryView, ProgressionInlineLinkView, ProgressionPageView, ProgressionPoolView,
    ProgressionRequest, ProgressionRequirementKind, ProgressionRequirementView, ProgressionView,
    ProgressionWitnessView, RecordProgressionHintView,
};
use atlas_domain::{CompanionCapability, RecordKey, SourceRecordSummary, normalize_record_name};
use atlas_record::progression::companions::{RouteKind, catalogs};
use atlas_record::progression::{
    Attribute, CastingRequirement, DistinctSkillSet, PrerequisiteExpression, ProficiencyRank,
    ProficiencySubject, ProgressionRecord, SkillGroup, SpellQualification, TraditionSkillSource,
};
use atlas_record::source_record::{ActorSave, ClassProficiency, SourceBackedRecord};
use atlas_search::{
    AtlasRetrievalService, GetRecordsRequest, PrerequisiteBranches, ProgressionPage,
};
use std::collections::{BTreeMap, BTreeSet};

const PAGE_SIZE: usize = 12;

impl AtlasAppService {
    pub fn record_progression(
        &self,
        request: ProgressionRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionView> {
        let selection = request.selection;
        if selection.selects_record_part() || selection.source_fingerprint.is_some() {
            return Err(AppServiceError::invalid_request(
                "Progression requires a whole compendium record.",
            ));
        }
        let key = RecordKey::parse(&selection.record_key).map_err(|error| {
            AppServiceError::new(AppErrorCode::InvalidRecordKey, error.to_string())
        })?;
        let direction = request.direction.unwrap_or_default();
        let offset = request.offset.unwrap_or_default();
        let overview = matches!(
            direction,
            ProgressionDirection::Overview | ProgressionDirection::Branch
        );
        if offset > i64::MAX as usize - PAGE_SIZE
            || (overview && offset != 0)
            || (direction == ProgressionDirection::Pool) != request.trait_key.is_some()
            || (direction == ProgressionDirection::AccessPool) != request.access_pool.is_some()
            || (matches!(
                direction,
                ProgressionDirection::AccessPool | ProgressionDirection::AccessRoutes
            ) && (!offset.is_multiple_of(PAGE_SIZE) || offset > u32::MAX as usize - PAGE_SIZE))
        {
            return Err(AppServiceError::invalid_request(
                "Invalid progression page.",
            ));
        }
        self.with_retrieval(execution, move |retrieval| {
            let generation = retrieval.artifact_generation()?;
            if request.artifact_generation != generation {
                return Err(AppServiceError::artifact_generation_changed(
                    &request.artifact_generation,
                    &generation,
                    AppRecoverableAction::ReloadRecord,
                ));
            }
            let mut selected = retrieval
                .get_records(GetRecordsRequest {
                    record_keys: std::slice::from_ref(&key),
                })?
                .records;
            let record = selected.pop().ok_or_else(|| {
                AppServiceError::new(
                    AppErrorCode::RecordNotFound,
                    "Progression record not found.",
                )
            })?;
            let progression = retrieval.read_progression(&key)?;
            let mut view = ProgressionView {
                selection,
                artifact_generation: generation,
                prerequisites: Vec::new(),
                required_by: ProgressionPageView::default(),
                ancestry_feat_pools: Vec::new(),
                access_routes: Default::default(),
                access_pools: Vec::new(),
                access_pool: Default::default(),
                pool: ProgressionPageView::default(),
                available_through: ProgressionPageView::default(),
                companion_acquisition: Vec::new(),
            };

            if overview && let Some(progression) = &progression {
                let targets = prerequisite_targets(std::iter::once(progression));
                let titles = prerequisite_titles(retrieval, &targets)?;
                let branches = retrieval.prerequisite_branches(&targets)?;
                view.prerequisites =
                    requirement_views(progression, retrieval, &titles, &branches).0;
                view.ancestry_feat_pools = progression
                    .ancestry_access
                    .iter()
                    .map(|access| ProgressionPoolView {
                        trait_key: access.trait_key.clone(),
                        label: retrieval
                            .trait_label(&access.trait_key)
                            .unwrap_or(&access.trait_key)
                            .to_owned(),
                    })
                    .collect();
            }
            if matches!(
                direction,
                ProgressionDirection::Overview
                    | ProgressionDirection::Branch
                    | ProgressionDirection::RequiredBy
                    | ProgressionDirection::OverviewDependents
            ) {
                let page = if matches!(
                    direction,
                    ProgressionDirection::Overview | ProgressionDirection::OverviewDependents
                ) {
                    retrieval.read_other_progression_dependents(&key, offset, PAGE_SIZE)?
                } else {
                    retrieval.read_prerequisite_dependents(&key, offset, PAGE_SIZE)?
                };
                view.required_by = project_page(
                    retrieval,
                    page.entries
                        .into_iter()
                        .map(|entry| (entry.record_key, entry.leaf_paths))
                        .collect(),
                    offset,
                    page.has_more,
                )?;
            }
            if overview || direction == ProgressionDirection::AvailableThrough {
                view.available_through = record_page(
                    retrieval,
                    retrieval.read_ancestry_feat_access(&key, offset, PAGE_SIZE)?,
                    offset,
                )?;
            }
            if let Some(trait_key) = request.trait_key {
                if !progression.as_ref().is_some_and(|record| {
                    record
                        .ancestry_access
                        .iter()
                        .any(|access| access.trait_key == trait_key)
                }) {
                    return Err(AppServiceError::invalid_request(
                        "Ancestry feat pool is unavailable.",
                    ));
                }
                view.pool = record_page(
                    retrieval,
                    retrieval.read_ancestry_feat_pool(&trait_key, offset, PAGE_SIZE)?,
                    offset,
                )?;
            }
            if overview {
                view.access_pools = access::pools(retrieval, &record)?;
            }
            if overview || direction == ProgressionDirection::AccessRoutes {
                view.access_routes = access::reverse(retrieval, &record, offset)?;
            }
            if let Some(pool) = request.access_pool {
                view.access_pool = access::from_pool(retrieval, &record, pool, offset)?;
            }
            let capabilities = view
                .prerequisites
                .iter()
                .chain(
                    [&view.required_by, &view.pool, &view.available_through]
                        .into_iter()
                        .flat_map(|page| page.entries.iter())
                        .flat_map(|entry| &entry.requirements),
                )
                .filter_map(|requirement| requirement.companion)
                .collect();
            view.companion_acquisition = companion_acquisition(retrieval, capabilities)?;
            Ok(view)
        })
    }
}

pub(crate) fn record_hint(
    retrieval: &AtlasRetrievalService,
    source: &SourceBackedRecord,
    summary: &SourceRecordSummary,
) -> AppServiceResult<Option<RecordProgressionHintView>> {
    let prerequisite_availability = retrieval.progression_availability(source.key())?;
    let has_access = access::available(retrieval, summary)?;
    if prerequisite_availability.is_none() && !has_access {
        return Ok(None);
    }
    let mut inline_links = Vec::new();
    if let Some(progression) = retrieval.read_progression(source.key())? {
        let titles = prerequisite_titles(
            retrieval,
            &prerequisite_targets(std::iter::once(&progression)),
        )?;
        for (index, clause) in progression.requirements.iter().enumerate() {
            if let Some(text) = source.authored_content_at(&clause.locator).value() {
                let mut spans = BTreeMap::new();
                clause.visit_nodes(index, |expression, _, _, _| {
                    if let Some((key, Some(range))) = expression.linked_record() {
                        spans
                            .entry((range.start, range.end))
                            .and_modify(|candidate| *candidate = None)
                            .or_insert(Some((key, expression)));
                    }
                });
                // One authored name can refer to multiple qualifying variants.
                // Progression exposes each destination, and Read keeps that name as prose.
                for ((start, end), candidate) in spans {
                    let Some((record_key, expression)) = candidate else {
                        continue;
                    };
                    let Some(fragment) = text.get(start..end) else {
                        continue;
                    };
                    let title = titles.get(record_key);
                    let written_name = title
                        .and_then(|title| qualified_muse_name(expression, fragment, title))
                        .map_or(fragment, |(name, _)| name);
                    inline_links.push(ProgressionInlineLinkView {
                        field: clause.locator.field.clone(),
                        text: written_name.to_owned(),
                        label: title
                            .filter(|title| {
                                title.as_str() != written_name && equal_case(title, written_name)
                            })
                            .cloned(),
                        navigation: navigation(record_key, retrieval),
                    });
                }
            }
        }
    }
    Ok(Some(RecordProgressionHintView {
        inline_links,
        has_prerequisite_dependents: prerequisite_availability.unwrap_or(false),
        has_access,
    }))
}

fn prerequisite_targets<'a>(
    records: impl Iterator<Item = &'a ProgressionRecord>,
) -> Vec<RecordKey> {
    records
        .flat_map(ProgressionRecord::record_targets)
        .map(|target| target.target_key.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn prerequisite_titles(
    retrieval: &AtlasRetrievalService,
    keys: &[RecordKey],
) -> AppServiceResult<BTreeMap<RecordKey, String>> {
    Ok(retrieval
        .get_records(GetRecordsRequest { record_keys: keys })?
        .records
        .into_iter()
        .filter_map(|summary| Some((summary.key, summary.name.as_value()?.clone())))
        .collect())
}

fn navigation(
    key: &RecordKey,
    retrieval: &AtlasRetrievalService,
) -> atlas_app_model::RecordNavigationView {
    crate::definitions::record_navigation(key.clone(), Vec::new(), retrieval.source_fingerprint())
}

fn record_page(
    retrieval: &AtlasRetrievalService,
    page: ProgressionPage<RecordKey>,
    offset: usize,
) -> AppServiceResult<ProgressionPageView> {
    project_page(
        retrieval,
        page.entries
            .into_iter()
            .map(|key| (key, Vec::new()))
            .collect(),
        offset,
        page.has_more,
    )
}

fn project_page(
    retrieval: &AtlasRetrievalService,
    members: Vec<(RecordKey, Vec<String>)>,
    offset: usize,
    has_more: bool,
) -> AppServiceResult<ProgressionPageView> {
    if members.is_empty() {
        return Ok(ProgressionPageView::default());
    }
    let keys = members
        .iter()
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let summaries = records
        .into_iter()
        .map(|summary| (summary.key.clone(), summary))
        .collect::<BTreeMap<_, _>>();
    let progressions = keys
        .iter()
        .map(|key| retrieval.read_progression(key))
        .collect::<Result<Vec<_>, _>>()?;
    let targets = prerequisite_targets(progressions.iter().flatten());
    let titles = prerequisite_titles(retrieval, &targets)?;
    let branch_keys = targets
        .into_iter()
        .chain(keys)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let branches = retrieval.prerequisite_branches(&branch_keys)?;
    let next_offset = has_more.then_some(offset + members.len());
    let mut entries = Vec::with_capacity(members.len());
    for ((key, evidence), progression) in members.into_iter().zip(progressions) {
        let summary = summaries.get(&key).ok_or_else(|| {
            atlas_search::SearchError::artifact_contract_violation(
                "Progression target disappeared.",
            )
        })?;
        let (requirements, witnesses) = progression
            .as_ref()
            .map(|value| requirement_views(value, retrieval, &titles, &branches))
            .unwrap_or_default();
        entries.push(ProgressionEntryView {
            navigation: navigation(&key, retrieval),
            title: summary
                .name
                .as_value()
                .cloned()
                .unwrap_or_else(|| "Unnamed record".to_owned()),
            level: display_level(summary),
            has_prerequisite_dependents: branches
                .get(&key)
                .is_some_and(|branch| branch.has_dependents),
            requirements,
            witnesses: witnesses
                .into_iter()
                .filter(|witness| evidence.contains(&witness.path))
                .collect(),
        });
    }
    Ok(ProgressionPageView {
        entries,
        next_offset,
    })
}

fn requirement_views(
    record: &ProgressionRecord,
    retrieval: &AtlasRetrievalService,
    titles: &BTreeMap<RecordKey, String>,
    branches: &BTreeMap<RecordKey, PrerequisiteBranches>,
) -> (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>) {
    let mut rendered = RequirementViews {
        retrieval,
        titles,
        branches,
        requirements: Vec::new(),
        witnesses: Vec::new(),
    };
    let group_depth = usize::from(record.requirements.len() > 1);
    if group_depth > 0 {
        rendered.requirements.push(ProgressionRequirementView {
            kind: ProgressionRequirementKind::AllOf,
            depth: 0,
            label: "All of".to_owned(),
            link_suffix: None,
            path: "/requirements".to_owned(),
            navigation: None,
            companion: None,
            has_prerequisites: false,
        });
    }
    for (index, clause) in record.requirements.iter().enumerate() {
        clause.visit_nodes(index, |expression, path, depth, alternative| {
            rendered.append(expression, path, depth + group_depth, alternative);
        });
    }
    (rendered.requirements, rendered.witnesses)
}

struct RequirementViews<'a> {
    retrieval: &'a AtlasRetrievalService,
    titles: &'a BTreeMap<RecordKey, String>,
    branches: &'a BTreeMap<RecordKey, PrerequisiteBranches>,
    requirements: Vec<ProgressionRequirementView>,
    witnesses: Vec<ProgressionWitnessView>,
}

impl RequirementViews<'_> {
    fn append(
        &mut self,
        expression: &PrerequisiteExpression,
        path: &str,
        depth: usize,
        alternative: bool,
    ) {
        use PrerequisiteExpression as Expr;
        use ProgressionRequirementKind as Kind;
        let (kind, mut label) = match expression {
            Expr::AllOf { .. } => (Kind::AllOf, "All of".to_owned()),
            Expr::AnyOf { .. } => (Kind::AnyOf, "Any of".to_owned()),
            Expr::Record { label, .. } => (Kind::Record, label.clone()),
            Expr::Casting { requirement } => (Kind::Casting, casting_label(requirement)),
            Expr::Proficiency { subject, minimum } => {
                let subject = match subject {
                    ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => name,
                    ProficiencySubject::SkillGroup { group } => match group {
                        SkillGroup::AnySkill => "at least one skill",
                        SkillGroup::AnyLore => "a Lore skill",
                        SkillGroup::TerrainLore => "Lore about a specific terrain",
                        SkillGroup::RecallKnowledge => "a skill used to Recall Knowledge",
                        SkillGroup::DecipherWriting => "a skill used for Decipher Writing",
                    },
                    ProficiencySubject::TraditionSkill { source } => match source {
                        TraditionSkillSource::BloodragerTradition => {
                            "Arcana or Religion, depending on your chosen tradition"
                        }
                        TraditionSkillSource::SorcererBloodline => {
                            "Arcana, Nature, Occultism, or Religion, depending on bloodline"
                        }
                        TraditionSkillSource::SummonerEidolon => {
                            "the skill associated with your eidolon’s tradition"
                        }
                        TraditionSkillSource::WitchPatron => {
                            "the skill associated with your patron’s tradition"
                        }
                    },
                    ProficiencySubject::Perception => "Perception",
                    ProficiencySubject::SavingThrow { save } => match save {
                        ActorSave::Fortitude => "Fortitude saves",
                        ActorSave::Reflex => "Reflex saves",
                        ActorSave::Will => "Will saves",
                    },
                    ProficiencySubject::ClassCategory { category } => match category {
                        ClassProficiency::Simple => "simple weapons",
                        ClassProficiency::Martial => "all martial weapons",
                        ClassProficiency::Advanced => "advanced weapons",
                        ClassProficiency::Unarmed => "unarmed attacks",
                        ClassProficiency::Unarmored => "unarmored defense",
                        ClassProficiency::Light => "light armor",
                        ClassProficiency::Medium => "medium armor",
                        ClassProficiency::Heavy => "heavy armor",
                    },
                    ProficiencySubject::MartialFirearms => "martial firearms",
                };
                let rank = proficiency_rank_label(*minimum);
                (Kind::Proficiency, format!("{rank} in {subject}"))
            }
            Expr::DistinctSkillProficiencies {
                skills,
                minimums: [first, second],
            } => {
                let first = proficiency_rank_label(*first);
                let second = proficiency_rank_label(*second).to_ascii_lowercase();
                let label = match skills {
                    DistinctSkillSet::ArcanaOrNature => {
                        format!("{first} in either Arcana or Nature and {second} in the other")
                    }
                    DistinctSkillSet::MagicalTraditions => format!(
                        "{first} in at least one of Arcana, Nature, Occultism, or Religion and {second} in at least one other"
                    ),
                };
                (Kind::Proficiency, label)
            }
            Expr::AttributeMinimum { attribute, minimum } => {
                let attribute = match attribute {
                    Attribute::Strength => "Strength",
                    Attribute::Dexterity => "Dexterity",
                    Attribute::Constitution => "Constitution",
                    Attribute::Intelligence => "Intelligence",
                    Attribute::Wisdom => "Wisdom",
                    Attribute::Charisma => "Charisma",
                };
                (
                    Kind::AttributeMinimum,
                    format!("{attribute} {minimum:+} or higher"),
                )
            }
            Expr::Companion { label, .. } => (Kind::Companion, label.clone()),
            Expr::BuildCondition { label, .. } => (Kind::Condition, label.clone()),
            Expr::Unresolved { text } => (Kind::Unresolved, text.clone()),
        };
        let mut link_suffix = None;
        let destination = expression.linked_record().map(|(record_key, _)| {
            if let Some(title) = self.titles.get(record_key) {
                if let Some(suffix) = qualified_requirement_suffix(expression, &label, title) {
                    link_suffix = Some(suffix.to_owned());
                    label.clone_from(title);
                } else if let Some(range) = linked_name_range(expression, &label, title) {
                    label.replace_range(range, title);
                }
            }
            self.witnesses.push(ProgressionWitnessView {
                path: path.to_owned(),
                alternative,
                retain_requirement: matches!(
                    expression,
                    Expr::Casting {
                        requirement: CastingRequirement::NamedSpell {
                            access: Some(_),
                            ..
                        },
                    }
                ) || matches!(
                    expression,
                    Expr::BuildCondition { condition, .. } if condition.linked_choice_requires_qualification()
                ),
            });
            navigation(record_key, self.retrieval)
        });
        let has_prerequisites = expression
            .linked_record()
            .and_then(|(key, _)| self.branches.get(key))
            .is_some_and(|branch| branch.has_prerequisites);
        self.requirements.push(ProgressionRequirementView {
            kind,
            depth,
            label,
            link_suffix,
            path: path.to_owned(),
            navigation: destination,
            has_prerequisites,
            companion: match expression {
                Expr::Companion { capability, .. } => Some(*capability),
                _ => None,
            },
        });
    }
}

fn qualified_requirement_suffix<'a>(
    expression: &PrerequisiteExpression,
    label: &'a str,
    title: &str,
) -> Option<&'a str> {
    if let Some((_, suffix)) = qualified_muse_name(expression, label, title) {
        return Some(suffix);
    }
    if !matches!(
        expression,
        PrerequisiteExpression::BuildCondition { condition, .. }
            if condition.linked_choice_requires_qualification()
    ) {
        return None;
    }
    let (_, range) = expression.linked_record()?;
    let range = range?;
    let (name, suffix) = label.split_at_checked(range.end.checked_sub(range.start)?)?;
    (equal_case(name, title) && !suffix.is_empty()).then_some(suffix)
}

fn qualified_muse_name<'a>(
    expression: &PrerequisiteExpression,
    label: &'a str,
    title: &str,
) -> Option<(&'a str, &'a str)> {
    let PrerequisiteExpression::Record {
        record_key,
        evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
        ..
    } = expression
    else {
        return None;
    };
    if record_key.pack().as_str() != "classfeatures" {
        return None;
    }
    let (name, suffix) = label.split_at_checked(title.len())?;
    (equal_case(name, title)
        && suffix.starts_with(char::is_whitespace)
        && suffix.trim().eq_ignore_ascii_case("muse"))
    .then_some((name, suffix))
}

fn equal_case(first: &str, second: &str) -> bool {
    first
        .chars()
        .flat_map(char::to_lowercase)
        .eq(second.chars().flat_map(char::to_lowercase))
}

fn linked_name_range(
    expression: &PrerequisiteExpression,
    label: &str,
    title: &str,
) -> Option<std::ops::Range<usize>> {
    use std::ops::Range;

    let changed = |range: &Range<usize>| {
        label
            .get(range.clone())
            .is_some_and(|text| text != title && equal_case(text, title))
    };
    if let PrerequisiteExpression::Casting {
        requirement:
            CastingRequirement::NamedSpell {
                label: Some(_),
                operand_range,
                text_range,
                ..
            },
    } = expression
    {
        let range = text_range.start.checked_sub(operand_range.start)?
            ..text_range.end.checked_sub(operand_range.start)?;
        return changed(&range).then_some(range);
    }

    let (_, span) = expression.linked_record()?;
    let width = span.map_or(label.len(), |span| span.end.saturating_sub(span.start));
    if width == label.len() {
        let range = 0..width;
        return changed(&range).then_some(range);
    }
    if width == 0 || width > label.len() {
        return None;
    }
    // Some prepared labels wrap a verified link span in an authored qualifier.
    // Only replace a unique whole name with the same width as that span.
    let mut matches = label.char_indices().filter_map(|(start, _)| {
        let end = start + width;
        let text = label.get(start..end)?;
        let whole_name = !label[..start].ends_with(char::is_alphanumeric)
            && !label[end..].starts_with(char::is_alphanumeric);
        (whole_name && equal_case(text, title)).then_some(start..end)
    });
    let range = matches.next()?;
    (matches.next().is_none() && changed(&range)).then_some(range)
}

fn companion_acquisition(
    retrieval: &AtlasRetrievalService,
    capabilities: BTreeSet<CompanionCapability>,
) -> AppServiceResult<Vec<CompanionAcquisitionView>> {
    if capabilities.is_empty() {
        return Ok(Vec::new());
    }
    let catalogs = catalogs().map_err(atlas_search::SearchError::artifact_contract_violation)?;
    let catalogs = capabilities
        .into_iter()
        .filter_map(|capability| {
            catalogs
                .get(&capability)
                .map(|catalog| (capability, catalog))
        })
        .collect::<Vec<_>>();
    let keys = catalogs
        .iter()
        .flat_map(|(_, catalog)| catalog.keys().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let declared_sources = catalogs
        .iter()
        .flat_map(|(_, catalog)| catalog.declared_sources())
        .collect();
    let evidence = retrieval.companion_evidence(&keys, &declared_sources)?;
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|summary| (summary.key.clone(), summary))
        .collect::<BTreeMap<_, _>>();

    let mut owners = BTreeMap::new();
    for summary in retrieval.progression_owner_records()? {
        let (Some(name), Some(kind)) = (summary.name.as_value(), summary.source_type.as_value())
        else {
            continue;
        };
        if matches!(
            (summary.key.pack().as_str(), kind.as_str()),
            ("ancestries", "ancestry") | ("classes", "class")
        ) {
            owners
                .entry((kind.clone(), normalize_record_name(name)))
                .and_modify(|key| *key = None)
                .or_insert(Some(summary.key));
        }
    }

    let option = |key: &RecordKey, label| -> Option<CompanionOptionView> {
        let summary = summaries.get(key)?;
        Some(CompanionOptionView {
            navigation: navigation(key, retrieval),
            title: summary.name.as_value()?.clone(),
            contexts: Vec::new(),
            label,
            level: display_level(summary),
        })
    };
    Ok(catalogs
        .into_iter()
        .filter_map(|(capability, catalog)| {
            let mut providers = catalog
                .providers(&evidence)
                .into_iter()
                .filter_map(|provider| {
                    let summary = summaries.get(&provider.key)?;
                    let mut record = option(
                        &provider.key,
                        catalog.note(&provider.key).map(str::to_owned),
                    )?;
                    record.contexts = companion_option_context(summary, retrieval, &owners);
                    let routes = provider
                        .paths
                        .into_iter()
                        .filter_map(|path| {
                            let first = path.first()?;
                            let special = first.kind == RouteKind::SpecialChoice;
                            let mut steps = vec![option(
                                &first.source,
                                catalog.note(&first.source).map(str::to_owned),
                            )?];
                            for edge in path {
                                let caption = match edge.kind {
                                    RouteKind::Choice => {
                                        Some(catalog.note(&edge.target).map_or_else(
                                            || "Choose".to_owned(),
                                            |note| format!("Choose · {note}"),
                                        ))
                                    }
                                    RouteKind::SpecialChoice => {
                                        Some("Select as a 2nd-level class feat".to_owned())
                                    }
                                    RouteKind::Grant if edge.target == provider.key => continue,
                                    RouteKind::Grant => None,
                                };
                                steps.push(option(&edge.target, caption)?);
                            }
                            Some(CompanionRouteView { special, steps })
                        })
                        .collect();
                    Some(CompanionProviderView {
                        record,
                        routes,
                        special: provider.special,
                    })
                })
                .collect::<Vec<_>>();
            providers.sort_by(|a, b| {
                (a.special, a.record.level, &a.record.title).cmp(&(
                    b.special,
                    b.record.level,
                    &b.record.title,
                ))
            });
            let label = match capability {
                CompanionCapability::Familiar => "Ways to get a familiar",
                CompanionCapability::AnimalCompanion => "Ways to get an animal companion",
                CompanionCapability::ConstructCompanion => "Ways to get a construct companion",
            };
            (!providers.is_empty()).then(|| CompanionAcquisitionView {
                capability,
                label: label.to_owned(),
                providers,
            })
        })
        .collect())
}

fn companion_option_context(
    summary: &SourceRecordSummary,
    retrieval: &AtlasRetrievalService,
    owners: &BTreeMap<(String, String), Option<RecordKey>>,
) -> Vec<CompanionOptionContextView> {
    let Some((_, option)) = summary.source_path.split_once("/feats/") else {
        return Vec::new();
    };
    let Some((category, owner)) = option
        .split_once('/')
        .and_then(|(category, tail)| tail.split_once('/').map(|(owner, _)| (category, owner)))
    else {
        return Vec::new();
    };
    if !matches!(category, "ancestry" | "class") {
        return Vec::new();
    }
    summary
        .traits
        .as_value()
        .into_iter()
        .flatten()
        .filter(|trait_key| {
            trait_key.as_str() == owner || (category == "class" && owner == "shared-class-feats")
        })
        .filter_map(|trait_key| {
            let label = retrieval.trait_label(trait_key)?;
            let target = owners.get(&(category.to_owned(), normalize_record_name(label)));
            // A shared class feat can carry other traits, which are not class labels.
            if owner == "shared-class-feats" && target.is_none() {
                return None;
            }
            Some(CompanionOptionContextView {
                label: label.to_owned(),
                navigation: target
                    .and_then(Option::as_ref)
                    .map(|key| navigation(key, retrieval)),
            })
        })
        .collect()
}

fn display_level(summary: &SourceRecordSummary) -> Option<u8> {
    summary
        .level
        .as_value()
        .and_then(serde_json::Number::as_u64)
        .and_then(|level| u8::try_from(level).ok())
}

fn proficiency_rank_label(rank: ProficiencyRank) -> &'static str {
    match rank {
        ProficiencyRank::Trained => "Trained",
        ProficiencyRank::Expert => "Expert",
        ProficiencyRank::Master => "Master",
        ProficiencyRank::Legendary => "Legendary",
    }
}

fn casting_label(requirement: &CastingRequirement) -> String {
    match requirement {
        CastingRequirement::FocusPool => "Has a focus pool".to_owned(),
        CastingRequirement::SpellSlots => "Can cast spells from spell slots".to_owned(),
        CastingRequirement::Spells => "Can cast spells".to_owned(),
        CastingRequirement::FocusSpells => "Can cast focus spells".to_owned(),
        CastingRequirement::SpellcastingClassFeature => {
            "Has a spellcasting class feature".to_owned()
        }
        CastingRequirement::Qualified { label, .. }
        | CastingRequirement::NamedSpell {
            label: Some(label), ..
        } => label.clone(),
        CastingRequirement::NamedSpell {
            name,
            qualification,
            ..
        } => match qualification {
            Some(SpellQualification::Cantrip) => format!("Can cast the {name} cantrip"),
            Some(SpellQualification::Focus) => format!("Can cast the {name} focus spell"),
            None => format!("Can cast {name}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::TextRange;

    #[test]
    fn a_qualified_muse_links_only_the_verified_record_name() {
        let expression = PrerequisiteExpression::Record {
            record_key: "classfeatures:YMBsi4bndRAk5CX4".parse().unwrap(),
            label: "maestro muse".into(),
            evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
            text_range: Some(TextRange { start: 0, end: 12 }),
        };
        assert_eq!(
            qualified_muse_name(&expression, "maestro muse", "Maestro"),
            Some(("maestro", " muse"))
        );
        assert!(qualified_muse_name(&expression, "maestro muse", "Maestro Muse").is_none());
        assert!(qualified_muse_name(&expression, "maestro muse", "Warrior").is_none());
    }

    #[test]
    fn linked_spell_casing_uses_only_the_authored_name_span() {
        let label = "devotion spell (lay on hands)";
        let expression = PrerequisiteExpression::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key: "spells-srd:zNN9212H2FGfM7VS".parse().unwrap(),
                name: "Lay on Hands".into(),
                qualification: Some(SpellQualification::Focus),
                operand_range: TextRange {
                    start: 2,
                    end: 2 + label.len(),
                },
                text_range: TextRange { start: 18, end: 30 },
                access: None,
                label: Some(label.into()),
            },
        };
        let range = linked_name_range(&expression, label, "Lay on Hands").unwrap();
        let mut rendered = label.to_owned();
        rendered.replace_range(range, "Lay on Hands");
        assert_eq!(rendered, "devotion spell (Lay on Hands)");
        assert!(linked_name_range(&expression, label, "Healing Touch").is_none());
    }
}
