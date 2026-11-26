//! STL (binary and ASCII). Reading auto-detects the flavour.
//!
//! Binary STL stores `f32`; values are widened to `f64` exactly. Writing binary STL rounds
//! coordinates to `f32`. ASCII output uses the shortest round-trip representation of `f64`.
//! STL has no colour standard; `tri_attr` is neither read nor written.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

use super::{
    check_writable, parse_err, parse_f64, read_line_limited, MeshIoError, ReadOptions, Result,
};
use crate::hash::{fx_map_with_capacity, FxMap};
use crate::math::{normalize, triangle_cross};
use crate::Mesh;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StlFormat {
    Binary,
    Ascii,
}

const PREFIX: usize = 1024;

/// Reads an STL from any reader (size unknown; flavour detected from the first bytes).
pub fn read_stl<R: Read>(reader: R, opts: &ReadOptions) -> Result<Mesh> {
    read_stl_sized(reader, None, opts)
}

/// Reads an STL file; the file size is used for a reliable binary/ASCII decision.
pub fn read_stl_file(path: impl AsRef<Path>, opts: &ReadOptions) -> Result<Mesh> {
    let f = File::open(path)?;
    let size = f.metadata().ok().map(|m| m.len());
    read_stl_sized(f, size, opts)
}

fn read_stl_sized<R: Read>(mut reader: R, size: Option<u64>, opts: &ReadOptions) -> Result<Mesh> {
    if let Some(s) = size {
        if s > opts.max_bytes {
            return Err(MeshIoError::LimitExceeded {
                what: "bytes",
                limit: opts.max_bytes,
            });
        }
    }
    let mut prefix = Vec::with_capacity(PREFIX);
    (&mut reader).take(PREFIX as u64).read_to_end(&mut prefix)?;
    let starts_solid = {
        let trimmed: &[u8] = {
            let i = prefix
                .iter()
                .position(|b| !b.is_ascii_whitespace())
                .unwrap_or(prefix.len());
            &prefix[i..]
        };
        trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case(b"solid")
    };
    let ascii = if !starts_solid {
        false
    } else if prefix.len() < 84 {
        true
    } else {
        let n = u32::from_le_bytes([prefix[80], prefix[81], prefix[82], prefix[83]]) as u64;
        match size {
            Some(s) if s == 84 + 50 * n => false,
            Some(_) => true,
            None => {
                prefix
                    .iter()
                    .all(|&b| b.is_ascii_graphic() || b.is_ascii_whitespace())
                    || prefix[84.min(prefix.len())..]
                        .windows(5)
                        .any(|w| w.eq_ignore_ascii_case(b"facet"))
            }
        }
    };
    let chained = io::Cursor::new(prefix).chain(reader);
    if ascii {
        read_ascii(BufReader::with_capacity(1 << 16, chained), opts)
    } else {
        read_binary(chained, size, opts)
    }
}

struct Builder {
    mesh: Mesh,
    map: Option<FxMap<[u64; 3], u32>>,
    max_vertices: usize,
}

impl Builder {
    fn new(opts: &ReadOptions, expected_tris: usize) -> Self {
        let cap = expected_tris.min(1 << 22);
        let mut mesh = Mesh::default();
        mesh.triangles.reserve(cap);
        mesh.positions.reserve(if opts.merge_identical {
            cap / 2 + 3
        } else {
            cap * 3
        });
        Builder {
            mesh,
            map: opts
                .merge_identical
                .then(|| fx_map_with_capacity(cap / 2 + 3)),
            max_vertices: opts.max_vertices,
        }
    }
    #[inline]
    fn vertex(&mut self, p: [f64; 3]) -> Result<u32> {
        let next = self.mesh.positions.len() as u32;
        let idx = match &mut self.map {
            Some(map) => {
                let key = p.map(|c| if c == 0.0 { 0 } else { c.to_bits() });
                *map.entry(key).or_insert(next)
            }
            None => next,
        };
        if idx == next {
            if self.mesh.positions.len() >= self.max_vertices {
                return Err(MeshIoError::LimitExceeded {
                    what: "vertices",
                    limit: self.max_vertices as u64,
                });
            }
            self.mesh.positions.push(p);
        }
        Ok(idx)
    }
    fn triangle(&mut self, c: [[f64; 3]; 3]) -> Result<()> {
        let t = [self.vertex(c[0])?, self.vertex(c[1])?, self.vertex(c[2])?];
        self.mesh.triangles.push(t);
        Ok(())
    }
}

fn read_binary<R: Read>(mut r: R, size: Option<u64>, opts: &ReadOptions) -> Result<Mesh> {
    let mut header = [0u8; 84];
    let got = read_full(&mut r, &mut header)?;
    if got < 84 {
        return Err(MeshIoError::Truncated {
            expected_bytes: 84,
            actual_bytes: got as u64,
        });
    }
    let n = u32::from_le_bytes([header[80], header[81], header[82], header[83]]) as u64;
    if n > opts.max_triangles as u64 {
        return Err(MeshIoError::LimitExceeded {
            what: "triangles",
            limit: opts.max_triangles as u64,
        });
    }
    let expected = 84 + 50 * n;
    if expected > opts.max_bytes {
        return Err(MeshIoError::LimitExceeded {
            what: "bytes",
            limit: opts.max_bytes,
        });
    }
    if let Some(s) = size {
        if s < expected {
            return Err(MeshIoError::Truncated {
                expected_bytes: expected,
                actual_bytes: s,
            });
        }
    }
    let mut b = Builder::new(opts, n as usize);
    const CHUNK: usize = 4096;
    let mut buf = vec![0u8; 50 * CHUNK];
    let mut done: u64 = 0;
    while done < n {
        let batch = ((n - done) as usize).min(CHUNK);
        let bytes = &mut buf[..50 * batch];
        let got = read_full(&mut r, bytes)?;
        if got < bytes.len() {
            return Err(MeshIoError::Truncated {
                expected_bytes: expected,
                actual_bytes: 84 + 50 * done + got as u64,
            });
        }
        for i in 0..batch {
            let rec = &bytes[50 * i..50 * i + 50];
            let mut c = [[0.0f64; 3]; 3];
            for (v, corner) in c.iter_mut().enumerate() {
                for (k, coord) in corner.iter_mut().enumerate() {
                    let o = 12 + 12 * v + 4 * k;
                    let x = f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]);
                    if !x.is_finite() {
                        return Err(parse_err(
                            0,
                            format!("non-finite coordinate in triangle {}", done),
                        ));
                    }
                    *coord = x as f64;
                }
            }
            b.triangle(c)?;
            done += 1;
        }
    }
    Ok(b.mesh)
}

fn read_full<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(k) => got += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

fn read_ascii<R: BufRead>(mut r: R, opts: &ReadOptions) -> Result<Mesh> {
    let mut b = Builder::new(opts, 1 << 12);
    let mut line = Vec::new();
    let mut line_no = 0u64;
    let mut total = 0u64;
    let mut facet: Vec<[f64; 3]> = Vec::with_capacity(3);
    let mut in_facet = false;
    let mut seen_solid = false;
    while read_line_limited(
        &mut r,
        &mut line,
        opts.max_line_len,
        &mut total,
        opts.max_bytes,
        line_no + 1,
    )? {
        line_no += 1;
        let mut toks = line
            .split(|c| c.is_ascii_whitespace())
            .filter(|t| !t.is_empty());
        let Some(kw) = toks.next() else { continue };
        let kw_l = kw.to_ascii_lowercase();
        match kw_l.as_slice() {
            b"solid" => seen_solid = true,
            b"endsolid" | b"outer" | b"endloop" => {}
            b"facet" => {
                if in_facet {
                    return Err(parse_err(line_no, "'facet' inside facet"));
                }
                in_facet = true;
                facet.clear();
            }
            b"vertex" => {
                if !in_facet {
                    return Err(parse_err(line_no, "'vertex' outside facet"));
                }
                let mut p = [0.0; 3];
                for c in p.iter_mut() {
                    let t = toks
                        .next()
                        .ok_or_else(|| parse_err(line_no, "vertex needs 3 coordinates"))?;
                    *c = parse_f64(t, line_no)?;
                }
                if facet.len() >= 64 {
                    return Err(parse_err(line_no, "facet has too many vertices"));
                }
                facet.push(p);
            }
            b"endfacet" => {
                if !in_facet {
                    return Err(parse_err(line_no, "'endfacet' without facet"));
                }
                if facet.len() < 3 {
                    return Err(parse_err(
                        line_no,
                        format!("facet with {} vertices", facet.len()),
                    ));
                }
                for i in 1..facet.len() - 1 {
                    if b.mesh.triangles.len() >= opts.max_triangles {
                        return Err(MeshIoError::LimitExceeded {
                            what: "triangles",
                            limit: opts.max_triangles as u64,
                        });
                    }
                    b.triangle([facet[0], facet[i], facet[i + 1]])?;
                }
                in_facet = false;
            }
            _ => {
                let shown = String::from_utf8_lossy(&kw[..kw.len().min(32)]).into_owned();
                return Err(parse_err(line_no, format!("unexpected keyword '{shown}'")));
            }
        }
    }
    if !seen_solid {
        return Err(parse_err(1, "missing 'solid'"));
    }
    if in_facet {
        return Err(parse_err(line_no, "file ends inside a facet"));
    }
    Ok(b.mesh)
}

/// Writes `mesh` as STL to `w` (buffered internally).
pub fn write_stl<W: Write>(mesh: &Mesh, w: W, format: StlFormat) -> Result<()> {
    check_writable(mesh)?;
    let mut w = BufWriter::with_capacity(1 << 16, w);
    match format {
        StlFormat::Binary => {
            let n: u32 = mesh.triangles.len().try_into().map_err(|_| {
                MeshIoError::InvalidMesh("too many triangles for binary STL".into())
            })?;
            let mut header = [b' '; 80];
            let text = b"binary STL written by splitter-mesh";
            header[..text.len()].copy_from_slice(text);
            w.write_all(&header)?;
            w.write_all(&n.to_le_bytes())?;
            let mut rec = [0u8; 50];
            for t in 0..mesh.triangles.len() {
                let c = mesh.corners(t);
                let nrm = normalize(triangle_cross(c[0], c[1], c[2]));
                let vals = [nrm, c[0], c[1], c[2]];
                for (i, v) in vals.iter().enumerate() {
                    for (k, &x) in v.iter().enumerate() {
                        let o = 12 * i + 4 * k;
                        rec[o..o + 4].copy_from_slice(&(x as f32).to_le_bytes());
                    }
                }
                w.write_all(&rec)?;
            }
        }
        StlFormat::Ascii => {
            writeln!(w, "solid mesh")?;
            for t in 0..mesh.triangles.len() {
                let c = mesh.corners(t);
                let n = normalize(triangle_cross(c[0], c[1], c[2]));
                writeln!(w, "  facet normal {} {} {}", n[0], n[1], n[2])?;
                writeln!(w, "    outer loop")?;
                for p in c {
                    writeln!(w, "      vertex {} {} {}", p[0], p[1], p[2])?;
                }
                writeln!(w, "    endloop")?;
                writeln!(w, "  endfacet")?;
            }
            writeln!(w, "endsolid mesh")?;
        }
    }
    w.flush()?;
    Ok(())
}

pub fn write_stl_file(path: impl AsRef<Path>, mesh: &Mesh, format: StlFormat) -> Result<()> {
    write_stl(mesh, File::create(path)?, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::unit_cube;

    fn roundtrip(fmt: StlFormat) -> Mesh {
        let mut buf = Vec::new();
        write_stl(&unit_cube(), &mut buf, fmt).unwrap();
        read_stl(&buf[..], &ReadOptions::default()).unwrap()
    }

    #[test]
    fn binary_and_ascii_roundtrip() {
        for fmt in [StlFormat::Binary, StlFormat::Ascii] {
            let m = roundtrip(fmt);
            assert_eq!(m.triangles.len(), 12);
            assert_eq!(m.positions.len(), 8, "{fmt:?}");
            assert!((m.signed_volume() - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn binary_starting_with_solid() {
        let mut buf = Vec::new();
        write_stl(&unit_cube(), &mut buf, StlFormat::Binary).unwrap();
        buf[..5].copy_from_slice(b"solid");
        let m = read_stl(&buf[..], &ReadOptions::default()).unwrap();
        assert_eq!(m.triangles.len(), 12);
    }

    #[test]
    fn broken_inputs_error() {
        let mut buf = Vec::new();
        write_stl(&unit_cube(), &mut buf, StlFormat::Binary).unwrap();
        assert!(matches!(
            read_stl(&buf[..300], &ReadOptions::default()),
            Err(MeshIoError::Truncated { .. })
        ));
        assert!(read_stl(&buf[..20], &ReadOptions::default()).is_err());
        let mut huge = buf.clone();
        huge[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            read_stl(&huge[..], &ReadOptions::default()),
            Err(MeshIoError::LimitExceeded { .. })
        ));
        for bad in [
            "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0\nendloop\nendfacet\nendsolid\n",
            "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nendloop\nendfacet\nendsolid\n",
            "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 nan\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n",
            "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n",
            "solid x\ngarbage\n",
        ] {
            assert!(read_stl(bad.as_bytes(), &ReadOptions::default()).is_err(), "{bad}");
        }
        let small = ReadOptions {
            max_triangles: 5,
            ..ReadOptions::default()
        };
        let mut asc = Vec::new();
        write_stl(&unit_cube(), &mut asc, StlFormat::Ascii).unwrap();
        assert!(matches!(
            read_stl(&asc[..], &small),
            Err(MeshIoError::LimitExceeded { .. })
        ));
        assert!(matches!(
            read_stl(&buf[..], &small),
            Err(MeshIoError::LimitExceeded { .. })
        ));
    }

    #[test]
    fn empty_ascii_is_ok() {
        let m = read_stl(
            &b"solid empty\nendsolid empty\n"[..],
            &ReadOptions::default(),
        )
        .unwrap();
        assert!(m.triangles.is_empty());
    }
}
