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
    let focus_filter = spell_filter(
        SpellSet::Focus,
        trait_filter(QuerySetMatch::IncludesAny, slug),
    );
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
        .map(|(tradition, _)| list(tradition, SpellSet::Tradition))
        .collect();
    ClassSpellSearchView {
        tradition_choice,
        traditions,
        focus: None,
    }
}

#[derive(Clone, Copy)]
enum SpellSet {
    Focus,
    Tradition,
    Cantrips { common_only: bool },
}

fn spell_filter(set: SpellSet, scope: QueryPredicate) -> QueryPredicate {
    let kinds: &[&str] = match set {
        SpellSet::Focus => &["cantrip", "focus_spell"],
        SpellSet::Tradition => &["cantrip", "spell"],
        SpellSet::Cantrips { .. } => &["cantrip"],
    };
    let mut children = vec![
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
            value: QueryLiteral::Boolean(matches!(set, SpellSet::Focus)),
        }),
        scope,
    ];
    if matches!(set, SpellSet::Cantrips { common_only: true }) {
        children.push(QueryPredicate::new(QueryExpression::Compare {
            field: "rarity".into(),
            op: QueryCompare::Eq,
            value: QueryLiteral::String("common".into()),
        }));
    }
    QueryPredicate::new(QueryExpression::AllOf { children })
}

pub(crate) fn browse(target: &Capability) -> Option<ReferenceFilterActionView> {
    let Capability::SpellList { tradition } = target else {
        return None;
    };
    let mut action = list(*tradition, SpellSet::Tradition);
    action.label = format!("Browse {} spells", tradition.as_str());
    Some(action)
}

fn list(tradition: SpellTradition, set: SpellSet) -> ReferenceFilterActionView {
    let id = tradition.as_str();
    let scope = QueryPredicate::new(QueryExpression::SetMatch {
        field: "spell.traditions".into(),
        op: QuerySetMatch::IncludesAny,
        values: vec![id.into()],
    });
    ReferenceFilterActionView {
        label: match set {
            SpellSet::Cantrips { .. } => format!("Browse {id} cantrips"),
            _ => {
                let mut title = format!("{id} spells");
                title[..1].make_ascii_uppercase();
                title
            }
        },
        predicate: spell_filter(set, scope),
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
    let common_only = match spell.effect {
        Benefit::InnateCantrip { .. } | Benefit::RepertoireCantrips { .. } => false,
        Benefit::SpellbookCantrips { .. } => true,
        _ => return None,
    };
    Some(list(spell.tradition, SpellSet::Cantrips { common_only }))
}
