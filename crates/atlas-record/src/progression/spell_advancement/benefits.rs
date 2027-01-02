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

    fn add(&mut self, level: Option<u8>, terms: SpellRule, text: impl Into<String>) {
        self.qualified(
            level,
            terms,
            text,
            self.source.condition(terms.limit),
            self.source.selector,
            None,
        );
    }

    fn qualified(
        &mut self,
        level: Option<u8>,
        terms: SpellRule,
        text: impl Into<String>,
        condition: Option<atlas_domain::ActivationCondition>,
        selector: Option<atlas_domain::ClassTraditionSource>,
        affected_spell: Option<atlas_domain::RecordKey>,
    ) {
        let tradition = terms.tradition();
        let text = text.into();
        let stage = SpellAdvancement {
            affected_spell,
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
                Kind::Benefit if terms.trigger == Trigger::AbsorbSpell => {
                    Some(if terms.change == Change::Substitution {
                        CastingMode::Prepared
                    } else {
                        CastingMode::Repertoire
                    })
                }
                Kind::Expansion => Some(if terms.change == Change::Capacity {
                    CastingMode::Prepared
                } else {
                    CastingMode::Repertoire
                }),
                _ => self.source.mode,
            },
            archetype: self.source.path.as_ref().map(|p| p.entry.clone()),
            effect: Effect::Rule { rule: terms },
            journal: None,
            written: text,
        };
        if terms.change == Change::Unknown {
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
            } else if self.source.innate_sources.is_empty()
                || (self.source.different_tradition_on_repeat && self.source.innate_from.is_none())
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
            SpellRule {
                trigger: Trigger::FirstFocus,
                amount: Amount::Minimum { count },
                limit: Limit::FocusCap { maximum: 3 },
                ..rule(self.source.origin(), Change::FocusPool)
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
        match src.focus_pool {
            Some(sources::FocusPool::Start) => self.initial_focus(1),
            Some(sources::FocusPool::Increase) => self.add(
                None,
                SpellRule {
                    amount: Amount::Add { count: 1 },
                    limit: Limit::FocusCap { maximum: 3 },
                    ..base(Change::FocusPool)
                },
                "Increase your focus pool by 1, to a maximum of 3.",
            ),
            Some(sources::FocusPool::Refocus) => self.add(
                None,
                SpellRule {
                    amount: Amount::Refill,
                    trigger: Trigger::Recovery,
                    limit: Limit::Refocus,
                    ..base(Change::FocusPool)
                },
                "When you Refocus, regain all your Focus Points instead of 1.",
            ),
            None => {}
        }
        for event in &src.effects {
            let terms = event.terms(src.origin());
            if src.alternatives && terms.is_list_pick() && terms.tradition().is_none() {
                use SpellTradition::*;
                let first = self.grants.len();
                for tradition in [Arcane, Divine, Occult, Primal] {
                    self.add(
                        event.level,
                        SpellRule {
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
                event.member.map(|n| src.spells[n.get() - 1].clone()),
            );
        }
        match src.kind {
            Path | Benefit => {}
            Adaptation=>self.adaptation(),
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
                        Limit::ConsumeWrittenSpell { minutes: 60 },
                        "Your familiar can learn a spell from your tradition by consuming a written copy over 1 hour. Use a scroll or a copy prepared with Learn a Spell.",
                    ),
                    (
                        Limit::OtherWitchFamiliar,
                        "Use Learn a Spell at the usual cost to teach your familiar a spell of your tradition from another witch’s familiar. Both familiars must be present throughout. You can’t prepare directly from the other familiar.",
                    ),
                ] {
                    self.add(
                        None,
                        SpellRule {
                            recipient: atlas_domain::SpellRecipient::Familiar,
                            trigger: Trigger::LearningSuccess,
                            pool: Pool::ChosenSource,
                            limit,
                            ..base(Change::Learned)
                        },
                        text,
                    );
                }
                self.add(
                    None,
                    SpellRule {
                        recipient: atlas_domain::SpellRecipient::Familiar,
                        pool: Pool::Known,
                        trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::Lasting,
                        ..base(Change::Recall)
                    },
                    "A replacement familiar retains the prior familiar’s spells. Existing preparations survive its loss.",
                );
            }
            Fey => self.add(
                None,
                SpellRule {
                    pool: Pool::ChosenSource,
                    limit: Limit::FeyGift,
                    ..base(Change::LearnPermission)
                },
                "With a fey eidolon you can also learn arcane illusion or mental spells. Cast them as primal spells.",
            ),
            Roster => {
                if src.roles.contains(&Limit::HexChoice)
                    || src.roles.contains(&Limit::Link)
                    || src.roles.contains(&Limit::Conflux)
                {
                    self.initial_focus(1)
                }
                if src.roles.len() == 3 && src.roles.contains(&Limit::Grave) {
                    self.initial_focus(2);
                    self.add(
                        None,
                        SpellRule {
                            trigger: Trigger::Recovery,
                            amount: Amount::Add {
                                count: 2,
                            },
                            limit: Limit::DestroyThrall,
                            ..base(Change::FocusPool)
                        },
                        "When you begin Refocusing with a thrall, you can destroy it to regain 2 points.",
                    );
                }
            }
            InitialFocus => {
                let psychic = src.class_name.as_deref() == Some("Psychic");
                self.initial_focus(if psychic {
                    2
                } else {
                    1
                });
                if psychic {
                    self.add(
                        None,
                        SpellRule {
                            trigger: Trigger::Recovery,
                            amount: Amount::Add {
                                count: 2,
                            },
                            limit: Limit::PsiRecovery,
                            ..base(Change::FocusPool)
                        },
                        "Refocus restores 2 points instead of 1 if you’ve spent points only on amps or psychic abilities since your last Refocus.",
                    );
                }
            }
            FocusGrowth => self.add(
                None,
                SpellRule {
                    amount: Amount::Add {
                        count: 1,
                    },
                    limit: Limit::FocusCap {
                        maximum: 3,
                    },
                    ..base(Change::FocusPool)
                },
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
                SpellRule {
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    pool: Pool::Named,
                    limit: Limit::FontPermission,
                    ..base(Change::Preparation)
                },
                "Prepare Heal or Harm in your font slots, in any combination.",
            ),
            Channel => self.add(
                None,
                SpellRule {
                    trigger: Trigger::Cast,
                    pool: Pool::Named,
                    limit: Limit::FontPermission,
                    duration: atlas_domain::SpellDuration::OneCast,
                    ..base(Change::Substitution)
                },
                "Use a healing font spell for an eligible restorative spell of the same rank when casting.",
            ),
            RestrictedSlot => self.add(
                None,
                SpellRule {
                    amount: Amount::Add {
                        count: 1,
                    },
                    slot_rank: Rank::Highest {
                        offset: 0,
                    },
                    limit: Limit::MysterySlot,
                    pool: Pool::ChosenSource,
                    ..base(Change::Capacity)
                },
                "1 additional highest-rank slot for heightened mystery spells or spells learned through Divine Access or Mysterious Repertoire.",
            ),
            // Each reviewed domain is one member of the named focus choice.
            Domain => {}
            Incarnation => self.add(
                None,
                SpellRule {
                    slot_rank: tenth,
                    cast_rank: tenth,
                    limit: Limit::ApparitionSlot,
                    pool: Pool::ChosenSource,
                    ..base(Change::Casting)
                },
                "The rank-10 apparition slot can cast heightened apparition spells or Avatar using your primary apparition’s form.",
            ),
            PreparedTenth => self.add(
                None,
                SpellRule {
                    slot_rank: tenth,
                    amount: Amount::Add {
                        count: 1,
                    },
                    limit: Limit::RankTen,
                    ..base(Change::Capacity)
                },
                "Gain a rank-10 prepared animist slot, separate from your apparition slot.",
            ),
            School | Trunk | Runelord | Elemental => self.curriculum(),
            Unified => self.unified(),
            Signature => self.signature_spells(),
            Composition => {
                self.add(
                    None,
                    SpellRule {
                        amount: Amount::Minimum {
                            count: 1,
                        },
                        trigger: Trigger::FirstFocus,
                        limit: Limit::FocusCap {
                            maximum: 3,
                        },
                        ..base(Change::FocusPool)
                    },
                    "Start a shared focus pool with 1 point. Composition cantrips cost no Focus Points.",
                );
            }
            PreparedCapstone | Magnum => self.tenth_rank(),
            ArchwizardMight | Encore => self.add(
                None,
                SpellRule {
                    slot_rank: tenth,
                    amount: Amount::Add {
                        count: 1,
                    },
                    limit: Limit::RankTen,
                    ..base(Change::Capacity)
                },
                "Gain a second rank-10 slot.",
            ),
            Substitution => self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::Substitution {
                        minutes: 10,
                    },
                    amount: Amount::Replace {
                        count: 1,
                    },
                    slot_rank: Rank::SameAsReplaced,
                    limit: Limit::InterruptedRetainsOriginal,
                    ..base(Change::Substitution)
                },
                "Spend 10 minutes to replace 1 prepared spell from your book. Interruption leaves the original prepared.",
            ),
            Blending => self.blending(),
            Staff => self.staff(),
            ArcaneCantrip => self.add(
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
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::ChosenSource,
                        limit: Limit::RetryAfterLevelGain,
                        ..base(Change::LearnPermission)
                    },
                    "Requires the appropriate tradition and skill, instruction or writing, time and materials. If you fail, you can try that spell again after you gain a level.",
                );
                self.add(
                    None,
                    SpellRule {
                        pool: Pool::ChosenSource,
                        limit: Limit::SuccessfulCheckAndInstruction,
                        trigger: Trigger::LearningSuccess,
                        ..base(Change::Learned)
                    },
                    "Success allows learning under your casting source’s rules.",
                );
            }
            Expansion => self.expand_cantrips(),
            Split => self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    slot_rank: Rank::Highest {
                        offset: 1,
                    },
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
                    duration: atlas_domain::SpellDuration::UntilPreparation,
                    cast_rank: Rank::SlotMinus {
                        ranks: 2,
                    },
                    amount: Amount::Replace {
                        count: 1,
                    },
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
                    trigger: Trigger::Substitution {
                        minutes: 10,
                    },
                    pool: Pool::Prepared,
                    slot_rank: Rank::Through {
                        maximum: 4,
                    },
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
            self.add(
                None,
                SpellRule {
                    amount: Amount::Minimum {
                        count: 1,
                    },
                    trigger: Trigger::FirstFocus,
                    limit: Limit::FocusCap {
                        maximum: 3,
                    },
                    ..base(Change::FocusPool)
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
