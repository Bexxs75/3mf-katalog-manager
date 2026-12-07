//! The access gate of the AI bridge: whether the local channel is switched on, which bridge
//! connections are live, and the connection epoch.
//!
//! Revoking access has to be atomic. Switching the bridge off, ending the app, a disconnect or an
//! idle expiry must not leave a window in which a request that is still on its way creates a new
//! handle, a new proposal or a new job. So every place that creates something for a bridge owner
//! ([`crate::HandleRegistry::issue`], [`crate::JobRegistry::begin`], [`crate::ProposalBook::submit`])
//! asks the gate **while holding its own lock**, and revoking closes the gate **before** it clears
//! those structures (each under its own lock). Whatever was created before the close is then
//! cleared by the revoke; whatever comes after the close is refused. There is no third case.
//!
//! Connection ids are never reused (the counter is never reset), and closing the gate forgets
//! every live connection of the epoch, so an owner of an earlier epoch can never become valid
//! again, even when the bridge is switched on again.
//!
//! Lock order: the gate's mutex is a leaf. It is taken inside the locks of the registries, never
//! the other way round, and nothing is called while it is held.
use crate::jobs::Owner;
use crate::lock;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// The bridge is off, or this connection ended (disconnect, idle expiry, earlier epoch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revoked;

impl std::fmt::Display for Revoked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("access revoked")
    }
}

impl std::error::Error for Revoked {}

#[derive(Debug, Default)]
struct GateState {
    open: bool,
    epoch: u64,
    next_connection: u64,
    live: HashSet<u64>,
}

/// Shared by the bridge server, the registries and the proposal book. Clones share the state.
/// A new gate is closed: nothing of a bridge owner is accepted until [`AccessGate::open`].
#[derive(Debug, Clone, Default)]
pub struct AccessGate(Arc<Mutex<GateState>>);

impl AccessGate {
    /// Switches access on and starts a new epoch; returns it.
    pub fn open(&self) -> u64 {
        let mut state = lock(&self.0);
        if !state.open {
            state.open = true;
            state.epoch += 1;
        }
        state.epoch
    }

    /// Switches access off: from the moment this returns, no bridge owner of any epoch is
    /// accepted any more. Returns the connections that were live (to close and clean up).
    pub fn close(&self) -> Vec<Owner> {
        let mut state = lock(&self.0);
        let ended = state.live.drain().map(Owner::Bridge).collect();
        if state.open {
            state.open = false;
            state.epoch += 1;
        }
        ended
    }

    /// A new connection in the current epoch, if access is on.
    pub fn admit(&self) -> Result<Owner, Revoked> {
        let mut state = lock(&self.0);
        if !state.open {
            return Err(Revoked);
        }
        state.next_connection += 1;
        let id = state.next_connection;
        state.live.insert(id);
        Ok(Owner::Bridge(id))
    }

    /// One connection ended (disconnect, idle expiry, a broken frame). True when it was live.
    pub fn end(&self, owner: Owner) -> bool {
        match owner {
            Owner::Ui => false,
            Owner::Bridge(id) => lock(&self.0).live.remove(&id),
        }
    }

    /// Whether `owner` may create or receive anything now. The window always may.
    pub fn allows(&self, owner: Owner) -> bool {
        match owner {
            Owner::Ui => true,
            Owner::Bridge(id) => {
                let state = lock(&self.0);
                state.open && state.live.contains(&id)
            }
        }
    }

    pub fn check(&self, owner: Owner) -> Result<(), Revoked> {
        if self.allows(owner) {
            Ok(())
        } else {
            Err(Revoked)
        }
    }

    pub fn is_open(&self) -> bool {
        lock(&self.0).open
    }

    /// Changes at every switch on and off.
    pub fn epoch(&self) -> u64 {
        lock(&self.0).epoch
    }

    pub fn live_connections(&self) -> usize {
        lock(&self.0).live.len()
    }
}

/// What a revoke cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RevokeReport {
    pub connections: usize,
    pub proposals_running: usize,
    pub handles: usize,
    pub jobs_cancelled: usize,
}

/// Switches the bridge off, in the order that leaves nothing behind: close the gate first (from
/// here on nothing new is created for any bridge owner), then drop open proposals, revoke every
/// bridge handle and cancel every bridge job. The caller then closes the connections and removes
/// the socket and the token file.
pub fn revoke_bridge<T: Clone, P: Clone, R>(
    gate: &AccessGate,
    handles: &crate::HandleRegistry<T>,
    jobs: &crate::JobRegistry,
    proposals: &crate::ProposalBook<P, R>,
) -> RevokeReport {
    let connections = gate.close().len();
    let running = proposals.revoke_bridge();
    let handles = handles.revoke_bridge();
    let jobs_cancelled = jobs.cancel_bridge();
    RevokeReport {
        connections,
        proposals_running: running.len(),
        handles,
        jobs_cancelled,
    }
}

/// The same for one connection (disconnect, idle expiry, a broken frame): end it in the gate
/// first, then drop its proposals, handles and jobs.
pub fn revoke_connection<T: Clone, P: Clone, R>(
    owner: Owner,
    gate: &AccessGate,
    handles: &crate::HandleRegistry<T>,
    jobs: &crate::JobRegistry,
    proposals: &crate::ProposalBook<P, R>,
) -> RevokeReport {
    let connections = usize::from(gate.end(owner));
    let running = proposals.revoke_owner(owner);
    let handles = handles.revoke_scope(owner);
    let jobs_cancelled = match owner {
        Owner::Ui => 0,
        Owner::Bridge(_) => jobs.cancel_owner(owner),
    };
    RevokeReport {
        connections,
        proposals_running: running.len(),
        handles,
        jobs_cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_gate_is_closed_and_admits_nobody() {
        let gate = AccessGate::default();
        assert!(!gate.is_open());
        assert_eq!(gate.admit(), Err(Revoked));
        assert!(gate.allows(Owner::Ui));
        assert!(!gate.allows(Owner::Bridge(1)));
    }

    #[test]
    fn close_ends_every_connection_for_good_even_after_reopening() {
        let gate = AccessGate::default();
        let first_epoch = gate.open();
        let a = gate.admit().unwrap();
        let b = gate.admit().unwrap();
        assert_ne!(a, b);
        assert!(gate.allows(a) && gate.allows(b));
        let mut ended = gate.close();
        ended.sort_by_key(|o| format!("{o:?}"));
        assert_eq!(ended.len(), 2);
        assert!(!gate.allows(a) && !gate.allows(b));
        let second_epoch = gate.open();
        assert!(second_epoch > first_epoch);
        assert!(
            !gate.allows(a),
            "an owner of an earlier epoch stays revoked"
        );
        let c = gate.admit().unwrap();
        assert!(gate.allows(c) && c != a && c != b);
    }

    #[test]
    fn ending_one_connection_leaves_the_other() {
        let gate = AccessGate::default();
        gate.open();
        let a = gate.admit().unwrap();
        let b = gate.admit().unwrap();
        assert!(gate.end(a));
        assert!(!gate.end(a));
        assert!(!gate.allows(a) && gate.allows(b));
        assert_eq!(gate.live_connections(), 1);
        assert_eq!(gate.check(a), Err(Revoked));
    }

    #[test]
    fn open_twice_keeps_the_epoch_and_close_twice_is_harmless() {
        let gate = AccessGate::default();
        let e = gate.open();
        assert_eq!(gate.open(), e);
        gate.close();
        let closed = gate.epoch();
        assert!(gate.close().is_empty());
        assert_eq!(gate.epoch(), closed);
    }
}
