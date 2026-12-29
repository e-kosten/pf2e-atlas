#![deny(unsafe_code)]

mod error;
mod index_diagnostics;
pub use index_diagnostics::{IndexDiagnosticError, ReferenceTarget};
pub use profile_assets::ProfileAssets;
mod operations;
mod paths;
mod profile_assets;
mod retrieval;
mod runtime;
#[cfg(test)]
mod tests;
mod workspace;
mod workspace_selection;
pub use workspace_selection::{
    active_workspace_selection, load_workspace_selection, managed_workspace_path,
    managed_workspace_paths, observe_workspace_selection, recover_original_workspace_selection,
    save_workspace_selection,
};
mod workspace_archive;
pub use workspace_archive::{RestorePreflight, ValidatedArchive, WorkspaceArchive};

pub use error::{RuntimeError, RuntimeErrorKind, RuntimePathTarget, RuntimePlatform};
pub use paths::{
    AtlasPathMode, AtlasPathOverrides, ResolvedAtlasPaths, ResolvedPathMode,
    service_discovery_directory,
};
pub use retrieval::SearchProfileReadiness;
pub use runtime::{AtlasRuntime, AtlasRuntimeOptions};
pub use workspace::{
    WORKSPACE_SCHEMA_VERSION, authenticated_schema, begin_reference_repair,
    check_workspace_history, claim_desktop_workspace, desktop_migration_ledger,
    initialize_workspace, open_workspace_index, seed_desktop_copy, workspace_file_id,
};

pub use operations::{ExactRecordRead, StateRead, WorkspaceRead, WorkspaceWrite};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use atlas_storage::{MigrationLedger, StorageError, Workspace};
