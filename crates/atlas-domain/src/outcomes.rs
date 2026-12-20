//! Checked proficiency opportunities and the conditions on each source occurrence.
use crate::GuardTest;
use crate::{
    ActivationCondition, GrantLifetime, ProficiencyChange, ProficiencyRank, ProficiencyState,
    ProficiencySubject,
};
use serde::{Deserialize, Serialize};
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeSelection {
    Fixed,
    Automatic,
    Named,
    Open,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeDuration {
    Permanent,
    Temporary,
    Unknown,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ProficiencyDecision {
    /// The selected option determines the proficiency, rather than naming it.
    OptionLabel {
        token: String,
        #[cfg_attr(feature = "openapi", schema(required))]
        tradition: Option<String>,
    },
    GameMaster,
    LoreAlternative {
        restriction: String,
    },
    /// Distinct picks. Repeated stages with the same position refer to the same pick.
    Pick {
        position: u8,
        count: u8,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyGate {
    pub label: String,
    pub selector: String,
    pub feature: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyStage {
    /// Earlier selections required for this same choice.
    pub requires: Vec<ProficiencyGate>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub selector_level: Option<u8>,
    pub label: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub feature: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub selector: Option<String>,
}

/// One acquisition alternative. The replacement feat and the training
/// carrying this identity are awarded together. The condition is source text,
/// not a predicate over a character.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FeatSubstitution {
    pub original: crate::RecordKey,
    pub replacement: crate::RecordKey,
    pub condition: String,
}

/// An earlier choice that can select this same skill. Its domain can
/// have a different order or contain a different subset of skills.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillPickRef {
    pub producer: usize,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub option: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyOutcome {
    /// Declining this source prompt is a valid alternative.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub optional_choice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub earlier_pick: Option<SkillPickRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub with_replacement: Option<Box<FeatSubstitution>>,
    /// Present on the unbound branch, never on an individual lookup result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<SkillBinding>,
    /// A concrete occurrence identifies its alternative within the grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub alternative: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub replacement: Option<ProficiencyReplacement>,
    pub field: String,
    pub subject: ProficiencySubject,
    pub rank: ProficiencyRank,
    pub change: ProficiencyChange,
    /// Threshold of this stage. The provider's own level is independent.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    pub selection: OutcomeSelection,
    pub lifetime: GrantLifetime,
    /// Rule ordinal and option ordinal within this provider. Configured skills use
    /// STANDARD_SKILLS order, independent of the character's current eligibility.
    #[cfg_attr(feature = "openapi", schema(required))]
    pub producer: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub option: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub availability: Option<ActivationCondition>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub eligibility: Option<ActivationCondition>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub activation: Option<ActivationCondition>,

    #[cfg_attr(feature = "openapi", schema(required))]
    pub decision: Option<ProficiencyDecision>,
    /// Qualifications from the cited source that the player or GM evaluates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restrictions: Vec<String>,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant_key: Option<String>,
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<ProficiencyStage>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub written: Option<String>,
}

impl ProficiencyOutcome {
    pub fn increase_from(&self) -> Option<ProficiencyState> {
        (self.change == ProficiencyChange::IncreaseOne).then(|| self.rank.preceding())
    }
    pub fn pick(&self) -> Option<u8> {
        match self.decision {
            Some(ProficiencyDecision::Pick { position, .. }) => Some(position),
            _ => None,
        }
    }

    pub fn fixed(field: String, subject: ProficiencySubject, rank: ProficiencyRank) -> Self {
        Self {
            field,
            subject,
            rank,
            change: ProficiencyChange::GrantMinimum,
            level: None,
            selection: OutcomeSelection::Fixed,
            lifetime: GrantLifetime::Permanent,
            producer: None,
            option: None,
            availability: None,
            eligibility: None,
            activation: None,

            decision: None,
            restrictions: vec![],
            grant_key: None,
            members: Vec::new(),
            alternative: None,
            optional_choice: false,
            earlier_pick: None,
            with_replacement: None,
            replacement: None,
            stage: None,
            written: None,
        }
    }
}

/// Trigger and first supported level are independent of choice and duration.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeTrigger {
    Acquisition,
    Level,
    DailyPreparations,
    Event,
    Unknown,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutcomeTiming {
    pub trigger: OutcomeTrigger,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub earliest_level: Option<u8>,
}

impl ActivationCondition {
    // A selected alternative already establishes an OR containing that exact
    // choice. Other guards and conjunctions still need their own explanation.
    pub fn implied_by(&self, outcome: &ProficiencyOutcome) -> bool {
        match self {
            ActivationCondition::Test(GuardTest::Choice {
                producer, option, ..
            }) => Some(*producer) == outcome.producer && Some(*option) == outcome.option,
            Self::Any(parts) => parts.iter().any(|part| part.implied_by(outcome)),
            _ => false,
        }
    }
}

/// A specific item covered by a grant without awarding proficiency in its entire category.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyEquipment {
    pub record: crate::RecordKey,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub eligibility: Option<ActivationCondition>,
}

/// One source decision. Each alternative describes the awards taken together.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyGrant {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equipment: Vec<ProficiencyEquipment>,
    pub key: String,
    /// The verified source of this decision’s inherited rank schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub inherited_from: Option<crate::RecordKey>,
    pub alternatives: Vec<ProficiencyAlternative>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyAlternative {
    pub picks: u8,
    pub distinct: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub replacement: Option<ProficiencyReplacement>,
    pub effects: Vec<ProficiencyBranch>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyReplacement {
    pub scope: ReplacementScope,
    pub subjects: Vec<ProficiencySubject>,
    pub condition: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementScope {
    /// All picks in this option replace the original selection together.
    Whole,
    /// Replace only the affected award, preserving independent siblings.
    Affected,
}

impl ProficiencyGrant {
    /// All consumers use the same branch order for generation-local ordinals.
    pub fn branches(&self) -> impl Iterator<Item = (usize, &ProficiencyBranch)> {
        self.alternatives
            .iter()
            .enumerate()
            .flat_map(|(i, a)| a.effects.iter().map(move |b| (i, b)))
    }

    pub fn occurrence(
        &self,
        alternative: usize,
        mut effect: ProficiencyOutcome,
    ) -> ProficiencyOutcome {
        effect.grant_key = Some(self.key.clone());
        effect.alternative = Some(alternative);
        let choice = &self.alternatives[alternative];
        if choice.distinct && choice.picks == 2 {
            effect.identify_first_pick(choice.effects.iter().map(|b| &b.effect));
        }
        effect
            .replacement
            .clone_from(&self.alternatives[alternative].replacement);
        effect
    }
}

/// The selected skill in an open branch is represented by AnySkill, including
/// in its prior-rank predicates. Only the verified members can bind that slot.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ProficiencyBranch {
    pub effect: ProficiencyOutcome,
    pub timing: OutcomeTiming,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct SkillBinding {
    pub name: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub option: Option<usize>,
}

impl ProficiencyBranch {
    pub fn width(&self) -> usize {
        if matches!(
            self.effect.subject,
            ProficiencySubject::RestrictedLore { .. }
        ) {
            0
        } else {
            self.effect.members.len().max(1)
        }
    }

    /// Bind only the members admitted for this branch.
    pub fn outcomes(&self) -> impl Iterator<Item = ProficiencyOutcome> + '_ {
        (0..self.width()).filter_map(|i| self.at(i))
    }

    pub fn at(&self, index: usize) -> Option<ProficiencyOutcome> {
        if index >= self.width() {
            return None;
        }
        let mut row = self.effect.clone();
        if let Some(member) = self.effect.members.get(index) {
            row.members.clear();
            row.bind_skill(member);
        }
        Some(row)
    }
}
impl ProficiencyOutcome {
    pub fn identify_first_pick<'a>(
        &mut self,
        effects: impl Iterator<Item = &'a ProficiencyOutcome>,
    ) {
        if self.pick() != Some(2) {
            return;
        }
        let ProficiencySubject::Skill { name } = &self.subject else {
            return;
        };
        let mut refs = effects.filter(|p| p.pick() == Some(1)).filter_map(|p| {
            let option = if p.subject == self.subject {
                p.option
            } else {
                p.members.iter().find(|m| m.name == *name)?.option
            };
            Some(SkillPickRef {
                producer: p.producer?,
                option,
            })
        });
        if let Some(first) = refs.next()
            && refs.all(|r| r == first)
        {
            self.earlier_pick = Some(first);
        }
    }

    fn visit_guards(&mut self, mut visit: impl FnMut(&mut ActivationCondition)) {
        fn walk(c: &mut ActivationCondition, visit: &mut impl FnMut(&mut ActivationCondition)) {
            visit(c);
            match c {
                ActivationCondition::All(terms) | ActivationCondition::Any(terms) => {
                    for term in terms {
                        walk(term, visit)
                    }
                }
                ActivationCondition::Not(inner) => walk(inner, visit),
                _ => {}
            }
        }
        for c in [
            &mut self.availability,
            &mut self.eligibility,
            &mut self.activation,
        ]
        .into_iter()
        .flatten()
        {
            walk(c, &mut visit)
        }
    }

    fn bind_skill(&mut self, member: &SkillBinding) {
        self.subject = ProficiencySubject::Skill {
            name: member.name.clone(),
        };
        self.option = member.option;
        let selected = self.subject.clone();
        self.visit_guards(|c| match c {
            ActivationCondition::Test(GuardTest::PriorRank { subject, .. })
                if matches!(
                    &*subject,
                    ProficiencySubject::SkillGroup {
                        group: crate::SkillGroup::AnySkill
                    }
                ) =>
            {
                *subject = selected.clone()
            }
            ActivationCondition::Test(GuardTest::DifferentPick { producer })
                if let Some(option) = member.option =>
            {
                *c = ActivationCondition::Not(Box::new(ActivationCondition::Test(
                    GuardTest::Choice {
                        producer: *producer,
                        option,
                        value: member.name.to_ascii_lowercase(),
                        label: None,
                        label_token: None,
                        parent: None,
                    },
                )));
            }
            _ => {}
        });
    }
}
