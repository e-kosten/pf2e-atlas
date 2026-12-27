use crate::{ProficiencyRank, ProficiencyState, ProficiencySubject};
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

/// Logical structure is independent of the role of a test. The leaf type
/// limits which facts can participate at a particular point in progression.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Condition<T> {
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    All(Vec<Self>),
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    Any(Vec<Self>),
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    Not(Box<Self>),
    Test(T),
}

impl<T> Condition<T> {
    /// Source order and multiplicity matter for exact occurrence addresses.
    pub fn visit<'a>(
        &'a self,
        path: &mut String,
        depth: usize,
        alternative: bool,
        visit: &mut impl FnMut(&'a Self, &str, usize, bool),
    ) {
        visit(self, path, depth, alternative);
        let children = match self {
            Self::Test(_) => return,
            Self::Any(parts) | Self::All(parts) => parts.as_slice(),
            Self::Not(child) => std::slice::from_ref(child.as_ref()),
        };
        let length = path.len();
        for (index, child) in children.iter().enumerate() {
            path.push_str(&format!("/children/{index}"));
            child.visit(
                path,
                depth + 1,
                alternative || matches!(self, Self::Any(_)),
                visit,
            );
            path.truncate(length);
        }
    }
}

/// When the condition on an award is evaluated, independent of its earliest level.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionGrantTriggerTiming {
    OnGrant,
    Rechecked,
    Unresolved,
}

pub type ActivationCondition = Condition<GuardTest>;

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuardTest {
    Capability {
        test: crate::CapabilityGuard,
    },
    /// An absent condition makes no rank assertion.
    PriorRank {
        subject: ProficiencySubject,
        comparison: GrantComparison,
        rank: ProficiencyState,
    },
    /// The current pick must differ from an earlier choice in this grant.
    DifferentPick {
        producer: usize,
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
        parent: Option<Box<ActivationCondition>>,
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
