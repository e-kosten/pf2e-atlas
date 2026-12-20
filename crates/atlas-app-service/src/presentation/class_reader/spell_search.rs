//! Editable searches over class-tagged focus spells and verified base traditions.
use super::trait_filter;
use crate::AppServiceResult;
use atlas_app_model::{ClassSpellSearchView, ReferenceFilterActionView};
use atlas_domain::{QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch};
use atlas_record::progression::class_sources::{
    SpellLists, Tradition, Tradition::*, TraditionSource,
};
use atlas_search::AtlasRetrievalService;

pub(super) fn project(
    lists: Option<SpellLists>,
    slug: &str,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<Option<ClassSpellSearchView>> {
    let focus_filter = spell_filter(true, trait_filter(QuerySetMatch::IncludesAny, slug));
    let focus = retrieval
        .has_eligible_record(&focus_filter)?
        .then(|| ReferenceFilterActionView {
            label: "Focus spells".into(),
            predicate: focus_filter,
        });
    if focus.is_none() && lists.is_none() {
        return Ok(None);
    }
    let (tradition_choice, traditions) = match lists {
        Some(SpellLists::Fixed(tradition)) => (None, vec![search(tradition)]),
        Some(SpellLists::Choice(choice)) => (
            Some(
                match choice {
                    TraditionSource::Patron => "Spells by patron tradition",
                    TraditionSource::Bloodline => "Spells by bloodline tradition",
                    TraditionSource::Eidolon => "Spells by eidolon tradition",
                }
                .to_owned(),
            ),
            [Arcane, Divine, Occult, Primal]
                .into_iter()
                .map(search)
                .collect(),
        ),
        None => (None, vec![]),
    };
    Ok(Some(ClassSpellSearchView {
        tradition_choice,
        traditions,
        focus,
    }))
}

fn spell_filter(focus: bool, scope: QueryPredicate) -> QueryPredicate {
    let spell_kind = if focus { "focus_spell" } else { "spell" };
    QueryPredicate::new(QueryExpression::AllOf {
        children: vec![
            QueryPredicate::new(QueryExpression::In {
                field: "kind".into(),
                values: vec![
                    QueryLiteral::String("cantrip".into()),
                    QueryLiteral::String(spell_kind.into()),
                ],
            }),
            QueryPredicate::new(QueryExpression::Compare {
                field: "spell.focus".into(),
                op: QueryCompare::Eq,
                value: QueryLiteral::Boolean(focus),
            }),
            scope,
        ],
    })
}

fn search(tradition: Tradition) -> ReferenceFilterActionView {
    let (id, label) = match tradition {
        Arcane => ("arcane", "Arcane spells"),
        Divine => ("divine", "Divine spells"),
        Occult => ("occult", "Occult spells"),
        Primal => ("primal", "Primal spells"),
    };
    let scope = QueryPredicate::new(QueryExpression::SetMatch {
        field: "spell.traditions".into(),
        op: QuerySetMatch::IncludesAny,
        values: vec![id.into()],
    });
    ReferenceFilterActionView {
        label: label.into(),
        predicate: spell_filter(false, scope),
    }
}
