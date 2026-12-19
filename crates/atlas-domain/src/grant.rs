use crate::ProficiencyState;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedGrantReason {
    GrantActivation,
    PredicateLimit,
    DynamicOperand,
    PredicateOperator,
    CyclicChoice,
    EvolutionBranch,
    EnhancementBranch,
    RollOption,
    AmbiguousFlag,
    InactiveChoice,
    DynamicChoice,
    InvalidChoicePredicate,
    AmbiguousChoice,
    NumericOperand,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantComparison {
    Exact,
    AtLeast,
    Above,
    Below,
    AtMost,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantOption {
    Class,
    Feat,
    Feature,
    Heritage,
    Familiar,
    Junction,
    Evolution,
    Enhancement,
    Runtime,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantExpression {
    SkillRank {
        skill: String,
        comparison: GrantComparison,
        rank: ProficiencyState,
    },
    Level {
        comparison: GrantComparison,
        level: u8,
    },
    Option {
        family: GrantOption,
        value: String,
        producer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        label_token: Option<String>,
    },
    /// A literal selection, scoped to its ChoiceSet. The parent constrains
    /// which prompt is shown, not the prerequisite proof of the GrantItem.
    Choice {
        producer: usize,
        option: usize,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        label_token: Option<String>,
        /// Optional caption added for display. Compare choices by producer and option.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(no_recursion, nullable = false))]
        parent: Option<Box<Self>>,
    },
    All {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<Self>,
    },
    Any {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<Self>,
    },
    Not {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        child: Box<Self>,
    },
    Unsupported {
        reason: UnsupportedGrantReason,
    },
}

/// What an award specifies, independent of whether automation applies it. Producer ordinals are scoped to the granting item.
/// Values identify options, they do not assert that every option is available.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantChoice {
    Literal {
        flag: String,
        value: String,
    },
    FromChoice {
        flag: String,
        producer: usize,
        values: Vec<String>,
    },
    /// The award uses a Lore subcategory chosen by the player.
    ChosenLore {
        flag: String,
    },
    /// The collection is character-dependent. The producer selects one member.
    KineticElement {
        flag: String,
        producer: usize,
    },
    Unresolved {
        flag: String,
    },
}
