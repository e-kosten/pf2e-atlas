//! Checked proficiency opportunities and the conditions on each source occurrence.
use crate::{
    GrantComparison, GrantExpression, GrantLifetime, ProficiencyChange, ProficiencyRank,
    ProficiencyState, ProficiencySubject,
};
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
    /// An absent condition makes no rank assertion.
    PriorRank {
        subject: ProficiencySubject,
        comparison: GrantComparison,
        rank: ProficiencyState,
    },
    PriorSelection {
        providers: Vec<String>,
        flag: String,
        value: String,
    },
    ClassFeatureRank {
        #[cfg_attr(feature = "openapi", schema(required))]
        class: Option<String>,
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
        #[cfg_attr(feature = "openapi", schema(required))]
        tradition: Option<String>,
    },
    GameMaster,
    LoreAlternative {
        restriction: String,
    },
    /// Distinct picks. Repeated stages with the same position refer to the same pick.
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
    pub change: ProficiencyChange,
    /// Threshold of this stage. The provider's own level is independent.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    pub selection: OutcomeSelection,
    pub lifetime: GrantLifetime,
    /// Rule ordinal and option ordinal within this provider. Configured skills use
    /// STANDARD_SKILLS order, independent of the character's current eligibility.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub producer: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub option: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub availability: Option<OutcomeCondition>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub eligibility: Option<OutcomeCondition>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub activation: Option<OutcomeCondition>,

    #[cfg_attr(feature = "openapi", schema(required))]
    pub decision: Option<ProficiencyDecision>,
    /// An additional retention condition on a temporary benefit.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub requires_carried: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub written: Option<String>,
}

impl ProficiencyOutcome {
    pub fn increase_from(&self) -> Option<ProficiencyState> {
        (self.change == ProficiencyChange::IncreaseOne).then(|| self.rank.preceding())
    }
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
            change: ProficiencyChange::GrantMinimum,
            level: None,
            selection: OutcomeSelection::Fixed,
            lifetime: GrantLifetime::Permanent,
            producer: None,
            option: None,
            availability: None,
            eligibility: None,
            activation: None,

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
    #[cfg_attr(feature = "openapi", schema(required))]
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
