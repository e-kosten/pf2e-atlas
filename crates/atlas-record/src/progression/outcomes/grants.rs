//! Finish source decisions once, before publishing any searchable occurrences.
use super::*;
use atlas_domain::{
    OutcomeCondition as Guard, ProficiencyAlternative, ProficiencyBranch, ProficiencyGrant,
};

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

fn valid(grant: &mut ProficiencyAlternative) -> bool {
    if !bind_decision(grant) {
        return false;
    }
    let mut seen = std::collections::BTreeSet::new();
    for branch in &grant.effects {
        let effect = &branch.effect;
        if effect.subject != selected_skill() && !effect.members.is_empty() {
            return false;
        }
        if effect.subject == selected_skill() {
            let mut names = std::collections::BTreeSet::new();
            let mut options = std::collections::BTreeSet::new();
            if effect.members.is_empty()
                || effect.members.iter().any(|m| {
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
        } else if grant.distinct {
            return false;
        }
        fn checked(c: &Guard, effect: &ProficiencyOutcome, grant: &ProficiencyAlternative) -> bool {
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
        if [
            &effect.availability,
            &effect.eligibility,
            &effect.activation,
        ]
        .into_iter()
        .flatten()
        .any(|c| !checked(c, effect, grant))
        {
            return false;
        }
    }
    !grant.effects.is_empty()
        && (!grant.distinct || grant.picks == 2 && seen.len() == 2 && supported_pairs(grant))
}

/// A source key can group unconditional awards with one prompt. An
/// explicit Pick marks positions proved distinct by the source binder.
/// Keep authored option indices, including gaps from unsupported options.
fn bind_decision(alt: &mut ProficiencyAlternative) -> bool {
    use OutcomeSelection::{Named, Open};
    let mut single = None;
    let mut paired = None;
    for b in &alt.effects {
        let p = &b.effect;
        if let Some(ProficiencyDecision::Pick { count, .. }) = p.decision {
            if paired.replace(count).is_some_and(|old| old != count) || single.is_some() {
                return false;
            }
        } else if matches!(p.selection, Named | Open) {
            let slot = (p.producer, p.selection);
            if paired.is_some() || single.replace(slot).is_some_and(|old| old != slot) {
                return false;
            }
            if p.selection == Named && p.producer.is_some() && p.option.is_none() {
                return false;
            }
        }
    }
    alt.picks = paired.unwrap_or_else(|| u8::from(single.is_some()));
    alt.distinct = paired.is_some();
    true
}

/// For two distinct picks an option has a partner unless the other
/// position is forced to that same skill. No combinations need be stored.
fn supported_pairs(alt: &mut ProficiencyAlternative) -> bool {
    for position in [1, 2] {
        let mut names = std::collections::BTreeSet::new();
        for b in &alt.effects {
            if b.effect.pick() != Some(position) {
                continue;
            }
            match &b.effect.subject {
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => {
                    names.insert(name.clone());
                }
                _ if !b.effect.members.is_empty() => {
                    names.extend(b.effect.members.iter().map(|m| m.name.clone()))
                }
                // Restricted and symbolic Lore choices have no enumerated domain.
                _ => {
                    names.clear();
                    break;
                }
            }
        }
        let mut names = names.into_iter();
        let (Some(forced), None) = (names.next(), names.next()) else {
            continue;
        };
        alt.effects.retain_mut(|b| {
            let p = &mut b.effect;
            if p.pick() == Some(position) {
                return true;
            }
            if !p.members.is_empty() {
                p.members.retain(|m| m.name != forced);
                return !p.members.is_empty();
            }
            !matches!(
                &p.subject,
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name }
                    if name == &forced
            )
        });
    }
    [1, 2]
        .into_iter()
        .all(|pos| alt.effects.iter().any(|b| b.effect.pick() == Some(pos)))
}

fn valid_grant(grant: &mut ProficiencyGrant) -> bool {
    if grant.key.is_empty() {
        return false;
    }
    grant
        .alternatives
        .sort_by_key(|alt| alt.replacement.is_some());
    let [base, rest @ ..] = grant.alternatives.as_mut_slice() else {
        return false;
    };
    if base.replacement.is_some() || !valid(base) {
        return false;
    }
    for alt in rest {
        let Some(change) = &alt.replacement else {
            return false;
        };
        if change.condition.trim().is_empty()
            || change.subjects.is_empty()
            || change
                .subjects
                .iter()
                .any(|s| !base.effects.iter().any(|b| &b.effect.subject == s))
            || !valid(alt)
        {
            return false;
        }
    }
    true
}

impl SourceDecisions {
    pub(super) fn finish(self, provider: Option<u8>) -> ProficiencyEvidence {
        let mut grants = Vec::<ProficiencyGrant>::new();
        let mut diagnostics = self.diagnostics;
        for mut effect in self.effects {
            let Some(key) = effect.grant_key.take() else {
                diagnostics.push(ProficiencyDiagnostic {
                    field: effect.field,
                    reason: ProficiencyIssue::MissingWitness,
                });
                continue;
            };
            let i = grants.iter().position(|g| g.key == key).unwrap_or_else(|| {
                grants.push(ProficiencyGrant {
                    key,
                    alternatives: vec![],
                });
                grants.len() - 1
            });
            let alternatives = &mut grants[i].alternatives;
            let replacement = effect.replacement.take();
            let j = alternatives
                .iter()
                .position(|a| a.replacement == replacement)
                .unwrap_or_else(|| {
                    alternatives.push(ProficiencyAlternative {
                        picks: 0,
                        distinct: false,
                        replacement,
                        effects: vec![],
                    });
                    alternatives.len() - 1
                });
            let alt = &mut alternatives[j];
            if alt.effects.iter().any(|b| b.effect == effect) {
                continue;
            }
            let timing = super::super::timing::proficiency(provider, &effect);
            alt.effects.push(ProficiencyBranch { effect, timing });
        }
        grants.retain_mut(|grant| {
            let field = grant.alternatives[0].effects[0].effect.field.clone();
            if valid_grant(grant) {
                true
            } else {
                diagnostics.push(ProficiencyDiagnostic {
                    field,
                    reason: ProficiencyIssue::Conflict,
                });
                false
            }
        });
        ProficiencyEvidence {
            grants,
            diagnostics,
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
            .finish(None);
            assert!(grants.is_empty());
            assert_eq!(diagnostics[0].reason, ProficiencyIssue::Conflict);
        }
    }
    #[test]
    fn distinct_members_must_have_an_eligible_partner() {
        let mut a = sample(1, None);
        a.subject = selected_skill();
        a.members = members()
            .filter(|m| matches!(m.name.as_str(), "Deception" | "Nature"))
            .collect();
        let mut b = sample(2, Some(1));
        b.subject = selected_skill();
        b.members = members().filter(|m| m.name == "Nature").collect();
        let rows = SourceDecisions {
            effects: vec![a.clone(), b.clone()],
            ..Default::default()
        }
        .finish(None)
        .bindings();
        assert_eq!(rows.len(), 2);
        assert!(matches!(&rows[0].subject,ProficiencySubject::Skill{name} if name=="Deception"));
        a.members.clone_from(&b.members);
        let impossible = SourceDecisions {
            effects: vec![a, b],
            ..Default::default()
        }
        .finish(None);
        assert!(impossible.grants.is_empty());
        assert_eq!(impossible.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }

    #[test]
    fn missing_domain_never_means_all_skills() {
        let mut p =
            ProficiencyOutcome::fixed("/field".into(), selected_skill(), ProficiencyRank::Expert);
        p.grant_key = Some("choice".into());
        p.selection = OutcomeSelection::Open;
        let evidence = SourceDecisions {
            effects: vec![p],
            ..Default::default()
        }
        .finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics.len(), 1);
    }

    #[test]
    fn a_shared_key_cannot_merge_unrelated_prompts() {
        let mut a = sample(1, None);
        let mut b = sample(2, None);
        for p in [&mut a, &mut b] {
            p.decision = None;
            p.selection = OutcomeSelection::Named;
        }
        let evidence = SourceDecisions {
            effects: vec![a, b],
            ..Default::default()
        }
        .finish(None);
        assert!(evidence.grants.is_empty());
        assert_eq!(evidence.diagnostics[0].reason, ProficiencyIssue::Conflict);
    }
}
