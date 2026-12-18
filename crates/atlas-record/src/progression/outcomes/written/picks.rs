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
            Rule::TrainingPicks => {
                if valid {
                    self.multiple_picks(clause, evidence)
                } else {
                    evidence.diagnostics.push(missing())
                }
            }
            Rule::ScheduledTraining {
                eligible,
                restriction,
                expert,
            } => {
                if !valid
                    || !self
                        .description()
                        .and_then(|text| reviewed::sentence(text, clause))
                        .is_some_and(independent_tail)
                {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let lore = Subject::SkillGroup {
                    group: atlas_domain::SkillGroup::AnyLore,
                };
                for (slot, subject) in [lore, selected_skill()].into_iter().enumerate() {
                    // A separately evidenced grant cannot veto this choice.
                    // Changed automation for the same pick needs review.
                    if evidence.grants.iter().any(|p| p.subject == subject)
                        || self.disputed_target(evidence, subject == selected_skill(), |s| {
                            s == &subject
                        })
                    {
                        evidence.diagnostics.push(missing());
                        continue;
                    }
                    let mut base = grant(clause, subject, Trained);
                    base.selection = Open;
                    if !base.members.is_empty() {
                        base.members.retain(|m| eligible.contains(&m.name));
                        base.restrictions.push(format!("Choose {restriction}."));
                    }
                    let mut later = base.clone();
                    later.rank = Expert;
                    later.level = Some(*expert);
                    evidence
                        .grants
                        .declare(format!("{key}:{slot}"), Picks::One, [base, later]);
                }
            }
            Rule::LoreSchedule {
                names,
                picks,
                stages,
            } => {
                if !valid
                    || self.disputed_target(evidence, true, |s| matches!(s,Subject::Lore {name} if names.iter().any(|n| n.eq_ignore_ascii_case(name))))
                    || evidence
                        .grants
                        .iter()
                        .any(|r| matches!(&r.subject,Subject::Lore{name} if names.contains(name)))
                {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let kind = if *picks == 2 {
                    Picks::DistinctPair
                } else if names.len() == 1 {
                    Picks::Fixed
                } else {
                    Picks::One
                };
                for (i, name) in names.iter().enumerate() {
                    for position in 1..=*picks {
                        for stage in stages {
                            let mut p =
                                grant(clause, Subject::Lore { name: name.clone() }, stage.rank);
                            p.level = stage.level;

                            if names.len() > 1 {
                                p.selection = Named;
                                p.option = Some(i)
                            }
                            p.decision = kind.locator(position);
                            evidence.grants.contribute(key.clone(), kind, p);
                        }
                    }
                }
            }
            Rule::ConditionalPicks { group, picks } => {
                if !valid || self.overlaps_choice(evidence, &[]) {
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
                        p.decision = Picks::DistinctPair.locator(position);

                        evidence
                            .grants
                            .contribute(key.clone(), Picks::DistinctPair, p);
                    }
                }
            }
            Rule::CorrectedChoice { skills, .. } => {
                // Supply only the missing choice. The ordinary replacement
                // binder verifies the other awards and their common scope.
                let disputed = evidence
                    .diagnostics
                    .iter()
                    .filter(|d| {
                        let Some(i) = d
                            .field
                            .strip_prefix("/system/rules/")
                            .and_then(|s| s.parse::<usize>().ok())
                        else {
                            return false;
                        };
                        d.reason == ProficiencyIssue::Conflict
                            && matches!(
                    self.rules.get(i), Some(Some(RuleSource::ActiveEffectLike(rule)))
                        if self.disputed_training(i, rule))
                    })
                    .count();
                if !valid || disputed != 1 {
                    // A stale correction is a catalog maintenance issue.
                    // Leave independent source diagnostics intact.
                    return;
                }
                for (i, name) in skills.iter().enumerate() {
                    let mut p = grant(clause, Subject::Skill { name: name.clone() }, Trained);

                    p.selection = Named;
                    p.option = Some(i);
                    evidence.grants.contribute(key.clone(), Picks::One, p);
                }
            }
            Rule::AlternateSkills {
                skills,
                picks,
                rank,
                prior: input,
            } => {
                let subjects = skills
                    .iter()
                    .map(|name| Subject::Skill { name: name.clone() })
                    .collect::<Vec<_>>();
                if !valid || self.overlaps_choice(evidence, &subjects) {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let Some((last, rest)) = skills.split_last() else {
                    evidence.diagnostics.push(missing());
                    return;
                };
                let standing = match rank {
                    Trained => "trained",
                    Expert => "an expert",
                    ProficiencyRank::Master => "a master",
                    ProficiencyRank::Legendary => "legendary",
                };
                let condition = format!(
                    "you were already {standing} in {} and {last}",
                    rest.join(", ")
                );
                let (change, template) = replacement(
                    clause,
                    *rank,
                    subjects.clone(),
                    ReplacementScope::Whole,
                    condition,
                    selected_skill(),
                );
                let selection = if *picks == 1 {
                    Picks::One
                } else {
                    Picks::DistinctPair
                };
                let mut others = Vec::new();
                for position in 1..=*picks {
                    for (i, subject) in subjects.iter().enumerate() {
                        let mut p = grant(clause, subject.clone(), *rank);
                        p.selection = Named;
                        p.option = Some(i);

                        p.decision = selection.locator(position);
                        evidence.grants.contribute(key.clone(), selection, p);
                    }
                    let mut p = template.clone();
                    p.decision = selection.locator(position);
                    p.eligibility = Some(prior(&p.subject, GrantComparison::Exact, Ranked(*input)));
                    p.availability = Some(OutcomeCondition::All(
                        subjects
                            .iter()
                            .map(|s| prior(s, GrantComparison::AtLeast, Ranked(*rank)))
                            .collect(),
                    ));
                    others.push(p);
                }
                evidence.grants.substitute(&key, selection, change, others);
            }
            Rule::OtherSkill {
                skills,
                additional: bonus,
            } => {
                // One prompt must witness the entire named choice. An
                // unrelated effect may move its field without changing it.
                let candidates = evidence
                    .grants
                    .located()
                    .filter(|(_, p)| {
                        training_option(p, skills, *bonus)
                            && matches!(&p.subject, Subject::Skill{name} if skills.contains(name))
                    })
                    .collect::<Vec<_>>();
                let [(i, a), (j, b)] = candidates.as_slice() else {
                    evidence.diagnostics.push(missing());
                    return;
                };
                if !valid
                    || a.subject == b.subject
                    || a.field != b.field
                    || a.producer != b.producer
                    || a.option == b.option
                {
                    evidence.diagnostics.push(missing());
                    return;
                }
                let subjects = vec![a.subject.clone(), b.subject.clone()];
                if !evidence
                    .grants
                    .join(&key, &[*i, *j], Picks::One, |mut rows| {
                        for row in &mut rows {
                            row.written = Some(clause.clone());
                        }
                        rows
                    })
                {
                    return;
                }
                replacements::substitute_prior(
                    evidence,
                    &key,
                    clause,
                    subjects,
                    &format!("both {}", skills.join(" and ")),
                    selected_skill(),
                );
                if *bonus {
                    let mut p = grant(clause, selected_skill(), Trained);

                    p.selection = Open;
                    evidence
                        .grants
                        .declare(format!("{key}:additional"), Picks::One, [p]);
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
        || p.level.is_some()
        || p.lifetime != atlas_domain::GrantLifetime::Permanent
        || p.increase_from().is_some()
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

impl Context<'_> {
    /// Bind exactly three distinct prompts and matching effects for
    /// the written award. One training effect may target the skill object,
    /// not its rank. In that case the sentence supplies the missing grant.
    fn training_pick(&self, index: usize, rank: ProficiencyRank) -> Option<ProficiencyOutcome> {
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
        if !matches!(prompt.predicate, SourcePresence::Missing) {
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
        let [row]: [ProficiencyOutcome; 1] = rows.try_into().ok()?;
        (row.subject == selected_skill()
            && row.rank == rank
            && row.level.is_none()
            && row.eligibility
                == Some(prior(
                    &row.subject,
                    GrantComparison::Exact,
                    rank.preceding(),
                )))
        .then_some(row)
    }

    fn multiple_picks(&self, rest: &str, evidence: &mut SourceDecisions) {
        let candidates = |rank| {
            let mut picks = (0..self.rules.len())
                .filter_map(|i| Some((i, self.training_pick(i, rank)?)))
                .collect::<Vec<_>>();
            picks.sort_by_key(|(_, row)| row.producer);
            picks
        };
        let Ok([(first, mut a), (second, mut b)]): Result<[_; 2], _> =
            candidates(Trained).try_into()
        else {
            return;
        };
        let Ok([(third, mut c)]): Result<[_; 1], _> = candidates(Expert).try_into() else {
            return;
        };
        let (Some(first_prompt), Some(second_prompt), Some(expert_prompt)) =
            (a.producer, b.producer, c.producer)
        else {
            return;
        };
        if first_prompt == second_prompt || [first_prompt, second_prompt].contains(&expert_prompt) {
            return;
        }
        // Verify every well-formed declaration against the ordinary reader.
        // Only training may have the documented missing rank suffix.
        let mut positions = Vec::new();
        for (index, row) in [(first, &mut a), (second, &mut b), (third, &mut c)] {
            let field = format!("/system/rules/{index}");
            let mut found = evidence.grants.located().filter(|(_, r)| r.field == field);
            if let Some((i, existing)) = found.next() {
                if found.next().is_some()
                    || existing.producer != row.producer
                    || existing.subject != row.subject
                    || existing.rank != row.rank
                    || existing.eligibility != row.eligibility
                {
                    return;
                }
                if row.rank == Trained {
                    positions.push(i);
                    row.field = field;
                }
            } else if row.rank != Trained
                || !evidence
                    .diagnostics
                    .iter()
                    .any(|d| d.field == field && d.reason == ProficiencyIssue::UnboundTarget)
            {
                return;
            }
        }
        for (position, row) in [(1, &mut a), (2, &mut b)] {
            row.written = Some(rest.into());
            row.decision = Picks::DistinctPair.locator(position);
        }
        let Some(guard) = b.eligibility.take() else {
            return;
        };
        b.eligibility = Some(OutcomeCondition::All(vec![
            guard,
            OutcomeCondition::DifferentPick {
                producer: first_prompt,
            },
        ]));
        evidence.grants.join(
            &format!("/system/rules/{first_prompt}:training"),
            &positions,
            Picks::DistinctPair,
            |_| vec![a, b],
        );
    }
}
