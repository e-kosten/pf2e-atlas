use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

struct Launcher(Child);

impl Launcher {
    fn stop(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn launch(home: &std::path::Path) -> (Launcher, mpsc::Receiver<String>) {
    let mut process = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["web", "--port", "0", "--index"])
        .arg(home.join("workspace.sqlite"))
        .env("HOME", home)
        .env("LOCALAPPDATA", home)
        .env("XDG_DATA_HOME", home)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = process.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        if let Some(Ok(line)) = BufReader::new(stdout).lines().next() {
            let _ = sender.send(line);
        }
    });
    (Launcher(process), receiver)
}

#[test]
fn simultaneous_launchers_share_a_service_and_exit_releases_ownership() {
    let home = tempfile::tempdir().unwrap();
    let (mut first, first_ready) = launch(home.path());
    let (mut second, second_ready) = launch(home.path());
    let first_url = first_ready.recv_timeout(Duration::from_secs(20)).unwrap();
    let second_url = second_ready.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(first_url, second_url);
    let url = first_url
        .strip_prefix("Atlas web service listening at ")
        .unwrap();
    let endpoint = format!("{url}/api/compatibility");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .into();

    assert_eq!(agent.get(&endpoint).call().unwrap().status(), 200);
    assert_eq!(
        agent
            .get(&endpoint)
            .header("Origin", "https://example.invalid")
            .call()
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        agent
            .get(&endpoint)
            .header("Host", "example.invalid")
            .call()
            .unwrap()
            .status(),
        403
    );
    first.stop();
    assert_eq!(agent.get(&endpoint).call().unwrap().status(), 200);
    second.stop();

    let deadline = Instant::now() + Duration::from_secs(8);
    while agent.get(&endpoint).call().is_ok() {
        assert!(
            Instant::now() < deadline,
            "backend remained after both launchers exited"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn explicit_workspace_uses_direct_lexical_search_and_never_retries_hosted_errors() {
    use atlas_search::test_support::{input, record};
    use serde_json::{Value, json};

    let home = tempfile::tempdir().unwrap();
    let data_root = if cfg!(target_os = "macos") {
        home.path().join("Library").join("Application Support")
    } else {
        home.path().to_path_buf()
    };
    let selection_root = data_root.join("pf2e-atlas");
    std::fs::create_dir_all(&selection_root).unwrap();
    std::fs::write(
        selection_root.join("workspace-selection.json"),
        serde_json::to_vec(&atlas_desktop_protocol::workspace_selection::Config::default())
            .unwrap(),
    )
    .unwrap();
    let default_launch = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["web", "--port", "0"])
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path())
        .env("XDG_DATA_HOME", data_root)
        .output()
        .unwrap();
    assert!(!default_launch.status.success());
    assert!(
        String::from_utf8_lossy(&default_launch.stderr).contains("selected workspace is missing")
    );

    let index = home.path().join("workspace.sqlite");
    let workspace = atlas_runtime::initialize_workspace(&index).unwrap();
    let publish = |semantic| {
        let source = record(
            "actions",
            "Item",
            json!({
                "_id":"aaaaaaaaaaaaaaaa","name":"Treat Wounds","type":"action",
                "system":{"description":{"value":"<h2>Fever Signs</h2><p>Chills.</p>"}}
            }),
        );
        atlas_index::test_support::publish_input_in(
            &workspace,
            atlas_runtime::WORKSPACE_SCHEMA_VERSION,
            &input(vec![source], semantic),
        )
        .unwrap();
    };
    publish(false);
    let search = |detail, options: &[&str], hosted: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["search", "fever", "--detail", detail, "--json", "--index"])
            .arg(&index)
            .args(options)
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("XDG_DATA_HOME", home.path())
            .env("ATLAS_LOG", "info")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            log.matches("using direct Atlas search").count(),
            usize::from(!hosted),
            "{log}"
        );
        assert_eq!(
            log.matches("using the running Atlas service for search")
                .count(),
            usize::from(hosted),
            "{log}"
        );
        let data: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), !hosted, "{data}");
        data
    };
    let details = ["records", "preview", "full"];
    let direct = details.map(|d| search(d, &[], false));
    let (_launcher, ready) = launch(home.path());
    ready.recv_timeout(Duration::from_secs(20)).unwrap();
    for (detail, expected) in details.into_iter().zip(direct) {
        assert_eq!(
            expected["data"]["rows"][0]["record"]["title"],
            "Treat Wounds"
        );
        assert_eq!(search(detail, &[], false), expected);
        assert_eq!(search(detail, &["--retrieval", "fts"], false), expected);
    }
    let hybrid = ["--retrieval", "hybrid", "--links-to", "Treat Wounds"];
    assert_eq!(
        search("records", &hybrid, true)["error"]["code"],
        "vector_readiness_required"
    );
    publish(true);
    for options in [&[][..], &hybrid[..]] {
        let response = search("records", options, true);
        assert_eq!(
            response["error"]["code"], "embedding_model_unavailable",
            "{response}"
        );
    }
}

#[test]
fn desktop_launcher_releases_the_service_when_its_input_pipe_closes() {
    let home = tempfile::tempdir().unwrap();
    let mut process = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["web", "--desktop-launcher", "--port", "0", "--index"])
        .arg(home.path().join("workspace.sqlite"))
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = process.stdout.take().unwrap();
    let mut launcher = Launcher(process);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() {
            let _ = sender.send(line);
        }
        let _ = std::io::copy(&mut reader, &mut std::io::sink());
    });
    let line = receiver.recv_timeout(Duration::from_secs(20)).unwrap();
    let report: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(report["data"]["version"], 2);
    assert!(report["data"]["api_contract"].as_str().is_some());
    let url = report["data"]["endpoint"].as_str().unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(1)))
        .build()
        .into();
    let endpoint = format!("{url}/api/compatibility");
    assert_eq!(agent.get(&endpoint).call().unwrap().status(), 200);
    drop(launcher.0.stdin.take());
    let deadline = Instant::now() + Duration::from_secs(8);
    let status = loop {
        if let Some(status) = launcher.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "desktop launcher did not exit after EOF"
        );
        std::thread::sleep(Duration::from_millis(30));
    };
    assert!(status.success());
    while agent.get(&endpoint).call().is_ok() {
        assert!(
            Instant::now() < deadline,
            "backend remained after the desktop launcher exited"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn desktop_launcher_exits_if_its_input_closes_before_readiness() {
    let home = tempfile::tempdir().unwrap();
    let index = home.path().join("workspace.sqlite");
    let workspace = atlas_runtime::Workspace::at(&index).unwrap();
    let _guard = workspace.service_guard().unwrap();
    let mut launcher = Launcher(
        Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["web", "--desktop-launcher", "--port", "0", "--index"])
            .arg(&index)
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    drop(launcher.0.stdin.take());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = launcher.0.try_wait().unwrap() {
            assert!(status.success(), "{status:?}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "launcher waited for startup after EOF"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn preview_checks_running_bytes_and_releases_only_its_own_workspace_lease() {
    use atlas_search::test_support::{input, record};
    use serde_json::{Value, json};
    let home = tempfile::tempdir().unwrap();
    let index = home.path().join("workspace.sqlite");
    let workspace = atlas_runtime::initialize_workspace(&index).unwrap();
    let source = record(
        "actions",
        "Item",
        json!({
            "_id":"aaaaaaaaaaaaaaaa","name":"Treat Wounds","type":"action",
            "system":{"description":{"value":"A fever."}}
        }),
    );
    atlas_index::test_support::publish_input_in(
        &workspace,
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
        &input(vec![source], false),
    )
    .unwrap();
    let preview = |intent: &str, port: u16| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        command
            .args([
                "web",
                "--preview",
                intent,
                "--port",
                &port.to_string(),
                "--index",
            ])
            .arg(&index)
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("XDG_CACHE_HOME", home.path())
            .env("XDG_DATA_HOME", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    };
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let before = std::fs::read(&index).unwrap();
    let report = preview("check", port).output().unwrap();
    assert!(report.status.success(), "{report:?}");
    let proof = serde_json::from_slice::<Value>(&report.stdout).unwrap()["data"].clone();
    assert_eq!(proof["readiness"]["status"], "ready");
    assert_eq!(proof["workspace"], json!(workspace.path()));
    assert_eq!(std::fs::read(&index).unwrap(), before);
    assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    let start = |intent: &str| {
        let mut worker = Launcher(preview(intent, port).spawn().unwrap());
        let stdout = worker.0.stdout.take().unwrap();
        let (send, recv) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(BufReader::new(stdout).lines().next());
        });
        let line = recv
            .recv_timeout(Duration::from_secs(25))
            .unwrap()
            .transpose()
            .unwrap();
        (worker, line)
    };
    let (mut first, line) = start("managed");
    let ready = serde_json::from_str::<Value>(&line.unwrap()).unwrap()["data"].clone();
    assert_eq!(ready["endpoint"], format!("http://127.0.0.1:{port}"));
    assert_eq!(ready["candidate"], proof["candidate"]);
    assert_eq!(ready["candidate"]["api_contract"], atlas_web::API_CONTRACT);
    assert_eq!(
        ready["candidate"]["binary_sha256"].as_str().unwrap().len(),
        64
    );
    assert_eq!(
        ready["candidate"]["frontend_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let (mut other, announcement) = start("direct");
    assert_eq!(
        announcement.unwrap(),
        format!("Atlas web service listening at http://127.0.0.1:{port}")
    );
    drop(first.0.stdin.take());
    assert!(first.0.wait().unwrap().success());
    let (mut rejected, result) = start("managed");
    assert!(result.is_none());
    assert_eq!(rejected.0.wait().unwrap().code(), Some(2));
    let diagnostic = std::io::read_to_string(rejected.0.stderr.take().unwrap()).unwrap();
    assert!(
        diagnostic.contains("Another Atlas worker owns this workspace"),
        "{diagnostic}"
    );
    assert!(other.0.try_wait().unwrap().is_none());
    assert!(matches!(
        workspace.service_guard(),
        Err(atlas_runtime::StorageError::Busy)
    ));
    other.stop();
    let deadline = Instant::now() + Duration::from_secs(8);
    while workspace.service_guard().is_err() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(40));
    }
    let (mut replacement, line) = start("managed");
    let second = serde_json::from_str::<Value>(&line.unwrap()).unwrap()["data"].clone();
    assert_ne!(second["instance"], ready["instance"]);
    assert_eq!(second["endpoint"], ready["endpoint"]);
    assert_eq!(second["candidate"], proof["candidate"]);
    drop(replacement.0.stdin.take());
    assert!(replacement.0.wait().unwrap().success());
}
