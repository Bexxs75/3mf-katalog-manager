//! Sessions: the results of runs (an output folder and what the run reported) that the window, a
//! proposal or a save still works with.
//!
//! States of a session:
//!
//! ```text
//!  reserve() ──> Reserved ──commit()──> Live ──discard(), no pins──> Removed
//!     │              │                   │  └─discard(), pinned──> Discarding ──last pin──> Removed
//!     │              └─dropped─> (slot freed, nothing stored)
//!     │                                  └─trim (oldest unpinned, over a limit)──> Removed
//!     └─ AllPinned when no slot can be made free by evicting unpinned sessions
//! ```
//!
//! *Pinned* means at least one [`SessionPin`] exists. A pinned session is never removed: not by
//! eviction, not by discard (which then only marks it and new pins are refused), so whoever holds
//! a pin can read its files until the pin is dropped. Removal runs the store's `on_remove` callback
//! (the catalog deletes the folder there) after the store's lock is released.
use crate::{lock, random_token, NoRandomness};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};

/// Why a session is pinned. Every kind counts the same; the kind documents the holder and lets
/// tests and diagnostics see who keeps a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinKind {
    /// The window or a proposal shows the session.
    Preview,
    /// An open proposal names the session (input or result).
    Proposal,
    /// A running job reads the session's files.
    Job,
    /// A save copies the session's files into the catalog.
    Save,
    /// A short read (geometry for the view, a save plan).
    Read,
}

const KINDS: usize = 5;

impl PinKind {
    fn slot(self) -> usize {
        match self {
            Self::Preview => 0,
            Self::Proposal => 1,
            Self::Job => 2,
            Self::Save => 3,
            Self::Read => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreLimits {
    /// Unpinned sessions kept after a new one arrives (the window looks at the newest and the one
    /// before; this was the whole limit before sessions could be pinned).
    pub keep_unpinned: usize,
    /// Sessions at most, pinned or not, counting reserved ones. A new session beyond this needs an
    /// unpinned one to evict, or it is refused.
    pub max_sessions: usize,
}

impl Default for StoreLimits {
    fn default() -> Self {
        Self {
            keep_unpinned: 2,
            max_sessions: 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The session is not (or no longer) there, or is being discarded.
    Gone,
    /// Every session is pinned and the limit is reached: nothing may be evicted.
    AllPinned,
    NoRandomness,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Gone => "session gone",
            Self::AllPinned => "all sessions pinned",
            Self::NoRandomness => "no system randomness",
        })
    }
}

impl std::error::Error for StoreError {}

impl From<NoRandomness> for StoreError {
    fn from(_: NoRandomness) -> Self {
        Self::NoRandomness
    }
}

/// What [`SessionStore::discard`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discard {
    Removed,
    /// Pinned: removed when the last pin is dropped; no new pins meanwhile.
    Deferred,
    Unknown,
}

struct Entry<T> {
    data: Arc<T>,
    pins: [usize; KINDS],
    discarding: bool,
    /// Order of arrival; eviction takes the oldest.
    seq: u64,
}

impl<T> Entry<T> {
    fn pinned(&self) -> bool {
        self.pins.iter().any(|&n| n > 0)
    }
}

struct Inner<T> {
    entries: HashMap<String, Entry<T>>,
    reserved: HashSet<String>,
    next_seq: u64,
}

type OnRemove<T> = Box<dyn Fn(&T) + Send + Sync>;

struct Shared<T> {
    inner: Mutex<Inner<T>>,
    /// Signalled whenever a session is removed.
    removed: Condvar,
    limits: StoreLimits,
    on_remove: OnRemove<T>,
}

pub struct SessionStore<T> {
    shared: Arc<Shared<T>>,
}

impl<T> Clone for SessionStore<T> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T: Send + Sync + 'static> SessionStore<T> {
    pub fn new(limits: StoreLimits, on_remove: impl Fn(&T) + Send + Sync + 'static) -> Self {
        let limits = StoreLimits {
            keep_unpinned: limits.keep_unpinned.max(1),
            max_sessions: limits.max_sessions.max(limits.keep_unpinned.max(1)),
        };
        Self {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    entries: HashMap::new(),
                    reserved: HashSet::new(),
                    next_seq: 0,
                }),
                removed: Condvar::new(),
                limits,
                on_remove: Box::new(on_remove),
            }),
        }
    }

    /// A place for the session a job is about to make, with its new id (the job names its folder
    /// after it). Refused with [`StoreError::AllPinned`] when the limit is reached and evicting
    /// every unpinned session would not make room. Nothing is evicted yet: the sessions the window
    /// shows stay until the new one is committed, and a failed job leaves them as they were.
    pub fn reserve(&self) -> Result<Reservation<T>, StoreError> {
        let id = random_token()?;
        let mut inner = lock(&self.shared.inner);
        let taken = inner.entries.len() + inner.reserved.len();
        let evictable = inner
            .entries
            .values()
            .filter(|e| !e.pinned() && !e.discarding)
            .count();
        let needed = (taken + 1).saturating_sub(self.shared.limits.max_sessions);
        if needed > evictable {
            return Err(StoreError::AllPinned);
        }
        inner.reserved.insert(id.clone());
        drop(inner);
        Ok(Reservation {
            store: self.clone(),
            id,
            done: false,
        })
    }

    /// Pins the session `id` for `kind`.
    pub fn pin(&self, id: &str, kind: PinKind) -> Result<SessionPin<T>, StoreError> {
        let mut inner = lock(&self.shared.inner);
        let entry = inner
            .entries
            .get_mut(id)
            .filter(|e| !e.discarding)
            .ok_or(StoreError::Gone)?;
        entry.pins[kind.slot()] += 1;
        let data = Arc::clone(&entry.data);
        drop(inner);
        Ok(SessionPin {
            store: self.clone(),
            id: id.to_string(),
            kind,
            data,
        })
    }

    /// Discards the session `id` (the window closed it): at once when nobody holds a pin,
    /// otherwise when the last pin is dropped. Either way it can no longer be pinned.
    pub fn discard(&self, id: &str) -> Discard {
        let mut inner = lock(&self.shared.inner);
        let Some(entry) = inner.entries.get_mut(id) else {
            return Discard::Unknown;
        };
        if entry.pinned() {
            entry.discarding = true;
            return Discard::Deferred;
        }
        let removed = inner.entries.remove(id).map(|e| e.data);
        drop(inner);
        self.finish_removal(removed.into_iter().collect());
        Discard::Removed
    }

    /// Waits until the session `id` is gone (for example after a deferred discard).
    pub fn wait_removed(&self, id: &str) {
        let mut inner = lock(&self.shared.inner);
        while inner.entries.contains_key(id) {
            inner = self
                .shared
                .removed
                .wait(inner)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// [`Self::discard`], then waits until the readers are done and the session is removed.
    pub fn discard_and_wait(&self, id: &str) -> Discard {
        let outcome = self.discard(id);
        if outcome == Discard::Deferred {
            self.wait_removed(id);
        }
        outcome
    }

    pub fn contains(&self, id: &str) -> bool {
        lock(&self.shared.inner).entries.contains_key(id)
    }

    pub fn len(&self) -> usize {
        lock(&self.shared.inner).entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Pins of `kind` on the session `id` (none: no such session).
    pub fn pins(&self, id: &str, kind: PinKind) -> Option<usize> {
        lock(&self.shared.inner)
            .entries
            .get(id)
            .map(|e| e.pins[kind.slot()])
    }

    /// Removes the oldest unpinned sessions while more unpinned sessions than `keep_unpinned`, or
    /// more sessions than `max_sessions`, are stored. Returns what was taken out; the caller runs
    /// the removal after releasing the lock.
    /// `keep` (a session just committed) is never taken.
    fn trim(&self, inner: &mut Inner<T>, keep: Option<&str>) -> Vec<Arc<T>> {
        let limits = self.shared.limits;
        let mut unpinned: Vec<(u64, String)> = inner
            .entries
            .iter()
            .filter(|(_, e)| !e.pinned() && !e.discarding)
            .map(|(k, e)| (e.seq, k.clone()))
            .collect();
        unpinned.sort();
        let mut removed = Vec::new();
        let mut unpinned = unpinned.into_iter();
        let mut left = unpinned.len();
        while left > limits.keep_unpinned || inner.entries.len() > limits.max_sessions {
            let Some((_, id)) = unpinned.next() else {
                break;
            };
            if keep == Some(id.as_str()) {
                continue;
            }
            if let Some(entry) = inner.entries.remove(&id) {
                removed.push(entry.data);
            }
            left -= 1;
        }
        removed
    }

    fn finish_removal(&self, removed: Vec<Arc<T>>) {
        if removed.is_empty() {
            return;
        }
        for data in &removed {
            (self.shared.on_remove)(data);
        }
        self.shared.removed.notify_all();
    }

    fn commit(&self, id: &str, data: T, pin: Option<PinKind>) -> Arc<T> {
        let data = Arc::new(data);
        let mut inner = lock(&self.shared.inner);
        inner.reserved.remove(id);
        let seq = inner.next_seq;
        inner.next_seq += 1;
        let mut pins = [0; KINDS];
        if let Some(kind) = pin {
            pins[kind.slot()] = 1;
        }
        inner.entries.insert(
            id.to_string(),
            Entry {
                data: Arc::clone(&data),
                pins,
                discarding: false,
                seq,
            },
        );
        let removed = self.trim(&mut inner, Some(id));
        drop(inner);
        self.finish_removal(removed);
        data
    }

    fn unpin(&self, id: &str, kind: PinKind) {
        let mut inner = lock(&self.shared.inner);
        let Some(entry) = inner.entries.get_mut(id) else {
            return;
        };
        entry.pins[kind.slot()] = entry.pins[kind.slot()].saturating_sub(1);
        if entry.pinned() {
            return;
        }
        let removed = if entry.discarding {
            inner
                .entries
                .remove(id)
                .map(|e| vec![e.data])
                .unwrap_or_default()
        } else {
            // A session that was kept only because it was pinned may now be over a limit.
            self.trim(&mut inner, None)
        };
        drop(inner);
        self.finish_removal(removed);
    }
}

/// A reserved place for a new session. Dropped without commit, the place is free again.
pub struct Reservation<T: Send + Sync + 'static> {
    store: SessionStore<T>,
    id: String,
    done: bool,
}

impl<T: Send + Sync + 'static> Reservation<T> {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Stores the session. A finished result is never refused: if the sessions to evict got
    /// pinned meanwhile, the store holds one more for a while and evicts when pins go away.
    pub fn commit(mut self, data: T) {
        self.done = true;
        self.store.commit(&self.id, data, None);
    }

    /// [`Self::commit`] and pinned at once, so nothing can evict it before the holder looks at it.
    pub fn commit_pinned(mut self, data: T, kind: PinKind) -> SessionPin<T> {
        self.done = true;
        let data = self.store.commit(&self.id, data, Some(kind));
        SessionPin {
            store: self.store.clone(),
            id: std::mem::take(&mut self.id),
            kind,
            data,
        }
    }
}

impl<T: Send + Sync + 'static> Drop for Reservation<T> {
    fn drop(&mut self) {
        if !self.done {
            lock(&self.store.shared.inner).reserved.remove(&self.id);
        }
    }
}

/// Keeps a session (and its files) from being removed while it exists.
pub struct SessionPin<T: Send + Sync + 'static> {
    store: SessionStore<T>,
    id: String,
    kind: PinKind,
    data: Arc<T>,
}

impl<T: Send + Sync + 'static> SessionPin<T> {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn kind(&self) -> PinKind {
        self.kind
    }
    pub fn data(&self) -> &T {
        &self.data
    }
}

impl<T: Send + Sync + 'static> std::ops::Deref for SessionPin<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.data
    }
}

impl<T: Send + Sync + 'static> Drop for SessionPin<T> {
    fn drop(&mut self) {
        self.store.unpin(&self.id, self.kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn store(keep: usize, max: usize) -> (SessionStore<u32>, Arc<Mutex<Vec<u32>>>) {
        let removed = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&removed);
        let store = SessionStore::new(
            StoreLimits {
                keep_unpinned: keep,
                max_sessions: max,
            },
            move |n: &u32| log.lock().unwrap().push(*n),
        );
        (store, removed)
    }

    fn add(store: &SessionStore<u32>, n: u32) -> String {
        let r = store.reserve().unwrap();
        let id = r.id().to_string();
        r.commit(n);
        id
    }

    #[test]
    fn unpinned_sessions_behave_as_before_newest_two_stay() {
        let (store, removed) = store(2, 8);
        let ids: Vec<_> = (0..3).map(|n| add(&store, n)).collect();
        assert_eq!(*removed.lock().unwrap(), [0]);
        assert!(!store.contains(&ids[0]));
        assert!(store.contains(&ids[1]) && store.contains(&ids[2]));
        assert_eq!(
            store.pin(&ids[0], PinKind::Read).err(),
            Some(StoreError::Gone)
        );
    }

    #[test]
    fn a_pinned_session_is_skipped_by_eviction_and_trimmed_after_unpin() {
        let (store, removed) = store(2, 8);
        let first = add(&store, 0);
        let pin = store.pin(&first, PinKind::Job).unwrap();
        add(&store, 1);
        add(&store, 2);
        add(&store, 3);
        // 0 is pinned; of the unpinned 1, 2, 3 the oldest went.
        assert_eq!(*removed.lock().unwrap(), [1]);
        assert_eq!(store.len(), 3);
        assert_eq!(*pin, 0);
        drop(pin);
        assert_eq!(
            *removed.lock().unwrap(),
            [1, 0],
            "0 is the oldest unpinned now"
        );
    }

    #[test]
    fn all_pinned_at_the_limit_is_an_error_not_a_deletion() {
        let (store, removed) = store(1, 2);
        let a = add(&store, 0);
        let pa = store.pin(&a, PinKind::Proposal).unwrap();
        let b = add(&store, 1);
        let pb = store.pin(&b, PinKind::Preview).unwrap();
        assert_eq!(store.reserve().err(), Some(StoreError::AllPinned));
        assert!(removed.lock().unwrap().is_empty());
        drop(pb);
        let r = store.reserve().expect("b may be evicted now");
        // Not yet evicted: the window keeps seeing b until the new session is there.
        assert!(store.contains(&b));
        r.commit(2);
        assert_eq!(*removed.lock().unwrap(), [1]);
        drop(pa);
    }

    #[test]
    fn reservations_count_against_the_limit_and_free_their_place_when_dropped() {
        let (store, _) = store(1, 2);
        let a = add(&store, 0);
        let _pa = store.pin(&a, PinKind::Job).unwrap();
        let r = store.reserve().unwrap();
        assert_eq!(store.reserve().err(), Some(StoreError::AllPinned));
        drop(r);
        assert!(store.reserve().is_ok());
    }

    #[test]
    fn discard_of_a_pinned_session_waits_for_the_last_pin() {
        let (store, removed) = store(2, 8);
        let a = add(&store, 7);
        let p1 = store.pin(&a, PinKind::Save).unwrap();
        let p2 = store.pin(&a, PinKind::Read).unwrap();
        assert_eq!(store.discard(&a), Discard::Deferred);
        assert_eq!(store.pin(&a, PinKind::Read).err(), Some(StoreError::Gone));
        assert_eq!(store.pins(&a, PinKind::Save), Some(1));
        drop(p1);
        assert!(removed.lock().unwrap().is_empty());
        drop(p2);
        assert_eq!(*removed.lock().unwrap(), [7]);
        assert_eq!(store.discard(&a), Discard::Unknown);
    }

    #[test]
    fn commit_pinned_keeps_the_new_session_from_its_own_trim() {
        let (store, removed) = store(1, 8);
        add(&store, 0);
        let r = store.reserve().unwrap();
        let pin = r.commit_pinned(1, PinKind::Preview);
        // 0 is the only unpinned one and within keep_unpinned = 1.
        assert!(removed.lock().unwrap().is_empty());
        drop(pin);
        assert_eq!(*removed.lock().unwrap(), [0]);
    }

    #[test]
    fn a_finished_result_is_kept_even_if_its_eviction_candidate_got_pinned() {
        let (store, removed) = store(1, 2);
        let a = add(&store, 0);
        let _pa = store.pin(&a, PinKind::Job).unwrap();
        let b = add(&store, 1);
        let r = store.reserve().expect("b is evictable now");
        let pb = store.pin(&b, PinKind::Save).unwrap();
        r.commit(2);
        assert_eq!(store.len(), 3, "one over the limit for a while");
        assert!(removed.lock().unwrap().is_empty());
        drop(pb);
        assert_eq!(*removed.lock().unwrap(), [1]);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn removal_runs_outside_the_lock() {
        // The callback may use the store itself; it would deadlock if the lock were held.
        let calls = Arc::new(AtomicUsize::new(0));
        let slot: Arc<Mutex<Option<SessionStore<u32>>>> = Arc::new(Mutex::new(None));
        let (c, s) = (Arc::clone(&calls), Arc::clone(&slot));
        let store = SessionStore::new(StoreLimits::default(), move |_: &u32| {
            if let Some(store) = s.lock().unwrap().as_ref() {
                let _ = store.len();
            }
            c.fetch_add(1, Ordering::SeqCst);
        });
        *slot.lock().unwrap() = Some(store.clone());
        let a = add(&store, 0);
        assert_eq!(store.discard(&a), Discard::Removed);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        slot.lock().unwrap().take();
    }
}
