use super::{OwnedChild, POLL, Preview, Result, files};
use crate::commands::baseline::checks;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Snapshot {
    _directory: tempfile::TempDir,
    pub binary: PathBuf,
    original: PathBuf,
    pub binary_sha256: String,
    pub frontend_sha256: String,
    pub api_contract: String,
    pub instance: Option<String>,
    provenance: Value,
}
impl Snapshot {
    pub fn prepare(
        preview: &Preview,
        binary: &Path,
        frontend: &Path,
        provenance: Option<&Path>,
    ) -> Result<Self> {
        let original = binary.canonicalize()?;
        let binary_sha256 = files::hash(&original)?;
        let frontend_sha256 = files::hash(frontend)?;
        let provenance: Value = match provenance {
            Some(path) => {
                let value: Value = files::read(path)?;
                if value["version"] != 1
                    || value["binary_sha256"] != binary_sha256
                    || value["frontend_sha256"] != frontend_sha256
                {
                    return Err(
                        "Build receipt does not match executable and frontend checksums".into(),
                    );
                }
                json!({"kind":"build_receipt","identity":"caller-recorded source provenance; artifact checksums verified","receipt":value})
            }
            None => {
                json!({"kind":"unrecorded","identity":"Executable and expected UI checksums only; source commit unknown"})
            }
        };
        let directory = tempfile::Builder::new()
            .prefix("build-")
            .tempdir_in(&preview.directory)?;
        let binary = directory
            .path()
            .join(if cfg!(windows) { "atlas.exe" } else { "atlas" });
        fs::copy(&original, &binary)?;
        if files::hash(&binary)? != binary_sha256 {
            return Err("Candidate executable changed while copying".into());
        }
        files::mode(&binary, 0o555)?;
        let proof = checks::data(&check(
            preview,
            &binary,
            &checks::paths(
                &["web", "--preview", "check"],
                &preview.index,
                &preview.manifest.assets,
            ),
        )?)?;
        ready(&proof["readiness"])?;
        let api_contract = proof["candidate"]["api_contract"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or("Candidate did not supply an API contract")?
            .to_owned();
        if proof["candidate"]["binary_sha256"] != binary_sha256
            || proof["workspace"] != json!(preview.index.canonicalize()?)
            || provenance["receipt"]
                .get("api_contract")
                .is_some_and(|value| *value != api_contract)
        {
            return Err(
                "Candidate proof does not match the selected executable, workspace or API contract"
                    .into(),
            );
        }
        if proof["candidate"]["frontend_sha256"] != frontend_sha256 {
            return Err("Served UI does not match the selected candidate index".into());
        }
        Ok(Self {
            api_contract,
            instance: None,
            _directory: directory,
            binary,
            original,
            binary_sha256,
            frontend_sha256,
            provenance,
        })
    }
    pub fn report(&self) -> Value {
        json!({"api_contract":self.api_contract,"instance":self.instance,"original_binary":self.original,"running_binary":self.binary,"binary_sha256":self.binary_sha256,"frontend_sha256":self.frontend_sha256,"provenance":self.provenance})
    }
    pub fn verify_worker(&self, preview: &Preview, response: &Value) -> Result<String> {
        let data = &response["data"];
        let instance = data["instance"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or("The launcher supplied no worker identity")?;
        if response["status"] != "ok"
            || data["workspace"] != json!(preview.index.canonicalize()?)
            || data["endpoint"] != format!("http://127.0.0.1:{}", preview.port)
            || data["candidate"]["binary_sha256"] != self.binary_sha256
            || data["candidate"]["frontend_sha256"] != self.frontend_sha256
            || data["candidate"]["api_contract"] != self.api_contract
        {
            return Err("Running Atlas worker differs from the checked candidate".into());
        }
        Ok(instance.to_owned())
    }

    pub fn adopt_provenance(&mut self, replacement: &Self) {
        self.original.clone_from(&replacement.original);
        self.provenance.clone_from(&replacement.provenance);
    }
}

fn check(preview: &Preview, binary: &Path, arguments: &[String]) -> Result<Value> {
    let stdout = tempfile::NamedTempFile::new_in(&preview.directory)?;
    let stderr = tempfile::NamedTempFile::new_in(&preview.directory)?;
    let child = Command::new(binary)
        .args(arguments)
        .current_dir(&preview.checkout)
        .stdin(Stdio::null())
        .stdout(stdout.reopen()?)
        .stderr(stderr.reopen()?)
        .spawn()?;
    let mut child = OwnedChild(Some(child));
    let deadline = Instant::now() + super::CHECK_TIMEOUT;
    while Instant::now() < deadline {
        if preview.interrupted.load(Ordering::Relaxed) {
            return Err("Preview interrupted during candidate preflight".into());
        }
        if let Some(status) = child.exited()? {
            let output = fs::read(stdout.path())?;
            let response = serde_json::from_slice::<Value>(&output).unwrap_or_else(|_|json!({"status":"error","message":fs::read_to_string(stderr.path()).unwrap_or_default()}));
            return Ok(json!({"exit_code":status.code().unwrap_or(1),"response":response}));
        }
        thread::sleep(POLL);
    }
    Err("Candidate preflight timed out; previous preview preserved".into())
}

pub(super) enum Health {
    Ready,
    Pending(String),
}

pub(super) fn health(port: u16, expected_index: &str) -> Result<Health> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(1)))
            .build(),
    );
    let base = format!("http://127.0.0.1:{port}");
    let read = |url: &str, limit| {
        agent
            .get(url)
            .call()?
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
    };
    let readiness = match read(&format!("{base}/api/readiness"), 1024 * 1024) {
        Ok(bytes) => bytes,
        Err(error) => return Ok(Health::Pending(error.to_string())),
    };
    let readiness: Value = serde_json::from_slice(&readiness)?;
    ready(&readiness)?;
    let html = match read(&base, 4 * 1024 * 1024) {
        Ok(bytes) => bytes,
        Err(error) => return Ok(Health::Pending(error.to_string())),
    };
    if format!("{:x}", Sha256::digest(&html)) != expected_index {
        return Err("Served UI does not match the selected candidate index".into());
    }
    Ok(Health::Ready)
}

fn ready(readiness: &Value) -> Result<()> {
    if readiness["status"] != "ready"
        || !readiness["search_profiles"]
            .as_array()
            .is_some_and(|profiles| {
                !profiles.is_empty() && profiles.iter().all(|profile| profile["usable"] == true)
            })
    {
        return Err("Served preview has unavailable search profiles".into());
    }
    Ok(())
}
