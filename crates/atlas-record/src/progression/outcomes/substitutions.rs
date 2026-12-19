//! Bind a feat substitution and its simultaneous training as a single award.
//! Independent bonus feats are never inferred from nearby references.
use super::{ProficiencySupport, reviewed};
use crate::{progression::FixedSkillGrant, source_record::SourceBackedRecord};
use atlas_domain::{
    FeatSubstitution, GrantComparison, GrantLifetime, OutcomeCondition, OutcomeSelection,
    ProficiencyChange, ProficiencyGrant, ProficiencyState, RecordKey,
};
use std::sync::LazyLock;

#[derive(Clone)]
pub struct CheckedSubstitution {
    pub pair: &'static FeatSubstitution,
    pub training: Option<FixedSkillGrant>,
}

pub fn feat_substitutions() -> impl Iterator<Item = (&'static RecordKey, &'static FeatSubstitution)>
{
    static PAIRS: LazyLock<Vec<(&RecordKey, &FeatSubstitution)>> = LazyLock::new(|| {
        reviewed::CATALOG
            .as_ref()
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|(key, entry)| {
                Some((
                    key,
                    entry
                        .training
                        .as_ref()?
                        .award
                        .iter()
                        .find_map(|award| award.with_replacement.as_ref())?,
                ))
            })
            .collect()
    });
    PAIRS.iter().copied()
}

pub fn checked_substitution(
    support: &ProficiencySupport,
    source: &SourceBackedRecord,
    pair: &'static FeatSubstitution,
) -> Option<CheckedSubstitution> {
    let evidence = support.interpret(source);
    let grant = evidence.grants.iter().find(|grant| {
        grant
            .alternatives
            .first()
            .and_then(|a| a.effects.first())
            .and_then(|b| b.effect.with_replacement.as_deref())
            == Some(pair)
    })?;
    Some(CheckedSubstitution {
        pair,
        training: guaranteed_training(grant),
    })
}

// A replacement for duplicate training preserves the floor only when
// taking it already requires the same rank in the very same skill.
fn guaranteed_training(grant: &ProficiencyGrant) -> Option<FixedSkillGrant> {
    let (base, others) = grant.alternatives.split_first()?;
    let [branch] = base.effects.as_slice() else {
        return None;
    };
    let e = &branch.effect;
    if base.picks != 0
        || e.selection != OutcomeSelection::Fixed
        || e.change != ProficiencyChange::GrantMinimum
        || e.lifetime != GrantLifetime::Permanent
        || e.level.is_some()
        || e.eligibility.is_some()
        || e.availability.is_some()
        || e.activation.is_some()
        || e.stage.is_some()
        || !e.restrictions.is_empty()
    {
        return None;
    }
    for alternative in others {
        if alternative.effects.is_empty() {
            return None;
        }
        for branch in &alternative.effects {
            let Some(OutcomeCondition::PriorRank {
                subject,
                comparison: GrantComparison::AtLeast,
                rank: ProficiencyState::Ranked(rank),
            }) = &branch.effect.availability
            else {
                return None;
            };
            if subject != &e.subject || *rank < e.rank {
                return None;
            }
        }
    }
    Some(FixedSkillGrant {
        field: e.field.clone(),
        subject: e.subject.clone(),
        rank: e.rank,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::tests::record;
    #[test]
    #[ignore = "requires ATLAS_PF2E_SOURCE"]
    fn replacement_binds_both_awards_and_checks_the_prior_floor() {
        let file = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/heritages/fleshwarp/cataphract-fleshwarp.json");
        let mut raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let source = record("heritages", raw.clone());
        let pair = feat_substitutions()
            .find(|(key, _)| *key == source.key())
            .unwrap()
            .1;
        let mut support = ProficiencySupport::default();
        let get = |path: &str| -> serde_json::Value {
            let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
            serde_json::from_slice(
                &std::fs::read(root.join(format!("packs/pf2e/feats/{path}.json"))).unwrap(),
            )
            .unwrap()
        };
        support.observe(&record(
            "feats-srd",
            get("general/level-1/armor-proficiency"),
        ));
        assert!(support.interpret(&source).grants.is_empty());
        let mut alternate = get("skill/level-1/armor-assist");
        support.observe(&record("feats-srd", alternate.clone()));
        let mut evidence = support.interpret(&source);
        assert_eq!(evidence.bindings().len(), 16);
        let checked = checked_substitution(&support, &source, pair).unwrap();
        assert!(
            matches!(checked.training.unwrap().subject,atlas_domain::ProficiencySubject::Skill{name} if name=="Athletics")
        );
        let grant = &mut evidence.grants[0];
        grant.alternatives[1].effects[0].effect.availability = None;
        assert!(guaranteed_training(grant).is_none());
        raw["system"]["rules"][0]["uuid"] = serde_json::json!("different");
        assert!(checked_substitution(&support, &record("heritages", raw), pair).is_none());
        alternate["name"] = serde_json::json!("Renamed");
        support.observe(&record("feats-srd", alternate));
        assert!(checked_substitution(&support, &source, pair).is_none());
    }
}
