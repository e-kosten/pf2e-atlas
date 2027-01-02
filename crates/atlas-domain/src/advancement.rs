//! Reference capabilities with their own units and restrictions.
use crate::{GrantLifetime, SpellAdvancement, SpellTradition};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Movement {
    Burrow,
    Climb,
    Fly,
    Swim,
}

impl Movement {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Burrow => "burrow",
            Self::Climb => "climb",
            Self::Fly => "fly",
            Self::Swim => "swim",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Capability {
    WeaponProficiency {
        weapon: String,
    },
    Sense {
        sense: String,
    },
    Language {
        language: String,
    },
    LanguageChoice,
    Speed {
        movement: Movement,
    },
    FamiliarAbilities,
    InvestedItems,
    ClassFeature {
        reference: String,
    },
    SpellcastingRule,
    Spellcasting {
        tradition: SpellTradition,
    },
    /// Access to a class spell list, independent of spell slots, cantrips,
    /// and individual spells learned or prepared from that list.
    SpellList {
        tradition: SpellTradition,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DarkvisionExclusion {
    Ancestry,
    Any,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassTraditionSource {
    Bloodline,
    Patron,
    Eidolon,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityGuard {
    ClassTradition {
        source: ClassTraditionSource,
        tradition: SpellTradition,
    },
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
    Restriction {
        text: String,
    },
    Heritage {
        name: String,
        #[cfg_attr(feature = "openapi", schema(required))]
        or_repeat_for: Option<String>,
    },
    Feat {
        name: String,
        present: bool,
    },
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
            Self::Spell(s) => s
                .tradition
                .map_or(Capability::SpellcastingRule, |tradition| {
                    Capability::Spellcasting { tradition }
                }),
        }
    }
    pub fn field(&self) -> &str {
        match self {
            Self::Capability(c) => &c.field,
            Self::Spell(s) => &s.field,
        }
    }
    /// A schedule keeps the source threshold, even when a later provider
    /// prevents the benefit from appearing that early. Leave acquisition-only
    /// entries unnumbered.
    pub fn scheduled_level(&self, timing: crate::OutcomeTiming) -> Option<u8> {
        match self {
            Self::Spell(s) => s
                .level
                .map(|level| level.max(timing.earliest_level.unwrap_or_default())),
            Self::Capability(c) if matches!(c.target, Capability::SpellList { .. }) => {
                timing.earliest_level
            }
            Self::Capability(c) => c.level,
        }
    }
    pub fn level(&self) -> Option<u8> {
        match self {
            Self::Capability(c) => c.level,
            Self::Spell(s) => s.level,
        }
    }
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
            Self::Speed { movement } => format!("{} speed", movement.as_str()),
            Self::FamiliarAbilities => "familiar abilities".into(),
            Self::InvestedItems => "invested items".into(),
            Self::ClassFeature { reference } => reference
                .trim_start_matches("Compendium.pf2e.classfeatures.Item.")
                .to_lowercase(),
            Self::SpellcastingRule => "spellcasting rules".into(),
            Self::Spellcasting { tradition } => format!("{} spellcasting", tradition.as_str()),
            Self::SpellList { tradition } => format!("{} spells", tradition.as_str()),
        }
    }
}

impl Advancement {
    pub fn selection(
        &self,
        activation: Option<&crate::ActivationCondition>,
    ) -> crate::OutcomeSelection {
        use crate::OutcomeSelection::*;
        use CapabilityGuard::*;
        match self {
            Self::Capability(c) => match (&c.operation, activation) {
                (ChangeOperation::Choose { .. }, _) => Open,
                (
                    _,
                    Some(crate::Condition::Test(crate::GuardTest::Capability {
                        test:
                            PriorVision { .. } | Heritage { .. } | Feat { .. } | ClassTradition { .. },
                    })),
                ) => Automatic,
                _ => Fixed,
            },
            Self::Spell(s) => match s.effect {
                crate::SpellAdvancementEffect::HeightenCantrips
                | crate::SpellAdvancementEffect::PrepareKnown { .. }
                | crate::SpellAdvancementEffect::PrepareFromList
                | crate::SpellAdvancementEffect::LearnInto { .. }
                | crate::SpellAdvancementEffect::SwapOnLearning { .. }
                | crate::SpellAdvancementEffect::RetrainRepertoire { .. }
                | crate::SpellAdvancementEffect::LearnHeightenedUnlessSignature
                | crate::SpellAdvancementEffect::ReassignSignatureAtSameRank => Fixed,
                crate::SpellAdvancementEffect::Contribution { rule }
                    if rule.operation.picks().is_none() =>
                {
                    Fixed
                }
                crate::SpellAdvancementEffect::Adaptation {
                    effect:
                        crate::AdaptedSpell::PrepareAsClass
                        | crate::AdaptedSpell::ReplaceSameRank
                        | crate::AdaptedSpell::ForbidHeighteningAndSignatureAtFirstRank,
                } => Fixed,
                crate::SpellAdvancementEffect::FontSlots { .. }
                | crate::SpellAdvancementEffect::SpellSlot { .. }
                | crate::SpellAdvancementEffect::SlotCapacity { .. } => Fixed,
                _ => Open,
            },
        }
    }
}
