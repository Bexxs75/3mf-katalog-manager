//! STL writer (binary by default, ASCII on request) for the render mesh list (`Vec<RenderMesh>`), the same
//! list the preview shows. Positions are written as they are in the list
//! (3MF: already in world coordinates, build transforms applied; unit
//! mm, no unit conversion). STL knows no colors, so they are dropped.
//!
//! Layout: 80 byte header, u32 triangle count, then 50 bytes per triangle
//! (normal, 3 x vertex as f32 little endian, 2 attribute bytes = 0).
//! The ASCII form is `solid … facet normal … vertex … endloop endfacet … endsolid`
//! with the same normals and the shortest decimal text that reads back as the same f32.

use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::geometry::RenderMesh;

const HEADER_LEN: usize = 80;
const FACET_LEN: usize = 50;
/// Triangles per write call (400 KB); the only copy of mesh data besides the output.
pub(super) const BLOCK_TRIANGLES: usize = 8192;
/// The facet count of binary STL is a `u32`.
pub const MAX_STL_TRIANGLES: u64 = u32::MAX as u64;

/// Encoding of the written STL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StlFormat {
    #[default]
    Binary,
    /// Text form, roughly four to five times larger than binary.
    Ascii,
}

const ASCII_SOLID_NAME: &str = "katalog_export";

/// Which part of the mesh list is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StlScope<'a> {
    /// Every mesh (for 3MF with several plates: all plates).
    All,
    /// Only meshes of this plate number.
    Plate(u32),
    /// Only these mesh indices (the list is applied in mesh order, duplicates
    /// ignored, so the result does not depend on the click order).
    Parts(&'a [usize]),
}

#[derive(Debug)]
pub enum StlWriteError {
    /// The selection contains no triangle.
    NothingToExport,
    /// A part index is outside of the mesh list.
    PartOutOfRange {
        index: usize,
        count: usize,
    },
    /// A triangle references a vertex that does not exist.
    InvalidIndex,
    /// A coordinate is NaN or infinite.
    NonFinite,
    /// More triangles than the limit (binary STL: `u32::MAX`).
    TooManyTriangles {
        count: u64,
        max: u64,
    },
    /// The target is the source file itself.
    TargetIsSource,
    /// The source file changed after it was read.
    SourceChanged,
    /// The target file exists already and is never overwritten.
    TargetExists,
    Io(io::Error),
}

impl fmt::Display for StlWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StlWriteError::NothingToExport => {
                write!(f, "nothing to export: the selection has no triangles")
            }
            StlWriteError::PartOutOfRange { index, count } => {
                write!(
                    f,
                    "part {index} does not exist (the model has {count} parts)"
                )
            }
            StlWriteError::InvalidIndex => write!(f, "a triangle references a missing vertex"),
            StlWriteError::NonFinite => write!(f, "a coordinate is not a finite number"),
            StlWriteError::TooManyTriangles { count, max } => {
                write!(f, "too many triangles for STL: {count} (maximum {max})")
            }
            StlWriteError::TargetIsSource => write!(f, "the target is the source file"),
            StlWriteError::SourceChanged => write!(f, "the source file changed"),
            StlWriteError::TargetExists => write!(f, "the target file exists already"),
            StlWriteError::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for StlWriteError {}

impl From<io::Error> for StlWriteError {
    fn from(e: io::Error) -> Self {
        StlWriteError::Io(e)
    }
}

/// Picks the meshes for `scope`. Meshes without triangles stay out of the result.
pub fn select_meshes<'a>(
    meshes: &'a [RenderMesh],
    scope: StlScope<'_>,
) -> Result<Vec<&'a RenderMesh>, StlWriteError> {
    let selected: Vec<&RenderMesh> = match scope {
        StlScope::All => meshes.iter().collect(),
        StlScope::Plate(number) => meshes.iter().filter(|m| m.plate == Some(number)).collect(),
        StlScope::Parts(indices) => {
            if let Some(&index) = indices.iter().find(|&&i| i >= meshes.len()) {
                return Err(StlWriteError::PartOutOfRange {
                    index,
                    count: meshes.len(),
                });
            }
            let mut wanted = vec![false; meshes.len()];
            for &i in indices {
                wanted[i] = true;
            }
            meshes
                .iter()
                .zip(wanted)
                .filter_map(|(m, w)| w.then_some(m))
                .collect()
        }
    };
    let selected: Vec<&RenderMesh> = selected
        .into_iter()
        .filter(|m| !m.indices.is_empty())
        .collect();
    if selected.is_empty() {
        return Err(StlWriteError::NothingToExport);
    }
    Ok(selected)
}

/// Writes `meshes` as binary STL to `out` and returns the triangle count.
pub fn write_stl<W: Write>(out: &mut W, meshes: &[&RenderMesh]) -> Result<u64, StlWriteError> {
    write_stl_with_limit(out, meshes, MAX_STL_TRIANGLES)
}

/// Like [`write_stl`] with a configurable triangle limit (for tests of the limit).
pub fn write_stl_with_limit<W: Write>(
    out: &mut W,
    meshes: &[&RenderMesh],
    max_triangles: u64,
) -> Result<u64, StlWriteError> {
    write_stl_as(out, meshes, StlFormat::Binary, max_triangles)
}

/// Writes `meshes` in the chosen `format` with a triangle limit (the same limit for
/// both formats, so the result never depends on the encoding).
/// Everything is validated before the first byte is written, so an error never
/// leaves a half-written stream behind.
pub fn write_stl_as<W: Write>(
    out: &mut W,
    meshes: &[&RenderMesh],
    format: StlFormat,
    max_triangles: u64,
) -> Result<u64, StlWriteError> {
    let count = validate(meshes, max_triangles)?;
    match format {
        StlFormat::Binary => write_binary(out, meshes, count)?,
        StlFormat::Ascii => write_ascii(out, meshes)?,
    }
    Ok(count)
}

fn write_binary<W: Write>(out: &mut W, meshes: &[&RenderMesh], count: u64) -> io::Result<()> {
    let mut header = [0u8; HEADER_LEN];
    // Must not start with "solid": some readers would take the file for ASCII STL.
    let label = b"Binary STL export";
    header[..label.len()].copy_from_slice(label);
    out.write_all(&header)?;
    out.write_all(&(count as u32).to_le_bytes())?;
    let mut block = Vec::with_capacity(BLOCK_TRIANGLES * FACET_LEN);
    for mesh in meshes {
        for triangle in &mesh.indices {
            let [a, b, c] = corners(mesh, triangle);
            block.extend_from_slice(&facet_normal(a, b, c).map(f32::to_le_bytes).concat());
            for corner in [a, b, c] {
                block.extend_from_slice(&corner.map(f32::to_le_bytes).concat());
            }
            block.extend_from_slice(&[0, 0]);
            if block.len() >= BLOCK_TRIANGLES * FACET_LEN {
                out.write_all(&block)?;
                block.clear();
            }
        }
    }
    out.write_all(&block)
}

/// Text STL, written in blocks like the binary form. `{:e}` prints the shortest
/// text that parses back to the same f32 (and never `NaN`/`inf`, which `validate` rejected).
fn write_ascii<W: Write>(out: &mut W, meshes: &[&RenderMesh]) -> io::Result<()> {
    use std::fmt::Write as _;
    let mut block = String::with_capacity(BLOCK_TRIANGLES * 250);
    writeln!(block, "solid {ASCII_SOLID_NAME}").unwrap();
    for mesh in meshes {
        for triangle in &mesh.indices {
            let [a, b, c] = corners(mesh, triangle);
            let n = facet_normal(a, b, c);
            writeln!(
                block,
                "  facet normal {:e} {:e} {:e}\n    outer loop",
                n[0], n[1], n[2]
            )
            .unwrap();
            for v in [a, b, c] {
                writeln!(block, "      vertex {:e} {:e} {:e}", v[0], v[1], v[2]).unwrap();
            }
            block.push_str("    endloop\n  endfacet\n");
            if block.len() >= BLOCK_TRIANGLES * 200 {
                out.write_all(block.as_bytes())?;
                block.clear();
            }
        }
    }
    writeln!(block, "endsolid {ASCII_SOLID_NAME}").unwrap();
    out.write_all(block.as_bytes())
}

fn corners(mesh: &RenderMesh, triangle: &[u32; 3]) -> [[f32; 3]; 3] {
    triangle.map(|i| mesh.positions[i as usize])
}

/// Unit normal by the right-hand rule over the vertex order (what STL readers
/// use for orientation). Computed from the triangle, not from `RenderMesh.normals`
/// (`None` for 3MF). A triangle without area gets (0, 0, 0), which STL allows.
fn facet_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let p = |v: [f32; 3]| v.map(f64::from);
    let (a, b, c) = (p(a), p(b), p(c));
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 0.0 && len.is_finite() {
        [
            (n[0] / len) as f32,
            (n[1] / len) as f32,
            (n[2] / len) as f32,
        ]
    } else {
        [0.0; 3]
    }
}

/// Checks indices, coordinates and the limit; returns the triangle count.
fn validate(meshes: &[&RenderMesh], max_triangles: u64) -> Result<u64, StlWriteError> {
    let mut count: u64 = 0;
    for mesh in meshes {
        if mesh
            .positions
            .iter()
            .any(|p| p.iter().any(|c| !c.is_finite()))
        {
            return Err(StlWriteError::NonFinite);
        }
        let vertices = mesh.positions.len();
        if mesh
            .indices
            .iter()
            .any(|t| t.iter().any(|&i| i as usize >= vertices))
        {
            return Err(StlWriteError::InvalidIndex);
        }
        count += mesh.indices.len() as u64;
        if count > max_triangles {
            return Err(StlWriteError::TooManyTriangles {
                count,
                max: max_triangles,
            });
        }
    }
    if count == 0 {
        return Err(StlWriteError::NothingToExport);
    }
    Ok(count)
}

/// Size and modification time of the source file, taken when it was read, so
/// an export can refuse to continue when the file was replaced in the meantime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl SourceStamp {
    pub fn of(path: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(SourceStamp {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    pub fn ensure_unchanged(&self, path: &Path) -> Result<(), StlWriteError> {
        if SourceStamp::of(path)? == *self {
            Ok(())
        } else {
            Err(StlWriteError::SourceChanged)
        }
    }
}

/// Writes the selection to `target` through a temporary file in the same
/// folder and renames it into place, so a failure leaves no partial file and
/// an existing target stays untouched. `source` is the file the meshes came
/// from; it is never overwritten. The target keeps the default permissions
/// of the user (no `harden_permissions`, this is a user-chosen file).
pub fn write_stl_file(
    target: &Path,
    source: Option<&Path>,
    meshes: &[&RenderMesh],
) -> Result<u64, StlWriteError> {
    write_stl_file_with_limit(target, source, meshes, MAX_STL_TRIANGLES)
}

pub fn write_stl_file_with_limit(
    target: &Path,
    source: Option<&Path>,
    meshes: &[&RenderMesh],
    max_triangles: u64,
) -> Result<u64, StlWriteError> {
    write_stl_file_as(target, source, meshes, StlFormat::Binary, max_triangles)
}

/// [`write_stl_file`] with a choice of format and triangle limit.
pub fn write_stl_file_as(
    target: &Path,
    source: Option<&Path>,
    meshes: &[&RenderMesh],
    format: StlFormat,
    max_triangles: u64,
) -> Result<u64, StlWriteError> {
    if let Some(source) = source {
        if is_same_file(target, source) {
            return Err(StlWriteError::TargetIsSource);
        }
    }
    // Validate before touching the folder: an invalid selection creates no file.
    validate(meshes, max_triangles)?;
    let mut written = 0;
    replace_file_atomically(target, |file| {
        let mut buffered = io::BufWriter::new(file);
        written =
            write_stl_as(&mut buffered, meshes, format, max_triangles).map_err(|e| match e {
                StlWriteError::Io(e) => e,
                other => io::Error::other(other.to_string()),
            })?;
        buffered.flush()
    })?;
    Ok(written)
}

/// Like [`write_stl_file`], but an existing target is never replaced
/// (`TargetExists`). The finished temp file is hard-linked to the target, which
/// fails atomically when the name is taken; where the file system has no hard
/// links, an existence check and a rename follow (a small race remains there).
pub fn write_stl_file_new(
    target: &Path,
    source: Option<&Path>,
    meshes: &[&RenderMesh],
) -> Result<u64, StlWriteError> {
    write_stl_file_new_as(target, source, meshes, StlFormat::Binary)
}

/// [`write_stl_file_new`] with a choice of format.
pub fn write_stl_file_new_as(
    target: &Path,
    source: Option<&Path>,
    meshes: &[&RenderMesh],
    format: StlFormat,
) -> Result<u64, StlWriteError> {
    if let Some(source) = source {
        if is_same_file(target, source) {
            return Err(StlWriteError::TargetIsSource);
        }
    }
    if std::fs::symlink_metadata(target).is_ok() {
        return Err(StlWriteError::TargetExists);
    }
    validate(meshes, MAX_STL_TRIANGLES)?;
    let mut written = 0;
    let result = create_file_without_replacing(target, |file| {
        let mut buffered = io::BufWriter::new(file);
        written =
            write_stl_as(&mut buffered, meshes, format, MAX_STL_TRIANGLES).map_err(
                |e| match e {
                    StlWriteError::Io(e) => e,
                    other => io::Error::other(other.to_string()),
                },
            )?;
        buffered.flush()
    });
    match result {
        Ok(()) => Ok(written),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(StlWriteError::TargetExists),
        Err(e) => Err(e.into()),
    }
}

/// Also true when both names reach the same file (symlink, `..`, hard link).
fn is_same_file(target: &Path, source: &Path) -> bool {
    let Ok(source_real) = source.canonicalize() else {
        return target == source;
    };
    let target_real = target.canonicalize().ok().or_else(|| {
        let name = target.file_name()?;
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Some(parent.canonicalize().ok()?.join(name))
    });
    if target_real.as_deref() == Some(source_real.as_path()) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(t), Ok(s)) = (std::fs::metadata(target), std::fs::metadata(&source_real)) {
            return t.dev() == s.dev() && t.ino() == s.ino();
        }
    }
    false
}

/// Runs `write` on a new temporary file next to `target`, then renames it to
/// `target`. On any error the temporary file is removed and `target` is unchanged.
pub(crate) fn replace_file_atomically(
    target: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp, mut file) = create_temp_beside(dir)?;
    let result =
        write(&mut file).and_then(|()| crate::safe_file::sync_at(file, &temp).map(|_| ()));
    let result = result.and_then(|()| std::fs::rename(&temp, target));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Like [`replace_file_atomically`], but fails with `AlreadyExists` instead of
/// replacing a file that has the target's name.
fn create_file_without_replacing(
    target: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp, mut file) = create_temp_beside(dir)?;
    let result =
        write(&mut file).and_then(|()| crate::safe_file::sync_at(file, &temp).map(|_| ()));
    let result = result.and_then(|()| match std::fs::hard_link(&temp, target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => copy_into_new_file(&temp, target),
    });
    // After a successful link the temp name is the second name of the file.
    let _ = std::fs::remove_file(&temp);
    result
}

/// Fallback for file systems without hard links: the target is opened exclusively
/// (`create_new`, so an existing file or symlink is never touched) and the finished
/// temp file is copied into it. Not atomic, but it can never replace a file; if the
/// copy fails, the half-written file this call created is removed again.
pub(crate) fn copy_into_new_file(temp: &Path, target: &Path) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o666);
    }
    let mut out = options.open(target)?;
    let copied = File::open(temp)
        .and_then(|mut input| io::copy(&mut input, &mut out))
        .and_then(|_| crate::safe_file::sync_at(out, target).map(|_| ()));
    if copied.is_err() {
        let _ = std::fs::remove_file(target);
    }
    copied
}

/// Exclusive temp file (never follows a planted symlink) with the default
/// permissions of the user: the OS applies the umask to the 0o666 request.
fn create_temp_beside(dir: &Path) -> io::Result<(PathBuf, File)> {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut last_err = None;
    for attempt in 0..16 {
        let candidate = dir.join(format!(
            ".stl-export.{}-{nanos}-{attempt}.tmp",
            std::process::id()
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o666);
        }
        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("no temp file could be created")))
}

#[cfg(all(test, unix))]
#[test]
fn copy_stl_on_share() {
    let dir = crate::unique_test_dir("share_stl");
    let (temp, target) = (dir.join("temp"), dir.join("model.stl"));
    std::fs::write(&temp, b"mesh").unwrap();
    crate::safe_file::set_sync_errors(Some(libc::ENOTSUP), None);
    copy_into_new_file(&temp, &target).unwrap();
    assert_eq!(std::fs::read(target).unwrap(), b"mesh");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(test)]
#[test]
fn a_failing_close_is_an_error_and_leaves_no_file() {
    let dir = crate::unique_test_dir("stl_close_error");
    std::fs::create_dir_all(&dir).unwrap();
    let (temp, target) = (dir.join("temp"), dir.join("out.stl"));
    std::fs::write(&temp, b"mesh").unwrap();
    crate::safe_file::set_close_error(Some(28));
    let copied = copy_into_new_file(&temp, &target);
    let replaced = replace_file_atomically(&target, |file| io::Write::write_all(file, b"mesh"));
    crate::safe_file::set_close_error(None);
    assert!(copied.is_err() && replaced.is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the source is left");
    std::fs::remove_dir_all(dir).unwrap();
}
