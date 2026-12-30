//! Editable searches over class-tagged focus spells and verified base traditions.
use super::trait_filter;
use crate::AppServiceResult;
use atlas_app_model::{ClassSpellSearchView, ReferenceFilterActionView};
use atlas_domain::{Capability, SpellTradition};
use atlas_domain::{QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch};
use atlas_record::progression::class_sources::{SpellLists, TraditionSource};
use atlas_search::AtlasRetrievalService;

pub(super) fn project(
    lists: Option<SpellLists>,
    slug: &str,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<Option<ClassSpellSearchView>> {
    let focus_filter = focus_filter(trait_filter(QuerySetMatch::IncludesAny, slug));
    let focus = retrieval
        .has_eligible_record(&focus_filter)?
        .then(|| ReferenceFilterActionView {
            label: "Focus spells".into(),
            predicate: focus_filter,
        });
    if focus.is_none() && lists.is_none() {
        return Ok(None);
    }
    Ok(Some(ClassSpellSearchView {
        focus,
        ..traditions(lists)
    }))
}

pub(super) fn traditions(lists: Option<SpellLists>) -> ClassSpellSearchView {
    let tradition_choice = match lists {
        Some(SpellLists::Choice(choice)) => Some(
            match choice {
                TraditionSource::Patron => "Spells by patron tradition",
                TraditionSource::Bloodline => "Spells by bloodline tradition",
                TraditionSource::Eidolon => "Spells by eidolon tradition",
            }
            .to_owned(),
        ),
        _ => None,
    };
    let traditions = lists
        .iter()
        .flat_map(SpellLists::alternatives)
        .map(|(tradition, _)| list(tradition, None))
        .collect();
    ClassSpellSearchView {
        tradition_choice,
        traditions,
        focus: None,
    }
}

fn focus_filter(scope: QueryPredicate) -> QueryPredicate {
    let kinds: &[&str] = &["cantrip", "focus_spell"];
    let children = vec![
        QueryPredicate::new(QueryExpression::In {
            field: "kind".into(),
            values: kinds
                .iter()
                .map(|s| QueryLiteral::String((*s).into()))
                .collect(),
        }),
        QueryPredicate::new(QueryExpression::Compare {
            field: "spell.focus".into(),
            op: QueryCompare::Eq,
            value: QueryLiteral::Boolean(true),
        }),
        scope,
    ];
    QueryPredicate::new(QueryExpression::AllOf { children })
}

pub(crate) fn browse(target: &Capability) -> Option<ReferenceFilterActionView> {
    let Capability::SpellList { tradition } = target else {
        return None;
    };
    let mut action = list(*tradition, None);
    action.label = format!("Browse {} spells", tradition.as_str());
    Some(action)
}

fn list(tradition: SpellTradition, cantrips: Option<bool>) -> ReferenceFilterActionView {
    let id = tradition.as_str();
    ReferenceFilterActionView {
        label: match cantrips {
            Some(_) => format!("Browse {id} cantrips"),
            _ => {
                let mut title = format!("{id} spells");
                title[..1].make_ascii_uppercase();
                title
            }
        },
        predicate: atlas_record::progression::spell_list_predicate(tradition, cantrips),
    }
}

/// A pool remains one capability. Browse the same non-focus tradition as
/// the class reader with the additional cantrip restriction.
pub(crate) fn cantrips(effect: &atlas_domain::Effect) -> Option<ReferenceFilterActionView> {
    use atlas_domain::{Advancement, Effect, SpellAdvancementEffect as Benefit};
    let Effect::Advancement(change) = effect else {
        return None;
    };
    let Advancement::Spell(spell) = change.as_ref() else {
        return None;
    };
    if let Benefit::Rule { rule } = spell.effect
        && rule.pool == atlas_domain::SpellPool::ElementTrait
    {
        use atlas_domain::{SpellChange, SpellRank};
        let focus = rule.change == SpellChange::Focus;
        let rank = if focus {
            rule.listed_rank
        } else {
            rule.learned_rank
        };
        let kind = if focus {
            "focus_spell"
        } else if rank == SpellRank::Cantrip {
            "cantrip"
        } else {
            "spell"
        };
        let eq = |field: &str, value| {
            QueryPredicate::new(QueryExpression::Compare {
                field: field.into(),
                op: QueryCompare::Eq,
                value,
            })
        };
        let mut children = vec![
            eq("kind", QueryLiteral::String(kind.into())),
            eq("spell.focus", QueryLiteral::Boolean(focus)),
            QueryPredicate::new(QueryExpression::SetMatch {
                field: "traits".into(),
                op: QuerySetMatch::IncludesAny,
                values: ["air", "earth", "fire", "metal", "water", "wood"]
                    .map(str::to_owned)
                    .to_vec(),
            }),
        ];
        if let SpellRank::Exact { rank } = rank {
            children.push(eq("spell.rank", QueryLiteral::Number(rank.into())));
        }
        return Some(ReferenceFilterActionView {
            label: "Search all six elements · check your chosen trait and access".into(),
            predicate: QueryPredicate::new(QueryExpression::AllOf { children }),
        });
    }
    let common_only = match spell.effect {
        Benefit::InnateCantrip { .. } | Benefit::RepertoireCantrips { .. } => false,
        Benefit::SpellbookCantrips { .. } => true,
        _ => return None,
    };
    Some(list(spell.tradition?, Some(common_only)))
}
