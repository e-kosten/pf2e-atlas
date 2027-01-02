use super::*;
use crate::query::{
    parse_where,
    tests::{database, result, root},
};
use atlas_domain::query::ContributionRole;
use rusqlite::params;

fn fixture() -> rusqlite::Connection {
    let db = database();
    for id in 1..=6 {
        root(&db, id, "feat", "common");
    }
    // Providers 1 and 2 share a target. Inputs 3 and 4 participate in
    // different combinations, with two witnesses for one of the pairs.
    for (provider, contributor, target, ordinal, role, selection) in [
        (1, 3, 5, 0, "offers", "named"),
        (1, 4, 6, 1, "offers", "named"),
        (2, 4, 5, 0, "offers", "named"),
        (2, 3, 5, 1, "conditional_grants", "automatic"),
        (1, 3, 5, 2, "offers", "named"),
    ] {
        let field = format!("/system/rules/{ordinal}");
        db.execute(
            "INSERT INTO progression_edges
             (owner_record_id,source_record_id,contributor_record_id,target_record_id,ordinal,field_path,role,
              kind,lane,grant_part,step_index,effect_index,member_index)
             VALUES(?1,?1,?2,?3,?4,?5,?6,'award','outcome',1,?4,0,-1)",
            params![provider, contributor, target, ordinal, field, role],
        ).unwrap();
        db.execute(
            "INSERT INTO progression_outcomes
             (owner_record_id,ordinal,field_path,target_subject,subject,operation,selection,duration,timing,
              grant_part,step_index,effect_index,member_index)
             VALUES(?1,?2,?3,?4,?4,'deferred_grant',?5,'permanent','acquisition',1,?2,0,-1)",
            params![provider, ordinal, field, format!("test:{target:016}"), selection],
        ).unwrap();
    }
    db.execute(
        "INSERT INTO progression_outcomes
         (owner_record_id,ordinal,field_path,target_subject,subject,operation,selection,duration,timing,
          grant_part,step_index,effect_index,member_index)
         VALUES(2,2,'/system/rules/2','darkvision','darkvision','grant','automatic','permanent','acquisition',1,2,0,-1)",
        [],
    ).unwrap();
    db
}

#[test]
fn direct_and_reverse_match_the_same_occurrence_before_paging() {
    let db = fixture();
    for (source, expected) in [
        (
            "progression_with('test:0000000000000003', 'offers')",
            vec![5],
        ),
        (
            "progression_with('test:0000000000000004', 'offers')",
            vec![5, 6],
        ),
        (
            "progression_with('test:0000000000000004', 'offers', 'test:0000000000000001')",
            vec![6],
        ),
        (
            "progression_with('test:0000000000000003', 'offers', 'test:0000000000000002')",
            vec![],
        ),
        (
            "progression_with('test:0000000000000003', 'conditional_grants', 'test:0000000000000002')",
            vec![5],
        ),
        (
            "progression_effects.exists(e, e.contributor=='test:0000000000000004' && e.target=='test:0000000000000005')",
            vec![2],
        ),
        (
            "progression_effects.exists(e, e.contributor=='test:0000000000000003' && e.target=='test:0000000000000005' && e.selection=='named')",
            vec![1],
        ),
        (
            "progression_effects.exists(e, e.availability['contributor']=='missing')",
            vec![2],
        ),
        (
            "!progression_effects.exists(e, e.contributor=='test:0000000000000003')",
            vec![3, 4, 5, 6],
        ),
    ] {
        assert_eq!(result(&db, source), expected, "{source}");
    }
    for invalid in [
        "progression_with('test:0000000000000003')",
        "progression_with('test:0000000000000003', 'grants')",
        "progression_with('test:0000000000000003', 'offers', 'indirect')",
        "progression_with('test:0000000000000003', 'offers', 'test:0000000000000001', 'direct')",
        "progression_with('test:0000000000000003', ['offers'])",
        "progression_with('bad', 'offers')",
        "progression_effects.exists(e, progression_with('test:0000000000000003', 'offers'))",
        "progression_effects.exists(e, e.contributor=='not-a-key')",
    ] {
        assert!(parse_where(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn picker_and_reverse_discovery_count_distinct_roots_for_each_role() {
    use crate::discovery::{QueryFacetContext, QueryValuesRequest, field_values};
    use atlas_domain::{QueryFacetOutcome, QueryLiteral};

    let db = fixture();
    for (role, roots) in [
        (ContributionRole::Offers, vec![3_i64, 4]),
        (ContributionRole::ConditionalGrants, vec![3]),
    ] {
        let predicate = QueryPredicate::new(QueryExpression::ProgressionContributorAnchor { role });
        let query = crate::validate_query(&predicate).unwrap();
        let (sql, params) = crate::read_units::eligible_sql(&query, None, None).unwrap();
        let actual = db
            .prepare(&format!("{sql} ORDER BY r.record_id"))
            .unwrap()
            .query_map(params_from_iter(params), |row| row.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(actual, roots);
    }
    let QueryFacetOutcome::Available { value } = field_values(
        &db,
        None,
        &QueryValuesRequest {
            field: atlas_domain::query::PROGRESSION_EFFECT_CONTRIBUTOR.into(),
            clause_id: None,
            query: parse_where("true").unwrap(),
            context: QueryFacetContext::default(),
            text: None,
            only_matching: true,
            offset: 0,
            limit: 10,
        },
    )
    .unwrap() else {
        panic!("contributor discovery must be available")
    };
    assert_eq!(value.total_values, 2);
    assert_eq!(value.options.len(), 2);
    for (i, option) in value.options.iter().enumerate() {
        assert_eq!(
            option.value,
            QueryLiteral::String(format!("test:{:016}", i + 3))
        );
        assert_eq!(option.distinct_roots, 2);
    }
}

#[test]
fn evidence_respects_boolean_guards_and_exact_reverse_members() {
    let db = fixture();
    let keys = (1..=6)
        .map(|id| RecordKey::parse(&format!("test:{id:016}")).unwrap())
        .collect::<Vec<_>>();
    let actions =
        |source| read_proofs(&db, None, &parse_where(source).unwrap(), &keys, 0, 3).unwrap();
    let proof = actions(
        "progression_with('test:0000000000000003','offers') || (false && progression_with('test:0000000000000004','offers'))",
    );
    assert_eq!(proof.len(), 2);
    assert!(proof.iter().all(|p| p.provider == keys[0]
        && p.contributor.as_ref() == Some(&keys[2])
        && p.target == keys[4]));
    assert_ne!(proof[0].decision, proof[1].decision);
    assert!(actions("!progression_with('test:0000000000000003','offers') || true").is_empty());
    assert!(actions("progression_effects.exists(e, e.selection=='named')").is_empty());
    let proof = actions(
        "progression_effects.exists(e, e.target=='test:0000000000000005' && e.selection=='named' && e.contributor=='test:0000000000000004')",
    );
    assert_eq!(proof.len(), 1);
    assert_eq!(proof[0].direction, QueryRelationshipDirection::Incoming);
    assert_eq!(proof[0].provider, keys[1]);
    let partial = actions(
        "progression_effects.exists(e, e.target=='test:0000000000000006' || e.selection=='automatic')",
    );
    assert_eq!(partial.len(), 1);
    assert_eq!(partial[0].target, keys[5]);
    assert!(
        actions("progression_effects.exists(e, !(e.target=='test:0000000000000006'))").is_empty()
    );
}

#[test]
fn pages_distinct_paths_per_result_after_checking_every_branch() {
    let db = fixture();
    let keys = (1..=6)
        .map(|id| RecordKey::parse(&format!("test:{id:016}")).unwrap())
        .collect::<Vec<_>>();
    let leaf = "progression_effects.exists(e, e.target=='test:0000000000000005' || e.target=='test:0000000000000006')";
    let query = parse_where(&format!("({leaf}) || ({leaf})")).unwrap();
    let page = |offset| read_proofs(&db, None, &query, &keys, offset, 1).unwrap();
    let first = page(0);
    assert_eq!(first.len(), 2);
    assert_eq!((first[0].total, first[1].total), (3, 2));
    assert_eq!(first[0].provider, keys[0]);
    assert_eq!(first[1].provider, keys[1]);
    let second = page(1);
    assert_eq!(second.len(), 2);
    let third = page(2);
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].provider, keys[0]);
    assert!(page(3).is_empty());
    let paths = first
        .into_iter()
        .chain(second)
        .chain(third)
        .map(|p| (p.provider, p.decision, p.contributor, p.target))
        .collect::<Vec<_>>();
    let path = |provider: usize, ordinal, contributor: usize, target: usize| {
        (
            keys[provider - 1].clone(),
            format!("/system/rules/{ordinal}"),
            Some(keys[contributor - 1].clone()),
            keys[target - 1].clone(),
        )
    };
    assert_eq!(
        paths,
        [
            path(1, 0, 3, 5),
            path(2, 1, 3, 5),
            path(1, 2, 3, 5),
            path(2, 0, 4, 5),
            path(1, 1, 4, 6),
        ]
    );
}

#[test]
fn generated_progression_proof_ids_respect_supplied_ids() {
    let db = fixture();
    let mut filter = parse_where("progression_with('test:0000000000000003','offers') || progression_with('test:0000000000000004','offers')").unwrap().predicate().clone();
    let QueryExpression::AnyOf { children } = &mut filter.expression else {
        panic!()
    };
    children[0].clause_id = None;
    children[1].clause_id = Some("progression-0".into());
    let query = crate::query::validate_query(&filter).unwrap();
    let keys = [RecordKey::parse("test:0000000000000005").unwrap()];
    let proofs = read_proofs(&db, None, &query, &keys, 0, 3).unwrap();
    assert_eq!(proofs.len(), 3);
    let mut clauses = proofs
        .iter()
        .map(|proof| {
            (
                proof.contributor.as_ref().unwrap().to_string(),
                proof.clause_id.as_str(),
            )
        })
        .collect::<Vec<_>>();
    clauses.sort_unstable();
    assert_eq!(
        clauses,
        [
            ("test:0000000000000003".into(), "progression-1"),
            ("test:0000000000000003".into(), "progression-1"),
            ("test:0000000000000004".into(), "progression-0"),
        ]
    );
}

#[test]
fn finite_spell_matches_preserve_effect_identity_while_merging_repeated_clauses() {
    let db = fixture();
    db.execute_batch("UPDATE progression_edges SET contributor_record_id=NULL,role='grants',field_path='/system/description/value',lane='fixed' WHERE owner_record_id=1 AND target_record_id=5;
        UPDATE progression_outcomes SET operation='spell_receipt',field_path='/system/description/value',selection='fixed',spell_benefit=CASE ordinal WHEN 0 THEN 'list' ELSE 'repertoire' END WHERE owner_record_id=1 AND ordinal IN (0,2);").unwrap();
    let provider = RecordKey::parse("test:0000000000000001").unwrap();
    let run = |expression: &str, offset| {
        read_proofs(
            &db,
            None,
            &parse_where(expression).unwrap(),
            std::slice::from_ref(&provider),
            offset,
            1,
        )
        .unwrap()
    };
    let target = "progression_effects.exists(e, e.target=='test:0000000000000005')";
    let list = "progression_effects.exists(e, e.spell_benefit=='list')";
    let repeated = format!("{target} || {list}");
    let first = run(&repeated, 0);
    let second = run(&repeated, 1);
    assert_eq!(first[0].total, 2);
    assert_ne!(first[0].address, second[0].address);
    assert!(first[0].contributor.is_none());
    assert_eq!(first[0].role, ProgressionLinkType::Grants);
    assert_eq!(run(list, 0)[0].total, 1);
    assert!(run("progression_effects.exists(e, e.spell_benefit=='list' && e.target=='test:0000000000000006')",0).is_empty());
    assert!(run(&format!("!{list} || true"), 0).is_empty());
    assert!(run(&format!("({list} && false) || true"), 0).is_empty());
    assert!(
        run(
            "progression_effects.exists(e, e.availability['spell_benefit']=='missing')",
            0
        )
        .is_empty()
    );
}
