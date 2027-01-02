use super::{
    RecordKey, SpellLearning,
    sources::{Inherit, InnatePrior},
};
use atlas_domain::{FocusSpell, SpellDomain};

/// Dependencies for a hypothetical exploration. The picked answers and
/// their lifetime stay with the caller.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SpellDependency {
    PriorSelection {
        flag: String,
        members: std::collections::BTreeMap<RecordKey, String>,
    },
    ChosenSchool {
        schools: Vec<RecordKey>,
        inherited: std::collections::BTreeMap<RecordKey, Vec<RecordKey>>,
    },
    TraditionChoice(Vec<atlas_domain::SpellTradition>),
    Eidolon,
    OtherTradition,
    SameAlternateTradition(RecordKey),
    ExcludeEarlier {
        source: RecordKey,
        spells: Vec<RecordKey>,
    },
    InnateTradition {
        sources: std::collections::BTreeMap<RecordKey, Vec<atlas_domain::SpellTradition>>,
        different_on_repeat: bool,
        requires_base: bool,
    },
    AncestryInnate,
    Preparation {
        pool: atlas_domain::SpellPool,
        candidates: RecordKey,
    },
    InitialDomain {
        rows: Vec<SpellDomain>,
        alternate: bool,
    },
    AdvancedDomain(Vec<SpellDomain>),
    MysteryDomain {
        domains: std::collections::BTreeMap<RecordKey, Vec<String>>,
        rows: Vec<SpellDomain>,
        advanced: bool,
    },
    Attunement {
        primary_limits: Vec<(RecordKey, u8, u8)>,
        stages: Vec<(RecordKey, u8, u8)>,
    },
    Apparition {
        vessel: RecordKey,
    },
}
pub(super) fn excluded_pick(
    owner: &RecordKey,
    target: &RecordKey,
) -> atlas_domain::ActivationCondition {
    use atlas_domain::{ActivationCondition as When, GuardTest};
    When::Not(Box::new(When::Test(GuardTest::PriorSelection {
        providers: vec![owner.to_string()],
        flag: "focus-spell".into(),
        value: target.to_string(),
    })))
}

impl SpellDependency {
    pub fn governs(&self, award: &crate::progression::awards::Award) -> bool {
        use atlas_domain::{ActivationCondition as When, GuardTest, SpellBenefit};
        let Some(benefit) = &award.receipt.spell else {
            return false;
        };
        match self {
            Self::PriorSelection { flag, .. } => {
                fn bound(condition: &When, flag: &str) -> bool {
                    match condition {
                        When::Test(GuardTest::PriorSelection { flag: f, .. }) => f == flag,
                        When::Any(children) | When::All(children) => {
                            children.iter().any(|c| bound(c, flag))
                        }
                        _ => false,
                    }
                }
                award.condition.as_ref().is_some_and(|c| bound(c, flag))
            }
            Self::InitialDomain { .. } | Self::AdvancedDomain(_) | Self::MysteryDomain { .. } => {
                award
                    .proof
                    .spell_selection
                    .as_ref()
                    .is_some_and(|s| s.domain.is_some())
            }
            Self::ChosenSchool { .. } => award
                .proof
                .spell_selection
                .as_ref()
                .is_some_and(|s| !s.suppliers.is_empty()),
            Self::ExcludeEarlier { source, spells } => {
                let target = &award.receipt.target;
                spells.contains(target)
                    && award
                        .proof
                        .spell_selection
                        .as_ref()
                        .is_some_and(|s| s.suppliers == std::slice::from_ref(source))
                    && award.condition.as_ref() == Some(&excluded_pick(source, target))
            }
            Self::Apparition { .. } => {
                matches!(
                    benefit,
                    SpellBenefit::Focus {
                        role: atlas_domain::FocusSpell::PrimaryApparition,
                        ..
                    }
                )
            }
            _ => false,
        }
    }

    pub fn applies_to(&self, stage: &atlas_domain::SpellAdvancement) -> bool {
        if matches!(
            stage.effect,
            atlas_domain::SpellAdvancementEffect::Adaptation { .. }
        ) {
            return matches!(self, Self::SameAlternateTradition(_) | Self::OtherTradition);
        }
        let atlas_domain::SpellAdvancementEffect::Contribution { rule } = stage.effect else {
            return false;
        };
        match self {
            Self::InnateTradition { .. } => {
                rule.operation.change() == atlas_domain::SpellChange::Innate
            }
            Self::AncestryInnate => matches!(
                rule.operation,
                atlas_domain::SpellOperation::Repertoire {
                    limit: atlas_domain::RepertoireTerms::AncestryInnate,
                    ..
                }
            ),
            Self::Preparation { pool, .. } => {
                matches!(rule.operation,atlas_domain::SpellOperation::Preparation{pool:actual,..}|atlas_domain::SpellOperation::AdditionalSlots{pool:actual,..} if actual==*pool)
            }
            _ => false,
        }
    }
}

impl super::sources::SourceRule {
    pub(super) fn benefit_dependencies(&self) -> Vec<SpellDependency> {
        let mut inputs = vec![];
        if self.kind == super::sources::Kind::Adaptation {
            inputs.push(self.adapted_from.clone().map_or(
                SpellDependency::OtherTradition,
                SpellDependency::SameAlternateTradition,
            ));
        }
        if self.effects.iter().any(|e| {
            matches!(
                e.operation,
                atlas_domain::SpellOperation::Repertoire {
                    limit: atlas_domain::RepertoireTerms::AncestryInnate,
                    ..
                }
            )
        }) {
            inputs.push(SpellDependency::AncestryInnate);
        }
        inputs
    }
}
impl super::SpellAdvancementPreparation {
    fn grants_fey_access(&self, key: &RecordKey) -> bool {
        self.source(key)
            .is_some_and(|s| s.kind == super::sources::Kind::Fey)
    }
    pub(super) fn dependencies(&self, row: &super::sources::SourceRule) -> Vec<SpellDependency> {
        let mut inputs = row.resolved.benefit_dependencies.clone();
        if row.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
            || row.path.as_ref().is_some_and(|p| p.uses_eidolon())
        {
            inputs.push(SpellDependency::Eidolon);
        }
        if let Some(choice) = row.path.as_ref().and_then(|p| p.preparation_source(self)) {
            inputs.push(choice);
        }
        if !row.branch_providers.is_empty()
            && let Some(flag) = &row.branch
        {
            inputs.push(SpellDependency::PriorSelection {
                flag: flag.clone(),
                members: row
                    .resolved
                    .spells
                    .iter()
                    .cloned()
                    .zip(row.branches.iter().cloned())
                    .collect(),
            });
        }
        if !row.resolved.innate_sources.is_empty() {
            inputs.push(SpellDependency::InnateTradition {
                sources: row.resolved.innate_sources.clone(),
                different_on_repeat: matches!(
                    row.innate,
                    Some(InnatePrior::DifferentTradition | InnatePrior::DifferentFrom(_))
                ),
                requires_base: row.innate_provider().is_some(),
            });
        }
        if let Some(Inherit::ExceptPrior(source)) = &row.inherit {
            inputs.push(SpellDependency::ExcludeEarlier {
                source: source.clone(),
                spells: row.resolved.spells.clone(),
            });
        }
        if let Some(Inherit::SchoolList { schools, .. }) = &row.inherit {
            inputs.push(SpellDependency::ChosenSchool {
                schools: schools.clone(),
                inherited: row.resolved.indirect.clone(),
            });
        }
        inputs.extend(self.class_dependency(row));
        inputs
    }
    fn class_dependency(&self, row: &super::sources::SourceRule) -> Option<SpellDependency> {
        use super::sources::Kind;
        match row.kind {
            Kind::TraditionChoice => Some(SpellDependency::TraditionChoice(
                row.tradition_options.clone(),
            )),
            Kind::Domain => {
                let rows = &self.evidence.domains;
                let eligible = || {
                    rows.iter()
                        .filter(|d| row.domains.is_empty() || row.domains.contains(&d.slug))
                        .cloned()
                        .collect()
                };
                if row.mystery_domains {
                    return Some(SpellDependency::MysteryDomain {
                        domains: self
                            .evidence
                            .rows
                            .iter()
                            .filter(|(_, r)| r.kind == Kind::Mystery)
                            .map(|(k, r)| (k.clone(), r.domains.clone()))
                            .collect(),
                        rows: eligible(),
                        advanced: row.domain_limit == Some(FocusSpell::AdvancedDomain),
                    });
                }
                match row.domain_limit {
                    Some(FocusSpell::DomainSpell) if row.requirement.is_some() => None,
                    Some(limit @ (FocusSpell::DomainSpell | FocusSpell::AlternateDomain)) => {
                        Some(SpellDependency::InitialDomain {
                            rows: rows.clone(),
                            alternate: limit == FocusSpell::AlternateDomain,
                        })
                    }
                    Some(FocusSpell::AdvancedDomain) => {
                        Some(SpellDependency::AdvancedDomain(eligible()))
                    }
                    _ => None,
                }
            }
            Kind::Attunement => Some(SpellDependency::Attunement {
                stages: self.attunements(),
                primary_limits: self.primary_limits(),
            }),
            Kind::Apparition => Some(SpellDependency::Apparition {
                vessel: row.resolved.spells.last()?.clone(),
            }),
            _ => None,
        }
    }
}

/// Prepared selectors travel with the same admitted owner as other build
/// choices. They contain no candidate expansion for spell traditions.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct SpellSelector {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<SpellDependency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning: Option<SpellLearning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benefit: Option<atlas_domain::SpellChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub literal: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub casting: Option<atlas_domain::ClassTraditionSource>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fey: bool,
}

impl super::SpellAdvancementPreparation {
    pub fn selector(
        &self,
        key: &RecordKey,
        named: &[crate::progression::awards::Award],
    ) -> Option<SpellSelector> {
        let row = self.source(key)?;
        // The checked receipts already contain the consequence. In particular,
        // a substitution can have the same target as an ordinary casting grant.
        let first = named.first().and_then(|award| award.receipt.spell.as_ref());
        // Suppress a duplicate literal picker only for the complete checked
        // roster, before a prior answer narrows a visit.
        let literal = first.and_then(|benefit| {
            let candidates = crate::progression::decisions::literal_candidates(key)?;
            let terms = benefit.choice_terms()?;
            let atlas_domain::SpellAmount::Choose { maximum, .. } = terms.2 else {
                return None;
            };
            (row.kind == super::sources::Kind::Benefit
                && named.len() == candidates.len()
                && named.iter().all(|award| {
                    candidates.contains_key(&award.receipt.target)
                        && award.receipt.spell.as_ref().and_then(|b| b.choice_terms())
                            == Some(terms)
                }))
            .then_some(maximum)
        });
        let benefit = first.map(|b| b.change()).filter(|change| {
            row.kind == super::sources::Kind::Benefit
                && named.iter().all(|award| {
                    award
                        .receipt
                        .spell
                        .as_ref()
                        .is_some_and(|b| b.change() == *change)
                })
        });
        let terms = SpellSelector {
            dependencies: self.dependencies(row),
            learning: self.learning(key),
            class: self.selection_class(key),
            class_name: self.spell_class(key).map(str::to_owned),
            benefit,
            literal,
            casting: (row.kind == super::sources::Kind::Casting)
                .then_some(row.selector)
                .flatten(),
            fey: self.grants_fey_access(key),
        };
        (terms != SpellSelector::default()).then_some(terms)
    }
}

impl SpellSelector {
    /// Bind the list addition to its own class schedule. Printed rank and
    /// the deity's listed rank are independent source facts.
    pub fn list_selection<'a>(
        &self,
        provider: &RecordKey,
        stage: &atlas_domain::SpellAdvancement,
        schedule: Option<&crate::progression::class_sources::ClassSchedule>,
        (mystery, earlier): (&RecordKey, impl Iterator<Item = &'a atlas_domain::Receipt>),
        receipt: &atlas_domain::Receipt,
        printed: Option<u8>,
    ) -> Option<atlas_domain::SpellSelection> {
        use crate::progression::class_sources::ClassCastingEvidence;
        use atlas_domain::{SpellAdmission, SpellAdvancementEffect, SpellBenefit};
        let SpellAdvancementEffect::Contribution { rule } = stage.effect else {
            return None;
        };
        let atlas_domain::SpellOperation::List {
            limit: atlas_domain::ListTerms::DivineAccess,
            pool,
            listed_rank,
            ..
        } = rule.operation
        else {
            return None;
        };
        let Some(SpellBenefit::ClericList { rank }) = receipt.spell else {
            return None;
        };
        let class = self.class.as_ref()?;
        let first_level = || {
            let schedule = schedule?;
            let ClassCastingEvidence::Table(table) = &schedule.casting else {
                return None;
            };
            let mut entries = schedule
                .features
                .value
                .as_ref()?
                .iter()
                .filter(|row| row.target.as_ref() == Some(provider));
            let entry = entries.next()?.level.value.as_ref()?.as_u64()?;
            if entries.next().is_some() || printed != Some(rank) {
                return None;
            }
            let column = usize::from(rank.checked_sub(1)?);
            table
                .levels
                .iter()
                .find(|row| {
                    u64::from(row.level) >= entry
                        && row.slots.get(column).is_some_and(|s| s.count > 0)
                })
                .map(|row| row.level)
        };
        let mut earlier = earlier;
        let duplicate = earlier.any(|gift| {
            gift.target == receipt.target
                && matches!(
                    gift.spell,
                    Some(SpellBenefit::RepertoireEntry {
                        grant: atlas_domain::RepertoireGrant::MysteryGift,
                        ..
                    })
                )
        });
        let admission = if duplicate {
            SpellAdmission::AlreadyGranted {
                provider: mystery.clone(),
            }
        } else if let Some(level) = first_level() {
            SpellAdmission::Repertoire {
                class: class.clone(),
                level,
            }
        } else {
            SpellAdmission::Unresolved
        };
        Some(atlas_domain::SpellSelection {
            occurrences: vec![],
            suppliers: vec![],
            extension: None,
            domain: None,
            admission: Some(admission),
            owner: provider.clone(),
            field: stage.field.clone(),
            pool,
            rank: listed_rank,
        })
    }
}
