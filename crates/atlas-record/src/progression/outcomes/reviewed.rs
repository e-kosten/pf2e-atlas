//! Typed exceptions qualify a specific source effect or supply a missing
//! written branch. No rule is inferred from the provider's display name.
use super::*;
#[cfg(test)]
use crate::progression::skills::is_named_lore;
use ProficiencyIssue::*;
use ProficiencyRank::*;
use atlas_domain::{GrantOption, ProficiencyState};
use atlas_foundry_model::generated::{SourceFromSchemaAELikeSchemaMode as Mode, StringOrNumber};
use std::sync::LazyLock;

#[path = "evidence/types.rs"]
pub(super) mod evidence;
use evidence::{Catalog, GuardedSkill, Review, Rule};

pub(super) static CATALOG: LazyLock<serde_json::Result<Catalog>> =
    LazyLock::new(|| serde_json::from_str(crate::progression::GRANT_EVIDENCE));

pub(super) fn sentence<'a>(text: &'a str, clause: &str) -> Option<&'a str> {
    text.match_indices(clause).find_map(|(pos, _)| {
        let before = text[..pos].trim_end();
        (before.is_empty() || before.ends_with(['>', '.'])).then_some(&text[pos + clause.len()..])
    })
}

fn test(skill: &str, comparison: GrantComparison, rank: ProficiencyState) -> OutcomeCondition {
    OutcomeCondition::PriorRank {
        subject: ProficiencySubject::Skill { name: skill.into() },
        comparison,
        rank,
    }
}

fn untrained(skill: &str) -> OutcomeCondition {
    test(skill, GrantComparison::Exact, ProficiencyState::Untrained)
}

fn trained(skill: &str) -> OutcomeCondition {
    test(
        skill,
        GrantComparison::AtLeast,
        ProficiencyState::Ranked(Trained),
    )
}

pub(super) fn token(family: GrantOption, value: &str) -> OutcomeCondition {
    OutcomeCondition::Grant(GrantExpression::Option {
        family,
        value: value.into(),
        producer: None,
        label_token: None,
    })
}

fn skill_flag(path: &str) -> Option<&str> {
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
    /// A reviewed conflict applies to one declaration and its opposing text.
    /// Use the original coordinate to distinguish independent occurrences.
    /// After a move the conflict still prevents affirmative fixed proof.
    pub(super) fn disputed_training(&self, index: usize, rule: &ActiveEffectLikeRule) -> bool {
        let Some(review) = self.review() else {
            return false;
        };
        let Rule::CorrectedChoice {
            conflict: ordinal,
            skills,
            ..
        } = &review.rule
        else {
            return false;
        };
        let Some(text) = self.description() else {
            return false;
        };
        let Some((choice, _)) = review.clause.split_once(". ") else {
            return false;
        };
        if sentence(text, &format!("{choice}.")).is_none() {
            return false;
        }
        let path = format!("system.skills.{}.rank", skills[0].to_ascii_lowercase());
        let matches = |r: &ActiveEffectLikeRule| {
            supported_upgrade(r)
                && r.path.as_value() == Some(&path)
                && matches!(r.value.as_value(),Some(JSONValue::Number(n)) if n.as_u64()==Some(1))
                && matches!(r.predicate, SourcePresence::Missing)
                && matches!(r.test_domains, SourcePresence::Missing)
                && r.additional_fields.fields().is_empty()
        };
        if !matches(rule) {
            return false;
        }
        let witness = |r: &Option<RuleSource>| matches!(r,Some(RuleSource::ActiveEffectLike(e)) if matches(e));
        if self.rules.get(*ordinal).is_some_and(witness) {
            return *ordinal == index;
        }
        // Ambiguous moved witnesses cannot establish a guarantee.
        true
    }

    pub(super) fn review(&self) -> Option<&'static Review> {
        review_for(self.record)
    }

    pub(super) fn reviewed(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
        diagnostics: &mut Vec<ProficiencyDiagnostic>,
    ) -> Option<Result<Vec<ProficiencyOutcome>, ProficiencyIssue>> {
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
                    let binding = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
                    let flag = awards::binding_flag(binding)?;
                    let (producer, prompt) = self.prompt(index, flag)?;
                    self.literal_training(prompt, producer, &field, rule.value.as_value()?, true)
                };
                let Some((mut row, issues)) = choice() else {
                    return Some(Err(MissingSelection));
                };
                diagnostics.extend(issues);
                row.written = Some(review.clause.clone());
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
                                && !self.rules.iter().flatten().any(|r|matches!(r,RuleSource::ActiveEffectLike(other) if other.path.as_value().is_some_and(|p|e.matches(other,p))))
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
                let mut row =
                    ProficiencyOutcome::fixed(field, named_skill(&effect.skill)?, effect.rank);
                row.written = Some(review.clause.clone());
                row.selection = OutcomeSelection::Automatic;
                if let Some(name) = enhancement {
                    row.option = Some(position);
                    row.selection = OutcomeSelection::Named;
                    row.activation = Some(token(GrantOption::Enhancement, name));
                    row.eligibility = Some(test(
                        &effect.skill,
                        GrantComparison::Exact,
                        effect.rank.preceding(),
                    ));
                } else {
                    row.activation = Some(token(GrantOption::Runtime, &effect.guard));
                }
                if effect.expert_if_trained {
                    let mut expert = row.clone();
                    row.eligibility = Some(untrained(&effect.skill));
                    expert.rank = Expert;
                    expert.eligibility = Some(trained(&effect.skill));
                    return Some(Ok(vec![row, expert]));
                }
                Some(Ok(vec![row]))
            }
            _ => None,
        }
    }

    pub(super) fn written(&self, evidence: &mut SourceDecisions) {
        let Some(review) = self.review() else { return };
        let field = super::super::access::description();
        let valid = sentence(self.description().unwrap_or_default(), &review.clause).is_some();
        match &review.rule {
            Rule::TrainedOrExpert {
                skill,
                alternatives,
            } => {
                let overlaps = |s: &ProficiencySubject| {
                    alternatives
                        .iter()
                        .any(|n| named_skill(n).as_ref() == Some(s))
                };
                if valid
                    && !evidence.grants.iter().any(|p| overlaps(&p.subject))
                    && !self.disputed_target(evidence, false, overlaps)
                    && let Some(subject) = named_skill(skill)
                {
                    let mut base = ProficiencyOutcome::fixed(field.into(), subject, Trained);
                    base.written = Some(review.clause.clone());
                    evidence
                        .grants
                        .declare("training".into(), Picks::Fixed, [base]);
                    for (i, option) in alternatives.iter().enumerate() {
                        let Some(subject) = named_skill(option) else {
                            continue;
                        };
                        let mut row = ProficiencyOutcome::fixed(field.into(), subject, Expert);
                        row.written = Some(review.clause.clone());

                        row.option = Some(i);
                        row.selection = OutcomeSelection::Named;
                        row.eligibility = Some(trained(skill));
                        evidence
                            .grants
                            .contribute("expert-choice".into(), Picks::One, row);
                    }
                    return;
                }
            }
            Rule::ExactIncreases { flags } => {
                // The two prompts form one award. Match the rule paths first,
                // so a moved or incomplete pair cannot claim an unrelated row.
                let fields = flags.each_ref().map(|flag| {
                    self.rules
                        .iter()
                        .enumerate()
                        .filter_map(|(index, rule)| {
                            let RuleSource::ActiveEffectLike(rule) = rule.as_ref()? else {
                                return None;
                            };
                            (skill_flag(rule.path.as_value()?) == Some(flag.as_str()))
                                .then(|| format!("/system/rules/{index}"))
                        })
                        .collect::<Vec<_>>()
                });
                let mut affected = Vec::new();
                let mut pair = [Vec::new(), Vec::new()];
                for (loc, row) in evidence.grants.located() {
                    if let Some(i) = fields.iter().position(|paths| paths.contains(&row.field)) {
                        affected.push(loc);
                        pair[i].push(row.clone());
                    }
                }
                let checked=valid && fields.iter().all(|slots|slots.len()==1)
                    && pair.iter().enumerate().all(|(i,rows)| {
                        let rank=[Expert,Master][i];
                        matches!(rows.as_slice(),[row] if row.rank==rank
                            && row.producer.is_some()
                            && row.selection==OutcomeSelection::Open
                            && row.activation.is_none() && row.availability.is_none()
                            && row.eligibility==Some(OutcomeCondition::PriorRank{
                                subject:row.subject.clone(),comparison:GrantComparison::AtLeast,rank:rank.preceding()
                            }))
                    }) && pair[0][0].producer!=pair[1][0].producer;
                evidence.grants.withdraw(affected);
                if checked {
                    let rows = pair
                        .into_iter()
                        .rev()
                        .flatten()
                        .enumerate()
                        .map(|(i, mut row)| {
                            row.change = atlas_domain::ProficiencyChange::IncreaseOne;
                            row.eligibility = Some(OutcomeCondition::PriorRank {
                                subject: row.subject.clone(),
                                comparison: GrantComparison::Exact,
                                rank: row.rank.preceding(),
                            });
                            row.decision = Picks::DistinctPair.locator(i as u8 + 1);
                            row.written = Some(review.clause.clone());
                            row
                        });
                    evidence.grants.declare(
                        format!("{}:increases", fields[0][0]),
                        Picks::DistinctPair,
                        rows,
                    );
                    return;
                }
            }
            _ => return,
        }
        evidence.diagnostics.push(ProficiencyDiagnostic {
            field: field.into(),
            reason: MissingWitness,
        });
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

impl Context<'_> {
    /// An unsupported rule matters only when it can address the same
    /// subject. A dynamic target remains ambiguous for a written choice.
    pub(super) fn disputed_target(
        &self,
        evidence: &SourceDecisions,
        dynamic: bool,
        matches: impl Fn(&ProficiencySubject) -> bool,
    ) -> bool {
        evidence.diagnostics.iter().any(|d| {
            let Some(index) = d
                .field
                .strip_prefix("/system/rules/")
                .and_then(|index| index.parse::<usize>().ok())
            else {
                return false;
            };
            let Some(Some(RuleSource::ActiveEffectLike(rule))) = self.rules.get(index) else {
                return false;
            };
            let Some(path) = rule
                .path
                .as_value()
                .and_then(|p| p.strip_prefix("system.skills."))
            else {
                return false;
            };
            let binding = path.strip_suffix(".rank").unwrap_or(path);
            named_skill(binding)
                .or_else(|| lore::lore(binding))
                .as_ref()
                .is_some_and(&matches)
                || dynamic && binding.contains("{item|")
        })
    }
}

pub(super) fn review_for(record: &SourceBackedRecord) -> Option<&'static Review> {
    CATALOG.as_ref().ok()?.get(record.key())?.review.as_ref()
}
