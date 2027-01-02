//! Spell acquisitions consume verified schedule milestones. Daily rows remain totals.
use super::{
    sources::{self, Kind, Member, SourceRule, contribution},
    *,
};
use crate::progression::{class_sources::ClassCasting, timing};
use atlas_domain::SpellOperation as Op;
use atlas_domain::{
    FocusSpell as F, SpellAmount as Amount, SpellChange as Change, SpellContribution, SpellOrigin,
    SpellPool as Pool, SpellRank as Rank, SpellTrigger as Trigger,
};
mod classes;
mod schools;

struct Benefits<'a> {
    source: &'a SourceRule,
    provider: Option<u8>,
    grants: &'a mut Vec<Grant>,
    unresolved: &'a mut Vec<SpellAdvancement>,
}
impl Benefits<'_> {
    fn fixed(
        &mut self,
        level: Option<u8>,
        effect: Effect,
        affected_spell: Option<RecordKey>,
        written: String,
    ) {
        let stage = SpellAdvancement {
            affected_spell,
            field: description().into(),
            level,
            tradition: self.source.tradition,
            varies_by_tradition: false,
            mode: self.source.mode,
            archetype: None,
            journal: None,
            effect,
            written,
        };
        self.grants.push(schedule(
            self.provider,
            vec![(Advancement::Spell(stage), None)],
        ));
    }

    fn add(&mut self, level: Option<u8>, terms: SpellContribution, text: impl Into<String>) {
        self.qualified(
            level,
            terms,
            text,
            self.source.condition(sources::focus_role(terms.operation)),
            self.source.selector,
            None,
        );
    }

    fn qualified(
        &mut self,
        level: Option<u8>,
        terms: SpellContribution,
        text: impl Into<String>,
        condition: Option<atlas_domain::ActivationCondition>,
        selector: Option<atlas_domain::ClassTraditionSource>,
        event: Option<&sources::Supplement>,
    ) {
        let tradition = terms.tradition();
        let text = text.into();
        let stage = SpellAdvancement {
            affected_spell: event
                .and_then(|e| e.member)
                .map(|n| self.source.resolved.spells[n.get() - 1].clone()),
            varies_by_tradition: self.source.alternatives || self.source.selector.is_some(),
            field: if self.source.kind == Kind::TraditionChoice {
                "/system/rules/0/choices"
            } else {
                description()
            }
            .into(),
            level,
            tradition,
            mode: match self.source.kind {
                Kind::Expansion => Some(if terms.operation.change() == Change::Capacity {
                    CastingMode::Prepared
                } else {
                    CastingMode::Repertoire
                }),
                _ => event.and_then(|e| e.mode).or(self.source.mode),
            },
            archetype: self.source.path.as_ref().map(|p| p.entry.clone()),
            effect: Effect::Contribution { rule: terms },
            journal: None,
            written: text,
        };
        if terms.operation.change() == Change::Unknown {
            self.unresolved.push(stage);
            return;
        }
        self.emit(stage, condition, selector);
    }
    fn emit(
        &mut self,
        stage: SpellAdvancement,
        condition: Option<atlas_domain::ActivationCondition>,
        selector: Option<atlas_domain::ClassTraditionSource>,
    ) {
        let tradition = stage.tradition;
        let spell_stage = stage.clone();
        let mut grant = schedule(self.provider, vec![(Advancement::Spell(stage), None)]);
        use atlas_domain::ActivationCondition as When;
        let mut conditions = condition.into_iter().collect::<Vec<_>>();
        if (self.source.alternatives || matches!(spell_stage.effect, Effect::Adaptation { .. }))
            && let Some(t) = tradition
        {
            let branch = if let Some(provider) = &self.source.adapted_from {
                When::Test(atlas_domain::GuardTest::PriorSelection {
                    providers: vec![provider.to_string()],
                    flag: "alternate-tradition".into(),
                    value: t.as_str().into(),
                })
            } else if self.source.resolved.innate_sources.is_empty()
                || matches!(
                    self.source.innate,
                    Some(sources::InnatePrior::DifferentTradition)
                )
            {
                atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::Capability {
                    test: atlas_domain::CapabilityGuard::Restriction {
                        text: format!("If this selection uses the {} tradition.", t.as_str()),
                    },
                })
            } else {
                atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::PriorSelection {
                    providers: self
                        .source
                        .resolved
                        .innate_sources
                        .iter()
                        .filter(|(_, lists)| lists.contains(&t))
                        .map(|(provider, _)| provider.to_string())
                        .collect(),
                    flag: "innate-tradition".into(),
                    value: t.as_str().into(),
                })
            };
            conditions.push(branch);
        }
        if let Some(selector) = selector
            && let Some(tradition) = tradition
        {
            let guard =
                atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::Capability {
                    test: atlas_domain::CapabilityGuard::ClassTradition {
                        source: selector,
                        tradition,
                    },
                });
            conditions.push(guard);
        }
        grant.steps[0].condition = if conditions.len() > 1 {
            Some(When::All(conditions))
        } else {
            conditions.pop()
        };
        if selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
            && tradition == Some(SpellTradition::Primal)
            && matches!(spell_stage.effect, Effect::RepertoireAdditions { .. })
        {
            use atlas_domain::{ActivationCondition as When, GrantOption};
            let fey = sources::guard(GrantOption::Feature, "fey-eidolon");
            if let Some(guard) = grant.steps[0].condition.take() {
                grant.steps[0].condition = Some(When::All(vec![
                    guard.clone(),
                    When::Not(Box::new(fey.clone())),
                ]));
                let alternate = When::All(vec![guard, fey]);
                let mut stage = spell_stage;
                if let Effect::RepertoireAdditions { filter, .. } = &mut stage.effect {
                    *filter = atlas_domain::SpellListFilter::FeyGift;
                }
                let mut branch = schedule(self.provider, vec![(Advancement::Spell(stage), None)]);
                branch.steps[0].condition = Some(alternate);
                self.grants.push(branch);
            }
        }
        self.grants.push(grant);
    }
    fn initial_focus(&mut self, count: u8) {
        self.add(
            None,
            SpellContribution {
                trigger: Trigger::FirstFocus,
                ..contribution(self.source.origin(), Op::StartPool { count, maximum: 3 })
            },
            format!(
                "Start with {count} Focus {} in a shared pool of up to 3.",
                if count == 1 { "Point" } else { "Points" }
            ),
        );
    }
    fn adaptation(&mut self) {
        use atlas_domain::{AdaptedSpell::*, SpellTradition::*};
        let prior = self.source.adapted_from.is_some();
        let first = self.grants.len();
        let mut add = |effect, tradition: Option<SpellTradition>, mode, text: &str| {
            self.emit(
                SpellAdvancement {
                    affected_spell: None,
                    varies_by_tradition: tradition.is_some(),
                    field: description().into(),
                    level: None,
                    tradition,
                    mode,
                    archetype: None,
                    effect: Effect::Adaptation { effect },
                    journal: None,
                    written: text.to_owned(),
                },
                None,
                None,
            );
        };
        if prior {
            for tradition in [Arcane, Divine, Occult, Primal] {
                add(
                    ChooseCantripOrFirstFromPrior,
                    Some(tradition),
                    None,
                    "Choose one cantrip or rank-1 spell from the same tradition as Adapted Cantrip. Cast it using your class tradition.",
                );
            }
        } else {
            add(
                ChooseOtherCantrip,
                None,
                None,
                "Choose a cantrip from another tradition. Cast it using your class tradition. When swapping or retraining, you can change the alternate tradition.",
            );
        }
        add(
            PrepareAsClass,
            None,
            Some(CastingMode::Prepared),
            "If you prepare spells, you can prepare this spell using your class tradition.",
        );
        add(
            ReplaceSameRank,
            None,
            Some(CastingMode::Repertoire),
            "If you have a repertoire, replace one spell of the same rank with this one.",
        );
        if prior {
            add(
                ForbidHeighteningAndSignatureAtFirstRank,
                None,
                None,
                "For a rank-1 choice, you cannot prepare or learn heightened versions or select it as a signature spell.",
            );
        }
        self.combine_steps(first);
    }
    fn combine_steps(&mut self, first: usize) {
        for branch in self.grants.split_off(first + 1) {
            self.grants[first].steps.extend(branch.steps);
        }
    }
    fn prepare(&mut self, table: Option<&ClassCasting>) {
        use Kind::*;
        let src = self.source;

        let tenth = Rank::Exact { rank: 10 };
        if let Some(text) = &src.unresolved {
            self.add(None, contribution(src.origin(), Op::Unresolved), text)
        }
        match src.focus_pool {
            Some(sources::FocusPool::Start) => self.initial_focus(1),
            Some(sources::FocusPool::Increase) => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::IncreasePool {
                        count: 1,
                        maximum: 3,
                    },
                ),
                "Increase your focus pool by 1, to a maximum of 3.",
            ),
            Some(sources::FocusPool::Refocus) => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Recovery,
                    ..contribution(
                        src.origin(),
                        Op::RefillPool {
                            method: atlas_domain::FocusRefill::Refocus,
                        },
                    )
                },
                "When you Refocus, regain all your Focus Points instead of 1.",
            ),
            None => {}
        }
        for event in &src.effects {
            let terms = event.terms(src.origin());
            if src.alternatives && terms.pick().is_some() && terms.tradition().is_none() {
                use SpellTradition::*;
                let first = self.grants.len();
                for tradition in [Arcane, Divine, Occult, Primal] {
                    self.add(
                        event.level,
                        SpellContribution {
                            origin: SpellOrigin::Granted { tradition },
                            ..terms
                        },
                        event.text.clone(),
                    );
                }
                // The earlier answer selects one branch of this grant. It
                // does not award independent picks from four spell lists.
                self.combine_steps(first);
                continue;
            }
            self.qualified(
                event.level,
                terms,
                event.text.clone(),
                src.event_condition(event, terms),
                src.selector,
                Some(event),
            );
        }
        match src.kind {
            Path | Benefit => {}
            Adaptation => self.adaptation(),
            TraditionChoice => self.tradition_choice(),
            Casting => {
                if let Some(table) = table {
                    for tradition in src.traditions() {
                        self.class(table, tradition)
                    }
                }
            }
            Familiar => {
                for (limit, text) in [
                    (
                        atlas_domain::LearnedTerms::ConsumeWrittenSpell { minutes: 60 },
                        "Your familiar can learn a spell from your tradition by consuming a written copy over 1 hour. Use a scroll or a copy prepared with Learn a Spell.",
                    ),
                    (atlas_domain::LearnedTerms::OtherWitchFamiliar, "Use Learn a Spell at the usual cost to teach your familiar a spell of your tradition from another witch’s familiar. Both familiars must be present throughout. You can’t prepare directly from the other familiar."),
                ] {
                    self.add(
                        None,
                        SpellContribution {
                            recipient: atlas_domain::SpellRecipient::Familiar,
                            trigger: Trigger::LearningSuccess,
                            ..contribution(
                                src.origin(),
                                Op::Learned {
                                    pool: Pool::ChosenSource,
                                    limit,
                                },
                            )
                        },
                        text,
                    );
                }
                self.add(
                    None,
                    SpellContribution {
                        recipient: atlas_domain::SpellRecipient::Familiar,
                        trigger: Trigger::DailyPreparations,
                        duration: atlas_domain::SpellDuration::Lasting,
                        ..contribution(
                            src.origin(),
                            Op::Recall {
                                pool: Pool::Known,
                                amount: Amount::Permission,
                                slot_rank: Rank::Unspecified,
                                limit: atlas_domain::RecallTerms::None,
                            },
                        )
                    },
                    "A replacement familiar retains the prior familiar’s spells. Existing preparations survive its loss.",
                );
            }
            Fey => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::LearnPermission {
                        pool: Pool::ChosenSource,
                        limit: atlas_domain::LearnPermissionTerms::FeyGift,
                    },
                ),
                "With a fey eidolon you can also learn arcane illusion or mental spells. Cast them as primal spells.",
            ),
            Roster => {
                if src.roles.contains(&Member::Focus(F::HexChoice))
                    || src.roles.contains(&Member::Focus(F::Link))
                    || src.roles.contains(&Member::Focus(F::Conflux))
                {
                    self.initial_focus(1)
                }
                if src.roles.len() == 3 && src.roles.contains(&Member::Focus(F::Grave)) {
                    self.initial_focus(2);
                    self.add(
                        None,
                        SpellContribution {
                            trigger: Trigger::Recovery,
                            ..contribution(
                                src.origin(),
                                Op::RecoverPoints {
                                    count: 2,
                                    method: atlas_domain::PointRecovery::DestroyThrall,
                                },
                            )
                        },
                        "When you begin Refocusing with a thrall, you can destroy it to regain 2 points.",
                    );
                }
            }
            InitialFocus => {
                let psychic = src.class_name.as_deref() == Some("Psychic");
                self.initial_focus(if psychic { 2 } else { 1 });
                if psychic {
                    self.add(
                        None,
                        SpellContribution {
                            trigger: Trigger::Recovery,
                            ..contribution(
                                src.origin(),
                                Op::RecoverPoints {
                                    count: 2,
                                    method: atlas_domain::PointRecovery::PsiRecovery,
                                },
                            )
                        },
                        "Refocus restores 2 points instead of 1 if you’ve spent points only on amps or psychic abilities since your last Refocus.",
                    );
                }
            }
            FocusGrowth => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::IncreasePool {
                        count: 1,
                        maximum: 3,
                    },
                ),
                "Increase your focus pool by 1, up to 3 points.",
            ),
            DivineAccess => self.divine_access(),
            Attunement => self.attunement(),
            Font | BattleCreed => {
                if src.kind == BattleCreed {
                    self.replacement_slots()
                }
                self.font_slots(src.kind == BattleCreed)
            }
            WidenFont => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    ..contribution(
                        src.origin(),
                        Op::Preparation {
                            pool: Pool::Named,
                            amount: Amount::Permission,
                            slot_rank: Rank::Unspecified,
                            limit: atlas_domain::PreparationTerms::FontPermission,
                        },
                    )
                },
                "Prepare Heal or Harm in your font slots, in any combination.",
            ),
            Channel => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Cast,
                    duration: atlas_domain::SpellDuration::OneCast,
                    ..contribution(
                        src.origin(),
                        Op::Substitution {
                            pool: Pool::Named,
                            amount: Amount::Permission,
                            slot_rank: Rank::Unspecified,
                            cast_rank: Rank::Unspecified,
                            limit: atlas_domain::SubstitutionTerms::FontPermission,
                        },
                    )
                },
                "Use a healing font spell for an eligible restorative spell of the same rank when casting.",
            ),
            RestrictedSlot => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::AdditionalSlots {
                        pool: Pool::ChosenSource,
                        count: 1,
                        slot_rank: Rank::Highest { offset: 0 },
                        limit: atlas_domain::CapacityTerms::MysterySlot,
                    },
                ),
                "1 additional highest-rank slot for heightened mystery spells or spells learned through Divine Access or Mysterious Repertoire.",
            ),
            // Each reviewed domain is one member of the named focus choice.
            Domain => {}
            Incarnation => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::CastApparition {
                        slot_rank: tenth,
                        cast_rank: tenth,
                    },
                ),
                "The rank-10 apparition slot can cast heightened apparition spells or Avatar using your primary apparition’s form.",
            ),
            PreparedTenth => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::AdditionalSlots {
                        pool: Pool::None,
                        count: 1,
                        slot_rank: tenth,
                        limit: atlas_domain::CapacityTerms::RankTen,
                    },
                ),
                "Gain a rank-10 prepared animist slot, separate from your apparition slot.",
            ),
            School | Trunk | Runelord | Elemental => self.curriculum(),
            Unified => self.unified(),
            Signature => self.signature_spells(),
            Composition => {
                self.add(
                    None,
                    SpellContribution {
                        trigger: Trigger::FirstFocus,
                        ..contribution(
                            src.origin(),
                            Op::StartPool {
                                count: 1,
                                maximum: 3,
                            },
                        )
                    },
                    "Start a shared focus pool with 1 point. Composition cantrips cost no Focus Points.",
                );
            }
            PreparedCapstone | Magnum => self.tenth_rank(),
            ArchwizardMight | Encore => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::AdditionalSlots {
                        pool: Pool::None,
                        count: 1,
                        slot_rank: tenth,
                        limit: atlas_domain::CapacityTerms::RankTen,
                    },
                ),
                "Gain a second rank-10 slot.",
            ),
            Substitution => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Substitution { minutes: 10 },
                    ..contribution(
                        src.origin(),
                        Op::Substitution {
                            pool: Pool::Known,
                            amount: Amount::Replace { count: 1 },
                            slot_rank: Rank::SameAsReplaced,
                            cast_rank: Rank::Unspecified,
                            limit: atlas_domain::SubstitutionTerms::InterruptedRetainsOriginal,
                        },
                    )
                },
                "Spend 10 minutes to replace 1 prepared spell from your book. Interruption leaves the original prepared.",
            ),
            Blending => self.blending(),
            Staff => self.staff(),
            ArcaneCantrip => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::ChooseInnate {
                        pool: Pool::CommonOrAccess,
                        count: 1,
                        learned_rank: Rank::Cantrip,
                        cast_rank: Rank::HalfLevelUp,
                        uses: atlas_domain::InnateUses::AtWill,
                        filter: atlas_domain::SpellListFilter::Ordinary,
                    },
                ),
                "Choose 1 arcane cantrip to cast at will as an innate spell.",
            ),
            Learn => {
                self.add(
                    None,
                    contribution(
                        src.origin(),
                        Op::LearnPermission {
                            pool: Pool::ChosenSource,
                            limit: atlas_domain::LearnPermissionTerms::RetryAfterLevelGain,
                        },
                    ),
                    "Requires the appropriate tradition and skill, instruction or writing, time and materials. If you fail, you can try that spell again after you gain a level.",
                );
                self.add(
                    None,
                    SpellContribution {
                        trigger: Trigger::LearningSuccess,
                        ..contribution(
                            src.origin(),
                            Op::Learned {
                                pool: Pool::ChosenSource,
                                limit: atlas_domain::LearnedTerms::SuccessfulCheckAndInstruction,
                            },
                        )
                    },
                    "Success allows learning under your casting source’s rules.",
                );
            }
            Expansion => self.expand_cantrips(),
            Split => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    ..contribution(
                        src.origin(),
                        Op::ChoosePreparation {
                            pool: Pool::Known,
                            count: 2,
                            slot_rank: Rank::Highest { offset: 1 },
                            learned_rank: Rank::Unspecified,
                            limit: atlas_domain::PreparationTerms::TwoPreparedOneCast,
                        },
                    )
                },
                "Prepare 2 spells in one slot below your highest rank. Casting one expends both preparations.",
            ),
            Potential => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    ..contribution(
                        src.origin(),
                        Op::CastBelowSlot {
                            count: 1,
                            pool: Pool::Known,
                            cast_rank: Rank::SlotMinus { ranks: 2 },
                        },
                    )
                },
                "Reserve 1 slot. Pick a book spell when casting, at a rank 2 below the slot.",
            ),
            Prodigy => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::LearnPermission {
                        pool: Pool::None,
                        limit: atlas_domain::LearnPermissionTerms::CriticalFailureAsFailure,
                    },
                ),
                "Treat a critical failure to Learn a Spell as a failure.",
            ),
            Reprepare => self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Substitution { minutes: 10 },
                    ..contribution(
                        src.origin(),
                        Op::Preparation {
                            pool: Pool::Prepared,
                            amount: Amount::Permission,
                            slot_rank: Rank::Through { maximum: 4 },
                            limit: atlas_domain::PreparationTerms::NoDuration,
                        },
                    )
                },
                "Reprepare a spell cast today, rank 4 or lower with no duration. Spell Substitution also allows a different spell without a duration. The slot retains that restriction until daily preparations.",
            ),
            ExtraMuse => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::Restriction {
                        pool: Pool::None,
                        slot_rank: Rank::Unspecified,
                        limit: atlas_domain::RestrictionTerms::QualificationOnly,
                    },
                ),
                "A different muse qualifies you for feats without granting its spell.",
            ),
            Advanced => self.add(
                None,
                contribution(
                    src.origin(),
                    Op::AllowFocus {
                        role: atlas_domain::FocusSpell::AdvancedSchool,
                    },
                ),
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
                SpellContribution {
                    trigger: Trigger::Cast,
                    ..contribution(
                        src.origin(),
                        Op::FocusCost {
                            points: 1,
                            cast_rank: Rank::HalfLevelUp,
                            pool: Pool::None,
                        },
                    )
                },
                "A non-cantrip focus spell costs 1 Focus Point.",
            );
            self.add(
                None,
                SpellContribution {
                    trigger: Trigger::Recovery,
                    ..contribution(
                        src.origin(),
                        Op::RecoverPoints {
                            count: 1,
                            method: atlas_domain::PointRecovery::Refocus,
                        },
                    )
                },
                "Refocus restores 1 point. Daily preparations restore the pool.",
            );
        }
        if matches!(src.kind, School | Unified | Runelord | Trunk | Elemental) {
            self.add(
                None,
                SpellContribution {
                    trigger: Trigger::FirstFocus,
                    ..contribution(
                        src.origin(),
                        Op::StartPool {
                            count: 1,
                            maximum: 3,
                        },
                    )
                },
                "An initial school spell starts a shared focus pool of 1. Focus spells heighten to half your level, rounded up.",
            );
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
        if let Some(source) = self.source(record.key()) {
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
