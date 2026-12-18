use super::*;
use crate::progression::tests::record;
use serde_json::json;

fn read(text: &str) -> ProficiencyEvidence {
    proficiency_evidence(&record(
        "feats-srd",
        json!({
            "_id":"InlineFixture001", "name":"Fixture","type":"feat",
            "system":{"actionType":{"value":"passive"},"description":{"value":format!("<p>{text}</p>")},"rules":[]}
        }),
    ))
}

#[test]
fn inline_guard_needs_an_unambiguous_subject_and_a_permanent_award() {
    let text = "You become trained in Athletics (or another skill of your choice, if you're already trained in Athletics).";
    let e = read(text);
    let row = &e.grants[0].alternatives[1].effects[0].effect;
    assert_eq!(row.members.len(), 15);
    assert_eq!(
        row.availability,
        Some(prior(
            &subject("Athletics").unwrap(),
            GrantComparison::AtLeast,
            Ranked(Trained)
        ))
    );
    assert_eq!(
        read(&text.replacen("in Athletics", "in the Athletics skill", 1)).grants[0]
            .alternatives
            .len(),
        2
    );
    for bad in [
        text.replace("trained in Athletics)", "trained in Nature)"),
        text.replace("You become", "Your companion becomes"),
        text.replace(" (or", " and Nature (or"),
        text.replace(").", ") until you next rest."),
        text.replace("or another", "and another"),
        format!("{text} You can use this proficiency only to Recall Knowledge."),
        format!("{text} You remain trained for one day."),
        format!("{text} You can use Athletics only to Recall Knowledge."),
    ] {
        assert!(
            !read(&bad).bindings().iter().any(|p| p.selection == Open),
            "{bad}"
        );
    }
}

#[test]
fn independent_training_tests_do_not_require_both_prior_ranks() {
    let e = read(
        "You become trained in Nature and Athletics; for each of these skills in which you were already trained, you instead become trained in a skill of your choice.",
    );
    assert_eq!(e.grants.len(), 2);
    assert_ne!(e.grants[0].key, e.grants[1].key);
    for g in &e.grants {
        let original = &g.alternatives[0].effects[0].effect.subject;
        let alt = &g.alternatives[1];
        assert_eq!(
            alt.replacement.as_ref().unwrap().subjects,
            std::slice::from_ref(original)
        );
        let other = &alt.effects[0].effect;
        assert_eq!(
            other.availability,
            Some(prior(original, GrantComparison::AtLeast, Ranked(Trained)))
        );
        assert_eq!(other.members.len(), 14);
        assert!(
            other
                .members
                .iter()
                .all(|m| m.name != "Nature" && m.name != "Athletics")
        );
    }
    for (nature, athletics, expected) in [
        (false, false, 0),
        (true, false, 1),
        (false, true, 1),
        (true, true, 2),
    ] {
        let eligible = e
            .bindings()
            .iter()
            .filter(|r| {
                if r.subject != subject("Deception").unwrap() {
                    return false;
                }
                let Some(OutcomeCondition::PriorRank {
                    subject: Subject::Skill { name },
                    ..
                }) = &r.availability
                else {
                    return false;
                };
                match name.as_str() {
                    "Nature" => nature,
                    "Athletics" => athletics,
                    _ => false,
                }
            })
            .count();
        assert_eq!(eligible, expected);
    }
}

#[test]
fn both_lore_guard_stays_in_lore() {
    let e = read(
        "Pick Guild Lore or Legal Lore; you become trained in this skill. If you were already trained in both skills, you become trained in a new Lore skill of your choice.",
    );
    assert_eq!(e.grants.len(), 1);
    let g = &e.grants[0];
    assert_eq!(g.alternatives[0].picks, 1);
    assert_eq!(g.alternatives[0].effects.len(), 2);
    let other = &g.alternatives[1].effects[0].effect;
    assert!(other.members.is_empty());
    assert_eq!(
        other.subject,
        Subject::SkillGroup {
            group: SkillGroup::AnyLore
        }
    );
    assert!(matches!(&other.availability,Some(OutcomeCondition::All(v)) if v.len()==2));
}

fn pinned(path: &str) -> serde_json::Value {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    serde_json::from_slice(
        &std::fs::read(root.join(format!("packs/pf2e/feats/{path}.json"))).unwrap(),
    )
    .unwrap()
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn audited_prior_awards_retain_their_own_guards() {
    for (path, count) in [
        ("ancestry/dwarf/level-1/surface-culture", 1),
        ("ancestry/goblin/level-1/bouncy-goblin", 1),
        ("archetype/harrower/harrower-dedication", 1),
        ("archetype/corpse-tender/corpse-tender-dedication", 1),
        ("class/commander/level-1/officers-medical-training", 1),
        ("archetype/bard/level-2/bard-dedication", 2),
        ("archetype/commander/commander-dedication", 1),
        ("archetype/champion/champion-dedication", 1),
        ("archetype/cleric/cleric-dedication", 1),
        ("archetype/druid/level-2/druid-dedication", 1),
        ("archetype/investigator/investigator-dedication", 1),
        (
            "archetype/campfire-chronicler/campfire-chronicler-dedication",
            2,
        ),
        ("archetype/ghost-hunter/ghost-hunter-dedication", 1),
        ("ancestry/kobold/level-1/dragonscaled-lore", 2),
        ("archetype/captain/level-2/captain-dedication", 1),
    ] {
        let e = proficiency_evidence(&record("feats-srd", pinned(path)));
        let substitutions = e
            .grants
            .iter()
            .filter(|g| g.alternatives.len() == 2)
            .collect::<Vec<_>>();
        assert_eq!(substitutions.len(), count, "{path}: {:?}", e.diagnostics);
        assert!(substitutions.iter().all(|g| {
            g.alternatives[1]
                .effects
                .iter()
                .all(|e| e.effect.availability.is_some())
        }));
    }
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn a_miskeyed_option_requires_both_labels_and_the_exact_prompt() {
    let original = pinned("archetype/captain/level-2/captain-dedication");
    let claims = |doc| proficiency_evidence(&record("feats-srd", doc)).bindings();
    for (key, value) in [
        ("skill", json!("athletics")),
        ("label", json!("PF2E.Skill.Nature")),
        ("predicate", json!(["class:rogue"])),
    ] {
        let mut doc = original.clone();
        doc["system"]["rules"][0]["choices"][0][key] = value;
        assert!(claims(doc).is_empty(), "{key}");
    }
    let mut reordered = original.clone();
    reordered["system"]["rules"].as_array_mut().unwrap().insert(0,json!({"key":"ActiveEffectLike","path":"system.skills.survival.rank","mode":"upgrade","value":1}));
    let items = claims(reordered);
    assert!(
        items
            .iter()
            .any(|r| r.subject == subject("Diplomacy").unwrap()
                && r.producer == Some(1)
                && r.option == Some(0))
    );
    assert!(
        items
            .iter()
            .any(|r| r.subject == subject("Survival").unwrap() && r.selection == Fixed)
    );

    let mut duplicate = original.clone();
    let prompt = duplicate["system"]["rules"][0].clone();
    duplicate["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(prompt);
    assert!(claims(duplicate).is_empty());

    let mut repaired = original;
    let option = repaired["system"]["rules"][0]["choices"][0]
        .as_object_mut()
        .unwrap();
    let value = option.remove("skill").unwrap();
    option.insert("value".into(), value);
    let mut different = repaired.clone();
    let other = different["system"]["rules"][0]["choices"][1]
        .as_object_mut()
        .unwrap();
    let value = other.remove("value").unwrap();
    other.insert("skill".into(), value);
    assert!(claims(different).is_empty());
    let items = claims(repaired);
    assert!(
        items
            .iter()
            .any(|p| p.subject == subject("Diplomacy").unwrap() && p.written.is_none())
    );
}

#[test]
fn a_ranked_replacement_preserves_the_input_for_each_destination() {
    let source = "You become a master in Harbor Lore. If you're already a master in Harbor Lore, you instead become a master in another Lore skill you're an expert in, an expert in another Lore skill you're trained in, or trained in another Lore skill of your choice.";
    let evidence = read(source);
    let rows = &evidence.grants[0].alternatives[1].effects;
    assert_eq!(rows.len(), 3);
    for (row, rank) in rows.iter().zip([ProficiencyRank::Master, Expert, Trained]) {
        let p = &row.effect;
        assert_eq!(p.rank, rank);
        assert_eq!(
            p.availability,
            Some(prior(
                &subject("Harbor Lore").unwrap(),
                GrantComparison::AtLeast,
                Ranked(ProficiencyRank::Master)
            ))
        );
        assert_eq!(
            p.eligibility,
            (rank != Trained).then(|| prior(&p.subject, GrantComparison::Exact, rank.preceding()))
        );
    }
    for bad in [
        source.replace("you're an expert", "you're trained"),
        source.replacen("Harbor Lore", "River Lore", 1),
    ] {
        assert!(!read(&bad).bindings().iter().any(|p| p.selection == Open));
    }
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn unchosen_skills_remain_available_as_substitutes() {
    let e = proficiency_evidence(&record(
        "feats-srd",
        pinned("ancestry/kobold/level-1/dragonscaled-lore"),
    ));
    let choice = e
        .grants
        .iter()
        .find(|g| g.alternatives.len() == 2 && g.alternatives[0].picks == 1)
        .unwrap();
    let effects = &choice.alternatives[1].effects;
    let mut names = std::collections::BTreeSet::new();
    for b in effects {
        let Some(OutcomeCondition::Any(guards)) = &b.effect.availability else {
            panic!()
        };
        for member in &b.effect.members {
            assert!(names.insert(&member.name));
            let subject = named_skill(&member.name).unwrap();
            let mut expected = choice.alternatives[0]
                .effects
                .iter()
                .filter(|p| p.effect.subject != subject)
                .map(|p| trained_in(&p.effect.subject))
                .collect::<Vec<_>>();
            for guard in guards {
                let OutcomeCondition::All(tests) = guard else {
                    panic!()
                };
                assert!(matches!(
                    tests.first(),
                    Some(OutcomeCondition::Grant(GrantExpression::Choice { .. }))
                ));
                expected.remove(expected.iter().position(|g| g == &tests[1]).unwrap());
            }
            assert!(expected.is_empty());
        }
    }
    assert_eq!(names.len(), 15);
}
