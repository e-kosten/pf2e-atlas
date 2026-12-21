//! Scoped source facts that cannot be recovered from recurring declarations.
//! Catalog membership alone never proves a grant.
use super::*;
#[cfg(test)]
use crate::progression::skills::is_named_lore;
use atlas_domain::GuardTest;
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

#[cfg(test)]
pub(super) fn qualified_flag(key: &atlas_domain::RecordKey) -> Option<&'static str> {
    match &GRANTS.as_ref().unwrap().get(key)?.effect {
        Effect::QualifyChoice { flag, .. } => Some(flag),
        Effect::Temporary { .. } => None,
    }
}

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

/// Use the actual binding for ownership even when the surrounding evidence
/// drifts. A missing producer/consumer pair leaves other dynamic replacements
/// ambiguous. Fixed skills are independent.
pub(super) struct QualifiedChoice {
    review: &'static Review,
    bound: Option<(usize, usize)>,
    verified: bool,
}

impl Context<'_> {
    pub(super) fn qualified_choice(
        &self,
        evidence: &mut SourceDecisions,
    ) -> Option<QualifiedChoice> {
        let review = GRANTS.as_ref().ok()?.get(self.record.key())?;
        let Effect::QualifyChoice { flag, eligible, .. } = &review.effect else {
            return None;
        };
        let mut consumers = self.rules.indexed().filter_map(|(i, rule)| {
            let RuleSource::ActiveEffectLike(effect) = rule else {
                return None;
            };
            let reference = PromptRef::skill_path(effect.path.as_value()?)?;
            (reference.flag == flag && reference.member.is_none()).then_some(i)
        });
        let binding = match (consumers.next(), consumers.next()) {
            (Some(index), None) => self
                .prompt(index, flag)
                .map(|(producer, prompt)| (index, producer, prompt)),
            _ => None,
        };
        let verified = binding
            .is_some_and(|(_, _, prompt)| matches_options(prompt, eligible.as_deref()))
            && review.matches(self);
        if !verified {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: binding.map_or_else(
                    || crate::progression::access::description().into(),
                    |(index, ..)| format!("/system/rules/{index}"),
                ),
                reason: ProficiencyIssue::MissingWitness,
            });
        }
        Some(QualifiedChoice {
            review,
            bound: binding.map(|(index, producer, _)| (index, producer)),
            verified,
        })
    }

    pub(super) fn reviewed_grants(&self, evidence: &mut SourceDecisions) {
        let Some(review) = GRANTS.as_ref().ok().and_then(|m| m.get(self.record.key())) else {
            return;
        };
        let Some(field) = review.field.as_deref() else {
            return;
        };
        if !review.matches(self) || !review.apply_temporary(&mut evidence.grants, field) {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: field.into(),
                reason: ProficiencyIssue::MissingWitness,
            });
        }
    }
}

impl QualifiedChoice {
    pub(super) fn excludes(&self, index: usize, path: &str) -> bool {
        !self.verified
            && self.bound.map_or_else(
                || prompt_flag(path).is_some(),
                |(consumer, _)| index == consumer,
            )
    }

    pub(super) fn apply(&self, index: usize, rows: &mut Vec<PendingRank>) -> bool {
        let Some((consumer, producer)) = self.bound else {
            return true;
        };
        if consumer != index {
            return true;
        }
        let Effect::QualifyChoice { gm, open, .. } = &self.review.effect else {
            return false;
        };
        if *open {
            let Some(first) = rows.first() else {
                return false;
            };
            let mut domain = first.clone();
            domain.effect.subject = selected_skill();
            domain.effect.selection = OutcomeSelection::Open;
            domain.effect.option = None;
            domain.members.clear();
            for row in rows.iter() {
                let ProficiencySubject::Skill { name } = &row.effect.subject else {
                    return false;
                };
                if row.effect.producer != Some(producer)
                    || row.effect.option.is_none()
                    || row.effect.eligibility.is_some()
                    || row.activation.is_some()
                    || row.effect.rank != ProficiencyRank::Trained
                    || row.effect.level.is_some()
                {
                    return false;
                }
                domain.members.push(atlas_domain::SkillBinding {
                    name: name.clone(),
                    option: row.effect.option,
                });
            }
            rows.clear();
            rows.push(domain);
        }
        for row in rows {
            if row.effect.producer != Some(producer)
                || (*open && row.members.is_empty())
                || (row.effect.subject != selected_skill()
                    && (row.effect.option.is_none()
                        || !matches!(row.effect.subject, ProficiencySubject::Skill { .. })))
                || row.effect.decision.is_some()
            {
                return false;
            }
            row.effect.written = Some(self.review.clause.clone());
            row.effect
                .restrictions
                .clone_from(&self.review.restrictions);
            if *gm {
                row.effect.decision = Some(ProficiencyDecision::GameMaster)
            }
        }
        true
    }
}

impl Review {
    fn matches(&self, context: &Context) -> bool {
        context
            .description()
            .is_some_and(|text| text.matches(&self.clause).count() == 1)
            && witness(context.item).as_ref() == Some(&self.digest)
    }
    fn apply_temporary(&self, rows: &mut Decisions, field: &str) -> bool {
        match &self.effect {
            Effect::QualifyChoice { .. } => false,
            Effect::Temporary {
                key,
                target,
                trigger,
                expires,
                prohibited,
                paired_skill_feat_divisor,
                ranks,
            } => {
                let Some(branches) = ranks.outcomes(target, field, key) else {
                    return false;
                };
                for (key, mut row) in branches {
                    row.effect.written = Some(self.clause.clone());
                    row.effect
                        .restrictions
                        .splice(0..0, self.restrictions.iter().cloned());
                    row.effect.lifetime = GrantLifetime::Temporary {
                        trigger: *trigger,
                        expires: expires.clone(),
                        prohibited: prohibited.clone(),
                        permission: paired_skill_feat_divisor.map(|level_divisor| {
                            ScopedPermission::DependentSelection {
                                pool: SelectionPool::SkillFeat,
                                minimum_rank: row.effect.rank,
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
    ) -> Option<Vec<(String, PendingRank)>> {
        let mut rows = vec![];
        match self {
            Ranks::Floors { branches } => {
                for branch in branches {
                    for (key, mut row) in target.outcomes(field, key, branch.rank) {
                        row.effect.level = branch.level;
                        row.effect
                            .restrictions
                            .extend(branch.restriction.iter().cloned());
                        if let Some(p) = &branch.prior {
                            row.effect.eligibility =
                                Some(ActivationCondition::Test(GuardTest::PriorRank {
                                    subject: p.lore.as_ref().map_or_else(
                                        || row.effect.subject.clone(),
                                        |name| ProficiencySubject::Lore { name: name.clone() },
                                    ),
                                    comparison: p.comparison,
                                    rank: ProficiencyState::from_value(p.rank.into())?,
                                }));
                        }
                        rows.push((key, row));
                    }
                }
            }
            Ranks::Increase { cap } => {
                use ProficiencyRank::*;
                for rank in [Trained, Expert, Master, Legendary] {
                    for (key, mut row) in target.outcomes(field, key, rank) {
                        row.effect.change = ProficiencyChange::IncreaseOne;
                        row.effect.eligibility =
                            Some(ActivationCondition::Test(GuardTest::PriorRank {
                                subject: row.effect.subject.clone(),
                                comparison: GrantComparison::Exact,
                                rank: rank.preceding(),
                            }));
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
    ) -> Vec<(String, PendingRank)> {
        use OutcomeSelection::*;
        let mut rows = Vec::new();
        let mut add = |subject, selection, option, decision, key: &str| {
            let mut row = PendingRank::fixed(field.to_owned(), subject, rank);
            let key = format!("{field}:{key}");
            row.effect.selection = selection;
            row.effect.option = option;
            row.effect.decision = decision;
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
