//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
mod predicate;
pub(super) use predicate::{choice_labels::label as choice_label, label as option_label};

pub(super) fn outcome_guard(expr: &atlas_domain::ActivationCondition) -> Option<String> {
    predicate::text(&predicate::project(expr.clone()), Timing::OnGrant)
}
use super::{
    graph::invalid_artifact,
    occurrence,
    page::{SelectedPage, Selection, Terms},
};
use crate::AppServiceResult;
use atlas_app_model::ProgressionResidualView as Residual;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionConditionView, ProgressionGrantDeclarationView as Declaration,
    ProgressionGrantTriggerTiming as Timing, ProgressionProjectedCondition,
    ProgressionRequirementBody as Fact, ProgressionRequirementDisposition as Disposition,
    ProgressionRequirementView as Requirement, ProgressionRouteEvidenceKind as EvidenceKind,
    ProgressionRoutePrerequisitePolicy as Policy, ProgressionRouteQualificationView,
};
use atlas_domain::{
    ActivationCondition as Expression, GrantComparison as Comparison, ProficiencySubject, RecordKey,
};
use atlas_record::{
    progression::{
        Declaration as SourceDeclaration,
        access::{AccessMechanism, qualification::AuthoredBranch},
        qualification::{self as proof, Route},
    },
    source_content::SourceContentLocator,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

fn choice_name(value: &str) -> String {
    let mut name = value.replace(['-', '_'], " ");
    if let Some(letter) = name.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    name
}

pub(super) fn project<'a, 'r>(
    retrieval: &'r AtlasRetrievalService,
    occurrences: impl Iterator<Item = &'a mut Occurrence>,
    mut selection: Selection,
) -> AppServiceResult<SelectedPage<'r>> {
    let attach_navigation = !selection.omit_route_navigation;
    let terms = std::mem::take(&mut selection.terms);
    let mut keys = BTreeSet::new();
    let mut named = BTreeSet::new();
    let mut endpoints = Vec::new();
    for route in occurrences {
        let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
        let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
        keys.extend([provider.clone(), target.clone()]);
        let input = terms.get(&route.id);
        let mut passage = |locator: &SourceContentLocator| {
            if attach_navigation && !selection.offers.contains(locator) {
                selection.offers.push(locator.clone());
            }
        };
        match input {
            Some(Terms::Award(receipt, earlier)) => {
                if let Some(pair) = &receipt.terms.substitution {
                    named.insert(pair.original.clone());
                }
                if let Some((locator, _)) = &receipt.terms.passage {
                    passage(locator);
                }
                apply_declaration(route, receipt.terms.declaration.as_ref());
                if let Mechanism::DeclaredGrant {
                    declaration: Some(value),
                } = &mut route.mechanism
                {
                    value.earlier = earlier.as_deref().cloned();
                    if let Some(branch) = &receipt.terms.branch {
                        value.description = Some(
                            match branch {
                                AuthoredBranch::Evolution => "Granted through this evolution",
                                AuthoredBranch::Enhancement => "Granted through this enhancement",
                            }
                            .into(),
                        );
                    }
                }
            }
            Some(Terms::Access(mechanism)) => {
                if let AccessMechanism::ArchetypeFeat { listing, .. } = mechanism.as_ref()
                    && !listing.exceptions.is_empty()
                {
                    passage(&description(&provider));
                }
            }
            None if matches!(
                &route.mechanism,
                Mechanism::ScheduledGrant {}
                    | Mechanism::FixedGrant {}
                    | Mechanism::DeclaredGrant { .. }
            ) =>
            {
                return Err(invalid_artifact("missing receipt for progression occurrence").into());
            }
            None => {}
        }
        endpoints.push((route, provider, target, input));
    }
    let page = SelectedPage::load(retrieval, selection, keys.clone(), named)?;
    let trees = keys
        .iter()
        .map(|key| {
            let clauses = page
                .projection
                .records
                .get(key)
                .map_or(&[][..], |r| r.requirements.as_slice());
            (key, proof::requirements(clauses))
        })
        .collect::<BTreeMap<_, _>>();
    for (route, provider, target, input) in endpoints {
        let context = match input {
            Some(Terms::Award(receipt, _)) => Route::Award(receipt),
            Some(Terms::Access(access)) => Route::Explicit(access),
            None => Route::Offer,
        };
        let result = proof::qualify(
            &provider,
            &target,
            context,
            &trees[&provider],
            &trees[&target],
        );
        let mut view = project_result(&result, &provider, page.requirements(&target))?;
        let mut cite = |locator: &SourceContentLocator, path: Option<&str>| {
            let mut evidence =
                occurrence::evidence_view(EvidenceKind::RoutePrerequisiteRule, locator, path);
            if attach_navigation && let Some(path) = path {
                let mut nav = super::navigation(&locator.record, retrieval);
                nav.field = Some(locator.field.clone());
                nav.passage = page.passage(&evidence.location, path);
                evidence.navigation = Some(Box::new(nav));
            }
            view.evidence.push(evidence);
        };
        match input {
            Some(Terms::Award(receipt, earlier)) => {
                let terms = &receipt.terms;
                if let Some(pair) = &terms.substitution
                    && let Mechanism::DeclaredGrant { declaration } = &mut route.mechanism
                {
                    let facts = declaration.get_or_insert_with(|| {
                        Box::new(Declaration {
                            earlier: earlier.as_deref().cloned(),
                            substitution: None,
                            expression: None,
                            description: None,
                            timing: Timing::OnGrant,
                            in_memory_only: None,
                            reevaluate_on_update: None,
                        })
                    });
                    let condition = &pair.condition;
                    facts.substitution = Some(Box::new(pair.clone()));
                    facts.description = Some(if target == pair.replacement {
                        let name = page
                            .summaries
                            .get(&pair.original)
                            .map(super::record_title)
                            .unwrap_or_else(|| "the original feat".into());
                        format!("If {condition}, you gain this feat instead of {name}.")
                    } else {
                        format!("You gain this feat unless {condition}.")
                    });
                }
                if let Some((locator, path)) = &terms.passage {
                    cite(locator, Some(path));
                } else if let Some(locator) = terms
                    .exception
                    .as_ref()
                    .map(|(_, l)| l)
                    .or(terms.training.passage.as_ref())
                {
                    cite(locator, None);
                }
            }
            Some(Terms::Access(access)) => {
                if let AccessMechanism::ArchetypeFeat { listing, .. } = access.as_ref()
                    && result.policy == proof::Policy::Adjusted
                {
                    let locator = description(&provider);
                    if listing.exceptions.is_empty() {
                        cite(&locator, None);
                    }
                    for path in &listing.exceptions {
                        cite(&locator, Some(path));
                    }
                }
            }
            None => {}
        }
        route.qualification = Some(Box::new(view));
        if attach_navigation {
            occurrence::hydrate(route, retrieval, &page);
        }
    }
    Ok(page)
}

fn description(provider: &RecordKey) -> SourceContentLocator {
    SourceContentLocator {
        record: provider.clone(),
        owners: Vec::new(),
        field: atlas_record::progression::access::description().into(),
    }
}

fn project_result(
    result: &proof::Qualification<'_>,
    provider: &RecordKey,
    original: &[Requirement],
) -> AppServiceResult<ProgressionRouteQualificationView> {
    let policy = match result.policy {
        proof::Policy::Unresolved => Policy::Unresolved,
        proof::Policy::Applies => Policy::Applies,
        proof::Policy::Adjusted => Policy::Adjusted,
        proof::Policy::Waived => Policy::Waived,
    };
    let mut labels = BTreeMap::new();
    fn collect<'a>(labels: &mut BTreeMap<&'a str, &'a Requirement>, roots: &'a [Requirement]) {
        for node in roots {
            labels.insert(&node.path, node);
            collect(labels, node.children());
        }
    }
    collect(&mut labels, original);
    fn render(
        nodes: &[proof::Requirement<'_>],
        labels: &BTreeMap<&str, &Requirement>,
        provider: &RecordKey,
    ) -> AppServiceResult<Vec<Requirement>> {
        nodes
            .iter()
            .map(|node| {
                let mut view = (*labels
                    .get(node.path.as_str())
                    .ok_or_else(|| invalid_artifact("missing addressed prerequisite"))?)
                .clone();
                if let Fact::AllOf { children } | Fact::AnyOf { children } = &mut view.body {
                    *children = render(&node.children, labels, provider)?;
                }
                if let Some(alternative) = &node.alternative {
                    show_alternative(&mut view, alternative, &description(provider));
                }
                Ok(view)
            })
            .collect()
    }
    let residual_view = |nodes: &[proof::Requirement<'_>]| -> AppServiceResult<_> {
        let mut views = render(nodes, &labels, provider)?;
        if views.len() > 1
            && let Some(root) = labels.get("/requirements")
        {
            let mut group = (*root).clone();
            group.body = Fact::AllOf { children: views };
            views = vec![group];
        }
        Ok(residual(policy, views))
    };
    let evidence = result
        .training_fields
        .iter()
        .map(|field| {
            occurrence::evidence_view(
                EvidenceKind::Training,
                &SourceContentLocator {
                    record: provider.clone(),
                    owners: vec![],
                    field: field.clone(),
                },
                None,
            )
        })
        .collect();
    Ok(ProgressionRouteQualificationView {
        prerequisite_policy: policy,
        route_requirements: residual_view(&result.residual)?,
        normal_entry: result
            .normal_entry
            .as_deref()
            .map(residual_view)
            .transpose()?,
        waived_requirements: render(&result.waived, &labels, provider)?,
        evidence,
    })
}

fn apply_declaration(route: &mut Occurrence, checked: Option<&SourceDeclaration>) {
    if matches!(route.mechanism, Mechanism::DeclaredGrant { .. }) {
        route.mechanism = Mechanism::DeclaredGrant {
            declaration: checked.map(declaration).map(Box::new),
        };
    }
    if let Some(checked) = checked {
        route.allow_duplicate = checked.allow_duplicate;
        route.grant_choices = checked
            .choices
            .iter()
            .map(|selection| selection.output.clone())
            .collect();
        for choice in &checked.choices {
            use atlas_domain::GrantChoice;
            if !choice.has_caption() {
                continue;
            }
            match &choice.output {
                GrantChoice::Literal { value, .. } => route
                    .notes
                    .push(format!("{} (preselected)", choice_name(value))),
                GrantChoice::FromChoice { values, .. } if values.len() > 5 => route
                    .notes
                    .push("Uses your selection from the granting rule".into()),
                GrantChoice::FromChoice { values, .. } => route.notes.push(format!(
                    "Uses your choice of {}",
                    values
                        .iter()
                        .map(|v| choice_name(v))
                        .collect::<Vec<_>>()
                        .join(" or ")
                )),
                GrantChoice::ChosenLore { .. } => route.notes.push("Uses your chosen Lore".into()),
                GrantChoice::KineticElement { .. } => {
                    route.notes.push("Uses one of your kinetic elements".into())
                }
                GrantChoice::Unresolved { .. } => {}
            }
        }
    }
}

fn declaration(checked: &SourceDeclaration) -> Declaration {
    let timing = match checked.rechecks() {
        Some(true) => Timing::Rechecked,
        Some(false) => Timing::OnGrant,
        None => Timing::Unresolved,
    };
    let expression = checked.condition.clone().map(predicate::project);
    Declaration {
        earlier: None,
        substitution: None,
        in_memory_only: checked.in_memory_only,
        reevaluate_on_update: checked.reevaluate_on_update,
        description: expression
            .as_ref()
            .and_then(|expr| predicate::description(expr, timing)),
        expression: expression.map(Box::new),
        timing,
    }
}

fn show_alternative(
    node: &mut Requirement,
    terms: &proof::Alternative,
    locator: &SourceContentLocator,
) {
    let Fact::Proficiency {
        minimum,
        rank_label,
        ..
    } = &node.body
    else {
        return;
    };
    let (minimum, rank_label) = (*minimum, rank_label.clone());
    let alternative = &terms.skill;
    let class = terms.class.as_str();
    let new = |suffix: &str, label: String, body| Requirement {
        label_is_summary: matches!(body, Fact::AnyOf { .. } | Fact::AllOf { .. }),
        path: format!("{}/alternative/{suffix}", node.path),
        label,
        body,
        source_location: Some(crate::projection::content_location(locator.clone())),
        subject_key: None,
        navigation: None,
        link_suffix: None,
        has_prerequisites: false,
    };
    let skill = new(
        "skill",
        format!("{rank_label} in {alternative}"),
        Fact::Proficiency {
            subject: ProficiencySubject::Skill {
                name: alternative.into(),
            },
            minimum,
            rank_label: rank_label.clone(),
        },
    );
    let article = if class.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    let guard = new(
        "class",
        format!("You’re {article} {class}"),
        Fact::Condition {
            condition: ProgressionConditionView::Projected(
                ProgressionProjectedCondition::ClassIs {
                    class: class.into(),
                },
            ),
        },
    );
    let label = format!("{rank_label} in {alternative} if you’re {article} {class}");
    let branch = new(
        "guarded",
        label,
        Fact::AllOf {
            children: vec![skill, guard],
        },
    );
    *node = new(
        "either",
        format!(
            "{}, or {} in {alternative} if you’re {article} {class}",
            node.label,
            rank_label.to_lowercase()
        ),
        Fact::AnyOf {
            children: vec![node.clone(), branch],
        },
    );
}

fn residual(policy: Policy, requirements: Vec<Requirement>) -> Residual {
    if policy == Policy::Waived {
        return Residual::Waived;
    }
    if requirements.is_empty() {
        return Residual::Covered;
    }
    if requirements.iter().any(missing_representation) {
        return Residual::Incomplete {
            requirements,
            disposition: if policy == Policy::Unresolved {
                Disposition::Conditional
            } else {
                Disposition::Applicable
            },
        };
    }
    if policy == Policy::Unresolved {
        return Residual::Conditional { requirements };
    }
    Residual::Required { requirements }
}

fn missing_representation(node: &Requirement) -> bool {
    node.has_unavailable_text() || node.children().iter().any(missing_representation)
}

#[cfg(test)]
mod tests;
