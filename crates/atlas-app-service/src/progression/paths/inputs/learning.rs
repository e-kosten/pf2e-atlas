//! Local spell answers are scoped to the provider under exploration.
mod innate;
use super::*;
use atlas_domain::{CastingMode, SpellTradition};
use atlas_record::progression::SpellDependency;

pub(super) const TRADITION: &str = "eidolon-tradition";
const SCHOOL: &str = "chosen-sin";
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
pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    dependency: SpellDependency,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    match dependency {
        SpellDependency::TraditionChoice(options) => out.push(tradition_question(
            TRADITION,
            "Your eidolon’s tradition",
            options,
            None,
        )),
        SpellDependency::OtherTradition => {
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
    dependency: SpellDependency,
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
        SpellDependency::AncestryInnate => innate::bind(answers, result),
        SpellDependency::OtherTradition => {
            if let (Some(spell), Some(from), Some(cast_as)) = (
                selected_key(CANTRIP),
                selected_tradition(ALTERNATE),
                selected_tradition(CLASS_LIST),
            ) {
                result.contributions.spell_input =
                    Some(ProgressionSpellInputView::OtherTradition {
                        source: owner.clone(),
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
