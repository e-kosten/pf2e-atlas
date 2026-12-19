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
            Rule::ArmorRanks {
                targets,
                from,
                through,
                trigger,
                training_clause,
                independent_training,
            } => {
                use super::types::ArmorTrigger;
                use atlas_domain::ClassProficiency::{Heavy, Light, Medium, Unarmored};
                distinct(from)
                    && from
                        .iter()
                        .all(|c| matches!(c, Light | Medium | Heavy | Unarmored))
                    && distinct(&targets.iter().map(|t| t.category).collect::<Vec<_>>())
                    && targets.iter().all(|t| {
                        matches!(t.category, Light | Medium | Heavy)
                            && from.iter().any(|c| *c != t.category)
                            && t.digest.len() == 64
                            && t.digest.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    && *through != Trained
                    && match trigger {
                        ArmorTrigger::ClassFeature { class } => {
                            class.as_deref().is_none_or(nonempty)
                                && training_clause
                                    .as_deref()
                                    .is_none_or(|s| !independent_training && nonempty(s))
                        }
                        ArmorTrigger::PriorRank => {
                            training_clause.is_none() && !independent_training
                        }
                    }
            }
            Rule::ArmorTraining {
                base,
                additional,
                requires,
                unarmored_expert_level,
            } => {
                use super::types::Armor;
                use atlas_domain::ClassProficiency::{Heavy, Light, Medium};
                let mut categories = Vec::new();
                let mut pieces = Vec::new();
                owner.pack().as_str() == "feats-srd"
                    && (1..=20).contains(unarmored_expert_level)
                    && distinct(requires)
                    && requires.iter().all(|c| matches!(c, Light | Medium | Heavy))
                    && base.iter().any(|a| matches!(a, Armor::Category(_)))
                    && !additional.is_empty()
                    && base.iter().chain(additional).all(|a| match a {
                        Armor::Category(c) => {
                            categories.push(*c);
                            matches!(c, Light | Medium | Heavy)
                        }
                        Armor::Piece { record, name } => {
                            pieces.push(record);
                            record.pack().as_str() == "equipment-srd"
                                && nonempty(name)
                                && self
                                    .clause
                                    .matches(&format!(
                                        "@UUID[Compendium.pf2e.equipment-srd.Item.{name}]"
                                    ))
                                    .count()
                                    == 1
                        }
                    })
                    && distinct(&categories)
                    && (pieces.is_empty() || distinct(&pieces))
            }
            Rule::MiskeyedOption {
                options,
                flag,
                field,
                skill: named,
            } => {
                distinct(options)
                    && options.iter().all(skill)
                    && options.contains(named)
                    && skill(named)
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
            Rule::LoreIncreases { title, repeat } => {
                nonempty(title) && nonempty(repeat) && owner.pack().as_str() == "feats-srd"
            }
            Rule::NamedLore { name, replaces } => {
                super::is_named_lore(name)
                    && self.clause.contains(name)
                    && replaces.as_ref().is_none_or(|source| {
                        source.ends_with(" Lore") && source != name && !self.clause.contains(source)
                    })
                    && (owner.pack().as_str() != "backgrounds" || replaces.is_some())
            }
            Rule::ExactIncreases { flags } => distinct(flags) && flags.iter().all(|s| nonempty(s)),
            Rule::UntrainedChoice { flag } => nonempty(flag),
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
            Rule::DailyChoice {
                option,
                expiry,
                prohibited,
                parent,
                name,
                ..
            } => {
                nonempty(option)
                    && nonempty(expiry)
                    && self.clause.contains(expiry)
                    && (prohibited.is_empty() || distinct(prohibited))
                    && match (parent, name) {
                        (None, None) => true,
                        (Some(key), Some(name)) => {
                            key != owner
                                && key.pack().as_str() == "feats-srd"
                                && nonempty(name)
                                && expiry.contains(name)
                                && self.clause.contains(name)
                        }
                        _ => false,
                    }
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
                    && super::is_named_lore(lore)
                    && self.clause.contains(lore)
                    && nonempty(formula)
            }
            Rule::DailyPicks {
                prohibited,
                restriction,
                picks,
                gates,
            } => {
                (prohibited.is_empty() || distinct(prohibited))
                    && nonempty(restriction)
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
                || (owner.pack().as_str() == "backgrounds"
                    && matches!(self.rule, Rule::NamedLore { .. })))
    }
}

impl super::types::Training {
    pub(crate) fn valid(&self) -> bool {
        let mut keys = std::collections::BTreeSet::new();
        let mut claims = std::collections::BTreeSet::new();
        let mut coawards = std::collections::BTreeSet::new();
        let subject = |s: &String| {
            STANDARD_SKILLS.contains(&s.as_str())
                || super::is_named_lore(s)
                || matches!(s.as_str(), "any_skill" | "any_lore" | "undead_lore")
        };
        let written_choice = |a: &super::types::Award| {
            a.when.is_none()
                && a.fallback.is_none()
                && a.restriction.is_none()
                && a.with_replacement.is_none()
                && a.options.len() >= 2
                && a.options.iter().enumerate().all(|(i, b)| {
                    let [name] = b.subjects.as_slice() else {
                        return false;
                    };
                    (STANDARD_SKILLS.contains(&name.as_str()) || super::is_named_lore(name))
                        && !a.options[..i]
                            .iter()
                            .any(|p| p.label == b.label || p.subjects == b.subjects)
                })
        };
        let lessons = |rows: &[super::types::Lesson], picks: u8, rules: &[usize]| {
            rows.iter().all(|row| {
                distinct(&row.subjects)
                    && (!row.upgrade_if_trained
                        || (row.rank.is_none()
                            && row.active.is_none()
                            && row.requires.is_none()
                            && row.then.is_empty()
                            && !row.increase
                            && !row.structured))
                    && row.then.iter().all(|stage| (1..=20).contains(&stage.level))
                    && row.then.windows(2).all(|pair| {
                        pair[0].level < pair[1].level && pair[0].rank.value() < pair[1].rank.value()
                    })
                    && row.then.first().is_none_or(|stage| {
                        stage.level > row.level.unwrap_or(0)
                            && stage.rank.value() > row.rank.unwrap_or(Trained).value()
                    })
                    && row.subjects.iter().all(subject)
                    && row.level.is_none_or(|n| (1..=20).contains(&n))
                    && row
                        .position
                        .is_none_or(|n| picks == 2 && (1..=2).contains(&n))
                    && row.rule.is_none_or(|i| rules.contains(&i))
                    && row.different.is_none_or(|i| {
                        row.requires.is_some()
                            && row.also_trained.is_none()
                            && row.prompt.is_some_and(|p| p != i)
                    })
                    && row.clause.as_ref().is_none_or(|s| !s.trim().is_empty())
                    && row.restrictions.iter().all(|s| !s.trim().is_empty())
                    && row.active.is_some() == row.comparison.is_some()
                    && (!row.structured || row.rule.is_some() && row.clause.is_none())
                    && row.also_trained.as_ref().is_none_or(|s| {
                        subject(s)
                            && (row.requires.is_some()
                                || row.upgrade_if_trained
                                || row.selection == Some(atlas_domain::OutcomeSelection::Named)
                                    && row.active.is_none())
                    })
                    && row.except.as_ref().is_none_or(|v| {
                        row.subjects == ["any_skill"]
                            && (v.is_empty() || distinct(v))
                            && v.iter().all(|s| STANDARD_SKILLS.contains(&s.as_str()))
                    })
            })
        };
        self.digest.len() == 64
            && self.digest.bytes().all(|c| c.is_ascii_hexdigit())
            && !self.award.is_empty()
            && self.award.iter().all(|a| {
                a.original_uuid.is_some() == a.with_replacement.is_some()
                    && a.with_replacement.as_ref().is_none_or(|pair| {
                        a.original_uuid
                            .as_deref()
                            .is_some_and(|uuid| !uuid.trim().is_empty())
                            && pair.original != pair.replacement
                            && pair.original.pack().as_str() == "feats-srd"
                            && pair.replacement.pack().as_str() == "feats-srd"
                            && !pair.condition.trim().is_empty()
                            && a.clause.contains(&pair.condition)
                            && self
                                .award
                                .iter()
                                .filter(|other| other.with_replacement.is_some())
                                .count()
                                == 1
                    })
                    && !a.key.trim().is_empty()
                    && (!a.key.starts_with('/')
                        || a.prompts
                            .iter()
                            .any(|p| a.key == format!("/system/rules/{}:training", p.rule)))
                    && a.restriction
                        .as_ref()
                        .is_none_or(|r| !a.options.is_empty() && !r.trim().is_empty())
                    && keys.insert(&a.key)
                    && !a.clause.trim().is_empty()
                    && a.claim.len() == a.paths.len()
                    && a.prompts.iter().all(|p| {
                        !p.flag.is_empty()
                            && (a.paths.iter().any(|s| p.referenced_by(s))
                                || a.grant.iter().any(|row| row.prompt == Some(p.rule)))
                            && a.prompts
                                .iter()
                                .filter(|x| x.rule == p.rule || x.flag == p.flag)
                                .count()
                                == 1
                    })
                    && a.grant
                        .iter()
                        .chain(a.fallback.iter().flat_map(|f| &f.grant))
                        .all(|t| {
                            [t.prompt, t.different]
                                .into_iter()
                                .flatten()
                                .all(|i| a.prompts.iter().any(|p| p.rule == i))
                        })
                    && (a.options.is_empty()
                        || (a.picks == 1
                            && a.grant.is_empty()
                            && (!a.written_choice() || written_choice(a))
                            && a.options.iter().all(|b| {
                                !b.label.is_empty()
                                    && b.subjects.len() >= a.claim.len()
                                    && distinct(&b.subjects)
                                    && b.subjects.iter().all(subject)
                            })))
                    && a.coaward.as_ref().is_none_or(|target| {
                        target.pack().as_str() == "feats-srd"
                            && a.written_choice()
                            && coawards.insert(target)
                    })
                    && a.claim.iter().all(|i| claims.insert(i))
                    && a.paths.iter().all(|s| {
                        if s.contains('{') {
                            a.prompts.iter().any(|p| p.referenced_by(s))
                        } else {
                            s.starts_with("system.skills.") && s.ends_with(".rank")
                        }
                    })
                    && (!a.grant.is_empty() || !a.claim.is_empty() || !a.options.is_empty())
                    && a.picks <= 2
                    && lessons(&a.grant, a.picks, &a.claim)
                    && a.when.is_some() != a.test.is_empty()
                    && a.test.iter().all(subject)
                    && a.fallback.as_ref().is_none_or(|f| {
                        !f.condition.trim().is_empty()
                            && f.subjects
                                .as_ref()
                                .is_none_or(|v| distinct(v) && v.iter().all(subject))
                            && (!f.selected || f.when.is_none() && !a.claim.is_empty())
                            && matches!(f.picks, None | Some(1 | 2))
                            && lessons(&f.grant, f.picks.unwrap_or(1), &a.claim)
                    })
            })
    }
}
