//! Accepted-root lowering exposes relational indexes without changing nullable truth.
use super::{
    ValidatedQuery,
    catalog::{Binding, Descriptor},
    compiler::{
        bound_field, checked_descriptor, comparison_operator, compile_node, family_applicability,
        parameter, projected_members, scalar,
    },
};
use atlas_domain::{QueryExpression, QueryPredicate, QuerySetMatch};
use rusqlite::types::Value;

/// Scoped reads already have a small candidate set (including the empty set).
/// A broad query can instead drive eligibility from the member index.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootScope {
    Broad,
    Candidate,
}

pub(crate) fn compile_root_membership(
    query: &ValidatedQuery,
    reader: Option<&crate::SqliteIndexReader>,
    scope: RootScope,
) -> Result<(String, Vec<Value>), crate::IndexError> {
    let mut parameters = Vec::new();
    let expression = accepted(query.predicate(), reader, scope, &mut parameters)?;
    Ok((expression, parameters))
}

fn accepted(
    predicate: &QueryPredicate,
    reader: Option<&crate::SqliteIndexReader>,
    scope: RootScope,
    parameters: &mut Vec<Value>,
) -> Result<String, crate::IndexError> {
    let optimized = match &predicate.expression {
        QueryExpression::Compare { field, op, value } => {
            let descriptor = checked_descriptor(None, field)?;
            scalar_membership(descriptor, parameters, |value_sql, parameters| {
                Ok(format!(
                    "{value_sql} {} {}",
                    comparison_operator(*op),
                    parameter(parameters, scalar(value)?)
                ))
            })?
        }
        QueryExpression::In { field, values } => {
            let descriptor = checked_descriptor(None, field)?;
            scalar_membership(descriptor, parameters, |value_sql, parameters| {
                let slots = values
                    .iter()
                    .map(|value| Ok(parameter(parameters, scalar(value)?)))
                    .collect::<Result<Vec<_>, crate::IndexError>>()?;
                Ok(format!("{value_sql} IN ({})", slots.join(",")))
            })?
        }
        QueryExpression::SetMatch { field, op, values } if *op != QuerySetMatch::ExcludesAny => {
            let descriptor = checked_descriptor(None, field)?;
            set_membership(descriptor, *op, values, parameters)?
        }
        QueryExpression::Exists {
            collection,
            predicate,
            ..
        } if scope == RootScope::Broad => {
            let descriptor = checked_descriptor(None, collection)?;
            if let Some(members) = projected_members(descriptor, "c") {
                // A WHERE restriction accepts only true witnesses, exactly as
                // EXISTS ... IS TRUE does at the positive root. Keep the full
                // nullable child, including its own OR / NOT and absence tests.
                let child = compile_node(predicate, Some(collection), reader, parameters)?;
                Some(applicable(
                    descriptor,
                    format!(
                        "r.record_id IN (SELECT {} FROM {} AND ({child}))",
                        members.owner, members.relation
                    ),
                ))
            } else {
                None
            }
        }
        QueryExpression::ProgressionWith { .. }
        | QueryExpression::ProgressionContributorAnchor { .. }
        | QueryExpression::ProgressionFrom { .. }
        | QueryExpression::ProgressionFromAnchor { .. } => {
            Some(compile_node(predicate, None, reader, parameters)?)
        }
        QueryExpression::AllOf { children } => Some(format!(
            "({})",
            children
                .iter()
                .map(|child| accepted(child, reader, scope, parameters))
                .collect::<Result<Vec<_>, _>>()?
                .join(" AND ")
        )),
        _ => None,
    };
    match optimized {
        Some(expression) => Ok(expression),
        None => Ok(format!(
            "({}) IS TRUE",
            compile_node(predicate, None, reader, parameters)?
        )),
    }
}

fn applicable(descriptor: &Descriptor, expression: String) -> String {
    match family_applicability(descriptor, None) {
        Some(guard) => format!("({guard}) AND ({expression})"),
        None => expression,
    }
}

fn scalar_membership(
    descriptor: &Descriptor,
    parameters: &mut Vec<Value>,
    comparison: impl FnOnce(&str, &mut Vec<Value>) -> Result<String, crate::IndexError>,
) -> Result<Option<String>, crate::IndexError> {
    if let Binding::Common { column, known } = &descriptor.binding {
        if *column == "pack_label" {
            return Ok(None);
        }
        let comparison = comparison(&format!("r.{column}"), parameters)?;
        let expression = if *known {
            comparison
        } else {
            format!("r.{column}_state='value' AND ({comparison})")
        };
        return Ok(Some(applicable(descriptor, expression)));
    }
    let Some(relation) = RootRelation::for_binding(&descriptor.binding) else {
        return Ok(None);
    };
    let comparison = comparison(&relation.value, parameters)?;
    Ok(Some(applicable(
        descriptor,
        relation.membership(&comparison),
    )))
}

struct RootRelation {
    from: String,
    record: String,
    owner: String,
    value: String,
    state: String,
}
impl RootRelation {
    fn for_binding(binding: &Binding) -> Option<Self> {
        match binding {
            Binding::Common { column, known } if *column != "pack_label" => Some(Self {
                from: "records p".into(),
                record: "p.record_id".into(),
                owner: "p.record_id".into(),
                value: format!("p.{column}"),
                state: if *known {
                    "'value'".into()
                } else {
                    format!("p.{column}_state")
                },
            }),
            Binding::Family {
                table,
                column,
                physical_child,
            } => {
                let actor = *table == "actor_projection";
                let alias = if *physical_child { "f" } else { "p" };
                Some(Self {
                    from: if *physical_child {
                        format!("{table} f JOIN physical_projection p ON p.id=f.physical_id")
                    } else {
                        format!("{table} p")
                    },
                    record: if actor {
                        "p.record_id".into()
                    } else {
                        "p.root_record_id".into()
                    },
                    owner: if actor {
                        "p.record_id".into()
                    } else {
                        "p.id".into()
                    },
                    value: format!("{alias}.{column}"),
                    state: format!("{alias}.{column}_state"),
                })
            }
            Binding::UnitPriceGp => {
                let mut relation = Self::for_binding(&Binding::Family {
                    table: "physical_projection",
                    column: "price_per_item_cp",
                    physical_child: false,
                })?;
                relation.value = format!("({} / 100.0)", relation.value);
                Some(relation)
            }
            _ => None,
        }
    }
    fn membership(&self, comparison: &str) -> String {
        format!(
            "r.record_id IN (SELECT {} FROM {} WHERE {}='value' AND ({comparison}))",
            self.record, self.from, self.state
        )
    }
}

fn root_set_relation(descriptor: &Descriptor) -> Option<RootRelation> {
    if matches!(descriptor.binding, Binding::Traits) {
        return Some(RootRelation {
            from: "trait_members t JOIN records p ON p.key=t.record_key AND t.owners_json='[]'"
                .into(),
            record: "p.record_id".into(),
            owner: "p.record_id".into(),
            value: "t.value".into(),
            state: "p.traits_state".into(),
        });
    }
    let Binding::Set {
        parent,
        table,
        owner,
        kind,
    } = &descriptor.binding
    else {
        return None;
    };
    let mut relation = RootRelation::for_binding(parent)?;
    let kind = kind
        .map(|kind| format!(" AND t.kind='{kind}'"))
        .unwrap_or_default();
    relation.from = format!(
        "{} JOIN {table} t ON t.{owner}={}{kind}",
        relation.from, relation.owner,
    );
    Some(relation)
}

pub(crate) fn grouped_root_counts(
    descriptor: &Descriptor,
    eligible: &str,
    values_parameter: &str,
) -> Option<String> {
    if matches!(descriptor.binding, Binding::Common { .. }) {
        let field = bound_field(descriptor, None);
        let guard = applicable(descriptor, format!("({})='value'", field.state));
        return Some(format!(
            "SELECT {value}, COUNT(*) FROM records r WHERE r.record_id IN ({eligible})
               AND {guard} AND ({value}) IN (SELECT value FROM json_each({values_parameter}))
             GROUP BY 1",
            value = field.value,
        ));
    }
    if matches!(descriptor.binding, Binding::Traits) {
        // The eligible query already projects unique record keys with known traits.
        // Start from the requested values in the root trait index.
        return Some(format!(
            "WITH eligible AS MATERIALIZED ({eligible})
             SELECT t.value, COUNT(*)
             FROM trait_members t CROSS JOIN eligible e ON e.key=t.record_key
             WHERE t.owners_json='[]'
               AND t.value IN (SELECT value FROM json_each({values_parameter}))
             GROUP BY t.value"
        ));
    }
    let relation = root_set_relation(descriptor)?;
    let guard = applicable(descriptor, format!("{}='value'", relation.state));
    Some(format!(
        "WITH eligible AS ({eligible})
         SELECT t.value, COUNT(DISTINCT r.record_id)
         FROM {} JOIN records r ON r.record_id={}
         JOIN eligible e ON e.record_id=r.record_id
         WHERE {guard} AND t.value IN (SELECT value FROM json_each({values_parameter}))
         GROUP BY t.value",
        relation.from, relation.record,
    ))
}

fn set_membership(
    descriptor: &Descriptor,
    op: QuerySetMatch,
    values: &[String],
    parameters: &mut Vec<Value>,
) -> Result<Option<String>, crate::IndexError> {
    let Some(relation) = root_set_relation(descriptor) else {
        return Ok(None);
    };
    let membership = |comparison: &str| applicable(descriptor, relation.membership(comparison));
    if op == QuerySetMatch::IncludesAll {
        let checks = values
            .iter()
            .map(|value| {
                let slot = parameter(parameters, Value::Text(value.clone()));
                membership(&format!("t.value={slot}"))
            })
            .collect::<Vec<_>>();
        Ok(Some(format!("({})", checks.join(" AND "))))
    } else {
        let slots = values
            .iter()
            .map(|value| parameter(parameters, Value::Text(value.clone())))
            .collect::<Vec<_>>();
        Ok(Some(membership(&format!(
            "t.value IN ({})",
            slots.join(",")
        ))))
    }
}
