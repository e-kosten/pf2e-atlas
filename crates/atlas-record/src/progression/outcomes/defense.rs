//! A higher defense rank can follow a class feature or a pre-existing rank.
//! The source rule identifies the affected armor. Its text supplies the
//! breadth of the trigger, which is sometimes only partially automated.
use super::*;
use ActivationCondition as Condition;
use ProficiencyRank::*;
use atlas_domain::GuardTest;
use atlas_domain::{
    ClassProficiency::{self, *},
    ProficiencyState,
};
use reviewed::evidence::{Armor, ArmorTrainingSource, ArmorTrigger, Review, Rule};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

fn class_rank(category: ClassProficiency, rank: ProficiencyRank, class: Option<&str>) -> Condition {
    Condition::Test(GuardTest::ClassFeatureRank {
        class: class.map(str::to_owned),
        subject: subject(category),
        rank,
    })
}

fn subject(category: ClassProficiency) -> ProficiencySubject {
    ProficiencySubject::ClassCategory { category }
}

struct Schedule<'a> {
    from: &'a [ClassProficiency],
    trigger: &'a ArmorTrigger,
    through: ProficiencyRank,
    unarmored_expert_level: Option<u8>,
}

impl Schedule<'_> {
    fn activation(&self, target: ClassProficiency, rank: ProficiencyRank) -> Condition {
        // A target's new rank cannot justify itself.
        let mut triggers = self
            .from
            .iter()
            .copied()
            .filter(|&base| base != target)
            .map(|base| match self.trigger {
                ArmorTrigger::ClassFeature { class } => class_rank(base, rank, class.as_deref()),
                ArmorTrigger::PriorRank => Condition::Test(GuardTest::PriorRank {
                    subject: subject(base),
                    rank: ProficiencyState::Ranked(rank),
                    comparison: GrantComparison::AtLeast,
                }),
            })
            .collect::<Vec<_>>();
        if rank == Expert
            && let Some(level) = self.unarmored_expert_level
        {
            triggers.push(Condition::All(vec![
                class_rank(Unarmored, Expert, None),
                ActivationCondition::Test(GuardTest::Level {
                    comparison: GrantComparison::AtLeast,
                    level,
                }),
            ]));
        }
        if triggers.len() == 1 {
            triggers.remove(0)
        } else {
            Condition::Any(triggers)
        }
    }

    fn expand(
        &self,
        field: &str,
        clause: &str,
        target: ClassProficiency,
        training: Option<&str>,
        eligibility: Option<&Condition>,
    ) -> Vec<PendingRank> {
        [Trained, Expert, Master, Legendary]
            .into_iter()
            .filter(|&rank| rank <= self.through)
            .filter_map(|rank| {
                let written = if rank == Trained { training? } else { clause };
                let mut row = PendingRank::fixed(field.into(), subject(target), rank);
                row.effect.written = Some(written.to_owned());
                row.effect.eligibility = eligibility.cloned();
                if rank != Trained || eligibility.is_some() {
                    row.effect.selection = OutcomeSelection::Automatic;
                }
                if rank != Trained {
                    row.activation = Some(self.activation(target, rank));
                }
                Some(row)
            })
            .collect()
    }
}

fn category(path: &str) -> Option<ClassProficiency> {
    match path {
        "system.proficiencies.defenses.light.rank" => Some(Light),
        "system.proficiencies.defenses.medium.rank" => Some(Medium),
        "system.proficiencies.defenses.heavy.rank" => Some(Heavy),
        _ => None,
    }
}

/// Even stale reviewed paths must not fall through to an unconditional rank.
pub(super) fn reserved(context: &Context<'_>, path: &str) -> bool {
    let Some(category) = category(path) else {
        return false;
    };
    match context.review().map(|r| &r.rule) {
        Some(Rule::ArmorTraining {
            base, additional, ..
        }) => base
            .iter()
            .chain(additional)
            .any(|target| matches!(target, Armor::Category(c) if *c == category)),
        Some(Rule::ArmorRanks { targets, .. }) => targets.iter().any(|t| t.category == category),
        _ => false,
    }
}

fn trained_by_subfeature(context: &Context<'_>, target: ClassProficiency) -> Option<bool> {
    let ItemSourceView::FeatSource(f) = context.item else {
        return None;
    };
    let p = f
        .system
        .as_value()?
        .subfeatures
        .as_value()?
        .proficiencies
        .as_value()?;
    let entry = match target {
        Light => &p.light,
        Medium => &p.medium,
        Heavy => &p.heavy,
        _ => return None,
    };
    Some(entry.as_value()?.rank.as_value()?.as_u64()? == 1)
}

/// Verify each complete automation input independently of its ordinal.
/// The declaration supplies the written trigger and ceiling, never the formula.
pub(super) fn reviewed_ranks(
    context: &Context<'_>,
    evidence: &mut SourceDecisions,
) -> std::collections::BTreeMap<usize, Vec<PendingRank>> {
    let mut rows = std::collections::BTreeMap::new();
    let Some(Review {
        clause,
        rule:
            Rule::ArmorRanks {
                targets,
                from,
                through,
                trigger,
                training,
            },
        ..
    }) = context.review()
    else {
        return rows;
    };
    let schedule = Schedule {
        from,
        trigger,
        through: *through,
        unarmored_expert_level: None,
    };
    let written = |s: &str| {
        context
            .description()
            .and_then(|text| reviewed::sentence(text, s))
            .is_some()
    };
    let initial = match training {
        ArmorTrainingSource::Shared => Some(clause.as_str()),
        ArmorTrainingSource::Separate { clause } => Some(clause.as_str()),
        ArmorTrainingSource::Subfeature | ArmorTrainingSource::None => None,
    };
    let verified = written(clause) && initial.is_none_or(written);
    for target in targets {
        let candidate = context.rules.indexed().find_map(|(i, rule)| {
            let RuleSource::ActiveEffectLike(effect) = rule else {
                return None;
            };
            let path = effect.path.as_value()?;
            (category(path) == Some(target.category)).then_some((i, path))
        });
        let checked = candidate.filter(|&(i, path)| {
            verified
                && !context.rules.conflicting_write(i, path)
                && (!matches!(training, ArmorTrainingSource::Subfeature)
                    || trained_by_subfeature(context, target.category) == Some(true))
                && context
                    .item
                    .rules()
                    .value()
                    .and_then(|rules| rules.get(i))
                    .and_then(|r| serde_json::to_vec(r).ok())
                    .is_some_and(|b| format!("{:x}", Sha256::digest(b)) == target.digest)
        });
        let field = candidate.map_or_else(
            || super::super::access::description().into(),
            |(i, _)| format!("/system/rules/{i}"),
        );
        if let Some((i, _)) = checked {
            rows.insert(
                i,
                schedule.expand(&field, clause, target.category, initial, None),
            );
        } else {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field,
                reason: ProficiencyIssue::MissingWitness,
            });
        }
    }
    rows
}

/// Keep the qualifying armor at acquisition separate from later class features.
/// Specific suits are linked details of this award, never category-wide ranks.
pub(super) fn training(
    review: &'static Review,
    grants: &mut Decisions,
    supported: impl Fn(&'static atlas_domain::RecordKey, &str) -> bool,
) -> bool {
    let Rule::ArmorTraining {
        base,
        additional,
        requires,
        unarmored_expert_level,
    } = &review.rule
    else {
        return false;
    };
    let schedule = Schedule {
        from: &[Light, Medium, Heavy],
        trigger: &ArmorTrigger::ClassFeature { class: None },
        through: Legendary,
        unarmored_expert_level: Some(*unarmored_expert_level),
    };
    let prior = Condition::All(
        requires
            .iter()
            .map(|&category| {
                Condition::Test(GuardTest::PriorRank {
                    subject: subject(category),
                    rank: ProficiencyState::Ranked(Trained),
                    comparison: GrantComparison::AtLeast,
                })
            })
            .collect(),
    );
    let mut rows = Vec::new();
    let mut equipment = Vec::new();
    let mut verified = true;
    let field = super::super::access::description();
    for (targets, eligibility) in [(base, None), (additional, Some(prior))] {
        for armor in targets {
            match armor {
                Armor::Piece { record, name } => {
                    if supported(record, name) {
                        equipment.push(atlas_domain::ProficiencyEquipment {
                            record: record.clone(),
                            eligibility: eligibility.clone(),
                        });
                    } else {
                        verified = false;
                    }
                }
                Armor::Category(category) => {
                    rows.extend(schedule.expand(
                        field,
                        &review.clause,
                        *category,
                        Some(&review.clause),
                        eligibility.as_ref(),
                    ));
                }
            }
        }
    }
    grants.with_equipment(format!("{field}:armor"), Picks::Fixed, rows, equipment);
    verified
}
