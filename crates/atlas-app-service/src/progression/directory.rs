use super::{access, graph};
use crate::AppServiceResult;
use crate::presentation::{class_reader, reference_profiles};
use atlas_app_model::{
    ProgressionBrowseCategory, ProgressionDirectoryEntryView, ProgressionDirectoryGroupView,
    ProgressionFamilyView, RecordBodyView, RecordNavigationView,
};
use atlas_app_model::{
    ProgressionFamilyDetails as Details, ProgressionFeatGroupPool as Pool,
    ProgressionFeatGroupSelection as Selection, ProgressionFeatPoolView, ProgressionPoolLevelKind,
};
use atlas_domain::{
    QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, RecordKey, SourceRecordSummary,
};
use atlas_record::{
    progression::access::{ARCHETYPES_JOURNAL, AccessMechanism},
    source_record::SourceNodeView,
};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest, ListRecordsRequest, SearchPage};
use std::collections::{BTreeMap, BTreeSet};

use ProgressionBrowseCategory::{Ancestries, Archetypes, Classes};

pub(super) fn build(
    retrieval: &AtlasRetrievalService,
    category: ProgressionBrowseCategory,
) -> AppServiceResult<Vec<ProgressionDirectoryGroupView>> {
    let filter = QueryPredicate::new(match category {
        Classes => kinds(&["class"]),
        Ancestries => kinds(&["ancestry", "heritage"]),
        Archetypes => QueryExpression::SetMatch {
            field: "traits".into(),
            op: QuerySetMatch::IncludesAny,
            values: ["dedication", "class-archetype"]
                .into_iter()
                .map(String::from)
                .collect(),
        },
        _ => return Ok(Vec::new()),
    });
    let records = directory_records(retrieval, &filter)?;
    let keys = records
        .iter()
        .map(|record| record.key.clone())
        .collect::<Vec<_>>();
    let heritage = if category == Ancestries {
        retrieval
            .progression_heritages()?
            .into_iter()
            .map(|entry| (entry.key, (entry.parent, entry.versatile)))
            .collect()
    } else {
        BTreeMap::new()
    };
    let archetype_keys = if category == Archetypes {
        retrieval
            .feat_access_to(&keys)?
            .into_iter()
            .map(|route| route.fact)
            .filter(|route| {
                matches!(
                    route.mechanism,
                    AccessMechanism::ClassArchetypeDedication { .. }
                ) && retrieval.is_pf2e_record(&route.source.record)
            })
            .map(|route| route.target)
            .collect()
    } else {
        BTreeSet::new()
    };
    let mut journals = match category {
        Classes => retrieval.progression_journal_links(&keys, None)?,
        Archetypes => retrieval.progression_journal_links(&keys, Some(ARCHETYPES_JOURNAL))?,
        _ => BTreeMap::new(),
    };

    let attributes = if category == Classes {
        retrieval
            .progression_class_attributes(&keys)?
            .into_iter()
            .map(|(key, abilities)| {
                (
                    key,
                    abilities
                        .iter()
                        .map(|ability| reference_profiles::attribute_label(ability))
                        .collect::<Vec<_>>()
                        .join(" or "),
                )
            })
            .collect::<BTreeMap<_, _>>()
    } else {
        BTreeMap::new()
    };
    let layout: &[(&str, &str)] = match category {
        Classes => &[("classes", "Classes")],
        Ancestries => &[
            ("common", "Common"),
            ("uncommon", "Uncommon"),
            ("rare", "Rare"),
            ("other", "Other ancestries"),
            ("versatile", "Versatile heritages"),
            ("unlinked", "Other heritages"),
        ],
        Archetypes => &[
            ("multiclass", "Multiclass"),
            ("class", "Class archetypes"),
            ("other", "Other archetypes"),
        ],
        _ => &[],
    };

    let mut heritage_counts = BTreeMap::<&RecordKey, usize>::new();
    for (parent, versatile) in heritage.values() {
        if let Some(parent) = parent.as_ref().filter(|_| !versatile) {
            *heritage_counts.entry(parent).or_default() += 1;
        }
    }
    let mut groups = BTreeMap::<&str, Vec<ProgressionDirectoryEntryView>>::new();
    for record in &records {
        let group = match category {
            Classes => "classes",
            Ancestries
                if record
                    .source_type
                    .as_value()
                    .is_some_and(|kind| kind == "heritage") =>
            {
                match heritage.get(&record.key) {
                    Some((_, true)) => "versatile",
                    Some((Some(_), false)) => continue,
                    _ => "unlinked",
                }
            }
            Ancestries => match record.rarity.as_value().map(String::as_str) {
                Some("common") => "common",
                Some("uncommon") => "uncommon",
                Some("rare") => "rare",
                _ => "other",
            },
            Archetypes if has_trait(record, "multiclass") => "multiclass",
            Archetypes if archetype_keys.contains(&record.key) => "class",
            Archetypes => "other",
            _ => continue,
        };
        let mut node = graph::record_node(retrieval, record);
        let journal = journals.remove(&record.key).map(|linked| {
            if category == Archetypes {
                node.label = linked.title;
            }
            crate::definitions::record_navigation(
                linked.journal,
                vec![linked.page],
                retrieval.source_fingerprint(),
            )
        });
        let detail = attributes.get(&record.key).cloned().or_else(|| {
            (category == Archetypes && node.label != super::record_title(record))
                .then(|| super::record_title(record))
        });
        groups
            .entry(group)
            .or_default()
            .push(ProgressionDirectoryEntryView {
                node,
                explorable: false,
                source: record.publication_title.as_value().cloned(),
                detail,
                journal,
                heritage_count: heritage_counts
                    .get(&record.key)
                    .copied()
                    .unwrap_or_default(),
            });
    }
    let mut groups = layout
        .iter()
        .filter_map(|(key, label)| {
            let mut entries = groups.remove(key)?;
            if category == Archetypes {
                entries.sort_by_key(|entry| atlas_domain::normalize_record_name(&entry.node.label));
            }
            Some(ProgressionDirectoryGroupView {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                entries,
            })
        })
        .collect::<Vec<_>>();
    let entries = groups.iter_mut().flat_map(|group| group.entries.iter_mut());
    let keys = entries
        .filter_map(|entry| entry.node.navigation.as_ref())
        .map(|destination| {
            RecordKey::parse(&destination.record_key).map_err(graph::invalid_artifact)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let explorable = retrieval.progression_record_keys(&keys)?;
    for (entry, key) in groups
        .iter_mut()
        .flat_map(|group| &mut group.entries)
        .zip(keys)
    {
        entry.explorable = explorable.contains(&key);
    }
    Ok(groups)
}

fn kinds(values: &[&str]) -> QueryExpression {
    QueryExpression::In {
        field: "kind".into(),
        values: values
            .iter()
            .map(|kind| QueryLiteral::String((*kind).into()))
            .collect(),
    }
}

fn has_trait(record: &SourceRecordSummary, expected: &str) -> bool {
    record
        .traits
        .as_value()
        .is_some_and(|traits| traits.iter().any(|value| value == expected))
}

fn directory_records(
    retrieval: &AtlasRetrievalService,
    filter: &QueryPredicate,
) -> AppServiceResult<Vec<SourceRecordSummary>> {
    let mut records = Vec::new();
    let mut number = 1;
    loop {
        let page = SearchPage::new(number, 100)?;
        let result = retrieval.list_records(ListRecordsRequest::new(Some(filter), page))?;
        records.extend(
            result
                .records
                .into_iter()
                .filter(|record| retrieval.is_pf2e_record(&record.key)),
        );
        if !result.page.has_more {
            return Ok(records);
        }
        number += 1;
    }
}

pub(super) fn is_archetype(record: &SourceRecordSummary) -> bool {
    has_trait(record, "dedication") || has_trait(record, "class-archetype")
}

pub(super) fn family(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<ProgressionFamilyView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(other_family());
    }
    let key = &record.key;
    match record.source_type.as_value().map(String::as_str) {
        Some("class") => class_family(retrieval, record),
        Some("ancestry") => {
            let choices = retrieval
                .progression_heritages()?
                .into_iter()
                .filter(|entry| entry.parent.as_ref() == Some(key))
                .map(|entry| entry.key)
                .collect::<Vec<_>>();
            Ok(ProgressionFamilyView {
                details: Details::Ancestry {
                    choices: nodes(retrieval, &choices)?,
                },
                feat_pools: feat_pool(
                    Pool::Ancestry {},
                    "Ancestry",
                    retrieval.native_ancestry_feat_levels(key)?,
                )
                .into_iter()
                .collect(),
            })
        }
        Some("heritage") => {
            let entry = retrieval
                .progression_heritages()?
                .into_iter()
                .find(|entry| &entry.key == key);
            let versatile = entry.as_ref().is_some_and(|entry| entry.versatile);
            let parent = if let Some(key) = entry.and_then(|entry| entry.parent) {
                nodes(retrieval, &[key])?.into_iter().next()
            } else {
                None
            };
            let mut feat_pools = Vec::new();
            if versatile && let Some(progression) = retrieval.read_progression(key)? {
                for access in progression.ancestry_access {
                    let trait_key = &access.trait_key;
                    let levels = retrieval.ancestry_feat_pool_levels(trait_key)?;
                    let label = retrieval.trait_label(trait_key).unwrap_or(trait_key);
                    let Some(mut pool) = feat_pool(
                        Pool::Heritage {
                            trait_key: trait_key.clone(),
                        },
                        label,
                        levels,
                    ) else {
                        continue;
                    };
                    pool.source = Some(Box::new(access::source_evidence(
                        retrieval,
                        &access.locator,
                        "Feat access source",
                        None,
                    )));
                    feat_pools.push(pool);
                }
            }
            Ok(ProgressionFamilyView {
                details: Details::Heritage {
                    parent: parent.map(Box::new),
                    versatile,
                },
                feat_pools,
            })
        }
        _ if is_archetype(record) => {
            let offered_levels = access::archetype_offers(retrieval, key)?
                .iter()
                .map(|route| route.fact.mechanism.level())
                .collect::<BTreeSet<_>>();
            Ok(ProgressionFamilyView {
                details: Details::Archetype,
                feat_pools: feat_pool(
                    Pool::Archetype {},
                    "Archetype",
                    offered_levels.into_iter().map(Some),
                )
                .into_iter()
                .collect(),
            })
        }
        _ => Ok(other_family()),
    }
}

fn nodes(
    retrieval: &AtlasRetrievalService,
    keys: &[RecordKey],
) -> AppServiceResult<Vec<atlas_app_model::ProgressionGraphNodeView>> {
    Ok(retrieval
        .get_records(GetRecordsRequest { record_keys: keys })?
        .records
        .iter()
        .map(|record| graph::record_node(retrieval, record))
        .collect())
}

fn class_family(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
) -> AppServiceResult<ProgressionFamilyView> {
    let key = &record.key;
    let sources = retrieval.read_source_records(std::slice::from_ref(key))?;
    let Some(SourceNodeView::Item(item)) = sources.first().and_then(|source| source.node_at(&[]))
    else {
        return Ok(other_family());
    };
    let Some(mut body) = reference_profiles::item(item) else {
        return Ok(other_family());
    };
    reference_profiles::resolve_links(&mut body, retrieval)?;
    let RecordBodyView::Class(mut profile) = body else {
        return Ok(other_family());
    };
    class_reader::attach_advancement_choices(&mut profile.advancement, record);
    let journal: Option<RecordNavigationView> = retrieval
        .progression_journal_links(std::slice::from_ref(key), None)?
        .remove(key)
        .map(|linked| {
            crate::definitions::record_navigation(
                linked.journal,
                vec![linked.page],
                retrieval.source_fingerprint(),
            )
        });
    let feat_levels = retrieval.class_feat_pool_levels(key)?;
    let feature_keys = profile
        .advancement
        .features()
        .filter_map(|feature| feature.grant.navigation.as_ref())
        .filter_map(|destination| RecordKey::parse(&destination.record_key).ok())
        .collect::<Vec<_>>();
    let explorable_features = retrieval
        .progression_record_keys(&feature_keys)?
        .into_iter()
        .map(|key| key.to_string())
        .collect();
    Ok(ProgressionFamilyView {
        details: Details::Class {
            advancement: Box::new(profile.advancement),
            journal: journal.map(Box::new),
            explorable_features,
        },
        feat_pools: feat_pool(Pool::Class {}, "Class", feat_levels)
            .into_iter()
            .collect(),
    })
}

fn other_family() -> ProgressionFamilyView {
    ProgressionFamilyView {
        details: Details::Other,
        feat_pools: vec![],
    }
}

fn feat_pool(
    pool: Pool,
    label: &str,
    levels: impl IntoIterator<Item = Option<u8>>,
) -> Option<ProgressionFeatPoolView> {
    let level_kind = match pool {
        Pool::Archetype {} => ProgressionPoolLevelKind::Offered,
        Pool::Ancestry {} | Pool::Heritage { .. } | Pool::Class {} => {
            ProgressionPoolLevelKind::Printed
        }
    };
    let mut levels = levels.into_iter().peekable();
    levels.peek()?;
    let selections = std::iter::once(Selection::Any {})
        .chain(levels.map(|level| match level {
            Some(level) => Selection::Level { level },
            None => Selection::Unlisted {},
        }))
        .collect();
    Some(ProgressionFeatPoolView {
        pool,
        label: label.to_string(),
        level_kind,
        selections,
        source: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pools_advertise_only_available_groups_and_their_level_meaning() {
        assert_eq!(feat_pool(Pool::Class {}, "Class", []), None);
        for pool in [
            Pool::Class {},
            Pool::Ancestry {},
            Pool::Heritage {
                trait_key: "elf".into(),
            },
        ] {
            let descriptor = feat_pool(pool.clone(), "Pool", [Some(1), Some(5), None]).unwrap();
            assert_eq!(descriptor.pool, pool);
            assert_eq!(descriptor.level_kind, ProgressionPoolLevelKind::Printed);
            assert_eq!(
                descriptor.selections,
                [
                    Selection::Any {},
                    Selection::Level { level: 1 },
                    Selection::Level { level: 5 },
                    Selection::Unlisted {},
                ]
            );
        }
        let offered = feat_pool(Pool::Archetype {}, "Archetype", [Some(4)]).unwrap();
        assert_eq!(offered.level_kind, ProgressionPoolLevelKind::Offered);
        assert_eq!(
            offered.selections,
            [Selection::Any {}, Selection::Level { level: 4 }]
        );
    }
}
