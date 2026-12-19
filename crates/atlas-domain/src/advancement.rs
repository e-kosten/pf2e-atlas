//! Reference capabilities with their own units and restrictions.
use crate::{GrantLifetime, SpellAdvancement, SpellTradition};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Capability {
    WeaponProficiency { weapon: String },
    Sense { sense: String },
    Language { language: String },
    LanguageChoice,
    Speed { movement: String },
    FamiliarAbilities,
    InvestedItems,
    ClassFeature { reference: String },
    Spellcasting { tradition: SpellTradition },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DarkvisionExclusion {
    Ancestry,
    Any,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityGuard {
    /// The enabled alternatives are disjunctive. Otherwise selects the
    /// complementary benefit when none of the alternatives applies.
    PriorVision {
        /// Applies to both branches before testing the alternatives.
        #[cfg_attr(feature = "openapi", schema(required))]
        exclude_darkvision: Option<DarkvisionExclusion>,
        ancestry_low_light: bool,
        prior_low_light: bool,
        repeat: bool,
        otherwise: bool,
    },
    Raging,
    RagingWithLowLightVision,
    Heritage {
        name: String,
        #[cfg_attr(feature = "openapi", schema(required))]
        or_repeat_for: Option<String>,
    },
    Feat {
        name: String,
        present: bool,
    },
    Witch,
    CommonOrAccessibleLanguage,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ChangeOperation {
    InheritCategory { category: crate::ClassProficiency },
    Grant,
    Choose { count: u8 },
    SpeedFloor { feet: u16 },
    BaseCapacity { count: u8 },
    AdditionalCapacity { count: u8 },
    Suppress,
    Replace { with: String },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityChange {
    pub field: String,
    pub target: Capability,
    pub operation: ChangeOperation,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub condition: Option<CapabilityGuard>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub imprecise_range_feet: Option<u16>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    pub lifetime: GrantLifetime,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub written: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Advancement {
    Capability(CapabilityChange),
    Spell(SpellAdvancement),
}

impl Advancement {
    pub fn target(&self) -> Capability {
        match self {
            Self::Capability(c) => c.target.clone(),
            Self::Spell(s) => Capability::Spellcasting {
                tradition: s.tradition,
            },
        }
    }
    pub fn field(&self) -> &str {
        match self {
            Self::Capability(c) => &c.field,
            Self::Spell(s) => &s.field,
        }
    }
    pub fn level(&self) -> Option<u8> {
        match self {
            Self::Capability(c) => c.level,
            Self::Spell(s) => s.level,
        }
    }
}

/// One possible source-backed outcome, prior to any character selection.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ProgressionOutcome {
    Proficiency(Box<crate::ProficiencyOutcome>),
    Advancement(Advancement),
    Deferred(crate::DeferredGrant),
}

impl Capability {
    /// Stable search vocabulary independent of a particular source witness.
    pub fn search_term(&self) -> String {
        match self {
            Self::WeaponProficiency { weapon } => {
                format!("{} proficiency", weapon.replace('-', " ").to_lowercase())
            }
            Self::Sense { sense } => sense.replace("-vision", " vision"),
            Self::Language { language } => format!("{language} language"),
            Self::LanguageChoice => "language choice".into(),
            Self::Speed { movement } => format!("{movement} speed"),
            Self::FamiliarAbilities => "familiar abilities".into(),
            Self::InvestedItems => "invested items".into(),
            Self::ClassFeature { reference } => reference
                .trim_start_matches("Compendium.pf2e.classfeatures.Item.")
                .to_lowercase(),
            Self::Spellcasting { tradition } => format!(
                "{} spellcasting",
                match tradition {
                    SpellTradition::Arcane => "arcane",
                    SpellTradition::Primal => "primal",
                    SpellTradition::Occult => "occult",
                    SpellTradition::Divine => "divine",
                }
            ),
        }
    }
}

impl Advancement {
    pub fn selection(&self) -> crate::OutcomeSelection {
        use crate::OutcomeSelection::*;
        use CapabilityGuard::*;
        match self {
            Self::Capability(c) => match (&c.operation, &c.condition) {
                (ChangeOperation::Choose { .. }, _) => Open,
                (_, Some(PriorVision { .. } | Heritage { .. } | Feat { .. })) => Automatic,
                _ => Fixed,
            },
            Self::Spell(s) => match s.effect {
                crate::SpellAdvancementEffect::SpellSlot { .. }
                | crate::SpellAdvancementEffect::SlotCapacity { .. } => Fixed,
                _ => Open,
            },
        }
    }
}

impl crate::DeferredGrant {
    pub fn selection(&self) -> crate::OutcomeSelection {
        if self.selector.is_some() {
            crate::OutcomeSelection::Named
        } else {
            crate::OutcomeSelection::Automatic
        }
    }
}
impl ProgressionOutcome {
    pub fn selection(&self) -> crate::OutcomeSelection {
        match self {
            Self::Proficiency(p) => p.selection,
            Self::Advancement(a) => a.selection(),
            Self::Deferred(g) => g.selection(),
        }
    }
}
