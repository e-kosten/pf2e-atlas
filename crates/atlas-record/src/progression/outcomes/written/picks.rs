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
            Rule::SkillChoice {
                skills,
                picks,
                rank,
                effect,
                conflict,
                replacement,
                additional,
                shared,
                prior: input,
                required,
            } => {
                if !valid {
                    evidence.diagnostics.push(missing());
                    return;
                }
                if let Some(index) = effect {
                    let path = format!("/system/rules/{index}");
                    let existing = evidence
                        .effects
                        .iter_mut()
                        .filter(|p| p.field == path)
                        .collect::<Vec<_>>();
                    if existing.len() != skills.len()
                        || !skills.iter().all(|skill| {
                            existing.iter().any(|p| {
                                p.subject
                                    == Subject::Skill {
                                        name: skill.clone(),
                                    }
                                    && p.rank == *rank
                                    && p.level.is_none()
                                    && p.eligibility.is_none()
                                    && p.activation.is_none()
                                    && p.availability.is_none()
                                    && (skills.len() == 1
                                        || p.producer.is_some() && p.option.is_some())
                            })
                        })
                    {
                        evidence.effects.retain(|p| p.field != path);
                        evidence.diagnostics.push(ProficiencyDiagnostic {
                            field: path,
                            reason: ProficiencyIssue::Conflict,
                        });
                        return;
                    }
                    for p in existing {
                        p.grant_key = Some(key.clone());
                        p.written = Some(clause.clone());
                        p.selection = Named;
                    }
                } else {
                    if let Some(i) = conflict {
                        if !evidence.diagnostics.iter().any(|d| {
                            d.field == format!("/system/rules/{i}")
                                && d.reason == ProficiencyIssue::Conflict
                        }) {
                            evidence.diagnostics.push(missing());
                            return;
                        }
                    } else if !evidence.effects.is_empty() || !evidence.diagnostics.is_empty() {
                        evidence.diagnostics.push(missing());
                        return;
                    }
                    for position in 1..=*picks {
                        for (i, name) in skills.iter().enumerate() {
                            let mut p = grant(clause, Subject::Skill { name: name.clone() }, *rank);
                            p.selection = Named;
                            p.option = Some(i);
                            p.grant_key = Some(key.clone());
                            p.decision = pick(position, *picks);
                            evidence.effects.push(p);
                        }
                    }
                }
                evidence.domains.insert(
                    key.clone(),
                    members().filter(|m| !skills.contains(&m.name)).collect(),
                );
                for position in 1..=*picks {
                    let mut p = grant(clause, selected_skill(), *rank);
                    p.selection = Open;
                    p.grant_key = Some(key.clone());
                    p.decision = pick(position, *picks);
                    if required.is_none() {
                        p.restrictions.push(replacement.clone());
                    }
                    if let Some(before) = input {
                        p.eligibility =
                            Some(prior(&p.subject, GrantComparison::Exact, Ranked(*before)))
                    }
                    if let Some(minimum) = required {
                        p.availability = Some(OutcomeCondition::All(
                            skills
                                .iter()
                                .map(|s| {
                                    prior(
                                        &Subject::Skill { name: s.clone() },
                                        GrantComparison::AtLeast,
                                        Ranked(*minimum),
                                    )
                                })
                                .collect(),
                        ))
                    }
                    evidence.effects.push(p);
                }
                if let Some(name) = shared
                    && let Some(award) = evidence.effects.iter_mut().find(|p| {
                        p.subject == (Subject::Skill { name: name.clone() })
                            && p.rank == *rank
                            && p.selection == OutcomeSelection::Fixed
                    })
                {
                    award.restrictions.push(replacement.clone());
                }
                if *additional {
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
