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
    ActivationCondition, CastGrant as Cast, FocusSpell as F, GrantOption, GuardTest, InnateUses,
    ListAccess, PreparationGrant, ReceiptRole, RepertoireGrant as Entry, Replacement,
    SpellAmount as Amount, SpellBenefit, SpellChange as Change, SpellContribution, SpellDuration,
    SpellOperation as Op, SpellOrigin, SpellPool as Pool, SpellRank as Rank, SpellRecipient,
    SpellTrigger as Trigger, StudyGrant,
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
fn benefit() -> Kind {
    Kind::Benefit
}

/// A reviewed role for one linked spell. Carry terms straight through to
/// the receipt except where the rank or grant depends on the source row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Member {
    Focus(F),
    FocusGrant,
    Innate(InnateUses),
    Repertoire(Entry),
    Cast(Cast),
    Study(StudyGrant),
    Access(ListAccess),
    Substitute(Replacement),
    NewRituals { count: std::num::NonZeroU8 },
    HeightenedGrant,
    SignatureIfKnown,
    FreeLearning,
    Creed,
    BothFonts,
    BattleFont,
    SlotPermission,
}
/// The existing provider whose named options are reused here. These keys
/// refer to reviewed sources, never a second copy of the spell list.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Inherit {
    Order(RecordKey),
    ExceptPrior(RecordKey),
    Curriculum(RecordKey),
    SchoolList {
        source: RecordKey,
        #[serde(default)]
        include: Vec<RecordKey>,
        #[serde(default)]
        schools: Vec<RecordKey>,
    },
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum InnatePrior {
    Upgrade(RecordKey),
    Ancestry(String),
    DifferentTradition,
    DifferentFrom(RecordKey),
}
impl SourceRule {
    pub(super) fn innate_provider(&self) -> Option<&RecordKey> {
        match &self.innate {
            Some(InnatePrior::Upgrade(k) | InnatePrior::DifferentFrom(k)) => Some(k),
            _ => None,
        }
    }
}
/// Resolved from the admitted provider, ordered links and verified suppliers.
/// These facts must never be supplied by a declaration.
#[derive(Clone, Default)]
pub(in crate::progression) struct ResolvedSpells {
    lengths: Vec<usize>,
    font: Vec<(atlas_domain::DivineFont, GuardTest)>,
    pub(super) domains_by_spell: BTreeMap<RecordKey, atlas_domain::SpellDomain>,
    pub(super) written_names: BTreeMap<RecordKey, String>,
    innate_branch: Option<ActivationCondition>,
    per_hour: Option<u8>,
    pub(super) benefit_dependencies: Vec<super::SpellDependency>,
    pub(super) innate_sources: BTreeMap<RecordKey, Vec<SpellTradition>>,
    pub(super) indirect: BTreeMap<RecordKey, Vec<RecordKey>>,
    pub(super) action: Option<RecordKey>,
    members: BTreeMap<RecordKey, MemberTerms>,
    pub mentions: Vec<usize>,
    pub name: String,
    names: BTreeMap<RecordKey, String>,
    additional_branches: BTreeMap<RecordKey, Vec<String>>,
    pub curriculum: Vec<Vec<RecordKey>>,
    pub spells: Vec<RecordKey>,
    pub printed_ranks: Vec<u8>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::progression) struct SourceRule {
    #[serde(skip)]
    pub resolved: ResolvedSpells,
    pub(super) path: Option<super::paths::Path>,
    pub(super) inherit: Option<Inherit>,
    pub(super) innate: Option<InnatePrior>,
    pub(super) adapted_from: Option<RecordKey>,
    pub(super) choice_from: Option<RecordKey>,
    #[serde(default)]
    pub(super) effects: Vec<Supplement>,
    pub(super) sacrifice: Option<Sacrifice>,
    pub(super) focus_pool: Option<FocusPool>,
    #[serde(default)]
    pub alternatives: bool,
    benefit_origin: Option<SpellOrigin>,
    benefit_duration: Option<SpellDuration>,
    pub requirement: Option<String>,
    recipient: Option<SpellRecipient>,
    #[serde(default)]
    pub occurrences: Vec<atlas_domain::SpellOccurrence>,
    pub shared_terms: Option<String>,
    #[serde(default)]
    positions: Vec<usize>,
    #[serde(default)]
    unlinked: Vec<Unlinked>,
    #[serde(default)]
    overrides: Vec<MemberTerms>,
    pub(super) role: Option<Member>,
    cast_rank: Option<u8>,
    pub class_name: Option<String>,
    pub mode: Option<CastingMode>,
    pub tradition: Option<SpellTradition>,
    #[serde(default)]
    pub ranks: Vec<u8>,
    #[serde(default)]
    pub domains: Vec<String>,
    pub(super) domain_limit: Option<F>,
    #[serde(default)]
    pub(super) mystery_domains: bool,
    #[serde(default)]
    pub(super) roles: Vec<Member>,
    pub selector: Option<atlas_domain::ClassTraditionSource>,
    #[serde(default)]
    pub tradition_options: Vec<SpellTradition>,
    pub(super) journal_branch: Option<JournalBranch>,
    pub branch: Option<String>,
    #[serde(default)]
    pub branch_providers: Vec<RecordKey>,
    #[serde(default)]
    pub branches: Vec<String>,
    pub threshold: Option<u8>,
    #[serde(default = "benefit")]
    pub(super) kind: Kind,
    pub source_hash: String,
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
    pub mode: Option<CastingMode>,
    pub origin: Option<SpellOrigin>,
    pub recipient: Option<SpellRecipient>,
    pub operation: Op,
    pub text: String,
    pub level: Option<u8>,
    pub trigger: Option<Trigger>,
    pub trained: Option<String>,
    pub enhancement: Option<String>,
    pub member: Option<std::num::NonZeroUsize>,
    pub duration: Option<SpellDuration>,
}
impl Supplement {
    pub fn terms(&self, origin: SpellOrigin) -> SpellContribution {
        let trigger = match self.operation {
            Op::ReplacePrepared { .. } => Replacement::PreparedReplacement.trigger(),
            _ => self.trigger.unwrap_or(Trigger::Acquisition),
        };
        SpellContribution {
            origin: self.origin.unwrap_or(origin),
            recipient: self.recipient.unwrap_or(SpellRecipient::Caster),
            trigger,
            duration: self.duration.unwrap_or(match trigger {
                Trigger::DailyPreparations => SpellDuration::UntilPreparation,
                _ => SpellDuration::Lasting,
            }),
            operation: self.operation,
        }
    }
}
pub(super) use prepare::Evidence;
static REVIEWS: LazyLock<Result<BTreeMap<RecordKey, SourceRule>, String>> =
    LazyLock::new(prepare::reviews);
impl SourceRule {
    pub(super) fn member_tradition(&self, spell: &RecordKey) -> Option<SpellTradition> {
        self.resolved.members.get(spell)?.tradition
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
            || row.resolved.members.values().any(|m| m.tradition.is_some()))
        || row.resolved.written_names.iter().any(|(key, name)| {
            !row.resolved.spells.contains(key)
                || row.resolved.indirect.contains_key(key)
                || name.trim().is_empty()
        })
        || row.resolved.spells.len() != row.resolved.printed_ranks.len()
        || (!row.roles.is_empty() && row.roles.len() != row.resolved.spells.len())
        || !row.resolved.mentions.is_empty() && row.resolved.mentions.len() != row.positions.len()
        || row.resolved.members.iter().any(|(spell, terms)| {
            !row.resolved.spells.contains(spell)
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
        || row.kind == Kind::Benefit
            && !row.ranks.is_empty()
            && (row.ranks.len() != row.resolved.spells.len() || row.ranks.iter().any(|&n| n > 10))
        || row.branches.len() > row.resolved.spells.len()
        || row.selector.is_some() && row.tradition.is_some()
        || (row.kind == Kind::TraditionChoice) == row.tradition_options.is_empty()
        || row
            .tradition_options
            .iter()
            .enumerate()
            .any(|(i, t)| row.tradition_options[..i].contains(t))
        || (row.kind == Kind::Mystery
            && (row.resolved.spells.len() != 7 || row.ranks.len() != 4 || row.domains.len() != 4))
        || (row.kind == Kind::Apparition
            && (row.resolved.spells.len() != 11 || row.ranks != [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]))
        || row.resolved.printed_ranks.iter().any(|r| *r > 10)
        || row
            .path
            .as_ref()
            .and_then(|p| p.initial_ability.as_ref())
            .is_some_and(|p| prep.source(p).is_none_or(|s| s.kind != Kind::Evidence))
        || row
            .parent
            .as_ref()
            .is_some_and(|p| prep.source(p).is_none())
        || (!row.resolved.curriculum.is_empty() && row.resolved.curriculum.len() != 10)
    {
        return Err(format!("Invalid spell declaration on {key}"));
    }
    if row.source_hash != hash {
        return Err(format!(
            "Spell source changed for {} ({key})",
            row.resolved.name
        ));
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
                    let Op::PrimaryApparitions {
                        amount: Amount::Within { count },
                        ..
                    } = effect.operation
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
#[cfg(test)]
pub(super) fn choose(count: u8) -> Amount {
    Amount::Choose {
        minimum: count,
        maximum: count,
        distinct: true,
    }
}
pub(super) fn contribution(origin: SpellOrigin, operation: Op) -> SpellContribution {
    SpellContribution {
        origin,
        operation,
        trigger: Trigger::Acquisition,
        recipient: SpellRecipient::Caster,
        duration: SpellDuration::Lasting,
    }
}
pub(super) fn focus_role(op: Op) -> Option<F> {
    match op {
        Op::GainFocusRole { role }
        | Op::ChooseFocus { role, .. }
        | Op::AllowFocus { role }
        | Op::ElementalFocus { role, .. } => Some(role),
        _ => None,
    }
}
fn required_feat(role: F) -> Option<&'static str> {
    Some(match role {
        F::AdvancedBloodline => "advanced-bloodline",
        F::GreaterBloodline => "greater-bloodline",
        F::AdvancedRevelation => "advanced-revelation",
        F::GreaterRevelation => "greater-revelation",
        F::AdvancedSchool => "advanced-school-spell",
        _ => return None,
    })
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
        terms: SpellContribution,
    ) -> Option<ActivationCondition> {
        use ActivationCondition as When;
        let mut tests = self
            .condition(focus_role(terms.operation))
            .into_iter()
            .collect::<Vec<_>>();
        tests.extend(self.resolved.innate_branch.clone());
        if let Some(flag) = &event.enhancement {
            tests.push(When::Test(GuardTest::Option {
                family: GrantOption::Enhancement,
                value: crate::source_record::foundry_slug(&self.resolved.name),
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
            if terms.operation.change() == Change::LearnPermission {
                tests.push(guard(
                    GrantOption::Feat,
                    &crate::source_record::foundry_slug(&self.resolved.names[source]),
                ));
            } else {
                tests.push(When::Test(GuardTest::PriorSelection {
                    providers: vec![source.to_string()],
                    flag: "spell-choice".into(),
                    value: if matches!(
                        terms.operation,
                        Op::Swap {
                            learned_rank: Rank::Cantrip,
                            ..
                        }
                    ) {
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

    pub(super) fn condition(&self, focus: Option<F>) -> Option<ActivationCondition> {
        let mut tests = vec![];
        if let Some(provider) = self.innate_provider()
            && !self.alternatives
        {
            tests.push(guard(
                GrantOption::Feat,
                &crate::source_record::foundry_slug(&self.resolved.names[provider]),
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
            && let Some(name) = self.resolved.names.get(parent)
        {
            tests.push(guard(
                GrantOption::Feature,
                &crate::source_record::foundry_slug(name),
            ))
        }
        if let Some(feat) = focus.and_then(required_feat)
            && !(self.kind == Kind::Advanced && focus == Some(F::AdvancedSchool))
        {
            tests.push(guard(GrantOption::Feat, feat));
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
        focus: Option<F>,
    ) -> Option<ActivationCondition> {
        use atlas_domain::CapabilityGuard::Restriction;
        let mut conditions = Vec::new();
        conditions.extend(self.condition(focus));
        if self.path.is_some()
            && self
                .resolved
                .spells
                .iter()
                .position(|k| k == target)
                .and_then(|i| self.roles.get(i))
                .is_some_and(|r| {
                    matches!(
                        r,
                        Member::Repertoire(Entry::CantripChoice | Entry::FixedCantrip)
                    )
                })
            && let Some(test) = self.path.as_ref().and_then(super::paths::Path::entry_guard)
        {
            conditions.push(ActivationCondition::Test(GuardTest::Capability { test }));
        }
        conditions.extend(self.inherited_condition(provider, target));
        conditions.extend(self.branch_condition(provider, target));
        let domain = self.resolved.domains_by_spell.get(target).map(|domain| {
            let slug = &domain.slug;
            if let Some(prior) = &self.requirement {
                format!("{slug} · {prior}")
            } else if focus == Some(F::AdvancedDomain) {
                format!("Requires the initial spell of the {slug} domain.")
            } else if focus == Some(F::AlternateDomain) {
                format!("Your deity must offer {slug} as an alternate domain.")
            } else {
                format!("Your deity must grant the {slug} domain.")
            }
        });
        for text in [
            domain.as_ref().or(self.requirement.as_ref()),
            self.resolved
                .members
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
        let index = self.resolved.spells.iter().position(|k| k == target)?;
        let at = index.checked_sub(
            self.resolved
                .spells
                .len()
                .checked_sub(self.branches.len())?,
        )?;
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
        let guard = if let Some(others) = self.resolved.additional_branches.get(target) {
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
        let position = self
            .resolved
            .curriculum
            .iter()
            .position(|r| r.contains(key))?;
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

    fn focus(&self, key: &RecordKey) -> Option<(SpellBenefit, u8, F)> {
        let index = self.resolved.spells.iter().position(|s| s == key)?;
        let role = match self.kind {
            Kind::Domain => self.domain_limit?,
            Kind::Composition if index == 0 => F::Composition,
            Kind::Composition => F::ProtectedCantrip,
            Kind::Runelord => F::AdvancedSchool,
            _ if self.school() || self.kind == Kind::Unified => {
                if index == 0 {
                    F::InitialSchool
                } else {
                    F::AdvancedSchool
                }
            }
            _ => match self.roles.get(index)? {
                Member::Focus(F::Order) if matches!(self.inherit, Some(Inherit::Order(_))) => {
                    F::OrderChoice
                }
                Member::Focus(role) => *role,
                Member::FocusGrant => F::Grant {
                    recipient: self.recipient.unwrap_or(SpellRecipient::Caster),
                    duration: self.benefit_duration.unwrap_or(SpellDuration::Lasting),
                },
                _ => return None,
            },
        };
        let level = match role {
            F::AdvancedSchool => 8,
            F::AdvancedBloodline | F::AdvancedRevelation => 6,
            F::GreaterRevelation => 12,
            F::GreaterBloodline => 10,
            F::PrimaryApparition
            | F::InitialRevelation
            | F::Bloodline
            | F::InitialSchool
            | F::Composition => 1,
            F::Grant {
                duration: SpellDuration::Item { .. },
                ..
            } => 1,
            _ => self
                .resolved
                .members
                .get(key)
                .and_then(|m| m.level)
                .or(self.threshold)
                .unwrap_or(1),
        };
        let rank = match self.resolved.printed_ranks[index] {
            0 => Rank::Cantrip,
            rank => Rank::Exact { rank },
        };
        Some((
            SpellBenefit::Focus {
                origin: self.benefit_origin.unwrap_or_else(|| self.origin()),
                rank,
                role,
            },
            level,
            role,
        ))
    }

    pub(super) fn member(&self, key: &RecordKey) -> Option<(SpellBenefit, u8)> {
        use Member as L;
        use SpellBenefit as B;
        let index = self.resolved.spells.iter().position(|s| s == key)?;
        let printed = *self.resolved.printed_ranks.get(index)?;
        let rank = |n| {
            if n == 0 {
                Rank::Cantrip
            } else {
                Rank::Exact { rank: n }
            }
        };
        let listed_rank = rank(printed);
        let origin = self.benefit_origin.unwrap_or_else(|| self.origin());
        let member = self.resolved.members.get(key);
        let limit = if self.kind == Kind::Muse {
            L::Repertoire(Entry::Muse)
        } else {
            *self.roles.get(index)?
        };
        let acquisition = Trigger::Acquisition;
        let first = if self
            .benefit_duration
            .is_some_and(SpellDuration::requires_item)
        {
            1
        } else if matches!(self.kind, Kind::Benefit | Kind::Fey | Kind::Path) {
            self.threshold?
        } else {
            self.threshold.unwrap_or(1)
        };
        let mut level = member.and_then(|m| m.level).unwrap_or(first);
        let trigger = if level > first {
            Trigger::Level
        } else {
            acquisition
        };

        let cast_rank = || {
            member.and_then(|m| m.cast_rank).unwrap_or_else(|| {
                match self.ranks.get(index).copied().unwrap_or(printed) {
                    0 => Rank::HalfLevelUp,
                    n => rank(n),
                }
            })
        };
        let duration = |base| self.benefit_duration.unwrap_or(base);
        let recipient = self.recipient.unwrap_or(SpellRecipient::Caster);
        let benefit = match limit {
            L::Focus(_) | L::FocusGrant => return None,
            L::Repertoire(grant) => {
                let (learned_rank, trigger) = match grant {
                    Entry::Gift | Entry::AttunedSignature | Entry::MysteryGift => {
                        let learned = *self.ranks.get(index)?;
                        level = (learned * 2).saturating_sub(1).max(1);
                        (
                            rank(learned),
                            if grant == Entry::AttunedSignature {
                                Trigger::Attunement
                            } else if level > 1 {
                                Trigger::NewRank
                            } else {
                                acquisition
                            },
                        )
                    }
                    Entry::CantripChoice | Entry::FixedCantrip => (
                        Rank::Cantrip,
                        self.path
                            .as_ref()
                            .map_or(acquisition, super::paths::Path::entry_trigger),
                    ),
                    Entry::Muse => {
                        level = 1;
                        (rank(1), acquisition)
                    }
                    Entry::TemporaryRepertoire => (
                        Rank::BloodMagic {
                            base: 3,
                            surging: 4,
                            exultant: 7,
                        },
                        Trigger::AfterHarvestBlood {
                            per_hour: self.resolved.per_hour?,
                        },
                    ),
                    Entry::RepertoireChoice { .. }
                    | Entry::RepertoireAddition
                    | Entry::ApparitionAddition => (listed_rank, trigger),
                };
                B::RepertoireEntry {
                    grant,
                    origin,
                    listed_rank,
                    learned_rank,
                    trigger,
                }
            }
            L::Study(grant) => {
                let trigger = if grant == StudyGrant::StudiousSpell {
                    level = *[7, 11, 13]
                        .get(index.checked_sub(self.resolved.spells.len().checked_sub(3)?)?)?;
                    Trigger::Level
                } else {
                    trigger
                };
                B::Study {
                    grant,
                    origin,
                    learned_rank: listed_rank,
                    trigger,
                }
            }
            L::Access(access) => B::SpellList {
                access,
                origin,
                listed_rank,
                trigger,
            },
            L::NewRituals { count } => B::RitualChoice {
                rank: printed,
                count: count.get(),
            },
            L::HeightenedGrant => B::HeightenGrant {
                origin,
                listed_rank,
                cast_rank: cast_rank(),
            },
            L::SignatureIfKnown => B::SignatureIfKnown {
                origin,
                listed_rank,
            },
            L::FreeLearning => {
                let SpellDuration::Item { condition } = self.benefit_duration? else {
                    return None;
                };
                B::FreeLearning {
                    origin,
                    listed_rank,
                    condition,
                }
            }
            L::Creed | L::BothFonts | L::BattleFont | L::SlotPermission => {
                let permission = match limit {
                    L::Creed => PreparationGrant::Creed {
                        slot: match index {
                            0..=3 => 2,
                            4..=5 => {
                                level = 10;
                                3
                            }
                            _ => {
                                level = 14;
                                4
                            }
                        },
                    },
                    L::BothFonts => PreparationGrant::BothFonts,
                    L::BattleFont => PreparationGrant::BattleFont,
                    _ => {
                        let cast_rank = member
                            .and_then(|m| m.cast_rank)
                            .unwrap_or(Rank::SameAsReplaced);
                        if let Some(SpellDuration::Item { condition }) = self.benefit_duration {
                            PreparationGrant::Item {
                                condition,
                                cast_rank,
                            }
                        } else {
                            PreparationGrant::Restricted { cast_rank }
                        }
                    }
                };
                B::Prepare {
                    origin: if limit == L::SlotPermission {
                        origin
                    } else {
                        SpellOrigin::Class {
                            tradition: SpellTradition::Divine,
                        }
                    },
                    listed_rank,
                    permission,
                }
            }
            L::Substitute(replacement) => B::Substitute {
                origin: if replacement == Replacement::Channel {
                    SpellOrigin::Class {
                        tradition: SpellTradition::Divine,
                    }
                } else {
                    origin
                },
                listed_rank,
                replacement,
            },
            L::Cast(uses) => {
                let (trigger, base) = match uses {
                    Cast::RestrictedCast if self.kind == Kind::Fey => {
                        (Trigger::DailyPreparations, SpellDuration::OneCast)
                    }
                    Cast::Fervor | Cast::OnDeath | Cast::RepertoireRequired => {
                        (Trigger::Cast, SpellDuration::OneCast)
                    }
                    _ => (trigger, SpellDuration::Lasting),
                };
                let cast_rank = member
                    .and_then(|m| m.cast_rank)
                    .unwrap_or_else(|| match uses {
                        Cast::RestrictedCast => Rank::Highest { offset: 0 },
                        Cast::Fervor => Rank::SameAsReplaced,
                        Cast::RepertoireRequired => Rank::Unspecified,
                        _ => cast_rank(),
                    });
                B::Cast {
                    origin,
                    listed_rank,
                    cast_rank,
                    uses,
                    recipient,
                    duration: duration(base),
                    trigger,
                }
            }
            L::Innate(uses) => {
                use InnateUses as I;
                if let I::DailyRoll { rolls, sides, face } = uses
                    && (rolls == 0
                        || usize::from(sides) != self.resolved.spells.len()
                        || usize::from(face) != index + 1)
                {
                    return None;
                }
                let origin = self.benefit_origin.unwrap_or_else(|| {
                    self.member_tradition(key)
                        .or(self.tradition)
                        .map_or(origin, |tradition| SpellOrigin::Innate { tradition })
                });
                let cast_rank = match uses {
                    I::MythicInnateChoice { .. } => Rank::HalfLevelUp,
                    I::PermanentSelfChoice { .. } => Rank::Unspecified,
                    _ => cast_rank(),
                };
                let (trigger, base) = match uses {
                    I::SharedDaily => (Trigger::Cast, SpellDuration::OneCast),
                    I::PreparedCantripChoice | I::PreparedDailyChoice | I::DailyRoll { .. } => {
                        (Trigger::DailyPreparations, SpellDuration::UntilPreparation)
                    }
                    _ => (trigger, SpellDuration::Lasting),
                };
                B::Innate {
                    origin,
                    listed_rank,
                    cast_rank,
                    uses,
                    recipient,
                    trigger,
                    duration: duration(base),
                }
            }
        };
        Some((benefit, level))
    }
    fn indirect_member(&self, target: &RecordKey) -> bool {
        self.kind == Kind::Domain
            || self.resolved.indirect.contains_key(target)
            || self.resolved.written_names.contains_key(target)
            || self.member(target).is_some_and(|(r, _)| {
                matches!(
                    r,
                    SpellBenefit::Innate {
                        uses: InnateUses::PetSpell { .. },
                        ..
                    }
                )
            })
    }
    pub(super) fn awards(
        &self,
        key: &RecordKey,
        links: &[ProficiencyLink],
        permits: impl Fn(&RecordKey, SpellBenefit) -> bool,
    ) -> Result<Vec<Award>, String> {
        let mut result = vec![];
        for target in self
            .resolved
            .curriculum
            .iter()
            .flatten()
            .chain(&self.resolved.spells)
        {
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
                    .resolved
                    .spells
                    .iter()
                    .position(|k| k == target)
                    .and_then(|i| self.resolved.mentions.get(i))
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
                award.condition = self.award_condition(key, target, None);
                award
            } else if let Some((benefit, level, limit)) = self.focus(target) {
                let mut award = spell_award(key, target, benefit.clone(), level);
                award.condition = self.award_condition(key, target, Some(limit));
                award.timing = named_timing(&benefit, level);
                award.receipt.role = focus_receipt_role(&benefit);
                award
            } else if self.kind == Kind::Font {
                let position = self
                    .resolved
                    .spells
                    .iter()
                    .position(|k| k == target)
                    .ok_or("Missing font spell")?;
                let (font, choice) = self
                    .resolved
                    .font
                    .get(position)
                    .ok_or("Missing font choice")?;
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
                    self.condition(None).ok_or("Missing cleric condition")?,
                    ActivationCondition::Test(choice.clone()),
                ]));
                award
            } else if let Some(s) = &self.sacrifice {
                let level = self.threshold.ok_or("Missing substitution level")?;
                let benefit = SpellBenefit::SacrificePreparation {
                    action: self
                        .resolved
                        .action
                        .clone()
                        .ok_or("Missing action for preparation substitution")?,
                    minimum_remaining_slot: s.minimum_remaining_slot,
                    minimum_prepared_rank: s.minimum_prepared_rank,
                };
                let mut award = spell_award(key, target, benefit, level);
                award.timing = crate::progression::timing::spell(Trigger::Cast, Some(level), None);
                award.condition = self.award_condition(key, target, None);
                award
            } else {
                let (rule, level) = self
                    .member(target)
                    .ok_or_else(|| format!("Invalid spell member on {key}"))?;
                let mut award = spell_award(key, target, rule.clone(), level);
                award.timing = named_timing(&rule, level);
                award.condition = self.award_condition(key, target, None);
                if rule.choice_terms().is_some() {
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
fn focus_receipt_role(benefit: &SpellBenefit) -> ReceiptRole {
    match benefit {
        SpellBenefit::Focus { role, .. } if required_feat(*role).is_some() => {
            ReceiptRole::Conditional
        }
        _ if benefit.choice_terms().is_some() => ReceiptRole::Offer,
        _ => ReceiptRole::Automatic,
    }
}
fn curriculum_timing(level: u8) -> atlas_domain::OutcomeTiming {
    crate::progression::timing::spell(Trigger::NewRank, Some(1), Some(level))
}
fn named_timing(benefit: &SpellBenefit, level: u8) -> atlas_domain::OutcomeTiming {
    use SpellBenefit as B;
    let earliest = (!benefit.duration().requires_item()).then_some(level);
    let trigger = match benefit {
        B::Innate { trigger, .. }
        | B::Cast { trigger, .. }
        | B::Study { trigger, .. }
        | B::RepertoireEntry { trigger, .. }
        | B::SpellList { trigger, .. } => *trigger,
        B::Focus { .. } if benefit.duration() == SpellDuration::WhileAttuned => Trigger::Attunement,
        B::Prepare { .. } => Trigger::DailyPreparations,
        B::Substitute { replacement, .. } => replacement.trigger(),
        _ => Trigger::Acquisition,
    };
    let provider = earliest.filter(|_| !matches!(trigger, Trigger::NewRank | Trigger::Level));
    crate::progression::timing::spell(trigger, provider, earliest)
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
        SpellBenefit::Focus { .. } => named_timing(benefit, level),
        SpellBenefit::PsiCantrip { .. }
        | SpellBenefit::Ritual
        | SpellBenefit::Repertoire { .. }
        | SpellBenefit::Devotion { .. }
        | SpellBenefit::ClericList { .. }
        | SpellBenefit::SacrificePreparation { .. } => return false,
        _ => named_timing(benefit, level),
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
                == match benefit {
                    SpellBenefit::FontPreparation { .. } => ReceiptRole::Conditional,
                    SpellBenefit::Focus { .. } => focus_receipt_role(benefit),
                    _ => ReceiptRole::Automatic,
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
    fn a_school_list_cannot_include_itself_or_a_later_list() {
        let root = key("feats-srd:Af7vcTToxetHThj4");
        let later = key("feats-srd:UTgVD8LwSjFVMlqc");
        for invalid in [&root, &later] {
            let mut base = review(&root).unwrap().clone();
            base.roles.push(base.role.unwrap());
            let Some(Inherit::SchoolList { include, .. }) = &mut base.inherit else {
                panic!()
            };
            include.push(invalid.clone());
            let mut rows = BTreeMap::from([
                (root.clone(), base),
                (later.clone(), review(&later).unwrap().clone()),
            ]);
            assert_eq!(
                rosters::expand(&mut rows).unwrap_err(),
                format!("Invalid source {invalid} on {root}")
            );
        }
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
                .resolved
                .curriculum
                .iter()
                .flatten()
                .chain(&row.resolved.spells)
                .enumerate()
            {
                let occurrences = row.resolved.mentions.get(i).copied().unwrap_or(1);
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
            for target in &row.resolved.spells {
                let read = |k: &RecordKey| {
                    row.member(k)
                        .or_else(|| row.focus(k).map(|(b, l, _)| (b, l)))
                };
                let (terms, level) = read(target).unwrap();
                assert!((1..=20).contains(&level), "{owner}");
                if let Some((
                    _,
                    _,
                    Amount::Choose {
                        maximum: picks,
                        distinct,
                        ..
                    },
                )) = terms.choice_terms()
                {
                    let peers = row
                        .resolved
                        .spells
                        .iter()
                        .filter_map(read)
                        .filter(|(b, _)| {
                            b.change() == terms.change() && b.choice_terms() == terms.choice_terms()
                        })
                        .collect::<Vec<_>>();
                    assert!(
                        picks > 0 && (!distinct || peers.len() >= usize::from(picks)),
                        "{owner}"
                    );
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
        assert_eq!(row.resolved.spells.len(), 4);
        for (i, rank) in [2, 3, 5, 6].into_iter().enumerate() {
            let (benefit, level) = row.member(&row.resolved.spells[i]).unwrap();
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
                        InnateUses::AtWill
                    } else {
                        InnateUses::SharedDaily
                    },
                    trigger: if i == 0 {
                        Trigger::Acquisition
                    } else {
                        Trigger::Cast
                    },
                    duration: if i == 0 {
                        SpellDuration::Lasting
                    } else {
                        SpellDuration::OneCast
                    },
                    recipient: SpellRecipient::Caster,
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
        assert_eq!(row.resolved.spells.len(), 6);
        for (i, target) in row.resolved.spells.iter().enumerate() {
            let (rule, level) = row.member(target).unwrap();
            let rank = 1 + (i / 2) as u8;
            assert_eq!(level, 2 + 2 * rank);
            assert_eq!(
                rule.choice_terms(),
                Some((Pool::Named, Rank::Exact { rank }, choose(1)))
            );
            let SpellBenefit::RepertoireEntry {
                learned_rank,
                trigger,
                ..
            } = rule
            else {
                panic!()
            };
            assert_eq!(learned_rank, Rank::Exact { rank });
            assert_eq!(
                trigger,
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
        let condition = |i| row.award_condition(&owner, &row.resolved.spells[i], None);
        assert!(condition(0).is_some());
        assert_eq!(condition(0), condition(1));
        assert_ne!(condition(0), condition(2));
        let curse = pinned().source(&key("feats-srd:fhwO3N3VoZ0ZpfjU")).unwrap();
        let milestones = curse
            .resolved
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
                .find(|s| s.resolved.name == name)
                .unwrap()
        };
        let life = lookup("Life");
        let levels = life
            .resolved
            .spells
            .iter()
            .map(|k| {
                life.member(k)
                    .map(|x| x.1)
                    .or_else(|| life.focus(k).map(|x| x.1))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(levels, [1, 1, 3, 9, 1, 6, 12]);
        let (_, _, revelation) = life.focus(&life.resolved.spells[5]).unwrap();
        assert_eq!(revelation, F::AdvancedRevelation);
        assert_ne!(
            life.condition(Some(revelation)),
            life.condition(Some(F::InitialRevelation))
        );
        let spirit = lookup("Steward of Stone and Fire");
        let (gift, level) = spirit.member(&spirit.resolved.spells[3]).unwrap();
        assert_eq!((level, gift.duration()), (5, SpellDuration::WhileAttuned));
        assert!(matches!(
            gift,
            SpellBenefit::RepertoireEntry {
                grant: Entry::AttunedSignature,
                ..
            }
        ));
        let (vessel, _, role) = spirit.focus(&spirit.resolved.spells[10]).unwrap();
        assert_eq!(
            (vessel.change(), role),
            (Change::Focus, F::PrimaryApparition)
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
            row.resolved
                .spells
                .iter()
                .map(|target| {
                    let (rule, level) = row.member(target).unwrap();
                    let receipt = spell_award(&owner, target, rule, level).receipt;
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
        for spell in &gem.resolved.spells {
            let (rule, _) = gem.member(spell).unwrap();
            assert_eq!(rule.change(), Change::Casting);
            assert_eq!(
                rule.choice_terms().is_some(),
                matches!(
                    rule,
                    SpellBenefit::Cast {
                        uses: Cast::SlotFreeChoice,
                        ..
                    }
                )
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
            assert_eq!(row.resolved.spells.len(), row.resolved.printed_ranks.len());
            let parent = row.parent.as_ref().map(|k| pinned().source(k).unwrap());
            extensions += usize::from(parent.is_some());
            let mut unique = std::collections::BTreeSet::new();
            for (rank, roster) in row.resolved.curriculum.iter().enumerate() {
                for target in roster {
                    assert!(unique.insert(target), "{owner} repeats an option");
                    let (terms, level) = row.curriculum_option(target).unwrap();
                    assert_eq!(level, ((rank * 2).saturating_sub(1)).max(1) as u8);
                    let receipt = spell_award(owner, target, terms, level).receipt;
                    let pick = pinned().selection(owner, &receipt).unwrap();
                    if let Some(parent) = parent {
                        let combined = parent.resolved.curriculum[rank]
                            .iter()
                            .chain(roster)
                            .collect::<std::collections::BTreeSet<_>>();
                        assert!(combined.len() >= if rank == 1 { 2 } else { 1 });
                        if let Some(first) = parent.resolved.curriculum[rank].first() {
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
        let (advanced, level, role) = shadow.focus(&key("spells-srd:alzFVef99eoNmDVP")).unwrap();
        assert_eq!(
            (
                role,
                match advanced {
                    SpellBenefit::Focus { rank, .. } => rank,
                    _ => panic!(),
                },
                level
            ),
            (F::AdvancedSchool, Rank::Exact { rank: 1 }, 8)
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
        for spell in &source.resolved.spells[..10] {
            let (received, _) = source.member(spell).unwrap();
            assert_eq!(received.duration(), SpellDuration::WhileAttuned);
            assert_eq!(
                serde_json::from_value::<SpellBenefit>(json!(received)).unwrap(),
                received
            );
        }
    }
}
