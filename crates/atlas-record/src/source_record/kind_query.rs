//! Character creation and other kind-specific authored query facts.
use super::{
    FieldAvailability, ItemSourceView, SourceContentOutcome, SourceContentRole,
    SourceContentStatus, SourceFieldView, SourceNodeView,
};
use crate::source_content::{ContentInteractionKind, ContentVisibilityRule};

use atlas_foundry_model::{ActorSourcePF2e, SourceValue, generated::*};
use serde::{Deserialize, de::value::StrDeserializer};
use serde_json::Number;

type Attribute = PhysicalSystemSourceApexAttribute;

const ATTRIBUTES: [Attribute; 6] = [
    Attribute::Str,
    Attribute::Dex,
    Attribute::Con,
    Attribute::Int,
    Attribute::Wis,
    Attribute::Cha,
];

pub struct AttributeSlotFacts<'a> {
    pub restricted: SourceFieldView<'a, Vec<Attribute>>,
    pub has_free: SourceFieldView<'a, bool>,
}

fn slot_facts<'a>(
    slots: SourceFieldView<'a, &'a [(String, SourceFromSchemaAttributeSlotSchema)]>,
) -> AttributeSlotFacts<'a> {
    let SourceFieldView::Value(slots) = slots else {
        return AttributeSlotFacts {
            restricted: slots.map(|_| Vec::new()),
            has_free: slots.map(|_| false),
        };
    };
    let mut restricted = Vec::new();
    let mut has_free = false;
    let mut unavailable = SourceFieldView::Value(());
    for (_, slot) in slots {
        match SourceFieldView::from(&slot.value) {
            SourceFieldView::Value(values) if ATTRIBUTES.iter().all(|a| values.contains(a)) => {
                has_free = true;
            }
            SourceFieldView::Value(values) => {
                for &attribute in values {
                    if !restricted.contains(&attribute) {
                        restricted.push(attribute);
                    }
                }
            }
            other if unavailable.value().is_some() => unavailable = other.map(|_| ()),
            _ => {}
        }
    }
    AttributeSlotFacts {
        restricted: unavailable.map(|()| restricted),
        has_free: if has_free {
            SourceFieldView::Value(true)
        } else {
            unavailable.map(|()| false)
        },
    }
}

fn skill_slug(value: &str) -> Option<SkillSlug> {
    SkillSlug::deserialize(StrDeserializer::<serde::de::value::Error>::new(value)).ok()
}

pub(super) fn skill_binding(path: &str) -> Option<(&str, bool)> {
    let reference = crate::progression::PromptRef::skill_path(path)?;
    matches!(reference.member, None | Some("skill"))
        .then_some((reference.flag, reference.member.is_some()))
}

pub(super) fn choice_skill(value: &StringOrNumberOrObject, nested: bool) -> Option<SkillSlug> {
    match (value, nested) {
        (StringOrNumberOrObject::String(skill), false) => skill_slug(skill),
        (StringOrNumberOrObject::Object(SourceValue::Object(object)), true) => {
            let mut values = object.fields().iter().filter(|(key, _)| key == "skill");
            match (values.next(), values.next()) {
                (Some((_, SourceValue::String(skill))), None) => skill_slug(skill),
                _ => None,
            }
        }
        _ => None,
    }
}

pub const PROFICIENCY_RANKS: [&str; 5] = ["untrained", "trained", "expert", "master", "legendary"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellRange {
    pub touch: bool,
    pub feet: Option<i64>,
}

fn parse_spell_range(value: &str) -> Option<SpellRange> {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized == "touch" {
        return Some(SpellRange {
            touch: true,
            feet: None,
        });
    }
    let (distance, touch) = normalized
        .strip_prefix("touch or ")
        .map_or((normalized.as_str(), false), |distance| (distance, true));
    let (amount, unit) = distance.split_once(' ')?;
    let mut groups = amount.split(',');
    let first = groups.next()?;
    if first.is_empty()
        || !first.bytes().all(|c| c.is_ascii_digit())
        || amount.contains(',')
            && (first.len() > 3
                || groups
                    .any(|group| group.len() != 3 || !group.bytes().all(|c| c.is_ascii_digit())))
    {
        return None;
    }
    let amount = amount.replace(',', "").parse::<i64>().ok()?;
    let feet = match unit {
        "foot" | "feet" => amount,
        "mile" | "miles" => amount.checked_mul(5280)?,
        _ => return None,
    };
    (feet > 0).then_some(SpellRange {
        touch,
        feet: Some(feet),
    })
}

macro_rules! item_fact {
    ($name:ident, $family:ident, $return:ty, $system:ident => $value:expr) => {
        pub fn $name(self) -> SourceFieldView<'a, $return> {
            let Self::$family(source) = self else {
                return SourceFieldView::NotApplicable;
            };
            SourceFieldView::from(&source.system).and_then(|$system| $value)
        }
    };
}

impl<'a> ItemSourceView<'a> {
    pub fn background_boosts(self) -> AttributeSlotFacts<'a> {
        let slots = match self {
            Self::BackgroundSource(source) => SourceFieldView::from(&source.system)
                .and_then(|system| (&system.boosts).into())
                .map(|boosts| boosts.indexed_fields.entries.as_slice()),
            _ => SourceFieldView::NotApplicable,
        };
        slot_facts(slots)
    }

    item_fact!(ancestry_vision, AncestrySource, &'a AncestryVision, system => (&system.vision).into());
    item_fact!(ancestry_land_speed, AncestrySource, &'a Number, system => (&system.speed).into());
    item_fact!(ancestry_starting_hp, AncestrySource, &'a Number, system => (&system.hp).into());

    pub fn ancestry_default_attributes(self, flaws: bool) -> SourceFieldView<'a, Vec<Attribute>> {
        let Self::AncestrySource(source) = self else {
            return SourceFieldView::NotApplicable;
        };
        let slots = SourceFieldView::from(&source.system)
            .and_then(|system| {
                if flaws {
                    (&system.flaws).into()
                } else {
                    (&system.boosts).into()
                }
            })
            .map(|slots| slots.entries.as_slice());
        slot_facts(slots).restricted
    }

    item_fact!(deity_category, DeitySource, &'a DeityCategory, system => (&system.category).into());
    item_fact!(deity_skills, DeitySource, &'a Vec<SkillSlug>, system => (&system.skill).into());
    item_fact!(deity_weapons, DeitySource, &'a DeitySystemSourceWeapons, system => (&system.weapons).into());

    item_fact!(deity_sanctification_requirement, DeitySource, &'static str, system =>
        match SourceFieldView::from(&system.sanctification) {
            SourceFieldView::Null => SourceFieldView::Value("none"),
            value => value.and_then(|value| SourceFieldView::from(&value.modal)).map(|modal| match modal {
                DeitySanctificationModal::Can => "optional",
                DeitySanctificationModal::Must => "required",
            }),
        }
    );
    item_fact!(deity_sanctification_options, DeitySource, &'a [Sanctification], system =>
        match SourceFieldView::from(&system.sanctification) {
            SourceFieldView::Null => SourceFieldView::Value(&[] as &[Sanctification]),
            value => value.and_then(|value| SourceFieldView::from(&value.what)).map(Vec::as_slice),
        }
    );
    item_fact!(spell_cast_range, SpellSource, SpellRange, system =>
        SourceFieldView::from(&system.range).and_then(|range| SourceFieldView::from(&range.value))
            .and_then(|value| match parse_spell_range(value) {
                Some(range) => SourceFieldView::Value(range),
                None if value.trim().is_empty() => SourceFieldView::Missing,
                None => SourceFieldView::ProjectionInvalid {
                    source_path: "/system/range/value",
                    reason: "Cast range is not an explicit distance or touch range",
                },
            })
    );
}

pub fn hazard_disable_skills<'a>(
    source: SourceNodeView<'a>,
    content: &[SourceContentOutcome],
) -> SourceFieldView<'a, Vec<SkillSlug>> {
    let SourceNodeView::Actor(ActorSourcePF2e::HazardSource(hazard)) = source else {
        return SourceFieldView::NotApplicable;
    };
    SourceFieldView::from(&hazard.system)
        .and_then(|system| SourceFieldView::from(&system.details))
        .and_then(|details| SourceFieldView::from(&details.disable))
        .and_then(|authored| {
            let outcome = content.iter().find(|outcome| {
                outcome.role == SourceContentRole::Disable
                    && outcome.locator().owners.is_empty()
                    && outcome.locator().field == "/system/details/disable"
                    && outcome.visibility == ContentVisibilityRule::All
                    && outcome.visibility_availability == FieldAvailability::Value
            });
            match outcome.map(|outcome| &outcome.status) {
                Some(SourceContentStatus::Prepared(prepared)) => SourceFieldView::Value(
                    prepared
                        .interactions
                        .iter()
                        .filter_map(|interaction| match &interaction.kind {
                            ContentInteractionKind::Check {
                                statistic: Some(statistic),
                                ..
                            } => Some(statistic.as_str()),
                            _ => None,
                        })
                        .flat_map(|statistic| statistic.split(','))
                        .filter_map(|skill| skill_slug(skill.trim()))
                        .collect(),
                ),
                Some(
                    SourceContentStatus::PreparationFailed { .. }
                    | SourceContentStatus::UnsupportedFormat { .. },
                ) => SourceFieldView::ProjectionInvalid {
                    source_path: "/system/details/disable",
                    reason: "Disable check preparation failed",
                },
                Some(SourceContentStatus::FormatUnavailable { availability, .. }) => {
                    match availability {
                        FieldAvailability::Null => SourceFieldView::Null,
                        FieldAvailability::Invalid { .. } => SourceFieldView::ProjectionInvalid {
                            source_path: "/system/details/disable",
                            reason: "Disable check format is unavailable",
                        },
                        FieldAvailability::NotApplicable => SourceFieldView::NotApplicable,
                        _ => SourceFieldView::Missing,
                    }
                }
                None if authored.trim().is_empty() => SourceFieldView::Value(Vec::new()),
                None => SourceFieldView::Missing,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_explicit_casting_ranges() {
        for (text, touch, feet) in [
            ("Touch", true, None),
            (" 30 feet ", false, Some(30)),
            ("1 mile", false, Some(5280)),
            ("1,000 feet", false, Some(1000)),
            ("touch or 30 feet", true, Some(30)),
        ] {
            assert_eq!(
                parse_spell_range(text),
                Some(SpellRange { touch, feet }),
                "{text}"
            );
        }
        for text in [
            "",
            "self",
            "varies",
            "30",
            "30 feet (burst only)",
            "30-foot emanation",
            "1,2 feet",
            "0 feet",
        ] {
            assert_eq!(parse_spell_range(text), None, "{text}");
        }
    }
}
