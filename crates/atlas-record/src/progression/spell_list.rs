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

/// The printed-rank domain of one checked opportunity. Graph can restrict
/// a recurring book choice to a single printed rank. Heightened repertoire
/// choices retain their lower printed ranks.
pub fn spell_choice_predicate<'a>(
    tradition: SpellTradition,
    rule: atlas_domain::SpellPick,
    graph_rank: Option<u8>,
    exceptions: impl Iterator<Item = &'a atlas_domain::RecordKey>,
    excluded_packs: &[String],
) -> Option<QueryPredicate> {
    use atlas_domain::{SpellPool, SpellRank as Rank};
    let common = rule.pool == SpellPool::Common;
    // Only the ordinary tradition and printed-rank terms can be relaxed
    // by a named repertoire gift. Keep every shared constraint outside.
    let keys: Vec<_> = exceptions
        .map(|k| QueryLiteral::String(k.to_string()))
        .collect();
    let branch = |kind: &'static str, rank: Option<(QueryCompare, u8)>| {
        let mut children = filters(tradition, &[kind], common);
        if let Some((op, n)) = rank {
            children.push(QueryPredicate::new(QueryExpression::Compare {
                field: "spell.rank".into(),
                op,
                value: QueryLiteral::Number(n.into()),
            }));
        }
        if !keys.is_empty() {
            let ordinary = children
                .extract_if(.., |term| match &term.expression {
                    QueryExpression::SetMatch { field, .. } => field == "spell.traditions",
                    QueryExpression::Compare { field, .. } => field == "spell.rank",
                    _ => false,
                })
                .collect();
            children.push(QueryPredicate::new(QueryExpression::AnyOf {
                children: vec![
                    QueryPredicate::new(QueryExpression::AllOf { children: ordinary }),
                    QueryPredicate::new(QueryExpression::In {
                        field: atlas_domain::query::RECORD_KEY.into(),
                        values: keys.clone(),
                    }),
                ],
            }));
        }
        qualify_spell_pool(&mut children, rule.filter);
        QueryPredicate::new(QueryExpression::AllOf { children })
    };
    let cantrips = || branch("cantrip", None);
    let exact = |n| branch("spell", Some((QueryCompare::Eq, n)));
    let domain = match graph_rank {
        Some(rank) => {
            let (highest, printed) = rule.graph_rank()?;
            if rank != highest && !(rank == 0 && rule.learned_rank == Rank::CantripOrFirst) {
                return None;
            }
            if printed && rank == 0 {
                Rank::Cantrip
            } else if printed {
                Rank::Exact { rank }
            } else {
                rule.candidate_rank()
            }
        }
        None => rule.candidate_rank(),
    };
    let mut predicate = match domain {
        Rank::CantripOrFirst => QueryPredicate::new(QueryExpression::AllOf {
            children: vec![QueryPredicate::new(QueryExpression::AnyOf {
                children: vec![cantrips(), exact(1)],
            })],
        }),
        Rank::Cantrip => cantrips(),
        Rank::Exact { rank } => exact(rank),
        Rank::Through { maximum } => branch("spell", Some((QueryCompare::Lte, maximum))),
        _ => return None,
    };
    if !excluded_packs.is_empty()
        && let QueryExpression::AllOf { children } = &mut predicate.expression
    {
        children.push(QueryPredicate::new(QueryExpression::Not {
            predicate: Box::new(QueryPredicate::new(QueryExpression::In {
                field: "source.pack.id".into(),
                values: excluded_packs
                    .iter()
                    .cloned()
                    .map(QueryLiteral::String)
                    .collect(),
            })),
        }));
    }
    Some(predicate)
}

/// Add only the source-bound predicate. This is the same operation for
/// editable Search clauses and the immutable candidate domain.
pub fn qualify_spell_pool(
    children: &mut Vec<QueryPredicate>,
    limit: atlas_domain::SpellListFilter,
) {
    use atlas_domain::SpellListFilter::*;
    let traits = |values: &[&str]| {
        QueryPredicate::new(QueryExpression::SetMatch {
            field: "traits".into(),
            op: QuerySetMatch::IncludesAny,
            values: values.iter().map(|v| (*v).into()).collect(),
        })
    };
    match limit {
        Damage { deals_damage } => children.push(QueryPredicate::new(QueryExpression::Compare {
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
