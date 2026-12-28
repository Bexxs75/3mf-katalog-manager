use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Seek};

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use quick_xml::XmlVersion;
use zip::ZipArchive;

use super::error::ThreeMfError;
use super::model_xml::{
    parse_model_xml_reader, parse_model_xml_reader_with_preview, Object, ParsedModel,
    MAX_PREVIEW_TRIANGLES,
};
use super::paint::Dialect;

const RELS_PATH: &str = "_rels/.rels";
const MODEL_RELATIONSHIP_TYPE: &str =
    "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
const THUMBNAIL_RELATIONSHIP_TYPE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail";
const DEFAULT_MODEL_PATH: &str = "3D/3dmodel.model";
const FALLBACK_THUMBNAIL_PATHS: [&str; 2] =
    ["Metadata/thumbnail.png", "3D/Thumbnails/thumbnail.png"];
// Limits against zip bombs (unpacked size per entry).
// High-resolution slicer projects need more room; streaming enforces the cap without retaining XML.
const MAX_MODEL_XML_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_THUMBNAIL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RELS_XML_BYTES: u64 = 16 * 1024 * 1024;
/// For `Metadata/model_settings.config` and `Metadata/slice_info.config`.
pub(super) const MAX_CONFIG_XML_BYTES: u64 = 16 * 1024 * 1024;
/// Limit for the sum of ALL unpacked resources, so many entries just below their
/// individual limit can't together use arbitrary memory.
const MAX_TOTAL_UNPACKED_BYTES: u64 = 3 * 1024 * 1024 * 1024;
/// Maximum number of referenced `.model` files (Production Extension), so many
/// small files neither bypass the budget nor make resolving take forever.
/// Slicer projects with many parts keep one file per object: a real catalog
/// holds projects with up to 49 of them, so the limit leaves room above that.
const MAX_REFERENCED_MODELS: usize = 128;

#[cfg(test)]
thread_local! {
    /// Lets tests use a small total budget without a multi-gigabyte test file (thread-local).
    static TEST_MAX_TOTAL_UNPACKED_BYTES: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

fn max_total_unpacked_bytes() -> u64 {
    #[cfg(test)]
    {
        if let Some(max) = TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.get()) {
            return max;
        }
    }
    MAX_TOTAL_UNPACKED_BYTES
}

fn check_total_budget(total_unpacked: u64) -> Result<(), ThreeMfError> {
    let max = max_total_unpacked_bytes();
    if total_unpacked > max {
        return Err(ThreeMfError::ResourceLimitExceeded(format!(
            "Gesamtgroesse der entpackten Paket-Ressourcen ueberschreitet {max} Bytes"
        )));
    }
    Ok(())
}

pub struct PackageParts {
    pub root_model: ParsedModel,
    /// 3MF "Production Extension" files store extra objects in separate ZIP
    /// entries (referenced via p:path). The key is the normalized entry path
    /// (no leading '/').
    pub referenced_models: HashMap<String, ParsedModel>,
    pub thumbnail: Option<Vec<u8>>,
    pub plate_count: Option<u32>,
    pub plate_assignments: super::plates::PlateAssignments,
    pub slice_info: Option<super::slice_info::SliceInfo>,
    /// Print data (settings, plates, slice state); only read on the metadata path, `None` for the preview.
    pub print_info: Option<super::print_info::PrintInfo>,
    /// Bambu Studio / OrcaSlicer filament colors; only read for the preview.
    pub slicer_colors: super::slicer_colors::SlicerColors,
}

impl PackageParts {
    /// Looks up an object by the file it was declared in (`None` = root model) and
    /// its local ID. Object IDs are only unique within a single file, hence the
    /// per-file lookup.
    pub fn lookup_object(&self, file: Option<&str>, object_id: &str) -> Option<&Object> {
        match file {
            None => self.root_model.objects.get(object_id),
            Some(path) => self.referenced_models.get(path)?.objects.get(object_id),
        }
    }
}

pub fn read_package<R: Read + Seek>(reader: R) -> Result<PackageParts, ThreeMfError> {
    read_package_inner(reader, None, None)
}

/// Geometry needs the original limit error; metadata import retains its fallback.
pub fn read_geometry_package<R: Read + Seek>(reader: R) -> Result<PackageParts, ThreeMfError> {
    read_package_inner(reader, Some(MAX_PREVIEW_TRIANGLES), None)
}

/// Geometry read like [`read_geometry_package`], with `max_triangles` per model file instead of the
/// preview ceiling (for a view that simplifies what it reads).
pub fn read_geometry_package_capped<R: Read + Seek>(
    reader: R,
    max_triangles: usize,
) -> Result<PackageParts, ThreeMfError> {
    read_package_inner(reader, Some(max_triangles), None)
}

/// Geometry read with the web budgets instead of the desktop ones.
pub(crate) fn read_web_geometry_package<R: Read + Seek>(
    reader: R,
    limits: crate::import::files::WebImportLimits,
) -> Result<PackageParts, ThreeMfError> {
    read_package_inner(reader, Some(MAX_PREVIEW_TRIANGLES), Some(limits))
}

pub(crate) fn read_web_package<R: Read + Seek>(
    reader: R,
    limits: crate::import::files::WebImportLimits,
) -> Result<PackageParts, ThreeMfError> {
    read_package_inner(reader, None, Some(limits))
}

/// Bound central-directory allocation before zip constructs its in-memory index.
/// Shared by desktop and web; ordinary slicer projects are far below this cap.
const MAX_ZIP_ENTRIES: u64 = 10_000;
fn check_zip_entry_count(reader: &mut (impl Read + Seek)) -> Result<(), ThreeMfError> {
    use std::io::SeekFrom;
    let malformed = || {
        ThreeMfError::Zip(zip::result::ZipError::InvalidArchive(
            "invalid end of central directory".into(),
        ))
    };
    let limit = || ThreeMfError::ResourceLimitExceeded("ZIP entry limit (10000) exceeded".into());
    let length = reader.seek(SeekFrom::End(0))?;
    let tail_len = length.min(65_535 + 22 + 20 + 56) as usize;
    reader.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0; tail_len];
    reader.read_exact(&mut tail)?;
    let u16_at = |bytes: &[u8], at| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    let u64_at = |bytes: &[u8], at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let end = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&at| {
            &tail[at..at + 4] == b"PK\x05\x06"
                && at + 22 + u16_at(&tail, at + 20) as usize == tail.len()
        })
        .ok_or_else(malformed)?;
    let disk_count = u16_at(&tail, end + 8);
    let total = u16_at(&tail, end + 10);
    // Even when ZIP64 is present, reject oversized non-sentinel classic counts.
    if [disk_count, total]
        .iter()
        .any(|&n| n != u16::MAX && n as u64 > MAX_ZIP_ENTRIES)
    {
        return Err(limit());
    }
    if end >= 20 && &tail[end - 20..end - 16] == b"PK\x06\x07" {
        let offset = u64_at(&tail, end - 12);
        let locator = length - tail_len as u64 + end as u64 - 20;
        if offset.checked_add(56).is_none_or(|n| n > locator) {
            return Err(malformed());
        }
        reader.seek(SeekFrom::Start(offset))?;
        let mut record = [0; 56];
        reader.read_exact(&mut record)?;
        if &record[..4] != b"PK\x06\x06"
            || u64_at(&record, 4) < 44
            || offset
                .checked_add(12)
                .and_then(|n| n.checked_add(u64_at(&record, 4)))
                != Some(locator)
        {
            return Err(malformed());
        }
        if u64_at(&record, 24) > MAX_ZIP_ENTRIES || u64_at(&record, 32) > MAX_ZIP_ENTRIES {
            return Err(limit());
        }
    } else if disk_count == u16::MAX || total == u16::MAX {
        return Err(limit());
    }
    reader.seek(SeekFrom::Start(0))?;
    Ok(())
}

fn read_package_inner<R: Read + Seek>(
    mut reader: R,
    preview_cap: Option<usize>,
    web: Option<crate::import::files::WebImportLimits>,
) -> Result<PackageParts, ThreeMfError> {
    // A geometry read carries the triangle ceiling of its view; the metadata read has none.
    let geometry = preview_cap.is_some();
    check_zip_entry_count(&mut reader)?;
    let mut archive = ZipArchive::new(reader)?;

    // Validate actual decompression, including unused entries and lying ZIP size fields,
    // before parsing. This streams to a sink and never retains the unpacked archive.
    if let Some(limits) = web {
        // Reject obviously oversized previews before inflating even the first
        // entry. Smaller declared sizes still require the counted preflight.
        if geometry
            && archive
                .decompressed_size()
                .is_some_and(|size| size > u128::from(limits.max_unpacked_bytes))
        {
            return Err(ThreeMfError::UnpackedLimit(limits.max_unpacked_bytes));
        }
        let mut remaining = limits.max_unpacked_bytes;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            if entry.size() > remaining {
                return Err(ThreeMfError::UnpackedLimit(limits.max_unpacked_bytes));
            }
            let count = std::io::copy(
                &mut (&mut entry).take(remaining.saturating_add(1)),
                &mut std::io::sink(),
            )?;
            remaining = remaining
                .checked_sub(count)
                .ok_or(ThreeMfError::UnpackedLimit(limits.max_unpacked_bytes))?;
        }
    }
    let mut mesh_remaining = web.map(|limits| (limits.max_vertices, limits.max_triangles));

    // Counts EVERY resource read from the ZIP, including _rels/.rels and the slicer configs.
    let mut total_unpacked: u64 = 0;

    let (plate_count, plates_bytes, plate_assignments) =
        super::plates::read_plate_metadata(&mut archive);
    total_unpacked += plates_bytes;
    check_total_budget(total_unpacked)?;

    // One reading of slice_info.config serves both the stored slice info and the print data.
    let (slice_detection, slice_info_bytes) =
        super::slice_info::read_slice_info_detailed(&mut archive);
    total_unpacked += slice_info_bytes;
    check_total_budget(total_unpacked)?;

    let mut print_info = None;
    if !geometry {
        let (info, bytes) =
            super::print_info::read_print_info(&mut archive, &slice_detection, &plate_assignments);
        print_info = Some(info);
        total_unpacked += bytes;
        check_total_budget(total_unpacked)?;
    }

    let mut slicer_colors = super::slicer_colors::SlicerColors::default();
    if geometry {
        let (colors, bytes) = super::slicer_colors::read_slicer_colors(&mut archive);
        slicer_colors = colors;
        total_unpacked += bytes;
        check_total_budget(total_unpacked)?;
    }

    let (model_path, thumbnail_path, rels_bytes) = resolve_relationships(&mut archive);
    total_unpacked += rels_bytes;
    check_total_budget(total_unpacked)?;
    let model_path = model_path.unwrap_or_else(|| DEFAULT_MODEL_PATH.to_string());

    let root_model = match read_model_entry_limited(
        &mut archive,
        &model_path,
        MAX_MODEL_XML_BYTES,
        &mut total_unpacked,
        preview_cap,
        &mut mesh_remaining,
        Dialect::default(),
    ) {
        Ok(model) => model,
        Err(
            err @ (ThreeMfError::Xml(_)
            | ThreeMfError::InvalidGeometry(_)
            | ThreeMfError::InvalidTransform(_)
            | ThreeMfError::VertexLimit(_)
            | ThreeMfError::TriangleLimit(_)
            | ThreeMfError::ResourceLimitExceeded(_)),
        ) => return Err(err),
        Err(err @ ThreeMfError::EntryTooLarge { .. }) if geometry => return Err(err),
        Err(_) => match read_model_entry_limited(
            &mut archive,
            DEFAULT_MODEL_PATH,
            MAX_MODEL_XML_BYTES,
            &mut total_unpacked,
            preview_cap,
            &mut mesh_remaining,
            Dialect::default(),
        ) {
            Ok(model) => model,
            Err(
                err @ (ThreeMfError::Xml(_)
                | ThreeMfError::InvalidGeometry(_)
                | ThreeMfError::InvalidTransform(_)
                | ThreeMfError::VertexLimit(_)
                | ThreeMfError::TriangleLimit(_)
                | ThreeMfError::ResourceLimitExceeded(_)),
            ) => return Err(err),
            Err(err @ ThreeMfError::EntryTooLarge { .. }) if geometry => return Err(err),
            Err(_) => return Err(ThreeMfError::MissingRootModel),
        },
    };

    // The part files rarely repeat the Application entry, so they follow the root.
    let paint_dialect = root_model.metadata.get("Application").and_then(|a| Dialect::from_application(a)).unwrap_or_default();
    let mut referenced_models: HashMap<String, ParsedModel> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: Vec<String> = referenced_paths(&root_model);
    let mut referenced_count: usize = 0;

    // Resolve iteratively until a fixpoint instead of a single pass: every newly
    // read file can contain new, unknown p:path references itself (multi-stage
    // slicer output). `visited` prevents endless loops on circular references.
    while let Some(path) = queue.pop() {
        if !visited.insert(path.clone()) {
            continue;
        }
        referenced_count += 1;
        if referenced_count > MAX_REFERENCED_MODELS {
            return Err(ThreeMfError::ResourceLimitExceeded(format!(
                "Zu viele referenzierte Modelldateien (> {MAX_REFERENCED_MODELS})"
            )));
        }
        // Missing or broken references are tolerated, an oversized entry is not:
        // otherwise the limit could be bypassed with references just too large, which
        // would then silently be missing.
        let parsed = match read_model_entry_limited(
            &mut archive,
            &path,
            MAX_MODEL_XML_BYTES,
            &mut total_unpacked,
            preview_cap,
            &mut mesh_remaining,
            paint_dialect,
        ) {
            Ok(model) => model,
            Err(
                err @ (ThreeMfError::EntryTooLarge { .. }
                | ThreeMfError::VertexLimit(_)
                | ThreeMfError::TriangleLimit(_)
                | ThreeMfError::ResourceLimitExceeded(_)),
            ) => return Err(err),
            Err(_) => {
                if web.is_none() {
                    log::warn!(target: "3mf", "referenced model file missing or not parseable, skipped: {path}");
                }
                continue;
            }
        };
        for referenced in referenced_paths(&parsed) {
            if !visited.contains(&referenced) {
                queue.push(referenced);
            }
        }
        referenced_models.insert(path, parsed);
    }

    let mut thumbnail = thumbnail_path
        .and_then(|p| read_entry_to_bytes(&mut archive, &p, MAX_THUMBNAIL_BYTES).ok());
    if thumbnail.is_none() {
        for candidate in FALLBACK_THUMBNAIL_PATHS {
            if let Ok(bytes) = read_entry_to_bytes(&mut archive, candidate, MAX_THUMBNAIL_BYTES) {
                thumbnail = Some(bytes);
                break;
            }
        }
    }
    if let Some(thumb) = &thumbnail {
        total_unpacked += thumb.len() as u64;
        check_total_budget(total_unpacked)?;
    }

    Ok(PackageParts {
        root_model,
        referenced_models,
        plate_count,
        plate_assignments,
        slice_info: slice_detection.info,
        print_info,
        thumbnail,
        slicer_colors,
    })
}

/// Collects all p:path references of a parsed model file (from
/// `<build><item p:path=".."/>` as well as nested `<component p:path=".."/>`).
fn referenced_paths(model: &ParsedModel) -> Vec<String> {
    let mut paths = Vec::new();
    for item in &model.build_items {
        if let Some(path) = &item.path {
            paths.push(path.clone());
        }
    }
    for object in model.objects.values() {
        for component in &object.components {
            if let Some(path) = &component.path {
                paths.push(path.clone());
            }
        }
    }
    paths
}

/// Independent of the full-package limit, so even a very low configured limit
/// can still yield a thumbnail. All optional reads, including failures, share it.
const MAX_WEB_METADATA_BYTES: u64 = 64 * 1024 * 1024;

pub(super) struct EntryBudget {
    pub remaining: u64,
    root: Option<String>,
}

impl EntryBudget {
    pub fn unrestricted_total() -> Self {
        Self {
            remaining: u64::MAX,
            root: None,
        }
    }

    pub fn bytes<R: Read + Seek>(
        &mut self,
        archive: &mut ZipArchive<R>,
        path: &str,
        cap: u64,
    ) -> Result<Vec<u8>, ThreeMfError> {
        if self.root.as_deref() == Some(path) || path.to_ascii_lowercase().ends_with(".model") {
            return Err(ThreeMfError::MissingRootModel);
        }
        if self.remaining == 0 {
            return Err(ThreeMfError::ResourceLimitExceeded(
                "metadata budget exhausted".into(),
            ));
        }
        let file = archive.by_name(path)?;
        let max = cap.min(self.remaining);
        reject_oversized_entry(path, file.size(), max)?;
        self.read(path, file, max)
    }

    fn read(&mut self, path: &str, file: impl Read, max: u64) -> Result<Vec<u8>, ThreeMfError> {
        let mut bytes = Vec::new();
        let result = file.take(max.saturating_add(1)).read_to_end(&mut bytes);
        let consumed = bytes.len() as u64;
        self.remaining = self.remaining.saturating_sub(consumed);
        result?;
        reject_oversized_entry(path, consumed, max)?;
        Ok(bytes)
    }

    fn text<R: Read + Seek>(
        &mut self,
        archive: &mut ZipArchive<R>,
        path: &str,
        cap: u64,
    ) -> Result<String, ThreeMfError> {
        String::from_utf8(self.bytes(archive, path, cap)?)
            .map_err(|e| ThreeMfError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
    }
}

pub(crate) struct WebMetadata {
    pub thumbnail: Option<Vec<u8>>,
    pub plate_count: Option<u32>,
    pub slice_info: Option<super::slice_info::SliceInfo>,
    pub print_info: super::print_info::PrintInfo,
}

pub(crate) fn read_web_metadata<R: Read + Seek>(
    mut reader: R,
) -> Result<WebMetadata, ThreeMfError> {
    check_zip_entry_count(&mut reader)?;
    let mut archive = ZipArchive::new(reader)?;
    if archive.len() as u64 > MAX_ZIP_ENTRIES {
        return Err(ThreeMfError::ResourceLimitExceeded(
            "ZIP entry limit exceeded".into(),
        ));
    }
    let mut budget = EntryBudget {
        remaining: MAX_WEB_METADATA_BYTES,
        root: None,
    };
    let (model, thumbnail, _) = budget
        .text(&mut archive, RELS_PATH, MAX_RELS_XML_BYTES)
        .map(|xml| parse_relationships(&xml))
        .unwrap_or_default();
    // Only the central directory and root presence are required. Skipped entries
    // (including the model XML) are deliberately not decompressed or validated.
    let root = model
        .as_deref()
        .filter(|path| archive.index_for_name(path).is_some())
        .unwrap_or(DEFAULT_MODEL_PATH);
    if root.ends_with('/') || root == RELS_PATH || archive.index_for_name(root).is_none() {
        return Err(ThreeMfError::MissingRootModel);
    }
    budget.root = Some(root.to_owned());
    let thumbnail = thumbnail
        .as_deref()
        .into_iter()
        .chain(FALLBACK_THUMBNAIL_PATHS)
        .chain(["Metadata/plate_1.png"])
        .find_map(|path| budget.bytes(&mut archive, path, MAX_THUMBNAIL_BYTES).ok());
    let (plate_count, _, assignments) = super::plates::parse_plate_metadata(budget.text(
        &mut archive,
        "Metadata/model_settings.config",
        MAX_CONFIG_XML_BYTES,
    ));
    let (slice, _) = super::slice_info::parse_detection(
        budget.text(
            &mut archive,
            "Metadata/slice_info.config",
            MAX_CONFIG_XML_BYTES,
        ),
        super::print_info::PRINT_TIME_SOURCES,
        true,
    );
    let (print_info, _) = super::print_info::read_budgeted(
        &mut archive,
        &slice,
        &assignments,
        &super::print_info::Sources::SHIPPED,
        &mut budget,
    );
    Ok(WebMetadata {
        thumbnail,
        plate_count,
        slice_info: slice.info,
        print_info,
    })
}

fn resolve_relationships<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> (Option<String>, Option<String>, u64) {
    let Ok(rels_xml) = read_entry_to_string(archive, RELS_PATH, MAX_RELS_XML_BYTES) else {
        return (None, None, 0);
    };
    parse_relationships(&rels_xml)
}

fn parse_relationships(rels_xml: &str) -> (Option<String>, Option<String>, u64) {
    let rels_bytes = rels_xml.len() as u64;

    let mut model_path = None;
    let mut thumbnail_path = None;

    let mut reader = Reader::from_str(rels_xml);
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == b"Relationship" => {
                let mut rel_type = None;
                let mut target = None;
                for attr in e.attributes().flatten() {
                    match attr.key.as_ref() {
                        b"Type" => {
                            rel_type = attr
                                .normalized_value(XmlVersion::Implicit1_0)
                                .ok()
                                .map(|v| v.into_owned())
                        }
                        b"Target" => {
                            target = attr
                                .normalized_value(XmlVersion::Implicit1_0)
                                .ok()
                                .map(|v| v.into_owned())
                        }
                        _ => {}
                    }
                }
                if let (Some(rel_type), Some(target)) = (rel_type, target) {
                    let normalized = target.trim_start_matches('/').to_string();
                    if rel_type == MODEL_RELATIONSHIP_TYPE {
                        model_path = Some(normalized);
                    } else if rel_type == THUMBNAIL_RELATIONSHIP_TYPE {
                        thumbnail_path = Some(normalized);
                    }
                }
            }
            _ => {}
        }
    }

    (model_path, thumbnail_path, rels_bytes)
}

// Count decompressed bytes before the XML parser can allocate for them. One
// lookahead byte distinguishes a full entry from a silently truncated one.
struct ModelReader<'a, R> {
    inner: R,
    read: u64,
    max: u64,
    total: &'a mut u64,
    exceeded_entry: bool,
    exceeded_total: bool,
}

impl<R: Read> Read for ModelReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let remaining = self
            .max
            .saturating_sub(self.read)
            .min(max_total_unpacked_bytes().saturating_sub(*self.total));
        let len = buf.len().min(remaining.saturating_add(1) as usize);
        let n = self.inner.read(&mut buf[..len])?;
        self.read += n as u64;
        *self.total += n as u64;
        self.exceeded_entry = self.read > self.max;
        self.exceeded_total = *self.total > max_total_unpacked_bytes();
        if self.exceeded_entry || self.exceeded_total {
            return Err(std::io::Error::other("model resource limit exceeded"));
        }
        Ok(n)
    }
}

#[cfg(test)]
fn read_model_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    max: u64,
    total: &mut u64,
    preview: bool,
) -> Result<ParsedModel, ThreeMfError> {
    let cap = preview.then_some(MAX_PREVIEW_TRIANGLES);
    read_model_entry_limited(archive, path, max, total, cap, &mut None, Dialect::default())
}

fn read_model_entry_limited<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    max: u64,
    total: &mut u64,
    preview_cap: Option<usize>,
    mesh_remaining: &mut Option<(usize, usize)>,
    dialect: Dialect,
) -> Result<ParsedModel, ThreeMfError> {
    let preview = preview_cap.is_some();
    let file = archive.by_name(path)?;
    reject_oversized_entry(path, file.size(), max)?;
    let mut source = ModelReader {
        inner: file,
        read: 0,
        max,
        total,
        exceeded_entry: false,
        exceeded_total: false,
    };
    let result = if let Some(limits) = mesh_remaining {
        super::model_xml::parse_model_xml_reader_with_limits(BufReader::new(&mut source), *limits, preview, dialect)
    } else if preview {
        parse_model_xml_reader_with_preview(BufReader::new(&mut source), preview_cap, dialect)
    } else {
        parse_model_xml_reader(BufReader::new(&mut source))
    };
    let result = match result {
        // Preserve ZIP read failures as I/O errors for the root fallback.
        Err(ThreeMfError::Xml(quick_xml::Error::Io(error))) => Err(ThreeMfError::Io(
            std::io::Error::new(error.kind(), error.to_string()),
        )),
        Err(
            error @ (ThreeMfError::Xml(_)
            | ThreeMfError::InvalidGeometry(_)
            | ThreeMfError::InvalidTransform(_)),
        ) => {
            // Broken references are tolerated, but their unread tail must not
            // bypass byte limits or ZIP integrity checks.
            match std::io::copy(&mut source, &mut std::io::sink()) {
                Ok(_) => Err(error),
                Err(error) => Err(ThreeMfError::Io(error)),
            }
        }
        other => other,
    };
    if source.exceeded_entry {
        return Err(ThreeMfError::EntryTooLarge {
            path: path.into(),
            size: source.read,
            max,
        });
    }
    check_total_budget(*source.total)?;
    if let (Ok(model), Some(remaining)) = (&result, mesh_remaining) {
        for object in model.objects.values() {
            if let Some(mesh) = &object.mesh {
                remaining.0 = remaining.0.saturating_sub(mesh.vertices.len());
                remaining.1 = remaining.1.saturating_sub(mesh.triangles.len());
            }
        }
    }
    result
}

pub(super) fn read_entry_to_string<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    max_bytes: u64,
) -> Result<String, ThreeMfError> {
    let file = archive.by_name(path)?;
    reject_oversized_entry(path, file.size(), max_bytes)?;
    let mut contents = String::new();
    file.take(max_bytes).read_to_string(&mut contents)?;
    Ok(contents)
}

fn read_entry_to_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, ThreeMfError> {
    let file = archive.by_name(path)?;
    reject_oversized_entry(path, file.size(), max_bytes)?;
    let mut contents = Vec::new();
    file.take(max_bytes).read_to_end(&mut contents)?;
    Ok(contents)
}

/// The declared size isn't trustworthy, the real barrier is `Read::take` while
/// reading. This check gives honestly oversized entries a clear error message
/// instead of a truncated file.
fn reject_oversized_entry(path: &str, size: u64, max_bytes: u64) -> Result<(), ThreeMfError> {
    if size > max_bytes {
        return Err(ThreeMfError::EntryTooLarge {
            path: path.to_string(),
            size,
            max: max_bytes,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    const ROOT_MODEL_XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <build>
    <item p:path="/3D/Objects/object_1.model" objectid="1"/>
  </build>
</model>"##;

    const CHILD_MODEL_XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0"/>
          <vertex x="1" y="0" z="0"/>
          <vertex x="0" y="1" z="0"/>
        </vertices>
        <triangles>
          <triangle v1="0" v2="1" v3="2"/>
        </triangles>
      </mesh>
    </object>
  </resources>
</model>"##;

    const CHILD_WITH_NESTED_REF_XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <resources>
    <object id="1" type="model">
      <components>
        <component p:path="/3D/Objects/object_2.model" objectid="9"/>
      </components>
    </object>
  </resources>
</model>"##;

    const GRANDCHILD_MODEL_XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="9" type="model">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0"/>
          <vertex x="1" y="0" z="0"/>
          <vertex x="0" y="1" z="0"/>
        </vertices>
        <triangles>
          <triangle v1="0" v2="1" v3="2"/>
        </triangles>
      </mesh>
    </object>
  </resources>
</model>"##;

    fn build_multi_file_zip(extra_files: &[(&str, &str)]) -> Vec<u8> {
        let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/>
</Relationships>"#;

        let content_types_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>"#;

        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = SimpleFileOptions::default();

            zip.start_file("[Content_Types].xml", options).unwrap();
            zip.write_all(content_types_xml.as_bytes()).unwrap();

            zip.start_file("_rels/.rels", options).unwrap();
            zip.write_all(rels_xml.as_bytes()).unwrap();

            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(ROOT_MODEL_XML.as_bytes()).unwrap();

            for (path, xml) in extra_files {
                zip.start_file(*path, options).unwrap();
                zip.write_all(xml.as_bytes()).unwrap();
            }

            zip.finish().unwrap();
        }
        buf
    }

    fn build_zip_with_referenced_models(count: usize) -> Vec<u8> {
        let items: String = (1..=count)
            .map(|i| format!(r#"<item p:path="/3D/Objects/object_{i}.model" objectid="{i}"/>"#))
            .collect();
        let root = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"><build>{items}</build></model>"#
        );
        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = SimpleFileOptions::default();
            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(root.as_bytes()).unwrap();
            for i in 1..=count {
                zip.start_file(format!("3D/Objects/object_{i}.model"), options)
                    .unwrap();
                zip.write_all(CHILD_MODEL_XML.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf
    }

    #[test]
    fn projects_with_many_part_files_load_up_to_the_limit() {
        let package =
            read_geometry_package(std::io::Cursor::new(build_zip_with_referenced_models(60)))
                .unwrap();
        assert_eq!(package.referenced_models.len(), 60);
        let too_many = build_zip_with_referenced_models(MAX_REFERENCED_MODELS + 1);
        assert!(matches!(
            read_geometry_package(std::io::Cursor::new(too_many)),
            Err(ThreeMfError::ResourceLimitExceeded(_))
        ));
    }

    #[test]
    fn round3_eocd_entry_limit_precedes_zip_allocation() {
        let mut bytes = vec![0u8; 22];
        bytes[..4].copy_from_slice(b"PK\x05\x06");
        bytes[8..10].copy_from_slice(&10001u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&10001u16.to_le_bytes());
        // No central directory at all: the resource rejection must precede ZIP parsing.
        assert!(matches!(
            read_package(std::io::Cursor::new(bytes)),
            Err(ThreeMfError::ResourceLimitExceeded(_))
        ));
    }

    #[test]
    fn round3_zip64_entry_limit_and_classic_boundary() {
        for count in [10_000u64, 10_001, u64::MAX] {
            let mut bytes = vec![0u8; 56 + 20 + 22];
            bytes[..4].copy_from_slice(b"PK\x06\x06");
            bytes[4..12].copy_from_slice(&44u64.to_le_bytes());
            bytes[24..32].copy_from_slice(&count.to_le_bytes());
            bytes[32..40].copy_from_slice(&count.to_le_bytes());
            bytes[56..60].copy_from_slice(b"PK\x06\x07");
            bytes[72..76].copy_from_slice(&1u32.to_le_bytes());
            bytes[76..80].copy_from_slice(b"PK\x05\x06");
            bytes[84..88].fill(255);
            let check = check_zip_entry_count(&mut std::io::Cursor::new(bytes));
            if count == 10_000 {
                assert!(check.is_ok());
            } else {
                assert!(matches!(check, Err(ThreeMfError::ResourceLimitExceeded(_))));
            }
        }
        let mut bytes = vec![0u8; 22 + 65_535];
        bytes[..4].copy_from_slice(b"PK\x05\x06");
        bytes[8..10].copy_from_slice(&10_000u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&10_000u16.to_le_bytes());
        bytes[20..22].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(check_zip_entry_count(&mut std::io::Cursor::new(&bytes)).is_ok());
        bytes[8..10].copy_from_slice(&10_001u16.to_le_bytes());
        assert!(matches!(
            check_zip_entry_count(&mut std::io::Cursor::new(bytes)),
            Err(ThreeMfError::ResourceLimitExceeded(_))
        ));
    }

    #[test]
    fn round3_truncated_eocd_and_invalid_zip64_offsets_are_rejected() {
        for length in 0..22 {
            assert!(check_zip_entry_count(&mut std::io::Cursor::new(vec![0; length])).is_err());
        }
        let mut bytes = vec![0u8; 42];
        bytes[..4].copy_from_slice(b"PK\x06\x07");
        bytes[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
        bytes[20..24].copy_from_slice(b"PK\x05\x06");
        assert!(check_zip_entry_count(&mut std::io::Cursor::new(bytes)).is_err());
    }

    /// ZIP with one highly compressible entry (mini zip bomb).
    fn build_zip_with_one_entry(path: &str, uncompressed_len: usize) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            zip.start_file(path, SimpleFileOptions::default()).unwrap();
            zip.write_all(&vec![b'A'; uncompressed_len]).unwrap();
            zip.finish().unwrap();
        }
        buf
    }

    #[test]
    fn oversized_root_model_keeps_its_size_error() {
        let mut bytes = build_zip_with_one_entry(DEFAULT_MODEL_PATH, 4);
        // Honest size rejection happens before decompression; no large allocation
        // is necessary to exercise the root-model fallback.
        let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        let local = bytes.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
        let size = ((MAX_MODEL_XML_BYTES + 1) as u32).to_le_bytes();
        bytes[central + 24..central + 28].copy_from_slice(&size);
        bytes[local + 22..local + 26].copy_from_slice(&size);
        assert!(matches!(
            read_geometry_package(std::io::Cursor::new(&bytes)),
            Err(ThreeMfError::EntryTooLarge { .. })
        ));
        assert!(matches!(
            read_package(std::io::Cursor::new(bytes)),
            Err(ThreeMfError::MissingRootModel)
        ));
    }

    #[test]
    fn streaming_checks_remainder_after_malformed_xml() {
        let xml = format!("<model></broken>{}", " ".repeat(50_000));
        let mut bytes = build_multi_file_zip(&[("3D/Objects/object_1.model", &xml)]);
        let central = bytes.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        bytes[central + 24..central + 28].copy_from_slice(&4_u32.to_le_bytes());
        let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut total = 0;
        // The ZIP library itself now refuses to read past the declared size, so
        // a lying header ends in a read error before our own counter trips. Either
        // way the entry is rejected and nothing beyond the limit is parsed.
        assert!(matches!(
            read_model_entry(
                &mut archive,
                "3D/Objects/object_1.model",
                16_000,
                &mut total,
                false
            ),
            Err(ThreeMfError::EntryTooLarge { .. } | ThreeMfError::Io(_))
        ));
        assert!(
            total <= 16_000,
            "no more than the limit may be consumed, got {total}"
        );
    }

    #[test]
    fn streaming_preserves_root_fallback_for_zip_read_errors() {
        let mut bytes = build_minimal_3mf_with_entries(SMALL_RELS_XML, &[]);
        let central = bytes.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        bytes[central + 16..central + 20].copy_from_slice(&0_u32.to_le_bytes());
        assert!(matches!(
            read_package(std::io::Cursor::new(bytes)),
            Err(ThreeMfError::MissingRootModel)
        ));
    }

    #[test]
    fn streaming_total_budget_counts_actual_bytes_across_entries() {
        let bytes = build_multi_file_zip(&[("3D/Objects/object_1.model", CHILD_MODEL_XML)]);
        let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut total = 0;
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| {
            c.set(Some(
                (ROOT_MODEL_XML.len() + CHILD_MODEL_XML.len() - 1) as u64,
            ))
        });
        let root = read_model_entry(
            &mut archive,
            DEFAULT_MODEL_PATH,
            MAX_MODEL_XML_BYTES,
            &mut total,
            false,
        );
        let child = read_model_entry(
            &mut archive,
            "3D/Objects/object_1.model",
            MAX_MODEL_XML_BYTES,
            &mut total,
            false,
        );
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));
        assert!(root.is_ok());
        assert!(matches!(child, Err(ThreeMfError::ResourceLimitExceeded(_))));
    }

    #[test]
    fn metadata_budget_charges_lookahead_and_failed_reads() {
        let mut budget = EntryBudget {
            remaining: 12,
            root: None,
        };
        let mut input = &b"123456789"[..];
        assert!(matches!(
            budget.read("image", &mut input, 4),
            Err(ThreeMfError::EntryTooLarge { .. })
        ));
        assert_eq!(input, b"6789");
        assert_eq!(budget.remaining, 7);
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("CRC"))
            }
        }
        assert!(budget.read("config", input.chain(Broken), 7).is_err());
        assert_eq!(budget.remaining, 3);
        let mut archive =
            ZipArchive::new(std::io::Cursor::new(build_zip_with_one_entry("image", 4))).unwrap();
        assert!(budget.bytes(&mut archive, "image", 16).is_err());
    }

    #[test]
    fn metadata_uses_default_model_when_relationship_target_is_missing() {
        let rels = format!(
            r#"<Relationships><Relationship Type="{MODEL_RELATIONSHIP_TYPE}" Target="/missing.model"/></Relationships>"#
        );
        let bytes = build_minimal_3mf_with_entries(&rels, &[("Metadata/thumbnail.png", "pic")]);
        read_package(std::io::Cursor::new(&bytes)).unwrap();
        let metadata = read_web_metadata(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(metadata.thumbnail.as_deref(), Some(&b"pic"[..]));
    }

    #[test]
    fn metadata_skips_model_even_when_aliased_as_thumbnail() {
        let rels = format!(
            r#"<Relationships><Relationship Type="{MODEL_RELATIONSHIP_TYPE}" Target="/custom.xml"/><Relationship Type="{THUMBNAIL_RELATIONSHIP_TYPE}" Target="/custom.xml"/></Relationships>"#
        );
        let bytes = build_minimal_3mf_with_entries(&rels, &[("custom.xml", "unvalidated model")]);
        let result = read_web_metadata(std::io::Cursor::new(bytes)).unwrap();
        assert!(result.thumbnail.is_none());
    }

    #[test]
    fn streaming_entry_rejects_a_dishonest_header() {
        let mut bytes = build_zip_with_one_entry(DEFAULT_MODEL_PATH, 4096);
        let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        let local = bytes.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
        bytes[central + 24..central + 28].copy_from_slice(&4_u32.to_le_bytes());
        bytes[local + 22..local + 26].copy_from_slice(&4_u32.to_le_bytes());
        let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut total = 0;
        // See streaming_checks_remainder_after_malformed_xml: the library may reject first.
        assert!(matches!(
            read_model_entry(&mut archive, DEFAULT_MODEL_PATH, 1024, &mut total, false),
            Err(ThreeMfError::EntryTooLarge { .. } | ThreeMfError::Io(_))
        ));
        assert!(
            total <= 1024,
            "no more than the limit may be consumed, got {total}"
        );
    }

    #[test]
    fn read_entry_rejects_an_entry_exceeding_the_size_limit() {
        let bytes = build_zip_with_one_entry("big.model", 4096);
        let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

        let too_big = read_entry_to_string(&mut archive, "big.model", 1024);
        assert!(
            matches!(too_big, Err(ThreeMfError::EntryTooLarge { .. })),
            "an entry above the cap must be rejected, got {too_big:?}"
        );

        let bytes_too_big = read_entry_to_bytes(&mut archive, "big.model", 1024);
        assert!(matches!(
            bytes_too_big,
            Err(ThreeMfError::EntryTooLarge { .. })
        ));

        // Below the limit everything stays as before.
        let ok = read_entry_to_bytes(&mut archive, "big.model", 8192).expect("within the cap");
        assert_eq!(ok.len(), 4096);
    }

    #[test]
    fn resolves_a_single_p_path_reference() {
        let bytes = build_multi_file_zip(&[("3D/Objects/object_1.model", CHILD_MODEL_XML)]);
        let package = read_package(std::io::Cursor::new(bytes)).expect("read should succeed");

        assert!(package
            .referenced_models
            .contains_key("3D/Objects/object_1.model"));
        let child = &package.referenced_models["3D/Objects/object_1.model"];
        assert!(child.objects.contains_key("1"));
    }

    #[test]
    fn skips_missing_referenced_file_without_failing() {
        let bytes = build_multi_file_zip(&[]);
        let package = read_package(std::io::Cursor::new(bytes)).expect("read should still succeed");

        assert!(package.referenced_models.is_empty());
        assert_eq!(package.root_model.build_items.len(), 1);
    }

    #[test]
    fn resolves_transitive_p_path_references_to_a_fixpoint() {
        let bytes = build_multi_file_zip(&[
            ("3D/Objects/object_1.model", CHILD_WITH_NESTED_REF_XML),
            ("3D/Objects/object_2.model", GRANDCHILD_MODEL_XML),
        ]);
        let package = read_package(std::io::Cursor::new(bytes)).expect("read should succeed");

        assert!(package
            .referenced_models
            .contains_key("3D/Objects/object_1.model"));
        assert!(package
            .referenced_models
            .contains_key("3D/Objects/object_2.model"));
    }

    /// 3MF with `count` tiny referenced models that together exceed a total budget
    /// shrunk for the test.
    fn build_multi_model_3mf_exceeding_total_budget(count: usize) -> Vec<u8> {
        let root_items: String = (0..count)
            .map(|i| format!(r#"<item p:path="/3D/Objects/object_{i}.model" objectid="1"/>"#))
            .collect::<Vec<_>>()
            .join("\n");
        let root_xml = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <build>
    {root_items}
  </build>
</model>"##
        );

        let extra_files: Vec<(String, String)> = (0..count)
            .map(|i| {
                (
                    format!("3D/Objects/object_{i}.model"),
                    CHILD_MODEL_XML.to_string(),
                )
            })
            .collect();
        let extra_files_ref: Vec<(&str, &str)> = extra_files
            .iter()
            .map(|(p, x)| (p.as_str(), x.as_str()))
            .collect();

        build_multi_file_zip_with_root(&root_xml, &extra_files_ref)
    }

    /// Like `build_multi_file_zip`, but allows a different root model XML (the fixed
    /// `ROOT_MODEL_XML` constant only covers exactly one referenced file).
    fn build_multi_file_zip_with_root(root_xml: &str, extra_files: &[(&str, &str)]) -> Vec<u8> {
        let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/>
</Relationships>"#;

        let content_types_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>"#;

        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = SimpleFileOptions::default();

            zip.start_file("[Content_Types].xml", options).unwrap();
            zip.write_all(content_types_xml.as_bytes()).unwrap();

            zip.start_file("_rels/.rels", options).unwrap();
            zip.write_all(rels_xml.as_bytes()).unwrap();

            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(root_xml.as_bytes()).unwrap();

            for (path, xml) in extra_files {
                zip.start_file(*path, options).unwrap();
                zip.write_all(xml.as_bytes()).unwrap();
            }

            zip.finish().unwrap();
        }
        buf
    }

    #[test]
    fn read_package_rejects_many_referenced_models_that_together_exceed_the_total_budget() {
        // Each model is far below the per-entry limit, the sum above 2000 bytes.
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(2000)));
        let bytes = build_multi_model_3mf_exceeding_total_budget(10);
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));

        assert!(
            result.is_err(),
            "die Summe aller entpackten Ressourcen ueberschreitet das Gesamtbudget, das muss abgelehnt werden"
        );
    }

    #[test]
    fn read_package_still_accepts_a_legitimate_multi_part_3mf_within_budget() {
        let bytes = build_multi_file_zip(&[("3D/Objects/object_1.model", CHILD_MODEL_XML)]);
        assert!(read_package(std::io::Cursor::new(bytes)).is_ok());
    }

    const MINIMAL_ROOT_MODEL_XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <build></build>
</model>"##;

    const SMALL_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/>
</Relationships>"#;

    /// Minimal 3MF with a custom `_rels/.rels` and extra entries, to inflate exactly
    /// one kind of resource.
    fn build_minimal_3mf_with_entries(rels_xml: &str, extra_entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = SimpleFileOptions::default();

            zip.start_file("_rels/.rels", options).unwrap();
            zip.write_all(rels_xml.as_bytes()).unwrap();

            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(MINIMAL_ROOT_MODEL_XML.as_bytes()).unwrap();

            for (path, content) in extra_entries {
                zip.start_file(*path, options).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            }

            zip.finish().unwrap();
        }
        buf
    }

    /// A `_rels/.rels` below its own limit but above the total budget must be
    /// counted and rejected.
    #[test]
    fn read_package_rejects_when_rels_alone_pushes_total_over_budget() {
        let padded_rels = format!("<!--{}-->{SMALL_RELS_XML}", "A".repeat(5000));
        assert!((padded_rels.len() as u64) < MAX_RELS_XML_BYTES);

        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(1000)));
        let bytes = build_minimal_3mf_with_entries(&padded_rels, &[]);
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));

        assert!(
            result.is_err(),
            "ein ueberdimensionierter _rels/.rels-Eintrag allein muss das Gesamtbudget ueberschreiten koennen"
        );
    }

    /// Same as above, but for `Metadata/model_settings.config` (`count_plates()`).
    #[test]
    fn read_package_rejects_when_model_settings_config_alone_pushes_total_over_budget() {
        let padded_config = "A".repeat(5000);
        assert!((padded_config.len() as u64) < MAX_CONFIG_XML_BYTES);

        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(1000)));
        let bytes = build_minimal_3mf_with_entries(
            SMALL_RELS_XML,
            &[("Metadata/model_settings.config", &padded_config)],
        );
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));

        assert!(
            result.is_err(),
            "ein ueberdimensionierter model_settings.config-Eintrag allein muss das Gesamtbudget ueberschreiten koennen"
        );
    }

    /// Same as above, but for `Metadata/slice_info.config` (`parse_slice_info()`).
    #[test]
    fn read_package_rejects_when_slice_info_config_alone_pushes_total_over_budget() {
        let padded_config = "A".repeat(5000);
        assert!((padded_config.len() as u64) < MAX_CONFIG_XML_BYTES);

        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(1000)));
        let bytes = build_minimal_3mf_with_entries(
            SMALL_RELS_XML,
            &[("Metadata/slice_info.config", &padded_config)],
        );
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));

        assert!(
            result.is_err(),
            "ein ueberdimensionierter slice_info.config-Eintrag allein muss das Gesamtbudget ueberschreiten koennen"
        );
    }

    fn read_with_small_budget(
        extra_entries: &[(&str, &str)],
    ) -> Result<PackageParts, ThreeMfError> {
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(1000)));
        let bytes = build_minimal_3mf_with_entries(SMALL_RELS_XML, extra_entries);
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));
        result
    }

    /// The print data readings count towards the total budget like their neighbours.
    #[test]
    fn read_package_rejects_when_project_settings_alone_push_total_over_budget() {
        let padded = format!(r#"{{"printer_model":"{}"}}"#, "A".repeat(5000));
        assert!((padded.len() as u64) < MAX_CONFIG_XML_BYTES);
        let header_only = r#"<config><header/></config>"#;
        let result = read_with_small_budget(&[
            ("Metadata/slice_info.config", header_only),
            ("Metadata/project_settings.config", &padded),
        ]);
        assert!(
            matches!(result, Err(ThreeMfError::ResourceLimitExceeded(_))),
            "padded settings must exceed the small budget"
        );
        // Counter-check: the same settings below the budget are read.
        let small = read_with_small_budget(&[
            ("Metadata/slice_info.config", header_only),
            (
                "Metadata/project_settings.config",
                r#"{"printer_model":"X"}"#,
            ),
        ])
        .unwrap();
        assert_eq!(
            small.print_info.unwrap().printer_model.as_deref(),
            Some("X")
        );
    }

    #[test]
    fn read_package_rejects_when_plate_json_alone_pushes_total_over_budget() {
        let padded = format!(r#"{{"first_layer_time":5.0,"pad":"{}"}}"#, "A".repeat(5000));
        let header_only = r#"<config><header/></config>"#;
        let result = read_with_small_budget(&[
            ("Metadata/slice_info.config", header_only),
            ("Metadata/plate_1.json", &padded),
        ]);
        assert!(
            matches!(result, Err(ThreeMfError::ResourceLimitExceeded(_))),
            "padded plate JSON must exceed the small budget"
        );
        let small = read_with_small_budget(&[
            ("Metadata/slice_info.config", header_only),
            ("Metadata/plate_1.json", r#"{"first_layer_time":5.0}"#),
        ])
        .unwrap();
        assert_eq!(
            small.print_info.unwrap().plates[0].first_layer_seconds,
            Some(5.0)
        );
    }

    /// Settings and plate JSON are only read on the metadata path, never for the preview.
    #[test]
    fn the_geometry_path_reads_no_print_data_and_the_metadata_path_does() {
        let bytes = build_minimal_3mf_with_entries(
            SMALL_RELS_XML,
            &[(
                "Metadata/project_settings.config",
                r#"{"printer_model":"X"}"#,
            )],
        );
        assert!(read_geometry_package(std::io::Cursor::new(bytes.clone()))
            .unwrap()
            .print_info
            .is_none());
        let parts = read_package(std::io::Cursor::new(bytes)).unwrap();
        let info = parts.print_info.expect("metadata path reads print data");
        assert_eq!(
            info.slice_state,
            super::super::print_info::SliceState::NotRecognized,
            "no slice_info.config in this package"
        );
    }

    /// Counter-check: without padding the same package is accepted.
    #[test]
    fn read_package_accepts_a_tiny_package_under_the_same_small_test_budget() {
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(Some(1000)));
        let bytes = build_minimal_3mf_with_entries(SMALL_RELS_XML, &[]);
        let result = read_package(std::io::Cursor::new(bytes));
        TEST_MAX_TOTAL_UNPACKED_BYTES.with(|c| c.set(None));

        assert!(
            result.is_ok(),
            "ein winziges Paket muss unter dem Testbudget akzeptiert werden"
        );
    }

    /// Declare an oversized reference without allocating gigabytes in the test.
    fn build_3mf_with_oversized_referenced_model() -> Vec<u8> {
        let root_xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <build>
    <item p:path="/3D/Objects/big.model" objectid="1"/>
  </build>
</model>"##;

        let oversized_len = 4;

        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = SimpleFileOptions::default();
            let stored =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

            zip.start_file("_rels/.rels", options).unwrap();
            zip.write_all(SMALL_RELS_XML.as_bytes()).unwrap();

            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(root_xml.as_bytes()).unwrap();

            zip.start_file("3D/Objects/big.model", stored).unwrap();
            zip.write_all(&vec![b'A'; oversized_len]).unwrap();

            zip.finish().unwrap();
        }
        let central = buf.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        buf[central + 24..central + 28]
            .copy_from_slice(&((MAX_MODEL_XML_BYTES + 1) as u32).to_le_bytes());
        buf
    }

    /// An existing but oversized reference must fail with `EntryTooLarge` instead of being skipped.
    #[test]
    fn read_package_hard_errors_on_an_oversized_referenced_model_instead_of_skipping_it() {
        let bytes = build_3mf_with_oversized_referenced_model();
        let result = read_package(std::io::Cursor::new(bytes));

        assert!(
            matches!(result, Err(ThreeMfError::EntryTooLarge { .. })),
            "ein referenziertes Modell ueber dem Pro-Entry-Limit muss als EntryTooLarge hart fehlschlagen"
        );
    }

    #[test]
    fn lookup_object_resolves_root_and_referenced_files() {
        let bytes = build_multi_file_zip(&[("3D/Objects/object_1.model", CHILD_MODEL_XML)]);
        let package = read_package(std::io::Cursor::new(bytes)).expect("read should succeed");

        assert!(package
            .lookup_object(Some("3D/Objects/object_1.model"), "1")
            .is_some());
        assert!(package.lookup_object(None, "1").is_none());
        assert!(package
            .lookup_object(Some("does/not/exist.model"), "1")
            .is_none());
    }
}
