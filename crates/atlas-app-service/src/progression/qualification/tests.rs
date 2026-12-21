use super::*;
use crate::progression::{PAGE_SIZE, access, graph, graph_preparation, path_page};
use atlas_app_model::{
    ProgressionAccessPoolKind, ProgressionConnectionScope, ProgressionPathDirection,
    ProgressionRequirementCoverage,
};
use atlas_domain::Attribute;
use atlas_domain::ProficiencyRank;
use atlas_record::progression::{ProgressionIndex, prepare};
use atlas_search::{
    GetRecordsRequest,
    test_support::{input, open_input_fixture, record},
};
use serde_json::{Value, json};

fn any(path: &str, children: Vec<Requirement>) -> Requirement {
    requirement(path, Fact::AnyOf { children })
}
fn requirement(path: &str, body: Fact) -> Requirement {
    Requirement {
        label_is_summary: false,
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

fn declared(route: &Occurrence) -> Option<&Declaration> {
    match &route.mechanism {
        Mechanism::DeclaredGrant { declaration } => declaration.as_deref(),
        _ => None,
    }
}

#[test]
fn guarded_substitution_displays_the_original_threshold_and_cites_the_provider() {
    let key = RecordKey::parse("feats-srd:exampleprovider1").unwrap();
    let mut skill = requirement(
        "master",
        Fact::Proficiency {
            subject: ProficiencySubject::Skill {
                name: "Crafting".into(),
            },
            minimum: ProficiencyRank::Master,
            rank_label: "Master".into(),
        },
    );
    skill.label = "Master in Crafting".into();
    let mut changed = skill.clone();
    show_alternative(
        &mut changed,
        &proof::Alternative {
            skill: "Survival".into(),
            class: "ranger".into(),
        },
        &description(&key),
    );
    let group = &changed;
    assert_eq!(
        group.label,
        "Master in Crafting, or master in Survival if you’re a ranger"
    );
    assert_eq!(group.children()[0], skill);
    let branch = &group.children()[1];
    assert!(matches!(branch.body, Fact::AllOf { .. }));
    assert!(
        matches!(&branch.children()[0].body,Fact::Proficiency{subject:ProficiencySubject::Skill{name},minimum:ProficiencyRank::Master,..} if name=="Survival")
    );
    assert!(
        matches!(&branch.children()[1].body,Fact::Condition{condition:ProgressionConditionView::Projected(ProgressionProjectedCondition::ClassIs{class})} if class=="ranger")
    );
    assert_eq!(
        branch.source_location.as_ref().unwrap().record.to_string(),
        key.to_string()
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
    let training = json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.intimidation.rank","value":1});
    let grant =
        json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Intimidating Glare"});
    let mut optional = training.clone();
    optional["predicate"] = json!(["class:rogue"]);
    let mut delayed = grant.clone();
    delayed["predicate"] = json!([{"gte":["self:level",7]}]);
    delayed["reevaluateOnUpdate"] = json!(true);
    let mut unbound = grant.clone();
    unbound["predicate"] = json!(["item:selection:unknown:never"]);
    let mut unrelated = training.clone();
    unrelated["path"] = json!("system.skills.society.rank");
    let mut previous_rank = training.clone();
    previous_rank["value"] = json!(2);
    previous_rank["predicate"] = json!(["skill:intimidation:rank:1"]);
    for (i, rules) in [
        json!([training, grant]),
        json!([grant, training]),
        json!([optional, grant]),
        json!([training, delayed]),
        json!([training, unbound]),
        json!([unrelated, grant]),
        json!([previous_rank, training, grant]),
        json!([
            {"key":"ChoiceSet","flag":"skill","choices":[{"value":"arcana","label":"Arcana"},{"value":"nature","label":"Nature"}]},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","value":1},
            grant
        ]),
    ]
    .into_iter()
    .enumerate()
    {
        records.push(feat(
            &format!("training{i:08}"),
            &format!("Skill grant {i}"),
            &[],
            if i==7 {"<p>You are trained in Intimidation and gain the @UUID[Compendium.pf2e.feats-srd.Item.Intimidating Glare] skill feat.</p>"} else {""},
            &[],
            rules,
        ));
    }
    let mut index = ProgressionIndex::new().unwrap();
    for entry in &records {
        index.insert(&entry.record, &entry.source_path);
    }
    for entry in &mut records {
        entry.progression = prepare(
            &atlas_record::progression::RuleInputs::read(&entry.record),
            &entry.source_path,
            &index,
            &entry.content,
        );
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
        &mut access::Projection::new(&reader, true),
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
        access::reverse(
            &mut access::Projection::new(&reader, true),
            &inventor,
            0,
            PAGE_SIZE
        )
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
    let linked = occurrence("feats-srd:training00000007")
        .qualification
        .as_ref()
        .unwrap();
    assert_eq!(linked.route_requirements, Residual::Covered);
    assert!(
        linked
            .evidence
            .iter()
            .any(|e| e.location.field == "/system/description/value")
    );
    for (i, field) in [Some(0), Some(1), None, None, None, None, Some(1)]
        .into_iter()
        .enumerate()
    {
        let qualification = occurrence(&format!("feats-srd:training{i:08}"))
            .qualification
            .as_ref()
            .unwrap();
        if let Some(index) = field {
            assert_eq!(qualification.route_requirements, Residual::Covered);
            let proof = qualification
                .evidence
                .iter()
                .find(|e| e.kind == EvidenceKind::Training)
                .unwrap();
            assert_eq!(proof.location.field, format!("/system/rules/{index}"));
            assert_eq!(
                proof.location.record.to_string(),
                format!("feats-srd:training{i:08}")
            );
        } else {
            assert!(
                matches!(
                    qualification.route_requirements,
                    Residual::Conditional { .. }
                ),
                "{i}: {qualification:?}"
            );
        }
    }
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
        Some(Expression::Test(
            atlas_domain::GuardTest::Unsupported { .. }
        ))
    ));
}
