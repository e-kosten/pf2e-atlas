//! Forward paths into real consumers, including restrictions from other stages.
use super::*;

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_contribution_producers() {
    let atlas = Atlas::open();
    for (choice, sources, consumers, count, role) in [
        (
            BuildChoice::Doctrine,
            ["classes:EizrWvUPMS67Pahd", "classfeatures:tyrBwBTzo5t9Zho7"],
            &[
                "OnfrrwCfDFCFw0tc",
                "Qejo7FUWQtPTpgWH",
                "Zb7DuGbFoLEp0H1K",
                "gxNxfN9OBlQ1icus",
                "o8nHreMyiLi64rZz",
                "urBGOPrUwBmkixAo",
            ][..],
            2,
            "doctrine",
        ),
        (
            BuildChoice::Research,
            ["classes:XwfcJuskrhI9GIjX", "classfeatures:cU2ofQLj7pg6wTSi"],
            &["IxxPEahbqXwIXum7", "MEwvBnT2VsO5lQ6I", "X9oHc6wtyJB7gFzK"][..],
            4,
            "research-field",
        ),
    ] {
        let expected = consumers
            .iter()
            .map(|s| format!("classfeatures:{s}"))
            .collect::<BTreeSet<_>>();
        for source in sources {
            let offers = atlas.offers(source, None);
            let link = offers
                .iter()
                .find(|l| id(&l.subject) == choice.id())
                .expect(source);
            let options = atlas.pool(link).1;
            assert_eq!(options.entries.len(), count);
            for row in options.entries {
                let action = &row.actions[0];
                let member = id(&action.subject);
                assert!(action.visit_scope.is_some(), "{source} {member}");
                assert!(atlas.follow(action).exits.is_empty());
                let mut observed = BTreeSet::new();
                for scope in [None, action.visit_scope.as_deref()] {
                    let graph = atlas.graph(member, scope, ProgressionPathDirection::Outgoing);
                    for contribution in graph
                        .contributions
                        .iter()
                        .filter_map(|r| r.contribution.as_ref())
                    {
                        let provider = &contribution.provider;
                        let consumer = id(&provider.subject);
                        if !expected.contains(consumer) {
                            continue;
                        }
                        if scope.is_none() {
                            assert!(provider.visit_scope.is_none());
                            continue;
                        }
                        let visit = atlas
                            .context(consumer, provider.visit_scope.as_deref(), None)
                            .unwrap();
                        let answer = visit.controls.iter().find(|i| i.key == role).unwrap();
                        assert_eq!(answer.selected.len(), 1, "{source} {member} {consumer}");
                        assert_eq!(answer.selected[0].key, member);
                        assert!(answer.origin.is_some());
                        let grants = atlas.graph(
                            consumer,
                            provider.visit_scope.as_deref(),
                            ProgressionPathDirection::Outgoing,
                        );
                        let producers = grants
                            .links
                            .iter()
                            .filter_map(|l| l.contribution.as_ref())
                            .map(|c| id(&c.input.subject))
                            .collect::<BTreeSet<_>>();
                        assert_eq!(producers, BTreeSet::from([member]), "{source} {consumer}");
                        assert!(
                            atlas
                                .context(source, provider.visit_scope.as_deref(), None)
                                .is_err()
                        );
                        observed.insert(consumer.to_string());
                    }
                }
                assert_eq!(observed, expected, "{source} {member}");
            }
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_contribution_stages() {
    use ProgressionPathDirection::Outgoing;
    let atlas = Atlas::open();
    let mut slots = BTreeSet::new();
    let first = "classfeatures:VSQJtzQE6ikKdsnP";
    let second = "classfeatures:Z8WpDAdAXyefLB7Q";
    let third = "classfeatures:zxZzjN2T53wnH4vU";
    let dedication = "feats-srd:gQAQRHxpFKEkNQFs";
    let paragon = "classfeatures:QEtgbY8N2V4wTbsI";
    let mut checked_adept = false;
    for (source, choice, member, expected) in [
        (
            first,
            BuildChoice::Implement,
            "classfeatures:1vgFGSnn0DIBmK7j",
            &[
                "classfeatures:Obm4ItMIIr0whYeO",
                "classfeatures:ZEUxZ4Ta1kDPHiq5",
            ][..],
        ),
        (
            second,
            BuildChoice::Implement,
            "classfeatures:1vgFGSnn0DIBmK7j",
            &[
                "classfeatures:Obm4ItMIIr0whYeO",
                "classfeatures:ZEUxZ4Ta1kDPHiq5",
            ][..],
        ),
        (
            third,
            BuildChoice::Implement,
            "classfeatures:1vgFGSnn0DIBmK7j",
            &["feats-srd:yRRM1dsY6jakEMaC"][..],
        ),
        (
            dedication,
            BuildChoice::Implement,
            "classfeatures:1vgFGSnn0DIBmK7j",
            &["feats-srd:mrM07U3MyElcLEx4"][..],
        ),
        (
            "classes:Z9li154CPNmun29Q",
            BuildChoice::Way,
            "classfeatures:a3pSIKkDVTvvNSRO",
            &[
                "classfeatures:3JLW5vPshsJf3nCY",
                "classfeatures:yc9RuXXxmZ9YidH6",
            ][..],
        ),
        (
            "feats-srd:USt0jwK8XI5loG4E",
            BuildChoice::Way,
            "classfeatures:a3pSIKkDVTvvNSRO",
            &["feats-srd:6dJokwhIMvjAHL52", "feats-srd:JxSxCTJOOayIdO4B"][..],
        ),
        (
            "classes:Inq4gH3P5PYjSQbD",
            BuildChoice::ConsciousMind,
            "classfeatures:8dAm3ULUqaK4N5a7",
            &[][..],
        ),
        (
            "feats-srd:OW3W2vMARiojda7e",
            BuildChoice::ConsciousMind,
            "classfeatures:8dAm3ULUqaK4N5a7",
            &["feats-srd:OW3W2vMARiojda7e", PSI][..],
        ),
    ] {
        let offers = atlas.offers(source, None);
        let offer = offers
            .iter()
            .find(|link| id(&link.subject) == choice.id())
            .expect(source);
        if choice == BuildChoice::Implement {
            assert!(slots.insert(offer.step.as_ref().unwrap().purpose.clone()));
        }
        let options = atlas.pool(offer).1;
        let picked = &options
            .entries
            .iter()
            .find(|row| row.navigation.record_key == member)
            .expect(source)
            .actions[0];
        assert!(
            atlas
                .follow(picked)
                .exits
                .iter()
                .any(|link| link.role == ProgressionLinkRole::General),
            "{source}"
        );
        let graph = atlas.graph(member, picked.visit_scope.as_deref(), Outgoing);
        let mut actual = BTreeSet::new();
        for row in graph.contributions {
            let c = row.contribution.unwrap();
            let consumer = id(&c.provider.subject).to_owned();
            if !actual.insert(consumer.clone()) {
                continue;
            }
            let scope = c.provider.visit_scope.as_deref().expect(source);
            let path = atlas.context(&consumer, Some(scope), None).unwrap();
            if source == first || source == second {
                assert!(path.controls.is_empty());
                let mut copied = Path::parse(&path.target, Some(scope)).unwrap();
                copied.origin.as_mut().unwrap().provider = Some(RecordKey::parse(third).unwrap());
                assert!(
                    atlas
                        .context(&consumer, copied.encode().unwrap().as_deref(), None)
                        .is_err()
                );
                if !checked_adept {
                    let adept = id(&row.neighbor.subject);
                    let next = atlas.graph(adept, None, Outgoing);
                    assert!(next.contributions.iter().any(|r| {
                        r.contribution
                            .as_ref()
                            .is_some_and(|c| id(&c.provider.subject) == paragon)
                    }));
                    assert!(
                        atlas
                            .context(paragon, None, None)
                            .unwrap()
                            .controls
                            .is_empty()
                    );
                    checked_adept = true;
                }
            } else {
                assert!(
                    path.controls
                        .iter()
                        .any(|q| q.selected.iter().any(|v| v.key == member)),
                    "{source} {consumer}"
                );
            }
        }
        assert_eq!(
            actual,
            expected.iter().map(|s| s.to_string()).collect(),
            "{source}"
        );
    }
    assert!(checked_adept);
    let different = "feats-srd:KgD26HpSrKyciB8f";
    assert!(
        atlas
            .context(different, None, None)
            .unwrap()
            .controls
            .is_empty()
    );
    assert!(
        atlas
            .context(
                different,
                None,
                Some(("class-mind", Set, "classfeatures:8dAm3ULUqaK4N5a7"))
            )
            .is_err()
    );
}

#[test]
fn a_later_slot_needs_a_reviewed_producer() {
    use atlas_record::progression::decisions::Decision;
    use contributions::Input;
    let slot = Decision {
        choice: Some(BuildChoice::Implement),
        mode: Terms::Another,
        positions: vec![0],
        level: None,
        picks: 1,
        via: None,
    };
    for (owner, expected) in [
        (
            "classfeatures:Z8WpDAdAXyefLB7Q",
            Some(Input::SecondImplement),
        ),
        (
            "classfeatures:zxZzjN2T53wnH4vU",
            Some(Input::ThirdImplement),
        ),
        ("classfeatures:VSQJtzQE6ikKdsnP", None),
    ] {
        let source = RecordKey::parse(owner).unwrap();
        assert_eq!(Input::implement_role(&source, &slot), expected);
        let other = Decision {
            choice: Some(BuildChoice::Doctrine),
            ..slot.clone()
        };
        assert_eq!(Input::implement_role(&source, &other), None);
    }
}
