use std::io::IsTerminal;
use std::process::ExitCode;

use atlas_maintenance::{
    AtlasMaintenance, SetupActionKind, SetupActionStatus, SetupCleanOptions, SetupCleanTargetKind,
    SetupCleanTargetStatus, SetupExitClass, SetupOptions, SetupReadinessStatus,
};
use atlas_runtime::{AtlasPathOverrides, AtlasRuntime, AtlasRuntimeOptions, ReferenceTarget};
use serde::Serialize;

use atlas_cli_support::format_duration_ms;
use atlas_cli_support::{write_json_data, write_json_error};

pub(crate) mod args;

use args::{SetupArgs, SetupCommand, SetupPathOptions, SetupRunOptions};
use atlas_desktop_protocol::{
    SetupStage as DesktopStage,
    request::{Completion, Request, Setup},
};

pub(crate) fn run_setup(mut args: SetupArgs) -> Result<ExitCode, String> {
    let json = args.paths.json;
    if let Some(SetupCommand::Clean(options)) = args.command {
        if args.desktop_request.is_some()
            || args.run.check
            || args.run.offline
            || args.run.has_install_options()
        {
            return invalid_setup_input(json,
                "Use install options with atlas setup. Use setup clean --check for a cleanup dry run.".into());
        }
        return match setup_runtime(args.paths) {
            Ok(runtime) => run_setup_clean(runtime, options, json),
            Err(message) => invalid_setup_input(json, message),
        };
    }
    let Some(intent) = args.desktop_request.take() else {
        return match setup_runtime(args.paths) {
            Ok(runtime) => run_setup_install(runtime, args.run, None, false, json, false),
            Err(message) => invalid_setup_input(json, message),
        };
    };
    if matches!(intent, Setup::Check {}) && args.run.check && !args.run.has_install_options() {
        return run_setup_install(
            setup_runtime(args.paths)?,
            args.run,
            None,
            false,
            true,
            false,
        );
    }
    #[cfg(feature = "web")]
    {
        let fixture = cfg!(debug_assertions)
            && matches!(
                intent,
                Setup::Prepare { .. }
                    | Setup::Stage {
                        stage: DesktopStage::FirstRun,
                        ..
                    }
            )
            && std::env::var_os("ATLAS_PILOT_SMOKE").is_some()
            && std::env::var_os("ATLAS_PILOT_HOME")
                .filter(|home| std::env::var_os("HOME").as_ref() == Some(home))
                .is_some_and(|home| {
                    args.paths.source.as_ref()
                        == Some(&std::path::PathBuf::from(home).join("source"))
                });
        if !matches!(args.paths.path_mode, atlas_cli_support::CliPathMode::Global)
            || args.paths.embedding_cache_path.is_some()
            || args
                .paths
                .index
                .as_deref()
                .is_none_or(|path| !crate::commands::desktop_workspace::is_managed_index(path))
            || args.run.check
            || args.run.has_install_options()
            || ((args.paths.source.is_some() || args.run.offline) && !fixture)
        {
            return invalid_setup_input(json, "Invalid desktop setup request.".into());
        }
        let start_desktop = || {
            std::thread::spawn(|| {
                let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
                let _ = atlas_cli_support::write_json_data(
                    atlas_desktop_protocol::request::Request::new(
                        atlas_desktop_protocol::request::Completion::Cancelled {},
                    ),
                );
                std::process::exit(130);
            });
            setup_runtime(args.paths)
        };
        match intent {
            Setup::Check {} => invalid_setup_input(json, "Invalid desktop setup request.".into()),
            Setup::Upgrade {} => {
                let outcome = match start_desktop()?.upgrade_desktop_workspace(
                    crate::commands::desktop_workspace::verify_expected_workspace,
                ) {
                    Ok(()) => Completion::Ready {},
                    Err(error)
                        if matches!(
                            error.kind(),
                            atlas_runtime::RuntimeErrorKind::WorkspaceBusy
                        ) =>
                    {
                        Completion::Busy {
                            message: error.to_string(),
                        }
                    }
                    Err(error) => Completion::Failed {
                        message: error.to_string(),
                    },
                };
                finish_desktop(outcome)
            }
            Setup::Prepare { local } | Setup::Stage { local, .. } => {
                args.run.build_embeddings_locally = local;
                let stage = match intent {
                    Setup::Stage { stage, .. } => Some(stage),
                    _ => None,
                };
                run_setup_install(start_desktop()?, args.run, stage, fixture, true, true)
            }
            Setup::Refresh { offer, local } => {
                desktop_reference(&start_desktop()?, offer, None, false, local)
            }
            Setup::Models {
                offer,
                selection,
                local,
            } => desktop_reference(&start_desktop()?, offer, Some(selection), false, local),
            Setup::SetDefault { offer, selection } => {
                desktop_reference(&start_desktop()?, offer, Some(selection), true, false)
            }
        }
    }
    #[cfg(not(feature = "web"))]
    invalid_setup_input(
        json,
        "Desktop setup requires the bundled Atlas command.".into(),
    )
}

#[cfg(feature = "web")]
fn desktop_reference(
    runtime: &AtlasRuntime,
    offer: String,
    models: Option<atlas_desktop_protocol::ModelSelection>,
    default_only: bool,
    local: bool,
) -> Result<ExitCode, String> {
    if offer.len() != 64 || !offer.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return invalid_setup_input(true, "Invalid desktop reference offer.".into());
    }
    let maintenance = AtlasMaintenance::new(runtime);
    let models = models.map(|selection| atlas_maintenance::DesktopModelSelection {
        profiles: selection.profiles,
        preferred: selection.preferred,
    });
    if default_only {
        let selection = models.as_ref().ok_or("Select a default search model.")?;
        if let Err(error) = maintenance.set_desktop_search_default(&offer, selection) {
            let message = error.to_string();
            return finish_desktop(
                if matches!(error, atlas_maintenance::DesktopRefreshError::Busy) {
                    emit_desktop_outcome(atlas_maintenance::DesktopReferenceOutcome::Busy);
                    Completion::Busy { message }
                } else {
                    Completion::Failed { message }
                },
            );
        }
        super::web::managed::notify_semantic_publication(runtime);
        return finish_desktop(Completion::Ready {});
    }
    #[cfg(debug_assertions)]
    if maintenance.holds_desktop_reference_fixture() {
        tracing::info!(target:"atlas_progress", phase="check_setup", "Checking reference data");
        loop {
            std::thread::park();
        }
    }
    let report =
        maintenance.refresh_desktop_reference(local, &offer, models.as_ref(), emit_desktop_outcome);
    if report.ready && !report.search_profiles.is_empty() {
        super::web::managed::notify_semantic_publication(runtime);
    }
    finish_desktop(desktop_completion(&report))
}

fn finish_desktop(outcome: Completion) -> Result<ExitCode, String> {
    let ready = matches!(outcome, Completion::Ready {});
    write_json_data(Request::new(outcome))?;
    Ok(if ready {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn desktop_completion(report: &atlas_maintenance::SetupReport) -> Completion {
    use atlas_maintenance::SetupCause;
    if report.ready {
        return Completion::Ready {};
    }
    let reasons = || report.checks.iter().chain(&report.actions);
    let Some(action) = [
        SetupActionStatus::Failed,
        SetupActionStatus::Blocked,
        SetupActionStatus::Planned,
    ]
    .into_iter()
    .find_map(|status| reasons().rev().find(|action| action.status == status)) else {
        return Completion::Unknown {};
    };
    let message = action
        .reason
        .clone()
        .unwrap_or_else(|| "Setup could not finish. Check the workspace and try again.".into());
    match action.cause {
        Some(SetupCause::Busy) => Completion::Busy { message },
        Some(SetupCause::SeedUnavailable) => Completion::SeedUnavailable { message },
        _ => Completion::Failed { message },
    }
}

#[cfg(feature = "web")]
fn emit_desktop_outcome(outcome: atlas_maintenance::DesktopReferenceOutcome) {
    use atlas_desktop_protocol::ReferenceRefreshOutcome;
    use atlas_maintenance::DesktopReferenceOutcome;
    let outcome = match outcome {
        DesktopReferenceOutcome::Ready {
            workspace_key,
            generation,
            updated,
            model_repaired,
        } => ReferenceRefreshOutcome::Ready {
            workspace_key,
            generation,
            updated,
            model_repaired,
        },
        DesktopReferenceOutcome::SeedUnavailable { retry_offer } => {
            ReferenceRefreshOutcome::SeedUnavailable { retry_offer }
        }
        DesktopReferenceOutcome::Busy => ReferenceRefreshOutcome::Busy,
    };
    let event = atlas_desktop_protocol::ReferenceRefreshResult {
        reference_refresh_version: atlas_desktop_protocol::REFERENCE_REFRESH_VERSION,
        outcome,
    };
    if let Ok(json) = serde_json::to_string(&event) {
        eprintln!("{json}");
    }
}

fn setup_runtime(options: SetupPathOptions) -> Result<AtlasRuntime, String> {
    AtlasRuntime::resolve(AtlasRuntimeOptions {
        default_search_profile: Some(atlas_domain::SearchProfileId::new("bge-base")),
        path_mode: crate::cli::runtime_path_mode(options.path_mode),
        overrides: AtlasPathOverrides {
            source_root: options.source,
            embedding_cache_root: options.embedding_cache_path,
            index_path: options.index,
        },
    })
    .map_err(|error| error.to_string())
}

fn run_setup_install(
    runtime: AtlasRuntime,
    options: SetupRunOptions,
    desktop_stage: Option<DesktopStage>,
    fixture: bool,
    json: bool,
    desktop: bool,
) -> Result<ExitCode, String> {
    let checks_embedding_coverage = options.checks_embedding_coverage();
    let maintenance = AtlasMaintenance::new(&runtime);
    let setup_options = SetupOptions {
        target: if options.no_embeddings {
            ReferenceTarget::Records
        } else {
            ReferenceTarget::Full
        },
        check: options.check,
        offline: options.offline,
        force_rebuild: options.force_rebuild,
        build_embeddings_locally: options.build_embeddings_locally,
        search_profiles: options.search_profiles,
        embedding_batch_size: options.embedding_batch_size.unwrap_or(32),
        locale: options.locale,
        desktop_workspace_check: std::env::var_os("ATLAS_DESKTOP_EXPECTED_WORKSPACE")
            .map(|_| crate::commands::desktop_workspace::verify_expected_workspace as _),
    };
    let report = if let Some(stage) = desktop_stage {
        let stage = match stage {
            DesktopStage::FirstRun if fixture => atlas_maintenance::DesktopSetupStage::Fixture,
            DesktopStage::FirstRun => atlas_maintenance::DesktopSetupStage::FirstRun,
            DesktopStage::Resume => atlas_maintenance::DesktopSetupStage::Resume,
        };
        maintenance.staged_desktop_setup(setup_options, stage, |publication| {
            #[cfg(feature = "web")]
            {
                let event = atlas_desktop_protocol::SetupPublication {
                    setup_event_version: atlas_desktop_protocol::SETUP_EVENT_VERSION,
                    workspace: publication.workspace,
                    workspace_key: publication.workspace_key,
                    generation: publication.generation,
                    semantic: publication.semantic,
                };
                if let Ok(json) = serde_json::to_string(&event) {
                    eprintln!("{json}");
                }
                // The packaged smoke test exercises the real first commit and
                // cancels through the product while the semantic stage is held.
                if fixture && !event.semantic {
                    loop {
                        std::thread::park();
                    }
                }
            }
            #[cfg(not(feature = "web"))]
            let _ = publication;
        })
    } else if checks_embedding_coverage {
        maintenance.audit_embedding_seed(setup_options, options.certify_embedding_coverage)?
    } else {
        maintenance.ensure_setup(setup_options)
    };
    #[cfg(feature = "web")]
    if desktop_stage.is_some() && report.ready {
        super::web::managed::notify_semantic_publication(&runtime);
    }
    if desktop {
        return finish_desktop(desktop_completion(&report));
    }
    if let Some(error) = report
        .checks
        .iter()
        .find(|check| check.cause == Some(atlas_maintenance::SetupCause::InvalidInput))
        && let Some(message) = &error.reason
    {
        return invalid_setup_input(json, message.clone());
    }
    finish_setup_report(&report, json, checks_embedding_coverage)
}

fn finish_setup_report(
    report: &atlas_maintenance::SetupReport,
    json: bool,
    audit_embedding_coverage: bool,
) -> Result<ExitCode, String> {
    tracing::info!(target:"atlas_progress",complete=true,"Setup finished");
    let exit_class = report.exit_code_class();

    if json {
        let mut data = setup_json_data(report);
        if audit_embedding_coverage {
            data.embedding_seed_pins = Some(atlas_maintenance::published_embedding_seed_pins()?);
        }
        write_json_data(data)?;
    } else {
        print_setup_report(report);
    }

    Ok(match exit_class {
        SetupExitClass::Success => ExitCode::SUCCESS,
        SetupExitClass::NotReady => ExitCode::from(1),
        SetupExitClass::RuntimeFailure => ExitCode::from(3),
    })
}

fn run_setup_clean(
    runtime: AtlasRuntime,
    options: args::SetupCleanOptions,
    json: bool,
) -> Result<ExitCode, String> {
    let source = options.all || options.source_checkout;
    let embedding_cache = options.all || options.embeddings;
    if !source && !embedding_cache {
        return invalid_setup_clean_input(
            json,
            "setup clean requires at least one of --embeddings, --source-checkout, or --all",
        );
    }
    if source && embedding_cache && !options.check && !options.yes {
        if json || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
            return invalid_setup_clean_input(
                json,
                "setup clean all-target cleanup requires --yes unless --check is used",
            );
        }
        if !confirm_setup_clean_all()? {
            return Ok(ExitCode::from(1));
        }
    }

    let report = AtlasMaintenance::new(&runtime).clean_setup(SetupCleanOptions {
        source,
        embedding_cache,
        check: options.check,
    });
    let exit_class = report.exit_code_class();
    if json {
        write_json_data(setup_clean_json_data(&report))?;
    } else {
        print_setup_clean_report(&report);
    }

    Ok(match exit_class {
        SetupExitClass::Success => ExitCode::SUCCESS,
        SetupExitClass::NotReady => ExitCode::from(1),
        SetupExitClass::RuntimeFailure => ExitCode::from(3),
    })
}

fn invalid_setup_clean_input(json: bool, message: &'static str) -> Result<ExitCode, String> {
    invalid_setup_input(json, message.to_string())
}

fn confirm_setup_clean_all() -> Result<bool, String> {
    inquire::Confirm::new("Remove Atlas source and embedding caches? Saved data will be preserved.")
        .with_default(false)
        .prompt()
        .map_err(|error| format!("setup clean cancelled: {error}"))
}

fn invalid_setup_input(json: bool, message: String) -> Result<ExitCode, String> {
    if json {
        write_json_error("invalid_input", message)?;
        Ok(ExitCode::from(2))
    } else {
        Err(message)
    }
}

#[derive(Debug, Serialize)]
struct SetupData {
    target: &'static str,
    ready: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    not_ready_reasons: Vec<SetupNotReadyReasonData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    embedding_coverage_gap: Option<atlas_maintenance::EmbeddingCoverageGap>,
    #[serde(skip_serializing_if = "Option::is_none")]
    embedding_seed_pins: Option<atlas_maintenance::EmbeddingSeedPins>,
    path_mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo_root: Option<String>,
    offline: bool,
    check: bool,
    force_rebuild: bool,
    checks: Vec<SetupActionData>,
    actions: Vec<SetupActionData>,
    readiness: SetupReadinessData,
    paths: SetupPathsData,
    search_profiles: Vec<SetupEmbeddingData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<SetupBuildData>,
}

#[derive(Debug, Serialize)]
struct SetupActionData {
    kind: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Debug, Serialize)]
struct SetupNotReadyReasonData {
    code: &'static str,
    message: String,
    action: &'static str,
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct SetupReadinessData {
    source: SetupReadinessItemData,
    embedding_model: SetupReadinessItemData,
    records: SetupReadinessItemData,
    semantic_search: SetupReadinessItemData,
}

#[derive(Debug, Serialize)]
struct SetupReadinessItemData {
    status: &'static str,
    required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Debug, Serialize)]
struct SetupPathsData {
    source: String,
    embedding_cache: String,
    index: String,
}

#[derive(Debug, Serialize)]
struct SetupEmbeddingData {
    profile_id: atlas_domain::SearchProfileId,
    stored: bool,
    model: String,
    model_path: String,
    cache_root: String,
    ready: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    missing_files: Vec<String>,
}

#[derive(Debug, Serialize)]
struct SetupBuildData {
    admission: atlas_index::SourceAdmissionSummary,
    profiles: Vec<atlas_maintenance::ProfileBuildReport>,
    source_fingerprint: String,
    record_count: usize,
    product_record_count: usize,
    semantic_unit_count: usize,
    reused_inputs: usize,
    inferred_inputs: usize,
    context_shortened_sections: usize,
    build_duration_ms: u128,
}

#[derive(Debug, Serialize)]
struct SetupCleanData {
    path_mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo_root: Option<String>,
    check: bool,
    targets: Vec<SetupCleanTargetData>,
}

#[derive(Debug, Serialize)]
struct SetupCleanTargetData {
    kind: &'static str,
    status: &'static str,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

fn print_setup_report(report: &atlas_maintenance::SetupReport) {
    println!("mode: {}", report.path_mode);
    if let Some(repo_root) = &report.repo_root {
        println!("repo root: {repo_root}");
    }
    println!("target: {}", report.target.as_str());
    println!(
        "source: {}",
        readiness_label(&report.readiness.source.status)
    );
    println!(
        "embedding model: {} {}",
        report
            .search_profiles
            .iter()
            .map(|p| p.profile_id.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        readiness_label(&report.readiness.embedding_model.status)
    );
    println!("index: {}", report.paths.index);
    println!(
        "records: {}",
        readiness_label(&report.readiness.records.status)
    );
    println!(
        "semantic search: {}",
        readiness_label(&report.readiness.semantic_search.status)
    );
    if !report.checks.is_empty() {
        println!();
        println!("checks:");
        for check in &report.checks {
            print_setup_step(check);
        }
    }
    if !report.actions.is_empty() {
        println!();
        println!("actions:");
        for action in &report.actions {
            print_setup_step(action);
        }
    }
    if !report.ready {
        println!();
        println!("not ready: run atlas setup without --check after resolving blocked actions");
    }
    if let Some(build) = &report.build {
        println!();
        println!("build:");
        println!(
            "  source files: {} discovered, {} admitted, {} partial, {} quarantined, {} excluded",
            build.admission.discovered_files,
            build.admission.admitted_records,
            build.admission.partial_records,
            build.admission.quarantined_files,
            build.admission.excluded_documents
        );
        println!(
            "  duration: {}",
            format_duration_ms(build.build_duration_ms)
        );
        println!(
            "  records: {} ({} available in Atlas, {} developer-only macros)",
            build.record_count,
            build.product_record_count,
            build
                .record_count
                .saturating_sub(build.product_record_count)
        );
        println!(
            "  semantic units={} reused inputs={} inferred inputs={} shortened contexts={}",
            build.semantic_unit_count,
            build.reused_inputs,
            build.inferred_inputs,
            build.context_shortened_sections
        );
    }
}

fn print_setup_clean_report(report: &atlas_maintenance::SetupCleanReport) {
    println!("mode: {}", report.path_mode);
    if let Some(repo_root) = &report.repo_root {
        println!("repo root: {repo_root}");
    }
    println!("check: {}", report.check);
    println!();
    println!("targets:");
    for target in &report.targets {
        let reason = target
            .reason
            .as_ref()
            .map(|reason| format!(": {reason}"))
            .unwrap_or_default();
        println!(
            "  {}: {} {}{}",
            clean_target_kind_label(&target.kind),
            clean_target_status_label(&target.status),
            target.path,
            reason
        );
    }
}

fn setup_json_data(report: &atlas_maintenance::SetupReport) -> SetupData {
    SetupData {
        target: report.target.as_str(),
        ready: report.ready,
        not_ready_reasons: setup_not_ready_reasons(report),
        embedding_coverage_gap: report.embedding_coverage_gap.clone(),
        embedding_seed_pins: None,
        path_mode: report.path_mode,
        repo_root: report.repo_root.clone(),
        offline: report.offline,
        check: report.check,
        force_rebuild: report.force_rebuild,
        checks: report.checks.iter().map(action_json).collect(),
        actions: report.actions.iter().map(action_json).collect(),
        readiness: readiness_json(&report.readiness),
        paths: SetupPathsData {
            source: report.paths.source.clone(),
            embedding_cache: report.paths.embedding_cache.clone(),
            index: report.paths.index.clone(),
        },
        search_profiles: report
            .search_profiles
            .iter()
            .map(|profile| SetupEmbeddingData {
                profile_id: profile.profile_id.clone(),
                stored: profile.stored,
                model: profile.model.clone(),
                model_path: profile.model_path.clone(),
                cache_root: profile.cache_root.clone(),
                ready: profile.ready,
                missing_files: profile.missing_files.clone(),
            })
            .collect(),
        build: report.build.as_ref().map(|build| SetupBuildData {
            admission: build.admission.clone(),
            profiles: build.profiles.clone(),
            source_fingerprint: build.source_fingerprint.clone(),
            record_count: build.record_count,
            product_record_count: build.product_record_count,
            semantic_unit_count: build.semantic_unit_count,
            reused_inputs: build.reused_inputs,
            inferred_inputs: build.inferred_inputs,
            context_shortened_sections: build.context_shortened_sections,
            build_duration_ms: build.build_duration_ms,
        }),
    }
}

fn setup_not_ready_reasons(
    report: &atlas_maintenance::SetupReport,
) -> Vec<SetupNotReadyReasonData> {
    if report.ready {
        return Vec::new();
    }
    report
        .checks
        .iter()
        .chain(report.actions.iter())
        .filter(|action| {
            matches!(
                action.status,
                SetupActionStatus::Planned | SetupActionStatus::Blocked | SetupActionStatus::Failed
            )
        })
        .map(|action| {
            let message = action.reason.clone().unwrap_or_else(|| {
                format!(
                    "{} is {}",
                    action_kind_label(&action.kind),
                    action_status_label(&action.status)
                )
            });
            SetupNotReadyReasonData {
                code: setup_not_ready_code(action),
                message,
                action: action_kind_label(&action.kind),
                status: action_status_label(&action.status),
            }
        })
        .collect()
}

fn setup_not_ready_code(action: &atlas_maintenance::SetupAction) -> &'static str {
    use atlas_maintenance::SetupCause;
    match action.cause {
        Some(SetupCause::SourceChanged) => "artifact_stale_source_signature",
        Some(SetupCause::SourceUnavailable) => "source_not_ready",
        Some(SetupCause::ModelUnavailable) => "embedding_model_not_ready",
        Some(SetupCause::SeedUnavailable) => "embedding_seed_unavailable",
        Some(SetupCause::Forced) => "force_rebuild_requested",
        Some(SetupCause::Offline) => "offline_blocked",
        None
        | Some(
            SetupCause::Busy
            | SetupCause::InvalidInput
            | SetupCause::NoPublication
            | SetupCause::PreparationChanged
            | SetupCause::LocaleChanged
            | SetupCause::ProfilesChanged
            | SetupCause::IndexUnavailable,
        ) => match action.status {
            SetupActionStatus::Planned => "action_planned",
            SetupActionStatus::Blocked => "action_blocked",
            SetupActionStatus::Failed => "action_failed",
            SetupActionStatus::Done | SetupActionStatus::Skipped => "not_ready",
        },
    }
}

fn print_setup_step(action: &atlas_maintenance::SetupAction) {
    let reason = action
        .reason
        .as_ref()
        .map(|reason| format!(": {reason}"))
        .unwrap_or_default();
    println!(
        "  {}: {}{}",
        action_kind_label(&action.kind),
        action_status_label(&action.status),
        reason
    );
}

fn setup_clean_json_data(report: &atlas_maintenance::SetupCleanReport) -> SetupCleanData {
    SetupCleanData {
        path_mode: report.path_mode,
        repo_root: report.repo_root.clone(),
        check: report.check,
        targets: report
            .targets
            .iter()
            .map(|target| SetupCleanTargetData {
                kind: clean_target_kind_label(&target.kind),
                status: clean_target_status_label(&target.status),
                path: target.path.clone(),
                reason: target.reason.clone(),
            })
            .collect(),
    }
}

fn action_json(action: &atlas_maintenance::SetupAction) -> SetupActionData {
    SetupActionData {
        kind: action_kind_label(&action.kind),
        status: action_status_label(&action.status),
        reason: action.reason.clone(),
    }
}

fn readiness_json(readiness: &atlas_maintenance::SetupReadiness) -> SetupReadinessData {
    SetupReadinessData {
        source: readiness_item_json(&readiness.source),
        embedding_model: readiness_item_json(&readiness.embedding_model),
        records: readiness_item_json(&readiness.records),
        semantic_search: readiness_item_json(&readiness.semantic_search),
    }
}

fn readiness_item_json(item: &atlas_maintenance::SetupReadinessItem) -> SetupReadinessItemData {
    SetupReadinessItemData {
        status: readiness_json_label(&item.status),
        required: item.required,
        reason: item.reason.clone(),
    }
}

fn action_kind_label(kind: &SetupActionKind) -> &'static str {
    match kind {
        SetupActionKind::FetchSource => "fetch_source",
        SetupActionKind::PrepareEmbeddingModel => "prepare_embedding_model",
        SetupActionKind::PrepareEmbeddingSeed => "prepare_embedding_seed",
        SetupActionKind::AnalyzeSource => "analyze_source",
        SetupActionKind::BuildIndex => "build_index",
        SetupActionKind::ValidateIndex => "validate_index",
    }
}

fn readiness_label(status: &SetupReadinessStatus) -> &'static str {
    match status {
        SetupReadinessStatus::Ready => "ready",
        SetupReadinessStatus::NotReady => "not ready",
        SetupReadinessStatus::Skipped => "skipped",
    }
}

fn readiness_json_label(status: &SetupReadinessStatus) -> &'static str {
    match status {
        SetupReadinessStatus::Ready => "ready",
        SetupReadinessStatus::NotReady => "not_ready",
        SetupReadinessStatus::Skipped => "skipped",
    }
}

fn action_status_label(status: &SetupActionStatus) -> &'static str {
    match status {
        SetupActionStatus::Planned => "planned",
        SetupActionStatus::Done => "done",
        SetupActionStatus::Skipped => "skipped",
        SetupActionStatus::Blocked => "blocked",
        SetupActionStatus::Failed => "failed",
    }
}

fn clean_target_kind_label(kind: &SetupCleanTargetKind) -> &'static str {
    match kind {
        SetupCleanTargetKind::Source => "source",
        SetupCleanTargetKind::EmbeddingCache => "embedding_cache",
    }
}

fn clean_target_status_label(status: &SetupCleanTargetStatus) -> &'static str {
    match status {
        SetupCleanTargetStatus::Planned => "planned",
        SetupCleanTargetStatus::Removed => "removed",
        SetupCleanTargetStatus::Skipped => "skipped",
        SetupCleanTargetStatus::Failed => "failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_maintenance::{SetupAction, SetupCause};

    #[test]
    fn setup_codes_ignore_action_prose() {
        let mut action = SetupAction {
            kind: SetupActionKind::BuildIndex,
            status: SetupActionStatus::Planned,
            reason: Some("source checkout is missing".into()),
            cause: Some(SetupCause::SourceChanged),
        };
        assert_eq!(
            setup_not_ready_code(&action),
            "artifact_stale_source_signature"
        );
        action.reason = None;
        assert_eq!(
            setup_not_ready_code(&action),
            "artifact_stale_source_signature"
        );
        action.cause = Some(SetupCause::PreparationChanged);
        assert_eq!(setup_not_ready_code(&action), "action_planned");
        action.kind = SetupActionKind::PrepareEmbeddingSeed;
        action.cause = Some(SetupCause::SeedUnavailable);
        action.status = SetupActionStatus::Failed;
        assert_eq!(setup_not_ready_code(&action), "embedding_seed_unavailable");
    }
}
