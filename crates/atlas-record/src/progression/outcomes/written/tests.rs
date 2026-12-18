use super::*;
use crate::progression::tests::record;
use serde_json::json;

fn source(text: &str, rules: serde_json::Value) -> serde_json::Value {
    json!({"_id":"OtherFixture0001","name":"Other fixture","type":"feat","system":{
        "description":{"value":format!("<p>{text}</p>")},"rules":rules,"actionType":{"value":"passive"},
        "traits":{"value":["archetype","dedication"]},"level":{"value":2},"category":"class"
    }})
}

fn read(v: serde_json::Value) -> ProficiencyEvidence {
    proficiency_evidence(&record("feats-srd", v))
}
fn written(text: &str) -> Vec<ProficiencyOutcome> {
    read(source(text, json!([]))).bindings()
}

#[test]
fn whole_clauses_preserve_joint_training_both_guard_and_restricted_fallback() {
    let paired = written(
        "You become trained in Society and in Fishing Lore; if you were already trained in either, you become an expert in that skill instead.",
    );
    assert_eq!(paired.len(), 4);
    for row in paired {
        assert_eq!(row.selection, Automatic);
        assert_eq!(
            row.activation,
            Some(prior(
                &row.subject,
                GrantComparison::Exact,
                row.rank.preceding()
            ))
        );
    }
    let both = written(
        "You become trained in either Thievery or Medicine; if you were already trained in both these skills, you become an expert in one of them instead.",
    );
    assert_eq!(both.len(), 4);
    for row in both {
        assert_eq!(row.selection, Named);
        assert_eq!(
            matches!(&row.eligibility,Some(OutcomeCondition::All(c)) if c.len()==2),
            row.rank == Expert
        );
    }
    let extra = written(
        "You become trained in Medicine and Religion. If you are already trained in one or both of these skills, you become an expert in that skill. If you are already an expert in both skills, you become trained in a skill of your choice.",
    );
    assert_eq!(extra.len(), 18);
    for row in extra.iter().filter(|r| r.selection == Open) {
        assert!(matches!(&row.availability,Some(OutcomeCondition::All(c)) if c.len()==2));
        assert_ne!(row.subject, named_skill("Medicine").unwrap());
        assert_ne!(row.subject, named_skill("Religion").unwrap());
    }
}

#[test]
fn prose_supplements_only_the_checked_choice_and_retains_real_coordinates() {
    let text = "You become trained in your choice of Medicine or Athletics; if you were already trained in that skill, you become an expert instead.";
    let mut v = source(
        text,
        json!([
            {"key":"ChoiceSet","flag":"training","choices":[{"value":"athletics"},{"value":"medicine"}]},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.training}.rank","value":1}
        ]),
    );
    let e = read(v.clone());
    assert_eq!(e.bindings().len(), 4);
    for row in e.bindings() {
        assert_eq!(row.producer, Some(0));
        assert_eq!(
            row.option,
            Some(usize::from(row.subject == named_skill("Medicine").unwrap()))
        );
        assert_eq!(
            row.eligibility,
            Some(prior(
                &row.subject,
                GrantComparison::Exact,
                row.rank.preceding()
            ))
        );
        assert_eq!(row.written.as_deref(), Some(text));
    }
    v["system"]["rules"][0]["choices"][0]["value"] = json!("religion");
    v["system"]["rules"].as_array_mut().unwrap().push(json!({
        "key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":1
    }));
    let mismatch = read(v.clone());
    assert_eq!(
        mismatch.diagnostics,
        vec![ProficiencyDiagnostic {
            field: "/system/rules/1".into(),
            reason: ProficiencyIssue::Conflict,
        }]
    );
    assert_eq!(mismatch.bindings().len(), 2);
    let matched = &mismatch.bindings()[0];
    assert_eq!(matched.subject, named_skill("Medicine").unwrap());
    assert_eq!(matched.selection, Named);
    assert_eq!((matched.producer, matched.option), (Some(0), Some(1)));
    assert_eq!(
        mismatch.bindings()[1].subject,
        named_skill("Survival").unwrap()
    );
    assert!(mismatch.bindings().iter().all(|r| r.rank == Trained));
    v["system"]["rules"][0]["choices"][0]["value"] = json!("athletics");
    let valid = read(v.clone());
    assert_eq!(valid.bindings().len(), 5);
    assert!(valid.diagnostics.is_empty());
    v["system"]["rules"][0]["choices"][0]["predicate"] = json!(["skill:athletics:rank:0"]);
    assert!(read(v).bindings().iter().all(|r| r.rank == Trained));
}

#[test]
fn conflicting_or_unsupported_skill_does_not_hide_independent_training() {
    let text = "You become trained in Society and in Fishing Lore; if you were already trained in either, you become an expert in that skill instead.";
    for mode in ["upgrade", "override"] {
        let e = read(source(
            text,
            json!([{
                "key":"ActiveEffectLike","mode":mode,"path":"system.skills.society.rank","value":3
            }]),
        ));
        assert_eq!(e.bindings().len(), 2);
        assert!(
            e.bindings()
                .iter()
                .all(|r| r.subject == subject("Fishing Lore").unwrap())
        );
        assert_eq!(e.diagnostics.len(), 1);
        assert_eq!(e.diagnostics[0].field, "/system/rules/0");
    }
}

#[test]
fn transfer_to_other_subjects_preserves_choice_scope_and_co_grants() {
    let open = written(
        "You become trained in one skill of your choice, or expert in a skill of your choice in which you were trained.",
    );
    assert_eq!(open.len(), STANDARD_SKILLS.len() * 2);
    assert!(
        open.iter()
            .all(|row| row.selection == Open && row.producer.is_none())
    );
    let mut doc = source(
        "You become trained in two Lore skills, each about a specific type of undead, or become an expert if you were already trained.",
        json!([]),
    );
    assert!(read(doc.clone()).grants.is_empty());
    doc["_id"] = json!("pPA2YF6Dal0PClWA");
    let lore = read(doc).bindings();
    assert_eq!(lore.len(), 4);
    for row in lore {
        assert_eq!(
            row.subject,
            Subject::SkillGroup {
                group: SkillGroup::UndeadLore
            }
        );
        assert!(matches!(
            row.decision,
            Some(ProficiencyDecision::Pick {
                position: 1 | 2,
                count: 2
            })
        ));
    }
    let choices = written(
        "When you take this dedication, choose Athletics, Nature, or Religion. You become trained in that skill, or you become expert if you were already trained.",
    );
    assert_eq!(choices.len(), 6);
    assert!(
        choices
            .iter()
            .all(|row| row.selection == Named && row.option.is_some() && row.producer.is_none())
    );
    let independent = written(
        "Regardless of your choice, you also either become trained in Stealth or Medicine, or an expert in one of these skills if you are already trained in both.",
    );
    assert_eq!(independent.len(), 4);
    assert!(
        independent
            .iter()
            .filter(|row| row.rank == Expert)
            .all(|row| matches!(&row.eligibility, Some(OutcomeCondition::All(c)) if c.len() == 2))
    );
    let mixed = written(
        "You become trained in either Medicine or Survival and in Fishing Lore; if you were already trained in the skill, you become an expert instead.",
    );
    assert_eq!(mixed.len(), 5);
    assert!(
        mixed
            .iter()
            .all(|row| row.rank == Trained || matches!(row.subject, Subject::Skill { .. }))
    );
}

#[test]
fn no_prose_promotion_from_wrong_context_or_ambiguous_choice() {
    let text = "You become trained in Medicine; if you were already trained, you become an expert instead.";
    assert_eq!(written(text).len(), 2);
    for near in [
        format!("Only while you wear this: {text}"),
        text.replace("You become", "Your ally becomes"),
        text.replace("instead.", "instead, until tomorrow."),
        text.replace("were already", "were never"),
        format!("{text} This benefit lasts for one hour."),
        format!("{text} It expires tomorrow."),
        format!("{text} Your proficiency returns to normal in the morning."),
        "You become trained in two Lore skills, or become an expert if you were already trained.".into(),
        "When you take this dedication, choose Athletics, Nature, or Religion. You become trained in that skill, or you become expert if you have a blessing.".into(),
        "You become trained in either Medicine or Survival; if you were already trained in neither, you become an expert in one of them instead.".into(),
        text.replace("Medicine", "Medicine or Medicine"),
        text.replace("Medicine", "Medicine and two other skills"),
    ] {
        assert!(written(&near).is_empty(), "{near}");
    }
    let mut action = source(text, json!([]));
    action["system"]["actionType"]["value"] = json!("action");
    assert!(read(action).bindings().is_empty());
}

#[test]
fn lore_picks_keep_their_selections_across_stages() {
    let text = "Pick two of the following Lore skills: Engineering Lore, Explosive Lore, or Firearm Lore. At 2nd level, you gain expert proficiency in these Lore skills; at 7th level, you gain master proficiency in these Lore skills; and at 15th level, you gain legendary proficiency in them.";
    let named = |s: &str| {
        let mut doc = source(s, json!([]));
        doc["_id"] = json!("qvxHGcOUYVG7Tqt4");
        read(doc).bindings()
    };
    let rows = named(text);
    assert_eq!(rows.len(), 18);
    for option in 0..3 {
        for pick in [1, 2] {
            let stages = rows
                .iter()
                .filter(|row| row.option == Some(option) && row.pick() == Some(pick))
                .map(|row| (row.level, row.rank))
                .collect::<Vec<_>>();
            assert_eq!(
                stages,
                [
                    (Some(2), Expert),
                    (Some(7), ProficiencyRank::Master),
                    (Some(15), ProficiencyRank::Legendary)
                ]
            );
        }
    }
    assert!(named(&text.replace("Firearm", "Engineering")).is_empty());
    assert!(named(&text.replace("2nd", "6th")).is_empty());
}

fn pinned(path: &str) -> serde_json::Value {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
        .join("packs/pf2e/feats");
    serde_json::from_slice(&std::fs::read(root.join(format!("{path}.json"))).unwrap()).unwrap()
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_paired_choices_retain_the_source_error_and_other_grants() {
    let mut v = pinned("class/commander/level-8/officers-education");
    let e = read(v.clone());
    assert_eq!(e.bindings().len(), 48);
    assert!(e.diagnostics.iter().any(|d| d.field == "/system/rules/1"));
    assert_eq!(
        e.bindings().iter().filter(|r| r.pick() == Some(1)).count(),
        16
    );
    assert_eq!(
        e.bindings().iter().filter(|r| r.pick() == Some(2)).count(),
        16
    );
    assert_eq!(e.bindings().iter().filter(|r| r.rank == Expert).count(), 16);
    v["system"]["rules"][0]["choices"]["predicate"] = json!(["skill:{choice|value}:rank:1"]);
    assert_eq!(read(v).bindings().len(), 32);
    assert_eq!(
        read(pinned("ancestry/dwarf/level-1/dongun-education"))
            .bindings()
            .len(),
        18
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_dedication_clauses_yield_guarded_expertise() {
    for (path, expected) in [
        ("bright-lion/bright-lion", 3),
        ("butterfly-blade/butterfly-blade", 2),
        ("demolitionist/demolitionist", 1),
        ("firework-technician/firework-technician", 1),
        ("hellknight/level-2/hellknight", 1),
        ("jalmeri-heavenseeker/jalmeri-heavenseeker", 2),
        ("kitharodian-actor/kitharodian-actor", 2),
        ("lastwall-sentry/lastwall-sentry", 2),
        ("lion-blade/lion-blade", 2),
        ("living-monolith/living-monolith", 1),
        ("magaambyan-attendant/magaambyan-attendant", 2),
        ("magic-warrior/magic-warrior", 2),
        ("nantambu-chime-ringer/nantambu-chime-ringer", 2),
        ("oozemorph/oozemorph", 2),
        ("ostilli-host/ostilli-host", 1),
        ("pathfinder-agent/pathfinder-agent", 17),
        ("student-of-perfection/student-of-perfection", 3),
        ("turpin-rowe-lumberjack/turpin-rowe-lumberjack", 2),
        ("undead-slayer/undead-slayer", 2),
        ("blackjacket/blackjacket", 1),
        ("field-propagandist/level-2/field-propagandist", 1),
        ("hedge-mage/level-2/hedge-mage", 4),
        ("pure-legion-enforcer/level-6/pure-legion-enforcer", 2),
    ] {
        let e = read(pinned(&format!("archetype/{path}-dedication")));
        let bound = e.bindings();
        let experts = bound
            .iter()
            .filter(|r| r.rank == Expert && r.written.is_some())
            .collect::<Vec<_>>();
        assert_eq!(experts.len(), expected, "{path}: {:?}", e.diagnostics);
        for row in experts {
            assert!(
                row.activation.is_some() || row.eligibility.is_some(),
                "{path}"
            );
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_richer_rules_keep_their_predicates_and_independent_co_grants() {
    for (path, count) in [
        ("aldori-duelist/level-2/aldori-duelist-dedication", 4),
        ("red-mantis-assassin/red-mantis-assassin-dedication", 2),
    ] {
        let e = read(pinned(&format!("archetype/{path}")));
        let bound = e.bindings();
        let structured = bound
            .iter()
            .filter(|r| matches!(r.subject, Subject::Skill { .. }))
            .collect::<Vec<_>>();
        assert_eq!(structured.len(), count, "{path}");
        for (i, row) in structured.into_iter().enumerate() {
            assert_eq!((row.producer, row.option), (Some(0), Some(i)));
            assert!(row.eligibility.is_some());
            assert!(row.written.is_none());
        }
        assert!(
            !e.diagnostics
                .iter()
                .any(|d| d.reason == ProficiencyIssue::Conflict)
        );
        if count == 2 {
            assert_eq!(
                e.bindings()
                    .iter()
                    .filter(
                        |r| r.subject == subject("Assassin Lore").unwrap() && r.written.is_some()
                    )
                    .count(),
                2
            );
        }
    }
}

#[test]
fn two_choices_in_one_field_remain_independent() {
    let text = "You become trained in either Thievery or Medicine; if you were already trained in both these skills, you become an expert in one of them instead. You become trained in either Arcana or Nature; if you were already trained in both these skills, you become an expert in one of them instead.";
    let evidence = read(source(text, json!([])));
    let grants = evidence.grants;
    let diagnostics = evidence.diagnostics;
    assert_eq!(diagnostics, vec![]);
    assert_eq!(grants.len(), 2);
    assert_ne!(grants[0].key, grants[1].key);
    assert!(
        grants
            .iter()
            .all(|g| g.alternatives[0].picks == 1 && g.alternatives[0].effects.len() == 4)
    );
}

#[test]
fn whole_rank_paths_bind_only_the_authored_options() {
    let mut rules = json!([
        {"key":"ChoiceSet","flag":"study","choices":[
           {"value":"system.skills.nature.rank","label":"Nature"},
           {"value":"system.skills.arcana.rank","label":"Arcana"}]},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"{item|flags.system.rulesSelections.study}","value":1}
    ]);
    let e = read(source("Choose a subject.", rules.clone()));
    assert_eq!(e.grants.len(), 1);
    assert_eq!(e.grants[0].alternatives[0].picks, 1);
    let bound = e.bindings();
    assert_eq!(bound.len(), 2);
    for (i, name) in ["Nature", "Arcana"].into_iter().enumerate() {
        assert_eq!(bound[i].subject, named_skill(name).unwrap());
        assert_eq!((bound[i].producer, bound[i].option), (Some(0), Some(i)));
    }
    rules[0]["choices"][0]["value"] = json!("system.skills.nature.mod");
    assert!(read(source("Choose a subject.", rules)).grants.is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn audited_missing_grants_and_conflicting_witnesses() {
    let xun = read(pinned(
        "archetype/golden-league-xun/golden-league-xun-dedication",
    ));
    assert_eq!(xun.grants.len(), 1);
    let pair = &xun.grants[0];
    assert_eq!(pair.alternatives.len(), 2);
    assert!(pair.alternatives.iter().all(|a| a.picks == 2 && a.distinct));
    assert!(pair.alternatives[0].replacement.is_none());
    assert!(
        pair.alternatives[0]
            .effects
            .iter()
            .all(|b| b.effect.selection == Named)
    );
    assert!(
        pair.alternatives[1]
            .effects
            .iter()
            .all(|b| b.effect.selection == Open)
    );
    assert_eq!(
        pair.alternatives[1].replacement.as_ref().unwrap().scope,
        ReplacementScope::Whole
    );
    for pos in 1..=2 {
        let mut named = Vec::new();
        let mut alternatives = 0;
        for b in pair
            .branches()
            .map(|(_, b)| b)
            .filter(|b| b.effect.pick() == Some(pos))
        {
            assert_eq!(b.effect.rank, Expert);
            if let Subject::Skill { name } = &b.effect.subject {
                named.push(name.as_str());
            } else {
                alternatives += 1;
                assert_eq!(b.effect.members.len(), 12);
                assert!(
                    pair.alternatives[1]
                        .replacement
                        .as_ref()
                        .unwrap()
                        .condition
                        .contains("already an expert")
                );
                assert_eq!(
                    b.effect.eligibility,
                    Some(prior(
                        &b.effect.subject,
                        GrantComparison::Exact,
                        Ranked(Trained)
                    ))
                );
            }
        }
        assert_eq!(named, ["Athletics", "Deception", "Intimidation", "Stealth"]);
        assert_eq!(alternatives, 1);
    }
    let soul = read(pinned("ancestry/versatile-heritages/dhampir/old-soul"));
    assert_eq!(soul.grants.len(), 1);
    assert_eq!(soul.grants[0].alternatives[0].picks, 2);
    assert_eq!(soul.grants[0].alternatives[0].effects.len(), 2);
    assert_eq!(soul.bindings().len(), 32);
    let ice = read(pinned("archetype/pactbound-initiate/ice-crafter")).bindings();
    assert_eq!(ice.len(), 2);
    for (p, rank) in ice.iter().zip([Trained, Expert]) {
        assert_eq!(p.subject, named_skill("Crafting").unwrap());
        assert_eq!(p.rank, rank);
        assert_eq!(
            p.activation,
            Some(prior(&p.subject, GrantComparison::Exact, rank.preceding()))
        );
    }
    let driving = read(pinned("archetype/trick-driver/trick-driver-dedication")).bindings();
    assert_eq!(driving.len(), 3);
    for (p, (rank, level)) in driving.iter().zip([
        (Expert, None),
        (ProficiencyRank::Master, Some(7)),
        (ProficiencyRank::Legendary, Some(15)),
    ]) {
        assert_eq!(
            p.subject,
            Subject::Lore {
                name: "Driving Lore".into()
            }
        );
        assert_eq!((p.rank, p.level), (rank, level));
    }
    let original = pinned("ancestry/versatile-heritages/talos/gildedsoul");
    let e = read(original.clone());
    assert_eq!(e.grants.len(), 1);
    assert_eq!(e.grants[0].branches().count(), 3);
    assert!(
        e.grants[0].alternatives[1]
            .replacement
            .as_ref()
            .unwrap()
            .condition
            .contains("automatically become trained in both")
    );
    for (path, value) in [
        ("/system/rules/1/value", json!(2)),
        (
            "/system/rules/0/choices/0/value",
            json!("system.skills.arcana.rank"),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(path).unwrap() = value;
        let e = read(changed);
        assert!(e.grants.is_empty());
        assert!(
            e.diagnostics
                .iter()
                .any(|d| d.reason == ProficiencyIssue::Conflict)
        );
    }
}

#[test]
fn automatic_training_substitutes_one_affected_award_only() {
    let text = "You become trained in Athletics and Thievery. If you would automatically become trained in one of those skills, you instead become trained in a skill of your choice.";
    let e = read(source(text, json!([])));
    let unrelated = read(source(
        text,
        json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":99}]),
    ));
    assert!(!unrelated.diagnostics.is_empty());
    assert_eq!(e.grants, unrelated.grants);
    let [grant] = e.grants.as_slice() else {
        panic!()
    };
    let [base, replacement] = grant.alternatives.as_slice() else {
        panic!()
    };
    assert_eq!(base.picks, 0);
    assert_eq!(base.effects.len(), 2);
    assert_eq!(replacement.picks, 1);
    assert_eq!(
        replacement.replacement.as_ref().unwrap().scope,
        ReplacementScope::Affected
    );
    let [pick] = replacement.effects.as_slice() else {
        panic!()
    };
    assert_eq!(pick.effect.members.len(), 14);
    assert!(
        pick.effect
            .members
            .iter()
            .all(|m| !matches!(m.name.as_str(), "Athletics" | "Thievery"))
    );
    assert!(pick.effect.availability.is_none());
    for invalid in [
        text.replace("would automatically become", "were already"),
        text.replace("of your choice.", "of your choice for one day."),
        text.replace("Athletics and Thievery", "one of Athletics or Thievery"),
        text.replace("You become", "Your companion becomes"),
    ] {
        assert!(written(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn single_replacement_binds_only_to_the_referenced_skill() {
    let rules = json!([
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.medicine.rank","value":1},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.religion.rank","value":1}
    ]);
    let text = "You become trained in Medicine. If you automatically become trained in Medicine, you become trained in another skill of your choice.";
    let e = read(source(text, rules.clone()));
    assert_eq!(e.grants.len(), 2);
    let g = e.grants.iter().find(|g| g.alternatives.len() == 2).unwrap();
    assert_eq!(
        g.alternatives[0].effects[0].effect.subject,
        named_skill("Medicine").unwrap()
    );
    assert_eq!(g.alternatives[1].effects[0].effect.members.len(), 15);
    for next in [
        "You know the Fey language.",
        "You can ignore difficult terrain.",
        "When you Demoralize a foe, you gain a bonus.",
    ] {
        let next = read(source(&format!("{text} {next}"), rules.clone()));
        assert_eq!(next.grants, e.grants);
    }
    let wrong = read(source(&text.replace("Medicine,", "Deception,"), rules));
    assert_eq!(wrong.bindings().len(), 2);
}

#[test]
fn direct_expertise_and_replacement_keep_both_rank_conditions() {
    let text = "You become an expert in Nature, or in another trained skill if you were already expert in Nature.";
    let e = read(source(text, json!([])));
    let rows = e.bindings();
    assert_eq!(rows.len(), 16);
    assert_eq!(e.grants[0].alternatives.len(), 2);
    let nature = named_skill("Nature").unwrap();
    for p in rows {
        assert_eq!(p.rank, Expert);
        assert!(p.increase_from().is_none());
        if p.subject != nature {
            assert_eq!(
                p.availability,
                Some(prior(&nature, GrantComparison::AtLeast, Ranked(Expert)))
            );
            assert_eq!(
                p.eligibility,
                Some(prior(&p.subject, GrantComparison::Exact, Ranked(Trained)))
            );
        } else {
            assert_eq!(p.selection, OutcomeSelection::Fixed);
        }
    }
    for invalid in [
        "Your familiar becomes an expert in Nature.",
        "If you become an expert in Nature, your bonus increases.",
        "You become an expert in Nature until dawn.",
        "You become an expert in Nature. You lose this proficiency at the end of your turn.",
        "You become an expert in Nature and can use it for 1 minute.",
        "You become an expert in Nature. This lasts for one day.",
        "You become an expert in Nature. You gain this proficiency only until your next daily preparations.",
        "You become an expert in Nature. You gain this proficiency only while raging.",
        "You become an expert in Nature. You can use this proficiency only to Recall Knowledge.",
        "You become an expert in Nature, or in another trained skill if you were already expert in Medicine.",
        "You become an expert in Nature and can use it while in your favored terrain.",
        "You attempt a check as if you were an expert in Nature.",
        "“You become an expert in Nature.”",
    ] {
        assert!(written(invalid).is_empty(), "{invalid}");
    }
    for next in [
        "Whenever you roll a critical success, you gain a bonus.",
        "You cast spells and gain the Cast a Spell activity.",
    ] {
        let e = read(source(
            &format!("You become an expert in Nature and Survival. {next}"),
            json!([
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":2},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":2}
            ]),
        ));
        assert_eq!(e.grants.len(), 1);
        assert_eq!(e.grants[0].alternatives[0].picks, 0);
        assert_eq!(e.grants[0].alternatives[0].effects.len(), 2);
    }
    let pair = written("You become an expert in Nature and Survival.");
    assert_eq!(pair.len(), 2);
    assert!(
        pair.iter()
            .all(|p| p.rank == Expert && p.selection == OutcomeSelection::Fixed)
    );
    let lore = written("You gain expert proficiency in Astronomy Lore.");
    assert_eq!(lore[0].subject, subject("Astronomy Lore").unwrap());
}

#[test]
fn written_increases_match_the_prompt_regardless_of_option_order() {
    let rules = json!([
        {"key":"ChoiceSet","flag":"skill","choices":[{"value":"athletics","predicate":["skill:athletics:rank:1"]},{"value":"medicine","predicate":["skill:medicine:rank:1"]}]},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.{item|flags.system.rulesSelections.skill}.rank","value":2},
        {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.thievery.rank","value":2}
    ]);
    let text = "You increase your proficiency from trained to expert in Thievery and in one of the following: Medicine or Athletics. Many feats from this archetype involve swearing specific pacts.";
    let e = read(source(text, rules.clone()));
    let rows = e.bindings();
    assert_eq!(e.grants.len(), 1);
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|p| p.increase_from() == Some(Ranked(Trained)))
    );
    assert_eq!(
        rows.iter()
            .find(|p| p.subject == named_skill("Athletics").unwrap())
            .unwrap()
            .option,
        Some(0)
    );
    assert_eq!(
        rows.iter()
            .filter(|p| p.selection == OutcomeSelection::Fixed)
            .count(),
        1
    );
    let mismatch = read(source(&text.replace("Medicine", "Nature"), rules));
    assert!(
        mismatch
            .bindings()
            .iter()
            .all(|p| p.increase_from().is_none())
    );
    let pair = written(
        "Increase your proficiency rank in one of Arcana, Nature, or Medicine from expert to master and in another from trained to expert.",
    );
    assert_eq!(pair.len(), 6);
    assert!(
        pair.iter()
            .all(|p| p.increase_from().is_some() && p.pick().is_some())
    );
}

#[test]
fn direct_expert_evidence_preserves_a_single_schedule_and_rejects_partial_pairs() {
    let rules = json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.arcana.rank","value":"ternary(gte(@actor.level,15),4,ternary(gte(@actor.level,7),3,2))"}]);
    let evidence = read(source("You become an expert in Arcana.", rules));
    let [grant] = evidence.grants.as_slice() else {
        panic!("{evidence:?}")
    };
    assert_eq!(
        grant
            .branches()
            .map(|(_, b)| b.effect.level)
            .collect::<Vec<_>>(),
        [None, Some(7), Some(15)]
    );
    let guarded = json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.arcana.rank","value":1}]);
    let evidence = read(source(
        "You become an expert in Society and Arcana.",
        guarded,
    ));
    assert!(evidence.bindings().iter().all(|p| p.rank == Trained));
}

#[test]
fn limited_action_does_not_hide_a_separate_fixed_training_award() {
    let text = "You gain the trained proficiency rank in Athletics. If you would automatically become trained in Athletics, you instead become trained in a skill of your choice.</p><p>You become an expert in Nature.";
    let mut feat = source(
        text,
        json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","value":1}]),
    );
    feat["system"]["frequency"] = json!({"max":1,"per":"day","value":1});
    let rows = read(feat.clone()).bindings();
    assert_eq!(rows.len(), 16);
    assert!(rows.iter().all(|p| p.rank == Trained));
    feat["system"]["rules"] = json!([]);
    assert!(read(feat).grants.is_empty());
}

#[test]
fn restrictions_do_not_leak_across_independent_awards() {
    let mut action = source(
        "For one minute, you recall your past. You also become trained in Warfare Lore.",
        json!([]),
    );
    action["system"]["actionType"]["value"] = json!("action");
    assert!(read(action.clone()).grants.is_empty());
    action["system"]["actionType"]["value"] = json!("passive");
    action["system"]["frequency"] = json!({"max":1,"per":"day","value":1});
    assert!(read(action).grants.is_empty());
    let text = "You become trained in Athletics and Thievery. If you would automatically become trained in one of those skills, you instead become trained in a skill of your choice. Only during combat. If you're trained in Thievery, you also gain the @UUID[Compendium.pf2e.feats-srd.Item.Survey] skill feat.";
    assert!(!written(text).iter().any(|p| p.selection == Open));
}

#[test]
fn prior_training_substitutes_the_named_skill_only() {
    for (prefix, condition) in [
        (
            "You become trained in Nature; if you were",
            "instead become trained in a skill of your choice",
        ),
        (
            "You are trained in Nature. If you are",
            "become trained in another skill of your choice",
        ),
        (
            "You're trained in Nature. If you're",
            "become trained in a skill of your choice instead",
        ),
    ] {
        let text = format!("{prefix} already trained in Nature, you {condition}.");
        let e = read(source(
            &text,
            json!([
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","value":1}
            ]),
        ));
        let g = e
            .grants
            .iter()
            .find(|g| g.alternatives.len() == 2)
            .unwrap_or_else(|| panic!("{text}"));
        let substitute = &g.alternatives[1];
        assert_eq!(
            substitute.replacement.as_ref().unwrap().scope,
            ReplacementScope::Whole
        );
        let original = named_skill("Nature").unwrap();
        assert_eq!(g.alternatives[0].effects[0].effect.subject, original);
        assert_eq!(e.grants.len(), 2);
        assert_eq!(substitute.effects[0].effect.members.len(), 15);
        for row in substitute.effects[0].outcomes() {
            assert_ne!(row.subject, original);
            assert_eq!(
                row.availability,
                Some(prior(&original, GrantComparison::AtLeast, Ranked(Trained)))
            );
        }
    }
    let text = "You become trained in Nature. If you're already trained in Nature, you instead become trained in a skill of your choice.";
    for bad in [
        text.replace("You become", "Your companion becomes"),
        text.replace("trained in Nature,", "trained in Deception,"),
        text.replace("you instead", "you also"),
        text.replace("of your choice.", "of your choice for a day."),
        text.replace(
            "of your choice.",
            "of your choice. You gain this proficiency only during combat.",
        ),
    ] {
        let e = read(source(
            &bad,
            json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":1}]),
        ));
        assert!(!e.bindings().iter().any(|s| s.selection == Open), "{bad}");
    }
    let e = read(source(
        text,
        json!([
          {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":1},
          {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":1}
        ]),
    ));
    assert!(!e.bindings().iter().any(|s| s.selection == Open));
}

#[test]
fn distinct_increases_ignore_unrelated_rules_only() {
    let text = "Increase your proficiency rank in one of Arcana, Nature, Occultism, or Religion from expert to master and in another from trained to expert. You gain a skill feat associated with each of the skills you chose.";
    for rank in [1, 8] {
        let e = read(source(
            text,
            json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":rank}]),
        ));
        let pair = e
            .grants
            .iter()
            .find(|g| g.alternatives[0].picks == 2)
            .unwrap();
        assert_eq!(pair.alternatives[0].effects.len(), 8);
        assert_eq!(e.grants.len(), if rank == 1 { 2 } else { 1 });
    }
    let e = read(source(
        text,
        json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.nature.rank","value":8}]),
    ));
    assert!(e.grants.is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_prior_training_checks_the_original_subject() {
    for (path, name) in [
        (
            "ancestry/fleshwarp/level-5/transposable-compliance",
            "Medicine",
        ),
        ("ancestry/kobold/level-1/snare-setter", "Crafting"),
        ("ancestry/ratfolk/level-1/skull-creeper", "Intimidation"),
        (
            "ancestry/versatile-heritages/duskwalker/nosois-mask",
            "Intimidation",
        ),
        (
            "ancestry/versatile-heritages/duskwalker/shokis-argument",
            "Diplomacy",
        ),
        (
            "ancestry/versatile-heritages/nephilim/battleblooded",
            "Intimidation",
        ),
        (
            "ancestry/versatile-heritages/nephilim/beastbrood",
            "Society",
        ),
        (
            "ancestry/versatile-heritages/nephilim/creative-prodigy",
            "Performance",
        ),
        (
            "ancestry/versatile-heritages/nephilim/hellspawn",
            "Deception",
        ),
        ("ancestry/versatile-heritages/nephilim/pitborn", "Athletics"),
        (
            "ancestry/versatile-heritages/nephilim/riftmarked",
            "Occultism",
        ),
        ("ancestry/versatile-heritages/oread/silent-stone", "Stealth"),
        (
            "archetype/alchemist/level-2/alchemist-dedication",
            "Crafting",
        ),
        (
            "archetype/barbarian/level-2/barbarian-dedication",
            "Athletics",
        ),
        ("archetype/juggler/juggler-dedication", "Performance"),
        ("archetype/kineticist/kineticist-dedication", "Nature"),
        ("archetype/magus/magus-dedication", "Arcana"),
        ("archetype/psychic/psychic-dedication", "Occultism"),
        ("archetype/ranger/ranger-dedication", "Survival"),
        ("archetype/spellshot/spellshot-dedication", "Arcana"),
        (
            "archetype/wandering-chef/wandering-chef-dedication",
            "Crafting",
        ),
        ("archetype/wizard/level-2/wizard-dedication", "Arcana"),
        ("ancestry/automaton/level-1/expressive-face", "Diplomacy"),
        (
            "archetype/avenging-runelord/level-12/avenging-runelord-dedication",
            "Arcana",
        ),
        (
            "archetype/guardian/level-2/guardian-dedication",
            "Athletics",
        ),
        (
            "archetype/necromancer/level-2/necromancer-dedication",
            "Occultism",
        ),
    ] {
        let original = named_skill(name).unwrap();
        let e = read(pinned(path));
        let grant = e
            .grants
            .iter()
            .find(|g| {
                g.alternatives.len() == 2
                    && g.alternatives[0]
                        .effects
                        .iter()
                        .any(|b| b.effect.subject == original && b.effect.rank == Trained)
            })
            .unwrap_or_else(|| panic!("{path}"));
        let substitute = &grant.alternatives[1];
        let change = substitute.replacement.as_ref().unwrap();
        assert_eq!(change.scope, ReplacementScope::Whole, "{path}");
        assert_eq!(change.subjects, std::slice::from_ref(&original), "{path}");
        assert_eq!(substitute.effects.len(), 1);
        let choices = substitute.effects[0].outcomes().collect::<Vec<_>>();
        assert_eq!(choices.len(), 15, "{path}");
        let test = prior(&original, GrantComparison::AtLeast, Ranked(Trained));
        assert!(
            choices.iter().all(|p| p.subject != original
                && p.availability.as_ref() == Some(&test)
                && p.rank == Trained
                && p.selection == Open),
            "{path}"
        );
        if path.contains("avenging-runelord") {
            let rows = e.bindings();
            assert!(
                rows.iter()
                    .any(|r| r.subject == original && r.level == Some(14) && r.rank == Expert)
            );
            assert!(!rows.iter().any(|r| r.level == Some(16)));
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_tables_compare_raw_choices_before_applying_printed_awards() {
    use reviewed::evidence::{Rule, SkillCorrection};
    let source = pinned("ancestry/dwarf/level-1/clan-lore");
    let record = record("feats-srd", source.clone());
    let catalog = reviewed::CATALOG.as_ref().unwrap();
    let Rule::SkillLoreTable {
        flag,
        restriction,
        corrections,
    } = &catalog[record.key()].rule
    else {
        panic!()
    };
    let cells = table::printed(
        source["system"]["description"]["value"].as_str().unwrap(),
        flag,
    )
    .unwrap();
    let audit = |doc: &serde_json::Value| {
        let mut expected = cells.clone();
        let mut observed = vec![];
        for choice in doc["system"]["rules"][0]["choices"].as_array()? {
            let id = choice["value"][flag.as_str()].as_str()?;
            if !choice["label"]
                .as_str()?
                .rsplit('.')
                .next()?
                .eq_ignore_ascii_case(id)
            {
                return None;
            }
            let [a, b, _] = expected.remove(id)??;
            for (slot, name) in [("skillOne", a), ("skillTwo", b)] {
                let Subject::Skill { name: original } =
                    named_skill(choice["value"][slot].as_str()?)?
                else {
                    return None;
                };
                let Subject::Skill { name: printed } = name else {
                    return None;
                };
                if original != printed {
                    observed.push(SkillCorrection {
                        option: id.into(),
                        original,
                        printed,
                    });
                }
            }
        }
        observed.sort();
        expected.is_empty().then_some(observed)
    };
    assert_eq!(cells.len(), 12);
    assert_eq!(audit(&source).as_ref(), Some(corrections));
    let check = |doc: &serde_json::Value, count: usize| {
        let e = read(doc.clone());
        let [grant] = e.grants.as_slice() else {
            panic!("expected a single coupled choice")
        };
        let [base, fallback] = grant.alternatives.as_slice() else {
            panic!("missing replacement")
        };
        assert_eq!(base.picks, 1);
        assert_eq!(base.effects.len(), count * 3);
        let change = fallback.replacement.as_ref().unwrap();
        assert_eq!(change.scope, ReplacementScope::Affected);
        assert!(
            change
                .subjects
                .iter()
                .all(|s| matches!(s, Subject::Skill { .. }))
        );
        assert_eq!(fallback.effects[0].outcomes().count(), 16);
        assert!(fallback.effects[0].effect.availability.is_none());
        for branch in base.effects.as_chunks::<3>().0 {
            let first = &branch[0].effect;
            let option = first.option.unwrap();
            let choice = &doc["system"]["rules"][0]["choices"][option];
            let id = choice["value"]["clan"].as_str().unwrap();
            for (b, expected) in branch.iter().zip(cells[id].as_ref().unwrap()) {
                let p = &b.effect;
                assert_eq!(p.subject, *expected, "{id}");
                assert_eq!(p.option, Some(option));
                assert!(p.restrictions.contains(restriction));
                assert!(
                    matches!(&p.decision,Some(ProficiencyDecision::OptionLabel{token,..}) if token==choice["label"].as_str().unwrap())
                );
            }
        }
    };
    check(&source, 12);
    let mut moved = source.clone();
    moved["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap()
        .swap(3, 9);
    assert_eq!(audit(&moved).as_ref(), Some(corrections));
    check(&moved, 12);
    let mut changed = source.clone();
    changed["system"]["rules"][0]["choices"][3]["value"]["skillTwo"] = json!("nature");
    assert_eq!(audit(&changed), Some(vec![]));
    check(&changed, 12);
    changed["system"]["rules"][0]["choices"][3]["value"]["skillTwo"] = json!("medicine");
    assert_ne!(audit(&changed).as_ref(), Some(corrections));
    check(&changed, 12);
    let mut missing = source;
    let entries = missing["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap();
    let extra = entries.remove(3);
    assert_eq!(audit(&missing), None);
    check(&missing, 11);
    let entries = missing["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap();
    entries.extend([extra.clone(), extra]);
    assert_eq!(audit(&missing), None);
    check(&missing, 11);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn inserted_training_does_not_retarget_reviewed_choices() {
    for path in [
        "ancestry/versatile-heritages/naari/molten-wit",
        "archetype/rogue/rogue-dedication",
        "class/commander/level-8/officers-education",
    ] {
        let mut source = pinned(path);
        let old = read(source.clone());
        source["system"]["rules"].as_array_mut().unwrap().insert(1,json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.medicine.rank","value":1}));
        let moved = read(source);
        assert!(
            moved
                .bindings()
                .iter()
                .any(|r| r.subject == named_skill("Medicine").unwrap()
                    && r.field == "/system/rules/1"
                    && r.rank == Trained),
            "{path}"
        );
        let signatures = |e: &ProficiencyEvidence| {
            e.grants
                .iter()
                .filter(|g| g.alternatives.len() > 1 || g.alternatives[0].picks == 2)
                .map(|g| {
                    g.alternatives
                        .iter()
                        .map(|a| {
                            (
                                a.picks,
                                a.replacement.clone(),
                                a.effects
                                    .iter()
                                    .map(|b| b.effect.subject.clone())
                                    .collect::<Vec<_>>(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        assert!(!signatures(&old).is_empty(), "{path}");
        assert_eq!(signatures(&old), signatures(&moved), "{path}");
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn stale_table_witness_only_withholds_the_bound_slots() {
    let mut source = pinned("ancestry/dwarf/level-1/clan-lore");
    source["system"]["rules"].as_array_mut().unwrap().insert(1,json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.survival.rank","value":1}));
    let original = source["system"]["description"]["value"]
        .as_str()
        .unwrap()
        .to_owned();
    for stale in [
        "as determined by your GM",
        ">Skills<",
        "You also become trained in the listed Lore for your clan.",
    ] {
        let changed = original.replace(stale, "changed");
        assert_ne!(changed, original);
        source["system"]["description"]["value"] = json!(changed);
        let rows = read(source.clone()).bindings();
        assert_eq!(rows.len(), 1, "{stale}");
        assert_eq!(rows[0].subject, named_skill("Survival").unwrap());
        assert_eq!(rows[0].field, "/system/rules/1");
        assert!(rows[0].producer.is_none());
    }
}
