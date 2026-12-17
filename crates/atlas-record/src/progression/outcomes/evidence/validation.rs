use super::{Review, Rule, STANDARD_SKILLS};
use atlas_domain::{ProficiencyRank::*, RecordKey, SkillGroup};

fn distinct<T: PartialEq>(values: &[T]) -> bool {
    !values.is_empty()
        && values
            .iter()
            .enumerate()
            .all(|(i, v)| !values[..i].contains(v))
}

impl Review {
    pub(super) fn valid(&self, owner: &RecordKey) -> bool {
        let nonempty = |s: &str| !s.trim().is_empty() && s.trim() == s;
        let skill = |s: &String| STANDARD_SKILLS.contains(&s.as_str());
        let valid = match &self.rule {
            Rule::SkillChoice {
                skills,
                picks,
                rank,
                effect,
                conflict,
                replacement,
                additional,
                shared,
                prior,
                required,
            } => {
                distinct(skills)
                    && skills.iter().all(|s| skill(s) && self.clause.contains(s))
                    && (1..=2).contains(picks)
                    && usize::from(*picks) <= skills.len()
                    && skills.len() + usize::from(*picks) <= STANDARD_SKILLS.len()
                    && shared
                        .as_ref()
                        .is_none_or(|s| skill(s) && !skills.contains(s) && self.clause.contains(s))
                    && prior.is_none_or(|r| r.value() < rank.value())
                    && required
                        .is_none_or(|r| r == Trained && self.clause.contains("trained in both"))
                    && nonempty(replacement)
                    && self.clause.contains(replacement)
                    && matches!(rank, Trained | Expert)
                    && !(effect.is_some() && conflict.is_some())
                    && (conflict.is_none() || (*rank == Trained && *picks == 1))
                    && (!additional || effect.is_some())
            }
            Rule::LoreSchedule {
                names,
                picks,
                stages,
            } => {
                distinct(names)
                    && names
                        .iter()
                        .all(|n| n.ends_with(" Lore") && self.clause.contains(n))
                    && (1..=2).contains(picks)
                    && usize::from(*picks) <= names.len()
                    && !stages.is_empty()
                    && stages
                        .iter()
                        .all(|s| s.level.is_none_or(|l| (1..=20).contains(&l)))
                    && stages
                        .windows(2)
                        .all(|s| s[0].rank < s[1].rank && s[0].level < s[1].level)
            }
            Rule::ConditionalPicks { group, picks } => {
                *picks == 2 && matches!(group, SkillGroup::UndeadLore | SkillGroup::AnyLore)
            }
            Rule::TrainingPicks { effects } => effects.windows(2).all(|p| p[0] < p[1]),
            Rule::LoreIncreases { title, repeat } => {
                nonempty(title) && nonempty(repeat) && owner.pack().as_str() == "feats-srd"
            }
            Rule::NamedLore { name } => name.ends_with(" Lore") && self.clause.contains(name),
            Rule::ExactIncreases { effects } => distinct(effects),
            Rule::UntrainedChoice { .. } => true,
            Rule::OtherSkill { skills, .. } => distinct(skills) && skills.iter().all(skill),
            Rule::TrainedOrExpert {
                skill: base,
                alternatives,
            } => {
                skill(base)
                    && distinct(alternatives)
                    && alternatives.iter().all(skill)
                    && alternatives.contains(base)
            }
            Rule::GuardedSkill {
                effects,
                enhancement,
            } => {
                distinct(&effects.iter().map(|e| e.effect).collect::<Vec<_>>())
                    && distinct(&effects.iter().map(|e| &e.guard).collect::<Vec<_>>())
                    && distinct(
                        &effects
                            .iter()
                            .map(|e| (&e.skill, e.rank))
                            .collect::<Vec<_>>(),
                    )
                    && enhancement.as_deref().is_none_or(nonempty)
                    && effects.iter().all(|e| {
                        skill(&e.skill)
                            && nonempty(&e.guard)
                            && (!e.expert_if_trained || e.rank == Trained && !e.conflict)
                            && enhancement.as_ref().is_none_or(|_| {
                                matches!(e.rank, Expert | Master)
                                    && e.above.is_none()
                                    && !e.conflict
                            })
                    })
            }
            Rule::DailyParent { parent, name } => {
                parent != owner
                    && parent.pack().as_str() == "feats-srd"
                    && nonempty(name)
                    && self.clause.contains(name)
            }
            Rule::ActionSkills {
                action,
                group,
                digest,
                lore,
                formula,
                ..
            } => {
                action.pack().as_str() == "actionspf2e"
                    && matches!(
                        group,
                        SkillGroup::DecipherWriting | SkillGroup::RecallKnowledge
                    )
                    && digest.len() == 64
                    && digest.bytes().all(|c| c.is_ascii_hexdigit())
                    && lore.ends_with(" Lore")
                    && self.clause.contains(lore)
                    && nonempty(formula)
            }
            Rule::DailyPicks {
                restriction,
                picks,
                gates,
            } => {
                nonempty(restriction)
                    && self.clause.contains(restriction)
                    && picks[0].flag != picks[1].flag
                    && picks[0].option != picks[1].option
                    && picks.iter().all(|p| {
                        nonempty(&p.flag) && nonempty(&p.option) && (1..=20).contains(&p.expert)
                    })
                    && distinct(&gates.iter().map(|g| &g.option).collect::<Vec<_>>())
                    && distinct(
                        &gates
                            .iter()
                            .flat_map(|g| [&g.feature.record, &g.selector.record])
                            .collect::<Vec<_>>(),
                    )
                    && gates.windows(2).all(|pair| pair[0].rank < pair[1].rank)
                    && gates.iter().all(|g| {
                        g.rank > Expert
                            && nonempty(&g.option)
                            && nonempty(&g.benefit)
                            && g.selector.clause.contains(&g.benefit.to_lowercase())
                            && g.second_level.is_none_or(|level| (1..=20).contains(&level))
                            && [&g.feature, &g.selector].iter().all(|w| {
                                w.record != *owner
                                    && w.record.pack().as_str() == "classfeatures"
                                    && nonempty(&w.clause)
                            })
                    })
            }
        };
        valid
            && nonempty(&self.reason)
            && nonempty(&self.clause)
            && matches!(owner.pack().as_str(), "feats-srd" | "classfeatures")
    }
}
