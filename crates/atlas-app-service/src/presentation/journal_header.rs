use crate::projection::content_reference_destination;
use atlas_app_model::{
    JournalHeaderLinkView, JournalLinkKind, PreparedContentFieldView, PreparedFieldBodyView,
};
use atlas_domain::OwnedContentIdentity;
use atlas_record::progression::access::{ARCHETYPES_JOURNAL, description};
use atlas_record::source_content::{
    ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
    terminal_reading_reference,
};
use atlas_record::source_record::{ItemSourceView, SourceNodeView, SourceReferenceIndex};
use atlas_search::SourceStoredRelationship;

const ANCESTRIES_JOURNAL: &str = "journals:45SK8rdbbxvEHfMn";

fn link_kind(node: SourceNodeView<'_>) -> Option<JournalLinkKind> {
    let SourceNodeView::Item(item) = node else {
        return None;
    };
    let has = |key: &str| {
        item.traits()
            .value()
            .is_some_and(|traits| traits.iter().any(|t| t == key))
    };
    match item {
        ItemSourceView::AncestrySource(_) => Some(JournalLinkKind::Ancestry),
        ItemSourceView::EquipmentSource(_) if has("artifact") => Some(JournalLinkKind::Archetype),
        ItemSourceView::FeatSource(_) => match (has("dedication"), has("destiny") && has("mythic"))
        {
            (true, false) => Some(JournalLinkKind::Archetype),
            (false, true) => Some(JournalLinkKind::MythicDestiny),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn project(
    node: SourceNodeView<'_>,
    fields: &[PreparedContentFieldView],
    occurrences: &[SourceStoredRelationship],
    source_fingerprint: &str,
) -> Option<JournalHeaderLinkView> {
    let kind = link_kind(node)?;
    let journal = match kind {
        JournalLinkKind::Ancestry => ANCESTRIES_JOURNAL,
        JournalLinkKind::Archetype | JournalLinkKind::MythicDestiny => ARCHETYPES_JOURNAL,
    };
    let field = fields
        .iter()
        .find(|field| field.locator.field == description() && field.locator.owners.is_empty())?;
    let PreparedFieldBodyView::Html { html, .. } = &field.body else {
        return None;
    };
    let terminal = terminal_reading_reference(html)?;
    let mut attributed = occurrences.iter().filter(|occurrence| {
        occurrence.origin == "content"
            && occurrence.locator.record == field.locator.record
            && occurrence.locator.owners == field.locator.owners
            && occurrence.locator.field == field.locator.field
    });
    let mut candidates = attributed
        .clone()
        .filter(|occurrence| occurrence.ordinal == terminal.ordinal);
    let candidate = candidates.next()?;
    if candidates.next().is_some()
        || !is_journal_page(candidate, journal)
        || terminal.preceding_ordinal.is_some_and(|ordinal| {
            attributed
                .any(|previous| previous.ordinal == ordinal && is_journal_option(previous, journal))
        })
    {
        return None;
    }
    if kind == JournalLinkKind::Ancestry {
        // Only replace a redundant name with the generic ancestry rules label.
        let name = node.name().value()?;
        if &terminal.label != name
            || candidate.details.label.as_ref()?.target_name.as_ref()? != name
        {
            return None;
        }
    } else if terminal.emphasized {
        return None;
    }
    let navigation =
        content_reference_destination(candidate.resolution.clone(), source_fingerprint)
            .record_target()?
            .clone();
    Some(JournalHeaderLinkView {
        kind,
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

fn is_journal_option(occurrence: &SourceStoredRelationship, expected: &str) -> bool {
    if is_journal_page(occurrence, expected) {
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
            .is_some_and(|key| key.to_string() == expected)
}

fn is_journal_page(occurrence: &SourceStoredRelationship, expected: &str) -> bool {
    if whole_uuid(occurrence).is_none() {
        return false;
    }
    let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode { key, owners }) =
        &occurrence.resolution
    else {
        return false;
    };
    key.to_string() == expected
        && matches!(owners.as_slice(), [page] if page.collection == "/pages"
            && matches!(page.identity, OwnedContentIdentity::Stable(_)))
}

#[cfg(test)]
mod tests;
