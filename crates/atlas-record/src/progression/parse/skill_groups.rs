use super::super::{DistinctSkillSet, SkillGroup, TraditionSkillSource};
use super::{
    ClauseParser, Expression, Fragment, Operator, ProficiencySubject, core_skill_subject,
    normalize_title, proficiency_parts, rank_requirement,
};
use crate::progression::EntryTest;

pub(super) fn skill_group(text: &str) -> Option<SkillGroup> {
    Some(match normalize_title(text).as_str() {
        "at least one skill" => SkillGroup::AnySkill,
        "lore" | "any lore skill" | "a lore skill" => SkillGroup::AnyLore,
        "lore about a specific terrain" => SkillGroup::TerrainLore,
        "a recall knowledge skill"
        | "a skill used to recall knowledge"
        | "a skill with the recall knowledge action" => SkillGroup::RecallKnowledge,
        "at least one skill to decipher writing" | "a decipher writing skill" => {
            SkillGroup::DecipherWriting
        }
        _ => return None,
    })
}

impl ClauseParser<'_> {
    pub(super) fn grouped_skill_clause(
        &self,
        fragment: Fragment<'_>,
        group: Option<&(Operator, Vec<Fragment<'_>>)>,
    ) -> Option<Expression> {
        let text = normalize_title(fragment.text);
        let (minimum, subject) = proficiency_parts(&text)?;
        let pair = subject.split_once(" and ");
        let expression = if let Some((first, second)) = pair {
            let (other_minimum, other_subject) = proficiency_parts(second)?;
            let skills = match (first, other_subject) {
                ("either arcana or nature", "the other") => DistinctSkillSet::ArcanaOrNature,
                (
                    "at least one of arcana, nature, occultism, or religion",
                    "at least one other",
                ) => DistinctSkillSet::MagicalTraditions,
                _ => return None,
            };
            Expression::Test(EntryTest::DistinctSkillProficiencies {
                skills,
                minimums: [minimum, other_minimum],
            })
        } else if subject == "crafting, performance, or a lore skill" {
            Operator::Or.group(vec![
                rank_requirement(minimum, core_skill_subject("crafting")?),
                rank_requirement(minimum, core_skill_subject("performance")?),
                rank_requirement(
                    minimum,
                    ProficiencySubject::SkillGroup {
                        group: SkillGroup::AnyLore,
                    },
                ),
            ])
        } else {
            let source = match (self.owner_archetype?, subject) {
                ("bloodrager", "arcana or religion, depending on your chosen tradition") => {
                    TraditionSkillSource::BloodragerTradition
                }
                (
                    "sorcerer",
                    "arcana, nature, occultism, or religion, depending on bloodline"
                    | "arcana, nature, occultism, or religion depending on bloodline",
                ) => TraditionSkillSource::SorcererBloodline,
                ("summoner", "the skill associated with your eidolon's tradition") => {
                    TraditionSkillSource::SummonerEidolon
                }
                ("witch", "the skill associated with your patron's tradition") => {
                    TraditionSkillSource::WitchPatron
                }
                _ => return None,
            };
            rank_requirement(minimum, ProficiencySubject::TraditionSkill { source })
        };

        // A reviewed mapping reserves a phrase even if its destination is absent.
        let mapped = |text: &str| self.index.mappings.contains_key(text);
        if self.has_reviewed_mapping(fragment)
            || group
                .is_some_and(|(_, parts)| parts.iter().any(|part| self.has_reviewed_mapping(*part)))
            || pair.is_some_and(|(_, second)| mapped(second))
            || text
                .split_once(" and ")
                .is_some_and(|(first, _)| mapped(first))
        {
            return Some(self.unresolved());
        }
        Some(expression)
    }
}
