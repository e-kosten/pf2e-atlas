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

pub(super) fn key(value: impl Serialize) -> AppServiceResult<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, &("progression-step-v1", value))
        .map_err(|_| AppServiceError::invalid_request("The choice is unavailable."))?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn scheduled(
    owner: &RecordKey,
    occurrence: &str,
    group: &str,
    style: Option<&RecordKey>,
    domain: &BTreeSet<RecordKey>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let mut step = project(
        owner,
        key(("scheduled", occurrence))?,
        (group, style),
        domain,
        (occurrence, group, style),
    )?;
    step.independent = true;
    Ok(step)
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
        | EarthImpulse | MetalImpulse | WoodImpulse | ExpandedTactics | HigherTactics
        | SpellSource => d.mode,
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
        scheduled: None,
        spell: None,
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
            super::paths::contributions::Input::implement_role(&route.provider, d),
        ))?,
        (d.level, d.mode == Terms::Patron, &scope.fact),
        domain,
        (d, &scope.prior, &scope.fact, answers),
    )
}

pub(super) fn book_cadence(picks: u8) -> String {
    let noun = if picks == 1 { "spell" } else { "spells" };
    format!("Add {picks} {noun} at each new level from ranks with available slots.")
}

pub(super) fn collection(
    pool: &PoolKey,
    offer: &PoolOffer,
    inputs: &super::paths::offers::Inputs,
    domain: &BTreeSet<RecordKey>,
    limit: Option<u8>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let provider = &offer.provider;
    let mut independent = false;
    let role = match &offer.source {
        PoolSource::Decision(d) if d.mode == Terms::Literal => key((provider, d))?,
        // Extra heritages are a second selection. A multiclass waiver or
        // element restriction also changes how the whole selection works.
        PoolSource::Decision(d)
            if matches!(
                d.mode,
                Terms::Surki | Terms::GoblinHeritage | Terms::Multiclass | Terms::Kinetic
            ) =>
        {
            key(purpose(d))?
        }
        // Ordinary catalogs already carry their key, eligible members, cap
        // and guards. Who supplies access and when they give a pick belong
        // to the offer, including an immediate pick with continuing access.
        PoolSource::Native | PoolSource::Heritage(_) | PoolSource::Decision(_) => key("catalog")?,
        PoolSource::Selector { mechanism, .. } => match mechanism.as_ref() {
            AccessMechanism::Selectable { selection, .. } => match selection {
                AccessSelection::GeneralFeat { .. } => key("catalog")?,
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
    if let Some(spell) = &offer.spell
        && let atlas_domain::Advancement::Spell(source) = &spell.advancement
    {
        use atlas_domain::{
            SpellAdvancementEffect, SpellAmount, SpellChange, SpellRank, SpellTrigger,
        };
        let mut series = step.offer.clone();
        let mut schedule_track = None;
        let mut rank_label = None;
        let mut quantity = None;
        let mut summary = source.written.clone();
        let mut cadence = String::new();
        if let SpellAdvancementEffect::Rule { mut rule } = source.effect
            && let Some(picks) = rule.picks()
        {
            quantity = Some(picks);
            rank_label = match rule.learned_rank {
                SpellRank::Cantrip => Some("Cantrips".into()),
                SpellRank::Through { maximum: 1 } => Some("1".into()),
                SpellRank::Through { maximum } => Some(format!("1–{maximum}")),
                SpellRank::Exact { rank } => Some(rank.to_string()),
                _ => None,
            };
            // The host must still have a checked table for this exact feature.
            if matches!(rule.origin, atlas_domain::SpellOrigin::Class { .. })
                && matches!(
                    rule.recipient,
                    atlas_domain::SpellRecipient::Caster | atlas_domain::SpellRecipient::Familiar
                )
                && matches!(
                    rule.trigger,
                    SpellTrigger::Acquisition | SpellTrigger::Level | SpellTrigger::OrdinarySlot
                )
                && matches!(
                    rule.change,
                    SpellChange::Book
                        | SpellChange::Repertoire
                        | SpellChange::Familiar
                        | SpellChange::Dirge
                )
                && source.archetype.is_none()
                && spell.trigger.is_none()
                && atlas_record::progression::class_sources::casting_class(provider).is_some()
            {
                schedule_track = Some(atlas_app_model::CastingTrack::Primary);
            }
            let destination = match rule.change {
                SpellChange::Book => "Spellbook",
                SpellChange::Dirge => "Dirge",
                SpellChange::Familiar => "Familiar",
                SpellChange::Repertoire => "Repertoire",
                SpellChange::Innate => "Innate",
                _ => "Choose",
            };
            let tradition = source
                .tradition
                .map_or(String::new(), |t| format!("{} ", t.as_str()));
            let tradition = if rule.limit == atlas_domain::SpellLimit::FeyGift {
                String::new()
            } else {
                tradition
            };
            let noun = if picks == 1 { "spell" } else { "spells" };
            let rank = match rule.learned_rank {
                SpellRank::Cantrip => Some(format!(
                    "{tradition}{}",
                    if picks == 1 { "cantrip" } else { "cantrips" }
                )),
                SpellRank::Through { maximum: 1 } | SpellRank::Exact { rank: 1 } => {
                    Some(format!("rank-1 {tradition}{noun}"))
                }
                SpellRank::Through { maximum } => {
                    Some(format!("{tradition}{noun} · Ranks 1–{maximum}"))
                }
                SpellRank::Exact { rank } => Some(format!("rank-{rank} {tradition}{noun}")),
                _ => None,
            };
            if let Some(rank) = rank {
                summary = format!("{destination} · Choose {picks} {rank}");
            }
            cadence = match (rule.trigger, rule.change) {
                (SpellTrigger::Level, SpellChange::Book | SpellChange::Familiar | SpellChange::Dirge) => {
                    book_cadence(picks)
                }
                (SpellTrigger::OrdinarySlot, SpellChange::Repertoire) => {
                    "Learn spells as ordinary slots increase. Lower-rank spells can be learned heightened.".into()
                }
                _ => String::new(),
            };
            if !cadence.is_empty() {
                // The published slot and book schedules vary on these columns only.
                rule.learned_rank = SpellRank::Unspecified;
                if rule.trigger == SpellTrigger::OrdinarySlot {
                    rule.amount = SpellAmount::Permission;
                }
                series = key((
                    provider,
                    pool,
                    inputs,
                    &spell.via,
                    &source.field,
                    &source.archetype,
                    source.mode,
                    rule,
                    &spell.condition,
                    &spell.trigger,
                ))?;
            }
        }
        let PoolSource::Spell {
            part,
            step: index,
            effect,
        } = offer.source
        else {
            return Err(AppServiceError::invalid_request("Unknown spell source."));
        };
        let tradition_branch = source.tradition
            .filter(|_| atlas_record::progression::SpellAdvancementPreparation::varies_by_tradition(provider))
            .map(|t| {
                if matches!(source.effect, SpellAdvancementEffect::Rule { rule } if rule.limit == atlas_domain::SpellLimit::FeyGift) {
                    "Primal · Fey".to_owned()
                } else {
                    format!("{t:?}")
                }
            });
        step.spell = Some(Box::new(atlas_app_model::SpellOfferView {
            tradition_branch,
            graph: None,
            access_qualification: None,
            schedule_track,
            picks: quantity,
            rank_label,
            address: format!("{provider}/{part}/{index}/{effect}"),
            series,
            summary,
            cadence,
            offer_scope: None,
            browse: super::collections::spells::search_action(pool, offer, &Default::default()),
            source: source.clone(),
            condition: spell.condition.clone(),
            trigger: spell.trigger.clone(),
            via: spell.via.clone(),
            structural_count: domain.len(),
            conditional_candidates: domain.intersection(&offer.conditional_members).count(),
        }));
    }
    Ok(step)
}
