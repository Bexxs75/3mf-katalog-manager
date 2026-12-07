//! The manifest inside a picture pack and every rule a pack must satisfy.
//!
//! The rights holder's permission travels with the pictures: a pack without credit line, terms
//! text with date, source page and a source per picture is refused, so the app never shows a
//! picture it cannot credit.

use crate::PackError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MANIFEST_NAME: &str = "manifest.json";
pub const SCHEMA: u32 = 1;
/// Longest edge of a picture in pixels.
pub const MAX_LONG_EDGE: u32 = 640;
pub const MAX_IMAGES: usize = 200;
pub const MAX_IMAGE_BYTES: u64 = 512 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
/// All unpacked files together (zip bomb guard; counted while copying, not taken from the headers).
pub const MAX_UNPACKED_BYTES: u64 = 24 * 1024 * 1024;
/// The downloaded or chosen archive.
pub const MAX_PACKAGE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_MODELS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Manifest {
    pub schema: u32,
    pub pack_id: String,
    pub version: String,
    pub vendor: String,
    /// Credit line shown with the pictures, for example "© Example Corp."
    pub credit_line: String,
    pub permission: Permission,
    /// Page of the rights holder the pictures come from.
    pub source_url: String,
    pub images: Vec<ImageEntry>,
}

/// The terms under which the rights holder allows the pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Permission {
    pub text: String,
    /// `YYYY-MM-DD`
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImageEntry {
    pub image_id: String,
    /// Flat file name inside the pack, `*.webp`.
    pub file: String,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// Page of this picture at the rights holder.
    pub source: String,
    /// Printer models the picture shows (informational).
    pub models: Vec<String>,
}

fn bad<T>() -> Result<T, PackError> {
    Err(PackError::ManifestInvalid)
}

fn text_ok(s: &str, max: usize) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\n')
}

fn https_ok(s: &str) -> bool {
    s.len() <= 500 && s.starts_with("https://") && s.len() > 12 && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// `[a-z0-9][a-z0-9-]{1,39}`: also the folder name of the installed pack.
pub fn pack_id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// `[a-z0-9][a-z0-9._-]{0,63}` without `..`: never a path.
pub fn image_id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
        && !id.contains("..")
}

/// A flat `*.webp` name: no separators, no drive letters, no dots at the start, no `..`.
pub fn file_name_ok(name: &str) -> bool {
    name.len() <= 70 && name.ends_with(".webp") && name.len() > 5 && image_id_ok(&name[..name.len() - 5])
}

pub fn version_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= 20 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit())) && v.split('.').count() <= 4
}

fn date_ok(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && (1..=12).contains(&d[5..7].parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&d[8..10].parse::<u32>().unwrap_or(0))
}

pub fn sha256_hex_ok(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Parses and checks the manifest text. Unknown fields are refused.
pub fn parse(bytes: &[u8]) -> Result<Manifest, PackError> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(PackError::TooLarge);
    }
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| PackError::ManifestInvalid)?;
    validate(&manifest)?;
    Ok(manifest)
}

pub fn validate(m: &Manifest) -> Result<(), PackError> {
    if m.schema != SCHEMA || !pack_id_ok(&m.pack_id) || !version_ok(&m.version) {
        return bad();
    }
    if !text_ok(&m.vendor, 80) || !text_ok(&m.credit_line, 200) || !https_ok(&m.source_url) {
        return bad();
    }
    if !text_ok(&m.permission.text, 2000) || !date_ok(&m.permission.date) {
        return bad();
    }
    if m.permission.terms_url.as_deref().is_some_and(|u| !https_ok(u)) {
        return bad();
    }
    if m.images.is_empty() || m.images.len() > MAX_IMAGES {
        return bad();
    }
    let mut ids = HashSet::new();
    let mut files = HashSet::new();
    for image in &m.images {
        if !image_id_ok(&image.image_id) || !file_name_ok(&image.file) || !sha256_hex_ok(&image.sha256) {
            return bad();
        }
        if !ids.insert(image.image_id.as_str()) || !files.insert(image.file.as_str()) {
            return bad();
        }
        if image.width == 0 || image.height == 0 || image.width.max(image.height) > MAX_LONG_EDGE {
            return bad();
        }
        if !https_ok(&image.source) {
            return bad();
        }
        if image.models.is_empty() || image.models.len() > MAX_MODELS || image.models.iter().any(|name| !text_ok(name, 80)) {
            return bad();
        }
    }
    Ok(())
}

/// Width and height of a WebP file read from its header, or `None` when it is not a WebP
/// (magic bytes `RIFF....WEBP`, consistent RIFF size, a known first chunk).
pub fn webp_size(d: &[u8]) -> Option<(u32, u32)> {
    if d.len() < 30 || &d[0..4] != b"RIFF" || &d[8..12] != b"WEBP" {
        return None;
    }
    let riff = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
    if riff.checked_add(8)? != d.len() {
        return None;
    }
    let u16le = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as u32;
    let u24le = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], 0]);
    match &d[12..16] {
        b"VP8 " => (d[23..26] == [0x9d, 0x01, 0x2a]).then(|| (u16le(26) & 0x3fff, u16le(28) & 0x3fff)),
        b"VP8L" => {
            if d[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes(d[21..25].try_into().ok()?);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((u24le(24) + 1, u24le(27) + 1)),
        _ => None,
    }
}
