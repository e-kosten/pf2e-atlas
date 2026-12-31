use super::*;
use crate::progression::tests::record;
use atlas_domain::GuardTest;
use atlas_domain::{Expiration, OutcomeTrigger, ProficiencyRank::*, ProhibitedUse};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn temporary_grant() -> Value {
    json!({
        "reason": "A test source with a limited choice.",
        "field": "/system/description/value", "clause": "Choose a skill.",
        "digest": "0".repeat(64), "restrictions": [],
        "effect": {
            "kind":"temporary", "key":"study", "trigger":"event",
            "expires":{"kind":"minutes","minutes":1},
            "target":{"kind":"one_skill","eligible":["Arcana","Nature"]},
            "ranks":{"kind":"floors","branches":[
                {"rank":"trained","prior":{"comparison":"exact","rank":0}},
                {"rank":"expert","prior":{"comparison":"exact","rank":1}}
            ]}
        }
    })
}

#[test]
fn symbolic_choices_require_reviewed_arity() {
    for (picks, distinct, expected) in [
        (vec!["A"], false, true),
        (vec!["A", "B"], true, true),
        (vec!["A", "B"], false, false),
        (vec!["A", "B", "C"], true, false),
        (vec!["A"], true, false),
        (vec!["A", "A"], true, false),
        (vec![" "], false, false),
    ] {
        let mut fixture = temporary_grant();
        fixture["effect"]["target"] = json!({
            "kind": "restricted_lore", "picks": picks, "distinct": distinct,
        });
        let review: Review = serde_json::from_value(fixture).unwrap();
        assert_eq!(review.valid(), expected, "{picks:?}, distinct={distinct}");
    }
}

#[test]
fn grants_are_bounded_and_ambiguous_shapes_are_rejected() {
    let fixture = temporary_grant();
    let valid = |v| serde_json::from_value::<Review>(v).is_ok_and(|r| r.valid());
    assert!(valid(fixture.clone()));
    for (path, replacement) in [
        ("/field", json!("/system/unknown")),
        ("/reason", json!("")),
        ("/effect/target/eligible", json!([])),
        ("/effect/target/eligible/1", json!("Arcana")),
        ("/effect/target/eligible/1", json!("Unknown Skill")),
        ("/effect/expires/minutes", json!(0)),
        ("/effect/ranks/branches/1/prior/rank", json!(0)),
        ("/effect/ranks/branches/1/prior/rank", json!(5)),
        ("/effect/ranks/branches/1/rank", json!("trained")),
        ("/effect/trigger", json!("level")),
    ] {
        let mut invalid = fixture.clone();
        *invalid.pointer_mut(path).unwrap() = replacement;
        assert!(!valid(invalid), "{path}");
    }
    for review in GRANTS.as_ref().unwrap().values() {
        assert!(review.valid());
    }
}

fn pin(path: &str) -> Value {
    let root = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn every_review_is_bound_to_an_admitted_source_and_fails_closed_on_drift() {
    let mut seen = BTreeSet::new();
    for (path, expected) in [
        ("backgrounds/chosen-one.json", 16),
        ("backgrounds/mystic-tutor.json", 2),
        ("backgrounds/adventure-paths/vaultlines/ley-seeker.json", 4),
        ("backgrounds/mechanical-symbiosis.json", 15),
        ("feats/ancestry/gnome/level-5/eclectic-obsession.json", 1),
        (
            "feats/ancestry/lizardfolk/level-1/consult-the-stars.json",
            12,
        ),
        ("feats/ancestry/samsaran/level-9/memory-of-skill.json", 48),
        (
            "feats/ancestry/wayang/level-1/inherit-the-dreaming-heirloom.json",
            2,
        ),
        ("feats/archetype/animist/level-2/animist-dedication.json", 3),
        ("feats/archetype/ghost/haunting-memories.json", 32),
        ("feats/archetype/loremaster/quick-study.json", 1),
        ("feats/archetype/pactbinder/pact-of-eldritch-eyes.json", 1),
        (
            "feats/archetype/twilight-talon/level-4/twilight-talon-dedication.json",
            3,
        ),
        ("feats/miscellaneous/deviant/borrowed-ability.json", 32),
        ("pathfinder-society-boons/s1-23-seasoned-diplomat.json", 4),
        (
            "pathfinder-society-boons/s1-q11-amateur-genealogist.json",
            6,
        ),
    ] {
        let pack = match path.split('/').next().unwrap() {
            "feats" => "feats-srd",
            other => other,
        };
        let doc = pin(path);
        let source = record(pack, doc.clone());
        assert!(seen.insert(source.key().clone()));
        let review = &GRANTS.as_ref().unwrap()[source.key()];
        let evidence = proficiency_evidence(&source);
        let qualified = matches!(review.effect, Effect::QualifyChoice { .. });
        let source_field = review.field.as_deref().unwrap_or("/system/rules/1");
        let is_reviewed = |row: &&atlas_domain::BoundRank| {
            if qualified {
                row.effect.field == source_field
            } else {
                !row.context.grant_key.is_empty()
                    && row.effect.lifetime.duration() == OutcomeDuration::Temporary
            }
        };
        if qualified {
            // A distinct prompt may offer exactly the same set of skills.
            let mut sibling = doc.clone();
            let rules = sibling["system"]["rules"].as_array_mut().unwrap();
            let mut prompt = rules[0].clone();
            let mut effect = rules[1].clone();
            let flag = prompt["flag"].as_str().unwrap();
            effect["path"] = json!(
                effect["path"]
                    .as_str()
                    .unwrap()
                    .replace(&format!(".{flag}}}"), ".sibling}")
            );
            prompt["flag"] = json!("sibling");
            rules.extend([prompt, effect]);
            let field = format!("/system/rules/{}", rules.len() - 1);
            let retained = proficiency_evidence(&record(pack, sibling)).bindings();
            assert!(retained.iter().any(|p| p.effect.field == field), "{path}");
            assert!(
                !retained.iter().any(|p| p.effect.field == source_field),
                "{path}"
            );
            let mut renamed = doc.clone();
            let rules = &mut renamed["system"]["rules"];
            let flag = rules[0]["flag"].as_str().unwrap().to_owned();
            rules[0]["flag"] = json!("renamed");
            rules[1]["path"] = json!(
                rules[1]["path"]
                    .as_str()
                    .unwrap()
                    .replace(&format!(".{flag}}}"), ".renamed}")
            );
            let mut moved = renamed.clone();
            moved["system"]["rules"].as_array_mut().unwrap().insert(0,json!({
                "key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":1
            }));
            let rows = proficiency_evidence(&record(pack, moved)).bindings();
            assert!(
                !rows.iter().any(|r| r.effect.field == "/system/rules/2"),
                "{path}"
            );
            assert!(
                rows.iter().any(|r| r.effect.field == "/system/rules/0"),
                "{path}"
            );
            let renamed = proficiency_evidence(&record(pack, renamed));
            assert!(
                !renamed
                    .bindings()
                    .iter()
                    .any(|r| r.effect.field == source_field),
                "{path}"
            );
            let mut shifted = doc.clone();
            shifted["system"]["rules"].as_array_mut().unwrap().insert(1,json!({
                "key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":1
            }));
            let updated = proficiency_evidence(&record(pack, shifted));
            let rows = updated.bindings();
            assert!(
                rows.iter().any(|r| r.effect.field == "/system/rules/1"
                    && r.effect.subject == named_skill("survival").unwrap()),
                "{path}"
            );
            assert!(
                !rows.iter().any(|r| r.effect.field == "/system/rules/2"),
                "{path}"
            );
        }
        let bound = evidence.bindings();
        let rows: Vec<_> = bound.iter().filter(is_reviewed).collect();
        assert_eq!(rows.len(), expected, "{path} {:?}", evidence.diagnostics);
        for row in &rows {
            assert_eq!(row.effect.written.as_ref(), Some(&review.clause));
            if !qualified {
                assert!(!row.effect.lifetime.supports_permanent_training());
            }
        }
        check_grant(doc["name"].as_str().unwrap(), &rows);

        let grants = evidence.grants;
        let diagnostics = evidence.diagnostics;
        assert!(
            diagnostics
                .iter()
                .all(|d| d.reason != ProficiencyIssue::Conflict),
            "{path}: {diagnostics:?}"
        );
        let reviewed: Vec<_> = grants
            .iter()
            .filter(|g| {
                g.rank_steps()
                    .map(|(_, b)| b)
                    .any(|b| b.effect.written.as_ref() == Some(&review.clause))
            })
            .collect();
        assert_eq!(
            reviewed.len(),
            if path.ends_with("seasoned-diplomat.json") {
                2
            } else {
                1
            },
            "{path}"
        );
        let effects = reviewed.iter().flat_map(|g| g.rank_steps().map(|(_, b)| b));
        let count = effects
            .map(|branch| {
                if matches!(
                    branch.effect.subject,
                    ProficiencySubject::RestrictedLore { .. }
                ) {
                    assert_eq!(branch.width(), 0);
                    1
                } else {
                    branch.outcomes().count()
                }
            })
            .sum::<usize>();
        assert_eq!(count, expected, "{path}");
        for drift in ["text", "rule"] {
            let mut changed = doc.clone();
            if drift == "text" {
                changed["system"]["description"]["value"] = json!(format!(
                    "{} Except on Tuesdays.",
                    doc["system"]["description"]["value"].as_str().unwrap()
                ));
            } else {
                changed["system"]["rules"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"key":"RollOption","option":"new-rule"}));
            }
            let result = proficiency_evidence(&record(pack, changed));
            assert_eq!(
                result.bindings().iter().filter(is_reviewed).count(),
                0,
                "{path}"
            );
            assert!(
                result.diagnostics.iter().any(
                    |d| d.field == source_field && d.reason == ProficiencyIssue::MissingWitness
                ),
                "{path}"
            );
        }
    }
    assert_eq!(seen.len(), GRANTS.as_ref().unwrap().len());
}

fn check_grant(name: &str, rows: &[&atlas_domain::BoundRank]) {
    use OutcomeTrigger::*;
    use ProhibitedUse::*;
    let first = rows[0];
    let ranks = || {
        rows.iter()
            .map(|row| (row.effect.rank, row.effect.level))
            .collect::<Vec<_>>()
    };
    match name {
        "Mechanical Symbiosis" => {
            assert!(
                rows.iter()
                    .all(|r| r.effect.selection == OutcomeSelection::Open
                        && r.effect.option.is_some()
                        && matches!(r.effect.decision, Some(ProficiencyDecision::GameMaster)))
            )
        }
        "Mystic Tutor" | "Ley Seeker" => assert!(rows.iter().all(|r| {
            r.effect.selection == OutcomeSelection::Named && !r.effect.restrictions.is_empty()
        })),
        "Chosen One" => assert!(
            rows.iter()
                .all(|r| !r.effect.restrictions.is_empty() && r.effect.eligibility.is_some())
        ),
        "Memory of Skill" | "S1-Q11 - Amateur Genealogist" => {
            assert!(rows.iter().all(|r| r.effect.increase_from()
                == Some(r.effect.rank.preceding())
                && r.effect.rank <= Master));
            assert!(
                rows.iter()
                    .any(|r| r.effect.increase_from() == Some(ProficiencyState::Untrained))
            );
            if name == "Memory of Skill" {
                assert_eq!(
                    first.effect.lifetime,
                    GrantLifetime::event(Expiration::Minutes { minutes: 1 })
                );
            } else {
                assert!(rows.iter().all(|r| r.effect.selection==OutcomeSelection::Named &&
                    matches!(&r.effect.subject,ProficiencySubject::Lore{name} if matches!(name.as_str(),"Genealogy Lore"|"Heraldry Lore"))));
            }
        }
        "Haunting Memories" => assert!(rows.iter().all(|r| matches!(&r.effect.lifetime,
            GrantLifetime::Temporary{permission: Some(ScopedPermission::DependentSelection{
                pool: SelectionPool::SkillFeat,minimum_rank,level_divisor:2
            }),prohibited,..} if *minimum_rank==r.effect.rank && prohibited==&[PermanentOption]))),
        "Eclectic Obsession" | "Consult the Stars" => {
            let expiry = if name == "Eclectic Obsession" {
                Expiration::Unknown
            } else {
                Expiration::NextDailyPreparations
            };
            assert!(rows.iter().all(|r| r.effect.rank==Trained && matches!(&r.effect.lifetime,
                GrantLifetime::Temporary{trigger:Event,expires,prohibited,..} if *expires==expiry && prohibited==&[SkillIncrease,PermanentOption])));
        }
        "Quick Study" => {
            assert!(matches!(
                first.effect.subject,
                ProficiencySubject::RestrictedLore { .. }
            ));
            assert_eq!(
                first.effect.lifetime,
                GrantLifetime::daily(vec![SkillIncrease, PermanentOption])
            );
        }
        "Pact of Eldritch Eyes" => {
            assert_eq!(first.effect.decision, Some(ProficiencyDecision::GameMaster));
            assert_eq!(
                first.effect.lifetime,
                GrantLifetime::event(Expiration::Unknown)
            );
        }
        "Twilight Talon Dedication" => {
            assert_eq!(ranks(), [(Trained, None), (Expert, None), (Master, None)]);
            for (row, (comparison, rank)) in rows.iter().zip([
                (GrantComparison::Below, Master),
                (GrantComparison::Exact, Master),
                (GrantComparison::Exact, Legendary),
            ]) {
                assert_eq!(
                    row.effect.eligibility,
                    Some(ActivationCondition::Test(GuardTest::PriorRank {
                        subject: ProficiencySubject::Lore {
                            name: "Espionage Lore".into()
                        },
                        comparison,
                        rank: ProficiencyState::Ranked(rank),
                    }))
                );
            }
        }
        "Inherit the Dreaming Heirloom" => {
            assert_eq!(
                (first.effect.pick(), rows[1].effect.pick()),
                (Some(1), Some(2))
            );
            assert_ne!(first.effect.subject, rows[1].effect.subject);
            assert_eq!(first.context.grant_key, rows[1].context.grant_key);
        }
        "Animist Dedication" => {
            assert_eq!(
                ranks(),
                [(Trained, None), (Expert, Some(8)), (Master, Some(16))]
            );
            assert!(rows.iter().all(|r| matches!(
                r.effect.lifetime,
                GrantLifetime::Temporary {
                    trigger: DailyPreparations,
                    expires: Expiration::WhileActive,
                    ..
                }
            ) && r.effect.selection == OutcomeSelection::Automatic
                && matches!(r.effect.subject, ProficiencySubject::RestrictedLore { .. })
                && !r.effect.restrictions.is_empty()));
        }
        "Borrowed Ability" => assert!(rows.iter().all(|r| {
            r.effect.lifetime == GrantLifetime::event(Expiration::Unknown)
                && matches!(
                    (r.effect.rank, r.effect.level, r.effect.restrictions.len()),
                    (Trained, None, 2) | (Expert, Some(12), 3)
                )
        })),
        "S1-23 - Seasoned Diplomat" => {
            assert_eq!(
                rows.iter()
                    .map(|r| &r.context.grant_key)
                    .collect::<BTreeSet<_>>()
                    .len(),
                2
            );
            assert!(rows.iter().all(|r| r.effect.rank <= Expert
                && r.effect.selection == OutcomeSelection::Automatic
                && r.effect.option.is_none()));
        }
        _ => panic!("{name}"),
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn permission_to_attempt_a_check_does_not_grant_training() {
    for path in [
        "feats/class/bard/level-8/eclectic-skill.json",
        "feats/archetype/starstone-aspirant/level-2/starstone-aspirant-dedication.json",
    ] {
        let rows = proficiency_evidence(&record("feats-srd", pin(path))).bindings();
        assert!(rows.is_empty(), "{path}: {rows:?}");
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn attunement_refers_to_a_pair_of_lore_skills_and_does_not_itself_grant_a_rank() {
    // The general feature says which gifts are lost on dispersal. It does not
    // grant the dedication's ranks, nor enumerate an exhaustive set of options.
    let attunement = record(
        "classfeatures",
        pin("class-features/apparition-attunement.json"),
    );
    let text = support::description(&attunement).unwrap();
    assert!(text.contains("you forget its apparition skills"));
    assert!(proficiency_evidence(&attunement).bindings().is_empty());
    for (path, pair) in [
        (
            "animist/lamentation-of-sinister-deals",
            "Legal Lore, Scribing Lore",
        ),
        (
            "crafter-in-the-vault",
            "Architecture Lore, Engineering Lore",
        ),
        (
            "custodian-of-groves-and-gardens",
            "Farming Lore, Herbalism Lore",
        ),
        (
            "echo-of-lost-moments",
            "Fortune-Telling Lore, Genealogy Lore",
        ),
        (
            "impostor-in-hidden-places",
            "Fortune-Telling Lore, Underworld Lore",
        ),
        ("lurker-in-devouring-dark", "Ocean Lore, Sailing Lore"),
        ("monarch-of-the-fey-courts", "Art Lore, Fey Lore"),
        ("reveler-in-lost-glee", "Circus Lore, Fortune-Telling Lore"),
        ("shepherd-of-errant-winds", "Sailing Lore, Scouting Lore"),
        (
            "speaker-in-sibilance",
            "Fortune-Telling Lore, Mountain Lore",
        ),
        ("stalker-in-darkened-boughs", "Forest Lore, Hunting Lore"),
        ("steward-of-stone-and-fire", "Mountain Lore, Volcano Lore"),
        ("vanguard-of-roaring-waters", "Mountain Lore, River Lore"),
        (
            "witness-to-ancient-battles",
            "Battlegrounds Lore, Heraldry Lore",
        ),
    ] {
        let doc = pin(&format!("class-features/{path}.json"));
        assert_eq!(
            doc["system"]["traits"]["otherTags"],
            json!(["animist-apparition"])
        );
        let source = record("classfeatures", doc);
        let text = support::description(&source).unwrap();
        assert!(
            ["Skill", "Skills"]
                .iter()
                .any(|heading| text.contains(&format!("Apparition {heading}</strong> {pair}</p>"))),
            "{path}"
        );
        assert!(proficiency_evidence(&source).bindings().is_empty());
    }
}
