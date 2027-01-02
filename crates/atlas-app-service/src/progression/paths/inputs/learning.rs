//! Local spell answers are scoped to the provider under exploration.
mod innate;
use super::*;
use atlas_domain::{CastingMode, SpellTradition};
use atlas_record::progression::SpellDependency;

pub(super) const TRADITION: &str = "eidolon-tradition";
const SCHOOL: &str = "chosen-sin";
const EARLIER_FEAT: &str = "earlier-innate-feat";
const INNATE_LIST: &str = "innate-tradition";
const PREVIOUS_LIST: &str = "previous-innate-tradition";
const MODE: &str = "spellcasting-mode";
const CLASS_LIST: &str = "class-tradition";
const ALTERNATE: &str = "alternate-tradition";
const CANTRIP: &str = "alternate-cantrip";

pub(super) fn answer<'a>(answers: &'a Answers, input: &str) -> Option<&'a str> {
    Some(answers.get(input)?.first()?.as_str())
}
pub(super) fn tradition_question(
    key: &str,
    label: &str,
    options: &[SpellTradition],
    except: Option<&str>,
) -> Question {
    let mut input = Question::new(key, label, 1);
    for t in options {
        if Some(t.as_str()) != except {
            input.values.insert(t.as_str().into(), format!("{t:?}"));
        }
    }
    input
}
pub(in crate::progression::paths) fn spell_answers(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
) -> AppServiceResult<Answers> {
    let Some(
        dependency @ (SpellDependency::SameAlternateTradition(_)
        | SpellDependency::InnateTradition { .. }),
    ) = reader.catalog.spell_dependency(owner)
    else {
        return Ok(eidolon::consumed(reader, owner, answers));
    };
    let selected: Answers = answers
        .iter()
        .filter(|(k, _)| {
            if matches!(dependency, SpellDependency::InnateTradition { .. }) {
                matches!(k.as_str(), EARLIER_FEAT | INNATE_LIST | PREVIOUS_LIST)
            } else {
                matches!(k.as_str(), MODE | CLASS_LIST | ALTERNATE | CANTRIP)
            }
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !selected.is_empty() {
        let mut available = Vec::new();
        questions(reader, dependency, &selected, &mut available)?;
        validate(&available, &selected)?;
    }
    Ok(selected)
}
pub(in crate::progression::paths) fn permits_spell(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
    spell: &atlas_domain::Advancement,
) -> bool {
    let atlas_domain::Advancement::Spell(stage) = spell else {
        return eidolon::binding(reader, answers).is_some_and(|b| b.permits(spell));
    };
    let Some(list) = stage.tradition.map(|t| t.as_str()) else {
        return true;
    };
    match reader.catalog.spell_dependency(owner) {
        Some(SpellDependency::InnateTradition { sources, .. }) => {
            return answer(answers, INNATE_LIST).is_none_or(|v| v == list)
                && answer(answers, PREVIOUS_LIST) != Some(list)
                && answer(answers, EARLIER_FEAT).is_none_or(|k| {
                    RecordKey::parse(k)
                        .ok()
                        .and_then(|key| sources.get(&key))
                        .is_some_and(|ts| ts.iter().any(|t| t.as_str() == list))
                });
        }
        Some(SpellDependency::SameAlternateTradition(_)) => {
            return answer(answers, ALTERNATE).is_none_or(|v| v == list)
                && answer(answers, CLASS_LIST) != Some(list);
        }
        _ => {}
    }
    eidolon::binding(reader, answers).is_some_and(|b| b.permits(spell))
}
pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    dependency: &SpellDependency,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    match dependency {
        SpellDependency::InnateTradition {
            sources,
            different_on_repeat,
        } => {
            if *different_on_repeat {
                let lists = sources.values().next().ok_or_else(invalid)?;
                out.push(tradition_question(
                    PREVIOUS_LIST,
                    "Tradition already taken (if repeating)",
                    lists,
                    None,
                ));
                out.push(tradition_question(
                    INNATE_LIST,
                    "Tradition for this selection",
                    lists,
                    answer(answers, PREVIOUS_LIST),
                ));
            } else {
                let mut earlier = Question::new(
                    EARLIER_FEAT,
                    "Earlier ancestry feat granting an innate spell",
                    1,
                );
                earlier.records(reader, &sources.keys().cloned().collect())?;
                out.push(earlier);
                if let Some(source) = answer(answers, EARLIER_FEAT)
                    && let Ok(key) = RecordKey::parse(source)
                    && let Some(lists) = sources.get(&key)
                    && lists.len() > 1
                {
                    let mut q = tradition_question(
                        INNATE_LIST,
                        "Earlier innate spell’s tradition",
                        lists,
                        None,
                    );
                    q.bound_to = Some(source.into());
                    out.push(q);
                }
            }
        }
        SpellDependency::TraditionChoice(options) => out.push(tradition_question(
            TRADITION,
            "Your eidolon’s tradition",
            options,
            None,
        )),
        SpellDependency::OtherTradition | SpellDependency::SameAlternateTradition(_) => {
            use SpellTradition::*;
            let traditions = [Arcane, Divine, Occult, Primal];
            let mut mode = Question::new(MODE, "Class spellcasting", 1);
            mode.values
                .insert("prepared".into(), "Prepared spells".into());
            mode.values
                .insert("repertoire".into(), "Spell repertoire".into());
            out.push(mode);
            out.push(tradition_question(
                CLASS_LIST,
                "Your class tradition",
                &traditions,
                None,
            ));
            if let Some(class) = answer(answers, CLASS_LIST) {
                out.push(tradition_question(
                    ALTERNATE,
                    "Other tradition",
                    &traditions,
                    Some(class),
                ));
                if let Some(selected) = answer(answers, ALTERNATE).filter(|t| *t != class)
                    && let Some(t) = traditions.into_iter().find(|t| t.as_str() == selected)
                {
                    let candidates = reader.tradition_cantrips(t)?;
                    if !candidates.is_empty() {
                        let mut spell = Question::new(CANTRIP, "Cantrip from that tradition", 1);
                        spell.bound_to = Some(selected.to_owned());
                        spell.records(reader, &candidates)?;
                        out.push(spell);
                    }
                }
            }
        }
        SpellDependency::ExcludeEarlier { source, spells } => {
            let mut prior = Question::new("focus-spell", "Earlier focus spell", 1);
            prior.bound_to = Some(source.to_string());
            prior.records(reader, &spells.iter().cloned().collect())?;
            out.push(prior);
        }
        SpellDependency::ChosenSchool { schools, .. } => {
            let mut choice = Question::new(SCHOOL, "Chosen sin", 1);
            choice.records(reader, &schools.iter().cloned().collect())?;
            out.push(choice);
        }
        SpellDependency::AncestryInnate => innate::questions(reader, answers, out)?,
        _ => {}
    }
    Ok(())
}

pub(super) fn restrict(
    owner: &RecordKey,
    dependency: &SpellDependency,
    answers: &Answers,
    result: &mut Resolution,
) {
    let selected_key = |name| RecordKey::parse(answer(answers, name)?).ok();
    let selected_tradition = |name| {
        use SpellTradition::*;
        [Arcane, Divine, Occult, Primal]
            .into_iter()
            .find(|t| answer(answers, name) == Some(t.as_str()))
    };
    match dependency {
        SpellDependency::InnateTradition {
            sources,
            different_on_repeat,
        } => {
            result.contributions.tradition = selected_tradition(INNATE_LIST).or_else(|| {
                let lists = if *different_on_repeat {
                    sources.values().next()?
                } else {
                    sources.get(&selected_key(EARLIER_FEAT)?)?
                };
                let mut eligible = lists
                    .iter()
                    .filter(|t| Some(t.as_str()) != answer(answers, PREVIOUS_LIST));
                let first = eligible.next()?;
                eligible.next().is_none().then_some(*first)
            });
        }
        SpellDependency::ExcludeEarlier { .. } => {
            if let Some(previous) = selected_key("focus-spell") {
                result.excluded.insert(previous.clone());
                result.contributions.exclude_spell(previous);
            }
        }
        SpellDependency::ChosenSchool { schools, inherited } => {
            if let Some(school) = answer(answers, SCHOOL).and_then(|s| RecordKey::parse(s).ok()) {
                for (spell, branches) in inherited {
                    if branches.iter().any(|b| schools.contains(b)) && !branches.contains(&school) {
                        result.excluded.insert(spell.clone());
                        result.contributions.exclude_spell(spell.clone());
                    }
                }
            }
        }
        SpellDependency::TraditionChoice(options) => {
            result.contributions.tradition = options
                .iter()
                .find(|t| answer(answers, TRADITION) == Some(t.as_str()))
                .copied();
        }
        SpellDependency::OtherTradition | SpellDependency::SameAlternateTradition(_) => {
            if matches!(dependency, SpellDependency::SameAlternateTradition(_)) {
                result.contributions.tradition = selected_tradition(ALTERNATE);
            }
            if let (Some(spell), Some(from), Some(cast_as)) = (
                selected_key(CANTRIP),
                selected_tradition(ALTERNATE),
                selected_tradition(CLASS_LIST),
            ) {
                result.contributions.spell_input =
                    Some(ProgressionSpellInputView::OtherTradition {
                        source: match dependency {
                            SpellDependency::SameAlternateTradition(source) => source.clone(),
                            _ => owner.clone(),
                        },
                        spell,
                        from,
                        cast_as,
                    });
            }
            result.contributions.mode = match answer(answers, MODE) {
                Some("prepared") => Some(CastingMode::Prepared),
                Some("repertoire") => Some(CastingMode::Repertoire),
                _ => None,
            };
        }
        _ => {}
    }
}
