//! Editable searches over class-tagged focus spells and verified base traditions.
use super::trait_filter;
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    AppErrorCode, ClassReferenceView, ClassSpellSearchView, ReferenceFilterActionView,
};
use atlas_domain::{
    QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, RecordKey,
};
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
        Some(Lists::Fixed(tradition)) => (None, vec![tradition.search()]),
        Some(Lists::Choice(choice)) => (
            Some(choice.into()),
            [Arcane, Divine, Occult, Primal]
                .into_iter()
                .map(Tradition::search)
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
    source: &Spellcasting,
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

#[derive(Clone, Copy)]
enum Tradition {
    Arcane,
    Divine,
    Occult,
    Primal,
}
use Tradition::*;

impl Tradition {
    fn search(self) -> ReferenceFilterActionView {
        let (id, label) = match self {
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
}

#[derive(Clone, Copy)]
enum Lists {
    Fixed(Tradition),
    Choice(&'static str),
}

struct Spellcasting {
    class: &'static str,
    feature: &'static str,
    sha256: &'static str,
    lists: Lists,
}

// The pinned class spellcasting features specify these base lists or the
// class option that supplies them. The class itself supplies proficiency.
#[rustfmt::skip]
const SPELLCASTING: &[Spellcasting] = &[
    Spellcasting { class: "animist", feature: "classfeatures:h825m7hd9qDO3369", sha256: "e6db43b84fdfccd0dd992463300b6ab80342b9d52ac692ca3c4943168c55866d", lists: Lists::Fixed(Divine) },
    Spellcasting { class: "bard", feature: "classfeatures:fEOj0eOBe34qYdAa", sha256: "ccac9bcdabe605d53cd617936a12d7e7d3c0e16ee48066f507a3bf6c279dba5e", lists: Lists::Fixed(Occult) },
    Spellcasting { class: "cleric", feature: "classfeatures:AvNbdGSOTWNRgcxs", sha256: "556d6f2698e388b53bf33386c488b775ed44fd140b316c52e3a11e761ec9ee00", lists: Lists::Fixed(Divine) },
    Spellcasting { class: "druid", feature: "classfeatures:b8pnRxGuNzG0buuh", sha256: "2ab662c487632dd6889a5754a458c021fd3800edf7044087f47214a5db25d947", lists: Lists::Fixed(Primal) },
    Spellcasting { class: "magus", feature: "classfeatures:wXaz41gwqNtTn6tf", sha256: "25c4f68e9db7d5e17b639158741b417881e1a395b790684094ca8b95add1f4dc", lists: Lists::Fixed(Arcane) },
    Spellcasting { class: "necromancer", feature: "classfeatures:1qt9KS6pCqXK8NQd", sha256: "3eb2d2a094adbd780ddf618d2ef4b9ce4014ad8e5620478f7433006ebc067c46", lists: Lists::Fixed(Occult) },
    Spellcasting { class: "oracle", feature: "classfeatures:7AVspOB6ITNzGFZi", sha256: "3312f6a43c7a4465ef8a2ab225f9690faf2759ba7cc435c1446d5d2bea2c0701", lists: Lists::Fixed(Divine) },
    Spellcasting { class: "psychic", feature: "classfeatures:iXwqJyBsjJNrKJae", sha256: "55b96a494fe8d05412853ebffe009c61b9dcc3431e97a6ccbfb26dbfff7f0d40", lists: Lists::Fixed(Occult) },
    Spellcasting { class: "sorcerer", feature: "classfeatures:gmnx7e1g08bppbqt", sha256: "2b2eda05e54bf52922104fd27fda3b5405657d67d9a1aa16387e55b4d958504c", lists: Lists::Choice("Spells by bloodline tradition") },
    Spellcasting { class: "summoner", feature: "classfeatures:gWcN75VNpSZ4FqNb", sha256: "9a9cef02dd9ad2d69a892b568bbf198fba5b4ba60335e53ffd99aaa4310326a1", lists: Lists::Choice("Spells by eidolon tradition") },
    Spellcasting { class: "witch", feature: "classfeatures:zT6QiTMxxj8JYoN9", sha256: "706b2c271a14b28009a026e42cce10be6fe40d3e47b1d7b27690e46f1bdbffd6", lists: Lists::Choice("Spells by patron tradition") },
    Spellcasting { class: "wizard", feature: "classfeatures:S6WW4Yyg4XonXGHD", sha256: "0ff83eab74738cf4c52cbd4e77dbbc29cf1f03bcd9dd407c67e8ccc1b443270f", lists: Lists::Fixed(Arcane) },
];
