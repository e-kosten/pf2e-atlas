//! Bind one reviewed prerequisite to the same facts and references as the shared grammar.
use super::{
    ClauseParser, Expression, Fragment, Operator,
    build_conditions::{leaf, referenced_leaf},
    normalize_title, proficiency_subject, rank_requirement,
};
use crate::progression::{
    BuildCondition as Condition, BuildFact, CompanionQualification, DivineRequirement,
    NamedSpellAccess, PrerequisiteEvidence, SelectionRequirement as Selection, SpellQualification,
    class_choice::Selector,
    mappings::{Access, Alias, Family, Operand, Stage},
};
use crate::progression::{EntryConditionExt, EntryTest};

impl ClauseParser<'_> {
    pub(super) fn alias(&self, name: &str) -> Option<&Alias> {
        self.declaration?.aliases.get(&normalize_title(name))
    }

    pub(super) fn bind(&self, c: Fragment<'_>, op: &Operand) -> Option<Expression> {
        self.bind_operand(c, op, false)
    }

    fn bind_operand(&self, c: Fragment<'_>, op: &Operand, listed: bool) -> Option<Expression> {
        use Operand::*;
        // Build validation ensures each cited fragment is unique in the exact clause.
        let part = |written: &str| {
            super::build_conditions::name_fragment(c, &written.to_ascii_lowercase())
        };
        Some(match op {
            All { of } | Any { of } => {
                let open_list = matches!(op, Any { .. })
                    && of.iter().any(|x| matches!(x, Text { .. }))
                    && of.iter().any(|x| matches!(x, Record { .. }));
                let children = of
                    .iter()
                    .map(|x| self.bind_operand(c, x, open_list))
                    .collect::<Option<Vec<_>>>()?;
                if matches!(op, All { .. }) {
                    Operator::And.group(children)
                } else {
                    // Without any surviving named entry, a list with an open remainder
                    // is better represented by the full source sentence.
                    if open_list
                        && children
                            .iter()
                            .all(|x| matches!(x, Expression::Test(EntryTest::Unresolved { .. })))
                    {
                        return None;
                    }
                    Operator::Or.group(children)
                }
            }
            Skill { skill, minimum } => rank_requirement(*minimum, proficiency_subject(skill)?),
            Text { parts } => Expression::Test(EntryTest::Unresolved {
                text: parts
                    .iter()
                    .map(|p| Some(part(p)?.text))
                    .collect::<Option<Vec<_>>>()?
                    .join(" "),
            }),
            Record {
                target,
                title,
                family,
                implicit,
            } => {
                let written = if *implicit { None } else { Some(part(title)?) };
                let found = if listed {
                    self.index.exact_title_key(title, target)
                } else {
                    self.index.unique_title(title, |t| &t.key == target)
                }
                .filter(|t| match family {
                    Family::Class => t.family == "class",
                    Family::Heritage => t.family == "heritage",
                    Family::SkillFeat => t.skill_feat,
                    Family::Feat => t.family == "feat",
                });
                let Some(candidate) = found else {
                    return Some(Expression::Test(EntryTest::Unresolved {
                        text: written.map_or(title.as_str(), |p| p.text).to_owned(),
                    }));
                };
                Expression::Test(EntryTest::Record {
                    record_key: target.clone(),
                    label: candidate.name.clone(),
                    evidence: PrerequisiteEvidence::qualified(target),
                    text_range: written.map(Fragment::range),
                })
            }
            Examples { candidates } => {
                let mut children: Vec<_> = candidates
                    .iter()
                    .filter_map(|item| {
                        let t = self.index.exact_title_key(&item.title, &item.target)?;
                        t.verified_example.then(|| {
                            Expression::Test(EntryTest::Record {
                                record_key: t.key.clone(),
                                label: t.name.clone(),
                                evidence: PrerequisiteEvidence::qualified(&t.key),
                                text_range: None,
                            })
                        })
                    })
                    .collect();
                if children.is_empty() {
                    return None;
                }
                children.push(self.unresolved());
                Operator::Or.group(children)
            }
            Named { phrase, target } => {
                let result = self.named_reference(part(phrase)?)?;
                if result.linked_record()?.0 != target {
                    return None;
                }
                result
            }
            Alias { phrase, at_start } => {
                let name = if *at_start {
                    c.sub(0, phrase.len())
                } else {
                    part(phrase)?
                };
                self.aliased_record(name, self.alias(name.text)?)
                    .unwrap_or_else(|| name.unresolved())
            }
            Companion { companion, phrase } => Expression::Test(EntryTest::Companion {
                capability: *companion,
                label: part(phrase)?.text.to_owned(),
            }),
            CompanionStage { companion, stage } => super::qualified_companions::has(
                *companion,
                Some(match stage {
                    Stage::Mature => CompanionQualification::Mature,
                    Stage::Advanced => CompanionQualification::Advanced,
                    Stage::Specialized => CompanionQualification::Specialized,
                }),
                c.text,
            ),
            ClassOption {
                select,
                target,
                title,
                phrase,
                operand,
            } => {
                let selector = Selector::Class(*select);
                let label = if let Some(o) = operand { part(o)? } else { c };
                let Some(found) = self
                    .index
                    .resolve_class_choice([&normalize_title(title)], selector)
                    .filter(|found| &found.key == target)
                else {
                    return Some(label.unresolved());
                };
                Self::selected_option(found, selector, part(phrase)?, label.text)
            }
            Tradition { select, tradition } => leaf(
                Condition::Selection(Selection::Tradition {
                    selector: *select,
                    any_of: vec![*tradition],
                }),
                c.text,
            ),
            Font { font, phrase } => leaf(
                Condition::Divine(DivineRequirement::HasFont { font: *font }),
                part(phrase)?.text,
            ),
            ItemChoice {
                choice,
                target,
                title,
            } => {
                let item = self
                    .index
                    .unique_title(title, |x| x.item_choices.contains(choice))?;
                if &item.key != target {
                    return None;
                }
                referenced_leaf(
                    Condition::Selection(Selection::ItemChoice {
                        source: item.key.clone(),
                        choice: *choice,
                    }),
                    &format!("{} choice from {}", c.text, title),
                    Some(c.range()),
                )
            }
            SameSkill {
                target,
                title,
                minimum,
                first_clause,
            } => {
                let (rank, subject) = super::proficiency_parts(first_clause)?;
                if rank != *minimum
                    || super::skill_groups::skill_group(subject)
                        != Some(crate::progression::SkillGroup::RecallKnowledge)
                {
                    return None;
                }
                let item = self.index.unique_title(title, |x| {
                    x.assurance_skill_choice && x.key.pack().as_str() == "feats-srd"
                })?;
                if &item.key != target {
                    return None;
                }
                referenced_leaf(
                    Condition::Fact(BuildFact::AssuranceInRecallKnowledgeSkill {
                        assurance: item.key.clone(),
                        minimum: *minimum,
                    }),
                    c.text,
                    Some(part(title)?.range()),
                )
            }
            Spell { phrase, access } => {
                let name = part(phrase)?;
                match access {
                    Access::Slot => self.resolved_spell(
                        c,
                        name,
                        None,
                        Some(NamedSpellAccess::FromSpellSlot),
                        Some(c.text.to_owned()),
                    )?,
                    Access::Focus => self
                        .resolved_spell(name, name, Some(SpellQualification::Focus), None, None)
                        .unwrap_or_else(|| name.unresolved()),
                }
            }
        })
    }
}
