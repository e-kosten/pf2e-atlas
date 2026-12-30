//! The editable Search action and Progression use the same checked list.
use atlas_domain::{
    QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, SpellTradition,
};

/// `None` denotes the base list. A cantrip selection can additionally
/// require common rarity, without changing that list.
pub fn spell_list_predicate(tradition: SpellTradition, cantrips: Option<bool>) -> QueryPredicate {
    let kinds: &[&str] = if cantrips.is_some() {
        &["cantrip"]
    } else {
        &["cantrip", "spell"]
    };
    QueryPredicate::new(QueryExpression::AllOf {
        children: filters(tradition, kinds, cantrips == Some(true)),
    })
}

pub fn spell_choice_filters(
    tradition: SpellTradition,
    cantrip: bool,
    common: bool,
) -> Vec<QueryPredicate> {
    filters(
        tradition,
        if cantrip { &["cantrip"] } else { &["spell"] },
        common,
    )
}

fn filters(tradition: SpellTradition, kinds: &[&str], common: bool) -> Vec<QueryPredicate> {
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
            value: QueryLiteral::Boolean(false),
        }),
        QueryPredicate::new(QueryExpression::SetMatch {
            field: "spell.traditions".into(),
            op: QuerySetMatch::IncludesAny,
            values: vec![tradition.as_str().into()],
        }),
    ];
    if common {
        children.push(QueryPredicate::new(QueryExpression::Compare {
            field: "rarity".into(),
            op: QueryCompare::Eq,
            value: QueryLiteral::String("common".into()),
        }));
    }
    children
}
