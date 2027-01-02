//! A pool shortcut reuses the checked decision or selector that opened
//! it. Retain only answers consumed by that exact offer.
use super::*;
use atlas_search::{PoolOffer, PoolSource};

fn offer_input<'a>(
    reader: &'a ChoiceProjection<'_>,
    owner: &RecordKey,
    decision: &atlas_record::progression::decisions::Decision,
) -> Option<&'a str> {
    if decision.mode == Terms::Literal
        && decision.choice.is_none()
        && let Some(atlas_record::progression::SpellDependency::PriorSelection { flag, .. }) =
            reader.catalog.spell_dependency(owner)
    {
        return Some(flag);
    }
    inputs::local_key(owner, decision)
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::progression) struct Inputs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decision: Option<ChoiceScope>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    answers: Answers,
}
impl Inputs {
    pub(in crate::progression) fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub(in crate::progression) fn downstream(
        &self,
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
        page: &mut ProgressionAccessPageView,
        counts: bool,
    ) -> AppServiceResult<()> {
        if matches!(offer.source, PoolSource::Archetype)
            && let Some(step) = &self.decision
        {
            forward::Destinations::load(reader, step, &self.answers)?.options(
                reader,
                &mut page.entries,
                counts,
            )?;
        }
        Ok(())
    }
    pub(in crate::progression) fn from_offer(
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
        bound: Option<&ChoiceScope>,
    ) -> AppServiceResult<Option<Self>> {
        let mut result = Self::default();
        if let Some(spell) = &offer.spell {
            result.answers =
                inputs::learning::spell_answers(reader, &offer.provider, &reader.answers)?;
            if !result.answers.is_empty()
                && !inputs::learning::permits_spell(
                    reader,
                    &offer.provider,
                    &result.answers,
                    &spell.advancement,
                )
            {
                return Ok(None);
            }
        }
        if matches!(offer.source, PoolSource::Archetype)
            && let Some((origin, answers)) = forward::start(reader, &offer.provider)?
        {
            result.decision = Some(origin);
            result.answers = answers;
        }
        if let PoolSource::Decision(decision) = &offer.source {
            if let Some(scope) = bound
                && scope.choice == BuildChoice::Gate
                && scope.member.as_ref() == Some(&offer.provider)
            {
                result.decision = Some(scope.clone());
            }
            if let Some(key) = offer_input(reader, &offer.provider, decision)
                && let Some(answer) = reader.answers.get(key)
            {
                result.answers.insert(key.into(), answer.clone());
            }
        }
        Ok(Some(result))
    }

    pub(in crate::progression) fn spell_scope(
        &self,
        reader: &ChoiceProjection<'_>,
        owner: &RecordKey,
    ) -> AppServiceResult<Option<String>> {
        let answers = inputs::learning::spell_answers(reader, owner, &self.answers)?;
        if answers.is_empty() {
            return Ok(None);
        }
        Path {
            target: ProgressionSubject::Record {
                record_key: owner.to_string(),
            },
            base: None,
            origin: None,
            trace: Answers::new(),
            answers,
        }
        .encode()
    }

    pub(in crate::progression) fn members(
        &self,
        reader: &ChoiceProjection<'_>,
        offer: &PoolOffer,
    ) -> AppServiceResult<Option<BTreeSet<RecordKey>>> {
        if self.empty() {
            return Ok(None);
        }
        let owner = &offer.provider;
        if let Some(spell) = &offer.spell {
            if self.decision.is_some()
                || self.answers.values().any(|v| v.len() != 1)
                || inputs::learning::spell_answers(reader, owner, &self.answers)? != self.answers
                || !inputs::learning::permits_spell(
                    reader,
                    &offer.provider,
                    &self.answers,
                    &spell.advancement,
                )
            {
                return Err(invalid());
            }
            return Ok(None);
        }
        if let Some(step) = &self.decision
            && step.choice == BuildChoice::Gate
            && matches!(&offer.source,PoolSource::Decision(d) if d.choice.is_none())
        {
            if step.member.as_ref() != Some(owner) || !self.answers.is_empty() {
                return Err(invalid());
            }
            let projection = ChoiceProjection::focused(reader, Some(owner), false)?;
            super::super::facts::validate_choice(&projection, step)?;
            let selected = step.active(&projection.catalog)?;
            let ceiling =
                super::super::choices::totals::gate_level(&projection.catalog, Some(selected));
            return Ok(Some(
                offer
                    .members
                    .iter()
                    .filter(|k| {
                        ceiling.is_none_or(|n| projection.catalog.level(k).is_some_and(|v| v <= n))
                    })
                    .cloned()
                    .collect(),
            ));
        }
        let mut projection = ChoiceProjection::focused(reader, Some(owner), false)?;
        let mut path = Path {
            target: ProgressionSubject::Record {
                record_key: owner.to_string(),
            },
            base: None,
            origin: None,
            answers: self.answers.clone(),
            trace: Answers::new(),
        };
        resolve(&mut projection, &mut path, None, None)?;
        projection.answers = path.answers;
        if matches!(offer.source, PoolSource::Archetype) {
            let (expected, values) = forward::start(&projection, owner)?.ok_or_else(invalid)?;
            if self.decision.as_ref() != Some(&expected) || values != self.answers {
                return Err(invalid());
            }
            return Ok(None);
        }
        let PoolSource::Decision(decision) = &offer.source else {
            return Err(invalid());
        };
        let key = offer_input(&projection, owner, decision).ok_or_else(invalid)?;
        if self.decision.is_some() || self.answers.len() != 1 || !self.answers.contains_key(key) {
            return Err(invalid());
        }
        let route = projection
            .catalog
            .from_provider(owner)
            .find(|r| &r.decision == decision)
            .ok_or_else(invalid)?;
        Ok(Some(
            offer
                .members
                .intersection(&route.candidates)
                .cloned()
                .collect(),
        ))
    }
}
