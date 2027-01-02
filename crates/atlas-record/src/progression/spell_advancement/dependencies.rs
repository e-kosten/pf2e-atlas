use super::{RecordKey, SpellLearning};
use atlas_domain::{SpellDomain, SpellLimit};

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
impl super::sources::SourceRule {
    pub(super) fn benefit_dependency(&self) -> Result<Option<SpellDependency>, String> {
        let mut dependency = None;
        for effect in &self.effects {
            let next = match effect.limit {
                Some(SpellLimit::AncestryInnate) => SpellDependency::AncestryInnate,
                Some(SpellLimit::OtherTradition) => SpellDependency::OtherTradition,
                Some(SpellLimit::SameAlternateTradition) => {
                    SpellDependency::SameAlternateTradition(
                        self.adapted_from
                            .clone()
                            .ok_or("Missing prior tradition provider")?,
                    )
                }
                _ => continue,
            };
            if dependency
                .replace(next.clone())
                .is_some_and(|prev| prev != next)
            {
                return Err(format!(
                    "Independent spell inputs cannot share a selection on {}",
                    self.name
                ));
            }
        }
        Ok(dependency)
    }
}
impl super::SpellAdvancementPreparation {
    fn grants_fey_access(&self, key: &RecordKey) -> bool {
        self.source(key)
            .is_some_and(|s| s.kind == super::sources::Kind::Fey)
    }
    pub(super) fn dependency(&self, key: &RecordKey) -> Option<SpellDependency> {
        use super::sources::Kind;
        let row = self.source(key)?;
        if row.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
            || row.path.as_ref().is_some_and(|p| p.uses_eidolon())
        {
            return Some(SpellDependency::Eidolon);
        }
        if let Some(choice) = row.path.as_ref().and_then(|p| p.preparation_source(self)) {
            return Some(choice);
        }
        if !row.branch_providers.is_empty() {
            return Some(SpellDependency::PriorSelection {
                flag: row.branch.clone()?,
                members: row
                    .spells
                    .iter()
                    .cloned()
                    .zip(row.branches.iter().cloned())
                    .collect(),
            });
        }
        if !row.innate_sources.is_empty() {
            return Some(SpellDependency::InnateTradition {
                sources: row.innate_sources.clone(),
                different_on_repeat: row.different_tradition_on_repeat,
                requires_base: row.innate_from.is_some(),
            });
        }
        if let Some(source) = &row.exclude_from {
            return Some(SpellDependency::ExcludeEarlier {
                source: source.clone(),
                spells: row.spells.clone(),
            });
        }
        if row.roster_source.is_some() {
            return Some(SpellDependency::ChosenSchool {
                schools: row.allowed_schools.clone(),
                inherited: row.indirect.clone(),
            });
        }
        match row.kind {
            Kind::TraditionChoice => Some(SpellDependency::TraditionChoice(
                row.tradition_options.clone(),
            )),
            Kind::Benefit => row.benefit_dependency.clone(),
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
                        advanced: row.domain_limit == Some(SpellLimit::AdvancedDomain),
                    });
                }
                match row.domain_limit {
                    Some(SpellLimit::DomainSpell) if row.requirement.is_some() => None,
                    Some(limit @ (SpellLimit::DomainSpell | SpellLimit::AlternateDomain)) => {
                        Some(SpellDependency::InitialDomain {
                            rows: rows.clone(),
                            alternate: limit == SpellLimit::AlternateDomain,
                        })
                    }
                    Some(SpellLimit::AdvancedDomain) => {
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
                vessel: row.spells.last()?.clone(),
            }),
            _ => None,
        }
    }
}

/// Prepared selectors travel with the same admitted owner as other build
/// choices. They contain no candidate expansion for spell traditions.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct SpellSelector {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency: Option<SpellDependency>,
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
    pub fn selector(&self, key: &RecordKey) -> Option<SpellSelector> {
        let row = self.source(key)?;
        let literal = row
            .spells
            .first()
            .and_then(|t| row.member(t)?.0.picks())
            .filter(|&count| self.covers_literal(key, count));
        let terms = SpellSelector {
            dependency: self.dependency(key),
            learning: self.learning(key),
            class: self.selection_class(key),
            class_name: self.spell_class(key).map(str::to_owned),
            benefit: self.named_benefit(key),
            literal,
            casting: (row.kind == super::sources::Kind::Casting)
                .then_some(row.selector)
                .flatten(),
            fey: self.grants_fey_access(key),
        };
        (terms != SpellSelector::default()).then_some(terms)
    }
}
