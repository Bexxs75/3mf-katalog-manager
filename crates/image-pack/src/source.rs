//! Where picture packs come from: the project's release (user action only) or a fixture in tests.
//!
//! Release files, all in one rolling release independent of the app version:
//! * `image-packs.json`: the listing (pack id, version, vendor, size, SHA-256, signature),
//! * `<packId>-<version>.zip`: the pack, signed like an update.
//!
//! The listing is not signed, the zip is: size and hash only catch a broken download early with
//! a clear message, the signature is what makes the pack trustworthy. The listing decides
//! neither the file name (it is derived from id and version) nor where a file is stored, and the
//! signed manifest inside must name the same pack id and version.

use crate::install::{install_signed_expecting, InstalledPack};
use crate::manifest::{pack_id_ok, sha256_hex_ok, version_ok, MAX_PACKAGE_BYTES};
use crate::PackError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

pub const INDEX_NAME: &str = "image-packs.json";
const MAX_INDEX_BYTES: u64 = 64 * 1024;
const MAX_INDEX_PACKS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct IndexFile {
    schema: u32,
    packs: Vec<IndexEntry>,
}

/// One pack of the listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IndexEntry {
    pub pack_id: String,
    pub version: String,
    pub vendor: String,
    pub size: u64,
    pub sha256: String,
    /// Content of the `.zip.sig` file the release signing wrote (base64).
    pub signature: String,
}

impl IndexEntry {
    pub fn file_name(&self) -> String {
        format!("{}-{}.zip", self.pack_id, self.version)
    }
}

#[derive(Debug)]
pub enum FetchError {
    NotFound,
    Status(u16),
    Transport,
    /// The body is longer than the caller allowed.
    TooLong,
}

/// Where files come from. The release is one source; tests serve fixtures.
pub trait Source: Send + Sync {
    /// The whole file `name`, at most `limit` bytes.
    fn fetch(&self, name: &str, limit: u64) -> Result<Vec<u8>, FetchError>;
}

pub struct HttpSource {
    base: String,
    client: reqwest::blocking::Client,
}

impl HttpSource {
    pub fn new(base: &str) -> Result<Self, PackError> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(5 * 60))
            .user_agent(concat!("3MF-Katalog-Manager/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| PackError::Download(None))?;
        Ok(Self { base: base.trim_end_matches('/').to_string(), client })
    }
}

impl Source for HttpSource {
    fn fetch(&self, name: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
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
        let mut body = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = match response.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(FetchError::Transport),
            };
            if (body.len() + read) as u64 > limit {
                return Err(FetchError::TooLong);
            }
            body.extend_from_slice(&buffer[..read]);
        }
        Ok(body)
    }
}

fn fetch_error(e: FetchError, too_long: PackError) -> PackError {
    match e {
        FetchError::NotFound => PackError::NotPublished,
        FetchError::Status(status) => PackError::Download(Some(status)),
        FetchError::Transport => PackError::Download(None),
        FetchError::TooLong => too_long,
    }
}

fn check_entry(entry: &IndexEntry) -> Result<(), PackError> {
    if !pack_id_ok(&entry.pack_id) || !version_ok(&entry.version) || !sha256_hex_ok(&entry.sha256) || entry.vendor.trim().is_empty() || entry.vendor.len() > 80 || entry.signature.trim().is_empty() || entry.size == 0 {
        return Err(PackError::ManifestInvalid);
    }
    if entry.size > MAX_PACKAGE_BYTES {
        return Err(PackError::TooLarge);
    }
    Ok(())
}

/// The packs the project offers. A network request; only ever called on a user action.
pub fn available_packs(source: &dyn Source) -> Result<Vec<IndexEntry>, PackError> {
    let bytes = source.fetch(INDEX_NAME, MAX_INDEX_BYTES).map_err(|e| fetch_error(e, PackError::ManifestInvalid))?;
    let index: IndexFile = serde_json::from_slice(&bytes).map_err(|_| PackError::ManifestInvalid)?;
    if index.schema != 1 || index.packs.len() > MAX_INDEX_PACKS {
        return Err(PackError::ManifestInvalid);
    }
    for entry in &index.packs {
        check_entry(entry)?;
    }
    Ok(index.packs)
}

/// Downloads the pack `pack_id` of the listing, checks size, hash and signature and installs it.
pub fn install_from_source(root: &Path, source: &dyn Source, pack_id: &str, pubkey_b64: &str) -> Result<InstalledPack, PackError> {
    let entry = available_packs(source)?.into_iter().find(|e| e.pack_id == pack_id).ok_or(PackError::NotPublished)?;
    let data = source.fetch(&entry.file_name(), entry.size).map_err(|e| fetch_error(e, PackError::Corrupt))?;
    if data.len() as u64 != entry.size {
        return Err(PackError::Corrupt);
    }
    let digest: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if digest != entry.sha256 {
        return Err(PackError::Corrupt);
    }
    // The signed manifest must be the pack the listing promised; checked before anything is written.
    install_signed_expecting(root, &data, &entry.signature, pubkey_b64, Some((&entry.pack_id, &entry.version)))
}
