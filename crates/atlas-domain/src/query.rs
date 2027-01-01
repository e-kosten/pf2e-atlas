//! Shared typed filter requests. SQL and CEL ASTs belong to atlas-index.
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::BTreeSet;

/// Verified proficiency outcomes, including conditional and temporary possibilities.
pub const PROFICIENCY_GRANTS: &str = "proficiency_grants";

/// Indexed progression changes other than proficiency floors.
pub const PROGRESSION_EFFECTS: &str = "progression_effects";
/// Capability tokens and case-sensitive keys for deferred grants.
pub const PROGRESSION_EFFECT_TARGET: &str = "progression_effects[].target";
/// Exact key of the record contributing to an addressed award.
pub const PROGRESSION_EFFECT_CONTRIBUTOR: &str = "progression_effects[].contributor";

/// Root collection of modeled feat skill prerequisites.
pub const SKILL_PREREQUISITES: &str = "feat.skill_prerequisites";

/// Root collection of modeled feat attribute prerequisites.
pub const ATTRIBUTE_PREREQUISITES: &str = "feat.attribute_prerequisites";

/// Collection of typed casting requirements authored for a feat.
pub const CASTING_PREREQUISITES: &str = "feat.casting_prerequisites";
/// Exact identity of a standalone record, including its source pack.
pub const RECORD_KEY: &str = "record.key";
/// The exact spell cited by a casting prerequisite.
pub const CASTING_PREREQUISITE_SPELL: &str = "feat.casting_prerequisites[].spell";

/// Collection of typed companion requirements authored for a feat.
pub const COMPANION_PREREQUISITES: &str = "feat.companion_prerequisites";
/// The broad selectable category of a companion prerequisite.
pub const COMPANION_PREREQUISITE_CATEGORY: &str = "feat.companion_prerequisites[].category";

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryFieldState {
    Value,
    Missing,
    Null,
    Invalid,
    NotApplicable,
}
impl QueryFieldState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Missing => "missing",
            Self::Null => "null",
            Self::Invalid => "invalid",
            Self::NotApplicable => "not_applicable",
        }
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryCompare {
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuerySetMatch {
    Includes,
    IncludesAny,
    IncludesAll,
    ExcludesAny,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QueryLiteral {
    String(String),
    Boolean(bool),
    Number(Number),
}
#[cfg(feature = "openapi")]
impl utoipa::ToSchema for QueryLiteral {}
#[cfg(feature = "openapi")]
impl utoipa::PartialSchema for QueryLiteral {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::OneOfBuilder::new()
            .item(<String as utoipa::PartialSchema>::schema())
            .item(<bool as utoipa::PartialSchema>::schema())
            .item(<f64 as utoipa::PartialSchema>::schema())
            .into()
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionDepth {
    Direct,
    AnyDepth,
    Indirect,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionLinkType {
    Prerequisites,
    Offers,
    Grants,
    ConditionalGrants,
    RequiredDedications,
}

impl ProgressionLinkType {
    pub const ALL: [Self; 5] = [
        Self::Prerequisites,
        Self::Offers,
        Self::Grants,
        Self::ConditionalGrants,
        Self::RequiredDedications,
    ];
}

/// Only direct awards can have a contributing input. Walking those inputs
/// would turn contextual evidence into an ordinary progression path.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContributionRole {
    Offers,
    ConditionalGrants,
}

impl ContributionRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Offers => "offers",
            Self::ConditionalGrants => "conditional_grants",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Offers, Self::ConditionalGrants]
            .into_iter()
            .find(|role| role.as_str() == value)
    }
}

// Omit an unused provider. An explicitly supplied value must be a key,
// because silently accepting null would widen a two-input predicate.
fn provider_key<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::RecordKey>, D::Error> {
    crate::RecordKey::deserialize(deserializer).map(Some)
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub clause_id: Option<String>,
    #[serde(flatten)]
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    pub expression: QueryExpression,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QueryExpression {
    ProgressionContributorAnchor {
        role: ContributionRole,
    },
    ProgressionWith {
        contributor: crate::RecordKey,
        role: ContributionRole,
        #[serde(
            default,
            deserialize_with = "provider_key",
            skip_serializing_if = "Option::is_none"
        )]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        provider: Option<crate::RecordKey>,
    },
    /// Fixed eligibility for the record picker.
    ProgressionFromAnchor {
        #[cfg_attr(feature = "openapi", schema(value_type = Vec<ProgressionLinkType>, min_items = 1))]
        link_types: BTreeSet<ProgressionLinkType>,
    },
    ProgressionFrom {
        record_key: crate::RecordKey,
        #[cfg_attr(feature = "openapi", schema(value_type = Vec<ProgressionLinkType>, min_items = 1))]
        link_types: BTreeSet<ProgressionLinkType>,
        mode: ProgressionDepth,
    },
    Relationship {
        relationship: crate::QueryRelationship,
    },
    RelatedMatch {
        direction: crate::QueryRelationshipDirection,
        include_contents: bool,
        predicate: Box<QueryPredicate>,
    },
    BooleanConstant {
        value: bool,
    },
    Compare {
        field: String,
        op: QueryCompare,
        value: QueryLiteral,
    },
    In {
        field: String,
        values: Vec<QueryLiteral>,
    },
    SetMatch {
        field: String,
        op: QuerySetMatch,
        values: Vec<String>,
    },
    StateMatch {
        field: String,
        state: QueryFieldState,
    },
    Exists {
        collection: String,
        scope_id: String,
        predicate: Box<QueryPredicate>,
    },
    AllOf {
        children: Vec<QueryPredicate>,
    },
    AnyOf {
        children: Vec<QueryPredicate>,
    },
    Not {
        predicate: Box<QueryPredicate>,
    },
}
impl QueryPredicate {
    pub fn new(expression: QueryExpression) -> Self {
        Self {
            clause_id: None,
            expression,
        }
    }
    pub fn boolean(value: bool) -> Self {
        Self::new(QueryExpression::BooleanConstant { value })
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryFieldType {
    String,
    Number,
    Boolean,
    Set,
    Collection,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryValueDiscovery {
    OpenValues,
    ClosedChoices,
    BooleanCounts,
    NumericStatistics,
    CollectionStates,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryChoiceGroup {
    pub id: String,
    pub children: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub dynamic_child_prefix: Option<String>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryFieldDefinition {
    pub id: String,
    pub path: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub scope: Option<String>,
    pub field_type: QueryFieldType,
    pub label: String,
    pub family_types: Vec<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub units: Option<String>,
    pub basis: String,
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choice_groups: Vec<QueryChoiceGroup>,
    pub operators: Vec<String>,
    pub examples: Vec<String>,
    pub value_discovery: QueryValueDiscovery,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryCapability {
    pub version: u32,
    pub fields: Vec<QueryFieldDefinition>,
    pub limits: QueryLimits,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryLimits {
    pub source_bytes: usize,
    pub relationship_leaves: usize,
    pub nodes: usize,
    pub depth: usize,
    pub literal_list: usize,
}
impl Default for QueryLimits {
    fn default() -> Self {
        Self {
            source_bytes: 16_384,
            relationship_leaves: 16,
            nodes: 256,
            depth: 32,
            literal_list: 128,
        }
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryError {
    pub code: String,
    pub message: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub field: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub clause_id: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub source_span: Option<(usize, usize)>,
}
impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for QueryError {}

/// Error/unknown equivalence at the final match boundary: only True accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryTruth {
    True,
    False,
    Unknown,
}
impl QueryTruth {
    pub fn and(self, other: Self) -> Self {
        use QueryTruth::*;
        match (self, other) {
            (False, _) | (_, False) => False,
            (True, True) => True,
            _ => Unknown,
        }
    }
    pub fn or(self, other: Self) -> Self {
        use QueryTruth::*;
        match (self, other) {
            (True, _) | (_, True) => True,
            (False, False) => False,
            _ => Unknown,
        }
    }
    pub fn negate(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }
}
