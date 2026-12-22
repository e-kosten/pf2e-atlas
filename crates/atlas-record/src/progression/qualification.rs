//! Resolve one selected occurrence against its own checked premises. No
//! storage, source reader, label, or UI policy participates in this proof.
use crate::progression::EntryTest;
use atlas_domain::{GuardTest, ReceiptLane};
mod activation;
pub mod normal;
use super::{
    AwardSkills, BuildCondition, EntryCondition as Fact, PrerequisiteClause, PrerequisiteEvidence,
    ProficiencyRank, ProficiencySubject, SelectionRequirement,
    access::{
        AccessMechanism,
        qualification::{AuthoredPrerequisiteRule as Authored, Clause},
    },
    awards::Award,
};
pub use activation::Activation;
use atlas_domain::{ActivationCondition as Expression, RecordKey, SelectedClassOption};
use std::collections::BTreeSet;

pub use atlas_domain::ProgressionRoutePrerequisitePolicy as Policy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alternative {
    pub skill: String,
    pub class: String,
}

/// Exact addresses continue to refer to the original requirement after
/// simplifying a group. A guarded alternative modifies only that addressed leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement<'a> {
    pub body: &'a Fact,
    pub locator: &'a crate::source_content::SourceContentLocator,
    pub below_any: bool,
    pub path: String,
    pub children: Vec<Self>,
    pub alternative: Option<Alternative>,
}

pub fn requirements<'a>(clauses: &'a [PrerequisiteClause]) -> Vec<Requirement<'a>> {
    let mut roots = Vec::with_capacity(clauses.len());
    let mut open = Vec::<Requirement<'_>>::new();
    let mut finish = |open: &mut Vec<Requirement<'a>>, depth: usize| {
        while open.len() > depth
            && let Some(child) = open.pop()
        {
            if let Some(parent) = open.last_mut() {
                parent.children.push(child);
            } else {
                roots.push(child);
            }
        }
    };
    for (index, clause) in clauses.iter().enumerate() {
        clause.visit_nodes(index, |body, path, depth, below_any| {
            finish(&mut open, depth);
            open.push(Requirement {
                body,
                locator: &clause.locator,
                path: path.into(),
                below_any,
                children: Vec::new(),
                alternative: None,
            });
        });
    }
    finish(&mut open, 0);
    roots
}

#[derive(Default)]
pub enum Route<'a> {
    #[default]
    Offer,
    Native {
        level: u8,
        facts: &'a [normal::Support],
    },
    Explicit(&'a AccessMechanism, &'a [normal::Support]),
    Award(&'a Award),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Qualification<'a> {
    pub policy: Policy,
    pub residual: Vec<Requirement<'a>>,
    pub normal_entry: Option<Vec<Requirement<'a>>>,
    pub waived: Vec<Requirement<'a>>,
    pub proved: Vec<Proof>,
    pub entry_evidence: Vec<normal::Evidence<'a>>,
}

impl Qualification<'_> {
    pub fn training_fields(&self) -> BTreeSet<String> {
        let mut fields = BTreeSet::new();
        for proof in &self.proved {
            if let Premise::Training { field, producer } = &proof.premise {
                fields.insert(field.clone());
                if let Some(index) = producer {
                    fields.insert(format!("/system/rules/{index}"));
                }
            }
        }
        fields
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Proof {
    pub path: String,
    pub premise: Premise,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Premise {
    Provider,
    Declaration,
    Exception,
    Training {
        field: String,
        producer: Option<usize>,
    },
    NormalEntry {
        path: String,
    },
}

impl Route<'_> {
    fn policy(&self, has_requirements: bool) -> (Policy, Option<&Authored>) {
        let (rule, default) = match self {
            Self::Award(receipt) => (
                receipt.proof.exception.as_ref().map(|(rule, _)| rule),
                if has_requirements {
                    Policy::Unresolved
                } else {
                    Policy::Applies
                },
            ),
            Self::Explicit(AccessMechanism::ArchetypeFeat { listing, .. }, _) => (
                listing.exception.as_ref(),
                if listing.uncertain {
                    Policy::Unresolved
                } else {
                    Policy::Applies
                },
            ),
            Self::Explicit(
                AccessMechanism::Selectable {
                    selection:
                        atlas_domain::AccessSelection::MulticlassDedication {
                            waive_attributes_if_aiuvarin: true,
                            ..
                        },
                    ..
                },
                _,
            ) => (None, Policy::Adjusted),
            _ => (None, Policy::Applies),
        };
        (
            match rule {
                Some(Authored::Applies) => Policy::Applies,
                Some(Authored::Waived) => Policy::Waived,
                Some(_) => Policy::Adjusted,
                None => default,
            },
            rule,
        )
    }
}

pub fn qualify<'a>(
    provider: &RecordKey,
    target: &RecordKey,
    route: Route<'_>,
    provider_tree: &[Requirement<'_>],
    target_tree: &[Requirement<'a>],
) -> Qualification<'a> {
    // A valid waiver cannot transfer to an adjacent receipt or a different
    // provider. Check the prepared proof addresses before removing any leaf.
    if let Route::Award(receipt) = route
        && !receipt.addressed_to(provider, target)
    {
        return Qualification {
            policy: Policy::Unresolved,
            residual: target_tree.to_vec(),
            normal_entry: None,
            waived: Vec::new(),
            proved: Vec::new(),
            entry_evidence: Vec::new(),
        };
    }
    let (mut policy, authored) = route.policy(!target_tree.is_empty());
    let mut waived = Vec::new();
    let mut proved = Vec::new();
    let mut waive = |node: &Requirement<'a>| {
        let matches = match (authored, node.body) {
            (Some(Authored::CountsAs(key)), _) => is_record(node, key),
            (
                Some(Authored::Waive(Clause::Trained(skill))),
                Fact::Test(EntryTest::Proficiency {
                    subject: ProficiencySubject::Skill { name },
                    minimum: ProficiencyRank::Trained,
                }),
            ) => name == skill,
            (
                Some(Authored::Waive(Clause::Muse(key))),
                Fact::Test(EntryTest::BuildCondition {
                    condition:
                        BuildCondition::Selection(SelectionRequirement::ClassOption {
                            selector: SelectedClassOption::BardMuse,
                            option,
                        }),
                    ..
                }),
            ) => &option.record_key == key,
            _ => false,
        };
        if matches {
            if matches!(authored, Some(Authored::Waive(_))) {
                waived.push(node.clone());
            }
            proved.push(Proof {
                path: node.path.clone(),
                premise: Premise::Exception,
            });
        }
        matches
    };
    use std::borrow::Cow;
    let mut applicable = match policy {
        Policy::Waived => Cow::Borrowed(&[][..]),
        Policy::Adjusted => Cow::Owned(
            target_tree
                .iter()
                .filter_map(|node| remaining(node, &mut waive))
                .collect::<Vec<_>>(),
        ),
        _ => Cow::Borrowed(target_tree),
    };
    match authored {
        Some(Authored::CountsAs(_)) if proved.is_empty() => policy = Policy::Applies,
        Some(Authored::Waive(clause)) if waived.is_empty() => {
            policy = match clause {
                Clause::Muse(_) => Policy::Applies,
                Clause::Trained(_) => Policy::Unresolved,
            }
        }
        Some(Authored::AlternativeSkill {
            original,
            alternative,
            class,
        }) => {
            let mut changed = false;
            for node in applicable.to_mut() {
                changed |= substitute(node, original, alternative, class);
            }
            if !changed {
                policy = Policy::Applies;
            }
        }
        _ => {}
    }
    let receipt = match route {
        Route::Award(receipt) => Some(receipt),
        _ => None,
    };
    let declaration = receipt.and_then(|r| r.proof.declaration.as_ref());
    let activation = declaration.map(|d| &d.activation);
    let viable = provider != target
        && receipt.is_none_or(|r| {
            r.receipt.substitution.is_some() || declaration.is_some_and(|d| d.verified)
        });
    let mut established = |node: &Requirement<'_>| {
        if !viable {
            return false;
        }
        let premise = if is_record(node, provider) {
            Premise::Provider
        } else if activation.is_some_and(|guard| stated_trigger(node, guard)) {
            Premise::Declaration
        } else if let Some(addresses) =
            receipt.and_then(|r| training_evidence(node, &r.proof.training, r.condition.as_ref()))
        {
            for (field, producer) in addresses {
                proved.push(Proof {
                    path: node.path.clone(),
                    premise: Premise::Training {
                        field: field.to_owned(),
                        producer,
                    },
                });
            }
            return true;
        } else {
            return false;
        };
        proved.push(Proof {
            path: node.path.clone(),
            premise,
        });
        true
    };
    let residual = applicable
        .iter()
        .filter_map(|node| remaining(node, &mut established))
        .collect::<Vec<_>>();
    let entry = receipt.is_some_and(|receipt| {
        receipt.receipt.lane == ReceiptLane::Fixed
            || (receipt.receipt.lane == ReceiptLane::Declared
                && declaration.is_some_and(|d| {
                    d.rule_index.is_some()
                        && receipt.receipt.declaration.as_ref().is_some_and(|decl| {
                            decl.evaluation == atlas_domain::ProgressionGrantTriggerTiming::OnGrant
                        })
                }))
    });
    let mut entry_evidence = Vec::new();
    let normal_entry = if viable
        && entry
        && !residual.is_empty()
        && !provider_tree.is_empty()
        && activation.is_none_or(|guard| guard.permits_entry(provider_tree))
    {
        let normal = residual
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |needed| {
                    let Some(premise) =
                        provider_tree.iter().find(|premise| proves(premise, needed))
                    else {
                        return false;
                    };
                    proved.push(Proof {
                        path: needed.path.clone(),
                        premise: Premise::NormalEntry {
                            path: premise.path.clone(),
                        },
                    });
                    true
                })
            })
            .collect::<Vec<_>>();
        (normal != residual).then_some(normal)
    } else if viable && !residual.is_empty() && matches!(policy, Policy::Applies | Policy::Adjusted)
    {
        match route {
            Route::Native { level, facts } if !facts.is_empty() => {
                normal::resolve(provider, &residual, level, true, facts, &mut entry_evidence)
            }
            Route::Explicit(AccessMechanism::ArchetypeFeat { level, .. }, facts)
                if !facts.is_empty() =>
            {
                normal::resolve(
                    provider,
                    &residual,
                    *level,
                    false,
                    facts,
                    &mut entry_evidence,
                )
            }
            _ => None,
        }
    } else {
        None
    };
    Qualification {
        policy,
        residual,
        normal_entry,
        waived,
        proved,
        entry_evidence,
    }
}

fn substitute(node: &mut Requirement<'_>, original: &str, alternative: &str, class: &str) -> bool {
    if matches!(node.body, Fact::Test(EntryTest::Proficiency{subject:ProficiencySubject::Skill{name},..}) if name==original)
    {
        node.alternative = Some(Alternative {
            skill: alternative.into(),
            class: class.into(),
        });
        return true;
    }
    let mut changed = false;
    for child in &mut node.children {
        changed |= substitute(child, original, alternative, class);
    }
    changed
}

fn is_record(node: &Requirement<'_>, key: &RecordKey) -> bool {
    matches!(node.body,Fact::Test(EntryTest::Record{record_key,evidence,..}) if *evidence!=PrerequisiteEvidence::QualifiedTitle && record_key==key)
}

fn proves(premise: &Requirement<'_>, needed: &Requirement<'_>) -> bool {
    match (premise.body, needed.body) {
        (Fact::Any(_), _) => {
            !premise.children.is_empty()
                && premise.children.iter().all(|child| proves(child, needed))
        }
        (Fact::All(_), _) if premise.children.iter().any(|child| proves(child, needed)) => true,
        (_, Fact::Any(_)) => needed.children.iter().any(|child| proves(premise, child)),
        (_, Fact::All(_)) => {
            !needed.children.is_empty()
                && needed.children.iter().all(|child| proves(premise, child))
        }
        (
            Fact::Test(EntryTest::AttributeMinimum { attribute, minimum }),
            Fact::Test(EntryTest::AttributeMinimum {
                attribute: required,
                minimum: floor,
            }),
        ) => attribute == required && minimum >= floor,
        (Fact::Test(EntryTest::Proficiency { subject, minimum }), _) => {
            covers(needed, subject, *minimum)
        }
        (Fact::Test(EntryTest::Record { record_key, .. }), _) => {
            is_record(premise, record_key) && is_record(needed, record_key)
        }
        _ => false,
    }
}

fn stated_trigger(needed: &Requirement<'_>, activation: &Activation) -> bool {
    let Activation::Conditional { branches } = activation else {
        return false;
    };
    !branches.is_empty()
        && branches.iter().all(|branch| {
            branch.familiar
                && matches!(
                    needed.body,
                    Fact::Test(EntryTest::Companion {
                        capability: atlas_domain::CompanionCapability::Familiar,
                        ..
                    })
                )
                || branch.ranks.iter().any(|(name, (low, _))| {
                    atlas_domain::ProficiencyState::from_value(u64::from(*low))
                        .and_then(|r| r.earned())
                        .is_some_and(|rank| {
                            covers(
                                needed,
                                &ProficiencySubject::Skill { name: name.clone() },
                                rank,
                            )
                        })
                })
        })
}

/// Only true clauses disappear. Unsupported or empty source groups are retained.
fn remaining<'a>(
    node: &Requirement<'a>,
    covered: &mut impl FnMut(&Requirement<'a>) -> bool,
) -> Option<Requirement<'a>> {
    if matches!(node.body, Fact::Not(_)) {
        return Some(node.clone());
    }
    if covered(node) {
        return None;
    }
    if node.children.is_empty() {
        return Some(node.clone());
    }
    let mut children = node
        .children
        .iter()
        .filter_map(|child| remaining(child, covered))
        .collect::<Vec<_>>();
    if matches!(node.body, Fact::Any(_)) && node.children.len() != children.len() {
        return None;
    }
    match children.len() {
        0 => None,
        1 => children.pop(),
        _ => Some(Requirement {
            body: node.body,
            locator: node.locator,
            below_any: node.below_any,
            path: node.path.clone(),
            alternative: node.alternative.clone(),
            children,
        }),
    }
}

fn implies_subject(given: &ProficiencySubject, required: &ProficiencySubject) -> bool {
    use atlas_domain::SkillGroup::{AnyLore, AnySkill, RecallKnowledge};
    if given == required {
        return true;
    }
    let ProficiencySubject::SkillGroup { group } = required else {
        return false;
    };
    // Player Core skill actions, also listed in the pinned GM screen.
    match given {
        ProficiencySubject::Skill { name } => {
            *group == AnySkill
                || (*group == RecallKnowledge
                    && matches!(
                        name.as_str(),
                        "Arcana"
                            | "Crafting"
                            | "Medicine"
                            | "Nature"
                            | "Occultism"
                            | "Religion"
                            | "Society"
                    ))
        }
        ProficiencySubject::Lore { .. } | ProficiencySubject::SkillGroup { group: AnyLore } => {
            matches!(group, AnyLore | AnySkill | RecallKnowledge)
        }
        _ => false,
    }
}

fn covers(node: &Requirement<'_>, skill: &ProficiencySubject, rank: ProficiencyRank) -> bool {
    match node.body {
        Fact::Any(_) => node.children.iter().any(|child| covers(child, skill, rank)),
        Fact::All(_) => {
            !node.children.is_empty()
                && node.children.iter().all(|child| covers(child, skill, rank))
        }
        Fact::Test(EntryTest::Proficiency { subject, minimum }) => {
            rank >= *minimum && implies_subject(skill, subject)
        }
        _ => false,
    }
}

type TrainingAddresses<'a> = BTreeSet<(&'a str, Option<usize>)>;

struct Training<'a> {
    subject: &'a ProficiencySubject,
    rank: ProficiencyRank,
    field: &'a str,
    producer: Option<usize>,
}

impl<'a> Training<'a> {
    fn address(&self) -> (&'a str, Option<usize>) {
        (self.field, self.producer)
    }
}

/// Check a complete condition under one supported assignment. A failed arm
/// cannot leak its evidence to another arm. Respect distinct subjects even
/// when a recipient has two upgrades of the same skill.
fn assignment<'a>(node: &Requirement<'_>, facts: &[Training<'a>]) -> Option<TrainingAddresses<'a>> {
    match node.body {
        Fact::All(_) if !node.children.is_empty() => {
            let mut evidence = BTreeSet::new();
            for child in &node.children {
                evidence.extend(assignment(child, facts)?);
            }
            Some(evidence)
        }
        Fact::Any(_) => node
            .children
            .iter()
            .find_map(|child| assignment(child, facts)),
        Fact::Test(EntryTest::DistinctSkillProficiencies {
            skills: set,
            minimums,
        }) => {
            let eligible = |fact: &Training<'_>| {
                matches!(fact.subject,ProficiencySubject::Skill{name} if
                matches!(name.as_str(),"Arcana"|"Nature") ||
                *set==atlas_domain::DistinctSkillSet::MagicalTraditions && matches!(name.as_str(),"Occultism"|"Religion"))
            };
            for first in facts
                .iter()
                .filter(|f| eligible(f) && f.rank >= minimums[0])
            {
                if let Some(second) = facts
                    .iter()
                    .find(|f| eligible(f) && first.subject != f.subject && f.rank >= minimums[1])
                {
                    return Some(BTreeSet::from([first.address(), second.address()]));
                }
            }
            None
        }
        Fact::Test(EntryTest::Proficiency { .. }) => facts
            .iter()
            .filter(|fact| covers(node, fact.subject, fact.rank))
            .min_by_key(|fact| matches!(fact.subject, ProficiencySubject::Lore { .. }))
            .map(|fact| BTreeSet::from([fact.address()])),
        _ => None,
    }
}

/// A mandatory choice proves the whole group when every viable selection
/// proves it together with its fixed siblings. Keep independent prompts apart.
fn training_evidence<'a>(
    node: &Requirement<'_>,
    skills: &'a AwardSkills,
    trigger: Option<&Expression>,
) -> Option<TrainingAddresses<'a>> {
    if skills.fixed.is_empty() && skills.choices.is_empty() && skills.pairs.is_empty() {
        return None;
    }
    let mut facts = skills
        .fixed
        .iter()
        .map(|skill| Training {
            subject: &skill.subject,
            rank: skill.rank,
            field: &skill.field,
            producer: skill.producer,
        })
        .collect::<Vec<_>>();
    if let Some(fixed) = assignment(node, &facts) {
        return Some(fixed);
    }
    for [first, second] in &skills.pairs {
        // Both domains contain only checked standard skills. The maximum
        // is 16 × 15 ordered assignments, with no stored Cartesian product.
        let mut supported = false;
        let mut evidence = BTreeSet::new();
        let mut pairs = first.options.iter().flat_map(|a| {
            second
                .options
                .iter()
                .filter(move |b| *b != a)
                .map(move |b| (a, b))
        });
        if pairs.all(|(a, b)| {
            supported = true;
            for (subject, slot) in [(a, first), (b, second)] {
                facts.push(Training {
                    subject,
                    rank: slot.rank,
                    field: &slot.field,
                    producer: slot.producer,
                });
            }
            let result = assignment(node, &facts);
            facts.truncate(skills.fixed.len());
            result.is_some_and(|addresses| {
                evidence.extend(addresses);
                true
            })
        }) && supported
        {
            // A singleton may be forced by its sibling. Keep both premises.
            evidence.extend([first, second].map(|s| (s.field.as_str(), s.producer)));
            return Some(evidence);
        }
    }
    for choice in &skills.choices {
        let options = match trigger {
            Some(Expression::Test(GuardTest::Choice {
                producer,
                option,
                value,
                parent: None,
                ..
            })) if Some(*producer) == choice.producer => {
                let Some(skill)=choice.options.get(*option).filter(|skill|
                        matches!(skill,ProficiencySubject::Skill{name} if name.eq_ignore_ascii_case(value)))
                    else {continue};
                std::slice::from_ref(skill)
            }
            _ => choice.options.as_slice(),
        };
        let mut evidence = BTreeSet::new();
        if !options.is_empty()
            && options.iter().all(|subject| {
                facts.push(Training {
                    subject,
                    rank: choice.rank,
                    field: &choice.field,
                    producer: choice.producer,
                });
                let result = assignment(node, &facts);
                facts.pop();
                result.is_some_and(|addresses| {
                    evidence.extend(addresses);
                    true
                })
            })
        {
            return Some(evidence);
        }
    }
    None
}

#[cfg(test)]
mod tests;
