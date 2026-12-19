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
    Armor(&'a str),
    Feat,
    Digest(&'a str),
    Clause(&'a str),
}

impl Witness<'_> {
    fn verified(&self, record: &SourceBackedRecord) -> bool {
        match self {
            Self::Daily(expected) => {
                let evidence = proficiency_evidence(record);
                SourceNodeView::from(record.source())
                    .name()
                    .value()
                    .is_some_and(|n| n == *expected)
                    && evidence.grants.iter().any(|grant| {
                        let [alt] = grant.alternatives.as_slice() else {
                            return false;
                        };
                        let [branch] = alt.effects.as_slice() else {
                            return false;
                        };
                        alt.picks == 1
                            && branch.effect.subject == selected_skill()
                            && branch.effect.rank == ProficiencyRank::Trained
                            && members().all(|m| branch.effect.members.contains(&m))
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
            Self::Feat => matches!(
                SourceNodeView::from(record.source()),
                SourceNodeView::Item(ItemSourceView::FeatSource(_))
            ),
            Self::Armor(name) => {
                let source = SourceNodeView::from(record.source());
                matches!(source, SourceNodeView::Item(ItemSourceView::ArmorSource(_)))
                    && source.name().value().is_some_and(|n| n == *name)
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
    for (owner, entry) in CATALOG.iter().flatten() {
        let mut link = |target: &'static RecordKey, witness: Witness<'static>| {
            links
                .targets
                .entry(target)
                .or_default()
                .push((owner, witness));
            links.dependencies.entry(owner).or_default().push(target);
        };
        for pair in entry
            .training
            .iter()
            .flat_map(|t| &t.award)
            .filter_map(|a| a.with_replacement.as_ref())
        {
            link(&pair.original, Witness::Feat);
            link(&pair.replacement, Witness::Feat);
        }
        let Some(review) = entry.review.as_ref() else {
            continue;
        };
        match &review.rule {
            Rule::ArmorTraining {
                base, additional, ..
            } => {
                for target in base.iter().chain(additional) {
                    if let reviewed::evidence::Armor::Piece { record, name } = target {
                        link(record, Witness::Armor(name));
                    }
                }
            }
            Rule::LoreIncreases { title, .. } => {
                let reference = format!("Compendium.pf2e.{}.Item.{title}", owner.pack().as_str());
                links.grants.insert(reference, owner);
            }
            Rule::DailyChoice {
                parent: Some(parent),
                name: Some(name),
                ..
            } => link(parent, Witness::Daily(name)),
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
    feat_links: BTreeMap<&'static RecordKey, String>,
    schedules: BTreeMap<&'static RecordKey, lore::Schedule>,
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

    pub(super) fn schedule(&self, reference: &str) -> Option<(&RecordKey, &lore::Schedule)> {
        let key = *LINKS.grants.get(reference)?;
        Some((key, self.schedules.get(key)?))
    }
    pub fn observe(&mut self, record: &SourceBackedRecord) {
        if let Some(&key) = LINKS.grants.values().find(|k| **k == record.key()) {
            self.schedules.remove(key);
            if let Some(schedule) = lore::verified_schedule(record) {
                self.schedules.insert(key, schedule);
            }
        }
        if let Some((key, witnesses)) = LINKS.targets.get_key_value(record.key()) {
            for (owner, witness) in witnesses {
                if matches!(witness, Witness::Feat) {
                    self.feat_links.remove(key);
                    let node = SourceNodeView::from(record.source());
                    if witness.verified(record)
                        && let Some(name) = node.name().value()
                    {
                        self.feat_links.insert(
                            key,
                            format!("Compendium.pf2e.{}.Item.{name}", key.pack().as_str()),
                        );
                    }
                    continue;
                }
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
    pub fn interpret(&self, record: &SourceBackedRecord) -> ProficiencyEvidence {
        super::interpret(record, self)
    }
    pub(super) fn reconcile(&self, context: &Context<'_>, evidence: &mut SourceDecisions) {
        use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger};
        let lookup = CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get_key_value(context.record.key()));
        let review = lookup.and_then(|(_, entry)| entry.review.as_ref());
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

        // Both named links and the original automation must still identify
        // the reviewed feats before training can enter any discovery index.
        if let Some(pair) = lookup
            .and_then(|(_, entry)| entry.training.as_ref())
            .and_then(|t| t.award.iter().find_map(|a| a.with_replacement.as_ref()))
        {
            let linked = |key: &RecordKey| {
                self.feat_links.get(key).filter(|uuid| {
                    context
                        .description()
                        .is_some_and(|text| text.matches(&format!("@UUID[{uuid}]")).count() == 1)
                })
            };
            let valid = linked(&pair.replacement).is_some()
                && linked(&pair.original).is_some_and(|uuid| {
                    context.rules.iter().flatten().filter(|rule| {
                        matches!(rule, RuleSource::GrantItem(grant) if grant.uuid.as_value() == Some(uuid))
                    }).count() == 1
                });
            if !valid {
                evidence.grants.retain(|e| e.with_replacement.is_none());
                diagnostic(
                    super::super::access::description(),
                    ProficiencyIssue::MissingWitness,
                );
            }
        }

        // A reference to another benefit can establish expiry without proving
        // the parent's selection time. This also applies to unreviewed links.
        for row in evidence.grants.iter_mut() {
            let GrantLifetime::Temporary {
                trigger,
                expires: Expiration::WithSource { source },
                ..
            } = &mut row.lifetime
            else {
                continue;
            };
            let valid = review.is_some_and(|r| {
                matches!(&r.rule, Rule::DailyChoice { parent: Some(parent), name: Some(name), .. }
                    if source == name && written(&r.clause) && supported(parent))
            });
            if !valid {
                *trigger = OutcomeTrigger::Unknown;
                diagnostic(&row.field, ProficiencyIssue::MissingWitness);
            }
        }

        let Some(review) = review else { return };
        match &review.rule {
            Rule::ArmorTraining { .. } => {
                if !written(&review.clause)
                    || !defense::training(review, &mut evidence.grants, supported)
                {
                    diagnostic(
                        super::super::access::description(),
                        ProficiencyIssue::MissingWitness,
                    );
                }
            }
            Rule::ActionSkills {
                action,
                group,
                lore,
                ..
            } => {
                let subject = ProficiencySubject::Lore { name: lore.clone() };
                // Only a single matching, verified formula can witness this correction.
                let affected = |row: &ProficiencyOutcome| {
                    row.subject == subject
                        && row.producer.is_none()
                        && row.rank == ProficiencyRank::Expert
                        && matches!(row.activation, Some(OutcomeCondition::Any(_)))
                };
                let valid = written(&review.clause)
                    && supported(action)
                    && evidence.grants.iter().filter(|r| affected(r)).count() == 1;
                evidence.grants.retain_mut(|row| {
                    if !affected(row) {
                        return true;
                    }
                    diagnostic(&row.field, ProficiencyIssue::Conflict);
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
                for row in evidence.grants.iter_mut() {
                    let Some(stage) = &mut row.stage else {
                        continue;
                    };
                    let Some(selector) = stage.selector.as_deref() else {
                        continue;
                    };
                    for gate in gates {
                        let level = lookup
                            .and_then(|(owner, _)| {
                                self.verified.get(&(owner, &gate.selector.record))
                            })
                            .copied()
                            .flatten();
                        if gate.selector.record.to_string() == selector {
                            stage.selector_level = level;
                            break;
                        }
                        stage.requires.push(atlas_domain::ProficiencyGate {
                            label: gate.benefit.clone(),
                            feature: gate.feature.record.to_string(),
                            selector: gate.selector.record.to_string(),
                            level,
                        });
                    }
                }
                let Some(gate) = gates
                    .iter()
                    .find(|g| !supported(&g.feature.record) || !supported(&g.selector.record))
                else {
                    return;
                };
                evidence.grants.retain(|row| {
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
