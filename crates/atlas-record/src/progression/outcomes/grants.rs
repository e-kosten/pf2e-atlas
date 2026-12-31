//! Finish source decisions once, before publishing any searchable occurrences.
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition as Guard, Choice, Domain, Effect, Grant, OptionTerms, Slot, Step,
};

/// Arity and distinctness belong to the bound prompt or clause. Only use
/// DistinctPair for two positions with evidence they cannot select the same skill.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(in crate::progression) enum Picks {
    Fixed,
    One,
    DistinctPair,
}

impl Picks {
    pub(super) fn locator(self, position: u8) -> Option<ProficiencyDecision> {
        (self == Self::DistinctPair).then_some(ProficiencyDecision::Pick { position, count: 2 })
    }
}

#[derive(Default)]
pub(in crate::progression) struct Decisions(Vec<Pending>);

#[derive(Clone)]
struct Pending {
    equipment: Vec<atlas_domain::ProficiencyEquipment>,
    inherited_from: Option<atlas_domain::RecordKey>,
    key: String,
    picks: Picks,
    base: Vec<PendingRank>,
    substitute: Option<(
        atlas_domain::ProficiencyReplacement,
        Picks,
        Vec<PendingRank>,
    )>,
}

mod binding;
pub(super) use binding::coawards;
impl Decisions {
    pub(in crate::progression) fn declare(
        &mut self,
        key: String,
        picks: Picks,
        rows: impl IntoIterator<Item = PendingRank>,
    ) {
        self.with_equipment(key, picks, rows.into_iter().collect(), vec![]);
    }
    pub(super) fn with_equipment(
        &mut self,
        key: String,
        picks: Picks,
        base: Vec<PendingRank>,
        equipment: Vec<atlas_domain::ProficiencyEquipment>,
    ) {
        if !base.is_empty() {
            self.0.push(Pending {
                key,
                picks,
                base,
                equipment,
                inherited_from: None,
                substitute: None,
            })
        }
    }
    pub(super) fn inherited(
        &mut self,
        key: String,
        picks: Picks,
        source: &atlas_domain::RecordKey,
        rows: Vec<PendingRank>,
    ) {
        if !rows.is_empty() {
            self.0.push(Pending {
                key,
                picks,
                base: rows,
                inherited_from: Some(source.clone()),
                equipment: vec![],
                substitute: None,
            });
        }
    }
    pub(in crate::progression) fn fixed(&mut self, row: PendingRank) {
        let key = fixed_key(&row.effect);
        self.declare(key, Picks::Fixed, [row]);
    }
    // Multiple rules may implement the same source prompt or schedule.
    pub(super) fn contribute(&mut self, key: String, picks: Picks, row: PendingRank) {
        if let Some(existing) = self.0.iter_mut().find(|g| g.key == key && g.picks == picks) {
            if !existing.base.contains(&row) {
                existing.base.push(row)
            }
        } else {
            self.declare(key, picks, [row]);
        }
    }
    pub(in crate::progression) fn append(&mut self, other: Self) {
        self.0.extend(other.0)
    }
    pub(in crate::progression) fn iter(&self) -> impl Iterator<Item = &PendingRank> {
        self.0.iter().flat_map(|g| {
            g.base
                .iter()
                .chain(g.substitute.iter().flat_map(|(_, _, rows)| rows))
        })
    }
    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut PendingRank> {
        self.0.iter_mut().flat_map(|g| {
            g.base
                .iter_mut()
                .chain(g.substitute.iter_mut().flat_map(|(_, _, rows)| rows))
        })
    }
    pub(super) fn retain(&mut self, mut f: impl FnMut(&PendingRank) -> bool) {
        self.retain_mut(|p| f(p))
    }
    pub(super) fn retain_mut(&mut self, mut f: impl FnMut(&mut PendingRank) -> bool) {
        self.0.retain_mut(|g| {
            g.base.retain_mut(&mut f);
            if let Some((_, _, rows)) = &mut g.substitute {
                rows.retain_mut(&mut f)
            }
            !g.base.is_empty()
        });
    }
}

pub(super) fn fixed_key(row: &ProficiencyOutcome) -> String {
    serde_json::to_string(&row.subject)
        .map(|subject| format!("{}:{subject}", row.field))
        .unwrap_or_default()
}

fn valid(picks: &mut Picks, rows: &mut Vec<PendingRank>) -> bool {
    let mut prompt = None;
    let mut seen = std::collections::BTreeMap::new();
    for row in rows.iter() {
        let effect = &row.effect;
        if effect.subject != selected_skill() && !row.members.is_empty() {
            return false;
        }
        if effect.subject == selected_skill() {
            let mut names = std::collections::BTreeSet::new();
            let mut options = std::collections::BTreeSet::new();
            if row.members.is_empty()
                || row.members.iter().any(|m| {
                    !STANDARD_SKILLS.contains(&m.name.as_str())
                        || !names.insert(&m.name)
                        || m.option.is_some_and(|i| !options.insert(i))
                })
            {
                return false;
            }
        }
        if let Some(ProficiencyDecision::Pick { position, count }) = effect.decision {
            if *picks != Picks::DistinctPair || count != 2 || position == 0 || position > count {
                return false;
            }
            if seen
                .insert(position, effect.producer)
                .is_some_and(|producer| producer != effect.producer)
            {
                return false;
            }
        } else if matches!(
            effect.selection,
            OutcomeSelection::Open | OutcomeSelection::Named
        ) {
            let slot = (effect.producer, effect.selection);
            if *picks != Picks::One
                || prompt.replace(slot).is_some_and(|p| p != slot)
                || (effect.selection == OutcomeSelection::Named
                    && effect.producer.is_some()
                    && effect.option.is_none())
            {
                return false;
            }
        }
        fn checked(c: &Guard, effect: &ProficiencyOutcome, rows: &[PendingRank]) -> bool {
            match c {
                Guard::Test(GuardTest::DifferentPick { producer }) => rows.iter().any(|b| {
                    b.effect.producer == Some(*producer)
                        && b.effect.pick().is_some()
                        && b.effect.pick() < effect.pick()
                }),
                Guard::All(v) | Guard::Any(v) => v.iter().all(|c| checked(c, effect, rows)),
                Guard::Not(c) => checked(c, effect, rows),
                _ => true,
            }
        }
        if [&row.availability, &effect.eligibility, &row.activation]
            .into_iter()
            .flatten()
            .any(|c| !checked(c, effect, rows))
        {
            return false;
        }
    }
    !rows.is_empty()
        && (*picks != Picks::One || prompt.is_some())
        && (*picks != Picks::DistinctPair || seen.len() == 2 && supported_pairs(rows, picks))
}

/// For two distinct picks an option has a partner unless the other
/// position is forced to that same skill. No combinations need be stored.
fn supported_pairs(rows: &mut Vec<PendingRank>, picks: &mut Picks) -> bool {
    let optional = [1, 2].map(|position| {
        rows.iter()
            .any(|b| b.effect.pick() == Some(position) && b.optional_choice)
    });
    for (position, skip) in [(1, optional[0]), (2, optional[1])] {
        // A singleton can force the other slot only if it must be taken.
        if skip {
            continue;
        }
        let mut names = std::collections::BTreeSet::new();
        for b in rows.iter() {
            if b.effect.pick() != Some(position) {
                continue;
            }
            match &b.effect.subject {
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => {
                    names.insert(name.clone());
                }
                _ if !b.members.is_empty() => {
                    names.extend(b.members.iter().map(|m| m.name.clone()))
                }
                // Restricted and symbolic Lore choices have no enumerated domain.
                _ => {
                    names.clear();
                    break;
                }
            }
        }
        let mut names = names.into_iter();
        let (Some(forced), None) = (names.next(), names.next()) else {
            continue;
        };
        rows.retain_mut(|p| {
            if p.effect.pick().is_none() || p.effect.pick() == Some(position) {
                return true;
            }
            if !p.members.is_empty() {
                p.members.retain(|m| m.name != forced);
                return !p.members.is_empty();
            }
            !matches!(
                &p.effect.subject,
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name }
                    if name == &forced
            )
        });
    }
    let present = [1, 2].map(|pos| rows.iter().any(|b| b.effect.pick() == Some(pos)));
    if present == [true, true] {
        return true;
    }
    if !matches!(
        (present, optional),
        ([true, false], [false, true]) | ([false, true], [true, false])
    ) {
        return false;
    }
    // No distinct option remains for the skippable position. The only
    // legal assignment is the mandatory pick by itself.
    for p in rows {
        if p.effect.pick().is_some() {
            p.effect.decision = None;
            if matches!(
                p.effect.eligibility,
                Some(Guard::Test(GuardTest::DifferentPick { .. }))
            ) {
                p.effect.eligibility = None;
            }
        }
    }
    *picks = Picks::One;
    true
}

impl Pending {
    fn finish(mut self, provider: Option<u8>) -> Option<Grant> {
        if self.key.is_empty() || !valid(&mut self.picks, &mut self.base) {
            return None;
        }
        if let Some((change, picks, rows)) = &mut self.substitute
            && (change.condition.trim().is_empty()
                || change.subjects.is_empty()
                || change
                    .subjects
                    .iter()
                    .any(|s| !self.base.iter().any(|row| &row.effect.subject == s))
                || !valid(picks, rows))
        {
            return None;
        }
        // A fixed award can still depend on a restricted or optional prompt.
        let mut choice = (self.picks != Picks::Fixed
            || self.substitute.is_some()
            || self
                .base
                .iter()
                .any(|r| r.optional_choice || r.availability.is_some() || !r.members.is_empty()))
        .then(|| Choice { options: vec![] });
        let mut steps = Vec::new();
        let base = (None, self.picks, self.base);
        for (replacement, picks, rows) in
            std::iter::once(base).chain(self.substitute.map(|(r, p, v)| (Some(r), p, v)))
        {
            let mut terms = OptionTerms {
                replacement,
                picks: match picks {
                    Picks::Fixed => 0,
                    Picks::One => 1,
                    Picks::DistinctPair => 2,
                },
                distinct: picks == Picks::DistinctPair,
                slots: vec![],
            };
            let option = choice.as_ref().map(|c| c.options.len());
            for PendingRank {
                effect,
                members,
                availability,
                activation: condition,
                optional_choice,
            } in rows
            {
                let timing = super::super::timing::initial_proficiency(
                    provider,
                    &effect,
                    condition.as_ref(),
                );
                let slot = option.map(|_| {
                    let slot = Slot {
                        producer: effect.producer,
                        position: effect.pick(),
                        optional: optional_choice,
                        availability,
                        domain: Domain::Proficiency(members),
                    };
                    terms
                        .slots
                        .iter()
                        .position(|s| s == &slot)
                        .unwrap_or_else(|| {
                            terms.slots.push(slot);
                            terms.slots.len() - 1
                        })
                });
                steps.push(Step {
                    timing,
                    condition,
                    option,
                    slot,
                    effects: vec![Effect::Proficiency(Box::new(effect))],
                });
            }
            if let Some(c) = &mut choice {
                c.options.push(terms);
            }
        }
        Some(Grant {
            key: self.key,
            inherited_from: self.inherited_from,
            equipment: self.equipment,
            choice,
            steps,
            prompts: vec![],
        })
    }
}

impl SourceDecisions {
    pub(in crate::progression) fn finish(self, provider: Option<u8>) -> ProficiencyEvidence {
        let mut diagnostics = self.diagnostics;
        let mut keys = std::collections::BTreeSet::new();
        let mut duplicated = std::collections::BTreeSet::new();
        for g in &self.grants.0 {
            if !keys.insert(g.key.clone()) {
                duplicated.insert(g.key.clone());
            }
        }
        let mut grants: Vec<_> = self
            .grants
            .0
            .into_iter()
            .filter_map(|pending| {
                let field = pending.base.first()?.effect.field.clone();
                if !duplicated.contains(&pending.key)
                    && let Some(grant) = pending.finish(provider)
                {
                    return Some(grant);
                }
                diagnostics.push(ProficiencyDiagnostic {
                    field,
                    reason: ProficiencyIssue::Conflict,
                });
                None
            })
            .collect();
        super::super::timing::resolve_prior_ranks(&mut grants);
        // Only effects with the same resolved timing and selection form one step.
        for grant in &mut grants {
            grant.steps.dedup_by(|next, first| {
                if first.timing != next.timing
                    || first.condition != next.condition
                    || first.option != next.option
                    || first.slot != next.slot
                {
                    return false;
                }
                let (Effect::Proficiency(a), Effect::Proficiency(b)) =
                    (&first.effects[0], &next.effects[0])
                else {
                    return false;
                };
                if a.option != b.option {
                    return false;
                }
                first.effects.append(&mut next.effects);
                true
            });
        }
        ProficiencyEvidence {
            grants,
            diagnostics,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decision(picks: Picks, rows: Vec<PendingRank>) -> SourceDecisions {
        let mut d = SourceDecisions::default();
        d.grants.declare("training".into(), picks, rows);
        d
    }
    fn sample(position: u8, previous: Option<usize>) -> PendingRank {
        let mut p = PendingRank::fixed(
            "/system/rules/4".into(),
            // A repeated subject would invalidate the pair even with a valid dependency.
            named_skill(if position == 2 { "Nature" } else { "Arcana" }).unwrap(),
            ProficiencyRank::Trained,
        );

        p.effect.producer = Some(usize::from(position));
        p.effect.selection = OutcomeSelection::Open;
        p.effect.option = Some(0);
        p.effect.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
        p.effect.eligibility =
            previous.map(|producer| Guard::Test(GuardTest::DifferentPick { producer }));
        p
    }
    #[test]
    fn binding_an_open_slot_keeps_the_prompt_and_both_rank_conditions() {
        use atlas_domain::ProficiencyState::{Ranked, Untrained};
        let prior = |subject, rank| {
            Some(Guard::Test(GuardTest::PriorRank {
                subject,
                comparison: GrantComparison::Exact,
                rank,
            }))
        };
        let mut row = PendingRank::fixed(
            "/system/rules/2".into(),
            selected_skill(),
            ProficiencyRank::Expert,
        );
        row.effect.selection = OutcomeSelection::Open;
        row.effect.producer = Some(1);
        row.optional_choice = true;
        row.members = members()
            .filter(|m| matches!(m.name.as_str(), "Arcana" | "Nature"))
            .collect();
        row.availability = prior(named_skill("Society").unwrap(), Untrained);
        row.effect.eligibility = prior(selected_skill(), Ranked(ProficiencyRank::Trained));
        row.activation = Some(Guard::Test(GuardTest::Level {
            comparison: GrantComparison::AtLeast,
            level: 5,
        }));
        let evidence = decision(Picks::One, vec![row.clone()]).finish(Some(2));
        let grant = &evidence.grants[0];
        let view = grant.rank_steps().next().unwrap().1;
        assert_eq!(view.members, row.members);
        assert_eq!(view.effect, &row.effect);
        assert_eq!(view.activation, &row.activation);
        assert_eq!(view.availability, &row.availability);
        let ranks = evidence.bindings();
        assert_eq!(ranks.len(), 2);
        for (rank, member) in ranks.iter().zip(&row.members) {
            assert!(rank.context.optional_choice);
            assert_eq!(rank.context.availability, row.availability);
            assert_eq!(rank.condition, row.activation);
            assert_eq!(rank.effect.subject, named_skill(&member.name).unwrap());
            assert_eq!(rank.effect.option, member.option);
            assert_eq!(
                rank.effect.eligibility,
                prior(
                    named_skill(&member.name).unwrap(),
                    Ranked(ProficiencyRank::Trained)
                )
            );
        }
    }

    #[test]
    fn malformed_pick_dependencies_never_issue_partial_grants() {
        let valid = decision(
            Picks::DistinctPair,
            vec![sample(1, None), sample(2, Some(1))],
        )
        .finish(None);
        assert_eq!(valid.bindings().len(), 2);
        assert!(valid.diagnostics.is_empty());

        for rows in [
            vec![sample(1, None)],
            vec![sample(1, None), sample(2, Some(4))],
            vec![sample(1, Some(2)), sample(2, Some(1))],
            vec![sample(0, None), sample(2, None)],
        ] {
            let ProficiencyEvidence {
                grants,
                diagnostics,
                ..
            } = decision(Picks::DistinctPair, rows).finish(None);
            assert!(grants.is_empty());
            assert_eq!(diagnostics[0].reason, ProficiencyIssue::Conflict);
        }
    }
    #[test]
    fn distinct_members_must_have_an_eligible_partner() {
        let mut a = sample(1, None);
        a.effect.subject = selected_skill();
        a.members = members()
            .filter(|m| matches!(m.name.as_str(), "Deception" | "Nature"))
            .collect();
        let mut b = sample(2, Some(1));
        b.effect.subject = selected_skill();
        b.members = members().filter(|m| m.name == "Nature").collect();
        let fixed = PendingRank::fixed(
            "/other".into(),
            ProficiencySubject::Skill {
                name: "Nature".into(),
            },
            ProficiencyRank::Trained,
        );
        let rows = decision(Picks::DistinctPair, vec![a.clone(), b.clone(), fixed])
            .finish(None)
            .bindings();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].effect.field, "/other");
        assert!(
            matches!(&rows[0].effect.subject,ProficiencySubject::Skill{name} if name=="Deception")
        );
        a.members.clone_from(&b.members);
        let impossible = decision(Picks::DistinctPair, vec![a, b]).finish(None);
        assert!(impossible.grants.is_empty());
        assert_eq!(impossible.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }

    #[test]
    fn missing_domain_never_means_all_skills() {
        let mut p = PendingRank::fixed("/field".into(), selected_skill(), ProficiencyRank::Expert);

        p.effect.selection = OutcomeSelection::Open;
        let evidence = decision(Picks::One, vec![p]).finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics.len(), 1);
    }

    #[test]
    fn a_shared_key_cannot_merge_unrelated_prompts() {
        let mut a = sample(1, None);
        let mut b = sample(2, None);
        for p in [&mut a, &mut b] {
            p.effect.decision = None;
            p.effect.selection = OutcomeSelection::Named;
        }
        let evidence = decision(Picks::One, vec![a, b]).finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }
}
