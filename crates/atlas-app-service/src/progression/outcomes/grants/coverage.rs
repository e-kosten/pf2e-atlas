//! A formatting attempt borrows one alternative. Record exactly the tests
//! expressed by the completed wording or table. Equal terms in other steps,
//! bindings and guard roles remain independent.
use super::{Alternative, GrantComparison, Guard, GuardRole, ProficiencyState, RankRef, Subject};
use atlas_domain::GuardTest;

#[derive(Default)]
pub(in crate::progression::outcomes) struct Coverage<'a>(Vec<(GuardRole, &'a Guard)>);

pub(super) struct Rendered<'a, T> {
    pub(super) value: T,
    pub(super) covered: Coverage<'a>,
}

pub(super) fn render<'a, T>(
    build: impl FnOnce(&mut Coverage<'a>) -> Option<T>,
) -> Option<Rendered<'a, T>> {
    let mut covered = Coverage::default();
    let value = build(&mut covered)?;
    Some(Rendered { value, covered })
}

impl<'a> Coverage<'a> {
    pub(super) fn merge(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub(in crate::progression::outcomes) fn express(&mut self, role: GuardRole, test: &'a Guard) {
        self.0.push((role, test));
    }

    pub(in crate::progression::outcomes) fn contains(&self, role: GuardRole, test: &Guard) -> bool {
        self.0
            .iter()
            .any(|(r, g)| *r == role && std::ptr::eq(*g, test))
    }

    pub(in crate::progression::outcomes) fn replacement_trigger(
        &mut self,
        availability: &'a Option<Guard>,
        change: &atlas_domain::ProficiencyReplacement,
    ) {
        let Some(guard) = availability else {
            return;
        };
        let prior = |g: &Guard| matches!(g,Guard::Test(GuardTest::PriorRank{subject,comparison:GrantComparison::AtLeast,..}) if change.subjects.contains(subject));
        let paired = |g: &Guard| {
            let Guard::All(children) = g else {
                return false;
            };
            let (selector, rank) = match children.as_slice() {
                [selector @ Guard::Test(GuardTest::Choice { .. }), rank]
                | [rank, selector @ Guard::Test(GuardTest::Choice { .. })] => (selector, rank),
                _ => return false,
            };
            matches!((selector,rank),(atlas_domain::ActivationCondition::Test(GuardTest::Choice{value,..}),Guard::Test(GuardTest::PriorRank{subject:Subject::Skill{name},..}))
                if name.eq_ignore_ascii_case(value) && prior(rank))
        };
        conjuncts(guard, &mut |term| {
            if prior(term)
                || matches!(term,Guard::Any(terms) if !terms.is_empty() && terms.iter().all(paired))
            {
                self.express(GuardRole::Availability, term);
            }
        });
    }

    /// A distinct pair covers only its own first pick. A separate prompt
    /// elsewhere on the same owner can impose a further exclusion.
    pub(super) fn distinct_pair(&mut self, choice: &Alternative<'a>) {
        if !choice.distinct || choice.picks != 2 {
            return;
        }
        for b in &choice.effects {
            let p = b.effect;
            if p.pick() != Some(2) {
                continue;
            }
            if let Some(test) = &p.eligibility {
                conjuncts(test, &mut |term| {
                    if let Guard::Test(GuardTest::DifferentPick { producer }) = term
                        && choice.effects.iter().any(|first| {
                            first.effect.pick() == Some(1)
                                && first.effect.producer == Some(*producer)
                        })
                    {
                        self.express(GuardRole::Eligibility, term);
                    }
                });
            }
        }
    }
}

pub(in crate::progression::outcomes) fn conjuncts<'a>(
    test: &'a Guard,
    visit: &mut impl FnMut(&'a Guard),
) {
    if let Guard::All(parts) = test {
        for part in parts {
            conjuncts(part, visit);
        }
    } else {
        visit(test);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Prior<'a> {
    pub(super) subject: &'a Subject,
    pub(super) comparison: GrantComparison,
    pub(super) from: ProficiencyState,
    pub(super) role: GuardRole,
    term: &'a Guard,
}

impl<'a> Prior<'a> {
    pub(super) fn express(self, covered: &mut Coverage<'a>) {
        covered.express(self.role, self.term)
    }
}

/// Prefer the acquisition requirement. A separate activation, even an
/// identical rank test, stays attached to the stage where it is evaluated.
pub(super) fn prior<'a>(branch: &RankRef<'a>) -> Option<Prior<'a>> {
    let p = branch.effect;
    for (role, test) in [
        (GuardRole::Eligibility, &p.eligibility),
        (GuardRole::Activation, branch.activation),
    ] {
        let Some(test) = test else { continue };
        let mut found = None;
        let mut multiple = false;
        conjuncts(test, &mut |term| {
            if let Guard::Test(GuardTest::PriorRank {
                subject,
                comparison,
                rank,
            }) = term
                && subject == &p.subject
            {
                multiple |= found
                    .replace(Prior {
                        subject,
                        comparison: *comparison,
                        from: *rank,
                        role,
                        term,
                    })
                    .is_some();
            }
        });
        if multiple {
            return None;
        }
        if found.is_some() {
            return found;
        }
    }
    None
}
