use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use atlas_desktop_protocol::request::{Completion, Probe, Request, Setup, TransitionAction};
use atlas_desktop_protocol::workspace_selection::{
    ActiveSelection, Observation, TransitionFailure, TransitionFailureKind, TransitionResponse,
};
use atlas_desktop_protocol::{
    LauncherReady, ReferenceRefreshResult, ReferenceStatus, SetupPublication, VERSION,
    WorkspaceProbe,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::{
    Desktop,
    workspace_switch::{Admission, Role},
};

pub struct Launcher {
    pub ready: LauncherReady,
    pub pid: u32,
    pipe: ChildStdin,
    stopped: Receiver<()>,
}

pub fn bundled_cli() -> Result<PathBuf, String> {
    let path = std::env::current_exe().map_err(display)?;
    let cli = path.with_file_name(format!("atlas{}", std::env::consts::EXE_SUFFIX));
    if !cli.is_file() {
        return Err("The matching Atlas command is missing from the app bundle.".into());
    }
    Ok(cli)
}

pub fn home() -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("ATLAS_PILOT_HOME") {
        return Ok(path.into());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| "Atlas could not locate your home folder.".into())
}

fn command() -> Result<Command, String> {
    let mut command = Command::new(bundled_cli()?);
    command.env("HOME", home()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        command.creation_flags(CREATE_NO_WINDOW);
        #[cfg(debug_assertions)]
        if let Some(home) = std::env::var_os("ATLAS_PILOT_HOME") {
            command.env("LOCALAPPDATA", home);
        }
    }
    Ok(command)
}

fn routed(app: &AppHandle, subcommand: &str) -> Result<Command, String> {
    let mut command = command()?;
    command.arg(subcommand);
    if let Some(index) = app.state::<Desktop>().workspace_route.index()? {
        command.arg("--index").arg(index);
    }
    let config = crate::workspace_switch::load(app)?;
    let route = &app.state::<Desktop>().workspace_route;
    let expected = if let Some(admission) = route.recovery_admission(&config)? {
        #[derive(serde::Serialize)]
        struct RecoveryExpectation {
            #[serde(flatten)]
            admission: Admission,
            selection_revision: u64,
        }
        Some(
            serde_json::to_string(&RecoveryExpectation {
                admission,
                selection_revision: config.revision,
            })
            .map_err(display)?,
        )
    } else if let Some(pending) = config.pending
        && crate::updates::installed_build().as_ref() == Some(&pending.target)
    {
        Some(serde_json::to_string(&pending.admission).map_err(display)?)
    } else {
        None
    };
    if let Some(expected) = expected {
        command.env("ATLAS_DESKTOP_EXPECTED_WORKSPACE", expected);
    }
    Ok(command)
}

pub(crate) fn migration_ledger() -> Result<Value, String> {
    let facts: Value = request(Probe::Descriptor {})?;
    facts
        .get("migrationLedger")
        .cloned()
        .ok_or("Missing Atlas migration ledger.".into())
}

pub(crate) fn load_workspace_selection() -> Result<crate::workspace_switch::Config, String> {
    request(Probe::Selection {})
}

pub(crate) fn active_selection() -> Result<ActiveSelection, String> {
    request(Probe::Active {})
}

pub(crate) fn workspace_selection_snapshot()
-> Result<atlas_desktop_protocol::workspace_selection::SelectionSnapshot, String> {
    request(Probe::Inventory {})
}

pub(crate) fn save_workspace_selection(
    config: &mut crate::workspace_switch::Config,
) -> Result<(), String> {
    *config = request(Probe::Save {
        config: Box::new(config.clone()),
    })?;
    Ok(())
}

pub(crate) fn observe_selection() -> Result<Observation, String> {
    request(Probe::Observe {})
}

pub(crate) fn recover_original_workspace_selection(
    reviewed: Observation,
) -> Result<crate::workspace_switch::Config, String> {
    request(Probe::RecoverOriginal { reviewed })
}

fn send(intent: Probe<Value>) -> Result<Child, String> {
    let mut payload = serde_json::to_vec(&Request::new(intent)).map_err(display)?;
    payload.push(b'\n');
    if payload.len() > 65_536 {
        return Err("Atlas desktop request exceeds the supported size.".into());
    }
    let mut child = command()?
        .arg("desktop-probe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(display)?;
    if let Err(error) = child
        .stdin
        .as_mut()
        .ok_or("Atlas selection pipe is missing.")?
        .write_all(&payload)
    {
        child.stdin.take();
        let _ = child.wait();
        return Err(display(error));
    }
    Ok(child)
}

fn request<T: DeserializeOwned>(intent: Probe<Value>) -> Result<T, String> {
    let output = send(intent)?.wait_with_output().map_err(display)?;
    let value = decode(&output.stdout)?;
    if !output.status.success() {
        return Err("The bundled Atlas command could not finish the request.".into());
    }
    Ok(value)
}

pub(crate) struct TransitionReservation {
    pub(crate) admission: Admission,
    child: Child,
}

impl Drop for TransitionReservation {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}

pub(crate) fn inspect_transition(
    role: Role,
    ledger: &Value,
    seed: Option<&Admission>,
) -> Result<Admission, TransitionFailure> {
    let action = match seed {
        Some(source) => TransitionAction::Seed {
            workspace: source.workspace.clone(),
            key: source.key.clone().ok_or("Missing source identity.")?,
            schema: source.schema.ok_or("Missing source schema.")?,
            file_id: source.file_id.ok_or("Missing source file identity.")?,
        },
        None => TransitionAction::Inspect {},
    };
    Ok(transition(role, ledger, action)?.admission.clone())
}

pub(crate) fn reserve_transition(
    role: Role,
    ledger: &Value,
) -> Result<TransitionReservation, String> {
    transition(role, ledger, TransitionAction::Reserve {})
        .map_err(|error| transition_error(error, "Atlas", "the selected data"))
}

pub(crate) fn claim_transition(
    admission: &Admission,
    ledger: &Value,
    key: &str,
) -> Result<Admission, String> {
    Ok(transition(
        admission.role,
        ledger,
        TransitionAction::Claim {
            workspace: admission.workspace.clone(),
            key: key.to_owned(),
        },
    )
    .map_err(|error| transition_error(error, "Atlas", "the selected data"))?
    .admission
    .clone())
}

fn transition(
    role: Role,
    ledger: &Value,
    action: TransitionAction,
) -> Result<TransitionReservation, TransitionFailure> {
    let mut child = send(Probe::Transition {
        role,
        ledger: ledger.clone(),
        action,
    })?;
    let result = (|| {
        let stdout = child
            .stdout
            .take()
            .ok_or("Could not read the workspace check.")?;
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .map_err(display)?;
        match serde_json::from_str::<TransitionResponse>(&line).map_err(display)? {
            TransitionResponse::Ok { data } => Ok(data),
            TransitionResponse::Error { error } => Err(error),
        }
    })();
    match result {
        Ok(admission) => Ok(TransitionReservation { admission, child }),
        Err(error) => {
            child.stdin.take();
            if let Ok(output) = child.wait_with_output() {
                eprint!("{}", String::from_utf8_lossy(&output.stderr));
            }
            Err(error)
        }
    }
}

pub(crate) fn transition_error(error: TransitionFailure, release: &str, data: &str) -> String {
    eprintln!(
        "Atlas workspace admission failed ({:?}): {}",
        error.kind, error.diagnostic
    );
    match error.kind {
        TransitionFailureKind::NewerSchema => format!("This {release} release can’t open {data} yet."),
        TransitionFailureKind::Busy => "Atlas is using this data for another operation. Wait for it to finish before checking again.".into(),
        TransitionFailureKind::Unknown => format!("Atlas couldn’t determine whether {release} can use this data."),
    }
}

pub fn probe(app: &AppHandle) -> Result<WorkspaceProbe, String> {
    read_probe(Probe::Readiness {
        index: app.state::<Desktop>().workspace_route.index()?,
    })
}

pub fn reference_status(app: &AppHandle) -> Result<ReferenceStatus, String> {
    let index = app
        .state::<Desktop>()
        .workspace_route
        .index()?
        .ok_or("Atlas has no selected workspace.")?;
    let status: ReferenceStatus = request(Probe::Reference { index })?;
    if status.version != VERSION {
        return Err("Atlas could not verify the workspace reference status.".into());
    }
    Ok(status)
}

pub fn wait_for_upgrade(app: &AppHandle) -> Result<(), serde_json::Value> {
    let index = app
        .state::<Desktop>()
        .workspace_route
        .index()?
        .ok_or("Atlas has no selected workspace.")?;
    let probe = read_probe(Probe::WaitForUpgrade { index })?;
    if probe.status == atlas_desktop_protocol::WorkspaceStatus::Busy {
        return Err(
            serde_json::json!({"code": "workspace_upgrade_busy", "message": probe.message}),
        );
    }
    Ok(())
}

fn read_probe(intent: Probe<Value>) -> Result<WorkspaceProbe, String> {
    let probe: WorkspaceProbe = request(intent)?;
    if probe.version != VERSION {
        return Err("The app and bundled Atlas command use different readiness protocols.".into());
    }
    Ok(probe)
}

pub fn start(
    app: &AppHandle,
    on_exit: impl FnOnce(u32) + Send + 'static,
) -> Result<Launcher, String> {
    let mut child = routed(app, "web")?
        .arg("--desktop-launcher")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(display)?;
    let pid = child.id();
    let pipe = child
        .stdin
        .take()
        .ok_or("Atlas could not open its launcher pipe.")?;
    let output = child
        .stdout
        .take()
        .ok_or("Atlas could not read launcher readiness.")?;
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stopped_tx, stopped) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(output);
        let mut line = String::new();
        let result = match reader.read_line(&mut line) {
            Ok(0) => Err("The Atlas launcher stopped before it was ready.".into()),
            Ok(_) => decode::<LauncherReady>(line.as_bytes()),
            Err(error) => Err(display(error)),
        };
        let _ = ready_tx.send(result);
        let _ = std::io::copy(&mut reader, &mut std::io::sink());
        let _ = child.wait();
        let _ = stopped_tx.send(());
        on_exit(pid);
    });
    let ready = ready_rx
        .recv_timeout(Duration::from_secs(20))
        .map_err(|_| "Timed out waiting for the local Atlas service.".to_owned())??;
    if ready.version != VERSION || ready.instance.is_empty() || ready.api_contract.is_empty() {
        return Err("The local service did not return a compatible Atlas identity.".into());
    }
    Ok(Launcher {
        ready,
        pid,
        pipe,
        stopped,
    })
}

impl Launcher {
    pub fn has_stopped(&self) -> bool {
        !matches!(self.stopped.try_recv(), Err(mpsc::TryRecvError::Empty))
    }

    pub fn release(self) -> Result<(), String> {
        drop(self.pipe);
        self.stopped
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Atlas is still releasing its connection. Try again shortly.".into())
    }
}

#[derive(Debug)]
pub struct SetupError {
    pub code: &'static str,
    pub message: String,
}

impl From<String> for SetupError {
    fn from(message: String) -> Self {
        Self {
            code: "failed",
            message,
        }
    }
}

impl From<&str> for SetupError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl From<SetupError> for Value {
    fn from(error: SetupError) -> Self {
        match error.code {
            "failed" => error.message.into(),
            code => serde_json::json!({"code":code,"message":error.message}),
        }
    }
}

fn completion(mode: &Setup, output: &[u8], success: bool) -> Result<(), SetupError> {
    let result = decode::<Request<Completion>>(output)
        .ok()
        .and_then(|response| response.checked().ok())
        .unwrap_or(Completion::Unknown {});
    Err(match result {
        Completion::Ready {} if success => return Ok(()),
        Completion::Busy { message } => SetupError {
            code: if matches!(mode, Setup::Upgrade {}) {
                "workspace_upgrade_busy"
            } else {
                "workspace_busy"
            },
            message,
        },
        Completion::Cancelled {} => SetupError {
            code: "cancelled",
            message: "Setup was interrupted. Run setup again to continue.".into(),
        },
        Completion::SeedUnavailable { message } => SetupError {
            code: "embedding_seed_unavailable",
            message,
        },
        Completion::Failed { message } => message.into(),
        Completion::Unknown {} | Completion::Ready {} => SetupError {
            code: "unknown",
            message: "Atlas could not confirm the result. Check the current reference status."
                .into(),
        },
    })
}

pub enum SetupEvent {
    Published(SetupPublication),
    ReferenceFinished(ReferenceRefreshResult),
}

pub fn setup(
    app: &AppHandle,
    mode: Setup,
    progress: impl Fn(Value) + Send + 'static,
    event_received: impl Fn(SetupEvent) + Send + 'static,
    hold: impl FnOnce(ChildStdin),
) -> Result<(), SetupError> {
    let mut command = routed(app, "setup")?;
    command
        .args(["--json", "--desktop-request"])
        .arg(serde_json::to_string(&Request::new(&mode)).map_err(display)?);
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if matches!(mode, Setup::Refresh { .. }) && crate::smoke::reference_mode() {
        crate::smoke::record_setup();
    }
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if matches!(mode, Setup::Prepare { .. } | Setup::Stage { .. })
        && let Some(source) = crate::smoke::source()?
    {
        crate::smoke::record_setup();
        command.args(["--offline", "--source"]);
        command.arg(source);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(display)?;
    let pipe = child
        .stdin
        .take()
        .ok_or("Atlas could not open the setup pipe.")?;
    hold(pipe);
    let stderr = child
        .stderr
        .take()
        .ok_or("Atlas could not read setup progress.")?;
    let progress_reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Ok(event) = serde_json::from_str::<Value>(&line)
                && event["version"] == atlas_desktop_protocol::PROGRESS_VERSION
            {
                progress(event);
            } else if let Ok(event) = serde_json::from_str::<SetupPublication>(&line)
                && event.setup_event_version == atlas_desktop_protocol::SETUP_EVENT_VERSION
            {
                event_received(SetupEvent::Published(event));
            } else if let Ok(event) = serde_json::from_str::<ReferenceRefreshResult>(&line)
                && event.reference_refresh_version
                    == atlas_desktop_protocol::REFERENCE_REFRESH_VERSION
            {
                event_received(SetupEvent::ReferenceFinished(event));
            }
        }
    });
    let output = child.wait_with_output().map_err(display)?;
    let _ = progress_reader.join();
    completion(&mode, &output.stdout, output.status.success())
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let envelope: Value = serde_json::from_slice(bytes)
        .map_err(|_| "The bundled Atlas command did not return a valid response.".to_owned())?;
    if envelope["status"] != "ok" {
        return Err(envelope["error"]["message"]
            .as_str()
            .unwrap_or("The bundled Atlas command could not complete the operation.")
            .into());
    }
    serde_json::from_value(envelope["data"].clone()).map_err(display)
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_uses_the_typed_result_even_when_failure_copy_looks_like_cancellation() {
        let output = |intent| {
            serde_json::to_vec(&serde_json::json!({"status":"ok","data":Request::new(intent)}))
                .unwrap()
        };
        assert_eq!(
            completion(
                &Setup::Upgrade {},
                &output(Completion::Busy {
                    message: "busy".into()
                }),
                false
            )
            .unwrap_err()
            .code,
            "workspace_upgrade_busy"
        );
        let completion = |bytes: &[u8], ok| super::completion(&Setup::Check {}, bytes, ok);
        let failure = completion(
            &output(Completion::Failed {
                message: "Setup was interrupted.?!".into(),
            }),
            false,
        )
        .unwrap_err();
        assert_eq!(failure.code, "failed");
        assert_eq!(
            completion(&output(Completion::Cancelled {}), false)
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            completion(
                &output(Completion::Busy {
                    message: "Busy.".into()
                }),
                false
            )
            .unwrap_err()
            .code,
            "workspace_busy"
        );
        assert_eq!(
            completion(
                &output(Completion::SeedUnavailable {
                    message: "No seed!".into()
                }),
                false
            )
            .unwrap_err()
            .code,
            "embedding_seed_unavailable"
        );
        assert_eq!(completion(b"", true).unwrap_err().code, "unknown");
        assert_eq!(
            completion(&output(Completion::Ready {}), false)
                .unwrap_err()
                .code,
            "unknown"
        );
        assert!(completion(&output(Completion::Ready {}), true).is_ok());
    }
}
