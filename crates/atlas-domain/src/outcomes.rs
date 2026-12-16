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
    /// None on the input side is untrained. An absent condition makes no rank assertion.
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
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ProficiencyDecision {
    /// The selected option determines the proficiency, rather than naming it.
    OptionLabel {
        token: String,
        tradition: Option<String>,
    },
    GameMaster,
    Pick {
        position: u8,
        count: u8,
    },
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
    pub decision: Option<ProficiencyDecision>,
    /// An additional retention condition on a temporary benefit.
    pub requires_carried: Option<String>,
    pub written: Option<String>,
}

impl ProficiencyOutcome {
    pub fn pick(&self) -> Option<u8> {
        match self.decision {
            Some(ProficiencyDecision::Pick { position, .. }) => Some(position),
            _ => None,
        }
    }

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
            decision: None,
            requires_carried: None,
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
