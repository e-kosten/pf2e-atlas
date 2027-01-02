//! Scheduled class acquisitions and replacements. Keep ordinary slots, extra slots and repertoire picks separate.
use super::*;

impl Benefits<'_> {
    pub(super) fn class(&mut self, table: &ClassCasting, tradition: SpellTradition) {
        let origin = SpellOrigin::Class { tradition };
        let list = tradition.as_str();
        let owner = self.source.class_name.as_deref();
        let (destination, book, cantrips, first) = match owner {
            Some("Wizard") => (Change::Book, "spellbook", 10, 5),
            Some("Bard") => (Change::Repertoire, "repertoire", 5, 2),
            Some("Magus") => (Change::Book, "spellbook", 8, 5),
            Some("Necromancer") => (Change::Dirge, "dirge", 8, 4),
            Some("Witch") => (Change::Familiar, "familiar", 10, 5),
            Some("Sorcerer") => (Change::Repertoire, "repertoire", 4, 2),
            Some("Summoner") => (Change::Repertoire, "repertoire", 5, 1),
            Some("Oracle") => (Change::Repertoire, "repertoire", 5, 3),
            Some("Psychic") => (Change::Repertoire, "repertoire", 3, 1),
            Some("Cleric" | "Animist" | "Druid") => {
                self.add(
                    None,
                    SpellRule {
                        trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                        pool: Pool::CommonOrAccessAndLearned,
                        slot_rank: Rank::EachAvailable,
                        learned_rank: Rank::Printed,
                        ..rule(origin, Change::Preparation)
                    },
                    format!("Prepare common {list} spells in slots of their rank or higher. Other {list} spells require both access and successful use of Learn a Spell."),
                );
                if owner == Some("Animist") {
                    self.initial_focus(1);
                    self.add(
                        None,
                        SpellRule {
                            trigger: Trigger::Attunement,
                            duration: atlas_domain::SpellDuration::WhileAttuned,
                            pool: Pool::ChosenSource,
                            limit: Limit::AttunedSignature,
                            learned_rank: Rank::EachAvailable,
                            ..rule(origin, Change::Signature)
                        },
                        "All spells from attuned apparitions are signature spells in the separate apparition repertoire.",
                    );
                }
                return;
            }
            _ => return,
        };
        let pick = |count, rank, trigger| SpellRule {
            // Starting dirge picks need only access. Later additions also
            // require learning, even when the eligible rank has not changed.
            pool: if destination == Change::Dirge && trigger == Trigger::Level {
                Pool::CommonOrAccessAndLearned
            } else {
                Pool::CommonOrAccess
            },
            recipient: if destination == Change::Familiar {
                atlas_domain::SpellRecipient::Familiar
            } else {
                atlas_domain::SpellRecipient::Caster
            },
            amount: choose(count),
            learned_rank: rank,
            trigger,
            ..rule(origin, destination)
        };

        self.add(
            None,
            pick(cantrips, Rank::Cantrip, Trigger::Acquisition),
            format!("Choose {cantrips} {list} cantrips for your {book}."),
        );
        let noun = if first == 1 { "spell" } else { "spells" };
        self.add(
            None,
            pick(first, Rank::Exact { rank: 1 }, Trigger::Acquisition),
            format!("Choose {first} rank-1 {list} {noun} for your {book}."),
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
        if destination != Change::Repertoire {
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    slot_rank: Rank::EachAvailable,
                    learned_rank: Rank::Printed,
                    ..rule(origin, Change::Preparation)
                },
                format!(
                    "Prepare spells from your {book} in available slots of their rank or higher."
                ),
            );
            // Familiar (Witch) owns both independent learning methods.
            // Preparing from that familiar never teaches the caster a spell.
            if destination != Change::Familiar {
                self.add(
                    None,
                    SpellRule {
                        trigger: Trigger::LearningSuccess,
                        pool: Pool::ChosenSource,
                        limit: Limit::SuccessfulCheckAndInstruction,
                        ..rule(origin, Change::Learned)
                    },
                    format!(
                        "Learn a Spell can add a spell to your {book} independently of leveling."
                    ),
                );
            }
        } else {
            use atlas_domain::ProtectedSpellOrigin;
            let (limit, exception) = match owner {
                Some("Sorcerer") => (
                    Limit::ProtectedRepertoire {
                        origin: ProtectedSpellOrigin::Bloodline,
                    },
                    " You can’t swap out bloodline spells.",
                ),
                Some("Summoner") => (
                    Limit::ProtectedRepertoire {
                        origin: ProtectedSpellOrigin::Link,
                    },
                    " You can’t swap out link spells.",
                ),
                _ => (Limit::SameRankIncludingCantrip, ""),
            };
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::LevelWithLearning,
                    amount: Amount::Replace {
                        count: 1,
                    },
                    learned_rank: Rank::SameAsReplaced,
                    limit,
                    ..rule(origin, Change::Swap)
                },
                format!("When gaining a level and learning spells, you may swap one eligible repertoire spell for another of the same rank, including a cantrip.{exception}"),
            );
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::Retraining,
                    limit: match limit {
                        Limit::ProtectedRepertoire { .. } => limit,
                        _ => Limit::None,
                    },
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
            let [before, now] = pair else {
                continue;
            };
            if destination != Change::Repertoire {
                let Some(i) = now.slots.iter().rposition(|s| s.count > 0) else {
                    continue;
                };
                let maximum = (i + 1) as u8;
                self.add(
                    Some(now.level),
                    pick(
                        2,
                        Rank::Through {
                            maximum,
                        },
                        Trigger::Level,
                    ),
                    format!("Add 2 {list} spells to your {book} from ranks with slots, up to rank {maximum}."),
                );
            } else {
                for (i, total) in now.slots.iter().take(9).enumerate() {
                    let count = total
                        .count
                        .saturating_sub(before.slots.get(i).map_or(0, |s| s.count));
                    // A bloodline gift occupies the first addition at each new rank.
                    let count = if owner == Some("Sorcerer")
                        && before.slots.get(i).is_none_or(|s| s.count == 0)
                    {
                        count.saturating_sub(1)
                    } else {
                        count
                    };
                    if count == 0 {
                        continue;
                    }
                    let rank = (i + 1) as u8;
                    self.add(
                        Some(now.level),
                        SpellRule {
                            learned_rank: Rank::Exact {
                                rank,
                            },
                            ..pick(
                                count,
                                Rank::Through {
                                    maximum: rank,
                                },
                                Trigger::OrdinarySlot,
                            )
                        },
                        format!(
                            "Add {count} rank-{rank} {list} {} to your repertoire. You can choose a heightened version.",
                            if count == 1 {
                                "spell"
                            } else {
                                "spells"
                            }
                        ),
                    );
                }
            }
        }
    }
    /// The source hash binds the order and values to the originating ChoiceSet.
    /// These mutually exclusive answers feed the same class tradition guard
    /// as a fixed-tradition provider. They grant no spells on their own.
    pub(super) fn tradition_choice(&mut self) {
        use atlas_domain::{ActivationCondition, GuardTest};
        for (option, &tradition) in self.source.tradition_options.iter().enumerate() {
            let choice = ActivationCondition::Test(GuardTest::Choice {
                producer: 0,
                option,
                value: tradition.as_str().into(),
                label: Some(format!("{tradition:?}")),
                label_token: None,
                parent: None,
            });
            let guard = match self.source.condition(Limit::None) {
                Some(class) => ActivationCondition::All(vec![class, choice]),
                None => choice,
            };
            self.qualified(
                None,
                SpellRule {
                    pool: Pool::ChosenSource,
                    ..rule(SpellOrigin::Class { tradition }, Change::List)
                },
                format!(
                    "Use the {} tradition for your summoner spells.",
                    tradition.as_str()
                ),
                Some(guard),
                None,
                None,
            );
        }
    }
    pub(super) fn expand_cantrips(&mut self) {
        use SpellTradition::*;
        use atlas_domain::{ActivationCondition, ClassTraditionSource};
        self.qualified(
            None,
            SpellRule {
                slot_rank: Rank::Cantrip,
                amount: Amount::Add { count: 2 },
                ..rule(SpellOrigin::PreviousCastingSource, Change::Capacity)
            },
            "Prepare 2 additional cantrips each day as a cleric, magus, witch or wizard.",
            Some(ActivationCondition::Any(
                ["cleric", "magus", "witch", "wizard"]
                    .map(sources::class_guard)
                    .into(),
            )),
            None,
            None,
        );
        for (class, tradition) in [
            ("bard", Occult),
            ("psychic", Occult),
            ("oracle", Divine),
            ("sorcerer", Arcane),
            ("sorcerer", Divine),
            ("sorcerer", Occult),
            ("sorcerer", Primal),
        ] {
            self.qualified(
                None,
                SpellRule {
                    amount: choose(2),
                    learned_rank: Rank::Cantrip,
                    pool: Pool::CommonOrAccess,
                    ..rule(
                        SpellOrigin::Class {
                            tradition,
                        },
                        Change::Repertoire,
                    )
                },
                if class=="psychic" { "As a psychic, add two occult cantrips to your repertoire.".into() } else if class == "sorcerer" {
                    "Add 2 sorcerer cantrips from your spell list to your repertoire. Your bloodline determines the tradition.".into()
                } else {
                    format!("Add 2 {class} cantrips from your spell list to your repertoire.")
                },
                Some(sources::class_guard(class)),
                (class == "sorcerer").then_some(ClassTraditionSource::Bloodline), None,
            );
        }
    }
    pub(super) fn replacement_slots(&mut self) {
        let base = rule(self.source.origin(), Change::Capacity);
        self.add(
            None,
            SpellRule {
                amount: Amount::Total {
                    count: 5,
                },
                slot_rank: Rank::Cantrip,
                ..base
            },
            "Prepare five cantrips. The battle creed replaces your ordinary cleric slots and Divine Font. You don’t gain Miraculous Spell.",
        );
        // Each row replaces the previous ordinary slot distribution. Below
        // these two ranks, former slots count only for prerequisites.
        for (level, rank, count, next_lower) in
            [(1, 1, 1, 0), (2, 1, 2, 0), (3, 2, 1, 2), (4, 2, 2, 2)]
                .into_iter()
                .chain((3..=9).map(|rank| (rank * 2 - 1, rank, 2, 2)))
        {
            let lower = if rank == 1 {
                String::new()
            } else {
                format!(" and {next_lower} at rank {}", rank - 1)
            };
            let noun = if count == 1 { "slot" } else { "slots" };
            self.add(
                (level > 1).then_some(level),
                SpellRule {
                    amount: Amount::Total { count },
                    slot_rank: Rank::Exact { rank },
                    limit: Limit::ReplacementSlots { next_lower },
                    ..base
                },
                format!("{count} {noun} at rank {rank}{lower}."),
            );
        }
        self.add(
            Some(5),
            SpellRule {
                limit: Limit::QualificationOnly,
                slot_rank: Rank::Highest { offset: 1 },
                ..rule(self.source.origin(), Change::Restriction)
            },
            "You still qualify as able to cast at lower ranks when those slots are lost.",
        );
    }

    pub(super) fn font_slots(&mut self, battle: bool) {
        let (limit, restriction) = if battle {
            (
                Limit::BattleFont,
                "for Bane or Bless. Use your class DC for these battle auras, even from ordinary slots.",
            )
        } else {
            (
                Limit::FontPermission,
                "for Heal or Harm as permitted by your deity. If both are allowed, choose once. Only divine intervention can change this choice.",
            )
        };
        for (level, count) in [(None, 4), (Some(5), 5), (Some(15), 6)] {
            self.add(
                level,
                SpellRule {
                    amount: Amount::Total { count },
                    pool: Pool::Named,
                    limit,
                    slot_rank: Rank::Highest { offset: 0 },
                    ..rule(self.source.origin(), Change::Capacity)
                },
                format!("{count} additional slots at your highest cleric rank {restriction}"),
            );
        }
    }

    pub(super) fn divine_access(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        self.add(
            None,
            SpellRule {
                pool: Pool::ChosenSource,
                amount: Amount::Choose {
                    minimum: 0,
                    maximum: 3,
                    distinct: true,
                },
                listed_rank: Rank::EachAvailable,
                limit: Limit::DivineAccess,
                ..base(Change::List)
            },
            "Choose one deity that grants a domain of your mystery. Add up to 3 of that deity’s cleric spells to your list.",
        );
        self.add(
            None,
            SpellRule {
                pool: Pool::ChosenSource,
                trigger: Trigger::NewRank,
                learned_rank: Rank::EachAvailable,
                limit: Limit::DivineAccess,
                ..base(Change::Repertoire)
            },
            "Add each selected spell to your repertoire as soon as you can cast its rank. An existing spell gives no extra pick.",
        );
    }

    pub(super) fn attunement(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        let Some(count) = self.source.attunement_count() else {
            return;
        };
        self.add(
            None,
            SpellRule {
                pool: Pool::ChosenSource,
                trigger: Trigger::Attunement,
                duration: atlas_domain::SpellDuration::WhileAttuned,
                amount: Amount::Total {
                    count,
                },
                limit: Limit::RequiresAttunement,
                ..base(Change::Repertoire)
            },
            format!("At level {}, attune to {count} different apparitions during daily preparations. Each contributes its spells as you gain the appropriate ranks.", self.source.threshold.unwrap_or(1)),
        );
        if count > 2 {
            self.add(
                None,
                SpellRule {
                    amount: Amount::Add { count: 1 },
                    limit: Limit::FocusCap { maximum: 3 },
                    ..base(Change::FocusPool)
                },
                "Increase your focus pool by 1, up to 3 points.",
            );
        }
        if count == 2 {
            self.add(
                None,
                SpellRule {
                    pool: Pool::ChosenSource,
                    trigger: Trigger::Attunement,
                    duration: atlas_domain::SpellDuration::WhileAttuned,
                    amount: choose(1),
                    limit: Limit::PrimaryApparition,
                    cast_rank: Rank::HalfLevelUp,
                    ..base(Change::Focus)
                },
                "By default, choose one primary apparition. Each primary apparition grants its vessel spell. You can change your selection when you Refocus.",
            );
            self.add(
                None,
                SpellRule {
                    pool: Pool::ChosenSource,
                    trigger: Trigger::Dispersal,
                    limit: Limit::RequiresAttunement,
                    ..base(Change::Withdrawal)
                },
                "Dispersal removes only that apparition’s gifts until you attune again. If it was primary, choose another remaining apparition.",
            );
        }
    }

    pub(super) fn tenth_rank(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
        let tenth = Rank::Exact { rank: 10 };
        if self.source.kind == Kind::Magnum {
            for tradition in self.source.traditions() {
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::Common,
                        learned_rank: tenth,
                        amount: choose(2),
                        limit: Limit::RankTen,
                        ..rule(SpellOrigin::Class { tradition }, Change::Repertoire)
                    },
                    format!(
                        "Add 2 common rank-10 {} spells to your repertoire.",
                        tradition.as_str()
                    ),
                )
            }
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

    pub(super) fn signature_spells(&mut self) {
        let origin = self.source.origin();
        let base = |change| rule(origin, change);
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
}
