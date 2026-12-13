//! Tauri commands for optional manufacturer picture packs ("Bilder-Pakete"): list what is
//! installed, look up what the project offers, install (from the project's release or from a
//! local file the user picks, with its `.sig`), remove, and read one picture by its id.
//!
//! Only the commands that say so touch the network, and only when the user asks (the "Look for
//! packs" and "Install" buttons). Nothing runs at start-up or in the background, no picture is
//! ever loaded from a manufacturer's server, and the interface never names a path: pictures are
//! found by id. The desktop container and the web build have no packs; there the commands refuse
//! with `imagePackUnavailable` (reading answers "nothing installed").
use super::runtime_environment::RuntimeEnvironment;
use super::*;
use image_pack::{IndexEntry, InstalledPack, PackError};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Manager;

#[derive(Default)]
pub struct ImagePacksState {
    running: AtomicBool,
}

impl From<PackError> for CmdError {
    fn from(error: PackError) -> Self {
        match error {
            PackError::Unavailable => CmdError::coded(ErrorCode::ImagePackUnavailable),
            PackError::NotPublished => CmdError::coded(ErrorCode::ImagePackNotPublished),
            PackError::Download(status) => CmdError::coded_with(ErrorCode::ImagePackDownloadFailed, [status.map(|s| s.to_string()).unwrap_or_default()]),
            PackError::ManifestInvalid => CmdError::coded(ErrorCode::ImagePackManifestInvalid),
            PackError::TooLarge => CmdError::coded(ErrorCode::ImagePackTooLarge),
            PackError::Corrupt => CmdError::coded(ErrorCode::ImagePackCorrupt),
            PackError::SignatureInvalid => CmdError::coded(ErrorCode::ImagePackSignatureInvalid),
            PackError::DiskFull => CmdError::coded(ErrorCode::ImagePackDiskFull),
            PackError::Write(kind) => CmdError::coded_with(ErrorCode::ImagePackWriteFailed, [kind]),
            PackError::NotInstalled => CmdError::coded(ErrorCode::ImagePackNotInstalled),
        }
    }
}

fn available(environment: &RuntimeEnvironment) -> Result<(), PackError> {
    if environment.container {
        return Err(PackError::Unavailable);
    }
    Ok(())
}

fn packs_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join(image_pack::DIR_NAME))
}

/// The packs' own public key (not the updater's); debug builds may override it for local tests.
fn pubkey() -> String {
    if cfg!(debug_assertions) {
        if let Some(key) = std::env::var(image_pack::PUBKEY_ENV).ok().filter(|k| !k.trim().is_empty()) {
            return key;
        }
    }
    image_pack::PACK_PUBKEY.to_string()
}

fn base_url() -> String {
    if cfg!(debug_assertions) {
        if let Some(url) = std::env::var(image_pack::BASE_URL_ENV).ok().filter(|u| !u.trim().is_empty()) {
            return url;
        }
    }
    image_pack::RELEASE_BASE_URL.to_string()
}

/// Clears the "running" flag however an install or removal ends.
struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn begin(state: &ImagePacksState) -> CmdResult<RunningGuard<'_>> {
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(CmdError::coded(ErrorCode::ImagePackBusy));
    }
    Ok(RunningGuard(&state.running))
}

/// The packs installed on this computer. Only looks at local files.
#[tauri::command(async)]
pub fn list_image_packs<R: tauri::Runtime>(app: tauri::AppHandle<R>, environment: State<'_, RuntimeEnvironment>) -> CmdResult<Vec<InstalledPack>> {
    if available(&environment).is_err() {
        return Ok(Vec::new());
    }
    Ok(image_pack::list_installed(&packs_dir(&app)?))
}

/// The packs the project offers: a network request, only on the user's click.
#[tauri::command]
pub async fn list_available_image_packs(environment: State<'_, RuntimeEnvironment>) -> CmdResult<Vec<IndexEntry>> {
    available(&environment)?;
    let offered = tauri::async_runtime::spawn_blocking(|| {
        let source = image_pack::HttpSource::new(&base_url())?;
        image_pack::available_packs(&source)
    })
    .await
    .map_err(|e| e.to_string())?;
    offered.map_err(|error| {
        log::warn!(target: "image-pack", "Bilder-Pakete: Liste nicht abrufbar: {error}");
        CmdError::from(error)
    })
}

#[tauri::command]
pub async fn install_image_pack<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, ImagePacksState>,
    environment: State<'_, RuntimeEnvironment>,
    pack_id: String,
) -> CmdResult<Vec<InstalledPack>> {
    available(&environment)?;
    let guard = begin(&state)?;
    let dir = packs_dir(&app)?;
    let key = pubkey();
    log::info!(target: "image-pack", "Bilder-Paket {pack_id}: Installation gestartet");
    let result = tauri::async_runtime::spawn_blocking(move || {
        let source = image_pack::HttpSource::new(&base_url())?;
        let installed = image_pack::install_from_source(&dir, &source, &pack_id, &key)?;
        log::info!(target: "image-pack", "Bilder-Paket {} {} installiert ({} Bytes)", installed.pack_id, installed.version, installed.size_bytes);
        Ok::<_, PackError>(image_pack::list_installed(&dir))
    })
    .await
    .map_err(|e| e.to_string())?;
    drop(guard);
    result.map_err(|error| {
        log::warn!(target: "image-pack", "Bilder-Paket: Installation fehlgeschlagen: {error}");
        CmdError::from(error)
    })
}

/// Installs a pack from a file on this computer ("Aus Datei installieren", e.g. when offline). The
/// file dialog opens here in the backend, so the path only ever comes from the user's pick; the
/// signature is read from `<file>.sig` next to it and checked exactly like a download's. `None`
/// when the dialog was closed without a choice. async, because a synchronous command runs on the
/// thread GTK needs for the dialog (deadlock).
#[tauri::command]
pub async fn install_image_pack_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, ImagePacksState>,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<Option<Vec<InstalledPack>>> {
    available(&environment)?;
    let guard = begin(&state)?;
    let dir = packs_dir(&app)?;
    let picked = app.dialog().file().add_filter("Bilder-Paket", &["zip"]).blocking_pick_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let installed = image_pack::install_from_file(&dir, &path, &pubkey())?;
        log::info!(target: "image-pack", "Bilder-Paket {} {} aus Datei installiert", installed.pack_id, installed.version);
        Ok::<_, PackError>(image_pack::list_installed(&dir))
    })
    .await
    .map_err(|e| e.to_string())?;
    drop(guard);
    result.map(Some).map_err(|error| {
        log::warn!(target: "image-pack", "Bilder-Paket aus Datei: Installation fehlgeschlagen: {error}");
        CmdError::from(error)
    })
}

#[tauri::command(async)]
pub fn remove_image_pack<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, ImagePacksState>,
    environment: State<'_, RuntimeEnvironment>,
    pack_id: String,
) -> CmdResult<Vec<InstalledPack>> {
    available(&environment)?;
    let _guard = begin(&state)?;
    let dir = packs_dir(&app)?;
    image_pack::remove(&dir, &pack_id).inspect_err(|e| log::warn!(target: "image-pack", "Bilder-Paket {pack_id}: Entfernen fehlgeschlagen: {e}"))?;
    log::info!(target: "image-pack", "Bilder-Paket {pack_id} entfernt");
    Ok(image_pack::list_installed(&dir))
}

/// One picture of an installed pack as a `data:` URL, found by its id only. An unknown id or a
/// picture that no longer matches its manifest is an error; the interface then shows the symbol.
#[tauri::command(async)]
pub fn image_pack_image<R: tauri::Runtime>(app: tauri::AppHandle<R>, environment: State<'_, RuntimeEnvironment>, image_id: String) -> CmdResult<String> {
    available(&environment).map_err(|_| CmdError::coded(ErrorCode::ImagePackNotInstalled))?;
    let image = image_pack::read_image(&packs_dir(&app)?, &image_id)?;
    Ok(image_pack::data_url(&image.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_error_has_a_registered_code() {
        let cases = [
            (PackError::Unavailable, "imagePackUnavailable"),
            (PackError::NotPublished, "imagePackNotPublished"),
            (PackError::Download(Some(503)), "imagePackDownloadFailed"),
            (PackError::Download(None), "imagePackDownloadFailed"),
            (PackError::ManifestInvalid, "imagePackManifestInvalid"),
            (PackError::TooLarge, "imagePackTooLarge"),
            (PackError::Corrupt, "imagePackCorrupt"),
            (PackError::SignatureInvalid, "imagePackSignatureInvalid"),
            (PackError::DiskFull, "imagePackDiskFull"),
            (PackError::Write("Other".into()), "imagePackWriteFailed"),
            (PackError::NotInstalled, "imagePackNotInstalled"),
        ];
        for (error, code) in cases {
            let cmd = CmdError::from(error);
            assert_eq!(cmd.message, code);
            assert!(cmd.expected);
        }
        assert!(CmdError::from(PackError::Download(Some(503))).is(ErrorCode::ImagePackDownloadFailed, &["503"]));
    }

    #[test]
    fn the_container_has_no_packs() {
        assert_eq!(available(&RuntimeEnvironment { container: true }), Err(PackError::Unavailable));
        assert_eq!(available(&RuntimeEnvironment { container: false }), Ok(()));
    }

    #[test]
    fn a_second_install_while_one_runs_is_busy() {
        let state = ImagePacksState::default();
        let first = begin(&state).unwrap();
        assert!(begin(&state).err().unwrap().is(ErrorCode::ImagePackBusy, &[]));
        drop(first);
        assert!(begin(&state).is_ok());
    }
}
