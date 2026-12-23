use super::ClassPreparation;
use super::reading::ClassSlot;
use crate::progression::{ProficiencyLink, RuleInputs};
use crate::source_record::{
    SourceBackedRecord, SourceReferenceIndex, resolve_source_relationships,
};
use atlas_domain::{
    ActivationCondition, Advancement, Capability, CapabilityGuard, ChangeOperation,
    ClassTraditionSource, Effect, GrantLifetime, GuardTest, OutcomeTrigger, RecordKey,
    SpellTradition,
};
use atlas_foundry_model::{SourceContext, admit_document_source};
use sha2::{Digest, Sha256};

fn pinned(pack: &str, file: &str) -> (SourceBackedRecord, String) {
    let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
    let bytes = std::fs::read(root.join("packs/pf2e").join(format!("{file}.json"))).unwrap();
    let dto = admit_document_source("Item", SourceContext::new(pack, file, "$"), &bytes)
        .unwrap()
        .model
        .unwrap();
    (
        SourceBackedRecord::new(pack, dto).unwrap(),
        format!("{:x}", Sha256::digest(&bytes)),
    )
}

#[test]
#[ignore = "requires the pinned PF2e export in ATLAS_PF2E_SOURCE"]
fn pinned_spell_lists_require_both_verified_sources_and_the_declared_grant() {
    use ClassTraditionSource::{Bloodline, Eidolon, Patron};
    use SpellTradition::{Arcane, Divine, Occult, Primal};
    let dependent = &[Arcane, Divine, Occult, Primal][..];
    for (class_name, feature_name, source, lists) in [
        ("animist", "animist-apparition", None, &[Divine][..]),
        ("bard", "bard", None, &[Occult]),
        ("cleric", "cleric", None, &[Divine]),
        ("druid", "druid", None, &[Primal]),
        ("magus", "magus/magus", None, &[Arcane]),
        ("necromancer", "necromancer/necromancer", None, &[Occult]),
        ("oracle", "oracle", None, &[Divine]),
        ("psychic", "psychic", None, &[Occult]),
        ("sorcerer", "sorcerer", Some(Bloodline), dependent),
        ("summoner", "summoner/summoner", Some(Eidolon), dependent),
        ("witch", "witch", Some(Patron), dependent),
        ("wizard", "wizard", None, &[Arcane]),
    ] {
        let (class, class_hash) = pinned("classes", &format!("classes/{class_name}"));
        let (feature, feature_hash) = pinned(
            "classfeatures",
            &format!("class-features/{feature_name}-spellcasting"),
        );
        let mut references = SourceReferenceIndex::default();
        references.insert_source(class.key(), class.source());
        references.insert_source(feature.key(), feature.source());
        let edges = resolve_source_relationships(&class, Some(&references));
        let links = ProficiencyLink::prepared(&[], &edges);
        let mut inputs = ClassPreparation::default();
        let rules = RuleInputs::read(&feature);
        inputs.observe(&rules, "changed");
        inputs.observe_slots(&class, &class_hash, &links);
        assert!(inputs.spell_list_grant(&feature).is_none(), "{class_name}");
        inputs.observe(&rules, &feature_hash);
        inputs.observe_slots(&class, "changed", &links);
        assert!(inputs.spell_list_grant(&feature).is_none(), "{class_name}");
        inputs.observe_slots(&class, &class_hash, &[]);
        assert!(inputs.spell_list_grant(&feature).is_none(), "{class_name}");

        inputs.observe_slots(&class, &class_hash, &links);
        assert!(inputs.spell_list_grant(&class).is_none(), "{class_name}");
        let grant = inputs
            .spell_list_grant(&feature)
            .unwrap_or_else(|| panic!("{class_name}"));
        assert!(grant.choice.is_none() && grant.prompts.is_empty());
        assert_eq!(grant.steps.len(), lists.len(), "{class_name}");
        for (step, &tradition) in grant.steps.iter().zip(lists) {
            assert_eq!(step.timing.earliest_level, Some(1));
            assert_eq!(step.timing.trigger, OutcomeTrigger::Acquisition);
            assert!(step.option.is_none());
            assert_eq!(
                step.condition,
                source.map(|source| ActivationCondition::Test(GuardTest::Capability {
                    test: CapabilityGuard::ClassTradition { source, tradition },
                })),
                "{class_name}"
            );
            let [Effect::Advancement(effect)] = step.effects.as_slice() else {
                panic!("expected one advancement for {class_name}")
            };
            let Advancement::Capability(change) = effect.as_ref() else {
                panic!("expected list access for {class_name}")
            };
            assert_eq!(
                change.target,
                Capability::SpellList { tradition },
                "{class_name}"
            );
            assert_eq!(change.field, "/system/description/value");
            assert_eq!(change.operation, ChangeOperation::Grant);
            assert_eq!(change.lifetime, GrantLifetime::Permanent);
            assert_eq!(change.level, None);
        }
    }
}

#[test]
fn spell_list_access_requires_one_matching_first_level_slot() {
    let feature = crate::progression::tests::record(
        "classfeatures",
        serde_json::json!({
            "_id": "fEOj0eOBe34qYdAa", "name":"Bard Spellcasting", "type": "feat",
            "system": {"category":"classfeature","level":{"value":1},"traits":{"value":["bard"]}}
        }),
    );
    let class = RecordKey::parse("classes:3gweRQ5gn7szIWAv").unwrap();
    let mut inputs = ClassPreparation::default();
    inputs.observe(
        &RuleInputs::read(&feature),
        "ccac9bcdabe605d53cd617936a12d7e7d3c0e16ee48066f507a3bf6c279dba5e",
    );
    let slot = |level| ClassSlot {
        level,
        target: feature.key().clone(),
        field: "/system/items/test".into(),
    };
    let wrong_target = ClassSlot {
        target: RecordKey::parse("classfeatures:AvNbdGSOTWNRgcxs").unwrap(),
        ..slot(Some(1))
    };
    for slots in [
        vec![slot(None)],
        vec![slot(Some(2))],
        vec![wrong_target],
        vec![slot(Some(1)), slot(Some(1))],
        vec![slot(Some(1)), slot(Some(5))],
    ] {
        inputs.slots.insert(class.clone(), slots);
        assert!(inputs.spell_list_grant(&feature).is_none());
    }
    inputs.slots.insert(class, vec![slot(Some(1))]);
    assert!(inputs.spell_list_grant(&feature).is_some());
}
