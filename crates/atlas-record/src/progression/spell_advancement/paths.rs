//! A tier supplies capacity. Its learning rule belongs to one identified
//! source and may be narrower than either the tradition or the slot rank.
use super::*;
use atlas_domain::{
    CapabilityGuard as Guard, SpellChange as Change, SpellLimit as Limit, SpellOrigin,
    SpellPool as Pool, SpellRank as Rank, SpellRule, SpellTrigger as Trigger,
};
use serde::Deserialize;
use sources::{choose, rule};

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
/// The entry point determines which casting history supplies a cantrip.
/// Later tier feats grant ordinary spells, without the entry attack condition.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum EntryCasting {
    WithoutSlots,
    AdditionalWhenCasting,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Gifts {
    ConsciousMind,
    Mystery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Path {
    pub entry: RecordKey,
    pub supplier: Option<RecordKey>,
    phase: Phase,
    gifts: Option<Gifts>,
    pub(super) initial_ability: Option<RecordKey>,
    track: Track,
    traditions: Vec<SpellTradition>,
    selector: Option<atlas_domain::ClassTraditionSource>,
    restriction: Option<String>,
    #[serde(default)]
    lower: bool,
    #[serde(default)]
    common_only: bool,
    #[serde(default)]
    cold: bool,
    entry_casting: Option<EntryCasting>,
    #[serde(default)]
    linked: bool,
    #[serde(default)]
    cantrips: u8,
    #[serde(default)]
    extra_slots: bool,
}
impl Path {
    pub(super) fn uses_eidolon(&self) -> bool {
        self.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
    }
    pub(super) fn fixed(&self) -> Option<SpellTradition> {
        match self.traditions.as_slice() {
            [t] => Some(*t),
            _ => None,
        }
    }
    fn grants_bloodline_options(&self) -> bool {
        self.selector == Some(atlas_domain::ClassTraditionSource::Bloodline)
            && self.track == Track::Repertoire
    }
    fn granted_options(&self) -> Limit {
        if self.grants_bloodline_options() {
            return Limit::BloodlineGiftPool;
        }
        // Expert and master slots use the exact Basic feat's rule. An
        // Oracle Dedication cantrip has no such mystery exception.
        let gifts = self
            .supplier
            .as_ref()
            .and_then(sources::source)
            .and_then(|r| r.path.as_ref())
            .and_then(|p| p.gifts);
        match gifts {
            Some(Gifts::ConsciousMind) => Limit::ConsciousMindGiftPool,
            Some(Gifts::Mystery) => Limit::MysteryGiftPool,
            None => Limit::None,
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
        record: &SourceBackedRecord,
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
                evidence = prepared(record, vec![], description(), &state.resolver)
                    .and_then(|c| state.section(&c, &heading))
                    .filter(|(_, p)| checked_schedule(base, p))
                    .map(|(e, _)| e);
                if evidence.is_none() {
                    return (
                        vec![],
                        vec![SpellAdvancement {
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
            let guard = if self.entry_casting == Some(EntryCasting::WithoutSlots) {
                Some(Guard::Restriction {
                    text: format!(
                        "If you don’t already cast spells from spell slots and choose the {} tradition.",
                        tradition.as_str()
                    ),
                })
            } else {
                self.guard(tradition)
            };
            let origin = SpellOrigin::Archetype { tradition };
            let mut stages = vec![];
            let mut add = |effect, at: Option<u8>, note: String| {
                let written = match &self.restriction {
                    Some(r) => format!("{note} {r}"),
                    None => note,
                };
                let row = SpellAdvancement {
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
            let (destination, store) = match self.track {
                Track::Prepare => (Change::Preparation, "prepared spells"),
                Track::Repertoire => (Change::Repertoire, "repertoire"),
                Track::Dirge => (Change::Dirge, "dirge"),
                Track::Familiar => (Change::Familiar, "familiar"),
                Track::Book => (Change::Book, "spellbook"),
                Track::Keepsake => (Change::Book, "keepsake"),
            };
            if self.cantrips > 0 {
                let count = self.cantrips;
                if self.track != Track::Prepare {
                    let cantrip = SpellRule {
                        trigger: if self.entry_casting == Some(EntryCasting::WithoutSlots) {
                            Trigger::WithoutSlotCasting
                        } else {
                            Trigger::Acquisition
                        },
                        pool: if self.entry_casting.is_some() {
                            Pool::CommonOrAccess
                        } else if self.track == Track::Repertoire {
                            Pool::CommonOrLearned
                        } else {
                            Pool::Common
                        },
                        learned_rank: Rank::Cantrip,
                        limit: if self.entry_casting.is_some() {
                            Limit::SpellAttack
                        } else if self.grants_bloodline_options() {
                            Limit::BloodlineGiftPool
                        } else {
                            Limit::None
                        },
                        amount: choose(count),
                        recipient: if self.track == Track::Familiar {
                            atlas_domain::SpellRecipient::Familiar
                        } else {
                            atlas_domain::SpellRecipient::Caster
                        },
                        ..rule(origin, destination)
                    };
                    add(
                        Effect::Rule { rule: cantrip },
                        None,
                        if self.entry_casting.is_some() {
                            format!(
                                "Choose 1 {} cantrip requiring a spell attack roll for your {store}.",
                                tradition.as_str()
                            )
                        } else {
                            let noun = if count == 1 { "cantrip" } else { "cantrips" };
                            let rarity = if cantrip.pool == Pool::Common {
                                "common "
                            } else {
                                ""
                            };
                            format!(
                                "Choose {count} {rarity}{} {noun} for your {store}.",
                                tradition.as_str()
                            )
                        },
                    );
                }
                if self.track != Track::Repertoire {
                    let count = if self.track == Track::Familiar { 1 } else { 2 };
                    add(
                        Effect::PrepareCantrips { count },
                        None,
                        if count == 1 {
                            "Prepare 1 cantrip each day.".into()
                        } else {
                            format!("Prepare {count} cantrips each day.")
                        },
                    );
                }
            }
            if let Some((slots, ordinal)) = schedule {
                if self.phase == Phase::Basic && self.supplier.as_ref() == Some(record.key()) {
                    let count = match self.track {
                        Track::Repertoire => 1,
                        Track::Keepsake => 3,
                        _ => 2,
                    };
                    let effect = if self.track == Track::Repertoire {
                        Effect::RepertoireAdditions { count }
                    } else {
                        Effect::SpellbookAdditions { count }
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
                    unresolved.push(SpellAdvancement{field:description().into(),archetype:Some(self.entry.clone()),level:None,tradition:Some(tradition),mode:Some(mode),effect:Effect::UnresolvedSchedule,journal:evidence.clone(),written:"The provider starts later than the standard Basic schedule. Confirm how earlier milestones apply on entry.".into()});
                }
            }
            if self.phase == Phase::Breadth || self.extra_slots {
                let except = if self.extra_slots { 0 } else { 2 };
                add(
                    Effect::SlotCapacity {
                        increase: 1,
                        except_highest_ranks: except,
                    },
                    None,
                    if except == 0 {
                        "One additional slot at every rank in this archetype.".into()
                    } else {
                        "One additional slot at each archetype rank except its two highest.".into()
                    },
                );
                if self.track == Track::Repertoire && self.phase == Phase::Breadth {
                    add(
                        Effect::Rule {
                            rule: SpellRule {
                                amount: atlas_domain::SpellAmount::Add { count: 1 },
                                learned_rank: Rank::EachAvailable,
                                pool: Pool::ChosenSource,
                                limit: Limit::ExcludeHighest { count: 2 },
                                trigger: Trigger::NewRank,
                                ..rule(origin, Change::Repertoire)
                            },
                        },
                        None,
                        "One additional repertoire spell at each affected rank.".into(),
                    );
                }
            }
            if !stages.is_empty() {
                result.push(super::schedule(Some(level), stages));
            }
            if self.entry_casting == Some(EntryCasting::AdditionalWhenCasting) {
                // "One additional cantrip" belongs to the existing casting source.
                // Only the dedication’s first cantrip requires an attack roll.
                for (mode, change, casting, benefit) in [
                    (
                        CastingMode::Prepared,
                        Change::Preparation,
                        "prepare",
                        "Prepare it in addition to your usual cantrips each day.",
                    ),
                    (
                        CastingMode::Repertoire,
                        Change::Repertoire,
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
                        field: description().into(),
                        archetype: Some(self.entry.clone()),
                        level: None,
                        tradition: Some(tradition),
                        mode: Some(mode),
                        journal: None,
                        effect: Effect::Rule {
                            rule: SpellRule {
                                trigger: Trigger::PriorSlotCasting,
                                amount: choose(1),
                                learned_rank: Rank::Cantrip,
                                slot_rank: if mode == CastingMode::Prepared {
                                    Rank::Cantrip
                                } else {
                                    Rank::Unspecified
                                },
                                pool: Pool::CommonOrAccess,
                                ..rule(SpellOrigin::PreviousCastingSource, change)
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
impl SpellAdvancementPreparation {
    pub fn prepares_from_book(entry: &RecordKey) -> bool {
        sources::source(entry)
            .is_some_and(|s| s.path.as_ref().is_some_and(|p| p.track == Track::Book))
    }

    pub fn varies_by_tradition(key: &RecordKey) -> bool {
        sources::source(key).is_some_and(|s| {
            s.alternatives
                || s.selector.is_some()
                || s.path.as_ref().is_some_and(|p| p.traditions.len() > 1)
        })
    }
    /// Bind a verified ongoing addition to its actual triggering slot.
    /// Storage, candidate ranks and casting capacity need not coincide.
    pub fn triggered_learning(
        provider: &RecordKey,
        slot: &SpellAdvancement,
        addition: &SpellAdvancement,
    ) -> Option<SpellAdvancement> {
        let path = sources::source(provider)?.path.as_ref()?;
        let Effect::SpellSlot { rank, .. } = slot.effect else {
            return None;
        };
        let (change, count) = match (path.track, &addition.effect) {
            (Track::Repertoire, Effect::RepertoireAdditions { count }) => {
                (Change::Repertoire, *count)
            }
            (Track::Dirge, Effect::SpellbookAdditions { count }) => (Change::Dirge, *count),
            (Track::Familiar, Effect::SpellbookAdditions { count }) => (Change::Familiar, *count),
            (Track::Book | Track::Keepsake, Effect::SpellbookAdditions { count }) => {
                (Change::Book, *count)
            }
            _ => return None,
        };
        let learned_rank = if path.track == Track::Keepsake {
            Rank::Through {
                maximum: match path.phase {
                    Phase::Basic => 1,
                    Phase::Expert => 2,
                    Phase::Master => 3,
                    _ => return None,
                },
            }
        } else if path.lower {
            Rank::Through { maximum: rank }
        } else {
            Rank::Exact { rank }
        };
        let mut row = addition.clone();
        let terms = SpellRule {
            learned_rank,
            slot_rank: Rank::Exact { rank },
            amount: choose(count),
            recipient: if path.track == Track::Familiar {
                atlas_domain::SpellRecipient::Familiar
            } else {
                atlas_domain::SpellRecipient::Caster
            },
            pool: if path.cold {
                Pool::CommonOrAccess
            } else if path.track == Track::Repertoire && !path.common_only {
                Pool::CommonOrLearned
            } else {
                Pool::Common
            },
            limit: if path.cold {
                Limit::Cold
            } else {
                path.granted_options()
            },
            trigger: Trigger::NewRank,
            ..rule(
                SpellOrigin::Archetype {
                    tradition: row.tradition?,
                },
                change,
            )
        };
        let store = match path.track {
            Track::Repertoire => "repertoire",
            Track::Dirge => "dirge",
            Track::Familiar => "familiar",
            Track::Keepsake => "keepsake",
            Track::Book => "spellbook",
            Track::Prepare => return None,
        };
        let rarity = if terms.pool == Pool::Common {
            "common "
        } else {
            ""
        };
        let noun = if count == 1 { "spell" } else { "spells" };
        let range = match learned_rank {
            Rank::Through { maximum } if maximum > 1 => format!("of ranks 1–{maximum}"),
            Rank::Through { maximum } => format!("of rank {maximum}"),
            _ => format!("of rank {rank}"),
        };
        let tradition = row.tradition?.as_str();
        row.written = format!("Add {count} {rarity}{tradition} {noun} {range} to your {store}.");
        if path.track != Track::Familiar
            && !terms.limit.includes_repertoire_gifts()
            && let Some(text) = &path.restriction
        {
            row.written.push(' ');
            row.written.push_str(text);
        }
        row.effect = Effect::Rule { rule: terms };
        Some(row)
    }
    /// A summoner dedication omits the initial eidolon ability. Acquiring
    /// it later can widen the same selection, never the slot or pick count.
    pub fn fey_archetype_option(
        provider: &RecordKey,
        advancement: &Advancement,
        condition: Option<&atlas_domain::ActivationCondition>,
    ) -> Option<(
        &'static RecordKey,
        Advancement,
        atlas_domain::ActivationCondition,
    )> {
        use atlas_domain::{ActivationCondition as When, GrantOption};
        let Advancement::Spell(spell) = advancement else {
            return None;
        };
        let Effect::Rule { mut rule } = spell.effect else {
            return None;
        };
        if spell.tradition != Some(SpellTradition::Primal)
            || spell.archetype.is_none()
            || rule.change != Change::Repertoire
            || !rule.is_list_pick()
        {
            return None;
        }
        let path = sources::source(Self::supplier(provider)?)?.path.as_ref()?;
        if !path.uses_eidolon() {
            return None;
        }
        let ability = path.initial_ability.as_ref()?;
        let branch = When::All(vec![
            condition?.clone(),
            sources::guard(GrantOption::Feature, "fey-eidolon"),
            sources::guard(GrantOption::Feat, "initial-eidolon-ability"),
        ]);
        let mut extended = spell.clone();
        rule.limit = Limit::FeyGift;
        extended.effect = Effect::Rule { rule };
        Some((ability, Advancement::Spell(extended), branch))
    }
    pub fn supplier(key: &RecordKey) -> Option<&'static RecordKey> {
        sources::source(key)?.path.as_ref()?.supplier.as_ref()
    }
}
