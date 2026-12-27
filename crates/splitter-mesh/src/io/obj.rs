//! Wavefront OBJ (geometry only: `v` and `f`; polygons are fan-triangulated).
//!
//! Materials (`usemtl`) map to `tri_attr`: if every material name has the form `attr_<n>` (as
//! written by [`write_obj`]), the attribute is `n`; otherwise materials are numbered 1, 2, … in
//! order of first appearance and faces before the first `usemtl` get 0. Without any `usemtl`,
//! `tri_attr` stays empty. Texture coordinates, normals, groups and other statements are ignored.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use super::{
    check_writable, parse_err, parse_f64, read_line_limited, MeshIoError, ReadOptions, Result,
};
use crate::Mesh;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjData {
    pub mesh: Mesh,
    /// `(attribute value, material name)` for every material seen, in order of appearance.
    pub materials: Vec<(u32, String)>,
}

pub fn read_obj<R: Read>(reader: R, opts: &ReadOptions) -> Result<ObjData> {
    let mut r = BufReader::with_capacity(1 << 16, reader);
    let mut mesh = Mesh::default();
    let mut line = Vec::new();
    let mut line_no = 0u64;
    let mut total = 0u64;
    let mut indices = std::collections::HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut face_mat: Vec<u32> = Vec::new(); // per triangle: 0 = none, k = names[k-1]
    let mut cur_mat = 0u32;
    let mut poly: Vec<u32> = Vec::with_capacity(8);
    while read_line_limited(
        &mut r,
        &mut line,
        opts.max_line_len,
        &mut total,
        opts.max_bytes,
        line_no + 1,
    )? {
        line_no += 1;
        let content = match line.iter().position(|&b| b == b'#') {
            Some(i) => &line[..i],
            None => &line[..],
        };
        let mut toks = content
            .split(|c| c.is_ascii_whitespace())
            .filter(|t| !t.is_empty());
        let Some(kw) = toks.next() else { continue };
        match kw {
            b"v" => {
                let mut p = [0.0; 3];
                for c in p.iter_mut() {
                    let t = toks
                        .next()
                        .ok_or_else(|| parse_err(line_no, "vertex needs 3 coordinates"))?;
                    *c = parse_f64(t, line_no)?;
                }
                if mesh.positions.len() >= opts.max_vertices {
                    return Err(MeshIoError::LimitExceeded {
                        what: "vertices",
                        limit: opts.max_vertices as u64,
                    });
                }
                // Match the catalog: Y-up to Z-up by a proper rotation (preserves winding).
                mesh.positions.push([p[0], -p[2] + 0.0, p[1]]);
            }
            b"f" => {
                poly.clear();
                for t in toks {
                    let first = t.split(|&c| c == b'/').next().unwrap_or(t);
                    let s = std::str::from_utf8(first)
                        .map_err(|_| parse_err(line_no, "invalid UTF-8"))?;
                    let i: i64 = s
                        .parse()
                        .map_err(|_| parse_err(line_no, format!("invalid face index '{s}'")))?;
                    let nv = mesh.positions.len() as i64;
                    let idx = match i {
                        0 => return Err(parse_err(line_no, "face index 0")),
                        i if i > 0 => i - 1,
                        i => nv + i,
                    };
                    if idx < 0 || idx >= nv {
                        return Err(parse_err(
                            line_no,
                            format!("face index {i} out of range ({nv} vertices)"),
                        ));
                    }
                    if poly.len() >= 4096 {
                        return Err(parse_err(line_no, "polygon has too many vertices"));
                    }
                    poly.push(idx as u32);
                }
                if poly.len() < 3 {
                    return Err(parse_err(
                        line_no,
                        format!("face with {} vertices", poly.len()),
                    ));
                }
                for i in 1..poly.len() - 1 {
                    if mesh.triangles.len() >= opts.max_triangles {
                        return Err(MeshIoError::LimitExceeded {
                            what: "triangles",
                            limit: opts.max_triangles as u64,
                        });
                    }
                    mesh.triangles.push([poly[0], poly[i], poly[i + 1]]);
                    face_mat.push(cur_mat);
                }
            }
            b"usemtl" => {
                let rest: Vec<&[u8]> = toks.collect();
                let name = String::from_utf8_lossy(&rest.join(&b' ')).into_owned();
                cur_mat = *indices.entry(name).or_insert_with_key(|name| {
                    names.push(name.clone());
                    names.len() as u32
                });
            }
            b"vt" | b"vn" | b"vp" | b"g" | b"o" | b"s" | b"mtllib" | b"l" | b"p" | b"usemap"
            | b"maplib" | b"lod" | b"bevel" | b"c_interp" | b"d_interp" | b"shadow_obj"
            | b"trace_obj" => {}
            other => {
                let shown = String::from_utf8_lossy(&other[..other.len().min(32)]).into_owned();
                return Err(parse_err(
                    line_no,
                    format!("unexpected statement '{shown}'"),
                ));
            }
        }
    }
    let mut materials = Vec::new();
    if !names.is_empty() {
        let numeric: Option<Vec<u32>> = names
            .iter()
            .map(|n| n.strip_prefix("attr_").and_then(|d| d.parse::<u32>().ok()))
            .collect();
        let values: Vec<u32> = match numeric {
            Some(v) => v,
            None => (1..=names.len() as u32).collect(),
        };
        mesh.tri_attr = face_mat
            .iter()
            .map(|&m| if m == 0 { 0 } else { values[m as usize - 1] })
            .collect();
        materials = values.into_iter().zip(names).collect();
    }
    Ok(ObjData { mesh, materials })
}

pub fn read_obj_file(path: impl AsRef<Path>, opts: &ReadOptions) -> Result<ObjData> {
    let f = File::open(path)?;
    if let Ok(m) = f.metadata() {
        if m.len() > opts.max_bytes {
            return Err(MeshIoError::LimitExceeded {
                what: "bytes",
                limit: opts.max_bytes,
            });
        }
    }
    read_obj(f, opts)
}

/// Writes positions with full `f64` precision (shortest round-trip form). Attributes are written
/// as `usemtl attr_<n>` blocks (without an `.mtl` file).
pub fn write_obj<W: Write>(mesh: &Mesh, w: W) -> Result<()> {
    check_writable(mesh)?;
    let mut w = BufWriter::with_capacity(1 << 16, w);
    writeln!(w, "# written by splitter-mesh")?;
    writeln!(
        w,
        "# {} vertices, {} triangles",
        mesh.positions.len(),
        mesh.triangles.len()
    )?;
    for p in &mesh.positions {
        writeln!(w, "v {} {} {}", p[0], p[2], -p[1])?;
    }
    let mut cur: Option<u32> = None;
    for (i, t) in mesh.triangles.iter().enumerate() {
        if !mesh.tri_attr.is_empty() {
            let a = mesh.tri_attr[i];
            if cur != Some(a) {
                writeln!(w, "usemtl attr_{a}")?;
                cur = Some(a);
            }
        }
        writeln!(w, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1)?;
    }
    w.flush()?;
    Ok(())
}

pub fn write_obj_file(path: impl AsRef<Path>, mesh: &Mesh) -> Result<()> {
    write_obj(mesh, File::create(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::unit_cube;

    #[test]
    fn rotation_preserves_positive_zero() {
        let src = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let data = read_obj(&src[..], &ReadOptions::default()).unwrap();
        assert!(data.mesh.positions[0][1].is_sign_positive());
    }

    #[test]
    fn many_materials_keep_first_seen_indices() {
        let mut src = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for i in 0..200_000 {
            src.push_str(&format!("usemtl m{i}\n"));
        }
        src.push_str("f 1 2 3\nusemtl m0\nf 1 2 3\nusemtl m99999\nf 1 2 3\n");
        let data = read_obj(src.as_bytes(), &ReadOptions::default()).unwrap();
        assert_eq!(data.materials.len(), 200_000);
        assert_eq!(data.mesh.tri_attr, [200_000, 1, 100_000]);
    }

    #[test]
    fn roundtrip_with_attr() {
        let mut m = unit_cube();
        m.positions[3][0] = 0.1 + 0.2; // not exactly representable in short decimal
        m.tri_attr = (0..12).map(|i| (i / 4) as u32 * 2).collect();
        let mut buf = Vec::new();
        write_obj(&m, &mut buf).unwrap();
        let d = read_obj(&buf[..], &ReadOptions::default()).unwrap();
        assert_eq!(d.mesh, m);
        assert_eq!(
            d.materials.iter().map(|m| m.0).collect::<Vec<_>>(),
            vec![0, 2, 4]
        );
    }

    #[test]
    fn polygons_negative_indices_and_materials() {
        let src = "# quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nf 1/1 2/1 3/1\nusemtl red\nf -4//1 -2//1 -1//1\nusemtl blue\nf 1 2 3 4\n";
        let d = read_obj(src.as_bytes(), &ReadOptions::default()).unwrap();
        assert_eq!(
            d.mesh.triangles,
            vec![[0, 1, 2], [0, 2, 3], [0, 1, 2], [0, 2, 3]]
        );
        assert_eq!(d.mesh.tri_attr, vec![0, 1, 2, 2]);
        assert_eq!(
            d.materials,
            vec![(1, "red".to_string()), (2, "blue".to_string())]
        );
    }

    #[test]
    fn broken_obj_errors() {
        for bad in [
            "v 0 0\n",
            "v 0 0 0\nf 1 2 3\n",
            "v 0 0 0\nf 0 1 1\n",
            "v 0 0 0\nv 1 0 0\nf 1 2\n",
            "v 1 2 x\n",
            "weird\n",
        ] {
            assert!(
                read_obj(bad.as_bytes(), &ReadOptions::default()).is_err(),
                "{bad}"
            );
        }
        let long = format!("v {} 0 0\n", "1".repeat(100_000));
        assert!(read_obj(long.as_bytes(), &ReadOptions::default()).is_err());
    }
}
