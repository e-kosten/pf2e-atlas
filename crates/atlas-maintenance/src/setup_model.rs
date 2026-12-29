use atlas_domain::SearchProfileId;
use atlas_runtime::ReferenceTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopSetupStage {
    FirstRun,
    Resume,
    #[doc(hidden)]
    Fixture,
}

#[derive(Debug)]
pub struct SetupPublication {
    pub workspace_key: String,
    pub workspace: std::path::PathBuf,
    pub generation: String,
    pub semantic: bool,
}

pub type DesktopWorkspaceCheck = fn(&atlas_storage::Workspace) -> Result<(), String>;

#[derive(Debug, Clone)]
pub struct SetupOptions {
    pub target: ReferenceTarget,
    pub check: bool,
    pub offline: bool,
    pub force_rebuild: bool,
    pub build_embeddings_locally: bool,
    /// Add to the persisted requested model set; a fresh full setup uses BGE Base.
    pub search_profiles: Vec<SearchProfileId>,
    pub embedding_batch_size: usize,
    /// None preserves the requested indexing locale, or uses English for a new workspace.
    pub locale: Option<String>,
    /// Check the selected desktop workspace under setup admission before writes.
    pub desktop_workspace_check: Option<DesktopWorkspaceCheck>,
}

#[derive(Debug, Clone, Default)]
pub struct SetupCleanOptions {
    pub source: bool,
    pub embedding_cache: bool,
    pub check: bool,
}

impl Default for SetupOptions {
    fn default() -> Self {
        Self {
            target: ReferenceTarget::Full,
            check: false,
            offline: false,
            force_rebuild: false,
            build_embeddings_locally: false,
            search_profiles: Vec::new(),
            embedding_batch_size: 32,
            locale: None,
            desktop_workspace_check: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupActionKind {
    FetchSource,
    PrepareEmbeddingModel,
    PrepareEmbeddingSeed,
    AnalyzeSource,
    BuildIndex,
    ValidateIndex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupActionStatus {
    Planned,
    Done,
    Skipped,
    Blocked,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCleanTargetKind {
    Source,
    EmbeddingCache,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCleanTargetStatus {
    Planned,
    Removed,
    Skipped,
    Failed,
}

#[derive(Debug, Clone)]
pub struct SetupCleanTarget {
    pub kind: SetupCleanTargetKind,
    pub status: SetupCleanTargetStatus,
    pub path: String,
    pub reason: Option<String>,
}

impl SetupCleanTarget {
    pub(crate) fn new(
        kind: SetupCleanTargetKind,
        status: SetupCleanTargetStatus,
        path: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            status,
            path: path.into(),
            reason: None,
        }
    }

    pub(crate) fn with_reason(
        kind: SetupCleanTargetKind,
        status: SetupCleanTargetStatus,
        path: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            status,
            path: path.into(),
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SetupCleanReport {
    pub path_mode: &'static str,
    pub repo_root: Option<String>,
    pub check: bool,
    pub targets: Vec<SetupCleanTarget>,
}

impl SetupCleanReport {
    pub fn exit_code_class(&self) -> SetupExitClass {
        if self
            .targets
            .iter()
            .any(|target| target.status == SetupCleanTargetStatus::Failed)
        {
            SetupExitClass::RuntimeFailure
        } else {
            SetupExitClass::Success
        }
    }
}

/// Why setup needs work. Human-readable action messages are independent of this cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupCause {
    InvalidInput,
    Busy,
    SourceUnavailable,
    ModelUnavailable,
    SeedUnavailable,
    Offline,
    Forced,
    NoPublication,
    SourceChanged,
    PreparationChanged,
    ProfilesChanged,
    LocaleChanged,
    IndexUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupAction {
    pub cause: Option<SetupCause>,
    pub kind: SetupActionKind,
    pub status: SetupActionStatus,
    pub reason: Option<String>,
}

impl SetupAction {
    pub(crate) fn because(mut self, cause: SetupCause) -> Self {
        self.cause = Some(cause);
        self
    }

    pub(crate) fn missing_asset(
        kind: SetupActionKind,
        cause: SetupCause,
        offline: bool,
        message: impl Into<String>,
    ) -> Self {
        if offline {
            Self::with_reason(kind, SetupActionStatus::Blocked, message)
                .because(SetupCause::Offline)
        } else {
            Self::with_reason(kind, SetupActionStatus::Planned, message).because(cause)
        }
    }

    pub(crate) fn new(kind: SetupActionKind, status: SetupActionStatus) -> Self {
        Self {
            cause: None,
            kind,
            status,
            reason: None,
        }
    }

    pub(crate) fn with_reason(
        kind: SetupActionKind,
        status: SetupActionStatus,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            cause: None,
            kind,
            status,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupReadinessStatus {
    Ready,
    NotReady,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupReadinessItem {
    pub status: SetupReadinessStatus,
    pub required: bool,
    pub reason: Option<String>,
}

impl SetupReadinessItem {
    pub(crate) fn ready(required: bool) -> Self {
        Self {
            status: SetupReadinessStatus::Ready,
            required,
            reason: None,
        }
    }

    pub(crate) fn not_ready(required: bool, reason: impl Into<String>) -> Self {
        Self {
            status: SetupReadinessStatus::NotReady,
            required,
            reason: Some(reason.into()),
        }
    }

    pub(crate) fn skipped(reason: impl Into<String>) -> Self {
        Self {
            status: SetupReadinessStatus::Skipped,
            required: false,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SetupReadiness {
    pub source: SetupReadinessItem,
    pub embedding_model: SetupReadinessItem,
    pub records: SetupReadinessItem,
    pub semantic_search: SetupReadinessItem,
}

impl SetupReadiness {
    pub(crate) fn assess(
        target: ReferenceTarget,
        source_ready: bool,
        source_issue: Option<&str>,
        model_ready: bool,
        records_ready: bool,
        semantic_ready: bool,
    ) -> Self {
        let readiness = |ready: bool, required: bool, reason: &str| {
            if ready {
                SetupReadinessItem::ready(required)
            } else {
                SetupReadinessItem::not_ready(required, reason)
            }
        };
        Self {
            source: readiness(
                source_ready,
                false,
                source_issue.unwrap_or("source checkout is unavailable"),
            ),
            embedding_model: if target.requires_embeddings() {
                readiness(model_ready, true, "required pinned assets unavailable")
            } else {
                SetupReadinessItem::skipped("lexical setup does not require embedding assets")
            },
            records: readiness(
                records_ready,
                true,
                "artifact is absent, stale, incompatible, or rebuild failed",
            ),
            semantic_search: if target.requires_embeddings() {
                readiness(
                    semantic_ready,
                    true,
                    "semantic vectors or query model cache unavailable",
                )
            } else {
                SetupReadinessItem::skipped("lexical setup requested")
            },
        }
    }

    pub(crate) fn satisfied(&self) -> bool {
        [
            &self.source,
            &self.records,
            &self.semantic_search,
            &self.embedding_model,
        ]
        .into_iter()
        .all(|item| !item.required || item.status == SetupReadinessStatus::Ready)
    }
}

#[derive(Debug, Clone)]
pub struct SetupReport {
    pub target: ReferenceTarget,
    pub ready: bool,
    pub path_mode: &'static str,
    pub repo_root: Option<String>,
    pub offline: bool,
    pub check: bool,
    pub force_rebuild: bool,
    pub checks: Vec<SetupAction>,
    pub actions: Vec<SetupAction>,
    pub readiness: SetupReadiness,
    pub paths: SetupPathsReport,
    pub search_profiles: Vec<SetupEmbeddingReport>,
    pub build: Option<SetupBuildReport>,
    pub embedding_coverage_gap: Option<atlas_ingest::EmbeddingCoverageGap>,
}

impl SetupReport {
    pub fn exit_code_class(&self) -> SetupExitClass {
        if self
            .checks
            .iter()
            .chain(self.actions.iter())
            .any(|action| action.status == SetupActionStatus::Failed)
        {
            return SetupExitClass::RuntimeFailure;
        }
        if self.ready {
            return SetupExitClass::Success;
        }
        SetupExitClass::NotReady
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupExitClass {
    Success,
    NotReady,
    RuntimeFailure,
}

#[derive(Debug, Clone)]
pub struct SetupPathsReport {
    pub source: String,
    pub embedding_cache: String,
    pub index: String,
}

#[derive(Debug, Clone)]
pub struct SetupEmbeddingReport {
    pub profile_id: SearchProfileId,
    pub stored: bool,
    pub model: String,
    pub model_path: String,
    pub cache_root: String,
    pub ready: bool,
    pub missing_files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SetupBuildReport {
    pub admission: atlas_index::SourceAdmissionSummary,
    pub profiles: Vec<atlas_ingest::ProfileBuildReport>,
    pub pack_count: usize,
    pub record_count: usize,
    pub product_record_count: usize,
    pub semantic_unit_count: usize,
    pub inferred_inputs: usize,
    pub reused_inputs: usize,
    pub context_shortened_sections: usize,
    pub source_fingerprint: String,
    pub build_duration_ms: u128,
}
