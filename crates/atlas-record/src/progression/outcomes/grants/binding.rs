//! Replace complete source decisions, before timing and occurrence expansion.
//! This module alone needs the private pending representation.
use super::*;
use crate::progression::access;
use ProficiencyRank as Rank;
use ProficiencySubject as Subject;
use atlas_domain::{
    ProficiencyChange, ProficiencyReplacement, ProficiencyState, ReplacementScope, SkillGroup,
};
use reviewed::evidence::{Award, Fallback, Lesson, Threshold, Training};

fn arity(count: u8) -> Option<Picks> {
    match count {
        0 => Some(Picks::Fixed),
        1 => Some(Picks::One),
        2 => Some(Picks::DistinctPair),
        _ => None,
    }
}

fn subject(name: &str) -> Option<Subject> {
    let group = match name {
        "any_skill" => SkillGroup::AnySkill,
        "any_lore" => SkillGroup::AnyLore,
        "undead_lore" => SkillGroup::UndeadLore,
        _ => return clauses::subject(name),
    };
    Some(Subject::SkillGroup { group })
}

fn subjects(names: &[String]) -> Option<Vec<Subject>> {
    names.iter().map(|s| subject(s)).collect()
}

fn prior(s: &Subject, comparison: GrantComparison, threshold: Threshold) -> OutcomeCondition {
    use ProficiencyState::{Ranked, Untrained};
    let rank = match threshold {
        Threshold::Untrained => Untrained,
        Threshold::Trained => Ranked(Rank::Trained),
        Threshold::Expert => Ranked(Rank::Expert),
        Threshold::Master => Ranked(Rank::Master),
        Threshold::Legendary => Ranked(Rank::Legendary),
    };
    OutcomeCondition::PriorRank {
        subject: s.clone(),
        comparison,
        rank,
    }
}

fn gate(test: &[Subject], when: Option<Threshold>) -> Option<OutcomeCondition> {
    let rank = when?;
    let missing = rank == Threshold::Untrained;
    let cmp = if missing {
        GrantComparison::Exact
    } else {
        GrantComparison::AtLeast
    };
    let mut guards: Vec<_> = test.iter().map(|s| prior(s, cmp, rank)).collect();
    if guards.len() == 1 {
        guards.pop()
    } else if missing {
        Some(OutcomeCondition::Any(guards))
    } else {
        Some(OutcomeCondition::All(guards))
    }
}

fn restrict(row: &mut ProficiencyOutcome, excluded: &[Subject]) {
    row.members = members()
        .filter(|m| {
            !excluded
                .iter()
                .any(|s| matches!(s,Subject::Skill{name} if name==&m.name))
        })
        .collect();
}

fn expand(terms: &[Lesson], clause: &str, excluded: &[Subject]) -> Option<Vec<ProficiencyOutcome>> {
    let mut rows = Vec::new();
    for term in terms {
        let field = term.rule.map_or_else(
            || access::description().into(),
            |i| format!("/system/rules/{i}"),
        );
        for (i, s) in subjects(&term.subjects)?.into_iter().enumerate() {
            let mut row = ProficiencyOutcome::fixed(
                field.clone(),
                s.clone(),
                term.rank.unwrap_or(Rank::Trained),
            );
            row.level = term.level;
            row.selection = term.selection.unwrap_or(OutcomeSelection::Fixed);
            row.producer = term.prompt;
            row.option = match term.option {
                Some(first) => Some(first.checked_add(i)?),
                None => None,
            };
            row.restrictions.clone_from(&term.restrictions);
            if !term.structured {
                row.written = Some(term.clause.as_deref().unwrap_or(clause).into());
            }
            if term.increase {
                row.change = ProficiencyChange::IncreaseOne;
            }
            if let Some(position) = term.position {
                row.decision = Picks::DistinctPair.locator(position);
            }
            if s == selected_skill() {
                match &term.except {
                    Some(names) => restrict(&mut row, &subjects(names)?),
                    None => restrict(&mut row, excluded),
                }
            }
            if let Some(rank) = term.active {
                row.activation = Some(prior(&s, term.comparison?, rank));
            }
            let also = match &term.also_trained {
                Some(name) => Some(prior(
                    &subject(name)?,
                    GrantComparison::AtLeast,
                    Threshold::Trained,
                )),
                None => term
                    .different
                    .map(|producer| OutcomeCondition::DifferentPick { producer }),
            };
            if !term.upgrade_if_trained {
                row.eligibility = if let Some(rank) = term.requires {
                    let first = prior(&s, GrantComparison::Exact, rank);
                    Some(match also {
                        Some(next) => OutcomeCondition::All(vec![first, next]),
                        None => first,
                    })
                } else {
                    also
                };
            } else {
                for (rank, required) in [
                    (Rank::Trained, Threshold::Untrained),
                    (Rank::Expert, Threshold::Trained),
                ] {
                    let mut stage = row.clone();
                    stage.rank = rank;
                    let mut guard = prior(&s, GrantComparison::Exact, required);
                    if rank == Rank::Expert {
                        stage.field = access::description().into();
                        if let Some(other) = &also {
                            guard = OutcomeCondition::All(vec![guard, other.clone()]);
                        }
                    }
                    if row.selection == OutcomeSelection::Automatic {
                        stage.activation = Some(guard);
                    } else {
                        stage.eligibility = Some(guard);
                    }
                    rows.push(stage);
                }
                continue;
            }
            rows.push(row.clone());
            for stage in &term.then {
                row.level = Some(stage.level);
                row.rank = stage.rank;
                rows.push(row.clone());
            }
        }
    }
    Some(rows)
}

// A substitute may be another option in the original prompt. For each
// destination retain only source choices that would leave it available.
fn selected_fallback(
    context: &Context,
    base: &[ProficiencyOutcome],
    rows: &mut Vec<ProficiencyOutcome>,
) -> Option<()> {
    let [pool] = rows.as_slice() else { return None };
    let mut choices = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for entry in base {
        let Subject::Skill { name } = &entry.subject else {
            return None;
        };
        if !names.insert(name) {
            return None;
        }
        let producer = entry.producer?;
        let option = entry.option?;
        let Some(RuleSource::ChoiceSet(prompt)) = context.rules.get(producer)? else {
            return None;
        };
        let Choices::Array(options) = prompt.choices.as_value()? else {
            return None;
        };
        let Value::String(value) = options.get(option)?.value.as_value()? else {
            return None;
        };
        let label_token = match &entry.decision {
            Some(ProficiencyDecision::OptionLabel { token, .. }) => Some(token.clone()),
            _ => None,
        };
        choices.push(OutcomeCondition::All(vec![
            OutcomeCondition::Grant(GrantExpression::Choice {
                producer,
                option,
                value: value.clone(),
                label_token,
                label: None,
                parent: None,
            }),
            prior(&entry.subject, GrantComparison::AtLeast, Threshold::Trained),
        ]));
    }
    let mut result = pool.clone();
    // The general pool is disjoint from the per-option substitutes below.
    result.members.retain(|m| !names.contains(&m.name));
    result.availability = Some(OutcomeCondition::Any(choices.clone()));
    let mut extra = Vec::new();
    for (index, entry) in base.iter().enumerate() {
        let mut other = pool.clone();
        other
            .members
            .retain(|m| matches!(&entry.subject,Subject::Skill{name} if name==&m.name));
        if other.members.is_empty() {
            continue;
        }
        let mut remaining = choices.clone();
        remaining.remove(index);
        other.availability = Some(OutcomeCondition::Any(remaining));
        extra.push(other);
    }
    *rows = vec![result];
    rows.extend(extra);
    Some(())
}

impl Fallback {
    fn bind(
        &self,
        context: &Context,
        base: &[ProficiencyOutcome],
        clause: &str,
    ) -> Option<(ProficiencyReplacement, Picks, Vec<ProficiencyOutcome>)> {
        let affected = match &self.subjects {
            Some(names) => subjects(names)?,
            None => {
                let mut result = Vec::new();
                for e in base {
                    if !result.contains(&e.subject) {
                        result.push(e.subject.clone());
                    }
                }
                result
            }
        };
        let excluded = if self.selected { &[][..] } else { &affected };
        let mut rows = if self.grant.is_empty() {
            let mut row = ProficiencyOutcome::fixed(
                access::description().into(),
                selected_skill(),
                Rank::Trained,
            );
            row.selection = OutcomeSelection::Open;
            row.written = Some(clause.into());
            restrict(&mut row, excluded);
            vec![row]
        } else {
            expand(&self.grant, clause, excluded)?
        };
        if self.selected {
            selected_fallback(context, base, &mut rows)?;
        } else {
            let guard = gate(&affected, self.when);
            for row in &mut rows {
                row.availability.clone_from(&guard);
            }
        }
        Some((
            ProficiencyReplacement {
                scope: if self.affected {
                    ReplacementScope::Affected
                } else {
                    ReplacementScope::Whole
                },
                subjects: affected,
                condition: self.condition.clone(),
            },
            arity(self.picks.unwrap_or(1))?,
            rows,
        ))
    }
}

impl Award {
    // One option can train several subjects. Reuse its prompt and verified
    // source coordinates, including when the printed table corrects a skill.
    fn bundles(&self, original: &[ProficiencyOutcome]) -> Option<Vec<ProficiencyOutcome>> {
        if original.len() != self.options.len() * self.claim.len() {
            return None;
        }
        let mut rows = Vec::new();
        for (option, bundle) in self.options.iter().enumerate() {
            let label = ProficiencyDecision::OptionLabel {
                token: bundle.label.clone(),
                tradition: None,
            };
            for (slot, s) in subjects(&bundle.subjects)?.into_iter().enumerate() {
                if self.claim.is_empty() {
                    let mut row =
                        ProficiencyOutcome::fixed(access::description().into(), s, Rank::Trained);
                    row.selection = OutcomeSelection::Named;
                    row.decision = Some(label.clone());
                    row.written = Some(self.clause.clone());
                    row.option = Some(option);
                    rows.push(row);
                    continue;
                }
                let id = self.claim.get(slot).unwrap_or(self.claim.first()?);
                let witness = original.iter().find(|r| {
                    r.option == Some(option)
                        && rule(r) == Some(*id)
                        && r.decision.as_ref() == Some(&label)
                })?;
                let mut row = witness.clone();
                row.subject = s;
                if slot >= self.claim.len() {
                    row.field = access::description().into();
                    row.written = Some(self.clause.clone());
                }
                row.restrictions.extend(self.restriction.iter().cloned());
                rows.push(row);
            }
        }
        Some(rows)
    }

    fn grant_key(&self) -> String {
        if self.key.starts_with('/') {
            self.key.clone()
        } else {
            format!("{}:{}", access::description(), self.key)
        }
    }

    fn bind(&self, context: &Context, original: Vec<ProficiencyOutcome>) -> Option<Pending> {
        let key = self.grant_key();
        let mut base = if !self.options.is_empty() {
            self.bundles(&original)?
        } else if self.grant.is_empty() {
            original
        } else {
            let rows = expand(&self.grant, &self.clause, &[])?;
            let same = |a: &ProficiencyOutcome, b: &ProficiencyOutcome| {
                a.field == b.field
                    && a.option == b.option
                    && a.producer == b.producer
                    && a.subject == b.subject
            };
            if original.iter().any(|o| !rows.iter().any(|r| same(o, r)))
                || rows
                    .iter()
                    .any(|r| rule(r).is_some() && !original.iter().any(|o| same(o, r)))
            {
                return None;
            }
            rows
        };
        if base.is_empty() {
            return None;
        }
        if let Some(guard) = gate(&subjects(&self.test)?, self.when) {
            for row in &mut base {
                row.availability = Some(guard.clone());
            }
        }
        let mut substitute = match &self.fallback {
            Some(f) => Some(f.bind(context, &base, &self.clause)?),
            None => None,
        };
        if let Some(pair) = &self.with_replacement {
            for row in base
                .iter_mut()
                .chain(substitute.iter_mut().flat_map(|(_, _, rows)| rows))
            {
                row.with_replacement = Some(Box::new(pair.clone()));
            }
        }
        Some(Pending {
            equipment: vec![],
            key,
            inherited_from: None,
            picks: arity(self.picks)?,
            base,
            substitute,
        })
    }
}

fn rule(row: &ProficiencyOutcome) -> Option<usize> {
    row.field.strip_prefix("/system/rules/")?.parse().ok()
}
mod inputs;
use inputs::path;

impl Training {
    fn compose(&self, context: &Context, source: &Decisions) -> Option<Vec<Pending>> {
        // Resolve against one immutable snapshot. A partial claim on a
        // multi-row decision is ambiguous and cannot be published.
        let mut slots = std::collections::BTreeMap::new();
        let mut consumed = std::collections::BTreeSet::new();
        let mut appended = Vec::new();
        for declared in &self.award {
            let award = declared.relocate(context)?;
            let mut first = None;
            let mut found = std::collections::BTreeSet::new();
            let mut original = Vec::new();
            for (i, decision) in source.0.iter().enumerate() {
                if !decision
                    .base
                    .iter()
                    .filter_map(rule)
                    .any(|id| award.claim.contains(&id))
                {
                    continue;
                }
                if decision.inherited_from.is_some()
                    || decision.substitute.is_some()
                    || !consumed.insert(i)
                {
                    return None;
                }
                for row in &decision.base {
                    let id = rule(row)?;
                    if !award.claim.contains(&id) {
                        return None;
                    }
                    found.insert(id);
                    original.push(row.clone());
                }
                first.get_or_insert(i);
            }
            if found.len() != award.claim.len() {
                return None;
            }
            let bound = award.bind(context, original)?;
            if award.written_choice()
                && source
                    .iter()
                    .any(|existing| bound.base.iter().any(|row| row.subject == existing.subject))
            {
                return None;
            }
            if let Some(i) = first {
                slots.insert(i, bound);
            } else {
                appended.push(bound);
            }
        }
        let mut result = Vec::new();
        for (i, decision) in source.0.iter().enumerate() {
            if let Some(replacement) = slots.remove(&i) {
                result.push(replacement);
            } else if !consumed.contains(&i) {
                result.push(decision.clone());
            }
        }
        result.extend(appended);
        Some(result)
    }
}
impl Context<'_> {
    pub(in crate::progression::outcomes) fn training(&self, evidence: &mut SourceDecisions) {
        let Some(training) = reviewed::CATALOG
            .as_ref()
            .ok()
            .and_then(|m| m.get(self.record.key()))
            .and_then(|entry| entry.training.as_ref())
        else {
            return;
        };
        training.apply(self, evidence);
    }
}

impl Training {
    fn apply(&self, context: &Context, evidence: &mut SourceDecisions) {
        if self.verified(context)
            && let Some(result) = self.compose(context, &evidence.grants)
        {
            evidence.grants.0 = result;
            return;
        }
        // A rule may have changed its path. When its producer is
        // intact, a different prompt awarding a different rank is an
        // independent decision. Do not identify replacements by ordinal.
        let mut missing = Vec::new();
        for award in &self.award {
            for (&id, name) in award.claim.iter().zip(&award.paths) {
                if (0..context.rules.len()).any(|i| path(context, i) == Some(name)) {
                    continue;
                }
                let lesson = award.grant.iter().find(|term| term.rule == Some(id));
                if lesson.is_some_and(|term| term.structured) {
                    continue;
                }
                let rank = lesson.and_then(|term| term.rank).unwrap_or(Rank::Trained);
                let producer = award.prompts.iter().find(|p| p.referenced_by(name));
                let intact=producer.is_some_and(|p|context.rules.iter().any(
                    |r|matches!(r,Some(RuleSource::ChoiceSet(c)) if c.flag.as_value()==Some(&p.flag))));
                missing.push((rank, intact));
            }
        }
        let mut conflicts = std::collections::BTreeSet::new();
        evidence.grants.0.retain(|pending| {
            let claimed = pending.base.iter().any(|row| {
                rule(row).and_then(|i| path(context, i)).is_some_and(|p| {
                    self.reserved(p)
                        || ((p.starts_with("system.skills.") && p.ends_with(".rank")
                            || p.starts_with("{item|flags.system.rulesSelections."))
                            && missing.iter().any(|&(rank, intact)| {
                                !intact || row.producer.is_none() || row.rank == rank
                            }))
                })
            });
            // A fixed structured co-award can have evidence independent of
            // the stale choice. Never keep a partial or conditional prompt.
            let independent = claimed
                && pending.picks == Picks::Fixed
                && pending.base.iter().all(|r| {
                    self.award.iter().any(|a| {
                        a.grant.iter().any(|term| {
                            term.structured
                                && term
                                    .rule
                                    .and_then(|id| a.claim.iter().position(|i| *i == id))
                                    .is_some_and(|slot| {
                                        rule(r).and_then(|i| path(context, i))
                                            == Some(a.paths[slot].as_str())
                                    })
                                && term.selection.is_none()
                                && term
                                    .subjects
                                    .iter()
                                    .any(|s| subject(s).as_ref() == Some(&r.subject))
                        })
                    })
                });
            if independent {
                return true;
            }
            if claimed {
                conflicts.extend(pending.base.iter().map(|r| r.field.clone()));
            }
            !claimed
        });
        for field in conflicts {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field,
                reason: ProficiencyIssue::Conflict,
            });
        }
        evidence.diagnostics.push(ProficiencyDiagnostic {
            field: access::description().into(),
            reason: ProficiencyIssue::MissingWitness,
        });
    }
}

/// The exact linked grant can use this choice only if the whole reviewed
/// decision survived binding, with no prior or temporary qualifications.
pub(in crate::progression) fn written_coaward(
    record: &SourceBackedRecord,
    field: &str,
    target: &atlas_domain::RecordKey,
    name: &str,
) -> Option<crate::progression::subjects::SkillChoiceGrant> {
    let input = reviewed::CATALOG
        .as_ref()
        .ok()?
        .get(record.key())?
        .training
        .as_ref()?;
    let award = input
        .award
        .iter()
        .find(|a| a.coaward.as_ref() == Some(target))?;
    if !access::qualification::unique_declaration(record, Some(target), name, field) {
        return None;
    }
    let key = award.grant_key();
    let grants = proficiency_evidence(record).grants;
    let grant = grants.into_iter().find(|g| g.key == key)?;
    let [choice] = grant.alternatives.as_slice() else {
        return None;
    };
    if choice.picks != 1
        || choice.effects.len() != award.options.len()
        || !choice.effects.iter().all(|b| {
            let row = &b.effect;
            row.lifetime.supports_permanent_training()
                && row.availability.is_none()
                && row.activation.is_none()
                && row.eligibility.is_none()
                && row.level.is_none()
                && row.rank == Rank::Trained
                && row.with_replacement.is_none()
        })
    {
        return None;
    }
    Some(crate::progression::subjects::SkillChoiceGrant {
        producer: None,
        options: choice
            .effects
            .iter()
            .map(|b| b.effect.subject.clone())
            .collect(),
        rank: Rank::Trained,
        field: access::description().into(),
    })
}

#[cfg(test)]
mod tests;
