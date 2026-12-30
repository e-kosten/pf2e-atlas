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
fn only_list_reads_place_spell_effects_and_link_the_verified_activity() {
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
        let placement = outcome["presentation"]
            .as_object_mut()
            .unwrap()
            .remove("spell_placement");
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
                "acquisition" => (),
                other => panic!("unexpected placement {other}"),
            }
        }
    }
    assert_eq!((references, activities), (2, 1));
    assert_eq!(list, graph);
}

fn reverse(atlas: &Atlas, entry: &ProgressionAccessEntryView, provider: &str, notes: &[String]) {
    let key = &entry.navigation.record_key;
    let incoming = graph(atlas, key, Incoming);
    assert_eq!(list(atlas, key).available_through.choices, incoming.choices);
    let step = entry.actions.first().unwrap();
    let scoped = atlas.graph(key, step.visit_scope.as_deref(), Incoming);
    let links = scoped.decisions.unwrap().choices;
    assert_eq!(links.len(), 1);
    let link = &links[0];
    assert_eq!(link.step.as_ref().unwrap().provider, provider);
    assert_eq!(link.witness, step.witness);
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
            // Both classes use the same occult list, with independent conditions.
            assert_eq!(direct.len(), 2);
            let mut original = direct.iter().copied().filter(|link| {
                matches!(
                    link.step
                        .as_ref()
                        .unwrap()
                        .spell
                        .as_ref()
                        .unwrap()
                        .source
                        .effect,
                    atlas_domain::SpellAdvancementEffect::RepertoireCantrips { .. }
                )
            });
            let psychic = original.next().unwrap();
            assert!(original.next().is_none());
            assert_ne!(
                direct[0]
                    .step
                    .as_ref()
                    .unwrap()
                    .spell
                    .as_ref()
                    .unwrap()
                    .condition,
                direct[1]
                    .step
                    .as_ref()
                    .unwrap()
                    .spell
                    .as_ref()
                    .unwrap()
                    .condition
            );
            psychic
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
    let pick = view.choices.iter().find(|link| {
        let Some(spell) = link.step.as_ref().and_then(|s| s.spell.as_ref()) else { return false; };
        matches!(spell.source.effect, atlas_domain::SpellAdvancementEffect::Rule {rule} if rule.picks() == Some(5))
    }).unwrap();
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
        assert_eq!(
            active.choice.step.as_ref().unwrap().spell,
            pick.step.as_ref().unwrap().spell
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn search_and_downstream_paths_share_the_checked_spell_domain() {
    use atlas_app_model::{
        ExactSearchRequest, SearchCriteria, SearchPageRequest, SearchResultsRequest,
        SpellSearchScope,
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
        assert_eq!(
            offer.rank_label.as_deref(),
            Some(match (provider, index) {
                (_, 0) => "Cantrips",
                (_, 1) => "1",
                (_, 20) => "1–10",
                (p, 5) if p == bard => "3",
                _ => "1–3",
            })
        );
        let ProgressionSubject::Requirement { key } = &pick.subject else {
            panic!()
        };
        let scope = SpellSearchScope {
            artifact_generation: atlas.generation.clone(),
            key: key.clone(),
            visit_scope: pick.visit_scope.clone().unwrap(),
        };
        let visit = Some(scope.visit_scope.as_str());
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
        let mut conditional = 0;
        let search = |scope, number| {
            atlas.app.search_page(
                SearchResultsRequest {
                    spell_offer: Some(scope),
                    include_journal_pages: Some(true),
                    include_summary_definitions: false,
                    result_detail: Default::default(),
                    connection_scope: None,
                    sort: None,
                    ranking: None,
                    search_profile: None,
                    criteria: SearchCriteria::ListRecords { filter: None },
                    page: SearchPageRequest { number, size: 100 },
                    expected_artifact_generation: None,
                },
                &execution,
            )
        };
        for number in 1..=expected.div_ceil(100) {
            let start = std::time::Instant::now();
            let result = search(scope.clone(), number as u32).unwrap();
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
            let offer = result.spell_offer.unwrap();
            assert_eq!(offer.candidates, expected);
            assert_eq!(offer.members.len(), result.rows.len());
            for (row, entry) in result.rows.iter().zip(offer.members) {
                assert_eq!(row.record.record_key, entry.record_key);
                conditional += usize::from(!entry.qualifications.is_empty());
                assert!(seen.insert(entry.record_key));
            }
        }
        assert_eq!(members, seen);
        assert_eq!(
            conditional,
            pick.step
                .as_ref()
                .unwrap()
                .spell
                .as_ref()
                .unwrap()
                .conditional_candidates
        );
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
                    spell_offer: Some(scope.clone()),
                    filter: None,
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
            search(
                SpellSearchScope {
                    artifact_generation: "stale".into(),
                    ..scope.clone()
                },
                1
            )
            .is_err()
        );
        assert!(
            search(
                SpellSearchScope {
                    visit_scope: scope.visit_scope.clone() + " ",
                    ..scope
                },
                1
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
