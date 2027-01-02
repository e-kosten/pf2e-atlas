//! Compare public app-service reads, including focused catalogs, rather than
//! comparing two calls to the same count helper.
use super::*;
use crate::progression::{self, PageOptions};
use crate::{AppServiceRetrievalMode, AtlasAppService, ReadExecutionContext};
use ProgressionPathDirection::{Incoming, Outgoing};

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_progression_view_parity() {
    let path = std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap());
    let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(path.clone()),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let app = AtlasAppService::from_runtime(
        runtime.into(),
        AppServiceRetrievalMode::OnDemandNoQueryInference,
    )
    .unwrap();
    let reader = super::super::super::qualification_audit::audit_reader(path);
    let generation = reader.artifact_generation().unwrap();
    let execution = ReadExecutionContext::uncancellable();
    let request = |id: &str, scope: Option<&str>, read: ProgressionRead| {
        let request = ProgressionRequest {
            record_key: id.to_owned(),
            artifact_generation: generation.clone(),
            visit_scope: scope.map(str::to_owned),
            list_page: matches!(read, ProgressionRead::Overview { .. }),
            read,
        };
        app.record_progression(request, &execution)
    };
    for offset in [0, 72] {
        // Deity (Champion) has a named choice and grants, but no local candidates.
        assert_eq!(
            request(
                "classfeatures:ehL7mnkqxN5wIkgu",
                None,
                ProgressionRead::DirectOptions { offset },
            )
            .unwrap_err()
            .into_app_error()
            .code,
            atlas_app_model::AppErrorCode::InvalidRequest
        );
    }
    let read = |id: &str, scope: Option<&str>, read: ProgressionRead| {
        let view = request(id, scope, read).unwrap_or_else(|e| panic!("{id} {scope:?}: {e:?}"));
        assert_eq!(view.visit_scope.as_deref(), scope);
        view.result
    };
    let graph = |id: &str, scope: Option<&str>, direction| {
        let ProgressionResult::Graph { page, .. } = read(
            id,
            scope,
            ProgressionRead::Graph {
                direction,
                offset: 0,
                scope: None,
            },
        ) else {
            unreachable!()
        };
        page.decisions.unwrap_or_default()
    };
    let check = |id: &str, scope: Option<&str>, count: Option<usize>| {
        let ProgressionResult::Overview(list) = read(
            id,
            scope,
            ProgressionRead::Overview {
                include_ancestry_evidence: true,
                include_workspace_header: true,
                include_entry_requirements: true,
                include_first_pool: false,
            },
        ) else {
            unreachable!()
        };
        let ProgressionResult::GraphRoot {
            workspace_header,
            mut prerequisites,
        } = read(id, scope, ProgressionRead::GraphRoot {})
        else {
            unreachable!()
        };
        assert_eq!(workspace_header.option_count, count, "{id} {scope:?}");
        // Only Graph requests branch evidence. Verify its sharing hints
        // separately, then compare every prerequisite including source paths.
        if id == "feats-srd:MJg24e9fJd7OASvF" {
            let shared: Vec<_> = prerequisites[0]
                .children()
                .iter()
                .filter(|leaf| leaf.shareable)
                .map(|leaf| leaf.label.as_str())
                .collect();
            assert_eq!(shared, ["Trained in Medicine", "Battle Medicine"]);
        }
        for root in &mut prerequisites {
            if let atlas_app_model::ProgressionRequirementBody::AllOf { children } = &mut root.body
            {
                for leaf in children {
                    leaf.shareable = false;
                }
            } else {
                root.shareable = false;
            }
        }
        assert_eq!(prerequisites, list.prerequisites, "{id}");
        let decisions = graph(id, scope, Outgoing);
        // Graph replaces level-based spell picks with rank connections. Keep
        // exact parity on every other link, including their relative order.
        let ordinary = |links: &[ProgressionLinkView]| {
            links
                .iter()
                .filter(|l| l.step.as_ref().is_none_or(|s| s.spell.is_none()))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ordinary(&decisions.choices),
            ordinary(&list.choices),
            "{id}"
        );
        let spell = |links: &[ProgressionLinkView]| {
            links
                .iter()
                .filter(|l| l.step.as_ref().is_some_and(|s| s.spell.is_some()))
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut ranked = spell(&decisions.choices);
        let original = spell(&list.choices);
        if id == "feats-srd:dIH771mt4PcVTyAs" {
            let [link] = ranked.as_mut_slice() else {
                panic!("expected one Bard spell offer")
            };
            let step = link.step.as_mut().unwrap();
            let spell = step.spell.as_mut().unwrap();
            assert_eq!(spell.graph.take().unwrap().rank, 0);
            assert_eq!(spell.offer_scope.take(), link.visit_scope);
            assert_eq!(spell.structural_count, 40);
            for value in [&mut link.witness, link.visit_scope.as_mut().unwrap()] {
                let (prefix, raw) = value.split_once(':').unwrap();
                let mut route: serde_json::Value = serde_json::from_str(raw).unwrap();
                assert_eq!(
                    route[1].as_object_mut().unwrap().remove("graph_rank"),
                    Some(0.into())
                );
                *value = format!("{prefix}:{route}");
            }
        }
        assert_eq!(ranked, original, "{id}");
        assert_eq!(decisions.facts, list.facts, "{id}");
        assert_eq!(decisions.qualifications, list.qualifications, "{id}");
        assert_eq!(decisions.direct_options, list.direct_options, "{id}");
        let reverse = graph(id, scope, Incoming);
        assert_eq!(reverse.choices, list.available_through.choices, "{id}");
        decisions
    };
    for (id, count) in [
        ("feats-srd:0BR61rW4JFOfO7T7", None),
        ("feats-srd:BWomK7EVY0WXxWgh", Some(1)),
        ("heritages:PbXqlzRdQbKLQx1R", Some(2)),
        ("feats-srd:MJg24e9fJd7OASvF", Some(5)),
        ("feats-srd:qUZnrueC2a0zf95N", Some(41)),
        ("feats-srd:wtTye8OrC9cuK7YP", Some(3)),
        ("classfeatures:4ripp6EfdVpS0d60", Some(7)),
    ] {
        check(id, None, count);
    }
    // The general mind lists all conditional inputs. A dedication mind
    // can supply its first and second pick, never the different-mind pick.
    let mind = "classfeatures:8dAm3ULUqaK4N5a7";
    let dedication = "feats-srd:OW3W2vMARiojda7e";
    let second = "feats-srd:HkbP5zbN2meRiP7w";
    let parallel = "feats-srd:KgD26HpSrKyciB8f";
    let regalia = "classfeatures:DhdLzrcMvB93Rjmt";
    let early = vec![
        ("classfeatures:Obm4ItMIIr0whYeO", 1),
        ("classfeatures:ZEUxZ4Ta1kDPHiq5", 1),
    ];
    let drifter = "classfeatures:a3pSIKkDVTvvNSRO";
    use BuildChoice::{ConsciousMind, Implement, Way};
    for (member, choice, source, expected) in [
        (
            mind,
            ConsciousMind,
            None,
            vec![(dedication, 2), (second, 3), (parallel, 3)],
        ),
        (
            mind,
            ConsciousMind,
            Some(dedication),
            vec![(dedication, 2), (second, 3)],
        ),
        (
            mind,
            ConsciousMind,
            Some("classes:Inq4gH3P5PYjSQbD"),
            vec![],
        ),
        (
            regalia,
            Implement,
            Some("classfeatures:VSQJtzQE6ikKdsnP"),
            early.clone(),
        ),
        (
            regalia,
            Implement,
            Some("classfeatures:Z8WpDAdAXyefLB7Q"),
            early,
        ),
        (
            regalia,
            Implement,
            Some("classfeatures:zxZzjN2T53wnH4vU"),
            vec![("feats-srd:yRRM1dsY6jakEMaC", 1)],
        ),
        (
            regalia,
            Implement,
            Some("feats-srd:gQAQRHxpFKEkNQFs"),
            vec![("feats-srd:mrM07U3MyElcLEx4", 1)],
        ),
        (
            drifter,
            Way,
            Some("feats-srd:USt0jwK8XI5loG4E"),
            vec![
                ("feats-srd:6dJokwhIMvjAHL52", 1),
                ("feats-srd:JxSxCTJOOayIdO4B", 1),
            ],
        ),
        (
            drifter,
            Way,
            Some("classes:Z9li154CPNmun29Q"),
            vec![
                ("classfeatures:3JLW5vPshsJf3nCY", 1),
                ("classfeatures:yc9RuXXxmZ9YidH6", 1),
            ],
        ),
    ] {
        let visit = source.map(|owner| {
            ChoiceScope {
                choice,
                provider: Some(key(owner)),
                member: Some(key(member)),
                route: None,
                prior: None,
                fact: None,
            }
            .encode()
            .unwrap()
        });
        if choice == ConsciousMind {
            let ProgressionResult::Overview(list) = read(
                member,
                visit.as_deref(),
                ProgressionRead::Overview {
                    include_ancestry_evidence: true,
                    include_workspace_header: true,
                    include_entry_requirements: true,
                    include_first_pool: false,
                },
            ) else {
                unreachable!()
            };
            assert_eq!(
                list.access_pools.iter().any(
                    |pool| pool.kind == atlas_app_model::ProgressionAccessPoolKind::FixedGrants
                ),
                source != Some(dedication),
                "{source:?}"
            );
        }
        if choice == ConsciousMind && source == Some(dedication) {
            for (offset, next) in [
                (0, Some(progression::PAGE_SIZE)),
                (progression::PAGE_SIZE, None),
            ] {
                let ProgressionResult::Graph { page, .. } = read(
                    member,
                    visit.as_deref(),
                    ProgressionRead::Graph {
                        direction: Outgoing,
                        offset,
                        scope: Some(ProgressionConnectionScope::Records),
                    },
                ) else {
                    unreachable!()
                };
                assert!(page.record_routes.is_empty());
                assert_eq!(page.next_offset, next);
            }
        }
        for scope in [None, Some(ProgressionConnectionScope::Outcomes)] {
            let ProgressionResult::Graph { page, .. } = read(
                member,
                visit.as_deref(),
                ProgressionRead::Graph {
                    direction: Outgoing,
                    offset: 0,
                    scope,
                },
            ) else {
                unreachable!()
            };
            if choice == ConsciousMind && scope.is_none() {
                assert_eq!(
                    page.record_routes
                        .iter()
                        .flat_map(|entry| &entry.routes)
                        .any(|route| route.award.is_some()),
                    source != Some(dedication),
                    "{source:?}"
                );
            }
            let mut providers = BTreeMap::new();
            for link in &page.contributions {
                let context = link.contribution.as_ref().unwrap();
                let ProgressionSubject::Record { record_key } = &context.provider.subject else {
                    unreachable!()
                };
                *providers.entry(record_key.as_str()).or_insert(0) += 1;
                if choice == ConsciousMind {
                    assert!(context.provider.option_count.is_some());
                }
            }
            assert_eq!(
                providers,
                expected.iter().copied().collect(),
                "{source:?} {scope:?}"
            );
        }
    }
    for (id, count, choice, expected, member, member_count) in [
        (
            "feats-srd:smCDaPlpRDA47xjK",
            Some(7),
            BuildChoice::Deity,
            476,
            "Aakriti",
            None,
        ),
        (
            "feats-srd:ihN8gkHSdPG9Trte",
            Some(54),
            BuildChoice::Ancestry,
            54,
            "Elf",
            Some(50),
        ),
        (
            "feats-srd:dIH771mt4PcVTyAs",
            None,
            BuildChoice::Muse,
            6,
            "Enigma",
            Some(8),
        ),
    ] {
        let decisions = check(id, None, count);
        let route = decisions
            .choices
            .iter()
            .find(|link| {
                link.subject
                    == ProgressionSubject::Choice {
                        key: choice.id().into(),
                    }
            })
            .unwrap();
        assert_eq!(route.option_count, Some(expected));
        let visit_scope = route.visit_scope.clone();
        let read_choice = |read| {
            app.progression_subject(
                ProgressionSubjectRequest {
                    visit_scope: visit_scope.clone(),
                    artifact_generation: generation.clone(),
                    key: choice.id().into(),
                    read,
                },
                &execution,
            )
            .unwrap()
            .result
        };
        let ProgressionSubjectResult::ChoiceOverview {
            options: Some(mut page),
            node,
            active: Some(active),
            ..
        } = read_choice(ProgressionSubjectRead::ChoiceOverview { paths_only: false })
        else {
            unreachable!()
        };
        assert_eq!(active.choice.visit_scope, visit_scope);
        assert_eq!(node.option_count, Some(expected));
        assert!(decisions.direct_options.is_none());
        if choice == BuildChoice::Muse {
            assert!(decisions.choices.iter().any(|l| matches!(
                l.subject,
                ProgressionSubject::Requirement { .. }
            ) && l.option_count == Some(40)));
        }
        let mut records = BTreeSet::new();
        let mut matched = false;
        loop {
            for row in page.entries {
                let target = &row.navigation.record_key;
                assert!(records.insert(target.clone()));
                if row.title != member {
                    continue;
                }
                matched = true;
                let binding = answer_scope(&row).unwrap();
                let scope = binding.as_str();
                assert_eq!(row.option_count, member_count);
                check(target, Some(scope), member_count);
                let reverse = graph(target, Some(scope), Incoming);
                assert_eq!(reverse.choices.len(), 1);
                assert_eq!(reverse.choices[0].visit_scope.as_deref(), Some(scope));
                assert_eq!(reverse.choices[0].witness, row.routes[0].id);
            }
            let Some(offset) = page.next_offset else {
                break;
            };
            assert_eq!(offset, records.len());
            let ProgressionSubjectResult::ChoiceOptions { page: next, .. } =
                read_choice(ProgressionSubjectRead::ChoiceOptions { offset })
            else {
                unreachable!()
            };
            page = next;
        }
        assert!(matched);
        assert_eq!(records.len(), expected);
    }
}

// Use one complete published catalog for the exhaustive walk. The public
// service checks above independently exercise on-demand catalog loading.
fn project(
    projection: &ChoiceProjection<'_>,
    id: &RecordKey,
    scope: Option<&str>,
    mut view: ProgressionResult,
) -> ProgressionResult {
    let binding = scope.map(|raw| RecordBinding::resolve(projection, id, raw).unwrap());
    let choices = RecordChoices {
        reader: projection,
        key: id,
        binding: binding.as_ref(),
        counts: true,
        ranked: false,
    };
    match &mut view {
        ProgressionResult::Overview(overview) => choices.overview(overview).unwrap(),
        ProgressionResult::GraphRoot {
            workspace_header,
            prerequisites,
        } => {
            if choices.ancestry_only() {
                prerequisites.clear();
            }
            choices.graph_root(workspace_header).unwrap();
        }
        ProgressionResult::Graph {
            page,
            direction,
            offset,
            scope,
            ..
        } => choices.graph(*direction, *offset, *scope, page).unwrap(),
        ProgressionResult::DirectOptions { offset, page } => {
            *page = choices.direct_options(*offset).unwrap()
        }
        _ => unreachable!(),
    }
    choices
        .annotate(&mut view, true)
        .unwrap_or_else(|e| panic!("projection {id} {scope:?}: {e:?}"));
    view
}

// Read prepared route addresses independently of the graph presenters.
// A member can have both a direct offer and a prerequisite on one row.
fn verify_records(
    projection: &ChoiceProjection<'_>,
    id: &RecordKey,
    direction: ProgressionPathDirection,
    offset: usize,
    membership_only: bool,
    page: &ProgressionGraphPageView,
) {
    use atlas_search::{ProgressionPathRoute, SourceRelationshipDirection as Direction};
    let outgoing = direction == Outgoing;
    let mut evidence = projection
        .read_progression_paths(
            id,
            if outgoing {
                Direction::Outgoing
            } else {
                Direction::Incoming
            },
            (offset, progression::PAGE_SIZE),
            true,
            Some(&projection.catalog),
        )
        .unwrap();
    if outgoing && membership_only {
        for peer in &mut evidence.entries {
            peer.routes.retain(|route| {
                !matches!(
                    route,
                    ProgressionPathRoute::Access {
                        receipt: Some(_),
                        ..
                    }
                )
            });
        }
        evidence.entries.retain(|peer| !peer.routes.is_empty());
    }
    assert_eq!(
        page.record_routes.len(),
        evidence.entries.len(),
        "{id} {direction:?} at {offset}"
    );
    if evidence.has_more {
        assert_eq!(page.next_offset, Some(offset + progression::PAGE_SIZE));
    }
    for (row, input) in page.record_routes.iter().zip(evidence.entries) {
        let peer = input.record_key.to_string();
        assert_eq!(row.navigation.record_key, peer);
        let mut witnesses = BTreeSet::new();
        let mut routes = BTreeSet::new();
        for route in input.routes {
            match route {
                ProgressionPathRoute::Prerequisite { occurrence_path } if outgoing => {
                    witnesses.insert(occurrence_path);
                }
                ProgressionPathRoute::Prerequisite { .. } => {}
                ProgressionPathRoute::Access { id: address, .. } => {
                    let owner = id.to_string();
                    let (provider, target) = if outgoing {
                        (&owner, &peer)
                    } else {
                        (&peer, &owner)
                    };
                    routes.insert(progression::occurrence::occurrence_id(
                        provider, target, &address,
                    ));
                }
            }
        }
        assert_eq!(
            row.witnesses
                .iter()
                .map(|w| w.path.clone())
                .collect::<BTreeSet<_>>(),
            witnesses,
            "{id} {peer}"
        );
        assert_eq!(
            row.routes
                .iter()
                .map(|w| w.id.clone())
                .collect::<BTreeSet<_>>(),
            routes,
            "{id} {peer}"
        );
    }
}

// The reviewed decisions identify the source members independently of the
// spell declarations that replace these seven literal pickers with awards.
fn named_spell_providers(catalog: &BuildCatalog) -> BTreeSet<RecordKey> {
    let mut providers = BTreeSet::new();
    for (id, count, picks) in [
        ("feats-srd:Ekk2iEYMAXYT3EK2", 6, 1), // Merge with the Source
        ("feats-srd:Dq4JSejEdCzGNeTc", 7, 1), // Arcane Tattoos
        ("feats-srd:UsJtnrqWOs7puRZa", 4, 1), // Dragon Spit
        ("feats-srd:esKk5XrnlqRayDPG", 6, 2), // Celestial Magic
        ("feats-srd:UKYO5kiOnCY1hgCD", 6, 2), // Fiendish Magic
        ("feats-srd:IJa7dQvH3HLCBUhC", 6, 2), // Methodical Magic
        ("heritages:RXn2y7QVHVB0XHr8", 8, 1), // Born of Elements
    ] {
        let provider = key(id);
        let targets = atlas_record::progression::decisions::literal_candidates(&provider).unwrap();
        assert_eq!(targets.len(), count, "{provider}");
        let mut routes = catalog.from_provider(&provider);
        let route = routes.next().unwrap();
        assert!(routes.next().is_none(), "{provider}");
        assert_eq!(route.decision.mode, Terms::Literal, "{provider}");
        assert!(route.decision.choice.is_none() && route.decision.via.is_none());
        assert_eq!(route.decision.picks, picks, "{provider}");
        assert_eq!(
            route.candidates,
            targets.keys().cloned().collect::<BTreeSet<_>>(),
            "{provider}"
        );
        assert!(providers.insert(provider.clone()));
    }
    providers
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_named_spell_choices() {
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let named = named_spell_providers(&projection.catalog);
    let (members, _) = check_providers(named.iter().collect(), &BTreeMap::new(), true);
    assert_eq!(members, 43);
}

type NamedAwards = BTreeMap<RecordKey, (String, atlas_domain::Receipt)>;

fn collect_named_awards(
    page: &ProgressionGraphPageView,
    provider: &RecordKey,
    awards: &mut NamedAwards,
) {
    let provider = provider.to_string();
    let links = page.links.iter().filter_map(|link| match &link.route {
        ProgressionPathAccessView::Access(route) => Some(route.as_ref()),
        ProgressionPathAccessView::Relation(_) => None,
    });
    for route in links.chain(page.record_routes.iter().flat_map(|row| &row.routes)) {
        let Some(award) = &route.award else { continue };
        if route.provider != provider {
            continue;
        }
        let target = key(&route.target);
        assert_eq!(award.receipt.target, target, "{provider}");
        assert_eq!(
            award.receipt.role,
            atlas_domain::ReceiptRole::Offer,
            "{provider}"
        );
        assert!(
            awards
                .insert(target.clone(), (route.id.clone(), award.receipt.clone()))
                .is_none(),
            "duplicate spell award {provider} → {target}"
        );
    }
}

fn graph_page(
    projection: &ChoiceProjection<'_>,
    id: &RecordKey,
    scope: Option<&str>,
    direction: ProgressionPathDirection,
    offset: usize,
    options: graph::Options<'_>,
) -> ProgressionGraphPageView {
    let raw = graph::record_paths(
        projection,
        id,
        direction,
        offset,
        None,
        progression::PAGE_SIZE,
        options,
    )
    .unwrap();
    let view = ProgressionResult::Graph {
        subject: ProgressionSubject::Record {
            record_key: id.to_string(),
        },
        direction,
        offset,
        scope: None,
        page: raw,
    };
    let ProgressionResult::Graph { page, .. } = project(projection, id, scope, view) else {
        unreachable!()
    };
    page
}

// A spell's broad tradition pools intentionally differ between List and Graph.
// Compare the named offer itself, including its original occurrence and receipt.
fn check_named_reverse(
    projection: &ChoiceProjection<'_>,
    provider: &RecordKey,
    target: &RecordKey,
    forward: &(String, atlas_domain::Receipt),
) {
    let options = graph::Options {
        choices: Some(&projection.catalog),
        browse_selections: true,
        ..Default::default()
    };
    let mut reverse = NamedAwards::new();
    let mut offset = 0;
    loop {
        let page = graph_page(projection, target, None, Incoming, offset, options);
        verify_records(projection, target, Incoming, offset, false, &page);
        collect_named_awards(&page, provider, &mut reverse);
        let Some(next) = page.next_offset else { break };
        assert!(next > offset);
        offset = next;
    }
    assert_eq!(reverse.len(), 1, "{provider} → {target}");
    assert_eq!(&reverse[target], forward, "{provider} → {target}");
}

fn compare_views(
    projection: &ChoiceProjection<'_>,
    id: &RecordKey,
    scope: Option<&str>,
    expected: Option<&ProgressionAccessEntryView>,
    named: bool,
) -> (ProgressionDecisionsView, NamedAwards) {
    let binding = scope.map(|raw| RecordBinding::resolve(projection, id, raw).unwrap());
    let mut access = progression::access::Projection::new(
        projection,
        true,
        PageOptions {
            list_page: true,
            include_build_choices: true,
            include_option_counts: true,
            omit_companion_acquisition: true,
            visit_scope: scope.map(str::to_owned),
            graph: graph::Options {
                choices: Some(&projection.catalog),
                browse_selections: true,
                membership_only: binding.as_ref().is_some_and(|b| b.membership_only),
                ancestry_only: binding.as_ref().is_some_and(RecordBinding::ancestry_only),
                input: binding.as_ref().and_then(RecordBinding::input),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let ancestry_only = access.graph.ancestry_only;
    let records = record_summaries(projection, [id]).unwrap();
    let view = progression::overview(&mut access, &records[id], false, true, true, LIST_PAGE_SIZE)
        .unwrap();
    let ProgressionResult::Overview(list) = project(
        projection,
        id,
        scope,
        ProgressionResult::Overview(Box::new(view)),
    ) else {
        unreachable!()
    };
    if let Some(expected) = expected {
        let root = ProgressionResult::GraphRoot {
            prerequisites: progression::prerequisites(projection, id).unwrap(),
            workspace_header: progression::workspace_header(projection, &records[id]).unwrap(),
        };
        let ProgressionResult::GraphRoot {
            workspace_header,
            prerequisites,
        } = project(projection, id, scope, root)
        else {
            unreachable!()
        };
        assert_eq!(
            prerequisites, list.prerequisites,
            "prerequisites {id} {scope:?}"
        );
        assert_eq!(
            workspace_header.option_count, expected.option_count,
            "card {id} {scope:?}"
        );
        assert_eq!(
            workspace_header.qualifications,
            list.qualifications[..workspace_header.qualifications.len()]
        );
    }
    let mut named_choices = NamedAwards::new();
    let mut scoped_grants = Vec::new();
    let mut pages = |direction| {
        let mut offset = 0;
        let mut result = None;
        loop {
            let page = graph_page(projection, id, scope, direction, offset, access.graph);
            if ancestry_only && direction == Outgoing {
                assert!(
                    page.record_routes.is_empty()
                        && page.dependents.is_empty()
                        && page.grants.is_empty()
                );
                assert!(page.links.is_empty());
            } else {
                verify_records(
                    projection,
                    id,
                    direction,
                    offset,
                    access.graph.membership_only,
                    &page,
                );
            }
            if direction == Outgoing {
                if named {
                    collect_named_awards(&page, id, &mut named_choices);
                }
                scoped_grants.extend(
                    page.links
                        .into_iter()
                        .filter(|link| link.neighbor.visit_scope.is_some()),
                );
            }
            if offset == 0 {
                result = page.decisions;
            } else {
                assert!(page.decisions.is_none());
            }
            let Some(next) = page.next_offset else {
                break;
            };
            assert!(next > offset);
            offset = next;
        }
        if ancestry_only && direction == Outgoing {
            let choices = &result.as_ref().unwrap().choices;
            assert_eq!(choices.len(), 1);
            assert_eq!(choices[0].role, ProgressionLinkRole::Pool);
            let provider = ChoiceScope::parse(scope.unwrap())
                .unwrap()
                .provider
                .unwrap();
            let native = &projection.catalog.native[id];
            // A provider is never a route to selecting itself.
            let eligible = native.iter().filter(|&k| k != &provider).count();
            assert_eq!(
                choices[0].option_count,
                (eligible > 0).then_some(eligible),
                "{id} from {provider}"
            );
        }
        *result.unwrap_or_default()
    };
    assert_eq!(
        list.available_through.choices,
        pages(Incoming).choices,
        "incoming {id} {scope:?}"
    );
    let graph = pages(Outgoing);
    assert_eq!(list.choices, graph.choices, "decisions of {id}");
    assert_eq!(list.facts, graph.facts, "facts of {id}");
    assert_eq!(list.qualifications, graph.qualifications, "terms of {id}");
    assert_eq!(
        list.direct_options, graph.direct_options,
        "inline candidates of {id}"
    );
    if let Some(row) = expected {
        let forward = &row.routes[0];
        assert!(
            list.available_through
                .choices
                .iter()
                .any(|c| c.witness == forward.id && c.visit_scope.as_deref() == scope),
            "unmatched {} → {id}",
            forward.provider
        );
        if scope.is_some() {
            for fact in &row.facts {
                assert!(
                    graph.facts.contains(fact) || graph.choices.contains(fact)
                        || scoped_grants.iter().any(|grant| {
                            grant.neighbor.subject == fact.subject
                                && grant.neighbor.visit_scope == fact.visit_scope
                                && matches!(&grant.route, ProgressionPathAccessView::Relation(relation)
                                    if matches!(&relation.kind, ProgressionPathAccessKind::Effect { outcome }
                                        if matches!(&outcome.effect, atlas_domain::Effect::Proficiency(_))))
                        }),
                    "lost {fact:?} at {id} {scope:?}"
                );
            }
        }
    }
    (graph, named_choices)
}

fn check_reverse(
    projection: &ChoiceProjection<'_>,
    row: &ProgressionAccessEntryView,
    route: &BuildRoute,
) {
    let member = key(&row.navigation.record_key);
    let binding = answer_scope(row);
    let scope = binding.as_deref();
    compare_views(projection, &member, scope, Some(row), false);
    let forward = &row.routes[0];
    assert_eq!(forward.target, row.navigation.record_key);
    assert_eq!(forward.provider, route.provider.to_string());
    assert_eq!(forward.printed_level, row.level);
    if let Some(choice) = route.decision.choice {
        let binding = ChoiceScope::parse(scope.expect("shared candidate binding")).unwrap();
        assert_eq!(binding.choice, choice);
        assert_eq!(binding.member.as_ref(), Some(&member));
        assert_eq!(binding.provider.as_ref(), Some(&route.provider));
        assert_eq!(
            binding.active(&projection.catalog).unwrap().decision,
            route.decision
        );
        assert!(
            binding
                .routes(&projection.catalog)
                .iter()
                .all(|other| other.candidates.contains(&member))
        );
    } else {
        assert!(scope.is_none());
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_published_choice_relations() {
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let catalog = &projection.catalog;
    // Enumerate checked collection witnesses independently of the focused
    // immediate read used to render and count the provider's direct rows.
    let mut spells = BTreeMap::<RecordKey, BTreeSet<RecordKey>>::new();
    for collection in reader
        .progression_pools(catalog, atlas_search::PoolQuery::All)
        .unwrap()
        .pools
        .into_values()
    {
        for offer in collection.offers {
            if offer
                .spell
                .as_ref()
                .is_some_and(|spell| spell.is_immediate())
            {
                spells
                    .entry(offer.provider)
                    .or_default()
                    .extend(offer.members);
            }
        }
    }
    assert_eq!(spells.len(), 144);
    let named = named_spell_providers(catalog);
    let providers = catalog
        .routes
        .iter()
        .map(|r| &r.provider)
        .filter(|provider| !named.contains(provider))
        .chain(spells.keys())
        .collect::<BTreeSet<_>>();
    // Keep each reader on one worker and distribute the largest catalogs.
    let mut work = providers.iter().copied().collect::<Vec<_>>();
    work.sort_by_cached_key(|provider| {
        std::cmp::Reverse(
            catalog
                .from_provider(provider)
                .map(|route| route.candidates.len())
                .sum::<usize>(),
        )
    });
    let mut checked = 0;
    let mut counts = BTreeMap::<BuildChoice, usize>::new();
    std::thread::scope(|threads| {
        let workers: Vec<_> = (0..4)
            .map(|index| {
                let keys = work
                    .iter()
                    .skip(index)
                    .step_by(4)
                    .copied()
                    .collect::<Vec<_>>();
                let spells = &spells;
                threads.spawn(move || check_providers(keys, spells, false))
            })
            .collect();
        for worker in workers {
            let (members, families) = worker.join().unwrap();
            checked += members;
            for (choice, count) in families {
                *counts.entry(choice).or_default() += count;
            }
        }
    });
    eprintln!(
        "{} families, {} providers, {checked} bidirectional memberships. {counts:?}",
        counts.len(),
        providers.len()
    );
    assert!(checked > 0);
}

fn check_providers(
    providers: Vec<&RecordKey>,
    spells: &BTreeMap<RecordKey, BTreeSet<RecordKey>>,
    is_named: bool,
) -> (usize, BTreeMap<BuildChoice, usize>) {
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let catalog = &projection.catalog;
    let mut checked = 0;
    let mut counts = BTreeMap::new();
    let generation = reader.artifact_generation().unwrap();
    for provider in providers {
        let (projected, named_choices) = compare_views(&projection, provider, None, None, is_named);
        let mut local = BTreeSet::new();
        let offers = reader
            .progression_pools(catalog, atlas_search::PoolQuery::Provider(provider))
            .unwrap();
        let mut covered = BTreeSet::new();
        let mut seen_spells = BTreeSet::new();
        for (pool, offer) in offers.from_provider(provider) {
            let local =
                matches!(&offer.source,atlas_search::PoolSource::Decision(d) if d.choice.is_none());
            let spell = offer.spell.as_ref().is_some_and(|s| s.is_immediate());
            if !(local || spell) {
                continue;
            }
            let target = progression::collections::subject(pool).unwrap();
            let link =
                projected
                    .choices
                    .iter()
                    .find(|l| {
                        l.subject == target
                            && match offer.source {
                                atlas_search::PoolSource::Spell {
                                    part, step, effect, ..
                                } => l.step.as_ref().and_then(|s| s.spell.as_ref()).is_some_and(
                                    |view| {
                                        view.address == format!("{provider}/{part}/{step}/{effect}")
                                    },
                                ),
                                _ => true,
                            }
                            && l.option_count
                                == (!offer.members.is_empty()).then_some(offer.members.len())
                    })
                    .unwrap_or_else(|| panic!("missing {pool:?} at {provider}"));
            let request = |offset| ProgressionSubjectRequest {
                key: match &target {
                    ProgressionSubject::Pool { key } | ProgressionSubject::Requirement { key } => {
                        key.clone()
                    }
                    _ => unreachable!(),
                },
                artifact_generation: generation.clone(),
                visit_scope: link.visit_scope.clone(),
                read: ProgressionSubjectRead::ChoiceOptions { offset },
            };
            let mut seen = BTreeSet::new();
            loop {
                let ProgressionSubjectResult::ChoiceOptions { page, .. } =
                    progression::collections::read(&projection, pool.clone(), &request(seen.len()))
                        .unwrap()
                else {
                    panic!()
                };
                assert_eq!(page.step, link.step);
                for entry in page.entries {
                    assert!(
                        entry
                            .routes
                            .iter()
                            .any(|r| r.provider == provider.to_string()
                                && r.target == entry.navigation.record_key)
                    );
                    assert_eq!(entry.actions[0].witness, entry.id);
                    assert!(seen.insert(key(&entry.navigation.record_key)));
                }
                let Some(next) = page.next_offset else { break };
                assert_eq!(seen.len(), next);
            }
            assert_eq!(seen, offer.members);
            checked += seen.len();
            if spell {
                seen_spells.extend(seen);
            } else {
                covered.extend(seen);
            }
        }
        assert_eq!(
            seen_spells,
            spells.get(provider).cloned().unwrap_or_default()
        );
        let mut decisions = 0;
        if provider.pack().as_str() == "classfeatures" {
            // Required class-archetype picks are scheduled by the class,
            // separately from the feature's own declared choices.
            use atlas_record::progression::access::AccessMechanism;
            let has_class = reader
                .feat_access_to(std::slice::from_ref(provider))
                .unwrap()
                .into_iter()
                .any(|entry| {
                    matches!(
                        entry.fact.mechanism,
                        AccessMechanism::ClassArchetypeEntry { .. }
                    )
                });
            let required = reader
                .feat_access_from(provider)
                .unwrap()
                .into_iter()
                .filter(|access| {
                    has_class
                        && matches!(
                            access.fact.mechanism,
                            AccessMechanism::ClassArchetypeDedication { .. }
                        )
                })
                .map(|access| access.fact.target)
                .collect::<BTreeSet<_>>();
            let mut occurrences = BTreeSet::new();
            let mut found = BTreeSet::new();
            for link in projected
                .choices
                .iter()
                .filter(|link| link.step.as_ref().is_some_and(|s| s.scheduled.is_some()))
            {
                let ProgressionSubject::Choice { key: id } = &link.subject else {
                    panic!("missing pick at {provider}")
                };
                assert!(occurrences.insert(id), "duplicate pick {id} at {provider}");
                let request = ProgressionSubjectRequest {
                    visit_scope: link.visit_scope.clone(),
                    artifact_generation: generation.clone(),
                    key: id.clone(),
                    read: ProgressionSubjectRead::ChoiceOverview { paths_only: false },
                };
                let ProgressionSubjectResult::ChoiceOverview {
                    options: Some(page),
                    ..
                } = progression::collections::slots::read(&projection, &request).unwrap()
                else {
                    panic!("missing required feat at {provider}")
                };
                assert_eq!(page.entries.len(), 1);
                assert!(page.next_offset.is_none());
                found.insert(key(&page.entries[0].navigation.record_key));
                decisions += 1;
            }
            assert_eq!(found, required, "{provider}");
        }
        for route in catalog
            .from_provider(provider)
            .filter(|r| !r.candidates.is_empty())
        {
            let Some(choice) = route.decision.choice else {
                if is_named {
                    assert_eq!(named_choices.len(), route.candidates.len(), "{provider}");
                    for target in &route.candidates {
                        let forward = &named_choices[target];
                        let Some(atlas_domain::SpellBenefit::Rule { rule }) = forward.1.spell
                        else {
                            panic!("missing spell rule {provider} → {target}")
                        };
                        assert_eq!(
                            rule.picks(),
                            Some(route.decision.picks),
                            "{provider} → {target}"
                        );
                        check_named_reverse(&projection, provider, target, forward);
                        checked += 1;
                    }
                    continue;
                }
                // Unmodified spell schools already expose their offers as
                // ordinary edges, independently of local selections.
                if route.decision.mode != Terms::Specialization || route.decision.via.is_some() {
                    if !offers.from_provider(provider).any(|(_,offer)|matches!(&offer.source,atlas_search::PoolSource::Decision(d) if d==&route.decision)) {
                        local.extend(route.candidates.iter().cloned());
                    }else{assert!(route.candidates.iter().all(|k|k==provider||covered.contains(k)),"{provider} {:?}",route.decision);}
                }
                continue;
            };
            if route.decision.mode == Terms::SpellSource && choice == BuildChoice::Deity {
                // Only the mystery is offered directly. The deity links are
                // checked at their actual point of publication below.
                assert!(!projected.choices.iter().any(|link| {
                    matches!(&link.subject,ProgressionSubject::Choice{key} if key==choice.id())
                }));
                continue;
            }
            decisions += 1;
            let (link, binding) = projected
                .choices
                .iter()
                .find_map(|link| {
                    let binding = ChoiceScope::parse(link.visit_scope.as_deref()?).ok()?;
                    (binding.choice == choice
                        && binding.active(catalog).ok()?.decision == route.decision)
                        .then_some((link, binding))
                })
                .unwrap_or_else(|| panic!("missing {provider} {:?}", route.decision));
            assert_eq!(link.option_count, Some(route.candidates.len()));
            assert_eq!(binding.provider.as_ref(), Some(provider));
            let mut children = if route.decision.mode == Terms::SpellSource {
                let child = catalog
                    .from_provider(provider)
                    .find(|r| {
                        r.decision.mode == Terms::SpellSource
                            && r.decision.choice == Some(BuildChoice::Deity)
                    })
                    .unwrap();
                projection
                    .audit_domains(child)
                    .into_iter()
                    .map(|(scope, members)| {
                        (
                            scope.encode().unwrap(),
                            (scope.prior.unwrap(), members.len()),
                        )
                    })
                    .collect::<BTreeMap<_, _>>()
            } else {
                BTreeMap::new()
            };
            let mut seen = BTreeSet::new();
            let mut read = ProgressionSubjectRead::ChoiceOverview { paths_only: false };
            loop {
                let request = ProgressionSubjectRequest {
                    visit_scope: link.visit_scope.clone(),
                    artifact_generation: generation.clone(),
                    key: choice.id().into(),
                    read,
                };
                let page = match subject(&projection, &request).unwrap() {
                    ProgressionSubjectResult::ChoiceOverview {
                        active: Some(active),
                        options: Some(page),
                        node,
                        ..
                    } => {
                        assert_eq!(active.choice.witness, link.witness);
                        assert_eq!(node.option_count, Some(route.candidates.len()));
                        page
                    }
                    ProgressionSubjectResult::ChoiceOptions { offset, page } => {
                        assert_eq!(offset, seen.len());
                        page
                    }
                    _ => panic!("missing options {provider} {choice:?}"),
                };
                for row in page.entries {
                    assert!(seen.insert(key(&row.navigation.record_key)));
                    if route.decision.mode == Terms::SpellSource {
                        let mut links=row.facts.iter().filter(|link|
                            matches!(&link.subject,ProgressionSubject::Choice { key } if key==BuildChoice::Deity.id()));
                        let link = links.next().unwrap();
                        let (parent, count) =
                            children.remove(link.visit_scope.as_ref().unwrap()).unwrap();
                        assert_eq!(parent.to_string(), row.navigation.record_key);
                        assert_eq!(link.option_count, Some(count));
                        assert!(links.next().is_none());
                    }
                    check_reverse(&projection, &row, route);
                    checked += 1;
                }
                let Some(offset) = page.next_offset else {
                    break;
                };
                assert_eq!(offset, seen.len());
                read = ProgressionSubjectRead::ChoiceOptions { offset };
            }
            assert!(children.is_empty(), "unpublished continuations {provider}");
            assert_eq!(seen, route.candidates, "{provider} {choice:?}");
            *counts.entry(choice).or_insert(0) += seen.len();
        }
        assert_eq!(
            projected
                .choices
                .iter()
                .filter(|l| l.role == ProgressionLinkRole::Decision)
                .count(),
            decisions,
            "surplus decision at {provider}"
        );
        assert_eq!(
            projected.direct_options.is_none(),
            local.is_empty(),
            "{provider}"
        );
        let mut seen = BTreeSet::new();
        let mut current = projected.direct_options;
        while let Some(page) = current {
            for row in page.entries {
                let member = key(&row.navigation.record_key);
                assert!(
                    row.routes.iter().all(|route| !matches!(
                        route.mechanism,
                        ProgressionAccessMechanismView::BuildChoice {
                            choice: Some(_),
                            ..
                        }
                    )),
                    "shared decision leaked into local options at {provider}"
                );
                if let Some(route) = catalog
                    .from_provider(provider)
                    .find(|r| r.decision.choice.is_none() && r.candidates.contains(&member))
                {
                    check_reverse(&projection, &row, route);
                } else {
                    panic!("unexpected inline member {member} at {provider}")
                }
                assert!(seen.insert(member));
                checked += 1;
            }
            let Some(offset) = page.next_offset else {
                break;
            };
            assert_eq!(offset, seen.len());
            let ProgressionResult::DirectOptions { page, .. } = project(
                &projection,
                provider,
                None,
                ProgressionResult::DirectOptions {
                    offset,
                    page: Default::default(),
                },
            ) else {
                unreachable!()
            };
            current = Some(page);
        }
        assert_eq!(seen, local, "local options at {provider}");
    }
    (checked, counts)
}

/// Count the exact same reference with and without the newly concrete
/// lasting spell alternatives. Existing named awards retain their own role.
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_lasting_spell_totals() {
    use atlas_search::{PoolKey, PoolQuery};
    use serde_json::json;
    let reader = super::super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let catalog = &projection.catalog;
    let pools = reader.progression_pools(catalog, PoolQuery::All).unwrap();
    let mut picks = BTreeMap::<RecordKey, Vec<_>>::new();
    for (key, pool) in &pools.pools {
        if !matches!(key, PoolKey::Spells(_)) {
            continue;
        }
        for offer in &pool.offers {
            if let Some(spell) = &offer.spell
                && spell.is_selection()
            {
                picks
                    .entry(offer.provider.clone())
                    .or_default()
                    .push((offer, spell));
            }
        }
    }
    assert_eq!(picks.len(), 144);
    let keys = picks.keys().cloned().collect();
    let mut before = reader.build_options(&keys).unwrap();
    let immediate = projection.immediate_spell_offers(&keys).unwrap();
    let after = projection.options_with_spells(&keys, &immediate).unwrap();
    let mut changes = vec![];
    for (key, offers) in picks {
        let prior = before.remove(&key).unwrap_or_default();
        let current = &after[&key];
        let mut expected = prior.elective.clone();
        let mut rules = vec![];
        for (offer, spell) in offers {
            if spell.is_immediate() {
                expected.extend(offer.members.iter().cloned());
            }
            rules.push(json!({
                "source":offer.source,"advancement":spell.advancement,"via":spell.via,"trigger":spell.trigger,
                "condition":spell.condition,"included_now":spell.is_immediate(),
                "members":offer.members,"conditional_members":offer.conditional_members,
            }));
        }
        assert_eq!(current.elective, expected, "{key}");
        let old = totals::destinations(catalog, &key, Some(&prior), None);
        let new = totals::destinations(catalog, &key, Some(current), None);
        let added = current
            .elective
            .difference(&prior.elective)
            .collect::<Vec<_>>();
        assert_eq!(old.total + added.len(), new.total, "{key}");
        assert_eq!(
            old.shared.keys().collect::<Vec<_>>(),
            new.shared.keys().collect::<Vec<_>>()
        );
        changes.push(json!({
            "provider":key,"before_total":old.total,"after_total":new.total,
            "before_members":prior.elective,"after_members":current.elective,"added":added,
            "shared_decisions":new.shared.keys().collect::<Vec<_>>(),"rules":rules
        }));
    }
    if let Some(path) = std::env::var_os("ATLAS_SPELL_REPORT") {
        let report = json!({
            "candidate":std::env::var("ATLAS_AUDIT_CANDIDATE").ok(),
            "generation":reader.artifact_generation().unwrap(),
            "source_fingerprint":reader.source_fingerprint(),
            "changes":changes
        });
        serde_json::to_writer_pretty(std::fs::File::create_new(path).unwrap(), &report).unwrap();
    }
}
