//! Spell acquisitions consume verified schedule milestones. Daily rows remain totals.
use super::{
    sources::{self, Kind, SourceRule, choose, rule},
    *,
};
use crate::progression::{class_sources::ClassCasting, timing};
use atlas_domain::{
    SpellAmount as Amount, SpellChange as Change, SpellLimit as Limit, SpellOrigin,
    SpellPool as Pool, SpellRank as Rank, SpellRule, SpellTrigger as Trigger,
};
struct Benefits<'a> {
    source: &'a SourceRule,
    provider: Option<u8>,
    grants: &'a mut Vec<Grant>,
    unresolved: &'a mut Vec<SpellAdvancement>,
}
impl Benefits<'_> {
    fn add(&mut self, level: Option<u8>, mut terms: SpellRule, text: impl Into<String>) {
        if terms.trigger == Trigger::DailyPreparations {
            terms.duration = atlas_domain::SpellDuration::UntilPreparation;
        }
        let tradition = terms.tradition();
        let stage = SpellAdvancement {
            field: description().into(),
            level,
            tradition,
            mode: match terms.origin {
                SpellOrigin::Innate { .. } => None,
                _ => tradition.map(|t| {
                    if t == SpellTradition::Arcane {
                        CastingMode::Prepared
                    } else {
                        CastingMode::Repertoire
                    }
                }),
            },
            archetype: match self.source.kind {
                Kind::Breadth | Kind::SpontaneousArchetype => {
                    RecordKey::parse(&format!("feats-srd:{BARD}")).ok()
                }
                Kind::PreparedArchetype => RecordKey::parse(&format!("feats-srd:{WIZARD}")).ok(),
                _ => None,
            },
            effect: Effect::Rule { rule: terms },
            journal: None,
            written: text.into(),
        };
        if terms.change == Change::Unknown {
            self.unresolved.push(stage);
            return;
        }
        let mut grant = schedule(self.provider, vec![(Advancement::Spell(stage), None)]);
        grant.steps[0].condition =
            if self.source.kind == Kind::Expansion && tradition == Some(SpellTradition::Occult) {
                Some(sources::class_guard("bard"))
            } else {
                self.source.condition(terms.limit)
            };
        self.grants.push(grant);
    }
    fn class(&mut self, table: &ClassCasting) {
        let wizard = self.source.kind == Kind::Wizard;
        let origin = self.source.origin();
        let destination = if wizard {
            Change::Book
        } else {
            Change::Repertoire
        };
        let list = if wizard { "arcane" } else { "occult" };
        let book = if wizard { "spellbook" } else { "repertoire" };
        let pick = |count, rank, trigger| SpellRule {
            pool: Pool::CommonOrAccess,
            amount: choose(count),
            learned_rank: rank,
            trigger,
            ..rule(origin, destination)
        };
        let (cantrips, first) = if wizard { (10, 5) } else { (5, 2) };
        self.add(
            None,
            pick(cantrips, Rank::Cantrip, Trigger::Acquisition),
            format!("Choose {cantrips} {list} cantrips for your {book}."),
        );
        self.add(
            None,
            pick(first, Rank::Exact { rank: 1 }, Trigger::Acquisition),
            format!("Choose {first} rank-1 {list} spells for your {book}."),
        );
        self.add(
            None,
            SpellRule {
                learned_rank: Rank::Cantrip,
                cast_rank: Rank::HalfLevelUp,
                ..rule(origin, Change::Heighten)
            },
            "Cantrips automatically heighten to half your level, rounded up.",
        );
        if wizard {
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    slot_rank: Rank::EachAvailable,
                    learned_rank: Rank::Printed,
                    ..rule(origin, Change::Preparation)
                },
                "Prepare spells from your book in available slots of their rank or higher.",
            );
            self.add(
                None,
                SpellRule {
                    trigger: Trigger::LearningSuccess,
                    pool: Pool::ChosenSource,
                    limit: Limit::SuccessfulCheckAndInstruction,
                    ..rule(origin, Change::Learned)
                },
                "Learn a Spell can add an arcane spell to your book independently of leveling.",
            );
        } else {
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::LevelWithLearning,
                    amount: Amount::Replace { count: 1 },
                    learned_rank: Rank::SameAsReplaced,
                    limit: Limit::SameRankIncludingCantrip,
                    ..rule(origin, Change::Swap)
                },
                "When gaining a level and learning spells, you may swap one eligible repertoire spell for another of the same rank, including a cantrip.",
            );
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::Retraining,
                    ..rule(origin, Change::Swap)
                },
                "You can also retrain repertoire spells during downtime.",
            );
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    limit: Limit::SignatureVersions,
                    ..rule(origin, Change::Heighten)
                },
                "Learn a heightened version at its own rank unless signature rules apply.",
            );
        }
        for pair in table.levels.windows(2) {
            let [before, now] = pair else { continue };
            if wizard {
                let Some(i) = now.slots.iter().rposition(|s| s.count > 0) else {
                    continue;
                };
                let maximum = (i + 1) as u8;
                self.add(
                    Some(now.level),
                    pick(2, Rank::Through { maximum }, Trigger::Level),
                    format!("Add 2 arcane spells to your book from ranks with slots, up to rank {maximum}."),
                );
            } else {
                for (i, total) in now.slots.iter().take(9).enumerate() {
                    let count = total
                        .count
                        .saturating_sub(before.slots.get(i).map_or(0, |s| s.count));
                    if count == 0 {
                        continue;
                    }
                    let rank = (i + 1) as u8;
                    self.add(
                        Some(now.level),
                        SpellRule {
                            learned_rank: Rank::Exact { rank },
                            ..pick(
                                count,
                                Rank::Through { maximum: rank },
                                Trigger::OrdinarySlot,
                            )
                        },
                        format!("Add {count} rank-{rank} occult {} to your repertoire. You can choose a heightened version.", if count == 1 { "spell" } else { "spells" }),
                    );
                }
            }
        }
    }
    fn prepare(&mut self, table: Option<&ClassCasting>) {
        use Kind::*;
        let src = self.source;
        let base = |c| rule(src.origin(), c);
        let tenth = Rank::Exact { rank: 10 };
        if let Some(text) = &src.unresolved {
            self.add(
                None,
                SpellRule {
                    limit: Limit::Disputed,
                    ..base(Change::Unknown)
                },
                text,
            )
        }
        match src.kind {
            Wizard | Bard => {
                if let Some(table) = table {
                    self.class(table)
                }
            }
            School | Trunk | Runelord | Elemental => {
                for (slot_rank, text) in [(Rank::Cantrip, "Prepare 1 additional curriculum cantrip."), (Rank::EachAvailable, "Prepare 1 additional curriculum spell per available rank through rank 9. It can be a curriculum spell learned elsewhere.")] {
                    self.add(
                        None,
                        SpellRule {
                            pool: src.pool(),
                            amount: Amount::Add { count: 1 },
                            slot_rank,
                            limit: Limit::CurriculumSlot,
                            ..base(Change::Capacity)
                        },
                        text,
                    );
                }
                if src.kind == Elemental {
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::ElementTrait,
                            amount: choose(1),
                            learned_rank: Rank::Cantrip,
                            ..base(Change::Book)
                        },
                        "Choose 1 accessible cantrip with your element’s trait.",
                    );
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::ElementTrait,
                            amount: choose(2),
                            learned_rank: Rank::Exact { rank: 1 },
                            ..base(Change::Book)
                        },
                        "Choose 2 accessible rank-1 spells with your element’s trait.",
                    );
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::ElementTrait,
                            amount: choose(1),
                            trigger: Trigger::NewRank,
                            learned_rank: Rank::EachAvailable,
                            ..base(Change::Book)
                        },
                        "Choose 1 curriculum spell when you gain a new rank.",
                    );
                    for (rank, limit) in [(1, Limit::InitialSchool), (3, Limit::AdvancedSchool)] {
                        self.add(
                            None,
                            SpellRule {
                                pool: Pool::ElementTrait,
                                listed_rank: Rank::Exact { rank },
                                limit,
                                cast_rank: Rank::HalfLevelUp,
                                ..base(Change::Focus)
                            },
                            format!("Use the rank-{rank} focus spell of your chosen element."),
                        );
                    }
                }
            }
            Unified => {
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::CommonOrAccess,
                        amount: choose(1),
                        learned_rank: Rank::Exact { rank: 1 },
                        ..base(Change::Book)
                    },
                    "Add 1 extra rank-1 spell to your book. This school has no curriculum.",
                );
                self.add(
                    None,
                    SpellRule {
                        limit: Limit::OncePerRank,
                        slot_rank: Rank::EachAvailable,
                        amount: Amount::Replace { count: 1 },
                        ..base(Change::Recall)
                    },
                    "Drain Bonded Item once per day for each rank you can cast, recalling a spell of that rank.",
                );
            }
            Signature => {
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::Known,
                        amount: choose(1),
                        learned_rank: Rank::EachAvailable,
                        limit: Limit::SignatureVersions,
                        ..base(Change::Signature)
                    },
                    "Choose 1 signature spell per accessible repertoire rank. Cast higher versions and lower versions down to the printed minimum without learning each separately.",
                );
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::Known,
                        amount: Amount::Replace { count: 1 },
                        learned_rank: Rank::SameAsReplaced,
                        trigger: Trigger::Retraining,
                        ..base(Change::Signature)
                    },
                    "Reassign within the same rank when swapping a signature spell or by retraining.",
                );
            }
            Composition => {
                self.add(
                    None,
                    SpellRule {
                        amount: Amount::Minimum { count: 1 },
                        trigger: Trigger::FirstFocus,
                        limit: Limit::FocusCap { maximum: 3 },
                        ..base(Change::FocusPool)
                    },
                    "Start a shared focus pool with 1 point. Composition cantrips cost no Focus Points.",
                );
            }
            Archwizard | Magnum => {
                if src.kind == Magnum {
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::Common,
                            learned_rank: tenth,
                            amount: choose(2),
                            limit: Limit::RankTen,
                            ..base(Change::Repertoire)
                        },
                        "Add 2 common rank-10 occult spells to your repertoire.",
                    )
                }
                self.add(
                    None,
                    SpellRule {
                        slot_rank: tenth,
                        limit: Limit::RankTen,
                        ..base(Change::Restriction)
                    },
                    "The class table includes 1 rank-10 slot. Exclude it from ordinary extra slots and slot-free casting.",
                );
            }
            ArchwizardMight | Encore => self.add(
                None,
                SpellRule {
                    slot_rank: tenth,
                    amount: Amount::Add { count: 1 },
                    limit: Limit::RankTen,
                    ..base(Change::Capacity)
                },
                "Gain a second rank-10 slot.",
            ),
            Substitution => self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::Substitution { minutes: 10 },
                    amount: Amount::Replace { count: 1 },
                    slot_rank: Rank::SameAsReplaced,
                    limit: Limit::InterruptedRetainsOriginal,
                    ..base(Change::Substitution)
                },
                "Spend 10 minutes to replace 1 prepared spell from your book. Interruption leaves the original prepared.",
            ),
            Blending => {
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::AvailableSlots,
                        trigger: Trigger::DailyPreparations,
                        amount: Amount::Exchange {
                            input: 2,
                            output: 1,
                        },
                        limit: Limit::SameRankInputs {
                            maximum_increase: 2,
                        },
                        ..base(Change::Exchange)
                    },
                    "Trade 2 same-rank slots for 1 slot up to 2 ranks higher, within ranks you can cast. Each bonus rank must differ.",
                );
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::AvailableSlots,
                        trigger: Trigger::DailyPreparations,
                        amount: Amount::Exchange {
                            input: 1,
                            output: 2,
                        },
                        slot_rank: Rank::Cantrip,
                        limit: Limit::OneSlotOnly,
                        ..base(Change::Exchange)
                    },
                    "Alternatively, trade 1 slot for 2 extra cantrips.",
                );
            }
            Staff => {
                for rank in [Rank::Cantrip, Rank::Exact { rank: 1 }] {
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::Known,
                            amount: choose(1),
                            learned_rank: rank,
                            ..base(Change::Casting)
                        },
                        if rank == Rank::Cantrip { "Put 1 cantrip from your book in the staff." } else { "Put 1 rank-1 spell from your book in the staff." },
                    )
                }
            }
            Breadth => {
                for change in [Change::Capacity, Change::Repertoire] {
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::ChosenSource,
                            amount: Amount::Add { count: 1 },
                            limit: Limit::ExcludeHighest { count: 2 },
                            ..base(change)
                        },
                        if change == Change::Capacity {
                            "Add 1 bard archetype slot per rank except the two highest."
                        } else {
                            "Add 1 bard archetype repertoire spell per rank except the two highest."
                        },
                    )
                }
            }
            Studious => self.add(
                None,
                SpellRule {
                    pool: Pool::CommonOrAccess,
                    amount: choose(1),
                    learned_rank: Rank::Cantrip,
                    cast_rank: Rank::HalfLevelUp,
                    limit: Limit::AtWill,
                    ..base(Change::Innate)
                },
                "Choose 1 arcane cantrip to cast at will as an innate spell.",
            ),
            Learn => {
                for change in [Change::LearnPermission, Change::Learned] {
                    self.add(
                        None,
                        SpellRule {
                            pool: Pool::ChosenSource,
                            limit: Limit::SuccessfulCheckAndInstruction,
                            trigger: if change == Change::Learned {
                                Trigger::LearningSuccess
                            } else {
                                Trigger::Acquisition
                            },
                            ..base(change)
                        },
                        if change == Change::Learned {
                            "Success allows learning under your casting source’s rules."
                        } else {
                            "Requires the appropriate tradition and skill, instruction or writing, time and materials."
                        },
                    )
                }
            }
            Expansion => {
                self.add(
                    None,
                    SpellRule {
                        slot_rank: Rank::Cantrip,
                        amount: Amount::Add { count: 2 },
                        ..base(Change::Capacity)
                    },
                    "Prepare 2 additional cantrips each day as a wizard.",
                );
                let mut bard = rule(
                    SpellOrigin::Class {
                        tradition: SpellTradition::Occult,
                    },
                    Change::Repertoire,
                );
                bard.amount = choose(2);
                bard.learned_rank = Rank::Cantrip;
                bard.pool = Pool::CommonOrAccess;
                self.add(None, bard, "Add 2 bard cantrips from your spell list to your repertoire.");
            }
            Split => self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    slot_rank: Rank::Highest { offset: 1 },
                    amount: choose(2),
                    limit: Limit::TwoPreparedOneCast,
                    ..base(Change::Preparation)
                },
                "Prepare 2 spells in one slot below your highest rank. Casting one expends both preparations.",
            ),
            Potential => self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    cast_rank: Rank::SlotMinus { ranks: 2 },
                    amount: Amount::Replace { count: 1 },
                    limit: Limit::TwoRanksBelow,
                    ..base(Change::Casting)
                },
                "Reserve 1 slot. Pick a book spell when casting, at a rank 2 below the slot.",
            ),
            Prodigy => self.add(
                None,
                SpellRule {
                    limit: Limit::CriticalFailureAsFailure,
                    ..base(Change::LearnPermission)
                },
                "Treat a critical failure to Learn a Spell as a failure.",
            ),
            Reprepare => self.add(
                None,
                SpellRule {
                    trigger: Trigger::Substitution { minutes: 10 },
                    pool: Pool::Prepared,
                    slot_rank: Rank::Through { maximum: 4 },
                    limit: Limit::NoDuration,
                    ..base(Change::Preparation)
                },
                "Reprepare a spell cast today, rank 4 or lower with no duration. Spell Substitution also allows a different spell without a duration. The slot retains that restriction until daily preparations.",
            ),
            ExtraMuse => self.add(
                None,
                SpellRule {
                    limit: Limit::QualificationOnly,
                    ..base(Change::Restriction)
                },
                "A different muse qualifies you for feats without granting its spell.",
            ),
            PreparedArchetype | SpontaneousArchetype if src.threshold == Some(2) => self.add(
                None,
                SpellRule {
                    limit: Limit::QualificationOnly,
                    ..base(Change::Restriction)
                },
                if src.kind == PreparedArchetype {
                    "Your school qualifies you for feats. It supplies no curriculum or school spell."
                } else {
                    "Your muse qualifies you for feats. It supplies no muse spell."
                },
            ),
            Advanced => self.add(
                None,
                SpellRule {
                    limit: Limit::AdvancedSchool,
                    pool: Pool::ChosenSource,
                    cast_rank: Rank::HalfLevelUp,
                    ..base(Change::Focus)
                },
                "Gain the advanced focus spell from the school you chose.",
            ),
            _ => {}
        }
        if matches!(
            src.kind,
            School | Unified | Runelord | Trunk | Elemental | Composition
        ) {
            self.add(
                None,
                SpellRule {
                    trigger: Trigger::Cast,
                    limit: Limit::FocusCost { points: 1 },
                    cast_rank: Rank::HalfLevelUp,
                    ..base(Change::Casting)
                },
                "A non-cantrip focus spell costs 1 Focus Point.",
            );
            self.add(
                None,
                SpellRule {
                    trigger: Trigger::Recovery,
                    limit: Limit::Refocus,
                    amount: Amount::Add { count: 1 },
                    ..base(Change::FocusPool)
                },
                "Refocus restores 1 point. Daily preparations restore the pool.",
            );
        }
        if matches!(src.kind, School | Unified | Runelord | Trunk | Elemental) {
            self.add(None,SpellRule{amount:Amount::Minimum{count:1},trigger:Trigger::FirstFocus,limit:Limit::FocusCap{maximum:3},..base(Change::FocusPool)},"An initial school spell starts a shared focus pool of 1. Focus spells heighten to half your level, rounded up.");
        }
    }
}
impl SpellAdvancementPreparation {
    pub fn benefits(
        &self,
        record: &SourceBackedRecord,
        table: Option<&ClassCasting>,
        grants: &mut Vec<Grant>,
        unresolved: &mut Vec<SpellAdvancement>,
    ) {
        if let Some(source) = sources::source(record.key()) {
            Benefits {
                source,
                provider: timing::provider_level(record),
                grants,
                unresolved,
            }
            .prepare(table)
        }
    }
}
