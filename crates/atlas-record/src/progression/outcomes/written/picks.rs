//! Distinct picks with a shared schedule or a separate Expert choice.
use super::*;

use super::super::reviewed::evidence::{Review, Rule};

impl Context<'_> {
    pub(super) fn reviewed_choices(&self, review: &Review, evidence: &mut SourceDecisions) {
        let field = access::description();
        let clause = &review.clause;
        let valid = self.description().is_some_and(|s| {
            reviewed::sentence(s, clause).is_some() && s.matches(clause).count() == 1
        });
        let missing = || ProficiencyDiagnostic {
            field: field.into(),
            reason: ProficiencyIssue::MissingWitness,
        };
        let key = format!("{field}:selection");
        match &review.rule {
            Rule::TrainingPicks { effects } => {
                if valid {
                    self.multiple_picks(clause, effects, evidence)
                } else {
                    evidence.diagnostics.push(missing())
                }
            }
            Rule::LoreSchedule {
                names,
                picks,
                stages,
            } => {
                if !valid
                    || !evidence.diagnostics.is_empty()
                    || evidence
                        .effects
                        .iter()
                        .any(|r| matches!(&r.subject,Subject::Lore{name} if names.contains(name)))
                {
                    evidence.diagnostics.push(missing());
                    return;
                }
                for (i, name) in names.iter().enumerate() {
                    for position in 1..=*picks {
                        for stage in stages {
                            let mut p =
                                grant(clause, Subject::Lore { name: name.clone() }, stage.rank);
                            p.level = stage.level;
                            p.grant_key = Some(key.clone());
                            if names.len() > 1 {
                                p.selection = Named;
                                p.option = Some(i)
                            }
                            p.decision = pick(position, *picks);
                            evidence.effects.push(p);
                        }
                    }
                }
            }
            Rule::ConditionalPicks { group, picks } => {
                if !valid || !evidence.effects.is_empty() || !evidence.diagnostics.is_empty() {
                    evidence.diagnostics.push(missing());
                    return;
                }
                for position in 1..=*picks {
                    for mut p in branch(
                        clause,
                        Subject::SkillGroup { group: *group },
                        Open,
                        None,
                        None,
                    ) {
                        p.decision = pick(position, *picks);
                        p.grant_key = Some(key.clone());
                        evidence.effects.push(p);
                    }
                }
            }
            Rule::CorrectedChoice { conflict, skills } => {
                // Supply only the missing choice. The ordinary replacement
                // binder verifies the other awards and their common scope.
                let disputed = evidence.diagnostics.iter().any(|d| {
                    d.field == format!("/system/rules/{conflict}")
                        && d.reason == ProficiencyIssue::Conflict
                });
                let witnessed = matches!(
                    self.rules.get(*conflict), Some(Some(RuleSource::ActiveEffectLike(rule)))
                        if self.disputed_training(*conflict, rule)
                );
                if !valid || !disputed || !witnessed {
                    // A stale correction is a catalog maintenance issue.
                    // Leave independent source diagnostics intact.
                    return;
                }
                for (i, name) in skills.iter().enumerate() {
                    let mut p = grant(clause, Subject::Skill { name: name.clone() }, Trained);
                    p.grant_key = Some(key.clone());
                    p.selection = Named;
                    p.option = Some(i);
                    evidence.effects.push(p);
                }
            }
            Rule::AlternateSkills {
                skills,
                picks,
                rank,
                prior: input,
            } => {
                if !valid || !evidence.effects.is_empty() || !evidence.diagnostics.is_empty() {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let subjects = skills
                    .iter()
                    .map(|name| Subject::Skill { name: name.clone() })
                    .collect::<Vec<_>>();
                let Some((last, rest)) = skills.split_last() else {
                    evidence.diagnostics.push(missing());
                    return;
                };
                let condition = format!(
                    "you were already an expert in {} and {last}",
                    rest.join(", ")
                );
                for position in 1..=*picks {
                    for (i, subject) in subjects.iter().enumerate() {
                        let mut p = grant(clause, subject.clone(), *rank);
                        p.selection = Named;
                        p.option = Some(i);
                        p.grant_key = Some(key.clone());
                        p.decision = pick(position, *picks);
                        evidence.effects.push(p);
                    }
                    let mut p = replacement(
                        clause,
                        &key,
                        *rank,
                        subjects.clone(),
                        ReplacementScope::Whole,
                        condition.clone(),
                    );
                    p.decision = pick(position, *picks);
                    p.eligibility = Some(prior(&p.subject, GrantComparison::Exact, Ranked(*input)));
                    p.availability = Some(OutcomeCondition::All(
                        subjects
                            .iter()
                            .map(|s| prior(s, GrantComparison::AtLeast, Ranked(*rank)))
                            .collect(),
                    ));
                    evidence.effects.push(p);
                }
            }
            Rule::OtherSkill { effect, skills } => {
                let path = format!("/system/rules/{effect}");
                let candidates = evidence
                    .effects
                    .iter_mut()
                    .filter(|p| p.field == path)
                    .collect::<Vec<_>>();
                let bonus = clause.contains("plus one skill of your choice");
                if !valid
                    || candidates.len() != skills.len()
                    || !skills.iter().all(|name| {
                        candidates.iter().any(|p| {
                            matches!(&p.subject, Subject::Skill { name: actual } if actual == name)
                                && training_option(p, skills, bonus)
                        })
                    })
                {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let subjects = candidates
                    .iter()
                    .map(|p| p.subject.clone())
                    .collect::<Vec<_>>();
                for p in candidates {
                    p.grant_key = Some(key.clone());
                    p.written = Some(clause.clone());
                }
                let mut p = replacement(
                    clause,
                    &key,
                    Trained,
                    subjects.clone(),
                    ReplacementScope::Whole,
                    format!("you’re already trained in both {}", skills.join(" and ")),
                );
                p.availability = Some(OutcomeCondition::All(
                    subjects
                        .iter()
                        .map(|s| prior(s, GrantComparison::AtLeast, Ranked(Trained)))
                        .collect(),
                ));
                evidence.effects.push(p);
                if bonus {
                    let mut p = grant(clause, selected_skill(), Trained);
                    p.grant_key = Some(format!("{key}:additional"));
                    p.selection = Open;
                    evidence.effects.push(p);
                }
            }
            _ => {}
        }
    }
}

// The named choice may be restricted to untrained skills or accompany
// an independent award. In either case keep the actual source predicates.
fn training_option(p: &ProficiencyOutcome, skills: &[String; 2], bonus: bool) -> bool {
    if p.rank != Trained
        || p.producer.is_none()
        || p.option.is_none()
        || p.selection != Named
        || p.activation.as_ref().is_some_and(|c| !c.implied_by(p))
    {
        return false;
    }
    if bonus {
        return p.availability.is_none() && p.eligibility.is_none();
    }
    let Some(OutcomeCondition::Any(options)) = &p.availability else {
        return false;
    };
    let untrained = |s: &Subject| prior(s, GrantComparison::Exact, ProficiencyState::Untrained);
    options.len() == skills.len()
        && skills
            .iter()
            .all(|s| options.contains(&untrained(&Subject::Skill { name: s.clone() })))
        && p.eligibility == Some(untrained(&p.subject))
}

fn pick(position: u8, count: u8) -> Option<ProficiencyDecision> {
    (count > 1).then_some(ProficiencyDecision::Pick { position, count })
}

impl Context<'_> {
    /// Bind only an exact set of three adjacent prompts and effects matching
    /// the written award. One training effect may target the skill object,
    /// not its rank. In that case the sentence supplies the missing grant.
    fn training_pick(
        &self,
        index: usize,
        rank: ProficiencyRank,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let RuleSource::ActiveEffectLike(rule) = self.rules.get(index)?.as_ref()? else {
            return None;
        };
        if !supported_upgrade(rule)
            || !matches!(rule.predicate, SourcePresence::Missing)
            || !matches!(rule.test_domains, SourcePresence::Missing)
            || !rule.additional_fields.fields().is_empty()
        {
            return None;
        }
        let path = rule.path.as_value()?.strip_prefix("system.skills.")?;
        let binding = match path.strip_suffix(".rank") {
            Some(binding) => binding,
            None if rank == Trained => path,
            _ => return None,
        };
        let (producer, prompt) = self.prompt(index, awards::binding_flag(binding)?)?;
        if producer + 1 != index || !matches!(prompt.predicate, SourcePresence::Missing) {
            return None;
        }
        let Choices::ChoiceSetConfig(config) = prompt.choices.as_value()? else {
            return None;
        };
        let rows = self.configured_choice(
            config,
            producer,
            access::description(),
            rule.value.as_value()?,
        )?;
        (matches!(rows.as_slice(),[r] if r.subject==selected_skill())
            && rows.iter().all(|r| {
                r.rank == rank
                    && r.level.is_none()
                    && r.eligibility
                        == Some(prior(&r.subject, GrantComparison::Exact, rank.preceding()))
            }))
        .then_some(rows)
    }

    fn multiple_picks(&self, rest: &str, effects: &[usize; 3], evidence: &mut SourceDecisions) {
        let effect_indices = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(index, rule)| match rule {
                Some(RuleSource::ActiveEffectLike(r))
                    if r.path.as_value()?.starts_with("system.skills.") =>
                {
                    Some(index)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if effect_indices.as_slice() != effects {
            return;
        }
        let &[first, second, third] = effect_indices.as_slice() else {
            return;
        };
        let (Some(mut a), Some(mut b), Some(c)) = (
            self.training_pick(first, Trained),
            self.training_pick(second, Trained),
            self.training_pick(third, Expert),
        ) else {
            return;
        };
        let Some(first_prompt) = a[0].producer else {
            return;
        };
        // Every well-formed declaration must agree with the ordinary reader.
        // Keep its evidence coordinates. Retain any missing-path diagnostic.
        for (index, rows) in [(first, &mut a), (second, &mut b)] {
            let field = format!("/system/rules/{index}");
            let count = evidence.effects.iter().filter(|r| r.field == field).count();
            if count == rows.len() {
                for row in rows {
                    row.field.clone_from(&field);
                }
            } else if count != 0
                || !evidence
                    .diagnostics
                    .iter()
                    .any(|d| d.field == field && d.reason == ProficiencyIssue::UnboundTarget)
            {
                return;
            }
        }
        if !c.iter().all(|r| {
            evidence
                .effects
                .iter()
                .any(|o| o.producer == r.producer && o.subject == r.subject && o.rank == Expert)
        }) {
            return;
        }
        for (position, rows) in [(1, &mut a), (2, &mut b)] {
            for row in rows {
                row.written = Some(rest.into());
                row.grant_key = Some(format!("/system/rules/{first_prompt}:training"));
                row.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
                if position == 2 {
                    let Some(guard) = row.eligibility.take() else {
                        return;
                    };
                    row.eligibility = Some(OutcomeCondition::All(vec![
                        guard,
                        OutcomeCondition::DifferentPick {
                            producer: first_prompt,
                        },
                    ]));
                }
            }
        }
        let fields = [first, second].map(|i| format!("/system/rules/{i}"));
        evidence.effects.retain(|r| !fields.contains(&r.field));
        evidence.effects.extend(a);
        evidence.effects.extend(b);
    }
}
