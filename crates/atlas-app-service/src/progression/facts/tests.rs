use super::*;
use atlas_domain::{ConditionReference, ProficiencyRank, ProficiencySubject};
use atlas_record::progression::{
    decisions::{Decision, Faith, FaithKind, Member},
    skill_rank_subject_key,
};
use atlas_search::test_support::record;
use serde_json::json;

fn id(s: &str) -> RecordKey {
    s.parse().unwrap()
}

fn request(target: &Target, binding: Binding) -> ProgressionSubjectRequest {
    ProgressionSubjectRequest {
        key: key(target).unwrap(),
        visit_scope: binding.encode().unwrap(),
        artifact_generation: "test".into(),
        read: ProgressionSubjectRead::Overview {},
    }
}

fn overview(
    projection: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> (
    Box<ProgressionSubjectView>,
    ProgressionGraphPageView,
    ProgressionGraphPageView,
) {
    let ProgressionSubjectResult::Overview {
        node,
        incoming,
        outgoing,
        ..
    } = subject(projection, request).unwrap().unwrap()
    else {
        unreachable!()
    };
    (node, *incoming, *outgoing)
}

fn prepare(
    records: Vec<(&str, serde_json::Value)>,
) -> (
    atlas_search::AtlasRetrievalService,
    atlas_search::test_support::FixtureArtifact,
) {
    super::super::open_graph_fixture(
        records
            .into_iter()
            .map(|(pack, value)| {
                let mut entry = record(pack, "Item", value);
                // This abbreviated prerequisite fixture represents the pinned dedication.
                if entry.record.key().to_string() == INDIVIDUAL_OWNER {
                    entry.content_hash =
                        "6555bc62c3779855e2cd48454b414e6caa7b64de1d6de62a4f4aeec5c50c8b94".into();
                }
                entry
            })
            .collect(),
    )
}

#[track_caller]
fn assert_invalid(projection: &ChoiceProjection<'_>, request: &ProgressionSubjectRequest) {
    assert_eq!(
        subject(projection, request)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::InvalidRequest
    );
}

fn decision(choice: Option<BuildChoice>, mode: Terms) -> Decision {
    Decision {
        choice,
        mode,
        positions: vec![],
        picks: 1,
        via: None,
        level: None,
    }
}

#[test]
fn the_restricted_occurrence_needs_both_evidence_and_a_compatible_member() {
    let (reader, _artifact) = prepare(vec![
        (
            "feats-srd",
            json!({
                "_id":"XmvIQ4iJ2euOgLYb","type":"feat","name":"Mortal Herald Dedication",
                "system":{"category":"class","level":{"value":12},"prerequisites":{"value":[{"value":"worshipper of a specific deity"},{"value":"master in Religion"}]},
                    "description":{"value":"<p>@UUID[Compendium.pf2e.spells-srd.Item.Atone]</p><p>@UUID[Compendium.pf2e.spells-srd.Item.Heal] or @UUID[Compendium.pf2e.spells-srd.Item.Harm]</p>"}}
            }),
        ),
        // The Atone ritual precedes the innate Heal and Harm references.
        (
            "spells-srd",
            json!({"_id":"7Fd4lxozd11MQ55N","type":"spell","name":"Atone","system":{"level":{"value":4},"ritual":{},"traits":{"value":[],"traditions":[]}}}),
        ),
        (
            "spells-srd",
            json!({"_id":"rfZpqmj0AIIdkVIs","type":"spell","name":"Heal","system":{"level":{"value":1},"traits":{"value":[],"traditions":["divine","primal"]}}}),
        ),
        (
            "spells-srd",
            json!({"_id":"wdA52JJnsuQWeyqz","type":"spell","name":"Harm","system":{"level":{"value":1},"traits":{"value":[],"traditions":["divine"]}}}),
        ),
        (
            "feats-srd",
            json!({
                "_id":"OrdinaryFollow01","type":"feat","name":"General",
                "system":{"category":"class","prerequisites":{"value":[{"value":"you follow a deity"}]}}
            }),
        ),
        (
            "deities",
            json!({"_id":"sZrdzh0ANQnZGXJb","type":"deity","name":"Torag","system":{}}),
        ),
        (
            "deities",
            json!({"_id":"OtherPantheon001","type":"deity","name":"Pantheon","system":{}}),
        ),
    ]);
    let mut projection = ChoiceProjection::new(&reader).unwrap();
    let torag = id("deities:sZrdzh0ANQnZGXJb");
    let pantheon = id("deities:OtherPantheon001");
    let owner = id(INDIVIDUAL_OWNER);
    let source = id("classfeatures:ONKUKCdsbGwhVoUb");
    let restricted = |member| {
        request(
            &follows(),
            Binding {
                individual: true,
                member,
                ..Default::default()
            },
        )
    };
    assert_invalid(&projection, &restricted(None));
    let general = request(&follows(), Binding::default());
    let (_, _, unverified) = overview(&projection, &general);
    assert_eq!(unverified.dependents.len(), 1);
    assert_eq!(unverified.dependents[0].title, "General");
    projection.catalog.routes.push(
        BuildRoute {
            provider: owner,
            decision: decision(None, Terms::Individual),
            candidates: Default::default(),
        }
        .into(),
    );
    projection.catalog.routes.push(
        BuildRoute {
            provider: source,
            decision: decision(Some(BuildChoice::Deity), Terms::Patron),
            candidates: [torag.clone(), pantheon.clone()].into(),
        }
        .into(),
    );
    for (member, kind) in [
        (torag.clone(), FaithKind::Deity),
        (pantheon.clone(), FaithKind::Pantheon),
    ] {
        std::sync::Arc::make_mut(&mut projection.catalog.members).insert(
            member,
            Member {
                families: vec![BuildChoice::Deity],
                faith: Some(Faith {
                    kind,
                    skills: vec!["Crafting".into()],
                    heal: true,
                    harm: false,
                    holy: true,
                    unholy: false,
                    mandatory: false,
                }),
                ..Default::default()
            },
        );
    }
    let (general_worship, _, all) = overview(&projection, &general);
    assert_eq!(
        general_worship.qualifications,
        ["You can worship a deity without gaining class benefits."]
    );
    let avenger = projection.catalog.routes.last().unwrap();
    let training = member_facts(
        &projection.catalog,
        avenger,
        &torag,
        "Torag",
        &[],
        MemberView::Candidate(None),
    )
    .unwrap();
    assert!(training.iter().any(|link| {
        link.title == "Trained in Crafting"
            && link
                .qualifications
                .iter()
                .any(|q| q.contains("choose another skill"))
    }));
    let vindicator = BuildRoute {
        provider: id("classfeatures:QOOwC3S41CKGkxlN"),
        candidates: avenger.candidates.clone(),
        decision: avenger.decision.clone(),
    };
    assert!(
        !member_facts(
            &projection.catalog,
            &vindicator,
            &torag,
            "Torag",
            &[],
            MemberView::Candidate(None)
        )
        .unwrap()
        .iter()
        .any(|link| link.title == "Trained in Crafting")
    );
    let mut invalid_provider = request(
        &Target::Trained("Crafting".into()),
        Binding {
            member: Some(torag.clone()),
            provider: Some(avenger.provider.clone()),
            ..Default::default()
        },
    );
    assert_invalid(&projection, &invalid_provider);
    for direction in [
        ProgressionPathDirection::Incoming,
        ProgressionPathDirection::Outgoing,
    ] {
        invalid_provider.read = ProgressionSubjectRead::Connections {
            direction,
            offset: 0,
            scope: None,
        };
        assert_invalid(&projection, &invalid_provider);
    }
    assert_eq!(all.dependents.len(), 2);
    assert_invalid(&projection, &restricted(Some(pantheon.clone())));
    let (_, _, broad) = overview(
        &projection,
        &request(
            &follows(),
            Binding {
                individual: false,
                member: Some(pantheon),
                ..Default::default()
            },
        ),
    );
    assert_eq!(broad.dependents.len(), 1);
    let request = restricted(Some(torag.clone()));
    let (node, incoming, outgoing) = overview(&projection, &request);
    assert_eq!(node.label, "Worship an individual deity");
    assert!(
        node.qualifications
            .iter()
            .any(|n| n == "You can worship a deity without gaining class benefits.")
    );
    assert_eq!(incoming.facts.len(), 1);
    assert_eq!(outgoing.dependents.len(), 1);
    let row = &outgoing.dependents[0];
    assert_eq!(row.navigation.record_key, INDIVIDUAL_OWNER);
    assert_eq!(row.level, Some(12));
    assert!(row.qualifications[0].contains("Crafting"));
    let requirements = row.requirements[0].children();
    assert_eq!(requirements.len(), 2);
    assert_eq!(
        requirements[0].destination.as_ref().unwrap().visit_scope,
        request.visit_scope
    );
    let mut moved = requirements[0].clone();
    moved.source_location.as_mut().unwrap().field =
        "/system/prerequisites/value/1/value".to_string();
    annotate(
        &projection.catalog,
        INDIVIDUAL_OWNER,
        std::slice::from_mut(&mut moved),
        None,
    )
    .unwrap();
    assert!(moved.destination.is_none() && moved.subject_key.is_none());
    let mut religion = general.clone();
    religion.key = skill_rank_subject_key(
        ProficiencySubject::Skill {
            name: "Religion".into(),
        },
        ProficiencyRank::Master,
    )
    .unwrap();
    for read in [
        ProgressionSubjectRead::Overview {},
        ProgressionSubjectRead::Connections {
            direction: ProgressionPathDirection::Outgoing,
            offset: 0,
            scope: None,
        },
    ] {
        religion.read = read;
        let result = subject(&projection, &religion).unwrap().unwrap();
        let outgoing = match result {
            ProgressionSubjectResult::Overview { outgoing, .. } => *outgoing,
            ProgressionSubjectResult::Connections { page, .. } => page,
            _ => unreachable!(),
        };
        let worship = &outgoing.dependents[0].requirements[0].children()[0];
        assert_eq!(
            worship.destination.as_ref().unwrap().visit_scope,
            restricted(None).visit_scope
        );
    }
    let named = Target::Condition(BuildCondition::Divine(Divine::Worships {
        deity: ConditionReference { record_key: torag },
    }));
    let (name, up, down) = overview(&projection, &self::request(&named, Binding::default()));
    assert!(name.navigation.is_none());
    assert!(name.facts.is_empty());
    assert_eq!(name.related[0].visit_scope, request.visit_scope);
    assert_eq!(up.facts.len(), 1);
    assert!(down.dependents.is_empty());
    let mut forged = general;
    forged.visit_scope = Some("fact-v1:{}".into());
    assert_invalid(&projection, &forged);
}

#[test]
fn assurance_options_do_not_share_a_binding_or_assert_mastery() {
    let (reader, _artifact) = prepare(vec![(
        "feats-srd",
        json!({
            "_id":"W6Gl9ePmItfDHji0","type":"feat","name":"Assurance","system":{"category":"skill"}
        }),
    )]);
    let projection = ChoiceProjection::new(&reader).unwrap();
    let target = Target::Condition(BuildCondition::Fact(
        BuildFact::AssuranceInRecallKnowledgeSkill {
            assurance: id("feats-srd:W6Gl9ePmItfDHji0"),
            minimum: ProficiencyRank::Expert,
        },
    ));
    let receipt = Contribution {
        record: id("backgrounds:HWOGbaRGXazklBMT"),
        subject: key(&target).unwrap(),
        source: Source::Assurance {
            skills: vec!["Arcana".into(), "Nature".into()],
            conditional: false,
        },
    };
    let forward = contributions(&projection, vec![receipt], None).unwrap();
    assert_eq!(forward.len(), 2);
    assert_eq!(forward[0].subject, forward[1].subject);
    assert_ne!(forward[0].visit_scope, forward[1].visit_scope);
    for (link, name) in forward.iter().zip(["Arcana", "Nature"]) {
        let scope = Binding::parse(link.visit_scope.as_deref()).unwrap();
        assert_eq!(scope.skill.as_deref(), Some(name));
        assert!(link.qualifications[0].contains(&format!("expert proficiency in {name}")));
        // The local fixture has no verified producer, so even a valid shape is insufficient.
        assert_invalid(&projection, &request(&target, scope));
    }
}

#[test]
fn reserved_source_slots_keep_the_rank_step_and_every_outcome_across_pages() {
    let (reader,_artifact)=prepare((0..101).map(|n|("feats",json!({
        "_id":format!("feat{n:012}"), "type":"feat","name":format!("Training {n:03}"),
        "system":{"category":"skill","rules":[{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.medicine.rank","value":2}]}
    }))).collect());
    let key = skill_rank_subject_key(
        ProficiencySubject::Skill {
            name: "Medicine".into(),
        },
        ProficiencyRank::Expert,
    )
    .unwrap();
    let visit = graph::subject_visit(&reader, &key, None).unwrap().unwrap();
    for count in [1, 99, 100, 101] {
        let extra: Vec<_> = (0..count)
            .map(|n| ProgressionLinkView {
                proposition: None,
                step: None,
                offer_maximum: None,
                witness: format!("source:{n}"),
                role: ProgressionLinkRole::Fact,
                title: format!("Source {n}"),
                subject: ProgressionSubject::Record {
                    record_key: format!("feats:feat{n:012}"),
                },
                visit_scope: None,
                option_count: None,
                qualifications: vec![],
            })
            .collect();
        let mut offset = 0;
        let mut sources = vec![];
        let mut records = vec![];
        loop {
            let result = visits::incoming(Some(&visit), extra.clone(), offset).unwrap();
            let size = result.facts.len() + result.links.len();
            if let Some(next) = result.next_offset {
                assert_eq!(size, 100);
                assert_eq!(next, offset + 100)
            }
            sources.extend(result.facts);
            records.extend(result.links.into_iter().map(|l| l.neighbor.label));
            let Some(next) = result.next_offset else {
                break;
            };
            offset = next;
        }
        assert_eq!(sources, extra);
        assert_eq!(records.len(), 102, "{count} reserved slots");
        assert_eq!(
            records
                .iter()
                .filter(|r| *r == "Trained in Medicine")
                .count(),
            1
        );
        records.retain(|s| s.starts_with("Training"));
        assert_eq!(
            records,
            (0..101)
                .map(|n| format!("Training {n:03}"))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX at the pinned source"]
fn audit_fact_round_trips() {
    use atlas_domain::SelectedClassOption;
    let reader = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::new(&reader).unwrap();
    let catalog = &projection.catalog;
    let avenger = id("classfeatures:ONKUKCdsbGwhVoUb");
    let active = catalog
        .from_provider(&avenger)
        .find(|r| r.decision.choice == Some(BuildChoice::Deity))
        .unwrap();
    let worship = |key| {
        Target::Condition(BuildCondition::Divine(Divine::Worships {
            deity: ConditionReference {
                record_key: id(key),
            },
        }))
    };
    let follows_key = key(&follows()).unwrap();
    let (_, _, all) = overview(&projection, &request(&follows(), Binding::default()));
    assert_eq!(all.dependents.len(), 5);
    for (key, name, skill) in [
        ("deities:sZrdzh0ANQnZGXJb", "Torag", "Crafting"),
        ("deities:Xb1N5YfxboJH26Jh", "Angradd", "Athletics"),
    ] {
        let links = member_facts(
            catalog,
            active,
            &id(key),
            name,
            &[],
            MemberView::Candidate(None),
        )
        .unwrap();
        let link = links
            .iter()
            .find(|l| l.title == format!("Worship {name}"))
            .unwrap();
        assert_eq!(
            link.subject,
            ProgressionSubject::Requirement {
                key: self::key(&worship(key)).unwrap()
            }
        );
        assert!(
            links
                .iter()
                .any(|l| l.title == format!("Trained in {skill}"))
        );
        assert!(
            !links
                .iter()
                .any(|l| matches!(l.title.as_str(), "Healing font" | "Holy sanctification"))
        );
        let (node, incoming, outgoing) =
            overview(&projection, &request(&worship(key), Binding::default()));
        assert_eq!(incoming.facts.len(), 1);
        assert_eq!(outgoing.dependents.len(), 1);
        let dependent = &outgoing.dependents[0];
        assert_eq!(dependent.title, "Forge-Blessed Shot");
        let arms = dependent.requirements[0].children();
        assert_eq!(arms.len(), 2);
        assert!(
            arms.iter()
                .all(|arm| arm.destination.is_some() && arm.navigation.is_some())
        );
        assert!(node.facts.is_empty());
        let individual = node
            .related
            .iter()
            .find(|l| l.title == "Worship an individual deity")
            .unwrap();
        assert_eq!(
            individual.subject,
            ProgressionSubject::Requirement {
                key: follows_key.clone()
            }
        );
        let scoped = request(
            &follows(),
            Binding::parse(individual.visit_scope.as_deref()).unwrap(),
        );
        let (node, incoming, outgoing) = overview(&projection, &scoped);
        assert!(
            node.qualifications
                .iter()
                .any(|s| s == "You can worship a deity without gaining class benefits.")
        );
        assert_eq!(incoming.facts.len(), 1);
        assert_eq!(incoming.facts[0].title, "Choose a deity");
        assert!(!node.facts.iter().any(|link| link.title == "Follow a deity"));
        assert!(
            node.related
                .iter()
                .any(|link| link.title == "Follow a deity")
        );
        assert_eq!(outgoing.dependents.len(), 1);
        let dependent = &outgoing.dependents[0];
        assert_eq!(dependent.navigation.record_key, INDIVIDUAL_OWNER);
        assert_eq!(dependent.level, Some(12));
        assert!(dependent.qualifications.iter().any(|q| q.contains(skill)));
        let leaves = dependent.requirements[0].children();
        assert_eq!(
            leaves[0].destination.as_ref().unwrap().visit_scope,
            scoped.visit_scope
        );
        assert_eq!(leaves[1].children().len(), 2);
    }
    let leaf = Target::Condition(BuildCondition::Selection(Selection::ClassOption {
        selector: SelectedClassOption::DruidOrder,
        option: ConditionReference {
            record_key: id("classfeatures:u4nlOzPj2WHkIj9l"),
        },
    }));
    let (_, incoming, outgoing) = overview(&projection, &request(&leaf, Binding::default()));
    assert_eq!(incoming.facts[0].title, "Choose a druidic order");
    assert_eq!(
        outgoing
            .dependents
            .iter()
            .find(|e| e.title == "Plant Shape")
            .unwrap()
            .requirements[0]
            .children()
            .len(),
        2
    );
    let req = request(&Target::Trained("Medicine".into()), Binding::default());
    let mut result = subject(&projection, &req).unwrap().unwrap();
    choices::totals::subject(&projection, &mut result).unwrap();
    let ProgressionSubjectResult::Overview {
        node,
        incoming,
        outgoing: medicine,
        ..
    } = result
    else {
        unreachable!()
    };
    assert!(node.option_count.is_none());
    assert_eq!(
        incoming
            .links
            .iter()
            .filter(|link| link.neighbor.label == "Learn by Watching")
            .count(),
        1
    );
    assert_eq!(medicine.dependents.len(), 17);
    let battle = medicine
        .dependents
        .iter()
        .find(|e| e.title == "Battle Medicine")
        .unwrap();
    assert_eq!(battle.option_count, Some(4));
    for (member, count) in [
        ("classfeatures:4Y2Bt7bvuOeptAqS", 1),
        ("classfeatures:gyN8OZZ3txxIAKLf", 1),
        ("classfeatures:nJLKij2UY2nxVmb9", 1),
        ("classfeatures:qle7hjEReQK0nByC", 1),
        ("classfeatures:u9U4ySRgjX77gwsq", 1),
        ("classfeatures:vt0idZAV9EDD1UN1", 2),
    ] {
        let member = id(member);
        let route = catalog
            .routes
            .iter()
            .find(|r| {
                r.candidates.contains(&member)
                    && matches!(
                        r.decision.choice,
                        Some(BuildChoice::Fascination | BuildChoice::FatalMethod)
                    )
            })
            .unwrap();
        let links = member_facts(
            catalog,
            route,
            &member,
            &member_title(&projection, &member).unwrap(),
            &[],
            MemberView::Candidate(None),
        )
        .unwrap();
        assert_eq!(links.len(), 1);
        let ProgressionSubject::Requirement { key } = &links[0].subject else {
            unreachable!()
        };
        let (_, incoming, outgoing) = overview(
            &projection,
            &request(&Target::from_key(key).unwrap(), Binding::default()),
        );
        assert_eq!(incoming.facts.len(), 1);
        assert_eq!(outgoing.dependents.len(), count);
    }
    let herald = Binding {
        member: None,
        individual: true,
        ..Default::default()
    };
    let (_, incoming, _) = overview(&projection, &request(&follows(), herald));
    let read = ProgressionSubjectRequest {
        key: "deity".into(),
        visit_scope: incoming.facts[0].visit_scope.clone(),
        artifact_generation: "test".into(),
        read: ProgressionSubjectRead::ChoiceOverview { paths_only: false },
    };
    let ProgressionSubjectResult::ChoiceOverview { sources, .. } =
        choices::subject(&projection, &read).unwrap()
    else {
        unreachable!()
    };
    assert_eq!(sources.entries.len(), 6);
    for source in sources.entries {
        assert_eq!(source.choice.option_count, Some(419));
    }
    let possession = Target::Condition(BuildCondition::Divine(Divine::HasFont {
        font: DivineFont::Heal,
    }));
    let (_, incoming, _) = overview(&projection, &request(&possession, Binding::default()));
    let read = ProgressionSubjectRequest {
        visit_scope: incoming.facts[0].visit_scope.clone(),
        ..read
    };
    let ProgressionSubjectResult::ChoiceOverview { sources, .. } =
        choices::subject(&projection, &read).unwrap()
    else {
        unreachable!()
    };
    assert_eq!(sources.entries.len(), 1);
    assert_eq!(sources.entries[0].provider.label, "Cleric");
    let mut local = std::collections::BTreeMap::new();
    for family in [
        OperandFamily::Language,
        OperandFamily::LanguageCount,
        OperandFamily::Assurance,
    ] {
        let operands = reader.fact_operands(family).unwrap();
        assert!(!operands.is_empty());
        for subject in operands {
            let contributions = reader.fact_contributions(catalog, &subject).unwrap();
            assert!(!contributions.is_empty());
            if matches!(
                family,
                OperandFamily::Language | OperandFamily::LanguageCount
            ) {
                let officer = contributions
                    .iter()
                    .find(|c| c.record == id("feats-srd:ciI4pld6HFRUjFB6"));
                let common = matches!(Target::from_key(&subject),Some(Target::Condition(BuildCondition::Character(Character::Language{language}))) if language=="jotun");
                assert_eq!(
                    officer.is_some(),
                    common || matches!(family, OperandFamily::LanguageCount)
                );
                let heritor = contributions
                    .iter()
                    .find(|c| c.record == id("backgrounds:mxJRdRSMsyZfBf5c"))
                    .unwrap();
                let qualifier = note(&heritor.source, &Target::from_key(&subject).unwrap(), None);
                assert!(qualifier.starts_with("If you gain Multilingual"));
                assert!(qualifier.contains("restrictions"));
                let linguist = contributions
                    .iter()
                    .find(|c| c.record == id("feats-srd:u6SDVWbzHnBBPNMo"))
                    .unwrap();
                assert_eq!(
                    linguist.source,
                    Source::MultilingualAward {
                        conditional: false,
                        awards: 2
                    }
                );
                assert!(
                    contributions
                        .iter()
                        .any(|c| c.record == id("feats-srd:P9HCz0uR6xPHuw72"))
                );
            }
            for contribution in &contributions {
                let matches = local
                    .entry(contribution.record.clone())
                    .or_insert_with(|| reader.local_facts(catalog, &contribution.record).unwrap());
                assert!(matches.contains(contribution), "{contribution:?}");
            }
            if matches!(family, OperandFamily::Assurance) {
                let stargazer = contributions
                    .iter()
                    .find(|c| c.record == id("backgrounds:HWOGbaRGXazklBMT"))
                    .unwrap();
                let Source::Assurance {
                    skills,
                    conditional: false,
                } = &stargazer.source
                else {
                    unreachable!()
                };
                assert_eq!(skills, &["Arcana", "Nature", "Occultism"]);
                let picks =
                    super::contributions(&projection, vec![stargazer.clone()], None).unwrap();
                assert_eq!(picks.len(), 3);
                for (skill, pick) in skills.iter().zip(picks) {
                    let binding = Binding::parse(pick.visit_scope.as_deref()).unwrap();
                    assert_eq!(binding.skill.as_ref(), Some(skill));
                    let req = request(&Target::from_key(&subject).unwrap(), binding);
                    let (node, incoming, outgoing) = overview(&projection, &req);
                    assert_eq!(node.visit_scope, pick.visit_scope);
                    let source = incoming
                        .facts
                        .iter()
                        .find(|link| link.title == "Stargazer")
                        .unwrap();
                    assert_eq!(source.witness, pick.witness);
                    assert!(source.qualifications[0].contains(&format!("Assurance in {skill}.")));
                    assert!(
                        incoming
                            .facts
                            .iter()
                            .all(|link| link.qualifications[0].contains(skill))
                    );
                    let automatic = &outgoing.dependents[0];
                    assert_eq!(automatic.title, "Automatic Knowledge");
                    assert!(automatic.qualifications.iter().any(|q| q.contains(skill)));
                    assert!(automatic.requirements[0].children().iter().any(|leaf| {
                        leaf.destination
                            .as_ref()
                            .is_some_and(|destination| destination.visit_scope == pick.visit_scope)
                    }));
                }
                let invalid = request(
                    &Target::from_key(&subject).unwrap(),
                    Binding {
                        skill: Some("Athletics".into()),
                        ..Default::default()
                    },
                );
                assert_invalid(&projection, &invalid);
            }
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX at the pinned source"]
fn audit_exemplar_traditions() {
    use SpellTradition::*;
    let reader = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::focused(&reader, None, false).unwrap();
    let catalog = &projection.catalog;
    let member = id("classfeatures:ZHabYxSgYK0XbjhM");
    assert!(catalog.members[&member].tradition.is_none());
    let borrowed = id("feats-srd:CN7tu5H6wTe9ENmO");
    let borrowed_route = catalog
        .from_provider(&borrowed)
        .find(|r| r.candidates.contains(&member))
        .unwrap();
    let alternatives = additional_targets(&projection, borrowed_route).unwrap();
    assert!(
        member_facts(
            catalog,
            borrowed_route,
            &member,
            "Draconic",
            &alternatives,
            MemberView::Detail
        )
        .unwrap()
        .is_empty()
    );
    for (any_of, names, consumer) in [
        (vec![Arcane], "arcane", "feats-srd:qxh4evekG28Gt1vj"),
        (vec![Divine], "divine", "feats-srd:WHOCaVobY7N3UTtA"),
        (vec![Occult], "occult", "feats-srd:lL2fQJ2oRyBgga8Q"),
        (vec![Primal], "primal", "feats-srd:K3TasgeZLJQ84qtZ"),
        (
            vec![Divine, Occult],
            "divine or occult",
            "feats-srd:YGBPIpHaOgCsa2qO",
        ),
    ] {
        let note = format!("Only if you choose an exemplar with the {names} tradition.");
        let target = Target::Condition(BuildCondition::Selection(Selection::Tradition {
            selector: TraditionSelector::SorcererBloodline,
            any_of,
        }));
        let req = request(&target, Binding::default());
        let (_, incoming, _) = overview(&projection, &req);
        let mut choice = ProgressionSubjectRequest {
            read: ProgressionSubjectRead::ChoiceOverview { paths_only: false },
            key: BuildChoice::Bloodline.id().into(),
            visit_scope: incoming.facts[0].visit_scope.clone(),
            ..req.clone()
        };
        let ProgressionSubjectResult::ChoiceOverview { sources, .. } =
            choices::subject(&projection, &choice).unwrap()
        else {
            unreachable!()
        };
        let mut providers = sources
            .entries
            .iter()
            .map(|s| s.provider.label.as_str())
            .collect::<Vec<_>>();
        providers.sort();
        assert_eq!(providers, ["Sorcerer", "Sorcerer Dedication"]);
        for source in sources.entries {
            choice.visit_scope = source.choice.visit_scope;
            let ProgressionSubjectResult::ChoiceOverview {
                options: Some(options),
                ..
            } = choices::subject(&projection, &choice).unwrap()
            else {
                unreachable!()
            };
            let candidate = options
                .entries
                .iter()
                .find(|e| e.navigation.record_key == member.to_string())
                .unwrap();
            assert!(candidate.qualifications.contains(&note));
            let expected = ProgressionSubject::Requirement {
                key: req.key.clone(),
            };
            let matching = candidate
                .facts
                .iter()
                .filter(|link| link.subject == expected)
                .collect::<Vec<_>>();
            assert_eq!(matching.len(), 1);
            let link = matching[0];
            assert!(link.qualifications.contains(&note));
            let scoped = request(
                &target,
                Binding::parse(link.visit_scope.as_deref()).unwrap(),
            );
            let (node, incoming, outgoing) = overview(&projection, &scoped);
            assert!(node.qualifications.contains(&note));
            assert!(incoming.facts[0].qualifications.contains(&note));
            assert!(
                outgoing
                    .dependents
                    .iter()
                    .any(|e| e.navigation.record_key == consumer)
            );
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX at the pinned source"]
fn audit_member_training() {
    use std::collections::BTreeSet;
    let reader = super::super::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let projection = ChoiceProjection::focused(&reader, None, false).unwrap();
    let catalog = &projection.catalog;
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "feats-srd:vhw3n86TEs6laopA",
            "classfeatures:u4nlOzPj2WHkIj9l",
            &["Diplomacy"],
        ),
        (
            "feats-srd:9onf3uGvZRnNLPR6",
            "classfeatures:u4nlOzPj2WHkIj9l",
            &[],
        ),
        (
            "feats-srd:5UQagWB13Z8xR5Z6",
            "classfeatures:vhW3glAaEfq2DKrw",
            &["Diplomacy", "Religion"],
        ),
        (
            "feats-srd:5UQagWB13Z8xR5Z6",
            "classfeatures:ZHabYxSgYK0XbjhM",
            &["Intimidation", "Arcana", "Religion", "Occultism", "Nature"],
        ),
        // Unresolved at this pin. Demonic's Religion predicate in /system/rules/1
        // spells the slug "crossblooded-evolutionn" and yields UnsupportedCondition.
        (
            "feats-srd:5UQagWB13Z8xR5Z6",
            "classfeatures:w5koctOVrEcpxTIq",
            &["Intimidation"],
        ),
        (
            "feats-srd:CN7tu5H6wTe9ENmO",
            "classfeatures:vhW3glAaEfq2DKrw",
            &[],
        ),
        (
            "feats-srd:y0vdu6DGhKKElmE6",
            "classfeatures:FdLx4VODZEYLGOK9",
            &["Arcana"],
        ),
        (
            "feats-srd:y0vdu6DGhKKElmE6",
            "classfeatures:v2JQB6j3VIKWqPpQ",
            &["Religion"],
        ),
        (
            "feats-srd:USt0jwK8XI5loG4E",
            "classfeatures:qRLRrHf0kzaJ7xt0",
            &["Deception", "Intimidation"],
        ),
        (
            "feats-srd:OUNj8nXTHwGcEdlh",
            "classfeatures:RI2EMRBBPNSoTJXu",
            &["Nature"],
        ),
        (
            "feats-srd:SwzPqEsLzZpNufvm",
            "classfeatures:hippAZGFRtFd26dd",
            &["Diplomacy", "Religion"],
        ),
        (
            "feats-srd:eAlrvPVb8qt8Lruw",
            "classfeatures:4lGhbEjlEoGP4scl",
            &["Acrobatics", "Diplomacy"],
        ),
        (
            "feats-srd:CbfszeYw3cf99kdv",
            "classfeatures:X11Y3T1IzmtNqGMV",
            &[],
        ),
    ];
    // A valid grant does not make an unrelated origin filter valid.
    let mut origin = Binding {
        member: Some(id("classfeatures:3qqvnC2U8W26yae7")),
        provider: Some(id("classes:15Yc1r6s9CEhSTMe")),
        ..Default::default()
    };
    let trained = Target::Trained("Occultism".into());
    origin.origin_fact = Some(key(&trained).unwrap());
    assert!(
        subject(&projection, &request(&trained, origin.clone()))
            .unwrap()
            .is_some()
    );
    origin.origin_fact = Some(key(&Target::Trained("Athletics".into())).unwrap());
    assert_invalid(&projection, &request(&trained, origin));
    for &(source, member, expected) in cases {
        let provider = id(source);
        let member = id(member);
        let route = catalog
            .from_provider(&provider)
            .find(|r| r.candidates.contains(&member))
            .unwrap();
        let choice = route.decision.choice.unwrap();
        let member_links = member_facts(
            catalog,
            route,
            &member,
            &member_title(&projection, &member).unwrap(),
            &[],
            MemberView::Detail,
        )
        .unwrap();
        let training_links = member_links
            .iter()
            .filter_map(|link| {
                let ProgressionSubject::Requirement { key } = &link.subject else {
                    return None;
                };
                let Target::Trained(name) = Target::from_key(key)? else {
                    return None;
                };
                Some((name, link))
            })
            .collect::<Vec<_>>();
        let actual = training_links
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(training_links.len(), expected.len(), "{source}");
        assert_eq!(actual, expected.iter().copied().collect(), "{source}");
        for skill in [
            "Deception",
            "Diplomacy",
            "Religion",
            "Occultism",
            "Arcana",
            "Society",
            "Stealth",
            "Nature",
            "Intimidation",
            "Acrobatics",
        ] {
            let target = Target::Trained(skill.into());
            assert_eq!(
                atlas_search::facts::matches(
                    &key(&target).unwrap(),
                    &provider,
                    &route.decision,
                    &member,
                    catalog
                ),
                expected.contains(&skill),
                "{source} {skill}"
            );
        }
        for (name, link) in training_links {
            let binding = Binding::parse(link.visit_scope.as_deref()).unwrap();
            let req = request(&Target::Trained(name), binding);
            let (node, incoming, _) = overview(&projection, &req);
            assert!(
                node.qualifications
                    .iter()
                    .any(|n| n.contains("already trained")),
                "{source} {:?}",
                node.qualifications
            );
            assert_eq!(incoming.facts.len(), 1);
            let upstream = &incoming.facts[0];
            assert_eq!(upstream.title, choices::title(choice));
            let req = ProgressionSubjectRequest {
                read: ProgressionSubjectRead::ChoiceOverview { paths_only: false },
                key: choice.id().into(),
                visit_scope: upstream.visit_scope.clone(),
                ..req
            };
            let ProgressionSubjectResult::ChoiceOverview {
                active: Some(active),
                options: Some(options),
                ..
            } = choices::subject(&projection, &req).unwrap()
            else {
                unreachable!()
            };
            assert_eq!(
                active.provider.subject,
                ProgressionSubject::Record {
                    record_key: source.to_owned()
                }
            );
            let candidate = options
                .entries
                .iter()
                .find(|e| e.navigation.record_key == member.to_string())
                .unwrap();
            assert!(candidate.facts.contains(link));
        }
    }
    let (_, incoming, _) = overview(
        &projection,
        &request(&Target::Trained("Diplomacy".into()), Binding::default()),
    );
    for choice in [
        BuildChoice::Deity,
        BuildChoice::Order,
        BuildChoice::Bloodline,
        BuildChoice::Eidolon,
        BuildChoice::Methodology,
        BuildChoice::Style,
        BuildChoice::Root,
    ] {
        assert_eq!(
            incoming
                .facts
                .iter()
                .filter(|l| l.title == choices::title(choice))
                .count(),
            1,
            "{choice:?}"
        );
    }
    assert!(!incoming.links.is_empty());
}

#[test]
fn only_a_deity_with_both_fonts_requires_a_choice() {
    let deity = id("deities:sZrdzh0ANQnZGXJb");
    let route = BuildRoute {
        provider: id("classes:EizrWvUPMS67Pahd"),
        decision: decision(Some(BuildChoice::Deity), Terms::Devotion),
        candidates: [deity.clone()].into(),
    };
    let mut catalog = BuildCatalog::default();
    let fonts = [DivineFont::Heal, DivineFont::Harm]
        .map(|font| Target::Condition(BuildCondition::Divine(Divine::HasFont { font })));
    for (heal, harm) in [(true, false), (false, true), (true, true)] {
        std::sync::Arc::make_mut(&mut catalog.members).insert(
            deity.clone(),
            Member {
                families: vec![BuildChoice::Deity],
                faith: Some(Faith {
                    kind: FaithKind::Deity,
                    skills: vec![],
                    heal,
                    harm,
                    holy: true,
                    unholy: false,
                    mandatory: false,
                }),
                ..Default::default()
            },
        );
        let links = member_facts(
            &catalog,
            &route,
            &deity,
            "Deity",
            &fonts,
            MemberView::Detail,
        )
        .unwrap();
        for (target, permitted) in fonts.iter().zip([heal, harm]) {
            let subject = ProgressionSubject::Requirement {
                key: key(target).unwrap(),
            };
            let link = links.iter().find(|link| link.subject == subject);
            assert_eq!(link.is_some(), permitted);
            if let Some(link) = link {
                assert_eq!(
                    link.qualifications
                        .iter()
                        .any(|q| q.contains("Choose one font")),
                    heal && harm
                );
            }
        }
    }
}
