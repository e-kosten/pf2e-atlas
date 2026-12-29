//! Plan or apply explicit setup, including managed source acquisition and publication.
use crate::desktop_reference::{
    DesktopModelSelection, DesktopReferenceOutcome, DesktopRefreshError, Refresh,
};
use crate::setup_freshness::{
    ReferencePlan, has_current_reference_preparation, matches_complete_pin,
    matches_requested_profiles,
};
use crate::setup_model::*;
use atlas_embedding_contract::required_embedding_model_cache_files;
use atlas_ingest::BuildArtifactReport;
use atlas_runtime::{ReferenceTarget, ResolvedAtlasPaths, open_workspace_index};

mod assets;

fn progress(phase: &str, message: &str) {
    tracing::info!(target:"atlas_progress",phase,"{message}");
}
fn configuration_failure(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    error: String,
) -> SetupReport {
    SetupReport {
        target: options.target,
        ready: false,
        path_mode: paths.mode.as_str(),
        repo_root: paths.repo_root.as_ref().map(|p| p.display().to_string()),
        offline: options.offline,
        check: options.check,
        force_rebuild: options.force_rebuild,
        checks: vec![SetupAction::with_reason(
            SetupActionKind::ValidateIndex,
            SetupActionStatus::Failed,
            &error,
        )],
        actions: vec![],
        readiness: SetupReadiness {
            source: SetupReadinessItem::not_ready(false, &error),
            embedding_model: SetupReadinessItem::not_ready(
                options.target.requires_embeddings(),
                &error,
            ),
            records: SetupReadinessItem::not_ready(true, &error),
            semantic_search: SetupReadinessItem::not_ready(
                options.target.requires_embeddings(),
                &error,
            ),
        },
        paths: SetupPathsReport {
            source: paths.source_root.display().to_string(),
            embedding_cache: paths.embedding_cache_root.display().to_string(),
            index: paths.index_path.display().to_string(),
        },
        search_profiles: vec![],
        build: None,
        embedding_coverage_gap: None,
    }
}

fn reference_failure(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    error: DesktopRefreshError,
    refresh_request: &mut Option<RefreshRequest<'_>>,
) -> SetupReport {
    let busy = matches!(error, DesktopRefreshError::Busy);
    let message = match error {
        DesktopRefreshError::Busy => {
            if let Some(request) = refresh_request {
                (request.on_complete)(DesktopReferenceOutcome::Busy);
            }
            "workspace is busy; retry after the current operation finishes".into()
        }
        DesktopRefreshError::Other(message) => message,
    };
    let mut report = configuration_failure(paths, options, message);
    if busy {
        report.checks[0].cause = Some(SetupCause::Busy);
    }
    report
}

fn stored_reference(
    path: &std::path::Path,
) -> Result<
    (
        atlas_index::SourceArtifactBuildContext,
        atlas_index::ReferenceUpgrade,
    ),
    atlas_index::IndexError,
> {
    let workspace = atlas_storage::Workspace::existing(path)?;
    let read = workspace.read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)?;
    atlas_index::read_reference_upgrade(read.connection())?
        .ok_or_else(|| atlas_index::IndexError::Unavailable("reference context is absent".into()))
}

struct SetupIndexStatus {
    workspace_key: String,
    semantic_ready: bool,
    stored_profiles: Vec<atlas_domain::SearchProfileId>,
    generation: String,
}

pub(crate) fn ensure_setup(paths: &ResolvedAtlasPaths, options: SetupOptions) -> SetupReport {
    ensure_setup_with_seed_policy(
        paths,
        options,
        &mut crate::embedding_seeds::open_published,
        atlas_ingest::SeedBuildPolicy::Strict,
    )
}

pub(crate) fn eligible_desktop_stage(
    paths: &ResolvedAtlasPaths,
) -> Result<DesktopSetupStage, String> {
    desktop_stage(paths).map(|(stage, _)| stage)
}

fn desktop_stage(
    paths: &ResolvedAtlasPaths,
) -> Result<
    (
        DesktopSetupStage,
        Option<atlas_index::RequestedReferenceConfig>,
    ),
    String,
> {
    if paths.mode != atlas_runtime::ResolvedPathMode::Global || paths.source_root_explicit {
        return Err("staged setup requires the managed Atlas workspace".into());
    }
    let workspace = match atlas_storage::Workspace::existing(&paths.index_path) {
        Ok(workspace) => workspace,
        Err(atlas_storage::StorageError::Missing(_)) => {
            return Ok((DesktopSetupStage::FirstRun, None));
        }
        Err(error) => return Err(error.to_string()),
    };
    atlas_runtime::check_workspace_history(&workspace).map_err(|error| error.to_string())?;
    let read = workspace
        .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .map_err(|error| error.to_string())?;
    let config =
        atlas_index::read_requested_reference_config(&read).map_err(|error| error.to_string())?;
    if config.as_ref().is_some_and(|config| {
        config.source_root != paths.managed_source_root
            || config.manifest_path.is_some()
            || config.indexing_locale != "en"
    }) {
        return Err("reference configuration changed; update reference data explicitly".into());
    }
    let revision = read
        .reference_revision()
        .map_err(|error| error.to_string())?;
    let context = atlas_index::read_stored_reference_context(read.connection())
        .map_err(|error| error.to_string())?;
    match context {
        None if revision == 0 => Ok((DesktopSetupStage::FirstRun, None)),
        Some(context)
            if config
                .as_ref()
                .is_some_and(|config| can_resume_desktop_stage(paths, config, &context)) =>
        {
            Ok((DesktopSetupStage::Resume, config))
        }
        _ => Err("the workspace does not need staged semantic setup".into()),
    }
}

pub(crate) fn can_resume_desktop_stage(
    paths: &ResolvedAtlasPaths,
    config: &atlas_index::RequestedReferenceConfig,
    context: &atlas_index::SourceArtifactBuildContext,
) -> bool {
    config.source_root == paths.managed_source_root
        && config.manifest_path.is_none()
        && config.indexing_locale == "en"
        && !config.search_profiles.is_empty()
        && context.search_profiles.is_empty()
        && context.indexing_locale == "en"
        && has_current_reference_preparation(context)
        && context.source_revision.as_deref()
            == Some(atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT)
}

fn report_publication(
    paths: &ResolvedAtlasPaths,
    semantic: bool,
    expected_revision: u64,
    on_publish: &mut dyn FnMut(SetupPublication),
) -> Result<u64, String> {
    let index = open_workspace_index(&paths.index_path).map_err(|error| error.to_string())?;
    let instance = index.artifact_instance();
    let revision = instance.reference_revision();
    if revision != expected_revision || index.context().search_profiles.is_empty() == semantic {
        return Err("reference publication changed during setup; reopen Atlas".into());
    }
    let generation = instance.generation();
    let workspace_key = instance.workspace_key().to_owned();
    let workspace = paths
        .index_path
        .canonicalize()
        .map_err(|error| error.to_string())?;
    drop(index);
    on_publish(SetupPublication {
        workspace_key,
        workspace,
        generation,
        semantic,
    });
    Ok(revision)
}

pub(crate) fn staged_desktop_setup(
    paths: &ResolvedAtlasPaths,
    options: SetupOptions,
    stage: DesktopSetupStage,
    mut on_publish: impl FnMut(SetupPublication),
) -> SetupReport {
    run_setup(
        paths,
        options,
        &mut crate::embedding_seeds::open_published,
        atlas_ingest::SeedBuildPolicy::Strict,
        Some((stage, &mut on_publish)),
        None,
    )
}

struct RefreshRequest<'a> {
    offer: &'a str,
    models: Option<&'a DesktopModelSelection>,
    on_complete: &'a mut dyn FnMut(DesktopReferenceOutcome),
}

pub(crate) fn refresh_desktop_reference(
    paths: &ResolvedAtlasPaths,
    options: SetupOptions,
    offer: &str,
    models: Option<&DesktopModelSelection>,
    mut on_complete: impl FnMut(DesktopReferenceOutcome),
) -> SetupReport {
    run_setup(
        paths,
        options,
        &mut crate::embedding_seeds::open_published,
        atlas_ingest::SeedBuildPolicy::Strict,
        None,
        Some(RefreshRequest {
            offer,
            models,
            on_complete: &mut on_complete,
        }),
    )
}

pub(crate) fn ensure_setup_with_seed_policy(
    paths: &ResolvedAtlasPaths,
    options: SetupOptions,
    seed_source: &mut crate::embedding_seeds::SeedSource<'_>,
    seed_policy: atlas_ingest::SeedBuildPolicy,
) -> SetupReport {
    run_setup(paths, options, seed_source, seed_policy, None, None)
}

fn run_setup(
    paths: &ResolvedAtlasPaths,
    mut options: SetupOptions,
    seed_source: &mut crate::embedding_seeds::SeedSource<'_>,
    seed_policy: atlas_ingest::SeedBuildPolicy,
    mut staged: Option<(DesktopSetupStage, &mut dyn FnMut(SetupPublication))>,
    mut refresh_request: Option<RefreshRequest<'_>>,
) -> SetupReport {
    // Emit progress before configuration and workspace checks, which can take
    // noticeable time on a fresh install or a large existing workspace.
    progress("check_setup", "Checking setup");
    let _setup = if options.check {
        None
    } else {
        let workspace = if refresh_request.is_some() {
            atlas_storage::Workspace::existing(&paths.index_path)
        } else {
            atlas_storage::Workspace::at(&paths.index_path)
        };
        match workspace.and_then(|workspace| Ok((workspace.setup_guard()?, workspace))) {
            Ok(guarded) => Some(guarded),
            Err(atlas_storage::StorageError::Busy) => {
                return reference_failure(
                    paths,
                    &options,
                    DesktopRefreshError::Busy,
                    &mut refresh_request,
                );
            }
            Err(error) => return configuration_failure(paths, &options, error.to_string()),
        }
    };
    if let Some(check) = options.desktop_workspace_check
        && let Some((_, workspace)) = &_setup
        && let Err(error) = check(workspace)
    {
        return configuration_failure(paths, &options, error);
    }
    let refresh = if let (Some(request), Some((_, workspace))) = (&refresh_request, &_setup) {
        let admitted = match request.models {
            Some(selection) => Refresh::admit_models(
                paths,
                workspace,
                request.offer,
                selection,
                options.build_embeddings_locally,
            ),
            None => Refresh::admit(paths, workspace, request.offer),
        };
        match admitted {
            Ok(refresh) => {
                options.target = if refresh.configuration.search_profiles.is_empty() {
                    ReferenceTarget::Records
                } else {
                    ReferenceTarget::Full
                };
                Some(refresh)
            }
            Err(error) => {
                return reference_failure(paths, &options, error, &mut refresh_request);
            }
        }
    } else {
        None
    };
    let changing_models = refresh
        .as_ref()
        .is_some_and(|refresh| refresh.models.is_some());
    let _model_pause = if changing_models {
        match atlas_storage::Workspace::existing(&paths.index_path)
            .and_then(|workspace| workspace.pause_saved_writes())
        {
            Ok(guard) => {
                progress("saved_writes_paused", "Preparing search models");
                Some(guard)
            }
            Err(error) => {
                return reference_failure(paths, &options, error.into(), &mut refresh_request);
            }
        }
    } else {
        None
    };
    let mut resume_config = None;
    let _pause = if let Some((stage, _)) = &staged {
        if options.check
            || options.force_rebuild
            || !options.target.requires_embeddings()
            || options.locale.is_some()
            || !options.search_profiles.is_empty()
        {
            return configuration_failure(paths, &options, "invalid staged setup options".into());
        }
        if *stage == DesktopSetupStage::Fixture {
            if !options.offline || !paths.source_root_explicit || paths.index_path.exists() {
                return configuration_failure(
                    paths,
                    &options,
                    "staged fixture requires fresh offline setup".into(),
                );
            }
        } else {
            match desktop_stage(paths) {
                Ok((eligible, config)) if eligible == *stage => resume_config = config,
                Ok(_) => {
                    return configuration_failure(
                        paths,
                        &options,
                        "workspace setup stage changed; reopen Atlas".into(),
                    );
                }
                Err(error) => return configuration_failure(paths, &options, error),
            }
        }
        match atlas_storage::Workspace::at(&paths.index_path)
            .and_then(|workspace| workspace.pause_saved_writes())
        {
            Ok(guard) => {
                progress("saved_writes_paused", "Preparing search");
                Some(guard)
            }
            Err(error) => return configuration_failure(paths, &options, error.to_string()),
        }
    } else {
        None
    };
    let _upgrade = if refresh.is_none() && !options.check && paths.index_path.is_file() {
        let workspace = match atlas_storage::Workspace::existing(&paths.index_path) {
            Ok(workspace) => workspace,
            Err(error) => return configuration_failure(paths, &options, error.to_string()),
        };
        match atlas_runtime::authenticated_schema(&workspace) {
            Ok(version) if version < atlas_runtime::WORKSPACE_SCHEMA_VERSION => {
                match workspace.service_guard() {
                    Ok(guard) => Some(guard),
                    Err(atlas_storage::StorageError::Busy) => {
                        return configuration_failure(
                            paths, &options,
                            "close Atlas desktop and atlas web sessions for this workspace before upgrading".into(),
                        );
                    }
                    Err(error) => return configuration_failure(paths, &options, error.to_string()),
                }
            }
            Ok(_) => None,
            Err(error) => return configuration_failure(paths, &options, error.to_string()),
        }
    } else {
        None
    };
    let configuration = match refresh
        .as_ref()
        .map(|refresh| refresh.configuration.clone())
        .or(resume_config)
        .map(|config| {
            crate::source_configuration::validate_effective(&config, options.embedding_batch_size)?;
            Ok(config)
        })
        .unwrap_or_else(|| {
            crate::source_configuration::resolve_setup_configuration(paths, &options)
        }) {
        Ok(configuration) => configuration,
        Err(crate::ReferenceBuildError::InvalidInput(message)) => {
            let mut report = configuration_failure(paths, &options, message);
            report.checks[0].cause = Some(SetupCause::InvalidInput);
            return report;
        }
        Err(crate::ReferenceBuildError::Environment(message)) => {
            return configuration_failure(paths, &options, message);
        }
    };
    let managed_source = configuration.source_root == paths.managed_source_root;
    let mut effective_paths = paths.clone();
    effective_paths.source_root = configuration.source_root.clone();
    let paths = &effective_paths;
    options.search_profiles = configuration.search_profiles.clone();
    if options.search_profiles.is_empty() {
        options.target = ReferenceTarget::Records;
    }
    let use_seeds = managed_source
        && !paths.source_root_explicit
        && configuration.manifest_path.is_none()
        && configuration.indexing_locale == "en"
        && !options.build_embeddings_locally;
    if seed_policy != atlas_ingest::SeedBuildPolicy::Strict && !use_seeds {
        return configuration_failure(
            paths,
            &options,
            "seed tools require the managed English source and pinned models".into(),
        );
    }
    let prepare_embeddings = !options.search_profiles.is_empty();
    let mut checks = Vec::new();
    let mut actions = Vec::new();
    let models = assets::SearchModels::resolve(paths, &options, &mut actions);
    let assets::Source {
        mut captured,
        issue: source_issue,
    } = assets::capture(
        paths,
        &options,
        &configuration,
        &models,
        changing_models,
        &mut checks,
        &mut actions,
    );
    let source_ready = captured.is_some();
    let complete_pin = captured
        .as_ref()
        .is_some_and(atlas_ingest::CapturedBuildInputs::is_complete_pin);
    let use_seeds = use_seeds && complete_pin;
    if refresh.is_some()
        && source_ready
        && !complete_pin
        && !crate::desktop_reference::fixture(paths)
    {
        return configuration_failure(
            paths,
            &options,
            "Desktop reference updates require the verified complete source.".into(),
        );
    }
    if changing_models
        && !captured.as_ref().is_some_and(|inputs| {
            stored_reference(&paths.index_path)
                .is_ok_and(|(context, _)| matches_complete_pin(inputs, &context))
        })
    {
        return configuration_failure(
            paths,
            &options,
            "Update reference data before changing the installed search models.".into(),
        );
    }
    let staged_revision = if let Some((stage, on_publish)) = &mut staged {
        let result = (|| -> Result<u64, String> {
            let inputs = captured.as_mut().ok_or_else(|| {
                source_issue
                    .clone()
                    .unwrap_or_else(|| "reference source is unavailable".into())
            })?;
            let workspace = atlas_storage::Workspace::existing(&paths.index_path)
                .map_err(|error| error.to_string())?;
            if matches!(
                stage,
                DesktopSetupStage::FirstRun | DesktopSetupStage::Fixture
            ) {
                progress("build_keyword_index", "Building keyword search index");
                inputs
                    .build_keyword_stage(&workspace, atlas_runtime::WORKSPACE_SCHEMA_VERSION)
                    .map_err(|error| error.to_string())?;
                report_publication(paths, false, 1, *on_publish)
            } else {
                let index =
                    open_workspace_index(&paths.index_path).map_err(|error| error.to_string())?;
                if !index.context().search_profiles.is_empty()
                    || !matches_complete_pin(inputs, index.context())
                {
                    return Err("reference data changed; update reference data explicitly".into());
                }
                Ok(index.artifact_instance().reference_revision())
            }
        })();
        match result {
            Ok(revision) => Some(revision),
            Err(error) => return configuration_failure(paths, &options, error),
        }
    } else {
        None
    };
    let profile_assets = atlas_runtime::ProfileAssets::default();
    let model_ready = models.prepare(paths, &options, &profile_assets, source_ready, &mut actions);
    progress("check_workspace", "Checking workspace index");
    let locale = configuration.indexing_locale.clone();
    let refresh_owner = match refresh
        .as_ref()
        .map(|refresh| refresh.publication_owner(paths))
        .transpose()
    {
        Ok(owner) => owner,
        Err(error) => return reference_failure(paths, &options, error, &mut refresh_request),
    };
    let reference_path = refresh
        .as_ref()
        .map_or(paths.index_path.as_path(), |refresh| {
            refresh.workspace.path()
        });
    let prior = stored_reference(reference_path);
    let blocked = if source_issue.is_some() {
        Some(SetupCause::SourceUnavailable)
    } else {
        models.invalid.then_some(SetupCause::ProfilesChanged)
    };
    let plan = ReferencePlan::assess(
        &options,
        prior.as_ref().ok(),
        captured.as_ref(),
        &locale,
        refresh.is_some() && !crate::desktop_reference::fixture(paths),
        blocked,
    );
    if changing_models && !plan.can_change_models {
        return configuration_failure(
            paths,
            &options,
            "Update reference data before changing the installed search models.".into(),
        );
    }
    if !options.check && plan.refresh_projections {
        let upgraded = (|| -> Result<(), DesktopRefreshError> {
            if let Some((refresh, owner)) = refresh.as_ref().zip(refresh_owner.as_ref()) {
                refresh.check_location(paths)?;
                atlas_index::refresh_reference_projections(
                    &refresh.workspace,
                    owner,
                    atlas_runtime::WORKSPACE_SCHEMA_VERSION,
                    || {
                        refresh
                            .check_location(paths)
                            .map_err(atlas_index::IndexError::Operation)
                    },
                )?;
                return Ok(());
            }
            let workspace = atlas_runtime::initialize_workspace(&paths.index_path)
                .map_err(|e| e.to_string())?;
            atlas_index::ensure_reference_projections(
                &workspace,
                atlas_runtime::WORKSPACE_SCHEMA_VERSION,
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(error) = upgraded {
            return reference_failure(paths, &options, error, &mut refresh_request);
        }
    }
    let index_ready = open_workspace_index(reference_path).is_ok_and(|index| {
        !prepare_embeddings
            || (index.require_vectors().is_ok()
                && matches_requested_profiles(index.context(), &options.search_profiles))
    });
    let build_cause = plan.build_cause(index_ready);
    checks.push(plan.analysis);
    let mut build = None;
    let mut embedding_coverage_gap = None;
    let mut build_failed = false;
    if let Some(cause) = build_cause {
        if options.check {
            actions.push(
                SetupAction::with_reason(
                    SetupActionKind::BuildIndex,
                    SetupActionStatus::Planned,
                    "artifact requires rebuild",
                )
                .because(cause),
            );
        } else if models.invalid || !source_ready || (prepare_embeddings && !model_ready) {
            actions.push(
                SetupAction::with_reason(
                    SetupActionKind::BuildIndex,
                    SetupActionStatus::Blocked,
                    "source or required embedding assets are unavailable",
                )
                .because(if !source_ready {
                    SetupCause::SourceUnavailable
                } else if models.invalid {
                    SetupCause::ProfilesChanged
                } else {
                    SetupCause::ModelUnavailable
                }),
            );
        } else {
            progress("build_index", "Building search index");
            let mut load = |model: &atlas_index::SourceSearchProfileIdentity,
                            scratch: &std::path::Path,
                            part| {
                if refresh.is_some() && !use_seeds && !options.build_embeddings_locally {
                    return Err(
                        "No precomputed embeddings are available for this indexing configuration"
                            .into(),
                    );
                }
                seed_source(model, scratch, options.offline, part)
            };
            let result = (|| -> Result<BuildArtifactReport, atlas_ingest::IngestError> {
                let inputs = captured.take().ok_or_else(|| {
                    atlas_ingest::IngestError::ArtifactWriteFailed(
                        "source inputs were not captured".into(),
                    )
                })?;
                if let Some((refresh, owner)) = refresh.as_ref().zip(refresh_owner.as_ref()) {
                    inputs.refresh_reference(
                        &refresh.workspace,
                        owner,
                        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
                        (use_seeds || !options.build_embeddings_locally).then_some(&mut load),
                        &|| {
                            refresh
                                .check_location(paths)
                                .map_err(atlas_index::IndexError::Operation)
                        },
                        refresh.models.as_ref(),
                    )
                } else if let Some(revision) = staged_revision {
                    let workspace = atlas_storage::Workspace::existing(&paths.index_path)?;
                    inputs.build_semantic_stage(
                        &workspace,
                        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
                        revision,
                        use_seeds.then_some(&mut load),
                    )
                } else {
                    let workspace = atlas_runtime::initialize_workspace(&paths.index_path)
                        .map_err(|error| {
                            atlas_ingest::IngestError::ArtifactWriteFailed(error.to_string())
                        })?;
                    inputs.build_with_seed_policy(
                        &workspace,
                        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
                        use_seeds.then_some(&mut load),
                        seed_policy,
                    )
                }
            })();
            match result {
                Ok(r) => {
                    build = Some(r.into());
                    actions.push(SetupAction::new(
                        SetupActionKind::BuildIndex,
                        SetupActionStatus::Done,
                    ));
                }
                Err(e) => {
                    if refresh.is_some()
                        && matches!(&e, atlas_ingest::IngestError::Storage(error) if error.is_contention())
                    {
                        return reference_failure(
                            paths,
                            &options,
                            DesktopRefreshError::Busy,
                            &mut refresh_request,
                        );
                    }
                    build_failed = true;
                    let (kind, reason) = match &e {
                        atlas_ingest::IngestError::EmbeddingCoverageGap(gap) => {
                            embedding_coverage_gap = Some((**gap).clone());
                            (SetupActionKind::PrepareEmbeddingSeed, e.to_string())
                        }
                        atlas_ingest::IngestError::EmbeddingSeedUnavailable { .. } => (
                            SetupActionKind::PrepareEmbeddingSeed,
                            format!(
                                "{e}. Retry setup or use --build-embeddings-locally to generate missing embeddings."
                            ),
                        ),
                        _ => (SetupActionKind::BuildIndex, e.to_string()),
                    };
                    let failure = if kind == SetupActionKind::PrepareEmbeddingSeed {
                        SetupCause::SeedUnavailable
                    } else {
                        SetupCause::IndexUnavailable
                    };
                    actions.push(
                        SetupAction::with_reason(kind, SetupActionStatus::Failed, reason)
                            .because(failure),
                    );
                }
            }
        }
    } else {
        actions.push(SetupAction::new(
            SetupActionKind::BuildIndex,
            SetupActionStatus::Skipped,
        ));
    }
    if staged.is_none() && refresh.is_none() && !options.check && !build_failed && build.is_none() {
        let reclaimed = (|| -> Result<(), String> {
            let workspace = atlas_runtime::initialize_workspace(&paths.index_path)
                .map_err(|e| e.to_string())?;
            let owner = workspace.update_owner().map_err(|e| e.to_string())?;
            atlas_index::recover_reference_publication(
                &owner,
                atlas_runtime::WORKSPACE_SCHEMA_VERSION,
            )
            .map_err(|e| e.to_string())?;
            owner
                .reclaim_space(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
                .map_err(|e| {
                    format!("Reference data is retained; database space was not reclaimed: {e}")
                })?;
            Ok(())
        })();
        if let Err(error) = reclaimed {
            return configuration_failure(paths, &options, error);
        }
    }
    // Publication updates reference rows transactionally, preserving saved domains.
    if let Some(refresh) = &refresh
        && let Err(error) = refresh.check_location(paths)
    {
        return configuration_failure(paths, &options, error);
    }
    let current = open_workspace_index(reference_path).map(|index| {
        let semantic_ready = model_ready
            && index.require_vectors().is_ok()
            && options
                .search_profiles
                .iter()
                .all(|id| index.context().search_profile(id).is_ok());
        SetupIndexStatus {
            semantic_ready,
            stored_profiles: index
                .context()
                .search_profiles
                .iter()
                .map(|profile| profile.profile_id.clone())
                .collect(),
            generation: index.artifact_instance().generation(),
            workspace_key: index.artifact_instance().workspace_key().to_owned(),
        }
    });
    let records_ready =
        current.is_ok() && !build_failed && (build_cause.is_none() || build.is_some());
    let semantic_ready = records_ready && current.as_ref().is_ok_and(|index| index.semantic_ready);
    if semantic_ready
        && let (Some(revision), Some((_, on_publish))) = (staged_revision, staged)
        && let Err(error) = report_publication(paths, true, revision + 1, on_publish)
    {
        return configuration_failure(paths, &options, error);
    }
    checks.push(match &current {
        Ok(_) => SetupAction::with_reason(
            SetupActionKind::ValidateIndex,
            SetupActionStatus::Done,
            "cheap executable schema/catalog check; full snapshot validation is a separate operation",
        ),
        Err(e) => SetupAction::with_reason(
            SetupActionKind::ValidateIndex,
            SetupActionStatus::Blocked,
            e.to_string(),
        ).because(SetupCause::IndexUnavailable),
    });
    let readiness = SetupReadiness::assess(
        options.target,
        source_ready,
        source_issue.as_deref(),
        model_ready,
        records_ready,
        semantic_ready,
    );
    let report = SetupReport {
        target: options.target,
        ready: readiness.satisfied(),
        path_mode: paths.mode.as_str(),
        repo_root: paths.repo_root.as_ref().map(|p| p.display().to_string()),
        offline: options.offline,
        check: options.check,
        force_rebuild: options.force_rebuild,
        checks,
        actions,
        readiness,
        paths: SetupPathsReport {
            source: paths.source_root.display().to_string(),
            embedding_cache: paths.embedding_cache_root.display().to_string(),
            index: paths.index_path.display().to_string(),
        },
        search_profiles: models
            .configurations
            .iter()
            .map(|config| {
                let profile = atlas_embedding_contract::profile_for_model(config.model);
                SetupEmbeddingReport {
                    profile_id: profile.profile_id(),
                    stored: current
                        .as_ref()
                        .is_ok_and(|index| index.stored_profiles.contains(&profile.profile_id())),
                    model: config.model_spec().model_id.into(),
                    model_path: config.model_dir().display().to_string(),
                    cache_root: paths.embedding_cache_root.display().to_string(),
                    ready: options.target.requires_embeddings() && profile_assets.ready(config),
                    missing_files: required_embedding_model_cache_files(config)
                        .iter()
                        .filter(|file| !file.local_path.is_file())
                        .map(|file| file.local_path.display().to_string())
                        .collect(),
                }
            })
            .collect(),
        build,
        embedding_coverage_gap,
    };
    if let Some((refresh, RefreshRequest { on_complete, .. })) = refresh.zip(refresh_request) {
        if let Err(error) = refresh.check_location(paths) {
            return configuration_failure(paths, &options, error);
        }
        if report.ready
            && let Ok(SetupIndexStatus {
                workspace_key,
                generation,
                ..
            }) = current
        {
            on_complete(DesktopReferenceOutcome::Ready {
                workspace_key,
                updated: refresh.generation != generation,
                model_repaired: report.actions.iter().any(|action| {
                    action.kind == SetupActionKind::PrepareEmbeddingModel
                        && action.status == SetupActionStatus::Done
                }),
                generation,
            });
        } else if !options.build_embeddings_locally
            && report.actions.iter().any(|action| {
                action.kind == SetupActionKind::PrepareEmbeddingSeed
                    && action.status == SetupActionStatus::Failed
            })
            && let Some(retry_offer) = refresh.retry_offer(paths)
        {
            on_complete(DesktopReferenceOutcome::SeedUnavailable { retry_offer });
        }
    }
    tracing::info!(target:"atlas_progress", complete=true, "Setup finished");
    report
}
impl From<BuildArtifactReport> for SetupBuildReport {
    fn from(r: BuildArtifactReport) -> Self {
        Self {
            admission: r.admission,
            profiles: r.profiles,
            pack_count: r.pack_count,
            record_count: r.record_count,
            product_record_count: r.product_record_count,
            semantic_unit_count: r.semantic_unit_count,
            inferred_inputs: r.inferred_inputs,
            reused_inputs: r.reused_inputs,
            context_shortened_sections: r.context_shortened_sections,
            source_fingerprint: r.source_fingerprint,
            build_duration_ms: r.build_duration_ms,
        }
    }
}
