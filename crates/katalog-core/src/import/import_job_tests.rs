//! Contract-level tests of the import worker with real SQLite and bounded fakes.
use super::*;
use std::sync::mpsc;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "import_job_contract_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn stl(&self, seed: u32) -> PathBuf {
        let path = self.0.join(format!("model_{seed}.stl"));
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&1u32.to_le_bytes());
        let s = seed as f32;
        for value in [
            0.0f32,
            0.0,
            1.0,
            0.0,
            0.0,
            s,
            10.0,
            0.0,
            s,
            0.0,
            10.0,
            s + 1.0,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn finish_models(service: &ImportJobs, job: &ImportJob, conn: &mut Connection, paths: &[PathBuf]) {
    let error = run_models(service, job, &mut &mut *conn, paths, &[])
        .err()
        .map(|error| ImportJobError {
            kind: "database".into(),
            message: error.message,
        });
    job.finish(error);
}
fn assert_partition(result: &ImportJobResult, known: usize) {
    let counts = &result.counts;
    assert_eq!(counts.known, known);
    assert_eq!(
        counts.imported
            + counts.imported_not_placed
            + counts.duplicate
            + counts.skipped
            + counts.archive,
        known
    );
    assert_eq!(
        result.groups.imported.len()
            + result.groups.imported_not_placed.len()
            + result.groups.duplicate.len()
            + result.groups.skipped.len()
            + result.groups.archive.len(),
        known
    );
}

#[test]
fn contract_01_scan_limit_keeps_terminal_partition_of_known_candidates() {
    let fixture = Fixture::new();
    let paths: Vec<_> = (0..4).map(|i| fixture.stl(i)).collect();
    let service = ImportJobs {
        scan_limit: 2,
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, &paths);
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Cancelled);
    assert!(!result.scan_complete);
    assert_partition(&result, 2);
    assert_eq!(result.groups.skipped.len(), 2);
    assert!(result
        .groups
        .skipped
        .iter()
        .all(|s| s.reason == "notStarted"));
    assert!(db::list_files(&conn).unwrap().is_empty());
}

struct BlockingReader {
    calls: AtomicU64,
    entered: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl ImportReader for BlockingReader {
    fn read(&self, path: &Path) -> CmdResult<NewFile> {
        if self.calls.fetch_add(1, Ordering::Relaxed) == 1 {
            self.entered.send(()).unwrap();
            self.release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .expect("test releases blocked reader");
        }
        FileReader.read(path)
    }
}

#[test]
fn contract_05_cancel_is_immediate_during_read_and_commits_read_batch() {
    let fixture = Fixture::new();
    let paths: Vec<_> = (0..3).map(|i| fixture.stl(i)).collect();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let reader = Arc::new(BlockingReader {
        calls: AtomicU64::new(0),
        entered: entered_tx,
        release: Mutex::new(release_rx),
    });
    let service = ImportJobs {
        reader: reader.clone(),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let conn = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let mut conn = db::connect_in_memory().unwrap();
            finish_models(&service, &job, &mut conn, &paths);
            conn
        });
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker reaches second read");
        let before = job.progress();
        let start = Instant::now();
        let response = service.cancel(&job.id);
        let elapsed = start.elapsed();
        release_tx.send(()).unwrap();
        let conn = worker.join().unwrap();
        assert_eq!(
            before.in_flight, 1,
            "first parsed file is pending its commit"
        );
        assert_eq!(before.done, 0, "uncommitted work must not be published");
        assert_eq!(response, Some(ImportState::Cancelling));
        assert!(
            elapsed <= Duration::from_millis(200),
            "control path took {elapsed:?}"
        );
        conn
    });
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Cancelled);
    assert_eq!(
        reader.calls.load(Ordering::Relaxed),
        2,
        "third file must never be read"
    );
    assert_eq!(result.groups.imported.len(), 2);
    assert_eq!(db::list_files(&conn).unwrap().len(), 2);
    assert_eq!(result.groups.skipped.len(), 1);
    assert_eq!(result.groups.skipped[0].path, paths[2].to_string_lossy());
    assert_eq!(result.groups.skipped[0].reason, "notStarted");
    assert_partition(&result, 3);
}

struct MissingTarget;
impl TargetChecker for MissingTarget {
    fn exists(&self, _: &Path) -> bool {
        false
    }
}
#[test]
fn contract_06_missing_target_keeps_import_at_original_path() {
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let target_id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs {
        target: Arc::new(MissingTarget),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Files, Some(target_id.to_string()), true, None)
        .unwrap();
    service.next().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Finished);
    assert_eq!(result.groups.imported_not_placed.len(), 1);
    assert_eq!(result.groups.imported_not_placed[0].reason, "targetMissing");
    assert_eq!(
        result.groups.imported_not_placed[0].path,
        path.to_string_lossy()
    );
    assert!(path.exists());
    assert!(!target.join(path.file_name().unwrap()).exists());
    let rows = db::list_files(&conn).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, path.to_string_lossy());
    assert_eq!(rows[0].folder_id, None);
    assert_partition(&result, 1);
}

#[test]
fn contract_13_files_without_catalog_root_import_without_placement() {
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Finished);
    assert!(!result.placement_required);
    assert_eq!(result.groups.imported.len(), 1);
    assert_eq!(result.groups.imported[0].folder_id, None);
    assert_eq!(result.groups.imported[0].path, path.to_string_lossy());
    assert!(result.groups.imported_not_placed.is_empty());
    assert_eq!(db::list_files(&conn).unwrap()[0].folder_id, None);
    assert_partition(&result, 1);
}

struct CancelAfterRead(Arc<ImportJob>);
impl ImportReader for CancelAfterRead {
    fn read(&self, path: &Path) -> CmdResult<NewFile> {
        let file = FileReader.read(path)?;
        self.0.cancel.store(true, Ordering::Release);
        Ok(file)
    }
}
#[test]
fn contract_05_database_failure_on_cancellation_commit_takes_priority() {
    let fixture = Fixture::new();
    let paths = vec![fixture.stl(0), fixture.stl(1)];
    let mut service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.reader = Arc::new(CancelAfterRead(job.clone()));
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    conn.execute_batch("PRAGMA query_only = ON;").unwrap();
    finish_models(&service, &job, &mut conn, &paths);
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Failed);
    assert_eq!(result.job_error.as_ref().unwrap().kind, "database");
    assert!(db::list_files(&conn).unwrap().is_empty());
    assert_partition(&result, 2);
    assert_eq!(result.groups.skipped.len(), 2);
}

#[derive(Default)]
struct TestClock(AtomicU64);
impl ImportClock for TestClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}
#[derive(Default)]
struct RecordedEvents(Mutex<Vec<(Instant, String, serde_json::Value)>>);
impl ImportEvents for RecordedEvents {
    fn emit(&self, name: &str, payload: serde_json::Value) {
        self.0
            .lock()
            .unwrap()
            .push((Instant::now(), name.to_string(), payload));
    }
}

#[test]
fn contract_08_heartbeat_continues_during_five_second_blocked_read() {
    let fixture = Fixture::new();
    let paths = vec![fixture.stl(0), fixture.stl(1)];
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let events = Arc::new(RecordedEvents::default());
    let clock = Arc::new(TestClock::default());
    let service = ImportJobs {
        reader: Arc::new(BlockingReader {
            calls: AtomicU64::new(0),
            entered: entered_tx,
            release: Mutex::new(release_rx),
        }),
        events: events.clone(),
        clock: clock.clone(),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let (blocked_at, released_at) = std::thread::scope(|scope| {
        let heart = scope.spawn(|| heartbeat(job.clone()));
        let worker = scope.spawn(|| {
            let mut conn = db::connect_in_memory().unwrap();
            finish_models(&service, &job, &mut conn, &paths);
        });
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("second read blocked");
        clock.0.store(5000, Ordering::Relaxed);
        let blocked_at = Instant::now();
        std::thread::sleep(Duration::from_secs(5));
        let released_at = Instant::now();
        release_tx.send(()).unwrap();
        worker.join().unwrap();
        heart.join().unwrap();
        (blocked_at, released_at)
    });
    let events = events.0.lock().unwrap();
    let progress: Vec<_> = events
        .iter()
        .filter(|(time, name, _)| {
            name == "import://progress" && *time >= blocked_at && *time <= released_at
        })
        .collect();
    // One event per 250 ms sleep gives 20 in five seconds. macOS wakes a sleeping thread
    // noticeably late on a shared runner, so fewer fit there; that the beat never pauses
    // is what the gap check below proves on every system.
    let at_least = if cfg!(target_os = "macos") { 14 } else { 18 };
    assert!(
        progress.len() >= at_least,
        "heartbeat stopped while read was blocked: {} events",
        progress.len()
    );
    assert!(
        progress.len() <= 20,
        "heartbeat exceeds four events per second: {} events",
        progress.len()
    );
    let mut previous = blocked_at;
    for (at, _, payload) in progress {
        assert!(*at - previous <= Duration::from_millis(500));
        previous = *at;
        assert_eq!(payload["state"], "importing");
        assert_eq!(payload["inFlight"], 1);
        assert_eq!(payload["done"], 0);
        assert_eq!(payload["counts"]["imported"], 0);
        assert_eq!(payload["elapsedMs"], 5000);
        assert_eq!(payload["current"], paths[1].to_string_lossy().as_ref());
        assert!(payload.get("percent").is_none());
        assert!(payload.get("percentage").is_none());
    }
    assert!(released_at - previous <= Duration::from_millis(500));
    assert_eq!(
        events
            .iter()
            .filter(|(_, name, _)| name == "import://finished")
            .count(),
        1
    );
}

#[test]
fn contract_08_thousand_small_files_do_not_emit_per_batch_progress() {
    let fixture = Fixture::new();
    let paths: Vec<_> = (0..1000).map(|i| fixture.stl(i)).collect();
    let events = Arc::new(RecordedEvents::default());
    let service = ImportJobs {
        events: events.clone(),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let start = Instant::now();
    std::thread::scope(|scope| {
        let heart = scope.spawn(|| heartbeat(job.clone()));
        let mut conn = db::connect_in_memory().unwrap();
        finish_models(&service, &job, &mut conn, &paths);
        assert_eq!(db::list_files(&conn).unwrap().len(), 1000);
        heart.join().unwrap();
    });
    let elapsed = start.elapsed();
    let events = events.0.lock().unwrap();
    let progress_count = events
        .iter()
        .filter(|(_, name, _)| name == "import://progress")
        .count();
    // queued/scanning/importing/finished each emit once; only the independent
    // timer may add progress, never the forty individual batch commits.
    assert!(
        progress_count <= 4 + (elapsed.as_secs_f64() * 4.0).ceil() as usize,
        "{progress_count} progress events during {elapsed:?}"
    );
    assert_partition(&job.result().unwrap(), 1000);
}

#[test]
fn contract_11_grants_reject_forged_expired_and_reused_paths() {
    let grants = PathGrants::default();
    let real = PathBuf::from("/observed/model.stl");
    let forged = PathBuf::from("/forged/model.stl");
    grants.register(std::slice::from_ref(&real), 1000, 60_000);
    assert!(
        !grants.claim(&[real.clone(), forged], 1001),
        "partially forged requests must fail atomically"
    );
    assert!(grants.claim(std::slice::from_ref(&real), 1001));
    assert!(!grants.claim(std::slice::from_ref(&real), 1002));
    grants.register(std::slice::from_ref(&real), 1000, 60_000);
    assert!(!grants.claim(std::slice::from_ref(&real), 61_000));
    grants.register(std::slice::from_ref(&real), 1000, 600_000);
    assert!(grants.claim(std::slice::from_ref(&real), 600_999));
    grants.register(std::slice::from_ref(&real), 1000, 600_000);
    assert!(!grants.claim(std::slice::from_ref(&real), 601_000));
}

#[test]
fn contract_12_queue_admission_waits_for_running_exclusive_command() {
    let service = Arc::new(ImportJobs::default());
    let exclusive = service.gate.exclusive().unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (admitted_tx, admitted_rx) = mpsc::channel();
    let worker_service = service.clone();
    let worker = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        let job = worker_service
            .enqueue(ImportSource::Files, None, false, None)
            .unwrap();
        admitted_tx.send(job).unwrap();
    });
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let premature = admitted_rx.recv_timeout(Duration::from_millis(100));
    drop(exclusive);
    assert!(
        matches!(premature, Err(mpsc::RecvTimeoutError::Timeout)),
        "queue admitted import during an exclusive command"
    );
    let job = admitted_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
    assert_eq!(
        service.gate.exclusive().unwrap_err().message,
        "importActive"
    );
    service.cancel(&job.id);
    assert!(service.gate.exclusive().is_ok());
}

#[test]
fn contract_12_write_gate_remains_closed_through_cancelling() {
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    job.transition(ImportState::Importing);
    let error = service.gate.exclusive().unwrap_err();
    assert_eq!(error.message, "importActive");
    assert!(error.expected);
    assert_eq!(service.cancel(&job.id), Some(ImportState::Cancelling));
    let error = service.gate.exclusive().unwrap_err();
    assert_eq!(error.message, "importActive");
    assert!(error.expected);
    job.finish(None);
    assert!(service.gate.exclusive().is_ok());
}

#[test]
fn contract_05_control_response_does_not_wait_for_worker_snapshot_lock() {
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Dropped, None, false, None)
        .unwrap();
    service.next().unwrap();
    job.transition(ImportState::Importing);
    let snapshot = job.data.lock().unwrap();
    let started = Instant::now();
    assert_eq!(service.cancel(&job.id), Some(ImportState::Cancelling));
    assert!(started.elapsed() < Duration::from_millis(200));
    assert!(job.cancel.load(Ordering::Acquire));
    drop(snapshot);
    service.finish(&job, None);
}

#[test]
fn contract_11_rejected_job_never_enters_the_worker_queue() {
    let service = ImportJobs::default();
    let job = service
        .enqueue_checked(
            ImportSource::Dropped,
            None,
            false,
            None,
            JobInput::Models(vec![PathBuf::from("/unauthorized.stl")]),
            Some(ImportJobError {
                kind: "unauthorized".into(),
                message: "unauthorized".into(),
            }),
        )
        .unwrap();
    assert!(service.next().is_none());
    let result = job.result().unwrap();
    assert_eq!(result.state, ImportState::Failed);
    assert_eq!(result.job_error.unwrap().kind, "unauthorized");
    assert_eq!(result.counts.known, 0);
    assert!(service.archives.lock().unwrap().is_empty());
    assert!(service.gate.exclusive().is_ok());
}

#[test]
fn folder_contents_moves_nested_files_flat_and_keeps_source_directory() {
    let fixture = Fixture::new();
    let target = fixture.0.join("catalog");
    let source = target.join("Eingang");
    let nested = source.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    let first = source.join("first.stl");
    let second = nested.join("second.stl");
    std::fs::rename(fixture.stl(1), &first).unwrap();
    std::fs::rename(fixture.stl(2), &second).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let target_id =
        db::insert_folder_with_parent(&conn, "catalog", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = service
        .enqueue(
            ImportSource::FolderContents,
            Some(target_id.to_string()),
            true,
            None,
        )
        .unwrap();
    service.next().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&source));
    let result = job.result().unwrap();
    assert_eq!(result.counts.imported, 2);
    assert_eq!(db::list_folders(&conn).unwrap().len(), 1);
    for file in db::list_files(&conn).unwrap() {
        assert_eq!(file.folder_id, Some(target_id));
        assert_eq!(Path::new(&file.path).parent(), Some(target.as_path()));
        assert!(Path::new(&file.path).exists());
    }
    assert!(source.is_dir());
    assert!(nested.is_dir());
    assert!(!first.exists());
    assert!(!second.exists());
}

#[test]
fn folder_contents_without_placement_does_not_mirror_or_duplicate_existing_paths() {
    let fixture = Fixture::new();
    fixture.stl(1);
    let mut conn = db::connect_in_memory().unwrap();
    let service = ImportJobs::default();
    for expected_duplicates in [0, 1] {
        let job = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        service.next().unwrap();
        finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
        assert_eq!(job.result().unwrap().counts.duplicate, expected_duplicates);
        assert_eq!(db::list_files(&conn).unwrap().len(), 1);
        assert!(db::list_folders(&conn).unwrap().is_empty());
    }
}

#[test]
fn splitter_source_is_authorized_like_a_drop_and_keeps_its_own_label() {
    let fixture = Fixture::new();
    let paths = vec![fixture.stl(1)];
    let service = ImportJobs::default();
    // Without the app having written the files itself, nothing is accepted.
    assert!(service
        .authorize_models(ImportSource::Splitter, &paths, false, &[])
        .is_err());
    service.observe_drop(&paths);
    assert_eq!(
        service
            .authorize_models(ImportSource::Splitter, &paths, false, &[])
            .unwrap(),
        ImportSource::Splitter
    );
    // Stored job results and events name it "splitter"; "dropped" of older logs still reads.
    assert_eq!(serde_json::to_string(&ImportSource::Splitter).unwrap(), "\"splitter\"");
    assert_eq!(
        serde_json::from_str::<ImportSource>("\"dropped\"").unwrap(),
        ImportSource::Dropped
    );
}

#[test]
fn slicer_report_requires_a_drop_grant_and_keeps_its_label() {
    let fixture = Fixture::new();
    let paths = vec![fixture.stl(1)];
    let service = ImportJobs::default();
    let source = ImportSource::SlicerReport;
    assert!(service
        .authorize_models(source, &paths, false, &[])
        .is_err());
    service.observe_drop(&paths);
    assert_eq!(
        service
            .authorize_models(source, &paths, false, &[])
            .unwrap(),
        source
    );
    assert_eq!(serde_json::to_string(&source).unwrap(), "\"slicerReport\"");
    let job = service.enqueue(source, None, true, None).unwrap();
    assert_eq!(serde_json::to_value(job.progress()).unwrap()["source"], "slicerReport");
}

#[test]
fn folder_contents_rejects_sensitive_roots() {
    let fixture = Fixture::new();
    let service = ImportJobs::default();
    assert!(service
        .authorize_models(
            ImportSource::FolderContents,
            std::slice::from_ref(&fixture.0),
            false,
            std::slice::from_ref(&fixture.0)
        )
        .is_err());
}

#[test]
fn folder_contents_accepts_ignored_names_for_selected_roots_only() {
    let fixture = Fixture::new();
    for name in [".Eingang", "x.part"] {
        let source = fixture.0.join(name);
        std::fs::create_dir_all(source.join(".hidden")).unwrap();
        std::fs::create_dir_all(source.join("nested.part")).unwrap();
        std::fs::rename(fixture.stl(1), source.join("visible.stl")).unwrap();
        std::fs::rename(fixture.stl(2), source.join(".hidden/model.stl")).unwrap();
        std::fs::rename(fixture.stl(3), source.join("nested.part/model.stl")).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        service.next().unwrap();
        finish_models(&service, &job, &mut conn, std::slice::from_ref(&source));
        assert_eq!(job.result().unwrap().counts.imported, 1, "{name}");
        let files = db::list_files(&conn).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(Path::new(&files[0].path), source.join("visible.stl"));
    }
}

#[test]
fn folder_contents_name_collision_preserves_both_files_and_catalog_paths() {
    let fixture = Fixture::new();
    let source = fixture.0.join("source");
    let target = fixture.0.join("catalog");
    std::fs::create_dir_all(&target).unwrap();
    let mut originals = Vec::new();
    for seed in [1, 2] {
        let folder = source.join(format!("sub{seed}"));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("model.stl");
        std::fs::rename(fixture.stl(seed), &path).unwrap();
        originals.push((path.clone(), std::fs::read(path).unwrap()));
    }
    let mut conn = db::connect_in_memory().unwrap();
    let target_id =
        db::insert_folder_with_parent(&conn, "catalog", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = service
        .enqueue(
            ImportSource::FolderContents,
            Some(target_id.to_string()),
            true,
            None,
        )
        .unwrap();
    service.next().unwrap();
    finish_models(&service, &job, &mut conn, &[source]);
    let result = job.result().unwrap();
    assert_partition(&result, 2);
    assert_eq!(result.counts.imported, 2);
    let files = db::list_files(&conn).unwrap();
    let mut names: Vec<_> = files.iter().map(|file| file.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["model (2).stl", "model.stl"]);
    for (entry, (path, bytes)) in result.groups.imported.iter().zip(originals) {
        assert_eq!(Path::new(&entry.path), path);
        assert!(!path.exists());
        let row = files.iter().find(|file| file.id.to_string() == entry.file_id).unwrap();
        assert_eq!(row.folder_id, Some(target_id));
        assert_eq!(std::fs::read(&row.path).unwrap(), bytes);
    }
}

#[test]
fn folder_scans_report_archives_without_importing_them() {
    for source in [
        ImportSource::FolderContents,
        ImportSource::Folder,
        ImportSource::Dropped,
        ImportSource::SetupAdopt,
    ] {
        for with_model in [false, true] {
            let fixture = Fixture::new();
            std::fs::write(fixture.0.join("models.zip"), b"archive").unwrap();
            if with_model {
                fixture.stl(1);
            }
            let service = ImportJobs::default();
            let job = service.enqueue(source, None, false, None).unwrap();
            let mut conn = db::connect_in_memory().unwrap();
            finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
            let result = job.result().unwrap();
            assert_eq!(result.state, ImportState::Finished);
            assert_eq!(result.counts.imported, usize::from(with_model));
            assert_eq!(serde_json::to_value(&result).unwrap()["archivesSkipped"], 1);
            assert_eq!(
                serde_json::to_value(job.progress()).unwrap()["archivesSkipped"],
                1
            );
            assert_partition(&result, usize::from(with_model));
            assert!(fixture.0.join("models.zip").is_file());
        }
    }
}

#[test]
fn import_rename_setting_preserves_placement_and_only_changes_new_models() {
    for rename in [false, true] {
        for placement in [false, true] {
            let fixture = Fixture::new();
            let catalog = fixture.0.join("catalog");
            std::fs::create_dir(&catalog).unwrap();
            let paths = vec![fixture.stl(1), fixture.stl(2)];
            let originals: Vec<_> = paths.iter().map(|p| std::fs::read(p).unwrap()).collect();
            let mut conn = db::connect_in_memory().unwrap();
            let folder =
                db::insert_folder_with_parent(&conn, "catalog", None, catalog.to_str().unwrap())
                    .unwrap();
            db::printer_link::set_setting(
                &conn,
                file_names::SETTING_CATALOG_BASE_DIR,
                catalog.to_str().unwrap(),
            )
            .unwrap();
            db::printer_link::set_setting(
                &conn,
                "rename_files_on_import",
                if rename { "1" } else { "0" },
            )
            .unwrap();
            let existing = catalog.join("existing.stl");
            std::fs::rename(fixture.stl(3), &existing).unwrap();
            files::import_many_in_batches(
                &mut &mut conn,
                vec![existing.clone()],
                files::ImportMode::Batched,
            )
            .unwrap();
            let service = ImportJobs::default();
            let job = service
                .enqueue(
                    ImportSource::Files,
                    placement.then(|| folder.to_string()),
                    placement,
                    None,
                )
                .unwrap();
            service.next().unwrap();
            let before = chrono::Local::now().format("%Y-%m-%d_%H-%M_").to_string();
            let mut candidates = paths.clone();
            candidates.push(existing.clone());
            finish_models(&service, &job, &mut conn, &candidates);
            let after = chrono::Local::now().format("%Y-%m-%d_%H-%M_").to_string();
            let result = job.result().unwrap();
            assert_partition(&result, 3);
            assert_eq!(result.counts.imported, 2);
            assert_eq!(result.counts.duplicate, 1);
            assert!(existing.exists());
            let legacy = job.legacy.lock().unwrap();
            let imported = &legacy.as_ref().unwrap().imported;
            for (index, dto) in imported.iter().enumerate() {
                if placement {
                    assert!(!paths[index].exists());
                } else {
                    assert_eq!(std::fs::read(&paths[index]).unwrap(), originals[index]);
                }
                assert_eq!(std::fs::read(&dto.path).unwrap(), originals[index]);
                assert_eq!(
                    Path::new(&dto.path).file_name().unwrap().to_string_lossy(),
                    dto.name
                );
                if rename && placement {
                    assert!(dto.name.starts_with(&before) || dto.name.starts_with(&after));
                    assert_eq!(&dto.name[..17], &imported[0].name[..17]);
                } else {
                    assert_eq!(
                        dto.name,
                        paths[index].file_name().unwrap().to_string_lossy()
                    );
                }
                if placement {
                    assert_eq!(dto.folder_id, folder.to_string());
                }
            }
        }
    }
}

#[test]
fn archive_named_directory_is_scanned() {
    let fixture = Fixture::new();
    std::fs::create_dir(fixture.0.join("x.zip")).unwrap();
    std::fs::rename(fixture.stl(1), fixture.0.join("x.zip/model.stl")).unwrap();
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::FolderContents, None, false, None)
        .unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
    let result = job.result().unwrap();
    assert_eq!(result.counts.imported, 1);
    assert_eq!(serde_json::to_value(result).unwrap()["archivesSkipped"], 0);
}

#[test]
fn rename_external_folder_and_drop_imports_keep_layout_with_or_without_catalog_root() {
    for source in [ImportSource::Folder, ImportSource::Dropped] {
        for configured in [false, true] {
            let fixture = Fixture::new();
            let external = fixture.0.join("external");
            let nested = external.join("nested");
            let catalog = fixture.0.join("catalog");
            std::fs::create_dir_all(&nested).unwrap();
            std::fs::create_dir(&catalog).unwrap();
            let path = nested.join("model.stl");
            std::fs::rename(fixture.stl(1), &path).unwrap();
            let original = std::fs::read(&path).unwrap();
            let mut conn = db::connect_in_memory().unwrap();
            db::printer_link::set_setting(&conn, "rename_files_on_import", "1").unwrap();
            if configured {
                db::printer_link::set_setting(
                    &conn,
                    file_names::SETTING_CATALOG_BASE_DIR,
                    catalog.to_str().unwrap(),
                )
                .unwrap();
            }
            let service = ImportJobs::default();
            let job = service.enqueue(source, None, false, None).unwrap();
            service.next().unwrap();
            finish_models(&service, &job, &mut conn, &[external]);
            let result = job.result().unwrap();
            assert_partition(&result, 1);
            assert!(result.job_error.is_none());
            assert_eq!(result.counts.imported, 1);
            let rows = db::list_files(&conn).unwrap();
            assert_eq!(rows[0].path, path.to_str().unwrap());
            assert_eq!(rows[0].name, "model.stl");
            assert_eq!(std::fs::read(&path).unwrap(), original);
            assert_eq!(std::fs::read_dir(&catalog).unwrap().count(), 0);
            assert_eq!(std::fs::read_dir(&nested).unwrap().count(), 1);
            // Every imported folder remains an ancestor of its model's folder.
            let folders = db::list_folders(&conn).unwrap();
            assert!(!folders.is_empty());
            assert!(folders
                .iter()
                .all(|folder| Path::new(&rows[0].path).starts_with(&folder.path)));
        }
    }
}

/// Imports `dir` as `source` into `conn` and returns the number of imported models.
fn import_dir_as(source: ImportSource, conn: &mut Connection, dir: &Path) -> usize {
    let service = ImportJobs::default();
    let job = service.enqueue(source, None, false, None).unwrap();
    service.next().unwrap();
    finish_models(&service, &job, conn, &[dir.to_path_buf()]);
    let result = job.result().unwrap();
    assert!(result.job_error.is_none());
    result.counts.imported
}

fn folder_row(conn: &Connection, path: &Path) -> Option<crate::db::models::FolderRecord> {
    db::list_folders(conn)
        .unwrap()
        .into_iter()
        .find(|f| f.path == path.to_string_lossy())
}

#[test]
fn imported_folder_is_attached_below_its_catalogued_parent() {
    for source in [ImportSource::Folder, ImportSource::Dropped] {
        let fixture = Fixture::new();
        let parent = fixture.0.join("A");
        let child = parent.join("neu");
        std::fs::create_dir_all(&child).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        let parent_id = db::ensure_folder_path(&conn, &parent, &parent).unwrap();
        std::fs::rename(fixture.stl(1), child.join("model.stl")).unwrap();

        assert_eq!(import_dir_as(source, &mut conn, &child), 1);

        let row = folder_row(&conn, &child).expect("imported folder row");
        assert_eq!(
            row.parent_id,
            Some(parent_id),
            "{source:?}: folder must sit below A, not at the top level"
        );
    }
}

#[test]
fn imported_folder_without_catalogued_parent_stays_a_root() {
    for source in [ImportSource::Folder, ImportSource::Dropped] {
        let fixture = Fixture::new();
        let child = fixture.0.join("A").join("neu");
        std::fs::create_dir_all(&child).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        std::fs::rename(fixture.stl(1), child.join("model.stl")).unwrap();

        assert_eq!(import_dir_as(source, &mut conn, &child), 1);

        assert_eq!(
            folder_row(&conn, &child)
                .expect("imported folder row")
                .parent_id,
            None
        );
        assert!(folder_row(&conn, child.parent().unwrap()).is_none());
    }
}

#[test]
fn importing_the_same_folder_again_leaves_the_folder_tree_unchanged() {
    for source in [ImportSource::Folder, ImportSource::Dropped] {
        let fixture = Fixture::new();
        let parent = fixture.0.join("A");
        let child = parent.join("neu");
        std::fs::create_dir_all(&child).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        db::ensure_folder_path(&conn, &parent, &parent).unwrap();
        std::fs::rename(fixture.stl(1), child.join("model.stl")).unwrap();

        assert_eq!(import_dir_as(source, &mut conn, &child), 1);
        let tree = |conn: &Connection| -> Vec<_> {
            db::list_folders(conn)
                .unwrap()
                .into_iter()
                .map(|f| (f.id, f.parent_id, f.path))
                .collect()
        };
        let before = tree(&conn);
        assert_eq!(import_dir_as(source, &mut conn, &child), 0);
        assert_eq!(tree(&conn), before);
    }
}

#[test]
fn a_folder_the_user_keeps_at_the_top_level_is_not_reattached_by_a_later_import() {
    let fixture = Fixture::new();
    let parent = fixture.0.join("A");
    let child = parent.join("neu");
    std::fs::create_dir_all(&child).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    db::ensure_folder_path(&conn, &parent, &parent).unwrap();
    // The folder already exists as a root row (e.g. moved there by the user).
    db::ensure_folder_path(&conn, &child, &child).unwrap();
    std::fs::rename(fixture.stl(1), child.join("model.stl")).unwrap();

    assert_eq!(import_dir_as(ImportSource::Folder, &mut conn, &child), 1);

    assert_eq!(folder_row(&conn, &child).unwrap().parent_id, None);
}

#[test]
fn rename_internal_in_place_preserves_folder_and_reports_protected_root() {
    for protected in [false, true] {
        let fixture = Fixture::new();
        let path = fixture.stl(1);
        let mut conn = db::connect_in_memory().unwrap();
        db::printer_link::set_setting(&conn, "rename_files_on_import", "1").unwrap();
        db::printer_link::set_setting(
            &conn,
            file_names::SETTING_CATALOG_BASE_DIR,
            fixture.0.to_str().unwrap(),
        )
        .unwrap();
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::Files, None, false, None)
            .unwrap();
        service.next().unwrap();
        let sensitive = if protected {
            vec![fixture.0.clone()]
        } else {
            vec![]
        };
        run_models(
            &service,
            &job,
            &mut &mut conn,
            std::slice::from_ref(&path),
            &sensitive,
        )
        .unwrap();
        job.finish(None);
        let result = job.result().unwrap();
        assert_partition(&result, 1);
        if protected {
            assert_eq!(result.groups.imported_not_placed[0].reason, "protected");
            assert!(path.exists());
        } else {
            assert_eq!(result.counts.imported, 1);
            assert!(!path.exists());
            let rows = db::list_files(&conn).unwrap();
            assert!(rows[0].name.ends_with("_model_1.stl"));
            assert_eq!(Path::new(&rows[0].path).parent(), Some(fixture.0.as_path()));
        }
    }
}

#[cfg(unix)]
#[test]
fn archive_symlink_is_not_counted() {
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("target.txt"), b"archive").unwrap();
    std::os::unix::fs::symlink(fixture.0.join("target.txt"), fixture.0.join("linked.zip")).unwrap();
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::FolderContents, None, false, None)
        .unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
    let result = job.result().unwrap();
    assert_eq!(result.counts.known, 0);
    assert_eq!(serde_json::to_value(result).unwrap()["archivesSkipped"], 0);
}

#[test]
fn imports_files_already_in_placement_target_without_moving_them() {
    for source in [ImportSource::Files, ImportSource::FolderContents] {
        let fixture = Fixture::new();
        let path = fixture.stl(1);
        let bytes = std::fs::read(&path).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        let target =
            db::insert_folder_with_parent(&conn, "catalog", None, fixture.0.to_str().unwrap())
                .unwrap();
        let service = ImportJobs::default();
        let input = if matches!(source, ImportSource::Files) {
            path.clone()
        } else {
            fixture.0.clone()
        };
        let job = service
            .enqueue(source, Some(target.to_string()), true, None)
            .unwrap();
        service.next().unwrap();
        finish_models(&service, &job, &mut conn, &[input]);
        let result = job.result().unwrap();
        assert_eq!(result.counts.imported, 1);
        assert_eq!(result.counts.imported_not_placed, 0);
        let files = db::list_files(&conn).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].folder_id, Some(target));
        assert_eq!(Path::new(&files[0].path), path);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}

// macOS refuses to create a file whose name is not valid UTF-8 ("illegal byte sequence"),
// so such a name cannot reach an import there.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn non_utf8_import_names_are_never_renamed_lossily() {
    use std::os::unix::ffi::OsStringExt;
    for enabled in [false, true] {
        let fixture = Fixture::new();
        let path = fixture
            .0
            .join(std::ffi::OsString::from_vec(b"model_\xff.stl".to_vec()));
        std::fs::rename(fixture.stl(1), &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        db::printer_link::set_setting(
            &conn,
            "rename_files_on_import",
            if enabled { "1" } else { "0" },
        )
        .unwrap();
        db::printer_link::set_setting(
            &conn,
            file_names::SETTING_CATALOG_BASE_DIR,
            fixture.0.to_str().unwrap(),
        )
        .unwrap();
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::Folder, None, false, None)
            .unwrap();
        service.next().unwrap();
        finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
        let result = job.result().unwrap();
        assert_partition(&result, 1);
        assert!(result.job_error.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 1);
        assert!(!Path::new(&path.to_string_lossy().into_owned()).exists());
    }
}

#[test]
fn rename_database_failure_rolls_back_and_fails_job() {
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let mut conn = db::connect_in_memory().unwrap();
    db::printer_link::set_setting(&conn, "rename_files_on_import", "1").unwrap();
    db::printer_link::set_setting(
        &conn,
        file_names::SETTING_CATALOG_BASE_DIR,
        fixture.0.to_str().unwrap(),
    )
    .unwrap();
    conn.execute_batch("CREATE TRIGGER reject_import_name BEFORE UPDATE OF name ON files BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_partition(&result, 1);
    assert!(result
        .job_error
        .as_ref()
        .unwrap()
        .message
        .starts_with("database:"));
    assert_eq!(result.groups.imported_not_placed[0].reason, "jobFailed");
    assert!(path.exists());
    assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 1);
    assert_eq!(
        db::list_files(&conn).unwrap()[0].path,
        path.to_str().unwrap()
    );
}

fn dropped_job(service: &ImportJobs, target: Option<i64>) -> Arc<ImportJob> {
    let job = service
        .enqueue(
            ImportSource::Dropped,
            target.map(|t| t.to_string()),
            target.is_some(),
            None,
        )
        .unwrap();
    service.next().unwrap();
    job
}

#[test]
fn drop_without_target_imports_in_place_and_with_target_moves_the_file() {
    // Golden: no target keeps the old result (path and folder untouched).
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let mut conn = db::connect_in_memory().unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, None);
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert!(!result.placement_required);
    assert_eq!(result.groups.imported.len(), 1);
    let row = &db::list_files(&conn).unwrap()[0];
    assert_eq!(
        (Path::new(&row.path), row.folder_id),
        (path.as_path(), None)
    );
    assert!(path.exists());

    // With a target the file moves and carries the folder.
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let job = dropped_job(&service, Some(id));
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_eq!(result.counts.imported, 1);
    assert_eq!(result.counts.imported_not_placed, 0);
    let row = &db::list_files(&conn).unwrap()[0];
    assert_eq!(Path::new(&row.path), target.join("model_1.stl"));
    assert_eq!(row.folder_id, Some(id));
    assert!(!path.exists() && target.join("model_1.stl").exists());
}

#[test]
fn drop_target_missing_on_disk_or_protected_moves_nothing() {
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    // Not on disk.
    let service = ImportJobs {
        target: Arc::new(MissingTarget),
        ..ImportJobs::default()
    };
    let job = dropped_job(&service, Some(id));
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_eq!(result.groups.imported_not_placed[0].reason, "targetMissing");
    assert!(path.exists() && !target.join("model_1.stl").exists());
    // Protected.
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(id));
    let sensitive = vec![target.clone()];
    run_models(
        &service,
        &job,
        &mut &mut conn,
        std::slice::from_ref(&path),
        &sensitive,
    )
    .unwrap();
    job.finish(None);
    let result = job.result().unwrap();
    assert_eq!(result.groups.imported_not_placed[0].reason, "protected");
    assert!(path.exists() && !target.join("model_1.stl").exists());
}

#[test]
fn drop_with_a_name_collision_in_the_target_gets_a_numbered_name() {
    let fixture = Fixture::new();
    let path = fixture.stl(1);
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("model_1.stl"), b"other").unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(id));
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&path));
    let result = job.result().unwrap();
    assert_eq!(result.groups.imported[0].saved_as.as_deref(), Some("model_1 (2).stl"));
    assert!(!path.exists() && target.join("model_1 (2).stl").exists());
    assert_eq!(std::fs::read(target.join("model_1.stl")).unwrap(), b"other");
}

#[test]
fn dropped_folder_becomes_a_subfolder_with_its_structure() {
    let fixture = Fixture::new();
    let drop = fixture.0.join("drop");
    std::fs::create_dir_all(drop.join("a/b")).unwrap();
    for (name, seed) in [("y.stl", 1), ("a/x.stl", 2), ("a/b/z.stl", 3)] {
        std::fs::rename(fixture.stl(seed), drop.join(name)).unwrap();
    }
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(id));
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&drop));
    let result = job.result().unwrap();
    assert_eq!(
        (result.counts.imported, result.counts.imported_not_placed),
        (3, 0)
    );
    let folders = db::list_folders(&conn).unwrap();
    let find = |path: &Path| folders.iter().find(|f| Path::new(&f.path) == path).unwrap();
    let d = find(&target.join("drop"));
    assert_eq!(d.parent_id, Some(id));
    let a = find(&target.join("drop/a"));
    assert_eq!(a.parent_id, Some(d.id));
    let b = find(&target.join("drop/a/b"));
    assert_eq!(b.parent_id, Some(a.id));
    // The old place got no folder rows of its own.
    assert!(folders
        .iter()
        .all(|f| !Path::new(&f.path).starts_with(&drop)));
    for (rel, folder) in [("y.stl", d.id), ("a/x.stl", a.id), ("a/b/z.stl", b.id)] {
        let row = db::list_files(&conn)
            .unwrap()
            .into_iter()
            .find(|f| Path::new(&f.path) == target.join("drop").join(rel))
            .unwrap_or_else(|| panic!("{rel} not catalogued in the target"));
        assert_eq!(row.folder_id, Some(folder));
        assert!(!drop.join(rel).exists());
    }
}

#[test]
fn dropped_folder_with_a_protected_subfolder_leaves_those_files_where_they_are() {
    // The target itself is fine, but a folder of the dropped structure would lie in a
    // protected place: nothing is created there and the file stays at its source.
    let fixture = Fixture::new();
    let drop = fixture.0.join("drop");
    std::fs::create_dir_all(drop.join("a")).unwrap();
    for (name, seed) in [("y.stl", 1), ("a/x.stl", 2)] {
        std::fs::rename(fixture.stl(seed), drop.join(name)).unwrap();
    }
    let target = fixture.0.join("target");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(id));
    let sensitive = vec![target.join("drop/a")];
    run_models(
        &service,
        &job,
        &mut &mut conn,
        std::slice::from_ref(&drop),
        &sensitive,
    )
    .unwrap();
    job.finish(None);
    let result = job.result().unwrap();
    assert_eq!(
        (result.counts.imported, result.counts.imported_not_placed),
        (1, 1)
    );
    assert_eq!(result.groups.imported_not_placed[0].reason, "protected");
    assert!(
        drop.join("a/x.stl").exists(),
        "the refused file stays at its source"
    );
    assert!(
        !target.join("drop/a").exists(),
        "no protected folder is created"
    );
    assert!(target.join("drop/y.stl").exists() && !drop.join("y.stl").exists());
    let folders = db::list_folders(&conn).unwrap();
    assert!(folders
        .iter()
        .all(|f| Path::new(&f.path) != target.join("drop/a")));
}

#[test]
fn dropping_another_folder_of_the_same_name_reuses_the_subfolder() {
    let fixture = Fixture::new();
    let target = fixture.0.join("target");
    std::fs::create_dir_all(target.join("drop")).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "target", None, &target.to_string_lossy()).unwrap();
    let existing = db::insert_folder_with_parent(
        &conn,
        "drop",
        Some(id),
        &target.join("drop").to_string_lossy(),
    )
    .unwrap();
    let source = fixture.0.join("src");
    std::fs::create_dir_all(source.join("drop")).unwrap();
    std::fs::rename(fixture.stl(1), source.join("drop/m.stl")).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(id));
    finish_models(&service, &job, &mut conn, &[source.join("drop")]);
    assert_eq!(job.result().unwrap().counts.imported, 1);
    let drops: Vec<_> = db::list_folders(&conn)
        .unwrap()
        .into_iter()
        .filter(|f| f.name == "drop")
        .collect();
    assert_eq!(drops.len(), 1);
    assert_eq!(db::list_files(&conn).unwrap()[0].folder_id, Some(existing));
}

#[test]
fn deleted_confined_file_and_unsafe_path_have_distinct_reasons() {
    let fixture = Fixture::new();
    let gone = fixture.stl(1);
    let outside = fixture.0.join("../outside.stl");
    let paths = vec![gone.clone(), outside];
    let service = ImportJobs::default();
    let job = service
        .enqueue_confined(
            ImportSource::Files,
            None,
            false,
            None,
            JobInput::Models(paths.clone()),
            None,
            vec![fixture.0.clone()],
        )
        .unwrap();
    service.next().unwrap();
    std::fs::remove_file(gone).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, &paths);
    let result = job.result().unwrap();
    assert_partition(&result, 2);
    assert_eq!(result.groups.skipped[0].reason, "sourceMissing");
    assert_eq!(result.groups.skipped[1].reason, "unsafe");
}

/// #198: the file dialog import moves the file into the catalog; importing the same path again
/// must say that the source is gone, not the generic "could not be imported".
#[test]
fn a_source_file_that_no_longer_exists_is_skipped_as_source_missing() {
    let fixture = Fixture::new();
    let gone = fixture.0.join("moved-away.3mf");
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::Files, None, false, None)
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&gone));
    let result = job.result().unwrap();
    assert_eq!(result.groups.skipped.len(), 1);
    assert_eq!(result.groups.skipped[0].path, gone.to_string_lossy());
    assert_eq!(result.groups.skipped[0].reason, "sourceMissing");
    assert_partition(&result, 1);
}

#[test]
fn empty_folder_is_named_in_both_job_and_setup_results() {
    let fixture = Fixture::new();
    let service = ImportJobs::default();
    let job = service
        .enqueue(ImportSource::SetupAdopt, None, false, None)
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
    let result = job.result().unwrap();
    assert_partition(&result, 1);
    assert_eq!(result.groups.skipped[0].path, fixture.0.to_string_lossy());
    assert_eq!(
        job.take_legacy().unwrap().skipped[0].reason,
        files::SkipReason::EmptyFolder
    );
}

#[test]
fn in_place_folder_import_discards_an_unlinked_model_and_its_duplicate_link() {
    struct Unlink;
    impl ImportReader for Unlink {
        fn read(&self, path: &Path) -> CmdResult<NewFile> {
            let model = FileReader.read(path)?;
            std::fs::remove_file(path).unwrap();
            Ok(model)
        }
    }
    let fixture = Fixture::new();
    let first = fixture.stl(1);
    std::fs::copy(first, fixture.0.join("same.stl")).unwrap();
    let service = ImportJobs {
        reader: Arc::new(Unlink),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue(ImportSource::Folder, None, false, None)
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, std::slice::from_ref(&fixture.0));
    let result = job.result().unwrap();
    assert_partition(&result, 2);
    assert_eq!(result.groups.skipped[0].reason, "sourceMissing");
    assert!(db::list_files(&conn).unwrap().is_empty());
    assert_eq!(result.groups.duplicate.len(), 1);
    assert!(result.groups.duplicate[0].existing_file_id.is_none());
    assert!(result.groups.duplicate[0].existing_file_name.is_none());
}

#[test]
fn losing_a_confined_root_during_placement_is_not_a_deletion() {
    struct Disconnect(PathBuf);
    impl ImportEvents for Disconnect {
        fn emit(&self, name: &str, payload: serde_json::Value) {
            if name == "import://progress" && payload["state"] == "placing" {
                std::fs::rename(&self.0, self.0.with_extension("offline")).unwrap();
                #[cfg(unix)]
                std::fs::create_dir(&self.0).unwrap();
            }
        }
    }
    let fixture = Fixture::new();
    let paths = vec![fixture.stl(1)];
    let service = ImportJobs {
        events: Arc::new(Disconnect(fixture.0.clone())),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue_confined(
            ImportSource::Files,
            Some("1".into()),
            true,
            None,
            JobInput::Models(paths.clone()),
            None,
            vec![fixture.0.clone()],
        )
        .unwrap();
    service.next().unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    finish_models(&service, &job, &mut conn, &paths);
    let result = job.result().unwrap();
    std::fs::remove_dir_all(fixture.0.with_extension("offline")).unwrap();
    assert_eq!(
        result.groups.imported_not_placed[0].reason,
        "sourceUnreachable"
    );
    assert_eq!(db::list_files(&conn).unwrap().len(), 1);
}

#[test]
fn confined_sources_gone_at_placement_are_skipped_but_collisions_are_placed() {
    struct ChangeSources(PathBuf, PathBuf);
    impl ImportEvents for ChangeSources {
        fn emit(&self, name: &str, payload: serde_json::Value) {
            if name == "import://progress" && payload["state"] == "placing" {
                std::fs::remove_file(&self.0).unwrap();
                std::fs::rename(&self.1, self.1.with_extension("renamed")).unwrap();
            }
        }
    }

    let fixture = Fixture::new();
    let paths = vec![fixture.stl(1), fixture.stl(2), fixture.stl(3)];
    let target = fixture.0.join("catalog");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("model_3.stl"), b"existing").unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "catalog", None, &target.to_string_lossy()).unwrap();
    let service = ImportJobs {
        events: Arc::new(ChangeSources(paths[0].clone(), paths[1].clone())),
        ..ImportJobs::default()
    };
    let job = service
        .enqueue_confined(
            ImportSource::Files,
            Some(id.to_string()),
            true,
            None,
            JobInput::Models(paths.clone()),
            None,
            vec![fixture.0.clone()],
        )
        .unwrap();
    service.next().unwrap();
    finish_models(&service, &job, &mut conn, &paths);

    let result = job.result().unwrap();
    assert_partition(&result, 3);
    assert_eq!(result.counts.skipped, 2);
    for path in &paths[..2] {
        assert!(result
            .groups
            .skipped
            .iter()
            .any(|entry| entry.path == path.to_string_lossy() && entry.reason == "sourceMissing"));
    }
    assert_eq!(result.counts.imported, 1);
    let rows = db::list_files(&conn).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(Path::new(&rows[0].path), target.join("model_3 (2).stl"));
    assert!(!paths[2].exists() && paths[1].with_extension("renamed").exists());
    assert_eq!(std::fs::read(target.join("model_3.stl")).unwrap(), b"existing");
    let legacy = job.take_legacy().unwrap();
    assert_eq!(legacy.imported.len(), 1);
    assert_eq!(legacy.imported[0].path, rows[0].path);
    assert_eq!(legacy.skipped.len(), 2);
}

#[test]
fn a_restored_row_whose_source_vanishes_stays_removed_instead_of_being_deleted() {
    struct Remove(PathBuf);
    impl ImportEvents for Remove {
        fn emit(&self, name: &str, payload: serde_json::Value) {
            if name == "import://progress" && payload["state"] == "placing" {
                std::fs::remove_file(&self.0).unwrap();
            }
        }
    }

    let fixture = Fixture::new();
    let paths = vec![fixture.stl(1)];
    let target = fixture.0.join("catalog");
    std::fs::create_dir(&target).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let id =
        db::insert_folder_with_parent(&conn, "catalog", None, &target.to_string_lossy()).unwrap();
    let run = |events: ImportJobs, conn: &mut rusqlite::Connection, target_id: Option<String>| {
        let job = events
            .enqueue_confined(
                ImportSource::Files,
                target_id,
                true,
                None,
                JobInput::Models(paths.clone()),
                None,
                vec![fixture.0.clone()],
            )
            .unwrap();
        events.next().unwrap();
        finish_models(&events, &job, conn, &paths);
    };
    run(ImportJobs::default(), &mut conn, None);
    let file = db::list_files(&conn).unwrap()[0].id;
    crate::model_trash::delete_missing_file(&conn, file).unwrap();

    let events = ImportJobs {
        events: Arc::new(Remove(paths[0].clone())),
        ..ImportJobs::default()
    };
    run(events, &mut conn, Some(id.to_string()));

    let row = db::get_file(&conn, file).unwrap().expect("metadata is kept");
    assert!(row.deleted_at.is_some());
}

#[test]
fn catalog_parent_on_drop_and_reimport() {
    let dir = Fixture::new();
    let mut conn = db::connect_in_memory().unwrap();
    let mut stored = dir.0.join(".").to_string_lossy().into_owned();
    if crate::disk_sync::CASE_INSENSITIVE_PATHS {
        stored = stored.to_uppercase();
    }
    if cfg!(windows) {
        stored = stored.replace('\\', "/");
    }
    let folder = db::insert_folder_with_parent(&conn, "models", None, &stored).unwrap();
    let path = dir.stl(1);
    let import = |conn: &mut Connection, expected: Option<i64>| {
        let service = ImportJobs::default();
        let job = dropped_job(&service, None);
        finish_models(&service, &job, conn, std::slice::from_ref(&path));
        let result = job.result().unwrap();
        assert_eq!(
            result.groups.imported[0].folder_id,
            expected.map(|id| id.to_string())
        );
        let row = db::list_files(conn).unwrap().pop().unwrap();
        assert_eq!(row.folder_id, expected);
        assert_eq!(Path::new(&row.path), path);
        row.id
    };
    let id = import(&mut conn, Some(folder));
    crate::catalog_removal::remove_files(&conn, &[id]).unwrap();
    conn.execute("UPDATE files SET folder_id = NULL", [])
        .unwrap();
    assert_eq!(import(&mut conn, Some(folder)), id);
    crate::file_move::move_file(
        &crate::file_move::StdFileMoveFs,
        &conn,
        id,
        None,
        &[],
        false,
    )
    .unwrap();
    crate::catalog_removal::remove_files(&conn, &[id]).unwrap();
    assert_eq!(import(&mut conn, None), id);
}

#[test]
fn catalog_parent_repaired_on_open_except_explicit_no_folder() {
    let dir = Fixture::new();
    let database = dir.0.join("catalog.db");
    let conn = db::connect(&database).unwrap();
    let folder = db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
    let other = db::insert_folder(&conn, "other").unwrap();
    for (path, assigned) in [
        (dir.stl(1), None),
        (dir.stl(2), Some(folder)),
        (dir.stl(3), Some(other)),
        (dir.0.join("nested/a.stl"), None),
        (dir.stl(5), None),
    ] {
        db::test_insert_minimal_file(&conn, path.to_str().unwrap(), assigned).unwrap();
    }
    crate::file_move::move_file(&crate::file_move::StdFileMoveFs, &conn, 2, None, &[], false)
        .unwrap();
    crate::catalog_removal::remove_files(&conn, &[5]).unwrap();
    // A backup is a copy of the database; the choice travels with it.
    let backup = dir.0.join("backup.db");
    conn.backup(rusqlite::MAIN_DB, &backup, rusqlite::backup::NO_PROGRESS).unwrap();
    drop(conn);
    for database in [&database, &database, &backup] {
        let conn = db::connect(database).unwrap();
        let assigned = |id| db::get_file(&conn, id).unwrap().unwrap().folder_id;
        assert_eq!(assigned(1), Some(folder));
        assert_eq!(assigned(2), None);
        assert_eq!(assigned(3), Some(other));
        assert_eq!(assigned(4), None);
        assert_eq!(assigned(5), None);
    }
}

#[test]
fn catalog_parent_placement_preserves_deleted_rows_and_both_files() {
    for trash in [true, false] {
        let dir = Fixture::new();
        let incoming = Fixture::new();
        let mut conn = db::connect_in_memory().unwrap();
        let folder = db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
        let original = dir.stl(1);
        let mut file = files::read_model_file(&original, None).unwrap();
        file.folder_id = Some(folder);
        let id = db::insert_file_within_tx(&conn, &file).unwrap();
        let old = std::fs::read(&original).unwrap();
        if trash {
            let saved = dir.0.join("trash.stl");
            std::fs::rename(&original, &saved).unwrap();
            db::soft_delete_file(&conn, id, saved.to_str(), "2026-01-01T00:00:00Z").unwrap();
        } else {
            crate::catalog_removal::remove_files(&conn, &[id]).unwrap();
        }
        let source = incoming.0.join("model_1.stl");
        std::fs::rename(incoming.stl(2), &source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let occupied = dir.0.join("model_1 (2).stl");
        std::fs::write(&occupied, b"keep").unwrap();
        let reserved = dir.0.join("model_1 (3).stl");
        db::test_insert_minimal_file(&conn, reserved.to_str().unwrap(), Some(folder)).unwrap();
        let service = ImportJobs::default();
        let job = dropped_job(&service, Some(folder));
        finish_models(&service, &job, &mut conn, std::slice::from_ref(&source));
        let result = job.result().unwrap();
        assert_eq!(result.counts.imported, 1);
        let new_id = result.groups.imported[0].file_id.parse().unwrap();
        let new = db::get_file(&conn, new_id).unwrap().unwrap();
        assert_eq!(new.folder_id, Some(folder));
        assert_eq!(new.name, "model_1 (4).stl");
        assert!(!reserved.exists());
        let removed = db::get_file(&conn, id).unwrap().unwrap();
        assert!(removed.deleted_at.is_some());
        crate::model_trash::restore_file(
            &crate::model_trash::StdModelTrashFs,
            &conn,
            &removed,
            id,
            &[],
        )
        .unwrap();
        assert_eq!(std::fs::read(original).unwrap(), old);
        assert_eq!(std::fs::read(occupied).unwrap(), b"keep");
        assert!(!source.exists(), "an import moves its source, numbered or not");
        assert_eq!(std::fs::read(new.path).unwrap(), bytes);
        assert_eq!(
            result.groups.imported[0].saved_as.as_deref(),
            Some("model_1 (4).stl")
        );
    }
}

/// The name is taken by a file the catalog does not know (disk sync not applied), or by the row of
/// a model whose file is gone. Neither is touched, and the model still lands in the folder.
#[test]
fn catalog_parent_placement_numbers_a_taken_name() {
    for on_disk in [true, false] {
        let dir = Fixture::new();
        let incoming = Fixture::new();
        let mut conn = db::connect_in_memory().unwrap();
        let folder = db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
        let taken = dir.0.join("model_2.stl");
        if on_disk {
            std::fs::write(&taken, b"unknown").unwrap();
        } else {
            db::test_insert_minimal_file(&conn, taken.to_str().unwrap(), Some(folder)).unwrap();
        }
        let sources = [incoming.stl(2), incoming.stl(3)];
        let bytes = std::fs::read(&sources[0]).unwrap();
        let service = ImportJobs::default();
        let job = dropped_job(&service, Some(folder));
        finish_models(&service, &job, &mut conn, &sources);
        let result = job.result().unwrap();
        assert_eq!(result.state, ImportState::Finished);
        assert_eq!(result.counts.imported, 2);
        let saved_as: Vec<_> = result.groups.imported.iter().map(|f| f.saved_as.as_deref()).collect();
        assert_eq!(saved_as, [Some("model_2 (2).stl"), None]);
        let row = db::get_file(&conn, result.groups.imported[0].file_id.parse().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!((row.name.as_str(), row.folder_id), ("model_2 (2).stl", Some(folder)));
        assert_eq!(std::fs::read(&row.path).unwrap(), bytes);
        assert!(!sources[0].exists());
        assert_eq!(std::fs::read(&taken).ok().as_deref(), on_disk.then_some(&b"unknown"[..]));
    }
}

/// The dropped file is the one in the folder, reached by another spelling (link, mapped drive).
#[cfg(unix)]
#[test]
fn catalog_parent_placement_keeps_the_name_of_a_file_already_there() {
    let dir = Fixture::new();
    let links = Fixture::new();
    let alias = links.0.join("alias");
    std::os::unix::fs::symlink(&dir.0, &alias).unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let folder = db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
    let file = dir.stl(1);
    let service = ImportJobs::default();
    let job = dropped_job(&service, Some(folder));
    finish_models(&service, &job, &mut conn, &[alias.join("model_1.stl")]);
    assert_eq!(job.result().unwrap().counts.imported, 1);
    let row = db::list_files(&conn).unwrap().pop().unwrap();
    assert_eq!((Path::new(&row.path), row.folder_id), (file.as_path(), Some(folder)));
    assert!(file.exists());
}

#[test]
fn catalog_parent_placement_undoes_a_numbered_move_when_the_row_cannot_follow() {
    let dir = Fixture::new();
    let incoming = Fixture::new();
    let conn = db::connect_in_memory().unwrap();
    let folder = db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
    std::fs::write(dir.0.join("model_1.stl"), b"unknown").unwrap();
    let source = incoming.stl(1);
    let id = db::test_insert_minimal_file(&conn, source.to_str().unwrap(), None).unwrap();
    conn.execute_batch("CREATE TRIGGER no_name BEFORE UPDATE OF name ON files BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(placement::move_file_to_folder_with_conn(&conn, id, Some(folder), &[]).is_err());
    let row = db::get_file(&conn, id).unwrap().unwrap();
    assert_eq!((Path::new(&row.path), row.folder_id), (source.as_path(), None));
    assert!(source.exists());
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

/// A repair that cannot run must not keep the catalog from opening.
#[test]
fn catalog_parent_repair_failure_does_not_block_the_catalog() {
    let dir = Fixture::new();
    let database = dir.0.join("catalog.db");
    let conn = db::connect(&database).unwrap();
    db::ensure_folder_path(&conn, &dir.0, &dir.0).unwrap();
    db::test_insert_minimal_file(&conn, dir.stl(1).to_str().unwrap(), None).unwrap();
    conn.execute_batch("CREATE TRIGGER no_repair BEFORE UPDATE OF folder_id ON files BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    drop(conn);
    let conn = db::connect(&database).unwrap();
    assert_eq!(db::list_files(&conn).unwrap()[0].folder_id, None);
}

/// Catalogs from before folders had a path keep NULL there; importing and repairing skip them.
#[test]
fn catalog_parent_ignores_folders_without_a_path() {
    let dir = Fixture::new();
    let mut conn = db::connect_in_memory().unwrap();
    conn.execute("INSERT INTO folders (name) VALUES ('old')", []).unwrap();
    let service = ImportJobs::default();
    let job = dropped_job(&service, None);
    finish_models(&service, &job, &mut conn, &[dir.stl(1)]);
    assert_eq!(job.result().unwrap().counts.imported, 1);
}
