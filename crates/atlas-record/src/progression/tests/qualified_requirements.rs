use super::*;
use crate::progression::{EntryConditionExt, EntryTest};
#[test]
fn qualified_proficiency_keeps_the_exact_subject_rank_and_wording() {
    use QualifiedProficiencySubject as Subject;
    let cases = [
        (
            "trained in at least one type of one-handed firearm",
            ProficiencyRank::Trained,
            Subject::WeaponsInGroups {
                any_of: vec!["firearm".into()],
                usage: Some("held-in-one-hand".into()),
            },
        ),
        (
            "expert with at least one type of firearm",
            ProficiencyRank::Expert,
            Subject::WeaponsInGroups {
                any_of: vec!["firearm".into()],
                usage: None,
            },
        ),
        (
            "trained in sawtooth sabres",
            ProficiencyRank::Trained,
            Subject::WeaponBase {
                base: "sawtooth-saber".into(),
            },
        ),
        (
            "expert in Hellknight half plate or Hellknight plate",
            ProficiencyRank::Expert,
            Subject::ArmorBases {
                any_of: vec!["hellknight-half-plate".into(), "hellknight-plate".into()],
            },
        ),
        (
            "expert in at least one saving throw",
            ProficiencyRank::Expert,
            Subject::AnySavingThrow,
        ),
        (
            "master proficiency in a weapon",
            ProficiencyRank::Master,
            Subject::AnyWeapon,
        ),
        (
            "expert in any kind of weapon or unarmed attacks",
            ProficiencyRank::Expert,
            Subject::AnyWeaponOrUnarmed,
        ),
        (
            "trained in the weapon you chose for Unconventional Weaponry",
            ProficiencyRank::Trained,
            Subject::UnconventionalWeaponrySelection,
        ),
    ];
    let statements = cases.each_ref().map(|(text, _, _)| *text);
    let source = feat("feats-srd", "QualifiedRank001", "Rank fixture", &statements);
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(result.requirements.len(), cases.len());
    for (clause, (label, minimum, subject)) in result.requirements.into_iter().zip(cases) {
        assert!(clause.expression.linked_record().is_none());
        assert_eq!(
            clause.expression,
            EntryCondition::Test(EntryTest::BuildCondition {
                name_range: None,
                condition: BuildCondition::QualifiedProficiency { subject, minimum },
                label: label.into(),
            }),
        );
    }
}

#[test]
fn staff_acrobat_uses_one_source_defined_weapon_set_in_its_own_scope() {
    let statements = [
        "trained with at least one of the following weapons: staff, bo staff, halfling sling staff, or any weapon in the spear or polearm group (referred to in this archetype as \"your staff\")",
        "expert proficiency in your staff",
    ];
    let source = feat(
        "feats-srd",
        "QualifiedRank002",
        "Staff fixture",
        &statements,
    );
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression_at(
        &source,
        "packs/pf2e/feats/archetype/staff-acrobat/fixture.json",
        &index,
        &resolver,
    )
    .unwrap();
    for (clause, (label, minimum)) in result.requirements.into_iter().zip(
        statements
            .into_iter()
            .zip([ProficiencyRank::Trained, ProficiencyRank::Expert]),
    ) {
        assert_eq!(
            clause.expression,
            EntryCondition::Test(EntryTest::BuildCondition {
                name_range: None,
                condition: BuildCondition::QualifiedProficiency {
                    subject: QualifiedProficiencySubject::WeaponsByBaseOrGroup {
                        bases: [
                            "staff".into(),
                            "bo-staff".into(),
                            "halfling-sling-staff".into()
                        ],
                        groups: ["spear".into(), "polearm".into()],
                    },
                    minimum,
                },
                label: label.into(),
            }),
        );
    }
    let wrong_scope = progression(&source, &index, &resolver).unwrap();
    assert!(wrong_scope.requirements.iter().all(|clause| {
        matches!(
            clause.expression,
            EntryCondition::Test(EntryTest::Unresolved { .. })
        )
    }));
}

#[test]
fn compound_ranks_keep_their_authored_boolean_scope() {
    let source = feat(
        "feats-srd",
        "QualifiedRank003",
        "Rank fixture",
        &[
            "trained in martial weapons and either Diplomacy or Intimidation",
            "legendary in Thievery or master in Arcana, Nature, Occultism, or Religion",
            "trained in Deception and at least one firearm",
        ],
    );
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression(&source, &index, &resolver).unwrap();
    let skill = |name: &str, minimum| {
        EntryCondition::Test(EntryTest::Proficiency {
            subject: ProficiencySubject::Skill { name: name.into() },
            minimum,
        })
    };
    use ProficiencyRank::{Legendary, Master, Trained};
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::All(vec![
            EntryCondition::Test(EntryTest::Proficiency {
                subject: ProficiencySubject::ClassCategory {
                    category: ClassProficiency::Martial
                },
                minimum: Trained,
            }),
            EntryCondition::Any(vec![
                skill("Diplomacy", Trained),
                skill("Intimidation", Trained)
            ]),
        ]),
    );
    assert_eq!(
        result.requirements[1].expression,
        EntryCondition::Any(vec![
            skill("Thievery", Legendary),
            skill("Arcana", Master),
            skill("Nature", Master),
            skill("Occultism", Master),
            skill("Religion", Master),
        ]),
    );
    assert_eq!(
        result.requirements[2].expression,
        EntryCondition::All(vec![
            skill("Deception", Trained),
            EntryCondition::Test(EntryTest::BuildCondition {
                name_range: None,
                condition: BuildCondition::QualifiedProficiency {
                    subject: QualifiedProficiencySubject::WeaponsInGroups {
                        any_of: vec!["firearm".into()],
                        usage: None,
                    },
                    minimum: Trained,
                },
                label: "trained in at least one firearm".into(),
            }),
        ]),
    );
}

#[test]
fn qualified_companion_options_keep_qualifications_on_one_companion() {
    let source = feat(
        "feats-srd",
        "QualifiedBeast01",
        "Companion fixture",
        &[
            "a mature animal companion or an advanced construct companion",
            "familiar or nimble or savage animal companion",
            "you have multiple animal companions",
            "animal companion with an agile or finesse unarmed attack",
        ],
    );
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let result = progression(&source, &index, &resolver).unwrap();
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected an animal/construct alternative");
    };
    assert_eq!(children.len(), 2);
    for (child, (companion, qualification)) in children.iter().zip([
        (CompanionKind::Animal, CompanionQualification::Mature),
        (CompanionKind::Construct, CompanionQualification::Advanced),
    ]) {
        assert!(
            matches!(child, EntryCondition::Test(EntryTest::BuildCondition{
            condition: BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Has {
                companion: actual, qualification: Some(predicate),
            }), ..
        }) if *actual == companion && *predicate == qualification)
        );
    }
    assert!(
        matches!(&result.requirements[1].expression, EntryCondition::Any(children)
            if matches!(children.as_slice(), [
                EntryCondition::Test(EntryTest::Companion{ capability: CompanionCapability::Familiar, .. }),
                EntryCondition::Test(EntryTest::BuildCondition{ condition: BuildCondition::QualifiedCompanion(
                    QualifiedCompanionRequirement::Has {
                        companion: CompanionKind::Animal,
                        qualification: Some(CompanionQualification::NimbleOrSavage),
                    }), ..
                }),
            ])
        )
    );
    assert!(matches!(
        &result.requirements[2].expression,
        EntryCondition::Test(EntryTest::BuildCondition {
            name_range: None,
            condition: BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Count {
                companion: CompanionKind::Animal,
                count: CountRequirement::AtLeast { count: 2 },
            }),
            ..
        })
    ));
    assert!(
        matches!(&result.requirements[3].expression, EntryCondition::Test(EntryTest::BuildCondition{
        condition: BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Has {
            companion: CompanionKind::Animal,
            qualification: Some(CompanionQualification::UnarmedAttackTrait { any_of }),
        }), ..
    }) if any_of.iter().map(TraitKey::identifier).eq(["agile", "finesse"]))
    );
}

#[test]
fn companion_feat_alternatives_keep_exact_targets_and_spans() {
    let source = feat(
        "feats-srd",
        "wteuGNhOXLvBudRQ",
        "Ferocious Beasts",
        &["animal companion, Pet, or Bonded Animal"],
    );
    let animist = feat(
        "feats-srd",
        "lGB1C4r2EtqDY9oy",
        "Apparition Cloud",
        &["Spirit Familiar"],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    for (id, title) in [
        ("6yPrvbSDaa8glLjn", "Pet"),
        ("pLjvgeqwHrYdg411", "Bonded Animal"),
        ("FCivW0HZhm7PoxrC", "Spirit Familiar (Witch)"),
    ] {
        index.insert(&feat("feats-srd", id, title, &[]), "fixture.json");
    }
    let result = progression(&source, &index, &resolver).unwrap();
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected the three authored alternatives");
    };
    assert!(matches!(
        children[0],
        EntryCondition::Test(EntryTest::Companion {
            capability: CompanionCapability::AnimalCompanion,
            ..
        })
    ));
    let text = "animal companion, Pet, or Bonded Animal";
    let namesake = feat("feats-srd", "QualifiedBeast02", "Other feat", &[text]);
    let unlinked = progression(&namesake, &index, &resolver).unwrap();
    assert_eq!(
        unlinked.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { text: text.into() })
    );
    for (child, (id, name)) in children[1..].iter().zip([
        ("6yPrvbSDaa8glLjn", "Pet"),
        ("pLjvgeqwHrYdg411", "Bonded Animal"),
    ]) {
        let (target, Some(range)) = child.linked_record().unwrap() else {
            panic!("expected a precise authored span");
        };
        assert_eq!(target.id().as_str(), id);
        assert_eq!(&text[range.start..range.end], name);
    }
    let unlinked = progression(&animist, &index, &resolver).unwrap();
    assert!(matches!(
        unlinked.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    index.insert(
        &feat(
            "feats-srd",
            "8VvRnIQI2x9bmlmQ",
            "Spirit Familiar (Animist)",
            &[],
        ),
        "fixture.json",
    );
    let linked = progression(&animist, &index, &resolver).unwrap();
    let (target, _) = linked.requirements[0].expression.linked_record().unwrap();
    assert_eq!(target.id().as_str(), "8VvRnIQI2x9bmlmQ");
}

#[test]
fn mature_companion_milestones_preserve_named_feat_dependencies() {
    let ranger = feat(
        "feats-srd",
        "U52NMdeSNbjSSRHE",
        "Incredible Companion (Ranger)",
        &["Mature Animal Companion"],
    );
    let chorus = feat(
        "feats-srd",
        "c6vqVL15nSP6lVAB",
        "Chorus Companion",
        &["mature animal companion"],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.insert(
        &feat(
            "feats-srd",
            "tpkJXDpSuGznfzGJ",
            "Mature Animal Companion (Ranger)",
            &[],
        ),
        "fixture.json",
    );
    let named = progression(&ranger, &index, &resolver).unwrap();
    let (target, _) = named.requirements[0].expression.linked_record().unwrap();
    assert_eq!(target.id().as_str(), "tpkJXDpSuGznfzGJ");
    let qualified = progression(&chorus, &index, &resolver).unwrap();
    assert!(matches!(
        qualified.requirements[0].expression,
        EntryCondition::Test(EntryTest::BuildCondition {
            name_range: None,
            condition: BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Has {
                companion: CompanionKind::Animal,
                qualification: Some(CompanionQualification::Mature),
            }),
            ..
        })
    ));
}
