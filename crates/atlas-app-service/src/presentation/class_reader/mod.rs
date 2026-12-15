//! Class reference qualifications and exact links over the current checked snapshot.
mod sources;
mod spell_search;

use super::reference_profiles::attribute_label;
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::*;
use atlas_domain::{
    OwnedContentIdentity, OwnedContentLocator, QueryCompare, QueryExpression, QueryFieldState,
    QueryLiteral, QueryPredicate, QuerySetMatch, RecordKey,
};
use atlas_record::source_content::SourceContentLocator;
use atlas_record::source_record::{
    ItemSourceView, SourceNodeView, class_chapter_addresses, class_firearms_and_crossbows,
    class_option_key_attributes, class_option_tag, class_skill_choice,
    without_standalone_reference,
};
use atlas_search::{
    AtlasRetrievalService, GetRecordRequest, GetRecordsRequest, SourceRecordDetail,
};

const DESCRIPTION_FIELD: &str = "/system/description/value";

pub(crate) fn attach(
    detail: &SourceRecordDetail,
    presentation: &mut RecordPresentationView,
    relationships: &[RecordRelationshipView],
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<()> {
    let RecordBodyView::Class(view) = &mut presentation.body else {
        return Ok(());
    };
    let SourceNodeView::Item(item) = SourceNodeView::from(detail.source.source()) else {
        return Ok(());
    };
    let key = detail.source.key();
    let origin = class_origin(key);
    let verified_class = verified_class(&detail.summary);
    if let Some(skills) = class_skill_choice(item) {
        view.starting_skill = Some(ClassChoiceView {
            label: "Trained in".into(),
            options: skills.into_iter().map(skill_value).collect(),
            navigation: None,
        });
    }
    let weapons = class_firearms_and_crossbows(item);
    if verified_class.is_some_and(|class| class.slug == "gunslinger")
        && weapons.len() == 3
        && view.other_weapons.value.as_deref() == Some("Simple Firearms, Martial Firearms")
        && view.other_weapon_rank.value.as_deref() == Some("Expert")
    {
        view.other_weapons = FactView {
            state: QueryFieldState::NotApplicable,
            value: None,
        };
        view.other_weapon_rank = FactView {
            state: QueryFieldState::NotApplicable,
            value: None,
        };
    }
    let ranks = ["Untrained", "Trained", "Expert", "Master", "Legendary"];
    view.weapon_exceptions = weapons
        .into_iter()
        .map(|(label, rank)| ClassWeaponProficiencyView {
            label: label.into(),
            rank: ranks[rank as usize].into(),
        })
        .collect();

    attach_advancement_choices(&mut view.advancement, &detail.summary);
    let Some(origin) = origin else {
        return Ok(());
    };
    let class_verified = verified_class.is_some();
    if class_verified {
        view.standard_hit_points = true;
        view.feat_search = Some(feat_search(origin.slug));
        view.spell_search = spell_search::project(view, origin.slug, retrieval)?;
        attach_key_choice(view, origin.slug, retrieval)?;
    }
    let Some((reference, navigation)) = journal_reference(relationships, origin.page) else {
        return Ok(());
    };
    let Some((locator, html)) = readable_journal(retrieval, navigation)? else {
        return Ok(());
    };
    let journal_verified = class_verified
        && retrieval
            .get_records(GetRecordsRequest {
                record_keys: std::slice::from_ref(&locator.record),
            })?
            .records
            .first()
            .is_some_and(|summary| summary.content_hash == sources::JOURNAL_SHA256);
    if journal_verified {
        add_authored_qualifications(view, origin.slug);
    }
    let headings = match origin.slug {
        "wizard" => &["Arcane Schools", "Arcane Thesis"][..],
        "psychic" => &["Subconscious Mind"][..],
        "rogue" => &["Rogue's Racket"][..],
        "cleric" => &["Doctrine"][..],
        "witch" => &["Patron"][..],
        "kineticist" => &["Kinetic Gate", "Gate Junctions"][..],
        _ => &[],
    };
    let sections = journal_verified
        .then(|| class_chapter_addresses(&html, locator.clone(), headings).ok())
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
                    let feature_name = match label.as_str() {
                        "Arcane Schools" => "Arcane School",
                        "Gate Junctions" => "Gate's Threshold",
                        _ => label.as_str(),
                    };
                    let feature_key = view.advancement.features().find_map(|feature| {
                        (feature.grant.name.value.as_deref() == Some(feature_name))
                            .then(|| {
                                feature
                                    .grant
                                    .navigation
                                    .as_ref()
                                    .map(|link| link.record_key.clone())
                            })
                            .flatten()
                    });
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
    view.journal = Some(ClassJournalView {
        navigation: navigation.clone(),
        advancement,
        spell_slots,
        starting_skills,
        choices,
    });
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
    Ok(())
}

pub(crate) fn class_for_feature(
    key: &RecordKey,
    node: SourceNodeView<'_>,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<Option<RecordTitleLinkView>> {
    use atlas_foundry_model::generated::FeatSystemSourceCategory::Classfeature;

    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) = node else {
        return Ok(None);
    };
    if item.feat_category().value() != Some(&Classfeature) {
        return Ok(None);
    }
    let classes = retrieval.declaring_classes(key)?;
    let (class_key, expected_hash) = match classes.as_slice() {
        [class] => (class.clone(), None),
        [] => {
            let Some(origin) = class_from_trait(item) else {
                return Ok(None);
            };
            (
                RecordKey::parse(&format!("classes:{}", origin.id)).map_err(|error| {
                    AppServiceError::new(AppErrorCode::InternalError, error.to_string())
                })?,
                Some(origin.sha256),
            )
        }
        _ => return Ok(None),
    };
    let classes = retrieval.get_records(GetRecordsRequest {
        record_keys: &[class_key],
    })?;
    Ok(classes
        .records
        .first()
        .filter(|class| expected_hash.is_none_or(|hash| class.content_hash == hash))
        .map(|class| {
            let summary = crate::projection::localized_summary_view(class, retrieval);
            RecordTitleLinkView {
                record_key: summary.record_key,
                title: summary.title,
            }
        }))
}

fn class_from_trait(item: ItemSourceView<'_>) -> Option<&'static sources::ClassSource> {
    let traits = item.traits().value()?;
    if traits.iter().any(|value| value == "archetype") {
        return None;
    }
    let mut classes = traits.iter().filter(|value| {
        atlas_foundry_model::generated::trait_definition(value)
            .is_some_and(|definition| definition.catalogs.contains(&"classTraits"))
    });
    let class = classes.next().filter(|_| classes.next().is_none())?;
    sources::CLASSES.iter().find(|origin| origin.slug == class)
}

fn class_origin(key: &RecordKey) -> Option<&'static sources::ClassSource> {
    sources::CLASSES
        .iter()
        .find(|origin| key.pack().as_str() == "classes" && key.id().as_str() == origin.id)
}

fn readable_journal(
    retrieval: &AtlasRetrievalService,
    navigation: &RecordNavigationView,
) -> AppServiceResult<Option<(SourceContentLocator, String)>> {
    let Ok(record) = RecordKey::parse(&navigation.record_key) else {
        return Ok(None);
    };
    let locator = SourceContentLocator {
        record,
        owners: navigation.owners.clone(),
        field: "/text/content".into(),
    };
    let selected = retrieval.read_attributed_content(std::slice::from_ref(&locator))?;
    Ok(selected
        .content
        .fields
        .into_iter()
        .next()
        .and_then(|field| field.html)
        .map(|html| (locator, html)))
}

pub(crate) fn progression_rules(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
) -> AppServiceResult<Option<RecordNavigationView>> {
    let Some(origin) = class_origin(key) else {
        return Ok(None);
    };
    let source = SourceContentLocator {
        record: key.clone(),
        owners: Vec::new(),
        field: DESCRIPTION_FIELD.into(),
    };
    let attributed = retrieval.read_attributed_content(&[source])?;
    let references = attributed
        .relationships
        .into_iter()
        .map(|occurrence| {
            crate::projection::relationship_view(occurrence, retrieval.source_fingerprint())
        })
        .collect::<Vec<_>>();
    let Some((_, navigation)) = journal_reference(&references, origin.page) else {
        return Ok(None);
    };
    Ok(readable_journal(retrieval, navigation)?.map(|_| navigation.clone()))
}

fn journal_reference<'a>(
    relationships: &'a [RecordRelationshipView],
    page: &str,
) -> Option<(&'a RecordRelationshipView, &'a RecordNavigationView)> {
    let mut matching = relationships.iter().filter_map(|reference| {
        if reference.origin != "content"
            || reference.source.field != DESCRIPTION_FIELD
            || !reference.source.owners.is_empty()
        {
            return None;
        }
        let target = reference.destination.record_target()?;
        let [
            OwnedContentLocator {
                collection,
                identity: OwnedContentIdentity::Stable(id),
            },
        ] = target.owners.as_slice()
        else {
            return None;
        };
        (target.record_key == sources::JOURNAL_KEY && collection == "/pages" && id == page)
            .then_some((reference, target))
    });
    matching.next().filter(|_| matching.next().is_none())
}

pub(crate) use atlas_record::progression::class_sources::verified_class;

fn feat_search(slug: &str) -> ReferenceFilterActionView {
    ReferenceFilterActionView {
        label: "Browse class feats".into(),
        predicate: QueryPredicate::new(QueryExpression::AllOf {
            children: class_feat_filters(slug).into(),
        }),
    }
}

pub(crate) fn attach_advancement_choices(
    advancement: &mut ClassAdvancementView,
    record: &atlas_domain::SourceRecordSummary,
) {
    let class_slug = verified_class(record).map(|origin| origin.slug);
    for row in &mut advancement.levels {
        for choice in &mut row.choices {
            choice.search = feat_slot_search(choice.kind, row.level, class_slug);
        }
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

struct KeyChoice {
    feature: &'static str,
    label: &'static str,
    tag: &'static str,
    summarize_options: bool,
    // Exact published option inventory, with values read from the current checked records.
    options: &'static [&'static str],
}

fn attach_key_choice(
    view: &mut ClassReferenceView,
    slug: &str,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<()> {
    let choice = match slug {
        "psychic" => KeyChoice {
            feature: "classfeatures:79ZetrRF6S01P4Vf",
            label: "Subconscious Mind",
            tag: "psychic-subconscious-mind",
            summarize_options: true,
            options: &[
                "classfeatures:PNihL10QAB1sYSRn",
                "classfeatures:EMErBnhrgUHEKAsZ",
                "classfeatures:0UKDEtZ7ffTEsqCK",
                "classfeatures:Qrhw4SILfT8YNQgB",
            ],
        },
        "rogue" => KeyChoice {
            feature: "classfeatures:uGuCGQvUmioFV2Bd",
            label: "Rogue's Racket",
            tag: "rogue-racket",
            summarize_options: false,
            options: &["classfeatures:3KPZ7svIO6kmmEKH"],
        },
        _ => return Ok(()),
    };
    let Some(feature) = view.advancement.features_mut().find(|feature| {
        feature
            .grant
            .navigation
            .as_ref()
            .is_some_and(|link| link.record_key == choice.feature)
    }) else {
        return Ok(());
    };
    let Some(chooser) = checked_record(retrieval, choice.feature)? else {
        return Ok(());
    };
    let SourceNodeView::Item(item) = SourceNodeView::from(chooser.source.source()) else {
        return Ok(());
    };
    let Some(tag) = class_option_tag(item) else {
        return Ok(());
    };
    if tag != choice.tag {
        return Ok(());
    }
    let Some(options) = checked_key_options(retrieval, choice.options, &tag)? else {
        return Ok(());
    };
    let options = if choice.summarize_options {
        options
    } else {
        vec![]
    };
    feature.kind = ClassFeatureKind::Choice;
    view.key_attribute_choice = Some(ClassChoiceView {
        label: choice.label.into(),
        options,
        navigation: feature.grant.navigation.clone(),
    });
    Ok(())
}

fn checked_key_options(
    retrieval: &AtlasRetrievalService,
    keys: &[&str],
    tag: &str,
) -> AppServiceResult<Option<Vec<ReferenceValueView>>> {
    let mut options = Vec::new();
    for key in keys {
        let Some(record) = checked_record(retrieval, key)? else {
            return Ok(None);
        };
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source.source()) else {
            return Ok(None);
        };
        let Some(attributes) = class_option_key_attributes(item, tag) else {
            return Ok(None);
        };
        if attributes.is_empty() {
            return Ok(None);
        }
        for attribute in attributes {
            let Ok(serde_json::Value::String(value)) = serde_json::to_value(attribute) else {
                return Ok(None);
            };
            if !options
                .iter()
                .any(|option: &ReferenceValueView| option.value == value)
            {
                options.push(ReferenceValueView {
                    label: attribute_label(&value).into(),
                    value,
                    help: None,
                });
            }
        }
    }
    options.sort_by(|a, b| b.value.cmp(&a.value));
    Ok(Some(options))
}

fn checked_record(
    retrieval: &AtlasRetrievalService,
    key: &str,
) -> AppServiceResult<Option<SourceRecordDetail>> {
    let Ok(key) = RecordKey::parse(key) else {
        return Ok(None);
    };
    Ok(retrieval.get_record(GetRecordRequest {
        record_key: &key,
        selected_content: &[],
    })?)
}

fn add_authored_qualifications(view: &mut ClassReferenceView, slug: &str) {
    let from_feature = |label: &str, name: &str| {
        let navigation = view.advancement.features().find_map(|feature| {
            (feature.grant.name.value.as_deref() == Some(name))
                .then_some(feature.grant.navigation.clone())
                .flatten()
        });
        ClassChoiceView {
            label: label.into(),
            options: vec![],
            navigation,
        }
    };
    let starting_skill = match slug {
        "champion" => Some(("One skill from your deity", "Deity (Champion)")),
        "cleric" => Some(("One skill from your deity", "Deity")),
        "commander" => Some(("Trained in Warfare Lore", "")),
        "druid" => Some(("One skill from your druidic order", "Druidic Order")),
        "gunslinger" => Some(("Skills from your gunslinger's way", "Gunslinger's Way")),
        "investigator" => Some(("Skills from your methodology", "Methodology")),
        "oracle" => Some(("Skills from your mystery", "Mystery")),
        "rogue" => Some(("Skills from your racket", "Rogue's Racket")),
        "sorcerer" => Some(("Skills from your bloodline", "Bloodline")),
        "summoner" => Some(("Skills from your eidolon", "Eidolon")),
        "swashbuckler" => Some(("One skill from your style", "Swashbuckler's Style")),
        "witch" => Some(("One skill from your patron", "Patron")),
        _ => None,
    };
    if view.starting_skill.is_none()
        && let Some((label, feature)) = starting_skill
    {
        view.starting_skill = Some(from_feature(label, feature));
    }
    if slug == "witch" {
        view.casting_choice = Some(from_feature(
            "Tradition determined by your patron",
            "Patron",
        ));
    }
    if slug == "kineticist" {
        view.class_dc = Some("Trained".into());
    }
    let doctrine = (slug == "cleric").then(|| from_feature("Doctrine", "Doctrine"));
    for feature in view.advancement.features_mut() {
        let name = feature.grant.name.value.as_deref().unwrap_or_default();
        let kind = advancement_feature_kind(slug, name);
        if kind != ClassFeatureKind::ListedFeature {
            feature.kind = kind;
        }
        if feature.kind == ClassFeatureKind::ChoiceBenefit {
            feature.depends_on = doctrine.clone();
        }
    }
}

pub(crate) fn advancement_feature_kind(slug: &str, name: &str) -> ClassFeatureKind {
    match (slug, name) {
        ("cleric", "Doctrine" | "Deity")
        | ("wizard", "Arcane School" | "Arcane Thesis")
        | (
            "kineticist",
            "Kinetic Gate"
            | "Gate's Threshold"
            | "Second Gate's Threshold"
            | "Third Gate's Threshold"
            | "Fourth Gate's Threshold",
        )
        | ("witch", "Patron")
        | ("gunslinger", "Gunslinger's Way") => ClassFeatureKind::Choice,
        (
            "cleric",
            "First Doctrine" | "Second Doctrine" | "Third Doctrine" | "Fourth Doctrine"
            | "Fifth Doctrine" | "Final Doctrine",
        ) => ClassFeatureKind::ChoiceBenefit,
        _ => ClassFeatureKind::ListedFeature,
    }
}

#[cfg(test)]
mod tests;
