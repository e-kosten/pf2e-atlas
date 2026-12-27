//! Selection limits and prerequisite rules of verified access routes.
use serde::{Deserialize, Serialize};

/// A possible choice. Actor-dependent restrictions remain on the route.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessSelection {
    GeneralFeat {
        level: u8,
        distinct_on_repeat: bool,
    },
    OwnClassFeat {
        level: u8,
    },
    ApplicableAncestryFeat {
        level: u8,
    },
    AdoptedAncestryFeat {
        requires_gm_ruling: bool,
    },
    ElfHeritage {
        requires_existing_features: bool,
    },
    MulticlassDedication {
        level: u8,
        /// Only the lock on taking another dedication is waived.
        waive_prior_archetype_lock: bool,
        /// Applies only to attribute prerequisites of this selected dedication.
        waive_attributes_if_aiuvarin: bool,
    },
    DailyFighterFeat {
        pick: u8,
        maximum_level: u8,
        may_use_first_pick: bool,
        expires_at_next_daily_preparations: bool,
    },
}

impl AccessSelection {
    /// Bounds the selected feat, independently of the level at which the provider offers it.
    pub fn maximum_level(self) -> Option<u8> {
        match self {
            Self::GeneralFeat { level, .. }
            | Self::OwnClassFeat { level }
            | Self::ApplicableAncestryFeat { level }
            | Self::MulticlassDedication { level, .. } => Some(level),
            Self::DailyFighterFeat { maximum_level, .. } => Some(maximum_level),
            Self::AdoptedAncestryFeat { .. } | Self::ElfHeritage { .. } => None,
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PrerequisiteLevel {
    HalfCharacterLevel { authored_text: String },
}
