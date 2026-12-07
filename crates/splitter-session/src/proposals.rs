//! Proposals an AI handed in over the bridge, and what became of them.
//!
//! The AI can only submit, ask for the status of its own proposals and withdraw them. Approving is
//! a separate method ([`ProposalBook::approve`]) that only the app's own interface calls; the
//! bridge has no request that reaches it. A proposal belongs to the bridge connection that sent it:
//!
//! * [`ProposalBook::submit`] asks the [`AccessGate`] under the book's lock (as the registries do),
//!   so after a revoke no new proposal can appear.
//! * Revoking ([`ProposalBook::revoke_owner`], [`ProposalBook::revoke_bridge`]) drops every
//!   proposal of the connection that is not finished: pending and approved ones go away, the jobs
//!   of running ones are returned to be cancelled. A finished result stays for the user (it was
//!   approved in the app and only the app can save or discard it), but no AI can reach it any more.
//! * [`ProposalBook::start`] and [`ProposalBook::finish`] check the gate again: an approved
//!   proposal does not start, and a result is not published, once the connection's access ended.
//!
//! `P` is what the app keeps per proposal (the checked plan, the model it is for), `R` what a
//! finished run left (the pinned result session). Neither is ever shown to an AI by this module.
use crate::gate::{AccessGate, Revoked};
use crate::jobs::{JobId, Owner};
use crate::{lock, random_token};
use std::collections::HashMap;
use std::sync::Mutex;

/// Where a proposal stands. The status an AI may read; it names no value of the proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalState {
    /// Waiting for the user in the app.
    Pending,
    /// The user approved it; the run is about to start.
    Approved,
    Running,
    /// The run finished; the result waits in the app for the user to save or discard it.
    Done,
    /// The run failed or was refused right before it started (approval no longer valid).
    Failed,
    /// The user rejected it in the app.
    Rejected,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalError {
    /// No such proposal (or not one of this owner).
    Unknown,
    /// The proposal is not in the state the action needs.
    WrongState,
    /// The owner's access ended.
    Revoked,
    /// Too many open proposals.
    Full,
    NoRandomness,
}

impl From<Revoked> for ProposalError {
    fn from(_: Revoked) -> Self {
        Self::Revoked
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposalLimits {
    /// Open (not finished) proposals per connection.
    pub per_owner: usize,
    /// Entries of all kinds the book keeps.
    pub total: usize,
}

impl Default for ProposalLimits {
    fn default() -> Self {
        Self {
            per_owner: 8,
            total: 32,
        }
    }
}

struct Entry<P, R> {
    owner: Owner,
    state: ProposalState,
    /// Order of submission, for the list in the app.
    serial: u64,
    data: P,
    job: Option<JobId>,
    result: Option<R>,
    /// A machine-readable reason for `Failed`, never a value of the proposal.
    failure: Option<&'static str>,
    /// The user cancelled the approved run in the app before it started.
    cancelled: bool,
}

struct Book<P, R> {
    next: u64,
    entries: HashMap<String, Entry<P, R>>,
}

pub struct ProposalBook<P, R> {
    inner: Mutex<Book<P, R>>,
    gate: AccessGate,
    limits: ProposalLimits,
}

/// One row of the app's list.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalView<P> {
    pub id: String,
    pub state: ProposalState,
    pub data: P,
    pub failure: Option<&'static str>,
    /// The connection that sent it is still live.
    pub connected: bool,
}

fn is_open(state: ProposalState) -> bool {
    matches!(
        state,
        ProposalState::Pending | ProposalState::Approved | ProposalState::Running
    )
}

impl<P: Clone, R> ProposalBook<P, R> {
    pub fn new(gate: AccessGate, limits: ProposalLimits) -> Self {
        Self {
            inner: Mutex::new(Book {
                next: 0,
                entries: HashMap::new(),
            }),
            gate,
            limits,
        }
    }

    /// A new pending proposal of `owner`; returns its id (an opaque token).
    pub fn submit(&self, owner: Owner, data: P) -> Result<String, ProposalError> {
        let id = random_token().map_err(|_| ProposalError::NoRandomness)?;
        let mut book = lock(&self.inner);
        // Asked under the book's lock: a revoke closes the gate before it clears the book.
        self.gate.check(owner)?;
        let open = book
            .entries
            .values()
            .filter(|e| e.owner == owner && is_open(e.state))
            .count();
        if open >= self.limits.per_owner {
            return Err(ProposalError::Full);
        }
        if book.entries.len() >= self.limits.total {
            // Make room from rejected and failed entries only; results wait for the user.
            book.entries
                .retain(|_, e| !matches!(e.state, ProposalState::Rejected | ProposalState::Failed));
            if book.entries.len() >= self.limits.total {
                return Err(ProposalError::Full);
            }
        }
        book.next += 1;
        let serial = book.next;
        book.entries.insert(
            id.clone(),
            Entry {
                owner,
                state: ProposalState::Pending,
                serial,
                data,
                job: None,
                result: None,
                failure: None,
                cancelled: false,
            },
        );
        Ok(id)
    }

    /// The state of `owner`'s own proposal `id`, while the owner's access lasts.
    pub fn status(&self, owner: Owner, id: &str) -> Result<ProposalState, ProposalError> {
        let book = lock(&self.inner);
        self.gate.check(owner)?;
        book.entries
            .get(id)
            .filter(|e| e.owner == owner)
            .map(|e| e.state)
            .ok_or(ProposalError::Unknown)
    }

    /// `f` on the result of `owner`'s own finished proposal `id`.
    pub fn with_result<T>(
        &self,
        owner: Owner,
        id: &str,
        f: impl FnOnce(&R) -> T,
    ) -> Result<Option<T>, ProposalError> {
        let book = lock(&self.inner);
        self.gate.check(owner)?;
        let entry = book
            .entries
            .get(id)
            .filter(|e| e.owner == owner)
            .ok_or(ProposalError::Unknown)?;
        Ok(entry.result.as_ref().map(f))
    }

    /// The AI withdraws its own proposal: a pending or approved one goes away, a running one
    /// returns its job (to be cancelled; it ends as failed). Finished ones cannot be withdrawn.
    pub fn withdraw(&self, owner: Owner, id: &str) -> Result<Option<JobId>, ProposalError> {
        let mut book = lock(&self.inner);
        self.gate.check(owner)?;
        let entry = book
            .entries
            .get(id)
            .filter(|e| e.owner == owner)
            .ok_or(ProposalError::Unknown)?;
        match entry.state {
            ProposalState::Pending | ProposalState::Approved => {
                book.entries.remove(id);
                Ok(None)
            }
            ProposalState::Running => Ok(entry.job),
            _ => Err(ProposalError::WrongState),
        }
    }

    /// The user approved `id` in the app. Only a pending proposal of a live connection can be
    /// approved; returns its owner and data for the run.
    pub fn approve(&self, id: &str) -> Result<(Owner, P), ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get_mut(id).ok_or(ProposalError::Unknown)?;
        if entry.state != ProposalState::Pending {
            return Err(ProposalError::WrongState);
        }
        self.gate.check(entry.owner)?;
        entry.state = ProposalState::Approved;
        Ok((entry.owner, entry.data.clone()))
    }

    /// The user rejected `id` in the app (pending only).
    pub fn reject(&self, id: &str) -> Result<(), ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get_mut(id).ok_or(ProposalError::Unknown)?;
        if entry.state != ProposalState::Pending {
            return Err(ProposalError::WrongState);
        }
        entry.state = ProposalState::Rejected;
        Ok(())
    }

    /// The approved run of `id` starts as `job`. Refused (and the proposal dropped) when the
    /// owner's access ended since the approval.
    pub fn start(&self, id: &str, job: JobId) -> Result<(), ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get_mut(id).ok_or(ProposalError::Unknown)?;
        if entry.state != ProposalState::Approved || entry.cancelled {
            return Err(ProposalError::WrongState);
        }
        if !self.gate.allows(entry.owner) {
            book.entries.remove(id);
            return Err(ProposalError::Revoked);
        }
        entry.state = ProposalState::Running;
        entry.job = Some(job);
        Ok(())
    }

    /// The user cancelled the approved run of `id` in the app (the window's cancel button). A
    /// running proposal returns its job, to be cancelled (only that job: other runs of the window
    /// or of other connections go on); an approved one that has not started yet is marked, so
    /// [`Self::start`] refuses it. Nothing else can be cancelled this way.
    pub fn cancel_for_app(&self, id: &str) -> Result<Option<JobId>, ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get_mut(id).ok_or(ProposalError::Unknown)?;
        match entry.state {
            ProposalState::Running => Ok(entry.job),
            ProposalState::Approved => {
                entry.cancelled = true;
                Ok(None)
            }
            _ => Err(ProposalError::WrongState),
        }
    }

    /// The run of `id` ended. A result is published only while the owner's access lasts;
    /// otherwise it is handed back (for the caller to throw away) and the proposal is dropped.
    pub fn finish(
        &self,
        id: &str,
        outcome: Result<R, &'static str>,
    ) -> Result<(), FinishRefused<R>> {
        let mut book = lock(&self.inner);
        let Some(entry) = book.entries.get_mut(id) else {
            return Err(FinishRefused(outcome.ok()));
        };
        if !matches!(
            entry.state,
            ProposalState::Running | ProposalState::Approved
        ) {
            return Err(FinishRefused(outcome.ok()));
        }
        if !self.gate.allows(entry.owner) {
            book.entries.remove(id);
            return Err(FinishRefused(outcome.ok()));
        }
        entry.job = None;
        match outcome {
            Ok(result) => {
                entry.state = ProposalState::Done;
                entry.result = Some(result);
            }
            Err(reason) => {
                entry.state = ProposalState::Failed;
                entry.failure = Some(reason);
            }
        }
        Ok(())
    }

    /// The user is done with `id` in the app (result saved or discarded, rejection seen): the
    /// entry and its result go away. Only finished entries can be dismissed.
    pub fn dismiss(&self, id: &str) -> Result<Option<R>, ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get(id).ok_or(ProposalError::Unknown)?;
        if is_open(entry.state) {
            return Err(ProposalError::WrongState);
        }
        Ok(book.entries.remove(id).and_then(|e| e.result))
    }

    /// `f` on the result of `id`, for the app.
    pub fn result_for_app<T>(&self, id: &str, f: impl FnOnce(&R) -> T) -> Option<T> {
        lock(&self.inner)
            .entries
            .get(id)
            .and_then(|e| e.result.as_ref())
            .map(f)
    }

    /// Every entry for the app's list, oldest first.
    pub fn list(&self) -> Vec<ProposalView<P>> {
        let book = lock(&self.inner);
        let mut rows: Vec<(u64, ProposalView<P>)> = book
            .entries
            .iter()
            .map(|(id, e)| {
                (
                    e.serial,
                    ProposalView {
                        id: id.clone(),
                        state: e.state,
                        data: e.data.clone(),
                        failure: e.failure,
                        connected: self.gate.allows(e.owner),
                    },
                )
            })
            .collect();
        rows.sort_by_key(|(serial, _)| *serial);
        rows.into_iter().map(|(_, row)| row).collect()
    }

    /// Drops every open proposal of `owner` (disconnect, idle expiry). Returns the jobs of its
    /// running proposals, to be cancelled.
    pub fn revoke_owner(&self, owner: Owner) -> Vec<JobId> {
        self.revoke_where(|o| o == owner)
    }

    /// Drops every open proposal of every bridge connection (bridge switched off, app ends).
    pub fn revoke_bridge(&self) -> Vec<JobId> {
        self.revoke_where(|o| matches!(o, Owner::Bridge(_)))
    }

    fn revoke_where(&self, hit: impl Fn(Owner) -> bool) -> Vec<JobId> {
        let mut book = lock(&self.inner);
        let jobs = book
            .entries
            .values()
            .filter(|e| hit(e.owner) && e.state == ProposalState::Running)
            .filter_map(|e| e.job)
            .collect();
        // Running entries go too: their result would be refused by `finish` anyway.
        book.entries
            .retain(|_, e| !(hit(e.owner) && is_open(e.state)));
        jobs
    }

    /// Entries the book holds (all states).
    pub fn len(&self) -> usize {
        lock(&self.inner).entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Open proposals the book holds.
    pub fn open_count(&self) -> usize {
        lock(&self.inner)
            .entries
            .values()
            .filter(|e| is_open(e.state))
            .count()
    }
}

/// [`ProposalBook::finish`] did not publish; the result (if any) is handed back to be discarded.
pub struct FinishRefused<R>(pub Option<R>);

impl<R> std::fmt::Debug for FinishRefused<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FinishRefused")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobRegistry;

    fn book() -> (ProposalBook<u32, String>, AccessGate, Owner, Owner) {
        let gate = AccessGate::default();
        gate.open();
        let a = gate.admit().unwrap();
        let b = gate.admit().unwrap();
        (
            ProposalBook::new(gate.clone(), ProposalLimits::default()),
            gate,
            a,
            b,
        )
    }

    #[test]
    fn an_ai_sees_only_its_own_proposals_and_cannot_approve() {
        let (book, _gate, a, b) = book();
        let id = book.submit(a, 7).unwrap();
        assert_eq!(book.status(a, &id), Ok(ProposalState::Pending));
        assert_eq!(book.status(b, &id), Err(ProposalError::Unknown));
        assert_eq!(book.withdraw(b, &id), Err(ProposalError::Unknown));
        // Approving is the app's own call; the state only moves when it is made.
        assert_eq!(book.status(a, &id), Ok(ProposalState::Pending));
        assert_eq!(book.approve(&id), Ok((a, 7)));
        assert_eq!(book.approve(&id), Err(ProposalError::WrongState));
        assert_eq!(book.status(a, &id), Ok(ProposalState::Approved));
    }

    #[test]
    fn the_full_lifecycle_publishes_a_result_for_the_app() {
        let (book, gate, a, _) = book();
        let jobs = JobRegistry::new(gate.clone());
        let id = book.submit(a, 1).unwrap();
        book.approve(&id).unwrap();
        let job = jobs.begin(a).unwrap();
        book.start(&id, job.id()).unwrap();
        assert_eq!(book.status(a, &id), Ok(ProposalState::Running));
        book.finish(&id, Ok("result".to_string())).unwrap();
        assert_eq!(book.status(a, &id), Ok(ProposalState::Done));
        assert_eq!(book.with_result(a, &id, |r| r.len()), Ok(Some(6)));
        assert_eq!(book.withdraw(a, &id), Err(ProposalError::WrongState));
        assert_eq!(book.dismiss(&id).unwrap().as_deref(), Some("result"));
        assert!(book.is_empty());
    }

    #[test]
    fn revoke_drops_open_proposals_keeps_results_and_refuses_new_ones() {
        let (book, gate, a, b) = book();
        let pending = book.submit(a, 1).unwrap();
        let approved = book.submit(a, 2).unwrap();
        book.approve(&approved).unwrap();
        let done = book.submit(a, 3).unwrap();
        book.approve(&done).unwrap();
        book.finish(&done, Ok("kept".into())).unwrap();
        let other = book.submit(b, 4).unwrap();
        assert!(book.revoke_owner(a).is_empty());
        gate.end(a);
        assert_eq!(book.submit(a, 5), Err(ProposalError::Revoked));
        assert_eq!(book.status(a, &done), Err(ProposalError::Revoked));
        assert_eq!(book.approve(&pending), Err(ProposalError::Unknown));
        assert_eq!(book.approve(&approved), Err(ProposalError::Unknown));
        assert_eq!(
            book.result_for_app(&done, |r| r.clone()).as_deref(),
            Some("kept")
        );
        assert_eq!(book.status(b, &other), Ok(ProposalState::Pending));
        let rows = book.list();
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].connected && rows[1].connected);
    }

    #[test]
    fn an_approval_does_not_start_and_a_result_is_not_published_after_a_revoke() {
        let (book, gate, a, _) = book();
        let jobs = JobRegistry::new(gate.clone());
        let id = book.submit(a, 1).unwrap();
        book.approve(&id).unwrap();
        let job = jobs.begin(a).unwrap();
        gate.end(a);
        assert_eq!(book.start(&id, job.id()), Err(ProposalError::Revoked));
        assert_eq!(book.len(), 0);

        let gate2_owner = gate.admit().unwrap();
        let id = book.submit(gate2_owner, 2).unwrap();
        book.approve(&id).unwrap();
        let job = jobs.begin(gate2_owner).unwrap();
        book.start(&id, job.id()).unwrap();
        gate.close();
        let refused = book.finish(&id, Ok("late".into())).unwrap_err();
        assert_eq!(refused.0.as_deref(), Some("late"));
        assert!(book.is_empty());
    }

    #[test]
    fn revoking_returns_the_jobs_of_running_proposals() {
        let (book, gate, a, _) = book();
        let jobs = JobRegistry::new(gate.clone());
        let id = book.submit(a, 1).unwrap();
        book.approve(&id).unwrap();
        let job = jobs.begin(a).unwrap();
        book.start(&id, job.id()).unwrap();
        assert_eq!(book.withdraw(a, &id), Ok(Some(job.id())));
        assert_eq!(book.revoke_bridge(), vec![job.id()]);
        assert!(book.is_empty());
    }

    #[test]
    fn the_app_cancels_exactly_the_run_of_its_proposal() {
        let (book, gate, a, b) = book();
        let jobs = JobRegistry::new(gate.clone());
        let id = book.submit(a, 1).unwrap();
        let other = book.submit(b, 2).unwrap();
        book.approve(&id).unwrap();
        book.approve(&other).unwrap();
        let job = jobs.begin(a).unwrap();
        let other_job = jobs.begin(b).unwrap();
        book.start(&id, job.id()).unwrap();
        book.start(&other, other_job.id()).unwrap();
        assert_eq!(book.cancel_for_app(&id), Ok(Some(job.id())));
        assert!(jobs.cancel(job.id()));
        assert!(job.token().is_cancelled());
        assert!(!other_job.token().is_cancelled(), "another run goes on");
        // Approved but not started yet: it will not start.
        let late = book.submit(a, 3).unwrap();
        book.approve(&late).unwrap();
        assert_eq!(book.cancel_for_app(&late), Ok(None));
        let job = jobs.begin(a).unwrap();
        assert_eq!(book.start(&late, job.id()), Err(ProposalError::WrongState));
        // Nothing else can be cancelled.
        let pending = book.submit(a, 4).unwrap();
        assert_eq!(
            book.cancel_for_app(&pending),
            Err(ProposalError::WrongState)
        );
        assert_eq!(book.cancel_for_app("nope"), Err(ProposalError::Unknown));
    }

    #[test]
    fn limits_bound_open_proposals_per_connection() {
        let gate = AccessGate::default();
        gate.open();
        let a = gate.admit().unwrap();
        let b = gate.admit().unwrap();
        let book: ProposalBook<u32, ()> = ProposalBook::new(
            gate,
            ProposalLimits {
                per_owner: 2,
                total: 3,
            },
        );
        book.submit(a, 1).unwrap();
        let second = book.submit(a, 2).unwrap();
        assert_eq!(book.submit(a, 3), Err(ProposalError::Full));
        book.submit(b, 4).unwrap();
        assert_eq!(book.submit(b, 5), Err(ProposalError::Full), "total");
        book.reject(&second).unwrap();
        assert_eq!(book.open_count(), 2);
        book.submit(b, 6).unwrap();
    }
}
