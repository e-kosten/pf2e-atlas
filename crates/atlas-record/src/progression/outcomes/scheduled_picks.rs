//! Daily choices preserve the identity of each pick through level and feature
//! changes. Check the prompt's eligibility as well as each effect's guard.
use super::*;
use atlas_domain::{GrantOption, ProficiencyStage};
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaPhase::BeforeDerived;
use reviewed::evidence::{Gate, Rule};

fn minimum_level(level: u8) -> OutcomeCondition {
    OutcomeCondition::Grant(GrantExpression::Level {
        comparison: GrantComparison::AtLeast,
        level,
    })
}

fn gates_match(
    allowed: &OutcomeCondition,
    subject: &ProficiencySubject,
    expert: u8,
    gates: &[Gate],
    second: bool,
) -> bool {
    use ProficiencyRank::*;
    let prior = |comparison, rank: ProficiencyRank| OutcomeCondition::PriorRank {
        subject: subject.clone(),
        comparison,
        rank: rank.preceding(),
    };
    let mut expected = vec![
        prior(GrantComparison::Exact, Trained),
        OutcomeCondition::All(vec![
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
        expected.push(OutcomeCondition::All(terms));
    }
    allowed == &OutcomeCondition::Any(expected)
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
        activation: Option<OutcomeCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let review = self.review()?;
        let Rule::DailyPicks {
            picks,
            gates,
            restriction,
        } = &review.rule
        else {
            return None;
        };
        reviewed::sentence(self.description()?, &review.clause)?;
        if self.rules.iter().any(|r| {
            matches!(r, Some(RuleSource::ChoiceSet(c)) if c.flag.as_value().is_some_and(|f| f == flag))
        }) {
            return None;
        }
        let RuleSource::ActiveEffectLike(effect) = self.rules.get(index)?.as_ref()? else {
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
        if activation.is_none() && rows.len() != 2 * STANDARD_SKILLS.len() {
            return None;
        }
        for row in &mut rows {
            use ProficiencyRank::*;
            let mut stage = ProficiencyStage {
                label: String::new(),
                feature: None,
                selector: None,
            };
            match (row.rank, row.level, &activation) {
                (Trained, None, None) => {}
                (Expert, Some(level), None) if level == pick.expert => {}
                (rank, None, Some(guard)) => {
                    let gate = gates.iter().find(|g| g.rank == rank)?;
                    let feature = reviewed::token(GrantOption::Feature, &gate.option);
                    let expected = if second && let Some(level) = gate.second_level {
                        row.level = Some(level);
                        OutcomeCondition::All(vec![feature, minimum_level(level)])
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
            let allowed = row.eligibility.take()?;
            if !gates_match(&allowed, &row.subject, pick.expert, gates, second) {
                return None;
            }
            row.eligibility = Some(if second {
                let option = row.option?;
                let prior = OutcomeCondition::Grant(GrantExpression::Choice {
                    producer: first.0,
                    option,
                    value: STANDARD_SKILLS[option].to_ascii_lowercase(),
                    label: None,
                    label_token: None,
                    parent: None,
                });
                OutcomeCondition::All(vec![OutcomeCondition::Not(Box::new(prior)), allowed])
            } else {
                allowed
            });
            row.activation = activation.clone();
            row.lifetime = super::temporary::daily(&review.clause, None);
            row.decision = Some(ProficiencyDecision::Pick {
                position: if second { 2 } else { 1 },
                count: 2,
            });
            row.grant_key = Some(format!("daily-picks/{}", first.0));
            row.stage = Some(stage);
            row.restrictions.push(restriction.clone());
            row.written = Some(review.clause.clone());
        }
        Some(rows)
    }
}
