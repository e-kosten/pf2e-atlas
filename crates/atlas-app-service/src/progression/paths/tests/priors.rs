//! Verify the resolved rows in both hosts and the independently opened
//! qualified collection. A correct total alone does not establish the set.
use super::*;
use ProgressionPathDirection::Outgoing;

const GOBLIN: &str = "feats-srd:eVn6hBjNjTB4liKw";
const LINEAGE: &str = "feats-srd:oM5TORDkpchJF0R2";
const SURKI: &str = "feats-srd:gyHAVCNjESPbc5ei";
const BLESSING: &str = "feats-srd:VZczZNj3ozCj1Lzk";
const ELF: &str = "heritages:Nd9hdX8rdYyRozw8";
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
                    .any(|r| r.provider == provider && r.target == key)
            );
            assert!(result.insert(key, entry.qualifications).is_none());
        }
        result
    };
    let direct = keys(page);
    for pool in context
        .pools
        .iter()
        .filter(|p| p.section.as_deref() == Some("direct_options"))
    {
        let (_, page) = atlas.pool(pool);
        assert_eq!(direct, keys(page), "{provider} pool");
        assert_eq!(pool.option_count.unwrap_or_default(), direct.len());
    }
    direct
}

#[test]
fn local_prior_is_bound_to_the_checked_decision_role() {
    use atlas_record::progression::decisions::Decision;
    let key = RecordKey::parse(GOBLIN).unwrap();
    let mut local = Decision {
        mode: Terms::GoblinHeritage,
        choice: None,
        positions: vec![0],
        via: None,
        level: None,
        picks: 1,
    };
    assert_eq!(inputs::local_key(&key, &local), Some("goblin-heritages"));
    local.choice = Some(BuildChoice::Ancestry);
    assert!(inputs::local_key(&key, &local).is_none());
    local.choice = None;
    local.mode = Terms::Goblin;
    assert!(inputs::local_key(&key, &local).is_none());
    local.mode = Terms::Literal;
    assert!(inputs::local_key(&key, &local).is_none());
    assert_eq!(
        inputs::previous(BuildChoice::Blessing, Terms::Another)
            .unwrap()
            .2,
        1
    );
    assert!(inputs::previous(BuildChoice::Blessing, Terms::Standard).is_none());
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn owned_options_leave_both_the_decision_and_its_pool() {
    let atlas = Atlas::open();
    for (owner, input, total) in [
        (GOBLIN, "goblin-heritages", 8),
        (LINEAGE, "nephilim-lineages", 17),
        (SURKI, "surki-heritages", 4),
    ] {
        let broad = atlas.context(owner, None, None).unwrap();
        assert_eq!(broad.pools.len(), 1);
        assert_eq!(broad.option_count, Some(total));
        let control = &broad.controls[0];
        assert_eq!(control.key, input);
        let one = &control.options[0].key;
        let two = &control.options[1].key;
        let first = atlas.context(owner, None, Some((input, Add, one))).unwrap();
        assert_eq!(first.option_count, Some(total - 1));
        let next = atlas
            .context(owner, first.visit_scope.as_deref(), Some((input, Add, two)))
            .unwrap();
        assert_eq!(next.option_count, Some(total - 2));
        let narrowed = members(&atlas, owner, &next);
        assert!(!narrowed.contains_key(one) && !narrowed.contains_key(two));
        let restored = atlas
            .context(
                owner,
                next.visit_scope.as_deref(),
                Some((input, Remove, two)),
            )
            .unwrap();
        assert_eq!(restored.visit_scope, first.visit_scope);
        let mut expected = members(&atlas, owner, &first);
        assert!(expected.remove(two).is_some());
        assert_eq!(expected, narrowed);
        let reset = atlas
            .context(owner, next.visit_scope.as_deref(), Some((input, Clear, "")))
            .unwrap();
        assert_eq!(reset.option_count, broad.option_count);
        assert_eq!(reset.pools, broad.pools);
        assert!(atlas.context(owner, None, Some((input, Add, AIR))).is_err());
        let pool = &next.pools[0];
        let forged = pool.visit_scope.as_ref().unwrap().replace(one, AIR);
        assert_ne!(Some(&forged), pool.visit_scope.as_ref());
        assert!(
            atlas
                .subject(
                    id(&pool.subject),
                    Some(&forged),
                    ProgressionSubjectRead::ChoiceOverview {}
                )
                .is_err()
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn prior_on_a_shared_choice_respects_the_actual_slot() {
    let atlas = Atlas::open();
    for (key, role, limit) in [
        (BLESSING, "first-blessing", 1),
        ("feats-srd:mE1MF5CvZUS1b0lq", "ikons", 1),
        ("feats-srd:z8ZtBvlXQ4VGCpJr", "ikons", 3),
        ("feats-srd:s1eEtrNBBHpXJlEz", "elements", 1),
        ("classfeatures:vEiENk0IzuzRQesp", "elements", 2),
        ("classfeatures:N5Gnf73TvuO6Reoj", "elements", 3),
        ("classfeatures:GfQ5MngIn74OYhQL", "elements", 4),
        ("classfeatures:o8QHrhc9MsWIoKUv", "elements", 5),
    ] {
        let broad = atlas.context(key, None, None).unwrap();
        let control = &broad.controls[0];
        assert_eq!(control.key, role);
        assert_eq!(control.max_selections.unwrap_or(1), limit);
        let prior = &control.options[0].key;
        let reduced = atlas
            .context(
                key,
                None,
                Some((role, if limit == 1 { Set } else { Add }, prior)),
            )
            .unwrap();
        let total = match role {
            "ikons" => 20,
            "elements" => 5,
            _ => 2,
        };
        assert_eq!(reduced.option_count, Some(total));
        let scope = reduced.visit_scope.as_deref();
        let link = atlas
            .graph(key, scope, Outgoing)
            .decisions
            .unwrap()
            .choices
            .remove(0);
        let forwarded = atlas.follow(&link);
        assert_eq!(forwarded.controls[0].selected[0].key, *prior);
        let (_, page) = atlas.pool(&link);
        let action = &page.entries[0].actions[0];
        let member = atlas.follow(action);
        let reverse = atlas
            .graph(
                id(&action.subject),
                member.visit_scope.as_deref(),
                ProgressionPathDirection::Incoming,
            )
            .decisions
            .unwrap()
            .choices
            .remove(0);
        assert_eq!(reverse.option_count, Some(total), "{key}");
        let reduced_again = atlas.follow(&reverse);
        assert_eq!(reduced_again.controls[0].selected[0].key, *prior);
        let (_, back) = atlas.pool(&reverse);
        assert_eq!(
            back.entries
                .iter()
                .map(|e| &e.navigation.record_key)
                .collect::<Vec<_>>(),
            page.entries
                .iter()
                .map(|e| &e.navigation.record_key)
                .collect::<Vec<_>>()
        );
        assert_eq!(page.entries.len(), total);
        assert!(
            page.entries
                .iter()
                .all(|r| r.navigation.record_key != *prior)
        );
    }
    for key in [
        "classfeatures:ERwuazupczhUSZ73",
        "classfeatures:IDBB44egwiQ4qZNh",
        "feats-srd:CbfszeYw3cf99kdv",
    ] {
        assert!(atlas.context(key, None, None).unwrap().controls.is_empty());
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn own_class_rejects_its_exact_dedication_even_without_a_multiclass_selector() {
    let atlas = Atlas::open();
    let broad = atlas.context(ELF, None, None).unwrap();
    let all = members(&atlas, ELF, &broad);
    assert_eq!(all.len(), 29);
    for (class, dedication) in [
        ("classes:RwjIZzIxzPpUglnK", "feats-srd:oQ6EZRFXbHWCx08C"),
        ("classes:RggQN3bX5SEcsffR", "feats-srd:CbfszeYw3cf99kdv"),
        ("classes:YtOm245r8GFSFYeD", "feats-srd:SwzPqEsLzZpNufvm"),
    ] {
        let visit = atlas
            .context(ELF, None, Some(("own-class", Set, class)))
            .unwrap();
        let mut expected = all.clone();
        assert!(expected.remove(dedication).is_some());
        assert_eq!(members(&atlas, ELF, &visit), expected);
        assert_eq!(visit.option_count, Some(28));
        assert!(
            atlas
                .context(ELF, None, Some(("own-class", Set, dedication)))
                .is_err()
        );
    }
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
    assert!(
        atlas
            .context(
                THROUGH,
                next.visit_scope.as_deref(),
                Some(("kinetic-elements", Add, FIRE))
            )
            .is_err()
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
    let flames = selected(
        diverse,
        "own-mystery",
        Set,
        "classfeatures:GTSvbFb36InvuH0w",
    );
    let spells = members(&atlas, diverse, &flames);
    assert_eq!(spells.len(), 20);
    assert!(!spells.contains_key("spells-srd:AspA30tzKCHFWRf0"));
    assert!(!spells.contains_key("spells-srd:Wi2HcreCfujKiCvW"));

    let source = "feats-srd:Ekk2iEYMAXYT3EK2";
    let green = selected(source, "centaur-speaker", Set, "greenspeaker");
    assert_eq!(members(&atlas, source, &green).len(), 2);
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
fn earlier_modifications_are_checked_against_the_previous_stage() {
    let atlas = Atlas::open();
    let initial = "classfeatures:O3r84Uv6HytaSIbX";
    let breakthrough = "classfeatures:P1GbGEePC8zDi8K4";
    let speed = "classfeatures:sTWY6PLqr1X7icgZ";
    let key = "earlier-modifications";
    for (owner, op, total) in [
        ("classfeatures:78HIjRbGoONMpF31", Set, 31),
        ("feats-srd:4osf0dNeZ19KBoTb", Add, 16),
        ("classfeatures:tXbadIT3LzwuSR19", Add, 44),
    ] {
        let prior = atlas
            .context(owner, None, Some((key, op, initial)))
            .unwrap();
        assert_eq!(prior.option_count, Some(total));
        assert!(!members(&atlas, owner, &prior).contains_key(initial));
        assert_eq!(
            atlas
                .context(owner, None, Some((key, op, breakthrough)))
                .is_ok(),
            total == 44
        );
        assert_eq!(
            atlas.context(owner, None, Some((key, op, speed))).is_ok(),
            total != 44
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn traced_member_keeps_earlier_answers_on_the_return_trip_and_additive_benefits() {
    use ProgressionPathDirection::Incoming;
    let atlas = Atlas::open();
    const SECOND: &str = "classfeatures:Z8WpDAdAXyefLB7Q";
    const BELL: &str = "classfeatures:DK1LCE5pd0YCY11c";
    const AMULET: &str = "classfeatures:PoclGJ7BCEyIuqJe";
    const ADEPT: &str = "classfeatures:Obm4ItMIIr0whYeO";
    for (key, role, old, chosen, limit) in [
        (SECOND, "implements", AMULET, BELL, 10),
        (
            "feats-srd:a898miJnjgD93ZsX",
            "muses",
            "classfeatures:4ripp6EfdVpS0d60",
            "classfeatures:YMBsi4bndRAk5CX4",
            5,
        ),
    ] {
        let reduced = atlas
            .context(
                key,
                None,
                Some((role, if key == SECOND { Set } else { Add }, old)),
            )
            .unwrap();
        let decision = atlas
            .graph(key, reduced.visit_scope.as_deref(), Outgoing)
            .decisions
            .unwrap()
            .choices
            .remove(0);
        let (_, page) = atlas.pool(&decision);
        let pick = &page
            .entries
            .iter()
            .find(|e| e.navigation.record_key == chosen)
            .unwrap()
            .actions[0];
        let context = atlas.follow(pick);
        let scope = context.visit_scope.as_deref();
        let inverse = atlas
            .graph(chosen, scope, Incoming)
            .decisions
            .unwrap()
            .choices
            .remove(0);
        assert_eq!(inverse.option_count, Some(limit));
        let earlier = atlas.follow(&inverse);
        assert_eq!(earlier.controls[0].selected[0].key, old);
        let (sources, back) = atlas.pool(&inverse);
        assert_eq!(back.entries.len(), limit);
        assert!(!back.entries.iter().any(|e| e.navigation.record_key == old));
        for source in sources
            .entries
            .iter()
            .filter(|s| id(&s.provider.subject) != key)
        {
            assert!(
                atlas
                    .follow(&source.choice)
                    .controls
                    .iter()
                    .all(|c| c.selected.is_empty())
            );
        }
        let mut invalid = Path::parse(&pick.subject, scope).unwrap();
        invalid
            .trace
            .insert(role.into(), BTreeSet::from([chosen.to_string()]));
        assert!(
            atlas
                .context(chosen, invalid.encode().unwrap().as_deref(), None)
                .is_err()
        );
        if key != SECOND {
            continue;
        }
        let graph = atlas.graph(chosen, scope, Outgoing);
        let providers = graph
            .contributions
            .iter()
            .filter_map(|link| link.contribution.as_ref())
            .map(|c| &c.provider)
            .collect::<Vec<_>>();
        let adept = providers.iter().find(|p| id(&p.subject) == ADEPT).unwrap();
        assert_eq!(adept.option_count, Some(2));
        let inherited = atlas
            .context(ADEPT, adept.visit_scope.as_deref(), None)
            .unwrap();
        let first = atlas
            .context(ADEPT, None, Some(("earlier-implements", Add, AMULET)))
            .unwrap();
        let manual = atlas
            .context(
                ADEPT,
                first.visit_scope.as_deref(),
                Some(("earlier-implements", Add, BELL)),
            )
            .unwrap();
        assert_eq!(inherited.option_count, manual.option_count);
        let values = |c: &ProgressionPathContextView| {
            c.controls
                .iter()
                .find(|v| v.key == "earlier-implements")
                .unwrap()
                .selected
                .iter()
                .map(|v| v.key.clone())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(values(&inherited), values(&manual));
        for provider in providers {
            let child = atlas
                .context(id(&provider.subject), provider.visit_scope.as_deref(), None)
                .unwrap();
            for field in child
                .controls
                .iter()
                .filter(|c| c.key == "remaining-implement" || c.key == "third-implement")
            {
                assert!(field.selected.iter().all(|v| v.key != AMULET));
            }
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn qualified_choice_and_collection_issue_the_same_actions_on_every_page() {
    let atlas = Atlas::open();
    for (provider, input, op, prior, count) in [
        (
            "classfeatures:ZvsiPWL9mVZk5Tz1",
            "tactics",
            Add,
            "actionspf2e:Z0HyZyvCe3Y1Chaa",
            22,
        ),
        (
            "feats-srd:yVC5pVZaWczYWGTa",
            "current-deity",
            Set,
            "deities:0xCttKr5oqjirGCe",
            475,
        ),
    ] {
        let reduced = atlas
            .context(provider, None, Some((input, op, prior)))
            .unwrap();
        let decision = atlas
            .graph(provider, reduced.visit_scope.as_deref(), Outgoing)
            .decisions
            .unwrap()
            .choices
            .into_iter()
            .find(|link| link.option_count == Some(count))
            .expect("reduced decision");
        let context = atlas.follow(&decision);
        let pool = context
            .pools
            .iter()
            .chain(&reduced.pools)
            .find(|link| link.option_count == Some(count))
            .expect("reduced pool");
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
            let page = load(pool, offset);
            let direct = load(&decision, offset);
            assert_eq!(page.next_offset, direct.next_offset);
            assert_eq!(page.entries.len(), direct.entries.len());
            for (actual, expected) in page.entries.iter().zip(&direct.entries) {
                assert_eq!(actual.navigation.record_key, expected.navigation.record_key);
                assert!(seen.insert(actual.navigation.record_key.clone()));
                assert_ne!(actual.navigation.record_key, prior);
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
                .remove(0);
            assert_eq!(reverse.option_count, Some(count));
            let history = atlas.follow(&reverse);
            assert_eq!(
                history
                    .controls
                    .iter()
                    .find(|c| c.key == input)
                    .unwrap()
                    .selected[0]
                    .key,
                prior
            );
            let Some(next) = page.next_offset else { break };
            offset = next;
        }
        assert_eq!(seen.len(), count);
    }
}
