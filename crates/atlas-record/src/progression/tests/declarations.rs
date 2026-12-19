use super::*;
use PrerequisiteExpression::{AllOf, AnyOf, Proficiency, Unresolved};

#[test]
fn aliases_are_confined_to_the_exact_field_and_move_with_it() {
    let mut index = ProgressionIndex::new().unwrap();
    let target = feat(
        "feats-srd",
        "EpBG4CFMNSZQx7vI",
        "Counterspell (Prepared)",
        &[],
    );
    index.insert(&target, "target.json");
    let prepare = |clauses: &[&str]| {
        let owner = feat(
            "feats-srd",
            "IMPP5pa8AmvCby4W",
            "Clever Counterspell",
            clauses,
        );
        progression(&owner, &index, &SourceReferenceIndex::default())
            .unwrap()
            .requirements
    };
    let rows = prepare(&["trained in Athletics", "Counterspell", "counterspell."]);
    assert!(matches!(rows[0].expression, Proficiency { .. }));
    assert_eq!(rows[1].locator.field, "/system/prerequisites/value/1/value");
    assert_eq!(rows[1].expression.linked_record().unwrap().0, target.key());
    assert!(matches!(rows[2].expression, Unresolved { .. }));
    assert!(
        prepare(&["Counterspell", "Counterspell"])
            .iter()
            .all(|c| matches!(c.expression, Unresolved { .. }))
    );
}

#[test]
fn missing_targets_preserve_independent_requirements_and_open_conditions() {
    let index = ProgressionIndex::new().unwrap();
    let expression = |id: &str, clause: &str| {
        let owner = feat("feats-srd", id, "Owner", &[clause]);
        progression(&owner, &index, &SourceReferenceIndex::default())
            .unwrap()
            .requirements
            .remove(0)
            .expression
    };
    let AllOf { children } = expression("A3j9m1aKDb9nErrM", "master in Crafting, Quick Repair")
    else {
        panic!()
    };
    assert!(
        matches!(children.as_slice(),[Proficiency{minimum:ProficiencyRank::Master,..},Unresolved{text}] if text=="Quick Repair")
    );
    let AnyOf { children } = expression("k72W0qMXsX5ekJTF", "Counterspell") else {
        panic!()
    };
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|e| matches!(e, Unresolved { .. })));
    let clause = "dokkaebi goblin heritage or Tian Xia origin";
    assert_eq!(
        expression("lXa8w9W4BIFkuagU", clause),
        Unresolved {
            text: clause.into()
        }
    );
}

#[test]
fn editing_a_prerequisite_does_not_remove_a_sibling_or_claim_another_record() {
    let text = "trained in Diplomacy as well as either Arcana, Nature Occultism, or Religion";
    let prepare = |id: &str, s: &str| {
        let owner = feat(
            "feats-srd",
            id,
            "Pactbinder Dedication",
            &[s, "expert in Crafting"],
        );
        progression(
            &owner,
            &ProgressionIndex::new().unwrap(),
            &SourceReferenceIndex::default(),
        )
        .unwrap()
        .requirements
    };
    let rows = prepare("uD8J9wAE3KB2w0Cf", text);
    assert!(
        matches!(&rows[0].expression,AllOf{children} if matches!(children.as_slice(),[Proficiency{..},AnyOf{children}] if children.len()==4))
    );
    for edited in [
        prepare("uD8J9wAE3KB2w0Cf", &text.replace("Diplomacy", "Deception")),
        prepare("UnrelatedFeat001", text),
    ] {
        assert_ne!(edited[0].expression, rows[0].expression);
        assert_eq!(edited[1].expression, rows[1].expression);
    }
}
