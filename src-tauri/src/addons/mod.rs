//! Add-on packages: the model splitter engine, downloaded on request from the
//! same release as the app, checked with the updater key and kept in the app's
//! data folder.
//!
//! Nothing here runs unless the user asks for it: no check at start-up, no
//! request in the background. Without the add-on the catalog behaves exactly as
//! before; the only trace is the entry in the settings.
//!
//! Release files (see `tools/release_assets.py splitter-package`/`splitter-manifest`):
//! * `mf-splitter-engine-<version>.json`: size, SHA-256 and signature per platform,
//! * `mf-splitter-engine-<version>-<platform>.zip`: `addon.json`, the program, `LICENSE`.
//!
//! The listing is not signed, the zip is: size and hash only catch a broken
//! download early with a clear message, the signature is what makes the package
//! trustworthy. Its version is taken from `addon.json` inside the signed zip,
//! because a signature made by `tauri signer sign` does not record one.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const PACKAGE_NAME: &str = "mf-splitter-engine";
/// Folder of the installed splitter inside `<app data>/addons`.
pub const SPLITTER_DIR: &str = "model-splitter";
/// Debug builds only: where to download from instead of the release (local tests).
pub const BASE_URL_ENV: &str = "MFK_ADDON_BASE_URL";

const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;
const INNER_MANIFEST: &str = "addon.json";

/// Release asset key of the running platform, or `None` where no package exists.
pub fn platform_key() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(target_os = "macos") {
        Some("macos-universal")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else {
        None
    }
}

pub fn binary_name(platform: &str) -> &'static str {
    if platform.starts_with("windows") { "mf-splitter-engine.exe" } else { "mf-splitter-engine" }
}

pub fn manifest_file_name(version: &str) -> String {
    format!("{PACKAGE_NAME}-{version}.json")
}

pub fn package_file_name(version: &str, platform: &str) -> String {
    format!("{PACKAGE_NAME}-{version}-{platform}.zip")
}

/// Download folder of the release the running app belongs to. Test versions
/// live in the rolling `preview` release.
pub fn release_base_url(version: &str, preview: bool) -> String {
    if preview {
        "https://github.com/Bexxs75/3mf-katalog-manager/releases/download/preview".into()
    } else {
        format!("https://github.com/Bexxs75/3mf-katalog-manager/releases/download/v{version}")
    }
}

pub fn splitter_dir(addons_dir: &Path) -> PathBuf {
    addons_dir.join(SPLITTER_DIR)
}

#[derive(Debug, PartialEq, Eq)]
pub enum AddonError {
    /// No package for this platform or this kind of installation.
    Unavailable,
    /// The release has no splitter files (yet) for this version.
    NotPublished,
    /// Network or HTTP failure; the HTTP status when there was one.
    Download(Option<u16>),
    ManifestInvalid,
    VersionMismatch { found: String, expected: String },
    TooLarge,
    /// Size or hash do not match the listing, or the archive cannot be read.
    Corrupt,
    SignatureInvalid,
    DiskFull,
    /// Any other file system failure; the OS error kind.
    Write(String),
    Cancelled,
    /// The unpacked program did not start or did not answer as expected.
    EngineCheck(String),
    NotInstalled,
}

impl std::fmt::Display for AddonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

fn write_error(e: &io::Error) -> AddonError {
    // ENOSPC (28) on Unix, ERROR_DISK_FULL (112) and ERROR_HANDLE_DISK_FULL (39) on Windows.
    let disk_full = e.kind() == io::ErrorKind::StorageFull
        || e.kind() == io::ErrorKind::QuotaExceeded
        || matches!(e.raw_os_error(), Some(28) if cfg!(unix))
        || matches!(e.raw_os_error(), Some(112 | 39) if cfg!(windows));
    if disk_full { AddonError::DiskFull } else { AddonError::Write(format!("{:?}", e.kind())) }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub name: String,
    pub version: String,
    pub platforms: std::collections::BTreeMap<String, PlatformEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformEntry {
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// Content of the `.zip.sig` file `tauri signer sign` wrote (base64).
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InnerManifest {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub binary: String,
}

#[derive(Debug)]
pub enum FetchError {
    NotFound,
    Status(u16),
    Transport,
    /// The body is longer than the caller allowed.
    TooLong,
    Cancelled,
    /// Writing what was received failed.
    Sink(io::Error),
}

/// Where packages come from. The release is one source; tests serve fixtures.
pub trait Source: Send + Sync {
    /// Streams the file `name` into `sink`, at most `limit` bytes.
    fn fetch(&self, name: &str, limit: u64, cancel: &AtomicBool, sink: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> Result<(), FetchError>;
}

pub struct HttpSource {
    base: String,
    client: reqwest::blocking::Client,
}

impl HttpSource {
    pub fn new(base: &str) -> Result<Self, AddonError> {
        // The blocking client only knows a total timeout (a per-read one needs
        // an async timer it does not have here). Generous, because the package
        // may be large and the line slow; the user can cancel any time.
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30 * 60))
            .user_agent(concat!("3MF-Katalog-Manager/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AddonError::Download(None))?;
        Ok(Self { base: base.trim_end_matches('/').to_string(), client })
    }
}

impl Source for HttpSource {
    fn fetch(&self, name: &str, limit: u64, cancel: &AtomicBool, sink: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> Result<(), FetchError> {
        let mut response = self.client.get(format!("{}/{name}", self.base)).send().map_err(|_| FetchError::Transport)?;
        let status = response.status();
        if status.as_u16() == 404 {
            return Err(FetchError::NotFound);
        }
        if !status.is_success() {
            return Err(FetchError::Status(status.as_u16()));
        }
        if response.content_length().is_some_and(|length| length > limit) {
            return Err(FetchError::TooLong);
        }
        let mut buffer = vec![0u8; 64 * 1024];
        let mut received = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(FetchError::Cancelled);
            }
            let read = match response.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(FetchError::Transport),
            };
            received += read as u64;
            if received > limit {
                return Err(FetchError::TooLong);
            }
            sink(&buffer[..read]).map_err(FetchError::Sink)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Manifest,
    Download,
    Verify,
    Unpack,
    Check,
}

pub struct InstallRequest<'a> {
    pub addons_dir: &'a Path,
    pub version: &'a str,
    pub platform: &'a str,
    /// The updater's public key as written in `tauri.conf.json` (base64).
    pub pubkey: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub version: String,
    pub size: u64,
}

/// Removes the temporary folder of an install attempt however it ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn unique_name(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!(".{prefix}-{}-{nanos}", std::process::id())
}

/// Leftovers of an interrupted install or removal (app killed in between).
fn clean_leftovers(addons_dir: &Path) {
    let Ok(entries) = fs::read_dir(addons_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if [".staging-", ".old-", ".trash-"].iter().any(|prefix| name.starts_with(prefix)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn parse_manifest(bytes: &[u8], request: &InstallRequest<'_>) -> Result<PlatformEntry, AddonError> {
    let manifest: ReleaseManifest = serde_json::from_slice(bytes).map_err(|_| AddonError::ManifestInvalid)?;
    if manifest.name != PACKAGE_NAME {
        return Err(AddonError::ManifestInvalid);
    }
    if manifest.version != request.version {
        return Err(AddonError::VersionMismatch { found: manifest.version, expected: request.version.into() });
    }
    let entry = manifest.platforms.get(request.platform).cloned().ok_or(AddonError::NotPublished)?;
    // The listing decides nothing about where the file comes from or is stored.
    if entry.file != package_file_name(request.version, request.platform) {
        return Err(AddonError::ManifestInvalid);
    }
    if entry.sha256.len() != 64 || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AddonError::ManifestInvalid);
    }
    if entry.size == 0 {
        return Err(AddonError::ManifestInvalid);
    }
    if entry.size > MAX_PACKAGE_BYTES {
        return Err(AddonError::TooLarge);
    }
    Ok(entry)
}

fn fetch_error(e: FetchError, too_long: AddonError) -> AddonError {
    match e {
        FetchError::NotFound => AddonError::NotPublished,
        FetchError::Status(status) => AddonError::Download(Some(status)),
        FetchError::Transport => AddonError::Download(None),
        FetchError::TooLong => too_long,
        FetchError::Cancelled => AddonError::Cancelled,
        FetchError::Sink(e) => write_error(&e),
    }
}

/// Streams the package into `writer`, checking size and hash on the way.
pub fn download_to(
    source: &dyn Source,
    entry: &PlatformEntry,
    writer: &mut dyn Write,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Phase, u64, Option<u64>),
) -> Result<(), AddonError> {
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    progress(Phase::Download, 0, Some(entry.size));
    source
        .fetch(&entry.file, entry.size, cancel, &mut |chunk| {
            writer.write_all(chunk)?;
            hasher.update(chunk);
            received += chunk.len() as u64;
            progress(Phase::Download, received, Some(entry.size));
            Ok(())
        })
        .map_err(|e| fetch_error(e, AddonError::Corrupt))?;
    writer.flush().map_err(|e| write_error(&e))?;
    if received != entry.size {
        return Err(AddonError::Corrupt);
    }
    let digest: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !digest.eq_ignore_ascii_case(&entry.sha256) {
        return Err(AddonError::Corrupt);
    }
    Ok(())
}

/// The updater's check, applied to the add-on: minisign over the exact bytes,
/// with the key the app ships for its own updates.
pub fn verify_signature(data: &[u8], signature_b64: &str, pubkey_b64: &str) -> Result<(), AddonError> {
    use base64::Engine;
    let decode = |text: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    };
    let key_text = decode(pubkey_b64).ok_or(AddonError::SignatureInvalid)?;
    let key = minisign_verify::PublicKey::decode(&key_text).map_err(|_| AddonError::SignatureInvalid)?;
    let signature_text = decode(signature_b64).ok_or(AddonError::SignatureInvalid)?;
    let signature = minisign_verify::Signature::decode(&signature_text).map_err(|_| AddonError::SignatureInvalid)?;
    key.verify(data, &signature, true).map_err(|_| AddonError::SignatureInvalid)
}

fn allowed_entry(name: &str, binary: &str) -> bool {
    name == INNER_MANIFEST || name == binary || name.starts_with("LICENSE") || name.starts_with("THIRD-PARTY")
}

/// Unpacks the verified archive into `target`; only plain files at the top level.
fn unpack(zip_path: &Path, target: &Path, platform: &str, cancel: &AtomicBool) -> Result<InnerManifest, AddonError> {
    let file = File::open(zip_path).map_err(|e| write_error(&e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| AddonError::Corrupt)?;
    let binary = binary_name(platform);
    fs::create_dir_all(target).map_err(|e| write_error(&e))?;
    let mut total = 0u64;
    for index in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(AddonError::Cancelled);
        }
        let mut entry = archive.by_index(index).map_err(|_| AddonError::Corrupt)?;
        let name = entry
            .enclosed_name()
            .filter(|path| path.components().count() == 1)
            .and_then(|path| path.to_str().map(str::to_string))
            .ok_or(AddonError::Corrupt)?;
        if entry.is_dir() || !allowed_entry(&name, binary) {
            return Err(AddonError::Corrupt);
        }
        let path = target.join(&name);
        let mut out = File::create(&path).map_err(|e| write_error(&e))?;
        // Counted while copying: the sizes in the archive header can lie.
        let limit = MAX_UNPACKED_BYTES.saturating_sub(total);
        let copied = io::copy(&mut (&mut entry).take(limit + 1), &mut out).map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData { AddonError::Corrupt } else { write_error(&e) }
        })?;
        if copied > limit {
            return Err(AddonError::TooLarge);
        }
        total += copied;
        out.sync_all().map_err(|e| write_error(&e))?;
        #[cfg(unix)]
        if name == binary {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| write_error(&e))?;
        }
    }
    let inner: InnerManifest = fs::read(target.join(INNER_MANIFEST))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or(AddonError::ManifestInvalid)?;
    if inner.name != PACKAGE_NAME || inner.binary != binary || inner.platform != platform {
        return Err(AddonError::ManifestInvalid);
    }
    if !target.join(binary).is_file() {
        return Err(AddonError::Corrupt);
    }
    Ok(inner)
}

pub fn dir_size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| match entry.metadata() {
                    Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
                    Ok(meta) => meta.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Downloads, verifies, unpacks, test-starts and finally swaps in the add-on.
/// Until the last step nothing visible changes: a failure at any point leaves
/// the previous installation (or none) exactly as it was.
pub fn install(
    request: &InstallRequest<'_>,
    source: &dyn Source,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Phase, u64, Option<u64>),
    check_engine: &dyn Fn(&Path) -> Result<String, AddonError>,
) -> Result<Installed, AddonError> {
    fs::create_dir_all(request.addons_dir).map_err(|e| write_error(&e))?;
    clean_leftovers(request.addons_dir);

    progress(Phase::Manifest, 0, None);
    let mut manifest = Vec::new();
    source
        .fetch(&manifest_file_name(request.version), MAX_MANIFEST_BYTES, cancel, &mut |chunk| {
            manifest.extend_from_slice(chunk);
            Ok(())
        })
        .map_err(|e| fetch_error(e, AddonError::ManifestInvalid))?;
    let entry = parse_manifest(&manifest, request)?;

    let scratch = Scratch(request.addons_dir.join(unique_name("staging")));
    fs::create_dir_all(&scratch.0).map_err(|e| write_error(&e))?;
    let zip_path = scratch.0.join("package.zip");
    {
        let mut file = File::create(&zip_path).map_err(|e| write_error(&e))?;
        download_to(source, &entry, &mut file, cancel, progress)?;
        file.sync_all().map_err(|e| write_error(&e))?;
    }

    progress(Phase::Verify, 0, None);
    let data = fs::read(&zip_path).map_err(|e| write_error(&e))?;
    verify_signature(&data, &entry.signature, request.pubkey)?;
    drop(data);

    progress(Phase::Unpack, 0, None);
    let staged = scratch.0.join(SPLITTER_DIR);
    let inner = unpack(&zip_path, &staged, request.platform, cancel)?;
    if inner.version != request.version {
        return Err(AddonError::VersionMismatch { found: inner.version, expected: request.version.into() });
    }
    let _ = fs::remove_file(&zip_path);

    if cancel.load(Ordering::Relaxed) {
        return Err(AddonError::Cancelled);
    }
    progress(Phase::Check, 0, None);
    let reported = check_engine(&staged.join(binary_name(request.platform)))?;
    if reported != request.version {
        return Err(AddonError::VersionMismatch { found: reported, expected: request.version.into() });
    }
    // Past this point the install is no longer cancelled: the swap is quick and
    // stopping halfway would be the only way to leave a mixed state.
    let target = splitter_dir(request.addons_dir);
    let old = request.addons_dir.join(unique_name("old"));
    let had_old = target.exists();
    if had_old {
        fs::rename(&target, &old).map_err(|e| write_error(&e))?;
    }
    if let Err(e) = fs::rename(&staged, &target) {
        if had_old {
            let _ = fs::rename(&old, &target);
        }
        return Err(write_error(&e));
    }
    if had_old {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(Installed { version: inner.version, size: dir_size(&target) })
}

/// Removes the add-on. The folder is renamed first, so a failure while
/// deleting never leaves a half-removed add-on that still looks installed.
pub fn remove(addons_dir: &Path) -> Result<(), AddonError> {
    let target = splitter_dir(addons_dir);
    if !target.exists() {
        return Err(AddonError::NotInstalled);
    }
    let trash = addons_dir.join(unique_name("trash"));
    fs::rename(&target, &trash).map_err(|e| write_error(&e))?;
    // A leftover is cleaned up before the next install.
    let _ = fs::remove_dir_all(&trash);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AddonState {
    NotInstalled,
    Installed,
    /// Installed, but for another app version: the protocol may differ, so
    /// the catalog offers to install the matching one and does not start it.
    UpdateAvailable,
    /// The folder exists but its content is unusable.
    Broken,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub state: AddonState,
    pub version: Option<String>,
    pub size: Option<u64>,
}

/// Looks at the installed files only; never touches the network.
pub fn status(addons_dir: &Path, app_version: &str, platform: &str) -> Status {
    let target = splitter_dir(addons_dir);
    if !target.exists() {
        return Status { state: AddonState::NotInstalled, version: None, size: None };
    }
    let size = Some(dir_size(&target));
    let inner: Option<InnerManifest> = fs::read(target.join(INNER_MANIFEST)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    match inner {
        Some(inner) if inner.platform == platform && target.join(binary_name(platform)).is_file() => {
            let state = if inner.version == app_version { AddonState::Installed } else { AddonState::UpdateAvailable };
            Status { state, version: Some(inner.version), size }
        }
        _ => Status { state: AddonState::Broken, version: None, size },
    }
}

/// Environment variable that points at an engine program (tests, development builds).
pub const ENGINE_ENV: &str = "MFK_SPLITTER_ENGINE";

/// The engine program that ships inside the app: the bundler puts the sidecar next to the
/// main program. An empty file is the placeholder of a development build and counts as missing.
pub fn bundled_engine_path(exe_dir: &Path, platform: &str) -> Result<PathBuf, AddonError> {
    let path = exe_dir.join(binary_name(platform));
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => Ok(path),
        _ => Err(AddonError::NotInstalled),
    }
}

/// Path of the program of a usable installation.
pub fn engine_path(addons_dir: &Path, app_version: &str, platform: &str) -> Result<PathBuf, AddonError> {
    match status(addons_dir, app_version, platform).state {
        AddonState::Installed => Ok(splitter_dir(addons_dir).join(binary_name(platform))),
        AddonState::UpdateAvailable => Err(AddonError::VersionMismatch { found: String::new(), expected: app_version.into() }),
        _ => Err(AddonError::NotInstalled),
    }
}

#[cfg(test)]
mod tests;
