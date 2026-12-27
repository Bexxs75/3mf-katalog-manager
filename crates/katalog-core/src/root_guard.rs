//! An empty mount point can still be a writable local directory.
use crate::{db, disk_sync::DiskRoot};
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
