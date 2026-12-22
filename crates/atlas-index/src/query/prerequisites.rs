//! Searchable facts on an individual checked prerequisite occurrence. The
//! requirement itself (including alternatives) stays on the owning clause.
use atlas_record::progression::{
    BuildCondition, CastingCriterion, CastingRequirement, CompanionKind, EntryCondition, EntryTest,
    NamedSpellAccess, ProficiencySubject, QualifiedCompanionRequirement, STANDARD_SKILLS,
    SkillGroup,
};
use serde_json::json;

#[derive(Debug, Clone, Copy)]
pub(crate) enum PrerequisiteKind {
    Skill,
    Attribute,
    Casting,
    Companion,
}

impl PrerequisiteKind {
    pub(super) fn family(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Attribute => "attribute",
            Self::Casting => "casting",
            Self::Companion => "companion",
        }
    }
}

pub(crate) fn prerequisite_members(leaf: &EntryCondition) -> Option<(&'static str, String)> {
    let (family, members) = match leaf {
        EntryCondition::Test(EntryTest::Proficiency { subject, minimum }) => {
            let skill = |name: &str| json!({"skill": name.to_ascii_lowercase(), "rank": minimum});
            let members = match subject {
                ProficiencySubject::Skill { name } => vec![skill(name)],
                ProficiencySubject::SkillGroup {
                    group: SkillGroup::AnySkill,
                } => STANDARD_SKILLS.iter().map(|name| skill(name)).collect(),
                _ => return None,
            };
            (PrerequisiteKind::Skill, members)
        }
        EntryCondition::Test(EntryTest::AttributeMinimum { attribute, minimum }) => (
            PrerequisiteKind::Attribute,
            vec![json!({"attribute": attribute, "minimum": minimum})],
        ),
        EntryCondition::Test(EntryTest::Casting { requirement, .. }) => {
            let slots = matches!(
                requirement,
                CastingRequirement::SpellSlots
                    | CastingRequirement::NamedSpell {
                        access: Some(NamedSpellAccess::FromSpellSlot),
                        ..
                    }
                    | CastingRequirement::Qualified {
                        criterion: CastingCriterion::CastRank {
                            from_slots: true,
                            ..
                        },
                        ..
                    }
            );
            // The tagged enum owns both the catalog spelling and optional
            // named spell fields. Omit absent operands from the projection.
            let fact = json!(requirement);
            let mut member = json!({"requirement": fact["kind"], "spell_slots": slots});
            if let Some(key) = fact.get("record_key") {
                member["spell"] = key.clone();
            }
            if let Some(access) = fact.get("access") {
                member["access"] = access["kind"].clone();
            }
            (PrerequisiteKind::Casting, vec![member])
        }
        EntryCondition::Test(EntryTest::Companion { capability, .. }) => (
            PrerequisiteKind::Companion,
            vec![json!({"category": capability})],
        ),
        EntryCondition::Test(EntryTest::BuildCondition {
            condition:
                BuildCondition::QualifiedCompanion(
                    QualifiedCompanionRequirement::Has { companion, .. }
                    | QualifiedCompanionRequirement::Count { companion, .. },
                ),
            ..
        }) => {
            let category = match companion {
                CompanionKind::Animal | CompanionKind::DragonAnimal => "animal_companion",
                CompanionKind::Construct => "construct_companion",
                CompanionKind::Eidolon | CompanionKind::PhantomEidolon => "eidolon",
                CompanionKind::Pet => "pet",
                // Preserve a real member with an unknown category.
                CompanionKind::United => {
                    return Some((PrerequisiteKind::Companion.family(), "[{}]".into()));
                }
            };
            (
                PrerequisiteKind::Companion,
                vec![json!({"category": category})],
            )
        }
        _ => return None,
    };
    Some((
        family.family(),
        serde_json::Value::Array(members).to_string(),
    ))
}
