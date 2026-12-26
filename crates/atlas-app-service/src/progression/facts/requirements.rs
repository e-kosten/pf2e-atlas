use super::*;

// A constrained occurrence retains its original subject. Its qualification is
// local to that path, including inside residuals and alternative branches.
pub(super) fn annotate(
    catalog: &BuildCatalog,
    owner: &str,
    tree: &mut [ProgressionRequirementView],
    binding: Option<&Binding>,
) -> AppServiceResult<bool> {
    let mut changed = false;
    for leaf in tree {
        match &mut leaf.body {
            ProgressionRequirementBody::AllOf { children }
            | ProgressionRequirementBody::AnyOf { children } => {
                if annotate(catalog, owner, children, binding)? {
                    leaf.shareable = false;
                    leaf.label_is_summary = false;
                    changed = true;
                }
            }
            ProgressionRequirementBody::Condition { condition } => {
                let Some(subject) = leaf.subject_key.as_deref() else {
                    continue;
                };
                let individual = owner == INDIVIDUAL_OWNER
                    && *condition == BuildCondition::Divine(Divine::FollowsADeity);
                if individual {
                    if leaf.path == INDIVIDUAL_LEAF
                        && has_individual_requirement(catalog)
                        && leaf.source_location.as_ref().is_some_and(|location| {
                            location.record.to_string() == INDIVIDUAL_OWNER
                                && location.owners.is_empty()
                                && location.field == INDIVIDUAL_FIELD
                        })
                    {
                        let link = requirement_link(
                            &Target::Individual,
                            binding.and_then(|b| b.member.as_ref()),
                            None,
                        )?;
                        leaf.label = link.title.clone();
                        leaf.destination = Some(link);
                    } else {
                        // The unqualified wording is insufficient to confirm this path.
                        leaf.subject_key = None;
                        leaf.destination = None;
                    }
                    leaf.shareable = false;
                    changed = true;
                } else if leaf.navigation.is_some() && condition.referenced_record().is_some() {
                    leaf.destination = Some(ProgressionLinkView {
                        proposition: None,
                        step: None,
                        offer_maximum: None,
                        section: None,
                        witness: format!("fact:{subject}"),
                        role: ProgressionLinkRole::Fact,
                        subject: ProgressionSubject::Requirement {
                            key: subject.to_owned(),
                        },
                        title: leaf.label.clone(),
                        visit_scope: binding
                            .filter(|b| {
                                b.skill.is_some()
                                    && matches!(
                                        condition,
                                        BuildCondition::Fact(
                                            BuildFact::AssuranceInRecallKnowledgeSkill { .. }
                                        )
                                    )
                            })
                            .map(Binding::encode)
                            .transpose()?
                            .flatten(),
                        option_count: None,
                        qualifications: vec![],
                    });
                    leaf.shareable = false;
                    changed = true;
                }
            }
            _ => {}
        }
    }
    Ok(changed)
}

fn residual(
    catalog: &BuildCatalog,
    owner: &str,
    residual: &mut ProgressionResidualView,
) -> AppServiceResult<()> {
    use ProgressionResidualView::*;
    match residual {
        Required { requirements }
        | Incomplete { requirements, .. }
        | Conditional { requirements } => {
            annotate(catalog, owner, requirements, None)?;
        }
        Waived | Covered => {}
    }
    Ok(())
}

fn routes(
    catalog: &BuildCatalog,
    routes: &mut [ProgressionAccessOccurrenceView],
) -> AppServiceResult<()> {
    for route in routes {
        if let Some(q) = &mut route.qualification {
            residual(catalog, &route.target, &mut q.route_requirements)?;
            if let Some(view) = &mut q.normal_entry {
                residual(catalog, &route.target, view)?
            }
            annotate(catalog, &route.target, &mut q.waived_requirements, None)?;
        }
    }
    Ok(())
}

// A new link on a sibling cannot change the matched prerequisite. Only
// keep the matched leaf visible when it has its own List condition.
fn preserve_condition(tree: &[ProgressionRequirementView], matched: &mut Option<String>) {
    let Some(path) = matched.as_deref() else {
        return;
    };
    if tree
        .iter()
        .flat_map(|leaf| std::iter::once(leaf).chain(leaf.children()))
        .any(|leaf| {
            leaf.path == path && matches!(leaf.body, ProgressionRequirementBody::Condition { .. })
        })
    {
        *matched = None;
    }
}

pub(super) fn entries(
    catalog: &BuildCatalog,
    entries: &mut [ProgressionEntryView],
    binding: Option<&Binding>,
) -> AppServiceResult<()> {
    for entry in entries {
        let owner = &entry.navigation.record_key;
        if annotate(catalog, owner, &mut entry.requirements, binding)? {
            preserve_condition(&entry.requirements, &mut entry.condensable_match);
            if let Some(skill) = binding.and_then(|b| b.skill.as_ref()) {
                entry.qualifications.push(format!(
                    "Requires Assurance and expert proficiency in {skill}."
                ));
            }
            if owner == INDIVIDUAL_OWNER
                && has_individual_requirement(catalog)
                && let Some(faith) = binding
                    .and_then(|b| b.member.as_ref())
                    .and_then(|k| catalog.members.get(k))
                    .and_then(|m| m.faith.as_ref())
                && !faith.skills.is_empty()
            {
                entry.qualifications.push(format!(
                    "Master in Religion or {} for this deity.",
                    faith.skills.join(" or ")
                ));
            }
        }
        routes(catalog, &mut entry.routes)?;
    }
    Ok(())
}

pub(super) fn access(
    catalog: &BuildCatalog,
    entries: &mut [ProgressionAccessEntryView],
) -> AppServiceResult<()> {
    for entry in entries {
        if let ProgressionRequirementCoverage::Included {
            tree,
            condensable_match,
            ..
        } = &mut entry.requirements
            && annotate(catalog, &entry.navigation.record_key, tree, None)?
        {
            preserve_condition(tree, condensable_match);
        }
        routes(catalog, &mut entry.routes)?;
    }
    Ok(())
}

pub(super) fn available(
    catalog: &BuildCatalog,
    view: &mut ProgressionAvailableThroughView,
) -> AppServiceResult<()> {
    access(catalog, &mut view.access_providers.entries)?;
    access(catalog, &mut view.ancestry_routes.entries)
}

pub(super) fn page(
    catalog: &BuildCatalog,
    page: &mut ProgressionGraphPageView,
    binding: Option<&Binding>,
) -> AppServiceResult<()> {
    entries(catalog, &mut page.dependents, binding)?;
    entries(catalog, &mut page.record_routes, None)
}
