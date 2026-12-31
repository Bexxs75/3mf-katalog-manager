//! Format adapters: per format "list entries" and "stream to the extractor".
//! The adapters know no target paths and never write themselves.
//!
//! RAR is read into memory in UnRAR TEST MODE and then written through the
//! extractor like every other format. Why not let UnRAR extract: the `unrar`
//! crate only passes a complete target name (DestName) when extracting (on
//! Linux also with `extract_with_base`). That turns off UnRAR's own path check,
//! and RAR5 entries of type file copy/hardlink resolve their source relative to
//! the process's working directory - a crafted archive could copy arbitrary
//! local files into the catalog. In test mode UnRAR creates no files, links or
//! copies at all; such reference entries simply deliver no data and are skipped.

use std::cell::Cell;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

use super::extract::Extractor;
use super::{ArchiveError, ArchiveFormat, EntryKind, EntryMeta, MAX_ENTRIES, MAX_UNPACKED_BYTES};

const S_IFMT: u32 = 0o170000;
const S_IFLNK: u32 = 0o120000;
/// Windows attribute FILE_ATTRIBUTE_REPARSE_POINT (symlinks/junctions).
const WIN_REPARSE_POINT: u32 = 0x400;
/// 7-Zip convention: bit 15 set = the upper 16 bits hold the Unix mode.
const SEVENZ_UNIX_EXTENSION: u32 = 0x8000;
/// Limit for ONE RAR entry: it is held completely in memory.
pub(super) const MAX_RAR_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;

fn unreadable(e: impl std::fmt::Display) -> ArchiveError {
    ArchiveError::Unreadable(e.to_string())
}

pub(super) fn list(
    path: &Path,
    format: ArchiveFormat,
    sevenz_memory_limit: Option<u64>,
) -> Result<Vec<EntryMeta>, ArchiveError> {
    match format {
        ArchiveFormat::Zip => list_zip(path),
        ArchiveFormat::SevenZ => list_7z(path, sevenz_memory_limit),
        ArchiveFormat::Rar => list_rar(path),
        _ => list_tar(path, format),
    }
}

pub(super) fn extract(
    path: &Path,
    format: ArchiveFormat,
    ex: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    match format {
        ArchiveFormat::Zip => extract_zip(path, ex),
        ArchiveFormat::SevenZ => extract_7z(path, ex),
        ArchiveFormat::Rar => extract_rar(path, ex),
        _ => extract_tar(path, format, ex),
    }
}

// ---------- ZIP ----------

fn zip_meta<R: std::io::Read>(file: &zip::read::ZipFile<'_, R>) -> Result<EntryMeta, ArchiveError> {
    Ok(EntryMeta {
        name: file.name().map_err(unreadable)?.into_owned(),
        size: file.size(),
        kind: if file.is_dir() {
            EntryKind::Directory
        } else if file.is_symlink() {
            EntryKind::Other
        } else {
            EntryKind::File
        },
        encrypted: file.encrypted(),
    })
}

/// Common methods only. LZMA/XZ in ZIP practically never appear in model
/// downloads, but their decoders reserve memory according to the dictionary size
/// in the header (up to 4 GB) - a crafted archive could crash the app that way.
fn zip_method_allowed<R: std::io::Read>(file: &zip::read::ZipFile<'_, R>) -> bool {
    use zip::CompressionMethod;
    matches!(
        file.compression(),
        CompressionMethod::Stored
            | CompressionMethod::Deflated
            | CompressionMethod::Deflate64
            | CompressionMethod::Bzip2
            | CompressionMethod::Zstd
    )
}

fn check_zip_method<R: std::io::Read>(
    file: &zip::read::ZipFile<'_, R>,
) -> Result<(), ArchiveError> {
    if file.is_file() && !file.encrypted() && !zip_method_allowed(file) {
        return Err(ArchiveError::Unsupported(format!(
            "Kompressionsverfahren {:?}",
            file.compression()
        )));
    }
    Ok(())
}

/// Entry count declared by the end-of-central-directory record (zip64 aware),
/// `None` if no record is found - then the zip library reports the real problem.
/// `ZipArchive::new` parses the WHOLE central directory into memory before
/// anything can be limited, so a crafted archive with millions of tiny entries
/// has to be refused first.
pub(crate) fn zip_declared_entries(file: &mut File) -> std::io::Result<Option<u64>> {
    const EOCD_LEN: u64 = 22;
    let len = file.seek(SeekFrom::End(0))?;
    let tail_len = len.min(EOCD_LEN + 4 + (1 << 16));
    let tail_start = len - tail_len;
    file.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0u8; tail_len as usize];
    file.read_exact(&mut tail)?;
    let mut maximum = None;
    for (at, _) in tail.windows(4).enumerate().filter(|(i, w)| {
        *w == b"PK\x05\x06" && *i as u64 + EOCD_LEN <= tail_len
    }) {
        let mut count = u64::from(u16::from_le_bytes([tail[at + 10], tail[at + 11]]));
        if count == u64::from(u16::MAX) {
            // Fail closed when a ZIP64 candidate cannot be read.
            count = u64::MAX;
            let position = tail_start + at as u64;
            if position >= 20 {
                file.seek(SeekFrom::Start(position - 20))?;
                let mut locator = [0; 20];
                file.read_exact(&mut locator)?;
                let offset = u64::from_le_bytes(locator[8..16].try_into().unwrap());
                if &locator[..4] == b"PK\x06\x07" && offset <= len.saturating_sub(56) {
                    file.seek(SeekFrom::Start(offset))?;
                    let mut record = [0; 56];
                    file.read_exact(&mut record)?;
                    if &record[..4] == b"PK\x06\x06" {
                        count = u64::from_le_bytes(record[32..40].try_into().unwrap());
                    }
                }
            }
        }
        maximum = Some(maximum.map_or(count, |m: u64| m.max(count)));
    }
    Ok(maximum)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<BufReader<File>>, ArchiveError> {
    let mut probe = File::open(path)?;
    if zip_declared_entries(&mut probe)?.is_some_and(|n| n > MAX_ENTRIES as u64) {
        return Err(ArchiveError::TooManyEntries);
    }
    drop(probe);
    let file = BufReader::new(File::open(path)?);
    zip::ZipArchive::new(file).map_err(unreadable)
}

fn list_zip(path: &Path) -> Result<Vec<EntryMeta>, ArchiveError> {
    let mut archive = open_zip(path)?;
    let count = archive.len().min(MAX_ENTRIES + 1);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        // by_index_raw neither decrypts nor decompresses - so it also works for encrypted entries.
        let file = archive.by_index_raw(index).map_err(unreadable)?;
        check_zip_method(&file)?;
        out.push(zip_meta(&file)?);
    }
    Ok(out)
}

fn extract_zip(path: &Path, ex: &mut Extractor<'_>) -> Result<(), ArchiveError> {
    let mut archive = open_zip(path)?;
    for index in 0..archive.len() {
        let meta = {
            let file = archive.by_index_raw(index).map_err(unreadable)?;
            check_zip_method(&file)?;
            zip_meta(&file)?
        };
        if let Some(target) = ex.prepare(&meta)? {
            let mut file = archive.by_index(index).map_err(unreadable)?;
            ex.write_from(&target, &mut file)?;
        }
    }
    Ok(())
}

// ---------- TAR (+ gz/bz2/xz/zst) ----------

/// Limit for the DECOMPRESSED tar stream: payload plus generously sized
/// header/padding blocks. Also limits data that is never written (skipped
/// entries, listing in `inspect`) - otherwise a "compression bomb" could keep the
/// app busy for minutes without the write budget ever kicking in.
const TAR_STREAM_LIMIT: u64 = MAX_UNPACKED_BYTES + (MAX_ENTRIES as u64 + 16) * 4096;
/// Memory limit for the xz decoder (KiB). `xz -9` needs ~65 MiB.
const XZ_MEM_LIMIT_KIB: u32 = 256 * 1024;

/// Largest GNU long-name (L/K) or PAX (x/g) header block we let the tar crate
/// buffer. The crate reads such blocks completely into memory, so without this
/// bound a tiny compressed archive could claim hundreds of MiB for one name.
pub(super) const TAR_MAX_EXT_HEADER: u64 = 64 * 1024;
/// Longest entry path (bytes) accepted from a tar archive.
pub(super) const TAR_MAX_PATH_BYTES: usize = 4096;

/// Overflow markers that stay detectable despite the error wrapping in the tar crate.
#[derive(Default)]
struct TarFlags {
    /// Decompressed stream limit hit.
    exceeded: Cell<bool>,
    /// An extension header (L/K/x/g) was larger than `TAR_MAX_EXT_HEADER`.
    big_header: Cell<bool>,
    /// A GNU sparse entry (type `S`) was found; not supported.
    sparse: Cell<bool>,
    /// A PAX `size=` record disagreed with the size in its header.
    pax_mismatch: Cell<bool>,
}

/// Reads at most `remaining` bytes and remembers an overflow, so it stays
/// detectable despite the error wrapping in the tar crate.
struct LimitedReader<R> {
    inner: R,
    remaining: u64,
    exceeded: Rc<TarFlags>,
}

impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            let mut probe = [0u8; 1];
            return match self.inner.read(&mut probe)? {
                0 => Ok(0),
                _ => {
                    self.exceeded.exceeded.set(true);
                    Err(std::io::Error::other(
                        "tar-Datenstrom ueberschreitet das Limit",
                    ))
                }
            };
        }
        let max = buf
            .len()
            .min(self.remaining.min(usize::MAX as u64) as usize);
        let n = self.inner.read(&mut buf[..max])?;
        self.remaining -= n as u64;
        Ok(n)
    }
}

/// Upper bound for all extension data (L/K/x) the tar crate buffers for ONE
/// entry. The crate keeps at most one block of each kind, so this is never hit
/// by sane archives; it bounds the buffering independently of the crate.
pub(super) const TAR_MAX_EXT_CHAIN: u64 = 3 * TAR_MAX_EXT_HEADER;

/// Data size of a header block, parsed exactly like the tar crate does it
/// (`Header::entry_size`), so guard and crate cannot disagree; `None` if malformed.
fn tar_header_size(block: &[u8; 512]) -> Option<u64> {
    tar::Header::from_byte_slice(block).entry_size().ok()
}

/// `size=` record of a PAX block, with the same semantics as the tar crate
/// (`pax_extensions_value`: first `size` key wins, any parse error means "none").
fn pax_size(data: &[u8]) -> Option<u64> {
    for ext in tar::PaxExtensions::new(data) {
        let ext = ext.ok()?;
        if ext.key() != Ok("size") {
            continue;
        }
        return ext.value().ok()?.parse::<u64>().ok();
    }
    None
}

/// Reads until `buf` is full or the input ends; returns the bytes read.
fn read_up_to(inner: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match inner.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// What follows a header block once it has been handed over.
#[derive(Clone, Copy)]
enum After {
    /// `n` data bytes (incl. padding) pass through.
    Data(u64),
    /// The buffered PAX block (`HeaderGuard::pax`) is handed over; `complete`
    /// is false if the input ended inside it.
    Pax { complete: bool },
    /// Truncated input: no further checks.
    End,
}

enum GuardState {
    /// Collecting a 512-byte header block (`filled` bytes so far).
    Header { filled: usize },
    /// Handing the checked header block to the caller (`sent` bytes so far).
    Emit {
        sent: usize,
        len: usize,
        after: After,
    },
    /// Handing the buffered PAX block to the caller (`sent` bytes so far).
    EmitPax { sent: usize, complete: bool },
    /// Passing through `remaining` data bytes (incl. padding).
    Data { remaining: u64 },
    /// Truncated input: no further checks.
    Passthrough,
}

/// Inspects the raw 512-byte tar headers BEFORE the tar crate sees them and
/// keeps its own view of the stream in step with the crate's (S19-001):
/// - GNU long-name/link (L/K) and PAX (x/g) blocks above `TAR_MAX_EXT_HEADER`
///   are rejected, and all L/K/x data for one entry is capped at
///   `TAR_MAX_EXT_CHAIN` (the crate reads these blocks fully into memory).
/// - Sizes are parsed with the crate's own parser. A PAX `size=` record (which
///   the crate uses instead of the header size) must equal the size in the
///   header it applies to; otherwise guard and crate would drift apart.
/// - GNU sparse entries (type `S`, with `isextended` follow-up blocks the crate
///   reads in addition to the data) are rejected.
struct HeaderGuard<R> {
    inner: R,
    block: [u8; 512],
    state: GuardState,
    flags: Rc<TarFlags>,
    /// Buffered data of the current PAX (x) block, incl. padding.
    pax: Vec<u8>,
    /// `size=` of the last PAX (x) block, for the next regular header.
    pending_pax_size: Option<u64>,
    /// L/K/x data bytes seen since the last regular header.
    ext_chain: u64,
}

impl<R: Read> HeaderGuard<R> {
    fn new(inner: R, flags: Rc<TarFlags>) -> Self {
        HeaderGuard {
            inner,
            block: [0; 512],
            state: GuardState::Header { filled: 0 },
            flags,
            pax: Vec::new(),
            pending_pax_size: None,
            ext_chain: 0,
        }
    }

    /// Checks a complete, non-zero header block; returns what follows it.
    fn check_header(&mut self) -> std::io::Result<After> {
        let kind = self.block[156];
        let size = tar_header_size(&self.block);
        let ext = matches!(kind, b'L' | b'K' | b'x' | b'g');
        if ext {
            let Some(size) = size.filter(|s| *s <= TAR_MAX_EXT_HEADER) else {
                self.flags.big_header.set(true);
                return Err(std::io::Error::other("tar-Erweiterungskopf zu gross"));
            };
            if kind != b'g' {
                self.ext_chain += size;
                if self.ext_chain > TAR_MAX_EXT_CHAIN {
                    self.flags.big_header.set(true);
                    return Err(std::io::Error::other(
                        "tar-Erweiterungskoepfe zusammen zu gross",
                    ));
                }
            }
        }
        if kind == b'S' {
            self.flags.sparse.set(true);
            return Err(std::io::Error::other("tar-Sparse-Eintrag"));
        }
        let Some(size) = size else {
            return Err(std::io::Error::other("tar-Kopf mit ungueltiger Groesse"));
        };
        if !matches!(kind, b'L' | b'K' | b'x') {
            // This header consumes the preceding extension blocks.
            self.ext_chain = 0;
            // The crate hands a global (g) header out as an entry of its own and
            // drops the pending x data with it: the size is not applied to it,
            // so it is not compared either.
            if let Some(pax) = self.pending_pax_size.take().filter(|_| kind != b'g') {
                if pax != size {
                    if pax > MAX_UNPACKED_BYTES {
                        self.flags.exceeded.set(true);
                    } else {
                        self.flags.pax_mismatch.set(true);
                    }
                    return Err(std::io::Error::other("tar-PAX-Groesse weicht vom Kopf ab"));
                }
            }
        }
        // Same rounding as the crate (checked_add + mask); overflow is an error.
        let Some(padded) = size.checked_add(511).map(|s| s & !511) else {
            return Err(std::io::Error::other("tar-Kopf mit ungueltiger Groesse"));
        };
        if kind != b'x' {
            return Ok(After::Data(padded));
        }
        // Bounded by TAR_MAX_EXT_HEADER above.
        self.pax.clear();
        self.pax.resize(padded as usize, 0);
        let got = read_up_to(&mut self.inner, &mut self.pax)?;
        self.pax.truncate(got);
        self.pending_pax_size = pax_size(&self.pax[..got.min(size as usize)]);
        Ok(After::Pax {
            complete: got == padded as usize,
        })
    }
}

impl<R: Read> Read for HeaderGuard<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            match self.state {
                GuardState::Passthrough => return self.inner.read(buf),
                GuardState::Data { remaining } => {
                    if remaining == 0 {
                        self.state = GuardState::Header { filled: 0 };
                        continue;
                    }
                    let max = buf.len().min(remaining.min(usize::MAX as u64) as usize);
                    let n = self.inner.read(&mut buf[..max])?;
                    if n == 0 {
                        self.state = GuardState::Passthrough;
                    } else {
                        self.state = GuardState::Data {
                            remaining: remaining - n as u64,
                        };
                    }
                    return Ok(n);
                }
                GuardState::Header { filled } => {
                    let n = self.inner.read(&mut self.block[filled..])?;
                    if n == 0 {
                        // Truncated or finished: hand over what we hold, then pass through.
                        self.state = GuardState::Emit {
                            sent: 0,
                            len: filled,
                            after: After::End,
                        };
                        continue;
                    }
                    let filled = filled + n;
                    if filled < 512 {
                        self.state = GuardState::Header { filled };
                        continue;
                    }
                    // A zero block (end marker) carries no data; whatever the crate
                    // reads after it is checked as a header again.
                    let after = if self.block.iter().all(|b| *b == 0) {
                        After::Data(0)
                    } else {
                        self.check_header()?
                    };
                    self.state = GuardState::Emit {
                        sent: 0,
                        len: 512,
                        after,
                    };
                }
                GuardState::Emit { sent, len, after } => {
                    if sent >= len {
                        self.state = match after {
                            After::Data(remaining) => GuardState::Data { remaining },
                            After::Pax { complete } => GuardState::EmitPax { sent: 0, complete },
                            After::End => GuardState::Passthrough,
                        };
                        continue;
                    }
                    let n = (len - sent).min(buf.len());
                    buf[..n].copy_from_slice(&self.block[sent..sent + n]);
                    self.state = GuardState::Emit {
                        sent: sent + n,
                        len,
                        after,
                    };
                    return Ok(n);
                }
                GuardState::EmitPax { sent, complete } => {
                    if sent >= self.pax.len() {
                        self.state = if complete {
                            GuardState::Header { filled: 0 }
                        } else {
                            GuardState::Passthrough
                        };
                        continue;
                    }
                    let n = (self.pax.len() - sent).min(buf.len());
                    buf[..n].copy_from_slice(&self.pax[sent..sent + n]);
                    self.state = GuardState::EmitPax {
                        sent: sent + n,
                        complete,
                    };
                    return Ok(n);
                }
            }
        }
    }
}

fn tar_error(flags: &TarFlags, e: impl std::fmt::Display) -> ArchiveError {
    if flags.big_header.get() {
        ArchiveError::MemoryLimit
    } else if flags.sparse.get() {
        ArchiveError::Unsupported("tar-Sparse-Dateien (GNU-Typ S) werden nicht unterstuetzt".into())
    } else if flags.pax_mismatch.get() {
        ArchiveError::Unreadable("PAX-Groessenangabe weicht vom tar-Kopf ab".into())
    } else if flags.exceeded.get() {
        ArchiveError::LimitExceeded
    } else {
        unreadable(e)
    }
}

fn tar_stream(
    path: &Path,
    format: ArchiveFormat,
    flags: Rc<TarFlags>,
) -> Result<Box<dyn Read>, ArchiveError> {
    let file = BufReader::new(File::open(path)?);
    let decoded: Box<dyn Read> = match format {
        ArchiveFormat::Tar => Box::new(file),
        ArchiveFormat::TarGz => Box::new(flate2::read::MultiGzDecoder::new(file)),
        ArchiveFormat::TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(file)),
        ArchiveFormat::TarXz => Box::new(lzma_rust2::XzReader::new_mem_limit(
            file,
            true,
            XZ_MEM_LIMIT_KIB,
        )),
        ArchiveFormat::TarZst => {
            Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(unreadable)?)
        }
        other => {
            return Err(ArchiveError::Unsupported(format!(
                "kein tar-Format: {other:?}"
            )))
        }
    };
    let limited = LimitedReader {
        inner: decoded,
        remaining: TAR_STREAM_LIMIT,
        exceeded: flags.clone(),
    };
    Ok(Box::new(HeaderGuard::new(limited, flags)))
}

fn tar_meta<R: Read>(entry: &tar::Entry<'_, R>) -> Result<EntryMeta, ArchiveError> {
    use tar::EntryType;
    let raw_name = entry.path_bytes();
    if raw_name.len() > TAR_MAX_PATH_BYTES {
        return Err(ArchiveError::MemoryLimit);
    }
    Ok(EntryMeta {
        name: String::from_utf8_lossy(&raw_name).to_string(),
        size: entry.size(),
        kind: match entry.header().entry_type() {
            EntryType::Regular | EntryType::Continuous => EntryKind::File,
            EntryType::Directory => EntryKind::Directory,
            _ => EntryKind::Other,
        },
        encrypted: false,
    })
}

fn list_tar(path: &Path, format: ArchiveFormat) -> Result<Vec<EntryMeta>, ArchiveError> {
    let exceeded = Rc::new(TarFlags::default());
    let mut archive = tar::Archive::new(tar_stream(path, format, exceeded.clone())?);
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| tar_error(&exceeded, e))? {
        let entry = entry.map_err(|e| tar_error(&exceeded, e))?;
        out.push(tar_meta(&entry)?);
        if out.len() > MAX_ENTRIES {
            break;
        }
    }
    Ok(out)
}

fn extract_tar(
    path: &Path,
    format: ArchiveFormat,
    ex: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    let exceeded = Rc::new(TarFlags::default());
    let mut archive = tar::Archive::new(tar_stream(path, format, exceeded.clone())?);
    for entry in archive.entries().map_err(|e| tar_error(&exceeded, e))? {
        let mut entry = entry.map_err(|e| tar_error(&exceeded, e))?;
        let meta = tar_meta(&entry)?;
        if let Some(target) = ex.prepare(&meta)? {
            ex.write_from(&target, &mut entry).map_err(|e| match e {
                ArchiveError::Io(io) => tar_error(&exceeded, io),
                other => other,
            })?;
        }
    }
    Ok(())
}

// ---------- 7z ----------

fn sevenz_error(e: sevenz_rust2::Error) -> ArchiveError {
    use sevenz_rust2::Error;
    match e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => ArchiveError::Encrypted,
        Error::UnsupportedCompressionMethod(m) if m.to_uppercase().contains("AES") => {
            ArchiveError::Encrypted
        }
        Error::UnsupportedCompressionMethod(m) => ArchiveError::Unsupported(m),
        Error::MaxMemLimited { .. } => ArchiveError::LimitExceeded,
        other => unreadable(other),
    }
}

fn sevenz_meta(entry: &sevenz_rust2::ArchiveEntry, encrypted: bool) -> EntryMeta {
    let attrs = entry.windows_attributes;
    let unix_mode = if entry.has_windows_attributes && attrs & SEVENZ_UNIX_EXTENSION != 0 {
        Some(attrs >> 16)
    } else {
        None
    };
    let is_link = unix_mode.is_some_and(|m| m & S_IFMT == S_IFLNK)
        || (entry.has_windows_attributes && attrs & WIN_REPARSE_POINT != 0);
    EntryMeta {
        name: entry.name().to_string(),
        size: entry.size(),
        kind: if entry.is_directory() {
            EntryKind::Directory
        } else if entry.is_anti_item() || is_link {
            EntryKind::Other
        } else {
            EntryKind::File
        },
        encrypted: encrypted && entry.has_stream(),
    }
}

// Header decoding happens inside ArchiveReader::new, before entry limits can
// apply. Keep both its input and the sum of declared coder outputs bounded.
const MAX_7Z_HEADER_MEMORY: u64 = 64 * 1024 * 1024;
const MAX_7Z_HEADER_BYTES: u64 = 16 * 1024 * 1024;
/// Tighter bound when the caller restricts decoder memory (server use): the
/// parsed header holds one record per entry, so a 16 MiB header can mean
/// millions of entries and hundreds of MiB before the entry limit is checkable.
/// 2 MiB comfortably covers the 10,000 entries the importer accepts.
const MAX_7Z_HEADER_BYTES_RESTRICTED: u64 = 2 * 1024 * 1024;

struct SevenZHeader<'a> {
    bytes: &'a [u8],
}

impl<'a> SevenZHeader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], ArchiveError> {
        let bytes = self.bytes;
        self.skip(count)?;
        Ok(&bytes[..count])
    }

    fn skip(&mut self, count: usize) -> Result<(), ArchiveError> {
        self.bytes = self
            .bytes
            .get(count..)
            .ok_or_else(|| unreadable("truncated 7z header"))?;
        Ok(())
    }

    fn byte(&mut self) -> Result<u8, ArchiveError> {
        let byte = *self
            .bytes
            .first()
            .ok_or_else(|| unreadable("truncated 7z header"))?;
        self.skip(1)?;
        Ok(byte)
    }

    fn expect(&mut self, expected: u8) -> Result<(), ArchiveError> {
        if self.byte()? != expected {
            return Err(unreadable("unsupported 7z header structure"));
        }
        Ok(())
    }

    fn number(&mut self) -> Result<u64, ArchiveError> {
        let first = self.byte()?;
        let mut mask = 0x80;
        let mut value = 0;
        for i in 0..8 {
            if first & mask == 0 {
                return Ok(value | (u64::from(first & (mask - 1)) << (8 * i)));
            }
            value |= u64::from(self.byte()?) << (8 * i);
            mask >>= 1;
        }
        Ok(value)
    }

    fn count(&mut self) -> Result<usize, ArchiveError> {
        let count = self.number()?;
        if count > self.bytes.len() as u64 {
            return Err(unreadable("7z header count exceeds available bytes"));
        }
        Ok(count as usize)
    }

    fn digests(&mut self, count: usize) -> Result<(), ArchiveError> {
        let defined = if self.byte()? != 0 {
            count
        } else {
            let mut defined = 0;
            for start in (0..count).step_by(8) {
                let bits = self.byte()?;
                for bit in 0..(count - start).min(8) {
                    defined += usize::from(bits & (0x80 >> bit) != 0);
                }
            }
            defined
        };
        self.skip(defined.checked_mul(4).ok_or(ArchiveError::LimitExceeded)?)
    }

    fn folder_outputs(&mut self, memory_limit: u64) -> Result<usize, ArchiveError> {
        let coders = self.count()?;
        let mut memory = 0u64;
        let mut inputs = 0usize;
        let mut outputs = 0usize;
        for _ in 0..coders {
            let flags = self.byte()?;
            if flags & 0xc0 != 0 || flags & 0x0f == 0 {
                return Err(unreadable("unsupported 7z header coder"));
            }
            let id = self.take(usize::from(flags & 0x0f))?;
            let (coder_inputs, coder_outputs) = if flags & 0x10 == 0 {
                (1, 1)
            } else {
                (self.count()?, self.count()?)
            };
            inputs = inputs
                .checked_add(coder_inputs)
                .ok_or(ArchiveError::LimitExceeded)?;
            outputs = outputs
                .checked_add(coder_outputs)
                .ok_or(ArchiveError::LimitExceeded)?;
            if inputs > MAX_7Z_HEADER_BYTES as usize || outputs > MAX_7Z_HEADER_BYTES as usize {
                return Err(ArchiveError::LimitExceeded);
            }
            let props = if flags & 0x20 != 0 {
                let len = self.count()?;
                self.take(len)?
            } else {
                &[]
            };
            memory = memory.saturating_add(sevenz_coder_memory(id, props).unwrap_or(0));
            if memory > memory_limit {
                return Err(ArchiveError::MemoryLimit);
            }
        }
        let pairs = outputs
            .checked_sub(1)
            .ok_or_else(|| unreadable("7z coder has no output"))?;
        let packed = inputs
            .checked_sub(pairs)
            .ok_or_else(|| unreadable("invalid 7z stream counts"))?;
        if pairs > self.bytes.len() / 2 {
            return Err(unreadable("truncated 7z bind pairs"));
        }
        // OrderedCoderIter follows output index -> input index. Each stream
        // can participate only once, so the graph is disjoint chains or cycles.
        let mut bound = vec![false; inputs];
        let mut next = vec![u32::MAX; outputs];
        for _ in 0..pairs {
            let input = self.number()?;
            let output = self.number()?;
            if input >= inputs as u64 || output >= outputs as u64 {
                return Err(unreadable("invalid 7z bind pair"));
            }
            if bound[input as usize] || next[output as usize] != u32::MAX {
                return Err(unreadable("duplicate 7z bind pair index"));
            }
            bound[input as usize] = true;
            next[output as usize] = input as u32; // bounded by MAX_7Z_HEADER_BYTES
        }
        // Walk from every unbound index. A cycle has no such start, even
        // when disconnected from the packed stream the decoder will use.
        let mut remaining = pairs;
        for start in 0..outputs {
            if bound.get(start) == Some(&true) {
                continue;
            }
            let mut index = start;
            while index < outputs && next[index] != u32::MAX {
                remaining -= 1;
                index = next[index] as usize;
            }
        }
        if remaining != 0 {
            return Err(unreadable("cyclic 7z bind pairs"));
        }
        if packed != 1 {
            for _ in 0..packed {
                if self.number()? >= inputs as u64 {
                    return Err(unreadable("invalid 7z packed stream"));
                }
            }
        }
        Ok(outputs)
    }
}

#[cfg(test)]
fn check_7z_encoded_header(bytes: &[u8]) -> Result<(), ArchiveError> {
    check_7z_encoded_header_with(bytes, MAX_7Z_HEADER_BYTES, MAX_7Z_HEADER_MEMORY)
}

fn check_7z_encoded_header_with(
    bytes: &[u8],
    max_bytes: u64,
    memory_limit: u64,
) -> Result<(), ArchiveError> {
    let mut header = SevenZHeader { bytes };
    header.expect(0x17)?; // kEncodedHeader
    let mut section = header.byte()?;
    if section == 0x06 {
        // kPackInfo
        header.number()?; // pack position
        let streams = header.count()?;
        section = header.byte()?;
        if section == 0x09 {
            // kSize
            for _ in 0..streams {
                header.number()?;
            }
            section = header.byte()?;
        }
        if section == 0x0a {
            // kCRC
            header.digests(streams)?;
            section = header.byte()?;
        }
        if section != 0 {
            return Err(unreadable("invalid 7z PackInfo"));
        }
        section = header.byte()?;
    }
    if section != 0x07 {
        return Err(unreadable("missing 7z UnpackInfo"));
    }
    header.expect(0x0b)?; // kFolder
    let folders = header.count()?;
    header.expect(0)?; // external folder definitions cannot be checked here
    let mut outputs = 0usize;
    for _ in 0..folders {
        outputs = outputs
            .checked_add(header.folder_outputs(memory_limit)?)
            .ok_or(ArchiveError::LimitExceeded)?;
    }
    header.expect(0x0c)?; // kCodersUnpackSize
    let mut unpacked = 0u64;
    for _ in 0..outputs {
        unpacked = unpacked
            .checked_add(header.number()?)
            .ok_or(ArchiveError::LimitExceeded)?;
        if unpacked > max_bytes {
            return Err(ArchiveError::LimitExceeded);
        }
    }
    // The remaining CRC/substream metadata cannot increase coder output sizes;
    // let the library validate it, including ordinary solid-header layouts.
    Ok(())
}

#[cfg(test)]
fn check_7z_header<R: Read + Seek>(reader: &mut R) -> Result<(), ArchiveError> {
    check_7z_header_with(reader, MAX_7Z_HEADER_BYTES, MAX_7Z_HEADER_MEMORY)
}

fn check_7z_header_with<R: Read + Seek>(
    reader: &mut R,
    max_bytes: u64,
    memory_limit: u64,
) -> Result<(), ArchiveError> {
    let mut signature = [0u8; 32];
    reader.read_exact(&mut signature)?;
    if &signature[..6] != b"7z\xbc\xaf\x27\x1c" || signature[6] != 0 {
        return Err(unreadable("invalid 7z signature"));
    }
    let offset = u64::from_le_bytes(signature[12..20].try_into().unwrap());
    let size = u64::from_le_bytes(signature[20..28].try_into().unwrap());
    if size > max_bytes {
        return Err(ArchiveError::LimitExceeded);
    }
    // A missing start header enables the library's recovery scan, whose guessed
    // header would not have passed this check.
    if size == 0 {
        return Err(unreadable("missing 7z next header"));
    }
    let start = 32u64
        .checked_add(offset)
        .ok_or(ArchiveError::LimitExceeded)?;
    let end = start.checked_add(size).ok_or(ArchiveError::LimitExceeded)?;
    if end > reader.seek(SeekFrom::End(0))? {
        return Err(unreadable("7z header outside archive"));
    }
    reader.seek(SeekFrom::Start(start))?;
    let mut header = vec![0; size as usize];
    reader.read_exact(&mut header)?;
    if header[0] == 0x17 {
        check_7z_encoded_header_with(&header, max_bytes, memory_limit)?;
    }
    reader.rewind()?;
    Ok(())
}

/// Upper bound for the memory the decoder of `coder` may reserve, `None` for
/// methods that need no noteworthy amount (copy, filters, bzip2). Read from the
/// coder properties like the library does: the LZMA/LZMA2 dictionary and the PPMd
/// model are sized by what the header declares, so the declared value is the
/// number to bound (a decoder may use less, e.g. a dictionary capped by the data).
fn sevenz_coder_memory(id: &[u8], props: &[u8]) -> Option<u64> {
    use sevenz_rust2::EncoderMethod;
    if id == EncoderMethod::ID_LZMA2 {
        let bits = u64::from(*props.first()?);
        return Some(match bits {
            40.. => u64::from(u32::MAX),
            _ => (2 | (bits & 1)) << (bits / 2 + 11),
        });
    }
    if id == EncoderMethod::ID_LZMA {
        let dict = props.get(1..5)?;
        return Some(u64::from(u32::from_le_bytes(dict.try_into().ok()?)));
    }
    if id == EncoderMethod::ID_PPMD {
        let mem = props.get(1..5)?;
        return Some(u64::from(u32::from_le_bytes(mem.try_into().ok()?)));
    }
    None
}

fn open_7z(
    path: &Path,
    memory_limit: Option<u64>,
) -> Result<(sevenz_rust2::ArchiveReader<BufReader<File>>, bool), ArchiveError> {
    let mut file = BufReader::new(File::open(path)?);
    let header_bytes = if memory_limit.is_some() {
        MAX_7Z_HEADER_BYTES_RESTRICTED
    } else {
        MAX_7Z_HEADER_BYTES
    };
    let limit = memory_limit.unwrap_or(1024 * 1024 * 1024);
    check_7z_header_with(&mut file, header_bytes, limit.min(MAX_7Z_HEADER_MEMORY))?;
    let mut reader = sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
        .map_err(sevenz_error)?;
    // The library defaults to one worker per CPU for LZMA2. Each worker decodes a
    // whole packet into its own buffer, so a few KiB of zeros can cost hundreds of
    // MiB of resident memory. A single thread streams through the dictionary only.
    reader.set_thread_count(1);
    // The memory sum below budgets each coder once. Match the decoder's
    // actual traversal without assuming one input per coder (e.g. BCJ2).
    for block in &reader.archive().blocks {
        let mut seen = vec![false; block.coders.len()];
        for (index, _) in block.ordered_coder_iter() {
            if seen[index] {
                return Err(unreadable("repeated 7z coder"));
            }
            seen[index] = true;
        }
    }
    // LZMA/LZMA2 reserve memory up to the unpacked size of the block (at most the
    // dictionary size). So limit the block sizes BEFORE decoding - `sevenz-rust2`
    // itself has no memory limit.
    let too_large = reader.archive().blocks.iter().any(|block| {
        block
            .coders
            .iter()
            .any(|c| block.get_unpack_size_for_coder(c) > MAX_UNPACKED_BYTES)
    });
    if too_large {
        return Err(ArchiveError::LimitExceeded);
    }
    // The coders of one block run as a chain at the same time, so their memory
    // adds up; blocks are decoded one after the other, so the largest block counts.
    // A malformed property (too short to read) is rejected by the library at
    // decode time; only the declared sizes matter here.
    let hungry = reader.archive().blocks.iter().any(|block| {
        block
            .coders
            .iter()
            .filter_map(|c| sevenz_coder_memory(c.encoder_method_id(), c.properties()))
            .fold(0u64, u64::saturating_add)
            > limit
    });
    if hungry {
        return Err(ArchiveError::MemoryLimit);
    }
    let encrypted = reader.archive().blocks.iter().any(|block| {
        block
            .coders
            .iter()
            .any(|c| c.encoder_method_id() == sevenz_rust2::EncoderMethod::ID_AES256_SHA256)
    });
    Ok((reader, encrypted))
}

fn list_7z(path: &Path, memory_limit: Option<u64>) -> Result<Vec<EntryMeta>, ArchiveError> {
    let (reader, encrypted) = open_7z(path, memory_limit)?;
    Ok(reader
        .archive()
        .files
        .iter()
        .take(MAX_ENTRIES + 1)
        .map(|e| sevenz_meta(e, encrypted))
        .collect())
}

fn extract_7z(path: &Path, ex: &mut Extractor<'_>) -> Result<(), ArchiveError> {
    let (mut reader, encrypted) = open_7z(path, ex.sevenz_memory_limit())?;
    if encrypted {
        return Err(ArchiveError::Encrypted);
    }
    // The library expects its own error type in the callback - we park our error
    // here and abort with Ok(false).
    let mut failure: Option<ArchiveError> = None;
    let result = reader.for_each_entries(|entry, data| {
        let meta = sevenz_meta(entry, false);
        let outcome = match ex.prepare(&meta) {
            Ok(Some(target)) => ex.write_from(&target, data),
            Ok(None) => ex.drain(data),
            Err(e) => Err(e),
        };
        match outcome {
            Ok(()) => Ok(true),
            Err(e) => {
                failure = Some(e);
                Ok(false)
            }
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    result.map_err(sevenz_error)
}

// ---------- RAR ----------

fn rar_error(e: unrar::error::UnrarError) -> ArchiveError {
    use unrar::error::Code;
    match e.code {
        Code::MissingPassword | Code::BadPassword => ArchiveError::Encrypted,
        Code::UnknownFormat => ArchiveError::Unsupported(e.to_string()),
        Code::ECreate | Code::EWrite | Code::EClose => {
            ArchiveError::Io(std::io::Error::other(e.to_string()))
        }
        _ => unreadable(e),
    }
}

fn rar_meta(header: &unrar::FileHeader) -> EntryMeta {
    let attr = header.file_attr;
    let is_link = attr & S_IFMT == S_IFLNK || attr & WIN_REPARSE_POINT != 0;
    EntryMeta {
        name: header.filename.to_string_lossy().to_string(),
        size: header.unpacked_size,
        kind: if header.is_directory() {
            EntryKind::Directory
        } else if is_link {
            EntryKind::Other
        } else {
            EntryKind::File
        },
        encrypted: header.is_encrypted(),
    }
}

fn reject_multipart(path: &Path) -> Result<(), ArchiveError> {
    if unrar::Archive::new(path).is_multipart() {
        return Err(ArchiveError::Unsupported(
            "mehrteilige RAR-Archive werden nicht unterstuetzt".to_string(),
        ));
    }
    Ok(())
}

fn list_rar(path: &Path) -> Result<Vec<EntryMeta>, ArchiveError> {
    reject_multipart(path)?;
    let archive = unrar::Archive::new(path)
        .open_for_listing()
        .map_err(rar_error)?;
    let mut out = Vec::new();
    for header in archive {
        out.push(rar_meta(&header.map_err(rar_error)?));
        if out.len() > MAX_ENTRIES {
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, PartialEq, Eq)]
enum RarEntryDecision {
    /// Size fits - the entry may be read into memory.
    Read,
    /// The data read matches the header - write it.
    Write,
    /// Data length differs from the header (typically file copy/hardlink entries
    /// that deliver no data in test mode) - don't write.
    Skip,
}

/// `actual == None`: check BEFORE reading, `Some(len)`: after.
fn rar_entry_decision(
    declared: u64,
    actual: Option<usize>,
) -> Result<RarEntryDecision, ArchiveError> {
    match actual {
        None if declared > MAX_RAR_ENTRY_BYTES => Err(ArchiveError::LimitExceeded),
        None => Ok(RarEntryDecision::Read),
        Some(len) if len as u64 == declared => Ok(RarEntryDecision::Write),
        Some(_) => Ok(RarEntryDecision::Skip),
    }
}

/// Reads every RAR entry into memory in test mode (see module docs) and writes
/// it through the extractor. Budget and entry size are checked BEFORE reading.
fn extract_rar(path: &Path, ex: &mut Extractor<'_>) -> Result<(), ArchiveError> {
    reject_multipart(path)?;
    let mut archive = unrar::Archive::new(path)
        .open_for_processing()
        .map_err(rar_error)?;
    while let Some(header) = archive.read_header().map_err(rar_error)? {
        let meta = rar_meta(header.entry());
        archive = match ex.prepare(&meta)? {
            Some(target) => {
                rar_entry_decision(meta.size, None)?;
                ex.ensure_budget_for(meta.size)?;
                let (data, next) = header.read().map_err(rar_error)?;
                match rar_entry_decision(meta.size, Some(data.len()))? {
                    RarEntryDecision::Write => ex.write_from(&target, &mut &data[..])?,
                    _ => ex.skip_unsafe(&meta.name),
                }
                next
            }
            None => header.skip().map_err(rar_error)?,
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded_header_fixture(sizes: &[u64]) -> Vec<u8> {
        fn number(out: &mut Vec<u8>, value: u64) {
            out.push(0xff);
            out.extend_from_slice(&value.to_le_bytes());
        }
        let mut header = vec![0x17, 0x06];
        number(&mut header, 0);
        number(&mut header, sizes.len() as u64);
        header.push(0x09);
        for _ in sizes {
            number(&mut header, 0);
        }
        header.extend_from_slice(&[0, 0x07, 0x0b]);
        number(&mut header, sizes.len() as u64);
        header.push(0);
        for _ in sizes {
            header.extend_from_slice(&[1, 0x21, 0x21, 1, 16]);
        }
        header.push(0x0c);
        for size in sizes {
            number(&mut header, *size);
        }
        header.extend_from_slice(&[0, 0]);
        let mut signature = b"7z\xbc\xaf\x27\x1c\x00\x04".to_vec();
        signature.extend_from_slice(&[0; 4]);
        signature.extend_from_slice(&0u64.to_le_bytes());
        signature.extend_from_slice(&(header.len() as u64).to_le_bytes());
        signature.extend_from_slice(&[0; 4]);
        signature.extend_from_slice(&header);
        signature
    }

    // Three tiny LZMA2 coders, with no payload. [1,0,1,1] walks 0 -> 1 -> 1.
    fn graph_streams(pairs: [u8; 4]) -> Vec<u8> {
        let mut streams = vec![6, 0, 1, 9, 0, 0, 7, 11, 1, 0, 3];
        streams.extend([0x21, 0x21, 1, 0].repeat(3));
        streams.extend(pairs);
        streams.extend([12, 0, 0, 0, 0, 8, 0, 0]);
        streams
    }

    #[test]
    fn sevenz_encoded_header_checks_bind_graph() {
        let check = |pairs| check_7z_encoded_header(&[vec![0x17], graph_streams(pairs)].concat());
        check([1, 0, 2, 1]).unwrap();
        for pairs in [[1, 0, 1, 1], [1, 0, 2, 0], [1, 2, 2, 1]] {
            assert!(check(pairs).is_err(), "{pairs:?}");
        }
    }

    fn data_block_fixture(streams: Vec<u8>) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> [u8; 4] {
            let mut crc = flate2::Crc::new();
            crc.update(bytes);
            crc.sum().to_le_bytes()
        }
        let header = [vec![1, 4], streams, vec![5, 1, 0, 0]].concat();
        let mut start = 0u64.to_le_bytes().to_vec();
        start.extend((header.len() as u64).to_le_bytes());
        start.extend(crc(&header));
        let mut bytes = b"7z\xbc\xaf\x27\x1c\x00\x04".to_vec();
        bytes.extend(crc(&start));
        bytes.extend(start);
        bytes.extend(header);
        bytes
    }

    fn check_data_block(name: &str, bytes: &[u8]) -> Result<(), ArchiveError> {
        let path = std::env::temp_dir().join(format!("{name}-{}.7z", std::process::id()));
        std::io::Write::write_all(&mut File::create_new(&path).unwrap(), bytes).unwrap();
        let result = open_7z(&path, None).map(drop);
        std::fs::remove_file(path).unwrap();
        result
    }

    #[test]
    fn sevenz_data_block_accepts_bcj_filters() {
        // LZMA2 feeds the first filter input. BCJ2 has three more packed inputs.
        let bcj = vec![
            6, 0, 1, 9, 0, 0, 7, 11, 1, 0, 2, 0x21, 0x21, 1, 0,
            4, 3, 3, 1, 3, 1, 0, 12, 0, 0, 0, 8, 0, 0,
        ];
        let bcj2 = vec![
            6, 0, 4, 9, 0, 0, 0, 0, 0, 7, 11, 1, 0, 2, 0x21, 0x21, 1, 0,
            0x14, 3, 3, 1, 0x1b, 4, 1, 1, 0, 0, 2, 3, 4, 12, 0, 0, 0, 8, 0, 0,
        ];
        check_data_block("bcj", &data_block_fixture(bcj)).unwrap();
        check_data_block("bcj2", &data_block_fixture(bcj2)).unwrap();
    }

    #[test]
    fn sevenz_data_block_rejects_repeated_coder() {
        let bytes = data_block_fixture(graph_streams([1, 0, 1, 1]));
        let reader = sevenz_rust2::ArchiveReader::new(
            std::io::Cursor::new(&bytes),
            sevenz_rust2::Password::empty(),
        )
        .unwrap();
        assert_eq!(
            reader.archive().blocks[0]
                .ordered_coder_iter()
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            [0, 1, 1]
        );
        let result = check_data_block("repeated-coder", &bytes);
        assert!(matches!(result, Err(ArchiveError::Unreadable(_))));
    }

    #[test]
    fn sevenz_rejects_large_encoded_header_before_decoder() {
        let dir = std::env::temp_dir().join(format!(
            "encoded-header-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("header.7z");
        // No compressed payload or valid CRC: reaching the decoder would return
        // Unreadable, so LimitExceeded proves rejection before decoding.
        std::fs::write(&path, encoded_header_fixture(&[33_554_432])).unwrap();
        let result = open_7z(&path, None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(result, Err(ArchiveError::LimitExceeded)));
    }

    #[test]
    fn sevenz_header_limits_total_output_and_accepts_boundary() {
        for sizes in [
            &[MAX_7Z_HEADER_BYTES][..],
            &[MAX_7Z_HEADER_BYTES / 2; 2][..],
        ] {
            let bytes = encoded_header_fixture(sizes);
            let mut reader = std::io::Cursor::new(bytes);
            check_7z_header(&mut reader).unwrap();
            assert_eq!(reader.position(), 0);
        }
        let bytes = encoded_header_fixture(&[MAX_7Z_HEADER_BYTES / 2, MAX_7Z_HEADER_BYTES / 2 + 1]);
        assert!(matches!(
            check_7z_header(&mut std::io::Cursor::new(bytes)),
            Err(ArchiveError::LimitExceeded)
        ));
    }

    #[test]
    fn sevenz_header_rejects_truncated_external_and_overflowing_metadata() {
        let bytes = encoded_header_fixture(&[32]);
        let header = &bytes[32..];
        for end in 0..header.len() - 2 {
            assert!(
                check_7z_encoded_header(&header[..end]).is_err(),
                "prefix {end}"
            );
        }
        let mut external = header.to_vec();
        let folder_marker = external.windows(2).position(|w| w == [0x07, 0x0b]).unwrap();
        external[folder_marker + 2 + 9] = 1;
        assert!(check_7z_encoded_header(&external).is_err());
        let mut overflow = bytes.clone();
        overflow[12..20].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(
            check_7z_header(&mut std::io::Cursor::new(overflow)),
            Err(ArchiveError::LimitExceeded)
        ));
        let mut missing = bytes;
        missing[8..32].fill(0);
        assert!(check_7z_header(&mut std::io::Cursor::new(missing)).is_err());
        let mut huge_count = SevenZHeader { bytes: &[0xff; 9] };
        assert!(huge_count.count().is_err());
    }

    #[test]
    fn limited_reader_passes_data_up_to_the_limit_and_flags_more() {
        let exceeded = Rc::new(TarFlags::default());
        let mut exact = LimitedReader {
            inner: &b"abcd"[..],
            remaining: 4,
            exceeded: exceeded.clone(),
        };
        let mut out = Vec::new();
        exact.read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abcd");
        assert!(!exceeded.exceeded.get());

        let mut too_much = LimitedReader {
            inner: &b"abcdef"[..],
            remaining: 4,
            exceeded: exceeded.clone(),
        };
        let mut out = Vec::new();
        assert!(too_much.read_to_end(&mut out).is_err());
        assert!(exceeded.exceeded.get());
    }

    #[test]
    fn rar_entry_decision_limits_size_and_skips_entries_without_matching_data() {
        // Before reading: oversized entries are never loaded into memory.
        assert!(matches!(
            rar_entry_decision(MAX_RAR_ENTRY_BYTES + 1, None),
            Err(ArchiveError::LimitExceeded)
        ));
        assert!(matches!(
            rar_entry_decision(MAX_RAR_ENTRY_BYTES, None),
            Ok(RarEntryDecision::Read)
        ));
        // After reading: file copy/hardlink entries have a header size but no data.
        assert!(matches!(
            rar_entry_decision(18, Some(0)),
            Ok(RarEntryDecision::Skip)
        ));
        assert!(matches!(
            rar_entry_decision(18, Some(17)),
            Ok(RarEntryDecision::Skip)
        ));
        assert!(matches!(
            rar_entry_decision(18, Some(18)),
            Ok(RarEntryDecision::Write)
        ));
        assert!(matches!(
            rar_entry_decision(0, Some(0)),
            Ok(RarEntryDecision::Write)
        ));
    }

    #[test]
    fn sevenz_meta_detects_symlinks_and_reparse_points() {
        // Unix symlink via SEVENZ_UNIX_EXTENSION
        let mut entry = sevenz_rust2::ArchiveEntry::new_file("link.stl");
        entry.has_windows_attributes = true;
        entry.windows_attributes = SEVENZ_UNIX_EXTENSION | (0o120777 << 16);
        assert_eq!(
            sevenz_meta(&entry, false).kind,
            EntryKind::Other,
            "Unix symlink"
        );

        // Windows reparse point (symlink/junction)
        let mut entry = sevenz_rust2::ArchiveEntry::new_file("link.stl");
        entry.has_windows_attributes = true;
        entry.windows_attributes = WIN_REPARSE_POINT;
        assert_eq!(
            sevenz_meta(&entry, false).kind,
            EntryKind::Other,
            "Windows reparse"
        );

        // Regular file (not a link)
        let mut entry = sevenz_rust2::ArchiveEntry::new_file("teil.stl");
        entry.has_windows_attributes = true;
        entry.windows_attributes = SEVENZ_UNIX_EXTENSION | (0o100644 << 16);
        assert_eq!(
            sevenz_meta(&entry, false).kind,
            EntryKind::File,
            "Regular file"
        );
    }

    #[test]
    fn sevenz_bounds_dictionary_before_archive_reader() {
        let dir = crate::unique_test_dir("dictionary");
        let path = dir.join("header.7z");
        // Invalid CRC and no payload: ArchiveReader would reject this as unreadable.
        for (property, limit) in [(40, None), (28, Some(32 * 1024 * 1024))] {
            let mut bytes = encoded_header_fixture(&[1]);
            let coder = bytes
                .windows(5)
                .position(|w| w == [1, 0x21, 0x21, 1, 16])
                .unwrap();
            bytes[coder + 4] = property;
            std::fs::write(&path, bytes).unwrap();
            let result = open_7z(&path, limit);
            assert!(matches!(result, Err(ArchiveError::MemoryLimit)));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
