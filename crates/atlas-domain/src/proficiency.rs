//! Proficiency state includes zero. A positive grant destination cannot be zero.
use crate::{OutcomeDuration, OutcomeTrigger, ProficiencyRank};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(tag = "kind", content = "rank", rename_all = "snake_case")]
pub enum ProficiencyState {
    Untrained,
    Ranked(ProficiencyRank),
}

impl ProficiencyRank {
    /// Applies to a standard skill increase, independent of the level of a feat.
    pub const fn skill_increase_minimum(self) -> Option<u8> {
        match self {
            Self::Trained | Self::Expert => None,
            Self::Master => Some(7),
            Self::Legendary => Some(15),
        }
    }

    pub const fn value(self) -> u8 {
        use ProficiencyRank::*;
        match self {
            Trained => 1,
            Expert => 2,
            Master => 3,
            Legendary => 4,
        }
    }
    pub const fn preceding(self) -> ProficiencyState {
        use ProficiencyRank::*;
        use ProficiencyState::*;
        match self {
            Trained => Untrained,
            Expert => Ranked(Trained),
            Master => Ranked(Expert),
            Legendary => Ranked(Master),
        }
    }
}
impl ProficiencyState {
    pub fn from_value(n: u64) -> Option<Self> {
        use ProficiencyRank::*;
        Some(match n {
            0 => Self::Untrained,
            1 => Self::Ranked(Trained),
            2 => Self::Ranked(Expert),
            3 => Self::Ranked(Master),
            4 => Self::Ranked(Legendary),
            _ => return None,
        })
    }
    pub const fn earned(self) -> Option<ProficiencyRank> {
        match self {
            Self::Untrained => None,
            Self::Ranked(rank) => Some(rank),
        }
    }
    pub const fn value(self) -> u8 {
        match self {
            Self::Untrained => 0,
            Self::Ranked(rank) => rank.value(),
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProficiencyChange {
    GrantMinimum,
    /// Exactly one step, from the state preceding the destination rank.
    IncreaseOne,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Expiration {
    NextDailyPreparations,
    WithSource { source: String },
    Minutes { minutes: u16 },
    WhileActive,
    Unknown,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProhibitedUse {
    PermanentOption,
    SkillIncrease,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionPool {
    SkillFeat,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScopedPermission {
    /// Only the feat awarded together with this skill, for the same lifetime.
    DependentSelection {
        pool: SelectionPool,
        minimum_rank: ProficiencyRank,
        level_divisor: u8,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantLifetime {
    Permanent,
    Temporary {
        trigger: OutcomeTrigger,
        expires: Expiration,
        /// Only explicit source restrictions. Silence never proves eligibility.
        prohibited: Vec<ProhibitedUse>,
        #[cfg_attr(feature = "openapi", schema(required))]
        permission: Option<ScopedPermission>,
    },
    Unknown,
}

impl GrantLifetime {
    pub fn daily(prohibited: Vec<ProhibitedUse>) -> Self {
        Self::Temporary {
            trigger: OutcomeTrigger::DailyPreparations,
            expires: Expiration::NextDailyPreparations,
            prohibited,
            permission: None,
        }
    }
    pub fn event(expires: Expiration) -> Self {
        Self::Temporary {
            trigger: OutcomeTrigger::Event,
            expires,
            prohibited: vec![],
            permission: None,
        }
    }
    pub fn duration(&self) -> OutcomeDuration {
        match self {
            Self::Permanent => OutcomeDuration::Permanent,
            Self::Temporary { .. } => OutcomeDuration::Temporary,
            Self::Unknown => OutcomeDuration::Unknown,
        }
    }
    pub fn parent(&self) -> Option<&str> {
        match self {
            Self::Temporary {
                expires: Expiration::WithSource { source },
                ..
            } => Some(source),
            _ => None,
        }
    }
    pub fn supports_permanent_training(&self) -> bool {
        matches!(self, Self::Permanent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rank_zero_is_known_but_never_an_earned_rank() {
        assert_eq!(
            ProficiencyState::from_value(0),
            Some(ProficiencyState::Untrained)
        );
        assert_eq!(ProficiencyState::Untrained.earned(), None);
        for (n, rank) in [
            (1, ProficiencyRank::Trained),
            (2, ProficiencyRank::Expert),
            (3, ProficiencyRank::Master),
            (4, ProficiencyRank::Legendary),
        ] {
            assert_eq!(
                ProficiencyState::from_value(n).unwrap().earned(),
                Some(rank)
            );
            assert_eq!(rank.value(), n as u8);
            assert_eq!(rank.preceding().value(), n as u8 - 1);
        }
        assert_eq!(ProficiencyState::from_value(5), None);
    }
}
