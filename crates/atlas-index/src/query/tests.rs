use super::compiler::compile_predicate;
use super::*;
use atlas_domain::query::*;
use rusqlite::{Connection, params_from_iter, types::Value};
use serde_json::json;
fn available<T: std::fmt::Debug>(outcome: atlas_domain::QueryFacetOutcome<T>) -> T {
    match outcome {
        atlas_domain::QueryFacetOutcome::Available { value } => value,
        other => panic!("expected available discovery, got {other:?}"),
    }
}

pub(super) fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(concat!(
        include_str!("../release_schema.sql"),
        include_str!("../kind_filter_projections.sql"),
        include_str!("../record_progression.sql"),
        include_str!("../spell_filter_projections.sql"),
        include_str!("../spell_cast_actions.sql"),
        include_str!("../progression_edges.sql"),
        include_str!("../progression_outcomes.sql"),
        include_str!("../prepared_progression.sql"),
        include_str!("../progression_contributors.sql"),
        include_str!("../spell_benefits.sql"),
    ))
    .unwrap();
    db.execute("INSERT INTO packs VALUES('test','Test')", [])
        .unwrap();
    db
}
fn remaster_relationship(db: &Connection, before: i64, after: i64) {
    let mut input = crate::foundation_tests::fixture(false);
    input.records = [before, after].into_iter().map(|id| {
        let family: String = db.query_row("SELECT source_type FROM records WHERE record_id=?", [id], |row| row.get(0)).unwrap();
        let kind = if ["npc", "hazard"].contains(&family.as_str()) { "Actor" } else { "Item" };
        let mut record = crate::foundation_tests::record("test", kind, json!({"_id":format!("{id:016}"),"name":format!("Fixture {id}"),"type":family,"system":{}}));
        record.preparation_context_hash = input.context.preparation_sha256().unwrap();
        record
    }).collect();
    input.packs = vec![crate::IndexBuildPack {
        pack_id: "test".into(),
        label: "Test".into(),
        document_kind: atlas_record::source_record::SourceNodeView::from(
            input.records[0].record.source(),
        )
        .document_kind()
        .into(),
        declared_path: "packs/test".into(),
    }];
    input.inventory = crate::CompleteSourceInventory::checked(
        &input.context.source_fingerprint,
        ["test".into()],
        ["test".into()],
    )
    .unwrap();
    input.lexical_units.clear();
    input.semantic_units.clear();
    let old = input.records[0].record.key().clone();
    let new = input.records[1].record.key().clone();
    crate::test_support::add_remaster_relationship(&mut input, &old, &new).unwrap();
    crate::foundation_tests::publish_remaster_projection(db, &input);
}
pub(super) fn row(db: &Connection, table: &str, overrides: &[(&str, Value)]) {
    let mut stmt = db.prepare(&format!("PRAGMA table_info({table})")).unwrap();
    let columns = stmt
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(3)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (name, not_null) in columns {
        if let Some((_, value)) = overrides.iter().find(|(n, _)| *n == name) {
            names.push(name);
            values.push(value.clone());
        } else if not_null != 0 {
            let value = if name.ends_with("_state") {
                Value::Text("not_applicable".into())
            } else {
                panic!("fixture needs {table}.{name}")
            };
            names.push(name);
            values.push(value);
        }
    }
    let slots = (1..=values.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(",");
    db.execute(
        &format!("INSERT INTO {table} ({}) VALUES ({slots})", names.join(",")),
        params_from_iter(values),
    )
    .unwrap();
}
pub(super) fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}
pub(super) fn root(db: &Connection, id: i64, family: &str, rarity: &str) {
    db.execute(
        "INSERT INTO record_identity(id,key,availability) VALUES(?,?,'available')",
        rusqlite::params![id, format!("test:{id:016}")],
    )
    .unwrap();
    row(
        db,
        "records",
        &[
            ("record_id", id.into()),
            ("key", text(&format!("test:{id:016}"))),
            ("pack_id", text("test")),
            (
                "document_kind",
                text(if ["npc", "hazard"].contains(&family) {
                    "Actor"
                } else {
                    "Item"
                }),
            ),
            ("source_path", text("fixture.json")),
            ("content_hash", text("hash")),
            ("source_type_state", text("value")),
            ("source_type", text(family)),
            ("rarity_state", text("value")),
            ("rarity", text(rarity)),
            ("traits_state", text("value")),
            ("level_state", text("value")),
            ("level", Value::Integer(3)),
        ],
    );
}
pub(super) fn result(db: &Connection, expression: &str) -> Vec<i64> {
    let query = parse_where(expression).unwrap();
    let (sql, parameters) = crate::read_units::eligible_sql(&query, None, None).unwrap();
    let mut s = db.prepare(&format!("{sql} ORDER BY r.record_id")).unwrap();
    let accepted = s
        .query_map(params_from_iter(parameters), |r| r.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let compiled = compile_predicate(&query, None).unwrap();
    let general = db
        .prepare(&format!(
            "SELECT r.record_id FROM records r WHERE ({}) IS TRUE ORDER BY r.record_id",
            compiled.expression
        ))
        .unwrap()
        .query_map(params_from_iter(compiled.parameters), |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(accepted, general, "membership/general parity: {expression}");
    accepted
}
#[test]
fn query_predicate_round_trips_scoped_clauses_and_rejects_invalid_wire_shapes() {
    let input = json!({"clause_id":"parent","kind":"exists","collection":"embedded.spells","scope_id":"spell-group","predicate":{"clause_id":"rank","kind":"compare","field":"spell.rank","op":"gte","value":3}});
    let p: QueryPredicate = serde_json::from_value(input.clone()).unwrap();
    assert_eq!(serde_json::to_value(p).unwrap(), input);
    for invalid in [
        json!({"kind":"metric","key":"hp.max","value":3}),
        json!({"kind":"progression_with","contributor":"test:0000000000000001","role":"offers","provider":null}),
        json!({"kind":"progression_with","contributor":"test:0000000000000001","role":"offers","mode":"indirect"}),
        json!({"kind":"compare","field":"level","op":"eq","value":3,"old_metric":"x"}),
    ] {
        assert!(
            serde_json::from_value::<QueryPredicate>(invalid.clone()).is_err(),
            "{invalid}"
        );
    }
}
#[test]
fn cel_supported_examples_and_fail_closed_limits() {
    for expression in [
        "defenses.hp.maximum>=80",
        "source.pack.id in ['spells-srd','equipment-srd']",
        "'fire' in traits && rarity != 'common'",
        "hazard.complexity==false && hazard.hardness>=10",
        "spell.rank >= 3 && 'arcane' in spell.traditions",
        "links_to_matching(kind == 'spell' && rarity == 'rare')",
        "linked_from_matching(kind == 'creature' && level_or_rank >= 5, 'main_entry')",
        "embedded.spells.exists(i, i.source.type=='spell' && i.spell.rank>=3 && 'arcane' in i.spell.traditions)",
        "!embedded.spells.exists(i,i.availability['spell.rank']=='invalid')",
        "availability['defenses.hp.maximum']=='null'",
        "level >= -1",
        "level >= -9223372036854775808",
        "1 <= level",
    ] {
        assert!(
            parse_where(expression).is_ok(),
            "{expression}: {:?}",
            parse_where(expression)
        );
    }
    for expression in [
        "embedded.spells[0].spell.rank>=3",
        "embedded.spells.all(i,i.spell.rank>=3)",
        "embedded.spells.exists(i,i.spell.damage.exists(d,d.type=='fire'))",
        "level==spell.rank",
        "defenses.ac in [25,26]",
        "level+1>=3",
        "traits.matches('x')",
        "references_definition('sense:darkvision')",
        "has(defenses.hp.maximum)",
        "defenses.hp.maximum==null",
        "availability[source.type]=='value'",
        "unknown_field==1",
        "rarity=='made-up'",
        "spell.traditions=='arcane'",
        "embedded.spells.exists(i,level>1)",
        "level==18446744073709551615u",
    ] {
        assert!(parse_where(expression).is_err(), "{expression}");
    }
    for expression in [
        format!("{}true{}", "(".repeat(2000), ")".repeat(2000)),
        format!("{}0{}", "[".repeat(2000), "]".repeat(2000)),
        format!("{}true", "!".repeat(2000)),
        format!("{}==0", "a.".repeat(2000)),
        "x".repeat(20000),
    ] {
        assert_eq!(
            parse_where(&expression).unwrap_err().code,
            "query_limit",
            "prefix {expression:.12}"
        );
    }
    let q = parse_where(r#"publication.title=="x' OR 1=1 --""#).unwrap();
    let compiled = compile_predicate(&q, None).unwrap();
    assert!(!compiled.expression.contains("OR 1=1 --"));
    assert!(compiled.parameters.contains(&text("x' OR 1=1 --")));
    for expression in [
        format!("publication.title == '{}'", "([{{!".repeat(100)),
        format!("publication.title == r'{}'", "([{{!".repeat(100)),
        format!("publication.title == '''{}'''", "([{{!\n".repeat(100)),
        format!(
            "publication.title == R\"\"\"{}\"\"\"",
            "([{{!\n".repeat(100)
        ),
        format!("true // {}\n && true", "([{{!".repeat(100)),
        r#"publication.title == "escaped \" ([{""#.to_owned(),
    ] {
        assert!(
            parse_where(&expression).is_ok(),
            "{expression}: {:?}",
            parse_where(&expression)
        );
    }
}
#[test]
fn structured_limits_and_scope_attribution_reject_unsafe_requests() {
    let oversized = QueryPredicate::new(QueryExpression::Compare {
        field: "publication.title".to_owned(),
        op: QueryCompare::Eq,
        value: QueryLiteral::String("x".repeat(20_000)),
    });
    assert_eq!(validate_query(&oversized).unwrap_err().code, "query_limit");
    let mut deep = QueryPredicate::boolean(true);
    for _ in 0..40 {
        deep = QueryPredicate::new(QueryExpression::Not {
            predicate: Box::new(deep),
        });
    }
    assert_eq!(validate_query(&deep).unwrap_err().code, "query_limit");
    let wide = QueryPredicate::new(QueryExpression::AllOf {
        children: vec![QueryPredicate::boolean(true); 300],
    });
    assert_eq!(validate_query(&wide).unwrap_err().code, "query_limit");
    let listed = QueryPredicate::new(QueryExpression::In {
        field: "publication.title".to_owned(),
        values: vec![QueryLiteral::String("x".to_owned()); 129],
    });
    assert_eq!(validate_query(&listed).unwrap_err().code, "literal_list");
    let mut one = QueryPredicate::boolean(true);
    one.clause_id = Some("same".to_owned());
    assert_eq!(
        validate_query(&QueryPredicate::new(QueryExpression::AllOf {
            children: vec![one.clone(), one]
        }))
        .unwrap_err()
        .code,
        "clause_id"
    );
    let group = || {
        QueryPredicate::new(QueryExpression::Exists {
            collection: "embedded.spells".to_owned(),
            scope_id: "same".to_owned(),
            predicate: Box::new(QueryPredicate::boolean(true)),
        })
    };
    assert_eq!(
        validate_query(&QueryPredicate::new(QueryExpression::AllOf {
            children: vec![group(), group()]
        }))
        .unwrap_err()
        .code,
        "scope_id"
    );
    let mut unknown = QueryPredicate::new(QueryExpression::Compare {
        field: "invented.field".to_owned(),
        op: QueryCompare::Eq,
        value: QueryLiteral::Number(1.into()),
    });
    unknown.clause_id = Some("bad-clause".to_owned());
    let error = validate_query(&unknown).unwrap_err();
    assert_eq!(error.field.as_deref(), Some("invented.field"));
    assert_eq!(error.clause_id.as_deref(), Some("bad-clause"));
}

#[test]
fn known_empty_sets_and_macro_eligibility_do_not_infer_unknown_absence() {
    let db = database();
    root(&db, 1, "npc", "common");
    assert!(result(&db, "'fire' in traits").is_empty());
    assert_eq!(result(&db, "!('fire' in traits)"), vec![1]);
    for state in ["missing", "null", "invalid", "not_applicable"] {
        db.execute("UPDATE records SET traits_state=?1", [state])
            .unwrap();
        assert!(result(&db, "!('fire' in traits)").is_empty(), "{state}");
    }
    db.execute("UPDATE records SET document_kind='Macro'", [])
        .unwrap();
    assert!(result(&db, "true").is_empty());
    assert!(result(&db, "availability['traits']=='invalid' || true").is_empty());
}
#[test]
fn catalog_is_complete_unique_and_uses_generated_absent_choices() {
    let catalog = query_capabilities().unwrap();
    let mut ids = std::collections::HashSet::new();
    for field in &catalog.fields {
        assert!(ids.insert(&field.id), "{}", field.id);
        assert!(field.operators.contains(&"state".to_owned()));
        for example in &field.examples {
            assert!(
                parse_where(example).is_ok(),
                "{} {example}: {:?}",
                field.id,
                parse_where(example)
            );
        }
    }
    for id in [
        "level",
        "body.size",
        "physical.size",
        "ancestry.default_size",
        "movement.speeds[].feet",
        "defenses.resistances[].type",
        "spell.damage[].kinds",
        "embedded.spells[].spell.rank",
        "embedded.conditions[].condition.is_valued",
        "embedded.deities[].deity.domains.alternate",
        "effect.duration.hours",
    ] {
        assert!(ids.contains(&id.to_owned()), "{id}");
    }
    assert!(!ids.contains(&"embedded.spells[].spell.damage".to_owned()));
    assert!(
        catalog
            .fields
            .iter()
            .find(|f| f.id == "rarity")
            .unwrap()
            .choices
            .contains(&"unique".to_owned())
    );
    assert!(parse_where("rarity=='unique'").is_ok());
    assert!(parse_where("'never-before-seen-trait' in traits").is_ok());
}

#[test]
fn every_catalog_binding_executes_against_actual_schema() {
    let db = database();
    root(&db, 1, "npc", "common");
    row(
        &db,
        "actor_projection",
        &[("record_id", 1.into()), ("items_state", text("value"))],
    );
    for d in query_capabilities().unwrap().fields {
        let field = d.path.clone();
        let expression = match d.field_type {
            QueryFieldType::Number => QueryExpression::Compare {
                field,
                op: QueryCompare::Eq,
                value: QueryLiteral::Number(0.into()),
            },
            QueryFieldType::String => QueryExpression::Compare {
                field,
                op: QueryCompare::Eq,
                value: QueryLiteral::String(
                    d.choices
                        .first()
                        .map(String::as_str)
                        .unwrap_or(match d.id.as_str() {
                            RECORD_KEY
                            | CASTING_PREREQUISITE_SPELL
                            | PROGRESSION_EFFECT_CONTRIBUTOR => "test:0000000000000001",
                            _ => "x",
                        })
                        .to_owned(),
                ),
            },
            QueryFieldType::Boolean => QueryExpression::Compare {
                field,
                op: QueryCompare::Eq,
                value: QueryLiteral::Boolean(false),
            },
            QueryFieldType::Set => QueryExpression::SetMatch {
                field,
                op: QuerySetMatch::Includes,
                values: vec![d.choices.first().cloned().unwrap_or_else(|| "x".to_owned())],
            },
            QueryFieldType::Collection => QueryExpression::Exists {
                collection: field,
                scope_id: "all-binding".to_owned(),
                predicate: Box::new(QueryPredicate::boolean(true)),
            },
        };
        let p = QueryPredicate::new(expression);
        let p = if let Some(scope) = &d.scope {
            QueryPredicate::new(QueryExpression::Exists {
                collection: scope.clone(),
                scope_id: "member-binding".to_owned(),
                predicate: Box::new(p),
            })
        } else {
            p
        };
        let query = validate_query(&p).unwrap();
        if d.id == "has_progression" {
            // This binding resolves admitted progression evidence at read time.
            let (_directory, artifact) =
                crate::foundation_tests::build(&crate::foundation_tests::fixture(false));
            let reader = crate::test_support::open_reader(&artifact).unwrap();
            let page = reader
                .eligible_keys(
                    &query,
                    None,
                    atlas_domain::ResultSort::attribute(
                        atlas_domain::SortField::Name,
                        atlas_domain::SortDirection::Asc,
                    ),
                    0,
                    4,
                )
                .unwrap();
            assert_eq!(page.keys.len(), 3);
            continue;
        }
        let compiled = compile_predicate(&query, None).unwrap();
        let run = |sql: &str, parameters| {
            db.prepare(sql)
                .unwrap_or_else(|e| panic!("{}: {e} {sql}", d.id))
                .query_map(params_from_iter(parameters), |r| r.get::<_, i64>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        let general = run(
            &format!(
                "SELECT r.record_id FROM records r WHERE ({}) IS TRUE",
                compiled.expression
            ),
            compiled.parameters,
        );
        let (sql, parameters) = crate::read_units::eligible_sql(&query, None, None).unwrap();
        assert_eq!(run(&sql, parameters), general, "{}", d.id);
    }
}
#[test]
fn scalar_unknown_truth_table_and_explicit_states() {
    let db = database();
    root(&db, 1, "npc", "common");
    for state in ["value", "missing", "null", "invalid", "not_applicable"] {
        db.execute(
            "UPDATE records SET level_state=?1,level=CASE WHEN ?1='value' THEN 3 END",
            [state],
        )
        .unwrap();
        for expression in ["level>=3", "!(level<3)", "level!=2"] {
            assert_eq!(
                result(&db, expression),
                if state == "value" { vec![1] } else { vec![] },
                "{state} {expression}"
            );
        }
        assert_eq!(
            result(&db, &format!("availability['level']=='{state}'")),
            vec![1]
        );
        assert_eq!(result(&db, "level>=3 || true"), vec![1]);
        assert_eq!(result(&db, "level>=3 && false"), Vec::<i64>::new());
    }
    db.execute("UPDATE records SET level_state='invalid',level=NULL", [])
        .unwrap();
    for (a, av) in [
        ("true", Some(true)),
        ("false", Some(false)),
        ("level>=3", None),
    ] {
        for (b, bv) in [
            ("true", Some(true)),
            ("false", Some(false)),
            ("level>=3", None),
        ] {
            for op in ["&&", "||"] {
                let expression = format!("({a}) {op} ({b})");
                let truth = |v: Option<bool>| match v {
                    Some(true) => QueryTruth::True,
                    Some(false) => QueryTruth::False,
                    None => QueryTruth::Unknown,
                };
                let expected = if op == "&&" {
                    truth(av).and(truth(bv))
                } else {
                    truth(av).or(truth(bv))
                };
                assert_eq!(
                    !result(&db, &expression).is_empty(),
                    expected == QueryTruth::True,
                    "{expression}"
                );
                assert_eq!(
                    !result(&db, &format!("!({expression})")).is_empty(),
                    expected == QueryTruth::False,
                    "negated {expression}"
                );
            }
        }
    }
}
#[test]
fn sql_exists_true_overrides_unknown_in_either_order_and_never_splits_children() {
    let db = database();
    root(&db, 1, "npc", "common");
    row(
        &db,
        "actor_projection",
        &[
            ("record_id", 1.into()),
            ("resistances_state", text("value")),
        ],
    );
    row(
        &db,
        "actor_iwr_entries",
        &[
            ("entry_id", 1.into()),
            ("record_id", 1.into()),
            ("kind", text("resistance")),
            ("original_index", 0.into()),
            ("type_state", text("value")),
            ("type", text("fire")),
            ("value_state", text("null")),
        ],
    );
    row(
        &db,
        "actor_iwr_entries",
        &[
            ("entry_id", 2.into()),
            ("record_id", 1.into()),
            ("kind", text("resistance")),
            ("original_index", 1.into()),
            ("type_state", text("value")),
            ("type", text("fire")),
            ("value_state", text("value")),
            ("value", 5.into()),
        ],
    );
    let yes = "defenses.resistances.exists(r,r.type=='fire' && r.value>=5)";
    assert_eq!(result(&db, yes), vec![1]);
    // Swap the resistance values themselves so either scan order exercises both cases.
    db.execute(
        "UPDATE actor_iwr_entries SET value_state=CASE entry_id WHEN 1 THEN 'value' ELSE 'null' END,
         value=CASE entry_id WHEN 1 THEN 5 END",
        [],
    )
    .unwrap();
    assert_eq!(result(&db, yes), vec![1]);
    db.execute(
        "UPDATE actor_iwr_entries SET type='cold' WHERE entry_id=1",
        [],
    )
    .unwrap();
    assert!(result(&db, yes).is_empty());
    assert!(result(&db, &format!("!({yes})")).is_empty());
    db.execute(
        "UPDATE actor_iwr_entries SET value_state='value',value=2 WHERE entry_id=2",
        [],
    )
    .unwrap();
    assert_eq!(result(&db, &format!("!({yes})")), vec![1]);
    db.execute("DELETE FROM actor_iwr_entries", []).unwrap();
    assert_eq!(result(&db, "!defenses.resistances.exists(r,true)"), vec![1]);
    for state in ["missing", "null", "invalid", "not_applicable"] {
        db.execute("UPDATE actor_projection SET resistances_state=?1", [state])
            .unwrap();
        assert!(result(&db, "defenses.resistances.exists(r,true)").is_empty());
        assert!(result(&db, "!defenses.resistances.exists(r,true)").is_empty());
    }
}
#[test]
fn numeric_boundaries_and_unit_gates_preserve_exact_domains() {
    let db = database();
    root(&db, 1, "npc", "common");
    db.execute("UPDATE records SET level=9223372036854775807", [])
        .unwrap();
    assert_eq!(result(&db, "level == 9223372036854775807"), vec![1]);
    assert!(parse_where("level==18446744073709551615u").is_err());
    root(&db, 2, "effect", "common");
    row(
        &db,
        "effect_projection",
        &[
            ("id", 1.into()),
            ("root_record_id", 2.into()),
            ("duration_unit_state", text("value")),
            ("duration_unit", text("hours")),
            ("duration_value_state", text("value")),
            ("duration_value", 3.into()),
        ],
    );
    assert_eq!(result(&db, "effect.duration.hours>=3"), vec![2]);
    assert!(result(&db, "!(effect.duration.rounds>=3)").is_empty());
    assert_eq!(
        result(
            &db,
            "availability['effect.duration.rounds']=='not_applicable'"
        ),
        vec![1, 2]
    );
}

#[test]
fn remaster_relationships_keep_every_matching_root_in_discovery_counts() {
    use crate::discovery::{
        QueryFacetContext, QueryValueCountsRequest, QueryValuesRequest, field_value_counts,
        field_values,
    };
    let db = database();
    root(&db, 1, "spell", "common");
    root(&db, 2, "spell", "common");
    remaster_relationship(&db, 1, 2);
    let query = validate_query(&QueryPredicate::boolean(true)).unwrap();
    let options = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                only_matching: true,
                field: "rarity".into(),
                clause_id: None,
                query: query.clone(),
                context: QueryFacetContext::default(),
                text: None,
                offset: 0,
                limit: 100,
            },
        )
        .unwrap(),
    );
    assert_eq!(options.options.len(), 1);
    assert_eq!(
        options.options[0].value,
        QueryLiteral::String("common".into())
    );
    assert_eq!(options.options[0].distinct_roots, 2);
    let counts = available(
        field_value_counts(
            &db,
            None,
            &QueryValueCountsRequest {
                field: "rarity".into(),
                clause_id: None,
                query,
                context: QueryFacetContext::default(),
                values: vec![QueryLiteral::String("common".into())],
            },
        )
        .unwrap(),
    );
    assert_eq!(counts.options[0].distinct_roots, 2);
}

#[test]
fn remaster_facets_keep_independent_candidates_and_absent_choices() {
    use crate::discovery::{QueryFacetContext, QueryValuesRequest, field_values};
    let db = database();
    root(&db, 1, "spell", "rare");
    root(&db, 2, "spell", "common");
    remaster_relationship(&db, 1, 2);
    let mut predicate = parse_where("rarity=='common'").unwrap().predicate().clone();
    predicate.clause_id = Some("rarity-choice".to_owned());
    let mut request = QueryValuesRequest {
        only_matching: false,
        field: "rarity".to_owned(),
        clause_id: Some("rarity-choice".to_owned()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext::default(),
        text: None,
        offset: 0,
        limit: 100,
    };
    let options = available(field_values(&db, None, &request).unwrap());
    let count = |options: &atlas_domain::query_discovery::QueryValueOptions, value: &str| {
        options
            .options
            .iter()
            .find(|o| o.value == QueryLiteral::String(value.to_owned()))
            .unwrap()
            .distinct_roots
    };
    assert_eq!(count(&options, "common"), 1);
    assert_eq!(count(&options, "rare"), 1);
    assert_eq!(count(&options, "unique"), 0);
    assert!(options.exhaustive);
    request.only_matching = true;
    request.limit = 1;
    let narrowed = available(field_values(&db, None, &request).unwrap());
    assert_eq!(narrowed.total_values, 2);
    assert_eq!(narrowed.options.len(), 1);
    assert_eq!(
        narrowed.options[0].value,
        QueryLiteral::String("common".into())
    );
    assert_eq!(narrowed.options[0].distinct_roots, 1);
    request.only_matching = false;
    request.offset = 100;
    request.limit = 1;
    let retained = available(field_values(&db, None, &request).unwrap());
    assert_eq!(retained.options.len(), 1);
    assert!(retained.options[0].selected);
    assert_eq!(
        retained.options[0].value,
        QueryLiteral::String("common".to_owned())
    );
    request.offset = 0;
    request.limit = 100;
    request.context.eligible_keys = Some(vec!["test:0000000000000001".parse().unwrap()]);
    let options = available(field_values(&db, None, &request).unwrap());
    assert_eq!(count(&options, "rare"), 1);
    assert_eq!(count(&options, "common"), 0);
    assert!(options.exhaustive);
}

#[test]
fn explicit_value_counts_use_independent_counterfactual_root_sets_and_scopes() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    // Roots 1 and 2 have a remaster relationship; 3 is another spell, 4 an NPC,
    // and 5 an excluded product family. An absent but valid rarity stays zero.
    for (id, family, rarity) in [
        (1, "spell", "rare"),
        (2, "spell", "common"),
        (3, "spell", "rare"),
        (4, "npc", "rare"),
        (5, "macro", "rare"),
    ] {
        root(&db, id, family, rarity);
    }
    remaster_relationship(&db, 1, 2);
    let predicate: QueryPredicate = serde_json::from_value(json!({"kind":"all_of","children":[{"kind":"compare","field":"source.type","op":"eq","value":"spell"},{"kind":"in","clause_id":"rarity","field":"rarity","values":["common","rare"]}]})).unwrap();
    let mut request = QueryValueCountsRequest {
        field: "rarity".into(),
        clause_id: Some("rarity".into()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext::default(),
        values: ["rare", "common", "unique", "rare"]
            .map(|v| QueryLiteral::String(v.into()))
            .to_vec(),
    };
    let counts = available(field_value_counts(&db, None, &request).unwrap());
    // Every matching root counts independently: rare has {1,3}; common has {2}; unique has {}.
    assert_eq!(
        counts
            .options
            .iter()
            .map(|option| (&option.value, option.distinct_roots, option.selected))
            .collect::<Vec<_>>(),
        [
            (&request.values[0], 2, true),
            (&request.values[1], 1, true),
            (&request.values[2], 0, false)
        ]
    );
    assert_eq!(counts.total_values, 3);
    request.context.eligible_keys = Some(vec![
        "test:0000000000000003".parse().unwrap(),
        "test:0000000000000004".parse().unwrap(),
    ]);
    assert_eq!(
        available(field_value_counts(&db, None, &request).unwrap())
            .options
            .iter()
            .map(|o| o.distinct_roots)
            .collect::<Vec<_>>(),
        vec![1, 0, 0]
    );
    request.context.eligible_keys = Some(vec![]);
    let empty = available(field_value_counts(&db, None, &request).unwrap());
    assert_eq!(
        empty
            .options
            .iter()
            .map(|o| o.distinct_roots)
            .collect::<Vec<_>>(),
        [0, 0, 0]
    );
    request.clause_id = None;
    request.query = parse_where("true").unwrap();
    request.context.eligible_keys = None;
    assert_eq!(
        available(field_value_counts(&db, None, &request).unwrap()).options[0].distinct_roots,
        3
    );
}

#[test]
fn grouped_text_counts_keep_family_guards_for_shared_columns() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    for (id, family, size) in [
        (1, "npc", "med"),
        (2, "equipment", "sm"),
        (3, "ancestry", "med"),
    ] {
        root(&db, id, family, "common");
        db.execute(
            "UPDATE records SET size_state='value', size=?2 WHERE record_id=?1",
            rusqlite::params![id, size],
        )
        .unwrap();
    }
    for (field, expected) in [
        ("body.size", [1, 0]),
        ("physical.size", [0, 1]),
        ("ancestry.default_size", [1, 0]),
    ] {
        let request = QueryValueCountsRequest {
            field: field.into(),
            clause_id: None,
            query: parse_where("true").unwrap(),
            context: QueryFacetContext::default(),
            values: ["med", "sm"]
                .map(|size| QueryLiteral::String(size.into()))
                .to_vec(),
        };
        let counts = available(field_value_counts(&db, None, &request).unwrap());
        assert_eq!(
            counts
                .options
                .iter()
                .map(|option| option.distinct_roots)
                .collect::<Vec<_>>(),
            expected,
            "{field}"
        );
    }
}

#[test]
fn grouped_trait_counts_exclude_the_selected_root_clause_and_keep_eligible_roots() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    for id in 1..=4 {
        root(&db, id, "npc", "common");
    }
    db.execute(
        "UPDATE records SET traits_state='invalid' WHERE record_id=4",
        [],
    )
    .unwrap();
    for (id, value) in [
        (1, "fire"),
        (1, "cold"),
        (2, "cold"),
        (3, "fire"),
        (4, "cold"),
    ] {
        db.execute(
            "INSERT INTO trait_members SELECT ?2,key,'[]',1,NULL FROM records WHERE record_id=?1",
            rusqlite::params![id, value],
        )
        .unwrap();
    }
    let predicate: QueryPredicate = serde_json::from_value(json!({
        "kind":"set_match","clause_id":"selected-trait","field":"traits",
        "op":"includes","values":["fire"]
    }))
    .unwrap();
    let request = QueryValueCountsRequest {
        field: "traits".into(),
        clause_id: Some("selected-trait".into()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext {
            eligible_keys: Some(
                [1, 2, 4]
                    .map(|id| format!("test:{id:016}").parse().unwrap())
                    .to_vec(),
            ),
        },
        values: ["fire", "cold", "agile"]
            .map(|value| QueryLiteral::String(value.into()))
            .to_vec(),
    };
    let counts = available(field_value_counts(&db, None, &request).unwrap());
    assert_eq!(
        counts
            .options
            .iter()
            .map(|o| (o.distinct_roots, o.selected))
            .collect::<Vec<_>>(),
        [(1, true), (2, false), (0, false)],
    );
}

#[test]
fn explicit_count_validation_precedes_optional_unavailability() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    let predicate: QueryPredicate=serde_json::from_value(json!({"kind":"not","predicate":{"kind":"all_of","children":[{"kind":"compare","clause_id":"rarity","field":"rarity","op":"eq","value":"rare"}]}})).unwrap();
    let mut request = QueryValueCountsRequest {
        field: "rarity".into(),
        clause_id: Some("rarity".into()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext::default(),
        values: vec![QueryLiteral::String("rare".into())],
    };
    assert!(matches!(
        field_value_counts(&db, None, &request).unwrap(),
        atlas_domain::QueryFacetOutcome::Unavailable { .. }
    ));
    request.values = vec![QueryLiteral::Boolean(true)];
    assert!(
        matches!(field_value_counts(&db, None, &request), Err(crate::IndexError::Query(error)) if error.code == "literal_type")
    );
    request.values = vec![QueryLiteral::String("rare".into()); 129];
    assert!(
        matches!(field_value_counts(&db, None,&request),Err(crate::IndexError::Query(error)) if error.code=="discovery_limit")
    );
    request.values = vec![QueryLiteral::String("fire".into())];
    request.field = "traits".into();
    assert!(
        matches!(field_value_counts(&db, None,&request),Err(crate::IndexError::Query(error)) if error.code=="facet_target_field")
    );
}

#[test]
fn explicit_value_counts_preserve_other_fields_and_remove_same_field_selections() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    for (id, family, rarity) in [
        (1, "spell", "common"),
        (2, "spell", "rare"),
        (3, "npc", "rare"),
        (4, "equipment", "unique"),
        (5, "spell", "rare"),
        (6, "macro", "rare"),
    ] {
        root(&db, id, family, rarity);
    }
    let predicate: QueryPredicate=serde_json::from_value(json!({"kind":"all_of","children":[{"kind":"in","clause_id":"target","field":"rarity","values":["common"]},{"kind":"any_of","children":[{"kind":"compare","field":"source.type","op":"eq","value":"spell"},{"kind":"compare","field":"source.type","op":"eq","value":"npc"}]},{"kind":"not","predicate":{"kind":"compare","field":"source.type","op":"eq","value":"npc"}}]})).unwrap();
    let mut request = QueryValueCountsRequest {
        field: "rarity".into(),
        clause_id: Some("target".into()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext::default(),
        values: ["common", "rare", "unique"]
            .map(|value| QueryLiteral::String(value.into()))
            .to_vec(),
    };
    // The positive target is outside OR/NOT. Both siblings stay executable:
    // OR admits spells/NPCs, NOT removes NPCs, so rare roots are exactly {2,5}.
    let expected = [vec![1], vec![2, 5], vec![]];
    assert_eq!(
        available(field_value_counts(&db, None, &request).unwrap())
            .options
            .iter()
            .map(|option| option.distinct_roots)
            .collect::<Vec<_>>(),
        expected.map(|roots| roots.len() as u64)
    );
    let predicate: QueryPredicate=serde_json::from_value(json!({"kind":"all_of","children":[{"kind":"in","clause_id":"target","field":"rarity","values":["common"]},{"kind":"in","clause_id":"same-field-sibling","field":"rarity","values":["common","rare"]}]})).unwrap();
    request.query = validate_query(&predicate).unwrap();
    // Every rarity clause is self-excluded; other product eligibility still applies.
    let expected = [vec![1], vec![2, 3, 5], vec![4]];
    assert_eq!(
        available(field_value_counts(&db, None, &request).unwrap())
            .options
            .iter()
            .map(|option| option.distinct_roots)
            .collect::<Vec<_>>(),
        expected.map(|roots| roots.len() as u64)
    );
    request.clause_id = None;
    request.query = parse_where("true").unwrap();
    request.values.clear();
    let empty = available(field_value_counts(&db, None, &request).unwrap());
    assert!(empty.options.is_empty());
    assert_eq!(empty.total_values, 0);
}

#[test]
fn child_facets_preserve_remaining_same_child_conditions_and_count_roots_once() {
    use crate::discovery::{QueryFacetContext, QueryValuesRequest, field_values};
    let db = database();
    root(&db, 1, "npc", "common");
    root(&db, 2, "npc", "common");
    for id in [1, 2] {
        row(
            &db,
            "actor_projection",
            &[("record_id", id.into()), ("items_state", text("value"))],
        );
    }
    for (id, root, rank, tradition) in [
        (1, 1, 1, "arcane"),
        (2, 1, 5, "divine"),
        (3, 2, 5, "arcane"),
        (4, 2, 5, "arcane"),
    ] {
        row(
            &db,
            "actor_items",
            &[
                ("id", id.into()),
                ("record_id", root.into()),
                ("original_index", id.into()),
                ("owner_selector_json", text("[]")),
                ("source_type_state", text("value")),
                ("source_type", text("spell")),
            ],
        );
        row(
            &db,
            "spell_projection",
            &[
                ("id", id.into()),
                ("actor_item_id", id.into()),
                ("rank_state", text("value")),
                ("rank", rank.into()),
                ("traditions_state", text("value")),
            ],
        );
        db.execute(
            "INSERT INTO spell_traditions VALUES(?1,?2)",
            rusqlite::params![id, tradition],
        )
        .unwrap();
    }
    let input = json!({"kind":"exists","collection":"embedded.spells","scope_id":"spell-scope","predicate":{"kind":"all_of","children":[{"clause_id":"rank-choice","kind":"compare","field":"spell.rank","op":"gte","value":3},{"clause_id":"tradition-choice","kind":"set_match","field":"spell.traditions","op":"includes","values":["arcane"]}]}});
    let query = validate_query(&serde_json::from_value(input).unwrap()).unwrap();
    let request = QueryValuesRequest {
        only_matching: false,
        field: "embedded.spells[].spell.traditions".to_owned(),
        clause_id: Some("tradition-choice".to_owned()),
        query,
        context: QueryFacetContext::default(),
        text: None,
        offset: 0,
        limit: 100,
    };
    let options = available(field_values(&db, None, &request).unwrap());
    let explicit = available(
        crate::discovery::field_value_counts(
            &db,
            None,
            &crate::QueryValueCountsRequest {
                field: request.field.clone(),
                clause_id: request.clause_id.clone(),
                query: request.query.clone(),
                context: request.context.clone(),
                values: ["arcane", "divine", "occult"]
                    .map(|v| QueryLiteral::String(v.into()))
                    .to_vec(),
            },
        )
        .unwrap(),
    );
    // Arcane has only parent 2 despite two matching child rows. Parent 1's arcane
    // child is below rank3; its rank5 divine child cannot witness arcane.
    assert_eq!(
        explicit
            .options
            .iter()
            .map(|o| o.distinct_roots)
            .collect::<Vec<_>>(),
        [vec![2], vec![1], vec![]].map(|roots| roots.len() as u64)
    );
    let numeric = available(
        crate::discovery::field_counts(
            &db,
            None,
            &crate::discovery::QueryCountsRequest {
                field: "embedded.spells[].spell.rank".to_owned(),
                clause_id: Some("rank-choice".to_owned()),
                query: request.query.clone(),
                context: request.context.clone(),
            },
        )
        .unwrap(),
    );
    assert_eq!(numeric.counting_scope, "embedded.spells");
    assert_eq!(numeric.minimum, Some(1.into()));
    assert_eq!(numeric.maximum, Some(5.into()));
    assert_eq!(numeric.states[0].occurrences, 3);
    assert_eq!(numeric.states[0].distinct_roots, 2);
    for (tradition, count) in [("arcane", 1), ("divine", 1), ("occult", 0)] {
        assert_eq!(
            options
                .options
                .iter()
                .find(|o| o.value == QueryLiteral::String(tradition.to_owned()))
                .unwrap()
                .distinct_roots,
            count
        );
    }
    let other: QueryPredicate = serde_json::from_value(json!({"kind":"exists","collection":"embedded.spells","scope_id":"another-spell-scope","predicate":{"kind":"compare","field":"spell.rank","op":"lte","value":1}})).unwrap();
    let mut independent = request.clone();
    independent.query = validate_query(&QueryPredicate::new(QueryExpression::AllOf {
        children: vec![request.query.predicate().clone(), other],
    }))
    .unwrap();
    let independent = available(field_values(&db, None, &independent).unwrap());
    assert_eq!(
        independent
            .options
            .iter()
            .find(|o| o.value == QueryLiteral::String("divine".into()))
            .unwrap()
            .distinct_roots,
        1
    );
    assert_eq!(
        independent
            .options
            .iter()
            .find(|o| o.value == QueryLiteral::String("arcane".into()))
            .unwrap()
            .distinct_roots,
        0
    );
    let vocabulary = crate::discovery::field_vocabulary(
        &db,
        &crate::QueryVocabularyRequest {
            field: request.field.clone(),
            eligible_keys: Some(vec!["test:0000000000000001".parse().unwrap()]),
            text: None,
            offset: 0,
            limit: 10,
            selected_values: vec![],
        },
    )
    .unwrap();
    assert_eq!(vocabulary.total_values, 2);
    assert!(
        vocabulary
            .options
            .iter()
            .any(|o| o.value == QueryLiteral::String("arcane".into()))
    );
    assert!(
        vocabulary
            .options
            .iter()
            .any(|o| o.value == QueryLiteral::String("divine".into()))
    );
    let mut bad = request.clone();
    let mut p = request.query.predicate().clone();
    p = QueryPredicate::new(QueryExpression::Not {
        predicate: Box::new(p),
    });
    bad.query = validate_query(&p).unwrap();
    assert!(matches!(
        field_values(&db, None, &bad),
        Ok(atlas_domain::QueryFacetOutcome::Unavailable { .. })
    ));
}

#[test]
fn state_discovery_partitions_roots_and_preserves_zero_bounds() {
    use crate::discovery::{QueryCountsRequest, QueryFacetContext, field_counts};
    let db = database();
    for id in 1..=5 {
        root(&db, id, "npc", "common");
    }
    for (id, state) in (1..=5).zip(["value", "missing", "null", "invalid", "not_applicable"]) {
        db.execute("UPDATE records SET level_state=?1,level=CASE WHEN ?1='value' THEN 0 END WHERE record_id=?2",rusqlite::params![state,id]).unwrap();
    }
    let counts = available(
        field_counts(
            &db,
            None,
            &QueryCountsRequest {
                field: "level".to_owned(),
                clause_id: None,
                query: parse_where("true").unwrap(),
                context: QueryFacetContext::default(),
            },
        )
        .unwrap(),
    );
    assert_eq!(counts.counting_scope, "root");
    assert_eq!(counts.minimum, Some(0.into()));
    assert_eq!(counts.maximum, Some(0.into()));
    let mut states = counts
        .states
        .iter()
        .map(|state| {
            (
                state.state.as_str(),
                state.occurrences,
                state.distinct_roots,
            )
        })
        .collect::<Vec<_>>();
    states.sort();
    assert_eq!(
        states,
        ["invalid", "missing", "not_applicable", "null", "value"].map(|state| (state, 1, 1))
    );
}

#[test]
fn common_level_or_rank_preserves_spell_rank_and_all_unavailable_states() {
    let db = database();
    root(&db, 1, "npc", "common");
    root(&db, 2, "equipment", "common");
    for (id, state, rank) in [
        (3, "value", Some(7)),
        (4, "missing", None),
        (5, "null", None),
        (6, "invalid", None),
        (7, "value", Some(0)),
    ] {
        root(&db, id, "spell", "common");
        row(
            &db,
            "spell_projection",
            &[
                ("id", id.into()),
                ("root_record_id", id.into()),
                ("rank_state", text(state)),
                ("rank", rank.map(Value::Integer).unwrap_or(Value::Null)),
            ],
        );
    }
    root(&db, 8, "action", "common");
    assert_eq!(result(&db, "level_or_rank == 3"), vec![1, 2]);
    assert_eq!(result(&db, "level_or_rank == 7"), vec![3]);
    assert_eq!(result(&db, "level_or_rank == 0"), vec![7]);
    assert_eq!(result(&db, "!(level_or_rank == 3)"), vec![3, 7]);
    for (state, ids) in [
        ("missing", vec![4]),
        ("null", vec![5]),
        ("invalid", vec![6]),
        ("not_applicable", vec![8]),
    ] {
        assert_eq!(
            result(
                &db,
                &format!("availability[\"level_or_rank\"] == \"{state}\"")
            ),
            ids
        );
    }
    assert_eq!(result(&db, "level == 3"), vec![1, 2]);
    assert_eq!(result(&db, "spell.rank == 7"), vec![3]);
    let catalog = query_capabilities().unwrap();
    assert_eq!(
        catalog
            .fields
            .iter()
            .filter(|f| f.id == "level_or_rank")
            .count(),
        1
    );
    assert!(
        !catalog
            .fields
            .iter()
            .any(|f| f.id == "embedded.spells[].level_or_rank")
    );
}

#[test]
fn unsupported_facet_ancestry_does_not_hide_malformed_targets_or_limits() {
    use crate::discovery::{QueryFacetContext, QueryValuesRequest, field_values};
    let db = database();
    root(&db, 1, "npc", "common");
    let p: QueryPredicate = serde_json::from_value(json!({"kind":"not","predicate":{"kind":"all_of","children":[{"clause_id":"target","kind":"compare","field":"rarity","op":"eq","value":"rare"}]}})).unwrap();
    let mut request = QueryValuesRequest {
        only_matching: false,
        field: "rarity".into(),
        clause_id: Some("target".into()),
        query: validate_query(&p).unwrap(),
        context: QueryFacetContext::default(),
        text: None,
        offset: 0,
        limit: 10,
    };
    let disjunction: QueryPredicate = serde_json::from_value(json!({"kind":"any_of","children":[{"clause_id":"target","kind":"compare","field":"rarity","op":"eq","value":"rare"},{"kind":"boolean_constant","value":true}]})).unwrap();
    for predicate in [&disjunction, &p] {
        let request = QueryValuesRequest {
            query: validate_query(predicate).unwrap(),
            ..request.clone()
        };
        assert!(
            matches!(
                field_values(&db, None, &request),
                Ok(atlas_domain::QueryFacetOutcome::Unavailable {
                    reason: atlas_domain::FacetUnavailableReason::NonConjunctiveContext
                })
            ),
            "{predicate:?}"
        );
    }
    request.field = "traits".into();
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "facet_target_field")
    );
    request.field = "embedded.spells[].rarity".into();
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "facet_target_scope")
    );
    request.field = "rarity".into();
    request.clause_id = Some("absent".into());
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "clause_id")
    );
    request.clause_id = Some("target".into());
    request.limit = 0;
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "discovery_limit")
    );
    request.limit = 10;
    request.field = "level_or_rank".into();
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "discovery_type")
    );
    let group: QueryPredicate = serde_json::from_value(json!({"clause_id":"group","kind":"not","predicate":{"kind":"boolean_constant","value":true}})).unwrap();
    request.field = "rarity".into();
    request.clause_id = Some("group".into());
    request.query = validate_query(&group).unwrap();
    assert!(
        matches!(field_values(&db, None,&request), Err(crate::IndexError::Query(e)) if e.code == "facet_target_type")
    );
}

#[test]
fn count_free_vocabulary_is_scoped_paged_and_keeps_selections_separately() {
    use crate::discovery::{QueryVocabularyRequest, field_vocabulary};
    use atlas_domain::{QueryVocabularyBasis, RecordKey};
    let db = database();
    for id in 1..=3 {
        root(&db, id, "npc", "common");
    }
    db.execute(
        "UPDATE records SET document_kind='Macro' WHERE record_id=3",
        [],
    )
    .unwrap();
    for (id, trait_value) in [
        (1, "fire"),
        (1, "flying"),
        (2, "cold"),
        (3, "fire-macro-only"),
    ] {
        db.execute(
            "INSERT INTO trait_members SELECT ?2,key,'[]',1,NULL FROM records WHERE record_id=?1",
            rusqlite::params![id, trait_value],
        )
        .unwrap();
    }
    remaster_relationship(&db, 1, 2);
    let mut request = QueryVocabularyRequest {
        field: "traits".into(),
        eligible_keys: None,
        text: Some("f".into()),
        offset: 1,
        limit: 1,
        selected_values: vec![QueryLiteral::String("absent-selection".into())],
    };
    let page = field_vocabulary(&db, &request).unwrap();
    assert_eq!(page.total_values, 2);
    assert_eq!(page.options.len(), 1);
    assert_eq!(page.options[0].value, QueryLiteral::String("flying".into()));
    assert_eq!(page.selected_values, request.selected_values);
    assert_eq!(page.basis, QueryVocabularyBasis::ProductArtifact);
    let json = serde_json::to_value(&page).unwrap();
    assert!(json["options"][0].get("distinct_roots").is_none());
    request.text = None;
    request.offset = 0;
    request.eligible_keys = Some(vec![RecordKey::parse("test:0000000000000002").unwrap()]);
    let scoped = field_vocabulary(&db, &request).unwrap();
    assert_eq!(scoped.total_values, 1);
    assert_eq!(scoped.options[0].value, QueryLiteral::String("cold".into()));
    assert_eq!(scoped.basis, QueryVocabularyBasis::ProductKeyScope);
    request.eligible_keys = Some(vec![]);
    let empty = field_vocabulary(&db, &request).unwrap();
    assert_eq!(empty.total_values, 0);
    assert!(empty.options.is_empty());
    assert_eq!(empty.selected_values, request.selected_values);
    request.field = "rarity".into();
    request.selected_values = vec![QueryLiteral::String("invented".into())];
    assert!(
        matches!(field_vocabulary(&db,&request),Err(crate::IndexError::Query(e)) if e.code=="invalid_choice")
    );
    request.field = "traits".into();
    request.selected_values = vec![QueryLiteral::Boolean(true)];
    assert!(
        matches!(field_vocabulary(&db, &request), Err(crate::IndexError::Query(error)) if error.code == "literal_type")
    );
}

#[test]
fn root_facets_ignore_inclusions_and_exclusions_of_the_edited_field() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    root(&db, 1, "spell", "common");
    root(&db, 2, "spell", "rare");
    root(&db, 3, "npc", "rare");
    for negative in [
        json!({"kind":"not","predicate":{"kind":"in","clause_id":"target","field":"rarity","values":["rare"]}}),
        json!({"kind":"compare","clause_id":"target","field":"rarity","op":"neq","value":"rare"}),
    ] {
        let predicate = serde_json::from_value(json!({"kind":"all_of","children":[negative,
          {"kind":"in","field":"rarity","values":["common"]},
          {"kind":"compare","field":"source.type","op":"eq","value":"spell"}]}))
        .unwrap();
        let result = available(
            field_value_counts(
                &db,
                None,
                &QueryValueCountsRequest {
                    field: "rarity".into(),
                    clause_id: Some("target".into()),
                    query: validate_query(&predicate).unwrap(),
                    context: QueryFacetContext::default(),
                    values: vec![
                        QueryLiteral::String("common".into()),
                        QueryLiteral::String("rare".into()),
                    ],
                },
            )
            .unwrap(),
        );
        assert_eq!(
            result
                .options
                .iter()
                .map(|option| option.distinct_roots)
                .collect::<Vec<_>>(),
            vec![1, 1]
        );
    }
}

#[test]
fn embedded_collection_membership_is_independent_of_parent_kind_and_traits() {
    let db = database();
    root(&db, 1, "npc", "common");
    root(&db, 2, "spell", "common");
    root(&db, 3, "npc", "common");
    root(&db, 4, "npc", "common");
    for id in [1, 3, 4] {
        row(
            &db,
            "actor_projection",
            &[
                ("record_id", id.into()),
                (
                    "items_state",
                    text(if id == 4 { "invalid" } else { "value" }),
                ),
            ],
        );
    }
    db.execute(
        "INSERT INTO trait_members SELECT 'fire',key,'[]',1,NULL FROM records WHERE record_id=2",
        [],
    )
    .unwrap();
    for (id, family, trait_value) in [(10, "spell", "fire"), (11, "weapon", "agile")] {
        row(
            &db,
            "actor_items",
            &[
                ("id", id.into()),
                ("record_id", 1.into()),
                ("original_index", id.into()),
                (
                    "owner_selector_json",
                    text(&format!(r#"{{"fixture":{id}}}"#)),
                ),
                ("source_type_state", text("value")),
                ("source_type", text(family)),
                ("traits_state", text("value")),
            ],
        );
        db.execute(
            "INSERT INTO trait_members
             SELECT ?2,r.key,json_array(json(i.owner_selector_json)),1,NULL
             FROM actor_items i JOIN records r USING(record_id) WHERE i.id=?1",
            rusqlite::params![id, trait_value],
        )
        .unwrap();
    }
    db.execute(
        "INSERT INTO trait_members
         SELECT 'cantrip',r.key,json_array(json(i.owner_selector_json)),1,NULL
         FROM actor_items i JOIN records r USING(record_id) WHERE i.id=10",
        [],
    )
    .unwrap();
    db.execute("UPDATE records SET record_kind_state='value',record_kind=CASE WHEN source_type='npc' THEN 'creature' ELSE 'spell' END", []).unwrap();
    assert_eq!(
        result(
            &db,
            "kind == 'creature' && embedded.spells.exists(s, 'fire' in s.traits)"
        ),
        vec![1]
    );
    assert!(
        result(
            &db,
            "kind == 'spell' && embedded.spells.exists(s, 'fire' in s.traits)"
        )
        .is_empty()
    );
    assert_eq!(result(&db, "'fire' in traits"), vec![2]);
    assert_eq!(
        result(
            &db,
            "embedded.spells.exists(s, s.kind == 'spell' && s.spell.cantrip == true)"
        ),
        vec![1]
    );
    assert!(result(&db, "kind == 'cantrip'").is_empty());
    assert_eq!(
        result(&db, "embedded.spells.exists(s, 'fire' in s.traits)"),
        vec![1]
    );
    assert!(result(&db, "embedded.equipment.exists(e, 'fire' in e.traits)").is_empty());
    assert_eq!(
        result(
            &db,
            "embedded.equipment.exists(e, e.kind == 'equipment' && e.source.type == 'weapon' && 'agile' in e.traits)"
        ),
        vec![1]
    );
    assert!(
        result(
            &db,
            "embedded.equipment.exists(e, 'agile' in e.traits && 'fire' in e.traits)"
        )
        .is_empty()
    );
    assert_eq!(result(&db, "!embedded.spells.exists(s, true)"), vec![3]);
    assert_eq!(
        result(&db, "availability['embedded.spells'] == 'invalid'"),
        vec![4]
    );
    assert_eq!(
        result(&db, "availability['embedded.spells'] == 'not_applicable'"),
        vec![2]
    );
}

#[test]
fn unit_price_gp_converts_fractional_copper_for_root_and_embedded_items() {
    let db = database();
    root(&db, 1, "equipment", "common");
    root(&db, 2, "npc", "common");
    row(
        &db,
        "actor_projection",
        &[("record_id", 2.into()), ("items_state", text("value"))],
    );
    row(
        &db,
        "actor_items",
        &[
            ("id", 10.into()),
            ("record_id", 2.into()),
            ("original_index", 0.into()),
            ("owner_selector_json", text("{}")),
            ("source_type_state", text("value")),
            ("source_type", text("equipment")),
        ],
    );
    for (id, root_id, item_id) in [
        (1, Value::Integer(1), Value::Null),
        (2, Value::Null, Value::Integer(10)),
    ] {
        row(
            &db,
            "physical_projection",
            &[
                ("id", id.into()),
                ("root_record_id", root_id),
                ("actor_item_id", item_id),
                ("price_per_item_cp_state", text("value")),
                ("price_per_item_cp", Value::Real(0.5)),
            ],
        );
    }
    assert_eq!(result(&db, "physical.unit_price_gp == 0.005"), vec![1]);
    assert_eq!(
        result(
            &db,
            "embedded.equipment.exists(e, e.physical.unit_price_gp == 0.005)"
        ),
        vec![2]
    );
    assert!(result(&db, "physical.unit_price_gp > 0.005").is_empty());
    db.execute(
        "UPDATE physical_projection SET price_per_item_cp_state='invalid',price_per_item_cp=NULL",
        [],
    )
    .unwrap();
    assert!(result(&db, "!(physical.unit_price_gp > 10)").is_empty());
}

#[test]
fn retired_filter_names_are_rejected_without_aliases() {
    for expression in [
        "actor.items.exists(i,true)",
        "actor.level > 1",
        "item.level > 1",
        "record.kind == 'spell'",
        "actor.speeds.exists(s,s.value>20)",
        "physical.price.per_item_cp > 100",
    ] {
        assert!(parse_where(expression).is_err(), "{expression}");
    }
    let catalog = query_capabilities().unwrap();
    let mut scopes = catalog
        .fields
        .iter()
        .filter(|f| f.scope.is_none() && f.path.starts_with("embedded."))
        .map(|f| f.path.as_str())
        .collect::<Vec<_>>();
    scopes.sort_unstable();
    assert_eq!(
        scopes,
        [
            "embedded.abilities",
            "embedded.afflictions",
            "embedded.ancestries",
            "embedded.backgrounds",
            "embedded.campaign_features",
            "embedded.classes",
            "embedded.conditions",
            "embedded.deities",
            "embedded.effects",
            "embedded.equipment",
            "embedded.feats",
            "embedded.heritages",
            "embedded.kits",
            "embedded.lore",
            "embedded.spellcasting_entries",
            "embedded.spells",
            "embedded.strikes",
        ]
    );
    assert!(
        catalog
            .fields
            .iter()
            .any(|f| f.id == "embedded.equipment[].kind")
    );
    assert!(
        !catalog
            .fields
            .iter()
            .any(|f| f.id == "embedded.spells[].level")
    );
    assert_eq!(
        catalog
            .fields
            .iter()
            .find(|f| f.id == "physical.unit_price_gp")
            .unwrap()
            .units
            .as_deref(),
        Some("gp")
    );
}

#[test]
fn unavailable_embedded_membership_does_not_become_empty() {
    let db = database();
    root(&db, 1, "npc", "common");
    row(
        &db,
        "actor_projection",
        &[("record_id", 1.into()), ("items_state", text("value"))],
    );
    row(
        &db,
        "actor_items",
        &[
            ("id", 10.into()),
            ("record_id", 1.into()),
            ("original_index", 0.into()),
            ("owner_selector_json", text("{}")),
            ("source_type_state", text("invalid")),
        ],
    );
    assert!(result(&db, "embedded.spells.exists(s,true)").is_empty());
    assert!(result(&db, "!embedded.spells.exists(s,true)").is_empty());
    row(
        &db,
        "actor_items",
        &[
            ("id", 11.into()),
            ("record_id", 1.into()),
            ("original_index", 1.into()),
            ("owner_selector_json", text("{}")),
            ("source_type_state", text("value")),
            ("source_type", text("spell")),
        ],
    );
    assert_eq!(result(&db, "embedded.spells.exists(s,true)"), vec![1]);
}

#[test]
fn consumable_damage_fields_share_root_and_embedded_semantics() {
    let db = database();
    root(&db, 1, "consumable", "common");
    root(&db, 2, "npc", "common");
    root(&db, 3, "consumable", "common");
    row(
        &db,
        "actor_projection",
        &[("record_id", 2.into()), ("items_state", text("value"))],
    );
    row(
        &db,
        "actor_items",
        &[
            ("id", 10.into()),
            ("record_id", 2.into()),
            ("original_index", 0.into()),
            ("owner_selector_json", text("{}")),
            ("source_type_state", text("value")),
            ("source_type", text("consumable")),
        ],
    );
    for (id, root_id, item_id) in [(1, 1.into(), Value::Null), (2, Value::Null, 10.into())] {
        row(
            &db,
            "physical_projection",
            &[
                ("id", id.into()),
                ("root_record_id", root_id),
                ("actor_item_id", item_id),
                ("consumable_damage_kind_state", text("value")),
                ("consumable_damage_kind", text("healing")),
                ("consumable_damage_type_state", text("value")),
                ("consumable_damage_type", text("vitality")),
            ],
        );
    }
    row(
        &db,
        "physical_projection",
        &[
            ("id", 3.into()),
            ("root_record_id", 3.into()),
            ("consumable_damage_kind_state", text("null")),
            ("consumable_damage_type_state", text("missing")),
        ],
    );
    assert_eq!(
        result(
            &db,
            "consumable.damage.kind == 'healing' && consumable.damage.type == 'vitality'"
        ),
        vec![1]
    );
    assert_eq!(
        result(
            &db,
            "embedded.equipment.exists(e, e.consumable.damage.kind == 'healing' && e.consumable.damage.type == 'vitality')"
        ),
        vec![2]
    );
    assert_eq!(
        result(&db, "!(consumable.damage.kind == 'damage')"),
        vec![1]
    );
    assert_eq!(
        result(&db, "availability['consumable.damage.kind'] == 'null'"),
        vec![3]
    );
    assert_eq!(
        result(&db, "availability['consumable.damage.type']=='missing'"),
        [3]
    );
}

#[test]
fn reference_numeric_filters_use_authored_root_and_embedded_values() {
    let db = database();
    let mut ids = crate::projections::ProjectionIds::default();
    let armor = json!({"_id":"armor00000000000","type":"armor","system":{"baseItem":"chain-mail","strength":3,"checkPenalty":-2,"speedPenalty":-5}});
    let fixtures = vec![
        (
            "Actor",
            json!({"_id":"npc0000000000000","type":"npc","system":{"abilities":{"str":{"mod":0}},"skills":{"athletics":{"base":20}}}}),
        ),
        (
            "Actor",
            json!({"_id":"char000000000000","type":"character","system":{"abilities":{"str":{"mod":5}},"skills":{"athletics":{"rank":3}}}}),
        ),
        ("Item", armor.clone()),
        (
            "Item",
            json!({"_id":"weapon0000000000","type":"weapon","system":{"damage":{"dice":2,"die":"d8"}}}),
        ),
        (
            "Item",
            json!({"_id":"shield0000000000","type":"shield","system":{"acBonus":2,"hp":{"max":25}}}),
        ),
        (
            "Actor",
            json!({"_id":"hazard0000000000","type":"hazard","system":{"attributes":{"stealth":{"value":-1}}}}),
        ),
        (
            "Actor",
            json!({"_id":"carrier000000000","type":"npc","items":[armor]}),
        ),
        (
            "Actor",
            json!({"_id":"null000000000000","type":"npc","system":{"skills":{"athletics":{"base":null}}}}),
        ),
        (
            "Actor",
            json!({"_id":"invalid000000000","type":"npc","system":{"skills":{"athletics":{"base":"bad"}}}}),
        ),
        (
            "Item",
            json!({"_id":"bomb000000000000","type":"consumable","system":{"baseItem":"alchemical-bomb"}}),
        ),
        (
            "Item",
            json!({"_id":"bombweapon000000","type":"weapon","system":{"baseItem":"alchemical-bomb"}}),
        ),
        (
            "Item",
            json!({"_id":"nullbase00000000","type":"consumable","system":{"baseItem":null}}),
        ),
        (
            "Item",
            json!({"_id":"badbase000000000","type":"consumable","system":{"baseItem":3}}),
        ),
    ];
    for (index, (document, raw)) in fixtures.into_iter().enumerate() {
        let input = crate::foundation_tests::record("test", document, raw);
        db.execute(
            "INSERT INTO record_identity(id,key,availability) VALUES(?,?,'available')",
            rusqlite::params![index as i64 + 1, input.record.key().to_string()],
        )
        .unwrap();
        for row in crate::projections::root_rows(
            &input,
            "Test",
            index as i64 + 1,
            &mut ids,
            &atlas_record::progression::CreationInput::read(&input.record).project(None, &[]),
        )
        .unwrap()
        {
            row.insert(&db).unwrap();
        }
    }
    assert_eq!(result(&db, "skills.athletics.modifier >= 20"), vec![1]);
    assert_eq!(result(&db, "skills.athletics.rank == 3"), vec![2]);
    assert_eq!(result(&db, "abilities.str.modifier == 0"), vec![1]);
    assert_eq!(result(&db, "abilities.str.modifier == 5"), vec![2]);
    assert_eq!(
        result(
            &db,
            "armor.strength == 3 && armor.check_penalty == -2 && armor.speed_penalty == -5"
        ),
        vec![3]
    );
    assert_eq!(
        result(
            &db,
            "embedded.equipment.exists(i, i.armor.check_penalty == -2 && i.armor.strength == 3)"
        ),
        vec![7]
    );
    assert_eq!(
        result(
            &db,
            "weapon.damage.dice == 2 && weapon.damage.die_faces == 8"
        ),
        vec![4]
    );
    assert_eq!(
        result(&db, "shield.ac_bonus == 2 && shield.broken_threshold == 12"),
        vec![5]
    );
    assert_eq!(result(&db, "hazard.stealth == -1"), vec![6]);
    assert_eq!(
        result(&db, "physical.base_type == 'alchemical-bomb'"),
        vec![10, 11]
    );
    assert_eq!(result(&db, "physical.base_type == 'chain-mail'"), vec![3]);
    let field = "physical.base_type";
    let literal = QueryLiteral::String("chain-mail".into());
    for query_text in ["Chain Mail", "chain-mail"] {
        let vocabulary = crate::discovery::field_vocabulary(
            &db,
            &crate::discovery::QueryVocabularyRequest {
                field: field.into(),
                eligible_keys: None,
                text: Some(query_text.into()),
                offset: 0,
                limit: 40,
                selected_values: vec![],
            },
        )
        .unwrap();
        assert_eq!(vocabulary.total_values, 1);
        assert_eq!(vocabulary.options[0].value, literal);

        let contextual = available(
            crate::discovery::field_values(
                &db,
                None,
                &crate::discovery::QueryValuesRequest {
                    field: field.into(),
                    clause_id: None,
                    query: parse_where("true").unwrap(),
                    context: crate::discovery::QueryFacetContext {
                        eligible_keys: None,
                    },
                    text: Some(query_text.into()),
                    offset: 0,
                    limit: 40,
                    only_matching: true,
                },
            )
            .unwrap(),
        );
        assert_eq!(contextual.total_values, 1);
        assert_eq!(contextual.options[0].value, literal);
    }
    assert_eq!(
        result(
            &db,
            "embedded.equipment.exists(i, i.physical.base_type == 'chain-mail')"
        ),
        vec![7]
    );
    assert_eq!(
        result(&db, "availability['physical.base_type'] == 'null'"),
        vec![12]
    );
    assert_eq!(
        result(&db, "availability['physical.base_type'] == 'invalid'"),
        vec![13]
    );
    assert_eq!(
        result(&db, "availability['skills.athletics.modifier'] == 'null'"),
        vec![8]
    );
    assert_eq!(
        result(
            &db,
            "availability['skills.athletics.modifier'] == 'invalid'"
        ),
        vec![9]
    );
    assert_eq!(
        result(&db, "skills.athletics.modifier != 20"),
        Vec::<i64>::new()
    );
}

#[test]
fn authored_sense_qualifiers_share_one_member_and_keep_unknown_states() {
    let db = database();
    for (id, state) in [
        (1, "value"),
        (2, "value"),
        (3, "missing"),
        (4, "value"),
        (5, "value"),
        (6, "value"),
        (7, "value"),
    ] {
        root(&db, id, "npc", "common");
        row(
            &db,
            "actor_projection",
            &[("record_id", id.into()), ("senses_state", text(state))],
        );
    }
    for (id, root, sense, acuity, range, state) in [
        (1, 1, "darkvision", "precise", 30, "value"),
        (2, 1, "tremorsense", "imprecise", 60, "value"),
        (3, 2, "darkvision", "imprecise", 60, "value"),
        (4, 2, "tremorsense", "precise", 30, "value"),
        (5, 5, "darkvision", "precise", 0, "invalid"),
        (6, 6, "greater-darkvision", "precise", 0, "missing"),
        (7, 7, "scent", "imprecise", 0, "missing"),
    ] {
        row(
            &db,
            "actor_senses",
            &[
                ("id", id.into()),
                ("record_id", root.into()),
                ("original_index", id.into()),
                ("type_state", text("value")),
                ("type", text(sense)),
                (
                    "acuity_state",
                    text(if root == 6 { "missing" } else { "value" }),
                ),
                ("acuity", if root == 6 { Value::Null } else { text(acuity) }),
                ("range_state", text(state)),
                (
                    "range",
                    if state == "value" {
                        range.into()
                    } else {
                        Value::Null
                    },
                ),
            ],
        );
    }
    assert_eq!(
        result(
            &db,
            "senses.exists(s,s.type=='darkvision' && s.acuity=='precise' && s.range>=60)"
        ),
        Vec::<i64>::new()
    );
    assert_eq!(
        result(
            &db,
            "senses.exists(s,s.type=='darkvision' && s.acuity=='precise' && s.range>=30)"
        ),
        vec![1]
    );
    assert_eq!(
        result(
            &db,
            "senses.exists(s,s.type=='darkvision' && s.acuity=='imprecise' && s.range>=60)"
        ),
        vec![2]
    );
    assert_eq!(
        result(&db, "!senses.exists(s,s.type=='darkvision' && s.range>=60)"),
        vec![1, 4, 6, 7]
    );
    assert_eq!(
        result(&db, "senses.exists(s,s.availability['range']=='invalid')"),
        vec![5]
    );
    assert_eq!(result(&db, "senses.exists(s,s.range>=60)"), vec![1, 2, 6]);
    assert_eq!(
        result(
            &db,
            "senses.exists(s,s.type=='greater-darkvision' && s.acuity=='precise' && s.range>=60)"
        ),
        vec![6]
    );
    assert_eq!(result(&db, "senses.exists(s,s.range<=30)"), vec![1, 2]);
}

#[test]
fn armor_group_filters_root_and_immediate_equipment_without_promoting_membership() {
    let db = database();
    root(&db, 1, "armor", "common");
    root(&db, 2, "npc", "common");
    row(
        &db,
        "actor_projection",
        &[("record_id", 2.into()), ("items_state", text("value"))],
    );
    row(
        &db,
        "actor_items",
        &[
            ("id", 1.into()),
            ("record_id", 2.into()),
            ("original_index", 0.into()),
            ("owner_selector_json", text("[]")),
            ("source_type_state", text("value")),
            ("source_type", text("armor")),
        ],
    );
    row(
        &db,
        "physical_projection",
        &[("id", 1.into()), ("root_record_id", 1.into())],
    );
    row(
        &db,
        "physical_projection",
        &[("id", 2.into()), ("actor_item_id", 1.into())],
    );
    row(
        &db,
        "armor_projection",
        &[
            ("physical_id", 1.into()),
            ("armor_group_state", text("value")),
            ("armor_group", text("chain")),
        ],
    );
    row(
        &db,
        "armor_projection",
        &[
            ("physical_id", 2.into()),
            ("armor_group_state", text("value")),
            ("armor_group", text("plate")),
        ],
    );
    assert_eq!(result(&db, "armor.group=='chain'"), vec![1]);
    assert_eq!(result(&db, "armor.group=='plate'"), Vec::<i64>::new());
    assert_eq!(
        result(&db, "embedded.equipment.exists(i,i.armor.group=='plate')"),
        vec![2]
    );
    assert_eq!(
        result(
            &db,
            "armor.group=='chain' || embedded.equipment.exists(i,i.armor.group=='plate')"
        ),
        vec![1, 2]
    );
}

#[test]
fn filtered_links_preserve_direction_scope_and_unknown_witnesses() {
    let db = database();
    for id in [1, 2, 5, 6, 8] {
        root(&db, id, "npc", "common");
    }
    root(&db, 3, "weapon", "uncommon");
    root(&db, 4, "weapon", "common");
    root(&db, 7, "weapon", "rare");
    root(&db, 9, "armor", "rare");
    db.execute(
        "UPDATE records SET rarity_state='missing',rarity=NULL WHERE record_id=4",
        [],
    )
    .unwrap();
    db.execute_batch(
        "INSERT INTO relationship_occurrences(record_id,owners_json,field_path,ordinal,origin,kind,resolution,target_record_id,target_owners_json)
         VALUES (1,'[{}]','/description',0,'content','Reference','resolved_record',3,NULL),
                (1,'[{}]','/description',1,'content','Reference','resolved_record',3,NULL),
                (2,'[]','/description',0,'content','Reference','resolved_record',4,NULL),
                (5,'[]','/description',0,'content','Reference','resolved_owned',3,'[{}]'),
                (6,'[]','/description',0,'content','Reference','resolved_record',7,NULL),
                (8,'[]','/description',0,'content','Reference','unresolved',NULL,NULL),
                (1,'[{}]','/description',2,'content','Reference','resolved_record',4,NULL),
                (1,'[{}]','/description',3,'content','Reference','resolved_record',9,NULL);",
    ).unwrap();
    assert_eq!(
        result(
            &db,
            "source.type == 'npc' && links_to_matching(rarity == 'uncommon')"
        ),
        vec![1]
    );
    assert!(result(&db, "links_to_matching(rarity == 'uncommon', 'main_entry')").is_empty());
    assert_eq!(
        result(
            &db,
            "source.type == 'npc' && !links_to_matching(rarity == 'uncommon')"
        ),
        vec![5, 6, 8]
    );
    assert_eq!(
        result(&db, "linked_from_matching(source.type == 'npc')"),
        vec![3, 4, 7, 9]
    );
    assert_eq!(
        result(
            &db,
            "linked_from_matching(source.type == 'npc', 'main_entry')"
        ),
        vec![3, 4, 7]
    );
    assert!(
        result(
            &db,
            "links_to_matching(source.type == 'armor' && rarity == 'uncommon')"
        )
        .is_empty()
    );
    assert_eq!(
        result(
            &db,
            "source.type == 'armor' || links_to_matching(rarity == 'uncommon')"
        ),
        vec![1, 9]
    );
    assert!(parse_where("links_to_matching(links_to_matching(rarity == 'common'))").is_err());
}

#[test]
fn static_kind_catalog_declares_groups_dynamic_syntax_and_independent_embedded_choices() {
    let catalog = query_capabilities().unwrap();
    assert_eq!(catalog.version, 29);
    let kind = catalog
        .fields
        .iter()
        .find(|field| field.id == "kind")
        .unwrap();
    assert_eq!(kind.value_discovery, QueryValueDiscovery::OpenValues);
    let group = |id: &str| kind.choice_groups.iter().find(|g| g.id == id).unwrap();
    assert_eq!(
        group("all_spells").children,
        ["cantrip", "focus_spell", "ritual", "spell"]
    );
    assert_eq!(
        group("journal").dynamic_child_prefix.as_deref(),
        Some("journal_pack/")
    );
    assert!(
        catalog
            .fields
            .iter()
            .filter(|field| field.id != "kind")
            .all(|field| field.choice_groups.is_empty())
    );
    let embedded = catalog
        .fields
        .iter()
        .find(|field| field.id == "embedded.equipment[].kind")
        .unwrap();
    assert!(embedded.choices.iter().any(|v| v == "equipment"));
    assert_eq!(embedded.value_discovery, QueryValueDiscovery::ClosedChoices);
}

#[test]
fn kind_predicates_distinguish_authored_categories_partial_records_and_groups() {
    let db = database();
    for (id, family) in [
        (1, "feat"),
        (2, "feat"),
        (3, "feat"),
        (4, "campaignFeature"),
        (5, "spell"),
        (6, "spell"),
        (7, "spell"),
        (8, "weapon"),
        (9, "equipment"),
        (10, "spell"),
        (11, "spell"),
        (12, "spell"),
    ] {
        root(&db, id, family, "common");
    }
    for (id, state, category) in [
        (1, "value", Some("classfeature")),
        (2, "value", Some("curse")),
        (3, "missing", None),
        (4, "missing", None),
    ] {
        row(
            &db,
            "ability_projection",
            &[
                ("id", id.into()),
                ("root_record_id", id.into()),
                ("category_state", text(state)),
                ("category", category.map_or(Value::Null, text)),
            ],
        );
    }
    for (id, ritual, focus, rank) in [
        (5, Some(1), Some(1), 3),
        (6, Some(0), Some(0), 1),
        (7, None, None, 1),
        (10, Some(0), Some(0), 1),
        (11, Some(0), Some(1), 3),
        (12, Some(0), Some(1), 1),
    ] {
        row(
            &db,
            "spell_projection",
            &[
                ("id", id.into()),
                ("root_record_id", id.into()),
                (
                    "ritual_state",
                    text(if ritual.is_some() { "value" } else { "missing" }),
                ),
                ("ritual", ritual.map_or(Value::Null, Value::from)),
                (
                    "focus_state",
                    text(if focus.is_some() { "value" } else { "missing" }),
                ),
                ("focus", focus.map_or(Value::Null, Value::from)),
                ("rank_state", text("value")),
                ("rank", rank.into()),
            ],
        );
    }
    db.execute(
        "INSERT INTO trait_members
         SELECT 'cantrip',key,'[]',1,NULL FROM records WHERE record_id IN (5,10,11)",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE records SET traits_state='missing' WHERE record_id=7",
        [],
    )
    .unwrap();
    // Toolbar eligibility uses the same public selectors with their declared source families.
    for (id, selector) in [
        (1, "class_feature"),
        (2, "deity_curse"),
        (4, "kingdom_and_warfare"),
        (5, "ritual"),
        (6, "spell"),
        (8, "weapon"),
        (9, "general_equipment"),
        (10, "cantrip"),
        (12, "focus_spell"),
    ] {
        let (kind, family): (String, String) = db
            .query_row(
                &format!(
                    "SELECT {}, r.source_type FROM records r WHERE r.record_id=?",
                    root_kind::CLASSIFICATION_SQL
                ),
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(kind, selector);
        let declared = atlas_domain::root_kind::ROOT_KINDS
            .iter()
            .find(|choice| choice.id == selector)
            .unwrap();
        assert_eq!(declared.source_family, Some(family.as_str()), "{selector}");
    }
    for (selector, ids) in [
        ("class_feature", vec![1]),
        ("character_advancement", vec![1]),
        ("all_deities", vec![2]),
        ("deity_curse", vec![2]),
        ("kingdom_and_warfare", vec![4]),
        ("all_spells", vec![5, 6, 7, 10, 11, 12]),
        ("cantrip", vec![10, 11]),
        ("focus_spell", vec![12]),
        ("spell", vec![6, 7]),
        ("ritual", vec![5]),
        ("all_equipment", vec![8, 9]),
        ("general_equipment", vec![9]),
    ] {
        assert_eq!(result(&db, &format!("kind=='{selector}'")), ids);
    }
    assert_eq!(
        result(&db, "kind=='all_equipment' && kind!='weapon'"),
        vec![9]
    );
    assert_eq!(
        result(&db, "kind in ['all_spells','spell','ritual']"),
        vec![5, 6, 7, 10, 11, 12]
    );
    assert_eq!(
        result(&db, "kind in ['spell','focus_spell']"),
        vec![6, 7, 12]
    );
    assert_eq!(
        result(&db, "kind == 'all_spells' && kind != 'cantrip'"),
        vec![5, 6, 7, 12]
    );
    assert_eq!(
        result(&db, "kind == 'all_spells' && kind != 'spell'"),
        vec![5, 10, 11, 12]
    );
    assert_eq!(
        result(&db, "kind == 'all_spells' && kind != 'focus_spell'"),
        vec![5, 6, 7, 10, 11]
    );
    assert_eq!(
        result(&db, "kind == 'focus_spell' && spell.rank == 1"),
        vec![12]
    );
    assert_eq!(
        result(&db, "kind == 'cantrip' && spell.rank == 3"),
        vec![11]
    );
    assert_eq!(result(&db, "spell.cantrip == true"), vec![5, 10, 11]);
    assert_eq!(result(&db, "spell.focus == true"), vec![5, 11, 12]);
    assert_eq!(result(&db, "availability['kind']=='missing'"), vec![3]);
    assert_eq!(result(&db, "spell.ritual==false"), vec![6, 10, 11, 12]);
    assert!(!result(&db, "kind != 'army_tactic'").contains(&4));
    assert!(result(&db, "kind != 'army'").contains(&4));
    assert!(!result(&db, "!(kind=='spell')").contains(&3));
    for obsolete in [
        "lore",
        "feat",
        "equipment",
        "rule",
        "companion",
        "journal_pack/",
    ] {
        assert!(
            parse_where(&format!("kind == '{obsolete}'")).is_err(),
            "{obsolete}"
        );
    }
}

#[test]
fn kind_facet_uses_context_and_source_pack_id_for_nested_and_dynamic_options() {
    use crate::discovery::{
        QueryFacetContext, QueryValueCountsRequest, QueryValuesRequest, field_value_counts,
        field_values,
    };
    let db = database();
    root(&db, 1, "weapon", "rare");
    root(&db, 2, "armor", "common");
    root(&db, 3, "ancestry", "rare");
    root(&db, 4, "unused", "common");
    db.execute(
        "UPDATE records SET document_kind='JournalEntry' WHERE record_id=4",
        [],
    )
    .unwrap();
    db.execute("UPDATE packs SET label='Unusual Journal Label'", [])
        .unwrap();
    let predicate: QueryPredicate = serde_json::from_value(json!({"kind":"all_of","children":[
        {"kind":"compare","field":"rarity","op":"eq","value":"rare"},
        {"clause_id":"picked","kind":"in","field":"kind","values":["all_equipment"]}]}))
    .unwrap();
    let request = QueryValuesRequest {
        only_matching: false,
        field: "kind".into(),
        clause_id: Some("picked".into()),
        query: validate_query(&predicate).unwrap(),
        context: QueryFacetContext::default(),
        text: None,
        offset: 0,
        limit: 100,
    };
    let opts = available(field_values(&db, None, &request).unwrap());
    let count = |opts: &atlas_domain::QueryValueOptions, key: &str| {
        opts.options
            .iter()
            .find(|o| o.value == QueryLiteral::String(key.into()))
            .unwrap()
            .distinct_roots
    };
    assert_eq!(count(&opts, "all_equipment"), 1);
    assert_eq!(count(&opts, "weapon"), 1);
    assert_eq!(count(&opts, "armor"), 0);
    assert_eq!(count(&opts, "character_creation"), 1);
    assert_eq!(count(&opts, "journal_pack/test"), 0);
    let absent = "journal_pack/absent";
    let request = QueryValueCountsRequest {
        field: "kind".into(),
        clause_id: None,
        query: parse_where("true").unwrap(),
        context: QueryFacetContext::default(),
        values: [
            "all_equipment",
            "weapon",
            "journal",
            "journal_pack/test",
            absent,
        ]
        .into_iter()
        .map(|v| QueryLiteral::String(v.into()))
        .collect(),
    };
    let opts = available(field_value_counts(&db, None, &request).unwrap());
    assert_eq!(
        opts.options
            .iter()
            .map(|o| o.distinct_roots)
            .collect::<Vec<_>>(),
        vec![2, 1, 1, 1, 0]
    );
    assert_eq!(
        result(&db, "kind in ['journal_pack/test','journal']"),
        vec![4]
    );
    let request = QueryValuesRequest {
        only_matching: false,
        field: "kind".into(),
        clause_id: None,
        query: parse_where("true").unwrap(),
        context: QueryFacetContext::default(),
        text: Some("unusual".into()),
        offset: 0,
        limit: 1,
    };
    assert_eq!(
        available(field_values(&db, None, &request).unwrap()).options[0].value,
        QueryLiteral::String("journal_pack/test".into())
    );
}

/// Keep query fixtures independent of source parsing. Only the checked
/// projection feeds the SQL relation, including unsupported and repeated leaves.
pub(super) fn prerequisite(db: &Connection, id: i64, expression: serde_json::Value) {
    use atlas_record::progression::EntryCondition;
    let expression: EntryCondition = serde_json::from_value(expression).unwrap();
    db.execute(
        "INSERT INTO record_progression(record_id, part, requirements_json) VALUES (?,0,?)",
        rusqlite::params![id, json!([{"expression":expression}]).to_string()],
    )
    .unwrap();
    let mut ordinal = 0;
    expression.visit(&mut "0".to_string(),0,false,&mut |leaf,path,_,_|{
        if let Some((family,members))=prerequisite_members(leaf){
            db.execute(
                "INSERT INTO progression_edges(kind,owner_record_id,source_subject,target_record_id,field_path,
                    occurrence_path,ordinal,search_family,search_members_json)
                 VALUES ('prerequisite',?1,'fixture',?1,'/system/prerequisites',?2,?3,?4,?5)",
                rusqlite::params![id,path,ordinal,family,members],
            ).unwrap();
            ordinal+=1;
        }
    });
}

#[test]
fn feat_skill_prerequisites_bind_the_skill_and_written_rank_to_one_modeled_leaf() {
    let db = database();
    for id in 1..=5 {
        root(&db, id, "feat", "common");
    }
    root(&db, 6, "action", "common");
    let skill = |name, rank| json!({"kind":"test","value":{"kind":"proficiency","subject":{"kind":"skill","name":name},"minimum":rank}});
    let group = |name, rank| json!({"kind":"test","value":{"kind":"proficiency","subject":{"kind":"skill_group","group":name},"minimum":rank}});
    for (id, expression) in [
        (
            1,
            json!({"kind":"any","value":[skill("Acrobatics", "trained"), skill("Athletics", "expert")]}),
        ),
        (
            2,
            json!({"kind":"all","value":[group("any_skill", "expert"), group("any_skill", "trained"), {"kind":"test","value":{"kind":"unresolved", "text":"context"}}]}),
        ),
        (3, group("recall_knowledge", "expert")),
        (4, skill("Acrobatics", "expert")),
    ] {
        prerequisite(&db, id, expression);
    }
    for (expression, expected) in [
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank == 'expert')",
            vec![2, 4],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank == 'trained')",
            vec![1, 2],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics')",
            vec![1, 2, 4],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'athletics' && p.rank == 'expert')",
            vec![1, 2],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank == 'master')",
            vec![],
        ),
        (
            "!feat.skill_prerequisites.exists(p, p.skill == 'acrobatics')",
            vec![3, 5],
        ),
    ] {
        assert_eq!(result(&db, expression), expected, "{expression}");
    }
    for (expression, expected) in [
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank >= 'expert')",
            vec![2, 4],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank <= 'trained')",
            vec![1, 2],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank >= 'trained')",
            vec![1, 2, 4],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank <= 'expert')",
            vec![1, 2, 4],
        ),
        (
            "feat.skill_prerequisites.exists(p, p.skill == 'acrobatics' && p.rank >= 'master')",
            vec![],
        ),
    ] {
        assert_eq!(result(&db, expression), expected, "{expression}");
    }
    assert!(parse_where("feat.skill_prerequisites.exists(p, p.skill >= 'acrobatics')").is_err());
    let counts = available(
        crate::discovery::field_counts(
            &db,
            None,
            &crate::discovery::QueryCountsRequest {
                field: "feat.skill_prerequisites[].skill".into(),
                query: parse_where("feat.skill_prerequisites.exists(p, p.skill == 'acrobatics')")
                    .unwrap(),
                clause_id: None,
                context: crate::discovery::QueryFacetContext::default(),
            },
        )
        .unwrap(),
    );
    assert_eq!(
        counts
            .states
            .iter()
            .find(|state| state.state == QueryFieldState::Value)
            .unwrap()
            .distinct_roots,
        3
    );
}

#[test]
fn feat_attribute_prerequisites_match_the_written_modifier_for_one_attribute() {
    let db = database();
    for id in 1..=4 {
        root(&db, id, "feat", "common");
    }
    root(&db, 5, "action", "common");
    let attribute = |name, minimum| json!({"kind":"test","value":{"kind":"attribute_minimum","attribute":name,"minimum":minimum}});
    let unresolved = json!({"kind":"test","value":{"kind":"unresolved","text":"Strength 16"}});
    let skill = json!({"kind":"test","value":{"kind":"proficiency","subject":{"kind":"skill","name":"Acrobatics"},"minimum":"trained"}});
    for (id, expression) in [
        (
            1,
            json!({"kind":"all","value":[skill, {"kind":"any","value":[attribute("strength", 2), attribute("dexterity", 3)]}]}),
        ),
        (2, attribute("strength", 3)),
        (3, unresolved),
        (5, attribute("strength", 4)),
    ] {
        prerequisite(&db, id, expression);
    }
    for (expression, expected) in [
        (
            "feat.attribute_prerequisites.exists(p, p.attribute == 'strength' && p.minimum == 2)",
            vec![1],
        ),
        (
            "feat.attribute_prerequisites.exists(p, p.attribute == 'strength' && p.minimum >= 3)",
            vec![2],
        ),
        (
            "feat.attribute_prerequisites.exists(p, p.attribute == 'strength' && p.minimum <= 2)",
            vec![1],
        ),
        (
            "feat.attribute_prerequisites.exists(p, p.attribute == 'dexterity' && p.minimum >= 3) && feat.skill_prerequisites.exists(p, p.skill == 'acrobatics')",
            vec![1],
        ),
        (
            "feat.attribute_prerequisites.exists(p, p.minimum >= 3)",
            vec![1, 2],
        ),
        ("feat.attribute_prerequisites.exists(p, true)", vec![1, 2]),
    ] {
        assert_eq!(result(&db, expression), expected, "{expression}");
    }

    let counts = available(
        crate::discovery::field_counts(
            &db,
            None,
            &crate::discovery::QueryCountsRequest {
                field: "feat.attribute_prerequisites[].minimum".into(),
                query: parse_where("feat.attribute_prerequisites.exists(p, true)").unwrap(),
                clause_id: None,
                context: crate::discovery::QueryFacetContext::default(),
            },
        )
        .unwrap(),
    );
    assert_eq!(counts.minimum, Some(2.into()));
    assert_eq!(counts.maximum, Some(3.into()));

    let attribute =
        crate::discovery::query_field_definition("feat.attribute_prerequisites[].attribute")
            .unwrap();
    assert_eq!(
        attribute.choices,
        [
            "strength",
            "dexterity",
            "constitution",
            "intelligence",
            "wisdom",
            "charisma"
        ]
    );
}

#[test]
fn grouped_prerequisite_facet_counts_agree_with_exact_replacement_searches() {
    use crate::discovery::{
        QueryFacetContext, QueryValueCountsRequest, QueryValuesRequest, field_value_counts,
        field_values,
    };
    let db = database();
    let skill = |name, rank| json!({"kind":"test","value":{"kind":"proficiency","subject":{"kind":"skill","name":name},"minimum":rank}});
    let any_skill = |rank| json!({"kind":"test","value":{"kind":"proficiency","subject":{"kind":"skill_group","group":"any_skill"},"minimum":rank}});
    let attribute = |name, minimum| json!({"kind":"test","value":{"kind":"attribute_minimum","attribute":name,"minimum":minimum}});
    for (id, members) in [
        (
            1,
            vec![
                skill("Acrobatics", "trained"),
                skill("Athletics", "expert"),
                skill("Athletics", "expert"),
                attribute("strength", 2),
                attribute("dexterity", 3),
            ],
        ),
        (
            2,
            vec![
                any_skill("expert"),
                skill("Acrobatics", "expert"),
                skill("Athletics", "trained"),
                attribute("strength", 3),
            ],
        ),
        (
            3,
            vec![skill("Acrobatics", "master"), attribute("strength", 4)],
        ),
        (
            4,
            vec![skill("Acrobatics", "expert"), attribute("strength", 3)],
        ),
    ] {
        root(&db, id, "feat", "common");
        prerequisite(&db, id, json!({"kind":"any","value":members}));
    }
    db.execute("UPDATE records SET level=8 WHERE record_id=4", [])
        .unwrap();
    let root_conditions = "level_or_rank <= 4 && feat.skill_prerequisites.exists(q, q.skill == 'athletics' && q.rank <= 'expert')";
    let context = QueryFacetContext::default();
    for (collection, field, values, sibling, sibling_expression, expected) in [
        (
            "feat.skill_prerequisites",
            "skill",
            ["acrobatics", "athletics", "medicine"],
            json!({"kind":"compare","field":"rank","op":"gte","value":"expert"}),
            "p.rank >= 'expert'",
            [1, 2, 1],
        ),
        (
            "feat.skill_prerequisites",
            "rank",
            ["trained", "expert", "master"],
            json!({"kind":"compare","field":"skill","op":"eq","value":"acrobatics"}),
            "p.skill == 'acrobatics'",
            [1, 1, 0],
        ),
        (
            "feat.attribute_prerequisites",
            "attribute",
            ["strength", "dexterity", "intelligence"],
            json!({"kind":"compare","field":"minimum","op":"gte","value":3}),
            "p.minimum >= 3",
            [1, 1, 0],
        ),
    ] {
        let field_id = format!("{collection}[].{field}");
        let addressed: QueryPredicate = serde_json::from_value(json!({
            "kind": "exists", "collection":collection,"scope_id":"facet",
            "predicate":{"kind":"all_of","children":[
                {"kind":"compare","clause_id":"choice","field":field,"op":"eq","value":values[0]},
                sibling
            ]}
        }))
        .unwrap();
        let query = validate_query(&QueryPredicate::new(QueryExpression::AllOf {
            children: vec![
                parse_where(root_conditions).unwrap().predicate().clone(),
                addressed,
            ],
        }))
        .unwrap();
        let counts_request = QueryValueCountsRequest {
            field: field_id.clone(),
            clause_id: Some("choice".into()),
            query: query.clone(),
            context: context.clone(),
            values: values
                .iter()
                .map(|v| QueryLiteral::String((*v).into()))
                .collect(),
        };
        let exact = |value: &str| {
            result(&db, &format!("{root_conditions} && {collection}.exists(p, p.{field} == '{value}' && {sibling_expression})")).len() as u64
        };
        assert_eq!(
            values.map(exact),
            expected,
            "replacement searches for {field}"
        );
        let counts = available(field_value_counts(&db, None, &counts_request).unwrap());
        assert_eq!(
            counts
                .options
                .iter()
                .map(|option| option.distinct_roots)
                .collect::<Vec<_>>(),
            values.map(exact),
            "{field}"
        );
        let mut page_request = QueryValuesRequest {
            only_matching: true,
            field: field_id,
            clause_id: Some("choice".into()),
            query,
            context: context.clone(),
            text: Some(values[1].into()),
            offset: 0,
            limit: 2,
        };
        let page = available(field_values(&db, None, &page_request).unwrap());
        assert_eq!(page.total_values, 2);
        assert_eq!(page.options.len(), 2);
        for option in &page.options {
            let QueryLiteral::String(value) = &option.value else {
                panic!("expected categorical value")
            };
            assert_eq!(option.distinct_roots, exact(value));
            assert_eq!(option.selected, value == values[0]);
        }
        page_request.offset = 2;
        let retained = available(field_values(&db, None, &page_request).unwrap());
        assert_eq!(retained.total_values, 2);
        assert_eq!(retained.options.len(), 1);
        assert!(retained.options[0].selected);
        page_request.context.eligible_keys = Some(vec![]);
        let empty_page = available(field_values(&db, None, &page_request).unwrap());
        assert_eq!(empty_page.total_values, 1);
        assert_eq!(empty_page.options[0].distinct_roots, 0);
        let empty_counts = available(
            field_value_counts(
                &db,
                None,
                &QueryValueCountsRequest {
                    context: page_request.context,
                    ..counts_request.clone()
                },
            )
            .unwrap(),
        );
        assert_eq!(
            empty_counts
                .options
                .iter()
                .map(|o| o.distinct_roots)
                .collect::<Vec<_>>(),
            [0, 0, 0],
            "{field}"
        );
        let independent = available(
            field_value_counts(
                &db,
                None,
                &QueryValueCountsRequest {
                    clause_id: None,
                    query: parse_where(root_conditions).unwrap(),
                    ..counts_request
                },
            )
            .unwrap(),
        );
        assert_eq!(
            independent
                .options
                .iter()
                .map(|option| option.distinct_roots)
                .collect::<Vec<_>>(),
            values.map(|value| result(
                &db,
                &format!("{root_conditions} && {collection}.exists(p, p.{field} == '{value}')")
            )
            .len() as u64)
        );
    }
}

#[test]
fn companion_prerequisites_match_authored_categories_and_alternatives() {
    use crate::discovery::{QueryFacetContext, QueryValueCountsRequest, field_value_counts};
    let db = database();
    let simple = |capability| json!({"kind":"test","value":{"kind":"companion","capability":capability,"label":"companion"}});
    let qualified = |requirement| {
        json!({
            "kind":"test","value":{"kind":"build_condition","condition":{"kind":"qualified_companion","requirement":requirement},"label":"companion"}
        })
    };
    let has = |companion| qualified(json!({"kind":"has","companion":companion}));
    let alternatives = |children: Vec<serde_json::Value>| json!({"kind":"any","value":children});
    for (id, expression) in [
        (1, alternatives(vec![simple("familiar"), has("animal")])),
        (2, has("united")),
        (
            3,
            json!({"kind":"all","value":[has("dragon_animal"),
                alternatives(vec![simple("construct_companion"), simple("animal_companion")])
            ]}),
        ),
        (
            4,
            alternatives(vec![has("eidolon"), has("phantom_eidolon")]),
        ),
        (5, alternatives(vec![has("pet"), has("animal")])),
        (
            6,
            qualified(
                json!({"kind":"count","companion":"animal","count":{"kind":"at_least","count":2}}),
            ),
        ),
        (7, has("construct")),
        (
            8,
            json!({"kind":"test","value":{"kind":"record","record_key":"test:0000000000000001","label":"One","evidence":"exact_title"}}),
        ),
        (
            9,
            json!({"kind":"test","value":{"kind":"build_condition","label":"Deity","condition":{"kind":"divine","requirement":{"kind":"follows_a_deity"}}}}),
        ),
    ] {
        root(&db, id, "feat", "common");
        prerequisite(&db, id, expression);
    }
    root(&db, 10, "feat", "common");

    let category = |value: &str| {
        format!(
            "{COMPANION_PREREQUISITES}.exists(p, p.availability['category'] == 'value' && p.category == '{value}')"
        )
    };
    let any = format!("{COMPANION_PREREQUISITES}.exists(p, true)");
    assert_eq!(result(&db, &any), vec![1, 2, 3, 4, 5, 6, 7]);
    let categories = [
        ("animal_companion", vec![1, 3, 5, 6]),
        ("familiar", vec![1]),
        ("construct_companion", vec![3, 7]),
        ("eidolon", vec![4]),
        ("pet", vec![5]),
    ];
    for (value, expected) in &categories {
        assert_eq!(result(&db, &category(value)), *expected, "{value}");
    }
    assert_eq!(
        result(
            &db,
            &format!("{any} && !({})", category("animal_companion"))
        ),
        vec![2, 4, 7]
    );
    assert_eq!(
        result(
            &db,
            &format!(
                "{} && {}",
                category("animal_companion"),
                category("familiar")
            )
        ),
        vec![1]
    );
    assert!(parse_where(&category("united")).is_err());

    let counts = available(
        field_value_counts(
            &db,
            None,
            &QueryValueCountsRequest {
                field: COMPANION_PREREQUISITE_CATEGORY.into(),
                values: categories
                    .iter()
                    .map(|(value, _)| QueryLiteral::String((*value).into()))
                    .collect(),
                clause_id: None,
                query: parse_where("true").unwrap(),
                context: QueryFacetContext::default(),
            },
        )
        .unwrap(),
    );
    assert_eq!(
        counts
            .options
            .iter()
            .map(|option| option.distinct_roots)
            .collect::<Vec<_>>(),
        vec![4, 1, 2, 1, 1]
    );
}

pub(super) fn casting(requirement: serde_json::Value) -> serde_json::Value {
    let evidence = match requirement["kind"].as_str().unwrap() {
        "named_spell" => json!({"kind":"named_spell","name":"Spell","label":null,
            "operand_range":{"start":0,"end":5},"text_range":{"start":0,"end":5}}),
        "qualified" => json!({"kind":"authored","label":"Cast from slots"}),
        _ => json!({"kind":"standard"}),
    };
    json!({"kind":"test","value":{"kind":"casting","requirement":requirement,"evidence":evidence}})
}

#[test]
fn casting_prerequisites_keep_spell_and_access_on_one_authored_leaf() {
    use crate::discovery::{
        QueryFacetContext, QueryValuesRequest, QueryVocabularyRequest, field_values,
        field_vocabulary,
    };
    let db = database();
    let alpha = "test:0000000000000010";
    let beta = "test:0000000000000011";
    let stale = "test:0000000000000012";
    let named = |key, access: Option<&str>| {
        casting(json!({
            "kind":"named_spell","record_key":key,"qualification":null,
            "access":access.map(|kind| json!({"kind":kind}))
        }))
    };
    for (id, expression) in [
        (
            1,
            json!({"kind":"any","value":[named(alpha,Some("from_spell_slot")),named(beta,Some("in_repertoire"))]}),
        ),
        (2, named(alpha, None)),
        (3, named(alpha, Some("in_repertoire"))),
        (4, casting(json!({"kind":"focus_pool"}))),
        (
            5,
            casting(
                json!({"kind":"qualified","criterion":{"kind":"cast_rank","from_slots":true,"rank":1,"comparison":"at_least"}}),
            ),
        ),
        (6, casting(json!({"kind":"spell_slots"}))),
    ] {
        root(&db, id, "feat", "common");
        prerequisite(&db, id, expression);
    }
    for (id, name) in [(10, "Zeta Spell"), (11, "Alpha Spell")] {
        root(&db, id, "spell", "common");
        db.execute(
            "UPDATE records SET name_state='value', name=?1, name_lookup_key=lower(?1) WHERE record_id=?2",
            rusqlite::params![name,id],
        ).unwrap();
    }
    let specific = |key| {
        format!(
            "{CASTING_PREREQUISITES}.exists(p, p.availability['spell'] == 'value' && p.spell == '{key}')"
        )
    };
    let access = |key, route| {
        format!(
            "{CASTING_PREREQUISITES}.exists(p, p.availability['spell'] == 'value' && p.spell == '{key}' && p.availability['access'] == 'value' && p.access == '{route}')"
        )
    };
    for (query, expected) in [
        (
            format!("{CASTING_PREREQUISITES}.exists(p, true)"),
            vec![1, 2, 3, 4, 5, 6],
        ),
        (
            format!("{CASTING_PREREQUISITES}.exists(p, p.spell_slots == true)"),
            vec![1, 5, 6],
        ),
        (specific(alpha), vec![1, 2, 3]),
        (access(alpha, "in_repertoire"), vec![3]),
        (
            format!(
                "source.type == 'feat' && !({})",
                access(alpha, "in_repertoire")
            ),
            vec![1, 2, 4, 5, 6],
        ),
        (
            format!("source.type == 'feat' && !({})", specific(stale)),
            vec![1, 2, 3, 4, 5, 6],
        ),
    ] {
        assert_eq!(result(&db, &query), expected, "{query}");
    }
    assert!(parse_where(&specific("spell title")).is_err());

    let vocabulary = |text: Option<&str>, offset| {
        field_vocabulary(
            &db,
            &QueryVocabularyRequest {
                field: CASTING_PREREQUISITE_SPELL.into(),
                eligible_keys: None,
                text: text.map(str::to_owned),
                offset,
                limit: 1,
                selected_values: vec![],
            },
        )
        .unwrap()
    };
    assert_eq!(vocabulary(None, 0).total_values, 2);
    assert_eq!(
        vocabulary(None, 0).options[0].value,
        QueryLiteral::String(beta.into())
    );
    assert_eq!(
        vocabulary(None, 1).options[0].value,
        QueryLiteral::String(alpha.into())
    );
    assert_eq!(
        vocabulary(Some("zeta"), 0).options[0].value,
        QueryLiteral::String(alpha.into())
    );

    db.execute("UPDATE records SET name='Shared Spell', name_lookup_key='shared spell' WHERE record_id IN (10,11)", []).unwrap();
    assert_eq!(vocabulary(Some("shared"), 0).total_values, 2);
    assert_eq!(
        vocabulary(Some("shared"), 0).options[0].value,
        QueryLiteral::String(alpha.into())
    );
    assert_eq!(
        vocabulary(Some("shared"), 1).options[0].value,
        QueryLiteral::String(beta.into())
    );
    assert_eq!(result(&db, &specific(beta)), vec![1]);

    let query: QueryPredicate = serde_json::from_value(json!({
        "kind":"exists","collection":CASTING_PREREQUISITES,"scope_id":"casting",
        "predicate":{"kind":"all_of","children":[
            {"kind":"compare","field":"spell","clause_id":"choice","op":"eq","value":alpha},
            {"kind":"state_match","field":"spell","state":"value"},
            {"kind":"compare","field":"access","op":"eq","value":"in_repertoire"},
            {"kind":"state_match","field":"access","state":"value"}
        ]}
    }))
    .unwrap();
    let counts = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                field: CASTING_PREREQUISITE_SPELL.into(),
                clause_id: Some("choice".into()),
                query: validate_query(&query).unwrap(),
                context: QueryFacetContext {
                    eligible_keys: Some(vec!["test:0000000000000001".parse().unwrap()]),
                },
                only_matching: false,
                text: None,
                offset: 0,
                limit: 10,
            },
        )
        .unwrap(),
    );
    assert_eq!(
        counts
            .options
            .into_iter()
            .map(|option| (option.value, option.distinct_roots))
            .collect::<Vec<_>>(),
        vec![
            (QueryLiteral::String(alpha.into()), 0),
            (QueryLiteral::String(beta.into()), 1)
        ],
    );
}

#[test]
fn proficiency_grants_match_one_stage_and_count_distinct_providers() {
    use crate::discovery::{
        QueryFacetContext, QueryValueCountsRequest, QueryValuesRequest, field_value_counts,
        field_values,
    };
    let db = database();
    for id in 1..=5 {
        root(&db, id, "feat", "common");
    }
    root(&db, 6, "background", "common");
    root(&db, 7, "action", "common");
    for (id, category) in [(1, "ancestry"), (3, "class")] {
        row(
            &db,
            "ability_projection",
            &[
                ("id", id.into()),
                ("root_record_id", id.into()),
                ("category_state", text("value")),
                ("category", text(category)),
            ],
        );
    }
    // The first provider offers two paths into Expert. The second has both
    // the requested subject and rank, but never on the same outcome.
    for (id, ordinal, subject, rank, selection, duration, level) in [
        (1, 0, "deception", 2, "open", "temporary", None),
        (1, 1, "deception", 2, "named", "temporary", None),
        (2, 0, "deception", 1, "named", "permanent", None),
        (2, 1, "diplomacy", 2, "named", "permanent", None),
        (3, 0, "deception", 3, "automatic", "unknown", Some(7)),
        (4, 0, "perception", 2, "named", "permanent", None),
        (4, 1, "perception", 3, "named", "permanent", Some(17)),
        (6, 0, "deception", 1, "fixed", "permanent", None),
    ] {
        db.execute("INSERT INTO progression_outcomes
            (owner_record_id,ordinal,field_path,target_subject,operation,subject,rank,selection,duration,level,timing,earliest_level,grant_part,step_index,effect_index,member_index)
            VALUES(?,?,'/system/rules/0',?,'proficiency_floor',?,?,?,?,?,?,?,1,0,?2,-1)",
            rusqlite::params![id, ordinal, format!("{subject}:{rank}"), subject, rank, selection, duration, level,
                match id {1=>"daily_preparations",2=>"acquisition", _ if level.is_some()=>"level",_=>"unknown"},
                match id {1=>Some(9),2=>Some(2),_=>level}]).unwrap();
    }
    for (condition, expected) in [
        (
            "g.timing == 'acquisition' && g.subject == 'deception'",
            vec![2],
        ),
        ("g.earliest_level <= 9", vec![1, 2, 3]),
        ("g.earliest_level > 9", vec![4]),
        (
            "g.timing == 'daily_preparations' && g.earliest_level == 9",
            vec![1],
        ),
        ("g.subject == 'deception' && g.rank == 'expert'", vec![1]),
        ("g.subject == 'deception' && g.rank >= 'expert'", vec![1, 3]),
        (
            "g.subject == 'deception' && g.rank == 'trained'",
            vec![2, 6],
        ),
        (
            "g.selection == 'named' && g.duration == 'temporary'",
            vec![1],
        ),
        (
            "g.selection == 'automatic' && g.duration == 'permanent'",
            vec![],
        ),
        (
            "g.selection == 'automatic' && g.duration == 'unknown'",
            vec![3],
        ),
        (
            "g.subject == 'perception' && g.rank == 'expert' && g.level == 17",
            vec![],
        ),
        (
            "g.subject == 'perception' && g.rank >= 'expert' && g.level == 17",
            vec![4],
        ),
    ] {
        assert_eq!(
            result(&db, &format!("proficiency_grants.exists(g, {condition})")),
            expected,
            "{condition}"
        );
    }
    assert_eq!(
        result(
            &db,
            "!proficiency_grants.exists(g, g.subject == 'deception')"
        ),
        [4, 5]
    );
    // Missing stage thresholds cannot witness level 17. Unrelated kinds
    // still do not support the collection or its negation.
    assert_eq!(
        result(&db, "!proficiency_grants.exists(g, g.level == 17)"),
        [1, 2, 3, 5, 6]
    );
    assert_eq!(
        result(
            &db,
            "kind == 'ancestry_feat' && proficiency_grants.exists(g, g.subject == 'deception' && g.rank >= 'expert')"
        ),
        [1]
    );
    assert_eq!(
        result(
            &db,
            "proficiency_grants.exists(a, a.subject == 'deception') && proficiency_grants.exists(b, b.subject == 'diplomacy' && b.rank == 'expert')"
        ),
        [2]
    );
    assert!(parse_where("proficiency_grants.exists(g, g.rank == 'untrained')").is_err());

    let query = validate_query(&serde_json::from_value(json!({
        "kind":"exists","collection":PROFICIENCY_GRANTS,"scope_id":"outcome",
        "predicate":{"kind":"all_of","children":[
            {"kind":"compare","field":"subject","op":"eq","value":"deception","clause_id":"subject"},
            {"kind":"compare","field":"rank","op":"eq","value":"expert","clause_id":"rank"}
        ]}
    })).unwrap()).unwrap();
    let counts = available(
        field_value_counts(
            &db,
            None,
            &QueryValueCountsRequest {
                field: "proficiency_grants[].rank".into(),
                clause_id: Some("rank".into()),
                query: query.clone(),
                context: QueryFacetContext::default(),
                values: ["trained", "expert", "master", "legendary"]
                    .map(|v| QueryLiteral::String(v.into()))
                    .into(),
            },
        )
        .unwrap(),
    );
    assert_eq!(
        counts
            .options
            .iter()
            .map(|entry| entry.distinct_roots)
            .collect::<Vec<_>>(),
        [2, 1, 1, 0]
    );
    let subjects = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                field: "proficiency_grants[].subject".into(),
                clause_id: Some("subject".into()),
                query,
                context: QueryFacetContext::default(),
                text: None,
                only_matching: true,
                offset: 0,
                limit: 10,
            },
        )
        .unwrap(),
    );
    assert_eq!(subjects.total_values, 3);
    assert_eq!(
        subjects
            .options
            .iter()
            .map(|entry| entry.value.clone())
            .collect::<Vec<_>>(),
        ["deception", "diplomacy", "perception"].map(|v| QueryLiteral::String(v.into()))
    );
    for entry in &subjects.options {
        let QueryLiteral::String(value) = &entry.value else {
            panic!("expected a subject")
        };
        let exact = result(
            &db,
            &format!("proficiency_grants.exists(g, g.subject == '{value}' && g.rank == 'expert')"),
        );
        assert_eq!(entry.distinct_roots, exact.len() as u64);
        assert_eq!(entry.selected, value == "deception");
    }
    assert!(
        subjects
            .options
            .iter()
            .all(|entry| entry.distinct_roots == 1)
    );
}

#[test]
fn progression_effects_bind_operation_and_target_before_counting_distinct_roots() {
    use crate::discovery::{
        QueryFacetContext, QueryValueCountsRequest, QueryValuesRequest, field_value_counts,
        field_values,
    };
    let db = database();
    for id in 1..=5 {
        root(&db, id, "feat", "common");
    }
    root(&db, 6, "class", "common");
    root(&db, 7, "spell", "common");
    for (id, ordinal, operation, subject, selection, duration, level) in [
        (1, 0, "grant", "darkvision", "automatic", "permanent", None),
        (1, 1, "grant", "darkvision", "automatic", "temporary", None),
        (
            2,
            0,
            "suppress",
            "darkvision",
            "fixed",
            "permanent",
            Some(7),
        ),
        (
            2,
            1,
            "grant",
            "low-light vision",
            "fixed",
            "temporary",
            Some(7),
        ),
        (3, 0, "replace", "arcane thesis", "fixed", "permanent", None),
        (3, 1, "choose", "language choice", "open", "temporary", None),
        (
            4,
            0,
            "spell_slot",
            "arcane spellcasting",
            "fixed",
            "unknown",
            Some(6),
        ),
        (
            4,
            1,
            "slot_capacity",
            "arcane spellcasting",
            "fixed",
            "permanent",
            Some(8),
        ),
        (
            6,
            0,
            "deferred_grant",
            "classfeatures:Test123456789012",
            "named",
            "permanent",
            Some(11),
        ),
    ] {
        db.execute("INSERT INTO progression_outcomes
            (owner_record_id,ordinal,field_path,target_subject,operation,subject,selection,duration,level,timing,earliest_level,grant_part,step_index,effect_index,member_index)
            VALUES(?,?,'/system/rules/0',?,?,?,?,?,?8,?9,?10,1,0,?2,-1)",
            rusqlite::params![id, ordinal, subject, operation, subject, selection, duration,
                if operation=="deferred_grant" {None} else {level},
                if operation=="deferred_grant" {"acquisition"} else {"unknown"}, level]).unwrap();
    }
    db.execute("INSERT INTO progression_outcomes
        (owner_record_id,ordinal,field_path,target_subject,operation,subject,rank,selection,duration,timing,grant_part,step_index,effect_index,member_index)
        VALUES(5,0,'/system/rules/0','deception:2','proficiency_floor','deception',2,'fixed','permanent','acquisition',1,0,0,-1)",[]).unwrap();

    for (condition, expected) in [
        (
            "e.target == 'darkvision' && e.timing == 'unknown' && e.operation == 'grant'",
            vec![1],
        ),
        (
            "e.target == 'darkvision' && e.duration == 'temporary' && e.level == 7",
            vec![],
        ),
        (
            "e.target == 'darkvision' && e.operation == 'suppress'",
            vec![2],
        ),
        (
            "e.target == 'arcane thesis' && e.operation == 'grant'",
            vec![],
        ),
        (
            "e.target == 'arcane thesis' && e.operation == 'replace'",
            vec![3],
        ),
        ("e.selection == 'open' && e.operation == 'choose'", vec![3]),
        (
            "e.target == 'arcane spellcasting' && e.operation == 'spell_slot' && e.duration == 'permanent'",
            vec![],
        ),
        ("e.operation == 'spell_slot' && e.level >= 8", vec![]),
        (
            "e.operation == 'deferred_grant' && e.target == 'classfeatures:Test123456789012' && e.earliest_level == 11 && e.timing == 'acquisition' && e.availability['level'] == 'missing'",
            vec![6],
        ),
        (
            "e.operation == 'deferred_grant' && e.target == 'classfeatures:test123456789012'",
            vec![],
        ),
        ("e.operation == 'deferred_grant' && e.level == 11", vec![]),
        ("e.target == 'deception'", vec![]),
    ] {
        assert_eq!(
            result(&db, &format!("progression_effects.exists(e, {condition})")),
            expected,
            "{condition}"
        );
    }
    assert_eq!(
        result(&db, "!progression_effects.exists(e, e.level == 7)"),
        [1, 3, 4, 5, 6]
    );
    assert_eq!(
        result(&db, "proficiency_grants.exists(g, g.selection == 'fixed')"),
        [5]
    );
    for invalid in [
        "e.rank == 'expert'",
        "e.operation == 'proficiency_floor'",
        "e.operation == 'unverified'",
    ] {
        assert!(parse_where(&format!("progression_effects.exists(e, {invalid})")).is_err());
    }
    let query = validate_query(&serde_json::from_value(json!({
        "kind":"exists","collection":PROGRESSION_EFFECTS,"scope_id":"effect",
        "predicate":{"kind":"all_of","children":[
            {"kind":"compare","field":"target","op":"eq","value":"darkvision","clause_id":"target"},
            {"kind":"compare","field":"operation","op":"eq","value":"grant","clause_id":"operation"}
        ]}
    })).unwrap()).unwrap();
    let counts = available(
        field_value_counts(
            &db,
            None,
            &QueryValueCountsRequest {
                field: "progression_effects[].operation".into(),
                clause_id: Some("operation".into()),
                query: query.clone(),
                context: QueryFacetContext::default(),
                values: ["grant", "suppress", "replace", "choose"]
                    .map(|op| QueryLiteral::String(op.into()))
                    .into(),
            },
        )
        .unwrap(),
    );
    assert_eq!(
        counts
            .options
            .iter()
            .map(|v| v.distinct_roots)
            .collect::<Vec<_>>(),
        [1, 1, 0, 0]
    );
    let targets = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                field: "progression_effects[].target".into(),
                clause_id: Some("target".into()),
                query,
                context: QueryFacetContext::default(),
                text: None,
                only_matching: true,
                offset: 0,
                limit: 20,
            },
        )
        .unwrap(),
    );
    assert_eq!(targets.total_values, 2);
    assert_eq!(
        targets
            .options
            .iter()
            .map(|v| (v.value.clone(), v.distinct_roots, v.selected))
            .collect::<Vec<_>>(),
        [
            (QueryLiteral::String("darkvision".into()), 1, true),
            (QueryLiteral::String("low-light vision".into()), 1, false),
        ]
    );
}

#[test]
fn progression_target_discovery_searches_titles_and_returns_exact_operands() {
    use crate::discovery::{
        QueryFacetContext, QueryValuesRequest, QueryVocabularyRequest, field_values,
        field_vocabulary,
    };
    let db = database();
    root(&db, 1, "feat", "common");
    let action = "actionspf2e:Test123456789012";
    let feature = "classfeatures:MixedCaseKey0001";
    for (id, key, family, name) in [
        (2_i64, action, "action", "Raise Shield"),
        (3, feature, "feat", "Advanced Vials"),
    ] {
        let pack = key.split_once(':').unwrap().0;
        db.execute("INSERT INTO packs VALUES(?1,?1)", [pack])
            .unwrap();
        db.execute(
            "INSERT INTO record_identity(id,key,availability) VALUES(?,?,'available')",
            rusqlite::params![id, key],
        )
        .unwrap();
        row(
            &db,
            "records",
            &[
                ("record_id", id.into()),
                ("key", text(key)),
                ("pack_id", text(pack)),
                ("document_kind", text("Item")),
                ("source_path", text("fixture.json")),
                ("content_hash", text("hash")),
                ("name_state", text("value")),
                ("name", text(name)),
                ("name_lookup_key", text(&name.to_lowercase())),
                ("source_type_state", text("value")),
                ("source_type", text(family)),
            ],
        );
    }
    for (i, target) in [action, feature, "darkvision"].into_iter().enumerate() {
        let deferred = target != "darkvision";
        db.execute("INSERT INTO progression_outcomes
            (owner_record_id,ordinal,field_path,target_subject,operation,subject,selection,duration,timing,grant_part,step_index,effect_index,member_index)
            VALUES(1,?1,'/system/rules/0',?2,?3,?2,'fixed','permanent',?4,1,0,?1,-1)",
            rusqlite::params![i,target,if deferred {"deferred_grant"} else {"grant"},if deferred {"acquisition"} else {"unknown"}]).unwrap();
    }
    for (text, expected) in [
        ("viaLS", feature),
        ("shiELD", action),
        ("visiON", "darkvision"),
        ("mixedcase", feature),
    ] {
        let page = field_vocabulary(
            &db,
            &QueryVocabularyRequest {
                field: PROGRESSION_EFFECT_TARGET.into(),
                eligible_keys: None,
                text: Some(text.into()),
                offset: 0,
                limit: 1,
                selected_values: vec![],
            },
        )
        .unwrap();
        assert_eq!(page.total_values, 1);
        assert_eq!(page.options[0].value, QueryLiteral::String(expected.into()));
    }
    let page = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                field: PROGRESSION_EFFECT_TARGET.into(),
                clause_id: None,
                query: validate_query(&QueryPredicate::boolean(true)).unwrap(),
                context: QueryFacetContext::default(),
                text: None,
                only_matching: true,
                offset: 0,
                limit: 10,
            },
        )
        .unwrap(),
    );
    assert_eq!(
        page.options
            .iter()
            .map(|v| v.value.clone())
            .collect::<Vec<_>>(),
        [feature, "darkvision", action].map(|value| QueryLiteral::String(value.into()))
    );
    assert!(page.options.iter().all(|o| o.distinct_roots == 1));
}

#[test]
fn exact_record_filter_composes_with_other_candidates() {
    let db = database();
    root(&db, 1, "spell", "common");
    root(&db, 2, "spell", "rare");
    root(&db, 3, "spell", "rare");
    assert_eq!(
        result(
            &db,
            "rarity == 'common' || record.key in ['test:0000000000000002']"
        ),
        vec![1, 2]
    );
    assert_eq!(
        result(&db, "record.key != 'test:0000000000000002'"),
        vec![1, 3]
    );
    assert_eq!(
        result(&db, "record.key == 'test:0000000000000002'"),
        vec![2]
    );
    assert!(result(&db, "record.key == 'TEST:0000000000000002'").is_empty());
    assert!(result(&db, "record.key == 'test:00000'").is_empty());
    assert!(parse_where("record.key in ['not a key']").is_err());
    assert!(parse_where("embedded.spells.exists(s, s.record.key == 'test:item')").is_err());
    for (n, size, failure) in [
        (128, 16, None),
        (129, 16, Some("literal_list")),
        (128, 130, Some("query_limit")),
    ] {
        let values = (0..n)
            .map(|i| format!("test:{i:0size$}"))
            .collect::<Vec<_>>();
        let predicate = serde_json::from_value(json!({
            "kind":"not", "predicate":{"kind":"in","field":RECORD_KEY,"values":values}
        }))
        .unwrap();
        let error = validate_query(&predicate).err().map(|e| e.code);
        assert_eq!(error.as_deref(), failure);
    }
}

#[test]
fn exact_record_discovery_pages_by_title_and_key_inside_the_eligible_roots() {
    use crate::discovery::{
        QueryValuesRequest, QueryVocabularyRequest, field_values, field_vocabulary,
    };
    let db = database();
    for (id, name, family) in [
        (1, "Zebra", "npc"),
        (2, "Éclair", "spell"),
        (3, "Éclair", "feat"),
    ] {
        root(&db, id, family, "common");
        db.execute(
            "UPDATE records SET name_state='value', name=?1, name_lookup_key=?2 WHERE record_id=?3",
            rusqlite::params![name, atlas_domain::normalize_record_name(name), id],
        )
        .unwrap();
    }
    let key = |id| QueryLiteral::String(format!("test:{id:016}"));
    let mut request = QueryVocabularyRequest {
        field: RECORD_KEY.into(),
        eligible_keys: None,
        text: Some("ÉCL".into()),
        offset: 1,
        limit: 1,
        selected_values: vec![key(999)],
    };
    let page = field_vocabulary(&db, &request).unwrap();
    assert_eq!(page.total_values, 2);
    assert_eq!(page.options[0].value, key(3));
    assert_eq!(page.selected_values, request.selected_values);
    request.eligible_keys = Some(vec!["test:0000000000000002".parse().unwrap()]);
    let empty = field_vocabulary(&db, &request).unwrap();
    assert_eq!(empty.total_values, 1);
    assert!(empty.options.is_empty());
    request.offset = 0;
    request.text = Some("TEST:0000000000000002".into());
    assert_eq!(
        field_vocabulary(&db, &request).unwrap().options[0].value,
        key(2)
    );
    let predicate = serde_json::from_value(json!({"kind":"all_of","children":[
        {"kind":"compare","op":"eq","field":"source.type","value":"spell"},
        {"kind":"in","field":RECORD_KEY,"values":[key(999)],"clause_id":"target"}
    ]}))
    .unwrap();
    let page = available(
        field_values(
            &db,
            None,
            &QueryValuesRequest {
                only_matching: true,
                field: RECORD_KEY.into(),
                query: validate_query(&predicate).unwrap(),
                clause_id: Some("target".into()),
                context: Default::default(),
                text: Some("Éclair".into()),
                offset: 0,
                limit: 1,
            },
        )
        .unwrap(),
    );
    assert_eq!(page.total_values, 1);
    assert_eq!(page.options[0].value, key(2));
    assert_eq!(page.options[0].distinct_roots, 1);
    assert_eq!(page.options[1].value, key(999));
    assert!(page.options[1].selected);
    assert_eq!(page.options[1].distinct_roots, 0);
}
