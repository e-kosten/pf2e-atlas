//! Admission checks shared by desktop setup commands on every CLI platform.
#[cfg(feature = "web")]
use atlas_desktop_protocol::workspace_selection::Role;
use atlas_runtime::{Workspace, workspace_file_id};
use std::{io, path::PathBuf};

pub(crate) fn verify_expected_workspace(workspace: &Workspace) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Expected {
        workspace: PathBuf,
        key: Option<String>,
        file_id: Option<(u64, u64)>,
        selection_revision: Option<u64>,
    }
    let Ok(expected) = std::env::var("ATLAS_DESKTOP_EXPECTED_WORKSPACE") else {
        return Ok(());
    };
    let expected: Expected = serde_json::from_str(&expected).map_err(|error| error.to_string())?;
    let current = workspace.path();
    let changed = || {
        "The selected workspace changed after the switch. Choose which workspace to open."
            .to_owned()
    };
    if let Some(revision) = expected.selection_revision
        && atlas_runtime::load_workspace_selection()?.revision != revision
    {
        return Err(changed());
    }
    if current != expected.workspace {
        return Err(changed());
    }
    match (expected.key, expected.file_id) {
        (Some(key), Some(identity)) => {
            let ledger = atlas_runtime::desktop_migration_ledger();
            let (actual_key, _) = workspace
                .check_update_history(&ledger)
                .map_err(|error| error.to_string())?;
            if actual_key != key
                || workspace_file_id(current).map_err(|error| error.to_string())? != identity
            {
                return Err(changed());
            }
        }
        (None, None) => match std::fs::symlink_metadata(current) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(changed()),
        },
        _ => return Err(changed()),
    }
    Ok(())
}

#[cfg(feature = "web")]
pub(crate) fn is_managed_index(index: &std::path::Path) -> bool {
    [Role::Original, Role::Separate]
        .iter()
        .filter_map(|role| atlas_runtime::managed_workspace_path(*role).ok())
        .any(|expected| {
            expected == index || expected.canonicalize().is_ok_and(|path| path == index)
        })
}
