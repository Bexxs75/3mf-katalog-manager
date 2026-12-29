use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    formats, is_blocked_path, origin, safe_relative_path, ArchiveError, ArchiveFormat, EntryKind,
    EntryMeta, ExtractOptions, MAX_ENTRIES,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractStats {
    pub skipped_entries: Vec<(String, String)>,
    pub written_files: u32,
    /// When merging: the file already existed and was NOT touched.
    pub existing_skipped: u32,
    /// Unsafe or impossible entries (zip slip, links, protected target paths, ...).
    pub unsafe_skipped: u32,
    /// Blocked file types (executables, shortcuts, ...).
    pub blocked_skipped: u32,
    /// Safe file entries the caller's `keep` filter declined to write.
    pub filtered_skipped: u32,
}

/// Result of a successful extraction. Keeps the list of all paths created in
/// this run, so the caller can still clean up completely after a LATER error
/// (e.g. in the database).
#[derive(Debug)]
pub struct Extraction {
    pub stats: ExtractStats,
    pub stripped_root: Option<String>,
    created: Vec<PathBuf>,
}

impl Extraction {
    pub fn created_paths(&self) -> &[PathBuf] {
        &self.created
    }
    /// Counts files written in this run that the caller does not treat as content
    /// (`is_content` false), without platform metadata: that is noise the user never
    /// asked for and would only be alarmed by. Folders are not counted.
    pub fn count_written_files_not_matching(
        &self,
        dest: &Path,
        is_content: impl Fn(&Path) -> bool,
    ) -> u32 {
        self.created
            .iter()
            .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()))
            .filter(|path| {
                let rel = crate::safe_file::strip_root(path, dest)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                !is_platform_metadata(&rel) && !is_content(path)
            })
            .count() as u32
    }
    /// Regular files written in this run, without platform metadata. Symlinks and
    /// folders are not included. Lets the caller sort the files by type.
    pub fn written_files(&self, dest: &Path) -> Vec<PathBuf> {
        self.created
            .iter()
            .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()))
            .filter(|path| {
                !is_platform_metadata(
                    &crate::safe_file::strip_root(path, dest)
                        .unwrap_or(path)
                        .to_string_lossy()
                        .replace('\\', "/"),
                )
            })
            .cloned()
            .collect()
    }
    /// Removes everything this run created - in reverse order, so folders are removed
    /// after their content. Files/folders that existed before are never touched.
    pub fn rollback(self) {
        remove_created(&self.created);
    }
}

fn remove_created(created: &[PathBuf]) {
    for path in created.iter().rev() {
        let result = match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => fs::remove_dir(path),
            Ok(_) => fs::remove_file(path),
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!(target: "archive", "Rollback konnte {} nicht entfernen: {error}", path.display());
            }
        }
    }
}

/// Metadata does not decide whether a download has one enclosing folder.
/// It is still extracted/blocked by the normal rules, without losing content.
fn is_platform_metadata(name: &str) -> bool {
    name.split('/').any(|part| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "__macosx" | ".ds_store" | "thumbs.db" | "desktop.ini"
        )
    })
}

fn single_root(entries: &[EntryMeta]) -> Option<String> {
    let mut root: Option<String> = None;
    for entry in entries {
        let name = entry.name.replace('\\', "/");
        if is_platform_metadata(&name) {
            continue;
        }
        let (first, rest) = name.split_once('/').unwrap_or((&name, ""));
        if first.is_empty()
            || first == "."
            || first == ".."
            || (rest.is_empty() && entry.kind != EntryKind::Directory)
        {
            return None;
        }
        match &root {
            Some(root) if root != first => return None,
            None => root = Some(first.to_string()),
            _ => {}
        }
    }
    root
}

/// The only place that writes to disk while extracting.
pub(super) struct Extractor<'g> {
    root: PathBuf,
    stripped_root: Option<String>,
    byte_limit: u64,
    written_bytes: u64,
    entries_seen: usize,
    /// `false` = the path is in a protected area (decided by the caller, see
    /// `commands::reject_if_sensitive_path`).
    guard: &'g dyn Fn(&Path) -> bool,
    cancel: Option<&'g AtomicBool>,
    deadline: Option<std::time::Instant>,
    keep: Option<&'g dyn Fn(&Path) -> bool>,
    sevenz_memory_limit: Option<u64>,
    /// Origin mark of the archive, copied onto every file.
    origin_mark: Option<Vec<u8>>,
    created: Vec<PathBuf>,
    stats: ExtractStats,
}

impl<'g> Extractor<'g> {
    fn new(
        root: &Path,
        merge: bool,
        options: &ExtractOptions<'g>,
        guard: &'g dyn Fn(&Path) -> bool,
        origin_mark: Option<Vec<u8>>,
    ) -> Result<Self, ArchiveError> {
        if !guard(root) {
            return Err(ArchiveError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Zielordner liegt in einem geschuetzten Bereich: {}",
                    root.display()
                ),
            )));
        }
        let mut extractor = Extractor {
            root: root.to_path_buf(),
            stripped_root: None,
            byte_limit: options.byte_limit,
            written_bytes: 0,
            entries_seen: 0,
            guard,
            cancel: options.cancel,
            deadline: options.deadline,
            keep: options.keep,
            sevenz_memory_limit: options.sevenz_memory_limit,
            origin_mark,
            created: Vec::new(),
            stats: ExtractStats::default(),
        };
        match fs::symlink_metadata(root) {
            Ok(meta) if merge && meta.is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(ArchiveError::Io(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("Zielordner existiert bereits: {}", root.display()),
                )))
            }
            Err(_) => {
                fs::create_dir(root)?;
                extractor.created.push(root.to_path_buf());
            }
        }
        Ok(extractor)
    }

    /// Creates `rel` (relative to `root`) level by level. `false` if a level already
    /// exists as a file or symlink or is protected - then NOTHING may be written below
    /// it (otherwise a user-created symlink in the merge folder could redirect the
    /// target).
    fn ensure_dir(&mut self, rel: &Path) -> Result<bool, ArchiveError> {
        let mut current = self.root.clone();
        for component in rel.components() {
            current.push(component);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Ok(false),
                Ok(_) => {}
                Err(_) => {
                    if !(self.guard)(&current) {
                        return Ok(false);
                    }
                    fs::create_dir(&current)?;
                    self.created.push(current.clone());
                }
            }
        }
        Ok(true)
    }

    /// Target path for a file entry, or `None` if it is skipped. Folder entries are
    /// created here directly. Counts EVERY entry against `MAX_ENTRIES` - even though
    /// `inspect` already checked, the archive may have been replaced since.
    pub(super) fn prepare(&mut self, meta: &EntryMeta) -> Result<Option<PathBuf>, ArchiveError> {
        self.check_cancel()?;
        self.entries_seen += 1;
        if self.entries_seen > MAX_ENTRIES {
            return Err(ArchiveError::TooManyEntries);
        }
        let normalized = meta.name.replace('\\', "/");
        let stripped = self
            .stripped_root
            .as_ref()
            .and_then(|root| normalized.strip_prefix(&format!("{root}/")));
        let name = stripped.unwrap_or(&normalized);
        // Check the original too: stripping must not turn an executable bundle,
        // absolute path or traversal into an acceptable destination.
        let Some(original) = safe_relative_path(&meta.name) else {
            self.stats.unsafe_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "unsafe".into()));
            return Ok(None);
        };
        if meta.kind == EntryKind::Other {
            self.stats.unsafe_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "unsafe".into()));
            return Ok(None);
        }
        if is_blocked_path(&original) {
            self.stats.blocked_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "blocked".into()));
            return Ok(None);
        }
        if meta.kind == EntryKind::Directory
            && (stripped == Some("") || self.stripped_root.as_deref() == Some(normalized.as_str()))
        {
            return Ok(None);
        }
        let Some(rel) = safe_relative_path(name) else {
            self.stats.unsafe_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "unsafe".into()));
            return Ok(None);
        };
        if is_blocked_path(&rel) {
            self.stats.blocked_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "blocked".into()));
            return Ok(None);
        }
        if meta.kind == EntryKind::Directory {
            if !self.ensure_dir(&rel)? {
                self.stats.unsafe_skipped += 1;
                self.stats
                    .skipped_entries
                    .push((meta.name.clone(), "unsafe".into()));
            }
            return Ok(None);
        }
        if meta.encrypted {
            return Err(ArchiveError::Encrypted);
        }
        if self.keep.is_some_and(|keep| !keep(&rel)) {
            self.stats.filtered_skipped += 1;
            return Ok(None);
        }
        if let Some(parent) = rel.parent() {
            if !self.ensure_dir(parent)? {
                self.stats.unsafe_skipped += 1;
                self.stats
                    .skipped_entries
                    .push((meta.name.clone(), "unsafe".into()));
                return Ok(None);
            }
        }
        let target = self.root.join(&rel);
        if fs::symlink_metadata(&target).is_ok() {
            self.stats.existing_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "existing".into()));
            return Ok(None);
        }
        if !(self.guard)(&target) {
            self.stats.unsafe_skipped += 1;
            self.stats
                .skipped_entries
                .push((meta.name.clone(), "unsafe".into()));
            return Ok(None);
        }
        Ok(Some(target))
    }

    /// Writes streamed and counts the ACTUALLY written bytes against the budget.
    /// `create_new` guarantees that nothing is overwritten and no symlink at the
    /// target is followed.
    pub(super) fn write_from(
        &mut self,
        target: &Path,
        reader: &mut dyn Read,
    ) -> Result<(), ArchiveError> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // Never executable, whatever permissions the archive brings.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o644);
        let mut file = options.open(target)?;
        self.created.push(target.to_path_buf());
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            self.check_cancel()?;
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            self.written_bytes += n as u64;
            if self.written_bytes > self.byte_limit {
                return Err(ArchiveError::LimitExceeded);
            }
            file.write_all(&buf[..n])?;
        }
        // The archive may be deleted after extracting: the file must really be complete.
        crate::safe_file::sync_at(file, target)?;
        self.finish_file(target);
        Ok(())
    }

    pub(super) fn check_cancel(&self) -> Result<(), ArchiveError> {
        if self.cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            return Err(ArchiveError::Cancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            return Err(ArchiveError::TimedOut);
        }
        Ok(())
    }

    pub(super) fn sevenz_memory_limit(&self) -> Option<u64> {
        self.sevenz_memory_limit
    }

    /// Reads and discards the data of an entry that is not written. Some formats
    /// (7z solid blocks) deliver all entries of a block through ONE decoder, so
    /// unread data of a skipped entry would shift every following entry.
    pub(super) fn drain(&self, reader: &mut dyn Read) -> Result<(), ArchiveError> {
        let mut buf = [0u8; 64 * 1024];
        loop {
            self.check_cancel()?;
            if reader.read(&mut buf)? == 0 {
                return Ok(());
            }
        }
    }

    fn finish_file(&mut self, target: &Path) {
        if let Some(mark) = &self.origin_mark {
            origin::apply(target, mark);
        }
        self.stats.written_files += 1;
    }

    /// Counts an entry a format adapter may not write after `prepare` after all
    /// (e.g. a RAR reference entry without data).
    pub(super) fn skip_unsafe(&mut self, name: &str) {
        self.stats
            .skipped_entries
            .push((name.into(), "unsafe".into()));
        self.stats.unsafe_skipped += 1;
    }

    /// Checks whether `size` bytes fit into the remaining budget. Called BEFORE writing to prevent an overrun.
    pub(super) fn ensure_budget_for(&self, size: u64) -> Result<(), ArchiveError> {
        if self.written_bytes.saturating_add(size) > self.byte_limit {
            return Err(ArchiveError::LimitExceeded);
        }
        Ok(())
    }
}

/// Extracts `archive` to `dest`. With `merge == false`, `dest` must not exist
/// yet. `guard` is asked for `dest` and every path to be created (`false` =
/// protected, don't create). On ANY error, everything this run created is removed
/// before the error is returned.
pub fn extract_archive(
    archive: &Path,
    format: ArchiveFormat,
    dest: &Path,
    merge: bool,
    byte_limit: u64,
    guard: &dyn Fn(&Path) -> bool,
) -> Result<Extraction, ArchiveError> {
    extract_archive_with(
        archive,
        format,
        dest,
        merge,
        &ExtractOptions::new(byte_limit),
        guard,
    )
}

/// `extract_archive` with the extra restrictions of `ExtractOptions`.
pub fn extract_archive_with(
    archive: &Path,
    format: ArchiveFormat,
    dest: &Path,
    merge: bool,
    options: &ExtractOptions<'_>,
    guard: &dyn Fn(&Path) -> bool,
) -> Result<Extraction, ArchiveError> {
    let entries = formats::list(archive, format, options.sevenz_memory_limit)?;
    if entries.len() > MAX_ENTRIES {
        return Err(ArchiveError::TooManyEntries);
    }
    let stripped_root = single_root(&entries);
    let mut extractor = Extractor::new(dest, merge, options, guard, origin::read(archive))?;
    extractor.stripped_root = stripped_root;
    match formats::extract(archive, format, &mut extractor) {
        Ok(()) => Ok(Extraction {
            stats: extractor.stats,
            stripped_root: extractor.stripped_root,
            created: extractor.created,
        }),
        Err(e) => {
            remove_created(&extractor.created);
            Err(e)
        }
    }
}
