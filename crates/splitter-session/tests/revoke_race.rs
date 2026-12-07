//! Revoking bridge access while a bridge request is still creating things. Whatever a request
//! created before the revoke must be gone (handles, proposals) or cancelled (jobs) when the revoke
//! returns, and nothing may be created afterwards. Each scenario runs 50 times on real threads; the
//! start is lined up with a barrier, the end of the revoke is signalled over a channel, no sleeps.
use splitter_session::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Barrier};
use std::thread;

const ROUNDS: usize = 50;

struct Bridge {
    gate: AccessGate,
    handles: Arc<HandleRegistry<u32>>,
    jobs: JobRegistry,
    proposals: Arc<ProposalBook<u32, ()>>,
}

fn bridge() -> Bridge {
    let gate = AccessGate::default();
    gate.open();
    Bridge {
        handles: Arc::new(HandleRegistry::new(
            Arc::new(ManualClock::new(0)),
            CatalogGeneration::default(),
            HandleConfig {
                ttl_ms: 60_000,
                max_handles: 1_000_000,
            },
            gate.clone(),
        )),
        jobs: JobRegistry::new(gate.clone()),
        proposals: Arc::new(ProposalBook::new(
            gate.clone(),
            ProposalLimits {
                per_owner: usize::MAX,
                total: usize::MAX,
            },
        )),
        gate,
    }
}

/// What a request thread made, and whether it made anything after it learned of the revoke.
struct Made {
    handles: Vec<String>,
    proposals: Vec<String>,
    jobs: Vec<JobGuard>,
    after_revoke: usize,
}

/// A bridge request loop: issue a handle, submit a proposal, start a job, again and again, until
/// it has seen the revoke and tried a few more times.
fn requests(
    b: &Bridge,
    owner: Owner,
    start: Arc<Barrier>,
    revoked: Arc<AtomicBool>,
) -> thread::JoinHandle<Made> {
    let (handles, jobs, proposals) = (b.handles.clone(), b.jobs.clone(), b.proposals.clone());
    thread::spawn(move || {
        let mut made = Made {
            handles: Vec::new(),
            proposals: Vec::new(),
            jobs: Vec::new(),
            after_revoke: 0,
        };
        start.wait();
        let mut tries_after = 0;
        while tries_after < 200 {
            let seen = revoked.load(Ordering::SeqCst);
            let mut created = 0;
            if let Ok(h) = handles.issue(HandleKind::Model, 1, owner) {
                made.handles.push(h);
                created += 1;
            }
            if let Ok(p) = proposals.submit(owner, 1) {
                made.proposals.push(p);
                created += 1;
            }
            if let Ok(j) = jobs.begin(owner) {
                made.jobs.push(j);
                created += 1;
            }
            if seen {
                made.after_revoke += created;
                tries_after += 1;
            }
        }
        made
    })
}

fn check_nothing_left(b: &Bridge, made: &Made) {
    assert_eq!(made.after_revoke, 0, "created after the revoke returned");
    for h in &made.handles {
        assert_eq!(
            b.handles.resolve(HandleKind::Model, h),
            Err(HandleError::Unknown),
            "a handle issued before the revoke survived it"
        );
    }
    assert!(b.handles.is_empty());
    assert!(b.proposals.is_empty(), "a proposal survived the revoke");
    for j in &made.jobs {
        assert!(
            j.token().is_cancelled(),
            "a bridge job survived the revoke uncancelled"
        );
    }
}

#[test]
fn switching_the_bridge_off_mid_request_leaves_nothing_50_times() {
    for _ in 0..ROUNDS {
        let b = bridge();
        let owner = b.gate.admit().unwrap();
        let start = Arc::new(Barrier::new(2));
        let revoked = Arc::new(AtomicBool::new(false));
        let worker = requests(&b, owner, start.clone(), revoked.clone());
        start.wait();
        let report = revoke_bridge(&b.gate, &b.handles, &b.jobs, &b.proposals);
        revoked.store(true, Ordering::SeqCst);
        let made = worker.join().unwrap();
        assert_eq!(report.connections, 1);
        check_nothing_left(&b, &made);
    }
}

#[test]
fn a_disconnect_mid_request_leaves_nothing_of_that_connection_50_times() {
    for _ in 0..ROUNDS {
        let b = bridge();
        let leaving = b.gate.admit().unwrap();
        let staying = b.gate.admit().unwrap();
        let kept = b.handles.issue(HandleKind::Model, 2, staying).unwrap();
        let kept_proposal = b.proposals.submit(staying, 2).unwrap();
        let kept_job = b.jobs.begin(staying).unwrap();
        let start = Arc::new(Barrier::new(2));
        let revoked = Arc::new(AtomicBool::new(false));
        let worker = requests(&b, leaving, start.clone(), revoked.clone());
        start.wait();
        revoke_connection(leaving, &b.gate, &b.handles, &b.jobs, &b.proposals);
        revoked.store(true, Ordering::SeqCst);
        let made = worker.join().unwrap();
        assert_eq!(made.after_revoke, 0);
        for h in &made.handles {
            assert_eq!(
                b.handles.resolve(HandleKind::Model, h),
                Err(HandleError::Unknown)
            );
        }
        for j in &made.jobs {
            assert!(j.token().is_cancelled());
        }
        // The other connection keeps everything.
        assert_eq!(b.handles.resolve(HandleKind::Model, &kept), Ok(2));
        assert_eq!(b.handles.len(), 1);
        assert_eq!(
            b.proposals.status(staying, &kept_proposal),
            Ok(ProposalState::Pending)
        );
        assert_eq!(b.proposals.len(), 1);
        assert!(!kept_job.token().is_cancelled());
    }
}

#[test]
fn an_approval_racing_a_revoke_never_starts_a_run_50_times() {
    for _ in 0..ROUNDS {
        let b = bridge();
        let owner = b.gate.admit().unwrap();
        let id = b.proposals.submit(owner, 9).unwrap();
        let start = Arc::new(Barrier::new(2));
        let (tx, rx) = channel();
        let app = {
            let (proposals, jobs, start) = (b.proposals.clone(), b.jobs.clone(), start.clone());
            let id = id.clone();
            thread::spawn(move || {
                start.wait();
                // What the app does when the user clicks "approve": approve, start a job, mark
                // the proposal running. Any step may meet the revoke.
                let started = proposals
                    .approve(&id)
                    .ok()
                    .and_then(|(o, _)| jobs.begin(o).ok())
                    .and_then(|job| proposals.start(&id, job.id()).ok().map(|()| job));
                tx.send(()).unwrap();
                started
            })
        };
        start.wait();
        revoke_bridge(&b.gate, &b.handles, &b.jobs, &b.proposals);
        rx.recv().unwrap();
        let started = app.join().unwrap();
        // Either the run got in before the revoke (then its job is cancelled and its result will
        // not be published), or it never started.
        if let Some(job) = &started {
            assert!(job.token().is_cancelled());
            assert!(b.proposals.finish(&id, Ok(())).is_err());
        }
        assert!(b.proposals.is_empty());
        assert_eq!(b.proposals.status(owner, &id), Err(ProposalError::Revoked));
    }
}

#[test]
fn a_revoked_gate_turned_on_again_does_not_revive_old_connections() {
    let b = bridge();
    let old = b.gate.admit().unwrap();
    revoke_bridge(&b.gate, &b.handles, &b.jobs, &b.proposals);
    b.gate.open();
    assert_eq!(
        b.handles.issue(HandleKind::Model, 1, old),
        Err(IssueError::Revoked)
    );
    assert_eq!(b.jobs.begin(old).err(), Some(JobRefused::Revoked));
    assert_eq!(b.proposals.submit(old, 1), Err(ProposalError::Revoked));
    let new = b.gate.admit().unwrap();
    assert!(b.handles.issue(HandleKind::Model, 1, new).is_ok());
}
