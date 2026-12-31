//! Start from the pin, including providers for which no outcome was produced.
//! This screen deliberately does not call the production sentence/list readers.
use super::*;
use crate::progression::tests::{record, visit};
use atlas_domain::GuardTest;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs};

// A signal means "review this", not "this grants training". Preserve context
// such as conditions outside the sentence, prompt predicates and co-awards.
fn inventory(system: &Json) -> BTreeMap<String, Json> {
    let mut leads = BTreeMap::new();
    let text = system["description"]["value"].as_str().unwrap_or_default();
    let html = scraper::Html::parse_fragment(text);
    let visible = html.root_element().text().collect::<Vec<_>>().join(" ");
    // A Foundry link contains periods in its path. Keep its visible label
    // with the rest of the award and retain the original link as evidence.
    let visible = visible
        .replace(". ", ".\n")
        .replace("! ", "!\n")
        .replace("? ", "?\n");
    let fragments = visible
        .lines()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>();
    for (i, fragment) in fragments.iter().enumerate() {
        let clause = fragment;
        let lower = clause.to_lowercase();
        let rank = [
            "trained",
            "expert",
            "master",
            "legendary",
            "proficien",
            "increase",
            "rank",
            "training",
            "these skills",
            "another skill",
        ]
        .iter()
        .any(|s| lower.contains(s));
        let subject = lower.contains("skill")
            || lower.contains("lore")
            || STANDARD_SKILLS.iter().any(|s| clause.contains(s));
        if rank && subject || lower.contains("additional lore") {
            leads.insert(
                format!("/system/description/value#{i}"),
                json!({
                    "fragment":clause,
                    "before":i.checked_sub(1).and_then(|i|fragments.get(i)),
                    "after":fragments.get(i+1),
                    "review": review_group(&lower)
                }),
            );
        }
    }
    let prose = !leads.is_empty();
    if let Some(rules) = system["rules"].as_array() {
        for (i, rule) in rules.iter().enumerate() {
            let raw = rule.to_string().to_lowercase();
            if raw.contains("skill")
                || raw.contains("lore")
                || raw.contains("choiceset") && (prose || raw.contains("rank:"))
                || prose && raw.contains("grantitem")
            {
                leads.insert(format!("/system/rules/{i}"), rule.clone());
            }
        }
    }
    if let Some(slots) = system.get("trainedSkills") {
        leads.insert("/system/trainedSkills".into(), slots.clone());
    }
    leads
}

// These are review queues, never admission or exclusion rules.
fn review_group(s: &str) -> &'static str {
    if s.contains("additional lore") {
        "linked award"
    } else if s.contains("already") || s.contains("instead") {
        "conditional or replacement"
    } else if s.contains("become")
        || s.contains("gain")
        || s.contains("trained in")
        || s.contains("increases to")
    {
        "possible award"
    } else if s.contains("check") || s.contains("bonus") {
        "check or modifier"
    } else {
        "other rank reference"
    }
}

// Subjects are extracted from the inline condition, independently of its
// position or spelling in the main award. Verify the complete alternative.
fn inline_gaps(clause: &str, evidence: &ProficiencyEvidence) -> Vec<String> {
    let mut errors = vec![];
    let lower = clause.to_lowercase();
    if !lower.contains("already trained")
        || !lower.contains("another skill")
        || !lower.contains('(')
    {
        return errors;
    }
    for name in STANDARD_SKILLS {
        let skill = ProficiencySubject::Skill {
            name: (*name).into(),
        };
        if !lower.contains(&format!("already trained in {}", name.to_ascii_lowercase())) {
            continue;
        }
        let valid = evidence.grants.iter().any(|g| {
            let options: Vec<_> = g.rank_options().collect();
            let [original, other] = options.as_slice() else {
                return false;
            };
            let [branch] = other.effects.as_slice() else {
                return false;
            };
            let effect = branch.effect;
            let eligible = branch
                .members
                .iter()
                .map(|m| m.name.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            let Some(ActivationCondition::Test(GuardTest::PriorRank {
                subject,
                comparison: GrantComparison::AtLeast,
                rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
            })) = branch.availability
            else {
                return false;
            };
            let anchored = original
                .effects
                .iter()
                .any(|b| b.effect.subject == skill && b.effect.rank == ProficiencyRank::Trained);
            let expected: std::collections::BTreeSet<_> = STANDARD_SKILLS
                .iter()
                .copied()
                .filter(|s| s != name)
                .collect();
            anchored
                && original.picks == 0
                && subject == &skill
                && branch.members.len() == eligible.len()
                && eligible == expected
                && effect.change == atlas_domain::ProficiencyChange::GrantMinimum
                && effect.level.is_none()
                && effect.eligibility.is_none()
                && branch.activation.is_none()
                && branch.timing.trigger == atlas_domain::OutcomeTrigger::Acquisition
                && other.picks == 1
                && effect.selection == OutcomeSelection::Open
                && effect.rank == ProficiencyRank::Trained
                && effect.lifetime.supports_permanent_training()
        });
        if !valid {
            errors.push(format!(
                "missing original or guarded alternative for {name}"
            ))
        }
    }
    errors
}

#[test]
fn source_screen_keeps_siblings_and_looks_beyond_supported_grammar() {
    let mut src = json!({"description":{"value":"<p>Receive expert standing in Nature. Previously trained in Athletics? Select another skill (already trained in Athletics).</p>"},"rules":[{"path":"system.skills.nature.rank","predicate":["skill:nature:rank:1"]}]});
    let before = inventory(&src);
    assert_eq!(before.len(), 4);
    assert_eq!(
        inline_gaps(
            before["/system/description/value#2"]["fragment"]
                .as_str()
                .unwrap(),
            &ProficiencyEvidence::default()
        )
        .len(),
        1
    );
    src["rules"][0]["predicate"][0] = json!("skill:nature:rank:2");
    assert_ne!(before, inventory(&src));
}

// Check a second subject independently of the first. A matching fixed skill
// cannot stand in for the related Lore choice or either of its ranks.
fn sibling_gaps(clause: &str, evidence: &ProficiencyEvidence) -> Vec<String> {
    let clause = clause.trim_end_matches('.');
    let mut missing = vec![];
    let rows = || {
        evidence
            .grants
            .iter()
            .flat_map(|g| g.ranks().map(|(_, _, p)| p))
    };
    let mut expect = |name: &str, rank: ProficiencyRank| {
        if !rows().any(|p|matches!(&p.subject, ProficiencySubject::Lore{name:n} | ProficiencySubject::Skill{name:n} if n==name) && p.rank==rank && p.level.is_none() && p.lifetime.supports_permanent_training()) {
            missing.push(format!("expected permanent {rank:?} in {name} at acquisition"));
        }
    };
    if let Some((first, second)) = clause
        .strip_prefix("You become an expert in ")
        .and_then(|s| s.split_once(" and you also become trained in "))
        && let Some((base, other)) = second.split_once(", or an expert in ")
        && other.strip_suffix(" if you were already trained in it") == Some(base)
    {
        expect(first, ProficiencyRank::Expert);
        expect(base, ProficiencyRank::Trained);
        expect(base, ProficiencyRank::Expert);
    }
    if let Some(list) = clause.strip_prefix("You become trained in your choice of ")
        && list.ends_with(" Lore")
        && list.contains(" or ")
        && !list.contains([';', '('])
    {
        for option in list
            .replace(", or ", ", ")
            .replace(" or ", ", ")
            .split(", ")
        {
            expect(option, ProficiencyRank::Trained);
        }
    }
    missing
}

type Report = BTreeMap<String, BTreeMap<String, Json>>;

// A new expression, removed exclusion or changed resolution is reviewable
// even if both versions have the same total number of destinations.
fn changes(previous: &Report, current: &Report) -> Vec<String> {
    let mut changes = vec![];
    let fields = |report: &Report| {
        let mut fields = BTreeMap::new();
        for entries in report.values() {
            for (key, data) in entries {
                for (path, lead) in data["sources"].as_object().unwrap() {
                    fields.insert(format!("{key} {path}"), lead.clone());
                }
                fields.insert(format!("{key} resolved grants"), data["grants"].clone());
            }
        }
        fields
    };
    let mut old = fields(previous);
    for (key, actual) in fields(current) {
        match old.remove(&key) {
            None => changes.push(format!("new {key}: {actual}")),
            Some(expected) if expected != actual => {
                changes.push(format!("changed {key}: expected {expected}, got {actual}"))
            }
            _ => (),
        }
    }
    changes.extend(
        old.into_iter()
            .map(|(key, expected)| format!("lost {key}: {expected}")),
    );
    changes
}

#[test]
fn matching_primary_does_not_clear_a_missing_sibling() {
    let clause = "You become an expert in Arcana and you also become trained in Harbor Lore, or an expert in Harbor Lore if you were already trained in it.";
    let source = record(
        "feats-srd",
        json!({"_id":"MissingSibling01","type":"feat","name":"Harbor","system":{"description":{"value":clause},"actionType":{"value":"passive"},"rules":[]}}),
    );
    // New free text alone has no authority. Build the positive control
    // independently so the audit does not depend on a shipped declaration.
    let empty = proficiency_evidence(&source);
    assert!(empty.grants.is_empty());
    let mut input = SourceDecisions::default();
    let lore = ProficiencySubject::Lore {
        name: "Harbor Lore".into(),
    };
    let expert = ProficiencyRank::Expert;
    let grant = |s, rank| PendingRank::fixed("/system/description/value".into(), s, rank);
    input
        .grants
        .fixed(grant(named_skill("arcana").unwrap(), expert));
    input.grants.declare(
        "harbor".into(),
        Picks::Fixed,
        [
            grant(lore.clone(), ProficiencyRank::Trained),
            grant(lore, expert),
        ],
    );
    let mut facts = input.finish(None);
    assert_eq!(facts.grants.len(), 2);
    assert!(sibling_gaps(clause, &facts).is_empty());
    facts.grants.retain(|g| {
        g.rank_steps()
            .any(|(_, b)| matches!(b.effect.subject, ProficiencySubject::Skill { .. }))
    });
    assert_eq!(sibling_gaps(clause, &facts).len(), 2);
}

#[test]
fn changed_predicate_and_unseen_or_removed_leads_require_review() {
    let report = |predicate: &str, grants: Json| {
        Report::from([(
            "test".into(),
            BTreeMap::from([(
                "test:owner".into(),
                json!({
                    "sources": inventory(&json!({"description":{"value":"Attain legendary standing in Society."},"rules":[{"path":"system.skills.society.rank","predicate":[predicate]}]})),
                    "grants":grants
                }),
            )]),
        )])
    };
    let before = report("skill:society:rank:2", json!([]));
    assert!(
        changes(&Report::new(), &before)
            .iter()
            .any(|s| s.contains("Attain legendary"))
    );
    assert!(
        changes(&before, &Report::new())
            .iter()
            .any(|s| s.contains("lost test:owner /system/rules/0"))
    );
    assert!(changes(&before, &before).is_empty());
    for (after, field) in [
        (report("skill:society:rank:3", json!([])), "/system/rules/0"),
        (
            report("skill:society:rank:2", json!([{"key": "society"}])),
            "resolved grants",
        ),
    ] {
        let diff = changes(&before, &after);
        assert_eq!(diff.len(), 1);
        assert!(
            diff[0].starts_with(&format!("changed test:owner {field}:")),
            "{diff:?}"
        );
    }
}

// Fingerprint both the source leads and their resolutions per pack. The
// report is local and diffable, never a second shipped list of grants.
#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE"]
fn audit_proficiency_sources() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut support = ProficiencySupport::default();
    let mut index = crate::source_record::SourceReferenceIndex::default();
    // Actions can supply verified subjects to other providers (for example
    // Decipher Writing). They are witnesses, not passive training owners.
    visit(&root.join("actions"), &mut |_, doc| {
        let action = record("actionspf2e", doc);
        support.observe(&crate::progression::RuleInputs::read(&action));
        index.insert_source(action.key(), action.source());
    });
    visit(&root.join("equipment"), &mut |_, doc| {
        let item = record("equipment-srd", doc);
        support.observe(&crate::progression::RuleInputs::read(&item));
        index.insert_source(item.key(), item.source());
    });
    let mut candidates = vec![];
    let mut declared: std::collections::BTreeSet<_> = reviewed::CATALOG
        .as_ref()
        .unwrap()
        .iter()
        .filter(|(_, entry)| {
            entry.training.is_some()
                || entry.paired.is_some()
                || entry.lore.as_ref().is_some_and(|b| b.restricted.is_some())
        })
        .map(|(k, _)| k.clone())
        .collect();
    for (pack, dir) in [
        ("feats-srd", "feats"),
        ("backgrounds", "backgrounds"),
        ("heritages", "heritages"),
        ("classfeatures", "class-features"),
        ("ancestryfeatures", "ancestry-features"),
        ("classes", "classes"),
        ("ancestries", "ancestries"),
        ("boons-and-curses", "boons-and-curses"),
        ("pathfinder-society-boons", "pathfinder-society-boons"),
    ] {
        visit(&root.join(dir), &mut |_, doc| {
            let leads = inventory(&doc["system"]);
            let owner = record(pack, doc);
            support.observe(&crate::progression::RuleInputs::read(&owner));
            if pack == "feats-srd" {
                index.insert_source(owner.key(), owner.source());
            }
            if declared.remove(owner.key()) || !leads.is_empty() {
                candidates.push((pack, owner, leads))
            }
        });
    }
    assert!(
        declared.is_empty(),
        "orphaned training providers: {declared:?}"
    );
    let mut report = Report::new();
    let mut errors = vec![];
    let mut pairs = 0;
    let mut restrictions = 0;
    let mut dynamic_owners = 0;
    let mut unlisted = 0;
    let mut reviewed_inputs = 0;
    for (pack, owner, leads) in candidates {
        let review = reviewed::CATALOG.as_ref().unwrap().get(owner.key());
        let training = review.and_then(|r| r.training.as_ref());
        let flags = match review.and_then(|r| r.review.as_ref()).map(|r| &r.rule) {
            Some(reviewed::evidence::Rule::ExactIncreases { flags }) => Some(flags),
            _ => None,
        };
        let qualified = catalog::qualified_flag(owner.key());
        if training.is_some() || qualified.is_some() || flags.is_some() {
            reviewed_inputs += 1;
            let rules = RuleInputs::read(&owner);
            let mut paths = rules
                .slots
                .iter()
                .filter_map(|rule| {
                    let RuleSource::ActiveEffectLike(effect) = rule.as_ref()? else {
                        return None;
                    };
                    prompt_flag(effect.path.as_value()?)
                })
                .peekable();
            dynamic_owners += usize::from(paths.peek().is_some());
            for flag in paths {
                if qualified == Some(flag)
                    || flags.is_some_and(|flags| flags.iter().any(|f| f == flag))
                {
                    continue;
                }
                let Some(training) = training else {
                    panic!("unexpected prompt on {}", owner.key());
                };
                if !training
                    .award
                    .iter()
                    .flat_map(|a| &a.prompts)
                    .any(|f| f == flag)
                {
                    unlisted += 1;
                    assert!(
                        training.award.iter().all(|a| a.prompts.is_empty())
                            || training.independent.iter().any(|i| i.flag == flag),
                        "unclaimed prompt {flag} on {}",
                        owner.key()
                    );
                }
            }
        }
        let paired = review.and_then(|entry| entry.paired.as_ref());
        let facts = super::links::resolve(&support, &owner, &index).0;
        let key = owner.key().to_string();
        if let Some(binding) = paired {
            let checked = &facts.paired_awards;
            assert_eq!(
                checked.len(),
                binding.options.len(),
                "{key}: review paired awards {checked:?}"
            );
            for award in checked {
                let fact = &binding.options[award.option];
                assert_eq!(fact.target, award.target);
                assert!(award.value.eq_ignore_ascii_case(&fact.skill));
                assert!(award.occurrence.is_some());
                pairs += 1;
            }
        }
        if let Some(rule) = review.and_then(|entry| entry.lore.as_ref()?.restricted.as_ref()) {
            assert_eq!(
                support::description(&owner)
                    .unwrap()
                    .matches(&rule.clause)
                    .count(),
                1,
                "{key} review Lore restriction"
            );
            assert_eq!(
                restricted_lore(&owner, &facts),
                std::slice::from_ref(&rule.name),
                "{key}"
            );
            restrictions += 1;
        }
        if let Some(input) = reviewed::CATALOG
            .as_ref()
            .unwrap()
            .get(owner.key())
            .and_then(|entry| entry.training.as_ref())
        {
            for expected in input.check_source(&owner) {
                assert_eq!(
                    facts.grants.iter().filter(|g| g.key == expected).count(),
                    1,
                    "{key} {expected}"
                );
            }
            assert!(
                !facts
                    .diagnostics
                    .iter()
                    .any(|d| d.reason == ProficiencyIssue::MissingWitness),
                "stale training witness on {key}"
            );
        }
        if leads.is_empty() {
            continue;
        }
        for (path, value) in &leads {
            if let Some(clause) = value["fragment"].as_str() {
                for issue in inline_gaps(clause, &facts)
                    .into_iter()
                    .chain(sibling_gaps(clause, &facts))
                {
                    errors.push(format!("{key} {path} {issue}: {clause}"));
                }
            }
        }
        let previous = report
            .entry(pack.to_owned())
            .or_default()
            .insert(key.clone(), json!({"sources":leads,"grants":facts.grants}));
        assert!(previous.is_none(), "duplicate source {key}");
    }
    assert_eq!((pairs, restrictions), (18, 5));
    assert_eq!((reviewed_inputs, dynamic_owners, unlisted), (248, 26, 4));
    if let Some(path) = std::env::var_os("ATLAS_TRAINING_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    if let Some(path) = std::env::var_os("ATLAS_TRAINING_BASELINE") {
        let previous = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        errors.extend(changes(&previous, &report));
    }
    // A change requires reviewing the actual source/claim diff. Include
    // unresolved references and non-awards, so an exemption can't silently
    // survive a changed clause, predicate, option or source location.
    let mut reviewed = BTreeMap::from([
        (
            "ancestryfeatures",
            "fbad04a79769e71f0e6683f346ca84f27404ffe04e749c97b2f4d7a8df3dbb51",
        ),
        (
            "backgrounds",
            "d00f4d925411004fff53211708cc37f3e259e52067d519f4350225d60aad7870",
        ),
        (
            "boons-and-curses",
            "c595384be06ffa300d2fe4b9b23404353e8e635220fc253b620154707ebab929",
        ),
        (
            "classes",
            "fa201dee41116e4a1c0c861ea33ffb5d98864b32a601fdad306e4572c1145e59",
        ),
        (
            "classfeatures",
            "3e2da6abea396c31a82bc675e14eedb5feee7a478e09322f9fc372fceb69efc1",
        ),
        (
            "feats-srd",
            "fc6f8c66df1660f0819393c278a7534e1337679bc84acfa5aa11c367f3a6b957",
        ),
        (
            "heritages",
            "2d3b786189b557ac482b42b680d5e609bc4acd58b6ad24ecfc6537e2227c205c",
        ),
        (
            "pathfinder-society-boons",
            "f2051a73169be33451262585624d04f3c6a0804f48a36c2fb7d2e07337e00d37",
        ),
    ]);
    for (pack, entries) in &report {
        let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(entries).unwrap()));
        if reviewed.remove(pack.as_str()) != Some(hash.as_str()) {
            errors.push(format!("{pack} {} {hash}: review source and outcome changes with ATLAS_TRAINING_REPORT and ATLAS_TRAINING_BASELINE", entries.len()));
        }
    }
    for pack in reviewed.keys() {
        errors.push(format!("lost all evidence for {pack}"));
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
