//! The reverse capability index describes each checked occurrence. A browser
//! may combine complete sequences without deriving rules from display text.
use crate::{AppServiceResult, progression::steps};
use atlas_app_model::{
    ProgressionGraphPageView, ProgressionOutcomeView, ProgressionPathAccessKind,
    ProgressionPathAccessView, SpellIndexSeries, SpellIndexView,
};
use atlas_domain::{
    Advancement, Effect, OutcomeTrigger, SpellAdvancement, SpellAdvancementEffect as Benefit,
    SpellChange as Change, SpellLimit, SpellPool, SpellRank, SpellRule, SpellTrigger,
};

pub(in crate::progression) fn index_spells(
    page: &mut ProgressionGraphPageView,
) -> AppServiceResult<()> {
    for link in &mut page.links {
        let ProgressionPathAccessView::Relation(route) = &mut link.route else {
            continue;
        };
        let ProgressionPathAccessKind::Effect { outcome } = &mut route.kind else {
            continue;
        };
        let Effect::Advancement(advancement) = &outcome.effect else {
            continue;
        };
        let Advancement::Spell(spell) = advancement.as_ref() else {
            continue;
        };
        let (section, title) = category(&spell.effect);
        let series = if route.notes.as_slice() == [spell.written.as_str()] {
            series(outcome, spell, &link.neighbor.subject)?
        } else {
            None
        };
        let summary = if route.notes.is_empty() {
            spell.written.clone()
        } else {
            route.notes.join(" ")
        };
        outcome.presentation.spell_index = Some(Box::new(SpellIndexView {
            section: section.into(),
            title: title.into(),
            summary,
            series,
        }));
    }
    Ok(())
}

fn category(effect: &Benefit) -> (&'static str, &'static str) {
    let learning = ("learning", "Learning and storing spells");
    let preparation = ("preparation", "Preparation and spell slots");
    let advancement = ("advancement", "Spell progression");
    let dependent = ("sources", "Schools and other choices");
    let innate = ("innate", "Innate spells");
    let focus = ("focus", "Focus spells and points");
    let other = ("other", "Other spellcasting rules");
    match effect {
        Benefit::Rule { rule } => match rule.change {
            Change::Unknown => other,
            _ if matches!(
                rule.limit,
                SpellLimit::FocusCost { .. } | SpellLimit::Refocus | SpellLimit::FocusCap { .. }
            ) =>
            {
                focus
            }
            Change::Restriction | Change::Casting
                if matches!(
                    rule.limit,
                    SpellLimit::RankTen | SpellLimit::TwoRanksBelow | SpellLimit::OneSlotOnly
                ) =>
            {
                preparation
            }
            Change::Focus | Change::FocusPool => focus,
            Change::Innate => innate,
            _ if matches!(
                rule.pool,
                SpellPool::Curriculum
                    | SpellPool::CurriculumAndBranch
                    | SpellPool::CurriculumAndSin
                    | SpellPool::ElementTrait
            ) || matches!(
                rule.limit,
                SpellLimit::CurriculumSlot
                    | SpellLimit::NewCurriculumRank
                    | SpellLimit::Muse
                    | SpellLimit::QualificationOnly
            ) =>
            {
                dependent
            }
            Change::Book | Change::Repertoire
                if rule.is_list_pick()
                    && matches!(
                        rule.trigger,
                        SpellTrigger::Level
                            | SpellTrigger::Acquisition
                            | SpellTrigger::OrdinarySlot
                    ) =>
            {
                advancement
            }
            Change::LearnPermission
            | Change::Learned
            | Change::Book
            | Change::Repertoire
            | Change::Familiar
            | Change::Dirge
            | Change::List
            | Change::Swap => learning,
            Change::Preparation
            | Change::Substitution
            | Change::Capacity
            | Change::Exchange
            | Change::Recall => preparation,
            Change::Signature | Change::Heighten => advancement,
            Change::Casting | Change::Restriction | Change::Withdrawal => other,
        },
        Benefit::SpellbookCantrips { .. }
        | Benefit::RepertoireCantrips { .. }
        | Benefit::SpellbookAdditions { .. }
        | Benefit::RepertoireAdditions { .. }
        | Benefit::SignatureSpell { .. } => advancement,
        Benefit::SpellSlot { .. }
        | Benefit::SlotCapacity { .. }
        | Benefit::PrepareCantrips { .. } => preparation,
        Benefit::InnateCantrip { .. } => innate,
        Benefit::UnresolvedSchedule => other,
    }
}

fn series(
    outcome: &ProgressionOutcomeView,
    spell: &SpellAdvancement,
    provider: &atlas_app_model::ProgressionSubject,
) -> AppServiceResult<Option<SpellIndexSeries>> {
    let (
        Some(level),
        Benefit::Rule {
            rule:
                SpellRule {
                    change: Change::Book,
                    trigger: SpellTrigger::Level,
                    learned_rank: SpellRank::Through { maximum },
                    limit: SpellLimit::None,
                    pool: SpellPool::CommonOrAccess,
                    recipient: atlas_domain::SpellRecipient::Caster,
                    duration: atlas_domain::SpellDuration::Lasting,
                    origin: atlas_domain::SpellOrigin::Class { .. },
                    amount:
                        atlas_domain::SpellAmount::Choose {
                            minimum,
                            maximum: count,
                            distinct: true,
                        },
                    ..
                },
        },
    ) = (spell.level, &spell.effect)
    else {
        return Ok(None);
    };
    if minimum != count
        || outcome.timing.trigger != OutcomeTrigger::Level
        || outcome.timing.earliest_level != Some(level)
        || spell.archetype.is_some()
    {
        return Ok(None);
    }
    let mut template = spell.clone();
    template.level = None;
    template.written.clear();
    if let Benefit::Rule { rule } = &mut template.effect {
        rule.learned_rank = SpellRank::Unspecified;
    }
    Ok(Some(SpellIndexSeries {
        key: steps::key((
            provider,
            template,
            &outcome.condition,
            outcome.selection,
            outcome.timing.trigger,
        ))?,
        level,
        maximum: *maximum,
        cadence: steps::book_cadence(*count),
    }))
}
