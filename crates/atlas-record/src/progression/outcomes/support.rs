//! Only admitted linked records may supply evidence for a claim.
//! Publication, deep validation and page replay use the same interpreter.
use super::*;
use atlas_domain::RecordKey;
use reviewed::{CATALOG, evidence::Rule, sentence};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(super) fn description(record: &SourceBackedRecord) -> Option<&str> {
    record
        .authored_content_at(&crate::source_content::SourceContentLocator {
            record: record.key().clone(),
            owners: vec![],
            field: "/system/description/value".into(),
        })
        .value()
}

/// Check the actual granted subject. Ordinary Lore can have the same kind
/// of proficiency definition without prohibiting standard increases.
pub fn restricts_increases(record: &SourceBackedRecord, name: &str) -> bool {
    description(record).is_some_and(|text| {
        ["rank in", "in"].iter().any(|prefix| {
            text.contains(&format!(
                "you can't increase your proficiency {prefix} {name} by any other means."
            ))
        })
    })
}

enum Witness<'a> {
    Daily(&'a str),
    OpenLore,
    Digest(&'a str),
    Clause(&'a str),
}

impl Witness<'_> {
    fn verified(&self, record: &SourceBackedRecord) -> bool {
        match self {
            Self::OpenLore => proficiency_outcomes(record).iter().any(|r| {
                r.rank == ProficiencyRank::Trained
                    && r.level.is_none()
                    && r.selection == OutcomeSelection::Open
                    && matches!(
                        r.subject,
                        ProficiencySubject::SkillGroup {
                            group: atlas_domain::SkillGroup::AnyLore
                        }
                    )
                    && r.lifetime.supports_permanent_training()
            }),
            Self::Daily(expected) => {
                let rows = proficiency_outcomes(record);
                SourceNodeView::from(record.source())
                    .name()
                    .value()
                    .is_some_and(|n| n == *expected)
                    && rows.len() == STANDARD_SKILLS.len()
                    && rows.iter().all(|r| {
                        r.rank == ProficiencyRank::Trained
                            && matches!(
                                r.lifetime,
                                atlas_domain::GrantLifetime::Temporary {
                                    trigger: atlas_domain::OutcomeTrigger::DailyPreparations,
                                    expires: atlas_domain::Expiration::NextDailyPreparations,
                                    ..
                                }
                            )
                    })
            }
            Self::Digest(expected) => description(record)
                .is_some_and(|text| format!("{:x}", Sha256::digest(text.as_bytes())) == *expected),
            Self::Clause(clause) => description(record)
                .and_then(|s| sentence(s, clause))
                .is_some(),
        }
    }
}

#[derive(Default)]
struct Links {
    targets: BTreeMap<&'static RecordKey, Vec<(&'static RecordKey, Witness<'static>)>>,
    dependencies: BTreeMap<&'static RecordKey, Vec<&'static RecordKey>>,
    grants: BTreeMap<String, &'static RecordKey>,
}

static LINKS: LazyLock<Links> = LazyLock::new(|| {
    let mut links = Links::default();
    for (owner, review) in CATALOG.iter().flatten() {
        let mut link = |target: &'static RecordKey, witness: Witness<'static>| {
            links
                .targets
                .entry(target)
                .or_default()
                .push((owner, witness));
            links.dependencies.entry(owner).or_default().push(target);
        };
        match &review.rule {
            Rule::LoreIncreases { title, .. } => {
                let reference = format!("Compendium.pf2e.{}.Item.{title}", owner.pack().as_str());
                links.grants.insert(reference, owner);
                links
                    .targets
                    .entry(owner)
                    .or_default()
                    .push((owner, Witness::OpenLore));
            }
            Rule::DailyParent { parent, name } => link(parent, Witness::Daily(name)),
            Rule::ActionSkills { action, digest, .. } => link(action, Witness::Digest(digest)),
            Rule::DailyPicks { gates, .. } => {
                for gate in gates {
                    for w in [&gate.feature, &gate.selector] {
                        link(&w.record, Witness::Clause(&w.clause));
                    }
                }
            }
            _ => {}
        }
    }
    links
});

#[derive(Default)]
pub struct ProficiencySupport {
    verified: BTreeSet<(&'static RecordKey, &'static RecordKey)>,
}

impl ProficiencySupport {
    pub fn dependencies(record: &SourceBackedRecord) -> Vec<&'static RecordKey> {
        let mut deps = LINKS
            .dependencies
            .get(record.key())
            .cloned()
            .unwrap_or_default();
        if let Some(reference) = lore::linked_grant(record)
            && let Some(target) = LINKS.grants.get(reference)
        {
            deps.push(*target);
        }
        deps
    }

    pub(super) fn verifies_grant(&self, reference: &str) -> bool {
        LINKS
            .grants
            .get(reference)
            .is_some_and(|key| self.verified.contains(&(key, key)))
    }
    pub fn observe(&mut self, record: &SourceBackedRecord) {
        if let Some((key, witnesses)) = LINKS.targets.get_key_value(record.key()) {
            for (owner, witness) in witnesses {
                if witness.verified(record) {
                    self.verified.insert((owner, key));
                } else {
                    self.verified.remove(&(owner, key));
                }
            }
        }
    }
    pub fn interpret(&self, record: &SourceBackedRecord) -> ProficiencyEvidence {
        super::interpret(record, self)
    }
    pub(super) fn reconcile(&self, context: &Context<'_>, evidence: &mut ProficiencyEvidence) {
        use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger};
        let lookup = CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get_key_value(context.record.key()));
        let review = lookup.map(|(_, review)| review);
        let supported = |target: &'static RecordKey| {
            lookup.is_some_and(|(owner, _)| self.verified.contains(&(owner, target)))
        };
        let written = |clause: &str| {
            context
                .description()
                .and_then(|s| sentence(s, clause))
                .is_some()
        };
        let mut diagnostic = |field: &str, reason| {
            if !evidence.diagnostics.iter().any(|d| d.field == field) {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: field.into(),
                    reason,
                });
            }
        };

        // A reference to another benefit can establish expiry without proving
        // the parent's selection time. This also applies to unreviewed links.
        for row in &mut evidence.outcomes {
            let GrantLifetime::Temporary {
                trigger,
                expires: Expiration::WithSource { source },
                ..
            } = &mut row.lifetime
            else {
                continue;
            };
            let valid = review.is_some_and(|r| {
                matches!(&r.rule, Rule::DailyParent { parent, name }
                    if source == name && written(&r.clause) && supported(parent))
            });
            if !valid {
                *trigger = OutcomeTrigger::Unknown;
                diagnostic(&row.field, ProficiencyIssue::MissingWitness);
            }
        }

        let Some(review) = review else { return };
        match &review.rule {
            Rule::ActionSkills {
                effect,
                action,
                group,
                lore,
                ..
            } => {
                let field = format!("/system/rules/{effect}");
                let subject = ProficiencySubject::Lore { name: lore.clone() };
                let valid = written(&review.clause) && supported(action);
                evidence.outcomes.retain_mut(|row| {
                    if row.subject != subject || row.field != field {
                        return true;
                    }
                    diagnostic(&row.field, ProficiencyIssue::Conflict);
                    if row.rank != ProficiencyRank::Expert {
                        return true;
                    }
                    if !valid {
                        return false;
                    }
                    row.activation = Some(OutcomeCondition::PriorRank {
                        subject: ProficiencySubject::SkillGroup { group: *group },
                        comparison: GrantComparison::AtLeast,
                        rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
                    });
                    row.written = Some(review.clause.clone());
                    true
                });
            }
            Rule::DailyPicks { gates, .. } => {
                // Later gates depend on all earlier gates as well.
                let Some(gate) = gates
                    .iter()
                    .find(|g| !supported(&g.feature.record) || !supported(&g.selector.record))
                else {
                    return;
                };
                evidence.outcomes.retain(|row| {
                    if row.stage.is_none() || row.rank < gate.rank {
                        return true;
                    }
                    diagnostic(&row.field, ProficiencyIssue::MissingWitness);
                    false
                });
            }
            _ => {}
        }
    }
}
