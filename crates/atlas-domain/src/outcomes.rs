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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub with_replacement: Option<Box<FeatSubstitution>>,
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
    pub eligibility: Option<ActivationCondition>,

    #[cfg_attr(feature = "openapi", schema(required))]
    pub decision: Option<ProficiencyDecision>,
    /// Qualifications from the cited source that the player or GM evaluates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restrictions: Vec<String>,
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
            eligibility: None,

            decision: None,
            restrictions: vec![],
            with_replacement: None,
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

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct SkillBinding {
    pub name: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub option: Option<usize>,
}

impl SkillBinding {
    fn subject(&self) -> ProficiencySubject {
        ProficiencySubject::Skill {
            name: self.name.clone(),
        }
    }
}

impl ProficiencyOutcome {
    pub fn width(&self, members: &[SkillBinding]) -> usize {
        if matches!(self.subject, ProficiencySubject::RestrictedLore { .. }) {
            0
        } else {
            members.len().max(1)
        }
    }

    pub fn subjects<'a>(
        &'a self,
        members: &'a [SkillBinding],
    ) -> impl Iterator<Item = (ProficiencySubject, Option<usize>)> + 'a {
        (0..self.width(members)).map(|index| match members.get(index) {
            Some(m) => (m.subject(), m.option),
            None => (self.subject.clone(), self.option),
        })
    }

    fn visit_guards(
        &mut self,
        availability: &mut Option<ActivationCondition>,
        condition: &mut Option<ActivationCondition>,
        mut visit: impl FnMut(&mut ActivationCondition),
    ) {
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
        for c in [availability, &mut self.eligibility, condition]
            .into_iter()
            .flatten()
        {
            walk(c, &mut visit)
        }
    }

    pub(crate) fn bind_skill(
        &mut self,
        member: &SkillBinding,
        availability: &mut Option<ActivationCondition>,
        condition: &mut Option<ActivationCondition>,
    ) {
        self.subject = member.subject();
        self.option = member.option;
        let selected = self.subject.clone();
        self.visit_guards(availability, condition, |c| match c {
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
