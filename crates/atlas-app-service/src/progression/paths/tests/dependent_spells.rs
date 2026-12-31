use super::*;
const INITIATE: &str = "feats-srd:hT4INKGtly4QY8KN";
const ADVANCED: &str = "feats-srd:uR44wELN9OlU68cL";
const ATTUNE: &str = "classfeatures:AHMjKkIx21AoMc9W";
const FOURTH: &str = "classfeatures:avLo2Jl3mNWssp0W";

pub(super) fn grants(a: &Atlas, key: &str, scope: Option<&str>) -> Vec<String> {
    let mut names = Vec::new();
    let mut offset = 0;
    loop {
        let ProgressionResult::Graph { page, .. } = a.record(
            key,
            scope,
            ProgressionRead::Graph {
                direction: ProgressionPathDirection::Outgoing,
                offset,
                scope: Some(atlas_app_model::ProgressionConnectionScope::Records),
            },
        ) else {
            panic!()
        };
        names.extend(
            page.record_routes
                .into_iter()
                .filter(|entry| entry.navigation.record_key.starts_with("spells-srd:"))
                .map(|entry| entry.title),
        );
        let Some(next) = page.next_offset else {
            return names;
        };
        offset = next;
    }
}

#[test]
#[ignore = "requires pinned full index"]
fn domains_follow_the_deity_and_prior_spell() {
    let a = Atlas::open();
    let fire = "spells-srd:oJKZi8OQgmVXHOc0";
    let before = a.context(INITIATE, None, None).unwrap();
    assert!(
        before.controls.iter().any(|c| c.key == "domain-deity"),
        "{before:?}"
    );
    let with = a
        .context(
            INITIATE,
            None,
            Some(("domain-deity", Set, "deities:g1VxllMjs2YRIJAm")),
        )
        .unwrap();
    let names = grants(&a, INITIATE, with.visit_scope.as_deref());
    assert!(
        names.iter().any(|n| n == "Fire Ray") && names.len() == 4,
        "{names:?}"
    );
    let other = "feats-srd:vQ4DNfpktmaqdgdM";
    let alternate = a
        .context(
            other,
            None,
            Some(("domain-deity", Set, "deities:g1VxllMjs2YRIJAm")),
        )
        .unwrap();
    let alternatives = grants(&a, other, alternate.visit_scope.as_deref());
    assert_eq!(alternatives.len(), 2);
    assert!(alternatives.iter().all(|spell| !names.contains(spell)));
    let advanced = a
        .context(ADVANCED, None, Some(("initial-domain", Set, fire)))
        .unwrap();
    assert_eq!(
        grants(&a, ADVANCED, advanced.visit_scope.as_deref()),
        ["Flame Barrier"]
    );
    assert!(
        a.context(
            ADVANCED,
            None,
            Some(("initial-domain", Set, "spells-srd:y7Tusv3CieZktkkV"))
        )
        .is_err()
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn attunement_preserves_only_current_sources() {
    let a = Atlas::open();
    let before = a.context(ATTUNE, None, None).unwrap();
    let Some(active) = before.controls.iter().find(|c| c.key == "attuned") else {
        panic!("{before:?}")
    };
    assert_eq!(active.max_selections, Some(2));
    let first = &active.options[0].key;
    let second = &active.options[1].key;
    let change = |last: &ProgressionPathContextView, input: &str, op, value: &str| {
        a.context(
            ATTUNE,
            last.visit_scope.as_deref(),
            Some((input, op, value)),
        )
        .unwrap()
    };
    let one = change(&before, "attuned", Add, first);
    let two = change(&one, "attuned", Add, second);
    let primary = change(&two, "primary-apparition", Set, first);
    let actions = |last: &ProgressionPathContextView| {
        a.graph(
            ATTUNE,
            last.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        )
        .decisions
        .unwrap()
        .direct_options
        .unwrap()
        .entries
    };
    let entries = actions(&primary);
    assert_eq!(entries.len(), 2);
    for entry in entries {
        let key = &entry.navigation.record_key;
        let plain = grants(&a, key, None);
        let limited = grants(
            &a,
            key,
            Some(entry.actions[0].visit_scope.as_deref().unwrap()),
        );
        assert_eq!(
            limited.len() + usize::from(key != first),
            plain.len(),
            "{key}"
        );
    }
    let medium = change(&two, "primary-limit", Set, "classfeatures:k6c2gesVQ8QuEWGm");
    let dual = change(&medium, "primary-apparition", Add, first);
    let dual = change(&dual, "primary-apparition", Add, second);
    let instruction = |last: &ProgressionPathContextView| {
        a.graph(
            ATTUNE,
            last.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        )
        .decisions
        .unwrap()
        .direct_options
        .unwrap()
        .instructions
    };
    assert_eq!(
        instruction(&primary),
        ["Attune to 2 apparitions. Choose one as primary."]
    );
    let fourth = change(&dual, "attunement-stage", Set, FOURTH);
    assert_eq!(
        instruction(&fourth),
        ["Attune to 4 apparitions. Choose up to 2 as primary apparitions."]
    );
    let both = actions(&dual);
    assert_eq!(both.len(), 2);
    for entry in both {
        let key = &entry.navigation.record_key;
        assert_eq!(
            grants(&a, key, entry.actions[0].visit_scope.as_deref()),
            grants(&a, key, None)
        );
    }
    let removed = change(&primary, "attuned", Remove, first);
    assert_eq!(actions(&removed)[0].navigation.record_key, *second);
    assert!(
        removed
            .controls
            .iter()
            .find(|c| c.key == "primary-apparition")
            .unwrap()
            .selected
            .is_empty()
    );
    assert!(
        a.context(
            ATTUNE,
            removed.visit_scope.as_deref(),
            Some(("primary-apparition", Set, first))
        )
        .is_err()
    );
    let four = change(&primary, "attunement-stage", Set, FOURTH);
    assert_eq!(
        four.controls
            .iter()
            .find(|c| c.key == "attuned")
            .unwrap()
            .max_selections,
        Some(4)
    );
    let three = change(&four, "attuned", Add, &active.options[2].key);
    let reduced = change(&three, "attunement-stage", Set, ATTUNE);
    assert!(reduced.controls.iter().all(|c|c.key!="primary-apparition"&&(c.key!="attuned"||c.selected.is_empty())));
}
