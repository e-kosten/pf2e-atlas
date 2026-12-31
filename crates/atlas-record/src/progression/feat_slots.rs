//! Effective feat costs for exploration. Source categories and trait membership
//! remain literal. Discovery by skill does not satisfy a prerequisite.
use super::{EntryCondition, EntryTest, PrerequisiteClause, ProficiencySubject, SkillGroup};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use atlas_domain::RecordKey;
use atlas_foundry_model::generated::FeatSystemSourceCategory as Category;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub const DECLARATIONS: &str = include_str!("feat_slots.json");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    General,
    Skill,
    ArchetypeSkill,
    Dedication,
    Multiclass,
}

impl Role {
    pub fn skill(self) -> bool {
        matches!(self, Self::Skill | Self::ArchetypeSkill)
    }
}

/// Mirrors Foundry adjustFeatTraitsAndCategory. Explicit Skill takes
/// precedence for the two class-category entries listed as archetype skills.
pub fn role(source: &SourceBackedRecord) -> Option<Role> {
    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) =
        SourceNodeView::from(source.source())
    else {
        return None;
    };
    let traits = item.traits().value()?;
    let has = |t: &str| traits.iter().any(|v| v == t);
    let category = item.feat_category().value()?;
    if has("dedication") {
        return Some(if has("multiclass") {
            Role::Multiclass
        } else {
            Role::Dedication
        });
    }
    match category {
        Category::General => Some(Role::General),
        Category::Skill if !has("archetype") => Some(Role::Skill),
        Category::Skill => Some(Role::ArchetypeSkill),
        Category::Class
            if has("archetype")
                && has("skill")
                && matches!(
                    source.key().to_string().as_str(),
                    "feats-srd:IxgBnW2L8MpJBUG2" | "feats-srd:mbmjj0LKVuI4Zl81"
                ) =>
        {
            Some(Role::ArchetypeSkill)
        }
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    exceptions: BTreeMap<RecordKey, Review>,
    features: BTreeMap<RecordKey, Review>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    title: String,
    digest: String,
    #[serde(default)]
    skills: Vec<String>,
    style: Option<String>,
}
static CATALOG: LazyLock<Result<Catalog, String>> =
    LazyLock::new(|| serde_json::from_str(DECLARATIONS).map_err(|e| e.to_string()));
pub(super) fn validate() -> Result<(), &'static str> {
    CATALOG.as_ref().map(|_| ()).map_err(String::as_str)
}
pub fn exceptions(key: &RecordKey, hash: &str) -> Vec<String> {
    CATALOG
        .as_ref()
        .ok()
        .and_then(|c| c.exceptions.get(key))
        .filter(|e| e.digest == hash)
        .map(|e| e.skills.clone())
        .unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct Proof(BTreeSet<RecordKey>);

#[derive(Debug, Serialize, Deserialize)]
pub struct Style {
    pub key: RecordKey,
    pub name: String,
    pub skill: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillRule {
    Lessons {
        feature: RecordKey,
    },
    Tricks {
        feature: RecordKey,
        styles: Vec<Style>,
    },
    Unavailable,
}
impl SkillRule {
    pub fn applies(&self, level: u8, slug: Option<&str>) -> bool {
        match self {
            Self::Tricks { .. } => matches!(level, 3 | 7 | 15),
            Self::Lessons { .. } => level >= 3 && level % 2 == 1,
            Self::Unavailable => match slug {
                Some("swashbuckler") => matches!(level, 3 | 7 | 15),
                Some("investigator") => level >= 3 && level % 2 == 1,
                _ => true,
            },
        }
    }
}

impl Proof {
    pub fn observe(&mut self, key: &RecordKey, hash: &str) {
        if CATALOG
            .as_ref()
            .ok()
            .and_then(|c| c.features.get(key))
            .is_some_and(|e| e.digest == hash)
        {
            self.0.insert(key.clone());
        }
    }
    pub fn rule(&self, slug: &str, has: impl Fn(&RecordKey) -> bool) -> Option<SkillRule> {
        let (id, style) = match slug {
            "swashbuckler" => ("pthjQIK9pDxnbER6", true),
            "investigator" => ("dmK1wya8GBi9MmCB", false),
            _ => return None,
        };
        let Some(c) = CATALOG.as_ref().ok() else {
            return Some(SkillRule::Unavailable);
        };
        let Some(feature) = self.0.iter().find(|k| k.id().as_str() == id && has(k)) else {
            return Some(SkillRule::Unavailable);
        };
        if style {
            let mut styles: Vec<_> = c
                .features
                .iter()
                .filter_map(|(key, e)| {
                    Some(Style {
                        key: key.clone(),
                        name: e.title.clone(),
                        skill: e.style.clone()?,
                    })
                })
                .collect();
            if styles.len() != 6 || styles.iter().any(|s| !self.0.contains(&s.key)) {
                return Some(SkillRule::Unavailable);
            }
            styles.sort_by(|a, b| a.name.cmp(&b.name));
            Some(SkillRule::Tricks {
                feature: feature.clone(),
                styles,
            })
        } else {
            // All five verified methodology grants are mental skills already.
            if c.features.iter().any(|(k, e)| {
                e.style.is_none() && k.id().as_str() != "pthjQIK9pDxnbER6" && !self.0.contains(k)
            }) {
                return Some(SkillRule::Unavailable);
            }
            Some(SkillRule::Lessons {
                feature: feature.clone(),
            })
        }
    }
}

pub const KNOWLEDGE: [&str; 8] = [
    "Arcana",
    "Crafting",
    "Lore",
    "Medicine",
    "Nature",
    "Occultism",
    "Religion",
    "Society",
];
pub const MENTAL: [&str; 13] = [
    "Arcana",
    "Crafting",
    "Deception",
    "Diplomacy",
    "Intimidation",
    "Lore",
    "Medicine",
    "Nature",
    "Occultism",
    "Performance",
    "Religion",
    "Society",
    "Survival",
];

/// Return the positive associations only. Keep the original expression for
/// presentation, including conjunctions, alternatives, ranks and Lore subtypes.
pub fn associations(clauses: &[PrerequisiteClause], review: Vec<String>) -> BTreeSet<String> {
    fn collect(tree: &EntryCondition, out: &mut BTreeSet<String>) {
        match tree {
            EntryCondition::Any(nodes) | EntryCondition::All(nodes) => {
                for child in nodes {
                    collect(child, out)
                }
            }
            EntryCondition::Test(EntryTest::Proficiency { subject, .. }) => {
                let names: &[&str] = match subject {
                    ProficiencySubject::Skill { name } => {
                        out.insert(name.clone());
                        return;
                    }
                    ProficiencySubject::Lore { .. } | ProficiencySubject::RestrictedLore { .. } => {
                        &["Lore"]
                    }
                    ProficiencySubject::SkillGroup { group } => match group {
                        SkillGroup::AnySkill => &["Any"],
                        SkillGroup::RecallKnowledge => &KNOWLEDGE,
                        SkillGroup::DecipherWriting => {
                            &["Arcana", "Occultism", "Religion", "Society"]
                        }
                        SkillGroup::TerrainLore | SkillGroup::UndeadLore | SkillGroup::AnyLore => {
                            &["Lore"]
                        }
                    },
                    _ => return,
                };
                out.extend(names.iter().map(|n| n.to_string()));
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    for skill in review {
        if skill == "RecallKnowledge" {
            out.extend(KNOWLEDGE.map(String::from));
        } else {
            out.insert(skill);
        }
    }
    for clause in clauses {
        collect(&clause.expression, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::tests::{record, visit};
    use sha2::{Digest, Sha256};

    #[test]
    fn missing_evidence_only_blocks_the_restricted_picks() {
        let stale = SkillRule::Unavailable;
        for n in 1..=20 {
            assert_eq!(
                stale.applies(n, Some("swashbuckler")),
                [3, 7, 15].contains(&n)
            );
            assert_eq!(stale.applies(n, Some("investigator")), n > 1 && n % 2 == 1);
        }
    }

    #[test]
    fn declarations_reject_stale_sources_and_keep_group_domains() {
        let catalog = CATALOG.as_ref().unwrap();
        assert_eq!(catalog.exceptions.len(), 38);
        assert_eq!(catalog.features.len(), 13);
        for (key, review) in &catalog.exceptions {
            assert_eq!(exceptions(key, &review.digest), review.skills);
            assert!(exceptions(key, "stale").is_empty());
        }
        assert_eq!(
            associations(&[], vec!["RecallKnowledge".into()]),
            BTreeSet::from(
                [
                    "Arcana",
                    "Crafting",
                    "Lore",
                    "Medicine",
                    "Nature",
                    "Occultism",
                    "Religion",
                    "Society"
                ]
                .map(String::from)
            )
        );
        assert!(!MENTAL.contains(&"Perception"));
    }

    #[test]
    #[ignore = "requires ATLAS_PF2E_SOURCE at the pinned revision"]
    fn audit_feat_slot_declarations() {
        let pin = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap());
        // The two disputed skills share a reviewed listing in the
        // archetype journal. Require a new review if either source changes.
        let hash = |path: &str| {
            format!(
                "{:x}",
                Sha256::digest(std::fs::read(pin.join(path)).unwrap())
            )
        };
        assert_eq!(
            hash("packs/pf2e/journals/archetypes.json"),
            "26011499690781d926537200ee29b2f849c9ca122b0222be9f4709f790da1757"
        );
        assert_eq!(
            hash("packs/pf2e/feats/archetype/kineticist/kineticist-dedication.json"),
            "b24bb560d285dec2ed646ea35050b1849080f880cb662435353eef7587eaf94b"
        );
        let mut disputed = BTreeMap::from([
            (
                "feats-srd:IxgBnW2L8MpJBUG2",
                "348950ff203695c9be4b00a52c77d41d4577707b31497143f6ca567120d65851",
            ),
            (
                "feats-srd:mbmjj0LKVuI4Zl81",
                "1e35265199a66465d541b7f69a8fd3301155cd90249bd96c2d0033d3599eb9eb",
            ),
        ]);
        let mut proof = Proof::default();
        let catalog = CATALOG.as_ref().unwrap();
        let mut verified = BTreeSet::new();
        let mut roles = [0; 3];
        for (dir, pack, items) in [
            ("feats", "feats-srd", &catalog.exceptions),
            ("class-features", "classfeatures", &catalog.features),
        ] {
            visit(&pin.join("packs/pf2e").join(dir), &mut |path, value| {
                let source = record(pack, value);
                let key = source.key();
                let effective = role(&source);
                if let Some(expected) = disputed.remove(key.to_string().as_str()) {
                    assert_eq!(
                        format!("{:x}", Sha256::digest(std::fs::read(path).unwrap())),
                        expected
                    );
                    assert_eq!(effective, Some(Role::ArchetypeSkill));
                }
                match effective {
                    Some(Role::Skill) => roles[0] += 1,
                    Some(Role::ArchetypeSkill) => roles[1] += 1,
                    Some(Role::General) => roles[2] += 1,
                    _ => {}
                }
                let Some(item) = items.get(key) else { return };
                assert!(verified.insert(key.clone()));
                let hash = format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()));
                assert_eq!(hash, item.digest, "{key} {}", item.title);
                if pack == "feats-srd" {
                    assert!(effective.is_some_and(Role::skill), "{key}");
                }
                proof.observe(key, &hash);
            });
        }
        assert_eq!(
            verified.len(),
            catalog.exceptions.len() + catalog.features.len()
        );
        assert!(disputed.is_empty());
        assert_eq!(roles, [233, 116, 40]);
        assert!(matches!(
            proof.rule("investigator", |_| true),
            Some(SkillRule::Lessons { .. })
        ));
        let Some(SkillRule::Tricks { styles, .. }) = proof.rule("swashbuckler", |_| true) else {
            panic!("missing style evidence")
        };
        assert!(
            styles
                .iter()
                .any(|s| s.name == "Gymnast" && s.skill == "Athletics")
        );
    }
}
