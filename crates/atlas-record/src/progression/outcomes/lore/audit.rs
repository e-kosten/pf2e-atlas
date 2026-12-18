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

/// Compare the raw subjects before applying any corrections. Pair exact
/// names first so an unrelated award cannot consume a reviewed binding.
fn comparable<'a>(
    owner: &SourceBackedRecord,
    clause: &str,
    written: &[&'a str],
    fields: &[(usize, String)],
) -> Result<Vec<(usize, String, &'a str)>, String> {
    let mut unmatched = fields.to_vec();
    let mut missing = Vec::new();
    for &name in written {
        let indices = unmatched
            .iter()
            .enumerate()
            .filter_map(|(i, (_, original))| (original == name).then_some(i))
            .collect::<Vec<_>>();
        match indices.as_slice() {
            [i] => {
                unmatched.remove(*i);
            }
            [] => missing.push(name),
            _ => return Err(format!("duplicate declaration for {name}")),
        }
    }
    let mut conflicts = Vec::new();
    for name in missing {
        if unmatched.is_empty() {
            break;
        }
        let indices = unmatched
            .iter()
            .enumerate()
            .filter_map(|(i, (_, original))| {
                (correction(owner, original, clause) == Some(name)).then_some(i)
            })
            .collect::<Vec<_>>();
        let i = match indices.as_slice() {
            [i] => *i,
            [] if unmatched.len() == 1 => 0,
            _ => return Err(format!("ambiguous declaration for {name}: {unmatched:?}")),
        };
        let (index, original) = unmatched.remove(i);
        conflicts.push((index, original, name));
    }
    Ok(conflicts)
}

fn comparable_slots(owner: &SourceBackedRecord) -> Result<Vec<(usize, String)>, String> {
    let SourceNodeView::Item(item) = SourceNodeView::from(owner.source()) else {
        return Err("missing item".into());
    };
    let raw = match item.rules() {
        crate::source_record::SourceFieldView::Missing => vec![],
        _ => class_choices::rules(item).ok_or("malformed rules")?,
    };
    let rules = raw.into_iter().map(Some).collect::<Vec<_>>();
    let ctx = Context {
        record: owner,
        item,
        rules: &rules,
    };
    let mut fields = vec![];
    for (index, r) in rules.iter().enumerate() {
        let Some(RuleSource::ActiveEffectLike(rule)) = r else {
            continue;
        };
        let Some(path) = rule
            .path
            .as_value()
            .and_then(|p| p.strip_prefix("system.skills."))
        else {
            continue;
        };
        if lore(path).is_none() && !path.ends_with(".lore}") {
            continue;
        }
        if !matches!(whole_skill(rule), Some((SCHEDULE, _)))
            || !super::super::super::subjects::supported_fields(rule)
        {
            return Err(format!("unverified schedule at {index}"));
        }
        for slot in ctx
            .slots(index, rule)
            .ok_or_else(|| format!("unresolved slot at {index}"))?
        {
            let ProficiencySubject::Lore { name } = slot.subject else {
                return Err("invalid subject".into());
            };
            fields.push((index, name));
        }
    }
    Ok(fields)
}

// Start from overlapping *raw* claims, even if either reader declines
// them. A source change that defeats recognition must not silence the audit.
fn raw_overlap(system: &Value) -> Result<(), String> {
    let Some(text) = system["description"]["value"].as_str() else {
        return Ok(());
    };
    if !text.contains("Additional Lore") {
        return Ok(());
    }
    let mut structured = false;
    for rule in system["rules"].as_array().into_iter().flatten() {
        if let Some(path) = rule["path"]
            .as_str()
            .and_then(|s| s.strip_prefix("system.skills."))
            && (path.ends_with("-lore") || path.ends_with(".lore}"))
        {
            structured = true;
            if let Some(label) = rule["value"]["label"]
                .as_str()
                .and_then(|s| s.strip_prefix("PF2E.SpecificLore."))
                && !label.eq_ignore_ascii_case(path.trim_end_matches("-lore"))
            {
                return Err(format!("label {label} disagrees with {path}"));
            }
        }
        for option in rule["choices"].as_array().into_iter().flatten() {
            let Some(slug) = option["value"]["lore"].as_str() else {
                continue;
            };
            structured = true;
            let Some(label) = option["label"]
                .as_str()
                .and_then(|s| s.strip_prefix("PF2E.SpecificLore."))
            else {
                return Err(format!("missing label for {slug}"));
            };
            if option["label"] != option["value"]["label"]
                || !format!("{label}-lore").eq_ignore_ascii_case(slug)
            {
                return Err(format!("option {label} disagrees with {slug}"));
            }
        }
    }
    if structured
        && (text
            .match_indices("Additional Lore")
            .filter(|(i, _)| {
                text[*i..]
                    .split_once(" feat for ")
                    .is_some_and(|(before, _)| !before.contains(['.', '<']))
            })
            .count()
            != 1
            || named_award(text).is_none())
    {
        return Err("review overlapping Lore declarations and the complete written award".into());
    }
    Ok(())
}

#[test]
fn a_failed_reader_cannot_hide_a_disputed_raw_witness() {
    let mut system = serde_json::json!({"description":{"value":"You gain the Additional Lore feat for Sun Lore."},
        "rules":[{"path":"system.skills.sun-lore","value":{"label":"PF2E.SpecificLore.Sun"}}]});
    assert_eq!(raw_overlap(&system), Ok(()));
    system["description"]["value"] =
        Value::from("You gain the Additional Lore feat for Sun Lore while outdoors.");
    assert!(raw_overlap(&system).is_err());
    system["description"]["value"] = Value::from(
        "You gain the Additional Lore feat for Sun Lore. You gain the Additional Lore feat for Rain Lore.",
    );
    assert!(raw_overlap(&system).is_err());
}

#[test]
fn comparisons_are_scoped_to_each_subject_before_precedence() {
    let owner = record(
        "feats-srd",
        serde_json::json!({"_id":"4mLlHpD41101H0Iy","name":"Training","type":"feat","system":{}}),
    );
    let clause = &reviewed::CATALOG.as_ref().unwrap()[owner.key()].clause;
    let check = |names: &[&str]| {
        comparable(
            &owner,
            clause,
            &["Hag Lore"],
            &names
                .iter()
                .enumerate()
                .map(|(i, s)| (i, s.to_string()))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        check(&["Sailing Lore", "Changeling Lore"]).unwrap(),
        [(1, "Changeling Lore".to_owned(), "Hag Lore")]
    );
    assert_eq!(check(&["Changeling Lore", "Sailing Lore"]).unwrap()[0].0, 0);
    assert!(check(&["Hag Lore", "Sailing Lore"]).unwrap().is_empty());
    assert!(check(&["Other Lore", "Sailing Lore"]).is_err());
    assert!(check(&["Changeling Lore", "Changeling Lore"]).is_err());
    let changed = check(&["Other Lore"]).unwrap();
    assert_eq!(correction(&owner, &changed[0].1, clause), None);
    let both = [(0, "War Lore".into()), (1, "Sun Lore".into())];
    assert!(
        comparable(&owner, clause, &["Sun Lore", "War Lore"], &both)
            .unwrap()
            .is_empty()
    );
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
            if let Err(reason) = raw_overlap(system) {
                problems.push(format!("{} {reason}", owner.key()));
            }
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
                if let Some((span, _, names)) = named_award(text)
                    && let [written] = names.as_slice()
                    && let Some(slots) = system["trainedSkills"]["lore"].as_array().and_then(|v| {
                        v.iter()
                            .map(|s| s.as_str().map(str::to_owned))
                            .collect::<Option<Vec<_>>>()
                    })
                    && let Some(i) = linked_background_slot(text, &slots)
                {
                    check(
                        span,
                        &slots[i],
                        written,
                        &format!("/system/trainedSkills/lore/{i}"),
                    );
                }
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
            if let Some((clause, _, names)) = named_award(text) {
                let fields = match comparable_slots(&owner) {
                    Ok(fields) => fields,
                    Err(reason) => {
                        problems.push(format!("{} {reason}", owner.key()));
                        return;
                    }
                };
                match comparable(&owner, clause, &names, &fields) {
                    Ok(pairs) => {
                        for (index, original, written) in pairs {
                            check(
                                clause,
                                &original,
                                written,
                                &format!("/system/rules/{index}/path"),
                            );
                        }
                    }
                    Err(error) => problems.push(format!("{} {clause}: {error}", owner.key())),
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

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn changing_a_lore_option_does_not_publish_the_wrong_schedule() {
    let pin = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
        .join("packs/pf2e/feats");
    let load =
        |path: &str| serde_json::from_slice::<Value>(&fs::read(pin.join(path)).unwrap()).unwrap();
    let mut doc = load("ancestry/lizardfolk/level-1/lizardfolk-lore.json");
    let target = record("feats-srd", load("skill/level-1/additional-lore.json"));
    let mut support = ProficiencySupport::default();
    support.observe(&target);
    doc["system"]["rules"][3]["choices"][0]["value"]["lore"] = serde_json::json!("sailing-lore");
    assert!(raw_overlap(&doc["system"]).is_err());
    let owner = record("feats-srd", doc.clone());
    let (span, _, names) = named_award(support::description(&owner).unwrap()).unwrap();
    let fields = comparable_slots(&owner).unwrap();
    assert_eq!(
        comparable(&owner, span, &names, &fields).unwrap(),
        [(4, "Sailing Lore".into(), "Astrology Lore")]
    );
    for current in [&support, &ProficiencySupport::default()] {
        let evidence = current.interpret(&owner);
        assert!(
            !evidence
                .bindings()
                .iter()
                .any(|r| matches!(r.subject, ProficiencySubject::Lore { .. }))
        );
        assert!(
            evidence
                .bindings()
                .iter()
                .any(|r| matches!(r.subject, ProficiencySubject::Skill { .. }))
        );
    }
    doc["system"]["rules"][4]["predicate"] = serde_json::json!(["class:rogue"]);
    assert!(comparable_slots(&record("feats-srd", doc)).is_err());
}
