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

fn pool_key(
    purpose: &str,
    constraints: impl Serialize,
    domain: &BTreeSet<RecordKey>,
    offer: &str,
) -> AppServiceResult<String> {
    key((
        "pool",
        purpose,
        constraints,
        domain,
        domain.is_empty().then_some(offer),
    ))
}

pub(super) fn bind_collection(
    step: &mut ProgressionStepView,
    offer: &PoolOffer,
    domain: &BTreeSet<RecordKey>,
    limit: Option<u8>,
) -> AppServiceResult<()> {
    step.pool = pool_key(
        &step.purpose,
        (limit, &offer.conditional_members),
        domain,
        &step.offer,
    )?;
    Ok(())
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
    let pool = pool_key(&purpose, constraints, domain, &offer)?;
    Ok(Box::new(ProgressionStepView {
        spell_source: false,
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
    let mut step = project(
        &route.provider,
        key((
            scope.choice,
            purpose(d),
            super::paths::contributions::Input::implement_role(&route.provider, d),
        ))?,
        (d.level, d.mode == Terms::Patron, &scope.fact),
        domain,
        (d, &scope.prior, &scope.fact, answers),
    )?;
    step.spell_source = d.mode == Terms::SpellSource;
    Ok(step)
}

pub(super) fn book_cadence(picks: u8) -> String {
    let noun = if picks == 1 { "spell" } else { "spells" };
    format!("Add {picks} {noun} at each new level from ranks with available slots.")
}

// Only a direct class or a class plus its controlling tradition can name
// a shared spell choice. Preserve other predicates without guessing a label.
fn spell_class_branch(
    condition: &atlas_domain::ActivationCondition,
    tradition: Option<atlas_domain::SpellTradition>,
) -> Option<String> {
    use atlas_domain::{ActivationCondition as When, CapabilityGuard, GuardTest};
    let When::All(terms) = condition else {
        return super::outcomes::class_name(condition);
    };
    let [a, b] = terms.as_slice() else {
        return None;
    };
    let controls_list = |term: &When| {
        matches!(
            term, When::Test(GuardTest::Capability {
                test: CapabilityGuard::ClassTradition { tradition: required, .. }
            }) if tradition == Some(*required)
        )
    };
    if controls_list(a) {
        super::outcomes::class_name(b)
    } else if controls_list(b) {
        super::outcomes::class_name(a)
    } else {
        None
    }
}

pub(super) fn gift_source(limit: atlas_domain::SpellLimit) -> Option<&'static str> {
    use atlas_domain::SpellLimit::{BloodlineGiftPool, ConsciousMindGiftPool, MysteryGiftPool};
    match limit {
        BloodlineGiftPool => Some("bloodline"),
        ConsciousMindGiftPool => Some("conscious mind"),
        MysteryGiftPool => Some("mystery"),
        _ => None,
    }
}

fn collection_role(pool: &PoolKey, offer: &PoolOffer) -> AppServiceResult<(String, bool)> {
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
    Ok((key((pool, role))?, independent))
}

pub(super) fn collection_identity(
    pool: &PoolKey,
    offer: &PoolOffer,
    limit: Option<u8>,
) -> AppServiceResult<String> {
    let (purpose, _) = collection_role(pool, offer)?;
    let empty = if offer.members.is_empty() {
        key((
            "offer",
            &offer.provider,
            (
                pool,
                offer.source.identity(),
                super::paths::offers::Inputs::default(),
            ),
        ))?
    } else {
        String::new()
    };
    pool_key(
        &purpose,
        (limit, &offer.conditional_members),
        &offer.members,
        &empty,
    )
}

pub(super) fn collection(
    pool: &PoolKey,
    offer: &PoolOffer,
    route: &super::collections::Route,
    domain: &BTreeSet<RecordKey>,
    limit: Option<u8>,
) -> AppServiceResult<Box<ProgressionStepView>> {
    let provider = &offer.provider;
    let inputs = &route.inputs;
    let (purpose, independent) = collection_role(pool, offer)?;
    let mut step = project(
        provider,
        purpose,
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
        let mut casting_branch = None;
        let mut cadence = String::new();
        if let SpellAdvancementEffect::Rule { mut rule } = source.effect
            && let Some(picks) = rule.picks()
        {
            use atlas_domain::CastingMode;
            casting_branch = match (rule.trigger, source.mode) {
                (SpellTrigger::WithoutSlotCasting, _) => Some("No existing spell slots"),
                (SpellTrigger::PriorSlotCasting, Some(CastingMode::Prepared)) => {
                    Some("Prepared caster")
                }
                (SpellTrigger::PriorSlotCasting, Some(CastingMode::Repertoire)) => {
                    Some("Spontaneous caster")
                }
                _ if rule.limit == atlas_domain::SpellLimit::SpellAttack
                    && rule.learned_rank == SpellRank::Cantrip =>
                {
                    Some("Attack cantrip")
                }
                _ => None,
            }
            .map(str::to_owned);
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
                SpellChange::Preparation => "Preparation",
                _ => "",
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
                summary = format!("Choose {picks} {rank}");
                if !destination.is_empty() {
                    summary = format!("{destination} · {summary}");
                }
            }
            if rule.adds_each_level() {
                cadence = book_cadence(picks);
            } else if rule.trigger == SpellTrigger::OrdinarySlot
                && rule.change == SpellChange::Repertoire
            {
                cadence = "Learn spells as ordinary slots increase. Lower-rank spells can be learned heightened.".into();
            }
            if rule.adds_each_level()
                || rule.trigger == SpellTrigger::OrdinarySlot
                    && rule.change == SpellChange::Repertoire
            {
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
            ..
        } = offer.source
        else {
            return Err(AppServiceError::invalid_request("Unknown spell source."));
        };
        let class_branch = spell
            .condition
            .as_ref()
            .and_then(|condition| spell_class_branch(condition, source.tradition));
        let conditioned_list = class_branch.is_some()
            && matches!(
                spell.condition,
                Some(atlas_domain::ActivationCondition::All(_))
            );
        let tradition_branch = source.tradition
            .filter(|_| conditioned_list || source.varies_by_tradition)
            .map(|t| {
                if matches!(source.effect, SpellAdvancementEffect::Rule { rule } if rule.limit == atlas_domain::SpellLimit::FeyGift) {
                    "Primal · Fey".to_owned()
                } else {
                    super::qualification::option_label(t.as_str())
                }
            });
        let access_qualification = if let atlas_domain::SpellAdvancementEffect::Rule { rule } =
            source.effect
            && (matches!(
                rule.pool,
                atlas_domain::SpellPool::CommonOrAccess
                    | atlas_domain::SpellPool::CommonOrAccessAndLearned
                    | atlas_domain::SpellPool::CommonOrLearnedOrAccess
            ) || rule.limit.includes_repertoire_gifts()
                || rule.limit == atlas_domain::SpellLimit::FeyGift)
        {
            let mut clause = if matches!(
                rule.limit,
                atlas_domain::SpellLimit::AtWillDamage {
                    deals_damage: false
                }
            ) {
                "Check for other direct harm. Non-common spells also require access.".to_owned()
            } else if let Some(source) = gift_source(rule.limit) {
                format!(
                    "Choose common spells, spells granted by your {source}, or others you’ve learned or discovered."
                )
            } else if rule.pool == atlas_domain::SpellPool::CommonOrAccessAndLearned {
                String::from(
                    "Choose common spells. Other spells require both access and successful use of Learn a Spell.",
                )
            } else if rule.pool == atlas_domain::SpellPool::CommonOrLearnedOrAccess {
                String::from(
                    "Choose common spells or others you’ve learned, discovered, or have access to.",
                )
            } else if rule.pool == atlas_domain::SpellPool::CommonOrLearned {
                String::from("Choose common spells or others you’ve learned or discovered.")
            } else {
                String::from("Choose common spells or others you have access to.")
            };
            if rule.limit == atlas_domain::SpellLimit::FeyGift {
                if source.archetype.is_some() {
                    clause.push_str(" Requires a fey eidolon and Initial Eidolon Ability.");
                }
                clause.push_str(
                    " Arcane illusion or mental spells also qualify. Cast them as primal.",
                );
            }
            Some(clause)
        } else {
            None
        };
        let address = format!("{provider}/{part}/{index}/{effect}");
        let supplier_address = spell
            .supplier
            .as_ref()
            .map(|(owner, part, step, effect)| format!("{owner}/{part}/{step}/{effect}"));
        let represented_address = match (&spell.trigger, &spell.supplier) {
            (None, None) => Some(address.clone()),
            (Some(_), Some((owner, ..))) if owner == provider && spell.via.is_none() => {
                supplier_address.clone().filter(|a| a != &address)
            }
            _ => None,
        };
        let compact_rank = if let SpellAdvancementEffect::Rule { rule } = source.effect
            && let Some(n) = quantity
        {
            match rule.learned_rank {
                SpellRank::Cantrip => Some(format!("Cantrips · {n}")),
                SpellRank::Through { maximum: 1 } | SpellRank::Exact { rank: 1 } => {
                    Some(format!("Rank 1 · {n}"))
                }
                _ => None,
            }
        } else {
            None
        };
        step.spell = Some(Box::new(atlas_app_model::SpellOfferView {
            represented_address, compact_rank,
            exceptions: spell
                .gifts
                .iter()
                .filter_map(|(key, gifts)| {
                    if !domain.contains(key) || !offer.conditional_members.contains(key) {
                        return None;
                    }
                    let gift = gifts.first()?;
                    let mut title = gift.spell_name.clone();
                    if let atlas_domain::SpellAdvancementEffect::Rule { rule } = source.effect
                        && let atlas_domain::SpellRank::Exact { rank } = rule.learned_rank
                        && rank != gift.printed_rank
                    {
                        title = format!(
                            "{title} (printed rank {}, granted at rank {rank})",
                            gift.printed_rank
                        );
                    }
                    Some(atlas_app_model::SpellAlternativeView {
                        record_key: key.clone(),
                        title,
                        qualification: super::collections::spells::restriction(offer, key),
                    })
                })
                .collect(),
            search_all: route.search_all(),
            schedule_level: schedule_track.and_then(|_|spell.scheduled_level.or_else(||matches!(source.effect, SpellAdvancementEffect::Rule{rule} if rule.trigger==SpellTrigger::Acquisition).then_some(1))),
            instruction_group: if conditioned_list && access_qualification.is_some() && let SpellAdvancementEffect::Rule{rule}=source.effect {
                Some(key((provider,&class_branch,rule.change,rule.pool,rule.limit,rule.amount,rule.learned_rank,rule.trigger,source.mode))?)
            } else {None},
            scheduled_level: spell.scheduled_level,
            class_branch,
            casting_branch,
            tradition_branch,
            graph: None,
            access_qualification,
            schedule_track,
            picks: quantity,
            rank_label,
            supplier_address,
            address,
            series,
            summary,
            cadence,
            offer_scope: None,
            browse: route.search(pool,offer),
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

#[test]
fn shared_spell_branches_require_one_class_and_a_matching_tradition() {
    use atlas_domain::{
        ActivationCondition as When, CapabilityGuard, ClassTraditionSource, GrantOption, GuardTest,
        SpellTradition::{Arcane, Occult},
    };
    let class = When::Test(GuardTest::Option {
        family: GrantOption::Class,
        value: "sorcerer".into(),
        producer: None,
        label_token: None,
    });
    let list = When::Test(GuardTest::Capability {
        test: CapabilityGuard::ClassTradition {
            source: ClassTraditionSource::Bloodline,
            tradition: Arcane,
        },
    });
    let label = |guard: &When| spell_class_branch(guard, Some(Arcane));
    assert_eq!(label(&class).as_deref(), Some("Sorcerer"));
    for terms in [
        vec![class.clone(), list.clone()],
        vec![list.clone(), class.clone()],
    ] {
        let guard = When::All(terms.clone());
        assert_eq!(label(&guard).as_deref(), Some("Sorcerer"));
        assert_eq!(spell_class_branch(&guard, Some(Occult)), None);
        assert_eq!(label(&When::Any(terms)), None);
        assert_eq!(label(&When::Not(Box::new(guard))), None);
    }
    assert_eq!(label(&When::All(vec![list.clone(), list, class])), None);
}
