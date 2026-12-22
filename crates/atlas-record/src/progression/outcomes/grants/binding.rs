//! Replace complete source decisions, before timing and occurrence expansion.
//! This module alone needs the private pending representation.
use super::*;
use crate::progression::access;
use ProficiencyRank as Rank;
use ProficiencySubject as Subject;
use atlas_domain::GuardTest;
use atlas_domain::{
    ProficiencyChange, ProficiencyReplacement, ProficiencyState, ReplacementScope, SkillGroup,
};
use reviewed::evidence::{
    Award, AwardKey, Fallback, Lesson, LessonRank, Threshold, Training, prompt_flag,
};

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

fn prior(s: &Subject, comparison: GrantComparison, threshold: Threshold) -> ActivationCondition {
    use ProficiencyState::{Ranked, Untrained};
    let rank = match threshold {
        Threshold::Untrained => Untrained,
        Threshold::Trained => Ranked(Rank::Trained),
        Threshold::Expert => Ranked(Rank::Expert),
        Threshold::Master => Ranked(Rank::Master),
        Threshold::Legendary => Ranked(Rank::Legendary),
    };
    ActivationCondition::Test(GuardTest::PriorRank {
        subject: s.clone(),
        comparison,
        rank,
    })
}

fn gate(test: &[Subject], when: Option<Threshold>) -> Option<ActivationCondition> {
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
        Some(ActivationCondition::Any(guards))
    } else {
        Some(ActivationCondition::All(guards))
    }
}

fn restrict(row: &mut PendingRank, excluded: &[Subject]) {
    row.members = members()
        .filter(|m| {
            !excluded
                .iter()
                .any(|s| matches!(s,Subject::Skill{name} if name==&m.name))
        })
        .collect();
}

fn expand(
    inputs: &Inputs,
    fields: &[&str],
    terms: &[Lesson],
    clause: &str,
    excluded: &[Subject],
) -> Option<Vec<PendingRank>> {
    let mut rows = Vec::new();
    for term in terms {
        let field = match term.source {
            Some(slot) => *fields.get(slot)?,
            None => access::description(),
        };
        let producer = match &term.prompt {
            Some(flag) => Some(inputs.prompt(flag)?),
            None => None,
        };
        for (i, s) in subjects(&term.subjects)?.into_iter().enumerate() {
            let mut row = PendingRank::fixed(field.into(), s.clone(), term.rank.base());
            row.effect.level = term.level;
            row.effect.selection = term.selection.unwrap_or(OutcomeSelection::Fixed);
            row.effect.producer = producer;
            row.effect.option = match term.option {
                Some(first) => Some(first.checked_add(i)?),
                None => None,
            };
            row.effect.restrictions.clone_from(&term.restrictions);
            if !term.structured {
                row.effect.written = Some(term.clause.as_deref().unwrap_or(clause).into());
            }
            if term.increase {
                row.effect.change = ProficiencyChange::IncreaseOne;
            }
            if let Some(position) = term.position {
                row.effect.decision = Picks::DistinctPair.locator(position);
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
                None => match &term.different {
                    Some(flag) => Some(ActivationCondition::Test(GuardTest::DifferentPick {
                        producer: inputs.prompt(flag)?,
                    })),
                    None => None,
                },
            };
            if let LessonRank::Fixed(_) = term.rank {
                row.effect.eligibility = if let Some(rank) = term.requires {
                    let first = prior(&s, GrantComparison::Exact, rank);
                    Some(match also {
                        Some(next) => ActivationCondition::All(vec![first, next]),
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
                    stage.effect.rank = rank;
                    let mut guard = prior(&s, GrantComparison::Exact, required);
                    if rank == Rank::Expert {
                        stage.effect.field = access::description().into();
                        if let Some(other) = &also {
                            guard = ActivationCondition::All(vec![guard, other.clone()]);
                        }
                    }
                    if row.effect.selection == OutcomeSelection::Automatic {
                        stage.activation = Some(guard);
                    } else {
                        stage.effect.eligibility = Some(guard);
                    }
                    rows.push(stage);
                }
                continue;
            }
            rows.push(row.clone());
            for stage in &term.then {
                row.effect.level = Some(stage.level);
                row.effect.rank = stage.rank;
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
    base: &[PendingRank],
    rows: &mut Vec<PendingRank>,
) -> Option<()> {
    let [pool] = rows.as_slice() else { return None };
    let mut choices = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for entry in base {
        let Subject::Skill { name } = &entry.effect.subject else {
            return None;
        };
        if !names.insert(name) {
            return None;
        }
        let producer = entry.effect.producer?;
        let option = entry.effect.option?;
        let Some(RuleSource::ChoiceSet(prompt)) = context.rules.slots.get(producer)? else {
            return None;
        };
        let Choices::Array(options) = prompt.choices.as_value()? else {
            return None;
        };
        let Value::String(value) = options.get(option)?.value.as_value()? else {
            return None;
        };
        let label_token = match &entry.effect.decision {
            Some(ProficiencyDecision::OptionLabel { token, .. }) => Some(token.clone()),
            _ => None,
        };
        choices.push(ActivationCondition::All(vec![
            ActivationCondition::Test(GuardTest::Choice {
                producer,
                option,
                value: value.clone(),
                label_token,
                label: None,
                parent: None,
            }),
            prior(
                &entry.effect.subject,
                GrantComparison::AtLeast,
                Threshold::Trained,
            ),
        ]));
    }
    let mut result = pool.clone();
    // The general pool is disjoint from the per-option substitutes below.
    result.members.retain(|m| !names.contains(&m.name));
    result.availability = Some(ActivationCondition::Any(choices.clone()));
    let mut extra = Vec::new();
    for (index, entry) in base.iter().enumerate() {
        let mut other = pool.clone();
        other
            .members
            .retain(|m| matches!(&entry.effect.subject,Subject::Skill{name} if name==&m.name));
        if other.members.is_empty() {
            continue;
        }
        let mut remaining = choices.clone();
        remaining.remove(index);
        other.availability = Some(ActivationCondition::Any(remaining));
        extra.push(other);
    }
    *rows = vec![result];
    rows.extend(extra);
    Some(())
}

impl Fallback {
    fn bind(
        &self,
        inputs: &Inputs,
        fields: &[&str],
        context: &Context,
        base: &[PendingRank],
        clause: &str,
    ) -> Option<(ProficiencyReplacement, Picks, Vec<PendingRank>)> {
        let affected = match &self.subjects {
            Some(names) => subjects(names)?,
            None => {
                let mut result = Vec::new();
                for e in base {
                    if !result.contains(&e.effect.subject) {
                        result.push(e.effect.subject.clone());
                    }
                }
                result
            }
        };
        let excluded = if self.selected { &[][..] } else { &affected };
        let mut rows = if self.grant.is_empty() {
            let mut row = PendingRank::fixed(
                access::description().into(),
                selected_skill(),
                Rank::Trained,
            );
            row.effect.selection = OutcomeSelection::Open;
            row.effect.written = Some(clause.into());
            restrict(&mut row, excluded);
            vec![row]
        } else {
            expand(inputs, fields, &self.grant, clause, excluded)?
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
    fn bundles(&self, fields: &[&str], original: &[PendingRank]) -> Option<Vec<PendingRank>> {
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
                        PendingRank::fixed(access::description().into(), s, Rank::Trained);
                    row.effect.selection = OutcomeSelection::Named;
                    row.effect.decision = Some(label.clone());
                    row.effect.written = Some(self.clause.clone());
                    row.effect.option = Some(option);
                    rows.push(row);
                    continue;
                }
                let id = fields.get(slot).unwrap_or(fields.first()?);
                let witness = original.iter().find(|r| {
                    r.effect.option == Some(option)
                        && r.effect.field == *id
                        && r.effect.decision.as_ref() == Some(&label)
                })?;
                let mut row = witness.clone();
                row.effect.subject = s;
                if slot >= self.claim.len() {
                    row.effect.field = access::description().into();
                    row.effect.written = Some(self.clause.clone());
                }
                row.effect
                    .restrictions
                    .extend(self.restriction.iter().cloned());
                rows.push(row);
            }
        }
        Some(rows)
    }

    fn grant_key(&self, rules: &RuleInputs<'_>) -> Option<String> {
        Some(match &self.key {
            AwardKey::Description(suffix) => format!("{}:{suffix}", access::description()),
            AwardKey::Producer { prompt } => {
                format!("/system/rules/{}:training", rules.prompt(prompt)?.0)
            }
        })
    }

    fn bind(
        &self,
        context: &Context,
        inputs: &Inputs,
        fields: &[&str],
        original: Vec<PendingRank>,
    ) -> Option<Pending> {
        let key = self.grant_key(context.rules)?;
        let mut base = if !self.options.is_empty() {
            self.bundles(fields, &original)?
        } else if self.grant.is_empty() {
            original
        } else {
            let rows = expand(inputs, fields, &self.grant, &self.clause, &[])?;
            let same = |a: &PendingRank, b: &PendingRank| {
                a.effect.field == b.effect.field
                    && a.effect.option == b.effect.option
                    && a.effect.producer == b.effect.producer
                    && a.effect.subject == b.effect.subject
            };
            if original.iter().any(|o| !rows.iter().any(|r| same(o, r)))
                || rows.iter().any(|r| {
                    fields.contains(&r.effect.field.as_str())
                        && !original.iter().any(|o| same(o, r))
                })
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
            Some(f) => Some(f.bind(inputs, fields, context, &base, &self.clause)?),
            None => None,
        };
        if let Some(pair) = &self.with_replacement {
            for row in base
                .iter_mut()
                .chain(substitute.iter_mut().flat_map(|(_, _, rows)| rows))
            {
                row.effect.with_replacement = Some(Box::new(pair.clone()));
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

mod inputs;
use inputs::Inputs;
use std::collections::{BTreeMap, BTreeSet};

impl Training {
    fn compose(
        &self,
        context: &Context,
        inputs: &Inputs,
        source: &Decisions,
    ) -> Option<Vec<Pending>> {
        // Match whole decisions once, before changing any position.
        let fields = self
            .award
            .iter()
            .map(|a| inputs.fields(a))
            .collect::<Option<Vec<_>>>()?;
        let owners = fields
            .iter()
            .enumerate()
            .flat_map(|(award, slots)| slots.iter().map(move |field| (*field, award)))
            .collect::<BTreeMap<_, _>>();
        let mut grouped = vec![Vec::new(); self.award.len()];
        let mut first = vec![None; self.award.len()];
        let mut retained = BTreeMap::new();
        for (index, decision) in source.0.iter().enumerate() {
            let Some(&id) = decision
                .base
                .iter()
                .find_map(|r| owners.get(r.effect.field.as_str()))
            else {
                retained.insert(index, decision.clone());
                continue;
            };
            if decision.inherited_from.is_some()
                || decision.substitute.is_some()
                || !decision
                    .base
                    .iter()
                    .all(|r| owners.get(r.effect.field.as_str()) == Some(&id))
            {
                return None;
            }
            first[id].get_or_insert(index);
            grouped[id].extend_from_slice(&decision.base);
        }
        for (i, (award, original)) in self.award.iter().zip(grouped).enumerate() {
            if fields[i]
                .iter()
                .any(|f| !original.iter().any(|r| r.effect.field == *f))
            {
                return None;
            }
            let bound = award.bind(context, inputs, &fields[i], original)?;
            if award.written_choice()
                && source.iter().any(|existing| {
                    bound
                        .base
                        .iter()
                        .any(|r| r.effect.subject == existing.effect.subject)
                })
            {
                return None;
            }
            retained.insert(first[i].unwrap_or(source.0.len() + i), bound);
        }
        Some(retained.into_values().collect())
    }
}
/// Resolve the declaration before scanning consumers. A failed declaration
/// reserves the original fields even if the replacement cannot be composed.
pub(in crate::progression::outcomes) struct Binding<'a> {
    review: &'a Training,
    inputs: Inputs<'a>,
    verified: bool,
    reserved: BTreeSet<usize>,
    conflicts: BTreeSet<usize>,
    independent: BTreeMap<usize, (Rank, Rank)>,
    blocked: BTreeSet<usize>,
}

impl Context<'_> {
    pub(in crate::progression::outcomes) fn training(&self) -> Option<Binding<'_>> {
        let review = reviewed::CATALOG
            .as_ref()
            .ok()?
            .get(self.record.key())?
            .training
            .as_ref()?;
        Some(review.resolve(self))
    }
}

impl Training {
    fn resolve<'a>(&'a self, context: &'a Context<'_>) -> Binding<'a> {
        let mut inputs = Inputs::new(context.rules);
        let verified = self.verified(context, &mut inputs);
        let has_prompts = self.award.iter().any(|a| !a.prompts.is_empty());
        let mut reserved = BTreeSet::new();
        let mut conflicts = BTreeSet::new();
        let mut independent = BTreeMap::new();
        let mut blocked = BTreeSet::new();
        for (index, rule) in context.rules.slots.iter().enumerate() {
            let Some(RuleSource::ActiveEffectLike(effect)) = rule else {
                continue;
            };
            let Some(path) = effect.path.as_value() else {
                continue;
            };
            let dynamic = prompt_flag(path).is_some();
            if self
                .award
                .iter()
                .filter_map(|a| a.conflict.as_ref())
                .any(|c| {
                    path == &format!("system.skills.{}.rank", c.skill.to_ascii_lowercase())
                        && reviewed::sentence(context.description().unwrap_or_default(), &c.clause)
                            .is_some()
                })
            {
                conflicts.insert(index);
            }
            // A direct structured lesson can stand on its own when its
            // surrounding written fallback changes.
            if !verified
                && !dynamic
                && self.award.iter().any(|award| {
                    award.grant.iter().any(|lesson| {
                        lesson.structured
                            && lesson.selection.is_none()
                            && lesson
                                .source
                                .and_then(|n| award.claim.get(n))
                                .is_some_and(|c| c.path() == path)
                            && lesson.subjects.iter().any(|name| {
                                path == &format!("system.skills.{}.rank", name.to_ascii_lowercase())
                            })
                    })
                })
            {
                continue;
            }
            if self.reserved(path) {
                reserved.insert(index);
            } else if has_prompts && dynamic && (!verified || !self.independent.is_empty()) {
                let checked = PromptRef::skill_path(path).and_then(|reference| {
                    self.independent.iter().find(|i| {
                        reference.member.is_none()
                            && reference.flag == i.flag
                            && inputs
                                .paths
                                .get(path.as_str())
                                .is_some_and(|fields| fields.len() == 1)
                            && inputs
                                .prompt(&i.flag)
                                .is_some_and(|producer| producer < index)
                    })
                });
                if let Some(lesson) = checked {
                    independent.insert(index, (lesson.requires, lesson.rank));
                } else {
                    blocked.insert(index);
                }
            }
        }
        Binding {
            review: self,
            inputs,
            verified,
            reserved,
            conflicts,
            independent,
            blocked,
        }
    }
}

impl Binding<'_> {
    pub(in crate::progression::outcomes) fn excludes(&self, index: usize) -> bool {
        self.blocked.contains(&index) || !self.verified && self.reserved.contains(&index)
    }

    /// Validate an independent award against the same decoded row used for
    /// publication. A stale sibling cannot turn that row into a second grant.
    pub(in crate::progression::outcomes) fn rejects(
        &self,
        index: usize,
        rows: &[PendingRank],
    ) -> bool {
        if self.conflicts.contains(&index)
            && rows.iter().any(|row| {
                row.effect.rank == Rank::Trained
                    && row.effect.selection == OutcomeSelection::Fixed
                    && row.activation.is_none()
            })
        {
            return true;
        }
        let Some(&(requires, rank)) = self.independent.get(&index) else {
            return false;
        };
        let [row] = rows else {
            return true;
        };
        row.effect.subject != selected_skill()
            || row.effect.rank != rank
            || row.effect.level.is_some()
            || row.availability.is_some()
            || row.activation.is_some()
            || row.optional_choice
            || row.effect.eligibility
                != Some(ActivationCondition::Test(GuardTest::PriorRank {
                    subject: row.effect.subject.clone(),
                    comparison: GrantComparison::Exact,
                    rank: ProficiencyState::Ranked(requires),
                }))
    }

    pub(in crate::progression::outcomes) fn apply(
        self,
        context: &Context,
        evidence: &mut SourceDecisions,
    ) {
        let review = self.review;
        if self.verified
            && let Some(result) = review.compose(context, &self.inputs, &evidence.grants)
        {
            evidence.grants.0 = result;
            return;
        }
        // A failed composition cannot split an existing joint award.
        if self.verified {
            evidence.grants.0.retain(|decision| {
                !decision.base.iter().any(|row| {
                    row.effect
                        .field
                        .strip_prefix("/system/rules/")
                        .and_then(|p| p.parse().ok())
                        .is_some_and(|i: usize| self.reserved.contains(&i))
                })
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
pub(in crate::progression::outcomes) fn coawards(
    rules: &RuleInputs<'_>,
    evidence: &ProficiencyEvidence,
) -> Vec<(atlas_domain::RecordKey, String)> {
    reviewed::CATALOG
        .as_ref()
        .ok()
        .and_then(|m| m.get(rules.record.key()))
        .and_then(|entry| entry.training.as_ref())
        .into_iter()
        .flat_map(|t| &t.award)
        .filter_map(|award| {
            let target = award.coaward.as_ref()?;
            let key = award.grant_key(rules)?;
            let grant = evidence.grants.iter().find(|g| g.key == key)?;
            let mut choices = grant.rank_options();
            let (Some(choice), None) = (choices.next(), choices.next()) else {
                return None;
            };
            (choice.picks == 1
                && choice.effects.len() == award.options.len()
                && choice.effects.iter().all(|b| {
                    let row = &b.effect;
                    row.lifetime.supports_permanent_training()
                        && b.availability.is_none()
                        && b.activation.is_none()
                        && row.eligibility.is_none()
                        && row.level.is_none()
                        && row.rank == Rank::Trained
                        && row.with_replacement.is_none()
                }))
            .then(|| (target.clone(), key))
        })
        .collect()
}

#[cfg(test)]
mod tests;
