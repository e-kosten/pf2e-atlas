//! A pool shortcut reuses the checked decision or selector that opened
//! it. Retain only answers consumed by that exact offer.
use super::*;
use atlas_search::{PoolOffer, PoolSource};

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::progression) struct Inputs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<ChoiceScope>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::progression) answers: Answers,
}
fn daily(offer: &PoolOffer) -> Option<u8> {
    if let PoolSource::Selector { mechanism, .. } = &offer.source
        && let AccessMechanism::Selectable {
            selection: AccessSelection::DailyFighterFeat { pick, .. },
            ..
        } = **mechanism
    {
        return Some(pick);
    }
    None
}
impl Inputs {
    pub(in crate::progression) fn trace(
        arrival: &slots::Arrival,
        offer: &PoolOffer,
    ) -> Option<Self> {
        (arrival.provider == offer.provider && daily(offer) == Some(arrival.pick)).then(|| Self {
            decision: None,
            answers: arrival.previous(),
        })
    }
    pub(in crate::progression) fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub(in crate::progression) fn first(&self) -> Option<&String> {
        self.answers.get(slots::FIRST)?.first()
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
        if matches!(offer.source, PoolSource::Archetype)
            && let Some((origin, answers)) = forward::start(reader, &offer.provider)?
        {
            result.decision = Some(origin);
            result.answers = answers;
        }
        let mut carry = |key: &str| {
            if let Some(answer) = reader.answers.get(key) {
                result.answers.insert(key.into(), answer.clone());
            }
        };
        if let Some(slot) = daily(offer) {
            if reader.answers.contains_key(slots::FIRST) && slot == 1 {
                return Ok(None);
            }
            carry(slots::FIRST);
        }
        if let PoolSource::Decision(decision) = &offer.source {
            if let Some(scope) = bound
                && (decision.choice == Some(scope.choice)
                    && scope.provider.as_ref() == Some(&offer.provider)
                    || (scope.choice == BuildChoice::Gate
                        && decision.choice.is_none()
                        && scope.member.as_ref() == Some(&offer.provider)))
                && (scope.fact.is_some() || scope.prior.is_some() || scope.member.is_some())
            {
                result.decision = Some(scope.clone());
            }
            if let Some(choice) = decision.choice
                && let Some((key, _, _)) = inputs::previous(choice, decision.mode)
            {
                carry(key);
            }
            if let Some(key) = inputs::local_key(&offer.provider, decision) {
                carry(key);
            }
            if decision.choice == Some(BuildChoice::Deity)
                && matches!(decision.mode, Terms::Devotion | Terms::Champion)
                && reader
                    .answers
                    .get(inputs::FAITH)
                    .is_some_and(|v| !v.contains("none"))
            {
                return Ok(None);
            }
        }
        if let PoolSource::Decision(d) = &offer.source
            && let Some(route) = reader
                .catalog
                .from_provider(&offer.provider)
                .find(|r| r.decision == *d)
        {
            result
                .answers
                .extend(forward::decision(route, &reader.answers));
        }
        Ok(Some(result))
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
        if matches!(offer.source, PoolSource::Archetype) {
            let mut current = ChoiceProjection::focused(reader, Some(owner), false)?;
            let mut path = Path {
                target: ProgressionSubject::Record {
                    record_key: owner.to_string(),
                },
                base: None,
                origin: None,
                answers: self.answers.clone(),
                trace: Answers::new(),
                arrival: None,
            };
            resolve(&mut current, &mut path, None, None)?;
            current.answers = self.answers.clone();
            let (expected, values) = forward::start(&current, owner)?.ok_or_else(invalid)?;
            if self.decision.as_ref() != Some(&expected) || values != self.answers {
                return Err(invalid());
            }
            return Ok(None);
        }
        if let Some(prior) = self.first() {
            if daily(offer) != Some(2) || self.decision.is_some() || self.answers.len() != 1 {
                return Err(invalid());
            }
            let domains = reader.selection_domains(owner)?;
            let first = slots::first(&domains).ok_or_else(invalid)?;
            let earlier = RecordKey::parse(prior).map_err(|_| invalid())?;
            if self.answers[slots::FIRST].len() != 1 || !first.members.contains(&earlier) {
                return Err(invalid());
            }
            let mut result = Resolution::default();
            slots::remaining(&domains, &self.answers, &mut result);
            return Ok(Some(
                offer
                    .members
                    .intersection(&result.allowed.ok_or_else(invalid)?)
                    .cloned()
                    .collect(),
            ));
        }
        let PoolSource::Decision(decision) = &offer.source else {
            return Err(invalid());
        };
        if let Some(step) = &self.decision
            && step.choice == BuildChoice::Gate
            && decision.choice.is_none()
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
        if decision.choice.is_none() {
            // A local selector belongs to its exact record and rule. Rebuild
            // the unfiltered domain before accepting a prior from a pool URL.
            let key = inputs::local_key(owner, decision).ok_or_else(invalid)?;
            if self.decision.is_some() || self.answers.len() != 1 || !self.answers.contains_key(key)
            {
                return Err(invalid());
            }
            let mut path = Path {
                target: ProgressionSubject::Record {
                    record_key: owner.to_string(),
                },
                base: None,
                origin: None,
                answers: self.answers.clone(),
                trace: Answers::new(),
                arrival: None,
            };
            resolve(&mut projection, &mut path, None, None)?;
            let local = projection
                .catalog
                .from_provider(owner)
                .find(|r| &r.decision == decision)
                .ok_or_else(invalid)?;
            return Ok(Some(
                offer
                    .members
                    .intersection(&local.candidates)
                    .cloned()
                    .collect(),
            ));
        }
        let choice = decision.choice.ok_or_else(invalid)?;
        let active = projection
            .catalog
            .from_provider(owner)
            .find(|r| &r.decision == decision)
            .ok_or_else(invalid)?;
        let scope = self.decision.clone().unwrap_or_else(|| ChoiceScope {
            choice,
            provider: Some(owner.clone()),
            route: ChoiceScope::discriminator(&projection.catalog, active),
            prior: None,
            fact: None,
            member: None,
        });
        if scope.choice != choice
            || scope.provider.as_ref() != Some(owner)
            || scope.active(&projection.catalog)?.decision != *decision
        {
            return Err(invalid());
        }
        let mut path = Path {
            target: ProgressionSubject::Choice {
                key: choice.id().into(),
            },
            base: Some(scope.encode()?),
            answers: self.answers.clone(),
            origin: None,
            trace: Answers::new(),
            arrival: None,
        };
        resolve(&mut projection, &mut path, None, None)?;
        let route = projection
            .catalog
            .from_provider(owner)
            .find(|r| &r.decision == decision)
            .ok_or_else(invalid)?;
        let candidates = scope.candidates(&projection.catalog, route);
        Ok(Some(
            offer.members.intersection(&candidates).cloned().collect(),
        ))
    }
}
