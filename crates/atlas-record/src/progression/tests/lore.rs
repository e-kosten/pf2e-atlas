use super::*;
use ProficiencyRank::*;
use atlas_domain::GuardTest;
use atlas_domain::{Advancement, Capability, ChangeOperation, GrantComparison, SkillGroup};

const ALDORI: &str = "You gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] feat for Dueling Lore; if you were already trained in Dueling Lore, you also become trained in a Lore skill of your choice.";
const FAMILIARITY: &str = "You have familiarity with Aldori dueling swords, treating them as martial weapons for the purposes of proficiency.";
const ADDITIONAL: &str = "Choose a Lore skill subcategory. You become trained in it. At 3rd, 7th, and 15th levels, you gain an additional skill increase you can apply only to the chosen Lore subcategory.";
const REPEAT: &str = "Each time you must select a new subcategory of Lore and you gain the additional skill increases to that subcategory for the listed levels.";

fn any_lore() -> ProficiencySubject {
    ProficiencySubject::SkillGroup {
        group: SkillGroup::AnyLore,
    }
}

fn additional(text: &str) -> SourceBackedRecord {
    record(
        "feats-srd",
        json!({"_id":"BocFD2KV0qgUC76x","type":"feat","name":"Additional Lore","system":{
            "description":{"value":text},"rules":[],"level":{"value":1},"traits":{"value":["general","skill"]}
        }}),
    )
}

fn aldori() -> Value {
    json!({"_id":"pI97a5xSg4LbBY1g","type":"feat","name":"Aldori Duelist Dedication","system":{
        "description":{"value":format!("<p>{ALDORI}</p><p>{FAMILIARITY}</p>")},
        "rules":[
            {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"},
            {"key":"MartialProficiency","definition":["item:base:aldori-dueling-sword"],"sameAs":"martial","slug":"aldori-dueling-sword"}
        ],
        "traits":{"value":["dedication","archetype"]},"level":{"value":2}
    }})
}

#[test]
fn additional_lore_stages_share_one_open_subcategory() {
    let source = additional(&format!("{ADDITIONAL} {REPEAT}"));
    let rows = proficiency_evidence(&source).bindings();
    assert_eq!(
        rows.iter()
            .map(|r| r
                .effect
                .increase_from()
                .and_then(atlas_domain::ProficiencyState::earned))
            .collect::<Vec<_>>(),
        [None, Some(Trained), Some(Expert), Some(Master)]
    );
    assert_eq!(
        rows.iter()
            .map(|r| (r.effect.level, r.effect.rank))
            .collect::<Vec<_>>(),
        [
            (None, Trained),
            (Some(3), Expert),
            (Some(7), Master),
            (Some(15), Legendary)
        ]
    );
    for row in rows {
        assert_eq!(row.effect.subject, any_lore());
        assert_eq!(row.effect.selection, OutcomeSelection::Open);
        assert_eq!(row.effect.field, "/system/description/value");
        assert!(row.effect.written.unwrap().contains(REPEAT));
        assert_eq!(row.effect.restrictions, [REPEAT]);
    }
    for drift in [
        ADDITIONAL.replace("7th", "8th"),
        ADDITIONAL.into(),
        format!("{ADDITIONAL} {ADDITIONAL} {REPEAT}"),
        format!("{ADDITIONAL} This training lasts one day. {REPEAT}"),
    ] {
        assert!(
            proficiency_evidence(&additional(&drift))
                .bindings()
                .is_empty()
        )
    }
}

#[test]
fn an_unresolved_written_award_keeps_only_the_independent_choice() {
    let owner = record("feats-srd", aldori());
    let target = additional(&format!("{ADDITIONAL} {REPEAT}"));
    let support = with_additional(&target);
    let mut links = [ProficiencyLink {
        field: "/system/description/value".into(),
        occurrence: Some("0".into()),
        authored: "Compendium.pf2e.feats-srd.Item.Additional Lore".into(),
        target: None,
    }];
    let rows = |links: &[ProficiencyLink]| {
        support
            .support
            .interpret_with_links(
                &crate::progression::RuleInputs::read(&owner),
                links,
                &crate::progression::CreationInput::read(&owner),
            )
            .0
            .bindings()
    };
    assert_eq!(rows(&links).len(), 1);
    links[0].target = Some(target.key().clone());
    assert_eq!(rows(&links).len(), 5);
    links[0].field = "/system/other".into();
    assert_eq!(rows(&links).len(), 1);
}

fn with_additional(target: &SourceBackedRecord) -> GrantFixture {
    let mut support = GrantFixture::default();
    support.observe(target);
    support
}

fn assert_aldori(support: &GrantFixture, source: &SourceBackedRecord, grant: usize, weapon: usize) {
    let rows = support.interpret(source).bindings();
    let named = ProficiencySubject::Lore {
        name: "Dueling Lore".into(),
    };
    let lore = rows
        .iter()
        .filter(|r| r.effect.subject == named || r.effect.subject == any_lore())
        .collect::<Vec<_>>();
    assert_eq!(lore.len(), 5);
    assert_eq!(lore[0].effect.subject, named);
    assert_eq!(lore[0].effect.selection, OutcomeSelection::Fixed);
    assert_eq!(lore[0].effect.field, format!("/system/rules/{grant}/uuid"));
    assert!(access::grants_fixed_feat(
        &crate::progression::RuleInputs::read(source),
        &lore[0].effect.field,
        "Compendium.pf2e.feats-srd.Item.Additional Lore"
    ));
    assert_eq!(lore[4].effect.selection, OutcomeSelection::Open);
    assert_eq!(lore[4].effect.subject, any_lore());
    assert_eq!(
        lore[4].effect.eligibility,
        Some(ActivationCondition::Test(GuardTest::PriorRank {
            subject: named,
            comparison: GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(Trained)
        }))
    );
    use atlas_domain::ProficiencyChange::{GrantMinimum, IncreaseOne};
    assert_eq!(
        lore.iter()
            .map(|r| (r.effect.level, r.effect.rank, r.effect.change))
            .collect::<Vec<_>>(),
        [
            (None, Trained, GrantMinimum),
            (Some(3), Expert, IncreaseOne),
            (Some(7), Master, IncreaseOne),
            (Some(15), Legendary, IncreaseOne),
            (None, Trained, GrantMinimum)
        ]
    );
    assert!(
        lore[..4]
            .iter()
            .all(|p| p.effect.subject == lore[0].effect.subject)
    );
    assert!(
        !rows
            .iter()
            .any(|r| matches!(&r.effect.subject, ProficiencySubject::ClassCategory { .. }))
    );
    let changes = capabilities(source);
    let [Advancement::Capability(change)] = changes.as_slice() else {
        panic!("{changes:?}")
    };
    assert_eq!(
        change.target,
        Capability::WeaponProficiency {
            weapon: "aldori-dueling-sword".into()
        }
    );
    assert_eq!(
        change.operation,
        ChangeOperation::InheritCategory {
            category: ClassProficiency::Martial
        }
    );
    assert_eq!(change.field, format!("/system/rules/{weapon}"));
    assert_eq!(change.written.as_deref(), Some(FAMILIARITY));
}

#[test]
fn aldori_inherits_a_category_and_fallback_lore_is_conditional() {
    let support = with_additional(&additional(&format!("{ADDITIONAL} {REPEAT}")));
    assert_aldori(&support, &record("feats-srd", aldori()), 0, 1);
    for (field, change) in [
        ("sameAs", json!("simple")),
        ("maxRank", json!("trained")),
        ("predicate", json!(["class:fighter"])),
        ("definition", json!(["item:base:dagger"])),
        ("value", json!(2)),
    ] {
        let mut body = aldori();
        body["system"]["rules"][1][field] = change;
        let source = record("feats-srd", body);
        assert!(capabilities(&source).is_empty());
        assert_eq!(support.interpret(&source).bindings().len(), 5);
    }
    let mut body = aldori();
    body["system"]["rules"][0]["predicate"] = json!(["class:fighter"]);
    let source = record("feats-srd", body);
    assert!(proficiency_evidence(&source).bindings().is_empty());
    assert_eq!(capabilities(&source).len(), 1);
}

#[test]
fn required_level_preserves_the_conjunction_but_does_not_cross_or_or_not() {
    let defense = "feature:divine-defense";
    let threshold = json!({"gte":["self:level",13]});
    let read = |guard: Value| {
        let source = record(
            "classfeatures",
            json!({
                "_id":"xxkszluN9icAiTO4","type":"feat","name":"First Doctrine (Warpriest)",
                "system":{"rules":[
                    {"key":"ActiveEffectLike","mode":"upgrade","path":"system.proficiencies.defenses.light.rank","value":2,"predicate":guard},
                    {"key":"ActiveEffectLike","mode":"upgrade","path":"system.proficiencies.defenses.medium.rank","value":2,"predicate":guard}
                ]}
            }),
        );
        let rows = proficiency_evidence(&source).bindings();
        assert_eq!(rows.len(), 2);
        rows
    };
    for row in read(json!([threshold, defense])) {
        assert_eq!(row.effect.level, Some(13));
        assert!(matches!(&row.condition,Some(ActivationCondition::All(parts)) if parts.len()==2));
    }
    for (guard, level) in [
        (json!([{"or":[threshold,defense]}]), None),
        (json!([{"not":threshold}]), None),
        (
            json!([threshold,{"and":[defense,{"gte":["self:level",15]}]}]),
            Some(15),
        ),
        (json!([{"lte":["self:level",13]}, defense]), None),
    ] {
        for row in read(guard) {
            assert_eq!(row.effect.level, level);
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_lore_grant_resolves_exactly_and_inheritance_remains_separate() {
    use crate::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    use crate::source_record::{SourceRelationshipKind, resolve_source_relationships};
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let load = |pack: &str, path: &str| {
        record(
            pack,
            serde_json::from_slice(&std::fs::read(root.join(format!("{path}.json"))).unwrap())
                .unwrap(),
        )
    };
    let feat = |name: &str| load("feats-srd", &format!("feats/{name}"));
    let additional = feat("skill/level-1/additional-lore");
    let aldori = feat("archetype/aldori-duelist/level-2/aldori-duelist-dedication");
    let mut resolver = SourceReferenceIndex::default();
    for record in [&additional, &aldori] {
        resolver.insert_source(record.key(), record.source());
    }
    let grants = resolve_source_relationships(&aldori, Some(&resolver));
    assert!(grants.iter().any(|r|r.kind==SourceRelationshipKind::DeclaredGrant
        && r.locator.field=="/system/rules/2/uuid"
        && matches!(&r.resolution,ContentReferenceResolution::Resolved(ContentReferenceTarget::Record{key}) if key==additional.key())));
    let support = with_additional(&additional);
    assert_aldori(&support, &aldori, 2, 3);
    assert_eq!(proficiency_evidence(&additional).bindings().len(), 4);
    for (path, expected) in [
        (
            "archetype/blackjacket/blackjacket-dedication",
            "Warfare Lore",
        ),
        (
            "archetype/hellknight/level-2/hellknight-dedication",
            "Hell Lore",
        ),
    ] {
        let rows = support.interpret(&feat(path)).bindings();
        assert!(rows.iter().any(|r|r.effect.subject==any_lore() && matches!(&r.effect.eligibility,
            Some(ActivationCondition::Test(GuardTest::PriorRank{subject:ProficiencySubject::Lore{name},..})) if name==expected)));
    }
    for path in [
        "heritages/jotunborn/sage-jotunborn",
        "heritages/automaton/newly-minted-automaton",
    ] {
        let owner = load("heritages", path);
        assert_eq!(ProficiencySupport::dependencies(&owner), [additional.key()]);
        assert!(
            !proficiency_evidence(&owner)
                .bindings()
                .iter()
                .any(|r| r.effect.subject == any_lore())
        );
        let rows = support.interpret(&owner).bindings();
        assert!(rows.iter().any(|r| r.effect.subject == any_lore()
            && r.effect.eligibility.is_none()
            && r.effect.selection == OutcomeSelection::Open));
    }
    assert!(
        !support
            .interpret(&feat("archetype/pirate/level-2/pirate-dedication"))
            .bindings()
            .iter()
            .any(|r| r.effect.subject == any_lore())
    );
    for (path, base, category) in [
        (
            "level-2/crossbow-infiltrator-dedication",
            "repeating-hand-crossbow",
            ClassProficiency::Martial,
        ),
        (
            "level-4/crescent-cross-training",
            "crescent-cross",
            ClassProficiency::Simple,
        ),
    ] {
        let source = feat(&format!("archetype/crossbow-infiltrator/{path}"));
        let changes = capabilities(&source);
        let [Advancement::Capability(c)] = changes.as_slice() else {
            panic!()
        };
        assert_eq!(
            c.target,
            Capability::WeaponProficiency {
                weapon: base.into()
            }
        );
        assert_eq!(c.operation, ChangeOperation::InheritCategory { category });
    }
    let first = load("classfeatures", "class-features/first-doctrine-warpriest");
    let rows = proficiency_evidence(&first).bindings();
    for i in [1, 2] {
        assert!(rows.iter().any(|r| r.effect.field == format!("/system/rules/{i}")
            && r.effect.level == Some(13)
            && matches!(&r.condition,Some(ActivationCondition::All(terms)) if terms.len()==2)));
    }
}

#[test]
fn linked_lore_checks_the_award_and_the_extra_choice_separately() {
    let support = with_additional(&additional(&format!("{ADDITIONAL} {REPEAT}")));
    let check = |id: &str, text: &str, predicate: Option<&str>| {
        let mut grant =
            json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"});
        if let Some(p) = predicate {
            grant["predicate"] = json!([p]);
        }
        support.interpret(&record(
            "feats-srd",
            json!({
                "_id":id,"type":"feat","name":"Independent source",
                "system":{"description":{"value":text},"rules":[grant]}
            }),
        ))
    };
    assert!(
        check("FreshLoreAward01", ALDORI, None)
            .bindings()
            .is_empty()
    );
    let check = |text: &str, predicate: Option<&str>| check("pI97a5xSg4LbBY1g", text, predicate);
    let fixed = ALDORI.split_once(';').unwrap().0;
    {
        let text = ALDORI.to_string();
        let evidence = check(&text, None);
        assert_eq!(evidence.bindings().len(), 5);
        let time_limited = check(&format!("{text} This training lasts only one day."), None);
        assert_eq!(time_limited.bindings().len(), 4);
        assert_ne!(time_limited.bindings()[0].effect.subject, any_lore());
        for restricted in [
            format!("{text} This proficiency in Dueling Lore lasts only one day."),
            text.replace(
                "choice.",
                "choice, but your training in Dueling Lore lasts only one day.",
            ),
            text.replace(
                "choice.",
                "choice if your training in Dueling Lore has expired.",
            ),
        ] {
            assert!(
                check(&restricted, None).bindings().is_empty(),
                "{restricted}"
            );
        }
        let row = &evidence.bindings()[4];
        assert_eq!(row.effect.subject, any_lore());
        assert_eq!(
            row.effect.eligibility,
            Some(ActivationCondition::Test(GuardTest::PriorRank {
                subject: ProficiencySubject::Lore {
                    name: "Dueling Lore".into()
                },
                comparison: GrantComparison::AtLeast,
                rank: atlas_domain::ProficiencyState::Ranked(Trained),
            }))
        );
        assert!(check(&text, Some("class:rogue")).bindings().is_empty());
        let changed = check(
            &text.replace("already trained in Dueling", "already trained in Music"),
            None,
        );
        assert_eq!(changed.bindings().len(), 4);
        assert_ne!(changed.bindings()[0].effect.subject, any_lore());
        assert_eq!(
            changed.diagnostics[0].reason,
            ProficiencyIssue::MissingWitness
        );
        assert_eq!(
            check(&text.replace("choice.", "choice for one day."), None)
                .bindings()
                .len(),
            4
        );
        assert_eq!(
            check(&text.replace("you also become", "your ally becomes"), None)
                .bindings()
                .len(),
            4
        );
    }
    for bad in [
        format!("If you are trained, {fixed}."),
        format!("{fixed} or any Lore."),
        format!("{fixed} for one day."),
        format!("{fixed}, unless you already have it."),
        format!("{fixed}; unless you already have it."),
        format!("{fixed}. This training lasts only one day."),
    ] {
        assert!(check(&bad, None).bindings().is_empty(), "{bad}");
    }
}

#[test]
fn missing_or_changed_training_witness_preserves_explicit_extra_lore() {
    let owner = record("feats-srd", aldori());
    let original = additional(&format!("{ADDITIONAL} {REPEAT}"));
    assert_eq!(ProficiencySupport::dependencies(&owner), [original.key()]);
    let mut support = GrantFixture::default();
    let only_extra = |s: &GrantFixture| {
        let evidence = s.interpret(&owner);
        assert_eq!(evidence.bindings().len(), 1);
        assert_eq!(evidence.bindings()[0].effect.subject, any_lore());
        assert!(evidence.bindings()[0].effect.eligibility.is_some());
        assert!(
            evidence
                .diagnostics
                .iter()
                .any(|d| d.reason == ProficiencyIssue::MissingWitness)
        );
    };
    only_extra(&support);
    let title_change = record(
        "feats-srd",
        json!({"_id":"BocFD2KV0qgUC76x","type":"feat","name":"Changed","system":{
            "description":{"value":format!("{ADDITIONAL} {REPEAT}")},"rules":[]
        }}),
    );
    for changed in [
        title_change,
        additional(&format!(
            "{} {REPEAT}",
            ADDITIONAL.replace("trained", "untrained")
        )),
    ] {
        support = with_additional(&original);
        assert_eq!(support.interpret(&owner).bindings().len(), 5);
        support
            .support
            .observe(&crate::progression::RuleInputs::read(&changed));
        only_extra(&support);
    }
}

#[test]
fn a_separate_whole_skill_rule_does_not_hide_an_open_grants_dependency() {
    let owner = record(
        "heritages",
        json!({
            "_id":"NUUWs7jFwsIPmx3p", "type":"feat","name":"Mixed Lore",
            "system":{
                "description":{"value":"You also gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] general feat for a lore skill of your choice."},
                "rules":[
                    {"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"},
                    {"key":"ActiveEffectLike","mode":"override","path":"system.skills.theater-lore","value":{"attribute":"int","label":"Theater Lore","rank":"match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)"}}
                ]
            }
        }),
    );
    let target = additional(&format!("{ADDITIONAL} {REPEAT}"));
    assert_eq!(ProficiencySupport::dependencies(&owner), [target.key()]);
    let independent = proficiency_evidence(&owner).bindings();
    assert_eq!(independent.len(), 4);
    assert!(independent.iter().all(|r| r.effect.subject != any_lore()));
    let all = with_additional(&target).interpret(&owner).bindings();
    assert_eq!(all.len(), 8);
    assert_eq!(all[4].effect.subject, any_lore());
}

#[test]
fn unreviewed_passive_lore_prose_cannot_publish_awards() {
    let read = |text: &str| {
        proficiency_evidence(&record(
            "feats-srd",
            json!({
                "_id":"AnotherLoreAward","name":"Mariner","type":"feat",
                "system":{"actionType":{"value":"passive"},"description":{"value":text},"rules":[]}
            }),
        ))
        .bindings()
    };
    let clause = "You also become trained in High Seas Lore.";
    assert!(read(clause).is_empty());
    for text in [
        "If you are a sailor, you also become trained in Sailing Lore.",
        "You also become trained in your choice of Sailing Lore or Fishing Lore for one day.",
        "You become trained in a Lore skill of your choice only when sailing.",
        "You become trained in Ship Lore, and you can use this proficiency only to Recall Knowledge.",
        "You become trained in Ship Lore and Fishing Lore until you next rest.",
        "You become trained in a Lore skill, such as Sailing Lore or Fishing Lore.",
        "You become trained in Guild Lore, Legal Lore, or Guild Lore.",
        "You become trained in History Lore, or an expert in Forest Lore if you were already trained in it.",
        "You also become trained in Sailing Lore for one day.",
        "You also become trained in Sailing Lore. This training lasts one day.",
        "You also become trained in Sailing Lore. You remain trained for one day.",
        "You become trained in Sailing Lore. You can use Sailing Lore only to Recall Knowledge.",
        "You become trained in two Lore skills of your choice until tomorrow.",
        "For example, You also become trained in Sailing Lore.",
    ] {
        assert!(read(text).is_empty(), "{text}");
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn ordinary_lore_in_pinned_feats_and_backgrounds() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let read = |pack, path: &str| {
        let item =
            serde_json::from_slice(&std::fs::read(root.join(format!("{path}.json"))).unwrap())
                .unwrap();
        proficiency_evidence(&record(pack, item)).bindings()
    };
    for (path, names) in [
        ("ancestry/vanara/level-1/vanara-lore", &["Vanara Lore"][..]),
        (
            "ancestry/nagaji/level-1/nagaji-lore",
            &["Nagaji Lore", "Naga Lore"][..],
        ),
        (
            "class/investigator/level-1/underworld-investigator",
            &["Underworld Lore"][..],
        ),
        (
            "archetype/harrower/harrower-dedication",
            &["Fortune-Telling Lore"][..],
        ),
        (
            "archetype/zephyr-guard/know-the-beat",
            &[
                "Guild Lore",
                "Legal Lore",
                "Mercantile Lore",
                "Underworld Lore",
            ][..],
        ),
    ] {
        let rows = read("feats-srd", &format!("feats/{path}"));
        let named = rows
            .iter()
            .filter_map(|r| match &r.effect.subject {
                ProficiencySubject::Lore { name } => {
                    assert_eq!(r.effect.rank, Trained);
                    assert_eq!(
                        r.effect.selection,
                        if names.len() > 1 {
                            OutcomeSelection::Named
                        } else {
                            OutcomeSelection::Fixed
                        }
                    );
                    Some(name.as_str())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(named, names, "{path}");
    }
    for (pack, path, names) in [
        (
            "feats-srd",
            "feats/ancestry/azarketi/level-1/ancestral-insight",
            &["Alghollthu Lore", "Azlanti Lore"][..],
        ),
        (
            "heritages",
            "heritages/yaksha/respite-of-a-thousand-roofs",
            &["Cooking Lore"][..],
        ),
    ] {
        let rows = read(pack, path);
        for name in names {
            assert!(
                rows.iter().any(
                    |p| matches!(&p.effect.subject,ProficiencySubject::Lore{name:actual} if actual==name)
                        && p.effect.rank == Trained
                        && p.effect.selection == OutcomeSelection::Fixed
                ),
                "{path}: {name}"
            );
        }
    }
    let rows = read(
        "feats-srd",
        "feats/archetype/runescarred/runescarred-dedication",
    );
    assert_eq!(
        rows.iter()
            .filter(
                |p| matches!(&p.effect.subject,ProficiencySubject::Lore{name} if name=="Thassilon Lore")
            )
            .count(),
        2
    );
    assert_eq!(
        rows.iter()
            .filter(
                |p| matches!(&p.effect.subject,ProficiencySubject::Skill{name} if name=="Arcana")
                    && p.effect.rank == Expert
            )
            .count(),
        1
    );
    for path in [
        "gossip",
        "banished-celestial",
        "favored",
        "adventure-paths/agents-of-edgewatch/post-guard-of-all-trades",
    ] {
        let rows = read("backgrounds", &format!("backgrounds/{path}"));
        assert_eq!(
            rows.iter()
                .filter(|p| p.effect.subject == any_lore()
                    && p.effect.selection == OutcomeSelection::Open
                    && p.effect.rank == Trained)
                .count(),
            1,
            "{path}"
        );
        assert!(
            rows.iter()
                .any(|p| matches!(p.effect.subject, ProficiencySubject::Skill { .. })),
            "{path}"
        );
    }
}

#[test]
fn linked_schedule_uses_written_subject_and_keeps_independent_awards() {
    let schedule = |path: &str| {
        json!({
            "key":"ActiveEffectLike","mode":"override","path":path,
            "value":{"attribute":"int","label":"{item|name}","rank":"match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)"}
        })
    };
    for text in [
        "For Elf Lore, you gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] feat.",
        "Changed.",
    ] {
        let mut mirror = schedule("system.skills.elf-lore");
        mirror["value"]["label"] = json!("PF2E.SpecificLore.Elf");
        let owner = record(
            "feats-srd",
            json!({"_id":"UnreviewedLore01","type":"feat","name":"New Lore",
            "system":{"description":{"value":text},"rules":[mirror,{"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"}]}}),
        );
        assert!(proficiency_evidence(&owner).bindings().is_empty());
    }
    let make = |id: &str, name: &str, mut rules: Vec<Value>| {
        rules.push(
            json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Additional Lore"}),
        );
        record(
            "feats-srd",
            json!({
                "_id":id,"name":"Study","type":"feat","system":{
                    "description":{"value":format!("You also gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] general feat for {name} Lore.")},
                    "rules":rules
                }
            }),
        )
    };
    let owner = make(
        "4mLlHpD41101H0Iy",
        "Hag",
        vec![
            schedule("system.skills.sailing-lore"),
            schedule("system.skills.changeling-lore"),
        ],
    );
    let linked = additional(&format!("{ADDITIONAL} {REPEAT}"));
    assert_eq!(ProficiencySupport::dependencies(&owner), [linked.key()]);
    let ranks = |support: &GrantFixture, owner: &SourceBackedRecord, name: &str| {
        support.interpret(owner).bindings().into_iter().filter(|r| matches!(&r.effect.subject, ProficiencySubject::Lore{name: subject} if subject == name)).map(|r|(r.effect.level,r.effect.rank,r.effect.change)).collect::<Vec<_>>()
    };
    let mut support = GrantFixture::default();
    use atlas_domain::ProficiencyChange::{GrantMinimum, IncreaseOne};
    let stages = [
        (None, Trained, GrantMinimum),
        (Some(3), Expert, IncreaseOne),
        (Some(7), Master, IncreaseOne),
        (Some(15), Legendary, IncreaseOne),
    ];
    for _ in 0..2 {
        assert!(ranks(&support, &owner, "Changeling Lore").is_empty());
        assert!(ranks(&support, &owner, "Hag Lore").is_empty());
        assert_eq!(ranks(&support, &owner, "Sailing Lore").len(), 4);
        support = with_additional(&linked);
        assert_eq!(ranks(&support, &owner, "Hag Lore"), stages);
        support
            .support
            .observe(&crate::progression::RuleInputs::read(&additional(
                "Other training.",
            )));
    }
    support
        .support
        .observe(&crate::progression::RuleInputs::read(&linked));
    // A new owner requires explicit review. Do not publish competing automation.
    let other = make(
        "AnotherLoreAward",
        "Harbor",
        vec![schedule("system.skills.coast-lore")],
    );
    assert!(ranks(&support, &other, "Harbor Lore").is_empty());
    assert!(ranks(&support, &other, "Coast Lore").is_empty());
    let drift = |text: &str| {
        record(
            "feats-srd",
            json!({"_id":"AnotherLoreAward","name":"Study","type":"feat","system":{
                "description":{"value":format!("<p> You gain the @UUID[Compendium.pf2e.feats-srd.Item.Additional Lore] feat for {text}</p>")},
                "rules":[schedule("system.skills.harbor-lore"),schedule("system.skills.sailing-lore")]
            }}),
        )
    };
    let mixed = make(
        "HarborLoreAward1",
        "Harbor",
        vec![
            json!({"key":"ActiveEffectLike","mode":false}),
            schedule("system.skills.harbor-lore"),
            schedule("system.skills.sailing-lore"),
        ],
    );
    assert!(ProficiencySupport::dependencies(&mixed).is_empty());
    assert!(ranks(&GrantFixture::default(), &mixed, "Harbor Lore").is_empty());
    assert!(ranks(&support, &mixed, "Harbor Lore").is_empty());
    assert_eq!(ranks(&support, &mixed, "Sailing Lore").len(), 4);
    let whitespace = drift("Harbor Lore.");
    assert!(ranks(&support, &drift("<em>Harbor Lore</em>."), "Harbor Lore").is_empty());
    assert!(ranks(&support, &whitespace, "Harbor Lore").is_empty());
    for limit in [
        " for a day.",
        ". You gain this proficiency only until your next daily preparations.",
    ] {
        let changed = drift(&format!("<em>Harbor Lore</em>{limit}"));
        assert!(ranks(&support, &changed, "Harbor Lore").is_empty());
        assert_eq!(ranks(&support, &changed, "Sailing Lore").len(), 4);
    }
    let duplicate = make(
        "AnotherLoreAward",
        "Harbor",
        vec![
            schedule("system.skills.harbor-lore"),
            schedule("system.skills.sailing-lore"),
            schedule("system.skills.harbor-lore"),
        ],
    );
    for current in [&support, &GrantFixture::default()] {
        assert!(ranks(current, &duplicate, "Harbor Lore").is_empty());
        assert_eq!(ranks(current, &duplicate, "Sailing Lore").len(), 4);
    }
    let stale = make(
        "4mLlHpD41101H0Iy",
        "Hag",
        vec![schedule("system.skills.coast-lore")],
    );
    assert!(ranks(&support, &stale, "Coast Lore").is_empty());
    assert!(ranks(&support, &stale, "Hag Lore").is_empty());
    let duplicate = make(
        "4mLlHpD41101H0Iy",
        "Hag",
        vec![
            schedule("system.skills.changeling-lore"),
            schedule("system.skills.hag-lore"),
        ],
    );
    assert!(ranks(&support, &duplicate, "Hag Lore").is_empty());
    let repaired = make(
        "4mLlHpD41101H0Iy",
        "Hag",
        vec![schedule("system.skills.hag-lore")],
    );
    assert_eq!(ranks(&support, &repaired, "Hag Lore"), stages);
    assert_eq!(ProficiencySupport::dependencies(&repaired), [linked.key()]);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn linked_lore_uses_the_same_steps_across_source_encodings() {
    use atlas_domain::ProficiencyChange::{GrantMinimum, IncreaseOne};
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let load = |path: &str| {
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
    let target = load("feats/skill/level-1/additional-lore");
    let support = with_additional(&target);
    for (path, expected) in [
        (
            "feats/ancestry/catfolk/level-1/catfolk-lore",
            "Catfolk Lore",
        ),
        (
            "feats/ancestry/fetchling/level-1/fetchling-lore",
            "Netherworld Lore",
        ),
        (
            "feats/ancestry/automaton/level-1/automaton-lore",
            "Automaton Lore",
        ),
        (
            "feats/archetype/wild-hunter/level-8/wild-hunter-dedication",
            "Hunting Lore",
        ),
        ("backgrounds/returned", "Boneyard Lore"),
        ("backgrounds/pathfinder-hopeful", ""),
    ] {
        let owner = load(path);
        assert_eq!(
            ProficiencySupport::dependencies(&owner),
            [target.key()],
            "{path}"
        );
        let e = support.interpret(&owner);
        let subject = if expected.is_empty() {
            any_lore()
        } else {
            ProficiencySubject::Lore {
                name: expected.into(),
            }
        };
        let rows = e.bindings();
        let ranks = rows
            .iter()
            .filter(|p| p.effect.subject == subject)
            .map(|p| (p.effect.rank, p.effect.change, p.effect.level))
            .collect::<Vec<_>>();
        assert_eq!(
            ranks,
            [
                (Trained, GrantMinimum, None),
                (Expert, IncreaseOne, Some(3)),
                (Master, IncreaseOne, Some(7)),
                (Legendary, IncreaseOne, Some(15))
            ],
            "{path}"
        );
        if expected.is_empty() {
            let trained=rows.iter().filter(|p|matches!(&p.effect.subject,ProficiencySubject::Lore{name} if name=="Pathfinder Society Lore")).map(|p|p.effect.rank).collect::<Vec<_>>();
            assert_eq!(trained, [Trained]);
        }
        if expected == "Hunting Lore" {
            let times = e
                .grants
                .iter()
                .flat_map(|g| g.rank_steps())
                .filter(|(_, b)| b.effect.subject == subject)
                .map(|(_, b)| b.timing.earliest_level)
                .collect::<Vec<_>>();
            assert_eq!(times, [Some(8), Some(8), Some(8), Some(15)]);
        }
    }
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn scheduled_choices_require_their_original_timing_but_keep_unrelated_grants() {
    let path = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
        .join("packs/pf2e/heritages/shisk/lorekeeper-shisk.json");
    let mut item: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    item["system"]["rules"] = json!([{"key":"ActiveEffectLike","mode":"upgrade","path":"system.skills.athletics.rank","value":1}]);
    let text = item["system"]["description"]["value"]
        .as_str()
        .unwrap()
        .to_owned();
    for (description, count) in [
        (text.clone(), 3),
        (text.replace("5th level", "6th level"), 1),
        (
            text.replace("skills.</p>", "skills. This training lasts one day.</p>"),
            1,
        ),
    ] {
        item["system"]["description"]["value"] = json!(description);
        let facts = proficiency_evidence(&record("heritages", item.clone()));
        assert_eq!(facts.grants.len(), count);
        assert!(facts.bindings().iter().any(
            |p| matches!(&p.effect.subject,ProficiencySubject::Skill{name} if name=="Athletics")
        ));
    }
}

#[test]
#[ignore = "requires pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_daily_ranks_follow_permanent_lore() {
    let load = |name: &str| {
        record(
            "feats-srd",
            serde_json::from_slice(
                &std::fs::read(
                    std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
                        .join(format!("packs/pf2e/feats/{name}.json")),
                )
                .unwrap(),
            )
            .unwrap(),
        )
    };
    let provider = load("archetype/twilight-talon/level-4/twilight-talon-dedication");
    let support = with_additional(&load("skill/level-1/additional-lore"));
    let mut evidence = support.interpret(&provider);
    let daily = |e: &ProficiencyEvidence| {
        e.grants
            .iter()
            .flat_map(|g| g.rank_steps())
            .filter(|(_, b)| b.timing.trigger == atlas_domain::OutcomeTrigger::DailyPreparations)
            .map(|(_, b)| (b.effect.rank, b.timing.earliest_level))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        daily(&evidence),
        [(Trained, Some(4)), (Expert, Some(7)), (Master, Some(15))]
    );
    assert_eq!(
        daily(&GrantFixture::default().interpret(&provider)),
        [(Trained, Some(4)), (Expert, None), (Master, None)]
    );
    for step in evidence.grants.iter_mut().flat_map(|g| &mut g.steps) {
        if step.timing.trigger != atlas_domain::OutcomeTrigger::DailyPreparations {
            continue;
        }
        for effect in &mut step.effects {
            let atlas_domain::Effect::Proficiency(row) = effect else {
                continue;
            };
            if row.rank != Master {
                continue;
            }
            let Some(atlas_domain::ActivationCondition::Test(GuardTest::PriorRank {
                rank,
                comparison,
                ..
            })) = &mut row.eligibility
            else {
                panic!()
            };
            *comparison = GrantComparison::Above;
            *rank = atlas_domain::ProficiencyState::Ranked(Master);
            step.timing.earliest_level = Some(4);
        }
    }
    assert_eq!(daily(&evidence)[2], (Master, Some(4)));
    timing::resolve_prior_ranks(&mut evidence.grants);
    assert_eq!(daily(&evidence)[2], (Master, Some(15)));
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn a_verified_background_mirror_does_not_reserve_an_independent_slot() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut raw: Value =
        serde_json::from_slice(&std::fs::read(root.join("backgrounds/returned.json")).unwrap())
            .unwrap();
    raw["system"]["trainedSkills"]["lore"] = json!(["Boneyard Lore", "Esoteric Lore"]);
    let owner = record("backgrounds", raw);
    let rows = proficiency_evidence(&owner).bindings();
    let slots = rows
        .iter()
        .filter_map(|p| match &p.effect.subject {
            ProficiencySubject::Lore { name } => Some((name.as_str(), p.effect.rank)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(slots, [("Esoteric Lore", Trained)]);
}
