//! A local rule reads only answers from its own record. Its ordinal and
//! admissible alternatives come from the checked decision declaration.
//! A possession predicate on an automatic award (Jalmeri's Qi Spells)
//! supplies no earlier selection slot. Skill Mastery has no checked link
//! from an increased skill to the skill feat domain. Keep their printed
//! conditions separate from the prior choices interpreted here.
use super::*;
use atlas_record::progression::decisions::Decision;
use atlas_search::BuildRoute;
use choices::qualifications::{self, HAG, MYSTERY, SPEAKER};

const GOBLIN: &str = "goblin-heritages";
const SURKI: &str = "surki-heritages";
const LINEAGE: &str = "nephilim-lineages";
const ELEMENTS: &str = "kinetic-elements";
const INSTINCT: &str = "dedication-instinct";
const MY_MYSTERY: &str = "own-mystery";
const MY_SPEAKER: &str = "centaur-speaker";
const MOTHER: &str = "mother-hag";
const MODIFICATIONS: &str = "earlier-modifications";
const BREAKTHROUGH: &str = "classfeatures:78HIjRbGoONMpF31";
const REVOLUTIONARY: &str = "classfeatures:tXbadIT3LzwuSR19";
const MANIFOLD: &str = "feats-srd:4osf0dNeZ19KBoTb";

pub(in crate::progression::paths) fn local_key(
    owner: &RecordKey,
    decision: &Decision,
) -> Option<&'static str> {
    if decision.choice.is_some() {
        return None;
    }
    match decision.mode {
        Terms::GoblinHeritage => Some(GOBLIN),
        Terms::Surki => Some(SURKI),
        Terms::Lineage => Some(LINEAGE),
        Terms::Multiclass => Some(CLASS),
        Terms::Kinetic => Some(ELEMENTS),
        Terms::InstinctAbility => Some(INSTINCT),
        Terms::Literal => match owner.to_string().as_str() {
            SPEAKER => Some(MY_SPEAKER),
            HAG => Some(MOTHER),
            MYSTERY => Some(MY_MYSTERY),
            BREAKTHROUGH | REVOLUTIONARY | MANIFOLD => Some(MODIFICATIONS),
            _ => None,
        },
        _ => None,
    }
}

pub(super) enum Restriction {
    Owned,
    Different(BTreeMap<RecordKey, String>),
    Requires(BTreeMap<RecordKey, BTreeSet<String>>),
    Only(String),
}
impl Restriction {
    fn permits(&self, key: &RecordKey, values: &BTreeSet<String>) -> bool {
        match self {
            Self::Owned => !values.contains(&key.to_string()),
            Self::Different(pairs) => pairs.get(key).is_none_or(|k| !values.contains(k)),
            Self::Requires(pairs) => pairs.get(key).is_none_or(|keys| !keys.is_disjoint(values)),
            Self::Only(value) => values.contains(value),
        }
    }
}

fn spell_rule(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
    input: &mut Question,
) -> AppServiceResult<Restriction> {
    let provider = route.provider.to_string();
    input.label = match provider.as_str() {
        SPEAKER => "Your speaker tradition",
        HAG => "Your mother’s hag type",
        MYSTERY => "Your mystery",
        _ => return Err(invalid()),
    }
    .into();
    let mut different = BTreeMap::new();
    let mut required = BTreeMap::new();
    let mut mysteries = BTreeSet::new();
    for key in &route.candidates {
        let Some(origin) = qualifications::spell_origin(&provider, &key.to_string()) else {
            // Common coven spells have no required hag type.
            continue;
        };
        if provider == MYSTERY {
            let mystery = RecordKey::parse(origin.answer).map_err(|_| invalid())?;
            if reader
                .catalog
                .members
                .get(&mystery)
                .is_some_and(|m| m.families.contains(&BuildChoice::Mystery))
            {
                mysteries.insert(mystery);
                different.insert(key.clone(), origin.answer.to_owned());
            }
        } else {
            input
                .values
                .insert(origin.answer.into(), origin.title.into());
            required.insert(key.clone(), BTreeSet::from([origin.answer.to_owned()]));
        }
    }
    if provider == MYSTERY {
        input.records(reader, &mysteries)?;
        Ok(Restriction::Different(different))
    } else {
        Ok(Restriction::Requires(required))
    }
}

fn modifications(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
    input: &mut Question,
) -> AppServiceResult<Restriction> {
    let owner = route.provider.to_string();
    input.label = "Modifications you already have".into();
    // Initial, breakthrough and Manifold Modifications are distinct slots.
    // Keep equipment predicates and positive prerequisites as qualifications.
    input.limit = match owner.as_str() {
        BREAKTHROUGH => 1,
        MANIFOLD => 2,
        REVOLUTIONARY => 3,
        _ => return Err(invalid()),
    };
    let mut prior = BTreeSet::new();
    for earlier in &reader.catalog.routes {
        let initial = reader
            .catalog
            .members
            .get(&earlier.provider)
            .is_some_and(|m| m.families.contains(&BuildChoice::Innovation))
            && matches!(earlier.decision.mode, Terms::Armor | Terms::Literal);
        let breakthrough = owner == REVOLUTIONARY
            && earlier.provider.to_string() == BREAKTHROUGH
            && earlier.decision.mode == Terms::Literal;
        if initial || breakthrough {
            prior.extend(route.candidates.intersection(&earlier.candidates).cloned());
        }
    }
    if owner == REVOLUTIONARY {
        // Speed Boosters has alternative predicates. Integrated Gauntlet
        // tests weapon usage, and Tangle Line has a *positive* condition.
        // None has an unconditional duplicate exclusion for this slot.
        prior.retain(|key| {
            !matches!(
                key.to_string().as_str(),
                "classfeatures:sTWY6PLqr1X7icgZ"
                    | "classfeatures:tPL4lrGLCB5XbgeV"
                    | "classfeatures:WxkZMlETXo165XnC"
            )
        });
    }
    input.records(reader, &prior)?;
    Ok(Restriction::Owned)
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
    let mut input = Question::new(key, "", "Unknown", 1);
    let restriction = match key {
        MY_MYSTERY | MY_SPEAKER | MOTHER => spell_rule(reader, route, &mut input)?,
        MODIFICATIONS => modifications(reader, route, &mut input)?,
        GOBLIN | SURKI | LINEAGE => {
            input.label = match key {
                GOBLIN => "Goblin heritages you already have",
                SURKI => "Surki heritages you already have",
                _ => "Nephilim lineage feats you already have",
            }
            .into();
            input.limit = candidates.len();
            input.records(reader, candidates)?;
            Restriction::Owned
        }
        CLASS => {
            input.label = "Your class".into();
            let pairs = reader.multiclass_classes(&reader.catalog, candidates)?;
            input.records(reader, &pairs.values().cloned().collect())?;
            Restriction::Different(
                pairs
                    .into_iter()
                    .map(|(k, class)| (k, class.to_string()))
                    .collect(),
            )
        }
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
    excluded: &mut BTreeSet<RecordKey>,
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
        excluded.insert(candidate.clone());
        false
    });
}
