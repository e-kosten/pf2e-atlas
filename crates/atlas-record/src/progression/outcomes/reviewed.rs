//! Typed exceptions qualify a specific source effect or supply a missing
//! written branch. No rule is inferred from the provider's display name.
use super::*;
use ProficiencyIssue::*;
use ProficiencyRank::*;
use atlas_domain::{GrantOption, ProficiencyState};
use atlas_foundry_model::generated::{SourceFromSchemaAELikeSchemaMode as Mode, StringOrNumber};
use std::sync::LazyLock;

#[path = "evidence/types.rs"]
pub(super) mod evidence;
use evidence::{Catalog, GuardedSkill, Review, Rule};

pub(super) static CATALOG: LazyLock<serde_json::Result<Catalog>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/grant_evidence.json"
    )))
});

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
        let Rule::SkillChoice {
            conflict: Some(ordinal),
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
        CATALOG.as_ref().ok()?.get(self.record.key())
    }

    pub(super) fn reviewed(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
    ) -> Option<Result<Vec<ProficiencyOutcome>, ProficiencyIssue>> {
        let review = self.review()?;
        let field = format!("/system/rules/{index}");
        match &review.rule {
            Rule::UntrainedChoice { effect } if *effect == index => {
                if !super::super::subjects::supported_rank_change(rule, Mode::Add)
                    || !matches!(rule.predicate, SourcePresence::Missing)
                    || sentence(self.description().unwrap_or_default(), &review.clause).is_none()
                {
                    return Some(Err(MissingWitness));
                }
                let binding = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
                let Some(rows) =
                    self.selected_skill(index, binding, rule.value.as_value()?, &field, None)
                else {
                    return Some(Err(MissingSelection));
                };
                Some(Ok(rows))
            }
            Rule::GuardedSkill {
                effects,
                enhancement,
            } => {
                let effect = effects.iter().find(|e| e.effect == index)?;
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
                    row.option = effects.iter().position(|e| e.effect == index);
                    row.selection = OutcomeSelection::Named;
                    row.activation = Some(token(GrantOption::Enhancement, name));
                    row.eligibility = Some(test(
                        &effect.skill,
                        GrantComparison::Exact,
                        effect.rank.preceding(),
                    ));
                    row.grant_key = Some(format!("enhancement/{name}"));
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
            Rule::UntrainedChoice { effect } => {
                let effect_field = format!("/system/rules/{effect}");
                evidence.effects.retain_mut(|row| {
                    if row.field != effect_field {
                        return true;
                    }
                    if let ProficiencySubject::Skill { name } = &row.subject
                        && row.rank == Trained
                        && row.eligibility == Some(untrained(name))
                    {
                        row.written = Some(review.clause.clone());
                        row.selection = OutcomeSelection::Open;
                        return true;
                    }
                    let field = match (row.producer, row.option) {
                        (Some(i), Some(j)) => format!("/system/rules/{i}/choices/{j}/predicate"),
                        _ => effect_field.clone(),
                    };
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field,
                        reason: Conflict,
                    });
                    false
                });
                return;
            }
            Rule::OtherSkill { effect, skills } => {
                let effect_field = format!("/system/rules/{effect}");
                let candidates = evidence
                    .effects
                    .iter_mut()
                    .filter(|r| r.field == effect_field)
                    .collect::<Vec<_>>();
                if valid
                    && candidates.len() == skills.len()
                    && skills.iter().all(|s| {
                        candidates.iter().any(|r| {
                        r.rank == Trained
                            && r.producer.is_some()
                            && matches!(&r.subject, ProficiencySubject::Skill {name} if name == s)
                            && r.eligibility == Some(untrained(s))
                    })
                    })
                {
                    // The fallback replaces the original choice. It is never
                    // an independent grant or an extra pick.
                    let key = format!("{effect_field}:training");
                    for row in candidates {
                        row.grant_key = Some(key.clone());
                    }
                    evidence.domains.insert(
                        key.clone(),
                        members().filter(|m| !skills.contains(&m.name)).collect(),
                    );
                    let mut row =
                        ProficiencyOutcome::fixed(field.into(), selected_skill(), Trained);
                    row.written = Some(review.clause.clone());
                    row.grant_key = Some(key);
                    row.availability = Some(OutcomeCondition::All(
                        skills.iter().map(|s| trained(s)).collect(),
                    ));
                    row.selection = OutcomeSelection::Open;
                    evidence.effects.push(row);
                    return;
                }
            }
            Rule::TrainedOrExpert {
                skill,
                alternatives,
            } => {
                if valid
                    && self.rules.is_empty()
                    && let Some(subject) = named_skill(skill)
                {
                    let mut base = ProficiencyOutcome::fixed(field.into(), subject, Trained);
                    base.written = Some(review.clause.clone());
                    base.grant_key = Some("training".into());
                    evidence.effects.push(base);
                    for (i, option) in alternatives.iter().enumerate() {
                        let Some(subject) = named_skill(option) else {
                            continue;
                        };
                        let mut row = ProficiencyOutcome::fixed(field.into(), subject, Expert);
                        row.written = Some(review.clause.clone());
                        row.grant_key = Some("expert-choice".into());
                        row.option = Some(i);
                        row.selection = OutcomeSelection::Named;
                        row.eligibility = Some(trained(skill));
                        evidence.effects.push(row);
                    }
                    return;
                }
            }
            Rule::ExactIncreases { effects } => {
                let fields = effects.map(|e| format!("/system/rules/{e}"));
                let mut pair = [Vec::new(), Vec::new()];
                evidence.effects.retain(|row| {
                    if let Some(i) = fields.iter().position(|field| field == &row.field) {
                        pair[i].push(row.clone());
                        false
                    } else {
                        true
                    }
                });
                if valid
                    && pair.iter().enumerate().all(|(i, rows)| {
                        let rank = [Expert, Master][i];
                        !rows.is_empty()
                            && rows.iter().all(|row| {
                                row.rank == rank
                                    && row.producer.is_some()
                                    && row.selection == OutcomeSelection::Open
                                    && row.eligibility
                                        == Some(OutcomeCondition::PriorRank {
                                            subject: row.subject.clone(),
                                            comparison: GrantComparison::AtLeast,
                                            rank: rank.preceding(),
                                        })
                            })
                    })
                    && pair[0][0].producer != pair[1][0].producer
                {
                    for (index, rows) in pair.into_iter().enumerate().rev() {
                        for mut row in rows {
                            row.change = atlas_domain::ProficiencyChange::IncreaseOne;
                            row.eligibility = Some(OutcomeCondition::PriorRank {
                                subject: row.subject.clone(),
                                comparison: GrantComparison::Exact,
                                rank: row.rank.preceding(),
                            });
                            row.decision = Some(ProficiencyDecision::Pick {
                                position: 2 - index as u8,
                                count: 2,
                            });
                            row.grant_key = Some(format!("{}:increases", fields[0]));
                            row.written = Some(review.clause.clone());
                            evidence.effects.push(row);
                        }
                    }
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
#[path = "evidence/validation.rs"]
mod validation;
