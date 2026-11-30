use crate::{ActionCostView, ReferenceValueView};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchTableKind {
    Spells,
    Equipment,
    Backgrounds,
}

/// Facts for the record keys in a Search page the browser already received.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchTableRequest {
    pub table_kind: SearchTableKind,
    #[cfg_attr(feature = "openapi", schema(max_items = 100))]
    pub record_keys: Vec<String>,
    pub expected_artifact_generation: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTablePage {
    pub artifact_generation: String,
    pub table_kind: SearchTableKind,
    pub rows: Vec<SearchTableRow>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableRow {
    pub record_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub excerpt: Option<SearchTableExcerpt>,
    pub facts: SearchTableFacts,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchTableExcerpt {
    pub text: String,
    pub truncated: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchTableFacts {
    Spells {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(value_type = Option<f64>, nullable = false))]
        rank: Option<serde_json::Number>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        cast: Option<ActionCostView>,
        traditions: Vec<ReferenceValueView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        range: Option<String>,
    },
    Equipment {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        category: Option<ReferenceValueView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        group: Option<ReferenceValueView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        unit_price: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        bulk: Option<f64>,
    },
    Backgrounds {
        boosts: Vec<SearchTableBoost>,
        trained_skills: Vec<ReferenceValueView>,
        skill_choices: Vec<SearchTableSkillChoice>,
        lore: Vec<String>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableBoost {
    pub attributes: Vec<ReferenceValueView>,
    pub free: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableSkillChoice {
    pub skills: Vec<ReferenceValueView>,
    pub conditional: bool,
}
