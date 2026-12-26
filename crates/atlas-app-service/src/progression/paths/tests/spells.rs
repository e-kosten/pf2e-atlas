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
    let ProgressionResult::Graph { page, .. } = atlas.record(
        key,
        None,
        ProgressionRead::Graph {
            direction,
            offset: 0,
            scope: None,
        },
    ) else {
        unreachable!()
    };
    page.decisions.unwrap_or_default()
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
        assert_eq!(direct.len(), 1, "{provider}");
        let link = direct[0];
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
            .subject(key, scope, ProgressionSubjectRead::ChoiceOverview {})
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
                if seen.is_empty() {
                    reverse(&atlas, entry, provider, &rules);
                }
                assert!(seen.insert(route.target.clone()));
                if entry.qualifications.iter().any(|q| q == LEARNED) {
                    if learned.is_empty() {
                        reverse(&atlas, entry, provider, &rules);
                    }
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
    let ProgressionSubject::Pool { key } = &feats.subject else {
        panic!()
    };
    let ProgressionSubjectResult::ChoiceOverview {
        options: Some(page),
        ..
    } = atlas
        .subject(
            key,
            feats.visit_scope.as_deref(),
            ProgressionSubjectRead::ChoiceOverview {},
        )
        .unwrap()
    else {
        panic!()
    };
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
