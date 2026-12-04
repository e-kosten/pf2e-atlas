use atlas_record::progression::STANDARD_SKILLS;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub(crate) enum PrerequisiteKind {
    Skill,
    Attribute,
    Casting,
    Companion,
}

pub(super) fn member_relation(kind: PrerequisiteKind, alias: &str) -> String {
    let projection = match kind {
        PrerequisiteKind::Skill => skill_projection(),
        PrerequisiteKind::Attribute => {
            "SELECT json_group_array(json_object(
                'attribute', json_extract(node, '$.attribute'),
                'minimum', json_extract(node, '$.minimum')
            ))
            FROM requirements WHERE json_extract(node, '$.kind')='attribute_minimum'"
        }
        PrerequisiteKind::Casting => {
            "SELECT json_group_array(json_object(
                'requirement', kind,
                'spell', json_extract(requirement, '$.record_key'),
                'access', json_extract(requirement, '$.access.kind'),
                'spell_slots', CASE
                    WHEN kind='spell_slots' THEN 1
                    WHEN kind='named_spell'
                        AND json_extract(requirement, '$.access.kind')='from_spell_slot' THEN 1
                    WHEN kind='qualified'
                        AND json_extract(requirement, '$.criterion.kind')='cast_rank'
                        AND json_extract(requirement, '$.criterion.from_slots')=1 THEN 1
                    ELSE 0
                END
            ))
            FROM (
                SELECT json_extract(node, '$.requirement') AS requirement,
                       json_extract(node, '$.requirement.kind') AS kind
                FROM requirements WHERE json_extract(node, '$.kind')='casting'
            )"
        }
        PrerequisiteKind::Companion => {
            "SELECT json_group_array(json_object('category', category))
            FROM (
                SELECT json_extract(node, '$.capability') AS category
                FROM requirements WHERE json_extract(node, '$.kind')='companion'
                UNION ALL
                SELECT CASE json_extract(node, '$.condition.requirement.companion')
                    WHEN 'animal' THEN 'animal_companion'
                    WHEN 'dragon_animal' THEN 'animal_companion'
                    WHEN 'construct' THEN 'construct_companion'
                    WHEN 'eidolon' THEN 'eidolon'
                    WHEN 'phantom_eidolon' THEN 'eidolon'
                    WHEN 'pet' THEN 'pet'
                END
                FROM requirements
                WHERE json_extract(node, '$.kind')='build_condition'
                    AND json_extract(node, '$.condition.kind')='qualified_companion'
                    AND json_extract(node, '$.condition.requirement.kind') IN ('has','count')
            )"
        }
    };
    // The outer json_each can reference the current root both in EXISTS and in
    // discovery's FROM list. Only stored prerequisite nodes provide members.
    format!(
        "json_each((
            WITH RECURSIVE requirements(node) AS (
                SELECT json_extract(clause.value, '$.expression')
                FROM record_progression p, json_each(p.requirements_json) clause
                WHERE p.record_id=r.record_id
                UNION ALL
                SELECT child.value
                FROM requirements, json_each(requirements.node, '$.children') child
                WHERE json_extract(requirements.node, '$.kind') IN ('all_of','any_of')
            )
            {projection}
        )) {alias} WHERE 1"
    )
}

fn skill_projection() -> &'static str {
    static PROJECTION: OnceLock<String> = OnceLock::new();
    PROJECTION.get_or_init(|| {
        let standard_skills = STANDARD_SKILLS
            .iter()
            .map(|name| format!("('{}')", name.to_ascii_lowercase()))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            ", standard_skills(skill) AS (VALUES {standard_skills}),
            proficiency(subject, skill, skill_group, rank) AS (
                SELECT json_extract(node, '$.subject.kind'),
                       lower(json_extract(node, '$.subject.name')),
                       json_extract(node, '$.subject.group'),
                       json_extract(node, '$.minimum')
                FROM requirements WHERE json_extract(node, '$.kind')='proficiency'
            )
            SELECT json_group_array(json_object('skill', skill, 'rank', rank))
            FROM (
                SELECT skill, rank FROM proficiency WHERE subject='skill'
                UNION ALL
                SELECT standard_skills.skill, rank FROM proficiency CROSS JOIN standard_skills
                WHERE subject='skill_group' AND skill_group='any_skill'
            )"
        )
    })
}
