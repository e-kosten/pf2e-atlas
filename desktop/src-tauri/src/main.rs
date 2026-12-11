#![deny(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod appearance;
mod bootstrap_jobs;
#[cfg(target_os = "macos")]
mod find_macos;
mod history;
#[cfg(target_os = "macos")]
mod mac_history;
#[cfg(target_os = "macos")]
mod mac_opening_cover;
mod opening;
mod process;
mod product_document;
mod settings;
mod setup_jobs;
#[cfg(all(debug_assertions, target_os = "macos"))]
mod smoke;
mod staged_setup;
#[cfg(debug_assertions)]
mod startup_trace;
mod tab_links;
#[cfg(target_os = "macos")]
mod terminal;
mod updates;
#[cfg_attr(target_os = "macos", path = "native_tabs.rs")]
#[cfg_attr(windows, path = "windows_host.rs")]
mod window_host;
#[cfg(windows)]
mod windows_tabs;
mod workspace_switch;
mod zoom;

use std::{
    collections::{HashSet, VecDeque},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use atlas_desktop_protocol::{EntityLink, WorkspaceProbe, WorkspaceStatus};
use bootstrap_jobs::{
    Action as BootstrapAction, BootstrapJob, BootstrapJobs, Update as BootstrapUpdate,
};
mod copy_link;
use process::Launcher;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    menu::{MenuBuilder, MenuItem, SubmenuBuilder},
};
#[cfg(windows)]
use tauri_plugin_deep_link::DeepLinkExt;
use url::Url;

#[derive(Default)]
struct Desktop {
    workspace_route: workspace_switch::Route,
    appearance: Mutex<appearance::Appearance>,
    bootstrap_jobs: Mutex<BootstrapJobs>,
    presented_bootstrap: Mutex<HashSet<String>>,
    bootstrap_terminal: AtomicBool,
    copy_menu: copy_link::CopyMenu,
    #[cfg(windows)]
    windows_tabs: windows_tabs::WindowsTabs,
    operation: Mutex<()>,
    updates: updates::Updates,
    staged_setup: staged_setup::StagedSetup,
    product_documents: product_document::ProductDocuments,
    launcher: Mutex<Option<Launcher>>,
    setup_jobs: setup_jobs::SetupJobs,
    links: Mutex<VecDeque<String>>,
    focus_order: Mutex<Vec<String>>,
    context_link: Mutex<Option<tab_links::Link>>,
    draining_links: AtomicBool,
    zoom: zoom::Zoom,
    window_id: AtomicUsize,
    quitting: AtomicBool,
    recovery: AtomicBool,
    #[cfg(windows)]
    creating_setup_window: AtomicBool,
    #[cfg(windows)]
    creating_product_window: AtomicBool,
    #[cfg(windows)]
    pending_settings_window: Mutex<Option<(String, settings::Destination)>>,
    primary: Mutex<opening::PrimaryWindow>,
    #[cfg(target_os = "macos")]
    terminal_operation: Mutex<()>,
}

#[derive(Serialize)]
struct Inspection {
    generation: u64,
    probe: WorkspaceProbe,
    running: bool,
    recovery: bool,
    opening_error: Option<String>,
    selection_error: Option<String>,
    terminal_requested: bool,
    workspace_recovery: Option<workspace_switch::RecoveryInfo>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn guard(window: &WebviewWindow) -> Result<(), String> {
    if !matches!(window.label(), "bootstrap" | opening::PRIMARY)
        || !window.url().is_ok_and(|url| bundled_origin(&url))
    {
        return Err("This action is available in the Atlas setup window.".into());
    }
    Ok(())
}

fn bundled_origin(url: &Url) -> bool {
    #[cfg(windows)]
    let expected = ("http", "tauri.localhost");
    #[cfg(target_os = "macos")]
    let expected = ("tauri", "localhost");
    (url.scheme(), url.host_str()) == (expected.0, Some(expected.1))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

fn focus_new_window() -> bool {
    // Wry can activate AppKit when it creates a focused webview, even when
    // its native window starts hidden.
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if smoke::is_background() {
        return false;
    }
    true
}

fn show_bootstrap(app: &AppHandle) -> tauri::Result<()> {
    let label = setup_window_label(app);
    if let Some(window) = app.get_webview_window(label) {
        if !lock(&app.state::<Desktop>().presented_bootstrap).contains(label) {
            return Ok(());
        }
        #[cfg(windows)]
        if window.is_minimized()? {
            window.unminimize()?;
        }
        present_bootstrap(&window)?;
        if window.url().is_ok_and(|url| bundled_origin(&url)) {
            let _ = window.emit("atlas-inspect", ());
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
        let desktop = app.state::<Desktop>();
        // Another launch or deep link may arrive while WebView2 is still
        // creating the first hidden window. Keep one owner for that build.
        if !desktop.creating_setup_window.swap(true, Ordering::AcqRel) {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let result = build_bootstrap(&app, label);
                app.state::<Desktop>()
                    .creating_setup_window
                    .store(false, Ordering::Release);
                if let Err(error) = result {
                    window_host::report("Atlas Setup couldn’t open", &error.to_string());
                    if label == opening::PRIMARY && app.webview_windows().is_empty() {
                        app.exit(1);
                    }
                }
            });
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    build_bootstrap(app, label)
}

fn build_bootstrap(app: &AppHandle, label: &str) -> tauri::Result<()> {
    let window = if label == opening::PRIMARY {
        opening::build(app)?
    } else {
        WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
            .title("Atlas Setup")
            .visible(false)
            .focused(focus_new_window())
            .background_color(appearance::canvas(window_host::system_dark()))
            .inner_size(600.0, 520.0)
            .min_inner_size(420.0, 420.0)
            .on_navigation(bundled_origin)
            .on_page_load(bootstrap_page_load())
            .build()?
    };
    #[cfg(target_os = "macos")]
    if let Err(error) = window_host::configure(&window, false) {
        eprintln!("Could not configure Atlas setup window: {error}");
    }
    zoom::apply(&window);
    Ok(())
}

fn bootstrap_page_load()
-> impl Fn(WebviewWindow, tauri::webview::PageLoadPayload<'_>) + Send + Sync + 'static {
    move |window, payload| {
        if payload.event() == tauri::webview::PageLoadEvent::Started {
            let desktop = window.state::<Desktop>();
            let bundled = bundled_origin(payload.url());
            let mut jobs = lock(&desktop.bootstrap_jobs);
            jobs.commit(window.label(), bundled);
            if bundled && window.label() == opening::PRIMARY {
                opening::bundled_document_replaced(&desktop);
            }
        }
        let display = payload.event() == tauri::webview::PageLoadEvent::Finished
            && bundled_origin(payload.url())
            && lock(&window.state::<Desktop>().presented_bootstrap)
                .insert(window.label().to_owned());
        opening::page_load(window.clone(), payload);
        // Wait for the bundled document and styles instead of displaying WebKit's
        // provisional page under the native window.
        if display && let Err(error) = present_bootstrap(&window) {
            eprintln!("Could not present the Atlas opening view: {error}");
        }
    }
}

fn present_bootstrap(window: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if smoke::is_background() {
        return window_host::present_in_background(window)
            .map_err(|error| tauri::Error::Io(std::io::Error::other(error)));
    }
    window.show().and_then(|()| window.set_focus())
}

fn setup_window_label(app: &AppHandle) -> &'static str {
    if lock(&app.state::<Desktop>().primary).is_product() {
        "bootstrap"
    } else {
        opening::PRIMARY
    }
}

fn run_on_main(
    app: &AppHandle,
    action: impl FnOnce(&AppHandle) + Send + 'static,
) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || action(&handle))
        .map_err(display)
}

fn show_error(app: &AppHandle, error: String) {
    let label = setup_window_label(app);
    #[cfg(windows)]
    if !lock(&app.state::<Desktop>().presented_bootstrap).contains(label) {
        window_host::report("PF2e Atlas", &error);
        return;
    }
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.emit("atlas-error", error);
    }
}

#[tauri::command]
async fn recover_workspace(
    window: WebviewWindow,
    app: AppHandle,
    generation: u64,
    action: workspace_switch::RecoveryAction,
) -> Result<(), String> {
    guard(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let desktop = app.state::<Desktop>();
        let _operation = desktop
            .operation
            .try_lock()
            .map_err(|_| "Atlas is already working.")?;
        guard(&window)?;
        if lock(&desktop.bootstrap_jobs).generation(window.label()) != Some(generation) {
            return Err(
                "Open Atlas again to review the current workspace recovery choices.".into(),
            );
        }
        if lock(&desktop.launcher).is_some()
            || desktop.setup_jobs.active()
            || (desktop.workspace_route.index().is_ok()
                && workspace_switch::recovery_info(&app).is_none())
        {
            return Err("This workspace does not require selection recovery.".into());
        }
        workspace_switch::recover(&app, action)
    })
    .await
    .map_err(display)?
}

#[tauri::command]
async fn inspect(window: WebviewWindow, app: AppHandle) -> Result<Inspection, String> {
    let access = guard(&window);
    #[cfg(debug_assertions)]
    startup_trace::received(&window, "inspect", &access);
    access?;
    let label = window.label().to_owned();
    let initial = label == opening::PRIMARY;
    let generation = lock(&app.state::<Desktop>().bootstrap_jobs)
        .generation(&label)
        .ok_or("The Atlas startup document has not loaded yet.")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(all(debug_assertions, target_os = "macos"))]
        if initial && smoke::selector_mode() {
            // Keep the opening document observable after the delayed loader appears.
            std::thread::sleep(std::time::Duration::from_millis(1_200));
        }
        let desktop = app.state::<Desktop>();
        let selection_error = desktop.workspace_route.index().err();
        let probe = match &selection_error {
            Some(message) => WorkspaceProbe {
                version: atlas_desktop_protocol::VERSION,
                workspace: Default::default(),
                status: WorkspaceStatus::RecoveryRequired,
                message: message.clone(),
                stage: None,
            },
            None => process::probe(&app)?,
        };
        if lock(&desktop.bootstrap_jobs).generation(&label) != Some(generation) {
            return Err("This inspection belongs to an earlier Atlas page.".into());
        }
        Ok(Inspection {
            generation,
            probe,
            running: lock(&desktop.launcher).is_some(),
            recovery: desktop.recovery.load(Ordering::Acquire),
            selection_error,
            terminal_requested: desktop.bootstrap_terminal.swap(false, Ordering::AcqRel),
            workspace_recovery: workspace_switch::recovery_info(&app),
            opening_error: if initial {
                lock(&desktop.primary).error().map(str::to_owned)
            } else {
                None
            },
        })
    })
    .await
    .map_err(display)
    .and_then(|result| result);
    #[cfg(debug_assertions)]
    startup_trace::record(
        "native-command-finished",
        serde_json::json!({ "command": "inspect", "result": result.as_ref().ok().map(|value| &value.probe.status), "error": result.as_ref().err() }),
    );
    result
}

#[tauri::command]
fn launch(window: WebviewWindow, generation: u64, operation: u64) -> Result<(), String> {
    admit_bootstrap(window, generation, operation, BootstrapAction::Launch)
}

#[tauri::command]
fn prepare(
    window: WebviewWindow,
    generation: u64,
    operation: u64,
    build_embeddings_locally: Option<bool>,
) -> Result<(), String> {
    admit_bootstrap(
        window,
        generation,
        operation,
        BootstrapAction::Prepare {
            local: build_embeddings_locally.unwrap_or_default(),
        },
    )
}

fn admit_bootstrap(
    window: WebviewWindow,
    generation: u64,
    id: u64,
    action: BootstrapAction,
) -> Result<(), String> {
    #[cfg(debug_assertions)]
    let command = match action {
        BootstrapAction::Launch => "launch",
        _ => "prepare",
    };
    let access = guard(&window);
    #[cfg(debug_assertions)]
    startup_trace::received(&window, command, &access);
    access?;
    let accepted = lock(&window.state::<Desktop>().bootstrap_jobs).admit(
        window.label(),
        generation,
        id,
        action,
    )?;
    #[cfg(debug_assertions)]
    startup_trace::record(
        "native-command-accepted",
        serde_json::json!({ "command": command, "operation": id, "new": accepted }),
    );
    if accepted {
        let job = BootstrapJob {
            window,
            generation,
            id,
        };
        tauri::async_runtime::spawn_blocking(move || {
            let app = job.window.app_handle();
            if !lock(&app.state::<Desktop>().bootstrap_jobs).owns(&job) {
                return;
            }
            let result = match action {
                BootstrapAction::Launch => launch_bootstrap(&job)
                    .map(|()| None)
                    .map_err(serde_json::Value::from),
                BootstrapAction::Prepare { local } => prepare_bootstrap(app, &job, local).map(Some),
            };
            job.finish(match result {
                Ok(message) => BootstrapUpdate::Completed(message),
                Err(error) => BootstrapUpdate::Failed(error),
            });
        });
    }
    Ok(())
}

fn launch_bootstrap(job: &BootstrapJob) -> Result<(), String> {
    let app = job.window.app_handle();
    let desktop = app.state::<Desktop>();
    let _operation = desktop
        .operation
        .try_lock()
        .map_err(|_| "Atlas is already working.")?;
    launch_ready(app, job)
}

fn start_launcher(app: &AppHandle) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    if lock(&desktop.launcher).is_none() {
        let probe = process::probe(app)?;
        if !matches!(
            probe.status,
            WorkspaceStatus::Ready | WorkspaceStatus::Browsable
        ) {
            return Err(probe.message);
        }
        let pending = workspace_switch::reserve_pending_launch(app, &probe.workspace)?;
        let handle = app.clone();
        let launcher = process::start(app, move |pid| on_launcher_exit(&handle, pid))?;
        if launcher.ready.workspace != probe.workspace
            || verified_url(&launcher.ready.endpoint).is_err()
        {
            return Err("The local service is using a different workspace or address.".into());
        }
        let mut current = lock(&desktop.launcher);
        if desktop.quitting.load(Ordering::Acquire) || launcher.has_stopped() {
            return Err("The Atlas launcher closed while opening the workspace.".into());
        }
        let just_switched = pending.is_some();
        if let Some(pending) = pending
            && let Err(error) = pending.finish(app)
        {
            drop(current);
            let _ = launcher.release();
            return Err(error);
        }
        *current = Some(launcher);
        drop(current);
        if just_switched {
            updates::refresh(app);
        } else {
            updates::refresh_selection(app, updates::SelectionRefresh::Changed);
        }
        if probe.stage == Some(atlas_desktop_protocol::SetupStage::Resume) {
            desktop.staged_setup.offer_resume();
        }
    }
    desktop.recovery.store(false, Ordering::Release);
    Ok(())
}

fn launch_ready(app: &AppHandle, job: &BootstrapJob) -> Result<(), String> {
    start_launcher(app)?;
    if job.window.label() == opening::PRIMARY {
        return opening::open(app, job);
    }
    run_on_main(app, show_pending_or_default)
}

fn verified_url(endpoint: &str) -> Result<Url, String> {
    let url = Url::parse(endpoint).map_err(display)?;
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port().is_none()
        || url.path() != "/"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Atlas returned an invalid local service address.".into());
    }
    Ok(url)
}

fn on_launcher_exit(app: &AppHandle, pid: u32) {
    let desktop = app.state::<Desktop>();
    let mut launcher = lock(&desktop.launcher);
    if launcher.as_ref().is_none_or(|launcher| launcher.pid != pid) {
        return;
    }
    launcher.take();
    desktop.product_documents.clear();
    desktop.staged_setup.reset_reference();
    desktop.recovery.store(true, Ordering::Release);
    drop(launcher);
    updates::clear_selection(app);
    if !desktop.quitting.load(Ordering::Acquire) {
        let _ = run_on_main(app, |app| {
            #[cfg(target_os = "macos")]
            if let Some(settings) = app.get_webview_window(settings::WINDOW) {
                let _ = settings.destroy();
            }
            copy_link::refresh(app);
            let _ = show_bootstrap(app);
        });
    }
}

fn prepare_bootstrap(
    app: &AppHandle,
    job: &BootstrapJob,
    local: bool,
) -> Result<String, serde_json::Value> {
    let staged = process::probe(app)?.stage;
    if let Some(stage) = staged {
        return staged_setup::from_bootstrap(app.clone(), job.clone(), stage, local);
    }
    let desktop = app.state::<Desktop>();
    let _operation = desktop
        .operation
        .try_lock()
        .map_err(|_| "Atlas is already working.")?;
    if desktop.setup_jobs.active() {
        return Err("Atlas setup is already running.".into());
    }
    let probe = process::probe(app)?;
    let upgrade = probe.status == WorkspaceStatus::UpgradeRequired;
    let running = lock(&desktop.launcher).is_some();
    if upgrade {
        let launcher = lock(&desktop.launcher).take();
        updates::clear_selection(app);
        if let Some(launcher) = launcher {
            launcher.release()?;
        }
        process::wait_for_upgrade(app)?;
    }
    if !lock(&desktop.bootstrap_jobs).owns_prepare(job) {
        return Err("This setup belongs to an earlier Atlas view.".into());
    }
    let setup = desktop
        .setup_jobs
        .claim(setup_jobs::Identity::Ordinary(job.attempt()))?;
    let token = setup.token();
    let progress_job = job.clone();
    let result = process::setup(
        app,
        if upgrade {
            process::SetupMode::UpgradeWorkspace
        } else {
            process::SetupMode::Ordinary
        },
        !upgrade && local,
        move |event| {
            if progress_job
                .window
                .state::<Desktop>()
                .setup_jobs
                .running(token)
            {
                progress_job.update(BootstrapUpdate::Progress(event));
            }
        },
        |_| {},
        |pipe| setup.attach(pipe),
    );
    setup.finish_child();
    result?;
    if upgrade
        && !matches!(
            process::probe(app)?.status,
            WorkspaceStatus::Ready | WorkspaceStatus::Browsable
        )
    {
        return Ok("Workspace format upgraded.".into());
    }
    if upgrade || !running {
        launch_ready(app, job)?;
        return Ok("Your workspace is ready.".into());
    }
    run_on_main(app, |app| refresh_product(app, false))?;
    Ok("Reference data is up to date.".into())
}

#[tauri::command]
fn cancel_setup(
    window: WebviewWindow,
    app: AppHandle,
    generation: u64,
    operation: u64,
) -> Result<(), String> {
    guard(&window)?;
    let desktop = app.state::<Desktop>();
    let job = BootstrapJob {
        window,
        generation,
        id: operation,
    };
    if !lock(&desktop.bootstrap_jobs).owns_prepare(&job) {
        return Err("This cancellation belongs to an earlier Atlas setup.".into());
    }
    staged_setup::cancel(&app, setup_jobs::CancelBy::Bootstrap(job.attempt()))
        .then_some(())
        .ok_or_else(|| "This cancellation belongs to an earlier Atlas setup.".into())
}

fn refresh_product(app: &AppHandle, semantic_only: bool) {
    let desktop = app.state::<Desktop>();
    let service = lock(&desktop.launcher).as_ref().and_then(|launcher| {
        let ready = &launcher.ready;
        Some((
            verified_url(&ready.endpoint).ok()?.origin(),
            ready.instance.clone(),
        ))
    });
    let Some((origin, instance)) = service else {
        return;
    };
    for window in app.webview_windows().into_values() {
        if desktop
            .product_documents
            .has_document(window.label(), &instance)
            && window.url().is_ok_and(|url| url.origin() == origin)
        {
            let detail = if semantic_only { "'semantic'" } else { "null" };
            let _ = window.eval(format!(
                "window.dispatchEvent(new CustomEvent('atlas-reference-updated', {{ detail: {detail} }}))"
            ));
        }
    }
}

fn show_pending_or_default(app: &AppHandle) {
    let pending = !lock(&app.state::<Desktop>().links).is_empty();
    let result = if !pending {
        current_product(app).and_then(|(base, instance)| {
            if let Some(window) = recent_product_views(app, &base, &instance).first() {
                window_host::select(window)
            } else {
                open_missing_product(app, "/search")
            }
        })
    } else {
        drain_links(app)
    };
    if let Err(error) = result {
        report_link_error(app, &error);
    } else {
        hide_bootstrap_after_delivery(app);
    }
}

fn hide_bootstrap_after_delivery(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    #[cfg(windows)]
    if desktop.creating_product_window.load(Ordering::Acquire) {
        return;
    }
    if !desktop.recovery.load(Ordering::Acquire)
        && lock(&desktop.links).is_empty()
        && let Some(window) = app.get_webview_window("bootstrap")
    {
        #[cfg(windows)]
        if !current_product(app).is_ok_and(|(_, instance)| {
            app.webview_windows().into_values().any(|view| {
                desktop
                    .product_documents
                    .attached_to(view.label(), &instance)
                    && view.is_visible().unwrap_or(false)
            })
        }) {
            return;
        }
        let _ = window.hide();
    }
}

// WebView2 controller creation requires the Windows message loop to keep
// pumping messages. Reconnect and deep-link callbacks can run on that loop.
fn open_missing_product(app: &AppHandle, route: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        open_product(app, route, None).map(|_| ())
    }
    #[cfg(windows)]
    {
        let (_, instance) = current_product(app)?;
        if app
            .state::<Desktop>()
            .creating_product_window
            .swap(true, Ordering::AcqRel)
        {
            return Ok(());
        }
        let app = app.clone();
        let route = route.to_owned();
        tauri::async_runtime::spawn_blocking(move || {
            let result = current_product(&app).and_then(|(_, current)| {
                if current == instance
                    && !app.webview_windows().keys().any(|label| {
                        app.state::<Desktop>()
                            .product_documents
                            .attached_to(label, &current)
                    })
                {
                    open_product_on_worker(&app, &route, &instance)?;
                }
                Ok(())
            });
            let _ = run_on_main(&app, move |app| {
                app.state::<Desktop>()
                    .creating_product_window
                    .store(false, Ordering::Release);
                let Ok((_, current)) = current_product(app) else {
                    return;
                };
                if current != instance {
                    show_pending_or_default(app);
                } else if let Err(error) = result {
                    if window_host::offer_retry("Could not open an Atlas window", &error) {
                        show_pending_or_default(app);
                    }
                } else if let Err(error) = drain_links(app) {
                    report_link_error(app, &error);
                } else {
                    hide_bootstrap_after_delivery(app);
                }
            });
        });
        Ok(())
    }
}

fn current_product(app: &AppHandle) -> Result<(Url, String), String> {
    running_product(app)?.ok_or_else(|| "Start the Atlas workspace first.".into())
}

fn running_product(app: &AppHandle) -> Result<Option<(Url, String)>, String> {
    let desktop = app.state::<Desktop>();
    let launcher = lock(&desktop.launcher);
    let Some(launcher) = launcher.as_ref() else {
        return Ok(None);
    };
    let ready = &launcher.ready;
    Ok(Some((
        verified_url(&ready.endpoint)?,
        ready.instance.clone(),
    )))
}

fn product_view(window: &WebviewWindow, base: &Url, instance: &str) -> bool {
    let desktop = window.state::<Desktop>();
    window.label() != settings::WINDOW
        && (window.label() != opening::PRIMARY || lock(&desktop.primary).is_product())
        && desktop
            .product_documents
            .attached_to(window.label(), instance)
        && window.url().is_ok_and(|url| url.origin() == base.origin())
}

fn remember_product_focus(app: &AppHandle, label: &str) {
    if let Ok((base, instance)) = current_product(app)
        && app
            .get_webview_window(label)
            .is_some_and(|window| product_view(&window, &base, &instance))
    {
        let desktop = app.state::<Desktop>();
        let mut order = lock(&desktop.focus_order);
        order.retain(|previous| previous != label);
        order.insert(0, label.into());
    }
}

fn recent_product_views(app: &AppHandle, base: &Url, instance: &str) -> Vec<WebviewWindow> {
    let desktop = app.state::<Desktop>();
    let order = lock(&desktop.focus_order).clone();
    let mut windows = app
        .webview_windows()
        .into_values()
        .filter(|window| product_view(window, base, instance))
        .collect::<Vec<_>>();
    windows.sort_by_key(|window| {
        (
            !window.is_focused().unwrap_or(false),
            order
                .iter()
                .position(|label| label == window.label())
                .unwrap_or(usize::MAX),
            window.label().to_owned(),
        )
    });
    windows
}

#[cfg(target_os = "macos")]
fn open_product(
    app: &AppHandle,
    route: &str,
    tab: Option<(&WebviewWindow, bool)>,
) -> Result<WebviewWindow, String> {
    let (base, instance) = current_product(app)?;
    build_product(app, route, tab, base, &instance)
}

#[cfg(windows)]
pub(crate) fn open_product_on_worker(
    app: &AppHandle,
    route: &str,
    expected_instance: &str,
) -> Result<WebviewWindow, String> {
    let desktop = app.state::<Desktop>();
    let _opening = desktop.windows_tabs.reserve_opening()?;
    let (base, instance) = current_product(app)?;
    if instance != expected_instance {
        return Err("The Atlas service changed while opening the window.".into());
    }
    build_product(app, route, None, base, &instance)
}

fn build_product(
    app: &AppHandle,
    route: &str,
    tab: Option<(&WebviewWindow, bool)>,
    base: Url,
    instance: &str,
) -> Result<WebviewWindow, String> {
    let desktop = app.state::<Desktop>();
    let url = base.join(route).map_err(display)?;
    let origin = base.origin();
    #[cfg(target_os = "macos")]
    let opening_origin = origin.clone();
    if url.origin() != origin {
        return Err("The destination is outside the current Atlas workspace.".into());
    }
    let id = desktop.window_id.fetch_add(1, Ordering::Relaxed);
    let label = format!("atlas-{id}");
    let (width, height) = if let Some((source, _)) = tab {
        let size = source.inner_size().map_err(display)?;
        let size = size.to_logical::<f64>(source.scale_factor().map_err(display)?);
        (size.width, size.height)
    } else {
        (1210.0, 830.0)
    };
    desktop
        .product_documents
        .attach_window(app, &label, &base, instance)?;
    let dark = appearance::product_dark(app);
    let window = opening::with_cover(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url)),
        dark,
        false,
    )
    .on_page_load(opening::page_load)
    .title("PF2e Atlas")
    .visible(false)
    .focused(focus_new_window())
    .inner_size(width, height)
    .min_inner_size(480.0, 440.0)
    .on_navigation(move |destination| {
        if destination.origin() == origin {
            return true;
        }
        open_external(destination);
        false
    })
    .on_new_window(move |destination, _| {
        if destination.origin() != base.origin() {
            open_external(&destination);
        }
        tauri::webview::NewWindowResponse::Deny
    })
    .build()
    .map_err(display)
    .inspect_err(|_| desktop.product_documents.detach_window(&label))?;
    zoom::apply(&window);
    #[cfg(windows)]
    let placement = current_product(app).and_then(|(_, current)| {
        if current == instance {
            window_host::select(&window)
        } else {
            Err("The Atlas service changed while opening the window.".into())
        }
    });
    #[cfg(target_os = "macos")]
    let placement = window_host::prepare_canvas(
        &window,
        dark,
        mac_opening_cover::Destination::Workspace(opening_origin),
    )
    .map_err(display)
    .and_then(|()| window_host::configure(&window, true))
    .and_then(|()| {
        if let Some((source, foreground)) = tab {
            window_host::attach(source, &window, foreground)
        } else {
            window_host::select(&window)
        }
    });
    if let Err(error) = placement {
        let _ = destroy_window(&window);
        desktop.product_documents.detach_window(&label);
        return Err(error);
    }
    Ok(window)
}

fn destroy_window(window: &WebviewWindow) -> tauri::Result<()> {
    // Tauri attaches the same native menu to every Windows window. Detach
    // it before DestroyWindow takes ownership and destroys the shared menu.
    #[cfg(windows)]
    let menu = window.remove_menu()?;
    let result = window.destroy();
    #[cfg(windows)]
    if result.is_err()
        && let Some(menu) = menu
    {
        let _ = window.set_menu(menu);
    }
    result
}

fn new_search(app: &AppHandle, as_tab: bool) -> Result<(), String> {
    if setup_window_label(app) == opening::PRIMARY || current_product(app).is_err() {
        return show_bootstrap(app).map_err(display);
    }
    #[cfg(target_os = "macos")]
    {
        let (base, instance) = current_product(app)?;
        let source = as_tab
            .then(|| recent_product_views(app, &base, &instance))
            .and_then(|views| views.into_iter().next());
        open_product(app, "/search", source.as_ref().map(|window| (window, true))).map(|_| ())
    }
    #[cfg(windows)]
    {
        debug_assert!(!as_tab);
        let (_, instance) = current_product(app)?;
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = open_product_on_worker(&app, "/search", &instance) {
                window_host::report("Could not open an Atlas window", &error);
            }
        });
        Ok(())
    }
}

fn open_external(destination: &Url) {
    if matches!(destination.scheme(), "https" | "http" | "mailto") {
        #[cfg(all(debug_assertions, target_os = "macos"))]
        if smoke::block_background_escape("Unexpected external URL", destination.as_str()) {
            return;
        }
        #[cfg(windows)]
        window_host::open_external(destination);
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/open")
            .arg(destination.as_str())
            .spawn();
    }
}

fn same_product_route(expected: &Url, current: &Url) -> bool {
    let selection = |url: &Url| {
        url.query_pairs()
            .find(|(key, _)| key == "at")
            .map(|(_, value)| value.into_owned())
    };
    expected.origin() == current.origin()
        && selection(expected) == selection(current)
        && (expected.path() == current.path()
            || EntityLink::from_path(expected.path()).is_some_and(|target| {
                EntityLink::from_path(current.path()).as_ref() == Some(&target)
            }))
}

fn receive_link(app: &AppHandle, link: &str) {
    let target = match EntityLink::parse(link) {
        Ok(key) => key,
        Err(error) => {
            let _ = show_bootstrap(app);
            show_error(app, error.into());
            return;
        }
    };
    let route = target.path();
    let desktop = app.state::<Desktop>();
    lock(&desktop.links).push_back(route);
    if setup_window_label(app) == opening::PRIMARY || current_product(app).is_err() {
        let _ = show_bootstrap(app);
    } else if let Err(error) = drain_links(app) {
        report_link_error(app, &error);
    }
}

fn drain_links(app: &AppHandle) -> Result<(), String> {
    let desktop = app.state::<Desktop>();
    if desktop.draining_links.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    let result = deliver_links(app, &desktop);
    desktop.draining_links.store(false, Ordering::Relaxed);
    result
}

#[cfg(target_os = "macos")]
fn deliver_links(app: &AppHandle, desktop: &Desktop) -> Result<(), String> {
    loop {
        let Some(route) = lock(&desktop.links).front().cloned() else {
            return Ok(());
        };
        let (base, instance) = current_product(app)?;
        let target = base.join(&route).map_err(display)?;
        let windows = recent_product_views(app, &base, &instance);
        if let Some(window) = windows.iter().find(|window| {
            window
                .url()
                .is_ok_and(|url| same_product_route(&target, &url))
        }) {
            window_host::select(window)?;
        } else {
            open_product(app, &route, windows.first().map(|window| (window, true)))?;
        }
        lock(&desktop.links).pop_front();
    }
}

#[cfg(windows)]
fn deliver_links(app: &AppHandle, desktop: &Desktop) -> Result<(), String> {
    let route = lock(&desktop.links).front().cloned();
    if let Some(route) = route {
        windows_tabs::deliver(app, &route)?;
    }
    Ok(())
}

fn report_link_error(app: &AppHandle, error: &str) {
    if window_host::offer_retry("Could not open Atlas link", error)
        && let Err(error) = drain_links(app)
    {
        window_host::report("Could not open Atlas link", &error);
    }
}

fn local_http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(3)))
        .build()
        .into()
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(target_os = "macos")]
#[tauri::command]
async fn enable_cli(window: WebviewWindow, directory: String) -> Result<String, String> {
    guard(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let desktop = window.state::<Desktop>();
        let _operation = desktop
            .terminal_operation
            .try_lock()
            .map_err(|_| "A terminal command action is already in progress.")?;
        let home = process::home()?.canonicalize().map_err(display)?;
        let path = directory.trim().strip_prefix("~/").map_or_else(
            || std::path::PathBuf::from(directory.trim()),
            |relative| home.join(relative),
        );
        let bundled = terminal::Bundled::inspect()?;
        guard(&window)?;
        terminal::link_folder(&home, &path, &bundled)
            .map(|status| status.path.display().to_string())
    })
    .await
    .map_err(display)?
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn focused_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.webview_windows()
        .into_values()
        .find(|window| window.is_focused().unwrap_or(false))
}

fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    #[cfg(target_os = "macos")]
    let settings = MenuItem::with_id(app, "setup", "Settings…", true, Some("CmdOrCtrl+,"))?;
    #[cfg(windows)]
    let settings = MenuItem::with_id(app, "setup", "Settings…\tCtrl+,", true, None::<&str>)?;
    #[cfg(target_os = "macos")]
    let window = MenuItem::with_id(app, "new", "New Window", true, Some("CmdOrCtrl+N"))?;
    // Keep the Windows menu hints while the focused tab shell handles the shortcuts.
    #[cfg(windows)]
    let window = MenuItem::with_id(app, "new", "New Window\tCtrl+N", true, None::<&str>)?;
    let terminal = MenuItem::with_id(
        app,
        "terminal-access",
        "Terminal and Agent Access…",
        true,
        None::<&str>,
    )?;
    let copy = MenuItem::with_id(app, "copy-link", "Copy Atlas Link", false, None::<&str>)?;
    #[cfg(windows)]
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let atlas = SubmenuBuilder::new(app, "PF2e Atlas")
        .item(&settings)
        .item(&terminal)
        .separator();
    #[cfg(windows)]
    let atlas = atlas.item(&exit);
    #[cfg(target_os = "macos")]
    let atlas = atlas.quit();
    let atlas = atlas.build()?;
    #[cfg(target_os = "macos")]
    let tab = MenuItem::with_id(app, "new-tab", "New Tab", true, Some("CmdOrCtrl+T"))?;
    #[cfg(windows)]
    let tab = MenuItem::with_id(app, "new-tab", "New Tab\tCtrl+T", true, None::<&str>)?;
    let file = SubmenuBuilder::new(app, "File").item(&window).item(&tab);
    #[cfg(windows)]
    let file = file.item(&MenuItem::with_id(
        app,
        "close-tab",
        "Close Tab\tCtrl+W",
        true,
        None::<&str>,
    )?);
    #[cfg(target_os = "macos")]
    let file = file.close_window();
    #[cfg(windows)]
    let file = file.item(&MenuItem::with_id(
        app,
        "close-window",
        "Close Window",
        true,
        None::<&str>,
    )?);
    let file = file.build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .separator()
        .item(&copy);
    #[cfg(target_os = "macos")]
    let edit = edit.separator().item(&MenuItem::with_id(
        app,
        "find",
        "Find…",
        true,
        Some("Cmd+F"),
    )?);
    let edit = edit.build()?;
    let zoom_in = MenuItem::with_id(app, "zoom-in", "Zoom In", true, Some("CmdOrCtrl+Equal"))?;
    #[cfg(target_os = "macos")]
    let zoom_plus = MenuItem::with_id(app, "zoom-plus", "Zoom In (+)", true, None::<&str>)?;
    let zoom_out = MenuItem::with_id(app, "zoom-out", "Zoom Out", true, Some("CmdOrCtrl+Minus"))?;
    let zoom_reset =
        MenuItem::with_id(app, "zoom-reset", "Actual Size", true, Some("CmdOrCtrl+0"))?;
    let view = SubmenuBuilder::new(app, "View").item(&zoom_in);
    #[cfg(target_os = "macos")]
    let view = view.item(&zoom_plus);
    #[cfg(target_os = "macos")]
    let back_shortcut = Some("Cmd+BracketLeft");
    #[cfg(target_os = "macos")]
    let forward_shortcut = Some("Cmd+BracketRight");
    #[cfg(windows)]
    let back_shortcut = None::<&str>;
    #[cfg(windows)]
    let forward_shortcut = None::<&str>;
    #[cfg(target_os = "macos")]
    let (back_label, forward_label) = ("Back", "Forward");
    #[cfg(windows)]
    let (back_label, forward_label) = ("Back\tAlt+Left", "Forward\tAlt+Right");
    let back = MenuItem::with_id(app, "history-back", back_label, true, back_shortcut)?;
    let forward = MenuItem::with_id(
        app,
        "history-forward",
        forward_label,
        true,
        forward_shortcut,
    )?;
    let view = view
        .items(&[&zoom_out, &zoom_reset])
        .separator()
        .items(&[&back, &forward])
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .build()?;
    MenuBuilder::new(app)
        .items(&[&atlas, &file, &edit, &view, &window])
        .build()
}

fn reopen(app: &AppHandle, has_visible_windows: bool) {
    let pending = !lock(&app.state::<Desktop>().links).is_empty();
    // A standalone Settings window cannot receive workspace navigation.
    if has_visible_windows
        && !pending
        && app.webview_windows().into_values().any(|window| {
            window.label() != settings::WINDOW && window.is_visible().unwrap_or(false)
        })
    {
        return;
    }
    if setup_window_label(app) != opening::PRIMARY
        && lock(&app.state::<Desktop>().launcher).is_some()
    {
        show_pending_or_default(app);
    } else {
        let _ = show_bootstrap(app);
    }
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(all(debug_assertions, target_os = "macos"))]
    let builder = match smoke::prepare_presentation() {
        Ok(true) => builder.activate_ignoring_other_apps(false),
        Ok(false) => builder,
        Err(error) => {
            eprintln!("Atlas native smoke could not start: {error}");
            std::process::exit(1);
        }
    };
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
        if args.len() == 1 {
            let _ = run_on_main(app, |app| reopen(app, false));
        }
    }));
    let result = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(Desktop::default())
        .invoke_handler(tauri::generate_handler![
            inspect,
            recover_workspace,
            launch,
            prepare,
            cancel_setup,
            #[cfg(target_os = "macos")]
            enable_cli,
            staged_setup::desktop_setup_action,
            settings::desktop_settings_open,
            settings::desktop_settings_ack,
            #[cfg(target_os = "macos")]
            settings::desktop_settings_pane,
            updates::desktop_update_action,
            updates::desktop_check_for_updates,
            updates::desktop_channel_action,
            #[cfg(debug_assertions)]
            startup_trace::desktop_startup_trace,
            tab_links::desktop_tab_link,
            #[cfg(target_os = "macos")]
            window_host::desktop_native_tab_title,
            #[cfg(target_os = "macos")]
            mac_history::desktop_history,
            #[cfg(windows)]
            windows_tabs::desktop_tabs_state,
            #[cfg(windows)]
            windows_tabs::desktop_tabs_ack,
            #[cfg(windows)]
            windows_tabs::desktop_tabs_close,
            #[cfg(windows)]
            windows_tabs::desktop_tabs_new_window,
            #[cfg(windows)]
            windows_tabs::desktop_tabs_exit_status,
            copy_link::desktop_copy_link,
            copy_link::desktop_copy_availability,
            appearance::desktop_appearance
        ])
        .menu(menu)
        .on_window_event(|window, event| {
            let app = window.app_handle();
            if matches!(event, tauri::WindowEvent::Focused(true)) {
                remember_product_focus(app, window.label());
            }
            if matches!(event, tauri::WindowEvent::Focused(_)) {
                copy_link::invalidate(app, window.label(), false);
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                copy_link::invalidate(app, window.label(), true);
                #[cfg(target_os = "macos")]
                find_macos::forget(window.label());
                #[cfg(target_os = "macos")]
                mac_history::forget(window.label());
                #[cfg(target_os = "macos")]
                mac_opening_cover::forget(window.label());
                #[cfg(windows)]
                let interrupted_delivery = windows_tabs::forget(app, window.label());
                let desktop = app.state::<Desktop>();
                desktop.product_documents.detach_window(window.label());
                lock(&desktop.presented_bootstrap).remove(window.label());
                lock(&desktop.bootstrap_jobs).commit(window.label(), false);
                if window.label() == opening::PRIMARY {
                    opening::bundled_document_replaced(&desktop);
                }
                lock(&desktop.focus_order).retain(|label| label != window.label());
                #[cfg(windows)]
                if app.webview_windows().iter().all(|(label, remaining)| {
                    label == window.label()
                        || (label == "bootstrap" && matches!(remaining.is_visible(), Ok(false)))
                }) {
                    app.exit(0);
                } else if interrupted_delivery && let Err(error) = drain_links(app) {
                    report_link_error(app, &error);
                }
            }
            #[cfg(windows)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && let Some(view) = app.get_webview_window(window.label())
            {
                windows_tabs::handle_close(&view, api);
            }
            #[cfg(target_os = "macos")]
            if window.label() == settings::WINDOW
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
                && window.is_focused().unwrap_or(false)
                && let Ok((base, instance)) = current_product(app)
                && let Some(workspace) = recent_product_views(app, &base, &instance)
                    .into_iter()
                    .find(|view| {
                        view.is_visible().unwrap_or(false) && !view.is_minimized().unwrap_or(false)
                    })
            {
                let _ = window_host::select(&workspace);
            }
            #[cfg(target_os = "macos")]
            let hide_on_close =
                window.label() == "bootstrap" || window.label() == setup_window_label(app);
            #[cfg(target_os = "macos")]
            if hide_on_close && let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .on_menu_event(|app, event| {
            #[cfg(windows)]
            if windows_tabs::window_handoff_active(app) {
                return;
            }
            let result = match event.id().as_ref() {
                "setup" => settings::open(app, None, settings::Destination::General),
                "terminal-access" => settings::open(app, None, settings::Destination::Terminal),
                #[cfg(windows)]
                "exit" => windows_tabs::exit(app),
                "new" => new_search(app, false),
                #[cfg(target_os = "macos")]
                "new-tab" => new_search(app, true),
                #[cfg(windows)]
                "new-tab" => windows_tabs::menu(
                    app,
                    windows_tabs::Command::Open {
                        href: "/search",
                        foreground: true,
                        delivery: None,
                    },
                ),
                #[cfg(windows)]
                "close-tab" => windows_tabs::menu(app, windows_tabs::Command::CloseTab),
                #[cfg(windows)]
                "close-window" => windows_tabs::menu(app, windows_tabs::Command::CloseWindow),
                action @ ("history-back" | "history-forward") => {
                    let direction = if action == "history-back" {
                        history::Direction::Back
                    } else {
                        history::Direction::Forward
                    };
                    #[cfg(target_os = "macos")]
                    mac_history::menu(app, direction);
                    #[cfg(windows)]
                    if let Err(error) = windows_tabs::history(app, direction) {
                        eprintln!("Could not navigate Atlas history: {error}");
                    }
                    Ok(())
                }
                tab_links::MENU_ID => tab_links::open_context_link(app),
                action @ ("zoom-in" | "zoom-plus" | "zoom-out" | "zoom-reset") => {
                    if let Err(error) = app.state::<Desktop>().zoom.change(app, action) {
                        window_host::report("Could not update Atlas zoom", &error);
                    }
                    Ok(())
                }
                #[cfg(target_os = "macos")]
                "find" => {
                    if let Some(window) = focused_window(app)
                        && let Err(error) = find_macos::show(&window)
                    {
                        window_host::report("Could not open Find", &error.to_string());
                    }
                    Ok(())
                }
                "copy-link" => copy_link::request(app),
                _ => Ok(()),
            };
            if let Err(error) = result {
                let _ = show_bootstrap(app);
                show_error(app, error);
            }
        })
        .setup(|app| {
            #[cfg(debug_assertions)]
            startup_trace::enable(app.handle())?;
            #[cfg(target_os = "macos")]
            {
                #[cfg(debug_assertions)]
                if smoke::is_background() {
                    window_host::enable_background_windows().map_err(std::io::Error::other)?;
                }
                window_host::disable_automatic_grouping().map_err(std::io::Error::other)?;
                window_host::configure_zoom_shortcut();
            }
            app.state::<Desktop>().zoom.load(app.handle());
            #[cfg(windows)]
            {
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    let urls = event.urls();
                    let _ = run_on_main(&handle, move |app| {
                        for link in urls {
                            receive_link(app, link.as_str());
                        }
                    });
                });
                if let Some(urls) = app.deep_link().get_current()? {
                    for link in urls {
                        receive_link(app.handle(), link.as_str());
                    }
                }
            }
            workspace_switch::initialize(app.handle(), updates::installed_build().as_ref());
            show_bootstrap(app.handle())?;
            updates::start(app.handle());
            #[cfg(all(debug_assertions, target_os = "macos"))]
            smoke::start(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!());
    #[cfg(all(debug_assertions, target_os = "macos"))]
    let result = result.map(|mut app| {
        if smoke::is_background() {
            // Tao requests activation before delivering Ready. Permit windows
            // from setup onward, after that activation request has passed.
            app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
        }
        app
    });
    match result {
        Ok(app) => app.run(|app, event| match event {
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls, .. } => {
                // Tauri has released the plugin store lock by this point.
                // Creating a webview inside the deep-link listener reenters that lock.
                for link in urls {
                    receive_link(app, link.as_str());
                }
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            tauri::RunEvent::Exit => {
                let desktop = app.state::<Desktop>();
                desktop.quitting.store(true, Ordering::Release);
                desktop.setup_jobs.shutdown();
                lock(&desktop.launcher).take();
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen {
                has_visible_windows,
                ..
            } => reopen(app, has_visible_windows),
            _ => {}
        }),
        Err(error) => {
            #[cfg(windows)]
            window_host::report("Could not start PF2e Atlas", &display(error));
            #[cfg(target_os = "macos")]
            eprintln!("Could not start PF2e Atlas: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_links_reuse_the_standalone_page_only() {
        let requested = Url::parse("http://127.0.0.1:4732/records/actions%3Aone").unwrap();
        let normalized = Url::parse("http://127.0.0.1:4732/records/actions:one?mode=read").unwrap();
        assert!(same_product_route(&requested, &normalized));

        for other in [
            "http://127.0.0.1:4732/search/records/actions:one",
            "http://127.0.0.1:4732/lists/prepared/records/actions:one",
            "http://127.0.0.1:4732/records/actions:two",
            "http://127.0.0.1:4733/records/actions:one",
        ] {
            assert!(!same_product_route(&requested, &Url::parse(other).unwrap()));
        }
    }

    #[test]
    fn record_selection_requires_the_same_standalone_page() {
        let href = "http://127.0.0.1:4732/records/journals:abcdefghijklmnop";
        let requested = Url::parse(&format!("{href}?at=1.Ab_C")).unwrap();
        let current = |query| Url::parse(&format!("{href}{query}")).unwrap();
        assert!(same_product_route(&requested, &current("?at=1.Ab_C")));
        assert!(!same_product_route(&requested, &current("?at=1.Different")));
        assert!(!same_product_route(&requested, &current("")));
        assert!(!same_product_route(&current(""), &requested));
    }

    #[test]
    fn native_context_and_service_origins_are_distinct() {
        #[cfg(target_os = "macos")]
        let bundled = "tauri://localhost/";
        #[cfg(windows)]
        let bundled = "http://tauri.localhost/";
        assert!(bundled_origin(&Url::parse(bundled).unwrap()));
        assert!(!bundled_origin(
            &Url::parse("http://tauri.localhost:8080/").unwrap()
        ));
        assert!(!bundled_origin(
            &Url::parse("http://tauri.localhost.example/").unwrap()
        ));
        assert!(!bundled_origin(
            &Url::parse("http://127.0.0.1:3000/").unwrap()
        ));
        assert!(verified_url("http://127.0.0.1:3000/").is_ok());
        for address in [
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://127.0.0.1:3000/?other",
            "http://user@127.0.0.1:3000/",
            "https://127.0.0.1:3000/",
        ] {
            assert!(verified_url(address).is_err(), "{address}");
        }
    }
}
