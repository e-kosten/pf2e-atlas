//! Shared selection for managed desktop and global CLI workspaces.
use crate::{RuntimeError, paths::platform_data_root};
use atlas_desktop_protocol::workspace_selection::{ActiveSelection, Config, Observation, Role};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub fn managed_workspace_path(role: Role) -> Result<PathBuf, RuntimeError> {
    Ok(role_path(&platform_data_root()?.join("pf2e-atlas"), role))
}

fn role_path(root: &Path, role: Role) -> PathBuf {
    root.join(match role {
        Role::Original => "workspace.sqlite",
        Role::Separate => "separate-workspace.sqlite",
    })
}

/// Locations reserved for Atlas data even when a command overrides its index.
/// Neither copy needs to exist and a broken selection cannot hide either one.
pub fn managed_workspace_paths() -> Result<[PathBuf; 2], RuntimeError> {
    Ok([
        managed_workspace_path(Role::Original)?,
        managed_workspace_path(Role::Separate)?,
    ])
}

fn selection_path() -> Result<PathBuf, String> {
    Ok(platform_data_root()
        .map_err(display)?
        .join("pf2e-atlas")
        .join("workspace-selection.json"))
}

pub(crate) fn selected_workspace(root: &Path) -> Result<PathBuf, RuntimeError> {
    Ok(active_at(root)?.path)
}

pub fn active_workspace_selection() -> Result<ActiveSelection, RuntimeError> {
    let mut active = active_at(&platform_data_root()?.join("pf2e-atlas"))?;
    if active.path.is_file() {
        active.path = active
            .path
            .canonicalize()
            .map_err(|err| RuntimeError::workspace_selection(display(err)))?;
    }
    Ok(active)
}

fn active_at(root: &Path) -> Result<ActiveSelection, RuntimeError> {
    let existing = read_existing(&root.join("workspace-selection.json"))
        .map_err(RuntimeError::workspace_selection)?;
    let committed = existing.is_some();
    let config = existing.unwrap_or_default();
    let path = role_path(root, config.active);
    // Missing is allowed only before the first selection is committed.
    let path = match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound && !committed => path,
        Ok(_) if path.is_file() => path,
        _ => {
            return Err(RuntimeError::workspace_selection(
                "The selected workspace is missing. Open Atlas recovery or pass an explicit --index path.",
            ));
        }
    };
    Ok(ActiveSelection {
        config,
        committed,
        path,
    })
}

pub fn observe_workspace_selection() -> Result<Observation, String> {
    observe(&selection_path()?)
}

pub fn recover_original_workspace_selection(reviewed: &Observation) -> Result<Config, String> {
    recover_at(&selection_path()?, reviewed)
}

fn recover_at(path: &Path, reviewed: &Observation) -> Result<Config, String> {
    let _guard = lock_file(path)?;
    let current = observe(path)?;
    if current != *reviewed {
        return Err("The workspace selection changed. Review the recovery choices again.".into());
    }
    let mut config = match current {
        Observation::Valid { config } if config.pending.is_some() || config.returning.is_some() => {
            return Err(
                "Review the pending Atlas channel change before choosing a workspace.".into(),
            );
        }
        Observation::Valid { config } => {
            if let Some(root) = path.parent()
                && role_path(root, config.active).is_file()
            {
                return Err(
                    "The selected workspace is available again. Retry opening Atlas.".into(),
                );
            }
            *config
        }
        Observation::Missing | Observation::Malformed { .. } => Config::default(),
    };
    config.active = Role::Original;
    config.revision = config
        .revision
        .checked_add(1)
        .ok_or("Atlas config revision exhausted.")?;
    persist(path, &config)?;
    Ok(config)
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn read(path: &Path) -> Result<Config, String> {
    Ok(read_existing(path)?.unwrap_or_default())
}

fn read_existing(path: &Path) -> Result<Option<Config>, String> {
    match observe(path)? {
        Observation::Missing => Ok(None),
        Observation::Valid { config } => Ok(Some(*config)),
        Observation::Malformed { .. } => {
            Err("The workspace selection file contains invalid JSON.".into())
        }
    }
}

fn observe(path: &Path) -> Result<Observation, String> {
    let mut bytes = Vec::new();
    match File::open(path) {
        Ok(file) => file.take(65_537).read_to_end(&mut bytes).map_err(display)?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return match fs::symlink_metadata(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Observation::Missing),
                _ => Err("The workspace selection file cannot be read.".into()),
            };
        }
        Err(err) => return Err(display(err)),
    };
    if bytes.len() > 65_536 {
        return Err("The workspace selection is too large.".into());
    }
    let config: Config = match serde_json::from_slice(&bytes) {
        Ok(config) => config,
        Err(error) if error.is_syntax() || error.is_eof() => {
            return Ok(Observation::Malformed {
                sha256: format!("{:x}", Sha256::digest(&bytes)),
            });
        }
        Err(error) => return Err(display(error)),
    };
    if config.format != 2 {
        return Err("This Atlas build cannot read the workspace selection.".into());
    }
    Ok(Observation::Valid {
        config: Box::new(config),
    })
}

pub fn load_workspace_selection() -> Result<Config, String> {
    read(&selection_path()?)
}

fn lock_file(path: &Path) -> Result<File, String> {
    let parent = path.parent().ok_or("Atlas config has no directory.")?;
    fs::create_dir_all(parent).map_err(display)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(display)?;
    file.try_lock()
        .map_err(|_| "Another Atlas process is changing the workspace selection.")?;
    Ok(file)
}

fn persist(path: &Path, config: &Config) -> Result<(), String> {
    let parent = path.parent().ok_or("Atlas config has no directory.")?;
    let mut staged = tempfile::NamedTempFile::new_in(parent).map_err(display)?;
    serde_json::to_writer(&mut staged, config).map_err(display)?;
    staged.flush().map_err(display)?;
    staged.as_file().sync_all().map_err(display)?;
    staged.persist(path).map_err(display)?;
    #[cfg(unix)]
    File::open(parent)
        .and_then(|file| file.sync_all())
        .map_err(display)?;
    Ok(())
}

pub fn save_workspace_selection(config: &mut Config) -> Result<(), String> {
    save_at(&selection_path()?, config)
}

fn save_at(path: &Path, config: &mut Config) -> Result<(), String> {
    if config.format != 2 {
        return Err("This Atlas build cannot save that workspace selection.".into());
    }
    let _guard = lock_file(path)?;
    if read(path)?.revision != config.revision {
        return Err("The workspace selection changed. Open Updates and try again.".into());
    }
    config.revision = config
        .revision
        .checked_add(1)
        .ok_or("Atlas config revision exhausted.")?;
    persist(path, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_desktop_protocol::workspace_selection::{ReturnChoice, Waiting};

    fn expect_failure(error: impl std::fmt::Display, reason: &str) {
        assert!(
            error.to_string().contains(reason),
            "expected {reason:?}, got {error}"
        );
    }

    #[test]
    fn shared_selection_survives_restart_and_refuses_stale_writes() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace-selection.json");
        assert_eq!(
            selected_workspace(directory.path()).unwrap(),
            directory.path().join("workspace.sqlite")
        );
        let mut config = read(&path).unwrap();
        let mut stale = config.clone();
        let separate = directory.path().join("separate-workspace.sqlite");
        File::create(&separate).unwrap();
        config.active = Role::Separate;
        config.returning = Some(ReturnChoice {
            workspace: Role::Original,
            updates: Waiting::Hold,
        });
        save_at(&path, &mut config).unwrap();
        assert_eq!(read(&path).unwrap(), config);
        assert_eq!(selected_workspace(directory.path()).unwrap(), separate);
        expect_failure(
            save_at(&path, &mut stale).unwrap_err(),
            "workspace selection changed",
        );
        assert_eq!(read(&path).unwrap(), config);
        fs::remove_file(&separate).unwrap();
        expect_failure(
            selected_workspace(directory.path()).unwrap_err(),
            "selected workspace is missing",
        );
        assert!(!directory.path().join("workspace.sqlite").exists());
    }

    #[test]
    fn unreadable_selection_never_falls_back_to_original() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace-selection.json");
        File::create(directory.path().join("workspace.sqlite")).unwrap();
        fs::write(&path, b"not json").unwrap();
        expect_failure(
            selected_workspace(directory.path()).unwrap_err(),
            "contains invalid JSON",
        );
        let config = Config {
            format: 99,
            ..Config::default()
        };
        persist(&path, &config).unwrap();
        expect_failure(
            selected_workspace(directory.path()).unwrap_err(),
            "cannot read the workspace selection",
        );
        #[cfg(unix)]
        {
            fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink(directory.path().join("deleted-config.json"), &path)
                .unwrap();
            expect_failure(
                selected_workspace(directory.path()).unwrap_err(),
                "cannot be read",
            );
        }
    }

    #[test]
    fn original_recovery_cannot_replace_a_pending_channel_transition() {
        use atlas_desktop_protocol::workspace_selection::{Admission, Build, Transition};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace-selection.json");
        let build = Build {
            version: "1".into(),
            tag: "stable".into(),
            commit: "abc".into(),
        };
        let config = Config {
            pending: Some(Transition {
                before: build.clone(),
                target: build,
                admission: Admission {
                    role: Role::Original,
                    workspace: dir.path().join("workspace.sqlite"),
                    key: None,
                    schema: None,
                    file_id: None,
                },
                returning_to_stable: false,
                initialization_key: None,
                previous_resumed: false,
            }),
            ..Config::default()
        };
        persist(&path, &config).unwrap();
        expect_failure(
            recover_at(&path, &observe(&path).unwrap()).unwrap_err(),
            "pending Atlas channel change",
        );
        assert_eq!(read(&path).unwrap(), config);
    }

    #[test]
    fn original_recovery_compares_the_reviewed_file_inside_the_selection_lock() {
        use std::sync::mpsc;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace-selection.json");
        let missing = observe(&path).unwrap();
        assert_eq!(missing, Observation::Missing);
        let changed = Config {
            active: Role::Separate,
            ..Config::default()
        };
        persist(&path, &changed).unwrap();
        let lock = lock_file(&path).unwrap();
        expect_failure(
            recover_at(&path, &missing).unwrap_err(),
            "Another Atlas process",
        );
        drop(lock);
        expect_failure(
            recover_at(&path, &missing).unwrap_err(),
            "workspace selection changed",
        );
        std::thread::scope(|scope| {
            let (observed, ready) = mpsc::channel();
            let (updated, resume) = mpsc::channel();
            let file = &path;
            let worker = scope.spawn(move || {
                let reviewed = observe(file).unwrap();
                observed.send(()).unwrap();
                resume.recv().unwrap();
                recover_at(file, &reviewed)
            });
            ready.recv().unwrap();
            let returning = Config {
                returning: Some(ReturnChoice {
                    workspace: Role::Separate,
                    updates: Waiting::Continue,
                }),
                ..changed.clone()
            };
            persist(&path, &returning).unwrap();
            updated.send(()).unwrap();
            expect_failure(
                worker.join().unwrap().unwrap_err(),
                "workspace selection changed",
            );
            expect_failure(
                recover_at(&path, &observe(&path).unwrap()).unwrap_err(),
                "pending Atlas channel change",
            );
            assert_eq!(read(&path).unwrap(), returning);
        });
        persist(&path, &changed).unwrap();
        let reviewed = observe(&path).unwrap();
        let separate = role_path(dir.path(), Role::Separate);
        File::create(&separate).unwrap();
        expect_failure(
            recover_at(&path, &reviewed).unwrap_err(),
            "workspace is available again",
        );
        assert_eq!(read(&path).unwrap(), changed);
        fs::remove_file(&separate).unwrap();
        let repaired = recover_at(&path, &observe(&path).unwrap()).unwrap();
        assert_eq!(repaired.active, Role::Original);
        assert_eq!(repaired.revision, 1);
    }

    #[test]
    fn only_the_exact_bounded_malformed_selection_can_be_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace-selection.json");
        fs::write(&path, b"broken").unwrap();
        let reviewed = observe(&path).unwrap();
        assert!(matches!(reviewed, Observation::Malformed { .. }));
        fs::write(&path, b"edited").unwrap();
        expect_failure(
            recover_at(&path, &reviewed).unwrap_err(),
            "workspace selection changed",
        );
        let repaired = recover_at(&path, &observe(&path).unwrap()).unwrap();
        assert_eq!(repaired, read(&path).unwrap());
        assert_eq!(repaired.revision, 1);
        let mut future = serde_json::to_value(Config::default()).unwrap();
        future["future"] = true.into();
        for (bytes, reason) in [
            (vec![0; 65537], "too large"),
            (br#"{"format":99}"#.to_vec(), "missing field"),
            (
                serde_json::to_vec(&Config {
                    format: 99,
                    ..Config::default()
                })
                .unwrap(),
                "cannot read the workspace selection",
            ),
            (br#"{"format":2,"future":true}"#.to_vec(), "unknown field"),
            (serde_json::to_vec(&future).unwrap(), "unknown field"),
        ] {
            fs::write(&path, &bytes).unwrap();
            let error = observe(&path).unwrap_err();
            assert!(error.contains(reason), "{error}");
            assert_eq!(recover_at(&path, &reviewed).unwrap_err(), error);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(observe(&path).is_err());
        assert!(recover_at(&path, &reviewed).is_err());
    }
}
