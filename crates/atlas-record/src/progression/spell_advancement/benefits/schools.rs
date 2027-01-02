//! A curriculum can supply named spellbook picks, focus spells and restricted slots.
use super::*;

impl Benefits<'_> {
    pub(super) fn curriculum(&mut self) {
        let origin = self.source.origin();

        for (slot_rank, text) in [
            (Rank::Cantrip, "Prepare 1 additional curriculum cantrip."),
            (
                Rank::EachAvailable,
                "Prepare 1 additional curriculum spell per available rank through rank 9. It can be a curriculum spell learned elsewhere.",
            ),
        ] {
            self.add(
                None,
                contribution(
                    origin,
                    Op::AdditionalSlots {
                        pool: self.source.pool(),
                        count: 1,
                        slot_rank,
                        limit: atlas_domain::CapacityTerms::CurriculumSlot,
                    },
                ),
                text,
            );
        }
        if self.source.kind == Kind::Elemental {
            self.add(
                None,
                contribution(
                    origin,
                    Op::Book {
                        count: 1,
                        pool: Pool::ElementTrait,
                        learned_rank: Rank::Cantrip,
                        store: atlas_domain::StudySource::Spellbook,
                    },
                ),
                "Choose 1 accessible cantrip with your element’s trait.",
            );
            self.add(
                None,
                contribution(
                    origin,
                    Op::Book {
                        count: 2,
                        pool: Pool::ElementTrait,
                        learned_rank: Rank::Exact { rank: 1 },
                        store: atlas_domain::StudySource::Spellbook,
                    },
                ),
                "Choose 2 accessible rank-1 spells with your element’s trait.",
            );
            self.add(
                None,
                SpellContribution {
                    trigger: Trigger::NewRank,
                    ..contribution(
                        origin,
                        Op::Book {
                            count: 1,
                            pool: Pool::ElementTrait,
                            learned_rank: Rank::EachAvailable,
                            store: atlas_domain::StudySource::Spellbook,
                        },
                    )
                },
                "Choose 1 curriculum spell when you gain a new rank.",
            );
            for (rank, limit) in [
                (1, atlas_domain::FocusSpell::InitialSchool),
                (3, atlas_domain::FocusSpell::AdvancedSchool),
            ] {
                self.add(
                    None,
                    contribution(
                        origin,
                        Op::ElementalFocus {
                            listed_rank: Rank::Exact { rank },
                            role: limit,
                        },
                    ),
                    format!("Use the rank-{rank} focus spell of your chosen element."),
                );
            }
        }
    }

    pub(super) fn unified(&mut self) {
        let origin = self.source.origin();

        self.add(
            None,
            contribution(
                origin,
                Op::Book {
                    count: 1,
                    pool: Pool::CommonOrAccess,
                    learned_rank: Rank::Exact { rank: 1 },
                    store: atlas_domain::StudySource::Spellbook,
                },
            ),
            "Add 1 extra rank-1 spell to your book. This school has no curriculum.",
        );
        self.add(
            None,
            contribution(
                origin,
                Op::Recall { pool: Pool::None, amount: Amount::Replace { count: 1 }, slot_rank: Rank::EachAvailable, limit: atlas_domain::RecallTerms::OncePerRank },
            ),
            "Drain Bonded Item once per day for each rank you can cast, recalling a spell of that rank.",
        );
    }

    pub(super) fn blending(&mut self) {
        let origin = self.source.origin();

        self.add(
            None,
            SpellContribution {
                trigger: Trigger::DailyPreparations,
                duration: atlas_domain::SpellDuration::UntilPreparation,
                ..contribution(
                    origin,
                    Op::BlendSlots { input: 2, maximum_increase: 2 },
                )
            },
            "Trade 2 same-rank slots for 1 slot up to 2 ranks higher, within ranks you can cast. Each bonus rank must differ.",
        );
        self.add(
            None,
            SpellContribution {
                trigger: Trigger::DailyPreparations,
                duration: atlas_domain::SpellDuration::UntilPreparation,
                ..contribution(origin, Op::SlotForCantrips { cantrips: 2 })
            },
            "Alternatively, trade 1 slot for 2 extra cantrips.",
        );
    }

    pub(super) fn staff(&mut self) {
        let origin = self.source.origin();

        for rank in [Rank::Cantrip, Rank::Exact { rank: 1 }] {
            self.add(
                None,
                contribution(
                    origin,
                    Op::CastChoice {
                        amount: Amount::Choose {
                            minimum: 1,
                            maximum: 1,
                            distinct: true,
                        },
                        pool: Pool::Known,
                        learned_rank: rank,
                        cast_rank: Rank::Unspecified,
                        limit: atlas_domain::CastingTerms::None,
                    },
                ),
                if rank == Rank::Cantrip {
                    "Put 1 cantrip from your book in the staff."
                } else {
                    "Put 1 rank-1 spell from your book in the staff."
                },
            )
        }
    }
}
