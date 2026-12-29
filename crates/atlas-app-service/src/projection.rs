//! Product DTO conversion carries selected facts without source provenance or developer reports.
use atlas_app_model::{
    RecordBadgeView, RecordNavigationView, RecordSummaryView, SearchCoverageView, SearchLaneView,
    SearchPageView, SearchWitnessView,
};
#[cfg(test)]
use atlas_domain::OwnedContentLocator;
use atlas_domain::{SourceLevelBasis, SourceRecordSummary};
use atlas_search::{SearchCoverage, SearchLane, SearchPageInfo, SearchWitness};

pub(crate) fn content_location(
    locator: atlas_record::source_content::SourceContentLocator,
) -> atlas_app_model::ContentLocationView {
    atlas_app_model::ContentLocationView {
        record: locator.record,
        owners: locator.owners,
        field: locator.field,
    }
}

pub(crate) fn publication_edition(
    remaster: Option<bool>,
) -> Option<atlas_app_model::RecordEditionView> {
    remaster.map(|remaster| {
        if remaster {
            atlas_app_model::RecordEditionView::Remaster
        } else {
            atlas_app_model::RecordEditionView::Legacy
        }
    })
}

#[cfg(test)]
fn record_summary_view(record: &SourceRecordSummary) -> RecordSummaryView {
    record_summary_view_with_display(record, None)
}

pub(crate) fn summary_title<'a>(
    record: &'a SourceRecordSummary,
    display: Option<&'a atlas_search::CreatureDisplay>,
) -> &'a str {
    display
        .and_then(|display| display.label.as_deref())
        .or_else(|| record.name.as_value().map(String::as_str))
        .unwrap_or("Unnamed record")
}

pub(crate) fn record_summary_view_with_display(
    record: &SourceRecordSummary,
    display: Option<atlas_search::CreatureDisplay>,
) -> RecordSummaryView {
    let precise = record.root_kind.as_deref();
    let journal = record.document_kind == "JournalEntry";
    let kind = crate::kind_choices::record_selector(record);
    let label = if journal {
        "Journal".into()
    } else if let Some(selector) = kind {
        crate::kind_choices::record_label(selector)
    } else {
        kind_label(
            record
                .source_type
                .as_value()
                .map_or(record.document_kind.as_str(), String::as_str),
        )
    };
    let title = summary_title(record, display.as_ref()).to_owned();
    let source_title = record
        .name
        .as_value()
        .filter(|name| *name != &title)
        .cloned();
    RecordSummaryView {
        creature_display: display
            .and_then(|display| crate::creature_family::creature_display(record, display)),
        unit_price_label: None,
        edition: publication_edition(record.publication_remaster.as_value().copied()),
        record_key: record.key.to_string(),
        title,
        source_title,
        kind_label: label,
        kind: kind.map(str::to_owned),
        parent_kind: kind
            .and_then(atlas_domain::root_kind::parent)
            .map(str::to_owned),
        journal_pack_kind: precise.filter(|_| journal).map(str::to_owned),
        source_type: record.source_type.as_value().cloned(),
        level_label: record.level.as_value().map(|level| {
            format!(
                "{} {level}",
                if record.level_basis == Some(SourceLevelBasis::SpellRank) {
                    "Rank"
                } else {
                    "Level"
                }
            )
        }),
        level_basis: record.level_basis,
        level: record.level.as_value().cloned(),
        rarity: record
            .rarity
            .as_value()
            .map(|value| atlas_app_model::ReferenceValueView {
                value: value.clone(),
                label: match value.as_str() {
                    "common" => "Common",
                    "uncommon" => "Uncommon",
                    "rare" => "Rare",
                    "unique" => "Unique",
                    other => other,
                }
                .into(),
                help: None,
            }),
        traits: record
            .traits
            .as_value()
            .into_iter()
            .flatten()
            .map(|value| RecordBadgeView {
                help: None,
                kind: "trait".into(),
                trait_key: atlas_domain::TraitKey::new(value.clone())
                    .ok()
                    .map(|key| key.to_string()),
                label: value.clone(),
                value: value.clone(),
            })
            .collect(),
        publication: record.publication_title.as_value().cloned(),
        pack: Some(record.pack_label.clone()),
    }
}
pub(crate) fn search_page_view(page: SearchPageInfo) -> SearchPageView {
    SearchPageView {
        number: page.number,
        size: page.size,
        count: page.count,
        total: page.total,
        has_more: page.has_more,
        next_page: page.next_page,
    }
}
pub(crate) fn search_witness_view(witness: SearchWitness, fingerprint: &str) -> SearchWitnessView {
    SearchWitnessView {
        navigation: RecordNavigationView {
            spell_rank: None,
            record_key: witness.location.record.to_string(),
            owners: witness.location.owners.clone(),
            field: witness.location.field,
            source_fingerprint: navigation_fingerprint(&witness.location.owners, fingerprint),
            passage: witness.location.address,
        },
        lane: match witness.lane {
            SearchLane::Lexical => SearchLaneView::Lexical,
            SearchLane::Semantic => SearchLaneView::Semantic,
        },
        label: witness.label,
        preview: witness.preview.map(|preview| {
            use atlas_record::source_record::SourceMatchPreview;
            match preview {
                SourceMatchPreview::Text { blocks, truncated } => {
                    atlas_app_model::MatchPreviewView::Text { blocks, truncated }
                }
                SourceMatchPreview::Table { columns } => {
                    atlas_app_model::MatchPreviewView::Table { columns }
                }
            }
        }),
        lexical_rank: witness.lexical_rank,
        semantic_similarity: witness.semantic_similarity,
    }
}
pub(crate) fn coverage_view(coverage: SearchCoverage) -> SearchCoverageView {
    SearchCoverageView {
        exhaustive: coverage.exhaustive,
        semantic_unit_window: coverage.semantic_unit_window,
        candidate_roots: coverage.candidate_roots,
        count_basis: coverage.count_basis,
    }
}
/// Display subtypes do not alter canonical equipment identity or filtering.
pub(crate) fn physical_kind_label(source_type: Option<&str>) -> String {
    match source_type {
        Some("weapon") => "Weapon",
        Some("armor") => "Armor",
        Some("shield") => "Shield",
        Some("consumable") => "Consumable",
        Some("ammo") => "Ammunition",
        Some("backpack") => "Container",
        Some("treasure") => "Treasure",
        Some("kit") => "Kit",
        _ => "Equipment",
    }
    .into()
}

pub(crate) fn kind_label(value: &str) -> String {
    // These source document/family tokens are finite upstream names, not product IDs.
    // Preserve the display boundary while keeping canonical kind/source tokens exact.
    let value = match value {
        "campaignFeature" => "campaign_feature",
        "TableResult" => "table_result",
        "JournalEntryPage" => "journal_entry_page",
        "JournalEntry" => "journal_entry",
        "RollTable" => "roll_table",
        "pdf" => return "PDF".into(),
        _ => value,
    };
    value
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn graph_section_view(
    section: atlas_search::GraphContextSection,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> atlas_app_model::GraphSectionView {
    atlas_app_model::GraphSectionView {
        filter: None,
        records: localized_summaries(&section.records, retrieval),
        occurrences: section
            .occurrences
            .into_iter()
            .map(|o| relationship_view(o, retrieval.source_fingerprint()))
            .collect(),
        truncated: section.truncated,
    }
}
pub(crate) fn search_results_view(
    result: atlas_search::TextSearchResult,
    detail: atlas_domain::SearchResultDetail,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> atlas_app_model::SearchResultsView {
    let displays = retrieval.creature_displays(result.records.iter().map(|row| &row.record));
    atlas_app_model::SearchResultsView {
        sort: result.sort,
        search_profile: result.search_profile,
        artifact_generation: result.artifact_generation,
        rows: result
            .records
            .into_iter()
            .zip(displays)
            .map(|(r, display)| {
                let (matches, parent_headings): (Vec<_>, Vec<_>) = r
                    .matches
                    .into_iter()
                    .map(|mut witness| {
                        let parent_heading = witness.parent_heading.take();
                        (
                            search_witness_view(witness, retrieval.source_fingerprint()),
                            parent_heading,
                        )
                    })
                    .unzip();
                atlas_app_model::SearchResultRow {
                    journal_page: r.journal_page.map(|hit| {
                        let category = hit.label().into();
                        let owners = vec![hit.page.locator];
                        atlas_app_model::JournalPageSearchResultView {
                            title: hit.page.title,
                            category,
                            navigation: RecordNavigationView {
                                record_key: r.record.key.to_string(),
                                source_fingerprint: navigation_fingerprint(
                                    &owners,
                                    retrieval.source_fingerprint(),
                                ),
                                owners,
                                field: None,
                                passage: None,
                                spell_rank: None,
                            },
                        }
                    }),
                    exact_journal_pages: r.exact_journal_pages.map(|matches| {
                        atlas_app_model::ExactJournalPagesView {
                            pages: matches
                                .pages
                                .into_iter()
                                .map(|(page, title)| {
                                    let owners = vec![page];
                                    atlas_app_model::JournalPageLinkView {
                                        title,
                                        navigation: RecordNavigationView {
                                            record_key: r.record.key.to_string(),
                                            source_fingerprint: navigation_fingerprint(
                                                &owners,
                                                retrieval.source_fingerprint(),
                                            ),
                                            owners,
                                            field: None,
                                            passage: None,
                                            spell_rank: None,
                                        },
                                    }
                                })
                                .collect(),
                            additional_count: matches.additional_count,
                        }
                    }),
                    similarity: None,
                    relationship_evidence: vec![],
                    progression_matches: None,
                    record: localized_summary_view_with_display(&r.record, retrieval, display),
                    matching_sections: if detail == atlas_domain::SearchResultDetail::Evidence {
                        crate::search_match_sections::matching_sections(&matches, &parent_headings)
                    } else {
                        None
                    },
                    matches,
                }
            })
            .collect(),
        page: search_page_view(result.page),
        coverage: coverage_view(result.coverage),
    }
}
pub(crate) fn content_reference_destination(
    resolution: atlas_record::source_content::ContentReferenceResolution,
    fingerprint: &str,
) -> atlas_app_model::RecordReferenceDestinationView {
    use atlas_app_model::RecordReferenceDestinationView as Destination;
    use atlas_record::source_content::{
        ContentReferenceResolution as Resolution, ContentReferenceTarget as Target,
    };
    match resolution {
        Resolution::Resolved(Target::Record { key }) => Destination::ResolvedRecord {
            target: RecordNavigationView {
                spell_rank: None,
                record_key: key.to_string(),
                owners: vec![],
                field: None,
                passage: None,
                source_fingerprint: None,
            },
        },
        Resolution::Resolved(Target::OwnedNode { key, owners }) => Destination::ResolvedEmbedded {
            target: RecordNavigationView {
                spell_rank: None,
                record_key: key.to_string(),
                source_fingerprint: navigation_fingerprint(&owners, fingerprint),
                owners,
                field: None,
                passage: None,
            },
        },
        Resolution::Resolved(Target::Url { url }) => Destination::ResolvedUrl { url },
        Resolution::UnverifiedUrl { url } => Destination::UnverifiedUrl { url },
        Resolution::Unresolved => Destination::Unresolved,
        Resolution::Blocked => Destination::Blocked,
    }
}

pub(crate) fn relationship_view(
    o: atlas_search::SourceStoredRelationship,
    fingerprint: &str,
) -> atlas_app_model::RecordRelationshipView {
    use atlas_record::source_content::{
        ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
    };
    let derived_action = matches!(
        o.details.reference_kind,
        Some(ContentReferenceKind::Action { .. })
    );
    let self_action_reference = (derived_action && o.locator.owners.is_empty()
        && matches!(&o.resolution, ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) if key == &o.locator.record))
        .then_some(true);
    atlas_app_model::RecordRelationshipView {
        self_action_reference,
        source_title: None,
        target_title: None,
        source_navigation: RecordNavigationView {
            spell_rank: None,
            record_key: o.locator.record.to_string(),
            source_fingerprint: navigation_fingerprint(&o.locator.owners, fingerprint),
            owners: o.locator.owners.clone(),
            // Structural fields retain provenance but are not readable prose selections.
            field: (o.origin == "content").then(|| o.locator.field.clone()),
            passage: None,
        },
        source: content_location(o.locator),
        ordinal: o.ordinal,
        origin: o.origin,
        kind: o.kind,
        authored_target: o.authored_target,
        occurrence_path: o.occurrence_path,
        audiences: o.details.audiences,
        availability: o.details.availability.map(field_state),
        destination: content_reference_destination(o.resolution, fingerprint),
        effect_label: None,
        contextual_target: None,
    }
}

/// Compact labels are presentation only. Explicit source labels always win.
/// Choices are distinct resolved destinations within the exact source field,
/// including separate paragraphs, never inferred from prose or screen proximity.
pub(crate) fn relationship_views(
    occurrences: Vec<atlas_search::SourceStoredRelationship>,
    fingerprint: &str,
) -> Vec<atlas_app_model::RecordRelationshipView> {
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    let eligible = |o: &atlas_search::SourceStoredRelationship| {
        o.details.label.as_ref().is_some_and(|label| {
            !label.explicit
                && label.item_family.as_deref() == Some("effect")
                && label
                    .target_name
                    .as_ref()
                    .is_some_and(|name| !name.is_empty())
        }) && matches!(
            o.resolution,
            ContentReferenceResolution::Resolved(
                ContentReferenceTarget::Record { .. } | ContentReferenceTarget::OwnedNode { .. }
            )
        )
    };
    occurrences
        .iter()
        .map(|o| {
            let mut view = relationship_view(o.clone(), fingerprint);
            if eligible(o)
                && let Some(label) = &o.details.label
            {
                let multiple = occurrences.iter().any(|other| {
                    eligible(other)
                        && other.locator == o.locator
                        && other.resolution != o.resolution
                });
                if let Some(title) = &label.target_name {
                    // This removes only a display prefix after typed classification;
                    // it is never used to decide whether a destination is an effect.
                    let short = title
                        .strip_prefix("Spell Effect: ")
                        .or_else(|| title.strip_prefix("Effect: "))
                        .unwrap_or(title);
                    view.effect_label = Some(atlas_app_model::EffectReferenceLabelView {
                        text: if multiple {
                            if short.is_empty() {
                                title.clone()
                            } else {
                                short.into()
                            }
                        } else {
                            "Effect".into()
                        },
                        title: title.clone(),
                    });
                }
            }
            view
        })
        .collect()
}
pub(crate) fn field_state(
    state: atlas_record::source_record::FieldAvailability,
) -> atlas_domain::QueryFieldState {
    use atlas_domain::QueryFieldState as Q;
    use atlas_record::source_record::FieldAvailability as A;
    match state {
        A::Value => Q::Value,
        A::Missing => Q::Missing,
        A::Null => Q::Null,
        A::Invalid { .. } => Q::Invalid,
        A::NotApplicable => Q::NotApplicable,
    }
}

pub(crate) fn navigation_fingerprint(
    owners: &[atlas_domain::OwnedContentLocator],
    fingerprint: &str,
) -> Option<String> {
    atlas_domain::OwnedContentLocator::requires_fingerprint(owners).then(|| fingerprint.to_owned())
}

/// Labels use the verified indexing locale while identifiers remain authored values.
pub(crate) fn localized_summary_view(
    record: &SourceRecordSummary,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> RecordSummaryView {
    localized_summary_view_with_display(record, retrieval, retrieval.creature_display(record, None))
}

pub(crate) fn localized_detail_summary_view(
    detail: &atlas_search::SourceRecordDetail,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> RecordSummaryView {
    localized_summary_view_with_display(
        &detail.summary,
        retrieval,
        retrieval.creature_display(&detail.summary, Some(&detail.source)),
    )
}

pub(crate) fn localized_summaries(
    summaries: &[SourceRecordSummary],
    retrieval: &atlas_search::AtlasRetrievalService,
) -> Vec<RecordSummaryView> {
    summaries
        .iter()
        .zip(retrieval.creature_displays(summaries))
        .map(|(record, display)| localized_summary_view_with_display(record, retrieval, display))
        .collect()
}

pub(crate) fn localized_summary_view_with_display(
    record: &SourceRecordSummary,
    retrieval: &atlas_search::AtlasRetrievalService,
    display: Option<atlas_search::CreatureDisplay>,
) -> RecordSummaryView {
    let mut view = record_summary_view_with_display(record, display);
    for badge in &mut view.traits {
        if let Some(label) = retrieval.trait_label(&badge.value) {
            badge.label = label.into();
        }
    }
    view
}

pub(crate) fn resolution_view(
    v: atlas_search::RecordResolutionResult,
    r: &atlas_search::AtlasRetrievalService,
) -> atlas_app_model::RecordResolutionCandidateView {
    atlas_app_model::RecordResolutionCandidateView {
        record: localized_summary_view(&v.record, r),
        query: v.query,
        normalized_query: v.normalized_query,
        match_kind: match v.match_kind {
            atlas_search::RecordResolutionMatchKind::Name => "name",
            atlas_search::RecordResolutionMatchKind::NormalizedName => "normalized_name",
            atlas_search::RecordResolutionMatchKind::Alias => "alias",
        }
        .into(),
        matched_text: v.matched_text,
        evidence: v.evidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::source_content::{
        ContentReferenceResolution, ContentReferenceTarget, SourceContentLocator,
    };

    fn summary_with_name(name: atlas_domain::SourceQueryFact<String>) -> SourceRecordSummary {
        use atlas_domain::{QueryFieldState, RecordKey, SourceQueryFact};
        SourceRecordSummary {
            key: RecordKey::parse("items:aaaaaaaaaaaaaaaa").unwrap(),
            pack_label: "Items".into(),
            document_kind: "Item".into(),
            source_type: SourceQueryFact::known("equipment".into()),
            name,
            root_kind: Some("general_equipment".into()),
            record_kind: SourceQueryFact::known(atlas_domain::RecordKind::Equipment),
            level: SourceQueryFact::known(1.into()),
            level_basis: Some(SourceLevelBasis::ItemLevel),
            spell_ritual: SourceQueryFact::unavailable(QueryFieldState::NotApplicable).unwrap(),
            rarity: SourceQueryFact::unavailable(QueryFieldState::Missing).unwrap(),
            traits: SourceQueryFact::known(vec![]),
            size: SourceQueryFact::unavailable(QueryFieldState::NotApplicable).unwrap(),
            publication_title: SourceQueryFact::unavailable(QueryFieldState::Missing).unwrap(),
            publication_remaster: SourceQueryFact::unavailable(QueryFieldState::Missing).unwrap(),
            source_path: "items/unnamed.json".into(),
            content_hash: "source-content".into(),
        }
    }

    #[test]
    fn numeric_levels_and_ranks_preserve_source_values_and_absence() {
        use atlas_domain::{QueryFieldState, SourceQueryFact};
        let mut record = summary_with_name(SourceQueryFact::known("Record".into()));
        for (number, basis, label) in [
            ("-1", SourceLevelBasis::ActorLevel, "Level -1"),
            ("0", SourceLevelBasis::ItemLevel, "Level 0"),
            ("2.5", SourceLevelBasis::ItemLevel, "Level 2.5"),
            ("4", SourceLevelBasis::SpellRank, "Rank 4"),
        ] {
            let number = serde_json::from_str::<serde_json::Number>(number).unwrap();
            record.level = SourceQueryFact::known(number.clone());
            record.level_basis = Some(basis);
            let view = record_summary_view(&record);
            assert_eq!(view.level.as_ref(), Some(&number));
            assert_eq!(view.level_basis, Some(basis));
            assert_eq!(view.level_label.as_deref(), Some(label));
        }
        record.level = SourceQueryFact::unavailable(QueryFieldState::Missing).unwrap();
        record.level_basis = None;
        let wire = serde_json::to_value(record_summary_view(&record)).unwrap();
        for key in ["level", "level_label", "level_basis"] {
            assert_eq!(wire.get(key), Some(&serde_json::Value::Null));
        }
    }

    #[test]
    fn publication_edition_preserves_known_values_and_omits_unavailable_metadata() {
        use atlas_domain::{QueryFieldState, SourceQueryFact};
        for (fact, expected) in [
            (SourceQueryFact::known(false), Some("legacy")),
            (SourceQueryFact::known(true), Some("remaster")),
            (
                SourceQueryFact::unavailable(QueryFieldState::Missing).unwrap(),
                None,
            ),
            (
                SourceQueryFact::unavailable(QueryFieldState::Null).unwrap(),
                None,
            ),
            (
                SourceQueryFact::unavailable(QueryFieldState::Invalid).unwrap(),
                None,
            ),
            (
                SourceQueryFact::unavailable(QueryFieldState::NotApplicable).unwrap(),
                None,
            ),
        ] {
            let mut source = summary_with_name(SourceQueryFact::known("Record".into()));
            source.publication_remaster = fact;
            let view = record_summary_view(&source);
            let wire = serde_json::to_value(&view).unwrap();
            assert_eq!(
                wire.get("edition").and_then(serde_json::Value::as_str),
                expected
            );
            assert_eq!(
                serde_json::from_value::<RecordSummaryView>(wire).unwrap(),
                view
            );
        }
    }

    #[test]
    fn hydrated_summary_preserves_partial_kind_and_duplicate_journal_pack_labels() {
        use crate::{executor::RetrievalExecutor, test_support::fixture_worker_with_executor};
        use atlas_search::test_support::{input, prepare_input_fixture, record};
        use serde_json::json;

        let fixture = fixture_worker_with_executor(RetrievalExecutor::from_test_fixture_factory(
            1,
            16,
            || {
                let mut source = input(
                    vec![
                        record(
                            "items",
                            "Item",
                            json!({"_id":"aaaaaaaaaaaaaaaa","name":"Unclassified feat","type":"feat"}),
                        ),
                        record(
                            "items",
                            "Item",
                            json!({"_id":"bbbbbbbbbbbbbbbb","name":"Unclassified campaign feature","type":"campaignFeature"}),
                        ),
                        record(
                            "guides",
                            "JournalEntry",
                            json!({"_id":"cccccccccccccccc","name":"Class Guide","pages":[]}),
                        ),
                        record(
                            "cards",
                            "JournalEntry",
                            json!({"_id":"dddddddddddddddd","name":"Card Guide","pages":[]}),
                        ),
                    ],
                    false,
                );
                for pack in &mut source.packs {
                    if pack.pack_id != "items" {
                        pack.label = "GM Reference".into();
                    }
                }
                Ok(prepare_input_fixture(source)?)
            },
        ));
        let keys = [
            "items:aaaaaaaaaaaaaaaa",
            "items:bbbbbbbbbbbbbbbb",
            "guides:cccccccccccccccc",
            "cards:dddddddddddddddd",
        ];
        let (_, rows) = fixture
            .worker
            .record_summaries_at(keys.iter().map(|key| key.parse().unwrap()).collect(), None)
            .unwrap();
        let row = |key: &str| rows.iter().find(|r| r.record_key == key).unwrap();
        let feat = row(keys[0]);
        assert_eq!(feat.kind_label, "Feat");
        assert_eq!(feat.kind, None);
        assert_eq!(feat.parent_kind, None);
        assert!(serde_json::to_value(feat).unwrap().get("kind").is_none());
        let campaign = row(keys[1]);
        assert_eq!(campaign.kind.as_deref(), Some("kingdom_and_warfare"));
        assert_eq!(campaign.kind_label, "Kingdom and warfare");
        for (key, pack_kind) in [
            (keys[2], "journal_pack/guides"),
            (keys[3], "journal_pack/cards"),
        ] {
            let journal = row(key);
            assert_eq!(journal.kind.as_deref(), Some("journal"));
            assert_eq!(journal.kind_label, "Journal");
            assert_eq!(journal.journal_pack_kind.as_deref(), Some(pack_kind));
            assert_eq!(journal.pack.as_deref(), Some("GM Reference"));
        }
    }

    #[test]
    fn precise_kind_on_a_summary_is_a_selectable_value() {
        use atlas_domain::SourceQueryFact;
        let mut source = summary_with_name(SourceQueryFact::known("Container".into()));
        source.source_type = SourceQueryFact::known("backpack".into());
        source.root_kind = Some("container".into());
        let view = record_summary_view(&source);
        assert_eq!(view.kind.as_deref(), Some("container"));
        assert_eq!(view.kind_label, "Container");
        assert_eq!(view.parent_kind.as_deref(), Some("all_equipment"));
        assert_eq!(view.source_type.as_deref(), Some("backpack"));
    }

    #[test]
    fn summary_unavailable_names_use_human_title_and_keep_exact_record_identity() {
        use atlas_domain::{QueryFieldState, SourceQueryFact};
        for state in [
            QueryFieldState::Missing,
            QueryFieldState::Null,
            QueryFieldState::Invalid,
            QueryFieldState::NotApplicable,
        ] {
            let source = summary_with_name(SourceQueryFact::unavailable(state).unwrap());
            let view = record_summary_view(&source);
            assert_eq!(
                (view.title.as_str(), view.record_key.as_str()),
                ("Unnamed record", "items:aaaaaaaaaaaaaaaa"),
                "{state:?}"
            );
        }
    }

    #[test]
    fn summary_authored_names_preserve_empty_and_whitespace_values() {
        for name in ["Leather Armor", "", " \t ", "  Leather Armor  "] {
            let source = summary_with_name(atlas_domain::SourceQueryFact::known(name.into()));
            assert_eq!(record_summary_view(&source).title, name);
        }
    }

    fn effect_occurrence(id: &str, title: &str) -> atlas_search::SourceStoredRelationship {
        let mut occurrence = atlas_search::SourceStoredRelationship {
            locator: SourceContentLocator {
                record: "spells:aaaaaaaaaaaaaaaa".parse().unwrap(),
                owners: vec![],
                field: "/system/description/value".into(),
            },
            ordinal: 0,
            origin: "content".into(),
            kind: "uuid".into(),
            authored_target: Some(format!("Compendium.pf2e.effects.Item.{id}")),
            occurrence_path: Some("/0/0".into()),
            resolution: ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                key: format!("effects:{id}").parse().unwrap(),
            }),
            details: Default::default(),
        };
        occurrence.details.label = Some(atlas_record::source_content::ContentReferenceLabel {
            explicit: false,
            block: "/0".into(),
            target_name: Some(title.into()),
            item_family: Some("effect".into()),
        });
        occurrence
    }

    #[test]
    fn only_derived_action_links_to_the_containing_root_receive_the_self_action_fact() {
        use atlas_record::source_content::ContentReferenceKind;
        let mut action = effect_occurrence("aaaaaaaaaaaaaaaa", "Seek");
        action.locator.record = "actions:aaaaaaaaaaaaaaaa".parse().unwrap();
        action.resolution = ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
            key: action.locator.record.clone(),
        });
        action.details.reference_kind = Some(ContentReferenceKind::Action {
            slug: "seek".into(),
        });
        let view = relationship_view(action.clone(), "snapshot");
        assert_eq!(view.self_action_reference, Some(true));
        assert_eq!(
            view.destination.record_target().unwrap().record_key,
            "actions:aaaaaaaaaaaaaaaa",
            "Resolved evidence remains available"
        );
        let mut ordinary = action.clone();
        ordinary.details.reference_kind = Some(ContentReferenceKind::Uuid);
        assert_eq!(
            relationship_view(ordinary, "snapshot").self_action_reference,
            None
        );
        let mut other = action.clone();
        other.locator.record = "spells:bbbbbbbbbbbbbbbb".parse().unwrap();
        assert_eq!(
            relationship_view(other, "snapshot").self_action_reference,
            None
        );
        action
            .locator
            .owners
            .push(atlas_domain::OwnedContentLocator {
                collection: "/items".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable("cccccccccccccccc".into()),
            });
        assert_eq!(
            relationship_view(action, "snapshot").self_action_reference,
            None
        );
    }

    #[test]
    fn compact_effects_distinguish_destinations_only_within_the_same_source_field() {
        let first = effect_occurrence("bbbbbbbbbbbbbbbb", "Spell Effect: Enlarge");
        let mut repeated = first.clone();
        repeated.ordinal = 1;
        let single = relationship_views(vec![first.clone(), repeated.clone()], "snapshot");
        assert_eq!(
            single
                .iter()
                .map(|v| v.effect_label.as_ref().unwrap().text.as_str())
                .collect::<Vec<_>>(),
            ["Effect", "Effect"]
        );

        let second =
            effect_occurrence("cccccccccccccccc", "Spell Effect: Enlarge (Heightened 4th)");
        let distinct =
            relationship_views(vec![first.clone(), repeated, second.clone()], "snapshot");
        assert_eq!(distinct[0].effect_label.as_ref().unwrap().text, "Enlarge");
        assert_eq!(
            distinct[2].effect_label.as_ref().unwrap().text,
            "Enlarge (Heightened 4th)"
        );
        assert_eq!(
            distinct[0].effect_label.as_ref().unwrap().title,
            "Spell Effect: Enlarge"
        );
        assert_eq!(distinct[0].destination, single[0].destination);

        let mut next_paragraph = second.clone();
        next_paragraph.details.label.as_mut().unwrap().block = "/1".into();
        let views = relationship_views(vec![first.clone(), next_paragraph], "snapshot");
        assert_eq!(
            views
                .iter()
                .map(|v| v.effect_label.as_ref().unwrap().text.as_str())
                .collect::<Vec<_>>(),
            ["Enlarge", "Enlarge (Heightened 4th)"]
        );

        for change in 0..3 {
            let mut separate = second.clone();
            match change {
                0 => separate.locator.record = "spells:eeeeeeeeeeeeeeee".parse().unwrap(),
                1 => separate.locator.field = "/system/details/publicNotes".into(),
                _ => separate.locator.owners.push(OwnedContentLocator {
                    collection: "/items".into(),
                    identity: atlas_domain::OwnedContentIdentity::Stable("dddddddddddddddd".into()),
                }),
            }
            let views = relationship_views(vec![first.clone(), separate], "snapshot");
            assert_eq!(
                views
                    .iter()
                    .map(|v| v.effect_label.as_ref().unwrap().text.as_str())
                    .collect::<Vec<_>>(),
                ["Effect", "Effect"]
            );
        }
    }

    #[test]
    fn claim_corpse_effect_variants_are_named_across_separate_paragraphs() {
        let mut fleshy = effect_occurrence("bbbbbbbbbbbbbbbb", "Effect: Claim Corpse - Fleshy");
        fleshy.locator.record = "actors:aaaaaaaaaaaaaaaa".parse().unwrap();
        fleshy.locator.owners.push(OwnedContentLocator {
            collection: "/items".into(),
            identity: atlas_domain::OwnedContentIdentity::Stable("dddddddddddddddd".into()),
        });
        fleshy.details.label.as_mut().unwrap().block = "/3".into();
        let mut skeletal = fleshy.clone();
        skeletal.ordinal = 1;
        skeletal.resolution =
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                key: "effects:cccccccccccccccc".parse().unwrap(),
            });
        let label = skeletal.details.label.as_mut().unwrap();
        label.block = "/4".into();
        label.target_name = Some("Effect: Claim Corpse - Skeletal".into());

        let views = relationship_views(vec![fleshy.clone(), skeletal.clone()], "snapshot");
        assert_eq!(
            views
                .iter()
                .map(|v| v.effect_label.as_ref().unwrap().text.as_str())
                .collect::<Vec<_>>(),
            ["Claim Corpse - Fleshy", "Claim Corpse - Skeletal"]
        );
        assert_eq!(
            views[0].destination,
            relationship_view(fleshy, "snapshot").destination
        );
        assert_eq!(
            views[1].destination,
            relationship_view(skeletal, "snapshot").destination
        );
    }

    #[test]
    fn explicit_unresolved_and_non_effect_references_keep_their_source_labels() {
        let first = effect_occurrence("bbbbbbbbbbbbbbbb", "Spell Effect: Enlarge");
        for change in 0..5 {
            let mut other = effect_occurrence("cccccccccccccccc", "Effect: Not proof of a family");
            match change {
                0 => other.details.label.as_mut().unwrap().explicit = true,
                1 => other.details.label.as_mut().unwrap().item_family = Some("spell".into()),
                2 => other.resolution = ContentReferenceResolution::Unresolved,
                3 => other.details.label.as_mut().unwrap().target_name = None,
                _ => other.details.label = None,
            }
            let views = relationship_views(vec![first.clone(), other], "snapshot");
            assert_eq!(views[0].effect_label.as_ref().unwrap().text, "Effect");
            assert!(views[1].effect_label.is_none());
        }
    }

    #[test]
    fn relationship_source_navigation_preserves_actual_occurrence_not_incoming_seed() {
        let source_key: atlas_domain::RecordKey = "actors:aaaaaaaaaaaaaaaa".parse().unwrap();
        let seed_key: atlas_domain::RecordKey = "items:bbbbbbbbbbbbbbbb".parse().unwrap();
        for (owners, expected_fingerprint) in [
            (vec![], None),
            (
                vec![OwnedContentLocator {
                    collection: "items".into(),
                    identity: atlas_domain::OwnedContentIdentity::Stable("cccccccccccccccc".into()),
                }],
                None,
            ),
            (
                vec![OwnedContentLocator {
                    collection: "items".into(),
                    identity: atlas_domain::OwnedContentIdentity::SnapshotLocal { index: 4 },
                }],
                Some("current-generation"),
            ),
        ] {
            for ordinal in [0, 3] {
                let locator = SourceContentLocator {
                    record: source_key.clone(),
                    owners: owners.clone(),
                    field: "/system/description/value".into(),
                };
                let view = relationship_view(
                    atlas_search::SourceStoredRelationship {
                        locator: locator.clone(),
                        ordinal,
                        origin: "content".into(),
                        kind: "uuid".into(),
                        authored_target: None,
                        occurrence_path: Some(format!("/p/{ordinal}")),
                        resolution: ContentReferenceResolution::Resolved(
                            ContentReferenceTarget::Record {
                                key: seed_key.clone(),
                            },
                        ),
                        details: Default::default(),
                    },
                    "current-generation",
                );
                assert_eq!(
                    serde_json::to_value(&view.source).unwrap(),
                    serde_json::json!({
                        "record": source_key.to_string(),
                        "embedded_path": owners,
                        "field": "/system/description/value",
                    })
                );
                assert_eq!(view.source_navigation.record_key, source_key.to_string());
                assert_eq!(view.source_navigation.owners, owners);
                assert_eq!(
                    view.source_navigation.field.as_deref(),
                    Some("/system/description/value")
                );
                assert_eq!(
                    view.source_navigation.source_fingerprint,
                    expected_fingerprint.map(str::to_owned)
                );
                assert!(view.source_navigation.passage.is_none());
                assert_eq!(view.ordinal, ordinal);
                assert_eq!(
                    view.destination.record_target().unwrap().record_key,
                    seed_key.to_string()
                );
            }
        }
    }
}
