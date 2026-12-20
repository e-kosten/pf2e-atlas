//! One possible binding for a provider whose grant depends on a prior feature.
use crate::RecordKey;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeferredGrantScope {
    ResearchField,
    Doctrine,
    GunslingerWay,
    ThaumaturgeDedication,
    ThaumaturgeImplement,
    AdeptBenefit,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeferredGrant {
    pub provider: RecordKey,
    /// GrantItem UUID on the provider.
    pub field: String,
    pub target: RecordKey,
    pub timing: crate::OutcomeTiming,
    #[serde(flatten)]
    pub input: EarlierChoice,
}

/// Exact earlier prompt consumed by a receipt. Provider, target, trigger and
/// occurrence belong to the enclosing grant.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierChoice {
    pub producer: RecordKey,
    pub producer_field: String,
    pub scope: DeferredGrantScope,
    /// Authored actor property or exact feature token consumed by this provider.
    pub option: String,
    /// Local ChoiceSet supplying this grant from a pool of earlier contributions.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub selector: Option<usize>,
    /// An option cannot be selected if this feature is already present.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub excludes: Option<String>,
}
