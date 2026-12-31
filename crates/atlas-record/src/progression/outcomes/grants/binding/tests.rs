use super::*;
use atlas_domain::GuardTest;
use serde_json::{Value, json};

fn declaration(awards: Value) -> Training {
    serde_json::from_value(json!({"digest":"0".repeat(64),"award":awards})).unwrap()
}
fn resolve(awards: Value) -> ProficiencyEvidence {
    let mut defs = declaration(awards);
    assert!(defs.valid());
    let text = defs
        .award
        .iter()
        .map(|a| a.clause.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let record = crate::progression::tests::record(
        "feats-srd",
        json!({
            "_id":"SyntheticGrant01","type":"feat","name":"Unseen",
            "system":{"description":{"value":format!("<p>{text}</p>")},"actionType":{"value":"passive"},"level":{"value":1},"rules":[]}
        }),
    );
    assert!(proficiency_evidence(&record).grants.is_empty());
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        unreachable!()
    };
    let context = Context {
        record: &record,
        item,
        rules: &RuleInputs::read(&record),
    };
    let mut inputs = Inputs::new(context.rules);
    defs.digest = defs.digest(&context, &mut inputs).unwrap();
    let mut decisions = SourceDecisions::default();
    defs.resolve(&context).apply(&context, &mut decisions);
    decisions.finish(None)
}

#[test]
fn new_subjects_compose_without_a_parser() {
    let result = resolve(json!([
        {"key":"fixed","clause":"You gain expert training in Society.",
        "grant":[{"subjects":["Society"],"rank":"expert"}]},
        {"key":"choice","clause":"Choose Sailing Lore or Fishing Lore.","picks":1,
         "grant":[{"selection":"named","subjects":["Sailing Lore","Fishing Lore"],"option":0}]},
        {"key":"upgrade","clause":"You also gain Town Lore.",
        "grant":[{"subjects":["Town Lore"],"selection":"automatic","rank":"trained_or_expert"}]},
        {"key":"schedule","clause":"Choose two Lore skills.","picks":2,
         "grant":[{"subjects":["any_lore"],"selection":"open","position":1,"then":[{"level":5,"rank":"expert"}]},
                  {"subjects":["any_lore"],"selection":"open","position":2,"then":[{"level":7,"rank":"expert"}]}]}
    ]));
    assert!(result.diagnostics.is_empty());
    let [fixed, choice, upgraded, schedule] = result.grants.as_slice() else {
        panic!("expected four awards")
    };
    assert_eq!(fixed.ranks().next().unwrap().2.rank, Rank::Expert);
    let choice = choice.rank_options().next().unwrap();
    assert_eq!(choice.picks, 1);
    assert_eq!(choice.effects.len(), 2);
    for (i, b) in choice.effects.iter().enumerate() {
        assert_eq!(b.effect.option, Some(i));
        assert_eq!(b.effect.selection, OutcomeSelection::Named);
    }
    assert_eq!(upgraded.rank_steps().count(), 2);
    for ((_, b), rank) in upgraded.rank_steps().zip([Rank::Trained, Rank::Expert]) {
        let r = b.effect;
        assert_eq!(r.rank, rank);
        assert!(
            matches!(b.activation,Some(ActivationCondition::Test(GuardTest::PriorRank{subject,comparison:GrantComparison::Exact,rank:previous})) if subject==&r.subject && *previous==rank.preceding())
        );
    }
    assert_eq!(
        schedule
            .ranks()
            .map(|(_, _, p)| (p.pick(), p.level))
            .collect::<Vec<_>>(),
        [
            (Some(1), None),
            (Some(1), Some(5)),
            (Some(2), None),
            (Some(2), Some(7))
        ]
    );
}

#[test]
fn mixed_decisions_cannot_be_partly_replaced() {
    let mut defs = declaration(
        json!([{"key":"fixed","clause":"Learn Arcana.","claim":["system.skills.arcana.rank"]}]),
    );
    let owner = crate::progression::tests::record(
        "feats-srd",
        json!({
            "_id":"UnrelatedClaim01","name":"Unseen","type":"feat","system":{
              "description":{"value":"Learn Arcana."},"actionType":{"value":"passive"},
              "rules":[{"key":"ActiveEffectLike","path":"system.skills.arcana.rank","value":1,"mode":"upgrade"},
                       {"key":"ActiveEffectLike","path":"system.skills.society.rank","value":1,"mode":"upgrade"}]
            }
        }),
    );
    let SourceNodeView::Item(item) = SourceNodeView::from(owner.source()) else {
        unreachable!()
    };
    let rules = RuleInputs::read(&owner);
    let context = Context {
        record: &owner,
        item,
        rules: &rules,
    };
    let mut inputs = Inputs::new(context.rules);
    defs.digest = defs.digest(&context, &mut inputs).unwrap();
    let mut decisions = SourceDecisions::default();
    decisions.grants.declare(
        "pair".into(),
        Picks::One,
        ["Arcana", "Society"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                PendingRank::fixed(
                    format!("/system/rules/{i}"),
                    subject(name).unwrap(),
                    Rank::Trained,
                )
            }),
    );
    assert!(defs.compose(&context, &inputs, &decisions.grants).is_none());
    defs.resolve(&context).apply(&context, &mut decisions);
    assert!(decisions.grants.0.is_empty());
    assert!(
        decisions
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
}

#[test]
fn repeated_and_unbound_claims_are_invalid() {
    assert!(
        !declaration(json!([{"key":"choice","clause":"Choose a skill.","picks":1,
            "claim":["system.skills.{item|flags.system.rulesSelections.unknown}.rank"]}]))
        .valid()
    );
    let first = json!({"clause":"Training.","key":"first","claim":["system.skills.arcana.rank"]});
    let mut other = first.clone();
    other["key"] = json!("other");
    assert!(!declaration(json!([first, other])).valid());
    assert!(!declaration(json!([{"clause":"Training.","key":"first","claim":["system.skills.arcana.rank"],"restriction":"unsupported"}])).valid());
    for bad in [
        json!({"subjects":["Arcana"],"different":"previous"}),
        json!({"subjects":["unknown"]}),
        json!({"subjects":["Arcana"],"rank":"trained_or_expert","requires":"trained"}),
        json!({"subjects":["Arcana"],"rank":"trained_or_expert","then":[{"rank":"master","level":7}]}),
        json!({"subjects":["Arcana"],"prompt":"missing"}),
        json!({"subjects":["Society"],"source":0}),
        json!({"subjects":["Arcana"],"then":[{"rank":"trained","level":1}]}),
    ] {
        assert!(!declaration(json!([{"key":"test","clause":"Learn.","grant":[bad]}])).valid());
    }
}

#[test]
fn a_written_option_is_one_unique_pair_without_a_producer() {
    let choice = json!({
        "key":"source","clause":"Choose a source.","picks":1,
        "options":[
            {"label":"Trees","subjects":["Nature"]},
            {"label":"Stars","subjects":["Astronomy Lore"]}
        ]
    });
    let e = resolve(json!([choice]));
    let branch = e.grants[0].rank_options().next().unwrap();
    assert_eq!(branch.picks, 1);
    assert_eq!(branch.effects.len(), 2);
    assert!(branch.effects.iter().all(|b| b.effect.producer.is_none()));
    for invalid in [
        json!({"label":"Trees","subjects":["Arcana"]}),
        json!({"label":"Stars","subjects":["Nature"]}),
        json!({"label":"Stars","subjects":["any_skill"]}),
        json!({"label":"Stars","subjects":["Arcana","Athletics"]}),
    ] {
        let mut changed = choice.clone();
        changed["options"][1] = invalid;
        assert!(!declaration(json!([changed])).valid());
    }
}

#[test]
fn a_named_choice_can_require_prior_training_in_a_different_skill() {
    let e = resolve(json!([{
        "key":"upgrade","clause":"Learn.","picks":1,
        "grant":[{"subjects":["Nature","Arcana"],"selection":"named","rank":"expert","option":0,"also_trained":"Nature"}]
    }]));
    let rows = e.bindings();
    assert_eq!(rows.len(), 2);
    for (row, skill) in rows.iter().zip(["Nature", "Arcana"]) {
        assert_eq!(row.effect.subject, Subject::Skill { name: skill.into() });
        assert!(row.context.availability.is_none());
        assert_eq!(
            row.effect.eligibility,
            Some(ActivationCondition::Test(GuardTest::PriorRank {
                subject: Subject::Skill {
                    name: "Nature".into()
                },
                comparison: GrantComparison::AtLeast,
                rank: ProficiencyState::Ranked(Rank::Trained),
            }))
        );
    }
}

#[test]
fn old_ordinals_and_conflicting_rank_forms_are_rejected_at_load() {
    for award in [
        json!({"claim":[0], "paths":["system.skills.arcana.rank"]}),
        json!({"grant":[{"subjects":["Arcana"],"upgrade_if_trained":true,"rank":"master"}]}),
        json!({"grant":[{"subjects":["Arcana"],"prompt":1}]}),
        json!({"grant":[{"subjects":["Arcana"],"rule":1}]}),
    ] {
        let mut input = json!({"key":"example","clause":"Training."});
        input
            .as_object_mut()
            .unwrap()
            .extend(award.as_object().unwrap().clone());
        assert!(serde_json::from_value::<Award>(input).is_err());
    }
}
