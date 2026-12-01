use crate::RecordNavigationView;
use atlas_domain::CompanionCapability;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionInlineLinkView {
    pub field: String,
    pub text: String,
    /// Display casing when it differs from the written text used to locate the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub label: Option<String>,
    pub navigation: RecordNavigationView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordProgressionHintView {
    pub inline_links: Vec<ProgressionInlineLinkView>,
    pub has_prerequisite_dependents: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_access: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionDirection {
    #[default]
    Overview,
    Branch,
    RequiredBy,
    Pool,
    AvailableThrough,
    AccessRoutes,
    AccessPool,
    OverviewDependents,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionRequest {
    pub selection: RecordNavigationView,
    pub artifact_generation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub direction: Option<ProgressionDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub offset: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub trait_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub access_pool: Option<ProgressionAccessPoolKind>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionAccessPoolKind {
    ClassFeats,
    ClassFeatures,
    ClassChoices,
    ClassArchetypeEntries,
    ClassArchetypeDedication,
    FixedGrants,
    ArchetypeFeats,
    MulticlassFeats,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionAccessPoolView {
    pub kind: ProgressionAccessPoolKind,
    pub label: String,
    pub notes: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessEntryView {
    pub id: String,
    pub navigation: RecordNavigationView,
    pub title: String,
    /// The route's level, if this is an exact offering or grant.
    pub level: Option<u8>,
    pub slot: String,
    pub feat_level: Option<u8>,
    pub selector_level: Option<u8>,
    pub notes: Vec<String>,
    pub context: Vec<ProgressionAccessContextView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offerings: Vec<ProgressionAccessOfferingView>,
    pub requirements: Vec<ProgressionRequirementView>,
    pub witnesses: Vec<ProgressionWitnessView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessOfferingView {
    pub level: u8,
    pub slot: String,
    pub notes: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessContextView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub role: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessPageView {
    pub entries: Vec<ProgressionAccessEntryView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRequirementKind {
    AllOf,
    AnyOf,
    Record,
    Proficiency,
    AttributeMinimum,
    Casting,
    Companion,
    Condition,
    Unresolved,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRequirementView {
    pub kind: ProgressionRequirementKind,
    pub depth: usize,
    pub label: String,
    /// Authored text following the linked label, rendered outside the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub link_suffix: Option<String>,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub navigation: Option<RecordNavigationView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub companion: Option<CompanionCapability>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisites: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionWitnessView {
    pub path: String,
    pub alternative: bool,
    /// The linked record alone omits a qualification on this requirement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retain_requirement: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionEntryView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisite_dependents: bool,
    pub requirements: Vec<ProgressionRequirementView>,
    pub witnesses: Vec<ProgressionWitnessView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPageView {
    pub entries: Vec<ProgressionEntryView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPoolView {
    pub trait_key: String,
    pub label: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionAcquisitionView {
    pub capability: CompanionCapability,
    pub label: String,
    pub providers: Vec<CompanionProviderView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionProviderView {
    pub record: CompanionOptionView,
    pub special: bool,
    pub routes: Vec<CompanionRouteView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionRouteView {
    pub special: bool,
    pub steps: Vec<CompanionOptionView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionOptionContextView {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub navigation: Option<RecordNavigationView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionOptionView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contexts: Vec<CompanionOptionContextView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionView {
    pub selection: RecordNavigationView,
    pub artifact_generation: String,
    pub prerequisites: Vec<ProgressionRequirementView>,
    pub required_by: ProgressionPageView,
    pub ancestry_feat_pools: Vec<ProgressionPoolView>,
    pub access_routes: ProgressionAccessPageView,
    pub access_pools: Vec<ProgressionAccessPoolView>,
    pub access_pool: ProgressionAccessPageView,
    pub pool: ProgressionPageView,
    pub available_through: ProgressionPageView,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_acquisition: Vec<CompanionAcquisitionView>,
}
