use super::*;
use katalog_core::db;
use std::sync::OnceLock;

struct Fixture {
    app: Arc<App>,
    session: Session,
    dir: PathBuf,
}
impl Fixture {
    fn new(write: bool) -> Self {
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.target/restore-http")
            .join(format!("{:032x}", u128::from_ne_bytes(random)));
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::create_dir_all(dir.join("sources")).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let path = dir.join("config/catalog.db");
        drop(db::connect(&path).unwrap());
        let config = Config::from_lookup(|key| match key {
            "KATALOG_ALLOWED_HOSTS" => Some("localhost:8080".into()),
            "KATALOG_DB" => Some(path.to_string_lossy().into_owned()),
            "KATALOG_ROOTS" => Some(dir.join("models").to_string_lossy().into_owned()),
            "KATALOG_SOURCE_ROOTS" => Some(dir.join("sources").to_string_lossy().into_owned()),
            "KATALOG_WRITE" if write => Some("1".into()),
            _ => None,
        })
        .unwrap();
        let now = SystemClock.now();
        let mut data = Data {
            auth: Some(AuthFile {
                version: 1,
                password_hash: hash(),
                must_change: false,
                updated_at: now,
            }),
            sessions: HashMap::new(),
            limits: Limits::default(),
            revision: 0,
        };
        let session = new_session(&mut data, "test", now).unwrap();
        let app = Arc::new(App {
            restore: Runtime::default(),
            events: Arc::default(),
            printers: crate::web::printer_service::Runtime::default(),
            fileops: None,
            fileops_safety: Mutex::new(crate::fileops_safety::FileOpsSafety::new(2000)),
            uploads: None,
            writer: write.then(|| WriteGate::new(db::open_read_write(&path).unwrap())),
            config,
            clock: Arc::new(SystemClock),
            data: Mutex::new(data),
            changes: Arc::new(tokio::sync::Mutex::new(())),
            geometry: Arc::new(GeometryGate::default()),
            downloads: Arc::new(tokio::sync::Semaphore::new(4)),
            export: crate::export::Runtime::new(),
            slicer: None,
            _instance_lock: None,
        });
        Self { app, session, dir }
    }
    /// This catalog's own staging folder (the one its previews live in).
    fn staging(&self) -> PathBuf {
        staging_root(&self.app.config.db_path).unwrap().1
    }
    fn archive(&self, sql: &str) -> Vec<u8> {
        let path = self.dir.join("source.db");
        let _ = std::fs::remove_file(&path);
        let conn = db::connect(&path).unwrap();
        db::test_insert_minimal_file(&conn, self.dir.join("models/x.3mf").to_str().unwrap(), None)
            .unwrap();
        conn.execute_batch(sql).unwrap();
        drop(conn);
        zip(&[
            ("catalog.db", &std::fs::read(path).unwrap()),
            ("settings.json", b"{}"),
        ])
    }
    fn request(&self, method: &str, path: &str, bytes: Vec<u8>, password: &str) -> Request {
        Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost:8080")
            .header("origin", "http://localhost:8080")
            .header("cookie", format!("katalog_session={}", self.session.token))
            .header("x-csrf-token", &self.session.csrf)
            .header(
                "x-restore-password",
                base64::engine::general_purpose::STANDARD.encode(password),
            )
            .body(Body::from(bytes))
            .unwrap()
    }
    async fn upload(&self, bytes: Vec<u8>) -> Response {
        router(self.app.clone())
            .oneshot(self.request("POST", UPLOAD, bytes, "restore-test-password"))
            .await
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.app.restore.entries.lock().unwrap().clear();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn hash() -> String {
    use argon2::{
        password_hash::{PasswordHasher, SaltString},
        Argon2,
    };
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| {
        Argon2::default()
            .hash_password(
                b"restore-test-password",
                &SaltString::encode_b64(&[9_u8; 16]).unwrap(),
            )
            .unwrap()
            .to_string()
    })
    .clone()
}
fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
async fn value(response: Response) -> Value {
    serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn restore_http_password_write_session_csrf_and_origin_required() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let response = router(f.app.clone())
        .oneshot(f.request("POST", UPLOAD, vec![], "wrong"))
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert_eq!(value(response).await["message"], "password_invalid");
    for header in ["cookie", "x-csrf-token", "origin"] {
        let mut request = f.request("POST", UPLOAD, vec![], "restore-test-password");
        request.headers_mut().remove(header);
        let response = router(f.app.clone()).oneshot(request).await.unwrap();
        assert!([401, 403].contains(&response.status().as_u16()), "{header}");
    }
    let f = Fixture::new(false);
    assert_eq!(f.upload(vec![]).await.status(), 404);
    assert!(!f.dir.join("config").join(ROOT).exists());
}

#[tokio::test]
async fn restore_http_preview_permissions_tokens_delete_and_lease() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let active = std::fs::read(&f.app.config.db_path).unwrap();
    let response = f.upload(f.archive("")).await;
    assert_eq!(response.status(), 200, "{}", value(response).await);
    let preview = value(f.upload(f.archive("")).await).await;
    assert_eq!(preview["settings_ignored"], true);
    assert_eq!(
        preview["report"]["schema_version"],
        db::migrations_current_version()
    );
    assert_eq!(preview["report"]["model_count"], 1);
    let token = preview["token"].as_str().unwrap();
    assert!(valid_token(token));
    let lease = f
        .app
        .restore
        .checked_catalog(token, &f.session.token)
        .unwrap();
    assert!(f
        .app
        .restore
        .checked_catalog(token, "another-session")
        .is_none());
    assert!(f
        .app
        .restore
        .checked_catalog("../catalog.db", &f.session.token)
        .is_none());
    let path = lease.path().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        std::fs::metadata(path.with_file_name("backup.zip"))
            .unwrap()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
        0o700
    );
    {
        let entries = f.app.restore.entries.lock().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries
                .keys()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            2
        );
    }

    let mut foreign = f.request("DELETE", &format!("{DELETE_PREFIX}{token}"), vec![], "");
    let other = new_session(&mut f.app.data.lock().unwrap(), "test", SystemClock.now()).unwrap();
    foreign.headers_mut().insert(
        "cookie",
        format!("katalog_session={}", other.token).parse().unwrap(),
    );
    foreign
        .headers_mut()
        .insert("x-csrf-token", other.csrf.parse().unwrap());
    assert_eq!(
        router(f.app.clone())
            .oneshot(foreign)
            .await
            .unwrap()
            .status(),
        404
    );
    let delete = f.request("DELETE", &format!("{DELETE_PREFIX}{token}"), vec![], "");
    assert_eq!(
        router(f.app.clone())
            .oneshot(delete)
            .await
            .unwrap()
            .status(),
        204
    );
    assert!(path.exists(), "held lease keeps catalog alive");
    drop(lease);
    assert!(!path.exists());
    assert_eq!(std::fs::read(&f.app.config.db_path).unwrap(), active);
}

#[tokio::test]
async fn restore_http_rejects_prepared_databases_and_preserves_active_catalog() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let newer = format!(
        "PRAGMA user_version = {}",
        db::migrations_current_version() + 1
    );
    for sql in [
        "CREATE TRIGGER injected AFTER INSERT ON files BEGIN DELETE FROM files; END; PRAGMA user_version = 40",
        "CREATE VIEW injected AS SELECT * FROM files",
        "CREATE VIRTUAL TABLE injected USING fts5(content)",
        "UPDATE files SET file_size_bytes = 'wrong'",
        "PRAGMA foreign_keys = OFF; UPDATE files SET folder_id = 999",
        newer.as_str(),
    ] {
        let f = Fixture::new(true);
        let active = std::fs::read(&f.app.config.db_path).unwrap();
        let response = f.upload(f.archive(sql)).await;
        assert_eq!(response.status(), 400, "{sql}: {}", value(response).await);
        assert!(f.app.restore.entries.lock().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(f.staging()).unwrap().count(), 0);
        assert_eq!(std::fs::read(&f.app.config.db_path).unwrap(), active);
    }
}

#[tokio::test]
async fn restore_http_reports_foreign_paths_unreachable_sources_and_old_schema() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let sql = format!("UPDATE files SET path = '{}', name = 'foreign.3mf'; INSERT INTO source_folders(path, added_at) VALUES ('{}', 'now'); PRAGMA user_version = 40", f.dir.join("outside/foreign.3mf").display(), f.dir.join("outside").display());
    let response = f.upload(f.archive(&sql)).await;
    assert_eq!(response.status(), 200, "{}", value(response).await);
    let report = value(f.upload(f.archive(&sql)).await).await;
    assert_eq!(report["report"]["schema_version"], 40);
    assert_eq!(report["report"]["migration_needed"], true);
    assert_eq!(
        report["report"]["path_warnings"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        report["report"]["unreachable_source_folders"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn restore_http_rejects_zip_paths_duplicates_oversize_and_bomb() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let traversal = zip(&[("../catalog.db", b"x"), ("settings.json", b"{}")]);
    let mut duplicate = zip(&[
        ("catalog.db", b"x"),
        ("another.db", b"y"),
        ("settings.json", b"{}"),
    ]);
    for i in 0..duplicate.len() - 10 {
        if &duplicate[i..i + 10] == b"another.db" {
            duplicate[i..i + 10].copy_from_slice(b"catalog.db");
        }
    }
    let mut huge = zip(&[("catalog.db", b"x"), ("settings.json", b"{}")]);
    let central = huge.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    huge[central + 24..central + 28].copy_from_slice(&(257_u32 * 1024 * 1024).to_le_bytes());
    huge[22..26].copy_from_slice(&(257_u32 * 1024 * 1024).to_le_bytes());
    // Highly compressible settings exceed their independent decompression budget.
    let bomb = zip(&[
        ("catalog.db", b"x"),
        ("settings.json", &vec![b' '; 1024 * 1024 + 1]),
    ]);
    for bytes in [traversal, duplicate, huge, bomb] {
        assert_eq!(f.upload(bytes).await.status(), 400);
        assert_eq!(std::fs::read_dir(f.staging()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn restore_expiry_startup_cleanup_and_staging_symlink_rejected() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let preview = value(f.upload(f.archive("")).await).await;
    let token = preview["token"].as_str().unwrap();
    let path = f
        .app
        .restore
        .checked_catalog(token, &f.session.token)
        .unwrap()
        .path()
        .unwrap();
    f.app
        .restore
        .entries
        .lock()
        .unwrap()
        .get_mut(token)
        .unwrap()
        .created -= TTL;
    assert!(f
        .app
        .restore
        .checked_catalog(token, &f.session.token)
        .is_none());
    assert!(!path.exists());
    let (root, _) = staging_root(&f.app.config.db_path).unwrap();
    let stale = "a".repeat(64);
    root.mkdir(&stale, 0o700).unwrap();
    root.open_dir(&stale).unwrap().create("backup.zip").unwrap();
    startup(&f.app.config.db_path).unwrap();
    assert!(root.open_dir(&stale).is_err());
    std::fs::remove_dir_all(f.dir.join("config").join(ROOT)).unwrap();
    std::os::unix::fs::symlink(f.dir.join("models"), f.dir.join("config").join(ROOT)).unwrap();
    assert!(staging_root(&f.app.config.db_path).is_err());
}

/// Two catalogs in one folder share the staging folder; starting the second must not
/// delete the previews the first one still leases.
#[tokio::test]
async fn startup_of_a_second_catalog_keeps_the_first_catalogs_staging() {
    let f = Fixture::new(true);
    let a = f.app.config.db_path.clone();
    let b = a.with_file_name("other.db");
    let (root_a, _) = staging_root(&a).unwrap();
    let token = "a".repeat(64);
    root_a.mkdir(&token, 0o700).unwrap();
    root_a
        .open_dir(&token)
        .unwrap()
        .create("catalog.db")
        .unwrap();
    // Startup of the other catalog: its own leftovers go, the neighbour's stay.
    let (root_b, _) = staging_root(&b).unwrap();
    let own = "b".repeat(64);
    root_b.mkdir(&own, 0o700).unwrap();
    startup(&b).unwrap();
    assert!(root_b.open_dir(&own).is_err());
    assert!(root_a.open_dir(&token).unwrap().read("catalog.db").is_ok());
    // A folder of the old flat layout may belong to a running catalog: recent ones stay,
    // clearly expired ones are collected.
    let (base, base_path) = staging_base(&a).unwrap();
    let (recent, expired) = ("c".repeat(64), "d".repeat(64));
    for name in [&recent, &expired] {
        base.mkdir(name, 0o700).unwrap();
        base.open_dir(name).unwrap().create("backup.zip").unwrap();
    }
    let old = std::time::SystemTime::now() - TTL * 3;
    std::fs::File::open(base_path.join(&expired))
        .unwrap()
        .set_modified(old)
        .unwrap();
    startup(&b).unwrap();
    assert!(base.open_dir(&recent).is_ok());
    assert!(base.open_dir(&expired).is_err());
    assert!(root_a.open_dir(&token).is_ok());
}

#[tokio::test]
async fn restore_http_accepts_both_trash_locations_and_refuses_maintenance() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    for trash in [
        f.dir.join("config/trash/1-x.3mf"),
        f.dir.join("models/.katalog-papierkorb/1-deadbeef-x.3mf"),
    ] {
        let sql = format!(
            "UPDATE files SET deleted_at = 'now', trash_path = '{}'",
            trash.display()
        );
        let response = f.upload(f.archive(&sql)).await;
        assert_eq!(response.status(), 200, "{}", value(response).await);
    }
    let window = f
        .app
        .geometry
        .barrier
        .enter_draining(Duration::from_secs(1))
        .await
        .unwrap()
        .enter_exclusive(Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(f.upload(f.archive("")).await.status(), 503);
    window.release();
}

#[tokio::test]
async fn restore_activation_success_revokes_sessions_and_keeps_restorable_backup() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    let token = catalog.token.clone();
    f.app.restore.entries.lock().unwrap().insert(
        token.clone(),
        Entry {
            owner: f.session.token.clone(),
            created: std::time::Instant::now(),
            catalog,
        },
    );
    let response = router(f.app.clone())
        .oneshot(f.request(
            "POST",
            super::super::restore::ROUTE,
            serde_json::to_vec(&json!({"token":token,"password":"restore-test-password"})).unwrap(),
            "",
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{}", value(response).await);
    assert!(!uploads::authenticated(&f.app, &f.session));
    assert_eq!(
        f.app.geometry.barrier.snapshot().state,
        crate::barrier::State::Exclusive
    );
    let conn = db::open_read_only(&f.app.config.db_path).unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(std::fs::read_dir(f.dir.join("config"))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".bak-")));
    let backup = std::fs::read_dir(f.dir.join("config/backups"))
        .unwrap()
        .flatten()
        .find(|e| e.path().extension().is_some_and(|x| x == "zip"))
        .unwrap();
    let (_, report) = stage(&f.app.config, &std::fs::read(backup.path()).unwrap()).unwrap();
    assert_eq!(report.model_count, 0);
    assert!(!f.dir.join("config/web-restore.json").exists());
}

#[tokio::test]
async fn restore_activation_timeout_preserves_old_catalog_and_reopens() {
    let f = Fixture::new(true);
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    let before = std::fs::read(&f.app.config.db_path).unwrap();
    let writer = f.app.geometry.barrier.writer().unwrap();
    let response = super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog,
        Duration::from_millis(1),
    )
    .await;
    assert_eq!(response.status(), 503);
    assert_eq!(value(response).await["message"], "restoreDrainTimeout");
    assert_eq!(
        f.app.geometry.barrier.snapshot().state,
        crate::barrier::State::Open
    );
    assert_eq!(std::fs::read(&f.app.config.db_path).unwrap(), before);
    drop(writer);
}

#[tokio::test]
async fn restore_activation_http_password_rights_and_token_ownership() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    for write in [false, true] {
        let f = Fixture::new(write);
        let route = super::super::restore::ROUTE;
        let request = |token: &str, password: &str| {
            f.request(
                "POST",
                route,
                serde_json::to_vec(&json!({"token":token,"password":password})).unwrap(),
                "",
            )
        };
        let r = router(f.app.clone())
            .oneshot(request("missing", "wrong"))
            .await
            .unwrap();
        assert_eq!(r.status(), if write { 403 } else { 404 });
        if !write {
            continue;
        }
        let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
        let token = catalog.token.clone();
        f.app.restore.entries.lock().unwrap().insert(
            token.clone(),
            Entry {
                owner: "another-session".into(),
                created: std::time::Instant::now(),
                catalog: catalog.clone(),
            },
        );
        let r = router(f.app.clone())
            .oneshot(request(&token, "restore-test-password"))
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        {
            let mut entries = f.app.restore.entries.lock().unwrap();
            let e = entries.get_mut(&token).unwrap();
            e.owner = f.session.token.clone();
            e.created = std::time::Instant::now() - TTL;
        }
        let r = router(f.app.clone())
            .oneshot(request(&token, "restore-test-password"))
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        assert_eq!(
            f.app.geometry.barrier.snapshot().state,
            crate::barrier::State::Open
        );
    }
}

#[tokio::test]
async fn restore_activation_rejects_unresolved_fsops() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new(true);
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    let journal = f.dir.join("config/web-fsops.json");
    std::fs::write(&journal, b"unresolved journal").unwrap();
    std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o600)).unwrap();
    let response = super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog,
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(value(response).await["message"], "restoreJournalPending");
    assert_eq!(
        f.app.geometry.barrier.snapshot().state,
        crate::barrier::State::Open
    );
    assert_eq!(std::fs::read(journal).unwrap(), b"unresolved journal");
}

#[tokio::test]
async fn restore_activation_rejects_manual_intent_and_pending_upload_without_deleting_files() {
    let f = Fixture::new(true);
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    let dir = Directory::open(&f.dir.join("config")).unwrap();
    let root = std::fs::metadata(f.dir.join("models")).unwrap();
    let journal = json!({"version":1,"intents":[{
        "op_id":"0123456789abcdef0123456789abcdef", "operation":"rename", "phase":"manual",
        "root_path":f.dir.join("models"),"root_identity":{"dev":root.dev(),"ino":root.ino()},
        "source":"old.stl","target":"new.stl","temporary":null,"identity":null,
        "before":{"id":1,"path":f.dir.join("models/old.stl"),"name":"old.stl","folder_id":null,"deleted_at":null,"trash_path":null},
        "after":null
    }],"folders":[]});
    crate::restore_journal::atomic(
        &dir,
        "web-fsops.json",
        &serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    let response = super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog.clone(),
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(value(response).await["message"], "restoreJournalPending");
    assert!(!katalog_core::fsops::Journal::open(&f.dir.join("config"))
        .unwrap()
        .is_empty());
    dir.unlink("web-fsops.json").unwrap();
    let pending = json!({"entries":{"pending":{
        "uploadId":"pending","name":"pending.stl","size":3,"dev":root.dev(),"ino":root.ino(),
        "time":0,"state":"uploaded","job_id":null,"result":null
    }},"jobs":{}});
    crate::restore_journal::atomic(
        &dir,
        "web-uploads.json",
        &serde_json::to_vec(&pending).unwrap(),
    )
    .unwrap();
    let response = super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog,
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(value(response).await["message"], "restoreUploadsPending");
    assert_eq!(
        serde_json::from_reader::<_, Value>(dir.read("web-uploads.json").unwrap()).unwrap(),
        pending
    );
    assert_eq!(
        f.app.geometry.barrier.snapshot().state,
        crate::barrier::State::Open
    );
}

#[tokio::test]
async fn restore_startup_recovers_before_opening_missing_database_and_cleans_old_ledgers() {
    use crate::restore_journal::{Files, Phase, Record};
    for phase in [Phase::Prepared, Phase::OldMoved, Phase::Installed] {
        let mut f = Fixture::new(true);
        let config = f.app.config.clone();
        let auth = f.app.data.lock().unwrap().auth.clone();
        drop(Arc::get_mut(&mut f.app).unwrap().writer.take());
        let files = Files::open(&config).unwrap();
        let record = Record {
            id: "0123456789abcdef0123456789abcdef".into(),
            phase,
            db: None,
        };
        let new_path = f
            .dir
            .join("config/.restore-new-0123456789abcdef0123456789abcdef");
        let conn = db::connect(&new_path).unwrap();
        db::test_insert_minimal_file(&conn, f.dir.join("models/new.stl").to_str().unwrap(), None)
            .unwrap();
        drop(conn);
        files.save(&record).unwrap();
        files
            .db
            .rename(&files.db_name, ".bak-0123456789abcdef0123456789abcdef")
            .unwrap();
        if phase == Phase::Installed {
            files
                .db
                .rename(
                    ".restore-new-0123456789abcdef0123456789abcdef",
                    &files.db_name,
                )
                .unwrap();
            crate::restore_journal::atomic(
                &files.auth,
                "web-fsops.json",
                b"old ledger must not run on new DB",
            )
            .unwrap();
            crate::restore_journal::atomic(&files.auth, "web-uploads.json", b"old upload IDs")
                .unwrap();
        }
        let router = try_build_app(AppConfig {
            config: config.clone(),
            auth,
            clock: Arc::new(SystemClock),
        })
        .await
        .unwrap();
        let conn = db::open_read_only(&config.db_path).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            if phase == Phase::Installed { 1 } else { 0 }
        );
        assert!(!f.dir.join("config/web-restore.json").exists());
        crate::restore_journal::recover(&config).unwrap();
        drop((conn, router));
    }
}

#[tokio::test]
async fn restore_crash_injection_each_durable_phase_recovers_on_startup() {
    use crate::restore_journal::Phase;
    for crash in [Phase::Prepared, Phase::OldMoved, Phase::Installed] {
        let mut f = Fixture::new(true);
        let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
        let (files, mut record) = super::super::restore::prepare(&f.app, &catalog).unwrap();
        files.save(&record).unwrap();
        let error = super::super::restore::exchange(&f.app, &files, &mut record, |phase| {
            if phase == crash {
                Err(ErrorCode::RestoreFailed)
            } else {
                Ok(())
            }
        })
        .expect_err("injected interruption");
        assert_eq!(error, ErrorCode::RestoreFailed);
        assert!(f.dir.join("config/web-restore.json").exists());
        drop(Arc::get_mut(&mut f.app).unwrap().writer.take());
        let auth = f.app.data.lock().unwrap().auth.clone();
        let router = try_build_app(AppConfig {
            config: f.app.config.clone(),
            auth,
            clock: Arc::new(SystemClock),
        })
        .await
        .unwrap();
        let conn = db::open_read_only(&f.app.config.db_path).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            if crash == Phase::Installed { 1 } else { 0 }
        );
        assert!(!f.dir.join("config/web-restore.json").exists());
        drop((conn, router));
    }
}

/// KATALOG_DB names another catalog of the same folder at the start after the crash.
#[tokio::test]
async fn restore_interrupted_for_one_catalog_never_touches_another() {
    use crate::restore_journal::Phase;
    for crash in [Phase::Prepared, Phase::OldMoved, Phase::Installed] {
        let mut f = Fixture::new(true);
        let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
        let (files, mut record) = super::super::restore::prepare(&f.app, &catalog).unwrap();
        files.save(&record).unwrap();
        super::super::restore::exchange(&f.app, &files, &mut record, |phase| {
            if phase == crash {
                Err(ErrorCode::RestoreFailed)
            } else {
                Ok(())
            }
        })
        .expect_err("injected interruption");
        drop(Arc::get_mut(&mut f.app).unwrap().writer.take());
        let other = f.dir.join("config/other.db");
        let conn = db::connect(&other).unwrap();
        db::test_insert_minimal_file(&conn, "/models/kept.stl", None).unwrap();
        drop(conn);
        let before = std::fs::read(&other).unwrap();
        let start = |config: Config| {
            try_build_app(AppConfig {
                config,
                auth: f.app.data.lock().unwrap().auth.clone(),
                clock: Arc::new(SystemClock),
            })
        };
        let mut switched = f.app.config.clone();
        switched.db_path = other.clone();
        let result = start(switched).await;
        assert!(std::fs::read(&other).unwrap() == before, "{crash:?}: lost");
        assert!(result.unwrap_err().contains("catalog.db"));
        // The right name still finishes the job.
        drop(start(f.app.config.clone()).await.unwrap());
        let conn = db::open_read_only(&f.app.config.db_path).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            i64::from(crash == Phase::Installed)
        );
    }
}

#[tokio::test]
async fn restore_refuses_unrestorable_automatic_backup_before_exchange() {
    let f = Fixture::new(true);
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    f.app
        .writer
        .as_ref()
        .unwrap()
        .conn
        .lock()
        .unwrap()
        .execute_batch("CREATE VIEW unexpected_backup_view AS SELECT 1")
        .unwrap();
    let before = std::fs::read(&f.app.config.db_path).unwrap();
    let response = super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog,
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(value(response).await["message"], "restoreBackupInvalid");
    assert_eq!(std::fs::read(&f.app.config.db_path).unwrap(), before);
    assert_eq!(
        f.app.geometry.barrier.snapshot().state,
        crate::barrier::State::Open
    );
}

/// Preview and activation with the same bytes: `outside-link` lies outside the
/// catalog roots and points at the protected config directory. Only resolving the
/// path on the filesystem would reveal that, so activation accepting it like the
/// preview proves it was not resolved. The same link below a root is still
/// resolved, and both refuse it.
#[tokio::test]
async fn restore_activation_uses_the_preview_boundary_for_imported_paths() {
    let f = Fixture::new(true);
    std::os::unix::fs::symlink(f.dir.join("config"), f.dir.join("outside-link")).unwrap();
    std::os::unix::fs::symlink(f.dir.join("config"), f.dir.join("models/inside-link")).unwrap();
    let local =
        katalog_core::db::thingiverse::local_settings(&db::connect_in_memory().unwrap()).unwrap();
    let prepare = |catalog: &CheckedCatalog| {
        let mut output = std::fs::File::create(f.dir.join("prepared.db")).unwrap();
        catalog.prepare_to(
            &f.app.config,
            &local,
            &[],
            &db::connect_in_memory().unwrap(),
            &mut output,
        )
    };

    let outside = format!(
        "UPDATE files SET path = '{}', name = 'x.3mf'",
        f.dir.join("outside-link/x.3mf").display()
    );
    let (catalog, report) = stage(&f.app.config, &f.archive(&outside)).unwrap();
    assert_eq!(report.path_warnings.len(), 1);
    assert!(
        prepare(&catalog).is_ok(),
        "activation must match the preview"
    );

    let inside = format!(
        "UPDATE files SET path = '{}', name = 'x.3mf'",
        f.dir.join("models/inside-link/x.3mf").display()
    );
    assert!(stage(&f.app.config, &f.archive(&inside)).is_err());
    let (catalog, _) = stage(&f.app.config, &f.archive("")).unwrap();
    assert!(
        prepare(&catalog).is_ok(),
        "a normal backup is still prepared"
    );
}

#[tokio::test]
async fn late_preview_never_publishes_a_token() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let mut f = Fixture::new(true);
    Arc::get_mut(&mut f.app).unwrap().restore.preview_timeout = Duration::ZERO;
    let response = f.upload(f.archive("")).await;
    assert_eq!(response.status(), 408);
    let _slot = f.app.restore.slot.acquire().await.unwrap();
    assert!(f.app.restore.entries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn backup_relinks_web_trash_for_models_and_independent_attachments() {
    for model in [false, true] {
        let f = Fixture::new(true);
        let root = f.dir.join("models");
        let extra = root.join("x_extras/n.txt");
        std::fs::create_dir(extra.parent().unwrap()).unwrap();
        std::fs::write(&extra, b"notes").unwrap();
        std::fs::write(root.join("x.3mf"), b"model").unwrap();
        let sql = format!(
            "INSERT INTO companion_files(file_id,name,path,kind,size_bytes,added_at)
            VALUES(1,'n.txt','{}','text',5,'2026-01-01T00:00:00Z')",
            extra.display()
        );
        let (catalog, _) = stage(&f.app.config, &f.archive(&sql)).unwrap();
        let mut config = f.app.config.clone();
        config.file_ops = true;
        let writer = f.app.writer.as_ref().unwrap().conn.clone();
        {
            let conn = writer.lock().unwrap();
            db::test_insert_minimal_file(&conn, root.join("x.3mf").to_str().unwrap(), None)
                .unwrap();
            conn.execute_batch(&sql).unwrap();
        }
        let mut ops = crate::fileops_startup::prepare(&config, writer, None)
            .unwrap()
            .unwrap();
        if model {
            ops.delete_file(1).unwrap();
        } else {
            ops.trash_companion(1).unwrap();
        }
        drop(ops);
        assert!(!extra.exists());
        let response = super::super::restore::activate(
            f.app.clone(),
            f.session.clone(),
            catalog,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(response.status(), 200, "{}", value(response).await);
        let conn = db::open_read_write(&config.db_path).unwrap();
        let mut ops = crate::fileops_startup::prepare(&config, Arc::new(Mutex::new(conn)), None)
            .unwrap()
            .unwrap();
        if model {
            ops.restore_file(1).unwrap();
        } else {
            ops.restore_companion(1).unwrap();
        }
        assert_eq!(std::fs::read(extra).unwrap(), b"notes");
        assert_eq!(std::fs::read(root.join("x.3mf")).unwrap(), b"model");
    }
}

#[test]
fn trash_adoption_refuses_occupied_targets_aliases_and_other_roots() {
    let f = Fixture::new(true);
    let root = f.dir.join("models");
    let trash = root.join(katalog_core::fsops::TRASH);
    std::fs::create_dir(&trash).unwrap();
    let file = trash.join("1-abcdef01-x.3mf");
    std::fs::write(&file, "model").unwrap();
    let original = root.join("x.3mf");
    let eligible = |target: &Path| {
        eligible_trash(
            &f.app.config.file_roots,
            file.to_str().unwrap(),
            "1-",
            target.to_str().unwrap(),
        )
    };
    assert!(eligible(&original));
    assert!(!eligible(&f.dir.join("sources/x.3mf")));
    std::fs::hard_link(&file, root.join("alias")).unwrap();
    assert!(!eligible(&original));
    std::fs::remove_file(root.join("alias")).unwrap();
    std::fs::write(&original, "replacement").unwrap();
    assert!(!eligible(&original));
}

#[tokio::test]
async fn restore_empty_mount_refuses_before_exchange_but_allows_empty_backup() {
    let _guard = crate::password::PASSWORD_TEST_LOCK.lock().await;
    let f = Fixture::new(true);
    let root = f.dir.join("models");
    let path = root.join("live.3mf");
    let writer = &f.app.writer.as_ref().unwrap().conn;
    db::test_insert_minimal_file(&writer.lock().unwrap(), path.to_str().unwrap(), None).unwrap();
    let preview = value(f.upload(f.archive("")).await).await;
    let token = preview["token"].as_str().unwrap();
    std::fs::create_dir(root.join(katalog_core::fsops::TRASH)).unwrap();
    let activate = |catalog| {
        super::super::restore::activate(
            f.app.clone(),
            f.session.clone(),
            catalog,
            Duration::from_secs(2),
        )
    };
    let response = router(f.app.clone())
        .oneshot(f.request(
            "POST",
            super::super::restore::ROUTE,
            serde_json::to_vec(&json!({"token":token,"password":"restore-test-password"})).unwrap(),
            "",
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), 409);
    let body = value(response).await;
    assert_eq!(body["message"], "catalogRootNotMounted");
    assert_eq!(body["params"], json!(["models"]));
    let live = db::open_read_only(&f.app.config.db_path).unwrap();
    assert_eq!(
        db::list_issue_rows(&live).unwrap()[0].path,
        path.to_str().unwrap()
    );
    drop(live);
    let (empty, _) = stage(&f.app.config, &f.archive("DELETE FROM files")).unwrap();
    assert_eq!(activate(empty).await.status(), 200);
}

/// Restores a backup that lists `x.3mf` and `y.3mf` over a live catalog changed by `live`.
async fn restore_over(live: impl FnOnce(&Fixture, &rusqlite::Connection)) -> StatusCode {
    let f = Fixture::new(true);
    live(&f, &f.app.writer.as_ref().unwrap().conn.lock().unwrap());
    let y = f.dir.join("models/y.3mf");
    let sql = format!(
        "INSERT INTO files(name,path,file_type,file_size_bytes,content_hash,imported_at)
        SELECT 'y','{}',file_type,file_size_bytes,'y',imported_at FROM files",
        y.display()
    );
    let (catalog, _) = stage(&f.app.config, &f.archive(&sql)).unwrap();
    super::super::restore::activate(
        f.app.clone(),
        f.session.clone(),
        catalog,
        Duration::from_secs(2),
    )
    .await
    .status()
}

fn trashed(f: &Fixture, conn: &rusqlite::Connection, trash: Option<&Path>) {
    let path = f.dir.join("models/x.3mf");
    let id = db::test_insert_minimal_file(conn, path.to_str().unwrap(), None).unwrap();
    conn.execute(
        "UPDATE files SET deleted_at='2026-01-01T00:00:00Z', trash_path=?1 WHERE id=?2",
        rusqlite::params![trash.map(|p| p.to_str().unwrap()), id],
    )
    .unwrap();
}

#[tokio::test]
async fn restore_accepts_a_mounted_root_whose_models_are_only_in_the_trash() {
    let run = |present: bool| {
        restore_over(move |f, conn| {
            let dir = f.dir.join("models").join(katalog_core::fsops::TRASH);
            std::fs::create_dir(&dir).unwrap();
            let file = dir.join("1-abcdef01-x.3mf");
            if present {
                std::fs::write(&file, "model").unwrap();
            }
            trashed(f, conn, Some(&file));
        })
    };
    // `y` was deleted for good after the backup, so it stays active without a file.
    assert_eq!(run(true).await, 200);
    // The same catalog without the trashed file looks like an unmounted share.
    assert_eq!(run(false).await, 409);
}

#[tokio::test]
async fn restore_accepts_an_empty_root_after_its_entries_left_the_catalog() {
    assert_eq!(restore_over(|f, conn| trashed(f, conn, None)).await, 200);
}
