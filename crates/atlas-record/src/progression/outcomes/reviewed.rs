//! Typed exceptions qualify a specific source effect or supply a missing
//! written branch. No rule is inferred from the provider's display name.
use super::*;
#[cfg(test)]
use crate::progression::skills::is_named_lore;
use ProficiencyIssue::*;
use ProficiencyRank::*;
use atlas_domain::GuardTest;
use atlas_domain::{GrantOption, ProficiencyState};
use atlas_foundry_model::generated::{SourceFromSchemaAELikeSchemaMode as Mode, StringOrNumber};
use std::sync::LazyLock;

#[path = "evidence/types.rs"]
pub(in crate::progression) mod evidence;
use evidence::{Catalog, GuardedSkill, Review, Rule};

pub(in crate::progression) static CATALOG: LazyLock<serde_json::Result<Catalog>> =
    LazyLock::new(|| serde_json::from_str(crate::progression::GRANT_EVIDENCE));

pub(super) fn sentence<'a>(text: &'a str, clause: &str) -> Option<&'a str> {
    text.match_indices(clause).find_map(|(pos, _)| {
        let before = text[..pos].trim_end();
        (before.is_empty() || before.ends_with(['>', '.'])).then_some(&text[pos + clause.len()..])
    })
}

fn test(skill: &str, comparison: GrantComparison, rank: ProficiencyState) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::PriorRank {
        subject: ProficiencySubject::Skill { name: skill.into() },
        comparison,
        rank,
    })
}

fn untrained(skill: &str) -> ActivationCondition {
    test(skill, GrantComparison::Exact, ProficiencyState::Untrained)
}

fn trained(skill: &str) -> ActivationCondition {
    test(
        skill,
        GrantComparison::AtLeast,
        ProficiencyState::Ranked(Trained),
    )
}

pub(super) fn token(family: GrantOption, value: &str) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::Option {
        family,
        value: value.into(),
        producer: None,
        label_token: None,
    })
}

pub(super) fn skill_flag(path: &str) -> Option<&str> {
    awards::binding_flag(path.strip_prefix("system.skills.")?.strip_suffix(".rank")?)
}

impl GuardedSkill {
    fn matches(&self, rule: &ActiveEffectLikeRule, path: &str) -> bool {
        let Some(JSONValue::Number(n)) = rule.value.as_value() else {
            return false;
        };
        if !supported_upgrade(rule)
            || numeric_rank(n.as_u64()) != Some(self.rank)
            || path != format!("system.skills.{}.rank", self.skill.to_ascii_lowercase())
        {
            return false;
        }
        match (self.above, rule.predicate.as_value().map(Vec::as_slice)) {
            (None, Some([Statement::String(s)])) => *s == self.guard,
            (Some(above), Some([Statement::GreaterThan(gt)])) => {
                gt.additional_fields.fields().is_empty()
                    && matches!(gt.gt.as_value(),
                    Some((key,StringOrNumber::Number(n))) if key == &self.guard && n.as_u64()==Some(above))
            }
            _ => false,
        }
    }
}

impl Context<'_> {
    pub(super) fn review(&self) -> Option<&'static Review> {
        review_for(self.record)
    }

    pub(super) fn reviewed(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
        diagnostics: &mut Vec<ProficiencyDiagnostic>,
    ) -> Option<Result<Vec<PendingRank>, ProficiencyIssue>> {
        let review = self.review()?;
        let field = format!("/system/rules/{index}");
        match &review.rule {
            Rule::UntrainedChoice { flag } if skill_flag(path) == Some(flag.as_str()) => {
                if !super::super::subjects::supported_rank_change(rule, Mode::Add)
                    || !matches!(rule.predicate, SourcePresence::Missing)
                    || sentence(self.description().unwrap_or_default(), &review.clause).is_none()
                {
                    return Some(Err(MissingWitness));
                }
                let choice = || {
                    let (producer, prompt) = self.prompt(index, flag)?;
                    self.literal_training(prompt, producer, &field, rule.value.as_value()?, true)
                };
                let Some((mut row, issues)) = choice() else {
                    return Some(Err(MissingSelection));
                };
                diagnostics.extend(issues);
                row.effect.written = Some(review.clause.clone());
                Some(Ok(vec![row]))
            }
            Rule::GuardedSkill {
                effects,
                enhancement,
            } => {
                let (position, effect) = effects
                    .iter()
                    .enumerate()
                    .find(|(_, e)| e.matches(rule, path))
                    .or_else(|| {
                        effects.iter().enumerate().find(|(_, e)| {
                            path == format!("system.skills.{}.rank", e.skill.to_ascii_lowercase())
                                && matches!(rule.value.as_value(),Some(JSONValue::Number(n)) if numeric_rank(n.as_u64())==Some(e.rank))
                                && !self.rules.slots.iter().flatten().any(|r|matches!(r,RuleSource::ActiveEffectLike(other) if other.path.as_value().is_some_and(|p|e.matches(other,p))))
                        })
                    })?;
                if !effect.matches(rule, path)
                    || sentence(self.description().unwrap_or_default(), &review.clause).is_none()
                {
                    return Some(Err(MissingWitness));
                }
                if effect.conflict {
                    return Some(Err(Conflict));
                }
                let mut row = PendingRank::fixed(field, named_skill(&effect.skill)?, effect.rank);
                row.effect.written = Some(review.clause.clone());
                row.effect.selection = OutcomeSelection::Automatic;
                if let Some(name) = enhancement {
                    row.effect.option = Some(position);
                    row.effect.selection = OutcomeSelection::Named;
                    row.activation = Some(token(GrantOption::Enhancement, name));
                    row.effect.eligibility = Some(test(
                        &effect.skill,
                        GrantComparison::Exact,
                        effect.rank.preceding(),
                    ));
                } else {
                    row.activation = Some(token(GrantOption::Runtime, &effect.guard));
                }
                if effect.expert_if_trained {
                    let mut expert = row.clone();
                    row.effect.eligibility = Some(untrained(&effect.skill));
                    expert.effect.rank = Expert;
                    expert.effect.eligibility = Some(trained(&effect.skill));
                    return Some(Ok(vec![row, expert]));
                }
                Some(Ok(vec![row]))
            }
            _ => None,
        }
    }

    /// One reviewed pair owns both consumers, even if one fails its proof.
    /// The order of picks is the written order, independent of rule positions.
    pub(super) fn exact_increases(
        &self,
        clause: &str,
        pair: [Vec<(usize, &ActiveEffectLikeRule, &str)>; 2],
        evidence: &mut SourceDecisions,
    ) {
        let mut checked = |slot: usize, rank: ProficiencyRank, position| {
            let [(index, rule, path)] = pair[slot].as_slice() else {
                return None;
            };
            let [mut row] = <[_; 1]>::try_from(
                self.rows(*index, rule, path, &mut evidence.diagnostics)
                    .ok()?,
            )
            .ok()?;
            let prior = |comparison| {
                ActivationCondition::Test(GuardTest::PriorRank {
                    subject: row.effect.subject.clone(),
                    comparison,
                    rank: rank.preceding(),
                })
            };
            if row.effect.rank != rank
                || row.effect.producer.is_none()
                || row.effect.selection != OutcomeSelection::Open
                || row.activation.is_some()
                || row.availability.is_some()
                || row.effect.level.is_some()
                || row.effect.eligibility != Some(prior(GrantComparison::AtLeast))
            {
                return None;
            }
            row.effect.eligibility = Some(prior(GrantComparison::Exact));
            row.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
            row.effect.decision = Picks::DistinctPair.locator(position);
            row.effect.written = Some(clause.into());
            Some(row)
        };
        if sentence(self.description().unwrap_or_default(), clause).is_some()
            && let Some(expert) = checked(0, Expert, 2)
            && let Some(master) = checked(1, Master, 1)
            && expert.effect.producer != master.effect.producer
        {
            evidence.grants.declare(
                format!("{}:increases", expert.effect.field),
                Picks::DistinctPair,
                [master, expert],
            );
        } else {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: super::super::access::description().into(),
                reason: MissingWitness,
            });
        }
    }
}

#[cfg(test)]
#[path = "evidence/tests.rs"]
mod tests;
#[cfg(test)]
use evidence as types;
#[cfg(test)]
#[path = "evidence/validation.rs"]
mod validation;

pub(super) fn review_for(record: &SourceBackedRecord) -> Option<&'static Review> {
    CATALOG.as_ref().ok()?.get(record.key())?.review.as_ref()
}
