use super::{access, graph};
use crate::AppServiceResult;
use crate::presentation::{class_reader, reference_profiles};
use atlas_app_model::{
    ProgressionBrowseCategory, ProgressionDirectoryEntryView, ProgressionDirectoryGroupView,
    ProgressionFamilyView,
};
use atlas_app_model::{
    ProgressionFamilyDetails as Details, ProgressionFeatGroupPool as Pool,
    ProgressionFeatGroupSelection as Selection, ProgressionFeatPoolView, ProgressionPoolLevelKind,
};
use atlas_domain::{
    QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, RecordKey, SourceRecordSummary,
};
use atlas_record::progression::access::{ARCHETYPES_JOURNAL, AccessMechanism};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest, ListRecordsRequest, SearchPage};
use std::collections::{BTreeMap, BTreeSet};

use ProgressionBrowseCategory::{Ancestries, Archetypes, Classes};

fn feats(
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<Vec<ProgressionDirectoryGroupView>> {
    use atlas_app_model::ProgressionSubjectView;
    use atlas_search::PoolKey;

    let entry = |key, label: String| -> AppServiceResult<_> {
        Ok(ProgressionDirectoryEntryView {
            node: ProgressionSubjectView {
                label,
                subject: super::collections::subject(&key)?,
                visit_scope: None,
                related: vec![],
                level: None,
                navigation: None,
                identity: None,
                fact: None,
                facts: vec![],
                qualifications: vec![],
                spell_search: None,
                option_count: None,
            },
            explorable: true,
            source: None,
            detail: None,
            journal: None,
            heritage_count: 0,
        })
    };
    let mut groups = vec![ProgressionDirectoryGroupView {
        key: "general".into(),
        label: "General and skill feats".into(),
        entries: vec![
            entry(PoolKey::General, "General feats".into())?,
            entry(PoolKey::Skill, "Skill feats".into())?,
        ],
    }];
    let mut classes = Vec::new();
    for class in directory_records(retrieval, &QueryPredicate::new(kinds(&["class"])))? {
        classes.push(entry(
            PoolKey::Class(class.key.clone()),
            super::record_title(&class),
        )?);
    }
    if !classes.is_empty() {
        groups.push(ProgressionDirectoryGroupView {
            key: "classes".into(),
            label: "Class feats".into(),
            entries: classes,
        });
    }
    Ok(groups)
}

pub(super) fn build(
    retrieval: &AtlasRetrievalService,
    category: ProgressionBrowseCategory,
) -> AppServiceResult<Vec<ProgressionDirectoryGroupView>> {
    let filter = QueryPredicate::new(match category {
        ProgressionBrowseCategory::Feats => return feats(retrieval),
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
        let detail = if category == Archetypes {
            dedication_detail(&node.label, super::record_title(record))
        } else {
            attributes.get(&record.key).cloned()
        };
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

fn dedication_detail(title: &str, feat: String) -> Option<String> {
    (feat != title && feat.strip_suffix(" Dedication") != Some(title)).then_some(feat)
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
    finder: bool,
) -> AppServiceResult<ProgressionFamilyView> {
    if !retrieval.is_pf2e_record(&record.key) {
        return Ok(other_family());
    }
    let key = &record.key;
    match record.source_type.as_value().map(String::as_str) {
        Some("class") => class_family(retrieval, record, finder),
        Some("ancestry") if finder => Ok(ProgressionFamilyView {
            details: Details::Ancestry { choices: vec![] },
            feat_pools: vec![],
        }),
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
            if !finder
                && versatile
                && let Some(progression) = retrieval.read_progression(key)?
            {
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
        _ if finder && is_archetype(record) => Ok(ProgressionFamilyView {
            details: Details::Archetype,
            feat_pools: vec![],
        }),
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
) -> AppServiceResult<Vec<atlas_app_model::ProgressionSubjectView>> {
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
    finder: bool,
) -> AppServiceResult<ProgressionFamilyView> {
    let key = &record.key;
    let Some(schedule) = retrieval.class_schedule(key)? else {
        return Ok(other_family());
    };
    let advancement = class_reader::advancement(key, &schedule, retrieval, None)?;
    let journal = schedule
        .chapter
        .as_ref()
        .map(|chapter| class_reader::chapter_link(retrieval, chapter));
    let feat_levels = if finder {
        Default::default()
    } else {
        retrieval.class_feat_pool_levels(key)?
    };
    let feature_keys = advancement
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
            advancement: Box::new(advancement),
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
    fn only_the_ordinary_dedication_title_is_redundant() {
        assert_eq!(dedication_detail("Scout", "Scout".into()), None);
        assert_eq!(dedication_detail("Scout", "Scout Dedication".into()), None);
        let variant = "Scout Dedication (Legacy)";
        assert_eq!(
            dedication_detail("Scout", variant.into()).as_deref(),
            Some(variant)
        );
    }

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
    #[test]
    fn class_read_and_family_share_the_checked_roster_and_chapter() {
        use atlas_app_model::{ClassFeatureKind, RecordBodyView};
        use atlas_record::progression::class_sources::{CLASSES, JOURNAL_SHA256};
        use atlas_search::test_support::{input, open_input_fixture, record};
        use serde_json::json;

        let sources = ["cleric", "kineticist", "witch"]
            .map(|slug| CLASSES.iter().find(|c| c.slug == slug).unwrap());
        let pages = sources
            .iter()
            .map(|c| {
                json!({"_id":c.page,"name":c.slug,"type":"text","text":{
            "format":1,"content":"<h2>Class Features</h2><p>Chapter text</p>"}})
            })
            .collect::<Vec<_>>();
        let mut journal = record(
            "journals",
            "JournalEntry",
            json!({"_id":"kzxu2dI7tFxv6Ix6","name":"Classes","pages":pages}),
        );
        journal.content_hash = JOURNAL_SHA256.into();
        let mut records = vec![journal];
        let feature = |name: &str, level| json!({"name":name,"level":level,"uuid":"Compendium.pf2e.classfeatures.Item.TestDoctrine0001"});
        for source in sources {
            let items = match source.slug {
                "cleric" => {
                    json!({"base":feature("Doctrine",1),"later":feature("First Doctrine",7),"again":feature("First Doctrine",13),
                    "unplaced":{"name":"Unplaced","uuid":"Compendium.pf2e.classfeatures.Item.TestMissing00001"}})
                }
                _ => json!({}),
            };
            let mut class = record(
                "classes",
                "Item",
                json!({"_id":source.id,"name":source.slug,"type":"class","system":{
                    "description":{"value":format!("<p>@UUID[Compendium.pf2e.journals.JournalEntry.kzxu2dI7tFxv6Ix6.JournalEntryPage.{}]</p>",source.page)},
                    "items":items,"keyAbility":{"value":["wis","dex"]},"classFeatLevels":{"value":[1,2,10]},
                    "perception":2,"savingThrows":{"fortitude":0,"reflex":1,"will":2},
                    "defenses":{"unarmored":1,"light":0,"medium":0,"heavy":0},"attacks":{"simple":1,"martial":0}
                }}),
            );
            // Synthetic source identities select reviewed policies for this fixture.
            class.content_hash = source.sha256.into();
            records.push(class);
        }
        records.push(record("classes","Item",json!({"_id":"TestCustom000001","name":"Custom","type":"class","system":{"classFeatLevels":{"value":[1]}}})));
        records.push(record("classfeatures","Item",json!({"_id":"TestDoctrine0001","name":"Doctrine","type":"feat","system":{"category":"classfeature","level":{"value":2}}})));
        let mut data = input(records, false);
        data.context.reference_preparation = Some(super::super::graph_preparation());
        let hash = data.context.preparation_sha256().unwrap();
        for entry in &mut data.records {
            entry.preparation_context_hash.clone_from(&hash);
        }
        let (retrieval, _artifact) = open_input_fixture(data).unwrap();
        let custom = "classes:TestCustom000001".parse().unwrap();
        assert!(!retrieval.record_has_progression(&custom).unwrap());
        assert!(
            retrieval
                .progression_class_feat_levels(&custom)
                .unwrap()
                .is_empty()
        );
        for source in sources {
            let key = RecordKey::parse(&format!("classes:{}", source.id)).unwrap();
            let summary = retrieval
                .get_records(GetRecordsRequest {
                    record_keys: std::slice::from_ref(&key),
                })
                .unwrap()
                .records
                .remove(0);
            let Some(RecordBodyView::Class(read)) =
                class_reader::profile(&retrieval, &key).unwrap()
            else {
                panic!("class")
            };
            retrieval.reset_read_metrics();
            let Details::Class {
                advancement,
                journal,
                ..
            } = class_family(&retrieval, &summary, false).unwrap().details
            else {
                panic!("class family")
            };
            assert_eq!(retrieval.read_metrics().source_body_decodes, 0);
            assert_eq!(*advancement, read.advancement);
            assert_eq!(*journal.unwrap(), read.journal.unwrap().navigation);
            assert_eq!(read.perception.value.as_deref(), Some("Expert"));
            assert_eq!(read.fortitude.value.as_deref(), Some("Untrained"));
            assert_eq!(read.heavy_armor.value.as_deref(), Some("Untrained"));
            assert_eq!(
                read.key_attributes
                    .value
                    .unwrap()
                    .iter()
                    .map(|v| v.value.as_str())
                    .collect::<Vec<_>>(),
                ["wis", "dex"]
            );
            assert_eq!(
                retrieval.progression_class_feat_levels(&key).unwrap(),
                [1, 2, 10]
            );
            match source.slug {
                "cleric" => {
                    assert_eq!(advancement.unplaced_features.len(), 1);
                    let placed = advancement
                        .levels
                        .iter()
                        .flat_map(|row| row.features.iter().map(move |f| (row.level, f.kind)))
                        .collect::<Vec<_>>();
                    assert_eq!(
                        placed,
                        [
                            (1, ClassFeatureKind::Choice),
                            (7, ClassFeatureKind::ChoiceBenefit),
                            (13, ClassFeatureKind::ChoiceBenefit)
                        ]
                    );
                    let slots = retrieval
                        .class_schedule(&key)
                        .unwrap()
                        .unwrap()
                        .features
                        .value
                        .unwrap();
                    assert_eq!(
                        slots.iter().filter(|slot| slot.receipt.is_some()).count(),
                        3
                    );
                    assert_ne!(slots[0].receipt, slots[1].receipt);
                }
                "witch" => assert_eq!(
                    read.casting_choice.unwrap().label,
                    "Tradition determined by your patron"
                ),
                "kineticist" => assert_eq!(read.class_dc.as_deref(), Some("Trained")),
                _ => unreachable!(),
            }
        }
    }
}
