use katalog_core::db;
use katalog_server::{config::Config, initialize, password};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let mut random = [0; 16];
        getrandom::fill(&mut random).unwrap();
        let path =
            std::env::temp_dir().join(format!("katalog-startup-{:x}", u128::from_ne_bytes(random)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn config(&self) -> Config {
        Config::from_lookup(|key| match key {
            "KATALOG_DB" => Some(self.0.join("catalog.db").to_string_lossy().into_owned()),
            "KATALOG_ROOTS" => Some(self.0.to_string_lossy().into_owned()),
            _ => None,
        })
        .unwrap()
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let path = e.unwrap().path();
            // The lock file text (owner, pid, start time) changes on every start by design.
            let bytes = if path.file_name().is_some_and(|n| n == "catalog.db.lock") {
                Vec::new()
            } else {
                fs::read(&path).unwrap()
            };
            (
                path.file_name().unwrap().into(),
                Sha256::digest(bytes).to_vec(),
            )
        })
        .collect();
    files.sort();
    files
}

fn supported() -> i64 {
    db::migrations_current_version()
}
fn version(path: &Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}
/// A catalog as the previous version left it: one step behind, with a model in it.
fn old_catalog(path: &Path) {
    let conn = db::connect(path).unwrap();
    conn.execute_batch(
        "ALTER TABLE files DROP COLUMN license;
         INSERT INTO files (name, path, file_type, file_size_bytes, imported_at)
         VALUES ('cube.stl', '/models/cube.stl', 'stl', 1, '2026-01-01T00:00:00Z');",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", supported() - 1)
        .unwrap();
}
fn model_count(path: &Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("SELECT count(*) FROM files", [], |r| r.get(0))
        .unwrap()
}
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
/// Runs the real program; only for starts that are expected to fail.
fn failing_start(db: &Path, extra: &[(&str, &str)]) -> String {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_katalog-server"))
        .env_clear()
        .env("KATALOG_DB", db)
        .env("KATALOG_ROOTS", std::env::temp_dir())
        .envs(extra.iter().copied())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[tokio::test]
async fn writable_start_repairs_in_place_imports_before_listing() {
    let dir = Directory::new();
    let mut config = dir.config();
    config.write = true;
    config.allowed_hosts = Some(vec!["localhost:8080".into()]);
    let conn = db::connect(&config.db_path).unwrap();
    conn.execute_batch(
        "INSERT INTO folders (id, name, path) VALUES (7, 'models', '/models');
         INSERT INTO files (name, path, file_type, file_size_bytes, imported_at)
         VALUES ('cube.stl', '/models/cube.stl', 'stl', 1, '2026-01-01T00:00:00Z');",
    )
    .unwrap();
    drop(conn);
    let _app = initialize(config.clone()).await.unwrap();
    let conn = db::open_read_only(&config.db_path).unwrap();
    let models = katalog_core::read::list_file_summaries(&conn).unwrap();
    let folders = katalog_core::read::list_folders(&conn).unwrap();
    assert_eq!(models[0].folder_id, "7");
    assert_eq!(folders[0].count, 1);
}

#[tokio::test]
async fn missing_catalog_is_created_complete_even_below_missing_folders() {
    let dir = Directory::new();
    let mut config = dir.config();
    config.db_path = dir.0.join(".local/share/app/catalog.db");
    // Without auth: the tests share one limit for password hashing.
    config.allow_no_auth = true;
    // set-password before the first start leaves only the auth file: no sign of an older catalog.
    fs::write(&config.auth_file, b"{}").unwrap();
    drop(initialize(config.clone()).await.unwrap());
    assert_eq!(version(&config.db_path), supported());
    assert_eq!(
        names(config.db_path.parent().unwrap()),
        ["catalog.db", "catalog.db.lock"]
    );
    // The next start finds a normal catalog and changes nothing.
    let before = fs::read(&config.db_path).unwrap();
    drop(initialize(config.clone()).await.unwrap());
    assert_eq!(fs::read(&config.db_path).unwrap(), before);
}

#[tokio::test]
async fn catalog_is_not_created_next_to_remains_of_an_older_one() {
    for (name, folder) in [
        ("catalog.db-wal", false),
        ("catalog.db-journal", false),
        ("web-fsops.json", false),
        ("web-uploads.json", false),
        (".bak-0123456789abcdef0123456789abcdef", false),
        ("catalog.db.bak-20261223120000", false),
        ("update-backups", true),
        ("backups", true),
        ("trash", true),
    ] {
        let dir = Directory::new();
        let config = dir.config();
        if folder {
            fs::create_dir(dir.0.join(name)).unwrap();
        } else {
            fs::write(dir.0.join(name), b"x").unwrap();
        }
        let failure = initialize(config).await.expect_err(name);
        assert!(failure.contains(name), "{name}: {failure}");
        assert_eq!(names(&dir.0), [name]);
    }
}

#[test]
fn catalog_is_not_created_when_the_data_folder_is_not_mounted() {
    let failure = failing_start(Path::new("/w208-not-mounted/a/catalog.db"), &[]);
    assert!(failure.contains("eingehängt"), "{failure}");
    assert!(!Path::new("/w208-not-mounted").exists());
}

#[tokio::test]
async fn unusable_catalog_files_are_refused_unchanged() {
    let foreign = |path: &Path| {
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch("CREATE TABLE notes(id INTEGER); INSERT INTO notes VALUES (1);")
            .unwrap()
    };
    let newer = |path: &Path| {
        db::connect(path)
            .unwrap()
            .pragma_update(None, "user_version", supported() + 1)
            .unwrap()
    };
    let truncated = |path: &Path| {
        old_catalog(path);
        let bytes = fs::read(path).unwrap();
        fs::write(path, &bytes[..bytes.len() / 2]).unwrap()
    };
    type Case<'a> = (&'a str, &'a dyn Fn(&Path), &'a str);
    let cases: [Case; 6] = [
        ("empty", &|p| fs::write(p, b"").unwrap(), "leer"),
        (
            "garbage",
            &|p| fs::write(p, b"not a sqlite catalog").unwrap(),
            "not a database",
        ),
        ("foreign", &foreign, "kein Katalog"),
        ("newer", &newer, "neuer"),
        ("truncated", &truncated, "beschädigt"),
        ("folder", &|p| fs::create_dir(p).unwrap(), "keine Datei"),
    ];
    for (name, make, expected) in cases {
        let dir = Directory::new();
        let config = dir.config();
        make(&config.db_path);
        let bytes = || fs::read(&config.db_path).unwrap_or_default();
        let before = bytes();
        let failure = initialize(config.clone()).await.expect_err(name);
        assert!(failure.contains(expected), "{name}: {failure}");
        assert_eq!(bytes(), before, "{name}");
        let left = names(&dir.0);
        assert!(
            left.iter()
                .all(|n| n == "catalog.db" || (name == "truncated" && n == "catalog.db.lock")),
            "{name}: {left:?}"
        );
    }
}

#[tokio::test]
async fn older_catalog_is_upgraded_after_a_checked_backup_without_write_mode() {
    let dir = Directory::new();
    let mut config = dir.config();
    config.allow_no_auth = true;
    assert!(!config.write);
    old_catalog(&config.db_path);
    let old_version = version(&config.db_path);
    drop(initialize(config.clone()).await.unwrap());
    // Killed right after the takeover: the catalog is current, but full copies (with keys) remain.
    let leftovers = [".", "update-backups"].map(|d| dir.0.join(d).join(".catalog.db-work.1-2-3.db"));
    for leftover in &leftovers {
        fs::write(leftover, b"crashed").unwrap();
    }
    drop(initialize(config.clone()).await.unwrap());
    assert!(leftovers.iter().all(|l| !l.exists()));
    assert_eq!(version(&config.db_path), supported());
    assert_eq!(model_count(&config.db_path), 1);
    let backups = names(&dir.0.join("update-backups"));
    assert_eq!(backups.len(), 1, "{backups:?}");
    let backup = dir.0.join("update-backups").join(&backups[0]);
    assert_eq!(version(&backup), old_version);
    assert_eq!(model_count(&backup), 1);
    assert!(
        !names(&dir.0).iter().any(|n| n.starts_with(".catalog-")),
        "working copy left behind"
    );
}

#[tokio::test]
async fn failed_upgrade_never_touches_catalog_or_earlier_backups() {
    for broken_backup in [false, true] {
        let dir = Directory::new();
        let config = dir.config();
        old_catalog(&config.db_path);
        let expected = if broken_backup {
            fs::write(dir.0.join("update-backups"), b"not a folder").unwrap();
            "Sicherung"
        } else {
            // Several steps succeed before the unique index meets the doubled folder path.
            rusqlite::Connection::open(&config.db_path)
                .unwrap()
                .execute_batch(
                    "DROP INDEX idx_folders_path;
                     INSERT INTO folders(name, path) VALUES ('a', '/x'), ('b', '/x');
                     PRAGMA user_version = 1;",
                )
                .unwrap();
            fs::create_dir(dir.0.join("update-backups")).unwrap();
            for minute in 1..=2 {
                fs::write(
                    dir.0.join(format!("update-backups/Katalog-Sicherung_2026-01-01_000{minute}_vor-Schema-Migration_40_auf_50.db")),
                    b"earlier",
                )
                .unwrap();
            }
            "Aktualisierung"
        };
        let before = fs::read(&config.db_path).unwrap();
        let expected_names = names(&dir.0);
        // `restart: unless-stopped` repeats a failing start again and again.
        for _ in 0..3 {
            let failure = initialize(config.clone()).await.unwrap_err();
            assert!(failure.contains(expected), "{failure}");
            assert_eq!(fs::read(&config.db_path).unwrap(), before);
            let mut left = names(&dir.0);
            left.retain(|n| n != "catalog.db.lock");
            assert_eq!(left, expected_names);
        }
        if !broken_backup {
            assert_eq!(names(&dir.0.join("update-backups")).len(), 2);
        }
    }
}

#[tokio::test]
async fn catalog_in_use_is_neither_created_nor_upgraded() {
    use katalog_core::db::instance_lock::InstanceLock;
    let dir = Directory::new();
    let config = dir.config();
    let lock = InstanceLock::acquire(&config.db_path, "desktop").unwrap();
    let failure = initialize(config.clone()).await.unwrap_err();
    assert!(failure.contains("already in use"), "{failure}");
    assert!(!config.db_path.exists());
    old_catalog(&config.db_path);
    let before = fs::read(&config.db_path).unwrap();
    let failure = initialize(config.clone()).await.unwrap_err();
    assert!(failure.contains("already in use"), "{failure}");
    assert_eq!(fs::read(&config.db_path).unwrap(), before);
    drop(lock);

    // A program that ignores the instance lock but has the database open in a transaction.
    let other = rusqlite::Connection::open(&config.db_path).unwrap();
    other
        .execute_batch("BEGIN; SELECT count(*) FROM files;")
        .unwrap();
    let failure = initialize(config.clone()).await.unwrap_err();
    assert!(failure.contains("anderen Programm"), "{failure}");
    drop(other);
    assert_eq!(fs::read(&config.db_path).unwrap(), before);
}

#[test]
fn without_the_instance_lock_nothing_is_created_or_upgraded() {
    let dir = Directory::new();
    let db_path = dir.0.join("catalog.db");
    let off = [("KATALOG_LOCK", "off")];
    assert!(failing_start(&db_path, &off).contains("KATALOG_LOCK=off"));
    assert!(names(&dir.0).is_empty());
    old_catalog(&db_path);
    let before = snapshot(&dir.0);
    assert!(failing_start(&db_path, &off).contains("KATALOG_LOCK=off"));
    assert_eq!(snapshot(&dir.0), before);
}

#[cfg(unix)]
#[tokio::test]
async fn folder_without_write_permission_is_named_and_dead_links_are_refused() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let dir = Directory::new();
    let config = dir.config();
    std::os::unix::fs::symlink(dir.0.join("gone.db"), &config.db_path).unwrap();
    assert!(initialize(config.clone()).await.is_err());
    assert_eq!(names(&dir.0), ["catalog.db"]);
    fs::remove_file(&config.db_path).unwrap();

    mode(&dir.0, 0o500);
    // Root ignores the mode bits; the case cannot be made then.
    if fs::write(dir.0.join("probe"), b"").is_ok() {
        mode(&dir.0, 0o700);
        return;
    }
    let missing = initialize(config.clone()).await.unwrap_err();
    mode(&dir.0, 0o700);
    assert!(missing.contains("beschreibbar"), "{missing}");
    assert!(names(&dir.0).is_empty());

    old_catalog(&config.db_path);
    let before = fs::read(&config.db_path).unwrap();
    mode(&dir.0, 0o500);
    let folder = initialize(config.clone()).await.unwrap_err();
    mode(&dir.0, 0o700);
    assert!(folder.contains("beschreibbar"), "{folder}");
    mode(&config.db_path, 0o400);
    let file = initialize(config.clone()).await.unwrap_err();
    mode(&config.db_path, 0o600);
    assert!(file.contains("beschreibbar"), "{file}");
    assert_eq!(fs::read(&config.db_path).unwrap(), before);

    // An unreadable folder says nothing about whether there is a catalog.
    let inner = dir.0.join("closed");
    fs::create_dir(&inner).unwrap();
    let mut hidden = config.clone();
    hidden.db_path = inner.join("catalog.db");
    mode(&inner, 0o000);
    let closed = initialize(hidden).await.unwrap_err();
    mode(&inner, 0o700);
    assert!(closed.contains("nicht erreichbar"), "{closed}");
    assert!(names(&inner).is_empty());

    // The whole data folder belongs to someone else.
    mode(&dir.0, 0o000);
    let foreign = initialize(config.clone()).await.unwrap_err();
    mode(&dir.0, 0o700);
    assert!(foreign.contains("beschreibbar"), "{foreign}");
}

#[tokio::test]
async fn startup_bootstrap_existing_auth_and_invalid_auth_preserve_catalog() {
    const UNUSED_BOOTSTRAP_PASSWORD: &str = "Dieses Passwort wird ignoriert 42";
    let dir = Directory::new();
    let mut config = dir.config();
    drop(db::connect(&config.db_path).unwrap());
    let before = snapshot(&dir.0);
    drop(initialize(config.clone()).await.unwrap());
    let auth = password::read_auth(&config.auth_file).unwrap();
    assert!(auth.must_change);
    // The generated start password is in a file next to the auth file, not in the log.
    assert!(password::initial_password_path(&config.auth_file).is_file());
    let mut after = snapshot(&dir.0);
    after.retain(|(name, _)| {
        name != Path::new("web-auth.json")
            && name != Path::new("catalog.db.lock")
            && name != Path::new("web-initial-password.txt")
    });
    assert_eq!(after, before);
    let existing = snapshot(&dir.0);
    config.password = Some(UNUSED_BOOTSTRAP_PASSWORD.into());
    drop(initialize(config.clone()).await.unwrap());
    assert_eq!(snapshot(&dir.0), existing);
    fs::write(&config.auth_file, b"{\"version\":2}").unwrap();
    let invalid_before = snapshot(&dir.0);
    assert!(initialize(config).await.is_err());
    assert_eq!(snapshot(&dir.0), invalid_before);
}

#[test]
fn cli_rejects_no_auth_with_proxy_before_opening_catalog() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_katalog-server"))
        .env_clear()
        .env("KATALOG_DB", "/unused/catalog.db")
        .env("KATALOG_ROOTS", "/unused")
        .env("KATALOG_ALLOW_NO_AUTH", "1")
        .env("KATALOG_TRUST_PROXY", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("nicht mit KATALOG_TRUST_PROXY"));
}

#[test]
fn cli_requires_a_valid_trusted_proxy_list_with_trust_proxy() {
    let run = |list: Option<&str>| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_katalog-server"));
        command
            .env_clear()
            .env("KATALOG_DB", "/unused/catalog.db")
            .env("KATALOG_ROOTS", "/unused")
            .env("KATALOG_TRUST_PROXY", "1");
        if let Some(list) = list {
            command.env("KATALOG_TRUSTED_PROXIES", list);
        }
        command.output().unwrap()
    };
    for list in [None, Some(""), Some("not-an-ip"), Some("0.0.0.0/0")] {
        let output = run(list);
        assert_eq!(output.status.code(), Some(1), "{list:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("KATALOG_TRUSTED_PROXIES"),
            "{list:?}"
        );
    }
    // Counter-check: a valid list gets past this check (the unused catalog path fails later).
    let output = run(Some("127.0.0.1,172.18.0.0/16,::1"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("erfordert KATALOG_TRUSTED_PROXIES")
            && !stderr.contains("ungültiger Eintrag"),
        "{stderr}"
    );
}

#[test]
fn external_binding_without_allowed_hosts_aborts_with_dns_rebinding_hint() {
    let run = |hosts: Option<&str>| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_katalog-server"));
        command
            .env_clear()
            .env("KATALOG_DB", "/unused/catalog.db")
            .env("KATALOG_ROOTS", "/unused")
            .env("KATALOG_BIND", "0.0.0.0:8080");
        if let Some(hosts) = hosts {
            command.env("KATALOG_ALLOWED_HOSTS", hosts);
        }
        command.output().unwrap()
    };
    let output = run(None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("DNS-Rebinding") && stderr.contains("KATALOG_ALLOWED_HOSTS"));
    // The configuration is rejected before the catalog is touched.
    assert!(!stderr.contains("/unused/catalog.db"));
    let with_hosts = run(Some("catalog.local:8080"));
    let stderr = String::from_utf8_lossy(&with_hosts.stderr);
    assert!(!stderr.contains("DNS-Rebinding"));
    // Past the host check the start fails on the missing folder instead.
    assert!(stderr.contains("/unused/catalog.db"), "{stderr}");
}

#[test]
fn help_explains_proxy_cookie_password_log_and_terminal_risks() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_katalog-server"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    for warning in [
        "anhängen oder überschreiben",
        "nicht nach Port getrennt",
        "Host-/Domainnamen",
        "steht nicht im Log",
        "web-initial-password.txt",
        "Anmelden ändern",
        "Eingabe sichtbar",
        "neu gestartet",
    ] {
        assert!(text.contains(warning), "missing help: {warning}");
    }
}
