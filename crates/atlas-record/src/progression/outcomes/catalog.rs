//! Scoped source facts that cannot be recovered from recurring declarations.
//! Catalog membership alone never proves a grant.
use super::*;
#[cfg(test)]
use crate::progression::skills::is_named_lore;
use atlas_domain::{
    GrantLifetime, ProficiencyChange, ProficiencyState, ScopedPermission, SelectionPool, SkillGroup,
};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

#[cfg(test)]
mod tests;
mod types;
#[cfg(test)]
mod validation;
use types::*;

pub(super) static GRANTS: LazyLock<serde_json::Result<Catalog>> =
    LazyLock::new(|| serde_json::from_str(crate::progression::GRANT_REVIEWS));

/// Potential providers with no navigable target. Callers must verify the
/// source before including them in progression availability.
pub fn symbolic_providers() -> impl Iterator<Item = &'static atlas_domain::RecordKey> {
    GRANTS.iter().flatten().filter_map(|(key, r)| {
        matches!(
            &r.effect,
            Effect::Temporary {
                target: Target::LoreGroup { .. } | Target::RestrictedLore { .. },
                ..
            }
        )
        .then_some(key)
    })
}

// Hash the admitted evidence as a unit. In particular, an unchanged sentence
// with a changed predicate, rank rule, action, level or trailing exception is
// not the grant that was reviewed. No dependency on a title or source path.
fn witness(item: ItemSourceView<'_>) -> Option<String> {
    let bytes = match item {
        ItemSourceView::FeatSource(feat) => {
            let s = feat.system.as_value()?;
            serde_json::to_vec(&(
                &s.description,
                &s.rules,
                &s.subfeatures,
                &s.action_type,
                &s.actions,
                &s.frequency,
                &s.level,
            ))
        }
        ItemSourceView::BackgroundSource(background) => {
            let s = background.system.as_value()?;
            serde_json::to_vec(&(&s.description, &s.rules, &s.trained_skills))
        }
        _ => return None,
    }
    .ok()?;
    Some(format!("{:x}", Sha256::digest(bytes)))
}

fn matches_options(prompt: &ChoiceSetRule, eligible: Option<&[String]>) -> bool {
    match (prompt.choices.as_value(), eligible) {
        (Some(Choices::ChoiceSetConfig(config)), None) => {
            config.config.as_value().is_some_and(|c| c == "skills")
        }
        (Some(Choices::Array(entries)), Some(names)) => {
            entries.len() == names.len()
                && names.iter().all(|name| {
                    entries.iter().any(|e|
            matches!(e.value.as_value(),Some(Value::String(s)) if s.eq_ignore_ascii_case(name)))
                })
        }
        _ => false,
    }
}

impl Context<'_> {
    pub(super) fn reviewed_domain(
        &self,
        field: &str,
        producer: usize,
        prompt: &ChoiceSetRule,
    ) -> bool {
        let Some(review) = GRANTS.as_ref().ok().and_then(|c| c.get(self.record.key())) else {
            return false;
        };
        matches!(&review.effect, Effect::QualifyChoice { flag, producer: index, eligible: Some(names), open: true, .. }
            if field == review.field && producer == *index && prompt.flag.as_value() == Some(flag)
            && matches_options(prompt, Some(names)))
    }

    pub(super) fn reviewed_grants(&self, evidence: &mut SourceDecisions) {
        let Some(review) = GRANTS.as_ref().ok().and_then(|c| c.get(self.record.key())) else {
            return;
        };
        let matches = self
            .description()
            .is_some_and(|text| text.matches(&review.clause).count() == 1)
            && witness(self.item).as_ref() == Some(&review.digest);
        // A stale ordinal can now identify a different award. Locate the
        // qualified prompt by its binding before touching any rows.
        if let Effect::QualifyChoice { flag, eligible, .. } = &review.effect {
            // Prefer the actual binding on drift. An equivalent list may be
            // attached to a separate award under a different flag.
            let has_binding = self.rules.iter().flatten().any(|rule|
                matches!(rule, RuleSource::ChoiceSet(prompt) if prompt.flag.as_value() == Some(flag)));
            let belongs = |row: &ProficiencyOutcome| {
                let Some(RuleSource::ChoiceSet(prompt)) = row
                    .producer
                    .and_then(|i| self.rules.get(i))
                    .and_then(Option::as_ref)
                else {
                    return false;
                };
                let same_flag = prompt.flag.as_value() == Some(flag);
                let same_options = matches_options(prompt, eligible.as_deref());
                // A changed binding can identify the disputed choice for
                // withdrawal, but never for applying a reviewed restriction.
                if matches {
                    same_flag && same_options
                } else {
                    same_flag || (!has_binding && same_options)
                }
            };
            if matches
                && evidence
                    .grants
                    .iter()
                    .any(|r| r.field == review.field && belongs(r))
                && review.apply(&mut evidence.grants)
            {
                return;
            }
            evidence.grants.retain(|row| !belongs(row));
        } else if matches && review.apply(&mut evidence.grants) {
            return;
        }
        evidence.diagnostics.push(ProficiencyDiagnostic {
            field: review.field.clone(),
            reason: ProficiencyIssue::MissingWitness,
        });
    }
}

impl Review {
    fn apply(&self, rows: &mut Decisions) -> bool {
        match &self.effect {
            Effect::QualifyChoice {
                producer, gm, open, ..
            } => {
                let mut matched = false;
                for row in rows.iter_mut().filter(|row| row.field == self.field) {
                    if row.producer != Some(*producer)
                        || (*open && row.members.is_empty())
                        || (row.subject != selected_skill()
                            && (row.option.is_none()
                                || !matches!(row.subject, ProficiencySubject::Skill { .. })))
                        || row.decision.is_some()
                    {
                        return false;
                    }
                    row.written = Some(self.clause.clone());
                    row.restrictions.clone_from(&self.restrictions);
                    if *gm {
                        row.decision = Some(ProficiencyDecision::GameMaster);
                    }
                    matched = true;
                }
                matched
            }
            Effect::Temporary {
                key,
                target,
                trigger,
                expires,
                prohibited,
                paired_skill_feat_divisor,
                ranks,
            } => {
                let Some(branches) = ranks.outcomes(target, &self.field, key) else {
                    return false;
                };
                for (key, mut row) in branches {
                    row.written = Some(self.clause.clone());
                    row.restrictions
                        .splice(0..0, self.restrictions.iter().cloned());
                    row.lifetime = GrantLifetime::Temporary {
                        trigger: *trigger,
                        expires: expires.clone(),
                        prohibited: prohibited.clone(),
                        permission: paired_skill_feat_divisor.map(|level_divisor| {
                            ScopedPermission::DependentSelection {
                                pool: SelectionPool::SkillFeat,
                                minimum_rank: row.rank,
                                level_divisor,
                            }
                        }),
                    };
                    let picks = target.selection();
                    rows.contribute(key, picks, row);
                }
                true
            }
        }
    }
}

impl Ranks {
    fn outcomes(
        &self,
        target: &Target,
        field: &str,
        key: &str,
    ) -> Option<Vec<(String, ProficiencyOutcome)>> {
        let mut rows = vec![];
        match self {
            Ranks::Floors { branches } => {
                for branch in branches {
                    for (key, mut row) in target.outcomes(field, key, branch.rank) {
                        row.level = branch.level;
                        row.restrictions.extend(branch.restriction.iter().cloned());
                        if let Some(p) = &branch.prior {
                            row.eligibility = Some(OutcomeCondition::PriorRank {
                                subject: p.lore.as_ref().map_or_else(
                                    || row.subject.clone(),
                                    |name| ProficiencySubject::Lore { name: name.clone() },
                                ),
                                comparison: p.comparison,
                                rank: ProficiencyState::from_value(p.rank.into())?,
                            });
                        }
                        rows.push((key, row));
                    }
                }
            }
            Ranks::Increase { cap } => {
                use ProficiencyRank::*;
                for rank in [Trained, Expert, Master, Legendary] {
                    for (key, mut row) in target.outcomes(field, key, rank) {
                        row.change = ProficiencyChange::IncreaseOne;
                        row.eligibility = Some(OutcomeCondition::PriorRank {
                            subject: row.subject.clone(),
                            comparison: GrantComparison::Exact,
                            rank: rank.preceding(),
                        });
                        rows.push((key, row));
                    }
                    if rank == *cap {
                        break;
                    }
                }
            }
        }
        Some(rows)
    }
}

impl Target {
    fn selection(&self) -> Picks {
        match self {
            Self::AllNamedSkills { .. } | Self::LoreGroup { .. } => Picks::Fixed,
            Self::RestrictedLore { distinct: true, .. } => Picks::DistinctPair,
            _ => Picks::One,
        }
    }

    fn outcomes(
        &self,
        field: &str,
        key: &str,
        rank: ProficiencyRank,
    ) -> Vec<(String, ProficiencyOutcome)> {
        use OutcomeSelection::*;
        let mut rows = Vec::new();
        let mut add = |subject, selection, option, decision, key: &str| {
            let mut row = ProficiencyOutcome::fixed(field.to_owned(), subject, rank);
            let key = format!("{field}:{key}");
            row.selection = selection;
            row.option = option;
            row.decision = decision;
            rows.push((key, row));
        };
        match self {
            Self::OneSkill { eligible } => {
                add(selected_skill(), Open, None, None, key);
                rows[0].1.members = members()
                    .filter(|m| {
                        eligible
                            .as_ref()
                            .is_none_or(|skills| skills.contains(&m.name))
                    })
                    .collect();
            }
            Self::AllNamedSkills { grants } => {
                for (id, name) in grants {
                    add(
                        ProficiencySubject::Skill { name: name.clone() },
                        Automatic,
                        None,
                        None,
                        &format!("{key}-{id}"),
                    );
                }
            }
            Self::OneLore { gm } => {
                add(
                    ProficiencySubject::SkillGroup {
                        group: SkillGroup::AnyLore,
                    },
                    Open,
                    None,
                    gm.then_some(ProficiencyDecision::GameMaster),
                    key,
                );
            }
            Self::NamedLore { alternatives } => {
                for (i, name) in alternatives.iter().enumerate() {
                    add(
                        ProficiencySubject::Lore { name: name.clone() },
                        Named,
                        Some(i),
                        None,
                        key,
                    );
                }
            }
            Self::LoreGroup { restriction } => {
                add(
                    ProficiencySubject::RestrictedLore {
                        restriction: restriction.clone(),
                    },
                    Automatic,
                    None,
                    None,
                    key,
                );
            }
            Self::RestrictedLore { picks, .. } => {
                for (i, restriction) in picks.iter().enumerate() {
                    let pick = self.selection().locator(i as u8 + 1);
                    add(
                        ProficiencySubject::RestrictedLore {
                            restriction: restriction.clone(),
                        },
                        Open,
                        None,
                        pick,
                        key,
                    );
                }
            }
        }
        rows
    }
}
