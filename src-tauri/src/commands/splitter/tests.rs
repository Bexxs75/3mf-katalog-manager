use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        // Tests run in parallel inside one process: the name alone is not unique.
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mfk-splitter-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Binary STL of a closed 10 mm cube, written triangle by triangle like any STL.
fn cube_stl(path: &Path) {
    let p = |x: f32, y: f32, z: f32| [x * 10.0, y * 10.0, z * 10.0];
    let quads = [
        [p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)],
        [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
        [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
        [p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)],
        [p(1., 1., 0.), p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)],
        [p(0., 1., 0.), p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)],
    ];
    let mut bytes = vec![0u8; 80];
    bytes.extend_from_slice(&12u32.to_le_bytes());
    for [a, b, c, d] in quads {
        for tri in [[a, b, c], [a, c, d]] {
            bytes.extend_from_slice(&[0u8; 12]);
            for corner in tri {
                for v in corner {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            bytes.extend_from_slice(&[0, 0]);
        }
    }
    std::fs::write(path, bytes).unwrap();
}

/// `write_parts` for tests that are not about the original: it lies elsewhere. The session holds
/// the chosen parts only.
fn write_any(
    session: &Path,
    parts: &[&CutPartInfo],
    folder: &Path,
    stem: &str,
    format: PartFormat,
) -> CmdResult<Vec<PathBuf>> {
    let all: Vec<CutPartInfo> = parts.iter().map(|p| (*p).clone()).collect();
    write_ticked(session, &all, parts, folder, stem, format)
}

/// Like `write_any`, for a session with the parts `all` of which only `parts` are ticked.
fn write_ticked(
    session: &Path,
    all: &[CutPartInfo],
    parts: &[&CutPartInfo],
    folder: &Path,
    stem: &str,
    format: PartFormat,
) -> CmdResult<Vec<PathBuf>> {
    write_parts(
        session,
        all,
        parts,
        folder,
        stem,
        format,
        Path::new("/nonexistent/original.stl"),
        Naming::NextFree,
        &[],
    )
}

fn part(file: &str) -> CutPartInfo {
    CutPartInfo {
        part_id: None,
        object_id: None,
        caps: vec![],
        file: file.into(),
        triangles: 12,
        volume_mm3: 1000.0,
        bbox_min: [0.0; 3],
        bbox_max: [10.0; 3],
        sides: vec![1],
        watertight: true,
    }
}

#[test]
fn part_names_never_reuse_a_taken_name() {
    let dir = TempDir::new("names");
    assert_eq!(
        part_names(&dir.0, "Vase", 2, "3mf", &[]).unwrap(),
        ["Vase_Teil01.3mf", "Vase_Teil02.3mf"]
    );
    std::fs::write(dir.0.join("Vase_Teil02.3mf"), b"x").unwrap();
    assert_eq!(
        part_names(&dir.0, "Vase", 2, "3mf", &[]).unwrap(),
        ["Vase-2_Teil01.3mf", "Vase-2_Teil02.3mf"]
    );
    // Another extension is another name.
    assert_eq!(part_names(&dir.0, "Vase", 1, "stl", &[]).unwrap(), ["Vase.stl"]);
    let many = part_names(&dir.0, "M", 120, "stl", &[]).unwrap();
    assert_eq!(
        (many[0].as_str(), many[119].as_str()),
        ("M_Teil001.stl", "M_Teil120.stl")
    );
}

#[test]
#[cfg(unix)]
fn direct_stl_detects_a_full_share_at_close_and_removes_the_partial_file() {
    let dir = TempDir::new("stl-close");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part.stl"));
    let target = dir.0.join("target");
    std::fs::create_dir(&target).unwrap();
    katalog_core::safe_file::set_close_error(Some(libc::ENOSPC));
    let result = write_any(
        &session,
        &[&part("part.stl")],
        &target,
        "part",
        PartFormat::Stl,
    );
    katalog_core::safe_file::set_close_error(None);
    assert_eq!(result.unwrap_err().message, "storageFull");
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
}

#[test]
fn parts_are_written_as_stl_and_as_3mf_that_reads_back_closed() {
    let dir = TempDir::new("write");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part-01.stl"));
    let target = dir.0.join("target");
    std::fs::create_dir_all(&target).unwrap();
    let parts = [part("part-01.stl")];
    let refs: Vec<&CutPartInfo> = parts.iter().collect();

    let stl = write_any(&session, &refs, &target, "Würfel & <Co>", PartFormat::Stl).unwrap();
    assert_eq!(
        std::fs::read(&stl[0]).unwrap(),
        std::fs::read(session.join("out/part-01.stl")).unwrap()
    );

    let threemf = write_any(
        &session,
        &refs,
        &target,
        "Würfel & <Co>",
        PartFormat::ThreeMf,
    )
    .unwrap();
    assert_eq!(threemf[0].file_name().unwrap(), "Würfel & _Co_.3mf");
    let meshes = katalog_core::read::load_render_meshes(&threemf[0]).unwrap();
    let triangles: usize = meshes.iter().map(|m| m.indices.len()).sum();
    assert_eq!(triangles, 12);
    // Welded: 8 corners, so every edge is shared and slicers see a closed body.
    let vertices: usize = meshes.iter().map(|m| m.positions.len()).sum();
    assert_eq!(vertices, 8);
    let xml = threemf_out::model_xml(&meshes, "a<b");
    assert!(xml.contains("name=\"a&lt;b\""));

    // A second save next to the first takes the next free series.
    let again = write_any(
        &session,
        &refs,
        &target,
        "Würfel & <Co>",
        PartFormat::ThreeMf,
    )
    .unwrap();
    assert_eq!(again[0].file_name().unwrap(), "Würfel & _Co_-2.3mf");
}

#[test]
fn a_failed_write_leaves_no_half_set_behind() {
    let dir = TempDir::new("fail");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part-01.stl"));
    let parts = [part("part-01.stl"), part("missing.stl")];
    let refs: Vec<&CutPartInfo> = parts.iter().collect();
    let error = write_any(&session, &refs, &dir.0, "M", PartFormat::Stl).unwrap_err();
    assert_eq!(error.message, "splitterWriteFailed");
    assert!(!dir.0.join("M_Teil1.stl").exists() && !dir.0.join("M_Teil01.stl").exists());
}

#[test]
fn the_engine_reads_stl_and_3mf_directly() {
    let dir = TempDir::new("input");
    let stl = dir.0.join("cube.stl");
    cube_stl(&stl);
    assert_eq!(engine_input(&stl, &dir.0).unwrap(), stl);
    let session = dir.0.join("s");
    std::fs::create_dir_all(session.join("out")).unwrap();
    std::fs::copy(&stl, session.join("out/part-01.stl")).unwrap();
    let written = write_any(
        &session,
        &[&part("part-01.stl")],
        &dir.0,
        "cube",
        PartFormat::ThreeMf,
    )
    .unwrap();
    // A 3MF goes to the engine as it is, so paint and project data reach it.
    assert_eq!(engine_input(&written[0], &dir.0).unwrap(), written[0]);
}

#[test]
#[cfg(unix)]
fn every_conversion_names_a_full_share_and_leaves_nothing_behind() {
    let dir = TempDir::new("all-close");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part.stl"));
    threemf_out::write_part_3mf(
        &session.join("out/part.stl"),
        &session.join("out/part.3mf"),
        "part",
    )
    .unwrap();
    let target = dir.0.join("target");
    std::fs::create_dir(&target).unwrap();
    for (file, format) in [
        ("part.stl", PartFormat::Stl),
        ("part.stl", PartFormat::ThreeMf),
        ("part.3mf", PartFormat::Stl),
        ("part.3mf", PartFormat::ThreeMf),
    ] {
        katalog_core::safe_file::set_close_error(Some(libc::ENOSPC));
        let result = write_any(&session, &[&part(file)], &target, "part", format);
        katalog_core::safe_file::set_close_error(None);
        assert_eq!(result.unwrap_err().message, "storageFull", "{file} {format:?}");
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    }
}

/// A name taken between the check and the write belongs to someone else.
#[test]
fn a_failed_save_never_removes_a_file_it_did_not_create() {
    let dir = TempDir::new("foreign");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part.stl"));
    let target = dir.0.join("foreign.stl");
    std::fs::write(&target, b"foreign").unwrap();
    let error = threemf_out::copy_new(&session.join("out/part.stl"), &target).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&target).unwrap(), b"foreign");
    // The engine's file is gone: no empty target appears.
    let missing = part("missing.stl");
    assert!(write_any(&session, &[&missing], &dir.0, "new", PartFormat::Stl).is_err());
    assert!(!dir.0.join("new.stl").exists());
}

#[test]
fn parts_in_one_engine_file_are_written_once_and_a_3mf_converts_to_stl() {
    let dir = TempDir::new("shared");
    let stl = dir.0.join("cube.stl");
    cube_stl(&stl);
    let session = dir.0.join("s");
    std::fs::create_dir_all(session.join("out")).unwrap();
    std::fs::copy(&stl, session.join("out/part-01.stl")).unwrap();
    let (a, b) = (part("part-01.stl"), part("part-01.stl"));
    let three = write_any(&session, &[&a, &b], &dir.0, "cube", PartFormat::ThreeMf).unwrap();
    assert_eq!(three.len(), 1);
    // Engine file in 3MF, export as STL: converted, 12 triangles of the cube.
    std::fs::copy(&three[0], session.join("out/part-02.3mf")).unwrap();
    let out = dir.0.join("exp");
    std::fs::create_dir_all(&out).unwrap();
    let stls = write_any(
        &session,
        &[&part("part-02.3mf")],
        &out,
        "cube",
        PartFormat::Stl,
    )
    .unwrap();
    assert_eq!(std::fs::metadata(&stls[0]).unwrap().len(), 84 + 12 * 50);
}

#[test]
fn planes_are_checked_before_anything_starts() {
    let ok = CutPlane {
        origin: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        region: None,
    };
    assert!(check_planes(&[ok]).is_ok());
    assert_eq!(
        check_planes(&[]).unwrap_err().message,
        "reqInvalidArguments"
    );
    assert!(check_planes(&vec![ok; MAX_PLANES + 1]).is_err());
    assert!(check_planes(&[CutPlane {
        origin: [0.0; 3],
        normal: [0.0; 3],
        region: None,
    }])
    .is_err());
}

/// Stores a session in `dir` the way a finished job does.
fn stored(state: &SplitterState, dir: PathBuf, file_id: i64) -> String {
    let reservation = state.reserve().unwrap();
    let id = reservation.id().to_string();
    std::fs::create_dir_all(&dir).unwrap();
    reservation.commit(Session {
        dir,
        file_id,
        parts: vec![part("part-01.stl")],
        generation: state.generation(),
    });
    id
}

/// Stores a session the way the window's job does: committed with the window's lease.
fn shown(state: &SplitterState, dir: PathBuf, generation: u64) -> CmdResult<String> {
    let reservation = state.reserve().unwrap();
    let id = reservation.id().to_string();
    std::fs::create_dir_all(&dir).unwrap();
    state
        .commit_for_window(
            reservation,
            Session {
                dir,
                file_id: 1,
                parts: vec![part("part-01.stl")],
                generation,
            },
        )
        .map(|()| id)
}

#[test]
fn sessions_are_found_by_id_and_old_ones_are_deleted() {
    let dir = TempDir::new("sessions");
    let state = SplitterState::default();
    let ids: Vec<String> = (0..3)
        .map(|n| stored(&state, dir.0.join(format!("s{n}")), n))
        .collect();
    assert_eq!(
        ids.iter().collect::<HashSet<_>>().len(),
        3,
        "ids are unique"
    );
    for id in &ids {
        let named = serde_json::json!(format!("session:{id}/a.3mf"));
        assert_eq!(id.len(), 32);
        assert_eq!(ops::session_refs(&named), [id.as_str()], "a plain name");
    }
    assert!(
        !dir.0.join("s0").exists(),
        "only the newest sessions are kept"
    );
    assert_eq!(
        state.with_session(&ids[0], |_| Ok(())).unwrap_err().message,
        "splitterSessionGone"
    );
    assert_eq!(state.with_session(&ids[2], |s| Ok(s.file_id)).unwrap(), 2);
    let session = state
        .with_session(&ids[2], |s| Ok(s.parts.clone()))
        .unwrap();
    let selected = Session {
        dir: dir.0.clone(),
        file_id: 0,
        parts: session,
        generation: 0,
    };
    assert_eq!(
        selected_parts(&selected, &[]).unwrap_err().message,
        "reqInvalidArguments"
    );
    assert_eq!(
        selected_parts(&selected, &[3]).unwrap_err().message,
        "reqInvalidArguments"
    );
    state.discard(&ids[2]);
    assert!(!dir.0.join("s2").exists());
    assert!(state.with_session(&ids[2], |_| Ok(())).is_err());
}

#[test]
fn a_session_being_saved_survives_new_results_and_a_discard() {
    let dir = TempDir::new("pinned");
    let state = SplitterState::default();
    let saved = stored(&state, dir.0.join("saved"), 1);
    let save = state.pin(&saved, PinKind::Save).unwrap();
    for n in 0..3 {
        stored(&state, dir.0.join(format!("new{n}")), 2);
    }
    state.discard(&saved);
    assert!(dir.0.join("saved").is_dir(), "the save still reads it");
    assert_eq!(
        state.pin(&saved, PinKind::Read).err().unwrap().message,
        "splitterSessionGone",
        "a discarded session cannot be opened again"
    );
    drop(save);
    assert!(!dir.0.join("saved").exists(), "deleted after the save");
    assert!(
        !dir.0.join("new0").exists(),
        "older unpinned results are evicted as before"
    );
    assert!(dir.0.join("new1").is_dir() && dir.0.join("new2").is_dir());
}

#[test]
fn all_results_in_use_is_reported_not_deleted() {
    let dir = TempDir::new("full");
    let state = SplitterState::default();
    let pins: Vec<_> = (0..8)
        .map(|n| {
            let id = stored(&state, dir.0.join(format!("s{n}")), n);
            state.pin(&id, PinKind::Proposal).unwrap()
        })
        .collect();
    assert_eq!(
        state.reserve().err().unwrap().message,
        "splitterSessionsPinned"
    );
    assert!((0..8).all(|n| dir.0.join(format!("s{n}")).is_dir()));
    drop(pins);
    assert!(state.reserve().is_ok());
}

#[test]
fn the_window_runs_one_job_and_its_cancel_reaches_only_that_job() {
    let state = SplitterState::default();
    let job = state.begin_job().unwrap();
    assert_eq!(state.begin_job().err().unwrap().message, "splitterBusy");
    // While AI access is off no bridge job can start at all.
    assert!(state.jobs.begin(Owner::Bridge(1)).is_err());
    state.gate.open();
    let owner = state.gate.admit().unwrap();
    let other = state.jobs.begin(owner).unwrap();
    let flag = job.token().flag();
    state.cancel_window_jobs();
    assert!(flag.load(Ordering::SeqCst));
    assert!(!other.token().is_cancelled());
    drop(job);
    let next = state.begin_job().unwrap();
    assert!(!next.token().is_cancelled(), "a new job starts uncancelled");
}

#[test]
fn a_catalog_reset_moves_the_generation_on() {
    let state = SplitterState::default();
    let before = state.generation.current();
    let job = state.begin_job().unwrap();
    state.catalog_changed();
    assert_eq!(state.generation.current(), before + 1);
    assert!(
        job.token().is_cancelled(),
        "a job for the old catalog is cancelled"
    );
    assert_eq!(
        state.check_generation(before).unwrap_err().message,
        "splitterCatalogChanged"
    );
    assert!(state.check_generation(before + 1).is_ok());
}

#[test]
fn a_result_of_a_job_from_the_previous_catalog_is_thrown_away() {
    let dir = TempDir::new("stale-result");
    let state = SplitterState::default();
    let started = state.generation();
    state.catalog_changed();
    let error = shown(&state, dir.0.join("late"), started).unwrap_err();
    assert_eq!(error.message, "splitterCatalogChanged");
    assert!(!dir.0.join("late").exists(), "its files are deleted");
    assert!(state.sessions.is_empty());
    assert!(state.reserve().is_ok(), "its place is free again");
}

#[test]
fn the_source_of_connector_variants_stays_while_the_window_names_it() {
    // KI-003: cut A is the source; the window then shows connector variants B and C of it. With
    // only the eviction policy, B and C (two newer unpinned sessions) evicted A.
    let dir = TempDir::new("leases");
    let state = SplitterState::default();
    let g = state.generation();
    let a = shown(&state, dir.0.join("a"), g).unwrap();
    state.keep_window(std::slice::from_ref(&a)).unwrap();
    let b = shown(&state, dir.0.join("b"), g).unwrap();
    state.keep_window(&[b.clone(), a.clone()]).unwrap();
    let c = shown(&state, dir.0.join("c"), g).unwrap();
    state.keep_window(&[c.clone(), a.clone()]).unwrap();
    assert_eq!(
        state.sessions.pins(&b, PinKind::Preview),
        Some(0),
        "B is no longer named: its lease is gone"
    );
    // Bridge results arriving meanwhile do not evict what the window shows either.
    for n in 0..3 {
        stored(&state, dir.0.join(format!("bridge{n}")), 2);
    }
    assert!(dir.0.join("a").is_dir(), "the source is still there");
    assert!(dir.0.join("c").is_dir(), "the shown variant is still there");
    assert!(
        state.pin(&a, PinKind::Job).is_ok(),
        "a new connector request on A can pin it"
    );
    assert_eq!(state.sessions.pins(&a, PinKind::Preview), Some(1));
    assert!(!state.sessions.contains(&b), "B was evictable and went first");
    // The window closes: every lease goes, the sessions are evictable (or discarded) again.
    state.keep_window(&[]).unwrap();
    assert!(state.leases().is_empty());
    // A and C are the oldest of four unpinned sessions now: evicted as before (two stay).
    assert!(!state.sessions.contains(&a) && !state.sessions.contains(&c));
    assert!(!dir.0.join("a").exists() && !dir.0.join("c").exists());
    assert_eq!(state.sessions.len(), 2);
}

#[test]
fn a_discard_releases_the_window_lease_and_deletes_at_once() {
    let dir = TempDir::new("lease-discard");
    let state = SplitterState::default();
    let a = shown(&state, dir.0.join("a"), state.generation()).unwrap();
    assert_eq!(state.sessions.pins(&a, PinKind::Preview), Some(1));
    state.discard(&a);
    assert!(!dir.0.join("a").exists(), "not deferred by its own lease");
    // Gone sessions and unknown ids are skipped; too many names are refused.
    assert!(state.keep_window(&[a.clone(), "unknown".into()]).is_ok());
    assert!(state.leases().is_empty());
    let many: Vec<String> = (0..=MAX_WINDOW_LEASES).map(|n| n.to_string()).collect();
    assert_eq!(
        state.keep_window(&many).unwrap_err().message,
        "reqInvalidArguments"
    );
}

#[test]
fn a_session_lease_can_be_taken_again_after_a_release() {
    // The window may name a session again (it got the answer late); it is leased once more.
    let dir = TempDir::new("lease-again");
    let state = SplitterState::default();
    let a = shown(&state, dir.0.join("a"), state.generation()).unwrap();
    state.keep_window(&[]).unwrap();
    state.keep_window(std::slice::from_ref(&a)).unwrap();
    state.keep_window(std::slice::from_ref(&a)).unwrap();
    assert_eq!(state.sessions.pins(&a, PinKind::Preview), Some(1), "one lease, not two");
}

#[test]
fn a_job_reads_its_own_copy_of_the_model() {
    let dir = TempDir::new("job-input");
    let stl = dir.0.join("cube.stl");
    cube_stl(&stl);
    let original = std::fs::read(&stl).unwrap();
    let job = JobDir::create(&dir.0.join("jobs")).unwrap();
    let input = job_input(&stl, job.path(), &AtomicBool::new(false)).unwrap();
    assert_ne!(input, stl, "a copy, not the original");
    assert!(input.starts_with(job.path()));
    assert!(has_extension(&input, "stl"), "the engine sees the format");
    // A save of the original after the copy does not reach the job.
    std::fs::write(&stl, b"solid other\nendsolid other\n").unwrap();
    assert_eq!(std::fs::read(&input).unwrap(), original);
    // Once per job: the same folder cannot get a second copy.
    assert_eq!(
        job_input(&stl, job.path(), &AtomicBool::new(false)).unwrap_err().message,
        "splitterSourceUnreadable"
    );
    assert_eq!(std::fs::read(&input).unwrap(), original, "the first copy is kept");
    let folder = job.path().to_path_buf();
    drop(job);
    assert!(!folder.exists(), "the copy ends with the job");
}

#[test]
fn concurrent_saves_never_import_into_a_replaced_catalog() {
    // KI-002: a save takes a share of the catalog, checks the generation of its session and then
    // imports and links; a restore takes the catalog exclusively and moves the generation on.
    // Whatever the interleaving, nothing is imported into a catalog other than the session's own.
    use katalog_core::import::CatalogGate;
    use std::sync::{Arc, Barrier, Mutex};
    for _round in 0..50 {
        let dir = TempDir::new("gate");
        let state = Arc::new(SplitterState::default());
        let gate = Arc::new(CatalogGate::default());
        // What a "catalog" received: (generation of the catalog at import, generation of the session).
        let imported = Arc::new(Mutex::new(Vec::<(u64, u64)>::new()));
        // Shown in the window (leased), so none of the four is evicted by the others.
        let ids: Vec<String> = (0..4)
            .map(|n| shown(&state, dir.0.join(format!("s{n}")), 0).unwrap())
            .collect();
        let start = Arc::new(Barrier::new(ids.len() + 1));
        let savers: Vec<_> = ids
            .iter()
            .map(|id| {
                let (state, gate, imported, start, id) = (
                    Arc::clone(&state),
                    Arc::clone(&gate),
                    Arc::clone(&imported),
                    Arc::clone(&start),
                    id.clone(),
                );
                std::thread::spawn(move || -> CmdResult<()> {
                    start.wait();
                    let _share = gate.import();
                    let session = state.pin(&id, PinKind::Save)?;
                    state.check_generation(session.generation)?;
                    std::thread::yield_now();
                    // "import and link": the catalog is the one of this moment.
                    imported
                        .lock()
                        .unwrap()
                        .push((state.generation(), session.generation));
                    Ok(())
                })
            })
            .collect();
        let restorer = {
            let (state, gate, start) = (Arc::clone(&state), Arc::clone(&gate), Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                // As import_catalog: refused while a save holds a share, otherwise exclusive.
                loop {
                    match gate.exclusive() {
                        Ok(_exclusive) => {
                            state.catalog_changed();
                            return;
                        }
                        Err(e) => {
                            assert_eq!(e.message, "importActive");
                            std::thread::yield_now();
                        }
                    }
                }
            })
        };
        let outcomes: Vec<CmdResult<()>> = savers.into_iter().map(|t| t.join().unwrap()).collect();
        restorer.join().unwrap();
        let imported = imported.lock().unwrap();
        assert!(
            imported.iter().all(|(catalog, session)| catalog == session),
            "imported into a replaced catalog: {imported:?}"
        );
        assert_eq!(
            imported.len()
                + outcomes
                    .iter()
                    .filter(|o| o
                        .as_ref()
                        .is_err_and(|e| e.message == "splitterCatalogChanged"))
                    .count(),
            ids.len(),
            "every save either imported in its own catalog or was refused as stale"
        );
        assert_eq!(state.generation(), 1);
    }
}

#[test]
fn session_references_are_collected_once_and_only_plain() {
    let args = serde_json::json!({
        "parts": [{"file": "session:abc/p1.3mf"}, {"file": "session:abc/p2.3mf"}],
        "other": "session:def/x.3mf",
        "bad": ["session:../x/y.3mf", "session:noslash", "plain"],
    });
    assert_eq!(ops::session_refs(&args), ["abc", "def"]);
}

#[test]
fn parts_join_the_original_in_a_bundle() {
    let conn = db::connect_in_memory().unwrap();
    let file =
        |name: &str| db::test_insert_minimal_file(&conn, &format!("/tmp/{name}"), None).unwrap();
    let original = file("vase.3mf");
    let (a, b) = (file("vase_Teil01.3mf"), file("vase_Teil02.3mf"));
    let bundle = link_parts(&conn, original, "vase", &[a.to_string(), b.to_string()])
        .expect("bundle created");
    let dto = katalog_core::read::list_bundles(&conn)
        .unwrap()
        .into_iter()
        .find(|x| x.id == bundle)
        .unwrap();
    assert_eq!(
        (dto.name.as_str(), dto.kind.as_str(), dto.members.len()),
        ("vase", "parts", 3)
    );
    // A later cut of the same original adds to that bundle instead of making a second one.
    let c = file("vase-2_Teil01.3mf");
    assert_eq!(
        link_parts(&conn, original, "vase", &[c.to_string()]).unwrap(),
        bundle
    );
    assert_eq!(katalog_core::read::list_bundles(&conn).unwrap().len(), 1);
    // Unknown ids make the link fail with a reported reason; the parts are saved either way.
    assert!(link_parts(&conn, original, "vase", &["999999".into()]).is_err());
}

#[test]
fn a_full_bundle_is_noticed_before_anything_is_saved() {
    let conn = db::connect_in_memory().unwrap();
    let file =
        |n: usize| db::test_insert_minimal_file(&conn, &format!("/tmp/f{n}.3mf"), None).unwrap();
    let original = file(0);
    // Not in a bundle yet: the new bundle holds the original plus the parts.
    assert!(check_bundle_capacity(&conn, original, 199).is_ok());
    assert_eq!(
        check_bundle_capacity(&conn, original, 200)
            .unwrap_err()
            .message,
        "bundleTooManyFiles"
    );
    let members: Vec<String> = std::iter::once(original)
        .chain((1..199).map(file))
        .map(|id| id.to_string())
        .collect();
    katalog_core::write::create_bundle_with(
        &conn,
        "big".into(),
        "parts".into(),
        members,
        None,
        None,
    )
    .unwrap();
    // 199 members: one more fits, two do not.
    assert!(check_bundle_capacity(&conn, original, 1).is_ok());
    assert_eq!(
        check_bundle_capacity(&conn, original, 2)
            .unwrap_err()
            .message,
        "bundleTooManyFiles"
    );
}

#[test]
fn a_run_lists_what_each_written_file_holds() {
    let dir = TempDir::new("info");
    std::fs::create_dir_all(dir.0.join("out")).unwrap();
    cube_stl(&dir.0.join("out").join("cube.stl"));
    let info = crate::commands::splitter::run_file_info(&dir.0, "cube.stl");
    assert_eq!((info.triangles, info.size_mm), (12, [10.0, 10.0, 10.0]));
    assert_eq!(
        crate::commands::splitter::run_file_info(&dir.0, "missing.3mf").triangles,
        0
    );
}

/// The generic operations against a real engine: analysis, repair and connectors on a real cut.
#[test]
fn a_real_engine_runs_the_generic_operations() {
    use crate::commands::splitter::ops::run_request;
    use serde_json::json;
    let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
        return;
    };
    let program = Path::new(&program);
    let dir = TempDir::new("e2e-ops");
    let model = dir.0.join("cube.stl");
    cube_stl(&model);
    let cancel = AtomicBool::new(false);
    let run = |command: &str, args: serde_json::Value| {
        run_request(program, command, args, &cancel, &mut |_| {})
    };
    let check = run("check_mesh", json!({"input": model})).unwrap();
    println!("check_mesh: {check}");
    let repaired_dir = dir.0.join("repaired");
    std::fs::create_dir_all(&repaired_dir).unwrap();
    let repair = run(
        "repair_mesh",
        json!({"input": model, "outputDir": repaired_dir}),
    )
    .unwrap();
    println!("repair_mesh: {repair}");
    assert!(
        std::fs::read_dir(&repaired_dir).unwrap().count() > 0,
        "the repair wrote a file"
    );
    // Cut, then join the two parts with connectors.
    let work = dir.0.join("work");
    let planes = vec![CutPlane {
        origin: [0.0, 0.0, 5.0],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let cut = run_cut(program, &model, &work, planes, true, &cancel, &mut |_| {}).unwrap();
    assert_eq!(cut.parts.len(), 2);
    let inputs: Vec<serde_json::Value> = cut
        .parts
        .iter()
        .map(|p| {
            let value = serde_json::to_value(p).unwrap();
            json!({"input": work.join("out").join(value["file"].as_str().unwrap()), "partId": value["partId"], "caps": value["caps"]})
        })
        .collect();
    let pair = cut.parts[0].caps[0]
        .pair
        .as_ref()
        .expect("a cap knows its neighbour");
    let out = dir.0.join("joined");
    std::fs::create_dir_all(&out).unwrap();
    let joined = run(
        "add_connectors",
        json!({
            "parts": inputs,
            "outputDir": out,
            "pairs": [{"capA": cut.parts[0].caps[0].cap_id, "capB": pair.cap_id}],
            "spec": {"shape": "cuboid", "peg": "partial", "sizeMm": 3.0, "lengthMm": 2.0, "clearanceMm": 0.0},
            "count": {"kind": "fixed", "count": 1},
        }),
    );
    println!("add_connectors: {joined:?}");
    let joined = joined.unwrap();
    assert!(std::fs::read_dir(&out).unwrap().count() >= 2, "{joined}");
}

/// A cut at an awkward position, then connectors: part files store single precision, so the cut
/// faces must still be recognised.
#[test]
fn a_real_engine_joins_parts_cut_at_an_awkward_position() {
    use crate::commands::splitter::ops::run_request;
    use serde_json::json;
    let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
        return;
    };
    let program = Path::new(&program);
    let dir = TempDir::new("e2e-awkward");
    let model = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/katalog-core/tests/fixtures/synthetic-bambu-colors.3mf");
    let cancel = AtomicBool::new(false);
    let work = dir.0.join("work");
    let planes = vec![CutPlane {
        origin: [0.0, 0.0, 3.7013],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let cut = run_cut(program, &model, &work, planes, true, &cancel, &mut |_| {}).unwrap();
    assert_eq!(cut.parts.len(), 2);
    let inputs: Vec<serde_json::Value> = cut
        .parts
        .iter()
        .map(|p| {
            let value = serde_json::to_value(p).unwrap();
            json!({"input": work.join("out").join(value["file"].as_str().unwrap()), "partId": value["partId"], "objectId": value["objectId"], "caps": value["caps"]})
        })
        .collect();
    let pair = cut.parts[0].caps[0]
        .pair
        .as_ref()
        .expect("a cap knows its neighbour");
    let out = dir.0.join("joined");
    std::fs::create_dir_all(&out).unwrap();
    let joined = run_request(
        program,
        "add_connectors",
        json!({
            "parts": inputs,
            "outputDir": out,
            "pairs": [{"capA": cut.parts[0].caps[0].cap_id, "capB": pair.cap_id}],
            "spec": {"shape": "cylinder", "peg": "partial", "sizeMm": 3.0, "lengthMm": 2.0, "clearanceMm": 0.2, "axialClearanceMm": 0.2},
            "count": {"kind": "area", "cm2": 4.0},
            "minWallMm": 1.2,
            "minSpacingMm": 2.0,
        }),
        &cancel,
        &mut |_| {},
    );
    println!("add_connectors: {joined:?}");
    joined.unwrap();
}

/// A rim without connectors: ridge on one part, groove in the other.
#[test]
fn a_real_engine_joins_parts_with_a_rim_only() {
    use crate::commands::splitter::ops::run_request;
    use serde_json::json;
    let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
        return;
    };
    let program = Path::new(&program);
    let dir = TempDir::new("e2e-rim-only");
    let model = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/katalog-core/tests/fixtures/synthetic-bambu-colors.3mf");
    let cancel = AtomicBool::new(false);
    let work = dir.0.join("work");
    let planes = vec![CutPlane {
        origin: [0.0, 0.0, 3.7013],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let cut = run_cut(program, &model, &work, planes, true, &cancel, &mut |_| {}).unwrap();
    assert_eq!(cut.parts.len(), 2);
    let inputs: Vec<serde_json::Value> = cut
        .parts
        .iter()
        .map(|p| {
            let value = serde_json::to_value(p).unwrap();
            json!({"input": work.join("out").join(value["file"].as_str().unwrap()), "partId": value["partId"], "objectId": value["objectId"], "caps": value["caps"]})
        })
        .collect();
    let pair = cut.parts[0].caps[0]
        .pair
        .as_ref()
        .expect("a cap knows its neighbour");
    let out = dir.0.join("joined");
    std::fs::create_dir_all(&out).unwrap();
    let joined = run_request(
        program,
        "add_connectors",
        json!({
            "parts": inputs,
            "outputDir": out,
            "pairs": [{"capA": cut.parts[0].caps[0].cap_id, "capB": pair.cap_id}],
            "spec": {"shape": "none", "peg": "partial", "sizeMm": 3.0, "lengthMm": 2.0, "clearanceMm": 0.2, "axialClearanceMm": 0.2},
            "count": {"kind": "area", "cm2": 4.0},
            "minWallMm": 1.2,
            "minSpacingMm": 2.0,
            "rim": {"widthMm": 1.6, "heightMm": 2.0, "edgeDistanceMm": 1.2, "clearanceMm": 0.2},
        }),
        &cancel,
        &mut |_| {},
    );
    println!("add_connectors: {joined:?}");
    let joined = joined.unwrap();
    assert_eq!(joined["parts"].as_array().unwrap().len(), 2);
}

/// Rim and a connector inside it.
#[test]
fn a_real_engine_joins_parts_with_a_rim_and_a_connector() {
    use crate::commands::splitter::ops::run_request;
    use serde_json::json;
    let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
        return;
    };
    let program = Path::new(&program);
    let dir = TempDir::new("e2e-rim-connector");
    let model = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/katalog-core/tests/fixtures/synthetic-bambu-colors.3mf");
    let cancel = AtomicBool::new(false);
    let work = dir.0.join("work");
    let planes = vec![CutPlane {
        origin: [0.0, 0.0, 3.7013],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let cut = run_cut(program, &model, &work, planes, true, &cancel, &mut |_| {}).unwrap();
    assert_eq!(cut.parts.len(), 2);
    let inputs: Vec<serde_json::Value> = cut
        .parts
        .iter()
        .map(|p| {
            let value = serde_json::to_value(p).unwrap();
            json!({"input": work.join("out").join(value["file"].as_str().unwrap()), "partId": value["partId"], "objectId": value["objectId"], "caps": value["caps"]})
        })
        .collect();
    let pair = cut.parts[0].caps[0]
        .pair
        .as_ref()
        .expect("a cap knows its neighbour");
    let out = dir.0.join("joined");
    std::fs::create_dir_all(&out).unwrap();
    let joined = run_request(
        program,
        "add_connectors",
        json!({
            "parts": inputs,
            "outputDir": out,
            "pairs": [{"capA": cut.parts[0].caps[0].cap_id, "capB": pair.cap_id}],
            "spec": {"shape": "cylinder", "peg": "partial", "sizeMm": 2.0, "lengthMm": 2.0, "clearanceMm": 0.2, "axialClearanceMm": 0.2},
            "count": {"kind": "area", "cm2": 4.0},
            "minWallMm": 1.2,
            "minSpacingMm": 2.0,
            "rim": {"widthMm": 1.0, "heightMm": 2.0, "edgeDistanceMm": 0.8, "clearanceMm": 0.2},
        }),
        &cancel,
        &mut |_| {},
    );
    println!("add_connectors: {joined:?}");
    let joined = joined.unwrap();
    assert_eq!(joined["parts"].as_array().unwrap().len(), 2);
}

/// Cuts with a real engine binary: `MFK_SPLITTER_ENGINE=/path/to/mf-splitter-engine`.
#[test]
fn a_real_engine_cuts_a_model_end_to_end() {
    let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
        return;
    };
    let dir = TempDir::new("e2e");
    let model = dir.0.join("cube.stl");
    cube_stl(&model);
    let work = dir.0.join("work");
    let mut stages = Vec::new();
    let cancel = AtomicBool::new(false);
    let planes = vec![CutPlane {
        origin: [0.0, 0.0, 5.0],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let result = run_cut(
        Path::new(&program),
        &model,
        &work,
        planes,
        true,
        &cancel,
        &mut |p| stages.push(p.stage),
    )
    .unwrap();
    println!(
        "backend {}, exact {}, parts {}",
        result.backend,
        result.exact,
        result.parts.len()
    );
    assert_eq!(result.parts.len(), 2);
    assert_eq!(stages.first().map(String::as_str), Some("prepare"));
    assert!(stages.iter().any(|s| s == "cut"));
    let triangles: u64 = result.parts.iter().map(|p| p.triangles).sum();
    if !result.exact {
        assert_eq!(triangles, 12, "the stub keeps every triangle");
    }
    // A plane outside the model has nothing to cut: the engine's own reason comes through.
    let outside = vec![CutPlane {
        origin: [0.0, 0.0, 50.0],
        normal: [0.0, 0.0, 1.0],
        region: None,
    }];
    let error = run_cut(
        Path::new(&program),
        &model,
        &dir.0.join("work2"),
        outside,
        true,
        &cancel,
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(error.message, "splitterFailed");
    assert_eq!(error.params, vec!["splitterErrNothingToCut".to_string()]);
}

#[test]
fn typed_names_become_one_safe_file_name() {
    let source = Path::new("/models/Vase.3mf");
    assert_eq!(base_name(None, source), "Vase");
    assert_eq!(base_name(Some("  "), source), "Vase");
    assert_eq!(base_name(Some("../../etc/passwd"), source), "....etcpasswd");
    assert_eq!(base_name(Some(".."), source), "Vase");
    assert_eq!(base_name(Some("Turm: oben?"), source), "Turm oben");
    assert_eq!(base_name(Some("Turm."), source), "Turm");
    assert_eq!(base_name(Some(&"x".repeat(300)), source).len(), 120);
}

mod run_ops {
    use super::*;
    use crate::commands::splitter::ops::{
        engine_args, operation, output_files, resolve_session_paths, Output,
    };
    use serde_json::json;

    #[test]
    fn only_known_operations_run_and_each_has_its_output_kind() {
        assert!(operation("rm_rf").is_none());
        assert!(
            operation("cut_plane").is_none(),
            "the plane cut has its own command"
        );
        assert!(matches!(operation("check_mesh"), Some((_, Output::None))));
        assert!(matches!(
            operation("color_split"),
            Some((_, Output::Folder))
        ));
        assert!(matches!(operation("smooth_paint"), Some((_, Output::File))));
        assert!(matches!(operation("paint_apply"), Some((_, Output::File))));
    }

    #[test]
    fn the_interface_cannot_name_paths_but_the_catalog_fills_them_in() {
        let dir = TempDir::new("args");
        let input = dir.0.join("in.3mf");
        let out = dir.0.join("out");
        let args = engine_args(
            json!({"method": "patch"}),
            Output::Folder,
            Some(&input),
            &out,
            "x.3mf",
        )
        .unwrap();
        assert_eq!(args["input"], input.to_string_lossy().as_ref());
        assert_eq!(args["outputDir"], out.to_string_lossy().as_ref());
        assert_eq!(args["method"], "patch");
        let file = engine_args(json!({}), Output::File, Some(&input), &out, "painted.3mf").unwrap();
        assert_eq!(
            file["output"],
            out.join("painted.3mf").to_string_lossy().as_ref()
        );
        for key in ["input", "outputDir", "output"] {
            let error = engine_args(
                json!({ key: "/etc/passwd" }),
                Output::Folder,
                Some(&input),
                &out,
                "x",
            )
            .unwrap_err();
            assert_eq!(error.message, "reqInvalidArguments", "{key}");
        }
        assert!(engine_args(json!([1]), Output::None, None, &out, "x").is_err());
        // A file of an earlier session (resolved from `session:<id>/<file>`) stays the input:
        // the painting just applied goes on into the colour split.
        let sessions = TempDir::new("args-sessions");
        let run_out = sessions.0.join("s2").join("out");
        let earlier = sessions.0.join("s1").join("out").join("painted.3mf");
        let args = engine_args(
            json!({ "input": earlier.to_string_lossy() }),
            Output::Folder,
            Some(&input),
            &run_out,
            "x.3mf",
        )
        .unwrap();
        assert_eq!(args["input"], earlier.to_string_lossy().as_ref());
        // ... but no file outside the sessions folder, and never as an output.
        let outside = sessions.0.parent().unwrap().join("elsewhere.3mf");
        for (key, value) in [("input", &outside), ("output", &earlier), ("outputDir", &earlier)] {
            let own = json!({ key: value.to_string_lossy() });
            assert!(engine_args(own, Output::Folder, Some(&input), &run_out, "x").is_err(), "{key}");
        }
    }

    #[test]
    fn session_files_resolve_only_to_plain_files_the_engine_wrote() {
        let root = TempDir::new("sessions");
        let out = root.0.join("abc").join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("part-01.3mf"), b"x").unwrap();
        let mut ok = json!({"parts": [{"input": "session:abc/part-01.3mf"}], "n": 3});
        resolve_session_paths(&mut ok, &root.0).unwrap_or_else(|e| {
            let file = out.join("part-01.3mf");
            panic!(
                "{e:?}: root={:?} out={:?} out_is_dir={} file_is_file={}",
                root.0,
                out,
                out.is_dir(),
                file.is_file()
            )
        });
        assert_eq!(
            ok["parts"][0]["input"],
            out.join("part-01.3mf").to_string_lossy().as_ref()
        );
        for bad in [
            "session:abc/../x",
            "session:../abc/part-01.3mf",
            "session:abc/missing.3mf",
            "session:abc",
            "session:abc/.hidden",
        ] {
            let mut v = json!(bad);
            assert!(resolve_session_paths(&mut v, &root.0).is_err(), "{bad}");
        }
        assert_eq!(output_files(&out).unwrap(), ["part-01.3mf"]);
    }
}

/// Sweep over real models (set MFK_SPLITTER_SAMPLES to a folder of .3mf files): check, cut in the
/// middle, analyse colours. Prints one line per file; fails at the end when an operation errored.
#[test]
fn a_real_engine_sweeps_real_models() {
    use crate::commands::splitter::ops::run_request;
    use serde_json::json;
    use std::time::Instant;
    let (Ok(program), Ok(samples)) = (
        std::env::var("MFK_SPLITTER_ENGINE"),
        std::env::var("MFK_SPLITTER_SAMPLES"),
    ) else {
        return;
    };
    let program = Path::new(&program);
    let cancel = AtomicBool::new(false);
    let dir = TempDir::new("e2e-sweep");
    let mut failures = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(&samples)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| has_extension(p, "3mf"))
        .collect();
    files.sort();
    for (n, model) in files.iter().enumerate() {
        let name = model.file_name().unwrap().to_string_lossy().into_owned();
        let started = Instant::now();
        let check = run_request(
            program,
            "check_mesh",
            json!({"input": model}),
            &cancel,
            &mut |_| {},
        );
        let check = match check {
            Ok(v) => v,
            Err(e) => {
                println!("{name}: check_mesh ERR {e:?}");
                // Projects with modifiers are refused on purpose.
                if !format!("{e:?}").contains("splitterErrUnsupported") {
                    failures.push(format!("{name}: check_mesh"));
                }
                continue;
            }
        };
        let report = &check["objects"][0]["report"];
        let bbox = |key: &str| {
            report[key]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>())
        };
        let (min, max) = (bbox("bbox_min"), bbox("bbox_max"));
        println!(
            "{name}: check {:?} objects={} bbox={:?}..{:?}",
            started.elapsed(),
            check["objects"].as_array().map_or(0, |a| a.len()),
            min,
            max
        );
        if let (Some(min), Some(max)) = (min, max) {
            if min.len() == 3 && max.len() == 3 {
                let z = (min[2] + max[2]) / 2.0;
                let work = dir.0.join(format!("work{n}"));
                let t = Instant::now();
                let planes = vec![CutPlane {
                    origin: [0.0, 0.0, z],
                    normal: [0.0, 0.0, 1.0],
                    region: None,
                }];
                match run_cut(program, model, &work, planes, true, &cancel, &mut |_| {}) {
                    Ok(cut) => println!(
                        "  cut z={z:.2}: {} parts in {:?}",
                        cut.parts.len(),
                        t.elapsed()
                    ),
                    Err(e) => {
                        println!("  cut ERR {e:?}");
                        failures.push(format!("{name}: cut"));
                    }
                }
            }
        }
        let t = Instant::now();
        match run_request(
            program,
            "analyze_colors",
            json!({"input": model}),
            &cancel,
            &mut |_| {},
        ) {
            Ok(v) => println!(
                "  analyze_colors in {:?}: {}",
                t.elapsed(),
                v.to_string().chars().take(160).collect::<String>()
            ),
            Err(e) => {
                println!("  analyze_colors ERR {e:?}");
                failures.push(format!("{name}: analyze_colors"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// The user's report: "the original is overwritten". Saving next to the original under the
/// original's own name must never touch it; the guard refuses, the original stays byte for byte.
#[test]
fn saving_under_the_originals_name_never_touches_the_original() {
    let dir = TempDir::new("original");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    cube_stl(&session.join("out/part-01.stl"));
    let original = dir.0.join("Vase.stl");
    std::fs::write(&original, b"original bytes").unwrap();
    let refs = [&part("part-01.stl")];

    // Exact names (the dialog's way): the one file would be `Vase.stl`, the original.
    let error = write_parts(
        &session,
        &[],
        &refs,
        &dir.0,
        "Vase",
        PartFormat::Stl,
        &original,
        Naming::Exact,
        &[],
    )
    .unwrap_err();
    assert_eq!(error.message, "splitterTargetIsSource");
    assert_eq!(std::fs::read(&original).unwrap(), b"original bytes");

    // The older way without a dialog takes the next free name and leaves the original alone.
    let written = write_parts(
        &session,
        &[],
        &refs,
        &dir.0,
        "Vase",
        PartFormat::Stl,
        &original,
        Naming::NextFree,
        &[],
    )
    .unwrap();
    assert_eq!(written[0].file_name().unwrap(), "Vase-2.stl");
    assert_eq!(std::fs::read(&original).unwrap(), b"original bytes");

    // Any other existing file is refused with its name, never replaced.
    std::fs::write(dir.0.join("Vase-geteilt.stl"), b"other").unwrap();
    let error = write_parts(
        &session,
        &[],
        &refs,
        &dir.0,
        "Vase-geteilt",
        PartFormat::Stl,
        &original,
        Naming::Exact,
        &[],
    )
    .unwrap_err();
    assert_eq!(
        (error.message.as_str(), error.params.clone()),
        ("splitterTargetExists", vec!["Vase-geteilt.stl".to_string()])
    );
    assert_eq!(
        std::fs::read(dir.0.join("Vase-geteilt.stl")).unwrap(),
        b"other"
    );
}

#[cfg(unix)]
#[test]
fn the_original_is_recognised_through_links_and_other_spellings() {
    let dir = TempDir::new("link");
    let real = dir.0.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let original = real.join("Vase.3mf");
    std::fs::write(&original, b"x").unwrap();
    // A folder link: <dir>/via/Vase.3mf is the original.
    std::os::unix::fs::symlink(&real, dir.0.join("via")).unwrap();
    assert!(is_same_file(&dir.0.join("via/Vase.3mf"), &original));
    assert!(is_same_file(&real.join("./Vase.3mf"), &original));
    // A file link next to it points at the original as well.
    std::os::unix::fs::symlink(&original, real.join("Link.3mf")).unwrap();
    assert!(is_same_file(&real.join("Link.3mf"), &original));
    assert!(!is_same_file(&real.join("Vase-geteilt.3mf"), &original));

    // The guard sees a folder reached through the link as the original's folder.
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    std::fs::copy(&original, session.join("out/part-01.3mf")).unwrap();
    let error = write_parts(
        &session,
        &[],
        &[&part("part-01.3mf")],
        &dir.0.join("via"),
        "Vase",
        PartFormat::ThreeMf,
        &original,
        Naming::Exact,
        &[],
    )
    .unwrap_err();
    assert_eq!(error.message, "splitterTargetIsSource");
    assert_eq!(std::fs::read(&original).unwrap(), b"x");
}

#[test]
fn the_save_plan_lists_names_and_suggests_a_free_one() {
    let dir = TempDir::new("plan");
    let free = save_names(&dir.0, "Vase-geteilt", 2, "3mf", &[]);
    assert_eq!(
        free,
        SaveNamesDto {
            file_names: vec![
                "Vase-geteilt_Teil01.3mf".into(),
                "Vase-geteilt_Teil02.3mf".into()
            ],
            taken: vec![],
            suggestion: None,
        }
    );
    std::fs::write(dir.0.join("Vase-geteilt_Teil02.3mf"), b"x").unwrap();
    std::fs::write(dir.0.join("Vase-geteilt-2_Teil01.3mf"), b"x").unwrap();
    let taken = save_names(&dir.0, "Vase-geteilt", 2, "3mf", &[]);
    assert_eq!(taken.taken, ["Vase-geteilt_Teil02.3mf"]);
    assert_eq!(taken.suggestion.as_deref(), Some("Vase-geteilt-3"));
    // One file: no part number.
    assert_eq!(
        save_names(&dir.0, "Vase-angepasst", 1, "stl", &[]).file_names,
        ["Vase-angepasst.stl"]
    );
}

#[test]
fn a_save_goes_only_into_folders_the_user_chose() {
    let dir = TempDir::new("folder");
    let conn = db::connect_in_memory().unwrap();
    let approved = super::super::archives::ApprovedTargets::default();
    let home = dir.0.join("models");
    let other = dir.0.join("other");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let source = home.join("Vase.3mf");
    assert_eq!(save_folder(&conn, &approved, &source, None).unwrap(), home);
    assert_eq!(
        save_folder(&conn, &approved, &source, Some(&home.to_string_lossy())).unwrap(),
        home
    );
    let other_text = other.to_string_lossy().into_owned();
    assert_eq!(
        save_folder(&conn, &approved, &source, Some(&other_text))
            .unwrap_err()
            .message,
        "archiveTargetNotApproved"
    );
    approved.approve(&other);
    assert_eq!(
        save_folder(&conn, &approved, &source, Some(&other_text)).unwrap(),
        other
    );
}

#[test]
fn a_new_parts_bundle_takes_the_typed_name_or_the_originals() {
    assert_eq!(bundle_name_for(None, "vase.3mf"), "vase");
    assert_eq!(bundle_name_for(Some("   "), "vase.3mf"), "vase");
    assert_eq!(
        bundle_name_for(Some(" Vase v1.2 "), "vase.3mf"),
        "Vase v1.2"
    );
    assert_eq!(
        bundle_name_for(Some(&"x".repeat(300)), "vase.3mf").len(),
        120
    );
}

mod figures {
    use super::*;
    use crate::commands::splitter::ops::{
        figure_ids, input_for_figures, list_figures, MAX_FIGURES,
    };
    use std::io::Write;

    /// A 3MF with two cubes ("Links" at x 0, "Rechts" at x 30) as separate build objects.
    fn two_figures(path: &Path) {
        let cube = |id: u32, name: &str| {
            let v: String = (0..8)
                .map(|i| {
                    format!(
                        r#"<vertex x="{}" y="{}" z="{}"/>"#,
                        (i & 1) * 10,
                        (i >> 1 & 1) * 10,
                        (i >> 2 & 1) * 10
                    )
                })
                .collect();
            let t: String = [
                [0, 2, 1],
                [1, 2, 3],
                [4, 5, 6],
                [5, 7, 6],
                [0, 1, 4],
                [1, 5, 4],
                [2, 6, 3],
                [3, 6, 7],
                [0, 4, 2],
                [2, 4, 6],
                [1, 3, 5],
                [3, 7, 5],
            ]
            .iter()
            .map(|[a, b, c]| format!(r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#))
            .collect();
            format!(
                r#"<object id="{id}" name="{name}" type="model"><mesh><vertices>{v}</vertices><triangles>{t}</triangles></mesh></object>"#
            )
        };
        let model = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>{}{}</resources><build><item objectid="1"/><item objectid="2" transform="1 0 0 0 1 0 0 0 1 30 0 0"/></build></model>"#,
            cube(1, "Links"),
            cube(2, "Rechts")
        );
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#).unwrap();
        zip.start_file("_rels/.rels", options).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#).unwrap();
        zip.start_file("3D/3dmodel.model", options).unwrap();
        zip.write_all(model.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn the_chosen_figures_are_checked_and_sorted() {
        assert_eq!(figure_ids(None).unwrap(), Vec::<u32>::new());
        assert_eq!(figure_ids(Some(vec![4, 2, 4])).unwrap(), vec![2, 4]);
        assert!(figure_ids(Some((0..=MAX_FIGURES as u32).collect())).is_err());
    }

    #[test]
    fn without_figures_or_for_a_mesh_file_the_input_stays() {
        let dir = TempDir::new("figures-none");
        let stl = dir.0.join("cube.stl");
        cube_stl(&stl);
        let cancel = AtomicBool::new(false);
        // No engine is started for these: the program does not even exist.
        let missing = dir.0.join("no-engine");
        let same = input_for_figures(&missing, &stl, &dir.0, &[1], &cancel, &mut |_| {}).unwrap();
        assert_eq!(same, stl);
        let threemf = dir.0.join("two.3mf");
        two_figures(&threemf);
        let all = input_for_figures(&missing, &threemf, &dir.0, &[], &cancel, &mut |_| {}).unwrap();
        assert_eq!(all, threemf);
        assert!(!dir.0.join("figures").exists());
    }

    /// With `MFK_SPLITTER_ENGINE` set: the engine lists both figures, a cut of one figure cuts
    /// only that one, and the model file is not touched.
    #[test]
    fn a_cut_of_one_figure_leaves_the_other_out() {
        let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
            return;
        };
        let program = Path::new(&program);
        let dir = TempDir::new("figures-cut");
        let model = dir.0.join("two.3mf");
        two_figures(&model);
        let original = std::fs::read(&model).unwrap();
        let cancel = AtomicBool::new(false);
        let listed = list_figures(program, &model, &cancel).unwrap();
        let names: Vec<_> = listed.iter().map(|o| o.name.clone().unwrap()).collect();
        assert_eq!(names, ["Links", "Rechts"]);
        let planes = vec![CutPlane {
            origin: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, 1.0],
            region: None,
        }];
        let whole = run_cut(
            program,
            &model,
            &dir.0.join("whole"),
            planes.clone(),
            true,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        let right = listed[1].object_id;
        let one = run_cut_figures(
            program,
            &model,
            &dir.0.join("jobs"),
            &dir.0.join("one"),
            planes,
            true,
            &[right],
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(whole.parts.len(), 4, "both figures cut in two");
        assert_eq!(one.parts.len(), 2, "only the chosen figure");
        assert!(
            one.parts.iter().all(|p| p.bbox_min[0] >= 29.0),
            "{:?}",
            one.parts
        );
        assert_eq!(std::fs::read(&model).unwrap(), original);
    }

    /// The engine writes all parts on the same side of the cut into one file. A session whose
    /// file `part-01.3mf` holds the parts "Links" (object 1) and "Rechts" (object 2).
    fn shared_file_session(dir: &Path) -> (PathBuf, Vec<CutPartInfo>) {
        let session = dir.join("session");
        std::fs::create_dir_all(session.join("out")).unwrap();
        two_figures(&session.join("out/part-01.3mf"));
        let parts = [1, 2]
            .map(|id| CutPartInfo {
                object_id: Some(id),
                ..part("part-01.3mf")
            })
            .to_vec();
        (session, parts)
    }

    fn object_names(path: &Path) -> Vec<Option<String>> {
        let doc = splitter_3mf::Document::read(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(splitter_3mf::verify::check_consistency(&doc), Vec::<String>::new());
        doc.build_objects().unwrap().into_iter().map(|o| o.name).collect()
    }

    /// The panel promises that unticked parts are not saved; a part that shares its file with a
    /// ticked one was written all the same.
    #[test]
    fn an_unticked_part_stays_out_of_the_file_it_shares() {
        let dir = TempDir::new("unticked-3mf");
        let (session, parts) = shared_file_session(&dir.0);
        let folder = dir.0.join("saved");
        std::fs::create_dir_all(&folder).unwrap();
        let written = write_ticked(&session, &parts, &[&parts[0]], &folder, "Paar", PartFormat::ThreeMf).unwrap();
        assert_eq!(written.len(), 1);
        // One file: it is named like the stem, and so is its only part.
        assert_eq!(object_names(&written[0]), [Some("Paar".to_string())]);
        let xml = {
            let mut zip = zip::ZipArchive::new(std::fs::File::open(&written[0]).unwrap()).unwrap();
            std::io::read_to_string(zip.by_name("3D/3dmodel.model").unwrap()).unwrap()
        };
        assert_eq!(xml.matches("<object ").count(), 1, "{xml}");
        assert_eq!(xml.matches("<item ").count(), 1, "{xml}");
        assert!(!xml.contains("Rechts"), "{xml}");
        // Both ticked: both stay, each with its own name.
        let both = write_ticked(&session, &parts, &[&parts[0], &parts[1]], &folder, "Beide", PartFormat::ThreeMf).unwrap();
        assert_eq!(
            object_names(&both[0]),
            [Some("Beide – Links".to_string()), Some("Beide – Rechts".to_string())]
        );
    }

    #[test]
    fn an_unticked_part_stays_out_of_the_stl_of_the_file_it_shares() {
        let dir = TempDir::new("unticked-stl");
        let (session, parts) = shared_file_session(&dir.0);
        let folder = dir.0.join("saved");
        std::fs::create_dir_all(&folder).unwrap();
        let triangles = |path: &Path| -> usize {
            let meshes = katalog_core::read::load_render_meshes(path).unwrap();
            meshes.iter().map(|m| m.indices.len()).sum()
        };
        let one = write_ticked(&session, &parts, &[&parts[1]], &folder, "Eins", PartFormat::Stl).unwrap();
        assert_eq!(triangles(&one[0]), 12, "one cube");
        let both = write_ticked(&session, &parts, &[&parts[0], &parts[1]], &folder, "Beide", PartFormat::Stl).unwrap();
        assert_eq!(triangles(&both[0]), 24, "two cubes");
    }

    /// With `MFK_SPLITTER_ENGINE` set: two figures cut in two give four parts in two files (one
    /// per side). Unticking one part leaves three objects in the saved files, not four.
    #[test]
    fn a_real_cut_saves_only_the_ticked_parts() {
        let Ok(program) = std::env::var("MFK_SPLITTER_ENGINE") else {
            return;
        };
        let dir = TempDir::new("unticked-e2e");
        let model = dir.0.join("two.3mf");
        two_figures(&model);
        let cancel = AtomicBool::new(false);
        let planes = vec![CutPlane {
            origin: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, 1.0],
            region: None,
        }];
        let work = dir.0.join("work");
        let cut = run_cut(Path::new(&program), &model, &work, planes, true, &cancel, &mut |_| {}).unwrap();
        assert_eq!(cut.parts.len(), 4, "{:?}", cut.parts);
        let files: std::collections::BTreeSet<_> = cut.parts.iter().map(|p| p.file.clone()).collect();
        assert_eq!(files.len(), 2, "one file per side: {files:?}");
        println!("engine parts: {:?}", cut.parts.iter().map(|p| (&p.file, p.object_id, &p.sides)).collect::<Vec<_>>());
        // Every part but the second one of the first file.
        let first = &cut.parts[0].file;
        let dropped = cut.parts.iter().filter(|p| &p.file == first).nth(1).unwrap();
        let ticked: Vec<&CutPartInfo> = cut.parts.iter().filter(|p| !std::ptr::eq(*p, dropped)).collect();
        let folder = dir.0.join("saved");
        std::fs::create_dir_all(&folder).unwrap();
        let written = write_ticked(&work, &cut.parts, &ticked, &folder, "Paar", PartFormat::ThreeMf).unwrap();
        assert_eq!(written.len(), 2);
        let counts: Vec<usize> = written.iter().map(|path| object_names(path).len()).collect();
        println!("objects per saved file: {counts:?}");
        assert_eq!(counts, [1, 2]);
        // The lists for putting the parts together again name the saved parts only.
        let doc = splitter_3mf::Document::read(&std::fs::read(&written[0]).unwrap()).unwrap();
        let origins = splitter_3mf::origin::collection(&doc);
        let info: serde_json::Value =
            serde_json::from_slice(doc.package.get(splitter_3mf::split::SPLIT_INFO).unwrap()).unwrap();
        let listed: Vec<u64> = info["parts"].as_array().unwrap().iter().filter_map(|p| p["object_id"].as_u64()).collect();
        println!("origin records {}, split info objects {listed:?}", origins.len());
        assert_eq!(origins.len(), 1, "{origins:?}");
        assert_eq!(listed.len(), 1, "{info}");
        assert!(!listed.contains(&u64::from(dropped.object_id.unwrap())));
        let stl = write_ticked(&work, &cut.parts, &ticked, &folder, "PaarStl", PartFormat::Stl).unwrap();
        let triangles: Vec<u64> = stl
            .iter()
            .map(|path| {
                katalog_core::read::load_render_meshes(path).unwrap().iter().map(|m| m.indices.len() as u64).sum()
            })
            .collect();
        let kept = |file: &str| ticked.iter().filter(|p| p.file == file).map(|p| p.triangles).sum::<u64>();
        let expected: Vec<u64> = files.iter().map(|f| kept(f)).collect();
        println!("stl triangles {triangles:?}, ticked parts {expected:?}");
        assert_eq!(triangles, expected);
    }
}

#[test]
fn an_engine_killed_while_working_reports_too_little_memory() {
    let killed = split_error(
        None,
        ClientError::Crashed {
            exit_code: None,
            signal: Some(9),
        },
    );
    assert_eq!(killed.message, "splitterOutOfMemory");
    // An ordinary exit stays the old "does not respond" error with its short code.
    let exited = split_error(
        None,
        ClientError::Crashed {
            exit_code: Some(101),
            signal: None,
        },
    );
    assert_eq!(exited.message, "addonEngineFailed");
    assert_eq!(exited.params, vec!["crashed".to_string()]);
}

#[test]
fn only_a_layer_volume_mismatch_suggests_closed_cavities() {
    for (layer, reason, key) in [
        (true, "volume_mismatch", "splitterErrLayerCavities"),
        (false, "volume_mismatch", "splitterErrColorPartition"),
        (true, "open_parts", "splitterErrColorPartition"),
    ] {
        let engine = splitter_protocol::EngineError::new(splitter_protocol::ErrorKind::GeometryFailed)
            .detail("invalid_color_partition")
            .param("reason", reason);
        let error = split_request_error(None, ClientError::Engine(engine), layer);
        assert_eq!(error.message, "splitterFailed");
        assert_eq!(error.params, [key]);
    }
}

#[test]
fn a_negative_volume_that_cannot_be_taken_away_names_its_reason() {
    let error = split_error(
        None,
        ClientError::Engine(
            splitter_protocol::EngineError::new(splitter_protocol::ErrorKind::GeometryFailed)
                .detail("negative_volume_failed"),
        ),
    );
    assert_eq!(error.message, "splitterFailed");
    assert_eq!(error.params, vec!["splitterErrNegativeVolume".to_string()]);
}

#[test]
fn a_cut_region_the_engine_cannot_serve_has_its_own_text() {
    let error = split_error(
        None,
        ClientError::Engine(
            splitter_protocol::EngineError::new(splitter_protocol::ErrorKind::Unsupported)
                .detail("cut_region"),
        ),
    );
    assert_eq!(error.message, "splitterFailed");
    assert_eq!(
        error.params,
        vec!["splitterErrRegionUnsupported".to_string()]
    );
}

#[test]
fn nothing_to_cut_names_the_sections_an_enclosed_region_left_uncut() {
    let error = split_error(
        None,
        ClientError::Engine(
            splitter_protocol::EngineError::new(splitter_protocol::ErrorKind::NothingToCut)
                .param("skipped", 3),
        ),
    );
    assert_eq!(
        error.params,
        vec!["splitterErrNoEnclosedSection".to_string(), "3".to_string()]
    );
}

#[test]
fn older_engine_keeps_its_nothing_to_cut_message_with_a_skipped_count() {
    let legacy = serde_json::from_value(serde_json::json!({
        "code": "nothing_to_cut", "messageKey": "splitterErrNothingToCut",
        "params": {"skipped": "3"}
    }))
    .unwrap();
    let error = split_error(None, ClientError::Engine(legacy));
    assert_eq!(
        error.params,
        vec!["splitterErrNothingToCut".to_string(), "3".to_string()]
    );
}

#[test]
fn labelled_parts_carry_their_label_in_the_file_name() {
    let dir = TempDir::new("labels");
    let labels = vec!["Farbe 1 (Weiß)".to_string(), "Farbe 3 (Rot)".to_string()];
    assert_eq!(
        part_names(&dir.0, "Dorf-geteilt", 2, "3mf", &labels).unwrap(),
        [
            "Dorf-geteilt – Farbe 1 (Weiß).3mf",
            "Dorf-geteilt – Farbe 3 (Rot).3mf"
        ]
    );
    // A taken name moves the whole set to the next series, as with numbered parts.
    std::fs::write(dir.0.join("Dorf-geteilt – Farbe 3 (Rot).3mf"), b"x").unwrap();
    let plan = save_names(&dir.0, "Dorf-geteilt", 2, "3mf", &labels);
    assert_eq!(plan.taken, ["Dorf-geteilt – Farbe 3 (Rot).3mf"]);
    assert_eq!(plan.suggestion.as_deref(), Some("Dorf-geteilt-2"));
    assert_eq!(
        part_names(&dir.0, "Dorf-geteilt", 2, "3mf", &labels).unwrap()[0],
        "Dorf-geteilt-2 – Farbe 1 (Weiß).3mf"
    );
    // Twice the same label stays two files; signs no file name may hold are left out.
    let same = vec!["Farbe 2".to_string(), "Farbe 2".to_string(), "a/b:c".to_string()];
    let names = part_names(&dir.0, "M", 3, "stl", &same).unwrap();
    assert_eq!(names[0], "M – Farbe 2.stl");
    assert_eq!(names[1], "M – Farbe 2 2.stl");
    assert!(!names[2].contains('/') && !names[2].contains(':') && names[2].starts_with("M – "));
    // Labels that do not fit the files (wrong number, empty) fall back to the numbers.
    assert_eq!(
        part_names(&dir.0, "M", 2, "stl", &same).unwrap(),
        ["M_Teil01.stl", "M_Teil02.stl"]
    );
    assert_eq!(
        part_names(&dir.0, "M", 2, "stl", &["x".to_string(), " ".to_string()]).unwrap(),
        ["M_Teil01.stl", "M_Teil02.stl"]
    );
    // One file needs no label; parts that share a file share the label of the first.
    assert_eq!(part_names(&dir.0, "M", 1, "stl", &labels[..1]).unwrap(), ["M.stl"]);
    let parts = [part("a.3mf"), part("a.3mf"), part("b.3mf")];
    let three = vec!["A".to_string(), "A2".to_string(), "B".to_string()];
    assert_eq!(labels_per_file(&parts, &three), ["A", "B"]);
    assert!(labels_per_file(&parts, &labels).is_empty());
}

/// The VM test of 0.21.0-1: every part carried the name of the original, so the parts could not be told
/// apart in the slicer's object list. Each written 3MF now names its object like the file.
#[test]
fn written_3mf_parts_name_their_objects_like_their_files() {
    let dir = TempDir::new("object-names");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    let stl = dir.0.join("cube.stl");
    cube_stl(&stl);
    for file in ["part-01.3mf", "part-02.3mf"] {
        threemf_out::write_part_3mf(&stl, &session.join("out").join(file), "05-grosser-quader")
            .unwrap();
    }
    let with_object = |file: &str| CutPartInfo {
        object_id: Some(1),
        ..part(file)
    };
    let (first, second) = (with_object("part-01.3mf"), with_object("part-02.3mf"));
    let folder = dir.0.join("saved");
    std::fs::create_dir_all(&folder).unwrap();
    let written = write_any(
        &session,
        &[&first, &second],
        &folder,
        "Quader",
        PartFormat::ThreeMf,
    )
    .unwrap();
    let names: Vec<(String, Option<String>)> = written
        .iter()
        .map(|path| {
            let doc = splitter_3mf::Document::read(&std::fs::read(path).unwrap()).unwrap();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                doc.build_objects().unwrap()[0].name.clone(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            (
                "Quader_Teil01.3mf".to_string(),
                Some("Quader_Teil01".to_string())
            ),
            (
                "Quader_Teil02.3mf".to_string(),
                Some("Quader_Teil02".to_string())
            ),
        ]
    );
}

/// VM tests of 0.21.0-2 (Windows, macOS): after "fit to printer" the engine reports no object ids, and the
/// objects kept the name of the original. Without ids every object of the file is named after the file.
#[test]
fn parts_without_an_object_id_name_all_objects_of_their_file() {
    let dir = TempDir::new("object-names-none");
    let session = dir.0.join("session");
    std::fs::create_dir_all(session.join("out")).unwrap();
    let stl = dir.0.join("cube.stl");
    cube_stl(&stl);
    threemf_out::write_part_3mf(&stl, &session.join("out/part-01.3mf"), "Original").unwrap();
    threemf_out::write_part_3mf(&stl, &session.join("out/part-02.3mf"), "Original").unwrap();
    let folder = dir.0.join("saved");
    std::fs::create_dir_all(&folder).unwrap();
    let written = write_any(
        &session,
        &[&part("part-01.3mf"), &part("part-02.3mf")],
        &folder,
        "Quader",
        PartFormat::ThreeMf,
    )
    .unwrap();
    let names: Vec<Option<String>> = written
        .iter()
        .map(|path| {
            let doc = splitter_3mf::Document::read(&std::fs::read(path).unwrap()).unwrap();
            doc.build_objects().unwrap()[0].name.clone()
        })
        .collect();
    assert_eq!(
        names,
        [Some("Quader_Teil01".to_string()), Some("Quader_Teil02".to_string())]
    );
}

fn folder_of(conn: &Connection, file: i64) -> Option<i64> {
    conn.query_row("SELECT folder_id FROM files WHERE id = ?1", [file], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn saved_parts_import_job_is_labelled_splitter_not_drag_and_drop() {
    use super::super::import_jobs::places_into_target;
    assert_eq!(super::SAVED_PARTS_SOURCE, ImportSource::Splitter);
    assert_ne!(super::SAVED_PARTS_SOURCE, ImportSource::Dropped);
    // Placement stays that of a drop (issue 190 relies on it).
    for target in [None, Some("1")] {
        assert_eq!(
            places_into_target(super::SAVED_PARTS_SOURCE, target),
            places_into_target(ImportSource::Dropped, target)
        );
    }
}

#[test]
fn saved_parts_get_the_catalog_folder_of_the_save_target() {
    // Issue 190: the import of the written parts is a drop without target folder, which
    // leaves folder_id empty ("Ohne Ordner" in the list, wrong folder counts).
    assert!(!super::super::import_jobs::places_into_target(
        ImportSource::Dropped,
        None
    ));
    let conn = db::connect_in_memory().unwrap();
    let root = Path::new("/tmp/kat190");
    let vases = root.join("Vasen");
    let vases_id = db::ensure_folder_path(&conn, root, &vases).unwrap();
    let original =
        db::test_insert_minimal_file(&conn, "/tmp/kat190/Vasen/vase.3mf", Some(vases_id)).unwrap();
    let new_part = |n: &str| {
        db::test_insert_minimal_file(&conn, &format!("/tmp/kat190/Vasen/{n}"), None).unwrap()
    };
    let (a, b) = (new_part("vase_Teil01.3mf"), new_part("vase_Teil02.3mf"));
    let ids = [a.to_string(), b.to_string()];
    assert_eq!(folder_of(&conn, a), None);
    // Saved next to the original, into the folder that is already cataloged.
    assert_eq!(
        place_in_catalog_folder(&conn, &vases, &ids).unwrap(),
        Some(vases_id)
    );
    assert_eq!((folder_of(&conn, a), folder_of(&conn, b)), (Some(vases_id), Some(vases_id)));
    // The bundle link is unaffected and original and parts share the folder.
    let bundle = link_parts(&conn, original, "vase", &ids).unwrap();
    let members = katalog_core::read::list_bundles(&conn)
        .unwrap()
        .into_iter()
        .find(|x| x.id == bundle)
        .unwrap()
        .members
        .len();
    assert_eq!(members, 3);
    assert_eq!(folder_of(&conn, original), Some(vases_id));

    // Into a new sub folder of a cataloged folder: the chain is created like the disk scan does.
    let c = new_part("neu_Teil01.3mf");
    let deeper = vases.join("Neu").join("Teile");
    let deep_id = place_in_catalog_folder(&conn, &deeper, &[c.to_string()])
        .unwrap()
        .expect("inside the catalog");
    assert_eq!(folder_of(&conn, c), Some(deep_id));
    assert_ne!(deep_id, vases_id);
    let parent: Option<i64> = conn
        .query_row(
            "SELECT p.path FROM folders f JOIN folders p ON p.id = f.parent_id WHERE f.id = ?1",
            [deep_id],
            |r| Ok(Some(r.get::<_, String>(0)?).map(|_| deep_id)),
        )
        .unwrap();
    assert!(parent.is_some());

    // Outside every catalog folder: nothing changes, as before.
    let d = db::test_insert_minimal_file(&conn, "/tmp/elsewhere190/x.3mf", None).unwrap();
    assert_eq!(
        place_in_catalog_folder(&conn, Path::new("/tmp/elsewhere190"), &[d.to_string()]).unwrap(),
        None
    );
    assert_eq!(folder_of(&conn, d), None);
}

#[test]
fn imported_models_of_a_catalog_save_carry_their_folder() {
    // Issue 190: the window merges the answer's models into its list unchanged; their folder
    // must be the one the database has after the placement, not the empty one of the import.
    let conn = db::connect_in_memory().unwrap();
    let root = Path::new("/tmp/kat190b");
    let vases = root.join("Vasen");
    let vases_id = db::ensure_folder_path(&conn, root, &vases).unwrap();
    let ids: Vec<i64> = ["a", "b", "c"]
        .iter()
        .map(|n| {
            db::test_insert_minimal_file(&conn, &format!("/tmp/kat190b/Vasen/{n}.3mf"), None)
                .unwrap()
        })
        .collect();
    let strings: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
    let mut models = katalog_core::read::list_files_by_ids(&conn, strings.clone()).unwrap();
    assert!(models.iter().all(|m| m.folder_id.is_empty()));
    place_in_catalog_folder(&conn, &vases, &strings).unwrap();
    sync_imported_folders(&conn, &mut models).unwrap();
    assert_eq!(models.len(), 3);
    assert!(models.iter().all(|m| m.folder_id == vases_id.to_string()));
}

#[test]
fn splitter_refuses_an_approved_empty_catalog_with_active_models() {
    let dir = TempDir::new("unmounted");
    let root = dir.0.join("catalog");
    std::fs::create_dir(&root).unwrap();
    let conn = db::connect_in_memory().unwrap();
    db::insert_folder_with_parent(&conn, "catalog", None, &root.to_string_lossy()).unwrap();
    let old = root.join("old.stl");
    db::test_insert_minimal_file(&conn, &old.to_string_lossy(), None).unwrap();
    let approved = super::super::archives::ApprovedTargets::default();
    let source = dir.0.join("source.3mf");
    let save = || save_folder(&conn, &approved, &source, Some(&root.to_string_lossy()));
    let error = save().unwrap_err();
    assert_eq!(error.message, "catalogRootNotMounted");
    assert_eq!(error.params, [root.to_string_lossy()]);
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    cube_stl(&old);
    assert_eq!(save().unwrap(), root);
}
