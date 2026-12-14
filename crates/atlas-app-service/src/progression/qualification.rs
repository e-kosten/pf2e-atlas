//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
mod predicate;
use super::{RequirementProjection, graph::invalid_artifact, occurrence};
use crate::AppServiceResult;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionGrantConditionView as Condition, ProgressionGrantTriggerTiming as Timing,
    ProgressionGrantTriggerView, ProgressionProficiencySubjectView,
    ProgressionRequirementFactView as Fact, ProgressionRequirementKind as Kind,
    ProgressionRequirementView as Requirement, ProgressionRouteEvidenceKind as EvidenceKind,
    ProgressionRoutePrerequisitePolicy as Policy, ProgressionRouteQualificationView,
};
use atlas_app_model::{
    ProgressionGrantComparison as Comparison, ProgressionGrantExpression as Expression,
    ProgressionResidualView as Residual,
};
use atlas_domain::RecordKey;
use atlas_record::{
    progression::{
        access::{
            JournalOffers,
            qualification::{
                AuthoredPrerequisiteRule as Authored, LOREMASTER, authored_prerequisite_rule,
            },
        },
        declared_grant_condition,
    },
    source_content::{ContentReferenceOccurrence, SourceContentLocator},
    source_record::SourceBackedRecord,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn project<'a>(
    retrieval: &AtlasRetrievalService,
    occurrences: impl Iterator<Item = &'a mut Occurrence>,
    ordinary: impl Fn(&RecordKey) -> Option<Vec<Requirement>>,
) -> AppServiceResult<()> {
    let routes = occurrences.collect::<Vec<_>>();
    if routes.is_empty() {
        return Ok(());
    }
    let mut keys = BTreeSet::new();
    let mut source_keys = BTreeSet::new();
    let mut grant_targets = BTreeSet::new();
    let mut journal_fields = Vec::new();
    let endpoints = routes
        .iter()
        .map(|route| {
            let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
            let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
            keys.extend([provider.clone(), target.clone()]);
            if matches!(
                route.mechanism,
                Mechanism::DeclaredGrant { .. }
                    | Mechanism::FixedGrant { .. }
                    | Mechanism::ScheduledGrant { .. }
            ) || route.provider == LOREMASTER
            {
                source_keys.insert(provider.clone());
                if matches!(target.pack().as_str(), "feats-srd" | "actionspf2e") {
                    grant_targets.insert(target.clone());
                }
            }
            if let Some((locator, _)) = loremaster_listing(route)
                && !journal_fields.contains(&locator)
            {
                journal_fields.push(locator);
            }
            Ok((provider, target))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let mut trees = BTreeMap::new();
    let mut missing = Vec::new();
    for key in keys {
        if let Some(tree) = ordinary(&key) {
            trees.insert(key, tree);
        } else {
            missing.push(key);
        }
    }
    if !missing.is_empty() {
        let projection = RequirementProjection::load(retrieval, &missing)?;
        trees.extend(missing.into_iter().map(|key| {
            let tree = projection.tree(&key).0;
            (key, tree)
        }));
    }
    let sources =
        retrieval.progression_grant_sources(&source_keys.into_iter().collect::<Vec<_>>())?;
    let names = if grant_targets.is_empty() {
        BTreeMap::new()
    } else {
        retrieval
            .get_records(atlas_search::GetRecordsRequest {
                record_keys: &grant_targets.into_iter().collect::<Vec<_>>(),
            })?
            .records
            .into_iter()
            .map(|record| (record.key.clone(), super::record_title(&record)))
            .collect()
    };
    let journals = journal_offers(retrieval, &journal_fields)?;
    let mut passages = Vec::new();
    let mut routes = routes;
    for (route, (provider, target)) in routes.iter_mut().zip(endpoints) {
        let additional_member = loremaster_listing(route).and_then(|(field, path)| {
            journals
                .iter()
                .find(|offers| offers.field == field)?
                .members
                .iter()
                .find(|offer| offer.evidence.path == path && offer.target == target)
                .map(|offer| offer.additional)
        });
        let source = sources.get(&provider).map(AsRef::as_ref);
        let authored = source.and_then(|source| {
            let supported = match route.mechanism {
                Mechanism::ArchetypeFeat { .. } => route.provider == LOREMASTER,
                Mechanism::FixedGrant { .. }
                | Mechanism::DeclaredGrant { .. }
                | Mechanism::ScheduledGrant { .. } => true,
                _ => false,
            };
            supported
                .then(|| {
                    authored_prerequisite_rule(
                        source,
                        &target,
                        names.get(&target).map_or("", String::as_str),
                        route
                            .evidence
                            .iter()
                            .find(|e| {
                                e.location.record == provider
                                    && e.location.field.starts_with("/system/rules/")
                            })
                            .map(|e| e.location.field.as_str()),
                        additional_member == Some(true),
                    )
                })
                .flatten()
        });
        let timing_and_trigger = declared_trigger(route, source);
        let branch = match timing_and_trigger
            .1
            .as_ref()
            .and_then(|t| t.expression.as_deref())
        {
            Some(Expression::Option {
                family: atlas_app_model::ProgressionGrantOption::Choice,
                value,
                producer: Some(_),
            }) => Some(value.as_str()),
            _ => None,
        };
        let skills = if timing_and_trigger.0 == Some(Timing::OnGrant)
            && !trees[&target].is_empty()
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
            &trees[&provider],
            &trees[&target],
            authored.as_ref().map(|(rule, _)| rule),
            additional_member,
            timing_and_trigger,
            &skills,
        );
        if let Some((_, locator)) = authored {
            result.evidence.push(occurrence::evidence_view(
                EvidenceKind::RoutePrerequisiteRule,
                &locator,
                None,
            ));
        }
        if let Some(Expression::Unsupported { reason }) = result
            .trigger
            .as_ref()
            .and_then(|t| t.expression.as_deref())
            && let Some(source) = source
            && let Some(title) = names.get(&target)
            && atlas_record::progression::access::qualification::authored_branch(
                source, reason, title,
            )
        {
            let evolution = reason == "evolution_branch";
            if let Some(trigger) = result.trigger.as_mut() {
                trigger.description = Some(
                    if evolution {
                        "Granted through this evolution"
                    } else {
                        "Granted through this enhancement"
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
        }
        route.qualification = Some(Box::new(result));
    }
    if !passages.is_empty() {
        attach_passages(retrieval, &passages, routes)?;
    }
    Ok(())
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
            let Some(address) = addresses.get(&reference.ordinal) else {
                continue;
            };
            let identity = (field.locator.record.to_string(), key.to_string());
            targets
                .entry(identity)
                .and_modify(|entry| *entry = None)
                .or_insert(Some((
                    &field.locator,
                    reference.occurrence_path.as_deref(),
                    address.clone(),
                )));
        }
    }
    for route in routes {
        let Some(qualification) = route.qualification.as_mut() else {
            continue;
        };
        if !matches!(qualification.trigger.as_ref().and_then(|t| t.expression.as_deref()),Some(Expression::Unsupported{reason}) if matches!(reason.as_str(),"evolution_branch"|"enhancement_branch"))
            || qualification
                .trigger
                .as_ref()
                .is_none_or(|t| t.description.is_none())
        {
            continue;
        }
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

fn loremaster_listing(route: &Occurrence) -> Option<(SourceContentLocator, &str)> {
    if route.provider != LOREMASTER || !matches!(route.mechanism, Mechanism::ArchetypeFeat { .. }) {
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

fn journal_offers(
    retrieval: &AtlasRetrievalService,
    fields: &[SourceContentLocator],
) -> AppServiceResult<Vec<JournalOffers>> {
    if fields.is_empty() {
        return Ok(Vec::new());
    }
    let bundle = retrieval.read_attributed_content(fields)?;
    bundle
        .content
        .fields
        .iter()
        .filter_map(|field| {
            let html = field.html.as_deref()?;
            let references = bundle
                .relationships
                .iter()
                .filter(|reference| reference.locator == field.locator)
                .filter_map(|reference| {
                    Some(ContentReferenceOccurrence {
                        ordinal: reference.ordinal,
                        path: reference.occurrence_path.clone()?,
                        kind: reference.details.reference_kind.clone()?,
                        authored_target: reference.authored_target.clone()?,
                        resolution: reference.resolution.clone(),
                        visible: true,
                        audiences: reference.details.audiences.clone(),
                        label: reference.details.label.clone()?,
                    })
                })
                .collect::<Vec<_>>();
            Some(
                JournalOffers::read_field(&field.locator, html, &references)
                    .map_err(invalid_artifact),
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

fn declared_trigger(
    route: &mut Occurrence,
    source: Option<&SourceBackedRecord>,
) -> (Option<Timing>, Option<ProgressionGrantTriggerView>) {
    let Mechanism::DeclaredGrant { condition } = &mut route.mechanism else {
        return (None, None);
    };
    let declaration = route
        .evidence
        .iter()
        .find(|evidence| evidence.kind == EvidenceKind::Grant);
    let checked = source
        .zip(declaration)
        .and_then(|(source, evidence)| declared_grant_condition(source, &evidence.location.field));
    let Some(checked) = checked else {
        return (
            Some(Timing::Unresolved),
            Some(ProgressionGrantTriggerView {
                in_memory_only: false,
                condition: Condition::Unmodeled {},
                expression: Some(Box::new(Expression::Unsupported {
                    reason: "unreadable_declaration".into(),
                })),
                description: None,
                timing: Timing::Unresolved,
            }),
        );
    };
    let timing = match checked.reevaluate_on_update {
        Some(true) => Timing::Rechecked,
        Some(false) => Timing::OnGrant,
        None => Timing::Unresolved,
    };
    let expression = checked.condition.map(predicate::project);
    *condition = expression.as_ref().map(predicate::legacy);
    let trigger = expression.map(|expression| ProgressionGrantTriggerView {
        in_memory_only: checked.in_memory_only,
        description: predicate::description(&expression, timing),
        condition: predicate::legacy(&expression),
        expression: Some(Box::new(expression)),
        timing,
    });
    (Some(timing), trigger)
}

fn qualify(
    route: &Occurrence,
    provider_tree: &[Requirement],
    target_tree: &[Requirement],
    authored: Option<&Authored>,
    additional_loremaster_member: Option<bool>,
    (timing, trigger): (Option<Timing>, Option<ProgressionGrantTriggerView>),
    skills: &[atlas_record::progression::FixedSkillGrant],
) -> ProgressionRouteQualificationView {
    let provider_checked_at_grant = matches!(route.mechanism, Mechanism::FixedGrant { .. })
        || (timing == Some(Timing::OnGrant)
            && route.evidence.iter().any(|evidence| {
                evidence.kind == EvidenceKind::Grant
                    && evidence.location.field.starts_with("/system/rules/")
            }));
    let mut policy = match authored {
        Some(Authored::Applies) => Policy::Applies,
        Some(Authored::Waived) => Policy::Waived,
        Some(Authored::WaiveMuse(_) | Authored::WaiveTraining(_)) => Policy::Adjusted,
        None => match route.mechanism {
            Mechanism::ArchetypeFeat { .. }
                if route.provider == LOREMASTER && additional_loremaster_member != Some(false) =>
            {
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
    let waiver = match authored {
        Some(Authored::WaiveMuse(record)) => Some(*record),
        _ => None,
    };
    let mut waived_requirements = Vec::new();
    let applicable = match policy {
        Policy::Waived => Vec::new(),
        _ => target_tree.iter().filter_map(|node| remaining(node, &mut |leaf| {
            if matches!((authored,&leaf.fact),
                 (Some(Authored::WaiveTraining(skill)),Some(Fact::Proficiency{subject:ProgressionProficiencySubjectView::Skill{name},minimum:atlas_app_model::ProgressionRank::Trained,..})) if skill==name)
              || waiver.is_some_and(|muse| {
                matches!(&leaf.fact, Some(Fact::Record { record_key }) if record_key == muse)
                    && leaf.link_suffix.as_deref().is_none_or(|suffix| suffix.trim().eq_ignore_ascii_case("muse"))
            }) {
                waived_requirements.push(leaf.clone());
                return true;
            }
            false
        })).collect(),
    };
    if matches!(authored, Some(Authored::WaiveTraining(_))) && waived_requirements.is_empty() {
        policy = Policy::Unresolved;
    }
    let check = trigger
        .as_ref()
        .filter(|t| t.timing != Timing::Unresolved)
        .and_then(|t| t.expression.as_deref())
        .filter(|expr| predicate::consistent(expr));
    // An unreadable or inconsistent check cannot discharge a requirement.
    let viable = trigger.is_none() || check.is_some();
    let independent = applicable.iter().filter_map(|node| {
        remaining(node,&mut |needed| {
            if !viable || route.provider == route.target {return false;}
            is_record(needed,&route.provider)
                || check.is_some_and(|expr|stated_trigger(needed,expr))
                || skills.iter().any(|skill| {
                    let fact=super::requirement_facts::proficiency(&skill.subject,skill.rank);
                    matches!((&fact,&needed.fact),
                        (Fact::Proficiency{subject,minimum,..},Some(Fact::Proficiency{subject:required,minimum:threshold,..}))
                            if subject==required && minimum>=threshold)
                })
        })
    }).collect::<Vec<_>>();
    let normal = if viable
        && provider_checked_at_grant
        && route.provider != route.target
        && !provider_tree.is_empty()
        && check.is_none_or(|expr| predicate::permits_entry(expr, provider_tree))
    {
        independent
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |needed| {
                    provider_tree.iter().any(|premise| proves(premise, needed))
                })
            })
            .collect()
    } else {
        independent.clone()
    };
    let normal_entry = (normal != independent).then(|| residual(policy, normal.clone()));
    let route_requirements = Some(residual(policy, independent));
    let additional_requirements = if matches!(policy, Policy::Applies | Policy::Adjusted) {
        normal
    } else {
        Vec::new()
    };
    let complete = policy != Policy::Unresolved
        && timing != Some(Timing::Unresolved)
        && !additional_requirements.iter().any(lacks_mechanical_fact)
        && trigger.as_ref().is_none_or(|trigger| {
            trigger.timing != Timing::Unresolved
                && !matches!(trigger.condition, Condition::Unmodeled {})
        });
    ProgressionRouteQualificationView {
        route_requirements,
        normal_entry,
        prerequisite_policy: policy,
        additional_requirements,
        complete,
        waived_requirements,
        trigger,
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
        return Residual::Incomplete { requirements };
    }
    if policy == Policy::Unresolved {
        return Residual::Conditional { requirements };
    }
    Residual::Required { requirements }
}

fn lacks_mechanical_fact(node: &Requirement) -> bool {
    node.kind == Kind::Unresolved || node.children.iter().any(lacks_mechanical_fact)
}

fn missing_representation(node: &Requirement) -> bool {
    node.has_unavailable_text() || node.children.iter().any(missing_representation)
}

fn is_record(node: &Requirement, record: &str) -> bool {
    node.link_suffix.is_none()
        && matches!(&node.fact, Some(Fact::Record { record_key }) if record_key == record)
}

fn proves(premise: &Requirement, needed: &Requirement) -> bool {
    if premise.kind == Kind::AnyOf {
        return !premise.children.is_empty()
            && premise.children.iter().all(|child| proves(child, needed));
    }
    if premise.kind == Kind::AllOf && premise.children.iter().any(|child| proves(child, needed)) {
        return true;
    }
    if needed.kind == Kind::AnyOf {
        return needed.children.iter().any(|child| proves(premise, child));
    }
    if needed.kind == Kind::AllOf {
        return !needed.children.is_empty()
            && needed.children.iter().all(|child| proves(premise, child));
    }
    match (&premise.fact, &needed.fact) {
        (
            Some(Fact::AttributeMinimum { attribute, minimum }),
            Some(Fact::AttributeMinimum {
                attribute: required,
                minimum: threshold,
            }),
        ) => attribute == required && minimum >= threshold,
        (
            Some(Fact::Proficiency {
                subject, minimum, ..
            }),
            Some(Fact::Proficiency {
                subject: required,
                minimum: threshold,
                ..
            }),
        ) => subject == required && minimum >= threshold,
        (Some(Fact::Record { record_key }), Some(Fact::Record { .. })) => {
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
        _ if needed.kind == Kind::AnyOf => needed
            .children
            .iter()
            .any(|child| stated_trigger(child, expr)),
        Expression::SkillRank {
            skill,
            rank,
            comparison: Comparison::Exact | Comparison::AtLeast | Comparison::Above,
        } => {
            matches!(&needed.fact,Some(Fact::Proficiency{subject:ProgressionProficiencySubjectView::Skill{name},minimum,..})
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
    if node.children.is_empty() && matches!(node.kind, Kind::AllOf | Kind::AnyOf) {
        return Some(node.clone());
    }
    if covered(node) {
        return None;
    }
    let mut children = match node.kind {
        Kind::AllOf => node
            .children
            .iter()
            .filter_map(|child| remaining(child, covered))
            .collect::<Vec<_>>(),
        Kind::AnyOf => {
            let branches = node
                .children
                .iter()
                .map(|child| remaining(child, covered))
                .collect::<Vec<_>>();
            branches.into_iter().collect::<Option<Vec<_>>>()?
        }
        _ => return Some(node.clone()),
    };
    match children.len() {
        0 => None,
        1 => children.pop(),
        _ => {
            let mut group = node.clone();
            group.children = children;
            Some(group)
        }
    }
}

#[cfg(test)]
mod tests;
