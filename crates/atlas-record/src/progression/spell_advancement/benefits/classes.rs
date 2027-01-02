//! Scheduled class acquisitions and replacements. Keep ordinary slots, extra slots and repertoire picks separate.
use super::*;
use atlas_domain::{BookStudy, RepertoireStudy, SpellListFilter as Filter, StudySource};

impl Benefits<'_> {
    fn class_effect(
        &mut self,
        tradition: SpellTradition,
        level: Option<u8>,
        effect: Effect,
        written: String,
    ) {
        let stage = SpellAdvancement {
            affected_spell: None,
            varies_by_tradition: self.source.alternatives || self.source.selector.is_some(),
            field: description().into(),
            level,
            tradition: Some(tradition),
            mode: self.source.mode,
            archetype: None,
            effect,
            journal: None,
            written,
        };
        self.emit(stage, self.source.condition(None), self.source.selector);
    }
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
                self.class_effect(tradition, None, Effect::PrepareFromList, format!("Prepare common {list} spells in slots of their rank or higher. Other {list} spells require both access and successful use of Learn a Spell."));
                if owner == Some("Animist") {
                    self.initial_focus(1);
                    self.add(
                        None,
                        SpellContribution {
                            trigger: Trigger::Attunement,
                            duration: atlas_domain::SpellDuration::WhileAttuned,
                            ..contribution(
                                origin,
                                Op::Signature {
                                    pool: Pool::ChosenSource,
                                    amount: Amount::Permission,
                                    listed_rank: Rank::Unspecified,
                                    learned_rank: Rank::EachAvailable,
                                    limit: atlas_domain::SignatureTerms::AttunedSignature,
                                },
                            )
                        },
                        "All spells from attuned apparitions are signature spells in the separate apparition repertoire.",
                    );
                }
                return;
            }
            _ => return,
        };
        let store = match destination {
            Change::Book => Some(StudySource::Spellbook),
            Change::Dirge => Some(StudySource::Dirge),
            Change::Familiar => Some(StudySource::Familiar),
            _ => None,
        };
        let start = |count, cantrip| match store {
            Some(store) => Effect::SpellbookAdditions {
                store,
                count,
                pool: Pool::CommonOrAccess,
                study: if cantrip {
                    BookStudy::Cantrips
                } else {
                    BookStudy::FirstRank
                },
            },
            None => Effect::RepertoireAdditions {
                count,
                pool: Pool::CommonOrAccess,
                filter: Filter::Ordinary,
                study: if cantrip {
                    RepertoireStudy::Cantrips
                } else {
                    RepertoireStudy::FirstRank
                },
            },
        };
        self.class_effect(
            tradition,
            None,
            start(cantrips, true),
            format!("Choose {cantrips} {list} cantrips for your {book}."),
        );
        let noun = if first == 1 { "spell" } else { "spells" };
        self.class_effect(
            tradition,
            None,
            start(first, false),
            format!("Choose {first} rank-1 {list} {noun} for your {book}."),
        );
        self.class_effect(
            tradition,
            None,
            Effect::HeightenCantrips,
            "Cantrips automatically heighten to half your level, rounded up.".into(),
        );
        if let Some(store) = store {
            self.class_effect(
                tradition,
                None,
                Effect::PrepareKnown { store },
                format!(
                    "Prepare spells from your {book} in available slots of their rank or higher."
                ),
            );
            // A witch teaches the familiar through its own learning methods.
            if store != StudySource::Familiar {
                self.class_effect(
                    tradition,
                    None,
                    Effect::LearnInto { store },
                    format!(
                        "Learn a Spell can add a spell to your {book} independently of leveling."
                    ),
                );
            }
        } else {
            use atlas_domain::ProtectedSpellOrigin;
            let (protected, exception) = match owner {
                Some("Sorcerer") => (
                    Some(ProtectedSpellOrigin::Bloodline),
                    " You can’t swap out bloodline spells.",
                ),
                Some("Summoner") => (
                    Some(ProtectedSpellOrigin::Link),
                    " You can’t swap out link spells.",
                ),
                _ => (None, ""),
            };
            self.class_effect(
                tradition,
                None,
                Effect::SwapOnLearning { protected },
                format!("When gaining a level and learning spells, you may swap one eligible repertoire spell for another of the same rank, including a cantrip.{exception}"),
            );
            self.class_effect(
                tradition,
                None,
                Effect::RetrainRepertoire { protected },
                "You can also retrain repertoire spells during downtime.".into(),
            );
            self.class_effect(
                tradition,
                None,
                Effect::LearnHeightenedUnlessSignature,
                "Learn a heightened version at its own rank unless signature rules apply.".into(),
            );
        }
        for pair in table.levels.windows(2) {
            let [before, now] = pair else {
                continue;
            };
            if let Some(store) = store {
                let Some(i) = now.slots.iter().rposition(|s| s.count > 0) else {
                    continue;
                };
                let maximum = (i + 1) as u8;
                self.class_effect(
                    tradition,
                    Some(now.level),
                    Effect::SpellbookAdditions {
                        store,
                        count: 2,
                        study: BookStudy::Level { maximum },
                        pool: if store == StudySource::Dirge {
                            Pool::CommonOrAccessAndLearned
                        } else {
                            Pool::CommonOrAccess
                        },
                    },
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
                    self.class_effect(
                        tradition,
                        Some(now.level),
                        Effect::RepertoireAdditions {
                            count,
                            pool: Pool::CommonOrAccess,
                            study: RepertoireStudy::OrdinarySlot { rank },
                            filter: Filter::Ordinary,
                        },
                        format!("Add {count} rank-{rank} {list} {} to your repertoire. You can choose a heightened version.", if count == 1 { "spell" } else { "spells" }),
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
            let guard = match self.source.condition(None) {
                Some(class) => ActivationCondition::All(vec![class, choice]),
                None => choice,
            };
            self.qualified(
                None,
                contribution(
                    SpellOrigin::Class { tradition },
                    Op::List {
                        pool: Pool::ChosenSource,
                        amount: Amount::Permission,
                        listed_rank: Rank::Unspecified,
                        limit: atlas_domain::ListTerms::None,
                    },
                ),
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
            contribution(
                SpellOrigin::PreviousCastingSource,
                Op::AdditionalSlots {
                    pool: Pool::None,
                    count: 2,
                    slot_rank: Rank::Cantrip,
                    limit: atlas_domain::CapacityTerms::None,
                },
            ),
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
                contribution(
                    SpellOrigin::Class { tradition },
                    Op::ChooseRepertoire {
                        pool: Pool::CommonOrAccess,
                        amount: Amount::Choose {
                            minimum: 2,
                            maximum: 2,
                            distinct: true,
                        },
                        learned_rank: Rank::Cantrip,
                        limit: atlas_domain::RepertoireTerms::None,
                    },
                ),
                if class == "psychic" {
                    "As a psychic, add two occult cantrips to your repertoire.".into()
                } else if class == "sorcerer" {
                    "Add 2 sorcerer cantrips from your spell list to your repertoire. Your bloodline determines the tradition.".into()
                } else {
                    format!("Add 2 {class} cantrips from your spell list to your repertoire.")
                },
                Some(sources::class_guard(class)),
                (class == "sorcerer").then_some(ClassTraditionSource::Bloodline),
                None,
            );
        }
    }
    pub(super) fn replacement_slots(&mut self) {
        self.add(
            None,
            contribution(
                self.source.origin(),
                Op::TotalSlots {
                    pool: Pool::None,
                    count: 5,
                    slot_rank: Rank::Cantrip,
                    limit: atlas_domain::CapacityTerms::None,
                },
            ),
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
                contribution(
                    self.source.origin(),
                    Op::ReplaceSlots {
                        count,
                        slot_rank: Rank::Exact { rank },
                        next_lower,
                    },
                ),
                format!("{count} {noun} at rank {rank}{lower}."),
            );
        }
        self.add(
            Some(5),
            contribution(
                self.source.origin(),
                Op::Restriction {
                    pool: Pool::None,
                    slot_rank: Rank::Highest { offset: 1 },
                    limit: atlas_domain::RestrictionTerms::QualificationOnly,
                },
            ),
            "You still qualify as able to cast at lower ranks when those slots are lost.",
        );
    }

    pub(super) fn font_slots(&mut self, battle: bool) {
        use atlas_domain::FontPermission;
        let permission = if battle {
            FontPermission::BattleAura
        } else {
            FontPermission::DeityChoice
        };
        for (level, count) in [(None, 4), (Some(5), 5), (Some(15), 6)] {
            self.fixed(
                level,
                Effect::FontSlots { count, permission },
                None,
                format!("{count} additional slots at your highest cleric rank."),
            );
        }
    }

    pub(super) fn divine_access(&mut self) {
        let origin = self.source.origin();

        self.add(
            None,
            contribution(
                origin,
                Op::List {
                    pool: Pool::ChosenSource,
                    amount: Amount::Choose {
                        minimum: 0,
                        maximum: 3,
                        distinct: true,
                    },
                    listed_rank: Rank::EachAvailable,
                    limit: atlas_domain::ListTerms::DivineAccess,
                },
            ),
            "Choose one deity that grants a domain of your mystery. Add up to 3 of that deity’s cleric spells to your list.",
        );
        self.add(
            None,
            SpellContribution {
                trigger: Trigger::NewRank,
                ..contribution(
                    origin,
                    Op::Repertoire {
                        pool: Pool::ChosenSource,
                        amount: Amount::Permission,
                        learned_rank: Rank::EachAvailable,
                        limit: atlas_domain::RepertoireTerms::DivineAccess,
                    },
                )
            },
            "Add each selected spell to your repertoire as soon as you can cast its rank. An existing spell gives no extra pick.",
        );
    }

    pub(super) fn attunement(&mut self) {
        let origin = self.source.origin();

        let Some(count) = self.source.resolved.attunements else {
            return;
        };
        self.add(
            None,
            SpellContribution {
                trigger: Trigger::Attunement,
                duration: atlas_domain::SpellDuration::WhileAttuned,
                ..contribution(origin, Op::Attunements { count })
            },
            format!("At level {}, attune to {count} different apparitions during daily preparations. Each contributes its spells as you gain the appropriate ranks.", self.source.threshold.unwrap_or(1)),
        );
        if self.source.threshold != Some(1) {
            self.add(
                None,
                contribution(
                    origin,
                    Op::IncreasePool {
                        count: 1,
                        maximum: 3,
                    },
                ),
                "Increase your focus pool by 1, up to 3 points.",
            );
        }
        if count == 2 {
            self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Attunement,
                    duration: atlas_domain::SpellDuration::WhileAttuned,
                    ..contribution(
                        origin,
                        Op::PrimaryApparitions {
                            amount: Amount::Choose {
                                minimum: 1,
                                maximum: 1,
                                distinct: true,
                            },
                        },
                    )
                },
                "By default, choose one primary apparition. Each primary apparition grants its vessel spell. You can change your selection when you Refocus.",
            );
            self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Dispersal,
                    ..contribution(
                        origin,
                        Op::Withdrawal {
                            pool: Pool::ChosenSource,
                            limit: atlas_domain::WithdrawalTerms::RequiresAttunement,
                        },
                    )
                },
                "Dispersal removes only that apparition’s gifts until you attune again. If it was primary, choose another remaining apparition.",
            );
        }
    }

    pub(super) fn tenth_rank(&mut self) {
        let origin = self.source.origin();

        let tenth = Rank::Exact { rank: 10 };
        if self.source.kind == Kind::Magnum {
            for tradition in self.source.traditions() {
                self.class_effect(
                    tradition,
                    None,
                    Effect::RepertoireAdditions {
                        count: 2,
                        pool: Pool::Common,
                        study: RepertoireStudy::TenthRank,
                        filter: Filter::Ordinary,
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
            contribution(
                origin,
                Op::Restriction {
                    pool: Pool::None,
                    slot_rank: tenth,
                    limit: atlas_domain::RestrictionTerms::RankTen,
                },
            ),
            "The class table includes 1 rank-10 slot. Exclude it from ordinary extra slots and slot-free casting.",
        );
    }

    pub(super) fn signature_spells(&mut self) {
        self.fixed(None, Effect::SignaturePerRank, None, "Choose 1 signature spell per accessible repertoire rank. Cast higher versions and lower versions down to the printed minimum without learning each separately.".into());
        self.fixed(
            None,
            Effect::ReassignSignatureAtSameRank,
            None,
            "Reassign within the same rank when swapping a signature spell or by retraining."
                .into(),
        );
    }
}
