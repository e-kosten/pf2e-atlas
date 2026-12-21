//! A root reference and its resolution in the publication universe.
//! A verified target body alone cannot establish a reference to that target.
#[cfg(test)]
use super::SourceBackedRecord;
use crate::source_content::{
    ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
};
use crate::source_record::{
    SourceContentOutcome, SourceContentStatus, SourceRelationshipKind, SourceRelationshipOccurrence,
};
use atlas_domain::RecordKey;

/// Only root declared grants and written UUIDs from the description participate.
pub struct ProficiencyLink {
    pub field: String,
    pub occurrence: Option<String>,
    pub authored: String,
    pub target: Option<RecordKey>,
}

impl ProficiencyLink {
    pub fn prepared(
        content: &[SourceContentOutcome],
        relationships: &[SourceRelationshipOccurrence],
    ) -> Vec<Self> {
        let target = |resolution: &ContentReferenceResolution| match resolution {
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) => {
                Some(key.clone())
            }
            _ => None,
        };
        let mut links = Vec::new();
        for edge in relationships {
            if edge.kind == SourceRelationshipKind::DeclaredGrant
                && edge.locator.owners.is_empty()
                && let Some(authored) = &edge.authored_target
            {
                links.push(Self {
                    field: edge.locator.field.clone(),
                    occurrence: None,
                    authored: authored.clone(),
                    target: target(&edge.resolution),
                });
            }
        }
        for outcome in content {
            if let SourceContentStatus::Prepared(body) = &outcome.status
                && body.locator.owners.is_empty()
                && body.locator.field == crate::progression::access::description()
            {
                for link in &body.references {
                    if link.kind == ContentReferenceKind::Uuid {
                        links.push(Self {
                            field: body.locator.field.clone(),
                            occurrence: Some(link.path.clone()),
                            authored: link.authored_target.clone(),
                            target: target(&link.resolution),
                        });
                    }
                }
            }
        }
        links
    }

    /// Repeated mentions may corroborate the same written reference. A
    /// different address or another field cannot repair a failed resolution.
    pub(super) fn confirms(
        links: &[Self],
        field: &str,
        authored: &str,
        expected: &RecordKey,
    ) -> bool {
        let written = field == crate::progression::access::description();
        let mut matching = links.iter().filter(|link| {
            link.occurrence.is_some() == written && link.field == field && link.authored == authored
        });
        matching
            .next()
            .is_some_and(|link| link.target.as_ref() == Some(expected))
            && matching.all(|link| link.target.as_ref() == Some(expected))
    }
}

#[cfg(test)]
use super::{ProficiencySupport, SubstitutionDecision};
#[cfg(test)]
pub(in crate::progression) fn resolve(
    support: &ProficiencySupport,
    source: &SourceBackedRecord,
    index: &crate::source_record::SourceReferenceIndex,
) -> (super::ProficiencyEvidence, SubstitutionDecision) {
    use crate::source_content::{ContentAudience, ContentVisibilityRule};
    let content = crate::source_record::prepare_record_content(
        source,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        None,
        Some(index),
    );
    let relationships = crate::source_record::resolve_source_relationships(source, Some(index));
    support.interpret_with_links(
        &crate::progression::RuleInputs::read(source),
        &ProficiencyLink::prepared(&content, &relationships),
        &super::CreationInput::read(source),
    )
}
