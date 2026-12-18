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
            Rule::IndependentClause { award } => {
                nonempty(award)
                    && self
                        .clause
                        .strip_prefix(award)
                        .is_some_and(|s| s.starts_with(" and ") || s.starts_with(", and "))
                    && self.clause.ends_with('.')
            }
            Rule::AlternateSkills {
                skills,
                picks,
                rank,
                prior,
            } => {
                let count = match picks {
                    1 => "one",
                    2 => "two",
                    _ => return false,
                };
                let Some((last, names)) = skills.split_last() else {
                    return false;
                };
                let choice = format!("expert proficiency in {count} of ");
                let other =
                    format!("in {count} other skills of your choice in which you're trained");
                let named = format!(": {}, or {last}.", names.join(", "));
                distinct(skills)
                    && skills.iter().all(skill)
                    && usize::from(*picks) <= skills.len()
                    && skills.len() + usize::from(*picks) <= STANDARD_SKILLS.len()
                    && *rank == Expert
                    && *prior == Trained
                    && self.clause.contains(&choice)
                    && self.clause.contains(&other)
                    && self
                        .clause
                        .contains("already an expert in the listed skills")
                    && self.clause.ends_with(&named)
            }
            Rule::MiskeyedOption {
                flag,
                field,
                skill: named,
            } => {
                skill(named)
                    && self.clause.contains(named)
                    && nonempty(flag)
                    && nonempty(field)
                    && field != "value"
                    && self.clause.ends_with('.')
            }
            Rule::CorrectedChoice { skills, .. } => {
                distinct(skills)
                    && skills.iter().all(skill)
                    && self
                        .clause
                        .contains(&format!("either {} or {}.", skills[0], skills[1]))
                    && self
                        .clause
                        .contains("automatically become trained in one of those skills")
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
            Rule::TrainingPicks => true,
            Rule::ScheduledTraining {
                eligible,
                restriction,
                expert,
            } => {
                let suffix = match expert {
                    1 => "st",
                    2 => "nd",
                    3 => "rd",
                    _ => "th",
                };
                distinct(eligible)
                    && eligible.iter().all(skill)
                    && nonempty(restriction)
                    && (1..=20).contains(expert)
                    && self.clause
                        == format!(
                            "You become trained in one Lore skill and {restriction}. At {expert}{suffix} level, you become expert in the chosen skills."
                        )
            }
            Rule::LoreIncreases { title, repeat } => {
                nonempty(title) && nonempty(repeat) && owner.pack().as_str() == "feats-srd"
            }
            Rule::NamedLore { name, replaces } => {
                name.ends_with(" Lore")
                    && self.clause.contains(name)
                    && replaces.as_ref().is_none_or(|source| {
                        source.ends_with(" Lore") && source != name && !self.clause.contains(source)
                    })
                    && (owner.pack().as_str() != "backgrounds" || replaces.is_some())
            }
            Rule::ExactIncreases { flags } => distinct(flags) && flags.iter().all(|s| nonempty(s)),
            Rule::UntrainedChoice { flag } => nonempty(flag),
            Rule::SkillLoreTable {
                flag,
                restriction,
                corrections,
            } => {
                nonempty(flag)
                    && nonempty(restriction)
                    && corrections.iter().enumerate().all(|(i, c)| {
                        nonempty(&c.option)
                            && skill(&c.original)
                            && skill(&c.printed)
                            && c.original != c.printed
                            && !corrections[..i]
                                .iter()
                                .any(|other| other.option == c.option)
                    })
            }
            Rule::PriorSelection {
                flag,
                token,
                providers,
                ..
            } => {
                nonempty(flag)
                    && nonempty(token)
                    && distinct(providers)
                    && providers
                        .iter()
                        .all(|key| key != owner && key.pack().as_str() == "classfeatures")
            }
            Rule::OtherSkill {
                skills, additional, ..
            } => {
                let [first, second] = skills;
                let bonus = format!("{first} or {second} plus one skill of your choice");
                let both = format!("already trained in both {first} and {second}");
                distinct(skills)
                    && skills.iter().all(skill)
                    && if *additional {
                        self.clause.contains(&bonus) && self.clause.contains(&both)
                    } else {
                        self.clause.contains("trained in both skills")
                            && !self.clause.contains(&bonus)
                    }
            }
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
            && (matches!(owner.pack().as_str(), "feats-srd" | "classfeatures")
                || (owner.pack().as_str() == "heritages"
                    && matches!(self.rule, Rule::ScheduledTraining { .. }))
                || (owner.pack().as_str() == "backgrounds"
                    && matches!(self.rule, Rule::NamedLore { .. })))
    }
}
