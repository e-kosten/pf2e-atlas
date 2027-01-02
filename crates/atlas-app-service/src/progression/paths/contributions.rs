//! A contributed receipt identifies the exact role of its input. The same
//! producer can grant a different result at another stage.
use super::*;
use atlas_domain::{
    ActivationCondition, Condition, ContributionMember, Contributor, DeferredGrantScope as Scope,
    Effect, GuardTest, Receipt,
};
use atlas_record::progression::SpellDependency;
pub(super) type Receipts = Vec<(Receipt, Option<ActivationCondition>)>;
pub(super) const PRIOR: &str = "first-cantrip";

/// Which verified input was selected on the current path? A general
/// record has no binding and keeps every conditional use.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub(in crate::progression) enum Input {
    ClassMind,
    DedicationMind,
    Doctrine,
    ResearchField,
    FirstImplement,
    SecondImplement,
    ThirdImplement,
    DedicationImplement,
    ClassWay,
    DedicationWay,
}

impl Input {
    pub(in crate::progression) fn selected(route: &atlas_search::BuildRoute) -> Option<Self> {
        Some(match (route.decision.choice?, route.decision.mode) {
            (BuildChoice::ConsciousMind, Terms::Reduced) => Self::DedicationMind,
            (BuildChoice::ConsciousMind, Terms::Standard) => Self::ClassMind,
            (BuildChoice::Way, Terms::Reduced) => Self::DedicationWay,
            (BuildChoice::Way, Terms::Standard) => Self::ClassWay,
            (BuildChoice::Doctrine, Terms::Standard) => Self::Doctrine,
            (BuildChoice::Research, Terms::Standard) => Self::ResearchField,
            (BuildChoice::Implement, _) => {
                return Self::implement_role(&route.provider, &route.decision);
            }
            _ => return None,
        })
    }

    /// The two later slots both use "another" and have the same members.
    /// Only the reviewed declaration identifies the slot that was selected.
    pub(in crate::progression) fn implement_role(
        provider: &RecordKey,
        decision: &atlas_record::progression::decisions::Decision,
    ) -> Option<Self> {
        use atlas_record::progression::decisions::{ImplementRole, implement_role};
        Some(match implement_role(provider, decision)? {
            ImplementRole::First => Self::FirstImplement,
            ImplementRole::Dedication => Self::DedicationImplement,
            ImplementRole::Second => Self::SecondImplement,
            ImplementRole::Third => Self::ThirdImplement,
        })
    }

    pub(in crate::progression) fn permits(self, path: &atlas_search::OutcomePath) -> bool {
        let Effect::Receive(receipt) = &path.outcome else {
            return true;
        };
        let Some(input) = &receipt.contributor else {
            return true;
        };
        self.permits_input(input)
    }

    pub(in crate::progression) fn permits_input(self, input: &atlas_domain::Contributor) -> bool {
        match input.scope {
            Scope::DifferentMind => false,
            Scope::PsychicFirstCantrip | Scope::PsychicDedication => self == Self::DedicationMind,
            Scope::ThaumaturgeDedication => self == Self::DedicationImplement,
            Scope::ThirdImplement => self == Self::ThirdImplement,
            Scope::RemainingImplement | Scope::ThaumaturgeImplement => {
                matches!(self, Self::FirstImplement | Self::SecondImplement)
            }
            Scope::GunslingerWay => match input.option.as_str() {
                "flags.system.gunslinger.slingersReload"
                | "flags.system.gunslinger.initialDeed" => self == Self::DedicationWay,
                option if option.starts_with("feature:") => self == Self::ClassWay,
                _ => false,
            },
            Scope::ResearchField => self == Self::ResearchField,
            Scope::Doctrine => self == Self::Doctrine,
            // The producer here is the adept benefit, never the implement.
            Scope::AdeptBenefit => false,
        }
    }
}

pub(super) fn role(scope: Scope) -> (&'static str, &'static str, usize) {
    match scope {
        Scope::PsychicFirstCantrip | Scope::PsychicDedication => {
            ("dedication-mind", "Conscious mind", 1)
        }
        Scope::DifferentMind => ("class-mind", "Your conscious mind", 1),
        Scope::GunslingerWay => ("way", "Your way", 1),
        Scope::Doctrine => ("doctrine", "Your doctrine", 1),
        Scope::ResearchField => ("research-field", "Your research field", 1),
        Scope::ThaumaturgeDedication => ("dedication-implement", "Implement at dedication", 1),
        Scope::ThaumaturgeImplement => ("earlier-implements", "Earlier implements", 2),
        Scope::RemainingImplement => (
            "remaining-implement",
            "Implement without an adept benefit",
            1,
        ),
        Scope::ThirdImplement => ("third-implement", "Third implement", 1),
        Scope::AdeptBenefit => ("adept-benefit", "Existing adept benefits", 2),
    }
}

/// Unknown propagates through negatives. Only a proven contradiction hides
/// an occurrence. Unrelated operands have no effect on this path.
fn evaluate(
    condition: &ActivationCondition,
    prior: &impl Fn(&GuardTest) -> Option<bool>,
) -> Option<bool> {
    match condition {
        Condition::Test(t) => prior(t),
        Condition::Not(test) => evaluate(test, prior).map(|v| !v),
        Condition::All(terms) | Condition::Any(terms) => {
            let and = matches!(condition, Condition::All(_));
            let mut result = Some(and);
            for term in terms {
                match evaluate(term, prior) {
                    Some(v) if v != and => return Some(v),
                    None => result = None,
                    _ => {}
                }
            }
            result
        }
    }
}

fn prior_guard(input: &Contributor, guard: &GuardTest) -> bool {
    let GuardTest::PriorSelection {
        providers, flag, ..
    } = guard
    else {
        return false;
    };
    input.prior.as_ref().is_some_and(|p| {
        p.owner == input.producer
            && &p.flag == flag
            && providers.iter().any(|s| s == &p.owner.to_string())
    })
}

fn selected(answers: &Answers, input: &Contributor) -> Option<bool> {
    let key = role(input.scope).0;
    let contains = answers.get(key)?.contains(&input.producer.to_string());
    Some(contains != (input.scope == Scope::DifferentMind))
}

pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    receipts: &Receipts,
    answers: &Answers,
    questions: &mut Vec<inputs::Question>,
) -> AppServiceResult<()> {
    let mut domains: BTreeMap<_, BTreeSet<RecordKey>> = BTreeMap::new();
    let mut possible = vec![];
    for (receipt, guard) in receipts {
        let Some(input) = &receipt.contributor else {
            continue;
        };
        domains
            .entry((
                role(input.scope),
                !matches!(
                    input.scope,
                    Scope::DifferentMind
                        | Scope::ThaumaturgeImplement
                        | Scope::RemainingImplement
                        | Scope::AdeptBenefit
                ),
            ))
            .or_default()
            .insert(input.producer.clone());
        if input.scope == Scope::PsychicDedication
            && input.member == Some(ContributionMember::Standard)
            && selected(answers, input) == Some(true)
            && guard.as_ref().is_some_and(|g| {
                evaluate(g, &|t| prior_guard(input, t).then_some(true)) == Some(false)
            })
        {
            possible.push((input, receipt));
        }
    }
    for (((name, label, limit), editable), keys) in domains {
        if !editable && !answers.contains_key(name) {
            continue;
        }
        let mut question = inputs::Question::new(name, label, limit);
        question.editable = editable;
        question.records(reader, &keys)?;
        questions.push(question);
    }
    if answers.contains_key(PRIOR)
        && let Some((first, _)) = possible.first()
    {
        // Rejoin the earlier choices on owner, prompt, receipt and member.
        // A surface cantrip and a like-named flag from another mind cannot join.
        let mut keys = BTreeSet::new();
        for (earlier, guard) in reader.contributed_receipts(&first.producer)? {
            if guard.is_none()
                && possible
                    .iter()
                    .any(|(_, later)| later.matches_prior_cantrip(&earlier))
            {
                keys.insert(earlier.target);
            }
        }
        if !keys.is_empty() {
            let mut prior = inputs::Question::new(PRIOR, "First cantrip", 1);
            prior.editable = false;
            prior.records(reader, &keys)?;
            questions.push(prior);
        }
    }
    Ok(())
}

#[derive(Default)]
pub(in crate::progression) struct Contributions {
    excluded_receipts: Vec<Receipt>,
    pub(super) tradition: Option<atlas_domain::SpellTradition>,
    pub(super) spell_lists: Vec<(SpellDependency, Vec<atlas_domain::SpellTradition>)>,
    pub(super) mode: Option<(SpellDependency, atlas_domain::CastingMode)>,
    pub(super) spell_inputs: Vec<(SpellDependency, ProgressionSpellInputView, Option<String>)>,
    pub(super) eidolon: Option<inputs::eidolon::Binding>,
}
impl Contributions {
    pub(super) fn filter(
        &mut self,
        receipts: Receipts,
        answers: &Answers,
        excluded: &mut BTreeSet<RecordKey>,
    ) {
        let mut surviving = BTreeSet::new();
        for (receipt, condition) in receipts {
            let Some(input) = &receipt.contributor else {
                continue;
            };
            let guard = |test: &GuardTest| {
                if input.scope != Scope::PsychicDedication || !prior_guard(input, test) {
                    return None;
                }
                answers
                    .get(PRIOR)
                    .map(|prior| prior.contains(&receipt.target.to_string()))
            };
            if selected(answers, input) == Some(false)
                || condition
                    .as_ref()
                    .is_some_and(|g| evaluate(g, &guard) == Some(false))
            {
                excluded.insert(receipt.target.clone());
                self.excluded_receipts.push(receipt);
            } else {
                surviving.insert(receipt.target);
            }
        }
        excluded.retain(|key| !surviving.contains(key));
    }
    /// A hidden alternative may share its destination with an independent
    /// grant. Only remove the destination when its last witness disappears.
    pub(super) fn filter_named(
        &mut self,
        grants: Vec<atlas_search::ProgressionAward>,
        rejected: BTreeMap<RecordKey, Vec<&SpellDependency>>,
        excluded: &mut BTreeSet<RecordKey>,
    ) {
        let mut surviving = BTreeSet::new();
        for grant in grants {
            let award = grant.award;
            let Some(inputs) = rejected.get(&award.receipt.target) else {
                continue;
            };
            if inputs.iter().any(|d| d.governs(&award)) {
                self.excluded_receipts.push(award.receipt);
            } else {
                surviving.insert(award.receipt.target);
            }
        }
        excluded.extend(rejected.into_keys().filter(|k| !surviving.contains(k)));
    }
    pub(in crate::progression) fn permits_receipt(&self, receipt: &Receipt) -> bool {
        !self.excluded_receipts.contains(receipt)
    }
    pub(in crate::progression) fn include_spell_input(&self, records: &mut BTreeSet<RecordKey>) {
        for (_, input, _) in &self.spell_inputs {
            match input {
                ProgressionSpellInputView::PreparationSource { source, .. } => {
                    records.insert(source.clone());
                }
                ProgressionSpellInputView::OtherTradition { spell, .. } => {
                    records.insert(spell.clone());
                }
                ProgressionSpellInputView::AncestryInnate { spell, source, .. } => {
                    records.extend([spell.clone(), source.clone()]);
                }
            }
        }
    }
    pub(in crate::progression) fn spell_input(
        &self,
        effect: &Effect,
    ) -> Option<(ProgressionSpellInputView, Option<String>)> {
        let Effect::Advancement(stage) = effect else {
            return None;
        };
        let atlas_domain::Advancement::Spell(spell) = stage.as_ref() else {
            return None;
        };
        let mut applicable = self
            .spell_inputs
            .iter()
            .filter(|(source, _, _)| source.applies_to(spell));
        let (_, input, note) = applicable.next()?;
        applicable
            .next()
            .is_none()
            .then(|| (input.clone(), note.clone()))
    }

    pub(in crate::progression) fn permits(&self, effect: &Effect) -> bool {
        match effect {
            Effect::Receive(receipt) => self.permits_receipt(receipt),
            Effect::Proficiency(entry) => match (&entry.decision, self.tradition) {
                (
                    Some(atlas_domain::ProficiencyDecision::OptionLabel {
                        tradition: Some(tradition),
                        ..
                    }),
                    Some(chosen),
                ) => chosen.as_str() == tradition,
                _ => true,
            },
            Effect::Advancement(change)
                if self
                    .eidolon
                    .as_ref()
                    .is_some_and(|choice| !choice.permits(change)) =>
            {
                false
            }
            Effect::Advancement(change) => match change.as_ref() {
                atlas_domain::Advancement::Spell(spell) => {
                    self.tradition
                        .zip(spell.tradition)
                        .is_none_or(|(a, b)| a == b)
                        && self.spell_lists.iter().all(|(source, lists)| {
                            !source.applies_to(spell)
                                || spell.tradition.is_none_or(|t| lists.contains(&t))
                        })
                        && self.mode.as_ref().is_none_or(|(source, mode)| {
                            !source.applies_to(spell) || spell.mode.is_none_or(|m| *mode == m)
                        })
                }
                _ => true,
            },
        }
    }
}

pub(super) fn origin(
    reader: &ChoiceProjection<'_>,
    path: &Path,
    receipts: &Receipts,
) -> AppServiceResult<Option<(&'static str, String)>> {
    let Some(scope) = &path.origin else {
        return Ok(None);
    };
    if path.base.is_some() || !matches!(path.target, ProgressionSubject::Record { .. }) {
        return Err(invalid());
    }
    let step = scope.active(&reader.catalog)?;
    let selected = Input::selected(step).ok_or_else(invalid)?;
    let member = scope.member.as_ref().ok_or_else(invalid)?;
    super::super::facts::validate_choice(reader, scope)?;
    let mut matches = BTreeSet::new();
    for (receipt, _) in receipts {
        let Some(input) = &receipt.contributor else {
            continue;
        };
        let role = role(input.scope).0;
        if &input.producer == member
            && selected.permits_input(input)
            && path
                .answers
                .get(role)
                .is_some_and(|v| v.contains(&member.to_string()))
        {
            matches.insert(role);
        }
    }
    if matches.len() != 1 {
        return Err(invalid());
    }
    let titles = record_summaries(reader, [&step.provider])?;
    Ok(Some((
        matches.into_iter().next().ok_or_else(invalid)?,
        record_title(titles.get(&step.provider).ok_or_else(invalid)?),
    )))
}

/// Only the *forward selection* supplies an editable answer to a later
/// consumer. Browsing the same feature, or entering via a prerequisite,
/// deliberately leaves the consumer broad.
pub(in crate::progression) fn inherit(
    reader: &ChoiceProjection<'_>,
    binding: &RecordBinding,
    result: &mut ProgressionResult,
    counts: bool,
) -> AppServiceResult<()> {
    let scope = &binding.scope;
    let Some(input) = binding.input() else {
        return Ok(());
    };
    let Some(page) = (match result {
        ProgressionResult::Graph {
            direction: ProgressionPathDirection::Outgoing,
            page,
            ..
        } => Some(page),
        ProgressionResult::Overview(view) => view.outgoing.as_mut(),
        ProgressionResult::Graph {
            direction: ProgressionPathDirection::Incoming,
            ..
        }
        | ProgressionResult::GraphRoot { .. }
        | ProgressionResult::Prerequisites { .. }
        | ProgressionResult::AvailableThrough(_)
        | ProgressionResult::AccessProviders { .. }
        | ProgressionResult::AncestryRoutes { .. }
        | ProgressionResult::SearchMatches(_)
        | ProgressionResult::DirectOptions { .. }
        | ProgressionResult::Pool(_)
        | ProgressionResult::RequiredBy { .. } => None,
    }) else {
        return Ok(());
    };
    let mut totals = BTreeMap::new();
    let destinations = (!reader.trace.is_empty())
        .then(|| forward::Destinations::load(reader, scope, &reader.trace))
        .transpose()?;
    if let Some(routes) = &destinations {
        page.contributions.retain(|link| {
            let Some(context) = &link.contribution else {
                return true;
            };
            let Some(path) = routes.visits.get(id(&context.provider.subject)) else {
                return true;
            };
            !path
                .answers
                .get(PRIOR)
                .is_some_and(|keys| keys.contains(id(&link.neighbor.subject)))
        });
    }
    for link in &mut page.contributions {
        let Some(context) = &mut link.contribution else {
            continue;
        };
        let ProgressionPathAccessView::Relation(relation) = &link.route else {
            continue;
        };
        let ProgressionPathAccessKind::Effect { outcome } = &relation.kind else {
            continue;
        };
        let Effect::Receive(receipt) = &outcome.effect else {
            continue;
        };
        let Some(c) = &receipt.contributor else {
            continue;
        };
        if scope.member.as_ref() != Some(&c.producer) || !input.permits_input(c) {
            continue;
        }
        if c.scope == Scope::PsychicFirstCantrip
            && scope
                .provider
                .as_ref()
                .is_some_and(|p| p.to_string() == id(&context.provider.subject))
        {
            forward::bind_pick(
                reader,
                scope.provider.as_ref().ok_or_else(invalid)?,
                &link.route,
                &mut link.neighbor,
            )?;
        }
        let role = role(c.scope).0;
        let node = &mut context.provider;
        let path = destinations
            .as_ref()
            .and_then(|d| d.visits.get(id(&node.subject)))
            .cloned()
            .unwrap_or_else(|| Path {
                target: node.subject.clone(),
                base: None,
                origin: Some(scope.clone()),
                trace: Answers::new(),
                answers: BTreeMap::from([(role.into(), BTreeSet::from([c.producer.to_string()]))]),
            });
        let address = path.encode()?.ok_or_else(invalid)?;
        if counts {
            if !totals.contains_key(&address) {
                let provider = RecordKey::parse(id(&path.target)).map_err(|_| invalid())?;
                let mut current = ChoiceProjection::focused(reader, Some(&provider), false)?;
                let mut bound = path.clone();
                resolve(&mut current, &mut bound, None, None)?;
                totals.insert(
                    address.clone(),
                    choices::totals::count(&current, &provider)?,
                );
            }
            node.option_count = totals[&address];
        }
        node.visit_scope = Some(address);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_terms_are_not_failures() {
        let unknown = Condition::Test(GuardTest::DifferentPick { producer: 0 });
        let known = Condition::Test(GuardTest::DifferentPick { producer: 1 });
        let check = |test: &GuardTest| {
            matches!(test, GuardTest::DifferentPick { producer: 1 }).then_some(false)
        };
        assert_eq!(
            evaluate(&Condition::Not(Box::new(unknown.clone())), &check),
            None
        );
        assert_eq!(
            evaluate(
                &Condition::All(vec![known.clone(), unknown.clone()]),
                &check
            ),
            Some(false)
        );
        assert_eq!(
            evaluate(&Condition::Any(vec![known, unknown]), &check),
            None
        );
    }
}
