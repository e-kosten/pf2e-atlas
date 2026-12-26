//! Presentation identity is independent of the read address. These values
//! group checked results within a generation. They are never lookup inputs.
use super::{AppServiceError, AppServiceResult, choices::ChoiceScope, paths::Answers};
use atlas_app_model::ProgressionStepView;
use atlas_domain::{AccessSelection, RecordKey};
use atlas_record::progression::{
    access::AccessMechanism,
    decisions::{Decision, Terms},
};
use atlas_search::{BuildRoute, PoolKey, PoolOffer, PoolSource};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn key(value: impl Serialize) -> AppServiceResult<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, &("progression-step-v1", value))
        .map_err(|_| AppServiceError::invalid_request("The choice is unavailable."))?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn selector(
    owner: &RecordKey,
    role: &str,
    inputs: &Answers,
    domain: &BTreeSet<RecordKey>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    project(owner, key(("selector", role))?, (), domain, (role, inputs))
}

fn purpose(d: &Decision) -> Terms {
    use Terms::*;
    match d.mode {
        // Effects, number of awards, and conditions for receiving a choice
        // stay on the supplier. A secondary choice has a distinct role.
        Standard | Reduced | ExistingDeity | SchoolMembership | Champion | Devotion | Patron
        | Tactical | TwoTactics => Standard,
        General | AdvancedGeneral | Officer => General,
        Another | Secondary | Borrowed | AdditionalOrder | AdditionalMuse | Adaptive | Adopted
        | Previous | Remnants | Cultural | Goblin | Oread | Languages | Individual
        | Specialization | Devout | Multiclass | GoblinHeritage | Synergy | Skill | Lineage
        | Dedication | Kashrishi | Spellshape | Wizard | Evolution | Literal | Armor | Fury
        | InstinctAbility | Monk | Kinetic | Surki | AirImpulse | WaterImpulse | FireImpulse
        | EarthImpulse | MetalImpulse | WoodImpulse | ExpandedTactics | HigherTactics => d.mode,
    }
}

fn project(
    provider: &RecordKey,
    purpose: String,
    constraints: impl Serialize,
    domain: &BTreeSet<RecordKey>,
    origin: impl Serialize,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let offer = key(("offer", provider, origin))?;
    // Empty sets alone cannot establish equivalence.
    let pool = key((
        "pool",
        &purpose,
        constraints,
        domain,
        domain.is_empty().then_some(&offer),
    ))?;
    Ok(Box::new(ProgressionStepView {
        member_routes: vec![],
        purpose,
        pool,
        offer,
        provider: provider.to_string(),
        via: None,
        pool_title: None,
        independent: false,
    }))
}

pub(super) fn decision(
    scope: &ChoiceScope,
    route: &BuildRoute,
    answers: &Answers,
    domain: &BTreeSet<RecordKey>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let d = &route.decision;
    project(
        &route.provider,
        key((
            scope.choice,
            purpose(d),
            super::graph::Input::implement_role(&route.provider, d),
        ))?,
        (d.level, d.mode == Terms::Patron, &scope.fact),
        domain,
        (d, &scope.prior, &scope.fact, answers),
    )
}

pub(super) fn collection(
    pool: &PoolKey,
    offer: &PoolOffer,
    inputs: &super::paths::offers::Inputs,
    domain: &BTreeSet<RecordKey>,
    limit: Option<u8>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let provider = &offer.provider;
    if let (PoolKey::Decision(choice), PoolSource::Decision(d)) = (pool, &offer.source) {
        let scope = inputs.decision.as_ref();
        let fact = scope.and_then(|s| s.fact.as_ref());
        return project(
            provider,
            key((
                choice,
                purpose(d),
                super::graph::Input::implement_role(provider, d),
            ))?,
            (d.level, d.mode == Terms::Patron, fact),
            domain,
            (
                d,
                scope.and_then(|s| s.prior.as_ref()),
                fact,
                &inputs.answers,
            ),
        );
    }
    let mut independent = false;
    let role = match &offer.source {
        PoolSource::Decision(d) if d.mode == Terms::Literal => key((provider, d))?,
        PoolSource::Decision(d) if matches!(d.mode, Terms::Cultural | Terms::Goblin) => {
            key("immediate-and-continuing")?
        }
        PoolSource::Decision(d) if d.choice == Some(atlas_domain::BuildChoice::Ancestry) => {
            key("native")?
        }
        PoolSource::Decision(d) => key(purpose(d))?,
        PoolSource::Selector { mechanism, .. } => match mechanism.as_ref() {
            AccessMechanism::Selectable { selection, .. } => match selection {
                AccessSelection::GeneralFeat { .. } => key(Terms::General)?,
                AccessSelection::DailyFighterFeat { pick, .. } => {
                    independent = true;
                    key(("daily", pick))?
                }
                AccessSelection::OwnClassFeat { .. } => key("own-class")?,
                AccessSelection::ApplicableAncestryFeat { .. } => key("applicable-ancestry")?,
                AccessSelection::AdoptedAncestryFeat { .. }
                | AccessSelection::ElfHeritage { .. }
                | AccessSelection::MulticlassDedication { .. } => key(selection)?,
            },
            AccessMechanism::MulticlassPool {
                excluded_traits,
                effective_level,
                option_tag,
                ..
            } => key((excluded_traits, effective_level, option_tag))?,
            _ => key((provider, offer.source.identity()))?,
        },
        PoolSource::Native => key("native")?,
        PoolSource::Heritage(_) => key("native")?,
        PoolSource::Archetype => key("archetype")?,
        PoolSource::Spell { .. } => key(offer
            .spell
            .as_ref()
            .map(|s| (&s.advancement, &s.condition, &s.trigger)))?,
    };
    let mut step = project(
        provider,
        key((pool, role))?,
        (limit, &offer.conditional_members),
        domain,
        (pool, offer.source.identity(), inputs),
    )?;
    step.independent = independent;
    Ok(step)
}
