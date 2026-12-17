//! Only admitted linked records may supply evidence for a claim.
//! Publication, deep validation and page replay use the same interpreter.
use super::*;
use atlas_domain::RecordKey;
use reviewed::{CATALOG, evidence::Rule, sentence};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::LazyLock};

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
            Self::OpenLore => proficiency_evidence(record)
                .grants
                .iter()
                .flat_map(|g| &g.effects)
                .any(|b| {
                    let r = &b.effect;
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
                let evidence = proficiency_evidence(record);
                SourceNodeView::from(record.source())
                    .name()
                    .value()
                    .is_some_and(|n| n == *expected)
                    && evidence.grants.iter().any(|grant| {
                        let [branch] = grant.effects.as_slice() else {
                            return false;
                        };
                        grant.picks == 1
                            && branch.effect.subject == selected_skill()
                            && branch.effect.rank == ProficiencyRank::Trained
                            && members().all(|m| branch.members.contains(&m))
                            && matches!(
                                branch.effect.lifetime,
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
    verified: BTreeMap<(&'static RecordKey, &'static RecordKey), Option<u8>>,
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
            .is_some_and(|key| self.verified.contains_key(&(key, key)))
    }
    pub fn observe(&mut self, record: &SourceBackedRecord) {
        if let Some((key, witnesses)) = LINKS.targets.get_key_value(record.key()) {
            for (owner, witness) in witnesses {
                if witness.verified(record) {
                    self.verified.insert(
                        (owner, key),
                        crate::progression::timing::provider_level(record),
                    );
                } else {
                    self.verified.remove(&(owner, key));
                }
            }
        }
    }
    /// A scheduled selection is an opportunity, never proof of the selection.
    /// Only checked gates from scheduled_skill carry a selector.
    pub fn timing(
        &self,
        record: &SourceBackedRecord,
        effect: &ProficiencyOutcome,
    ) -> atlas_domain::OutcomeTiming {
        use crate::progression::timing;
        let provider = timing::provider_level(record);
        let Some(selector) = effect
            .stage
            .as_ref()
            .and_then(|stage| stage.selector.as_deref())
        else {
            return timing::proficiency(provider, effect);
        };
        let mut time = timing::proficiency(provider, effect);
        let Some((owner, review)) = CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get_key_value(record.key()))
        else {
            return time;
        };
        let Rule::DailyPicks { gates, .. } = &review.rule else {
            return time;
        };
        let mut bound = provider.max(effect.level);
        for gate in gates {
            let Some(Some(level)) = self.verified.get(&(owner, &gate.selector.record)) else {
                return time;
            };
            bound = bound.max(Some(*level));
            if gate.selector.record.to_string() == selector {
                time.earliest_level = bound;
                break;
            }
        }
        time
    }

    pub fn interpret(&self, record: &SourceBackedRecord) -> ProficiencyEvidence {
        super::interpret(record, self)
    }
    pub(super) fn reconcile(&self, context: &Context<'_>, evidence: &mut SourceDecisions) {
        use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger};
        let lookup = CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get_key_value(context.record.key()));
        let review = lookup.map(|(_, review)| review);
        let supported = |target: &'static RecordKey| {
            lookup.is_some_and(|(owner, _)| self.verified.contains_key(&(owner, target)))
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
        for row in &mut evidence.effects {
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
                evidence.effects.retain_mut(|row| {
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
                // The first prompt is independently usable if the dependent
                // selector is malformed. Never imply a second supported pick.
                if !evidence
                    .effects
                    .iter()
                    .any(|p| p.stage.is_some() && p.pick() == Some(2))
                {
                    for p in evidence
                        .effects
                        .iter_mut()
                        .filter(|p| p.stage.is_some() && p.pick() == Some(1))
                    {
                        p.decision = None;
                    }
                }
                // Later gates depend on all earlier gates as well.
                let Some(gate) = gates
                    .iter()
                    .find(|g| !supported(&g.feature.record) || !supported(&g.selector.record))
                else {
                    return;
                };
                evidence.effects.retain(|row| {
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
