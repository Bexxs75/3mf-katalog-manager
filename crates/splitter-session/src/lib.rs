//! Lifecycle of the model splitter's results (issue #56, phase 0c of the AI interface).
//!
//! * [`store`]: sessions (the output folders of a run) stay as long as something references them.
//!   A preview, an open proposal, a running job or a save holds a [`store::SessionPin`]; only
//!   unreferenced sessions are evicted, and a discard of a pinned session is carried out when the
//!   last pin goes away. When every session is pinned and a new one is needed, the store says so
//!   ([`store::StoreError::AllPinned`]) instead of deleting anything.
//! * [`jobs`]: every job has its own [`jobs::CancelToken`]; cancelling one job never touches
//!   another one. A [`jobs::JobDir`] holds the job's own copy of its input
//!   ([`approval::InputSnapshot::copy_into`]) until the job ends.
//! * [`handles`]: opaque, unguessable handles (128 random bits) with an expiry, a scope that can be
//!   revoked (disconnect) and a binding to the [`handles::CatalogGeneration`]. Resolving tells
//!   unknown, expired and stale apart, without naming a path or a value.
//! * [`approval`]: an [`approval::ApprovalBinding`] freezes what the user approved (input content
//!   hash, resolved printer, objects, connector inputs, normalised parameters, output target,
//!   catalog generation); [`approval::ApprovalBinding::verify_before_run`] refuses a run when any
//!   of it changed.
//! * [`resolver`]: the `splitter-plan` [`splitter_plan::HandleResolver`] on top of an approval.
//! * [`gate`]: the [`gate::AccessGate`] of the AI bridge (switched on or off, live connections,
//!   epoch). Handles, jobs and proposals of a bridge connection are only created while the gate
//!   lets it in, so a revoke leaves nothing behind.
//! * [`proposals`]: the [`proposals::ProposalBook`] of proposals an AI handed in; approving is the
//!   app's own call.
//! * [`workspace`]: the working folders are private to the user (0700 folders, 0600 copies, no
//!   links), and job folders left behind by a crash are swept away.
//!
//! Lock order: every structure has exactly one mutex; removal callbacks run after it is released.
//! The only nesting is the gate's mutex, a leaf that is taken inside the lock of the handle
//! registry, the job registry or the proposal book and never takes another lock itself. So no lock
//! cycle, and no deadlock, can arise between them.
#![forbid(unsafe_code)]

pub mod approval;
pub mod clock;
pub mod gate;
pub mod handles;
pub mod jobs;
pub mod proposals;
pub mod resolver;
pub mod store;
pub mod workspace;

pub use approval::{
    ApprovalBinding, ApprovalContext, ApprovalError, CopyLimits, InputSnapshot, OutputTarget,
    RunRequest, COPY_TIME_LIMIT,
};
pub use clock::{Clock, ManualClock, SystemClock};
pub use gate::{revoke_bridge, revoke_connection, AccessGate, RevokeReport, Revoked};
pub use handles::{
    CatalogGeneration, HandleConfig, HandleError, HandleKind, HandleRegistry, IssueError,
};
pub use jobs::{CancelToken, JobDir, JobGuard, JobId, JobRefused, JobRegistry, Owner};
pub use proposals::{
    ActivationError, ChainEntry, FinishRefused, ProposalBook, ProposalError, ProposalLimits,
    ProposalState, ProposalView,
};
pub use resolver::{ApprovedResolver, HandleTarget, ResolveError};
pub use store::{Discard, PinKind, Reservation, SessionPin, SessionStore, StoreError, StoreLimits};

/// The system had no randomness to give (practically never; the caller refuses the action).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRandomness;

impl std::fmt::Display for NoRandomness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no system randomness")
    }
}

impl std::error::Error for NoRandomness {}

/// 128 random bits as 32 lowercase hex digits: a valid file name, a valid plan handle, no meaning
/// and not guessable. Used for session ids and handles alike.
pub fn random_token() -> Result<String, NoRandomness> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| NoRandomness)?;
    Ok(hex(&bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        text.push(char::from(DIGITS[usize::from(b >> 4)]));
        text.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    text
}

/// Locks a mutex whose data stays consistent even if a holder panicked: every update of this
/// crate is completed before anything that could panic, so a poisoned lock carries valid state.
pub(crate) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_plain_and_distinct() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_eq!(a.len(), 32);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(a, b);
        assert!(
            splitter_plan::Handle::new(a).is_ok(),
            "a token is a valid plan handle"
        );
        assert_eq!(hex(&[0, 0xab, 0x0f]), "00ab0f");
    }
}
