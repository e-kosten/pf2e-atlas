use super::*;
use crate::progression::{EntryConditionExt, EntryTest};

#[test]
fn qualified_casting_preserves_rank_scope_and_innate_origin() {
    let source = feat(
        "feats-srd",
        "CastingFixture01",
        "Casting fixture",
        &[
            "can cast 3rd rank spells",
            "ability to cast 6th-rank or higher spells from spell slots",
            "at least one innate spell gained from an elf ancestry feat",
            "at least one innate spell from a gnome heritage or ancestry feat that shares a tradition with at least one of your focus spells",
            "master in spell attack rolls and spell DCs",
            "at least one summon spell in your spellbook or repertoire",
            "ability to cast divine spells",
        ],
    );
    use CastingCriterion::*;
    let tests = [
        CastRank {
            rank: 3,
            comparison: RankComparison::Exact,
            from_slots: false,
        },
        CastRank {
            rank: 6,
            comparison: RankComparison::AtLeast,
            from_slots: true,
        },
        InnateSpell {
            traditions: vec![],
            origin: Some(InnateSpellOrigin {
                ancestry: TraitKey::new("elf").unwrap(),
                heritage_allowed: false,
            }),
        },
        InnateSharesFocusTradition {
            origin: InnateSpellOrigin {
                ancestry: TraitKey::new("gnome").unwrap(),
                heritage_allowed: true,
            },
        },
        SpellAttackAndDcProficiency {
            minimum: ProficiencyRank::Master,
        },
        SummonInSpellbookOrRepertoire,
        CastTradition {
            traditions: vec![SpellTradition::Divine],
        },
    ];
    let index = ProgressionIndex::new().unwrap();
    let result = progression(&source, &index, &SourceReferenceIndex::default()).unwrap();
    assert_eq!(result.requirements.len(), tests.len());
    assert!(result.record_targets().is_empty());
    for (clause, expected) in result.requirements.iter().zip(tests) {
        assert!(matches!(
            &clause.expression,
            EntryCondition::Test(EntryTest::Casting{
                requirement: CastingRequirement::Qualified { criterion, .. }, ..
            }) if criterion == &expected
        ));
    }
}

#[test]
fn repertoire_membership_links_only_the_named_spell_and_respects_exclusion() {
    let owner = class_feat("sorcerer", &["  dispel magic in your spell repertoire."]);
    let target = spell("DispelMagicTest1", "Dispel Magic", json!({}));
    let action = record(
        "actionspf2e",
        json!({"_id":"DispelMagicAct01","name":"Dispel Magic","type":"action","system":{}}),
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&target, "spells/dispel.json");
    index.insert(&action, "actions/dispel.json");
    let resolver = SourceReferenceIndex::default();
    let result = progression(&owner, &index, &resolver).unwrap();
    let expression = &result.requirements[0].expression;
    assert!(matches!(
        expression,
        EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell {
                access: Some(NamedSpellAccess::InRepertoire),
                ..
            },
            ..
        })
    ));
    assert_eq!(
        expression.linked_record(),
        Some((target.key(), Some(TextRange { start: 2, end: 14 }))),
    );

    index.exclude_name("spells-srd", "Dispel Magic");
    let without = progression(&owner, &index, &resolver).unwrap();
    assert!(matches!(
        without.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    assert!(without.record_targets().is_empty());
}

#[test]
fn named_devotion_grant_does_not_change_bare_spell_or_reviewed_mapping() {
    let source = class_feat(
        "champion",
        &["devotion spell (lay on hands)", "lay on hands"],
    );
    let spell = spell(
        "LayOnHandsTest01",
        "Lay on Hands",
        json!({"traits":{"value":["focus"]}}),
    );
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&spell, "fixture.json");
    let result = progression(&source, &index, &resolver).unwrap();
    let expected = [
        Some(NamedSpellAccess::Granted {
            grant: SpellGrant::Devotion,
        }),
        None,
    ];
    assert_eq!(result.requirements.len(), expected.len());
    for (clause, access) in result.requirements.iter().zip(expected) {
        assert!(matches!(
            &clause.expression,
            EntryCondition::Test(EntryTest::Casting{
                requirement: CastingRequirement::NamedSpell { access: actual, .. }, ..
            }) if *actual == access
        ));
        assert_eq!(clause.expression.linked_record().unwrap().0, spell.key());
    }

    static RESERVED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "devotion spell (lay on hands)".into(),
            "feats-srd:MissingMapping01".parse().unwrap(),
        )])
    });
    index.mappings = &RESERVED;
    let reserved = progression(&source, &index, &resolver).unwrap();
    assert!(matches!(
        reserved.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    assert_eq!(reserved.record_targets().len(), 1);
}

#[test]
fn a_normalized_spell_name_without_a_written_span_cannot_link_a_feat() {
    let owner = class_feat("champion", &["lay on  hands"]);
    let namesake = feat("feats-srd", "LayHandsFeat0001", "Lay on Hands", &[]);
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&namesake, "namesake.json");
    let result = progression(&owner, &index, &SourceReferenceIndex::default()).unwrap();
    assert!(matches!(
        result.requirements[0].expression,
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    assert!(result.record_targets().is_empty());
}

fn kijimuna_routes(result: &ProgressionRecord) -> &[EntryCondition] {
    let EntryCondition::Any(routes) = &result.requirements[0].expression else {
        panic!("expected the heritage and innate spell alternatives");
    };
    assert_eq!(routes.len(), 2);
    let EntryCondition::Test(EntryTest::Casting {
        requirement: CastingRequirement::Qualified { criterion, .. },
        ..
    }) = &routes[1]
    else {
        panic!("expected an innate spell route");
    };
    assert_eq!(
        *criterion,
        CastingCriterion::InnateSpell {
            traditions: vec![SpellTradition::Primal],
            origin: Some(InnateSpellOrigin {
                ancestry: TraitKey::new("gnome").unwrap(),
                heritage_allowed: true,
            }),
        }
    );
    routes
}

#[test]
fn a_missing_heritage_keeps_its_authored_alternative_and_the_typed_spell_route() {
    let text =
        "kijimuna gnome heritage or at least one primal innate spell from a gnome heritage or feat";
    let feat = feat("feats-srd", "KijimunaFixture1", "Kijimuna fixture", &[text]);
    let mut index = ProgressionIndex::new().unwrap();
    let resolver = SourceReferenceIndex::default();
    let pass = |index: &ProgressionIndex| progression(&feat, index, &resolver).unwrap();
    let without = pass(&index);
    let gnome = record(
        "heritages",
        json!({
            "_id":"KijimunaGnome001","type":"heritage","name":"Kijimuna Gnome", "system":{}
        }),
    );
    index.insert(&gnome, "fixture.json");
    let with = pass(&index);
    let absent = kijimuna_routes(&without);
    let admitted = kijimuna_routes(&with);
    assert_eq!(absent[1], admitted[1]);
    assert!(matches!(
        absent[0],
        EntryCondition::Test(EntryTest::Unresolved { .. })
    ));
    assert_eq!(with.record_targets()[0].target_key, gnome.key());
    assert_eq!(
        with.record_targets()[0].leaf_path,
        "/requirements/0/expression/children/0"
    );
}

#[test]
fn reviewed_alternative_keeps_the_independent_casting_route() {
    static REVIEWED: LazyLock<BTreeMap<String, RecordKey>> = LazyLock::new(|| {
        BTreeMap::from([(
            "kijimuna gnome heritage".into(),
            "heritages:ReviewedGnome001".parse().unwrap(),
        )])
    });
    let owner = feat(
        "feats-srd",
        "KijimunaFixture2",
        "Kijimuna fixture",
        &[
            "kijimuna gnome heritage or at least one primal innate spell from a gnome heritage or feat",
        ],
    );
    let namesake = record(
        "heritages",
        json!({
            "_id":"KijimunaGnome001","type":"heritage","name":"Kijimuna Gnome","system":{}
        }),
    );
    let mapped = record(
        "heritages",
        json!({
            "_id":"ReviewedGnome001","type":"heritage","name":"Kijimuna Gnome Heritage","system":{}
        }),
    );
    let resolver = SourceReferenceIndex::default();
    let mut index = ProgressionIndex::new().unwrap();
    index.mappings = &REVIEWED;
    index.insert(&namesake, "namesake.json");
    let without = progression(&owner, &index, &resolver).unwrap();
    assert!(without.record_targets().is_empty());
    index.insert(&mapped, "reviewed.json");
    let with = progression(&owner, &index, &resolver).unwrap();
    let absent = kijimuna_routes(&without);
    let admitted = kijimuna_routes(&with);
    assert!(matches!(
        admitted[0],
        EntryCondition::Test(EntryTest::Record {
            evidence: PrerequisiteEvidence::ReviewedMapping,
            ..
        })
    ));
    assert_eq!(admitted[1], absent[1]);
    assert_eq!(with.record_targets()[0].target_key, mapped.key());
}

#[test]
fn named_casting_keeps_the_operand_independent_of_its_source_spelling() {
    let expression = json!({
        "kind":"casting",
        "requirement":{"kind":"named_spell", "record_key":"spells-srd:FireballSpell001", "qualification":null},
        "evidence":{"kind":"named_spell","name":"Fireball","label":null,
            "operand_range":{"start":0,"end":24}, "text_range":{"start":16,"end":24}},
    });
    let leaf: EntryTest = serde_json::from_value(expression.clone()).unwrap();
    assert_eq!(serde_json::to_value(leaf).unwrap(), expression);
}

#[test]
#[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
fn pinned_qualified_casting_uses_the_written_grants_and_separate_casting_facts() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let read = |path: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap()
    };
    let prose = |path: &str| {
        read(path)["system"]["description"]["value"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    for (path, authored) in [
        (
            "class-features/elemental-magic.json",
            "Your actual magical tradition is unchanged",
        ),
        (
            "feats/archetype/blessed-one/blessed-one-dedication.json",
            "Item.Lay on Hands] devotion spell",
        ),
        (
            "feats/archetype/dragon-disciple/wings-of-the-dragon.json",
            "Item.Dragon Wings] sorcerer bloodline spell",
        ),
        (
            "feats/archetype/dragon-disciple/breath-of-the-dragon-dragon-disciple.json",
            "Item.Dragon Breath] sorcerer bloodline spell",
        ),
        ("class-features/storm-order.json", "Item.Tempest Surge]"),
        (
            "feats/class/ranger/level-4/advanced-warden.json",
            "Item.Animal Feature]",
        ),
        (
            "heritages/centaur/budding-speaker-centaur.json",
            "cast this spell as an innate spell",
        ),
        (
            "feats/archetype/lich/drain-soul-cage.json",
            "any spell in your spellbook",
        ),
        (
            "class-features/magus/magus-spellcasting.json",
            "you can prepare one 1st-rank spell and five cantrips",
        ),
        (
            "class-features/wizard-spellcasting.json",
            "you can prepare up to two 1st-rank spells and five cantrips",
        ),
        (
            "class-features/sorcerer-spellcasting.json",
            "you learn them via the spell repertoire class feature",
        ),
        (
            "feats/class/cleric/level-1/domain-initiate.json",
            "You gain an initial domain spell for that domain",
        ),
        (
            "class-features/revelation-spells.json",
            "an initial revelation spell determined by your mystery",
        ),
        (
            "class-features/wizard/school-of-rooted-wisdom.json",
            "you gain the below curriculum and school spells",
        ),
        (
            "feats/ancestry/elf/level-1/otherworldly-magic.json",
            "cast this cantrip as an arcane innate spell",
        ),
    ] {
        assert!(prose(path).contains(authored), "{path}");
    }
    let anthem = read("spells/focus/courageous-anthem.json");
    let traits = anthem["system"]["traits"]["value"].as_array().unwrap();
    assert!(traits.contains(&json!("cantrip")) && traits.contains(&json!("composition")));
    assert!(!traits.contains(&json!("focus")));
    let dragon_breath = read("spells/focus/dragon-breath.json");
    assert_eq!(dragon_breath["system"]["traits"]["traditions"], json!([]));
    let atone = read("spells/rituals/atone.json");
    assert_eq!(atone["system"]["level"]["value"], 4);
    assert_eq!(
        atone["system"]["ritual"]["primary"]["check"],
        "Nature or Religion (expert)"
    );
    let rituals = read("journals/gm-screen.json");
    let rules = rituals["pages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|page| page["text"]["content"].as_str())
        .find(|text| text.contains("When you take charge of a ritual"))
        .unwrap();
    assert!(
        rules.contains("You must know the ritual, and the ritual's spell rank can be no higher")
    );
    assert!(rules.contains(
        "the required proficiency rank in the skill used for the ritual's primary check"
    ));
}
