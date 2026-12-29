#![deny(unsafe_code)]
//! Explicit maintenance of a resolved Atlas workspace and its reference data.
mod build;
mod desktop_reference;
mod embedding_seeds;
mod maintenance;
mod seed_build;
mod setup;
mod setup_clean;
mod setup_freshness;
mod setup_model;
mod source_acquisition;
mod source_configuration;

#[cfg(test)]
mod tests;

pub use atlas_ingest::{BuildArtifactReport, EmbeddingCoverageGap, ProfileBuildReport};
pub use build::ReferenceBuildOptions;
pub use desktop_reference::{
    DesktopModelSelection, DesktopReferenceOutcome, DesktopReferenceStatus, DesktopRefreshError,
};
pub use embedding_seeds::{
    EmbeddingSeedDeltaPin, EmbeddingSeedPin, EmbeddingSeedPins, LocalEmbeddingSeed,
    download_embedding_seed, parse_embedding_seed_pins, published_embedding_seed_pins,
};

pub use maintenance::AtlasMaintenance;
pub use seed_build::SeedVerification;
pub use setup_model::{
    DesktopSetupStage, SetupAction, SetupActionKind, SetupActionStatus, SetupBuildReport,
    SetupCause, SetupCleanOptions, SetupCleanReport, SetupCleanTarget, SetupCleanTargetKind,
    SetupCleanTargetStatus, SetupEmbeddingReport, SetupExitClass, SetupOptions, SetupPathsReport,
    SetupPublication, SetupReadiness, SetupReadinessItem, SetupReadinessStatus, SetupReport,
};
pub use source_configuration::ReferenceBuildError;

/// The source bundled with this Atlas build for managed desktop setup.
pub fn desktop_reference_baseline() -> (&'static str, &'static str) {
    use atlas_foundry_model::generated::{REFERENCE_SOURCE_COMMIT, REFERENCE_SOURCE_VERSION};
    (REFERENCE_SOURCE_COMMIT, REFERENCE_SOURCE_VERSION)
}
