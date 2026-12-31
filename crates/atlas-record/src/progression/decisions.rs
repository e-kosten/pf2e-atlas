//! Reviewed decision routes and the candidate properties missing from the
//! ordinary progression indexes. A matching candidate never implies a grant.
use super::RuleInputs;
use crate::source_record::{ItemSourceView, SourceNodeView};
use atlas_domain::{BuildChoice, RecordKey};
use atlas_foundry_model::{
    RuleSource,
    generated::{DeityCategory, DeitySanctificationModal, DivineFonts, Sanctification},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

mod applicability;
pub use applicability::{
    HAG, ImplementRole, SPEAKER, SpellCondition, implement_role, spell_condition,
};

pub const DECLARATIONS: &str = include_str!("decisions.json");
const HERALD_JOURNAL: &str = "26011499690781d926537200ee29b2f849c9ca122b0222be9f4709f790da1757";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terms {
    Standard,
    Reduced,
    Another,
    Patron,
    Devotion,
    Champion,
    ExistingDeity,
    Adopted,
    Adaptive,
    Cultural,
    Remnants,
    Previous,
    Goblin,
    Oread,
    AdditionalOrder,
    AdditionalMuse,
    Borrowed,
    Secondary,
    Languages,
    Individual,
    Tactical,
    TwoTactics,
    Specialization,
    Devout,
    Multiclass,
    GoblinHeritage,
    Synergy,
    General,
    AdvancedGeneral,
    Officer,
    Skill,
    Lineage,
    Dedication,
    Kashrishi,
    Spellshape,
    Wizard,
    Evolution,
    Literal,
    Armor,
    Fury,
    InstinctAbility,
    Monk,
    Kinetic,
    Surki,
    AirImpulse,
    WaterImpulse,
    MetalImpulse,
    FireImpulse,
    EarthImpulse,
    WoodImpulse,
    ExpandedTactics,
    HigherTactics,
    SchoolMembership,
    SpellSource,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub choice: Option<BuildChoice>,
    pub mode: Terms,
    pub positions: Vec<usize>,
    pub picks: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    title: String,
    digest: String,
    routes: Vec<Decision>,
    #[serde(default)]
    targets: BTreeMap<RecordKey, String>,
}
type Catalog = BTreeMap<String, Declaration>;
static CATALOG: LazyLock<Result<Catalog, String>> = LazyLock::new(|| {
    let catalog = serde_json::from_str(DECLARATIONS)
        .map_err(|e| format!("invalid bundled progression decisions: {e}"))?;
    applicability::validate(&catalog)?;
    Ok(catalog)
});

pub(super) fn validate() -> Result<(), &'static str> {
    CATALOG.as_ref().map(|_| ()).map_err(String::as_str)
}

/// Exact literal references from earlier choices with conditional or
/// nested values. Check both the provider and each target revision.
pub fn literal_candidates(key: &RecordKey) -> Option<&'static BTreeMap<RecordKey, String>> {
    CATALOG
        .as_ref()
        .ok()?
        .get(&key.to_string())
        .map(|d| &d.targets)
        .filter(|t| !t.is_empty())
}

/// The CLI may replay only a spell-specific decision on a verified overview.
pub fn spell_source(provider: &str, choice: &str) -> bool {
    CATALOG.as_ref().is_ok_and(|catalog| {
        catalog.get(provider).is_some_and(|d| {
            d.routes
                .iter()
                .any(|r| r.mode == Terms::SpellSource && r.choice.is_some_and(|c| c.id() == choice))
        })
    })
}

#[derive(Default)]
pub struct Decisions {
    verified: BTreeSet<RecordKey>,
    restrictions: bool,
}
impl Decisions {
    pub fn observe(&mut self, inputs: &RuleInputs<'_>, hash: &str) {
        let key = inputs.record().key();
        if key.to_string() == super::access::ARCHETYPES_JOURNAL {
            self.restrictions = hash == HERALD_JOURNAL;
        }
        let Some(entry) = CATALOG.as_ref().ok().and_then(|c| c.get(&key.to_string())) else {
            return;
        };
        // A reviewed root binds its complete rule positions, grant handoffs,
        // description and restrictions. A new source revision needs review.
        if entry.digest != hash
            || SourceNodeView::from(inputs.record().source())
                .name()
                .value()
                != Some(&entry.title)
        {
            return;
        }
        for route in &entry.routes {
            // Static nested alternatives have their own exact list and
            // target hashes. No flag interpolation or selected grant is
            // inferred from a raw or rejected automation rule.
            if route.mode == Terms::Literal && !entry.targets.is_empty() {
                continue;
            }
            if route.via.is_some() {
                continue;
            }
            for &pos in &route.positions {
                let Some(Some(RuleSource::ChoiceSet(prompt))) = inputs.slots.get(pos) else {
                    return;
                };
                if let Some(flag) = prompt.flag.as_value()
                    && inputs.prompt(flag).is_none_or(|(i, _)| i != pos)
                {
                    return;
                }
            }
        }
        self.verified.insert(key.clone());
    }
    pub fn routes(&self, key: &RecordKey) -> Vec<Decision> {
        if !self.verified.contains(key) {
            return vec![];
        }
        let Some(entry) = CATALOG.as_ref().ok().and_then(|c| c.get(&key.to_string())) else {
            return vec![];
        };
        entry
            .routes
            .iter()
            .filter(|r| {
                r.via.as_ref().is_none_or(|k| self.verified.contains(k))
                    && (r.mode != Terms::Individual || self.restrictions)
            })
            .cloned()
            .collect()
    }
}

#[derive(Default, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub families: Vec<BuildChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faith: Option<Faith>,
    /// Structured evidence for dependent spell offers only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spell_domains: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternate_spell_domains: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sanctity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tradition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tactic_tier: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub armor_modification: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Faith {
    pub kind: FaithKind,
    pub skills: Vec<String>,
    pub heal: bool,
    pub harm: bool,
    pub holy: bool,
    pub unholy: bool,
    pub mandatory: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaithKind {
    Deity,
    Pantheon,
    Covenant,
}

/// A fixed eidolon writes its tradition directly. The dragon writes a
/// selection reference instead, resolved only when exploring a chosen path.
fn eidolon_tradition(rules: &RuleInputs<'_>) -> Option<String> {
    use atlas_foundry_model::{
        SourcePresence,
        generated::{JSONValue, SourceFromSchemaAELikeSchemaMode as Mode},
    };
    let mut assignments = rules.indexed().filter_map(|(_, rule)| match rule {
        RuleSource::ActiveEffectLike(effect)
            if effect.path.as_value()?.as_str() == "flags.system.eidolon.tradition" =>
        {
            Some(effect)
        }
        _ => None,
    });
    let effect = assignments.next()?;
    if assignments.next().is_some()
        || !super::subjects::supported_fields(effect)
        || !super::subjects::supported_rank_change(effect, Mode::Override)
        || !matches!(effect.predicate, SourcePresence::Missing)
        || effect.merge.as_value() == Some(&true)
    {
        return None;
    }
    match effect.value.as_value()? {
        JSONValue::String(value)
            if matches!(value.as_str(), "arcane" | "divine" | "occult" | "primal") =>
        {
            Some(value.clone())
        }
        _ => None,
    }
}

pub fn member(rules: &RuleInputs<'_>) -> Option<Member> {
    let mut data = Member::default();
    let SourceNodeView::Item(item) = SourceNodeView::from(rules.record().source()) else {
        return None;
    };
    match item {
        ItemSourceView::DeitySource(d) => {
            let system = d.system.as_value()?;
            let kind = match system.category.as_value()? {
                DeityCategory::Deity => FaithKind::Deity,
                DeityCategory::Pantheon => FaithKind::Pantheon,
                DeityCategory::Covenant => FaithKind::Covenant,
                DeityCategory::Philosophy => return None,
            };
            let fonts = system.font.as_value();
            let sanctification = system.sanctification.as_value();
            let allowed = sanctification
                .and_then(|s| s.what.as_value())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let domains = |values: Option<
                &[atlas_foundry_model::generated::DeitySystemSourceDomainsAlternateEntry],
            >| {
                values
                    .into_iter()
                    .flatten()
                    .filter_map(|value| {
                        serde_json::to_value(value)
                            .ok()?
                            .as_str()
                            .map(str::to_owned)
                    })
                    .collect()
            };
            data.spell_domains = domains(item.deity_domains_primary().value());
            data.alternate_spell_domains = domains(item.deity_domains_alternate().value());
            data.families.push(BuildChoice::Deity);
            data.faith = Some(Faith {
                kind,
                skills: system
                    .skill
                    .as_value()
                    .into_iter()
                    .flatten()
                    .filter_map(super::outcomes::creation::skill_name)
                    .collect(),
                heal: matches!(
                    fonts,
                    Some(DivineFonts::Alternative2(_) | DivineFonts::Alternative4(_))
                ),
                harm: matches!(
                    fonts,
                    Some(DivineFonts::Alternative2(_) | DivineFonts::Alternative3(_))
                ),
                mandatory: sanctification.and_then(|s| s.modal.as_value())
                    == Some(&DeitySanctificationModal::Must),
                holy: allowed.contains(&Sanctification::Holy),
                unholy: allowed.contains(&Sanctification::Unholy),
            });
        }
        ItemSourceView::AbilitySource(a) => {
            let traits = a.system.as_value()?.traits.as_value()?;
            let tags = traits.value.as_value()?;
            if !tags.iter().any(|s| s == "tactic")
                || tags
                    .iter()
                    .any(|s| matches!(s.as_str(), "uncommon" | "rare" | "unique"))
            {
                return None;
            }
            let mut tiers =
                traits
                    .other_tags
                    .as_value()?
                    .iter()
                    .filter_map(|tag| match tag.as_str() {
                        "commander-mobility-tactic" | "commander-offensive-tactic" => Some(0),
                        "commander-expert-tactic" => Some(1),
                        "commander-master-tactic" => Some(2),
                        "commander-legendary-tactic" => Some(3),
                        _ => None,
                    });
            data.tactic_tier = Some(tiers.next()?);
            if tiers.next().is_some() {
                return None;
            }
            data.families.push(BuildChoice::Tactics);
        }
        ItemSourceView::FeatSource(f) => {
            let tags = f
                .system
                .as_value()?
                .traits
                .as_value()?
                .other_tags
                .as_value()?;
            if tags.iter().any(|s| s == "class-archetype") {
                return None;
            }
            for tag in tags {
                if let Some(c) = BuildChoice::from_id(tag)
                    && !matches!(
                        c,
                        BuildChoice::Deity | BuildChoice::Tactics | BuildChoice::Ancestry
                    )
                {
                    data.families.push(c);
                }
            }
            if data.families.contains(&BuildChoice::Eidolon) {
                data.tradition = eidolon_tradition(rules);
            }
            if data.families.contains(&BuildChoice::Mystery)
                && let Some(row) = super::spell_advancement::sources::source(rules.record().key())
            {
                data.spell_domains.clone_from(&row.domains);
            }
            data.armor_modification = tags.iter().any(|s| s == "armor-innovation-modification");
            if data.families.is_empty() && !data.armor_modification {
                return None;
            }
            data.sanctity = tags
                .iter()
                .find(|s| matches!(s.as_str(), "holy" | "unholy"))
                .cloned();
            if data
                .families
                .iter()
                .any(|c| matches!(c, BuildChoice::Bloodline | BuildChoice::Patron))
            {
                let (_, body) = rules.declaration_text()?;
                // Accept only the explicit spell-list field, never a tradition
                // mentioned in narrative text or a variable tradition.
                let text = body.root_element().text().collect::<Vec<_>>();
                data.tradition = text.windows(2).find_map(|pair| {
                    if !matches!(
                        pair[0].trim(),
                        "Spell List" | "Tradition" | "Spell Tradition"
                    ) {
                        return None;
                    }
                    let word = pair[1]
                        .split_whitespace()
                        .next()?
                        .trim_matches(|c: char| !c.is_alphabetic())
                        .to_lowercase();
                    matches!(word.as_str(), "arcane" | "divine" | "occult" | "primal")
                        .then_some(word)
                })
            }
        }
        _ => return None,
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_or_noncommon_tactics_are_not_available() {
        for (tags, tiers, expected) in [
            (vec!["tactic"], vec!["commander-offensive-tactic"], Some(0)),
            (
                vec!["tactic", "rare"],
                vec!["commander-offensive-tactic"],
                None,
            ),
            (
                vec!["tactic"],
                vec!["commander-master-tactic", "commander-expert-tactic"],
                None,
            ),
            (vec!["tactic"], vec!["unknown"], None),
            (vec!["mental"], vec!["commander-offensive-tactic"], None),
        ] {
            let record = crate::progression::tests::record(
                "actionspf2e",
                serde_json::json!({
                    "_id":"TacticFixture001","type":"action","name":"Test",
                    "system":{"traits":{"value":tags,"otherTags":tiers}}
                }),
            );
            assert_eq!(
                member(&RuleInputs::read(&record)).and_then(|m| m.tactic_tier),
                expected
            );
        }
    }

    #[test]
    fn reviewed_routes_have_distinct_choices_and_valid_receivers() {
        let mut names = BTreeSet::new();
        for family in BuildChoice::ALL {
            assert!(names.insert(family.id()));
            assert_eq!(BuildChoice::from_id(family.id()), Some(*family));
            assert_eq!(serde_json::to_value(family).unwrap(), family.id());
        }
        let catalog = CATALOG.as_ref().unwrap();
        for (key, entry) in catalog {
            assert!(
                entry.digest.len() == 64 && entry.digest.bytes().all(|b| b.is_ascii_hexdigit())
            );
            assert!(!entry.routes.is_empty());
            for route in &entry.routes {
                assert!(route.picks > 0);
                if let Some(via) = &route.via {
                    assert_ne!(&via.to_string(), key);
                    assert!(catalog.contains_key(&via.to_string()));
                }
            }
        }
    }

    #[test]
    #[ignore = "requires pinned PF2e sources"]
    fn reviewed_owners_and_flat_members_match_the_pin() {
        use crate::progression::tests::{record, visit};
        use sha2::{Digest, Sha256};
        let pin = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
        let catalog = CATALOG.as_ref().unwrap();
        let mut decisions = Decisions::default();
        let mut counts = BTreeMap::new();
        let mut faith = [0usize; 3];
        for (dir, pack) in [
            ("feats", "feats-srd"),
            ("class-features", "classfeatures"),
            ("actions", "actionspf2e"),
            ("classes", "classes"),
            ("backgrounds", "backgrounds"),
            ("heritages", "heritages"),
            ("deities", "deities"),
        ] {
            visit(&pin.join("packs/pf2e").join(dir), &mut |path, value| {
                let key = format!("{}:{}", pack, value["_id"].as_str().unwrap());
                if !catalog.contains_key(&key)
                    && !matches!(pack, "classfeatures" | "actionspf2e" | "deities")
                    && value.pointer("/system/traits/otherTags").is_none()
                {
                    return;
                }
                let source = record(pack, value);
                let rules = RuleInputs::read(&source);
                if catalog.contains_key(&key) {
                    decisions.observe(&rules, "stale");
                    assert!(!decisions.verified.contains(source.key()));
                    decisions.observe(
                        &rules,
                        &format!("{:x}", Sha256::digest(std::fs::read(path).unwrap())),
                    );
                }
                if let Some(member) = member(&rules) {
                    for family in member.families {
                        *counts.entry(family).or_insert(0usize) += 1
                    }
                    if let Some(data) = member.faith {
                        faith[match data.kind {
                            FaithKind::Deity => 0,
                            FaithKind::Pantheon => 1,
                            FaithKind::Covenant => 2,
                        }] += 1
                    }
                }
            })
        }
        let missing = catalog
            .keys()
            .filter(|k| !decisions.verified.iter().any(|key| key.to_string() == **k))
            .collect::<Vec<_>>();
        assert!(missing.is_empty(), "{missing:?}");
        for (family, n) in [
            (BuildChoice::Tactics, 37),
            (BuildChoice::Eidolon, 15),
            (BuildChoice::Ikon, 21),
            (BuildChoice::Order, 9),
            (BuildChoice::Innovation, 3),
        ] {
            assert_eq!(counts.get(&family), Some(&n), "{family:?}");
        }
        assert_eq!(faith, [419, 39, 18]);
    }
}
