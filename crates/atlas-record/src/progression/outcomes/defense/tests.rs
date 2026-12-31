use super::*;
use crate::progression::tests::{GrantFixture, record};
use atlas_domain::GuardTest;
use atlas_domain::{Grant, OutcomeTrigger};
use serde_json::json;

fn award(has_pieces: bool, level: u8) -> Grant {
    // Use the reviewed clause to exercise the actual compiler and grade even
    // when the full source checkout is unavailable.
    let id = if has_pieces {
        "h1TgAE6YeoiJnmex"
    } else {
        "8foxmfC6FFT3oYpV"
    };
    let key = atlas_domain::RecordKey::parse(&format!("feats-srd:{id}")).unwrap();
    let review = reviewed::CATALOG.as_ref().unwrap()[&key]
        .review
        .as_ref()
        .unwrap();
    let owner = record(
        "feats-srd",
        json!({
            "_id": id, "name":"Training", "type":"feat",
            "system":{"level":{"value":level}, "description":{"value":review.clause}}
        }),
    );
    let mut support = GrantFixture::default();
    if has_pieces {
        let partial = support.interpret(&owner);
        assert!(partial.grants[0].equipment.is_empty());
        assert!(
            partial
                .diagnostics
                .iter()
                .any(|d| d.reason == ProficiencyIssue::MissingWitness)
        );
        for (id, name) in [
            ("LF7HSNnlGxLJyDZS", "Hellknight Breastplate"),
            ("U6XqhSFUUowHnnkk", "Hellknight Half Plate"),
            ("lCgXeV52eYYl5cUX", "Hellknight Plate"),
        ] {
            support.observe(&record(
                "equipment-srd",
                json!({"_id":id, "name":name, "type":"armor", "system":{}}),
            ));
        }
    }
    let result = support.interpret(&owner);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.grants.len(), 1);
    result.grants.into_iter().next().unwrap()
}

#[test]
fn additive_training_preserves_declared_armor_order() {
    let grant = award(false, 2);
    assert_eq!(
        grant
            .rank_steps()
            .map(|(_, b)| b.effect)
            .filter(|p| p.rank == Trained)
            .map(|p| (p.subject.clone(), p.eligibility.is_some()))
            .collect::<Vec<_>>(),
        [
            (subject(Light), false),
            (subject(Medium), false),
            (subject(Heavy), true)
        ]
    );
}

#[test]
fn the_training_passage_is_required_even_if_the_equipment_is_mentioned_elsewhere() {
    let owner = record(
        "feats-srd",
        json!({
            "_id": "h1TgAE6YeoiJnmex", "name": "Training", "type": "feat",
            "system":{"description":{"value":"<p>You receive @UUID[Compendium.pf2e.equipment-srd.Item.Hellknight Plate].</p>"}}
        }),
    );
    let partial = proficiency_evidence(&owner);
    assert!(partial.grants.is_empty());
    assert!(
        partial
            .diagnostics
            .iter()
            .any(|d| d.reason == ProficiencyIssue::MissingWitness)
    );
}

#[test]
fn prior_training_only_controls_additional_armor_and_stays_with_every_rank() {
    let prior = Condition::All(
        [Light, Medium]
            .map(|c| {
                Condition::Test(GuardTest::PriorRank {
                    subject: subject(c),
                    comparison: GrantComparison::AtLeast,
                    rank: ProficiencyState::Ranked(Trained),
                })
            })
            .into(),
    );
    let sentinel = award(false, 2);
    assert_eq!(sentinel.rank_steps().count(), 12);
    for (_, branch) in sentinel.rank_steps() {
        let p = branch.effect;
        assert_eq!(
            p.eligibility.as_ref(),
            (p.subject == subject(Heavy)).then_some(&prior)
        );
    }
    let armiger = award(true, 4);
    assert_eq!(
        armiger
            .equipment
            .iter()
            .map(|e| e.eligibility.as_ref())
            .collect::<Vec<_>>(),
        [None, Some(&prior), Some(&prior)]
    );
    assert_eq!(armiger.rank_steps().count(), 4);
    assert!(
        armiger
            .rank_steps()
            .all(|(_, b)| b.effect.subject == subject(Light) && b.effect.eligibility.is_none())
    );
}

#[test]
fn class_proficiency_is_a_trigger_not_an_automatic_increase_at_thirteen() {
    let trigger = |category, rank| {
        Condition::Test(GuardTest::ClassFeatureRank {
            class: None,
            subject: ProficiencySubject::ClassCategory { category },
            rank,
        })
    };
    for level in [2, 15] {
        let grant = award(false, level);
        assert_eq!(grant.rank_steps().count(), 12);
        for (_, branch) in grant.rank_steps() {
            let p = branch.effect;
            assert!(p.level.is_none());
            if p.rank == Trained {
                assert!(branch.activation.is_none());
                assert_eq!(branch.timing.trigger, OutcomeTrigger::Acquisition);
                assert_eq!(branch.timing.earliest_level, Some(level));
                continue;
            }
            assert_eq!(branch.timing.trigger, OutcomeTrigger::Unknown);
            assert_eq!(branch.timing.earliest_level, None);
            let Some(Condition::Any(triggers)) = branch.activation else {
                panic!("missing triggers")
            };
            assert_eq!(triggers.len(), 2 + usize::from(p.rank == Expert));
            for category in [Light, Medium, Heavy] {
                assert_eq!(
                    triggers.contains(&trigger(category, p.rank)),
                    p.subject != subject(category)
                );
            }
            let unarmored = Condition::All(vec![
                trigger(Unarmored, Expert),
                ActivationCondition::Test(GuardTest::Level {
                    comparison: GrantComparison::AtLeast,
                    level: 13,
                }),
            ]);
            assert_eq!(triggers.contains(&unarmored), p.rank == Expert);
        }
    }
}
