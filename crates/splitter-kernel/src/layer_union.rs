//! Spatially ordered, parallel union of many small convex sweeps (the play pocket).
//!
//! The pocket is the union of one convex hull per surface triangle. Those hulls overlap their
//! neighbours heavily, so the cost of the Manifold unions depends on how local each batch is
//! and the batches are independent of each other. The union is associative and commutative,
//! hence the result does not depend on how it is grouped; the grouping here is a fixed function
//! of the (sorted) input, never of the number of threads, so every run builds the same tree.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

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
    let run = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        if i >= items.len() || failed.load(Ordering::Relaxed) {
            break;
        }
        let result = f(&items[i]);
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
