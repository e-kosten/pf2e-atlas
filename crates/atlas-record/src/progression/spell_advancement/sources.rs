//! Source-bound rosters. Index zero in a curriculum is the cantrip row.
//! Exact addresses are resolved against the current publication, never by title.
mod branches;
pub(in crate::progression) mod families;
mod prepare;
mod rosters;
use super::*;
use crate::progression::{
    ProficiencyLink,
    awards::{Award, spell_award},
};
use atlas_domain::{
    ActivationCondition, GrantOption, GuardTest, InnateUses, ReceiptRole, SpellAmount as Amount,
    SpellBenefit, SpellChange as Change, SpellDuration, SpellLimit as Limit, SpellOrigin,
    SpellPool as Pool, SpellRank as Rank, SpellRecipient, SpellRule, SpellTrigger as Trigger,
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub(super) enum Kind {
    #[default]
    School,
    Trunk,
    Branch,
    Unified,
    Runelord,
    Sin,
    Elemental,
    Muse,
    Composition,
    Repertoire,
    Signature,
    Substitution,
    Blending,
    Staff,
    PreparedCapstone,
    Magnum,
    ArchwizardMight,
    Encore,
    ArcaneCantrip,
    Learn,
    Advanced,
    Evidence,
    Expansion,
    Split,
    Reprepare,
    Potential,
    Prodigy,
    ExtraMuse,
    Casting,
    Roster,
    Familiar,
    Fey,
    TraditionChoice,
    Mystery,
    Apparition,
    DivineAccess,
    InitialFocus,
    FocusGrowth,
    Font,
    BattleCreed,
    WidenFont,
    Channel,
    Domain,
    RestrictedSlot,
    Attunement,
    Incarnation,
    PreparedTenth,
    Path,
    Adaptation,
    Benefit,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[derive(Default)]
pub(in crate::progression) struct SourceRule {
    #[serde(skip)]
    lengths: Vec<usize>,
    #[serde(skip)]
    font: Vec<(atlas_domain::DivineFont, GuardTest)>,
    #[serde(skip)]
    pub(super) domains_by_spell: BTreeMap<RecordKey, atlas_domain::SpellDomain>,
    pub(super) path: Option<super::paths::Path>,
    #[serde(skip)]
    pub(super) written_names: BTreeMap<RecordKey, String>,
    pub(super) curriculum_source: Option<RecordKey>,
    pub(super) order_explorer: Option<RecordKey>,
    pub(super) exclude_from: Option<RecordKey>,
    pub(super) adapted_from: Option<RecordKey>,
    pub(super) choice_from: Option<RecordKey>,
    pub(super) innate_from: Option<RecordKey>,
    #[serde(skip)]
    innate_branch: Option<ActivationCondition>,
    #[serde(skip)]
    per_hour: Option<u8>,
    other_ancestry_feat: Option<String>,
    #[serde(default)]
    pub(super) different_tradition_on_repeat: bool,
    #[serde(skip)]
    pub(super) benefit_dependencies: Vec<super::SpellDependency>,
    #[serde(skip)]
    pub(super) innate_sources: BTreeMap<RecordKey, Vec<SpellTradition>>,
    pub(super) roster_source: Option<RecordKey>,
    #[serde(default)]
    pub(super) roster_includes: Vec<RecordKey>,
    #[serde(default)]
    pub(super) allowed_schools: Vec<RecordKey>,
    #[serde(skip)]
    pub(super) indirect: BTreeMap<RecordKey, Vec<RecordKey>>,
    #[serde(default)]
    pub(super) effects: Vec<Supplement>,
    pub(super) sacrifice: Option<Sacrifice>,
    #[serde(skip)]
    pub(super) action: Option<RecordKey>,
    pub(super) focus_pool: Option<FocusPool>,
    #[serde(default)]
    pub alternatives: bool,
    benefit_origin: Option<SpellOrigin>,
    benefit_duration: Option<SpellDuration>,
    pub requirement: Option<String>,
    #[serde(skip)]
    members: BTreeMap<RecordKey, MemberTerms>,
    recipient: Option<SpellRecipient>,
    #[serde(default)]
    pub occurrences: Vec<atlas_domain::SpellOccurrence>,
    pub shared_terms: Option<String>,
    #[serde(skip)]
    pub mentions: Vec<usize>,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    names: BTreeMap<RecordKey, String>,
    #[serde(default)]
    at_provider_level: bool,
    references: Option<References>,
    #[serde(default)]
    positions: Vec<usize>,
    #[serde(default)]
    unlinked: Vec<Unlinked>,
    #[serde(default)]
    overrides: Vec<MemberTerms>,
    pub(super) role: Option<Limit>,
    picks: Option<std::num::NonZeroU8>,
    cast_rank: Option<u8>,
    pub class_name: Option<String>,
    pub mode: Option<CastingMode>,
    pub tradition: Option<SpellTradition>,
    #[serde(default)]
    pub ranks: Vec<u8>,
    #[serde(default)]
    pub domains: Vec<String>,
    pub(super) domain_limit: Option<Limit>,
    #[serde(default)]
    pub(super) mystery_domains: bool,
    #[serde(default)]
    pub roles: Vec<Limit>,
    pub selector: Option<atlas_domain::ClassTraditionSource>,
    #[serde(default)]
    pub tradition_options: Vec<SpellTradition>,
    pub(super) journal_branch: Option<JournalBranch>,
    pub branch: Option<String>,
    #[serde(default)]
    pub branch_providers: Vec<RecordKey>,
    #[serde(default)]
    pub branches: Vec<String>,
    #[serde(skip)]
    additional_branches: BTreeMap<RecordKey, Vec<String>>,
    pub threshold: Option<u8>,
    pub(super) kind: Kind,
    pub source_hash: String,
    #[serde(skip)]
    pub curriculum: Vec<Vec<RecordKey>>,
    #[serde(skip)]
    pub spells: Vec<RecordKey>,
    #[serde(skip)]
    pub printed_ranks: Vec<u8>,
    pub parent: Option<RecordKey>,
    pub unresolved: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JournalBranch {
    pub digest: String,
    pub page: String,
    pub producer: RecordKey,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
enum References {
    #[serde(rename = "all")]
    All,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unlinked {
    target: RecordKey,
    name: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberTerms {
    position: usize,
    cast_rank: Option<Rank>,
    level: Option<u8>,
    requirement: Option<String>,
    tradition: Option<SpellTradition>,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FocusPool {
    Start,
    Increase,
    Refocus,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sacrifice {
    pub minimum_remaining_slot: u8,
    pub minimum_prepared_rank: u8,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Supplement {
    pub origin: Option<SpellOrigin>,
    pub recipient: Option<SpellRecipient>,
    pub pool: Option<Pool>,
    pub text: String,
    pub level: Option<u8>,
    pub change: Change,
    pub trigger: Option<Trigger>,
    pub trained: Option<String>,
    pub enhancement: Option<String>,
    pub member: Option<std::num::NonZeroUsize>,
    pub duration: Option<SpellDuration>,
    pub limit: Option<Limit>,
    pub amount: Option<Amount>,
    pub listed_rank: Option<Rank>,
    pub learned_rank: Option<Rank>,
    pub cast_rank: Option<Rank>,
    pub slot_rank: Option<Rank>,
}
impl Supplement {
    pub fn terms(&self, origin: SpellOrigin) -> SpellRule {
        let mut terms = rule(self.origin.unwrap_or(origin), self.change);
        if let Some(v) = self.recipient {
            terms.recipient = v
        }
        if let Some(v) = self.pool {
            terms.pool = v
        }
        if let Some(v) = self.trigger {
            terms.trigger = v
        }
        // Apply defaults while omission is still distinguishable from an
        // explicit duration. The grant projection never rewrites a rule.
        terms.duration = self.duration.unwrap_or(match terms.trigger {
            Trigger::DailyPreparations => SpellDuration::UntilPreparation,
            _ => terms.duration,
        });
        if let Some(v) = self.limit {
            terms.limit = v
        }
        if let Some(v) = self.amount {
            terms.amount = v
        }
        if let Some(v) = self.listed_rank {
            terms.listed_rank = v
        }
        if let Some(v) = self.learned_rank {
            terms.learned_rank = v
        }
        if let Some(v) = self.cast_rank {
            terms.cast_rank = v
        }
        if let Some(v) = self.slot_rank {
            terms.slot_rank = v
        }
        terms
    }
}
pub(super) use prepare::Evidence;
static REVIEWS: LazyLock<Result<BTreeMap<RecordKey, SourceRule>, String>> =
    LazyLock::new(prepare::reviews);
impl SourceRule {
    pub(super) fn member_tradition(&self, spell: &RecordKey) -> Option<SpellTradition> {
        self.members.get(spell)?.tradition
    }
}
pub(in crate::progression) fn review(key: &RecordKey) -> Option<&'static SourceRule> {
    REVIEWS.as_ref().ok()?.get(key)
}
pub(super) fn check<'a>(
    prep: &'a SpellAdvancementPreparation,
    key: &RecordKey,
    hash: &str,
) -> Result<Option<&'a SourceRule>, String> {
    let Some(row) = prep.source(key) else {
        return Ok(None);
    };
    if row.occurrences.iter().enumerate().any(|(index, pick)| {
        usize::from(pick.ordinal) != index + 1
            || !(row.threshold.unwrap_or(1)..=20).contains(&pick.minimum_level)
            || pick
                .heighten_all_to
                .is_some_and(|rank| !(1..=10).contains(&rank))
            || index > 0 && pick.minimum_level < row.occurrences[index - 1].minimum_level
    }) || row.benefit_origin.is_some()
        && (row.kind != Kind::Benefit
            || row.tradition.is_some()
            || row.members.values().any(|m| m.tradition.is_some()))
        || row.written_names.iter().any(|(key, name)| {
            !row.spells.contains(key) || row.indirect.contains_key(key) || name.trim().is_empty()
        })
        || row.spells.len() != row.printed_ranks.len()
        || (!row.roles.is_empty() && row.roles.len() != row.spells.len())
        || !row.mentions.is_empty() && row.mentions.len() != row.positions.len()
        || row.members.iter().any(|(spell, terms)| {
            !row.spells.contains(spell)
                || terms
                    .level
                    .is_some_and(|level| level < row.threshold.unwrap_or(1) || level > 20)
                || terms.requirement.is_some() && row.requirement.is_some()
                || terms.cast_rank.is_some_and(|rank| match rank {
                    Rank::Heightening {
                        initial,
                        first_level,
                        interval,
                        increment,
                        maximum,
                    } => {
                        initial == 0
                            || maximum > 10
                            || maximum <= initial
                            || increment == 0
                            || increment > maximum - initial
                            || interval == 0
                            || first_level > 20
                            || first_level <= terms.level.or(row.threshold).unwrap_or(1)
                    }
                    Rank::Highest { offset } => offset > 9,
                    Rank::HalfLevelMinus { ranks } => !(1..=9).contains(&ranks),
                    Rank::Exact { rank } => !(1..=10).contains(&rank),
                    Rank::Arcana {
                        base,
                        master,
                        legendary,
                    } => base == 0 || master <= base || legendary <= master || legendary > 10,
                    Rank::Printed | Rank::HalfLevelUp | Rank::Unspecified => false,
                    _ => true,
                })
        })
        || row.picks.is_some()
            != row.roles.iter().any(|r| {
                matches!(
                    r,
                    Limit::NewRituals | Limit::DailyChoice | Limit::RepertoireChoice
                )
            })
        || row.roles.iter().any(|r| {
            matches!(
                r,
                Limit::FrequencyChoice { daily: 0 }
                    | Limit::PerDay { count: 0 }
                    | Limit::SharedInnateChoice { daily: 0 }
                    | Limit::PerWeek { count: 0 }
            )
        })
        || row.kind == Kind::Benefit
            && !row.ranks.is_empty()
            && (row.ranks.len() != row.spells.len() || row.ranks.iter().any(|&n| n > 10))
        || row.branches.len() > row.spells.len()
        || row.selector.is_some() && row.tradition.is_some()
        || (row.kind == Kind::TraditionChoice) == row.tradition_options.is_empty()
        || row
            .tradition_options
            .iter()
            .enumerate()
            .any(|(i, t)| row.tradition_options[..i].contains(t))
        || (row.kind == Kind::Mystery
            && (row.spells.len() != 7 || row.ranks.len() != 4 || row.domains.len() != 4))
        || (row.kind == Kind::Apparition
            && (row.spells.len() != 11 || row.ranks != [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]))
        || row.printed_ranks.iter().any(|r| *r > 10)
        || row
            .path
            .as_ref()
            .and_then(|p| p.initial_ability.as_ref())
            .is_some_and(|p| prep.source(p).is_none_or(|s| s.kind != Kind::Evidence))
        || row
            .parent
            .as_ref()
            .is_some_and(|p| prep.source(p).is_none())
        || (!row.curriculum.is_empty() && row.curriculum.len() != 10)
    {
        return Err(format!("Invalid spell declaration on {key}"));
    }
    if row.source_hash != hash {
        return Err(format!("Spell source changed for {} ({key})", row.name));
    }
    Ok(Some(row))
}
impl SpellAdvancementPreparation {
    pub(super) fn primary_limits(&self) -> Vec<(RecordKey, u8, u8)> {
        self.evidence
            .rows
            .iter()
            .filter_map(|(key, row)| {
                row.effects.iter().find_map(|effect| {
                    let (Some(Limit::PrimaryApparition), Some(Amount::Within { count })) =
                        (effect.limit, effect.amount)
                    else {
                        return None;
                    };
                    Some((key.clone(), effect.level?, count))
                })
            })
            .collect()
    }
    pub(super) fn attunements(&self) -> Vec<(RecordKey, u8, u8)> {
        let mut entries = self
            .evidence
            .rows
            .iter()
            .filter_map(|(key, row)| {
                (row.kind == Kind::Attunement).then_some((
                    key.clone(),
                    row.threshold?,
                    row.attunement_count()?,
                ))
            })
            .collect::<Vec<_>>();
        entries.sort_by_key(|(_, level, _)| *level);
        entries
    }
}
impl SourceRule {
    pub(super) fn attunement_count(&self) -> Option<u8> {
        match self.threshold? {
            1 => Some(2),
            7 => Some(3),
            15 => Some(4),
            _ => None,
        }
    }
}
pub(super) fn choose(count: u8) -> Amount {
    Amount::Choose {
        minimum: count,
        maximum: count,
        distinct: true,
    }
}
pub(super) fn rule(origin: SpellOrigin, change: Change) -> SpellRule {
    SpellRule {
        origin,
        recipient: SpellRecipient::Caster,
        change,
        trigger: Trigger::Acquisition,
        duration: SpellDuration::Lasting,
        pool: Pool::None,
        amount: Amount::Permission,
        listed_rank: Rank::Unspecified,
        learned_rank: Rank::Unspecified,
        cast_rank: Rank::Unspecified,
        slot_rank: Rank::Unspecified,
        limit: Limit::None,
    }
}
pub(super) fn guard(family: GrantOption, value: &str) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::Option {
        family,
        value: value.into(),
        producer: None,
        label_token: None,
    })
}
pub(super) fn class_guard(value: &str) -> ActivationCondition {
    guard(GrantOption::Class, value)
}
impl SourceRule {
    pub(super) fn traditions(&self) -> Vec<SpellTradition> {
        use SpellTradition::*;
        if self.selector.is_some() {
            vec![Arcane, Divine, Occult, Primal]
        } else {
            self.tradition.into_iter().collect()
        }
    }
    pub(super) fn origin(&self) -> SpellOrigin {
        use Kind::*;
        use SpellTradition::*;
        match self.kind {
            Benefit => SpellOrigin::PreviousCastingSource,
            Path => self
                .path
                .as_ref()
                .and_then(|p| p.fixed())
                .map_or(SpellOrigin::SelectedTradition, |tradition| {
                    SpellOrigin::Archetype { tradition }
                }),
            ArcaneCantrip => SpellOrigin::Innate { tradition: Arcane },
            Learn | Signature => SpellOrigin::PreviousCastingSource,
            Expansion => SpellOrigin::Class { tradition: Arcane },
            _ => self
                .tradition
                .map_or(SpellOrigin::SelectedTradition, |tradition| {
                    SpellOrigin::Class { tradition }
                }),
        }
    }
    pub(super) fn event_condition(
        &self,
        event: &Supplement,
        terms: SpellRule,
    ) -> Option<ActivationCondition> {
        use ActivationCondition as When;
        let mut tests = self.condition(terms.limit).into_iter().collect::<Vec<_>>();
        tests.extend(self.innate_branch.clone());
        if let Some(flag) = &event.enhancement {
            tests.push(When::Test(GuardTest::Option {
                family: GrantOption::Enhancement,
                value: crate::source_record::foundry_slug(&self.name),
                producer: None,
                label_token: Some(flag.clone()),
            }));
        }
        if let Some(name) = &event.trained {
            tests.push(When::Test(GuardTest::PriorRank {
                subject: atlas_domain::ProficiencySubject::Skill { name: name.clone() },
                comparison: atlas_domain::GrantComparison::AtLeast,
                rank: atlas_domain::ProficiencyState::Ranked(
                    atlas_domain::ProficiencyRank::Trained,
                ),
            }));
        }
        if let Some(source) = &self.choice_from {
            if terms.change == Change::LearnPermission {
                tests.push(guard(
                    GrantOption::Feat,
                    &crate::source_record::foundry_slug(&self.names[source]),
                ));
            } else {
                tests.push(When::Test(GuardTest::PriorSelection {
                    providers: vec![source.to_string()],
                    flag: "spell-choice".into(),
                    value: if terms.learned_rank == Rank::Cantrip {
                        "a-cantrip"
                    } else {
                        "a-daily-spell"
                    }
                    .into(),
                }));
            }
        }
        if tests.len() > 1 {
            Some(When::All(tests))
        } else {
            tests.pop()
        }
    }

    pub(super) fn condition(&self, limit: Limit) -> Option<ActivationCondition> {
        let mut tests = vec![];
        if let Some(provider) = &self.innate_from
            && !self.alternatives
        {
            tests.push(guard(
                GrantOption::Feat,
                &crate::source_record::foundry_slug(&self.names[provider]),
            ));
        }
        let Some(class) = &self.class_name else {
            return tests.pop();
        };
        tests.push(class_guard(&class.to_ascii_lowercase()));
        if matches!(self.kind, Kind::Sin | Kind::Runelord) {
            tests.push(guard(GrantOption::Feature, "runelord"))
        }
        if let Some(parent) = &self.parent
            && let Some(name) = self.names.get(parent)
        {
            tests.push(guard(
                GrantOption::Feature,
                &crate::source_record::foundry_slug(name),
            ))
        }
        let required = match limit {
            Limit::AdvancedBloodline => Some("advanced-bloodline"),
            Limit::GreaterBloodline => Some("greater-bloodline"),
            Limit::AdvancedRevelation => Some("advanced-revelation"),
            Limit::GreaterRevelation => Some("greater-revelation"),
            _ => None,
        };
        if let Some(feat) = required {
            tests.push(guard(GrantOption::Feat, feat));
        }
        if self.kind != Kind::Advanced && limit == Limit::AdvancedSchool {
            tests.push(guard(GrantOption::Feat, "advanced-school-spell"))
        }
        if tests.len() == 1 {
            tests.pop()
        } else {
            Some(ActivationCondition::All(tests))
        }
    }
    pub(super) fn pool(&self) -> Pool {
        match self.kind {
            Kind::Branch | Kind::Trunk => Pool::CurriculumAndBranch,
            Kind::Sin | Kind::Runelord => Pool::CurriculumAndSin,
            Kind::Elemental => Pool::ElementTrait,
            _ => Pool::Curriculum,
        }
    }
    fn award_condition(
        &self,
        provider: &RecordKey,
        target: &RecordKey,
        limit: Limit,
    ) -> Option<ActivationCondition> {
        use atlas_domain::CapabilityGuard::Restriction;
        let mut conditions = Vec::new();
        conditions.extend(self.condition(limit));
        if matches!(limit, Limit::CantripChoice | Limit::FixedCantrip)
            && let Some(test) = self.path.as_ref().and_then(super::paths::Path::entry_guard)
        {
            conditions.push(ActivationCondition::Test(GuardTest::Capability { test }));
        }
        conditions.extend(self.inherited_condition(provider, target));
        conditions.extend(self.branch_condition(provider, target));
        let domain = self.domains_by_spell.get(target).map(|domain| {
            let slug = &domain.slug;
            if let Some(prior) = &self.requirement {
                format!("{slug} · {prior}")
            } else if limit == Limit::AdvancedDomain {
                format!("Requires the initial spell of the {slug} domain.")
            } else if limit == Limit::AlternateDomain {
                format!("Your deity must offer {slug} as an alternate domain.")
            } else {
                format!("Your deity must grant the {slug} domain.")
            }
        });
        for text in [
            domain.as_ref().or(self.requirement.as_ref()),
            self.members
                .get(target)
                .and_then(|m| m.requirement.as_ref()),
        ]
        .into_iter()
        .flatten()
        {
            conditions.push(ActivationCondition::Test(GuardTest::Capability {
                test: Restriction { text: text.clone() },
            }));
        }
        if conditions.len() > 1 {
            Some(ActivationCondition::All(conditions))
        } else {
            conditions.pop()
        }
    }

    fn branch_condition(
        &self,
        provider: &RecordKey,
        target: &RecordKey,
    ) -> Option<ActivationCondition> {
        let provider = self
            .journal_branch
            .as_ref()
            .map_or(provider, |j| &j.producer);
        let flag = self.branch.as_ref()?;
        let index = self.spells.iter().position(|k| k == target)?;
        let at = index.checked_sub(self.spells.len().checked_sub(self.branches.len())?)?;
        let selected = |value: String| {
            ActivationCondition::Test(GuardTest::PriorSelection {
                providers: if self.branch_providers.is_empty() {
                    vec![provider.to_string()]
                } else {
                    self.branch_providers
                        .iter()
                        .map(ToString::to_string)
                        .collect()
                },
                flag: flag.clone(),
                value,
            })
        };
        let value = self.branches.get(at)?.clone();
        let guard = if let Some(others) = self.additional_branches.get(target) {
            ActivationCondition::Any(
                std::iter::once(value)
                    .chain(others.iter().cloned())
                    .map(selected)
                    .collect(),
            )
        } else {
            selected(value)
        };
        Some(guard)
    }

    fn curriculum_option(&self, key: &RecordKey) -> Option<(SpellBenefit, u8)> {
        let position = self.curriculum.iter().position(|r| r.contains(key))?;
        let rank = u8::try_from(position).ok()?;
        let benefit = SpellBenefit::Curriculum {
            tradition: self.tradition?,
            pool: self.pool(),
            rank: if rank == 0 {
                Rank::Cantrip
            } else {
                Rank::Exact { rank }
            },
        };
        Some((benefit, (rank * 2).saturating_sub(1).max(1)))
    }

    fn innate(&self, key: &RecordKey) -> Option<(SpellBenefit, u8)> {
        let i = self.spells.iter().position(|s| s == key)?;
        let uses = match self.roles.get(i)? {
            Limit::AtWill => InnateUses::AtWill {
                duration: self.benefit_duration.unwrap_or(SpellDuration::Lasting),
            },
            Limit::SharedDailyChoice if self.benefit_duration.is_none() => InnateUses::SharedDaily,
            _ => return None,
        };
        let member = self.members.get(key);
        let level = if uses.duration().requires_item() {
            1
        } else {
            self.threshold?
        };
        let printed = *self.printed_ranks.get(i)?;
        let listed_rank = if printed == 0 {
            Rank::Cantrip
        } else {
            Rank::Exact { rank: printed }
        };
        let cast_rank = member.and_then(|m| m.cast_rank).unwrap_or_else(|| {
            match self.ranks.get(i).copied().unwrap_or(printed) {
                0 => Rank::HalfLevelUp,
                rank => Rank::Exact { rank },
            }
        });
        let origin = self.benefit_origin.unwrap_or_else(|| {
            self.member_tradition(key).or(self.tradition).map_or_else(
                || self.origin(),
                |tradition| SpellOrigin::Innate { tradition },
            )
        });
        Some((
            SpellBenefit::Innate {
                origin,
                listed_rank,
                cast_rank,
                uses,
            },
            level,
        ))
    }

    pub(super) fn member(&self, key: &RecordKey) -> Option<(SpellRule, u8)> {
        let index = self.spells.iter().position(|s| s == key)?;
        let printed = *self.printed_ranks.get(index)?;
        let listed = if printed == 0 {
            Rank::Cantrip
        } else {
            Rank::Exact { rank: printed }
        };
        if self.kind == Kind::Domain {
            let level = self.threshold?;
            return Some((
                SpellRule {
                    limit: self.domain_limit?,
                    amount: choose(1),
                    pool: Pool::Named,
                    listed_rank: listed,
                    cast_rank: Rank::HalfLevelUp,
                    ..rule(self.origin(), Change::Focus)
                },
                level,
            ));
        }
        if matches!(self.kind, Kind::Mystery | Kind::Apparition) {
            let attuned = self.kind == Kind::Apparition;
            let limit = *self.roles.get(index)?;
            let (focus, level, learned_rank) = match limit {
                Limit::PrimaryApparition | Limit::InitialRevelation => (true, 1, listed),
                Limit::AdvancedRevelation => (true, 6, listed),
                Limit::GreaterRevelation => (true, 12, listed),
                Limit::AttunedSignature | Limit::MysteryGift => {
                    let rank = *self.ranks.get(index)?;
                    let learned = if rank == 0 {
                        Rank::Cantrip
                    } else {
                        Rank::Exact { rank }
                    };
                    (false, (rank * 2).saturating_sub(1).max(1), learned)
                }
                _ => return None,
            };
            return Some((
                SpellRule {
                    listed_rank: listed,
                    learned_rank,
                    pool: Pool::Named,
                    limit,
                    amount: Amount::Add { count: 1 },
                    duration: if attuned {
                        SpellDuration::WhileAttuned
                    } else {
                        SpellDuration::Lasting
                    },
                    trigger: if attuned {
                        Trigger::Attunement
                    } else if !focus && level > 1 {
                        Trigger::NewRank
                    } else {
                        Trigger::Acquisition
                    },
                    cast_rank: if focus || printed == 0 {
                        Rank::HalfLevelUp
                    } else {
                        Rank::Unspecified
                    },
                    ..rule(
                        self.origin(),
                        if focus {
                            Change::Focus
                        } else {
                            Change::Repertoire
                        },
                    )
                },
                level,
            ));
        }
        if let Some(&role) = self.roles.get(index) {
            if role == Limit::NewRituals {
                return Some((
                    SpellRule {
                        pool: Pool::Named,
                        amount: choose(self.picks?.get()),
                        limit: role,
                        listed_rank: listed,
                        learned_rank: listed,
                        ..rule(SpellOrigin::Unknown, Change::Learned)
                    },
                    self.threshold?,
                ));
            }
            if matches!(
                role,
                Limit::Creed | Limit::BattleFont | Limit::BothFonts | Limit::Channel
            ) {
                let level = if role == Limit::Creed {
                    match index {
                        0..=3 => self.threshold?,
                        4..=5 => 10,
                        _ => 14,
                    }
                } else {
                    self.threshold?
                };
                let slot_rank = match role {
                    Limit::Creed => Rank::Exact {
                        rank: match index {
                            0..=3 => 2,
                            4..=5 => 3,
                            _ => 4,
                        },
                    },
                    Limit::Channel => Rank::SameAsReplaced,
                    _ => Rank::Highest { offset: 0 },
                };
                let (change, trigger, duration) = if role == Limit::Channel {
                    (Change::Substitution, Trigger::Cast, SpellDuration::OneCast)
                } else {
                    (
                        Change::Preparation,
                        Trigger::DailyPreparations,
                        SpellDuration::UntilPreparation,
                    )
                };
                return Some((
                    SpellRule {
                        trigger,
                        duration,
                        pool: Pool::Named,
                        limit: role,
                        listed_rank: listed,
                        slot_rank,
                        ..rule(
                            SpellOrigin::Class {
                                tradition: SpellTradition::Divine,
                            },
                            change,
                        )
                    },
                    level,
                ));
            }
            if matches!(self.kind, Kind::Benefit | Kind::Fey) {
                let change = match role {
                    Limit::ConvertedFocus
                    | Limit::DailyRoll { .. }
                    | Limit::OncePerDayEach
                    | Limit::ConvertedFocusCantrip
                    | Limit::PerDay { .. }
                    | Limit::OncePerHour
                    | Limit::PerWeek { .. }
                    | Limit::EveryTenMinutes
                    | Limit::SingleUse
                    | Limit::UnspecifiedFrequency
                    | Limit::DailyChoice
                    | Limit::PreparedCantripChoice
                    | Limit::PreparedDailyChoice
                    | Limit::InnateChoice
                    | Limit::PermanentSelfChoice { .. }
                    | Limit::PetSpell { .. }
                    | Limit::MythicInnateChoice { .. }
                    | Limit::SharedInnateChoice { .. } => Change::Innate,
                    Limit::TemporaryRepertoire => Change::Repertoire,
                    Limit::HeightenedGrant => Change::Heighten,
                    Limit::FocusAccess | Limit::CurriculumAccess | Limit::ListOnly => Change::List,
                    Limit::SignatureIfKnown => Change::Signature,
                    Limit::FreeLearning => Change::LearnPermission,
                    Limit::Keepsake => Change::Book,
                    Limit::PreparedReplacement | Limit::TurnReplacement => Change::Substitution,
                    Limit::FrequencyChoice { .. } | Limit::Halcyon => Change::Casting,
                    Limit::SlotPermission => Change::Preparation,
                    Limit::RestrictedCast | Limit::Medic | Limit::RepertoireRequired => {
                        Change::Casting
                    }
                    Limit::FocusGrant
                    | Limit::FervorFocus
                    | Limit::FocusChoice
                    | Limit::AccessibleFocusChoice
                    | Limit::Grave
                    | Limit::Order
                    | Limit::Conflux
                    | Limit::ProtectedCantrip
                    | Limit::Hex
                    | Limit::Link => Change::Focus,
                    Limit::RepertoireChoice
                    | Limit::RepertoireAddition
                    | Limit::ApparitionAddition => Change::Repertoire,
                    Limit::Dirge => Change::Dirge,
                    Limit::Familiar => Change::Familiar,
                    Limit::DailyCast
                    | Limit::Fervor
                    | Limit::SlotFreeChoice
                    | Limit::SlotFreeAlternative
                    | Limit::OnDeath => Change::Casting,
                    _ => return None,
                };
                let member = self.members.get(key);
                // An item level is not an acquisition level. Its effect begins on use.
                let first = if self
                    .benefit_duration
                    .is_some_and(SpellDuration::requires_item)
                {
                    1
                } else {
                    self.threshold?
                };
                let level = member.and_then(|m| m.level).unwrap_or(first);
                let tradition = member.and_then(|m| m.tradition).or(self.tradition);
                let origin = self
                    .benefit_origin
                    .unwrap_or_else(|| match (change, tradition) {
                        (Change::Innate, Some(tradition)) => SpellOrigin::Innate { tradition },
                        _ => self.origin(),
                    });
                let cast_rank = match role {
                    Limit::Medic => Rank::Highest { offset: 2 },
                    Limit::MythicInnateChoice { .. } => Rank::HalfLevelUp,
                    Limit::PermanentSelfChoice { .. } => Rank::Unspecified,
                    Limit::RestrictedCast => Rank::Highest { offset: 0 },
                    _ if change == Change::Focus => Rank::HalfLevelUp,
                    _ if matches!(
                        change,
                        Change::Repertoire | Change::Dirge | Change::Familiar
                    ) =>
                    {
                        Rank::Unspecified
                    }
                    Limit::Fervor => Rank::SameAsReplaced,
                    Limit::RepertoireRequired => Rank::Unspecified,
                    Limit::FocusAccess
                    | Limit::ListOnly
                    | Limit::CurriculumAccess
                    | Limit::FreeLearning
                    | Limit::Keepsake
                    | Limit::SignatureIfKnown => Rank::Unspecified,
                    Limit::PreparedReplacement | Limit::TurnReplacement | Limit::SlotPermission => {
                        Rank::SameAsReplaced
                    }
                    _ => match self.ranks.get(index).copied().unwrap_or(printed) {
                        0 => Rank::HalfLevelUp,
                        rank => Rank::Exact { rank },
                    },
                };
                let cast_rank = member.and_then(|m| m.cast_rank).unwrap_or(cast_rank);
                let amount = if let Limit::DailyRoll { rolls, sides, face } = role {
                    if rolls == 0
                        || sides as usize != self.spells.len()
                        || face as usize != index + 1
                    {
                        return None;
                    }
                    Amount::Choose {
                        minimum: rolls,
                        maximum: rolls,
                        distinct: false,
                    }
                } else if matches!(role, Limit::DailyChoice | Limit::RepertoireChoice) {
                    choose(self.picks?.get())
                } else if self.order_explorer.is_some()
                    || matches!(
                        role,
                        Limit::SlotFreeChoice
                            | Limit::TemporaryRepertoire
                            | Limit::FrequencyChoice { .. }
                            | Limit::InnateChoice
                            | Limit::PetSpell { .. }
                            | Limit::MythicInnateChoice { .. }
                            | Limit::SharedInnateChoice { .. }
                            | Limit::PreparedCantripChoice
                            | Limit::PreparedDailyChoice
                            | Limit::FocusChoice
                            | Limit::AccessibleFocusChoice
                    )
                {
                    choose(1)
                } else if matches!(
                    change,
                    Change::Casting
                        | Change::LearnPermission
                        | Change::Preparation
                        | Change::Substitution
                ) {
                    Amount::Permission
                } else {
                    Amount::Add { count: 1 }
                };
                let recipient = if role == Limit::Medic {
                    SpellRecipient::Familiar
                } else {
                    self.recipient.unwrap_or(SpellRecipient::Caster)
                };
                let (trigger, duration) = match role {
                    Limit::RestrictedCast if self.kind == Kind::Fey => {
                        (Trigger::DailyPreparations, SpellDuration::OneCast)
                    }
                    Limit::TemporaryRepertoire => (
                        Trigger::AfterHarvestBlood {
                            per_hour: self.per_hour?,
                        },
                        SpellDuration::UntilReusePreparationOrDay,
                    ),
                    Limit::Fervor | Limit::OnDeath => (Trigger::Cast, SpellDuration::OneCast),
                    Limit::TurnReplacement => (
                        Trigger::Substitution { minutes: 0 },
                        SpellDuration::UntilPreparation,
                    ),
                    Limit::PreparedReplacement => (
                        Trigger::Substitution { minutes: 10 },
                        SpellDuration::UntilPreparation,
                    ),
                    Limit::SlotPermission => {
                        (Trigger::DailyPreparations, SpellDuration::UntilPreparation)
                    }
                    Limit::DailyRoll { .. }
                    | Limit::PreparedDailyChoice
                    | Limit::PreparedCantripChoice => {
                        (Trigger::DailyPreparations, SpellDuration::UntilPreparation)
                    }
                    Limit::RepertoireRequired => (Trigger::Cast, SpellDuration::OneCast),
                    _ if level > first => (Trigger::Level, SpellDuration::Lasting),
                    _ => (Trigger::Acquisition, SpellDuration::Lasting),
                };
                return Some((
                    SpellRule {
                        trigger,
                        duration: self.benefit_duration.unwrap_or(duration),
                        pool: Pool::Named,
                        limit: role,
                        recipient,
                        amount,
                        listed_rank: listed,
                        learned_rank: if role == Limit::TemporaryRepertoire {
                            Rank::BloodMagic {
                                base: 3,
                                surging: 4,
                                exultant: 7,
                            }
                        } else if matches!(
                            change,
                            Change::Repertoire | Change::Dirge | Change::Familiar | Change::Book
                        ) {
                            listed
                        } else {
                            Rank::Unspecified
                        },
                        cast_rank,
                        ..rule(origin, change)
                    },
                    level,
                ));
            }
            let (change, level) = match role {
                Limit::CantripChoice | Limit::FixedCantrip => (Change::Repertoire, self.threshold?),
                Limit::StudiousSpell => (
                    Change::Book,
                    *[7, 11, 13].get(index.checked_sub(self.spells.len().checked_sub(3)?)?)?,
                ),
                Limit::Gift => (
                    Change::Repertoire,
                    (*self.ranks.get(index)? * 2).saturating_sub(1).max(1),
                ),
                Limit::AdvancedBloodline => (Change::Focus, 6),
                Limit::GreaterBloodline => (Change::Focus, 10),
                Limit::Dirge => (Change::Dirge, 1),
                Limit::Familiar | Limit::FamiliarChoice => {
                    (Change::Familiar, self.threshold.unwrap_or(1))
                }
                Limit::Hex
                | Limit::HexChoice
                | Limit::Conflux
                | Limit::Link
                | Limit::Bloodline
                | Limit::Grave
                | Limit::Order => (Change::Focus, self.threshold.unwrap_or(1)),
                _ => return None,
            };
            let learned_rank = if role == Limit::Gift && printed != 0 {
                Rank::Exact {
                    rank: *self.ranks.get(index)?,
                }
            } else {
                listed
            };
            let amount = if matches!(
                role,
                Limit::HexChoice | Limit::FamiliarChoice | Limit::CantripChoice
            ) {
                choose(1)
            } else {
                Amount::Add { count: 1 }
            };
            return Some((
                SpellRule {
                    pool: Pool::Named,
                    limit: role,
                    amount,
                    listed_rank: listed,
                    learned_rank,
                    recipient: if change == Change::Familiar {
                        SpellRecipient::Familiar
                    } else {
                        SpellRecipient::Caster
                    },
                    trigger: match role {
                        Limit::Gift if level > 1 => Trigger::NewRank,
                        Limit::StudiousSpell => Trigger::Level,
                        Limit::CantripChoice | Limit::FixedCantrip => self
                            .path
                            .as_ref()
                            .map_or(Trigger::Acquisition, super::paths::Path::entry_trigger),
                        _ => Trigger::Acquisition,
                    },
                    cast_rank: if change == Change::Focus || printed == 0 {
                        Rank::HalfLevelUp
                    } else {
                        Rank::Unspecified
                    },
                    ..rule(self.origin(), change)
                },
                level,
            ));
        }
        let mut terms = rule(self.origin(), Change::Focus);
        terms.pool = Pool::Named;
        terms.amount = Amount::Add { count: 1 };
        terms.cast_rank = Rank::HalfLevelUp;
        terms.limit = match self.kind {
            Kind::Muse => {
                terms.change = Change::Repertoire;
                terms.learned_rank = Rank::Exact { rank: 1 };
                terms.cast_rank = Rank::Unspecified;
                Limit::Muse
            }
            Kind::Composition if index == 0 => Limit::Composition,
            Kind::Composition => {
                terms.learned_rank = Rank::Cantrip;
                Limit::ProtectedCantrip
            }
            Kind::Runelord => Limit::AdvancedSchool,
            _ if index == 0 => Limit::InitialSchool,
            _ => Limit::AdvancedSchool,
        };
        if terms.change == Change::Focus {
            terms.listed_rank = if terms.limit == Limit::ProtectedCantrip {
                Rank::Cantrip
            } else {
                Rank::Exact {
                    rank: *self.printed_ranks.get(index)?,
                }
            };
        }
        Some((
            terms,
            match terms.limit {
                Limit::AdvancedSchool => 8,
                Limit::OncePerDayEach => self.threshold?,
                _ => 1,
            },
        ))
    }
    fn indirect_member(&self, target: &RecordKey) -> bool {
        self.kind == Kind::Domain
            || self.indirect.contains_key(target)
            || self.written_names.contains_key(target)
            || self
                .member(target)
                .is_some_and(|(r, _)| matches!(r.limit, Limit::PetSpell { .. }))
    }
    pub(super) fn awards(
        &self,
        key: &RecordKey,
        links: &[ProficiencyLink],
        permits: impl Fn(&RecordKey, SpellBenefit) -> bool,
    ) -> Result<Vec<Award>, String> {
        let mut result = vec![];
        for target in self.curriculum.iter().flatten().chain(&self.spells) {
            let occurrence = if self.indirect_member(target) {
                // The verified journal or referenced roster owns the spell link.
                None
            } else {
                let mut source = links.iter().filter(|l| {
                    l.field == description()
                        && l.occurrence.is_some()
                        && l.target.as_ref() == Some(target)
                });
                let Some(link) = source.next() else {
                    return Err(format!("Missing spell link on {key} to {target}"));
                };
                let occurrences = self
                    .spells
                    .iter()
                    .position(|k| k == target)
                    .and_then(|i| self.mentions.get(i))
                    .copied()
                    .unwrap_or(1);
                if 1 + source.count() != occurrences {
                    return Err(format!("Spell link changed on {key} to {target}"));
                };
                link.occurrence.clone()
            };
            let mut award = if let Some((benefit, level)) = self.curriculum_option(target) {
                let mut award = spell_award(key, target, benefit, level);
                award.receipt.role = ReceiptRole::Offer;
                award.timing = curriculum_timing(level);
                award.condition = self.award_condition(key, target, Limit::None);
                award
            } else if let Some((benefit @ SpellBenefit::Innate { uses, .. }, level)) =
                self.innate(target)
            {
                let mut award = spell_award(key, target, benefit, level);
                award.timing = innate_timing(uses, level);
                award.condition = self.award_condition(key, target, Limit::None);
                if uses == InnateUses::SharedDaily {
                    award.receipt.role = ReceiptRole::Offer;
                }
                award
            } else if self.kind == Kind::Font {
                let position = self
                    .spells
                    .iter()
                    .position(|k| k == target)
                    .ok_or("Missing font spell")?;
                let (font, choice) = self.font.get(position).ok_or("Missing font choice")?;
                let level = self.threshold.ok_or("Missing font level")?;
                let mut award = spell_award(
                    key,
                    target,
                    SpellBenefit::FontPreparation { font: *font },
                    level,
                );
                award.timing = crate::progression::timing::spell(
                    Trigger::DailyPreparations,
                    Some(level),
                    Some(level),
                );
                award.receipt.role = ReceiptRole::Conditional;
                award.condition = Some(ActivationCondition::All(vec![
                    self.condition(Limit::None)
                        .ok_or("Missing cleric condition")?,
                    ActivationCondition::Test(choice.clone()),
                ]));
                award
            } else if let Some(s) = &self.sacrifice {
                let level = self.threshold.ok_or("Missing substitution level")?;
                let benefit = SpellBenefit::SacrificePreparation {
                    action: self
                        .action
                        .clone()
                        .ok_or("Missing action for preparation substitution")?,
                    minimum_remaining_slot: s.minimum_remaining_slot,
                    minimum_prepared_rank: s.minimum_prepared_rank,
                };
                let mut award = spell_award(key, target, benefit, level);
                award.timing = crate::progression::timing::spell(Trigger::Cast, Some(level), None);
                award.condition = self.award_condition(key, target, Limit::None);
                award
            } else {
                let (rule, level) = self
                    .member(target)
                    .ok_or_else(|| format!("Invalid spell member on {key}"))?;
                let mut award = spell_award(key, target, SpellBenefit::Rule { rule }, level);
                award.timing = named_timing(&rule, level);
                award.condition = self.award_condition(key, target, rule.limit);
                if rule.picks().is_some() {
                    award.receipt.role = ReceiptRole::Offer;
                }
                award
            };
            if !award
                .receipt
                .spell
                .as_ref()
                .is_some_and(|b| permits(target, b.clone()))
            {
                return Err(format!("Spell target changed on {key} to {target}"));
            }
            award.receipt.occurrence = occurrence;
            result.push(award);
        }
        Ok(result)
    }
}
fn innate_timing(uses: InnateUses, level: u8) -> atlas_domain::OutcomeTiming {
    let trigger = match uses {
        InnateUses::AtWill { .. } => Trigger::Acquisition,
        InnateUses::SharedDaily => Trigger::Cast,
    };
    let start = (!uses.duration().requires_item()).then_some(level);
    crate::progression::timing::spell(trigger, start, start)
}
fn curriculum_timing(level: u8) -> atlas_domain::OutcomeTiming {
    crate::progression::timing::spell(Trigger::NewRank, Some(1), Some(level))
}
fn named_timing(rule: &SpellRule, level: u8) -> atlas_domain::OutcomeTiming {
    let earliest = (!rule.duration.requires_item()).then_some(level);
    let provider = earliest.filter(|_| !matches!(rule.trigger, Trigger::NewRank | Trigger::Level));
    crate::progression::timing::spell(rule.trigger, provider, earliest)
}

pub(in crate::progression) fn valid(
    key: &RecordKey,
    receipt: &atlas_domain::Receipt,
    grant: &Grant,
    step: &atlas_domain::Step,
) -> bool {
    let Some(benefit) = &receipt.spell else {
        return false;
    };
    let level = step.timing.earliest_level.unwrap_or(1);
    let expected = match benefit {
        SpellBenefit::Curriculum {
            rank,
            pool: Pool::Curriculum | Pool::CurriculumAndBranch | Pool::CurriculumAndSin,
            ..
        } => curriculum_timing(match rank {
            Rank::Cantrip => 1,
            Rank::Exact {
                rank: rank @ 1..=10,
            } => rank * 2 - 1,
            _ => return false,
        }),
        SpellBenefit::FontPreparation { font } => {
            let Some(ActivationCondition::All(guards)) = &step.condition else {
                return false;
            };
            let [
                ActivationCondition::Test(GuardTest::Option {
                    family: GrantOption::Class,
                    value: class,
                    ..
                }),
                ActivationCondition::Test(GuardTest::Choice { value, .. }),
            ] = guards.as_slice()
            else {
                return false;
            };
            if class != "cleric" || value != font.as_str() {
                return false;
            }
            crate::progression::timing::spell(Trigger::DailyPreparations, Some(1), Some(1))
        }
        SpellBenefit::Innate { uses, .. } => innate_timing(*uses, level),
        SpellBenefit::Rule { rule } => named_timing(rule, level),
        _ => return false,
    };
    if key == &receipt.target
        || receipt.field != description()
        || grant.key != receipt.field
        || receipt.lane != atlas_domain::ReceiptLane::Fixed
        || receipt.declaration.is_some()
        || step.timing != expected
    {
        return false;
    }
    if let Some((
        pool,
        _,
        Amount::Choose {
            maximum: count,
            distinct,
            ..
        },
    )) = benefit.choice_terms()
    {
        let Some(choice) = &grant.choice else {
            return false;
        };
        let [option] = choice.options.as_slice() else {
            return false;
        };
        let [slot] = option.slots.as_slice() else {
            return false;
        };
        let atlas_domain::Domain::Records(keys) = &slot.domain else {
            return false;
        };
        option.picks == count
            && option.distinct == distinct
            && keys.contains(&receipt.target)
            // A shared curriculum can have fewer members on this one
            // supplier than the allowance over the combined roster.
            && (keys.len() >= usize::from(count)
                || matches!(pool, Pool::CurriculumAndBranch | Pool::CurriculumAndSin))
            && step.slot == Some(0)
            && step.option == Some(0)
            && receipt.role == ReceiptRole::Offer
    } else {
        grant.choice.is_none()
            && step.slot.is_none()
            && step.option.is_none()
            && receipt.role
                == if matches!(benefit, SpellBenefit::FontPreparation { .. }) {
                    ReceiptRole::Conditional
                } else {
                    ReceiptRole::Automatic
                }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(value: &str) -> RecordKey {
        RecordKey::parse(value).unwrap()
    }

    #[test]
    fn independent_earlier_sources_are_preserved_for_their_own_effects() {
        use super::super::SpellDependency;
        let mut row = review(&key("feats-srd:DBWfPOYZaupwo3rz")).unwrap().clone();
        let mage = review(&key("feats-srd:YNk0BekymS3bBvCT")).unwrap();
        row.effects.extend_from_slice(&mage.effects);
        assert_eq!(
            row.benefit_dependencies(),
            [
                SpellDependency::SameAlternateTradition(key("feats-srd:X9tKWtQrAcmn26Nv")),
                SpellDependency::AncestryInnate,
            ]
        );
    }

    #[test]
    fn alternate_tradition_requires_one_earlier_decision() {
        let adapted = key("feats-srd:X9tKWtQrAcmn26Nv");
        let adept = key("feats-srd:DBWfPOYZaupwo3rz");
        let mut rows = BTreeMap::from([
            (adapted.clone(), review(&adapted).unwrap().clone()),
            (adept.clone(), review(&adept).unwrap().clone()),
        ]);
        rosters::expand(&mut rows).unwrap();
        let earlier = rows.get_mut(&adapted).unwrap();
        earlier.adapted_from = Some(adept.clone());
        assert!(rosters::expand(&mut rows).is_err());
        rows.remove(&adapted);
        assert!(rosters::expand(&mut rows).is_err());
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_named_awards_match_their_exact_destinations() {
        use crate::progression::{
            awards::spells::SpellTarget,
            tests::{record, visit},
        };
        let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/spells");
        let mut targets = BTreeMap::new();
        visit(&root, &mut |_, doc| {
            let source = record("spells-srd", doc);
            if let Some(target) = SpellTarget::read(&source) {
                targets.insert(source.key().clone(), target);
            }
        });
        let mut substitutions = 0;
        for (owner, row) in &pinned().evidence.rows {
            let mut parts = vec![];
            let mut links = Vec::new();
            for (i, target) in row
                .curriculum
                .iter()
                .flatten()
                .chain(&row.spells)
                .enumerate()
            {
                let occurrences = row.mentions.get(i).copied().unwrap_or(1);
                for n in 0..occurrences {
                    links.push(ProficiencyLink {
                        field: description().into(),
                        occurrence: Some(format!("{i}/{n}")),
                        authored: target.to_string(),
                        target: Some(target.clone()),
                    });
                }
            }
            let awards = row
                .awards(owner, &links, |target, benefit| {
                    targets.get(target).is_some_and(|t| t.permits(benefit))
                })
                .unwrap_or_else(|err| panic!("{owner}: {err}"));
            if owner.to_string() == "feats-srd:mCXoiMLAbGHGsZS3" {
                let [award] = awards.as_slice() else {
                    panic!("one substitution")
                };
                assert_eq!(award.timing.earliest_level, Some(18));
                assert_eq!(award.timing.trigger, atlas_domain::OutcomeTrigger::Event);
                assert_eq!(award.receipt.target, key("spells-srd:bay4AfSu2iIozNNW"));
                assert_eq!(
                    award.receipt.spell,
                    Some(SpellBenefit::SacrificePreparation {
                        action: key("feats-srd:t3unBu3PX6AO0uIW"),
                        minimum_remaining_slot: 5,
                        minimum_prepared_rank: 5,
                    })
                );
                let benefit = award.receipt.spell.as_ref().unwrap();
                let action = key("feats-srd:t3unBu3PX6AO0uIW");
                // Check the independently specified boundaries against the
                // actual published terms, without executing a character action.
                let SpellBenefit::SacrificePreparation {
                    action: required,
                    minimum_remaining_slot,
                    minimum_prepared_rank,
                } = benefit
                else {
                    panic!()
                };
                let result = |used: &RecordKey, slot: u8, prepared: u8| {
                    (used == required
                        && slot >= *minimum_remaining_slot
                        && prepared >= *minimum_prepared_rank)
                        .then_some(prepared)
                };
                assert_eq!(result(owner, 5, 5), None);
                for (slot, sacrifice, cast) in [
                    (4, 5, None),
                    (5, 4, None),
                    (5, 5, Some(5)),
                    (5, 8, Some(8)),
                    (8, 5, Some(5)),
                ] {
                    assert_eq!(result(&action, slot, sacrifice), cast);
                }
            }
            crate::progression::awards::attach_receipts(&mut parts, awards, &[], &[]).unwrap();
            for mut part in parts {
                assert!(part.valid(), "Invalid grant on {owner}: {:?}", part.grant);
                if let Some(choice) = &mut part.grant.choice {
                    choice.options[0].distinct ^= true;
                    assert!(!part.valid(), "lost distinctness on {owner}");
                }
            }
            if row.sacrifice.is_some() {
                substitutions += 1;
            }
        }
        assert_eq!(substitutions, 1);
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn all_named_benefits_have_valid_members_and_sufficient_choices() {
        for (owner, row) in &pinned().evidence.rows {
            check(pinned(), owner, &row.source_hash).unwrap();
            if row.kind != Kind::Benefit || row.sacrifice.is_some() {
                continue;
            }
            for target in &row.spells {
                if let Some((benefit, level)) = row.innate(target) {
                    assert!((1..=20).contains(&level), "{owner}");
                    if let Some(terms) = benefit.choice_terms() {
                        assert!(row.spells.iter().filter_map(|s| row.innate(s)).any(|(other,l)|
                            l == level && other.choice_terms() == Some(terms)), "{owner}");
                    }
                    continue;
                }
                let (terms, level) = row.member(target).unwrap();
                assert!((1..=20).contains(&level), "{owner}");
                if let Some(picks) = terms.picks() {
                    let peers = row
                        .spells
                        .iter()
                        .filter_map(|k| row.member(k))
                        .filter(|(r, _)| {
                            r.selection_rank() == terms.selection_rank()
                                && (r.limit == terms.limit
                                    || matches!(
                                        (r.limit, terms.limit),
                                        (Limit::DailyRoll { .. }, Limit::DailyRoll { .. })
                                            | (Limit::PetSpell { .. }, Limit::PetSpell { .. })
                                    ))
                        })
                        .collect::<Vec<_>>();
                    assert!(peers.len() >= usize::from(picks), "{owner}");
                    assert!(
                        peers.iter().all(|(_, l)| *l == level
                            || (!row.occurrences.is_empty()
                                && [level, *l].iter().all(|start| row
                                    .occurrences
                                    .iter()
                                    .any(|o| o.minimum_level == *start)))),
                        "{owner}"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn a_shared_daily_use_survives_different_printed_ranks() {
        let row = pinned().source(&key("feats-srd:0UhGmal2reVQVhpQ")).unwrap();
        assert_eq!(row.spells.len(), 4);
        for (i, rank) in [2, 3, 5, 6].into_iter().enumerate() {
            let (benefit, level) = row.innate(&row.spells[i]).unwrap();
            assert_eq!(level, 17);
            assert_eq!(
                benefit,
                SpellBenefit::Innate {
                    origin: SpellOrigin::Innate {
                        tradition: SpellTradition::Occult
                    },
                    listed_rank: Rank::Exact { rank },
                    cast_rank: Rank::Exact { rank },
                    uses: if i == 0 {
                        InnateUses::AtWill {
                            duration: SpellDuration::Lasting,
                        }
                    } else {
                        InnateUses::SharedDaily
                    },
                }
            );
            assert_eq!(
                benefit.choice_terms(),
                (i != 0).then_some((Pool::Named, Rank::Unspecified, choose(1)))
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn separate_rank_choices_keep_their_own_levels_and_budget() {
        let row = pinned().source(&key("feats-srd:xxvKWQa2olCHoJ03")).unwrap();
        assert_eq!(row.spells.len(), 6);
        for (i, target) in row.spells.iter().enumerate() {
            let (rule, level) = row.member(target).unwrap();
            let rank = 1 + (i / 2) as u8;
            assert_eq!(level, 2 + 2 * rank);
            assert_eq!(rule.picks(), Some(1));
            assert_eq!(rule.selection_rank(), Rank::Exact { rank });
            assert_eq!(rule.learned_rank, rule.selection_rank());
            assert_eq!(rule.change, Change::Repertoire);
            assert_eq!(
                rule.trigger,
                if rank == 1 {
                    Trigger::Acquisition
                } else {
                    Trigger::Level
                }
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn conditional_spells_keep_individual_restrictions_and_later_levels() {
        let owner = key("backgrounds:p6ABkjwqe6gMi5BW");
        let row = pinned().source(&owner).unwrap();
        let condition = |i| row.award_condition(&owner, &row.spells[i], Limit::InnateChoice);
        assert!(condition(0).is_some());
        assert_eq!(condition(0), condition(1));
        assert_ne!(condition(0), condition(2));
        let curse = pinned().source(&key("feats-srd:fhwO3N3VoZ0ZpfjU")).unwrap();
        let milestones = curse
            .spells
            .iter()
            .map(|s| curse.member(s).unwrap().1)
            .collect::<Vec<_>>();
        assert_eq!(milestones, [8, 10, 12]);
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn roster_gifts_follow_their_source_and_do_not_invent_ranks() {
        let lookup = |name: &str| {
            pinned()
                .evidence
                .rows
                .values()
                .find(|s| s.name == name)
                .unwrap()
        };
        let life = lookup("Life");
        let levels = life
            .spells
            .iter()
            .map(|k| life.member(k).unwrap().1)
            .collect::<Vec<_>>();
        assert_eq!(levels, [1, 1, 3, 9, 1, 6, 12]);
        let (revelation, _) = life.member(&life.spells[5]).unwrap();
        assert_eq!(revelation.limit, Limit::AdvancedRevelation);
        assert_ne!(
            life.condition(revelation.limit),
            life.condition(Limit::InitialRevelation)
        );
        let spirit = lookup("Steward of Stone and Fire");
        let (gift, level) = spirit.member(&spirit.spells[3]).unwrap();
        assert_eq!(
            (level, gift.change, gift.limit, gift.duration),
            (
                5,
                Change::Repertoire,
                Limit::AttunedSignature,
                SpellDuration::WhileAttuned
            )
        );
        let (vessel, _) = spirit.member(&spirit.spells[10]).unwrap();
        assert_eq!(
            (vessel.change, vessel.limit),
            (Change::Focus, Limit::PrimaryApparition)
        );
        assert_eq!(lookup("Flames").domains, ["dust", "fire", "star", "sun"]);
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn learning_activity_is_uniquely_declared_and_source_bound() {
        let activities = REVIEWS
            .as_ref()
            .unwrap()
            .iter()
            .filter(|(_, row)| row.kind == Kind::Learn)
            .map(|(key, _)| key)
            .collect::<Vec<_>>();
        let activity = key("actionspf2e:Q5iIYCFdqJFM31GW");
        assert_eq!(activities, [&activity]);
        assert!(check(pinned(), &activity, "wrong").is_err());
        assert!(
            check(
                pinned(),
                &activity,
                "a476d93aedc5f9ce3f94234265685eaa05670a1a343c8bbaa74bcabfe723e6e5"
            )
            .unwrap()
            .is_some()
        );
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn repeatable_choices_keep_member_availability_separate_from_pick_identity() {
        let picks = |id: &str| {
            let owner = key(id);
            let row = pinned().source(&owner).unwrap();
            row.spells
                .iter()
                .map(|target| {
                    let (rule, level) = row.member(target).unwrap();
                    let receipt =
                        spell_award(&owner, target, SpellBenefit::Rule { rule }, level).receipt;
                    pinned().selection(&owner, &receipt).unwrap()
                })
                .collect::<Vec<_>>()
        };
        let plea = picks("feats-srd:qmORiUubF2CVgIva");
        for (ordinal, count) in [(1, 6), (2, 8), (3, 9)] {
            assert_eq!(
                plea.iter()
                    .filter(|p| p.occurrences.iter().any(|o| o.ordinal == ordinal))
                    .count(),
                count
            );
        }
        assert_ne!(plea[0].occurrences[0], plea[0].occurrences[1]);
        assert_eq!(
            (&plea[0].owner, plea[0].pool, plea[0].rank),
            (&plea[7].owner, plea[7].pool, plea[7].rank)
        );
        assert_eq!(plea[0].occurrences[1], plea[7].occurrences[0]);
        assert_eq!(plea[8].occurrences[0].heighten_all_to, Some(7));
        let dreams = picks("feats-srd:lH8FwUM9bX9rpVsa");
        assert_eq!(dreams[0].occurrences.len(), 2);
        assert!(dreams[1].occurrences[1].exclude_previous);
        let gem = pinned().source(&key("feats-srd:XRCqj74dG27MHNxQ")).unwrap();
        for spell in &gem.spells {
            let (rule, _) = gem.member(spell).unwrap();
            assert_eq!(rule.change, Change::Casting);
            assert_eq!(
                rule.picks(),
                (rule.limit == Limit::SlotFreeChoice).then_some(1)
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn each_extension_uses_the_parent_budget_and_cannot_invent_extra_picks() {
        let mut extensions = 0;
        let mut named = 0;
        for (owner, row) in &pinned().evidence.rows {
            assert!(check(pinned(), owner, "wrong").is_err());
            assert_eq!(row.spells.len(), row.printed_ranks.len());
            let parent = row.parent.as_ref().map(|k| pinned().source(k).unwrap());
            extensions += usize::from(parent.is_some());
            let mut unique = std::collections::BTreeSet::new();
            for (rank, roster) in row.curriculum.iter().enumerate() {
                for target in roster {
                    assert!(unique.insert(target), "{owner} repeats an option");
                    let (terms, level) = row.curriculum_option(target).unwrap();
                    assert_eq!(level, ((rank * 2).saturating_sub(1)).max(1) as u8);
                    let receipt = spell_award(owner, target, terms, level).receipt;
                    let pick = pinned().selection(owner, &receipt).unwrap();
                    if let Some(parent) = parent {
                        let combined = parent.curriculum[rank]
                            .iter()
                            .chain(roster)
                            .collect::<std::collections::BTreeSet<_>>();
                        assert!(combined.len() >= if rank == 1 { 2 } else { 1 });
                        if let Some(first) = parent.curriculum[rank].first() {
                            let (benefit, level) = parent.curriculum_option(first).unwrap();
                            let root = spell_award(&pick.owner, first, benefit, level).receipt;
                            let base = pinned().selection(&pick.owner, &root).unwrap();
                            assert_eq!(
                                (&pick.owner, pick.pool, pick.rank),
                                (&base.owner, base.pool, base.rank)
                            );
                            assert_eq!(
                                root.spell.unwrap().choice_terms(),
                                receipt.spell.unwrap().choice_terms()
                            );
                        }
                    }
                    named += 1;
                }
            }
        }
        assert_eq!((extensions, named), (12, 550));
        let shadow = pinned()
            .source(&key("classfeatures:0QAFC61tpP63GUQa"))
            .unwrap();
        let (advanced, level) = shadow.member(&key("spells-srd:alzFVef99eoNmDVP")).unwrap();
        assert_eq!(
            (advanced.limit, advanced.listed_rank, level),
            (Limit::AdvancedSchool, Rank::Exact { rank: 1 }, 8)
        );
    }

    #[test]
    #[ignore = "requires ATLAS_PF2E_SOURCE"]
    fn divine_access_evidence_and_apparition_duration_match_source() {
        use crate::progression::tests::fixture;

        use serde_json::json;
        let text = |path: &str| {
            fixture(path)["system"]["description"]["value"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let mystery = text("class-features/flames");
        assert!(mystery.contains("dust, fire, star, sun") && mystery.contains("Breathe Fire"));
        let access = text("class-features/divine-access");
        assert!(
            access.contains("up to three cleric spells")
                && access.contains("as soon as you can cast")
        );
        let deity = fixture("deities/archdevils/moloch");
        assert!(
            deity["system"]["domains"]["primary"]
                .as_array()
                .unwrap()
                .contains(&json!("fire"))
        );
        assert!(
            deity["system"]["spells"]["7"]
                .as_str()
                .unwrap()
                .ends_with(".Fiery Body")
        );
        let attunement = text("class-features/apparition-attunement");
        assert!(attunement.contains("removed from your apparition spell repertoire"));
        let source = pinned()
            .source(&key("classfeatures:M3q0KIyuMvSgUZH7"))
            .unwrap();
        for spell in &source.spells[..10] {
            let (received, _) = source.member(spell).unwrap();
            assert_eq!(received.duration, SpellDuration::WhileAttuned);
            assert_eq!(
                serde_json::from_value::<SpellRule>(json!(received)).unwrap(),
                received
            );
        }
    }
}
