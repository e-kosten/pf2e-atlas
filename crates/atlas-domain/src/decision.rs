//! A provider decision and its ordered effects, shared by preparation and clients.
use crate::{
    ActivationCondition, Advancement, OutcomeTiming, ProficiencyEquipment, ProficiencyOutcome,
    ProficiencyReplacement, ProficiencySubject, Receipt, RecordKey, SkillBinding, SkillPickRef,
};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EffectAddress(pub usize, pub usize, pub usize);

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prompt {
    pub producer: usize,
    pub optional: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub availability: Option<ActivationCondition>,
    pub domain: Domain,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub options: Vec<OptionTerms>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionTerms {
    pub slots: Vec<Slot>,
    pub picks: u8,
    pub distinct: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub replacement: Option<ProficiencyReplacement>,
}

/// Repeated stages reference the same checked prompt and domain. Two
/// different producer ordinals never collapse just because the skills match.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    #[cfg_attr(feature = "openapi", schema(required))]
    pub producer: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub position: Option<u8>,
    pub optional: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub availability: Option<ActivationCondition>,
    pub domain: Domain,
}

/// Named skills are identified by the effect's subject. Open skill slots
/// carry their eligible bindings. Record options preserve prompt order.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Proficiency(Vec<SkillBinding>),
    Records(Vec<RecordKey>),
    /// Membership is the ordered Receive occurrences under this slot.
    ContributedRecords,
    /// A missing entry is an unavailable or unverified source option.
    Literals(Vec<Option<Literal>>),
    KineticElement,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Literal {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub eligibility: Option<ActivationCondition>,
}

impl Slot {
    pub fn skills(&self) -> Option<&[SkillBinding]> {
        match &self.domain {
            Domain::Proficiency(members) => Some(members),
            _ => None,
        }
    }
}

impl Choice {
    pub fn record_slot(producer: Option<usize>, domain: Domain) -> Self {
        Self::one(producer, domain, None, false)
    }

    pub fn single(
        producer: usize,
        domain: Domain,
        availability: Option<ActivationCondition>,
        optional: bool,
    ) -> Self {
        Self::one(Some(producer), domain, availability, optional)
    }

    fn one(
        producer: Option<usize>,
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
                    producer,
                    position: None,
                    optional,
                    availability,
                    domain,
                }],
            }],
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub inherited_from: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equipment: Vec<ProficiencyEquipment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub choice: Option<Choice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prompts: Vec<Prompt>,
    pub steps: Vec<Step>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub timing: OutcomeTiming,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub slot: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condition: Option<ActivationCondition>,
    pub effects: Vec<Effect>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Effect {
    Proficiency(Box<ProficiencyOutcome>),
    Advancement(Box<Advancement>),
    Receive(Box<Receipt>),
}

/// One rank on a step. Each field borrows its owner, including a repeated
/// prompt's finite members. No per-member expansion is needed for display.
#[derive(Clone, Copy, Debug)]
pub struct RankRef<'a> {
    pub grant: &'a Grant,
    pub step: &'a Step,
    pub effect: &'a ProficiencyOutcome,
    pub timing: OutcomeTiming,
    pub members: &'a [SkillBinding],
    pub activation: &'a Option<ActivationCondition>,
    pub availability: &'a Option<ActivationCondition>,
    pub optional_choice: bool,
}

pub struct Training<'a> {
    pub picks: u8,
    pub distinct: bool,
    pub replacement: &'a Option<ProficiencyReplacement>,
    pub effects: Vec<RankRef<'a>>,
}

/// Context for an exact rank returned without its whole decision.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankContext {
    pub grant_key: String,
    pub alternative: usize,
    pub optional_choice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub replacement: Option<ProficiencyReplacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub availability: Option<ActivationCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub earlier_pick: Option<SkillPickRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundRank {
    pub effect: ProficiencyOutcome,
    pub context: RankContext,
    pub condition: Option<ActivationCondition>,
}

impl RankRef<'_> {
    pub fn width(&self) -> usize {
        self.effect.width(self.members)
    }

    pub fn outcomes(&self) -> impl Iterator<Item = BoundRank> + '_ {
        (0..self.width()).map(|i| self.bind(self.members.get(i)))
    }

    fn bind(&self, member: Option<&SkillBinding>) -> BoundRank {
        let mut effect = self.effect.clone();
        let mut availability = self.availability.clone();
        let mut condition = self.activation.clone();
        if let Some(member) = member {
            effect.bind_skill(member, &mut availability, &mut condition);
        }
        let alternative = self.step.option.unwrap_or_default();
        let terms = self
            .grant
            .choice
            .as_ref()
            .and_then(|c| c.options.get(alternative));
        let context = RankContext {
            grant_key: self.grant.key.clone(),
            alternative,
            optional_choice: self.optional_choice,
            replacement: terms.and_then(|t| t.replacement.clone()),
            earlier_pick: terms.and_then(|t| self.first_pick(t, &effect)),
            availability,
        };
        BoundRank {
            effect,
            context,
            condition,
        }
    }

    fn first_pick(&self, terms: &OptionTerms, rank: &ProficiencyOutcome) -> Option<SkillPickRef> {
        if !terms.distinct || terms.picks != 2 || rank.pick() != Some(2) {
            return None;
        }
        let ProficiencySubject::Skill { name } = &rank.subject else {
            return None;
        };
        // Only a unique first pick in this alternative establishes an exclusion.
        let mut prior = self.grant.ranks().filter_map(|(_, other, p)| {
            if other.option != self.step.option || p.pick() != Some(1) {
                return None;
            }
            let option = if p.subject == rank.subject {
                p.option
            } else {
                terms
                    .slots
                    .get(other.slot?)?
                    .skills()?
                    .iter()
                    .find(|m| m.name == *name)?
                    .option
            };
            Some(SkillPickRef {
                producer: p.producer?,
                option,
            })
        });
        let first = prior.next()?;
        prior.all(|r| r == first).then_some(first)
    }
}

/// Ordered receipt witnesses for one scoped input. Identical targets can
/// occur at different addresses, even within a single decision.
pub struct ContributionGroup<'a> {
    pub input: &'a crate::Contributor,
    pub members: Vec<((usize, usize), &'a Step, &'a Receipt)>,
}

impl Grant {
    pub fn contributions(&self) -> Vec<ContributionGroup<'_>> {
        let mut groups = Vec::<ContributionGroup>::new();
        for (s, step) in self.steps.iter().enumerate() {
            for (e, effect) in step.effects.iter().enumerate() {
                let Effect::Receive(receipt) = effect else {
                    continue;
                };
                let Some(input) = &receipt.contributor else {
                    continue;
                };
                let index = groups
                    .iter()
                    .position(|g| {
                        g.input.producer == input.producer
                            && g.input.scope == input.scope
                            && g.input.option == input.option
                            && g.input.selector == input.selector
                    })
                    .unwrap_or_else(|| {
                        groups.push(ContributionGroup {
                            input,
                            members: vec![],
                        });
                        groups.len() - 1
                    });
                groups[index].members.push(((s, e), step, receipt));
            }
        }
        groups
    }

    pub fn has_proficiency(&self) -> bool {
        self.steps
            .iter()
            .flat_map(|s| &s.effects)
            .any(|e| matches!(e, Effect::Proficiency(_)))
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

    pub fn rank<'a>(
        &'a self,
        step: &'a Step,
        value: &'a ProficiencyOutcome,
    ) -> Option<RankRef<'a>> {
        let slot = match (&self.choice, step.option, step.slot) {
            (Some(choice), Some(o), Some(s)) => {
                let terms = choice.options.get(o)?;
                if let Some(crate::ProficiencyDecision::Pick { position, count }) = value.decision
                    && (!terms.distinct || count != terms.picks || !(1..=count).contains(&position))
                {
                    return None;
                }
                Some(terms.slots.get(s)?)
            }
            (None, None, None) if value.pick().is_none() => None,
            _ => return None,
        };
        let (members, availability, optional_choice) = if let Some(slot) = slot {
            if value.producer != slot.producer || value.pick() != slot.position {
                return None;
            }
            (slot.skills()?, &slot.availability, slot.optional)
        } else {
            (&[][..], &None, false)
        };
        let activation = if matches!(&step.condition,
            Some(ActivationCondition::Test(crate::GuardTest::Choice { producer, option, .. }))
            if value.producer == Some(*producer) && value.option == Some(*option))
        {
            &None
        } else {
            &step.condition
        };
        Some(RankRef {
            grant: self,
            step,
            effect: value,
            timing: step.timing,
            members,
            activation,
            availability,
            optional_choice,
        })
    }

    pub fn rank_steps(&self) -> impl Iterator<Item = (usize, RankRef<'_>)> {
        self.ranks()
            .filter_map(|(_, s, p)| Some((s.option.unwrap_or(0), self.rank(s, p)?)))
    }

    pub fn rank_options(&self) -> impl ExactSizeIterator<Item = Training<'_>> {
        let terms = self.choice.as_ref().map(|c| &c.options);
        (0..terms.map_or(1, Vec::len)).map(move |i| {
            let option = terms.map(|o| &o[i]);
            Training {
                picks: option.map_or(0, |o| o.picks),
                distinct: option.is_some_and(|o| o.distinct),
                replacement: option.map_or(&None, |o| &o.replacement),
                effects: self
                    .ranks()
                    .filter(|(_, s, _)| s.option.unwrap_or(0) == i)
                    .filter_map(|(_, s, p)| self.rank(s, p))
                    .collect(),
            }
        })
    }
    /// Resolve just one member without rebuilding the other alternatives.
    pub fn rank_occurrence(
        &self,
        step: &Step,
        value: &ProficiencyOutcome,
        member: Option<usize>,
    ) -> Option<BoundRank> {
        let view = self.rank(step, value)?;
        let members = view.members;
        let rank_member = match member {
            Some(i) => Some(members.get(i)?),
            None if !members.is_empty() => return None,
            None => None,
        };
        Some(view.bind(rank_member))
    }
}
