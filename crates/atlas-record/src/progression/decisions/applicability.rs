//! Additional conditions on admitted routes. The declaration still owns
//! provider and candidate revision checks. These facts never grant a route.
use super::*;

pub const HAG: &str = "feats-srd:t6GBBIwX7hvvxYyV";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpellCondition {
    Unrestricted,
    CuckooOrBlood,
    Storm,
    Iron,
    Sea,
    Sweet,
}

use SpellCondition::*;

const HAG_MAGIC: &[(&str, SpellCondition)] = &[
    ("spells-srd:41TZEjhO6D1nWw2X", Unrestricted),
    ("spells-srd:vLA0q0WOK2YPuJs6", Unrestricted),
    ("spells-srd:HXhWYJviWalN5tQ2", Unrestricted),
    ("spells-srd:zvKWclOZ7A53DObE", Unrestricted),
    ("spells-srd:yM3KTTSAIHhyuP14", Unrestricted),
    ("spells-srd:i35dpZFI7jZcRoBo", Unrestricted),
    // Dream May and Veil May both match Nightmare. Virga May matches
    // Hydraulic Torrent in both the spell choice and Storm Hag's Coven.
    ("spells-srd:Uqj344bezBq3ESdq", CuckooOrBlood),
    ("spells-srd:Y3G6Y6EDgCY0s3fq", Storm),
    ("spells-srd:gPvtmKMRpg9I9D7H", Iron),
    ("spells-srd:2qGqa33E4GPUCbMV", Sea),
    ("spells-srd:Seaah9amXg70RKw2", Sea),
    ("spells-srd:JyxTmqjYYn63V5LY", Sweet),
    ("spells-srd:KSAEhNfZyXMO7Z7V", Sweet),
];

type Conditions = &'static [(&'static str, SpellCondition)];
const SPELLS: [(&str, Conditions); 1] = [(HAG, HAG_MAGIC)];

pub(super) fn validate(catalog: &Catalog) -> Result<(), String> {
    for (provider, actual) in SPELLS {
        let entry = catalog
            .get(provider)
            .ok_or_else(|| format!("missing spell provider {provider}"))?;
        let expected = entry
            .targets
            .keys()
            .map(ToString::to_string)
            .collect::<BTreeSet<_>>();
        if !matches!(entry.routes.as_slice(), [d] if d.mode == Terms::Literal && d.choice.is_none() && d.via.is_none() && d.positions == [0])
            || expected.len() != actual.len()
            || expected != actual.iter().map(|(k, _)| (*k).to_owned()).collect()
        {
            return Err(format!(
                "check spell conditions for {provider} against the decision declaration"
            ));
        }
    }
    Ok(())
}

fn declared(provider: &str, decision: &Decision) -> bool {
    CATALOG
        .as_ref()
        .is_ok_and(|c| c.get(provider).is_some_and(|d| d.routes.contains(decision)))
}

/// Missing evidence is distinct from an explicitly unrestricted spell.
pub fn spell_condition(
    provider: &RecordKey,
    decision: &Decision,
    target: &RecordKey,
) -> Option<SpellCondition> {
    let provider = provider.to_string();
    let (_, entries) = SPELLS.iter().find(|(key, _)| *key == provider)?;
    if !declared(&provider, decision) {
        return None;
    }
    let target = target.to_string();
    entries
        .iter()
        .find(|(k, _)| *k == target)
        .map(|(_, rule)| *rule)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImplementRole {
    First,
    Dedication,
    Second,
    Third,
}

/// Later implements share the same member domain and choice mode. Only
/// the checked producer identifies which earlier implement was chosen.
pub fn implement_role(provider: &RecordKey, decision: &Decision) -> Option<ImplementRole> {
    let provider = provider.to_string();
    if decision.choice != Some(BuildChoice::Implement) || !declared(&provider, decision) {
        return None;
    }
    match (decision.mode, provider.as_str()) {
        (Terms::Standard, _) => Some(ImplementRole::First),
        (Terms::Reduced, _) => Some(ImplementRole::Dedication),
        (Terms::Another, "classfeatures:Z8WpDAdAXyefLB7Q") => Some(ImplementRole::Second),
        (Terms::Another, "classfeatures:zxZzjN2T53wnH4vU") => Some(ImplementRole::Third),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spell_needs_a_reviewed_condition_on_its_own_route() {
        let catalog = CATALOG.as_ref().unwrap();
        let hag = &RecordKey::parse(HAG).unwrap();
        let route = &catalog[HAG].routes[0];
        let targets = &catalog[HAG].targets;
        let rules: Vec<_> = targets
            .keys()
            .map(|k| spell_condition(hag, route, k).unwrap())
            .collect();
        assert_eq!(rules.iter().filter(|&&r| r == Unrestricted).count(), 6);
        assert_eq!(rules.len(), 13);
        assert_eq!(rules.iter().filter(|&&r| r == CuckooOrBlood).count(), 1);
        assert_eq!(rules.iter().filter(|&&r| r == Storm).count(), 1);
        // The published Winter Hag and the legacy spell filter disagree.
        for id in ["piMJO6aYeDJbrhEo", "8Umt1AzYfFbC4fui", "z2mfh3oPnfYqXflY"] {
            let spell = RecordKey::parse(&format!("spells-srd:{id}")).unwrap();
            assert!(spell_condition(hag, route, &spell).is_none());
        }
        let other = catalog["feats-srd:Ekk2iEYMAXYT3EK2"]
            .targets
            .keys()
            .next()
            .unwrap();
        assert!(spell_condition(hag, route, other).is_none());
        let mut changed = route.clone();
        changed.positions = vec![1];
        assert!(spell_condition(hag, &changed, targets.keys().next().unwrap()).is_none());
        let mut invalid: Catalog = serde_json::from_str(DECLARATIONS).unwrap();
        let entry = invalid.get_mut(HAG).unwrap();
        let removed = entry.targets.pop_first().unwrap();
        assert!(validate(&invalid).is_err());
        invalid
            .get_mut(HAG)
            .unwrap()
            .targets
            .insert(other.clone(), String::new());
        assert!(validate(&invalid).is_err());
        invalid
            .get_mut(HAG)
            .unwrap()
            .targets
            .insert(removed.0, removed.1);
        assert!(validate(&invalid).is_err());
    }

    #[test]
    fn implements_require_the_declared_slot_including_the_class_handoff() {
        use ImplementRole::*;
        let catalog = CATALOG.as_ref().unwrap();
        for (key, expected) in [
            ("classfeatures:VSQJtzQE6ikKdsnP", First),
            ("classes:Y5GsHqzCzJlKka6x", First),
            ("feats-srd:gQAQRHxpFKEkNQFs", Dedication),
            ("classfeatures:Z8WpDAdAXyefLB7Q", Second),
            ("classfeatures:zxZzjN2T53wnH4vU", Third),
        ] {
            let mut route = catalog[key].routes[0].clone();
            let provider = RecordKey::parse(key).unwrap();
            assert_eq!(implement_role(&provider, &route), Some(expected));
            route.positions[0] += 1;
            assert_eq!(implement_role(&provider, &route), None);
        }
    }
}
