#![cfg(any(target_os = "macos", windows))]

use std::process::Command;

#[cfg(any(target_os = "macos", feature = "web"))]
fn probe(command: &mut Command, intent: serde_json::Value) -> std::process::Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = command
        .arg("desktop-probe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        serde_json::json!({"protocol":2,"intent":intent})
    )
    .unwrap();
    child.wait_with_output().unwrap()
}

#[cfg(any(target_os = "macos", feature = "web"))]
#[test]
fn app_selection_is_the_cli_default_and_explicit_paths_bypass_it() {
    use atlas_desktop_protocol::workspace_selection::{Config, Role, SelectionSnapshot};
    let home = tempfile::tempdir().unwrap();
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_atlas"));
        cmd.env("HOME", home.path())
            .env("LOCALAPPDATA", home.path());
        cmd
    };
    let output = probe(&mut command(), serde_json::json!({"operation":"inventory"}));
    assert!(output.status.success());
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let state: SelectionSnapshot = serde_json::from_value(envelope["data"].clone()).unwrap();
    let original = state
        .workspaces
        .iter()
        .find(|w| w.role == Role::Original)
        .unwrap()
        .path
        .clone();
    let separate = state
        .workspaces
        .iter()
        .find(|w| w.role == Role::Separate)
        .unwrap()
        .path
        .clone();
    atlas_runtime::initialize_workspace(&original).unwrap();
    atlas_runtime::initialize_workspace(&separate).unwrap();
    let save = |config: &Config| {
        probe(
            &mut command(),
            serde_json::json!({"operation":"save","config":config}),
        )
    };
    let mut selection = state.config;
    selection.active = Role::Separate;
    assert!(save(&selection).status.success());
    // A stale desktop cannot redirect subsequent commands back to the original.
    selection.active = Role::Original;
    assert!(!save(&selection).status.success());
    let result = probe(&mut command(), serde_json::json!({"operation":"readiness"}));
    assert!(result.status.success());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        report["data"]["workspace"],
        separate.canonicalize().unwrap().to_str().unwrap()
    );
    assert!(original.is_file());

    std::fs::remove_file(&separate).unwrap();
    let missing = probe(&mut command(), serde_json::json!({"operation":"readiness"}));
    assert!(!missing.status.success());
    let report: serde_json::Value = serde_json::from_slice(&missing.stdout).unwrap();
    assert!(
        report["error"]["message"]
            .as_str()
            .unwrap()
            .contains("selected workspace is missing")
    );
    assert!(!separate.exists());

    let config_path = original.with_file_name("workspace-selection.json");
    std::fs::write(&config_path, "invalid selection").unwrap();
    assert!(
        !probe(&mut command(), serde_json::json!({"operation":"readiness"}))
            .status
            .success()
    );
    let explicit = probe(
        &mut command(),
        serde_json::json!({"operation":"readiness","index":original}),
    );
    assert!(explicit.status.success());
    let report: serde_json::Value = serde_json::from_slice(&explicit.stdout).unwrap();
    assert_eq!(
        report["data"]["workspace"],
        original.canonicalize().unwrap().to_str().unwrap()
    );
    // Repo mode also bypasses the corrupt global selection without changing it.
    let repo = command()
        .args(["setup", "--check", "--json", "--path-mode", "repo"])
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&repo.stdout).unwrap();
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(
        std::fs::read_to_string(&config_path).unwrap(),
        "invalid selection"
    );
}

#[cfg(any(target_os = "macos", all(windows, feature = "web")))]
#[test]
fn probe_missing_workspace_is_read_only() {
    let home = tempfile::tempdir().unwrap();
    let index = home.path().join("missing").join("workspace.sqlite");
    let result = probe(
        Command::new(env!("CARGO_BIN_EXE_atlas"))
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path()),
        serde_json::json!({"operation":"readiness","index":index}),
    );
    assert!(result.status.success(), "{result:?}");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["data"]["version"], 2);
    assert_eq!(report["data"]["status"], "needs_setup");
    assert!(!index.parent().unwrap().exists());
}

#[cfg(any(target_os = "macos", feature = "web"))]
#[test]
fn transition_reservation_answers_one_json_line_before_stdin_closes() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
    };
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .arg("desktop-probe")
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    serde_json::to_writer(
        &mut pipe,
        &serde_json::json!({"protocol":2,"intent":{"operation":"transition","role":"original","action":{"kind":"reserve"},"ledger": atlas_runtime::desktop_migration_ledger()}}),
    )
    .unwrap();
    pipe.write_all(b"\n").unwrap();
    pipe.flush().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let response: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["status"], "ok");
    assert_eq!(response["data"]["role"], "original");
    assert!(
        child.try_wait().unwrap().is_none(),
        "reservation must remain alive until the host releases its pipe"
    );
    drop(pipe);
    assert!(child.wait().unwrap().success());
}

#[cfg(any(target_os = "macos", feature = "web"))]
#[test]
fn transition_failures_are_one_line_and_preserve_the_failure_kind() {
    use atlas_desktop_protocol::workspace_selection::{TransitionFailureKind, TransitionResponse};
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
    };
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
    command
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path());
    let snapshot = probe(&mut command, serde_json::json!({"operation":"inventory"}));
    let state: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    let original = state["data"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["role"] == "original")
        .unwrap();
    let path = std::path::PathBuf::from(original["path"].as_str().unwrap());
    atlas_runtime::initialize_workspace(&path).unwrap();
    let workspace = atlas_runtime::Workspace::at(&path).unwrap();
    let connection = rusqlite::Connection::open(&path).unwrap();
    let ledger = atlas_runtime::desktop_migration_ledger();
    let check = |expected| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .arg("desktop-probe")
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        writeln!(pipe, "{}", serde_json::json!({"protocol":2,"intent":{"operation":"transition","role":"original","action":{"kind":"reserve"},"ledger": ledger}})).unwrap();
        pipe.flush().unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let TransitionResponse::Error { error } = serde_json::from_str(&line).unwrap() else {
            panic!("expected refusal, got {line}")
        };
        assert_eq!(error.kind, expected, "{}", error.diagnostic);
        // A refusal must exit even though the host has not closed its input.
        assert_eq!(child.wait().unwrap().code(), Some(2));
        line.clear();
        assert_eq!(reader.read_line(&mut line).unwrap(), 0);
        drop(pipe);
    };
    connection
        .pragma_update(
            None,
            "user_version",
            atlas_runtime::WORKSPACE_SCHEMA_VERSION + 1,
        )
        .unwrap();
    check(TransitionFailureKind::NewerSchema);
    connection
        .pragma_update(
            None,
            "user_version",
            atlas_runtime::WORKSPACE_SCHEMA_VERSION,
        )
        .unwrap();
    // Failed reservations must have released their admission locks.
    let guard = workspace.setup_guard().unwrap();
    check(TransitionFailureKind::Busy);
    drop(guard);
    connection
        .execute(
            "UPDATE workspace SET maintenance='interrupted' WHERE id=1",
            [],
        )
        .unwrap();
    check(TransitionFailureKind::Unknown);
    connection
        .execute("UPDATE workspace SET maintenance=NULL WHERE id=1", [])
        .unwrap();
    connection
        .execute(
            "UPDATE schema_migrations SET checksum='unknown-history' WHERE version=?",
            [atlas_runtime::WORKSPACE_SCHEMA_VERSION],
        )
        .unwrap();
    check(TransitionFailureKind::Unknown);
    drop(workspace.setup_guard().unwrap());
}

#[cfg(target_os = "macos")]
#[test]
fn open_rejects_a_non_atlas_url_before_asking_macos_to_open_it() {
    let result = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["open", "https://example.invalid/"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Expected an Atlas v1 link"));
}

#[test]
fn setup_stream_reports_progress_without_changing_json_result() {
    let home = tempfile::tempdir().unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args([
            "setup",
            "--check",
            "--json",
            "--desktop-request",
            r#"{"protocol":2,"intent":{"operation":"check"}}"#,
        ])
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path())
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["status"], "ok");
    assert_eq!(report["data"]["ready"], false);
    let events: Vec<serde_json::Value> = String::from_utf8(result.stderr)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(events.iter().all(|event| event["version"] == 1));
    assert!(events.iter().any(|event| event["phase"] == "check_setup"));
}

#[cfg(any(target_os = "macos", feature = "web"))]
#[test]
fn recovery_setup_refuses_stale_selection_and_a_removed_workspace() {
    use atlas_desktop_protocol::workspace_selection::{Config, Role, SelectionSnapshot};
    use atlas_runtime::{Workspace, desktop_migration_ledger, workspace_file_id};

    let home = tempfile::tempdir().unwrap();
    let command = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        command
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .current_dir(home.path());
        command
    };
    let snapshot = probe(&mut command(), serde_json::json!({"operation":"inventory"}));
    assert!(snapshot.status.success(), "{snapshot:?}");
    let envelope: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    let state: SelectionSnapshot = serde_json::from_value(envelope["data"].clone()).unwrap();
    let path = &state
        .workspaces
        .iter()
        .find(|workspace| workspace.role == Role::Separate)
        .unwrap()
        .path;
    atlas_runtime::initialize_workspace(path).unwrap();
    let workspace = Workspace::existing(path).unwrap();
    let (key, _) = workspace
        .check_update_history(&desktop_migration_ledger())
        .unwrap();
    let identity = workspace_file_id(path).unwrap();
    let setup = |revision| {
        command()
            .args(["setup", "--json", "--offline", "--no-embeddings", "--index"])
            .arg(path)
            .env(
                "ATLAS_DESKTOP_EXPECTED_WORKSPACE",
                serde_json::json!({
                    "workspace": workspace.path(),
                    "key": key,
                    "file_id": identity,
                    "selection_revision": revision,
                })
                .to_string(),
            )
            .output()
            .unwrap()
    };
    let config = Config {
        revision: state.config.revision + 1,
        active: Role::Separate,
        ..state.config
    };
    std::fs::write(
        path.with_file_name("workspace-selection.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let stale = setup(config.revision - 1);
    assert!(!stale.status.success(), "{stale:?}");
    assert!(
        String::from_utf8_lossy(&stale.stdout).contains("selected workspace changed"),
        "{stale:?}"
    );

    std::fs::remove_file(path).unwrap();
    let missing = setup(config.revision);
    assert!(!missing.status.success(), "{missing:?}");
    assert!(!path.exists(), "setup recreated the selected workspace");
}

#[cfg(target_os = "macos")]
#[test]
fn active_selection_is_read_only_and_ignores_a_broken_inactive_alias() {
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
    command.env("HOME", home.path());
    let active = || {
        let result = probe(
            Command::new(env!("CARGO_BIN_EXE_atlas")).env("HOME", home.path()),
            serde_json::json!({"operation":"active"}),
        );
        assert!(result.status.success(), "{result:?}");
        serde_json::from_slice::<serde_json::Value>(&result.stdout).unwrap()["data"].clone()
    };
    let first = active();
    let path = std::path::PathBuf::from(first["path"].as_str().unwrap());
    assert_eq!(first["committed"], false);
    assert!(!path.parent().unwrap().exists());
    atlas_runtime::initialize_workspace(&path).unwrap();
    std::os::unix::fs::symlink(
        home.path().join("missing"),
        path.with_file_name("separate-workspace.sqlite"),
    )
    .unwrap();
    assert_eq!(
        active()["path"],
        serde_json::json!(path.canonicalize().unwrap())
    );
    assert!(
        !probe(&mut command, serde_json::json!({"operation":"inventory"}))
            .status
            .success()
    );
}

#[cfg(any(target_os = "macos", feature = "web"))]
#[test]
fn incompatible_or_mixed_private_requests_fail_without_writing_selection() {
    use std::io::Write;
    use std::process::Stdio;
    let home = tempfile::tempdir().unwrap();
    for request in [
        serde_json::json!({"protocol":1,"intent":{"operation":"save","config":atlas_desktop_protocol::workspace_selection::Config::default()}}),
        serde_json::json!({"protocol":2,"intent":{"operation":"recover_original"}}),
        serde_json::json!({"protocol":2,"intent":{"operation":"descriptor","index":"unrelated"}}),
        serde_json::json!({"protocol":2,"intent":{"operation":"transition","role":"original","ledger":atlas_runtime::desktop_migration_ledger(),"action":{"kind":"reserve","key":"invalid"}}}),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .arg("desktop-probe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(2), "{request} {result:?}");
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
    command
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path());
    let output = probe(&mut command, serde_json::json!({"operation":"descriptor"}));
    let data = serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()["data"].clone();
    assert_eq!(data.as_object().unwrap().len(), 4);
    assert!(data["migrationLedger"].is_object());
    assert!(data["workspaceSchema"].is_number());
    assert!(data["foundryCommit"].is_string());
    assert!(data["foundryVersion"].is_string());
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}
