use super::*;
use crate::progression::{EntryConditionExt, EntryTest};
use BuildCondition::{Character, Divine, Selection};
use CharacterRequirement as C;
use DivineRequirement as D;

use SelectionRequirement as S;
use atlas_foundry_model::generated::{LabeledSpeedType, Language, Sanctification};

fn fact(condition: BuildCondition, label: &str) -> EntryCondition {
    EntryCondition::Test(EntryTest::BuildCondition {
        condition,
        label: label.into(),
    })
}

#[test]
fn recognized_conditions_take_precedence_over_an_unqualified_namesake() {
    use atlas_foundry_model::generated::SenseConstructorParamsType;

    let owner = feat(
        "feats-srd",
        "VisionFixture001",
        "Vision fixture",
        &["darkvision"],
    );
    let namesake = feat("feats-srd", "DarkvisionFeat01", "Darkvision", &[]);
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&namesake, "fixture.json");
    let resolver = SourceReferenceIndex::default();
    let result = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        fact(
            Character(C::Sense {
                sense: SenseConstructorParamsType::Darkvision
            }),
            "darkvision",
        )
    );

    static MAPPINGS: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "darkvision".into(),
            "feats-srd:DarkvisionFeat01".parse().unwrap(),
        )])
    });
    index.mappings = &MAPPINGS;
    let result = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(result.record_targets()[0].target_key, namesake.key());
}

#[test]
fn character_facts_keep_subjects_counts_and_comparisons() {
    let cases = [
        (
            "You don't have a swim Speed.",
            fact(
                Character(C::LacksSpeed {
                    movement: LabeledSpeedType::Swim,
                }),
                "You don't have a swim Speed",
            ),
        ),
        (
            "fly Speed of at least 20 feet",
            fact(
                Character(C::MinimumSpeed {
                    movement: LabeledSpeedType::Fly,
                    feet: 20,
                }),
                "fly Speed of at least 20 feet",
            ),
        ),
        (
            "You speak at least three languages.",
            fact(
                Character(C::LanguageCount { minimum: 3 }),
                "You speak at least three languages",
            ),
        ),
        (
            "Ancient Osiriani and Sphinx languages",
            EntryCondition::All(vec![
                fact(
                    Character(C::Language {
                        language: Language::AncientOsiriani,
                    }),
                    "Ancient Osiriani language",
                ),
                fact(
                    Character(C::Language {
                        language: Language::Sphinx,
                    }),
                    "Sphinx language",
                ),
            ]),
        ),
        (
            "class granting no more Hit Points per level than 8 + your Constitution modifier",
            fact(
                Character(C::MaximumBaseClassHpPerLevel { hit_points: 8 }),
                "class granting no more Hit Points per level than 8 + your Constitution modifier",
            ),
        ),
        (
            "Your animal form has a swim Speed",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "Your animal form has a swim Speed".into(),
            }),
        ),
    ];
    verify_cases("packs/pf2e/feats/skill/example.json", &cases);
}

#[test]
fn divine_conditions_keep_character_state_separate_from_deity_permission() {
    let cases = [
        (
            "you aren't holy",
            fact(
                Divine(D::LacksSanctification {
                    sanctification: Sanctification::Holy,
                }),
                "you aren't holy",
            ),
        ),
        (
            "You are not sanctified with the holy or unholy trait",
            fact(
                Divine(D::NeitherSanctification),
                "You are not sanctified with the holy or unholy trait",
            ),
        ),
        (
            "you follow a deity",
            fact(Divine(D::FollowsADeity), "you follow a deity"),
        ),
        (
            "can't have a patron deity",
            fact(Divine(D::NoPatronDeity), "can't have a patron deity"),
        ),
        (
            "deity who grants heal divine font",
            fact(
                Divine(D::DeityOffersFont {
                    font: DivineFont::Heal,
                }),
                "deity who grants heal divine font",
            ),
        ),
        (
            "harmful font or healing font",
            EntryCondition::Any(vec![
                fact(
                    Divine(D::HasFont {
                        font: DivineFont::Harm,
                    }),
                    "harmful font",
                ),
                fact(
                    Divine(D::HasFont {
                        font: DivineFont::Heal,
                    }),
                    "healing font",
                ),
            ]),
        ),
        (
            "must worship a deity that lists \"holy\" or \"unholy\" in their sanctification",
            fact(
                Divine(D::DeityListsSanctification),
                "must worship a deity that lists \"holy\" or \"unholy\" in their sanctification",
            ),
        ),
        (
            "you follow a good-aligned deity",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "you follow a good-aligned deity".into(),
            }),
        ),
    ];
    verify_cases("packs/pf2e/feats/skill/example.json", &cases);
}

#[test]
fn affiliations_name_the_dedication_choice_even_when_a_wizard_feature_matches() {
    let owner = feat(
        "feats-srd",
        "RainAffiliation1",
        "Rain fixture",
        &["Rain Scribes affiliation"],
    );
    let curriculum = class_option(
        "RainCurriculum01",
        "Rain-Scribes",
        "wizard",
        "wizard-curriculum",
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&curriculum, "fixture.json");
    let resolver = SourceReferenceIndex::default();
    let result = progression_at(
        &owner,
        "packs/pf2e/feats/archetype/magaambyan-attendant/example.json",
        &index,
        &resolver,
    )
    .unwrap();
    assert_eq!(
        result.requirements[0].expression,
        fact(
            Selection(S::MagaambyanAffiliation {
                branch: MagaambyanBranch::RainScribes
            }),
            "Rain Scribes affiliation",
        )
    );
    assert!(result.record_targets().is_empty());
    let unrelated = progression(&owner, &index, &resolver).unwrap();
    assert!(matches!(
        unrelated.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn kinetic_element_counts_require_kineticist_context() {
    let clauses = [
        "exactly one kinetic element",
        "two or more kinetic elements",
    ];
    let owner = class_feat("kineticist", &clauses);
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        fact(
            Selection(S::KineticElementCount {
                count: CountRequirement::Exactly { count: 1 },
            }),
            clauses[0]
        )
    );
    assert_eq!(
        result.requirements[1].expression,
        fact(
            Selection(S::KineticElementCount {
                count: CountRequirement::AtLeast { count: 2 },
            }),
            clauses[1]
        )
    );
    let unrelated = progression(&class_feat("druid", &clauses), &index, &resolver).unwrap();
    assert!(unrelated.requirements.iter().all(|clause| matches!(
        clause.expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    )));
}

#[test]
fn necromancer_condition_links_to_the_exact_option_and_preserves_the_written_name() {
    let raw = "Blood grim fascination";
    let owner = class_feat("necromancer", &[raw]);
    let candidate = class_option(
        "BloodChoice00001",
        "Blood",
        "necromancer",
        "necromancer-grim-fascination",
    );
    let namesake = class_option("BloodOption00001", "Blood", "wizard", "wizard-curriculum");
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.insert(&namesake, "fixture.json");
    assert!(matches!(
        progression(&owner, &index, &resolver).unwrap().requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    index.insert(&candidate, "fixture.json");
    let result = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        fact(
            Selection(S::NecromancerOption {
                selector: NecromancerSelector::GrimFascination,
                option: ConditionReference {
                    record_key: candidate.key().clone(),
                    name_range: TextRange { start: 0, end: 5 }
                },
            }),
            raw
        )
    );
    assert_eq!(result.record_targets()[0].target_key, candidate.key());
    index.exclude_name("classfeatures", "Blood");
    assert!(matches!(
        progression(&owner, &index, &resolver).unwrap().requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn worship_alternatives_link_but_exclusion_does_not() {
    let raw = "worshipper of Torag or Angradd";
    let excluded = "not a worshipper of Walkena";
    let owner = feat(
        "feats-srd",
        "DivineRoute00001",
        "Divine fixture",
        &[raw, excluded],
    );
    let deity = |id, name| {
        record(
            "deities",
            json!({"_id":id,"type":"deity","name":name,"system":{}}),
        )
    };
    let torag = deity("ToragFixture0001", "Torag");
    let angradd = deity("AngraddFixture01", "Angradd");
    let walkena = deity("WalkenaFixture01", "Walkena");
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.insert(&torag, "fixture.json");
    index.insert(&walkena, "fixture.json");
    index.insert(
        &feat("feats-srd", "DeityNamesake001", raw, &[]),
        "fixture.json",
    );
    let partial = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(
        partial.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { text: raw.into() })
    );
    index.insert(&angradd, "fixture.json");
    let result = progression(&owner, &index, &resolver).unwrap();
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected alternatives");
    };
    let links: Vec<_> = children
        .iter()
        .map(|child| {
            let (record, range) = child.linked_record().unwrap();
            let range = range.unwrap();
            (record, &raw[range.start..range.end])
        })
        .collect();
    assert_eq!(links, [(torag.key(), "Torag"), (angradd.key(), "Angradd")]);
    assert_eq!(
        result.requirements[1].expression,
        fact(
            Divine(D::DoesNotWorship {
                deity: walkena.key().clone()
            }),
            excluded
        )
    );
    assert_eq!(result.record_targets().len(), 2);
}

fn verify_cases(path: &str, cases: &[(&str, EntryCondition)]) {
    let clauses: Vec<_> = cases.iter().map(|(written, _)| *written).collect();
    let owner = feat(
        "feats-srd",
        "BuildFactFixture",
        "Build condition fixture",
        &clauses,
    );
    let result = progression_at(
        &owner,
        path,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    for (clause, (written, expected)) in result.requirements.iter().zip(cases) {
        assert_eq!(&clause.expression, expected, "{written}");
    }
    assert_eq!(result.requirements.len(), cases.len());
    assert!(result.record_targets().is_empty());
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE pointing at the pinned PF2e export"]
fn pinned_build_condition_sources_preserve_their_selection_boundaries() {
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").expect("set ATLAS_PF2E_SOURCE"))
        .join("packs/pf2e");
    let read = |path: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap()
    };
    let werecreature = read("feats/archetype/werecreature/werecreature-dedication.json");
    let unconditional = |rule: &Value| {
        rule["ignored"] != true && (rule["predicate"].is_null() || rule["predicate"] == json!([]))
    };
    let choices = |item: &Value, field, value| {
        let rule = item["system"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["key"] == "ChoiceSet" && rule[field] == value)
            .unwrap();
        if value == "elementFork" {
            assert_ne!(rule["ignored"], true);
            assert_eq!(
                rule["predicate"],
                json!(["kinetic-gate:first-threshold:fork"])
            );
        } else {
            assert!(unconditional(rule), "{value} selector");
        }
        rule["choices"].clone()
    };
    let types: BTreeSet<_> = choices(&werecreature, "rollOption", "werecreature")
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["value"].as_str().unwrap().to_owned())
        .collect();
    let expected: BTreeSet<_> = [
        Werecreature::Werebat,
        Werecreature::Werebear,
        Werecreature::Wereboar,
        Werecreature::Werecrocodile,
        Werecreature::Weremoose,
        Werecreature::Wererat,
        Werecreature::Wereshark,
        Werecreature::Weretiger,
        Werecreature::Werewolf,
    ]
    .iter()
    .map(|form| {
        serde_json::to_value(form)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    })
    .collect();
    assert_eq!(types, expected);

    let philosophy = read("class-features/elemental-magic.json");
    let options = choices(&philosophy, "rollOption", "elementalist");
    let prose = philosophy["system"]["description"]["value"]
        .as_str()
        .unwrap();
    for (key, authored, elements) in [
        (
            ElementalPhilosophy::ElementalCycle,
            "Elemental Cycle",
            &[
                Element::Earth,
                Element::Fire,
                Element::Metal,
                Element::Water,
                Element::Wood,
            ][..],
        ),
        (
            ElementalPhilosophy::InnerSeaElementalism,
            "Inner Sea Elementalism",
            &[Element::Air, Element::Earth, Element::Fire, Element::Water][..],
        ),
    ] {
        let value = serde_json::to_value(key).unwrap();
        assert!(
            options
                .as_array()
                .unwrap()
                .iter()
                .any(|option| option["value"] == value)
        );
        let expected = elements
            .iter()
            .map(|element| format!("{element:?}").to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            prose
                .to_ascii_lowercase()
                .contains(&format!("<strong>{authored}:</strong> {expected}").to_ascii_lowercase())
        );
        for element in [
            Element::Air,
            Element::Earth,
            Element::Fire,
            Element::Metal,
            Element::Water,
            Element::Wood,
        ] {
            assert_eq!(
                element.philosophies().contains(&key),
                elements.contains(&element)
            );
        }
    }

    let gates = read("class-features/kinetic-gate.json");
    let gate_options = choices(&gates, "rollOption", "kinetic-gate:initial");
    assert_eq!(
        gate_options
            .as_array()
            .unwrap()
            .iter()
            .map(|option| option["value"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["dual-gate", "single-gate"]
    );
    let threshold = read("class-features/gates-threshold.json");
    assert_eq!(
        choices(&threshold, "flag", "elementFork")["filter"],
        json!(["item:tag:kineticist-kinetic-gate"])
    );
    assert!(
        threshold["system"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| unconditional(rule)
                && rule["key"] == "GrantItem"
                && rule["uuid"] == "{item|flags.system.rulesSelections.elementFork}")
    );

    for (path, flag, filter) in [
        (
            "grim-fascination",
            "grimFascination",
            "item:tag:necromancer-grim-fascination",
        ),
        (
            "fatal-method",
            "fatalMethod",
            "item:tag:necromancer-fatal-method",
        ),
    ] {
        let feature = read(&format!("class-features/necromancer/{path}.json"));
        assert_eq!(choices(&feature, "flag", flag)["filter"], json!([filter]));
        let grant = format!("{{item|flags.system.rulesSelections.{flag}}}");
        assert!(
            feature["system"]["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| unconditional(rule)
                    && rule["key"] == "GrantItem"
                    && rule["uuid"] == grant)
        );
    }

    let attendant =
        read("feats/archetype/magaambyan-attendant/magaambyan-attendant-dedication.json");
    let school = read("class-features/wizard/school-of-rooted-wisdom.json");
    let branch_options = choices(&school, "flag", "branch");
    assert!(attendant["system"]["rules"].as_array().unwrap().is_empty());
    assert!(attendant["system"]["description"]["value"].as_str().unwrap().contains(
        "When you gain this feat, choose to affiliate with the Cascade Bearers, Emerald Boughs, Rain-Scribes, Tempest-Sun Mages, or Uzunjati."
    ));
    assert!(
        school["system"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| unconditional(rule)
                && rule["key"] == "GrantItem"
                && rule["uuid"] == "{item|flags.system.rulesSelections.branch}")
    );
    for branch in [
        "Cascade Bearers",
        "Emerald Boughs",
        "Rain-Scribes",
        "Tempest-Sun Mages",
        "Uzunjati",
    ] {
        assert!(
            attendant["system"]["description"]["value"]
                .as_str()
                .unwrap()
                .contains(branch)
        );
        assert!(branch_options.as_array().unwrap().iter().any(
            |option| option["value"] == format!("Compendium.pf2e.classfeatures.Item.{branch}")
        ));
    }
    assert_eq!(
        read("heritages/versatile-heritages/aiuvarin.json")["system"].get("ancestry"),
        Some(&Value::Null)
    );

    let font = read("class-features/divine-font.json");
    let options = choices(&font, "flag", "divineFont");
    for spell in ["heal", "harm"] {
        assert!(
            options
                .as_array()
                .unwrap()
                .iter()
                .any(|option| option["value"] == spell
                    && option["predicate"] == json!([format!("deity:primary:font:{spell}")]))
        );
    }
    let deity = read("deities/core-gods/sarenrae.json");
    assert_eq!(deity["system"]["font"], json!(["heal"]));
    assert_eq!(
        deity["system"]["sanctification"],
        json!({"modal":"can","what":["holy"]})
    );

    let automaton = read("ancestries/automaton.json");
    assert_eq!(automaton["system"]["size"], "med");
    assert!(
        automaton["system"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["key"] == "CreatureSize")
    );
    assert_eq!(read("classes/cleric.json")["system"]["hp"], 8);
}
