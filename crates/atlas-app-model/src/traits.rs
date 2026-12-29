//! Addressable vocabulary reading, distinct from Foundry record identity.
use crate::{RecordNavigationView, RecordSummaryView, SearchPageRequest, SearchPageView};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraitRecordsRequest {
    pub trait_key: String,
    pub page: SearchPageRequest,
    pub expected_artifact_generation: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraitRecordView {
    #[cfg_attr(feature = "openapi", schema(required))]
    pub source_label: Option<String>,
    pub record: RecordSummaryView,
    pub navigation: RecordNavigationView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraitRecordsPage {
    pub artifact_generation: String,
    pub trait_key: String,
    pub rows: Vec<TraitRecordView>,
    pub page: SearchPageView,
}
