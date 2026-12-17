//! Distinct picks with a shared schedule or a separate Expert choice.
use super::*;

pub(super) const PICK_LORE: &str = "Pick two of the following Lore skills: ";
const SCHEDULE: &str = "At 2nd level, you gain expert proficiency in these Lore skills; at 7th level, you gain master proficiency in these Lore skills; and at 15th level, you gain legendary proficiency in them.";
pub(super) const TRAINING: &str = "You become trained in two skills you are not already trained in, become an expert in one skill you are currently trained in, learn one common language you do not already know, and gain any one general feat that you meet the prerequisites for.";

pub(super) fn schedule(rest: &str, evidence: &mut ProficiencyEvidence) {
    let Some(names) = rest
        .strip_prefix(PICK_LORE)
        .and_then(|s| s.strip_suffix(SCHEDULE))
        .and_then(|s| s.strip_suffix(". "))
    else {
        return;
    };
    let Some((names, last)) = names.rsplit_once(", or ") else {
        return;
    };
    let Some(subjects) = names
        .split(", ")
        .chain([last])
        .map(subject)
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    if subjects.len() < 3
        || subjects
            .iter()
            .enumerate()
            .any(|(i, s)| !matches!(s, Subject::Lore { .. }) || subjects[..i].contains(s))
        || evidence
            .outcomes
            .iter()
            .any(|row| subjects.contains(&row.subject))
        || !evidence.diagnostics.is_empty()
    {
        return;
    }
    // The source specifies a choice and its later ranks, but no initial grant.
    for (option, skill) in subjects.iter().enumerate() {
        for position in [1, 2] {
            for (level, rank) in [
                (2, Expert),
                (7, ProficiencyRank::Master),
                (15, ProficiencyRank::Legendary),
            ] {
                let mut row = grant(rest, skill.clone(), rank);
                row.selection = Named;
                row.option = Some(option);
                row.level = Some(level);
                row.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
                evidence.outcomes.push(row);
            }
        }
    }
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
        (rows.len() == STANDARD_SKILLS.len()
            && rows.iter().all(|r| {
                r.rank == rank
                    && r.level.is_none()
                    && r.eligibility
                        == Some(prior(&r.subject, GrantComparison::Exact, rank.preceding()))
            }))
        .then_some(rows)
    }

    pub(super) fn multiple_picks(&self, rest: &str, evidence: &mut ProficiencyEvidence) {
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
            let count = evidence
                .outcomes
                .iter()
                .filter(|r| r.field == field)
                .count();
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
                .outcomes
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
                    let (Some(guard), Some(option), Subject::Skill { name }) =
                        (row.eligibility.take(), row.option, &row.subject)
                    else {
                        return;
                    };
                    let excluded = OutcomeCondition::Grant(GrantExpression::Choice {
                        producer: first_prompt,
                        option,
                        value: name.to_ascii_lowercase(),
                        label: None,
                        label_token: None,
                        parent: None,
                    });
                    row.eligibility = Some(OutcomeCondition::All(vec![
                        guard,
                        OutcomeCondition::Not(Box::new(excluded)),
                    ]));
                }
            }
        }
        let fields = [first, second].map(|i| format!("/system/rules/{i}"));
        evidence.outcomes.retain(|r| !fields.contains(&r.field));
        evidence.outcomes.extend(a);
        evidence.outcomes.extend(b);
    }
}
