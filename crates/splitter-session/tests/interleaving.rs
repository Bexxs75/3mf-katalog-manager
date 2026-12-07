//! Interleavings of the window, a bridge (MCP-like) client and discards, run on real threads. The
//! order is forced with channels and barriers, never with sleeps; time comes from a manual clock.
use serde_json::json;
use splitter_plan::PlanContext;
use splitter_plan::{map_plan, parse_plan, validate, ConnectorRun, Handle, MapError, ModelLimits};
use splitter_session::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "splitter-session-it-{name}-{}",
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A session as the catalog keeps it: a folder with the run's files.
struct Sess {
    dir: PathBuf,
}

fn folder_store(keep: usize, max: usize) -> SessionStore<Sess> {
    SessionStore::new(
        StoreLimits {
            keep_unpinned: keep,
            max_sessions: max,
        },
        |s: &Sess| {
            let _ = std::fs::remove_dir_all(&s.dir);
        },
    )
}

/// A finished run: its folder under `root` with one part file, stored as a new session.
fn finished_run(store: &SessionStore<Sess>, root: &Path) -> String {
    let reservation = store.reserve().unwrap();
    let id = reservation.id().to_string();
    let dir = root.join(&id);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    std::fs::write(dir.join("out").join("part-01.3mf"), b"part").unwrap();
    reservation.commit(Sess { dir });
    id
}

fn part_of(store: &SessionStore<Sess>, id: &str) -> PathBuf {
    store
        .pin(id, PinKind::Read)
        .unwrap()
        .dir
        .join("out")
        .join("part-01.3mf")
}

#[test]
fn ui_save_against_bridge_completion_against_discard() {
    let root = TempDir::new("save");
    let store = folder_store(2, 8);
    let cut = finished_run(&store, &root.0);
    let part = part_of(&store, &cut);

    let (pinned_tx, pinned_rx) = channel();
    let (go_tx, go_rx) = channel::<()>();
    let save_finished = Arc::new(AtomicBool::new(false));

    // The window saves the cut: it pins the session and copies its files (blocked on `go`).
    let save = {
        let store = store.clone();
        let cut = cut.clone();
        let finished = Arc::clone(&save_finished);
        thread::spawn(move || {
            let pin = store.pin(&cut, PinKind::Save).unwrap();
            pinned_tx.send(()).unwrap();
            go_rx.recv().unwrap();
            let bytes = std::fs::read(pin.dir.join("out").join("part-01.3mf"))
                .expect("the files of a session being saved stay");
            finished.store(true, Ordering::SeqCst);
            drop(pin);
            bytes
        })
    };
    pinned_rx.recv().unwrap();

    // A bridge client completes two runs meanwhile; without the pin the cut would be evicted.
    let bridge = {
        let store = store.clone();
        let root = root.0.clone();
        thread::spawn(move || [finished_run(&store, &root), finished_run(&store, &root)])
    };
    let bridge_runs = bridge.join().unwrap();
    assert!(store.contains(&cut), "pinned by the save, so not evicted");
    assert!(part.is_file());

    // The window discards the cut while the save still runs: deferred, not deleted.
    assert_eq!(store.discard(&cut), Discard::Deferred);
    assert!(part.is_file());
    assert_eq!(store.pin(&cut, PinKind::Read).err(), Some(StoreError::Gone));

    let waiter = {
        let store = store.clone();
        let cut = cut.clone();
        let finished = Arc::clone(&save_finished);
        thread::spawn(move || {
            store.wait_removed(&cut);
            assert!(
                finished.load(Ordering::SeqCst),
                "removed only after the save"
            );
        })
    };
    go_tx.send(()).unwrap();
    assert_eq!(save.join().unwrap(), b"part");
    waiter.join().unwrap();
    assert!(
        !part.exists(),
        "the discard is carried out after the last reader"
    );
    for id in &bridge_runs {
        assert!(store.contains(id));
    }
}

#[test]
fn eviction_against_a_running_job_and_all_pinned_is_an_error() {
    let root = TempDir::new("evict");
    let store = folder_store(1, 3);
    let input = finished_run(&store, &root.0);
    let input_part = part_of(&store, &input);

    let (pinned_tx, pinned_rx) = channel();
    let (go_tx, go_rx) = channel::<()>();
    // A job reads the earlier session (connectors on a cut) while new results arrive.
    let job = {
        let store = store.clone();
        let input = input.clone();
        thread::spawn(move || {
            let pin = store.pin(&input, PinKind::Job).unwrap();
            pinned_tx.send(()).unwrap();
            go_rx.recv().unwrap();
            std::fs::read(pin.dir.join("out").join("part-01.3mf")).is_ok()
        })
    };
    pinned_rx.recv().unwrap();
    let a = finished_run(&store, &root.0);
    let b = finished_run(&store, &root.0);
    assert!(
        !store.contains(&a),
        "the oldest unpinned one went, not the job's input"
    );
    assert!(store.contains(&input) && store.contains(&b));

    // Pin everything that is left: a new session now has no room and nothing is deleted.
    let hold_b = store.pin(&b, PinKind::Preview).unwrap();
    let c = finished_run(&store, &root.0);
    let hold_c = store.pin(&c, PinKind::Proposal).unwrap();
    assert_eq!(store.len(), 3);
    assert_eq!(store.reserve().err(), Some(StoreError::AllPinned));
    assert!(input_part.is_file());

    go_tx.send(()).unwrap();
    assert!(job.join().unwrap(), "the job read its input to the end");
    // The job's pin is gone, but the input is the only unpinned session (keep_unpinned = 1).
    assert!(store.contains(&input));
    drop(hold_b);
    assert!(
        !store.contains(&input),
        "two unpinned now, the older one goes"
    );
    assert!(!input_part.exists());
    drop(hold_c);
    assert!(store.reserve().is_ok());
}

fn plan_text(model: &str, printer: &str) -> String {
    json!({
        "schemaVersion": 1, "model": model, "printer": printer,
        "steps": [
            {"op": "cut", "planes": [{"kind": "axis", "axis": "x", "offsetMm": 200}],
             "cap": true, "separatePieces": false},
            {"op": "fit", "orientation": "free", "cutDirections": "arbitrary",
             "bedRotation": "axis_only", "minWallMm": 2, "minPartMm": 10, "maxParts": 8,
             "partGapMm": 2}
        ]
    })
    .to_string()
}

fn printer_spec(keep_out: bool) -> serde_json::Value {
    let keep_outs = if keep_out {
        json!([{"x": 0, "y": 0, "w": 20, "d": 20}])
    } else {
        json!([])
    };
    json!({"name": "P", "kind": "filament", "bed": {"shape": "rect", "width": 256, "depth": 256},
        "height": 256, "margin": 2, "keepOuts": keep_outs, "catalog": null})
}

struct Proposal {
    pin: SessionPin<Sess>,
    binding: ApprovalBinding,
    model: String,
    printer: String,
    request: RunRequest,
}

fn context_for(model: &str, printer: &str) -> PlanContext {
    let mut context = PlanContext::default();
    context.models.insert(
        Handle::new(model).unwrap(),
        ModelLimits {
            bbox_min: [0.0; 3],
            bbox_max: [600.0, 50.0, 20.0],
            object_ids: [1].into_iter().collect(),
        },
    );
    context.printers.insert(Handle::new(printer).unwrap());
    context
}

/// An open proposal as phase 1 will hold it: a pinned preview session, handles for model and
/// printer, and the approval binding of the model file and the printer spec.
fn open_proposal(
    root: &TempDir,
    store: &SessionStore<Sess>,
    handles: &HandleRegistry<HandleTarget>,
    clock: &ManualClock,
) -> Proposal {
    let model_file = root.0.join("model.stl");
    std::fs::write(&model_file, b"solid m\nendsolid m\n").unwrap();
    let preview = finished_run(store, &root.0);
    let pin = store.pin(&preview, PinKind::Proposal).unwrap();
    let model = handles
        .issue(HandleKind::Model, HandleTarget::Model(7), Owner::Bridge(1))
        .unwrap();
    let printer = handles
        .issue(
            HandleKind::Printer,
            HandleTarget::Printer("p1".into()),
            Owner::Bridge(1),
        )
        .unwrap();
    let request = RunRequest {
        model: 7,
        objects: vec![],
        connectors: None,
        params: json!({"plan": plan_text(&model, &printer)}),
    };
    let binding = ApprovalBinding::new(
        &request,
        InputSnapshot::capture(&[model_file]).unwrap(),
        Some(&printer_spec(true)),
        handles.generation().current(),
        clock.now_ms(),
        10 * 60 * 1000,
    );
    Proposal {
        pin,
        binding,
        model,
        printer,
        request,
    }
}

fn no_runs(_: &str) -> Option<ConnectorRun> {
    None
}

#[test]
fn approved_plan_maps_with_the_frozen_printer_and_verified_input_copy() {
    let root = TempDir::new("approved");
    let store = folder_store(2, 8);
    let clock = Arc::new(ManualClock::new(5_000));
    let handles = HandleRegistry::new(
        clock.clone(),
        CatalogGeneration::default(),
        HandleConfig::default(),
    );
    let p = open_proposal(&root, &store, &handles, &clock);
    let current = printer_spec(true);
    let context = ApprovalContext {
        generation: handles.generation().current(),
        now_ms: clock.now_ms(),
        printer: Some(&current),
    };
    let run_dir = root.0.join("run");
    std::fs::create_dir_all(&run_dir).unwrap();
    let inputs = p
        .binding
        .verify_and_materialize(&p.request, &context, &run_dir)
        .unwrap();
    let outputs = [run_dir.join("0"), run_dir.join("1")];
    let resolver = ApprovedResolver::new(&p.binding, &handles, &inputs, &outputs, &no_runs);
    let plan = validate(
        parse_plan(&plan_text(&p.model, &p.printer)).unwrap(),
        &context_for(&p.model, &p.printer),
    )
    .unwrap();
    let ops = map_plan(&plan, &resolver).unwrap();
    assert_eq!(ops.len(), 2);
    let cut = ops[0].op.args();
    assert_eq!(cut["input"], json!(inputs[0].to_string_lossy()));
    let fit = ops[1].op.args();
    assert_eq!(fit["printer"]["keepOuts"], printer_spec(true)["keepOuts"]);
    assert_eq!(resolver.error(), None);
    drop(p.pin);
}

#[test]
fn handle_expiry_during_a_run_does_not_touch_the_running_job() {
    let root = TempDir::new("expiry");
    let store = folder_store(1, 4);
    let clock = Arc::new(ManualClock::new(0));
    let handles: HandleRegistry<HandleTarget> = HandleRegistry::new(
        clock.clone(),
        CatalogGeneration::default(),
        HandleConfig {
            ttl_ms: 1_000,
            max_handles: 16,
        },
    );
    let session = finished_run(&store, &root.0);
    let run_handle = handles
        .issue(
            HandleKind::Run,
            HandleTarget::Session(session.clone()),
            Owner::Bridge(1),
        )
        .unwrap();

    let (started_tx, started_rx) = channel();
    let (go_tx, go_rx) = channel::<()>();
    let job = {
        let store = store.clone();
        let target = handles.resolve(HandleKind::Run, &run_handle).unwrap();
        thread::spawn(move || {
            let HandleTarget::Session(id) = target else {
                unreachable!()
            };
            // The job resolved its handle at its start and pins what it reads.
            let pin = store.pin(&id, PinKind::Job).unwrap();
            started_tx.send(()).unwrap();
            go_rx.recv().unwrap();
            std::fs::read(pin.dir.join("out").join("part-01.3mf")).unwrap()
        })
    };
    started_rx.recv().unwrap();
    clock.advance(1_000);
    assert_eq!(
        handles.resolve(HandleKind::Run, &run_handle),
        Err(HandleError::Expired),
        "a new request with the handle is refused"
    );
    // New sessions arrive; the job's session is pinned and stays.
    finished_run(&store, &root.0);
    finished_run(&store, &root.0);
    assert!(store.contains(&session));
    go_tx.send(()).unwrap();
    assert_eq!(job.join().unwrap(), b"part");
    // Unpinned now and the oldest: evicted (keep_unpinned = 1 is exceeded).
    assert!(!store.contains(&session));
    let resolver_target = handles.resolve(HandleKind::Run, &run_handle);
    assert_eq!(resolver_target, Err(HandleError::Expired));
}

#[test]
fn cancelling_one_job_leaves_the_other_running() {
    let jobs = JobRegistry::default();
    let ui = jobs.begin_exclusive(Owner::Ui).unwrap();
    let bridge = jobs.begin(Owner::Bridge(1));
    let bridge_id = bridge.id();
    // Each job polls its own flag before each step, as the engine client does, and reports every
    // step it did; the test waits for each report, so the order is fixed.
    type Report = std::sync::mpsc::Sender<Result<usize, usize>>;
    let worker = |job: JobGuard, steps: std::sync::mpsc::Receiver<()>, report: Report| {
        thread::spawn(move || {
            let flag = job.token().flag();
            let mut count = 0;
            for () in steps {
                if flag.load(Ordering::SeqCst) {
                    report.send(Err(count)).unwrap();
                    return;
                }
                count += 1;
                report.send(Ok(count)).unwrap();
            }
        })
    };
    let (ui_steps, ui_rx) = channel();
    let (bridge_steps, bridge_rx) = channel();
    let (ui_tx, ui_report) = channel();
    let (bridge_tx, bridge_report) = channel();
    let a = worker(ui, ui_rx, ui_tx);
    let b = worker(bridge, bridge_rx, bridge_tx);
    for n in 1..=3 {
        ui_steps.send(()).unwrap();
        bridge_steps.send(()).unwrap();
        assert_eq!(ui_report.recv().unwrap(), Ok(n));
        assert_eq!(bridge_report.recv().unwrap(), Ok(n));
    }
    // Cancel the bridge job only; the window's job keeps going.
    assert!(jobs.cancel(bridge_id));
    bridge_steps.send(()).unwrap();
    assert_eq!(bridge_report.recv().unwrap(), Err(3));
    for n in 4..=6 {
        ui_steps.send(()).unwrap();
        assert_eq!(ui_report.recv().unwrap(), Ok(n));
    }
    drop(ui_steps);
    a.join().unwrap();
    b.join().unwrap();
    // The window's cancel button (cancel_owner) never reaches a bridge job either.
    let ui = jobs.begin_exclusive(Owner::Ui).unwrap();
    let other = jobs.begin(Owner::Bridge(2));
    assert_eq!(jobs.cancel_owner(Owner::Ui), 1);
    assert!(ui.token().is_cancelled() && !other.token().is_cancelled());
}

#[test]
fn catalog_generation_rises_while_a_proposal_is_open() {
    let root = TempDir::new("generation");
    let store = folder_store(2, 8);
    let clock = Arc::new(ManualClock::new(5_000));
    let handles = Arc::new(HandleRegistry::new(
        clock.clone(),
        CatalogGeneration::default(),
        HandleConfig::default(),
    ));
    let p = open_proposal(&root, &store, &handles, &clock);
    // The catalog is reset from another thread while the proposal waits for approval.
    let generation = handles.generation().clone();
    thread::spawn(move || generation.bump()).join().unwrap();

    assert_eq!(
        handles.resolve(HandleKind::Model, &p.model),
        Err(HandleError::Stale)
    );
    let current = printer_spec(true);
    let context = ApprovalContext {
        generation: handles.generation().current(),
        now_ms: clock.now_ms(),
        printer: Some(&current),
    };
    assert_eq!(
        p.binding.verify_before_run(&p.request, &context),
        Err(ApprovalError::CatalogChanged)
    );
    // Even if an executor skipped the check, the mapping cannot resolve the stale handles.
    let inputs = [root.0.join("model.stl")];
    let outputs = [root.0.join("o0"), root.0.join("o1")];
    let resolver = ApprovedResolver::new(&p.binding, &handles, &inputs, &outputs, &no_runs);
    let plan = validate(
        parse_plan(&plan_text(&p.model, &p.printer)).unwrap(),
        &context_for(&p.model, &p.printer),
    )
    .unwrap();
    assert_eq!(
        map_plan(&plan, &resolver).err(),
        Some(MapError::UnresolvedHandle { step: None })
    );
    assert_eq!(
        resolver.error(),
        Some(ResolveError::Handle(HandleError::Stale))
    );
    // A changed printer also ends the approval (the keep-out zone went away).
    let changed = printer_spec(false);
    let same_generation = ApprovalContext {
        generation: p.binding.generation(),
        printer: Some(&changed),
        ..context
    };
    assert_eq!(
        p.binding.verify_before_run(&p.request, &same_generation),
        Err(ApprovalError::PrinterChanged)
    );
    let preview = p.pin.id().to_string();
    assert_eq!(
        store.discard(&preview),
        Discard::Deferred,
        "the proposal still shows it"
    );
    drop(p.pin);
    assert!(!store.contains(&preview));
}

/// A session that records its removal, to catch a removal while someone holds a pin.
struct Probe {
    removed: AtomicBool,
}

#[test]
fn many_threads_never_lose_a_pinned_session() {
    const THREADS: usize = 8;
    const ROUNDS: usize = 400;
    let removals = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&removals);
    let store: SessionStore<Probe> = SessionStore::new(
        StoreLimits {
            keep_unpinned: 2,
            max_sessions: 6,
        },
        move |p: &Probe| {
            assert!(!p.removed.swap(true, Ordering::SeqCst), "removed twice");
            counted.fetch_add(1, Ordering::SeqCst);
        },
    );
    let ids = Arc::new(Mutex::new(Vec::<String>::new()));
    let created = Arc::new(AtomicUsize::new(0));
    let start = Arc::new(Barrier::new(THREADS));
    let workers: Vec<_> = (0..THREADS)
        .map(|t| {
            let (store, ids, created, start) = (
                store.clone(),
                Arc::clone(&ids),
                Arc::clone(&created),
                Arc::clone(&start),
            );
            thread::spawn(move || {
                // A small deterministic generator per thread (no clock, no OS randomness).
                let mut seed = 0x9e37_79b9_7f4a_7c15_u64 ^ (t as u64 + 1);
                let mut next = move || {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    seed
                };
                let mut held: Vec<SessionPin<Probe>> = Vec::new();
                start.wait();
                for _ in 0..ROUNDS {
                    match next() % 5 {
                        0 => {
                            if let Ok(r) = store.reserve() {
                                ids.lock().unwrap().push(r.id().to_string());
                                created.fetch_add(1, Ordering::SeqCst);
                                if next() % 2 == 0 {
                                    held.push(r.commit_pinned(
                                        Probe {
                                            removed: AtomicBool::new(false),
                                        },
                                        PinKind::Preview,
                                    ));
                                } else {
                                    r.commit(Probe {
                                        removed: AtomicBool::new(false),
                                    });
                                }
                            }
                        }
                        1 | 2 => {
                            let id = {
                                let ids = ids.lock().unwrap();
                                (!ids.is_empty()).then(|| ids[next() as usize % ids.len()].clone())
                            };
                            if let Some(pin) = id.and_then(|id| store.pin(&id, PinKind::Job).ok()) {
                                held.push(pin);
                            }
                        }
                        3 => {
                            let id = {
                                let ids = ids.lock().unwrap();
                                (!ids.is_empty()).then(|| ids[next() as usize % ids.len()].clone())
                            };
                            if let Some(id) = id {
                                store.discard(&id);
                            }
                        }
                        _ => {
                            if !held.is_empty() {
                                let n = next() as usize % held.len();
                                held.swap_remove(n);
                            }
                        }
                    }
                    for pin in &held {
                        assert!(
                            !pin.removed.load(Ordering::SeqCst),
                            "pinned session removed"
                        );
                    }
                }
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap();
    }
    // All pins are gone: every discard is carried out and at most keep_unpinned remain.
    assert!(store.len() <= 2, "left: {}", store.len());
    assert_eq!(
        removals.load(Ordering::SeqCst) + store.len(),
        created.load(Ordering::SeqCst),
        "each session removed exactly once or still there"
    );
}
