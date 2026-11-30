//! Exact attributed labels for bare references in the current Hazard page.
use atlas_record::source_content::{
    ContentReferenceKind, ContentReferenceResolution, ContentReferenceResolver,
    ResolvedContentReference, SourceContentLocator,
};
use atlas_search::SourceStoredRelationship;

pub(super) struct TableReferenceLabels<'a>(pub(super) &'a [SourceStoredRelationship]);

impl ContentReferenceResolver for TableReferenceLabels<'_> {
    fn resolve_reference(
        &self,
        source: &SourceContentLocator,
        kind: &ContentReferenceKind,
        authored_target: &str,
    ) -> Option<ResolvedContentReference> {
        self.0.iter().find_map(|occurrence| {
            if occurrence.locator != *source
                || occurrence.details.reference_kind.as_ref() != Some(kind)
                || occurrence.authored_target.as_deref() != Some(authored_target)
            {
                return None;
            }
            let ContentReferenceResolution::Resolved(target) = &occurrence.resolution else {
                return None;
            };
            let label = occurrence.details.label.as_ref()?;
            Some(ResolvedContentReference {
                target: target.clone(),
                display_name: Some(label.target_name.clone()?),
                item_family: label.item_family.clone(),
            })
        })
    }
}
