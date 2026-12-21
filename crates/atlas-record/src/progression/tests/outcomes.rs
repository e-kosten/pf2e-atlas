use super::*;
use crate::progression::EntryTest;
use ProficiencyRank::*;
use atlas_domain::GuardTest;
use atlas_domain::{ActivationCondition, GrantComparison};

fn outcomes(rules: Value) -> Vec<atlas_domain::BoundRank> {
    proficiency_evidence(&record(
        "feats-srd",
        json!({
            "_id":"Proficiencies001","name":"Training","type":"feat","system":{"rules":rules}
        }),
    ))
    .bindings()
}

fn eligible(
    name: &str,
    comparison: GrantComparison,
    rank: Option<ProficiencyRank>,
) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::PriorRank {
        subject: atlas_domain::ProficiencySubject::Skill { name: name.into() },
        comparison,
        rank: rank.map_or(
            atlas_domain::ProficiencyState::Untrained,
            atlas_domain::ProficiencyState::Ranked,
        ),
    })
}

fn upgrade(skill: &str, value: Value) -> Value {
    json!({"key":"ActiveEffectLike","mode":"upgrade","path":format!("system.skills.{skill}.rank"),"value":value})
}

#[test]
fn captivator_and_guerrilla_preserve_entry_eligibility_independently_of_prompt_and_effect() {
    for (other, both) in [("diplomacy", false), ("thievery", true)] {
        let mut rules = vec![json!({
            "key":"ChoiceSet","rollOption":"training",
            "predicate":[{"or":[{"lte":["skill:deception:rank",1]},{"lte":[format!("skill:{other}:rank"),1]}]}],
            "choices":[]
        })];
        for skill in ["deception", other] {
            for rank in 1..=2 {
                let value = format!("{skill}-{rank}");
                let mut guards = vec![json!(format!("skill:{skill}:rank:{}", rank - 1))];
                if both && rank == 2 {
                    let remaining = if skill == other { "deception" } else { other };
                    guards.push(json!({"gte":[format!("skill:{remaining}:rank"),1]}));
                }
                rules[0]["choices"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"value":value,"predicate":guards}));
                let mut effect = upgrade(skill, json!(rank));
                effect["predicate"] = json!([format!("training:{value}")]);
                rules.push(effect);
            }
        }
        let rows = outcomes(json!(rules));
        assert_eq!(rows.len(), 4);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.effect.selection, OutcomeSelection::Named);
            assert_eq!(row.effect.producer, Some(0));
            assert_eq!(row.effect.option, Some(i));
            assert_eq!(row.effect.field, format!("/system/rules/{}", i + 1));
            assert_eq!(
                timing::initial_proficiency(Some(2), &row.effect, row.condition.as_ref()),
                atlas_domain::OutcomeTiming {
                    trigger: atlas_domain::OutcomeTrigger::Acquisition,
                    earliest_level: Some(2)
                }
            );
            assert!(
                matches!(&row.context.availability,Some(ActivationCondition::Any(v)) if v.len()==2)
            );
            assert!(row.condition.is_none());
        }
        assert_eq!(
            rows[0].effect.eligibility,
            Some(eligible("Deception", GrantComparison::Exact, None))
        );
        let trained = eligible("Deception", GrantComparison::Exact, Some(Trained));
        assert_eq!(
            rows[1].effect.eligibility,
            Some(if both {
                ActivationCondition::All(vec![
                    trained,
                    eligible("Thievery", GrantComparison::AtLeast, Some(Trained)),
                ])
            } else {
                trained
            })
        );
        assert_eq!(rows[1].effect.rank, Expert);
        rules[0]["rollOption"] = json!("stale");
        rules.push(upgrade("medicine", json!(1)));
        let rows = outcomes(json!(rules));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].effect.selection, OutcomeSelection::Fixed);
    }
}

#[test]
fn dandy_automatically_resolves_two_independent_ranks() {
    let mut rules = Vec::new();
    for skill in ["deception", "society"] {
        rules.push(
            json!({"key":"ChoiceSet","flag":format!("{skill}Rank"),"choices":[
                {"predicate":[{"gte":[format!("skill:{skill}:rank"),1]}],"value":2},
                {"predicate":[{"lte":[format!("skill:{skill}:rank"),0]}],"value":1}
            ]}),
        );
        rules.push(upgrade(
            skill,
            json!(format!("{{item|flags.system.rulesSelections.{skill}Rank}}")),
        ));
    }
    let rows = outcomes(json!(rules));
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter()
            .all(|r| r.effect.selection == OutcomeSelection::Automatic)
    );
    assert_eq!(rows[0].effect.producer, Some(0));
    assert_eq!(rows[2].effect.producer, Some(2));
    assert_eq!(rows[0].effect.rank, Expert);
    assert_eq!(
        rows[0].effect.eligibility,
        Some(eligible(
            "Deception",
            GrantComparison::AtLeast,
            Some(Trained)
        ))
    );
    assert_eq!(
        rows[3].effect.eligibility,
        Some(eligible("Society", GrantComparison::AtMost, None))
    );
}

#[test]
fn daily_consumers_must_agree_on_one_effect_and_preserve_the_first_witness() {
    let prompt = json!({"key":"RollOption","option":"ancestral-longevity","alwaysActive":true,
        "toggleable":true,"phase":"beforeDerived",
        "suboptions":{"config":"skills","predicate":["skill:{choice|value}:rank:0"]}});
    let rank = upgrade(
        "{item|flags.system.rulesSelections.ancestralLongevity}",
        json!(1),
    );
    let provider = |rules: Value| {
        record(
            "feats-srd",
            json!({
                "_id":"WoLh16gyDp8y9WOZ","name":"Ancestral Longevity","type":"feat",
                "system":{"description":{"value":"<p>During your daily preparations, you can reflect upon your life experiences to gain the trained proficiency rank in one skill of your choice. This proficiency lasts until you prepare again. Since this proficiency is temporary, you can't use it as a prerequisite for a skill increase or a permanent character option like a feat.</p>"},"rules":rules}
            }),
        )
    };
    let shifted = json!({"key":"Note"});
    let single = proficiency_evidence(&provider(json!([shifted, prompt, rank])));
    let duplicate = proficiency_evidence(&provider(json!([shifted, prompt, rank, rank])));
    assert!(
        duplicate.diagnostics.is_empty(),
        "{:?}",
        duplicate.diagnostics
    );
    assert_eq!(single.grants, duplicate.grants);
    let [grant] = duplicate.grants.as_slice() else {
        panic!()
    };
    let choices: Vec<_> = grant.rank_options().collect();
    let [choice] = choices.as_slice() else {
        panic!()
    };
    assert_eq!(choice.picks, 1);
    let [branch] = choice.effects.as_slice() else {
        panic!()
    };
    assert_eq!(branch.effect.field, "/system/rules/2");
    assert_eq!(branch.effect.producer, Some(1));
    let bindings = duplicate.bindings();
    assert_eq!(bindings.len(), 16);
    for name in STANDARD_SKILLS {
        assert!(
            bindings
                .iter()
                .any(|row| row.effect.subject == skill(name) && row.effect.rank == Trained)
        );
    }

    let mixed = proficiency_evidence(&provider(json!([
        prompt,
        rank,
        upgrade("athletics", json!(1)),
        rank
    ])));
    let [daily, fixed] = mixed.grants.as_slice() else {
        panic!()
    };
    assert_eq!(
        daily.rank_options().next().unwrap().effects[0]
            .effect
            .producer,
        Some(0)
    );
    assert_eq!(
        fixed.rank_options().next().unwrap().effects[0]
            .effect
            .subject,
        skill("Athletics")
    );

    let mut wrong_rank = rank.clone();
    wrong_rank["value"] = json!(2);
    let mut conditional = rank.clone();
    conditional["predicate"] = json!(["skill:athletics:rank:1"]);
    for conflict in [wrong_rank, conditional, prompt.clone()] {
        let mixed = provider(json!([
            prompt,
            rank,
            conflict,
            rank,
            upgrade("athletics", json!(1))
        ]));
        let evidence = proficiency_evidence(&mixed);
        assert!(!evidence.diagnostics.is_empty());
        let rows = evidence.bindings();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].effect.subject, skill("Athletics"));
    }
}

#[test]
fn longevity_requires_exact_expiration_and_bound_selection() {
    for (id, flag, slug, parent, verb) in [
        (
            "vfuHVSuExvtyajkW",
            "expertLongevity",
            "expert-longevity",
            "Ancestral Longevity",
            "you are",
        ),
        (
            "aSgLhr8mM53DWbFc",
            "endlessMemories",
            "endless-memories",
            "Ancient Memories",
            "you're",
        ),
    ] {
        let mut doc = json!({"_id":id,"name":"Long memory","type":"feat","system":{
            "description":{"value":format!("<p>When you choose a skill in which to become trained with @UUID[Compendium.pf2e.feats-srd.Item.{parent}], you can also choose a skill in which {verb} already trained and become an expert in that skill. This lasts until your {parent} expires.</p>")},
            "rules":[
                {"key":"RollOption","option":slug,"alwaysActive":true,"toggleable":true,"phase":"beforeDerived",
                 "suboptions":{"config":"skills","predicate":["skill:{choice|value}:rank:1"]}},
                upgrade(&format!("{{item|flags.system.rulesSelections.{flag}}}"),json!(2))
            ]
        }});
        let rows = proficiency_evidence(&record("feats-srd", doc.clone())).bindings();
        assert_eq!(rows.len(), 16);
        for row in rows {
            let ProficiencySubject::Skill { name } = row.effect.subject else {
                panic!()
            };
            assert_eq!(row.effect.selection, OutcomeSelection::Open);
            assert_eq!(row.effect.rank, Expert);
            assert_eq!(
                row.effect.eligibility,
                Some(eligible(&name, GrantComparison::Exact, Some(Trained)))
            );
            assert_eq!(row.effect.lifetime.duration(), OutcomeDuration::Temporary);
            assert_eq!(row.effect.lifetime.parent(), Some(parent));
        }
        let rules = doc["system"]["rules"].as_array_mut().unwrap();
        rules.insert(0, json!({"key":"Note"}));
        let moved = proficiency_evidence(&record("feats-srd", doc.clone())).bindings();
        assert_eq!(moved.len(), 16);
        assert_eq!(moved[0].effect.producer, Some(1));
        let mut other = doc.clone();
        other["_id"] = json!("LongevityExample");
        assert!(
            proficiency_evidence(&record("feats-srd", other))
                .bindings()
                .is_empty()
        );
        doc["system"]["description"]["value"] = json!("expired witness");
        assert!(
            proficiency_evidence(&record("feats-srd", doc))
                .bindings()
                .is_empty()
        );
    }
}

#[test]
fn canny_acumen_keeps_later_master_on_the_same_selected_target() {
    let rows = outcomes(json!([
        {"key":"ChoiceSet","flag":"stat","choices":[{"value":"system.perception.rank"},{"value":"system.saves.will.rank"}]},
        {"key":"ActiveEffectLike","path":"{item|flags.system.rulesSelections.stat}","mode":"upgrade",
         "value":"ternary(gte(@actor.level,17),3,2)"}
    ]));
    assert_eq!(rows.len(), 4);
    for group in rows.as_chunks::<2>().0 {
        assert_eq!(group[0].effect.option, group[1].effect.option);
        assert_eq!(group[0].effect.subject, group[1].effect.subject);
        assert_eq!(
            (group[0].effect.level, group[0].effect.rank),
            (None, Expert)
        );
        assert_eq!(
            (group[1].effect.level, group[1].effect.rank),
            (Some(17), Master)
        );
    }
    assert_eq!(rows[0].effect.subject, ProficiencySubject::Perception);
    assert_eq!(
        rows[2].effect.subject,
        ProficiencySubject::SavingThrow {
            save: ActorSave::Will
        }
    );
}

fn skill(name: &str) -> ProficiencySubject {
    ProficiencySubject::Skill { name: name.into() }
}

#[test]
fn background_options_retain_the_prompt_entry_for_both_strings_and_objects() {
    for (name, key, entries, expected) in [
        (
            "Able Carter",
            "skill",
            json!([{"value":"deception"},{"value":"diplomacy"}]),
            ["Deception", "Diplomacy"],
        ),
        (
            "Glory Hound",
            "choice.skill",
            json!([{"value":{"skill":"intimidation","feat":"Intimidating Glare"}},{"value":{"skill":"performance","feat":"Impressive Performance"}}]),
            ["Intimidation", "Performance"],
        ),
    ] {
        let prompt =
            json!({"key":"ChoiceSet","flag":key.split('.').next().unwrap(),"choices":entries});
        let effect = upgrade(
            &format!("{{item|flags.system.rulesSelections.{key}}}"),
            json!(1),
        );
        let read = |rules: Value| {
            proficiency_evidence(&record(
                "backgrounds",
                json!({
                    "_id":"ChoiceBackground","type":"background","name":name,"system":{"rules":rules}
                }),
            )).bindings()
        };
        let rows = read(json!([prompt, effect]));
        assert_eq!(rows.len(), 2);
        for (i, name) in expected.iter().enumerate() {
            assert_eq!(rows[i].effect.subject, skill(name));
            assert_eq!(rows[i].effect.selection, OutcomeSelection::Named);
            assert_eq!(
                (rows[i].effect.producer, rows[i].effect.option),
                (Some(0), Some(i))
            );
        }
        assert!(read(json!([effect, prompt])).is_empty());
        assert!(read(json!([prompt, effect, prompt])).is_empty());
    }
}

#[test]
fn object_choice_cannot_cross_product_skill_with_rank() {
    let prompt = json!({"key":"ChoiceSet","flag":"skill","choices":[
        {"predicate":["skill:acrobatics:rank:0"],"value":{"slug":"acrobatics","rank":1}},
        {"predicate":["skill:athletics:rank:1"],"value":{"slug":"athletics","rank":2}}
    ]});
    let read = |flag: &str| {
        outcomes(json!([
            prompt,
            upgrade(
                "{item|flags.system.rulesSelections.skill.slug}",
                json!(format!("@item.flags.system.rulesSelections.{flag}.rank"))
            )
        ]))
    };
    let rows = read("skill");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (&rows[0].effect.subject, rows[0].effect.rank),
        (&skill("Acrobatics"), Trained)
    );
    assert_eq!(
        (&rows[1].effect.subject, rows[1].effect.rank),
        (&skill("Athletics"), Expert)
    );
    assert_eq!(
        rows[1].effect.eligibility,
        Some(eligible("Athletics", GrantComparison::Exact, Some(Trained)))
    );
    assert!(read("other").is_empty());
}

#[test]
fn open_skills_retain_distinct_pick_identities_and_checked_prior_ranks() {
    let prompt = |flag: &str, guard: Value| json!({"key":"ChoiceSet","choices":{"config":"skills","predicate":[guard]},"flag":flag});
    let raise = |flag: &str, rank: u8| {
        upgrade(
            &format!("{{item|flags.system.rulesSelections.{flag}}}"),
            json!(rank),
        )
    };
    let prompts = json!([
        prompt("skillOne", json!("skill:{choice|value}:rank:0")),
        raise("skillOne", 1),
        prompt("skillTwo", json!("skill:{choice|value}:rank:0")),
        raise("skillTwo", 1)
    ]);
    let independent = outcomes(prompts.clone());
    assert_eq!(independent.len(), 32);
    assert!(independent.iter().all(|r| r.effect.pick().is_none()));
    let mut distinct = prompts.clone();
    let other =
        json!({"not":{"eq":["{choice|value}","{item|flags.system.rulesSelections.skillOne}"]}});
    distinct[2]["choices"]["predicate"]
        .as_array_mut()
        .unwrap()
        .push(other);
    let picks = outcomes(distinct.clone());
    assert_eq!(picks.len(), 32);
    assert_eq!(
        (picks[0].effect.pick(), picks[16].effect.pick()),
        (Some(1), Some(2))
    );
    distinct[2]["choices"]["predicate"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(outcomes(distinct), picks);
    let natural = proficiency_evidence(&record(
        "feats-srd",
        json!({"_id":"Proficiencies001","name":"Training","type":"feat","system":{"rules":prompts,"description":{"value":"You gain the trained proficiency rank in two skills of your choice."}}}),
    )).bindings();
    let single = outcomes(json!([
        prompt("skillOne", json!("skill:{choice|value}:rank:0")),
        raise("skillOne", 1)
    ]));
    assert_eq!(single.len(), 16);
    assert!(single.iter().all(|r| r.effect.pick().is_none()));
    assert_eq!(natural.len(), 32);
    assert_eq!(natural[0].effect.pick(), Some(1));
    assert_eq!(natural[16].effect.pick(), Some(2));
    for (i, row) in natural.iter().enumerate() {
        assert_eq!(row.effect.selection, OutcomeSelection::Open);
        assert_eq!(row.effect.producer, Some(if i < 16 { 0 } else { 2 }));
        assert_eq!(
            row.effect.eligibility,
            Some(eligible(
                STANDARD_SKILLS[i % 16],
                GrantComparison::Exact,
                None
            ))
        );
    }
    let rules = json!([
        prompt(
            "skillMaster",
            json!({"gte":["skill:{choice|value}:rank",2]})
        ),
        prompt(
            "skillExpert",
            json!({"gte":["skill:{choice|value}:rank",1]})
        ),
        raise("skillExpert", 2),
        raise("skillMaster", 3)
    ]);
    let read = |text: &str, rules: &Value| {
        proficiency_evidence(&record(
            "feats-srd",
            json!({
                "_id":"c9rhGmKft1BVT4JO","type":"feat","name":"Skill Mastery","system":{
                    "description":{"value":text},"rules":rules
                }
            }),
        ))
    };
    let text = "Increase your proficiency rank in one of your skills from expert to master and in another of your skills from trained to expert.";
    let rows = read(text, &rules).bindings();
    assert_eq!(rows.len(), 32);
    for row in rows {
        let ProficiencySubject::Skill { name } = row.effect.subject else {
            panic!()
        };
        let (prior, pick) = if row.effect.rank == Master {
            (Expert, 0)
        } else {
            (Trained, 1)
        };
        assert_eq!(row.effect.producer, Some(pick));
        assert_eq!(
            row.effect.change,
            atlas_domain::ProficiencyChange::IncreaseOne
        );
        assert_eq!(
            row.effect.eligibility,
            Some(eligible(&name, GrantComparison::Exact, Some(prior)))
        );
        assert!(row.effect.written.is_some());
    }
    let mut moved = rules.clone();
    moved.as_array_mut().unwrap().swap(2, 3);
    moved
        .as_array_mut()
        .unwrap()
        .insert(2, upgrade("survival", json!(1)));
    let shifted = read(text, &moved);
    assert_eq!(shifted.bindings().len(), 33);
    let pair = shifted
        .grants
        .iter()
        .find(|g| g.rank_options().next().unwrap().picks == 2)
        .unwrap();
    assert_eq!(pair.key, "/system/rules/4:increases");
    assert_eq!(
        pair.rank_options()
            .next()
            .unwrap()
            .effects
            .iter()
            .map(|b| (b.effect.rank, b.effect.pick()))
            .collect::<Vec<_>>(),
        [(Master, Some(1)), (Expert, Some(2))]
    );
    for replacement in ["changed", "differentSkill"] {
        let changed =
            serde_json::from_str(&rules.to_string().replace("skillExpert", replacement)).unwrap();
        assert!(read(text, &changed).bindings().is_empty());
    }
    let mut duplicate = moved.clone();
    duplicate
        .as_array_mut()
        .unwrap()
        .push(raise("skillExpert", 2));
    assert_eq!(read(text, &duplicate).bindings().len(), 1);
    moved.as_array_mut().unwrap().remove(0);
    let partial = read(text, &moved).bindings();
    assert_eq!(partial.len(), 1);
    assert_eq!(
        partial[0].effect.subject,
        ProficiencySubject::Skill {
            name: "Survival".into()
        }
    );
    let changed = read("Choose a skill.", &rules);
    assert!(changed.bindings().is_empty());
    assert_eq!(
        changed.diagnostics[0].reason,
        ProficiencyIssue::MissingWitness
    );
}

#[test]
fn withdraw_disputed_nature_and_preserve_survival_in_discovery_and_award_proof() {
    let source = record(
        "feats-srd",
        json!({
            "_id":"FhCsnHjdIUyKteCM","name":"Lizardfolk Lore","type":"feat","system":{
                "description":{"value":"You gain the trained proficiency rank in Survival and either Nature or Occultism."},
                "rules":[upgrade("nature",json!(1)),upgrade("survival",json!(1)),{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"}]
            }
        }),
    );
    let evidence = proficiency_evidence(&source);
    // This synthetic slice omits the complete reviewed clause. Preserve
    // the separate structured award and flag only the unsupported choice.
    assert!(evidence.diagnostics.contains(&ProficiencyDiagnostic {
        field: "/system/rules/0".into(),
        reason: ProficiencyIssue::Conflict
    }));
    assert!(
        evidence
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
    assert_eq!(evidence.bindings().len(), 1);
    assert_eq!(evidence.bindings()[0].effect.subject, skill("Survival"));
    let award = award_skills(&source, 2);
    assert_eq!(award.fixed.len(), 1);
    assert_eq!(award.fixed[0].subject, skill("Survival"));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn written_expert_choice_depends_on_deception_for_both_targets() {
    let mut doc: Value = serde_json::from_slice(
        &std::fs::read(
            pin().join("feats/archetype/rose-warden/level-2/rose-warden-dedication.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let read = |doc: &Value| proficiency_evidence(&record("feats-srd", doc.clone())).bindings();
    let span = "You become trained in Deception. If you're already trained in Deception, you become an expert in your choice of Deception or Stealth.";
    let rows = read(&doc);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].effect.rank, Trained);
    assert_eq!(rows[0].effect.subject, skill("Deception"));
    assert!(rows[0].effect.eligibility.is_none());
    for (i, name) in ["Deception", "Stealth"].iter().enumerate() {
        let row = &rows[i + 1];
        assert_eq!(row.effect.subject, skill(name));
        assert_eq!(row.effect.rank, Expert);
        assert_eq!(
            row.effect.eligibility,
            Some(eligible(
                "Deception",
                GrantComparison::AtLeast,
                Some(Trained)
            ))
        );
        assert_eq!(row.effect.written.as_deref(), Some(span));
    }
    doc["system"]["rules"] = json!([upgrade("stealth", json!(1))]);
    assert!(read(&doc).iter().all(|r| r.effect.rank != Expert));
    doc["system"]["rules"] = json!([]);
    doc["system"]["description"]["value"] = json!(span.replace("Stealth", "Thievery"));
    assert!(read(&doc).is_empty());
}

#[test]
fn lore_stages_derive_from_the_whole_skill_and_legendary_guard() {
    let lore = |slug: &str, formula: &str| {
        json!({"key":"ActiveEffectLike","mode":"override","path":format!("system.skills.{slug}"),
            "value":{"attribute":"int","rank":formula,"label":"{item|name}"}
        })
    };
    let schedule = "match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)";
    let rows = outcomes(json!([
        lore("elf-lore", schedule),
        lore(
            "bardic-lore",
            "match(when(gte(@actor.system.skills.occultism.rank, 4), 2),1)"
        ),
        lore("any-lore", schedule),
        lore("unknown-lore", "match(when(gte(@actor.level, 5), 4),1)")
    ]));
    assert_eq!(rows.len(), 6);
    assert!(rows[..4].iter().all(|r| r.effect.subject
        == ProficiencySubject::Lore {
            name: "Elf Lore".into()
        }));
    assert_eq!(
        rows[..4]
            .iter()
            .map(|r| (r.effect.level, r.effect.rank))
            .collect::<Vec<_>>(),
        vec![
            (None, Trained),
            (Some(3), Expert),
            (Some(7), Master),
            (Some(15), Legendary)
        ]
    );
    assert_eq!(rows[5].effect.rank, Expert);
    assert_eq!(
        rows[5].effect.subject,
        ProficiencySubject::Lore {
            name: "Bardic Lore".into()
        }
    );
    assert_eq!(
        rows[5].condition,
        Some(eligible(
            "Occultism",
            GrantComparison::AtLeast,
            Some(Legendary)
        ))
    );
}

#[test]
fn unsupported_guards_withdraw_skills_without_losing_spellcasting() {
    let rows = proficiency_evidence(&record(
        "feats-srd",
        json!({
            "_id":"WithdrawGuard001","name":"Captivator Dedication","type":"feat","system":{
                "subfeatures":{"proficiencies":{"spellcasting":{"rank":1}}},
                "rules":[
                    {"key":"ChoiceSet","rollOption":"training","choices":[{"value":"expert","predicate":["unknown:selection"]}]},
                    {"key":"ActiveEffectLike","path":"system.skills.deception.rank","mode":"upgrade","predicate":["training:expert"],"value":2}
                ]
            }
        }),
    )).bindings();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].effect.subject, ProficiencySubject::Spellcasting);
    assert_eq!(rows[0].effect.rank, Trained);
}

#[test]
fn possible_expert_routes_do_not_establish_an_award_without_their_exact_trigger() {
    let provider = record(
        "feats-srd",
        json!({"_id":"TrainingSignal01","name":"Training","type":"feat","system":{"rules":[
            {"key":"ChoiceSet","rollOption":"pick","choices":[
                {"value":"deception","predicate":["skill:deception:rank:1"]},
                {"value":"diplomacy","predicate":["skill:diplomacy:rank:1"]}
            ]},
            {"key":"ActiveEffectLike","mode":"upgrade","value":2,"path":"system.skills.deception.rank","predicate":["pick:deception"]},
            {"key":"ActiveEffectLike","mode":"upgrade","value":2,"path":"system.skills.diplomacy.rank","predicate":["pick:diplomacy"]},
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"},
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["pick:deception"]},
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["pick:diplomacy"]}
        ]}}),
    );
    let rows = proficiency_evidence(&provider).bindings();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r.effect.rank == Expert && r.effect.selection == OutcomeSelection::Named)
    );
    let award = award_skills(&provider, 3);
    assert!(award.fixed.is_empty() && award.choices.is_empty());
    for (index, name) in [(4, "Deception"), (5, "Diplomacy")] {
        let match_only = award_skills(&provider, index);
        assert_eq!(match_only.fixed.len(), 1);
        assert_eq!(match_only.fixed[0].subject, skill(name));
    }
}

fn pin() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e")
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_pactbinder_requires_and_improves_diplomacy_and_one_other_skill() {
    let mut source: Value = serde_json::from_slice(
        &std::fs::read(pin().join("feats/archetype/pactbinder/pactbinder-dedication.json"))
            .unwrap(),
    )
    .unwrap();
    let provider = record("feats-srd", source.clone());
    let requirements = progression(
        &provider,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap()
    .requirements;
    let choices = ["Arcana", "Nature", "Occultism", "Religion"];
    let trained = |name| {
        EntryCondition::Test(EntryTest::Proficiency {
            subject: skill(name),
            minimum: Trained,
        })
    };
    assert_eq!(requirements.len(), 1);
    assert_eq!(
        requirements[0].expression,
        EntryCondition::All(vec![
            trained("Diplomacy"),
            EntryCondition::Any(choices.map(trained).to_vec())
        ])
    );

    let evidence = proficiency_evidence(&provider);
    assert_eq!(evidence.grants.len(), 1);
    assert_eq!(evidence.grants[0].rank_options().next().unwrap().picks, 1);
    let awards = evidence.bindings();
    assert_eq!(awards.len(), 5);
    for (award, name) in awards.iter().zip(choices.into_iter().chain(["Diplomacy"])) {
        assert_eq!(award.effect.subject, skill(name));
        assert_eq!(
            award.effect.eligibility,
            Some(eligible(name, GrantComparison::Exact, Some(Trained)))
        );
        assert_eq!(award.effect.rank, Expert);
        assert_eq!(
            award.effect.selection,
            if name == "Diplomacy" {
                OutcomeSelection::Fixed
            } else {
                OutcomeSelection::Named
            }
        );
    }
    source["system"]["prerequisites"]["value"][0]["value"] = json!("changed prerequisite");
    assert_eq!(
        proficiency_evidence(&record("feats-srd", source)).bindings(),
        awards
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_tome_separates_two_daily_picks_and_cannot_supply_permanent_award_proof() {
    let mut input: Value = serde_json::from_slice(
        &std::fs::read(pin().join("class-features/thaumaturge/initiate-benefit-tome.json"))
            .unwrap(),
    )
    .unwrap();
    let rules = input["system"]["rules"].as_array_mut().unwrap();
    let award_index = rules.len();
    rules.push(json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}));
    let provider = record("classfeatures", input.clone());
    let mut support = GrantFixture::default();
    for path in [
        "thaumaturge/adept-benefit-tome",
        "paragon-benefit-tome",
        "implement-adept",
        "implement-paragon",
    ] {
        support.observe(&record(
            "classfeatures",
            serde_json::from_slice(
                &std::fs::read(pin().join(format!("class-features/{path}.json"))).unwrap(),
            )
            .unwrap(),
        ));
    }
    assert_eq!(proficiency_evidence(&provider).bindings().len(), 64);
    let evidence = support.interpret(&provider);
    let rows = evidence.bindings();
    assert_eq!(rows.len(), 128);
    for index in 3..=8 {
        let mut duplicate = input.clone();
        let rules = duplicate["system"]["rules"].as_array_mut().unwrap();
        rules.push(rules[index].clone());
        let repeated = support.interpret(&record("classfeatures", duplicate));
        assert_eq!(repeated.bindings().len(), 128, "duplicate rule {index}");
        assert_eq!(repeated.grants, evidence.grants);
    }
    for (pick, expert, master) in [(1, 3, None), (2, 5, Some(9))] {
        let chosen = rows
            .iter()
            .filter(|r| r.effect.producer == Some(pick) && r.effect.subject == skill("Deception"))
            .collect::<Vec<_>>();
        let stages = chosen
            .iter()
            .map(|r| (r.effect.rank, r.effect.level))
            .collect::<Vec<_>>();
        assert_eq!(
            stages,
            [
                (Trained, None),
                (Expert, Some(expert)),
                (Master, master),
                (Legendary, None)
            ]
        );
        for row in chosen {
            let when = evidence
                .grants
                .iter()
                .flat_map(|g| g.rank_steps())
                .find(|(_, b)| {
                    b.effect.pick() == row.effect.pick() && b.effect.rank == row.effect.rank
                })
                .unwrap()
                .1
                .timing;
            if row.effect.rank == Legendary {
                let stage = row.effect.stage.as_ref().unwrap();
                assert_eq!(stage.selector_level, Some(17));
                assert_eq!(stage.requires.len(), 1);
                assert_eq!(stage.requires[0].level, Some(7));
            }
            assert_eq!(
                when.trigger,
                atlas_domain::OutcomeTrigger::DailyPreparations
            );
            assert_eq!(
                when.earliest_level,
                match row.effect.rank {
                    Trained => Some(1),
                    Expert => Some(expert),
                    Master => Some(if pick == 1 { 7 } else { 9 }),
                    Legendary => Some(17),
                }
            );
            assert_eq!(row.effect.lifetime.duration(), OutcomeDuration::Temporary);
            assert!(
                row.effect
                    .written
                    .as_deref()
                    .unwrap()
                    .contains("you can't use them as a prerequisite")
            );
            if pick == 2 {
                let Some(ActivationCondition::All(guards)) = &row.effect.eligibility else {
                    panic!()
                };
                let ActivationCondition::Not(earlier) = &guards[0] else {
                    panic!()
                };
                assert!(
                    matches!(earlier.as_ref(),ActivationCondition::Test(GuardTest::Choice{producer:1,option,value,..}) if Some(*option)==row.effect.option && value=="deception")
                );
            }
        }
    }
    let mut selector: Value = serde_json::from_slice(
        &std::fs::read(pin().join("class-features/implement-adept.json")).unwrap(),
    )
    .unwrap();
    for (level, earliest) in [(json!(11), Some(11)), (json!(0), None), (json!(7), Some(9))] {
        selector["system"]["level"]["value"] = level;
        support.observe(&record("classfeatures", selector.clone()));
        let evidence = support.interpret(&provider);
        let second = evidence
            .grants
            .iter()
            .flat_map(|g| g.rank_steps())
            .find(|(_, b)| b.effect.pick() == Some(2) && b.effect.rank == Master)
            .unwrap()
            .1;
        assert_eq!(second.effect.level, Some(9));
        assert_eq!(second.timing.earliest_level, earliest);
        let last = evidence
            .grants
            .iter()
            .flat_map(|g| g.rank_steps())
            .find(|(_, b)| b.effect.rank == Legendary)
            .unwrap()
            .1;
        assert_eq!(last.timing.earliest_level, earliest.map(|_| 17));
    }
    let proof = award_skills(&provider, award_index);
    assert!(proof.fixed.is_empty() && proof.choices.is_empty());
    let changed = |doc: Value| support.interpret(&record("classfeatures", doc)).bindings();
    let mut no_prior = input.clone();
    no_prior["system"]["rules"][2]["suboptions"]["predicate"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let isolated = support.interpret(&record("classfeatures", no_prior.clone()));
    assert_eq!(isolated.grants[0].rank_options().next().unwrap().picks, 1);
    assert!(
        isolated
            .bindings()
            .iter()
            .all(|r| r.effect.pick().is_none())
    );
    let remaining = changed(no_prior);
    assert_eq!(remaining.len(), 64);
    assert!(remaining.iter().all(|r| r.effect.producer == Some(1)));
    let mut missing_gate = input.clone();
    missing_gate["system"]["rules"][7]["predicate"] = json!(["feature:adept-benefit-tome"]);
    assert_eq!(changed(missing_gate).len(), 112);
    input["system"]["description"]["value"] = json!("Skill training.");
    assert!(changed(input).is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_background_filter_and_class_reader_reconcile_with_discovery() {
    fn files(path: &std::path::Path, out: &mut Vec<Value>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).unwrap() {
                files(&entry.unwrap().path(), out);
            }
        } else if path.extension().is_some_and(|s| s == "json") {
            let item: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            if matches!(item["type"].as_str(), Some("background" | "class")) {
                out.push(item)
            }
        }
    }
    let mut docs = vec![];
    files(&pin().join("backgrounds"), &mut docs);
    files(&pin().join("classes"), &mut docs);
    let mut existing = 0;
    let mut ranks = [0usize; 5];
    let mut heavy = [0usize; 5];
    let mut classes = 0;
    let mut backgrounds = 0;
    let mut starters = 0;
    let mut extras = BTreeMap::new();
    for doc in docs {
        let class = doc["type"] == "class";
        let source = record(if class { "classes" } else { "backgrounds" }, doc.clone());
        let evidence = proficiency_evidence(&source);
        let input = CreationInput::read(&source);
        let prepared = input.project(None, &evidence.grants);
        let rows = evidence.bindings();
        let names = |selection: Option<OutcomeSelection>| {
            rows.iter()
                .filter_map(|r| {
                    if selection.is_some_and(|scope| scope != r.effect.selection)
                        || r.effect.rank != Trained
                    {
                        return None;
                    }
                    let ProficiencySubject::Skill { name } = &r.effect.subject else {
                        return None;
                    };
                    Some(name.to_ascii_lowercase())
                })
                .collect::<BTreeSet<_>>()
        };
        let name = doc["name"].as_str().unwrap();
        if name == "Chosen One" {
            assert_eq!(
                rows.iter()
                    .filter(|r| !r.effect.restrictions.is_empty())
                    .count(),
                16
            );
        }
        let named = names(Some(OutcomeSelection::Named));
        if class {
            classes += 1;
            starters += named.len();
            use atlas_domain::ClassProficiency::*;
            for (category, family, field) in [
                (Simple, "attacks", "simple"),
                (Martial, "attacks", "martial"),
                (Advanced, "attacks", "advanced"),
                (Unarmed, "attacks", "unarmed"),
                (Unarmored, "defenses", "unarmored"),
                (Light, "defenses", "light"),
                (Medium, "defenses", "medium"),
                (Heavy, "defenses", "heavy"),
            ] {
                let state = prepared.category(category).value().unwrap();
                assert_eq!(
                    doc["system"][family][field].as_u64(),
                    Some(state.value().into()),
                    "{name}"
                );
                ranks[state.value() as usize] += 1;
                if category == Heavy {
                    heavy[state.value() as usize] += 1
                }
                let earned: Vec<_> = rows
                    .iter()
                    .filter_map(|r| {
                        (r.effect.subject == ProficiencySubject::ClassCategory { category })
                            .then_some(r.effect.rank)
                    })
                    .collect();
                assert_eq!(
                    earned,
                    state.earned().into_iter().collect::<Vec<_>>(),
                    "{name}"
                );
            }
            continue;
        }
        backgrounds += 1;
        let expected: BTreeSet<_> = prepared
            .skill_training
            .value()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let groups = StartingGroup::from_training(None, &evidence.grants);
        let choices: BTreeSet<_> = groups
            .iter()
            .filter(|g| g.picks > 0)
            .flat_map(|g| g.options.iter().map(|o| o.name.to_ascii_lowercase()))
            .collect();
        assert_eq!(expected, names(None), "{name}");
        if name == "Mechanical Symbiosis" {
            assert_eq!(choices, names(Some(OutcomeSelection::Open)));
            assert_eq!(choices.len(), 15);
            assert!(!choices.contains("arcana"));
            assert!(groups.iter().any(|g| g.gm && g.open));
        }
        if matches!(name, "Able Carter" | "Glory Hound") {
            assert_eq!(choices.len(), 2);
            assert_eq!(choices, named);
        }
        if matches!(
            name,
            "Anti-Thrune Saboteur"
                | "Streetfood Vendor"
                | "Brevic Noble"
                | "Banished Celestial"
                | "Chosen One"
                | "The Returned"
        ) {
            extras.insert(name.to_owned(), expected.len());
        }
        existing += expected.len();
    }
    assert_eq!((classes, starters, backgrounds), (29, 6, 547));
    assert_eq!(ranks, [87, 141, 4, 0, 0]);
    assert_eq!(heavy, [25, 4, 0, 0, 0]);
    assert_eq!(existing, 640);
    assert_eq!(
        extras,
        BTreeMap::from([
            ("Anti-Thrune Saboteur".into(), 2),
            ("Streetfood Vendor".into(), 2),
            ("Brevic Noble".into(), 6),
            ("Banished Celestial".into(), 16),
            ("Chosen One".into(), 16),
            ("The Returned".into(), 16)
        ])
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_capability_conditions_and_exceptions_survive_source_admission() {
    use atlas_domain::{
        Advancement, Capability as Target, CapabilityGuard as Guard, ChangeOperation as Op,
    };
    let changes = |name: &str| {
        let pack = if name.starts_with("class-features/") {
            "classfeatures"
        } else {
            "feats-srd"
        };
        let raw =
            serde_json::from_slice(&std::fs::read(pin().join(format!("{name}.json"))).unwrap())
                .unwrap();
        capability_steps(&record(pack, raw))
            .into_iter()
            .map(|(row, condition)| match row {
                Advancement::Capability(c) => (c, condition),
                _ => panic!("spell in capability projection"),
            })
            .collect::<Vec<_>>()
    };
    let sight = changes("feats/ancestry/versatile-heritages/dragonblood/draconic-sight");
    assert_eq!(sight.len(), 2);
    assert_eq!(
        sight[0].1,
        Some(Guard::PriorVision {
            exclude_darkvision: None,
            ancestry_low_light: true,
            prior_low_light: false,
            repeat: false,
            otherwise: true
        })
    );
    assert_eq!(
        sight[1].1,
        Some(Guard::PriorVision {
            exclude_darkvision: None,
            ancestry_low_light: true,
            prior_low_light: false,
            repeat: false,
            otherwise: false
        })
    );
    let stargazer = changes("feats/archetype/oatia-skysage/stargazers-eyes");
    let ember = changes("feats/ancestry/versatile-heritages/naari/embers-eyes");
    for (change, exclusion) in [
        (&stargazer[0], atlas_domain::DarkvisionExclusion::Any),
        (&stargazer[1], atlas_domain::DarkvisionExclusion::Ancestry),
        (&ember[1], atlas_domain::DarkvisionExclusion::Ancestry),
    ] {
        assert!(matches!(&change.1, Some(Guard::PriorVision {
            exclude_darkvision: Some(scope), repeat: true, ..
        }) if *scope == exclusion));
    }
    let acute = changes("feats/class/barbarian/level-1/acute-vision");
    assert_eq!(acute[0].0.target, sight[1].0.target);
    assert_eq!(acute[0].0.lifetime.duration(), OutcomeDuration::Temporary);
    assert_eq!(
        acute[0].1,
        Some(Guard::Restriction {
            text: "Only while raging.".into()
        })
    );
    let nocturnal = changes("feats/class/barbarian/level-6/nocturnal-senses");
    assert_eq!(
        nocturnal[0].1,
        Some(Guard::Restriction {
            text: "Only while raging and only if you have low-light vision.".into()
        })
    );
    assert_eq!(
        nocturnal[0].0.lifetime.duration(),
        OutcomeDuration::Temporary
    );
    let language = changes("feats/ancestry/elf/level-1/ancestral-linguistics");
    assert_eq!(language[0].0.target, Target::LanguageChoice);
    assert_eq!(
        language[0].0.lifetime.duration(),
        OutcomeDuration::Temporary
    );
    assert!(
        language[0]
            .0
            .written
            .as_ref()
            .unwrap()
            .contains("permanent character option")
    );
    let swim = changes("feats/ancestry/gremlin/level-5/sea-gremlin");
    assert_eq!(
        swim.iter()
            .map(|row| (&row.0.operation, &row.1))
            .collect::<Vec<_>>(),
        [
            (
                &Op::SpeedFloor { feet: 15 },
                &Some(Guard::Heritage {
                    name: "fuath gremlin".into(),
                    or_repeat_for: None
                })
            ),
            (
                &Op::SpeedFloor { feet: 25 },
                &Some(Guard::Heritage {
                    name: "haniver gremlin".into(),
                    or_repeat_for: Some("fuath gremlin".into())
                })
            )
        ]
    );
    let items = changes("feats/archetype/hedge-mage/level-10/keepsake-of-power");
    assert_eq!(items[0].0.operation, Op::BaseCapacity { count: 12 });
    assert_eq!(
        items[0].1,
        Some(Guard::Feat {
            name: "Incredible Investiture".into(),
            present: false
        })
    );
    assert_eq!(items[1].0.operation, Op::BaseCapacity { count: 14 });
    assert_eq!(
        items[1].1,
        Some(Guard::Feat {
            name: "Incredible Investiture".into(),
            present: true
        })
    );
    assert_eq!(
        changes("feats/class/shared-class-feats/level-2/enhanced-familiar")[0]
            .0
            .operation,
        Op::BaseCapacity { count: 4 }
    );
    assert_eq!(
        changes("feats/class/shared-class-feats/level-8/incredible-familiar")[0]
            .0
            .operation,
        Op::BaseCapacity { count: 6 }
    );
    assert_eq!(
        changes("class-features/familiar-witch")
            .iter()
            .map(|c| (c.0.level, &c.0.operation))
            .collect::<Vec<_>>(),
        [
            (None, &Op::AdditionalCapacity { count: 2 }),
            (Some(6), &Op::AdditionalCapacity { count: 3 }),
            (Some(12), &Op::AdditionalCapacity { count: 4 }),
            (Some(18), &Op::AdditionalCapacity { count: 5 })
        ]
    );
    assert!(
        changes("class-features/runelord")
            .iter()
            .any(|c| matches!(c.0.operation, Op::Replace { .. }))
    );
    assert!(changes("class-features/avenger").iter().any(|c| matches!(
        c.0.operation,
        Op::Suppress
    ) && c.0.target.search_term()
        == "surprise attack"));
    assert!(
        changes("class-features/battle-creed")
            .iter()
            .filter(|c| matches!(c.0.operation, Op::Suppress))
            .count()
            >= 6
    );
}

#[test]
fn unreviewed_predicate_does_not_grant_vision() {
    let entry = record(
        "feats-srd",
        json!({"_id":"SampleVision0001","name":"Sight","type":"feat","system":{"rules":[
            {"key":"Sense","selector":"darkvision","predicate":["self:unknown"]},
            {"key":"Sense","selector":"darkvision","predicate":["self:effect:rage"]}
        ]}}),
    );
    let facts = capabilities(&entry);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].field(), "/system/rules/1");
}

#[test]
fn named_choice_on_a_save_binds_the_same_option_as_a_skill() {
    let rows = outcomes(json!([
        {"key":"ChoiceSet","rollOption":"benefit","choices":[{"value":"armor"},{"value":"save"}]},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.saves.fortitude.rank","value":2,"predicate":["benefit:save"]}
    ]));
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].effect.selection,
            rows[0].effect.producer,
            rows[0].effect.option
        ),
        (OutcomeSelection::Named, Some(0), Some(1))
    );
}

#[test]
fn selected_untrained_branch_does_not_hide_acquisition_timing() {
    let rows = outcomes(json!([
        {"key":"ChoiceSet","flag":"skill","rollOption":"talent",
         "predicate":[{"or":["skill:deception:rank:0","skill:diplomacy:rank:0"]}],
         "choices":[{"value":"deception","predicate":["skill:deception:rank:0"]},{"value":"diplomacy","predicate":["skill:diplomacy:rank:0"]}]},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","predicate":[{"or":["talent:deception","talent:diplomacy"]}],"value":1}
    ]));
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert!(row.context.availability.is_some() && row.effect.eligibility.is_some());
        assert_eq!(row.condition, None);
        assert_eq!(
            timing::initial_proficiency(Some(1), &row.effect, row.condition.as_ref())
                .earliest_level,
            Some(1)
        );
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_loremaster_depends_on_the_checked_decipher_writing_action() {
    let load =
        |f: &str| serde_json::from_slice::<Value>(&std::fs::read(pin().join(f)).unwrap()).unwrap();
    let provider = record(
        "feats-srd",
        load("feats/archetype/loremaster/loremaster-dedication.json"),
    );
    let mut action = load("actions/skill/decipher-writing.json");
    let mut context = GrantFixture::default();
    assert_eq!(
        restricted_lore(&provider, &context.interpret(&provider)),
        ["Loremaster Lore"]
    );
    assert_eq!(context.interpret(&provider).bindings().len(), 1);
    context.observe(&record("actionspf2e", action.clone()));
    let evidence = context.interpret(&provider);
    assert!(
        evidence
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::Conflict)
    );
    assert!(matches!(
        &evidence.bindings()[1].condition,
        Some(ActivationCondition::Test(GuardTest::PriorRank {
            subject: ProficiencySubject::SkillGroup {
                group: atlas_domain::SkillGroup::DecipherWriting
            },
            rank: atlas_domain::ProficiencyState::Ranked(Legendary),
            ..
        }))
    ));
    action["system"]["description"]["value"] = json!("changed");
    context.observe(&record("actionspf2e", action));
    assert_eq!(context.interpret(&provider).bindings().len(), 1);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_configured_saves_distinct_training_and_inherited_defenses() {
    let load = |pack: &str, path: &str| {
        record(
            pack,
            serde_json::from_slice(&std::fs::read(pin().join(format!("{path}.json"))).unwrap())
                .unwrap(),
        )
    };
    let provider = load("feats-srd", "feats/archetype/monk/perfections-path");
    let rows = proficiency_evidence(&provider).bindings();
    assert_eq!(rows.len(), 3);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(
            (row.effect.producer, row.effect.option, row.effect.rank),
            (Some(1), Some(i), Master)
        );
        assert_eq!(
            timing::initial_proficiency(
                timing::provider_level(&provider),
                &row.effect,
                row.condition.as_ref()
            )
            .earliest_level,
            Some(12)
        );
        assert!(
            matches!(&row.effect.eligibility,Some(ActivationCondition::Test(GuardTest::PriorRank{subject,rank:atlas_domain::ProficiencyState::Ranked(Expert),comparison:GrantComparison::Exact})) if subject==&row.effect.subject)
        );
    }
    let provider = load(
        "boons-and-curses",
        "boons-and-curses/gruhastha-moderate-boon",
    );
    let rows = proficiency_evidence(&provider).bindings();
    assert_eq!(rows.len(), 80);
    assert!(rows.iter().filter(|r|r.effect.producer==Some(1)).all(|r|matches!(&r.effect.eligibility,Some(ActivationCondition::All(terms)) if matches!(terms[1],ActivationCondition::Not(_)))));
    assert_eq!(
        rows.iter()
            .filter(|r| r.effect.increase_from().is_some())
            .count(),
        48
    );
    let pin = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    let renamed = std::fs::read_to_string(
        pin.join("packs/pf2e/boons-and-curses/gruhastha-moderate-boon.json"),
    )
    .unwrap()
    .replace("untrainedSkillOne", "firstTraining")
    .replace("untrainedSkillTwo", "secondTraining");
    let mut shared: Value = serde_json::from_str(&renamed).unwrap();
    let rules = shared["system"]["rules"].as_array_mut().unwrap();
    let mut third = rules[1].clone();
    third["flag"] = json!("thirdTraining");
    rules.insert(2, third);
    rules.push(json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.thirdTraining}.rank","value":1}));
    let ambiguous = proficiency_evidence(&record("boons-and-curses", shared));
    assert_eq!(ambiguous.bindings().len(), 48);
    assert!(
        ambiguous
            .bindings()
            .iter()
            .all(|r| r.effect.increase_from().is_some())
    );
    let evidence = proficiency_evidence(&record(
        "boons-and-curses",
        serde_json::from_str(&renamed).unwrap(),
    ));
    let grants = evidence.grants;
    let diagnostics = evidence.diagnostics;
    assert!(diagnostics.is_empty());
    assert_eq!(grants.len(), 2);
    assert_eq!(
        grants
            .iter()
            .flat_map(|g| g.rank_options())
            .find(|g| g.picks == 2)
            .unwrap()
            .effects
            .len(),
        2
    );
    assert_eq!(
        grants
            .iter()
            .flat_map(|g| g.rank_steps().map(|(_, b)| b))
            .map(|b| b.width())
            .sum::<usize>(),
        80
    );
    let provider = load("classfeatures", "class-features/avenger");
    let rows = proficiency_evidence(&provider).bindings();
    let ranks = rows
        .iter()
        .filter(|r| {
            matches!(
                r.effect.subject,
                ProficiencySubject::ClassCategory {
                    category: atlas_domain::ClassProficiency::Medium
                }
            )
        })
        .map(|r| r.effect.rank)
        .collect::<Vec<_>>();
    assert_eq!(ranks, [Trained, Expert, Master]);
}

#[test]
fn darkvision_flags_are_disjunctive_and_incomplete_evidence_is_not_a_grant() {
    use atlas_domain::{Advancement, CapabilityGuard, Effect, Grant, OutcomeSelection};
    let change = |special: Value| {
        capabilities::from_record(&RuleInputs::read(&record(
            "feats-srd",
            json!({
              "_id":"VisionTraining01","name":"Sight","type":"feat","system":{"subfeatures":{"senses":{
                "low-light-vision":{},"darkvision":{"special":special}
              }}}
            }),
        )))
    };
    let both = change(json!({"ancestry":false,"llv":true,"second":true}));
    assert_eq!(both.len(), 2);
    for (index, grant) in both.iter().enumerate() {
        let stored: Grant = serde_json::from_value(serde_json::to_value(grant).unwrap()).unwrap();
        assert_eq!(&stored, grant);
        let [step] = &stored.steps[..] else { panic!() };
        let [Effect::Advancement(change)] = &step.effects[..] else {
            panic!("expected one vision benefit")
        };
        assert!(matches!(change.as_ref(), Advancement::Capability(_)));
        assert_eq!(
            change.selection(step.condition.as_ref()),
            OutcomeSelection::Automatic
        );
        assert_eq!(
            step.condition,
            Some(ActivationCondition::Test(GuardTest::Capability {
                test: CapabilityGuard::PriorVision {
                    exclude_darkvision: Some(atlas_domain::DarkvisionExclusion::Ancestry),
                    ancestry_low_light: false,
                    prior_low_light: true,
                    repeat: true,
                    otherwise: index == 0
                }
            }))
        );
    }
    assert!(change(json!({"llv":true})).is_empty());
    assert!(change(json!({"ancestry":true,"llv":false,"second":true,"future":true})).is_empty());
    let grants = change(json!({"ancestry":false,"llv":false,"second":false}));
    assert_eq!(grants.len(), 2);
    assert!(
        grants
            .iter()
            .all(|grant| {
                let step=&grant.steps[0];
                matches!(&step.effects[..], [Effect::Advancement(a)] if a.selection(step.condition.as_ref())==OutcomeSelection::Fixed)
            })
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn daily_timing_requires_a_verified_parent_but_expiry_is_explicit() {
    use atlas_domain::{GrantLifetime, OutcomeTrigger, ProhibitedUse};
    let load = |name: &str| -> Value {
        serde_json::from_slice(
            &std::fs::read(pin().join(format!("feats/ancestry/{name}.json"))).unwrap(),
        )
        .unwrap()
    };
    for (parent, child) in [
        (
            "elf/level-1/ancestral-longevity",
            "elf/level-9/expert-longevity",
        ),
        (
            "ghoran/level-1/ancient-memories",
            "ghoran/level-9/endless-memories",
        ),
    ] {
        let parent = load(parent);
        let child = record("feats-srd", load(child));
        let grants = proficiency_evidence(&record("feats-srd", parent.clone())).bindings();
        assert_eq!(grants.len(), 16);
        assert!(
            matches!(&grants[0].effect.lifetime,GrantLifetime::Temporary{prohibited,..} if prohibited==&[ProhibitedUse::SkillIncrease,ProhibitedUse::PermanentOption])
        );
        let mut duplicate = parent.clone();
        let rules = duplicate["system"]["rules"].as_array_mut().unwrap();
        rules.push(rules[1].clone());
        let mut stale = duplicate.clone();
        stale["system"]["rules"][2]["value"] = json!(2);
        for (source, expected) in [
            (None, OutcomeTrigger::Unknown),
            (Some(parent), OutcomeTrigger::DailyPreparations),
            (Some(duplicate), OutcomeTrigger::DailyPreparations),
            (Some(stale), OutcomeTrigger::Unknown),
        ] {
            let mut support = GrantFixture::default();
            if let Some(source) = source {
                support.observe(&record("feats-srd", source));
            }
            let rows = support.interpret(&child).bindings();
            assert_eq!(rows.len(), 16);
            assert!(rows.iter().all(|r|r.effect.lifetime.parent().is_some() && matches!(&r.effect.lifetime,GrantLifetime::Temporary{trigger,prohibited,..} if *trigger==expected && prohibited.is_empty())));
        }
    }
}

#[test]
fn corrected_or_moved_skill_conflict_is_scoped_to_its_evidence() {
    let check = |clause: &str, mut rules: Value, expected: usize| {
        let rules = rules.as_array_mut().unwrap();
        let index = rules.len();
        rules.push(
            json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"}),
        );
        let provider = record(
            "feats-srd",
            json!({"_id":"FhCsnHjdIUyKteCM","type":"feat","name":"Lore","system":{"actionType":{"value":"passive"},"rules":rules,"description":{"value":clause}}}),
        );
        let evidence = proficiency_evidence(&provider);
        assert!(
            evidence
                .diagnostics
                .iter()
                .any(|d| d.reason == ProficiencyIssue::MissingWitness),
            "{:?}",
            evidence.diagnostics
        );
        assert_eq!(
            evidence
                .bindings()
                .iter()
                .filter(|row| row.effect.subject == skill("Nature"))
                .count(),
            expected
        );
        assert_eq!(
            award_skills(&provider, index)
                .fixed
                .iter()
                .filter(|g| g.subject == skill("Nature"))
                .count(),
            expected
        );
    };
    let choice =
        "You gain the trained proficiency rank in Survival and either Nature or Occultism.";
    let nature = upgrade("nature", json!(1));
    check(choice, json!([upgrade("survival", json!(1)), nature]), 0);
    check(choice, json!([upgrade("survival", json!(1))]), 0);
    check("You become trained in Nature.", json!([nature]), 1);
    check(choice, json!([nature, upgrade("nature", json!(2))]), 1);
}
#[test]
fn broad_increases_have_the_same_timing_as_each_binding() {
    for (rank, level) in [(Master, 7), (Legendary, 15)] {
        let mut effect = ProficiencyOutcome::fixed(
            "source".into(),
            ProficiencySubject::SkillGroup {
                group: atlas_domain::SkillGroup::AnySkill,
            },
            rank,
        );
        effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
        effect.selection = OutcomeSelection::Open;
        let when = timing::initial_proficiency(None, &effect, None);
        assert_eq!(when.earliest_level, Some(level));
        for name in STANDARD_SKILLS {
            effect.subject = skill(name);
            assert_eq!(when, timing::initial_proficiency(None, &effect, None));
        }
    }
}

#[test]
fn a_rank_write_cannot_override_limits_on_the_same_written_expertise() {
    for (tail, expected) in [
        (
            "You gain this proficiency only until your next daily preparations.",
            1,
        ),
        ("You can use this proficiency only to Recall Knowledge.", 1),
        ("You gain this proficiency only while using a feat.", 1),
        (
            "When you provide lesser cover, you provide standard cover instead.",
            2,
        ),
        (
            "You gain the @UUID[Compendium.pf2e.feats-srd.Item.Example] feat.",
            2,
        ),
    ] {
        let owner = record(
            "feats-srd",
            json!({"_id":"TestLimitExpert1","name":"Study","type":"feat","system":{
            "actionType":{"value":"passive"},"description":{"value":format!("<p>You become an expert in Nature. {tail}</p>")},
            "rules":[{"key":"ActiveEffectLike","path":"system.skills.nature.rank","mode":"upgrade","value":2},
            {"key":"ActiveEffectLike","path":"system.skills.survival.rank","mode":"upgrade","value":2},
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}]}}),
        );
        let bindings = proficiency_evidence(&owner).bindings();
        let proof = award_skills(&owner, 2);
        assert_eq!(bindings.len(), expected, "{tail}");
        assert_eq!(proof.fixed.len(), expected, "{tail}");
        assert!(
            proof
                .fixed
                .iter()
                .any(|p| matches!(&p.subject,ProficiencySubject::Skill{name} if name=="Survival"))
        );
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn a_conditional_sense_cannot_become_unrestricted_on_drift() {
    let raw: Value = serde_json::from_slice(
        &std::fs::read(pin().join("feats/class/barbarian/level-6/nocturnal-senses.json")).unwrap(),
    )
    .unwrap();
    let changes = |src| capability_steps(&record("feats-srd", src));
    assert_eq!(changes(raw.clone()).len(), 1);
    let mut moved = raw.clone();
    moved["system"]["subfeatures"]["senses"] = json!({"darkvision":{}});
    assert!(changes(moved.clone()).is_empty());
    moved["system"]["rules"].as_array_mut().unwrap().pop();
    assert!(changes(moved).is_empty());

    let mut changed = raw.clone();
    changed["system"]["rules"][1]
        .as_object_mut()
        .unwrap()
        .remove("predicate");
    assert!(changes(changed).is_empty());
    let mut changed = raw;
    changed["system"]["description"]["value"] = json!("Changed");
    changed["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"Sense","selector":"low-light-vision"}));
    let independent = changes(changed);
    assert_eq!(independent.len(), 1);
    assert!(matches!(
        &independent[0],
        (atlas_domain::Advancement::Capability(_), None)
    ));
}

#[test]
fn alternative_sense_sources_cannot_bypass_the_reviewed_target() {
    use atlas_domain::{Advancement, Capability, CapabilityGuard};
    let mut raw = json!({
        "_id":"k0NNa5Ko4XhDdBYB","name":"Nocturnal Senses","type":"feat","system":{
            "description":{"value":"<p>While raging, if you have low-light vision you gain darkvision, and if you have scent the range of your imprecise scent increases to 60 feet.</p>"},
            "rules":[
                {"key":"Sense","selector":"scent","range":60,"acuity":"imprecise","predicate":["self:effect:rage"]},
                {"key":"Sense","selector":"low-light-vision","predicate":["self:effect:rage"]},
                {"key":"Sense","selector":"darkvision","predicate":["self:effect:rage"]}
            ]
        }
    });
    let changes = |src| capability_steps(&record("feats-srd", src));
    let initial = changes(raw.clone());
    assert_eq!(initial.len(), 2);
    let Advancement::Capability(other) = &initial[0].0 else {
        panic!()
    };
    assert_eq!(
        other.target,
        Capability::Sense {
            sense: "low-light-vision".into()
        }
    );
    assert_eq!(
        initial[0].1,
        Some(CapabilityGuard::Restriction {
            text: "Only while raging.".into()
        })
    );
    let independent = &initial[..1];
    raw["system"]["subfeatures"]["senses"] = json!({"darkvision":{}});
    // Duplicate, unsupported rule alongside an ordinary subfeature, then
    // relocation to a subfeature that cannot establish the rage predicate.
    assert_eq!(changes(raw.clone()), independent);
    raw["system"]["rules"][2]["predicate"] = json!(["unsupported"]);
    assert_eq!(changes(raw.clone()), independent);
    raw["system"]["rules"].as_array_mut().unwrap().pop();
    assert_eq!(changes(raw), independent);
}

#[test]
fn a_rejected_sense_rule_contests_only_its_own_target() {
    use atlas_domain::{Advancement, Capability};
    let source = record(
        "feats-srd",
        json!({
            "_id":"VisionTraining01","name":"Sight","type":"feat","system":{
                "subfeatures":{"senses":{"darkvision": {}, "low-light-vision": {}}},
                "rules":[{"key":"Sense", "selector":"darkvision", "force":"invalid"}]
            }
        }),
    );
    let rows = capabilities(&source);
    let [Advancement::Capability(vision)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(
        vision.target,
        Capability::Sense {
            sense: "low-light-vision".into()
        }
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn a_narrower_vision_exclusion_requires_its_citation_and_matching_flags() {
    use atlas_domain::{Advancement, Capability};
    let raw: Value = serde_json::from_slice(
        &std::fs::read(pin().join("feats/archetype/oatia-skysage/stargazers-eyes.json")).unwrap(),
    )
    .unwrap();
    let target = Capability::Sense {
        sense: "low-light-vision".into(),
    };
    let low_light = |src| {
        capabilities(&record("feats-srd", src))
            .into_iter()
            .find_map(|effect| match effect {
                Advancement::Capability(c) if c.target == target => Some(c),
                _ => None,
            })
    };
    let text = raw["system"]["description"]["value"].as_str().unwrap();
    let clause = low_light(raw.clone()).unwrap().written.unwrap();
    assert!(text.contains(&clause));
    for body in [
        text.replace("don't", "do not"),
        format!("{text}<p>{clause}</p>"),
    ] {
        let mut changed = raw.clone();
        changed["system"]["description"]["value"] = json!(body);
        assert!(low_light(changed).is_none());
    }
    for flag in ["ancestry", "llv", "second"] {
        let mut changed = raw.clone();
        let enabled =
            &mut changed["system"]["subfeatures"]["senses"]["darkvision"]["special"][flag];
        *enabled = json!(!enabled.as_bool().unwrap());
        assert!(capabilities(&record("feats-srd", changed)).is_empty());
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn suppression_survives_loss_of_replacement_evidence() {
    use atlas_domain::{Advancement, ChangeOperation};
    let mut raw: Value =
        serde_json::from_slice(&std::fs::read(pin().join("class-features/runelord.json")).unwrap())
            .unwrap();
    let operation = |source| {
        capabilities(&record("classfeatures", source))
            .into_iter()
            .find_map(|change| match change {
                Advancement::Capability(c) if c.field.contains("suppressedFeatures") => {
                    Some(c.operation)
                }
                _ => None,
            })
    };
    assert!(matches!(
        operation(raw.clone()),
        Some(ChangeOperation::Replace { .. })
    ));
    raw["system"]["description"]["value"] = json!("Changed");
    assert_eq!(operation(raw), Some(ChangeOperation::Suppress));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn armor_categories_preserve_source_positions_and_reject_duplicates() {
    use atlas_domain::ClassProficiency::Heavy;
    let mut raw: Value = serde_json::from_slice(
        &std::fs::read(pin().join("feats/general/level-1/armor-proficiency.json")).unwrap(),
    )
    .unwrap();
    let parse = |src| proficiency_evidence(&record("feats-srd", src)).bindings();
    raw["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap()
        .swap(0, 2);
    let rows = parse(raw.clone());
    assert_eq!(rows.len(), 6);
    let heavy = rows
        .iter()
        .find(|row| row.effect.subject == ProficiencySubject::ClassCategory { category: Heavy })
        .unwrap();
    assert_eq!(heavy.effect.option, Some(0));
    raw["system"]["rules"][0]["choices"][1] = raw["system"]["rules"][0]["choices"][0].clone();
    assert!(parse(raw).is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn both_speed_paths_require_their_complete_passages() {
    use atlas_domain::{Advancement, ChangeOperation};
    let mut raw: Value = serde_json::from_slice(
        &std::fs::read(pin().join("feats/ancestry/gremlin/level-5/sea-gremlin.json")).unwrap(),
    )
    .unwrap();
    let text = raw["system"]["description"]["value"]
        .as_str()
        .unwrap()
        .to_owned();
    for evidence in [
        "If you're a fuath,",
        "If you have the haniver gremlin heritage,",
    ] {
        raw["system"]["description"]["value"] = json!(text.replace(evidence, "Instead,"));
        let rows = capabilities(&record("feats-srd", raw.clone()));
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(&rows[0],Advancement::Capability(c) if c.operation==ChangeOperation::SpeedFloor {feet:15})
        );
    }
}
