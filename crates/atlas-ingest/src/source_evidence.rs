//! A pin authenticates a complete path-to-digest inventory. Only selected,
//! subsequently verified bytes enter an attempt's preparation context.
use crate::IngestError;
use atlas_foundry_model::generated::{REFERENCE_SOURCE_COMMIT, REFERENCE_SOURCE_REPOSITORY};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, Instant},
};

pub const MAX_TREE: u64 = 1024 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 100_000;
const PIN: &str = include_str!("../../../dev-tools/source-contracts/source-pin.json");

pub enum SourceEvidence {
    DetectGit,
    Verified(VerifiedSourceTree),
    Unspecified,
}

pub struct VerifiedSourceTree {
    files: BTreeMap<String, [u8; 32]>,
}

impl SourceInventory {
    pub fn scan(root: &Path) -> Result<Self, String> {
        let mut tree = Self::with_progress("verify_source", "Checking cached Foundry source files");
        scan(root, "", &mut tree).map_err(|error| error.to_string())?;
        tree.report_progress();
        Ok(tree)
    }
    pub fn verify(self) -> Result<VerifiedSourceTree, String> {
        if self.digest() != expected_digest()? {
            return Err("managed Foundry source differs from the pinned archive; preserve local edits and use a clean cache or an explicit --source directory".into());
        }
        tracing::info!(target:"atlas_build_diagnostic",stage="verified_source",files=self.files.len(),bytes=self.bytes,inventory_payload_bytes=self.files.keys().map(|name|name.len()+32).sum::<usize>(),"Verified source inventory");
        Ok(VerifiedSourceTree { files: self.files })
    }
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

fn expected_digest() -> Result<String, String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Pin {
        repository: String,
        commit: String,
        archive_tree_sha256: String,
    }
    let pin: Pin = serde_json::from_str(PIN).map_err(|error| error.to_string())?;
    if pin.commit != REFERENCE_SOURCE_COMMIT || pin.repository != REFERENCE_SOURCE_REPOSITORY {
        return Err("managed source archive pin differs from the generated model".into());
    }
    Ok(pin.archive_tree_sha256)
}

#[derive(Default)]
pub struct SourceInventory {
    files: BTreeMap<String, [u8; 32]>,
    case_insensitive_names: BTreeSet<String>,
    bytes: u64,
    progress: Option<FileProgress>,
}

struct FileProgress {
    phase: &'static str,
    message: &'static str,
    last_report: Instant,
}

impl FileProgress {
    fn report(&mut self, files: usize) {
        tracing::info!(
            target: "atlas_progress",
            phase = self.phase,
            current = files as u64,
            unit = "files",
            message = self.message
        );
        self.last_report = Instant::now();
    }
}

impl SourceInventory {
    pub fn with_progress(phase: &'static str, message: &'static str) -> Self {
        let mut tree = Self {
            progress: Some(FileProgress {
                phase,
                message,
                last_report: Instant::now(),
            }),
            ..Self::default()
        };
        tree.report_progress();
        tree
    }

    fn report_progress(&mut self) {
        if let Some(progress) = &mut self.progress {
            progress.report(self.files.len());
        }
    }

    pub fn add(&mut self, name: String, size: u64, reader: &mut impl Read) -> io::Result<()> {
        self.bytes = self.bytes.checked_add(size).ok_or_else(invalid_archive)?;
        if self.files.len() >= MAX_ENTRIES
            || self.bytes > MAX_TREE
            || !self.case_insensitive_names.insert(name.to_lowercase())
        {
            return Err(invalid_archive());
        }
        let mut hash = Sha256::new();
        if io::copy(reader, &mut hash)? != size {
            return Err(invalid_archive());
        }
        self.files.insert(name, hash.finalize().into());
        if let Some(progress) = &mut self.progress
            && progress.last_report.elapsed() >= Duration::from_millis(250)
        {
            progress.report(self.files.len());
        }
        Ok(())
    }

    pub fn digest(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"atlas-managed-source-v1\0");
        for (name, file_hash) in &self.files {
            hash.update((name.len() as u64).to_be_bytes());
            hash.update(name.as_bytes());
            hash.update(file_hash);
        }
        format!("{:x}", hash.finalize())
    }
}

fn scan(directory: &Path, prefix: &str, tree: &mut SourceInventory) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let component = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid_archive())?;
        if prefix.is_empty() && component == ".git" && (kind.is_dir() || kind.is_file()) {
            continue;
        }
        if !SourceInventory::valid_component(&component) {
            return Err(invalid_archive());
        }
        let name = format!("{prefix}{component}");
        if kind.is_dir() {
            scan(&entry.path(), &format!("{name}/"), tree)?;
        } else if kind.is_file() {
            let mut file = fs::File::open(entry.path())?;
            tree.add(name, file.metadata()?.len(), &mut file)?;
        } else {
            return Err(invalid_archive());
        }
    }
    Ok(())
}

impl SourceInventory {
    pub fn valid_component(name: &str) -> bool {
        let base = name
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        !name.is_empty()
            && name != ".git"
            && !name.ends_with([' ', '.'])
            && !name
                .chars()
                .any(|value| value.is_control() || "\\/:*?\"<>|".contains(value))
            && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            && !(base.len() == 4
                && (base.starts_with("COM") || base.starts_with("LPT"))
                && matches!(base.as_bytes()[3], b'1'..=b'9'))
    }
}
fn invalid_archive() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsafe or oversized managed Foundry source archive",
    )
}

impl VerifiedSourceTree {
    fn relative(root: &Path, path: &Path) -> Result<String, IngestError> {
        let relative = path.strip_prefix(root).map_err(|_| changed(path))?;
        if !relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return Err(changed(path));
        }
        Ok(crate::source::discovery::relative_source_path(root, path))
    }

    pub(crate) fn contains_file(&self, root: &Path, path: &Path) -> Result<bool, IngestError> {
        Ok(self.files.contains_key(&Self::relative(root, path)?))
    }

    fn children<'a>(
        &'a self,
        root: &Path,
        path: &Path,
    ) -> Result<impl Iterator<Item = &'a String>, IngestError> {
        let prefix = format!("{}/", Self::relative(root, path)?);
        Ok(self
            .files
            .range(prefix.clone()..)
            .map(|(name, _)| name)
            .take_while(move |name| name.starts_with(&prefix)))
    }

    pub(crate) fn check_pack(
        &self,
        root: &Path,
        declared: &str,
        resolved: &Path,
    ) -> Result<(), IngestError> {
        let direct = root.join(declared.trim_start_matches('/'));
        let expected = if self.children(root, &direct)?.next().is_some() {
            direct
        } else {
            let fallback = root
                .join("packs/pf2e")
                .join(direct.file_name().ok_or_else(|| changed(&direct))?);
            if self.children(root, &fallback)?.next().is_some() {
                fallback
            } else {
                direct
            }
        };
        if expected != resolved {
            return Err(changed(resolved));
        }
        Ok(())
    }

    pub(crate) fn check_directory(
        &self,
        root: &Path,
        path: &Path,
        selected: &BTreeSet<std::path::PathBuf>,
    ) -> Result<(), IngestError> {
        for name in self.children(root, path)? {
            let file = root.join(name);
            if !selected.contains(&file) {
                return Err(changed(&file));
            }
        }
        Ok(())
    }

    // Move the verified hash out as each selected file joins the attempt. The
    // archive inventory and captured inventory never own two copies of it.
    pub(crate) fn consume(
        &mut self,
        root: &Path,
        path: &Path,
        digest: &[u8; 32],
    ) -> Result<(), IngestError> {
        let name = Self::relative(root, path)?;
        if self.files.remove(&name).as_ref() != Some(digest) {
            return Err(changed(path));
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn fixture(root: &Path) -> Self {
        Self {
            files: SourceInventory::scan(root).unwrap().files,
        }
    }
}

pub(crate) fn changed(path: &Path) -> IngestError {
    IngestError::SourceUnavailable(format!(
        "verified source changed at {}; restore the pinned source and retry",
        path.display()
    ))
}
