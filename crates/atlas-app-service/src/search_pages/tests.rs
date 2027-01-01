use crate::executor::RetrievalExecutor;
use crate::test_support::{FixtureWorker, fixture_worker_with_executor};
use atlas_app_model::{
    AppErrorCode, AppRecoverableAction, RetrievalModeView, SearchCriteria, SearchModeSummary,
    SearchPageRequest, SearchResultsRequest,
};
use atlas_search::test_support::{input, prepare_input_fixture, prepare_source_fixture, record};
use serde_json::json;

fn fixture(semantic: bool) -> (FixtureWorker, RetrievalExecutor) {
    let executor = RetrievalExecutor::from_test_fixture_factory(2, 16, move || {
        Ok(prepare_source_fixture(
            (0..4)
                .map(|i| {
                    record(
                        "items",
                        "Item",
                        json!({"_id":format!("{i:016}"),"name":format!("Record {i}"),"type":"effect","system":{"level":{"value":i},"traits":{"value":[]},"description":{"value":"<p>Useful prose</p>"}}}),
                    )
                })
                .chain([record(
                    "actors",
                    "Actor",
                    json!({"_id":"actor00000000000","name":"Reader","type":"npc","items":[{"_id":"owned00000000000","type":"action","name":"Owned flare","system":{"description":{"value":"<p>Useful owned mechanics</p>"}}}]}),
                )])
                .collect(),
            semantic,
        )?)
    });
    (fixture_worker_with_executor(executor.clone()), executor)
}

#[test]
fn similarity_source_resolves_identity_without_vectors_or_prepared_content() {
    let (fixture, _) = fixture(false);
    let execution = crate::ReadExecutionContext::uncancellable();
    let root = atlas_domain::SimilaritySeed::root("actors:actor00000000000".parse().unwrap());
    let embedded = serde_json::from_value(json!({
        "kind":"record", "record_key":root.record_key(),
        "embedded_path":[{"collection":"/items","identity":{"Stable":"owned00000000000"}}]
    }))
    .unwrap();
    for (seed, title, expected_decodes) in [(root, "Reader", 0), (embedded, "Owned flare", 1)] {
        let source = fixture
            .worker
            .similarity_source(
                atlas_app_model::SimilaritySourceRequest {
                    seed: seed.clone(),
                    expected_artifact_generation: None,
                },
                &execution,
            )
            .unwrap();
        assert_eq!(source.source.seed, seed);
        assert_eq!(source.source.title, title);
        let work = fixture.worker.last_read_metrics();
        assert_eq!(work.source_body_decodes, expected_decodes);
        assert_eq!(work.prepared_content_batches, 0);
        assert_eq!(work.knn_queries, 0);
    }
}

fn request(criteria: SearchCriteria, number: u32) -> SearchResultsRequest {
    SearchResultsRequest {
        include_journal_pages: None,
        include_summary_definitions: true,
        result_detail: atlas_app_model::SearchResultDetail::Evidence,
        connection_scope: None,
        sort: None,

        ranking: None,
        search_profile: None,
        criteria,
        page: SearchPageRequest { number, size: 1 },
        expected_artifact_generation: None,
    }
}

fn static_parent(request: SearchResultsRequest) -> Box<atlas_app_model::StaticSearchContext> {
    let filter = match request.criteria {
        SearchCriteria::ListRecords { filter }
        | SearchCriteria::TextSearch { filter, .. }
        | SearchCriteria::SimilarRecords { filter, .. } => filter,
    };
    Box::new(atlas_app_model::StaticSearchContext {
        filter,
        list_ref: None,
        exclude_clause_id: None,
        incomplete: false,
        connection_scope: request.connection_scope.map(Box::new),
        expected_artifact_generation: request.expected_artifact_generation,
    })
}

#[test]
fn exact_journal_page_links_are_scoped_bounded_and_independent_of_passage_evidence() {
    use atlas_domain::{OwnedContentIdentity, SearchContentScope, SearchResultDetail};
    let worker =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 8, || {
            let mut index_pages = vec![json!({
                "_id":"eeeeeeeeeeeeeeee","name":"Index","type":"text",
                "text":{"format":1,"content":"<h2>Champion</h2>"}
            })];
            index_pages.extend((1..=11).map(|index| {
                let name = if matches!(index, 2 | 4 | 9 | 10 | 11) {
                    "Echo"
                } else {
                    "Other"
                };
                json!({"name":name,"type":"text"})
            }));
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "journals",
                        "JournalEntry",
                        json!({
                "_id":"journalchampion1","name":"Champion","pages":[
                    {"_id":"aaaaaaaaaaaaaaaa","name":"Champion","type":"text"},
                    {"_id":"bbbbbbbbbbbbbbbb","name":"champion","type":"text"},
                    {"_id":"cccccccccccccccc","name":"CHAMPION","type":"text"},
                    {"name":"Champion","type":"text"},
                    {"_id":"dddddddddddddddd","name":"Champions","type":"text"}]}),
                    ),
                    record(
                        "journals",
                        "JournalEntry",
                        json!({"_id":"journalchampion2","name":"Champion","pages":index_pages}),
                    ),
                    record(
                        "classes",
                        "Item",
                        json!({"_id":"championclass001","name":"Champion","type":"class"}),
                    ),
                ],
                false,
            )?)
        }))
        .worker;
    let execution = crate::ReadExecutionContext::uncancellable();
    let mut req = request(
        SearchCriteria::TextSearch {
            lexical: None,
            query: "\"cHaMpIoN\"".into(),
            filter: None,
            mode: RetrievalModeView::Lexical,
            search_content: None,
        },
        1,
    );
    req.page.size = 10;
    for detail in [
        SearchResultDetail::Records,
        SearchResultDetail::Compact,
        SearchResultDetail::Evidence,
    ] {
        req.result_detail = detail;
        let page = worker.search_page(req.clone(), &execution).unwrap();
        assert_eq!(page.page.total, 3);
        let row = page
            .rows
            .iter()
            .find(|r| r.record.record_key == "journals:journalchampion1")
            .unwrap();
        let matches = row.exact_journal_pages.as_ref().unwrap();
        assert_eq!((matches.pages.len(), matches.additional_count), (3, 1));
        let mut ids = std::collections::BTreeSet::new();
        for link in &matches.pages {
            assert_eq!(link.navigation.record_key, row.record.record_key);
            assert!(link.title.eq_ignore_ascii_case("Champion"));
            let [owner] = link.navigation.owners.as_slice() else {
                panic!("page address")
            };
            assert_eq!(owner.collection, "/pages");
            assert!(ids.insert(owner.identity.clone()));
            assert_eq!(
                link.navigation.source_fingerprint.is_some(),
                matches!(owner.identity, OwnedContentIdentity::SnapshotLocal { .. })
            );
            assert!(link.navigation.field.is_none() && link.navigation.passage.is_none());
            if detail == SearchResultDetail::Records {
                let mut open = atlas_app_model::RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: Some(page.artifact_generation.clone()),
                    spell_rank: None,
                    record_key: link.navigation.record_key.clone(),
                    owners: link.navigation.owners.clone(),
                    fields: vec![],
                    passage: None,
                    source_fingerprint: link.navigation.source_fingerprint.clone(),
                };
                let page_detail = worker.record_detail_at(open.clone()).unwrap();
                assert_eq!(page_detail.selected, link.navigation);
                let atlas_app_model::RecordBodyView::JournalPage(selected_page) =
                    page_detail.presentation.body
                else {
                    panic!("journal page")
                };
                let journal = worker.record_detail(&row.record.record_key).unwrap();
                let atlas_app_model::RecordBodyView::Journal(journal) = journal.presentation.body
                else {
                    panic!("containing journal")
                };
                assert_eq!(selected_page.journal_pages, Some(journal.pages));
                open.expected_artifact_generation = Some("stale-page-generation".into());
                assert_eq!(
                    worker
                        .record_detail_at(open)
                        .unwrap_err()
                        .into_app_error()
                        .code,
                    AppErrorCode::ArtifactGenerationChanged
                );
            }
        }
        assert!(ids.contains(&OwnedContentIdentity::SnapshotLocal { index: 3 }));
        assert!(
            page.rows
                .iter()
                .filter(|other| other.record.record_key != row.record.record_key)
                .all(|other| other.exact_journal_pages.is_none())
        );
    }
    if let SearchCriteria::TextSearch { search_content, .. } = &mut req.criteria {
        *search_content = Some(SearchContentScope::Core);
    }
    let core = worker.search_page(req.clone(), &execution).unwrap();
    assert_eq!(core.page.total, 3);
    assert!(
        core.rows
            .iter()
            .all(|row| row.exact_journal_pages.is_none())
    );
    req.criteria = SearchCriteria::TextSearch {
        lexical: None,
        query: "Echo".into(),
        filter: None,
        mode: RetrievalModeView::Lexical,
        search_content: None,
    };
    let result = worker.search_page(req, &execution).unwrap();
    let matches = result.rows[0].exact_journal_pages.as_ref().unwrap();
    assert_eq!(matches.additional_count, 2);
    let owners: Vec<_> = matches
        .pages
        .iter()
        .map(|p| p.navigation.owners[0].identity.clone())
        .collect();
    assert_eq!(
        owners,
        [2, 4, 9].map(|index| OwnedContentIdentity::SnapshotLocal { index })
    );
}

#[test]
fn selected_profile_is_request_local_and_stored_similar_and_lexical_need_no_model_assets() {
    let executor = RetrievalExecutor::from_test_fixture_factory(2, 16, || {
        Ok(prepare_input_fixture(atlas_search::test_support::input_with_both_profiles((0..3).map(|i|record("items","Item",json!({"_id":format!("{i:016}"),"name":format!("Record {i}"),"type":"effect"}))).collect()))?)
    });
    let worker = fixture_worker_with_executor(executor).worker;
    let execution = crate::ReadExecutionContext::uncancellable();
    let mut similar = request(
        SearchCriteria::SimilarRecords {
            search_content: None,
            source_sections: None,
            seed_record_key: "items:0000000000000000".into(),
            embedded_path: vec![],
            source_fingerprint: None,
            similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
            filter: None,
        },
        1,
    );
    similar.search_profile = Some(atlas_domain::SearchProfileId::new("embeddinggemma"));
    let gemma = worker.search_page(similar.clone(), &execution).unwrap();
    assert_eq!(gemma.search_profile.as_str(), "embeddinggemma");
    assert!(!gemma.rows.is_empty());
    similar.search_profile = None;
    let base = worker.search_page(similar.clone(), &execution).unwrap();
    assert_eq!(base.search_profile.as_str(), "bge-base");
    assert_eq!(base.artifact_generation, gemma.artifact_generation);
    let mut lexical = request(
        SearchCriteria::TextSearch {
            lexical: None,
            search_content: None,
            query: "Record".into(),
            filter: None,
            mode: RetrievalModeView::Lexical,
        },
        1,
    );
    lexical.search_profile = Some(atlas_domain::SearchProfileId::new("embeddinggemma"));
    assert_eq!(
        worker
            .search_page(lexical.clone(), &execution)
            .unwrap()
            .search_profile
            .as_str(),
        "embeddinggemma"
    );
    lexical.search_profile = Some(atlas_domain::SearchProfileId::new("missing"));
    assert!(
        worker
            .search_page(lexical, &execution)
            .unwrap_err()
            .into_app_error()
            .message
            .contains("missing")
    );
    similar.search_profile = Some(atlas_domain::SearchProfileId::new("missing"));
    assert!(
        worker
            .search_page(similar, &execution)
            .unwrap_err()
            .into_app_error()
            .message
            .contains("missing")
    );
}

#[test]
fn lexical_page_uses_one_snapshot_and_checks_its_generation_before_connection_scope() {
    let (fixture, executor) = fixture(false);
    let execution = crate::ReadExecutionContext::uncancellable();
    let mut lexical = request(
        SearchCriteria::TextSearch {
            query: "Rec".into(),
            mode: RetrievalModeView::Lexical,
            filter: None,
            search_content: None,
            lexical: Some(atlas_domain::LexicalOptions {
                fields: atlas_domain::LexicalFields::RecordNames,
                matching: atlas_domain::LexicalMatch::LastTokenPrefix,
            }),
        },
        1,
    );
    executor.fail_after_submissions(1);
    let page = fixture
        .worker
        .search_page(lexical.clone(), &execution)
        .unwrap();
    assert_eq!(page.page.total, 4);
    assert_eq!(executor.remaining_submission_budget(), Some(0));
    let mut parent = static_parent(lexical.clone());
    parent.exclude_clause_id = Some("missing".into());
    lexical.connection_scope = Some(atlas_app_model::SearchConnectionScope {
        parent,
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        include_contents: true,
    });
    lexical.expected_artifact_generation = Some("stale".into());
    executor.fail_after_submissions(1);
    let error = fixture
        .worker
        .search_page(lexical, &execution)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
}

#[test]
fn selected_contextual_facets_reject_stale_generation_before_query_inference() {
    let (worker, _) = fixture(true);
    let error = worker
        .worker
        .discover_filter_counts(
            atlas_app_model::DiscoverFilterCountsRequest {
                context: atlas_app_model::FilterDiscoveryContext::Filtered {
                    connection_scope: None,
                    search_content: None,
                    search_profile: Some(atlas_domain::SearchProfileId::new("bge-base")),
                    expected_artifact_generation: Some("stale-generation".into()),
                    filter: None,
                    text: Some("query needing unavailable native session".into()),
                },
                field_id: "kind".into(),
                clause_id: None,
                values: vec![],
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap_err();
    assert_eq!(
        error.into_app_error().code,
        AppErrorCode::ArtifactGenerationChanged
    );
}

#[test]
fn stale_ancestor_precedes_missing_lists_and_invalid_picker_clauses() {
    let (fixture, _) = fixture(false);
    let scope = |parent| atlas_app_model::SearchConnectionScope {
        parent,
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        include_contents: true,
    };
    let mut outer = static_parent(request(SearchCriteria::ListRecords { filter: None }, 1));
    outer.expected_artifact_generation = Some("stale".into());
    let mut inner = static_parent(request(SearchCriteria::ListRecords { filter: None }, 1));
    inner.connection_scope = Some(Box::new(scope(outer.clone())));
    inner.exclude_clause_id = Some("removed".into());
    for parent in [outer, inner] {
        let error = fixture
            .worker
            .discover_filter_counts(
                atlas_app_model::DiscoverFilterCountsRequest {
                    context: atlas_app_model::FilterDiscoveryContext::SavedList {
                        list_ref: "deleted".into(),
                        connection_scope: Some(scope(parent)),
                        search_content: None,
                        search_profile: None,
                        expected_artifact_generation: None,
                        filter: None,
                        text: None,
                    },
                    field_id: "kind".into(),
                    clause_id: None,
                    values: vec![],
                },
                &crate::ReadExecutionContext::uncancellable(),
            )
            .unwrap_err();
        assert_eq!(
            error.into_app_error().code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }
}

fn levels_at_least_two() -> atlas_domain::QueryPredicate {
    serde_json::from_value(json!({"kind":"compare","field":"level","op":"gte","value":2})).unwrap()
}

#[test]
fn exact_record_alternatives_and_exclusions_apply_to_browse_text_and_similar() {
    let (f, _) = fixture(true);
    let execution = crate::ReadExecutionContext::uncancellable();
    let allowed = "items:0000000000000001";
    let filter: atlas_domain::QueryPredicate = serde_json::from_value(json!({
        "kind":"all_of","children":[
            {"kind":"any_of","children":[
                {"kind":"compare","field":"level","op":"eq","value":3},
                {"kind":"in","field":"record.key","values":[allowed,"actors:Missing"]}
            ]},
            {"kind":"not","predicate":{
                "kind":"compare","field":"record.key","op":"eq","value":"items:0000000000000003"
            }}
        ]
    }))
    .unwrap();
    for (title, total) in [("Record 1", 1), ("Record 3", 0)] {
        let exact = f
            .worker
            .search_exact(
                atlas_app_model::ExactSearchRequest {
                    query: title.into(),
                    filter: Some(filter.clone()),
                    expected_artifact_generation: None,
                },
                &execution,
            )
            .unwrap();
        assert_eq!(exact.total, total);
    }
    for criteria in [
        SearchCriteria::ListRecords {
            filter: Some(filter.clone()),
        },
        SearchCriteria::TextSearch {
            query: "Record".into(),
            mode: RetrievalModeView::Lexical,
            lexical: None,
            search_content: None,
            filter: Some(filter.clone()),
        },
        SearchCriteria::SimilarRecords {
            seed_record_key: "items:0000000000000000".into(),
            search_content: None,
            source_sections: None,
            embedded_path: vec![],
            source_fingerprint: None,
            similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
            filter: Some(filter),
        },
    ] {
        let page = f
            .worker
            .search_page(request(criteria, 1), &execution)
            .unwrap();
        assert_eq!(page.page.total, 1);
        assert_eq!(page.rows[0].record.record_key, allowed);
    }
}

#[test]
fn record_vocabulary_includes_selected_labels_outside_the_matching_page() {
    use atlas_app_model::{
        DiscoverFilterValuesRequest, FilterValueListView, FilterVocabularyScope,
    };
    use atlas_domain::{QueryLiteral, query::RECORD_KEY};
    let f =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 8, || {
            let records = ["RecordCase000001", "recordCase000001"]
                .into_iter()
                .map(|id| {
                    record(
                        "items",
                        "Item",
                        json!({
                            "_id":id,"name":"Twin","type":"effect",
                            "system":{"level":{"value":1},"description":{"value":"<p>A twin.</p>"}}
                        }),
                    )
                })
                .collect();
            let mut source = input(records, false);
            atlas_search::test_support::add_remaster_alias(
                &mut source,
                &"items:recordCase000001".parse().unwrap(),
                "Former Twin",
            )?;
            Ok(prepare_input_fixture(source)?)
        }));
    let execution = crate::ReadExecutionContext::uncancellable();
    let selected = "items:recordCase000001";
    let FilterValueListView::Vocabulary { values, .. } = f
        .worker
        .discover_filter_values(
            DiscoverFilterValuesRequest::Vocabulary {
                expected_artifact_generation: None,
                scope: FilterVocabularyScope::Artifact,
                field_id: RECORD_KEY.into(),
                text: Some("Twin".into()),
                offset: 0,
                limit: 1,
                selected_values: [selected, "actors:Missing"]
                    .map(|key| QueryLiteral::String(key.into()))
                    .to_vec(),
            },
            &execution,
        )
        .unwrap()
    else {
        panic!("record vocabulary")
    };
    assert_eq!(values.total_values, 2);
    assert_eq!(values.options.len(), 3);
    assert!(values.options[0].label.contains("items:RecordCase000001"));
    assert!(values.options[1].label.contains(selected));
    assert!(values.options[1].help.is_some());
    assert_eq!(
        values.options[2].label,
        "Record unavailable (actors:Missing)"
    );
    assert!(values.options[2].help.is_none());
    for (offset, expected) in values.options.iter().take(2).enumerate() {
        let FilterValueListView::Vocabulary { values: page, .. } = f
            .worker
            .discover_filter_values(
                DiscoverFilterValuesRequest::Vocabulary {
                    expected_artifact_generation: None,
                    scope: FilterVocabularyScope::Artifact,
                    field_id: RECORD_KEY.into(),
                    text: Some("Twin".into()),
                    offset,
                    limit: 1,
                    selected_values: vec![],
                },
                &execution,
            )
            .unwrap()
        else {
            panic!("record page")
        };
        assert_eq!(page.options[0].label, expected.label);
    }
    // An alias of one twin must never make the other twin eligible.
    for (key, total) in [(selected, 1), ("items:RecordCase000001", 0)] {
        let filter: atlas_domain::QueryPredicate = serde_json::from_value(json!({
            "kind":"compare","field":"record.key","op":"eq","value":key
        }))
        .unwrap();
        let exact = f
            .worker
            .search_exact(
                atlas_app_model::ExactSearchRequest {
                    query: "Former Twin".into(),
                    filter: Some(filter.clone()),
                    expected_artifact_generation: None,
                },
                &execution,
            )
            .unwrap();
        assert_eq!(exact.total, total);
        let mut suggestion = request(
            SearchCriteria::TextSearch {
                mode: RetrievalModeView::Lexical,
                query: "Form".into(),
                filter: Some(filter),
                search_content: None,
                lexical: Some(atlas_domain::LexicalOptions {
                    fields: atlas_domain::LexicalFields::RecordNames,
                    matching: atlas_domain::LexicalMatch::LastTokenPrefix,
                }),
            },
            1,
        );
        suggestion.result_detail = atlas_app_model::SearchResultDetail::Records;
        let page = f.worker.search_page(suggestion, &execution).unwrap();
        assert_eq!(page.page.total as usize, total);
    }
}

#[test]
fn browse_pages_keep_exact_filtered_totals_and_need_no_retained_handle() {
    let (f, _) = fixture(false);
    let mut criteria = request(
        SearchCriteria::ListRecords {
            filter: Some(levels_at_least_two()),
        },
        1,
    );
    let first = f
        .worker
        .search_page(
            criteria.clone(),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(first.mode, SearchModeSummary::ListRecords);
    assert_eq!(first.page.total, 2);
    assert!(first.coverage.is_none());
    assert_eq!(first.page.next_page, Some(2));
    assert!(first.rows[0].matches.is_empty());
    criteria.expected_artifact_generation = Some(first.artifact_generation.clone());
    criteria.page.number = 2;
    let second = f
        .worker
        .search_page(
            criteria.clone(),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(
        [
            first.rows[0].record.record_key.as_str(),
            second.rows[0].record.record_key.as_str()
        ],
        ["items:0000000000000002", "items:0000000000000003"]
    );
    assert_eq!(second.artifact_generation, first.artifact_generation);
    assert!(!second.page.has_more);
    assert_eq!(second.page.total, 2);

    // Independent preview searches do not allocate or evict continuation state.
    for _ in 0..65 {
        f.worker
            .search_page(
                request(SearchCriteria::ListRecords { filter: None }, 1),
                &crate::ReadExecutionContext::uncancellable(),
            )
            .unwrap();
    }
    assert_eq!(
        f.worker
            .search_page(
                criteria.clone(),
                &crate::ReadExecutionContext::uncancellable()
            )
            .unwrap(),
        second
    );
    criteria.page.number = 3;
    let beyond_last = f
        .worker
        .search_page(criteria, &crate::ReadExecutionContext::uncancellable())
        .unwrap();
    assert!(beyond_last.rows.is_empty());
    assert_eq!(beyond_last.page.total, 2);
    assert!(!beyond_last.page.has_more);
}

#[test]
fn lexical_pages_preserve_filters_counts_and_exact_owned_witnesses() {
    let (f, _) = fixture(false);
    let mut criteria = request(
        SearchCriteria::TextSearch {
            lexical: None,
            search_content: None,
            query: "Record".into(),
            filter: Some(levels_at_least_two()),
            mode: RetrievalModeView::Lexical,
        },
        1,
    );
    let first = f
        .worker
        .search_page(
            criteria.clone(),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(first.page.total, 2);
    assert!(first.coverage.as_ref().unwrap().exhaustive);
    assert_eq!(first.coverage.as_ref().unwrap().semantic_unit_window, None);
    criteria.expected_artifact_generation = Some(first.artifact_generation.clone());
    criteria.page.number = 2;
    let second = f
        .worker
        .search_page(criteria, &crate::ReadExecutionContext::uncancellable())
        .unwrap();
    assert_eq!(second.page.total, first.page.total);
    let mut keys = [
        first.rows[0].record.record_key.as_str(),
        second.rows[0].record.record_key.as_str(),
    ];
    keys.sort_unstable();
    assert_eq!(keys, ["items:0000000000000002", "items:0000000000000003"]);
    let owned = f
        .worker
        .search_page(
            request(
                SearchCriteria::TextSearch {
                    lexical: None,
                    search_content: None,
                    query: "Owned flare".into(),
                    filter: None,
                    mode: RetrievalModeView::Lexical,
                },
                1,
            ),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_eq!(owned.rows[0].record.record_key, "actors:actor00000000000");
    let witness = &owned.rows[0].matches[0];
    assert_eq!(witness.navigation.owners.len(), 1);
    assert_eq!(
        witness.navigation.owners[0].identity,
        atlas_domain::OwnedContentIdentity::Stable("owned00000000000".into())
    );
    assert_eq!(witness.label.as_deref(), Some("Owned flare"));
    let sections = owned.rows[0].matching_sections.as_ref().unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].navigation, witness.navigation);
    assert!(owned.rows[0].similarity.is_none());
}

#[test]
fn similar_pages_preserve_seed_exclusion_filtering_and_bounded_coverage() {
    let (f, _) = fixture(true);
    let execution = crate::ReadExecutionContext::uncancellable();
    let similar = |seed: &str| {
        request(
            SearchCriteria::SimilarRecords {
                search_content: None,
                source_sections: None,
                seed_record_key: seed.into(),
                embedded_path: vec![],
                source_fingerprint: None,
                similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
                filter: Some(levels_at_least_two()),
            },
            1,
        )
    };
    let eligible_page = f
        .worker
        .search_page(similar("items:0000000000000002"), &execution)
        .unwrap();
    assert_eq!(eligible_page.page.total, 1);
    assert_eq!(
        eligible_page.rows[0].record.record_key,
        "items:0000000000000003"
    );

    let mut criteria = similar("items:0000000000000000");
    let first = f.worker.search_page(criteria.clone(), &execution).unwrap();
    let SearchModeSummary::SimilarRecords { seed, .. } = &first.mode else {
        panic!("expected Similar summary");
    };
    assert_eq!(seed.title, "Record 0");
    assert_eq!(first.page.total, 2);
    assert_ne!(first.rows[0].record.record_key, seed.record_key);
    assert!(!first.coverage.as_ref().unwrap().exhaustive);
    assert!(
        serde_json::to_value(seed)
            .unwrap()
            .get("presentation")
            .is_none()
    );
    criteria.expected_artifact_generation = Some(first.artifact_generation.clone());
    criteria.page.number = 2;
    let second = f.worker.search_page(criteria, &execution).unwrap();
    assert_eq!(second.coverage, first.coverage);
    assert_eq!(second.mode, first.mode);
    let mut keys = [
        first.rows[0].record.record_key.as_str(),
        second.rows[0].record.record_key.as_str(),
    ];
    keys.sort_unstable();
    assert_eq!(keys, ["items:0000000000000002", "items:0000000000000003"]);
    assert!(!second.page.has_more);
}

#[test]
fn changed_generation_rejects_semantic_and_hybrid_pages_before_query_embedding() {
    let (f, _) = fixture(false);
    let generation = f
        .worker
        .search_page(
            request(SearchCriteria::ListRecords { filter: None }, 1),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap()
        .artifact_generation;
    for mode in [RetrievalModeView::Semantic, RetrievalModeView::Hybrid] {
        let mut query = request(
            SearchCriteria::TextSearch {
                lexical: None,
                search_content: None,
                query: "Record".into(),
                filter: None,
                mode,
            },
            2,
        );
        query.expected_artifact_generation = Some("previous-generation".into());
        let error = f
            .worker
            .search_page(query.clone(), &crate::ReadExecutionContext::uncancellable())
            .unwrap_err()
            .into_app_error();
        assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
        assert_eq!(error.retryable, Some(false));
        assert_eq!(
            error.recoverable_action,
            Some(AppRecoverableAction::RefreshResults)
        );
        assert_eq!(
            error.details,
            Some(
                json!({"expected_artifact_generation":"previous-generation","actual_artifact_generation":generation})
            )
        );
        // Without the stale expectation, this same fixture reaches model readiness.
        query.expected_artifact_generation = Some(generation.clone());
        assert_eq!(
            f.worker
                .search_page(query, &crate::ReadExecutionContext::uncancellable())
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::VectorReadinessRequired
        );
    }
}

#[test]
fn anchored_similar_request_rejects_a_stale_detail_generation() {
    let (f, _) = fixture(true);
    let mut query = request(
        SearchCriteria::SimilarRecords {
            search_content: None,
            source_sections: None,
            seed_record_key: "items:0000000000000000".into(),
            embedded_path: vec![],
            source_fingerprint: None,
            similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
            filter: None,
        },
        1,
    );
    query.expected_artifact_generation = Some("old-detail-generation".into());
    assert_eq!(
        f.worker
            .search_page(query, &crate::ReadExecutionContext::uncancellable())
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::ArtifactGenerationChanged
    );
}

#[test]
fn restarted_service_rejects_prior_pages_when_only_build_context_changes() {
    let service = |revision: &'static str| {
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            move || {
                let mut built = input(
                    vec![record(
                        "items",
                        "Item",
                        json!({"_id":"record0000000000","type":"effect","name":"Stable record","system":{"description":{"value":"<p>Stable content</p>"}}}),
                    )],
                    false,
                );
                built.context.source_revision = Some(revision.into());
                for record in &mut built.records {
                    record.preparation_context_hash = built.context.preparation_sha256()?;
                }
                Ok(prepare_input_fixture(built)?)
            },
        ))
    };
    let a = service("revision-a");
    let b = service("revision-b");
    let first = a
        .worker
        .search_page(
            request(SearchCriteria::ListRecords { filter: None }, 1),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    let mut next = request(SearchCriteria::ListRecords { filter: None }, 2);
    next.expected_artifact_generation = Some(first.artifact_generation.clone());
    let error = b
        .worker
        .search_page(next, &crate::ReadExecutionContext::uncancellable())
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::ArtifactGenerationChanged);
    let refreshed = b
        .worker
        .search_page(
            request(SearchCriteria::ListRecords { filter: None }, 1),
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert_ne!(first.artifact_generation, refreshed.artifact_generation);
    assert_eq!(first.rows, refreshed.rows);
    assert_eq!(
        a.worker
            .record_detail("items:record0000000000")
            .unwrap()
            .selected
            .source_fingerprint,
        b.worker
            .record_detail("items:record0000000000")
            .unwrap()
            .selected
            .source_fingerprint,
        "source navigation identity is separate from complete build generation",
    );
}

#[test]
fn invalid_pages_and_missing_similar_seeds_remain_explicit_errors() {
    let (f, _) = fixture(true);
    let mut browse = request(SearchCriteria::ListRecords { filter: None }, 1);
    browse.page.size = 101;
    assert_eq!(
        f.worker
            .search_page(browse, &crate::ReadExecutionContext::uncancellable())
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
    let missing = request(
        SearchCriteria::SimilarRecords {
            search_content: None,
            source_sections: None,
            seed_record_key: "items:missing000000000".into(),
            embedded_path: vec![],
            source_fingerprint: None,
            similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
            filter: None,
        },
        1,
    );
    assert_eq!(
        f.worker
            .search_page(missing, &crate::ReadExecutionContext::uncancellable())
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::RecordNotFound
    );
}

#[test]
fn relationship_pages_label_exact_entries_and_page_evidence_with_generation_guards() {
    use atlas_app_model::RelationshipOccurrencesRequest;
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![
                record(
                    "items",
                    "Item",
                    json!({"_id":"target0000000000","name":"Leather Armor","type":"armor"}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"actor00000000000","name":"Guard","type":"npc","items":[{"_id":"owned00000000000","name":"Guard's armor","type":"armor","_stats":{"compendiumSource":"Compendium.pf2e.items.Item.target0000000000"},"system":{"description":{"value":"<p>@UUID[Compendium.pf2e.items.Item.target0000000000]</p>"}}}]}),
                ),
            ],
            false,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let execution = crate::ReadExecutionContext::uncancellable();
    let target = f.worker.record_detail("items:target0000000000").unwrap();
    let constraint = atlas_domain::QueryRelationship {
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        selection: crate::relationship_search::query_selection(&target.selected).unwrap(),
        include_contents: true,
    };
    let mut criteria = request(SearchCriteria::ListRecords { filter: None }, 1);
    let filter = relationship_predicate(constraint.clone());
    criteria.criteria = SearchCriteria::ListRecords {
        filter: Some(filter.clone()),
    };
    let result = f.worker.search_page(criteria.clone(), &execution).unwrap();
    let evidence_reads = f.worker.last_read_metrics();
    let records = f
        .worker
        .search_page(
            SearchResultsRequest {
                include_journal_pages: None,
                result_detail: atlas_app_model::SearchResultDetail::Records,
                ..criteria.clone()
            },
            &execution,
        )
        .unwrap();
    let records_reads = f.worker.last_read_metrics();
    let compact = f
        .worker
        .search_page(
            SearchResultsRequest {
                include_journal_pages: None,
                result_detail: atlas_domain::SearchResultDetail::Compact,
                ..criteria.clone()
            },
            &execution,
        )
        .unwrap();
    assert_eq!(compact.rows, result.rows);
    assert_eq!(compact.page, result.page);
    assert_eq!(
        compact.result_detail,
        atlas_domain::SearchResultDetail::Compact
    );
    assert_eq!(records.page, result.page);
    assert_eq!(records.relationship_clauses, result.relationship_clauses);
    assert_eq!(records.rows[0].record, result.rows[0].record);
    assert!(records.rows[0].relationship_evidence.is_empty());
    assert!(records_reads.sql_statements < evidence_reads.sql_statements);
    assert_eq!(result.relationship_clauses[0].title, "Leather Armor");
    assert_eq!(result.page.total, 1);
    assert_eq!(result.rows[0].relationship_evidence[0].page.total, 2);
    assert_eq!(
        result.rows[0].relationship_evidence[0].occurrences[0]
            .source_title
            .as_deref(),
        Some("Guard's armor")
    );
    assert!(
        result.rows[0].relationship_evidence[0]
            .occurrences
            .iter()
            .any(|o| o.origin == "structured" && o.kind == "CompendiumProvenance")
    );
    assert!(
        result.rows[0].relationship_evidence[0]
            .occurrences
            .iter()
            .any(|o| o.origin == "content")
    );
    let page = f
        .worker
        .relationship_occurrences(
            RelationshipOccurrencesRequest {
                filter: filter.clone(),
                clause_id: "link".into(),
                result_record_key: result.rows[0].record.record_key.clone(),
                page: SearchPageRequest { number: 2, size: 1 },
                expected_artifact_generation: result.artifact_generation.clone(),
            },
            &execution,
        )
        .unwrap();
    assert_eq!((page.page.total, page.occurrences.len()), (2, 1));
    assert_eq!(
        page.occurrences[0],
        result.rows[0].relationship_evidence[0].occurrences[1]
    );
    assert!(!page.page.has_more);
    let mut main = constraint.clone();
    main.include_contents = false;
    criteria.criteria = SearchCriteria::ListRecords {
        filter: Some(relationship_predicate(main)),
    };
    assert_eq!(
        f.worker
            .search_page(criteria.clone(), &execution)
            .unwrap()
            .page
            .total,
        0
    );
    let mut invalid_constraint = constraint.clone();
    invalid_constraint.selection.owners = vec![atlas_domain::OwnedContentLocator {
        collection: "/items".into(),
        identity: atlas_domain::OwnedContentIdentity::SnapshotLocal { index: 0 },
    }];
    criteria.criteria = SearchCriteria::TextSearch {
        lexical: None,
        search_content: None,
        query: "needs unavailable inference".into(),
        filter: Some(relationship_predicate(invalid_constraint)),
        mode: RetrievalModeView::Semantic,
    };
    let invalid = f
        .worker
        .search_page(criteria.clone(), &execution)
        .unwrap_err()
        .into_app_error();
    assert_eq!(
        invalid.code,
        AppErrorCode::InvalidRequest,
        "selection fingerprint must fail before unavailable inference"
    );
    criteria.expected_artifact_generation = Some("stale".into());
    let invalid = f
        .worker
        .search_page(criteria, &execution)
        .unwrap_err()
        .into_app_error();
    assert_eq!(invalid.code, AppErrorCode::ArtifactGenerationChanged);
    let invalid = f
        .worker
        .relationship_occurrences(
            RelationshipOccurrencesRequest {
                filter,
                clause_id: "link".into(),
                result_record_key: "actors:actor00000000000".into(),
                page: SearchPageRequest { number: 1, size: 1 },
                expected_artifact_generation: "stale".into(),
            },
            &execution,
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(invalid.code, AppErrorCode::ArtifactGenerationChanged);
}

#[test]
fn relationship_source_navigation_opens_structured_owner_and_precise_prose_field() {
    use atlas_app_model::RecordDetailRequest;
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_source_fixture(
            vec![
                record(
                    "items",
                    "Item",
                    json!({"_id":"target0000000000","name":"Leather Armor","type":"armor"}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"actor00000000000","name":"Guard","type":"npc","items":[{"_id":"owned00000000000","name":"Guard's armor","type":"armor","_stats":{"compendiumSource":"Compendium.pf2e.items.Item.target0000000000"},"system":{"description":{"value":"<p>Wears @UUID[Compendium.pf2e.items.Item.target0000000000].</p>"}}}]}),
                ),
            ],
            true,
        )?)
    });
    let f = fixture_worker_with_executor(executor);
    let execution = crate::ReadExecutionContext::uncancellable();
    let target = f.worker.record_detail("items:target0000000000").unwrap();
    let mut criteria = request(SearchCriteria::ListRecords { filter: None }, 1);
    criteria.criteria = SearchCriteria::ListRecords {
        filter: Some(relationship_predicate(atlas_domain::QueryRelationship {
            direction: atlas_domain::QueryRelationshipDirection::Incoming,
            selection: crate::relationship_search::query_selection(&target.selected).unwrap(),
            include_contents: true,
        })),
    };
    let result = f.worker.search_page(criteria, &execution).unwrap();
    let occurrences = &result.rows[0].relationship_evidence[0].occurrences;
    for origin in ["structured", "content"] {
        let occurrence = occurrences.iter().find(|o| o.origin == origin).unwrap();
        let navigation = &occurrence.source_navigation;
        assert!(
            !navigation.owners.is_empty(),
            "must open the referring item, not its parent"
        );
        assert_eq!(navigation.owners, occurrence.source.owners);
        if origin == "structured" {
            assert_eq!(occurrence.kind, "CompendiumProvenance");
            assert_eq!(
                occurrence.source.field, "/_stats/compendiumSource",
                "raw provenance remains exact"
            );
            assert!(navigation.field.is_none());
        } else {
            assert_eq!(
                navigation.field.as_deref(),
                Some("/system/description/value")
            );
            assert_eq!(
                navigation.field.as_deref(),
                Some(occurrence.source.field.as_str())
            );
        }
        let opened = f
            .worker
            .record_detail_at(RecordDetailRequest {
                include_character_sheet: false,
                include_similarity_family: false,
                include_build_choices: false,
                include_section_rendering: false,
                expected_artifact_generation: None,
                spell_rank: navigation.spell_rank,
                record_key: navigation.record_key.clone(),
                owners: navigation.owners.clone(),
                fields: navigation.field.iter().cloned().collect(),
                passage: navigation.passage.clone(),
                source_fingerprint: navigation.source_fingerprint.clone(),
            })
            .unwrap();
        assert_eq!(opened.selected.record_key, navigation.record_key);
        assert_eq!(opened.selected.owners, navigation.owners);
        assert_eq!(opened.selected.field, navigation.field);
        assert_eq!(opened.selected.passage, navigation.passage);
    }
    let parts = f
        .worker
        .similarity_parts(
            atlas_app_model::SimilarityPartsRequest {
                seed: atlas_domain::SimilaritySeed::root(
                    "actors:actor00000000000".parse().unwrap(),
                ),
                search_profile: None,
                expected_artifact_generation: Some(result.artifact_generation.clone()),
            },
            &execution,
        )
        .unwrap();
    let passage = parts
        .parts
        .iter()
        .filter_map(|p| p.part())
        .filter_map(|p| p.navigation.as_ref())
        .find(|n| !n.owners.is_empty() && n.field.as_deref() == Some("/system/description/value"))
        .unwrap();
    let mut embedded = passage.clone();
    embedded.passage = None;
    embedded.field = None;
    let mut root = embedded.clone();
    root.owners.clear();
    for (address, expected_decodes) in [(&root, 0), (&embedded, 1), (passage, 1)] {
        let filter = relationship_predicate(atlas_domain::QueryRelationship {
            direction: atlas_domain::QueryRelationshipDirection::Outgoing,
            selection: crate::relationship_search::query_selection(address).unwrap(),
            include_contents: true,
        });
        for criteria in [
            SearchCriteria::ListRecords {
                filter: Some(filter.clone()),
            },
            SearchCriteria::SimilarRecords {
                seed_record_key: "actors:actor00000000000".into(),
                embedded_path: vec![],
                source_fingerprint: None,
                filter: Some(filter.clone()),
                similarity: Some(atlas_domain::SimilarityOptions::Baseline {}),
                search_content: None,
                source_sections: None,
            },
            SearchCriteria::TextSearch {
                query: "Leather Armor".into(),
                mode: RetrievalModeView::Lexical,
                filter: Some(filter),
                lexical: None,
                search_content: None,
            },
        ] {
            let mut page = request(criteria, 1);
            page.result_detail = atlas_app_model::SearchResultDetail::Records;
            let matched = f.worker.search_page(page, &execution).unwrap();
            assert_eq!(matched.page.total, 1, "{address:?}");
            assert_eq!(matched.rows[0].record.record_key, "items:target0000000000");
            assert_eq!(
                matched.relationship_clauses[0].title,
                if address.owners.is_empty() {
                    "Guard"
                } else {
                    "Guard's armor"
                }
            );
            assert_eq!(
                f.worker.last_read_metrics().source_body_decodes,
                expected_decodes,
                "{address:?}"
            );
        }
    }
}

fn relationship_predicate(
    relationship: atlas_domain::QueryRelationship,
) -> atlas_domain::QueryPredicate {
    atlas_domain::QueryPredicate {
        clause_id: Some("link".into()),
        expression: atlas_domain::QueryExpression::Relationship { relationship },
    }
}

#[test]
fn similarity_inventory_and_explicit_parts_share_generation_and_effective_configuration() {
    let executor = RetrievalExecutor::from_test_fixture_factory(2, 16, || {
        let mut data = input((0..2).map(|i| record("items", "Item", json!({
            "_id":format!("{i:016}"),"name":format!("Related record {i}"),"type":"effect",
            "system":{"description":{"value":"<p>Shared explanatory content</p>"}}
        }))).collect(), true);
        for unit in &mut data.semantic_units {
            unit.vector.fill(0.0);
            unit.vector[0] = 1.0;
        }
        Ok(prepare_input_fixture(data)?)
    });
    let fixture = fixture_worker_with_executor(executor);
    let execution = crate::ReadExecutionContext::uncancellable();
    let seed = atlas_domain::SimilaritySeed::root("items:0000000000000000".parse().unwrap());
    let inventory = fixture
        .worker
        .similarity_parts(
            atlas_app_model::SimilarityPartsRequest {
                seed,
                search_profile: None,
                expected_artifact_generation: None,
            },
            &execution,
        )
        .unwrap();
    assert!(!inventory.parts.is_empty());
    assert!(
        inventory
            .parts
            .iter()
            .filter_map(|part| part.part())
            .all(|part| !part.role_label.is_empty())
    );
    let selected = inventory
        .parts
        .iter()
        .find(|part| part.part().is_some())
        .unwrap();
    let options = atlas_domain::SimilarityOptions::Passages {
        decay: 0.123456,
        parts: Some(vec![selected.selector().clone()]),
        candidate_parts: atlas_domain::SimilarityCandidateParts::Any,
    };
    let mut query = request(
        SearchCriteria::SimilarRecords {
            search_content: None,
            source_sections: None,
            seed_record_key: "items:0000000000000000".into(),
            embedded_path: vec![],
            source_fingerprint: None,
            filter: None,
            similarity: Some(options.clone()),
        },
        1,
    );
    assert_eq!(
        fixture
            .worker
            .search_page(query.clone(), &execution)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
    let connection = atlas_app_model::SearchConnectionScope {
        parent: static_parent(request(SearchCriteria::ListRecords { filter: None }, 1)),
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        include_contents: true,
    };
    let mut scoped = query.clone();
    scoped.connection_scope = Some(connection.clone());
    assert_eq!(
        fixture
            .worker
            .search_page(scoped, &execution)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
    query.expected_artifact_generation = Some(inventory.artifact_generation);
    let page = fixture
        .worker
        .search_page(query.clone(), &execution)
        .unwrap();
    assert!(!page.rows.is_empty());
    let configuration = page.similarity.as_ref().unwrap();
    assert_eq!(configuration.options, options);
    assert_eq!(configuration.role_recipe, inventory.role_recipe);
    let serialized = serde_json::to_value(&page).unwrap();
    assert_eq!(
        serialized["similarity"]["role_recipe"],
        inventory.role_recipe
    );
    for row in &page.rows {
        let destinations = row
            .matching_sections
            .as_ref()
            .expect("Similar passage destinations accompany comparison evidence");
        assert!(!destinations.is_empty());
        assert!(destinations.iter().all(|section| {
            row.matches
                .iter()
                .any(|witness| witness.navigation == section.navigation)
        }));
        let scores = &row.similarity.as_ref().unwrap().parts;
        assert_eq!(scores.len(), 1);
        assert_eq!(&scores[0].part, selected);
        assert!(scores[0].part.navigation().is_some());
    }
    query.expected_artifact_generation = Some("stale-inventory-generation".into());
    assert_eq!(
        fixture
            .worker
            .search_page(query, &execution)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::ArtifactGenerationChanged
    );
}

#[test]
fn core_source_acknowledges_identity_and_prose_and_identity_navigation_opens_the_header() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        let mut data = input((0..2).map(|i| record("actors", "Actor", json!({
            "_id":format!("{i:016}"),"name":format!("Creature {i}"),"type":"npc",
            "system":{"details":{"publicNotes":"<p>Shared description</p>"}},
            "items":[{"_id":"aaaaaaaaaaaaaaaa","name":"Excluded ability","type":"action",
                "system":{"description":{"value":"<p>Shared ability</p>"}}}]
        }))).collect(), true);
        for unit in &mut data.semantic_units {
            unit.vector.fill(0.0);
            unit.vector[0] = 1.0;
        }
        Ok(prepare_input_fixture(data)?)
    });
    let fixture = fixture_worker_with_executor(executor);
    let execution = crate::ReadExecutionContext::uncancellable();
    let page = fixture
        .worker
        .search_page(
            request(
                SearchCriteria::SimilarRecords {
                    seed_record_key: "actors:0000000000000000".into(),
                    embedded_path: vec![],
                    source_fingerprint: None,
                    filter: None,
                    similarity: None,
                    source_sections: Some(atlas_domain::SimilaritySourceSections::Core),
                    search_content: Some(atlas_domain::SearchContentScope::All),
                },
                1,
            ),
            &execution,
        )
        .unwrap();
    let config = page.similarity.as_ref().unwrap();
    assert_eq!(
        config.source_sections,
        Some(atlas_domain::SimilaritySourceSections::Core)
    );
    assert_eq!(config.search_content, atlas_domain::SearchContentScope::All);
    assert!(config.candidate_identity);
    assert_eq!(
        config.core_recipe.as_deref(),
        Some(atlas_domain::CORE_SECTIONS_RECIPE)
    );
    assert_eq!(config.recipe, atlas_domain::SIMILARITY_COMPONENT_RECIPE);
    let core = config.core.as_ref().unwrap();
    assert_eq!(core.family, atlas_domain::CoreSectionFamily::Npc);
    assert_eq!(
        core.representation,
        atlas_domain::CoreSectionRepresentation::IdentityAndProse
    );
    assert_eq!(core.selectors.len(), 2);
    assert_eq!(
        config
            .resolved_selectors
            .iter()
            .collect::<std::collections::BTreeSet<_>>(),
        core.selectors
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
    );
    assert!(!page.rows.is_empty());
    let evidence = page.rows[0].similarity.as_ref().unwrap();
    assert_eq!(evidence.selected_parts, 2);
    let identity = evidence
        .parts
        .iter()
        .find(|part| {
            matches!(
                part.part,
                atlas_app_model::SimilarityComponentView::Identity { .. }
            )
        })
        .unwrap();
    let navigation = identity.part.navigation().unwrap();
    assert_eq!(navigation.record_key, "actors:0000000000000000");
    assert!(navigation.field.is_none());
    assert!(navigation.owners.is_empty());
    assert_eq!(
        navigation.passage,
        Some(atlas_domain::SourcePassageAddress::Identity {})
    );
    let detail = fixture
        .worker
        .record_detail_at(atlas_app_model::RecordDetailRequest {
            include_character_sheet: false,
            include_similarity_family: false,
            include_build_choices: false,
            include_section_rendering: false,
            expected_artifact_generation: None,
            spell_rank: None,
            record_key: navigation.record_key.clone(),
            owners: vec![],
            fields: vec![],
            passage: navigation.passage.clone(),
            source_fingerprint: None,
        })
        .unwrap();
    assert_eq!(detail.selected, *navigation);
}

#[test]
fn core_text_scope_restricts_existing_owned_names_without_adding_paragraph_fts() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        Ok(prepare_input_fixture(input(
            vec![record(
                "actors",
                "Actor",
                json!({
                    "_id":"0000000000000000","name":"Root Identity","type":"npc",
                    "system":{"details":{"publicNotes":"<p>ParagraphOnlyWord</p>"}},
                    "items":[{"_id":"aaaaaaaaaaaaaaaa","name":"ExcludedAbilityWord","type":"action",
                        "system":{"description":{"value":"<p>Owned ability prose</p>"}}}]
                }),
            )],
            false,
        ))?)
    });
    let fixture = fixture_worker_with_executor(executor);
    let run = |query: &str, scope| {
        fixture
            .worker
            .search_page(
                request(
                    SearchCriteria::TextSearch {
                        lexical: None,
                        query: query.into(),
                        filter: None,
                        mode: RetrievalModeView::Lexical,
                        search_content: Some(scope),
                    },
                    1,
                ),
                &crate::ReadExecutionContext::uncancellable(),
            )
            .unwrap()
    };
    assert_eq!(
        run("ExcludedAbilityWord", atlas_domain::SearchContentScope::All)
            .rows
            .len(),
        1
    );
    let core = run(
        "ExcludedAbilityWord",
        atlas_domain::SearchContentScope::Core,
    );
    assert_eq!(core.search_content, atlas_domain::SearchContentScope::Core);
    assert_eq!(
        core.core_recipe.as_deref(),
        Some(atlas_domain::CORE_SECTIONS_RECIPE)
    );
    assert!(core.rows.is_empty());
    assert!(
        run("ParagraphOnlyWord", atlas_domain::SearchContentScope::Core)
            .rows
            .is_empty()
    );
    assert_eq!(
        run("Root Identity", atlas_domain::SearchContentScope::Core)
            .rows
            .len(),
        1
    );
}

#[test]
fn similarity_part_inventory_remains_available_without_vectors_or_model_assets() {
    let (fixture, _) = fixture(false);
    let inventory = fixture
        .worker
        .similarity_parts(
            atlas_app_model::SimilarityPartsRequest {
                seed: atlas_domain::SimilaritySeed::root("items:0000000000000000".parse().unwrap()),
                search_profile: None,
                expected_artifact_generation: None,
            },
            &crate::ReadExecutionContext::uncancellable(),
        )
        .unwrap();
    assert!(!inventory.parts.is_empty());
    assert!(inventory.parts.iter().all(|part| !part.has_vectors()));
}

#[test]
fn similarity_section_labels_preserve_authored_headings_and_navigate_checked_sources() {
    for semantic in [false, true] {
        let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, move || {
            let sources = vec![record(
                "actors",
                "Actor",
                json!({
                    "_id":"aaaaaaaaaaaaaaaa", "name":"Seed", "type":"npc",
                    "system":{"details":{"publicNotes":"<p>Unheaded introduction</p><h2>Public notes</h2><p>Authored heading content</p>","blurb":"Plain authored blurb"}},
                    "items":[{"name":"Local ability","type":"action","system":{"description":{"value":"<h2>Ability heading</h2><p>Owned content</p>"}}}, {"name":"Local unheaded ability","type":"action","system":{"description":{"value":"<p>Unheaded owned content</p>"}}}]
                }),
            )];
            let data = if semantic {
                atlas_search::test_support::input_with_both_profiles(sources)
            } else {
                input(sources, false)
            };
            Ok(prepare_input_fixture(data)?)
        });
        let fixture = fixture_worker_with_executor(executor);
        let execution = crate::ReadExecutionContext::uncancellable();
        let request = atlas_app_model::SimilarityPartsRequest {
            seed: atlas_domain::SimilaritySeed::root("actors:aaaaaaaaaaaaaaaa".parse().unwrap()),
            search_profile: None,
            expected_artifact_generation: None,
        };
        let inventory = fixture
            .worker
            .similarity_parts(request.clone(), &execution)
            .unwrap();
        if semantic {
            let mut other_profile = request.clone();
            other_profile.search_profile =
                Some(atlas_domain::SearchProfileId::new("embeddinggemma"));
            other_profile.expected_artifact_generation =
                Some(inventory.artifact_generation.clone());
            let other = fixture
                .worker
                .similarity_parts(other_profile, &execution)
                .unwrap();
            assert_eq!(inventory.artifact_generation, other.artifact_generation);
            assert_eq!(inventory.parts, other.parts);
        }
        let sections = inventory
            .parts
            .iter()
            .filter_map(|part| part.part())
            .collect::<Vec<_>>();
        let introduction = sections
            .iter()
            .copied()
            .find(|part| {
                part.owners.is_empty()
                    && part.field == "/system/details/publicNotes"
                    && part.section_ordinal == 0
            })
            .unwrap();
        assert_eq!(introduction.label, "Description");
        let passage = introduction
            .navigation
            .as_ref()
            .unwrap()
            .passage
            .as_ref()
            .unwrap();
        match passage {
            atlas_domain::SourcePassageAddress::HtmlSection {
                section_ordinal,
                chunk_bytes,
                ..
            } => {
                assert_eq!(*section_ordinal, 0);
                assert_eq!(chunk_bytes.start, 0);
                assert!(chunk_bytes.end > 0);
            }
            other => panic!("expected complete canonical introduction address: {other:?}"),
        }
        let heading = sections
            .iter()
            .copied()
            .find(|part| part.label == "Public notes")
            .unwrap();
        assert!(heading.navigation.is_some());
        let owned = sections
            .iter()
            .copied()
            .find(|part| part.owner_label == "Local ability")
            .unwrap();
        assert_eq!(owned.label, "Ability heading");
        assert!(
            owned
                .navigation
                .as_ref()
                .unwrap()
                .source_fingerprint
                .is_some()
        );
        let unheaded_owned = sections
            .iter()
            .copied()
            .find(|part| part.owner_label == "Local unheaded ability")
            .unwrap();
        assert!(
            matches!(unheaded_owned.navigation.as_ref().unwrap().passage.as_ref().unwrap(), atlas_domain::SourcePassageAddress::HtmlSection{chunk_bytes,..} if chunk_bytes.start==0 && chunk_bytes.end>0)
        );
        assert!(
            unheaded_owned
                .navigation
                .as_ref()
                .unwrap()
                .source_fingerprint
                .is_some()
        );
        let plain = sections
            .iter()
            .copied()
            .find(|part| part.field == "/system/details/blurb")
            .unwrap();
        assert!(
            matches!(plain.navigation.as_ref().unwrap().passage.as_ref().unwrap(), atlas_domain::SourcePassageAddress::PlainSection{chunk_bytes,..} if chunk_bytes.start==0 && chunk_bytes.end>0)
        );
        for part in [introduction, heading, owned, unheaded_owned, plain] {
            let navigation = part.navigation.as_ref().unwrap();
            assert_eq!(navigation.field.as_deref(), Some(part.field.as_str()));
            assert_eq!(navigation.owners, part.owners);
            let detail = fixture
                .worker
                .record_detail_at(atlas_app_model::RecordDetailRequest {
                    include_character_sheet: false,
                    include_similarity_family: false,
                    include_build_choices: false,
                    include_section_rendering: false,
                    expected_artifact_generation: None,
                    spell_rank: None,
                    record_key: navigation.record_key.clone(),
                    owners: navigation.owners.clone(),
                    fields: vec![part.field.clone()],
                    passage: navigation.passage.clone(),
                    source_fingerprint: navigation.source_fingerprint.clone(),
                })
                .unwrap();
            assert_eq!(detail.artifact_generation, inventory.artifact_generation);
            assert_eq!(&detail.selected, navigation);
        }
        let mut stale = request;
        stale.expected_artifact_generation = Some("stale-source-generation".into());
        assert_eq!(
            fixture
                .worker
                .similarity_parts(stale, &execution)
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }
}

#[test]
fn similar_record_responses_acknowledge_scoring_and_mapping_recipes() {
    let (fixture, _) = fixture(true);
    let execution = crate::ReadExecutionContext::uncancellable();
    {
        for options in [
            atlas_domain::SimilarityOptions::Baseline {},
            atlas_domain::SimilarityOptions::default(),
        ] {
            let criteria = SearchCriteria::SimilarRecords {
                search_content: None,
                source_sections: None,
                seed_record_key: "items:0000000000000000".into(),
                embedded_path: vec![],
                source_fingerprint: None,
                filter: None,
                similarity: Some(options.clone()),
            };
            let page = fixture
                .worker
                .search_page(request(criteria, 1), &execution)
                .unwrap();
            let value = serde_json::to_value(&page).unwrap();
            assert_eq!(
                value["similarity"]["role_recipe"],
                atlas_domain::SIMILARITY_ROLE_RECIPE
            );
            assert_eq!(
                value["similarity"]["options"],
                serde_json::to_value(&options).unwrap()
            );
            assert_eq!(
                value["similarity"]["recipe"],
                if matches!(options, atlas_domain::SimilarityOptions::Baseline {}) {
                    "current-baseline/v1"
                } else {
                    atlas_domain::SIMILARITY_COMPONENT_RECIPE
                }
            );
            if !matches!(options, atlas_domain::SimilarityOptions::Baseline {}) {
                let config = page.similarity.as_ref().unwrap();
                assert_eq!(
                    config.source_sections,
                    Some(atlas_domain::SimilaritySourceSections::All)
                );
                assert!(config.candidate_identity);
                assert_eq!(config.resolved_selectors.len(), 2);
                assert_eq!(
                    config
                        .resolved_selectors
                        .iter()
                        .filter(|selector| selector.0.starts_with("identity:"))
                        .count(),
                    1
                );
            }
        }
    }
}

#[test]
fn connected_picker_uses_complete_static_scope_and_its_own_filters_before_paging() {
    let executor = RetrievalExecutor::from_test_fixture_factory(2, 16, || {
        let mut records = (0..125).map(|i| record("items", "Item", json!({"_id":format!("{i:016}"), "name":format!("Parent {i:03}"), "type":"effect", "system":{"description":{"value":format!("<p>@UUID[Compendium.pf2e.items.Item.target0000000000] {}</p>", if i == 124 { "@UUID[Compendium.pf2e.items.Item.target0000000001]" } else { "" })}}}))).collect::<Vec<_>>();
        records.extend([
            record(
                "items",
                "Item",
                json!({"_id":"target0000000000", "name":"Common target", "type":"effect"}),
            ),
            record(
                "items",
                "Item",
                json!({"_id":"target0000000001", "name":"Last target", "type":"weapon"}),
            ),
            record(
                "items",
                "Item",
                json!({"_id":"unlinked00000000", "name":"Unlinked target", "type":"weapon"}),
            ),
        ]);
        Ok(prepare_input_fixture(input(records, false))?)
    });
    let worker = fixture_worker_with_executor(executor).worker;
    let execution = crate::ReadExecutionContext::uncancellable();
    let parent = request(
        SearchCriteria::TextSearch {
            lexical: None,
            query: "Parent".into(),
            filter: None,
            mode: RetrievalModeView::Lexical,
            search_content: None,
        },
        2,
    );
    let mut picker = request(SearchCriteria::ListRecords { filter: None }, 1);
    picker.page.size = 100;
    picker.connection_scope = Some(atlas_app_model::SearchConnectionScope {
        parent: static_parent(parent),
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        include_contents: false,
    });
    let found = worker.search_page(picker.clone(), &execution).unwrap();
    assert_eq!(found.page.total, 2);
    assert_eq!(
        found
            .rows
            .iter()
            .map(|row| row.record.title.as_str())
            .collect::<Vec<_>>(),
        ["Common target", "Last target"]
    );
    worker
        .with_write(|write| {
            Ok(write
                .local_state()?
                .saved_lists()
                .import(atlas_local_state::ImportSavedList {
                    slug: "connected-parent".into(),
                    name: "Connected parent".into(),
                    description: None,
                    items: vec![atlas_local_state::ImportSavedListItem {
                        record_key: "items:0000000000000000".into(),
                        note: None,
                        record_title_snapshot: "Parent 000".into(),
                        record_kind_snapshot: None,
                    }],
                    tags: vec![],
                    replace: false,
                })?)
        })
        .unwrap();
    let mut in_list = picker.clone();
    in_list.connection_scope.as_mut().unwrap().parent.list_ref = Some("connected-parent".into());
    let scoped = worker.search_page(in_list, &execution).unwrap();
    assert_eq!(scoped.page.total, 1);
    assert_eq!(scoped.rows[0].record.title, "Common target");
    let mut too_deep = picker.clone();
    for _ in 0..4 {
        let scope = too_deep.connection_scope.as_mut().unwrap();
        let parent = (*scope.parent).clone();
        scope.parent.connection_scope = Some(Box::new(atlas_app_model::SearchConnectionScope {
            parent: Box::new(parent),
            direction: atlas_domain::QueryRelationshipDirection::Incoming,
            include_contents: true,
        }));
    }
    assert_eq!(
        worker
            .search_page(too_deep, &execution)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
    picker.criteria = SearchCriteria::TextSearch {
        lexical: None,
        query: "target".into(),
        filter: Some(
            serde_json::from_value(
                json!({"kind":"compare", "field":"kind", "op":"eq", "value":"all_equipment"}),
            )
            .unwrap(),
        ),
        mode: RetrievalModeView::Lexical,
        search_content: None,
    };
    let narrowed = worker.search_page(picker.clone(), &execution).unwrap();
    assert_eq!(narrowed.page.total, 1);
    assert_eq!(narrowed.rows[0].record.title, "Last target");
    picker.connection_scope.as_mut().unwrap().parent.filter =
        Some(atlas_domain::QueryPredicate::boolean(false));
    assert_eq!(
        worker
            .search_page(picker.clone(), &execution)
            .unwrap()
            .page
            .total,
        0
    );
    picker
        .connection_scope
        .as_mut()
        .unwrap()
        .parent
        .expected_artifact_generation = Some("stale".into());
    assert_eq!(
        worker
            .search_page(picker, &execution)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::ArtifactGenerationChanged
    );
}

#[test]
fn link_edit_self_exclusion_and_counts_use_the_same_static_connected_scope() {
    use atlas_app_model::{ConnectionScopeView, FilterDiscoveryContext};
    let executor = RetrievalExecutor::from_test_fixture_factory(2, 16, || {
        Ok(prepare_input_fixture(input(
            vec![
                record(
                    "items",
                    "Item",
                    json!({"_id":"stunned000000000", "name":"Stunned", "type":"effect"}),
                ),
                record(
                    "items",
                    "Item",
                    json!({"_id":"fear000000000000", "name":"Frightened", "type":"effect"}),
                ),
                record(
                    "items",
                    "Item",
                    json!({"_id":"unlinked00000000", "name":"Unlinked", "type":"effect"}),
                ),
                record(
                    "actors",
                    "Actor",
                    json!({"_id":"parent0000000000", "name":"Level five", "type":"npc", "system":{"details":{"level":{"value":5}}, "description":{"value":""}, "traits":{"value":[]}}, "items":[{"_id":"action0000000000", "name":"Inflict", "type":"action", "system":{"description":{"value":"<p>@UUID[Compendium.pf2e.items.Item.stunned000000000] @UUID[Compendium.pf2e.items.Item.fear000000000000]</p>"}}}]}),
                ),
            ],
            false,
        ))?)
    });
    let worker = fixture_worker_with_executor(executor).worker;
    let execution = crate::ReadExecutionContext::uncancellable();
    let base: atlas_domain::QueryPredicate = serde_json::from_value(json!({"kind":"all_of", "children":[{"kind":"compare", "field":"kind", "op":"eq", "value":"creature"}, {"kind":"compare", "field":"level", "op":"eq", "value":5}]})).unwrap();
    let link: atlas_domain::QueryPredicate = serde_json::from_value(json!({"kind":"relationship", "clause_id":"editing", "relationship":{"direction":"incoming", "include_contents":true, "selection":{"record_key":"items:fear000000000000", "embedded_path":[], "field":null, "passage":null, "source_fingerprint":null}}})).unwrap();
    let full = atlas_domain::QueryPredicate::new(atlas_domain::QueryExpression::AllOf {
        children: vec![base.clone(), link.clone()],
    });
    let mut picker = request(SearchCriteria::ListRecords { filter: None }, 1);
    picker.page.size = 100;
    let mut parent = static_parent(request(
        SearchCriteria::ListRecords { filter: Some(full) },
        1,
    ));
    parent.exclude_clause_id = Some("editing".into());
    picker.connection_scope = Some(atlas_app_model::SearchConnectionScope {
        parent,
        direction: atlas_domain::QueryRelationshipDirection::Incoming,
        include_contents: true,
    });
    let page = worker.search_page(picker.clone(), &execution).unwrap();
    assert_eq!(page.connection_scope, Some(ConnectionScopeView::Connected));
    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.record.title.as_str())
            .collect::<Vec<_>>(),
        ["Frightened", "Stunned"]
    );
    let counts = worker
        .discover_filter_counts(
            atlas_app_model::DiscoverFilterCountsRequest {
                context: FilterDiscoveryContext::Filtered {
                    connection_scope: picker.connection_scope.clone(),
                    filter: None,
                    text: None,
                    search_profile: None,
                    expected_artifact_generation: Some(page.artifact_generation),
                    search_content: None,
                },
                field_id: "source.type".into(),
                clause_id: None,
                values: vec![atlas_domain::QueryLiteral::String("effect".into())],
            },
            &execution,
        )
        .unwrap();
    let atlas_domain::QueryFacetOutcome::Available { value } = counts.counts else {
        panic!("connected counts available")
    };
    assert_eq!(value.options[0].distinct_roots, 2);
    picker.connection_scope.as_mut().unwrap().parent.filter = Some(
        atlas_domain::QueryPredicate::new(atlas_domain::QueryExpression::AnyOf {
            children: vec![base, link],
        }),
    );
    let page = worker.search_page(picker.clone(), &execution).unwrap();
    assert_eq!(page.page.total, 4);
    assert_eq!(
        page.connection_scope,
        Some(ConnectionScopeView::AllEntries {
            reason: atlas_app_model::ConnectionScopeUnavailableReason::NonConjunctiveContext
        })
    );
    picker.connection_scope.as_mut().unwrap().parent.incomplete = true;
    assert_eq!(
        worker
            .search_page(picker, &execution)
            .unwrap()
            .connection_scope,
        Some(ConnectionScopeView::AllEntries {
            reason: atlas_app_model::ConnectionScopeUnavailableReason::IncompleteDraft
        })
    );
}

#[test]
fn malformed_link_discovery_targets_and_stale_parents_fail_before_inference() {
    let fixture = fixture(false).0;
    let execution = crate::ReadExecutionContext::uncancellable();
    let ordinary: atlas_domain::QueryPredicate = serde_json::from_value(json!({"kind":"compare", "clause_id":"wrong", "field":"kind", "op":"eq", "value":"all_equipment"})).unwrap();
    for filter in [
        ordinary.clone(),
        atlas_domain::QueryPredicate::new(atlas_domain::QueryExpression::AnyOf {
            children: vec![ordinary, atlas_domain::QueryPredicate::boolean(true)],
        }),
    ] {
        let mut search = request(
            SearchCriteria::TextSearch {
                lexical: None,
                query: "needs inference".into(),
                filter: None,
                mode: RetrievalModeView::Semantic,
                search_content: None,
            },
            1,
        );
        let mut parent = static_parent(request(
            SearchCriteria::ListRecords {
                filter: Some(filter),
            },
            1,
        ));
        parent.exclude_clause_id = Some("wrong".into());
        search.connection_scope = Some(atlas_app_model::SearchConnectionScope {
            parent,
            direction: atlas_domain::QueryRelationshipDirection::Incoming,
            include_contents: true,
        });
        let error = fixture
            .worker
            .search_page(search.clone(), &execution)
            .unwrap_err()
            .into_app_error();
        assert_eq!(error.code, AppErrorCode::InvalidRequest);
        assert!(error.message.contains("root relationship"));
        search
            .connection_scope
            .as_mut()
            .unwrap()
            .parent
            .expected_artifact_generation = Some("stale".into());
        assert_eq!(
            fixture
                .worker
                .search_page(search, &execution)
                .unwrap_err()
                .into_app_error()
                .code,
            AppErrorCode::ArtifactGenerationChanged
        );
    }
}

#[test]
fn standalone_journal_results_are_ordered_before_paging_without_repeating_the_title_match() {
    use atlas_domain::{ResultSort, SearchResultDetail, SortDirection, SortField};

    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        8,
        || {
            Ok(prepare_source_fixture(
                vec![
                    record(
                        "journals",
                        "JournalEntry",
                        json!({
                            "_id":"vx5FGEG34AxI2dow","name":"Archetypes","pages":[
                                {"_id":"HZHzpATOyhTjUDrR","name":"Alter Ego","type":"text",
                                    "text":{"format":1,"content":"<p>Quiet infiltration.</p>"}},
                                {"_id":"DAVBjDSysgXgtVQu","name":"Alter Ego","type":"text",
                                    "text":{"format":1,"content":"<p>A separate selection.</p>"}}
                            ]
                        }),
                    ),
                    record(
                        "feats-srd",
                        "Item",
                        json!({
                            "_id":"aaaaaaaaaaaaaaaa","name":"Alter Ego","type":"feat","system":{"level":{"value":9}}
                        }),
                    ),
                    record(
                        "feats-srd",
                        "Item",
                        json!({
                            "_id":"bbbbbbbbbbbbbbbb","name":"Alter Ego Dedication","type":"feat",
                            "system":{"level":{"value":2}}
                        }),
                    ),
                ],
                false,
            )?)
        },
    ));
    let execution = crate::ReadExecutionContext::uncancellable();
    let mut req = request(
        SearchCriteria::TextSearch {
            lexical: None,
            query: "\"alter ego\"".into(),
            filter: None,
            mode: RetrievalModeView::Lexical,
            search_content: None,
        },
        1,
    );
    req.result_detail = SearchResultDetail::Records;
    let default = fixture.worker.search_page(req.clone(), &execution).unwrap();
    assert_eq!(default.page.total, 3);
    assert!(default.rows.iter().all(|row| row.journal_page.is_none()));

    req.include_journal_pages = Some(true);
    let first = fixture.worker.search_page(req.clone(), &execution).unwrap();
    assert_eq!(first.page.total, 4);
    assert_eq!(
        first.rows[0].record.record_key,
        "feats-srd:aaaaaaaaaaaaaaaa"
    );
    assert!(first.rows[0].journal_page.is_none());
    let mut owners = Vec::new();
    for number in [2, 3] {
        req.page.number = number;
        let page = fixture.worker.search_page(req.clone(), &execution).unwrap();
        let hit = page.rows[0].journal_page.as_ref().unwrap();
        assert_eq!(hit.navigation.record_key, "journals:vx5FGEG34AxI2dow");
        owners.push(hit.navigation.owners.clone());
    }
    assert_ne!(owners[0], owners[1]);

    req.page = SearchPageRequest {
        number: 1,
        size: 10,
    };
    for sort in [
        ResultSort::attribute(SortField::Name, SortDirection::Desc),
        ResultSort::attribute(SortField::Level, SortDirection::Asc),
        ResultSort::Random { seed: 42 },
    ] {
        req.sort = Some(sort.clone());
        let page = fixture.worker.search_page(req.clone(), &execution).unwrap();
        assert_eq!(page.sort, sort);
        assert_eq!(page.page.total, 4);
        if matches!(sort, ResultSort::Attributes { .. }) {
            assert_eq!(page.rows[0].record.record_key, "feats-srd:bbbbbbbbbbbbbbbb");
        }
        assert_eq!(
            page.rows
                .iter()
                .filter(|row| row.journal_page.is_some())
                .count(),
            2
        );
        assert_eq!(
            fixture
                .worker
                .search_page(req.clone(), &execution)
                .unwrap()
                .rows,
            page.rows
        );
    }
}

#[test]
fn journal_only_pages_require_explicit_positive_kind_scope_and_respect_search_content() {
    let fixture =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 8, || {
            Ok(prepare_source_fixture(
                vec![record(
                    "journals",
                    "JournalEntry",
                    json!({
                        "_id":"kzxu2dI7tFxv6Ix6","name":"Classes","pages":[
                            {"_id":"HZbrRRVzW7w17L2W","name":"Fighter","type":"text",
                                "text":{"format":1,"content":"<p>Useful details.</p>"}}
                        ]
                    }),
                )],
                false,
            )?)
        }));
    let execution = crate::ReadExecutionContext::uncancellable();
    let journal =
        json!({"kind":"compare","clause_id":"journal","field":"kind","op":"eq","value":"journal"});
    let journal_pack = json!({"kind":"compare","clause_id":"journal","field":"kind","op":"eq","value":"journal_pack/journals"});
    let mixed = json!({"kind":"all_of","children":[
        {"kind":"in","clause_id":"mixed","field":"kind","values":["journal","spell"]},
        {"kind":"compare","clause_id":"exclude","field":"kind","op":"neq","value":"spell"}
    ]});
    for (filter, search_content, expected) in [
        (None, None, false),
        (Some(journal.clone()), None, true),
        (Some(journal_pack), None, true),
        (Some(mixed), None, false),
        (
            Some(journal.clone()),
            Some(atlas_domain::SearchContentScope::Core),
            false,
        ),
    ] {
        let mut req = request(
            SearchCriteria::TextSearch {
                lexical: None,
                query: "Fighter".into(),
                filter: filter.map(|value| serde_json::from_value(value).unwrap()),
                mode: RetrievalModeView::Lexical,
                search_content,
            },
            1,
        );
        req.include_journal_pages = Some(true);
        let result = fixture.worker.search_page(req, &execution).unwrap();
        assert_eq!(
            result.rows.iter().any(|row| row.journal_page.is_some()),
            expected
        );
    }

    #[cfg(feature = "search-recovery")]
    for (scope, expected) in [
        (
            atlas_domain::SearchContentScope::All,
            Some(atlas_app_model::SearchRecoveryAction::Spelling {
                queries: vec!["fighter".into()],
            }),
        ),
        (atlas_domain::SearchContentScope::Core, None),
    ] {
        let generation = fixture
            .worker
            .search_page(
                request(
                    SearchCriteria::TextSearch {
                        lexical: None,
                        query: "Fighter".into(),
                        mode: RetrievalModeView::Lexical,
                        filter: None,
                        search_content: Some(scope),
                    },
                    1,
                ),
                &execution,
            )
            .unwrap()
            .artifact_generation;
        let result = fixture
            .worker
            .search_recovery(
                atlas_app_model::SearchRecoveryRequest {
                    query: "fighhter".into(),
                    filter: Some(serde_json::from_value(journal.clone()).unwrap()),
                    mode: RetrievalModeView::Lexical,
                    search_content: scope,
                    include_journal_pages: true,
                    expected_artifact_generation: generation,
                },
                &execution,
            )
            .unwrap();
        assert_eq!(result.action, expected, "{scope:?}");
    }
}

#[test]
fn promoted_page_is_removed_before_counting_other_exact_links_on_its_journal() {
    let fixture =
        fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(1, 8, || {
            let pages = [
                "HZHzpATOyhTjUDrR",
                "aaaaaaaaaaaaaaaa",
                "bbbbbbbbbbbbbbbb",
                "cccccccccccccccc",
                "dddddddddddddddd",
                "eeeeeeeeeeeeeeee",
            ]
            .map(|id| {
                json!({"_id":id,"name":"Alter Ego","type":"text",
                    "text":{"format":1,"content":"<p>Useful mechanics.</p>"}})
            });
            Ok(prepare_source_fixture(
                vec![record(
                    "journals",
                    "JournalEntry",
                    json!({
                        "_id":"vx5FGEG34AxI2dow","name":"Archetypes","pages":pages
                    }),
                )],
                false,
            )?)
        }));
    let execution = crate::ReadExecutionContext::uncancellable();
    let mut req = request(
        SearchCriteria::TextSearch {
            lexical: None,
            query: "Alter Ego".into(),
            filter: None,
            mode: RetrievalModeView::Lexical,
            search_content: None,
        },
        2,
    );
    req.include_journal_pages = Some(true);
    req.result_detail = atlas_app_model::SearchResultDetail::Records;
    let results = fixture.worker.search_page(req, &execution).unwrap();
    assert_eq!(results.page.total, 2);
    let parent = &results.rows[0];
    assert!(parent.journal_page.is_none());
    let links = parent.exact_journal_pages.as_ref().unwrap();
    assert_eq!((links.pages.len(), links.additional_count), (3, 2));
    for link in &links.pages {
        assert_ne!(
            link.navigation.owners[0].identity,
            atlas_domain::OwnedContentIdentity::Stable("HZHzpATOyhTjUDrR".into())
        );
    }
}

#[test]
fn proficiency_search_filters_without_adding_result_explanations() {
    let executor = RetrievalExecutor::from_test_fixture_factory(1, 16, || {
        let mut fixture = input(
            vec![record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"RankChoice000001","type":"feat","name":"A measured choice",
                    "system":{"category":"ancestry","level":{"value":1},"rules":[
                        {"key":"ChoiceSet","flag":"choice","choices":[
                            {"label":"Perception","value":"system.perception.rank"},
                            {"label":"Reflex","value":"system.saves.reflex.rank"}]},
                        {"key":"ActiveEffectLike","mode":"upgrade","path":"{item|flags.system.rulesSelections.choice}",
                        "value":"ternary(gte(@actor.level,17),3,2)"}
                    ]}
                }),
            )],
            false,
        );
        fixture.context.reference_preparation = Some(crate::progression::graph_preparation());
        fixture.records[0].preparation_context_hash = fixture.context.preparation_sha256().unwrap();
        Ok(prepare_input_fixture(fixture)?)
    });
    let f = fixture_worker_with_executor(executor);
    let execution = crate::ReadExecutionContext::uncancellable();
    let matches = |subject: &str, rank: &str| {
        json!({
            "kind":"exists","collection":"proficiency_grants","scope_id":subject,
            "predicate":{"kind":"all_of","children":[
                {"kind":"compare","field":"subject","op":"eq","value":subject},
                {"kind":"compare","field":"rank","op":"eq","value":rank}
            ]}
        })
    };
    let filter = serde_json::from_value(json!({
        "kind":"any_of","children":[matches("perception","master"),{
            "kind":"all_of","children":[matches("reflex","expert"),
                {"kind":"compare","field":"level","op":"gte","value":15}]
        }]
    }))
    .unwrap();
    let criteria = request(
        SearchCriteria::ListRecords {
            filter: Some(filter),
        },
        1,
    );
    let page = f.worker.search_page(criteria, &execution).unwrap();
    assert_eq!(page.rows.len(), 1);
    assert!(page.rows[0].matches.is_empty());
    assert!(page.rows[0].relationship_evidence.is_empty());
    assert!(page.rows[0].progression_matches.is_none());

    let unmatched = request(
        SearchCriteria::ListRecords {
            filter: Some(serde_json::from_value(matches("perception", "legendary")).unwrap()),
        },
        1,
    );
    assert_eq!(
        f.worker
            .search_page(unmatched, &execution)
            .unwrap()
            .page
            .total,
        0
    );
}
