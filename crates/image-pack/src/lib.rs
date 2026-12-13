//! Optional manufacturer picture packs ("Bilder-Pakete").
//!
//! A pack is a signed ZIP with a `manifest.json` and flat WebP files. It is downloaded only when
//! the user asks for it, checked with the packs' own minisign key ([`PACK_PUBKEY`], not the updater's
//! key), validated strictly and kept in
//! the app's data folder (`<app data>/image-packs/<packId>/`). Pictures never come from a
//! manufacturer's server and nothing here runs in the background.
//!
//! * [`manifest`]: format, limits and every rule a pack must satisfy,
//! * [`install`]: signature check, atomic installation, listing, removal, reading a picture,
//! * [`source`]: where packs come from (the project's release, or a fixture in tests).

pub mod install;
pub mod manifest;
pub mod source;

pub use install::{
    data_url, install_from_file, install_signed, install_signed_expecting, list_installed, read_image, remove, verify_signature, ImageData, InstalledImage,
    InstalledPack,
};
pub use manifest::{Manifest, MAX_LONG_EDGE};
pub use source::{available_packs, install_from_source, HttpSource, IndexEntry, Source};

use std::io;

/// Folder name inside the app data folder.
pub const DIR_NAME: &str = "image-packs";
/// Public minisign key (base64 of the key file, same format as `plugins.updater.pubkey`) that picture packs
/// must be signed with. It is separate from the updater key, so a pack key and an update key can be
/// replaced or lost independently. The private half is never part of this repository; see the README.
pub const PACK_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkzQzk0QzU3QjhCMTA1NkQKUldSdEJiRzRWMHpKazZUWDV3ZnVNMUxsM1dZTU9qamZQVXh6VGhOOS9aaCtaa0Z0eHByd3R0MloK";
/// Debug builds only: use this public key instead of [`PACK_PUBKEY`] (local tests with a test key).
pub const PUBKEY_ENV: &str = "MFK_IMAGE_PACK_PUBKEY";
/// Debug builds only: where to download from instead of the project's release (local tests).
pub const BASE_URL_ENV: &str = "MFK_IMAGE_PACK_BASE_URL";
/// Release that carries the packs; independent of the app version.
pub const RELEASE_BASE_URL: &str = "https://github.com/Bexxs75/3mf-katalog-manager/releases/download/image-packs";

#[derive(Debug, PartialEq, Eq)]
pub enum PackError {
    /// No packs on this kind of installation (web build, container).
    Unavailable,
    /// The release has no such pack (yet).
    NotPublished,
    /// Network or HTTP failure; the HTTP status when there was one.
    Download(Option<u16>),
    /// The listing, the manifest or a picture breaks a rule of the format.
    ManifestInvalid,
    TooLarge,
    /// Size or hash do not match, or the archive cannot be read.
    Corrupt,
    SignatureInvalid,
    DiskFull,
    /// Any other file system failure; the OS error kind.
    Write(String),
    NotInstalled,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

pub(crate) fn write_error(e: &io::Error) -> PackError {
    // ENOSPC (28) on Unix, ERROR_DISK_FULL (112) and ERROR_HANDLE_DISK_FULL (39) on Windows.
    let disk_full = e.kind() == io::ErrorKind::StorageFull
        || e.kind() == io::ErrorKind::QuotaExceeded
        || matches!(e.raw_os_error(), Some(28) if cfg!(unix))
        || matches!(e.raw_os_error(), Some(112 | 39) if cfg!(windows));
    if disk_full {
        PackError::DiskFull
    } else {
        PackError::Write(format!("{:?}", e.kind()))
    }
}

#[cfg(test)]
mod tests;
