//! A local rule reads only answers from its own record. Its ordinal and
//! admissible alternatives come from the checked decision declaration.
//! A possession predicate on an automatic award (Jalmeri's Qi Spells)
//! supplies no earlier selection slot. Skill Mastery has no checked link
//! from an increased skill to the skill feat domain. Keep their printed
//! conditions separate from the prior choices interpreted here.
use super::*;
use atlas_record::progression::decisions::{Decision, HAG, SPEAKER, spell_condition};
use atlas_search::BuildRoute;
use choices::qualifications::spell_origin;

const ELEMENTS: &str = "kinetic-elements";
const INSTINCT: &str = "dedication-instinct";
const MY_SPEAKER: &str = "centaur-speaker";
const MOTHER: &str = "mother-hag";
pub(in crate::progression::paths) fn local_key(
    owner: &RecordKey,
    decision: &Decision,
) -> Option<&'static str> {
    if decision.choice.is_some() {
        return None;
    }
    match decision.mode {
        Terms::Kinetic => Some(ELEMENTS),
        Terms::InstinctAbility => Some(INSTINCT),
        Terms::Literal => match owner.to_string().as_str() {
            SPEAKER => Some(MY_SPEAKER),
            HAG => Some(MOTHER),
            _ => None,
        },
        _ => None,
    }
}

pub(super) enum Restriction {
    Spells(BTreeMap<RecordKey, Option<&'static str>>),
    Requires(BTreeMap<RecordKey, BTreeSet<String>>),
    Only(String),
}
impl Restriction {
    pub(super) fn permits(&self, key: &RecordKey, values: &BTreeSet<String>) -> bool {
        match self {
            Self::Spells(spells) => spells
                .get(key)
                .is_some_and(|answer| answer.is_none_or(|k| values.contains(k))),
            Self::Requires(pairs) => pairs.get(key).is_none_or(|keys| !keys.is_disjoint(values)),
            Self::Only(value) => values.contains(value),
        }
    }
}

fn spell_rule(route: &BuildRoute, input: &mut Question) -> AppServiceResult<Restriction> {
    let provider = route.provider.to_string();
    input.label = match provider.as_str() {
        SPEAKER => "Your speaker tradition",
        HAG => "Your mother’s hag type",
        _ => return Err(invalid()),
    }
    .into();
    let mut spells = BTreeMap::new();
    for key in &route.candidates {
        let rule = spell_condition(&route.provider, &route.decision, key).ok_or_else(invalid)?;
        let answer = spell_origin(rule).map(|origin| {
            input
                .values
                .insert(origin.answer.into(), origin.title.into());
            origin.answer
        });
        spells.insert(key.clone(), answer);
    }
    Ok(Restriction::Spells(spells))
}

pub(super) fn question(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
) -> AppServiceResult<Option<Question>> {
    let Some(key) = local_key(&route.provider, &route.decision) else {
        return Ok(None);
    };
    let candidates = &route.candidates;
    if candidates.is_empty() {
        return Ok(None);
    }
    let mut input = Question::new(key, "", 1);
    let restriction = match key {
        MY_SPEAKER | MOTHER => spell_rule(route, &mut input)?,
        ELEMENTS => {
            // Through the Gate admits every non-impulse plus the impulses
            // of either dedication element. Its level 1–2 domain excludes
            // composite impulses already. Never infer an element from a name.
            input.label = "Your kinetic elements".into();
            input.limit = 2;
            let mut elements = BTreeSet::new();
            let mut required = BTreeMap::<RecordKey, BTreeSet<String>>::new();
            for gate in reader.catalog.routes.iter().filter(|r| {
                matches!(
                    r.decision.mode,
                    Terms::AirImpulse
                        | Terms::EarthImpulse
                        | Terms::FireImpulse
                        | Terms::MetalImpulse
                        | Terms::WaterImpulse
                        | Terms::WoodImpulse
                ) && reader
                    .catalog
                    .members
                    .get(&r.provider)
                    .is_some_and(|m| m.families.contains(&BuildChoice::Gate))
            }) {
                elements.insert(gate.provider.clone());
                for key in gate.candidates.intersection(candidates) {
                    required
                        .entry(key.clone())
                        .or_default()
                        .insert(gate.provider.to_string());
                }
            }
            input.records(reader, &elements)?;
            Restriction::Requires(required)
        }
        INSTINCT => {
            input.label = "Instinct at Barbarian Dedication".into();
            let instincts = reader
                .catalog
                .routes
                .iter()
                .filter(|r| {
                    r.decision.choice == Some(BuildChoice::Instinct)
                        && r.decision.mode == Terms::Reduced
                })
                .flat_map(|r| r.candidates.iter().cloned())
                .collect::<BTreeSet<_>>();
            let mut fury = instincts.iter().filter(|k| {
                reader
                    .catalog
                    .from_provider(k)
                    .any(|r| r.decision.mode == Terms::Fury)
            });
            let (Some(first), None) = (fury.next(), fury.next()) else {
                return Ok(None);
            };
            input.records(reader, &instincts)?;
            Restriction::Only(first.to_string())
        }
        _ => return Err(invalid()),
    };
    input.restriction = Some(restriction);
    Ok((!input.values.is_empty()).then_some(input))
}

pub(super) fn restrict(
    route: &mut BuildRoute,
    questions: &[Question],
    answers: &Answers,
    result: &mut Resolution,
) {
    let Some(name) = local_key(&route.provider, &route.decision) else {
        return;
    };
    let Some(values) = answers.get(name) else {
        return;
    };
    let Some(rule) = questions
        .iter()
        .find(|q| q.key == name)
        .and_then(|q| q.restriction.as_ref())
    else {
        return;
    };
    route.candidates.retain(|candidate| {
        if rule.permits(candidate, values) {
            return true;
        }
        result.excluded.insert(candidate.clone());
        if matches!(rule, Restriction::Spells(_)) {
            result.contributions.exclude_spell(candidate.clone());
        }
        false
    });
}
