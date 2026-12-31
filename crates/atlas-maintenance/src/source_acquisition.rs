//! Acquire and verify the immutable source tree paired with the executable.
use atlas_foundry_model::generated::{REFERENCE_SOURCE_COMMIT, REFERENCE_SOURCE_REPOSITORY};
use atlas_ingest::source_evidence::{MAX_ENTRIES, MAX_TREE, SourceInventory, VerifiedSourceTree};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;

pub(crate) fn validate(path: &Path) -> Result<VerifiedSourceTree, String> {
    SourceInventory::scan(path)?.verify()
}

pub(crate) fn acquire(path: &Path) -> Result<VerifiedSourceTree, String> {
    if path.exists() {
        return validate(path);
    }
    let repository = REFERENCE_SOURCE_REPOSITORY
        .strip_prefix("https://github.com/")
        .and_then(|value| value.strip_suffix(".git"))
        .ok_or("managed Foundry source repository must be hosted on GitHub")?;
    let url = format!("https://codeload.github.com/{repository}/tar.gz/{REFERENCE_SOURCE_COMMIT}");
    let parent = path
        .parent()
        .ok_or("source cache has no parent directory")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    // The cache can be shared by different workspaces. Hold the pin's lock
    // before reclaiming a staging directory left by an interrupted process.
    let _fetch = lock_fetch(parent).map_err(|error| error.to_string())?;
    if path.exists() {
        return validate(path);
    }
    let staging = SourceStaging::create(parent).map_err(|error| error.to_string())?;
    tracing::info!(target:"atlas_progress", phase="fetch_source", revision=REFERENCE_SOURCE_COMMIT, "Downloading Foundry source");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ARCHIVE)
        .reader();
    let mut archive = flate2::read::GzDecoder::new(bytes).take(MAX_TREE);
    let root = format!("pf2e-{REFERENCE_SOURCE_COMMIT}");
    let tree = extract(&mut archive, &root, &staging.0).map_err(|error| error.to_string())?;
    io::copy(&mut archive, &mut io::sink()).map_err(|error| error.to_string())?;
    if archive.limit() == 0 {
        return Err(invalid_archive().to_string());
    }
    tracing::info!(
        target: "atlas_progress",
        phase = "verify_source",
        current = tree.file_count() as u64,
        unit = "files",
        "Verifying the Foundry source archive"
    );
    let evidence = tree.verify()?;
    match fs::rename(&staging.0, path) {
        Ok(()) => Ok(evidence),
        Err(_) if path.exists() => validate(path),
        Err(error) => Err(format!("cannot publish pinned source cache: {error}")),
    }
}

fn lock_fetch(parent: &Path) -> io::Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(format!(".{REFERENCE_SOURCE_COMMIT}.fetch.lock")))?;
    lock.lock()?;
    Ok(lock)
}

struct SourceStaging(PathBuf);

impl SourceStaging {
    fn create(parent: &Path) -> io::Result<Self> {
        let path = parent.join(format!(".{REFERENCE_SOURCE_COMMIT}.fetch"));
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for SourceStaging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn extract(reader: impl Read, root: &str, target: &Path) -> io::Result<SourceInventory> {
    let mut tree = SourceInventory::with_progress(
        "extract_source",
        "Unpacking and checking Foundry source files",
    );
    for (index, entry) in tar::Archive::new(reader).entries()?.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(invalid_archive());
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        // Git archive emits one small global PAX record for commit metadata.
        // The pinned tree digest authenticates the actual payload independently.
        if index == 0 && kind.is_pax_global_extensions() && entry.size() <= 4096 {
            continue;
        }
        let bytes = entry.path_bytes();
        let name = std::str::from_utf8(&bytes).map_err(|_| invalid_archive())?;
        let name = if kind.is_dir() {
            name.trim_end_matches('/')
        } else {
            name
        };
        let mut parts = name.split('/');
        if parts.next() != Some(root) {
            return Err(invalid_archive());
        }
        let mut path = PathBuf::from(target);
        for part in parts {
            if !SourceInventory::valid_component(part) {
                return Err(invalid_archive());
            }
            path.push(part);
        }
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() || path == target {
            return Err(invalid_archive());
        }
        let relative = name
            .strip_prefix(root)
            .and_then(|name| name.strip_prefix('/'))
            .ok_or_else(invalid_archive)?
            .to_owned();
        let size = entry.size();
        fs::create_dir_all(path.parent().ok_or_else(invalid_archive)?)?;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        tree.add(relative, size, &mut CopyTo::new(&mut entry, &mut output))?;
    }
    Ok(tree)
}

struct CopyTo<'a, R, W> {
    reader: &'a mut R,
    writer: &'a mut W,
}

impl<'a, R, W> CopyTo<'a, R, W> {
    fn new(reader: &'a mut R, writer: &'a mut W) -> Self {
        Self { reader, writer }
    }
}

impl<R: Read, W: io::Write> Read for CopyTo<'_, R, W> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.reader.read(buffer)?;
        self.writer.write_all(&buffer[..count])?;
        Ok(count)
    }
}

fn invalid_archive() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsafe or oversized managed Foundry source archive",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_replace_only_the_staging_directory_for_the_pinned_source() {
        let directory = tempfile::tempdir().unwrap();
        let _lock = lock_fetch(directory.path()).unwrap();
        let stale = directory
            .path()
            .join(format!(".{REFERENCE_SOURCE_COMMIT}.fetch"));
        let adjacent = directory.path().join("another-cache");
        fs::create_dir(&stale).unwrap();
        fs::create_dir(&adjacent).unwrap();
        fs::write(adjacent.join("saved"), "retained").unwrap();
        fs::write(stale.join("partial"), "interrupted extraction").unwrap();
        let staging = SourceStaging::create(directory.path()).unwrap();
        assert_eq!(staging.0, stale);
        assert_eq!(fs::read_dir(&stale).unwrap().count(), 0);
        drop(staging);
        assert!(!stale.exists());
        assert_eq!(
            fs::read_to_string(adjacent.join("saved")).unwrap(),
            "retained"
        );
    }

    #[test]
    fn extracts_and_verifies_the_same_file_inventory_as_an_existing_cache() {
        let mut archive = tar::Builder::new(Vec::new());
        let contents = b"reference bytes";
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        header.set_size(contents.len() as u64);
        archive
            .append_data(&mut header, "pf2e-pin/packs/record.json", &contents[..])
            .unwrap();
        let bytes = archive.into_inner().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let expected = extract(bytes.as_slice(), "pf2e-pin", directory.path())
            .unwrap()
            .digest();
        fs::create_dir(directory.path().join(".git")).unwrap();
        let actual = SourceInventory::scan(directory.path()).unwrap();
        assert_eq!(actual.file_count(), 1);
        assert_eq!(
            fs::read(directory.path().join("packs/record.json")).unwrap(),
            contents
        );
        assert_eq!(actual.digest(), expected);
        fs::write(directory.path().join("packs/record.json"), "different").unwrap();
        let changed = SourceInventory::scan(directory.path()).unwrap();
        assert_ne!(changed.digest(), expected);
        assert!(changed.verify().is_err());
    }

    #[test]
    fn rejects_unsafe_paths_before_creating_files() {
        for path in [
            "../record.json",
            "C:/record.json",
            "packs\\record.json",
            "NUL.txt",
            ".git",
        ] {
            let mut archive = tar::Builder::new(Vec::new());
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o644);
            header.set_size(0);
            let name = format!("pf2e-pin/{path}");
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_cksum();
            archive.append(&header, io::empty()).unwrap();
            let directory = tempfile::tempdir().unwrap();
            let bytes = archive.into_inner().unwrap();
            let target = directory.path().join("stage");
            fs::create_dir(&target).unwrap();
            let error = extract(bytes.as_slice(), "pf2e-pin", &target)
                .err()
                .expect("unsafe archive path");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{path}");
            assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
            assert_eq!(
                fs::read_dir(directory.path()).unwrap().count(),
                1,
                "{path} escaped staging"
            );
        }
    }
}
