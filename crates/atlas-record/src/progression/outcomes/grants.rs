//! Finish source decisions once, before publishing any searchable occurrences.
use super::*;
use atlas_domain::{OutcomeCondition as Guard, ProficiencyBranch, ProficiencyGrant};

pub(super) fn source_identity(row: &mut ProficiencyOutcome, paired: &[[usize; 2]]) {
    if row.grant_key.is_some() {
        return;
    }
    let key = if let Some(producer) = row.producer {
        let first = paired
            .iter()
            .find(|p| row.pick().is_some() && p.contains(&producer))
            .map_or(producer, |p| p[0]);
        format!("/system/rules/{first}:choice")
    } else {
        let field = &row.field;
        match row.selection {
            OutcomeSelection::Named | OutcomeSelection::Open => return,
            // The written rule can award multiple independent subjects.
            _ => {
                // An absent identity is reported as MissingWitness during validation.
                let Ok(subject) = serde_json::to_string(&row.subject) else {
                    return;
                };
                format!("{field}:{subject}")
            }
        }
    };
    row.grant_key = Some(key);
}

fn valid(grant: &ProficiencyGrant) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    for branch in &grant.effects {
        let effect = &branch.effect;
        if effect.subject == selected_skill() {
            let mut names = std::collections::BTreeSet::new();
            let mut options = std::collections::BTreeSet::new();
            if branch.members.is_empty()
                || branch.members.iter().any(|m| {
                    !STANDARD_SKILLS.contains(&m.name.as_str())
                        || !names.insert(&m.name)
                        || m.option.is_some_and(|i| !options.insert(i))
                })
            {
                return false;
            }
        }
        if let Some(ProficiencyDecision::Pick { position, count }) = effect.decision {
            if count != grant.picks || position == 0 || position > count {
                return false;
            }
            seen.insert(position);
        } else if grant.picks
            != u8::from(matches!(
                effect.selection,
                OutcomeSelection::Named | OutcomeSelection::Open
            ))
        {
            return false;
        }
        fn checked(c: &Guard, effect: &ProficiencyOutcome, grant: &ProficiencyGrant) -> bool {
            match c {
                Guard::DifferentPick { producer } => grant.effects.iter().any(|b| {
                    b.effect.producer == Some(*producer)
                        && b.effect.pick().is_some()
                        && b.effect.pick() < effect.pick()
                }),
                Guard::All(v) | Guard::Any(v) => v.iter().all(|c| checked(c, effect, grant)),
                Guard::Not(c) => checked(c, effect, grant),
                _ => true,
            }
        }
        if [&effect.eligibility, &effect.activation]
            .into_iter()
            .flatten()
            .any(|c| !checked(c, effect, grant))
        {
            return false;
        }
    }
    !grant.key.is_empty() && (grant.picks <= 1 || seen.len() == usize::from(grant.picks))
}

impl SourceDecisions {
    /// Literal ChoiceSet entries may be authored in any order. Keep their
    /// actual option ordinals, including holes left by disputed options.
    pub(super) fn collect_literal_choices(&mut self) {
        let mut literals = std::collections::BTreeMap::<usize, ProficiencyOutcome>::new();
        self.effects.retain_mut(|p| {
            let (
                OutcomeSelection::Open,
                ProficiencySubject::Skill { name },
                Some(producer),
                Some(option),
            ) = (p.selection, &p.subject, p.producer, p.option)
            else {
                return true;
            };
            let Some(Guard::PriorRank {
                subject,
                comparison: atlas_domain::GrantComparison::Exact,
                rank: atlas_domain::ProficiencyState::Untrained,
            }) = &mut p.eligibility
            else {
                return true;
            };
            if *subject != p.subject || p.rank != ProficiencyRank::Trained {
                return true;
            }
            let key = format!("/system/rules/{producer}:choice");
            self.domains
                .entry(key.clone())
                .or_default()
                .push(atlas_domain::SkillBinding {
                    name: name.clone(),
                    option: Some(option),
                });
            p.subject = selected_skill();
            *subject = selected_skill();
            p.option = None;
            p.grant_key = Some(key);
            let first = literals.entry(producer).or_insert_with(|| p.clone());
            if *first != *p {
                self.diagnostics.push(ProficiencyDiagnostic {
                    field: p.field.clone(),
                    reason: ProficiencyIssue::Conflict,
                });
                self.domains
                    .insert(format!("/system/rules/{producer}:choice"), vec![]);
            }
            false
        });
        self.effects.extend(literals.into_values());
    }
    pub(super) fn finish(mut self) -> ProficiencyEvidence {
        let mut grants = Vec::<ProficiencyGrant>::new();
        for mut row in self.effects {
            let Some(key) = row.grant_key.take() else {
                self.diagnostics.push(ProficiencyDiagnostic {
                    field: row.field,
                    reason: ProficiencyIssue::MissingWitness,
                });
                continue;
            };
            let picks = match row.decision {
                Some(ProficiencyDecision::Pick { count, .. }) => count,
                _ => u8::from(matches!(
                    row.selection,
                    OutcomeSelection::Named | OutcomeSelection::Open
                )),
            };
            let i = grants.iter().position(|g| g.key == key).unwrap_or_else(|| {
                grants.push(ProficiencyGrant {
                    key,
                    picks,
                    distinct: picks > 1,
                    effects: vec![],
                });
                grants.len() - 1
            });
            let g = &mut grants[i];
            let domain = if row.subject == selected_skill() {
                self.domains
                    .get(&g.key)
                    .cloned()
                    .unwrap_or_else(|| members().collect())
            } else {
                vec![]
            };
            if !g.effects.iter().any(|b| b.effect == row) {
                g.effects.push(ProficiencyBranch {
                    effect: row,
                    members: domain,
                });
            }
        }
        grants.retain(|g| {
            if valid(g) {
                true
            } else {
                self.diagnostics.push(ProficiencyDiagnostic {
                    field: g.effects[0].effect.field.clone(),
                    reason: ProficiencyIssue::Conflict,
                });
                false
            }
        });
        ProficiencyEvidence {
            grants,
            diagnostics: self.diagnostics,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(position: u8, previous: Option<usize>) -> ProficiencyOutcome {
        let mut p = ProficiencyOutcome::fixed(
            "/system/rules/4".into(),
            ProficiencySubject::Skill {
                name: "Nature".into(),
            },
            ProficiencyRank::Trained,
        );
        p.grant_key = Some("training".into());
        p.producer = Some(usize::from(position));
        p.selection = OutcomeSelection::Open;
        p.option = Some(0);
        p.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
        p.eligibility = previous.map(|producer| Guard::DifferentPick { producer });
        p
    }
    #[test]
    fn malformed_pick_dependencies_never_issue_partial_grants() {
        for rows in [
            vec![sample(1, None)],
            vec![sample(1, None), sample(2, Some(4))],
            vec![sample(1, Some(2)), sample(2, Some(1))],
            vec![sample(0, None), sample(2, None)],
        ] {
            let ProficiencyEvidence {
                grants,
                diagnostics,
            } = SourceDecisions {
                effects: rows,
                ..Default::default()
            }
            .finish();
            assert!(grants.is_empty());
            assert_eq!(diagnostics[0].reason, ProficiencyIssue::Conflict);
        }
    }
}
