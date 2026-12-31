//! A curriculum can supply named spellbook picks, focus spells and restricted slots.
use super::*;

impl Benefits<'_> {
    pub(super) fn curriculum(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        for (slot_rank, text) in [
            (Rank::Cantrip, "Prepare 1 additional curriculum cantrip."),
            (
                Rank::EachAvailable,
                "Prepare 1 additional curriculum spell per available rank through rank 9. It can be a curriculum spell learned elsewhere.",
            ),
        ] {
            self.add(
                None,
                SpellRule {
                    pool: self.source.pool(),
                    amount: Amount::Add { count: 1 },
                    slot_rank,
                    limit: Limit::CurriculumSlot,
                    ..base(Change::Capacity)
                },
                text,
            );
        }
        if self.source.kind == Kind::Elemental {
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

    pub(super) fn unified(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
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
                amount: Amount::Replace {
                    count: 1,
                },
                ..base(Change::Recall)
            },
            "Drain Bonded Item once per day for each rank you can cast, recalling a spell of that rank.",
        );
    }

    pub(super) fn blending(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        self.add(
            None,
            SpellRule {
                pool: Pool::AvailableSlots,
                trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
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
                duration: atlas_domain::SpellDuration::UntilPreparation,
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

    pub(super) fn staff(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        for rank in [Rank::Cantrip, Rank::Exact { rank: 1 }] {
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    amount: choose(1),
                    learned_rank: rank,
                    ..base(Change::Casting)
                },
                if rank == Rank::Cantrip {
                    "Put 1 cantrip from your book in the staff."
                } else {
                    "Put 1 rank-1 spell from your book in the staff."
                },
            )
        }
    }
}
