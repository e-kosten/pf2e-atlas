//! One possible binding for a provider whose grant depends on a prior feature.
use crate::RecordKey;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeferredGrantScope {
    ResearchField,
    Doctrine,
    GunslingerWay,
    ThaumaturgeDedication,
    ThaumaturgeImplement,
    RemainingImplement,
    ThirdImplement,
    AdeptBenefit,
    /// A standard cantrip offered by the mind chosen at dedication.
    PsychicFirstCantrip,
    /// A second cantrip supplied by the same dedication mind.
    PsychicDedication,
    /// A conscious mind other than the character's own.
    DifferentMind,
}

/// Verified immediate input to one receipt. Provider, target, trigger and
/// occurrence belong to the enclosing grant.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contributor {
    pub producer: RecordKey,
    pub producer_field: String,
    pub scope: DeferredGrantScope,
    /// Authored actor property or exact feature token consumed by this provider.
    pub option: String,
    /// Local ChoiceSet supplying this grant from a pool of earlier contributions.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub selector: Option<usize>,
    /// The mind-hosted prompt is independent of the provider's local selector.
    /// It supplies the first pick at dedication and restricts a later pick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub prior: Option<PriorPrompt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub member: Option<ContributionMember>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorPrompt {
    pub owner: RecordKey,
    pub field: String,
    pub flag: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContributionMember {
    Standard,
    Surface,
}
