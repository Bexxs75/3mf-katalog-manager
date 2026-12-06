//! Issue #99 (forum #132): a catalog folder (root) that was deleted by hand or is not
//! connected must not stop the sync of the other roots, and the user must get a way out.
use super::*;

const OBJ: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
const OBJ_B: &str = "v 0 0 0\nv 2 0 0\nv 0 2 0\nf 1 2 3\n";
const OBJ_C: &str = "v 0 0 0\nv 3 0 0\nv 0 3 0\nf 1 2 3\n";
const OBJ_NEW: &str = "v 0 0 0\nv 4 0 0\nv 0 4 0\nf 1 2 3\n";

fn read(path: &Path) -> Result<db::models::NewFile, String> {
    let mut file = crate::import::files::read_model_file(path, None)?;
    file.content_hash =
        Some(crate::import::files::compute_content_hash(path).map_err(|e| e.message)?);
    Ok(file)
}

fn scan_std(conn: &Connection) -> DiskScan {
    let fs = &StdDiskScanFs;
    scan(fs, conn, &mut |dir| read_directory(fs, dir), false, &|p| {
        hash_for_match(fs, &StdDiskSyncEffects, p)
    })
    .unwrap()
}

fn apply_std(conn: &mut Connection, selection: DiskSelection) -> SyncResult<DiskApplied> {
    apply(
        &StdDiskScanFs,
        &StdDiskSyncEffects,
        conn,
        selection,
        read,
        false,
    )
}

/// Registers `roots` as catalog folders and takes over every file below them.
fn catalog(roots: &[&Path]) -> Connection {
    let mut conn = db::connect_in_memory().unwrap();
    for root in roots {
        db::ensure_folder_path(&conn, root, root).unwrap();
    }
    let plan = scan_std(&conn);
    assert!(plan.unreachable_roots.is_empty());
    let new_paths = plan
        .new_folders
        .iter()
        .chain(&plan.new_files)
        .map(|e| e.path.clone())
        .collect();
    apply_std(
        &mut conn,
        DiskSelection {
            new_paths,
            ..Default::default()
        },
    )
    .unwrap();
    conn
}

fn active_paths(conn: &Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare("SELECT path FROM files WHERE deleted_at IS NULL ORDER BY path")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn trashed_paths(conn: &Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare("SELECT path FROM files WHERE deleted_at IS NOT NULL ORDER BY path")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn folder_paths(conn: &Connection) -> Vec<String> {
    let mut paths: Vec<String> = db::list_folders(conn)
        .unwrap()
        .into_iter()
        .map(|f| f.path)
        .collect();
    paths.sort();
    paths
}

fn s(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

struct Two {
    dir: PathBuf,
    a: PathBuf,
    b: PathBuf,
    conn: Connection,
}
impl Drop for Two {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
/// Root `a` with one model, root `b` (below `b_parent`) with a model in a subfolder.
fn two_roots(b_parent: &str) -> Two {
    let dir = crate::unique_test_dir("core_disk_sync_roots")
        .canonicalize()
        .unwrap();
    let a = dir.join("a");
    let b = dir.join(b_parent).join("b");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(b.join("sub")).unwrap();
    std::fs::write(a.join("a.obj"), OBJ).unwrap();
    std::fs::write(b.join("b.obj"), OBJ_B).unwrap();
    std::fs::write(b.join("sub").join("c.obj"), OBJ_C).unwrap();
    let conn = catalog(&[&a, &b]);
    assert_eq!(active_paths(&conn).len(), 3);
    Two { dir, a, b, conn }
}

/// (i) One of two roots deleted by hand, its parent folder still there: the other root is
/// synced as usual and the deleted one is reported as removable.
#[test]
fn a_deleted_root_does_not_stop_the_sync_of_the_other_root() {
    let mut t = two_roots("");
    std::fs::remove_dir_all(&t.b).unwrap();
    std::fs::write(t.a.join("neu.obj"), OBJ_NEW).unwrap();
    let plan = scan_std(&t.conn);
    assert_eq!(
        plan.unreachable_roots,
        vec![s(&t.b)],
        "the deleted root is named"
    );
    assert_eq!(
        plan.new_files
            .iter()
            .map(|e| e.path.clone())
            .collect::<Vec<_>>(),
        vec![s(&t.a.join("neu.obj"))],
        "the other root is still compared"
    );
    assert!(
        plan.missing_files.is_empty() && plan.missing_folders.is_empty(),
        "nothing of the deleted root is listed as missing: {plan:?}"
    );
    let applied = apply_std(
        &mut t.conn,
        DiskSelection {
            new_paths: vec![s(&t.a.join("neu.obj"))],
            ..Default::default()
        },
    )
    .expect("a deleted root must not stop the apply step");
    assert_eq!(applied.file_ids.len(), 1);
    assert_eq!(
        applied.skipped_roots,
        vec![s(&t.b)],
        "the result names the skipped root"
    );
    assert_eq!(
        active_paths(&t.conn).len(),
        4,
        "skipping keeps the rows of the deleted root"
    );
}

/// (i) The deleted root is offered for removal without extra confirmation, and removing it
/// takes only its own catalog rows (models to the trash, folder rows gone), never root `a`.
#[test]
fn a_deleted_root_with_existing_parent_is_removable_and_removal_takes_only_its_rows() {
    let mut t = two_roots("");
    std::fs::remove_dir_all(&t.b).unwrap();
    let plan = scan_std(&t.conn);
    let root = &plan.unavailable_roots[0];
    assert_eq!(
        (root.path.as_str(), root.kind, root.model_count),
        (s(&t.b).as_str(), UnavailableKind::Deleted, 2)
    );
    let applied = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(applied.removed_roots, vec![s(&t.b)]);
    assert!(applied.skipped_roots.is_empty());
    assert_eq!(applied.removed_count, 2);
    assert_eq!(active_paths(&t.conn), vec![s(&t.a.join("a.obj"))]);
    assert_eq!(
        trashed_paths(&t.conn),
        vec![s(&t.b.join("b.obj")), s(&t.b.join("sub").join("c.obj"))],
        "removed models stay restorable"
    );
    assert_eq!(
        folder_paths(&t.conn),
        vec![s(&t.a)],
        "the folder rows of the removed root are gone, root a stays"
    );
    assert!(t.a.join("a.obj").is_file(), "no file on disk is touched");
    let after = scan_std(&t.conn);
    assert!(after.unreachable_roots.is_empty() && after.unavailable_roots.is_empty());
}

/// (ii) The root and its parent are gone (unplugged drive, network share): skipped, never
/// removed by a plain request; removal needs the confirmed model count.
#[test]
fn an_unreachable_root_without_parent_is_skipped_and_needs_confirmation_to_be_removed() {
    let mut t = two_roots("laufwerk");
    std::fs::remove_dir_all(t.dir.join("laufwerk")).unwrap();
    let plan = scan_std(&t.conn);
    let root = &plan.unavailable_roots[0];
    assert_eq!(
        (root.kind, root.model_count),
        (UnavailableKind::Unreachable, 2)
    );
    // Plain removal (what a removable root would send) is refused, nothing changes.
    let plain = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    );
    assert_eq!(plain.err().map(|e| e.code), Some("diskSyncStale"));
    let wrong = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: Some(1),
            }],
            ..Default::default()
        },
    );
    assert_eq!(wrong.err().map(|e| e.code), Some("diskSyncStale"));
    // Missing rows of a skipped root are never removed, even with "remove missing" on.
    let applied = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_missing: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        (applied.removed_count, applied.skipped_roots.clone()),
        (0, vec![s(&t.b)])
    );
    assert_eq!(active_paths(&t.conn).len(), 3, "nothing was removed");
    // With the explicit confirmation naming the model count it is removed.
    let applied = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: Some(2),
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        (applied.removed_count, applied.removed_roots.clone()),
        (2, vec![s(&t.b)])
    );
    assert_eq!(active_paths(&t.conn), vec![s(&t.a.join("a.obj"))]);
}

/// (iii) Every skipped root is named in the scan and in the result, also when nothing else changed.
#[test]
fn skipped_roots_are_named_in_scan_and_result() {
    let mut t = two_roots("");
    std::fs::remove_dir_all(&t.b).unwrap();
    let plan = scan_std(&t.conn);
    assert_eq!(
        plan.unavailable_roots
            .iter()
            .map(|r| r.path.clone())
            .collect::<Vec<_>>(),
        vec![s(&t.b)]
    );
    let applied = apply_std(&mut t.conn, DiskSelection::default()).unwrap();
    assert_eq!(applied.skipped_roots, vec![s(&t.b)]);
    assert!(applied.removed_roots.is_empty());
}

/// (iv) The guard stays: a root that is empty although the catalog holds models there
/// (unmounted volume) is not compared, never offered as plain removal, and its models
/// are not listed as missing.
#[test]
fn an_empty_root_is_still_not_trusted() {
    let mut t = two_roots("");
    std::fs::remove_dir_all(&t.b).unwrap();
    std::fs::create_dir(&t.b).unwrap();
    std::fs::write(t.a.join("neu.obj"), OBJ_NEW).unwrap();
    let plan = scan_std(&t.conn);
    assert_eq!(
        plan.unavailable_roots
            .iter()
            .map(|r| (r.path.clone(), r.kind))
            .collect::<Vec<_>>(),
        vec![(s(&t.b), UnavailableKind::Empty)]
    );
    assert!(plan.missing_files.is_empty() && plan.missing_folders.is_empty());
    assert_eq!(plan.new_files.len(), 1, "the other root is compared");
    let plain = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    );
    assert_eq!(plain.err().map(|e| e.code), Some("diskSyncStale"));
    assert_eq!(active_paths(&t.conn).len(), 3);
}

/// A root that comes back between scan and apply is not removed.
#[test]
fn a_root_that_is_back_is_not_removed() {
    let mut t = two_roots("");
    let backup = t.dir.join("b-weg");
    std::fs::rename(&t.b, &backup).unwrap();
    let plan = scan_std(&t.conn);
    assert_eq!(plan.unavailable_roots.len(), 1);
    std::fs::rename(&backup, &t.b).unwrap();
    let result = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    );
    assert_eq!(result.err().map(|e| e.code), Some("diskSyncStale"));
    assert_eq!(active_paths(&t.conn).len(), 3);
}

/// Loose models (no folder row) whose directory was deleted are offered the same way.
#[test]
fn loose_models_in_a_deleted_directory_are_removable() {
    let dir = crate::unique_test_dir("core_disk_sync_loose")
        .canonicalize()
        .unwrap();
    let loose = dir.join("lose");
    std::fs::create_dir_all(&loose).unwrap();
    std::fs::write(loose.join("x.obj"), OBJ).unwrap();
    std::fs::write(dir.join("notiz.txt"), "bleibt").unwrap();
    let mut conn = db::connect_in_memory().unwrap();
    let mut file = read(&loose.join("x.obj")).unwrap();
    file.path = s(&loose.join("x.obj"));
    db::insert_file(&mut conn, &file).unwrap();
    std::fs::remove_dir_all(&loose).unwrap();
    let plan = scan_std(&conn);
    assert_eq!(
        plan.unavailable_roots
            .iter()
            .map(|r| (r.path.clone(), r.kind, r.model_count))
            .collect::<Vec<_>>(),
        vec![(s(&loose), UnavailableKind::Deleted, 1)]
    );
    let applied = apply_std(
        &mut conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&loose),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(applied.removed_count, 1);
    assert!(active_paths(&conn).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// An empty parent looks like an unmounted mount point: no proof that the root was deleted.
#[test]
fn a_root_whose_parent_is_empty_counts_as_unreachable() {
    let mut t = two_roots("mnt");
    std::fs::remove_dir_all(&t.b).unwrap();
    let plan = scan_std(&t.conn);
    assert_eq!(plan.unavailable_roots[0].kind, UnavailableKind::Unreachable);
    let plain = apply_std(
        &mut t.conn,
        DiskSelection {
            remove_roots: vec![RootRemoval {
                path: s(&t.b),
                confirmed_models: None,
            }],
            ..Default::default()
        },
    );
    assert_eq!(plain.err().map(|e| e.code), Some("diskSyncStale"));
}

#[test]
fn removable_media_locations_never_count_as_proof_of_deletion() {
    for path in [
        "/media/anna/USB/modelle",
        "/run/media/anna/USB",
        "/Volumes/USB",
        "/media/USB",
    ] {
        assert!(on_removable_media(Path::new(path)), "{path}");
    }
    for path in [
        "/home/anna/modelle",
        "/srv/data/modelle",
        "/mediathek/modelle",
        "/media",
    ] {
        assert!(!on_removable_media(Path::new(path)), "{path}");
    }
}
