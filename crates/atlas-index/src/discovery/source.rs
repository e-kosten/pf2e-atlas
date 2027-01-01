//! Contextual facets operate on named projections and exact counterfactual sets.
use crate::query::{
    catalog::{Binding, Descriptor, descriptor, descriptors},
    compiler::{CompiledPredicate, bound_field, compile_node, member_relation},
    validation::error,
};
use crate::{
    IndexError,
    query::{ValidatedQuery, validate_query},
};
use atlas_domain::query::{
    CASTING_PREREQUISITE_SPELL, PROGRESSION_EFFECT_CONTRIBUTOR, PROGRESSION_EFFECT_TARGET,
};
use atlas_domain::{
    FacetUnavailableReason, QueryFacetOutcome, QueryVocabulary, QueryVocabularyBasis,
    QueryVocabularyOption, RecordKey,
    query::{
        QueryCompare, QueryExpression, QueryFieldState, QueryFieldType, QueryLiteral,
        QueryPredicate, QuerySetMatch,
    },
    query_discovery::{QueryFieldCounts, QueryStateCount, QueryValueOption, QueryValueOptions},
};
use rusqlite::{Connection, params_from_iter, types::Value};
use std::collections::{BTreeMap, BTreeSet};

/// Structured discovery may restrict eligibility to an explicit record-key scope.
#[derive(Debug, Clone, Default)]
pub struct QueryFacetContext {
    pub eligible_keys: Option<Vec<RecordKey>>,
}
#[derive(Debug, Clone)]
pub struct QueryValuesRequest {
    pub only_matching: bool,
    pub field: String,
    pub clause_id: Option<String>,
    pub query: ValidatedQuery,
    pub context: QueryFacetContext,
    pub text: Option<String>,
    pub offset: usize,
    pub limit: usize,
}
#[derive(Debug, Clone)]
pub struct QueryCountsRequest {
    pub field: String,
    pub clause_id: Option<String>,
    pub query: ValidatedQuery,
    pub context: QueryFacetContext,
}
#[derive(Debug, Clone)]
pub struct QueryValueCountsRequest {
    pub field: String,
    pub clause_id: Option<String>,
    pub query: ValidatedQuery,
    pub context: QueryFacetContext,
    pub values: Vec<QueryLiteral>,
}
#[derive(Debug, Clone)]
pub struct QueryVocabularyRequest {
    pub field: String,
    pub eligible_keys: Option<Vec<RecordKey>>,
    pub text: Option<String>,
    pub offset: usize,
    pub limit: usize,
    pub selected_values: Vec<QueryLiteral>,
}

/// Validate value discovery before optional capability classification or model work.
pub fn validate_value_discovery(
    field_id: &str,
    offset: usize,
    limit: usize,
    text: Option<&str>,
) -> Result<(), IndexError> {
    if limit == 0 || limit > 200 || offset > 100_000 {
        return Err(error(
            "discovery_limit",
            "Value discovery requires limit 1..=200 and bounded offset",
            Some(field_id),
        )
        .into());
    }
    if text.is_some_and(|text| text.len() > atlas_domain::QueryLimits::default().source_bytes) {
        return Err(error(
            "discovery_limit",
            "Vocabulary search text exceeds the bounded request size",
            Some(field_id),
        )
        .into());
    }
    let d = field(field_id)?;
    if matches!(
        d.definition.field_type,
        QueryFieldType::Number | QueryFieldType::Collection
    ) {
        return Err(error(
            "discovery_type",
            "Use availability/numeric statistics or scoped member values for this field",
            Some(field_id),
        )
        .into());
    }
    Ok(())
}
fn compile_eligibility(
    reader: Option<&crate::SqliteIndexReader>,
    query: &ValidatedQuery,
    context: &QueryFacetContext,
) -> Result<CompiledPredicate, IndexError> {
    let (expression, parameters) = crate::read_units::eligible_record_predicate_sql(
        query,
        context.eligible_keys.as_deref(),
        reader,
        crate::query::RootScope::Broad,
    )?;
    Ok(CompiledPredicate {
        expression,
        parameters,
        proofs: Vec::new(),
    })
}

pub fn query_field_definition(
    id: &str,
) -> Result<&'static atlas_domain::QueryFieldDefinition, IndexError> {
    Ok(&field(id)?.definition)
}

fn field(id: &str) -> Result<&'static crate::query::catalog::Descriptor, IndexError> {
    descriptors()?
        .iter()
        .find(|d| d.definition.id == id)
        .ok_or_else(|| {
            error(
                "unknown_field",
                format!("Unsupported field {id}; use atlas filters fields"),
                Some(id),
            )
            .into()
        })
}
fn scalar_literal(value: Value) -> Result<QueryLiteral, IndexError> {
    match value {
        Value::Integer(i) => Ok(QueryLiteral::Number(i.into())),
        Value::Real(f) => serde_json::Number::from_f64(f)
            .map(QueryLiteral::Number)
            .ok_or_else(|| IndexError::Invalid("nonfinite facet value".into())),
        Value::Text(s) => Ok(QueryLiteral::String(s)),
        _ => Err(IndexError::Invalid("unexpected facet value type".into())),
    }
}
fn occurrences(d: &crate::query::catalog::Descriptor) -> Result<(String, String), IndexError> {
    match d.definition.scope.as_deref() {
        None => Ok(("records r WHERE ".to_owned(), String::new())),
        Some(scope) => {
            let collection = descriptor(None, scope)?
                .ok_or_else(|| IndexError::Invalid("missing catalog collection".into()))?;
            let applicable = crate::query::compiler::family_applicability(collection, None)
                .map(|guard| format!("({guard}) AND "))
                .unwrap_or_default();
            Ok((
                format!(
                    "records r, {} AND {applicable}",
                    member_relation(collection, None, "c")?
                ),
                scope.to_owned(),
            ))
        }
    }
}
pub(crate) fn field_counts(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    request: &QueryCountsRequest,
) -> Result<QueryFacetOutcome<QueryFieldCounts>, IndexError> {
    let id = &request.field;
    let d = field(id)?;

    let (query, member) = if let Some(clause_id) = &request.clause_id {
        let (base, _, member) = match remove_clause(&request.query, clause_id, d)? {
            QueryFacetOutcome::Available { value } => value,
            QueryFacetOutcome::Unavailable { reason } => {
                return Ok(QueryFacetOutcome::Unavailable { reason });
            }
        };
        (base, member)
    } else {
        (request.query.clone(), None)
    };
    let (from, _) = occurrences(d)?;
    let mut compiled = compile_eligibility(reader, &query, &request.context)?;
    let b = bound_field(d, d.definition.scope.as_deref());
    let member = member
        .as_ref()
        .map(|p| {
            compile_node(
                p,
                d.definition.scope.as_deref(),
                None,
                &mut compiled.parameters,
            )
        })
        .transpose()?
        .unwrap_or_else(|| "1".to_owned());
    let sql = format!(
        "SELECT {},COUNT(*),COUNT(DISTINCT r.record_id) FROM {from} ({}) AND ({member}) GROUP BY 1",
        b.state, compiled.expression
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement
        .query_map(params_from_iter(&compiled.parameters), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut states = Vec::new();
    for state in [
        QueryFieldState::Value,
        QueryFieldState::Missing,
        QueryFieldState::Null,
        QueryFieldState::Invalid,
        QueryFieldState::NotApplicable,
    ] {
        let counts = rows.iter().find(|r| r.0 == state.as_str());
        states.push(QueryStateCount {
            state,
            occurrences: counts.map(|r| r.1).unwrap_or(0),
            distinct_roots: counts.map(|r| r.2).unwrap_or(0),
        });
    }
    let (minimum, maximum) = if d.definition.field_type == QueryFieldType::Number {
        let sql = format!(
            "SELECT MIN({}),MAX({}) FROM {from} ({}) AND ({member}) AND ({})='value'",
            b.value, b.value, compiled.expression, b.state
        );
        connection
            .query_row(&sql, params_from_iter(&compiled.parameters), |r| {
                Ok((r.get::<_, Value>(0)?, r.get::<_, Value>(1)?))
            })
            .map(|(min, max)| {
                fn number(v: Value) -> Option<serde_json::Number> {
                    match v {
                        Value::Integer(i) => Some(i.into()),
                        Value::Real(f) => serde_json::Number::from_f64(f),
                        _ => None,
                    }
                }
                (number(min), number(max))
            })?
    } else {
        (None, None)
    };
    Ok(QueryFacetOutcome::Available {
        value: QueryFieldCounts {
            field: id.to_owned(),
            counting_scope: d
                .definition
                .scope
                .clone()
                .unwrap_or_else(|| "root".to_owned()),
            states,
            exhaustive: true,
            count_basis: "clause-removed eligible source roots".to_owned(),
            minimum,
            maximum,
        },
    })
}

type RemovedClause = (ValidatedQuery, QueryPredicate, Option<QueryPredicate>);
fn remove_clause(
    query: &ValidatedQuery,
    id: &str,
    expected: &crate::query::catalog::Descriptor,
) -> Result<QueryFacetOutcome<RemovedClause>, IndexError> {
    use atlas_domain::{QuerySelfExclusion, exclude_query_selection};
    // Validate the addressed leaf even when its context cannot supply suggestions.
    let (target, scope) =
        atlas_domain::addressed_query_clause(query.predicate(), id).ok_or_else(|| {
            error(
                "clause_id",
                "The target clause ID does not exist in the request",
                Some(&expected.definition.id),
            )
        })?;
    if scope != expected.definition.scope.as_deref() {
        return Err(error(
            "facet_target_scope",
            "The target condition does not use the requested field scope",
            Some(&expected.definition.id),
        )
        .into());
    }
    let actual = match &target.expression {
        QueryExpression::Compare { field, .. }
        | QueryExpression::In { field, .. }
        | QueryExpression::SetMatch { field, .. }
        | QueryExpression::StateMatch { field, .. } => field,
        _ => {
            return Err(error(
                "facet_target_type",
                "Facet target must be a field clause",
                Some(&expected.definition.id),
            )
            .into());
        }
    };
    if actual != &expected.definition.path {
        return Err(error(
            "facet_target_field",
            "The target condition does not use the requested field",
            Some(&expected.definition.id),
        )
        .into());
    }
    let selector = if scope.is_none() {
        QuerySelfExclusion::RootField(&expected.definition.path)
    } else {
        QuerySelfExclusion::Clause(id)
    };
    let outcome = exclude_query_selection(query.predicate(), selector).ok_or_else(|| {
        error(
            "clause_id",
            "The target clause ID does not exist in the request",
            Some(&expected.definition.id),
        )
    })?;
    match outcome {
        QueryFacetOutcome::Unavailable { reason } => Ok(QueryFacetOutcome::Unavailable { reason }),
        QueryFacetOutcome::Available { value } => {
            if scope.is_some()
                && matches!(
                    &target.expression,
                    QueryExpression::SetMatch {
                        op: QuerySetMatch::ExcludesAny,
                        ..
                    } | QueryExpression::Compare {
                        op: QueryCompare::Neq,
                        ..
                    }
                )
            {
                return Ok(QueryFacetOutcome::Unavailable {
                    reason: FacetUnavailableReason::NegativeCondition,
                });
            }
            Ok(QueryFacetOutcome::Available {
                value: (
                    validate_query(&value.predicate)?,
                    target.clone(),
                    value.member,
                ),
            })
        }
    }
}
/// The same supported self-exclusion used by counts/values supplies search's
/// clause-removed candidate universe. Physical SQL bindings stay private.
pub fn facet_base_query(
    field_id: &str,
    clause_id: Option<&str>,
    query: &ValidatedQuery,
) -> Result<QueryFacetOutcome<ValidatedQuery>, IndexError> {
    let descriptor = field(field_id)?;

    match clause_id {
        Some(id) => Ok(remove_clause(query, id, descriptor)?.map(|(base, _, _)| base)),
        None => Ok(QueryFacetOutcome::Available {
            value: query.clone(),
        }),
    }
}
fn root_field_context(p: &QueryPredicate, field: &str) -> Option<QueryPredicate> {
    match atlas_domain::exclude_query_selection(
        p,
        atlas_domain::QuerySelfExclusion::RootField(field),
    ) {
        Some(QueryFacetOutcome::Available { value }) => Some(value.predicate),
        Some(QueryFacetOutcome::Unavailable { .. }) => None,
        None => Some(p.clone()),
    }
}
fn replace_clause(p: &QueryPredicate, id: &str, replacement: &QueryPredicate) -> QueryPredicate {
    if p.clause_id.as_deref() == Some(id) {
        return replacement.clone();
    }
    let mut p = p.clone();
    p.expression = match p.expression {
        QueryExpression::AllOf { children } => QueryExpression::AllOf {
            children: children
                .iter()
                .map(|p| replace_clause(p, id, replacement))
                .collect(),
        },
        QueryExpression::AnyOf { children } => QueryExpression::AnyOf {
            children: children
                .iter()
                .map(|p| replace_clause(p, id, replacement))
                .collect(),
        },
        QueryExpression::Not { predicate } => QueryExpression::Not {
            predicate: Box::new(replace_clause(&predicate, id, replacement)),
        },
        QueryExpression::Exists {
            collection,
            scope_id,
            predicate,
        } => QueryExpression::Exists {
            collection,
            scope_id,
            predicate: Box::new(replace_clause(&predicate, id, replacement)),
        },
        other => other,
    };
    p
}
fn candidate_clause(
    d: &crate::query::catalog::Descriptor,
    value: &QueryLiteral,
) -> Result<QueryPredicate, IndexError> {
    Ok(QueryPredicate::new(
        if d.definition.field_type == QueryFieldType::Set {
            let QueryLiteral::String(value) = value else {
                return Err(error(
                    "literal_type",
                    "Set vocabulary selections must be strings",
                    Some(&d.definition.id),
                )
                .into());
            };
            QueryExpression::SetMatch {
                field: d.definition.path.clone(),
                op: QuerySetMatch::Includes,
                values: vec![value.clone()],
            }
        } else {
            QueryExpression::Compare {
                field: d.definition.path.clone(),
                op: QueryCompare::Eq,
                value: value.clone(),
            }
        },
    ))
}
fn selected(target: Option<&QueryPredicate>) -> Vec<QueryLiteral> {
    match target.map(|p| &p.expression) {
        Some(QueryExpression::Compare { value, .. }) => vec![value.clone()],
        Some(QueryExpression::In { values, .. }) => values.clone(),
        Some(QueryExpression::SetMatch { values, .. }) => {
            values.iter().cloned().map(QueryLiteral::String).collect()
        }
        _ => Vec::new(),
    }
}
fn kind_counts(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    query: &ValidatedQuery,
    context: &QueryFacetContext,
) -> Result<std::collections::BTreeMap<String, u64>, IndexError> {
    let (eligible, params) =
        crate::read_units::eligible_sql(query, context.eligible_keys.as_deref(), reader)?;
    crate::query::root_kind::counts(connection, &eligible, &params)
}

fn kind_options(
    field: &Descriptor,
    base: &ValidatedQuery,
    values: Vec<QueryLiteral>,
    selected: &[QueryLiteral],
    counts: &std::collections::BTreeMap<String, u64>,
) -> Result<Vec<QueryValueOption>, IndexError> {
    values
        .into_iter()
        .map(|value| {
            // Preserve the same counterfactual byte/depth/node limits as other fields,
            // including for selections retained outside the window of matching values.
            validate_query(&QueryPredicate::new(QueryExpression::AllOf {
                children: vec![base.predicate().clone(), candidate_clause(field, &value)?],
            }))?;
            let count = match &value {
                QueryLiteral::String(id) => counts.get(id).copied().unwrap_or_default(),
                _ => 0,
            };
            Ok(QueryValueOption {
                selected: selected.contains(&value),
                value,
                distinct_roots: count,
            })
        })
        .collect()
}

/// Validate every requested literal before optional discovery availability.
pub fn validate_value_counts(field_id: &str, values: &[QueryLiteral]) -> Result<(), IndexError> {
    validate_value_discovery(field_id, 0, 1, None)?;
    if values.len() > atlas_domain::QueryLimits::default().literal_list {
        return Err(error(
            "discovery_limit",
            "Too many values for contextual counts",
            Some(field_id),
        )
        .into());
    }
    let d = field(field_id)?;
    for value in values {
        let candidate = candidate_clause(d, value)?;
        let candidate = if let Some(scope) = &d.definition.scope {
            QueryPredicate::new(QueryExpression::Exists {
                collection: scope.clone(),
                scope_id: "count-value".into(),
                predicate: Box::new(candidate),
            })
        } else {
            candidate
        };
        validate_query(&candidate)?;
    }
    Ok(())
}
pub(crate) fn field_value_counts(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    request: &QueryValueCountsRequest,
) -> Result<QueryFacetOutcome<QueryValueOptions>, IndexError> {
    validate_value_counts(&request.field, &request.values)?;
    let d = field(&request.field)?;

    let (base, target, member) =
        match facet_value_context(&request.query, request.clause_id.as_deref(), d)? {
            QueryFacetOutcome::Available { value } => value,
            QueryFacetOutcome::Unavailable { reason } => {
                return Ok(QueryFacetOutcome::Unavailable { reason });
            }
        };

    let mut values = Vec::new();
    for value in &request.values {
        if !values.contains(value) {
            values.push(value.clone());
        }
    }
    let total_values = values.len() as u64;
    let clause_id = request.clause_id.as_deref();
    let selection = selected(target.as_ref());
    let options = if !values.is_empty() && is_grouped_string_member(d) {
        validate_member_replacements(d, &request.query, clause_id, &values)?;
        let counts = grouped_member_counts(
            connection,
            reader,
            d,
            &base,
            &request.context,
            member.as_ref(),
        )?;
        string_count_options(values, &selection, &counts)
    } else {
        count_options(
            (connection, reader),
            d,
            &request.query,
            clause_id,
            &request.context,
            values,
            &selection,
        )?
    };
    Ok(QueryFacetOutcome::Available {
        value: QueryValueOptions {
            field: request.field.clone(),
            options,
            total_values,
            exhaustive: true,
            count_basis: "exact counterfactual displayed roots".into(),
        },
    })
}
fn replacement_query(
    d: &Descriptor,
    query: &ValidatedQuery,
    clause_id: Option<&str>,
    root_base: Option<&QueryPredicate>,
    value: &QueryLiteral,
) -> Result<ValidatedQuery, IndexError> {
    let candidate = candidate_clause(d, value)?;
    let predicate = if let Some(base) = root_base {
        QueryPredicate::new(QueryExpression::AllOf {
            children: vec![base.clone(), candidate],
        })
    } else if let Some(id) = clause_id {
        replace_clause(query.predicate(), id, &candidate)
    } else {
        let candidate = if let Some(scope) = &d.definition.scope {
            QueryPredicate::new(QueryExpression::Exists {
                collection: scope.clone(),
                scope_id: "discovery-option".to_owned(),
                predicate: Box::new(candidate),
            })
        } else {
            candidate
        };
        QueryPredicate::new(QueryExpression::AllOf {
            children: vec![query.predicate().clone(), candidate],
        })
    };
    Ok(validate_query(&predicate)?)
}

type FacetValueContext = (
    ValidatedQuery,
    Option<QueryPredicate>,
    Option<QueryPredicate>,
);

fn facet_value_context(
    query: &ValidatedQuery,
    clause_id: Option<&str>,
    d: &Descriptor,
) -> Result<QueryFacetOutcome<FacetValueContext>, IndexError> {
    match clause_id {
        Some(id) => {
            Ok(remove_clause(query, id, d)?
                .map(|(base, target, member)| (base, Some(target), member)))
        }
        None => Ok(QueryFacetOutcome::Available {
            value: (query.clone(), None, None),
        }),
    }
}

fn is_grouped_string_member(d: &Descriptor) -> bool {
    matches!(
        d.binding,
        Binding::PrerequisiteMember { .. } | Binding::OutcomeMember { .. }
    ) && d.definition.field_type == QueryFieldType::String
}

fn grouped_member_counts(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    d: &Descriptor,
    base: &ValidatedQuery,
    context: &QueryFacetContext,
    member: Option<&QueryPredicate>,
) -> Result<BTreeMap<String, u64>, IndexError> {
    let mut compiled = compile_eligibility(reader, base, context)?;
    let (from, _) = occurrences(d)?;
    let field = bound_field(d, d.definition.scope.as_deref());
    let member = member
        .map(|predicate| {
            compile_node(
                predicate,
                d.definition.scope.as_deref(),
                None,
                &mut compiled.parameters,
            )
        })
        .transpose()?
        .unwrap_or_else(|| "1".to_owned());
    // The self-excluded root query preserves other collection clauses. Applying
    // the remaining member predicate here keeps the value and its rank or
    // modifier on the same member, even if multiple members match a root.
    let sql = format!(
        "SELECT {value}, COUNT(DISTINCT r.record_id) FROM {from} ({eligible}) AND ({member})
         AND ({state})='value' AND ({value}) IS NOT NULL GROUP BY 1",
        value = field.value,
        eligible = compiled.expression,
        state = field.state,
    );
    Ok(connection
        .prepare(&sql)?
        .query_map(params_from_iter(&compiled.parameters), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?)
}

fn validate_member_replacements(
    d: &Descriptor,
    query: &ValidatedQuery,
    clause_id: Option<&str>,
    values: &[QueryLiteral],
) -> Result<(), IndexError> {
    // A grouped read does not bypass limits on the replacement predicate.
    for value in values {
        replacement_query(d, query, clause_id, None, value)?;
    }
    Ok(())
}

fn string_count_options(
    values: Vec<QueryLiteral>,
    selected: &[QueryLiteral],
    counts: &BTreeMap<String, u64>,
) -> Vec<QueryValueOption> {
    values
        .into_iter()
        .map(|value| {
            let count = match &value {
                QueryLiteral::String(value) => counts.get(value).copied().unwrap_or_default(),
                _ => 0,
            };
            QueryValueOption {
                selected: selected.contains(&value),
                value,
                distinct_roots: count,
            }
        })
        .collect()
}

fn count_options(
    (connection, reader): (&Connection, Option<&crate::SqliteIndexReader>),
    d: &crate::query::catalog::Descriptor,
    query: &ValidatedQuery,
    clause_id: Option<&str>,
    context: &QueryFacetContext,
    values: Vec<QueryLiteral>,
    selected: &[QueryLiteral],
) -> Result<Vec<QueryValueOption>, IndexError> {
    let root_base = if clause_id.is_some() && d.definition.scope.is_none() {
        Some(
            root_field_context(query.predicate(), &d.definition.path).ok_or_else(|| {
                IndexError::Invalid("option counts require a validated facet context".into())
            })?,
        )
    } else {
        None
    };
    if matches!(d.binding, Binding::RootKind) {
        let base = match root_base {
            Some(base) => validate_query(&base)?,
            None => query.clone(),
        };
        let counts = kind_counts(connection, reader, &base, context)?;
        return kind_options(d, &base, values, selected, &counts);
    }
    let with_choice =
        |value: &QueryLiteral| replacement_query(d, query, clause_id, root_base.as_ref(), value);
    let grouped_traits =
        matches!(d.binding, Binding::Traits) && d.definition.scope.is_none() && values.len() > 1;
    let grouped_strings = matches!(d.binding, Binding::Common { .. })
        && d.definition.scope.is_none()
        && d.definition.field_type == QueryFieldType::String
        && values.len() > 1;
    if (d.definition.id == "actions" && !values.is_empty()) || grouped_traits || grouped_strings {
        // Keep the same per-choice validation limits while sharing the database scan.
        for value in &values {
            with_choice(value)?;
        }
        let base = match root_base {
            Some(base) => validate_query(&base)?,
            None => query.clone(),
        };
        let keys = context.eligible_keys.as_deref();
        let (eligible, mut parameters) = if grouped_traits {
            let (mut eligible, parameters) =
                crate::read_units::eligible_record_keys_sql(&base, keys, reader)?;
            let state = bound_field(d, None).state;
            eligible.push_str(&format!(" AND ({state})='value'"));
            (eligible, parameters)
        } else {
            crate::read_units::eligible_sql(&base, keys, reader)?
        };
        let slot = format!("?{}", parameters.len() + 1);
        parameters.push(Value::Text(serde_json::to_string(&values)?));
        let sql = crate::query::grouped_root_counts(d, &eligible, &slot).ok_or_else(|| {
            IndexError::Invalid(format!(
                "{} requires a grouped root binding",
                d.definition.id
            ))
        })?;
        let counts = connection
            .prepare(&sql)?
            .query_map(params_from_iter(&parameters), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        return Ok(string_count_options(values, selected, &counts));
    }
    let mut options = Vec::new();
    for value in values {
        let accepted = with_choice(&value)?;
        let (eligible, parameters) =
            crate::read_units::eligible_sql(&accepted, context.eligible_keys.as_deref(), reader)?;
        let sql = format!("WITH matches AS ({eligible}) SELECT COUNT(*) FROM matches");
        let count =
            connection.query_row(&sql, params_from_iter(&parameters), |r| r.get::<_, u64>(0))?;
        options.push(QueryValueOption {
            selected: selected.contains(&value),
            value,
            distinct_roots: count,
        });
    }
    Ok(options)
}
// Search both the stored identifier and the words shown in the Base Type picker.
fn matching_display_names(
    connection: &Connection,
    field: &Descriptor,
    text: &str,
) -> Result<BTreeSet<String>, IndexError> {
    if matches!(field.binding, Binding::RootKind) {
        let mut matching = BTreeSet::new();
        for (id, label) in crate::query::root_kind::pack_choices(connection)? {
            if label.to_lowercase().contains(text) {
                matching.insert(id);
            }
        }
        if "companion".contains(text) {
            matching.insert("familiar".into());
        }
        if "all journals".contains(text) {
            matching.insert("journal".into());
        }
        return Ok(matching);
    }
    if field.definition.path != "actions" {
        return Ok(BTreeSet::new());
    }
    let mut statement = connection.prepare(
        "SELECT key,name FROM records WHERE pack_id='bestiary-ability-glossary-srd' AND name_state='value'",
    )?;
    let names = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut matching = BTreeSet::new();
    for row in names {
        let (key, name) = row?;
        if name.to_lowercase().contains(text) {
            matching.insert(key);
        }
    }
    Ok(matching)
}

fn matches_value_text(
    path: &str,
    value: &QueryLiteral,
    text: &str,
    display_names: &BTreeSet<String>,
) -> bool {
    match value {
        QueryLiteral::String(value) => {
            if display_names.contains(value) {
                return true;
            }
            let value = value.to_lowercase();
            value.contains(text)
                || (matches!(path, "physical.base_type" | "kind")
                    && value.replace(['-', '_'], " ").contains(text))
        }
        QueryLiteral::Boolean(value) => value.to_string().contains(text),
        QueryLiteral::Number(_) => false,
    }
}

// Every eligible root is a potential Record choice. Apply both name and
// key search in SQLite and pass only this page to label resolution.
fn record_page(
    connection: &Connection,
    mut eligible: CompiledPredicate,
    text: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<(Vec<QueryLiteral>, u64), IndexError> {
    if let Some(text) = text {
        let slot = eligible.parameters.len() + 1;
        eligible
            .parameters
            .push(Value::Text(atlas_domain::normalize_record_name(text)));
        eligible.expression.push_str(&format!(
            " AND (instr(r.name_lookup_key, ?{slot}) OR instr(lower(r.key), ?{slot}))"
        ));
    }
    let sql = format!(
        "WITH matches AS (
             SELECT r.key, coalesce(r.name_lookup_key, lower(r.key)) AS title
             FROM records r WHERE {}
         ), page AS (SELECT * FROM matches ORDER BY title, key LIMIT ? OFFSET ?)
         SELECT total, page.key FROM (SELECT count(*) AS total FROM matches)
         LEFT JOIN page ON true ORDER BY page.title, page.key",
        eligible.expression
    );
    eligible
        .parameters
        .extend([Value::Integer(limit as i64), Value::Integer(offset as i64)]);
    let mut statement = connection.prepare(&sql)?;
    let mut rows = statement.query(params_from_iter(&eligible.parameters))?;
    let mut page = Vec::new();
    let mut total = 0;
    while let Some(row) = rows.next()? {
        total = row.get(0)?;
        if let Some(key) = row.get::<_, Option<String>>(1)? {
            page.push(QueryLiteral::String(key));
        }
    }
    Ok((page, total))
}

// Search titles before paging, but leave literal identity and case intact.
// Effect targets also include capability tokens with no associated record.
fn record_choice_values(
    connection: &Connection,
    field: &str,
    values: &mut Vec<QueryLiteral>,
    selected: &[QueryLiteral],
    text: Option<&str>,
) -> Result<(), IndexError> {
    let keys =
        serde_json::to_string(values).map_err(|error| IndexError::Invalid(error.to_string()))?;
    let mut statement = connection.prepare(
        "SELECT r.key, r.name FROM json_each(?1) keys JOIN records r ON r.key=keys.value
         WHERE r.document_kind='Item' AND r.name_state='value'
           AND (r.source_type='spell'
                OR (NOT ?2 AND ((r.pack_id='classfeatures' AND r.source_type='feat')
                             OR (r.pack_id='actionspf2e' AND r.source_type='action'))))",
    )?;
    let spells = field == CASTING_PREREQUISITE_SPELL;
    let names = statement
        .query_map(rusqlite::params![keys, spells], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?.to_lowercase(),
            ))
        })?
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    if let Some(text) = text {
        let text = text.to_lowercase();
        values.retain(|value| {
            selected.contains(value)
                || matches!(value, QueryLiteral::String(key)
                if key.to_lowercase().contains(&text)
                    || names.get(key).is_some_and(|name| name.contains(&text)))
        });
    }
    values.sort_by_cached_key(|value| match value {
        QueryLiteral::String(key) => {
            let name = names.get(key);
            (
                spells && name.is_none(),
                name.cloned().unwrap_or_else(|| key.to_lowercase()),
                key.clone(),
            )
        }
        _ => (true, String::new(), String::new()),
    });
    Ok(())
}

pub(crate) fn field_values(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    request: &QueryValuesRequest,
) -> Result<QueryFacetOutcome<QueryValueOptions>, IndexError> {
    validate_value_discovery(
        &request.field,
        request.offset,
        request.limit,
        request.text.as_deref(),
    )?;
    let d = field(&request.field)?;

    let clause_id = request.clause_id.as_deref();
    let (base, target, member) = match facet_value_context(&request.query, clause_id, d)? {
        QueryFacetOutcome::Available { value } => value,
        QueryFacetOutcome::Unavailable { reason } => {
            return Ok(QueryFacetOutcome::Unavailable { reason });
        }
    };
    let kind_counts = matches!(d.binding, Binding::RootKind)
        .then(|| kind_counts(connection, reader, &base, &request.context))
        .transpose()?;
    let member_counts = is_grouped_string_member(d)
        .then(|| {
            grouped_member_counts(
                connection,
                reader,
                d,
                &base,
                &request.context,
                member.as_ref(),
            )
        })
        .transpose()?;
    let selected = selected(target.as_ref());
    let (mut page, total_values) = if request.field == atlas_domain::query::RECORD_KEY {
        record_page(
            connection,
            compile_eligibility(reader, &base, &request.context)?,
            request.text.as_deref(),
            request.offset,
            request.limit,
        )?
    } else {
        let mut values = match kind_counts.as_ref().or(member_counts.as_ref()) {
            Some(counts) => counts.keys().cloned().map(QueryLiteral::String).collect(),
            None => enumerate_values(
                connection,
                reader,
                d,
                &base,
                &request.context,
                member.as_ref(),
            )?,
        };
        if kind_counts.is_some() && !request.only_matching {
            for id in crate::query::root_kind::pack_choices(connection)?.into_keys() {
                let value = QueryLiteral::String(id);
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        // Closed choices absent from this artifact and selected absent open values
        // remain discoverable rather than being silently erased by row enumeration.
        for value in d
            .definition
            .choices
            .iter()
            .filter(|_| !request.only_matching)
            .cloned()
            .map(QueryLiteral::String)
            .chain(
                if d.definition.field_type == QueryFieldType::Boolean && !request.only_matching {
                    vec![QueryLiteral::Boolean(false), QueryLiteral::Boolean(true)]
                } else {
                    vec![]
                },
            )
            .chain(selected.iter().cloned())
        {
            if !values.contains(&value) {
                values.push(value);
            }
        }
        if matches!(
            request.field.as_str(),
            CASTING_PREREQUISITE_SPELL | PROGRESSION_EFFECT_TARGET | PROGRESSION_EFFECT_CONTRIBUTOR
        ) {
            record_choice_values(
                connection,
                &request.field,
                &mut values,
                &selected,
                request.text.as_deref(),
            )?;
        } else {
            super::value_order::sort_values(&d.definition.path, &mut values);
            if let Some(text) = &request.text {
                let text = text.to_lowercase();
                let display_names = matching_display_names(connection, d, &text)?;
                values.retain(|value| {
                    selected.contains(value)
                        || (matches!(value, QueryLiteral::String(_))
                            && matches_value_text(&d.definition.path, value, &text, &display_names))
                });
            }
        }
        let total_values = values.len() as u64;
        let page = values
            .into_iter()
            .skip(request.offset)
            .take(request.limit)
            .collect::<Vec<_>>();
        (page, total_values)
    };
    // Selected options are state, not merely a page of suggestions. Retain them
    // even when text search or pagination would otherwise hide them.
    for value in &selected {
        if !page.contains(value) {
            page.push(value.clone());
        }
    }
    let options = if let Some(counts) = kind_counts {
        kind_options(d, &base, page, &selected, &counts)?
    } else if let Some(counts) = member_counts {
        validate_member_replacements(d, &request.query, clause_id, &page)?;
        string_count_options(page, &selected, &counts)
    } else {
        count_options(
            (connection, reader),
            d,
            &request.query,
            clause_id,
            &request.context,
            page,
            &selected,
        )?
    };
    Ok(QueryFacetOutcome::Available {
        value: QueryValueOptions {
            field: request.field.clone(),
            options,
            total_values,
            exhaustive: true,
            count_basis: if request.clause_id.is_some() {
                "exact counterfactual displayed roots"
            } else {
                "unscoped value enumeration with active root eligibility"
            }
            .to_owned(),
        },
    })
}

pub(crate) fn matching_field_values(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    field_id: &str,
    query: &ValidatedQuery,
) -> Result<Vec<QueryLiteral>, IndexError> {
    enumerate_values(
        connection,
        reader,
        field(field_id)?,
        query,
        &QueryFacetContext::default(),
        None,
    )
}

fn enumerate_values(
    connection: &Connection,
    reader: Option<&crate::SqliteIndexReader>,
    d: &crate::query::catalog::Descriptor,
    base: &ValidatedQuery,
    context: &QueryFacetContext,
    member: Option<&QueryPredicate>,
) -> Result<Vec<QueryLiteral>, IndexError> {
    if matches!(d.binding, Binding::RootKind) {
        return Ok(kind_counts(connection, reader, base, context)?
            .into_keys()
            .map(QueryLiteral::String)
            .collect());
    }
    let mut compiled = compile_eligibility(reader, base, context)?;
    let (from, _) = occurrences(d)?;
    let b = crate::query::compiler::query_field(
        d,
        d.definition.scope.as_deref(),
        reader,
        &mut compiled.parameters,
    )?;
    let member = member
        .map(|p| {
            compile_node(
                p,
                d.definition.scope.as_deref(),
                None,
                &mut compiled.parameters,
            )
        })
        .transpose()?
        .unwrap_or_else(|| "1".to_owned());
    // SQLite has no LATERAL subqueries. A correlated json_group_array carries
    // the finite relational values to json_each without parsing source bodies.
    let values_expr = if d.definition.field_type == QueryFieldType::Set {
        format!(
            "(SELECT json_group_array(t.value) FROM {})",
            member_relation(d, d.definition.scope.as_deref(), "t")?
        )
    } else {
        format!("json_array({})", b.value)
    };
    let sql = format!(
        "WITH known AS (SELECT {values_expr} AS values_json FROM {from} ({}) AND ({member}) AND ({})='value') SELECT DISTINCT v.value FROM known,json_each(known.values_json) v ORDER BY v.value",
        compiled.expression, b.state
    );
    let mut statement = connection.prepare(&sql)?;
    let values = statement
        .query_map(params_from_iter(&compiled.parameters), |r| {
            r.get::<_, Value>(0)
        })?
        .map(|r| {
            scalar_literal(r?).map(|v| {
                if d.definition.field_type == QueryFieldType::Boolean {
                    match v {
                        QueryLiteral::Number(n) => QueryLiteral::Boolean(n.as_i64() == Some(1)),
                        other => other,
                    }
                } else {
                    v
                }
            })
        })
        .collect::<Result<Vec<_>, IndexError>>()?;

    Ok(values)
}

pub(crate) fn field_vocabulary(
    connection: &Connection,
    request: &QueryVocabularyRequest,
) -> Result<QueryVocabulary, IndexError> {
    validate_value_discovery(
        &request.field,
        request.offset,
        request.limit,
        request.text.as_deref(),
    )?;
    let d = field(&request.field)?;
    if request.selected_values.len() > atlas_domain::QueryLimits::default().literal_list {
        return Err(error(
            "discovery_limit",
            "Too many selected vocabulary values",
            Some(&request.field),
        )
        .into());
    }
    // The shared predicate validator remains the literal/choice authority, also
    // for member fields. A vocabulary request has no query to discard.
    let candidate = QueryPredicate::new(QueryExpression::AllOf {
        children: request
            .selected_values
            .iter()
            .map(|value| candidate_clause(d, value))
            .collect::<Result<_, _>>()?,
    });
    let candidate = if let Some(scope) = &d.definition.scope {
        QueryPredicate::new(QueryExpression::Exists {
            collection: scope.clone(),
            scope_id: "vocabulary-selection".into(),
            predicate: Box::new(candidate),
        })
    } else {
        candidate
    };
    if !request.selected_values.is_empty() {
        validate_query(&candidate)?;
    }
    let base = validate_query(&QueryPredicate::boolean(true))?;
    let context = QueryFacetContext {
        eligible_keys: request.eligible_keys.clone(),
    };
    let (page, total_values) = if request.field == atlas_domain::query::RECORD_KEY {
        record_page(
            connection,
            compile_eligibility(None, &base, &context)?,
            request.text.as_deref(),
            request.offset,
            request.limit,
        )?
    } else {
        let mut values = enumerate_values(connection, None, d, &base, &context, None)?;
        if matches!(
            request.field.as_str(),
            CASTING_PREREQUISITE_SPELL | PROGRESSION_EFFECT_TARGET | PROGRESSION_EFFECT_CONTRIBUTOR
        ) {
            record_choice_values(
                connection,
                &request.field,
                &mut values,
                &[],
                request.text.as_deref(),
            )?;
        } else {
            if let Some(text) = &request.text {
                let text = text.to_lowercase();
                let display_names = matching_display_names(connection, d, &text)?;
                values.retain(|value| {
                    matches_value_text(&d.definition.path, value, &text, &display_names)
                });
            }
            super::value_order::sort_values(&d.definition.path, &mut values);
        }
        let total_values = values.len() as u64;
        let page = values
            .into_iter()
            .skip(request.offset)
            .take(request.limit)
            .collect();
        (page, total_values)
    };
    let options = page
        .into_iter()
        .map(|value| QueryVocabularyOption { value })
        .collect();
    let mut selected_values = Vec::new();
    for value in &request.selected_values {
        if !selected_values.contains(value) {
            selected_values.push(value.clone());
        }
    }
    Ok(QueryVocabulary {
        field: request.field.clone(),
        options,
        selected_values,
        total_values,
        basis: if request.eligible_keys.is_some() {
            QueryVocabularyBasis::ProductKeyScope
        } else {
            QueryVocabularyBasis::ProductArtifact
        },
    })
}
