//! A whole-skill declaration can define a specific Lore progression. Its label
//! and subject can differ from the provider's name (Elven Lore grants Elf Lore).
use super::*;
use ProficiencyRank::*;
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaMode as Mode;

fn lore(slug: &str) -> Option<ProficiencySubject> {
    let qualifier = slug.strip_suffix("-lore")?;
    let words = qualifier
        .split('-')
        .map(|s| {
            if !s.bytes().all(|b| b.is_ascii_lowercase()) {
                return None;
            }
            let mut chars = s.chars();
            Some(format!(
                "{}{}",
                chars.next()?.to_ascii_uppercase(),
                chars.as_str()
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let subject = super::super::parse::proficiency_subject(&format!("{} Lore", words.join(" ")))?;
    matches!(subject, ProficiencySubject::Lore { .. }).then_some(subject)
}

const SCHEDULE: &str = "match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)";

fn legendary_guard(formula: &str) -> Option<OutcomeCondition> {
    // The only admitted clauses set Expert when another named skill reaches Legendary.
    let mut clauses = formula.strip_prefix("match(")?.strip_suffix("1)")?;
    let mut guards = vec![];
    while !clauses.is_empty() {
        let (skill, remaining) = clauses
            .strip_prefix("when(gte(@actor.system.skills.")?
            .split_once(".rank, 4), 2),")?;
        let ProficiencySubject::Skill { name } = named_skill(skill)? else {
            return None;
        };
        guards.push(OutcomeCondition::Rank {
            skill: name,
            comparison: GrantComparison::AtLeast,
            rank: Some(Legendary),
        });
        clauses = remaining;
    }
    match guards.len() {
        0 => None,
        1 => guards.pop(),
        _ => Some(OutcomeCondition::Any(guards)),
    }
}

impl Context<'_> {
    pub(super) fn lore(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
    ) -> Option<Vec<ProficiencyOutcome>> {
        if !super::super::subjects::supported_rank_change(rule, Mode::Override)
            || !matches!(rule.predicate, SourcePresence::Missing)
        {
            return None;
        }
        let JSONValue::Object(SourceValue::Object(object)) = rule.value.as_value()? else {
            return None;
        };
        let SourceValue::String(rank) = member(object, "rank")? else {
            return None;
        };
        let path = rule.path.as_value()?.strip_prefix("system.skills.")?;
        let field = format!("/system/rules/{index}");
        let mut base = vec![];
        if let Some(subject) = lore(path) {
            base.push(ProficiencyOutcome::fixed(field, subject, Trained));
        } else {
            let flag = path
                .strip_prefix("{item|flags.system.rulesSelections.")?
                .strip_suffix(".lore}")?;
            let (producer, prompt) = self.prompt(index, flag)?;
            let Choices::Array(entries) = prompt.choices.as_value()? else {
                return None;
            };
            for (i, entry) in entries.iter().enumerate() {
                let Value::Object(SourceValue::Object(values)) = entry.value.as_value()? else {
                    return None;
                };
                let SourceValue::String(slug) = member(values, "lore")? else {
                    return None;
                };
                let mut row = ProficiencyOutcome::fixed(field.clone(), lore(slug)?, Trained);
                self.bind(&mut row, producer, i, prompt, entry)?;
                base.push(row);
            }
        }
        let mut rows = Vec::new();
        for row in base {
            rows.push(row.clone());
            if rank == SCHEDULE {
                for (level, rank) in [(3, Expert), (7, Master), (15, Legendary)] {
                    rows.push(ProficiencyOutcome {
                        level: Some(level),
                        rank,
                        ..row.clone()
                    });
                }
            } else {
                rows.push(ProficiencyOutcome {
                    rank: Expert,
                    activation: Some(legendary_guard(rank)?),
                    ..row
                });
            }
        }
        Some(rows)
    }
}
