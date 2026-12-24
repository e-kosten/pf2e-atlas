//! The mind hosts the first prompt. Psi Development consumes the same pool
//! with an additional exclusion. Parallel Breakthrough reads a different
//! mind's written roster and has no dependency on the dedication.
use super::{
    Award, ContributionMember, FLAG, POOL, Pool, PsiCantripRole, PsiRoster, Psychic, RecordKey,
    SpellBenefit, SpellReference, access, declaration, foundry_slug,
};
use atlas_domain::{
    ActivationCondition, Contributor, DeferredGrantScope, GuardTest, OutcomeTiming, OutcomeTrigger,
    PriorPrompt, Receipt, ReceiptLane, ReceiptRole,
};

#[derive(Clone, Copy)]
pub(super) enum Decision {
    First,
    Second(usize),
    Parallel(usize),
}

pub(super) struct Offer {
    pub source: &'static SpellReference,
    pub kind: ContributionMember,
    field: String,
    prompt: Option<usize>,
}

impl Decision {
    pub(super) fn entries(self, roster: &'static PsiRoster, pool: Option<&Pool>) -> Vec<Offer> {
        if matches!(self, Self::Parallel(_)) {
            return roster
                .standard
                .iter()
                .map(|s| (s, ContributionMember::Standard))
                .chain([(&roster.surface, ContributionMember::Surface)])
                .map(|(source, kind)| Offer {
                    source,
                    kind,
                    field: access::description().into(),
                    prompt: None,
                })
                .collect();
        }
        let Some(pool) = pool else {
            return vec![];
        };
        pool.entries
            .iter()
            .filter(|entry| {
                !matches!(self, Self::First) || entry.kind == ContributionMember::Standard
            })
            .map(|entry| Offer {
                source: entry.source,
                kind: entry.kind,
                field: entry.field.clone(),
                prompt: Some(pool.prompt),
            })
            .collect()
    }

    pub(super) fn offer(self, mind: &RecordKey, entry: Offer) -> Award {
        use DeferredGrantScope::*;
        let (scope, selector, option, level) = match self {
            Self::First => (PsychicFirstCantrip, None, POOL, 2),
            Self::Second(i) => (PsychicDedication, Some(i), POOL, 6),
            Self::Parallel(i) => (DifferentMind, Some(i), "spell", 6),
        };
        Award {
            prompts: vec![],
            condition: eligibility(scope, entry.kind, mind, entry.source),
            proof: Default::default(),
            timing: OutcomeTiming {
                trigger: OutcomeTrigger::Acquisition,
                earliest_level: Some(level),
            },
            receipt: Receipt {
                target: entry.source.target.clone(),
                field: decision_field(selector),
                occurrence: None,
                declaration: None,
                substitution: None,
                lane: ReceiptLane::Outcome,
                role: ReceiptRole::Offer,
                spell: Some(benefit(entry.kind)),
                contributor: Some(Contributor {
                    producer: mind.clone(),
                    producer_field: entry.field,
                    scope,
                    option: option.into(),
                    selector,
                    prior: entry.prompt.map(|prompt| PriorPrompt {
                        owner: mind.clone(),
                        field: decision_field(Some(prompt)),
                        flag: FLAG.into(),
                    }),
                    member: Some(entry.kind),
                }),
            },
        }
    }
}

fn decision_field(selector: Option<usize>) -> String {
    selector.map_or_else(
        || access::description().into(),
        |n| format!("/system/rules/{n}/choices"),
    )
}

pub(super) fn benefit(kind: ContributionMember) -> SpellBenefit {
    SpellBenefit::PsiCantrip {
        role: match kind {
            ContributionMember::Standard => PsiCantripRole::Standard,
            ContributionMember::Surface => PsiCantripRole::Surface,
        },
    }
}

fn eligibility(
    scope: DeferredGrantScope,
    kind: ContributionMember,
    mind: &RecordKey,
    source: &SpellReference,
) -> Option<ActivationCondition> {
    if scope != DeferredGrantScope::PsychicDedication || kind != ContributionMember::Standard {
        return None;
    }
    Some(ActivationCondition::Not(Box::new(
        ActivationCondition::Test(GuardTest::PriorSelection {
            providers: vec![mind.to_string()],
            flag: FLAG.into(),
            value: foundry_slug(&source.name),
        }),
    )))
}

/// Check the stored binding against the reviewed roster and its own addresses.
/// Publication replay independently verifies the rules at those addresses.
pub(in crate::progression) fn valid_member(
    input: &Contributor,
    receipt: &Receipt,
    condition: Option<&ActivationCondition>,
) -> bool {
    use DeferredGrantScope::*;
    let (Some(Psychic::Mind { roster, .. }), Some(kind)) =
        (declaration(&input.producer), input.member)
    else {
        return false;
    };
    let Some(reference) = (match kind {
        ContributionMember::Standard => roster.standard.iter().find(|s| s.target == receipt.target),
        ContributionMember::Surface => {
            (roster.surface.target == receipt.target).then_some(&roster.surface)
        }
    }) else {
        return false;
    };
    let valid_input = match input.scope {
        DifferentMind => {
            input.option == "spell"
                && input.producer_field == access::description()
                && input.prior.is_none()
                && input.selector.is_some()
        }
        PsychicFirstCantrip | PsychicDedication => {
            let Some(prior) = &input.prior else {
                return false;
            };
            input.option == POOL
                && prior.owner == input.producer
                && prior.flag == FLAG
                && valid_addresses(
                    &input.producer_field,
                    &prior.field,
                    roster.standard.len() + 1,
                )
                && if input.scope == PsychicFirstCantrip {
                    input.selector.is_none() && kind == ContributionMember::Standard
                } else {
                    input.selector.is_some()
                }
        }
        _ => false,
    };
    valid_input
        && receipt.role == ReceiptRole::Offer
        && receipt.lane == ReceiptLane::Outcome
        && receipt.spell == Some(benefit(kind))
        && receipt.field == decision_field(input.selector)
        && receipt.occurrence.is_none()
        && condition == eligibility(input.scope, kind, &input.producer, reference).as_ref()
}

fn valid_addresses(writer: &str, prompt: &str, count: usize) -> bool {
    let ordinal = |s: &str| s.parse::<usize>().ok().filter(|n| n.to_string() == s);
    let member = writer
        .strip_prefix("/system/rules/")
        .and_then(|s| s.strip_suffix("/value"))
        .and_then(|s| s.split_once("/value/"));
    let selector = prompt
        .strip_prefix("/system/rules/")
        .and_then(|s| s.strip_suffix("/choices"))
        .and_then(ordinal);
    let (Some((rule, entry)), Some(prompt)) = (member, selector) else {
        return false;
    };
    ordinal(rule).is_some_and(|n| n < prompt) && ordinal(entry).is_some_and(|n| n < count)
}
