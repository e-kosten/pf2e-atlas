//! Finish source decisions once, before publishing any searchable occurrences.
use super::*;
use atlas_domain::{
    OutcomeCondition as Guard, ProficiencyAlternative, ProficiencyBranch, ProficiencyGrant,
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

struct Pending {
    inherited_from: Option<atlas_domain::RecordKey>,
    key: String,
    picks: Picks,
    base: Vec<ProficiencyOutcome>,
    substitute: Option<(
        atlas_domain::ProficiencyReplacement,
        Picks,
        Vec<ProficiencyOutcome>,
    )>,
}

/// A location is valid only until the next structural change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Location(usize, usize);

impl std::ops::Index<Location> for Decisions {
    type Output = ProficiencyOutcome;
    fn index(&self, i: Location) -> &Self::Output {
        &self.0[i.0].base[i.1]
    }
}
impl Decisions {
    pub(in crate::progression) fn declare(
        &mut self,
        key: String,
        picks: Picks,
        rows: impl IntoIterator<Item = ProficiencyOutcome>,
    ) {
        let base = rows.into_iter().collect::<Vec<_>>();
        if !base.is_empty() {
            self.0.push(Pending {
                key,
                picks,
                base,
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
        rows: Vec<ProficiencyOutcome>,
    ) {
        if !rows.is_empty() {
            self.0.push(Pending {
                key,
                picks,
                base: rows,
                inherited_from: Some(source.clone()),
                substitute: None,
            });
        }
    }
    pub(in crate::progression) fn fixed(&mut self, row: ProficiencyOutcome) {
        let key = fixed_key(&row);
        self.declare(key, Picks::Fixed, [row]);
    }
    // Multiple rules may implement the same source prompt or schedule.
    pub(super) fn contribute(&mut self, key: String, picks: Picks, row: ProficiencyOutcome) {
        if let Some(existing) = self.0.iter_mut().find(|g| g.key == key && g.picks == picks) {
            if !existing.base.contains(&row) {
                existing.base.push(row)
            }
        } else {
            self.declare(key, picks, [row]);
        }
    }
    pub(super) fn substitute(
        &mut self,
        key: &str,
        picks: Picks,
        change: atlas_domain::ProficiencyReplacement,
        rows: Vec<ProficiencyOutcome>,
    ) {
        if let Some(base) = self.0.iter_mut().find(|g| g.key == key) {
            base.substitute = Some((change, picks, rows));
        }
    }
    pub(in crate::progression) fn append(&mut self, other: Self) {
        self.0.extend(other.0)
    }
    pub(super) fn located(&self) -> impl Iterator<Item = (Location, &ProficiencyOutcome)> {
        self.0.iter().enumerate().flat_map(|(i, g)| {
            g.base
                .iter()
                .enumerate()
                .map(move |(j, r)| (Location(i, j), r))
        })
    }
    pub(in crate::progression) fn iter(&self) -> impl Iterator<Item = &ProficiencyOutcome> {
        self.0.iter().flat_map(|g| {
            g.base
                .iter()
                .chain(g.substitute.iter().flat_map(|(_, _, rows)| rows))
        })
    }
    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut ProficiencyOutcome> {
        self.0.iter_mut().flat_map(|g| {
            g.base
                .iter_mut()
                .chain(g.substitute.iter_mut().flat_map(|(_, _, rows)| rows))
        })
    }
    pub(super) fn retain(&mut self, mut f: impl FnMut(&ProficiencyOutcome) -> bool) {
        self.retain_mut(|p| f(p))
    }
    pub(super) fn retain_mut(&mut self, mut f: impl FnMut(&mut ProficiencyOutcome) -> bool) {
        self.0.retain_mut(|g| {
            g.base.retain_mut(&mut f);
            if let Some((_, _, rows)) = &mut g.substitute {
                rows.retain_mut(&mut f)
            }
            !g.base.is_empty()
        });
    }
    pub(super) fn independent(&self, i: Location) -> bool {
        let g = &self.0[i.0];
        g.base.len() == 1 && g.substitute.is_none() && g.picks == Picks::Fixed
    }
    /// A written clause may join whole awards, but cannot appropriate
    /// one branch of another choice or silently discard its replacement.
    pub(super) fn join(
        &mut self,
        key: &str,
        targets: &[Location],
        picks: Picks,
        reconcile: impl FnOnce(Vec<ProficiencyOutcome>) -> Vec<ProficiencyOutcome>,
    ) -> bool {
        let selected = |i| targets.iter().any(|l| l.0 == i);
        if self.0.iter().enumerate().any(|(i, g)| {
            selected(i)
                && (g.inherited_from.is_some()
                    || g.substitute.is_some()
                    || (0..g.base.len()).any(|j| !targets.contains(&Location(i, j))))
        }) {
            return false;
        }
        let insert = targets.iter().map(|l| l.0).min().unwrap_or(self.0.len());
        let mut base = vec![];
        for i in (0..self.0.len()).rev().filter(|&i| selected(i)) {
            let mut part = self.0.remove(i).base;
            part.append(&mut base);
            base = part;
        }
        let base = reconcile(base);
        if base.is_empty() {
            return false;
        }
        self.0.insert(
            insert,
            Pending {
                key: key.to_owned(),
                picks,
                base,
                inherited_from: None,
                substitute: None,
            },
        );
        true
    }
    pub(super) fn withdraw(&mut self, mut indices: Vec<Location>) {
        indices.sort_by_key(|l| (l.0, l.1));
        for i in indices.into_iter().rev() {
            self.0[i.0].base.remove(i.1);
        }
        self.0.retain(|g| !g.base.is_empty());
    }
}

pub(super) fn fixed_key(row: &ProficiencyOutcome) -> String {
    serde_json::to_string(&row.subject)
        .map(|subject| format!("{}:{subject}", row.field))
        .unwrap_or_default()
}

fn valid(grant: &mut ProficiencyAlternative) -> bool {
    let mut prompt = None;
    let mut seen = std::collections::BTreeMap::new();
    for branch in &grant.effects {
        let effect = &branch.effect;
        if effect.subject != selected_skill() && !effect.members.is_empty() {
            return false;
        }
        if effect.subject == selected_skill() {
            let mut names = std::collections::BTreeSet::new();
            let mut options = std::collections::BTreeSet::new();
            if effect.members.is_empty()
                || effect.members.iter().any(|m| {
                    !STANDARD_SKILLS.contains(&m.name.as_str())
                        || !names.insert(&m.name)
                        || m.option.is_some_and(|i| !options.insert(i))
                })
            {
                return false;
            }
        }
        if let Some(ProficiencyDecision::Pick { position, count }) = effect.decision {
            if !grant.distinct || count != grant.picks || position == 0 || position > count {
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
            if grant.picks != 1
                || prompt.replace(slot).is_some_and(|p| p != slot)
                || (effect.selection == OutcomeSelection::Named
                    && effect.producer.is_some()
                    && effect.option.is_none())
            {
                return false;
            }
        }
        fn checked(c: &Guard, effect: &ProficiencyOutcome, grant: &ProficiencyAlternative) -> bool {
            match c {
                Guard::DifferentPick { producer } => grant.effects.iter().any(|b| {
                    b.effect.producer == Some(*producer)
                        && b.effect.pick().is_some()
                        && b.effect.pick() < effect.pick()
                }),
                Guard::All(v) | Guard::Any(v) => v.iter().all(|c| checked(c, effect, grant)),
                Guard::Not(c) => checked(c, effect, grant),
                _ => true,
            }
        }
        if [
            &effect.availability,
            &effect.eligibility,
            &effect.activation,
        ]
        .into_iter()
        .flatten()
        .any(|c| !checked(c, effect, grant))
        {
            return false;
        }
    }
    !grant.effects.is_empty()
        && (grant.picks != 1 || prompt.is_some())
        && (!grant.distinct || grant.picks == 2 && seen.len() == 2 && supported_pairs(grant))
}

/// For two distinct picks an option has a partner unless the other
/// position is forced to that same skill. No combinations need be stored.
fn supported_pairs(alt: &mut ProficiencyAlternative) -> bool {
    for position in [1, 2] {
        let mut names = std::collections::BTreeSet::new();
        for b in &alt.effects {
            if b.effect.pick() != Some(position) {
                continue;
            }
            match &b.effect.subject {
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => {
                    names.insert(name.clone());
                }
                _ if !b.effect.members.is_empty() => {
                    names.extend(b.effect.members.iter().map(|m| m.name.clone()))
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
        alt.effects.retain_mut(|b| {
            let p = &mut b.effect;
            if p.pick().is_none() || p.pick() == Some(position) {
                return true;
            }
            if !p.members.is_empty() {
                p.members.retain(|m| m.name != forced);
                return !p.members.is_empty();
            }
            !matches!(
                &p.subject,
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name }
                    if name == &forced
            )
        });
    }
    [1, 2]
        .into_iter()
        .all(|pos| alt.effects.iter().any(|b| b.effect.pick() == Some(pos)))
}

fn valid_grant(grant: &mut ProficiencyGrant) -> bool {
    if grant.key.is_empty() {
        return false;
    }

    let [base, rest @ ..] = grant.alternatives.as_mut_slice() else {
        return false;
    };
    if base.replacement.is_some() || !valid(base) {
        return false;
    }
    for alt in rest {
        let Some(change) = &alt.replacement else {
            return false;
        };
        if change.condition.trim().is_empty()
            || change.subjects.is_empty()
            || change
                .subjects
                .iter()
                .any(|s| !base.effects.iter().any(|b| &b.effect.subject == s))
            || !valid(alt)
        {
            return false;
        }
    }
    true
}

impl SourceDecisions {
    pub(in crate::progression) fn finish(self, provider: Option<u8>) -> ProficiencyEvidence {
        let mut diagnostics = self.diagnostics;
        let mut keys = std::collections::BTreeSet::new();
        let mut duplicated = std::collections::BTreeSet::new();
        for g in &self.grants.0 {
            if !keys.insert(g.key.as_str()) {
                duplicated.insert(g.key.clone());
            }
        }
        let resolve = |picks, replacement, rows: Vec<ProficiencyOutcome>| {
            let (picks, distinct) = match picks {
                Picks::Fixed => (0, false),
                Picks::One => (1, false),
                Picks::DistinctPair => (2, true),
            };
            let effects = rows
                .into_iter()
                .map(|effect| ProficiencyBranch {
                    timing: super::super::timing::proficiency(provider, &effect),
                    effect,
                })
                .collect();
            ProficiencyAlternative {
                picks,
                distinct,
                replacement,
                effects,
            }
        };
        let grants = self
            .grants
            .0
            .into_iter()
            .filter_map(|pending| {
                let field = pending.base.first()?.field.clone();
                let mut grant = ProficiencyGrant {
                    inherited_from: pending.inherited_from,
                    key: pending.key,
                    alternatives: vec![resolve(pending.picks, None, pending.base)],
                };
                if let Some((change, picks, rows)) = pending.substitute {
                    grant.alternatives.push(resolve(picks, Some(change), rows));
                }
                if !duplicated.contains(&grant.key) && valid_grant(&mut grant) {
                    Some(grant)
                } else {
                    diagnostics.push(ProficiencyDiagnostic {
                        field,
                        reason: ProficiencyIssue::Conflict,
                    });
                    None
                }
            })
            .collect();
        ProficiencyEvidence {
            grants,
            diagnostics,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decision(picks: Picks, rows: Vec<ProficiencyOutcome>) -> SourceDecisions {
        let mut d = SourceDecisions::default();
        d.grants.declare("training".into(), picks, rows);
        d
    }
    fn sample(position: u8, previous: Option<usize>) -> ProficiencyOutcome {
        let mut p = ProficiencyOutcome::fixed(
            "/system/rules/4".into(),
            ProficiencySubject::Skill {
                name: "Nature".into(),
            },
            ProficiencyRank::Trained,
        );

        p.producer = Some(usize::from(position));
        p.selection = OutcomeSelection::Open;
        p.option = Some(0);
        p.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
        p.eligibility = previous.map(|producer| Guard::DifferentPick { producer });
        p
    }
    #[test]
    fn malformed_pick_dependencies_never_issue_partial_grants() {
        for rows in [
            vec![sample(1, None)],
            vec![sample(1, None), sample(2, Some(4))],
            vec![sample(1, Some(2)), sample(2, Some(1))],
            vec![sample(0, None), sample(2, None)],
        ] {
            let ProficiencyEvidence {
                grants,
                diagnostics,
            } = decision(Picks::DistinctPair, rows).finish(None);
            assert!(grants.is_empty());
            assert_eq!(diagnostics[0].reason, ProficiencyIssue::Conflict);
        }
    }
    #[test]
    fn distinct_members_must_have_an_eligible_partner() {
        let mut a = sample(1, None);
        a.subject = selected_skill();
        a.members = members()
            .filter(|m| matches!(m.name.as_str(), "Deception" | "Nature"))
            .collect();
        let mut b = sample(2, Some(1));
        b.subject = selected_skill();
        b.members = members().filter(|m| m.name == "Nature").collect();
        let fixed = ProficiencyOutcome::fixed(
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
        assert_eq!(rows[2].field, "/other");
        assert!(matches!(&rows[0].subject,ProficiencySubject::Skill{name} if name=="Deception"));
        a.members.clone_from(&b.members);
        let impossible = decision(Picks::DistinctPair, vec![a, b]).finish(None);
        assert!(impossible.grants.is_empty());
        assert_eq!(impossible.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }

    #[test]
    fn missing_domain_never_means_all_skills() {
        let mut p =
            ProficiencyOutcome::fixed("/field".into(), selected_skill(), ProficiencyRank::Expert);

        p.selection = OutcomeSelection::Open;
        let evidence = decision(Picks::One, vec![p]).finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics.len(), 1);
    }

    #[test]
    fn a_shared_key_cannot_merge_unrelated_prompts() {
        let mut a = sample(1, None);
        let mut b = sample(2, None);
        for p in [&mut a, &mut b] {
            p.decision = None;
            p.selection = OutcomeSelection::Named;
        }
        let evidence = decision(Picks::One, vec![a, b]).finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }
}
