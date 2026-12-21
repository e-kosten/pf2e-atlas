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
                if let Some(earlier) = &r.earlier
                    && (r.role != earlier.role() || r.substitution.is_some())
                {
                    return false;
                }
                if r.lane == ReceiptLane::Outcome {
                    if r.earlier.is_none() || r.declaration.is_some() {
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
                if !verified
                    && r.lane != ReceiptLane::Scheduled
                    && r.role != ReceiptRole::DisplayOnly
                    && r.earlier.is_none()
                    && r.substitution.is_none()
                {
                    return false;
                }
            }
        }
        pending.next().is_none()
    }

    pub fn award(&self, step: usize, effect: usize) -> Option<Award> {
        let body = self.grant.steps.get(step)?;
        let Effect::Receive(receipt) = body.effects.get(effect)? else {
            return None;
        };
        let proof = self
            .evidence
            .iter()
            .find(|(s, e, _)| (*s, *e) == (step, effect))?
            .2
            .clone();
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
    for award in &mut awards {
        let mut matching = earlier.iter().enumerate().filter(|(_, b)| {
            b.receipt.field == award.receipt.field && b.receipt.target == award.receipt.target
        });
        if let (Some((i, b)), None) = (matching.next(), matching.next())
            && !consumed[i]
        {
            consumed[i] = true;
            award.timing = b.timing;
            award.receipt.earlier.clone_from(&b.receipt.earlier);
            award.receipt.role = b.receipt.role;
        }
    }
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    enum Group {
        Prompt(usize),
        Earlier(atlas_domain::DeferredGrantScope),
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
        let offer = if receipt.role == ReceiptRole::Offer {
            Some(match (&receipt.earlier, &condition) {
                (Some(b), _) => (b.selector.ok_or("missing earlier selection")?, None),
                (
                    None,
                    Some(ActivationCondition::Test(GuardTest::Choice {
                        producer, option, ..
                    })),
                ) => (*producer, Some(*option)),
                _ => return Err("record offer without a verified choice"),
            })
        } else {
            None
        };
        let group = offer
            .map(|(i, _)| Group::Prompt(i))
            .or_else(|| receipt.earlier.as_ref().map(|b| Group::Earlier(b.scope)));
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
                        Choice::single(producer, Domain::Records(vec![]), None, false)
                    }),
                }
                .into(),
            );
        }
        let part = &mut grants[index];
        if let Some(choice) = &mut part.grant.choice {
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
        if receipt.lane != ReceiptLane::Outcome {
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
