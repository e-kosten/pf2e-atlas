//! Class Read and Family share a roster with the exact checked grant addresses.
pub(crate) mod casting;
#[cfg(test)]
mod casting_tests;
pub(crate) mod spell_search;
use super::reference_profiles::attribute_label;
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::*;
use atlas_domain::{
    QueryCompare, QueryExpression, QueryFieldState, QueryLiteral, QueryPredicate, QuerySetMatch,
    RecordKey,
};
use atlas_record::progression::class_sources::{
    Chapter, ClassChoice, ClassChoiceKind, ClassFeatureRole, ClassField, ClassSchedule,
};
use atlas_record::source_content::SourceContentLocator;
use atlas_record::source_record::{class_chapter_addresses, without_standalone_reference};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest};

const RANKS: [&str; 5] = ["Untrained", "Trained", "Expert", "Master", "Legendary"];

fn invalid() -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::InternalError,
        "Incomplete published class schedule",
    )
}
fn fact<T>(field: ClassField<T>) -> FactView<T> {
    FactView {
        state: field.state,
        value: field.value,
    }
}
fn number(field: ClassField<serde_json::Number>) -> NumberFactView {
    NumberFactView {
        state: field.state,
        value: field.value,
        adjustment: None,
    }
}
fn rank(field: ClassField<u8>) -> FactView<String> {
    FactView {
        state: field.state,
        value: field.value.map(|value| RANKS[value as usize].to_owned()),
    }
}
fn attribute(value: String) -> ReferenceValueView {
    ReferenceValueView {
        label: attribute_label(&value).to_owned(),
        value,
        help: None,
    }
}
fn navigation(key: &RecordKey) -> RecordNavigationView {
    RecordNavigationView {
        record_key: key.to_string(),
        owners: vec![],
        source_fingerprint: None,
        spell_rank: None,
        field: None,
        passage: None,
    }
}
fn choice(value: &ClassChoice) -> ClassChoiceView {
    ClassChoiceView {
        label: match value.kind {
            ClassChoiceKind::DeitySkill => "One skill from your deity",
            ClassChoiceKind::WarfareLore => "Trained in Warfare Lore",
            ClassChoiceKind::OrderSkill => "One skill from your druidic order",
            ClassChoiceKind::WaySkills => "Skills from your gunslinger's way",
            ClassChoiceKind::MethodologySkills => "Skills from your methodology",
            ClassChoiceKind::MysterySkills => "Skills from your mystery",
            ClassChoiceKind::RacketSkills => "Skills from your racket",
            ClassChoiceKind::BloodlineSkills => "Skills from your bloodline",
            ClassChoiceKind::EidolonSkills => "Skills from your eidolon",
            ClassChoiceKind::StyleSkill => "One skill from your style",
            ClassChoiceKind::PatronSkill => "One skill from your patron",
            ClassChoiceKind::PatronTradition => "Tradition determined by your patron",
            ClassChoiceKind::Doctrine => "Doctrine",
            ClassChoiceKind::SubconsciousMind => "Subconscious Mind",
            ClassChoiceKind::Racket => "Rogue's Racket",
        }
        .to_owned(),
        options: value.options.iter().cloned().map(attribute).collect(),
        navigation: value.target.as_ref().map(navigation),
    }
}

pub(crate) fn profile(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
) -> AppServiceResult<Option<RecordBodyView>> {
    let Some(mut schedule) = retrieval.class_schedule(key)? else {
        return Ok(None);
    };
    let journal = schedule
        .chapter
        .as_ref()
        .map(|chapter| journal(retrieval, chapter))
        .transpose()?
        .flatten();
    let advancement = advancement(&schedule, retrieval, journal.as_ref())?;
    let spell_search = match schedule.slug.as_deref() {
        Some(slug) => spell_search::project(schedule.spell_lists, slug, retrieval)?,
        None => None,
    };
    let keys = schedule.key_attributes.ok_or_else(invalid)?;
    let mut proficiency = |name: &str| schedule.ranks.remove(name).map(rank).ok_or_else(invalid);
    Ok(Some(RecordBodyView::Class(Box::new(ClassReferenceView {
        hit_points: number(schedule.hit_points),
        standard_hit_points: schedule.slug.is_some(),
        key_attributes: FactView {
            state: keys.state,
            value: keys
                .value
                .map(|keys| keys.into_iter().map(attribute).collect()),
        },
        perception: proficiency("perception")?,
        fortitude: proficiency("savingThrows/fortitude")?,
        reflex: proficiency("savingThrows/reflex")?,
        will: proficiency("savingThrows/will")?,
        simple_weapons: proficiency("simple_weapons")?,
        martial_weapons: proficiency("martial_weapons")?,
        advanced_weapons: proficiency("advanced_weapons")?,
        unarmed: proficiency("unarmed_attacks")?,
        unarmored: proficiency("unarmored")?,
        light_armor: proficiency("light_armor")?,
        medium_armor: proficiency("medium_armor")?,
        heavy_armor: proficiency("heavy_armor")?,
        spellcasting: proficiency("spellcasting")?,
        other_weapons: fact(schedule.weapon_group),
        other_weapon_rank: rank(schedule.weapon_rank),
        trained_skills: FactView {
            state: schedule.skills.state,
            value: schedule
                .skills
                .value
                .map(|values| values.into_iter().map(skill_value).collect()),
        },
        additional_skills: number(schedule.additional_skills),
        advancement,
        key_attribute_choice: schedule.key_choice.as_ref().map(choice),
        starting_skill: schedule
            .skill_choices
            .map(|skills| ClassChoiceView {
                label: "Trained in".into(),
                options: skills.into_iter().map(skill_value).collect(),
                navigation: None,
            })
            .or_else(|| schedule.starting_skill.as_ref().map(choice)),
        casting_choice: schedule.casting_choice.as_ref().map(choice),
        class_dc: schedule
            .class_dc
            .map(|value| RANKS[value as usize].to_owned()),
        weapon_exceptions: schedule
            .weapons
            .into_iter()
            .map(|(label, rank)| ClassWeaponProficiencyView {
                label,
                rank: RANKS[rank as usize].to_owned(),
            })
            .collect(),
        journal,
        feat_search: schedule.slug.as_deref().map(feat_search),
        spell_search,
    }))))
}

pub(crate) fn advancement(
    schedule: &ClassSchedule,
    retrieval: &AtlasRetrievalService,
    source: Option<&ClassJournalView>,
) -> AppServiceResult<ClassAdvancementView> {
    let mut rows = std::collections::BTreeMap::new();
    let mut unplaced_features = vec![];
    let mut unavailable_schedules = vec![];
    let row = |level| ClassLevelView {
        level,
        features: vec![],
        choices: vec![],
    };
    let unnamed = schedule
        .features
        .value
        .iter()
        .flatten()
        .filter(|slot| slot.name.value.is_none())
        .filter_map(|slot| slot.target.clone())
        .collect::<Vec<_>>();
    let mut titles = std::collections::BTreeMap::new();
    if !unnamed.is_empty() {
        for target in retrieval
            .get_records(GetRecordsRequest {
                record_keys: &unnamed,
            })?
            .records
        {
            let summary = crate::projection::localized_summary_view(&target, retrieval);
            titles.insert(target.key, summary.title);
        }
    }
    for slot in schedule.features.value.iter().flatten() {
        let level = slot
            .level
            .value
            .as_ref()
            .and_then(|n| u8::try_from(n.as_u64()?).ok());
        let mut name = fact(slot.name.clone());
        if name.value.is_none()
            && let Some(title) = slot.target.as_ref().and_then(|key| titles.get(key))
        {
            name = FactView {
                state: QueryFieldState::Value,
                value: Some(title.clone()),
            };
        }
        let grant = ReferenceGrantView {
            name,
            target: fact(slot.uuid.clone()),
            level: number(slot.level.clone()),
            navigation: slot.target.as_ref().map(navigation),
        };
        let kind = match slot.role {
            ClassFeatureRole::Listed => ClassFeatureKind::ListedFeature,
            ClassFeatureRole::Choice => ClassFeatureKind::Choice,
            ClassFeatureRole::DoctrineBenefit => ClassFeatureKind::ChoiceBenefit,
        };
        let depends_on = if slot.role == ClassFeatureRole::DoctrineBenefit {
            schedule.doctrine.as_ref().map(choice)
        } else {
            None
        };
        let feature = ClassFeatureView {
            grant,
            kind,
            depends_on,
        };
        if let Some(level) = level {
            rows.entry(level)
                .or_insert_with(|| row(level))
                .features
                .push(feature);
        } else {
            unplaced_features.push(feature);
        }
    }
    for (kind, levels) in [
        (ClassScheduleKind::AncestryFeat, &schedule.ancestry_levels),
        (ClassScheduleKind::ClassFeat, &schedule.feat_levels),
        (ClassScheduleKind::GeneralFeat, &schedule.general_levels),
        (ClassScheduleKind::SkillFeat, &schedule.skill_levels),
        (ClassScheduleKind::SkillIncrease, &schedule.increase_levels),
    ] {
        if let Some(levels) = &levels.value {
            for &level in levels {
                let choices = &mut rows.entry(level).or_insert_with(|| row(level)).choices;
                if !choices.iter().any(|choice| choice.kind == kind) {
                    choices.push(ClassScheduleChoiceView {
                        kind,
                        search: feat_slot_search(kind, level, schedule.slug.as_deref()),
                    });
                }
            }
        } else {
            unavailable_schedules.push(ClassUnavailableScheduleView {
                kind,
                state: levels.state,
            });
        }
    }
    Ok(ClassAdvancementView {
        casting: casting::project(schedule, retrieval, source)?,
        levels: rows.into_values().collect(),
        unplaced_features,
        features_state: schedule.features.state,
        unavailable_schedules,
    })
}

pub(crate) fn origin(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
) -> AppServiceResult<Option<RecordTitleLinkView>> {
    let Some(class_key) = retrieval.class_feature_origin(key)? else {
        return Ok(None);
    };
    let classes = retrieval.get_records(GetRecordsRequest {
        record_keys: &[class_key],
    })?;
    Ok(classes.records.first().map(|class| {
        let summary = crate::projection::localized_summary_view(class, retrieval);
        RecordTitleLinkView {
            record_key: summary.record_key,
            title: summary.title,
        }
    }))
}
pub(crate) fn chapter_link(
    retrieval: &AtlasRetrievalService,
    chapter: &Chapter,
) -> RecordNavigationView {
    crate::definitions::record_navigation(
        chapter.journal.clone(),
        vec![chapter.page.clone()],
        retrieval.source_fingerprint(),
    )
}
pub(crate) fn progression_rules(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
) -> AppServiceResult<Option<RecordNavigationView>> {
    Ok(retrieval
        .class_chapter(key)?
        .as_ref()
        .map(|chapter| chapter_link(retrieval, chapter)))
}
fn journal(
    retrieval: &AtlasRetrievalService,
    chapter: &Chapter,
) -> AppServiceResult<Option<ClassJournalView>> {
    let navigation = chapter_link(retrieval, chapter);
    let locator = SourceContentLocator {
        record: chapter.journal.clone(),
        owners: vec![chapter.page.clone()],
        field: "/text/content".into(),
    };
    let fields = retrieval
        .read_attributed_content(std::slice::from_ref(&locator))?
        .content
        .fields;
    let Some(html) = fields.into_iter().next().and_then(|field| field.html) else {
        return Ok(None);
    };
    let headings = chapter
        .headings
        .iter()
        .map(|(heading, _)| heading.as_str())
        .collect::<Vec<_>>();
    let sections = chapter
        .verified
        .then(|| class_chapter_addresses(&html, locator.clone(), &headings).ok())
        .flatten();
    let landing = |passage| RecordNavigationView {
        field: Some(locator.field.clone()),
        passage: Some(passage),
        ..navigation.clone()
    };
    let (advancement, spell_slots, starting_skills, choices) =
        sections.map_or((None, None, None, vec![]), |sections| {
            let choices = sections
                .choices
                .into_iter()
                .map(|(label, address)| {
                    let feature_key = chapter
                        .headings
                        .iter()
                        .find(|(heading, _)| heading == &label)
                        .and_then(|(_, target)| target.as_ref())
                        .map(ToString::to_string);
                    ClassJournalChoiceView {
                        label,
                        feature_key,
                        landing: landing(address),
                    }
                })
                .collect();
            (
                sections.advancement.map(landing),
                sections.spell_slots.map(landing),
                sections.starting_skills.map(landing),
                choices,
            )
        });
    Ok(Some(ClassJournalView {
        navigation,
        advancement,
        spell_slots,
        starting_skills,
        choices,
    }))
}

pub(crate) fn omit_chapter_link(
    presentation: &mut RecordPresentationView,
    relationships: &[RecordRelationshipView],
) {
    let RecordBodyView::Class(view) = &presentation.body else {
        return;
    };
    let Some(chapter) = &view.journal else { return };
    let Some(reference) = relationships.iter().find(|link| {
        link.origin == "content"
            && link.source.field == "/system/description/value"
            && link.source.owners.is_empty()
            && link.destination.record_target().is_some_and(|target| {
                target.record_key == chapter.navigation.record_key
                    && target.owners == chapter.navigation.owners
            })
    }) else {
        return;
    };
    if let Some(field) = presentation
        .content
        .iter_mut()
        .find(|field| field.locator == reference.source)
        && let PreparedFieldBodyView::Html { html, .. } = &mut field.body
        && let Some(reading) =
            without_standalone_reference(html, reference.ordinal, &presentation.identity.title)
    {
        *html = reading;
    }
}
fn feat_search(slug: &str) -> ReferenceFilterActionView {
    ReferenceFilterActionView {
        label: "Browse class feats".into(),
        predicate: QueryPredicate::new(QueryExpression::AllOf {
            children: class_feat_filters(slug).into(),
        }),
    }
}

fn feat_slot_search(
    kind: ClassScheduleKind,
    level: u8,
    class_slug: Option<&str>,
) -> Option<QueryPredicate> {
    let mut children = match kind {
        ClassScheduleKind::AncestryFeat => vec![feat_kind("ancestry_feat")],
        ClassScheduleKind::ClassFeat => class_feat_filters(class_slug?).into(),
        ClassScheduleKind::GeneralFeat => vec![
            QueryPredicate::new(QueryExpression::In {
                field: "kind".into(),
                values: ["general_feat", "skill_feat"]
                    .map(|kind| QueryLiteral::String(kind.into()))
                    .into(),
            }),
            trait_filter(QuerySetMatch::IncludesAny, "general"),
        ],
        ClassScheduleKind::SkillFeat => vec![feat_kind("skill_feat")],
        ClassScheduleKind::SkillIncrease => return None,
    };
    children.push(QueryPredicate::new(QueryExpression::Compare {
        field: "level".into(),
        op: QueryCompare::Lte,
        value: QueryLiteral::Number(level.into()),
    }));
    Some(QueryPredicate::new(QueryExpression::AllOf { children }))
}

fn class_feat_filters(slug: &str) -> [QueryPredicate; 3] {
    [
        feat_kind("class_feat"),
        trait_filter(QuerySetMatch::IncludesAny, slug),
        trait_filter(QuerySetMatch::ExcludesAny, "archetype"),
    ]
}

fn feat_kind(kind: &str) -> QueryPredicate {
    QueryPredicate::new(QueryExpression::Compare {
        field: "kind".into(),
        op: QueryCompare::Eq,
        value: QueryLiteral::String(kind.into()),
    })
}

fn trait_filter(op: QuerySetMatch, name: &str) -> QueryPredicate {
    QueryPredicate::new(QueryExpression::SetMatch {
        field: "traits".into(),
        op,
        values: vec![name.into()],
    })
}

fn skill_value(value: String) -> ReferenceValueView {
    let mut label = value.clone();
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    ReferenceValueView {
        value,
        label,
        help: None,
    }
}

#[cfg(test)]
mod tests;
