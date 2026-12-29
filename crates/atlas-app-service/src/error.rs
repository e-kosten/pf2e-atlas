use atlas_app_model::{AppError, AppErrorCode, AppRecoverableAction};
use atlas_local_state::LocalStateError;
use atlas_search::{SearchError, SearchErrorKind};
use thiserror::Error;

pub type AppServiceResult<T> = Result<T, AppServiceError>;

#[derive(Debug, Error)]
#[error("{error:?}")]
pub struct AppServiceError {
    error: AppError,
}

impl AppServiceError {
    pub fn new(code: AppErrorCode, message: impl Into<String>) -> Self {
        Self {
            error: AppError::new(code, message),
        }
    }

    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(AppErrorCode::InvalidRequest, message)
    }

    pub fn service_busy(message: impl Into<String>) -> Self {
        let mut error = AppError::new(AppErrorCode::ServiceBusy, message);
        error.retryable = Some(true);
        Self { error }
    }

    pub(super) fn artifact_generation_changed(
        expected: &str,
        actual: &str,
        recovery: AppRecoverableAction,
    ) -> Self {
        let mut error = AppError::new(
            AppErrorCode::ArtifactGenerationChanged,
            "reference data changed; refresh before continuing",
        )
        .with_details(serde_json::json!({
            "expected_artifact_generation": expected,
            "actual_artifact_generation": actual,
        }));
        error.retryable = Some(false);
        error.recoverable_action = Some(recovery);
        Self { error }
    }

    pub(crate) fn app_error(&self) -> &AppError {
        &self.error
    }

    pub fn into_app_error(self) -> AppError {
        self.error
    }
}

impl From<AppError> for AppServiceError {
    fn from(error: AppError) -> Self {
        Self { error }
    }
}

impl From<atlas_runtime::RuntimeError> for AppServiceError {
    fn from(error: atlas_runtime::RuntimeError) -> Self {
        use atlas_runtime::RuntimeErrorKind;
        let code = match error.kind() {
            RuntimeErrorKind::WorkspaceBusy => {
                return Self::service_busy(error.to_string());
            }
            RuntimeErrorKind::WorkspaceMissing => AppErrorCode::SetupRequired,
            RuntimeErrorKind::SavedWritesPaused => AppErrorCode::SetupInProgress,
            RuntimeErrorKind::WorkspaceAccess => AppErrorCode::WorkspaceAccessFailed,
            RuntimeErrorKind::WorkspaceMaintenance => AppErrorCode::WorkspaceMaintenanceRequired,
            RuntimeErrorKind::WorkspaceIncompatible
            | RuntimeErrorKind::WorkspaceUpgradeRequired => AppErrorCode::ArtifactIncompatible,
            RuntimeErrorKind::ReferenceChanged { expected, actual } => {
                return Self::artifact_generation_changed(
                    &expected.to_string(),
                    &actual.to_string(),
                    AppRecoverableAction::RefreshResults,
                );
            }
            RuntimeErrorKind::Search(kind) => return search_app_error(*kind, error.to_string()),
            RuntimeErrorKind::UnsupportedSearchProfile
            | RuntimeErrorKind::RepoModeOutsideCheckout => AppErrorCode::InvalidRequest,
            RuntimeErrorKind::CurrentDirectoryUnavailable
            | RuntimeErrorKind::CacheRootUnavailable { .. }
            | RuntimeErrorKind::PathDefaultUnavailable { .. } => {
                AppErrorCode::WorkspaceAccessFailed
            }
            RuntimeErrorKind::Workspace => AppErrorCode::InternalError,
        };
        Self::new(code, error.to_string())
    }
}

impl From<LocalStateError> for AppServiceError {
    fn from(error: LocalStateError) -> Self {
        let code = match &error {
            LocalStateError::RecordAdditionConflict => AppErrorCode::EncounterAdditionConflict,
            LocalStateError::EncounterBoundaryConflict => AppErrorCode::EncounterTurnConflict,
            LocalStateError::SavedRange(_)
            | LocalStateError::InvalidRecordAddition(_)
            | LocalStateError::InvalidDifficultyReference(_)
            | LocalStateError::InvalidParty(_)
            | LocalStateError::InvalidSlug { .. }
            | LocalStateError::InvalidRollRequest(_)
            | LocalStateError::InvalidConditionEvent(_)
            | LocalStateError::Dice(_)
            | LocalStateError::InvalidListRef { .. }
            | LocalStateError::InvalidEncounterRef { .. }
            | LocalStateError::InvalidRecordKey { .. }
            | LocalStateError::InvalidListImport(_)
            | LocalStateError::InvalidEncounterDocument(_)
            | LocalStateError::InvalidWorkspaceRecovery(_) => AppErrorCode::InvalidRequest,
            LocalStateError::CharacterNotFound(_) => AppErrorCode::CharacterNotFound,
            LocalStateError::CharacterConflict => AppErrorCode::CharacterConflict,
            LocalStateError::PartyNotFound(_) => AppErrorCode::PartyNotFound,
            LocalStateError::PartyConflict => AppErrorCode::PartyConflict,
            LocalStateError::ListNotFound(_) => AppErrorCode::SavedListNotFound,
            LocalStateError::ListAlreadyExists(_) => AppErrorCode::SavedListAlreadyExists,
            LocalStateError::ListNameConflict {
                list_key,
                slug,
                name,
                archived,
            } => {
                return AppError::new(AppErrorCode::SavedListNameConflict, error.to_string())
                    .with_details(serde_json::json!({
                        "list_key": list_key,
                        "slug": slug,
                        "name": name,
                        "archived": archived,
                    }))
                    .into();
            }
            LocalStateError::EncounterNotFound(_) => AppErrorCode::EncounterNotFound,
            LocalStateError::EncounterAlreadyExists(_) => AppErrorCode::EncounterAlreadyExists,
            LocalStateError::ParticipantNotFound(_) => AppErrorCode::EncounterParticipantNotFound,
            LocalStateError::StaleParticipantRevision { .. } => {
                AppErrorCode::EncounterParticipantConflict
            }
            LocalStateError::StaleEncounterRevision { .. } => AppErrorCode::EncounterTurnConflict,
            LocalStateError::ActionRequiresTransaction
            | LocalStateError::UnsupportedReceiptVersion(_)
            | LocalStateError::UnsupportedMetadata { .. }
            | LocalStateError::IncompatibleSchema(_)
            | LocalStateError::ListKeyAllocationFailed
            | LocalStateError::EncounterKeyAllocationFailed
            | LocalStateError::ParticipantKeyAllocationFailed
            | LocalStateError::Database(_)
            | LocalStateError::RollReceipt(_)
            | LocalStateError::Filesystem(_)
            | LocalStateError::Timestamp(_)
            | LocalStateError::NonUtf8Path(_) => AppErrorCode::InternalError,
        };
        let mut app_error = AppError::new(code, error.to_string());
        if let LocalStateError::StaleParticipantRevision {
            participant_key,
            expected_revision,
            actual_revision,
        } = &error
        {
            app_error.details = Some(serde_json::json!({
                "participant_key": participant_key,
                "expected_revision": expected_revision,
                "actual_revision": actual_revision,
            }));
            app_error.retryable = Some(false);
        }
        if let LocalStateError::StaleEncounterRevision {
            encounter_key,
            expected_revision,
            actual_revision,
        } = &error
        {
            app_error.details = Some(
                serde_json::json!({"encounter_key":encounter_key,"expected_revision":expected_revision,"actual_revision":actual_revision}),
            );
            app_error.retryable = Some(false);
        }

        Self { error: app_error }
    }
}

impl From<SearchError> for AppServiceError {
    fn from(error: SearchError) -> Self {
        search_app_error(error.kind(), error.to_string())
    }
}

impl From<atlas_domain::QueryError> for AppServiceError {
    fn from(error: atlas_domain::QueryError) -> Self {
        Self::new(AppErrorCode::FilterInvalid, error.to_string())
    }
}

fn search_app_error(kind: SearchErrorKind, message: String) -> AppServiceError {
    let code = match kind {
        SearchErrorKind::OperationCancelled => AppErrorCode::OperationCancelled,
        SearchErrorKind::WorkspaceBusy => return AppServiceError::service_busy(message),
        SearchErrorKind::InvalidLexicalQuery(reason) => {
            return AppError::new(AppErrorCode::InvalidRequest, message)
                .with_details(serde_json::json!({ "reason": reason }))
                .into();
        }
        SearchErrorKind::WorkspaceAccessFailed => AppErrorCode::WorkspaceAccessFailed,
        SearchErrorKind::IndexUnavailable => AppErrorCode::IndexUnavailable,
        SearchErrorKind::ArtifactContractViolation => AppErrorCode::ArtifactIncompatible,
        SearchErrorKind::InvalidFilter => AppErrorCode::FilterInvalid,
        SearchErrorKind::SimilaritySourceLimit => AppErrorCode::SimilaritySourceLimit,
        SearchErrorKind::SimilarityCandidateLimit => AppErrorCode::SimilarityCandidateLimit,
        SearchErrorKind::SimilarityNoContent => AppErrorCode::SimilarityNoContent,
        SearchErrorKind::SimilarityMethodUnavailable => AppErrorCode::SimilarityMethodUnavailable,
        SearchErrorKind::SimilaritySourceStale => AppErrorCode::SimilaritySourceStale,
        SearchErrorKind::SimilaritySourceMissing => AppErrorCode::RecordNotFound,
        SearchErrorKind::SimilaritySelectionStale => AppErrorCode::SimilaritySectionsStale,
        SearchErrorKind::InvalidOptions | SearchErrorKind::ProgressionFromUnavailable => {
            AppErrorCode::InvalidRequest
        }
        SearchErrorKind::VectorReadinessRequired => AppErrorCode::VectorReadinessRequired,
        SearchErrorKind::EmbeddingUnavailable => AppErrorCode::EmbeddingModelUnavailable,
        SearchErrorKind::QueryFailed => AppErrorCode::QueryFailed,
    };
    AppServiceError::new(code, message)
}
