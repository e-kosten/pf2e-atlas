//! Prepared premises for a native offer. An earlier companion grant explains
//! a requirement, but never establishes present possession.
use super::{
    AccessMechanism, Award, EntryTest, Expression, Fact, PrerequisiteEvidence, ProficiencyRank,
    ProficiencySubject, Requirement, Route, remaining,
};
use crate::progression::class_sources::{ClassFeature, ClassFeatureRole};
use crate::source_content::SourceContentLocator;
use atlas_domain::{
    CompanionCapability, Effect, Grant, OutcomeTrigger, ProficiencyOutcome, ReceiptLane,
    ReceiptRole, RecordKey,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Needs {
    pub features: BTreeSet<RecordKey>,
    pub training: bool,
    pub companions: BTreeSet<CompanionCapability>,
}

impl Route<'_> {
    fn normal_offer(self) -> Option<(u8, bool)> {
        match self {
            Self::Native { level } => Some((level, true)),
            Self::Explicit(AccessMechanism::ArchetypeFeat { level, .. }) => Some((*level, false)),
            _ => None,
        }
    }

    pub fn collect_needs(
        self,
        provider: &RecordKey,
        tree: &[Requirement<'_>],
        page: &mut BTreeMap<RecordKey, Needs>,
    ) {
        if let Self::Award(award) = self
            && familiar_on_grant(award)
        {
            page.entry(provider.clone())
                .or_default()
                .companions
                .insert(CompanionCapability::Familiar);
        } else if !tree.is_empty()
            && let Some((_, native)) = self.normal_offer()
        {
            page.entry(provider.clone())
                .or_default()
                .collect(tree, native);
        }
    }
}

// Only an exact acquisition-time guard on a verified familiar provider
// says “already”. Rechecked and composite conditions retain their full wording.
fn familiar_on_grant(award: &Award) -> bool {
    award
        .receipt
        .declaration
        .as_ref()
        .is_some_and(|d| d.evaluation == atlas_domain::ProgressionGrantTriggerTiming::OnGrant)
        && award.proof.declaration.as_ref().is_some_and(|d| d.verified)
        && matches!(
            &award.condition,
            Some(Expression::Test(atlas_domain::GuardTest::Option {
                family: atlas_domain::GrantOption::Familiar,
                ..
            }))
        )
}

pub fn prior_familiar(award: &Award, provider: &RecordKey, facts: &[Support]) -> bool {
    familiar_on_grant(award) && facts.iter().any(|support| {
        &support.source.record == provider && matches!(
            &support.fact,
            Established::Companion {key, capability: CompanionCapability::Familiar, ..} if key == provider
        )
    })
}

impl Needs {
    fn collect(&mut self, tree: &[Requirement<'_>], native: bool) {
        for node in tree {
            match node.body {
                Fact::Test(EntryTest::Record {
                    record_key,
                    evidence,
                    ..
                }) if native
                    && plain(*evidence)
                    && record_key.pack().as_str() == "classfeatures" =>
                {
                    self.features.insert(record_key.clone());
                }
                Fact::Test(EntryTest::Proficiency {
                    subject: ProficiencySubject::Skill { .. },
                    minimum: ProficiencyRank::Trained,
                }) if native => self.training = true,
                Fact::Test(EntryTest::Companion { capability, .. }) => {
                    self.companions.insert(*capability);
                }
                Fact::All(_) | Fact::Any(_) => self.collect(&node.children, native),
                _ => {}
            }
        }
    }
}

fn plain(evidence: PrerequisiteEvidence) -> bool {
    !matches!(
        evidence,
        PrerequisiteEvidence::QualifiedTitle | PrerequisiteEvidence::QualifiedIdentity
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Support {
    pub source: SourceContentLocator,
    pub level: u8,
    pub fact: Established,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Established {
    Feature {
        key: RecordKey,
        name: String,
    },
    Training(ProficiencySubject),
    Companion {
        key: RecordKey,
        name: String,
        capability: CompanionCapability,
    },
}

impl Support {
    pub fn training(
        provider: &RecordKey,
        grant: &Grant,
        step: usize,
        effect: usize,
    ) -> Option<Self> {
        let row = grant.steps.get(step)?;
        let Effect::Proficiency(rank) = row.effects.get(effect)? else {
            return None;
        };
        // Only the class's own fixed, permanent starting skill can count.
        // Discovery rows also include optional, guarded, and later increases.
        if grant.choice.is_some()
            || grant.inherited_from.is_some()
            || row.condition.is_some()
            || row.timing.trigger != OutcomeTrigger::Acquisition
            || row.timing.earliest_level.is_some_and(|level| level > 1)
            || !rank.field.starts_with("/system/trainedSkills/value/")
            || !matches!(rank.subject, ProficiencySubject::Skill { .. })
            || **rank
                != ProficiencyOutcome::fixed(
                    rank.field.clone(),
                    rank.subject.clone(),
                    ProficiencyRank::Trained,
                )
        {
            return None;
        }
        Some(Self {
            source: source(provider, rank.field.clone()),
            level: 1,
            fact: Established::Training(rank.subject.clone()),
        })
    }

    /// The checked class slot and the grant must identify the same automatic
    /// effect. A listed choice, doctrine benefit or optional receipt cannot count.
    pub fn scheduled(
        provider: &RecordKey,
        feature: &ClassFeature,
        grant: &Grant,
        name: String,
        level: u8,
    ) -> Option<Self> {
        let atlas_domain::EffectAddress(_, step, effect) = feature.receipt?;
        let row = grant.steps.get(step)?;
        let Effect::Receive(receipt) = row.effects.get(effect)? else {
            return None;
        };
        if feature.role != ClassFeatureRole::Listed
            || grant.choice.is_some()
            || row.condition.is_some()
            || row.timing.trigger != OutcomeTrigger::Level
            || row.timing.earliest_level != Some(level)
            || level == 0
            || receipt.role != ReceiptRole::Automatic
            || receipt.lane != ReceiptLane::Scheduled
            || feature.field != receipt.field
            || feature.target.as_ref() != Some(&receipt.target)
            || receipt.target.pack().as_str() != "classfeatures"
        {
            return None;
        }
        Some(Self {
            source: source(provider, receipt.field.clone()),
            level,
            fact: Established::Feature {
                key: receipt.target.clone(),
                name,
            },
        })
    }

    pub fn companion(
        provider: &RecordKey,
        field: String,
        level: u8,
        key: RecordKey,
        name: String,
        capability: CompanionCapability,
    ) -> Self {
        Self {
            source: source(provider, field),
            level,
            fact: Established::Companion {
                key,
                name,
                capability,
            },
        }
    }
}

fn source(provider: &RecordKey, field: String) -> SourceContentLocator {
    SourceContentLocator {
        record: provider.clone(),
        owners: vec![],
        field,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Evidence<'a> {
    pub path: String,
    pub condition: &'a Fact,
    pub support: Support,
}

pub(super) fn resolve<'a>(
    route: Route<'_>,
    provider: &RecordKey,
    residual: &[Requirement<'a>],
    facts: &[Support],
    evidence: &mut Vec<Evidence<'a>>,
) -> Option<Vec<Requirement<'a>>> {
    let (level, native) = route.normal_offer()?;
    let mut normal = Vec::new();
    for root in residual {
        if let Some(node) = remaining(root, &mut |node| {
            let Some(support) = facts.iter().find(|s| {
                if &s.source.record != provider || s.level == 0 {
                    return false;
                }
                match (&s.fact, node.body) {
                    (
                        Established::Feature { key, .. },
                        Fact::Test(EntryTest::Record {
                            record_key,
                            evidence,
                            ..
                        }),
                    ) => native && s.level < level && plain(*evidence) && key == record_key,
                    // Intrinsic training is present at class selection, even
                    // for a first-level class feat.
                    (
                        Established::Training(skill),
                        Fact::Test(EntryTest::Proficiency {
                            subject,
                            minimum: ProficiencyRank::Trained,
                        }),
                    ) => native && level >= 1 && skill == subject,
                    _ => false,
                }
            }) else {
                return false;
            };
            evidence.push(Evidence {
                path: node.path.clone(),
                condition: node.body,
                support: support.clone(),
            });
            true
        }) {
            normal.push(node);
        }
    }
    // A proved alternative can remove the entire branch that would have
    // needed the companion. Explain only surviving positive requirements.
    let mut pending: Vec<_> = normal.iter().rev().collect();
    while let Some(node) = pending.pop() {
        match node.body {
            Fact::All(_) | Fact::Any(_) => pending.extend(node.children.iter().rev()),
            Fact::Test(EntryTest::Companion { capability, .. }) => {
                if let Some(support) = facts.iter().find(|s| {
                    let Established::Companion {
                        key,
                        capability: given,
                        ..
                    } = &s.fact
                    else {
                        return false;
                    };
                    let scheduled = key != provider;
                    &s.source.record == provider
                        && scheduled == native
                        && s.level > 0
                        && s.level < level
                        && given == capability
                }) {
                    evidence.push(Evidence {
                        path: node.path.clone(),
                        condition: node.body,
                        support: support.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    (normal != residual).then_some(normal)
}
