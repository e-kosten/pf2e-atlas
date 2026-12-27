use super::{Review, Rule, STANDARD_SKILLS};
use atlas_domain::{ProficiencyRank::*, RecordKey, SkillGroup};

fn distinct<T: PartialEq>(values: &[T]) -> bool {
    !values.is_empty()
        && values
            .iter()
            .enumerate()
            .all(|(i, v)| !values[..i].contains(v))
}

impl super::types::lore::Binding {
    pub(crate) fn valid(&self, owner: &RecordKey) -> bool {
        use super::types::lore::Source;
        let bg = owner.pack().as_str() == "backgrounds";
        if let Some(review) = &self.restricted {
            return owner.pack().as_str() == "feats-srd"
                && self.inherit.is_none()
                && self.alternative.is_none()
                && super::is_named_lore(&review.name)
                && review.clause.contains(&review.name)
                && review.clause.ends_with('.');
        }
        if let Some(a) = &self.alternative
            && (!bg
                || a.restriction.trim().is_empty()
                || !super::is_named_lore(&a.name)
                || !a.clause.contains(&a.name)
                || !a.clause.contains(&a.restriction)
                || !a.clause.ends_with('.'))
        {
            return false;
        }
        let Some(b) = &self.inherit else {
            return self.alternative.is_some();
        };
        matches!(
            owner.pack().as_str(),
            "backgrounds" | "feats-srd" | "heritages"
        ) && b.clause.matches("Additional Lore").count() == 1
            && b.clause.ends_with(['.', ';'])
            && b.topics.len() <= 2
            && (b.topics.is_empty() || distinct(&b.topics))
            && b.topics
                .iter()
                .all(|n| super::is_named_lore(n) && b.clause.contains(n))
            && (!b.either || b.topics.len() == 2 && b.via == Source::Schedule)
            && b.extra.as_ref().is_none_or(|s| {
                !b.topics.is_empty()
                    && !b.either
                    && !s.when.trim().is_empty()
                    && !s.recipient.trim().is_empty()
                    && !s.object.trim().is_empty()
                    && [&s.when, &s.recipient, &s.object]
                        .iter()
                        .all(|s| !s.contains(['.', ';', ',']))
            })
            && match b.via {
                Source::Background => bg && b.topics.len() == 1 && self.alternative.is_none(),
                Source::Schedule => !bg && !b.topics.is_empty(),
                _ => true,
            }
    }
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
                training,
            } => {
                use super::types::{ArmorTrainingSource, ArmorTrigger};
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
                    && match training {
                        ArmorTrainingSource::Separate { clause } => {
                            nonempty(clause) && clause != &self.clause
                        }
                        _ => true,
                    }
                    && match trigger {
                        ArmorTrigger::ClassFeature { class } => {
                            class.as_deref().is_none_or(nonempty)
                        }
                        ArmorTrigger::PriorRank => matches!(training, ArmorTrainingSource::None),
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
            Rule::LoreIncreases { title, repeat } => {
                title == "Additional Lore"
                    && nonempty(repeat)
                    && owner.pack().as_str() == "feats-srd"
            }
            Rule::NamedLore { name, replaces } => {
                super::is_named_lore(name)
                    && self.clause.contains(name)
                    && replaces.ends_with(" Lore")
                    && replaces != name
                    && !self.clause.contains(replaces)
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
        use super::types::{AwardKey, LessonRank::TrainedOrExpert, prompt_flag};
        let mut keys = std::collections::BTreeSet::new();
        let mut claims = std::collections::BTreeSet::new();
        if self.independent.iter().enumerate().any(|(i, choice)| {
            choice.flag.trim().is_empty()
                || choice.requires >= choice.rank
                || self.independent[..i].iter().any(|c| c.flag == choice.flag)
                || self.award.iter().any(|a| a.prompts.contains(&choice.flag))
        }) {
            return false;
        }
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
        let lessons = |rows: &[super::types::Lesson], picks: u8, claims: usize| {
            rows.iter().all(|row| {
                distinct(&row.subjects)
                    && (row.rank != TrainedOrExpert
                        || (row.active.is_none()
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
                            && stage.rank.value() > row.rank.base().value()
                    })
                    && row.subjects.iter().all(subject)
                    && row.level.is_none_or(|n| (1..=20).contains(&n))
                    && row
                        .position
                        .is_none_or(|n| picks == 2 && (1..=2).contains(&n))
                    && row.source.is_none_or(|i| i < claims)
                    && row.different.as_ref().is_none_or(|i| {
                        row.requires.is_some()
                            && row.also_trained.is_none()
                            && row.prompt.as_ref().is_some_and(|p| p != i)
                    })
                    && row.clause.as_ref().is_none_or(|s| !s.trim().is_empty())
                    && row.restrictions.iter().all(|s| !s.trim().is_empty())
                    && row.active.is_some() == row.comparison.is_some()
                    && (!row.structured || row.source.is_some() && row.clause.is_none())
                    && row.also_trained.as_ref().is_none_or(|s| {
                        subject(s)
                            && (row.requires.is_some()
                                || row.rank == TrainedOrExpert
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
                    && match &a.key {
                        AwardKey::Description(key) => {
                            !key.trim().is_empty() && !key.starts_with('/')
                        }
                        AwardKey::Producer { prompt } => {
                            a.prompts.contains(prompt) && a.coaward.is_none()
                        }
                    }
                    && a.restriction
                        .as_ref()
                        .is_none_or(|r| !a.options.is_empty() && !r.trim().is_empty())
                    && keys.insert(&a.key)
                    && !a.clause.trim().is_empty()
                    && (a.prompts.is_empty() || distinct(&a.prompts))
                    && a.prompts.iter().all(|p| {
                        !p.is_empty()
                            && (a.claim.iter().any(|c| prompt_flag(c.path()) == Some(p))
                                || a.grant.iter().any(|r| r.prompt.as_ref() == Some(p)))
                    })
                    && a.grant
                        .iter()
                        .chain(a.fallback.iter().flat_map(|f| &f.grant))
                        .all(|t| {
                            [&t.prompt, &t.different]
                                .into_iter()
                                .flatten()
                                .all(|flag| a.prompts.contains(flag))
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
                    && a.conflict.as_ref().is_none_or(|c| {
                        STANDARD_SKILLS.contains(&c.skill.as_str())
                            && c.clause.contains(&c.skill)
                            && a.clause.contains(&c.clause)
                            && a.grant.iter().any(|lesson| {
                                lesson.selection == Some(atlas_domain::OutcomeSelection::Named)
                                    && lesson.subjects.len() > 1
                                    && lesson.subjects.contains(&c.skill)
                                    && lesson.subjects.iter().all(|name| c.clause.contains(name))
                            })
                    })
                    && a.claim.iter().all(|c| claims.insert(c.path()))
                    && a.claim.iter().map(|c| c.path()).all(|s| {
                        if s.contains('{') {
                            prompt_flag(s).is_some_and(|flag| a.prompts.iter().any(|p| p == flag))
                        } else {
                            s.starts_with("system.skills.") && s.ends_with(".rank")
                        }
                    })
                    && (!a.grant.is_empty() || !a.claim.is_empty() || !a.options.is_empty())
                    && a.picks <= 2
                    && lessons(&a.grant, a.picks, a.claim.len())
                    && a.when.is_some() != a.test.is_empty()
                    && a.test.iter().all(subject)
                    && a.fallback.as_ref().is_none_or(|f| {
                        !f.condition.trim().is_empty()
                            && f.subjects
                                .as_ref()
                                .is_none_or(|v| distinct(v) && v.iter().all(subject))
                            && (!f.selected || f.when.is_none() && !a.claim.is_empty())
                            && matches!(f.picks, None | Some(1 | 2))
                            && lessons(&f.grant, f.picks.unwrap_or(1), a.claim.len())
                    })
            })
    }
}
