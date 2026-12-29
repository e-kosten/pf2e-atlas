#![deny(unsafe_code)]
mod audit;
mod build;
mod build_model;
#[cfg(test)]
mod build_tests;
mod error;
mod index_build_input;
mod native_execution;
pub use native_execution::{EmbeddingSeedLoader, SeedBuildPolicy, SeedPart};
#[cfg(test)]
mod passage_benchmark;
mod product_preparation;
mod reference_notices;
mod reference_supplement;
mod references;
mod report;
pub use reference_supplement::REFERENCE_PREPARATION_RECIPE;
mod source;
mod source_aliases;
mod source_compatibility;
mod source_enrichment;
pub mod source_evidence;
pub use source_evidence::SourceEvidence;
mod source_fingerprint;
mod source_loading;
pub use audit::{
    SourcePathAuditOptions, SourcePathAuditPathReport, SourcePathAuditReport,
    SourcePathAuditSample, SourcePathAuditValueType, audit_source_paths,
};
pub use build::{CapturedBuildInputs, build_artifact_with_evidence, rebuild_artifact};
pub use build_model::{BuildArtifactOptions, BuildArtifactReport, ProfileBuildReport};
pub use error::{EmbeddingCoverageGap, EmbeddingCoverageGapKind, IngestError};
pub use report::{SourceAnalysisReport, analyze_foundry_source};
pub use source::localization::validate_locale;
pub use source_compatibility::validate_source_compatibility;
pub use source_enrichment::{
    EnrichedDocumentOutcome, EnrichedFoundryDocument, EnrichedFoundryPack, EnrichedFoundrySource,
    SourceEnrichmentContext, SourceEnrichmentReport, enrich_loaded_source,
};
pub use source_fingerprint::{
    SourceFingerprint, compute_source_fingerprint, source_git_commit_if_clean,
};
pub use source_loading::{
    LoadedFoundryDocument, LoadedFoundryPack, LoadedFoundrySource, QuarantinedSourceFile,
    SourceDocumentCounts, SourceFileProvenance, SourceLoadFailure, SourceLoadFailureStage,
    SourceLoadingReport, SourceMetadata, SourcePackMetadata, load_foundry_documents,
};
pub fn build_artifact(
    workspace: &atlas_storage::Workspace,
    schema: u32,
    options: BuildArtifactOptions,
) -> Result<BuildArtifactReport, IngestError> {
    build::build_artifact(workspace, schema, options)
}

mod traits;
