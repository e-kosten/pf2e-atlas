use super::{RecordKey, domains};
use atlas_domain::{SpellDomain, SpellLimit};

/// Dependencies for a hypothetical exploration. The picked answers and
/// their lifetime stay with the caller.
pub enum SpellDependency {
    ChosenSchool {
        schools: &'static [RecordKey],
        inherited: &'static std::collections::BTreeMap<RecordKey, Vec<RecordKey>>,
    },
    TraditionChoice(&'static [atlas_domain::SpellTradition]),
    Eidolon,
    OtherTradition,
    AncestryInnate,
    Preparation {
        pool: atlas_domain::SpellPool,
        candidates: &'static RecordKey,
    },
    InitialDomain {
        rows: &'static [SpellDomain],
        alternate: bool,
    },
    AdvancedDomain(Vec<&'static SpellDomain>),
    MysteryDomain {
        domains: std::collections::BTreeMap<RecordKey, Vec<String>>,
        rows: Vec<&'static SpellDomain>,
        advanced: bool,
    },
    Attunement {
        primary_limits: Vec<(&'static RecordKey, u8, u8)>,
        stages: Vec<(&'static RecordKey, u8, u8)>,
    },
    Apparition {
        vessel: &'static RecordKey,
    },
}
impl super::SpellAdvancementPreparation {
    pub fn grants_fey_access(key: &RecordKey) -> bool {
        super::sources::source(key).is_some_and(|s| s.kind == super::sources::Kind::Fey)
    }
    pub fn dependency(key: &RecordKey) -> Option<SpellDependency> {
        use super::sources::{self, Kind};
        let row = sources::source(key)?;
        if row.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
            || row.path.as_ref().is_some_and(|p| p.uses_eidolon())
        {
            return Some(SpellDependency::Eidolon);
        }
        if let Some(choice) = row.path.as_ref().and_then(|p| p.preparation_source()) {
            return Some(choice);
        }
        if row.roster_source.is_some() {
            return Some(SpellDependency::ChosenSchool {
                schools: &row.allowed_schools,
                inherited: &row.indirect,
            });
        }
        match row.kind {
            Kind::TraditionChoice => Some(SpellDependency::TraditionChoice(&row.tradition_options)),
            Kind::Benefit => row.effects.iter().find_map(|event| match event.limit {
                Some(SpellLimit::AncestryInnate) => Some(SpellDependency::AncestryInnate),
                Some(SpellLimit::OtherTradition) => Some(SpellDependency::OtherTradition),
                _ => None,
            }),
            Kind::Domain => {
                let rows = domains::catalog().ok()?.domains.as_slice();
                let eligible = || {
                    rows.iter()
                        .filter(|d| row.domains.is_empty() || row.domains.contains(&d.slug))
                        .collect()
                };
                if row.mystery_domains {
                    return Some(SpellDependency::MysteryDomain {
                        domains: sources::mysteries()?,
                        rows: eligible(),
                        advanced: row.domain_limit == Some(SpellLimit::AdvancedDomain),
                    });
                }
                match row.domain_limit {
                    Some(SpellLimit::DomainSpell) if row.requirement.is_some() => None,
                    Some(limit @ (SpellLimit::DomainSpell | SpellLimit::AlternateDomain)) => {
                        Some(SpellDependency::InitialDomain {
                            rows,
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
                stages: sources::attunements(),
                primary_limits: sources::primary_limits(),
            }),
            Kind::Apparition => Some(SpellDependency::Apparition {
                vessel: row.spells.last()?,
            }),
            _ => None,
        }
    }
}
