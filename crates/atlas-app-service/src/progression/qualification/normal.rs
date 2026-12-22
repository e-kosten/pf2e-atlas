//! Project sourced facts on the addressed requirement, including context
//! about possession without implying it was proved.
use super::*;
use atlas_app_model::{
    ProgressionAccessRole, ProgressionEntryEvidenceKind as Kind,
    ProgressionEntryEvidenceView as View, ProgressionRouteLevelView as Level,
};
use proof::normal::{Established, Evidence};

pub(super) fn native_level(route: &Occurrence) -> Option<u8> {
    match (&route.kind, &route.mechanism, route.route_level) {
        (ProgressionAccessRole::Offer, Mechanism::ClassFeat {}, Some(Level::Printed {})) => {
            route.printed_level.filter(|&level| level > 0)
        }
        _ => None,
    }
}

pub(super) fn evidence(
    item: &Evidence<'_>,
    projection: &super::super::RequirementProjection<'_>,
) -> View {
    let source = &item.support.source;
    let level = item.support.level;
    let label = || super::super::requirement_label(item.condition, &projection.titles).label;
    let (kind, key, label) = match &item.support.fact {
        Established::Feature { key, name } => (
            Kind::ScheduledFeature,
            key,
            format!("{name} at level {level}"),
        ),
        Established::Training(_) => (
            Kind::StartingSkill,
            &source.record,
            format!("{} at level {level}", label()),
        ),
        Established::Companion { key, name, .. } => (
            Kind::PriorCompanionGrant,
            key,
            format!("{name} can grant {} at level {level}", label()),
        ),
    };
    View {
        path: item.path.clone(),
        kind,
        level,
        label,
        source: crate::projection::content_location(source.clone()),
        support: super::super::navigation(key, projection.retrieval),
    }
}

#[cfg(test)]
mod tests;
