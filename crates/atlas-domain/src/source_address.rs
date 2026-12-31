//! Snapshot-local passage navigation shared by lexical and semantic consumers.
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceByteRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("source passage range is inverted, out of bounds, or not on UTF-8 boundaries")]
pub struct InvalidSourceByteRange;

impl SourceByteRange {
    /// Ranges are verified against their source rather than trusted after decode.
    pub fn extract(self, text: &str) -> Result<&str, InvalidSourceByteRange> {
        text.get(self.start..self.end).ok_or(InvalidSourceByteRange)
    }
}

/// Root, owner chain and field belong to the outer hit/field locator. Hashes bind
/// sections to one source/preparation context; these are not cross-build IDs.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourcePassageAddress {
    Identity {},
    HtmlSection {
        prepared_html_sha256: String,
        canonical_text_sha256: String,
        selection_version: String,
        section_ordinal: usize,
        #[cfg_attr(feature = "openapi", schema(required))]
        label: Option<String>,
        chunk_bytes: SourceByteRange,
    },
    PlainSection {
        source_text_sha256: String,
        selection_version: String,
        section_ordinal: usize,
        #[cfg_attr(feature = "openapi", schema(required))]
        label: Option<String>,
        chunk_bytes: SourceByteRange,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OwnedContentLocator {
    pub collection: String,
    pub identity: OwnedContentIdentity,
}

impl OwnedContentLocator {
    pub fn requires_fingerprint(owners: &[Self]) -> bool {
        owners
            .iter()
            .any(|o| matches!(o.identity, OwnedContentIdentity::SnapshotLocal { .. }))
    }

    pub fn within_address_bounds(owners: &[Self]) -> bool {
        owners.len() <= 32
            && owners.iter().all(|o| {
                o.collection.len() <= 512
                    && !matches!(&o.identity, OwnedContentIdentity::Stable(id) if id.len() > 512)
            })
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OwnedContentIdentity {
    /// A source ID whose validity and uniqueness were checked by the caller.
    #[serde(rename = "Stable")]
    Stable(String),
    /// Missing/duplicate/invalid IDs retain content without claiming stable identity.
    #[serde(rename = "SnapshotLocal")]
    SnapshotLocal { index: usize },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_ranges_require_source_bounds_and_utf8_boundaries() {
        assert_eq!(SourceByteRange { start: 0, end: 0 }.extract(""), Ok(""));
        let text = "a🐉é";
        for (start, end, expected) in [(1, 5, "🐉"), (5, 7, "é"), (7, 7, "")] {
            assert_eq!(SourceByteRange { start, end }.extract(text), Ok(expected));
        }
        for range in [
            SourceByteRange { start: 2, end: 5 },
            SourceByteRange { start: 0, end: 2 },
            SourceByteRange { start: 5, end: 4 },
            SourceByteRange { start: 5, end: 1 },
            SourceByteRange { start: 0, end: 8 },
        ] {
            assert_eq!(range.extract(text), Err(InvalidSourceByteRange));
        }
    }

    #[test]
    fn identity_has_no_fabricated_range_and_rejects_extra_fields() {
        assert_eq!(
            serde_json::to_string(&SourcePassageAddress::Identity {}).unwrap(),
            "{\"kind\":\"identity\"}"
        );
        assert!(
            serde_json::from_str::<SourcePassageAddress>(
                r#"{"kind":"identity","chunk_bytes":{"start":0,"end":1}}"#
            )
            .is_err()
        );
    }
}
