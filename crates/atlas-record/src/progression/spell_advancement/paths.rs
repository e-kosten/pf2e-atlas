//! A tier supplies capacity. Its learning rule belongs to one identified
//! source and may be narrower than either the tradition or the slot rank.
use super::*;
use atlas_domain::SpellOperation as Op;
use atlas_domain::{
    BookStudy, CapabilityGuard as Guard, RankStudy, RepertoireStudy, SpellAmount as Amount,
    SpellChange as Change, SpellContribution, SpellListFilter as Filter, SpellOrigin,
    SpellPool as Pool, SpellRank as Rank, SpellTrigger as Trigger, StudySource,
};
use serde::Deserialize;
use sources::contribution;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Track {
    Prepare,
    Book,
    Repertoire,
    Familiar,
    Dirge,
    Keepsake,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Entry,
    Basic,
    Expert,
    Master,
    Breadth,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Gifts {
    ConsciousMind,
    Mystery,
}

/// Named preparation sources augment the ordinary list, or exclusively
/// supply the extra slots granted by a restricted breadth feat.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Preparation {
    Deity,
    BondedApparition,
    RedMantisSchool,
}
impl Preparation {
    fn terms(self) -> (Pool, &'static str) {
        match self {
            Self::Deity => (Pool::DeitySpells, "your deity’s spells"),
            Self::BondedApparition => (Pool::BondedApparition, "your bonded apparition’s spells"),
            Self::RedMantisSchool => (Pool::RedMantisSchool, "Red Mantis school spells"),
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Path {
    pub entry: RecordKey,
    pub supplier: Option<RecordKey>,
    phase: Phase,
    gifts: Option<Gifts>,
    preparation: Option<Preparation>,
    pub(super) initial_ability: Option<RecordKey>,
    track: Track,
    traditions: Vec<SpellTradition>,
    selector: Option<atlas_domain::ClassTraditionSource>,
    rank_note: Option<String>,
    cantrip_note: Option<String>,
    daily_cantrips: Option<DailyCantrips>,
    #[serde(default)]
    lower: bool,
    learning: Option<Pool>,
    #[serde(default)]
    cold: bool,
    cantrip_pool: Option<Pool>,
    #[serde(default)]
    requires_no_slots: bool,
    #[serde(default)]
    additional_when_casting: bool,
    #[serde(default)]
    requires_attack: bool,
    #[serde(default)]
    linked: bool,
    #[serde(default)]
    cantrips: u8,
    #[serde(default)]
    extra_slots: bool,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyCantrips {
    count: u8,
    pool: Pool,
}

impl DailyCantrips {
    fn preparation(&self, tradition: SpellTradition) -> String {
        let count = self.count;
        let noun = if count == 1 { "cantrip" } else { "cantrips" };
        let source = match self.pool {
            Pool::Spellbook => "spellbook",
            Pool::Familiar => "familiar",
            Pool::Dirge => "dirge",
            Pool::Keepsake => "keepsake",
            Pool::ContractFolio => "contract folio",
            Pool::CommonOrLearned | Pool::CommonOrAccess => {
                let other = if self.pool == Pool::CommonOrAccess {
                    "have access to"
                } else {
                    "have learned or discovered"
                };
                return format!(
                    "Prepare {count} {} {noun} each day. Choose common cantrips or others you {other}.",
                    tradition.as_str()
                );
            }
            _ => return format!("Prepare {count} {noun} each day."),
        };
        format!("Prepare {count} {noun} from your {source} each day.")
    }
}

impl Path {
    pub(super) fn mode(&self) -> CastingMode {
        if self.track == Track::Repertoire {
            CastingMode::Repertoire
        } else {
            CastingMode::Prepared
        }
    }
    pub(super) fn valid_cantrips(&self) -> bool {
        if self.cantrip_note.is_some() && self.cantrips == 0 {
            return false;
        }
        let Some(daily) = &self.daily_cantrips else {
            return self.cantrips == 0 || self.track == Track::Repertoire;
        };
        if daily.count == 0 || (self.track != Track::Prepare && daily.count > self.cantrips) {
            return false;
        }
        match self.track {
            Track::Prepare => {
                self.cantrips == 0
                    && matches!(daily.pool, Pool::CommonOrAccess | Pool::CommonOrLearned)
            }
            Track::Book => matches!(daily.pool, Pool::Spellbook | Pool::ContractFolio),
            Track::Familiar => daily.pool == Pool::Familiar,
            Track::Dirge => daily.pool == Pool::Dirge,
            Track::Keepsake => daily.pool == Pool::Keepsake,
            Track::Repertoire => false,
        }
    }
    pub(super) fn preparation_source(
        &self,
        state: &SpellAdvancementPreparation,
    ) -> Option<super::SpellDependency> {
        let (pool, _) = self.preparation?.terms();
        let candidates = match pool {
            Pool::DeitySpells => self.entry.clone(),
            Pool::BondedApparition => state.attunements().first()?.0.clone(),
            _ => return None,
        };
        Some(super::SpellDependency::Preparation { pool, candidates })
    }
    pub(super) fn uses_eidolon(&self) -> bool {
        self.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
    }
    pub(super) fn fixed(&self) -> Option<SpellTradition> {
        match self.traditions.as_slice() {
            [t] => Some(*t),
            _ => None,
        }
    }
    pub(super) fn entry_trigger(&self) -> Trigger {
        if self.requires_no_slots {
            Trigger::WithoutSlotCasting
        } else {
            Trigger::Acquisition
        }
    }
    fn store(&self) -> Option<StudySource> {
        Some(match self.track {
            Track::Book => StudySource::Spellbook,
            Track::Dirge => StudySource::Dirge,
            Track::Keepsake => StudySource::Keepsake,
            Track::Familiar => StudySource::Familiar,
            _ => return None,
        })
    }
    pub(super) fn entry_guard(&self) -> Option<Guard> {
        self.requires_no_slots.then(|| Guard::Restriction {
            text: "If you don’t already cast spells from spell slots.".into(),
        })
    }
    fn default_pool(&self) -> Pool {
        if self.track == Track::Repertoire {
            Pool::CommonOrLearned
        } else {
            Pool::Common
        }
    }
    fn learning_pool(&self) -> Pool {
        self.learning.unwrap_or_else(|| {
            if self.cold {
                Pool::CommonOrAccess
            } else {
                self.default_pool()
            }
        })
    }
    fn grants_bloodline_options(&self) -> bool {
        self.selector == Some(atlas_domain::ClassTraditionSource::Bloodline)
            && self.track == Track::Repertoire
    }
    fn granted_options(&self, state: &SpellAdvancementPreparation) -> Filter {
        if self.grants_bloodline_options() {
            return Filter::BloodlineGiftPool;
        }
        // Expert and master slots use the exact Basic feat's rule. An
        // Oracle Dedication cantrip has no such mystery exception.
        let gifts = self
            .supplier
            .as_ref()
            .and_then(|k| state.source(k))
            .and_then(|r| r.path.as_ref())
            .and_then(|p| p.gifts);
        match gifts {
            Some(Gifts::ConsciousMind) => Filter::ConsciousMindGiftPool,
            Some(Gifts::Mystery) => Filter::MysteryGiftPool,
            None => Filter::Ordinary,
        }
    }
    fn tier_level(&self) -> Option<u8> {
        match self.phase {
            Phase::Basic => Some(4),
            Phase::Expert => Some(12),
            Phase::Master => Some(18),
            Phase::Entry | Phase::Breadth => None,
        }
    }
    fn guard(&self, t: SpellTradition) -> Option<Guard> {
        if let Some(source) = self.selector {
            return Some(Guard::ClassTradition {
                source,
                tradition: t,
            });
        }
        (self.traditions.len() > 1).then(|| Guard::Restriction {
            text: format!("If the chosen tradition is {}.", t.as_str()),
        })
    }
    pub(super) fn grants(
        &self,
        state: &SpellAdvancementPreparation,
        key: &RecordKey,
        links: &[crate::source_content::ContentReferenceOccurrence],
        level: u8,
        mode: CastingMode,
    ) -> (Vec<Grant>, Vec<SpellAdvancement>) {
        let mut result = vec![];
        let mut unresolved = vec![];
        let mut evidence = None;
        let mut schedule = None;
        if let Some(base) = self.tier_level()
            && let Some((name, tiers)) = milestones(base)
        {
            let heading = format!("{name} Spellcasting Feat");
            if self.linked {
                evidence = state
                    .section(links, &heading)
                    .filter(|(_, p)| checked_schedule(base, p))
                    .map(|(e, _)| e);
                if evidence.is_none() {
                    return (
                        vec![],
                        vec![SpellAdvancement {
                            affected_spell: None,
                            varies_by_tradition: self.traditions.len() > 1,
                            field: description().into(),
                            archetype: Some(self.entry.clone()),
                            level: None,
                            tradition: None,
                            mode: Some(mode),
                            effect: Effect::UnresolvedSchedule,
                            journal: None,
                            written: format!("Verify the linked {heading} schedule."),
                        }],
                    );
                }
            }
            schedule = Some(tiers);
        }
        for &tradition in &self.traditions {
            let guard = if self.requires_no_slots && self.traditions.len() > 1 {
                Some(Guard::Restriction {
                    text: format!(
                        "If you don’t already cast spells from spell slots and choose the {} tradition.",
                        tradition.as_str()
                    ),
                })
            } else {
                self.entry_guard().or_else(|| self.guard(tradition))
            };
            let origin = SpellOrigin::Archetype { tradition };
            let mut stages = vec![];
            let mut add = |effect, at: Option<u8>, note: String| {
                let qualification = match &effect {
                    Effect::RankAdditions { .. } => self.rank_note.as_deref(),
                    _ if effect
                        .pick()
                        .is_some_and(|p| p.learned_rank == Rank::Cantrip) =>
                    {
                        self.cantrip_note.as_deref()
                    }
                    _ => None,
                };
                let written = match qualification {
                    Some(text) => format!("{note} {text}"),
                    None => note,
                };
                let row = SpellAdvancement {
                    affected_spell: None,
                    varies_by_tradition: self.traditions.len() > 1,
                    field: description().into(),
                    archetype: Some(self.entry.clone()),
                    level: at,
                    tradition: Some(tradition),
                    mode: Some(mode),
                    effect,
                    journal: evidence.clone(),
                    written,
                };
                stages.push((Advancement::Spell(row), guard.clone()));
            };
            let store = match self.track {
                Track::Prepare => "prepared spells",
                Track::Repertoire => "repertoire",
                Track::Dirge => "dirge",
                Track::Familiar => "familiar",
                Track::Book => "spellbook",
                Track::Keepsake => "keepsake",
            };
            if self.cantrips > 0 {
                let count = self.cantrips;
                let pool = self.cantrip_pool.unwrap_or_else(|| self.default_pool());
                let filter = match (self.requires_attack, count) {
                    (true, 1) => Filter::SpellAttack,
                    (true, _) => Filter::MinimumSpellAttacks { count: 1 },
                    _ if self.grants_bloodline_options() => Filter::BloodlineGiftPool,
                    _ => Filter::Ordinary,
                };
                let cantrip = match self.store() {
                    Some(store) => Effect::SpellbookAdditions {
                        store,
                        count,
                        pool,
                        study: BookStudy::Cantrips,
                    },
                    None => Effect::RepertoireAdditions {
                        count,
                        pool,
                        filter,
                        study: if self.requires_no_slots {
                            RepertoireStudy::WithoutSlots
                        } else {
                            RepertoireStudy::Cantrips
                        },
                    },
                };
                add(
                    cantrip,
                    None,
                    if filter == Filter::SpellAttack {
                        format!(
                            "Choose 1 {} cantrip requiring a spell attack roll for your {store}.",
                            tradition.as_str()
                        )
                    } else {
                        let noun = if count == 1 { "cantrip" } else { "cantrips" };
                        let rarity = if pool == Pool::Common { "common " } else { "" };
                        let mut text = format!(
                            "Choose {count} {rarity}{} {noun} for your {store}.",
                            tradition.as_str()
                        );
                        if let Filter::MinimumSpellAttacks { count } = filter {
                            text.push_str(&format!(
                                " At least {count} must require a spell attack roll."
                            ));
                        }
                        text
                    },
                );
            }
            if let Some(daily) = &self.daily_cantrips {
                add(
                    Effect::PrepareCantrips {
                        count: daily.count,
                        pool: daily.pool,
                    },
                    None,
                    daily.preparation(tradition),
                );
            }
            if matches!(self.phase, Phase::Entry | Phase::Basic)
                && let Some((pool, source)) = self.preparation.map(Preparation::terms)
            {
                let entry = self.phase == Phase::Entry;
                let rank = if entry {
                    Rank::Cantrip
                } else {
                    Rank::EachAvailable
                };
                add(
                    Effect::Contribution {
                        rule: SpellContribution {
                            trigger: Trigger::DailyPreparations,
                            ..contribution(
                                origin,
                                Op::Preparation {
                                    pool,
                                    amount: Amount::Permission,
                                    slot_rank: rank,
                                    limit: atlas_domain::PreparationTerms::None,
                                },
                            )
                        },
                    },
                    None,
                    if entry {
                        "Your bonded apparition’s cantrip is also available to prepare.".into()
                    } else {
                        format!(
                            "You can also prepare {source} as {} spells in archetype slots of the appropriate rank.",
                            tradition.as_str()
                        )
                    },
                );
            }
            if let Some((slots, ordinal)) = schedule {
                if self.phase == Phase::Basic && self.supplier.as_ref() == Some(key) {
                    let count = match self.track {
                        Track::Repertoire => 1,
                        Track::Keepsake => 3,
                        _ => 2,
                    };
                    let study = match self.store() {
                        Some(store) => RankStudy::Book {
                            store,
                            lower: self.lower,
                        },
                        None => RankStudy::Repertoire {
                            filter: if self.cold {
                                Filter::Cold
                            } else {
                                self.granted_options(state)
                            },
                        },
                    };
                    let effect = Effect::RankAdditions {
                        count,
                        pool: self.learning_pool(),
                        study,
                    };
                    add(
                        effect,
                        None,
                        format!(
                            "At each new slot rank add {count} {} to your {store}.",
                            if count == 1 { "spell" } else { "spells" }
                        ),
                    );
                }
                for &(at, rank) in slots {
                    add(
                        Effect::SpellSlot { rank, count: 1 },
                        at,
                        format!("Gain one rank-{rank} slot."),
                    );
                }
                if self.track == Track::Repertoire {
                    add(
                        Effect::SignatureSpell { ordinal },
                        (ordinal == 1).then_some(6),
                        format!("Choose signature spell {ordinal} for this repertoire."),
                    );
                }
                if level > 4 && self.phase == Phase::Basic {
                    unresolved.push(SpellAdvancement {
                        affected_spell: None,
                        varies_by_tradition: self.traditions.len() > 1,
                        field: description().into(),
                        archetype: Some(self.entry.clone()),
                        level: None,
                        tradition: Some(tradition),
                        mode: Some(mode),
                        effect: Effect::UnresolvedSchedule,
                        journal: evidence.clone(),
                        written: "The provider starts later than the standard Basic schedule. Confirm how earlier milestones apply on entry.".into(),
                    });
                }
            }
            if self.phase == Phase::Breadth || self.extra_slots {
                let except = if self.extra_slots { 0 } else { 2 };
                if let Some((pool, source)) = self.preparation.map(Preparation::terms) {
                    add(
                        Effect::Contribution {
                            rule: contribution(
                                origin,
                                Op::AdditionalSlots {
                                    pool,
                                    count: 1,
                                    slot_rank: Rank::EachAvailable,
                                    limit: atlas_domain::CapacityTerms::ExcludeHighest {
                                        count: except,
                                    },
                                },
                            ),
                        },
                        None,
                        format!(
                            "One additional slot at each archetype rank except its two highest. Prepare only {source} in these slots."
                        ),
                    );
                } else {
                    add(
                        Effect::SlotCapacity {
                            increase: 1,
                            except_highest_ranks: except,
                        },
                        None,
                        if except == 0 {
                            "One additional slot at every rank in this archetype.".into()
                        } else {
                            "One additional slot at each archetype rank except its two highest."
                                .into()
                        },
                    );
                }
                if self.track == Track::Repertoire && self.phase == Phase::Breadth {
                    add(
                        Effect::Contribution {
                            rule: SpellContribution {
                                trigger: Trigger::NewRank,
                                ..contribution(
                                    origin,
                                    Op::Repertoire {
                                        pool: Pool::ChosenSource,
                                        amount: Amount::Add { count: 1 },
                                        learned_rank: Rank::EachAvailable,
                                        limit: atlas_domain::RepertoireTerms::ExcludeHighest {
                                            count: 2,
                                        },
                                    },
                                )
                            },
                        },
                        None,
                        if self.cold {
                            "One additional cold spell in your repertoire at each affected rank."
                                .into()
                        } else {
                            "One additional repertoire spell at each affected rank.".into()
                        },
                    );
                }
            }
            if !stages.is_empty() {
                result.push(super::schedule(Some(level), stages));
            }
            if self.additional_when_casting {
                // "One additional cantrip" belongs to the existing casting source.
                for (mode, casting, benefit) in [
                    (
                        CastingMode::Prepared,
                        "prepare",
                        "Prepare it in addition to your usual cantrips each day.",
                    ),
                    (
                        CastingMode::Repertoire,
                        "spontaneously cast",
                        "Add it to your repertoire.",
                    ),
                ] {
                    let condition = Guard::Restriction {
                        text: format!(
                            "If you already {casting} {} spells using slots.",
                            tradition.as_str()
                        ),
                    };
                    let row = SpellAdvancement {
                        affected_spell: None,
                        varies_by_tradition: self.traditions.len() > 1,
                        field: description().into(),
                        archetype: Some(self.entry.clone()),
                        level: None,
                        tradition: Some(tradition),
                        mode: Some(mode),
                        journal: None,
                        effect: Effect::Contribution {
                            rule: SpellContribution {
                                trigger: Trigger::PriorSlotCasting,
                                ..contribution(
                                    SpellOrigin::PreviousCastingSource,
                                    if mode == CastingMode::Prepared {
                                        Op::ChoosePreparation {
                                            pool: Pool::CommonOrAccess,
                                            count: 1,
                                            slot_rank: Rank::Cantrip,
                                            learned_rank: Rank::Cantrip,
                                            limit: atlas_domain::PreparationTerms::None,
                                        }
                                    } else {
                                        Op::ChooseRepertoire {
                                            pool: Pool::CommonOrAccess,
                                            amount: Amount::Choose {
                                                minimum: 1,
                                                maximum: 1,
                                                distinct: true,
                                            },
                                            learned_rank: Rank::Cantrip,
                                            limit: atlas_domain::RepertoireTerms::None,
                                        }
                                    },
                                )
                            },
                        },
                        written: format!(
                            "Learn 1 additional {} cantrip. {benefit}",
                            tradition.as_str()
                        ),
                    };
                    result.push(super::schedule(
                        Some(level),
                        vec![(Advancement::Spell(row), Some(condition))],
                    ));
                }
            }
        }
        (result, unresolved)
    }
}
#[derive(Clone)]
pub(super) struct PreparedPath {
    pub(super) grants: Vec<Grant>,
    pub(super) unresolved: Vec<SpellAdvancement>,
    learning: Option<SpellLearning>,
}

fn effects(grants: &[Grant]) -> impl Iterator<Item = (&atlas_domain::Step, &SpellAdvancement)> {
    grants.iter().flat_map(|g| &g.steps).flat_map(|step| {
        step.effects.iter().filter_map(move |effect| {
            if let atlas_domain::Effect::Advancement(effect) = effect
                && let Advancement::Spell(spell) = effect.as_ref()
            {
                Some((step, spell))
            } else {
                None
            }
        })
    })
}

impl SpellAdvancementPreparation {
    // Check actual generated steps, including earlier tiers that a focused
    // query need not load itself. Never infer a new pick from capacity.
    pub(super) fn prepare_paths(&mut self) -> Result<(), String> {
        for (key, row) in &self.evidence.rows {
            let Some(path) = &row.path else { continue };
            let level = row
                .threshold
                .ok_or_else(|| format!("Missing spellcasting level for {key}"))?;
            let links = self.path_links.remove(key).unwrap_or_default();
            let (grants, unresolved) = path.grants(self, key, &links, level, path.mode());
            self.paths.insert(
                key.clone(),
                PreparedPath {
                    grants,
                    unresolved,
                    learning: None,
                },
            );
        }
        for (key, row) in &self.evidence.rows {
            let Some(supplier) = row.path.as_ref().and_then(|p| p.supplier.as_ref()) else {
                continue;
            };
            let learning = self.declared_learning(key);
            let missing_tier = || format!("Missing prepared spellcasting tier for {key}");
            let path = self.paths.get(key).ok_or_else(missing_tier)?;
            let mut missing = None;
            for (step, slot) in
                effects(&path.grants).filter(|(_, s)| matches!(s.effect, Effect::SpellSlot { .. }))
            {
                let additions = self
                    .paths
                    .get(supplier)
                    .map_or(&[][..], |p| p.grants.as_slice());
                if !binding(step, slot, additions, learning.as_ref())
                    .map_err(|why| format!("{key} with {supplier}: {why}"))?
                {
                    let mut note = slot.clone();
                    note.effect = Effect::UnresolvedSchedule;
                    note.written = "The slots are verified. The spell learning rule could not be uniquely confirmed.".into();
                    missing = Some(note);
                    break;
                }
            }
            let path = self.paths.get_mut(key).ok_or_else(missing_tier)?;
            if let Some(note) = missing {
                path.unresolved.push(note);
            } else {
                path.learning = learning;
            }
        }
        Ok(())
    }
    pub(super) fn learning(&self, key: &RecordKey) -> Option<SpellLearning> {
        self.paths.get(key)?.learning.clone()
    }
    fn declared_learning(&self, key: &RecordKey) -> Option<SpellLearning> {
        let path = self.source(key)?.path.as_ref()?;
        let supplier = path.supplier.clone()?;
        let rule = self.source(&supplier)?.path.as_ref()?;
        Some(SpellLearning {
            supplier,
            note: rule.rank_note.clone(),
            keepsake: match path.phase {
                Phase::Basic => Some(1),
                Phase::Expert => Some(2),
                Phase::Master => Some(3),
                _ => None,
            },
            fey: rule
                .uses_eidolon()
                .then(|| rule.initial_ability.clone())
                .flatten(),
        })
    }
}

fn binding(
    step: &atlas_domain::Step,
    slot: &SpellAdvancement,
    grants: &[Grant],
    terms: Option<&SpellLearning>,
) -> Result<bool, &'static str> {
    let Some(terms) = terms else { return Ok(false) };
    let mut matches = effects(grants)
        .filter(|(_, s)| matches!(s.effect, Effect::RankAdditions { .. }))
        .peekable();
    if matches.peek().is_none() {
        return Ok(false);
    }
    let mut matches =
        matches.filter(|(candidate, s)| terms.matches_supplier(step, slot, candidate, s));
    let Some((_, s)) = matches.next() else {
        return Err("Conflicting learning source or guard");
    };
    if matches.next().is_some() {
        return Ok(false);
    }
    if terms.triggered_learning(slot, s).is_none() {
        return Err("Conflicting spell learning trigger or timing");
    }
    Ok(true)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpellLearning {
    pub supplier: RecordKey,
    note: Option<String>,
    keepsake: Option<u8>,
    fey: Option<RecordKey>,
}
impl SpellLearning {
    pub fn matches_supplier(
        &self,
        trigger: &atlas_domain::Step,
        slot: &SpellAdvancement,
        source: &atlas_domain::Step,
        addition: &SpellAdvancement,
    ) -> bool {
        addition.archetype == slot.archetype
            && addition.mode == slot.mode
            && addition.tradition == slot.tradition
            && source.condition == trigger.condition
            && source.timing.earliest_level.is_some()
            && source.timing.earliest_level <= trigger.timing.earliest_level
    }

    /// Bind a verified ongoing addition to its actual triggering slot.
    /// Storage, candidate ranks and casting capacity need not coincide.
    pub fn triggered_learning(
        &self,
        slot: &SpellAdvancement,
        addition: &SpellAdvancement,
    ) -> Option<SpellAdvancement> {
        let Effect::SpellSlot { rank, .. } = slot.effect else {
            return None;
        };
        let Effect::RankAdditions { count, pool, study } = addition.effect else {
            return None;
        };
        if addition.tradition != slot.tradition || addition.level.is_some() {
            return None;
        }
        let mut row = addition.clone();
        let (store, effect) = match study {
            RankStudy::Repertoire { filter } => (
                "repertoire",
                Effect::RepertoireAdditions {
                    count,
                    pool,
                    filter,
                    study: RepertoireStudy::Slot { rank },
                },
            ),
            RankStudy::Book { store, lower } => {
                let (name, study) = match store {
                    StudySource::Keepsake => (
                        "keepsake",
                        BookStudy::Keepsake {
                            slot: rank,
                            maximum: self.keepsake?,
                        },
                    ),
                    _ => {
                        let name = match store {
                            StudySource::Familiar => "familiar",
                            StudySource::Dirge => "dirge",
                            _ => "spellbook",
                        };
                        (
                            name,
                            if lower {
                                BookStudy::UpToSlot { rank }
                            } else {
                                BookStudy::Slot { rank }
                            },
                        )
                    }
                };
                (
                    name,
                    Effect::SpellbookAdditions {
                        store,
                        count,
                        pool,
                        study,
                    },
                )
            }
        };
        row.effect = effect;
        let terms = row.effect.pick()?;
        let rarity = if pool == Pool::Common { "common " } else { "" };
        let noun = if count == 1 { "spell" } else { "spells" };
        let range = match terms.learned_rank {
            Rank::Through { maximum } if maximum > 1 => format!("of ranks 1–{maximum}"),
            Rank::Through { maximum } => format!("of rank {maximum}"),
            _ => format!("of rank {rank}"),
        };
        let tradition = row.tradition?.as_str();
        row.written = format!("Add {count} {rarity}{tradition} {noun} {range} to your {store}.");
        if terms.change != Change::Familiar
            && !terms.filter.includes_repertoire_gifts()
            && let Some(text) = self.note.as_deref()
        {
            row.written.push(' ');
            row.written.push_str(text);
        }

        Some(row)
    }
    /// A summoner dedication omits the initial eidolon ability. Acquiring
    /// it later can widen the same selection, never the slot or pick count.
    pub fn fey_archetype_option(
        &self,
        advancement: &Advancement,
        condition: Option<&atlas_domain::ActivationCondition>,
    ) -> Option<(&RecordKey, Advancement, atlas_domain::ActivationCondition)> {
        use atlas_domain::{ActivationCondition as When, GrantOption};
        let Advancement::Spell(spell) = advancement else {
            return None;
        };
        if spell.tradition != Some(SpellTradition::Primal) || spell.archetype.is_none() {
            return None;
        }
        let mut extended = spell.clone();
        let Effect::RepertoireAdditions { filter, .. } = &mut extended.effect else {
            return None;
        };
        *filter = Filter::FeyGift;
        let ability = self.fey.as_ref()?;
        let branch = When::All(vec![
            condition?.clone(),
            sources::guard(GrantOption::Feature, "fey-eidolon"),
            sources::guard(GrantOption::Feat, "initial-eidolon-ability"),
        ]);
        Some((ability, Advancement::Spell(extended), branch))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn only_a_unique_compatible_and_timely_supplier_can_teach_the_spell() {
        let prep = super::super::pinned();
        let tier = &prep.paths[&RecordKey::parse("feats-srd:PMckhnGYMyiwUNiL").unwrap()];
        let terms = tier.learning.as_ref().unwrap();
        let (step, slot) = effects(&tier.grants)
            .find(|(_, s)| matches!(s.effect, Effect::SpellSlot { .. }))
            .unwrap();
        let check = |grants: &[Grant]| binding(step, slot, grants, Some(terms));
        let mut grants = prep.paths[&terms.supplier].grants.clone();
        assert_eq!(check(&grants), Ok(true));
        assert_eq!(check(&[]), Ok(false));
        assert_eq!(check(&[grants.clone(), grants.clone()].concat()), Ok(false));
        for stage in grants.iter_mut().flat_map(|g| &mut g.steps) {
            stage.timing.earliest_level = Some(20);
        }
        assert!(check(&grants).is_err());
        let mut other = step.clone();
        other.condition = Some(atlas_domain::ActivationCondition::Test(
            atlas_domain::GuardTest::Capability {
                test: Guard::Restriction {
                    text: "Different prerequisite".into(),
                },
            },
        ));
        assert!(
            binding(
                &other,
                slot,
                &prep.paths[&terms.supplier].grants,
                Some(terms)
            )
            .is_err()
        );
    }
}
