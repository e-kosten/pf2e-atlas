//! Navigation to declared recipient grants; never applies an effect to an actor.
use crate::AppServiceResult;
use atlas_app_model::{
    PreparedFieldBodyView, RecordBodyView, RecordDetailView, RecordGrantLinkView, RecordGrantsView,
    RecordNavigationView,
};
use atlas_domain::RecordKey;
use atlas_record::source_record::{SourceBackedRecord, SourceNodeView};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest, SourceUnitLocation};

fn same_document(left: &RecordNavigationView, right: &RecordNavigationView) -> bool {
    left.record_key == right.record_key && left.owners == right.owners
}

pub(crate) fn attach(
    source: &SourceBackedRecord,
    detail: &mut RecordDetailView,
    retrieval: &AtlasRetrievalService,
    truncated: bool,
) -> AppServiceResult<()> {
    // Actor-owned abilities describe the actor's composition, not an external recipient.
    if !matches!(source.node_at(&[]), Some(SourceNodeView::Item(_)))
        || !matches!(
            source.node_at(&detail.selected.owners),
            Some(SourceNodeView::Item(_))
        )
    {
        return Ok(());
    }
    let mut shown: Vec<_> = detail
        .relationships
        .iter()
        .filter(|reference| reference.origin == "content")
        .filter_map(|reference| reference.destination.record_target())
        .collect();
    for field in &detail.presentation.content {
        if let PreparedFieldBodyView::Html { inclusions, .. } = &field.body {
            shown.extend(inclusions.iter().flat_map(|inclusion| {
                inclusion
                    .references
                    .iter()
                    .filter_map(|reference| reference.destination.record_target())
            }));
        }
    }
    shown.extend(
        detail
            .presentation
            .owned
            .iter()
            .map(|entry| &entry.navigation),
    );
    match &detail.presentation.body {
        RecordBodyView::Ancestry(body) => {
            shown.extend(
                body.grants
                    .value
                    .iter()
                    .flatten()
                    .filter_map(|grant| grant.navigation.as_ref()),
            );
        }
        RecordBodyView::Class(body) => {
            shown.extend(
                body.advancement
                    .features()
                    .filter_map(|feature| feature.grant.navigation.as_ref()),
            );
        }
        RecordBodyView::Deity(body) => {
            shown.extend(
                body.spells
                    .value
                    .iter()
                    .flatten()
                    .filter_map(|grant| grant.navigation.as_ref()),
            );
        }
        _ => {}
    }

    let mut destinations = Vec::new();
    let mut unavailable = std::collections::BTreeSet::new();
    for reference in detail
        .relationships
        .iter()
        .filter(|reference| reference.kind == "DeclaredGrant")
    {
        let Some(target) = reference.destination.record_target() else {
            // Keep missing references visible without making up a destination or display name.
            unavailable.insert(reference.authored_target.clone());
            continue;
        };
        if !same_document(target, &detail.selected)
            && !shown.iter().any(|entry| same_document(entry, target))
            && !destinations
                .iter()
                .any(|entry| same_document(entry, target))
        {
            destinations.push(target.clone());
        }
    }
    if destinations.is_empty() && unavailable.is_empty() && !truncated {
        return Ok(());
    }
    let destinations = destinations
        .into_iter()
        .map(|navigation| {
            RecordKey::parse(&navigation.record_key)
                .map(|key| (navigation, key))
                .map_err(|_| {
                    crate::AppServiceError::new(
                        atlas_app_model::AppErrorCode::ArtifactIncompatible,
                        "A linked record has an invalid address.",
                    )
                })
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let keys = destinations
        .iter()
        .map(|(_, key)| key.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let locations = destinations
        .iter()
        .filter(|(nav, _)| !nav.owners.is_empty())
        .map(|(nav, key)| SourceUnitLocation {
            unit_id: 0,
            record: key.clone(),
            owners: nav.owners.clone(),
            field: None,
            address: None,
        })
        .collect::<Vec<_>>();
    let mut labels = Vec::new();
    for batch in locations.chunks(256) {
        labels.extend(retrieval.owned_search_labels(batch)?);
    }
    let mut unavailable_count = unavailable.len();
    let entries = destinations
        .into_iter()
        .filter_map(|(navigation, _)| {
            let record = if navigation.owners.is_empty() {
                let Some(summary) = summaries
                    .iter()
                    .find(|record| record.key.to_string() == navigation.record_key)
                else {
                    unavailable_count += 1;
                    return None;
                };
                Some(crate::projection::localized_summary_view(
                    summary, retrieval,
                ))
            } else {
                None
            };
            let title = record
                .as_ref()
                .map(|record| record.title.clone())
                .or_else(|| {
                    labels
                        .iter()
                        .find(|(key, owners, _)| {
                            key.to_string() == navigation.record_key && owners == &navigation.owners
                        })
                        .map(|(_, _, title)| title.clone())
                })
                .unwrap_or_else(|| "Unnamed entry".into());
            Some(RecordGrantLinkView {
                title,
                record,
                navigation,
            })
        })
        .collect();
    detail.presentation.grants = Some(RecordGrantsView {
        entries,
        unavailable_count,
        truncated,
    });
    Ok(())
}
