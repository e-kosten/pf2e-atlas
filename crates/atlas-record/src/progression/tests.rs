use crate::progression::{EntryConditionExt, EntryTest};
use atlas_domain::GuardTest;
mod backgrounds;
mod build_conditions;
mod build_facts;
mod declarations;
mod deferred;
mod evidence;
mod lore;
mod mixed;
mod outcomes;
mod qualified_casting;
mod qualified_requirements;
mod reviewed;

use super::*;
use crate::source_content::{ContentAudience, ContentVisibilityRule};
use crate::source_record::{SourceReferenceIndex, prepare_record_content};
use atlas_domain::{ActorSave, ClassProficiency};
use atlas_foundry_model::{SourceContext, admit_document_source};
use serde_json::{Value, json};
use std::sync::LazyLock;

/// Resolve links against the sources admitted to this fixture.
#[derive(Default)]
pub(super) struct GrantFixture {
    pub(super) support: ProficiencySupport,
    index: SourceReferenceIndex,
}
impl GrantFixture {
    pub(super) fn observe(&mut self, record: &SourceBackedRecord) {
        self.support
            .observe(&crate::progression::RuleInputs::read(record));
        self.index.insert_source(record.key(), record.source());
    }
    pub(super) fn interpret(&self, owner: &SourceBackedRecord) -> ProficiencyEvidence {
        super::outcomes::links::resolve(&self.support, owner, &self.index).0
    }
}

pub(super) fn visit(dir: &std::path::Path, check: &mut impl FnMut(&str, Value)) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, check)
        } else if path.extension().is_some_and(|e| e == "json") {
            let doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            if doc["system"].is_object() {
                check(path.to_str().unwrap(), doc)
            }
        }
    }
}

fn capability_steps(
    record: &SourceBackedRecord,
) -> Vec<(
    atlas_domain::Advancement,
    Option<atlas_domain::CapabilityGuard>,
)> {
    use atlas_domain::{ActivationCondition, Effect, GuardTest};
    capabilities::from_record(&RuleInputs::read(record))
        .into_iter()
        .flat_map(|g| g.steps)
        .flat_map(|step| {
            let guard = match step.condition {
                Some(ActivationCondition::Test(GuardTest::Capability { test })) => Some(test),
                None => None,
                _ => panic!("unexpected capability condition"),
            };
            step.effects.into_iter().map(move |e| {
                let Effect::Advancement(a) = e else {
                    panic!("unexpected capability effect")
                };
                (*a, guard.clone())
            })
        })
        .collect()
}

fn capabilities(record: &SourceBackedRecord) -> Vec<atlas_domain::Advancement> {
    capability_steps(record)
        .into_iter()
        .map(|(a, _)| a)
        .collect()
}

pub(super) fn record(pack: &str, source: Value) -> SourceBackedRecord {
    let body = serde_json::to_vec(&source).unwrap();
    let admission = admit_document_source(
        "Item",
        SourceContext::new(pack, "progression fixture", "$"),
        &body,
    )
    .unwrap();
    SourceBackedRecord::new(pack, admission.model.unwrap()).unwrap()
}

/// Stored clauses keep their source order. Graph keys additionally strip
/// wording, canonicalize sets, and scope context-dependent requirements.
#[test]
fn indexed_requirements_preserve_storage_and_subject_keys() {
    let owner = "feats-srd:MappedRank000001".parse().unwrap();
    let rank =
        r#"{"kind":"proficiency","minimum":"expert","subject":{"kind":"skill","name":"Crafting"}}"#;
    let companion = r#"{"capability":"animal_companion","kind":"companion"}"#;
    assert_eq!(
        skill_rank_subject_key(
            ProficiencySubject::Skill {
                name: "Crafting".into()
            },
            ProficiencyRank::Expert,
        )
        .unwrap(),
        rank
    );
    assert_eq!(
        companion_subject_key(CompanionCapability::AnimalCompanion).unwrap(),
        companion
    );

    for (stored, key) in [
        (
            r#"{"kind":"proficiency","subject":{"kind":"skill","name":"Crafting"},"minimum":"expert"}"#,
            rank,
        ),
        (
            r#"{"kind":"companion","capability":"animal_companion","label":"Animal companion"}"#,
            companion,
        ),
        (
            r#"{"kind":"casting","requirement":{"kind":"qualified","criterion":{"kind":"class_spell_list","traditions":["primal","divine"]}},"evidence":{"kind":"authored","label":"Divine or primal"}}"#,
            r#"{"kind":"casting","requirement":{"criterion":{"kind":"class_spell_list","traditions":["divine","primal"]},"kind":"qualified"}}"#,
        ),
        (
            r#"{"kind":"build_condition","condition":{"kind":"selection","requirement":{"kind":"kinetic_element_count","count":{"kind":"at_least","count":2}}},"label":"Two elements"}"#,
            r#"{"condition":{"kind":"selection","requirement":{"count":{"count":2,"kind":"at_least"},"kind":"kinetic_element_count"}},"context_owner":"feats-srd:MappedRank000001","kind":"build_condition"}"#,
        ),
    ] {
        let stored = format!(r#"{{"kind":"test","value":{stored}}}"#);
        let expression: EntryCondition = serde_json::from_str(&stored).unwrap();
        assert_eq!(serde_json::to_string(&expression).unwrap(), stored);
        assert_eq!(
            expression.progression_subject(&owner).unwrap(),
            Some(ProgressionSubject::Requirement(key.into()))
        );
    }
}

#[test]
fn proficiency_outcomes_exclude_equipment_and_spinoff_rules() {
    for (pack, kind, rule_fields) in [
        ("equipment-srd", "equipment", json!({})),
        (
            "equipment-srd",
            "equipment",
            json!({"requiresEquipped": false, "requiresInvestment": false}),
        ),
        ("feats-srd", "feat", json!({"spinoff": "example-grant"})),
    ] {
        let mut rule = json!({
            "key": "ActiveEffectLike",
            "mode": "upgrade",
            "path": "system.skills.medicine.rank",
            "value": 2
        });
        rule.as_object_mut()
            .unwrap()
            .extend(rule_fields.as_object().unwrap().clone());
        let source = record(
            pack,
            json!({"_id": "RankGrantTest001", "type": kind, "name": "Rank Grant",
                   "system": {"rules": [rule]}}),
        );
        assert!(
            proficiency_evidence(&source).bindings().is_empty(),
            "{kind}: {rule_fields}"
        );
    }
}

fn feat(pack: &str, id: &str, name: &str, clauses: &[&str]) -> SourceBackedRecord {
    let clauses: Vec<_> = clauses.iter().map(|text| json!({"value": text})).collect();
    record(
        pack,
        json!({"_id": id, "type": "feat", "name": name, "system": {
            "prerequisites": {"value": clauses}, "category": "class", "traits": {"value": []}
        }}),
    )
}

fn class_option(id: &str, name: &str, class_trait: &str, tag: &str) -> SourceBackedRecord {
    record(
        "classfeatures",
        json!({"_id": id, "type": "feat", "name": name, "system": {
            "category": "classfeature", "traits": {"value": [class_trait], "otherTags": [tag]}
        }}),
    )
}

fn class_feat(class_trait: &str, clauses: &[&str]) -> SourceBackedRecord {
    let clauses: Vec<_> = clauses.iter().map(|text| json!({"value": text})).collect();
    record(
        "feats-srd",
        json!({"_id": "ClassChoiceFeat1", "type": "feat", "name": "Class Feat", "system": {
            "category": "class", "traits": {"value": [class_trait]},
            "prerequisites": {"value": clauses}
        }}),
    )
}

fn progression(
    record: &SourceBackedRecord,
    index: &ProgressionIndex,
    resolver: &SourceReferenceIndex,
) -> Option<ProgressionRecord> {
    progression_at(
        record,
        "packs/pf2e/feats/archetype/medic/example.json",
        index,
        resolver,
    )
}

fn pin() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e")
}

pub(super) fn fixture(path: &str) -> Value {
    let file = pin().join(format!("{path}.json"));
    let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

pub(super) fn progression_at(
    record: &SourceBackedRecord,
    path: &str,
    index: &ProgressionIndex,
    resolver: &SourceReferenceIndex,
) -> Option<ProgressionRecord> {
    let content = prepare_record_content(
        record,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        None,
        Some(resolver),
    );
    prepare(&RuleInputs::read(record), path, index, &content)
}

#[test]
fn shared_archetype_alternatives_resolve_the_written_dedication_qualifier() {
    let dedication = |id, title| {
        record(
            "feats-srd",
            json!({"_id":id,"type":"feat","name":title,
                "system":{"category":"class","traits":{"value":["archetype","dedication"]}}
            }),
        )
    };
    let acrobat = dedication("AcrobatDedic0001", "Acrobat Dedication");
    let gladiator = dedication("GladiatDedic0001", "Gladiator Dedication");
    let sentinel = dedication("SentinelDedi0001", "Sentinel Dedication");
    let background = record(
        "backgrounds",
        json!({"_id":"AcrobatBackg0001","type":"background","name":"Acrobat","system":{}}),
    );
    let guardian = record(
        "classes",
        json!({"_id":"GuardianClas0001","type":"class","name":"Guardian","system":{}}),
    );
    let guardian_dedication = dedication("GuardianDedi0001", "Guardian Dedication");
    let mut index = ProgressionIndex::new().unwrap();
    for candidate in [
        &acrobat,
        &gladiator,
        &sentinel,
        &background,
        &guardian,
        &guardian_dedication,
    ] {
        index.insert(candidate, "fixture.json");
    }
    let resolver = SourceReferenceIndex::default();
    let raw = "Acrobat or Gladiator Dedication";
    let fight = feat(
        "feats-srd",
        "Choreography0001",
        "Fight Choreography",
        &[raw],
    );
    let path = "packs/pf2e/feats/archetype/shared-archetype-feats/fight-choreography.json";
    let result = progression_at(&fight, path, &index, &resolver).unwrap();
    assert_eq!(
        result
            .record_targets()
            .iter()
            .map(|target| target.target_key)
            .collect::<Vec<_>>(),
        [acrobat.key(), gladiator.key()]
    );
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected alternative dedications");
    };
    let EntryCondition::Test(EntryTest::Record {
        text_range: Some(range),
        ..
    }) = children[0]
    else {
        panic!("expected exact shorthand span");
    };
    assert_eq!(&raw[range.start..range.end], "Acrobat");

    let class_feat = feat(
        "feats-srd",
        "MightyBulwrk0001",
        "Mighty Bulwark",
        &["Guardian or Sentinel Dedication"],
    );
    let result = progression_at(
        &class_feat,
        "packs/pf2e/feats/class/guardian/mighty-bulwark.json",
        &index,
        &resolver,
    )
    .unwrap();
    assert_eq!(result.record_targets()[0].target_key, guardian.key());

    index.exclude_name("feats-srd", "Acrobat Dedication");
    let result = progression_at(&fight, path, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved {
            text: raw.to_owned()
        })
    );
}

#[test]
fn bare_capabilities_and_ancestry_variants_do_not_bind_to_one_record() {
    let names = [
        "Animal Companion",
        "Familiar",
        "Scurry!",
        "Scurry! (Gremlin)",
    ];
    let mut index = ProgressionIndex::new().unwrap();
    for (i, name) in names.into_iter().enumerate() {
        index.insert(
            &feat("feats-srd", &format!("Alternative{i:05}"), name, &[]),
            "fixture.json",
        );
    }
    let source = feat(
        "feats-srd",
        "OtherFeat0000001",
        "Example",
        &[
            "Animal Companion or Familiar",
            "Animal Companion feat",
            "Scurry!",
            "Scurry! (Gremlin)",
        ],
    );
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    assert_eq!(result.record_targets().len(), 1);
    assert_eq!(
        result.record_targets()[0].target_key.to_string(),
        "feats-srd:Alternative00003"
    );
}

#[test]
fn alternative_spans_keep_the_exact_record_and_rank_structure() {
    let medicine = feat("feats-srd", "MedicineFeat0001", "Battle Medicine", &[]);
    let heritage = record(
        "heritages",
        json!({"_id": "BuddingCentaur01", "type": "heritage", "name": "Budding Speaker Centaur", "system": {}}),
    );
    let raw = "  Budding Speaker Centaur heritage or Battle Medicine.  ";
    let source = feat(
        "feats-srd",
        "DoctorFeat000001",
        "Speaker's Defense",
        &[
            raw,
            "trained in Medicine and Diplomacy",
            "Charisma +2 or the ability to cast spells",
        ],
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&medicine, "packs/pf2e/feats/skill/battle-medicine.json");
    index.insert(
        &heritage,
        "packs/pf2e/heritages/centaur/budding-speaker-centaur.json",
    );
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    let targets = result.record_targets();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].target_key, heritage.key());
    assert_eq!(targets[1].target_key, medicine.key());
    assert_eq!(
        targets[1].leaf_path,
        "/requirements/0/expression/children/1"
    );
    let EntryCondition::Any(children) = &result.requirements[0].expression else {
        panic!("expected alternatives");
    };
    let EntryCondition::Test(EntryTest::Record {
        text_range: Some(range),
        ..
    }) = children[1]
    else {
        panic!("expected exact source range");
    };
    assert_eq!(&raw[range.start..range.end], "Battle Medicine");
    assert!(matches!(
        result.requirements[1].expression,
        EntryCondition::All(ref children) if children.len() == 2
    ));
    assert!(matches!(
        result.requirements[2].expression,
        EntryCondition::Any(ref children)
            if matches!(children[0], EntryCondition::Test(EntryTest::AttributeMinimum{ minimum: 2, .. }))
                && matches!(children[1], EntryCondition::Test(EntryTest::Unresolved{ .. }))
    ));
}

#[test]
fn excluded_and_ambiguous_titles_remain_unresolved() {
    let medicine = feat("feats-srd", "MedicineFeat0001", "Battle Medicine", &[]);
    let duplicate = feat("feats-srd", "MedicineFeat0002", "Battle Medicine", &[]);
    let source = feat(
        "feats-srd",
        "DoctorFeat000001",
        "Medic Dedication",
        &["Battle Medicine"],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.insert(&medicine, "packs/pf2e/feats/skill/battle-medicine.json");
    assert_eq!(
        progression(&source, &index, &resolver)
            .unwrap()
            .record_targets()
            .len(),
        1
    );
    index.insert(
        &duplicate,
        "packs/pf2e/feats/skill/battle-medicine-legacy.json",
    );
    assert!(
        progression(&source, &index, &resolver)
            .unwrap()
            .record_targets()
            .is_empty()
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&medicine, "packs/pf2e/feats/skill/battle-medicine.json");
    index.exclude_name("feats-srd", "Battle Medicine");
    assert!(
        progression(&source, &index, &resolver)
            .unwrap()
            .record_targets()
            .is_empty()
    );
}

#[test]
fn explicit_foundry_reference_retains_identity_despite_title_collision() {
    let medicine = feat("feats-srd", "MedicineFeat0001", "Battle Medicine", &[]);
    let duplicate = feat("feats-srd", "MedicineFeat0002", "Battle Medicine", &[]);
    let source = feat(
        "feats-srd",
        "DoctorFeat000001",
        "Medic Dedication",
        &["@UUID[Compendium.pf2e.feats-srd.Item.MedicineFeat0001]{Medicine feat}"],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for target in [&medicine, &duplicate] {
        index.insert(target, "packs/pf2e/feats/skill/battle-medicine.json");
        resolver.insert_source(target.key(), target.source());
    }
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(result.record_targets()[0].target_key, medicine.key());
    assert!(matches!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Record {
            evidence: PrerequisiteEvidence::AuthoredReference,
            text_range: None,
            ..
        })
    ));
}

#[test]
fn mapping_lookup_treats_curly_and_straight_apostrophes_as_the_same_title() {
    assert_eq!(
        normalize_title("Champion’s Reaction"),
        "champion's reaction"
    );
}

#[test]
fn reviewed_mapping_resolves_whole_terms_and_preserves_authored_links() {
    let shield = feat("feats-srd", "jM72TjJ965jocBV8", "Shield Block", &[]);
    let feature = feat("classfeatures", "eZNCckLzbH3GyncH", "Shield Block", &[]);
    let medicine = feat("feats-srd", "MedicineFeat0001", "Battle Medicine", &[]);
    let source = feat(
        "feats-srd",
        "ShieldUser000001",
        "Defender",
        &[
            "  SHIELD   BLOCK.",
            "Shield Block or Battle Medicine",
            "using Shield Block",
            "@UUID[Compendium.pf2e.classfeatures.Item.eZNCckLzbH3GyncH]{Shield Block}",
        ],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for target in [&shield, &feature, &medicine] {
        index.insert(target, "fixtures/item.json");
        resolver.insert_source(target.key(), target.source());
    }
    index.exclude_name("unknown-pc-items", "Shield Block");
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Record {
            record_key: shield.key().clone(),
            label: "SHIELD   BLOCK".into(),
            evidence: PrerequisiteEvidence::ReviewedMapping,
            text_range: Some(TextRange { start: 2, end: 16 }),
        })
    );
    let targets: Vec<_> = result
        .record_targets()
        .into_iter()
        .map(|target| target.target_key)
        .collect();
    assert_eq!(
        targets,
        [shield.key(), shield.key(), medicine.key(), feature.key()]
    );
    assert!(matches!(
        result.requirements[2].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn unavailable_mapped_targets_do_not_redirect_to_a_namesake() {
    let feature = feat("classfeatures", "eZNCckLzbH3GyncH", "Shield Block", &[]);
    let renamed = feat("feats-srd", "jM72TjJ965jocBV8", "Guarded Shield", &[]);
    let action = record(
        "feats-srd",
        json!({"_id":"jM72TjJ965jocBV8","type":"action","name":"Shield Block","system":{}}),
    );
    let source = feat(
        "feats-srd",
        "ShieldUser000001",
        "Defender",
        &["Shield Block"],
    );
    for inadmissible in [None, Some(&renamed), Some(&action)] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&feature, "fixtures/feature.json");
        if let Some(target) = inadmissible {
            index.insert(target, "fixtures/target.json");
        }
        assert!(
            progression(&source, &index, &SourceReferenceIndex::default())
                .unwrap()
                .record_targets()
                .is_empty()
        );
    }
}

#[test]
fn reviewed_action_mapping_targets_the_action_without_overriding_authored_references() {
    static EMPTY_MAPPINGS: BTreeMap<String, RecordKey> = BTreeMap::new();
    let action = record(
        "actionspf2e",
        json!({"_id":"QDW9H8XLIjuW2fE4","type":"action","name":"Spellstrike","system":{}}),
    );
    let feature = feat("classfeatures", "KVj5ofUwu3VJSrVw", "Spellstrike", &[]);
    let source = feat(
        "feats-srd",
        "ActionPrereq0001",
        "Magus Feat",
        &[
            "Spellstrike",
            "@UUID[Compendium.pf2e.classfeatures.Item.KVj5ofUwu3VJSrVw]{Spellstrike}",
            "@UUID[Compendium.pf2e.actionspf2e.Item.QDW9H8XLIjuW2fE4]{Spellstrike}",
            "using Spellstrike",
        ],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let mut resolver = SourceReferenceIndex::default();
    for target in [&action, &feature] {
        index.insert(target, "fixtures/item.json");
        resolver.insert_source(target.key(), target.source());
    }
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Record {
            record_key: action.key().clone(),
            label: "Spellstrike".into(),
            evidence: PrerequisiteEvidence::ReviewedMapping,
            text_range: Some(TextRange { start: 0, end: 11 }),
        })
    );
    assert!(matches!(&result.requirements[1].expression,
        EntryCondition::Test(EntryTest::Record{ record_key, evidence: PrerequisiteEvidence::AuthoredReference, .. })
        if record_key == feature.key()
    ));
    assert!(result.requirements[2..].iter().all(|clause| matches!(
        clause.expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    )));

    let mut ordinary = ProgressionIndex::new().unwrap();
    ordinary.mappings = &EMPTY_MAPPINGS;
    for target in [&action, &feature] {
        ordinary.insert(target, "fixtures/item.json");
        let result = progression(&source, &ordinary, &resolver).unwrap();
        assert_eq!(
            result.requirements[0].expression,
            EntryCondition::Test(EntryTest::Unresolved {
                text: "Spellstrike".into(),
            })
        );
    }
}

#[test]
fn reviewed_action_entries_require_the_original_title_kind_pack_and_identity() {
    static WRONG_PACK: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "spellstrike".into(),
            "classfeatures:QDW9H8XLIjuW2fE4".parse().unwrap(),
        )])
    });
    let feature = feat("classfeatures", "KVj5ofUwu3VJSrVw", "Spellstrike", &[]);
    let wrong_kind = feat("actionspf2e", "QDW9H8XLIjuW2fE4", "Spellstrike", &[]);
    let named_action = |pack, name| {
        record(
            pack,
            json!({"_id":"QDW9H8XLIjuW2fE4","type":"action","name":name,"system":{}}),
        )
    };
    let renamed = named_action("actionspf2e", "Updated Spellstrike");
    let wrong_pack = named_action("classfeatures", "Spellstrike");
    let source = feat(
        "feats-srd",
        "ActionPrereq0001",
        "Magus Feat",
        &["Spellstrike"],
    );
    let resolver = SourceReferenceIndex::default();
    for candidate in [None, Some(&wrong_kind), Some(&renamed), Some(&wrong_pack)] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&feature, "fixtures/feature.json");
        if let Some(target) = candidate {
            index.insert(target, "fixtures/target.json");
            if target.key() == wrong_pack.key() {
                index.mappings = &WRONG_PACK;
            }
        }
        assert!(
            progression(&source, &index, &resolver)
                .unwrap()
                .record_targets()
                .is_empty()
        );
    }

    let mut index = ProgressionIndex::new().unwrap();
    index.insert(
        &named_action("actionspf2e", "Spellstrike"),
        "fixtures/action.json",
    );
    let self_reference = feat(
        "actionspf2e",
        "QDW9H8XLIjuW2fE4",
        "Spellstrike",
        &["Spellstrike"],
    );
    assert!(
        progression(&self_reference, &index, &resolver)
            .unwrap()
            .record_targets()
            .is_empty()
    );
}

#[test]
fn reviewed_action_and_feat_remain_separate_witnesses_in_an_alternative() {
    let action = record(
        "actionspf2e",
        json!({"_id":"vhO1f7oTD2s3Ncg9","type":"action","name":"Intercept Attack","system":{}}),
    );
    let shield = feat("feats-srd", "jM72TjJ965jocBV8", "Shield Block", &[]);
    let raw = "Intercept Attack or Shield Block";
    let source = feat("feats-srd", "VeejX9bGhI9di1eL", "Quick Vengeance", &[raw]);
    let mut index = ProgressionIndex::new().unwrap();
    for target in [&action, &shield] {
        index.insert(target, "fixtures/item.json");
    }
    let prepared = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    let EntryCondition::Any(children) = &prepared.requirements[0].expression else {
        panic!("expected two independent alternatives");
    };
    assert_eq!(children.len(), 2);
    for (leaf, (label, key)) in children.iter().zip([
        ("Intercept Attack", action.key()),
        ("Shield Block", shield.key()),
    ]) {
        let start = raw.find(label).unwrap();
        assert_eq!(
            leaf,
            &EntryCondition::Test(EntryTest::Record {
                record_key: key.clone(),
                label: label.into(),
                evidence: PrerequisiteEvidence::ReviewedMapping,
                text_range: Some(TextRange {
                    start,
                    end: start + label.len()
                }),
            })
        );
    }
}

#[test]
fn only_the_monster_glossary_stops_blocking_character_title_lookup() {
    let target = feat("feats-srd", "DodgingFeat00001", "Nimble Dodge", &[]);
    let same_name = json!({
        "_id": "DodgingActn00001", "type": "action", "name": "Nimble Dodge", "system": {}
    });
    let glossary = record("bestiary-ability-glossary-srd", same_name.clone());
    let action = record("actionspf2e", same_name);
    let source = feat(
        "feats-srd",
        "DodgingFeat00002",
        "Nimble Roll",
        &["Nimble Dodge"],
    );
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&target, "fixtures/feat.json");
    index.insert(&glossary, "fixtures/glossary.json");
    index.exclude_name("bestiary-ability-glossary-srd", "Nimble Dodge");
    assert_eq!(
        progression(&source, &index, &resolver)
            .unwrap()
            .record_targets()[0]
            .target_key,
        target.key()
    );
    index.insert(&action, "fixtures/player-action.json");
    assert!(
        progression(&source, &index, &resolver)
            .unwrap()
            .record_targets()
            .is_empty()
    );
}

#[test]
fn heritage_access_excludes_ignored_conditional_substituted_and_wrong_operation_rules() {
    let path = "system.details.ancestry.countsAs";
    let source = record(
        "heritages",
        json!({"_id":"BuddingCentaur01","name":"Aiuvarin","type":"heritage",
        "system":{"rules":[
            {"key":"ActiveEffectLike","mode":"add","path":path,"value":"elf"},
            {"key":"ActiveEffectLike","mode":"add","path":path,"value":"aiuvarin"},
            {"key":"ActiveEffectLike","mode":"add","path":path,"value":"gnome","ignored":true},
            {"key":"ActiveEffectLike","mode":"add","path":path,"value":"halfling","predicate":["has:feat"]},
            {"key":"ActiveEffectLike","mode":"override","path":path,"value":"human"},
            {"key":"ActiveEffectLike","mode":"add","path":path,"value":"{level}"},
            {"key":"ActiveEffectLike","mode":"add","path":"system.details.ancestry.other","value":"dwarf"}
        ]}}),
    );
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert_eq!(
        result
            .ancestry_access
            .iter()
            .map(|access| access.trait_key.as_str())
            .collect::<Vec<_>>(),
        ["elf", "aiuvarin"]
    );
}

#[test]
fn heritage_access_uses_exact_authored_pools_and_keeps_rule_precedence() {
    let source = record(
        "heritages",
        json!({"_id":"PoolSource000001","name":"Heritage Example","type":"heritage",
        "system":{
            "ancestry":null,
            "description":{"value":"<p>You gain the oni and beast traits. You can choose from hungerseed feats, geniekin feats, and feats from your other parent’s ancestry whenever you gain an ancestry feat.</p>"},
            "rules":[{"key":"ActiveEffectLike","mode":"add","path":"system.details.ancestry.countsAs","value":"geniekin"}]
        }}),
    );
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert_eq!(
        result
            .ancestry_access
            .iter()
            .map(|entry| (entry.trait_key.as_str(), entry.locator.field.as_str()))
            .collect::<Vec<_>>(),
        [
            ("geniekin", "/system/rules/0/value"),
            ("hungerseed", "/system/description/value")
        ]
    );
    for text in [
        "You gain the oni trait.",
        "You cannot choose from oni feats and feats from your ancestry whenever you gain an ancestry feat.",
        "If a beast chose you, you can choose from beast feats and feats from your ancestry whenever you gain an ancestry feat.",
        "You can choose from oni feats and conditional beast feats and feats from your ancestry whenever you gain an ancestry feat.",
    ] {
        assert!(
            super::authored_heritage_feat_pools(text).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn shared_attribute_minimum_applies_to_every_named_alternative() {
    let source = feat(
        "feats-srd",
        "MagusDedication1",
        "Magus Dedication",
        &["Strength or Dexterity +2", "Intelligence or Wisdom +2"],
    );
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert_eq!(result.requirements.len(), 2);
    for (clause, (first, second)) in result.requirements.iter().zip([
        (Attribute::Strength, Attribute::Dexterity),
        (Attribute::Intelligence, Attribute::Wisdom),
    ]) {
        assert_eq!(
            clause.expression,
            EntryCondition::Any(
                [first, second]
                    .into_iter()
                    .map(
                        |attribute| EntryCondition::Test(EntryTest::AttributeMinimum {
                            attribute,
                            minimum: 2,
                        })
                    )
                    .collect()
            ),
        );
    }
}

#[test]
fn size_and_ambiguous_patron_requirements_do_not_create_record_edges() {
    use atlas_domain::Size;

    let medium = feat("classfeatures", "MediumFeature001", "Medium", &[]);
    let patron = feat("classfeatures", "PatronFeature001", "Patron", &[]);
    let source = feat(
        "feats-srd",
        "AmbiguousFeat001",
        "Ambiguous prerequisite fixture",
        &[
            "Medium or Small size",
            "you follow a good-aligned deity or patron",
        ],
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&medium, "packs/pf2e/class-features/medium.json");
    index.insert(&patron, "packs/pf2e/class-features/patron.json");
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    assert!(result.record_targets().is_empty());
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Any(
            [(Size::Medium, "Medium size"), (Size::Small, "Small size"),]
                .into_iter()
                .map(
                    |(size, label)| EntryCondition::Test(EntryTest::BuildCondition {
                        condition: BuildCondition::Character(CharacterRequirement::Size { size }),
                        name_range: None,
                        label: label.into(),
                    })
                )
                .collect()
        )
    );
    assert!(matches!(
        result.requirements[1].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn class_choice_resolves_a_qualified_name_and_preserves_other_requirements() {
    let option = class_option("MastermindOpt001", "Mastermind", "rogue", "rogue-racket");
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&option, "feature.json");
    let raw = "  Mastermind   Racket.  ";
    let source = class_feat("rogue", &[raw, "expert in Society"]);
    let prepared = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    assert_eq!(prepared.requirements.len(), 2);
    assert_eq!(
        prepared.requirements[0].expression,
        EntryCondition::Test(EntryTest::BuildCondition {
            label: "Mastermind   Racket".into(),
            name_range: Some(TextRange { start: 2, end: 12 }),
            condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
                selector: SelectedClassOption::RogueRacket,
                option: ConditionReference {
                    record_key: option.key().clone(),
                },
            }),
        })
    );
    assert!(matches!(
        prepared.requirements[1].expression,
        EntryCondition::Test(EntryTest::Proficiency {
            minimum: ProficiencyRank::Expert,
            ..
        })
    ));
}

#[test]
fn a_multiword_selection_keeps_its_authored_name_span() {
    let mut index = ProgressionIndex::new().unwrap();
    let option = class_option(
        "TwistingTree0001",
        "Twisting Tree",
        "magus",
        "magus-hybrid-study",
    );
    index.insert(&option, "feature.json");
    let raw = "  Twisting   Tree hybrid study";
    let source = class_feat("magus", &[raw]);
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    let expression = &result.requirements[0].expression;
    let Some((key, Some(range))) = expression.linked_record() else {
        panic!("missing linked option")
    };
    assert_eq!(key, option.key());
    assert_eq!(&raw[range.start..range.end], "Twisting   Tree");
    assert!(matches!(
        expression.progression_subject(source.key()).unwrap(),
        Some(ProgressionSubject::Requirement(_))
    ));
}

#[test]
fn equivalent_racket_phrases_have_one_subject_but_distinct_name_spans() {
    let mut index = ProgressionIndex::new().unwrap();
    let option = class_option("RuffianOption001", "Ruffian", "rogue", "rogue-racket");
    index.insert(&option, "feature.json");
    let source = class_feat("rogue", &["Ruffian racket", "  Ruffian Rogue"]);
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    let [a, b] = result.requirements.as_slice() else {
        panic!("expected two occurrences")
    };
    let subject = a.expression.progression_subject(source.key()).unwrap();
    assert!(matches!(subject, Some(ProgressionSubject::Requirement(_))));
    assert_eq!(
        subject,
        b.expression.progression_subject(source.key()).unwrap()
    );
    assert_eq!(
        a.expression.linked_record(),
        Some((option.key(), Some(TextRange { start: 0, end: 7 })))
    );
    assert_eq!(
        b.expression.linked_record(),
        Some((option.key(), Some(TextRange { start: 2, end: 9 })))
    );
}

#[test]
fn shared_class_choice_qualifiers_link_each_option_in_authored_order() {
    for (class_trait, tag, raw, titles, spans) in [
        (
            "inventor",
            "inventor-innovation",
            "armor, construct, or weapon innovation",
            &[
                ("Armor Innovation", "ArmorOption00001"),
                ("Construct Innovation", "ConstructOpt0001"),
                ("Weapon Innovation", "WeaponOption0001"),
            ][..],
            &["armor", "construct", "weapon innovation"][..],
        ),
        (
            "oracle",
            "oracle-mystery",
            "life or tempest mystery",
            &[
                ("Life", "LifeOption000001"),
                ("Tempest", "TempestOption001"),
            ][..],
            &["life", "tempest"][..],
        ),
        (
            "investigator",
            "investigator-methodology",
            "empiricism or interrogation methodology",
            &[
                ("Empiricism Methodology", "EmpiricismOpt001"),
                ("Interrogation Methodology", "Interrogation001"),
            ][..],
            &["empiricism", "interrogation methodology"][..],
        ),
    ] {
        let mut index = ProgressionIndex::new().unwrap();
        for (name, id) in titles.iter().rev() {
            index.insert(&class_option(id, name, class_trait, tag), "feature.json");
        }
        let source = class_feat(class_trait, &[raw]);
        let prepared = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
        let EntryCondition::Any(children) = &prepared.requirements[0].expression else {
            panic!("expected alternatives for {raw}");
        };
        assert_eq!(children.len(), titles.len());
        for ((child, (name, id)), span) in children.iter().zip(titles).zip(spans) {
            let start = raw.find(span).unwrap();
            let EntryCondition::Test(EntryTest::BuildCondition {
                label,
                name_range: Some(name_range),
                condition:
                    BuildCondition::Selection(SelectionRequirement::ClassOption { option, .. }),
            }) = child
            else {
                panic!("expected a selection")
            };
            assert_eq!(label, name);
            assert_eq!(option.record_key.to_string(), format!("classfeatures:{id}"));
            assert_eq!(
                *name_range,
                TextRange {
                    start,
                    end: start + span.len()
                }
            );
        }
    }
}

#[test]
fn class_choice_abstains_for_ambiguous_excluded_and_reviewed_names() {
    static REVIEWED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "maestro muse".into(),
            "classfeatures:MissingOption001".parse().unwrap(),
        )])
    });
    let maestro = class_option("MaestroOpt000001", "Maestro", "bard", "bard-muse");
    let namesake = class_option("NamesakeOption01", "Maestro Muse", "bard", "bard-muse");
    let source = class_feat("bard", &["maestro muse"]);
    let check = |index: &ProgressionIndex| {
        progression(&source, index, &SourceReferenceIndex::default())
            .unwrap()
            .requirements
            .remove(0)
            .expression
    };
    for excluded in ["Maestro", "Maestro Muse"] {
        let mut index = ProgressionIndex::new().unwrap();
        index.insert(&maestro, "feature.json");
        assert!(matches!(
            check(&index),
            EntryCondition::Test(EntryTest::BuildCondition {
                condition: BuildCondition::Selection(SelectionRequirement::ClassOption {
                    selector: SelectedClassOption::BardMuse,
                    ..
                }),
                ..
            })
        ));
        index.exclude_name("classfeatures", excluded);
        assert_eq!(
            check(&index),
            EntryCondition::Test(EntryTest::Unresolved {
                text: "maestro muse".into()
            })
        );
    }
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&maestro, "feature.json");
    index.insert(&namesake, "namesake.json");
    // An already resolvable literal title retains its existing precedence.
    assert!(
        matches!(check(&index), EntryCondition::Test(EntryTest::Record{ record_key, evidence: PrerequisiteEvidence::ExactTitle, .. }) if &record_key == namesake.key())
    );
    index.insert(
        &class_option("AnotherOption001", "Maestro Muse", "bard", "bard-muse"),
        "second-namesake.json",
    );
    assert!(matches!(
        check(&index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    index.mappings = &REVIEWED;
    assert!(matches!(
        check(&index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&maestro, "feature.json");
    index.mappings = &REVIEWED;
    assert!(matches!(
        check(&index),
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
fn class_choice_requires_the_correct_owner_and_a_complete_list_of_matching_options() {
    let life = class_option("LifeOption000001", "Life", "oracle", "oracle-mystery");
    let wrong_class = class_option("WrongClass000001", "Tempest", "druid", "oracle-mystery");
    let wrong_tag = class_option("WrongTagOption01", "Tempest", "oracle", "druid-order");
    let wrong_category = feat("classfeatures", "WrongKindOpt0001", "Tempest", &[]);
    let mut index = ProgressionIndex::new().unwrap();
    for target in [&life, &wrong_class, &wrong_tag, &wrong_category] {
        index.insert(target, "feature.json");
    }
    let resolver = SourceReferenceIndex::default();
    let wrong_owner = class_feat("druid", &["life mystery", "any oracle mystery"]);
    let oracle = class_feat(
        "oracle",
        &[
            "life or tempest mystery",
            "life or life mystery",
            "life and tempest mystery",
            "life or bones, and cosmos mystery",
            "flame stone storm or wave order",
        ],
    );
    for owner in [&wrong_owner, &oracle] {
        let result = progression(owner, &index, &resolver).unwrap();
        for clause in result.requirements {
            assert!(
                matches!(
                    clause.expression,
                    EntryCondition::Test(EntryTest::Unresolved { .. })
                ),
                "{clause:?}"
            );
        }
    }
}

#[test]
fn exact_proficiency_thresholds_keep_categories_distinct() {
    use ClassProficiency as Category;
    use ProficiencyRank::{Expert, Legendary, Master, Trained};
    use ProficiencySubject::{ClassCategory, MartialFirearms, SavingThrow, Skill};

    let cases = [
        (
            "expert in Fortitude saves",
            Expert,
            SavingThrow {
                save: ActorSave::Fortitude,
            },
        ),
        (
            "expert in Will",
            Expert,
            SavingThrow {
                save: ActorSave::Will,
            },
        ),
        (
            "trained in all martial weapons",
            Trained,
            ClassCategory {
                category: Category::Martial,
            },
        ),
        (
            "trained in martial weapons",
            Trained,
            ClassCategory {
                category: Category::Martial,
            },
        ),
        ("trained in martial firearms", Trained, MartialFirearms),
        (
            "expert in unarmored defense",
            Expert,
            ClassCategory {
                category: Category::Unarmored,
            },
        ),
        (
            "expert in unarmed attacks",
            Expert,
            ClassCategory {
                category: Category::Unarmed,
            },
        ),
        (
            "master at Deception",
            Master,
            Skill {
                name: "Deception".into(),
            },
        ),
        (
            "legendary Stealth",
            Legendary,
            Skill {
                name: "Stealth".into(),
            },
        ),
    ];
    let statements = cases.iter().map(|(text, ..)| *text).collect::<Vec<_>>();
    let source = feat("feats-srd", "ProficiencyFeat1", "Rank fixture", &statements);
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert_eq!(result.requirements.len(), cases.len());
    for (clause, (text, minimum, subject)) in result.requirements.into_iter().zip(cases) {
        assert_eq!(
            clause.expression,
            EntryCondition::Test(EntryTest::Proficiency { subject, minimum }),
            "{text}"
        );
    }
}

#[test]
fn grouped_skill_thresholds_keep_their_scope_and_rank_floors() {
    use ProficiencyRank::{Expert, Legendary, Master, Trained};
    use SkillGroup::{AnyLore, AnySkill, DecipherWriting, RecallKnowledge, TerrainLore};

    let rank = |minimum, subject| EntryCondition::Test(EntryTest::Proficiency { subject, minimum });
    let group = |minimum, group| rank(minimum, ProficiencySubject::SkillGroup { group });
    let skill = |name: &str| ProficiencySubject::Skill { name: name.into() };
    let cases = [
        (
            "Legendary in a Recall Knowledge Skill.",
            group(Legendary, RecallKnowledge),
        ),
        (
            "expert in a skill used to Recall Knowledge",
            group(Expert, RecallKnowledge),
        ),
        (
            "trained in a skill with the recall knowledge action",
            group(Trained, RecallKnowledge),
        ),
        (
            "trained in at least one skill to Decipher Writing",
            group(Trained, DecipherWriting),
        ),
        (
            "master in a Decipher Writing skill",
            group(Master, DecipherWriting),
        ),
        ("expert in any Lore skill", group(Expert, AnyLore)),
        ("trained in Lore", group(Trained, AnyLore)),
        (
            "trained in Lore about a specific terrain",
            group(Trained, TerrainLore),
        ),
        ("trained in at least one skill", group(Trained, AnySkill)),
        (
            "master in Crafting, Performance, or a Lore skill",
            EntryCondition::Any(vec![
                rank(Master, skill("Crafting")),
                rank(Master, skill("Performance")),
                group(Master, AnyLore),
            ]),
        ),
        (
            "trained in at least one skill and expert in at least one skill",
            EntryCondition::All(vec![group(Trained, AnySkill), group(Expert, AnySkill)]),
        ),
        (
            "master in either Arcana or Nature and expert in the other",
            EntryCondition::Test(EntryTest::DistinctSkillProficiencies {
                skills: DistinctSkillSet::ArcanaOrNature,
                minimums: [Master, Expert],
            }),
        ),
        (
            "legendary in either Arcana or Nature and master in the other",
            EntryCondition::Test(EntryTest::DistinctSkillProficiencies {
                skills: DistinctSkillSet::ArcanaOrNature,
                minimums: [Legendary, Master],
            }),
        ),
        (
            "trained in at least one of Arcana, Nature, Occultism, or Religion and expert in at least one other",
            EntryCondition::Test(EntryTest::DistinctSkillProficiencies {
                skills: DistinctSkillSet::MagicalTraditions,
                minimums: [Trained, Expert],
            }),
        ),
        (
            "trained in one Lore of your choice",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "trained in one Lore of your choice".into(),
            }),
        ),
        (
            "expert in a weapon group",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "expert in a weapon group".into(),
            }),
        ),
        (
            "trained in your deity's divine skill",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "trained in your deity's divine skill".into(),
            }),
        ),
        (
            "at least expert in a Lore skill",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "at least expert in a Lore skill".into(),
            }),
        ),
        (
            "master in either Arcana or Nature and expert in both",
            EntryCondition::Test(EntryTest::Unresolved {
                text: "master in either Arcana or Nature and expert in both".into(),
            }),
        ),
    ];
    let statements = cases.each_ref().map(|(text, _)| *text);
    let source = feat(
        "feats-srd",
        "RankGroupFixture",
        "Skill group fixture",
        &statements,
    );
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert!(result.record_targets().is_empty());
    assert_eq!(result.requirements.len(), cases.len());
    for (index, (clause, (text, expected))) in
        result.requirements.into_iter().zip(cases).enumerate()
    {
        assert_eq!(clause.expression, expected, "{text}");
        assert_eq!(
            clause.locator.field,
            format!("/system/prerequisites/value/{index}/value")
        );
    }
}

#[test]
fn tradition_skills_bind_only_to_the_written_archetype_selector_even_in_a_partial_corpus() {
    use TraditionSkillSource::*;

    let cases = [
        (
            "bloodrager",
            "Master in Arcana or Religion, depending on your chosen tradition",
            BloodragerTradition,
        ),
        (
            "sorcerer",
            "Master in Arcana, Nature, Occultism, or Religion, depending on bloodline",
            SorcererBloodline,
        ),
        (
            "sorcerer",
            "Master in Arcana, Nature, Occultism, or Religion depending on bloodline",
            SorcererBloodline,
        ),
        (
            "summoner",
            "Master in the skill associated with your eidolon’s tradition.",
            SummonerEidolon,
        ),
        (
            "witch",
            "Master in the skill associated with your patron's tradition",
            WitchPatron,
        ),
    ];
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    for (archetype, text, source) in cases {
        let owner = feat(
            "feats-srd",
            "TraditionFixture",
            "Tradition fixture",
            &[text],
        );
        let path = format!("packs/pf2e/feats/archetype/{archetype}/fixture.json");
        let result = progression_at(&owner, &path, &index, &resolver).unwrap();
        assert_eq!(
            result.requirements[0].expression,
            EntryCondition::Test(EntryTest::Proficiency {
                subject: ProficiencySubject::TraditionSkill { source },
                minimum: ProficiencyRank::Master,
            })
        );
        assert!(result.record_targets().is_empty());
        let unrelated = progression(&owner, &index, &resolver).unwrap();
        assert_eq!(
            unrelated.requirements[0].expression,
            EntryCondition::Test(EntryTest::Unresolved { text: text.into() })
        );
    }
}

#[test]
fn grouped_skill_prose_respects_reviewed_mappings() {
    const WHOLE: &str = "trained in at least one skill";
    static MAPPINGS: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        [WHOLE, "expert in the other"]
            .map(|text| (text.into(), "feats-srd:MappedRank000001".parse().unwrap()))
            .into()
    });
    let pair = "master in either Arcana or Nature and expert in the other";
    let target = feat("feats-srd", "MappedRank000001", WHOLE, &[]);
    let owner = feat(
        "feats-srd",
        "GroupedRank00001",
        "Grouped Rank",
        &[WHOLE, pair],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.mappings = &MAPPINGS;
    let missing = progression(&owner, &index, &resolver).unwrap();
    assert!(missing.requirements.iter().all(|clause| matches!(
        clause.expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    )));

    index.insert(&target, "fixture.json");
    let result = progression(&owner, &index, &resolver).unwrap();
    assert!(
        matches!(&result.requirements[0].expression, EntryCondition::Test(EntryTest::Record{ record_key, evidence: PrerequisiteEvidence::ReviewedMapping, .. }) if record_key == target.key())
    );
    assert!(matches!(
        result.requirements[1].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE pointing at the pinned PF2e export"]
fn pinned_grouped_skill_tradition_selectors_match_authored_source() {
    let source = std::path::PathBuf::from(
        std::env::var_os("ATLAS_PF2E_SOURCE")
            .expect("set ATLAS_PF2E_SOURCE to the pinned source export"),
    );
    let read = |document: &str| -> Value {
        let path = source.join("packs/pf2e").join(document);
        let bytes =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_slice(&bytes).unwrap()
    };
    let rules = |document: &str| {
        read(document)["system"]["rules"]
            .as_array()
            .unwrap()
            .clone()
    };
    let unconditional = |rule: &Value| {
        rule["ignored"] != true
            && (rule.get("predicate").is_none() || rule["predicate"] == json!([]))
    };
    let bloodrager_rules = rules("feats/archetype/bloodrager/bloodrager-dedication.json");
    let skill_choice = bloodrager_rules
        .iter()
        .find(|rule| rule["key"] == "ChoiceSet" && rule["flag"] == "skill")
        .unwrap();
    assert!(unconditional(skill_choice));
    assert_eq!(
        skill_choice["choices"],
        json!([
            {"label": "PF2E.TraitArcane", "value": "arcana"},
            {"label": "PF2E.TraitDivine", "value": "religion"},
        ])
    );
    assert!(bloodrager_rules.iter().any(|rule| unconditional(rule)
        && rule["key"] == "ActiveEffectLike"
        && rule["mode"] == "upgrade"
        && rule["path"] == "system.skills.{item|flags.system.rulesSelections.skill}.rank"
        && rule["value"] == 1));

    assert!(
        rules("feats/archetype/summoner/summoner-dedication.json")
            .iter()
            .any(|rule| unconditional(rule)
                && rule["key"] == "GrantItem"
                && rule["uuid"] == "Compendium.pf2e.classfeatures.Item.Eidolon")
    );
    for (document, selector, choices) in [
        (
            "feats/archetype/sorcerer/sorcerer-dedication.json",
            "bloodline",
            json!({"filter": ["item:tag:sorcerer-bloodline", {"not": "item:tag:class-archetype"}]}),
        ),
        (
            "class-features/summoner/eidolon.json",
            "eidolon",
            json!({"filter": ["item:tag:summoner-eidolon"], "itemType": "feat"}),
        ),
        (
            "feats/archetype/witch/witch-dedication.json",
            "patron",
            json!({"filter": ["item:tag:witch-patron", {"not": "item:tag:class-archetype"}]}),
        ),
    ] {
        let rules = rules(document);
        assert!(
            rules.iter().any(|rule| unconditional(rule)
                && rule["key"] == "ChoiceSet"
                && rule["flag"] == selector
                && rule["choices"] == choices),
            "{document} selector"
        );
        let grant = format!("{{item|flags.system.rulesSelections.{selector}}}");
        assert!(
            rules.iter().any(|rule| unconditional(rule)
                && rule["key"] == "GrantItem"
                && rule["uuid"] == grant),
            "{document} grant"
        );
    }

    let bloodline = rules("class-features/bloodline-imperial.json");
    assert!(bloodline.iter().any(|rule| rule["key"] == "RollOption"
        && rule["option"] == "feature:bloodline:tradition:arcane"));
    for path in ["system.skills.arcana.rank", "system.skills.society.rank"] {
        assert!(
            bloodline
                .iter()
                .any(|rule| rule["key"] == "ActiveEffectLike"
                    && rule["path"] == path
                    && rule["value"] == 1)
        );
    }
    for document in [
        "src/module/item/identification.ts",
        "src/module/item/spellcasting-entry/trick.ts",
    ] {
        let text = std::fs::read_to_string(source.join(document)).unwrap();
        for (tradition, skill) in [
            ("arcane", "arcana"),
            ("divine", "religion"),
            ("occult", "occultism"),
            ("primal", "nature"),
        ] {
            assert!(
                text.contains(&format!("{tradition}: \"{skill}\"")),
                "{document} {tradition}"
            );
        }
    }
}

#[test]
fn explicit_proficiency_lists_keep_their_rank_and_authored_operator() {
    use ClassProficiency as Category;

    use ProficiencyRank::{Expert, Master, Trained};
    use ProficiencySubject::{ClassCategory, SavingThrow, Skill};

    let rank = |minimum, subject| EntryCondition::Test(EntryTest::Proficiency { subject, minimum });
    let skill = |name: &str| Skill { name: name.into() };
    let class_category = |category| ClassCategory { category };
    let cases = [
        (
            "trained in light, medium, or heavy armor",
            EntryCondition::Any(
                [Category::Light, Category::Medium, Category::Heavy]
                    .map(|category| rank(Trained, class_category(category)))
                    .into(),
            ),
        ),
        (
            "expert in light armor, medium armor, or unarmored defense",
            EntryCondition::Any(
                [Category::Light, Category::Medium, Category::Unarmored]
                    .map(|category| rank(Expert, class_category(category)))
                    .into(),
            ),
        ),
        (
            "master in Fortitude or Reflex saves",
            EntryCondition::Any(
                [ActorSave::Fortitude, ActorSave::Reflex]
                    .map(|save| rank(Master, SavingThrow { save }))
                    .into(),
            ),
        ),
        (
            "trained in Acrobatics and medium armor",
            EntryCondition::All(vec![
                rank(Trained, skill("Acrobatics")),
                rank(Trained, class_category(Category::Medium)),
            ]),
        ),
        (
            "expert in one of Nature, Stealth, or Survival",
            EntryCondition::Any(
                ["Nature", "Stealth", "Survival"]
                    .map(|name| rank(Expert, skill(name)))
                    .into(),
            ),
        ),
        (
            "master in Arcana or expert in Crafting",
            EntryCondition::Any(vec![
                rank(Master, skill("Arcana")),
                rank(Expert, skill("Crafting")),
            ]),
        ),
    ];
    let statements = cases.iter().map(|(text, _)| *text).collect::<Vec<_>>();
    let source = feat("feats-srd", "ProficiencyFeat1", "Rank fixture", &statements);
    let result = progression(
        &source,
        &ProgressionIndex::new().unwrap(),
        &SourceReferenceIndex::default(),
    )
    .unwrap();
    assert_eq!(result.requirements.len(), cases.len());
    for (clause, (text, expected)) in result.requirements.into_iter().zip(cases) {
        assert_eq!(clause.expression, expected, "{text}");
    }
}

#[test]
fn a_rank_can_complete_an_alternative_with_an_exact_record_and_preserve_other_prose() {
    let text = "powerful fist or expert in unarmed attacks";
    let house = "member of a House of Perfection";
    let source = feat(
        "feats-srd",
        "ProficiencyFeat1",
        "Student of Perfection Dedication",
        &[text, house],
    );
    let choice = feat("classfeatures", "SB8UJ8rZmvbcBweJ", "Powerful Fist", &[]);
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&choice, "feature.json");
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(
        result.requirements[0].expression,
        EntryCondition::Any(vec![
            EntryCondition::Test(EntryTest::Record {
                record_key: choice.key().clone(),
                label: "powerful fist".into(),
                evidence: PrerequisiteEvidence::ExactTitle,
                text_range: Some(TextRange {
                    start: 0,
                    end: "powerful fist".len()
                }),
            }),
            EntryCondition::Test(EntryTest::Proficiency {
                subject: ProficiencySubject::ClassCategory {
                    category: ClassProficiency::Unarmed
                },
                minimum: ProficiencyRank::Expert,
            }),
        ])
    );
    assert_eq!(
        result.requirements[1].expression,
        EntryCondition::Test(EntryTest::Unresolved { text: house.into() })
    );

    index.insert(
        &feat("classfeatures", "AnotherFistFeat1", "Powerful Fist", &[]),
        "duplicate.json",
    );
    let ambiguous = progression(&source, &index, &resolver).unwrap();
    assert_eq!(
        ambiguous.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { text: text.into() })
    );
}

#[test]
fn new_rank_parsing_respects_reviewed_phrases_and_requires_complete_lists() {
    static REVIEWED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "expert in fortitude".into(),
            "feats-srd:ProficiencyFeat2".parse().unwrap(),
        )])
    });
    let statements = [
        "expert in Fortitude",
        "expert in one of Nature and Stealth",
        "trained in light, dark, or heavy armor",
        "master in Arcana or Religion, depending on your chosen tradition",
        "expert in your deity’s favored weapon",
    ];
    let source = feat("feats-srd", "ProficiencyFeat1", "Rank fixture", &statements);
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    index.mappings = &REVIEWED;
    let result = progression(&source, &index, &resolver).unwrap();
    assert_eq!(result.requirements.len(), statements.len());
    for (clause, text) in result.requirements.into_iter().zip(statements) {
        assert_eq!(
            clause.expression,
            EntryCondition::Test(EntryTest::Unresolved { text: text.into() })
        );
    }

    let mapped = feat("feats-srd", "ProficiencyFeat2", "Expert in Fortitude", &[]);
    index.insert(&mapped, "reviewed.json");
    let result = progression(&source, &index, &resolver).unwrap();
    assert!(matches!(&result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Record{ record_key, evidence: PrerequisiteEvidence::ReviewedMapping, .. })
            if record_key == mapped.key()
    ));
}

fn spell(id: &str, name: &str, system: Value) -> SourceBackedRecord {
    record(
        "spells-srd",
        json!({"_id": id, "type": "spell", "name": name, "system": system}),
    )
}

#[test]
fn casting_capabilities_keep_separate_meanings_and_the_attribute_alternative() {
    use CastingRequirement::*;
    let owner = feat(
        "feats-srd",
        "CastingFeat00001",
        "Casting Feat",
        &[
            "you have a focus pool",
            "able to cast spells using spell slots",
            "you're able to cast spells",
            "ability to cast focus spells",
            "you have a spellcasting class feature",
            "Charisma +2 or ability to cast spells from spell slots",
        ],
    );
    let index = ProgressionIndex::new().unwrap();
    let result = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
    let expected = [
        FocusPool,
        SpellSlots,
        Spells,
        FocusSpells,
        SpellcastingClassFeature,
    ];
    for (clause, requirement) in result.requirements.iter().zip(expected) {
        assert_eq!(
            clause.expression,
            EntryCondition::Test(EntryTest::Casting {
                requirement,
                evidence: CastingEvidence::Standard
            })
        );
    }
    assert_eq!(
        result.requirements[5].expression,
        EntryCondition::Any(vec![
            EntryCondition::Test(EntryTest::AttributeMinimum {
                attribute: Attribute::Charisma,
                minimum: 2,
            }),
            EntryCondition::Test(EntryTest::Casting {
                requirement: SpellSlots,
                evidence: CastingEvidence::Standard,
            }),
        ])
    );
    assert!(result.record_targets().is_empty());
}

#[test]
fn casting_groups_link_only_exact_spell_names_and_keep_written_spans() {
    use EntryCondition as Expr;
    let detect = spell(
        "DetectSpell00001",
        "Détect Magic",
        json!({"traits": {"value": ["cantrip"]}}),
    );
    let detect_action = record(
        "actionspf2e",
        json!({"_id": "DetectAction0001", "type": "action", "name": "Détect Magic", "system": {}}),
    );
    let heal = spell("HealSpell0000001", "Heal", json!({"ritual": null}));
    let harm = spell("HarmSpell0000001", "Harm", json!({}));
    let focus = spell(
        "FocusSpell000001",
        "Dimensional Assault",
        json!({"traits": {"value": ["focus"]}}),
    );
    let feat_option = feat("feats-srd", "CastingOther0001", "Shory Aeromancer", &[]);
    let raw = [
        "  ability to cast the détect magic cantrip.",
        "ability to cast heal and harm",
        "ability to cast heal or harm",
        "Shory Aeromancer or ability to cast heal",
        "dimensional assault focus spell",
    ];
    let owner = feat("feats-srd", "CastingFeat00001", "Casting Feat", &raw);
    let mut index = ProgressionIndex::new().unwrap();
    for record in [&detect, &detect_action, &heal, &harm, &focus, &feat_option] {
        index.insert(record, "fixture.json");
    }
    let result = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
    let expressions: Vec<_> = result
        .requirements
        .iter()
        .map(|clause| &clause.expression)
        .collect();
    assert!(matches!(
        expressions[0],
        Expr::Test(EntryTest::Casting{ requirement: CastingRequirement::NamedSpell {
            qualification: Some(SpellQualification::Cantrip), ..
        }, evidence: CastingEvidence::NamedSpell { operand_range, ..
        }}) if &raw[0][operand_range.start..operand_range.end] == "ability to cast the détect magic cantrip"
    ));
    assert!(matches!(expressions[1], Expr::All(_)));
    assert!(matches!(expressions[2], Expr::Any(_)));
    assert!(
        matches!(expressions[3], Expr::Any(children) if matches!(children[0], Expr::Test(EntryTest::Record{ .. })))
    );
    assert!(matches!(
        expressions[4],
        Expr::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell {
                qualification: Some(SpellQualification::Focus),
                ..
            },
            ..
        })
    ));
    let spans: Vec<_> = raw
        .iter()
        .zip(expressions)
        .flat_map(|(source, expression)| {
            let operands = match expression {
                Expr::Any(children) | Expr::All(children) => children.as_slice(),
                _ => std::slice::from_ref(expression),
            };
            operands.iter().map(move |operand| {
                let (key, range) = operand.linked_record().unwrap();
                let range = range.unwrap();
                (key, &source[range.start..range.end])
            })
        })
        .collect();
    assert_eq!(
        spans,
        [
            (detect.key(), "détect magic"),
            (heal.key(), "heal"),
            (harm.key(), "harm"),
            (heal.key(), "heal"),
            (harm.key(), "harm"),
            (feat_option.key(), "Shory Aeromancer"),
            (heal.key(), "heal"),
            (focus.key(), "dimensional assault"),
        ]
    );
}

#[test]
fn casting_abstains_on_ambiguous_ineligible_and_partial_spell_requirements() {
    let mut index = ProgressionIndex::new().unwrap();
    for (id, name, system) in [
        ("HealSpell0000001", "Heal", json!({})),
        ("HealSpell0000002", "Heal", json!({})),
        ("FlySpell00000001", "Fly", json!({})),
        (
            "RitualSpell00001",
            "Call Spirit",
            json!({"ritual": {"primary": {"check": "Religion"}}}),
        ),
        (
            "BadRitualSpell01",
            "Bad Ritual",
            json!({"ritual": "invalid"}),
        ),
        ("NoSystemSpell001", "Missing System", Value::Null),
        ("HarmSpell0000001", "Harm", json!({})),
    ] {
        index.insert(&spell(id, name, system), "fixture.json");
    }
    index.exclude_name("spells-srd", "Fly");
    let shield_block = feat("feats-srd", "jM72TjJ965jocBV8", "Shield Block", &[]);
    index.insert(&shield_block, "fixture.json");
    let owner = feat(
        "feats-srd",
        "CastingFeat00001",
        "Casting Feat",
        &[
            "ability to cast heal",
            "ability to cast fly",
            "ability to cast call spirit",
            "ability to cast bad ritual",
            "ability to cast missing system",
            "ability to cast the harm cantrip",
            "harm focus spell",
            "ability to cast harm and harm",
            "ability to cast harm or shield block",
            "ability to cast harm or unknown spell",
            "ability to cast 6th-rank spells",
            "ability to cast occult spells",
            "ability to cast mage hand",
        ],
    );
    let result = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
    assert!(result.record_targets().is_empty());
    for clause in &result.requirements {
        assert!(
            matches!(
                clause.expression,
                EntryCondition::Test(EntryTest::Unresolved { .. })
            ),
            "{clause:?}"
        );
    }
}

#[test]
fn casting_respects_unavailable_reviewed_whole_clauses_and_operands() {
    static REVIEWED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        ["ability to cast harm", "fly"]
            .into_iter()
            .map(|phrase| (phrase.into(), "feats-srd:MissingFeat00001".parse().unwrap()))
            .collect()
    });
    let mut index = ProgressionIndex::new().unwrap();
    for (id, name) in [
        ("HarmSpell0000001", "Harm"),
        ("HealSpell0000001", "Heal"),
        ("FlySpell00000001", "Fly"),
    ] {
        index.insert(&spell(id, name, json!({})), "fixture.json");
    }
    let owner = feat(
        "feats-srd",
        "CastingFeat00001",
        "Casting Feat",
        &["ability to cast harm", "ability to cast heal or fly"],
    );
    let resolver = SourceReferenceIndex::default();
    assert_eq!(
        progression(&owner, &index, &resolver)
            .unwrap()
            .record_targets()
            .len(),
        3
    );
    index.mappings = &REVIEWED;
    let reserved = progression(&owner, &index, &resolver).unwrap();
    assert!(reserved.record_targets().is_empty());
    assert!(reserved.requirements.iter().all(|clause| matches!(
        clause.expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    )));
}

#[test]
fn companion_possession_has_no_record_target_and_preserves_alternatives() {
    use CompanionCapability::{AnimalCompanion, ConstructCompanion, Familiar};

    let dependent = feat(
        "feats-srd",
        "espST21gwaZQFxpw",
        "Undead Companion",
        &[
            "an animal companion or familiar",
            "a construct companion",
            "Animal Companion",
            "a mature animal companion",
        ],
    );
    let index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let output = progression(&dependent, &index, &resolver).unwrap();
    let expressions: Vec<_> = output
        .requirements
        .iter()
        .map(|item| &item.expression)
        .collect();
    assert!(matches!(expressions.as_slice(), [
        EntryCondition::Any(children),
        EntryCondition::Test(EntryTest::Companion{ capability: ConstructCompanion, .. }),
        EntryCondition::Test(EntryTest::Unresolved{ .. }),
        EntryCondition::Test(EntryTest::Unresolved{ .. }),
    ] if matches!(children.as_slice(), [
        EntryCondition::Test(EntryTest::Companion{ capability: AnimalCompanion, .. }),
        EntryCondition::Test(EntryTest::Companion{ capability: Familiar, .. }),
    ]) && children.iter().all(|leaf| leaf.linked_record().is_none())));
}

#[test]
fn reviewed_companion_chain_does_not_retarget_to_a_namesake() {
    let dependent = feat(
        "feats-srd",
        "Fai5VMyrtOrYC5JL",
        "Specialized Companion (Ranger)",
        &["Incredible Companion"],
    );
    let namesake = feat("feats-srd", "DifferentFeat001", "Incredible Companion", &[]);
    let ranger = feat(
        "feats-srd",
        "U52NMdeSNbjSSRHE",
        "Incredible Companion (Ranger)",
        &[],
    );
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    index.insert(
        &namesake,
        "packs/pf2e/feats/archetype/other/incredible.json",
    );
    let before = progression(&dependent, &index, &resolver).unwrap();
    assert!(matches!(
        before.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    let renamed = feat(
        "feats-srd",
        ranger.key().id().as_str(),
        "Renamed Companion",
        &[],
    );
    index.insert(&renamed, "packs/pf2e/feats/class/ranger/incredible.json");
    let before = progression(&dependent, &index, &resolver).unwrap();
    assert!(before.record_targets().is_empty());
    index.insert(&ranger, "packs/pf2e/feats/class/ranger/incredible.json");
    let after = progression(&dependent, &index, &resolver).unwrap();
    assert_eq!(
        after.requirements[0]
            .expression
            .linked_record()
            .map(|(key, _)| key),
        Some(ranger.key())
    );
}

#[test]
fn nested_requirement_nodes_share_the_published_paths_and_alternative_context() {
    let target = "feats-srd:DifferentFeat001".parse().unwrap();
    let linked = EntryCondition::Test(EntryTest::Record {
        record_key: target,
        label: "Feat".into(),
        evidence: PrerequisiteEvidence::ExactTitle,
        text_range: None,
    });
    let owner = feat("feats-srd", "ExampleOwner0001", "Owner", &["Feat", "Feat"]);
    let index = ProgressionIndex::new().unwrap();
    let mut record = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
    record.requirements[0].expression = EntryCondition::Any(vec![
        linked.clone(),
        EntryCondition::All(vec![linked.clone()]),
    ]);
    record.requirements[1].expression = linked;

    let mut visits = Vec::new();
    for (index, clause) in record.requirements.iter().enumerate() {
        clause.visit_nodes(index, |expression, path, depth, alternative| {
            if expression.linked_record().is_some() {
                visits.push((path.to_owned(), depth, alternative));
            }
        });
    }
    assert_eq!(
        visits,
        [
            ("/requirements/0/expression/children/0".into(), 1, true),
            (
                "/requirements/0/expression/children/1/children/0".into(),
                2,
                true
            ),
            ("/requirements/1/expression".into(), 0, false),
        ]
    );
    assert_eq!(
        record
            .record_targets()
            .into_iter()
            .map(|target| target.leaf_path)
            .collect::<Vec<_>>(),
        visits
            .into_iter()
            .map(|(path, _, _)| path)
            .collect::<Vec<_>>()
    );
}

#[test]
fn grant_predicate_keeps_exact_rank_branch_scope_and_timing() {
    use atlas_domain::{ActivationCondition as Gate, GrantComparison};
    let provider = record(
        "backgrounds",
        json!({
            "_id":"FirstBackground1","name":"House","type":"background","system":{
                "description":{"value":"<p><strong>Surtova</strong>: Your motto is \"Family.\" You're trained in the Deception skill and the Politics Lore skill. You gain the @UUID[Compendium.pf2e.feats-srd.Item.Charming Liar] skill feat.</p>"},
                "rules":[
                    {"key":"ChoiceSet","flag":"house","rollOption":"house","choices":[{"label":"Surtova","value":"surtova"}]},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Charming Liar","predicate":["house:surtova"]},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Other","predicate":["house:missing"]},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Scare to Death","reevaluateOnUpdate":true,"predicate":["skill:intimidation:rank:4"]},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Other","predicate":[{"or":[{"gte":["skill:society:rank",1]},{"not":"class:wizard"}]}]},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Other","predicate":[{"gte":["skill:society:rank",1],"extra":true}]}
                ]
            }
        }),
    );
    let check = |index| {
        declared_grant_condition(
            &crate::progression::RuleInputs::read(&provider),
            &format!("/system/rules/{index}/uuid"),
        )
        .unwrap()
    };
    let selected = check(1);
    assert_eq!(selected.reevaluate_on_update, None);
    assert_eq!(
        selected.condition,
        Some(Gate::Test(GuardTest::Choice {
            producer: 0,
            option: 0,
            value: "surtova".into(),
            label_token: Some("Surtova".into()),
            label: None,
            parent: None,
        }))
    );
    let rules = RuleInputs::read(&provider);
    let (locator, html) = rules.declaration_text().unwrap();
    let training = |branch: Option<&Gate>| {
        access::qualification::training_at_grant(html, locator.clone(), "Charming Liar", branch)
    };
    assert_eq!(
        training(selected.condition.as_ref()).unwrap().0.subject,
        ProficiencySubject::Skill {
            name: "Deception".into()
        }
    );
    assert!(training(check(2).condition.as_ref()).is_none());
    assert!(training(None).is_none());
    assert!(matches!(
        check(2).condition,
        Some(Gate::Test(GuardTest::Unsupported { .. }))
    ));
    assert_eq!(check(3).reevaluate_on_update, Some(true));
    assert!(matches!(
        check(3).condition,
        Some(Gate::Test(GuardTest::PriorRank {
            rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Legendary),
            comparison: GrantComparison::Exact,
            ..
        }))
    ));
    let Some(Gate::Any(arms)) = check(4).condition else {
        panic!("lost alternative")
    };
    assert!(matches!(
        arms.as_slice(),
        [
            Gate::Test(GuardTest::PriorRank {
                comparison: GrantComparison::AtLeast,
                ..
            }),
            Gate::Not(_)
        ]
    ));
    assert!(matches!(
        check(5).condition,
        Some(Gate::Test(GuardTest::Unsupported { .. }))
    ));
}

#[test]
fn grant_choice_keeps_literal_identity_parent_logic_and_cycles_bounded() {
    use atlas_domain::{ActivationCondition as Gate, UnsupportedGrantReason as Reason};
    let check = |rules: serde_json::Value| {
        let provider = record(
            "backgrounds",
            json!({
                "_id":"FirstBackground1","name":"House","type":"background","system":{"rules": rules}
            }),
        );
        declared_grant_condition(
            &crate::progression::RuleInputs::read(&provider),
            "/system/rules/0/uuid",
        )
        .unwrap()
        .condition
        .unwrap()
    };
    let mut input = json!([
        {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Other","predicate":["variant:family:typical"]},
        {"key":"ChoiceSet","rollOption":"variant","flag":"same","choices":[{"value":"none","label":"No Adjustment"},{"value":"family","label":"Family"}]},
        {"key":"ChoiceSet","rollOption":"variant:family","flag":"same","choices":[{"value":"typical","label":"Typical"}],"predicate":["variant:family"]},
        {"key":"ChoiceSet","rollOption":"variant:other","flag":"same","choices":[{"value":"typical","label":"Different"}]}
    ]);
    let parent = |rules| {
        let Gate::Test(GuardTest::Choice {
            producer: 2,
            option: 0,
            parent: Some(parent),
            ..
        }) = check(rules)
        else {
            panic!("wrong nested choice")
        };
        *parent
    };
    assert!(
        matches!(parent(input.clone()), Gate::Test(GuardTest::Choice{producer:1,option:1,label_token:Some(label), ..}) if label=="Family")
    );
    input[2]["predicate"] = json!([{"or":["variant:family",{"not":"variant:none"}]}]);
    assert!(
        matches!(parent(input.clone()), Gate::Any(branches) if matches!(branches.as_slice(), [Gate::Test(GuardTest::Choice{..}),Gate::Not(_)]))
    );
    input[2]["predicate"] = json!(["variant:family:typical"]);
    assert!(matches!(
        parent(input.clone()),
        Gate::Test(GuardTest::Unsupported {
            reason: Reason::CyclicChoice
        })
    ));
    input[3]["rollOption"] = json!("variant:family");
    assert!(matches!(
        check(input.clone()),
        Gate::Test(GuardTest::Unsupported {
            reason: Reason::AmbiguousChoice
        })
    ));
    input[3]["rollOption"] = json!("different");
    input[2]["ignored"] = json!(true);
    assert!(matches!(
        check(input.clone()),
        Gate::Test(GuardTest::Unsupported {
            reason: Reason::InactiveChoice
        })
    ));
    input[2]["ignored"] = json!(false);
    input[2]["choices"] =
        json!([{"value":"typical","label":"One"},{"value":"typical","label":"Two"}]);
    assert!(matches!(
        check(input.clone()),
        Gate::Test(GuardTest::Unsupported {
            reason: Reason::AmbiguousChoice
        })
    ));
    input[2]["choices"] = json!("skills");
    assert!(matches!(
        check(input),
        Gate::Test(GuardTest::Unsupported { .. })
    ));
    assert!(matches!(
        check(json!([
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Other","predicate":["first"]},
            {"key":"ChoiceSet","flag":"shared","choices":[{"value":"first","label":"One"}]},
            {"key":"ChoiceSet","flag":"shared","choices":[{"value":"second","label":"Two"}]},
            {"key":"RollOption","option":"{item|flags.system.rulesSelections.shared}"}
        ])),
        Gate::Test(GuardTest::Unsupported {
            reason: Reason::AmbiguousFlag
        })
    ));
}

#[test]
fn grant_timing_keeps_explicit_flags_and_checks_before_in_memory_defaults() {
    let check = |mut rule: Value| {
        rule["key"] = json!("GrantItem");
        rule["uuid"] = json!("Compendium.pf2e.feats-srd.Item.Other");
        let provider = record(
            "backgrounds",
            json!({
                "_id":"FirstBackground1","name":"House","type":"background","system":{"rules":[rule]}
            }),
        );
        declared_grant_condition(
            &crate::progression::RuleInputs::read(&provider),
            "/system/rules/0/uuid",
        )
    };
    for (rule, memory, reevaluate, effective) in [
        (json!({}), None, None, Some(false)),
        (
            json!({"inMemoryOnly":false,"reevaluateOnUpdate":false}),
            Some(false),
            Some(false),
            Some(false),
        ),
        (json!({"inMemoryOnly":true}), Some(true), None, Some(true)),
        (
            json!({"inMemoryOnly":true,"reevaluateOnUpdate":false}),
            Some(true),
            Some(false),
            Some(true),
        ),
        (
            json!({"inMemoryOnly":true,"predicate":["class:bard"]}),
            Some(true),
            None,
            Some(true),
        ),
        (json!({"reevaluateOnUpdate":true}), None, Some(true), None),
        (
            json!({"reevaluateOnUpdate":true,"inMemoryOnly":true,"predicate":[]}),
            Some(true),
            Some(true),
            None,
        ),
        (
            json!({"reevaluateOnUpdate":true,"predicate":["class:bard"]}),
            None,
            Some(true),
            Some(true),
        ),
    ] {
        let grant = check(rule.clone()).unwrap();
        assert_eq!(grant.in_memory_only, memory);
        assert_eq!(grant.reevaluate_on_update, reevaluate);
        assert_eq!(
            grant.condition.is_some(),
            rule["predicate"]
                .as_array()
                .is_some_and(|tests| !tests.is_empty())
        );
        use atlas_domain::ProgressionGrantTriggerTiming as Evaluation;
        assert_eq!(
            grant.evaluation,
            match effective {
                Some(true) => Evaluation::Rechecked,
                Some(false) => Evaluation::OnGrant,
                None => Evaluation::Unresolved,
            },
            "{rule}"
        );
    }
    assert!(check(json!({"reevaluateOnUpdate":"yes"})).is_none());
    assert!(check(json!({"inMemoryOnly":null})).is_none());
}

#[test]
fn a_declared_literal_survives_a_failed_receiver_check_without_merging() {
    use atlas_domain::GrantChoice;
    let options = json!({"key":"ChoiceSet","flag":"color","choices":[{"value":"red","label":"Red"},{"value":"blue","label":"Blue"}]});
    let target = record(
        "feats-srd",
        json!({"type":"feat","_id":"ColorTarget00001","name":"Tint","system":{"rules":[options.clone()]}}),
    );
    let read = |mut rules: Vec<Value>, choice: &str, duplicate: bool, level: u8| {
        let idx = rules.len();
        rules.push(json!({"key":"GrantItem","allowDuplicate":duplicate,"preselectChoices":{"color":choice},"uuid":"Compendium.pf2e.feats-srd.Item.Tint"}));
        let owner = record(
            "backgrounds",
            json!({"type":"background","_id":"PriorBackground1","name":"Painter","system":{
            "items":{"ref":{"level":level,"name":"Tint","uuid":"Compendium.pf2e.feats-srd.Item.Tint"}},"rules":rules
            }}),
        );
        let mut checked = declared_grant_condition(
            &crate::progression::RuleInputs::read(&owner),
            &format!("/system/rules/{idx}/uuid"),
        )
        .unwrap();
        checked.check_receiver(
            &awards::ReceiptReceiver::from_source(&crate::progression::RuleInputs::read(&target))
                .unwrap(),
        );
        let merged = awards::tests::prepare(&owner, std::slice::from_ref(&target))
            .iter()
            .any(|a| a.proof.supporting == ["/system/items/ref/uuid"]);
        (
            checked
                .choices
                .into_iter()
                .map(|s| s.output)
                .collect::<Vec<_>>(),
            merged,
        )
    };
    let (choices, merged) = read(vec![], "red", false, 1);
    assert!(merged);
    assert!(matches!(&choices[..],[GrantChoice::Literal{value,..}] if value=="red"));
    assert!(!read(vec![], "red", false, 2).1);
    assert!(!read(vec![], "red", true, 1).1);
    let (other, merged) = read(vec![], "green", false, 1);
    assert!(!merged);
    assert!(matches!(&other[..],[GrantChoice::Literal{value,..}] if value=="green"));
    let path = "{item|flags.system.rulesSelections.color}";
    let (bound, merged) = read(vec![options.clone()], path, false, 1);
    assert!(!merged);
    assert!(
        matches!(&bound[..],[GrantChoice::FromChoice{producer:0,values,..}] if values==&["red","blue"])
    );
    let mut gated = options.clone();
    gated["predicate"] = json!(["class:example"]);
    for (rules, choice) in [
        (vec![], path),
        (vec![options.clone(), options.clone()], path),
        (vec![gated], path),
        (
            vec![options],
            "{item|flags.system.rulesSelections.color.value}",
        ),
    ] {
        let (unresolved, merged) = read(rules, choice, false, 1);
        assert!(!merged);
        assert!(matches!(&unresolved[..],[GrantChoice::Unresolved{flag}] if flag=="color"));
    }
}

#[test]
fn only_an_unconditional_upgrade_from_the_bound_choice_establishes_training() {
    for (binding, gated, expected) in [
        ("option", false, true),
        ("unrelated", false, false),
        ("option", true, false),
    ] {
        let mut upgrade = json!({"key":"ActiveEffectLike","mode":"upgrade","path":format!("system.skills.{{item|flags.system.rulesSelections.{binding}}}.rank"),"value":1});
        if gated {
            upgrade["predicate"] = json!(["class:wizard"]);
        }
        let source = record(
            "backgrounds",
            json!({"_id":"PriorBackground2","name":"Student","type":"background","system":{"rules":[
               {"key":"ChoiceSet","flag":"option","choices":[{"value":"stealth","label":"Stealth"},{"value":"society","label":"Society"}]},
               {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Early"},
               upgrade, {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}
            ]}}),
        );
        assert!(
            proficiency_evidence(&source)
                .bindings()
                .iter()
                .all(|row| row.effect.selection != OutcomeSelection::Fixed)
        );
        assert!(award_skills(&source, 1).choices.is_empty());
        let grants = award_skills(&source, 3);
        assert_eq!(grants.choices.len(), usize::from(expected));
        if let Some(grant) = grants.choices.first() {
            assert_eq!(grant.producer, Some(0));
            assert_eq!(grant.options.len(), 2);
            assert_eq!(grant.field, "/system/rules/2");
        }
    }
}

// Binding failure, ambiguous prose and conflicting prose are different cases.
#[test]
fn written_selections_belong_only_to_the_linked_award() {
    use atlas_domain::GrantChoice;
    let check = |suffix: &str, flag: &str, value: &str| {
        let target = record(
            "feats-srd",
            json!({"type":"feat","_id":"ColorTarget00001","name":"Tint","system":{"rules":[
                {"key":"ChoiceSet","flag":"color","choices":[{"label":"Red","value":"red"}]}
            ]}}),
        );
        let link = "Compendium.pf2e.feats-srd.Item.Tint";
        let owner = record(
            "backgrounds",
            json!({"type":"background","name":"Painter","_id":"PriorBackground1","system":{
                "description":{"value":format!("<p>You gain the @UUID[{link}]{suffix}</p>")},
                "rules":[{"key":"GrantItem","uuid":link,"preselectChoices":{(flag):value},"allowDuplicate":false}],
                "items":{"ref":{"level":1,"name":"Tint","uuid":link}}
            }}),
        );
        let field = "/system/rules/0/uuid";
        let mut checked =
            declared_grant_condition(&crate::progression::RuleInputs::read(&owner), field).unwrap();
        let declared = checked.choices[0].output.clone();
        checked.check_receiver(
            &awards::ReceiptReceiver::from_source(&crate::progression::RuleInputs::read(&target))
                .unwrap(),
        );
        assert_eq!(declared, checked.choices[0].output);
        let merged = awards::tests::prepare(&owner, std::slice::from_ref(&target))
            .iter()
            .any(|a| a.proof.supporting == ["/system/items/ref/uuid"]);
        (checked.choices.remove(0), merged)
    };
    let (choice, merged) = check("{Tint (Red)} skill feat.", "wrong", "red");
    assert!(choice.has_caption() && !merged);
    assert!(matches!(choice.output,GrantChoice::Literal{value,..} if value=="red"));
    for suffix in [
        " feat. You gain the @UUID[Compendium.pf2e.feats-srd.Item.Other] feat, and you must choose red as your chosen color.",
        " feat and the @UUID[other] feat, and you must choose red as your chosen color.",
    ] {
        assert!(!check(suffix, "wrong", "red").0.has_caption());
    }
    let (conflict, merged) = check("{Tint (Blue)} skill feat.", "color", "red");
    assert!(!conflict.has_caption() && !merged);
    assert!(matches!(
        check(" feat for the chosen Lore.", "color", "lore")
            .0
            .output,
        GrantChoice::ChosenLore { .. }
    ));
    assert!(!check(" feat.", "color", "lore").0.has_caption());
}

#[test]
fn dynamic_selections_keep_their_own_producer_and_trigger() {
    use atlas_domain::GrantChoice;
    for (prompt, trigger, ignored, known) in [
        ("expand", "expand", false, true),
        ("expand", "fork", false, false),
        ("fork", "fork", false, false),
        ("expand", "expand", true, false),
    ] {
        let src = record(
            "classfeatures",
            json!({"type":"feat","_id":"OptionSource0001","name":"Channel","system":{"rules":[
                {"key":"ChoiceSet","flag":"method","rollOption":"method","choices":[{"label":"Expand","value":"expand"},{"label":"Fork","value":"fork"}]},
                {"key":"ChoiceSet","flag":"element","ignored":ignored,"choices":"flags.system.kineticist.elements","predicate":[format!("method:{prompt}")]},
                {"key":"GrantItem","uuid":"Compendium.pf2e.classfeatures.Item.Channel","predicate":[format!("method:{trigger}")],"preselectChoices":{"element":"{item|flags.system.rulesSelections.element}"}}
            ]}}),
        );
        let grant = declared_grant_condition(
            &crate::progression::RuleInputs::read(&src),
            "/system/rules/2/uuid",
        )
        .unwrap();
        assert_eq!(
            matches!(
                grant.choices[0].output,
                GrantChoice::KineticElement { producer: 1, .. }
            ),
            known
        );
    }
}

#[test]
fn an_offered_evolution_is_a_condition_only_on_its_exact_award() {
    use atlas_domain::{ActivationCondition as E, GrantOption};
    let option = json!({"key":"ActiveEffectLike","mode":"add","path":"flags.system.surki.evolutions","value":{"label":"Choice","value":"option"}});
    let check = |mut rules: Vec<Value>, predicate: Value, action: &str| {
        let index = rules.len();
        rules.push(json!({"key":"GrantItem","uuid":"Compendium.pf2e.actionspf2e.Item.Reaction","predicate":[predicate],"reevaluateOnUpdate":true}));
        let src = record(
            "heritages",
            json!({"type":"heritage","_id":"OptionSource0001","name":"Alternative","system":{"description":{"value":format!("<ul><li><strong>Evolution</strong> You gain the @UUID[Compendium.pf2e.actionspf2e.Item.{action}] reaction.</li></ul>")},"rules":rules}}),
        );
        declared_grant_condition(
            &crate::progression::RuleInputs::read(&src),
            &format!("/system/rules/{index}/uuid"),
        )
        .unwrap()
        .condition
        .unwrap()
    };
    let on = json!("evolution:option");
    assert!(
        matches!(check(vec![option.clone()],on.clone(),"Reaction"),E::Test(GuardTest::Option{family:GrantOption::Evolution,producer:Some(0),value,..}) if value=="option")
    );
    assert!(
        matches!(check(vec![option.clone()],json!({"not":"evolution:option"}),"Reaction"),E::Not(child) if matches!(*child,E::Test(GuardTest::Unsupported{..})))
    );
    for expr in [
        check(vec![], on.clone(), "Reaction"),
        check(vec![option.clone()], on.clone(), "Something Else"),
        check(vec![option.clone()], json!("evolution:other"), "Reaction"),
        check(vec![option.clone(), option], on, "Reaction"),
    ] {
        assert!(matches!(expr, E::Test(GuardTest::Unsupported { .. })));
    }
}

fn award_skills(provider: &SourceBackedRecord, index: usize) -> AwardSkills {
    let field = format!("/system/rules/{index}/uuid");
    let rules = RuleInputs::read(provider);
    let grant = declared_grant_condition(&rules, &field).unwrap();
    let target = RecordKey::parse("feats-srd:exampletarget001").unwrap();
    awards::ReceiptEvidence::for_feat(
        &rules,
        &grant,
        &field,
        &target,
        "Example",
        Some(&proficiency_evidence(provider)),
        timing::provider_level(provider),
    )
    .training
}

#[test]
fn linked_limited_training_cannot_prove_a_permanent_co_award() {
    for end in ["", " This proficiency lasts until you prepare again."] {
        for automated in [false, true] {
            let mut rules = vec![
                json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.society.rank","value":1}),
            ];
            if automated {
                rules.push(json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.arcana.rank","value":1}));
            }
            let index = rules.len();
            rules.push(json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}));
            let provider = record(
                "backgrounds",
                json!({"_id":"LinkedTraining01","name":"Apprentice","type":"background","system":{
                    "description":{"value":format!("<p>You are trained in Arcana and gain the @UUID[Compendium.pf2e.feats-srd.Item.Example] skill feat.{end}</p>")},
                    "rules":rules
                }}),
            );
            let grants = award_skills(&provider, index).fixed;
            assert_eq!(grants.len(), 1 + usize::from(end.is_empty()));
            assert!(grants.iter().any(|g| g.field == "/system/rules/0"));
            if automated {
                let rows = proficiency_evidence(&provider).bindings();
                assert_eq!(
                    rows[1].effect.lifetime.supports_permanent_training(),
                    end.is_empty()
                );
            }
        }
    }
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn conflicting_skill_choices_cannot_establish_an_award() {
    let original = fixture("feats/archetype/magic-warrior/magic-warrior-dedication");
    for changed in [false, true] {
        let mut doc = original.clone();
        let rules = doc["system"]["rules"].as_array_mut().unwrap();
        if changed {
            rules[1]["choices"][1]["value"] = json!("religion");
        }
        let index = rules.len();
        rules.push(json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}));
        let source = record("feats-srd", doc);
        assert_eq!(
            award_skills(&source, index).choices.len(),
            usize::from(!changed)
        );
    }
}

#[test]
fn timed_rule_training_cannot_prove_a_permanent_co_award() {
    for selected in [false, true] {
        let binding = if selected {
            "{item|flags.system.rulesSelections.option}"
        } else {
            "arcana"
        };
        let skill = if selected {
            "one skill of your choice"
        } else {
            "Arcana"
        };
        for temporary in [true, false] {
            let end = if temporary {
                " This proficiency lasts until you prepare again."
            } else {
                ""
            };
            let source = record(
                "feats-srd",
                json!({"_id":"TimedTraining001","type":"feat","name":"Practice","system":{
                    "description":{"value":format!("<p>You become trained in {skill}.{end}</p>")},
                    "rules":[
                    {"key":"ChoiceSet","flag":"option","choices":[{"value":"stealth","label":"Stealth"},{"value":"society","label":"Society"}]},
                    {"key":"ActiveEffectLike","mode":"upgrade","path":format!("system.skills.{binding}.rank"),"value":1},
                    {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","value":1},
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"}
                ]}}),
            );
            let grants = award_skills(&source, 3);
            assert_eq!(grants.choices.len(), usize::from(selected && !temporary));
            assert_eq!(grants.fixed.len(), 1 + usize::from(!selected && !temporary));
            let rows = proficiency_evidence(&source).bindings();
            let row = rows
                .iter()
                .find(|r| r.effect.field == "/system/rules/1")
                .unwrap();
            assert_eq!(
                row.effect.lifetime.supports_permanent_training(),
                !temporary
            );
        }
    }
}

#[test]
fn matching_rechecked_training_excludes_other_branches_and_acquisition() {
    let provider = record(
        "classfeatures",
        json!({"_id":"ProviderGates001","type":"feat","name":"Air Gate","system":{"rules":[
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.arcana.rank","value":1},
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["junction:air:skill"],"reevaluateOnUpdate":true},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","predicate":["junction:water:skill"],"value":1},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.stealth.rank","predicate":["junction:air:skill"],"value":1},
            {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.society.rank","predicate":["junction:air:skill","class:rogue"],"value":1}
        ]}}),
    );
    let matched = award_skills(&provider, 1).fixed;
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].field, "/system/rules/3");
    assert_eq!(
        proficiency_evidence(&provider).bindings()[0].effect.field,
        "/system/rules/0"
    );
}

#[test]
fn guarded_training_belongs_to_the_exact_earlier_prompt_and_award() {
    let provider = record(
        "backgrounds",
        json!({
            "_id":"FirstBackground1","name":"Lineage","type":"background","system":{"rules":[
                {"key":"ChoiceSet","flag":"house","rollOption":"house","choices":[{"label":"A","value":"a"},{"label":"B","value":"b"}]},
                {"key":"ChoiceSet","flag":"line","rollOption":"line","choices":[{"label":"A","value":"a"}],"predicate":["house:a"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.deception.rank","value":1,"predicate":["line:a"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.arcana.rank","value":1,"predicate":["house:a"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","value":1,"predicate":["house:b"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.stealth.rank","value":1,"predicate":[{"not":"line:a"}]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.society.rank","value":1,"predicate":["line:a","house:b"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.crafting.rank","value":1,"predicate":["line:a"],"requiresEquipped":true},
                {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["line:a"]},
                {"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.crafting.rank","value":1,"predicate":["line:a"]},
                {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["house:b"]},
                {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["unknown:a"]},
                {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["line:a"],"inMemoryOnly":true}
            ]}
        }),
    );
    assert!(
        proficiency_evidence(&provider)
            .bindings()
            .iter()
            .all(|row| row.effect.selection != OutcomeSelection::Fixed)
    );
    for (index, expected) in [(8, "/system/rules/2"), (10, "/system/rules/4")] {
        let matched = award_skills(&provider, index).fixed;
        assert_eq!(matched.len(), 1, "{matched:?}");
        assert_eq!(matched[0].field, expected);
    }
    for index in [11, 12] {
        assert!(award_skills(&provider, index).fixed.is_empty());
    }
}

#[test]
fn linked_training_corroborates_matching_rules_without_overriding_conflicts() {
    let award = json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example","predicate":["class:swashbuckler"]});
    let guard = json!({"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.diplomacy.rank","value":1,"predicate":["class:swashbuckler"]});
    let read = |rules: Value, index, skill| {
        let provider = record(
            "classfeatures",
            json!({
                "_id":"ProviderFeature1","name":"Style","type":"feat","system":{
                    "description":{"value":format!("<p>You are trained in {skill} and gain the @UUID[Compendium.pf2e.feats-srd.Item.Example] skill feat.</p>")},
                    "rules":rules}
            }),
        );
        award_skills(&provider, index)
    };
    let matched = read(json!([guard, award]), 1, "Diplomacy");
    assert!(matched.passage.is_some());
    assert_eq!(matched.fixed.len(), 1);
    assert_eq!(matched.fixed[0].field, "/system/rules/0");
    assert!(read(json!([guard, award]), 1, "Deception").fixed.is_empty());
    assert!(read(json!([award, guard]), 0, "Diplomacy").fixed.is_empty());
    let prose_only = read(json!([award]), 0, "Diplomacy");
    assert_eq!(prose_only.fixed[0].field, "/system/description/value");
}
