//! Only admitted linked records may supply evidence for a claim.
//! Publication, deep validation and page replay use the same interpreter.
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::RecordKey;
use reviewed::{CATALOG, evidence::Rule, sentence};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::LazyLock};

pub(super) use crate::progression::access::description_text as description;

/// Wording drift is a declaration audit finding. The restriction survives it
/// only for the original owner and its actual, accepted Trained witness.
pub fn restricted_lore(record: &SourceBackedRecord, evidence: &ProficiencyEvidence) -> Vec<String> {
    let Some(review) = CATALOG
        .as_ref()
        .ok()
        .and_then(|c| c.get(record.key()))
        .and_then(|e| e.lore.as_ref())
        .and_then(|b| b.restricted.as_ref())
    else {
        return Vec::new();
    };
    let present = evidence.grants.iter().any(|g| {
        g.inherited_from.is_none()
            && g.ranks().any(|(_, _, row)| {
                row.rank == ProficiencyRank::Trained
                    && row.selection == OutcomeSelection::Fixed
                    && row.lifetime.supports_permanent_training()
                    && matches!(&row.subject,ProficiencySubject::Lore{name} if name==&review.name)
            })
    });
    present.then(|| review.name.clone()).into_iter().collect()
}

enum Witness<'a> {
    Daily(&'a str),
    Armor(&'a str),
    Feat,
    Digest(&'a str),
    Clause(&'a str),
}

impl Witness<'_> {
    fn verified(&self, rules: &RuleInputs<'_>) -> bool {
        let record = rules.record;
        match self {
            Self::Daily(expected) => {
                let evidence = ProficiencySupport::default()
                    .interpret_with_links(rules, &[], &CreationInput::read(record))
                    .0;
                SourceNodeView::from(record.source())
                    .name()
                    .value()
                    .is_some_and(|n| n == *expected)
                    && evidence.grants.iter().any(|grant| {
                        let mut options = grant.rank_options();
                        let (Some(alt), None) = (options.next(), options.next()) else {
                            return false;
                        };
                        let [branch] = alt.effects.as_slice() else {
                            return false;
                        };
                        alt.picks == 1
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
    linked_owners: std::collections::BTreeSet<&'static RecordKey>,
    dependencies: BTreeMap<&'static RecordKey, Vec<&'static RecordKey>>,
    additional_lore: Option<&'static RecordKey>,
}

static LINKS: LazyLock<Links> = LazyLock::new(|| {
    let mut links = Links::default();
    for (owner, entry) in CATALOG.iter().flatten() {
        let mut link = |target: &'static RecordKey, witness: Witness<'static>| {
            if !matches!(witness, Witness::Clause(_)) {
                links.linked_owners.insert(owner);
            }
            links
                .targets
                .entry(target)
                .or_default()
                .push((owner, witness));
            links.dependencies.entry(owner).or_default().push(target);
        };
        for paired in entry.paired.iter().flat_map(|p| &p.options) {
            link(&paired.target, Witness::Feat);
        }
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
            Rule::LoreIncreases { .. } => links.additional_lore = Some(owner),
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
    pub(super) additional_lore: Option<&'static RecordKey>,
    pub(super) verified: BTreeMap<(&'static RecordKey, &'static RecordKey), Option<u8>>,
}

impl ProficiencySupport {
    pub fn needs_links(record: &SourceBackedRecord) -> bool {
        LINKS.linked_owners.contains(record.key()) || lore::inheritance(record).is_some()
    }

    pub fn dependencies(record: &SourceBackedRecord) -> Vec<&'static RecordKey> {
        let mut deps = LINKS
            .dependencies
            .get(record.key())
            .cloned()
            .unwrap_or_default();
        if lore::inheritance(record).is_some()
            && let Some(target) = LINKS.additional_lore
        {
            deps.push(target);
        }
        deps
    }

    pub fn observe(&mut self, rules: &RuleInputs<'_>) {
        let record = rules.record;
        if let Some(key) = LINKS.additional_lore
            && key == record.key()
        {
            self.additional_lore = lore::schedule_base(record).map(|_| key);
        }
        if let Some((key, witnesses)) = LINKS.targets.get_key_value(record.key()) {
            for (owner, witness) in witnesses {
                if witness.verified(rules) {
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
    pub(super) fn reconcile(
        &self,
        context: &Context<'_>,
        links: &[ProficiencyLink],
        evidence: &mut SourceDecisions,
    ) {
        use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger};
        let lookup = CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.get_key_value(context.record.key()));
        let review = lookup.and_then(|(_, entry)| entry.review.as_ref());
        let supported = |target: &'static RecordKey| {
            lookup.is_some_and(|(owner, _)| self.verified.contains_key(&(owner, target)))
        };
        // Use the authored address in the checked passage. A rule can
        // mention several pieces of equipment, each with its own witness.
        let linked = |target: &'static RecordKey, name: Option<&str>| {
            supported(target)
                && review.is_some_and(|r| {
                    links.iter().any(|link| {
                        link.target.as_ref() == Some(target)
                            && name.is_none_or(|n| {
                                link.authored
                                    .rsplit_once(".Item.")
                                    .is_some_and(|(_, id)| id == n || id == target.id().as_str())
                            })
                            && r.clause.contains(&format!("@UUID[{}]", link.authored))
                            && ProficiencyLink::confirms(
                                links,
                                super::super::access::description(),
                                &link.authored,
                                target,
                            )
                    })
                })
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
        for row in evidence.grants.iter_mut() {
            let GrantLifetime::Temporary {
                trigger,
                expires: Expiration::WithSource { source },
                ..
            } = &mut row.effect.lifetime
            else {
                continue;
            };
            let valid = review.is_some_and(|r| {
                matches!(&r.rule, Rule::DailyChoice { parent: Some(parent), name: Some(name), .. }
                    if source == name && written(&r.clause) && linked(parent,Some(name)))
            });
            if !valid {
                *trigger = OutcomeTrigger::Unknown;
                diagnostic(&row.effect.field, ProficiencyIssue::MissingWitness);
            }
        }

        let Some(review) = review else { return };
        match &review.rule {
            Rule::ArmorTraining { .. } => {
                if !written(&review.clause)
                    || !defense::training(review, &mut evidence.grants, |key, name| {
                        linked(key, Some(name))
                    })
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
                let affected = |row: &PendingRank| {
                    row.effect.subject == subject
                        && row.effect.producer.is_none()
                        && row.effect.rank == ProficiencyRank::Expert
                        && matches!(row.activation, Some(ActivationCondition::Any(_)))
                };
                let valid = written(&review.clause)
                    && linked(action, None)
                    && evidence.grants.iter().filter(|r| affected(r)).count() == 1;
                evidence.grants.retain_mut(|row| {
                    if !affected(row) {
                        return true;
                    }
                    diagnostic(&row.effect.field, ProficiencyIssue::Conflict);
                    if !valid {
                        return false;
                    }
                    row.activation = Some(ActivationCondition::Test(GuardTest::PriorRank {
                        subject: ProficiencySubject::SkillGroup { group: *group },
                        comparison: GrantComparison::AtLeast,
                        rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
                    }));
                    row.effect.written = Some(review.clause.clone());
                    true
                });
            }
            Rule::DailyPicks { gates, .. } => {
                // Later gates depend on all earlier gates as well.
                for row in evidence.grants.iter_mut() {
                    let Some(stage) = &mut row.effect.stage else {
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
                    if row.effect.stage.is_none() || row.effect.rank < gate.rank {
                        return true;
                    }
                    diagnostic(&row.effect.field, ProficiencyIssue::MissingWitness);
                    false
                });
            }
            _ => {}
        }
    }
}
