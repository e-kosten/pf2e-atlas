use atlas_domain::GuardTest;
use atlas_domain::ProficiencyState::{self, Ranked};
use clauses::subject;
fn prior(s: &Subject, comparison: GrantComparison, rank: ProficiencyState) -> ActivationCondition {
    ActivationCondition::Test(GuardTest::PriorRank {
        subject: s.clone(),
        comparison,
        rank,
    })
}
use super::*;
use crate::progression::tests::record;
use OutcomeSelection::{Fixed, Named, Open};
use ProficiencyRank::{Expert, Trained};
use ProficiencySubject as Subject;
use atlas_domain::ReplacementScope;
use serde_json::json;
fn read(v: serde_json::Value) -> ProficiencyEvidence {
    proficiency_evidence(&record("feats-srd", v))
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
        e.bindings()
            .iter()
            .filter(|r| r.effect.pick() == Some(1))
            .count(),
        16
    );
    assert_eq!(
        e.bindings()
            .iter()
            .filter(|r| r.effect.pick() == Some(2))
            .count(),
        16
    );
    assert_eq!(
        e.bindings()
            .iter()
            .filter(|r| r.effect.rank == Expert)
            .count(),
        16
    );
    v["system"]["rules"][0]["choices"]["predicate"] = json!(["skill:{choice|value}:rank:1"]);
    // Neither position of a stale pair can escape as a single grant.
    let changed = read(v);
    assert_eq!(changed.bindings().len(), 16);
    assert!(
        changed
            .bindings()
            .iter()
            .all(|r| r.effect.pick().is_none() && r.effect.rank == Expert)
    );
    assert!(
        changed
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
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
            .filter(|r| r.effect.rank == Expert && r.effect.written.is_some())
            .collect::<Vec<_>>();
        assert_eq!(experts.len(), expected, "{path}: {:?}", e.diagnostics);
        for row in experts {
            assert!(
                row.condition.is_some() || row.effect.eligibility.is_some(),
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
            .filter(|r| matches!(r.effect.subject, Subject::Skill { .. }))
            .collect::<Vec<_>>();
        assert_eq!(structured.len(), count, "{path}");
        for (i, row) in structured.into_iter().enumerate() {
            assert_eq!((row.effect.producer, row.effect.option), (Some(0), Some(i)));
            assert!(row.effect.eligibility.is_some());
            assert!(row.effect.written.is_none());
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
                    .filter(|r| r.effect.subject == subject("Assassin Lore").unwrap()
                        && r.effect.written.is_some())
                    .count(),
                2
            );
        }
    }
}
#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn audited_missing_grants_and_conflicting_witnesses() {
    let xun = read(pinned(
        "archetype/golden-league-xun/golden-league-xun-dedication",
    ));
    assert_eq!(xun.grants.len(), 1);
    let pair = &xun.grants[0];
    let options: Vec<_> = pair.rank_options().collect();
    let [original, substitute] = options.as_slice() else {
        panic!("expected one whole-choice replacement")
    };
    assert!(options.iter().all(|a| a.picks == 2 && a.distinct));
    assert!(original.replacement.is_none());
    assert!(original.effects.iter().all(|b| b.effect.selection == Named));
    assert!(
        substitute
            .effects
            .iter()
            .all(|b| b.effect.selection == Open)
    );
    let replacement = substitute.replacement.as_ref().unwrap();
    assert_eq!(replacement.scope, ReplacementScope::Whole);
    assert!(replacement.condition.contains("already an expert"));
    for pos in 1..=2 {
        let mut named = Vec::new();
        let mut alternatives = 0;
        for b in pair
            .rank_steps()
            .map(|(_, b)| b)
            .filter(|b| b.effect.pick() == Some(pos))
        {
            assert_eq!(b.effect.rank, Expert);
            if let Subject::Skill { name } = &b.effect.subject {
                named.push(name.as_str());
            } else {
                alternatives += 1;
                assert_eq!(b.members.len(), 12);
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
    let training = soul.grants[0].rank_options().next().unwrap();
    assert_eq!(training.picks, 2);
    assert_eq!(training.effects.len(), 2);
    assert_eq!(soul.bindings().len(), 32);
    let ice = read(pinned("archetype/pactbound-initiate/ice-crafter")).bindings();
    assert_eq!(ice.len(), 2);
    for (p, rank) in ice.iter().zip([Trained, Expert]) {
        assert_eq!(p.effect.subject, named_skill("Crafting").unwrap());
        assert_eq!(p.effect.rank, rank);
        assert_eq!(
            p.condition,
            Some(prior(
                &p.effect.subject,
                GrantComparison::Exact,
                rank.preceding()
            ))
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
            p.effect.subject,
            Subject::Lore {
                name: "Driving Lore".into()
            }
        );
        assert_eq!((p.effect.rank, p.effect.level), (rank, level));
    }
    let original = pinned("ancestry/versatile-heritages/talos/gildedsoul");
    let e = read(original.clone());
    assert_eq!(e.grants.len(), 1);
    assert_eq!(e.grants[0].rank_steps().count(), 3);
    assert!(
        e.grants[0]
            .rank_options()
            .nth(1)
            .unwrap()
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
                g.rank_options().len() == 2
                    && g.rank_options()
                        .next()
                        .unwrap()
                        .effects
                        .iter()
                        .any(|b| b.effect.subject == original && b.effect.rank == Trained)
            })
            .unwrap_or_else(|| panic!("{path}"));
        let substitute = grant.rank_options().nth(1).unwrap();
        let change = substitute.replacement.as_ref().unwrap();
        assert_eq!(change.scope, ReplacementScope::Whole, "{path}");
        assert_eq!(change.subjects, std::slice::from_ref(&original), "{path}");
        assert_eq!(substitute.effects.len(), 1);
        let choices = substitute.effects[0].outcomes().collect::<Vec<_>>();
        assert_eq!(choices.len(), 15, "{path}");
        let test = prior(&original, GrantComparison::AtLeast, Ranked(Trained));
        assert!(
            choices.iter().all(|p| p.effect.subject != original
                && p.context.availability.as_ref() == Some(&test)
                && p.effect.rank == Trained
                && p.effect.selection == Open),
            "{path}"
        );
        if path.contains("avenging-runelord") {
            let rows = e.bindings();
            assert!(rows.iter().any(|r| r.effect.subject == original
                && r.effect.level == Some(14)
                && r.effect.rank == Expert));
            assert!(!rows.iter().any(|r| r.effect.level == Some(16)));
        }
    }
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
                .any(|r| r.effect.subject == named_skill("Medicine").unwrap()
                    && r.effect.field == "/system/rules/1"
                    && r.effect.rank == Trained),
            "{path}"
        );
        let signatures = |e: &ProficiencyEvidence| {
            e.grants
                .iter()
                .filter(|g| {
                    g.choice
                        .as_ref()
                        .is_some_and(|c| c.options.len() > 1 || c.options[0].picks == 2)
                })
                .map(|g| {
                    g.rank_options()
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
        assert_eq!(rows[0].effect.subject, named_skill("Survival").unwrap());
        assert_eq!(rows[0].effect.field, "/system/rules/1");
        assert!(rows[0].effect.producer.is_none());
    }
}
#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn audited_prior_awards_retain_their_own_guards() {
    for (path, count) in [
        ("ancestry/dwarf/level-1/surface-culture", 1),
        ("ancestry/goblin/level-1/bouncy-goblin", 1),
        ("archetype/harrower/harrower-dedication", 1),
        ("archetype/corpse-tender/corpse-tender-dedication", 1),
        ("class/commander/level-1/officers-medical-training", 1),
        ("archetype/bard/level-2/bard-dedication", 2),
        ("archetype/commander/commander-dedication", 1),
        ("archetype/champion/champion-dedication", 1),
        ("archetype/cleric/cleric-dedication", 1),
        ("archetype/druid/level-2/druid-dedication", 1),
        ("archetype/investigator/investigator-dedication", 1),
        (
            "archetype/campfire-chronicler/campfire-chronicler-dedication",
            2,
        ),
        ("archetype/ghost-hunter/ghost-hunter-dedication", 1),
        ("ancestry/kobold/level-1/dragonscaled-lore", 2),
        ("archetype/captain/level-2/captain-dedication", 1),
    ] {
        let e = proficiency_evidence(&record("feats-srd", pinned(path)));
        let substitutions = e
            .grants
            .iter()
            .filter(|g| g.rank_options().len() == 2)
            .collect::<Vec<_>>();
        assert_eq!(substitutions.len(), count, "{path}: {:?}", e.diagnostics);
        assert!(substitutions.iter().all(|g| {
            g.rank_options()
                .nth(1)
                .unwrap()
                .effects
                .iter()
                .all(|e| e.availability.is_some())
        }));
    }
}
#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn a_miskeyed_option_requires_both_labels_and_the_exact_prompt() {
    let original = pinned("archetype/captain/level-2/captain-dedication");
    let claims = |doc| proficiency_evidence(&record("feats-srd", doc)).bindings();
    for (key, value) in [
        ("skill", json!("athletics")),
        ("label", json!("PF2E.Skill.Nature")),
        ("predicate", json!(["class:rogue"])),
    ] {
        let mut doc = original.clone();
        doc["system"]["rules"][0]["choices"][0][key] = value;
        assert!(claims(doc).is_empty(), "{key}");
    }
    let mut reordered = original.clone();
    reordered["system"]["rules"].as_array_mut().unwrap().insert(0,json!({"key":"ActiveEffectLike","path":"system.skills.survival.rank","mode":"upgrade","value":1}));
    let items = claims(reordered);
    assert!(
        items
            .iter()
            .any(|r| r.effect.subject == subject("Diplomacy").unwrap()
                && r.effect.producer == Some(1)
                && r.effect.option == Some(0))
    );
    assert!(
        items.iter().any(
            |r| r.effect.subject == subject("Survival").unwrap() && r.effect.selection == Fixed
        )
    );

    let mut duplicate = original.clone();
    let prompt = duplicate["system"]["rules"][0].clone();
    duplicate["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(prompt);
    assert!(claims(duplicate).is_empty());

    let mut repaired = original;
    let option = repaired["system"]["rules"][0]["choices"][0]
        .as_object_mut()
        .unwrap();
    let value = option.remove("skill").unwrap();
    option.insert("value".into(), value);
    let mut different = repaired.clone();
    let other = different["system"]["rules"][0]["choices"][1]
        .as_object_mut()
        .unwrap();
    let value = other.remove("value").unwrap();
    other.insert("skill".into(), value);
    assert!(claims(different).is_empty());
    // A repaired prompt still needs its fallback checked before its
    // training can be republished. Do not release the simple alternative.
    let result = read(repaired);
    assert!(result.bindings().is_empty());
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
}
#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn unchosen_skills_remain_available_as_substitutes() {
    let e = proficiency_evidence(&record(
        "feats-srd",
        pinned("ancestry/kobold/level-1/dragonscaled-lore"),
    ));
    let choice = e
        .grants
        .iter()
        .find(|g| g.rank_options().len() == 2 && g.rank_options().next().unwrap().picks == 1)
        .unwrap();
    let original = ["Arcana", "Nature", "Occultism", "Religion"];
    let mut options = choice.rank_options();
    let base = options.next().unwrap();
    assert_eq!(
        base.effects
            .iter()
            .map(|b| b.effect.subject.clone())
            .collect::<Vec<_>>(),
        original.map(|skill| named_skill(skill).unwrap())
    );
    let substitute = options.next().unwrap();
    let mut names = std::collections::BTreeSet::new();
    for b in &substitute.effects {
        let Some(ActivationCondition::Any(guards)) = b.availability else {
            panic!()
        };
        for member in b.members {
            assert!(names.insert(&member.name));
            assert_ne!(member.name, "Intimidation");
            let expected = original
                .into_iter()
                .enumerate()
                .filter(|(_, skill)| *skill != member.name)
                .collect::<Vec<_>>();
            assert_eq!(guards.len(), expected.len(), "{}", member.name);
            for (guard, (i, skill)) in guards.iter().zip(expected) {
                let ActivationCondition::All(tests) = guard else {
                    panic!("expected a choice and prior rank for {skill}")
                };
                let [ActivationCondition::Test(choice), rank] = tests.as_slice() else {
                    panic!("unexpected guard for {skill}: {tests:?}")
                };
                assert!(
                    matches!(choice,
                        GuardTest::Choice { producer: 3, option, value, .. }
                        if *option == i && value == &skill.to_ascii_lowercase()
                    ),
                    "wrong source choice for {skill}: {choice:?}"
                );
                let subject = named_skill(skill).unwrap();
                assert_eq!(
                    *rank,
                    prior(&subject, GrantComparison::AtLeast, Ranked(Trained))
                );
            }
        }
    }
    assert_eq!(names.len(), 15);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn shifted_and_rewritten_prompt_inputs_cannot_retarget_a_choice() {
    let mut v = pinned("class/commander/level-8/officers-education");
    let mut deleted = v.clone();
    deleted["system"]["rules"].as_array_mut().unwrap().remove(3);
    let rows = read(deleted).bindings();
    assert_eq!(rows.len(), 16);
    assert!(
        rows.iter()
            .all(|r| r.effect.rank == Expert && r.effect.pick().is_none())
    );
    let mut missing_pair = v.clone();
    missing_pair["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .drain(2..4);
    let unpaired = read(missing_pair).bindings();
    assert_eq!(unpaired.len(), 16);
    assert!(
        unpaired
            .iter()
            .all(|r| r.effect.rank == Expert && r.effect.pick().is_none())
    );
    let mut changed_expert = v.clone();
    changed_expert["system"]["rules"][4]["choices"]["predicate"] =
        json!(["skill:{choice|value}:rank:0"]);
    let changed = read(changed_expert).bindings();
    assert_eq!(changed.len(), 32);
    assert!(
        changed
            .iter()
            .all(|r| r.effect.rank == Trained && r.effect.pick().is_some())
    );
    let mut shifted = v.clone();
    shifted["system"]["rules"].as_array_mut().unwrap().insert(
        0,
        json!({"key":"RollOption","domain":"all","option":"unrelated"}),
    );
    let moved = read(shifted);
    assert!(
        moved
            .grants
            .iter()
            .any(|g| g.key == "/system/rules/1:training")
    );
    v["system"]["rules"][1]["path"] =
        json!("system.skills.{item|flags.system.rulesSelections.firstTrainedSkill}.rank");
    let rows = read(v).bindings();
    assert_eq!(rows.len(), 16);
    assert!(rows.iter().all(|r| r.effect.rank == Expert));
    let mut v = pinned("ancestry/kobold/level-1/dragonscaled-lore");
    v["system"]["rules"][3]["flag"] = json!("changed");
    v["system"]["rules"][4]["path"] =
        json!("system.skills.{item|flags.system.rulesSelections.changed}.rank");
    let stale = read(v);
    assert!(stale.bindings().is_empty());
    assert!(
        stale
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_substitutions_preserve_the_whole_decision() {
    let evidence = read(pinned("archetype/provocator/provocator-dedication"));
    let grant = evidence
        .grants
        .iter()
        .find(|g| g.rank_options().len() == 2)
        .unwrap();
    let base = grant.rank_options().next().unwrap();
    assert_eq!(base.picks, 1);
    let mut expected = Vec::new();
    assert_eq!(base.effects.len(), 3);
    for (branch, (skill, selection)) in base.effects.iter().zip([
        ("Performance", Fixed),
        ("Acrobatics", Named),
        ("Athletics", Named),
    ]) {
        let subject = named_skill(skill).unwrap();
        assert_eq!(branch.effect.subject, subject);
        assert_eq!(branch.effect.selection, selection);
        assert_eq!(branch.effect.rank, Expert);
        expected.push(prior(&subject, GrantComparison::AtLeast, Ranked(Expert)));
    }
    let replacement = grant.rank_options().nth(1).unwrap();
    assert_eq!(
        replacement.replacement.as_ref().unwrap().scope,
        ReplacementScope::Whole
    );
    let [sub] = replacement.effects.as_slice() else {
        panic!()
    };
    assert_eq!(sub.availability, &Some(ActivationCondition::All(expected)));
    assert_eq!(sub.effect.rank, Expert);
    assert_eq!(sub.members.len(), 13);
    assert!(sub.effect.eligibility.is_none());
}
#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_duplicate_training_keeps_independent_awards() {
    for (pack, path, name, rank) in [
        (
            "feats-srd",
            "ancestry/ratfolk/level-1/tinkering-fingers",
            "Crafting",
            Trained,
        ),
        (
            "heritages",
            "../heritages/fleshwarp/surgewise-fleshwarp",
            "Occultism",
            Trained,
        ),
        (
            "feats-srd",
            "archetype/hellknight/level-6/hellknight-preferment",
            "Intimidation",
            Expert,
        ),
        (
            "feats-srd",
            "archetype/hellknight/level-6/hellknight-signifer-preferment",
            "Intimidation",
            Expert,
        ),
    ] {
        let e = proficiency_evidence(&record(pack, pinned(path)));
        let grant = e
            .grants
            .iter()
            .find(|g| g.rank_options().len() == 2)
            .unwrap_or_else(|| panic!("{path}"));
        let replacement = grant.rank_options().nth(1).unwrap();
        let [sub] = replacement.effects.as_slice() else {
            panic!()
        };
        let row = sub.effect;
        assert_eq!(
            sub.availability,
            &Some(prior(
                &named_skill(name).unwrap(),
                GrantComparison::AtLeast,
                Ranked(rank)
            ))
        );
        assert_eq!(row.rank, rank);
        assert_eq!(sub.members.len(), 15);
        assert!(sub.members.iter().all(|m| m.name != name));
        assert_eq!(
            row.eligibility,
            (rank == Expert).then(|| prior(&row.subject, GrantComparison::Exact, Ranked(Trained)))
        );
        if path.contains("signifer") {
            assert_eq!(
                e.bindings()
                    .iter()
                    .filter(|p| p.effect.selection == Named && p.effect.rank == Expert)
                    .count(),
                4
            );
        }
    }
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_substitution_uses_the_original_tradition() {
    let mut doc = pinned("archetype/bloodrager/bloodrager-dedication");
    let e = read(doc.clone());
    let g = e
        .grants
        .iter()
        .find(|g| g.rank_options().len() == 2)
        .unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for branch in &g.rank_options().nth(1).unwrap().effects {
        let Some(ActivationCondition::Any(guards)) = branch.availability else {
            panic!()
        };
        for member in branch.members {
            assert!(seen.insert(&member.name));
            let expected = [
                ("Arcana", "PF2E.TraitArcane"),
                ("Religion", "PF2E.TraitDivine"),
            ]
            .into_iter()
            .enumerate()
            .filter(|(_, (skill, _))| *skill != member.name)
            .collect::<Vec<_>>();
            assert_eq!(guards.len(), expected.len());
            for (guard, (i, (name, token))) in guards.iter().zip(expected) {
                let ActivationCondition::All(parts) = guard else {
                    panic!()
                };
                assert!(
                    matches!(&parts[0],ActivationCondition::Test(GuardTest::Choice{producer:0,option,value,label_token:Some(t),..}) if *option==i && value==&name.to_ascii_lowercase() && t==token)
                );
                assert_eq!(
                    parts[1],
                    prior(
                        &named_skill(name).unwrap(),
                        GrantComparison::AtLeast,
                        Ranked(Trained)
                    )
                );
            }
        }
    }
    assert_eq!(seen.len(), 16);
    doc["system"]["rules"][0]["choices"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert!(read(doc).grants.iter().all(|g| g.rank_options().len() == 1));
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_background_open_lore_keeps_performance() {
    let rows = proficiency_evidence(&record(
        "backgrounds",
        pinned("../backgrounds/saloon-entertainer"),
    ))
    .bindings();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|r| r.effect.subject == named_skill("Performance").unwrap())
    );
    assert!(rows.iter().any(|r| r.effect.selection == Open
        && matches!(
            r.effect.subject,
            Subject::SkillGroup {
                group: atlas_domain::SkillGroup::AnyLore
            }
        )));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn written_choice_proves_only_its_simultaneous_grant() {
    use crate::progression::declared_grant_condition;
    let mut doc = pinned("ancestry/orc/level-1/orc-warmask");
    let facts = read(doc.clone());
    let [grant] = facts.grants.as_slice() else {
        panic!("expected one decision")
    };
    let choices: Vec<_> = grant.rank_options().collect();
    let [choice] = choices.as_slice() else {
        panic!("expected one choice")
    };
    assert_eq!(choice.picks, 1);
    let pairs = [
        ("The Gods", "Religion"),
        ("The Land", "Nature"),
        ("Magic", "Arcana"),
        ("The Unknown", "Occultism"),
    ];
    assert_eq!(choice.effects.len(), pairs.len());
    for (branch, (label, name)) in choice.effects.iter().zip(pairs) {
        let row = branch.effect;
        assert_eq!(row.selection, Named);
        assert_eq!(row.producer, None);
        assert_eq!(row.subject, subject(name).unwrap());
        assert_eq!(
            row.decision,
            Some(atlas_domain::ProficiencyDecision::OptionLabel {
                token: label.into(),
                tradition: None
            })
        );
    }
    let proof = |doc: &serde_json::Value, field: &str| {
        let provider = record("feats-srd", doc.clone());
        let rules = crate::progression::RuleInputs::read(&provider);
        let grant = declared_grant_condition(&rules, field).unwrap();
        let target = atlas_domain::RecordKey::parse("feats-srd:1Bt7uCW2WI4sM84P").unwrap();
        crate::progression::awards::ReceiptEvidence::for_feat(
            &rules,
            &grant,
            field,
            &target,
            "Dubious Knowledge",
            Some(&crate::progression::proficiency_evidence(&provider)),
            crate::progression::timing::provider_level(&provider),
        )
        .training
    };
    let field = "/system/rules/0/uuid";
    let skills = proof(&doc, field);
    assert_eq!(skills.choices.len(), 1);
    assert_eq!(
        skills.choices[0].options,
        pairs.map(|(_, s)| subject(s).unwrap())
    );
    assert!(proof(&doc, "/system/rules/1/uuid").choices.is_empty());
    let text = doc["system"]["description"]["value"]
        .as_str()
        .unwrap()
        .to_owned();
    for edited in [
        text.replace("Occultism", "Athletics"),
        text.replace("Occultism", ""),
        text.replace("trained in", "temporarily trained in"),
        text.replace("You become trained", "If you are trained"),
    ] {
        doc["system"]["description"]["value"] = json!(edited);
        assert!(proof(&doc, field).choices.is_empty());
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn automaton_training_survives_an_unrelated_insert_before_repeated_paths() {
    let mut doc = pinned("ancestry/automaton/level-1/automaton-lore");
    let read_base = |doc| {
        read(doc)
            .grants
            .into_iter()
            .find(|g| g.key.ends_with(":0:159"))
            .unwrap()
    };
    let base = read_base(doc.clone());
    doc["system"]["rules"].as_array_mut().unwrap().insert(0,json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.medicine.rank","value":1}));
    let moved = read_base(doc.clone());
    assert_eq!(moved.rank_options().len(), base.rank_options().len());
    let initial = base.rank_options().next().unwrap();
    let updated = moved.rank_options().next().unwrap();
    assert_eq!(initial.effects.len(), updated.effects.len());
    for (i, branch) in updated.effects.iter().enumerate() {
        assert_eq!(branch.effect.field, format!("/system/rules/{}", i + 1));
        assert_eq!(branch.effect.subject, initial.effects[i].effect.subject);
    }
    let repeated = doc["system"]["rules"][1].clone();
    doc["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(repeated);
    let stale = read(doc);
    assert!(!stale.grants.iter().any(|g| g.key == base.key));
    assert!(
        stale
            .grants
            .iter()
            .any(|g| g.key == "enhancement/automaton-lore"
                && g.rank_options().next().unwrap().effects.len() == 4)
    );
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn training_conflict_reserves_only_the_fixed_rank_on_its_current_path() {
    let mut doc = pinned("ancestry/lizardfolk/level-1/lizardfolk-lore");
    for index in 0..=1 {
        let evidence = read(doc.clone());
        assert!(evidence.diagnostics.contains(&ProficiencyDiagnostic {
            field: format!("/system/rules/{index}"),
            reason: ProficiencyIssue::Conflict,
        }));
        let grant = evidence
            .grants
            .iter()
            .find(|g| g.rank_options().len() == 2)
            .unwrap();
        assert_eq!(grant.rank_options().next().unwrap().effects.len(), 3);
        doc["system"]["rules"].as_array_mut().unwrap().swap(0, 1);
    }
}
