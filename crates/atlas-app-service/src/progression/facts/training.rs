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

fn scope(
    route: &BuildRoute,
    member: &RecordKey,
    filter: Option<&str>,
    inputs: Option<super::super::paths::MemberInputs>,
) -> AppServiceResult<Option<String>> {
    Binding {
        member: Some(member.clone()),
        provider: Some(route.provider.clone()),
        origin_fact: filter.map(str::to_owned),
        inputs,
        ..Default::default()
    }
    .encode()
}

fn grant_source(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    family: BuildChoice,
    member: &RecordKey,
    filter: Option<&str>,
) -> ChoiceScope {
    ChoiceScope {
        member: Some(member.clone()),
        fact: filter.map(str::to_owned),
        ..ChoiceScope::offered(catalog, route, family)
    }
}

// Standard training comes from the member's published proficiency effect.
// Keep the grant and its witness, and carry the same path as the option row.
pub(super) fn bind_grants(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
    member: &RecordKey,
    filter: Option<&str>,
    page: &mut ProgressionGraphPageView,
) -> AppServiceResult<()> {
    matching_grants(&reader.catalog, route, member, page, |node| {
        if matches!(node.subject, ProgressionSubject::Requirement { .. }) {
            node.visit_scope = scope(
                route,
                member,
                filter,
                super::super::paths::MemberInputs::current(reader),
            )?;
        }
        Ok(())
    })
}

fn matching_grants(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
    page: &mut ProgressionGraphPageView,
    mut apply: impl FnMut(&mut ProgressionSubjectView) -> AppServiceResult<()>,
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
            apply(&mut link.neighbor)?;
        }
    }
    Ok(())
}

pub(super) fn links(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
    filter: Option<&str>,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut result = vec![];
    for term in atlas_search::facts::training_for(catalog, &route.decision, member) {
        let mut link = requirement_link(&Target::Trained(term.name.clone()), Some(member), None)?;
        link.visit_scope = scope(route, member, filter, None)?;
        link.qualifications = qualifications(&term, route.decision.mode);
        result.push(link);
    }
    Ok(result)
}

pub(super) struct Selected<'a> {
    pub route: &'a BuildRoute,
    pub member: &'a RecordKey,
    term: Training,
    origin: (String, Option<usize>),
}

impl Selected<'_> {
    pub(super) fn bind_sources(
        &self,
        catalog: &BuildCatalog,
        page: &mut ProgressionGraphPageView,
    ) -> AppServiceResult<()> {
        let member = self.member.to_string();
        matching_grants(catalog, self.route, self.member, page, |node| {
            if matches!(&node.subject, ProgressionSubject::Record { record_key } if *record_key == member)
            {
                node.visit_scope = Some(self.origin.0.clone());
                node.option_count = self.origin.1;
            }
            Ok(())
        })
    }
}

pub(super) fn resolve<'a>(
    retrieval: &'a ChoiceProjection<'_>,
    target: &Target,
    binding: &'a Binding,
    counts: bool,
) -> AppServiceResult<Option<Selected<'a>>> {
    let catalog = &retrieval.catalog;
    let Some(provider) = &binding.provider else {
        if binding.origin_fact.is_some() || binding.inputs.is_some() {
            return Err(invalid());
        }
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
    let source = grant_source(
        catalog,
        route,
        term.family,
        member,
        binding.origin_fact.as_deref(),
    );
    if binding.origin_fact.is_some() || binding.inputs.is_some() {
        if route.decision.mode != Terms::Standard {
            return Err(invalid());
        }
        // A skill can be a consequence of a choice filtered by a different fact.
        // The original member must be available under that exact restriction.
        validate_choice(retrieval, &source)?;
        source.active(catalog)?;
    }
    let origin = match &binding.inputs {
        Some(inputs) => inputs.restore(retrieval, member, &source, counts)?,
        None => (source.encode()?, None),
    };
    Ok(Some(Selected {
        origin,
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
    node.related.push(requirement_link(target, None, None)?);
    Ok(())
}
