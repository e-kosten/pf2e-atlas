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

/// Add only the source-bound predicate. This is the same operation for
/// editable Search clauses and the immutable candidate domain.
pub fn qualify_spell_pool(children: &mut Vec<QueryPredicate>, limit: atlas_domain::SpellLimit) {
    use atlas_domain::SpellLimit::*;
    let traits = |values: &[&str]| {
        QueryPredicate::new(QueryExpression::SetMatch {
            field: "traits".into(),
            op: QuerySetMatch::IncludesAny,
            values: values.iter().map(|v| (*v).into()).collect(),
        })
    };
    match limit {
        AtWillDamage { deals_damage } => children.push(QueryPredicate::new(QueryExpression::Compare {
            field: "spell.deals_damage".into(),
            op: QueryCompare::Eq,
            value: QueryLiteral::Boolean(deals_damage),
        })),
        Cold => children.push(traits(&["cold"])),
        SpellAttack => children.push(traits(&["attack"])),
        IllusionOrMental => children.push(traits(&["illusion", "mental"])),
        FeyGift => {
            if let Some(list) = children.iter_mut().find(|c| {
                matches!(&c.expression, QueryExpression::SetMatch { field, .. } if field == "spell.traditions")
            }) {
                let arcane = QueryPredicate::new(QueryExpression::SetMatch {
                    field: "spell.traditions".into(),
                    op: QuerySetMatch::IncludesAny,
                    values: vec!["arcane".into()],
                });
                let extra = QueryPredicate::new(QueryExpression::AllOf {
                    children: vec![arcane, traits(&["illusion","mental"])],
                });
                *list = QueryPredicate::new(QueryExpression::AnyOf { children: vec![list.clone(),extra] });
            }
        }
        _ => {}
    }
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
