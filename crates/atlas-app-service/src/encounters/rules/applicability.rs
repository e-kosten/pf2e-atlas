//! Picker and mutation applicability share this policy.
use super::super::conditions::ModeledCondition;
use atlas_app_model::{EncounterConditionApplicabilityView, EncounterConditionEligibilityView};
use atlas_local_state::{EncounterParticipant, ParticipantKind};

#[derive(Debug, Clone, PartialEq)]
pub(in crate::encounters) struct ConditionImmunity {
    pub slug: String,
    pub coverage: ImmunityCoverage,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::encounters) enum ImmunityCoverage {
    Unconditional,
    Conditional,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::encounters) struct ConditionImmunityFacts {
    pub entries: Vec<ConditionImmunity>,
    pub authored_complete: bool,
    pub uncertain_types: Vec<&'static str>,
    pub(super) hazard_sickened: Option<ConditionImmunityState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConditionImmunityState {
    Immune,
    Conditional,
    Unknown,
    Available,
}

pub(super) fn condition_immunity(
    facts: &ConditionImmunityFacts,
    slug: &str,
) -> ConditionImmunityState {
    if slug == "sickened"
        && let Some(state) = facts.hazard_sickened
    {
        return state;
    }
    if facts.entries.iter().any(|immunity| {
        immunity.slug == slug && immunity.coverage == ImmunityCoverage::Unconditional
    }) {
        ConditionImmunityState::Immune
    } else if facts.entries.iter().any(|immunity| immunity.slug == slug) {
        ConditionImmunityState::Conditional
    } else if !facts.authored_complete || facts.uncertain_types.contains(&slug) {
        ConditionImmunityState::Unknown
    } else {
        ConditionImmunityState::Available
    }
}
impl From<Vec<ConditionImmunity>> for ConditionImmunityFacts {
    fn from(entries: Vec<ConditionImmunity>) -> Self {
        Self {
            entries,
            authored_complete: true,
            uncertain_types: vec![],
            hazard_sickened: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(in crate::encounters) struct ConditionApplicabilityFacts {
    pub immunities: ConditionImmunityFacts,
    pub broken_threshold: Option<serde_json::Number>,
    pub broken_threshold_known_absent: bool,
}

pub(in crate::encounters) fn condition_applicability(
    condition: ModeledCondition,
    participant: &EncounterParticipant,
    facts: &ConditionApplicabilityFacts,
    sources: &super::source_conditions::SourceConditions,
) -> Option<EncounterConditionEligibilityView> {
    let slug = condition.rule.definition().slug;
    let kind = match participant.participant_kind {
        ParticipantKind::InitiativeEntry => return None,
        ParticipantKind::Hazard => EncounterConditionApplicabilityView::Hazard,
        ParticipantKind::Creature | ParticipantKind::Pc => {
            EncounterConditionApplicabilityView::Creature
        }
    };
    if !condition.applies_to.contains(&kind) {
        return None;
    }
    if kind == EncounterConditionApplicabilityView::Hazard && slug == "sickened" {
        return Some(match facts.immunities.hazard_sickened {
            Some(ConditionImmunityState::Available) => EncounterConditionEligibilityView::Available,
            Some(ConditionImmunityState::Immune) => EncounterConditionEligibilityView::Immune {
                reason: "This hazard is immune to Sickened.".into(),
            },
            _ => EncounterConditionEligibilityView::Immune {
                reason: "Hazards are immune to Sickened by default. Confirm any exception before applying it.".into(),
            },
        });
    }
    if slug == "broken" {
        let petrified = super::causes::condition_causes(participant, None, sources)
            .known_presence(super::super::conditions::ConditionRule::Petrified);
        if facts.broken_threshold_known_absent || matches!(petrified, Ok(true)) {
            return Some(EncounterConditionEligibilityView::Immune {
                reason: "No Broken Threshold; this object cannot become broken.".into(),
            });
        }
        if let Err(error) = petrified {
            return Some(EncounterConditionEligibilityView::NeedsContext {
                reason: error.into_app_error().message,
            });
        }
    }
    if slug == "broken" && facts.broken_threshold.is_none() {
        return Some(EncounterConditionEligibilityView::NeedsContext {
            reason: "Broken Threshold is unavailable.".into(),
        });
    }
    Some(match condition_immunity(&facts.immunities, slug) {
        ConditionImmunityState::Immune => EncounterConditionEligibilityView::Immune {
            reason: format!("Immune to {}.", condition.name.to_ascii_lowercase()),
        },
        ConditionImmunityState::Conditional => EncounterConditionEligibilityView::NeedsContext {
            reason: "Confirm whether the condition immunity's exceptions apply.".into(),
        },
        ConditionImmunityState::Unknown => EncounterConditionEligibilityView::NeedsContext {
            reason: "Condition immunities are unavailable.".into(),
        },
        ConditionImmunityState::Available => EncounterConditionEligibilityView::Available,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconditional_immunity_proves_ineligibility_despite_a_conditional_duplicate() {
        let condition = crate::encounters::conditions::modeled_condition_by_rule(
            crate::encounters::conditions::ConditionRule::Prone,
        )
        .unwrap();
        let facts = ConditionApplicabilityFacts {
            immunities: vec![
                ConditionImmunity {
                    slug: "prone".into(),
                    coverage: ImmunityCoverage::Conditional,
                },
                ConditionImmunity {
                    slug: "prone".into(),
                    coverage: ImmunityCoverage::Unconditional,
                },
            ]
            .into(),
            ..Default::default()
        };
        assert!(matches!(
            condition_applicability(
                condition,
                &super::super::numerical_tests::participant(),
                &facts,
                super::super::source_conditions::SourceConditions::empty()
            ),
            Some(EncounterConditionEligibilityView::Immune { .. })
        ));
    }
}
