use super::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const VERSION: &str = "9.9.0";
const PLATFORM: &str = "linux-x86_64";

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/addons").join(name)).unwrap()
}

fn pubkey() -> String {
    String::from_utf8(fixture("test-key.pub")).unwrap().trim().to_string()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone)]
enum Reply {
    Body(Vec<u8>),
    /// Announces the full length but closes after this many bytes.
    Truncated(Vec<u8>, usize),
    Status(u16),
}

/// A small HTTP/1.1 server on 127.0.0.1 that answers from a table and counts requests.
struct TestServer {
    base: String,
    hits: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl TestServer {
    fn start(files: HashMap<String, Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (hits_t, stop_t) = (Arc::clone(&hits), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            while !stop_t.load(Ordering::Relaxed) {
                let Ok((stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                        break;
                    }
                }
                let path = first.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                hits_t.lock().unwrap().push(path.clone());
                let mut stream = stream;
                let reply = files.get(&path).cloned().unwrap_or(Reply::Status(404));
                let _ = match reply {
                    Reply::Body(body) => write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                        .and_then(|_| stream.write_all(&body)),
                    Reply::Truncated(body, keep) => write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                        .and_then(|_| stream.write_all(&body[..keep])),
                    Reply::Status(code) => write!(stream, "HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        Self { base, hits, stop, thread: Some(thread) }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn manifest_for(zip: &[u8], signature: &[u8], version: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "name": PACKAGE_NAME,
        "version": version,
        "platforms": { PLATFORM: {
            "file": package_file_name(VERSION, PLATFORM),
            "size": zip.len(),
            "sha256": sha256_hex(zip),
            "signature": String::from_utf8(signature.to_vec()).unwrap().trim(),
        }},
    }))
    .unwrap()
}

/// The release as it should be: listing plus the signed zip.
fn release(zip: Vec<u8>, signature: Vec<u8>) -> HashMap<String, Reply> {
    HashMap::from([
        (manifest_file_name(VERSION), Reply::Body(manifest_for(&zip, &signature, VERSION))),
        (package_file_name(VERSION, PLATFORM), Reply::Body(zip)),
    ])
}

fn good_release() -> HashMap<String, Reply> {
    release(fixture("ok.zip"), fixture("ok.zip.sig"))
}

struct Env {
    dir: PathBuf,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mfk-addon-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }
    /// Names in the addons folder, so tests can see that nothing was left behind.
    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn engine_ok(_: &Path) -> Result<String, AddonError> {
    Ok(VERSION.into())
}

fn run_install(env: &Env, base: &str, cancel: &AtomicBool) -> (Result<Installed, AddonError>, Vec<Phase>) {
    let key = pubkey();
    let request = InstallRequest { addons_dir: &env.dir, version: VERSION, platform: PLATFORM, pubkey: &key };
    let source = HttpSource::new(base).unwrap();
    let mut phases = Vec::new();
    let result = install(&request, &source, cancel, &mut |phase, _, _| {
        if phases.last() != Some(&phase) {
            phases.push(phase);
        }
    }, &engine_ok);
    (result, phases)
}

fn install_from(env: &Env, files: HashMap<String, Reply>) -> Result<Installed, AddonError> {
    let server = TestServer::start(files);
    run_install(env, &server.base, &AtomicBool::new(false)).0
}

#[test]
fn installs_checks_and_removes_the_add_on() {
    let env = Env::new("ok");
    assert_eq!(status(&env.dir, VERSION, PLATFORM).state, AddonState::NotInstalled);
    let server = TestServer::start(good_release());
    let (result, phases) = run_install(&env, &server.base, &AtomicBool::new(false));
    let installed = result.unwrap();
    assert_eq!(installed.version, VERSION);
    assert!(installed.size > 0);
    assert_eq!(phases, vec![Phase::Manifest, Phase::Download, Phase::Verify, Phase::Unpack, Phase::Check]);
    assert_eq!(*server.hits.lock().unwrap(), vec![manifest_file_name(VERSION), package_file_name(VERSION, PLATFORM)]);
    assert_eq!(env.entries(), vec![SPLITTER_DIR.to_string()], "no staging folder or zip is left behind");
    let found = status(&env.dir, VERSION, PLATFORM);
    assert_eq!((found.state, found.version.as_deref(), found.size), (AddonState::Installed, Some(VERSION), Some(installed.size)));
    let binary = engine_path(&env.dir, VERSION, PLATFORM).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&binary).unwrap().permissions().mode() & 0o777, 0o755);
    }
    assert_eq!(status(&env.dir, "10.0.0", PLATFORM).state, AddonState::UpdateAvailable);
    assert!(engine_path(&env.dir, "10.0.0", PLATFORM).is_err(), "an engine of another version is not started");

    remove(&env.dir).unwrap();
    assert_eq!(status(&env.dir, VERSION, PLATFORM).state, AddonState::NotInstalled);
    assert!(env.entries().is_empty());
    assert_eq!(remove(&env.dir), Err(AddonError::NotInstalled));
}

#[test]
fn a_wrong_signature_is_refused_and_installs_nothing() {
    let env = Env::new("wrong-sig");
    // A valid signature, but of another file.
    let result = install_from(&env, release(fixture("ok.zip"), fixture("wrong-version.zip.sig")));
    assert_eq!(result, Err(AddonError::SignatureInvalid));
    assert!(env.entries().is_empty(), "{:?}", env.entries());
}

#[test]
fn a_tampered_package_with_a_matching_listing_fails_the_signature() {
    let env = Env::new("tampered");
    let mut zip = fixture("ok.zip");
    let last = zip.len() - 30;
    zip[last] ^= 0x55;
    // The listing was tampered along with the file, so only the signature can notice.
    let result = install_from(&env, release(zip, fixture("ok.zip.sig")));
    assert_eq!(result, Err(AddonError::SignatureInvalid));
}

#[test]
fn a_package_signed_with_another_key_is_refused() {
    let signature = fixture("ok.zip.sig");
    assert_eq!(verify_signature(&fixture("ok.zip"), std::str::from_utf8(&signature).unwrap(), &pubkey()), Ok(()));
    // The key the app ships for its own updates did not make the test signature.
    let shipped: serde_json::Value = serde_json::from_slice(&fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json")).unwrap()).unwrap();
    let shipped_key = shipped["plugins"]["updater"]["pubkey"].as_str().unwrap();
    assert_eq!(verify_signature(&fixture("ok.zip"), std::str::from_utf8(&signature).unwrap(), shipped_key), Err(AddonError::SignatureInvalid));
    assert_eq!(verify_signature(b"x", "not base64!", &pubkey()), Err(AddonError::SignatureInvalid));
}

#[test]
fn a_hash_or_size_mismatch_is_reported_as_damaged() {
    let env = Env::new("hash");
    let zip = fixture("ok.zip");
    let mut manifest: serde_json::Value = serde_json::from_slice(&manifest_for(&zip, &fixture("ok.zip.sig"), VERSION)).unwrap();
    manifest["platforms"][PLATFORM]["sha256"] = serde_json::json!("0".repeat(64));
    let files = HashMap::from([
        (manifest_file_name(VERSION), Reply::Body(serde_json::to_vec(&manifest).unwrap())),
        (package_file_name(VERSION, PLATFORM), Reply::Body(zip.clone())),
    ]);
    assert_eq!(install_from(&env, files), Err(AddonError::Corrupt));

    // Listing promises fewer bytes than the server sends.
    manifest["platforms"][PLATFORM]["sha256"] = serde_json::json!(sha256_hex(&zip));
    manifest["platforms"][PLATFORM]["size"] = serde_json::json!(zip.len() - 1);
    let files = HashMap::from([
        (manifest_file_name(VERSION), Reply::Body(serde_json::to_vec(&manifest).unwrap())),
        (package_file_name(VERSION, PLATFORM), Reply::Body(zip)),
    ]);
    assert_eq!(install_from(&env, files), Err(AddonError::Corrupt));
    assert!(env.entries().is_empty());
}

#[test]
fn an_interrupted_download_installs_nothing() {
    let env = Env::new("truncated");
    let zip = fixture("ok.zip");
    let mut files = good_release();
    files.insert(package_file_name(VERSION, PLATFORM), Reply::Truncated(zip.clone(), zip.len() / 2));
    let result = install_from(&env, files);
    assert!(matches!(result, Err(AddonError::Download(None)) | Err(AddonError::Corrupt)), "{result:?}");
    assert!(env.entries().is_empty());
}

#[test]
fn a_wrong_version_is_refused_in_the_listing_in_the_package_and_from_the_engine() {
    let env = Env::new("version");
    let zip = fixture("ok.zip");
    let files = HashMap::from([(manifest_file_name(VERSION), Reply::Body(manifest_for(&zip, &fixture("ok.zip.sig"), "9.8.0")))]);
    assert_eq!(install_from(&env, files), Err(AddonError::VersionMismatch { found: "9.8.0".into(), expected: VERSION.into() }));

    // Signed correctly, but the package says it is another version.
    let result = install_from(&env, release(fixture("wrong-version.zip"), fixture("wrong-version.zip.sig")));
    assert_eq!(result, Err(AddonError::VersionMismatch { found: "9.8.0".into(), expected: VERSION.into() }));

    // The program itself reports another version.
    let server = TestServer::start(good_release());
    let key = pubkey();
    let request = InstallRequest { addons_dir: &env.dir, version: VERSION, platform: PLATFORM, pubkey: &key };
    let source = HttpSource::new(&server.base).unwrap();
    let result = install(&request, &source, &AtomicBool::new(false), &mut |_, _, _| {}, &|_| Ok("1.0.0".into()));
    assert_eq!(result, Err(AddonError::VersionMismatch { found: "1.0.0".into(), expected: VERSION.into() }));
    // A program that does not start is reported as such.
    let result = install(&request, &source, &AtomicBool::new(false), &mut |_, _, _| {}, &|_| Err(AddonError::EngineCheck("spawn".into())));
    assert_eq!(result, Err(AddonError::EngineCheck("spawn".into())));
    assert!(env.entries().is_empty());
}

#[test]
fn missing_files_and_server_errors_have_their_own_codes() {
    let env = Env::new("http");
    assert_eq!(install_from(&env, HashMap::new()), Err(AddonError::NotPublished));
    let files = HashMap::from([(manifest_file_name(VERSION), Reply::Status(503))]);
    assert_eq!(install_from(&env, files), Err(AddonError::Download(Some(503))));
    let mut files = good_release();
    files.remove(&package_file_name(VERSION, PLATFORM));
    assert_eq!(install_from(&env, files), Err(AddonError::NotPublished));
    let files = HashMap::from([(manifest_file_name(VERSION), Reply::Body(b"{not json".to_vec()))]);
    assert_eq!(install_from(&env, files), Err(AddonError::ManifestInvalid));
    let files = HashMap::from([(manifest_file_name(VERSION), Reply::Body(vec![b' '; MAX_MANIFEST_BYTES as usize + 1]))]);
    assert_eq!(install_from(&env, files), Err(AddonError::ManifestInvalid));
    // Nothing listens on a closed port.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    assert_eq!(run_install(&env, &base, &AtomicBool::new(false)).0, Err(AddonError::Download(None)));
}

#[test]
fn the_listing_cannot_redirect_the_file_or_announce_a_huge_package() {
    let manifest = |file: &str, size: u64| {
        serde_json::to_vec(&serde_json::json!({"name": PACKAGE_NAME, "version": VERSION,
            "platforms": {PLATFORM: {"file": file, "size": size, "sha256": "a".repeat(64), "signature": "x"}}})).unwrap()
    };
    let key = pubkey();
    let dir = PathBuf::from("/unused");
    let request = InstallRequest { addons_dir: &dir, version: VERSION, platform: PLATFORM, pubkey: &key };
    assert_eq!(parse_manifest(&manifest("../../evil.zip", 10), &request), Err(AddonError::ManifestInvalid));
    assert_eq!(parse_manifest(&manifest(&package_file_name(VERSION, PLATFORM), MAX_PACKAGE_BYTES + 1), &request), Err(AddonError::TooLarge));
    assert!(parse_manifest(&manifest(&package_file_name(VERSION, PLATFORM), 10), &request).is_ok());
    let other_platform = InstallRequest { platform: "windows-x86_64", ..request };
    assert_eq!(parse_manifest(&manifest(&package_file_name(VERSION, PLATFORM), 10), &other_platform), Err(AddonError::NotPublished));
}

#[test]
fn entries_outside_the_add_on_folder_are_refused() {
    let env = Env::new("traversal");
    let result = install_from(&env, release(fixture("traversal.zip"), fixture("traversal.zip.sig")));
    assert_eq!(result, Err(AddonError::Corrupt));
    assert!(env.entries().is_empty());
    assert!(!env.dir.parent().unwrap().join("evil.txt").exists());
}

#[test]
fn cancelling_stops_and_cleans_up() {
    let env = Env::new("cancel");
    let server = TestServer::start(good_release());
    let (result, _) = run_install(&env, &server.base, &AtomicBool::new(true));
    assert_eq!(result, Err(AddonError::Cancelled));
    assert!(env.entries().is_empty());
}

#[test]
fn a_failed_update_keeps_the_working_installation() {
    let env = Env::new("keep");
    install_from(&env, good_release()).unwrap();
    let before = fs::read(splitter_dir(&env.dir).join(INNER_MANIFEST)).unwrap();
    let result = install_from(&env, release(fixture("ok.zip"), fixture("traversal.zip.sig")));
    assert_eq!(result, Err(AddonError::SignatureInvalid));
    assert_eq!(fs::read(splitter_dir(&env.dir).join(INNER_MANIFEST)).unwrap(), before);
    assert_eq!(env.entries(), vec![SPLITTER_DIR.to_string()]);
    // Installing again replaces the folder in one step.
    install_from(&env, good_release()).unwrap();
    assert_eq!(env.entries(), vec![SPLITTER_DIR.to_string()]);
}

#[test]
fn leftovers_of_an_interrupted_run_are_cleaned_up() {
    let env = Env::new("leftovers");
    for name in [".staging-1-2", ".old-1-2", ".trash-1-2"] {
        fs::create_dir_all(env.dir.join(name).join("x")).unwrap();
    }
    fs::write(env.dir.join("unrelated.txt"), b"keep").unwrap();
    install_from(&env, good_release()).unwrap();
    assert_eq!(env.entries(), vec![SPLITTER_DIR.to_string(), "unrelated.txt".to_string()]);
}

#[test]
fn a_damaged_installation_is_reported_as_broken() {
    let env = Env::new("broken");
    install_from(&env, good_release()).unwrap();
    fs::remove_file(splitter_dir(&env.dir).join(binary_name(PLATFORM))).unwrap();
    assert_eq!(status(&env.dir, VERSION, PLATFORM).state, AddonState::Broken);
    assert_eq!(engine_path(&env.dir, VERSION, PLATFORM), Err(AddonError::NotInstalled));
    remove(&env.dir).unwrap();
}

struct FullDisk;

impl Write for FullDisk {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::StorageFull))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FixedSource(Vec<u8>);

impl Source for FixedSource {
    fn fetch(&self, _: &str, limit: u64, _: &AtomicBool, sink: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> Result<(), FetchError> {
        if self.0.len() as u64 > limit {
            return Err(FetchError::TooLong);
        }
        sink(&self.0).map_err(FetchError::Sink)
    }
}

#[test]
fn a_full_disk_is_named_as_such() {
    let zip = fixture("ok.zip");
    let entry = PlatformEntry { file: package_file_name(VERSION, PLATFORM), size: zip.len() as u64, sha256: sha256_hex(&zip), signature: String::new() };
    let result = download_to(&FixedSource(zip.clone()), &entry, &mut FullDisk, &AtomicBool::new(false), &mut |_, _, _| {});
    assert_eq!(result, Err(AddonError::DiskFull));
    // The real thing where the system offers it: /dev/full answers every write with ENOSPC.
    #[cfg(target_os = "linux")]
    {
        let mut full = fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        let result = download_to(&FixedSource(zip), &entry, &mut full, &AtomicBool::new(false), &mut |_, _, _| {});
        assert_eq!(result, Err(AddonError::DiskFull));
    }
    assert_eq!(write_error(&io::Error::from(io::ErrorKind::PermissionDenied)), AddonError::Write("PermissionDenied".into()));
}

#[test]
fn download_progress_counts_up_to_the_size() {
    let zip = fixture("ok.zip");
    let entry = PlatformEntry { file: package_file_name(VERSION, PLATFORM), size: zip.len() as u64, sha256: sha256_hex(&zip), signature: String::new() };
    let mut seen = Vec::new();
    let mut out = Vec::new();
    download_to(&FixedSource(zip.clone()), &entry, &mut out, &AtomicBool::new(false), &mut |phase, done, total| seen.push((phase, done, total))).unwrap();
    assert_eq!(out, zip);
    assert_eq!(seen.first(), Some(&(Phase::Download, 0, Some(zip.len() as u64))));
    assert_eq!(seen.last(), Some(&(Phase::Download, zip.len() as u64, Some(zip.len() as u64))));
}

#[test]
fn names_and_urls_follow_the_release_files() {
    assert_eq!(manifest_file_name("0.20.0"), "mf-splitter-engine-0.20.0.json");
    assert_eq!(package_file_name("0.20.0", "macos-universal"), "mf-splitter-engine-0.20.0-macos-universal.zip");
    assert_eq!(binary_name("windows-x86_64"), "mf-splitter-engine.exe");
    assert_eq!(binary_name("linux-x86_64"), "mf-splitter-engine");
    assert_eq!(release_base_url("0.20.0", false), "https://github.com/Bexxs75/3mf-katalog-manager/releases/download/v0.20.0");
    assert!(release_base_url("0.20.0-1", true).ends_with("/releases/download/preview"));
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(platform_key(), Some("linux-x86_64"));
    }
}

#[test]
fn the_engine_that_ships_with_the_app_is_found_next_to_the_executable_but_an_empty_placeholder_is_not() {
    let dir = std::env::temp_dir().join(format!("mfk-bundled-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let name = binary_name(PLATFORM);
    assert_eq!(bundled_engine_path(&dir, PLATFORM), Err(AddonError::NotInstalled));
    std::fs::write(dir.join(name), b"").unwrap();
    assert_eq!(bundled_engine_path(&dir, PLATFORM), Err(AddonError::NotInstalled), "a placeholder counts as missing");
    std::fs::write(dir.join(name), b"program").unwrap();
    assert_eq!(bundled_engine_path(&dir, PLATFORM), Ok(dir.join(name)));
    let _ = std::fs::remove_dir_all(&dir);
}
