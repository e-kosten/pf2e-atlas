//! A record awarded by a progression step, including the arguments passed to it.
use crate::{Contributor, FeatSubstitution, GrantChoice, ProgressionGrantTriggerTiming, RecordKey};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptLane {
    Scheduled,
    Fixed,
    Declared,
    Outcome,
}

impl ReceiptLane {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Fixed => "fixed",
            Self::Declared => "declared",
            Self::Outcome => "outcome",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptRole {
    Automatic,
    Conditional,
    Offer,
    DisplayOnly,
}

impl ReceiptRole {
    /// A selector may merely implement an automatic benefit.
    pub fn contributed_selection(self) -> Option<crate::OutcomeSelection> {
        match self {
            Self::Offer => Some(crate::OutcomeSelection::Named),
            Self::Conditional => Some(crate::OutcomeSelection::Automatic),
            _ => None,
        }
    }

    pub fn contribution_role(self) -> Option<crate::query::ContributionRole> {
        use crate::query::ContributionRole;
        match self {
            Self::Conditional => Some(ContributionRole::ConditionalGrants),
            Self::Offer => Some(ContributionRole::Offers),
            Self::Automatic | Self::DisplayOnly => None,
        }
    }

    pub fn as_str(self) -> Option<&'static str> {
        if self == Self::Automatic {
            return Some("grants");
        }
        self.contribution_role().map(|role| role.as_str())
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub target: RecordKey,
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub occurrence: Option<String>,
    pub lane: ReceiptLane,
    pub role: ReceiptRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributor: Option<Contributor>,
    /// The spell's printed rank and traditions remain properties of the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell: Option<SpellBenefit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub substitution: Option<FeatSubstitution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub declaration: Option<AwardDeclaration>,
}

impl Receipt {
    /// Does this Psi Development option share its exact mind-hosted
    /// member with the earlier standard cantrip offered at dedication?
    pub fn matches_prior_cantrip(&self, earlier: &Receipt) -> bool {
        use crate::{ContributionMember, DeferredGrantScope};
        let (Some(next), Some(first)) = (&self.contributor, &earlier.contributor) else {
            return false;
        };
        next.scope == DeferredGrantScope::PsychicDedication
            && first.scope == DeferredGrantScope::PsychicFirstCantrip
            && next.selector.is_some()
            && first.selector.is_none()
            && next.member == Some(ContributionMember::Standard)
            && first.member == next.member
            && next.producer == first.producer
            && next.producer_field == first.producer_field
            && next.option == first.option
            && next
                .prior
                .as_ref()
                .is_some_and(|prompt| prompt.owner == next.producer)
            && next.prior == first.prior
            && self.target == earlier.target
            && self.role == ReceiptRole::Offer
            && self.role == earlier.role
            && self.lane == ReceiptLane::Outcome
            && self.lane == earlier.lane
            && self.spell
                == Some(SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Standard,
                })
            && self.spell == earlier.spell
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwardDeclaration {
    /// The effective duplicate policy of a checked GrantItem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub allow_duplicate: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<GrantChoice>,
    pub evaluation: ProgressionGrantTriggerTiming,
    /// Authored flags. Omission differs from an explicit false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub in_memory_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub reevaluate_on_update: Option<bool>,
}

/// What this particular route supplies. List access is neither an extra
/// spell slot nor a choice of one item from the deity's list.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellBenefit {
    Innate {
        origin: crate::SpellOrigin,
        listed_rank: crate::SpellRank,
        cast_rank: crate::SpellRank,
        uses: InnateUses,
    },
    /// A spellbook option at the listed rank. Later ranks open when the
    /// caster first gains that rank, separately from curriculum capacity.
    Curriculum {
        tradition: crate::SpellTradition,
        pool: crate::SpellPool,
        rank: crate::SpellRank,
    },
    /// The result of the existing cleric font decision. This permission
    /// consumes a restricted font slot, never a second choice of font.
    FontPreparation {
        font: crate::DivineFont,
    },
    /// Use this action without preparing the target. Sacrifice one
    /// preparation to cast the target once at the sacrificed rank.
    SacrificePreparation {
        action: RecordKey,
        minimum_remaining_slot: u8,
        minimum_prepared_rank: u8,
    },
    Rule {
        rule: crate::SpellRule,
    },
    PsiCantrip {
        role: PsiCantripRole,
    },
    Repertoire {
        rank: u8,
    },
    Devotion {
        #[cfg_attr(feature = "openapi", schema(required))]
        requires_font: Option<crate::DivineFont>,
    },
    Ritual,
    ClericList {
        rank: u8,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PsiCantripRole {
    Standard,
    Surface,
    Deeper,
    Deepest,
}

/// At-will access lasts as long as the source permits. A daily use
/// shared by several spells is spent on one member chosen at casting.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InnateUses {
    AtWill { duration: crate::SpellDuration },
    SharedDaily,
}

impl InnateUses {
    pub fn duration(self) -> crate::SpellDuration {
        match self {
            Self::AtWill { duration } => duration,
            Self::SharedDaily => crate::SpellDuration::OneCast,
        }
    }
}
impl SpellBenefit {
    pub fn duration(&self) -> crate::SpellDuration {
        use crate::SpellDuration::*;
        match self {
            Self::Rule { rule } => rule.duration,
            Self::Innate { uses, .. } => uses.duration(),
            Self::FontPreparation { .. } => UntilPreparation,
            Self::SacrificePreparation { .. } => OneCast,
            Self::Curriculum { .. }
            | Self::PsiCantrip { .. }
            | Self::Repertoire { .. }
            | Self::Devotion { .. }
            | Self::Ritual
            | Self::ClericList { .. } => Lasting,
        }
    }

    pub fn change(&self) -> crate::SpellChange {
        use crate::SpellChange::*;
        match self {
            Self::Rule { rule } => rule.change,
            Self::Curriculum { .. } => Book,
            Self::Innate { .. } => Innate,
            Self::FontPreparation { .. } => Preparation,
            Self::SacrificePreparation { .. } => Substitution,
            Self::ClericList { .. } => List,
            Self::Repertoire { .. } => Repertoire,
            Self::PsiCantrip { .. } | Self::Devotion { .. } => Focus,
            Self::Ritual => Learned,
        }
    }

    /// The allowance belongs to the prompt. Every eligible receipt on
    /// that prompt must agree, including a branch extending its roster.
    pub fn choice_terms(&self) -> Option<(crate::SpellPool, crate::SpellRank, crate::SpellAmount)> {
        use crate::{SpellAmount, SpellRank};
        match self {
            Self::Innate {
                uses: InnateUses::SharedDaily,
                ..
            } => Some((
                crate::SpellPool::Named,
                SpellRank::Unspecified,
                SpellAmount::Choose {
                    minimum: 1,
                    maximum: 1,
                    distinct: true,
                },
            )),
            Self::Curriculum { pool, rank, .. } => {
                let count = match rank {
                    SpellRank::Exact { rank: 1 } => 2,
                    SpellRank::Cantrip | SpellRank::Exact { rank: 2..=10 } => 1,
                    _ => return None,
                };
                Some((
                    *pool,
                    *rank,
                    SpellAmount::Choose {
                        minimum: count,
                        maximum: count,
                        distinct: true,
                    },
                ))
            }
            Self::Rule { rule } if rule.picks().is_some() => {
                Some((rule.pool, rule.selection_rank(), rule.amount))
            }
            _ => None,
        }
    }
}
