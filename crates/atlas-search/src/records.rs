use crate::{AtlasRetrievalService, SearchError, SearchPage, SearchPageInfo};
use atlas_domain::{QueryPredicate, RecordKey, SourceRecordSummary};
use atlas_index::{SourceContentBundle, SourceSummaryBatch};
use atlas_record::{source_content::SourceContentLocator, source_record::SourceBackedRecord};
#[derive(Debug, Clone, Copy, Default)]
pub enum RecordScope<'a> {
    #[default]
    All,
    Keys(&'a [RecordKey]),
}
impl<'a> RecordScope<'a> {
    pub fn keys(self) -> Option<&'a [RecordKey]> {
        match self {
            Self::All => None,
            Self::Keys(k) => Some(k),
        }
    }
}
pub struct GetRecordRequest<'a> {
    pub record_key: &'a RecordKey,
    pub selected_content: &'a [SourceContentLocator],
}
pub struct GetRecordsRequest<'a> {
    pub record_keys: &'a [RecordKey],
}
pub struct ListRecordsRequest<'a> {
    pub sort: atlas_domain::ResultSort,
    pub filter: Option<&'a QueryPredicate>,
    pub scope: RecordScope<'a>,
    pub page: SearchPage,
}
impl<'a> ListRecordsRequest<'a> {
    pub fn new(filter: Option<&'a QueryPredicate>, page: SearchPage) -> Self {
        Self {
            sort: atlas_domain::ResultSort::attribute(
                atlas_domain::SortField::Name,
                atlas_domain::SortDirection::Asc,
            ),
            filter,
            scope: RecordScope::All,
            page,
        }
    }
    pub fn with_sort(mut self, sort: atlas_domain::ResultSort) -> Self {
        self.sort = sort;
        self
    }
    pub fn with_scope(mut self, scope: RecordScope<'a>) -> Self {
        self.scope = scope;
        self
    }
}
#[derive(Debug)]
pub struct SourceRecordDetail {
    pub summary: SourceRecordSummary,
    pub source: SourceBackedRecord,
    pub content: SourceContentBundle,
}
#[derive(Debug, Clone)]
pub struct ListRecordsResult {
    pub record_keys: Vec<RecordKey>,
    pub records: Vec<SourceRecordSummary>,
    pub total: u64,
    pub page: SearchPageInfo,
}
pub struct ResolveRecordRequest<'a> {
    pub query: &'a str,
    pub filter: Option<&'a QueryPredicate>,
}
pub struct ResolveRecordRefRequest<'a> {
    pub record_ref: &'a str,
    pub filter: Option<&'a QueryPredicate>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordResolutionMatchKind {
    Name,
    NormalizedName,
    Alias,
}
#[derive(Debug, Clone)]
pub struct RecordResolutionResult {
    pub query: String,
    pub normalized_query: String,
    pub match_kind: RecordResolutionMatchKind,
    pub matched_text: String,
    pub evidence: Option<String>,
    pub record: SourceRecordSummary,
}
#[derive(Debug, Clone)]
pub enum RecordRefResolutionResult {
    Key(RecordKey),
    Miss,
    Ambiguous(Vec<RecordResolutionResult>),
}
fn checked_search_name(text: &str) -> Result<&str, SearchError> {
    atlas_index::validate_lexical_text(text).map_err(atlas_index::IndexError::from)?;
    let query = crate::text::identity_search_text(text);
    if query.trim().is_empty() {
        return Err(SearchError::invalid_search_options(
            "query must not be empty",
        ));
    }
    Ok(query)
}

impl AtlasRetrievalService {
    pub fn record_title_collisions(
        &self,
        keys: &[RecordKey],
    ) -> Result<std::collections::BTreeMap<String, bool>, SearchError> {
        Ok(self.index.record_title_collisions(keys)?)
    }
    pub fn get_records(
        &self,
        request: GetRecordsRequest<'_>,
    ) -> Result<SourceSummaryBatch, SearchError> {
        let mut result = SourceSummaryBatch {
            records: Vec::new(),
            missing: Vec::new(),
        };
        for chunk in request.record_keys.chunks(1024) {
            let batch = self.index.read_summaries(chunk)?;
            result.records.extend(batch.records);
            result.missing.extend(batch.missing);
        }
        Ok(result)
    }
    /// Read a bounded batch of checked product snapshots in one statement.
    pub fn read_source_records(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<SourceBackedRecord>, SearchError> {
        Ok(self.index.read_source_records(keys)?)
    }

    pub fn get_record(
        &self,
        request: GetRecordRequest<'_>,
    ) -> Result<Option<SourceRecordDetail>, SearchError> {
        let Some(summary) = self.index.read_summary(request.record_key)? else {
            return Ok(None);
        };
        let source = self
            .index
            .read_source_record(request.record_key)?
            .ok_or_else(|| {
                SearchError::artifact_contract_violation("summary has no checked source body")
            })?;
        for locator in request.selected_content {
            if &locator.record != request.record_key || source.node_at(&locator.owners).is_none() {
                return Err(SearchError::invalid_search_options(
                    "selected content must belong to an address in this root",
                ));
            }
        }
        let content = self.index.read_content(request.selected_content)?;
        Ok(Some(SourceRecordDetail {
            summary,
            source,
            content,
        }))
    }
    pub fn read_content(
        &self,
        locators: &[SourceContentLocator],
    ) -> Result<SourceContentBundle, SearchError> {
        Ok(self.index.read_content(locators)?)
    }
    pub fn read_attributed_content(
        &self,
        locators: &[SourceContentLocator],
    ) -> Result<atlas_index::SourceAttributedContentBundle, SearchError> {
        Ok(self.index.read_attributed_content(locators)?)
    }
    pub fn recover_passage(
        &self,
        location: &atlas_index::SourceUnitLocation,
    ) -> Result<Option<String>, SearchError> {
        Ok(self.index.recover_passage(location)?)
    }
    pub fn matching_member_records(
        &self,
        membership: &atlas_storage::RecordMembership<'_>,
        filter: Option<&QueryPredicate>,
        text: Option<&str>,
    ) -> Result<Vec<SourceRecordSummary>, SearchError> {
        let predicate = self.predicate(filter)?;
        let keys = self
            .index
            .matching_member_keys(&predicate, membership, text)?;
        self.summaries(&keys)
    }

    pub fn has_eligible_record(&self, filter: &QueryPredicate) -> Result<bool, SearchError> {
        Ok(self
            .index
            .has_eligible_record(&self.predicate(Some(filter))?)?)
    }

    pub fn list_records(
        &self,
        request: ListRecordsRequest<'_>,
    ) -> Result<ListRecordsResult, SearchError> {
        let predicate = self.predicate(request.filter)?;
        let page = self.index.eligible_keys(
            &predicate,
            request.scope.keys(),
            request.sort,
            request.page.offset()? as usize,
            request.page.size() as usize,
        )?;
        let records = self.index.read_summaries(&page.keys)?;
        if !records.missing.is_empty() {
            return Err(SearchError::artifact_contract_violation(
                "browse keys have missing summaries",
            ));
        }
        let info =
            SearchPageInfo::from_page(request.page, records.records.len(), page.total as u64)?;
        Ok(ListRecordsResult {
            record_keys: page.keys,
            records: records.records,
            total: page.total as u64,
            page: info,
        })
    }
    /// Resolve name identity for a Search query, including whole-name quotation.
    pub fn resolve_search_name(
        &self,
        text: &str,
        filter: Option<&QueryPredicate>,
    ) -> Result<Vec<RecordResolutionResult>, SearchError> {
        let query = checked_search_name(text)?;
        self.resolve_record(ResolveRecordRequest { query, filter })
    }

    #[cfg(feature = "search-recovery")]
    pub(crate) fn has_search_name(
        &self,
        text: &str,
        filter: &atlas_index::ValidatedQuery,
    ) -> Result<bool, SearchError> {
        let matches = self.exact_identity_matches(checked_search_name(text)?)?;
        Ok(!self.eligible_exact_keys(filter, &matches)?.is_empty())
    }

    fn exact_identity_matches(
        &self,
        query: &str,
    ) -> Result<Vec<atlas_index::SourceIdentityMatch>, SearchError> {
        let mut matches = self.index.lookup_name_or_alias(query)?;
        matches.extend(self.reviewed_creature_label_matches(query)?);
        Ok(matches)
    }

    fn eligible_exact_keys(
        &self,
        query: &atlas_index::ValidatedQuery,
        matches: &[atlas_index::SourceIdentityMatch],
    ) -> Result<Vec<RecordKey>, SearchError> {
        let keys = matches
            .iter()
            .map(|matched| matched.key.clone())
            .collect::<Vec<_>>();
        let eligible = self.index.eligible_keys(
            query,
            Some(&keys),
            atlas_domain::ResultSort::attribute(
                atlas_domain::SortField::Name,
                atlas_domain::SortDirection::Asc,
            ),
            0,
            1024,
        )?;
        if eligible.total > 1024 {
            return Err(SearchError::invalid_search_options(
                "name resolution exceeds 1024 exact candidates",
            ));
        }
        Ok(eligible.keys)
    }

    pub fn resolve_record(
        &self,
        request: ResolveRecordRequest<'_>,
    ) -> Result<Vec<RecordResolutionResult>, SearchError> {
        let matches = self.exact_identity_matches(request.query)?;
        let query = self.predicate(request.filter)?;
        let keys = self.eligible_exact_keys(&query, &matches)?;
        let summaries = self.summaries(&keys)?;
        let selected = summaries
            .into_iter()
            .map(|record| {
                let exact = matches
                    .iter()
                    .find(|matched| matched.key == record.key && matched.alias.is_none())
                    .or_else(|| matches.iter().find(|matched| matched.key == record.key))
                    .ok_or_else(|| {
                        SearchError::artifact_contract_violation(
                            "eligible exact candidate has no indexed identity evidence",
                        )
                    })?;
                Ok((record, exact))
            })
            .collect::<Result<Vec<_>, SearchError>>()?;
        let mut result = Vec::new();
        for (record, exact) in selected {
            let name = record.name.as_value().cloned().unwrap_or_default();
            let match_kind = if exact.alias.is_some() {
                RecordResolutionMatchKind::Alias
            } else if name == request.query {
                RecordResolutionMatchKind::Name
            } else {
                RecordResolutionMatchKind::NormalizedName
            };
            result.push(RecordResolutionResult {
                query: request.query.to_owned(),
                normalized_query: atlas_domain::normalize_record_name(request.query),
                match_kind,
                matched_text: exact.alias.clone().unwrap_or(name),
                evidence: exact.evidence.clone(),
                record,
            });
        }
        result.sort_by(|a, b| a.record.key.cmp(&b.record.key));
        Ok(result)
    }
    pub fn resolve_record_ref(
        &self,
        request: ResolveRecordRefRequest<'_>,
    ) -> Result<RecordRefResolutionResult, SearchError> {
        if let Ok(key) = RecordKey::parse(request.record_ref) {
            let query = self.predicate(request.filter)?;
            let eligible = self.index.eligible_keys(
                &query,
                Some(std::slice::from_ref(&key)),
                atlas_domain::ResultSort::attribute(
                    atlas_domain::SortField::Name,
                    atlas_domain::SortDirection::Asc,
                ),
                0,
                1,
            )?;
            return Ok(if !eligible.keys.is_empty() {
                RecordRefResolutionResult::Key(key)
            } else {
                RecordRefResolutionResult::Miss
            });
        }
        let matches = self.resolve_record(ResolveRecordRequest {
            query: request.record_ref,
            filter: request.filter,
        })?;
        Ok(match matches.len() {
            0 => RecordRefResolutionResult::Miss,
            1 => RecordRefResolutionResult::Key(matches[0].record.key.clone()),
            _ => RecordRefResolutionResult::Ambiguous(matches),
        })
    }
    pub(crate) fn summaries(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<SourceRecordSummary>, SearchError> {
        let mut records = Vec::with_capacity(keys.len());
        for chunk in keys.chunks(1024) {
            let batch = self.index.read_summaries(chunk)?;
            if !batch.missing.is_empty() {
                return Err(SearchError::artifact_contract_violation(
                    "candidate summary is absent",
                ));
            }
            records.extend(batch.records);
        }
        Ok(records)
    }
}

impl crate::AtlasRetrievalService {
    pub fn complete_record_keys(&self, prefix: &str) -> Result<Vec<String>, crate::SearchError> {
        Ok(self.index.complete_record_keys(prefix)?)
    }
}
