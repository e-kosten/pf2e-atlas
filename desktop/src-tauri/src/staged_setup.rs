//! Desktop setup jobs and the narrow product document attachment.
use crate::bootstrap_jobs::{Attempt, BootstrapJob, Update as BootstrapUpdate};
use crate::setup_jobs::{CancelBy, Cancellation, Identity, SetupJob};

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use atlas_desktop_protocol::{
    LauncherReady, ModelSelection, ReferenceRefreshOutcome, ReferenceRefreshResult,
    ReferenceStatus, SetupPublication, SetupStage,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow, ipc::CapabilityBuilder, webview::PageLoadEvent};
use url::Url;

use crate::{Desktop, display, lock, opening, process, refresh_product, run_on_main, verified_url};

#[derive(Default)]
pub struct StagedSetup {
    state: Mutex<SetupState>,
    documents: Mutex<HashMap<String, Document>>,
    menu_requests: std::sync::atomic::AtomicUsize,
    broadcast_pending: AtomicBool,
}

#[derive(Clone)]
struct Document {
    instance: String,
    origin: url::Origin,
    token: Option<String>,
    settings_request: Option<SettingsRequest>,
}

#[derive(Clone, Copy, Serialize)]
struct SettingsRequest {
    id: usize,
    destination: crate::settings::Destination,
}

#[derive(Clone, Default, Serialize)]
struct SetupState {
    job: usize,
    sequence: usize,
    status: Status,
    progress: Option<Value>,
    message: Option<String>,
    local_build: bool,
    can_resume: bool,
    reference_job: bool,
    model_job: bool,
    #[serde(skip)]
    model_retry: Option<(String, ModelSelection)>,
    #[serde(skip)]
    reference: Option<ReferenceStatus>,
    #[serde(skip)]
    reference_loading: bool,
    #[serde(skip)]
    reference_request: usize,
    #[serde(skip)]
    pending_refresh: Option<PendingRefresh>,
    #[serde(skip)]
    reference_retry_offer: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    #[default]
    Idle,
    Available,
    Running,
    Cancelling,
    Failed,
}

impl StagedSetup {
    fn queue_broadcast(&self, enqueue: impl FnOnce() -> Result<(), String>) {
        if !self.broadcast_pending.swap(true, Ordering::AcqRel) && enqueue().is_err() {
            self.broadcast_pending.store(false, Ordering::Release);
        }
    }

    fn begin_broadcast(&self) {
        // Requests arriving while we read and deliver the snapshot need a trailing broadcast.
        self.broadcast_pending.store(false, Ordering::Release);
    }

    pub fn offer_resume(&self) {
        let mut state = lock(&self.state);
        if state.status == Status::Idle {
            state.status = Status::Available;
            state.can_resume = true;
            state.sequence += 1;
        }
    }

    pub fn attach_window(
        &self,
        app: &AppHandle,
        label: &str,
        url: &Url,
        instance: &str,
    ) -> Result<(), String> {
        let origin = url.origin();
        if lock(&self.documents)
            .get(label)
            .is_some_and(|doc| doc.instance == instance && doc.origin == origin)
        {
            return Ok(());
        }
        let permission = CapabilityBuilder::new(format!("atlas-setup-{label}-{instance}"))
            .local(false)
            .remote(format!("{}/*", origin.ascii_serialization()))
            .webview(label)
            .permission("allow-desktop-appearance")
            .permission("allow-desktop-settings-open");
        let settings_window = label == crate::settings::WINDOW;
        let permission = if settings_window || cfg!(windows) {
            permission
                .permission("allow-desktop-setup-action")
                .permission("allow-desktop-update-action")
                .permission("allow-desktop-check-for-updates")
                .permission("allow-desktop-channel-action")
                .permission("allow-desktop-settings-ack")
        } else {
            permission
        };
        let permission = if settings_window {
            permission.permission("allow-desktop-settings-pane")
        } else {
            let permission = permission
                .permission("allow-desktop-tab-link")
                .permission("allow-desktop-copy-link")
                .permission("allow-desktop-copy-availability");
            #[cfg(target_os = "macos")]
            let permission = permission
                .permission("allow-desktop-native-tab-title")
                .permission("allow-desktop-history");
            #[cfg(windows)]
            let permission = permission
                .permission("allow-desktop-tabs-state")
                .permission("allow-desktop-tabs-ack")
                .permission("allow-desktop-tabs-close")
                .permission("allow-desktop-tabs-new-window")
                .permission("allow-desktop-tabs-exit-status");
            permission
        };
        app.add_capability(permission).map_err(display)?;
        lock(&self.documents).insert(
            label.into(),
            Document {
                instance: instance.into(),
                origin,
                token: None,
                settings_request: None,
            },
        );
        Ok(())
    }

    pub fn detach_window(&self, label: &str) {
        lock(&self.documents).remove(label);
    }

    pub fn clear_documents(&self) {
        lock(&self.documents).clear();
        let mut state = lock(&self.state);
        state.reference = None;
        state.reference_loading = false;
        state.reference_request += 1;
        state.sequence += 1;
    }

    pub fn attached_to(&self, label: &str, instance: &str) -> bool {
        lock(&self.documents)
            .get(label)
            .is_some_and(|document| document.instance == instance)
    }

    pub fn authorize_document(&self, window: &WebviewWindow, instance: &str, token: &str) -> bool {
        let origin = window.url().ok().map(|url| url.origin());
        lock(&self.documents)
            .get(window.label())
            .is_some_and(|doc| {
                doc.instance == instance
                    && doc.token.as_deref() == Some(token)
                    && origin.as_ref() == Some(&doc.origin)
            })
    }

    pub(crate) fn has_attached_document(&self) -> bool {
        lock(&self.documents)
            .values()
            .any(|document| document.token.is_some())
    }

    pub fn has_document(&self, label: &str, instance: &str) -> bool {
        lock(&self.documents)
            .get(label)
            .is_some_and(|document| document.instance == instance && document.token.is_some())
    }

    pub fn request_settings(
        &self,
        window: &WebviewWindow,
        instance: &str,
        destination: crate::settings::Destination,
    ) -> Result<(), String> {
        // Store the intent even if the physical WebView is still mounting. Its
        // next authenticated document snapshot will deliver the latest request.
        let mut documents = lock(&self.documents);
        let doc = documents
            .get_mut(window.label())
            .filter(|doc| doc.instance == instance)
            .ok_or("The Settings destination is no longer available.")?;
        doc.settings_request = Some(SettingsRequest {
            id: self.menu_requests.fetch_add(1, Ordering::Relaxed) + 1,
            destination,
        });
        drop(documents);
        broadcast(window.app_handle());
        Ok(())
    }

    pub fn ack_settings(&self, label: &str, token: &str, id: usize) {
        let mut documents = lock(&self.documents);
        if let Some(doc) = documents.get_mut(label)
            && doc.token.as_deref() == Some(token)
            && doc.settings_request.is_some_and(|request| request.id == id)
        {
            doc.settings_request = None;
        }
    }
}

fn deliver(
    window: &WebviewWindow,
    document: &Document,
    token: &str,
    state: &SetupState,
    updates: &crate::updates::BroadcastUpdates,
) {
    let reference = state.reference.as_ref().map(|reference| {
        serde_json::json!({
            "revision": reference.revision,
            "target": reference.target,
            "targetVersion": reference.target_version,
            "managed": reference.managed,
            "available": reference.offer.is_some(),
            "modelsAvailable": reference.model_offer.is_some(),
            "canChangeModels": reference.can_change_models,
            "models": reference.models,
            "preferred": reference.preferred,
        })
    });
    let detail = serde_json::json!({
        "token": token, "setup": state, "reference": reference, "update": updates.update,
        "channel": updates.channel,
        "referenceLoading": state.reference_loading, "settingsRequest": document.settings_request,
        "settingsWindow": window.label() == crate::settings::WINDOW,
        "nativeTabTitles": cfg!(target_os = "macos") && window.label() != crate::settings::WINDOW,
        "historyNavigation": (window.label() != crate::settings::WINDOW)
            .then_some(if cfg!(windows) { "windows" } else { "macos" }),
    });
    // Check the current document again inside the queued WebView callback.
    let origin = serde_json::json!(document.origin.ascii_serialization());
    let script = format!(
        "if (window === window.top && location.origin === {origin}) {{ const detail = {detail}; const previous = window.__ATLAS_DESKTOP_SETUP__; if (!previous || previous.token !== detail.token || previous.setup.sequence <= detail.setup.sequence) {{ window.__ATLAS_DESKTOP_SETUP__ = detail; window.dispatchEvent(new Event('atlas-desktop-setup')); }} }}"
    );
    let _ = window.eval(script);
}

pub(crate) fn broadcast(app: &AppHandle) {
    app.state::<Desktop>().staged_setup.queue_broadcast(|| {
        run_on_main(app, |app| {
            app.state::<Desktop>().staged_setup.begin_broadcast();
            broadcast_to_documents(app);
        })
    });
}

fn broadcast_to_documents(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    let snapshot = lock(&desktop.staged_setup.state).clone();
    let documents = lock(&desktop.staged_setup.documents).clone();
    let updates = std::cell::LazyCell::new(|| crate::updates::broadcast_updates(app));
    for (label, document) in documents {
        if let Some(token) = &document.token
            && let Some(window) = app.get_webview_window(&label)
            && window
                .url()
                .is_ok_and(|url| url.origin() == document.origin)
        {
            deliver(&window, &document, token, &snapshot, &updates);
        }
    }
}

pub fn page_load(window: WebviewWindow, payload: tauri::webview::PageLoadPayload<'_>) {
    if payload.event() == PageLoadEvent::Finished {
        crate::zoom::apply(&window);
        #[cfg(target_os = "macos")]
        crate::find_macos::document_loaded(&window);
    }
    let desktop = window.state::<Desktop>();
    let instance = lock(&desktop.launcher)
        .as_ref()
        .map(|launcher| launcher.ready.instance.clone());
    let mut documents = lock(&desktop.staged_setup.documents);
    if payload.event() == PageLoadEvent::Started {
        let document = documents.get_mut(window.label());
        #[cfg(target_os = "macos")]
        let workspace = window.label() != crate::settings::WINDOW
            && document.as_ref().is_some_and(|doc| {
                instance.as_deref() == Some(&doc.instance) && payload.url().origin() == doc.origin
            });
        if let Some(doc) = document {
            doc.token = None;
        }
        drop(documents);
        #[cfg(target_os = "macos")]
        crate::mac_history::document_committed(&window, workspace);
        return;
    }
    let Some(doc) = documents.get_mut(window.label()) else {
        return;
    };
    if instance.as_deref() != Some(&doc.instance) || payload.url().origin() != doc.origin {
        return;
    }
    let mut token = [0; 32];
    if getrandom::fill(&mut token).is_err() {
        return;
    }
    doc.token = Some(token.iter().map(|byte| format!("{byte:02x}")).collect());
    drop(documents);
    load_reference(window.app_handle(), false);
    let reason = if window.label() == crate::settings::WINDOW {
        crate::updates::SelectionRefresh::Check
    } else {
        crate::updates::SelectionRefresh::Attach
    };
    crate::updates::refresh_selection(window.app_handle(), reason);
    broadcast(window.app_handle());
}

fn current_launcher(app: &AppHandle) -> Option<LauncherReady> {
    lock(&app.state::<Desktop>().launcher)
        .as_ref()
        .map(|launcher| launcher.ready.clone())
}

fn load_reference(app: &AppHandle, force: bool) {
    let desktop = app.state::<Desktop>();
    let (launcher, request) = {
        let current = lock(&desktop.launcher);
        let Some(launcher) = current.as_ref().map(|launcher| launcher.ready.clone()) else {
            return;
        };
        let mut state = lock(&desktop.staged_setup.state);
        if !force && (state.reference_loading || state.reference.is_some()) {
            return;
        }
        state.reference_loading = true;
        state.reference_request += 1;
        state.sequence += 1;
        (launcher, state.reference_request)
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let status = process::reference_status(&app).ok();
        store_reference(&app, &launcher, request, status);
    });
}

#[derive(Clone)]
struct PendingRefresh {
    before: ReferenceStatus,
    models: Option<ModelSelection>,
}

fn installed_models(status: &ReferenceStatus) -> Vec<atlas_desktop_protocol::SearchProfileId> {
    let mut profiles: Vec<_> = status
        .models
        .iter()
        .filter(|model| model.installed)
        .map(|model| model.id.clone())
        .collect();
    profiles.sort();
    profiles
}

fn matches_selection(status: &ReferenceStatus, selection: &ModelSelection) -> bool {
    installed_models(status) == selection.profiles && status.preferred == selection.preferred
}

fn same_workspace(before: &ReferenceStatus, after: &ReferenceStatus) -> bool {
    before.workspace == after.workspace
        && before.generation.rsplit_once(':').map(|(key, _)| key)
            == after.generation.rsplit_once(':').map(|(key, _)| key)
}

fn store_reference(
    app: &AppHandle,
    launcher: &LauncherReady,
    request: usize,
    status: Option<ReferenceStatus>,
) {
    let desktop = app.state::<Desktop>();
    let current = lock(&desktop.launcher);
    if !current
        .as_ref()
        .is_some_and(|value| value.ready.instance == launcher.instance)
    {
        return;
    }
    let status = status.filter(|status| status.workspace == launcher.workspace);
    let changed = {
        let mut state = lock(&desktop.staged_setup.state);
        if state.reference_request != request {
            return;
        }
        let changed = status.as_ref().and_then(|status| {
            state.pending_refresh.take().map(|pending| {
                let before = &pending.before;
                if !same_workspace(before, status) {
                    state.message = None;
                    state.local_build = false;
                    state.reference_job = false;
                    false
                } else {
                    if pending
                        .models
                        .as_ref()
                        .is_some_and(|selection| matches_selection(status, selection))
                    {
                        state.message = Some("Atlas is using the selected search models.".into());
                        state.status = Status::Idle;
                        state.model_retry = None;
                        state.reference_retry_offer = None;
                    }
                    before.generation != status.generation
                }
            })
        });
        if changed == Some(true) {
            state.local_build = false;
        }
        if state.reference_job && !state.model_job {
            state.local_build = state.reference_retry_offer.as_ref().is_some_and(|offer| {
                status.as_ref().and_then(|status| status.offer.as_ref()) == Some(offer)
            });
            if !state.local_build
                && status.is_some()
                && state.reference_retry_offer.take().is_some()
            {
                state.message = Some(
                    "Reference setup changed. Check the current reference status and try again."
                        .into(),
                );
            }
        }
        if state.model_job && state.model_retry.is_some() && status.is_some() {
            state.local_build = status.as_ref().is_some_and(|current| {
                current.can_change_models
                    && state.reference_retry_offer.is_some()
                    && state
                        .model_retry
                        .as_ref()
                        .is_some_and(|(base, _)| current.model_offer.as_ref() == Some(base))
            });
        }
        state.reference = status;
        state.reference_loading = false;
        state.sequence += 1;
        changed
    };
    drop(current);
    broadcast(app);
    if let Some(changed) = changed {
        let instance = launcher.instance.clone();
        let _ = run_on_main(app, move |app| {
            if current_launcher(app).is_some_and(|launcher| launcher.instance == instance) {
                refresh_product(app, !changed);
            }
        });
    }
}

pub(crate) fn cancel(app: &AppHandle, request: CancelBy) -> bool {
    let desktop = app.state::<Desktop>();
    let job = match desktop.setup_jobs.cancel(request) {
        Cancellation::Rejected => return false,
        Cancellation::Accepted => return true,
        Cancellation::Staged(job) => job,
    };
    {
        let mut state = lock(&desktop.staged_setup.state);
        if state.job != job || state.status != Status::Running {
            return true;
        }
        state.status = Status::Cancelling;
        state.sequence += 1;
    }
    broadcast(app);
    true
}

enum Start {
    Bootstrap(Attempt),
    Resume {
        job: usize,
        local: bool,
    },
    Reference {
        job: usize,
        sequence: usize,
        action: SetupAction,
        selection: Option<ModelSelection>,
    },
}

struct AdmittedSetup {
    lease: SetupJob,
    job: Job,
    defer_launch: bool,
}

fn begin(
    app: &AppHandle,
    start: Start,
    stage: SetupStage,
    authorized: impl FnOnce() -> bool,
) -> Result<AdmittedSetup, String> {
    begin_setup(
        &app.state::<Desktop>(),
        start,
        stage,
        || Ok(crate::workspace_switch::load(app)?.pending.is_some()),
        authorized,
    )
}

fn begin_setup(
    desktop: &Desktop,
    start: Start,
    stage: SetupStage,
    preflight: impl FnOnce() -> Result<bool, String>,
    authorized: impl FnOnce() -> bool,
) -> Result<AdmittedSetup, String> {
    let _operation = desktop
        .operation
        .try_lock()
        .map_err(|_| "Atlas is already working.")?;
    let stale = || "Atlas setup state changed. Try again.".to_owned();
    if desktop.setup_jobs.active() || desktop.quitting.load(Ordering::Acquire) {
        return Err(stale());
    }
    let defer_launch = preflight()?;
    if !authorized() {
        return Err(stale());
    }
    let mut state = lock(&desktop.staged_setup.state);
    let bootstrap_attempt = match &start {
        Start::Bootstrap(attempt) => Some(*attempt),
        _ => None,
    };
    let reference = match start {
        Start::Bootstrap(_) => None,
        Start::Resume { job, local } => {
            if job != state.job
                || !matches!(state.status, Status::Available | Status::Failed)
                || !state.can_resume
                || (local && !state.local_build)
            {
                return Err(stale());
            }
            None
        }
        Start::Reference {
            job,
            sequence,
            action,
            selection,
        } => {
            if job != state.job
                || sequence != state.sequence
                || state.reference_loading
                || state.can_resume
            {
                return Err(stale());
            }
            let reference = state.reference.as_ref().ok_or_else(stale)?;
            let mut models = None;
            let pending = reference.revision.as_deref() != Some(&reference.target);
            let offer = match action {
                SetupAction::ApplyReference if pending => reference.offer.clone(),
                SetupAction::CheckReference if !pending => reference.offer.clone(),
                SetupAction::BuildLocally if state.local_build && state.reference_job => {
                    if state.model_job {
                        models = state
                            .model_retry
                            .clone()
                            .map(|(_, selection)| (selection, false));
                        state
                            .reference_retry_offer
                            .clone()
                            .filter(|_| models.is_some())
                    } else {
                        state
                            .reference_retry_offer
                            .clone()
                            .filter(|offer| Some(offer) == reference.offer.as_ref())
                    }
                }
                SetupAction::ApplyModels => {
                    let selection = selection.ok_or_else(stale)?;
                    let default_only = selection.profiles == installed_models(reference);
                    if !default_only && !reference.can_change_models {
                        return Err(
                            "Update reference data before changing installed search models.".into(),
                        );
                    }
                    models = Some((selection, default_only));
                    reference.model_offer.clone()
                }
                _ => None,
            }
            .ok_or_else(stale)?;
            Some(ReferenceJob {
                before: reference.clone(),
                offer,
                models,
            })
        }
    };
    let job = state.job + 1;
    let lease = desktop.setup_jobs.claim(Identity::Staged {
        job,
        bootstrap: bootstrap_attempt,
    })?;
    *state = SetupState {
        job,
        sequence: state.sequence + 1,
        status: Status::Running,
        reference_job: reference.is_some(),
        model_job: reference.as_ref().is_some_and(|job| job.models.is_some()),
        reference: state.reference.take(),
        reference_loading: state.reference_loading,
        reference_request: state.reference_request,
        pending_refresh: state.pending_refresh.take(),
        ..Default::default()
    };
    Ok(AdmittedSetup {
        lease,
        job: reference.map_or(Job::Staged(stage), |job| Job::Reference(Box::new(job))),
        defer_launch,
    })
}

pub fn from_bootstrap(
    app: AppHandle,
    job: BootstrapJob,
    stage: SetupStage,
    local: bool,
) -> Result<String, Value> {
    let setup = begin(&app, Start::Bootstrap(job.attempt()), stage, || {
        lock(&app.state::<Desktop>().bootstrap_jobs).owns_prepare(&job)
    })?;
    run(app, Some(job), setup, local)?;
    Ok("Your workspace is ready.".into())
}

struct ReferenceJob {
    before: ReferenceStatus,
    offer: String,
    models: Option<(ModelSelection, bool)>,
}

enum Job {
    Staged(SetupStage),
    Reference(Box<ReferenceJob>),
}

fn run(
    app: AppHandle,
    bootstrap: Option<BootstrapJob>,
    setup: AdmittedSetup,
    local: bool,
) -> Result<(), Value> {
    let AdmittedSetup {
        lease,
        job,
        defer_launch,
    } = setup;
    let token = lease.token();
    broadcast(&app);
    let (published, receipts) = mpsc::channel();
    let (completed, completion) = mpsc::channel();
    let opening_task = bootstrap
        .as_ref()
        .filter(|_| !defer_launch)
        .filter(|job| job.window.label() == opening::PRIMARY)
        .map(|job| {
            let app = app.clone();
            let job = job.clone();
            std::thread::spawn(move || {
                for receipt in receipts {
                    match open_committed(&app, &job, &receipt) {
                        Ok(true) => return Ok(true),
                        Ok(false) => continue, // A later receipt can overtake this commit.
                        Err(error) => {
                            eprintln!("Atlas could not open the published workspace: {error}");
                            opening::retry_before_navigation(&app, &job, &error);
                            return Err(error);
                        }
                    }
                }
                Ok(false)
            })
        });

    let progress_app = app.clone();
    let progress_window = bootstrap.clone();
    let mode = match &job {
        Job::Staged(stage) => process::SetupMode::Staged(*stage),
        Job::Reference(job) => match &job.models {
            Some((selection, default_only)) => {
                process::SetupMode::Models(&job.offer, selection, *default_only)
            }
            None => process::SetupMode::Reference(&job.offer),
        },
    };
    let result = process::setup(
        &app,
        mode,
        local,
        move |event| {
            let desktop = progress_app.state::<Desktop>();
            if !desktop.setup_jobs.running(token) {
                return;
            }
            if event["phase"] == "saved_writes_paused" {
                let _ = run_on_main(&progress_app, |app| refresh_product(app, true));
            }
            {
                let mut state = lock(&desktop.staged_setup.state);
                if state.status == Status::Running {
                    state.progress = Some(event.clone());
                    state.sequence += 1;
                }
            }
            if let Some(job) = &progress_window {
                job.update(BootstrapUpdate::Progress(event));
            }
            broadcast(&progress_app);
        },
        move |event| match event {
            process::SetupEvent::Published(receipt) => {
                let _ = published.send(receipt);
            }
            process::SetupEvent::ReferenceFinished(receipt) => {
                let _ = completed.send(receipt);
            }
        },
        |pipe| lease.attach(pipe),
    );
    let desktop = app.state::<Desktop>();
    let cancelled = lease.finish_child();
    if let Job::Reference(reference) = job {
        finish_reference(
            &app,
            *reference,
            &result,
            completion.try_recv().ok(),
            cancelled,
        );
        return result;
    }
    let opening_result = opening_task
        .map(|thread| {
            thread
                .join()
                .map_err(|_| "Atlas could not open the workspace.".to_owned())?
        })
        .transpose();
    let probe = process::probe(&app).ok();
    let can_resume = probe
        .as_ref()
        .is_some_and(|probe| probe.stage == Some(SetupStage::Resume));
    let semantic_ready =
        probe.is_some_and(|probe| probe.status == atlas_desktop_protocol::WorkspaceStatus::Ready);
    {
        let mut state = lock(&desktop.staged_setup.state);
        state.sequence += 1;
        state.progress = None;
        state.status = match &result {
            Ok(()) => Status::Idle,
            Err(_) if semantic_ready => Status::Idle,
            Err(_) if can_resume && cancelled => Status::Available,
            Err(_) if cancelled => Status::Idle,
            Err(_) => Status::Failed,
        };
        state.can_resume = can_resume;
        state.local_build = result
            .as_ref()
            .is_err_and(|error| error["code"] == "embedding_seed_unavailable");
        state.message = result
            .as_ref()
            .err()
            .filter(|_| !semantic_ready)
            .and_then(|error| {
                error["message"]
                    .as_str()
                    .or_else(|| error.as_str())
                    .map(str::to_owned)
            });
    }
    broadcast(&app);
    load_reference(&app, true);
    let _ = run_on_main(&app, |app| refresh_product(app, true));
    if defer_launch
        && result.is_ok()
        && let Some(bootstrap) = bootstrap.as_ref()
    {
        let _operation = lock(&desktop.operation);
        crate::launch_ready(&app, bootstrap)?;
    }
    if opening_result.map_err(Value::from)? == Some(false) && result.is_ok() {
        return Err(Value::from(
            "Atlas could not verify the published workspace. Try opening Atlas again.",
        ));
    }
    result
}

fn finish_reference(
    app: &AppHandle,
    job: ReferenceJob,
    result: &Result<(), Value>,
    receipt: Option<ReferenceRefreshResult>,
    cancelled: bool,
) {
    let ReferenceJob { before, models, .. } = job;
    let current_status = process::reference_status(app).ok();
    let models_committed = models.as_ref().is_some_and(|(selection, _)| {
        current_status.as_ref().is_some_and(|current| {
            same_workspace(&before, current) && matches_selection(current, selection)
        })
    });
    let desktop = app.state::<Desktop>();
    let (launcher, request) = {
        let current = lock(&desktop.launcher);
        let launcher = current.as_ref().map(|launcher| launcher.ready.clone());
        let mut state = lock(&desktop.staged_setup.state);
        let cancelled = cancelled
            || result
                .as_ref()
                .err()
                .and_then(Value::as_str)
                .is_some_and(|message| message.starts_with("Setup was interrupted."));
        let outcome = receipt.map(|receipt| receipt.outcome).filter(|outcome| {
            if let ReferenceRefreshOutcome::Ready {
                generation,
                updated,
                ..
            } = outcome
            {
                generation.rsplit_once(':').map(|(key, _)| key)
                    == before.generation.rsplit_once(':').map(|(key, _)| key)
                    && *updated == (generation != &before.generation)
            } else {
                !cancelled
            }
        });
        let failure_message = result.as_ref().err().and_then(|value| value.as_str());
        let message = match &outcome {
            _ if models_committed => "Atlas is using the selected search models.",
            None if models.is_some() && !cancelled => failure_message.unwrap_or(
                "Atlas could not confirm the model change. Check the current settings and try again.",
            ),
            Some(ReferenceRefreshOutcome::Ready { updated: true, .. }) => "Reference data updated.",
            Some(ReferenceRefreshOutcome::Ready {
                model_repaired: true,
                ..
            }) => "Search model repaired. Reference data is current.",
            Some(ReferenceRefreshOutcome::Ready { .. }) => "Reference data is already up to date.",
            None if cancelled => "Setup was cancelled.",
            Some(ReferenceRefreshOutcome::SeedUnavailable { .. }) => {
                "Precomputed embeddings are unavailable. Retry or build embeddings locally."
            }
            Some(ReferenceRefreshOutcome::Busy) => {
                "Another Atlas session is using this workspace. Try again in a moment."
            }
            None if result.is_ok() => {
                "Atlas could not confirm the result. Check the current reference status."
            }
            None => {
                "Reference setup could not finish. Check the current reference status and try again."
            }
        };
        state.status = if models_committed
            || matches!(outcome, Some(ReferenceRefreshOutcome::Ready { .. }))
            || cancelled
        {
            Status::Idle
        } else {
            Status::Failed
        };
        state.progress = None;
        state.message = Some(message.into());
        state.local_build = false;
        state.model_retry = if matches!(
            &outcome,
            Some(ReferenceRefreshOutcome::SeedUnavailable { .. })
        ) {
            before
                .model_offer
                .clone()
                .zip(models.as_ref().map(|(selection, _)| selection.clone()))
        } else {
            None
        };
        state.reference_retry_offer = match outcome {
            Some(ReferenceRefreshOutcome::SeedUnavailable { retry_offer }) => Some(retry_offer),
            _ => None,
        };
        state.reference = None;
        state.reference_loading = launcher.is_some();
        state.reference_request += 1;
        state.pending_refresh = Some(PendingRefresh {
            before,
            models: models.map(|(selection, _)| selection),
        });
        state.sequence += 1;
        (launcher, state.reference_request)
    };
    broadcast(app);
    if let Some(launcher) = launcher {
        store_reference(app, &launcher, request, current_status);
    }
}

fn open_committed(
    app: &AppHandle,
    job: &BootstrapJob,
    receipt: &SetupPublication,
) -> Result<bool, String> {
    let desktop = app.state::<Desktop>();
    let _operation = lock(&desktop.operation);
    let probe = process::probe(app)?;
    if receipt.workspace != probe.workspace || desktop.quitting.load(Ordering::Acquire) {
        return Ok(false);
    }
    crate::start_launcher(app)?;
    let launcher = lock(&desktop.launcher)
        .as_ref()
        .ok_or("The Atlas service stopped.")?
        .ready
        .clone();
    let url = verified_url(&launcher.endpoint)?
        .join("/api/readiness")
        .map_err(display)?;
    let ready: Value = crate::local_http()
        .get(url.as_str())
        .header("x-atlas-api-contract", &launcher.api_contract)
        .call()
        .map_err(display)?
        .body_mut()
        .read_json()
        .map_err(display)?;
    #[cfg(all(debug_assertions, target_os = "macos"))]
    let ready = if crate::smoke::forces_preflight_retry() {
        serde_json::json!({ "status": "blocked" })
    } else {
        ready
    };
    let generation = ready["artifact_generation"]
        .as_str()
        .filter(|_| ready["status"] == "ready")
        .ok_or("The local service readiness check failed.")?;
    if generation != receipt.generation {
        return Ok(false);
    }
    if !lock(&desktop.launcher)
        .as_ref()
        .is_some_and(|current| current.ready.instance == launcher.instance)
    {
        return Err("The Atlas service stopped.".into());
    }
    opening::open(app, job)?;
    Ok(true)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupAction {
    Cancel,
    Resume,
    BuildLocally,
    ApplyReference,
    CheckReference,
    ReadReferenceStatus,
    ApplyModels,
    ReadTerminal,
    EnableTerminal,
    SwitchTerminal,
    ChooseTerminalFolder,
}

#[cfg(target_os = "macos")]
use crate::terminal;
#[cfg(target_os = "macos")]
type TerminalStatus = terminal::Status;
#[cfg(windows)]
#[derive(Serialize)]
pub struct TerminalStatus {
    command: String,
}

#[tauri::command]
pub async fn desktop_setup_action(
    window: WebviewWindow,
    token: String,
    job: usize,
    action: SetupAction,
    sequence: Option<usize>,
    model_selection: Option<ModelSelection>,
) -> Result<Option<TerminalStatus>, String> {
    if matches!(
        action,
        SetupAction::ReadTerminal
            | SetupAction::EnableTerminal
            | SetupAction::SwitchTerminal
            | SetupAction::ChooseTerminalFolder
    ) {
        #[cfg(target_os = "macos")]
        return tauri::async_runtime::spawn_blocking(move || {
            terminal_action(window, token, action)
        })
        .await
        .map_err(display)?;
        #[cfg(windows)]
        {
            let (_, instance) = crate::current_product(window.app_handle())?;
            if !matches!(action, SetupAction::ReadTerminal)
                || !window
                    .state::<Desktop>()
                    .staged_setup
                    .authorize_document(&window, &instance, &token)
            {
                return Err("Open Terminal access again in Settings.".into());
            }
            return Ok(Some(TerminalStatus {
                command: crate::window_host::powershell_command()?,
            }));
        }
    }
    let app = window.app_handle().clone();
    let desktop = app.state::<Desktop>();
    let instance = lock(&desktop.launcher)
        .as_ref()
        .map(|launcher| launcher.ready.instance.clone())
        .ok_or("The Atlas service stopped.")?;
    if !desktop
        .staged_setup
        .authorize_document(&window, &instance, &token)
    {
        return Err("This setup action belongs to an earlier Atlas view.".into());
    }
    if matches!(action, SetupAction::Cancel) {
        return cancel(&app, CancelBy::Staged(job))
            .then_some(None)
            .ok_or_else(|| "This setup action belongs to an earlier job.".into());
    }
    if matches!(action, SetupAction::ReadReferenceStatus) {
        load_reference(&app, true);
        broadcast(&app);
        return Ok(None);
    }
    let local = matches!(action, SetupAction::BuildLocally);
    let reference = matches!(
        action,
        SetupAction::ApplyReference | SetupAction::CheckReference | SetupAction::ApplyModels
    ) || (local && lock(&desktop.staged_setup.state).reference_job);
    let start = if reference {
        Start::Reference {
            job,
            sequence: sequence.ok_or("Reference setup state changed.")?,
            action,
            selection: model_selection,
        }
    } else {
        Start::Resume { job, local }
    };
    let admission_app = app.clone();
    let setup = tauri::async_runtime::spawn_blocking(move || {
        begin(&admission_app, start, SetupStage::Resume, || {
            let desktop = admission_app.state::<Desktop>();
            let current = lock(&desktop.launcher)
                .as_ref()
                .map(|launcher| launcher.ready.instance.clone());
            current.as_deref() == Some(&instance)
                && desktop
                    .staged_setup
                    .authorize_document(&window, &instance, &token)
        })
    })
    .await
    .map_err(display)??;
    tauri::async_runtime::spawn_blocking(move || {
        let _ = run(app, None, setup, local);
    });
    Ok(None)
}

#[cfg(target_os = "macos")]
fn terminal_action(
    window: WebviewWindow,
    token: String,
    action: SetupAction,
) -> Result<Option<TerminalStatus>, String> {
    let desktop = window.state::<Desktop>();
    let _operation = (!matches!(action, SetupAction::ReadTerminal))
        .then(|| desktop.terminal_operation.try_lock())
        .transpose()
        .map_err(|_| "A terminal command action is already in progress.")?;
    let authorize = || {
        let origin = window.url().map_err(display)?.origin();
        let launcher = lock(&desktop.launcher);
        let documents = lock(&desktop.staged_setup.documents);
        if !documents.get(window.label()).is_some_and(|doc| {
            launcher
                .as_ref()
                .is_some_and(|launcher| doc.instance == launcher.ready.instance)
                && doc.token.as_deref() == Some(token.as_str())
                && doc.origin == origin
        }) {
            return Err("This terminal action belongs to an earlier Atlas view.".to_owned());
        }
        Ok((launcher, documents))
    };
    drop(authorize()?);
    let bundled = terminal::Bundled::inspect()?;
    if matches!(action, SetupAction::ChooseTerminalFolder) {
        let Some(path) = terminal::choose_folder(window.app_handle())? else {
            return Ok(None);
        };
        let _authorization = authorize()?;
        return terminal::link_folder(&process::home()?, &path, &bundled).map(Some);
    }
    let destination = terminal::Destination::inspect(&process::home()?, &bundled)?;
    match action {
        SetupAction::ReadTerminal => {
            let _authorization = authorize()?;
            Ok(Some(destination.status))
        }
        SetupAction::SwitchTerminal if destination.status.state == terminal::State::Replaceable => {
            drop(authorize()?);
            if !terminal::confirm(window.app_handle(), &destination.status)? {
                return Ok(None);
            }
            let _authorization = authorize()?;
            destination.commit(&bundled, true).map(Some)
        }
        SetupAction::SwitchTerminal if destination.status.state != terminal::State::Linked => {
            Err("The terminal command changed. Review it and try again.".into())
        }
        SetupAction::EnableTerminal | SetupAction::SwitchTerminal => {
            let _authorization = authorize()?;
            destination.commit(&bundled, false).map(Some)
        }
        _ => unreachable!(),
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn owns_attachment(window: &WebviewWindow, instance: &str, token: &str) -> bool {
    let desktop = window.state::<Desktop>();
    lock(&desktop.staged_setup.documents)
        .get(window.label())
        .is_some_and(|doc| doc.instance == instance && doc.token.as_deref() == Some(token))
}

pub(crate) fn owns_document(window: &WebviewWindow, instance: &str, token: &str) -> bool {
    let desktop = window.state::<Desktop>();
    let origin = window.url().ok().map(|url| url.origin());
    lock(&desktop.staged_setup.documents)
        .get(window.label())
        .is_some_and(|doc| {
            doc.instance == instance
                && doc.token.as_deref() == Some(token)
                && origin.as_ref() == Some(&doc.origin)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_workspace_preflight_leaves_the_same_job_available_to_retry() {
        let desktop = Desktop::default();
        let start = || {
            Start::Bootstrap(Attempt {
                generation: 1,
                id: 2,
            })
        };
        let before = lock(&desktop.staged_setup.state).job;
        let result = begin_setup(
            &desktop,
            start(),
            SetupStage::FirstRun,
            || Err("selection unavailable".into()),
            || true,
        );
        assert_eq!(result.err().as_deref(), Some("selection unavailable"));
        assert!(!desktop.setup_jobs.active());
        assert_eq!(lock(&desktop.staged_setup.state).job, before);
        assert!(desktop.operation.try_lock().is_ok());

        let admitted = begin_setup(
            &desktop,
            start(),
            SetupStage::FirstRun,
            || Ok(true),
            || true,
        )
        .unwrap();
        assert!(admitted.defer_launch);
        assert!(desktop.setup_jobs.active());
    }

    #[test]
    fn progress_bursts_share_a_snapshot_and_changes_during_delivery_get_another() {
        let setup = StagedSetup::default();
        let queued = std::cell::Cell::new(0);
        let enqueue = || {
            queued.set(queued.get() + 1);
            Ok(())
        };
        setup.queue_broadcast(|| Err("event loop unavailable".into()));
        for _ in 0..101 {
            setup.queue_broadcast(enqueue);
        }
        assert_eq!(queued.get(), 1);
        setup.begin_broadcast();
        setup.queue_broadcast(enqueue);
        setup.queue_broadcast(enqueue);
        assert_eq!(queued.get(), 2);
    }

    #[test]
    fn settings_ack_applies_only_to_the_current_request_and_document() {
        let setup = StagedSetup::default();
        for label in ["first", "second"] {
            lock(&setup.documents).insert(
                label.into(),
                Document {
                    instance: "current".into(),
                    origin: Url::parse("http://127.0.0.1:4210").unwrap().origin(),
                    token: Some(format!("token-{label}")),
                    settings_request: Some(SettingsRequest {
                        id: 2,
                        destination: crate::settings::Destination::Terminal,
                    }),
                },
            );
        }
        let pending = |label: &str| lock(&setup.documents)[label].settings_request.is_some();
        setup.ack_settings("first", "token-first", 1);
        setup.ack_settings("first", "old-document", 2);
        assert!(pending("first"));
        setup.ack_settings("first", "token-first", 2);
        assert!(!pending("first"));
        assert!(pending("second"));
    }
}
