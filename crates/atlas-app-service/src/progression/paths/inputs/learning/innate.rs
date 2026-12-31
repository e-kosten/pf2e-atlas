//! Bind a spell from an earlier ancestry grant to its original decision or
//! list selection. Overlapping lists can have different prerequisites.
use super::*;
use crate::progression::{collections::spells::source_notes, qualification, steps};
use atlas_domain::{ActivationCondition, CapabilityGuard, GuardTest};
use atlas_search::PoolOffer;

const SOURCE: &str = "innate-source";
const OFFER: &str = "innate-offer";
const SPELL: &str = "innate-spell";

fn guard(condition: &ActivationCondition) -> AppServiceResult<String> {
    if let ActivationCondition::Test(GuardTest::Capability {
        test: CapabilityGuard::Restriction { text },
    }) = condition
    {
        return Ok(text.clone());
    }
    qualification::outcome_guard(condition)
        .map(|label| format!("Requires that {label}."))
        .ok_or_else(invalid)
}

fn offer_key(offer: &PoolOffer) -> AppServiceResult<String> {
    let witness = offer.spell.as_ref().ok_or_else(invalid)?;
    steps::key((
        &offer.provider,
        offer.source.identity(),
        &witness.condition,
        &witness.advancement,
    ))
}

pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    let sources = reader.innate_sources()?;
    if sources.is_empty() {
        return Ok(());
    }
    let mut source = Question::new(SOURCE, "Heritage or ancestry feat", 1);
    source.records(reader, &sources.keys().cloned().collect())?;
    out.push(source);
    let Some(selected) = answer(answers, SOURCE) else {
        return Ok(());
    };
    let Some(prior) = RecordKey::parse(selected)
        .ok()
        .and_then(|key| sources.get(&key))
    else {
        return Ok(());
    };

    let mut spell = Question::new(SPELL, "Innate spell from this source", 1);
    spell.bound_to = Some(selected.into());
    let member = answer(answers, SPELL).and_then(|k| RecordKey::parse(k).ok());
    if let Some((route, grant)) = &prior.literal {
        let mut terms = grant.written.clone();
        let mut candidates = route.candidates.clone();
        if let Some(mut question) = local::question(reader, route)? {
            question.bound_to = Some(selected.into());
            let none = BTreeSet::new();
            let branch = answers.get(&question.key).unwrap_or(&none);
            let rule = question.restriction.as_ref().ok_or_else(invalid)?;
            candidates.retain(|candidate| rule.permits(candidate, branch));
            if let Some(name) = branch.first().and_then(|k| question.values.get(k)) {
                terms.push_str(&format!(" {} · {name}", question.label));
            }
            out.push(question);
        }
        spell.origin = Some(terms);
        spell.records(reader, &candidates)?;
    } else if !prior.offers.is_empty() {
        let offer = if let [only] = prior.offers.as_slice() {
            only
        } else {
            let mut choice = Question::new(OFFER, "Earlier spell choice", 1);
            choice.bound_to = Some(selected.into());
            let mut active = None;
            for offer in &prior.offers {
                let id = offer_key(offer)?;
                if answer(answers, OFFER) == Some(&id) {
                    spell.bound_to = Some(id.clone());
                    active = Some(offer);
                }
                choice
                    .values
                    .insert(id, source_notes(offer, None).join(" "));
            }
            out.push(choice);
            let Some(active) = active else {
                return Ok(());
            };
            active
        };
        spell.records(reader, &offer.members)?;
        spell.origin = Some(source_notes(offer, member.as_ref()).join(" "));
    } else {
        spell.records(reader, &prior.receipts.keys().cloned().collect())?;
        if let Some(Some(condition)) = member.as_ref().and_then(|k| prior.receipts.get(k)) {
            spell.origin = Some(guard(condition)?);
        }
    }
    if !spell.values.is_empty() {
        out.push(spell);
    }
    Ok(())
}

pub(super) fn bind(answers: &Answers, result: &mut Resolution) {
    let selected_key = |name| RecordKey::parse(answer(answers, name)?).ok();
    if let (Some(source), Some(spell)) = (selected_key(SOURCE), selected_key(SPELL)) {
        result.contributions.spell_input =
            Some(ProgressionSpellInputView::AncestryInnate { source, spell });
        result.contributions.prior_spell_terms = result
            .controls
            .iter()
            .find(|input| input.key == SPELL)
            .and_then(|input| input.origin.clone());
    }
}
