//! Selected authored facts. Renderers own density and layout; source owns meaning.
mod action_cost;
mod activity_references;
pub(crate) mod actor;
pub(crate) mod class_reader;
mod facts;
pub(crate) mod hazard_readouts;
mod immunity_reading;
mod item_reference;
pub(crate) mod journal;
mod physical_reference;
mod recall_knowledge;
pub(crate) mod reference_help;
#[cfg(test)]
mod reference_help_tests;
pub(crate) mod reference_profiles;
pub(crate) use reference_profiles::{ancestry_basics, attribute_label};
mod skill_qualification;
mod spell;
mod spell_changes;
pub(crate) mod spell_context;
pub(crate) mod spell_effect;
mod spell_forms;
pub(crate) mod spell_rank;
pub(crate) mod strike;
use crate::projection::{field_state, navigation_fingerprint};
use crate::records::RecordReadSection;
pub(crate) use action_cost::{casting_cost, item_action_cost};
pub(crate) use actor::compose_participant;
use atlas_app_model::*;
use atlas_domain::OwnedContentLocator;
use atlas_domain::QueryFieldState;
use atlas_record::source_record::{
    ActorSave, ItemSourceView, SourceBackedRecord, SourceFieldView, SourceNodeView, SourceQueryView,
};
pub(crate) use facts::token as source_token;
use facts::*;
use spell_context::{RankContext, ResolvedRank};

fn selected_spell_rank(
    record: &SourceBackedRecord,
    source: &atlas_foundry_model::generated::SpellSource,
    requested: Option<u8>,
    context: RankContext,
) -> crate::AppServiceResult<(ResolvedRank, bool)> {
    let (ranks, encounter_default) = spell_context::rank_selection(record, source, context);
    if let Some(rank) = requested
        && (!(1..=10).contains(&rank)
            || spell_context::base_rank(source).is_some_and(|base| rank < base))
    {
        return Err(crate::AppServiceError::invalid_request(
            "Choose a spell rank from its original rank through 10.",
        ));
    }
    let rank = requested.or_else(|| (ranks.len() == 1).then(|| ranks[0]));
    let resolved = if rank.is_none() && encounter_default {
        ResolvedRank::Unavailable
    } else {
        rank.into()
    };
    Ok((resolved, ranks.len() > 1))
}

/// Resolve the same effective rank as the reader without constructing display statistics.
pub(crate) fn content_casting_rank(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    requested: Option<u8>,
    context: RankContext,
) -> crate::AppServiceResult<ResolvedRank> {
    match node {
        SourceNodeView::Item(ItemSourceView::SpellSource(source)) => {
            let (rank, _) = selected_spell_rank(record, source, requested, context)?;
            Ok(match rank {
                ResolvedRank::Selected(rank) if spell_rank::heighten(source, rank).is_err() => {
                    ResolvedRank::Unavailable
                }
                _ => rank,
            })
        }
        SourceNodeView::Item(ItemSourceView::EffectSource(source)) => {
            Ok(spell_effect::selected_rank(source, requested)?
                .map(|(_, rank)| rank)
                .into())
        }
        _ if requested.is_some() => Err(crate::AppServiceError::invalid_request(
            "Rank preview requires a spell.",
        )),
        _ => Ok(ResolvedRank::Unselected),
    }
}
pub(crate) fn apply_casting_rank(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    requested: Option<u8>,
    context: RankContext,
    presentation: &mut RecordPresentationView,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> crate::AppServiceResult<ResolvedRank> {
    if let SourceNodeView::Item(ItemSourceView::EffectSource(source)) = node {
        return spell_effect::apply_rank(source, requested, presentation, retrieval)
            .map(Into::into);
    }
    let SourceNodeView::Item(ItemSourceView::SpellSource(source)) = node else {
        if requested.is_some() {
            return Err(crate::AppServiceError::invalid_request(
                "Rank preview requires a spell.",
            ));
        }
        return Ok(ResolvedRank::Unselected);
    };
    let (rank, multiple) = selected_spell_rank(record, source, requested, context)?;
    let Some(selected_rank) = rank.value() else {
        if let RecordBodyView::Spell(view) = &mut presentation.body {
            if matches!(rank, ResolvedRank::Unavailable) {
                view.rank = number(SourceFieldView::Missing);
                view.rank_note = Some(
                    "Automatic casting rank requires the participant’s effective level.".into(),
                );
                presentation.identity.level_label = None;
                presentation.classification = presentation.identity.kind_label.clone();
            } else if multiple {
                view.rank_note = Some(
                    "Prepared at multiple ranks. Choose a rank to preview its mechanics.".into(),
                );
            }
        }
        return Ok(rank);
    };
    let rank = selected_rank;
    let effective = match spell_rank::heighten(source, rank) {
        Ok(effective) => effective,
        Err(reason) => {
            if let RecordBodyView::Spell(view) = &mut presentation.body {
                if matches!(context, RankContext::Encounter(_)) {
                    view.rank = number(SourceFieldView::Missing);
                    presentation.identity.level_label = None;
                    presentation.classification = presentation.identity.kind_label.clone();
                }
                view.rank_note = Some(format!(
                    "Showing original mechanics; rank {rank} preview is unavailable. {reason}"
                ));
            }
            return Ok(ResolvedRank::Unavailable);
        }
    };
    let mut view = spell::authored_spell(&effective);
    let changes = spell_changes::rank_changes(source, &effective, &view, rank);
    view.rank_changes = (!changes.is_empty()).then_some(changes);
    spell_forms::apply_forms(source, &effective, rank, &mut view);
    view.rank = NumberFactView {
        state: QueryFieldState::Value,
        value: Some(rank.into()),
        adjustment: None,
    };
    presentation.classification = format!("{} {rank}", presentation.identity.kind_label);
    presentation.identity.level_label = Some(format!("Rank {rank}"));
    let query = SourceQueryView {
        source: SourceNodeView::Item(ItemSourceView::SpellSource(&effective)),
        pack_id: record.key().pack().as_str(),
        pack_label: "",
    };
    presentation.identity.rarity = reference_identifier(query.rarity()).value;
    presentation.identity.traits = query
        .traits()
        .value()
        .into_iter()
        .flatten()
        .map(|t| RecordBadgeView {
            help: None,
            kind: "trait".into(),
            trait_key: atlas_domain::TraitKey::new(t.clone())
                .ok()
                .map(|key| key.to_string()),
            value: t.clone(),
            label: retrieval.trait_label(t).unwrap_or(t).into(),
        })
        .collect();
    presentation.body = RecordBodyView::Spell(Box::new(view));
    Ok(ResolvedRank::Selected(rank))
}

/// One dispatch policy for selected item bodies and summary link usefulness.
#[derive(Clone, Copy)]
pub(crate) enum SelectedItemBody<'a> {
    Spell(&'a atlas_foundry_model::generated::SpellSource),
    Activity { casting_context: bool },
    Physical,
    Content,
}
pub(crate) fn selected_item_body(item: ItemSourceView<'_>) -> SelectedItemBody<'_> {
    match item {
        ItemSourceView::SpellSource(source) => SelectedItemBody::Spell(source),
        _ if matches!(
            item.family(),
            "melee"
                | "action"
                | "effect"
                | "feat"
                | "campaignFeature"
                | "lore"
                | "spellcastingEntry"
        ) =>
        {
            SelectedItemBody::Activity {
                casting_context: item.family() == "spellcastingEntry",
            }
        }
        _ if matches!(item, ItemSourceView::KitSource(_))
            || !matches!(item.physical_price(), SourceFieldView::NotApplicable) =>
        {
            SelectedItemBody::Physical
        }
        _ => SelectedItemBody::Content,
    }
}

pub(crate) fn record_presentation(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    summary: &RecordSummaryView,
    owners: &[OwnedContentLocator],
    sections: Option<&[RecordReadSection]>,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> crate::AppServiceResult<RecordPresentationView> {
    let identity = selected_identity(record, node, summary, owners, retrieval);
    let mut owned = if sections.is_none() {
        owned_links(record, node, owners, retrieval.source_fingerprint())
    } else {
        vec![]
    };
    let needs_body = sections.is_none_or(|requested| match node {
        SourceNodeView::Actor(_) => true,
        SourceNodeView::Item(ItemSourceView::SpellSource(_)) => true,
        SourceNodeView::Item(item) => requested
            .iter()
            .any(|section| section.includes_activity(&actor::activity_kind(item.family()))),
        _ => false,
    });
    let profile = match node {
        _ if !needs_body => Some(RecordBodyView::Content),
        _ if sections.is_some() => None,
        SourceNodeView::Actor(_) => reference_profiles::actor(record, node),
        SourceNodeView::Item(item) => reference_profiles::item(item),
        _ => None,
    };
    let mut body = profile.unwrap_or_else(|| match node {
        SourceNodeView::Actor(atlas_foundry_model::ActorSourcePF2e::HazardSource(_)) => {
            RecordBodyView::Hazard(Box::new(HazardPresentationView {
                detection_dc: number(SourceFieldView::NotApplicable),
                broken_threshold: number(SourceFieldView::NotApplicable),
                defense_block: hazard_defense_block(node),
                show_saves: hazard_show_saves(node),
                actor: actor::authored_actor(
                    record,
                    node,
                    retrieval.source_fingerprint(),
                    sections,
                ),
                complex: hazard_readouts::authored_complexity(node),
                stealth: hazard_readouts::authored_stealth(node),
                hardness: number(
                    SourceQueryView {
                        source: node,
                        pack_id: "",
                        pack_label: "",
                    }
                    .actor()
                    .hazard_hardness(),
                ),
            }))
        }
        SourceNodeView::Actor(_)
            if node
                .source_type()
                .value()
                .is_some_and(|t| matches!(t, "npc" | "character" | "familiar")) =>
        {
            RecordBodyView::Creature(Box::new(actor::authored_actor(
                record,
                node,
                retrieval.source_fingerprint(),
                sections,
            )))
        }
        SourceNodeView::Actor(_) if sections.is_some() => RecordBodyView::Content,
        SourceNodeView::Item(item) => match selected_item_body(item) {
            SelectedItemBody::Spell(source) => {
                RecordBodyView::Spell(Box::new(spell::authored_spell(source)))
            }
            SelectedItemBody::Activity { .. } => {
                RecordBodyView::Activity(Box::new(actor::authored_activity(
                    item,
                    RecordNavigationView {
                        spell_rank: None,
                        record_key: record.key().to_string(),
                        owners: owners.to_vec(),
                        field: None,
                        passage: None,
                        source_fingerprint: navigation_fingerprint(
                            owners,
                            retrieval.source_fingerprint(),
                        ),
                    },
                )))
            }
            SelectedItemBody::Physical => {
                let mut view = physical(item);
                if let (Some(consumable), ItemSourceView::ConsumableSource(source)) =
                    (&mut view.consumable, item)
                {
                    consumable.spell =
                        consumable_spell(record, source, owners, retrieval.source_fingerprint());
                }
                RecordBodyView::PhysicalReference(Box::new(view))
            }
            SelectedItemBody::Content => RecordBodyView::Content,
        },
        SourceNodeView::Journal(_) => RecordBodyView::Journal(Box::new(JournalPresentationView {
            pages: journal::contents(record, retrieval.source_fingerprint()),
            inline_page: None,
        })),
        SourceNodeView::JournalPage(page) => {
            let mut presentation = journal::page_presentation(page);
            let pages = journal::contents(record, retrieval.source_fingerprint());
            if pages.value.as_ref().is_some_and(|pages| pages.len() > 1) {
                presentation.journal_pages = Some(pages);
            }
            RecordBodyView::JournalPage(Box::new(presentation))
        }
        SourceNodeView::Table(table) => {
            RecordBodyView::RollTable(Box::new(RollTablePresentationView {
                roll_note: "Rolls may repeat.".into(),
                formula: text((&table.formula).into()),
                results: fact(SourceFieldView::from(&table.results).map(|_| {
                    std::mem::take(&mut owned)
                        .into_iter()
                        .map(|link| {
                            let (range, authored_name) =
                                match record.node_at(&link.navigation.owners) {
                                    Some(SourceNodeView::Result(result)) => (
                                        table_numeric_range((&result.range).into()),
                                        result
                                            .name
                                            .as_value()
                                            .filter(|name| !name.trim().is_empty())
                                            .cloned(),
                                    ),
                                    _ => (unavailable(), None),
                                };
                            RollTableRowView {
                                link,
                                range,
                                authored_name,
                            }
                        })
                        .collect()
                })),
            }))
        }
        SourceNodeView::Result(result) => {
            RecordBodyView::TableResult(Box::new(TableResultPresentationView {
                range: fact(
                    SourceFieldView::from(&result.range).map(|(lo, hi)| table_range(lo, hi)),
                ),
                weight: number((&result.weight).into()),
                result_type: identifier((&result.r#type).into()),
            }))
        }
        _ => RecordBodyView::Content,
    });
    hazard_readouts::refresh(&mut body);
    let label_traits = |activity: &mut ActorActivityView| {
        for badge in &mut activity.traits {
            badge.label = retrieval
                .trait_label(&badge.value)
                .unwrap_or(&badge.value)
                .into();
        }
    };
    match &mut body {
        RecordBodyView::Creature(a) => {
            a.recall_knowledge = recall_knowledge::project(&identity, a.level.value.as_ref());
            for activity in a.activities.value.iter_mut().flatten() {
                label_traits(activity);
            }
        }
        RecordBodyView::Hazard(h) => {
            for activity in h.actor.activities.value.iter_mut().flatten() {
                label_traits(activity);
            }
        }
        RecordBodyView::Activity(activity) => {
            label_traits(activity);
            if owners.len() == 1
                && let (Some(parent), SourceNodeView::Item(item)) = (record.node_at(&[]), node)
            {
                activity.ability_group = actor::ability_group_in_actor(parent, item);
            }
            if matches!(node, SourceNodeView::Item(item) if matches!(selected_item_body(item), SelectedItemBody::Activity { casting_context: true }))
                && owners.len() == 1
                && let Some(parent_node @ SourceNodeView::Actor(_)) = record.node_at(&[])
            {
                if activity.preparation.value.as_deref() == Some("focus") {
                    activity.focus_capacity = number(
                        SourceQueryView {
                            source: parent_node,
                            pack_id: "",
                            pack_label: "",
                        }
                        .actor()
                        .focus_capacity(),
                    );
                }
                let activities = actor::authored_activities(
                    record,
                    parent_node,
                    retrieval.source_fingerprint(),
                    Some(&[RecordReadSection::Spellcasting]),
                );
                let state = activities.state;
                let spells = activities.value.map(|activities| {
                    activities
                        .into_iter()
                        .filter(|spell| {
                            spell.kind == ActorActivityKindView::Spell
                                && spell.casting_entry.as_ref() == Some(&activity.navigation)
                        })
                        .map(|mut spell| {
                            label_traits(&mut spell);
                            spell
                        })
                        .collect()
                });
                activity.casting_context = Some(CastingEntryContextView {
                    parent: RecordNavigationView {
                        spell_rank: None,
                        record_key: record.key().to_string(),
                        owners: vec![],
                        field: None,
                        passage: None,
                        source_fingerprint: None,
                    },
                    parent_title: summary.title.clone(),
                    spells: FactView {
                        state,
                        value: spells,
                    },
                });
            }
        }
        _ => {}
    }
    activity_references::resolve_strike_effects(&mut body, record, owners, retrieval)?;
    activity_references::resolve_self_effects(&mut body, record.key(), retrieval)?;
    reference_profiles::resolve_links(&mut body, retrieval)?;
    Ok(RecordPresentationView {
        grants: None,
        class_feature_class: None,
        classification: classification(node, &identity),
        identity,
        content: vec![],
        owned,
        body,
    })
}
fn classification(node: SourceNodeView<'_>, identity: &RecordSummaryView) -> String {
    let level = match node {
        SourceNodeView::Item(item) if item.family() == "spell" => item.spell_rank(),
        SourceNodeView::Item(item) => item.item_level(),
        SourceNodeView::Actor(_) => SourceQueryView {
            source: node,
            pack_id: "",
            pack_label: "",
        }
        .actor()
        .level(),
        _ => SourceFieldView::NotApplicable,
    };
    match level {
        SourceFieldView::Value(value) => format!("{} {value}", identity.kind_label),
        SourceFieldView::NotApplicable => identity.kind_label.clone(),
        SourceFieldView::Missing if matches!(node, SourceNodeView::Item(ItemSourceView::CampaignFeatureSource(source)) if source.system.as_value().is_some()) => {
            identity.kind_label.clone()
        }
        _ => format!(
            "{} · {} unavailable",
            identity.kind_label,
            if matches!(node, SourceNodeView::Item(item) if item.family() == "spell") {
                "rank"
            } else {
                "level"
            }
        ),
    }
}
/// Foundry omits primary defenses for zero HP with zero or explicitly absent AC.
fn hazard_defense_block(node: SourceNodeView<'_>) -> FactView<bool> {
    let SourceNodeView::Actor(atlas_foundry_model::ActorSourcePF2e::HazardSource(source)) = node
    else {
        return unavailable();
    };
    let attributes = SourceFieldView::from(&source.system).and_then(|s| (&s.attributes).into());
    let has_ac =
        attributes.and_then(|a| (&a.ac).into()).and_then(|ac| {
            match SourceFieldView::from(&ac.value) {
                SourceFieldView::Null => SourceFieldView::Value(false),
                other => other.map(|value| value.as_f64() != Some(0.0)),
            }
        });
    let hp = attributes
        .and_then(|a| (&a.hp).into())
        .and_then(|hp| SourceFieldView::from(&hp.max));
    fact(hp.and_then(|hp| has_ac.map(|has_ac| has_ac || hp.as_f64() != Some(0.0))))
}

fn hazard_save(
    source: &atlas_foundry_model::generated::HazardSource,
    save: ActorSave,
) -> SourceFieldView<'_, &serde_json::Number> {
    SourceFieldView::from(&source.system)
        .and_then(|s| (&s.saves).into())
        .and_then(|s| match save {
            ActorSave::Fortitude => (&s.fortitude).into(),
            ActorSave::Reflex => (&s.reflex).into(),
            ActorSave::Will => (&s.will).into(),
        })
        .and_then(|s| omit_null_leaf((&s.value).into()))
}

/// Atlas reading policy for the legacy all-zero, blank-detail saves block.
fn hazard_show_saves(node: SourceNodeView<'_>) -> bool {
    let SourceNodeView::Actor(atlas_foundry_model::ActorSourcePF2e::HazardSource(source)) = node
    else {
        return false;
    };
    let actor = SourceQueryView {
        source: node,
        pack_id: "",
        pack_label: "",
    }
    .actor();
    let saves = [ActorSave::Fortitude, ActorSave::Reflex, ActorSave::Will];
    let values = saves.map(|save| hazard_save(source, save));
    if values
        .iter()
        .all(|value| matches!(value, SourceFieldView::NotApplicable))
    {
        return false;
    }
    hazard_defense_block(node).value != Some(false)
        || !saves.into_iter().zip(values).all(|(save, value)| {
            value.value().is_some_and(|v| v.as_f64() == Some(0.0))
                && actor
                    .hazard_save_detail(save)
                    .value()
                    .is_some_and(|v| v.trim().is_empty())
        })
}
fn selected_identity(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    summary: &RecordSummaryView,
    owners: &[OwnedContentLocator],
    retrieval: &atlas_search::AtlasRetrievalService,
) -> RecordSummaryView {
    if owners.is_empty() {
        return summary.clone();
    }
    let query = SourceQueryView {
        source: node,
        pack_id: record.key().pack().as_str(),
        pack_label: summary.pack.as_deref().unwrap_or(""),
    };
    let level = match node {
        SourceNodeView::Item(i) => i
            .spell_rank()
            .value()
            .map(|v| format!("Rank {v}"))
            .or_else(|| i.item_level().value().map(|v| format!("Level {v}"))),
        _ => query.actor().level().value().map(|v| format!("Level {v}")),
    };
    let family = node.source_type().value().unwrap_or(node.document_kind());
    RecordSummaryView {
        creature_display: None,
        unit_price_label: None,
        edition: crate::projection::publication_edition(query.publication_remaster().value()),
        record_key: record.key().to_string(),
        title: node_title(node),
        source_title: None,
        kind: Some(family.into()),
        parent_kind: None,
        journal_pack_kind: None,
        kind_label: match family {
            _ if matches!(node, SourceNodeView::Journal(_)) => "Journal".into(),
            _ if matches!(node, SourceNodeView::JournalPage(_)) => "Journal page".into(),
            "campaignFeature" => match node {
                SourceNodeView::Item(ItemSourceView::CampaignFeatureSource(source)) => identifier(
                    SourceFieldView::from(&source.system).and_then(|s| (&s.category).into()),
                )
                .value
                .map(|v| {
                    let text = v.replace('-', " ");
                    let mut chars = text.chars();
                    chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().collect::<String>() + chars.as_str()
                    })
                })
                .unwrap_or_else(|| "Campaign feature".into()),
                _ => "Campaign feature".into(),
            },
            "spellcastingEntry" => "Spellcasting".into(),
            "action" => "Ability".into(),
            "spell" if matches!(node, SourceNodeView::Item(i) if i.spell_ritual().value() == Some(true)) => {
                "Ritual".into()
            }
            "spell" if matches!(node, SourceNodeView::Item(i) if i.spell_cantrip().value() == Some(true)) => {
                "Cantrip".into()
            }
            "spell" if matches!(node, SourceNodeView::Item(i) if i.spell_focus().value() == Some(true)) => {
                crate::kind_choices::record_label("focus_spell")
            }
            "weapon" | "armor" | "shield" | "consumable" | "ammo" | "backpack" | "treasure"
            | "kit" => crate::projection::physical_kind_label(Some(family)),
            _ => crate::projection::kind_label(family),
        },
        source_type: Some(family.into()),
        level_label: level,
        level: None,
        level_basis: None,
        rarity: reference_identifier(query.rarity()).value,
        traits: query
            .traits()
            .value()
            .into_iter()
            .flatten()
            .map(|t| RecordBadgeView {
                help: None,
                kind: "trait".into(),
                trait_key: atlas_domain::TraitKey::new(t.clone())
                    .ok()
                    .map(|key| key.to_string()),
                value: t.clone(),
                label: retrieval.trait_label(t).unwrap_or(t).into(),
            })
            .collect(),
        publication: query.publication_title().value().map(str::to_owned),
        pack: summary.pack.clone(),
    }
}
fn table_range(lo: &serde_json::Number, hi: &serde_json::Number) -> String {
    if lo == hi {
        lo.to_string()
    } else {
        format!("{lo}–{hi}")
    }
}
pub(crate) fn node_title(node: SourceNodeView<'_>) -> String {
    node.name().value().cloned().unwrap_or_else(|| match node {
        SourceNodeView::Result(r) => SourceFieldView::from(&r.range)
            .value()
            .map(|(lo, hi)| format!("Result {}", table_range(lo, hi)))
            .unwrap_or_else(|| "Table result".into()),
        _ => node
            .source_type()
            .value()
            .unwrap_or(node.document_kind())
            .into(),
    })
}
/// A consumable's authored embedded spell is the same reading destination in every projection.
pub(crate) fn consumable_spell(
    record: &SourceBackedRecord,
    source: &atlas_foundry_model::generated::ConsumableSource,
    owners: &[OwnedContentLocator],
    fingerprint: &str,
) -> FactView<EmbeddedRecordLinkView> {
    fact(
        SourceFieldView::from(&source.system)
            .and_then(|s| (&s.spell).into())
            .and_then(|_| {
                let mut link = None;
                record.visit_immediate_children(owners, |path, child| {
                    if let SourceNodeView::Item(ItemSourceView::SpellSource(spell)) = child {
                        let mut navigation = crate::definitions::record_navigation(
                            record.key().clone(),
                            path.to_vec(),
                            fingerprint,
                        );
                        if let [rank] = spell_context::ranks(record, spell).as_slice() {
                            navigation.spell_rank = Some(*rank);
                        }
                        link = Some(EmbeddedRecordLinkView {
                            navigation,
                            title: node_title(child),
                            family: "spell".into(),
                            usage: None,
                            action_cost: unavailable(),
                        });
                    }
                });
                match link {
                    Some(link) => SourceFieldView::Value(link),
                    None => SourceFieldView::ProjectionInvalid {
                        source_path: "/system/spell",
                        reason: "Embedded spell address unavailable",
                    },
                }
            }),
    )
}

fn owned_link(
    record: &SourceBackedRecord,
    owner: &OwnedContentLocator,
    child: SourceNodeView<'_>,
    fingerprint: &str,
) -> EmbeddedRecordLinkView {
    EmbeddedRecordLinkView {
        navigation: crate::definitions::record_navigation(
            record.key().clone(),
            vec![owner.clone()],
            fingerprint,
        ),
        title: node_title(child),
        family: child
            .source_type()
            .value()
            .unwrap_or(child.document_kind())
            .into(),
        usage: match child {
            SourceNodeView::Item(item) => item_usage(item),
            _ => None,
        },
        action_cost: match child {
            SourceNodeView::Item(item) => item_action_cost(item),
            _ => unavailable(),
        },
    }
}

pub(crate) fn owned_links(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    owners: &[OwnedContentLocator],
    fingerprint: &str,
) -> Vec<EmbeddedRecordLinkView> {
    let mut links = vec![];
    if !owners.is_empty() {
        return links;
    }
    let mut add = |owner: &OwnedContentLocator, child: SourceNodeView<'_>| {
        links.push(owned_link(record, owner, child, fingerprint));
    };
    match node {
        SourceNodeView::Actor(_)
            if node
                .source_type()
                .value()
                .is_some_and(|t| matches!(t, "npc" | "hazard" | "character" | "familiar")) => {}
        SourceNodeView::Actor(_) => {
            record.visit_immediate_actor_items(|_, o, i| add(o, SourceNodeView::Item(i)));
        }
        SourceNodeView::Table(_) => {
            record.visit_immediate_table_results(&mut add);
        }
        _ => {}
    }
    links
}
pub(super) fn item_usage(item: ItemSourceView<'_>) -> Option<String> {
    item.physical_usage()
        .value()
        .map(crate::physical_labels::usage)
}
fn physical(item: ItemSourceView<'_>) -> PhysicalPresentationView {
    let price = item.physical_price();
    PhysicalPresentationView {
        base_type: fact(item.physical_base_type().and_then(|value| {
            token(&value)
                .map(|value| {
                    SourceFieldView::Value(PhysicalBaseTypeView {
                        label: crate::physical_labels::base_type(&value),
                        value,
                    })
                })
                .unwrap_or(SourceFieldView::ProjectionInvalid {
                    source_path: "/system/baseItem",
                    reason: "Base type cannot be represented as an identifier",
                })
        })),
        details: physical_reference::details(item),
        quantity: physical_reference::quantity(item),
        material: physical_reference::material(item),
        size: reference_size(item.physical_size()),
        consumable: item_reference::consumable(item),
        usage: fact(item.physical_usage().map(crate::physical_labels::usage)),
        bulk: number(item.physical_bulk()),
        price: physical_reference::price(item),
        price_per: number(price.and_then(|p| (&p.per).into())),
    }
}

#[cfg(test)]
mod tests;

fn table_numeric_range(
    value: SourceFieldView<'_, &(serde_json::Number, serde_json::Number)>,
) -> FactView<[f64; 2]> {
    match value {
        SourceFieldView::Value((lo, hi)) => match (lo.as_f64(), hi.as_f64()) {
            (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() && lo <= hi => FactView {
                state: QueryFieldState::Value,
                value: Some([lo, hi]),
            },
            _ => FactView {
                state: QueryFieldState::Invalid,
                value: None,
            },
        },
        other => FactView {
            state: field_state(other.availability()),
            value: None,
        },
    }
}
