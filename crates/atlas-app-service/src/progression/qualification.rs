//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
mod predicate;
use super::{
    graph::invalid_artifact,
    occurrence,
    page::{SelectedPage, Selection},
};
use crate::AppServiceResult;
use atlas_app_model::ProgressionResidualView as Residual;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionGrantDeclarationView as Declaration, ProgressionGrantTriggerTiming as Timing,
    ProgressionRecordQualification as RecordQualification, ProgressionRequirementBody as Fact,
    ProgressionRequirementDisposition as Disposition, ProgressionRequirementView as Requirement,
    ProgressionRouteEvidenceKind as EvidenceKind, ProgressionRoutePrerequisitePolicy as Policy,
    ProgressionRouteQualificationView,
};
use atlas_domain::{
    GrantComparison as Comparison, GrantExpression as Expression, ProficiencyRank,
    ProficiencySubject, RecordKey,
};
use atlas_record::{
    progression::{
        access::qualification::{
            AuthoredBranch, AuthoredPrerequisiteRule as Authored, EvidenceScope,
            authored_prerequisite_rule,
        },
        declared_grant_condition,
    },
    source_content::SourceContentLocator,
    source_record::SourceBackedRecord,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn project<'a, 'r>(
    retrieval: &'r AtlasRetrievalService,
    occurrences: impl Iterator<Item = &'a mut Occurrence>,
    selection: Selection,
) -> AppServiceResult<SelectedPage<'r>> {
    let attach_navigation = !selection.omit_route_navigation;

    let mut keys = BTreeSet::new();
    let mut source_keys = BTreeSet::new();
    let mut grant_targets = BTreeSet::new();
    let mut journal_fields = Vec::new();
    let endpoints = occurrences
        .map(|route| {
            let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
            let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
            keys.extend([provider.clone(), target.clone()]);
            let scope = evidence_scope(route, &provider);
            if scope.is_some() {
                source_keys.insert(provider.clone());
                if matches!(target.pack().as_str(), "feats-srd" | "actionspf2e") {
                    grant_targets.insert(target.clone());
                }
            }
            if let Some((locator, _)) = listing(route, scope)
                && !journal_fields.contains(&locator)
            {
                journal_fields.push(locator);
            }
            Ok((route, provider, target))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let page = SelectedPage::load(
        retrieval,
        selection,
        keys,
        grant_targets.clone(),
        &journal_fields,
    )?;
    if endpoints.is_empty() {
        return Ok(page);
    }
    let sources =
        retrieval.progression_grant_sources(&source_keys.into_iter().collect::<Vec<_>>())?;
    let names = grant_targets
        .into_iter()
        .filter_map(|key| {
            let name = super::record_title(page.summaries.get(&key)?);
            Some((key, name))
        })
        .collect::<BTreeMap<_, _>>();
    let journals = &page.journals;
    let mut passages = Vec::new();
    let mut passage_routes = Vec::new();
    for (route, provider, target) in endpoints {
        let scope = evidence_scope(route, &provider);
        let additional_member = listing(route, scope).and_then(|(field, path)| {
            journals
                .iter()
                .find(|offers| offers.field == field)?
                .members
                .iter()
                .find(|offer| offer.evidence.path == path && offer.target == target)
                .map(|offer| offer.additional)
        });
        let source = sources.get(&provider).map(AsRef::as_ref);
        let authored = source.zip(scope).and_then(|(source, scope)| {
            authored_prerequisite_rule(
                source,
                &target,
                names.get(&target).map_or("", String::as_str),
                scope,
                additional_member == Some(true),
            )
        });
        let context = match scope {
            Some(EvidenceScope::Rule(_)) => Some(ProofContext::Rule),
            Some(EvidenceScope::AdditionalListing) if additional_member != Some(false) => {
                Some(ProofContext::PossibleException)
            }
            _ => None,
        };
        if matches!(route.mechanism, Mechanism::DeclaredGrant { .. }) {
            route.mechanism = Mechanism::DeclaredGrant {
                declaration: declaration(route, source).map(Box::new),
            };
        }
        let grant = declared(route);
        let branch = match grant.and_then(|g| g.expression.as_deref()) {
            Some(Expression::Choice { value, .. }) => Some(value.as_str()),
            _ => None,
        };
        let skills = if grant.is_some_and(|g| g.timing == Timing::OnGrant)
            && !page.requirements(&target).is_empty()
            && let Some(source) = source
            && let Some(evidence) = route
                .evidence
                .iter()
                .find(|e| e.kind == EvidenceKind::Grant)
        {
            atlas_record::progression::access::qualification::training_at_grant(
                source,
                &evidence.location.field,
                names.get(&target).map_or("", String::as_str),
                branch,
            )
        } else {
            vec![]
        };
        let mut result = qualify(
            route,
            page.requirements(&provider),
            page.requirements(&target),
            authored.as_ref().map(|(rule, _)| rule),
            context,
            &skills,
        );
        if let Some((_, locator)) = authored {
            result.evidence.push(occurrence::evidence_view(
                EvidenceKind::RoutePrerequisiteRule,
                &locator,
                None,
            ));
        }
        route.qualification = Some(Box::new(result));
        if attach_navigation {
            occurrence::hydrate(route, retrieval, &page);
        }
        if let Mechanism::DeclaredGrant {
            declaration: Some(grant),
        } = &mut route.mechanism
            && let Some(expression) = grant.expression.as_deref()
            && grant.description.is_none()
        {
            if let Expression::Unsupported { reason } = expression
                && let Some(source) = source
                && let Some(title) = names.get(&target)
                && let Some(branch) =
                    atlas_record::progression::access::qualification::authored_branch(
                        source, reason, title,
                    )
            {
                grant.description = Some(
                    match branch {
                        AuthoredBranch::Evolution => "Granted through this evolution",
                        AuthoredBranch::Enhancement => "Granted through this enhancement",
                    }
                    .into(),
                );
            }
            let locator = SourceContentLocator {
                record: provider,
                owners: Vec::new(),
                field: "/system/description/value".into(),
            };
            if !passages.contains(&locator) {
                passages.push(locator);
            }
            passage_routes.push(route);
        }
    }
    if !passages.is_empty() {
        attach_passages(retrieval, &passages, passage_routes)?;
    }
    Ok(page)
}

/// Resolve only unique prepared references to the actual granted record. The
/// rule declaration and its player-facing explanation have different fields.
fn attach_passages(
    retrieval: &AtlasRetrievalService,
    fields: &[SourceContentLocator],
    routes: Vec<&mut Occurrence>,
) -> AppServiceResult<()> {
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    let bundle = retrieval.read_attributed_content(fields)?;
    let mut targets = BTreeMap::new();
    for field in &bundle.content.fields {
        let Some(html) = field.html.as_deref() else {
            continue;
        };
        let Ok(addresses) =
            atlas_record::source_record::reference_section_addresses(html, field.locator.clone())
        else {
            continue;
        };
        for reference in bundle
            .relationships
            .iter()
            .filter(|r| r.locator == field.locator)
        {
            let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
                &reference.resolution
            else {
                continue;
            };
            // Count every resolved match, including those without an address.
            let address = addresses.get(&reference.ordinal);
            let identity = (field.locator.record.to_string(), key.to_string());
            targets
                .entry(identity)
                .and_modify(|entry| *entry = None)
                .or_insert_with(|| {
                    address.map(|address| {
                        (
                            &field.locator,
                            reference.occurrence_path.as_deref(),
                            address.clone(),
                        )
                    })
                });
        }
    }
    for route in routes {
        let Some(qualification) = route.qualification.as_mut() else {
            continue;
        };
        let Some(Some((locator, path, passage))) =
            targets.get(&(route.provider.clone(), route.target.clone()))
        else {
            continue;
        };
        let mut source = super::navigation(&locator.record, retrieval);
        source.field = Some(locator.field.clone());
        source.passage = Some((*passage).clone());
        let mut evidence =
            occurrence::evidence_view(EvidenceKind::RoutePrerequisiteRule, locator, *path);
        evidence.navigation = Some(Box::new(source));
        qualification.evidence.insert(0, evidence);
    }
    Ok(())
}

fn evidence_scope<'a>(route: &'a Occurrence, provider: &RecordKey) -> Option<EvidenceScope<'a>> {
    match route.mechanism {
        Mechanism::ArchetypeFeat { .. } => EvidenceScope::listing(provider),
        Mechanism::DeclaredGrant { .. }
        | Mechanism::FixedGrant { .. }
        | Mechanism::ScheduledGrant { .. } => Some(EvidenceScope::grant(
            route
                .evidence
                .iter()
                .find(|e| e.kind == EvidenceKind::Grant && e.location.record == *provider)
                .map(|e| e.location.field.as_str()),
        )),
        _ => None,
    }
}
fn listing<'a>(
    route: &'a Occurrence,
    scope: Option<EvidenceScope<'_>>,
) -> Option<(SourceContentLocator, &'a str)> {
    if scope != Some(EvidenceScope::AdditionalListing) {
        return None;
    }
    let evidence = route
        .evidence
        .iter()
        .find(|evidence| evidence.kind == EvidenceKind::ArchetypeListing)?;
    Some((
        SourceContentLocator {
            record: evidence.location.record.clone(),
            owners: evidence.location.owners.clone(),
            field: evidence.location.field.clone(),
        },
        evidence.occurrence.as_deref()?,
    ))
}

fn declared(route: &Occurrence) -> Option<&Declaration> {
    match &route.mechanism {
        Mechanism::DeclaredGrant { declaration } => declaration.as_deref(),
        _ => None,
    }
}

fn declaration(route: &Occurrence, source: Option<&SourceBackedRecord>) -> Option<Declaration> {
    let evidence = route
        .evidence
        .iter()
        .find(|e| e.kind == EvidenceKind::Grant)?;
    let checked = declared_grant_condition(source?, &evidence.location.field)?;
    let timing = match checked.rechecks() {
        Some(true) => Timing::Rechecked,
        Some(false) => Timing::OnGrant,
        None => Timing::Unresolved,
    };
    let expression = checked.condition.map(predicate::project);
    Some(Declaration {
        in_memory_only: checked.in_memory_only,
        reevaluate_on_update: checked.reevaluate_on_update,
        description: expression
            .as_ref()
            .and_then(|expr| predicate::description(expr, timing)),
        expression: expression.map(Box::new),
        timing,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProofContext {
    Rule,
    PossibleException,
}

fn qualify(
    route: &Occurrence,
    provider_tree: &[Requirement],
    target_tree: &[Requirement],
    authored: Option<&Authored>,
    context: Option<ProofContext>,
    skills: &[atlas_record::progression::FixedSkillGrant],
) -> ProgressionRouteQualificationView {
    let grant = declared(route);
    let timing = grant.map(|grant| grant.timing);
    let provider_checked_at_grant = matches!(route.mechanism, Mechanism::FixedGrant { .. })
        || (timing == Some(Timing::OnGrant) && context == Some(ProofContext::Rule));
    let mut policy = match authored {
        Some(Authored::Applies) => Policy::Applies,
        Some(Authored::Waived) => Policy::Waived,
        Some(Authored::WaiveMuse(_) | Authored::WaiveTraining(_)) => Policy::Adjusted,
        None => match route.mechanism {
            Mechanism::ArchetypeFeat { .. } if context == Some(ProofContext::PossibleException) => {
                Policy::Unresolved
            }
            Mechanism::FixedGrant { .. }
            | Mechanism::ScheduledGrant { .. }
            | Mechanism::DeclaredGrant { .. }
                if !target_tree.is_empty() =>
            {
                Policy::Unresolved
            }
            _ => Policy::Applies,
        },
    };
    let mut waived_requirements = Vec::new();
    let mut waived = |leaf: &Requirement| {
        let applies = match (authored, &leaf.body) {
            (
                Some(Authored::WaiveTraining(skill)),
                Fact::Proficiency {
                    subject: ProficiencySubject::Skill { name },
                    minimum: ProficiencyRank::Trained,
                    ..
                },
            ) => skill == name,
            (
                Some(Authored::WaiveMuse(muse)),
                Fact::Record {
                    record_key,
                    qualification: RecordQualification::Muse,
                },
            ) => record_key == muse,
            _ => false,
        };
        if applies {
            waived_requirements.push(leaf.clone());
        }
        applies
    };
    let applicable = match policy {
        Policy::Waived => std::borrow::Cow::Borrowed(&[][..]),
        Policy::Adjusted => std::borrow::Cow::Owned(
            target_tree
                .iter()
                .filter_map(|node| remaining(node, &mut waived))
                .collect::<Vec<_>>(),
        ),
        _ => std::borrow::Cow::Borrowed(target_tree),
    };
    if matches!(authored, Some(Authored::WaiveTraining(_))) && waived_requirements.is_empty() {
        policy = Policy::Unresolved;
    }
    let expression = grant.and_then(|grant| grant.expression.as_deref());
    let check = expression
        .filter(|_| !applicable.is_empty())
        .filter(|expr| predicate::consistent(expr));
    let viable = !matches!(route.mechanism, Mechanism::DeclaredGrant { .. })
        || (grant.is_some()
            && timing != Some(Timing::Unresolved)
            && (expression.is_none() || check.is_some()));
    let mut established = |needed: &Requirement| {
        if !viable || route.provider == route.target {
            return false;
        }
        is_record(needed, &route.provider)
            || check.is_some_and(|expr| stated_trigger(needed, expr))
            || matches!(&needed.body, Fact::Proficiency {subject,minimum,..}
                if skills.iter().any(|skill| skill.subject == *subject && skill.rank >= *minimum))
    };
    let independent = applicable
        .iter()
        .filter_map(|node| remaining(node, &mut established))
        .collect::<Vec<_>>();
    let normal_entry = if !independent.is_empty()
        && viable
        && provider_checked_at_grant
        && route.provider != route.target
        && !provider_tree.is_empty()
        && check.is_none_or(|expr| predicate::permits_entry(expr, provider_tree))
    {
        let normal: Vec<_> = independent
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |needed| {
                    provider_tree.iter().any(|premise| proves(premise, needed))
                })
            })
            .collect();
        (normal != independent).then(|| residual(policy, normal))
    } else {
        None
    };
    ProgressionRouteQualificationView {
        route_requirements: residual(policy, independent),
        normal_entry,
        prerequisite_policy: policy,
        waived_requirements,
        evidence: Vec::new(),
    }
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

fn is_record(node: &Requirement, record: &str) -> bool {
    matches!(&node.body, Fact::Record { record_key, qualification } if qualification.is_identity() && record_key == record)
}

fn proves(premise: &Requirement, needed: &Requirement) -> bool {
    match (&premise.body, &needed.body) {
        (Fact::AnyOf { children }, _) => {
            !children.is_empty() && children.iter().all(|child| proves(child, needed))
        }
        (Fact::AllOf { children }, _) if children.iter().any(|child| proves(child, needed)) => true,
        (_, Fact::AnyOf { children }) => children.iter().any(|child| proves(premise, child)),
        (_, Fact::AllOf { children }) => {
            !children.is_empty() && children.iter().all(|child| proves(premise, child))
        }

        (
            Fact::AttributeMinimum { attribute, minimum },
            Fact::AttributeMinimum {
                attribute: required,
                minimum: threshold,
            },
        ) => attribute == required && minimum >= threshold,
        (
            Fact::Proficiency {
                subject, minimum, ..
            },
            Fact::Proficiency {
                subject: required,
                minimum: threshold,
                ..
            },
        ) => subject == required && minimum >= threshold,
        (Fact::Record { record_key, .. }, Fact::Record { .. }) => {
            is_record(premise, record_key) && is_record(needed, record_key)
        }
        _ => false,
    }
}

fn stated_trigger(needed: &Requirement, expr: &Expression) -> bool {
    match expr {
        Expression::Any { children } => {
            !children.is_empty() && children.iter().all(|child| stated_trigger(needed, child))
        }
        Expression::All { children } => children.iter().any(|child| stated_trigger(needed, child)),
        _ if matches!(&needed.body, Fact::AnyOf { .. }) => needed
            .children()
            .iter()
            .any(|child| stated_trigger(child, expr)),
        Expression::SkillRank {
            skill,
            rank,
            comparison: Comparison::Exact | Comparison::AtLeast | Comparison::Above,
        } => {
            matches!(&needed.body,Fact::Proficiency{subject:ProficiencySubject::Skill{name},minimum,..}
            if name==skill && (rank>=minimum || matches!(expr,Expression::SkillRank{comparison:Comparison::Above,..}) && (*rank as u8)+1==*minimum as u8))
        }
        _ => false,
    }
}

/// None represents a clause already true. A satisfied alternative satisfies its whole group.
fn remaining(
    node: &Requirement,
    covered: &mut impl FnMut(&Requirement) -> bool,
) -> Option<Requirement> {
    let children = node.children();
    if children.is_empty() && matches!(node.body, Fact::AllOf { .. } | Fact::AnyOf { .. }) {
        return Some(node.clone());
    }
    if covered(node) {
        return None;
    }
    let mut kept = match &node.body {
        Fact::AllOf { .. } => children
            .iter()
            .filter_map(|child| remaining(child, covered))
            .collect::<Vec<_>>(),
        Fact::AnyOf { .. } => {
            // Visit every branch so that exceptions retain every waived path.
            let mut satisfied = false;
            let kept = children
                .iter()
                .filter_map(|child| {
                    let rest = remaining(child, covered);
                    satisfied |= rest.is_none();
                    rest
                })
                .collect();
            if satisfied {
                return None;
            }
            kept
        }
        _ => return Some(node.clone()),
    };
    match kept.len() {
        0 => None,
        1 => kept.pop(),
        _ => Some(Requirement {
            body: match node.body {
                Fact::AllOf { .. } => Fact::AllOf { children: kept },
                _ => Fact::AnyOf { children: kept },
            },
            label: node.label.clone(),
            link_suffix: node.link_suffix.clone(),
            path: node.path.clone(),
            subject_key: node.subject_key.clone(),
            navigation: node.navigation.clone(),
            source_location: node.source_location.clone(),
            has_prerequisites: node.has_prerequisites,
        }),
    }
}

#[cfg(test)]
mod tests;
