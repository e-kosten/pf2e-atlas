use crate::{RecordNavigationView, RecordResolutionCandidateView, RecordSummaryView};
use atlas_domain::QueryPredicate;
use serde::{Deserialize, Serialize};
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetrievalModeView {
    Lexical,
    Semantic,
    Hybrid,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExactSearchRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::SpellSearchScope::present"
    )]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_offer: Option<crate::SpellSearchScope>,
    pub query: String,
    pub filter: Option<QueryPredicate>,
    pub expected_artifact_generation: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExactSearchView {
    pub artifact_generation: String,
    pub matches: Vec<RecordResolutionCandidateView>,
    pub total: usize,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchRecoveryRequest {
    pub query: String,
    pub filter: Option<QueryPredicate>,
    pub mode: RetrievalModeView,
    pub search_content: atlas_domain::SearchContentScope,
    pub include_journal_pages: bool,
    pub expected_artifact_generation: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchRecoveryAction {
    ClearFilters,
    Spelling { queries: Vec<String> },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchRecoveryView {
    pub artifact_generation: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub action: Option<SearchRecoveryAction>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPageRequest {
    #[cfg_attr(feature = "openapi", schema(minimum = 1))]
    pub number: u32,
    #[cfg_attr(feature = "openapi", schema(minimum = 1, maximum = 100))]
    pub size: u32,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPageView {
    pub number: u32,
    pub size: u32,
    pub count: usize,
    pub total: u64,
    pub has_more: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub next_page: Option<u32>,
}
pub use atlas_domain::SearchResultDetail;

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchResultsRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::SpellSearchScope::present"
    )]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_offer: Option<crate::SpellSearchScope>,
    /// Include independently paginated journal page targets in submitted text Search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_journal_pages: Option<bool>,
    /// Enrich row rarity and trait labels with catalog definitions. When false,
    /// rows retain their base labels and omit catalog-provided rarity help.
    #[serde(default = "include_summary_definitions")]
    #[cfg_attr(feature = "openapi", schema(default = true))]
    pub include_summary_definitions: bool,
    /// Selects the post-ranking evidence supplied with each record.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(default = "records"))]
    pub result_detail: SearchResultDetail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_scope: Option<SearchConnectionScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Omission orders browsing by name ascending, and text or Similar results by relevance.
    pub sort: Option<atlas_domain::ResultSort>,
    #[serde(default)]
    pub ranking: Option<atlas_domain::SearchRanking>,
    /// Omission uses the configured profile, otherwise the sole stored profile or bge-base when both are stored.
    pub search_profile: Option<atlas_domain::SearchProfileId>,
    pub criteria: SearchCriteria,
    pub page: SearchPageRequest,
    pub expected_artifact_generation: Option<String>,
}
fn include_summary_definitions() -> bool {
    true
}
/// Static parent eligibility. Text, Similar admission, ranking and paging are absent.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticSearchContext {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::SpellSearchScope::present"
    )]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_offer: Option<crate::SpellSearchScope>,
    pub filter: Option<QueryPredicate>,
    pub exclude_clause_id: Option<String>,
    #[serde(default)]
    pub incomplete: bool,
    pub list_ref: Option<String>,
    pub connection_scope: Option<Box<SearchConnectionScope>>,
    pub expected_artifact_generation: Option<String>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchConnectionScope {
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    pub parent: Box<StaticSearchContext>,
    pub direction: atlas_domain::QueryRelationshipDirection,
    pub include_contents: bool,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConnectionScopeView {
    Connected,
    AllEntries {
        reason: ConnectionScopeUnavailableReason,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionScopeUnavailableReason {
    NonConjunctiveContext,
    IncompleteDraft,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SearchCriteria {
    SimilarRecords {
        seed_record_key: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        embedded_path: Vec<atlas_domain::OwnedContentLocator>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_fingerprint: Option<String>,
        filter: Option<QueryPredicate>,
        #[serde(default)]
        /// Omission or null uses passage similarity, decay 0.5, and any candidate part.
        similarity: Option<atlas_domain::SimilarityOptions>,
        #[serde(default)]
        source_sections: Option<atlas_domain::SimilaritySourceSections>,
        #[serde(default)]
        search_content: Option<atlas_domain::SearchContentScope>,
    },
    ListRecords {
        filter: Option<QueryPredicate>,
    },
    TextSearch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        /// Omission and null both use all lexical fields and complete terms.
        lexical: Option<atlas_domain::LexicalOptions>,
        query: String,
        filter: Option<QueryPredicate>,
        mode: RetrievalModeView,
        #[serde(default)]
        search_content: Option<atlas_domain::SearchContentScope>,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchModeSummary {
    SimilarRecords {
        seed: Box<RecordSummaryView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        source: Option<crate::SimilaritySourceDescriptor>,
    },
    ListRecords,
    TextSearch {
        query: String,
        mode: RetrievalModeView,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResultsPage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_offer: Option<crate::SpellSearchView>,
    /// Effective post-ranking projection for this page.
    pub result_detail: SearchResultDetail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub connection_scope: Option<ConnectionScopeView>,
    pub search_content: atlas_domain::SearchContentScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub core_recipe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub similarity: Option<crate::SimilarityConfigurationView>,
    pub sort: atlas_domain::ResultSort,
    pub relationship_clauses: Vec<RelationshipClauseSummaryView>,
    /// Fusion method used by hybrid text retrieval. Other retrieval modes do not apply it.
    pub ranking: atlas_domain::SearchRanking,
    pub search_profile: atlas_domain::SearchProfileId,
    pub artifact_generation: String,
    pub mode: SearchModeSummary,
    pub page: SearchPageView,
    pub rows: Vec<SearchResultRow>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub coverage: Option<SearchCoverageView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResultRow {
    /// An independently ranked page from the containing journal in `record`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub journal_page: Option<JournalPageSearchResultView>,
    /// Direct page-title destinations on a journal row, independent of match evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub exact_journal_pages: Option<ExactJournalPagesView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub similarity: Option<crate::SimilarityEvidenceView>,
    pub relationship_evidence: Vec<RelationshipEvidenceView>,
    /// First page of distinct focused routes proved by the result filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub progression_matches: Option<ProgressionMatchesView>,
    pub record: RecordSummaryView,
    pub matches: Vec<SearchWitnessView>,
    /// Display destinations coalesced across retrieval lanes; raw witnesses remain above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub matching_sections: Option<Vec<SearchMatchSectionView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionMatchesView {
    pub page: SearchPageView,
    pub actions: Vec<ProgressionSearchAction>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionSearchAction {
    pub clause_id: String,
    pub direction: atlas_domain::QueryRelationshipDirection,
    pub role: atlas_domain::query::ProgressionLinkType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell: Option<SpellMatchView>,
    pub decision: String,
    pub provider: atlas_domain::RecordKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributor: Option<atlas_domain::RecordKey>,
    pub target: atlas_domain::RecordKey,
    pub provider_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributor_label: Option<String>,
    pub target_label: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellMatchView {
    pub address: String,
    pub receipt: atlas_domain::Receipt,
    pub timing: atlas_domain::OutcomeTiming,
    pub label: String,
    pub notes: Vec<String>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExactJournalPagesView {
    pub pages: Vec<JournalPageLinkView>,
    pub additional_count: usize,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalPageSearchResultView {
    pub title: String,
    pub category: String,
    pub navigation: RecordNavigationView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalPageLinkView {
    pub title: String,
    pub navigation: RecordNavigationView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MatchPreviewView {
    Text {
        blocks: Vec<String>,
        truncated: bool,
    },
    Table {
        columns: Vec<String>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchMatchSectionView {
    pub navigation: RecordNavigationView,
    pub label: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub preview: Option<MatchPreviewView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchWitnessView {
    pub navigation: RecordNavigationView,
    pub lane: SearchLaneView,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub label: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub preview: Option<MatchPreviewView>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub lexical_rank: Option<f64>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub semantic_similarity: Option<f64>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchLaneView {
    Lexical,
    Semantic,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchCoverageView {
    pub exhaustive: bool,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub semantic_unit_window: Option<usize>,
    pub candidate_roots: usize,
    pub count_basis: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipClauseSummaryView {
    pub clause_id: String,
    pub relationship: atlas_domain::QueryRelationship,
    pub record: RecordSummaryView,
    pub title: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RelationshipClausePresentationView {
    Available {
        clause_id: String,
        relationship: atlas_domain::QueryRelationship,
        record: Box<RecordSummaryView>,
        title: String,
    },
    Unavailable {
        clause_id: String,
        relationship: atlas_domain::QueryRelationship,
        message: String,
    },
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipEvidenceView {
    pub clause_id: String,
    pub occurrences: Vec<crate::RecordRelationshipView>,
    pub page: SearchPageView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipOccurrencesRequest {
    pub filter: QueryPredicate,
    pub clause_id: String,
    pub result_record_key: String,
    pub page: SearchPageRequest,
    pub expected_artifact_generation: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipOccurrencesPage {
    pub artifact_generation: String,
    pub clause: RelationshipClauseSummaryView,
    pub result_record: RecordSummaryView,
    pub occurrences: Vec<crate::RecordRelationshipView>,
    pub page: SearchPageView,
}

impl SearchResultRow {
    /// Preferred navigation and citation for an evidence-bearing row.
    pub fn best_match(&self) -> Option<&SearchWitnessView> {
        self.matches
            .iter()
            .find(|witness| witness.preview.is_some())
            .or_else(|| self.matches.first())
    }
}

#[cfg(test)]
mod connection_contract_tests {
    use super::*;
    #[test]
    fn static_context_omission_defaults_and_round_trip_exclude_semantic_inputs() {
        let context: StaticSearchContext = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!context.incomplete);
        let encoded = serde_json::to_value(&context).unwrap();
        assert_eq!(encoded.get("filter"), Some(&serde_json::Value::Null));
        assert_eq!(context, serde_json::from_value(encoded.clone()).unwrap());
        for field in [
            "query",
            "criteria",
            "ranking",
            "page",
            "search_profile",
            "trait_key",
        ] {
            let mut invalid = encoded.clone();
            invalid[field] = serde_json::Value::Null;
            assert!(
                serde_json::from_value::<StaticSearchContext>(invalid).is_err(),
                "{field}"
            );
        }
        let missing: SearchConnectionScope = serde_json::from_value(
            serde_json::json!({"parent":{}, "direction":"incoming", "include_contents":true}),
        )
        .unwrap();
        assert_eq!(missing.parent, Box::new(context));
    }
}

// References a checked offer, never a client-computed list of members.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellSearchScope {
    pub artifact_generation: String,
    pub key: String,
    pub visit_scope: String,
}

impl SpellSearchScope {
    // Omitting the field requests ordinary Search. A malformed context must
    // never silently turn a restricted query into a catalogue-wide search.
    pub(crate) fn present<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Self>, D::Error> {
        Self::deserialize(d).map(Some)
    }
}

#[test]
fn explicit_null_does_not_clear_an_offer() {
    let mut request = serde_json::json!({"query":"Fireball"});
    assert!(
        serde_json::from_value::<ExactSearchRequest>(request.clone())
            .unwrap()
            .spell_offer
            .is_none()
    );
    request["spell_offer"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<ExactSearchRequest>(request).is_err());
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellSearchView {
    pub source: Box<crate::ProgressionChoiceSourceView>,
    pub candidates: usize,
    pub members: Vec<SpellSearchMember>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellSearchMember {
    pub record_key: String,
    pub visit_scope: String,
    pub qualifications: Vec<String>,
}
