use super::*;
use crate::progression::{PAGE_SIZE, access, graph, graph_preparation, path_page};
use atlas_app_model::ProgressionAccessRole;
use atlas_app_model::{
    ProgressionAccessPoolKind, ProgressionConnectionScope, ProgressionPathDirection,
    ProgressionRequirementCoverage,
};
use atlas_domain::Attribute;
use atlas_record::progression::{ProgressionIndex, prepare};
use atlas_search::{
    GetRecordsRequest,
    test_support::{input, open_input_fixture, record},
};
use serde_json::{Value, json};

fn all(path: &str, children: Vec<Requirement>) -> Requirement {
    requirement(path, Fact::AllOf { children })
}
fn any(path: &str, children: Vec<Requirement>) -> Requirement {
    requirement(path, Fact::AnyOf { children })
}
fn requirement(path: &str, body: Fact) -> Requirement {
    Requirement {
        body,
        label: path.into(),
        link_suffix: None,
        subject_key: None,
        path: path.into(),
        navigation: None,
        has_prerequisites: false,
        source_location: None,
    }
}

fn attribute(path: &str, attribute: Attribute, minimum: i8) -> Requirement {
    requirement(path, Fact::AttributeMinimum { attribute, minimum })
}

#[test]
fn provider_premises_preserve_alternatives_and_stronger_thresholds() {
    use Attribute::{Constitution, Intelligence, Wisdom};
    let a = attribute("a", Constitution, 2);
    let b = attribute("b", Intelligence, 2);
    let c = attribute("c", Constitution, 3);
    let d = attribute("d", Wisdom, 2);
    let alt = any("alt", vec![a.clone(), b.clone()]);
    assert!(!proves(&alt, &a));
    let stronger = any("both", vec![b.clone(), c.clone()]);
    assert!(proves(&stronger, &alt));
    assert!(proves(&all("nested", vec![stronger, d.clone()]), &alt));
    let unknown_arm = any(
        "partial",
        vec![c.clone(), requirement("?", Fact::Unavailable {})],
    );
    assert!(!proves(&unknown_arm, &alt));
    assert!(!proves(&a, &c));
    assert!(proves(&c, &a));
    let tree = all("root", vec![alt, d.clone()]);
    assert_eq!(remaining(&tree, &mut |node| proves(&a, node)), Some(d));

    let mut occurrence = Occurrence {
        kind: ProgressionAccessRole::Grant,
        label: String::new(),
        notes: vec![],
        id: "grant".into(),
        provider: "feats-srd:exampleprovider1".into(),
        target: "feats-srd:exampletarget001".into(),
        printed_level: Some(2),
        mechanism: Mechanism::FixedGrant {
            granted_level: Some(2),
        },
        evidence: vec![],
        qualification: None,
    };
    let same = std::slice::from_ref(&a);
    let silent = qualify(&occurrence, same, same, None, None, &[]);
    assert_eq!(silent.normal_entry, Some(Residual::Covered));
    assert!(matches!(
        silent.route_requirements,
        Residual::Conditional { .. }
    ));
    assert_eq!(silent.prerequisite_policy, Policy::Unresolved);
    assert_eq!(
        serde_json::to_value(silent).unwrap()["normal_entry"]["kind"],
        "covered"
    );
    let retained = qualify(
        &occurrence,
        &[a],
        std::slice::from_ref(&c),
        Some(&Authored::Applies),
        None,
        &[],
    );
    assert_eq!(retained.at_normal_entry().applicable(), [c]);
    let unknown = qualify(&occurrence, &[], &[tree], None, None, &[]);
    assert!(occurrence.qualification.is_none());
    assert_eq!(unknown.prerequisite_policy, Policy::Unresolved);
    assert!(unknown.at_normal_entry().applicable().is_empty());
    let absent = serde_json::to_value(&occurrence).unwrap();
    assert!(absent.get("qualification").is_none());
    occurrence.qualification = Some(Box::new(unknown));
    let wire = serde_json::to_value(occurrence).unwrap();
    assert!(wire["qualification"].get("complete").is_none());
    assert!(
        wire["qualification"]
            .get("additional_requirements")
            .is_none()
    );
}

#[test]
fn authored_words_are_displayable_but_cannot_prove_another_clause() {
    let text = requirement("a family tradition", Fact::AuthoredText {});
    let threshold = attribute("con", Attribute::Constitution, 2);
    let group = |make: fn(&str, Vec<Requirement>) -> Requirement| {
        make("group", vec![threshold.clone(), text.clone()])
    };
    assert!(!proves(&text, &text));
    assert!(!proves(&group(any), &threshold));

    let grant = Occurrence {
        kind: ProgressionAccessRole::Grant,
        label: String::new(),
        notes: vec![],
        id: "grant".into(),
        provider: "feats-srd:exampleprovider1".into(),
        target: "feats-srd:exampletarget001".into(),
        printed_level: Some(2),
        mechanism: Mechanism::FixedGrant {
            granted_level: Some(2),
        },
        evidence: vec![],
        qualification: None,
    };
    let entry = [threshold.clone(), text.clone()];
    let check = |kind, policy| qualify(&grant, &entry, &[group(kind)], policy, None, &[]);
    let applies = check(all, Some(&Authored::Applies));
    assert_eq!(
        applies.route_requirements,
        Residual::Required {
            requirements: vec![group(all)]
        }
    );
    assert_eq!(
        applies.normal_entry,
        Some(Residual::Required {
            requirements: vec![text.clone()]
        })
    );
    assert_eq!(
        applies.at_normal_entry().applicable(),
        std::slice::from_ref(&text)
    );
    let unstated = check(all, None);
    assert_eq!(
        unstated.normal_entry,
        Some(Residual::Conditional {
            requirements: vec![text.clone()]
        })
    );
    assert!(unstated.at_normal_entry().applicable().is_empty());
    assert_eq!(
        check(any, Some(&Authored::Applies)).normal_entry,
        Some(Residual::Covered)
    );
    assert_eq!(
        check(all, Some(&Authored::Waived)).route_requirements,
        Residual::Waived
    );
}

#[test]
fn missing_wording_preserves_the_group_and_its_independent_policy() {
    let group = any(
        "group",
        vec![
            attribute("con", Attribute::Constitution, 2),
            requirement("missing", Fact::Unavailable {}),
        ],
    );
    for policy in [Policy::Applies, Policy::Unresolved] {
        assert_eq!(
            residual(policy, vec![group.clone()]),
            Residual::Incomplete {
                disposition: if policy == Policy::Applies {
                    Disposition::Applicable
                } else {
                    Disposition::Conditional
                },
                requirements: vec![group.clone()]
            }
        );
    }
}

#[test]
fn nested_provider_skill_minima_must_agree_with_the_trigger() {
    let expert = requirement(
        "skill",
        Fact::Proficiency {
            subject: ProficiencySubject::Skill {
                name: "Society".into(),
            },
            minimum: ProficiencyRank::Expert,
            rank_label: "Expert".into(),
        },
    );
    let exact = Expression::SkillRank {
        skill: "Society".into(),
        rank: ProficiencyRank::Trained,
        comparison: Comparison::Exact,
    };
    let children = vec![expert, attribute("wis", Attribute::Wisdom, 2)];
    assert!(!predicate::permits_entry(
        &exact,
        &[all("all", children.clone())]
    ));
    assert!(predicate::permits_entry(&exact, &[any("any", children)]));
}

#[test]
fn entry_deductions_require_one_compatible_provider_branch() {
    let expert = |name: &str| {
        requirement(
            name,
            Fact::Proficiency {
                subject: ProficiencySubject::Skill { name: name.into() },
                minimum: ProficiencyRank::Expert,
                rank_label: "Expert".into(),
            },
        )
    };
    let wisdom = attribute("wis", Attribute::Wisdom, 2);
    let trained = |skill: &str| Expression::SkillRank {
        skill: skill.into(),
        comparison: Comparison::Exact,
        rank: ProficiencyRank::Trained,
    };
    let society = trained("Society");
    let both = Expression::All {
        children: vec![society.clone(), trained("Crafting")],
    };
    let mut choices = vec![expert("Society"), expert("Crafting")];
    for reorder in [false, true] {
        if reorder {
            choices.reverse();
        }
        let mut provider = vec![any("either", choices.clone()), wisdom.clone()];
        if reorder {
            provider.reverse();
        }
        let check = |trigger| {
            let route = Occurrence {
                kind: ProgressionAccessRole::DeclaredGrant,
                id: "grant".into(),
                provider: "provider".into(),
                target: "target".into(),
                label: String::new(),
                printed_level: None,
                notes: vec![],
                qualification: None,
                evidence: vec![],
                mechanism: Mechanism::DeclaredGrant {
                    declaration: Some(Box::new(Declaration {
                        timing: Timing::OnGrant,
                        in_memory_only: None,
                        reevaluate_on_update: None,
                        description: None,
                        expression: Some(Box::new(trigger)),
                    })),
                },
            };
            qualify(
                &route,
                &provider,
                std::slice::from_ref(&wisdom),
                Some(&Authored::Applies),
                Some(ProofContext::Rule),
                &[],
            )
        };
        let blocked = check(both.clone());
        assert!(blocked.normal_entry.is_none());
        assert_eq!(
            blocked.at_normal_entry().applicable(),
            std::slice::from_ref(&wisdom)
        );
        assert_eq!(check(society.clone()).normal_entry, Some(Residual::Covered));
    }
    let unknown = requirement("text", Fact::AuthoredText {});
    assert!(!predicate::permits_entry(
        &both,
        &[any("unclear", vec![unknown, expert("Society")])]
    ));
    assert!(!predicate::permits_entry(
        &both,
        &[all("large", vec![wisdom; 256])]
    ));
}

#[test]
fn a_later_grant_rechecks_the_providers_old_requirements() {
    let threshold = attribute("constitution", Attribute::Constitution, 2);
    let route = Occurrence {
        kind: ProgressionAccessRole::DeclaredGrant,
        label: String::new(),
        notes: vec![],
        id: "later-grant".into(),
        provider: "feats-srd:exampleprovider1".into(),
        target: "feats-srd:exampletarget001".into(),
        printed_level: Some(4),
        mechanism: Mechanism::DeclaredGrant {
            declaration: Some(Box::new(Declaration {
                timing: Timing::Rechecked,
                in_memory_only: Some(true),
                reevaluate_on_update: None,
                expression: None,
                description: None,
            })),
        },
        evidence: vec![],
        qualification: None,
    };
    let result = qualify(
        &route,
        std::slice::from_ref(&threshold),
        std::slice::from_ref(&threshold),
        Some(&Authored::Applies),
        None,
        &[],
    );
    assert_eq!(result.at_normal_entry().applicable(), [threshold]);
}
#[test]
fn a_muse_waiver_leaves_other_conditions_intact() {
    let key = "classfeatures:4ripp6EfdVpS0d60";
    let projected = |fragment: &str, title: &str, field: bool| {
        let clause = format!("Maestro muse or {fragment}");
        let expression = atlas_record::progression::PrerequisiteExpression::Record {
            record_key: RecordKey::parse(key).unwrap(),
            label: title.to_owned(),
            evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
            text_range: Some(atlas_record::progression::TextRange {
                start: clause.len() - fragment.len(),
                end: clause.len(),
            }),
        };
        let fact =
            super::super::requirement_facts::body(&expression, field.then_some(clause.as_str()));
        requirement(title, fact)
    };
    let enigma = projected("Enigma muse", "Enigma", true);
    assert!(!is_record(&enigma, key));
    assert!(!proves(&enigma, &enigma));
    let skill = attribute("intelligence", Attribute::Intelligence, 3);
    let route = Occurrence {
        kind: ProgressionAccessRole::Offer,
        label: String::new(),
        notes: vec![],
        id: "loremaster-offer".into(),
        provider: atlas_record::progression::access::qualification::LOREMASTER.into(),
        target: "feats-srd:c6CS97Zs0DPmInaI".into(),
        printed_level: Some(6),
        mechanism: Mechanism::ArchetypeFeat {
            offered_level: 6,
            skill_feat: false,
        },
        evidence: vec![],
        qualification: None,
    };
    let authored = Authored::WaiveMuse("classfeatures:4ripp6EfdVpS0d60");
    for (fragment, available, waived) in [
        ("Enigma MUSE", true, true),
        ("Enigma muse", false, false),
        ("Enigma class feature", true, false),
        ("Enigma mystery", true, false),
    ] {
        let mut reference = projected(fragment, "Changed title", available);
        reference.link_suffix = Some(" muse".into());
        let result = qualify(
            &route,
            &[],
            &[reference],
            Some(&authored),
            Some(ProofContext::PossibleException),
            &[],
        );
        assert_eq!(!result.waived_requirements.is_empty(), waived, "{fragment}");
    }
    let prose = requirement("a secret pact", Fact::AuthoredText {});
    let tree = [enigma.clone(), skill.clone(), prose.clone()];
    let additional = qualify(
        &route,
        &[],
        &tree,
        Some(&authored),
        Some(ProofContext::PossibleException),
        &[],
    );
    assert_eq!(additional.prerequisite_policy, Policy::Adjusted);
    assert_eq!(additional.waived_requirements, [enigma]);
    assert_eq!(additional.at_normal_entry().applicable(), [skill, prose]);
    assert!(matches!(
        additional.route_requirements,
        Residual::Required { .. }
    ));
    let ordinary = qualify(&route, &[], &tree, None, None, &[]);
    assert_eq!(ordinary.prerequisite_policy, Policy::Applies);
    assert_eq!(ordinary.at_normal_entry().applicable(), tree);
    let mut additional_route = route.clone();
    additional_route.id = "loremaster-additional-offer".into();
    additional_route.qualification = Some(Box::new(additional));
    let mut ordinary_route = route;
    ordinary_route.qualification = Some(Box::new(ordinary));
    let wire = serde_json::to_value([ordinary_route, additional_route]).unwrap();
    assert_eq!(wire[0]["provider"], wire[1]["provider"]);
    assert_eq!(wire[0]["target"], wire[1]["target"]);
    assert_ne!(wire[0]["id"], wire[1]["id"]);
    assert_eq!(
        wire[0]["qualification"]["route_requirements"]["requirements"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        wire[1]["qualification"]["route_requirements"]["requirements"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn waivers_retained_prerequisites_and_triggers_agree_on_existing_reads() {
    let feat = |id: &str,
                name: &str,
                traits: &[&str],
                description: &str,
                prerequisites: &[&str],
                rules: Value| {
        record(
            "feats-srd",
            "Item",
            json!({
                "_id": id, "type": "feat", "name": name, "system": {
                    "category": "class", "level": {"value": 2}, "traits": {"value": traits},
                    "description": {"value": description},
                    "prerequisites": {"value": prerequisites.iter().map(|text| json!({"value": text})).collect::<Vec<_>>()},
                    "rules": rules
                }
            }),
        )
    };
    let mut records = vec![
        feat(
            "JIpjpZ8VneQomkZw",
            "Inventor Dedication",
            &["archetype", "dedication"],
            "<p>You gain the @UUID[Compendium.pf2e.feats-srd.Item.Inventor] skill feat, even if you don't meet the skill feat's requirements.</p>",
            &["Intelligence +2"],
            json!([{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Inventor"}]),
        ),
        feat(
            "XR95taODq1sq82Du",
            "Inventor",
            &[],
            "",
            &["expert in Crafting"],
            json!([]),
        ),
        record(
            "classfeatures",
            "Item",
            json!({
                "_id": "JH6um0St37UrjLNG",
                "type": "feat",
                "name": "Peerless Inventor",
                "system": {
                    "category": "classfeature",
                    "description": { "value": "<p>You are constantly inventing, and your skill at crafting is unimpeachable. You gain the @UUID[Compendium.pf2e.feats-srd.Item.Inventor] skill feat, even if you don't meet its prerequisites.</p>" },
                    "rules": [{ "key": "GrantItem", "uuid": "Compendium.pf2e.feats-srd.Item.Inventor" }]
                }
            }),
        ),
        feat(
            "FFHNGhVapUycx3f5",
            "Three Clear Breaths",
            &["archetype"],
            "<p>You gain the @UUID[Compendium.pf2e.feats-srd.Item.Breath Control], @UUID[Compendium.pf2e.feats-srd.Item.Diehard], and @UUID[Compendium.pf2e.feats-srd.Item.Fast Recovery] feats. You must meet the prerequisites for these feats as normal.</p>",
            &["Constitution +2"],
            json!([{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Fast Recovery"}]),
        ),
        feat(
            "N8Xz5fuW6o7GW124",
            "Fast Recovery",
            &[],
            "",
            &["Constitution +2"],
            json!([]),
        ),
        feat(
            "XseJI9XhKNtZN8pv",
            "Raging Intimidation",
            &[],
            "<p>As soon as you meet the prerequisites for the skill feats @UUID[Compendium.pf2e.feats-srd.Item.Intimidating Glare] and Scare to Death, you gain these feats.</p>",
            &[],
            json!([{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Intimidating Glare",
                "predicate":[{"gte":["skill:intimidation:rank",1]}],"reevaluateOnUpdate":true}]),
        ),
        feat(
            "xQMz6eDgX75WX2ce",
            "Intimidating Glare",
            &[],
            "",
            &["trained in Intimidation"],
            json!([]),
        ),
        feat(
            "UnknownGrant0001",
            "Unknown Grant",
            &[],
            "<p>See @UUID[Compendium.pf2e.feats-srd.Item.Intimidating Glare].</p><h2>Option</h2><p>You gain @UUID[Compendium.pf2e.feats-srd.Item.Intimidating Glare].</p>",
            &[],
            json!([{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Intimidating Glare","predicate":["fixture-condition"]}]),
        ),
    ];
    let mut index = ProgressionIndex::new().unwrap();
    for entry in &records {
        index.insert(&entry.record, &entry.source_path);
    }
    for entry in &mut records {
        entry.progression = prepare(&entry.record, &entry.source_path, &index, &entry.content);
    }
    let mut input = input(records, false);
    input.context.reference_preparation = Some(graph_preparation());
    let preparation_hash = input.context.preparation_sha256().unwrap();
    for record in &mut input.records {
        record
            .preparation_context_hash
            .clone_from(&preparation_hash);
    }
    let (reader, _artifact) = open_input_fixture(input).unwrap();
    let key = |id| RecordKey::parse(&format!("feats-srd:{id}")).unwrap();
    let summary = |key| {
        reader
            .get_records(GetRecordsRequest {
                record_keys: &[key],
            })
            .unwrap()
            .records
            .remove(0)
    };
    let dedication = summary(key("JIpjpZ8VneQomkZw"));
    let inventor = summary(key("XR95taODq1sq82Du"));
    let fixed = access::from_pool(
        &reader,
        &dedication,
        ProgressionAccessPoolKind::FixedGrants,
        0,
        PAGE_SIZE,
    )
    .unwrap();
    let row = &fixed.entries[0];
    let ProgressionRequirementCoverage::Included { tree, .. } = &row.requirements else {
        panic!("normal prerequisites were dropped")
    };
    assert_eq!(tree[0].label, "Expert in Crafting");
    let occurrence = &row.routes[0];
    let waiver = occurrence.qualification.as_deref().unwrap();
    assert_eq!(waiver.prerequisite_policy, Policy::Waived);
    assert!(waiver.at_normal_entry().applicable().is_empty());
    assert_eq!(waiver.evidence[0].location.record, dedication.key);
    assert_eq!(
        access::reverse(&reader, &inventor, 0, PAGE_SIZE)
            .unwrap()
            .entries[0]
            .routes
            .as_slice(),
        std::slice::from_ref(occurrence)
    );
    let graph = path_page(
        &reader,
        &dedication.key,
        ProgressionPathDirection::Outgoing,
        0,
        PAGE_SIZE,
    )
    .unwrap();
    assert_eq!(&graph.entries[0].routes[0], occurrence);

    let grants = |id, direction| {
        graph::record_paths(
            &reader,
            &key(id),
            direction,
            0,
            Some(ProgressionConnectionScope::DeclaredGrants),
            PAGE_SIZE,
        )
        .unwrap()
    };
    let inventor_grants = grants("XR95taODq1sq82Du", ProgressionPathDirection::Incoming);
    let peerless = inventor_grants
        .links
        .iter()
        .find(|link| link.neighbor.label == "Peerless Inventor")
        .and_then(|link| link.route.occurrence())
        .and_then(|route| route.qualification.as_deref())
        .unwrap();
    assert_eq!(peerless.prerequisite_policy, Policy::Waived);
    assert!(peerless.at_normal_entry().applicable().is_empty());

    assert_eq!(
        peerless.evidence[0].location.record.to_string(),
        "classfeatures:JH6um0St37UrjLNG"
    );

    let three = grants("FFHNGhVapUycx3f5", ProgressionPathDirection::Outgoing);
    let retained = three.links[0]
        .route
        .occurrence()
        .unwrap()
        .qualification
        .as_deref()
        .unwrap();
    assert_eq!(retained.normal_entry, Some(Residual::Covered));
    assert!(matches!(
        retained.route_requirements,
        Residual::Required { .. }
    ));
    assert_eq!(retained.prerequisite_policy, Policy::Applies);
    assert!(retained.at_normal_entry().applicable().is_empty());
    let incoming = grants("xQMz6eDgX75WX2ce", ProgressionPathDirection::Incoming);
    let occurrence = |provider: &str| {
        incoming
            .links
            .iter()
            .find_map(|link| {
                let route = link.route.occurrence()?;
                (route.provider == provider).then_some(route)
            })
            .unwrap()
    };
    let raging = occurrence("feats-srd:XseJI9XhKNtZN8pv");
    assert!(
        raging
            .qualification
            .as_ref()
            .unwrap()
            .at_normal_entry()
            .applicable()
            .is_empty()
    );
    assert_eq!(declared(raging).unwrap().timing, Timing::Rechecked);
    // Repeated references to a single target do not identify which passage
    // explains the grant. Keep the provider reading destination instead.
    let unsupported = occurrence("feats-srd:UnknownGrant0001");
    assert!(
        unsupported
            .qualification
            .as_ref()
            .unwrap()
            .evidence
            .is_empty()
    );
    assert!(matches!(
        declared(unsupported).unwrap().expression.as_deref(),
        Some(Expression::Unsupported { .. })
    ));
}

#[test]
fn qualified_identities_and_unreadable_grants_do_not_depend_on_link_text() {
    let provider = "heritages:N36ZR4lh9eCazDaN";
    let expression = atlas_record::progression::PrerequisiteExpression::Record {
        record_key: RecordKey::parse(provider).unwrap(),
        label: "Aiuvarin heritage".into(),
        evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle,
        text_range: Some(atlas_record::progression::TextRange { start: 0, end: 17 }),
    };
    let mut needed = requirement(
        "AIUVARIN",
        super::super::requirement_facts::body(&expression, None),
    );
    needed.link_suffix = Some(" heritage".into());
    let mut route = Occurrence {
        kind: ProgressionAccessRole::Offer,
        label: String::new(),
        notes: vec![],
        id: "route".into(),
        provider: provider.into(),
        target: "feats-srd:exampletarget001".into(),
        printed_level: Some(2),
        mechanism: Mechanism::AncestryFeat {
            trait_key: "aiuvarin".into(),
            pool: None,
        },
        evidence: vec![],
        qualification: None,
    };
    let result = |route: &Occurrence| {
        qualify(
            route,
            &[],
            std::slice::from_ref(&needed),
            Some(&Authored::Applies),
            None,
            &[],
        )
        .route_requirements
    };
    assert_eq!(result(&route), Residual::Covered);
    route.mechanism = Mechanism::DeclaredGrant { declaration: None };
    assert!(matches!(result(&route), Residual::Required { .. }));
    let wire = serde_json::to_value(route).unwrap();
    assert!(wire["mechanism"]["declaration"].is_null());
}
