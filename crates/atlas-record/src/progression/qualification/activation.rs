//! Validate a guard once. Keep the rank constraints of each possible branch
//! for the separate question of compatibility with normal entry.
use super::{EntryTest, Fact, Requirement};
use atlas_domain::GuardTest;
use atlas_domain::{
    ActivationCondition as Expression, GrantComparison as Comparison, GrantOption as OptionKind,
    ProficiencySubject,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activation {
    Unconditional,
    Conditional { branches: Vec<Branch> },
    Impossible,
    Indeterminate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Branch {
    /// Allowed rank range after intersecting all tests on that same skill.
    pub(super) ranks: BTreeMap<String, (u8, u8)>,
    pub(super) familiar: bool,
    levels: Option<Vec<u8>>,
}

impl Activation {
    pub fn prepare(expression: Option<&Expression>) -> Self {
        let Some(expression) = expression else {
            return Self::Unconditional;
        };
        let mut branches = Vec::new();
        if expand(vec![expression], vec![], &mut branches, &mut 256).is_none() {
            Self::Indeterminate
        } else if branches.is_empty() {
            Self::Impossible
        } else {
            Self::Conditional { branches }
        }
    }

    /// A known provider cannot supply a rechecked or immediate grant in a
    /// branch whose last possible level precedes that provider.
    pub(crate) fn restrict_to_provider(&mut self, level: Option<u8>) {
        if let (Some(provider), Self::Conditional { branches }) = (level, &mut *self) {
            branches.retain(|branch| {
                branch
                    .levels
                    .as_ref()
                    .is_none_or(|levels| levels.iter().any(|n| *n >= provider))
            });
            if branches.is_empty() {
                *self = Self::Impossible;
            }
        }
    }

    pub fn opportunity(&self, level: Option<u8>) -> Option<u8> {
        match self {
            Self::Unconditional => level,
            Self::Conditional { branches } => branches
                .iter()
                .filter_map(|branch| match &branch.levels {
                    Some(levels) => levels.iter().copied().find(|n| Some(*n) >= level),
                    None => level,
                })
                .min(),
            _ => None,
        }
    }

    pub fn supported(&self) -> bool {
        matches!(self, Self::Unconditional | Self::Conditional { .. })
    }

    pub(super) fn permits_entry(&self, provider: &[Requirement<'_>]) -> bool {
        let mut budget = 256;
        match self {
            Self::Unconditional => true,
            Self::Conditional { branches } => branches.iter().all(|branch| {
                branch.ranks.is_empty()
                    || provider
                        .iter()
                        .all(|node| compatible(node, &branch.ranks, &mut budget))
            }),
            _ => false,
        }
    }
}

fn compatible(
    node: &Requirement<'_>,
    ranks: &BTreeMap<String, (u8, u8)>,
    budget: &mut usize,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match node.body {
        Fact::All(_) => {
            !node.children.is_empty()
                && node
                    .children
                    .iter()
                    .all(|child| compatible(child, ranks, budget))
        }
        Fact::Any(_) => node
            .children
            .iter()
            .any(|child| compatible(child, ranks, budget)),
        Fact::Test(EntryTest::Proficiency {
            subject: ProficiencySubject::Skill { name },
            minimum,
        }) => ranks
            .get(name)
            .is_none_or(|(_, rank)| *rank >= minimum.value()),
        Fact::Test(EntryTest::AttributeMinimum { .. }) => true,
        Fact::Test(EntryTest::Record { evidence, .. }) => {
            *evidence != crate::progression::PrerequisiteEvidence::QualifiedTitle
        }
        _ => false,
    }
}

fn expand<'a>(
    mut pending: Vec<&'a Expression>,
    mut facts: Vec<(&'a Expression, bool)>,
    out: &mut Vec<Branch>,
    budget: &mut usize,
) -> Option<()> {
    while let Some(expr) = pending.pop() {
        *budget = budget.checked_sub(1)?;
        match expr {
            Expression::All(children) if !children.is_empty() && children.len() <= *budget => {
                pending.extend(children)
            }
            Expression::Any(children) if !children.is_empty() && children.len() <= *budget => {
                for child in children {
                    let mut next = pending.clone();
                    next.push(child);
                    expand(next, facts.clone(), out, budget)?;
                }
                return Some(());
            }
            _ => {
                let (atom, negative) = match expr {
                    Expression::Not(child) => (child.as_ref(), true),
                    _ => (expr, false),
                };
                match atom {
                    Expression::Test(GuardTest::Choice {
                        parent, producer, ..
                    }) => {
                        let mut before = *producer;
                        let mut guard = parent.as_deref();
                        while let Some(binding) = guard {
                            *budget = budget.checked_sub(1)?;
                            let Expression::Test(GuardTest::Choice {
                                parent, producer, ..
                            }) = binding
                            else {
                                return None;
                            };
                            if *producer >= before {
                                return None;
                            }
                            before = *producer;
                            if !negative {
                                facts.push((binding, false));
                            }
                            guard = parent.as_deref();
                        }
                    }
                    Expression::Test(GuardTest::Option {
                        family: OptionKind::Runtime,
                        ..
                    }) => return None,
                    Expression::Test(GuardTest::PriorRank {
                        subject: ProficiencySubject::Skill { .. },
                        ..
                    })
                    | Expression::Test(GuardTest::Level { .. })
                    | Expression::Test(GuardTest::Option { .. }) => {}
                    _ => return None,
                }
                facts.push((atom, negative));
            }
        }
    }
    if let Some(branch) = intersect(&facts) {
        out.push(branch);
    }
    Some(())
}

fn matches_bound(candidate: u8, op: Comparison, value: u8) -> bool {
    match op {
        Comparison::Exact => candidate == value,
        Comparison::AtLeast => candidate >= value,
        Comparison::Above => candidate > value,
        Comparison::Below => candidate < value,
        Comparison::AtMost => candidate <= value,
    }
}

fn intersect(facts: &[(&Expression, bool)]) -> Option<Branch> {
    let mut branch = Branch::default();
    for &(atom, negative) in facts {
        match atom {
            Expression::Test(GuardTest::PriorRank{subject:atlas_domain::ProficiencySubject::Skill{name:skill},..})=>{
                if branch.ranks.contains_key(skill) {continue;}
                let mut accepted=(0..=4).filter(|&n|facts.iter().all(|(test,neg)|match test {
                    Expression::Test(GuardTest::PriorRank{subject:atlas_domain::ProficiencySubject::Skill{name:other},rank,comparison}) if skill==other =>matches_bound(n,*comparison,rank.value()) != *neg,
                    _=>true,
                }));
                let low=accepted.next()?;
                // A negated comparison excludes an assignment but does not grant a rank.
                let floor=if facts.iter().any(|(test,neg)| !neg && matches!(test,Expression::Test(GuardTest::PriorRank{subject:atlas_domain::ProficiencySubject::Skill{name:other},comparison:Comparison::Exact|Comparison::AtLeast|Comparison::Above,..}) if skill==other)) {low}else{0};
                branch.ranks.insert(skill.clone(),(floor,accepted.next_back().unwrap_or(low)));
            }
            Expression::Test(GuardTest::Level{..})=>{
                if branch.levels.is_some() {continue;}
                let levels=(1..=20).filter(|&n|facts.iter().all(|(test,neg)|match test {
                    Expression::Test(GuardTest::Level{level,comparison})=>matches_bound(n,*comparison,*level) != *neg,
                    _=>true,
                })).collect::<Vec<_>>();
                if levels.is_empty() {return None;}
                branch.levels=Some(levels);
            }
            Expression::Test(GuardTest::Option{family,value,producer,..})=>{
                if *family==OptionKind::Familiar && !negative {branch.familiar=true;}
                if facts.iter().any(|(test,neg)|matches!(test,
                    Expression::Test(GuardTest::Option{family:f,value:v,producer:p,..})
                    if f==family && ((v==value && producer==p && negative!=*neg) ||
                        (!negative && !neg && matches!(family,OptionKind::Class|OptionKind::Heritage) && v!=value)))) {
                    return None;
                }
            }
            Expression::Test(GuardTest::Choice{producer,option,..})=>{
                if facts.iter().any(|(test,neg)|matches!(test,
                    Expression::Test(GuardTest::Choice{producer:p,option:o,..})
                    if producer==p && ((option==o && negative!=*neg) || (!negative && !neg && option!=o)))) {
                    return None;
                }
            }
            _=>return None,
        }
    }
    Some(branch)
}
