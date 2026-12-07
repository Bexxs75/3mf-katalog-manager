//! Checking, installing, listing, removing and reading picture packs.
//!
//! An install changes nothing visible until the very last rename: everything is validated in
//! memory first, written into a staging folder next to the target and swapped in with one
//! rename. A failure at any point leaves the previous installation (or none) as it was.

use crate::manifest::{
    self, file_name_ok, image_id_ok, pack_id_ok, webp_size, Manifest, MANIFEST_NAME, MAX_IMAGES, MAX_IMAGE_BYTES, MAX_LONG_EDGE,
    MAX_MANIFEST_BYTES, MAX_PACKAGE_BYTES, MAX_UNPACKED_BYTES,
};
use crate::{write_error, PackError};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

/// One installed picture as the interface may see it. No path: pictures are only read by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledImage {
    pub image_id: String,
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPack {
    pub pack_id: String,
    pub version: String,
    pub vendor: String,
    pub credit_line: String,
    pub permission_text: String,
    pub permission_date: String,
    pub terms_url: Option<String>,
    pub source_url: String,
    pub size_bytes: u64,
    pub images: Vec<InstalledImage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageData {
    pub bytes: Vec<u8>,
}

/// `data:image/webp;base64,...`
pub fn data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    format!("data:image/webp;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The updater's check, applied to a pack: minisign over the exact bytes with the key the app
/// ships for its own updates (`signature_b64` is the content of the `.sig` file, `pubkey_b64` the
/// key as written in `tauri.conf.json`).
pub fn verify_signature(data: &[u8], signature_b64: &str, pubkey_b64: &str) -> Result<(), PackError> {
    use base64::Engine;
    let decode = |text: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    };
    let key_text = decode(pubkey_b64).ok_or(PackError::SignatureInvalid)?;
    let key = minisign_verify::PublicKey::decode(&key_text).map_err(|_| PackError::SignatureInvalid)?;
    let signature_text = decode(signature_b64).ok_or(PackError::SignatureInvalid)?;
    let signature = minisign_verify::Signature::decode(&signature_text).map_err(|_| PackError::SignatureInvalid)?;
    key.verify(data, &signature, true).map_err(|_| PackError::SignatureInvalid)
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads at most `limit` bytes of an entry; more means the header lied about its size.
fn read_limited(entry: &mut impl Read, limit: u64) -> Result<Vec<u8>, PackError> {
    let mut out = Vec::new();
    entry.take(limit + 1).read_to_end(&mut out).map_err(|_| PackError::Corrupt)?;
    if out.len() as u64 > limit {
        return Err(PackError::TooLarge);
    }
    Ok(out)
}

/// Everything in the archive, read into memory under the limits: flat names only, plain files,
/// no duplicates, bounded count and bounded total size.
fn read_archive(data: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, PackError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| PackError::Corrupt)?;
    if archive.len() > MAX_IMAGES + 1 {
        return Err(PackError::TooLarge);
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| PackError::Corrupt)?;
        let name = entry.name().map(|n| n.into_owned()).map_err(|_| PackError::ManifestInvalid)?;
        let allowed_name = name == MANIFEST_NAME || file_name_ok(&name);
        // Directories, links and every name with a separator, drive letter or `..` are refused.
        let is_link = entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000);
        if !allowed_name || entry.is_dir() || is_link {
            return Err(PackError::ManifestInvalid);
        }
        let limit = if name == MANIFEST_NAME { MAX_MANIFEST_BYTES } else { MAX_IMAGE_BYTES };
        let content = read_limited(&mut entry, limit.min(MAX_UNPACKED_BYTES - total))?;
        total += content.len() as u64;
        if files.insert(name, content).is_some() {
            return Err(PackError::ManifestInvalid);
        }
    }
    Ok(files)
}

/// Validates a whole pack in memory and returns its manifest, the exact manifest bytes and the
/// pictures by file name. Nothing touches the disk.
/// A validated pack: manifest, its exact bytes and the pictures by file name.
pub(crate) type Validated = (Manifest, Vec<u8>, BTreeMap<String, Vec<u8>>);

pub(crate) fn validate_pack(data: &[u8]) -> Result<Validated, PackError> {
    if data.len() as u64 > MAX_PACKAGE_BYTES {
        return Err(PackError::TooLarge);
    }
    let mut files = read_archive(data)?;
    let manifest_bytes = files.remove(MANIFEST_NAME).ok_or(PackError::ManifestInvalid)?;
    let manifest = manifest::parse(&manifest_bytes)?;
    // The archive holds exactly the listed pictures.
    let listed: HashSet<&str> = manifest.images.iter().map(|i| i.file.as_str()).collect();
    if files.len() != listed.len() || files.keys().any(|name| !listed.contains(name.as_str())) {
        return Err(PackError::ManifestInvalid);
    }
    for image in &manifest.images {
        let bytes = &files[&image.file];
        let (width, height) = webp_size(bytes).ok_or(PackError::ManifestInvalid)?;
        if (width, height) != (image.width, image.height) || width.max(height) > MAX_LONG_EDGE {
            return Err(PackError::ManifestInvalid);
        }
        if sha256_hex(bytes) != image.sha256 {
            return Err(PackError::Corrupt);
        }
    }
    Ok((manifest, manifest_bytes, files))
}

/// Verifies the signature of `data`, then installs it.
pub fn install_signed(root: &Path, data: &[u8], signature_b64: &str, pubkey_b64: &str) -> Result<InstalledPack, PackError> {
    install_signed_expecting(root, data, signature_b64, pubkey_b64, None)
}

/// Like [`install_signed`], and refuses (before anything is written) a pack whose signed manifest
/// is not the given `(pack id, version)`.
pub fn install_signed_expecting(root: &Path, data: &[u8], signature_b64: &str, pubkey_b64: &str, expect: Option<(&str, &str)>) -> Result<InstalledPack, PackError> {
    if data.len() as u64 > MAX_PACKAGE_BYTES {
        return Err(PackError::TooLarge);
    }
    verify_signature(data, signature_b64, pubkey_b64)?;
    install_verified(root, data, expect, &|_| Ok(()))
}

/// Installs the archive in `path` with its signature from `<path>.sig` (the `.sig` file the
/// release signing writes). The same checks as for a download: there is no unsigned way in.
pub fn install_from_file(root: &Path, path: &Path, pubkey_b64: &str) -> Result<InstalledPack, PackError> {
    let meta = fs::metadata(path).map_err(|e| write_error(&e))?;
    if !meta.is_file() {
        return Err(PackError::Corrupt);
    }
    if meta.len() > MAX_PACKAGE_BYTES {
        return Err(PackError::TooLarge);
    }
    let mut sig_name = path.as_os_str().to_owned();
    sig_name.push(".sig");
    let signature = fs::read_to_string(PathBuf::from(sig_name)).map_err(|_| PackError::SignatureInvalid)?;
    let data = fs::read(path).map_err(|e| write_error(&e))?;
    install_signed(root, &data, &signature, pubkey_b64)
}

fn unique_name(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!(".{prefix}-{}-{nanos}", std::process::id())
}

/// Removes the temporary folder of an install attempt however it ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Leftovers of an interrupted install or removal (app killed in between).
fn clean_leftovers(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if [".staging-", ".old-", ".trash-"].iter().any(|prefix| name.starts_with(prefix)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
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

/// Validates, stages and swaps in a pack whose signature was checked. `before_write` is called
/// with the number of files written so far before each file (a test seam for write failures).
pub(crate) fn install_verified(
    root: &Path,
    data: &[u8],
    expect: Option<(&str, &str)>,
    before_write: &dyn Fn(usize) -> io::Result<()>,
) -> Result<InstalledPack, PackError> {
    let (manifest, manifest_bytes, files) = validate_pack(data)?;
    if expect.is_some_and(|(id, version)| manifest.pack_id != id || manifest.version != version) {
        return Err(PackError::ManifestInvalid);
    }
    fs::create_dir_all(root).map_err(|e| write_error(&e))?;
    clean_leftovers(root);

    let scratch = Scratch(root.join(unique_name("staging")));
    let staged = scratch.0.join(&manifest.pack_id);
    fs::create_dir_all(&staged).map_err(|e| write_error(&e))?;
    let mut written = 0usize;
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), PackError> {
        before_write(written).map_err(|e| write_error(&e))?;
        let mut file = File::create(staged.join(name)).map_err(|e| write_error(&e))?;
        file.write_all(bytes).map_err(|e| write_error(&e))?;
        file.sync_all().map_err(|e| write_error(&e))?;
        written += 1;
        Ok(())
    };
    for (name, bytes) in &files {
        put(name, bytes)?;
    }
    // The manifest goes last: a folder without it is never taken for a pack.
    put(MANIFEST_NAME, &manifest_bytes)?;

    let target = root.join(&manifest.pack_id);
    let old = root.join(unique_name("old"));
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
    Ok(describe(&manifest, dir_size(&target)))
}

fn describe(m: &Manifest, size_bytes: u64) -> InstalledPack {
    InstalledPack {
        pack_id: m.pack_id.clone(),
        version: m.version.clone(),
        vendor: m.vendor.clone(),
        credit_line: m.credit_line.clone(),
        permission_text: m.permission.text.clone(),
        permission_date: m.permission.date.clone(),
        terms_url: m.permission.terms_url.clone(),
        source_url: m.source_url.clone(),
        size_bytes,
        images: m
            .images
            .iter()
            .map(|i| InstalledImage { image_id: i.image_id.clone(), source: i.source.clone(), width: i.width, height: i.height, models: i.models.clone() })
            .collect(),
    }
}

/// The manifest of an installed pack, checked again; `None` for anything that is not a valid pack folder.
fn load_manifest(root: &Path, pack_id: &str) -> Option<Manifest> {
    if !pack_id_ok(pack_id) {
        return None;
    }
    let file = File::open(root.join(pack_id).join(MANIFEST_NAME)).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes).ok()?;
    let manifest = manifest::parse(&bytes).ok()?;
    (manifest.pack_id == pack_id).then_some(manifest)
}

/// Installed packs, sorted by id. Folders that are not valid packs are ignored. Only looks at
/// local files.
pub fn list_installed(root: &Path) -> Vec<InstalledPack> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut packs: Vec<InstalledPack> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let id = entry.file_name().to_string_lossy().to_string();
            load_manifest(root, &id).map(|m| describe(&m, dir_size(&entry.path())))
        })
        .collect();
    packs.sort_by(|a, b| a.pack_id.cmp(&b.pack_id));
    packs
}

/// The bytes of one picture, found by its id in the installed packs (the first pack by id wins
/// when two packs use the same id). The file is checked against the manifest again, so a changed
/// file on disk is not shown. The caller never supplies a path.
pub fn read_image(root: &Path, image_id: &str) -> Result<ImageData, PackError> {
    if !image_id_ok(image_id) {
        return Err(PackError::NotInstalled);
    }
    for pack in list_installed(root) {
        let Some(manifest) = load_manifest(root, &pack.pack_id) else { continue };
        let Some(entry) = manifest.images.iter().find(|i| i.image_id == image_id) else { continue };
        let file = File::open(root.join(&manifest.pack_id).join(&entry.file)).map_err(|_| PackError::Corrupt)?;
        let mut bytes = Vec::new();
        file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| PackError::Corrupt)?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES || sha256_hex(&bytes) != entry.sha256 || webp_size(&bytes) != Some((entry.width, entry.height)) {
            return Err(PackError::Corrupt);
        }
        return Ok(ImageData { bytes });
    }
    Err(PackError::NotInstalled)
}

/// Removes a pack. The folder is renamed first, so a failure while deleting never leaves a
/// half-removed pack that still looks installed.
pub fn remove(root: &Path, pack_id: &str) -> Result<(), PackError> {
    if !pack_id_ok(pack_id) {
        return Err(PackError::NotInstalled);
    }
    let target = root.join(pack_id);
    if !target.is_dir() {
        return Err(PackError::NotInstalled);
    }
    let trash = root.join(unique_name("trash"));
    fs::rename(&target, &trash).map_err(|e| write_error(&e))?;
    let _ = fs::remove_dir_all(&trash);
    Ok(())
}
