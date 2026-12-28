use crate::{AtlasMaintenance, SetupOptions};
use atlas_domain::SearchProfileId;
use atlas_embedding_contract::EmbeddingRuntimeConfig;
use atlas_ingest::{BuildArtifactOptions, build_artifact_with_revision};
use atlas_runtime::ReferenceTarget;
use std::path::{Path, PathBuf};

/// Explicit manual inputs. A build never accepts check-only, fetch or desktop setup flags.
pub struct ReferenceBuildOptions {
    pub target: ReferenceTarget,
    pub manifest: Option<PathBuf>,
    pub locale: Option<String>,
    pub search_profiles: Vec<SearchProfileId>,
    pub embedding_batch_size: usize,
}

fn rebuild_source_error(
    error: impl std::fmt::Display,
    source: &Path,
    manifest: Option<&Path>,
) -> String {
    let manifest = manifest
        .map(|path| format!(" and manifest {}", path.display()))
        .unwrap_or_default();
    format!(
        "reference rebuild using source {}{manifest} failed: {error}. To change the repair inputs, use --source or --manifest",
        source.display()
    )
}

impl AtlasMaintenance<'_> {
    pub fn build_reference(
        &self,
        options: ReferenceBuildOptions,
    ) -> Result<atlas_ingest::BuildArtifactReport, crate::ReferenceBuildError> {
        let workspace = self
            .runtime
            .workspace_location()
            .map_err(|error| error.to_string())?;
        let _setup = workspace.setup_guard().map_err(|error| error.to_string())?;
        let configuration = self.configure_reference_build(
            &SetupOptions {
                target: options.target,
                locale: options.locale,
                search_profiles: options.search_profiles,
                ..Default::default()
            },
            options.manifest.as_deref(),
        )?;
        if options.embedding_batch_size == 0 && !configuration.search_profiles.is_empty() {
            return Err(crate::ReferenceBuildError::InvalidInput(
                "Embedding batch size must be greater than zero.".into(),
            ));
        }
        let paths = self.runtime.paths();
        let workspace =
            atlas_runtime::initialize_workspace(&paths.index_path).map_err(|e| e.to_string())?;
        let revision = self.verified_source_revision(&configuration);
        build_artifact_with_revision(
            &workspace,
            atlas_runtime::WORKSPACE_SCHEMA_VERSION,
            self.build_options(configuration, true, options.embedding_batch_size)?,
            revision,
        )
        .map_err(|e| e.to_string().into())
    }

    /// Resolve and persist preparation intent before a manual build. Repeated
    /// model selections add to the configured set; omission never removes one.
    fn configure_reference_build(
        &self,
        options: &SetupOptions,
        manifest: Option<&Path>,
    ) -> Result<atlas_index::RequestedReferenceConfig, crate::ReferenceBuildError> {
        self.runtime
            .check_reference_build_workspace()
            .map_err(|error| error.to_string())?;
        let configuration = crate::source_configuration::resolve_configuration(
            self.runtime.paths(),
            options,
            manifest,
        )?;
        if configuration.source_root == self.runtime.paths().managed_source_root {
            crate::source_acquisition::validate(&configuration.source_root)?;
        }
        atlas_ingest::validate_source_compatibility(
            &configuration.source_root,
            configuration.manifest_path.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        Ok(configuration)
    }

    fn build_options(
        &self,
        config: atlas_index::RequestedReferenceConfig,
        reuse_passage_layouts: bool,
        embedding_batch_size: usize,
    ) -> Result<BuildArtifactOptions, String> {
        let search_profiles = config
            .search_profiles
            .iter()
            .map(|id| {
                atlas_embedding_contract::search_profile(id)
                    .map(|profile| {
                        EmbeddingRuntimeConfig::new(
                            profile.model,
                            self.runtime.embedding_cache_root(),
                        )
                    })
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(BuildArtifactOptions {
            source_root: config.source_root,
            output_path: self.runtime.index_path().to_owned(),
            manifest_path: config.manifest_path,
            locale: config.indexing_locale,
            search_profiles,
            reuse_passage_layouts,
            embedding_batch_size,
        })
    }

    /// Attribution for a source previously verified by managed-source admission.
    fn verified_source_revision(
        &self,
        configuration: &atlas_index::RequestedReferenceConfig,
    ) -> atlas_ingest::SourceRevision<'static> {
        crate::source_acquisition::revision(
            configuration.source_root == self.runtime.paths().managed_source_root,
            configuration.manifest_path.is_some(),
        )
    }

    /// Rebuild generated reference data in an existing configured workspace.
    pub fn rebuild_reference(
        &self,
        source: Option<&Path>,
        manifest: Option<&Path>,
    ) -> Result<atlas_ingest::BuildArtifactReport, String> {
        let paths = self.runtime.paths();
        if !paths.index_path.is_file() {
            return Err(format!(
                "workspace does not exist at {}",
                paths.index_path.display()
            ));
        }
        let workspace =
            atlas_storage::Workspace::at(&paths.index_path).map_err(|e| e.to_string())?;
        let owner = workspace.update_owner().map_err(|e| e.to_string())?;
        let (repair, mut config) = atlas_runtime::begin_reference_repair(&owner)?;
        if let Some(source) = source {
            config.source_root = std::path::absolute(source).map_err(|e| e.to_string())?;
        }
        if let Some(manifest) = manifest {
            config.manifest_path = Some(std::path::absolute(manifest).map_err(|e| e.to_string())?);
        }
        let source_root = config.source_root.clone();
        let manifest_path = config.manifest_path.clone();
        if config.source_root == paths.managed_source_root {
            crate::source_acquisition::validate(&config.source_root).map_err(|error| {
                rebuild_source_error(error, &source_root, manifest_path.as_deref())
            })?;
        }
        let revision = self.verified_source_revision(&config);
        atlas_ingest::rebuild_artifact(repair, self.build_options(config, false, 32)?, revision)
            .map_err(|error| {
                use atlas_ingest::IngestError;
                match error {
                    IngestError::SourceUnavailable(_)
                    | IngestError::SourceIncompatible(_)
                    | IngestError::ManifestParseFailed(_)
                    | IngestError::RecordParseFailed(_)
                    | IngestError::SourceSelectionFailed(_)
                    | IngestError::LocalizationFailed(_)
                    | IngestError::NoRecordsLoaded => {
                        rebuild_source_error(error, &source_root, manifest_path.as_deref())
                    }
                    _ => error.to_string(),
                }
            })
    }
}
