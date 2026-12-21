//! Developer-only checks compare original inputs, before any correction is applied.
use super::*;
use crate::progression::tests::{GrantFixture, record};
use serde_json::Value;
use std::{collections::BTreeSet, fs};

use crate::progression::tests::visit;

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
    let rules = RuleInputs::read(owner);
    if !matches!(
        item.rules(),
        crate::source_record::SourceFieldView::Value(_)
            | crate::source_record::SourceFieldView::Missing
    ) || rules.slots.iter().any(Option::is_none)
    {
        return Err("malformed rules".into());
    }
    let ctx = Context {
        record: owner,
        item,
        rules: &rules,
    };
    let mut fields = vec![];
    for (index, r) in rules.slots.iter().enumerate() {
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
            let ProficiencySubject::Lore { name } = slot.effect.subject else {
                return Err("invalid subject".into());
            };
            fields.push((index, name));
        }
    }
    Ok(fields)
}

// Start from overlapping *raw* claims, even if either reader declines
// them. A source change that defeats recognition must not silence the audit.
fn raw_overlap(system: &Value, clause: Option<&str>) -> Result<(), String> {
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
            .split("</p>")
            .any(|p| p.matches("Additional Lore").count() > 1)
            || clause.is_none_or(|c| text.matches(c).count() != 1))
    {
        return Err("review overlapping Lore declarations and the complete written award".into());
    }
    Ok(())
}

#[test]
fn a_failed_reader_cannot_hide_a_disputed_raw_witness() {
    let mut system = serde_json::json!({"description":{"value":"You gain the Additional Lore feat for Sun Lore."},
        "rules":[{"path":"system.skills.sun-lore","value":{"label":"PF2E.SpecificLore.Sun"}}]});
    assert_eq!(
        raw_overlap(
            &system,
            Some("You gain the Additional Lore feat for Sun Lore.")
        ),
        Ok(())
    );
    system["description"]["value"] =
        Value::from("You gain the Additional Lore feat for Sun Lore while outdoors.");
    assert!(
        raw_overlap(
            &system,
            Some("You gain the Additional Lore feat for Sun Lore.")
        )
        .is_err()
    );
    system["description"]["value"] = Value::from(
        "You gain the Additional Lore feat for Sun Lore. You gain the Additional Lore feat for Rain Lore.",
    );
    assert!(
        raw_overlap(
            &system,
            Some("You gain the Additional Lore feat for Sun Lore.")
        )
        .is_err()
    );
}

#[test]
fn comparisons_are_scoped_to_each_subject_before_precedence() {
    let owner = record(
        "feats-srd",
        serde_json::json!({"_id":"4mLlHpD41101H0Iy","name":"Training","type":"feat","system":{}}),
    );
    let clause = &reviewed::CATALOG.as_ref().unwrap()[owner.key()]
        .review
        .as_ref()
        .unwrap()
        .clause;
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
        .filter_map(|(k, e)| Some((k, e.review.as_ref()?)))
        .filter(|(_, entry)| matches!(entry.rule, reviewed::evidence::Rule::NamedLore { .. }))
        .map(|(key, _)| key.clone())
        .collect::<BTreeSet<_>>();
    let mut problems = vec![];
    for (pack, dir) in [
        ("backgrounds", "backgrounds"),
        ("feats-srd", "feats"),
        ("heritages", "heritages"),
    ] {
        visit(&root.join(dir), &mut |_, doc| {
            let system = &doc["system"];
            let Some(text) = system["description"]["value"]
                .as_str()
                .filter(|s| s.contains(" Lore"))
            else {
                return;
            };
            let owner = record(pack, doc.clone());
            if let Err(reason) = raw_overlap(system, inheritance(&owner).map(|b| b.clause.as_str()))
            {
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
                if let Some(b) = inheritance(&owner).filter(|b| b.via == Source::Background) {
                    let slots = system["trainedSkills"]["lore"].as_array().unwrap();
                    assert_eq!(slots.len(), 1);
                    check(
                        &b.clause,
                        slots[0].as_str().unwrap(),
                        &b.topics[0],
                        "/system/trainedSkills/lore/0",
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
            if let Some(b) = inheritance(&owner) {
                let clause = &b.clause;
                let names = b.topics.iter().map(String::as_str).collect::<Vec<_>>();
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
                    .filter(|r| r.effect.subject == subject)
                    .map(|r| (r.effect.selection, r.effect.rank, r.effect.level))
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
    let mut support = GrantFixture::default();
    support.observe(&target);
    doc["system"]["rules"][3]["choices"][0]["value"]["lore"] = serde_json::json!("sailing-lore");

    let owner = record("feats-srd", doc.clone());
    let b = inheritance(&owner).unwrap();
    let span = &b.clause;
    assert!(raw_overlap(&doc["system"], Some(span)).is_err());
    let names = b.topics.iter().map(String::as_str).collect::<Vec<_>>();
    let fields = comparable_slots(&owner).unwrap();
    assert_eq!(
        comparable(&owner, span, &names, &fields).unwrap(),
        [(4, "Sailing Lore".into(), "Astrology Lore")]
    );
    for current in [&support, &GrantFixture::default()] {
        let evidence = current.interpret(&owner);
        assert!(
            !evidence
                .bindings()
                .iter()
                .any(|r| matches!(r.effect.subject, ProficiencySubject::Lore { .. }))
        );
        assert!(
            evidence
                .bindings()
                .iter()
                .any(|r| matches!(r.effect.subject, ProficiencySubject::Skill { .. }))
        );
    }
    doc["system"]["rules"][4]["predicate"] = serde_json::json!(["class:rogue"]);
    assert!(comparable_slots(&record("feats-srd", doc)).is_err());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_lore_providers_and_withheld_mentions() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut support = GrantFixture::default();
    let target = record(
        "feats-srd",
        serde_json::from_slice(
            &fs::read(root.join("feats/skill/level-1/additional-lore.json")).unwrap(),
        )
        .unwrap(),
    );
    support.observe(&target);
    let mut excluded = BTreeSet::from([
        "backgrounds:2nt2nsQMBXgQRlOu",
        "backgrounds:IoBhge83aYpq0pPV",
        "backgrounds:npn3oYZtmkPTtlBn",
        "feats-srd:JbE823xBNt12IAD5",
        "feats-srd:R7BO8br4BjCmpjit",
        "feats-srd:U6rhukKZTA3TLWvf",
        "feats-srd:XphnZlPp7jEqeyeo",
        "feats-srd:Z30nSkai5UmZCyKu",
        "feats-srd:e2tvXcAf6cOXkw3A",
        "feats-srd:hkMQGiTJCLVAWHy0",
        "feats-srd:l1eCHNahsBb7rUkT",
        "feats-srd:mxhGH4FVYXJwb0BC",
        "feats-srd:sKDCoxMz2yKWLGRJ",
    ]);
    let (mut providers, mut fixed, mut open, mut named, mut tracks, mut extras, mut mixed) =
        (0, 0, 0, 0, 0, 0, 0);
    for (pack, dir) in [
        ("backgrounds", "backgrounds"),
        ("feats-srd", "feats"),
        ("heritages", "heritages"),
    ] {
        visit(&root.join(dir), &mut |_, doc| {
            let lead = doc["system"]["description"]["value"]
                .as_str()
                .is_some_and(|s| s.contains("Additional Lore"));
            let owner = record(pack, doc);
            let key = owner.key();
            let declaration = binding(&owner);
            if !lead && declaration.is_none() {
                return;
            }
            let evidence = support.interpret(&owner);
            if let Some(b) = declaration {
                assert!(b.valid(key), "{key}");
                if let Some(a) = &b.alternative {
                    let expected = atlas_domain::ProficiencyDecision::LoreAlternative {
                        restriction: a.restriction.clone(),
                    };
                    assert!(
                        evidence
                            .bindings()
                            .iter()
                            .any(|r| r.effect.selection == OutcomeSelection::Named
                                && r.effect.decision.as_ref() == Some(&expected)),
                        "{key}"
                    );
                    mixed += 1;
                }
            }
            let mut found = false;
            for grant in &evidence.grants {
                if grant.key == "additional-lore:extra" {
                    extras += 1;
                }
                let Some(via) = &grant.inherited_from else {
                    continue;
                };
                assert_eq!(via, target.key(), "{key}");
                found = true;
                let effects = grant.rank_options().next().unwrap().effects;
                match effects[0].effect.selection {
                    OutcomeSelection::Fixed => fixed += 1,
                    OutcomeSelection::Open => open += 1,
                    OutcomeSelection::Named => named += 1,
                    OutcomeSelection::Automatic => panic!("{key}"),
                }
                tracks += effects.iter().filter(|e| e.effect.rank == Trained).count();
            }
            if found {
                providers += 1;
            }
            assert_eq!(
                found,
                lead && !excluded.remove(key.to_string().as_str()),
                "{key}"
            );
        });
    }
    assert!(excluded.is_empty(), "{excluded:?}");
    assert_eq!(
        (providers, fixed, open, named, tracks, extras, mixed),
        (64, 58, 7, 1, 67, 13, 12)
    );
}
