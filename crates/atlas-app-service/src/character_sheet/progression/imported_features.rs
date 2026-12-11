//! Place only imported occurrences that have a checked grant in this build's class.
use super::super::{normalize::NormalizedImport, owned::Placement, *};
use atlas_foundry_model::generated::FeatSystemSourceCategory;
use atlas_record::{
    progression::access::{checked_class_grant_level, native_option},
    source_content::{ContentReferenceResolution, ContentReferenceTarget},
    source_record::{
        ItemSourceView, SourceBackedRecord, SourceNodeView, alchemist_discovery_grant,
        class_option_tag, literal_feature_grants,
    },
};
use atlas_search::{SourceRelationshipDirection, SourceRelationshipRequest};
use std::collections::{BTreeSet, HashSet};

pub(in crate::character_sheet) enum ImportedFeature {
    Scheduled {
        level: i64,
        rule: RecordKey,
    },
    Choice {
        chooser: String,
        rule: RecordKey,
    },
    Action {
        rule: RecordKey,
        cost: Option<atlas_app_model::ActionCostView>,
    },
}

struct Candidates<'a> {
    occurrence: &'a super::super::normalize::ImportOccurrence,
    manual: Option<&'a RecordKey>,
    keys: BTreeSet<RecordKey>,
}

pub(in crate::character_sheet) fn placements(
    sheet: &PathbuilderSheet,
    model: &NormalizedImport,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<HashMap<String, ImportedFeature>> {
    let Some(retrieval) = retrieval else {
        return Ok(HashMap::new());
    };
    match &sheet.dual_class {
        ImportedField::Missing | ImportedField::Null => {}
        ImportedField::Value(label) if label.trim().is_empty() => {}
        _ => return Ok(HashMap::new()),
    }
    let Some(class) = model
        .occurrences
        .iter()
        .find(|entry| entry.id == "class")
        .and_then(|entry| entry.record_key.as_ref())
        .filter(|key| retrieval.is_pf2e_record(key))
    else {
        return Ok(HashMap::new());
    };
    let manual: HashMap<_, _> = reference
        .into_iter()
        .flat_map(|reference| &reference.abilities)
        .filter_map(|ability| Some((ability.key.as_str(), ability.manual.as_ref()?)))
        .collect();
    let mut candidates = Vec::new();
    let mut resolved_labels = HashMap::<&str, BTreeSet<RecordKey>>::new();
    for occurrence in model
        .occurrences
        .iter()
        .filter(|entry| matches!(entry.placement, Placement::Special))
    {
        let override_key = occurrence
            .ability_key
            .as_deref()
            .and_then(|key| manual.get(key))
            .copied();
        let keys = match resolved_labels.entry(occurrence.label.as_str()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.get().clone(),
            std::collections::hash_map::Entry::Vacant(entry) => entry
                .insert(
                    retrieval
                        .resolve_record(ResolveRecordRequest {
                            query: &occurrence.label,
                            filter: None,
                        })?
                        .into_iter()
                        .map(|result| result.record.key)
                        .filter(|key| retrieval.is_pf2e_record(key))
                        .collect::<BTreeSet<_>>(),
                )
                .clone(),
        };
        if !keys.is_empty() {
            candidates.push(Candidates {
                occurrence,
                manual: override_key,
                keys,
            });
        }
    }
    if candidates.is_empty() {
        return Ok(HashMap::new());
    }

    let grants = scheduled_grants(retrieval, class, sheet.level)?;
    let keys: Vec<_> = grants
        .keys()
        .chain(candidates.iter().flat_map(|candidate| &candidate.keys))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut sources = HashMap::new();
    for batch in keys.chunks(256) {
        sources.extend(
            retrieval
                .read_source_records(batch)?
                .into_iter()
                .map(|source| (source.key().clone(), source)),
        );
    }
    let lookup = |key: &RecordKey| sources.get(key).and_then(class_feature);
    let mut placements = HashMap::new();
    let mut selected = HashMap::<String, (&str, &RecordKey)>::new();
    let mut ambiguous_choices = HashSet::new();

    for (chooser, levels) in &grants {
        let Some((item, tag)) = lookup(chooser)
            .filter(|_| levels.len() == 1 && levels.contains(&1))
            .and_then(|item| Some((item, class_option_tag(item)?)))
        else {
            continue;
        };
        let node = SourceNodeView::Item(item);
        let Some(name) = node.name().value() else {
            continue;
        };
        let mut options = candidates.iter().flat_map(|candidate| {
            candidate.keys.iter().filter_map(|key| {
                if candidate.manual.is_some_and(|manual| manual != key) {
                    return None;
                }
                let (tags, _) = native_option(sources.get(key)?)?;
                tags.contains(&tag).then_some((candidate.occurrence, key))
            })
        });
        let Some((occurrence, key)) = options.next() else {
            continue;
        };
        if options.next().is_some() {
            continue;
        }
        if placements.contains_key(&occurrence.id) || ambiguous_choices.contains(&occurrence.id) {
            placements.remove(&occurrence.id);
            ambiguous_choices.insert(occurrence.id.clone());
            selected.retain(|_, (id, _)| *id != occurrence.id.as_str());
            continue;
        }
        placements.insert(
            occurrence.id.clone(),
            ImportedFeature::Choice {
                chooser: if tag == "alchemist-research-field" {
                    "Research field".into()
                } else {
                    name.to_string()
                },
                rule: key.clone(),
            },
        );
        selected.insert(tag, (occurrence.id.as_str(), key));
    }

    let research_field = selected
        .get("alchemist-research-field")
        .and_then(|(_, key)| lookup(key));
    let mut variants = HashMap::new();
    let mut scheduled = grants.clone();
    for (key, levels) in &grants {
        if let Some(parent) = lookup(key) {
            for uuid in literal_feature_grants(parent) {
                if let Some(child) = resolve_grant(retrieval, &uuid)?
                    && lookup(&child).is_some()
                {
                    scheduled.entry(child).or_default().extend(levels);
                }
            }
            if let Some(field) = research_field
                && let Some(uuid) = alchemist_discovery_grant(parent, field)
                && let Some(variant) = resolve_grant(retrieval, &uuid)?
            {
                variants.insert(key.clone(), variant);
            }
        }
    }
    let variant_keys = variants.values().cloned().collect::<BTreeSet<_>>();
    let checked_variants = retrieval
        .read_source_records(&variant_keys.into_iter().collect::<Vec<_>>())?
        .into_iter()
        .filter(|source| class_feature(source).is_some())
        .map(|source| source.key().clone())
        .collect::<HashSet<_>>();
    variants.retain(|key, variant| {
        if !checked_variants.contains(variant) {
            return false;
        }
        scheduled
            .entry(variant.clone())
            .or_default()
            .extend(&grants[key]);
        true
    });

    for candidate in candidates {
        let id = &candidate.occurrence.id;
        if placements.contains_key(id) || ambiguous_choices.contains(id) {
            continue;
        }
        let mut matches = candidate.keys.iter().filter_map(|key| {
            if candidate
                .manual
                .is_some_and(|manual| manual != key && variants.get(key) != Some(manual))
            {
                return None;
            }
            let levels = scheduled.get(key)?;
            lookup(key)?;
            Some((key, levels))
        });
        let Some((key, levels)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() || levels.len() != 1 {
            continue;
        }
        let Some(level) = levels.first().copied() else {
            continue;
        };
        if candidate.manual.is_none()
            && let Some(source) = lookup(key)
            && let Some((rule, cost)) = granted_action(retrieval, source, &candidate, &sources)?
        {
            placements.insert(id.clone(), ImportedFeature::Action { rule, cost });
            continue;
        }
        let rule = candidate
            .manual
            .or_else(|| variants.get(key))
            .unwrap_or(key)
            .clone();
        placements.insert(id.clone(), ImportedFeature::Scheduled { level, rule });
    }
    Ok(placements)
}

fn granted_action(
    retrieval: &AtlasRetrievalService,
    feature: ItemSourceView<'_>,
    candidate: &Candidates<'_>,
    sources: &HashMap<RecordKey, SourceBackedRecord>,
) -> AppServiceResult<Option<(RecordKey, Option<atlas_app_model::ActionCostView>)>> {
    let named_actions = candidate
        .keys
        .iter()
        .filter_map(|key| {
            let SourceNodeView::Item(item) = SourceNodeView::from(sources.get(key)?.source())
            else {
                return None;
            };
            (item.family() == "action").then_some((key, item))
        })
        .collect::<HashMap<_, _>>();
    if named_actions.is_empty() {
        return Ok(None);
    }
    let mut result = None;
    for uuid in literal_feature_grants(feature) {
        if let Some(key) = resolve_grant(retrieval, &uuid)?
            && let Some(&item) = named_actions.get(&key)
        {
            if result.is_some() {
                return Ok(None);
            }
            result = Some((key, crate::presentation::item_action_cost(item).value));
        }
    }
    Ok(result)
}

fn class_feature(source: &SourceBackedRecord) -> Option<ItemSourceView<'_>> {
    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) =
        SourceNodeView::from(source.source())
    else {
        return None;
    };
    (item.feat_category().value() == Some(&FeatSystemSourceCategory::Classfeature)).then_some(item)
}

fn scheduled_grants(
    retrieval: &AtlasRetrievalService,
    class: &RecordKey,
    max_level: i64,
) -> AppServiceResult<BTreeMap<RecordKey, BTreeSet<i64>>> {
    let mut grants = BTreeMap::<_, BTreeSet<_>>::new();
    let records = retrieval.read_source_records(std::slice::from_ref(class))?;
    let Some(source) = records.iter().find(|source| source.key() == class) else {
        return Ok(grants);
    };
    let relationships = retrieval.read_non_content_relationships(&SourceRelationshipRequest {
        record: class.clone(),
        owners: Some(vec![]),
        fields: vec![],
        direction: SourceRelationshipDirection::Outgoing,
        limit: 128,
    })?;
    if relationships.truncated {
        return Ok(grants);
    }
    for relationship in relationships.occurrences {
        let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            relationship.resolution
        else {
            continue;
        };
        if relationship.kind == "DeclaredGrant"
            && retrieval.is_pf2e_record(&key)
            && let Some(target) = relationship.authored_target
            && let Some(Some(level)) =
                checked_class_grant_level(source, &relationship.locator.field, &target)
            && (1..=max_level).contains(&i64::from(level))
        {
            grants.entry(key).or_default().insert(i64::from(level));
        }
    }
    Ok(grants)
}

fn resolve_grant(
    retrieval: &AtlasRetrievalService,
    uuid: &str,
) -> AppServiceResult<Option<RecordKey>> {
    Ok(retrieval
        .resolve_source_root_reference(uuid)?
        .and_then(|resolved| match resolved.target {
            ContentReferenceTarget::Record { key }
                if matches!(resolved.item_family.as_deref(), Some("feat" | "action"))
                    && retrieval.is_pf2e_record(&key) =>
            {
                Some(key)
            }
            _ => None,
        }))
}

#[cfg(test)]
mod tests;
