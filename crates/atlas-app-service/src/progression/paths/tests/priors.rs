//! Verify the resolved rows in both hosts and the independently opened
//! qualified collection. A correct total alone does not establish the set.
use super::*;
use ProgressionPathDirection::Outgoing;

const THROUGH: &str = "feats-srd:6tDIVv2gafdO6GV4";
const AIR: &str = "classfeatures:X11Y3T1IzmtNqGMV";
const WATER: &str = "classfeatures:MvunDFH8Karxee0t";
const FIRE: &str = "classfeatures:PfeDtJBJdUun0THS";

fn members(
    atlas: &Atlas,
    provider: &str,
    context: &ProgressionPathContextView,
) -> BTreeMap<String, Vec<String>> {
    let scope = context.visit_scope.as_deref();
    let ProgressionResult::GraphRoot {
        workspace_header, ..
    } = atlas.record(provider, scope, ProgressionRead::GraphRoot {})
    else {
        panic!();
    };
    assert_eq!(
        workspace_header.option_count, context.option_count,
        "{provider}"
    );
    let ProgressionResult::Overview(list) = atlas.record(
        provider,
        scope,
        ProgressionRead::Overview {
            include_entry_requirements: true,
            include_ancestry_evidence: true,
            include_first_pool: true,
            include_workspace_header: true,
        },
    ) else {
        panic!()
    };
    let graph = atlas
        .graph(provider, scope, Outgoing)
        .decisions
        .unwrap_or_default();
    assert_eq!(list.direct_options, graph.direct_options, "{provider}");
    let page = list.direct_options.unwrap_or_default();
    assert!(page.next_offset.is_none());
    let keys = |page: ProgressionAccessPageView| {
        let mut result = BTreeMap::new();
        for entry in page.entries {
            let key = entry.navigation.record_key;
            assert!(
                entry
                    .routes
                    .iter()
                    .any(|r| r.provider == provider && r.target == key),
                "{provider} {key} {:?}",
                entry.routes
            );
            assert!(result.insert(key, entry.qualifications).is_none());
        }
        result
    };
    assert_eq!(list.choices, graph.choices, "{provider}");
    let mut results = keys(page);
    for pool in list.choices.iter().filter(|p| {
        matches!(
            collections::key(id(&p.subject)),
            Ok(Some(PoolKey::Class(_)))
        )
    }) {
        let (_, page) = atlas.pool(pool);
        assert_eq!(page.step, pool.step);
        let members = keys(page);
        assert_eq!(pool.option_count.unwrap_or_default(), members.len());
        for (member, conditions) in members {
            assert!(
                results.insert(member, conditions).is_none(),
                "{provider} duplicated a class option"
            );
        }
    }
    results
}

#[test]
fn local_prior_is_bound_to_the_checked_decision_role() {
    use atlas_record::progression::decisions::Decision;
    let key = RecordKey::parse(THROUGH).unwrap();
    let mut local = Decision {
        choice: None,
        mode: Terms::Kinetic,
        positions: vec![0],
        via: None,
        level: None,
        picks: 1,
    };
    assert_eq!(inputs::local_key(&key, &local), Some("kinetic-elements"));
    local.choice = Some(BuildChoice::Ancestry);
    assert!(inputs::local_key(&key, &local).is_none());
    local.choice = None;
    local.mode = Terms::Goblin;
    assert!(inputs::local_key(&key, &local).is_none());
    local.mode = Terms::Literal;
    assert!(inputs::local_key(&key, &local).is_none());
}
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn through_the_gate_preserves_non_impulses_and_independent_options() {
    let atlas = Atlas::open();
    let first = atlas
        .context(THROUGH, None, Some(("kinetic-elements", Add, AIR)))
        .unwrap();
    let air = members(&atlas, THROUGH, &first);
    assert_eq!(first.option_count, Some(11));
    assert_eq!(air.len(), 10);
    assert!(air.contains_key("feats-srd:jSSN8WF65RqNcZhF")); // Aerial Boomerang
    assert!(air.contains_key("feats-srd:D4jwLyzjEsTopn85")); // Extended Kinesis
    assert!(!air.contains_key("feats-srd:rVyEIKeBfX6EQSLs"));
    let next = atlas
        .context(
            THROUGH,
            first.visit_scope.as_deref(),
            Some(("kinetic-elements", Add, WATER)),
        )
        .unwrap();
    let both = members(&atlas, THROUGH, &next);
    assert_eq!(next.option_count, Some(15));
    assert!(air.keys().all(|k| both.contains_key(k)));
    assert!(both.contains_key("feats-srd:rVyEIKeBfX6EQSLs")); // Tidal Hands
    assert!(!both.contains_key("feats-srd:1SbwsBbuCkkpgeYN")); // Flying Flame
    assert_eq!(
        atlas
            .context(
                THROUGH,
                next.visit_scope.as_deref(),
                Some(("kinetic-elements", Add, FIRE))
            )
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn local_conditions_use_their_checked_prior_domain() {
    let atlas = Atlas::open();
    let instinct = "feats-srd:4T9HHOdTk3yVbeoO";
    let selected = |owner, key, operation, value| {
        atlas
            .context(owner, None, Some((key, operation, value)))
            .unwrap()
    };
    let other = selected(
        instinct,
        "dedication-instinct",
        Set,
        "classfeatures:0FtzFbUrN56KA67z",
    );
    assert!(other.empty_reason.is_some());
    assert!(members(&atlas, instinct, &other).is_empty());
    let fury = selected(
        instinct,
        "dedication-instinct",
        Set,
        "classfeatures:k7M9jedvt31AJ5ZR",
    );
    assert_eq!(members(&atlas, instinct, &fury).len(), 6);

    let diverse = "feats-srd:2HeRmbcHcsRMccir";
    let broad = atlas.context(diverse, None, None).unwrap();
    assert!(broad.controls.is_empty());
    assert!(
        atlas
            .context(
                diverse,
                None,
                Some(("own-mystery", Set, "classfeatures:GTSvbFb36InvuH0w"))
            )
            .is_err()
    );

    let hag = "feats-srd:t6GBBIwX7hvvxYyV";
    let sea = members(&atlas, hag, &selected(hag, "mother-hag", Set, "sea"));
    assert_eq!(sea.len(), 8);
    assert_eq!(sea["spells-srd:Seaah9amXg70RKw2"], ["Sea hag"]);
    assert!(!sea.contains_key("spells-srd:gPvtmKMRpg9I9D7H"));
    let iron = members(&atlas, hag, &selected(hag, "mother-hag", Set, "iron"));
    assert_eq!(iron.len(), 7);
    assert_eq!(iron["spells-srd:gPvtmKMRpg9I9D7H"], ["Iron hag"]);
    let sweet = members(&atlas, hag, &selected(hag, "mother-hag", Set, "sweet"));
    assert_eq!(sweet["spells-srd:JyxTmqjYYn63V5LY"], ["Sweet hag"]);
    assert_eq!(sweet["spells-srd:KSAEhNfZyXMO7Z7V"], ["Sweet hag"]);
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn named_choices_retain_the_same_member_actions_on_every_page() {
    let atlas = Atlas::open();
    for (provider, input, op, prior, count) in [
        (
            "classfeatures:ZvsiPWL9mVZk5Tz1",
            "tactics",
            Add,
            "actionspf2e:Z0HyZyvCe3Y1Chaa",
            23,
        ),
        (
            "feats-srd:yVC5pVZaWczYWGTa",
            "current-deity",
            Set,
            "deities:0xCttKr5oqjirGCe",
            476,
        ),
    ] {
        assert!(
            atlas
                .context(provider, None, Some((input, op, prior)))
                .is_err()
        );
        let broad = atlas.context(provider, None, None).unwrap();
        let decision = atlas
            .graph(provider, broad.visit_scope.as_deref(), Outgoing)
            .decisions
            .unwrap()
            .choices
            .into_iter()
            .find(|link| link.option_count == Some(count))
            .expect("broad decision");
        let context = atlas.follow(&decision);
        assert_eq!(context.option_count, Some(count));
        let ProgressionResult::Overview(list) = atlas.record(
            provider,
            None,
            ProgressionRead::Overview {
                include_first_pool: true,
                include_entry_requirements: true,
                include_ancestry_evidence: true,
                include_workspace_header: true,
            },
        ) else {
            panic!()
        };
        assert!(list.direct_options.is_none());
        assert_eq!(
            list.choices
                .iter()
                .filter(|l| l.option_count == Some(count))
                .collect::<Vec<_>>(),
            [&decision]
        );
        let load = |link: &ProgressionLinkView, offset: usize| {
            let ProgressionSubjectResult::ChoiceOptions { page, .. } = atlas
                .subject(
                    id(&link.subject),
                    link.visit_scope.as_deref(),
                    ProgressionSubjectRead::ChoiceOptions { offset },
                )
                .unwrap()
            else {
                panic!()
            };
            page
        };
        let mut seen = BTreeSet::new();
        let mut offset = 0;
        loop {
            let page = load(&decision, offset);
            let members = page
                .entries
                .iter()
                .map(|row| row.navigation.record_key.clone())
                .collect::<Vec<_>>();
            let ProgressionSubjectResult::ChoiceMembers { page: direct, .. } = atlas
                .subject(
                    id(&decision.subject),
                    decision.visit_scope.as_deref(),
                    ProgressionSubjectRead::ChoiceMembers { members },
                )
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(direct.step, decision.step);
            assert_eq!(page.step, decision.step);
            assert_eq!(page.entries.len(), direct.entries.len());
            for (actual, expected) in page.entries.iter().zip(&direct.entries) {
                assert_eq!(actual.navigation.record_key, expected.navigation.record_key);
                assert!(seen.insert(actual.navigation.record_key.clone()));

                assert!(
                    !actual.actions.is_empty(),
                    "{}",
                    actual.navigation.record_key
                );
                assert_eq!(actual.actions, expected.actions);
            }
            let first = &page.entries[0].actions[0];
            let reverse = atlas
                .graph(
                    id(&first.subject),
                    first.visit_scope.as_deref(),
                    ProgressionPathDirection::Incoming,
                )
                .decisions
                .unwrap()
                .choices
                .into_iter()
                .find(|link| link.subject == decision.subject && link.witness == first.witness)
                .unwrap();
            assert_eq!(reverse.option_count, Some(count));
            let history = atlas.follow(&reverse);
            assert!(history.controls.is_empty());
            let Some(next) = page.next_offset else { break };
            assert_eq!(next, seen.len());
            offset = next;
        }
        assert_eq!(seen.len(), count);
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn earlier_speaker_narrows_named_awards_without_a_second_picker() {
    let atlas = Atlas::open();
    let source = "feats-srd:Ekk2iEYMAXYT3EK2";
    let green = ["spells-srd:1K6AYGisvo9gqdhs", "spells-srd:zCcfPS4y5SrZzU2x"];
    let faith = [
        "spells-srd:E3zIZ4pjlOuWeGRz",
        "spells-srd:aSDfGcUOUVGU5m1g",
        "spells-srd:dKbv80rlAWVpz83C",
        "spells-srd:dR53f0p15EW7D0xC",
    ];
    let all = [green.as_slice(), faith.as_slice()].concat();
    let mut scope = None;
    for (change, expected) in [
        (None, all.as_slice()),
        (
            Some(("centaur-speaker", Set, "greenspeaker")),
            green.as_slice(),
        ),
        (
            Some(("centaur-speaker", Set, "faithspeaker")),
            faith.as_slice(),
        ),
        (Some(("centaur-speaker", Clear, "")), all.as_slice()),
    ] {
        let context = atlas.context(source, scope.as_deref(), change).unwrap();
        assert_eq!(context.option_count, Some(expected.len()));
        scope = context.visit_scope;
        let ProgressionResult::Overview(list) = atlas.record(
            source,
            scope.as_deref(),
            ProgressionRead::Overview {
                include_entry_requirements: true,
                include_ancestry_evidence: true,
                include_first_pool: true,
                include_workspace_header: true,
            },
        ) else {
            panic!()
        };
        assert!(list.direct_options.is_none());
        let mut expected = expected.to_vec();
        expected.sort();
        let ProgressionResult::Pool(pool) = atlas.record(
            source,
            scope.as_deref(),
            ProgressionRead::Pool {
                pool: ProgressionPoolId::Access {
                    access_pool: ProgressionAccessPoolKind::FixedGrants,
                },
                offset: 0,
                include_entry_requirements: true,
            },
        ) else {
            panic!()
        };
        assert!(pool.page.next_offset.is_none());
        let mut members = Vec::new();
        let mut budgets = std::collections::BTreeSet::new();
        for route in pool.page.entries.iter().flat_map(|row| &row.routes) {
            let spell = route.target.as_str();
            members.push(spell);
            let award = route.award.as_ref().unwrap();
            budgets.insert(award.spell_budget.as_ref().unwrap());
            let title = award.spell_group.as_ref().unwrap();
            assert!(title.starts_with("Choose 1 ·"), "{title}");
            let tradition = if green.contains(&spell) {
                "Primal"
            } else {
                "Divine"
            };
            assert!(
                route.notes.iter().any(|note| note == tradition),
                "{route:?}"
            );
        }
        assert_eq!(budgets.len(), 1);
        members.sort();
        assert_eq!(members, expected);
        for page in [
            list.outgoing.unwrap(),
            atlas.graph(source, scope.as_deref(), Outgoing),
        ] {
            assert!(
                page.decisions
                    .as_ref()
                    .is_none_or(|d| d.direct_options.is_none())
            );
            let mut spells = page
                .record_routes
                .iter()
                .flat_map(|row| &row.routes)
                .filter_map(|r| r.award.as_ref().map(|_| r.target.as_str()))
                .collect::<Vec<_>>();
            spells.sort();
            assert_eq!(spells, expected);
        }
    }
}
