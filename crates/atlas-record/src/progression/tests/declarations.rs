use super::*;
use PrerequisiteExpression::{AllOf, AnyOf, Proficiency, Unresolved};
use mappings::Operand;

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

// Count intentional prose separately from targets which failed to bind.
fn expected_text(op: &Operand) -> usize {
    match op {
        Operand::Any { of } | Operand::All { of } => of.iter().map(expected_text).sum(),
        Operand::Text { .. } | Operand::Examples { .. } => 1,
        _ => 0,
    }
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE"]
fn audit_prerequisite_declarations() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut index = ProgressionIndex::new().unwrap();
    let mut refs = SourceReferenceIndex::default();
    let mut owners = Vec::new();
    // Enumerate source fields independently of the catalog. Include target-only
    // families too so a missing choice or changed title cannot pass on its ID.
    for (pack, dir) in [
        ("feats-srd", "feats"),
        ("classes", "classes"),
        ("classfeatures", "class-features"),
        ("spells-srd", "spells"),
        ("heritages", "heritages"),
        ("pathfinder-society-boons", "pathfinder-society-boons"),
        ("actionspf2e", "actions"),
        ("ancestries", "ancestries"),
    ] {
        visit(&root.join(dir), &mut |path, doc| {
            let count = doc
                .pointer("/system/prerequisites/value")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let rec = record(pack, doc);
            index.insert(&rec, path);
            refs.insert_source(rec.key(), rec.source());
            if count > 0 {
                owners.push((rec, path.to_owned(), count))
            }
        })
    }
    let mut issues = Vec::new();
    let mut checked = 0;
    let mut pairs = 0;
    let mut fields = 0;
    let declared = index.declarations;
    static EMPTY: BTreeMap<RecordKey, Vec<mappings::Clause>> = BTreeMap::new();
    for (owner, path, count) in &owners {
        fields += count;
        let key = owner.key();
        let Some(rows) = declared.get(key) else {
            continue;
        };
        let current = progression_at(owner, path, &index, &refs).unwrap();
        index.declarations = &EMPTY;
        let ordinary = progression_at(owner, path, &index, &refs).unwrap();
        index.declarations = declared;
        for claim in rows {
            let mut matched = current.requirements.iter().enumerate().filter(|(_, c)| {
                owner.authored_content_at(&c.locator).value() == Some(claim.clause.as_str())
            });
            let Some((i, c)) = matched.next() else {
                issues.push(format!("{key} missing {:?}", claim.clause));
                continue;
            };
            let loc = &c.locator.field;
            if matched.next().is_some() || ordinary.requirements[i] == *c {
                issues.push(format!("{key} {loc} ambiguous or ineffective declaration"));
            }
            let mut unresolved = 0;
            let mut targets = Vec::new();
            c.visit_nodes(i, |node, _, _, _| {
                if matches!(node, Unresolved { .. }) {
                    unresolved += 1
                }
                if let Some(link) = node.linked_record() {
                    targets.push((node, link))
                }
            });
            if unresolved != claim.require.as_ref().map_or(0, expected_text) {
                issues.push(format!("{key} {loc} unexpected unresolved operand"));
            }
            if let Some(Operand::Examples { candidates }) = &claim.require
                && candidates.len() != targets.len()
            {
                issues.push(format!("{key} {loc} missing verified example"));
            }
            for (phrase, alias) in &claim.aliases {
                let uses = targets
                    .iter()
                    .filter(|(node, (t, r))| {
                        use PrerequisiteEvidence::{QualifiedIdentity, QualifiedTitle};
                        let proof = matches!(
                            (t.pack().as_str(), node),
                            (
                                "feats-srd",
                                PrerequisiteExpression::Record {
                                    evidence: QualifiedIdentity,
                                    ..
                                }
                            ) | (
                                "classfeatures",
                                PrerequisiteExpression::Record {
                                    evidence: QualifiedTitle,
                                    ..
                                }
                            ) | (
                                "spells-srd",
                                PrerequisiteExpression::Casting {
                                    requirement: CastingRequirement::NamedSpell { .. }
                                }
                            )
                        );
                        proof
                            && *t == &alias.target
                            && r.as_ref().is_some_and(|range| {
                                normalize_title(&claim.clause[range.start..range.end]) == *phrase
                            })
                    })
                    .count();
                if uses != 1 {
                    issues.push(format!(
                        "{key} {loc} {phrase} -> {} has {uses} uses with expected evidence",
                        alias.target
                    ))
                }
                pairs += 1;
            }
            checked += 1;
        }
    }
    for key in declared.keys() {
        if !owners.iter().any(|(r, _, _)| r.key() == key) {
            issues.push(format!("{key} missing owner or fields"))
        }
    }
    assert!(issues.is_empty(), "{}", issues.join("\n"));
    assert_eq!(
        (owners.len(), fields, checked, pairs),
        (4075, 4838, 73, 37),
        "review changed fields and declarations against the source pin"
    );
}
