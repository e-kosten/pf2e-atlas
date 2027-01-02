//! Exercise both public hosts and the same typed visit reached through the list.
use super::*;
use ProgressionPathDirection::{Incoming, Outgoing};

const WIZARD: &str = "feats-srd:oQ6EZRFXbHWCx08C";
const BARD: &str = "feats-srd:dIH771mt4PcVTyAs";
const EXPANSION: &str = "feats-srd:A7ofsoPva0UtjqrX";
const LEARNED: &str = "Requires learning or discovery.";

fn list(atlas: &Atlas, key: &str) -> Box<ProgressionOverviewView> {
    let ProgressionResult::Overview(view) = atlas.record(
        key,
        None,
        ProgressionRead::Overview {
            include_entry_requirements: true,
            include_ancestry_evidence: true,
            include_first_pool: false,
            include_workspace_header: true,
        },
    ) else {
        unreachable!()
    };
    view
}

fn graph(
    atlas: &Atlas,
    key: &str,
    direction: ProgressionPathDirection,
) -> Box<ProgressionDecisionsView> {
    atlas
        .graph(key, None, direction)
        .decisions
        .unwrap_or_default()
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn graph_moves_list_acquisitions_to_rank_choices_and_keeps_the_verified_activity() {
    let atlas = Atlas::open();
    let read = |list_page| {
        let result = atlas
            .app
            .record_progression(
                ProgressionRequest {
                    record_key: "classfeatures:S6WW4Yyg4XonXGHD".into(),
                    artifact_generation: atlas.generation.clone(),
                    visit_scope: None,
                    list_page,
                    read: ProgressionRead::Graph {
                        direction: Outgoing,
                        offset: 0,
                        scope: Some(atlas_app_model::ProgressionConnectionScope::Outcomes),
                    },
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .result;
        serde_json::to_value(result).unwrap()
    };
    let mut list = read(true);
    let graph = read(false);
    let mut references = 0;
    let mut activities = 0;
    for link in list["page"]["links"].as_array_mut().unwrap() {
        let outcome = &mut link["route"]["outcome"];
        let spell = outcome.get("spell_address").is_some();
        let placement = outcome["presentation"].get_mut("spell_placement");
        assert_eq!(placement.is_some(), spell);
        if let Some(value) = placement {
            match value["kind"].as_str().unwrap() {
                "reference_only" => references += 1,
                "independent_learning" => {
                    assert_eq!(
                        value["activity"]["navigation"]["record_key"],
                        "actionspf2e:Q5iIYCFdqJFM31GW"
                    );
                    activities += 1;
                }
                "acquisition" => {
                    value["kind"] = "reference_only".into();
                    outcome["presentation"]
                        .as_object_mut()
                        .unwrap()
                        .remove("spell_display");
                }
                other => panic!("unexpected placement {other}"),
            }
        }
    }
    assert_eq!((references, activities), (2, 1));
    assert!(
        list["page"]
            .as_object_mut()
            .unwrap()
            .remove("casting")
            .is_some()
    );
    assert!(graph["page"].get("casting").is_none());
    assert_eq!(list, graph);
}

fn reverse(atlas: &Atlas, entry: &ProgressionAccessEntryView, provider: &str, notes: &[String]) {
    let key = &entry.navigation.record_key;
    let incoming = graph(atlas, key, Incoming);
    let overview = list(atlas, key);
    assert!(
        overview
            .available_through
            .choices
            .iter()
            .all(|l| l.step.as_ref().is_none_or(|s| s.spell.is_none()))
    );
    let step = entry.actions.first().unwrap();
    let scoped = atlas.graph(key, step.visit_scope.as_deref(), Incoming);
    let links = scoped.decisions.unwrap().choices;
    assert_eq!(links.len(), 1);
    let link = &links[0];
    assert_eq!(link.step.as_ref().unwrap().provider, provider);
    assert_eq!(link.witness, step.witness);
    assert!(
        overview
            .spell_lists
            .iter()
            .any(|list| list.subject == link.subject
                && list.visit_scope.is_none()
                && list.step.is_none()),
        "{key} {:?}",
        overview.spell_lists
    );
    let ProgressionResult::Overview(traced) = atlas.record(
        key,
        step.visit_scope.as_deref(),
        ProgressionRead::Overview {
            include_entry_requirements: true,
            include_ancestry_evidence: true,
            include_first_pool: false,
            include_workspace_header: true,
        },
    ) else {
        unreachable!()
    };
    assert_eq!(traced.available_through.choices, links);
    assert!(traced.spell_lists.is_empty());
    assert!(
        incoming
            .choices
            .iter()
            .any(|candidate| candidate.step.as_ref().map(|s| &s.pool)
                == link.step.as_ref().map(|s| &s.pool))
    );
    assert!(
        notes
            .iter()
            .chain(&entry.qualifications)
            .all(|note| link.qualifications.contains(note))
    );
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn lasting_spell_targets_match_both_directions_and_qualified_visits() {
    let atlas = Atlas::open();
    for (provider, count, conditional, picks, trigger) in [
        (WIZARD, 50, 0, 4, false),
        (BARD, 40, 4, 2, false),
        ("feats-srd:Pat4H0VbmApblZxc", 57, 0, 1, false),
        (EXPANSION, 40, 0, 2, false),
        ("feats-srd:SHUfHzElHZPXJFiP", 109, 0, 2, true),
        ("feats-srd:hpCBELEKGA4ynYv4", 77, 0, 2, true),
        ("feats-srd:PMckhnGYMyiwUNiL", 32, 0, 2, true),
        ("feats-srd:NSyzjkDdQU2A75mX", 104, 23, 1, true),
        ("feats-srd:0RB3f3J7gOEv3fni", 109, 49, 1, true),
        ("feats-srd:eJNzP21lFPV3zWkm", 40, 18, 1, true),
    ] {
        let view = list(&atlas, provider);
        let decisions = graph(&atlas, provider, Outgoing);
        assert_eq!(view.direct_options, decisions.direct_options, "{provider}");
        assert_eq!(view.qualifications, decisions.qualifications);
        assert_eq!(view.choices, decisions.choices);
        if matches!(provider, WIZARD | BARD) {
            assert_eq!(
                view.choices
                    .iter()
                    .filter(|l| l.role == ProgressionLinkRole::Decision)
                    .count(),
                1
            );
            let ProgressionResult::GraphRoot {
                workspace_header, ..
            } = atlas.record(provider, None, ProgressionRead::GraphRoot {})
            else {
                unreachable!()
            };
            assert_eq!(
                workspace_header.option_count,
                Some(if provider == WIZARD { 68 } else { 49 })
            );
        }
        let direct = view
            .choices
            .iter()
            .filter(|link| {
                matches!(link.subject, ProgressionSubject::Requirement { .. })
                    && link.option_count == Some(count)
            })
            .collect::<Vec<_>>();
        let link = if provider == EXPANSION {
            // Occult choices share a list but each requires a different class.
            let mut occult = direct
                .iter()
                .copied()
                .filter_map(|link| {
                    let spell = link.step.as_ref()?.spell.as_ref()?;
                    (spell.source.tradition == Some(atlas_domain::SpellTradition::Occult))
                        .then_some((link, spell.as_ref()))
                })
                .collect::<Vec<_>>();
            occult.sort_by_key(|(_, spell)| spell.class_branch.as_deref());
            let [(_, bard), (psychic, psi), (_, sorcerer)] = occult.as_slice() else {
                panic!("expected three independent occult paths");
            };
            assert_eq!(bard.class_branch.as_deref(), Some("Bard"));
            assert_eq!(psi.class_branch.as_deref(), Some("Psychic"));
            assert_eq!(sorcerer.class_branch.as_deref(), Some("Sorcerer"));
            assert_ne!(bard.condition, psi.condition);
            assert_ne!(bard.condition, sorcerer.condition);
            assert_ne!(psi.condition, sorcerer.condition);
            assert!(matches!(
                psi.source.effect,
                atlas_domain::SpellAdvancementEffect::Contribution {
                    rule: atlas_domain::SpellContribution {
                        operation: atlas_domain::SpellOperation::ChooseRepertoire {
                            learned_rank: atlas_domain::SpellRank::Cantrip,
                            ..
                        },
                        ..
                    }
                }
            ));
            *psychic
        } else {
            assert_eq!(direct.len(), 1, "{provider}");
            direct[0]
        };
        let ProgressionSubject::Requirement { key } = &link.subject else {
            unreachable!()
        };
        let scope = link.visit_scope.as_deref();
        assert!(scope.is_some());
        assert_eq!(link.option_count, Some(count));
        assert!(view.qualifications.is_empty());
        assert!(view.direct_options.is_none());
        let rules = link.qualifications.clone();
        let ProgressionSubjectResult::ChoiceOverview {
            node,
            options: Some(mut options),
            active: Some(active),
            ..
        } = atlas
            .subject(
                key,
                scope,
                ProgressionSubjectRead::ChoiceOverview { paths_only: false },
            )
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!(node.option_count, Some(count));
        assert_eq!(active.choice.qualifications, link.qualifications);
        if provider == WIZARD {
            assert_eq!(active.provider.option_count, Some(68));
        }
        let mut seen = BTreeSet::new();
        let mut learned = BTreeSet::new();
        loop {
            assert!(options.member_counts_complete);
            for entry in &options.entries {
                assert_eq!(entry.routes.len(), 1);
                let route = &entry.routes[0];
                assert!(matches!(
                    route.mechanism,
                    ProgressionAccessMechanismView::BuildChoice { choice: None, picks: n }
                        if n == picks
                ));
                assert_eq!(route.provider, provider);
                assert_eq!(route.target, entry.navigation.record_key);
                assert_eq!(route.evidence.len(), if trigger { 2 } else { 1 });
                assert!(route.evidence.iter().all(|e| e.navigation.is_some()));
                let requires_learning = entry.qualifications.iter().any(|q| q == LEARNED);
                if seen.is_empty() || (requires_learning && learned.is_empty()) {
                    reverse(&atlas, entry, provider, &rules);
                }
                assert!(seen.insert(route.target.clone()));
                if requires_learning {
                    learned.insert(route.target.clone());
                }
            }
            let Some(offset) = options.next_offset else {
                break;
            };
            assert_eq!(offset, seen.len());
            let ProgressionSubjectResult::ChoiceOptions { page: next, .. } = atlas
                .subject(key, scope, ProgressionSubjectRead::ChoiceOptions { offset })
                .unwrap()
            else {
                unreachable!()
            };
            options = next;
        }
        assert_eq!(seen.len(), count);
        assert_eq!(learned.len(), conditional);
        if provider == BARD {
            assert_eq!(
                learned,
                [
                    "09C2wvWZLCxwjINk",
                    "8bdt1TvNKzsCu9Ct",
                    "Einy9RNTGVq1kY3j",
                    "m1vKX4xxWQJXfupu"
                ]
                .into_iter()
                .map(|k| format!("spells-srd:{k}"))
                .collect()
            );
        }
        if provider == EXPANSION {
            assert!(rules.iter().any(|s| s.contains("psychic")));
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn finder_routes_use_the_actual_destination_in_both_directions() {
    let atlas = Atlas::open();
    let elf = "ancestries:PgKmsA2aKdbLU6O0";
    let overview = list(&atlas, elf);
    assert!(
        !overview
            .available_through
            .choices
            .iter()
            .any(|l| l.title == "Choose an ancestry")
    );
    let forward = graph(&atlas, elf, Outgoing);
    assert_eq!(overview.choices, forward.choices);
    assert_eq!(forward.choices.len(), 2);
    let feats = forward
        .choices
        .iter()
        .find(|l| l.title == "Elf feats")
        .unwrap();
    assert_eq!(feats.option_count, Some(50));
    assert!(matches!(feats.subject, ProgressionSubject::Pool { .. }));
    let (_, page) = atlas.pool(feats);
    let elven_lore = page
        .entries
        .iter()
        .find(|r| r.title == "Elven Lore")
        .unwrap();
    let member = &elven_lore.navigation.record_key;
    let incoming = graph(&atlas, member, Incoming);
    assert!(incoming.choices.iter().any(|l| l.subject == feats.subject));
    let back = list(&atlas, member);
    assert_eq!(back.available_through.choices, incoming.choices);
    for provider in [BARD, WIZARD, "heritages:Nd9hdX8rdYyRozw8"] {
        let o = list(&atlas, provider);
        assert!(o.direct_options.is_none(), "{provider}");
        assert!(
            o.choices
                .iter()
                .any(|l| l.role == ProgressionLinkRole::Pool)
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn book_filter_preserves_structural_offer_and_budget_even_for_empty_results() {
    let atlas = Atlas::open();
    let view = list(&atlas, "classfeatures:S6WW4Yyg4XonXGHD");
    let pick = view
        .choices
        .iter()
        .find(|link| {
            let Some(spell) = link.step.as_ref().and_then(|s| s.spell.as_ref()) else {
                return false;
            };
            spell.source.effect.pick().is_some_and(|p| p.count == 5)
        })
        .unwrap();
    assert_eq!(pick.option_count, Some(134));
    let ProgressionSubject::Requirement { key } = &pick.subject else {
        unreachable!()
    };
    for (query, expected) in [("fire", 1), ("nonexistentxyz", 0)] {
        let filtered = atlas
            .edit(
                pick.subject.clone(),
                pick.visit_scope.as_deref(),
                Some(("spell_name", Set, query)),
            )
            .unwrap();
        assert_eq!(filtered.option_count, Some(expected));
        let anchor = filtered.anchor.as_ref().unwrap();
        assert_eq!(anchor.option_count, Some(expected));
        assert_eq!(anchor.title, "Arcane spells");
        assert_eq!(anchor.qualifications, pick.qualifications);
        let ProgressionSubjectResult::ChoiceOverview {
            options,
            active: Some(active),
            ..
        } = atlas
            .subject(
                key,
                filtered.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: false },
            )
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!(active.choice.option_count, Some(expected));
        if expected == 1 {
            assert_eq!(options.unwrap().entries[0].title, "Breathe Fire");
        }
        let mut expected_spell = pick.step.as_ref().unwrap().spell.clone().unwrap();
        expected_spell.browse.as_mut().unwrap().label = "Search all candidates".into();
        expected_spell.search_all = Some(true);
        assert_eq!(
            active.choice.step.as_ref().unwrap().spell.as_ref(),
            Some(&expected_spell)
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn search_and_downstream_paths_share_the_checked_spell_domain() {
    use atlas_app_model::{
        ExactSearchRequest, SearchCriteria, SearchPageRequest, SearchResultsRequest,
    };
    let atlas = Atlas::with_metrics(true);
    let execution = ReadExecutionContext::uncancellable();
    let wizard = "classfeatures:S6WW4Yyg4XonXGHD";
    let bard = "classfeatures:fEOj0eOBe34qYdAa";
    for (provider, index, expected) in [
        (wizard, 0, 57),
        (wizard, 1, 134),
        (wizard, 5, 424),
        (wizard, 20, 848),
        (bard, 5, 353),
    ] {
        let view = list(&atlas, provider);
        let pick = &view.choices[index];
        assert_eq!(pick.option_count, Some(expected));
        let offer = pick.step.as_ref().unwrap().spell.as_ref().unwrap();
        assert_eq!(
            offer.schedule_track,
            Some(atlas_app_model::CastingTrack::Primary)
        );
        assert_eq!(
            offer.picks,
            Some(match index {
                0 => 10,
                1 => 5,
                _ => 2,
            })
        );
        use atlas_domain::SpellRank;
        assert_eq!(
            offer.learned_rank,
            Some(match (provider, index) {
                (_, 0) => SpellRank::Cantrip,
                (_, 1) => SpellRank::Exact { rank: 1 },
                (_, 20) => SpellRank::Through { maximum: 10 },
                (p, 5) if p == bard => SpellRank::Exact { rank: 3 },
                _ => SpellRank::Through { maximum: 3 },
            })
        );
        let ProgressionSubject::Requirement { key } = &pick.subject else {
            panic!()
        };
        let visit = pick.visit_scope.as_deref();
        let filter = offer.browse.as_ref().unwrap().predicate.clone();
        let mut members = BTreeSet::new();
        let mut raw = 0;
        let mut offset = 0;
        loop {
            let ProgressionSubjectResult::ChoiceOptions { page, .. } = atlas
                .subject(key, visit, ProgressionSubjectRead::ChoiceOptions { offset })
                .unwrap()
            else {
                panic!()
            };
            for e in page.entries {
                raw += usize::from(e.option_count.unwrap_or(0) > 0);
                assert!(members.insert(e.navigation.record_key));
            }
            let Some(next) = page.next_offset else { break };
            offset = next;
        }
        assert_eq!(members.len(), expected);
        let start = std::time::Instant::now();
        let ProgressionSubjectResult::SpellPaths {
            options,
            targets,
            ranks,
            total,
        } = atlas
            .subject(
                key,
                visit,
                ProgressionSubjectRead::SpellPaths {
                    offset: 0,
                    list_order: true,
                },
            )
            .unwrap()
        else {
            panic!()
        };
        let work = atlas.app.last_read_metrics();
        eprintln!(
            "paths {provider} {index}: {total}/{expected} (unqualified {raw}), {:?}, {} statements, {} bodies, {} bytes",
            start.elapsed(),
            work.sql_statements,
            work.source_body_decodes,
            serde_json::to_vec(&(&options, &targets)).unwrap().len()
        );
        assert_eq!(ranks.len(), total);
        assert!(total <= raw);
        assert_eq!(options.entries.len(), total);
        assert!(
            options
                .entries
                .iter()
                .all(|entry| members.contains(&entry.navigation.record_key)
                    && !targets[&entry.navigation.record_key].is_empty())
        );
        if provider == wizard && index == 5 {
            assert_eq!(total, 11);
            assert!(
                !targets
                    .values()
                    .flatten()
                    .any(|t| t.title == "Interweave Dispel")
            );
            assert_eq!(targets["spells-srd:sxQZ6yqTn0czJxVd"].len(), 3);
            assert!(targets.values().flatten().any(|t| t.title == "Animate Net"));
        }
        if provider == bard {
            assert!(
                targets
                    .values()
                    .flatten()
                    .any(|t| t.title == "Interweave Dispel")
            );
        }
        let mut seen = BTreeSet::new();
        let conditional = offer.conditional_candidates;
        let search = |number| {
            atlas.app.search_page(
                SearchResultsRequest {
                    include_journal_pages: Some(true),
                    include_summary_definitions: false,
                    result_detail: Default::default(),
                    connection_scope: None,
                    sort: None,
                    ranking: None,
                    search_profile: None,
                    criteria: SearchCriteria::ListRecords {
                        filter: Some(filter.clone()),
                    },
                    page: SearchPageRequest { number, size: 100 },
                    expected_artifact_generation: None,
                },
                &execution,
            )
        };
        for number in 1..=expected.div_ceil(100) {
            let start = std::time::Instant::now();
            let result = search(number as u32).unwrap();
            let work = atlas.app.last_read_metrics();
            if number <= 2 {
                eprintln!(
                    "search {index} page {number}: {:?}, {} statements, {} bodies, {} bytes",
                    start.elapsed(),
                    work.sql_statements,
                    work.source_body_decodes,
                    serde_json::to_vec(&result).unwrap().len()
                );
            }
            assert_eq!(result.page.total as usize, expected);
            for row in result.rows {
                assert!(seen.insert(row.record.record_key));
            }
        }
        assert_eq!(members, seen);
        if index == 1 {
            assert_eq!(conditional, 25)
        }
        if index == 5 && provider == wizard {
            assert_eq!(conditional, 96)
        }
        let exact = atlas
            .app
            .search_exact(
                ExactSearchRequest {
                    query: "Fireball".into(),
                    filter: Some(filter),
                    expected_artifact_generation: None,
                },
                &execution,
            )
            .unwrap();
        assert_eq!(
            exact.total,
            usize::from(members.contains("spells-srd:sxQZ6yqTn0czJxVd"))
        );
        assert!(
            atlas
                .subject(
                    key,
                    Some(&format!("{} ", visit.unwrap())),
                    ProgressionSubjectRead::ChoiceOptions { offset: 0 }
                )
                .is_err()
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn ordinary_lists_are_independent_of_offers() {
    let atlas = Atlas::with_metrics(true);
    for tradition in ["arcane", "divine", "occult", "primal"] {
        let key = format!(
            r#"{{"kind":"capability","target":{{"kind":"spell_list","tradition":"{tradition}"}}}}"#
        );
        let read = ProgressionSubjectRead::TraditionSpellPaths { offset: 0 };
        let start = std::time::Instant::now();
        let ProgressionSubjectResult::SpellPaths {
            options,
            targets,
            ranks,
            total,
        } = atlas.subject(&key, None, read.clone()).unwrap()
        else {
            panic!()
        };
        let m = atlas.app.last_read_metrics();
        eprintln!(
            "{tradition}: {total} spells, {:?}, {} statements, {} source bodies, {} bytes",
            start.elapsed(),
            m.sql_statements,
            m.source_body_decodes,
            serde_json::to_vec(&(&options, &targets, &ranks))
                .unwrap()
                .len()
        );
        assert_eq!(m.source_body_decodes, 0);
        assert!(total > 0);
        assert_eq!(options.entries.len(), total);
        assert_eq!(targets.len(), ranks.len());
        assert!(options.step.is_none());
        for row in &options.entries {
            assert!(row.member_offer.is_none() && row.actions.is_empty());
            let id = &row.navigation.record_key;
            assert_eq!(row.option_count, Some(targets[id].len()));
            assert!(targets[id].iter().all(|t| !t.requirements.is_empty()));
            assert!(ranks.contains_key(id));
        }
        let order = |entry: &atlas_app_model::ProgressionAccessEntryView| {
            use atlas_app_model::SpellPathRank;
            let id = &entry.navigation.record_key;
            let rank = match ranks[id] {
                SpellPathRank::Cantrip => None,
                SpellPathRank::Ranked { rank } => Some(rank),
            };
            (rank, entry.title.to_lowercase(), id.clone())
        };
        assert!(options.entries.iter().map(order).is_sorted(), "{tradition}");
        if tradition == "occult" {
            let path = |spell: &str, feat: &str| {
                let id = &options
                    .entries
                    .iter()
                    .find(|e| e.title == spell)
                    .unwrap()
                    .navigation
                    .record_key;
                targets[id]
                    .iter()
                    .find(|t| t.title == feat)
                    .unwrap()
                    .casting_path
                    .as_deref()
            };
            assert!(path("Light", "Wild Lights").is_some());
            assert!(path("Light", "Shining Arms").is_some());
            // Arcane Sight specifies a cantrip. Its full clause must remain visible.
            assert!(path("Detect Magic", "Arcane Sight").is_none());
            assert!(path("Illusory Disguise", "Unyielding Disguise").is_none());
            assert!(path("Summon Undead", "Reanimator Dedication").is_none());
        }
        if tradition == "arcane" {
            let dispel = options
                .entries
                .iter()
                .find(|e| e.title == "Dispel Magic")
                .unwrap();
            let effect = targets[&dispel.navigation.record_key]
                .iter()
                .find(|e| e.title == "Interweave Dispel")
                .unwrap();
            assert!(effect.casting_path.is_none());
            assert!(
                serde_json::to_string(&effect.requirements)
                    .unwrap()
                    .contains("in_repertoire")
            );
            assert_eq!(targets["spells-srd:sxQZ6yqTn0czJxVd"].len(), 3);
        }
        assert!(atlas.subject(&key, Some("stale"), read.clone()).is_err());
        assert!(
            atlas
                .subject(
                    &key,
                    None,
                    ProgressionSubjectRead::SpellPaths {
                        offset: 0,
                        list_order: true
                    }
                )
                .is_err()
        );
        assert!(atlas.subject(&format!(" {key}"), None, read).is_err());
    }
}

fn ranked(
    atlas: &Atlas,
    key: &str,
    direction: ProgressionPathDirection,
) -> Vec<ProgressionLinkView> {
    let result = atlas
        .app
        .record_progression(
            ProgressionRequest {
                record_key: key.into(),
                artifact_generation: atlas.generation.clone(),
                visit_scope: None,
                list_page: false,
                read: ProgressionRead::Graph {
                    direction,
                    offset: 0,
                    scope: None,
                },
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap()
        .result;
    let ProgressionResult::Graph { page, .. } = result else {
        panic!()
    };
    page.decisions
        .into_iter()
        .flat_map(|d| d.choices)
        .filter(|l| l.step.as_ref().is_some_and(|s| s.spell.is_some()))
        .collect::<Vec<_>>()
}

fn rank(link: &ProgressionLinkView) -> &atlas_app_model::SpellGraphRankView {
    link.step
        .as_ref()
        .unwrap()
        .spell
        .as_ref()
        .unwrap()
        .graph
        .as_ref()
        .unwrap()
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn adaptive_adept_has_one_pick_and_two_disjoint_searchable_rank_views() {
    let atlas = Atlas::open();
    let provider = "feats-srd:DBWfPOYZaupwo3rz";
    let choices = list(&atlas, provider);
    let links = ranked(&atlas, provider, Outgoing);
    assert_eq!(links.len(), 8);
    let mut lists = 0;
    for choice in &choices.choices {
        let Some(spell) = choice.step.as_ref().and_then(|s| s.spell.as_ref()) else {
            continue;
        };
        lists += 1;
        assert_eq!(spell.picks, Some(1));
        let all = searched_members(&atlas, choice)
            .into_iter()
            .map(|x| x.navigation.record_key)
            .collect::<BTreeSet<_>>();
        let mut union = BTreeSet::new();
        let mut ranks = BTreeSet::new();
        for link in &links {
            let step = link.step.as_ref().unwrap();
            if step.offer != choice.step.as_ref().unwrap().offer {
                continue;
            }
            assert!(ranks.insert(rank(link).rank));
            assert!(
                rank(link)
                    .details
                    .iter()
                    .all(|s| !s.contains("each level") && !s.contains("gain slots"))
            );
            let members = searched_members(&atlas, link);
            assert!(!members.is_empty());
            for member in members {
                assert!(union.insert(member.navigation.record_key));
            }
        }
        assert_eq!(ranks, BTreeSet::from([0, 1]));
        assert_eq!(all, union);
    }
    assert_eq!(lists, 4);
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn selected_ranks_preserve_the_caster_and_use_conditions_on_replay() {
    let atlas = Atlas::open();
    for (provider, ranks, condition) in [
        (
            "classfeatures:J2Oi9MxW2e2gjrKC",
            &[0, 1, 2, 4][..],
            "eidolon",
        ),
        ("feats-srd:UyMQ1X8KLSZvm7AT", &[0, 0, 0, 0], "wayfinder"),
        (
            "backgrounds:X1YhwDic2ugT9RuQ",
            &[0],
            "cannot cast it again until",
        ),
        ("feats-srd:XVQ0grwx919KQ6ak", &[0], "head gem"),
        ("heritages:Iaq8C3bbC9EzZhBJ", &[0], "yaoguai form"),
    ] {
        let offers = ranked(&atlas, provider, Outgoing);
        assert_eq!(
            offers.iter().map(|l| rank(l).rank).collect::<Vec<_>>(),
            ranks,
            "{provider}"
        );
        for link in offers {
            let summary = rank(&link);
            let detail = summary.details.join(" ");
            assert!(detail.contains(condition), "{provider}: {detail}");
            if condition == "eidolon" {
                assert_eq!(summary.onward, 0);
                if summary.rank == 4 {
                    assert!(
                        detail.contains("daily preparations") && detail.contains("Contingency"),
                        "{detail}"
                    );
                }
            } else {
                assert!(detail.contains("at will"), "{detail}");
            }
            let ProgressionSubjectResult::ChoiceOverview {
                active: Some(current),
                ..
            } = atlas
                .subject(
                    id(&link.subject),
                    link.visit_scope.as_deref(),
                    ProgressionSubjectRead::ChoiceOverview { paths_only: true },
                )
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(rank(&current.choice), summary);
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn incoming_ranks_keep_equivalent_providers_and_omit_terminal_list_members() {
    let atlas = Atlas::open();
    // Ignition retains exact awards, but no outgoing prerequisite path.
    assert!(ranked(&atlas, "spells-srd:6DfLZBl8wKIV03Iq", Incoming).is_empty());
    let light = ranked(&atlas, "spells-srd:WBmvzNDfpwka3qT4", Incoming);
    for provider in ["feats-srd:jNDjLsqpq13RqzD4", "feats-srd:Pat4H0VbmApblZxc"] {
        assert!(
            light
                .iter()
                .any(|l| l.step.as_ref().unwrap().provider == provider)
        );
    }
    for link in light {
        rank(&link);
        let view = atlas
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: true },
            )
            .unwrap();
        assert!(matches!(
            view,
            ProgressionSubjectResult::ChoiceOverview {
                active: Some(_),
                ..
            }
        ));
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn graph_rank_visits_preserve_the_source_and_learning_rank() {
    let atlas = Atlas::with_metrics(true);
    let read = |key: &str, direction| ranked(&atlas, key, direction);
    let wizard = read("classfeatures:S6WW4Yyg4XonXGHD", Outgoing);
    let bard = read("classfeatures:fEOj0eOBe34qYdAa", Outgoing);
    let dedication = read(WIZARD, Outgoing);
    assert_eq!(
        rank(&dedication[0]).label,
        "Choose 4 common arcane cantrips"
    );
    assert_eq!(rank(&wizard[0]).label, "Arcane cantrips");
    let expansion = read(EXPANSION, Outgoing);
    let mut branches = expansion
        .iter()
        .map(|link| {
            let spell = link.step.as_ref().unwrap().spell.as_ref().unwrap();
            let class = spell.class_branch.as_deref().unwrap();
            assert_eq!(rank(link).timing, format!("{class} · Level 2"));
            (class, spell.tradition_branch.as_deref())
        })
        .collect::<Vec<_>>();
    branches.sort_unstable();
    assert_eq!(
        branches,
        [
            ("Bard", None),
            ("Oracle", None),
            ("Psychic", None),
            ("Sorcerer", Some("Arcane")),
            ("Sorcerer", Some("Divine")),
            ("Sorcerer", Some("Occult")),
            ("Sorcerer", Some("Primal")),
        ]
    );
    let studious = read("feats-srd:jNDjLsqpq13RqzD4", Outgoing);
    assert!(
        rank(&studious[0])
            .details
            .iter()
            .any(|detail| detail.contains("at will as an innate spell"))
    );
    for (key, condition) in [
        ("feats-srd:tY9OothqtV3vMQUe", "deals damage"),
        (
            "heritages:By1y7HCfVPgX2GmI",
            "deals no damage or other direct harm",
        ),
    ] {
        let offers = read(key, Outgoing);
        let details = rank(&offers[0]).details.join(" ");
        assert!(
            details.contains("at will") && details.contains(condition),
            "{key}: {details}"
        );
    }
    assert_ne!(expansion[0].witness, expansion[1].witness);
    let ProgressionResult::GraphRoot {
        workspace_header, ..
    } = atlas
        .app
        .record_progression(
            ProgressionRequest {
                record_key: "classfeatures:S6WW4Yyg4XonXGHD".into(),
                artifact_generation: atlas.generation.clone(),
                visit_scope: None,
                list_page: false,
                read: ProgressionRead::GraphRoot {},
            },
            &ReadExecutionContext::uncancellable(),
        )
        .unwrap()
        .result
    else {
        panic!()
    };
    assert_eq!(workspace_header.option_count, None);
    assert_eq!(wizard.len(), 11);
    for (offer, later) in [(&wizard[1], "From level 2"), (&bard[3], "At level 6")] {
        assert!(offer.qualifications.iter().any(|line| line.contains(later)));
        assert!(offer.qualifications.contains(&rank(offer).timing));
        assert!(
            rank(offer)
                .details
                .iter()
                .all(|d| offer.qualifications.contains(d))
        );
    }
    assert_eq!(
        wizard.iter().map(|l| rank(l).onward).collect::<Vec<_>>(),
        [6, 6, 3, 2, 2, 2, 0, 0, 0, 0, 0]
    );
    assert_eq!(wizard[3].option_count, Some(134));
    assert_eq!(wizard[6].option_count, Some(65));
    assert_eq!(bard[3].option_count, Some(353));
    assert_eq!(rank(&bard[3]).onward, 9);
    for link in [&wizard[3], &bard[3]] {
        let ProgressionSubjectResult::ChoiceOverview {
            node,
            options: Some(options),
            active: Some(active),
            ..
        } = atlas
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: false },
            )
            .unwrap()
        else {
            panic!()
        };
        let browse = |l: &ProgressionLinkView| {
            l.step
                .as_ref()
                .unwrap()
                .spell
                .as_ref()
                .unwrap()
                .browse
                .as_ref()
                .unwrap()
                .predicate
                .clone()
        };
        let predicate = node.spell_search.as_ref().unwrap().predicate.clone();
        assert_eq!(predicate, browse(link));
        assert_eq!(predicate, browse(&active.choice));
        assert_eq!(
            &predicate,
            &options
                .step
                .as_ref()
                .unwrap()
                .spell
                .as_ref()
                .unwrap()
                .browse
                .as_ref()
                .unwrap()
                .predicate
        );
        let members = search_keys(&atlas, predicate, link.option_count.unwrap());
        if std::ptr::eq(link, &wizard[3]) {
            assert!(members.iter().any(|s| s == "spells-srd:sxQZ6yqTn0czJxVd"));
        }
    }
    let third = &wizard[3];
    let ProgressionSubjectResult::ChoiceOverview {
        active, sources, ..
    } = atlas
        .subject(
            id(&third.subject),
            third.visit_scope.as_deref(),
            ProgressionSubjectRead::ChoiceOverview { paths_only: true },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(rank(third).timing, "From level 5");
    assert!(
        rank(third)
            .details
            .iter()
            .any(|d| d.contains("shared across ranks 1–3"))
    );
    assert!(rank(&bard[3]).details.iter().any(|d| d.contains("level 6")));
    for name in [
        "Wizard Spellcasting",
        "Basic Wizard Spellcasting",
        "Magus Spellcasting",
        "Witch Spellcasting",
        "Sorcerer Spellcasting",
    ] {
        assert!(
            sources.entries.iter().any(|e| e.provider.label == name),
            "{name}"
        );
    }
    assert!(sources.entries.iter().all(|e| rank(&e.choice).rank == 3));
    assert_eq!(active.unwrap().choice.witness, third.witness);
    let basic = sources
        .entries
        .iter()
        .find(|e| {
            e.provider.label == "Basic Wizard Spellcasting" && e.choice.option_count == Some(95)
        })
        .unwrap();
    assert_eq!(rank(&basic.choice).timing, "Rank-3 slot · Normally level 8");
    assert_eq!(rank(&atlas.follow(third).anchor.unwrap()), rank(third));
    for (link, n) in [
        (third, 134),
        (&basic.choice, 95),
        (&wizard[6], 65),
        (&bard[3], 353),
    ] {
        assert_eq!(searched_members(&atlas, link).len(), n);
    }
    for (name, count) in [("Fireball", 1), ("nonexistentxyz", 0)] {
        let edited = atlas
            .edit(
                third.subject.clone(),
                third.visit_scope.as_deref(),
                Some(("spell_name", Set, name)),
            )
            .unwrap();
        let anchor = edited.anchor.unwrap();
        let ProgressionSubjectResult::ChoiceOverview {
            node,
            active: Some(current),
            sources,
            ..
        } = atlas
            .subject(
                id(&third.subject),
                edited.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: true },
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(node.option_count, Some(count));
        assert_eq!(current.choice.option_count, Some(count));
        assert_eq!(rank(&current.choice).onward, count);
        assert!(rank(&current.choice).details.contains(&format!(
            "Filtered to {count} of 134 candidates by the original link."
        )));
        assert_eq!(anchor.step, current.choice.step);
        assert_eq!(anchor.qualifications, current.choice.qualifications);
        assert!(
            anchor
                .qualifications
                .iter()
                .any(|q| q.contains("of 134 candidates"))
        );
        assert_eq!(atlas.follow(&anchor).anchor.unwrap(), anchor);
        let spell = anchor.step.unwrap().spell.unwrap();
        assert_eq!(spell.structural_count, 134);
        assert_eq!(
            pool_members(&atlas, third, spell.offer_scope.as_deref()).len(),
            count
        );
        assert!(sources.entries.iter().any(|s| s.choice == current.choice));
        assert!(
            sources
                .entries
                .iter()
                .any(|s| s.choice.option_count == Some(95) && rank(&s.choice).onward == 2)
        );
    }
    let ProgressionSubjectResult::ChoiceOverview {
        sources,
        active: Some(current),
        ..
    } = atlas
        .subject(
            id(&wizard[6].subject),
            wizard[6].visit_scope.as_deref(),
            ProgressionSubjectRead::ChoiceOverview { paths_only: true },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(rank(&current.choice).onward, 0);
    assert!(sources.entries.contains(&current));
    assert!(sources.entries.iter().all(|source| {
        rank(&source.choice).rank == 6
            && (source == current.as_ref() || rank(&source.choice).onward > 0)
    }));
    // Expert Bard (rank 6) and Master Bard (7–8) have no onward
    // spells at the printed rank. The class can learn lower ranks heightened.
    for pick in &bard[6..=8] {
        let ProgressionSubjectResult::ChoiceOverview {
            sources,
            active: Some(current),
            ..
        } = atlas
            .subject(
                id(&pick.subject),
                pick.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: true },
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(rank(&current.choice).onward > 0);
        assert!(sources.entries.contains(current.as_ref()));
        assert!(
            sources
                .entries
                .iter()
                .any(|s| s.provider.label == "Psychic Spellcasting")
        );
        assert!(
            sources
                .entries
                .iter()
                .all(|s| rank(&s.choice).rank == rank(pick).rank && rank(&s.choice).onward > 0)
        );
        assert_eq!(sources.next_offset, None);
    }
    let stale = third
        .visit_scope
        .as_ref()
        .unwrap()
        .replace(r#""graph_rank":3"#, r#""graph_rank":4"#);
    assert!(
        atlas
            .subject(
                id(&third.subject),
                Some(&stale),
                ProgressionSubjectRead::SpellPaths {
                    offset: 0,
                    list_order: false
                }
            )
            .is_err()
    );
    let ProgressionSubjectResult::SpellPaths { options, .. } = atlas
        .subject(
            id(&third.subject),
            third.visit_scope.as_deref(),
            ProgressionSubjectRead::SpellPaths {
                offset: 0,
                list_order: false,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    for member in options.entries {
        let reverse = read(&member.navigation.record_key, Incoming);
        assert!(
            reverse
                .iter()
                .any(|l| l.step.as_ref().unwrap().pool == third.step.as_ref().unwrap().pool)
        );
        assert_eq!(
            reverse
                .iter()
                .filter(|l| rank(l).provider == rank(third).provider)
                .count(),
            1
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn divine_access_uses_the_prior_mystery_and_never_reuses_a_worship_offer() {
    use ProgressionSubjectRead::ChoiceMembers;
    let atlas = Atlas::open();
    let access = "classfeatures:iwAzV1IlQ2pMHQoB";
    let mystery = "classfeatures:GTSvbFb36InvuH0w";
    let moloch = "deities:g1VxllMjs2YRIJAm";
    let choices = list(&atlas, access).choices.clone();
    let root = choices
        .iter()
        .find(|l| matches!(&l.subject,ProgressionSubject::Choice{key} if key=="oracle-mystery"))
        .unwrap();
    assert!(
        !choices
            .iter()
            .any(|l| matches!(&l.subject,ProgressionSubject::Choice{key} if key=="deity"))
    );
    let ProgressionSubjectResult::ChoiceMembers { page, .. } = atlas
        .subject(
            "oracle-mystery",
            root.visit_scope.as_deref(),
            ChoiceMembers {
                members: vec![mystery.into()],
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let next = page.entries[0]
        .facts
        .iter()
        .find(|l| matches!(&l.subject,ProgressionSubject::Choice{key} if key=="deity"))
        .unwrap();
    let scope = next.visit_scope.as_deref().unwrap();
    let read = |value: &str| {
        atlas.subject(
            "deity",
            Some(value),
            ChoiceMembers {
                members: vec![moloch.into()],
            },
        )
    };
    let ProgressionSubjectResult::ChoiceMembers { page, .. } = read(scope).unwrap() else {
        panic!()
    };
    assert!(
        page.entries[0]
            .qualifications
            .iter()
            .any(|t| t.contains("fire"))
    );
    let reverse = list(&atlas, moloch);
    let reverse_link = reverse
        .available_through
        .choices
        .iter()
        .find(|l| l.title.contains("Divine Access") && l.title.contains("Flames"))
        .unwrap();
    assert_eq!(
        reverse_link.role,
        atlas_app_model::ProgressionLinkRole::Decision
    );
    assert!(matches!(
        read(reverse_link.visit_scope.as_deref().unwrap()).unwrap(),
        ProgressionSubjectResult::ChoiceMembers { .. }
    ));
    let ProgressionResult::Graph { page, .. } = atlas.record(
        moloch,
        reverse_link.visit_scope.as_deref(),
        ProgressionRead::Graph {
            direction: Outgoing,
            offset: 0,
            scope: Some(atlas_app_model::ProgressionConnectionScope::DeclaredGrants),
        },
    ) else {
        panic!()
    };
    let mut budgets = std::collections::BTreeSet::new();
    assert_eq!(page.links.len(), 3);
    for (link, (name, term)) in page.links.iter().zip([
        ("Breathe Fire", "Already granted"),
        ("Acid Storm", "level 11"),
        ("Fiery Body", "level 13"),
    ]) {
        assert_eq!(link.neighbor.label, name);
        let atlas_app_model::ProgressionPathAccessView::Access(r) = &link.route else {
            panic!()
        };
        assert!(
            r.notes.iter().any(|n| n.contains(term)),
            "{name}: {:?}",
            r.notes
        );
        use atlas_domain::SpellAdmission;
        let award = r.award.as_ref().unwrap();
        let admission = award
            .spell_selection
            .as_ref()
            .unwrap()
            .admission
            .as_ref()
            .unwrap();
        match admission {
            SpellAdmission::AlreadyGranted { provider } => {
                assert_eq!(name, "Breathe Fire");
                assert_eq!(provider.to_string(), mystery);
            }
            SpellAdmission::Repertoire { level, .. } => assert_eq!(term, format!("level {level}")),
            SpellAdmission::Unresolved => panic!("missing {name} timing"),
        }
        budgets.insert(award.spell_budget.as_ref().unwrap());
    }
    assert_eq!(budgets.len(), 1);
    assert!(read(&scope.replace(mystery, access)).is_err());
    assert!(read(&scope.replace(access, mystery)).is_err());
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn mixed_spell_paths_keep_off_list_candidates_in_order() {
    let atlas = Atlas::open();
    let links = list(&atlas, "classfeatures:gWcN75VNpSZ4FqNb")
        .choices
        .clone();
    for (branch, size) in [("Primal", 46), ("Primal · Fey", 52)] {
        let mut checked = 0;
        for link in &links {
            let Some(spell) = link.step.as_ref().and_then(|s| s.spell.as_ref()) else {
                continue;
            };
            if spell.tradition_branch.as_deref() != Some(branch) {
                continue;
            }
            if checked == 0 {
                assert_eq!(spell.structural_count, size);
            }
            let ProgressionSubjectResult::SpellPaths {
                options,
                total,
                ranks,
                targets,
            } = atlas
                .subject(
                    id(&link.subject),
                    link.visit_scope.as_deref(),
                    ProgressionSubjectRead::SpellPaths {
                        offset: 0,
                        list_order: true,
                    },
                )
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(options.entries.len(), total);
            assert!(options.next_offset.is_none());
            let ordered: Vec<_> = options
                .entries
                .iter()
                .map(|entry| {
                    let id = &entry.navigation.record_key;
                    assert!(!targets[id].is_empty());
                    let rank = match ranks[id] {
                        atlas_app_model::SpellPathRank::Cantrip => 0,
                        atlas_app_model::SpellPathRank::Ranked { rank } => rank,
                    };
                    (rank, entry.title.to_lowercase(), id)
                })
                .collect();
            assert!(
                ordered.windows(2).all(|w| w[0] < w[1]),
                "{branch}: {ordered:?}"
            );
            checked += 1;
            if checked == 2 {
                break;
            }
        }
        assert_eq!(checked, 2);
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn one_time_innate_ranges_keep_lower_ranks_and_their_casting_terms() {
    use atlas_app_model::ExactSearchRequest;
    let atlas = Atlas::with_metrics(true);
    for (provider, ceilings) in [
        ("feats-srd:kIIcgcc5SWFkyiBj", &[3][..]), // Transcendent Realization
        ("feats-srd:AYXqqeLSqCYhgUY7", &[1, 2, 5, 6][..]), // Core Attunement
    ] {
        let offers = ranked(&atlas, provider, Outgoing);
        assert_eq!(
            offers.iter().map(|l| rank(l).rank).collect::<Vec<_>>(),
            ceilings
        );
        for offer in offers {
            let summary = rank(&offer);
            let details = summary.details.join(" ");
            assert!(!details.contains("each level"), "{details}");
            assert!(details.contains("once per day"), "{details}");
            if summary.rank > 1 {
                assert!(
                    summary
                        .label
                        .starts_with(&format!("Ranks 1–{} ", summary.rank))
                );
            }
            if summary.rank == 3 {
                assert!(details.contains("heighten to rank 3"), "{details}");
            }
            assert_eq!(details.contains("enhancement"), summary.rank >= 5);
            let spell = offer.step.as_ref().unwrap().spell.as_ref().unwrap();
            let result = atlas
                .app
                .search_exact(
                    ExactSearchRequest {
                        query: "Fear".into(),
                        filter: Some(spell.browse.as_ref().unwrap().predicate.clone()),
                        expected_artifact_generation: None,
                    },
                    &ReadExecutionContext::uncancellable(),
                )
                .unwrap();
            assert_eq!(result.total, 1, "rank-1 Fear must qualify for {summary:?}");
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn attack_cantrips_and_existing_casting_are_entry_choices() {
    use atlas_domain::{SpellChange, SpellTrigger};
    let atlas = Atlas::with_metrics(true);
    for (provider, traditions, existing) in [
        ("feats-srd:L1gD3VMD5X9JNJzE", 2, 2), // Beast Gunner
        ("feats-srd:oyLkqhDGwGGj40ME", 4, 0), // Eldritch Archer
    ] {
        let (mut prepared, mut spontaneous) = (0, 0);
        let mut attacks = 0;
        for link in ranked(&atlas, provider, Outgoing) {
            let Some(spell) = link.step.as_ref().and_then(|s| s.spell.as_ref()) else {
                continue;
            };
            let Some(summary) = spell.graph.as_ref().filter(|g| g.rank == 0) else {
                continue;
            };
            let Some(rule) = spell.source.effect.pick() else {
                continue;
            };
            let attack = rule.filter == atlas_domain::SpellListFilter::SpellAttack;
            assert_eq!(
                summary.details.iter().any(|s| s.contains("spell attack")),
                attack
            );
            if rule.trigger == SpellTrigger::PriorSlotCasting {
                assert!(!attack);
                match rule.change {
                    SpellChange::Preparation => prepared += 1,
                    SpellChange::Repertoire => spontaneous += 1,
                    _ => panic!("{rule:?}"),
                }
            }
            if rule.change == SpellChange::Preparation {
                assert!(summary.details.iter().any(|s| s.contains("in addition")));
            }
            attacks += usize::from(attack);
        }
        assert_eq!(attacks, traditions);
        assert_eq!((prepared, spontaneous), (existing, existing));
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn delayed_basic_benefits_keep_the_threshold_without_backdating_the_offer() {
    use atlas_domain::{Advancement, Effect, SpellAdvancementEffect};
    let atlas = Atlas::with_metrics(true);
    for (provider, traditions) in [
        ("feats-srd:gtHTr77BkK4CckEH", 2), // Beast Gunner
        ("feats-srd:5MG4dBTsFZVbHcX7", 4), // Eldritch Archer
    ] {
        let list = atlas.graph(provider, None, Outgoing);
        let mut slots = 0;
        let mut signatures = 0;
        for link in &list.links {
            let ProgressionPathAccessView::Relation(route) = &link.route else {
                continue;
            };
            let Some(outcome) = route.outcome() else {
                continue;
            };
            let Effect::Advancement(change) = &outcome.effect else {
                continue;
            };
            let Advancement::Spell(spell) = change.as_ref() else {
                continue;
            };
            if spell.level != Some(6) {
                continue;
            }
            assert_eq!(route.level, Some(8));
            match spell.effect {
                SpellAdvancementEffect::SpellSlot { rank: 2, .. } => {
                    assert!(matches!(&outcome.presentation.spell_placement,
                        Some(atlas_app_model::SpellPlacement::SlotSchedule { timing, .. }) if timing == "8"));
                    slots += 1;
                }
                SpellAdvancementEffect::SignatureSpell { .. } => signatures += 1,
                _ => panic!("{spell:?}"),
            }
        }
        assert_eq!((slots, signatures), (traditions, traditions));
        for choices in [
            list.decisions.unwrap().choices,
            ranked(&atlas, provider, Outgoing),
        ] {
            let mut checked = 0;
            for offer in choices {
                let Some(spell) = offer.step.as_ref().and_then(|s| s.spell.as_ref()) else {
                    continue;
                };
                if spell.trigger.as_ref().and_then(|s| s.level) != Some(6) {
                    continue;
                }
                checked += 1;
                assert_eq!(spell.scheduled_level, Some(8));
                let notes = offer.qualifications.join(" ");
                assert!(
                    notes.contains("at level 8") && notes.contains("earlier milestones"),
                    "{notes}"
                );
                if let Some(summary) = &spell.graph {
                    assert_eq!(summary.timing, "Rank-2 slot · Earliest level 8");
                    assert!(
                        summary
                            .details
                            .iter()
                            .any(|s| s.contains("earlier milestones"))
                    );
                }
            }
            assert_eq!(checked, traditions);
        }
    }
}

pub(super) fn pool_members(
    atlas: &Atlas,
    link: &ProgressionLinkView,
    scope: Option<&str>,
) -> Vec<ProgressionAccessEntryView> {
    let mut offset = 0;
    let mut entries = vec![];
    loop {
        let ProgressionSubjectResult::ChoiceOptions { page, .. } = atlas
            .subject(
                id(&link.subject),
                scope,
                ProgressionSubjectRead::ChoiceOptions { offset },
            )
            .unwrap()
        else {
            panic!()
        };
        entries.extend(page.entries);
        let Some(next) = page.next_offset else { break };
        assert!(next > offset, "stalled spell options at {offset}");
        offset = next;
    }
    entries
}

pub(super) fn searched_members(
    atlas: &Atlas,
    link: &ProgressionLinkView,
) -> Vec<ProgressionAccessEntryView> {
    let spell = link.step.as_ref().unwrap().spell.as_ref().unwrap();
    let mut members = search_keys(
        atlas,
        spell.browse.as_ref().unwrap().predicate.clone(),
        spell.structural_count,
    );
    let options = pool_members(
        atlas,
        link,
        spell.offer_scope.as_deref().or(link.visit_scope.as_deref()),
    );
    let mut expected: Vec<_> = options
        .iter()
        .map(|o| o.navigation.record_key.clone())
        .collect();
    expected.sort();
    members.sort();
    assert_eq!(members, expected);
    options
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn dirge_search_and_graph_keep_initial_and_level_up_conditions_separate() {
    use atlas_domain::{SpellChange, SpellRank, SpellTrigger};
    let atlas = Atlas::open();
    let provider = "classfeatures:1qt9KS6pCqXK8NQd";
    for links in [
        list(&atlas, provider).choices,
        ranked(&atlas, provider, Outgoing),
    ] {
        let mut seen = BTreeSet::new();
        for link in &links {
            let Some(spell) = link.step.as_ref().and_then(|s| s.spell.as_ref()) else {
                continue;
            };
            let Some(rule) = spell.source.effect.pick() else {
                continue;
            };
            if rule.change != SpellChange::Dirge
                || !matches!(
                    rule.learned_rank,
                    SpellRank::Exact { rank: 1 } | SpellRank::Through { maximum: 1 }
                )
            {
                continue;
            }
            let later = rule.trigger == SpellTrigger::Level;
            assert!(seen.insert(later));
            let clause = spell.access_qualification.as_deref().unwrap();
            assert_eq!(clause.contains("Learn a Spell"), later);
            if let Some(graph) = &spell.graph {
                assert!(graph.details.iter().any(|detail| detail == clause));
            }
            let required = if later {
                "Requires both access to this spell and successful use of Learn a Spell."
            } else {
                "Requires access to this spell."
            };
            assert!(spell.conditional_candidates > 0);
            let qualified = searched_members(&atlas, link)
                .into_iter()
                .filter(|member| member.qualifications.iter().any(|q| q == required))
                .count();
            assert_eq!(qualified, spell.conditional_candidates);
        }
        assert_eq!(seen.len(), 2);
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn repertoire_gifts_survive_the_initial_list_and_graph_search_predicates() {
    let atlas = Atlas::open();
    use atlas_domain::SpellTradition::{Divine, Occult, Primal};
    let psychic = "feats-srd:ePKe13FzKWaQqLo6";
    for (provider, tradition, rank, target, required) in [
        (
            "feats-srd:AvfswILmh3BwNbyR",
            Primal,
            2,
            "spells-srd:b515AZlB0sridKSq",
            "Nymph",
        ),
        (
            psychic,
            Occult,
            1,
            "spells-srd:y6rAdMK6EFlV6U0t",
            "The Oscillating Wave",
        ),
        (
            psychic,
            Occult,
            2,
            "spells-srd:ZxHC7V7HtjUsB8zH",
            "The Oscillating Wave",
        ),
        (
            psychic,
            Occult,
            3,
            "spells-srd:sxQZ6yqTn0czJxVd",
            "The Oscillating Wave",
        ),
        (
            "feats-srd:7ycF0fgSw1ovUPit",
            Divine,
            3,
            "spells-srd:sxQZ6yqTn0czJxVd",
            "Flames",
        ),
    ] {
        for links in [
            list(&atlas, provider).choices,
            ranked(&atlas, provider, Outgoing),
        ] {
            let (link, spell) = links
                .iter()
                .find_map(|link| {
                    use atlas_domain::SpellAdvancementEffect::SpellSlot;
                    let spell = link.step.as_ref()?.spell.as_ref()?;
                    let trigger = spell.trigger.as_ref()?;
                    (spell.source.tradition == Some(tradition)
                        && matches!(trigger.effect, SpellSlot { rank: slot, .. } if slot == rank))
                    .then_some((link, spell))
                })
                .expect("matching archetype rank");
            {
                let mut seen = BTreeSet::new();
                let mut found = false;
                for member in searched_members(&atlas, link) {
                    if member.navigation.record_key == target {
                        found = true;
                        assert!(
                            spell
                                .exceptions
                                .iter()
                                .any(|e| e.record_key.to_string() == target
                                    && e.qualification.contains(required))
                        );
                        assert!(
                            member.qualifications.iter().any(|q| q.contains(required)),
                            "{:?}",
                            member.qualifications
                        );
                        let reverse =
                            atlas.graph(target, member.actions[0].visit_scope.as_deref(), Incoming);
                        let sources = reverse.decisions.unwrap().choices;
                        assert_eq!(sources.len(), 1);
                        assert_eq!(sources[0].step.as_ref().unwrap().provider, provider);
                    }
                    assert!(seen.insert(member.navigation.record_key));
                }
                assert!(found, "{target} from {required} in {provider}");
                assert_eq!(seen.len(), spell.structural_count);
            }
        }
    }
}

fn search_keys(
    atlas: &Atlas,
    predicate: atlas_domain::QueryPredicate,
    count: usize,
) -> Vec<String> {
    use atlas_app_model::{SearchCriteria, SearchPageRequest, SearchResultsRequest};
    let filter = Some(predicate);
    let mut members = Vec::new();
    for page in 1..=count.div_ceil(100).max(1) {
        let result = atlas
            .app
            .search_page(
                SearchResultsRequest {
                    include_journal_pages: Some(true),
                    include_summary_definitions: false,
                    result_detail: Default::default(),
                    connection_scope: None,
                    sort: None,
                    ranking: None,
                    search_profile: None,
                    criteria: SearchCriteria::ListRecords {
                        filter: filter.clone(),
                    },
                    page: SearchPageRequest {
                        number: page as u32,
                        size: 100,
                    },
                    expected_artifact_generation: None,
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap();
        assert_eq!(result.page.total as usize, count);
        members.extend(result.rows.into_iter().map(|r| r.record.record_key));
    }
    assert_eq!(members.len(), count);
    assert_eq!(
        members.iter().collect::<BTreeSet<_>>().len(),
        count,
        "repeated Search result"
    );
    members
}

// Check the public Search reader against the actual pool in the same
// publication. Reuse results for repeated levels with identical predicates.
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn every_open_spell_filter_matches_its_members_across_pages() {
    use crate::progression::{
        collections::spells::scoped_search, qualification_audit::audit_reader,
    };
    use atlas_domain::{Advancement, SpellRank, SpellTradition::*};
    use atlas_search::{BuildCatalog, PoolKey, PoolQuery};
    let atlas = Atlas::open();
    let reader = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let mut by_query = BTreeMap::new();
    let mut gift_domains = BTreeMap::new();
    let mut checked = 0;
    for tradition in [Arcane, Divine, Occult, Primal] {
        let key = PoolKey::Spells(tradition);
        let pools = reader
            .progression_pools(&BuildCatalog::default(), PoolQuery::Pool(&key))
            .unwrap();
        let pool = &pools.pools[&key];
        for offer in &pool.offers {
            let Some(spell) = &offer.spell else { continue };
            let Advancement::Spell(source) = &spell.advancement else {
                continue;
            };
            let Some(rule) = source.effect.pick() else {
                panic!("untyped spell offer")
            };
            let mut cases = vec![(None, offer.members.clone())];
            match rule.learned_rank {
                SpellRank::Through { maximum } if rule.adds_each_level() => {
                    cases.push((
                        Some(maximum),
                        offer
                            .members
                            .iter()
                            .filter(|m| pool.level(m) == Some(maximum))
                            .cloned()
                            .collect(),
                    ));
                }
                SpellRank::CantripOrFirst => {
                    // A cantrip's catalog level is also 1. Intersect with the
                    // independent tradition list before comparing either slice.
                    let cantrips = reader.tradition_cantrips(tradition).unwrap();
                    cases.push((
                        Some(0),
                        offer.members.intersection(&cantrips).cloned().collect(),
                    ));
                    cases.push((
                        Some(1),
                        offer.members.difference(&cantrips).cloned().collect(),
                    ));
                }
                SpellRank::Exact { rank } => cases.push((Some(rank), offer.members.clone())),
                SpellRank::Cantrip => cases.push((Some(0), offer.members.clone())),
                SpellRank::Through { maximum } => {
                    cases.push((Some(maximum), offer.members.clone()))
                }
                _ => panic!("unknown pick rank"),
            }
            for (rank, members) in cases {
                let action = scoped_search(&key, offer, &Default::default(), rank).unwrap();
                let query = serde_json::to_string(&action.predicate).unwrap();
                let found = by_query.entry(query).or_insert_with(|| {
                    search_keys(&atlas, action.predicate, members.len())
                        .into_iter()
                        .collect::<BTreeSet<_>>()
                });
                let expected = members
                    .iter()
                    .map(ToString::to_string)
                    .collect::<BTreeSet<_>>();
                assert_eq!(&expected, found, "{}", offer.provider);
                checked += 1;
            }
            if rule.filter.includes_repertoire_gifts() {
                let group = format!("{:?}/{tradition:?}/{:?}", rule.filter, rule.learned_rank);
                let extra = spell
                    .gifts
                    .iter()
                    .filter(|(_, g)| g.iter().any(|e| e.off_list))
                    .map(|(k, _)| k.clone())
                    .collect::<BTreeSet<_>>();
                if let Some(first) = gift_domains.insert(group, extra.clone()) {
                    assert_eq!(first, extra)
                }
            }
        }
    }
    eprintln!(
        "Checked {checked} offers/ranks, {} predicates, {} gift domains",
        by_query.len(),
        gift_domains.len()
    );
    assert_eq!(gift_domains.len(), 52);
    assert_eq!(gift_domains.values().map(|x| x.len()).sum::<usize>(), 74);
    assert_eq!(
        gift_domains
            .values()
            .flatten()
            .collect::<BTreeSet<_>>()
            .len(),
        65
    );
}
