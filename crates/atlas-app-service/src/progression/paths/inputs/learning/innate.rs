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
    let mut condition = None;
    let mut earlier = None;
    let mut receipt = None;
    let mut occurrence = None;
    let mut path = Question::new(OFFER, "Earlier spell choice", 1);
    path.bound_to = Some(selected.into());
    if prior.literal.is_some() {
        path.values
            .insert("decision".into(), "Named selection".into());
    }
    if !prior.receipts.is_empty() {
        path.values
            .insert("awards".into(), "Granted spells and alternatives".into());
    }
    for offer in &prior.offers {
        path.values
            .insert(offer_key(offer)?, source_notes(offer, None).join(" "));
    }
    let active = if path.values.len() > 1 {
        let selected = answer(answers, OFFER).filter(|id| path.values.contains_key(*id));
        out.push(path);
        let Some(id) = selected else { return Ok(()) };
        spell.bound_to = Some(id.into());
        id
    } else {
        path.values.keys().next().ok_or_else(invalid)?.as_str()
    };
    if active == "decision" {
        let (route, grant) = prior.literal.as_ref().ok_or_else(invalid)?;
        earlier = Some(Box::new(grant.clone()));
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
                condition = branch.first().map(|value| {
                    Box::new(ActivationCondition::Test(GuardTest::PriorSelection {
                        providers: vec![selected.into()],
                        flag: question.key.clone(),
                        value: value.clone(),
                    }))
                });
            }
            out.push(question);
        }
        spell.origin = Some(terms);
        spell.records(reader, &candidates)?;
    } else if active != "awards" {
        let Some(offer) = prior
            .offers
            .iter()
            .find(|o| offer_key(o).as_deref().ok() == Some(active))
        else {
            return Ok(());
        };
        let witness = offer.spell.as_ref().ok_or_else(invalid)?;
        let atlas_domain::Advancement::Spell(stage) = &witness.advancement else {
            return Err(invalid());
        };
        earlier = Some(Box::new(stage.clone()));
        condition = witness.condition.clone().map(Box::new);
        spell.records(reader, &offer.members)?;
        spell.origin = Some(source_notes(offer, member.as_ref()).join(" "));
    } else {
        spell.records(reader, &prior.receipts.keys().cloned().collect())?;
        if let Some(awards) = member.as_ref().and_then(|k| prior.receipts.get(k)) {
            // A second source for the same member is a distinct earlier
            // effect. Ask only when the member alone is ambiguous.
            let (_, (award, test)) = if awards.len() == 1 {
                awards.first_key_value().ok_or_else(invalid)?
            } else {
                let mut question = Question::new("innate-award", "Earlier grant", 1);
                question.bound_to = Some(steps::key((selected, &member))?);
                let mut chosen = None;
                for (i, (address, pair)) in awards.iter().enumerate() {
                    let id = steps::key((selected, address, pair))?;
                    let label = pair
                        .1
                        .as_ref()
                        .map(guard)
                        .transpose()?
                        .unwrap_or_else(|| "Granted spell".into());
                    if answer(answers, &question.key) == Some(id.as_str()) {
                        chosen = Some((address, pair));
                    }
                    question.values.insert(id, format!("{} · {label}", i + 1));
                }
                occurrence = Some(question);
                let Some(chosen) = chosen else {
                    out.push(spell);
                    out.extend(occurrence);
                    return Ok(());
                };
                chosen
            };
            receipt = Some(award.clone());
            spell.origin = test.as_ref().map(guard).transpose()?;
            condition = test.clone().map(Box::new);
        }
    }
    if let Some(member) = member.filter(|key| spell.values.contains_key(&key.to_string())) {
        spell.spell_input = Some(Box::new(ProgressionSpellInputView::AncestryInnate {
            source: RecordKey::parse(selected).map_err(|_| invalid())?,
            spell: member,
            offer: earlier,
            receipt,
            condition,
        }));
    }
    if !spell.values.is_empty() {
        out.push(spell);
        out.extend(occurrence);
    }
    Ok(())
}
