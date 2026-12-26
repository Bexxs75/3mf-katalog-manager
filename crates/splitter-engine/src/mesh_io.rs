//! Reading and writing mesh files, and the numbers the catalog shows per part.
//!
//! Only STL for now: the catalog hands every other format over as a STL it wrote
//! itself. The reader welds vertices that are bit-for-bit equal, because STL stores
//! every triangle on its own and a cut needs the shared edges.

use crate::geometry::Mesh;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};

/// Most triangles a file may have; a binary STL header could otherwise make the
/// reader reserve gigabytes before the first byte of geometry.
pub const MAX_TRIANGLES: u64 = 50_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    /// Not a STL, cut short, or with numbers that are not finite.
    Malformed(&'static str),
    TooManyTriangles(u64),
    Empty,
    Cancelled,
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            ReadError::Malformed("truncated")
        } else {
            ReadError::Malformed("io")
        }
    }
}

struct Welder {
    mesh: Mesh,
    index: HashMap<[u64; 3], u32>,
}

impl Welder {
    fn new() -> Self {
        Self {
            mesh: Mesh::default(),
            index: HashMap::new(),
        }
    }

    fn vertex(&mut self, p: [f64; 3]) -> Result<u32, ReadError> {
        if !p.iter().all(|v| v.is_finite()) {
            return Err(ReadError::Malformed("non-finite"));
        }
        // +0.0 and -0.0 are the same point.
        let key = p.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
        let next = self.mesh.positions.len() as u32;
        let id = *self.index.entry(key).or_insert(next);
        if id == next {
            self.mesh.positions.push(p);
        }
        Ok(id)
    }

    fn triangle(&mut self, corners: [[f64; 3]; 3]) -> Result<(), ReadError> {
        let ids = [
            self.vertex(corners[0])?,
            self.vertex(corners[1])?,
            self.vertex(corners[2])?,
        ];
        // A triangle with two equal corners has no area and no orientation.
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
            self.mesh.triangles.push(ids);
            self.mesh.tri_attr.push(0);
        }
        Ok(())
    }

    fn finish(self) -> Result<Mesh, ReadError> {
        if self.mesh.triangles.is_empty() {
            Err(ReadError::Empty)
        } else {
            Ok(self.mesh)
        }
    }
}

/// Reads a binary or ASCII STL. `size` is the file length, used to tell the two
/// apart (a binary STL's length follows from its triangle count; ASCII files may
/// also start with `solid`, binary ones sometimes do too).
pub fn read_stl<R: Read>(
    reader: R,
    size: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<Mesh, ReadError> {
    let mut reader = BufReader::with_capacity(256 * 1024, reader);
    let mut header = [0u8; 84];
    let head = read_up_to(&mut reader, &mut header)?;
    if head == 84 {
        let count = u32::from_le_bytes([header[80], header[81], header[82], header[83]]) as u64;
        if 84 + count * 50 == size {
            return read_binary(&mut reader, count, cancelled);
        }
    }
    if header[..head].trim_ascii_start().starts_with(b"solid") {
        return read_ascii(header[..head].chain(reader), cancelled);
    }
    Err(ReadError::Malformed("not a stl"))
}

fn read_up_to<R: Read>(reader: &mut R, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

fn read_binary<R: Read>(
    reader: &mut R,
    count: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<Mesh, ReadError> {
    if count > MAX_TRIANGLES {
        return Err(ReadError::TooManyTriangles(count));
    }
    let mut welder = Welder::new();
    welder.mesh.triangles.reserve(count as usize);
    let mut record = [0u8; 50];
    for i in 0..count {
        if i % 65536 == 0 && cancelled() {
            return Err(ReadError::Cancelled);
        }
        reader.read_exact(&mut record)?;
        let float = |at: usize| {
            f32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]]) as f64
        };
        let corner = |k: usize| [float(12 + k * 12), float(16 + k * 12), float(20 + k * 12)];
        welder.triangle([corner(0), corner(1), corner(2)])?;
    }
    welder.finish()
}

fn read_ascii<R: BufRead>(reader: R, cancelled: &dyn Fn() -> bool) -> Result<Mesh, ReadError> {
    let mut welder = Welder::new();
    let mut corners: Vec<[f64; 3]> = Vec::with_capacity(3);
    let mut triangles = 0u64;
    for (number, line) in reader.lines().enumerate() {
        if number % 65536 == 0 && cancelled() {
            return Err(ReadError::Cancelled);
        }
        let line = line?;
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("vertex") => {
                let mut p = [0.0; 3];
                for v in &mut p {
                    *v = words
                        .next()
                        .and_then(|w| w.parse().ok())
                        .ok_or(ReadError::Malformed("vertex"))?;
                }
                corners.push(p);
            }
            Some("endloop") => {
                if corners.len() != 3 {
                    return Err(ReadError::Malformed("loop"));
                }
                triangles += 1;
                if triangles > MAX_TRIANGLES {
                    return Err(ReadError::TooManyTriangles(triangles));
                }
                welder.triangle([corners[0], corners[1], corners[2]])?;
                corners.clear();
            }
            _ => {}
        }
    }
    welder.finish()
}

/// Writes `mesh` as binary STL (f32, like every slicer reads it).
pub fn write_binary_stl<W: Write>(mut writer: W, mesh: &Mesh) -> io::Result<()> {
    let mut header = [0u8; 80];
    let label = b"3MF Katalog model splitter part";
    header[..label.len()].copy_from_slice(label);
    writer.write_all(&header)?;
    writer.write_all(&(mesh.triangles.len() as u32).to_le_bytes())?;
    let mut record = [0u8; 50];
    for triangle in 0..mesh.triangle_count() {
        let corners = mesh.corners(triangle);
        let normal = unit_normal(corners);
        let values = normal.iter().chain(corners.iter().flatten());
        for (k, value) in values.enumerate() {
            record[k * 4..k * 4 + 4].copy_from_slice(&(*value as f32).to_le_bytes());
        }
        record[48] = 0;
        record[49] = 0;
        writer.write_all(&record)?;
    }
    writer.flush()
}

fn unit_normal([a, b, c]: [[f64; 3]; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        n.map(|x| x / length)
    } else {
        [0.0; 3]
    }
}

/// Bounding box, enclosed volume (signed sum of tetrahedra; positive for an
/// outward-oriented closed mesh) and whether every edge has exactly two triangles
/// (triangles with a repeated corner do not count).
pub struct Measures {
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub volume: f64,
    pub watertight: bool,
}

pub fn measure(mesh: &Mesh) -> Measures {
    let mut bbox_min = [f64::INFINITY; 3];
    let mut bbox_max = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for i in 0..3 {
            bbox_min[i] = bbox_min[i].min(p[i]);
            bbox_max[i] = bbox_max[i].max(p[i]);
        }
    }
    let mut volume = 0.0;
    let mut edges: HashMap<(u32, u32), i32> = HashMap::with_capacity(mesh.triangles.len() * 3 / 2);
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = mesh.corners(t);
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0]))
            / 6.0;
        // Welding can leave zero-area triangles with a repeated corner. Like in the STL reader
        // they are no surface: their edges would make a closed mesh look open.
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
            continue;
        }
        for k in 0..3 {
            let (u, v) = (tri[k], tri[(k + 1) % 3]);
            // Directed: an edge of a consistently oriented closed mesh appears once each way.
            *edges.entry((u.min(v), u.max(v))).or_default() += if u < v { 1 } else { 1 << 16 };
        }
    }
    let watertight = !edges.is_empty() && edges.values().all(|&count| count == 1 + (1 << 16));
    Measures {
        bbox_min,
        bbox_max,
        volume,
        watertight,
    }
}
