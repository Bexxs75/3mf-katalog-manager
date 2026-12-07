//! Running jobs and their cancellation. Every job gets its own [`CancelToken`]; the engine request
//! of that job watches exactly this token (the line protocol cancels by request id, and each job
//! runs its own engine process), so cancelling one job never stops another.
//!
//! A job of a bridge connection starts only while the [`AccessGate`] lets that connection in; the
//! gate is asked under the registry's lock, so a revoke (gate closed first, then
//! [`JobRegistry::cancel_bridge`]) cancels every bridge job that got in before and refuses every
//! later one.
use crate::gate::AccessGate;
use crate::{lock, random_token};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Who started a job. The window has one job at a time (as before); a later bridge connection
/// gets its own owner, so its jobs neither block nor cancel the window's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    Ui,
    Bridge(u64),
}

/// Cancellation of one job. Clones share the flag.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    /// The flag itself, as the engine client's request options take it.
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(u64);

/// Why a job was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobRefused {
    /// The owner already runs a job and may run only one.
    Busy,
    /// The owner is a bridge connection whose access ended.
    Revoked,
}

#[derive(Default)]
struct Jobs {
    next: u64,
    running: HashMap<JobId, (Owner, CancelToken)>,
}

/// Running jobs. The default registry has a gate of its own that stays closed: it runs the
/// window's jobs only. The app gives it the bridge's gate ([`JobRegistry::new`]).
#[derive(Default, Clone)]
pub struct JobRegistry {
    inner: Arc<Mutex<Jobs>>,
    gate: AccessGate,
}

impl JobRegistry {
    pub fn new(gate: AccessGate) -> Self {
        Self {
            inner: Arc::default(),
            gate,
        }
    }

    /// Starts a job of `owner` unless that owner already runs one.
    pub fn begin_exclusive(&self, owner: Owner) -> Result<JobGuard, JobRefused> {
        self.start(owner, true)
    }

    /// Starts a job of `owner` next to its other jobs.
    pub fn begin(&self, owner: Owner) -> Result<JobGuard, JobRefused> {
        self.start(owner, false)
    }

    fn start(&self, owner: Owner, exclusive: bool) -> Result<JobGuard, JobRefused> {
        let mut jobs = lock(&self.inner);
        // Asked under the registry lock, see the module comment.
        if !self.gate.allows(owner) {
            return Err(JobRefused::Revoked);
        }
        if exclusive && jobs.running.values().any(|(o, _)| *o == owner) {
            return Err(JobRefused::Busy);
        }
        jobs.next += 1;
        let id = JobId(jobs.next);
        let token = CancelToken::default();
        jobs.running.insert(id, (owner, token.clone()));
        Ok(JobGuard {
            jobs: Arc::clone(&self.inner),
            id,
            token,
        })
    }

    /// Cancels this one job; false when it is not running (any more).
    pub fn cancel(&self, id: JobId) -> bool {
        let jobs = lock(&self.inner);
        jobs.running.get(&id).map(|(_, t)| t.cancel()).is_some()
    }

    /// Cancels every running job of `owner` (the window's cancel button); returns how many.
    pub fn cancel_owner(&self, owner: Owner) -> usize {
        let jobs = lock(&self.inner);
        jobs.running
            .values()
            .filter(|(o, _)| *o == owner)
            .map(|(_, t)| t.cancel())
            .count()
    }

    /// Cancels every running job of every bridge connection (access revoked); returns how many.
    pub fn cancel_bridge(&self) -> usize {
        let jobs = lock(&self.inner);
        jobs.running
            .values()
            .filter(|(o, _)| matches!(o, Owner::Bridge(_)))
            .map(|(_, t)| t.cancel())
            .count()
    }

    /// Whether job `id` still runs.
    pub fn is_running(&self, id: JobId) -> bool {
        lock(&self.inner).running.contains_key(&id)
    }

    /// Cancels every running job (the catalog they work for was replaced); returns how many.
    pub fn cancel_all(&self) -> usize {
        let jobs = lock(&self.inner);
        jobs.running.values().map(|(_, t)| t.cancel()).count()
    }

    pub fn running(&self) -> usize {
        lock(&self.inner).running.len()
    }
}

/// A folder of one job's own (the immutable copy of its input lives there): made new below
/// `parent` with a random name, never an existing folder, and removed with everything in it when
/// dropped, that is when the job ends, however it ends.
///
/// `parent` is made or checked private ([`crate::workspace::ensure_private_dir`]), the folder is
/// made 0700 and holds a locked owner file while the job runs, so a crash leaves a folder that
/// [`crate::workspace::sweep_orphan_jobs`] recognises as nobody's.
pub struct JobDir {
    path: PathBuf,
    /// The locked owner file; released (closed) before the folder is removed.
    owner: Option<std::fs::File>,
}

impl JobDir {
    pub fn create(parent: &Path) -> std::io::Result<Self> {
        crate::workspace::ensure_private_dir(parent)?;
        let name = random_token().map_err(std::io::Error::other)?;
        let path = parent.join(name);
        // Not recursive: an existing folder is never adopted (and later deleted).
        crate::workspace::create_private_dir(&path)?;
        match crate::workspace::claim_job_dir(&path) {
            Ok(owner) => Ok(Self {
                path,
                owner: Some(owner),
            }),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&path);
                Err(e)
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl std::fmt::Debug for JobDir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JobDir")
    }
}

impl Drop for JobDir {
    fn drop(&mut self) {
        // Closed first: Windows does not delete a file that is still open.
        drop(self.owner.take());
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A running job; it ends when the guard is dropped, however the job ends.
pub struct JobGuard {
    jobs: Arc<Mutex<Jobs>>,
    id: JobId,
    token: CancelToken,
}

impl JobGuard {
    pub fn id(&self) -> JobId {
        self.id
    }
    pub fn token(&self) -> &CancelToken {
        &self.token
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        lock(&self.jobs).running.remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry whose gate is open with live connections `Owner::Bridge(1)` to `(3)`.
    fn gated() -> (JobRegistry, AccessGate) {
        let gate = AccessGate::default();
        gate.open();
        for _ in 0..3 {
            gate.admit().unwrap();
        }
        (JobRegistry::new(gate.clone()), gate)
    }

    #[test]
    fn the_default_registry_runs_window_jobs_only() {
        let jobs = JobRegistry::default();
        assert!(jobs.begin_exclusive(Owner::Ui).is_ok());
        assert_eq!(
            jobs.begin(Owner::Bridge(1)).err(),
            Some(JobRefused::Revoked)
        );
    }

    #[test]
    fn a_revoked_connection_starts_nothing_and_cancel_bridge_spares_the_window() {
        let (jobs, gate) = gated();
        let ui = jobs.begin_exclusive(Owner::Ui).unwrap();
        let bridge = jobs.begin(Owner::Bridge(1)).unwrap();
        gate.close();
        assert_eq!(
            jobs.begin(Owner::Bridge(2)).err(),
            Some(JobRefused::Revoked)
        );
        assert_eq!(jobs.cancel_bridge(), 1);
        assert!(bridge.token().is_cancelled() && !ui.token().is_cancelled());
        assert!(jobs.is_running(bridge.id()));
        let id = bridge.id();
        drop(bridge);
        assert!(!jobs.is_running(id));
    }

    #[test]
    fn one_window_job_at_a_time_and_free_again_after_the_end() {
        let (jobs, _gate) = gated();
        let first = jobs.begin_exclusive(Owner::Ui).unwrap();
        assert_eq!(
            jobs.begin_exclusive(Owner::Ui).err(),
            Some(JobRefused::Busy)
        );
        let bridge = jobs.begin_exclusive(Owner::Bridge(1)).unwrap();
        assert_eq!(jobs.running(), 2);
        drop(first);
        assert!(jobs.begin_exclusive(Owner::Ui).is_ok());
        drop(bridge);
    }

    #[test]
    fn cancel_hits_only_the_named_job_and_ended_jobs_are_unknown() {
        let (jobs, _gate) = gated();
        let a = jobs.begin(Owner::Bridge(1)).unwrap();
        let b = jobs.begin(Owner::Bridge(1)).unwrap();
        let ui = jobs.begin_exclusive(Owner::Ui).unwrap();
        assert!(jobs.cancel(a.id()));
        assert!(a.token().is_cancelled());
        assert!(!b.token().is_cancelled());
        assert!(!ui.token().is_cancelled());
        assert_eq!(jobs.cancel_owner(Owner::Ui), 1);
        assert!(ui.token().is_cancelled());
        assert!(!b.token().is_cancelled());
        let id = a.id();
        drop(a);
        assert!(!jobs.cancel(id));
    }

    #[test]
    fn a_job_folder_is_new_and_goes_away_with_the_job() {
        let parent = std::env::temp_dir().join(format!(
            "splitter-session-jobdir-{}",
            random_token().unwrap()
        ));
        let a = JobDir::create(&parent).unwrap();
        let b = JobDir::create(&parent).unwrap();
        assert_ne!(a.path(), b.path());
        assert!(a.path().is_dir() && a.path().starts_with(&parent));
        assert!(a.path().join(crate::workspace::OWNER_FILE).is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&parent), 0o700);
            assert_eq!(mode(a.path()), 0o700);
            assert_eq!(mode(&a.path().join(crate::workspace::OWNER_FILE)), 0o600);
        }
        std::fs::write(a.path().join("input-0.3mf"), b"copy").unwrap();
        let kept = a.path().to_path_buf();
        drop(a);
        assert!(!kept.exists(), "removed with its content");
        assert!(b.path().is_dir(), "the other job's folder stays");
        drop(b);
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(), 0);
        std::fs::remove_dir(&parent).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_job_folder_below_a_linked_parent_is_refused() {
        let base = std::env::temp_dir().join(format!(
            "splitter-session-jobdir-link-{}",
            random_token().unwrap()
        ));
        let real = base.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = base.join("jobs");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let refused = JobDir::create(&link).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            std::fs::read_dir(&real).unwrap().count(),
            0,
            "nothing made behind the link"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn cancel_all_reaches_every_owner() {
        let (jobs, _gate) = gated();
        let ui = jobs.begin_exclusive(Owner::Ui).unwrap();
        let bridge = jobs.begin(Owner::Bridge(3)).unwrap();
        assert_eq!(jobs.cancel_all(), 2);
        assert!(ui.token().is_cancelled() && bridge.token().is_cancelled());
    }

    #[test]
    fn a_new_job_starts_uncancelled_even_after_a_cancel_of_the_previous_one() {
        // The old global flag had to be reset at every start; a fresh token needs no reset.
        let jobs = JobRegistry::default();
        let first = jobs.begin_exclusive(Owner::Ui).unwrap();
        jobs.cancel_owner(Owner::Ui);
        drop(first);
        let second = jobs.begin_exclusive(Owner::Ui).unwrap();
        assert!(!second.token().is_cancelled());
        assert!(!second.token().flag().load(Ordering::SeqCst));
    }
}
