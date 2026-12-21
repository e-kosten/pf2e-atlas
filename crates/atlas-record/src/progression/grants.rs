//! Assign each admitted prompt once, after all uses of this provider are known.
use super::{RuleInputs, awards::GrantPart, grant_predicate::selections};
use atlas_domain::{ActivationCondition, Domain, Effect, GrantChoice, Prompt};
use atlas_foundry_model::RuleSource;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Uses {
    parts: BTreeSet<usize>,
    availability: Option<ActivationCondition>,
    slot: bool,
    kinetic: bool,
}

impl Uses {
    fn include(&mut self, part: usize, parent: Option<&ActivationCondition>) {
        self.parts.insert(part);
        if self.availability.is_none() {
            self.availability = parent.cloned();
        }
    }
}

/// Arguments use the source prompt's checked tokens. A training slot may
/// name only the subset of options eligible for its particular effect.
pub fn collect_prompts(rules: &RuleInputs<'_>, grants: &mut [GrantPart]) -> Vec<Prompt> {
    let mut uses = BTreeMap::<usize, Uses>::new();
    for (i, part) in grants.iter().enumerate() {
        let grant = &part.grant;
        let guard = |condition: &ActivationCondition, uses: &mut BTreeMap<usize, Uses>| {
            selections(condition, &mut |id, _, parent| {
                uses.entry(id).or_default().include(i, parent)
            })
        };
        for slot in grant
            .choice
            .iter()
            .flat_map(|c| &c.options)
            .flat_map(|a| &a.slots)
        {
            if let Some(id) = slot.producer {
                let usage = uses.entry(id).or_default();
                usage.slot = true;
                usage.include(i, slot.availability.as_ref());
            }
            if let Some(c) = &slot.availability {
                guard(c, &mut uses);
            }
        }
        for step in &grant.steps {
            if let Some(c) = &step.condition {
                guard(c, &mut uses);
            }
            for effect in &step.effects {
                match effect {
                    Effect::Proficiency(p) => {
                        if let Some(c) = &p.eligibility {
                            guard(c, &mut uses);
                        }
                    }
                    Effect::Receive(receipt) => {
                        for value in receipt.declaration.iter().flat_map(|d| &d.choices) {
                            match value {
                                GrantChoice::FromChoice { producer, .. } => {
                                    uses.entry(*producer).or_default().include(i, None)
                                }
                                GrantChoice::KineticElement { producer, .. } => {
                                    // Admission proved that the two predicates agree.
                                    let usage = uses.entry(*producer).or_default();
                                    usage.kinetic = true;
                                    usage.include(i, step.condition.as_ref());
                                }
                                _ => {}
                            }
                        }
                    }
                    Effect::Advancement(_) => {}
                }
            }
        }
    }
    let mut shared = vec![];
    for (
        producer,
        Uses {
            parts,
            availability,
            slot,
            kinetic,
        },
    ) in uses
    {
        if parts.len() == 1 && slot {
            continue;
        }
        let Some(RuleSource::ChoiceSet(source)) =
            rules.slots.get(producer).and_then(Option::as_ref)
        else {
            continue;
        };
        let domain = if kinetic {
            Domain::KineticElement
        } else if let Some(options) = rules.literal_options(producer) {
            Domain::Literals(options.to_vec())
        } else {
            continue;
        };
        let prompt = Prompt {
            producer,
            domain,
            availability,
            optional: source.allow_no_selection.as_value() == Some(&true),
        };
        if parts.len() == 1 {
            grants[*parts.first().expect("one grant")]
                .grant
                .prompts
                .push(prompt)
        } else {
            for index in parts {
                grants[index].shared.push(producer);
            }
            shared.push(prompt);
        }
    }
    shared
}
