use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::{Desktop, display, lock, process};

pub(crate) use atlas_desktop_protocol::workspace_selection::{
    Admission, Build, Config, Observation, ReturnChoice, Role, Transition, Waiting,
};

pub(crate) fn new_transition(
    before: Build,
    target: Build,
    admission: Admission,
    returning_to_stable: bool,
) -> Result<Transition, String> {
    let initialization_key = if admission.key.is_none() {
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).map_err(display)?;
        Some(format!("{:032x}", u128::from_be_bytes(id)))
    } else {
        None
    };
    Ok(Transition {
        before,
        target,
        admission,
        returning_to_stable,
        initialization_key,
        previous_resumed: false,
    })
}

struct RecoveryLaunch {
    config: Config,
    admission: Admission,
}

struct RouteState {
    review: Option<(String, Observation)>,
    index: Result<Option<PathBuf>, String>,
    recovery: Option<RecoveryLaunch>,
}

pub(crate) struct Route(Mutex<RouteState>);

impl Default for Route {
    fn default() -> Self {
        Self(Mutex::new(RouteState {
            review: None,
            index: Ok(None),
            recovery: None,
        }))
    }
}

impl Route {
    pub(crate) fn index(&self) -> Result<Option<PathBuf>, String> {
        lock(&self.0).index.clone()
    }

    pub(crate) fn recovery_admission(&self, config: &Config) -> Result<Option<Admission>, String> {
        lock(&self.0)
            .recovery
            .as_ref()
            .map(|recovery| {
                if recovery.config != *config {
                    return Err(CHANGED_WORKSPACE.into());
                }
                Ok(recovery.admission.clone())
            })
            .transpose()
    }

    /// Only a failed route may be re-admitted. Never replace a running
    /// session's pinned path with a newer selection during inspection.
    fn retry_selection(
        &self,
        observe: impl Fn() -> Result<Observation, String>,
        admit: impl FnOnce() -> Result<Option<PathBuf>, String>,
    ) -> (Option<String>, Option<String>) {
        let before = observe().ok();
        let index = admit();
        let error = index.as_ref().err().cloned();
        if error.is_none() {
            self.set_index(index);
            return (None, None);
        }
        let stable = before.filter(|prior| observe().as_ref() == Ok(prior));
        let mut route = lock(&self.0);
        route.index = index;
        if stable.as_ref() != route.review.as_ref().map(|(_, observation)| observation) {
            route.review = None
        }
        let token = stable.and_then(|observation| Self::review_original(&mut route, observation));
        (error, token)
    }

    fn review_original(route: &mut RouteState, observation: Observation) -> Option<String> {
        if matches!(&observation, Observation::Valid {config} if config.pending.is_some() || config.returning.is_some())
        {
            return None;
        }
        if let Some((token, reviewed)) = &route.review
            && reviewed == &observation
        {
            return Some(token.clone());
        }
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).ok()?;
        let token = format!("{:032x}", u128::from_be_bytes(id));
        route.review = Some((token.clone(), observation));
        Some(token)
    }

    fn set_index(&self, index: Result<Option<PathBuf>, String>) {
        *lock(&self.0) = RouteState {
            review: None,
            index,
            recovery: None,
        };
    }
}

pub(crate) fn load(_app: &AppHandle) -> Result<Config, String> {
    process::load_workspace_selection()
}
pub(crate) fn save(_app: &AppHandle, config: &mut Config) -> Result<(), String> {
    process::save_workspace_selection(config)
}

pub(crate) const CHANGED_WORKSPACE: &str = "The default workspace changed in another Atlas app. Close and reopen this app before changing channels or installing updates.";

pub(crate) fn running_role(
    pinned: &Path,
    selection: &atlas_desktop_protocol::workspace_selection::SelectionSnapshot,
) -> Result<Role, String> {
    let mut matching = selection
        .workspaces
        .iter()
        .filter(|workspace| workspace.path == pinned);
    let role = matching
        .next()
        .ok_or("The running Atlas workspace is not a managed workspace.")?
        .role;
    if matching.next().is_some() {
        return Err("The two managed workspaces point to the same file.".into());
    }
    Ok(role)
}

pub(crate) fn load_current(app: &AppHandle) -> Result<Config, String> {
    let selection = process::workspace_selection_snapshot()?;
    let pinned = app
        .state::<Desktop>()
        .workspace_route
        .index()?
        .ok_or("Atlas has no running workspace.")?;
    if running_role(&pinned, &selection)? != selection.config.active {
        return Err(CHANGED_WORKSPACE.into());
    }
    Ok(selection.config)
}

fn startup(app: &AppHandle, installed: Option<&Build>) -> Result<Option<PathBuf>, String> {
    let selection = process::active_selection();
    let mut config = match &selection {
        Ok(active) => active.config.clone(),
        // A pending target can still be admitted if the previous copy disappeared.
        Err(_) => load(app)?,
    };
    if config.pending.is_none()
        && config.returning.is_some()
        && installed.is_some_and(|build| build.tag.starts_with("release/"))
    {
        config.returning = None;
        save(app, &mut config)?;
        return Ok(Some(process::active_selection()?.path));
    }
    if let Some(mut pending) = config.pending.clone() {
        if installed == Some(&pending.target) {
            let ledger: Value = process::migration_ledger()?;
            if let Some(key) = &pending.initialization_key {
                let claimed = process::claim_transition(&pending.admission, &ledger, key)?;
                if claimed.workspace != pending.admission.workspace {
                    return Err("The selected workspace path changed before initialization.".into());
                }
                pending.admission = claimed;
                pending.initialization_key = None;
                config.pending = Some(pending.clone());
                save(app, &mut config)?;
            }
            let reservation = process::reserve_transition(pending.admission.role, &ledger)?;
            if reservation.admission.workspace != pending.admission.workspace
                || reservation.admission.key != pending.admission.key
                || reservation.admission.file_id != pending.admission.file_id
            {
                return Err("The workspace changed while Atlas was installing. Choose which workspace to open.".into());
            }
            return Ok(Some(reservation.admission.workspace.clone()));
        }
        if installed != Some(&pending.before) {
            return Err("Atlas found an unfinished switch from a different build. Choose which workspace to open.".into());
        }
        if !pending.previous_resumed {
            return Err("A channel switch is still pending. Close the installer before resuming your previous workspace.".into());
        }
    }
    Ok(Some(selection?.path))
}

pub(crate) struct PendingLaunch {
    config: Config,
    _reservation: process::TransitionReservation,
}

impl PendingLaunch {
    pub(crate) fn finish(mut self, app: &AppHandle) -> Result<(), String> {
        save(app, &mut self.config)?;
        lock(&app.state::<Desktop>().workspace_route.0).recovery = None;
        Ok(())
    }
}

pub(crate) fn reserve_pending_launch(
    app: &AppHandle,
    probe: &Path,
) -> Result<Option<PendingLaunch>, String> {
    let mut config = load(app)?;
    let desktop = app.state::<Desktop>();
    {
        let route = lock(&desktop.workspace_route.0);
        if let Some(recovery) = &route.recovery {
            if recovery.config != config {
                return Err(CHANGED_WORKSPACE.into());
            }
            let reservation = reserve_recovery(recovery.admission.role)?;
            if reservation.admission.workspace != probe
                || reservation.admission.workspace != recovery.admission.workspace
                || reservation.admission.key != recovery.admission.key
                || reservation.admission.file_id != recovery.admission.file_id
            {
                return Err("The recovered workspace changed before Atlas could open it.".into());
            }
            config.active = recovery.admission.role;
            config.pending = None;
            if crate::updates::installed_build()
                .is_some_and(|build| build.tag.starts_with("release/"))
            {
                config.returning = None;
            }
            return Ok(Some(PendingLaunch {
                config,
                _reservation: reservation,
            }));
        }
    }
    let Some(pending) = config.pending.clone() else {
        return Ok(None);
    };
    let installed = crate::updates::installed_build();
    if installed.as_ref() == Some(&pending.before) && pending.previous_resumed {
        return Ok(None);
    }
    if installed.as_ref() != Some(&pending.target) {
        return Err("This Atlas build does not match the pending switch.".into());
    }
    let ledger = process::migration_ledger()?;
    let reservation = process::reserve_transition(pending.admission.role, &ledger)?;
    let actual = &reservation.admission;
    if actual.workspace != probe
        || actual.workspace != pending.admission.workspace
        || (pending.admission.key.is_some()
            && (actual.key != pending.admission.key || actual.file_id != pending.admission.file_id))
    {
        return Err("The workspace changed before Atlas could finish switching.".into());
    }
    config.active = pending.admission.role;
    config.pending = None;
    if pending.returning_to_stable {
        config.returning = None;
    }
    Ok(Some(PendingLaunch {
        config,
        _reservation: reservation,
    }))
}

#[derive(Serialize)]
pub(crate) struct RecoveryInfo {
    revision: String,
    role: Role,
    previous_installed: bool,
}

pub(crate) fn recovery_info(app: &AppHandle) -> Option<RecoveryInfo> {
    let config = load(app).ok()?;
    let pending = config.pending?;
    Some(RecoveryInfo {
        revision: config.revision.to_string(),
        role: config.active,
        previous_installed: crate::updates::installed_build().as_ref() == Some(&pending.before),
    })
}

pub(crate) fn inspect_selection(
    app: &AppHandle,
) -> Result<(Option<String>, Option<String>), String> {
    let desktop = app.state::<Desktop>();
    let route = &desktop.workspace_route;
    if route.index().is_ok() {
        return Ok((None, None));
    }
    let _operation = desktop
        .operation
        .try_lock()
        .map_err(|_| "Atlas is already working.")?;
    if route.index().is_ok() {
        return Ok((None, None));
    }
    Ok(route.retry_selection(process::observe_selection, || {
        startup(app, crate::updates::installed_build().as_ref())
    }))
}

pub(crate) fn initialize(app: &AppHandle, installed: Option<&Build>) {
    app.state::<Desktop>()
        .workspace_route
        .set_index(startup(app, installed));
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum RecoveryAction {
    ResumePrevious {
        revision: String,
    },
    OpenSelected {
        revision: String,
    },
    OpenOriginal {
        revision: Option<String>,
        review: Option<String>,
    },
}

fn reserve_recovery(role: Role) -> Result<process::TransitionReservation, String> {
    let ledger = process::migration_ledger()?;
    let reservation = process::reserve_transition(role, &ledger).map_err(|error| {
        format!(
            "{error} See the Atlas installation guide for compatible builds and workspace recovery."
        )
    })?;
    if reservation.admission.key.is_none() || reservation.admission.file_id.is_none() {
        return Err(
            "The selected workspace is missing. Choose another copy or restore a workspace backup."
                .into(),
        );
    }
    Ok(reservation)
}

pub(crate) fn recover(app: &AppHandle, action: RecoveryAction) -> Result<(), String> {
    let route = &app.state::<Desktop>().workspace_route;
    let revision = match &action {
        RecoveryAction::ResumePrevious { revision } | RecoveryAction::OpenSelected { revision } => {
            Some(revision)
        }
        RecoveryAction::OpenOriginal { revision, .. } => revision.as_ref(),
    };
    if let Some(revision) = revision {
        let mut config = load(app)?;
        if config.revision.to_string() != *revision {
            return Err(CHANGED_WORKSPACE.into());
        }
        let pending = config
            .pending
            .as_ref()
            .ok_or("This channel switch is no longer pending.")?;
        let previous_installed =
            crate::updates::installed_build().as_ref() == Some(&pending.before);
        let role = match action {
            RecoveryAction::ResumePrevious { .. } if previous_installed => {
                let reservation = reserve_recovery(config.active)?;
                if let Some(pending) = &mut config.pending {
                    pending.previous_resumed = true;
                }
                save(app, &mut config)?;
                route.set_index(Ok(Some(reservation.admission.workspace.clone())));
                crate::updates::refresh(app);
                return Ok(());
            }
            RecoveryAction::OpenSelected { .. } if !previous_installed => config.active,
            RecoveryAction::OpenOriginal { .. } if !previous_installed => Role::Original,
            _ => {
                return Err(
                    "The installed Atlas build changed. Review the recovery options again.".into(),
                );
            }
        };
        let reservation = reserve_recovery(role).map_err(|error| {
            format!(
                "{error}\nPrevious build: Atlas {} (https://github.com/e-kosten/pf2e-atlas/releases/tag/{})",
                pending.before.version, pending.before.tag,
            )
        })?;
        *lock(&route.0) = RouteState {
            review: None,
            index: Ok(Some(reservation.admission.workspace.clone())),
            recovery: Some(RecoveryLaunch {
                config,
                admission: reservation.admission.clone(),
            }),
        };
        crate::updates::refresh_selection(app, crate::updates::SelectionRefresh::Changed);
        return Ok(());
    }

    let RecoveryAction::OpenOriginal {
        review: Some(token),
        ..
    } = action
    else {
        return Err(CHANGED_WORKSPACE.into());
    };
    let reviewed = lock(&route.0)
        .review
        .take()
        .filter(|(expected, _)| expected == &token)
        .map(|(_, observation)| observation)
        .ok_or(CHANGED_WORKSPACE)?;
    let reservation = reserve_recovery(Role::Original)?;
    process::recover_original_workspace_selection(reviewed)?;
    route.set_index(Ok(Some(reservation.admission.workspace.clone())));
    crate::updates::refresh(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_desktop_protocol::workspace_selection::{ManagedWorkspaceInfo, SelectionSnapshot};

    #[test]
    fn retry_binds_only_a_stable_failure_and_accepts_a_repaired_selection() {
        let route = Route::default();
        let failed = || Err("Missing".to_string());
        route.set_index(failed());
        let observation = || {
            Ok(Observation::Valid {
                config: Box::new(Config {
                    active: Role::Separate,
                    ..Config::default()
                }),
            })
        };
        let (error, token) = route.retry_selection(observation, failed);
        assert_eq!(error.as_deref(), Some("Missing"));
        assert!(token.is_some());
        assert_eq!(route.retry_selection(observation, failed), (error, token));
        let before = std::cell::Cell::new(true);
        let (_, token) = route.retry_selection(
            || {
                if before.replace(false) {
                    Ok(Observation::Missing)
                } else {
                    observation()
                }
            },
            failed,
        );
        assert!(token.is_none());
        assert!(lock(&route.0).review.is_none());
        let path = PathBuf::from("/Atlas/separate-workspace.sqlite");
        let outcome = route.retry_selection(observation, || Ok(Some(path.clone())));
        assert_eq!(outcome, (None, None));
        assert_eq!(route.index().unwrap(), Some(path));
        assert!(lock(&route.0).review.is_none());
    }
    #[test]
    fn running_workspace_is_pinned_when_another_app_changes_the_default() {
        let original = PathBuf::from("/Atlas/workspace.sqlite");
        let separate = PathBuf::from("/Atlas/separate-workspace.sqlite");
        let mut selection = SelectionSnapshot {
            config: Config {
                active: Role::Separate,
                ..Config::default()
            },
            workspaces: vec![
                ManagedWorkspaceInfo {
                    role: Role::Original,
                    path: original.clone(),
                    exists: true,
                },
                ManagedWorkspaceInfo {
                    role: Role::Separate,
                    path: separate,
                    exists: true,
                },
            ],
        };
        assert_eq!(running_role(&original, &selection).unwrap(), Role::Original);
        selection.workspaces[1].path.clone_from(&original);
        assert!(running_role(&original, &selection).is_err());
        assert!(running_role(Path::new("/Atlas/unknown.sqlite"), &selection).is_err());
    }
}
