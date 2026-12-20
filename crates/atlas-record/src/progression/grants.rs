//! One checked source decision, retained across its steps. Only projection
//! addresses depend on position. Choice definitions stay with their provider.
use super::awards::{PreparedReceipt, ReceiptRole};
use atlas_domain::{
    ActivationCondition, Advancement, DeferredGrant, OutcomeTiming, ProficiencyAlternative,
    ProficiencyBranch, ProficiencyEquipment, ProficiencyGrant, ProficiencyOutcome,
    ProficiencyReplacement, RecordKey,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Choice {
    pub options: Vec<OptionTerms>,
}

#[derive(Serialize, Deserialize)]
pub struct OptionTerms {
    pub slots: Vec<SkillSlot>,
    pub picks: u8,
    pub distinct: bool,
    pub replacement: Option<ProficiencyReplacement>,
}

/// Repeated stages reference the same checked prompt and domain. Two
/// different producer ordinals never collapse just because the skills match.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSlot {
    producer: Option<usize>,
    position: Option<u8>,
    optional: bool,
    availability: Option<ActivationCondition>,
    members: Vec<atlas_domain::SkillBinding>,
}

impl OptionTerms {
    fn bind(&mut self, rank: &mut ProficiencyOutcome) -> usize {
        let slot = SkillSlot {
            producer: rank.producer,
            position: rank.pick(),
            optional: std::mem::take(&mut rank.optional_choice),
            availability: rank.availability.take(),
            members: std::mem::take(&mut rank.members),
        };
        if let Some(index) = self.slots.iter().position(|s| s == &slot) {
            return index;
        }
        self.slots.push(slot);
        self.slots.len() - 1
    }
}

#[derive(Serialize, Deserialize)]
pub struct Grant {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equipment: Vec<ProficiencyEquipment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<usize>,
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize)]
pub struct Step {
    pub timing: OutcomeTiming,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ActivationCondition>,
    pub effects: Vec<Effect>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Effect {
    Proficiency(Box<ProficiencyOutcome>),
    Advancement(Box<Advancement>),
    Receive(Box<Receipt>),
}

#[derive(Serialize, Deserialize)]
pub struct Receipt {
    pub award: PreparedReceipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier: Option<atlas_domain::EarlierChoice>,
}

fn same_schedule(a: &Advancement, b: &Advancement) -> bool {
    use atlas_domain::ChangeOperation::AdditionalCapacity;
    match (a, b) {
        (Advancement::Capability(a), Advancement::Capability(b)) => {
            a.field == b.field
                && a.target == b.target
                && a.condition == b.condition
                && a.lifetime == b.lifetime
                && matches!(
                    (&a.operation, &b.operation),
                    (AdditionalCapacity { .. }, AdditionalCapacity { .. })
                )
        }
        (Advancement::Spell(a), Advancement::Spell(b)) => {
            a.journal.is_some()
                && a.journal == b.journal
                && a.archetype == b.archetype
                && a.mode == b.mode
                && a.tradition == b.tradition
                && a.field == b.field
        }
        _ => false,
    }
}

impl Grant {
    /// Keep a single formula or reviewed journal schedule together. The
    /// description field by itself can contain several independent benefits.
    pub fn advancements(provider: Option<u8>, changes: Vec<Advancement>) -> Vec<Self> {
        let mut groups = vec![];
        let mut remaining = changes.into_iter().peekable();
        while let Some(first) = remaining.next() {
            let mut schedule = vec![first];
            while let Some(next) = remaining.next_if(|next| same_schedule(&schedule[0], next)) {
                schedule.push(next);
            }
            schedule.sort_by_key(Advancement::level);
            let key = schedule[0].field().to_owned();
            let mut steps: Vec<Step> = Vec::new();
            for change in schedule {
                let timing = super::timing::advancement(provider, &change);
                if let Some(step) = steps.last_mut()
                    && step.timing == timing
                    && matches!(step.effects.first(), Some(Effect::Advancement(a)) if a.level() == change.level())
                {
                    step.effects.push(Effect::Advancement(Box::new(change)));
                } else {
                    steps.push(Step {
                        timing,
                        option: None,
                        slot: None,
                        condition: None,
                        effects: vec![Effect::Advancement(Box::new(change))],
                    });
                }
            }
            groups.push(Self {
                key,
                inherited_from: None,
                equipment: vec![],
                choice: None,
                steps,
            });
        }
        groups
    }

    fn single(key: String, timing: OutcomeTiming, effect: Effect) -> Self {
        Self {
            key,
            inherited_from: None,
            equipment: vec![],
            choice: None,
            steps: vec![Step {
                timing,
                slot: None,
                option: None,
                condition: None,
                effects: vec![effect],
            }],
        }
    }

    pub fn has_proficiency(&self) -> bool {
        self.steps
            .iter()
            .flat_map(|s| &s.effects)
            .any(|e| matches!(e, Effect::Proficiency(_)))
    }

    /// Lower an authored group once, preserving its alternatives even if a
    /// symbolic restriction has no finite members.
    pub fn training(group: ProficiencyGrant, choices: &mut Vec<Choice>) -> Self {
        let mut options = vec![];
        let mut steps: Vec<Step> = vec![];
        let selectable = group.alternatives.len() > 1
            || group
                .alternatives
                .iter()
                .any(|a| a.picks != 0 || a.replacement.is_some() || a.distinct);
        for (index, alternative) in group.alternatives.into_iter().enumerate() {
            let option = selectable.then_some(index);
            if selectable {
                options.push(OptionTerms {
                    slots: vec![],
                    picks: alternative.picks,
                    distinct: alternative.distinct,
                    replacement: alternative.replacement,
                });
            }
            for branch in alternative.effects {
                let mut rank = branch.effect;
                let condition = rank.activation.take();
                let slot = option.map(|i| options[i].bind(&mut rank));
                let selected = rank.option;
                let effect = Effect::Proficiency(Box::new(rank));
                if let Some(last) = steps.last_mut()
                    && last.timing == branch.timing
                    && last.condition == condition
                    && last.option == option
                    && last.slot == slot
                    && matches!(last.effects.first(),Some(Effect::Proficiency(p)) if p.option==selected)
                {
                    last.effects.push(effect);
                } else {
                    steps.push(Step {
                        timing: branch.timing,
                        option,
                        slot,
                        condition,
                        effects: vec![effect],
                    });
                }
            }
        }
        let choice = selectable.then(|| {
            let id = choices.len();
            choices.push(Choice { options });
            id
        });
        Self {
            key: group.key,
            inherited_from: group.inherited_from,
            equipment: group.equipment,
            choice,
            steps,
        }
    }

    pub fn rank(
        &self,
        choices: &[Choice],
        step: &Step,
        value: &ProficiencyOutcome,
    ) -> Option<ProficiencyBranch> {
        let mut effect = value.clone();
        // The option itself already supplies this guard on a mixed step.
        // Do not repeat it as a second prerequisite in the rank view.
        if !matches!(&step.condition,
            Some(ActivationCondition::Test(atlas_domain::GuardTest::Choice { producer, option, .. }))
            if effect.producer == Some(*producer) && effect.option == Some(*option))
        {
            effect.activation.clone_from(&step.condition);
        }
        if let Some(key) = self.choice {
            let slot = choices
                .get(key)?
                .options
                .get(step.option?)?
                .slots
                .get(step.slot?)?;
            if effect.producer != slot.producer || effect.pick() != slot.position {
                return None;
            }
            effect.availability.clone_from(&slot.availability);
            effect.optional_choice = slot.optional;
            effect.members.clone_from(&slot.members);
        } else if step.slot.is_some() || step.option.is_some() {
            return None;
        }
        Some(ProficiencyBranch {
            effect,
            timing: step.timing,
        })
    }

    /// A rank block is one view over a decision. It covers no other effects.
    pub fn proficiency(&self, choices: &[Choice]) -> Option<ProficiencyGrant> {
        let mut alternatives = match self.choice {
            Some(key) => choices
                .get(key)?
                .options
                .iter()
                .map(|a| ProficiencyAlternative {
                    picks: a.picks,
                    distinct: a.distinct,
                    replacement: a.replacement.clone(),
                    effects: vec![],
                })
                .collect(),
            None => vec![ProficiencyAlternative {
                picks: 0,
                distinct: false,
                replacement: None,
                effects: vec![],
            }],
        };
        for step in &self.steps {
            for effect in &step.effects {
                if let Effect::Proficiency(value) = effect {
                    alternatives
                        .get_mut(step.option.unwrap_or(0))?
                        .effects
                        .push(self.rank(choices, step, value)?);
                }
            }
        }
        Some(ProficiencyGrant {
            key: self.key.clone(),
            inherited_from: self.inherited_from.clone(),
            equipment: self.equipment.clone(),
            alternatives,
        })
    }
}

impl Receipt {
    pub fn reconcile(mut award: PreparedReceipt, earlier: Option<DeferredGrant>) -> Self {
        if let Some(binding) = &earlier {
            award.level = binding.timing.earliest_level;
            award.role = if binding.input.selector.is_some() {
                ReceiptRole::Offer
            } else {
                ReceiptRole::Conditional
            };
        }
        Self {
            award,
            earlier: earlier.map(|e| e.input),
        }
    }

    pub fn binding(&self, owner: &RecordKey, timing: OutcomeTiming) -> Option<DeferredGrant> {
        Some(DeferredGrant {
            provider: owner.clone(),
            field: self.award.field.clone(),
            target: self.award.target.clone(),
            timing,
            input: self.earlier.clone()?,
        })
    }

    /// Resolve a typed receipt at its parent step. Activation and timing
    /// belong to the step and are shared by the effects awarded together.
    pub fn at(&self, step: &Step) -> PreparedReceipt {
        let mut award = self.award.clone();
        award.level = step.timing.earliest_level;
        if let Some(declaration) = &mut award.terms.declaration {
            declaration.condition.clone_from(&step.condition);
        }
        award
    }
}

/// A literal declaration may corroborate a prior selection. Pair by the
/// consumer occurrence and target only when the checked binding is unique.
pub fn attach_receipts(
    grants: &mut Vec<Grant>,
    awards: Vec<PreparedReceipt>,
    bindings: &[DeferredGrant],
    paired: &[super::PairedAward],
) -> Result<(), &'static str> {
    let mut consumed = vec![false; bindings.len()];
    let mut receipts = Vec::new();
    for award in awards {
        let mut candidates = bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.field == award.field && b.target == award.target);
        let earlier = match (candidates.next(), candidates.next()) {
            (Some((i, b)), None) if !consumed[i] => {
                consumed[i] = true;
                Some(b.clone())
            }
            _ => None,
        };
        receipts.push(Receipt::reconcile(award, earlier));
    }
    for (i, b) in bindings.iter().enumerate() {
        if !consumed[i] {
            receipts.push(Receipt::reconcile(
                PreparedReceipt::earlier(b),
                Some(b.clone()),
            ));
        }
    }
    let mut earlier_groups = std::collections::BTreeMap::<_, usize>::new();
    let mut offers = std::collections::BTreeMap::<_, usize>::new();
    for mut receipt in receipts {
        let timing = if receipt.earlier.is_some() {
            OutcomeTiming {
                trigger: atlas_domain::OutcomeTrigger::Acquisition,
                earliest_level: receipt.award.level,
            }
        } else {
            receipt.award.timing()
        };
        receipt.award.level = None;
        let condition = receipt
            .award
            .terms
            .declaration
            .as_mut()
            .and_then(|d| d.condition.take());
        if let Some(pair) = paired.iter().find(|p| {
            p.target == receipt.award.target
                && p.field == receipt.award.field
                && p.occurrence == receipt.award.occurrence
        }) {
            // The prompt can also drive independent or later effects. Follow
            // the unique training occurrence checked during admission.
            let mut steps = grants.iter_mut().flat_map(|g| &mut g.steps).filter(|s| {
                s.timing == timing
                    && s.condition.is_none()
                    && s.effects.iter().any(|e| {
                        matches!(e, Effect::Proficiency(p)
                        if p.field == pair.training_field
                            && p.producer == Some(pair.producer)
                            && p.option == Some(pair.option))
                    })
            });
            let (Some(step), None) = (steps.next(), steps.next()) else {
                return Err("paired receipt lacks a unique training step");
            };
            step.condition = condition;
            step.effects.push(Effect::Receive(Box::new(receipt)));
            continue;
        }
        let key = receipt.award.field.clone();
        let previous = if let Some(b) = &receipt.earlier {
            let address = (key.clone(), b.selector, b.scope as u8);
            *earlier_groups.entry(address).or_insert(grants.len())
        } else if receipt.award.role == ReceiptRole::Offer
            && let Some(ActivationCondition::Test(atlas_domain::GuardTest::Choice {
                producer, ..
            })) = &condition
        {
            *offers
                .entry((key.clone(), *producer))
                .or_insert(grants.len())
        } else {
            grants.len()
        };
        let effect = Effect::Receive(Box::new(receipt));
        if let Some(grant) = grants.get_mut(previous) {
            grant.steps.push(Step {
                timing,
                slot: None,
                option: None,
                condition,
                effects: vec![effect],
            });
        } else {
            let mut grant = Grant::single(key, timing, effect);
            grant.steps[0].condition = condition;
            grants.push(grant);
        }
    }
    Ok(())
}
