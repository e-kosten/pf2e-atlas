use super::*;
use crate::progression::qualification_audit::audit_reader;
use atlas_record::progression::class_sources::CLASSES;

fn record(value: &str) -> RecordKey {
    RecordKey::parse(value).unwrap()
}
fn feat(id: &str) -> RecordKey {
    record(&format!("feats-srd:{id}"))
}
fn choice(link: ProgressionLinkView) -> String {
    let ProgressionSubject::Choice { key } = link.subject else {
        panic!("not a scheduled choice")
    };
    key
}
fn visit(
    reader: &ChoiceProjection<'_>,
    slug: &str,
    kind: ClassScheduleKind,
    level: u8,
) -> Selection {
    let source = CLASSES.iter().find(|c| c.slug == slug).unwrap();
    let owner = record(&format!("classes:{}", source.id));
    let key = schedule(reader, &owner)
        .unwrap()
        .into_values()
        .flatten()
        .map(choice)
        .find(|key| {
            let slot: Slot = serde_json::from_str(key.strip_prefix(KEY).unwrap()).unwrap();
            slot.kind == kind && slot.level == level
        })
        .unwrap();
    Selection::load(reader, &key).unwrap()
}
fn positive_options(
    reader: &ChoiceProjection<'_>,
    slot: &Selection,
    browse: &Browse,
    state: &State,
    mut page: ProgressionAccessPageView,
) -> (Keys, bool) {
    let mut seen = Keys::new();
    let mut expected = Keys::new();
    let mut offset = 0;
    let mut later = false;
    loop {
        for entry in page.entries {
            let key = record(&entry.navigation.record_key);
            assert!(seen.insert(key.clone()), "duplicate at {offset}: {key}");
            if entry.option_count.is_some_and(|n| n > 0) {
                later |= offset > 0;
                expected.insert(key);
            }
        }
        let Some(next) = page.next_offset else { break };
        assert!(next > offset);
        assert_eq!(next, seen.len());
        offset = next;
        page = slot.page(reader, browse, state, offset, true).unwrap();
    }
    assert_eq!(seen, state.keys);
    (expected, later)
}

#[test]
fn same_level_picks_have_distinct_subjects_and_bounded_filters() {
    let class = record("classes:LO9STvskJemPkiAI");
    let slot = |kind, pos| choice(scheduled_link(&class, kind, 3, pos).unwrap().unwrap());
    let first = slot(GeneralFeat, 0);
    let second = slot(GeneralFeat, 1);
    let skill = slot(SkillFeat, 0);
    assert_ne!(first, second);
    assert_ne!(first, skill);
    assert!(scheduled_link(&class, SkillFeat, 0, 0).unwrap().is_none());
    let filter = Browse {
        positive: true,
        ..Default::default()
    };
    let scope = filter.scope(&first).unwrap().unwrap();
    assert!(Browse::parse(&first, Some(&scope)).unwrap().positive);
    for key in [&second, &skill] {
        assert!(Browse::parse(key, Some(&scope)).is_err());
    }
    assert!(Browse::parse(&first, Some(&format!("{scope} "))).is_err());
    assert!(scheduled_link(&class, SkillFeat, 21, 0).unwrap().is_none());

    // Keep a valid serialized binding on both sides of the byte limit.
    let mut long = Browse {
        level: Some(String::new()),
        ..Default::default()
    };
    let available = MAX_BYTES - long.scope(&first).unwrap().unwrap().len();
    long.level = Some("x".repeat(available));
    let exact = long.scope(&first).unwrap().unwrap();
    assert_eq!(
        Browse::parse(&first, Some(&exact)).unwrap().level,
        long.level
    );
    long.level = Some("x".repeat(available + 1));
    assert!(long.scope(&first).is_err());
    let oversized = format!(
        "{EDITS}{}",
        serde_json::to_string(&(&first, &long)).unwrap()
    );
    assert!(Browse::parse(&first, Some(&oversized)).is_err());
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_feat_slots() {
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let mut reader = ChoiceProjection::new(&retrieval).unwrap();
    let mut subjects = BTreeSet::new();
    let mut totals = [0; 3];
    for class in CLASSES {
        let owner = record(&format!("classes:{}", class.id));
        let advancement = reader.class_schedule(&owner).unwrap().unwrap();
        for link in schedule(&reader, &owner).unwrap().into_values().flatten() {
            let key = choice(link);
            let slot: Slot = serde_json::from_str(key.strip_prefix(KEY).unwrap()).unwrap();
            assert_eq!(slot.class, owner);
            let (index, field) = match slot.kind {
                GeneralFeat => (0, &advancement.general_levels),
                SkillFeat => (1, &advancement.skill_levels),
                ClassFeat => (2, &advancement.feat_levels),
                _ => panic!(),
            };
            assert_eq!(field.value.as_ref().unwrap()[slot.position], slot.level);
            totals[index] += 1;
            assert!(subjects.insert(key));
        }
    }
    assert_eq!(totals, [145, 312, 307]);
    let general = visit(&reader, "rogue", GeneralFeat, 3);
    let normal = Browse::default();
    let all = general.choices(&reader, &normal).unwrap();
    assert_eq!(general.pools.pools[&PoolKey::General].members.len(), 273);
    assert_eq!(all.keys.len(), 184);
    let battle = feat("wYerMk6F1RZb0Fwt");
    assert!(all.keys.contains(&battle));
    assert!(all.keys.contains(&feat("tnzZvaJ97t0N9g6y")));
    let first = general.page(&reader, &normal, &all, 0, true).unwrap();
    let (expected, later) = positive_options(&reader, &general, &normal, &all, first);
    assert!(later && expected.len() < all.keys.len());
    let positive = Browse {
        positive: true,
        ..Default::default()
    };
    let filtered = general.choices(&reader, &positive).unwrap();
    assert_eq!(expected, filtered.keys);
    assert!(filtered.keys.contains(&battle));
    let page = general
        .page(&reader, &positive, &filtered, 0, true)
        .unwrap();
    let entry = &page.entries[0];
    let scope = entry.actions[0].visit_scope.as_deref().unwrap();
    let mut origins = Origins::default();
    assert!(
        origins
            .resolve(&mut reader, &record(&entry.navigation.record_key), scope)
            .unwrap()
            .is_some()
    );
    assert!(
        origins
            .resolve(&mut reader, &feat("bCWieNDC1CD35tin"), scope)
            .is_err()
    );
    let skill = visit(&reader, "rogue", SkillFeat, 3);
    assert_eq!(skill.pools.pools[&PoolKey::Skill].members.len(), 349);
    let choices = skill.choices(&reader, &normal).unwrap();
    assert_eq!(choices.keys.len(), 157);
    assert!(choices.keys.contains(&battle));
    let class = visit(&reader, "rogue", ClassFeat, 2);
    assert!(!class.domains[&PoolKey::Dedication].contains(&feat("bCWieNDC1CD35tin")));
    assert!(class.domains[&PoolKey::Dedication].contains(&feat("MJg24e9fJd7OASvF")));
    let links = required(&reader, &record("classfeatures:ONKUKCdsbGwhVoUb")).unwrap();
    assert_eq!(links.len(), 1);
    let required = Selection::load(&reader, &choice(links.into_iter().next().unwrap())).unwrap();
    let only = required.choices(&reader, &normal).unwrap();
    assert_eq!(only.keys.len(), 1);
    assert_eq!(only.total, 1);
    assert!(only.keys.is_subset(&class.domains[&PoolKey::Dedication]));
    let medic = PoolKey::Archetype(feat("MJg24e9fJd7OASvF"));
    let treat = feat("rfnEcjxIFqwlJwJT");
    let class4 = visit(&reader, "rogue", ClassFeat, 4);
    let skill4 = visit(&reader, "rogue", SkillFeat, 4);
    assert!(skill4.domains[&medic].contains(&treat));
    assert!(!class4.domains[&medic].contains(&treat));
    let double = feat("PwcmmJOLY8C9JHau");
    let archer = PoolKey::Archetype(feat("4QFElZoWjg1X0vsg"));
    let fighter = visit(&reader, "fighter", ClassFeat, 4);
    assert!(fighter.domains[&fighter.base].contains(&double));
    assert!(!fighter.domains[&archer].contains(&double));
    assert!(visit(&reader, "fighter", ClassFeat, 6).domains[&archer].contains(&double));
    let lessons = visit(&reader, "investigator", SkillFeat, 3);
    assert_eq!(lessons.allowed.len(), 349);
    assert!(
        lessons
            .match_skill(&feat("BocFD2KV0qgUC76x"), None)
            .is_some()
    );
    assert!(lessons.match_skill(&battle, None).is_some());
    let stylish = visit(&reader, "swashbuckler", SkillFeat, 3);
    assert!(stylish.match_skill(&battle, None).is_none());
    assert!(
        stylish
            .match_skill(
                &feat("bJ4tF95Byy7wCS65"),
                Some("classfeatures:B7RMnrHwQHlezlJT")
            )
            .is_some()
    );
    assert!(visit(&reader, "swashbuckler", SkillFeat, 4).rule.is_none());
}

// A separate oracle for the discovery projections. The digest covers the
// sorted map of all 349 record keys to their sorted, positive skill names.
// Review the pin's 252 single, 29 alternative, 12 conjunctive, 1 mixed,
// 17 group and 38 reviewed cases before changing the expected value.
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_feat_slot_membership() {
    use sha2::{Digest, Sha256};
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let reader = ChoiceProjection::focused(&retrieval, None, false).unwrap();
    let general = visit(&reader, "rogue", GeneralFeat, 3);
    let normal = Browse::default();
    let skill = visit(&reader, "rogue", SkillFeat, 3);
    let all = general.choices(&reader, &normal).unwrap();
    let ordinary = skill.choices(&reader, &normal).unwrap();
    let only = Browse {
        general_only: true,
        ..Default::default()
    };
    let reduced = general.choices(&reader, &only).unwrap();
    assert_eq!(
        reduced.keys,
        all.keys.difference(&ordinary.keys).cloned().collect()
    );
    assert_eq!(reduced.keys.len(), 27);
    assert!(skill.choices(&reader, &only).is_err());
    // Clearing an unsupported input must not silently discard a member route.
    for (pool, permitted) in [(PoolKey::General, true), (PoolKey::Skill, false)] {
        let subject = super::super::subject(&pool).unwrap();
        let ProgressionSubject::Pool { key } = &subject else {
            unreachable!()
        };
        for (operation, value) in [
            (ProgressionInputOperation::Clear, None),
            (ProgressionInputOperation::Set, Some("yes".into())),
        ] {
            let request = ProgressionSubjectRequest {
                visit_scope: None,
                artifact_generation: String::new(),
                key: key.clone(),
                read: ProgressionSubjectRead::PathContext {
                    subject: subject.clone(),
                    edit: Some(ProgressionInputEdit {
                        input: GENERAL_ONLY.into(),
                        operation,
                        value,
                    }),
                },
            };
            let response = paths::context(&retrieval, &request);
            if permitted {
                assert!(matches!(
                    response.unwrap(),
                    Some(ProgressionSubjectResult::PathContext { .. })
                ));
            } else {
                assert_eq!(
                    response.unwrap_err().into_app_error().code,
                    atlas_app_model::AppErrorCode::InvalidRequest
                );
            }
        }
    }
    let positive = Browse {
        positive: true,
        ..Default::default()
    };
    let combined = Browse {
        positive: true,
        ..only.clone()
    };
    assert_eq!(
        general.choices(&reader, &combined).unwrap().keys,
        general
            .choices(&reader, &positive)
            .unwrap()
            .keys
            .intersection(&reduced.keys)
            .cloned()
            .collect()
    );
    let lessons = visit(&reader, "investigator", SkillFeat, 7);
    let associations = &lessons.allowed;
    assert_eq!(associations.len(), 349);
    let actual = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(associations).unwrap())
    );
    assert_eq!(
        actual,
        "d52f591a4e10a7236de436199b01abbe88e258bfc9f81d54dca1033ce72093f7"
    );
    assert!(associations[&feat("tjnL4wsriZugnHLn")].is_empty());
    let two = lessons
        .skill_choice(&feat("kIXFNPFBStOKunq4"), None)
        .unwrap()
        .question();
    let view = two.view(&Answers::new(), "", 0).unwrap();
    assert_eq!(view.max_selections, Some(2));
    assert_eq!(two.values.len(), 8);
    assert!(!two.values.contains_key("Athletics"));
    for level in [3, 7, 15] {
        let tricks = visit(&reader, "swashbuckler", SkillFeat, level);
        let Some(SkillRule::Tricks { styles, .. }) = &tricks.rule else {
            panic!("missing restrictions");
        };
        assert_eq!(styles.len(), 6);
        for style in styles {
            let input = style.key.to_string();
            let options = tricks
                .skill_choice(&feat("P6icK2DbRoZ3H6kc"), Some(&input))
                .unwrap()
                .question();
            assert_eq!(
                options.values.keys().cloned().collect::<BTreeSet<_>>(),
                BTreeSet::from(["Acrobatics".into(), style.skill.clone()])
            );
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_feat_slot_offers() {
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let reader = ChoiceProjection::focused(&retrieval, None, false).unwrap();
    let class = visit(&reader, "kineticist", ClassFeat, 2);
    let own = feat("CbfszeYw3cf99kdv");
    assert!(!class.domains[&PoolKey::Dedication].contains(&own));
    assert!(!class.domains.contains_key(&PoolKey::Archetype(own)));
    for (slug, dedication) in [
        ("wizard", "CrS0iDwHmjKqvKti"),
        ("wizard", "tx9pkrpmtqe4FnvS"),
        ("sorcerer", "Zyb3RMGyhsKfTjEG"),
    ] {
        let offered = visit(&reader, slug, ClassFeat, 2);
        assert!(offered.domains[&PoolKey::Dedication].contains(&feat(dedication)));
        assert!(!offered.conditions[&feat(dedication)].is_empty());
        assert!(!offered.domains[&PoolKey::Dedication].contains(&feat("qgn9YpmmmnB17mzD")));
    }
    let skill = visit(&reader, "rogue", SkillFeat, 8);
    let mortal = feat("mEk2POFNU1Q0TQg2");
    assert!(skill.domains[&PoolKey::Skill].contains(&mortal));
    assert!(skill.domains[&PoolKey::Archetype(feat("dMzUm4TJ7KeX2DLR"))].contains(&mortal));
    assert!(
        skill.domains[&PoolKey::Archetype(feat("1hyC4aiLMBSwM9Z1"))]
            .contains(&feat("K2R1xGTgBnSCDMUl"))
    );
    assert!(
        skill.pools.pools[&PoolKey::Skill]
            .members
            .contains(&feat("HWEtnPFdlQ6iumAd"))
    );
    assert!(
        !skill
            .domains
            .values()
            .any(|members| members.contains(&feat("HWEtnPFdlQ6iumAd")))
    );
    let high = visit(&reader, "rogue", SkillFeat, 20);
    let class = visit(&reader, "rogue", ClassFeat, 20);
    let provider = PoolKey::Archetype(feat("ZhToff996PnTESwb"));
    for (id, level) in [("IxgBnW2L8MpJBUG2", 14), ("mbmjj0LKVuI4Zl81", 18)] {
        assert!(high.domains[&provider].contains(&feat(id)));
        assert!(!class.domains[&provider].contains(&feat(id)));
        assert!(high.pools.pools[&provider].offers.iter().any(|offer| {
            offer.witnesses.get(&feat(id)).is_some_and(|witnesses| {
                witnesses.iter().any(|a| a.fact.mechanism.level() == level)
            })
        }));
    }
    assert!(
        !class
            .domains
            .contains_key(&PoolKey::Archetype(feat("3urmaBBJ1obyU90b")))
    );
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_feat_slot_filter_pages() {
    let retrieval = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let owner = record("classes:LO9STvskJemPkiAI");
    for pass in ["cold", "warm"] {
        let reader = ChoiceProjection::new(&retrieval).unwrap();
        retrieval.reset_read_metrics();
        let start = std::time::Instant::now();
        let links = schedule(&reader, &owner).unwrap();
        let metrics = retrieval.read_metrics();
        eprintln!("{pass} Rogue schedule {:?} {metrics:?}", start.elapsed());
        assert!(metrics.sql_statements < 20);
        assert!(links.values().flatten().all(|link| link.step.is_none()));
        for (kind, level, group) in [
            (GeneralFeat, 3, None),
            (ClassFeat, 20, None),
            (ClassFeat, 20, Some("dedications")),
            (SkillFeat, 20, None),
        ] {
            retrieval.reset_read_metrics();
            let start = std::time::Instant::now();
            let slot = visit(&reader, "rogue", kind, level);
            let mut browse = Browse::default();
            if let Some(group) = group {
                browse
                    .answers
                    .insert(GROUP.into(), BTreeSet::from([group.into()]));
            }
            let state = slot.choices(&reader, &browse).unwrap();
            let first = slot.page(&reader, &browse, &state, 0, true).unwrap();
            eprintln!(
                "{pass} {:?} {} first page {:?} {:?}",
                state.pool,
                state.keys.len(),
                start.elapsed(),
                retrieval.read_metrics()
            );
            let (expected, _) = positive_options(&reader, &slot, &browse, &state, first);
            browse.positive = true;
            retrieval.reset_read_metrics();
            let start = std::time::Instant::now();
            let filtered = slot.choices(&reader, &browse).unwrap();
            let metrics = retrieval.read_metrics();
            eprintln!(
                "{pass} {:?} {} positive {:?} {metrics:?}",
                filtered.pool,
                filtered.keys.len(),
                start.elapsed()
            );
            assert_eq!(filtered.keys, expected);
            assert!(metrics.sql_statements < state.keys.len());
        }
    }
}
