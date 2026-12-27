//! Resolve opted-in fact visits and page their evidence together with ordinary routes.
use super::*;

fn reverse_choice(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    binding: &Binding,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    let Some(choice) = target.choice() else {
        return Ok(None);
    };
    reverse_path(retrieval, target, binding, choice, false)
}

fn reverse_path(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    binding: &Binding,
    choice: BuildChoice,
    counts: bool,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    let scope = ChoiceScope {
        route: None,
        choice,
        provider: binding.provider.clone(),
        prior: None,
        member: binding.member.as_ref().or_else(|| target.member()).cloned(),
        fact: Some(key(target)?),
    };
    let providers = choices::providers(retrieval, &scope)?;
    if providers.is_empty()
        || binding
            .provider
            .as_ref()
            .is_some_and(|provider| !providers.contains(provider))
    {
        return Ok(None);
    }
    if matches!(
        target,
        Target::Condition(BuildCondition::Divine(Divine::HasFont { .. }))
    ) {
        if !font_available(retrieval, &scope)? {
            return Ok(None);
        }
    } else {
        validate_choice(retrieval, &scope)?;
    }
    let active = scope
        .provider
        .as_ref()
        .map(|_| scope.active(&retrieval.catalog))
        .transpose()?;
    Ok(Some(ProgressionLinkView {
        proposition: None,
        step: active
            .map(|route| scope.step(&retrieval.catalog, route, &Default::default()))
            .transpose()?,
        offer_maximum: None,
        witness: format!("fact:{}", key(target)?),
        role: ProgressionLinkRole::Decision,
        subject: ProgressionSubject::Choice {
            key: choice.id().into(),
        },
        title: choices::title(choice),
        visit_scope: Some(scope.encode()?),
        qualifications: exemplar_note(&retrieval.catalog, target, scope.member.as_ref())
            .into_iter()
            .collect(),
        option_count: active
            .filter(|_| counts)
            .map(|route| scope.candidates(&retrieval.catalog, route).len()),
    }))
}

fn source_only(
    request: &ProgressionSubjectRequest,
    target: &Target,
    name: Option<&str>,
    incoming: ProgressionGraphPageView,
    outgoing: ProgressionGraphPageView,
) -> AppServiceResult<ProgressionSubjectResult> {
    // Admission has already required an exact provider and checked member.
    let Target::Condition(condition) = target else {
        return Err(invalid());
    };
    Ok(ProgressionSubjectResult::Overview {
        node: Box::new(ProgressionSubjectView {
            related: vec![],
            spell_search: None,
            subject: ProgressionSubject::Requirement {
                key: request.key.clone(),
            },
            label: title(target, name)?,
            level: None,
            identity: None,
            navigation: None,
            fact: Some(ProgressionRequirementBody::Condition {
                condition: condition.clone(),
            }),
            visit_scope: None,
            qualifications: vec![],
            facts: vec![],
            option_count: None,
        }),
        attribute: None,
        context: None,
        general_companion: None,
        incoming: Box::new(incoming),
        outgoing: Box::new(outgoing),
    })
}

fn worship_related(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    binding: &Binding,
    node: &mut ProgressionSubjectView,
) -> AppServiceResult<()> {
    let member = target.member().or(binding.member.as_ref());
    let individual = Binding {
        individual: true,
        member: member.cloned(),
        ..Default::default()
    };
    let supports_individual = has_individual_requirement(&retrieval.catalog)
        && (member.is_none()
            || reverse_choice(retrieval, &Target::Individual, &individual)?.is_some());
    if *target == Target::Individual {
        node.label = title(target, None)?;
        node.related
            .push(requirement_link(&follows(), member, None)?);
    } else if supports_individual {
        node.related
            .push(requirement_link(&Target::Individual, member, None)?);
    } else if matches!(
        target,
        Target::Condition(BuildCondition::Divine(Divine::Worships { .. }))
    ) && reverse_choice(
        retrieval,
        &follows(),
        &Binding {
            individual: false,
            member: member.cloned(),
            ..Default::default()
        },
    )?
    .is_some()
    {
        node.related
            .push(requirement_link(&follows(), member, None)?);
    }
    node.qualifications
        .push("You can worship a deity without gaining class benefits.".into());
    Ok(())
}

fn describe(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    binding: &Binding,
    node: &mut ProgressionSubjectView,
    training: Option<&training::Selected<'_>>,
    source_only: bool,
) -> AppServiceResult<()> {
    node.visit_scope = binding.encode()?;
    if let Some(training) = training {
        training::describe(retrieval, target, training, node)?
    }
    if let Some(skill) = &binding.skill {
        node.qualifications.push(format!(
            "You need Assurance and expert proficiency in {skill}."
        ));
        node.related.push(requirement_link(target, None, None)?);
    }
    if let Some(member) = &binding.member {
        node.qualifications.push(format!(
            "With {} selected.",
            member_title(retrieval, member)?
        ));
        node.qualifications
            .extend(exemplar_note(&retrieval.catalog, target, Some(member)));
    }
    match target {
        Target::Individual
        | Target::Condition(BuildCondition::Divine(
            Divine::Worships { .. } | Divine::FollowsADeity,
        )) => worship_related(retrieval, target, binding, node)?,
        Target::Condition(BuildCondition::Divine(
            Divine::DeityOffersFont { .. } | Divine::DeityOffersBothFonts,
        )) => node
            .qualifications
            .push("A deity can offer a font without granting it to you.".into()),
        Target::Condition(BuildCondition::Divine(Divine::DeityListsSanctification)) => node
            .qualifications
            .push("You still need to become sanctified.".into()),
        _ => {}
    }
    if source_only && let Some(member) = target.member() {
        node.related.push(ProgressionLinkView {
            proposition: None,
            step: None,
            offer_maximum: None,
            witness: format!("reference:{member}"),
            role: ProgressionLinkRole::Reference,
            subject: ProgressionSubject::Record {
                record_key: member.to_string(),
            },
            title: format!("View {} progression", member_title(retrieval, member)?),
            visit_scope: None,
            option_count: None,
            qualifications: vec![],
        });
    }
    Ok(())
}

/// The additional groups sort first. Reserve their places *before* asking for
/// the ordinary page so that an outcome and all its prompts move together.
pub(super) fn incoming(
    visit: Option<&graph::SubjectVisit<'_>>,
    extra: Vec<ProgressionLinkView>,
    offset: usize,
) -> AppServiceResult<ProgressionGraphPageView> {
    let n = extra.len();
    let limit = graph::REQUIREMENT_PAGE_SIZE;
    let visible = extra
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let available = limit - visible.len();
    let mut page = match visit {
        Some(visit) if available > 0 => graph::subject_paths_limit(
            visit,
            ProgressionPathDirection::Incoming,
            offset.saturating_sub(n),
            available,
        )?,
        _ => ProgressionGraphPageView::default(),
    };
    page.facts = visible;
    let more = if n == offset + limit
        && let Some(visit) = visit
    {
        !graph::subject_paths_limit(visit, ProgressionPathDirection::Incoming, 0, 2)?
            .links
            .is_empty()
    } else {
        n > offset + limit || page.next_offset.is_some()
    };
    page.next_offset = more.then_some(offset + limit);
    Ok(page)
}

fn outgoing(
    retrieval: &ChoiceProjection<'_>,
    subject: &str,
    target: &Target,
    binding: &Binding,
    offset: usize,
    visit: Option<&graph::SubjectVisit<'_>>,
) -> AppServiceResult<ProgressionGraphPageView> {
    let mut view = ProgressionGraphPageView::default();
    if *target == Target::Individual || *target == follows() {
        let filter = if binding.individual {
            Following::Individual
        } else if binding.member.is_some()
            && reverse_choice(retrieval, &Target::Individual, binding)?.is_none()
        {
            Following::GeneralOnly
        } else {
            Following::Both
        };
        let dependents = retrieval.following_dependents(
            &retrieval.catalog,
            subject,
            filter,
            offset,
            graph::REQUIREMENT_PAGE_SIZE,
        )?;
        let projected = project_matched_page(
            retrieval,
            dependents
                .entries
                .into_iter()
                .map(|e| (e.record_key, e.leaf_paths))
                .collect(),
            offset,
            dependents.has_more,
            Some(subject),
        )?;
        view.dependents = projected.entries;
        view.next_offset = projected.next_offset;
    } else if let Some(visit) = visit {
        view = graph::subject_paths(visit, ProgressionPathDirection::Outgoing, offset)?;
    }
    page(&retrieval.catalog, &mut view, Some(binding))?;
    Ok(view)
}

fn sources(
    retrieval: &ChoiceProjection<'_>,
    subject: &str,
    shared: Vec<ProgressionLinkView>,
    binding: &Binding,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut extra = shared;
    let mut local = retrieval.fact_contributions(&retrieval.catalog, subject)?;
    if let Some(skill) = &binding.skill {
        local.retain(|link| {
            matches!(&link.source, Source::Assurance { skills, .. } if skills.contains(skill))
        });
        if local.is_empty() {
            return Err(invalid());
        }
    }
    extra.extend(contributions(retrieval, local, Some(binding))?);
    Ok(extra)
}

pub(in crate::progression) fn subject(
    retrieval: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<Option<ProgressionSubjectResult>> {
    if request.key.len() > 4096
        || matches!(
            request.read,
            ProgressionSubjectRead::Connections { scope: Some(_), .. }
        )
    {
        return Ok(None);
    }
    let Some(mut target) = Target::from_key(&request.key) else {
        if request.visit_scope.is_some() {
            return Err(invalid());
        }
        // An unrelated rank can still have a dependent whose other leaf
        // needs a restricted destination.
        let mut ordinary = workspace::subject_result(retrieval, request)?;
        match &mut ordinary {
            ProgressionSubjectResult::Overview {
                incoming, outgoing, ..
            } => {
                page(&retrieval.catalog, incoming, None)?;
                page(&retrieval.catalog, outgoing, None)?;
            }
            ProgressionSubjectResult::Connections { page: view, .. } => {
                page(&retrieval.catalog, view, None)?
            }
            _ => return Err(invalid()),
        }
        return Ok(Some(ordinary));
    };
    let binding = Binding::parse(request.visit_scope.as_deref())?;
    let training = training::resolve(retrieval, &target, &binding, request.include_option_counts)?;
    if target == Target::Individual || binding.member.is_some() && target.member().is_some() {
        return Err(invalid());
    }
    if binding.skill.is_some()
        && !matches!(
            target,
            Target::Condition(BuildCondition::Fact(
                BuildFact::AssuranceInRecallKnowledgeSkill { .. }
            ))
        )
    {
        return Err(invalid());
    }
    let visit = graph::subject_visit(retrieval, &request.key, None)?;
    if binding.skill.is_some() && visit.is_none() {
        return Err(invalid());
    }
    if binding.individual {
        if target != follows() || visit.is_none() || !has_individual_requirement(&retrieval.catalog)
        {
            return Err(invalid());
        }
        target = Target::Individual;
    }
    let mut shared = Vec::new();
    for &choice in BuildChoice::ALL {
        if target.permits(choice)
            && let Some(link) = reverse_path(
                retrieval,
                &target,
                &binding,
                choice,
                request.include_option_counts,
            )?
        {
            shared.push(link);
        }
    }
    if binding.member.is_some() && shared.is_empty() {
        return Err(invalid());
    }
    if visit.is_none() && shared.is_empty() {
        return Ok(None);
    }
    if visit.is_none() && !matches!(target, Target::Condition(_)) {
        return Err(invalid());
    }
    let visit = visit.as_ref();
    let sources = || sources(retrieval, &request.key, shared, &binding);
    let providers = |offset, extra| -> AppServiceResult<_> {
        let mut page = incoming(visit, extra, offset)?;
        if let Some(selected) = &training {
            selected.bind_sources(&retrieval.catalog, &mut page)?;
        }
        Ok(page)
    };
    let dependents = |offset| outgoing(retrieval, &request.key, &target, &binding, offset, visit);
    let result = match request.read {
        ProgressionSubjectRead::Overview {} => {
            let inputs = providers(0, sources()?)?;
            let outputs = dependents(0)?;
            let mut result = if let Some(visit) = visit {
                workspace::subject_overview(retrieval, visit, inputs, outputs)?
            } else {
                let name = target
                    .member()
                    .map(|m| member_title(retrieval, m))
                    .transpose()?;
                source_only(request, &target, name.as_deref(), inputs, outputs)?
            };
            if let ProgressionSubjectResult::Overview { node, .. } = &mut result {
                describe(
                    retrieval,
                    &target,
                    &binding,
                    node,
                    training.as_ref(),
                    visit.is_none(),
                )?;
            }
            result
        }
        ProgressionSubjectRead::Connections {
            direction,
            offset,
            scope: None,
        } => {
            let page = match direction {
                ProgressionPathDirection::Incoming => providers(offset, sources()?)?,
                ProgressionPathDirection::Outgoing => {
                    if binding.skill.is_some() {
                        sources()?;
                    }
                    dependents(offset)?
                }
            };
            ProgressionSubjectResult::Connections {
                direction,
                offset,
                scope: None,
                page,
            }
        }
        _ => return Err(invalid()),
    };
    Ok(Some(result))
}
