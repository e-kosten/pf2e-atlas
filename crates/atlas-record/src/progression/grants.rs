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
    pub slots: Vec<Slot>,
    pub picks: u8,
    pub distinct: bool,
    pub replacement: Option<ProficiencyReplacement>,
}

/// Repeated stages reference the same checked prompt and domain. Two
/// different producer ordinals never collapse just because the skills match.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub producer: Option<usize>,
    position: Option<u8>,
    optional: bool,
    availability: Option<ActivationCondition>,
    pub domain: Domain,
}

/// Named skills are identified by the effect's subject. Open skill slots
/// carry their eligible bindings. Record options preserve prompt order.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Proficiency(Vec<atlas_domain::SkillBinding>),
    Records(Vec<RecordKey>),
    /// A missing entry is an unavailable or unverified source option.
    Literals(Vec<Option<Literal>>),
    KineticElement,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct Literal {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eligibility: Option<ActivationCondition>,
}

impl Slot {
    fn skills(&self) -> Option<&[atlas_domain::SkillBinding]> {
        match &self.domain {
            Domain::Proficiency(members) => Some(members),
            _ => None,
        }
    }
}

impl Choice {
    fn single(
        producer: usize,
        domain: Domain,
        availability: Option<ActivationCondition>,
        optional: bool,
    ) -> Self {
        Self {
            options: vec![OptionTerms {
                picks: 1,
                distinct: false,
                replacement: None,
                slots: vec![Slot {
                    producer: Some(producer),
                    position: None,
                    optional,
                    availability,
                    domain,
                }],
            }],
        }
    }
}

impl OptionTerms {
    fn bind(&mut self, rank: &mut ProficiencyOutcome) -> usize {
        let slot = Slot {
            producer: rank.producer,
            position: rank.pick(),
            optional: std::mem::take(&mut rank.optional_choice),
            availability: rank.availability.take(),
            domain: Domain::Proficiency(std::mem::take(&mut rank.members)),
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
            for mut change in schedule {
                let timing = super::timing::advancement(provider, &change);
                let condition = match &mut change {
                    Advancement::Capability(c) => c.condition.take().map(|test| {
                        ActivationCondition::Test(atlas_domain::GuardTest::Capability { test })
                    }),
                    Advancement::Spell(_) => None,
                };
                if let Some(step) = steps.last_mut()
                    && step.timing == timing
                    && step.condition == condition
                    && matches!(step.effects.first(), Some(Effect::Advancement(a)) if a.level() == change.level())
                {
                    step.effects.push(Effect::Advancement(Box::new(change)));
                } else {
                    steps.push(Step {
                        timing,
                        option: None,
                        slot: None,
                        condition,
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

    pub fn rank<'a>(
        &self,
        choices: &'a [Choice],
        step: &Step,
        value: &'a ProficiencyOutcome,
    ) -> Option<(ProficiencyOutcome, &'a [atlas_domain::SkillBinding])> {
        let mut effect = value.clone();
        // The option itself already supplies this guard on a mixed step.
        // Do not repeat it as a second prerequisite in the rank view.
        if !matches!(&step.condition,
            Some(ActivationCondition::Test(atlas_domain::GuardTest::Choice { producer, option, .. }))
            if effect.producer == Some(*producer) && effect.option == Some(*option))
        {
            effect.activation.clone_from(&step.condition);
        }
        let members = if let Some(key) = self.choice {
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
            slot.skills()?
        } else if step.slot.is_some() || step.option.is_some() {
            return None;
        } else {
            &value.members
        };
        Some((effect, members))
    }

    /// Generation-local addresses in the same order as the prepared effects.
    pub fn ranks(&self) -> impl Iterator<Item = ((usize, usize), &Step, &ProficiencyOutcome)> {
        self.steps.iter().enumerate().flat_map(|(s, step)| {
            step.effects
                .iter()
                .enumerate()
                .filter_map(move |(e, effect)| match effect {
                    Effect::Proficiency(p) => Some(((s, e), step, p.as_ref())),
                    _ => None,
                })
        })
    }

    /// Resolve just one member without rebuilding the other alternatives.
    pub fn rank_occurrence(
        &self,
        choices: &[Choice],
        step: &Step,
        value: &ProficiencyOutcome,
        member: Option<usize>,
    ) -> Option<ProficiencyOutcome> {
        let (mut rank, members) = self.rank(choices, step, value)?;
        match member {
            Some(i) => rank.bind_skill(members.get(i)?),
            None if !members.is_empty() => return None,
            None => {}
        }
        rank.grant_key = Some(self.key.clone());
        rank.alternative = Some(step.option.unwrap_or_default());
        let Some(key) = self.choice else {
            return Some(rank);
        };
        let terms = choices.get(key)?.options.get(step.option?)?;
        rank.replacement.clone_from(&terms.replacement);
        if !terms.distinct || terms.picks != 2 || rank.pick() != Some(2) {
            return Some(rank);
        }
        let atlas_domain::ProficiencySubject::Skill { name } = &rank.subject else {
            return Some(rank);
        };
        // Only a unique first pick in this alternative establishes an exclusion.
        let mut prior = self.ranks().filter_map(|(_, other, p)| {
            if other.option != step.option || p.pick() != Some(1) {
                return None;
            }
            let option = if p.subject == rank.subject {
                p.option
            } else {
                let members = terms.slots.get(other.slot?)?.skills()?;
                members.iter().find(|m| m.name == *name)?.option
            };
            Some(atlas_domain::SkillPickRef {
                producer: p.producer?,
                option,
            })
        });
        if let Some(first) = prior.next()
            && prior.all(|r| r == first)
        {
            rank.earlier_pick = Some(first);
        }
        Some(rank)
    }

    /// Rank-bearing alternatives for creation and provider presentation.
    /// Record and capability effects stay in their own lanes.
    pub fn rank_alternatives(&self, choices: &[Choice]) -> Option<Vec<ProficiencyAlternative>> {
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
        for (_, step, value) in self.ranks() {
            let (mut effect, members) = self.rank(choices, step, value)?;
            members.clone_into(&mut effect.members);
            alternatives
                .get_mut(step.option.unwrap_or(0))?
                .effects
                .push(ProficiencyBranch {
                    effect,
                    timing: step.timing,
                });
        }
        (!alternatives.is_empty()).then_some(alternatives)
    }
}

impl Step {
    /// An individual outcome carries its parent step's condition even
    /// when consumed outside the full provider block.
    pub fn advancement(&self, value: &Advancement) -> Option<Advancement> {
        let mut result = value.clone();
        if let Some(condition) = &self.condition {
            let (
                Advancement::Capability(c),
                ActivationCondition::Test(atlas_domain::GuardTest::Capability { test }),
            ) = (&mut result, condition)
            else {
                return None;
            };
            c.condition = Some(test.clone());
        }
        Some(result)
    }
}

impl Receipt {
    fn from_binding(binding: &DeferredGrant, declaration: Option<PreparedReceipt>) -> Self {
        let role = if binding.input.selector.is_some() {
            ReceiptRole::Offer
        } else {
            ReceiptRole::Conditional
        };
        let mut award = declaration.unwrap_or_else(|| PreparedReceipt {
            target: binding.target.clone(),
            field: binding.field.clone(),
            occurrence: None,
            supporting: vec![],
            level: None,
            lane: super::awards::ReceiptLane::Outcome,
            role,
            terms: Default::default(),
        });
        award.role = role;
        Self {
            award,
            earlier: Some(binding.input.clone()),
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
    rules: &super::RuleInputs<'_>,
    grants: &mut Vec<Grant>,
    choices: &mut Vec<Choice>,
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
        let entry = match (candidates.next(), candidates.next()) {
            (Some((i, b)), None) if !consumed[i] => {
                consumed[i] = true;
                (b.timing, Receipt::from_binding(b, Some(award)))
            }
            _ => (
                award.timing(),
                Receipt {
                    award,
                    earlier: None,
                },
            ),
        };
        receipts.push(entry);
    }
    for (i, b) in bindings.iter().enumerate() {
        if !consumed[i] {
            receipts.push((b.timing, Receipt::from_binding(b, None)));
        }
    }
    let mut earlier_groups = std::collections::BTreeMap::<_, usize>::new();
    let mut offer_groups = std::collections::BTreeMap::new();
    let mut offers = std::collections::BTreeMap::<_, usize>::new();
    for (timing, mut receipt) in receipts {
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
        let (previous, choice) = if receipt.award.role == ReceiptRole::Offer {
            let (producer, option) = match (&receipt.earlier, &condition) {
                (Some(b), _) => (b.selector.ok_or("missing earlier selection")?, None),
                (
                    None,
                    Some(ActivationCondition::Test(atlas_domain::GuardTest::Choice {
                        producer,
                        option,
                        ..
                    })),
                ) => (*producer, Some(*option)),
                _ => return Err("record offer without a verified choice"),
            };
            let choice = *offers.entry(producer).or_insert_with(|| {
                choices.push(Choice::single(
                    producer,
                    Domain::Records(vec![]),
                    None,
                    false,
                ));
                choices.len() - 1
            });
            let Domain::Records(records) = &mut choices[choice].options[0].slots[0].domain else {
                return Err("incompatible prompt domain");
            };
            // Earlier contributions are a pool. A direct prompt also has
            // authored positions, which must match the checked targets.
            if let Some(index) = option {
                if index == records.len() {
                    records.push(receipt.award.target.clone());
                } else if records.get(index) != Some(&receipt.award.target) {
                    return Err("record offer disagrees with its prompt");
                }
            } else if !records.contains(&receipt.award.target) {
                records.push(receipt.award.target.clone());
            }
            let group = *offer_groups
                .entry((key.clone(), choice))
                .or_insert(grants.len());
            (group, Some(choice))
        } else if let Some(b) = &receipt.earlier {
            (
                *earlier_groups
                    .entry((key.clone(), b.scope as u8))
                    .or_insert(grants.len()),
                None,
            )
        } else {
            (grants.len(), None)
        };
        let step = Step {
            timing,
            option: choice.map(|_| 0),
            slot: choice.map(|_| 0),
            condition,
            effects: vec![Effect::Receive(Box::new(receipt))],
        };
        if let Some(grant) = grants.get_mut(previous) {
            grant.steps.push(step);
        } else {
            grants.push(Grant {
                key,
                choice,
                steps: vec![step],
                inherited_from: None,
                equipment: vec![],
            });
        }
    }
    referenced_choices(rules, grants, choices);
    Ok(())
}

/// A condition can depend on several selections. Keep those decisions on
/// the provider even when none is the slot that directly supplies the award.
fn referenced_choices(rules: &super::RuleInputs<'_>, grants: &[Grant], choices: &mut Vec<Choice>) {
    use atlas_domain::GrantChoice;
    let mut known = choices
        .iter()
        .flat_map(|c| &c.options)
        .flat_map(|o| &o.slots)
        .filter_map(|slot| slot.producer)
        .collect::<std::collections::BTreeSet<_>>();
    for step in grants.iter().flat_map(|g| &g.steps) {
        if let Some(condition) = &step.condition {
            super::grant_predicate::selections(condition, &mut |producer, _, parent| {
                if known.insert(producer) {
                    let values = literal_domain(rules, producer).unwrap_or_default();
                    let optional = matches!(rules.slots[producer].as_ref(),
                        Some(atlas_foundry_model::RuleSource::ChoiceSet(c)) if c.allow_no_selection.as_value()==Some(&true));
                    choices.push(Choice::single(
                        producer,
                        Domain::Literals(values),
                        parent.cloned(),
                        optional,
                    ));
                }
            });
        }
        for effect in &step.effects {
            let Effect::Receive(receipt) = effect else {
                continue;
            };
            let Some(declaration) = &receipt.award.terms.declaration else {
                continue;
            };
            for selection in &declaration.choices {
                match &selection.output {
                    GrantChoice::FromChoice {
                        producer, values, ..
                    } if known.insert(*producer) => choices.push(Choice::single(
                        *producer,
                        Domain::Literals(literal_domain(rules, *producer).unwrap_or_else(|| {
                            values
                                .iter()
                                .cloned()
                                .map(|value| {
                                    Some(Literal {
                                        value,
                                        eligibility: None,
                                    })
                                })
                                .collect()
                        })),
                        None,
                        false,
                    )),
                    GrantChoice::KineticElement { producer, .. } if known.insert(*producer) => {
                        choices.push(Choice::single(
                            *producer,
                            Domain::KineticElement,
                            step.condition.clone(),
                            false,
                        ))
                    }
                    _ => (),
                }
            }
        }
    }
}

fn literal_domain(rules: &super::RuleInputs<'_>, producer: usize) -> Option<Vec<Option<Literal>>> {
    Some(
        rules
            .literal_options(producer)?
            .iter()
            .map(|entry| rules.checked_literal(entry))
            .collect(),
    )
}
