//! Only admitted linked records may supply evidence for a claim.
//! Publication, deep validation and page replay use the same interpreter.
use super::*;
use atlas_domain::{RecordKey, SkillGroup};
use sha2::{Digest, Sha256};
// The source links use display names. Resolve those links only against
// these admitted, independently checked parent records.
const DAILY_PARENTS: [(&str, &str, &str); 2] = [
    (
        "feats-srd:vfuHVSuExvtyajkW",
        "feats-srd:WoLh16gyDp8y9WOZ",
        "Ancestral Longevity",
    ),
    (
        "feats-srd:aSgLhr8mM53DWbFc",
        "feats-srd:ptEOt3lqjxUnAW62",
        "Ancient Memories",
    ),
];

const DECIPHER: &str = "actionspf2e:d9gbpiQjChYDYA2L";
const LOREMASTER: &str = "feats-srd:lyD6eXl4wc7Pq61q";
const REQUIREMENT: &str = "If you have legendary proficiency in a skill used to @UUID[Compendium.pf2e.actionspf2e.Item.Decipher Writing], you gain expert proficiency in Loremaster Lore";
const TOME: &str = "classfeatures:oADE2kM43wpF7MT5";
const ADEPT: &str = "classfeatures:gR8ODlO6au0laXo4";
const PARAGON: &str = "classfeatures:IGv5wS17AAi0U87W";
const CHOOSE_ADEPT: &str = "classfeatures:Obm4ItMIIr0whYeO";
const CHOOSE_PARAGON: &str = "classfeatures:QEtgbY8N2V4wTbsI";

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

#[derive(Default)]
pub struct ProficiencySupport {
    daily_parents: [bool; DAILY_PARENTS.len()],
    decipher: bool,
    adept: bool,
    paragon: bool,
    choose_adept: bool,
    choose_paragon: bool,
}
impl ProficiencySupport {
    pub fn dependencies(owner: &RecordKey) -> &'static [&'static str] {
        for (child, parent, _) in &DAILY_PARENTS {
            if owner.to_string() == *child {
                return std::slice::from_ref(parent);
            }
        }
        match owner.to_string().as_str() {
            LOREMASTER => &[DECIPHER],
            TOME => &[ADEPT, PARAGON, CHOOSE_ADEPT, CHOOSE_PARAGON],
            _ => &[],
        }
    }
    pub fn observe(&mut self, record: &SourceBackedRecord) {
        for (index, (_, parent, expected_name)) in DAILY_PARENTS.iter().enumerate() {
            if record.key().to_string() == *parent {
                let rows = proficiency_outcomes(record);
                self.daily_parents[index] = SourceNodeView::from(record.source())
                    .name()
                    .value()
                    .is_some_and(|n| n == expected_name)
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
                    });
                return;
            }
        }
        let (slot, clause) = match record.key().to_string().as_str() {
            DECIPHER => {
                // The reviewed action lists Society. The feat formula substitutes Nature.
                self.decipher = description(record).is_some_and(|text| {
                    let hash = format!("{:x}", Sha256::digest(text.as_bytes()));
                    hash == "43a18f7f39c4202635b1206b5b7c2315383e81fdb4980974c44a32741daa1957"
                });
                return;
            }
            ADEPT => (
                &mut self.adept,
                "one is at expert proficiency and the other at master proficiency. At 9th level, you have master proficiency in both.",
            ),
            PARAGON => (
                &mut self.paragon,
                "when you gain temporary skill proficiencies, both are legendary.",
            ),
            CHOOSE_ADEPT => (
                &mut self.choose_adept,
                "Choose one of your implements and gain the adept benefit for that implement.",
            ),
            CHOOSE_PARAGON => (
                &mut self.choose_paragon,
                "Choose one of your implements that already gained the adept benefit",
            ),
            _ => return,
        };
        *slot = description(record).is_some_and(|s| s.contains(clause));
    }
    pub fn interpret(&self, record: &SourceBackedRecord) -> ProficiencyEvidence {
        super::interpret(record, self)
    }
    pub(super) fn reconcile(&self, context: &Context<'_>, evidence: &mut ProficiencyEvidence) {
        let owner = context.record.key().to_string();
        for row in &mut evidence.outcomes {
            if let atlas_domain::GrantLifetime::Temporary {
                trigger,
                expires: atlas_domain::Expiration::WithSource { source },
                ..
            } = &mut row.lifetime
                && !DAILY_PARENTS
                    .iter()
                    .enumerate()
                    .any(|(i, (child, _, name))| {
                        *child == owner && *name == source && self.daily_parents[i]
                    })
            {
                *trigger = atlas_domain::OutcomeTrigger::Unknown;
                if !evidence.diagnostics.iter().any(|d| d.field == row.field) {
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field: row.field.clone(),
                        reason: ProficiencyIssue::MissingWitness,
                    });
                }
            }
        }
        if owner == LOREMASTER {
            let supported = self.decipher
                && context
                    .description()
                    .is_some_and(|text| text.contains(REQUIREMENT));
            evidence.outcomes.retain_mut(|row| {
                if row.rank != ProficiencyRank::Expert
                    || !matches!(&row.subject, ProficiencySubject::Lore { name } if name == "Loremaster Lore")
                {
                    return true;
                }
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: row.field.clone(),
                    reason: ProficiencyIssue::Conflict,
                });
                if !supported {
                    return false;
                }
                row.activation = Some(OutcomeCondition::PriorRank {
                    subject: ProficiencySubject::SkillGroup { group: SkillGroup::DecipherWriting },
                    comparison: GrantComparison::AtLeast,
                    rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
                });
                row.written = Some(REQUIREMENT.into());
                true
            });
        } else if owner == TOME {
            evidence.outcomes.retain(|row| {
                if row.requires_carried.as_deref() != Some("tome") {
                    return true;
                }
                let adept = self.adept && self.choose_adept;
                let valid = match row.rank {
                    ProficiencyRank::Master => adept,
                    ProficiencyRank::Legendary => adept && self.paragon && self.choose_paragon,
                    _ => true,
                };
                if !valid && !evidence.diagnostics.iter().any(|d| d.field == row.field) {
                    evidence.diagnostics.push(ProficiencyDiagnostic {
                        field: row.field.clone(),
                        reason: ProficiencyIssue::MissingWitness,
                    });
                }
                valid
            });
        }
    }
}
