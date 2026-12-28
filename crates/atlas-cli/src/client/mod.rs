//! Local product composition. Command modules call the concrete app facade.
use atlas_app_model::AppError;
use atlas_app_service::{AppServiceError, AppServiceRetrievalMode, AtlasAppService};
use atlas_runtime::{AtlasPathMode, AtlasPathOverrides, AtlasRuntime, AtlasRuntimeOptions};
use std::{path::PathBuf, sync::Arc};
pub(crate) struct ClientOptions {
    pub(crate) search_profile: Option<atlas_domain::SearchProfileId>,
    pub(crate) path_mode: AtlasPathMode,
    pub(crate) index: Option<PathBuf>,
    pub(crate) embedding_cache: Option<PathBuf>,
    pub(crate) retrieval_mode: AppServiceRetrievalMode,
}
impl ClientOptions {
    pub(crate) fn resolve(&self) -> Result<Arc<AtlasRuntime>, AppError> {
        AtlasRuntime::resolve(AtlasRuntimeOptions {
            default_search_profile: self.search_profile.clone(),
            path_mode: self.path_mode,
            overrides: AtlasPathOverrides {
                source_root: None,
                index_path: self.index.clone(),
                embedding_cache_root: self.embedding_cache.clone(),
            },
        })
        .map(|runtime| share_runtime(runtime, self.retrieval_mode))
        .map_err(|error| AppServiceError::from(error).into_app_error())
    }
}

/// Resolve paths once, before attaching the single inference owner shared by workers.
pub(crate) fn share_runtime(
    runtime: AtlasRuntime,
    mode: AppServiceRetrievalMode,
) -> Arc<AtlasRuntime> {
    Arc::new(if mode.requires_query_inference() {
        runtime.with_query_inference(|root| atlas_embedding::SharedQueryInference::new(root))
    } else {
        runtime
    })
}

pub(crate) fn connect(options: ClientOptions) -> Result<AtlasAppService, AppError> {
    AtlasAppService::from_runtime(options.resolve()?, options.retrieval_mode)
        .map_err(AppServiceError::into_app_error)
}
