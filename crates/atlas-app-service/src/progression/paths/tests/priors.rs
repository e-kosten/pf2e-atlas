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
    let storm = members(&atlas, hag, &selected(hag, "mother-hag", Set, "storm"));
    assert_eq!(storm.len(), 7);
    assert_eq!(storm["spells-srd:Y3G6Y6EDgCY0s3fq"], ["Storm hag"]);
    assert!(!storm.contains_key("spells-srd:Seaah9amXg70RKw2"));
    assert!(!sea.contains_key("spells-srd:Y3G6Y6EDgCY0s3fq"));
    for mother in ["cuckoo", "blood"] {
        let options = members(&atlas, hag, &selected(hag, "mother-hag", Set, mother));
        assert_eq!(options.len(), 7);
        assert_eq!(
            options["spells-srd:Uqj344bezBq3ESdq"],
            ["Cuckoo or blood hag"]
        );
        assert!(!options.contains_key("spells-srd:piMJO6aYeDJbrhEo"));
    }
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
    for (source, faith, green, choose) in [
        (
            "feats-srd:gVCP5lZEWviHMGdV",
            &["spells-srd:XSujb7EsSwKl19Uu"][..],
            &["spells-srd:aEM2cttJ2eYcLssW"][..],
            false,
        ),
        (
            "feats-srd:J7j6sSIdkwMwoZTx",
            &["spells-srd:d7Lwx6KAs47MtF0q", "spells-srd:HTou8cG05yuSkesj"],
            &["spells-srd:J6vNvrUT3b1hx2iA", "spells-srd:5esP2GVzvxWsMgaX"],
            false,
        ),
        (
            "feats-srd:Ekk2iEYMAXYT3EK2",
            &[
                "spells-srd:E3zIZ4pjlOuWeGRz",
                "spells-srd:aSDfGcUOUVGU5m1g",
                "spells-srd:dKbv80rlAWVpz83C",
                "spells-srd:dR53f0p15EW7D0xC",
            ],
            &["spells-srd:1K6AYGisvo9gqdhs", "spells-srd:zCcfPS4y5SrZzU2x"],
            true,
        ),
    ] {
        assert!(
            atlas
                .context(source, None, Some(("centaur-speaker", Set, "primal")))
                .is_err()
        );
        let all = [green, faith].concat();
        for spell in &all {
            let incoming = atlas.graph(spell, None, ProgressionPathDirection::Incoming);
            let route = incoming
                .record_routes
                .iter()
                .flat_map(|entry| &entry.routes)
                .find(|route| {
                    route.provider == source && route.target == *spell && route.award.is_some()
                })
                .unwrap_or_else(|| panic!("{source} -> {spell}"));
            let expected = if green.contains(spell) {
                "greenspeaker"
            } else {
                "faithspeaker"
            };
            assert!(
                matches!(&route.award.as_ref().unwrap().condition, Some(atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::PriorSelection{providers,flag,value})) if providers == &["heritages:1FmcZqnmDm8H0DRB", "feats-srd:gVCP5lZEWviHMGdV"] && flag=="centaur-speaker" && value==expected)
            );
        }
        let mut scope = None;
        for (change, expected) in [
            (None, all.as_slice()),
            (Some(("centaur-speaker", Set, "greenspeaker")), green),
            (Some(("centaur-speaker", Set, "faithspeaker")), faith),
            (Some(("centaur-speaker", Clear, "")), all.as_slice()),
        ] {
            let context = atlas.context(source, scope.as_deref(), change).unwrap();
            if choose {
                assert_eq!(context.option_count, Some(expected.len()));
            }
            assert_eq!(
                context
                    .controls
                    .iter()
                    .filter(|v| v.key == "centaur-speaker")
                    .count(),
                1
            );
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
                if choose {
                    budgets.insert(award.spell_budget.as_ref().unwrap());
                    let title = award.spell_group.as_ref().unwrap();
                    assert!(title.starts_with("Choose 1 ·"), "{title}");
                } else {
                    assert_eq!(award.receipt.role, atlas_domain::ReceiptRole::Automatic);
                }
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
            assert_eq!(budgets.len(), usize::from(choose));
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
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn focus_recovery_changes_never_raise_the_pool() {
    use atlas_app_model::SpellPlacement;
    use atlas_domain::{
        Advancement, Effect, SpellAdvancementEffect, SpellAmount, SpellChange, SpellLimit,
        SpellTrigger,
    };
    let atlas = Atlas::open();
    let pools = |provider: &str| {
        atlas
            .graph(provider, None, Outgoing)
            .links
            .into_iter()
            .filter_map(|link| {
                let ProgressionPathAccessView::Relation(route) = link.route else {
                    return None;
                };
                let ProgressionPathAccessKind::Effect { outcome } = route.kind else {
                    return None;
                };
                let Effect::Advancement(stage) = outcome.effect else {
                    return None;
                };
                let Advancement::Spell(spell) = *stage else {
                    return None;
                };
                let SpellAdvancementEffect::Rule { rule } = spell.effect else {
                    return None;
                };
                (rule.change == SpellChange::FocusPool).then_some((
                    rule,
                    outcome.presentation.spell_placement,
                    route.notes,
                ))
            })
            .collect::<Vec<_>>()
    };
    for id in [
        "2aFtxqRPnC4OXUGC",
        "47Vapyhg9icGV6ce",
        "4l0ewDg4gMfkU2pi",
        "FIsMdgvGji5Nci8l",
        "QC2ecMZ57MRJlxco",
        "RSUmrIiFBEchdM8B",
        "SxRlPreuyiksnfrM",
        "UIRcjHxuSedoDOj4",
        "YTHsakqXumdMU0dn",
        "fcFrxvqbIX6k71os",
        "ikjPRBeBUWV6hYFF",
        "p2tFR4yBauu8t3mC",
        "vVhgYkOU9mPTGTxF",
        "zSTPB1FFWMfA1JPi",
    ] {
        let rows = pools(&format!("feats-srd:{id}"));
        let [(rule, placement, notes)] = rows.as_slice() else {
            panic!("{id}: {rows:?}")
        };
        assert_eq!(rule.trigger, SpellTrigger::Recovery);
        assert_eq!(rule.amount, SpellAmount::Refill);
        assert_eq!(placement.as_ref(), Some(&SpellPlacement::Change));
        let bonded = id == "QC2ecMZ57MRJlxco";
        assert_eq!(
            rule.limit,
            if bonded {
                SpellLimit::RefocusWithBond
            } else {
                SpellLimit::Refocus
            }
        );
        assert!(notes.iter().any(|s| s.contains("all your Focus Points")));
        assert_eq!(
            notes
                .iter()
                .any(|s| s.contains("bonded item in your possession")),
            bonded
        );
    }
    for id in ["Ckglzh4dXcGWPNS3", "NrCloSukzSUCprsM"] {
        let rows = pools(&format!("feats-srd:{id}"));
        let [(rule, placement, _)] = rows.as_slice() else {
            panic!("{id}: {rows:?}")
        };
        assert_eq!(rule.amount, SpellAmount::Add { count: 1 });
        assert_eq!(placement.as_ref(), Some(&SpellPlacement::Capacity));
    }
    for id in ["ewwhgHZbxHcpMdLn", "nRyfLEs9JfEX2CTc"] {
        let rows = pools(&format!("feats-srd:{id}"));
        assert!(
            rows.iter()
                .any(|(rule, _, _)| rule.trigger == SpellTrigger::FirstFocus
                    && rule.amount == SpellAmount::Minimum { count: 1 })
        );
        assert!(
            !rows
                .iter()
                .any(|(rule, _, _)| rule.trigger == SpellTrigger::Acquisition
                    && matches!(rule.amount, SpellAmount::Add { .. }))
        );
    }
    assert!(
        pools("feats-srd:eNeSl5UNaqDwyNkp").is_empty(),
        "Eidolon's Wrath uses the existing pool"
    );
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn named_item_permissions_retain_their_conditions_in_the_service() {
    use atlas_domain::{SpellBenefit, SpellDuration, SpellItemUse::*};
    let atlas = Atlas::open();
    for (provider, count, condition, qualification) in [
        (
            "equipment-srd:1bippAJ938UHQQQV",
            5,
            WornOrBonded,
            "wear the mask or have it as your bonded item",
        ),
        (
            "equipment-srd:dP5OmTGy0NJl4a1D",
            5,
            Consultation,
            "Consult the text",
        ),
        (
            "equipment-srd:0HvjITehMdaFYUkb",
            1,
            Worn,
            "wearing the item",
        ),
        (
            "equipment-srd:47FmnpSOE96SJ8H4",
            1,
            Orbiting,
            "invested stone orbits",
        ),
        (
            "equipment-srd:B4R0LK8bgw0Vjtf0",
            1,
            Resonant,
            "resonant power",
        ),
        (
            "equipment-srd:DdqGs9aSwjSl0XyY",
            1,
            Held,
            "holding the item",
        ),
        (
            "equipment-srd:Tej7JTxvq1K0qGYn",
            1,
            Wielded,
            "wielding the weapon",
        ),
        (
            "equipment-srd:ZTlTXWcCV4FGgyOa",
            6,
            PlayingInstrument,
            "playing the instrument",
        ),
        (
            "equipment-srd:P6JCnxSAzGcUl8D4",
            7,
            Preparation,
            "grimoire during daily preparations",
        ),
    ] {
        let ProgressionResult::Graph { page, .. } = atlas.record(
            provider,
            None,
            ProgressionRead::Graph {
                direction: Outgoing,
                offset: 0,
                scope: Some(atlas_app_model::ProgressionConnectionScope::Records),
            },
        ) else {
            panic!("missing provider {provider}")
        };
        assert!(page.next_offset.is_none());
        let mut seen = 0;
        for route in page
            .record_routes
            .into_iter()
            .flat_map(|entry| entry.routes)
        {
            let duration = match route.award.as_ref().and_then(|a| a.receipt.spell.as_ref()) {
                Some(SpellBenefit::Rule { rule }) => rule.duration,
                Some(SpellBenefit::Innate { uses, .. }) => uses.duration(),
                _ => continue,
            };
            seen += 1;
            assert_eq!(duration, SpellDuration::Item { condition }, "{provider}");
            assert!(
                route.notes.iter().any(|note| note.contains(qualification)),
                "{provider} {:?}",
                route.notes
            );
            if condition == Consultation {
                assert!(route.label.contains("without paying the cost"));
            }
            if condition == Wielded {
                assert!(route.label.contains("Cast at will"));
            }
        }
        assert_eq!(seen, count, "{provider}");
    }
}
