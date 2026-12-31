use super::*;
use crate::progression::{EntryConditionExt, EntryTest};

fn spell(pack: &str, id: &str, name: &str) -> SourceBackedRecord {
    record(
        pack,
        json!({"_id": id, "type": "spell", "name": name, "system": {}}),
    )
}

fn expression(owner: &SourceBackedRecord, index: &ProgressionIndex) -> EntryCondition {
    progression(owner, index, &SourceReferenceIndex::default())
        .unwrap()
        .requirements
        .remove(0)
        .expression
}

#[test]
fn scoped_spell_alias_requires_the_exact_owner_kind_key_and_current_title() {
    let written = "ability to cast mage hand";
    let owner = feat("feats-srd", "jZbhRBR2yawntSmd", "Agile Hand", &[written]);
    let stranger = feat("feats-srd", "UnrelatedFeat001", "Other Feat", &[written]);
    let bare = feat(
        "feats-srd",
        "jZbhRBR2yawntSmd",
        "Agile Hand",
        &["mage hand"],
    );
    let key = "pwzdSlJgYqN7bs2w";
    for decoy in [
        spell("spells-srd", "UnrelatedSpell01", "Telekinetic Hand"),
        spell("spells-srd", key, "Renamed Hand"),
        spell("other-spells", key, "Telekinetic Hand"),
        feat("spells-srd", key, "Telekinetic Hand", &[]),
    ] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&decoy, "decoy.json");
        assert_eq!(
            expression(&owner, &index),
            EntryCondition::Test(EntryTest::Unresolved {
                text: written.to_owned()
            })
        );
    }
    let target = spell("spells-srd", key, "Telekinetic Hand");
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&target, "telekinetic-hand.json");
    assert_eq!(
        expression(&owner, &index)
            .linked_record()
            .map(|(key, span)| (key.clone(), span)),
        Some((target.key().clone(), Some(TextRange { start: 16, end: 25 })))
    );
    assert!(matches!(
        expression(&stranger, &index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    assert!(matches!(
        expression(&bare, &index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn reanimator_ties_spell_slot_access_to_summon_undead() {
    let owner = feat(
        "feats-srd",
        "5Cm2TYHzoO2DbQNM",
        "Reanimator Dedication",
        &["able to cast animate dead with a spell slot"],
    );
    let summon = spell("spells-srd", "9WGeBwIIbbUuWKq0", "Summon Undead");
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&summon, "summon-undead.json");
    assert!(matches!(
        expression(&owner, &index),
        EntryCondition::Test(EntryTest::Casting{
            requirement: CastingRequirement::NamedSpell {
                ref record_key, access: Some(NamedSpellAccess::FromSpellSlot), ..
            }, ..
        }) if record_key == summon.key()
    ));
}

#[test]
fn shared_counterspell_never_retargets_the_single_written_name_inline() {
    let owner = feat(
        "feats-srd",
        "k72W0qMXsX5ekJTF",
        "Reflect Spell",
        &["Counterspell"],
    );
    let prepared = feat(
        "feats-srd",
        "EpBG4CFMNSZQx7vI",
        "Counterspell (Prepared)",
        &[],
    );
    let spontaneous = feat(
        "feats-srd",
        "deoHKUzpzT7iwWhL",
        "Counterspell (Spontaneous)",
        &[],
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&prepared, "prepared.json");
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!("shared name must remain an alternative");
    };
    assert_eq!(children[0].linked_record(), Some((prepared.key(), None)));
    assert_eq!(
        children[1],
        EntryCondition::Test(EntryTest::Unresolved {
            text: "Counterspell (Spontaneous)".into()
        })
    );
    index.insert(&spontaneous, "spontaneous.json");
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!("shared name must remain an alternative");
    };
    assert_eq!(children[1].linked_record(), Some((spontaneous.key(), None)));
}

#[test]
fn legacy_necromancer_route_keeps_class_choice_qualification_and_unknown_alternative() {
    let make_class = |id, name| {
        record(
            "classes",
            json!({"_id":id,"type":"class","name":name,"system":{}}),
        )
    };
    let cleric = make_class("EizrWvUPMS67Pahd", "Cleric");
    let oracle = make_class("pWHx4SXcft9O2udP", "Oracle");
    let bones = class_option("IaxmCkdsPlA52spu", "Bones", "oracle", "oracle-mystery");
    let owner = feat(
        "feats-srd",
        "PxBQ4JdaPS2KTAG7",
        "Necromancer's Visage",
        &["cleric with a negative font, oracle of bones, or necromancer wizard"],
    );
    let mut index = ProgressionIndex::new().unwrap();
    for option in [&cleric, &oracle, &bones] {
        index.insert(option, "option.json");
    }
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!("legacy routes must remain alternatives");
    };
    assert!(matches!(
        children[0], EntryCondition::All(ref requirements)
            if requirements[0].linked_record().is_some_and(|(key, _)| key == cleric.key())
            && matches!(requirements[1], EntryCondition::Test(EntryTest::BuildCondition{
                condition: BuildCondition::Divine(DivineRequirement::HasFont { font: DivineFont::Harm }), ..
            }))
    ));
    assert!(matches!(
        children[1], EntryCondition::All(ref requirements)
            if requirements[0].linked_record().is_some_and(|(key, _)| key == oracle.key())
            && matches!(requirements[1], EntryCondition::Test(EntryTest::BuildCondition{
                condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
                    selector: SelectedClassOption::OracleMystery, ref option,
                }), ..
            }) if &option.record_key == bones.key())
    ));
    assert_eq!(
        children[2],
        EntryCondition::Test(EntryTest::Unresolved {
            text: "necromancer wizard".into()
        })
    );
}

#[test]
fn living_hair_requires_the_checked_choice_and_its_unarmed_grant() {
    let owner = feat(
        "feats-srd",
        "PDFbfCrV2z0wfMz0",
        "Demon's Hair",
        &["Living Hair"],
    );
    let make_armaments = |category, choice, predicate: &str| {
        record(
            "feats-srd",
            json!({
                "_id": "XHaxSBOaFMnBbBKt", "type": "feat", "name": "Witch's Armaments",
                "system": { "category": category, "rules": [
                    {"key": "ChoiceSet", "rollOption": "witchs-armaments",
                     "choices": [{"value": choice}]},
                    {"key": "Strike", "category": "unarmed", "predicate": [predicate]},
                ]}
            }),
        )
    };
    for (category, choice, predicate) in [
        ("class", "teeth", "witchs-armaments:hair"),
        ("class", "hair", "witchs-armaments:nails"),
        ("ancestry", "hair", "witchs-armaments:hair"),
    ] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(
            &make_armaments(category, choice, predicate),
            "witchs-armaments.json",
        );
        assert!(matches!(
            expression(&owner, &index),
            EntryCondition::Test(EntryTest::Unresolved { .. })
        ));
    }
    let source = make_armaments("class", "hair", "witchs-armaments:hair");
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&source, "witchs-armaments.json");
    assert!(
        matches!(expression(&owner, &index), EntryCondition::Test(EntryTest::BuildCondition{
        condition: BuildCondition::Selection(SelectionRequirement::ItemChoice {
            source: ref key, choice: ItemChoiceRequirement::WitchLivingHair, ..
        }), ..
    }) if key == source.key())
    );
}

#[test]
fn reviewed_alternatives_keep_unavailable_class_as_prose_instead_of_linking_a_namesake() {
    let owner = feat(
        "feats-srd",
        "T4Xm8vYtnGMOM0Cw",
        "Echoing Channel",
        &["Embodiment of Balance or Cleric"],
    );
    let animist = feat(
        "feats-srd",
        "8Y9DCalsSnXHDCeV",
        "Embodiment of the Balance",
        &[],
    );
    let decoy = record(
        "classes",
        json!({
            "_id":"OtherCleric00001","type":"class","name":"Cleric","system":{}
        }),
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&decoy, "unrelated-cleric.json");
    index.insert(&animist, "embodiment-of-the-balance.json");
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!("the authored alternative should survive a missing target");
    };
    assert!(
        children[0]
            .linked_record()
            .is_some_and(|(key, _)| key == animist.key())
    );
    assert_eq!(
        children[1],
        EntryCondition::Test(EntryTest::Unresolved {
            text: "Cleric".into()
        })
    );
}

#[test]
fn unavailable_champion_cause_retains_its_authored_qualifier() {
    let owner = feat(
        "feats-srd",
        "56BMXlQlZtg39SMV",
        "Lasting Doubt",
        &["redeemer cause"],
    );
    let index = ProgressionIndex::new().unwrap();
    assert_eq!(
        expression(&owner, &index),
        EntryCondition::Test(EntryTest::Unresolved {
            text: "redeemer cause".into()
        })
    );
}

#[test]
fn a_whole_title_cannot_replace_a_reviewed_casting_requirement() {
    let catalog = prerequisite_mappings().unwrap();
    let mut exercised = false;
    for (key, claims) in &catalog.records {
        for claim in claims {
            if claim.require.is_some() || !claim.clause.starts_with("ability to cast ") {
                continue;
            }
            exercised = true;
            let written = claim.clause.as_str();
            let owner = feat("feats-srd", key.id().as_str(), "Owner", &[written]);
            let alias =
                &claim.aliases[&normalize_title(written.trim_start_matches("ability to cast "))];
            let decoy = feat("feats-srd", "UnrelatedFeat001", written, &[]);
            for title in [None, Some("Renamed"), Some(alias.title.as_str())] {
                let mut index = ProgressionIndex::new().unwrap();
                index.insert(&decoy, "decoy.json");
                if let Some(title) = title {
                    index.insert(
                        &spell("spells-srd", alias.target.id().as_str(), title),
                        "spell.json",
                    );
                }
                let result = expression(&owner, &index);
                if title == Some(alias.title.as_str()) {
                    assert_eq!(result.linked_record().unwrap().0, &alias.target);
                } else {
                    assert!(
                        matches!(result, EntryCondition::Test(EntryTest::Unresolved { .. })),
                        "{written}: {result:?}"
                    );
                }
            }
        }
    }
    assert!(exercised, "missing reviewed ability-to-cast aliases");
}

#[test]
fn reviewed_group_resolves_each_member_even_when_the_whole_title_exists() {
    let clause = "Scampering Sabotage or Scurry!";
    let owner = feat(
        "feats-srd",
        "T4fzPM7BHasKlI6P",
        "Gremlin Scuttle",
        &[clause],
    );
    let ordinary = feat("feats-srd", "OrdinaryFeat0001", "Other", &[clause]);
    let decoy = feat("feats-srd", "UnrelatedFeat001", clause, &[]);
    let first = feat("feats-srd", "RNnqhhMLPBFVeIyx", "Scampering Sabotage", &[]);
    let second = feat("feats-srd", "mzSKb12YVNN8U0NC", "Scurry! (Gremlin)", &[]);
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&decoy, "decoy.json");
    index.insert(&first, "first.json");
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!()
    };
    assert_eq!(children[0].linked_record().unwrap().0, first.key());
    assert!(matches!(
        children[1],
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    index.insert(&second, "second.json");
    let EntryCondition::Any(children) = expression(&owner, &index) else {
        panic!()
    };
    assert_eq!(
        children
            .iter()
            .map(|c| c.linked_record().unwrap().0)
            .collect::<Vec<_>>(),
        [first.key(), second.key()]
    );
    assert_eq!(
        expression(&ordinary, &index).linked_record().unwrap().0,
        decoy.key()
    );
}
