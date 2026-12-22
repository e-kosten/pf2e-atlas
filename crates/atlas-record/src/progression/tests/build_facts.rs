use super::*;
use crate::progression::EntryTest;

const IRUXI: &str = "VatkAzfBYjA6z6OP";

fn iruxi_choice(flag: &str, value: &str) -> SourceBackedRecord {
    record(
        "feats-srd",
        json!({
            "_id": IRUXI, "name": "Iruxi Armaments", "type": "feat",
            "system": {
                "category": "ancestry", "traits": {"value": ["lizardfolk"]},
                "rules": [{
                    "key": "ChoiceSet", "flag": flag,
                    "choices": [{"label": "Fangs", "value": value}]
                }]
            }
        }),
    )
}

#[test]
fn title_evidence_checks_both_the_name_and_reviewed_item_key() {
    let prompt = json!({"key": "ChoiceSet", "flag": "assurance", "choices": {"config": "skills"}});
    for (writers, valid) in [
        (vec![], false),
        (vec![prompt.clone()], true),
        (vec![prompt.clone(), prompt], false),
        (
            vec![json!({"key":"ChoiceSet","flag":"assurance","choices":false})],
            false,
        ),
    ] {
        let mut rules = vec![json!({"key":"ChoiceSet", "flag":"iruxiArmaments",
            "choices":[{"value":"fangs","label":"Fangs"}]})];
        rules.extend(writers);
        let source = record(
            "feats-srd",
            json!({
                "_id": IRUXI, "name":"Assurance", "type":"feat", "system":{"rules":rules}
            }),
        );
        let inputs = RuleInputs::read(&source);
        for candidate in [
            ProgressionCandidate::from_record(&source, "item.json"),
            ProgressionCandidate::from_rules(&inputs, "item.json"),
        ] {
            let candidate = candidate.unwrap();
            assert_eq!(candidate.assurance_skill_choice, valid);
            assert_eq!(candidate.item_choices, [ItemChoiceRequirement::IruxiFangs]);
        }
    }
}

#[test]
fn qualified_attack_choice_keeps_exact_selector_and_does_not_resolve_a_namesake() {
    let text = "Iruxi Armaments (Fangs)";
    let user = feat("feats-srd", "BuildFeat0000001", "Envenom Fangs", &[text]);
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    let option = iruxi_choice("iruxiArmaments", "fangs");
    index.insert(&option, "iruxi-armaments.json");
    let result = progression(&user, &index, &resolver).unwrap();
    let expression = &result.requirements[0].expression;
    assert_eq!(
        expression,
        &EntryCondition::Test(EntryTest::BuildCondition {
            label: text.into(),
            condition: BuildCondition::Selection(SelectionRequirement::ItemChoice {
                source: option.key().clone(),
                choice: ItemChoiceRequirement::IruxiFangs,
            }),
            name_range: Some(TextRange {
                start: 0,
                end: "Iruxi Armaments".len()
            }),
        })
    );
    assert_eq!(result.record_targets()[0].target_key, option.key());

    for (flag, value) in [("otherChoice", "fangs"), ("iruxiArmaments", "tail")] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&iruxi_choice(flag, value), "iruxi-armaments.json");
        let result = progression(&user, &index, &resolver).unwrap();
        assert_eq!(
            result.requirements[0].expression,
            EntryCondition::Test(EntryTest::Unresolved { text: text.into() })
        );
        assert!(result.record_targets().is_empty());
    }
}

#[test]
fn permanent_grafts_and_animal_shape_label_keep_distinct_attack_scopes() {
    let owner = feat(
        "feats-srd",
        "BuildFeat0000002",
        "Claws fixture",
        &[
            "permanent unarmed claw or talon attack (such as one granted by your ancestry or a graft)",
            "your animal shape grants a claw unarmed attack",
            "your animal shape has a land Speed only",
        ],
    );
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression_at(
        &owner,
        "packs/pf2e/feats/archetype/werecreature/example.json",
        &index,
        &resolver,
    )
    .unwrap();
    let condition = |i: usize| {
        let EntryCondition::Test(EntryTest::BuildCondition {
            condition: BuildCondition::Fact(fact),
            ..
        }) = &result.requirements[i].expression
        else {
            panic!("expected build fact")
        };
        fact
    };
    assert_eq!(
        condition(0),
        &BuildFact::UnarmedAttack {
            scope: AttackScope::Permanent,
            any_of: vec![UnarmedAttack::Claw, UnarmedAttack::Talon],
        }
    );
    assert_eq!(
        condition(1),
        &BuildFact::UnarmedAttack {
            scope: AttackScope::WerecreatureAnimal,
            any_of: vec![UnarmedAttack::Claw],
        }
    );
    assert_eq!(condition(2), &BuildFact::WerecreatureAnimalLandSpeedOnly {});
    assert!(result.record_targets().is_empty());
}

#[test]
fn threshold_keeps_distinct_owned_options_without_positive_edges() {
    let mut index = ProgressionIndex::new().unwrap();
    let names = [
        "Ironblood Stance",
        "Mountain Stance",
        "Reflective Ripple Stance",
        "Stoked Flame Stance",
        "Tangled Forest Stance",
    ];
    let mut options = Vec::new();
    for (n, name) in names.into_iter().enumerate() {
        let record = record(
            "feats-srd",
            json!({
                "_id": format!("BuildStance{n:05}"), "type": "feat", "name": name,
                "system": {"category": "class", "traits": {"value": ["stance"]}}
            }),
        );
        options.push(record.key().clone());
        index.insert(&record, "stance.json");
    }
    let owner = feat(
        "feats-srd",
        "BuildFeat0000003",
        "Five-Breath Vanguard Dedication",
        &[
            "Two of the five elemental stances (Ironblood Stance, Mountain Stance, Reflective Ripple Stance, Stoked Flame Stance, and Tangled Forest Stance)",
        ],
    );
    let resolver = SourceReferenceIndex::default();
    let path = "packs/pf2e/feats/archetype/five-breath-vanguard/example.json";
    let result = progression_at(&owner, path, &index, &resolver).unwrap();
    assert!(matches!(&result.requirements[0].expression,
        EntryCondition::Test(EntryTest::BuildCondition{
            condition: BuildCondition::Fact(BuildFact::Count {
                subjects: CountedBuildFacts::OwnedRecords { options: actual },
                count: CountRequirement::AtLeast { count: 2 },
            }), ..
        }) if *actual == options));
    assert!(result.record_targets().is_empty());
    index.exclude_name("feats-srd", "Mountain Stance");
    let result = progression_at(&owner, path, &index, &resolver).unwrap();
    assert!(matches!(
        &result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn assurance_correlates_the_expert_recall_knowledge_skill_and_preserves_both_fields() {
    let assurance = record(
        "feats-srd",
        json!({
            "_id": "W6Gl9ePmItfDHji0", "type": "feat", "name": "Assurance",
            "system": {
                "category": "skill", "traits": {"value": ["skill"]},
                "rules": [{"key": "ChoiceSet", "flag": "assurance", "choices": {"config": "skills"}}]
            }
        }),
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&assurance, "assurance.json");
    let resolver = SourceReferenceIndex::default();
    let owner = feat(
        "feats-srd",
        "H3I2X0f7v4EzwxuN",
        "Automatic Knowledge",
        &[
            "expert in a skill with the recall knowledge action",
            "Assurance in that skill",
        ],
    );
    let result = progression(&owner, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Proficiency {
            subject: ProficiencySubject::SkillGroup {
                group: SkillGroup::RecallKnowledge
            },
            minimum: ProficiencyRank::Expert,
        })
    );
    assert_eq!(
        result.requirements[1].expression,
        EntryCondition::Test(EntryTest::BuildCondition {
            label: "Assurance in that skill".into(),
            condition: BuildCondition::Fact(BuildFact::AssuranceInRecallKnowledgeSkill {
                assurance: assurance.key().clone(),
                minimum: ProficiencyRank::Expert,
            }),
            name_range: Some(TextRange {
                start: 0,
                end: "Assurance".len()
            }),
        })
    );
    assert_eq!(
        result.record_targets()[0].locator.field,
        "/system/prerequisites/value/1/value"
    );

    let owner = feat(
        "feats-srd",
        "H3I2X0f7v4EzwxuN",
        "Automatic Knowledge",
        &["expert in crafting", "Assurance in that skill"],
    );
    let result = progression(&owner, &index, &resolver).unwrap();
    assert!(matches!(
        result.requirements[1].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
#[ignore = "requires the authenticated pinned Foundry source export"]
fn pinned_476_selectors_and_variants_match_authored_source() {
    let root = std::path::PathBuf::from(
        std::env::var_os("ATLAS_PF2E_SOURCE").expect("set ATLAS_PF2E_SOURCE"),
    );
    let read = |path: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join("packs/pf2e").join(path)).unwrap()).unwrap()
    };
    let load = |pack, path: &str| record(pack, read(path));
    let mut index = ProgressionIndex::new().unwrap();
    for (pack, path) in [
        (
            "feats-srd",
            "feats/ancestry/lizardfolk/level-1/iruxi-armaments.json",
        ),
        (
            "heritages",
            "heritages/awakened-animal/swimming-animal.json",
        ),
        ("heritages", "heritages/poppet/tsukumogami-poppet.json"),
        ("feats-srd", "feats/class/druid/level-1/untamed-form.json"),
        ("spells-srd", "spells/focus/untamed-form.json"),
        (
            "feats-srd",
            "feats/ancestry/tengu/level-5/soaring-flight.json",
        ),
        ("actionspf2e", "actions/ancestry/tengu/soaring-flight.json"),
    ] {
        index.insert(&load(pack, path), &format!("packs/pf2e/{path}"));
        if pack == "heritages" {
            let mut doc = read(path);
            doc["system"]["rules"] = json!([]);
            let changed = record(pack, doc);
            assert!(
                ProgressionCandidate::from_record(&changed, path)
                    .unwrap()
                    .item_choices
                    .is_empty(),
                "{path}"
            );
        }
    }
    let resolver = SourceReferenceIndex::default();
    for (path, target, choice) in [
        (
            "feats/ancestry/lizardfolk/level-5/envenom-fangs.json",
            "feats-srd:VatkAzfBYjA6z6OP",
            Some(ItemChoiceRequirement::IruxiFangs),
        ),
        (
            "feats/ancestry/awakened-animal/level-1/land-legs.json",
            "heritages:nlhVoQDfLKYM3j1l",
            Some(ItemChoiceRequirement::SwimmingAnimalAquatic),
        ),
        (
            "feats/class/druid/level-4/anthropomorphic-shape.json",
            "feats-srd:VaIHQzOE5ibmbtqU",
            None,
        ),
        (
            "feats/ancestry/tengu/level-9/soaring-form.json",
            "feats-srd:Tl8yckXeTCHnwrlM",
            None,
        ),
    ] {
        let record = load("feats-srd", path);
        let result =
            progression_at(&record, &format!("packs/pf2e/{path}"), &index, &resolver).unwrap();
        assert!(
            result
                .record_targets()
                .iter()
                .any(|edge| edge.target_key.to_string() == target),
            "{path}"
        );
        if let Some(choice) = choice {
            assert!(
                matches!(&result.requirements[0].expression, EntryCondition::Test(EntryTest::BuildCondition{
                condition: BuildCondition::Selection(SelectionRequirement::ItemChoice { choice: actual, .. }), ..
            }) if *actual == choice)
            );
        }
    }
    let record = load(
        "feats-srd",
        "feats/ancestry/poppet/level-5/insulated-poppet.json",
    );
    let result = progression(&record, &index, &resolver).unwrap();
    assert!(matches!(
        &result.requirements[1].expression,
        EntryCondition::Test(EntryTest::BuildCondition {
            condition: BuildCondition::Selection(SelectionRequirement::ItemChoice {
                choice: ItemChoiceRequirement::TsukumogamiMetalOrCeramic,
                ..
            }),
            name_range: None,
            ..
        })
    ));
}

#[test]
fn excluded_heritage_keeps_the_independent_skill_feat_branch() {
    let owner = feat(
        "feats-srd",
        "BuildFeat0000004",
        "Leshy Glide fixture",
        &["leaf leshy heritage or Cat Fall skill feat"],
    );
    let cat_fall = record(
        "feats-srd",
        json!({
            "_id": "CatFallFeat00001", "type": "feat", "name": "Cat Fall",
            "system": {"category": "skill", "traits": {"value": ["skill"]}}
        }),
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&cat_fall, "cat-fall.json");
    index.exclude_name("heritages", "Leaf Leshy");
    let resolver = SourceReferenceIndex::default();
    let result = progression(&owner, &index, &resolver).unwrap();
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected two different routes retained under OR");
    };
    assert_eq!(
        children[0],
        EntryCondition::Test(EntryTest::Unresolved {
            text: "leaf leshy".into()
        })
    );
    assert_eq!(result.record_targets()[0].target_key, cat_fall.key());
}

#[test]
#[ignore = "requires the authenticated pinned Foundry source export"]
fn pinned_476_combat_and_capability_evidence_distinguishes_origins_and_forms() {
    let root = std::path::PathBuf::from(
        std::env::var_os("ATLAS_PF2E_SOURCE").expect("set ATLAS_PF2E_SOURCE"),
    );
    let read = |path: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap()
    };
    let document = |path: &str| read(&format!("packs/pf2e/{path}"));
    let were = document("feats/archetype/werecreature/werecreature-dedication.json");
    let rules = were["system"]["rules"].as_array().unwrap();
    let has_rule = |key, predicate: Value, selector: Option<&str>, value: Value| {
        rules.iter().any(|rule| {
            rule["key"] == key
                && rule["predicate"] == predicate
                && rule["value"] == value
                && selector.is_none_or(|selector| rule["selector"] == selector)
        })
    };
    assert!(has_rule(
        "CreatureSize",
        json!(["werecreature:wererat", "change-shape:animal"]),
        None,
        json!("small")
    ));
    assert!(has_rule(
        "BaseSpeed",
        json!(["werecreature:wereshark", "change-shape:animal"]),
        Some("land"),
        json!(0)
    ));
    assert!(has_rule(
        "BaseSpeed",
        json!(["werecreature:wereshark", "change-shape:animal"]),
        Some("swim"),
        json!(35)
    ));
    assert!(has_rule(
        "BaseSpeed",
        json!(["werecreature:wereshark", "change-shape:hybrid"]),
        Some("swim"),
        json!(25)
    ));
    assert!(has_rule(
        "BaseSpeed",
        json!(["werecreature:werebat", {"or": ["change-shape:hybrid", "change-shape:animal"]}]),
        Some("fly"),
        json!(15)
    ));
    let locale = read("static/lang/re-en.json");
    let descriptions = &locale["PF2E"]["SpecificRule"]["Werecreature"];
    assert!(
        descriptions["Werebat"]["Description"]
            .as_str()
            .unwrap()
            .contains("begin and end your movement on a solid surface")
    );
    assert!(
        descriptions["Wererat"]["Description"]
            .as_str()
            .unwrap()
            .contains("Your animal shape is Small")
    );
    assert!(
        descriptions["Wereshark"]["Description"]
            .as_str()
            .unwrap()
            .contains("In your animal shape, you lose your land Speed")
    );

    let description = |path: &str| {
        document(path)["system"]["description"]["value"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let fox = description("heritages/kitsune/earthly-wilds-kitsune.json");
    let tailless = description("heritages/kitsune/empty-sky-kitsune.json");
    assert!(fox.contains("Your alternate form is a fox"));
    assert!(tailless.contains("called a tailless form"));
    let usher = description("deities/monitor-demigods/barzahk.json");
    let other_demigod = description("deities/monitor-demigods/monad.json");
    assert!(usher.contains("psychopomp usher"));
    assert!(other_demigod.contains("All aeons"));
    assert!(!other_demigod.contains("psychopomp usher"));
    assert!(
        description("feats/ancestry/elf/level-1/elven-weapon-familiarity.json")
            .contains("access to all uncommon weapons with the elf trait")
    );

    let bloodline = document("class-features/bloodline-angelic.json");
    let rules = bloodline["system"]["rules"].as_array().unwrap();
    assert!(rules.iter().any(|rule| {
        rule["option"] == "feature:bloodline:tradition:divine"
            && rule["predicate"] == json!([{"not":"parent:granter:slug:crossblooded-evolution"}])
    }));
    assert!(
        description("class-features/whisper-of-wings.json").contains("Spell List</strong> primal")
    );
    assert!(
        description("class-features/faiths-flamekeeper.json")
            .contains("Spell List</strong> divine")
    );
}
