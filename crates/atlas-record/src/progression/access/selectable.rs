//! Reviewed choice domains. A provider describes a pool, never a character's choice.
//! Validate both the written restrictions and the selected item consumer. If
//! either changes, withdraw the offer until the new source has been reviewed.
use super::*;
use crate::source_record::class_choices::{pending_choice, rules, selected_grant, unconditional};
use atlas_foundry_model::generated::{
    ChoiceSetPackQueryItemType as ItemType, FeatSystemSourceCategory as Category, JSONValue,
    SourceFromSchemaAELikeSchemaMode as Mode,
};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pool {
    GeneralTraining,
    NaturalAmbition,
    AncestralParagon,
    AdoptedAncestry,
    ElfAtavism,
    Multitalented,
    CombatFlexibility,
    ImprovedFlexibilityFirst,
    ImprovedFlexibilitySecond,
}
use Pool::*;

/// The limits refer to the selected feat, not to the provider's own level.
impl Pool {
    pub fn maximum_level(self) -> Option<u8> {
        match self {
            GeneralTraining | NaturalAmbition | AncestralParagon => Some(1),
            Multitalented => Some(2),
            CombatFlexibility | ImprovedFlexibilityFirst => Some(8),
            ImprovedFlexibilitySecond => Some(14),
            AdoptedAncestry | ElfAtavism => None,
        }
    }
    pub fn field(self) -> &'static str {
        match self {
            CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => DESCRIPTION,
            _ => "/system/rules/0",
        }
    }
}

struct Review {
    key: &'static str,
    pool: Pool,
    level: u8,
    category: Category,
    // SHA-256 over the full authored description, including qualifying clauses.
    description: &'static str,
}
const REVIEWED: &[Review] = &[
    Review {
        key: "feats-srd:D3SuA5MaKucO1flE",
        pool: GeneralTraining,
        level: 1,
        category: Category::Ancestry,
        description: "00f7bd66a30cb92554be005081de59e5d8af61a59188ca46816aaabec27081c5",
    },
    Review {
        key: "feats-srd:PodajLVxqYSAqVox",
        pool: NaturalAmbition,
        level: 1,
        category: Category::Ancestry,
        description: "c7aeb246265c5d540456ee4b8d71e13e6385afa4fb54bdc447a66706181b9249",
    },
    Review {
        key: "feats-srd:m7KjpkAAh9PptJsY",
        pool: AncestralParagon,
        level: 3,
        category: Category::General,
        description: "798c7e5adbc1c40c32ee5d4d53aa953f4ca66b5fa980d97fdc42791efbfa4d91",
    },
    Review {
        key: "feats-srd:ihN8gkHSdPG9Trte",
        pool: AdoptedAncestry,
        level: 1,
        category: Category::General,
        description: "5ec9f0f3a4af14fa30fe0806840121d3cf20af944b927d5331f9df3fd13843ff",
    },
    Review {
        key: "feats-srd:7BVl9lFf0wuTjBgM",
        pool: ElfAtavism,
        level: 1,
        category: Category::Ancestry,
        description: "2df961c8bde5a7d5db1e78cdf5476f52075f6540ef00174649d5afd504bc68d0",
    },
    Review {
        key: "feats-srd:C80vQCKQBGRaqcmq",
        pool: Multitalented,
        level: 9,
        category: Category::Ancestry,
        description: "970c39332c6c8ab28c8e5953571e8185b00f9e529ae5f95facf0c0501e9792f1",
    },
    Review {
        key: "classfeatures:8g6HzARbhfcgilP8",
        pool: CombatFlexibility,
        level: 9,
        category: Category::Classfeature,
        description: "168157ab99e87e8c718f079a9510b310af6797d050ebb15b7bccdac70b3b6a1a",
    },
    Review {
        key: "classfeatures:W2rwudMNcAxs8VoX",
        pool: ImprovedFlexibilityFirst,
        level: 15,
        category: Category::Classfeature,
        description: "aded93d27deb1ea9d09baed933d48977689d004008eeabe1321ce7382b2c4f28",
    },
];

pub fn providers() -> impl Iterator<Item = &'static str> {
    REVIEWED.iter().map(|entry| entry.key)
}

pub fn checked(source: &SourceBackedRecord) -> Option<(Pool, u8)> {
    let key = source.key().to_string();
    let entry = REVIEWED.iter().find(|review| review.key == key)?;
    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(source.source())
    else {
        return None;
    };
    let description = source
        .authored_content_at(&SourceContentLocator {
            record: source.key().clone(),
            owners: vec![],
            field: DESCRIPTION.into(),
        })
        .value()?;
    if feat.system.as_value()?.category.as_value() != Some(&entry.category)
        || feat_facts(source)?.0 != entry.level
        || format!("{:x}", Sha256::digest(description.as_bytes())) != entry.description
    {
        return None;
    }
    let rules = rules(item)?;
    let verified = match entry.pool {
        CombatFlexibility | ImprovedFlexibilityFirst => {
            rules.is_empty() && item.traits().value()?.iter().any(|t| t == "fighter")
        }
        _ => checked_selection(entry.pool, &rules)?,
    };
    verified.then_some((entry.pool, entry.level))
}

/// Shared by declaration verification and candidate membership.
const EXCLUDED_CLASS_FEATS: &[&str] = &[
    "animal-companion",
    "animal-companion-druid",
    "bardic-lore",
    "fire-lung",
    "lingering-composition",
    "leshy-familiar",
    "martial-performance",
    "shore-step",
    "steadying-stone",
    "storm-born",
    "versatile-performance",
    "untamed-form",
];

/// Foundry tests the item slug, which may differ from its display name.
pub fn allowed_by_ambition_slug(source: &SourceBackedRecord) -> bool {
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(source.source())
    else {
        return false;
    };
    feat.system
        .as_value()
        .and_then(|system| item_slug(&system.slug, &feat.name))
        .is_some_and(|slug| {
            !slug.trim().is_empty() && !EXCLUDED_CLASS_FEATS.contains(&slug.as_str())
        })
}

fn item_slug(slug: &SourcePresence<String>, name: &SourcePresence<String>) -> Option<String> {
    match slug {
        SourcePresence::Value(slug) => Some(slug.clone()),
        SourcePresence::Missing | SourcePresence::Null => {
            Some(crate::source_record::foundry_slug(name.as_value()?))
        }
        _ => None,
    }
}

fn strings(terms: &[PredicateStatement], expected: &[&str]) -> bool {
    terms
        .iter()
        .map(|t| match t {
            PredicateStatement::String(s) => Some(s.as_str()),
            _ => None,
        })
        .eq(expected.iter().copied().map(Some))
}
fn negated(term: &PredicateStatement, name: &str) -> bool {
    matches!(term, PredicateStatement::Negation(n) if n.additional_fields.fields().is_empty()
        && matches!(n.not.as_value(), Some(PredicateStatement::String(s)) if s == name))
}

fn checked_selection(pool: Pool, rules: &[RuleSource]) -> Option<bool> {
    let (item_type, flag, prompt) = match pool {
        GeneralTraining => (ItemType::Feat, "feat", "GeneralTraining.Prompt"),
        NaturalAmbition => (
            ItemType::Feat,
            "naturalAmbition",
            "Prompt.LevelOneClassFeat",
        ),
        AncestralParagon => (
            ItemType::Feat,
            "ancestralParagon",
            "AncestralParagon.Prompt",
        ),
        AdoptedAncestry => (ItemType::Ancestry, "ancestry", "AdoptedAncestry.Prompt"),
        ElfAtavism => (ItemType::Heritage, "heritage", "Elf.Atavism.Prompt"),
        Multitalented => (ItemType::Feat, "multitalented", "Multitalented.Prompt"),
        _ => return None,
    };
    let RuleSource::ChoiceSet(choice) = rules.first()? else {
        return None;
    };
    let ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
        return None;
    };
    if !pending_choice(choice)
        || choice.flag.as_value()?.as_str() != flag
        || choice.prompt.as_value()? != &format!("PF2E.SpecificRule.{prompt}")
        || query.item_type.as_value() != Some(&item_type)
        || !matches!(query.pack, SourcePresence::Missing)
        || !query.additional_fields.fields().is_empty()
        || !choice.additional_fields.fields().is_empty()
        || (query.slugs_as_values.as_value() == Some(&true)) != (pool == AdoptedAncestry)
    {
        return None;
    }
    let terms = query.filter.as_value()?.as_slice();
    if pool == AdoptedAncestry {
        let [
            _,
            RuleSource::ActiveEffectLike(a),
            RuleSource::ActiveEffectLike(b),
        ] = rules
        else {
            return None;
        };
        return Some(
            terms.len() == 1 && negated(&terms[0], "item:slug:{actor|system.details.ancestry.trait}")
            && [
                (a, Mode::Override, "system.details.ancestry.adopted"),
                (b, Mode::Add, "system.details.ancestry.countsAs"),
            ].into_iter().all(|(r, mode, path)| {
                unconditional(&r.ignored, &r.predicate, &r.requires_equipped, &r.requires_investment)
                    && r.mode.as_value() == Some(&mode)
                    && r.path.as_value().is_some_and(|p| p == path)
                    && r.additional_fields.fields().is_empty()
                    && matches!(r.value.as_value(), Some(JSONValue::String(s)) if s == "{item|flags.system.rulesSelections.ancestry}")
            })
        );
    }
    let [_, RuleSource::GrantItem(grant)] = rules else {
        return None;
    };
    if !selected_grant(rules, flag)
        || grant.in_memory_only.as_value() == Some(&true)
        || grant.reevaluate_on_update.as_value() == Some(&true)
        || !grant.additional_fields.fields().is_empty()
        || (pool == ElfAtavism && grant.allow_duplicate.as_value() != Some(&false))
    {
        return None;
    }
    use PredicateStatement::{Disjunction, JointDenial};
    Some(match pool {
        GeneralTraining => strings(terms, &["item:level:1", "item:trait:general"]),
        Multitalented => strings(
            terms,
            &[
                "item:level:2",
                "item:category:class",
                "item:trait:dedication",
                "item:trait:multiclass",
            ],
        ),
        ElfAtavism => strings(terms, &["item:ancestry:elf"]),
        NaturalAmbition => {
            let [level, category, class, Disjunction(or), JointDenial(nor)] = terms else {
                return None;
            };
            let [feature, restriction] = or.or.as_value()?.as_slice() else {
                return None;
            };
            strings(
                &[level.clone(), category.clone(), class.clone()],
                &[
                    "item:level:1",
                    "item:category:class",
                    "item:trait:{actor|system.details.class.trait}",
                ],
            ) && matches!(feature, PredicateStatement::String(s) if s == "feature:dragon-instinct")
                && negated(restriction, "item:draconic-arrogance")
                && nor
                    .nor
                    .as_value()?
                    .iter()
                    .map(|term| match term {
                        PredicateStatement::String(s) => s.strip_prefix("item:"),
                        _ => None,
                    })
                    .eq(EXCLUDED_CLASS_FEATS.iter().copied().map(Some))
        }
        AncestralParagon => {
            let [level, category, Disjunction(or), exclude] = terms else {
                return None;
            };
            strings(
                &[level.clone(), category.clone()],
                &["item:level:1", "item:category:ancestry"],
            ) && negated(exclude, "item:trait:lineage")
                && strings(
                    or.or.as_value()?,
                    &[
                        "item:tag:universal",
                        "item:trait:{actor|system.details.ancestry.trait}",
                        "item:trait:{actor|system.details.ancestry.adopted}",
                        "item:trait:{actor|system.details.ancestry.versatile}",
                        "item:trait:{actor|system.details.heritage.trait}",
                        "item:trait:ancestry",
                    ],
                )
        }
        _ => false,
    })
}

/// The universal tag is independent of ancestry and heritage traits.
pub fn universal(source: &SourceBackedRecord) -> bool {
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(source.source())
    else {
        return false;
    };
    feat.system
        .as_value()
        .and_then(|s| s.traits.as_value())
        .and_then(|t| t.other_tags.as_value())
        .is_some_and(|tags| tags.iter().any(|tag| tag == "universal"))
}

/// A versatile heritage contributes its own recognized ancestry slug, not
/// incidental creature traits such as amphibious or oni.
pub fn heritage_trait(source: &SourceBackedRecord) -> Option<String> {
    let SourceNodeView::Item(ItemSourceView::HeritageSource(heritage)) =
        SourceNodeView::from(source.source())
    else {
        return None;
    };
    let slug = item_slug(&heritage.system.as_value()?.slug, &heritage.name)?;
    atlas_foundry_model::generated::trait_definition(&slug)?
        .catalogs
        .contains(&"ancestryTraits")
        .then_some(slug)
}
