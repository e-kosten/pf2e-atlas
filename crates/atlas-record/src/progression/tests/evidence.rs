use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{ClassProficiency::*, ProficiencyDecision};

fn background(description: &str, lore: &[&str]) -> SourceBackedRecord {
    record(
        "backgrounds",
        json!({
            "_id":"LoreSelector0001","type":"background","name":"New scholar",
            "system":{"description":{"value":description},"trainedSkills":{"lore":lore,"value":["arcana"]},
                      "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}
        }),
    )
}

#[test]
fn initial_lore_alternatives_prove_only_shared_training() {
    let clause = "You're also trained in the Politics Lore skill or a Lore skill associated with your school.";
    let unreviewed = background(clause, &["Politics Lore"]);
    assert_eq!(award_skills(&unreviewed, 0).fixed.len(), 1);
    assert!(award_skills(&unreviewed, 0).choices.is_empty());
    let reviewed = |text: &str| {
        record(
            "backgrounds",
            json!({
                "_id":"gyqIA8jb50AnYCvw","type":"background","name":"Convocation Scout",
                "system":{"description":{"value":text},"trainedSkills":{"lore":["Politics Lore"],"value":["arcana"]},
                          "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}
            }),
        )
    };
    let provider = reviewed(clause);
    let results = proficiency_evidence(&provider).bindings();
    let row = results
        .iter()
        .find(|r| matches!(r.effect.subject, ProficiencySubject::Lore { .. }))
        .unwrap();
    assert_eq!(row.effect.selection, OutcomeSelection::Named);
    assert!(
        matches!(&row.effect.decision,Some(ProficiencyDecision::LoreAlternative{restriction}) if restriction=="a Lore skill associated with your school")
    );
    assert_eq!(row.effect.written.as_deref(), Some(clause));
    let awards = award_skills(&provider, 0);
    assert_eq!(awards.fixed.len(), 1);
    assert_eq!(
        awards.fixed[0].subject,
        ProficiencySubject::Skill {
            name: "Arcana".into()
        }
    );
    assert_eq!(awards.choices.len(), 1);
    let choice = &awards.choices[0];
    assert_eq!(choice.producer, None);
    assert_eq!(choice.field, "/system/description/value");
    assert_eq!(
        choice.options,
        vec![
            row.effect.subject.clone(),
            ProficiencySubject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore
            }
        ]
    );
    let fixed = background(
        "You're trained in the Arcana skill and the Politics Lore skill.",
        &["Politics Lore"],
    );
    assert_eq!(award_skills(&fixed, 0).fixed.len(), 2);
    for changed in [
        clause.replace("school", "region"),
        clause.replace("skill or", "skill, or"),
        clause.replace("school", "school for 1 day"),
        clause.replace(
            "a Lore skill associated with your school",
            "an unspecified option",
        ),
        clause.replace("Politics", "Old"),
        format!("{clause} {clause}"),
    ] {
        let edited = reviewed(&changed);
        let evidence = proficiency_evidence(&edited);
        assert!(award_skills(&edited, 0).choices.is_empty());
        assert_eq!(evidence.bindings().len(), 1);
        assert_eq!(evidence.diagnostics.len(), 1);
    }
}

#[test]
fn conflicting_lore_spelling_requires_both_exact_witnesses_and_one_slot() {
    let clause = "You're trained in the Performance skill and the Gladiatorial Lore skill.";
    let reviewed = |text: &str, lore: &[&str]| {
        record(
            "backgrounds",
            json!({"_id":"88WyCqU5x1eJ0MK2", "type":"background", "name":"Renamed",
        "system":{"description":{"value":text},"trainedSkills":{"lore":lore,"value":["performance"]},
        "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}}),
        )
    };
    let source = reviewed(clause, &["Gladatorial Lore"]);
    let expected = ProficiencySubject::Lore {
        name: "Gladiatorial Lore".into(),
    };
    let corrected = proficiency_evidence(&source).bindings();
    assert!(
        corrected
            .iter()
            .any(|r| r.effect.written.as_deref() == Some(clause) && r.effect.subject == expected)
    );
    assert!(
        award_skills(&source, 0)
            .fixed
            .iter()
            .any(|g| g.subject == expected)
    );
    for changed in [
        reviewed(
            &clause.replace("Performance", "Athletics"),
            &["Gladatorial Lore"],
        ),
        reviewed(
            &clause.replace("Gladiatorial", "Gladiator"),
            &["Gladatorial Lore"],
        ),
        reviewed(clause, &["Gladatorial Lore", "Academia Lore"]),
        reviewed(clause, &["Gladiatrial Lore"]),
    ] {
        let e = proficiency_evidence(&changed);
        assert!(!e.bindings().iter().any(|r| r.effect.subject == expected));
        assert!(!e.diagnostics.is_empty());
    }
    let fixed = reviewed(clause, &["Gladiatorial Lore"]);
    assert!(
        proficiency_evidence(&fixed)
            .bindings()
            .iter()
            .any(|r| r.effect.subject == expected && r.effect.written.is_none())
    );
}

#[test]
fn literal_skill_choices_need_the_complete_untrained_domain() {
    let mut choices=STANDARD_SKILLS.iter().rev().map(|name|{
        let value=name.to_ascii_lowercase();
        json!({"label":format!("PF2E.Skill.{name}"),"predicate":[format!("skill:{value}:rank:0")],"value":value})
    }).collect::<Vec<_>>();
    let check = |entries: &[Value]| {
        proficiency_evidence(&record(
            "feats-srd",
            json!({
                "_id":"OpenChoice000001","type":"feat","name":"Study",
                "system":{"description":{"value":"You gain the trained proficiency rank in one skill of your choice."},
                          "rules":[{"key":"ChoiceSet","flag":"skill","prompt":"PF2E.SpecificRule.Prompt.Skill","choices":entries},
                                   {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","value":1}]}
            }),
        )).bindings()
    };
    let open = check(&choices);
    assert_eq!(open.len(), STANDARD_SKILLS.len());
    for (i, row) in open.iter().enumerate() {
        assert_eq!(row.effect.selection, OutcomeSelection::Open);
        assert_eq!((row.effect.producer, row.effect.option), (Some(0), Some(i)));
    }
    assert!(
        check(&choices[1..])
            .iter()
            .all(|r| r.effect.selection == OutcomeSelection::Named)
    );
    choices[0]["predicate"] = json!(["skill:arcana:rank:0"]);
    assert!(
        check(&choices)
            .iter()
            .all(|r| r.effect.selection == OutcomeSelection::Named)
    );
    choices[0] = choices[1].clone();
    assert!(
        check(&choices)
            .iter()
            .all(|r| r.effect.selection == OutcomeSelection::Named)
    );
}

fn fixture(path: &str) -> Value {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    serde_json::from_slice(
        &std::fs::read(root.join("packs/pf2e").join(format!("{path}.json"))).unwrap(),
    )
    .unwrap()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_lore_conflicts_and_open_domain() {
    for name in [
        "academic-scion",
        "party-scholar",
        "star-athlete",
        "library-dweller",
        "respected-mentor",
        "working-student",
        "school-medic",
        "ghostwriter",
        "convocation-scout",
        "waste-walker",
    ] {
        let rows = proficiency_evidence(&record(
            "backgrounds",
            fixture(&format!("backgrounds/{name}")),
        ))
        .bindings();
        assert_eq!(
            rows.iter()
                .filter(|r| matches!(
                    r.effect.decision,
                    Some(ProficiencyDecision::LoreAlternative { .. })
                ) && r.effect.selection == OutcomeSelection::Named)
                .count(),
            1,
            "{name}"
        );
    }
    let rows = proficiency_evidence(&record(
        "backgrounds",
        fixture("backgrounds/adventure-paths/fists-of-the-ruby-phoenix/ruby-phoenix-fanatic"),
    ))
    .bindings();
    assert_eq!(
        rows.iter()
            .filter(
                |r| matches!(r.effect.subject, ProficiencySubject::Lore { .. })
                    && r.effect.selection == OutcomeSelection::Fixed
            )
            .count(),
        3
    );
    for name in ["gladiator", "ruby-phoenix-enthusiast"] {
        let rows = proficiency_evidence(&record(
            "backgrounds",
            fixture(&format!("backgrounds/{name}")),
        ))
        .bindings();
        assert!(rows.iter().any(|r| r.effect.subject
            == ProficiencySubject::Lore {
                name: "Gladiatorial Lore".into()
            }));
    }
    let rows = proficiency_evidence(&record(
        "feats-srd",
        fixture("feats/miscellaneous/reincarnated/wisdom-from-another-life"),
    ))
    .bindings();
    assert_eq!(
        rows.iter()
            .filter(|r| r.effect.selection == OutcomeSelection::Open)
            .count(),
        16
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_defense_triggers_preserve_their_source_and_exclusions() {
    use ProficiencyRank::*;
    let mut mountain = fixture("feats/archetype/stalwart-defender/mountain-skin");
    let mut rager = fixture("feats/class/barbarian/level-8/invulnerable-rager");
    let mut signifer = fixture("feats/archetype/hellknight-signifer/signifer-armor-expertise");
    let check = |doc: &Value| proficiency_evidence(&record("feats-srd", doc.clone())).bindings();
    // An unrelated owner retains independent structured training only.
    for (doc, expected) in [(&mountain, 2), (&rager, 1), (&signifer, 0)] {
        let mut copy = doc.clone();
        copy["_id"] = json!("DefenseOrigin001");
        let rows = check(&copy);
        assert_eq!(rows.len(), expected);
        assert!(rows.iter().all(|r| r.effect.rank == Trained));
    }
    let rows = check(&mountain);
    assert_eq!(rows.len(), 8);
    for category in [Medium, Heavy] {
        let mut ranks = Vec::new();
        for row in rows
            .iter()
            .filter(|r| r.effect.subject == ProficiencySubject::ClassCategory { category })
        {
            ranks.push(row.effect.rank);
            if row.effect.rank == Trained {
                assert!(row.condition.is_none());
                continue;
            }
            assert_eq!(row.effect.selection, OutcomeSelection::Automatic);
            let Some(ActivationCondition::Any(terms)) = &row.condition else {
                panic!()
            };
            assert_eq!(terms.len(), 2);
            for &base in [Light, Medium, Heavy].iter().filter(|&&b| b != category) {
                assert!(
                    terms.contains(&ActivationCondition::Test(GuardTest::ClassFeatureRank {
                        class: None,
                        subject: ProficiencySubject::ClassCategory { category: base },
                        rank: row.effect.rank
                    }))
                );
            }
        }
        ranks.sort();
        assert_eq!(ranks, [Trained, Expert, Master, Legendary]);
    }
    let mut ranks = Vec::new();
    for row in check(&rager) {
        ranks.push(row.effect.rank);
        if row.effect.rank == Trained {
            assert!(row.condition.is_none());
            continue;
        }
        assert_eq!(row.effect.level, None);
        assert_eq!(
            row.condition,
            Some(ActivationCondition::Test(GuardTest::ClassFeatureRank {
                class: Some("barbarian".into()),
                subject: ProficiencySubject::ClassCategory { category: Medium },
                rank: row.effect.rank
            }))
        );
    }
    ranks.sort();
    assert_eq!(ranks, [Trained, Expert, Master]);
    let rows = check(&signifer);
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row.effect.rank, Expert);
        let Some(ActivationCondition::Any(terms)) = &row.condition else {
            panic!()
        };
        assert_eq!(terms.len(), 3);
        for category in [Light, Medium, Heavy, Unarmored] {
            let subject = ProficiencySubject::ClassCategory { category };
            assert_eq!(
                terms.contains(&ActivationCondition::Test(GuardTest::PriorRank {
                    subject: subject.clone(),
                    comparison: atlas_domain::GrantComparison::AtLeast,
                    rank: atlas_domain::ProficiencyState::Ranked(Expert)
                })),
                row.effect.subject != subject
            );
        }
    }
    for (path, count) in [
        ("system.proficiencies.defenses.medium.rank", 1),
        ("system.proficiencies.defenses.medium", 1),
        ("system.proficiencies.defenses.medium.rank.value", 1),
        ("system.proficiencies.defenses", 0),
        ("system.proficiencies.defenses.light.rank", 2),
    ] {
        let mut doc = signifer.clone();
        let other = json!({"key":"ActiveEffectLike","mode":"invalid","path":path,"value":1});
        doc["system"]["rules"].as_array_mut().unwrap().push(other);
        let rows = check(&doc);
        assert_eq!(rows.len(), count, "{path}");
        if count == 1 {
            assert_eq!(
                rows[0].effect.subject,
                ProficiencySubject::ClassCategory { category: Heavy }
            );
        }
    }
    mountain["system"]["description"]["value"] =
        json!("You become trained in medium and heavy armor.");
    assert_eq!(check(&mountain).len(), 2);
    rager["system"]["rules"][0]["predicate"] = json!(["class:fighter"]);
    assert_eq!(check(&rager).len(), 1);
    signifer["system"]["rules"][1]["predicate"][0]["or"][0]["gte"][1] = json!(1);
    assert_eq!(check(&signifer).len(), 1);
}

#[test]
fn timed_initial_training_is_never_permanent_award_evidence() {
    for end in ["until you prepare again", "until you rest"] {
        let provider = background(
            &format!(
                "You become trained in Society. This proficiency lasts until you prepare again. You become trained in Arcana. This proficiency lasts {end}."
            ),
            &[],
        );
        assert!(award_skills(&provider, 0).fixed.is_empty());
        assert_eq!(
            proficiency_evidence(&provider).bindings()[0]
                .effect
                .lifetime,
            atlas_domain::GrantLifetime::Unknown
        );
    }
}
