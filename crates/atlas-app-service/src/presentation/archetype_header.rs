use crate::projection::content_reference_destination;
use atlas_app_model::{ArchetypeHeaderLinkView, PreparedContentFieldView, PreparedFieldBodyView};
use atlas_domain::OwnedContentIdentity;
use atlas_record::progression::access::{ARCHETYPES_JOURNAL, description};
use atlas_record::source_content::{
    ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
    terminal_reading_reference,
};
use atlas_record::source_record::{ItemSourceView, SourceNodeView, SourceReferenceIndex};
use atlas_search::SourceStoredRelationship;

pub(crate) fn project(
    node: SourceNodeView<'_>,
    fields: &[PreparedContentFieldView],
    occurrences: &[SourceStoredRelationship],
    source_fingerprint: &str,
) -> Option<ArchetypeHeaderLinkView> {
    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) = node else {
        return None;
    };
    if !item
        .traits()
        .value()?
        .iter()
        .any(|trait_key| trait_key == "dedication")
    {
        return None;
    }
    let field = fields
        .iter()
        .find(|field| field.locator.field == description() && field.locator.owners.is_empty())?;
    let PreparedFieldBodyView::Html { html, .. } = &field.body else {
        return None;
    };
    let terminal = terminal_reading_reference(html)?;
    let mut attributed = occurrences.iter().filter(|occurrence| {
        occurrence.locator.record == field.locator.record
            && occurrence.locator.owners == field.locator.owners
            && occurrence.locator.field == field.locator.field
    });
    let mut candidates = attributed
        .clone()
        .filter(|occurrence| occurrence.ordinal == terminal.ordinal);
    let candidate = candidates.next()?;
    if candidates.next().is_some()
        || !is_archetypes_page(candidate)
        || terminal.preceding_ordinal.is_some_and(|ordinal| {
            attributed.any(|previous| previous.ordinal == ordinal && is_archetype_option(previous))
        })
    {
        return None;
    }
    let navigation =
        content_reference_destination(candidate.resolution.clone(), source_fingerprint)
            .record_target()?
            .clone();
    Some(ArchetypeHeaderLinkView {
        label: terminal.label,
        navigation,
        source: field.locator.clone(),
        ordinal: terminal.ordinal,
    })
}

fn whole_uuid(occurrence: &SourceStoredRelationship) -> Option<&str> {
    if !matches!(
        occurrence.details.reference_kind,
        Some(ContentReferenceKind::Uuid)
    ) {
        return None;
    }
    occurrence
        .authored_target
        .as_deref()
        .filter(|target| !target.contains('#'))
}

fn is_archetype_option(occurrence: &SourceStoredRelationship) -> bool {
    if is_archetypes_page(occurrence) {
        return true;
    }
    if !matches!(
        occurrence.resolution,
        ContentReferenceResolution::Unresolved | ContentReferenceResolution::Blocked
    ) {
        return false;
    }
    // A missing page can still have a visible label in the authored option group.
    let Some((journal, page)) =
        whole_uuid(occurrence).and_then(|target| target.split_once(".JournalEntryPage."))
    else {
        return false;
    };
    page.len() == 16
        && page.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && SourceReferenceIndex::explicit_root_key(journal)
            .is_some_and(|key| key.to_string() == ARCHETYPES_JOURNAL)
}

fn is_archetypes_page(occurrence: &SourceStoredRelationship) -> bool {
    if whole_uuid(occurrence).is_none() {
        return false;
    }
    let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode { key, owners }) =
        &occurrence.resolution
    else {
        return false;
    };
    key.to_string() == ARCHETYPES_JOURNAL
        && matches!(owners.as_slice(), [page] if page.collection == "/pages"
            && matches!(page.identity, OwnedContentIdentity::Stable(_)))
}

#[cfg(test)]
mod tests;
