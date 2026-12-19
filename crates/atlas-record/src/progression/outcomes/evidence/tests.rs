use super::*;
use crate::progression::tests::{GrantFixture, record};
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
    let mut support = GrantFixture::default();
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
        assert!(grants.iter().flat_map(|g| &g.alternatives).any(|g| {
            g.picks == 1
                && g.effects
                    .iter()
                    .any(|e| is_lore(&e.effect) && e.effect.lifetime.supports_permanent_training())
        }));
    }
    let mut doc = source("feats/archetype/hellbreaker/level-2/hellbreaker-dedication");
    let rows = support
        .interpret(&record("feats-srd", doc.clone()))
        .bindings();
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
    for field in [3, 4] {
        let mut partial = doc.clone();
        partial["system"]["rules"]
            .as_array_mut()
            .unwrap()
            .remove(field);
        let rows = support.interpret(&record("feats-srd", partial)).bindings();
        assert_eq!(rows.iter().filter(|r| is_lore(r)).count(), 1);
        assert_eq!(
            rows.iter()
                .filter(|r| r.change == atlas_domain::ProficiencyChange::IncreaseOne)
                .count(),
            6
        );
    }
    doc["system"]["rules"][0]["predicate"] = json!(["class:rogue"]);
    let rows = proficiency_evidence(&record("feats-srd", doc)).bindings();
    assert!(!rows.iter().any(is_lore));
    assert!(
        !rows
            .iter()
            .any(|r| matches!(r.subject, ProficiencySubject::Lore { .. }))
    );

    let mut cat = source("feats/ancestry/catfolk/level-1/catfolk-lore");
    for (field, value) in [
        ("predicate", json!(["class:rogue"])),
        ("reevaluateOnUpdate", json!(true)),
        ("alterations", json!([])),
    ] {
        let mut changed = cat.clone();
        changed["system"]["rules"][2][field] = value;
        let rules = changed["system"]["rules"].as_array_mut().unwrap();
        let mut other = rules[3].clone();
        other["path"] = json!("system.skills.sailing-lore");
        rules.push(other);
        let owner = record("feats-srd", changed);
        for current in [&support, &GrantFixture::default()] {
            let rows = current.interpret(&owner).bindings();
            let lore = rows
                .iter()
                .filter_map(|r| match &r.subject {
                    ProficiencySubject::Lore { name } => Some(name.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(lore, ["Sailing Lore"; 4], "{field}");
        }
    }
    let rules = cat["system"]["rules"].as_array_mut().unwrap();
    rules.push(rules[2].clone());
    let dup = support.interpret(&record("feats-srd", cat));
    assert!(
        !dup.bindings()
            .iter()
            .any(|r| matches!(r.subject, ProficiencySubject::Lore { .. }))
    );
    assert!(
        dup.bindings()
            .iter()
            .any(|r| matches!(r.subject, ProficiencySubject::Skill { .. }))
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_catalog_verifies_every_owner_and_dependency() {
    use std::collections::BTreeMap;
    let mut sources = BTreeMap::new();
    let mut support = GrantFixture::default();
    for path in [
        "class-features/avenger",
        "feats/class/cleric/level-2/warpriests-armor",
        "feats/class/barbarian/level-8/invulnerable-rager",
        "feats/archetype/stalwart-defender/mountain-skin",
        "feats/archetype/hellknight-signifer/signifer-armor-expertise",
        "feats/archetype/prophet-of-kalistrade/prophet-of-kalistrade-dedication",
        "feats/archetype/captain/level-2/captain-dedication",
        "feats/archetype/vehicle-mechanic/vehicle-mechanic-dedication",
        "feats/miscellaneous/aftermath/devils-eye",
        "feats/archetype/wild-hunter/level-8/wild-hunter-dedication",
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
        "feats/ancestry/dwarf/level-1/clan-lore",
        "class-features/second-path-to-perfection",
        "class-features/third-path-to-perfection",
        "class-features/paragon-benefit-tome",
        "class-features/implement-adept",
        "class-features/implement-paragon",
        "class-features/thaumaturge/adept-benefit-tome",
        "class-features/thaumaturge/initiate-benefit-tome",
        "feats/skill/level-1/additional-lore",
        "feats/ancestry/versatile-heritages/changeling/changeling-lore",
        "backgrounds/gladiator",
        "backgrounds/ruby-phoenix-enthusiast",
        "feats/ancestry/automaton/level-1/automaton-lore",
        "feats/archetype/game-hunter/game-hunter-dedication",
        "feats/archetype/gladiator/gladiator-dedication",
        "feats/ancestry/shared-ancestry-feats/level-9/fey-ascension",
        "feats/class/investigator/level-1/flexible-studies",
        "feats/ancestry/leshy/level-1/ageless-spirit",
        "feats/ancestry/versatile-heritages/naari/molten-wit",
        "feats/ancestry/elf/level-1/ancestral-longevity",
        "feats/archetype/sentinel/sentinel-dedication",
        "feats/archetype/hellknight/level-4/armigers-protection",
        "equipment/hellknight-breastplate",
        "equipment/hellknight-half-plate",
        "equipment/hellknight-plate",
        "feats/ancestry/skeleton/level-5/past-life",
        "feats/ancestry/ghoran/level-9/endless-memories",
        "feats/archetype/shared-archetype-feats/level-8/skill-mastery",
        "feats/archetype/loremaster/loremaster-dedication",
        "feats/ancestry/ghoran/level-1/ancient-memories",
        "feats/archetype/bounty-hunter/bounty-hunter-dedication",
        "feats/ancestry/elf/level-9/expert-longevity",
        "heritages/shisk/lorekeeper-shisk",
    ] {
        let pack = match path.split_once('/').unwrap().0 {
            "equipment" => "equipment-srd",
            "class-features" => "classfeatures",
            "actions" => "actionspf2e",
            "backgrounds" => "backgrounds",
            "heritages" => "heritages",
            _ => "feats-srd",
        };
        let record = record(pack, source(path));
        support.observe(&record);
        assert!(sources.insert(record.key().clone(), record).is_none());
    }
    for (key, entry) in CATALOG.as_ref().unwrap().iter() {
        let Some(review) = &entry.review else {
            continue;
        };
        let record = sources
            .get(key)
            .unwrap_or_else(|| panic!("missing evidence fixture for {key}"));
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
            Rule::ArmorRanks { targets, .. } => {
                let rows = evidence.bindings();
                for target in targets {
                    assert!(
                        rows.iter()
                            .any(|r| r.written.as_ref() == Some(&review.clause)
                                && r.subject
                                    == (ProficiencySubject::ClassCategory {
                                        category: target.category
                                    })),
                        "{key}"
                    );
                }
            }
            Rule::ArmorTraining {
                base, additional, ..
            } => {
                assert!(
                    evidence.diagnostics.is_empty(),
                    "{key}: {:?}",
                    evidence.diagnostics
                );
                let [grant] = evidence.grants.as_slice() else {
                    panic!("expected one armor award")
                };
                assert_eq!(dependencies.len(), grant.equipment.len());
                assert_eq!(
                    grant.branches().count(),
                    4 * (base.len() + additional.len() - grant.equipment.len())
                );
            }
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
                assert_eq!(grants[0].alternatives[0].picks, 2);
                assert_eq!(grants[0].alternatives[0].effects.len(), 8);
                for branch in &grants[0].alternatives[0].effects {
                    let stage = branch.effect.stage.as_ref().unwrap();
                    assert_eq!(stage.feature.is_some(), branch.effect.rank >= Master);
                    assert_eq!(stage.selector.is_some(), branch.effect.rank >= Master);
                    assert_eq!(branch.effect.members.len(), STANDARD_SKILLS.len());
                }
            }
            Rule::DailyChoice { parent, .. } => {
                assert_eq!(evidence.bindings().len(), 16);
                assert_eq!(dependencies.len(), usize::from(parent.is_some()));
                assert!(evidence.bindings().iter().all(|r| matches!(
                    r.lifetime,
                    atlas_domain::GrantLifetime::Temporary {
                        trigger: atlas_domain::OutcomeTrigger::DailyPreparations,
                        ..
                    }
                )));
            }
            Rule::ActionSkills { .. } => assert_eq!(evidence.bindings().len(), 2),
            Rule::MiskeyedOption { flag, field, .. } => {
                let grants = &evidence.grants;
                let choice = grants
                    .iter()
                    .find(|g| g.alternatives.len() == 2)
                    .expect("missing corrected choice");
                let index = choice.alternatives[0].effects[0].effect.producer.unwrap();
                let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
                    panic!("expected item")
                };
                let rules = class_choices::rules(item).unwrap();
                let Some(RuleSource::ChoiceSet(prompt)) = rules.get(index) else {
                    panic!("missing prompt")
                };
                assert_eq!(prompt.flag.as_value(), Some(flag));
                let Some(Choices::Array(entries)) = prompt.choices.as_value() else {
                    panic!("missing options")
                };
                assert!(
                    entries
                        .iter()
                        .any(|e| matches!(e.value, SourcePresence::Missing)
                            && member(&e.additional_fields, field).is_some()),
                    "stale correction for {key}"
                );
            }
            Rule::CorrectedChoice { skills, conflict } => {
                let field = format!("/system/rules/{conflict}");
                assert!(
                    evidence
                        .diagnostics
                        .iter()
                        .any(|d| d.field == field && d.reason == ProficiencyIssue::Conflict),
                    "stale correction for {key} at {field}"
                );
                let g = evidence
                    .grants
                    .iter()
                    .find(|g| g.alternatives.len() == 2)
                    .unwrap();
                assert_eq!(g.alternatives[0].effects.len(), skills.len() + 1);
            }
            Rule::PriorSelection {
                providers,
                exclude,
                flag,
                token,
            } => {
                let expected = format!("{token}:{{item|flags.system.rulesSelections.{flag}}}");
                let witnesses = ["path-to-perfection", "second-path-to-perfection"]
                    .map(|name| source(&format!("class-features/{name}")));
                assert_eq!(providers.len(), if *exclude { 1 } else { 2 });
                for (provider, doc) in providers.iter().zip(witnesses) {
                    assert_eq!(
                        provider.to_string(),
                        format!("classfeatures:{}", doc["_id"].as_str().unwrap())
                    );
                    let rules = doc["system"]["rules"].as_array().unwrap();
                    assert!(
                        rules
                            .iter()
                            .any(|r| r["key"] == "ChoiceSet" && r["flag"] == flag.as_str())
                    );
                    assert!(
                        rules
                            .iter()
                            .any(|r| r["key"] == "RollOption" && r["option"] == expected)
                    );
                }
                let bindings = evidence.bindings();
                assert_eq!(bindings.len(), 3);
                for b in bindings {
                    let mut guard = b.eligibility.as_ref().unwrap();
                    assert_eq!(matches!(guard, OutcomeCondition::Not(_)), *exclude);
                    if let OutcomeCondition::Not(child) = guard {
                        guard = child;
                    }
                    assert!(
                        matches!(guard,OutcomeCondition::PriorSelection {providers:keys,..} if *keys==providers.iter().map(ToString::to_string).collect::<Vec<_>>())
                    );
                }
            }
            Rule::ExactIncreases { .. } => assert_eq!(evidence.bindings().len(), 32),
            Rule::UntrainedChoice { .. } => {
                assert_eq!(evidence.bindings().len(), 15);
                assert!(
                    evidence
                        .diagnostics
                        .iter()
                        .any(|d| d.field == "/system/rules/1/choices/7/predicate"
                            && d.reason == ProficiencyIssue::Conflict)
                );
                let choices = &evidence.grants[0].alternatives[0].effects[0].effect.members;
                assert_eq!(choices[7].option, Some(8));
                assert_eq!(choices[7].name, "Nature");
            }
            Rule::NamedLore {
                name,
                replaces: Some(replaces),
            } => {
                let rows = evidence.bindings();
                let corrected = rows.iter().filter(|r| matches!(&r.subject, ProficiencySubject::Lore { name: actual } if actual == name)).collect::<Vec<_>>();
                assert_eq!(
                    corrected.len(),
                    if key.pack().as_str() == "backgrounds" {
                        1
                    } else {
                        4
                    },
                    "{key}"
                );
                assert!(
                    corrected
                        .iter()
                        .all(|r| r.written.as_ref() == Some(&review.clause)),
                    "{key}"
                );
                assert!(!rows.iter().any(|r| matches!(&r.subject, ProficiencySubject::Lore { name } if name == replaces)), "{key}");
            }
            Rule::NamedLore { name, .. } => assert_eq!(
                evidence
                    .bindings()
                    .iter()
                    .filter(|p| matches!(&p.subject, ProficiencySubject::Lore{name:n} if n==name))
                    .count(),
                4
            ),
            Rule::LoreIncreases { .. } => assert_eq!(evidence.bindings().len(), 4),
        }
    }
}

#[test]
fn malformed_reviews_do_not_create_or_retarget_grants() {
    for (key, entry) in CATALOG.as_ref().unwrap().iter() {
        if let Some(training) = &entry.training {
            assert!(training.valid());
        }
        let Some(review) = &entry.review else {
            continue;
        };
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
            Rule::DailyChoice { .. } => doc["rule"]["option"] = json!(""),
            Rule::ActionSkills { .. } => doc["rule"]["group"] = json!("any_skill"),
            Rule::ExactIncreases { .. } => doc["rule"]["flags"] = json!(["same", "same"]),
            _ => doc["clause"] = json!(""),
        }
        let changed: Review = serde_json::from_value(doc).unwrap();
        assert!(!changed.valid(key), "{key}");
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn an_omitted_prior_selection_test_cannot_make_an_option_unrestricted() {
    for path in ["second-path-to-perfection", "third-path-to-perfection"] {
        let mut doc = source(&format!("class-features/{path}"));
        doc["system"]["rules"][0]["choices"][0]
            .as_object_mut()
            .unwrap()
            .remove("predicate")
            .unwrap();
        let evidence = proficiency_evidence(&record("classfeatures", doc));
        assert!(evidence.bindings().is_empty());
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn independent_training_preserves_the_written_prior_rank_choice() {
    let mut doc = source("feats/archetype/rose-warden/level-2/rose-warden-dedication");
    doc["system"]["rules"] = json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":1}]);
    let evidence = proficiency_evidence(&record("feats-srd", doc));
    assert_eq!(evidence.bindings().len(), 4);
    assert_eq!(
        evidence
            .bindings()
            .iter()
            .filter(|r| r.rank == Expert && r.eligibility.is_some())
            .count(),
        2
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_armor_schedules() {
    use OutcomeCondition as Condition;
    use atlas_domain::ClassProficiency::{Heavy, Light, Medium, Unarmored};
    use atlas_domain::ProficiencyState;
    let subject = |category| ProficiencySubject::ClassCategory { category };
    for (source_path, index, target, ranks, bases, class, independent) in [
        (
            "class-features/avenger",
            7,
            Medium,
            &[Trained, Expert, Master][..],
            &[Light][..],
            None,
            false,
        ),
        (
            "feats/class/cleric/level-2/warpriests-armor",
            0,
            Heavy,
            &[Trained, Expert, Master, Legendary],
            &[Medium],
            None,
            false,
        ),
        (
            "feats/class/barbarian/level-8/invulnerable-rager",
            0,
            Heavy,
            &[Expert, Master],
            &[Medium],
            Some("barbarian"),
            true,
        ),
        (
            "feats/archetype/stalwart-defender/mountain-skin",
            1,
            Heavy,
            &[Expert, Master, Legendary],
            &[Light, Medium],
            None,
            true,
        ),
        (
            "feats/archetype/hellknight-signifer/signifer-armor-expertise",
            0,
            Medium,
            &[Expert],
            &[Light, Heavy, Unarmored],
            None,
            false,
        ),
    ] {
        let pack = if source_path.starts_with("class-") {
            "classfeatures"
        } else {
            "feats-srd"
        };
        let doc = source(source_path);
        let check = |doc: &Value| {
            let evidence = proficiency_evidence(&record(pack, doc.clone()));
            let rows = evidence
                .bindings()
                .into_iter()
                .filter(|r| r.subject == subject(target))
                .collect::<Vec<_>>();
            (
                rows,
                evidence
                    .diagnostics
                    .iter()
                    .any(|d| d.reason == MissingWitness),
            )
        };
        let (rows, missing) = check(&doc);
        assert!(!missing, "{source_path}");
        assert_eq!(
            rows.len(),
            ranks.len() + usize::from(independent),
            "{source_path}"
        );
        for (row, &rank) in rows.iter().zip(ranks) {
            assert_eq!(row.rank, rank);
            assert_eq!(row.field, format!("/system/rules/{index}"));
            if source_path == "class-features/avenger" {
                let expected = if rank == Trained {
                    "You're trained in your deity's divine skill and medium armor"
                } else {
                    "When you gain light armor expertise"
                };
                assert!(
                    row.written.as_deref().unwrap().starts_with(expected),
                    "{rank:?}"
                );
            }

            assert!(row.level.is_none());
            if rank == Trained {
                assert_eq!(row.activation, None);
                continue;
            }
            let triggers = bases
                .iter()
                .map(|&category| {
                    if ranks == [Expert] {
                        Condition::PriorRank {
                            subject: subject(category),
                            comparison: GrantComparison::AtLeast,
                            rank: ProficiencyState::Ranked(rank),
                        }
                    } else {
                        Condition::ClassFeatureRank {
                            class: class.map(str::to_owned),
                            subject: subject(category),
                            rank,
                        }
                    }
                })
                .collect::<Vec<_>>();
            let expected = if triggers.len() == 1 {
                triggers[0].clone()
            } else {
                Condition::Any(triggers)
            };
            assert_eq!(row.activation.as_ref(), Some(&expected));
            assert_eq!(row.selection, OutcomeSelection::Automatic);
        }
        if independent {
            assert_eq!(rows.last().unwrap().rank, Trained);
            let mut stale = doc.clone();
            stale["system"]["subfeatures"]["proficiencies"]["heavy"]["rank"] = json!(2);
            let (remaining, missing) = check(&stale);
            assert!(
                missing
                    && remaining.len() == 1
                    && remaining[0].field.starts_with("/system/subfeatures/")
            );
        }
        let mut moved = doc.clone();
        moved["system"]["rules"].as_array_mut().unwrap().insert(
            0,
            json!({"key":"RollOption","domain":"all","option":"other"}),
        );
        let (shifted, missing) = check(&moved);
        assert!(!missing);
        assert_eq!(shifted.len(), rows.len());
        for (old, new) in rows.iter().zip(&shifted).take(ranks.len()) {
            assert_eq!(new.field, format!("/system/rules/{}", index + 1));
            assert_eq!(new.rank, old.rank);
            assert_eq!(new.activation, old.activation);
        }
        let mut duplicate = doc.clone();
        duplicate["system"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(doc["system"]["rules"][index].clone());
        let mut rewritten = doc.clone();
        rewritten["system"]["description"]["value"] = json!("Changed");
        let mut predicate = doc.clone();
        predicate["system"]["rules"][index]["predicate"] = json!([]);
        let mut value = doc.clone();
        value["system"]["rules"][index]["value"] = json!(4);
        let mut removed = doc;
        removed["system"]["rules"]
            .as_array_mut()
            .unwrap()
            .remove(index);
        for stale in [duplicate, rewritten, predicate, value, removed] {
            let (remaining, missing) = check(&stale);
            assert!(missing, "{source_path}");
            assert_eq!(remaining.len(), usize::from(independent), "{source_path}");
        }
    }
    let ruffian = record("classfeatures", source("class-features/ruffian"));
    let rows = proficiency_evidence(&ruffian).bindings();
    let medium = rows
        .iter()
        .filter(|r| r.subject == subject(Medium))
        .collect::<Vec<_>>();
    assert_eq!(medium.len(), 3);
    assert_eq!(medium.iter().filter(|r| r.activation.is_some()).count(), 2);
    assert!(medium.iter().all(|r| r.written.is_none()));
}
