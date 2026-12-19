//! Bind a feat substitution and its simultaneous training as a single award.
//! Independent bonus feats are never inferred from nearby references.
use super::{ProficiencySupport, reviewed};
use crate::source_content::{
    ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
};
use crate::source_record::{
    SourceContentOutcome, SourceContentStatus, SourceRelationshipKind, SourceRelationshipOccurrence,
};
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

/// A reviewed source claim survives a changed or unresolved destination.
#[derive(Clone, Copy)]
pub struct SubstitutionClaim {
    pub owner: &'static RecordKey,
    pub original_uuid: &'static str,
    pub pair: &'static FeatSubstitution,
}

pub fn feat_substitutions() -> impl Iterator<Item = SubstitutionClaim> {
    static CLAIMS: LazyLock<Vec<SubstitutionClaim>> = LazyLock::new(|| {
        reviewed::CATALOG
            .iter()
            .flatten()
            .filter_map(|(owner, entry)| {
                let award = entry
                    .training
                    .as_ref()?
                    .award
                    .iter()
                    .find(|a| a.with_replacement.is_some())?;
                Some(SubstitutionClaim {
                    owner,
                    original_uuid: award.original_uuid.as_deref()?,
                    pair: award.with_replacement.as_ref()?,
                })
            })
            .collect()
    });
    CLAIMS.iter().copied()
}

pub(super) fn claimed_rule(rule: &super::RuleSource, uuid: &str) -> bool {
    matches!(rule,super::RuleSource::GrantItem(g) if g.uuid.as_value().is_some_and(|u|u==uuid)
        && crate::source_record::class_choices::unconditional(&g.ignored,&g.predicate,&g.requires_equipped,&g.requires_investment))
}

/// Only root GrantItem fields and written UUIDs from the description participate.
pub struct SubstitutionLink {
    pub field: String,
    pub occurrence: Option<String>,
    pub authored: String,
    pub target: Option<RecordKey>,
}

impl SubstitutionLink {
    pub fn prepared(
        content: &[SourceContentOutcome],
        relationships: &[SourceRelationshipOccurrence],
    ) -> Vec<Self> {
        let target = |resolution: &ContentReferenceResolution| match resolution {
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) => {
                Some(key.clone())
            }
            _ => None,
        };
        let mut links = Vec::new();
        for edge in relationships {
            if edge.kind == SourceRelationshipKind::DeclaredGrant
                && edge.locator.owners.is_empty()
                && let Some(authored) = &edge.authored_target
            {
                links.push(Self {
                    field: edge.locator.field.clone(),
                    occurrence: None,
                    authored: authored.clone(),
                    target: target(&edge.resolution),
                });
            }
        }
        for outcome in content {
            if let SourceContentStatus::Prepared(body) = &outcome.status
                && body.locator.owners.is_empty()
                && body.locator.field == crate::progression::access::description()
            {
                for link in &body.references {
                    if link.kind == ContentReferenceKind::Uuid {
                        links.push(Self {
                            field: body.locator.field.clone(),
                            occurrence: Some(link.path.clone()),
                            authored: link.authored_target.clone(),
                            target: target(&link.resolution),
                        });
                    }
                }
            }
        }
        links
    }
}

/// Positions address the supplied links, never persistent row IDs.
#[derive(Default)]
pub struct SubstitutionDecision {
    pub reserved: Vec<usize>,
    pub admitted: Option<(usize, usize, CheckedSubstitution)>,
}

impl ProficiencySupport {
    pub fn interpret_with_links(
        &self,
        source: &SourceBackedRecord,
        links: &[SubstitutionLink],
    ) -> (super::ProficiencyEvidence, SubstitutionDecision) {
        let mut evidence = super::interpret(source, self);
        let mut decision = SubstitutionDecision::default();
        let Some(claim) = feat_substitutions().find(|c| c.owner == source.key()) else {
            return (evidence, decision);
        };
        let pair = claim.pair;
        let fields = claim.fields(source);
        for (i, link) in links.iter().enumerate() {
            if link.occurrence.is_none()
                && claim.reserved(&fields, &link.field, link.target.as_ref())
            {
                decision.reserved.push(i);
            }
        }
        let grant = evidence.grants.iter().position(|g| {
            g.alternatives
                .iter()
                .flat_map(|a| &a.effects)
                .any(|b| b.effect.with_replacement.as_deref() == Some(pair))
        });
        let written = |target: &RecordKey| {
            let mut hits = links.iter().enumerate().filter(|(_, link)| {
                link.occurrence.is_some()
                    && link.field == crate::progression::access::description()
                    && link.target.as_ref() == Some(target)
            });
            let hit = hits.next()?;
            hits.next().is_none().then_some(hit)
        };
        if let ([rule], [_], Some((_, original)), Some((replacement, _)), Some(index)) = (
            decision.reserved.as_slice(),
            fields.as_slice(),
            written(&pair.original),
            written(&pair.replacement),
            grant,
        ) && links[*rule].authored == claim.original_uuid
            && original.authored == claim.original_uuid
            && links[*rule].target.as_ref() == Some(&pair.original)
            && self.verified.contains_key(&(claim.owner, &pair.original))
            && self
                .verified
                .contains_key(&(claim.owner, &pair.replacement))
        {
            decision.admitted = Some((
                *rule,
                replacement,
                CheckedSubstitution {
                    pair,
                    training: guaranteed_training(&evidence.grants[index]),
                },
            ));
        } else if let Some(index) = grant {
            evidence.grants.remove(index);
            evidence.diagnostics.push(super::ProficiencyDiagnostic {
                field: crate::progression::access::description().into(),
                reason: super::ProficiencyIssue::MissingWitness,
            });
        }
        (evidence, decision)
    }
}

impl SubstitutionClaim {
    pub fn reserves_rule(
        &self,
        source: &SourceBackedRecord,
        field: &str,
        target: &RecordKey,
    ) -> bool {
        self.owner == source.key() && self.reserved(&self.fields(source), field, Some(target))
    }

    // A changed guard or a rewrite to a direct ID cannot free the original
    // automation. Prefer the exact claim so independent grants can coexist.
    fn reserved(&self, fields: &[String], field: &str, target: Option<&RecordKey>) -> bool {
        fields.iter().any(|f| f == field)
            || (fields.is_empty()
                && field.starts_with("/system/rules/")
                && target == Some(&self.pair.original))
    }

    fn fields(&self, source: &SourceBackedRecord) -> Vec<String> {
        let super::SourceNodeView::Item(item) = super::SourceNodeView::from(source.source()) else {
            return vec![];
        };
        let mut exact = vec![];
        let mut guarded = vec![];
        for (i, rule) in super::evidence_rules(source, item).iter().enumerate() {
            if let Some(rule @ super::RuleSource::GrantItem(grant)) = rule
                && grant
                    .uuid
                    .as_value()
                    .is_some_and(|uuid| uuid == self.original_uuid)
            {
                let fields = if claimed_rule(rule, self.original_uuid) {
                    &mut exact
                } else {
                    &mut guarded
                };
                fields.push(format!("/system/rules/{i}/uuid"));
            }
        }
        if exact.is_empty() { guarded } else { exact }
    }
}

#[cfg(test)]
pub(super) fn resolve(
    support: &ProficiencySupport,
    source: &SourceBackedRecord,
    index: &crate::source_record::SourceReferenceIndex,
) -> (super::ProficiencyEvidence, SubstitutionDecision) {
    use crate::source_content::{ContentAudience, ContentVisibilityRule};
    let content = crate::source_record::prepare_record_content(
        source,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        None,
        Some(index),
    );
    let relationships = crate::source_record::resolve_source_relationships(source, Some(index));
    support.interpret_with_links(
        source,
        &SubstitutionLink::prepared(&content, &relationships),
    )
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
        let mut support = ProficiencySupport::default();
        let get = |path: &str| -> serde_json::Value {
            let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
            serde_json::from_slice(
                &std::fs::read(root.join(format!("packs/pf2e/feats/{path}.json"))).unwrap(),
            )
            .unwrap()
        };
        let original = record("feats-srd", get("general/level-1/armor-proficiency"));
        support.observe(&original);
        let resolver = |other: &SourceBackedRecord| {
            let mut index = crate::source_record::SourceReferenceIndex::default();
            for target in [&original, other] {
                index.insert_source(target.key(), target.source());
            }
            index
        };
        let mut alternate = get("skill/level-1/armor-assist");
        let other = record("feats-srd", alternate.clone());
        let index = resolver(&other);
        assert!(resolve(&support, &source, &index).0.grants.is_empty());
        support.observe(&other);
        assert!(support.interpret(&source).grants.is_empty());
        let (mut evidence, decision) = resolve(&support, &source, &index);
        assert_eq!(evidence.bindings().len(), 16);
        let checked = decision.admitted.unwrap().2;
        assert!(
            matches!(checked.training.unwrap().subject,atlas_domain::ProficiencySubject::Skill{name} if name=="Athletics")
        );
        let grant = &mut evidence.grants[0];
        grant.alternatives[1].effects[0].effect.availability = None;
        assert!(guaranteed_training(grant).is_none());
        let decide =
            |raw: serde_json::Value| resolve(&support, &record("heritages", raw), &index).1;
        let rule = raw["system"]["rules"][0].clone();
        raw["system"]["rules"][0]["uuid"] = serde_json::json!("different");
        assert!(decide(raw.clone()).admitted.is_none());
        raw["system"]["rules"] = serde_json::json!([rule, rule]);
        let ambiguous = decide(raw.clone());
        assert_eq!(ambiguous.reserved.len(), 2);
        assert!(ambiguous.admitted.is_none());
        raw["system"]["rules"][1]["uuid"] =
            serde_json::json!("Compendium.pf2e.feats-srd.Item.BStw1cANwx5baL6d");
        let independent = decide(raw.clone());
        assert_eq!(independent.reserved.len(), 1);
        assert!(independent.admitted.is_some());
        let text = raw["system"]["description"]["value"]
            .as_str()
            .unwrap()
            .to_owned();
        raw["system"]["description"]["value"] = format!("{text} {text}").into();
        assert!(decide(raw).admitted.is_none());
        alternate["name"] = serde_json::json!("Renamed");
        let renamed = record("feats-srd", alternate);
        assert!(
            resolve(&support, &source, &resolver(&renamed))
                .1
                .admitted
                .is_none()
        );
    }
}
