//! A record awarded by a progression step, including the arguments passed to it.
use crate::{Contributor, FeatSubstitution, GrantChoice, ProgressionGrantTriggerTiming, RecordKey};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptLane {
    Scheduled,
    Fixed,
    Declared,
    Outcome,
}

impl ReceiptLane {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Fixed => "fixed",
            Self::Declared => "declared",
            Self::Outcome => "outcome",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptRole {
    Automatic,
    Conditional,
    Offer,
    DisplayOnly,
}

impl ReceiptRole {
    /// A selector may merely implement an automatic benefit.
    pub fn contributed_selection(self) -> Option<crate::OutcomeSelection> {
        match self {
            Self::Offer => Some(crate::OutcomeSelection::Named),
            Self::Conditional => Some(crate::OutcomeSelection::Automatic),
            _ => None,
        }
    }

    pub fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Automatic => Some("grants"),
            Self::Conditional => Some("conditional_grants"),
            Self::Offer => Some("offers"),
            Self::DisplayOnly => None,
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub target: RecordKey,
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub occurrence: Option<String>,
    pub lane: ReceiptLane,
    pub role: ReceiptRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributor: Option<Contributor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub substitution: Option<FeatSubstitution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub declaration: Option<AwardDeclaration>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwardDeclaration {
    /// The effective duplicate policy of a checked GrantItem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub allow_duplicate: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<GrantChoice>,
    pub evaluation: ProgressionGrantTriggerTiming,
    /// Authored flags. Omission differs from an explicit false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub in_memory_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub reevaluate_on_update: Option<bool>,
}
