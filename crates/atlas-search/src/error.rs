use atlas_domain::QueryError;
use atlas_embedding_contract::EmbeddingError;
use atlas_index::IndexError;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchErrorKind {
    OperationCancelled,
    IndexUnavailable,
    WorkspaceBusy,
    WorkspaceAccessFailed,
    ArtifactContractViolation,
    InvalidFilter,
    InvalidOptions,
    ProgressionFromUnavailable,
    SimilaritySourceLimit,
    SimilarityCandidateLimit,
    SimilarityNoContent,
    SimilarityMethodUnavailable,
    SimilaritySourceStale,
    SimilaritySourceMissing,
    SimilaritySelectionStale,
    InvalidLexicalQuery(atlas_index::LexicalQueryError),
    VectorReadinessRequired,
    EmbeddingUnavailable,
    QueryFailed,
}
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct SearchError {
    kind: SearchErrorKind,
    message: String,
    pub query_error: Option<Box<QueryError>>,
}
impl SearchError {
    pub(crate) fn operation_cancelled() -> Self {
        Self::new(
            SearchErrorKind::OperationCancelled,
            "comparison was cancelled",
        )
    }
    pub fn kind(&self) -> SearchErrorKind {
        self.kind
    }
    pub fn is_vector_readiness_required(&self) -> bool {
        self.kind == SearchErrorKind::VectorReadinessRequired
    }
    pub fn index_unavailable(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::IndexUnavailable, message)
    }
    pub fn artifact_contract_violation(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::ArtifactContractViolation, message)
    }
    pub fn query_failed(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::QueryFailed, message)
    }
    pub fn vector_readiness_required(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::VectorReadinessRequired, message)
    }
    pub(crate) fn invalid_search_options(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::InvalidOptions, message)
    }
    pub(crate) fn similarity_source_limit(limit: usize) -> Self {
        Self::new(
            SearchErrorKind::SimilaritySourceLimit,
            format!(
                "This comparison is too broad to complete. Deselect some sections under Sections to compare. (Vector limit: {limit}.)"
            ),
        )
    }

    pub(crate) fn similarity_source_read(error: IndexError) -> Self {
        match error {
            IndexError::SimilarityUnitLimit(limit) => Self::similarity_source_limit(limit),
            error => error.into(),
        }
    }
    pub(crate) fn embedding(message: impl Into<String>) -> Self {
        Self::new(SearchErrorKind::EmbeddingUnavailable, message)
    }
    pub fn query_embedding(error: EmbeddingError) -> Self {
        match error {
            EmbeddingError::EmptyInput => Self::invalid_search_options(
                "query is empty or has no body tokens; provide nonempty query text",
            ),
            EmbeddingError::TokenBudgetExceeded { actual, max } => {
                Self::invalid_search_options(format!(
                    "query exceeded embedding token budget: actual {actual}, max {max}; shorten the query"
                ))
            }
            error @ (EmbeddingError::TokenizerLoadFailed { .. }
            | EmbeddingError::TokenizationFailed(_)
            | EmbeddingError::ModelLoadFailed { .. }
            | EmbeddingError::ModelCachePrepareFailed { .. }
            | EmbeddingError::ModelCacheDownloadFailed { .. }
            | EmbeddingError::AssetChecksumMismatch { .. }
            | EmbeddingError::UnsupportedModelContract
            | EmbeddingError::ModelRunFailed(_)
            | EmbeddingError::DimensionMismatch { .. }
            | EmbeddingError::UnexpectedEmbeddingOutputCount { .. }
            | EmbeddingError::InvalidVector) => Self::embedding(error.to_string()),
            // These describe document preparation, not repairable query input.
            error @ (EmbeddingError::SplitterFailed(_)
            | EmbeddingError::InvalidPassageAddress(_)
            | EmbeddingError::PreparedInputMismatch) => Self::query_failed(error.to_string()),
        }
    }
    pub(crate) fn new(kind: SearchErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            query_error: None,
        }
    }
}
impl From<QueryError> for SearchError {
    fn from(e: QueryError) -> Self {
        Self {
            kind: if e.code == "catalog_initialization" {
                SearchErrorKind::ArtifactContractViolation
            } else {
                SearchErrorKind::InvalidFilter
            },
            message: e.to_string(),
            query_error: Some(Box::new(e)),
        }
    }
}
impl From<IndexError> for SearchError {
    fn from(e: IndexError) -> Self {
        match e {
            IndexError::Storage(error) if error.is_contention() => {
                Self::new(SearchErrorKind::WorkspaceBusy, error.to_string())
            }
            IndexError::Storage(error) if error.is_access_failure() => {
                Self::new(SearchErrorKind::WorkspaceAccessFailed, error.to_string())
            }
            IndexError::LexicalQuery(reason) => Self::new(
                SearchErrorKind::InvalidLexicalQuery(reason),
                reason.to_string(),
            ),
            IndexError::SimilarityUnitLimit(limit) => Self::new(
                SearchErrorKind::SimilarityCandidateLimit,
                format!(
                    "This comparison is too broad to complete. Add filters to narrow the results. (Vector limit: {limit}.)"
                ),
            ),
            IndexError::Limit(message) => Self::invalid_search_options(message),
            IndexError::Query(e) => e.into(),
            IndexError::Unavailable(s) => Self::index_unavailable(s),
            IndexError::Unsupported(s) | IndexError::Invalid(s) => {
                Self::artifact_contract_violation(s)
            }
            e => Self::query_failed(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
