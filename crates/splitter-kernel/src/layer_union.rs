//! Spatially ordered, parallel union of many small convex sweeps (the play pocket).
//!
//! The pocket is the union of one convex hull per surface triangle. Those hulls overlap their
//! neighbours heavily, so the cost of the Manifold unions depends on how local each batch is
//! and the batches are independent of each other. The union is associative and commutative,
//! hence the result does not depend on how it is grouped; the grouping here is a fixed function
//! of the (sorted) input, never of the number of threads, so every run builds the same tree.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use splitter_mesh::math::Vec3;

use crate::kernel::KernelError;

/// Fan-in of the reduction levels above the first.
pub(super) const REDUCE_FAN_IN: usize = 8;
/// Most worker threads for the pocket; Manifold is built single-threaded here.
const MAX_THREADS: usize = 8;

/// Threads for the pocket unions (at least one).
pub(super) fn worker_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS)
}

/// Interleaves the low 21 bits of `v` with two zero bits between each.
fn spread(v: u64) -> u64 {
    let mut x = v & 0x1f_ffff;
    x = (x | x << 32) & 0x1f00000000ffff;
    x = (x | x << 16) & 0x1f0000ff0000ff;
    x = (x | x << 8) & 0x100f00f00f00f00f;
    x = (x | x << 4) & 0x10c30c30c30c30c3;
    (x | x << 2) & 0x1249249249249249
}

/// Order of `points` along a Morton curve over their common bounding box; ties by index, so the
/// order is deterministic.
pub(super) fn morton_order(points: &[Vec3]) -> Vec<usize> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let key = |p: &Vec3| -> u64 {
        let mut code = 0;
        for k in 0..3 {
            let span = hi[k] - lo[k];
            let unit = if span > 0.0 {
                (p[k] - lo[k]) / span
            } else {
                0.0
            };
            code |= spread((unit * 2_097_151.0) as u64) << k;
        }
        code
    };
    let mut order: Vec<(u64, usize)> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (key(p), i))
        .collect();
    order.sort_unstable();
    order.into_iter().map(|(_, i)| i).collect()
}

thread_local! {
    static PRIORITY: Cell<usize> = const { Cell::new(0) };
}

/// Ranks the work this thread starts against work of other threads when cores are short: the
/// lower the number, the earlier its union items get a core. Only timing depends on it.
pub fn set_thread_priority(rank: usize) {
    PRIORITY.with(|p| p.set(rank));
}

/// One core permit per hardware thread, shared by every `par_map` of the process, so objects
/// split side by side do not slow each other's long pole by dividing the cores evenly. Permits
/// go to the best (lowest) rank waiting.
struct Gate {
    state: Mutex<GateState>,
    wake: Condvar,
}

struct GateState {
    free: usize,
    waiting: BTreeMap<usize, usize>,
}

struct Permit(&'static Gate);

impl Gate {
    fn new(permits: usize) -> Self {
        Gate {
            state: Mutex::new(GateState {
                free: permits,
                waiting: BTreeMap::new(),
            }),
            wake: Condvar::new(),
        }
    }
}

fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    GATE.get_or_init(|| Gate::new(std::thread::available_parallelism().map_or(1, |n| n.get())))
}

fn acquire(rank: usize) -> Permit {
    acquire_from(gate(), rank)
}

fn acquire_from(gate: &'static Gate, rank: usize) -> Permit {
    let mut state = gate.state.lock().unwrap();
    *state.waiting.entry(rank).or_default() += 1;
    loop {
        if state.free > 0 && state.waiting.keys().next() == Some(&rank) {
            state.free -= 1;
            let count = state.waiting.get_mut(&rank).unwrap();
            *count -= 1;
            if *count == 0 {
                state.waiting.remove(&rank);
            }
            // The next rank may now be at the front.
            gate.wake.notify_all();
            return Permit(gate);
        }
        state = gate.wake.wait(state).unwrap();
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().free += 1;
        self.0.wake.notify_all();
    }
}

/// `f` over every item on up to `threads` threads; results keep the input order and the first
/// error (by input position) wins. A panic in a worker is propagated.
pub(super) fn par_map<I: Sync, O: Send>(
    items: &[I],
    threads: usize,
    f: impl Fn(&I) -> Result<O, KernelError> + Sync,
) -> Result<Vec<O>, KernelError> {
    let slots: Vec<Mutex<Option<Result<O, KernelError>>>> =
        items.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let failed = std::sync::atomic::AtomicBool::new(false);
    let rank = PRIORITY.with(Cell::get);
    let run = || loop {
        let permit = acquire(rank);
        let i = next.fetch_add(1, Ordering::Relaxed);
        if i >= items.len() || failed.load(Ordering::Relaxed) {
            break;
        }
        let result = f(&items[i]);
        drop(permit);
        if result.is_err() {
            failed.store(true, Ordering::Relaxed);
        }
        *slots[i].lock().unwrap() = Some(result);
    };
    let threads = threads.clamp(1, items.len().max(1));
    if threads == 1 {
        run();
    } else {
        std::thread::scope(|scope| {
            for _ in 1..threads {
                scope.spawn(run);
            }
            run();
        });
    }
    let mut out = Vec::with_capacity(items.len());
    for slot in slots {
        match slot.into_inner().unwrap() {
            Some(Ok(v)) => out.push(v),
            Some(Err(e)) => return Err(e),
            // Skipped after another item failed; that failure is found in a later slot.
            None => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morton_order_is_a_deterministic_permutation_that_keeps_neighbours_together() {
        let points: Vec<Vec3> = (0..1000)
            .map(|i| [(i * 7 % 10) as f64, (i * 3 % 10) as f64, (i % 10) as f64])
            .collect();
        let order = morton_order(&points);
        assert_eq!(order, morton_order(&points));
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..1000).collect::<Vec<_>>());
        // Identical points are adjacent, so equal grid cells are never interleaved.
        let keys: Vec<_> = order.iter().map(|&i| points[i].map(|v| v as i32)).collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut previous = None;
        for k in keys {
            if previous != Some(k) {
                assert!(seen.insert(k), "cell {k:?} appears in two runs");
            }
            previous = Some(k);
        }
        assert!(morton_order(&[]).is_empty());
    }

    #[test]
    fn permits_go_to_the_best_rank_first_and_never_exceed_their_number() {
        let gate: &'static Gate = Box::leak(Box::new(Gate::new(2)));
        let first = acquire_from(gate, 9);
        let second = acquire_from(gate, 9);
        let granted = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            // Worse ranks queue up first, the best rank last.
            let waiters: Vec<_> = [5usize, 3, 1]
                .into_iter()
                .map(|rank| {
                    let granted = &granted;
                    let waiting = rank;
                    let handle = scope.spawn(move || {
                        let permit = acquire_from(gate, rank);
                        granted.lock().unwrap().push(rank);
                        permit
                    });
                    // Wait (by state, not by time) until this rank is queued.
                    while !gate.state.lock().unwrap().waiting.contains_key(&waiting) {
                        std::thread::yield_now();
                    }
                    handle
                })
                .collect();
            assert_eq!(gate.state.lock().unwrap().free, 0);
            drop(first);
            // One permit went to rank 1; the others still wait.
            while granted.lock().unwrap().is_empty() {
                std::thread::yield_now();
            }
            assert_eq!(*granted.lock().unwrap(), vec![1]);
            drop(second);
            for waiter in waiters.into_iter().rev() {
                drop(waiter.join().unwrap());
            }
        });
        // Ranks 3 and 5 were granted in rank order once the second permit came back.
        assert_eq!(*granted.lock().unwrap(), vec![1, 3, 5]);
        assert_eq!(gate.state.lock().unwrap().free, 2);
    }

    #[test]
    fn par_map_keeps_order_and_reports_the_first_error_for_any_thread_count() {
        let items: Vec<u32> = (0..200).collect();
        for threads in [1, 2, 7] {
            let out = par_map(&items, threads, |v| Ok(v * 2)).unwrap();
            assert_eq!(out, items.iter().map(|v| v * 2).collect::<Vec<_>>());
            let err = par_map(&items, threads, |v| {
                if *v >= 50 {
                    Err(KernelError::ResourceLimit("x".into()))
                } else {
                    Ok(*v)
                }
            });
            assert!(matches!(err, Err(KernelError::ResourceLimit(_))));
        }
        assert!(par_map::<u32, u32>(&[], 4, |v| Ok(*v)).unwrap().is_empty());
    }
}
