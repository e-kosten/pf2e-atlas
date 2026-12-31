use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::setup_model::{
    SetupCleanOptions, SetupCleanReport, SetupCleanTarget, SetupCleanTargetKind,
    SetupCleanTargetStatus,
};
use atlas_runtime::ResolvedAtlasPaths;

pub(crate) fn clean_setup(
    paths: &ResolvedAtlasPaths,
    options: SetupCleanOptions,
) -> SetupCleanReport {
    let managed = atlas_runtime::managed_workspace_paths().map_err(|err| err.to_string());
    let guard = std::cell::OnceCell::new();
    let clean = |kind: SetupCleanTargetKind, path: &Path| {
        let protect = || -> Result<(), String> {
            let managed = managed.as_ref().map_err(Clone::clone)?;
            for workspace in std::iter::once(&paths.index_path).chain(managed) {
                ensure_workspace_outside_target(path, workspace)?;
            }
            Ok(())
        };
        let execute = || -> Result<SetupCleanTarget, String> {
            protect()?;
            let display = path.display().to_string();
            if !path.try_exists().map_err(|err| err.to_string())? {
                return Ok(SetupCleanTarget::with_reason(
                    kind.clone(),
                    SetupCleanTargetStatus::Skipped,
                    display,
                    "path does not exist",
                ));
            }
            if options.check {
                return Ok(SetupCleanTarget::new(
                    kind.clone(),
                    SetupCleanTargetStatus::Planned,
                    display,
                ));
            }
            // Avoid creating directories during planning. Hold the same guard
            // across both removals, and resolve aliases anew before each one.
            guard
                .get_or_init(|| {
                    atlas_storage::Workspace::at(&paths.index_path)
                        .and_then(|workspace| workspace.setup_guard())
                        .map_err(|error| match error {
                            atlas_storage::StorageError::Busy => "setup already running".into(),
                            error => error.to_string(),
                        })
                })
                .as_ref()
                .map_err(Clone::clone)?;
            protect()?;
            fs::remove_dir_all(path).map_err(|err| err.to_string())?;
            Ok(SetupCleanTarget::new(
                kind.clone(),
                SetupCleanTargetStatus::Removed,
                display,
            ))
        };
        execute().unwrap_or_else(|reason| {
            SetupCleanTarget::with_reason(
                kind,
                SetupCleanTargetStatus::Failed,
                path.display().to_string(),
                reason,
            )
        })
    };
    let mut targets = Vec::new();
    if options.source {
        targets.push(clean(SetupCleanTargetKind::Source, &paths.source_root));
    }
    if options.embedding_cache {
        targets.push(clean(
            SetupCleanTargetKind::EmbeddingCache,
            &paths.embedding_cache_root,
        ));
    }

    SetupCleanReport {
        path_mode: paths.mode.as_str(),
        repo_root: paths
            .repo_root
            .as_ref()
            .map(|path| path.display().to_string()),
        check: options.check,
        targets,
    }
}

/// Protect both a configured workspace alias and its physical location. Checking
/// their parent directories also protects adjacent SQLite journals, backups, and
/// stable admission/publisher lock files without duplicating storage filenames.
fn ensure_workspace_outside_target(target: &Path, workspace: &Path) -> Result<(), String> {
    let resolve = |path: &Path, protected: Option<&Path>| {
        resolve_without_creating(path, protected)
            .map_err(|error| format!("cannot safely resolve {}: {error}", path.display()))
    };
    let target = resolve(target, None)?;
    let physical_workspace = resolve(workspace, Some(&target))?;
    let configured_parent = resolve(
        workspace
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
        Some(&target),
    )?;
    let physical_parent = physical_workspace
        .parent()
        .ok_or_else(|| "workspace has no parent directory".to_owned())?;
    if configured_parent.starts_with(&target)
        || physical_parent.starts_with(&target)
        || physical_workspace == target
    {
        return Err("cleanup target contains the workspace or its backup/lock files; choose a separate cache directory".into());
    }
    Ok(())
}

/// Canonicalize existing components in order (including symlinks before `..`),
/// retaining nonexistent suffixes without creating directories. A broken alias
/// or inaccessible component is an error, not evidence that cleanup is safe.
fn resolve_without_creating(path: &Path, protected: Option<&Path>) -> std::io::Result<PathBuf> {
    resolve_components(path, protected, &mut 40)
}

fn resolve_components(
    path: &Path,
    protected: Option<&Path>,
    links_left: &mut u8,
) -> std::io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            component => {
                resolved.push(component.as_os_str());
                // Keep the configured route usable too. A symlink *inside*
                // the cache may point to a workspace outside that cache.
                if protected.is_some_and(|target| resolved.starts_with(target)) {
                    return Err(std::io::Error::other(
                        "cleanup would remove a configured workspace path",
                    ));
                }
                match fs::symlink_metadata(&resolved) {
                    Ok(metadata) if metadata.is_symlink() => {
                        // canonicalize alone discards intermediate aliases. A
                        // cache can contain a link in the middle of the route,
                        // including one named by a relative link target.
                        *links_left = links_left
                            .checked_sub(1)
                            .ok_or_else(|| std::io::Error::other("too many workspace symlinks"))?;
                        let link = fs::read_link(&resolved)?;
                        let parent = resolved
                            .parent()
                            .ok_or_else(|| std::io::Error::other("symlink has no parent"))?;
                        let destination =
                            resolve_components(&parent.join(link), protected, links_left)?;
                        // Nonexistent tails are allowed only outside a link.
                        let physical = fs::canonicalize(&resolved)?;
                        if physical != destination {
                            return Err(std::io::Error::other(
                                "workspace symlink changed during cleanup checks",
                            ));
                        }
                        resolved = physical;
                    }
                    Ok(_) => resolved = fs::canonicalize(&resolved)?,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_runtime::ResolvedPathMode;

    fn paths(root: &Path) -> ResolvedAtlasPaths {
        ResolvedAtlasPaths {
            mode: ResolvedPathMode::Global,
            repo_root: None,
            managed_source_root: root.join("managed-source"),
            source_root_explicit: true,
            source_root: root.join("source"),
            embedding_cache_root: root.join("models"),
            index_path: root.join("state/workspace.sqlite"),
        }
    }

    #[test]
    fn source_and_model_cleanup_refuse_workspace_containment_in_check_and_execution() {
        for in_source in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let mut paths = paths(dir.path());
            let target = if in_source {
                &paths.source_root
            } else {
                &paths.embedding_cache_root
            };
            fs::create_dir_all(target).unwrap();
            paths.index_path = target.join("workspace.sqlite");
            fs::write(&paths.index_path, "saved state").unwrap();
            let backup = target.join("workspace.sqlite.upgrade-backup.sqlite");
            fs::write(&backup, "backup").unwrap();
            let refused = |report: SetupCleanReport| {
                assert_eq!(report.targets.len(), 1);
                let result = &report.targets[0];
                assert_eq!(result.status, SetupCleanTargetStatus::Failed);
                assert!(
                    result
                        .reason
                        .as_deref()
                        .unwrap()
                        .contains("configured workspace path"),
                    "{:?}",
                    result.reason
                );
                assert_eq!(fs::read_to_string(&backup).unwrap(), "backup");
            };
            for check in [true, false] {
                let report = clean_setup(
                    &paths,
                    SetupCleanOptions {
                        source: in_source,
                        embedding_cache: !in_source,
                        check,
                    },
                );
                refused(report);
                assert_eq!(
                    fs::read_to_string(&paths.index_path).unwrap(),
                    "saved state"
                );
            }
            // Even if only sidecars remain, the directory cannot be removed.
            fs::remove_file(&paths.index_path).unwrap();
            let report = clean_setup(
                &paths,
                SetupCleanOptions {
                    source: in_source,
                    embedding_cache: !in_source,
                    check: false,
                },
            );
            refused(report);
        }
    }

    #[test]
    fn unrelated_cache_cleanup_preserves_workspace_and_check_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        fs::create_dir_all(&paths.source_root).unwrap();
        fs::create_dir_all(&paths.embedding_cache_root).unwrap();
        let report = clean_setup(
            &paths,
            SetupCleanOptions {
                source: true,
                embedding_cache: true,
                check: true,
            },
        );
        assert_eq!(report.targets.len(), 2);
        assert!(
            report
                .targets
                .iter()
                .all(|target| target.status == SetupCleanTargetStatus::Planned)
        );
        assert!(!paths.index_path.parent().unwrap().exists());
        assert!(paths.source_root.is_dir());
        assert!(paths.embedding_cache_root.is_dir());
        fs::create_dir_all(paths.index_path.parent().unwrap()).unwrap();
        fs::write(&paths.index_path, "saved state").unwrap();
        let report = clean_setup(
            &paths,
            SetupCleanOptions {
                source: true,
                embedding_cache: true,
                check: false,
            },
        );
        assert_eq!(report.targets.len(), 2);
        assert!(
            report
                .targets
                .iter()
                .all(|target| target.status == SetupCleanTargetStatus::Removed)
        );
        assert!(!paths.source_root.exists());
        assert!(!paths.embedding_cache_root.exists());
        assert_eq!(fs::read_to_string(paths.index_path).unwrap(), "saved state");
    }

    #[test]
    fn relative_paths_and_missing_suffixes_are_resolved_without_creation() {
        let dir = tempfile::TempDir::new_in(std::env::current_dir().unwrap()).unwrap();
        let relative = dir
            .path()
            .strip_prefix(std::env::current_dir().unwrap())
            .unwrap();
        let target = relative.join("cache");
        let workspace = relative.join("cache/not-created/state.sqlite");
        assert!(ensure_workspace_outside_target(&target, &workspace).is_err());
        assert!(
            ensure_workspace_outside_target(&target, &relative.join("elsewhere/state.sqlite"))
                .is_ok()
        );
        assert!(!dir.path().join("elsewhere").exists());
        assert!(!dir.path().join("cache").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_aliases_and_broken_aliases_fail_closed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let other = dir.path().join("other");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&other).unwrap();
        let workspace = cache.join("workspace.sqlite");
        fs::write(&workspace, "saved").unwrap();
        let alias = dir.path().join("alias");
        symlink(&cache, &alias).unwrap();
        assert!(ensure_workspace_outside_target(&alias, &workspace).is_err());
        assert!(ensure_workspace_outside_target(&cache, &alias.join("workspace.sqlite")).is_err());
        let parent_alias = other.join("alias");
        symlink(&cache, &parent_alias).unwrap();
        assert!(
            ensure_workspace_outside_target(&other, &parent_alias.join("workspace.sqlite"))
                .is_err()
        );
        let file_alias = other.join("workspace.sqlite");
        symlink(&workspace, &file_alias).unwrap();
        assert!(ensure_workspace_outside_target(&other, &file_alias).is_err());
        assert!(ensure_workspace_outside_target(&cache, &file_alias).is_err());
        let outside = dir.path().join("external");
        fs::create_dir(&outside).unwrap();
        let middle = cache.join("middle");
        symlink("../external", &middle).unwrap();
        let chained = other.join("chained");
        symlink("../cache/middle", &chained).unwrap();
        assert!(
            ensure_workspace_outside_target(&cache, &chained.join("workspace.sqlite")).is_err()
        );
        assert!(ensure_workspace_outside_target(&other, &outside.join("workspace.sqlite")).is_ok());
        let broken = dir.path().join("broken");
        symlink(dir.path().join("absent"), &broken).unwrap();
        assert!(ensure_workspace_outside_target(&other, &broken).is_err());
        assert!(ensure_workspace_outside_target(&broken, &workspace).is_err());
        assert_eq!(fs::read_to_string(workspace).unwrap(), "saved");
    }
}
