use crate::test_support::open_reader;
use std::collections::BTreeMap;

/// Compare the paged reader to one ordered scan. Group the rows here without
/// the reader's neighbor CTE so an early LIMIT or lost witness is observable.
#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn reverse_pages_resolve_every_witness_in_provider_order() {
    let path = std::env::var("ATLAS_AUDIT_INDEX").unwrap();
    let reader = open_reader(path).unwrap();
    let db = reader.native().unwrap();
    let mut inventory = BTreeMap::<String, Vec<_>>::new();
    let mut scan=db.prepare(
        "SELECT o.target_subject,r.key,o.ordinal,o.timing,o.earliest_level,
                min(o.selection='open' AND o.rank IS NOT NULL) OVER (PARTITION BY o.target_subject,r.key) AS broad
           FROM progression_outcomes o
           JOIN records r ON r.record_id=o.owner_record_id
           LEFT JOIN progression_edges a ON a.kind='award' AND a.owner_record_id=o.owner_record_id
             AND a.grant_part=o.grant_part AND a.step_index=o.step_index AND a.effect_index=o.effect_index
             AND a.member_index=o.member_index
           WHERE a.lane IS NULL OR a.lane='outcome'
           ORDER BY o.target_subject,broad,r.level IS NULL,r.level,r.name_lookup_key,r.key,o.ordinal"
    ).unwrap();
    let mut rows = scan.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        inventory.entry(row.get(0).unwrap()).or_default().push((
            row.get::<_, String>(1).unwrap(),
            row.get::<_, usize>(2).unwrap(),
            row.get::<_, String>(3).unwrap(),
            row.get::<_, Option<u8>>(4).unwrap(),
            row.get::<_, bool>(5).unwrap(),
        ));
    }
    assert!(!inventory.is_empty());
    let start = std::time::Instant::now();
    let mut page_count = 0;
    let mut witness_count = 0;
    let mut with_lookahead = 0;
    for (subject, witnesses) in &inventory {
        let providers = witnesses.chunk_by(|a, b| a.0 == b.0).collect::<Vec<_>>();
        for width in [25, 7] {
            for offset in (0..providers.len())
                .step_by(width)
                .chain([providers.len() + 1])
            {
                reader.reset_read_metrics();
                let page = reader
                    .read_outcome_paths(None, Some(subject), offset, width)
                    .unwrap();
                let metrics = reader.read_metrics();
                assert_eq!(metrics.source_body_decodes, 0);
                assert!(metrics.sql_statements <= 3, "{metrics:?}");
                let expected = providers
                    .iter()
                    .skip(offset)
                    .take(width)
                    .flat_map(|g| g.iter())
                    .cloned()
                    .collect::<Vec<_>>();
                assert_eq!(page.has_more, offset + width < providers.len());
                let actual = page
                    .entries
                    .iter()
                    .map(|row| {
                        assert_eq!(&row.subject, subject);
                        (
                            row.record.to_string(),
                            row.ordinal,
                            serde_json::to_value(row.timing.trigger)
                                .unwrap()
                                .as_str()
                                .unwrap()
                                .to_owned(),
                            row.timing.earliest_level,
                            row.broad_only,
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected, "{subject} at {offset}, width {width}");
                if width == 25 && !expected.is_empty() {
                    page_count += 1;
                    witness_count += expected.len();
                    with_lookahead +=
                        expected.len() + providers.get(offset + width).map_or(0, |v| v.len());
                }
            }
        }
    }
    eprintln!(
        "{} subjects, {page_count} pages of 25, {witness_count} visible witnesses, {with_lookahead} with lookahead. Both widths and empty pages took {:?}",
        inventory.len(),
        start.elapsed()
    );
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn mixed_options_and_schedules_share_their_stored_decision() {
    use atlas_domain::{ActivationCondition, Effect, GuardTest};
    use atlas_record::progression::awards::GrantPart;
    let reader = open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    let db = reader.native().unwrap();
    let grants = |key| {
        db.prepare(
            "SELECT p.grant_json FROM records r JOIN record_progression p USING(record_id)
                    WHERE r.key=? AND p.part>0 ORDER BY p.part",
        )
        .unwrap()
        .query_map([key], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|s| {
            let part = serde_json::from_str::<GrantPart>(&s.unwrap()).unwrap();
            assert!(part.valid());
            part
        })
        .collect::<Vec<_>>()
    };
    let threshold = grants("classfeatures:vEiENk0IzuzRQesp");
    let gate = &threshold[0].grant;
    let kinetic = gate
        .prompts
        .iter()
        .find(|p| matches!(p.domain, atlas_domain::Domain::KineticElement))
        .unwrap();
    assert!(kinetic.availability.is_some());
    assert_eq!(kinetic.availability, gate.steps[0].condition);
    let background = grants("backgrounds:0tVUXurNRQEyXKfs");
    assert_eq!(background.len(), 2); // Independent Lore stays separate.
    let mixed = &background[0].grant.steps;
    assert_eq!(mixed.len(), 2);
    for (index, step) in mixed.iter().enumerate() {
        let Some(ActivationCondition::Test(GuardTest::Choice {
            producer, option, ..
        })) = &step.condition
        else {
            panic!("missing shared option");
        };
        let [Effect::Proficiency(skill), Effect::Receive(receipt)] = step.effects.as_slice() else {
            panic!("a skill and its feat must be awarded together");
        };
        assert_eq!(*option, index);
        assert_eq!(skill.producer.zip(skill.option), Some((*producer, *option)));
        let rank = background[0].grant.rank(step, skill).unwrap();
        assert!(rank.activation.is_none());
        assert!(receipt.declaration.is_some());
        let award = background[0]
            .award(atlas_domain::EffectAddress(0, index, 1))
            .unwrap();
        assert_eq!(&award.receipt, receipt.as_ref());
        assert_eq!(award.condition, step.condition);
        assert_eq!(award.timing, step.timing);
        assert!(award.proof.declaration.is_some());
    }
    let mut tome = grants("classfeatures:oADE2kM43wpF7MT5");
    let pair = tome.iter_mut().find(|g| g.grant.steps.len() == 8).unwrap();
    pair.grant.choice.as_mut().unwrap().options[0].picks = 1;
    assert!(!pair.valid(), "second pick requires a two-slot choice");
    let familiar = grants("classfeatures:yksPhweBZYVCsE1A");
    let formula = familiar
        .iter()
        .filter(|g| g.grant.key == "/system/rules/0")
        .collect::<Vec<_>>();
    assert_eq!(formula.len(), 1);
    assert_eq!(formula[0].grant.steps.len(), 4);
    let bard = grants("feats-srd:NSyzjkDdQU2A75mX");
    assert_eq!(bard.len(), 1); // The learning rule belongs to this schedule.
    assert!(
        matches!(&bard[0].grant.steps[0].effects[0], atlas_domain::Effect::Advancement(effect)
        if matches!(effect.as_ref(), atlas_domain::Advancement::Spell(spell)
            if matches!(spell.effect, atlas_domain::SpellAdvancementEffect::RankAdditions { study:atlas_domain::RankStudy::Repertoire{..},.. })))
    );
    assert_eq!(
        bard[0]
            .grant
            .steps
            .iter()
            .map(|s| s.effects.len())
            .collect::<Vec<_>>(),
        [2, 2, 1]
    );
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn spell_lists_share_one_subject_per_tradition_and_replay_the_same_guards() {
    use atlas_domain::{
        Capability, CapabilityGuard, ClassTraditionSource, Condition, Effect, GuardTest,
        SpellTradition::*,
    };
    use atlas_record::progression::capability_key;
    let reader = open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    let mut features = std::collections::BTreeSet::new();
    for (tradition, fixed) in [(Arcane, 2), (Divine, 3), (Occult, 3), (Primal, 1)] {
        let list = Capability::SpellList { tradition };
        let subject = capability_key(list.clone()).unwrap();
        assert_ne!(
            subject,
            capability_key(Capability::Spellcasting { tradition }).unwrap()
        );
        let reverse = reader
            .read_outcome_paths(None, Some(&subject), 0, 25)
            .unwrap();
        assert!(!reverse.has_more);
        assert_eq!(reverse.entries.len(), fixed + 3);
        let mut conditional = vec![];
        for path in reverse.entries {
            features.insert(path.record.clone());
            assert_eq!(path.timing.earliest_level, Some(1));
            assert!(path.picks.is_none());
            let Effect::Advancement(change) = &path.outcome else {
                panic!("list was a receipt")
            };
            assert_eq!(change.target(), list);
            if let Some(condition) = &path.condition {
                let Condition::Test(GuardTest::Capability {
                    test:
                        CapabilityGuard::ClassTradition {
                            source,
                            tradition: required,
                        },
                }) = condition
                else {
                    panic!("unexpected list condition")
                };
                assert_eq!(*required, tradition);
                let provider = match source {
                    ClassTraditionSource::Bloodline => "classfeatures:gmnx7e1g08bppbqt",
                    ClassTraditionSource::Eidolon => "classfeatures:gWcN75VNpSZ4FqNb",
                    ClassTraditionSource::Patron => "classfeatures:zT6QiTMxxj8JYoN9",
                };
                assert_eq!(path.record.to_string(), provider);
                conditional.push(*source);
            }
            let forward = reader
                .read_outcome_paths(Some(&path.record), None, 0, 25)
                .unwrap();
            let matches = forward
                .entries
                .iter()
                .filter(|other| other.subject == subject)
                .collect::<Vec<_>>();
            let [route] = matches.as_slice() else {
                panic!("missing or duplicate list for {}", path.record)
            };
            assert_eq!(route.condition, path.condition);
            assert_eq!(route.outcome, path.outcome);
            assert_eq!(route.timing, path.timing);
        }
        assert_eq!(conditional.len(), 3);
        use ClassTraditionSource::*;
        for choice in [Bloodline, Patron, Eidolon] {
            assert!(conditional.contains(&choice));
        }
    }
    assert_eq!(features.len(), 12);
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn contributed_decisions_are_atomic_in_every_direction() {
    let reader = open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    let key = |s: &str| atlas_domain::RecordKey::parse(s).unwrap();
    let psi = key("feats-srd:HkbP5zbN2meRiP7w");
    let dream = key("classfeatures:8dAm3ULUqaK4N5a7");
    let imaginary = key("spells-srd:sUr5KCpeE6AXfvPp");
    let adept = key("classfeatures:Obm4ItMIIr0whYeO");
    let second = key("classfeatures:ZEUxZ4Ta1kDPHiq5");
    let regalia = key("classfeatures:DhdLzrcMvB93Rjmt");
    for (owner, n, groups, pick) in [
        (&psi, 18, 6, true),
        (&key("feats-srd:KgD26HpSrKyciB8f"), 18, 6, true),
        (&key("feats-srd:OW3W2vMARiojda7e"), 12, 6, true),
        (&adept, 11, 11, true),
        (&second, 11, 11, false),
    ] {
        let mut contributed = None;
        let mut seen = std::collections::BTreeSet::new();
        for offset in 0.. {
            let page = reader
                .read_outcome_paths(Some(owner), None, offset, 1)
                .unwrap();
            let more = page.has_more;
            // The two focus rules share a display unit outside the cantrip decision.
            if page.grants.is_empty() {
                assert_eq!((owner, offset), (&psi, 1));
                assert!(!more);
                use atlas_domain::{
                    Advancement, Effect, SpellAdvancementEffect, SpellChange, SpellTrigger,
                };
                let triggers = page
                    .entries
                    .iter()
                    .map(|entry| {
                        let Effect::Advancement(a) = &entry.outcome else {
                            panic!("expected focus benefit")
                        };
                        let Advancement::Spell(s) = a.as_ref() else {
                            panic!("expected spell")
                        };
                        let SpellAdvancementEffect::Contribution { rule } = s.effect else {
                            panic!("expected rule")
                        };
                        assert_eq!(rule.operation.change(), SpellChange::FocusPool);
                        rule.trigger
                    })
                    .collect::<Vec<_>>();
                assert_eq!(triggers, [SpellTrigger::FirstFocus, SpellTrigger::Recovery]);
                break;
            }
            assert_eq!(page.grants.len(), 1, "{owner}, offset {offset}");
            assert!(
                seen.insert(*page.grants.keys().next().unwrap()),
                "{owner} repeated grant"
            );
            if page.grants.values().any(|g| !g.contributions().is_empty()) {
                assert!(
                    contributed.replace(page).is_none(),
                    "{owner} split decision"
                );
            }
            if !more {
                break;
            }
        }
        let page = contributed.unwrap_or_else(|| panic!("missing contributed decision on {owner}"));
        assert_eq!(page.entries.len(), n);
        assert_eq!(page.grants.len(), 1);
        let body = page.grants.values().next().unwrap();
        assert_eq!(body.contributions().len(), groups);
        assert_eq!(
            body.choice.as_ref().map(|choice| choice.options[0].picks),
            pick.then_some(1)
        );
        for member in &page.entries {
            let incoming = reader
                .read_outcome_paths(None, Some(&member.subject), 0, 12)
                .unwrap();
            let reverse = incoming
                .entries
                .iter()
                .find(|p| p.record == *owner && p.ordinal == member.ordinal)
                .unwrap();
            assert_eq!(member.condition, reverse.condition);
            assert_eq!(member.outcome, reverse.outcome);
        }
    }
    let (focused, more) = reader
        .contributed_outcomes(
            &dream,
            Some((
                &psi,
                "/system/rules/1/choices",
                atlas_domain::query::ContributionRole::Offers,
                &imaginary,
            )),
            0,
            1,
        )
        .unwrap();
    assert!(!more);
    assert_eq!(focused.len(), 3);
    assert_eq!(focused.iter().filter(|p| p.condition.is_some()).count(), 2);
    assert!(
        focused
            .iter()
            .any(|p| p.subject == imaginary.to_string() && p.condition.is_none())
    );
    assert!(
        reader
            .contributed_outcomes(
                &regalia,
                Some((
                    &psi,
                    "/system/rules/1/choices",
                    atlas_domain::query::ContributionRole::Offers,
                    &imaginary
                )),
                0,
                1
            )
            .unwrap()
            .0
            .is_empty()
    );
    let mut providers = std::collections::BTreeSet::new();
    for offset in 0..4 {
        let page = reader
            .read_outcome_paths(Some(&regalia), None, offset, 1)
            .unwrap();
        assert_eq!(page.contributions.len(), 1);
        providers.insert(page.contributions[0].record.clone());
    }
    assert_eq!(
        providers,
        [
            adept,
            second,
            key("feats-srd:mrM07U3MyElcLEx4"),
            key("feats-srd:yRRM1dsY6jakEMaC")
        ]
        .into()
    );
    assert!(
        reader
            .read_outcome_paths(Some(&regalia), None, 4, 1)
            .unwrap()
            .contributions
            .is_empty()
    );
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn archetype_spell_benefit_facet_uses_the_declared_destination() {
    let reader = open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    for (provider, operation, expected) in [
        ("feats-srd:oQ6EZRFXbHWCx08C", "spellbook_cantrips", 1),
        ("feats-srd:dIH771mt4PcVTyAs", "repertoire_cantrips", 1),
        (
            "familiar-abilities:rs4Awf4k1e0Mj797",
            "repertoire_cantrips",
            1,
        ),
        ("feats-srd:Pat4H0VbmApblZxc", "innate_cantrip", 1),
        ("feats-srd:R8yrfP6GDYT7gb0z", "spellbook_cantrips", 4),
    ] {
        let count: usize = reader
            .native()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM progression_outcomes o
             JOIN records r ON r.record_id=o.owner_record_id
             WHERE r.key=?1 AND o.operation=?2",
                [provider, operation],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, expected, "{provider}: {operation}");
    }
    let mut roles = reader
        .native()
        .unwrap()
        .prepare(
            "SELECT DISTINCT o.spell_benefit FROM progression_outcomes o
         JOIN records r ON r.record_id=o.owner_record_id
         WHERE r.key=?1 AND o.spell_benefit IS NOT NULL ORDER BY o.spell_benefit",
        )
        .unwrap();
    for (provider, expected) in [
        ("feats-srd:nU5Pow4HMzoDHa8Z", &["capacity", "familiar"][..]),
        ("feats-srd:EwXyc7vjIDpIDtc2", &["capacity", "dirge"]),
        ("feats-srd:SHUfHzElHZPXJFiP", &["book", "capacity"]),
        ("feats-srd:gc24C5CyWgqn1Lbl", &["capacity", "preparation"]),
        ("feats-srd:l64p70oQ6a3AtMq9", &["capacity", "preparation"]),
        ("feats-srd:rmmqfzs9XYR9XDok", &["capacity"]),
        ("feats-srd:cppQZwnuoXqX8mgF", &["capacity"]),
    ] {
        let actual = roles
            .query_map([provider], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(actual, expected, "{provider}");
    }
    let mut limited = reader
        .native()
        .unwrap()
        .prepare(
            "SELECT DISTINCT o.spell_benefit, o.duration, o.timing FROM progression_outcomes o
         JOIN records r ON r.record_id=o.owner_record_id
         WHERE r.key=?1 AND o.spell_benefit IN ('learn_permission','preparation')
         ORDER BY o.spell_benefit",
        )
        .unwrap();
    for provider in ["feats-srd:DBWfPOYZaupwo3rz", "feats-srd:X9tKWtQrAcmn26Nv"] {
        let terms = limited
            .query_map([provider], |r| {
                Ok([r.get::<_, String>(0)?, r.get(1)?, r.get(2)?])
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            terms,
            [
                ["learn_permission", "permanent", "acquisition"],
                ["preparation", "temporary", "daily_preparations"]
            ],
            "{provider}"
        );
    }
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn improved_swift_banishment_has_only_a_one_cast_substitution() {
    let reader = open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    let outcomes = reader
        .native()
        .unwrap()
        .prepare(
            "SELECT o.target_subject,o.spell_benefit,o.timing,o.duration
         FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
         WHERE r.key='feats-srd:mCXoiMLAbGHGsZS3' AND o.spell_benefit IS NOT NULL",
        )
        .unwrap()
        .query_map([], |row| {
            Ok([
                row.get::<_, String>(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
            ])
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        outcomes,
        [[
            "spells-srd:bay4AfSu2iIozNNW",
            "substitution",
            "event",
            "temporary"
        ]]
    );
}
