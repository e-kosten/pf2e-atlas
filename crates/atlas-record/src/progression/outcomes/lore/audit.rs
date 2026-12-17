//! Developer-only checks compare original inputs, before any correction is applied.
use super::*;
use crate::progression::tests::record;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

fn visit(path: &Path, check: &mut impl FnMut(Value)) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, check);
        } else if path.extension().is_some_and(|e| e == "json") {
            let doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if doc["system"]["description"]["value"]
                .as_str()
                .is_some_and(|s| s.contains(" Lore"))
            {
                check(doc);
            }
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_lore_awards_agree_or_have_a_checked_correction() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut remaining = reviewed::CATALOG
        .as_ref()
        .unwrap()
        .iter()
        .filter(|(_, entry)| {
            matches!(
                entry.rule,
                reviewed::evidence::Rule::NamedLore {
                    replaces: Some(_),
                    ..
                }
            )
        })
        .map(|(key, _)| key.clone())
        .collect::<BTreeSet<_>>();
    let mut problems = vec![];
    for (pack, dir) in [
        ("backgrounds", "backgrounds"),
        ("feats-srd", "feats"),
        ("heritages", "heritages"),
    ] {
        visit(&root.join(dir), &mut |doc| {
            let system = &doc["system"];
            let text = system["description"]["value"].as_str().unwrap();
            let owner = record(pack, doc.clone());
            let mut check = |clause: &str, original: &str, written: &str, field: &str| {
                if original != written {
                    if correction(&owner, original, clause) == Some(written) {
                        remaining.remove(owner.key());
                    } else {
                        problems.push(format!(
                            "{} {field}: {original:?} disagrees with {clause:?}",
                            owner.key()
                        ));
                    }
                }
            };
            if pack == "backgrounds" {
                if let Some([slot]) = system["trainedSkills"]["lore"]
                    .as_array()
                    .map(Vec::as_slice)
                    && let Some(original) = slot.as_str()
                    && let Some((_, rest)) = text.split_once("You're trained in the ")
                    && let Some((pair, _)) = rest.split_once(" Lore skill.")
                    && let Some((_, qualifier)) = pair.split_once(" skill and the ")
                    && !qualifier.contains(['<', '.'])
                {
                    check(
                        &format!("You're trained in the {pair} Lore skill."),
                        original,
                        &format!("{qualifier} Lore"),
                        "/system/trainedSkills/lore/0",
                    );
                }
                return;
            }
            if let Some((clause, _, names)) = named_award(text)
                && let [written] = names.as_slice()
                && let Some(rules) = system["rules"].as_array()
            {
                let fields = rules
                    .iter()
                    .enumerate()
                    .filter_map(|(index, r)| {
                        let slug = r["path"].as_str()?.strip_prefix("system.skills.")?;
                        let ProficiencySubject::Lore { name } = lore(slug)? else {
                            return None;
                        };
                        Some((index, name))
                    })
                    .collect::<Vec<_>>();
                if let [(index, original)] = fields.as_slice() {
                    check(
                        clause,
                        original,
                        written,
                        &format!("/system/rules/{index}/path"),
                    );
                }
            }
            // The presence of a different skill effect is not evidence for this subject.
            if let Some((_, tail)) = text.split_once("You also become trained in ")
                && let Some((word, _)) = tail.split_once(" Lore.")
                && !word.contains(char::is_whitespace)
            {
                let subject = ProficiencySubject::Lore {
                    name: format!("{word} Lore"),
                };
                let rows = proficiency_evidence(&owner).bindings();
                let ranks = rows
                    .iter()
                    .filter(|r| r.subject == subject)
                    .map(|r| (r.selection, r.rank, r.level))
                    .collect::<Vec<_>>();
                assert_eq!(
                    ranks,
                    [(OutcomeSelection::Fixed, Trained, None)],
                    "{} {subject:?}",
                    owner.key()
                );
            }
        });
    }
    assert!(
        remaining.is_empty() && problems.is_empty(),
        "Stale Lore corrections: {remaining:?}\n{}",
        problems.join("\n")
    );
}
