use super::catalog::{Descriptor, descriptor};
use atlas_domain::{
    QueryCompare, QueryError, QueryExpression, QueryFieldType, QueryLimits, QueryLiteral,
    QueryPredicate, QuerySetMatch,
};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct ValidatedQuery {
    pub(super) predicate: QueryPredicate,
    pub(super) clause_ids: HashSet<String>,
}
impl ValidatedQuery {
    pub fn predicate(&self) -> &QueryPredicate {
        &self.predicate
    }
}
pub(crate) fn error(code: &str, message: impl Into<String>, field: Option<&str>) -> QueryError {
    QueryError {
        code: code.to_owned(),
        message: message.into(),
        field: field.map(str::to_owned),
        clause_id: None,
        source_span: None,
    }
}
pub(super) fn numeric_literal(
    number: &serde_json::Number,
) -> Result<rusqlite::types::Value, QueryError> {
    crate::numeric::numeric_value(number).map_err(|e| error("numeric_domain", e.to_string(), None))
}
pub(super) fn literal(d: &Descriptor, value: &QueryLiteral) -> Result<(), QueryError> {
    use QueryFieldType::*;
    match (&d.definition.field_type, value) {
        (String, QueryLiteral::String(value)) => {
            if matches!(
                d.definition.id.as_str(),
                atlas_domain::query::RECORD_KEY
                    | atlas_domain::query::CASTING_PREREQUISITE_SPELL
                    | atlas_domain::query::PROGRESSION_EFFECT_CONTRIBUTOR
            ) && atlas_domain::RecordKey::parse(value).is_err()
            {
                return Err(error(
                    "invalid_record_key",
                    "Use an exact record key",
                    Some(&d.definition.id),
                ));
            }
            if !d.definition.choices.is_empty()
                && !d.definition.choices.contains(value)
                && !(matches!(d.binding, super::catalog::Binding::RootKind)
                    && atlas_domain::root_kind::journal_pack(value).is_some())
            {
                Err(error(
                    "invalid_choice",
                    format!(
                        "{value:?} is not declared for {}; discover allowed choices with atlas filters fields",
                        d.definition.id
                    ),
                    Some(&d.definition.id),
                ))
            } else {
                Ok(())
            }
        }
        (Boolean, QueryLiteral::Boolean(_)) => Ok(()),
        (Number, QueryLiteral::Number(number)) => numeric_literal(number).map(|_| ()),
        _ => Err(error(
            "literal_type",
            format!(
                "{} requires a {:?} literal",
                d.definition.id, d.definition.field_type
            ),
            Some(&d.definition.id),
        )),
    }
}
pub fn validate_query(predicate: &QueryPredicate) -> Result<ValidatedQuery, QueryError> {
    let mut nodes = 0;
    let mut bytes = 0;
    let mut ids = HashSet::new();
    let mut scopes = HashSet::new();
    #[derive(Clone, Copy, Default)]
    struct Scope<'a> {
        collection: Option<&'a str>,
        inside_related: bool,
    }
    fn visit(
        p: &QueryPredicate,
        context: Scope<'_>,
        depth: usize,
        nodes: &mut usize,
        ids: &mut HashSet<String>,
        scopes: &mut HashSet<String>,
        bytes: &mut usize,
    ) -> Result<(), QueryError> {
        let Scope {
            collection: scope,
            inside_related,
        } = context;
        let limits = QueryLimits::default();
        *nodes += 1;
        if *nodes > limits.nodes || depth > limits.depth {
            return Err(error(
                "query_limit",
                "Query exceeds the node/depth limit",
                None,
            ));
        }
        if let Some(id) = &p.clause_id {
            if id.is_empty() || id.len() > 128 || !ids.insert(id.clone()) {
                return Err(error(
                    "clause_id",
                    "Clause IDs must be nonempty, bounded and unique",
                    None,
                ));
            }
            *bytes += id.len();
        }
        let literal_bytes = |v: &QueryLiteral| match v {
            QueryLiteral::String(s) => s.len(),
            QueryLiteral::Number(n) => n.to_string().len(),
            QueryLiteral::Boolean(_) => 5,
        };
        *bytes += match &p.expression {
            QueryExpression::Compare { field, value, .. } => field.len() + literal_bytes(value),
            QueryExpression::In { field, values } => {
                field.len() + values.iter().map(literal_bytes).sum::<usize>()
            }
            QueryExpression::SetMatch { field, values, .. } => {
                field.len() + values.iter().map(String::len).sum::<usize>()
            }
            QueryExpression::StateMatch { field, .. } => field.len(),
            QueryExpression::ProgressionFrom { record_key, .. } => record_key.to_string().len(),
            QueryExpression::ProgressionWith {
                contributor,
                provider,
                ..
            } => {
                contributor.to_string().len()
                    + provider.as_ref().map_or(0, |key| key.to_string().len())
            }
            QueryExpression::Relationship { relationship } => serde_json::to_string(relationship)
                .map_err(|_| error("relationship", "Invalid link selection", None))?
                .len(),
            QueryExpression::Exists {
                collection,
                scope_id,
                ..
            } => collection.len() + scope_id.len(),
            _ => 0,
        };
        if *bytes > limits.source_bytes {
            return Err(error(
                "query_limit",
                "Structured query exceeds the literal/identifier byte budget",
                None,
            ));
        }
        let resolve = |field: &str| {
            descriptor(scope, field)?.ok_or_else(|| {
                error(
                    "unknown_field",
                    format!(
                        "Unsupported field {field:?} in {} scope; use atlas filters fields",
                        scope.unwrap_or("root")
                    ),
                    Some(field),
                )
            })
        };
        let bounded = |n: usize| {
            if n == 0 || n > limits.literal_list {
                Err(error(
                    "literal_list",
                    "Literal lists must contain 1..=128 values",
                    None,
                ))
            } else {
                Ok(())
            }
        };
        let result = (|| match &p.expression {
            QueryExpression::ProgressionWith { .. }
            | QueryExpression::ProgressionContributorAnchor { .. }
            | QueryExpression::ProgressionFrom { .. }
            | QueryExpression::ProgressionFromAnchor { .. } => {
                if scope.is_some() || inside_related {
                    return Err(error(
                        "mixed_scope",
                        "Progression paths apply to result records",
                        None,
                    ));
                }
                if let QueryExpression::ProgressionFrom { link_types, .. }
                | QueryExpression::ProgressionFromAnchor { link_types } = &p.expression
                    && link_types.is_empty()
                {
                    return Err(error(
                        "progression_from",
                        "Choose at least one progression connection type",
                        None,
                    ));
                }
                Ok(())
            }
            QueryExpression::Relationship { relationship } => {
                if scope.is_some() || inside_related {
                    return Err(error(
                        "mixed_scope",
                        "Link conditions apply to records, not collection members",
                        None,
                    ));
                }
                if p.clause_id.is_none() {
                    return Err(error(
                        "clause_id",
                        "Link conditions require a clause ID",
                        None,
                    ));
                }
                let s = &relationship.selection;
                if s.owners.len()>32 || s.field.as_ref().is_some_and(|f|f.len()>512) || s.owners.iter().any(|o|o.collection.len()>512 || matches!(&o.identity,atlas_domain::OwnedContentIdentity::Stable(id) if id.len()>512)) { return Err(error("relationship_selection","Link selection exceeds its address bounds",None)); }
                Ok(())
            }
            QueryExpression::RelatedMatch { predicate, .. } => {
                if scope.is_some() || inside_related {
                    return Err(error(
                        "mixed_scope",
                        "Related filters apply to result records",
                        None,
                    ));
                }
                if p.clause_id.is_none() {
                    return Err(error(
                        "clause_id",
                        "Link conditions require a clause ID",
                        None,
                    ));
                }
                visit(
                    predicate,
                    Scope {
                        collection: None,
                        inside_related: true,
                    },
                    depth + 1,
                    nodes,
                    ids,
                    scopes,
                    bytes,
                )
            }
            QueryExpression::BooleanConstant { .. } => Ok(()),
            QueryExpression::Compare { field, op, value } => {
                let d = resolve(field)?;
                literal(d, value)?;
                let rank_bound =
                    d.supports_rank_bounds() && matches!(op, QueryCompare::Gte | QueryCompare::Lte);
                if d.definition.field_type != QueryFieldType::Number
                    && !matches!(op, QueryCompare::Eq | QueryCompare::Neq)
                    && !rank_bound
                {
                    Err(error(
                        "operator_type",
                        "Only equality/inequality is supported for this field",
                        Some(field),
                    ))
                } else {
                    Ok(())
                }
            }
            QueryExpression::In { field, values } => {
                bounded(values.len())?;
                let d = resolve(field)?;
                if d.definition.field_type != QueryFieldType::String {
                    return Err(error(
                        "operator_type",
                        "In requires a string field",
                        Some(field),
                    ));
                }
                for v in values {
                    literal(d, v)?;
                }
                Ok(())
            }
            QueryExpression::SetMatch { field, op, values } => {
                bounded(values.len())?;
                let d = resolve(field)?;
                if d.definition.field_type != QueryFieldType::Set
                    || (*op == QuerySetMatch::Includes && values.len() != 1)
                {
                    return Err(error(
                        "operator_type",
                        "Set membership requires a set; Includes accepts one literal",
                        Some(field),
                    ));
                }
                for value in values {
                    if !d.definition.choices.is_empty() && !d.definition.choices.contains(value) {
                        return Err(error(
                            "invalid_choice",
                            format!("Undeclared set choice {value:?}"),
                            Some(field),
                        ));
                    }
                }
                Ok(())
            }
            QueryExpression::StateMatch { field, .. } => resolve(field).map(|_| ()),
            QueryExpression::Exists {
                collection,
                scope_id,
                predicate,
            } => {
                if scope.is_some() || (inside_related && collection.starts_with("embedded.")) {
                    return Err(error(
                        "nested_exists",
                        "Nested collection scopes are unsupported",
                        Some(collection),
                    ));
                }
                let d = resolve(collection)?;
                if d.definition.field_type != QueryFieldType::Collection {
                    return Err(error(
                        "operator_type",
                        "Exists requires a selected collection",
                        Some(collection),
                    ));
                }
                if scope_id.is_empty() || scope_id.len() > 128 || !scopes.insert(scope_id.clone()) {
                    return Err(error(
                        "scope_id",
                        "Scope IDs must be nonempty, bounded and unique",
                        Some(collection),
                    ));
                }
                visit(
                    predicate,
                    Scope {
                        collection: Some(collection),
                        ..context
                    },
                    depth + 1,
                    nodes,
                    ids,
                    scopes,
                    bytes,
                )
            }
            QueryExpression::AllOf { children } | QueryExpression::AnyOf { children } => {
                if children.is_empty() {
                    return Err(error(
                        "empty_boolean",
                        "Boolean groups must be nonempty",
                        None,
                    ));
                }
                for child in children {
                    visit(child, context, depth + 1, nodes, ids, scopes, bytes)?;
                }
                Ok(())
            }
            QueryExpression::Not { predicate } => {
                visit(predicate, context, depth + 1, nodes, ids, scopes, bytes)
            }
        })();
        result.map_err(|mut e| {
            if e.clause_id.is_none() {
                e.clause_id = p.clause_id.clone();
            }
            e
        })
    }
    visit(
        predicate,
        Scope::default(),
        0,
        &mut nodes,
        &mut ids,
        &mut scopes,
        &mut bytes,
    )?;
    fn count_links(p: &QueryPredicate) -> usize {
        match &p.expression {
            QueryExpression::Relationship { .. }
            | QueryExpression::RelatedMatch { .. }
            | QueryExpression::ProgressionFrom { .. }
            | QueryExpression::ProgressionWith { .. }
            | QueryExpression::ProgressionContributorAnchor { .. }
            | QueryExpression::ProgressionFromAnchor { .. } => 1,
            QueryExpression::AllOf { children } | QueryExpression::AnyOf { children } => {
                children.iter().map(count_links).sum()
            }
            QueryExpression::Not { predicate } | QueryExpression::Exists { predicate, .. } => {
                count_links(predicate)
            }
            _ => 0,
        }
    }
    if count_links(predicate) > QueryLimits::default().relationship_leaves {
        return Err(error(
            "query_limit",
            "Use at most 16 link or progression conditions",
            None,
        ));
    }
    Ok(ValidatedQuery {
        predicate: predicate.clone(),
        clause_ids: ids,
    })
}
