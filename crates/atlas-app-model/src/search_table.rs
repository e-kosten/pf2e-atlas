use crate::{
    ActionCostView, ActorMovementView, ActorSavesView, AttributeChoiceView, FactView,
    NumberFactView, ReferenceValueView,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchTableKind {
    Spells,
    Equipment,
    Backgrounds,
    Creatures,
    Feats,
    Hazards,
    Ancestries,
}

/// Facts for the record keys in a Search page the browser already received.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchTableRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::SpellSearchScope::present"
    )]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_offer: Option<crate::SpellSearchScope>,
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
        skill_groups: Vec<SearchTableSkillGroup>,
        lore: Vec<String>,
    },
    Creatures {
        size: FactView<ReferenceValueView>,
        armor_class: NumberFactView,
        hit_points: NumberFactView,
        saves: Box<ActorSavesView>,
        land_speed: NumberFactView,
        movement: FactView<Vec<ActorMovementView>>,
    },
    Feats {
        action_cost: FactView<ActionCostView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        prerequisites: Option<SearchTableRulesText>,
    },
    Hazards {
        complex: FactView<bool>,
        detection_dc: NumberFactView,
        stealth: NumberFactView,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        disable: Option<SearchTableRulesText>,
    },
    Ancestries {
        hit_points: NumberFactView,
        speed: NumberFactView,
        size: FactView<ReferenceValueView>,
        vision: FactView<ReferenceValueView>,
        boosts: FactView<Vec<AttributeChoiceView>>,
        flaws: FactView<Vec<AttributeChoiceView>>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchTableRulesText {
    Text { text: String, truncated: bool },
    SeeRecord,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableBoost {
    pub attributes: Vec<ReferenceValueView>,
    pub free: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableSkillGroup {
    /// Zero means a fixed award. Open choices keep their eligible members
    /// for structured clients and one concise description for the table.
    pub picks: u8,
    pub open: bool,
    pub optional: bool,
    pub distinct: bool,
    pub gm: bool,
    pub options: Vec<SearchTableSkillOption>,
    pub restrictions: Vec<String>,
    pub summary: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchTableSkillOption {
    pub skill: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub eligibility: Option<String>,
    pub lore: Vec<String>,
}
