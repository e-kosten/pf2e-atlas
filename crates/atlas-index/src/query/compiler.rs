//! SQL identifiers are selected exclusively from the compiled catalog.
use super::{
    catalog::{Binding, Descriptor, descriptor},
    validation::{ValidatedQuery, numeric_literal},
};
use atlas_domain::{QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch};
use atlas_foundry_model::generated::reference_definitions::SENSE_RULES;
use rusqlite::types::Value;

mod award_proofs;
pub use award_proofs::{AwardProof, has_award_filter};

#[derive(Debug, Clone)]
pub(crate) struct CompiledPredicate {
    pub expression: String,
    pub parameters: Vec<Value>,
    pub proofs: Vec<(String, String)>,
}
#[derive(Debug, Clone)]
pub(crate) struct BoundField {
    pub value: String,
    pub state: String,
    pub owner_id: String,
}

fn source_alias(scope: Option<&str>) -> &'static str {
    if scope.is_some() { "c" } else { "r" }
}
fn family_field(table: &str, column: &str, physical_child: bool, scope: Option<&str>) -> String {
    if table == "actor_projection" {
        return format!(
            "(SELECT p.{column} FROM actor_projection p WHERE p.record_id=r.record_id)"
        );
    }
    let owner = if super::catalog::is_embedded_scope(scope) {
        "actor_item_id=c.id"
    } else {
        "root_record_id=r.record_id"
    };
    if physical_child {
        format!(
            "(SELECT f.{column} FROM {table} f JOIN physical_projection p ON p.id=f.physical_id WHERE p.{owner})"
        )
    } else {
        format!("(SELECT p.{column} FROM {table} p WHERE p.{owner})")
    }
}
pub(crate) fn bound_field(d: &Descriptor, scope: Option<&str>) -> BoundField {
    fn binding(b: &Binding, scope: Option<&str>) -> BoundField {
        let a = source_alias(scope);
        match b {
            Binding::RootKind => BoundField {
                value: super::root_kind::CLASSIFICATION_SQL.into(),
                state: super::root_kind::field_state(),
                owner_id: "r.record_id".into(),
            },
            Binding::Common { column, known } => {
                let value = if *column == "pack_label" {
                    "(SELECT p.label FROM packs p WHERE p.pack_id=r.pack_id)".to_owned()
                } else {
                    format!("{a}.{column}")
                };
                BoundField {
                    value,
                    state: if *known {
                        "'value'".to_owned()
                    } else {
                        format!("{a}.{column}_state")
                    },
                    owner_id: if scope.is_some() {
                        "c.id"
                    } else {
                        "r.record_id"
                    }
                    .to_owned(),
                }
            }
            Binding::Family {
                table,
                column,
                physical_child,
            } => BoundField {
                value: family_field(table, column, *physical_child, scope),
                state: family_field(table, &format!("{column}_state"), *physical_child, scope),
                owner_id: if *table == "actor_projection" {
                    "r.record_id".to_owned()
                } else {
                    family_field(
                        if *physical_child {
                            "physical_projection"
                        } else {
                            table
                        },
                        "id",
                        false,
                        scope,
                    )
                },
            },
            Binding::Set { parent, .. } | Binding::Collection { parent, .. } => {
                binding(parent, scope)
            }
            Binding::Embedded { .. } => binding(
                &Binding::Family {
                    table: "actor_projection",
                    column: "items",
                    physical_child: false,
                },
                None,
            ),
            Binding::EmbeddedKind { members } => {
                let cases = members
                    .iter()
                    .filter_map(|m| {
                        atlas_record::source_record::source_family_record_kind(m)
                            .map(|k| format!("WHEN '{m}' THEN '{}'", k.as_str()))
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let value = if cases.is_empty() {
                    "NULL".to_owned()
                } else {
                    format!("CASE c.source_type {cases} ELSE NULL END")
                };
                BoundField {
                    state: format!(
                        "CASE WHEN c.source_type_state!='value' THEN c.source_type_state WHEN ({value}) IS NULL THEN 'not_applicable' ELSE 'value' END"
                    ),
                    value,
                    owner_id: "c.id".to_owned(),
                }
            }
            Binding::UnitPriceGp => {
                let mut result = binding(
                    &Binding::Family {
                        table: "physical_projection",
                        column: "price_per_item_cp",
                        physical_child: false,
                    },
                    scope,
                );
                result.value = format!("({} / 100.0)", result.value);
                result
            }
            Binding::Member { column } => BoundField {
                value: format!("c.{column}"),
                state: format!("c.{column}_state"),
                owner_id: "c.id".to_owned(),
            },
            Binding::Prerequisites(_)
            | Binding::ProficiencyGrants
            | Binding::ProgressionEffects
            | Binding::HasProgression => BoundField {
                value: "NULL".to_owned(),
                state: "'value'".to_owned(),
                owner_id: "r.record_id".to_owned(),
            },
            // Use the unique award address. A target can have multiple
            // contributors, including under a single provider and decision.
            Binding::OutcomeMember {
                column: "contributor",
            } => {
                let value = "(SELECT input.key FROM progression_edges a
                    JOIN records input ON input.record_id=a.contributor_record_id
                    WHERE a.kind='award' AND c.operation='deferred_grant'
                    AND a.owner_record_id=c.owner_record_id AND a.grant_part=c.grant_part
                    AND a.step_index=c.step_index AND a.effect_index=c.effect_index
                    AND a.member_index=c.member_index)";
                BoundField {
                    value: value.into(),
                    state: format!("CASE WHEN {value} IS NULL THEN 'missing' ELSE 'value' END"),
                    owner_id: "c.owner_record_id".into(),
                }
            }
            Binding::OutcomeMember { column } => {
                let value = if *column == "rank" {
                    let ranks = atlas_record::source_record::PROFICIENCY_RANKS
                        .iter()
                        .enumerate()
                        .skip(1)
                        .map(|(rank, label)| format!("WHEN {rank} THEN '{label}'"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("CASE c.rank {ranks} END")
                } else {
                    format!("c.{column}")
                };
                BoundField {
                    value,
                    state: if matches!(*column, "level" | "earliest_level" | "spell_benefit") {
                        format!("CASE WHEN c.{column} IS NULL THEN 'missing' ELSE 'value' END")
                    } else {
                        "'value'".into()
                    },
                    owner_id: "c.owner_record_id".into(),
                }
            }
            Binding::PrerequisiteMember { column } => {
                let value = format!("json_extract(c.value, '$.{column}')");
                let state = if matches!(*column, "spell" | "access" | "category") {
                    format!("CASE WHEN {value} IS NULL THEN 'missing' ELSE 'value' END")
                } else {
                    "'value'".to_owned()
                };
                BoundField {
                    value,
                    state,
                    owner_id: "c.id".to_owned(),
                }
            }
            Binding::Traits => binding(
                &Binding::Common {
                    column: "traits",
                    known: false,
                },
                scope,
            ),
            Binding::Cantrip => BoundField {
                value: format!(
                    "EXISTS(SELECT 1 FROM {} AND t.value='cantrip')",
                    trait_relation("t", scope)
                ),
                state: format!("{a}.traits_state"),
                owner_id: if scope.is_some() {
                    "c.id"
                } else {
                    "r.record_id"
                }
                .to_owned(),
            },
            Binding::HasPrerequisites | Binding::HasDependents => BoundField {
                value: match b {
                    Binding::HasPrerequisites => crate::progression::HAS_PREREQUISITES,
                    _ => crate::progression::HAS_PREREQUISITE_DEPENDENTS,
                }
                .into(),
                state: "'value'".into(),
                owner_id: "r.record_id".into(),
            },
            // Reuse audience-admitted, nonempty prepared sections. An owned
            // spell or ability does not stand in for its parent's description.
            Binding::HasDescription => BoundField {
                value: concat!(
                    "EXISTS(SELECT 1 FROM selected_sections s WHERE s.record_id=r.record_id AND (",
                    "(s.owners_json='[]' AND s.role IN ('description','ability') ",
                    "AND (r.document_kind!='Item' OR s.field_path='/system/description/value')) ",
                    "OR (r.document_kind='JournalEntry' AND s.role='journal_text')))"
                )
                .into(),
                state: "'value'".into(),
                owner_id: "r.record_id".into(),
            },
            Binding::LevelOrRank => BoundField {
                value: format!(
                    "CASE WHEN r.source_type='spell' THEN {} ELSE r.level END",
                    family_field("spell_projection", "rank", false, None)
                ),
                state: format!(
                    "CASE WHEN r.source_type='spell' THEN {} ELSE r.level_state END",
                    family_field("spell_projection", "rank_state", false, None)
                ),
                owner_id: "r.record_id".to_owned(),
            },
            Binding::SpellDuration { unit, maximum } => spell_duration(unit, *maximum),
            Binding::SpellCastActions => BoundField {
                value: "NULL".into(),
                state: format!(
                    "coalesce({},'missing')",
                    family_field("spell_projection", "cast_actions_state", false, None)
                ),
                owner_id: spell_owner(),
            },
            Binding::SpellDefenses { saves_only } => {
                let owner_id = spell_owner();
                let excluded = non_defense_members(*saves_only);
                let state = family_field("spell_projection", "recorded_defense_state", false, None);
                BoundField {
                    value: "NULL".into(),
                    state: format!(
                        "CASE coalesce({state},'missing') WHEN 'value' THEN
                           CASE WHEN EXISTS(SELECT 1 FROM spell_filter_defenses s
                             WHERE s.spell_id={owner_id} AND s.value NOT IN ({excluded}) AND s.matches IS NOT NULL)
                             THEN 'value' ELSE 'invalid' END
                           ELSE coalesce({state},'missing') END"
                    ),
                    owner_id,
                }
            }
            Binding::SpellDamageTypes => BoundField {
                value: "NULL".into(),
                state: spell_effect_state(&spell_effect(
                    "e.damage AND e.type IS NOT NULL",
                    "e.damage AND (e.type IS NOT NULL OR NULL)",
                )),
                owner_id: spell_owner(),
            },
            Binding::SpellEffect { kind } => {
                let value = spell_effect(&format!("e.{kind}"), &format!("e.{kind}"));
                BoundField {
                    state: spell_effect_state(&value),
                    value,
                    owner_id: spell_owner(),
                }
            }
            Binding::Duration { unit } => {
                let unit_state =
                    family_field("effect_projection", "duration_unit_state", false, scope);
                let unit_value = family_field("effect_projection", "duration_unit", false, scope);
                BoundField {
                    value: family_field("effect_projection", "duration_value", false, scope),
                    state: format!(
                        "CASE WHEN {unit_state}!='value' THEN {unit_state} WHEN {unit_value}='{unit}' THEN {} ELSE 'not_applicable' END",
                        family_field("effect_projection", "duration_value_state", false, scope)
                    ),
                    owner_id: family_field("effect_projection", "id", false, scope),
                }
            }
        }
    }
    let mut result = binding(&d.binding, scope);
    if let Some(guard) = family_applicability(d, scope) {
        result.state = format!(
            "CASE WHEN {guard} THEN {} ELSE 'not_applicable' END",
            result.state
        );
    }
    result
}
fn spell_owner() -> String {
    family_field("spell_projection", "id", false, None)
}

fn non_defense_members(saves_only: bool) -> &'static str {
    if saves_only {
        "'ac','no_defense'"
    } else {
        "'no_save'"
    }
}

fn spell_duration(unit: &str, maximum: bool) -> BoundField {
    let kind = family_field("spell_projection", "duration_kind", false, None);
    let kind_state = family_field("spell_projection", "duration_kind_state", false, None);
    let expected = if maximum { "maximum" } else { "fixed" };
    let value = if let Some(divisor) = atlas_record::spell_filters::elapsed_seconds(unit) {
        let seconds = family_field("spell_projection", "duration_seconds", false, None);
        format!("({seconds} / {divisor}.0)")
    } else {
        let calendar_unit = family_field("spell_projection", "duration_calendar_unit", false, None);
        let amount = family_field("spell_projection", "duration_calendar_amount", false, None);
        format!("CASE WHEN {calendar_unit}='{unit}' THEN {amount} END")
    };
    BoundField {
        state: format!(
            "CASE WHEN coalesce({kind_state},'missing')<>'value' THEN coalesce({kind_state},'missing')
             WHEN {kind}='{expected}' AND ({value}) IS NOT NULL THEN 'value' ELSE 'not_applicable' END"
        ),
        value,
        owner_id: spell_owner(),
    }
}

fn spell_effect(witness: &str, completeness: &str) -> String {
    let owner = spell_owner();
    format!(
        "CASE WHEN EXISTS(SELECT 1 FROM spell_filter_effects e WHERE e.spell_id={owner} AND ({witness}) IS TRUE) THEN 1
              WHEN {owner} IS NULL OR EXISTS(SELECT 1 FROM spell_filter_effects e
                WHERE e.spell_id={owner} AND ({completeness}) IS NULL) THEN NULL ELSE 0 END"
    )
}

fn spell_effect_state(value: &str) -> String {
    format!("CASE WHEN ({value}) IS NULL THEN 'missing' ELSE 'value' END")
}

pub(crate) fn family_applicability(d: &Descriptor, scope: Option<&str>) -> Option<String> {
    (!d.definition.family_types.is_empty()).then(|| {
        let families = d
            .definition
            .family_types
            .iter()
            .map(|family| format!("'{family}'"))
            .collect::<Vec<_>>()
            .join(",");
        format!("{}.source_type IN ({families})", source_alias(scope))
    })
}
fn outcome_operation(binding: &Binding, alias: &str) -> Option<String> {
    match binding {
        Binding::ProficiencyGrants => Some(format!(
            "{alias}.operation IN ('proficiency_floor','proficiency_increase')"
        )),
        Binding::ProgressionEffects => {
            let operations = crate::progression_outcomes::EFFECT_OPERATIONS.join("','");
            Some(format!("{alias}.operation IN ('{operations}')"))
        }
        _ => None,
    }
}

/// Both eligibility and nullable truth bind the same single occurrence.
/// The outer record alias is attached only by the correlated form.
pub(super) struct ProjectedMembers {
    pub owner: String,
    pub relation: String,
}

pub(super) fn projected_members(d: &Descriptor, alias: &str) -> Option<ProjectedMembers> {
    if let Binding::Prerequisites(kind) = d.binding {
        return Some(ProjectedMembers {
            owner: "leaf.target_record_id".into(),
            relation: format!(
                "progression_edges leaf CROSS JOIN json_each(leaf.search_members_json) {alias}
                 WHERE leaf.kind='prerequisite' AND leaf.search_family='{}'",
                kind.family()
            ),
        });
    }
    let operation = outcome_operation(&d.binding, alias)?;
    Some(ProjectedMembers {
        owner: format!("{alias}.owner_record_id"),
        relation: format!("progression_outcomes {alias} WHERE {operation}"),
    })
}

pub(crate) fn member_relation(
    d: &Descriptor,
    scope: Option<&str>,
    alias: &str,
) -> Result<String, crate::IndexError> {
    if let Binding::Embedded { members } = &d.binding {
        let types = members
            .iter()
            .map(|s| format!("'{s}'"))
            .collect::<Vec<_>>()
            .join(",");
        return Ok(format!(
            "actor_items {alias} WHERE {alias}.record_id=r.record_id AND ({alias}.source_type_state!='value' OR {alias}.source_type IN ({types}))"
        ));
    }
    if matches!(d.binding, Binding::Traits) {
        return Ok(trait_relation(alias, scope));
    }
    if let Some(members) = projected_members(d, alias) {
        return Ok(format!(
            "{} AND {}=r.record_id",
            members.relation, members.owner
        ));
    }
    if matches!(d.binding, Binding::SpellCastActions) {
        return Ok(format!(
            "spell_filter_cast_actions {alias} WHERE {alias}.spell_id={} AND {alias}.matches=1",
            spell_owner()
        ));
    }
    if let Binding::SpellDefenses { saves_only } = d.binding {
        let extra = if saves_only {
            "'ac','no_defense'"
        } else {
            "'no_save'"
        };
        return Ok(format!(
            "spell_filter_defenses {alias} WHERE {alias}.spell_id={} AND {alias}.matches=1 AND {alias}.value NOT IN ({extra})",
            spell_owner()
        ));
    }
    if matches!(d.binding, Binding::SpellDamageTypes) {
        return Ok(format!(
            "(SELECT spell_id,type AS value FROM spell_filter_effects WHERE damage=1 AND type IS NOT NULL) {alias}
             WHERE {alias}.spell_id={}",
            spell_owner()
        ));
    }
    let (parent, table, owner, kind) = match &d.binding {
        Binding::Set {
            parent,
            table,
            owner,
            kind,
        }
        | Binding::Collection {
            parent,
            table,
            owner,
            kind,
        } => (parent, table, owner, kind),
        _ => {
            return Err(crate::IndexError::Invalid(
                "compiler collection binding is inconsistent with validated catalog".into(),
            ));
        }
    };
    let parent_descriptor = Descriptor {
        definition: d.definition.clone(),
        binding: (**parent).clone(),
    };
    let parent_id = bound_field(&parent_descriptor, scope).owner_id;
    Ok(format!(
        "{table} {alias} WHERE {alias}.{owner}={parent_id}{}",
        kind.map(|k| format!(" AND {alias}.kind='{k}'"))
            .unwrap_or_default()
    ))
}
fn trait_relation(alias: &str, scope: Option<&str>) -> String {
    let owners = if scope.is_some() {
        "json_array(json(c.owner_selector_json))"
    } else {
        "'[]'"
    };
    format!("trait_members {alias} WHERE {alias}.record_key=r.key AND {alias}.owners_json={owners}")
}
pub(super) fn comparison_operator(op: QueryCompare) -> &'static str {
    match op {
        QueryCompare::Eq => "=",
        QueryCompare::Neq => "!=",
        QueryCompare::Lt => "<",
        QueryCompare::Lte => "<=",
        QueryCompare::Gt => ">",
        QueryCompare::Gte => ">=",
    }
}
pub(crate) fn parameter(parameters: &mut Vec<Value>, value: Value) -> String {
    parameters.push(value);
    format!("?{}", parameters.len())
}
pub(super) fn scalar(value: &QueryLiteral) -> Result<Value, crate::IndexError> {
    Ok(match value {
        QueryLiteral::String(v) => Value::Text(v.clone()),
        QueryLiteral::Boolean(v) => Value::Integer(i64::from(*v)),
        QueryLiteral::Number(v) => numeric_literal(v)?,
    })
}
pub(crate) fn compile_predicate(
    query: &ValidatedQuery,
    reader: Option<&crate::SqliteIndexReader>,
) -> Result<CompiledPredicate, crate::IndexError> {
    let mut parameters = Vec::new();
    let tree = compile_tree(query.predicate(), None, reader, &mut parameters)?;
    let mut proofs = Vec::new();
    tree.positive_leaves(true, "1", &mut |predicate, guard, truth| {
        if matches!(predicate.expression, QueryExpression::Relationship { .. })
            && let Some(id) = &predicate.clause_id
        {
            proofs.push((id.clone(), format!("({guard}) AND ({truth}) IS TRUE")));
        }
    });
    let expression = tree.truth;
    Ok(CompiledPredicate {
        expression: format!("(r.document_kind!='Macro' AND ({expression}))"),
        parameters,
        proofs,
    })
}
#[derive(Clone, Copy)]
enum BooleanNode {
    All,
    Any,
    Not,
    Leaf,
}
struct CompiledTruth<'a> {
    truth: String,
    kind: BooleanNode,
    children: Vec<CompiledTruth<'a>>,
    predicate: &'a QueryPredicate,
}
impl<'a> CompiledTruth<'a> {
    fn positive_leaves(
        &self,
        required: bool,
        guard: &str,
        visit: &mut impl FnMut(&'a QueryPredicate, &str, &str),
    ) {
        match self.kind {
            BooleanNode::Not => self.children[0].positive_leaves(!required, guard, visit),
            BooleanNode::All | BooleanNode::Any => {
                for child in &self.children {
                    let alternative = matches!(self.kind, BooleanNode::All) && !required
                        || matches!(self.kind, BooleanNode::Any) && required;
                    let guard = if alternative {
                        format!(
                            "({guard}) AND ({}) IS {}",
                            child.truth,
                            if required { "TRUE" } else { "FALSE" }
                        )
                    } else {
                        guard.into()
                    };
                    child.positive_leaves(required, &guard, visit);
                }
            }
            BooleanNode::Leaf => {
                if required {
                    visit(self.predicate, guard, &self.truth);
                }
            }
        }
    }
}
/// Return the shared columns and corresponding membership expressions for
/// a batch of root spell predicates. The caller materializes the columns
/// with records as r and their unique spell projection as s.
pub(crate) fn compile_spell_domains<'a>(
    predicates: impl Iterator<Item = &'a QueryPredicate>,
    reader: &crate::SqliteIndexReader,
    parameters: &mut Vec<Value>,
) -> Result<(String, String), crate::IndexError> {
    // A rank restriction or tradition can recur inside dozens of mixed
    // gift alternatives. Project each distinct Search clause once, then
    // combine the nullable results with the original SQL operators.
    fn project(p: &QueryPredicate, clauses: &mut Vec<QueryPredicate>) -> String {
        let (children, op) = match &p.expression {
            QueryExpression::AllOf { children } => (children, " AND "),
            QueryExpression::AnyOf { children } => (children, " OR "),
            _ => {
                let i = clauses.iter().position(|q| q == p).unwrap_or_else(|| {
                    clauses.push(p.clone());
                    clauses.len() - 1
                });
                return format!("c{i}");
            }
        };
        let terms = children
            .iter()
            .map(|child| project(child, clauses))
            .collect::<Vec<_>>();
        format!("({})", terms.join(op))
    }
    let mut clauses = Vec::new();
    let mut domains = Vec::new();
    for predicate in predicates {
        let query =
            super::validate_query(predicate).map_err(|e| crate::IndexError::Invalid(e.message))?;
        domains.push(format!(
            "{} IS TRUE",
            project(query.predicate(), &mut clauses)
        ));
    }
    let mut columns = Vec::new();
    for (i, clause) in clauses.iter().enumerate() {
        // Spell rank is NULL exactly when unavailable. Use the joined
        // column instead of reopening a cursor for every rank bound.
        let filter = match &clause.expression {
            QueryExpression::Compare { field, op, value } if field == "spell.rank" => {
                let operand = parameter(parameters, scalar(value)?);
                format!("s.rank {} {operand}", comparison_operator(*op))
            }
            _ => compile_node(clause, None, Some(reader), parameters)?,
        };
        columns.push(format!("({filter}) AS c{i}"));
    }
    Ok((columns.join(","), domains.join(",")))
}

pub(crate) fn compile_node(
    p: &QueryPredicate,
    scope: Option<&str>,
    reader: Option<&crate::SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<String, crate::IndexError> {
    Ok(compile_tree(p, scope, reader, parameters)?.truth)
}

pub(crate) fn query_field(
    descriptor: &Descriptor,
    scope: Option<&str>,
    reader: Option<&crate::SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<BoundField, crate::IndexError> {
    let mut field = bound_field(descriptor, scope);
    if matches!(descriptor.binding, Binding::HasProgression) {
        field.value = crate::progression_availability::compile_has_progression(reader, parameters)?;
    }
    Ok(field)
}

fn comparison_field(
    d: &Descriptor,
    scope: Option<&str>,
    reader: Option<&crate::SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<BoundField, crate::IndexError> {
    let mut field = query_field(d, scope, reader, parameters)?;
    if scope == Some("senses") && d.definition.path == "acuity" {
        let defaults = SENSE_RULES
            .iter()
            .filter_map(|(sense, acuity, _)| {
                acuity.map(|acuity| format!("WHEN '{sense}' THEN '{acuity}'"))
            })
            .collect::<Vec<_>>()
            .join(" ");
        if defaults.is_empty() {
            return Ok(field);
        }
        let default = format!("CASE c.type {defaults} ELSE NULL END");
        let missing = "c.type_state='value' AND c.acuity_state IN ('missing','null')";
        field.value = format!("CASE WHEN {missing} THEN ({default}) ELSE c.acuity END");
        field.state = format!(
            "CASE WHEN {missing} AND ({default}) IS NOT NULL THEN 'value' ELSE c.acuity_state END"
        );
    }
    Ok(field)
}

fn compile_tree<'a>(
    p: &'a QueryPredicate,
    scope: Option<&str>,
    reader: Option<&crate::SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<CompiledTruth<'a>, crate::IndexError> {
    let mut children_trees = Vec::new();
    let guarded = |state: String, value: String| {
        // Always-present fields (in particular a projected outcome subject)
        // can use their index directly. SQL NULL still propagates unchanged.
        if state == "'value'" && matches!(scope, Some("proficiency_grants" | "progression_effects"))
        {
            return value;
        }
        format!("CASE WHEN ({state})='value' THEN ({value}) ELSE NULL END")
    };
    let truth = match &p.expression {
        QueryExpression::ProgressionContributorAnchor { role } => {
            let role = role.as_str();
            format!(
                "r.record_id IN (SELECT contributor_record_id FROM progression_edges
                WHERE contributor_record_id IS NOT NULL AND kind='award' AND role='{role}')"
            )
        }
        QueryExpression::ProgressionWith {
            contributor,
            provider,
            role,
        } => {
            let role = role.as_str();
            let input = parameter(parameters, contributor.to_string().into());
            let source = provider
                .as_ref()
                .map(|key| {
                    let key = parameter(parameters, key.to_string().into());
                    format!(" AND source_record_id=(SELECT record_id FROM records WHERE key={key})")
                })
                .unwrap_or_default();
            format!(
                "r.record_id IN (SELECT target_record_id FROM progression_edges
                WHERE contributor_record_id=(SELECT record_id FROM records WHERE key={input})
                  AND kind='award' AND role='{role}'{source})"
            )
        }
        QueryExpression::ProgressionFromAnchor { link_types } => {
            crate::progression_paths::compile_progression_from_anchor(
                reader, link_types, parameters,
            )?
        }
        QueryExpression::ProgressionFrom {
            record_key,
            link_types,
            mode,
        } => crate::progression_paths::compile_progression_from(
            reader, record_key, link_types, *mode, parameters,
        )?,
        QueryExpression::Relationship { relationship } => {
            crate::relationship_query::compile_relationship(relationship, parameters)?
        }
        QueryExpression::RelatedMatch {
            direction,
            include_contents,
            predicate,
        } => {
            let related = compile_tree(predicate, None, reader, parameters)?.truth;
            crate::relationship_query::compile_related_match(
                *direction,
                *include_contents,
                &related,
            )
        }
        QueryExpression::BooleanConstant { value } => if *value { "1" } else { "0" }.to_owned(),
        QueryExpression::Compare { field, op, value } if scope.is_none() && field == "kind" => {
            let membership = super::root_kind::matches(std::slice::from_ref(value), parameters)?;
            if *op == QueryCompare::Neq {
                format!("NOT ({membership})")
            } else {
                membership
            }
        }
        QueryExpression::In { field, values } if scope.is_none() && field == "kind" => {
            super::root_kind::matches(values, parameters)?
        }
        QueryExpression::Compare { field, op, value } => {
            let d = checked_descriptor(scope, field)?;
            let b = comparison_field(d, scope, reader, parameters)?;
            let operand = parameter(parameters, scalar(value)?);
            let (left, right) = if d.supports_rank_bounds()
                && matches!(op, QueryCompare::Gte | QueryCompare::Lte)
            {
                // The catalog lists proficiency ranks in game order. Keep the
                // string literals for equality, membership and discovery.
                let arms = d
                    .definition
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(index, rank)| format!("WHEN '{rank}' THEN {index}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                (
                    format!("CASE {} {arms} END", b.value),
                    format!("CASE {operand} {arms} END"),
                )
            } else {
                (b.value, operand)
            };
            let comparison = guarded(
                b.state,
                format!("{left} {} {right}", comparison_operator(*op)),
            );
            if scope == Some("senses") && field == "range" {
                let unlimited_types = SENSE_RULES
                    .iter()
                    .filter(|(_, _, unlimited)| *unlimited)
                    .map(|(sense, _, _)| format!("'{sense}'"))
                    .collect::<Vec<_>>()
                    .join(",");
                // Unlimited outranks every finite literal. Keep authored availability intact.
                let result = i32::from(matches!(
                    op,
                    QueryCompare::Gt | QueryCompare::Gte | QueryCompare::Neq
                ));
                format!(
                    "CASE WHEN c.type_state='value' AND c.range_state IN ('missing','null')
                     AND c.type IN ({unlimited_types}) THEN {result} ELSE ({comparison}) END"
                )
            } else {
                comparison
            }
        }
        QueryExpression::In { field, values } => {
            let b = comparison_field(checked_descriptor(scope, field)?, scope, reader, parameters)?;
            let values = values
                .iter()
                .map(|v| Ok(parameter(parameters, scalar(v)?)))
                .collect::<Result<Vec<_>, crate::IndexError>>()?
                .join(",");
            guarded(b.state, format!("{} IN ({values})", b.value))
        }
        QueryExpression::StateMatch { field, state } => {
            let b = bound_field(checked_descriptor(scope, field)?, scope);
            format!(
                "({})={}",
                b.state,
                parameter(parameters, Value::Text(state.as_str().to_owned()))
            )
        }
        QueryExpression::SetMatch { field, op, values } => {
            let d = checked_descriptor(scope, field)?;
            let b = bound_field(d, scope);
            let checks = values
                .iter()
                .map(|value| {
                    let parameter = parameter(parameters, Value::Text(value.clone()));
                    Ok(match d.binding {
                        Binding::SpellCastActions => format!(
                            "(SELECT t.matches FROM spell_filter_cast_actions t WHERE t.spell_id={} AND t.value={parameter})",
                            b.owner_id
                        ),
                        Binding::SpellDefenses { .. } => format!(
                            "(SELECT t.matches FROM spell_filter_defenses t WHERE t.spell_id={} AND t.value={parameter})",
                            spell_owner()
                        ),
                        Binding::SpellDamageTypes => {
                            let expression = format!("e.damage AND e.type={parameter}");
                            spell_effect(&expression, &expression)
                        }
                        _ => format!(
                            "EXISTS(SELECT 1 FROM {} AND t.value={parameter})",
                            member_relation(d, scope, "t")?,
                        ),
                    })
                })
                .collect::<Result<Vec<_>, crate::IndexError>>()?;
            let check = checks.join(if *op == QuerySetMatch::IncludesAll {
                " AND "
            } else {
                " OR "
            });
            let check = if *op == QuerySetMatch::ExcludesAny {
                format!("NOT ({check})")
            } else {
                check
            };
            if matches!(d.binding, Binding::SpellDamageTypes) {
                check
            } else {
                guarded(b.state, check)
            }
        }
        QueryExpression::Exists {
            collection,
            predicate,
            ..
        } => {
            let d = checked_descriptor(None, collection)?;
            let state = bound_field(d, None).state;
            let relation = member_relation(d, None, "c")?;
            let child = compile_tree(predicate, Some(collection), reader, parameters)?.truth;
            let child = if matches!(d.binding, Binding::Embedded { .. }) {
                format!("CASE WHEN c.source_type_state='value' THEN ({child}) ELSE NULL END")
            } else {
                child
            };
            if outcome_operation(&d.binding, "c").is_some() {
                // Negation means no indexed opportunity matched. A missing
                // stage threshold cannot establish a level-specific match.
                format!(
                    "CASE WHEN ({state})='value' THEN EXISTS(SELECT 1 FROM {relation} AND ({child}) IS TRUE) ELSE NULL END"
                )
            } else {
                // The true witness wins regardless of child order or other unknown
                // witnesses, matching CEL specification rather than cel's interpreter.
                format!(
                    "CASE WHEN ({state}) IS NOT 'value' THEN NULL WHEN EXISTS(SELECT 1 FROM {relation} AND ({child}) IS TRUE) THEN 1 WHEN EXISTS(SELECT 1 FROM {relation} AND ({child}) IS NULL) THEN NULL ELSE 0 END"
                )
            }
        }
        QueryExpression::AllOf { children } | QueryExpression::AnyOf { children } => {
            let op = if matches!(p.expression, QueryExpression::AllOf { .. }) {
                " AND "
            } else {
                " OR "
            };
            format!(
                "({})",
                children
                    .iter()
                    .map(|c| {
                        let tree = compile_tree(c, scope, reader, parameters)?;
                        let truth = tree.truth.clone();
                        children_trees.push(tree);
                        Ok::<_, crate::IndexError>(truth)
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .join(op)
            )
        }
        QueryExpression::Not { predicate } => {
            let tree = compile_tree(predicate, scope, reader, parameters)?;
            let truth = format!("NOT ({})", tree.truth);
            children_trees.push(tree);
            truth
        }
    };
    let kind = match &p.expression {
        QueryExpression::AllOf { .. } => BooleanNode::All,
        QueryExpression::AnyOf { .. } => BooleanNode::Any,
        QueryExpression::Not { .. } => BooleanNode::Not,
        _ => BooleanNode::Leaf,
    };
    Ok(CompiledTruth {
        truth,
        kind,
        children: children_trees,
        predicate: p,
    })
}
pub(super) fn checked_descriptor(
    scope: Option<&str>,
    field: &str,
) -> Result<&'static Descriptor, crate::IndexError> {
    descriptor(scope, field)?.ok_or_else(|| {
        crate::IndexError::Invalid(format!(
            "validated field {field} is absent from compiled catalog"
        ))
    })
}

/// Native copper retains the stored per-item numeric domain for ordering and display projection.
pub(crate) fn bound_unit_price_cp() -> Result<BoundField, crate::IndexError> {
    let mut field = bound_field(
        super::catalog::descriptor(None, "physical.unit_price_gp")?.ok_or_else(|| {
            crate::IndexError::Invalid("unit-price binding is unavailable".into())
        })?,
        None,
    );
    field.value = family_field("physical_projection", "price_per_item_cp", false, None);
    Ok(field)
}
