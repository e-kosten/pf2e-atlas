//! Editable searches over class-tagged focus spells and verified base traditions.
use super::trait_filter;
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    AppErrorCode, ClassReferenceView, ClassSpellSearchView, ReferenceFilterActionView,
};
use atlas_domain::{
    QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, RecordKey,
};
use atlas_record::progression::spell_access::{SPELLCASTING, SpellcastingList, SpellcastingSource};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest};

pub(super) fn project(
    view: &ClassReferenceView,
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
    let lists = match SPELLCASTING.iter().find(|source| source.class == slug) {
        Some(source) if verified_spellcasting(view, source, retrieval)? => Some(source.lists),
        _ => None,
    };
    if focus.is_none() && lists.is_none() {
        return Ok(None);
    }
    let (tradition_choice, traditions) = match lists {
        Some(SpellcastingList::Fixed(tradition)) => (None, vec![tradition_search(tradition)]),
        Some(SpellcastingList::Choice(choice)) => (
            Some(choice.into()),
            ["arcane", "divine", "occult", "primal"]
                .into_iter()
                .map(tradition_search)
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

fn verified_spellcasting(
    view: &ClassReferenceView,
    source: &SpellcastingSource,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<bool> {
    let listed = view.advancement.features().any(|feature| {
        feature
            .grant
            .navigation
            .as_ref()
            .is_some_and(|link| link.record_key == source.feature && link.owners.is_empty())
    });
    if !listed {
        return Ok(false);
    }
    let key = RecordKey::parse(source.feature)
        .map_err(|error| AppServiceError::new(AppErrorCode::InternalError, error.to_string()))?;
    Ok(retrieval
        .get_records(GetRecordsRequest {
            record_keys: &[key],
        })?
        .records
        .first()
        .is_some_and(|summary| summary.content_hash == source.sha256))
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

fn tradition_search(tradition: &str) -> ReferenceFilterActionView {
    let mut label = tradition.to_owned();
    label[0..1].make_ascii_uppercase();
    let scope = QueryPredicate::new(QueryExpression::SetMatch {
        field: "spell.traditions".into(),
        op: QuerySetMatch::IncludesAny,
        values: vec![tradition.into()],
    });
    ReferenceFilterActionView {
        label: format!("{label} spells"),
        predicate: spell_filter(false, scope),
    }
}
