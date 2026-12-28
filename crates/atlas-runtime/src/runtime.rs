use std::path::Path;

use crate::error::RuntimeError;
use crate::paths::{AtlasPathMode, AtlasPathOverrides, ResolvedAtlasPaths, resolve_atlas_paths};

#[derive(Debug, Clone)]
pub struct AtlasRuntimeOptions {
    /// None selects the sole stored profile, or BGE Base when both are stored.
    pub default_search_profile: Option<atlas_domain::SearchProfileId>,
    pub path_mode: AtlasPathMode,
    pub overrides: AtlasPathOverrides,
}

impl Default for AtlasRuntimeOptions {
    fn default() -> Self {
        Self {
            default_search_profile: None,
            path_mode: AtlasPathMode::Global,
            overrides: AtlasPathOverrides::default(),
        }
    }
}

pub struct AtlasRuntime {
    paths: ResolvedAtlasPaths,
    pub(crate) default_profile: Option<atlas_domain::SearchProfileId>,
    pub(crate) inference: Option<Box<dyn atlas_embedding_contract::QueryInference>>,
    pub(crate) profile_assets: crate::profile_assets::ProfileAssets,
    pub(crate) native_neighbor_reuse: std::sync::Arc<atlas_search::NativeNeighborReuse>,
}

impl AtlasRuntime {
    pub fn resolve(options: AtlasRuntimeOptions) -> Result<Self, RuntimeError> {
        if let Some(id) = &options.default_search_profile {
            atlas_embedding_contract::search_profile(id).map_err(|error| {
                RuntimeError::unsupported_search_profile(format!(
                    "unsupported default search profile `{}`: {error}",
                    id
                ))
            })?;
        }
        let paths = resolve_atlas_paths(options.path_mode, options.overrides)?;
        Ok(Self {
            inference: None,
            profile_assets: Default::default(),
            native_neighbor_reuse: Default::default(),
            default_profile: options.default_search_profile,
            paths,
        })
    }

    /// Attach query execution before sharing the runtime. Disk readiness and
    /// stored-vector reads do not require an inference owner.
    pub fn with_query_inference<Q: atlas_embedding_contract::QueryInference + 'static>(
        mut self,
        create: impl FnOnce(&Path) -> Q,
    ) -> Self {
        self.inference = Some(Box::new(create(self.embedding_cache_root())));
        self
    }

    pub fn has_query_inference(&self) -> bool {
        self.inference.is_some()
    }

    pub fn paths(&self) -> &ResolvedAtlasPaths {
        &self.paths
    }
    pub fn requested_search_profile(&self) -> Option<&atlas_domain::SearchProfileId> {
        self.default_profile.as_ref()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn native_neighbor_reuse_stats(&self) -> atlas_search::NativeNeighborReuseStats {
        self.native_neighbor_reuse.stats()
    }

    pub fn workspace_location(&self) -> Result<atlas_storage::Workspace, RuntimeError> {
        Ok(atlas_storage::Workspace::at(self.index_path())?)
    }

    pub fn source_root(&self) -> &Path {
        &self.paths.source_root
    }

    pub fn embedding_cache_root(&self) -> &Path {
        &self.paths.embedding_cache_root
    }

    pub fn index_path(&self) -> &Path {
        &self.paths.index_path
    }

    /// Authenticate an existing workspace without changing its format or projections.
    pub fn check_workspace_if_present(&self) -> Result<(), RuntimeError> {
        if let Some(workspace) = self.check_workspace_history_if_present(false)? {
            workspace.read(crate::WORKSPACE_SCHEMA_VERSION)?;
        }
        Ok(())
    }

    /// Manual preparation may initialize an empty workspace but cannot implicitly upgrade it.
    pub fn check_reference_build_workspace(&self) -> Result<(), RuntimeError> {
        self.check_workspace_history_if_present(true).map(|_| ())
    }

    fn check_workspace_history_if_present(
        &self,
        allow_empty: bool,
    ) -> Result<Option<atlas_storage::Workspace>, RuntimeError> {
        let workspace = match atlas_storage::Workspace::existing(self.index_path()) {
            Ok(workspace) => workspace,
            Err(atlas_storage::StorageError::Missing(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let version = crate::authenticated_schema(&workspace)?;
        if version < crate::WORKSPACE_SCHEMA_VERSION && !(version == 0 && allow_empty) {
            return Err(RuntimeError::workspace_upgrade_required(version));
        }
        Ok(Some(workspace))
    }

    /// Upgrade only the authenticated workspace schema. The desktop probes
    /// readiness separately before offering any further setup.
    pub fn upgrade_desktop_workspace(
        &self,
        verify: impl FnOnce(&atlas_storage::Workspace) -> Result<(), String>,
    ) -> Result<(), String> {
        crate::workspace::register_extensions().map_err(|error| error.to_string())?;
        let workspace = atlas_storage::Workspace::existing(self.index_path())
            .map_err(|error| error.to_string())?;
        let _setup = workspace.setup_guard().map_err(|error| match error {
            atlas_storage::StorageError::Busy => "setup already running".into(),
            error => error.to_string(),
        })?;
        let _service = workspace.service_guard().map_err(|error| match error {
            atlas_storage::StorageError::Busy => {
                "Close Atlas desktop and atlas web sessions for this workspace before upgrading."
                    .into()
            }
            error => error.to_string(),
        })?;
        verify(&workspace)?;
        let schema = workspace
            .check_migration_history(crate::workspace::RELEASE_HISTORY)
            .map_err(|error| error.to_string())?;
        if schema == 0 {
            return Err("This workspace needs first-run setup.".into());
        }
        tracing::info!(target: "atlas_progress", phase = "check_setup", "Upgrading workspace format");
        crate::initialize_workspace(workspace.path()).map_err(|error| error.to_string())?;
        Ok(())
    }

    #[cfg(test)]
    /// Apply executable-owned schema and projection upgrades before serving
    /// requests. An absent workspace remains a setup concern.
    pub fn upgrade_workspace_if_present(&self) -> Result<bool, RuntimeError> {
        let Some(workspace) = self.admit_workspace_if_present()? else {
            return Ok(false);
        };
        Ok(atlas_index::ensure_reference_projections(
            &workspace,
            crate::WORKSPACE_SCHEMA_VERSION,
        )?)
    }

    #[cfg(test)]
    /// Admit and upgrade saved workspace schema without reference projection work.
    pub fn admit_workspace_if_present(
        &self,
    ) -> Result<Option<atlas_storage::Workspace>, RuntimeError> {
        if self
            .index_path()
            .try_exists()
            .map_err(atlas_storage::StorageError::from)?
        {
            Ok(Some(crate::initialize_workspace(self.index_path())?))
        } else {
            Ok(None)
        }
    }

    pub fn open_index(&self) -> Result<atlas_index::SqliteIndexReader, atlas_index::IndexError> {
        crate::workspace::open_workspace_index(&self.paths.index_path)
    }
}
