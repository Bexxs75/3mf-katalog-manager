//! Mesh file I/O: binary/ASCII STL and Wavefront OBJ.
//!
//! Readers stream through the input (no whole-file buffering), enforce size limits and return
//! [`MeshIoError`] for malformed input instead of panicking.

use std::fmt;
use std::io::{self, BufRead};

pub mod obj;
pub mod stl;

pub use obj::{read_obj, read_obj_file, write_obj, write_obj_file, ObjData};
pub use stl::{read_stl, read_stl_file, write_stl, write_stl_file, StlFormat};

/// Limits and options shared by all readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOptions {
    /// Maximum number of triangles accepted (after polygon triangulation).
    pub max_triangles: usize,
    /// Maximum number of vertices accepted.
    pub max_vertices: usize,
    /// Maximum number of input bytes read.
    pub max_bytes: u64,
    /// Maximum length of one text line (ASCII STL / OBJ).
    pub max_line_len: usize,
    /// STL only: merge bitwise identical corner coordinates while reading (lossless, gives an
    /// indexed mesh). If `false`, every triangle gets its own three vertices.
    pub merge_identical: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            max_triangles: 50_000_000,
            max_vertices: 150_000_000,
            max_bytes: 8 << 30,
            max_line_len: 1 << 16,
            merge_identical: true,
        }
    }
}

#[derive(Debug)]
pub enum MeshIoError {
    Io(io::Error),
    /// Malformed content; `line` is 1-based for text formats, 0 for binary.
    Parse {
        line: u64,
        message: String,
    },
    /// Binary file ends before the announced data.
    Truncated {
        expected_bytes: u64,
        actual_bytes: u64,
    },
    /// A configured limit was hit.
    LimitExceeded {
        what: &'static str,
        limit: u64,
    },
    /// The mesh to be written is invalid (out-of-range index, non-finite coordinate).
    InvalidMesh(String),
}

impl fmt::Display for MeshIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshIoError::Io(e) => write!(f, "I/O error: {e}"),
            MeshIoError::Parse { line, message } if *line > 0 => {
                write!(f, "parse error in line {line}: {message}")
            }
            MeshIoError::Parse { message, .. } => write!(f, "parse error: {message}"),
            MeshIoError::Truncated {
                expected_bytes,
                actual_bytes,
            } => {
                write!(
                    f,
                    "file truncated: expected {expected_bytes} bytes, got {actual_bytes}"
                )
            }
            MeshIoError::LimitExceeded { what, limit } => {
                write!(f, "limit exceeded: more than {limit} {what}")
            }
            MeshIoError::InvalidMesh(m) => write!(f, "invalid mesh: {m}"),
        }
    }
}

impl std::error::Error for MeshIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MeshIoError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for MeshIoError {
    fn from(e: io::Error) -> Self {
        MeshIoError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, MeshIoError>;

pub(crate) fn parse_err(line: u64, message: impl Into<String>) -> MeshIoError {
    MeshIoError::Parse {
        line,
        message: message.into(),
    }
}

/// Reads one line (without the trailing `\n` / `\r\n`) into `buf`. Returns `Ok(false)` at EOF.
/// Fails if the line is longer than `max` bytes; adds the consumed byte count to `*total` and
/// fails once it exceeds `max_total`.
pub(crate) fn read_line_limited<R: BufRead>(
    r: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
    total: &mut u64,
    max_total: u64,
    line_no: u64,
) -> Result<bool> {
    buf.clear();
    let mut any = false;
    loop {
        let avail = match r.fill_buf() {
            Ok(a) => a,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if avail.is_empty() {
            break;
        }
        any = true;
        let (chunk, done) = match avail.iter().position(|&b| b == b'\n') {
            Some(i) => (&avail[..i], Some(i + 1)),
            None => (avail, None),
        };
        if buf.len() + chunk.len() > max {
            return Err(parse_err(line_no, format!("line longer than {max} bytes")));
        }
        buf.extend_from_slice(chunk);
        let used = done.unwrap_or(avail.len());
        r.consume(used);
        *total += used as u64;
        if *total > max_total {
            return Err(MeshIoError::LimitExceeded {
                what: "bytes",
                limit: max_total,
            });
        }
        if done.is_some() {
            break;
        }
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(any)
}

pub(crate) fn parse_f64(tok: &[u8], line: u64) -> Result<f64> {
    let s = std::str::from_utf8(tok).map_err(|_| parse_err(line, "invalid UTF-8 in number"))?;
    let v: f64 = s
        .parse()
        .map_err(|_| parse_err(line, format!("invalid number '{s}'")))?;
    if !v.is_finite() {
        return Err(parse_err(line, format!("non-finite coordinate '{s}'")));
    }
    Ok(v)
}

pub(crate) fn check_writable(mesh: &crate::Mesh) -> Result<()> {
    if !mesh.is_valid_indexing() {
        return Err(MeshIoError::InvalidMesh(
            "triangle index out of range or tri_attr length mismatch".into(),
        ));
    }
    if mesh
        .positions
        .iter()
        .any(|p| p.iter().any(|c| !c.is_finite()))
    {
        return Err(MeshIoError::InvalidMesh(
            "non-finite vertex coordinate".into(),
        ));
    }
    Ok(())
}
