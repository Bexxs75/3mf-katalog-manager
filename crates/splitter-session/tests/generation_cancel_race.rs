//! A catalog replacement racing a bridge read, and the window's cancel racing the start of an
//! approved run. Each scenario runs 50 times on real threads, lined up with a barrier, no sleeps.
use splitter_session::*;
use std::sync::{Arc, Barrier};
use std::thread;

const ROUNDS: usize = 50;

fn registry(generation: CatalogGeneration) -> (Arc<HandleRegistry<u32>>, Owner) {
    let gate = AccessGate::default();
    gate.open();
    let owner = gate.admit().unwrap();
    let registry = HandleRegistry::new(
        Arc::new(ManualClock::new(0)),
        generation,
        HandleConfig {
            ttl_ms: 60_000,
            max_handles: 1_000_000,
        },
        gate,
    );
    (Arc::new(registry), owner)
}

/// What was measured in one catalog never resolves through a handle in the next one: a handle
/// for it is either refused or carries the old generation and resolves as stale.
#[test]
fn a_measurement_racing_a_catalog_replacement_never_gets_a_live_handle_of_the_new_catalog_50_times()
{
    for _ in 0..ROUNDS {
        let generation = CatalogGeneration::default();
        let (handles, owner) = registry(generation.clone());
        let start = Arc::new(Barrier::new(2));
        let reader = {
            let (handles, start) = (handles.clone(), start.clone());
            thread::spawn(move || {
                start.wait();
                let mut issued = Vec::new();
                for _ in 0..200 {
                    // Read the source, measure, then hand out a handle for what was measured.
                    let measured_in = handles.generation().current();
                    if let Ok(h) = handles.issue_in(HandleKind::Model, 1, owner, measured_in) {
                        issued.push((h, measured_in));
                    }
                }
                issued
            })
        };
        start.wait();
        let replaced = generation.bump();
        let issued = reader.join().unwrap();
        for (h, measured_in) in issued {
            let resolved = handles.resolve(HandleKind::Model, &h);
            if measured_in == replaced {
                assert_eq!(resolved, Ok(1));
            } else {
                assert_eq!(
                    resolved,
                    Err(HandleError::Stale),
                    "old measurement, new catalog"
                );
            }
        }
    }
}

/// The window's cancel either reaches the job of the approved run, or the run never starts.
#[test]
fn a_cancel_racing_the_start_of_an_approved_run_never_leaves_it_running_50_times() {
    for _ in 0..ROUNDS {
        let gate = AccessGate::default();
        gate.open();
        let owner = gate.admit().unwrap();
        let jobs = JobRegistry::new(gate.clone());
        let proposals: Arc<ProposalBook<u32, ()>> =
            Arc::new(ProposalBook::new(gate.clone(), ProposalLimits::default()));
        let id = proposals.submit(owner, 1).unwrap();
        proposals.approve(&id).unwrap();
        let start = Arc::new(Barrier::new(2));
        let runner = {
            let (proposals, jobs, start, id) =
                (proposals.clone(), jobs.clone(), start.clone(), id.clone());
            thread::spawn(move || {
                let job = jobs.begin_exclusive(owner).unwrap();
                start.wait();
                proposals.start(&id, job.id()).ok().map(|()| job)
            })
        };
        start.wait();
        let cancelled = proposals.cancel_for_app(&id);
        if let Ok(Some(job)) = cancelled {
            jobs.cancel(job);
        }
        let started = runner.join().unwrap();
        if let Some(job) = started {
            // Started before the cancel came: the cancel saw it running and cancelled its job,
            // or it was marked and the start was refused (then `started` is none).
            assert!(job.token().is_cancelled(), "a cancelled run goes on");
        }
        // An unrelated job of the window is never hit.
        let window = jobs.begin(Owner::Ui).unwrap();
        let _ = proposals.cancel_for_app(&id);
        assert!(!window.token().is_cancelled());
    }
}
