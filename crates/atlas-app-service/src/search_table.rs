//! Page-local, authored Search table facts.
mod facts;
mod labels;

use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    AppErrorCode, SearchTableKind, SearchTablePage, SearchTableRequest, SearchTableRow,
};
use atlas_domain::{RecordKey, root_kind};
use atlas_record::source_content::hazard_disable_locator;
use atlas_search::GetRecordsRequest;
use std::collections::{BTreeMap, BTreeSet};

const MAX_ROWS: usize = 100;

fn table_kind_for_root(kind: &str) -> Option<SearchTableKind> {
    match kind {
        "background" => Some(SearchTableKind::Backgrounds),
        "creature" => Some(SearchTableKind::Creatures),
        "ancestry_feat" | "class_feat" | "general_feat" | "skill_feat" | "bonus_feat" => {
            Some(SearchTableKind::Feats)
        }
        "hazard" => Some(SearchTableKind::Hazards),
        "ancestry" => Some(SearchTableKind::Ancestries),
        _ => match root_kind::parent(kind) {
            Some("all_spells") => Some(SearchTableKind::Spells),
            Some("all_equipment") => Some(SearchTableKind::Equipment),
            _ => None,
        },
    }
}

pub(crate) fn table_kind_for_scope(kinds: &[&str]) -> Option<SearchTableKind> {
    let (first, rest) = kinds.split_first()?;
    let table = table_kind_for_root(first)?;
    rest.iter()
        .all(|kind| table_kind_for_root(kind) == Some(table))
        .then_some(table)
}

impl AtlasAppService {
    /// Read comparison facts for the caller's exact page without running another search.
    pub fn search_table(
        &self,
        request: SearchTableRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<SearchTablePage> {
        execution.check()?;
        let keys = table_keys(&request.record_keys)?;
        let projection_execution = execution.clone();
        self.with_retrieval(execution, move |retrieval| {
            let artifact_generation = retrieval.artifact_generation()?;
            crate::connection_scope::check_generation(
                Some(&request.expected_artifact_generation),
                &artifact_generation,
            )?;
            if let Some(offer) =
                crate::progression::spell_search::resolve(retrieval, request.spell_offer.as_ref())?
                && keys.iter().any(|k| !offer.contains(k))
            {
                return Err(AppServiceError::invalid_request(
                    "This spell is outside the offer.",
                ));
            }
            let summaries = retrieval.get_records(GetRecordsRequest { record_keys: &keys })?;
            projection_execution.check()?;
            if !summaries.missing.is_empty() {
                return Err(AppServiceError::invalid_request(
                    "A table row is no longer available",
                ));
            }
            if summaries.records.iter().any(|record| {
                record.root_kind.as_deref().and_then(table_kind_for_root)
                    != Some(request.table_kind)
            }) {
                return Err(AppServiceError::invalid_request(
                    "Every row must belong to the requested table",
                ));
            }
            let mut sources: BTreeMap<_, _> = retrieval
                .read_source_records(&keys)?
                .into_iter()
                .map(|source| (source.key().clone(), source))
                .collect();
            projection_execution.check()?;
            let creation = if request.table_kind == SearchTableKind::Backgrounds {
                retrieval.progression_creation(&keys)?
            } else {
                BTreeMap::new()
            };
            let prices = if request.table_kind == SearchTableKind::Equipment {
                retrieval
                    .read_unit_prices(&keys)?
                    .into_iter()
                    .filter_map(|price| price.copper.value.map(|copper| (price.key, copper)))
                    .collect()
            } else {
                BTreeMap::new()
            };
            let (relationships, bounded) = if request.table_kind == SearchTableKind::Hazards {
                let locators = sources
                    .values()
                    .map(hazard_disable_locator)
                    .collect::<Vec<_>>();
                projection_execution.check()?;
                let bundle = retrieval.read_attributed_content(&locators)?;
                (bundle.relationships, bundle.bounded)
            } else {
                (Vec::new(), Vec::new())
            };
            let labels = labels::TableReferenceLabels(&relationships);
            let rows = keys
                .into_iter()
                .map(|key| {
                    projection_execution.check()?;
                    let source = sources.remove(&key).ok_or_else(|| {
                        AppServiceError::new(
                            AppErrorCode::ArtifactIncompatible,
                            "A table row has no checked source record",
                        )
                    })?;
                    let facts = facts::table_facts(
                        request.table_kind,
                        &source,
                        prices.get(&key).copied(),
                        &labels,
                        &bounded,
                        creation.get(&key),
                    )?;
                    let excerpt = facts::table_excerpt(request.table_kind, &source);
                    Ok(SearchTableRow {
                        record_key: key.to_string(),
                        excerpt,
                        facts,
                    })
                })
                .collect::<AppServiceResult<Vec<_>>>()?;
            projection_execution.check()?;
            Ok(SearchTablePage {
                artifact_generation,
                table_kind: request.table_kind,
                rows,
            })
        })
    }
}

fn table_keys(raw: &[String]) -> AppServiceResult<Vec<RecordKey>> {
    if raw.is_empty() || raw.len() > MAX_ROWS {
        return Err(AppServiceError::invalid_request(
            "A table page must contain 1 to 100 record keys",
        ));
    }
    let keys = raw
        .iter()
        .map(|key| {
            RecordKey::parse(key)
                .map_err(|_| AppServiceError::invalid_request("Invalid table record key"))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    if keys.iter().collect::<BTreeSet<_>>().len() != keys.len() {
        return Err(AppServiceError::invalid_request(
            "Table record keys must be unique",
        ));
    }
    Ok(keys)
}

#[cfg(test)]
mod tests;
