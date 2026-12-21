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
    AdeptBenefit,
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

impl EarlierChoice {
    pub fn role(&self) -> crate::ReceiptRole {
        if self.selector.is_some() {
            crate::ReceiptRole::Offer
        } else {
            crate::ReceiptRole::Conditional
        }
    }

    pub fn selection(&self) -> crate::OutcomeSelection {
        if self.selector.is_some() {
            crate::OutcomeSelection::Named
        } else {
            crate::OutcomeSelection::Automatic
        }
    }
}
