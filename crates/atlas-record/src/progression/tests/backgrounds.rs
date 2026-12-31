use super::*;
use atlas_domain::ProficiencyDecision;

fn source(text: &str, lore: &[&str]) -> SourceBackedRecord {
    record(
        "backgrounds",
        json!({
            "_id":"BackgroundPair01","type":"background","name":"Guard",
            "system":{"description":{"value":format!("<p>{text}</p>")},
                      "trainedSkills":{"value":["athletics"],"lore":lore},
                      "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}
        }),
    )
}

#[test]
fn written_alternatives_are_one_choice_even_when_a_slot_repeats_a_member() {
    for slots in [
        &[][..],
        &["Legal Lore"][..],
        &["Legal Lore", "Warfare Lore"][..],
    ] {
        let background = source(
            "You're trained in the Athletics skill and the Legal Lore or Warfare Lore skill.",
            slots,
        );
        let facts = proficiency_evidence(&background);
        assert_eq!(facts.grants.len(), 2);
        let named: Vec<_> = facts
            .bindings()
            .into_iter()
            .filter(|p| p.effect.selection == OutcomeSelection::Named)
            .collect();
        assert_eq!(named.len(), 2);
        assert_eq!(named[0].context.grant_key, named[1].context.grant_key);
        assert_eq!(named[0].effect.option, Some(0));
        assert_eq!(named[1].effect.option, Some(1));
        let proof = award_skills(&background, 0);
        assert_eq!(proof.fixed.len(), 1);
        assert_eq!(proof.choices.len(), 1);
        let expected = ["Legal Lore", "Warfare Lore"]
            .map(|name| ProficiencySubject::Lore { name: name.into() });
        assert_eq!(proof.choices[0].options, expected);
        for (row, subject) in named.iter().zip(expected) {
            assert_eq!(row.effect.subject, subject);
        }
    }
}

#[test]
fn two_written_lists_do_not_form_one_prompt_or_prove_individual_skills() {
    let background = source(
        "You're trained in either Crafting or Society, as well as either the Fishing Lore or River Lore skill.",
        &[],
    );
    let proof = award_skills(&background, 0);
    assert_eq!(proof.fixed.len(), 1);
    assert_eq!(proof.choices.len(), 2);
    assert!(
        proof
            .choices
            .iter()
            .all(|c| c.producer.is_none() && c.options.len() == 2)
    );
    let facts = proficiency_evidence(&background);
    assert_eq!(facts.grants.len(), 3);
    assert_eq!(
        facts
            .grants
            .iter()
            .filter(|g| g.rank_options().next().unwrap().picks == 1)
            .count(),
        2
    );
}

#[test]
fn incomplete_qualified_and_unrelated_lists_never_turn_into_fixed_training() {
    for text in [
        "If you joined, you're trained in the Fishing Lore or River Lore skill.",
        "Your ally is trained in the Fishing Lore or River Lore skill.",
        "You're trained in two of the following: Fishing Lore, River Lore, or Water Lore.",
        "You're trained in the corresponding Lore skill: Fishing Lore or River Lore.",
        "You're trained in the Fishing Lore or River Lore skill. You gain this proficiency only for one day.",
        "You're trained in a Lore skill for your home (such as Fishing Lore or River Lore).",
        "You're trained in the Fishing Lore or an unnamed skill.",
        "You're trained in either Fishing Lore or Fishing Lore.",
        "You're trained in Crafting and Fishing Lore or Society and River Lore.",
        "You're trained in one of the following Lore skills: Arcana or Athletics.",
        "You're trained in your choice of Fishing Lore.",
        "You're trained in a Lore skill such as Fishing Lore or River Lore.",
        "You're trained in a Lore skill of your choice, such as Fishing Lore or River Lore.",
    ] {
        let b = source(text, &[]);
        assert_eq!(proficiency_evidence(&b).bindings().len(), 1, "{text}");
        assert!(award_skills(&b, 0).choices.is_empty(), "{text}");
    }
    let b = source(
        "You're trained in the Fishing Lore skill, or an unnamed skill.",
        &["Fishing Lore"],
    );
    assert_eq!(award_skills(&b, 0).fixed.len(), 1);
}

fn load(path: &str) -> Value {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    serde_json::from_slice(
        &std::fs::read(
            root.join("packs/pf2e/backgrounds")
                .join(format!("{path}.json")),
        )
        .unwrap(),
    )
    .unwrap()
}

const LORE_CHOICES_WITH_FIXED_SKILL: [(&str, &str, &str); 5] = [
    ("guard", "Intimidation", "Legal Lore|Warfare Lore"),
    ("squire", "Athletics", "Heraldry Lore|Warfare Lore"),
    ("noble", "Society", "Genealogy Lore|Heraldry Lore"),
    (
        "weaver",
        "Crafting",
        "Basket Weaving Lore|Tapestry Lore|Textile Lore",
    ),
    (
        "concordance-scout",
        "Diplomacy",
        "Plane of Air Lore|Plane of Earth Lore|Plane of Fire Lore|Plane of Metal Lore|Plane of Water Lore|Plane of Wood Lore",
    ),
];

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_background_lists_preserve_the_complete_set_and_independent_sibling() {
    for (path, fixed, expected) in LORE_CHOICES_WITH_FIXED_SKILL.into_iter().chain([(
        "streetfood-vendor",
        "Cooking Lore",
        "Crafting|Society",
    )]) {
        let b = record("backgrounds", load(path));
        let facts = proficiency_evidence(&b);
        let names = facts
            .bindings()
            .into_iter()
            .filter(|r| r.effect.selection == OutcomeSelection::Named)
            .map(|r| match r.effect.subject {
                ProficiencySubject::Skill { name } | ProficiencySubject::Lore { name } => name,
                _ => panic!("{path}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(names.join("|"), expected, "{path}");
        assert_eq!(facts.grants.len(), 2, "{path}");
        let siblings = facts
            .bindings()
            .into_iter()
            .filter(|r| r.effect.selection == OutcomeSelection::Fixed)
            .map(|r| r.effect.subject)
            .collect::<Vec<_>>();
        let subject = if fixed.ends_with(" Lore") {
            ProficiencySubject::Lore { name: fixed.into() }
        } else {
            ProficiencySubject::Skill { name: fixed.into() }
        };
        assert_eq!(siblings, [subject], "{path}");
    }
    for path in ["concordance-researcher", "animal-whisperer"] {
        assert!(
            !proficiency_evidence(&record("backgrounds", load(path)))
                .bindings()
                .iter()
                .any(|r| matches!(r.effect.subject, ProficiencySubject::Lore { .. })),
            "{path}"
        );
    }
    let night = proficiency_evidence(&record("backgrounds", load("night-watch")));
    assert!(night.bindings().iter().any(|r| matches!(
        r.effect.decision,
        Some(ProficiencyDecision::LoreAlternative { .. })
    )));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_background_missing_object_key_needs_a_matching_printed_pair() {
    let mut doc = load("adventure-paths/hells-destiny/anti-thrune-saboteur");
    let get = |d: &Value| proficiency_evidence(&record("backgrounds", d.clone())).bindings();
    doc["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let rows = get(&doc);
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows.iter().filter(|r| r.effect.producer == Some(0)).count(),
        2
    );
    assert!(rows.iter().any(|r| r.effect.option == Some(0)
        && matches!(&r.effect.subject,ProficiencySubject::Skill{name} if name=="Thievery")));
    doc["system"]["rules"][0]["choices"][0]["value"]["slug"] = json!("arcana");
    let rows = get(&doc);
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| matches!(r.effect.subject, ProficiencySubject::Lore { .. }))
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_background_co_awards_retain_source_constraints() {
    for (file, count) in [
        ("adventure-paths/stolen-fate/hammered-by-fate", 3),
        ("adventure-paths/stolen-fate/keys-to-destiny", 9),
    ] {
        let source = record("backgrounds", load(file));
        let facts = proficiency_evidence(&source);
        assert_eq!(facts.grants.len(), 1, "{file}");
        let rows = facts.bindings();
        assert_eq!(rows.len(), count);
        assert!(
            rows.iter()
                .all(|r| r.effect.selection == OutcomeSelection::Named
                    && r.effect.restrictions.iter().any(|s| s.contains("history"))
                    && r.effect.producer.is_none())
        );
    }
    for (file, subject) in [
        ("firebrand-follower", "Firebrand Lore"),
        (
            "adventure-paths/stolen-fate/bookish-providence",
            "Academia Lore",
        ),
        ("adventure-paths/kingmaker/brevic-outcast", "Politics Lore"),
        (
            "adventure-paths/bastion-of-blasphemies/once-possessed",
            "Fiend Lore",
        ),
    ] {
        let rows = proficiency_evidence(&record("backgrounds", load(file))).bindings();
        assert!(
            rows.iter().any(
                |r| matches!(&r.effect.subject, ProficiencySubject::Lore{name} if name==subject)
                    && r.effect.selection == OutcomeSelection::Fixed
            ),
            "{file}"
        );
    }
    let rows = proficiency_evidence(&record("backgrounds", load("savior-of-air"))).bindings();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| matches!(&r.effect.decision,Some(ProficiencyDecision::LoreAlternative{restriction}) if restriction.contains("such as Plane of Air Lore"))));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_lore_choices_preserve_the_printed_order_under_a_single_grant() {
    for (path, expected) in [
        (
            "adventure-paths/agents-of-edgewatch/ex-con-token-guard",
            "Legal Lore|Underworld Lore",
        ),
        (
            "adventure-paths/agents-of-edgewatch/grizzled-muckrucker",
            "Labor Lore|Underworld Lore",
        ),
        (
            "adventure-paths/agents-of-edgewatch/harbor-guard-moonlighter",
            "Sailing Lore|Hunting Lore",
        ),
        (
            "adventure-paths/agents-of-edgewatch/sally-guard-neophyte",
            "Hunting Lore|Stabling Lore",
        ),
        (
            "adventure-paths/agents-of-edgewatch/sleepless-suns-star",
            "Gladiatorial Lore|Genealogy Lore",
        ),
        (
            "adventure-paths/hells-destiny/anti-thrune-saboteur",
            "Cheliax Lore|Engineering Lore",
        ),
        (
            "adventure-paths/hells-destiny/defiant-noble",
            "Cheliax Lore|Legal Lore",
        ),
        (
            "adventure-paths/hells-destiny/embargo-survivor",
            "Sailing Lore|Warfare Lore",
        ),
        (
            "adventure-paths/hells-destiny/hell-hunted",
            "Devil Lore|Hellknight Lore",
        ),
        (
            "adventure-paths/sky-kings-tomb/conservator",
            "Accounting Lore|Underworld Lore",
        ),
        ("driver", "Driving Lore|Piloting Lore"),
        (
            "faction-opportunist",
            "Guild Lore|Heraldry Lore|Mercantile Lore",
        ),
        ("gold-falls-regular", "Cooking Lore|Volcano Lore"),
        ("guest-of-sedeq-lodge", "Genie Lore|Sarenrae Lore"),
        ("junk-collector", "Engineering Lore|Mining Lore"),
        (
            "lost-omens/shadowcaller-outcast",
            "Netherworld Lore|Nidal Lore",
        ),
        (
            "planar-migrant",
            "Plane of Air Lore|Plane of Earth Lore|Plane of Fire Lore|Plane of Metal Lore|Plane of Water Lore|Plane of Wood Lore",
        ),
        ("remittance-agent", "Labor Lore|Mercenary Lore"),
        ("runaway-noble", "Genealogy Lore|Heraldry Lore"),
        (
            "adventure-paths/age-of-ashes/reputation-seeker",
            "Darklands Lore|Desert Lore|Jungle Lore",
        ),
    ].into_iter().chain(LORE_CHOICES_WITH_FIXED_SKILL.map(|(path, _, names)| (path, names))) {
        let facts = proficiency_evidence(&record("backgrounds", load(path)));
        let mut rows = facts.bindings();
        rows.retain(|r| matches!(r.effect.subject, ProficiencySubject::Lore { .. }));
        assert_eq!(rows.len(), expected.split('|').count(), "{path}");
        for (index, (row, name)) in rows.iter().zip(expected.split('|')).enumerate() {
            assert_eq!(row.context.grant_key, rows[0].context.grant_key, "{path}");
            assert_eq!(row.effect.option, Some(index));
            assert_eq!(
                row.effect.subject,
                ProficiencySubject::Lore { name: name.into() },
                "{path}"
            );
            assert_eq!(row.effect.selection, OutcomeSelection::Named);
        }
    }
}

#[test]
fn disputed_background_slots_do_not_reintroduce_permanent_training() {
    let athletics = ProficiencySubject::Skill {
        name: "Athletics".into(),
    };
    let fishing = ProficiencySubject::Lore {
        name: "Fishing Lore".into(),
    };
    for (text, lore, kept) in [
        (
            "You're trained in Athletics or Crafting. You gain this proficiency only for one day.",
            "Fishing Lore",
            &fishing,
        ),
        (
            "You're trained in Fishing Lore. This lasts for one day.",
            "Fishing Lore",
            &athletics,
        ),
        (
            "You're trained in Fishing Lore. You can use this proficiency only to Recall Knowledge.",
            "Fishing Lore",
            &athletics,
        ),
        (
            "You're trained in Hunting Lore. You remain trained for one day.",
            "Hunting Lore",
            &athletics,
        ),
        (
            "You're trained in Hunting Lore. You can use Hunting Lore only to Recall Knowledge.",
            "Hunting Lore",
            &athletics,
        ),
    ] {
        let b = source(text, &[lore]);
        let rows = proficiency_evidence(&b).bindings();
        assert_eq!(rows.len(), 1, "{text}");
        assert_eq!(rows[0].effect.subject, *kept, "{text}");
        let proof = award_skills(&b, 0);
        assert_eq!(proof.fixed.len(), 1, "{text}");
        assert_eq!(proof.fixed[0].subject, *kept, "{text}");
        assert!(proof.choices.is_empty(), "{text}");
    }
}

#[test]
fn disjoint_rank_prompt_does_not_swallow_an_independent_choice() {
    let b = record(
        "backgrounds",
        json!({
            "_id":"BackgroundPair02","type":"background","name":"Pilot",
            "system":{"description":{"value":"You're trained in Athletics or Crafting."},
                      "trainedSkills":{"value":[],"lore":[]},
                      "rules":[
                      {"key":"ChoiceSet","flag":"skill","choices":[{"label":"PF2E.Skill.Nature","value":"nature"},{"label":"PF2E.Skill.Occultism","value":"occultism"}]},
                      {"key":"ActiveEffectLike","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","mode":"upgrade","value":1},
                      {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}
        }),
    );
    let facts = proficiency_evidence(&b);
    assert_eq!(facts.grants.len(), 2);
    assert_eq!(facts.bindings().len(), 4);
    assert_eq!(award_skills(&b, 2).choices.len(), 2);
}

#[test]
fn restrictions_on_a_separate_feat_do_not_apply_to_training() {
    let b = source(
        "You're trained in Athletics and Hunting Lore. You gain the Pet general feat, but you can use it only to gain an eagle.",
        &["Hunting Lore"],
    );
    assert_eq!(award_skills(&b, 0).fixed.len(), 2);
}

#[test]
fn open_lore_is_an_independent_symbolic_pick() {
    for text in [
        "You're trained in the Athletics skill and a Lore skill of your choice.",
        "You're trained in the Athletics skill, a Lore skill of your choice, and you gain a bonus language.",
    ] {
        let owner = source(text, &[]);
        let facts = proficiency_evidence(&owner);
        assert_eq!(facts.grants.len(), 2, "{text}");
        let proof = award_skills(&owner, 0);
        assert_eq!(proof.fixed.len(), 1);
        assert_eq!(proof.choices.len(), 1);
        assert_eq!(
            proof.choices[0].options,
            [ProficiencySubject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore
            }]
        );
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn each_plane_determines_one_lore_without_a_second_pick() {
    let mut doc = load("elementally-infused");
    let facts = proficiency_evidence(&record("backgrounds", doc.clone()));
    let [grant] = facts.grants.as_slice() else {
        panic!("expected one plane decision")
    };
    let choices: Vec<_> = grant.rank_options().collect();
    let [choice] = choices.as_slice() else {
        panic!("expected one set of options")
    };
    assert_eq!(choice.picks, 1);
    assert_eq!(choice.effects.len(), 6);
    for (branch, plane) in choice
        .effects
        .iter()
        .zip(["Air", "Earth", "Fire", "Metal", "Water", "Wood"])
    {
        let p = &branch.effect;
        assert_eq!(p.rank, ProficiencyRank::Trained);
        assert_eq!(p.producer, None);
        assert_eq!(p.selection, OutcomeSelection::Named);
        assert_eq!(
            p.decision,
            Some(ProficiencyDecision::OptionLabel {
                token: plane.into(),
                tradition: None
            })
        );
        assert_eq!(
            p.subject,
            ProficiencySubject::Lore {
                name: format!("Plane of {plane} Lore")
            }
        );
    }
    doc["system"]["trainedSkills"]["lore"] = json!(["Plane of Air Lore"]);
    let changed = proficiency_evidence(&record("backgrounds", doc));
    assert!(changed.bindings().len() <= 1);
    assert!(
        changed
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
}
