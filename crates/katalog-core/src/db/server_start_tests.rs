use super::*;
use crate::db::{connect, test_insert_minimal_file, thingiverse};

fn old_catalog(path: &Path, setup: impl Fn(&Connection)) {
    let conn = connect(path).unwrap();
    for i in 0..40 {
        test_insert_minimal_file(&conn, &format!("/model-{i}.stl"), None).unwrap();
    }
    setup(&conn);
    conn.execute_batch("ALTER TABLE files DROP COLUMN license")
        .unwrap();
    conn.pragma_update(None, "user_version", migrations::CURRENT_SCHEMA_VERSION - 1)
        .unwrap();
}

fn upgrade(path: &Path) -> Result<Option<Upgrade>, DbError> {
    upgrade_catalog(path, &InstanceLock::acquire(path, "test").unwrap())
}

#[test]
fn a_catalog_in_wal_mode_is_upgraded_with_its_uncheckpointed_changes() {
    let dir = crate::unique_test_dir("server_start_wal");
    let path = dir.join("catalog.db");
    old_catalog(&path, |conn| {
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .unwrap();
    });
    // Copy a live WAL pair: the main file alone does not hold the last model.
    let conn = Connection::open(&path).unwrap();
    test_insert_minimal_file(&conn, "/late.stl", None).unwrap();
    let crashed = dir.join("crashed");
    std::fs::create_dir(&crashed).unwrap();
    let copy = crashed.join("catalog.db");
    std::fs::copy(&path, &copy).unwrap();
    std::fs::copy(with_suffix(&path, "-wal"), with_suffix(&copy, "-wal")).unwrap();
    drop(conn);
    let done = upgrade(&copy).unwrap().unwrap();
    for path in [&copy, &done.backup] {
        let conn = Connection::open(path).unwrap();
        assert_eq!(row_counts(&conn).unwrap()[0], Some(41));
    }
    assert_eq!(catalog_state(&copy).unwrap(), CatalogState::Current);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_interrupted_write_is_rolled_back_before_the_upgrade() {
    const CHILD: &str = "KATALOG_CORE_SERVER_START_TEST";
    if let Some(path) = std::env::var_os(CHILD) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "PRAGMA cache_size=1; BEGIN IMMEDIATE; UPDATE files SET name=hex(randomblob(8192));",
        )
        .unwrap();
        std::process::exit(0);
    }
    let dir = crate::unique_test_dir("server_start_hot");
    let path = dir.join("catalog.db");
    old_catalog(&path, |_| {});
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "db::server_start::tests::an_interrupted_write_is_rolled_back_before_the_upgrade",
        ])
        .env(CHILD, &path)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(catalog_state(&path).unwrap(), CatalogState::NeedsRecovery);
    assert!(upgrade(&path).unwrap().is_some());
    let conn = Connection::open(&path).unwrap();
    let longest: i64 = conn
        .query_row("SELECT max(length(name)) FROM files", [], |r| r.get(0))
        .unwrap();
    assert!(longest < 20, "half-written names survived");
    assert_eq!(row_counts(&conn).unwrap()[0], Some(40));
    drop(conn);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keys_stay_in_the_catalog_but_not_in_the_backup_and_leftovers_are_removed() {
    let dir = crate::unique_test_dir("server_start_keys");
    let path = dir.join("catalog.db");
    let token = crate::thingiverse::Token::parse("0123456789abcdef0123456789abcdef").unwrap();
    old_catalog(&path, |conn| thingiverse::set_token(conn, &token).unwrap());
    let leftover = dir.join(".catalog.db-work.1-2-3.db");
    std::fs::write(&leftover, b"crashed").unwrap();
    let foreign = dir.join(".catalog.db-work.mine.db");
    std::fs::write(&foreign, b"not ours").unwrap();
    let done = upgrade(&path).unwrap().unwrap();
    let has_key = |path: &Path| {
        thingiverse::get_token(&Connection::open(path).unwrap())
            .unwrap()
            .is_some()
    };
    assert!(has_key(&path));
    assert!(!has_key(&done.backup));
    assert!(!leftover.exists());
    assert!(foreign.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Earlier copies leave the rotation only after the new state is in place.
#[test]
fn a_failed_takeover_keeps_catalog_and_earlier_backups_and_adds_no_copy() {
    let dir = crate::unique_test_dir("server_start_takeover");
    let path = dir.join("catalog.db");
    old_catalog(&path, |_| {});
    let backups = dir.join(repository::BACKUP_DIR_NAME);
    std::fs::create_dir(&backups).unwrap();
    for minute in 1..=2 {
        std::fs::write(
            backups.join(format!(
                "Katalog-Sicherung_2026-01-01_000{minute}_vor-Schema-Migration_40_auf_50.db"
            )),
            b"earlier",
        )
        .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    // A folder where SQLite wants its journal makes writing to the catalog fail.
    let journal = with_suffix(&path.canonicalize().unwrap(), "-journal");
    for _ in 0..3 {
        let failure = upgrade_with(&path, || {
            assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 3);
            std::fs::create_dir(&journal).unwrap();
        })
        .unwrap_err()
        .to_string();
        std::fs::remove_dir(&journal).unwrap();
        assert!(failure.contains("Übernahme"), "{failure}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 2);
    }
    let done = upgrade(&path).unwrap().unwrap();
    assert!(done.backup.exists());
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_existing_file_is_never_replaced_by_a_new_catalog() {
    let dir = crate::unique_test_dir("server_start_taken");
    let path = dir.join("catalog.db");
    let lock = InstanceLock::acquire(&path, "test").unwrap();
    std::fs::write(&path, b"appeared meanwhile").unwrap();
    assert!(create_catalog(&path, &lock).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"appeared meanwhile");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    drop(lock);
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_linked_catalog_keeps_its_link_and_file() {
    use std::os::unix::fs::MetadataExt;
    let dir = crate::unique_test_dir("server_start_link");
    let real = dir.join("real");
    std::fs::create_dir(&real).unwrap();
    old_catalog(&real.join("data.db"), |_| {});
    let link = dir.join("catalog.db");
    std::os::unix::fs::symlink(real.join("data.db"), &link).unwrap();
    let inode = std::fs::metadata(&link).unwrap().ino();
    assert!(upgrade(&link).unwrap().is_some());
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(std::fs::metadata(&link).unwrap().ino(), inode);
    assert_eq!(catalog_state(&link).unwrap(), CatalogState::Current);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Two catalogs may share a folder, each under its own lock, and may have any name.
#[test]
fn cleaning_up_never_removes_a_catalog_or_the_work_of_another_one() {
    let dir = crate::unique_test_dir("server_start_foreign");
    let odd = dir.join(".catalog-work.1-2-3.db");
    old_catalog(&odd, |_| {});
    let path = dir.join("catalog.db");
    old_catalog(&path, |_| {});
    remove_leftovers(&odd, &InstanceLock::acquire(&odd, "test").unwrap());
    assert!(odd.exists(), "removed the catalog itself");
    assert!(upgrade(&path).unwrap().is_some());
    assert!(odd.exists(), "removed the other catalog");
    let work = TempCatalog::new(&dir, &odd).unwrap();
    remove_leftovers(&path, &InstanceLock::acquire(&path, "test").unwrap());
    assert!(work.0.exists(), "removed the other catalog's working copy");
    drop(work);
    std::fs::remove_dir_all(dir).unwrap();
}
