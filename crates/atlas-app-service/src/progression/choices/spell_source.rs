//! Project the checked deity choice. The ordinary deity route remains unchanged.
use super::*;
use atlas_domain::{Advancement, Effect, SpellAdmission, SpellAdvancementEffect, SpellBenefit};
use atlas_search::SourceRelationshipDirection::Outgoing;

pub(in crate::progression) struct Offers {
    selections: BTreeMap<String, atlas_domain::SpellSelection>,
    amount: atlas_domain::SpellAmount,
    budget: String,
}

pub(in crate::progression) fn resolve(
    reader: &AtlasRetrievalService,
    catalog: &BuildCatalog,
    binding: &RecordBinding,
    page: &page::Selection,
) -> AppServiceResult<Offers> {
    let provider = &binding.route.provider;
    let prior = binding.scope.prior.as_ref().ok_or_else(invalid)?;
    let selector = catalog.spells.get(provider).ok_or_else(invalid)?;
    let path = reader.spell_list_choice(provider)?;
    let Effect::Advancement(effect) = path.outcome else {
        return Err(invalid());
    };
    let Advancement::Spell(stage) = *effect else {
        return Err(invalid());
    };
    let SpellAdvancementEffect::Contribution { rule } = stage.effect else {
        return Err(invalid());
    };
    let atlas_domain::SpellOperation::List { amount, .. } = rule.operation else {
        return Err(invalid());
    };
    let budget = crate::progression::steps::key((provider, path.address, &binding.scope))?;
    let schedule = reader.class_schedule(selector.class.as_ref().ok_or_else(invalid)?)?;
    let earlier = reader.checked_progression_grants(prior, Outgoing)?;
    let mut selections = BTreeMap::new();
    for (id, term) in &page.terms {
        let page::Terms::Award(award) = term else {
            continue;
        };
        let receipt = &award.receipt;
        if !matches!(receipt.spell, Some(SpellBenefit::ClericList { .. })) {
            continue;
        }
        let printed = page
            .summaries
            .get(&receipt.target)
            .and_then(super::super::spell_rank);
        let selection = selector
            .list_selection(
                provider,
                &stage,
                schedule.as_ref(),
                (prior, earlier.iter().map(|g| &g.award.receipt)),
                receipt,
                printed,
            )
            .ok_or_else(invalid)?;
        selections.insert(id.clone(), selection);
    }
    Ok(Offers {
        selections,
        amount,
        budget,
    })
}

impl Offers {
    pub(in crate::progression) fn project(mut self, page: &mut ProgressionGraphPageView) {
        page.links.retain_mut(|link| {
            let ProgressionPathAccessView::Access(route) = &mut link.route else {
                return false;
            };
            let Some(award) = route.award.as_mut() else {
                return false;
            };
            let Some(selection) = self.selections.remove(&route.id) else {
                return false;
            };
            award.spell_amount = Some(self.amount);
            award.spell_budget = Some(self.budget.clone());
            match &selection.admission {
                Some(SpellAdmission::AlreadyGranted { .. }) => route
                    .notes
                    .push("Already granted by your mystery. No additional pick.".into()),
                Some(SpellAdmission::Repertoire { level, .. }) => route.notes.push(format!(
                    "If selected, normally enters your repertoire at level {level}."
                )),
                _ => {}
            }
            award.spell_selection = Some(selection);
            true
        });
        page.links
            .sort_by_key(|l| l.neighbor.identity.as_ref().and_then(|i| i.spell_rank));
    }
}
