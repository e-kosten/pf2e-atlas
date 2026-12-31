use crate::test_support::baseline_similarity_request;
use crate::{
    test_support::{input, open_input_fixture, record},
    *,
};
use atlas_domain::SimilaritySeed;
use atlas_domain::{OwnedContentIdentity, OwnedContentLocator};
use atlas_domain::{QueryPredicate, RecordKey};

use serde_json::json;
fn key(pack: &str, id: &str) -> RecordKey {
    RecordKey::parse(&format!("{pack}:{id}")).unwrap()
}
fn owned(id: &str) -> Vec<OwnedContentLocator> {
    vec![OwnedContentLocator {
        collection: "/items".into(),
        identity: OwnedContentIdentity::Stable(id.into()),
    }]
}
fn effect(id: &str, name: &str, html: &str) -> atlas_index::SourceArtifactRecordInput {
    record(
        "items",
        "Item",
        json!({"_id":id,"type":"effect","name":name,"system":{"description":{"value":html}}}),
    )
}
pub(super) fn criterion(
    direction: SourceRelationshipDirection,
    record: RecordKey,
    owners: Vec<OwnedContentLocator>,
    include_contents: bool,
) -> atlas_domain::QueryRelationship {
    atlas_domain::QueryRelationship {
        direction: match direction {
            SourceRelationshipDirection::Incoming => {
                atlas_domain::QueryRelationshipDirection::Incoming
            }
            SourceRelationshipDirection::Outgoing => {
                atlas_domain::QueryRelationshipDirection::Outgoing
            }
        },
        selection: atlas_domain::QueryRecordSelection {
            record_key: record,
            owners,
            field: None,
            passage: None,
            source_fingerprint: None,
            spell_rank: None,
        },
        include_contents,
    }
}
pub(super) fn link_filter(
    ordinary: Option<&QueryPredicate>,
    links: &[atlas_domain::QueryRelationship],
) -> QueryPredicate {
    let mut children = ordinary.into_iter().cloned().collect::<Vec<_>>();
    children.extend(links.iter().cloned().map(|relationship| {
        QueryPredicate::new(atlas_domain::QueryExpression::Relationship { relationship })
    }));
    let mut filter = QueryPredicate::new(atlas_domain::QueryExpression::AllOf { children });
    atlas_domain::assign_relationship_clause_ids(&mut filter).unwrap();
    filter
}
#[test]
fn relationship_roots_are_exhaustive_distinct_filtered_and_conjunctive_before_retrieval() {
    let target = "target0000000000";
    let second = "target0000000001";
    let mut records = vec![effect(target, "Target", ""), effect(second, "Second", "")];
    for i in 0..125 {
        let id = format!("{i:016}");
        let html = format!(
            "<p>@UUID[Compendium.pf2e.items.Item.{target}] @UUID[Compendium.pf2e.items.Item.{target}] {}</p>",
            if i == 124 {
                format!("@UUID[Compendium.pf2e.items.Item.{second}]")
            } else {
                String::new()
            }
        );
        if i == 124 {
            records.push(record("items","Item",json!({"_id":id,"type":"weapon","name":format!("Linked {i:03}"),"system":{"description":{"value":html}}})));
        } else {
            records.push(effect(&id, &format!("Linked {i:03}"), &html));
        }
    }
    let (mut service, _artifact) = open_input_fixture(input(records, true)).unwrap();
    let constraints = vec![criterion(
        SourceRelationshipDirection::Incoming,
        key("items", target),
        vec![],
        false,
    )];
    let links = link_filter(None, &constraints);
    let scope = RecordScope::All;
    let result = service
        .list_records(
            ListRecordsRequest::new(Some(&links), SearchPage::new(1, 100).unwrap())
                .with_scope(scope),
        )
        .unwrap();
    assert_eq!((result.total, result.records.len()), (125, 100));
    let last = service
        .list_records(
            ListRecordsRequest::new(Some(&links), SearchPage::new(2, 100).unwrap())
                .with_scope(scope),
        )
        .unwrap();
    assert_eq!(last.records.len(), 25);
    let filter: QueryPredicate = serde_json::from_value(
        json!({"kind":"compare","field":"kind","op":"eq","value":"all_equipment"}),
    )
    .unwrap();
    let filter = link_filter(Some(&filter), &constraints);
    let filtered = service
        .list_records(
            ListRecordsRequest::new(Some(&filter), SearchPage::default()).with_scope(scope),
        )
        .unwrap();
    assert_eq!(
        filtered.records.len(),
        1,
        "kind present beyond old occurrence cap must remain eligible"
    );
    assert_eq!(filtered.record_keys, vec![key("items", "0000000000000124")]);
    let evidence = service
        .index
        .relationship_occurrence_page(RelationshipOccurrencePageRequest {
            relationship: &constraints[0],
            result: &key("items", "0000000000000000"),
            offset: 1,
            limit: 1,
        })
        .unwrap();
    assert_eq!((evidence.total, evidence.occurrences.len()), (2, 1));
    let mut text = TextSearchRequest::new("Linked", SearchPage::default());
    text.mode = RetrievalMode::Fts;
    text.scope = scope;
    text.filter = Some(&filter);
    assert_eq!(service.search_text(text).unwrap().page.total, 1);
    let scoped_keys = vec![key("items", "0000000000000124")];
    let scoped = RecordScope::Keys(&scoped_keys);
    assert_eq!(
        service
            .list_records(
                ListRecordsRequest::new(Some(&links), SearchPage::default()).with_scope(scoped)
            )
            .unwrap()
            .total,
        1
    );
    let similar = service
        .configurable_similar(ConfigurableSimilarRequest {
            filter: Some(&filter),
            scope,
            ..baseline_similarity_request(&SimilaritySeed::root(key("items", target)))
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        similar.results.page.total, 1,
        "relationship and ordinary eligibility must precede KNN"
    );
    let all = vec![
        constraints[0].clone(),
        criterion(
            SourceRelationshipDirection::Incoming,
            key("items", second),
            vec![],
            false,
        ),
    ];
    assert_eq!(
        service
            .list_records(ListRecordsRequest::new(
                Some(&link_filter(None, &all)),
                SearchPage::default()
            ))
            .unwrap()
            .total,
        1
    );
}
#[test]
fn relationship_source_contents_and_exact_destinations_never_include_siblings_or_parents() {
    let a = "aaaaaaaaaaaaaaaa";
    let b = "bbbbbbbbbbbbbbbb";
    let actor = "cccccccccccccccc";
    let child_a = "dddddddddddddddd";
    let child_b = "eeeeeeeeeeeeeeee";
    let root = record(
        "actors",
        "Actor",
        json!({"_id":actor,"type":"npc","name":"Source","system":{"details":{"publicNotes":format!("<p>@UUID[Compendium.pf2e.items.Item.{a}]</p>")}},"items":[{"_id":child_a,"name":"Child A","type":"action","system":{"description":{"value":format!("<p>@UUID[Compendium.pf2e.items.Item.{b}]</p>")}}},{"_id":child_b,"name":"Child B","type":"action","system":{"description":{"value":format!("<p>@UUID[Compendium.pf2e.items.Item.{a}]</p>")}}}]}),
    );
    let link = effect(
        "ffffffffffffffff",
        "Owned target link",
        &format!("<p>@UUID[Compendium.pf2e.actors.Actor.{actor}.Item.{child_a}]</p>"),
    );
    let (service, _artifact) = open_input_fixture(input(
        vec![root, link, effect(a, "A", ""), effect(b, "B", "")],
        false,
    ))
    .unwrap();
    let query = |relationship: atlas_domain::QueryRelationship| {
        service
            .list_records(ListRecordsRequest::new(
                Some(&link_filter(None, &[relationship])),
                SearchPage::default(),
            ))
            .unwrap()
            .record_keys
    };
    assert_eq!(
        query(criterion(
            SourceRelationshipDirection::Outgoing,
            key("actors", actor),
            vec![],
            false
        )),
        vec![key("items", a)]
    );
    assert_eq!(
        query(criterion(
            SourceRelationshipDirection::Outgoing,
            key("actors", actor),
            vec![],
            true
        )),
        vec![key("items", a), key("items", b)]
    );
    for include in [false, true] {
        assert_eq!(
            query(criterion(
                SourceRelationshipDirection::Outgoing,
                key("actors", actor),
                owned(child_a),
                include
            )),
            vec![key("items", b)]
        );
    }
    assert!(
        query(criterion(
            SourceRelationshipDirection::Incoming,
            key("items", b),
            vec![],
            false
        ))
        .is_empty()
    );
    assert_eq!(
        query(criterion(
            SourceRelationshipDirection::Incoming,
            key("items", b),
            vec![],
            true
        )),
        vec![key("actors", actor)]
    );
    assert!(
        query(criterion(
            SourceRelationshipDirection::Incoming,
            key("actors", actor),
            vec![],
            true
        ))
        .is_empty()
    );
    assert_eq!(
        query(criterion(
            SourceRelationshipDirection::Incoming,
            key("actors", actor),
            owned(child_a),
            true
        )),
        vec![key("items", "ffffffffffffffff")]
    );
    let mut selected_text = criterion(
        SourceRelationshipDirection::Incoming,
        key("actors", actor),
        owned(child_a),
        true,
    );
    selected_text.selection.field = Some("/system/description/value".into());
    assert_eq!(
        query(selected_text),
        vec![key("items", "ffffffffffffffff")],
        "incoming target owner remains exact when navigation retains its selected prose field"
    );
    assert!(
        query(criterion(
            SourceRelationshipDirection::Incoming,
            key("actors", actor),
            owned(child_b),
            true
        ))
        .is_empty()
    );
}

#[test]
fn occurrence_paging_has_complete_total_beyond_preview_budget() {
    let target = "aaaaaaaaaaaaaaaa";
    let html = format!(
        "<p>{}</p>",
        format!("@UUID[Compendium.pf2e.items.Item.{target}] ").repeat(125)
    );
    let (service, _artifact) = open_input_fixture(input(
        vec![
            effect(target, "Target", ""),
            effect("bbbbbbbbbbbbbbbb", "Source", &html),
        ],
        false,
    ))
    .unwrap();
    let constraint = criterion(
        SourceRelationshipDirection::Incoming,
        key("items", target),
        vec![],
        false,
    );
    let result = key("items", "bbbbbbbbbbbbbbbb");
    let first = service
        .index
        .relationship_occurrence_page(RelationshipOccurrencePageRequest {
            relationship: &constraint,
            result: &result,
            offset: 0,
            limit: 100,
        })
        .unwrap();
    let second = service
        .index
        .relationship_occurrence_page(RelationshipOccurrencePageRequest {
            relationship: &constraint,
            result: &result,
            offset: 100,
            limit: 100,
        })
        .unwrap();
    assert_eq!(
        (
            first.total,
            first.occurrences.len(),
            second.total,
            second.occurrences.len()
        ),
        (125, 100, 125, 25)
    );
    assert_eq!(
        first
            .occurrences
            .iter()
            .chain(&second.occurrences)
            .map(|occurrence| occurrence.ordinal)
            .collect::<Vec<_>>(),
        (0..125).collect::<Vec<_>>()
    );
}
#[test]
fn remaster_relationship_does_not_rebind_an_exact_reference() {
    let mut fixture = input(
        vec![
            effect("aaaaaaaaaaaaaaaa", "Target", ""),
            effect(
                "bbbbbbbbbbbbbbbb",
                "Legacy",
                "<p>@UUID[Compendium.pf2e.items.Item.aaaaaaaaaaaaaaaa]</p>",
            ),
            effect("cccccccccccccccc", "Remaster", ""),
        ],
        false,
    );
    crate::test_support::add_remaster_relationship(
        &mut fixture,
        &key("items", "bbbbbbbbbbbbbbbb"),
        &key("items", "cccccccccccccccc"),
    )
    .unwrap();
    let (service, _artifact) = open_input_fixture(fixture).unwrap();
    let constraints = [criterion(
        SourceRelationshipDirection::Incoming,
        key("items", "aaaaaaaaaaaaaaaa"),
        vec![],
        true,
    )];
    let result = service
        .list_records(ListRecordsRequest::new(
            Some(&link_filter(None, &constraints)),
            SearchPage::default(),
        ))
        .unwrap();
    assert_eq!(result.record_keys, vec![key("items", "bbbbbbbbbbbbbbbb")]);
}

#[path = "relationship_count_tests.rs"]
mod counts;

#[test]
fn boolean_relationship_proofs_follow_successful_sql_branches_and_polarity() {
    let target = "aaaaaaaaaaaaaaaa";
    let source = key("items", "bbbbbbbbbbbbbbbb");
    let (service, _artifact) = open_input_fixture(input(
        vec![
            effect(target, "Target", ""),
            effect(
                "bbbbbbbbbbbbbbbb",
                "Source",
                &format!("<p>@UUID[Compendium.pf2e.items.Item.{target}]</p>"),
            ),
            effect("cccccccccccccccc", "Unlinked", ""),
        ],
        false,
    ))
    .unwrap();
    let a = format!(r#"links_to("items:{target}")"#);
    for (text, expected_roots, expected_proofs) in [
        (
            format!("({a} && source.type == 'weapon') || {a}"),
            1,
            vec![1],
        ),
        (format!("!({a} && source.type == 'weapon')"), 3, vec![]),
        (format!("!!({a})"), 1, vec![0]),
        (format!("!({a})"), 2, vec![]),
        (format!("{a} || level > 100"), 1, vec![0]),
        (format!("{a} && !(level > 100)"), 0, vec![]),
        (format!("({a} && !(level > 100)) || {a}"), 1, vec![1]),
    ] {
        let filter = atlas_index::parse_where(&text).unwrap();
        let result = service
            .list_records(ListRecordsRequest::new(
                Some(filter.predicate()),
                SearchPage::default(),
            ))
            .unwrap();
        assert_eq!(result.total, expected_roots, "{text}");
        let clauses = atlas_domain::relationship_clauses(filter.predicate()).unwrap();
        let expected_proofs = expected_proofs
            .into_iter()
            .map(|i| clauses[i].0)
            .collect::<Vec<_>>();
        let proofs = service
            .relationship_proofs(filter.predicate(), std::slice::from_ref(&source))
            .unwrap();
        assert_eq!(
            proofs.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(),
            expected_proofs,
            "{text}"
        );
    }
}

#[test]
fn relationship_admission_checks_negated_and_short_circuited_selections() {
    let (service, _artifact) =
        open_input_fixture(input(vec![effect("aaaaaaaaaaaaaaaa", "Target", "")], false)).unwrap();
    for expression in [
        "!links_to('items:missing000000000')",
        "source.type == 'weapon' && links_to('items:missing000000000')",
        "source.type == 'effect' || links_to('items:missing000000000')",
    ] {
        // Parsing remains artifact-free in the index; retrieval validates every source.
        let parsed = atlas_index::parse_where(expression)
            .unwrap()
            .predicate()
            .clone();
        assert!(service.validate_filter(&parsed).is_err(), "{expression}");
        assert!(
            service
                .list_records(ListRecordsRequest::new(
                    Some(&parsed),
                    SearchPage::default()
                ))
                .is_err()
        );
    }
    let expression = "inventory.items.exists(i, links_to('items:aaaaaaaaaaaaaaaa'))";
    assert!(
        atlas_index::parse_where(expression).is_err(),
        "links must not imply authored-child matching"
    );
}

#[test]
fn progression_from_admission_preserves_available_zero_match_roots() {
    let (mut service, _artifact) =
        open_input_fixture(input(vec![effect("aaaaaaaaaaaaaaaa", "Target", "")], false)).unwrap();
    let available = atlas_index::parse_where(
        "progression_from('items:aaaaaaaaaaaaaaaa', ['prerequisites'], 'any_depth')",
    )
    .unwrap();
    assert_eq!(
        service
            .list_records(ListRecordsRequest::new(
                Some(available.predicate()),
                SearchPage::default()
            ))
            .unwrap()
            .total,
        0
    );
    for expression in [
        "!progression_from('items:missing000000000', ['prerequisites'], 'direct')",
        "true || progression_from('items:missing000000000', ['prerequisites'], 'indirect')",
    ] {
        let missing = atlas_index::parse_where(expression).unwrap();
        assert_eq!(
            service
                .validate_filter(missing.predicate())
                .unwrap_err()
                .kind(),
            SearchErrorKind::ProgressionFromUnavailable
        );
        assert_eq!(
            service
                .prepare_page_filter(missing.predicate())
                .unwrap_err()
                .kind(),
            SearchErrorKind::ProgressionFromUnavailable
        );
        let labels = service
            .progression_from_records(missing.predicate())
            .unwrap();
        assert_eq!(labels.missing, vec![key("items", "missing000000000")]);
    }
}

#[test]
fn progression_with_admits_both_inputs_at_the_relationship_limit() {
    let records = (1..=30)
        .map(|i| effect(&format!("{i:016}"), &format!("Input {i}"), ""))
        .collect();
    let (mut service, _artifact) = open_input_fixture(input(records, false)).unwrap();
    let mut terms =
        vec!["progression_from('items:0000000000000001', ['prerequisites'], 'direct')".to_owned()];
    for i in 1..=14 {
        terms.push(format!(
            "progression_with('items:{:016}', 'offers', 'items:{:016}')",
            2 * i,
            2 * i + 1
        ));
    }
    let matching = "progression_with('items:0000000000000030', 'offers', 'items:0000000000000001')";
    let available = atlas_index::parse_where(matching).unwrap();
    assert_eq!(
        service
            .list_records(ListRecordsRequest::new(
                Some(available.predicate()),
                SearchPage::default()
            ))
            .unwrap()
            .total,
        0
    );
    let last = "progression_with('items:0000000000000030', 'offers', 'items:missing000000000')";
    for arm in [format!("!{last}"), format!("(true || {last})")] {
        let source = format!("{} && {arm}", terms.join(" && "));
        let missing = atlas_index::parse_where(&source).unwrap();
        let labels = service
            .progression_from_records(missing.predicate())
            .unwrap();
        assert_eq!(labels.records.len(), 30);
        assert_eq!(labels.missing, vec![key("items", "missing000000000")]);
        assert_eq!(
            service
                .prepare_page_filter(missing.predicate())
                .unwrap_err()
                .kind(),
            SearchErrorKind::ProgressionFromUnavailable
        );
        assert!(atlas_index::parse_where(&format!("{source} && {matching}")).is_err());
    }
}

#[test]
fn connected_candidate_roots_obey_direction_and_main_whole_owner_scopes() {
    use atlas_domain::QueryRelationshipDirection::{Incoming, Outgoing};
    let root = "source0000000000";
    let target = "target0000000000";
    let other = "target0000000001";
    let records = vec![
        effect(target, "Target", ""),
        effect(other, "Other", ""),
        record(
            "items",
            "Item",
            json!({"_id":root,"type":"effect","name":"Source","system":{"description":{"value":format!("<p>@UUID[Compendium.pf2e.items.Item.{target}]</p>")}}}),
        ),
        record(
            "actors",
            "Actor",
            json!({"_id":"actor00000000000","type":"npc","name":"Actor","items":[{"_id":"owned00000000000","type":"action","name":"Owned link","system":{"description":{"value":format!("<p>@UUID[Compendium.pf2e.items.Item.{other}]</p>")}}}]}),
        ),
    ];
    let (service, _artifact) = open_input_fixture(input(records, false)).unwrap();
    let source = key("items", root);
    let actor = key("actors", "actor00000000000");
    let creature: QueryPredicate = serde_json::from_value(
        json!({"kind":"compare","field":"kind","op":"eq","value":"creature"}),
    )
    .unwrap();
    let positive = QueryPredicate::new(atlas_domain::QueryExpression::AnyOf {
        children: vec![QueryPredicate::boolean(false), creature.clone()],
    });
    assert_eq!(
        service
            .connected_record_keys(Some(&positive), RecordScope::All, Incoming, true)
            .unwrap(),
        [key("items", other)]
    );
    let negative = QueryPredicate::new(atlas_domain::QueryExpression::AllOf {
        children: vec![
            QueryPredicate::boolean(true),
            QueryPredicate::new(atlas_domain::QueryExpression::Not {
                predicate: Box::new(creature),
            }),
        ],
    });
    assert_eq!(
        service
            .connected_record_keys(Some(&negative), RecordScope::All, Incoming, true)
            .unwrap(),
        [key("items", target)]
    );
    assert_eq!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(std::slice::from_ref(&source)),
                Incoming,
                false
            )
            .unwrap(),
        [key("items", target)]
    );
    assert!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(std::slice::from_ref(&actor)),
                Incoming,
                false
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(std::slice::from_ref(&actor)),
                Incoming,
                true
            )
            .unwrap(),
        [key("items", other)]
    );
    assert_eq!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(&[key("items", other)]),
                Outgoing,
                true
            )
            .unwrap(),
        [actor]
    );
    assert!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(&[key("items", other)]),
                Outgoing,
                false
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        service
            .connected_record_keys(
                None,
                RecordScope::Keys(&[key("items", target)]),
                Outgoing,
                false
            )
            .unwrap(),
        [source]
    );
    assert!(
        service
            .connected_record_keys(None, RecordScope::Keys(&[]), Incoming, true)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn large_key_scopes_do_not_exceed_sqlite_parameter_limits() {
    let (service, _artifact) =
        open_input_fixture(input(vec![effect("target0000000000", "Target", "")], false)).unwrap();
    let mut keys = (0..40_000)
        .map(|i| key("absent", &format!("{i:016}")))
        .collect::<Vec<_>>();
    keys.push(key("items", "target0000000000"));
    assert_eq!(
        service
            .list_records(ListRecordsRequest {
                filter: None,
                scope: RecordScope::Keys(&keys),
                page: SearchPage::first(10).unwrap(),
                sort: atlas_domain::ResultSort::attribute(
                    atlas_domain::SortField::Name,
                    atlas_domain::SortDirection::Asc
                )
            })
            .unwrap()
            .page
            .total,
        1
    );
}
