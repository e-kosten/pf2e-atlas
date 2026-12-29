//! Content-based source freshness, independent of Git cleanliness or timestamps.
use crate::{
    IngestError,
    source::discovery::{
        default_manifest_path, parse_manifest_bytes, relative_source_path, resolve_pack_path,
    },
    source_evidence::{VerifiedSourceTree, changed},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const SOURCE_FINGERPRINT_VERSION: &str = "source-content-sha256/v2";
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceFingerprint {
    pub kind: String,
    pub value: String,
    pub file_count: usize,
}
/// Include every file in every declared pack, including excluded, invalid and
/// unaddressable documents and pack definitions. Hash paths and exact bytes.
pub fn compute_source_fingerprint(
    source_root: &Path,
    manifest_path: Option<&Path>,
) -> Result<SourceFingerprint, IngestError> {
    Ok(SourceCapture::capture(source_root, manifest_path)?.fingerprint)
}

/// Captured inventory and owned manifest for one preparation pass. Documents stay
/// hash-only until consumed; parsed records then belong to the attempt streams.
pub(crate) struct SourceCapture {
    pub(crate) fingerprint: SourceFingerprint,
    pub(crate) manifest_path: PathBuf,
    manifest: crate::source::ParsedManifest,
    manifest_bytes: Vec<u8>,
    english_catalog_paths: Vec<PathBuf>,
    files: BTreeMap<PathBuf, [u8; 32]>,
    verified: bool,
    packs: BTreeMap<String, (PathBuf, bool)>,
}
pub(crate) struct VerifiedSourceBytes {
    pub(crate) bytes: Vec<u8>,
    pub(crate) sha256: String,
}
impl SourceCapture {
    pub(crate) fn capture(
        source_root: &Path,
        manifest_path: Option<&Path>,
    ) -> Result<Self, IngestError> {
        Self::capture_with_evidence(source_root, manifest_path, None)
    }
    pub(crate) fn capture_with_evidence(
        source_root: &Path,
        manifest_path: Option<&Path>,
        mut evidence: Option<&mut VerifiedSourceTree>,
    ) -> Result<Self, IngestError> {
        let explicit = manifest_path.is_some();
        let manifest_path = manifest_path
            .map(Path::to_owned)
            .unwrap_or_else(|| default_manifest_path(source_root));
        if evidence.is_some() && !explicit && manifest_path != source_root.join("system.pf2e.json")
        {
            return Err(changed(&manifest_path));
        }
        let manifest_bytes =
            fs::read(&manifest_path).map_err(|e| IngestError::SourceUnavailable(e.to_string()))?;
        let parsed = parse_manifest_bytes(&manifest_bytes)?;
        let mut files = BTreeSet::from([manifest_path.clone()]);
        let mut packs = BTreeMap::new();
        for pack in &parsed.manifest.packs {
            let path = resolve_pack_path(source_root, pack);
            if let Some(tree) = &evidence {
                tree.check_pack(source_root, &pack.path, &path)?;
            }
            let present = path.is_dir();
            packs.insert(pack.path.clone(), (path.clone(), present));
            if present {
                collect_files(&path, &mut files).map_err(|error| {
                    IngestError::SourceUnavailable(format!(
                        "declared pack {} at {} could not be read: {error}",
                        pack.name,
                        path.display()
                    ))
                })?;
            }
        }
        for directory in ["static/lang", "src/module/migration/migrations"] {
            let path = source_root.join(directory);
            if path.is_dir() {
                collect_files(&path, &mut files)?;
            }
            if let Some(tree) = &evidence {
                tree.check_directory(source_root, &path, &files)?;
            }
        }
        if let Some(tree) = &evidence {
            for (path, _) in packs.values() {
                tree.check_directory(source_root, path, &files)?;
            }
        }
        let mut english_catalog_paths = Vec::new();
        for language in &parsed.manifest.languages {
            let path =
                crate::source::localization::resolve_catalog_path(source_root, &language.path)?;
            if let Some(tree) = &evidence {
                let direct = source_root.join(&language.path);
                let expected = if tree.contains_file(source_root, &direct)? {
                    direct
                } else {
                    source_root.join("static").join(&language.path)
                };
                if expected != path || tree.contains_file(source_root, &path)? != path.is_file() {
                    return Err(changed(&path));
                }
            }
            if language.lang == "en" {
                english_catalog_paths.push(path.clone());
            }
            if path.is_file() {
                files.insert(path);
            }
        }
        if english_catalog_paths.is_empty() {
            english_catalog_paths.push(source_root.join("static/lang/en.json"));
        }
        let mut hasher = Sha256::new();
        frame(&mut hasher, SOURCE_FINGERPRINT_VERSION.as_bytes());
        // Definitions remain in the manifest bytes; explicit resolved bindings make
        // a fallback directory remap distinguishable without storing a second copy.
        for pack in &parsed.manifest.packs {
            for value in [&pack.name, &pack.label, &pack.document_type, &pack.path] {
                frame(&mut hasher, value.as_bytes());
            }
            let (path, present) = &packs[&pack.path];
            frame(
                &mut hasher,
                relative_source_path(source_root, path).as_bytes(),
            );
            frame(&mut hasher, if *present { b"present" } else { b"missing" });
        }
        let mut hashes = BTreeMap::new();
        for path in files {
            let bytes = if path == manifest_path {
                Ok(manifest_bytes.clone())
            } else {
                fs::read(&path)
            }
            .map_err(|error| {
                IngestError::SourceUnavailable(format!("{}: {error}", path.display()))
            })?;
            frame(
                &mut hasher,
                relative_source_path(source_root, &path).as_bytes(),
            );
            let digest: [u8; 32] = Sha256::digest(&bytes).into();
            if let Some(tree) = &mut evidence
                && (path != manifest_path || path.starts_with(source_root))
            {
                tree.consume(source_root, &path, &digest)?;
            }
            hashes.insert(path, digest);
            frame(&mut hasher, &digest);
            frame(&mut hasher, &(bytes.len() as u64).to_le_bytes());
        }
        let fingerprint = SourceFingerprint {
            kind: SOURCE_FINGERPRINT_VERSION.into(),
            value: format!("{:x}", hasher.finalize()),
            file_count: hashes.len(),
        };
        Ok(Self {
            fingerprint,
            manifest_path,
            manifest: parsed,
            manifest_bytes,
            english_catalog_paths,
            files: hashes,
            verified: evidence.is_some(),
            packs,
        })
    }
    pub(crate) fn check_selection(&self, root: &Path) -> Result<(), IngestError> {
        if !self.verified {
            return Ok(());
        }
        let mut files = BTreeSet::from([self.manifest_path.clone()]);
        if fs::read(&self.manifest_path).ok().as_ref() != Some(&self.manifest_bytes) {
            return Err(changed(&self.manifest_path));
        }
        for pack in &self.manifest.manifest.packs {
            let resolved = resolve_pack_path(root, pack);
            let (path, present) = &self.packs[&pack.path];
            if *path != resolved || *present != path.is_dir() {
                return Err(changed(path));
            }
            if *present {
                collect_files(path, &mut files)?;
            }
        }
        for directory in ["static/lang", "src/module/migration/migrations"] {
            let path = root.join(directory);
            if path.is_dir() {
                collect_files(&path, &mut files)?;
            }
        }
        for language in &self.manifest.manifest.languages {
            let path = crate::source::localization::resolve_catalog_path(root, &language.path)?;
            if path.is_file() {
                files.insert(path);
            }
        }
        if !files.iter().eq(self.files.keys()) {
            return Err(changed(root));
        }
        Ok(())
    }
    pub(crate) fn manifest(&self) -> &crate::source::ParsedManifest {
        &self.manifest
    }
    pub(crate) fn english_catalog_paths(&self) -> &[PathBuf] {
        &self.english_catalog_paths
    }
    pub(crate) fn require_complete_packs(&self) -> Result<(), IngestError> {
        for (declared, (path, present)) in &self.packs {
            if !present {
                return Err(IngestError::SourceUnavailable(format!(
                    "declared pack {declared} is missing or unreadable at {}; restore the pack or remove its declaration before rebuilding",
                    path.display()
                )));
            }
        }
        Ok(())
    }
    pub(crate) fn read(&self, path: &Path) -> Result<Vec<u8>, IngestError> {
        self.read_verified(path).map(|source| source.bytes)
    }
    pub(crate) fn read_verified(&self, path: &Path) -> Result<VerifiedSourceBytes, IngestError> {
        if path == self.manifest_path {
            let digest = self.files.get(path).ok_or_else(|| {
                IngestError::SourceUnavailable("captured manifest digest is absent".into())
            })?;
            return Ok(VerifiedSourceBytes {
                bytes: self.manifest_bytes.clone(),
                sha256: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
            });
        }
        let bytes = fs::read(path)
            .map_err(|e| IngestError::SourceUnavailable(format!("{}: {e}", path.display())))?;
        let digest = Sha256::digest(&bytes);
        if self
            .files
            .get(path)
            .is_some_and(|hash| *hash == digest.as_slice())
        {
            Ok(VerifiedSourceBytes {
                bytes,
                sha256: format!("{digest:x}"),
            })
        } else {
            Err(IngestError::SourceUnavailable(format!(
                "source changed after capture: {}",
                path.display()
            )))
        }
    }
    pub(crate) fn paths(&self, directory: &Path) -> Vec<PathBuf> {
        self.files
            .keys()
            .filter(|p| p.starts_with(directory))
            .cloned()
            .collect()
    }
    pub(crate) fn pack(&self, declared_path: &str) -> &(PathBuf, bool) {
        &self.packs[declared_path]
    }
}
fn frame(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_le_bytes());
    hasher.update(value);
}
fn collect_files(path: &Path, output: &mut BTreeSet<PathBuf>) -> Result<(), IngestError> {
    for entry in fs::read_dir(path).map_err(|e| IngestError::SourceUnavailable(e.to_string()))? {
        let entry = entry.map_err(|e| IngestError::SourceUnavailable(e.to_string()))?;
        let kind = entry
            .file_type()
            .map_err(|e| IngestError::SourceUnavailable(e.to_string()))?;
        if kind.is_symlink() {
            return Err(IngestError::SourceUnavailable(format!(
                "source pack symlink is unsupported: {}",
                entry.path().display()
            )));
        }
        if kind.is_dir() {
            collect_files(&entry.path(), output)?;
        } else if kind.is_file() {
            output.insert(entry.path());
        }
    }
    Ok(())
}
/// Revision is provenance only: the content fingerprint is always authoritative.
pub fn source_git_commit_if_clean(source_root: &Path) -> Result<String, IngestError> {
    // An exported directory has no Git revision. Avoid spawning a process that
    // searches ancestor repositories only to reject that unrelated checkout.
    if !source_root.join(".git").exists() {
        return Err(IngestError::SourceUnavailable(
            "source root is not a Git checkout root".into(),
        ));
    }
    let top = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(source_root)
        .output()
        .map_err(|error| IngestError::SourceUnavailable(error.to_string()))?;
    let top = String::from_utf8(top.stdout)
        .map_err(|error| IngestError::SourceUnavailable(error.to_string()))?;
    let top = Path::new(top.trim())
        .canonicalize()
        .map_err(|error| IngestError::SourceUnavailable(error.to_string()))?;
    if source_root
        .canonicalize()
        .map_err(|error| IngestError::SourceUnavailable(error.to_string()))?
        != top
    {
        return Err(IngestError::SourceUnavailable(
            "source root is not a Git checkout root".into(),
        ));
    }
    let status = Command::new("git")
        // Source inventory and pack discovery see ignored files too. Explicit
        // checkouts with local extras are usable, but cannot attest to HEAD.
        .args([
            "status",
            "--porcelain",
            "--ignored=matching",
            "--untracked-files=normal",
        ])
        .current_dir(source_root)
        .output()
        .map_err(|e| IngestError::SourceUnavailable(e.to_string()))?;
    if !status.status.success() || !status.stdout.is_empty() {
        return Err(IngestError::SourceUnavailable(
            "source Git checkout is unavailable or dirty".into(),
        ));
    }
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(source_root)
        .output()
        .map_err(|e| IngestError::SourceUnavailable(e.to_string()))?;
    if !head.status.success() {
        return Err(IngestError::SourceUnavailable(
            "source Git revision unavailable".into(),
        ));
    }
    String::from_utf8(head.stdout)
        .map(|value| value.trim().to_owned())
        .map_err(|e| IngestError::SourceUnavailable(e.to_string()))
}
