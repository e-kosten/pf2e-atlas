//! Bind a skill to the exact path that supplied it. The ordinary unscoped
//! rank still offers every qualifying family and all existing outcomes.
use super::*;
use atlas_record::progression::facts::training::{Selection, Training};

fn qualifications(term: &Training, mode: Terms) -> Vec<String> {
    let mut result = vec![];
    match &term.selection {
        Selection::Fixed => {}
        Selection::Alternative => result.push("If you select this skill.".into()),
        Selection::Junction => {
            result.push("Only if you select this element’s skill junction.".into())
        }
        Selection::Tradition(tradition) => {
            if term.family == BuildChoice::Patron {
                result.push(format!("For the {tradition} tradition."));
            } else if term.family == BuildChoice::Bloodline {
                result.push(format!(
                    "Only if you choose an exemplar with the {tradition} tradition."
                ));
            } else {
                result.push(format!("If you select the {tradition} tradition."));
            }
        }
        Selection::Style => {
            result.push("Choose Acrobatics or your style’s skill. If already trained in both, choose another skill.".into());
        }
    }
    if mode == Terms::Reduced && term.selection != Selection::Style {
        result.push("If already trained, choose another skill instead.".into());
    }
    result
}

fn scope(route: &BuildRoute, member: &RecordKey) -> AppServiceResult<Option<String>> {
    Binding {
        member: Some(member.clone()),
        provider: Some(route.provider.clone()),
        ..Default::default()
    }
    .encode()
}

// Standard training comes from the member's published proficiency effect.
// Keep the grant and its witness, and carry the same path as the option row.
pub(super) fn bind_grants(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
    page: &mut ProgressionGraphPageView,
) -> AppServiceResult<()> {
    let Some(family) = route.decision.choice else {
        return Ok(());
    };
    if route.decision.mode != Terms::Standard || catalog.member_training(member).is_empty() {
        return Ok(());
    }
    for link in &mut page.links {
        if let ProgressionPathAccessView::Relation(relation) = &link.route
            && let ProgressionPathAccessKind::Effect { outcome } = &relation.kind
            && let atlas_domain::Effect::Proficiency(rank) = &outcome.effect
            && let Some(term) = atlas_record::progression::facts::training::from_outcome(
                family,
                outcome.condition.as_ref(),
                rank,
            )
            && catalog.member_training(member).contains(&term)
        {
            match &link.neighbor.subject {
                ProgressionSubject::Requirement { .. } => {
                    link.neighbor.visit_scope = scope(route, member)?
                }
                ProgressionSubject::Record { record_key } if *record_key == member.to_string() => {
                    let mut source = ChoiceScope::offered(catalog, route, family);
                    source.member = Some(member.clone());
                    link.neighbor.visit_scope = Some(source.encode()?);
                }
                _ => {}
            }
        }
    }
    Ok(())
}

pub(super) fn links(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut result = vec![];
    for term in atlas_search::facts::training_for(catalog, &route.decision, member) {
        let mut link = requirement_link(&Target::Trained(term.name.clone()), Some(member), None)?;
        link.visit_scope = scope(route, member)?;
        link.qualifications = qualifications(&term, route.decision.mode);
        result.push(link);
    }
    Ok(result)
}

pub(super) struct Selected<'a> {
    pub route: &'a BuildRoute,
    pub member: &'a RecordKey,
    term: Training,
}

pub(super) fn resolve<'a>(
    catalog: &'a BuildCatalog,
    target: &Target,
    binding: &'a Binding,
) -> AppServiceResult<Option<Selected<'a>>> {
    let Some(provider) = &binding.provider else {
        return Ok(None);
    };
    let (Some(member), Target::Trained(name)) = (&binding.member, target) else {
        return Err(invalid());
    };
    let (route, term) = catalog
        .from_provider(provider)
        .filter(|r| r.candidates.contains(member))
        .find_map(|r| {
            atlas_search::facts::training_for(catalog, &r.decision, member)
                .into_iter()
                .find(|t| &t.name == name)
                .map(|t| (r, t))
        })
        .ok_or_else(invalid)?;
    Ok(Some(Selected {
        route,
        member,
        term,
    }))
}

pub(super) fn describe(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    selected: &Selected<'_>,
    node: &mut ProgressionSubjectView,
) -> AppServiceResult<()> {
    node.qualifications.push(format!(
        "Through {}.",
        member_title(retrieval, &selected.route.provider)?
    ));
    node.qualifications
        .extend(qualifications(&selected.term, selected.route.decision.mode));
    node.facts.push(requirement_link(target, None, None)?);
    Ok(())
}
