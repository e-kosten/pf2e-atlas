//! Reviewed choice domains. A provider describes a pool, never a character's choice.
//! Validate both the written restrictions and the selected item consumer. If
//! either changes, withdraw the offer until the new source has been reviewed.
use super::*;
use crate::source_record::class_choices::{pending_choice, selected_grant, unconditional};
use atlas_foundry_model::generated::{
    ChoiceSetPackQueryItemType as ItemType, FeatSystemSourceCategory as Category, JSONValue,
    SourceFromSchemaAELikeSchemaMode as Mode,
};
use sha2::{Digest, Sha256};

pub use super::super::outcomes::admission::Pool;
use super::super::outcomes::{CATALOG, admission::Selection};
use Pool::*;

/// Consequences of an already verified selector. Repeated candidate rows
/// share the same policy, including the exact evidence for the slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionTerms {
    pub maximum: Option<u8>,
    pub restrictions: SelectionRestrictions,
    pub witnesses: Vec<String>,
    pub offered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionRestrictions {
    General {
        distinct_on_repeat: bool,
    },
    OwnClass,
    Ancestry,
    Adopted {
        requires_gm_ruling: bool,
    },
    Elf {
        requires_existing_features: bool,
    },
    Dedication {
        waive_prior_archetype_lock: bool,
        waive_attributes_if_aiuvarin: bool,
    },
    Daily {
        pick: u8,
        may_use_first_pick: bool,
        expires_at_next_daily_preparations: bool,
    },
}

impl Pool {
    pub fn mechanism(self, level: u8) -> AccessMechanism {
        use SelectionRestrictions as R;
        let restrictions = match self {
            GeneralTraining => R::General {
                distinct_on_repeat: true,
            },
            NaturalAmbition => R::OwnClass,
            AncestralParagon => R::Ancestry,
            AdoptedAncestry => R::Adopted {
                requires_gm_ruling: true,
            },
            ElfAtavism => R::Elf {
                requires_existing_features: true,
            },
            Multitalented => R::Dedication {
                waive_prior_archetype_lock: true,
                waive_attributes_if_aiuvarin: true,
            },
            CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => R::Daily {
                pick: if self == ImprovedFlexibilitySecond {
                    2
                } else {
                    1
                },
                may_use_first_pick: self == ImprovedFlexibilitySecond,
                expires_at_next_daily_preparations: true,
            },
        };
        let witnesses = match self {
            CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => Vec::new(),
            AdoptedAncestry => vec![
                DESCRIPTION.into(),
                "/system/rules/1".into(),
                "/system/rules/2".into(),
            ],
            _ => vec![DESCRIPTION.into(), "/system/rules/1/uuid".into()],
        };
        AccessMechanism::Selectable {
            level,
            pool: self,
            terms: SelectionTerms {
                maximum: self.maximum_level(),
                restrictions,
                witnesses,
                offered: self != AdoptedAncestry,
            },
        }
    }
}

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

fn selection(key: &RecordKey) -> Option<&'static Selection> {
    CATALOG.as_ref().ok()?.get(key)?.selection.as_ref()
}

pub fn checked(inputs: &crate::progression::RuleInputs<'_>) -> Option<(Pool, u8)> {
    let source = inputs.record;
    let entry = selection(source.key())?;
    let category = match entry.pool {
        GeneralTraining | NaturalAmbition | ElfAtavism | Multitalented => Category::Ancestry,
        AdoptedAncestry | AncestralParagon => Category::General,
        CombatFlexibility | ImprovedFlexibilityFirst => Category::Classfeature,
        ImprovedFlexibilitySecond => return None,
    };
    let feat = feat_source(source)?;
    let item = ItemSourceView::FeatSource(feat);
    let system = feat.system.as_value()?;
    let description = description_text(source)?;
    if system.category.as_value() != Some(&category)
        || feat_level(system)? != entry.level
        || system.traits.as_value()?.value.as_value().is_none()
        || format!("{:x}", Sha256::digest(description.as_bytes())) != entry.description
    {
        return None;
    }
    item.rules().value()?;
    let rules = inputs.slots.as_slice();
    let verified = match entry.pool {
        CombatFlexibility | ImprovedFlexibilityFirst => {
            rules.is_empty() && item.traits().value()?.iter().any(|t| t == "fighter")
        }
        _ => checked_selection(entry.pool, rules)?,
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
fn allowed_by_ambition_slug(source: &SourceBackedRecord) -> bool {
    feat_source(source)
        .and_then(|feat| item_slug(&feat.system.as_value()?.slug, &feat.name))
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

fn checked_selection(pool: Pool, rules: &[Option<RuleSource>]) -> Option<bool> {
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
    let RuleSource::ChoiceSet(choice) = rules.first()?.as_ref()? else {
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
            Some(RuleSource::ActiveEffectLike(a)),
            Some(RuleSource::ActiveEffectLike(b)),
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
    let [_, Some(RuleSource::GrantItem(grant))] = rules else {
        return None;
    };
    if !selected_grant(rules.iter().flatten(), flag)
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
fn universal(source: &SourceBackedRecord) -> bool {
    feat_source(source)
        .and_then(|feat| feat.system.as_value())
        .and_then(|s| s.traits.as_value())
        .and_then(|t| t.other_tags.as_value())
        .is_some_and(|tags| tags.iter().any(|tag| tag == "universal"))
}

/// A versatile heritage contributes its own recognized ancestry slug, not
/// incidental creature traits such as amphibious or oni.
fn heritage_trait(source: &SourceBackedRecord) -> Option<String> {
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

/// The candidate properties not supplied by the common level, category and
/// trait indexes. A property alone neither offers a feat nor proves eligibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MembershipTerms {
    AllowedAmbitionSlug,
    UniversalAncestry,
    HeritageTrait { slug: String },
}

pub fn membership_terms(source: &SourceBackedRecord) -> Option<MembershipTerms> {
    if let Some(slug) = heritage_trait(source) {
        return Some(MembershipTerms::HeritageTrait { slug });
    }
    let system = feat_source(source)?.system.as_value()?;
    if feat_level(system)? != 1 {
        return None;
    }
    match system.category.as_value()? {
        Category::Class if allowed_by_ambition_slug(source) => {
            Some(MembershipTerms::AllowedAmbitionSlug)
        }
        Category::Ancestry if universal(source) => Some(MembershipTerms::UniversalAncestry),
        _ => None,
    }
}
