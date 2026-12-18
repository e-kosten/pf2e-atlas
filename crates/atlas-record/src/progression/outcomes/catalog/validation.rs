use super::{STANDARD_SKILLS, types::*};
use atlas_domain::{Expiration, GrantComparison, OutcomeTrigger, ProficiencyState};

fn text(s: &str) -> bool {
    !s.is_empty() && s == s.trim()
}

fn lore(s: &str) -> bool {
    s.strip_suffix(" Lore").is_some_and(text)
}

fn distinct<T: PartialEq>(values: &[T]) -> bool {
    values
        .iter()
        .enumerate()
        .all(|(i, v)| !values[..i].contains(v))
}

fn key(s: &str) -> bool {
    text(s) && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'-')
}

impl Target {
    fn valid(&self) -> bool {
        let standard = |name: &String| STANDARD_SKILLS.contains(&name.as_str());
        match self {
            Self::OneSkill { eligible } => eligible
                .as_ref()
                .is_none_or(|v| !v.is_empty() && distinct(v) && v.iter().all(standard)),
            Self::AllNamedSkills { grants } => {
                !grants.is_empty()
                    && grants.keys().all(|s| key(s))
                    && grants.values().all(standard)
                    && distinct(&grants.values().collect::<Vec<_>>())
            }
            Self::OneLore { .. } => true,
            Self::NamedLore { alternatives } => {
                alternatives.len() > 1
                    && distinct(alternatives)
                    && alternatives.iter().all(|s| lore(s))
            }
            Self::LoreGroup { restriction } => text(restriction),
            Self::RestrictedLore {
                picks,
                distinct: separate,
            } => {
                matches!((picks.len(), *separate), (1, false) | (2, true))
                    && distinct(picks)
                    && picks.iter().all(|s| text(s))
            }
        }
    }
}

impl Prior {
    fn permits(&self, state: u8) -> bool {
        match self.comparison {
            GrantComparison::Below => state < self.rank,
            GrantComparison::Exact => state == self.rank,
            GrantComparison::AtLeast => state >= self.rank,
            GrantComparison::AtMost => state <= self.rank,
            GrantComparison::Above => state > self.rank,
        }
    }
}

impl Ranks {
    fn valid(&self) -> bool {
        let Self::Floors { branches } = self else {
            return true;
        };
        !branches.is_empty()
            && branches.iter().enumerate().all(|(i, b)| {
                let earlier = &branches[..i];
                b.level.is_none_or(|n| (1..=20).contains(&n))
                    && b.restriction.as_deref().is_none_or(text)
                    && b.prior.as_ref().is_none_or(|p| {
                        ProficiencyState::from_value(p.rank.into()).is_some()
                            && p.lore.as_deref().is_none_or(lore)
                            && (0..=4).any(|state| p.permits(state))
                    })
                    && earlier.iter().all(|a| {
                        a.rank < b.rank
                            && match (&a.prior, &b.prior) {
                                (None, None) => a.level < b.level,
                                (Some(p), Some(q)) => {
                                    a.level == b.level
                                        && p.lore == q.lore
                                        && !(0..=4)
                                            .any(|state| p.permits(state) && q.permits(state))
                                }
                                _ => false,
                            }
                    })
            })
    }
}

impl Review {
    pub fn valid(&self) -> bool {
        text(&self.reason)
            && text(&self.clause)
            && self.digest.len() == 64
            && self
                .digest
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && distinct(&self.restrictions)
            && self.restrictions.iter().all(|s| text(s))
            && match &self.effect {
                Effect::QualifyChoice {
                    producer,
                    flag,
                    eligible,
                    ..
                } => {
                    text(flag)
                        && eligible.as_ref().is_none_or(|names| {
                            !names.is_empty()
                                && distinct(names)
                                && names.iter().all(|n| STANDARD_SKILLS.contains(&n.as_str()))
                        })
                        && !self.restrictions.is_empty()
                        && self
                            .field
                            .strip_prefix("/system/rules/")
                            .and_then(|s| s.parse::<usize>().ok())
                            .is_some_and(|index| {
                                index > *producer && self.field == format!("/system/rules/{index}")
                            })
                }
                Effect::Temporary {
                    key: id,
                    target,
                    trigger,
                    expires,
                    prohibited,
                    paired_skill_feat_divisor,
                    ranks,
                } => {
                    self.field == "/system/description/value"
                        && key(id)
                        && target.valid()
                        && ranks.valid()
                        && matches!(
                            trigger,
                            OutcomeTrigger::DailyPreparations | OutcomeTrigger::Event
                        )
                        && !matches!(
                            expires,
                            Expiration::WithSource { .. } | Expiration::Minutes { minutes: 0 }
                        )
                        && (!matches!(expires, Expiration::Unknown)
                            || !self.restrictions.is_empty())
                        && distinct(prohibited)
                        && paired_skill_feat_divisor
                            .is_none_or(|n| n > 0 && matches!(target, Target::OneSkill { .. }))
                }
            }
    }
}

#[test]
fn symbolic_choices_require_reviewed_arity() {
    let check = |count, distinct| {
        Target::RestrictedLore {
            picks: (0..count).map(|i| format!("Topic {i}")).collect(),
            distinct,
        }
        .valid()
    };
    assert!(check(1, false) && check(2, true));
    assert!(!check(2, false) && !check(3, true) && !check(1, true));
}
