use super::*;
use crate::progression::{
    ConditionReference, Declaration, FixedSkillGrant, SkillChoiceGrant, TextRange,
    awards::{DeclarationProof, ReceiptEvidence},
};
use crate::source_content::SourceContentLocator;
use atlas_domain::{
    Attribute, CompanionCapability, DistinctSkillSet, GrantComparison as Op, GrantOption,
    ProficiencyRank::*,
    ProficiencyState::{Ranked, Untrained},
    SkillGroup,
};
use atlas_domain::{AwardDeclaration, GuardTest, Receipt, ReceiptRole};

fn provider() -> RecordKey {
    RecordKey::parse("feats-srd:exampleprovider1").unwrap()
}
fn target() -> RecordKey {
    RecordKey::parse("feats-srd:exampletarget001").unwrap()
}
fn location(record: RecordKey) -> SourceContentLocator {
    SourceContentLocator {
        record,
        owners: vec![],
        field: "/system/description/value".into(),
    }
}

fn clauses(facts: Vec<Fact>) -> Vec<PrerequisiteClause> {
    facts
        .into_iter()
        .map(|expression| PrerequisiteClause {
            locator: location(target()),
            expression,
        })
        .collect()
}
fn single(fact: Fact) -> Vec<PrerequisiteClause> {
    clauses(vec![fact])
}
fn all(children: Vec<Fact>) -> Fact {
    Fact::All(children)
}
fn any(children: Vec<Fact>) -> Fact {
    Fact::Any(children)
}
fn words() -> Fact {
    Fact::Test(EntryTest::Unresolved {
        text: "a family tradition".into(),
    })
}
fn wisdom(minimum: i8) -> Fact {
    Fact::Test(EntryTest::AttributeMinimum {
        attribute: Attribute::Wisdom,
        minimum,
    })
}
fn named(name: &str) -> ProficiencySubject {
    ProficiencySubject::Skill { name: name.into() }
}
fn group(group: SkillGroup) -> ProficiencySubject {
    ProficiencySubject::SkillGroup { group }
}
fn need(subject: ProficiencySubject, minimum: ProficiencyRank) -> Fact {
    Fact::Test(EntryTest::Proficiency { subject, minimum })
}
fn rank(skill: &str, comparison: Op, minimum: ProficiencyRank) -> Expression {
    Expression::Test(GuardTest::PriorRank {
        subject: atlas_domain::ProficiencySubject::Skill { name: skill.into() },
        comparison,
        rank: Ranked(minimum),
    })
}
fn record(key: &RecordKey, evidence: PrerequisiteEvidence) -> Fact {
    Fact::Test(EntryTest::Record {
        record_key: key.clone(),
        label: "Changed title".into(),
        evidence,
        text_range: None,
    })
}

fn award(guard: Option<Expression>) -> Award {
    let activation = Activation::prepare(guard.as_ref());
    Award {
        prompts: vec![],
        receipt: Receipt {
            target: target(),
            field: "/system/rules/3/uuid".into(),
            occurrence: None,
            spell: None,
            contributor: None,
            substitution: None,
            lane: if guard.is_some() {
                ReceiptLane::Declared
            } else {
                ReceiptLane::Fixed
            },
            role: if guard.is_some() {
                ReceiptRole::Conditional
            } else {
                ReceiptRole::Automatic
            },
            declaration: Some(AwardDeclaration {
                allow_duplicate: None,
                choices: vec![],
                evaluation: atlas_domain::ProgressionGrantTriggerTiming::OnGrant,
                reevaluate_on_update: None,
                in_memory_only: None,
            }),
        },
        timing: atlas_domain::OutcomeTiming {
            trigger: atlas_domain::OutcomeTrigger::Acquisition,
            earliest_level: Some(1),
        },
        condition: guard,
        proof: ReceiptEvidence {
            declaration: Some(DeclarationProof {
                rule_index: Some(3),
                activation,
                captions: vec![],
                verified: true,
            }),
            ..Default::default()
        },
    }
}
fn assess<'a>(
    receipt: &Award,
    entry: &[PrerequisiteClause],
    target_tree: &'a [PrerequisiteClause],
) -> Qualification<'a> {
    qualify(
        &provider(),
        &target(),
        Route::Award(receipt),
        &[],
        &requirements(entry),
        &requirements(target_tree),
    )
}

#[test]
fn normal_entry_preserves_alternatives_thresholds_and_authored_words() {
    let con = Fact::Test(EntryTest::AttributeMinimum {
        attribute: Attribute::Constitution,
        minimum: 2,
    });
    let alt = any(vec![wisdom(2), con.clone()]);
    let stronger = all(vec![any(vec![con, wisdom(3)]), words()]);
    let receipt = award(None);
    let wanted = single(alt.clone());
    let result = assess(&receipt, &single(stronger), &wanted);
    assert_eq!(result.policy, Policy::Unresolved);
    assert_eq!(result.normal_entry, Some(vec![]));
    assert_eq!(result.residual, requirements(&wanted));
    assert_eq!(
        assess(&receipt, &wanted, &single(wisdom(2))).normal_entry,
        None
    );
    assert_eq!(
        assess(&receipt, &single(wisdom(2)), &single(wisdom(3))).normal_entry,
        None
    );
    assert_eq!(
        assess(&receipt, &single(any(vec![wisdom(3), words()])), &wanted).normal_entry,
        None
    );
    let wanted = single(all(vec![alt, words()]));
    let entry = clauses(vec![wisdom(2), words()]);
    let result = assess(&receipt, &entry, &wanted);
    assert_eq!(
        result.normal_entry.unwrap(),
        [requirements(&wanted)[0].children[1].clone()]
    );
    let mut waived = receipt;
    waived.proof.exception = Some((Authored::Waived, location(provider())));
    assert!(assess(&waived, &entry, &wanted).residual.is_empty());
}

#[test]
fn provider_identity_requires_a_checked_occurrence_and_an_exact_reference() {
    let needed = single(record(&provider(), PrerequisiteEvidence::QualifiedIdentity));
    let tree = requirements(&needed);
    assert!(
        qualify(&provider(), &target(), Route::Offer, &[], &[], &tree)
            .residual
            .is_empty()
    );
    assert_eq!(
        qualify(&provider(), &provider(), Route::Offer, &[], &[], &tree).residual,
        tree
    );
    let mut unknown = award(None);
    unknown.proof.declaration = None;
    assert_eq!(assess(&unknown, &[], &needed).residual, tree);
    let ambiguous = single(record(&provider(), PrerequisiteEvidence::QualifiedTitle));
    assert_eq!(
        assess(&award(None), &[], &ambiguous).residual,
        requirements(&ambiguous)
    );
}

#[test]
fn corrupted_waiver_address_cannot_remove_a_requirement() {
    let wanted = single(words());
    let mut receipt = award(None);
    receipt.proof.exception = Some((Authored::Waived, location(provider())));
    assert!(assess(&receipt, &[], &wanted).residual.is_empty());
    let mut wrong_recipient = receipt.clone();
    wrong_recipient.receipt.target = provider();
    let mut wrong_source = receipt.clone();
    wrong_source.proof.exception = Some((Authored::Waived, location(target())));
    let mut wrong_field = receipt.clone();
    wrong_field.proof.exception.as_mut().unwrap().1.field = "/system/rules".into();
    receipt.receipt.field = "/system/rules/4/uuid".into();
    for stale in [wrong_recipient, wrong_source, wrong_field, receipt] {
        let proof = assess(&stale, &[], &wanted);
        assert_eq!(proof.policy, Policy::Unresolved);
        assert_eq!(proof.residual, requirements(&wanted));
        assert!(proof.proved.is_empty() && proof.waived.is_empty() && proof.normal_entry.is_none());
    }
}

#[test]
fn normal_entry_distinguishes_a_selected_option_from_a_record_requirement() {
    let key: RecordKey = "classfeatures:ChoiceOption0001".parse().unwrap();
    let selected = Fact::Test(EntryTest::BuildCondition {
        condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
            selector: SelectedClassOption::DruidOrder,
            option: ConditionReference {
                record_key: key.clone(),
            },
        }),
        label: "Leaf Order".into(),
        name_range: None,
    });
    let held = record(&key, PrerequisiteEvidence::AuthoredReference);
    for (premise, needed) in [(held.clone(), selected.clone()), (selected, held)] {
        assert!(
            assess(&award(None), &single(premise), &single(needed))
                .normal_entry
                .is_none()
        );
    }
}

#[test]
fn muse_waiver_is_specific_to_selector_and_option() {
    let key = RecordKey::parse("classfeatures:4ripp6EfdVpS0d60").unwrap();
    let option = |selector, record_key| {
        Fact::Test(EntryTest::BuildCondition {
            name_range: Some(TextRange { start: 0, end: 6 }),
            condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
                selector,
                option: ConditionReference { record_key },
            }),
            label: "Renamed".into(),
        })
    };
    let needed = clauses(vec![
        option(SelectedClassOption::BardMuse, key.clone()),
        option(
            SelectedClassOption::BardMuse,
            "classfeatures:OtherMuseOption1".parse().unwrap(),
        ),
        option(SelectedClassOption::OracleMystery, key.clone()),
        record(&key, PrerequisiteEvidence::QualifiedTitle),
        wisdom(3),
        words(),
    ]);
    let tree = requirements(&needed);
    let mut receipt = award(None);
    receipt.proof.exception = Some((Authored::Waive(Clause::Muse(key)), location(provider())));
    let result = assess(&receipt, &[], &needed);
    assert_eq!(result.policy, Policy::Adjusted);
    assert_eq!(result.waived, tree[..1]);
    assert_eq!(result.residual, tree[1..]);
    assert_eq!(assess(&receipt, &[], &needed[1..]).policy, Policy::Applies);
    assert_eq!(
        qualify(&provider(), &target(), Route::Offer, &[], &[], &tree).residual,
        tree
    );
}

#[test]
fn adjustments_leave_distinct_qualifiers_and_the_original_skill_intact() {
    let key = RecordKey::parse("feats-srd:examplepremise01").unwrap();
    let skill = need(named("Crafting"), Master);
    let needed = single(all(vec![
        any(vec![
            record(&key, PrerequisiteEvidence::ReviewedMapping),
            skill.clone(),
        ]),
        record(&key, PrerequisiteEvidence::QualifiedTitle),
    ]));
    let mut receipt = award(None);
    receipt.proof.exception = Some((Authored::CountsAs(key), location(provider())));
    let result = assess(&receipt, &[], &needed);
    assert_eq!(result.policy, Policy::Adjusted);
    assert!(result.waived.is_empty());
    assert_eq!(
        result.residual,
        [requirements(&needed)[0].children[1].clone()]
    );
    receipt.proof.exception = Some((
        Authored::AlternativeSkill {
            original: "Crafting".into(),
            alternative: "Survival".into(),
            class: "ranger".into(),
        },
        location(provider()),
    ));
    let result = assess(&receipt, &single(need(named("Survival"), Master)), &needed);
    assert_eq!(result.normal_entry, None);
    let adjusted = &result.residual[0].children[0].children[1];
    assert_eq!(adjusted.body, &skill);
    assert_eq!(
        adjusted.alternative,
        Some(Alternative {
            skill: "Survival".into(),
            class: "ranger".into()
        })
    );
}

#[test]
fn rank_bounds_and_negations_filter_viable_entry_without_inventing_training() {
    let needed = single(need(named("Society"), Trained));
    let tree = requirements(&needed);
    for (comparison, rank, yes, no) in [
        (Op::Exact, Untrained, false, true),
        (Op::AtLeast, Untrained, true, false),
        (Op::AtLeast, Ranked(Trained), true, false),
    ] {
        let test = Expression::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill {
                name: "Society".into(),
            },
            comparison,
            rank,
        });
        let positive = Activation::prepare(Some(&test));
        let negative = Activation::prepare(Some(&Expression::Not(Box::new(test))));
        assert_eq!(positive.permits_entry(&tree), yes);
        assert_eq!(negative.permits_entry(&tree), no);
        assert_eq!(stated_trigger(&tree[0], &positive), rank == Ranked(Trained));
        assert!(!stated_trigger(&tree[0], &negative));
    }
}

#[test]
fn normal_entry_requires_a_compatible_provider_branch_and_same_time() {
    let society = rank("Society", Op::Exact, Trained);
    let both = Expression::All(vec![society.clone(), rank("Crafting", Op::Exact, Trained)]);
    let mut choices = vec![
        need(named("Society"), Expert),
        need(named("Crafting"), Expert),
    ];
    let wanted = single(wisdom(2));
    for _ in 0..2 {
        let entry = clauses(vec![any(choices.clone()), wisdom(2)]);
        assert!(
            assess(&award(Some(both.clone())), &entry, &wanted)
                .normal_entry
                .is_none()
        );
        let mut receipt = award(Some(society.clone()));
        assert_eq!(assess(&receipt, &entry, &wanted).normal_entry, Some(vec![]));
        receipt.receipt.declaration.as_mut().unwrap().evaluation =
            atlas_domain::ProgressionGrantTriggerTiming::Rechecked;
        assert_eq!(assess(&receipt, &entry, &wanted).normal_entry, None);
        choices.reverse();
    }
    for incompatible in [
        any(vec![words(), choices[0].clone()]),
        all(vec![wisdom(2); 256]),
        all(vec![choices[0].clone(), wisdom(2)]),
    ] {
        assert!(
            !Activation::prepare(Some(&both)).permits_entry(&requirements(&single(incompatible)))
        );
    }
}

#[test]
fn contradictions_prune_only_the_impossible_branch_and_unknowns_block_proof() {
    let test = rank("Society", Op::AtLeast, Expert);
    let impossible = Expression::All(vec![test.clone(), rank("Society", Op::Below, Expert)]);
    assert_eq!(
        Activation::prepare(Some(&impossible)),
        Activation::Impossible
    );
    let guard = Expression::Any(vec![impossible, test.clone()]);
    let needed = single(need(named("Society"), Expert));
    let mut receipt = award(Some(guard));
    assert!(assess(&receipt, &[], &needed).residual.is_empty());
    receipt = award(Some(Expression::Any(vec![test.clone(); 256])));
    assert_eq!(
        assess(&receipt, &[], &needed).residual,
        requirements(&needed)
    );
}

#[test]
fn a_mandatory_choice_covers_only_requirements_met_by_every_possible_value() {
    let arcana = need(named("Arcana"), Trained);
    let either = single(any(vec![arcana.clone(), need(named("Nature"), Trained)]));
    let recall = single(need(group(SkillGroup::RecallKnowledge), Trained));
    let mut receipt = award(None);
    receipt.proof.training.choices.push(SkillChoiceGrant {
        field: "/system/rules/2".into(),
        producer: Some(1),
        rank: Trained,
        options: vec![named("Arcana"), named("Nature")],
    });
    for target in [&either, &recall] {
        let result = assess(&receipt, &[], target);
        assert!(result.residual.is_empty());
        assert_eq!(
            result.training_fields(),
            BTreeSet::from(["/system/rules/1".into(), "/system/rules/2".into()])
        );
    }
    for producer in [1, 0] {
        let mut guarded = award(Some(Expression::Test(GuardTest::Choice {
            producer,
            option: 0,
            value: "arcana".into(),
            parent: None,
            label: None,
            label_token: None,
        })));
        guarded.proof.training = receipt.proof.training.clone();
        assert_eq!(
            assess(&guarded, &[], &single(arcana.clone()))
                .residual
                .is_empty(),
            producer == 1
        );
    }
    receipt.proof.training.choices[0]
        .options
        .push(named("Stealth"));
    for target in [&either, &recall] {
        assert_eq!(assess(&receipt, &[], target).residual, requirements(target));
    }
    receipt.proof.training.choices[0].options.clear();
    assert_eq!(
        assess(&receipt, &[], &either).residual,
        requirements(&either)
    );
}

#[test]
fn lore_can_prove_a_broad_requirement_but_not_an_arbitrary_named_lore() {
    let mut receipt = award(None);
    let lore = ProficiencySubject::Lore {
        name: "Sailing".into(),
    };
    receipt.proof.training.choices.push(SkillChoiceGrant {
        field: "/system/description/value".into(),
        producer: None,
        rank: Trained,
        options: vec![lore.clone(), group(SkillGroup::AnyLore)],
    });
    for subject in [
        group(SkillGroup::AnyLore),
        group(SkillGroup::RecallKnowledge),
    ] {
        assert!(
            assess(&receipt, &[], &single(need(subject, Trained)))
                .residual
                .is_empty()
        );
    }
    assert!(
        !assess(&receipt, &[], &single(need(lore, Trained)))
            .residual
            .is_empty()
    );
    receipt.proof.training.fixed.push(FixedSkillGrant {
        producer: None,
        field: "/system/trainedSkills/value/0".into(),
        subject: named("Arcana"),
        rank: Trained,
    });
    let any_skill = single(need(group(SkillGroup::AnySkill), Trained));
    assert_eq!(
        assess(&receipt, &[], &any_skill).training_fields(),
        BTreeSet::from(["/system/trainedSkills/value/0".into()])
    );
}

#[test]
fn two_different_skills_are_required_for_a_distinct_pair() {
    let mut receipt = award(None);
    let wanted = single(Fact::Test(EntryTest::DistinctSkillProficiencies {
        skills: DistinctSkillSet::MagicalTraditions,
        minimums: [Expert, Trained],
    }));
    let fixed = |name, rank| FixedSkillGrant {
        producer: None,
        field: format!("/system/{name}"),
        subject: named(name),
        rank,
    };
    for (other, met) in [
        ("Nature", true),
        ("Occultism", true),
        ("Religion", true),
        ("Arcana", false),
        ("Crafting", false),
    ] {
        receipt.proof.training.fixed = vec![fixed("Arcana", Expert), fixed(other, Trained)];
        assert_eq!(assess(&receipt, &[], &wanted).residual.is_empty(), met);
    }
}

fn familiar_trigger() -> Expression {
    Expression::Test(GuardTest::Option {
        family: GrantOption::Familiar,
        value: "has-familiar".into(),
        producer: None,
        label_token: None,
    })
}

#[test]
fn prior_familiar_requires_the_exact_verified_guard_and_the_same_provider() {
    let owner = provider();
    let facts = [normal::Support::companion(
        &owner,
        "/system/description/value".into(),
        1,
        owner.clone(),
        "Provider".into(),
        CompanionCapability::Familiar,
    )];
    let check = |award: &Award, expected| {
        let mut page = std::collections::BTreeMap::new();
        Route::Award(award).collect_needs(&owner, &[], &mut page);
        assert_eq!(
            page.get(&owner)
                .is_some_and(|needs| needs.companions.contains(&CompanionCapability::Familiar)),
            expected
        );
        assert_eq!(normal::prior_familiar(award, &owner, &facts), expected);
    };
    let mut grant = award(Some(familiar_trigger()));
    check(&grant, true);
    assert!(!normal::prior_familiar(&grant, &target(), &facts));
    assert!(!normal::prior_familiar(&grant, &owner, &[]));
    grant.receipt.declaration.as_mut().unwrap().evaluation =
        atlas_domain::ProgressionGrantTriggerTiming::Rechecked;
    check(&grant, false);
    let mut unchecked = award(Some(familiar_trigger()));
    unchecked.proof.declaration.as_mut().unwrap().verified = false;
    check(&unchecked, false);
    check(
        &award(Some(Expression::All(vec![
            familiar_trigger(),
            rank("Arcana", Op::AtLeast, Trained),
        ]))),
        false,
    );
}

#[test]
fn familiar_trigger_proves_only_the_matching_capability() {
    let trigger = familiar_trigger();
    let needed = clauses(
        [
            CompanionCapability::Familiar,
            CompanionCapability::AnimalCompanion,
        ]
        .into_iter()
        .map(|capability| {
            Fact::Test(EntryTest::Companion {
                capability,
                label: "Companion".into(),
            })
        })
        .collect(),
    );
    assert_eq!(
        assess(&award(Some(trigger.clone())), &[], &needed).residual,
        requirements(&needed)[1..]
    );
    assert_eq!(
        assess(
            &award(Some(Expression::Not(Box::new(trigger)))),
            &[],
            &needed
        )
        .residual,
        requirements(&needed)
    );
}

#[test]
fn skill_rank_proofs_use_the_same_threshold_and_group_at_all_three_origins() {
    let crafting = named("Crafting");
    let provider = single(need(crafting.clone(), Expert));
    let knowledge = need(group(SkillGroup::RecallKnowledge), Expert);
    for (target, expected) in [
        (knowledge.clone(), true),
        (need(crafting.clone(), Expert), true),
        (need(group(SkillGroup::RecallKnowledge), Master), false),
        (need(group(SkillGroup::AnyLore), Trained), false),
        (need(named("Arcana"), Trained), false),
    ] {
        let needed = single(target);
        let node = &requirements(&needed)[0];
        assert_eq!(covers(node, &crafting, Expert), expected);
        assert_eq!(proves(&requirements(&provider)[0], node), expected);
        for (op, floor) in [
            (Op::Exact, Expert),
            (Op::AtLeast, Expert),
            (Op::Above, Trained),
        ] {
            assert_eq!(
                stated_trigger(
                    node,
                    &Activation::prepare(Some(&rank("Crafting", op, floor)))
                ),
                expected
            );
        }
    }
    let group = single(knowledge);
    for op in [Op::Below, Op::AtMost, Op::Above] {
        assert!(
            !assess(&award(Some(rank("Crafting", op, Legendary))), &[], &group)
                .residual
                .is_empty()
        );
    }
    for (other, expected) in [("Arcana", true), ("Stealth", false)] {
        let either = Expression::Any(vec![
            rank("Crafting", Op::AtLeast, Expert),
            rank(other, Op::Exact, Expert),
        ]);
        let receipt = award(Some(either));
        assert_eq!(assess(&receipt, &[], &group).residual.is_empty(), expected);
        assert!(!assess(&receipt, &[], &provider).residual.is_empty());
    }
}

#[test]
fn joint_training_checks_each_complete_branch_and_cites_its_actual_members() {
    let mut receipt = award(None);
    let fixed = |name| FixedSkillGrant {
        producer: None,
        subject: named(name),
        rank: Trained,
        field: format!("/{name}"),
    };
    receipt.proof.training.fixed = vec![fixed("Stealth"), fixed("Athletics"), fixed("Medicine")];
    receipt.proof.training.choices.push(SkillChoiceGrant {
        field: "/choice".into(),
        producer: Some(1),
        rank: Trained,
        options: vec![named("Arcana"), named("Nature")],
    });
    let pair = |first, second| {
        all(vec![
            need(named(first), Trained),
            need(named(second), Trained),
        ])
    };
    let target = single(any(vec![
        pair("Arcana", "Stealth"),
        pair("Nature", "Medicine"),
    ]));
    let result = assess(&receipt, &[], &target);
    assert!(result.residual.is_empty());
    assert_eq!(
        result.training_fields(),
        BTreeSet::from([
            "/Stealth".into(),
            "/Medicine".into(),
            "/choice".into(),
            "/system/rules/1".into(),
        ])
    );
    // A partially satisfied All keeps the original children's paths.
    let partial = single(pair("Arcana", "Stealth"));
    let result = assess(&receipt, &[], &partial);
    assert_eq!(result.residual, requirements(&partial)[0].children[..1]);
    assert_eq!(
        result.proved,
        [Proof {
            path: "/requirements/0/expression/children/1".into(),
            premise: Premise::Training {
                field: "/Stealth".into(),
                producer: None
            },
        }]
    );
    // The first arm fails after matching Stealth. Only Medicine proves the group.
    let arms = single(any(vec![
        pair("Stealth", "Crafting"),
        need(named("Medicine"), Trained),
    ]));
    receipt.proof.training.fixed[2].producer = Some(2);
    let result = assess(&receipt, &[], &arms);
    assert!(result.residual.is_empty());
    assert_eq!(
        result.proved,
        [Proof {
            path: "/requirements/0/expression".into(),
            premise: Premise::Training {
                field: "/Medicine".into(),
                producer: Some(2)
            },
        }]
    );
    receipt.proof.training.fixed.pop();
    assert!(training_evidence(&requirements(&arms)[0], &receipt.proof.training, None).is_none());
    assert!(!assess(&receipt, &[], &target).residual.is_empty());
}

#[test]
#[ignore = "requires the pinned PF2e source"]
fn selecting_a_skill_does_not_prove_its_conditional_upgrade() {
    use crate::progression::{awards, tests};
    use serde_json::json;
    let mut doc = tests::fixture("feats/archetype/magic-warrior/magic-warrior-dedication");
    let rules = doc["system"]["rules"].as_array_mut().unwrap();
    rules.push(json!({"key":"RollOption","option":"{item|flags.system.rulesSelections.skill}"}));
    for recheck in [false, true] {
        rules.push(
            json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example",
            "predicate":["arcana"], "reevaluateOnUpdate":recheck}),
        );
    }
    let provider = tests::record("feats-srd", doc);
    let possible = crate::progression::proficiency_evidence(&provider).bindings();
    assert!(
        possible
            .iter()
            .any(|b| b.effect.subject == named("Arcana") && b.effect.rank == Expert)
    );
    let recipient = tests::record(
        "feats-srd",
        json!({"_id":"exampletarget001","type":"feat","name":"Example","system":{}}),
    );
    let awards = awards::tests::prepare(&provider, &[recipient]);
    assert_eq!(awards.len(), 2);
    let wanted = clauses(vec![
        need(named("Arcana"), Trained),
        need(named("Arcana"), Expert),
        need(named("Nature"), Trained),
    ]);
    for receipt in &awards {
        let result = qualify(
            provider.key(),
            &target(),
            Route::Award(receipt),
            &[],
            &[],
            &requirements(&wanted),
        );
        assert_eq!(result.residual, requirements(&wanted)[1..], "{receipt:?}");
    }
}

#[test]
fn provider_level_prunes_only_branches_ending_before_acquisition() {
    let early = Expression::Test(GuardTest::Level {
        comparison: Op::Below,
        level: 7,
    });
    let late = Expression::Test(GuardTest::Level {
        comparison: Op::AtLeast,
        level: 10,
    });
    let mut blocked = Activation::prepare(Some(&early));
    blocked.restrict_to_provider(Some(7));
    assert_eq!(blocked, Activation::Impossible);
    let mut viable = Activation::prepare(Some(&Expression::Any(vec![early, late])));
    viable.restrict_to_provider(Some(7));
    assert_eq!(viable.opportunity(Some(7)), Some(10));
}

#[test]
fn distinct_slots_preserve_optional_skips_and_only_prove_jointly_necessary_skills() {
    use crate::progression::outcomes::PendingRank;
    use crate::progression::{
        awards::ReceiptEvidence,
        outcomes::{Picks, SourceDecisions},
    };
    use atlas_domain::{OutcomeSelection, ProficiencyDecision, SkillBinding};
    let source = crate::progression::tests::record(
        "feats-srd",
        serde_json::json!({
            "_id":"exampleprovider1","type":"feat","name":"Tutor","system":{}
        }),
    );
    let skill = |name| need(named(name), Trained);
    let prove = |first: &[&str], second: &[&str], optional, requirements: &[PrerequisiteClause]| {
        let mut decisions = SourceDecisions::default();
        let slot = |position: u8, options: &[&str]| {
            let mut row = PendingRank::fixed(
                "/system/rules/2".into(),
                group(SkillGroup::AnySkill),
                Trained,
            );
            row.effect.selection = OutcomeSelection::Open;
            row.effect.producer = Some(usize::from(position - 1));
            row.optional_choice = Some(position) == optional;
            row.effect.decision = Some(ProficiencyDecision::Pick { position, count: 2 });
            row.effect.eligibility = (position == 2)
                .then_some(Expression::Test(GuardTest::DifferentPick { producer: 0 }));
            row.members = options
                .iter()
                .enumerate()
                .map(|(n, v)| SkillBinding {
                    name: (*v).into(),
                    option: Some(n),
                })
                .collect();
            row
        };
        decisions.grants.declare(
            "pair".into(),
            Picks::DistinctPair,
            [slot(1, first), slot(2, second)],
        );
        let evidence = decisions.finish(Some(1));
        let mut receipt = award(None);
        receipt.proof.training = ReceiptEvidence::for_feat(
            &crate::progression::RuleInputs::read(&source),
            &Declaration {
                rule_index: Some(3),
                allow_duplicate: None,
                choices: vec![],
                plain_award: true,
                condition: None,
                activation: Activation::Unconditional,
                evaluation: atlas_domain::ProgressionGrantTriggerTiming::OnGrant,
                reevaluate_on_update: None,
                in_memory_only: None,
            },
            &receipt.receipt.field,
            &receipt.receipt.target,
            "Recipient",
            Some(&evidence),
            Some(1),
        )
        .training;
        let proof = assess(&receipt, &[], requirements);
        (
            evidence.bindings().len(),
            proof.residual.is_empty(),
            proof.training_fields(),
        )
    };
    let either = ["Arcana", "Deception"];
    let only = ["Arcana"];
    let both = single(all(vec![skill("Arcana"), skill("Deception")]));
    let (count, proved, witnesses) = prove(&either, &only, None, &both);
    assert_eq!((count, proved), (2, true));
    assert_eq!(
        witnesses,
        BTreeSet::from([
            "/system/rules/0".into(),
            "/system/rules/1".into(),
            "/system/rules/2".into()
        ])
    );
    let (count, proved, _) = prove(&either, &only, Some(2), &single(skill("Deception")));
    assert_eq!((count, proved), (3, false));
    assert!(
        prove(
            &either,
            &only,
            Some(2),
            &single(any(vec![skill("Arcana"), skill("Deception")]))
        )
        .1
    );
    assert!(!prove(&either, &only, Some(2), &both).1);
    let (count, proved, _) = prove(&only, &only, Some(2), &single(skill("Arcana")));
    assert_eq!((count, proved), (1, true));
    let (count, proved, _) = prove(&only, &only, Some(1), &single(skill("Arcana")));
    assert_eq!((count, proved), (1, true));
    let (count, proved, _) = prove(&only, &only, None, &single(skill("Arcana")));
    assert_eq!((count, proved), (0, false));
    // Neither slot alone guarantees either subject, but either legal order covers both.
    assert!(prove(&either, &either, None, &both).1);
    assert!(!prove(&either, &["Arcana", "Nature"], None, &both).1);
}

#[test]
fn scheduled_features_require_a_plain_reference_and_strictly_earlier_same_class_support() {
    use normal::{Established, Support};
    let fighter: RecordKey = "classes:8zn3cD6GSmoo1LW4".parse().unwrap();
    let key: RecordKey = "classfeatures:GJKJafDGuX4BeAeN".parse().unwrap();
    let facts = [Support {
        source: location(fighter.clone()),
        level: 3,
        fact: Established::Feature {
            key: key.clone(),
            name: "Bravery".into(),
        },
    }];
    for (owner, level, evidence, covered) in [
        (&fighter, 8, PrerequisiteEvidence::ExactTitle, true),
        (&fighter, 3, PrerequisiteEvidence::ExactTitle, false),
        (&fighter, 2, PrerequisiteEvidence::ExactTitle, false),
        (&fighter, 8, PrerequisiteEvidence::QualifiedTitle, false),
        (&fighter, 8, PrerequisiteEvidence::QualifiedIdentity, false),
        (&provider(), 8, PrerequisiteEvidence::ExactTitle, false),
    ] {
        let clauses = single(record(&key, evidence));
        let tree = requirements(&clauses);
        let result = qualify(
            owner,
            &target(),
            Route::Native { level },
            &facts,
            &[],
            &tree,
        );
        assert_eq!(result.residual, tree);
        assert_eq!(result.normal_entry, covered.then(Vec::new));
        assert_eq!(result.entry_evidence.len(), usize::from(covered));
    }
}

#[test]
fn intrinsic_training_is_present_at_one_and_companion_context_only_follows_surviving_branches() {
    use normal::{Established, Support};
    let owner: RecordKey = "classes:bYDXk9HUMKOuym9h".parse().unwrap();
    let skill = named("Arcana");
    let facts = [
        Support {
            source: location(owner.clone()),
            level: 1,
            fact: Established::Training(skill.clone()),
        },
        Support::companion(
            &owner,
            "/system/items/familiar/uuid".into(),
            1,
            "classfeatures:yksPhweBZYVCsE1A".parse().unwrap(),
            "Familiar (Witch)".into(),
            CompanionCapability::Familiar,
        ),
    ];
    let familiar = Fact::Test(EntryTest::Companion {
        capability: CompanionCapability::Familiar,
        label: "a familiar".into(),
    });
    let training = need(skill.clone(), Trained);
    let clauses = single(all(vec![training.clone(), familiar.clone()]));
    let tree = requirements(&clauses);
    for level in [1, 2] {
        let result = qualify(
            &owner,
            &target(),
            Route::Native { level },
            &facts,
            &[],
            &tree,
        );
        assert_eq!(result.residual, tree);
        assert_eq!(result.normal_entry.as_deref(), Some(&tree[0].children[1..]));
        assert_eq!(result.entry_evidence.len(), usize::from(level));
        assert_eq!(result.entry_evidence[0].path, tree[0].children[0].path);
        if level == 2 {
            assert_eq!(result.entry_evidence[1].path, tree[0].children[1].path);
        }
    }
    let choices = single(any(vec![familiar.clone(), training]));
    let choice = requirements(&choices);
    let result = qualify(
        &owner,
        &target(),
        Route::Native { level: 2 },
        &facts,
        &[],
        &choice,
    );
    assert_eq!(result.normal_entry, Some(vec![]));
    assert_eq!(result.entry_evidence.len(), 1);
    assert_eq!(result.entry_evidence[0].path, choice[0].children[1].path);
    let ordinary = single(familiar);
    let context = qualify(
        &owner,
        &target(),
        Route::Native { level: 2 },
        &facts,
        &[],
        &requirements(&ordinary),
    );
    assert_eq!(context.normal_entry, None);
    assert_eq!(context.entry_evidence.len(), 1);
    let higher = single(need(skill, Expert));
    let result = qualify(
        &owner,
        &target(),
        Route::Native { level: 2 },
        &facts,
        &[],
        &requirements(&higher),
    );
    assert_eq!(result.normal_entry, None);
    assert!(result.entry_evidence.is_empty());
    let result = qualify(&owner, &target(), Route::Offer, &facts, &[], &tree);
    assert_eq!(result.normal_entry, None);
    assert!(result.entry_evidence.is_empty());
}
