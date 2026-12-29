//! Acquire the source and requested models at their respective setup stages.
//! Desktop setup may publish a keyword index between these two steps.
use super::progress;
use crate::setup_freshness::capture_build_inputs;
use crate::setup_model::{
    SetupAction, SetupActionKind, SetupActionStatus, SetupCause, SetupOptions,
};
use atlas_embedding::prepare_embedding_model_cache;
use atlas_embedding_contract::EmbeddingRuntimeConfig;
use atlas_ingest::{BuildArtifactOptions, CapturedBuildInputs};
use atlas_runtime::{ProfileAssets, ResolvedAtlasPaths};

pub(super) struct SearchModels {
    pub configurations: Vec<EmbeddingRuntimeConfig>,
    pub invalid: bool,
}

impl SearchModels {
    pub fn resolve(
        paths: &ResolvedAtlasPaths,
        options: &SetupOptions,
        actions: &mut Vec<SetupAction>,
    ) -> Self {
        let mut configurations = Vec::new();
        let mut profile_error = None;
        let mut seen = std::collections::BTreeSet::new();
        for id in &options.search_profiles {
            match atlas_embedding_contract::search_profile(id) {
                Ok(profile) if seen.insert(id.clone()) => configurations.push(
                    EmbeddingRuntimeConfig::new(profile.model, &paths.embedding_cache_root),
                ),
                _ => profile_error = Some(format!("unsupported or duplicate search profile: {id}")),
            }
        }
        configurations
            .sort_by_key(|c| atlas_embedding_contract::profile_for_model(c.model).profile_id());
        if options.target.requires_embeddings() && configurations.is_empty() {
            profile_error = Some("full setup requires at least one search profile".into());
        }
        if let Some(reason) = &profile_error {
            actions.push(
                SetupAction::with_reason(
                    SetupActionKind::PrepareEmbeddingModel,
                    SetupActionStatus::Failed,
                    reason,
                )
                .because(SetupCause::ProfilesChanged),
            );
        }
        Self {
            configurations,
            invalid: profile_error.is_some(),
        }
    }

    pub fn prepare(
        &self,
        paths: &ResolvedAtlasPaths,
        options: &SetupOptions,
        profile_assets: &ProfileAssets,
        source_ready: bool,
        actions: &mut Vec<SetupAction>,
    ) -> bool {
        let configurations = &self.configurations;
        let prepare_embeddings = !options.search_profiles.is_empty();
        let mut model_ready = prepare_embeddings
            && !self.invalid
            && configurations.iter().all(|c| profile_assets.ready(c))
            && atlas_embedding::TextEmbeddingTokenizer::load_baseline(&paths.embedding_cache_root)
                .is_ok();
        if source_ready && prepare_embeddings && !model_ready && !self.invalid {
            if options.check || options.offline {
                actions.push(SetupAction::missing_asset(
                    SetupActionKind::PrepareEmbeddingModel,
                    SetupCause::ModelUnavailable,
                    options.offline,
                    "required pinned embedding assets are missing or invalid",
                ));
            } else {
                progress("prepare_embedding_model", "Preparing search models");
                match (|| {
                    atlas_embedding::prepare_baseline_tokenizer_cache(&paths.embedding_cache_root)?;
                    for config in configurations {
                        prepare_embedding_model_cache(config)?;
                    }
                    Ok::<_, atlas_embedding_contract::EmbeddingError>(())
                })() {
                    Ok(_) => {
                        model_ready = true;
                        actions.push(SetupAction::new(
                            SetupActionKind::PrepareEmbeddingModel,
                            SetupActionStatus::Done,
                        ));
                    }
                    Err(e) => {
                        let message = if matches!(
                            e,
                            atlas_embedding_contract::EmbeddingError::ModelCacheDownloadFailed { .. }
                        ) {
                            tracing::warn!(error = %e, "Search model download failed");
                            "Atlas couldn’t download a search model. Check your connection and retry setup.".into()
                        } else {
                            e.to_string()
                        };
                        actions.push(
                            SetupAction::with_reason(
                                SetupActionKind::PrepareEmbeddingModel,
                                SetupActionStatus::Failed,
                                message,
                            )
                            .because(SetupCause::ModelUnavailable),
                        );
                    }
                }
            }
        }
        model_ready
    }
}

pub(super) struct Source {
    pub captured: Option<CapturedBuildInputs>,
    pub issue: Option<String>,
}

pub(super) fn capture(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    configuration: &atlas_index::RequestedReferenceConfig,
    models: &SearchModels,
    changing_models: bool,
    checks: &mut Vec<SetupAction>,
    actions: &mut Vec<SetupAction>,
) -> Source {
    let managed_source = paths.source_root == paths.managed_source_root;
    let mut source_ready = paths.source_root.is_dir();
    let mut source_issue = None;
    let mut captured = None;
    let mut acquired = None;
    if !source_ready && managed_source && !models.invalid && !changing_models {
        if options.check || options.offline {
            actions.push(SetupAction::missing_asset(
                SetupActionKind::FetchSource,
                SetupCause::SourceUnavailable,
                options.offline,
                format!(
                    "pinned PF2e {} reference {} is missing",
                    atlas_foundry_model::generated::REFERENCE_SOURCE_VERSION,
                    atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT
                ),
            ));
        } else {
            progress("fetch_source", "Preparing Foundry source");
            match crate::source_acquisition::acquire(&paths.source_root) {
                Ok(tree) => {
                    acquired = Some(tree);
                    source_ready = true;
                    actions.push(SetupAction::new(
                        SetupActionKind::FetchSource,
                        SetupActionStatus::Done,
                    ));
                }
                Err(error) => {
                    source_issue = Some(error.clone());
                    actions.push(
                        SetupAction::with_reason(
                            SetupActionKind::FetchSource,
                            SetupActionStatus::Failed,
                            error,
                        )
                        .because(SetupCause::SourceUnavailable),
                    );
                }
            }
        }
    }
    if source_ready {
        let validation = if let Some(tree) = acquired {
            Ok(atlas_ingest::SourceEvidence::Verified(tree))
        } else if managed_source && !(options.offline && crate::desktop_reference::fixture(paths)) {
            crate::source_acquisition::validate(&paths.source_root)
                .map(atlas_ingest::SourceEvidence::Verified)
                .map_err(|error| (error, false))
        } else {
            Ok(atlas_ingest::SourceEvidence::DetectGit)
        }
        .and_then(|evidence| {
            capture_build_inputs(
                BuildArtifactOptions {
                    source_root: paths.source_root.clone(),
                    output_path: paths.index_path.clone(),
                    manifest_path: configuration.manifest_path.clone(),
                    locale: configuration.indexing_locale.clone(),
                    search_profiles: models.configurations.clone(),
                    reuse_passage_layouts: !options.force_rebuild,
                    embedding_batch_size: options.embedding_batch_size,
                },
                evidence,
            )
            .map_err(|error| {
                let failed = !matches!(error, atlas_ingest::IngestError::SourceIncompatible(_));
                (error.to_string(), failed)
            })
        });
        match validation {
            Ok(inputs) => captured = Some(inputs),
            Err((error, failed)) => {
                source_issue = Some(error.clone());
                checks.push(
                    SetupAction::with_reason(
                        SetupActionKind::AnalyzeSource,
                        if failed {
                            SetupActionStatus::Failed
                        } else {
                            SetupActionStatus::Blocked
                        },
                        error,
                    )
                    .because(SetupCause::SourceUnavailable),
                );
            }
        }
    }
    Source {
        captured,
        issue: source_issue,
    }
}
