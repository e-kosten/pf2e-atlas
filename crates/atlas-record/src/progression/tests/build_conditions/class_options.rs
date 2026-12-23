use super::*;
use SelectedClassOption::{DruidOrder, InventorInnovation, InvestigatorMethodology};

#[test]
fn class_choice_titles_share_selected_subjects_and_keep_the_written_ranges() {
    for (class, tag, selector, title, companion, alternative, branch) in [
        (
            "druid",
            "druid-order",
            DruidOrder,
            "Leaf Order",
            "Untamed Form",
            "leaf order or Untamed Form",
            0,
        ),
        (
            "inventor",
            "inventor-innovation",
            InventorInnovation,
            "Weapon Innovation",
            "Armor Innovation",
            "armor or weapon innovation",
            1,
        ),
        (
            "investigator",
            "investigator-methodology",
            InvestigatorMethodology,
            "Interrogation Methodology",
            "Empiricism Methodology",
            "empiricism or interrogation methodology",
            1,
        ),
    ] {
        let target = class_option("ClassOption00001", title, class, tag);
        let other = if selector == DruidOrder {
            feat("feats-srd", "OtherOption00001", companion, &[])
        } else {
            class_option("OtherOption00001", companion, class, tag)
        };
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&target, "option.json");
        index.insert(&other, "other.json");
        let raw = format!("  {}. ", title.to_lowercase());
        let owner = class_feat(class, &[&raw, alternative]);
        let result = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
        let exact = &result.requirements[0].expression;
        assert_eq!(
            *exact,
            EntryCondition::Test(EntryTest::BuildCondition {
                condition: Selection(S::ClassOption {
                    selector,
                    option: ConditionReference {
                        record_key: target.key().clone()
                    }
                }),
                label: title.to_lowercase(),
                name_range: Some(TextRange {
                    start: 2,
                    end: 2 + title.len()
                }),
            })
        );
        let EntryCondition::Any(grouped) = &result.requirements[1].expression else {
            panic!("lost alternative {alternative}");
        };
        assert_eq!(grouped.len(), 2);
        let subject = exact.progression_subject(owner.key()).unwrap();
        assert!(matches!(subject, Some(ProgressionSubject::Requirement(_))));
        assert_eq!(
            grouped[branch].progression_subject(owner.key()).unwrap(),
            subject
        );
        assert_eq!(grouped[1 - branch].linked_record().unwrap().0, other.key());
        let targets = result.record_targets();
        assert_eq!(targets.len(), 3);
        assert_eq!(
            targets[0].locator.field,
            "/system/prerequisites/value/0/value"
        );
        assert_eq!(
            targets[branch + 1].locator.field,
            "/system/prerequisites/value/1/value"
        );
        assert_eq!(
            targets[branch + 1].leaf_path,
            format!("/requirements/1/expression/children/{branch}")
        );
    }
}

#[test]
fn class_choice_title_does_not_replace_possession_or_other_class_families() {
    let target = class_option("LeafOrder0000001", "Leaf Order", "druid", "druid-order");
    let mut index = ProgressionIndex::new().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    index.insert(&target, "order.json");
    resolver.insert_source(target.key(), target.source());
    let owner = class_feat(
        "druid",
        &[
            "leaf order",
            "@UUID[Compendium.pf2e.classfeatures.Item.LeafOrder0000001]",
            "leaf order class feature",
        ],
    );
    let parsed = progression(&owner, &index, &resolver).unwrap();
    let [selected, explicit, qualified] = parsed.requirements.as_slice() else {
        panic!("expected all clauses");
    };
    for (clause, expected) in [
        (explicit, PrerequisiteEvidence::AuthoredReference),
        (qualified, PrerequisiteEvidence::QualifiedTitle),
    ] {
        assert!(
            matches!(&clause.expression, EntryCondition::Test(EntryTest::Record {record_key,evidence,..})
            if *evidence == expected && record_key == target.key())
        );
    }
    // A matching provider proves the explicit reference. It alone cannot
    // prove how an order was selected.
    let requirements = qualification::requirements(&parsed.requirements);
    let proof = qualification::qualify(
        target.key(),
        owner.key(),
        qualification::Route::Offer,
        &[],
        &[],
        &requirements,
    );
    assert_eq!(proof.proved.len(), 1);
    assert_eq!(proof.proved[0].path, "/requirements/1/expression");
    assert_eq!(proof.residual[0].body, &selected.expression);

    for (class, option) in [
        ("ranger", target),
        (
            "druid",
            class_option("WrongTag00000001", "Leaf Order", "druid", "rogue-racket"),
        ),
        (
            "druid",
            class_option("WrongClass000001", "Leaf Order", "oracle", "druid-order"),
        ),
        (
            "druid",
            feat("feats-srd", "WrongPack0000001", "Leaf Order", &[]),
        ),
        (
            "bard",
            class_option("OrdinaryMuse0001", "Maestro Muse", "bard", "bard-muse"),
        ),
    ] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&option, "option.json");
        let title = SourceNodeView::from(option.source())
            .name()
            .value()
            .unwrap();
        let owner = class_feat(class, &[title]);
        let result = progression(&owner, &index, &resolver).unwrap();
        assert!(matches!(&result.requirements[0].expression,
            EntryCondition::Test(EntryTest::Record { record_key,evidence:PrerequisiteEvidence::ExactTitle,.. }) if record_key == option.key()));
    }
}

#[test]
fn class_choice_title_preserves_reviewed_names_and_rejects_ambiguity() {
    let owner = class_feat("inventor", &["weapon innovation"]);
    let target = class_option(
        "WeaponOption0001",
        "Weapon Innovation",
        "inventor",
        "inventor-innovation",
    );
    let resolve = |index: &ProgressionIndex| {
        progression(&owner, index, &SourceReferenceIndex::default())
            .unwrap()
            .requirements
            .remove(0)
            .expression
    };
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&target, "option.json");
    for title in ["Weapon Innovation", "Weapon"] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&target, "option.json");
        index.exclude_name("classfeatures", title);
        assert!(matches!(
            resolve(&index),
            EntryCondition::Test(EntryTest::Unresolved { .. })
        ));
    }
    index.insert(
        &feat("feats-srd", "NamesakeFeat0001", "Weapon Innovation", &[]),
        "namesake.json",
    );
    assert!(matches!(
        resolve(&index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    static REVIEWED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "weapon innovation".into(),
            "classfeatures:WeaponOption0001".parse().unwrap(),
        )])
    });
    index.mappings = &REVIEWED;
    assert!(
        matches!(resolve(&index), EntryCondition::Test(EntryTest::Record {record_key,evidence:PrerequisiteEvidence::ReviewedMapping,..}) if &record_key == target.key())
    );
}

#[test]
#[ignore = "requires the authenticated pinned Foundry source export"]
fn pinned_class_choice_families_keep_exact_options_across_whole_titles_and_alternatives() {
    let mut index = ProgressionIndex::new().unwrap();
    visit(&pin().join("class-features"), &mut |path, item| {
        index.insert(&record("classfeatures", item), path);
    });
    index.insert(
        &record(
            "feats-srd",
            fixture("feats/class/druid/level-1/untamed-form"),
        ),
        "untamed-form.json",
    );
    let resolver = SourceReferenceIndex::default();
    let mut counts = BTreeMap::<_, [usize; 2]>::new();
    let mut subjects = BTreeSet::new();
    for class in ["druid", "inventor", "investigator", "shared-class-feats"] {
        visit(&pin().join("feats/class").join(class), &mut |path, item| {
            let owner = record("feats-srd", item);
            let Some(result) = progression_at(&owner, path, &index, &resolver) else {
                return;
            };
            for (i, clause) in result.requirements.iter().enumerate() {
                clause.visit_nodes(i, |expression, _, _, alternative| {
                    let EntryCondition::Test(EntryTest::BuildCondition {
                        condition: Selection(S::ClassOption { selector, option }),
                        ..
                    }) = expression
                    else {
                        return;
                    };
                    if !matches!(
                        selector,
                        DruidOrder | InventorInnovation | InvestigatorMethodology
                    ) {
                        return;
                    }
                    let Some(ProgressionSubject::Requirement(key)) =
                        expression.progression_subject(owner.key()).unwrap()
                    else {
                        panic!("expected a class option requirement for {path}");
                    };
                    assert_eq!(
                        selected_class_option(&key).as_ref(),
                        Some(&option.record_key)
                    );
                    assert_eq!(expression.linked_record().unwrap().0, &option.record_key);
                    counts.entry(*selector).or_default()[usize::from(alternative)] += 1;
                    subjects.insert(key);
                });
            }
        });
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            (DruidOrder, [28, 8]),
            (InventorInnovation, [17, 15]),
            (InvestigatorMethodology, [8, 2])
        ])
    );
    assert_eq!(subjects.len(), 16);
    let archetype = record(
        "feats-srd",
        fixture("feats/archetype/munitions-master/munitions-master-dedication"),
    );
    let result = progression(&archetype, &index, &resolver).unwrap();
    assert!(
        matches!(&result.requirements[0].expression, EntryCondition::Test(EntryTest::Record {record_key,..})
        if record_key.to_string()=="classfeatures:YbYrSnBL5VLGosxO")
    );
}
