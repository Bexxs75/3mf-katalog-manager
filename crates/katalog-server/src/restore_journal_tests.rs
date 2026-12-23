//! Recovery must never cost a catalog, whatever KATALOG_DB names at the next start.
use super::*;
use katalog_core::db;
use std::path::PathBuf;

const ID: &str = "0123456789abcdef0123456789abcdef";

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.target")
            .join(format!(
                "restore-journal-{}",
                crate::upload_store::random_id().unwrap()
            ));
        std::fs::create_dir_all(dir.join("backups")).unwrap();
        Self(dir.canonicalize().unwrap())
    }
    fn config(&self, db: &str) -> Config {
        Config::from_lookup(|key| match key {
            "KATALOG_DB" => Some(self.0.join(db).to_string_lossy().into_owned()),
            "KATALOG_AUTH_FILE" => Some(self.0.join("web-auth.json").to_string_lossy().into()),
            "KATALOG_ROOTS" => Some(self.0.to_string_lossy().into_owned()),
            _ => None,
        })
        .unwrap()
    }
    /// A catalog that can be told from the others by its number of models.
    fn catalog(&self, name: &str, models: usize) {
        let conn = db::connect(&self.0.join(name)).unwrap();
        for i in 0..models {
            db::test_insert_minimal_file(&conn, &format!("/models/{i}.stl"), None).unwrap();
        }
    }
    fn models(&self, name: &str) -> i64 {
        rusqlite::Connection::open_with_flags(
            self.0.join(name),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap()
        .query_row("SELECT count(*) FROM files", [], |r| r.get(0))
        .unwrap()
    }
    /// `db` is left out as in journals of earlier versions.
    fn journal(&self, phase: &str, db: Option<&str>) {
        let mut record = serde_json::json!({"id": ID, "phase": phase});
        if let Some(db) = db {
            record["db"] = db.into();
        }
        let auth = Directory::open(&self.0).unwrap();
        atomic(&auth, NAME, &serde_json::to_vec(&record).unwrap()).unwrap();
    }
    fn content(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, all: &mut Vec<(PathBuf, Vec<u8>)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    all.push((path.clone(), Vec::new()));
                    walk(&path, all);
                } else {
                    all.push((path.clone(), std::fs::read(&path).unwrap()));
                }
            }
        }
        let mut all = Vec::new();
        walk(&self.0, &mut all);
        all.sort();
        all
    }
    fn refused(&self, db: &str) -> String {
        let before = self.content();
        let error = recover(&self.config(db)).expect_err("must not be recovered");
        assert!(self.content() == before, "{db}: files changed");
        error.to_string()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn bak() -> String {
    format!(".bak-{ID}")
}

#[test]
fn a_journal_without_a_name_never_replaces_the_catalog_that_is_there() {
    for phase in ["Prepared", "OldMoved"] {
        let f = Folder::new();
        f.catalog(&bak(), 1);
        f.catalog("other.db", 3);
        f.journal(phase, None);
        assert!(f.refused("other.db").contains(&bak()), "{phase}");
        assert_eq!(f.models("other.db"), 3);
    }
}

#[test]
fn a_journal_without_a_name_is_finished_where_nothing_can_be_lost() {
    // Between the two renames the name is free.
    for phase in ["Prepared", "OldMoved"] {
        let f = Folder::new();
        f.catalog(&bak(), 1);
        f.journal(phase, None);
        recover(&f.config("catalog.db")).unwrap();
        assert_eq!(f.models("catalog.db"), 1);
        assert!(!f.0.join(NAME).exists());
    }
    // Before the first rename nothing has happened yet.
    let f = Folder::new();
    f.catalog("catalog.db", 1);
    f.catalog(&format!(".restore-new-{ID}"), 2);
    f.journal("Prepared", None);
    recover(&f.config("catalog.db")).unwrap();
    assert_eq!(f.models("catalog.db"), 1);
    assert!(!f.0.join(NAME).exists());
}

#[test]
fn a_journal_of_another_catalog_stops_the_start_in_every_phase() {
    for phase in ["Prepared", "OldMoved", "Installed"] {
        for present in [true, false] {
            let f = Folder::new();
            f.catalog(&bak(), 1);
            if present {
                f.catalog("other.db", 3);
            }
            std::fs::write(f.0.join("web-fsops.json"), b"open work").unwrap();
            f.journal(phase, Some("catalog.db"));
            assert!(f.refused("other.db").contains("catalog.db"), "{phase}");
        }
    }
}

#[test]
fn a_journal_does_not_belong_to_a_folder_without_its_files() {
    for name in [None, Some("catalog.db")] {
        for phase in ["Prepared", "OldMoved", "Installed"] {
            let f = Folder::new();
            f.catalog(&bak(), 1);
            std::fs::create_dir(f.0.join("elsewhere")).unwrap();
            f.catalog("elsewhere/catalog.db", 3);
            std::fs::write(f.0.join("web-fsops.json"), b"open work").unwrap();
            f.journal(phase, name);
            f.refused("elsewhere/catalog.db");
        }
    }
}

/// For example the desktop app was used meanwhile; it does not know the journal.
#[test]
fn a_catalog_found_during_the_rollback_is_put_aside_not_overwritten() {
    let f = Folder::new();
    f.catalog(&bak(), 1);
    f.catalog("catalog.db", 5);
    f.journal("OldMoved", Some("catalog.db"));
    recover(&f.config("catalog.db")).unwrap();
    assert_eq!(f.models("catalog.db"), 1);
    assert_eq!(f.models(&format!(".restore-discarded-{ID}")), 5);
    // Interrupted just before the journal was removed: nothing is moved a second time.
    f.journal("OldMoved", Some("catalog.db"));
    recover(&f.config("catalog.db")).unwrap();
    assert_eq!(f.models("catalog.db"), 1);
    assert_eq!(f.models(&format!(".restore-discarded-{ID}")), 5);
}

/// SQLite would apply it to the catalog that is put back.
#[test]
fn a_foreign_sqlite_journal_stops_the_rollback() {
    for present in [true, false] {
        let f = Folder::new();
        f.catalog(&bak(), 1);
        if present {
            f.catalog("catalog.db", 5);
        }
        std::fs::write(f.0.join("catalog.db-journal"), b"of another file").unwrap();
        f.journal("OldMoved", Some("catalog.db"));
        assert!(f.refused("catalog.db").contains("catalog.db-journal"));
    }
}

#[test]
fn an_installed_catalog_of_an_older_version_is_finished_and_can_be_upgraded() {
    for name in [None, Some("catalog.db")] {
        let f = Folder::new();
        f.catalog(&bak(), 1);
        f.catalog("catalog.db", 2);
        let version = db::migrations_current_version() - 1;
        rusqlite::Connection::open(f.0.join("catalog.db"))
            .unwrap()
            .execute_batch(&format!(
                "ALTER TABLE files DROP COLUMN license; PRAGMA user_version = {version};"
            ))
            .unwrap();
        f.journal("Installed", name);
        drop(crate::catalog_start::prepare(&f.config("catalog.db")).unwrap());
        assert_eq!(f.models("catalog.db"), 2);
        db::open_read_only(&f.0.join("catalog.db")).unwrap();
        assert!(!f.0.join(NAME).exists());
    }
}

#[test]
fn an_installed_catalog_that_is_damaged_or_newer_keeps_the_journal() {
    let f = Folder::new();
    f.catalog(&bak(), 1);
    f.catalog("catalog.db", 2);
    let newer = db::migrations_current_version() + 1;
    rusqlite::Connection::open(f.0.join("catalog.db"))
        .unwrap()
        .pragma_update(None, "user_version", newer)
        .unwrap();
    f.journal("Installed", Some("catalog.db"));
    assert!(f.refused("catalog.db").contains("neuer"));
    std::fs::write(f.0.join("catalog.db"), b"damaged").unwrap();
    f.refused("catalog.db");
}
