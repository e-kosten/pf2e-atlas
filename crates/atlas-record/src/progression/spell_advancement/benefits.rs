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
        let text = text.into();
        let stage = SpellAdvancement {
            field: description().into(),
            level,
            tradition,
            mode: match self.source.kind {
                Kind::Expansion => Some(if terms.change == Change::Capacity {
                    CastingMode::Prepared
                } else {
                    CastingMode::Repertoire
                }),
                Kind::Breadth | Kind::SpontaneousArchetype => Some(CastingMode::Repertoire),
                Kind::PreparedArchetype => Some(CastingMode::Prepared),
                _ => self.source.mode,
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
            written: text,
        };
        if terms.change == Change::Unknown {
            self.unresolved.push(stage);
            return;
        }
        let spell_stage = stage.clone();
        let mut grant = schedule(self.provider, vec![(Advancement::Spell(stage), None)]);
        grant.steps[0].condition = if self.source.kind == Kind::Expansion {
            Some(sources::class_guard(if terms.change == Change::Capacity {
                "wizard"
            } else {
                "bard"
            }))
        } else {
            self.source.condition(terms.limit)
        };
        if self.source.alternatives
            && let Some(t) = tradition
        {
            grant.steps[0].condition = Some(atlas_domain::ActivationCondition::Test(
                atlas_domain::GuardTest::Capability {
                    test: atlas_domain::CapabilityGuard::Restriction {
                        text: format!("If this selection uses the {} tradition.", t.as_str()),
                    },
                },
            ));
        }
        if let Some(selector) = self.source.selector
            && let Some(tradition) = tradition
        {
            let guard =
                atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::Capability {
                    test: atlas_domain::CapabilityGuard::ClassTradition {
                        source: selector,
                        tradition,
                    },
                });
            let condition = &mut grant.steps[0].condition;
            *condition = Some(match condition.take() {
                Some(class) => atlas_domain::ActivationCondition::All(vec![class, guard]),
                None => guard,
            });
        }
        if self.source.selector == Some(atlas_domain::ClassTraditionSource::Eidolon)
            && tradition == Some(SpellTradition::Primal)
            && terms.is_list_pick()
        {
            use atlas_domain::{ActivationCondition as When, GrantOption};
            let fey = sources::guard(GrantOption::Feature, "fey-eidolon");
            if let Some(guard) = grant.steps[0].condition.take() {
                grant.steps[0].condition = Some(When::All(vec![
                    guard.clone(),
                    When::Not(Box::new(fey.clone())),
                ]));
                let alternate = When::All(vec![guard, fey]);
                terms.limit = Limit::FeyGift;
                let mut stage = spell_stage;
                stage.effect = Effect::Rule { rule: terms };
                stage.written.push_str(
                    " Arcane illusion or mental spells also qualify. Cast them as primal.",
                );
                let mut branch = schedule(self.provider, vec![(Advancement::Spell(stage), None)]);
                branch.steps[0].condition = Some(alternate);
                self.grants.push(branch);
            }
        }
        self.grants.push(grant);
    }
    fn class(&mut self, table: &ClassCasting, tradition: SpellTradition) {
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
                self.add(None,SpellRule{
                    trigger:Trigger::DailyPreparations, pool:Pool::CommonOrLearned,
                    slot_rank:Rank::EachAvailable,learned_rank:Rank::Printed,
                    ..rule(origin,Change::Preparation)
                },format!("Prepare common {list} spells or other {list} spells you’ve accessed and learned, using available slots of the spell’s rank or higher."));
                if owner == Some("Animist") {
                    self.initial_focus(1);
                    self.add(None,SpellRule{trigger:Trigger::Attunement,duration:atlas_domain::SpellDuration::WhileAttuned,pool:Pool::ChosenSource,limit:Limit::AttunedSignature,learned_rank:Rank::EachAvailable,..rule(origin,Change::Signature)},"All spells from attuned apparitions are signature spells in the separate apparition repertoire.");
                }
                return;
            }
            _ => return,
        };
        let pick = |count, rank, trigger| SpellRule {
            pool: Pool::CommonOrAccess,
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
        if destination != Change::Repertoire {
            self.add(
                None,
                SpellRule {
                    pool: Pool::Known,
                    trigger: Trigger::DailyPreparations,
                    slot_rank: Rank::EachAvailable,
                    learned_rank: Rank::Printed,
                    ..rule(origin, Change::Preparation)
                },
                format!(
                    "Prepare spells from your {book} in available slots of their rank or higher."
                ),
            );
            self.add(
                None,
                SpellRule {
                    trigger: Trigger::LearningSuccess,
                    pool: Pool::ChosenSource,
                    limit: Limit::SuccessfulCheckAndInstruction,
                    ..rule(origin, Change::Learned)
                },
                format!("Learn a Spell can add a spell to your {book} independently of leveling."),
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
            if destination != Change::Repertoire {
                let Some(i) = now.slots.iter().rposition(|s| s.count > 0) else {
                    continue;
                };
                let maximum = (i + 1) as u8;
                self.add(
                    Some(now.level),
                    pick(2, Rank::Through { maximum }, Trigger::Level),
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
                            learned_rank: Rank::Exact { rank },
                            ..pick(
                                count,
                                Rank::Through { maximum: rank },
                                Trigger::OrdinarySlot,
                            )
                        },
                        format!("Add {count} rank-{rank} {list} {} to your repertoire. You can choose a heightened version.", if count == 1 { "spell" } else { "spells" }),
                    );
                }
            }
        }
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
        for event in &src.effects {
            self.add(event.level, event.terms(src.origin()), event.text.clone());
        }
        match src.kind {
            Path|Benefit=>{},
            Wizard | Bard | Casting => {
                if let Some(table) = table {
                    for tradition in src.traditions(){
                        self.class(table,tradition)
                    }
                }
            }
            Familiar=>{
                self.add(None,SpellRule{recipient:atlas_domain::SpellRecipient::Familiar,trigger:Trigger::LearningSuccess,pool:Pool::ChosenSource,..base(Change::Learned)},"Your familiar can learn independently from written magic or another familiar.");
                self.add(None,SpellRule{recipient:atlas_domain::SpellRecipient::Familiar,pool:Pool::Known,trigger:Trigger::DailyPreparations,..base(Change::Recall)},"A replacement familiar retains the prior familiar’s spells. Existing preparations survive its loss.");
            }
            Fey=>self.add(None,SpellRule{pool:Pool::ChosenSource,limit:Limit::FeyGift,..base(Change::LearnPermission)},"With a fey eidolon you can also learn arcane illusion or mental spells. Cast them as primal spells."),
            Roster=>{
                if src.roles.contains(&Limit::HexChoice)||src.roles.contains(&Limit::Link)||src.roles.contains(&Limit::Conflux){self.initial_focus(1)}
                if src.roles.len()==3 && src.roles.contains(&Limit::Grave){
                    self.initial_focus(2);
                    self.add(None,SpellRule{trigger:Trigger::Recovery,amount:Amount::Add{count:2},limit:Limit::DestroyThrall,..base(Change::FocusPool)},"When you begin Refocusing with a thrall, you can destroy it to regain 2 points.");
                }
            }
            InitialFocus=>{
                let psychic=src.class_name.as_deref()==Some("Psychic");
                self.initial_focus(if psychic {2}else{1});
                if psychic{
                    self.add(None,SpellRule{trigger:Trigger::Recovery,amount:Amount::Add{count:2},limit:Limit::PsiRecovery,..base(Change::FocusPool)},"Refocus restores 2 points instead of 1 if you’ve spent points only on amps or psychic abilities since your last Refocus.");
                }
            }
            FocusGrowth=>self.add(None,SpellRule{amount:Amount::Add{count:1},limit:Limit::FocusCap{maximum:3},..base(Change::FocusPool)},"Increase your focus pool by 1, up to 3 points."),
            DivineAccess=>{
                self.add(None,SpellRule{pool:Pool::ChosenSource,amount:Amount::Choose{minimum:0,maximum:3,distinct:true},listed_rank:Rank::EachAvailable,limit:Limit::DivineAccess,..base(Change::List)},"Choose one deity that grants a domain of your mystery. Add up to 3 of that deity’s cleric spells to your list.");
                self.add(None,SpellRule{pool:Pool::ChosenSource,trigger:Trigger::NewRank,learned_rank:Rank::EachAvailable,limit:Limit::PriorSelection,..base(Change::Repertoire)},"Add each selected spell to your repertoire as soon as you can cast its rank. An existing spell gives no extra pick.");
            }
            Attunement=>{
                let count=match self.provider {Some(15)=>4,Some(7)=>3,_=>2};
                self.add(None,SpellRule{pool:Pool::ChosenSource,trigger:Trigger::Attunement,duration:atlas_domain::SpellDuration::WhileAttuned,amount:Amount::Total{count},limit:Limit::RequiresAttunement,..base(Change::Repertoire)},format!("Attune to {count} different apparitions during daily preparations. Each contributes its spells as you gain the appropriate ranks."));
                if count>2 {
                    self.add(None,SpellRule{amount:Amount::Add{count:1},limit:Limit::FocusCap{maximum:3},..base(Change::FocusPool)},"Increase your focus pool by 1, up to 3 points.");
                }
                if count==2{
                    self.add(None,SpellRule{pool:Pool::ChosenSource,trigger:Trigger::Attunement,duration:atlas_domain::SpellDuration::WhileAttuned,amount:choose(1),limit:Limit::PrimaryApparition,cast_rank:Rank::HalfLevelUp,..base(Change::Focus)},"Choose one attuned apparition as primary to gain its vessel spell. You can change your primary when you Refocus.");
                    self.add(None,SpellRule{pool:Pool::ChosenSource,trigger:Trigger::Dispersal,limit:Limit::RequiresAttunement,..base(Change::Withdrawal)},"Dispersal removes only that apparition’s gifts until you attune again. If it was primary, choose another remaining apparition.");
                }
            }
            Font=>{
                for (level,count) in [(None,4),(Some(5),5),(Some(15),6)]{
                    self.add(level,SpellRule{amount:Amount::Total{count},pool:Pool::Named,limit:Limit::FontPermission,slot_rank:Rank::Highest{offset:0},..base(Change::Capacity)},format!("{count} additional slots at your highest cleric rank for Heal or Harm as permitted by your deity.{}",if level.is_none() {" If both are allowed, choose once. Only divine intervention can change this choice."}else{""}));
                }
            }
            WidenFont=>self.add(None,SpellRule{trigger:Trigger::DailyPreparations,pool:Pool::Named,limit:Limit::FontPermission,..base(Change::Preparation)},"Prepare Heal or Harm in your font slots, in any combination."),
            Channel=>self.add(None,SpellRule{trigger:Trigger::Cast,pool:Pool::Named,limit:Limit::FontPermission,duration:atlas_domain::SpellDuration::OneCast,..base(Change::Substitution)},"Use a healing font spell for an eligible restorative spell of the same rank when casting."),
            RestrictedSlot=>self.add(None,SpellRule{amount:Amount::Add{count:1},slot_rank:Rank::Highest{offset:0},limit:Limit::MysterySlot,pool:Pool::ChosenSource,..base(Change::Capacity)},"1 additional highest-rank slot for heightened mystery spells or spells learned through Divine Access or Mysterious Repertoire."),
            Domain=>{
                let advanced=self.provider==Some(8);
                self.add(None,SpellRule{pool:Pool::ChosenSource,cast_rank:Rank::HalfLevelUp,amount:choose(1),limit:if advanced{Limit::AdvancedDomain}else{Limit::DomainSpell},..base(Change::Focus)},if advanced{"Gain an advanced spell for a domain whose initial spell you already have."}else{"Choose a domain of your deity and gain its initial domain spell."});
            }
            Incarnation=>self.add(None,SpellRule{slot_rank:tenth,cast_rank:tenth,limit:Limit::ApparitionSlot,pool:Pool::ChosenSource,..base(Change::Casting)},"The rank-10 apparition slot can cast heightened apparition spells or Avatar using your primary apparition’s form."),
            PreparedTenth=>self.add(None,SpellRule{slot_rank:tenth,amount:Amount::Add{count:1},limit:Limit::RankTen,..base(Change::Capacity)},"Gain a rank-10 prepared animist slot, separate from your apparition slot."),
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
                    for tradition in src.traditions(){
                        self.add(None,SpellRule{
                            pool:Pool::Common,learned_rank:tenth,amount:choose(2),limit:Limit::RankTen,
                            ..rule(SpellOrigin::Class{tradition},Change::Repertoire)
                        },format!("Add 2 common rank-10 {} spells to your repertoire.",tradition.as_str()))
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
