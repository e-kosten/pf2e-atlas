//! The roster includes source declarations even where a receipt cannot be
//! proven. Confirmed grants supply levels and earned ranks via exact addresses.
use super::{CLASSES, Chapter, ClassChoice, ClassPreparation, SpellLists};
use crate::{
    progression::{
        CreationInput, ProficiencyLink, access::checked_class_grant_level, awards::GrantPart,
    },
    source_record::{
        FieldAvailability, ItemSourceView, SourceBackedRecord, SourceContentOutcome,
        SourceFieldView as Field, SourceNodeView, class_choices::class_firearms_and_crossbows,
    },
};
use atlas_domain::{
    Effect, EffectAddress, ProficiencyState, ProficiencySubject, QueryFieldState, ReceiptLane,
    RecordKey,
};
use atlas_foundry_model::generated::ClassSystemSourceAncestryFeatLevelsSourceFromSchema as Schedule;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassField<T> {
    pub state: QueryFieldState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
}

impl<T> From<Field<'_, T>> for ClassField<T> {
    fn from(field: Field<'_, T>) -> Self {
        let state = match field.availability() {
            FieldAvailability::Value => QueryFieldState::Value,
            FieldAvailability::Missing => QueryFieldState::Missing,
            FieldAvailability::Null => QueryFieldState::Null,
            FieldAvailability::Invalid { .. } => QueryFieldState::Invalid,
            FieldAvailability::NotApplicable => QueryFieldState::NotApplicable,
        };
        Self {
            state,
            value: field.value(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassFeatureRole {
    Listed,
    Choice,
    DoctrineBenefit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassFeature {
    pub field: String,
    pub name: ClassField<String>,
    pub uuid: ClassField<String>,
    pub target: Option<RecordKey>,
    pub level: ClassField<Number>,
    pub role: ClassFeatureRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt: Option<EffectAddress>,
}

#[derive(Clone)]
pub(crate) struct ClassSlot {
    pub target: RecordKey,
    pub field: String,
    pub level: Option<u8>,
}

#[derive(Serialize, Deserialize)]
pub struct ClassSchedule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_rule: Option<crate::progression::feat_slots::SkillRule>,
    /// Only a reviewed class can supply native feat pools and scheduled awards.
    pub slug: Option<String>,
    #[serde(skip)]
    pub(crate) slots: Vec<ClassSlot>,
    pub features: ClassField<Vec<ClassFeature>>,
    pub ancestry_levels: ClassField<Vec<u8>>,
    pub feat_levels: ClassField<Vec<u8>>,
    pub general_levels: ClassField<Vec<u8>>,
    pub skill_levels: ClassField<Vec<u8>>,
    pub increase_levels: ClassField<Vec<u8>>,
    pub hit_points: ClassField<Number>,
    pub skills: ClassField<Vec<String>>,
    pub additional_skills: ClassField<Number>,
    pub skill_choices: Option<Vec<String>>,
    pub weapon_group: ClassField<String>,
    pub weapon_rank: ClassField<u8>,
    pub weapons: Vec<(String, u8)>,
    // Keep source order without repeating the indexed attributes.
    pub key_order: Vec<usize>,
    #[serde(skip)]
    pub key_attributes: Option<ClassField<Vec<String>>>,
    // Indexed categories and earned ranks populate this map on retrieval.
    pub ranks: BTreeMap<String, ClassField<u8>>,
    pub earned: BTreeMap<String, EffectAddress>,
    pub chapter: Option<Chapter>,
    pub key_choice: Option<ClassChoice>,
    pub starting_skill: Option<ClassChoice>,
    pub class_dc: Option<u8>,
    pub casting_choice: Option<ClassChoice>,
    pub doctrine: Option<ClassChoice>,
    pub spell_lists: Option<SpellLists>,
    pub casting: super::ClassCastingEvidence,
}

fn levels(field: Field<'_, &Schedule>) -> ClassField<Vec<u8>> {
    field
        .and_then(|v| Field::from(&v.value))
        .and_then(|values| {
            values
                .iter()
                .map(|n| u8::try_from(n.as_u64()?).ok())
                .collect::<Option<Vec<_>>>()
                .map_or(
                    Field::ProjectionInvalid {
                        source_path: "/system",
                        reason: "Invalid advancement level",
                    },
                    Field::Value,
                )
        })
        .into()
}
fn tokens(values: &[impl Serialize]) -> Vec<String> {
    values
        .iter()
        .filter_map(|v| serde_json::to_value(v).ok()?.as_str().map(str::to_owned))
        .collect()
}

/// One verified class roster supplies the scheduled receipts, class options
/// and downstream opportunities. An authored row can still be displayed when
/// its source or resolution is insufficient to grant the feature.
pub(crate) fn checked_slots(
    source: &SourceBackedRecord,
    hash: &str,
    links: &[ProficiencyLink],
) -> Vec<ClassSlot> {
    if !CLASSES.iter().any(|c| {
        source.key().pack().as_str() == "classes"
            && c.id == source.key().id().as_str()
            && c.sha256 == hash
    }) {
        return vec![];
    }
    links
        .iter()
        .filter(|l| l.occurrence.is_none())
        .filter_map(|link| {
            let level = checked_class_grant_level(source, &link.field, &link.authored)?;
            if links
                .iter()
                .filter(|l| l.field == link.field && l.occurrence.is_none())
                .count()
                != 1
            {
                return None;
            }
            Some(ClassSlot {
                target: link.target.clone()?,
                field: link.field.clone(),
                level,
            })
        })
        .collect()
}

impl ClassPreparation {
    pub fn observe_slots(
        &mut self,
        source: &SourceBackedRecord,
        hash: &str,
        links: &[ProficiencyLink],
    ) {
        let slots = checked_slots(source, hash, links);
        self.slots.insert(source.key().clone(), slots);
    }

    /// A repeated slot does not establish a single route-independent date.
    pub fn opportunities(&self) -> BTreeMap<RecordKey, Option<u8>> {
        let mut dates = BTreeMap::new();
        for slot in self.slots.values().flatten() {
            dates
                .entry(slot.target.clone())
                .and_modify(|date| *date = None)
                .or_insert(slot.level);
        }
        dates
    }

    pub fn schedule(
        &self,
        rules: &crate::progression::RuleInputs<'_>,
        hash: &str,
        input: &CreationInput<'_>,
        links: &[ProficiencyLink],
        content: &[SourceContentOutcome],
        grants: Option<&[atlas_domain::Grant]>,
    ) -> Option<ClassSchedule> {
        let source = rules.record;
        let SourceNodeView::Item(ItemSourceView::ClassSource(class)) =
            SourceNodeView::from(source.source())
        else {
            return None;
        };
        let origin = CLASSES.iter().find(|class| {
            source.key().pack().as_str() == "classes" && class.id == source.key().id().as_str()
        });
        let verified = origin.filter(|class| grants.is_some() && class.sha256 == hash);
        let slug = verified.map(|class| class.slug);
        let system = Field::from(&class.system);
        let slots = verified
            .and_then(|_| self.slots.get(source.key()))
            .cloned()
            .unwrap_or_default();
        let features = system.and_then(|s| Field::from(&s.items)).map(|items| {
            items
                .entries
                .iter()
                .map(|(id, feature)| {
                    let field = format!(
                        "/system/items/{}/uuid",
                        id.replace('~', "~0").replace('/', "~1")
                    );
                    let uuid = Field::from(&feature.uuid);
                    let mut candidates = links.iter().filter(|link| {
                        link.field == field
                            && link.occurrence.is_none()
                            && Some(&link.authored) == uuid.value()
                    });
                    let target = candidates
                        .next()
                        .filter(|_| candidates.next().is_none())
                        .and_then(|link| link.target.clone());
                    ClassFeature {
                        field,
                        name: Field::from(&feature.name).map(Clone::clone).into(),
                        uuid: uuid.map(Clone::clone).into(),
                        level: Field::from(&feature.level).map(Clone::clone).into(),
                        target,
                        role: ClassFeatureRole::Listed,
                        receipt: None,
                    }
                })
                .collect::<Vec<_>>()
        });
        let ranks = input
            .class_ranks
            .iter()
            .filter(|(_, subject, _)| !matches!(subject, ProficiencySubject::ClassCategory { .. }))
            .map(|(path, _, value)| {
                (
                    (*path).to_owned(),
                    value.map(ProficiencyState::value).into(),
                )
            })
            .collect();
        let keys = tokens(input.key_attributes.value().unwrap_or_default());
        let unique = keys.iter().collect::<BTreeSet<_>>();
        let key_order = keys
            .iter()
            .filter_map(|key| unique.iter().position(|value| *value == key))
            .collect();
        let weapons = class_firearms_and_crossbows(&rules.slots)
            .into_iter()
            .map(|(label, rank)| (label.to_owned(), rank as u8))
            .collect::<Vec<_>>();
        let redundant = slug == Some("gunslinger")
            && weapons.len() == 3
            && input.weapon_group.value().map(String::as_str)
                == Some("Simple Firearms, Martial Firearms")
            && input.weapon_group_rank.value().map(ProficiencyState::value) == Some(2);
        let mut schedule = ClassSchedule {
            skill_rule: slug.and_then(|slug| {
                self.feat_rules
                    .rule(slug, |key| slots.iter().any(|s| &s.target == key))
            }),
            slug: slug.map(str::to_owned),
            slots,
            features: features.into(),
            hit_points: system
                .and_then(|s| Field::from(&s.hp))
                .map(Clone::clone)
                .into(),
            skills: input.skills.map(tokens).into(),
            additional_skills: input.additional_skills.map(Clone::clone).into(),
            skill_choices: rules.class_skill_choice(grants),
            weapon_group: if redundant {
                Field::NotApplicable
            } else {
                input.weapon_group.map(Clone::clone)
            }
            .into(),
            weapon_rank: if redundant {
                Field::NotApplicable
            } else {
                input.weapon_group_rank.map(ProficiencyState::value)
            }
            .into(),
            weapons,
            ranks,
            key_order,
            key_attributes: None,
            earned: BTreeMap::new(),
            ancestry_levels: levels(system.and_then(|s| Field::from(&s.ancestry_feat_levels))),
            feat_levels: levels(system.and_then(|s| Field::from(&s.class_feat_levels))),
            general_levels: levels(system.and_then(|s| Field::from(&s.general_feat_levels))),
            skill_levels: levels(system.and_then(|s| Field::from(&s.skill_feat_levels))),
            increase_levels: levels(system.and_then(|s| Field::from(&s.skill_increase_levels))),
            chapter: None,
            key_choice: None,
            starting_skill: None,
            class_dc: None,
            casting_choice: None,
            doctrine: None,
            spell_lists: None,
            casting: super::ClassCastingEvidence::Unavailable,
        };
        if let Some(origin) = origin {
            self.annotate(&mut schedule, origin, content);
        }
        Some(schedule)
    }
}

impl ClassSchedule {
    pub fn casting_is_bound(&self) -> bool {
        let super::ClassCastingEvidence::Table(table) = &self.casting else {
            return true;
        };
        let bound = |key: &RecordKey| {
            self.features
                .value
                .iter()
                .flatten()
                .filter(|feature| feature.target.as_ref() == Some(key) && feature.receipt.is_some())
                .count()
                == 1
        };
        self.slug
            .as_deref()
            .and_then(super::annotations::casting_feature)
            .is_some_and(|feature| feature == table.feature.to_string())
            && self
                .chapter
                .as_ref()
                .is_some_and(|chapter| chapter.verified)
            && self.spell_lists.is_some()
            && bound(&table.feature)
            && table
                .rules
                .iter()
                .all(|(_, key)| key.pack().as_str() != "classfeatures" || bound(key))
    }

    pub fn bind(&mut self, grants: &[GrantPart]) {
        for (part, grant) in grants.iter().enumerate() {
            for (step, body) in grant.grant.steps.iter().enumerate() {
                for (effect, change) in body.effects.iter().enumerate() {
                    let address = EffectAddress(part + 1, step, effect);
                    match change {
                        Effect::Receive(receipt) if receipt.lane == ReceiptLane::Scheduled => {
                            if let Some(feature) =
                                self.features.value.iter_mut().flatten().find(|f| {
                                    f.field == receipt.field
                                        && f.target.as_ref() == Some(&receipt.target)
                                })
                            {
                                feature.receipt = Some(address);
                                if body.timing.earliest_level.is_some() {
                                    feature.level.value = None;
                                }
                            }
                        }
                        Effect::Proficiency(outcome)
                            if let Some(path) = outcome.field.strip_prefix("/system/")
                                && self.ranks.get(path).is_some_and(|state| {
                                    state.value == Some(outcome.rank.value())
                                }) =>
                        {
                            self.ranks.remove(path);
                            self.earned.insert(path.to_owned(), address);
                        }
                        _ => {}
                    }
                }
            }
        }
        if !self.casting_is_bound() {
            self.casting = super::ClassCastingEvidence::Unavailable;
        }
    }
}
