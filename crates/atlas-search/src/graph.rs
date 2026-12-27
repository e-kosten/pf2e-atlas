use atlas_domain::OwnedContentLocator;
use atlas_domain::{RecordKey, SourceRecordSummary};
use atlas_index::SourceStoredRelationship;
pub struct GraphContextRequest {
    pub seed: RecordKey,
    pub owners: Option<Vec<OwnedContentLocator>>,
    pub outgoing_limit: usize,
    pub backlink_limit: usize,
}
impl GraphContextRequest {
    pub fn new(seed: RecordKey) -> Self {
        Self {
            seed,
            owners: None,
            outgoing_limit: 64,
            backlink_limit: 0,
        }
    }
    pub fn uses(seed: RecordKey) -> Self {
        Self {
            seed,
            owners: None,
            outgoing_limit: 0,
            backlink_limit: 64,
        }
    }
}
#[derive(Debug, Clone)]
pub struct GraphContextSection {
    pub records: Vec<SourceRecordSummary>,
    pub occurrences: Vec<SourceStoredRelationship>,
    pub truncated: bool,
}
#[derive(Debug, Clone)]
pub struct GraphContextResult {
    pub seed: SourceRecordSummary,
    pub outgoing: GraphContextSection,
    pub backlinks: GraphContextSection,
}
use crate::{AtlasRetrievalService, SearchError};
use atlas_index::{SourceRelationshipDirection, SourceRelationshipRequest};
use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
use std::collections::BTreeSet;
impl AtlasRetrievalService {
    pub fn class_feature_origin(
        &self,
        feature: &RecordKey,
    ) -> Result<Option<RecordKey>, SearchError> {
        Ok(self.index.class_feature_origin(feature)?)
    }

    pub fn class_chapter(
        &self,
        key: &RecordKey,
    ) -> Result<Option<atlas_record::progression::class_sources::Chapter>, SearchError> {
        Ok(self.index.class_chapter(key)?)
    }

    pub fn class_schedule(
        &self,
        key: &RecordKey,
    ) -> Result<Option<atlas_record::progression::class_sources::ClassSchedule>, SearchError> {
        Ok(self.index.class_schedule(key)?)
    }

    pub fn has_related_records(
        &self,
        relationship: &atlas_domain::QueryRelationship,
    ) -> Result<bool, SearchError> {
        Ok(self.index.has_related_records(relationship)?)
    }
    pub fn additional_outgoing(
        &self,
        selection: &atlas_domain::QueryRecordSelection,
        limit: usize,
    ) -> Result<Vec<atlas_index::SourceStoredRelationship>, SearchError> {
        Ok(self.index.additional_outgoing(selection, limit)?)
    }
    pub fn read_relationships(
        &self,
        request: &atlas_index::SourceRelationshipRequest,
    ) -> Result<atlas_index::SourceRelationshipBundle, SearchError> {
        Ok(self.index.read_relationships(request)?)
    }
    pub fn read_non_content_relationships(
        &self,
        request: &SourceRelationshipRequest,
    ) -> Result<atlas_index::SourceRelationshipBundle, SearchError> {
        Ok(self.index.read_non_content_relationships(request)?)
    }
    pub fn graph_context(
        &self,
        request: GraphContextRequest,
    ) -> Result<Option<GraphContextResult>, SearchError> {
        let Some(seed) = self.index.read_summary(&request.seed)? else {
            return Ok(None);
        };
        let section = |direction, limit: usize| -> Result<GraphContextSection, SearchError> {
            if limit > 1024 {
                return Err(SearchError::invalid_search_options(
                    "graph occurrence limit exceeds 1024",
                ));
            }
            if limit == 0 {
                return Ok(GraphContextSection {
                    records: vec![],
                    occurrences: vec![],
                    truncated: false,
                });
            }
            let bundle = self.index.read_relationships(&SourceRelationshipRequest {
                record: request.seed.clone(),
                owners: request.owners.clone(),
                fields: vec![],
                direction,
                limit,
            })?;
            let keys = bundle
                .occurrences
                .iter()
                .filter_map(|o| match direction {
                    SourceRelationshipDirection::Incoming => Some(o.locator.record.clone()),
                    SourceRelationshipDirection::Outgoing => match &o.resolution {
                        ContentReferenceResolution::Resolved(
                            ContentReferenceTarget::Record { key }
                            | ContentReferenceTarget::OwnedNode { key, .. },
                        ) => Some(key.clone()),
                        _ => None,
                    },
                })
                .filter(|k| k != &request.seed)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            // A preserved reference may target excluded tooling; product summaries stay hidden.
            let records = self
                .get_records(crate::GetRecordsRequest { record_keys: &keys })?
                .records;
            Ok(GraphContextSection {
                records,
                occurrences: bundle.occurrences,
                truncated: bundle.truncated,
            })
        };
        Ok(Some(GraphContextResult {
            seed,
            outgoing: section(
                SourceRelationshipDirection::Outgoing,
                request.outgoing_limit,
            )?,
            backlinks: section(
                SourceRelationshipDirection::Incoming,
                request.backlink_limit,
            )?,
        }))
    }
}

impl AtlasRetrievalService {
    pub fn relationship_occurrence_page(
        &self,
        relationship: &atlas_domain::QueryRelationship,
        result: &RecordKey,
        page: crate::SearchPage,
    ) -> Result<(Vec<SourceStoredRelationship>, crate::SearchPageInfo), SearchError> {
        let result = self.index.relationship_occurrence_page(
            atlas_index::RelationshipOccurrencePageRequest {
                relationship,
                result,
                offset: page.offset()? as usize,
                limit: page.size() as usize,
            },
        )?;
        let info = crate::SearchPageInfo::from_page(page, result.occurrences.len(), result.total)?;
        Ok((result.occurrences, info))
    }
    pub fn owned_search_labels(
        &self,
        locations: &[crate::SourceUnitLocation],
    ) -> Result<Vec<(RecordKey, Vec<OwnedContentLocator>, String)>, SearchError> {
        Ok(self.index.owned_search_labels(locations)?)
    }
}
