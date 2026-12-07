//! Opaque handles for a model, a session, a run, an output or a printer, as a later bridge hands
//! them to an AI instead of paths. A handle is 128 random bits (see [`crate::random_token`]); what
//! it stands for stays in this registry. It stops working when it
//!
//! * expires (time to live from [`HandleConfig`], measured with the injected [`Clock`]),
//! * belongs to a scope that was revoked (the bridge connection ended, the feature was switched
//!   off) or to an earlier start of the app (the registry lives in memory only), or
//! * was issued for an earlier [`CatalogGeneration`] (the catalog was reset or replaced).
//!
//! Resolving says which of these applies ([`HandleError`]) and nothing else: no path, no value.
//!
//! A handle for a bridge connection is only issued while the [`AccessGate`] lets that connection
//! in; the gate is asked under the registry's lock, so a revoke (gate closed first, then
//! [`HandleRegistry::revoke_scope`] or [`HandleRegistry::revoke_all`]) leaves no handle behind.
use crate::clock::Clock;
use crate::gate::AccessGate;
use crate::jobs::Owner;
use crate::{lock, random_token, NoRandomness};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Counts changes of the catalog as a whole (reset, restore, another catalog). Everything bound
/// to an older generation (handles, approvals) is stale.
#[derive(Debug, Clone, Default)]
pub struct CatalogGeneration(Arc<AtomicU64>);

impl CatalogGeneration {
    pub fn current(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    /// The catalog changed; returns the new generation.
    pub fn bump(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandleKind {
    Model,
    Session,
    Run,
    Output,
    Printer,
    /// A proposal an AI handed in (its status, its withdrawal).
    Proposal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleError {
    /// Never issued, of another kind, revoked, or from an earlier start of the app.
    Unknown,
    Expired,
    /// Issued for an earlier catalog generation.
    Stale,
}

impl std::fmt::Display for HandleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unknown => "unknown handle",
            Self::Expired => "expired handle",
            Self::Stale => "stale handle",
        })
    }
}

impl std::error::Error for HandleError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueError {
    /// More live handles than the registry keeps.
    Full,
    NoRandomness,
    /// The owner's access ended (bridge switched off, connection gone).
    Revoked,
    /// What the handle would stand for was read in an earlier catalog generation.
    Stale,
}

impl From<NoRandomness> for IssueError {
    fn from(_: NoRandomness) -> Self {
        Self::NoRandomness
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandleConfig {
    pub ttl_ms: u64,
    pub max_handles: usize,
}

impl Default for HandleConfig {
    fn default() -> Self {
        Self {
            ttl_ms: 30 * 60 * 1000,
            max_handles: 4096,
        }
    }
}

struct Entry<T> {
    kind: HandleKind,
    target: T,
    scope: Owner,
    generation: u64,
    expires_at: u64,
}

pub struct HandleRegistry<T> {
    entries: Mutex<HashMap<String, Entry<T>>>,
    clock: Arc<dyn Clock>,
    generation: CatalogGeneration,
    config: HandleConfig,
    gate: AccessGate,
}

impl<T: Clone> HandleRegistry<T> {
    pub fn new(
        clock: Arc<dyn Clock>,
        generation: CatalogGeneration,
        config: HandleConfig,
        gate: AccessGate,
    ) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            clock,
            generation,
            config,
            gate,
        }
    }

    pub fn generation(&self) -> &CatalogGeneration {
        &self.generation
    }

    /// A new handle of `kind` for `target`, valid for the configured time in `scope` and the
    /// current catalog generation. Refused when `scope` is a bridge connection the gate no longer
    /// lets in.
    pub fn issue(&self, kind: HandleKind, target: T, scope: Owner) -> Result<String, IssueError> {
        self.issue_in(kind, target, scope, self.generation.current())
    }

    /// [`Self::issue`] for what was read in catalog `generation` (a measurement, a source
    /// resolved before). Refused with [`IssueError::Stale`] once the catalog moved on, so a value
    /// of the old catalog never gets a handle of the new one; a handle issued just before a
    /// change carries the old generation and resolves as stale.
    pub fn issue_in(
        &self,
        kind: HandleKind,
        target: T,
        scope: Owner,
        generation: u64,
    ) -> Result<String, IssueError> {
        let handle = random_token()?;
        let now = self.clock.now_ms();
        let mut entries = lock(&self.entries);
        // Asked under the registry lock: a revoke closes the gate first and clears this map
        // afterwards, so a handle is either refused here or cleared by that revoke.
        if !self.gate.allows(scope) {
            return Err(IssueError::Revoked);
        }
        if generation != self.generation.current() {
            return Err(IssueError::Stale);
        }
        if entries.len() >= self.config.max_handles {
            entries.retain(|_, e| e.expires_at > now && e.generation == generation);
            if entries.len() >= self.config.max_handles {
                return Err(IssueError::Full);
            }
        }
        entries.insert(
            handle.clone(),
            Entry {
                kind,
                target,
                scope,
                generation,
                expires_at: now.saturating_add(self.config.ttl_ms),
            },
        );
        Ok(handle)
    }

    /// What `handle` stands for, if it is a live handle of `kind`.
    pub fn resolve(&self, kind: HandleKind, handle: &str) -> Result<T, HandleError> {
        let now = self.clock.now_ms();
        let generation = self.generation.current();
        let entries = lock(&self.entries);
        let entry = entries
            .get(handle)
            .filter(|e| e.kind == kind)
            .ok_or(HandleError::Unknown)?;
        if entry.generation != generation {
            return Err(HandleError::Stale);
        }
        if now >= entry.expires_at {
            return Err(HandleError::Expired);
        }
        Ok(entry.target.clone())
    }

    /// Ends every handle of `scope` (the connection ended); returns how many.
    pub fn revoke_scope(&self, scope: Owner) -> usize {
        let mut entries = lock(&self.entries);
        let before = entries.len();
        entries.retain(|_, e| e.scope != scope);
        before - entries.len()
    }

    /// Ends every handle (the feature was switched off).
    pub fn revoke_all(&self) {
        lock(&self.entries).clear();
    }

    /// Ends every handle of every bridge connection; the window's handles stay.
    pub fn revoke_bridge(&self) -> usize {
        let mut entries = lock(&self.entries);
        let before = entries.len();
        entries.retain(|_, e| e.scope == Owner::Ui);
        before - entries.len()
    }

    /// The scope a live handle belongs to (none: unknown, expired or stale).
    pub fn scope_of(&self, kind: HandleKind, handle: &str) -> Option<Owner> {
        let now = self.clock.now_ms();
        let generation = self.generation.current();
        lock(&self.entries)
            .get(handle)
            .filter(|e| e.kind == kind && e.generation == generation && now < e.expires_at)
            .map(|e| e.scope)
    }

    /// Forgets expired and stale handles (they then resolve as unknown).
    pub fn purge(&self) {
        let now = self.clock.now_ms();
        let generation = self.generation.current();
        lock(&self.entries).retain(|_, e| e.expires_at > now && e.generation == generation);
    }

    pub fn len(&self) -> usize {
        lock(&self.entries).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    fn registry(ttl_ms: u64, max: usize) -> (HandleRegistry<i64>, Arc<ManualClock>) {
        let (registry, clock, _) = gated(ttl_ms, max);
        (registry, clock)
    }

    /// A registry whose gate is open with two live connections, `Owner::Bridge(1)` and `(2)`.
    fn gated(ttl_ms: u64, max: usize) -> (HandleRegistry<i64>, Arc<ManualClock>, AccessGate) {
        let clock = Arc::new(ManualClock::new(1_000));
        let gate = AccessGate::default();
        gate.open();
        assert_eq!(gate.admit(), Ok(Owner::Bridge(1)));
        assert_eq!(gate.admit(), Ok(Owner::Bridge(2)));
        let registry = HandleRegistry::new(
            clock.clone(),
            CatalogGeneration::default(),
            HandleConfig {
                ttl_ms,
                max_handles: max,
            },
            gate.clone(),
        );
        (registry, clock, gate)
    }

    #[test]
    fn a_closed_gate_or_an_ended_connection_gets_no_handle_but_the_window_does() {
        let (reg, _, gate) = gated(100, 10);
        let kept = reg.issue(HandleKind::Model, 1, Owner::Bridge(2)).unwrap();
        gate.end(Owner::Bridge(1));
        assert_eq!(
            reg.issue(HandleKind::Model, 1, Owner::Bridge(1)),
            Err(IssueError::Revoked)
        );
        assert_eq!(
            reg.scope_of(HandleKind::Model, &kept),
            Some(Owner::Bridge(2))
        );
        gate.close();
        assert_eq!(
            reg.issue(HandleKind::Model, 1, Owner::Bridge(2)),
            Err(IssueError::Revoked)
        );
        assert_eq!(
            reg.issue(HandleKind::Model, 1, Owner::Bridge(99)),
            Err(IssueError::Revoked)
        );
        let ui = reg.issue(HandleKind::Model, 1, Owner::Ui).unwrap();
        assert_eq!(reg.revoke_bridge(), 1);
        assert_eq!(reg.resolve(HandleKind::Model, &ui), Ok(1));
        assert_eq!(
            reg.resolve(HandleKind::Model, &kept),
            Err(HandleError::Unknown)
        );
    }

    #[test]
    fn handles_resolve_to_their_target_and_kind_only() {
        let (reg, _) = registry(100, 10);
        let h = reg.issue(HandleKind::Model, 42, Owner::Bridge(1)).unwrap();
        assert_eq!(reg.resolve(HandleKind::Model, &h), Ok(42));
        assert_eq!(
            reg.resolve(HandleKind::Printer, &h),
            Err(HandleError::Unknown)
        );
        assert_eq!(
            reg.resolve(HandleKind::Model, "0123"),
            Err(HandleError::Unknown)
        );
        assert!(h.len() == 32 && h.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn handles_expire_by_the_injected_clock() {
        let (reg, clock) = registry(100, 10);
        let h = reg.issue(HandleKind::Session, 1, Owner::Ui).unwrap();
        clock.advance(99);
        assert_eq!(reg.resolve(HandleKind::Session, &h), Ok(1));
        clock.advance(1);
        assert_eq!(
            reg.resolve(HandleKind::Session, &h),
            Err(HandleError::Expired)
        );
        reg.purge();
        assert_eq!(
            reg.resolve(HandleKind::Session, &h),
            Err(HandleError::Unknown)
        );
    }

    #[test]
    fn a_new_catalog_generation_makes_handles_stale() {
        let (reg, _) = registry(100, 10);
        let h = reg.issue(HandleKind::Printer, 3, Owner::Ui).unwrap();
        reg.generation().bump();
        assert_eq!(
            reg.resolve(HandleKind::Printer, &h),
            Err(HandleError::Stale)
        );
        let fresh = reg.issue(HandleKind::Printer, 3, Owner::Ui).unwrap();
        assert_eq!(reg.resolve(HandleKind::Printer, &fresh), Ok(3));
    }

    #[test]
    fn a_value_read_in_an_earlier_generation_gets_no_handle() {
        let (reg, _) = registry(100, 10);
        let read_in = reg.generation().current();
        let h = reg
            .issue_in(HandleKind::Model, 5, Owner::Ui, read_in)
            .unwrap();
        assert_eq!(reg.resolve(HandleKind::Model, &h), Ok(5));
        reg.generation().bump();
        assert_eq!(
            reg.issue_in(HandleKind::Model, 5, Owner::Ui, read_in),
            Err(IssueError::Stale)
        );
        assert_eq!(reg.resolve(HandleKind::Model, &h), Err(HandleError::Stale));
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn disconnect_revokes_only_that_scope_and_a_restart_knows_nothing() {
        let (reg, _) = registry(100, 10);
        let a = reg.issue(HandleKind::Run, 1, Owner::Bridge(1)).unwrap();
        let b = reg.issue(HandleKind::Run, 2, Owner::Bridge(2)).unwrap();
        assert_eq!(reg.revoke_scope(Owner::Bridge(1)), 1);
        assert_eq!(reg.resolve(HandleKind::Run, &a), Err(HandleError::Unknown));
        assert_eq!(reg.resolve(HandleKind::Run, &b), Ok(2));
        let (restarted, _) = registry(100, 10);
        assert_eq!(
            restarted.resolve(HandleKind::Run, &b),
            Err(HandleError::Unknown)
        );
        reg.revoke_all();
        assert!(reg.is_empty());
    }

    #[test]
    fn a_full_registry_makes_room_from_dead_handles_only() {
        let (reg, clock) = registry(100, 2);
        reg.issue(HandleKind::Model, 1, Owner::Ui).unwrap();
        let live = reg.issue(HandleKind::Model, 2, Owner::Ui).unwrap();
        assert_eq!(
            reg.issue(HandleKind::Model, 3, Owner::Ui),
            Err(IssueError::Full)
        );
        clock.advance(100);
        let _ = reg.issue(HandleKind::Model, 4, Owner::Ui).unwrap();
        assert_eq!(
            reg.resolve(HandleKind::Model, &live),
            Err(HandleError::Unknown)
        );
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn errors_name_no_value() {
        for e in [
            HandleError::Unknown,
            HandleError::Expired,
            HandleError::Stale,
        ] {
            let text = e.to_string();
            assert!(!text.contains('/') && !text.chars().any(|c| c.is_ascii_digit()));
        }
    }
}
