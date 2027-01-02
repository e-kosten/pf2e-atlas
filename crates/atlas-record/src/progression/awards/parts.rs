//! Receipt proof belongs to a specific effect in a complete grant. The
//! domain decision is shared with clients, the proof never crosses the API.
use super::{Award, ReceiptEvidence};
use atlas_domain::{
    ActivationCondition, Choice, Domain, Effect, Grant, GuardTest, ReceiptLane, ReceiptRole, Step,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub struct GrantPart {
    #[serde(flatten)]
    pub grant: Grant,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    evidence: Vec<(usize, usize, ReceiptEvidence)>,
}

impl From<Grant> for GrantPart {
    fn from(grant: Grant) -> Self {
        Self {
            grant,
            shared: vec![],
            evidence: vec![],
        }
    }
}

fn checked_input(
    proof: Option<&super::spells::SpellProof>,
    input: &atlas_domain::Contributor,
    r: &atlas_domain::Receipt,
    step: &Step,
) -> bool {
    use atlas_domain::DeferredGrantScope::*;
    let condition = step.condition.as_ref();
    if matches!(
        input.scope,
        PsychicDedication | PsychicFirstCantrip | DifferentMind
    ) {
        let level = if input.scope == PsychicFirstCantrip {
            2
        } else {
            6
        };
        return step.timing.trigger == atlas_domain::OutcomeTrigger::Acquisition
            && step.timing.earliest_level == Some(level)
            && proof.is_some_and(|p| {
                super::super::deferred::psychic::valid_member(p, input, r, condition)
            });
    }
    if input.prior.is_some() || input.member.is_some() || r.spell.is_some() {
        return false;
    }
    match input.scope {
        RemainingImplement => {
            let Some(ActivationCondition::Not(inner)) = condition else {
                return false;
            };
            let ActivationCondition::Test(GuardTest::Option {
                family: atlas_domain::GrantOption::Feature,
                producer: None,
                value,
                ..
            }) = inner.as_ref()
            else {
                return false;
            };
            r.role == ReceiptRole::Conditional && value.starts_with("adept-benefit-")
        }
        ThirdImplement => r.role == ReceiptRole::Conditional && condition.is_none(),
        ThaumaturgeImplement | AdeptBenefit => r.role == ReceiptRole::Offer,
        _ => r.role == ReceiptRole::Conditional,
    }
}

fn checked_terms(grant: &Grant, step: &Step, role: ReceiptRole, selector: Option<usize>) -> bool {
    match role {
        ReceiptRole::Offer => {
            let Some(choice) = &grant.choice else {
                return false;
            };
            let [terms] = choice.options.as_slice() else {
                return false;
            };
            let [slot] = terms.slots.as_slice() else {
                return false;
            };
            step.option == Some(0)
                && step.slot == Some(0)
                && terms.picks == 1
                && slot.producer == selector
                && slot.domain == Domain::ContributedRecords
        }
        ReceiptRole::Conditional => {
            step.slot.is_none() && step.option.is_none() && grant.choice.is_none()
        }
        _ => false,
    }
}

impl GrantPart {
    /// Exact ordered coverage excludes duplicate, dangling and missing proofs.
    /// Earlier-choice-only receipts have no declaration or prerequisite proof.
    pub fn valid(&self) -> bool {
        if self.grant.steps.is_empty() || self.grant.steps.iter().any(|s| s.effects.is_empty()) {
            return false;
        }
        let mut pending = self.evidence.iter();
        for (s, step) in self.grant.steps.iter().enumerate() {
            for (e, effect) in step.effects.iter().enumerate() {
                let r = match effect {
                    Effect::Proficiency(rank) => {
                        if self.grant.rank(step, rank).is_none() {
                            return false;
                        };
                        continue;
                    }
                    Effect::Advancement(_) => continue,
                    Effect::Receive(r) => r,
                };
                let member_proof = if r.lane == ReceiptLane::Outcome && r.spell.is_some() {
                    let Some((i, j, proof)) = pending.next() else {
                        return false;
                    };
                    if (*i, *j) != (s, e) || proof.declaration.is_some() {
                        return false;
                    }
                    proof.spell.as_ref()
                } else {
                    None
                };
                if let Some(input) = &r.contributor
                    && (r.substitution.is_some()
                        || input.producer == r.target
                        || input.producer_field.is_empty()
                        || input.option.is_empty()
                        || !checked_input(member_proof, input, r, step)
                        || !checked_terms(&self.grant, step, r.role, input.selector))
                {
                    return false;
                }
                if r.lane == ReceiptLane::Outcome {
                    if r.contributor.is_none() || r.declaration.is_some() {
                        return false;
                    }
                    continue;
                }
                let Some((i, j, proof)) = pending.next() else {
                    return false;
                };
                if (*i, *j) != (s, e) {
                    return false;
                }
                let verified = match (&r.declaration, &proof.declaration) {
                    (Some(d), Some(p)) if p.captions.len() == d.choices.len() => p.verified,
                    (None, None) => false,
                    _ => return false,
                };
                if r.contributor.is_none() && (r.spell.is_some() || proof.spell.is_some()) {
                    if !proof
                        .spell
                        .as_ref()
                        .is_some_and(|p| p.valid(r, &self.grant, step))
                        || (r.declaration.is_some() && !verified)
                    {
                        return false;
                    }
                    continue;
                }
                if !verified
                    && r.lane != ReceiptLane::Scheduled
                    && r.role != ReceiptRole::DisplayOnly
                    && r.contributor.is_none()
                    && r.substitution.is_none()
                {
                    return false;
                }
            }
        }
        pending.next().is_none()
    }

    pub fn award(
        &self,
        atlas_domain::EffectAddress(part, step, effect): atlas_domain::EffectAddress,
    ) -> Option<Award> {
        let body = self.grant.steps.get(step)?;
        let Effect::Receive(receipt) = body.effects.get(effect)? else {
            return None;
        };
        let mut proof = self
            .evidence
            .iter()
            .find(|(s, e, _)| (*s, *e) == (step, effect))?
            .2
            .clone();
        if proof.spell_selection.is_some() {
            let index = body.option?;
            let terms = self.grant.choice.as_ref()?.options.get(index)?;
            proof.spell_option = Some((part, index, terms.picks, terms.distinct));
        }
        Some(Award {
            prompts: self.grant.prompts.clone(),
            receipt: *receipt.clone(),
            proof,
            condition: body.condition.clone(),
            timing: body.timing,
        })
    }
}

/// A declaration and its unique earlier choice describe the same event.
/// Distinct awards to one recipient keep separate occurrences.
pub fn attach_receipts(
    grants: &mut Vec<GrantPart>,
    mut awards: Vec<Award>,
    earlier: &[Award],
    paired: &[crate::progression::PairedAward],
) -> Result<(), &'static str> {
    let mut consumed = vec![false; earlier.len()];
    for i in 0..awards.len() {
        let same = |b: &Award| {
            b.receipt.field == awards[i].receipt.field
                && b.receipt.target == awards[i].receipt.target
                && b.receipt.occurrence == awards[i].receipt.occurrence
        };
        let mut matching = earlier.iter().enumerate().filter(|(_, b)| same(b));
        if let Some((j, b)) = matching.next() {
            if matching.next().is_some() || awards.iter().filter(|a| same(a)).count() != 1 {
                return Err("ambiguous declared contribution");
            }
            let award = &mut awards[i];
            if let Some(condition) = &b.condition {
                if award
                    .condition
                    .as_ref()
                    .is_some_and(|prior| prior != condition)
                {
                    return Err("conflicting declared contribution condition");
                }
                award.condition = Some(condition.clone());
            }
            consumed[j] = true;
            award.timing = b.timing;
            award.receipt.contributor.clone_from(&b.receipt.contributor);
            award.receipt.role = b.receipt.role;
        }
    }
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    enum Group {
        Prompt(usize),
        Written,
        RankedSpell(u8),
        SharedSpell,
        Contributed(atlas_domain::DeferredGrantScope, Option<usize>, bool),
    }
    let mut groups = BTreeMap::new();
    for award in awards.into_iter().chain(
        earlier
            .iter()
            .zip(consumed)
            .filter(|(_, used)| !*used)
            .map(|(a, _)| a.clone()),
    ) {
        let Award {
            receipt,
            timing,
            condition,
            proof,
            ..
        } = award;
        if let Some(pair) = paired.iter().find(|p| {
            p.field == receipt.field
                && p.target == receipt.target
                && p.occurrence == receipt.occurrence
        }) {
            let (i, s) = {
                let mut matches = grants.iter().enumerate().flat_map(|(part, g)| {
                    g.grant.ranks().filter_map(move |((s, _), step, p)| {
                        (step.timing == timing
                            && step.condition.is_none()
                            && p.field == pair.training_field
                            && p.producer == Some(pair.producer)
                            && p.option == Some(pair.option))
                        .then_some((part, s))
                    })
                });
                let (Some((i, s)), None) = (matches.next(), matches.next()) else {
                    return Err("paired receipt lacks a unique training step");
                };
                (i, s)
            };
            let part = &mut grants[i];
            let step = &mut part.grant.steps[s];
            step.condition = condition;
            part.evidence.push((s, step.effects.len(), proof));
            step.effects.push(Effect::Receive(Box::new(receipt)));
            part.evidence.sort_by_key(|(s, e, _)| (*s, *e));
            continue;
        }
        let spell_choice = receipt
            .spell
            .as_ref()
            .and_then(atlas_domain::SpellBenefit::choice_terms);
        let written = receipt.role == ReceiptRole::Offer && proof.spell.is_some();
        let list = matches!(
            receipt.spell,
            Some(atlas_domain::SpellBenefit::ClericList { .. })
        );
        let offer = if receipt.role == ReceiptRole::Offer && !list {
            Some(match (&receipt.contributor, &condition) {
                (Some(b), _) => (b.selector, None),
                (None, _) if written && (condition.is_none() || spell_choice.is_some()) => {
                    (None, None)
                }
                (
                    None,
                    Some(ActivationCondition::Test(GuardTest::Choice {
                        producer, option, ..
                    })),
                ) => (Some(*producer), Some(*option)),
                _ => return Err("record offer without a verified choice"),
            })
        } else {
            None
        };
        let group = match &receipt.contributor {
            Some(input) => Some(Group::Contributed(
                input.scope,
                input.selector,
                offer.is_some(),
            )),
            None if written && !list => Some(match spell_choice {
                None => Group::Written,
                Some((_, atlas_domain::SpellRank::Unspecified, _)) => Group::SharedSpell,
                Some((_, atlas_domain::SpellRank::Cantrip, _)) => Group::RankedSpell(0),
                Some((_, atlas_domain::SpellRank::Exact { rank }, _)) => Group::RankedSpell(rank),
                _ => return Err("invalid named choice rank"),
            }),
            None => offer.and_then(|(i, _)| i.map(Group::Prompt)),
        };
        let index = group.map_or(grants.len(), |disc| {
            *groups
                .entry((receipt.field.clone(), disc))
                .or_insert(grants.len())
        });
        if index == grants.len() {
            grants.push(
                Grant {
                    key: receipt.field.clone(),
                    inherited_from: None,
                    equipment: vec![],
                    prompts: vec![],
                    steps: vec![],
                    choice: offer.map(|(producer, _)| {
                        let domain = if receipt.contributor.is_some() {
                            Domain::ContributedRecords
                        } else {
                            Domain::Records(vec![])
                        };
                        let mut choice = Choice::record_slot(producer, domain);
                        if let Some((
                            _,
                            _,
                            atlas_domain::SpellAmount::Choose {
                                maximum: picks,
                                distinct,
                                ..
                            },
                        )) = spell_choice
                        {
                            choice.options[0].picks = picks;
                            choice.options[0].distinct = distinct;
                        }
                        choice
                    }),
                }
                .into(),
            );
        }
        let part = &mut grants[index];
        if receipt.contributor.is_none()
            && let Some(choice) = &mut part.grant.choice
        {
            let Domain::Records(records) = &mut choice.options[0].slots[0].domain else {
                return Err("incompatible prompt domain");
            };
            if let Some((_, Some(option))) = offer {
                if option == records.len() {
                    records.push(receipt.target.clone())
                } else if records.get(option) != Some(&receipt.target) {
                    return Err("record offer disagrees with its prompt");
                }
            } else if !records.contains(&receipt.target) {
                records.push(receipt.target.clone())
            }
        }
        if list && !written {
            return Err("spell list access requires a verified list");
        }
        if receipt.lane != ReceiptLane::Outcome || receipt.spell.is_some() {
            part.evidence.push((part.grant.steps.len(), 0, proof));
        }
        part.grant.steps.push(Step {
            timing,
            condition,
            slot: offer.map(|_| 0),
            option: offer.map(|_| 0),
            effects: vec![Effect::Receive(Box::new(receipt))],
        });
    }
    Ok(())
}
