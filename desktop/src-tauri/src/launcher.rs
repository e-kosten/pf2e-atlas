//! The desktop owns one foreground CLI lease. The workspace service itself
//! may outlive this lease when another client is still connected.
use std::sync::atomic::Ordering;

use atlas_desktop_protocol::{SetupStage, WorkspaceStatus};
use tauri::{AppHandle, Manager};

use crate::{
    Desktop, lock,
    process::{self, Launcher},
    run_on_main, show_launcher_recovery, updates, verified_url, workspace_switch,
};

const STOPPED: &str = "The Atlas launcher closed while opening the workspace.";
const CHANGED: &str = "The workspace connection changed. Try the update again.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Attempt(u64);

enum State<L> {
    Empty,
    Starting,
    Running(L),
    Installing { launcher: L, exited: bool },
    Closed,
}

/// Readers can inspect readiness while holding the existing desktop lock.
/// Only this module can grant, retire or replace its process lease.
pub(super) struct Slot<L = Launcher> {
    attempt: Attempt,
    state: State<L>,
}

impl<L> Default for Slot<L> {
    fn default() -> Self {
        Self {
            attempt: Attempt(0),
            state: State::Empty,
        }
    }
}

impl<L> Slot<L> {
    pub(super) fn as_ref(&self) -> Option<&L> {
        match &self.state {
            State::Running(launcher) | State::Installing { launcher, .. } => Some(launcher),
            _ => None,
        }
    }

    pub(super) fn is_some(&self) -> bool {
        self.as_ref().is_some()
    }

    fn begin(&mut self) -> Result<Option<Attempt>, String> {
        match self.state {
            State::Running(_) => return Ok(None),
            State::Starting | State::Installing { .. } => {
                return Err("Atlas is already working.".into());
            }
            State::Closed => return Err(STOPPED.into()),
            State::Empty => {}
        }
        self.attempt.0 += 1;
        self.state = State::Starting;
        Ok(Some(self.attempt))
    }

    fn starting(&self, attempt: Attempt) -> bool {
        self.attempt == attempt && matches!(self.state, State::Starting)
    }

    fn cancel(&mut self, attempt: Attempt) {
        if self.starting(attempt) {
            self.state = State::Empty;
        }
    }

    fn publish(&mut self, attempt: Attempt, launcher: L) -> Result<(), L> {
        if !self.starting(attempt) {
            return Err(launcher);
        }
        self.state = State::Running(launcher);
        Ok(())
    }

    fn take(&mut self) -> Option<L> {
        match std::mem::replace(&mut self.state, State::Empty) {
            State::Running(launcher) => Some(launcher),
            other => {
                self.state = other;
                None
            }
        }
    }

    fn begin_install(&mut self) -> Result<(), String> {
        let launcher = self.take().ok_or(CHANGED)?;
        self.state = State::Installing {
            launcher,
            exited: false,
        };
        Ok(())
    }

    /// Defer an exit while the CLI persists the pending workspace switch.
    /// On failure keep the original lease unless it actually exited.
    fn finish_install(&mut self, saved: bool) -> Option<L> {
        match std::mem::replace(&mut self.state, State::Empty) {
            State::Installing { launcher, exited } if saved || exited => Some(launcher),
            State::Installing { launcher, .. } => {
                self.state = State::Running(launcher);
                None
            }
            other => {
                self.state = other;
                None
            }
        }
    }

    fn exited(&mut self, attempt: Attempt, matches_pid: impl FnOnce(&L) -> bool) -> Option<L> {
        if self.attempt != attempt || !self.as_ref().is_some_and(matches_pid) {
            return None;
        }
        if let State::Installing { exited, .. } = &mut self.state {
            *exited = true;
            return None;
        }
        self.take()
    }

    fn close(&mut self) -> Option<L> {
        match std::mem::replace(&mut self.state, State::Closed) {
            State::Running(launcher) | State::Installing { launcher, .. } => Some(launcher),
            _ => None,
        }
    }
}

impl Desktop {
    /// The caller owns the desktop operation. Hold the slot only to claim or
    /// publish a lease, never across a CLI invocation, pipe close or child wait.
    pub(super) fn start_launcher(&self, app: &AppHandle) -> Result<(), String> {
        let Some(attempt) = lock(&self.launcher).begin()? else {
            return Ok(());
        };
        let result = self.open_workspace(app, attempt);
        if result.is_err() {
            lock(&self.launcher).cancel(attempt);
        }
        result
    }

    fn open_workspace(&self, app: &AppHandle, attempt: Attempt) -> Result<(), String> {
        let probe = process::probe(app)?;
        if !matches!(
            probe.status,
            WorkspaceStatus::Ready | WorkspaceStatus::Browsable
        ) {
            return Err(probe.message);
        }
        let pending = workspace_switch::reserve_pending_launch(app, &probe.workspace)?;
        let handle = app.clone();
        let launcher = process::start(app, move |pid| {
            handle
                .state::<Desktop>()
                .launcher_exited(&handle, attempt, pid);
        })?;
        if launcher.ready.workspace != probe.workspace
            || verified_url(&launcher.ready.endpoint).is_err()
        {
            return Err("The local service is using a different workspace or address.".into());
        }
        let just_switched = pending.is_some();
        if let Some(pending) = pending {
            if self.quitting.load(Ordering::Acquire) || launcher.has_stopped() {
                return Err(STOPPED.into());
            }
            if let Err(error) = pending.finish(app) {
                let _ = launcher.release();
                return Err(error);
            }
        }
        {
            let mut slot = lock(&self.launcher);
            if self.quitting.load(Ordering::Acquire) || launcher.has_stopped() {
                return Err(STOPPED.into());
            }
            if let Err(rejected) = slot.publish(attempt, launcher) {
                drop(slot);
                drop(rejected);
                return Err(STOPPED.into());
            }
            self.recovery.store(false, Ordering::Release);
        }
        if just_switched {
            updates::refresh(app);
        } else {
            updates::refresh_selection(app, updates::SelectionRefresh::Changed);
        }
        if probe.stage == Some(SetupStage::Resume) {
            self.staged_setup.offer_resume();
        }
        Ok(())
    }

    pub(super) fn take_for_upgrade(&self) -> Option<Launcher> {
        lock(&self.launcher).take()
    }

    pub(super) fn take_for_install(
        &self,
        app: &AppHandle,
        instance: &str,
        save_switch: impl FnOnce() -> Result<(), String>,
    ) -> Result<Launcher, String> {
        {
            let mut slot = lock(&self.launcher);
            if slot
                .as_ref()
                .is_none_or(|launcher| launcher.ready.instance != instance)
            {
                return Err(CHANGED.into());
            }
            slot.begin_install()?;
        }
        let saved = save_switch();
        let launcher = {
            let mut slot = lock(&self.launcher);
            let launcher = slot.finish_install(saved.is_ok());
            if saved.is_err() && launcher.is_some() {
                self.reset_after_exit();
            }
            launcher
        };
        if let Err(error) = saved {
            if launcher.is_some() {
                self.show_recovery(app);
            }
            return Err(error);
        }
        launcher.ok_or_else(|| CHANGED.into())
    }

    pub(super) fn close_launcher(&self) {
        let launcher = lock(&self.launcher).close();
        drop(launcher);
    }

    fn launcher_exited(&self, app: &AppHandle, attempt: Attempt, pid: u32) {
        let launcher = {
            let mut slot = lock(&self.launcher);
            let Some(launcher) = slot.exited(attempt, |launcher| launcher.pid == pid) else {
                return;
            };
            self.reset_after_exit();
            launcher
        };
        drop(launcher);
        self.show_recovery(app);
    }

    fn reset_after_exit(&self) {
        self.product_documents.clear();
        self.staged_setup.reset_reference();
        self.recovery.store(true, Ordering::Release);
    }

    fn show_recovery(&self, app: &AppHandle) {
        updates::clear_selection(app);
        if !self.quitting.load(Ordering::Acquire) {
            let _ = run_on_main(app, |app| {
                let desktop = app.state::<Desktop>();
                if !desktop.quitting.load(Ordering::Acquire)
                    && desktop.recovery.load(Ordering::Acquire)
                {
                    show_launcher_recovery(app);
                }
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct Lease {
        pid: u32,
        workspace: &'static str,
    }

    fn running() -> (Slot<Lease>, Attempt) {
        let mut slot = Slot::default();
        let attempt = slot.begin().unwrap().unwrap();
        slot.publish(
            attempt,
            Lease {
                pid: 7,
                workspace: "original",
            },
        )
        .unwrap();
        (slot, attempt)
    }

    #[test]
    fn startup_is_exclusive_and_failure_allows_retry() {
        let mut slot = Slot::default();
        let failed = slot.begin().unwrap().unwrap();
        assert!(slot.begin().is_err());
        assert!(slot.as_ref().is_none());
        slot.cancel(failed);
        let retry = slot.begin().unwrap().unwrap();
        slot.cancel(failed);
        assert!(slot.publish(failed, "stale").is_err());
        slot.publish(retry, "current").unwrap();
        assert!(slot.begin().unwrap().is_none());
        assert_eq!(slot.as_ref(), Some(&"current"));
    }

    #[test]
    fn old_exit_after_workspace_switch_cannot_take_the_replacement_even_if_pid_is_reused() {
        let (mut slot, original) = running();
        assert_eq!(slot.take().unwrap().workspace, "original");
        let replacement = slot.begin().unwrap().unwrap();
        slot.publish(
            replacement,
            Lease {
                pid: 7,
                workspace: "new",
            },
        )
        .unwrap();
        assert!(slot.exited(original, |l| l.pid == 7).is_none());
        assert!(slot.exited(replacement, |l| l.pid == 8).is_none());
        assert_eq!(
            slot.exited(replacement, |l| l.pid == 7).unwrap().workspace,
            "new"
        );
        assert!(slot.begin().unwrap().is_some());
    }

    #[test]
    fn install_saves_before_release_and_recovers_a_deferred_exit_exactly_once() {
        let (mut slot, original) = running();
        slot.begin_install().unwrap();
        assert!(slot.begin().is_err());
        assert!(slot.finish_install(false).is_none());
        assert_eq!(slot.as_ref().unwrap().workspace, "original");
        slot.begin_install().unwrap();
        assert!(slot.exited(original, |l| l.pid == 7).is_none());
        assert_eq!(slot.finish_install(false).unwrap().pid, 7);
        assert!(slot.exited(original, |l| l.pid == 7).is_none());
        assert!(slot.as_ref().is_none());

        let (mut slot, original) = running();
        slot.begin_install().unwrap();
        assert_eq!(slot.finish_install(true).unwrap().pid, 7);
        assert!(slot.exited(original, |l| l.pid == 7).is_none());
        assert!(slot.begin().unwrap().is_some());
    }

    #[test]
    fn quit_releases_the_current_lease_or_rejects_pending_readiness() {
        let (mut slot, original) = running();
        assert_eq!(slot.close().unwrap().pid, 7);
        assert!(slot.exited(original, |l| l.pid == 7).is_none());
        assert!(slot.begin().is_err());

        let mut starting = Slot::default();
        let attempt = starting.begin().unwrap().unwrap();
        assert!(starting.close().is_none());
        assert_eq!(starting.publish(attempt, "too late"), Err("too late"));
        starting.cancel(attempt);
        assert!(starting.begin().is_err());
    }
}
