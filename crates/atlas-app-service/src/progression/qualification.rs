//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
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
use atlas_domain::RecordKey;
use atlas_record::{
    progression::{
        DeclaredGrantCondition,
        access::{
            JournalOffers,
            qualification::{
                AuthoredPrerequisiteRule as Authored, LOREMASTER, authored_prerequisite_rule,
                describes_grant_prerequisites,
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
    let mut journal_fields = Vec::new();
    let endpoints = routes
        .iter()
        .map(|route| {
            let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
            let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
            keys.extend([provider.clone(), target.clone()]);
            if matches!(route.mechanism, Mechanism::DeclaredGrant { .. })
                || describes_grant_prerequisites(&route.provider)
                || route.provider == LOREMASTER
            {
                source_keys.insert(provider.clone());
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
    let sources = retrieval
        .read_source_records(&source_keys.into_iter().collect::<Vec<_>>())?
        .into_iter()
        .map(|source| (source.key().clone(), source))
        .collect::<BTreeMap<_, _>>();
    let journals = journal_offers(retrieval, &journal_fields)?;
    for (route, (provider, target)) in routes.into_iter().zip(endpoints) {
        let additional_member = loremaster_listing(route).and_then(|(field, path)| {
            journals
                .iter()
                .find(|offers| offers.field == field)?
                .members
                .iter()
                .find(|offer| offer.evidence.path == path && offer.target == target)
                .map(|offer| offer.additional)
        });
        let source = sources.get(&provider);
        let authored = source.and_then(|source| {
            let supported = match route.mechanism {
                Mechanism::ArchetypeFeat { .. } => route.provider == LOREMASTER,
                Mechanism::FixedGrant { .. } | Mechanism::DeclaredGrant { .. } => true,
                _ => false,
            };
            supported
                .then(|| {
                    authored_prerequisite_rule(source, &target, additional_member == Some(true))
                })
                .flatten()
        });
        let timing_and_trigger = declared_trigger(route, source);
        let mut result = qualify(
            route,
            &trees[&provider],
            &trees[&target],
            authored.as_ref().map(|(rule, _)| rule),
            additional_member,
            timing_and_trigger,
        );
        if let Some((_, locator)) = authored {
            result.evidence.push(occurrence::evidence_view(
                EvidenceKind::RoutePrerequisiteRule,
                &locator,
                None,
            ));
        }
        route.qualification = Some(Box::new(result));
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
                condition: Condition::Unmodeled {},
                timing: Timing::Unresolved,
            }),
        );
    };
    let timing = match checked.reevaluate_on_update {
        Some(true) => Timing::Rechecked,
        Some(false) => Timing::OnGrant,
        None => Timing::Unresolved,
    };
    *condition = checked.condition.map(|condition| match condition {
        DeclaredGrantCondition::SkillRank { skill, rank } => Condition::SkillRank {
            skill,
            minimum: occurrence::rank(rank),
        },
        DeclaredGrantCondition::Other => Condition::Unmodeled {},
    });
    (
        Some(timing),
        condition
            .clone()
            .map(|condition| ProgressionGrantTriggerView { condition, timing }),
    )
}

fn qualify(
    route: &Occurrence,
    provider_tree: &[Requirement],
    target_tree: &[Requirement],
    authored: Option<&Authored>,
    additional_loremaster_member: Option<bool>,
    (timing, trigger): (Option<Timing>, Option<ProgressionGrantTriggerView>),
) -> ProgressionRouteQualificationView {
    let provider_checked_at_grant = matches!(route.mechanism, Mechanism::FixedGrant { .. })
        || (timing == Some(Timing::OnGrant)
            && route.evidence.iter().any(|evidence| {
                evidence.kind == EvidenceKind::Grant
                    && evidence.location.field.starts_with("/system/rules/")
            }));
    let policy = match authored {
        Some(Authored::Applies) => Policy::Applies,
        Some(Authored::Waived) => Policy::Waived,
        Some(Authored::WaiveMuse(_)) => Policy::Adjusted,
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
    let applies = matches!(policy, Policy::Applies | Policy::Adjusted);
    let additional_requirements = if applies {
        target_tree
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |leaf| {
                    if waiver.is_some_and(|muse| {
                        matches!(&leaf.fact, Some(Fact::Record { record_key }) if record_key == muse)
                            && leaf.link_suffix.as_deref().is_none_or(|suffix| suffix.trim().eq_ignore_ascii_case("muse"))
                    }) {
                        waived_requirements.push(leaf.clone());
                        return true;
                    }
                    // A plain prerequisite for the provider is supplied by the route itself.
                    is_record(leaf, &route.provider)
                        || (provider_checked_at_grant
                            && provider_tree.iter().any(|premise| proves(premise, leaf)))
                        || (matches!(authored, Some(Authored::Applies))
                            && timing.is_some_and(|timing| timing != Timing::Unresolved)
                            && stated_trigger(leaf, trigger.as_ref()))
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let complete = policy != Policy::Unresolved
        && timing != Some(Timing::Unresolved)
        && !additional_requirements.iter().any(unresolved)
        && trigger.as_ref().is_none_or(|trigger| {
            trigger.timing != Timing::Unresolved
                && !matches!(trigger.condition, Condition::Unmodeled {})
        });
    ProgressionRouteQualificationView {
        prerequisite_policy: policy,
        additional_requirements,
        complete,
        waived_requirements,
        trigger,
        evidence: Vec::new(),
    }
}

fn unresolved(node: &Requirement) -> bool {
    node.kind == Kind::Unresolved || node.children.iter().any(unresolved)
}

fn is_record(node: &Requirement, record: &str) -> bool {
    node.link_suffix.is_none()
        && matches!(&node.fact, Some(Fact::Record { record_key }) if record_key == record)
}

fn proves(premise: &Requirement, needed: &Requirement) -> bool {
    if premise.kind == Kind::AllOf {
        return premise.children.iter().any(|child| proves(child, needed));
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

fn stated_trigger(needed: &Requirement, trigger: Option<&ProgressionGrantTriggerView>) -> bool {
    matches!((&needed.fact, trigger.map(|trigger| &trigger.condition)),
        (Some(Fact::Proficiency { subject: ProgressionProficiencySubjectView::Skill { name }, minimum, .. }),
            Some(Condition::SkillRank { skill, minimum: threshold }))
        if name == skill && minimum == threshold)
}

/// None represents a clause already true. A satisfied alternative satisfies its whole group.
fn remaining(
    node: &Requirement,
    covered: &mut impl FnMut(&Requirement) -> bool,
) -> Option<Requirement> {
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
        _ => return (!covered(node)).then(|| node.clone()),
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
