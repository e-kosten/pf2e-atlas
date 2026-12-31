//! Source-bound rosters. Index zero in a curriculum is the cantrip row.
//! Exact addresses are resolved against the current publication, never by title.
mod rosters;
use super::*;
use crate::progression::{
    ProficiencyLink,
    awards::{Award, spell_award},
};
use atlas_domain::{
    ActivationCondition, GrantOption, GuardTest, ReceiptRole, SpellAmount as Amount, SpellBenefit,
    SpellChange as Change, SpellDuration, SpellLimit as Limit, SpellOrigin, SpellPool as Pool,
    SpellRank as Rank, SpellRecipient, SpellRule, SpellTrigger as Trigger,
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    School,
    Trunk,
    Branch,
    Unified,
    Runelord,
    Sin,
    Elemental,
    Muse,
    Innate,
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
    Benefit,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::progression) struct SourceRule {
    pub(super) path: Option<super::paths::Path>,
    #[serde(default)]
    pub(super) written_names: BTreeMap<RecordKey, String>,
    pub(super) curriculum_source: Option<RecordKey>,
    pub(super) order_explorer: Option<RecordKey>,
    pub(super) roster_source: Option<RecordKey>,
    #[serde(default)]
    pub(super) roster_includes: Vec<RecordKey>,
    #[serde(default)]
    pub(super) allowed_schools: Vec<RecordKey>,
    #[serde(skip)]
    pub(super) indirect: BTreeMap<RecordKey, Vec<RecordKey>>,
    #[serde(default)]
    pub(super) effects: Vec<Supplement>,
    #[serde(default)]
    pub alternatives: bool,
    benefit_origin: Option<SpellOrigin>,
    benefit_duration: Option<SpellDuration>,
    pub requirement: Option<String>,
    #[serde(default)]
    members: BTreeMap<RecordKey, MemberTerms>,
    recipient: Option<SpellRecipient>,
    #[serde(default)]
    pub occurrences: Vec<atlas_domain::SpellOccurrence>,
    pub shared_terms: Option<String>,
    #[serde(default)]
    pub mentions: Vec<usize>,
    pub name: String,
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
    pub branches: Vec<String>,
    pub threshold: Option<u8>,
    pub(super) kind: Kind,
    pub source_hash: String,
    #[serde(default)]
    pub curriculum: Vec<Vec<RecordKey>>,
    #[serde(default)]
    pub spells: Vec<RecordKey>,
    #[serde(default)]
    pub printed_ranks: Vec<u8>,
    pub parent: Option<RecordKey>,
    pub unresolved: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JournalBranch {
    pub digest: String,
    pub page: String,
    pub producer: RecordKey,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberTerms {
    cast_rank: Option<Rank>,
    level: Option<u8>,
    requirement: Option<String>,
    tradition: Option<SpellTradition>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Supplement {
    pub origin: Option<SpellOrigin>,
    pub recipient: Option<SpellRecipient>,
    pub pool: Option<Pool>,
    pub text: String,
    pub level: Option<u8>,
    pub change: Change,
    pub trigger: Option<Trigger>,
    pub enhancement: Option<String>,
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
        if let Some(v) = self.duration {
            terms.duration = v
        }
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
static CATALOG: LazyLock<Result<BTreeMap<RecordKey, SourceRule>, String>> = LazyLock::new(|| {
    let mut rules: BTreeMap<RecordKey, SourceRule> =
        serde_json::from_str(super::DECLARATIONS).map_err(|e| e.to_string())?;
    for (key, row) in &rules {
        if row.path.as_ref().is_some_and(|path| !path.valid_cantrips()) {
            return Err(format!("Invalid archetype cantrip terms on {key}"));
        }
    }
    let mystery_domains: std::collections::BTreeSet<_> = rules
        .values()
        .filter(|r| r.kind == Kind::Mystery)
        .flat_map(|r| r.domains.iter().cloned())
        .collect();
    for row in rules.values_mut().filter(|r| r.kind == Kind::Domain) {
        if row.mystery_domains {
            row.domains = mystery_domains.iter().cloned().collect();
        }
        if row.domains.iter().any(|slug| {
            !domains::catalog().is_ok_and(|c| c.domains.iter().any(|d| &d.slug == slug))
        }) {
            return Err(format!("Unknown spell domain on {}", row.name));
        }
        let advanced = match row.domain_limit {
            Some(Limit::DomainSpell | Limit::AlternateDomain) => false,
            Some(Limit::AdvancedDomain) => true,
            _ => return Err(format!("Invalid domain stage on {}", row.name)),
        };
        for domain in &domains::catalog()?.domains {
            if !row.domains.is_empty() && !row.domains.contains(&domain.slug) {
                continue;
            }
            row.spells.push(if advanced {
                domain.advanced.clone()
            } else {
                domain.initial.clone()
            });
            row.printed_ranks.push(if advanced { 4 } else { 1 });
        }
    }
    rosters::expand(&mut rules)?;
    Ok(rules)
});
pub(super) fn mysteries() -> Option<std::collections::BTreeMap<RecordKey, Vec<String>>> {
    Some(
        CATALOG
            .as_ref()
            .ok()?
            .iter()
            .filter(|(_, r)| r.kind == Kind::Mystery)
            .map(|(id, r)| (id.clone(), r.domains.clone()))
            .collect(),
    )
}
impl SpellAdvancementPreparation {
    /// Resolve the base acquisition feature by the same selector that guards
    /// its lists. A dedication never supplies the class's full schedule.
    pub fn casting_provider(
        selector: atlas_domain::ClassTraditionSource,
    ) -> Option<&'static RecordKey> {
        CATALOG.as_ref().ok()?.iter().find_map(|(key, row)| {
            (row.kind == Kind::Casting && row.selector == Some(selector)).then_some(key)
        })
    }
}
pub(in crate::progression) fn source(key: &RecordKey) -> Option<&'static SourceRule> {
    CATALOG.as_ref().ok()?.get(key)
}
pub(super) fn check(key: &RecordKey, hash: &str) -> Result<Option<&'static SourceRule>, String> {
    let Some(row) = CATALOG.as_ref().map_err(|e| e.to_string())?.get(key) else {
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
        || !row.mentions.is_empty() && row.mentions.len() != row.spells.len()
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
                    Rank::HalfLevelUp | Rank::Unspecified => false,
                    _ => true,
                })
        })
        || row.roles.iter().any(|r| {
            matches!(
                r,
                Limit::FrequencyChoice { daily: 0 }
                    | Limit::PerDay { count: 0 }
                    | Limit::SharedInnateChoice { daily: 0 }
                    | Limit::PerWeek { count: 0 }
                    | Limit::DailyChoice { picks: 0 }
                    | Limit::RepertoireChoice { picks: 0 }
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
            && (row.spells.len() != 7
                || row.ranks.len() != 4
                || !row.printed_ranks.starts_with(&row.ranks)))
        || (row.kind == Kind::Apparition
            && (row.spells.len() != 11
                || row.printed_ranks[..10] != [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]))
        || row.printed_ranks.iter().any(|r| *r > 10)
        || row
            .path
            .as_ref()
            .and_then(|p| p.initial_ability.as_ref())
            .is_some_and(|p| source(p).is_none_or(|s| s.kind != Kind::Evidence))
        || row.parent.as_ref().is_some_and(|p| source(p).is_none())
        || (!row.curriculum.is_empty() && row.curriculum.len() != 10)
    {
        return Err(format!("Invalid spell declaration on {key}"));
    }
    if row.source_hash != hash {
        return Err(format!("Spell source changed for {} ({key})", row.name));
    }
    Ok(Some(row))
}
pub(super) fn primary_limits() -> Vec<(&'static RecordKey, u8, u8)> {
    CATALOG
        .as_ref()
        .into_iter()
        .flat_map(|c| c.iter())
        .filter_map(|(key, row)| {
            row.effects.iter().find_map(|effect| {
                let (Some(Limit::PrimaryApparition), Some(Amount::Within { count })) =
                    (effect.limit, effect.amount)
                else {
                    return None;
                };
                Some((key, effect.level?, count))
            })
        })
        .collect()
}
pub(super) fn attunements() -> Vec<(&'static RecordKey, u8, u8)> {
    let mut entries = CATALOG
        .as_ref()
        .into_iter()
        .flat_map(|c| c.iter())
        .filter_map(|(key, row)| {
            (row.kind == Kind::Attunement).then_some((key, row.threshold?, row.attunement_count()?))
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|(_, level, _)| *level);
    entries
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
            Innate | ArcaneCantrip => SpellOrigin::Innate { tradition: Arcane },
            Learn | Signature => SpellOrigin::PreviousCastingSource,
            Expansion => SpellOrigin::Class { tradition: Arcane },
            _ => self
                .tradition
                .map_or(SpellOrigin::SelectedTradition, |tradition| {
                    SpellOrigin::Class { tradition }
                }),
        }
    }
    pub(super) fn condition(&self, limit: Limit) -> Option<ActivationCondition> {
        let class = class_guard(&self.class_name.as_deref()?.to_ascii_lowercase());
        let mut tests = vec![class];
        if matches!(self.kind, Kind::Sin | Kind::Runelord) {
            tests.push(guard(GrantOption::Feature, "runelord"))
        }
        if let Some(parent) = &self.parent
            && let Some(row) = source(parent)
        {
            tests.push(guard(
                GrantOption::Feature,
                &crate::source_record::foundry_slug(&row.name),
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
        if matches!(limit, Limit::CantripChoice | Limit::FixedCantrip)
            && let Some(test) = self.path.as_ref().and_then(super::paths::Path::entry_guard)
        {
            return Some(ActivationCondition::Test(GuardTest::Capability { test }));
        }
        if let Some(domain) = domains::member(target, limit) {
            let text = if let Some(prior) = &self.requirement {
                format!("{} · {prior}", domain.slug)
            } else if limit == Limit::AdvancedDomain {
                format!("Requires the initial spell of the {} domain.", domain.slug)
            } else if limit == Limit::AlternateDomain {
                format!(
                    "Your deity must offer {} as an alternate domain.",
                    domain.slug
                )
            } else {
                format!("Your deity must grant the {} domain.", domain.slug)
            };
            return Some(ActivationCondition::Test(GuardTest::Capability {
                test: atlas_domain::CapabilityGuard::Restriction { text },
            }));
        }
        if let Some(condition) = self.inherited_condition(provider, target) {
            return Some(condition);
        }
        let base = self.condition(limit);
        if let Some(text) = self
            .members
            .get(target)
            .and_then(|m| m.requirement.as_ref())
            .or(self.requirement.as_ref())
        {
            return Some(ActivationCondition::Test(GuardTest::Capability {
                test: atlas_domain::CapabilityGuard::Restriction { text: text.clone() },
            }));
        }
        let Some(branch) = self.branch_condition(provider, target) else {
            return base;
        };
        Some(match base {
            Some(c) => ActivationCondition::All(vec![c, branch]),
            None => branch,
        })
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
                providers: vec![provider.to_string()],
                flag: flag.clone(),
                value,
            })
        };
        let value = self.branches.get(at)?.clone();
        let guard = if flag == "elementalBloodline"
            && value == "air"
            && self.ranks.get(index) == Some(&6)
        {
            ActivationCondition::Any(vec![selected(value), selected("metal".into())])
        } else {
            selected(value)
        };
        Some(guard)
    }

    pub(super) fn member(&self, key: &RecordKey) -> Option<(SpellRule, u8)> {
        if let Some(rank) = self.curriculum.iter().position(|r| r.contains(key)) {
            let rank = u8::try_from(rank).ok()?;
            let listed = if rank == 0 {
                Rank::Cantrip
            } else {
                Rank::Exact { rank }
            };
            return Some((
                SpellRule {
                    listed_rank: listed,
                    learned_rank: listed,
                    pool: self.pool(),
                    amount: choose(if rank == 1 { 2 } else { 1 }),
                    trigger: if rank > 1 {
                        Trigger::NewRank
                    } else {
                        Trigger::Acquisition
                    },
                    limit: if rank > 1 {
                        Limit::NewCurriculumRank
                    } else {
                        Limit::None
                    },
                    ..rule(self.origin(), Change::Book)
                },
                (rank * 2).saturating_sub(1).max(1),
            ));
        }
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
        if let Some(&role) = self.roles.get(index) {
            if matches!(
                role,
                Limit::Creed
                    | Limit::BattleFont
                    | Limit::FontPermission
                    | Limit::BothFonts
                    | Limit::Channel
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
                    | Limit::AtWill
                    | Limit::CovenChoice
                    | Limit::PerDay { .. }
                    | Limit::OncePerHour
                    | Limit::PerWeek { .. }
                    | Limit::EveryTenMinutes
                    | Limit::SingleUse
                    | Limit::UnspecifiedFrequency
                    | Limit::DailyChoice { .. }
                    | Limit::PreparedCantripChoice
                    | Limit::PreparedDailyChoice
                    | Limit::SharedDailyChoice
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
                    Limit::RepertoireChoice { .. }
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
                let first = if self.benefit_duration == Some(SpellDuration::WhileEquipped) {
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
                } else if let Limit::DailyChoice { picks } | Limit::RepertoireChoice { picks } =
                    role
                {
                    choose(picks)
                } else if self.order_explorer.is_some()
                    || matches!(
                        role,
                        Limit::SlotFreeChoice
                            | Limit::TemporaryRepertoire
                            | Limit::CovenChoice
                            | Limit::FrequencyChoice { .. }
                            | Limit::InnateChoice
                            | Limit::PetSpell { .. }
                            | Limit::MythicInnateChoice { .. }
                            | Limit::SharedInnateChoice { .. }
                            | Limit::PreparedCantripChoice
                            | Limit::PreparedDailyChoice
                            | Limit::SharedDailyChoice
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
                    Limit::TemporaryRepertoire => {
                        (Trigger::Cast, SpellDuration::UntilReusePreparationOrDay)
                    }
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
                    Limit::SharedDailyChoice => (Trigger::Cast, SpellDuration::OneCast),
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
                            Rank::Exact { rank: 3 }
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
        if matches!(self.kind, Kind::Mystery | Kind::Apparition) {
            let attuned = self.kind == Kind::Apparition;
            let focus = if attuned { index == 10 } else { index >= 4 };
            let (limit, level) = match (attuned, index) {
                (true, 10) => (Limit::PrimaryApparition, 1),
                (false, 4) => (Limit::InitialRevelation, 1),
                (false, 5) => (Limit::AdvancedRevelation, 6),
                (false, 6) => (Limit::GreaterRevelation, 12),
                _ => (
                    if attuned {
                        Limit::AttunedSignature
                    } else {
                        Limit::MysteryGift
                    },
                    (printed * 2).saturating_sub(1).max(1),
                ),
            };
            return Some((
                SpellRule {
                    listed_rank: listed,
                    learned_rank: listed,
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
            Kind::Innate => {
                terms.change = Change::Innate;
                terms.listed_rank = listed;
                terms.cast_rank = Rank::Exact { rank: 2 };
                Limit::OncePerDayEach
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
                Limit::OncePerDayEach => 9,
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
            let (rule, level) = self
                .member(target)
                .ok_or_else(|| format!("Invalid spell member on {key}"))?;
            let benefit = SpellBenefit::Rule { rule };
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
                let duplicate = self.branch.as_deref() == Some("elementalBloodline")
                    && matches!(self.award_condition(key,target,rule.limit),Some(ActivationCondition::All(ref tests)) if tests.iter().any(|g|matches!(g,ActivationCondition::Any(_))));
                let occurrences = self
                    .spells
                    .iter()
                    .position(|k| k == target)
                    .and_then(|i| self.mentions.get(i))
                    .copied()
                    .unwrap_or(1 + usize::from(duplicate));
                if 1 + source.count() != occurrences {
                    return Err(format!("Spell link changed on {key} to {target}"));
                };
                link.occurrence.clone()
            };
            if !permits(target, benefit) {
                return Err(format!("Spell target changed on {key} to {target}"));
            }
            let mut award = spell_award(key, target, benefit, level);
            award.timing = named_timing(&rule, level);
            award.receipt.occurrence = occurrence;
            award.condition = self.award_condition(key, target, rule.limit);

            if rule.picks().is_some() {
                award.receipt.role = ReceiptRole::Offer;
            }
            result.push(award);
        }
        Ok(result)
    }
}
fn named_timing(rule: &SpellRule, level: u8) -> atlas_domain::OutcomeTiming {
    let earliest = (rule.duration != SpellDuration::WhileEquipped).then_some(level);
    let provider = earliest.filter(|_| !matches!(rule.trigger, Trigger::NewRank | Trigger::Level));
    crate::progression::timing::spell(rule.trigger, provider, earliest)
}

fn same_choice(a: SpellRule, b: SpellRule) -> bool {
    a.selection_rank() == b.selection_rank()
        && (a.limit == b.limit
            || matches!(
                (a.limit, b.limit),
                (Limit::PetSpell { .. }, Limit::PetSpell { .. })
                    | (Limit::DailyRoll { .. }, Limit::DailyRoll { .. })
            ))
}
pub(in crate::progression) fn valid(
    key: &RecordKey,
    receipt: &atlas_domain::Receipt,
    grant: &Grant,
    step: &atlas_domain::Step,
) -> bool {
    let Some(row) = source(key) else { return false };
    let Some((rule, level)) = row.member(&receipt.target) else {
        return false;
    };
    if receipt.spell != Some(SpellBenefit::Rule { rule })
        || receipt.field != description()
        || grant.key != receipt.field
        || receipt.occurrence.is_none() != row.indirect_member(&receipt.target)
        || receipt.lane != atlas_domain::ReceiptLane::Fixed
        || receipt.declaration.is_some()
        || step.condition != row.award_condition(key, &receipt.target, rule.limit)
        || step.timing != named_timing(&rule, level)
    {
        return false;
    }
    if let Some(count) = rule.picks() {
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
            && (row.curriculum.contains(keys)
                || (rule.pool == Pool::Named
                    && row
                        .spells
                        .iter()
                        .filter(|k| row.member(k).is_some_and(|(r, _)| same_choice(r, rule)))
                        .eq(keys.iter())))
            && step.slot == Some(0)
            && step.option == Some(0)
            && receipt.role == ReceiptRole::Offer
    } else {
        grant.choice.is_none()
            && step.slot.is_none()
            && step.option.is_none()
            && receipt.role == ReceiptRole::Automatic
    }
}

mod gifts;

#[cfg(test)]
mod tests {
    use super::*;
    fn key(value: &str) -> RecordKey {
        RecordKey::parse(value).unwrap()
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
        let mut mismatches = vec![];
        for (owner, row) in CATALOG.as_ref().unwrap() {
            for key in row.spells.iter().chain(row.curriculum.iter().flatten()) {
                let (rule, _) = row.member(key).unwrap();
                if !targets
                    .get(key)
                    .is_some_and(|target| target.permits(SpellBenefit::Rule { rule }))
                {
                    mismatches.push((owner, key, rule.change, rule.listed_rank));
                }
            }
        }
        assert!(mismatches.is_empty(), "{mismatches:?}");
    }

    #[test]
    fn all_named_benefits_have_valid_members_and_sufficient_choices() {
        for (owner, row) in CATALOG.as_ref().unwrap() {
            check(owner, &row.source_hash).unwrap();
            if row.kind != Kind::Benefit {
                continue;
            }
            for target in &row.spells {
                let (terms, level) = row.member(target).unwrap();
                assert!((1..=20).contains(&level), "{owner}");
                if let Some(picks) = terms.picks() {
                    let peers = row
                        .spells
                        .iter()
                        .map(|k| row.member(k).unwrap())
                        .filter(|(r, _)| same_choice(*r, terms))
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
    fn a_shared_daily_use_survives_different_printed_ranks() {
        let row = source(&key("feats-srd:0UhGmal2reVQVhpQ")).unwrap();
        let (independent, level) = row.member(&row.spells[0]).unwrap();
        assert_eq!(level, 17);
        assert_eq!(independent.limit, Limit::AtWill);
        assert_eq!(independent.picks(), None);
        for (target, rank) in row.spells[1..].iter().zip([3, 5, 6]) {
            let (rule, _) = row.member(target).unwrap();
            assert_eq!(rule.limit, Limit::SharedDailyChoice);
            assert_eq!(rule.picks(), Some(1));
            assert_eq!(rule.selection_rank(), Rank::Unspecified);
            assert_eq!(rule.cast_rank, Rank::Exact { rank });
            assert_eq!(
                (rule.trigger, rule.duration),
                (Trigger::Cast, SpellDuration::OneCast)
            );
        }
    }

    #[test]
    fn separate_rank_choices_keep_their_own_levels_and_budget() {
        let row = source(&key("feats-srd:xxvKWQa2olCHoJ03")).unwrap();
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
    fn conditional_spells_keep_individual_restrictions_and_later_levels() {
        let owner = key("backgrounds:p6ABkjwqe6gMi5BW");
        let row = source(&owner).unwrap();
        let condition = |i| row.award_condition(&owner, &row.spells[i], Limit::InnateChoice);
        assert!(condition(0).is_some());
        assert_eq!(condition(0), condition(1));
        assert_ne!(condition(0), condition(2));
        let curse = source(&key("feats-srd:fhwO3N3VoZ0ZpfjU")).unwrap();
        let milestones = curse
            .spells
            .iter()
            .map(|s| curse.member(s).unwrap().1)
            .collect::<Vec<_>>();
        assert_eq!(milestones, [8, 10, 12]);
    }

    #[test]
    fn roster_gifts_follow_their_source_and_do_not_invent_ranks() {
        let lookup = |name: &str| {
            CATALOG
                .as_ref()
                .unwrap()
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
    fn learning_activity_is_uniquely_declared_and_source_bound() {
        let activities = CATALOG
            .as_ref()
            .unwrap()
            .iter()
            .filter(|(_, row)| row.kind == Kind::Learn)
            .map(|(key, _)| key)
            .collect::<Vec<_>>();
        let activity = key("actionspf2e:Q5iIYCFdqJFM31GW");
        assert_eq!(activities, [&activity]);
        assert!(check(&activity, "wrong").is_err());
        assert!(
            check(
                &activity,
                "a476d93aedc5f9ce3f94234265685eaa05670a1a343c8bbaa74bcabfe723e6e5"
            )
            .unwrap()
            .is_some()
        );
    }

    #[test]
    fn repeatable_choices_keep_member_availability_separate_from_pick_identity() {
        let picks = |id: &str| {
            let owner = key(id);
            let row = source(&owner).unwrap();
            row.spells
                .iter()
                .map(|target| {
                    let (rule, level) = row.member(target).unwrap();
                    let receipt =
                        spell_award(&owner, target, SpellBenefit::Rule { rule }, level).receipt;
                    SpellAdvancementPreparation::selection(&owner, &receipt).unwrap()
                })
                .collect::<Vec<_>>()
        };
        let plea = picks("feats-srd:qmORiUubF2CVgIva");
        for (ordinal, count) in [(1, 6), (2, 8), (3, 9)] {
            assert_eq!(
                plea.iter()
                    .filter(|p| p.budget_at(ordinal).is_some())
                    .count(),
                count
            );
        }
        assert!(plea[0].budget_at(1) != plea[0].budget_at(2));
        assert!(plea[0].budget_at(2) == plea[7].budget_at(2));
        assert_eq!(plea[8].occurrences[0].heighten_all_to, Some(7));
        let dreams = picks("feats-srd:lH8FwUM9bX9rpVsa");
        assert_eq!(dreams[0].occurrences.len(), 2);
        assert!(dreams[1].occurrences[1].exclude_previous);
        let gem = source(&key("feats-srd:XRCqj74dG27MHNxQ")).unwrap();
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
    fn each_extension_uses_the_parent_budget_and_cannot_invent_extra_picks() {
        let mut extensions = 0;
        let mut named = 0;
        for (owner, row) in CATALOG.as_ref().unwrap() {
            assert!(check(owner, "wrong").is_err());
            assert_eq!(row.spells.len(), row.printed_ranks.len());
            let parent = row.parent.as_ref().map(|k| source(k).unwrap());
            extensions += usize::from(parent.is_some());
            let mut unique = std::collections::BTreeSet::new();
            for (rank, roster) in row.curriculum.iter().enumerate() {
                for target in roster {
                    assert!(unique.insert(target), "{owner} repeats an option");
                    let (terms, level) = row.member(target).unwrap();
                    assert_eq!(level, ((rank * 2).saturating_sub(1)).max(1) as u8);
                    let receipt =
                        spell_award(owner, target, SpellBenefit::Rule { rule: terms }, level)
                            .receipt;
                    let pick = SpellAdvancementPreparation::selection(owner, &receipt).unwrap();
                    if let Some(parent) = parent {
                        let combined = parent.curriculum[rank]
                            .iter()
                            .chain(roster)
                            .collect::<std::collections::BTreeSet<_>>();
                        assert!(combined.len() >= usize::from(terms.picks().unwrap()));
                        if let Some(first) = parent.curriculum[rank].first() {
                            let (rule, level) = parent.member(first).unwrap();
                            let root =
                                spell_award(&pick.owner, first, SpellBenefit::Rule { rule }, level)
                                    .receipt;
                            assert!(
                                pick.same_budget(
                                    &SpellAdvancementPreparation::selection(&pick.owner, &root)
                                        .unwrap()
                                )
                            )
                        }
                    }
                    named += 1;
                }
            }
        }
        assert_eq!((extensions, named), (12, 550));
        let shadow = source(&key("classfeatures:0QAFC61tpP63GUQa")).unwrap();
        let (advanced, level) = shadow.member(&key("spells-srd:alzFVef99eoNmDVP")).unwrap();
        assert_eq!(
            (advanced.limit, advanced.listed_rank, level),
            (Limit::AdvancedSchool, Rank::Exact { rank: 1 }, 8)
        );
    }

    #[test]
    #[ignore = "requires ATLAS_PF2E_SOURCE"]
    fn delayed_knowledge_temporary_sources_and_converted_slots_are_distinct() {
        use crate::progression::tests::fixture;
        use atlas_domain::{SpellSelection, SpellTradition::*};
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
        let pick = SpellSelection {
            occurrences: Vec::new(),
            admission: None,
            suppliers: Vec::new(),
            domain: None,
            owner: key("classfeatures:iwAzV1IlQ2pMHQoB"),
            extension: Some(key("deities:g1VxllMjs2YRIJAm")),
            field: description().into(),
            pool: Pool::ChosenSource,
            amount: Amount::Choose {
                minimum: 0,
                maximum: 3,
                distinct: true,
            },
            rank: Rank::EachAvailable,
        };
        let list = SpellRule {
            listed_rank: Rank::Exact { rank: 7 },
            pool: pick.pool,
            amount: pick.amount,
            ..rule(SpellOrigin::Class { tradition: Divine }, Change::List)
        };
        let known = SpellRule {
            change: Change::Repertoire,
            learned_rank: list.listed_rank,
            trigger: Trigger::NewRank,
            limit: Limit::PriorSelection,
            amount: Amount::Add { count: 1 },
            ..list
        };
        assert_eq!(known.picks(), None);
        assert_ne!(known.trigger, list.trigger);
        let attunement = text("class-features/apparition-attunement");
        assert!(attunement.contains("removed from your apparition spell repertoire"));
        let temporary = SpellRule {
            trigger: Trigger::Attunement,
            duration: SpellDuration::WhileAttuned,
            limit: Limit::RequiresAttunement,
            ..known
        };
        let mut contributions = vec![known, temporary];
        contributions.retain(|rule| rule.duration != SpellDuration::WhileAttuned);
        assert_eq!(contributions, [known]);
        let master = text("feats/class/summoner/level-6/master-summoner");
        let legendary = text("feats/class/summoner/level-20/legendary-summoner");
        assert!(master.contains("two summoning slots of the same spell rank"));
        assert!(legendary.contains("9th-rank") && legendary.contains("heightened to 10th rank"));
        let converted = SpellRule {
            trigger: Trigger::DailyPreparations,
            amount: Amount::Exchange {
                input: 1,
                output: 2,
            },
            slot_rank: Rank::Exact { rank: 9 },
            limit: Limit::SummonOrIncarnate,
            duration: SpellDuration::UntilPreparation,
            ..rule(SpellOrigin::SelectedTradition, Change::Exchange)
        };
        let cast = SpellRule {
            change: Change::Casting,
            trigger: Trigger::Cast,
            amount: Amount::Permission,
            cast_rank: Rank::Exact { rank: 10 },
            ..converted
        };
        assert_eq!(cast.slot_rank, Rank::Exact { rank: 9 });
        let uncertain = SpellRule {
            change: Change::Unknown,
            limit: Limit::Disputed,
            ..list
        };
        assert!(uncertain.change.name().is_none());
        for terms in [list, known, temporary, converted, cast, uncertain] {
            assert_eq!(
                serde_json::from_value::<SpellRule>(json!(terms)).unwrap(),
                terms
            );
        }
        println!(
            "SPELL_FIXTURES {}",
            json!({"test_only":true,"divine_access":{"mystery":"classfeatures:GTSvbFb36InvuH0w","domain":"fire","selection":pick,"target":"spells-srd:XS7Wyh5YC0NWeWyB","list":list,"repertoire_from_same_selection":known},"attunement":{"provider":"classfeatures:AHMjKkIx21AoMc9W","benefit":temporary,"remaining_after_dispersion":contributions},"summoner":{"conversion":converted,"cast":cast},"contested":uncertain})
        );
    }
}
