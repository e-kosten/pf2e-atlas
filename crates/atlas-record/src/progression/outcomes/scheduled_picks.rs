//! Daily choices preserve the identity of each pick through level and feature
//! changes. Check the prompt's eligibility as well as each effect's guard.
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{GrantOption, ProficiencyStage};
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaPhase::BeforeDerived;
use reviewed::evidence::{Gate, Rule};

fn minimum_level(level: u8) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::Level {
        comparison: GrantComparison::AtLeast,
        level,
    })
}

fn gates_match(
    allowed: &ActivationCondition,
    subject: &ProficiencySubject,
    expert: u8,
    gates: &[Gate],
    second: bool,
) -> bool {
    use ProficiencyRank::*;
    let prior = |comparison, rank: ProficiencyRank| {
        ActivationCondition::Test(GuardTest::PriorRank {
            subject: subject.clone(),
            comparison,
            rank: rank.preceding(),
        })
    };
    let mut expected = vec![
        prior(GrantComparison::Exact, Trained),
        ActivationCondition::All(vec![
            minimum_level(expert),
            prior(GrantComparison::AtMost, Expert),
        ]),
    ];
    for gate in gates {
        let mut terms = vec![
            reviewed::token(GrantOption::Feature, &gate.option),
            prior(GrantComparison::AtMost, gate.rank),
        ];
        if second && let Some(level) = gate.second_level {
            terms.push(minimum_level(level))
        }
        expected.push(ActivationCondition::All(terms));
    }
    allowed == &ActivationCondition::Any(expected)
}

impl Context<'_> {
    pub(super) fn has_schedule(&self, flag: &str) -> bool {
        matches!(
            self.review().map(|r| &r.rule), Some(Rule::DailyPicks { picks, .. })
                if picks.iter().any(|p| p.flag == flag)
        )
    }
    pub(super) fn scheduled_skill(
        &self,
        index: usize,
        flag: &str,
        value: &JSONValue,
        field: &str,
        activation: Option<ActivationCondition>,
    ) -> Option<Vec<PendingRank>> {
        let review = self.review()?;
        let Rule::DailyPicks {
            prohibited,
            picks,
            gates,
            restriction,
        } = &review.rule
        else {
            return None;
        };
        reviewed::sentence(self.description()?, &review.clause)?;
        if self.rules.slots.iter().any(|r| {
            matches!(r, Some(RuleSource::ChoiceSet(c)) if c.flag.as_value().is_some_and(|f| f == flag))
        }) {
            return None;
        }
        let RuleSource::ActiveEffectLike(effect) = self.rules.slots.get(index)?.as_ref()? else {
            return None;
        };
        if effect.phase.as_value() != Some(&BeforeDerived)
            || effect.priority.as_value()?.as_u64() != Some(50)
        {
            return None;
        }
        let second = flag == picks[1].flag;
        let pick = &picks[usize::from(second)];
        let first = self.temporary_prompt(index, &picks[0].option)?;
        let (producer, config) = if second {
            self.temporary_prompt(index, &pick.option)?
        } else {
            first
        };
        let mut eligibility = config.clone();
        if second {
            let [Statement::Negation(exclusion), remaining] =
                config.predicate.as_value()?.as_slice()
            else {
                return None;
            };
            let previous = format!("{}:{{choice|value}}", picks[0].option);
            if first.0 >= producer
                || !exclusion.additional_fields.fields().is_empty()
                || !matches!(exclusion.not.as_value()?, Statement::String(s) if *s == previous)
            {
                return None;
            }
            eligibility.predicate = SourcePresence::Value(vec![remaining.clone()]);
        }
        let mut rows = self.configured(&eligibility, producer, field, value)?;
        if activation.is_none()
            && !matches!(rows.as_slice(),[base,next] if base.effect.rank==ProficiencyRank::Trained && base.effect.level.is_none() && next.effect.rank==ProficiencyRank::Expert && next.effect.level==Some(pick.expert))
        {
            return None;
        }
        for row in &mut rows {
            use ProficiencyRank::*;
            let mut stage = ProficiencyStage {
                selector_level: None,
                requires: vec![],
                label: String::new(),
                feature: None,
                selector: None,
            };
            match (row.effect.rank, row.effect.level, &activation) {
                (Trained, None, None) => {}
                (Expert, Some(level), None) if level == pick.expert => {}
                (rank, None, Some(guard)) => {
                    let gate = gates.iter().find(|g| g.rank == rank)?;
                    let feature = reviewed::token(GrantOption::Feature, &gate.option);
                    let expected = if second && let Some(level) = gate.second_level {
                        row.effect.level = Some(level);
                        ActivationCondition::All(vec![feature, minimum_level(level)])
                    } else {
                        feature
                    };
                    if guard != &expected {
                        return None;
                    }
                    stage.label = gate.benefit.clone();
                    stage.feature = Some(gate.feature.record.to_string());
                    stage.selector = Some(gate.selector.record.to_string());
                }
                _ => return None,
            }
            let allowed = row.effect.eligibility.take()?;
            if !gates_match(&allowed, &row.effect.subject, pick.expert, gates, second) {
                return None;
            }
            row.effect.eligibility = Some(if second {
                ActivationCondition::All(vec![
                    ActivationCondition::Test(GuardTest::DifferentPick { producer: first.0 }),
                    allowed,
                ])
            } else {
                allowed
            });
            row.activation = activation.clone();
            row.effect.lifetime = atlas_domain::GrantLifetime::daily(prohibited.clone());
            row.effect.stage = Some(stage);
            row.effect.restrictions.push(restriction.clone());
            row.effect.written = Some(review.clause.clone());
        }
        Some(rows)
    }
}

/// Within a checked pick, each rank names one stage. Never merge
/// across producers or let a third copy revive a disputed stage.
fn reconcile(
    rows: Vec<PendingRank>,
    diagnostics: &mut Vec<ProficiencyDiagnostic>,
) -> Vec<PendingRank> {
    let mut accepted: Vec<PendingRank> = Vec::new();
    let mut conflicts = std::collections::BTreeSet::new();
    for row in rows {
        let key = (row.effect.producer, row.effect.rank);
        if let Some(first) = accepted
            .iter()
            .find(|r| (r.effect.producer, r.effect.rank) == key)
        {
            let field = row.effect.field.clone();
            if !temporary::same_effect(first, row) && conflicts.insert(key) {
                diagnostics.push(ProficiencyDiagnostic {
                    field,
                    reason: ProficiencyIssue::Conflict,
                });
            }
        } else {
            accepted.push(row);
        }
    }
    accepted.retain(|r| !conflicts.contains(&(r.effect.producer, r.effect.rank)));
    accepted
}

/// Each scheduled position is a source prompt. A dependent position is
/// usable only with its own initial choice and the preceding prompt.
#[derive(Default)]
pub(super) struct Schedule([Vec<PendingRank>; 2]);

impl Schedule {
    pub(super) fn collect(&mut self, position: usize, rows: Vec<PendingRank>) {
        self.0[position].extend(rows)
    }
    pub(super) fn publish(self, evidence: &mut SourceDecisions) {
        let [first, second] = self
            .0
            .map(|rows| reconcile(rows, &mut evidence.diagnostics));
        let prompt = |rows: &[PendingRank]| {
            let producer = rows.first()?.effect.producer?;
            (rows.iter().all(|r| r.effect.producer == Some(producer))
                && [ProficiencyRank::Trained, ProficiencyRank::Expert]
                    .iter()
                    .all(|rank| rows.iter().any(|r| r.effect.rank == *rank)))
            .then_some(producer)
        };
        let Some(producer) = prompt(&first) else {
            return;
        };
        let mut positions = vec![first];
        let picks = if prompt(&second).is_some_and(|p| p > producer) {
            positions.push(second);
            Picks::DistinctPair
        } else {
            Picks::One
        };
        evidence.grants.declare(
            format!("daily-picks/{producer}"),
            picks,
            positions.into_iter().enumerate().flat_map(|(i, rows)| {
                rows.into_iter().map(move |mut row| {
                    row.effect.decision = picks.locator(i as u8 + 1);
                    row
                })
            }),
        );
    }
}
impl Context<'_> {
    pub(super) fn schedule_position(&self, path: &str) -> Option<usize> {
        let flag =
            awards::binding_flag(path.strip_prefix("system.skills.")?.strip_suffix(".rank")?)?;
        let Rule::DailyPicks { picks, .. } = &self.review()?.rule else {
            return None;
        };
        picks.iter().position(|p| p.flag == flag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicting_stage_stays_withdrawn_without_erasing_other_stages() {
        let row = |rank| {
            let mut pending = PendingRank::fixed("original".into(), selected_skill(), rank);
            pending.effect.producer = Some(1);
            pending
        };
        let master = row(ProficiencyRank::Master);
        let mut conflicting = master.clone();
        conflicting.effect.field = "later".into();
        conflicting
            .effect
            .restrictions
            .push("Only during exploration".into());
        let mut diagnostics = vec![];
        let expert = row(ProficiencyRank::Expert);
        let kept = reconcile(
            vec![master.clone(), expert.clone(), conflicting, master],
            &mut diagnostics,
        );
        assert_eq!(kept, [expert]);
        assert!(
            matches!(diagnostics.as_slice(), [ProficiencyDiagnostic{ field, reason: ProficiencyIssue::Conflict }] if field == "later")
        );
    }
}
