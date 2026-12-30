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

/// The same spell offered by a different prompt or member is a separate
/// answer. Compare the authored occurrence, independent of the local selector
/// used by the consuming provider.
#[derive(PartialEq, Eq)]
struct SpellAnswer<'a> {
    prompt: &'a crate::PriorPrompt,
    member_field: &'a str,
    option: &'a str,
    target: &'a RecordKey,
    benefit: SpellBenefit,
}

#[derive(PartialEq, Eq)]
enum AnswerUse {
    Offers,
    Excludes,
}

impl Receipt {
    fn spell_answer(&self) -> Option<(AnswerUse, SpellAnswer<'_>)> {
        use crate::{ContributionMember, DeferredGrantScope};
        let source = self.contributor.as_ref()?;
        let prompt = source.prior.as_ref()?;
        if self.role != ReceiptRole::Offer
            || self.lane != ReceiptLane::Outcome
            || prompt.owner != source.producer
        {
            return None;
        }
        // Admit only checked kinds with a defined earlier-answer relation.
        // Surface cantrips have no earlier standard pick to exclude.
        let benefit = self.spell?;
        let usage = match (source.scope, source.selector, source.member, benefit) {
            (
                DeferredGrantScope::PsychicFirstCantrip,
                None,
                Some(ContributionMember::Standard),
                SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Standard,
                },
            ) => AnswerUse::Offers,
            (
                DeferredGrantScope::PsychicDedication,
                Some(_),
                Some(ContributionMember::Standard),
                SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Standard,
                },
            ) => AnswerUse::Excludes,
            _ => return None,
        };
        Some((
            usage,
            SpellAnswer {
                prompt,
                member_field: &source.producer_field,
                option: &source.option,
                target: &self.target,
                benefit,
            },
        ))
    }

    pub fn repeats_prior_spell(&self, earlier: &Receipt) -> bool {
        matches!((self.spell_answer(), earlier.spell_answer()),
            (Some((AnswerUse::Excludes, later)), Some((AnswerUse::Offers, first))) if later == first)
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellBenefit {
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
    ArcaneInnateAtWill {
        rank: u8,
        master_arcana: u8,
        legendary_arcana: u8,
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
