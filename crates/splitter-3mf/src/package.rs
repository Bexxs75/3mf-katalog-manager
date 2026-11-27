//! The ZIP container of a 3MF file: all entries in their original order, read with limits.

use crate::error::{Error, Result};
use crate::limits::Limits;
use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, Write};

/// How an entry is stored in the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Stored,
    Deflated,
}

/// One archive entry with its uncompressed content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Name inside the archive, `/`-separated, without a leading slash.
    pub name: String,
    pub data: Vec<u8>,
    pub compression: Compression,
    /// MS-DOS date and time of the entry `(date, time)`; `None` writes 1980-01-01.
    pub modified: Option<(u16, u16)>,
    pub is_dir: bool,
}

impl Entry {
    pub fn new(name: &str, data: Vec<u8>) -> Self {
        Self {
            name: name.to_owned(),
            data,
            compression: Compression::Deflated,
            modified: None,
            is_dir: false,
        }
    }
}

/// All entries of a package, in archive order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Package {
    pub entries: Vec<Entry>,
    /// Names of entries that were dropped on reading because an entry of the same name came
    /// before them (see [`Package::read`]). Not written.
    pub skipped_duplicates: Vec<String>,
}

/// Whether the crate interprets an entry: model parts, relationships, content types, slicer configuration.
fn is_interpreted(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".model")
        || l.ends_with(".rels")
        || l.ends_with(".config")
        || l.ends_with(".xml")
        || l.ends_with(".json")
}

/// Checks an entry name. Refused: empty names, absolute paths, `..`/`.` segments, backslashes,
/// drive letters, control characters.
pub fn check_entry_name(name: &str, limits: &Limits) -> Result<()> {
    let bad = || Error::UnsafePath(name.chars().take(200).collect());
    if name.is_empty() || name.len() > limits.max_name_len {
        return Err(bad());
    }
    if name.starts_with('/') || name.contains('\\') || name.chars().any(|c| c.is_control()) {
        return Err(bad());
    }
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    for (i, seg) in trimmed.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(bad());
        }
        if i == 0 && seg.len() >= 2 && seg.as_bytes()[1] == b':' {
            return Err(bad());
        }
    }
    Ok(())
}

impl Package {
    pub fn new(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            skipped_duplicates: Vec::new(),
        }
    }

    /// Reads a package from memory.
    pub fn read(bytes: &[u8], limits: &Limits) -> Result<Self> {
        Self::read_from(Cursor::new(bytes), limits)
    }

    /// Reads a package from a seekable stream. Nothing is written to disk.
    pub fn read_from<R: Read + Seek>(mut reader: R, limits: &Limits) -> Result<Self> {
        let len = reader.seek(std::io::SeekFrom::End(0))?;
        reader.seek(std::io::SeekFrom::Start(0))?;
        if len > limits.max_archive_bytes {
            return Err(Error::LimitExceeded {
                what: "archive size",
                limit: limits.max_archive_bytes,
            });
        }
        let mut zip = zip::ZipArchive::new(reader)?;
        if zip.len() > limits.max_entries {
            return Err(Error::LimitExceeded {
                what: "number of archive entries",
                limit: limits.max_entries as u64,
            });
        }
        let mut seen: HashSet<String> = HashSet::with_capacity(zip.len());
        let mut entries = Vec::with_capacity(zip.len());
        let mut skipped_duplicates = Vec::new();
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| match e {
                zip::result::ZipError::UnsupportedArchive(m)
                    if m.to_ascii_lowercase().contains("password") =>
                {
                    Error::Encrypted(format!("entry {i}"))
                }
                other => Error::from(other),
            })?;
            let name = match std::str::from_utf8(f.name_raw()) {
                Ok(n) => n.to_owned(),
                Err(_) => f.name()?.into_owned(),
            };
            check_entry_name(&name, limits)?;
            if f.encrypted() {
                return Err(Error::Encrypted(name));
            }
            if f.is_symlink() {
                return Err(Error::UnsafePath(name));
            }
            // A second entry with the name of a part this crate interprets makes the file
            // ambiguous (different readers would see different content): refused. Duplicates of
            // other entries (pictures, attachments) occur in real files; readers only ever see
            // one of them, so the first is kept and the rest is noted.
            if !seen.insert(name.to_lowercase()) {
                let exact = entries.iter().any(|e: &Entry| e.name == name);
                if is_interpreted(&name) {
                    return Err(Error::DuplicateEntry(name));
                }
                if exact {
                    skipped_duplicates.push(name);
                    continue;
                }
            }
            let declared = f.size();
            if declared > limits.max_entry_bytes {
                return Err(Error::LimitExceeded {
                    what: "uncompressed entry size",
                    limit: limits.max_entry_bytes,
                });
            }
            let compressed = f.compressed_size();
            let compression = match f.compression() {
                zip::CompressionMethod::Stored => Compression::Stored,
                _ => Compression::Deflated,
            };
            let modified = f
                .last_modified()
                .map(|d| (d.datepart(), d.timepart()))
                .filter(|&dt| dt != (0x21, 0));
            let is_dir = f.is_dir();
            // The declared size is not trusted: read through a hard cap.
            let cap = limits
                .max_entry_bytes
                .min(limits.max_total_bytes.saturating_sub(total));
            let mut data = Vec::with_capacity(declared.min(cap).min(64 << 20) as usize);
            let read = (&mut f)
                .take(cap.saturating_add(1))
                .read_to_end(&mut data)
                .map_err(|e| Error::Zip(format!("{name}: {e}")))? as u64;
            if read > cap {
                let (what, limit) = if cap == limits.max_entry_bytes {
                    ("uncompressed entry size", limits.max_entry_bytes)
                } else {
                    ("uncompressed size of all entries", limits.max_total_bytes)
                };
                return Err(Error::LimitExceeded { what, limit });
            }
            if read > limits.ratio_floor_bytes && read / compressed.max(1) > limits.max_ratio {
                return Err(Error::LimitExceeded {
                    what: "compression ratio",
                    limit: limits.max_ratio,
                });
            }
            total += read;
            entries.push(Entry {
                name,
                data,
                compression,
                modified,
                is_dir,
            });
        }
        Ok(Package {
            entries,
            skipped_duplicates,
        })
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entry(name).map(|e| e.data.as_slice())
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// Entry lookup that ignores case, as OPC part names are case-insensitive.
    pub fn find_ci(&self, name: &str) -> Option<&Entry> {
        self.entry(name).or_else(|| {
            self.entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(name))
        })
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entry(name).is_some()
    }

    /// Replaces the content of an entry or appends a new one.
    pub fn set(&mut self, name: &str, data: Vec<u8>) {
        match self.entries.iter_mut().find(|e| e.name == name) {
            Some(e) => e.data = data,
            None => self.entries.push(Entry::new(name, data)),
        }
    }

    /// Removes an entry. Returns whether it existed.
    pub fn remove(&mut self, name: &str) -> bool {
        let n = self.entries.len();
        self.entries.retain(|e| e.name != name);
        self.entries.len() != n
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// Writes the archive. The output is deterministic for equal input.
    pub fn write_to<W: Write + Seek>(&self, writer: W) -> Result<W> {
        let limits = Limits::default();
        let mut seen = HashSet::new();
        let mut zip = zip::ZipWriter::new(writer);
        for e in &self.entries {
            check_entry_name(&e.name, &limits)?;
            if !seen.insert(e.name.as_str()) {
                return Err(Error::DuplicateEntry(e.name.clone()));
            }
            let method = match e.compression {
                Compression::Stored => zip::CompressionMethod::Stored,
                Compression::Deflated => zip::CompressionMethod::Deflated,
            };
            let time = e
                .modified
                .and_then(|(d, t)| zip::DateTime::try_from_msdos(d, t).ok())
                .unwrap_or_default();
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(method)
                .last_modified_time(time)
                .unix_permissions(0o644)
                .large_file(e.data.len() as u64 >= u32::MAX as u64);
            if e.is_dir {
                zip.add_directory(e.name.trim_end_matches('/'), opts)?;
            } else {
                zip.start_file(e.name.as_str(), opts)?;
                zip.write_all(&e.data)?;
            }
        }
        Ok(zip.finish()?)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        Ok(self.write_to(Cursor::new(Vec::new()))?.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(entries: &[(&str, &[u8])]) -> Package {
        Package::new(
            entries
                .iter()
                .map(|(n, d)| Entry::new(n, d.to_vec()))
                .collect(),
        )
    }

    #[test]
    fn roundtrip_keeps_order_content_and_method() {
        let mut p = pkg(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("3D/3dmodel.model", b"<model/>"),
            ("Metadata/plate_1.png", &[0, 1, 2, 255]),
        ]);
        p.entries[2].compression = Compression::Stored;
        p.entries[1].modified = Some((0x5A21, 0x6000));
        let bytes = p.write().unwrap();
        let q = Package::read(&bytes, &Limits::small()).unwrap();
        assert_eq!(p, q);
        assert_eq!(bytes, q.write().unwrap(), "writing is deterministic");
    }

    #[test]
    fn refuses_unsafe_names() {
        let l = Limits::small();
        for n in [
            "../evil",
            "a/../../b",
            "/abs",
            "a\\b",
            "C:/x",
            "a//b",
            "",
            "a/./b",
            "nul\0x",
        ] {
            assert!(check_entry_name(n, &l).is_err(), "{n:?}");
        }
        for n in [
            "3D/3dmodel.model",
            "[Content_Types].xml",
            "_rels/.rels",
            "Metadata/",
            "a b/ä.png",
        ] {
            assert!(check_entry_name(n, &l).is_ok(), "{n:?}");
        }
        assert!(pkg(&[("../x", b"1")]).write().is_err());
    }

    #[test]
    fn refuses_duplicates_and_bombs() {
        assert!(matches!(
            pkg(&[("a", b"1"), ("a", b"2")]).write(),
            Err(Error::DuplicateEntry(_))
        ));
        let big = vec![0u8; 3 << 20];
        let bytes = pkg(&[("bomb", &big)]).write().unwrap();
        let mut l = Limits::small();
        l.max_entry_bytes = 1 << 20;
        assert!(matches!(
            Package::read(&bytes, &l),
            Err(Error::LimitExceeded {
                what: "uncompressed entry size",
                ..
            })
        ));
        let mut l = Limits::small();
        l.max_ratio = 10;
        assert!(matches!(
            Package::read(&bytes, &l),
            Err(Error::LimitExceeded {
                what: "compression ratio",
                ..
            })
        ));
        let mut l = Limits::small();
        l.max_total_bytes = 4 << 20;
        let two = pkg(&[("a", &big), ("b", &big)]).write().unwrap();
        l.max_ratio = u64::MAX;
        assert!(matches!(
            Package::read(&two, &l),
            Err(Error::LimitExceeded {
                what: "uncompressed size of all entries",
                ..
            })
        ));
        let mut l = Limits::small();
        l.max_entries = 1;
        assert!(matches!(
            Package::read(&two, &l),
            Err(Error::LimitExceeded { .. })
        ));
        assert!(Package::read(b"not a zip", &Limits::small()).is_err());
    }
}
