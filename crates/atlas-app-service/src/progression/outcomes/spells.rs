//! Place prepared spell effects in the outgoing List. Classification here must
//! never remove a route or change a grant, a receipt or its qualifications.
use super::super::{display_level, navigation, record_identity, record_summaries};
use crate::AppServiceResult;
use atlas_app_model::{
    ProgressionPathAccessKind, ProgressionPathAccessView, ProgressionPathDirection,
    ProgressionRecordView, ProgressionResult, SpellDisplay, SpellPlacement as Place,
};
use atlas_domain::{
    Advancement, CastingMode, Effect, RecordKey, SpellAdvancement,
    SpellAdvancementEffect as Benefit, SpellAmount as Amount, SpellChange as Change,
    SpellDuration as Duration, SpellLimit as Limit, SpellOrigin, SpellPool as Pool,
    SpellRank as Rank, SpellRecipient, SpellRule, SpellTrigger as Trigger,
};
use atlas_search::AtlasRetrievalService;

pub(in crate::progression) fn place(
    retrieval: &AtlasRetrievalService,
    provider: &RecordKey,
    provider_level: Option<u8>,
    result: &mut ProgressionResult,
    graph: bool,
) -> AppServiceResult<()> {
    let page = match result {
        ProgressionResult::Graph {
            direction: ProgressionPathDirection::Outgoing,
            page,
            ..
        } => page,
        ProgressionResult::Overview(view) => {
            let Some(page) = view.outgoing.as_mut() else {
                return Ok(());
            };
            page
        }
        _ => return Ok(()),
    };
    let mut learning = None;
    for link in &mut page.links {
        let ProgressionPathAccessView::Relation(route) = &mut link.route else {
            continue;
        };
        let ProgressionPathAccessKind::Effect { outcome } = &mut route.kind else {
            continue;
        };
        let Some(spell) = spell_effect(&outcome.effect) else {
            continue;
        };
        let mut placement = if graph {
            classify(spell)
        } else {
            capacity_row(provider_level, route.level, spell).unwrap_or_else(|| classify(spell))
        };
        // The first Graph page carries all of the rank choices. Later effect
        // pages must not reintroduce individual acquisition occurrences.
        if graph
            && (matches!(spell.effect, Benefit::Rule { rule } if rule.is_list_pick())
                || placement == Place::SelectionTerm)
        {
            placement = Place::ReferenceOnly;
        }
        if let Place::IndependentLearning { activity, text } = &mut placement {
            if spell.tradition == Some(atlas_domain::SpellTradition::Arcane)
                && !spell.varies_by_tradition
            {
                *text = "On a successful check, you can add an arcane spell to your spellbook without gaining a level.".into();
            }
            let reference = match &learning {
                Some(loaded) => loaded,
                None => learning.insert(learning_activity(retrieval, provider)?),
            };
            activity.clone_from(reference);
        }
        // Client pages can finish independently. Only stable identities can be
        // compared across them; a page-local row number never identifies a group.
        if placement != Place::ReferenceOnly
            && let Some(evidence) = &route.evidence
        {
            use super::super::steps::key;
            let source = (
                evidence,
                &route.evidence_location,
                &spell.field,
                &spell.journal,
                &spell.archetype,
                spell.mode,
                &link.neighbor.visit_scope,
                &outcome.spell_input,
                &link.contribution,
            );
            let context = (&source, &link.neighbor.subject, &outcome.condition);
            let group = match &placement {
                Place::Replacement => Some(key(context)?),
                Place::SlotSchedule { column, terms, .. } => Some(key((context, column, terms))?),
                _ => None,
            };
            let alternative = if let Some(branch) =
                tradition_guard(spell, outcome.condition.as_ref())
                && outcome.spell_search.is_none()
                && outcome.spell_input.is_none()
            {
                // The guard explicitly selects this tradition. All other rule
                // terms, evidence, timing and visible qualifications must agree.
                let mut effect = spell.effect.clone();
                if let Benefit::Rule { rule } | Benefit::RankAdditions { rule } = &mut effect {
                    rule.origin = match rule.origin {
                        SpellOrigin::Archetype { tradition }
                            if spell.archetype.is_some() && Some(tradition) == spell.tradition =>
                        {
                            SpellOrigin::SelectedTradition
                        }
                        SpellOrigin::Class { tradition }
                            if spell.archetype.is_none() && Some(tradition) == spell.tradition =>
                        {
                            SpellOrigin::SelectedTradition
                        }
                        other => other,
                    };
                }
                Some(key((
                    &source,
                    branch,
                    effect,
                    &outcome.timing,
                    outcome.selection,
                    spell.level,
                    &placement,
                    route.level,
                    &route.notes,
                    &spell.written,
                ))?)
            } else {
                None
            };
            outcome.presentation.spell_display = Some(SpellDisplay {
                reading: key(evidence)?,
                group,
                alternative,
                search: outcome
                    .spell_search
                    .as_ref()
                    .map(|action| key((&source, action, &outcome.condition)))
                    .transpose()?,
            });
        }
        outcome.presentation.spell_placement = Some(placement);
    }
    Ok(())
}

// A class may supply the same terms under several mutually exclusive
// traditions. Keep every additional guard exactly as issued, including
// an earlier class decision. Never infer alternatives from restrictions.
fn tradition_guard<'a>(
    spell: &SpellAdvancement,
    condition: Option<&'a atlas_domain::ActivationCondition>,
) -> Option<(
    atlas_domain::ClassTraditionSource,
    &'a [atlas_domain::ActivationCondition],
)> {
    use atlas_domain::{ActivationCondition as When, CapabilityGuard, GuardTest};
    if !spell.varies_by_tradition {
        return None;
    }
    let (guard, other) = match condition? {
        When::All(tests) => tests.split_last()?,
        single => (single, [].as_slice()),
    };
    let When::Test(GuardTest::Capability {
        test: CapabilityGuard::ClassTradition { tradition, source },
    }) = guard
    else {
        return None;
    };
    (spell.tradition == Some(*tradition)).then_some((*source, other))
}

fn spell_effect(effect: &Effect) -> Option<&SpellAdvancement> {
    let Effect::Advancement(change) = effect else {
        return None;
    };
    let Advancement::Spell(spell) = change.as_ref() else {
        return None;
    };
    Some(spell)
}

fn capacity_row(
    provider_level: Option<u8>,
    scheduled_level: Option<u8>,
    spell: &SpellAdvancement,
) -> Option<Place> {
    let (column, value, terms, level) = match spell.effect {
        Benefit::SpellSlot { rank, count } => {
            let noun = if count == 1 { "slot" } else { "slots" };
            // The slot and any restricted capacity are independent effects.
            (
                "Slots gained",
                format!("{count} rank-{rank} {noun}"),
                vec![],
                scheduled_level,
            )
        }
        Benefit::Rule {
            rule:
                SpellRule {
                    change: Change::Capacity,
                    amount: Amount::Total { count },
                    limit: limit @ (Limit::FontPermission | Limit::BattleFont),
                    slot_rank: Rank::Highest { offset: 0 },
                    pool: Pool::Named,
                    duration: Duration::Lasting,
                    trigger: Trigger::Acquisition,
                    ..
                },
        } => {
            let terms = if limit == Limit::BattleFont {
                "Use these additional slots at your highest cleric rank for Bane or Bless. These battle auras use your class DC, even from ordinary slots."
            } else {
                "Use these additional slots at your highest cleric spell rank for Heal or Harm, as your deity permits. If both are allowed, choose one. Only divine intervention can change that choice."
            };
            (
                "Total font slots",
                count.to_string(),
                vec![terms.to_owned()],
                spell.level.or(provider_level),
            )
        }
        Benefit::Rule {
            rule:
                SpellRule {
                    change: Change::Capacity,
                    amount: Amount::Total { count },
                    slot_rank: Rank::Exact { rank },
                    limit: Limit::ReplacementSlots { next_lower },
                    ..
                },
        } => {
            let value = if next_lower == 0 {
                format!("{count} at rank {rank}")
            } else {
                format!("{next_lower} at rank {} · {count} at rank {rank}", rank - 1)
            };
            (
                "Ordinary slots",
                value,
                vec![],
                spell.level.or(provider_level),
            )
        }
        _ => return None,
    };
    Some(Place::SlotSchedule {
        timing: level.map_or_else(|| "On acquisition".to_owned(), |level| level.to_string()),
        column: column.to_owned(),
        value,
        terms,
    })
}

fn classify(spell: &SpellAdvancement) -> Place {
    match spell.effect {
        // An open choice can grant a preparation allowance. The selector
        // already explains that consequence, including the casting branch.
        Benefit::Rule { rule } if rule.is_list_pick() => Place::Acquisition,
        Benefit::Rule { rule } => classify_rule(spell, rule),
        Benefit::RankAdditions { .. } | Benefit::SignatureSpell { .. } => Place::Acquisition,
        Benefit::SpellSlot { .. }
        | Benefit::SlotCapacity { .. }
        | Benefit::PrepareCantrips { .. } => Place::Capacity,
        Benefit::UnresolvedSchedule => Place::Change,
    }
}

// Only suppress the complete ordinary instruction. A different recipient,
// amount, timing, duration or limit can make the same change a new benefit.
fn classify_rule(spell: &SpellAdvancement, rule: SpellRule) -> Place {
    if matches!(rule.origin, SpellOrigin::Class { .. })
        && spell.tradition == rule.tradition()
        && spell.level.is_none()
        && spell.archetype.is_none()
        && spell.journal.is_none()
    {
        let ordinary = SpellRule {
            origin: rule.origin,
            recipient: SpellRecipient::Caster,
            change: rule.change,
            trigger: Trigger::Acquisition,
            duration: Duration::Lasting,
            pool: Pool::None,
            amount: Amount::Permission,
            limit: Limit::None,
            listed_rank: Rank::Unspecified,
            learned_rank: Rank::Unspecified,
            cast_rank: Rank::Unspecified,
            slot_rank: Rank::Unspecified,
        };
        match rule.change {
            Change::Heighten if rule == (SpellRule {
                learned_rank: Rank::Cantrip, cast_rank: Rank::HalfLevelUp, ..ordinary
            }) => return Place::ReferenceOnly,
            Change::Casting if rule == (SpellRule {
                trigger: Trigger::Cast, limit: Limit::FocusCost { points: 1 },
                cast_rank: Rank::HalfLevelUp, ..ordinary
            }) => return Place::ReferenceOnly,
            Change::FocusPool if rule == (SpellRule {
                trigger: Trigger::Recovery, amount: Amount::Add { count: 1 },
                limit: Limit::Refocus, ..ordinary
            }) => return Place::ReferenceOnly,
            Change::Preparation if spell.mode == Some(CastingMode::Prepared) && rule == (SpellRule {
                trigger: Trigger::DailyPreparations, pool: Pool::Known,
                duration: Duration::UntilPreparation, learned_rank: Rank::Printed,
                slot_rank: Rank::EachAvailable, ..ordinary
            }) => return Place::ReferenceOnly,
            Change::FocusPool if rule == (SpellRule {
                trigger: Trigger::FirstFocus, amount: Amount::Minimum { count: 1 },
                limit: Limit::FocusCap { maximum: 3 }, ..ordinary
            }) => return Place::InitialPool {
                text: "Your first focus spell starts a shared pool with 1 Focus Point. The pool can hold up to 3 points.".into(),
            },
            Change::Learned if spell.mode == Some(CastingMode::Prepared)
                && rule == (SpellRule {
                    trigger: Trigger::LearningSuccess, pool: Pool::ChosenSource,
                    limit: Limit::SuccessfulCheckAndInstruction, ..ordinary
                }) => return Place::IndependentLearning {
                    activity: None,
                    text: "A successful check adds a spell independently of leveling.".into(),
                },
            _ => {}
        }
    }
    match rule.change {
        Change::Heighten if rule.limit == Limit::SignatureVersions => Place::SelectionTerm,
        Change::Swap | Change::Substitution => Place::Replacement,
        Change::FocusPool if rule.trigger == Trigger::Recovery => Place::Change,
        Change::Capacity | Change::FocusPool | Change::Exchange => Place::Capacity,
        Change::LearnPermission
        | Change::Learned
        | Change::Book
        | Change::Repertoire
        | Change::Familiar
        | Change::Dirge
        | Change::Signature
        | Change::Focus
        | Change::Innate => Place::Acquisition,
        Change::List
        | Change::Preparation
        | Change::Casting
        | Change::Heighten
        | Change::Recall
        | Change::Restriction
        | Change::Withdrawal
        | Change::Unknown => Place::Change,
    }
}

const LEARN: &str = "actionspf2e:Q5iIYCFdqJFM31GW";

// The link is optional. Check both steps on the published activity itself,
// without inferring a receipt or consulting declarations at read time.
fn learning_activity(
    retrieval: &AtlasRetrievalService,
    provider: &RecordKey,
) -> AppServiceResult<Option<Box<ProgressionRecordView>>> {
    let Ok(key) = RecordKey::parse(LEARN) else {
        return Ok(None);
    };
    if provider == &key {
        return Ok(None);
    }
    let Some(record) = record_summaries(retrieval, [&key])?.remove(&key) else {
        return Ok(None);
    };
    let Some(title) = record.name.as_value() else {
        return Ok(None);
    };
    let page = retrieval.read_outcome_paths(Some(&key), None, 0, 2)?;
    if page.has_more || !verified_learning(&key, &page.entries) {
        return Ok(None);
    }
    Ok(Some(Box::new(ProgressionRecordView {
        identity: Some(record_identity(&record)),
        navigation: navigation(&key, retrieval),
        title: title.clone(),
        level: display_level(&record),
    })))
}

fn verified_learning(key: &RecordKey, entries: &[atlas_search::OutcomePath]) -> bool {
    let [a, b] = entries else { return false };
    if a.address == b.address {
        return false;
    }
    let mut permission = false;
    let mut success = false;
    for path in entries {
        if &path.record != key || path.condition.is_some() {
            return false;
        }
        let Some(spell) = spell_effect(&path.outcome) else {
            return false;
        };
        let Benefit::Rule { rule } = spell.effect else {
            return false;
        };
        if rule.origin != SpellOrigin::PreviousCastingSource
            || rule.recipient != SpellRecipient::Caster
            || rule.pool != Pool::ChosenSource
            || rule.amount != Amount::Permission
            || rule.duration != Duration::Lasting
        {
            return false;
        }
        match (rule.change, rule.trigger, rule.limit) {
            (Change::LearnPermission, Trigger::Acquisition, Limit::RetryAfterLevelGain) => {
                permission = true
            }
            (Change::Learned, Trigger::LearningSuccess, Limit::SuccessfulCheckAndInstruction) => {
                success = true
            }
            _ => return false,
        }
    }
    permission && success
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::qualification_audit::audit_reader;

    #[test]
    #[ignore = "requires a private ATLAS_AUDIT_INDEX"]
    fn only_verified_learning_and_exact_ordinary_terms_are_condensed() {
        let reader = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
        let activity = RecordKey::parse(LEARN).unwrap();
        let book = RecordKey::parse("classfeatures:S6WW4Yyg4XonXGHD").unwrap();
        assert!(learning_activity(&reader, &activity).unwrap().is_none());
        assert_eq!(
            learning_activity(&reader, &book).unwrap().unwrap().title,
            "Learn a Spell"
        );
        let mut paths = reader
            .read_outcome_paths(Some(&activity), None, 0, 2)
            .unwrap()
            .entries;
        assert!(verified_learning(&activity, &paths));
        assert!(!verified_learning(&book, &paths));
        assert!(!verified_learning(&activity, &paths[..1]));
        let original = paths[1].address;
        paths[1].address = paths[0].address;
        assert!(!verified_learning(&activity, &paths));
        paths[1].address = original;
        let Effect::Advancement(a) = &mut paths[0].outcome else {
            panic!()
        };
        let Advancement::Spell(spell) = a.as_mut() else {
            panic!()
        };
        let Benefit::Rule { rule } = &mut spell.effect else {
            panic!()
        };
        rule.trigger = Trigger::Retraining;
        assert!(!verified_learning(&activity, &paths));

        let entries = reader
            .read_outcome_paths(Some(&book), None, 0, 72)
            .unwrap()
            .entries;
        let mut hidden = 0;
        for stage in entries.iter().filter_map(|p| spell_effect(&p.outcome)) {
            if classify(stage) != Place::ReferenceOnly {
                continue;
            }
            hidden += 1;
            let Benefit::Rule { rule } = stage.effect else {
                panic!()
            };
            for changed in [
                SpellRule {
                    recipient: SpellRecipient::Familiar,
                    ..rule
                },
                SpellRule {
                    duration: Duration::WhileAttuned,
                    ..rule
                },
                SpellRule {
                    limit: Limit::PriorSelection,
                    ..rule
                },
                SpellRule {
                    amount: Amount::Add { count: 2 },
                    ..rule
                },
            ] {
                assert_ne!(classify_rule(stage, changed), Place::ReferenceOnly);
            }
        }
        assert_eq!(hidden, 2);
    }
}
