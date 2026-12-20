use super::*;
use crate::progression::{
    CreationInput, ProficiencySupport, tests::record, timing::provider_level,
};
use crate::source_content::{ContentAudience, ContentVisibilityRule};
use crate::source_record::{
    SourceReferenceIndex, prepare_record_content, resolve_source_relationships,
};
use serde_json::json;

fn prepare(
    provider: &SourceBackedRecord,
    recipients: &[SourceBackedRecord],
) -> Vec<PreparedReceipt> {
    let mut index = SourceReferenceIndex::default();
    let mut support = ProficiencySupport::default();
    let mut targets = BTreeMap::new();
    for record in recipients.iter().chain([provider]) {
        index.insert_source(record.key(), record.source());
        support.observe(record);
        targets.insert(record.key(), ReceiptReceiver::from_source(record).unwrap());
    }
    let content = prepare_record_content(
        provider,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        None,
        Some(&index),
    );
    let relationships = resolve_source_relationships(provider, Some(&index));
    let links = ProficiencyLink::prepared(&content, &relationships);
    let (evidence, substitutions) =
        support.interpret_with_links(provider, &links, &CreationInput::read(provider));
    prepare_receipts(
        provider,
        &links,
        &substitutions,
        provider_level(provider),
        &evidence,
        None,
        |key| targets.get(key),
    )
}

#[test]
fn repeated_rules_remain_distinct_and_unsupported_activation_is_display_only() {
    let uuid = "Compendium.pf2e.feats-srd.Item.Training";
    let provider = record(
        "feats-srd",
        json!({
            "_id":"TestProvider0001","type":"feat","name":"Tutor","system":{
                "level":{"value":2},
                "rules":[
                    {"key":"GrantItem","uuid":uuid},
                    {"key":"GrantItem","uuid":uuid},
                    {"key":"GrantItem","uuid":uuid,"ignored":true},
                    {"key":"GrantItem","uuid":uuid,"inMemoryOnly":true},
                    {"key":"GrantItem","uuid":uuid,"requiresEquipped":true},
                    {"key":"GrantItem","uuid":uuid,"predicate":[{"gte":["self:level",7]},{"lt":["self:level",3]}]},
                    {"key":"GrantItem","uuid":uuid,"preselectChoices":{"wrong":"skill"}}
                ]
            }
        }),
    );
    let target = record(
        "feats-srd",
        json!({"_id":"TestTraining0001","type":"feat","name":"Training","system":{}}),
    );
    let receipts = prepare(&provider, &[target]);
    // Source relationship extraction has already removed the ignored rule.
    assert_eq!(receipts.len(), 6);
    for (i, receipt) in [0, 1, 3, 4, 5, 6].into_iter().zip(&receipts) {
        assert_eq!(receipt.field, format!("/system/rules/{i}/uuid"));
        assert_eq!(
            receipt.role,
            if i < 2 {
                ReceiptRole::Automatic
            } else {
                ReceiptRole::DisplayOnly
            },
            "{i}"
        );
    }
}

#[test]
fn direct_choices_require_a_single_mandatory_producer_and_checked_recipients() {
    let first = "Compendium.pf2e.feats-srd.Item.First";
    let second = "Compendium.pf2e.feats-srd.Item.Second";
    let recipients=["First","Second"].map(|name|record("feats-srd",json!({
        "_id":if name=="First" {"TestTraining0001"} else {"TestTraining0002"},"type":"feat","name":name,"system":{}
    })));
    let choice =
        json!({"key":"ChoiceSet","flag":"feat","choices":[{"value":first},{"value":second}]});
    let grant = json!({"key":"GrantItem","uuid":"{item|flags.system.rulesSelections.feat}"});
    let provider = |rules| {
        record(
            "backgrounds",
            json!({
                "_id":"TestProvider0001","type":"background","name":"Tutor","system":{
                    "description":{"value":format!("<p>You gain your choice of @UUID[{first}] or @UUID[{second}].</p>")},
                    "rules":rules
                }
            }),
        )
    };
    let valid = provider(json!([choice, grant]));
    let receipts = prepare(&valid, &recipients);
    assert_eq!(receipts.len(), 2);
    assert!(receipts.iter().all(|r| r.role == ReceiptRole::Offer));
    assert!(prepare(&valid, &recipients[..1]).is_empty());
    let mut conditional = choice.clone();
    conditional["choices"][0]["predicate"] = json!(["skill:deception:rank:1"]);
    let mut optional = choice.clone();
    optional["allowNoSelection"] = json!(true);
    for bad in [
        json!([optional, grant]),
        json!([conditional, grant]),
        json!([choice, choice, grant]),
        json!([grant, choice]),
    ] {
        assert!(prepare(&provider(bad), &recipients).is_empty());
    }
    // An authored name match cannot admit a runtime effect as a selection.
    let mut changed = recipients;
    changed[1] = record(
        "feats-srd",
        json!({
            "_id":"TestTraining0002","type":"effect","name":"Second","system":{}
        }),
    );
    assert!(prepare(&valid, &changed).is_empty());
}

#[test]
#[ignore = "requires the pinned source"]
fn directed_receipts_match_the_source_choice_and_timing() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let read = |path: &str| {
        record(
            if path.starts_with("backgrounds/") {
                "backgrounds"
            } else {
                "feats-srd"
            },
            serde_json::from_slice(&std::fs::read(root.join(format!("{path}.json"))).unwrap())
                .unwrap(),
        )
    };
    use crate::progression::{
        ProgressionIndex,
        qualification::{self as proof, Route},
    };
    let index = ProgressionIndex::new().unwrap();
    for (path, recipient, covered) in [
        (
            "feats/ancestry/versatile-heritages/nephilim/creative-prodigy",
            "impressive-performance",
            true,
        ),
        // This fallback does not require a known rank before the receipt.
        (
            "feats/ancestry/versatile-heritages/nephilim/idyllkin",
            "natural-medicine",
            false,
        ),
        ("backgrounds/mystic-tutor", "recognize-spell", true),
        (
            "backgrounds/adventure-paths/stolen-fate/keys-to-destiny",
            "assurance",
            true,
        ),
        (
            "backgrounds/adventure-paths/extinction-curse/clown",
            "virtuosic-performer",
            false,
        ),
    ] {
        let provider = read(path);
        let target_path = format!("feats/skill/level-1/{recipient}");
        let target = read(&target_path);
        let receipts = prepare(&provider, std::slice::from_ref(&target));
        let [receipt] = receipts.as_slice() else {
            panic!("expected a unique award for {path}")
        };
        let clauses = crate::progression::prepare(
            &target,
            &format!("packs/pf2e/{target_path}.json"),
            &index,
            &prepare_record_content(
                &target,
                ContentAudience {
                    include_gm: false,
                    include_owner: false,
                    implicit_check_dc: ContentVisibilityRule::None,
                },
                None,
                Some(&SourceReferenceIndex::default()),
            ),
        )
        .unwrap()
        .requirements;
        assert!(!clauses.is_empty());
        let result = proof::qualify(
            provider.key(),
            target.key(),
            Route::Award(receipt),
            &[],
            &proof::requirements(&clauses),
        );
        assert_eq!(result.residual.is_empty(), covered, "{path} {result:?}");
        assert_eq!(!result.training_fields.is_empty(), covered);
    }
    let mut targets = [
        "charming-liar",
        "assurance",
        "underwater-marauder",
        "lengthy-diversion",
        "dirty-trick",
        "dubious-knowledge",
        "quick-identification",
        "combat-climber",
        "terrain-expertise",
    ]
    .into_iter()
    .map(|name| read(&format!("feats/skill/level-1/{name}")))
    .collect::<Vec<_>>();
    targets.extend([
        read("feats/skill/level-7/water-sprint"),
        read("feats/class/shared-class-feats/level-10/quickened-casting"),
        read("feats/skill/level-1/quick-repair"),
    ]);
    let receipts = |source: &str| prepare(&read(source), &targets);
    for (source, i) in [
        ("backgrounds/charlatan", 0),
        ("backgrounds/raised-by-belief", 1),
        ("feats/ancestry/orc/level-1/orc-warmask", 5),
    ] {
        let awards = receipts(source);
        assert_eq!(awards.len(), 1, "{source}");
        assert_eq!(&awards[0].target, targets[i].key());
        assert_eq!(awards[0].role, ReceiptRole::Automatic, "{source}");
    }
    let spell = receipts("feats/archetype/time-mage/spell-acceleration");
    assert_eq!(spell.len(), 1);
    assert_eq!(&spell[0].target, targets[10].key());
    assert_eq!(spell[0].field, "/system/rules/0/uuid");
    assert_eq!(spell[0].timing().earliest_level, Some(12));
    assert_eq!(provider_level(&targets[10]), Some(10));
    let student = receipts("feats/class/monk/level-2/student-of-water");
    assert_eq!(student.len(), 2);
    assert_eq!(student[1].role, ReceiptRole::Conditional);
    assert_eq!(&student[1].target, targets[9].key());
    let terms = student[1].terms.declaration.as_ref().unwrap();
    assert_eq!(terms.rechecks(), Some(true));
    assert!(
        matches!(&terms.condition,Some(ActivationCondition::Test(GuardTest::PriorRank{subject:atlas_domain::ProficiencySubject::Skill{name:skill},rank:atlas_domain::ProficiencyState::Ranked(atlas_domain::ProficiencyRank::Master),..})) if skill=="Athletics")
    );
    let independent =
        receipts("backgrounds/adventure-paths/strength-of-thousands/sponsored-by-a-stranger");
    assert_eq!(independent.len(), 2);
    for (index, feat) in independent.iter().enumerate() {
        assert_eq!(feat.role, ReceiptRole::Offer);
        assert_eq!(&feat.target, targets[index + 5].key());
        assert!(
            matches!(feat.terms.declaration.as_ref().unwrap().condition,Some(ActivationCondition::Test(GuardTest::Choice{producer:2,option,..})) if option==index)
        );
    }
    let paired = receipts("backgrounds/adventure-paths/hells-destiny/anti-thrune-saboteur");
    assert_eq!(paired.len(), 2);
    for (index, feat) in paired.iter().enumerate() {
        assert_eq!(feat.role, ReceiptRole::Conditional);
        assert_eq!(&feat.target, targets[index + 3].key());
        assert!(
            matches!(feat.terms.declaration.as_ref().unwrap().condition,Some(ActivationCondition::Test(GuardTest::Choice{producer:0,option,..})) if option==index)
        );
    }
    // Both consumers supply "assurance". Only Assurance itself accepts
    // that flag. Terrain Expertise accepts "underground" under "terrain".
    // A matching option value alone cannot verify the requested binding.
    for (provider, flag_value, branches) in [
        ("dedicated-delver", "underground", [(7, false), (8, false)]),
        ("conservator", "thievery", [(11, false), (1, true)]),
    ] {
        let paired = receipts(&format!(
            "backgrounds/adventure-paths/sky-kings-tomb/{provider}"
        ));
        assert_eq!(paired.len(), branches.len());
        for (award, (target, verified)) in paired.iter().zip(branches) {
            assert_eq!(&award.target, targets[target].key());
            assert_eq!(
                award.role,
                if verified {
                    ReceiptRole::Conditional
                } else {
                    ReceiptRole::DisplayOnly
                }
            );
            let declaration = award.terms.declaration.as_ref().unwrap();
            assert_eq!(declaration.permits_proof(), verified);
            let [choice] = declaration.choices.as_slice() else {
                panic!("missing authored argument")
            };
            assert_eq!(choice.has_caption(), verified);
            assert_eq!(
                choice.output,
                GrantChoice::Literal {
                    flag: "assurance".into(),
                    value: flag_value.into()
                }
            );
        }
    }
}

#[test]
#[ignore = "requires the pinned source"]
fn direct_record_choice_coverage() {
    use crate::progression::tests::visit;
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut index = SourceReferenceIndex::default();
    let mut providers = vec![];
    let mut targets = BTreeMap::new();
    for (directory, pack) in [
        ("feats", "feats-srd"),
        ("class-features", "classfeatures"),
        ("actions", "actionspf2e"),
        ("backgrounds", "backgrounds"),
        ("ancestry-features", "ancestryfeatures"),
        ("ancestries", "ancestries"),
        ("heritages", "heritages"),
    ] {
        visit(&root.join(directory), &mut |_, input| {
            let dynamic = input["system"]["rules"].as_array().is_some_and(|rules| {
                rules.iter().any(|rule| {
                    rule["key"] == "GrantItem"
                        && rule["uuid"].as_str().and_then(binding_flag).is_some()
                })
            });
            if matches!(
                pack,
                "feats-srd" | "classfeatures" | "actionspf2e" | "ancestryfeatures"
            ) || dynamic
            {
                let source = record(pack, input);
                index.insert_source(source.key(), source.source());
                if let Some(target) = ReceiptReceiver::from_source(&source) {
                    targets.insert(source.key().clone(), target);
                }
                if dynamic {
                    providers.push(source);
                }
            }
        });
    }
    let mut offers = BTreeMap::new();
    for provider in providers {
        let content = prepare_record_content(
            &provider,
            ContentAudience {
                include_gm: false,
                include_owner: false,
                implicit_check_dc: ContentVisibilityRule::None,
            },
            None,
            Some(&index),
        );
        let links = ProficiencyLink::prepared(&content, &[]);
        for selected in selected_records(&provider, &links, |key| targets.get(key)) {
            let name = SourceNodeView::from(provider.source())
                .name()
                .value()
                .unwrap();
            offers
                .entry((provider.key().clone(), name.clone()))
                .or_insert_with(Vec::new)
                .push((
                    selected.field.clone(),
                    selected.producer,
                    selected.option,
                    selected.target.clone(),
                ));
        }
    }
    let mut count = 0;
    for ((provider, name), options) in &offers {
        for (field, producer, option, target) in options {
            println!("{provider}\t{name}\t{field}\t{producer}\t{option}\t{target}");
            count += 1;
        }
    }
    assert_eq!((offers.len(), count), (17, 42));
    assert!(
        offers
            .keys()
            .any(|(_, name)| name == "Sponsored by a Stranger")
    );
}
