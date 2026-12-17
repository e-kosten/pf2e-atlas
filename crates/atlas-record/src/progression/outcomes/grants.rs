//! Finish source decisions once, before publishing any searchable occurrences.
use super::*;
use atlas_domain::{OutcomeCondition as Guard, ProficiencyBranch, ProficiencyGrant};

pub(super) fn identify(row: &mut ProficiencyOutcome, paired: &[[usize; 2]]) {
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
            OutcomeSelection::Named => format!("{field}:options"),
            OutcomeSelection::Open => format!("{field}:selection"),
            // The written rule can award multiple independent subjects.
            _ => {
                // An absent identity is reported as MissingWitness by into_grants.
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

impl ProficiencyEvidence {
    pub fn into_grants(mut self) -> (Vec<ProficiencyGrant>, Vec<ProficiencyDiagnostic>) {
        let mut grants = Vec::<ProficiencyGrant>::new();
        for mut row in self.outcomes {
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
            let member = row.abstract_skill();
            if let Some(branch) = g.effects.iter_mut().find(|b| b.effect == row) {
                if let Some(member) = member
                    && !branch.members.contains(&member)
                {
                    branch.members.push(member);
                }
            } else {
                g.effects.push(ProficiencyBranch {
                    effect: row,
                    members: member.into_iter().collect(),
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
        (grants, self.diagnostics)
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
            let (grants, diagnostics) = ProficiencyEvidence {
                outcomes: rows,
                diagnostics: vec![],
            }
            .into_grants();
            assert!(grants.is_empty());
            assert_eq!(diagnostics[0].reason, ProficiencyIssue::Conflict);
        }
    }
}
