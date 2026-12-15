use super::TextRange;
use atlas_domain::{CastingCriterion, NamedSpellAccess, RecordKey, SpellQualification};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastingRequirement {
    FocusPool,
    SpellSlots,
    Spells,
    FocusSpells,
    SpellcastingClassFeature,
    NamedSpell {
        record_key: RecordKey,
        name: String,
        qualification: Option<SpellQualification>,
        operand_range: TextRange,
        text_range: TextRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        access: Option<NamedSpellAccess>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Qualified {
        criterion: CastingCriterion,
        label: String,
    },
}
