use super::*;
use atlas_domain::{ProgressionDepth, ProgressionLinkType, QueryExpression, QueryPredicate};
use atlas_record::progression::{
    access::{FeatAccess, JournalEvidence},
    class_sources::CLASSES,
};
use atlas_search::{
    ListRecordsRequest, ProgressionPathRoute, SearchPage,
    test_support::{FixtureArtifact, input, open_input_fixture, prepare_input_fixture, record},
};
use serde_json::{Value, json};

const MEMBER: &str = "feats-srd:memberFeat000001";
const ABOVE_CAP: &str = "feats-srd:memberFeat000002";
const MISSING_LEVEL: &str = "feats-srd:memberFeat000003";
const FRACTIONAL: &str = "feats-srd:memberFeat000004";
const DEDICATION: &str = "feats-srd:dedication000001";
const MUSE: &str = "classfeatures:MaestroOpt000001";
const OTHER_SELECTOR: &str = "other-feats:selector00000099";

fn key(value: &str) -> RecordKey {
    value.parse().unwrap()
}

fn selector(index: usize) -> RecordKey {
    key(&format!("feats-srd:selector{index:08}"))
}

fn multiclass(owner: RecordKey, class: &RecordKey, maximum: Option<u8>) -> FeatAccess {
    FeatAccess {
        source: SourceContentLocator {
            record: owner,
            owners: vec![],
            field: "/system/description/value".into(),
        },
        target: class.clone(),
        mechanism: AccessMechanism::MulticlassPool {
            dedication: key(DEDICATION),
            selector_level: 8,
            maximum_feat_level: maximum,
            excluded_traits: vec![],
            effective_level: None,
            repeatable: true,
            option_tag: None,
            notes: vec![],
        },
    }
}

fn reverse_provider_fixture(
    extra_offers: Vec<FeatAccess>,
) -> (AtlasRetrievalService, FixtureArtifact, Vec<FeatAccess>) {
    let bard = CLASSES.iter().find(|class| class.slug == "bard").unwrap();
    let class_key = key(&format!("classes:{}", bard.id));
    let mut class = record(
        "classes",
        "Item",
        json!({"_id": bard.id, "type": "class", "name": "Bard", "system": {}}),
    );
    class.content_hash = bard.sha256.into();
    let feat = |id: RecordKey,
                name: &str,
                level: Value,
                category: &str,
                traits: Value,
                prerequisites: Value,
                rules: Value| {
        record(
            id.pack().as_str(),
            "Item",
            json!({
                "_id": id.id().as_str(), "type": "feat", "name": name, "system": {
                    "level": {"value": level}, "category": category,
                    "traits": {"value": traits},
                    "description": {"value": "<p>Fixture access.</p>"},
                    "prerequisites": {"value": prerequisites}, "rules": rules
                }
            }),
        )
    };
    let mut records = vec![
        class,
        record(
            "classfeatures",
            "Item",
            json!({"_id": key(MUSE).id().as_str(), "type": "feat", "name": "Maestro", "system": {
                "category": "classfeature", "traits": {"value": ["bard"], "otherTags": ["bard-muse"]}
            }}),
        ),
        feat(
            key(DEDICATION),
            "Fixture Dedication",
            json!(2),
            "class",
            json!(["archetype", "dedication"]),
            json!([]),
            json!([{"key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.memberFeat000001"}]),
        ),
        feat(
            key(OTHER_SELECTOR),
            "Different game system",
            json!(8),
            "class",
            json!(["archetype"]),
            json!([]),
            json!([]),
        ),
    ];
    for (id, level, requirements) in [
        (MEMBER, json!(4), json!([{"value": "maestro muse"}])),
        (ABOVE_CAP, json!(6), json!([])),
        (MISSING_LEVEL, Value::Null, json!([])),
        (FRACTIONAL, json!(2.5), json!([])),
    ] {
        records.push(feat(
            key(id),
            id,
            level,
            "class",
            if id == MEMBER {
                json!(["bard", "flourish"])
            } else {
                json!(["bard"])
            },
            requirements,
            json!([]),
        ));
    }
    for index in 0..15 {
        records.push(feat(
            selector(index),
            &format!("Selector {index}"),
            json!(8),
            "class",
            json!(["archetype"]),
            if index == 0 {
                json!([{"value":"a familiar"}])
            } else {
                json!([])
            },
            json!([]),
        ));
    }
    let mut input = input(records, false);
    let mut preparation = super::super::graph_preparation();
    preparation
        .pack_systems
        .insert("other-feats".into(), Some("sf2e".into()));
    input.context.reference_preparation = Some(preparation);
    let hash = input.context.preparation_sha256().unwrap();
    for record in &mut input.records {
        record.preparation_context_hash.clone_from(&hash);
    }
    let (read, fixture) = open_input_fixture(input).unwrap();
    drop(read);

    // Supply prepared offer rows at the reader boundary. Source interpretation
    // and publication validation have their own fixtures.
    let mut offers = (0..14)
        .map(|index| multiclass(selector(index), &class_key, (index != 13).then_some(4)))
        .collect::<Vec<_>>();
    let AccessMechanism::MulticlassPool {
        option_tag,
        effective_level,
        ..
    } = &mut offers[13].mechanism
    else {
        unreachable!();
    };
    *option_tag = Some(atlas_domain::SelectedClassOption::BardMuse);
    *effective_level = Some(atlas_domain::PrerequisiteLevel::HalfCharacterLevel {
        authored_text: "For prerequisites, your bard level is half your character level.".into(),
    });
    let mut alternate = offers[10].clone();
    alternate.source.field = "/system/rules/1/choices/filter".into();
    offers.extend([
        alternate,
        multiclass(selector(14), &class_key, Some(1)),
        multiclass(key(MEMBER), &class_key, Some(4)),
        multiclass(key(OTHER_SELECTOR), &class_key, Some(4)),
        FeatAccess {
            source: SourceContentLocator {
                record: key(MUSE),
                owners: vec![],
                field: "/system/rules/0/choices/filter".into(),
            },
            target: key(MEMBER),
            mechanism: AccessMechanism::ClassOption { level: 1 },
        },
    ]);
    offers.extend(extra_offers);
    let workspace = atlas_runtime::Workspace::at(fixture.path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    for (ordinal, offer) in offers.iter().enumerate() {
        write.connection().execute(
            "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,ordinal,mechanism_json)
             SELECT 'feat_access',s.record_id,s.record_id,t.record_id,?3,?4,?5
             FROM records s CROSS JOIN records t WHERE s.key=?1 AND t.key=?2",
            [
                offer.source.record.to_string(),
                offer.target.to_string(),
                offer.source.field.clone(),
                ordinal.to_string(),
                serde_json::to_string(&offer.mechanism).unwrap(),
            ],
        ).unwrap();
    }
    write.commit().unwrap();
    let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(fixture.path()),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let reader = AtlasRetrievalService::from_index(
        runtime.open_index().unwrap(),
        atlas_domain::SearchProfileId::new("bge-base"),
        None,
    )
    .unwrap();
    (reader, fixture, offers)
}

#[test]
fn advertised_multiclass_pool_agrees_with_initial_pool_read() {
    let (reader, _fixture, _) = reverse_provider_fixture(Vec::new());
    for (index, advertised) in [(0, true), (10, false), (14, false)] {
        let owner = selector(index);
        let summary = reader
            .get_records(GetRecordsRequest {
                record_keys: std::slice::from_ref(&owner),
            })
            .unwrap()
            .records
            .pop()
            .unwrap();
        assert_eq!(
            pools(&reader, &summary, Default::default())
                .unwrap()
                .iter()
                .any(|pool| pool.kind == Pool::MulticlassFeats),
            advertised,
            "pool advertisement for selector {index}"
        );
        let first = from_pool(
            &mut Projection::new(&reader, true, Default::default()),
            &summary,
            Pool::MulticlassFeats,
            0,
            PAGE_SIZE,
        );
        if advertised {
            let first = first.unwrap();
            assert_eq!(first.entries.len(), 1);
            assert_eq!(first.entries[0].navigation.record_key, MEMBER);
            let exhausted = from_pool(
                &mut Projection::new(&reader, true, Default::default()),
                &summary,
                Pool::MulticlassFeats,
                PAGE_SIZE,
                PAGE_SIZE,
            )
            .unwrap();
            assert!(exhausted.entries.is_empty());
            assert_eq!(exhausted.next_offset, None);
        } else {
            assert!(first.is_err(), "pool was available for selector {index}");
        }
    }
}

#[test]
fn reverse_provider_rows_keep_ids_and_enrich_only_the_selected_page() {
    let (reader, _fixture, _) = reverse_provider_fixture(Vec::new());
    let member = key(MEMBER);
    let summary = reader
        .get_records(GetRecordsRequest {
            record_keys: std::slice::from_ref(&member),
        })
        .unwrap()
        .records
        .pop()
        .unwrap();
    let first = reverse(
        &mut Projection::new(&reader, true, Default::default()),
        &summary,
        0,
        PAGE_SIZE,
    )
    .unwrap();
    assert_eq!(first.next_offset, Some(PAGE_SIZE));
    assert_eq!(first.entries.len(), PAGE_SIZE);
    assert_eq!(
        first.entries[..3]
            .iter()
            .map(|entry| (entry.routes[0].label.as_str(), entry.routes[0].level()))
            .collect::<Vec<_>>(),
        [
            ("Class choice", Some(1)),
            ("Granted by dedication", Some(2)),
            ("Class feat", Some(4)),
        ],
    );
    assert_eq!(
        reader.read_metrics().source_body_decodes,
        0,
        "checked fixed grant"
    );
    let levels = first.entries[..3]
        .iter()
        .map(|entry| {
            let route = &entry.routes[0];
            (route.route_level, route.distinct_printed_level())
        })
        .collect::<Vec<_>>();
    assert_eq!(
        levels,
        [
            (Some(Level::Offered { level: 1 }), Some(4)),
            (Some(Level::Granted { level: 2 }), Some(4)),
            (Some(Level::Printed {}), None),
        ],
    );
    let second = reverse(
        &mut Projection::new(&reader, true, Default::default()),
        &summary,
        PAGE_SIZE,
        PAGE_SIZE,
    )
    .unwrap();
    assert_eq!(second.next_offset, None);
    assert_eq!(
        reader.read_metrics().source_body_decodes,
        0,
        "typed muse context needs no source reload"
    );

    let multiclass = first
        .entries
        .iter()
        .skip(3)
        .chain(&second.entries)
        .collect::<Vec<_>>();
    let ids = multiclass
        .iter()
        .map(|entry| &entry.id)
        .collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), 15);
    assert!(
        multiclass
            .windows(2)
            .all(|pair| pair[0].navigation.record_key <= pair[1].navigation.record_key)
    );
    assert!(
        multiclass
            .iter()
            .all(|entry| entry.id.starts_with("selector:") && !entry.id.contains('{'))
    );
    for entry in &multiclass {
        let [route] = entry.routes.as_slice() else {
            panic!("expected one route per selector")
        };
        assert_eq!(route.route_level, None);
        assert_eq!(route.level(), None);
        assert_eq!(route.printed_level, Some(4));
        assert_eq!(route.mechanism.selector().unwrap().selector_level, 8);
        assert_eq!(entry.context[0].role.as_deref(), Some("Dedication"));
        assert_eq!(entry.context[0].navigation.record_key, DEDICATION);
    }
    let muse = multiclass.last().unwrap();
    assert_eq!(muse.context[1].role.as_deref(), Some("Muse choice"));
    assert_eq!(muse.context[1].navigation.record_key, MUSE);
}

#[test]
fn full_access_matches_the_displayed_record_and_preserves_route_answers() {
    let (reader, _fixture, _) = reverse_provider_fixture(Vec::new());
    let summary = |name| {
        reader
            .get_records(GetRecordsRequest {
                record_keys: &[key(name)],
            })
            .unwrap()
            .records
            .pop()
            .unwrap()
    };
    let member = summary(MEMBER);
    for offset in [0, PAGE_SIZE] {
        let mut compact = Projection::new(&reader, false, Default::default());
        let mut full = Projection::new(&reader, true, Default::default());
        let page = reverse(&mut compact, &member, offset, PAGE_SIZE).unwrap();
        let mut detailed = reverse(&mut full, &member, offset, PAGE_SIZE).unwrap();
        let mut browser = Projection::new(
            &reader,
            false,
            super::super::PageOptions {
                omit_companion_acquisition: true,
                ..Default::default()
            },
        );
        assert_eq!(
            reverse(&mut browser, &member, offset, PAGE_SIZE).unwrap(),
            page
        );
        assert!(browser.capabilities.is_none());
        assert_eq!(compact.capabilities, full.capabilities);
        assert_eq!(
            compact
                .capabilities
                .as_ref()
                .unwrap()
                .contains(&CompanionCapability::Familiar),
            offset == 0
        );
        for entry in &mut detailed.entries {
            let ProgressionRequirementCoverage::Included {
                tree,
                witnesses,
                condensable_match,
            } = std::mem::replace(
                &mut entry.requirements,
                ProgressionRequirementCoverage::Omitted,
            )
            else {
                panic!("expected the provider's ordinary requirements")
            };
            assert!(witnesses.is_empty() && condensable_match.is_none());
            if entry.navigation.record_key == selector(0).to_string() {
                assert_eq!(tree[0].label, "a familiar");
            } else {
                assert!(
                    tree.is_empty(),
                    "the recipient's requirements leaked onto a provider"
                );
            }
        }
        assert_eq!(page, detailed);
    }
    let muse = summary(MUSE);
    let read = |full| {
        from_pool(
            &mut Projection::new(&reader, full, Default::default()),
            &muse,
            Pool::ClassChoices,
            0,
            PAGE_SIZE,
        )
        .unwrap()
    };
    let compact = read(false);
    let mut full = read(true);
    let row = &mut full.entries[0];
    let ProgressionRequirementCoverage::Included {
        tree,
        witnesses,
        condensable_match,
    } = std::mem::replace(
        &mut row.requirements,
        ProgressionRequirementCoverage::Omitted,
    )
    else {
        panic!("expected full class-choice evidence")
    };
    assert_eq!(witnesses.len(), 1);
    assert_eq!(witnesses[0].path, tree[0].path);
    assert!(witnesses[0].retain_requirement && condensable_match.is_none());
    assert_eq!(tree[0].navigation.as_ref().unwrap().record_key, MUSE);
    assert_eq!(compact, full);
}

#[test]
fn reverse_multiclass_eligibility_matches_graph_and_relationship_search() {
    let (reader, _fixture, _) = reverse_provider_fixture(Vec::new());
    let expected = [
        (MEMBER, 15),
        (ABOVE_CAP, 1),
        (MISSING_LEVEL, 1),
        (FRACTIONAL, 1),
    ];
    for (id, matches) in expected {
        let member = key(id);
        let providers = reader.class_feat_providers(&member).unwrap();
        assert_eq!(providers.native_classes.len(), 1);
        assert_eq!(providers.multiclass.len(), matches);
        let graph = reader
            .read_progression_paths(
                &member,
                SourceRelationshipDirection::Incoming,
                (0, 32),
                false,
                None,
            )
            .unwrap();
        let graph_routes = graph
            .entries
            .iter()
            .flat_map(|neighbor| &neighbor.routes)
            .filter(|route| {
                matches!(
                    route,
                    ProgressionPathRoute::Access {
                        kind: ProgressionAccessKind::MulticlassFeat,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(graph_routes, matches);
    }
    for (selector, expected) in [
        (selector(0), vec![MEMBER]),
        (
            selector(13),
            vec![MEMBER, ABOVE_CAP, MISSING_LEVEL, FRACTIONAL],
        ),
        (key(MEMBER), vec![]),
        (key(OTHER_SELECTOR), vec![]),
    ] {
        let filter = QueryPredicate::new(QueryExpression::ProgressionFrom {
            record_key: selector,
            link_types: BTreeSet::from([ProgressionLinkType::Offers]),
            mode: ProgressionDepth::Direct,
        });
        let matches = reader
            .list_records(ListRecordsRequest::new(
                Some(&filter),
                SearchPage::default(),
            ))
            .unwrap();
        assert_eq!(
            matches.record_keys.into_iter().collect::<BTreeSet<_>>(),
            expected.into_iter().map(key).collect::<BTreeSet<_>>(),
        );
    }
}

#[test]
fn selector_occurrences_join_across_pool_provider_and_graph_reads() {
    use atlas_app_model::ProgressionPathDirection;
    let (reader, _fixture, _) = reverse_provider_fixture(vec![]);
    let member = key(MEMBER);
    let selector_summary = reader
        .get_records(GetRecordsRequest {
            record_keys: &[selector(0)],
        })
        .unwrap()
        .records
        .remove(0);
    let summary = reader
        .get_records(GetRecordsRequest {
            record_keys: std::slice::from_ref(&member),
        })
        .unwrap()
        .records
        .remove(0);
    let pool = from_pool(
        &mut Projection::new(&reader, true, Default::default()),
        &selector_summary,
        Pool::MulticlassFeats,
        0,
        PAGE_SIZE,
    )
    .unwrap();
    let route = &pool.entries[0].routes[0];
    assert_eq!(route.target, MEMBER);
    assert_eq!(route.printed_level, Some(4));
    let Mechanism::MulticlassFeat { selector: basic } = &route.mechanism else {
        panic!("wrong mechanism");
    };
    assert_eq!(
        basic.dedication_title.as_deref(),
        Some("Fixture Dedication")
    );
    assert_eq!(basic.maximum_feat_level, Some(4));
    assert!(basic.prerequisite_level.is_none());

    let reverse = [
        reverse(
            &mut Projection::new(&reader, true, Default::default()),
            &summary,
            0,
            PAGE_SIZE,
        )
        .unwrap(),
        reverse(
            &mut Projection::new(&reader, true, Default::default()),
            &summary,
            PAGE_SIZE,
            PAGE_SIZE,
        )
        .unwrap(),
    ]
    .into_iter()
    .flat_map(|page| page.entries)
    .flat_map(|entry| entry.routes)
    .collect::<Vec<_>>();
    assert!(reverse.contains(route));
    let graph = (0..2)
        .flat_map(|page| {
            super::super::path_page(
                &reader,
                &member,
                ProgressionPathDirection::Incoming,
                page * PAGE_SIZE,
                PAGE_SIZE,
                Default::default(),
            )
            .unwrap()
            .entries
            .into_iter()
            .flat_map(|entry| entry.routes)
        })
        .collect::<Vec<_>>();
    for occurrence in &reverse {
        assert!(
            graph.contains(occurrence),
            "missing occurrence: {occurrence:?}"
        );
    }
    let advanced = reverse
        .iter()
        .find(|route| route.provider == selector(13).to_string())
        .unwrap();
    let Mechanism::MulticlassFeat { selector: advanced } = &advanced.mechanism else {
        panic!("wrong mechanism");
    };
    assert_eq!(advanced.maximum_feat_level, None);
    assert!(matches!(
        advanced.prerequisite_level,
        Some(atlas_domain::PrerequisiteLevel::HalfCharacterLevel { .. })
    ));
    assert!(advanced.repeatable);
    assert_eq!(
        advanced.option_tag,
        Some(atlas_domain::SelectedClassOption::BardMuse)
    );
    assert_eq!(
        advanced.facts.last().unwrap(),
        "Choose a muse through Bard Dedication to access its feats."
    );

    let other = super::super::path_page(
        &reader,
        &key(ABOVE_CAP),
        ProgressionPathDirection::Incoming,
        0,
        PAGE_SIZE,
        Default::default(),
    )
    .unwrap()
    .entries
    .into_iter()
    .flat_map(|entry| entry.routes)
    .find(|route| route.provider == selector(13).to_string())
    .unwrap();
    let advanced_member = reverse
        .iter()
        .find(|route| route.provider == selector(13).to_string())
        .unwrap();
    assert_ne!(other.id, advanced_member.id);
}

#[test]
fn grouped_offers_keep_each_listing_witness_and_the_separate_selector_source() {
    let mut offers = vec![];
    for (path, note) in [
        ("/offer/first", "First source"),
        ("/offer/second", "Second source"),
    ] {
        let source = SourceContentLocator {
            record: key(DEDICATION),
            owners: vec![],
            field: "/system/description/value".into(),
        };
        offers.push(FeatAccess {
            source: source.clone(),
            target: selector(0),
            mechanism: AccessMechanism::ArchetypeFeat {
                listing: Default::default(),
                level: 4,
                skill: false,
                notes: vec![note.into()],
                evidence: atlas_record::progression::access::JournalEvidence {
                    field: source,
                    path: path.into(),
                    authored_target: selector(0).to_string(),
                },
            },
        });
    }
    let (reader, _fixture, _) = reverse_provider_fixture(offers);
    let owner = key(DEDICATION);
    let summary = reader
        .get_records(GetRecordsRequest {
            record_keys: std::slice::from_ref(&owner),
        })
        .unwrap()
        .records
        .remove(0);
    let list = archetype_feat_page(
        &mut Projection::new(&reader, true, Default::default()),
        &summary,
        FeatLevelSelection::Level(Some(4)),
        0,
        PAGE_SIZE,
    )
    .unwrap();
    assert_eq!(list.entries.len(), 1);
    let row = &list.entries[0];
    assert_eq!(row.routes.len(), 2);
    let selection = row.selector.as_ref().unwrap();
    assert_eq!(selection.evidence.location.record, selector(0));
    assert_ne!(row.routes[0].id, row.routes[1].id);
    for route in &row.routes {
        assert_eq!(route.evidence[0].location.record, owner);
        assert!(matches!(route.mechanism, Mechanism::ArchetypeFeat { .. }));
        assert_eq!(route.route_level, Some(Level::Offered { level: 4 }));
    }
    reader.reset_read_metrics();
    let graph = super::super::path_page(
        &reader,
        &owner,
        atlas_app_model::ProgressionPathDirection::Outgoing,
        0,
        PAGE_SIZE,
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        reader.read_metrics().summary_batches,
        1,
        "neighbors and prerequisite links must share one read"
    );
    let neighbor = graph
        .entries
        .iter()
        .find(|entry| entry.navigation.record_key == selection.evidence.location.record.to_string())
        .unwrap();
    assert_eq!(neighbor.routes.len(), 2);
    for occurrence in &row.routes {
        assert!(neighbor.routes.contains(occurrence));
    }
}

#[test]
fn grouped_archetype_pages_keep_same_level_offerings_and_repeat_across_levels() {
    let owner = key(DEDICATION);
    let source = SourceContentLocator {
        record: owner.clone(),
        owners: Vec::new(),
        field: "/system/description/value".into(),
    };
    let routes = [
        (4, false, "ordinary"),
        (4, true, "skill"),
        (6, false, "later"),
    ]
    .into_iter()
    .map(|(level, skill, note)| FeatAccess {
        source: source.clone(),
        target: key(MEMBER),
        mechanism: AccessMechanism::ArchetypeFeat {
            listing: Default::default(),
            level,
            skill,
            evidence: JournalEvidence {
                field: source.clone(),
                path: note.into(),
                authored_target: MEMBER.into(),
            },
            notes: vec![note.into()],
        },
    })
    .collect();
    let (reader, _fixture, _) = reverse_provider_fixture(routes);
    let owner = reader
        .get_records(GetRecordsRequest {
            record_keys: &[owner],
        })
        .unwrap()
        .records
        .pop()
        .unwrap();
    let read = |selection, offset| {
        feat_groups(
            &mut Projection::new(&reader, true, Default::default()),
            &owner,
            ProgressionFeatGroupPool::Archetype {},
            selection,
            offset,
            1,
        )
        .unwrap()
    };

    reader.reset_read_metrics();
    let all = feat_groups(
        &mut Projection::new(&reader, true, Default::default()),
        &owner,
        ProgressionFeatGroupPool::Archetype {},
        ProgressionFeatGroupSelection::Any {},
        0,
        2,
    )
    .unwrap();
    let together = reader.read_metrics();
    assert_eq!(
        all.groups[0].entries[0].requirements,
        all.groups[1].entries[0].requirements
    );
    reader.reset_read_metrics();
    let first = read(ProgressionFeatGroupSelection::Any {}, 0);
    assert_eq!(first.next_offset, Some(1));
    assert_eq!(
        together.sql_statements,
        reader.read_metrics().sql_statements,
        "a repeated target must not trigger an extra hydration query"
    );
    assert_eq!(first.groups[0].level, Some(4));
    let [entry] = first.groups[0].entries.as_slice() else {
        panic!("expected one occurrence")
    };
    assert_eq!(entry.level, Some(4));
    let [first_route, second_route] = entry.routes.as_slice() else {
        panic!("expected two offers")
    };
    assert_ne!(first_route.id, second_route.id);
    for route in &entry.routes {
        let note = route.evidence[0].occurrence.as_deref().unwrap();
        assert_eq!(route.notes, [note]);
        assert!(route.evidence[0].navigation.is_some());
        assert_eq!(route.level(), Some(4));
        assert_eq!(
            route.label,
            if note == "skill" {
                "Skill feat"
            } else {
                "Archetype feat"
            }
        );
    }
    assert_eq!(
        first.groups,
        read(ProgressionFeatGroupSelection::Level { level: 4 }, 0).groups
    );

    let second = read(ProgressionFeatGroupSelection::Any {}, 1);
    assert_eq!(second.next_offset, None);
    assert_eq!(second.groups[0].level, Some(6));
    let later = &second.groups[0].entries[0];
    assert_eq!(later.navigation, entry.navigation);
    assert_ne!(later.id, entry.id);
    assert_eq!(later.level, Some(4));
    assert_eq!(later.routes[0].level(), Some(6));
    assert_eq!(later.routes[0].notes, ["later"]);
    assert_eq!(
        second.groups,
        read(ProgressionFeatGroupSelection::Level { level: 6 }, 0).groups
    );
}

#[test]
fn grouped_class_pages_equal_exact_partitions_and_keep_unlisted_last() {
    let (reader, _fixture, _) = reverse_provider_fixture(Vec::new());
    let bard = CLASSES.iter().find(|class| class.slug == "bard").unwrap();
    let owner = reader
        .get_records(GetRecordsRequest {
            record_keys: &[key(&format!("classes:{}", bard.id))],
        })
        .unwrap()
        .records
        .pop()
        .unwrap();
    let read = |selection, offset, limit| {
        feat_groups(
            &mut Projection::new(&reader, true, Default::default()),
            &owner,
            ProgressionFeatGroupPool::Class {},
            selection,
            offset,
            limit,
        )
        .unwrap()
    };

    let first = read(ProgressionFeatGroupSelection::Any {}, 0, 3);
    assert_eq!(first.next_offset, Some(3));
    let second = read(ProgressionFeatGroupSelection::Any {}, 3, 3);
    assert_eq!(second.next_offset, None);
    assert_eq!(
        first
            .groups
            .iter()
            .map(|group| group.level)
            .collect::<Vec<_>>(),
        [Some(4), Some(6), None]
    );
    assert_eq!(second.groups[0].level, None);
    let [level_four, level_six, unlisted] = first.groups.as_slice() else {
        panic!("expected three groups")
    };
    assert_eq!(
        level_four.entries,
        read(ProgressionFeatGroupSelection::Level { level: 4 }, 0, 4).groups[0].entries
    );
    assert_eq!(
        level_six.entries,
        read(ProgressionFeatGroupSelection::Level { level: 6 }, 0, 4).groups[0].entries
    );
    let combined = unlisted
        .entries
        .iter()
        .chain(&second.groups[0].entries)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        combined,
        read(ProgressionFeatGroupSelection::Unlisted {}, 0, 4).groups[0].entries
    );
    assert_eq!(
        combined
            .iter()
            .map(|entry| entry.navigation.record_key.as_str())
            .collect::<Vec<_>>(),
        [MISSING_LEVEL, FRACTIONAL]
    );
}

#[test]
fn exact_class_level_choice_retains_the_selected_class_feats_prerequisites() {
    // Natural Ambition grants an exact first-level feat from the selected class.
    // Its choice remains a fixture here; the indexed class-level pool is reusable.
    let swashbuckler = CLASSES
        .iter()
        .find(|class| class.slug == "swashbuckler")
        .unwrap();
    let class_key = key(&format!("classes:{}", swashbuckler.id));
    let mut class = record(
        "classes",
        "Item",
        json!({
            "_id": swashbuckler.id, "type": "class", "name": "Swashbuckler", "system": {}
        }),
    );
    class.content_hash = swashbuckler.sha256.into();
    let class_feat = |id: &str, name: &str, class: &str, level: u8, prerequisites: Value| {
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": id, "type": "feat", "name": name,
                "system": { "level": {"value": level}, "category": "class",
                    "traits": {"value": [class]}, "prerequisites": {"value": prerequisites} }
            }),
        )
    };
    let ambition = key("feats-srd:NaturalAmbition1");
    let records = vec![
        class,
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": ambition.id().as_str(), "name": "Natural Ambition", "type": "feat",
                "system": {
                    "description": {"value": "<p>You gain a 1st-level class feat for your class. You must meet the prerequisites.</p>"},
                    "traits": {"value": ["human"]}, "category": "ancestry", "level": {"value": 1},
                    "rules": [{"key": "ChoiceSet", "choices": {"filter": [
                        "item:level:1", "item:category:class", "item:trait:{actor|system.details.class.trait}"
                    ], "itemType": "feat"}, "flag": "naturalAmbition"},
                    {"key": "GrantItem", "uuid": "{item|flags.system.rulesSelections.naturalAmbition}"}]
                }
            }),
        ),
        class_feat(
            "bCizH4ByTwbLcYA1",
            "One for All",
            "swashbuckler",
            1,
            json!([{"value":"trained in Diplomacy"}]),
        ),
        class_feat(
            "wrongLevelFeat01",
            "Second-Level Option",
            "swashbuckler",
            2,
            json!([]),
        ),
        class_feat(
            "wrongClassFeat01",
            "Different Class Option",
            "fighter",
            1,
            json!([]),
        ),
    ];
    let mut input = input(records, false);
    let preparation = super::super::graph_preparation();
    input.context.reference_preparation = Some(preparation);
    let hash = input.context.preparation_sha256().unwrap();
    for record in &mut input.records {
        record.preparation_context_hash.clone_from(&hash);
    }
    let (reader, _fixture) = open_input_fixture(input).unwrap();
    let owner = reader
        .get_records(GetRecordsRequest {
            record_keys: &[class_key],
        })
        .unwrap()
        .records
        .remove(0);
    let page = class_list_feat_page(
        &mut Projection::new(&reader, true, Default::default()),
        &owner,
        FeatLevelSelection::Level(Some(1)),
        0,
        PAGE_SIZE,
    )
    .unwrap();
    let [entry] = page.entries.as_slice() else {
        panic!("expected exactly one first-level Swashbuckler feat");
    };
    assert_eq!(entry.title, "One for All");
    let qualification = entry.routes[0].qualification.as_deref().unwrap();
    assert!(qualification.normal_entry.is_none());
    assert_eq!(
        qualification.route_requirements.applicable()[0].label,
        "Trained in Diplomacy"
    );
    let choice = SourceContentLocator {
        record: ambition.clone(),
        owners: vec![],
        field: "/system/rules/0/choices/filter".into(),
    };
    let target = key(&entry.navigation.record_key);
    let mut fixture_route = occurrence::occurrence(
        &ambition,
        &target,
        &format!("fixture-choice:{}:level-1", owner.key),
        entry.level,
        Mechanism::ClassChoice {},
        Some(Level::Offered { level: 1 }),
        [occurrence::evidence_view(
            atlas_app_model::ProgressionRouteEvidenceKind::ClassChoice,
            &choice,
            None,
        )],
    );
    super::qualification::project(
        &reader,
        std::iter::once(&mut fixture_route),
        Default::default(),
    )
    .unwrap();
    let wire = serde_json::to_value(fixture_route).unwrap();
    assert_eq!(wire["provider"], ambition.to_string());
    assert_eq!(wire["target"], target.to_string());
    assert_eq!(wire["route_level"], json!({"kind": "offered", "level": 1}));
    assert_eq!(wire["mechanism"], json!({"kind": "class_choice"}));
    assert_eq!(
        wire["qualification"]["route_requirements"]["requirements"][0]["label"],
        "Trained in Diplomacy"
    );
}

#[test]
fn a_spell_rank_is_not_a_printed_progression_level() {
    let (reader, _artifact, _) = reverse_provider_fixture(vec![]);
    let mut summary = reader
        .get_records(GetRecordsRequest {
            record_keys: &[key(MEMBER)],
        })
        .unwrap()
        .records
        .pop()
        .unwrap();
    assert_eq!(display_level(&summary), Some(4));
    summary.level_basis = Some(atlas_domain::SourceLevelBasis::SpellRank);
    assert_eq!(display_level(&summary), None);
}

#[test]
fn selector_exclusions_precede_pagination_reverse_access_and_search() {
    let bard = CLASSES.iter().find(|class| class.slug == "bard").unwrap();
    let class = key(&format!("classes:{}", bard.id));
    let mut offer = multiclass(key(DEDICATION), &class, Some(6));
    let AccessMechanism::MulticlassPool {
        excluded_traits, ..
    } = &mut offer.mechanism
    else {
        unreachable!()
    };
    excluded_traits.push("flourish".into());
    let (reader, _fixture, _) = reverse_provider_fixture(vec![offer]);
    let offers = reader.feat_access_from(&key(DEDICATION)).unwrap();
    let selector = multiclass_pool(&offers).unwrap();
    let selection = ClassFeatSelection::Multiclass(selector);
    let page = reader
        .class_feat_pool_page(&class, selection, 0, 1)
        .unwrap();
    assert_eq!(page.entries, [key(ABOVE_CAP)]);
    assert!(!page.has_more);
    assert!(
        reader
            .class_feat_pool_page(&class, selection, 1, 1)
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(
        reader
            .class_feat_pool_page(&class, ClassFeatSelection::Native, 0, 5)
            .unwrap()
            .entries
            .contains(&key(MEMBER))
    );
    for (member, eligible) in [
        (MEMBER, false),
        (ABOVE_CAP, true),
        (MISSING_LEVEL, false),
        (FRACTIONAL, false),
    ] {
        let providers = reader.class_feat_providers(&key(member)).unwrap();
        assert_eq!(
            providers
                .multiclass
                .iter()
                .any(|r| r.fact.source.record == key(DEDICATION)),
            eligible
        );
    }
    let filter = QueryPredicate::new(QueryExpression::ProgressionFrom {
        record_key: key(DEDICATION),
        link_types: BTreeSet::from([ProgressionLinkType::Offers]),
        mode: ProgressionDepth::Direct,
    });
    let matches = reader
        .list_records(ListRecordsRequest::new(
            Some(&filter),
            SearchPage::default(),
        ))
        .unwrap();
    assert_eq!(matches.record_keys, [key(ABOVE_CAP)]);
}

#[test]
fn native_ancestry_citation_does_not_satisfy_a_required_heritage() {
    use atlas_app_model::{
        ProgressionConnectionScope, ProgressionPathAccessView, ProgressionPathDirection,
    };

    let ancestry = key("ancestries:Automaton0000001");
    let heritage = key("heritages:Defensive0000001");
    let feat = key("feats-srd:Chassis000000001");
    let records = vec![
        record(
            "ancestries",
            "Item",
            json!({
                "_id": ancestry.id().as_str(), "type":"ancestry", "name":"Automaton",
                "system":{"traits":{"value":["automaton"]}}
            }),
        ),
        record(
            "heritages",
            "Item",
            json!({
                "_id": heritage.id().as_str(), "type":"heritage", "name":"Defensive Automaton",
                "system":{"ancestry":{"name":"Automaton", "slug":"automaton",
                    "uuid":"Compendium.pf2e.ancestries.Item.Automaton0000001"}}
            }),
        ),
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": feat.id().as_str(), "type":"feat", "name":"Resilient Chassis",
                "system":{"category":"ancestry","level":{"value":1},"traits":{"value":["automaton"]},
                    "prerequisites":{"value":[{"value":"Defensive Automaton"}]}}
            }),
        ),
    ];
    let mut input = input(records, false);
    input
        .context
        .used_trait_labels
        .insert("automaton".into(), "Automaton".into());
    input.context.reference_preparation = Some(super::super::graph_preparation());
    let hash = input.context.preparation_sha256().unwrap();
    for item in &mut input.records {
        item.preparation_context_hash.clone_from(&hash);
    }
    let (reader, _artifact) = open_input_fixture(input).unwrap();
    let owner = reader
        .get_records(GetRecordsRequest {
            record_keys: std::slice::from_ref(&ancestry),
        })
        .unwrap()
        .records
        .remove(0);
    let page = native_ancestry_feat_page(
        &mut Projection::new(&reader, false, Default::default()),
        &owner,
        FeatLevelSelection::Any,
        0,
        PAGE_SIZE,
    )
    .unwrap();
    let route = &page.entries[0].routes[0];
    assert_eq!(route.provider, ancestry.to_string());
    assert_eq!(route.target, feat.to_string());
    assert_eq!(route.evidence[0].location.record, heritage);
    let qualification = route.qualification.as_ref().unwrap();
    let remaining = qualification.route_requirements.applicable();
    assert_eq!(remaining.len(), 1);
    assert_eq!(
        remaining[0].navigation.as_ref().unwrap().record_key,
        heritage.to_string()
    );

    for (anchor, direction) in [
        (&ancestry, ProgressionPathDirection::Outgoing),
        (&feat, ProgressionPathDirection::Incoming),
    ] {
        let graph = super::super::graph::record_paths(
            &reader,
            anchor,
            direction,
            0,
            Some(ProgressionConnectionScope::NativeAncestry),
            PAGE_SIZE,
            Default::default(),
        )
        .unwrap();
        let mut offers = graph.links.iter().filter_map(|link| match &link.route {
            ProgressionPathAccessView::Access(offer) => Some(offer),
            ProgressionPathAccessView::Relation(_) => None,
        });
        let offer = offers.next().unwrap();
        assert!(offers.next().is_none());
        assert_eq!(offer.id, route.id);
        assert_eq!(offer.provider, route.provider);
        assert_eq!(offer.qualification, route.qualification);
        assert_eq!(offer.evidence, route.evidence);
        assert_eq!(offer.notes, ["Automaton ancestry feat pool"]);
        assert!(matches!(
            &offer.mechanism,
            Mechanism::AncestryFeat { pool: None, .. }
        ));
        for scope in [None, Some(ProgressionConnectionScope::NativeAncestry)] {
            let page = super::super::graph::record_paths(
                &reader,
                anchor,
                direction,
                0,
                scope,
                PAGE_SIZE,
                super::super::graph::Options {
                    native_pools: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let native = page
                .links
                .iter()
                .filter_map(|l| l.route.occurrence())
                .find(|o| o.id == route.id)
                .unwrap();
            assert!(
                matches!(&native.mechanism, Mechanism::AncestryFeat { pool, .. } if pool.as_deref() == Some("Automaton"))
            );
            assert!(native.notes.is_empty());
            assert_eq!(native.evidence, offer.evidence);
        }
    }
}

#[test]
fn embedded_ancestry_rows_separate_ordinary_requirements_and_route_navigation() {
    use super::super::{
        ProgressionPoolId, ProgressionRead, ProgressionRecordInput, ProgressionResult,
        ReadExecutionContext,
    };
    use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};

    let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
        1,
        16,
        || {
            let mut input = input(
                vec![
                    record(
                        "heritages",
                        "Item",
                        json!({
                            "_id":"PoolSource000001", "type":"heritage", "name":"Versatile Heritage",
                            "system":{"ancestry":null, "rules":[
                                {"key":"ActiveEffectLike","mode":"add","path":"system.details.ancestry.countsAs","value":"elf"}
                            ]}
                        }),
                    ),
                    record(
                        "feats-srd",
                        "Item",
                        json!({
                            "_id":"AncestryFeat0001", "type":"feat", "name":"First Feat",
                            "system":{"category":"ancestry","level":{"value":1},"traits":{"value":["elf"]},
                            "prerequisites":{"value":[{"value":"trained in Crafting"}]}}
                        }),
                    ),
                    record(
                        "feats-srd",
                        "Item",
                        json!({
                            "_id":"AncestryFeat0002", "type":"feat", "name":"Second Feat",
                            "system":{"category":"ancestry","level":{"value":5},"traits":{"value":["elf"]},
                            "prerequisites":{"value":[{"value":"First Feat"}]}}
                        }),
                    ),
                ],
                false,
            );
            input.context.reference_preparation = Some(super::super::graph_preparation());
            let hash = input.context.preparation_sha256().unwrap();
            for entry in &mut input.records {
                entry.preparation_context_hash.clone_from(&hash);
            }
            Ok(prepare_input_fixture(input)?)
        },
    ));
    let read = |id, read| {
        fixture
            .worker
            .read_progression(
                ProgressionRecordInput::Key(key(id)),
                read,
                None,
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .result
    };
    let heritage = "heritages:PoolSource000001";
    let target = "feats-srd:AncestryFeat0001";
    for full in [false, true] {
        let ProgressionResult::Overview(overview) = read(
            heritage,
            ProgressionRead::Overview {
                include_first_pool: true,
                include_ancestry_evidence: false,
                include_workspace_header: false,
                include_entry_requirements: full,
            },
        ) else {
            panic!("missing overview")
        };
        let ProgressionResult::Pool(pool) = read(
            heritage,
            ProgressionRead::Pool {
                pool: ProgressionPoolId::Ancestry {
                    trait_key: "elf".into(),
                },
                offset: 0,
                include_entry_requirements: full,
            },
        ) else {
            panic!("missing heritage pool")
        };
        assert_eq!(overview.pool_preview.as_ref(), Some(&pool));
        let entry = &pool.page.entries[0];
        assert_eq!(entry.navigation.record_key, target);
        assert!(entry.has_prerequisite_dependents);
        assert_eq!(entry.routes[0].printed_level, Some(1));
        match &entry.requirements {
            ProgressionRequirementCoverage::Included {
                tree, witnesses, ..
            } => {
                assert!(full && witnesses.is_empty());
                assert_eq!(tree[0].label, "Trained in Crafting");
            }
            ProgressionRequirementCoverage::Omitted => assert!(!full),
        }
        for evidence in [false, true] {
            let ProgressionResult::AvailableThrough(available) = read(
                target,
                ProgressionRead::AvailableThrough {
                    include_ancestry_evidence: evidence,
                    include_entry_requirements: full,
                },
            ) else {
                panic!("missing reverse overview")
            };
            let ProgressionResult::AncestryRoutes { page } = read(
                target,
                ProgressionRead::AncestryRoutes {
                    offset: 0,
                    include_ancestry_evidence: evidence,
                    include_entry_requirements: full,
                },
            ) else {
                panic!("missing reverse page")
            };
            assert_eq!(available.ancestry_routes, page);
            let provider = &page.entries[0];
            assert_eq!(provider.navigation.record_key, heritage);
            assert_eq!(provider.routes[0].id, entry.routes[0].id);
            assert_eq!(
                provider.routes[0].evidence[0].navigation.is_some(),
                evidence
            );
            assert_eq!(
                provider.routes[0].qualification,
                entry.routes[0].qualification
            );
            match &provider.requirements {
                ProgressionRequirementCoverage::Included {
                    tree, witnesses, ..
                } => assert!(full && tree.is_empty() && witnesses.is_empty()),
                ProgressionRequirementCoverage::Omitted => assert!(!full),
            }
        }
    }
}

#[test]
fn selectable_pool_candidates_keep_independent_picks_and_conditional_waivers() {
    use atlas_domain::{AccessSelection as Choice, ProgressionRoutePrerequisitePolicy as Policy};
    // Reviewed source text is part of the selector witness. A changed
    // exception or unmatched consumer must withdraw the candidate route.
    let mut records = vec![
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": "D3SuA5MaKucO1flE",
                "name": "General Training",
                "type": "feat",
                "system": {
                    "level": {
                        "value": 1
                    },
                    "category": "ancestry",
                    "description": {
                        "value": "<p>Your adaptability manifests in your mastery of a range of useful abilities. You gain a 1st-level general feat. You must meet the feat's prerequisites, but if you select this feat during character creation, you can select the feat later in the process in order to determine which prerequisites you meet.</p>\n<hr />\n<p><strong>Special</strong> You can select this feat multiple times, choosing a different feat each time.</p>"
                    },
                    "rules": [
                        {
                            "adjustName": false,
                            "choices": {
                                "filter": [
                                    "item:level:1",
                                    "item:trait:general"
                                ],
                                "itemType": "feat"
                            },
                            "flag": "feat",
                            "key": "ChoiceSet",
                            "prompt": "PF2E.SpecificRule.GeneralTraining.Prompt"
                        },
                        {
                            "key": "GrantItem",
                            "uuid": "{item|flags.system.rulesSelections.feat}"
                        }
                    ],
                    "traits": {
                        "rarity": "common",
                        "value": [
                            "human"
                        ]
                    }
                }
            }),
        ),
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": "C80vQCKQBGRaqcmq",
                "name": "Multitalented",
                "type": "feat",
                "system": {
                    "level": {
                        "value": 9
                    },
                    "category": "ancestry",
                    "description": {
                        "value": "<p>You've learned to split your focus between multiple classes with ease. You gain a 2nd-level multiclass dedication feat, even if you normally couldn't take another dedication feat until you take more feats from your current archetype.</p>\n<p>If you have the aiuvarin versatile heritage, you don't need to meet the feat's attribute modifier prerequisites.</p>"
                    },
                    "rules": [
                        {
                            "adjustName": false,
                            "choices": {
                                "filter": [
                                    "item:level:2",
                                    "item:category:class",
                                    "item:trait:dedication",
                                    "item:trait:multiclass"
                                ],
                                "itemType": "feat"
                            },
                            "flag": "multitalented",
                            "key": "ChoiceSet",
                            "prompt": "PF2E.SpecificRule.Multitalented.Prompt"
                        },
                        {
                            "key": "GrantItem",
                            "uuid": "{item|flags.system.rulesSelections.multitalented}"
                        }
                    ],
                    "traits": {
                        "rarity": "common",
                        "value": [
                            "human"
                        ]
                    }
                }
            }),
        ),
        record(
            "classfeatures",
            "Item",
            json!({
                "_id": "8g6HzARbhfcgilP8",
                "name": "Combat Flexibility",
                "type": "feat",
                "system": {
                    "level": {
                        "value": 9
                    },
                    "category": "classfeature",
                    "description": {
                        "value": "<p>You can prepare your tactics to suit different situations. When you make your daily preparations, you gain one fighter feat of 8th level or lower that you meet the prerequisites for and don't already have. You can use that feat until your next daily preparations.</p>"
                    },
                    "rules": [],
                    "traits": {
                        "rarity": "common",
                        "value": [
                            "fighter"
                        ]
                    }
                }
            }),
        ),
        record(
            "classfeatures",
            "Item",
            json!({
                "_id": "W2rwudMNcAxs8VoX",
                "name": "Improved Flexibility",
                "type": "feat",
                "system": {
                    "level": {
                        "value": 15
                    },
                    "category": "classfeature",
                    "description": {
                        "value": "<p>Your extensive experience gives you even greater ability to adapt to each day's challenges. When you use combat flexibility, you can gain two fighter feats instead of one. While the first feat must still be 8th level or lower, the second feat can be up to 14th level, and you can use the first feat to meet the prerequisites of the second feat. You must meet all of the feats' prerequisites.</p>"
                    },
                    "rules": [],
                    "traits": {
                        "rarity": "common",
                        "value": [
                            "fighter"
                        ]
                    }
                }
            }),
        ),
    ];
    for (id, level, category, traits) in [
        ("SkillCandidate01", 1, "skill", vec!["general", "skill"]),
        ("GeneralMissing01", 1, "general", vec![]),
        ("GeneralTooHigh01", 2, "general", vec!["general"]),
        (
            "DedicationTest01",
            2,
            "class",
            vec!["dedication", "multiclass", "archetype"],
        ),
        ("DedicationTest02", 2, "class", vec!["dedication"]),
        ("PickCandidate001", 8, "class", vec!["fighter"]),
        ("PickCandidate002", 14, "class", vec!["fighter"]),
        ("PickCandidate003", 16, "class", vec!["fighter"]),
    ] {
        records.push(record(
            "feats-srd",
            "Item",
            json!({
                "_id":id,"type":"feat","name":id,"system":{
                    "category":category,"level":{"value":level},"traits":{"value":traits},
                    "prerequisites":{"value":[{"value":"Strength +2"}]}
                }
            }),
        ));
    }
    let mut input = input(records, false);
    input.context.reference_preparation = Some(super::super::graph_preparation());
    let hash = input.context.preparation_sha256().unwrap();
    for entry in &mut input.records {
        entry.preparation_context_hash.clone_from(&hash);
    }
    let (reader, _fixture) = open_input_fixture(input).unwrap();
    let get = |value: &str| {
        reader
            .get_records(GetRecordsRequest {
                record_keys: &[key(value)],
            })
            .unwrap()
            .records
            .remove(0)
    };
    let read = |value: &str, offset| {
        from_pool(
            &mut Projection::new(&reader, true, Default::default()),
            &get(value),
            Pool::Selectable,
            offset,
            1,
        )
        .unwrap()
    };
    let general = "feats-srd:D3SuA5MaKucO1flE";
    let multi = "feats-srd:C80vQCKQBGRaqcmq";
    let improved = "classfeatures:W2rwudMNcAxs8VoX";
    // The same batch contains ordinary targets and independently named offers.
    let counts = reader
        .build_options(&BTreeSet::from([key(improved), key(multi)]))
        .unwrap();
    assert_eq!(counts[&key(improved)].separate_offers, 2);
    assert_eq!(
        counts[&key(multi)].elective,
        BTreeSet::from([key("feats-srd:DedicationTest01")])
    );
    // General category implies General even if its redundant trait is absent.
    let implied = read(general, 0);
    assert_eq!(implied.next_offset, Some(1));
    assert_eq!(
        implied.entries[0].navigation.record_key,
        "feats-srd:GeneralMissing01"
    );
    let skill = read(general, 1);
    assert_eq!(skill.next_offset, None);
    assert!(matches!(
        skill.entries[0].routes[0].mechanism,
        Mechanism::Selectable {
            selection: Choice::GeneralFeat {
                level: 1,
                distinct_on_repeat: true
            }
        }
    ));
    assert_eq!(
        skill.entries[0].navigation.record_key,
        "feats-srd:SkillCandidate01"
    );
    let page = read(multi, 0);
    assert_eq!(page.next_offset, None);
    let route = &page.entries[0].routes[0];
    assert_eq!(route.target, "feats-srd:DedicationTest01");
    assert!(matches!(
        route.mechanism,
        Mechanism::Selectable {
            selection: Choice::MulticlassDedication {
                level: 2,
                waive_prior_archetype_lock: true,
                waive_attributes_if_aiuvarin: true
            }
        }
    ));
    let q = route.qualification.as_ref().unwrap();
    assert_eq!(q.prerequisite_policy, Policy::Adjusted);
    assert!(q.waived_requirements.is_empty());
    let filter = QueryPredicate::new(QueryExpression::ProgressionFrom {
        record_key: key(multi),
        link_types: BTreeSet::from([ProgressionLinkType::Offers]),
        mode: ProgressionDepth::Direct,
    });
    let matches = reader
        .list_records(ListRecordsRequest::new(
            Some(&filter),
            SearchPage::default(),
        ))
        .unwrap();
    assert_eq!(matches.record_keys, vec![key(&route.target)]);
    let first = read(improved, 0);
    assert_eq!(first.next_offset, Some(1));
    let picks = &first.entries[0].routes;
    assert_eq!(picks.len(), 2);
    assert_ne!(picks[0].id, picks[1].id);
    assert!(matches!(
        picks[0].mechanism,
        Mechanism::Selectable {
            selection: Choice::DailyFighterFeat {
                pick: 1,
                maximum_level: 8,
                may_use_first_pick: false,
                expires_at_next_daily_preparations: true
            }
        }
    ));
    assert!(matches!(
        picks[1].mechanism,
        Mechanism::Selectable {
            selection: Choice::DailyFighterFeat {
                pick: 2,
                maximum_level: 14,
                may_use_first_pick: true,
                expires_at_next_daily_preparations: true
            }
        }
    ));
    let next = read(improved, 1);
    assert_eq!(next.next_offset, None);
    assert_eq!(next.entries[0].routes.len(), 1);
    assert_eq!(
        next.entries[0].routes[0].target,
        "feats-srd:PickCandidate002"
    );
    let first_key = &picks[0].target;
    let providers = reverse(
        &mut Projection::new(&reader, true, Default::default()),
        &get(first_key),
        0,
        20,
    )
    .unwrap();
    let provider = providers
        .entries
        .iter()
        .find(|entry| entry.navigation.record_key == improved)
        .unwrap();
    assert_eq!(provider.routes, *picks);
    let graph = reader
        .read_progression_paths(
            &key(first_key),
            SourceRelationshipDirection::Incoming,
            (0, 20),
            false,
            None,
        )
        .unwrap();
    assert_eq!(
        graph
            .entries
            .iter()
            .find(|entry| entry.record_key == key(improved))
            .unwrap()
            .routes
            .len(),
        2
    );
    for id in [general, multi, improved, first_key] {
        assert!(reader.record_has_progression(&key(id)).unwrap(), "{id}");
    }
}
