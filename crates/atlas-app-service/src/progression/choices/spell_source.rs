//! A scoped list borrows the named offers. Their original source, receipt
//! and listed rank survive. Timing and the allowance belong to the visit.
use super::*;
use atlas_domain::{
    Advancement, Effect, SpellAdvancementEffect, SpellBenefit, SpellChange, SpellLimit,
    SpellSelection,
};
use atlas_record::progression::class_sources::ClassCastingEvidence;

pub(super) fn annotate(
    reader: &ChoiceProjection<'_>,
    binding: &RecordBinding,
    page: &mut ProgressionGraphPageView,
) -> AppServiceResult<()> {
    let provider = &binding.route.provider;
    let prior = binding.scope.prior.as_ref().ok_or_else(invalid)?;
    page.links.retain(|link| matches!(&link.route, ProgressionPathAccessView::Access(r)
        if matches!(r.award.as_ref().and_then(|a| a.receipt.spell),Some(SpellBenefit::ClericList { .. }))));
    if page.links.is_empty() {
        return Ok(());
    }
    let paths = reader.read_outcome_paths(Some(provider), None, 0, LIST_PAGE_SIZE)?;
    let mut rules = paths.entries.iter().filter_map(|path| {
        let Effect::Advancement(effect) = &path.outcome else {
            return None;
        };
        let Advancement::Spell(stage) = effect.as_ref() else {
            return None;
        };
        let SpellAdvancementEffect::Rule { rule } = stage.effect else {
            return None;
        };
        (rule.limit == SpellLimit::DivineAccess && rule.change == SpellChange::List).then_some(
            SpellSelection {
                suppliers: Vec::new(),
                occurrences: Vec::new(),
                admission: None,
                domain: None,
                owner: provider.clone(),
                extension: None,
                field: stage.field.clone(),
                amount: rule.amount,
                pool: rule.pool,
                rank: rule.listed_rank,
            },
        )
    });
    let Some(selection) = rules.next() else {
        return Err(invalid());
    };
    if rules.next().is_some() || paths.has_more {
        return Err(invalid());
    }
    let budget = crate::progression::steps::key((&selection, &binding.scope))?;
    let earlier = reader
        .checked_progression_grants(prior, atlas_search::SourceRelationshipDirection::Outgoing)?;
    let Some(class) = reader
        .catalog
        .spells
        .get(provider)
        .and_then(|s| s.class.clone())
    else {
        return Err(invalid());
    };
    let schedule = reader.class_schedule(&class)?;
    let first_level = |rank: u8| -> Option<u8> {
        let schedule = schedule.as_ref()?;
        let ClassCastingEvidence::Table(table) = &schedule.casting else {
            return None;
        };
        let entry = schedule
            .features
            .value
            .as_ref()?
            .iter()
            .find(|row| row.target.as_ref() == Some(provider))?
            .level
            .value
            .as_ref()?
            .as_u64()?;
        let column = usize::from(rank.checked_sub(1)?);
        table
            .levels
            .iter()
            .find(|row| {
                u64::from(row.level) >= entry && row.slots.get(column).is_some_and(|n| n.count > 0)
            })
            .map(|row| row.level)
    };
    for link in &mut page.links {
        let ProgressionPathAccessView::Access(route) = &mut link.route else {
            continue;
        };
        let Some(award) = route.award.as_mut() else {
            continue;
        };
        let Some(SpellBenefit::ClericList { rank }) = award.receipt.spell else {
            continue;
        };
        use atlas_domain::SpellAdmission;
        award.spell_budget = Some(budget.clone());
        let duplicate = earlier.iter().any(|p| {
            let receipt = &p.award.receipt;
            receipt.target == award.receipt.target
                && matches!(receipt.spell, Some(SpellBenefit::Rule { rule })
                    if rule.limit == SpellLimit::MysteryGift && rule.change == SpellChange::Repertoire)
        });
        let admission = if duplicate {
            route
                .notes
                .push("Already granted by your mystery. No additional pick.".into());
            SpellAdmission::AlreadyGranted {
                provider: prior.clone(),
            }
        } else if let Some(base) = link.neighbor.identity.as_ref().and_then(|i| i.spell_rank)
            && base == rank
            && let Some(level) = first_level(rank)
        {
            route.notes.push(format!(
                "If selected, normally enters your repertoire at level {level}."
            ));
            SpellAdmission::Repertoire {
                class: class.clone(),
                level,
            }
        } else {
            SpellAdmission::Unresolved
        };
        award.spell_selection = Some(SpellSelection {
            admission: Some(admission),
            ..selection.clone()
        });
    }
    page.links
        .sort_by_key(|l| l.neighbor.identity.as_ref().and_then(|i| i.spell_rank));
    Ok(())
}
