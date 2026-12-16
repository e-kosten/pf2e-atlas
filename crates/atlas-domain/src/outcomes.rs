//! Checked proficiency opportunities and the conditions on each source occurrence.
use crate::{GrantComparison, GrantExpression, ProficiencyRank, ProficiencySubject};
use serde::{Deserialize, Serialize};
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeSelection {
    Fixed,
    Automatic,
    Named,
    Open,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeDuration {
    Permanent,
    Temporary,
    Unknown,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum OutcomeCondition {
    RelatedToProphecy,
    PriorRank {
        subject: ProficiencySubject,
        comparison: GrantComparison,
        rank: Option<ProficiencyRank>,
    },
    PriorSelection {
        providers: Vec<String>,
        flag: String,
        value: String,
    },
    ClassFeatureRank {
        subject: ProficiencySubject,
        rank: ProficiencyRank,
    },
    /// None on the input side is rank zero (untrained). A floor always has a positive rank.
    Rank {
        skill: String,
        comparison: GrantComparison,
        rank: Option<ProficiencyRank>,
    },
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    All(Vec<Self>),
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    Any(Vec<Self>),
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    Not(Box<Self>),
    Grant(GrantExpression),
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyOutcome {
    pub field: String,
    pub subject: ProficiencySubject,
    pub rank: ProficiencyRank,
    /// For a restricted skill increase, this is the preceding rank on
    /// the same selected skill. Other outcomes set a minimum directly.
    pub increase_from: Option<ProficiencyRank>,
    /// Threshold of this stage. The provider's own level is independent.
    pub level: Option<u8>,
    pub selection: OutcomeSelection,
    pub duration: OutcomeDuration,
    /// Rule ordinal and option ordinal within this provider. Configured skills use
    /// STANDARD_SKILLS order, independent of the character's current eligibility.
    pub producer: Option<usize>,
    pub option: Option<usize>,
    pub availability: Option<OutcomeCondition>,
    pub eligibility: Option<OutcomeCondition>,
    pub activation: Option<OutcomeCondition>,
    pub expires_with: Option<String>,
    /// The choice is made during preparations and only functions while
    /// carrying the tome. Neither pick qualifies for permanent options.
    pub daily_tome_pick: Option<u8>,
    pub written: Option<String>,
}

impl ProficiencyOutcome {
    pub fn fixed(field: String, subject: ProficiencySubject, rank: ProficiencyRank) -> Self {
        Self {
            field,
            subject,
            rank,
            increase_from: None,
            level: None,
            selection: OutcomeSelection::Fixed,
            duration: OutcomeDuration::Permanent,
            producer: None,
            option: None,
            availability: None,
            eligibility: None,
            activation: None,
            expires_with: None,
            daily_tome_pick: None,
            written: None,
        }
    }
}

/// Trigger and first supported level are independent of choice and duration.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeTrigger {
    Acquisition,
    Level,
    DailyPreparations,
    Event,
    Unknown,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutcomeTiming {
    pub trigger: OutcomeTrigger,
    pub earliest_level: Option<u8>,
}

impl OutcomeCondition {
    // A selected alternative already establishes an OR containing that exact
    // choice. Other guards and conjunctions still need their own explanation.
    pub fn implied_by(&self, outcome: &ProficiencyOutcome) -> bool {
        match self {
            Self::Grant(GrantExpression::Choice {
                producer, option, ..
            }) => Some(*producer) == outcome.producer && Some(*option) == outcome.option,
            Self::Any(parts) => parts.iter().any(|part| part.implied_by(outcome)),
            _ => false,
        }
    }
}
