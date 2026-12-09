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
//! * A chain ([`ProposalBook::submit_chain`]) is a row of proposals in which a later one waits for
//!   an earlier one ([`ProposalState::Waiting`]): the user approves every step on its own, and a
//!   waiting step is offered to the user only when its predecessor is done and
//!   [`ProposalBook::finish_with`] checked it against the result ([`ActivationError`] otherwise).
//!   A rejected, failed or withdrawn step discards all steps that depend on it, so nothing waits
//!   for ever; steps already done stay.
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
    /// A step of a chain that waits for its predecessor to be done; not shown for approval yet.
    Waiting,
    /// Waiting for the user in the app.
    Pending,
    /// The user approved it; the run is about to start.
    Approved,
    Running,
    /// The run finished; the result waits in the app for the user to save or discard it.
    Done,
    /// The run failed or was refused right before it started (approval no longer valid).
    Failed,
    /// The user rejected it in the app, or the step it depended on did not come about.
    Rejected,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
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

/// One step of a chain handed to [`ProposalBook::submit_chain`].
pub struct ChainEntry<P> {
    pub data: P,
    /// Index (in the same chain) of the earlier entry this one waits for.
    pub after: Option<usize>,
}

/// A waiting step that cannot be offered once its predecessor is done; the reason is a machine
/// name, never a value of the proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationError(pub &'static str);

struct Entry<P, R> {
    owner: Owner,
    state: ProposalState,
    /// The step of the same chain this one waits for (or waited for).
    after: Option<String>,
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
    /// The id of the step this one comes after, in a chain.
    pub after: Option<String>,
    /// The connection that sent it is still live.
    pub connected: bool,
}

fn is_open(state: ProposalState) -> bool {
    matches!(
        state,
        ProposalState::Waiting
            | ProposalState::Pending
            | ProposalState::Approved
            | ProposalState::Running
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
        let mut ids = self.submit_chain(owner, vec![ChainEntry { data, after: None }])?;
        ids.pop().ok_or(ProposalError::Unknown)
    }

    /// A chain of proposals of `owner`, all or none; returns their ids in order. An entry without
    /// `after` is pending; one with `after` waits for that earlier entry. Every waiting step
    /// counts as open, like a pending one.
    pub fn submit_chain(
        &self,
        owner: Owner,
        entries: Vec<ChainEntry<P>>,
    ) -> Result<Vec<String>, ProposalError> {
        let valid = !entries.is_empty()
            && entries
                .iter()
                .enumerate()
                .all(|(n, e)| e.after.is_none_or(|a| a < n));
        if !valid {
            return Err(ProposalError::Unknown);
        }
        let ids = entries
            .iter()
            .map(|_| random_token().map_err(|_| ProposalError::NoRandomness))
            .collect::<Result<Vec<_>, _>>()?;
        let mut book = lock(&self.inner);
        // Asked under the book's lock: a revoke closes the gate before it clears the book.
        self.gate.check(owner)?;
        let open = book
            .entries
            .values()
            .filter(|e| e.owner == owner && is_open(e.state))
            .count();
        if open + entries.len() > self.limits.per_owner {
            return Err(ProposalError::Full);
        }
        if book.entries.len() + entries.len() > self.limits.total {
            // Make room from rejected and failed entries only; results wait for the user.
            book.entries
                .retain(|_, e| !matches!(e.state, ProposalState::Rejected | ProposalState::Failed));
            if book.entries.len() + entries.len() > self.limits.total {
                return Err(ProposalError::Full);
            }
        }
        for (n, entry) in entries.into_iter().enumerate() {
            book.next += 1;
            let serial = book.next;
            let after = entry.after.map(|a| ids[a].clone());
            book.entries.insert(
                ids[n].clone(),
                Entry {
                    owner,
                    state: if after.is_some() {
                        ProposalState::Waiting
                    } else {
                        ProposalState::Pending
                    },
                    after,
                    serial,
                    data: entry.data,
                    job: None,
                    result: None,
                    failure: None,
                    cancelled: false,
                },
            );
        }
        Ok(ids)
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
            ProposalState::Waiting | ProposalState::Pending | ProposalState::Approved => {
                book.entries.remove(id);
                remove_waiting_successors(&mut book, id);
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

    /// The user rejected `id` in the app (a pending or waiting step). Every step that depends on
    /// it is rejected with it.
    pub fn reject(&self, id: &str) -> Result<(), ProposalError> {
        let mut book = lock(&self.inner);
        let entry = book.entries.get_mut(id).ok_or(ProposalError::Unknown)?;
        if !matches!(entry.state, ProposalState::Pending | ProposalState::Waiting) {
            return Err(ProposalError::WrongState);
        }
        entry.state = ProposalState::Rejected;
        reject_successors(&mut book, id, "predecessor_rejected");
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
    /// Steps that wait for `id` are handled as in [`Self::finish_with`], with nothing to check.
    pub fn finish(
        &self,
        id: &str,
        outcome: Result<R, &'static str>,
    ) -> Result<(), FinishRefused<R>> {
        self.finish_with(id, outcome, |_, _| Ok(()))
    }

    /// Like [`Self::finish`], and the steps that waited for `id` are offered next: for a result,
    /// `activate` checks each direct successor against it (and may complete its data, for example
    /// with what the result left behind); when it refuses, that step is rejected with its reason.
    /// For a failed run, or a refused one, the successors are rejected or dropped. `activate` runs
    /// under the book's lock, so it must be quick and must not call back into the book.
    pub fn finish_with(
        &self,
        id: &str,
        outcome: Result<R, &'static str>,
        mut activate: impl FnMut(&mut P, &R) -> Result<(), ActivationError>,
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
            remove_waiting_successors(&mut book, id);
            return Err(FinishRefused(outcome.ok()));
        }
        entry.job = None;
        match outcome {
            Ok(result) => {
                entry.state = ProposalState::Done;
                entry.result = Some(result);
                let next: Vec<String> = successors(&book, id);
                for next_id in next {
                    let Some(mut step) = book.entries.remove(&next_id) else {
                        continue;
                    };
                    let verdict = match book.entries.get(id).and_then(|e| e.result.as_ref()) {
                        Some(result) => activate(&mut step.data, result),
                        None => Err(ActivationError("predecessor_gone")),
                    };
                    match verdict {
                        Ok(()) => step.state = ProposalState::Pending,
                        Err(ActivationError(reason)) => {
                            step.state = ProposalState::Rejected;
                            step.failure = Some(reason);
                        }
                    }
                    let rejected = step.state == ProposalState::Rejected;
                    book.entries.insert(next_id.clone(), step);
                    if rejected {
                        reject_successors(&mut book, &next_id, "predecessor_rejected");
                    }
                }
            }
            Err(reason) => {
                entry.state = ProposalState::Failed;
                entry.failure = Some(reason);
                reject_successors(&mut book, id, "predecessor_failed");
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
                        after: e.after.clone(),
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

/// The waiting steps that come directly after `id`.
fn successors<P, R>(book: &Book<P, R>, id: &str) -> Vec<String> {
    book.entries
        .iter()
        .filter(|(_, e)| e.state == ProposalState::Waiting && e.after.as_deref() == Some(id))
        .map(|(next, _)| next.clone())
        .collect()
}

/// Rejects every waiting step that depends, directly or not, on `id`.
fn reject_successors<P, R>(book: &mut Book<P, R>, id: &str, reason: &'static str) {
    let mut open = vec![id.to_string()];
    while let Some(current) = open.pop() {
        for next in successors(book, &current) {
            if let Some(entry) = book.entries.get_mut(&next) {
                entry.state = ProposalState::Rejected;
                entry.failure = Some(reason);
            }
            open.push(next);
        }
    }
}

/// Drops every waiting step that depends, directly or not, on `id` (which is gone itself).
fn remove_waiting_successors<P, R>(book: &mut Book<P, R>, id: &str) {
    let mut open = vec![id.to_string()];
    while let Some(current) = open.pop() {
        for next in successors(book, &current) {
            book.entries.remove(&next);
            open.push(next);
        }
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

    /// A chain of `n` steps, each after the one before; the ids in order.
    fn chain(book: &ProposalBook<u32, String>, owner: Owner, n: u32) -> Vec<String> {
        let entries = (0..n)
            .map(|i| ChainEntry {
                data: i,
                after: i.checked_sub(1).map(|p| p as usize),
            })
            .collect();
        book.submit_chain(owner, entries).unwrap()
    }

    fn run(book: &ProposalBook<u32, String>, gate: &AccessGate, owner: Owner, id: &str) {
        let jobs = JobRegistry::new(gate.clone());
        book.approve(id).unwrap();
        let job = jobs.begin(owner).unwrap();
        book.start(id, job.id()).unwrap();
    }

    #[test]
    fn approving_a_step_activates_only_its_direct_successor_after_done() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 3);
        assert_eq!(book.status(a, &ids[0]), Ok(ProposalState::Pending));
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Waiting));
        assert_eq!(book.status(a, &ids[2]), Ok(ProposalState::Waiting));
        // A waiting step cannot be approved, whatever the user clicks.
        assert_eq!(book.approve(&ids[1]), Err(ProposalError::WrongState));
        run(&book, &gate, a, &ids[0]);
        // Approved and running is not done: the successor still waits.
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Waiting));
        let mut seen = Vec::new();
        book.finish_with(&ids[0], Ok("r0".to_string()), |data, result| {
            seen.push((*data, result.clone()));
            *data += 100;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            seen,
            vec![(1, "r0".to_string())],
            "only the direct successor"
        );
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Pending));
        assert_eq!(book.status(a, &ids[2]), Ok(ProposalState::Waiting));
        assert_eq!(
            book.approve(&ids[1]),
            Ok((a, 101)),
            "the activation changed its data"
        );
        run_started(&book, &gate, a, &ids[1]);
        book.finish_with(&ids[1], Ok("r1".into()), |_, result| {
            assert_eq!(result, "r1");
            Ok(())
        })
        .unwrap();
        assert_eq!(book.status(a, &ids[2]), Ok(ProposalState::Pending));
    }

    /// `approve` was already called by the test: only the start remains.
    fn run_started(book: &ProposalBook<u32, String>, gate: &AccessGate, owner: Owner, id: &str) {
        let jobs = JobRegistry::new(gate.clone());
        let job = jobs.begin(owner).unwrap();
        book.start(id, job.id()).unwrap();
    }

    #[test]
    fn rejecting_middle_step_discards_successors_but_keeps_done_predecessors() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 4);
        run(&book, &gate, a, &ids[0]);
        book.finish(&ids[0], Ok("first".into())).unwrap();
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Pending));
        book.reject(&ids[1]).unwrap();
        assert_eq!(book.status(a, &ids[0]), Ok(ProposalState::Done));
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Rejected));
        for later in &ids[2..] {
            assert_eq!(book.status(a, later), Ok(ProposalState::Rejected));
        }
        let rows = book.list();
        assert!(rows[2..]
            .iter()
            .all(|r| r.failure == Some("predecessor_rejected")));
        assert!(
            rows.iter().all(|r| r.state != ProposalState::Waiting),
            "no step is left waiting for ever"
        );
        assert_eq!(
            book.with_result(a, &ids[0], |r| r.clone()),
            Ok(Some("first".to_string())),
            "the finished predecessor keeps its result"
        );
        // Nothing of the discarded steps can still be approved.
        assert_eq!(book.approve(&ids[2]), Err(ProposalError::WrongState));
    }

    #[test]
    fn a_failed_middle_step_discards_its_successors() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 3);
        run(&book, &gate, a, &ids[0]);
        book.finish(&ids[0], Ok("first".into())).unwrap();
        run(&book, &gate, a, &ids[1]);
        book.finish(&ids[1], Err("run_failed")).unwrap();
        assert_eq!(book.status(a, &ids[0]), Ok(ProposalState::Done));
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Failed));
        assert_eq!(book.status(a, &ids[2]), Ok(ProposalState::Rejected));
        assert_eq!(book.list()[2].failure, Some("predecessor_failed"));
    }

    #[test]
    fn a_withdrawn_or_cancelled_predecessor_takes_its_waiting_successors_along() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 3);
        assert_eq!(book.withdraw(a, &ids[0]), Ok(None));
        assert!(book.is_empty(), "no orphan keeps waiting");
        // The window cancels an approved step before it starts: the run ends as failed.
        let ids = chain(&book, a, 2);
        book.approve(&ids[0]).unwrap();
        assert_eq!(book.cancel_for_app(&ids[0]), Ok(None));
        let _ = &gate;
        book.finish(&ids[0], Err("cancelled")).unwrap();
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Rejected));
    }

    #[test]
    fn revoke_owner_removes_waiting_and_pending_steps() {
        let (book, gate, a, b) = book();
        let mine = chain(&book, a, 3);
        let other = chain(&book, b, 2);
        run(&book, &gate, a, &mine[0]);
        let jobs = book.revoke_owner(a);
        assert_eq!(jobs.len(), 1, "the running predecessor's job is returned");
        gate.end(a);
        // Nothing of the connection is left, and nothing runs or activates afterwards.
        assert_eq!(book.len(), 2);
        assert_eq!(book.status(b, &other[1]), Ok(ProposalState::Waiting));
        let mut activated = false;
        let refused = book.finish_with(&mine[0], Ok("late".into()), |_, _| {
            activated = true;
            Ok(())
        });
        assert_eq!(refused.unwrap_err().0.as_deref(), Some("late"));
        assert!(!activated);
        assert_eq!(book.approve(&mine[1]), Err(ProposalError::Unknown));
    }

    #[test]
    fn a_revoke_between_run_and_finish_leaves_no_waiting_successor() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 3);
        run(&book, &gate, a, &ids[0]);
        // The gate closes (access switched off) before the book is cleared.
        gate.close();
        assert!(book.finish(&ids[0], Ok("late".into())).is_err());
        assert!(book.is_empty(), "the result is dropped with its successors");
    }

    #[test]
    fn failed_activation_rejects_successor_with_reason() {
        let (book, gate, a, _) = book();
        let ids = chain(&book, a, 3);
        run(&book, &gate, a, &ids[0]);
        book.finish_with(&ids[0], Ok("first".into()), |_, _| {
            Err(ActivationError("plan_stale"))
        })
        .unwrap();
        assert_eq!(book.status(a, &ids[0]), Ok(ProposalState::Done));
        assert_eq!(book.status(a, &ids[1]), Ok(ProposalState::Rejected));
        assert_eq!(book.status(a, &ids[2]), Ok(ProposalState::Rejected));
        let rows = book.list();
        assert_eq!(rows[1].failure, Some("plan_stale"));
        assert_eq!(rows[2].failure, Some("predecessor_rejected"));
    }

    #[test]
    fn a_chain_is_submitted_whole_or_not_at_all() {
        let (book, _gate, a, _) = book();
        let bad = vec![
            ChainEntry {
                data: 0,
                after: None,
            },
            ChainEntry {
                data: 1,
                after: Some(1),
            },
        ];
        assert!(
            book.submit_chain(a, bad).is_err(),
            "after must name an earlier entry"
        );
        assert!(book.is_empty());
        assert!(book.submit_chain(a, Vec::new()).is_err());
        for _ in 0..2 {
            chain(&book, a, 4);
        }
        // Eight open steps (waiting ones count): a ninth does not fit, a chain does not squeeze in.
        assert_eq!(book.open_count(), 8);
        assert_eq!(book.submit(a, 9), Err(ProposalError::Full));
        let entries = vec![ChainEntry {
            data: 1,
            after: None,
        }];
        assert_eq!(book.submit_chain(a, entries), Err(ProposalError::Full));
        assert_eq!(book.len(), 8);
    }
}
