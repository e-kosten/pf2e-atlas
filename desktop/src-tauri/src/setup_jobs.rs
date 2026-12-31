//! Desktop ownership of the active setup child and its cancellation.
use std::{
    process::ChildStdin,
    sync::{Arc, Mutex},
};

use crate::{bootstrap_jobs::Attempt, lock};

#[derive(Clone, Copy)]
pub(crate) enum Identity {
    Ordinary(Attempt),
    Staged {
        job: usize,
        bootstrap: Option<Attempt>,
    },
}

#[derive(Clone, Copy)]
pub(crate) enum CancelBy {
    Bootstrap(Attempt),
    Staged(usize),
}

impl Identity {
    fn matches(self, request: CancelBy) -> bool {
        match (self, request) {
            (Self::Ordinary(owner), CancelBy::Bootstrap(attempt))
            | (
                Self::Staged {
                    bootstrap: Some(owner),
                    ..
                },
                CancelBy::Bootstrap(attempt),
            ) => owner == attempt,
            (Self::Staged { job, .. }, CancelBy::Staged(expected)) => job == expected,
            _ => false,
        }
    }
}

pub(crate) enum Cancellation {
    Rejected,
    Accepted,
    Staged(usize),
}

#[derive(Default)]
struct State {
    next: u64,
    active: Option<Active>,
    finished_staged: Option<Identity>,
    closed: bool,
}

struct Active {
    token: u64,
    identity: Identity,
    cancelled: bool,
    child_done: bool,
    pipe: Option<ChildStdin>,
}

#[derive(Default)]
pub(crate) struct SetupJobs(Arc<Mutex<State>>);

impl SetupJobs {
    pub(crate) fn active(&self) -> bool {
        lock(&self.0).active.is_some()
    }

    /// Call under the desktop operation gate.
    pub(crate) fn claim(&self, identity: Identity) -> Result<SetupJob, String> {
        let mut state = lock(&self.0);
        if state.closed || state.active.is_some() {
            return Err("Atlas is already working.".into());
        }
        state.next += 1;
        let token = state.next;
        if matches!(identity, Identity::Staged { .. }) {
            state.finished_staged = None;
        }
        state.active = Some(Active {
            token,
            identity,
            cancelled: false,
            child_done: false,
            pipe: None,
        });
        Ok(SetupJob {
            owner: Arc::clone(&self.0),
            token,
        })
    }

    pub(crate) fn running(&self, token: u64) -> bool {
        lock(&self.0)
            .active
            .as_ref()
            .is_some_and(|job| job.token == token && !job.cancelled && !job.child_done)
    }

    pub(crate) fn cancel(&self, request: CancelBy) -> Cancellation {
        let mut state = lock(&self.0);
        let Some(job) = state
            .active
            .as_mut()
            .filter(|job| job.identity.matches(request))
        else {
            return if state
                .finished_staged
                .is_some_and(|job| job.matches(request))
            {
                Cancellation::Accepted
            } else {
                Cancellation::Rejected
            };
        };
        if job.cancelled || job.child_done {
            return Cancellation::Accepted;
        }
        job.cancelled = true;
        job.pipe.take();
        match job.identity {
            Identity::Ordinary(_) => Cancellation::Accepted,
            Identity::Staged { job, .. } => Cancellation::Staged(job),
        }
    }

    pub(crate) fn shutdown(&self) {
        let mut state = lock(&self.0);
        state.closed = true;
        if let Some(job) = &mut state.active {
            job.cancelled = true;
            job.pipe.take();
        }
    }
}

pub(crate) struct SetupJob {
    owner: Arc<Mutex<State>>,
    token: u64,
}

impl SetupJob {
    pub(crate) fn token(&self) -> u64 {
        self.token
    }

    pub(crate) fn attach(&self, pipe: ChildStdin) {
        if let Some(job) = lock(&self.owner)
            .active
            .as_mut()
            .filter(|job| job.token == self.token && !job.cancelled && !job.child_done)
        {
            job.pipe = Some(pipe);
        }
    }

    pub(crate) fn finish_child(&self) -> bool {
        if let Some(job) = lock(&self.owner)
            .active
            .as_mut()
            .filter(|job| job.token == self.token)
        {
            job.child_done = true;
            job.pipe.take();
            return job.cancelled;
        }
        false
    }
}

impl Drop for SetupJob {
    fn drop(&mut self) {
        let mut state = lock(&self.owner);
        if let Some(job) = state.active.take_if(|job| job.token == self.token)
            && matches!(job.identity, Identity::Staged { .. })
        {
            state.finished_staged = Some(job.identity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_cancellation_uses_both_identities_and_cannot_cancel_a_later_job() {
        let owner = SetupJobs::default();
        let attempt = Attempt {
            generation: 3,
            id: 4,
        };
        let old = owner
            .claim(Identity::Staged {
                job: 5,
                bootstrap: Some(attempt),
            })
            .unwrap();
        let old_token = old.token();
        for stale in [
            Attempt {
                generation: 2,
                ..attempt
            },
            Attempt { id: 3, ..attempt },
        ] {
            assert!(matches!(
                owner.cancel(CancelBy::Bootstrap(stale)),
                Cancellation::Rejected
            ));
            assert!(owner.running(old_token));
        }
        assert!(owner.claim(Identity::Ordinary(attempt)).is_err());
        assert!(matches!(
            owner.cancel(CancelBy::Bootstrap(attempt)),
            Cancellation::Staged(5)
        ));
        assert!(matches!(
            owner.cancel(CancelBy::Staged(5)),
            Cancellation::Accepted
        ));
        assert!(!owner.running(old_token));
        assert!(old.finish_child());
        drop(old);

        let new = owner
            .claim(Identity::Staged {
                job: 6,
                bootstrap: None,
            })
            .unwrap();
        assert!(matches!(
            owner.cancel(CancelBy::Staged(5)),
            Cancellation::Rejected
        ));
        assert!(owner.running(new.token()));
        assert!(!owner.running(old_token));
        assert!(!new.finish_child());
        assert!(matches!(
            owner.cancel(CancelBy::Staged(6)),
            Cancellation::Accepted
        ));
        assert!(!new.finish_child());
    }

    #[test]
    fn shutdown_stops_progress_and_closes_admission_after_release() {
        let owner = SetupJobs::default();
        let attempt = Attempt {
            generation: 3,
            id: 4,
        };
        let job = owner.claim(Identity::Ordinary(attempt)).unwrap();
        owner.shutdown();
        assert!(!owner.running(job.token()));
        drop(job);
        assert!(!owner.active());
        assert!(owner.claim(Identity::Ordinary(attempt)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_closes_present_and_late_child_pipes() {
        use std::process::{Command, Stdio};

        for cancel_before_attachment in [false, true] {
            let owner = SetupJobs::default();
            let attempt = Attempt {
                generation: 3,
                id: 4,
            };
            let job = owner.claim(Identity::Ordinary(attempt)).unwrap();
            let mut child = Command::new("/bin/cat")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let cancel = || {
                assert!(matches!(
                    owner.cancel(CancelBy::Bootstrap(attempt)),
                    Cancellation::Accepted
                ))
            };
            if cancel_before_attachment {
                cancel();
            }
            job.attach(child.stdin.take().unwrap());
            if !cancel_before_attachment {
                assert!(lock(&owner.0).active.as_ref().unwrap().pipe.is_some());
                cancel();
            }
            assert!(lock(&owner.0).active.as_ref().unwrap().pipe.is_none());
            assert!(child.wait().unwrap().success());
        }
    }
}
