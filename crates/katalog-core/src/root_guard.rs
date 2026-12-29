//! An empty mount point can still be a writable local directory.
use crate::{
    db,
    disk_sync::DiskRoot,
    error_code::ErrorCode,
    import::{ImportError, ImportResult},
};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Refuse a write below an empty catalog root that still has active models.
pub fn unmounted_root_of(
    conn: &Connection,
    roots: &[PathBuf],
    target: &Path,
) -> Result<(), PathBuf> {
    // A new output file or a folder being restored may not exist yet.
    let resolved = target.ancestors().find_map(|ancestor| {
        let base = ancestor.canonicalize().ok()?;
        Some(base.join(target.strip_prefix(ancestor).ok()?))
    });
    let roots = roots.iter().map(|stored| DiskRoot {
        stored: stored.clone(),
        canonical: stored.canonicalize().unwrap_or_else(|_| stored.clone()),
    });
    check(
        roots,
        resolved.as_deref().unwrap_or(target),
        |path| Ok(std::fs::read_dir(path)?.next().is_none()),
        |root| has_active_models(conn, root),
    )
}

// Only load active paths for a genuinely empty destination. If the catalog
// cannot be read, do not assume that this is a fresh catalog.
fn has_active_models(conn: &Connection, root: &DiskRoot) -> bool {
    match db::list_issue_rows(conn) {
        Ok(rows) => rows
            .iter()
            .any(|row| root.resolve(Path::new(&row.path)).is_some()),
        Err(error) => {
            log::error!("Cannot check catalog root: {error}");
            true
        }
    }
}

/// `path` of the active model `id` is not on disk. `Ok` when the file is simply gone (also with
/// its subfolder); an error when its catalog root is unreachable or looks unmounted, because
/// then nothing is known about the file. A model outside every root is judged by its folder.
pub fn check_missing_file(conn: &Connection, id: i64, path: &Path) -> ImportResult<()> {
    let mut roots: Vec<PathBuf> = db::list_folders(conn)?
        .into_iter()
        .filter(|f| f.parent_id.is_none())
        .map(|f| PathBuf::from(f.path))
        .filter(|root| path.starts_with(root))
        .collect();
    if roots.is_empty() {
        roots.extend(path.parent().map(Path::to_path_buf));
    }
    for root in roots.iter().filter(|r| !r.as_os_str().is_empty()) {
        // The folder is named so the confirmed removal of its entries can say which one it is.
        let offline = || ImportError::coded_with(ErrorCode::StorageOffline, [root.display()]);
        if !std::fs::metadata(root).is_ok_and(|m| m.is_dir()) {
            return Err(offline());
        }
        let empty = std::fs::read_dir(root)
            .map_err(|_| offline())?
            .next()
            .is_none();
        // An emptied folder and an unused mount point look the same. Other models that should be
        // there speak for the mount point; the disk sync offers the confirmed way out.
        if empty
            && !is_mount_point(root)
            && db::list_issue_rows(conn)?
                .iter()
                .any(|row| row.id != id && Path::new(&row.path).starts_with(root))
        {
            return Err(ImportError::coded_with(
                ErrorCode::CatalogRootNotMounted,
                [root.display()],
            ));
        }
    }
    Ok(())
}

/// Something is mounted here right now, so an empty listing is the truth.
fn is_mount_point(dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
        dir.parent().is_some_and(|parent| dev(dir) != dev(parent))
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        false
    }
}

fn check(
    roots: impl IntoIterator<Item = DiskRoot>,
    target: &Path,
    empty: impl Fn(&Path) -> std::io::Result<bool>,
    active: impl Fn(&DiskRoot) -> bool,
) -> Result<(), PathBuf> {
    for root in roots {
        if root.resolve(target).is_some()
            && matches!(empty(&root.canonical), Ok(true))
            && active(&root)
        {
            return Err(root.stored);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<DiskRoot> {
        ["first", "second"]
            .map(|name| DiskRoot {
                stored: name.into(),
                canonical: name.into(),
            })
            .into()
    }

    #[test]
    fn only_active_rows_below_the_empty_root_block_writes() {
        let conn = db::connect_in_memory().unwrap();
        let guard = || {
            check(
                roots(),
                Path::new("first/new"),
                |_| Ok(true),
                |root| has_active_models(&conn, root),
            )
        };
        assert_eq!(guard(), Ok(()));
        db::test_insert_minimal_file(&conn, "second/model.stl", None).unwrap();
        assert_eq!(guard(), Ok(()));
        let id = db::test_insert_minimal_file(&conn, "first/sub/model.stl", None).unwrap();
        assert_eq!(guard(), Err("first".into()));
        conn.execute(
            "UPDATE files SET deleted_at = '2026-01-01' WHERE id = ?1",
            [id],
        )
        .unwrap();
        assert_eq!(guard(), Ok(()));
        conn.execute("DELETE FROM files WHERE id = ?1", [id])
            .unwrap();
        assert_eq!(guard(), Ok(()));
    }

    #[test]
    fn unrelated_nonempty_and_unreadable_roots_are_ignored() {
        let first = Path::new("first");
        assert_eq!(check(roots(), first, |p| Ok(p != first), |_| true), Ok(()));
        assert_eq!(
            check(roots(), Path::new("outside"), |_| Ok(true), |_| true),
            Ok(())
        );
        assert_eq!(
            check(
                roots(),
                first,
                |_| Err(std::io::ErrorKind::PermissionDenied.into()),
                |_| true
            ),
            Ok(())
        );
        assert_eq!(
            check(roots(), first, |_| Ok(true), |_| true),
            Err(first.into())
        );
    }
}
