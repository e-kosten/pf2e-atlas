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

pub(super) fn links(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut result = vec![];
    for term in atlas_search::facts::training_for(catalog, &route.decision, member) {
        let mut link = requirement_link(&Target::Trained(term.name.clone()), Some(member), None)?;
        link.visit_scope = Binding {
            member: Some(member.clone()),
            provider: Some(route.provider.clone()),
            ..Default::default()
        }
        .encode()?;
        link.qualifications = qualifications(&term, route.decision.mode);
        result.push(link);
    }
    Ok(result)
}

pub(super) fn describe(
    retrieval: &ChoiceProjection<'_>,
    target: &Target,
    binding: &Binding,
    node: &mut ProgressionSubjectView,
) -> AppServiceResult<()> {
    let (Some(provider), Some(member), Target::Trained(name)) =
        (&binding.provider, &binding.member, target)
    else {
        return Err(invalid());
    };
    let catalog = &retrieval.catalog;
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
    node.qualifications
        .push(format!("Through {}.", member_title(retrieval, provider)?));
    node.qualifications
        .extend(qualifications(&term, route.decision.mode));
    node.related.push(requirement_link(target, None, None)?);
    Ok(())
}
