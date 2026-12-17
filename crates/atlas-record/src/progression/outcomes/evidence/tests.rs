use super::*;
use crate::progression::tests::record;
use atlas_domain::SkillGroup;
use serde_json::{Value, json};

fn source(path: &str) -> Value {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    let file = root.join(format!("packs/pf2e/{path}.json"));
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

fn is_lore(row: &ProficiencyOutcome) -> bool {
    matches!(
        row.subject,
        ProficiencySubject::SkillGroup {
            group: SkillGroup::AnyLore
        }
    )
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_named_lore_and_conditional_choices() {
    let mut support = ProficiencySupport::default();
    let additional = record("feats-srd", source("feats/skill/level-1/additional-lore"));
    support.observe(&additional);
    for (name, dir, lore) in [
        ("lion-blade", "", "Espionage Lore"),
        ("draconic-acolyte", "", "Dragon Lore"),
        ("eagle-knight", "", "Politics Lore"),
        ("golden-legionnaire", "level-4/", "Warfare Lore"),
        ("twilight-talon", "level-4/", "Espionage Lore"),
        ("ulfen-guard", "", "Warfare Lore"),
        ("war-mage", "", "Warfare Lore"),
        ("wylderheart", "", "Demon Lore"),
        ("gladiator", "", "Gladiatorial Lore"),
    ] {
        let doc = source(&format!("feats/archetype/{name}/{dir}{name}-dedication"));
        let owner = record("feats-srd", doc);
        assert_eq!(ProficiencySupport::dependencies(&owner), [additional.key()]);
        let evidence = support.interpret(&owner);
        let partial = proficiency_evidence(&owner);
        assert!(
            !partial
                .bindings()
                .iter()
                .any(|r| matches!(&r.subject,ProficiencySubject::Lore{name} if name==lore))
        );
        assert!(
            partial
                .bindings()
                .iter()
                .any(|r| is_lore(r) && r.lifetime.supports_permanent_training())
        );
        let subject = ProficiencySubject::Lore { name: lore.into() };
        assert_eq!(
            evidence
                .bindings()
                .iter()
                .filter(|r| r.subject == subject && r.rank == Trained)
                .count(),
            1,
            "{name}"
        );
        let bound = evidence.bindings();
        let choices = bound
            .iter()
            .filter(|r| is_lore(r) && r.lifetime.supports_permanent_training())
            .collect::<Vec<_>>();
        assert_eq!(choices.len(), 1, "{name}");
        assert_eq!(
            choices[0].eligibility,
            Some(OutcomeCondition::PriorRank {
                subject,
                comparison: GrantComparison::AtLeast,
                rank: ProficiencyState::Ranked(Trained)
            })
        );

        let grants = evidence.grants;
        let _ = evidence.diagnostics;
        assert!(grants.iter().any(|g| {
            g.picks == 1
                && g.effects
                    .iter()
                    .any(|e| is_lore(&e.effect) && e.effect.lifetime.supports_permanent_training())
        }));
    }
    let mut doc = source("feats/archetype/hellbreaker/level-2/hellbreaker-dedication");
    let rows = proficiency_outcomes(&record("feats-srd", doc.clone()));
    let other = rows.iter().filter(|r| is_lore(r)).collect::<Vec<_>>();
    assert_eq!(other.len(), 1);
    let Some(OutcomeCondition::Any(guards)) = &other[0].eligibility else {
        panic!()
    };
    assert_eq!(guards.len(), 2);
    for name in ["Devil Lore", "Hellknight Lore"] {
        let subject = ProficiencySubject::Lore { name: name.into() };
        assert_eq!(
            rows.iter()
                .filter(|r| r.subject == subject)
                .map(|r| r.rank)
                .collect::<Vec<_>>(),
            [Trained, Expert, Master, Legendary]
        );
        assert!(guards.contains(&OutcomeCondition::PriorRank {
            subject,
            comparison: GrantComparison::AtLeast,
            rank: ProficiencyState::Ranked(Trained)
        }));
    }
    doc["system"]["rules"][0]["predicate"] = json!(["class:rogue"]);
    let rows = proficiency_outcomes(&record("feats-srd", doc));
    assert!(!rows.iter().any(is_lore));
    assert_eq!(rows.len(), 8);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_catalog_verifies_every_owner_and_dependency() {
    use std::collections::BTreeMap;
    let mut sources = BTreeMap::new();
    let mut support = ProficiencySupport::default();
    for path in [
        "feats/archetype/golden-league-xun/golden-league-xun-dedication",
        "feats/ancestry/versatile-heritages/talos/gildedsoul",
        "feats/ancestry/lizardfolk/level-1/lizardfolk-lore",
        "feats/archetype/rogue/rogue-dedication",
        "feats/ancestry/shared-ancestry-feats/level-1/elemental-lore",
        "feats/ancestry/dwarf/level-1/dongun-education",
        "feats/archetype/trick-driver/trick-driver-dedication",
        "feats/archetype/undead-slayer/undead-slayer-dedication",
        "feats/class/commander/level-8/officers-education",
        "actions/skill/decipher-writing",
        "class-features/paragon-benefit-tome",
        "class-features/implement-adept",
        "class-features/implement-paragon",
        "class-features/thaumaturge/adept-benefit-tome",
        "class-features/thaumaturge/initiate-benefit-tome",
        "feats/skill/level-1/additional-lore",
        "feats/ancestry/automaton/level-1/automaton-lore",
        "feats/archetype/game-hunter/game-hunter-dedication",
        "feats/archetype/gladiator/gladiator-dedication",
        "feats/ancestry/shared-ancestry-feats/level-9/fey-ascension",
        "feats/archetype/rose-warden/level-2/rose-warden-dedication",
        "feats/ancestry/versatile-heritages/naari/molten-wit",
        "feats/ancestry/elf/level-1/ancestral-longevity",
        "feats/ancestry/skeleton/level-5/past-life",
        "feats/ancestry/ghoran/level-9/endless-memories",
        "feats/archetype/shared-archetype-feats/level-8/skill-mastery",
        "feats/archetype/loremaster/loremaster-dedication",
        "feats/ancestry/ghoran/level-1/ancient-memories",
        "feats/archetype/bounty-hunter/bounty-hunter-dedication",
        "feats/ancestry/elf/level-9/expert-longevity",
    ] {
        let pack = match path.split_once('/').unwrap().0 {
            "class-features" => "classfeatures",
            "actions" => "actionspf2e",
            _ => "feats-srd",
        };
        let record = record(pack, source(path));
        support.observe(&record);
        assert!(sources.insert(record.key().clone(), record).is_none());
    }
    for (key, review) in CATALOG.as_ref().unwrap().iter() {
        let record = &sources[key];
        let evidence = support.interpret(record);
        assert!(
            sentence(support::description(record).unwrap(), &review.clause).is_some(),
            "{key}"
        );
        assert!(
            !evidence
                .diagnostics
                .iter()
                .any(|d| d.reason == MissingWitness),
            "{key}: {:?}",
            evidence.diagnostics
        );
        let dependencies = ProficiencySupport::dependencies(record);
        for &dependency in &dependencies {
            assert!(sources.contains_key(dependency));
        }
        match &review.rule {
            Rule::GuardedSkill { effects, .. } => {
                for e in effects {
                    let field = format!("/system/rules/{}", e.effect);
                    let bound = evidence.bindings();
                    let rows = bound
                        .iter()
                        .filter(|r| r.field == field)
                        .collect::<Vec<_>>();
                    assert_eq!(
                        rows.len(),
                        if e.conflict {
                            0
                        } else if e.expert_if_trained {
                            2
                        } else {
                            1
                        },
                        "{key}"
                    );
                    assert_eq!(
                        evidence
                            .diagnostics
                            .iter()
                            .any(|d| d.field == field && d.reason == Conflict),
                        e.conflict
                    );
                }
            }
            Rule::DailyPicks { .. } => {
                assert_eq!(dependencies.len(), 4);

                let grants = evidence.grants;
                let diagnostics = evidence.diagnostics;
                assert_eq!(grants.len(), 1, "{diagnostics:?}");
                assert_eq!(grants[0].picks, 2);
                assert_eq!(grants[0].effects.len(), 8);
                for branch in &grants[0].effects {
                    let stage = branch.effect.stage.as_ref().unwrap();
                    assert_eq!(stage.feature.is_some(), branch.effect.rank >= Master);
                    assert_eq!(stage.selector.is_some(), branch.effect.rank >= Master);
                    assert_eq!(branch.members.len(), STANDARD_SKILLS.len());
                }
            }
            Rule::DailyParent { .. } => {
                assert_eq!(evidence.bindings().len(), 16);
                assert_eq!(dependencies.len(), 1);
                assert!(evidence.bindings().iter().all(|r| matches!(
                    r.lifetime,
                    atlas_domain::GrantLifetime::Temporary {
                        trigger: atlas_domain::OutcomeTrigger::DailyPreparations,
                        ..
                    }
                )));
            }
            Rule::ActionSkills { .. } => assert_eq!(evidence.bindings().len(), 2),
            Rule::SkillChoice {
                skills,
                picks,
                rank,
                ..
            } => {
                let g = evidence
                    .grants
                    .iter()
                    .find(|g| {
                        g.effects
                            .iter()
                            .any(|b| b.effect.written.as_ref() == Some(&review.clause))
                    })
                    .unwrap();
                assert_eq!(g.picks, *picks);
                assert_eq!(
                    g.effects
                        .iter()
                        .filter(|b| b.effect.rank == *rank && b.members.is_empty())
                        .count(),
                    skills.len() * usize::from(*picks)
                );
                assert!(
                    g.effects
                        .iter()
                        .filter(|b| !b.members.is_empty())
                        .all(|b| b.members.iter().all(|m| !skills.contains(&m.name)))
                );
            }
            Rule::LoreSchedule { .. }
            | Rule::TrainingPicks { .. }
            | Rule::ConditionalPicks { .. } => assert!(!evidence.grants.is_empty()),
            Rule::ExactIncreases { .. } => assert_eq!(evidence.bindings().len(), 32),
            Rule::OtherSkill { .. } => {
                assert_eq!(evidence.bindings().len(), 16);

                let grants = evidence.grants;
                let diagnostics = evidence.diagnostics;
                assert_eq!(grants.len(), 1, "{diagnostics:?}");
                let grant = &grants[0];
                assert_eq!(grant.picks, 1);
                assert_eq!(grant.effects.len(), 3);
                let open = grant
                    .effects
                    .iter()
                    .find(|e| e.effect.selection == OutcomeSelection::Open)
                    .unwrap();
                assert_eq!(open.members.len(), 14);
                assert!(
                    open.members
                        .iter()
                        .all(|s| !matches!(s.name.as_str(), "Deception" | "Diplomacy"))
                );
                assert_eq!(
                    open.effect.availability,
                    Some(OutcomeCondition::All(vec![
                        trained("Deception"),
                        trained("Diplomacy")
                    ]))
                );
            }
            Rule::UntrainedChoice { .. } => assert_eq!(evidence.bindings().len(), 15),
            Rule::TrainedOrExpert { .. } => assert_eq!(evidence.bindings().len(), 3),
            Rule::NamedLore { .. } => assert_eq!(evidence.bindings().len(), 2),
            Rule::LoreIncreases { .. } => assert_eq!(evidence.bindings().len(), 4),
        }
    }
}

#[test]
fn malformed_reviews_do_not_create_or_retarget_grants() {
    for (key, review) in CATALOG.as_ref().unwrap().iter() {
        assert!(review.valid(key));
        let mut doc = serde_json::to_value(review).unwrap();
        match &review.rule {
            Rule::GuardedSkill { .. } => {
                let mut duplicate = doc["rule"]["effects"][0].clone();
                duplicate["guard"] = json!("different-guard");
                doc["rule"]["effects"]
                    .as_array_mut()
                    .unwrap()
                    .push(duplicate);
            }
            Rule::DailyPicks { .. } => {
                doc["rule"]["gates"][0]["feature"]["record"] = json!(key);
            }
            Rule::DailyParent { .. } => doc["rule"]["parent"] = json!(key),
            Rule::ActionSkills { .. } => doc["rule"]["group"] = json!("any_skill"),
            Rule::OtherSkill { .. } => doc["rule"]["skills"][0] = json!("Unknown"),
            Rule::TrainedOrExpert { .. } => doc["rule"]["alternatives"][0] = json!("Stealth"),
            Rule::ExactIncreases { .. } => doc["rule"]["effects"] = json!([1, 1]),
            _ => doc["clause"] = json!(""),
        }
        let changed: Review = serde_json::from_value(doc).unwrap();
        assert!(!changed.valid(key), "{key}");
    }
}
