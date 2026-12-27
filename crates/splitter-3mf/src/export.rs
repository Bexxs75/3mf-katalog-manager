//! Export of parts as STL (one file per part, optionally in one ZIP) and OBJ (one file with a
//! group per part and an optional material file with the filament colours).
//!
//! The mesh formats themselves come from `splitter-mesh`; this module adds what belongs to a
//! set of parts: safe file names, positions, the archive, and groups with colours.

use crate::bambu::Filament;
use crate::error::{Error, Result};
use crate::package::{Entry, Package};
use crate::transform::Transform;
use splitter_mesh::io::stl::{write_stl, StlFormat};
use splitter_mesh::Mesh;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// One part to export.
#[derive(Debug, Clone)]
pub struct ExportPart<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    /// Applied to the vertices before writing (for example the build transform, to export at
    /// the position on the plate). `None` writes the mesh as it is.
    pub transform: Option<Transform>,
    /// 1-based filament, used for the OBJ material.
    pub filament: Option<u32>,
}

/// Turns a part name into a file name that is safe on Windows, macOS and Linux:
/// no path separators, no control or reserved characters, no reserved device names, at most 80 characters.
pub fn safe_file_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    s = s.trim().trim_matches('.').trim().chars().take(80).collect();
    let stem = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if s.is_empty() || reserved {
        s = format!("Teil_{s}").trim_end_matches('_').to_owned();
    }
    s
}

fn unique(name: String, taken: &mut BTreeSet<String>) -> String {
    let mut candidate = name.clone();
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{name} ({n})");
        n += 1;
    }
    candidate
}

fn placed(part: &ExportPart<'_>) -> Result<Mesh> {
    if !part.mesh.is_valid_indexing() {
        return Err(Error::Request(format!(
            "part {:?} has triangle indices out of range",
            part.name
        )));
    }
    let mut mesh = part.mesh.clone();
    if let Some(t) = part.transform.filter(|t| !t.is_identity()) {
        for p in &mut mesh.positions {
            *p = t.apply(*p);
        }
        if t.determinant() < 0.0 {
            for tri in &mut mesh.triangles {
                tri.swap(1, 2);
            }
        }
    }
    Ok(mesh)
}

/// One STL per part: `(file name, content)`. File names are unique and safe.
pub fn stl_files(parts: &[ExportPart<'_>], format: StlFormat) -> Result<Vec<(String, Vec<u8>)>> {
    let mut taken = BTreeSet::new();
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        let mesh = placed(p)?;
        let mut bytes = Vec::new();
        write_stl(&mesh, &mut bytes, format).map_err(|e| Error::Io(e.to_string()))?;
        out.push((
            format!("{}.stl", unique(safe_file_name(p.name), &mut taken)),
            bytes,
        ));
    }
    Ok(out)
}

/// All parts as binary STL files in one ZIP archive.
pub fn stl_zip(parts: &[ExportPart<'_>]) -> Result<Vec<u8>> {
    let entries = stl_files(parts, StlFormat::Binary)?
        .into_iter()
        .map(|(name, data)| Entry::new(&name, data))
        .collect();
    Package::new(entries).write()
}

fn obj_token(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() || c == '#' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if s.is_empty() {
        "Teil".into()
    } else {
        s
    }
}

/// One OBJ with an object (`o`) per part. With `mtl_file`, the parts reference the materials
/// `filament_<n>` of that file (see [`mtl`]).
pub fn obj(parts: &[ExportPart<'_>], mtl_file: Option<&str>) -> Result<Vec<u8>> {
    let mut out = String::from("# Modell-Splitter\n");
    if let Some(m) = mtl_file {
        let _ = writeln!(out, "mtllib {}", safe_file_name(m));
    }
    let mut offset = 1u64;
    for p in parts {
        let mesh = placed(p)?;
        if mesh.positions.iter().flatten().any(|c| !c.is_finite()) {
            return Err(Error::Request(format!(
                "part {:?} has non-finite coordinates",
                p.name
            )));
        }
        let _ = writeln!(out, "o {}", obj_token(p.name));
        for v in &mesh.positions {
            let _ = writeln!(out, "v {} {} {}", v[0], v[2], -v[1]);
        }
        let mut current: Option<u32> = None;
        for (i, t) in mesh.triangles.iter().enumerate() {
            // The filament per triangle wins over the filament of the part.
            let filament = Some(mesh.attr(i)).filter(|&a| a != 0).or(p.filament);
            if mtl_file.is_some() && filament != current {
                if let Some(f) = filament {
                    let _ = writeln!(out, "usemtl filament_{f}");
                }
                current = filament;
            }
            let _ = writeln!(
                out,
                "f {} {} {}",
                u64::from(t[0]) + offset,
                u64::from(t[1]) + offset,
                u64::from(t[2]) + offset
            );
        }
        offset += mesh.positions.len() as u64;
    }
    Ok(out.into_bytes())
}

fn hex_colour(c: &str) -> Option<[f64; 3]> {
    let h = c.trim().strip_prefix('#')?;
    if h.len() < 6 || !h.is_ascii() {
        return None;
    }
    let ch = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|v| f64::from(v) / 255.0)
    };
    Some([ch(0)?, ch(2)?, ch(4)?])
}

/// Material file for [`obj`]: one material `filament_<n>` per filament with its colour.
pub fn mtl(filaments: &[Filament]) -> Vec<u8> {
    let mut out = String::from("# Modell-Splitter\n");
    for f in filaments {
        let [r, g, b] = f
            .colour
            .as_deref()
            .and_then(hex_colour)
            .unwrap_or([0.8, 0.8, 0.8]);
        let _ = writeln!(
            out,
            "newmtl filament_{}\nKd {r:.4} {g:.4} {b:.4}\nKa 0 0 0\nd 1\nillum 1",
            f.index
        );
    }
    out.into_bytes()
}

/// A part with its own data, as collected from a document.
#[derive(Debug, Clone)]
pub struct OwnedPart {
    pub name: String,
    pub mesh: Mesh,
    pub transform: Option<Transform>,
    pub filament: Option<u32>,
    pub plate: Option<u32>,
}

impl OwnedPart {
    pub fn as_export(&self) -> ExportPart<'_> {
        ExportPart {
            name: &self.name,
            mesh: &self.mesh,
            transform: self.transform,
            filament: self.filament,
        }
    }
}

/// Every build item of a document as an export part. With `on_plate` the parts are exported
/// where they sit in the project, otherwise in the frame of their object.
pub fn document_parts(doc: &crate::Document, on_plate: bool) -> Result<Vec<OwnedPart>> {
    let mut out = Vec::new();
    for b in doc.build_objects()? {
        let o = doc.resolve_object(b.object_id)?;
        if o.mesh.triangles.is_empty() {
            continue;
        }
        out.push(OwnedPart {
            name: b
                .name
                .clone()
                .unwrap_or_else(|| format!("Objekt {}", b.object_id)),
            mesh: o.mesh,
            transform: on_plate.then_some(b.transform),
            filament: b.extruder,
            plate: b.plate,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;
    use splitter_mesh::io::ReadOptions;

    fn tetra() -> Mesh {
        Mesh::new(
            vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        )
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(safe_file_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_file_name("a:b*c?"), "a_b_c_");
        assert_eq!(safe_file_name("CON"), "Teil_CON");
        assert_eq!(safe_file_name("com1.txt"), "Teil_com1.txt");
        assert_eq!(safe_file_name("  ..  "), "Teil");
        assert_eq!(safe_file_name("Würfel – Teil 1"), "Würfel – Teil 1");
        assert!(safe_file_name(&"x".repeat(500)).chars().count() <= 80);
    }

    #[test]
    fn stl_per_part_and_zip() {
        let m = tetra();
        let parts = [
            ExportPart {
                name: "Teil",
                mesh: &m,
                transform: None,
                filament: None,
            },
            ExportPart {
                name: "teil",
                mesh: &m,
                transform: Some(Transform::translation([10., 0., 0.])),
                filament: Some(2),
            },
        ];
        let files = stl_files(&parts, StlFormat::Binary).unwrap();
        assert_eq!(
            files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
            vec!["Teil.stl", "teil (2).stl"]
        );
        let back = splitter_mesh::io::stl::read_stl(files[1].1.as_slice(), &ReadOptions::default())
            .unwrap();
        assert_eq!(back.triangles.len(), 4);
        assert_eq!(back.bounding_box().unwrap().0[0], 10.0);
        assert!((back.signed_volume() - m.signed_volume()).abs() < 1e-9);
        let zip = stl_zip(&parts).unwrap();
        let pkg = Package::read(&zip, &Limits::small()).unwrap();
        assert_eq!(
            pkg.names().collect::<Vec<_>>(),
            vec!["Teil.stl", "teil (2).stl"]
        );
        assert_eq!(pkg.get("Teil.stl").unwrap(), files[0].1.as_slice());
    }

    #[test]
    fn obj_groups_and_materials() {
        let mut m = tetra();
        m.tri_attr = vec![1, 1, 3, 3];
        let n = tetra();
        let mirror = Transform([-1., 0., 0., 0., 1., 0., 0., 0., 1., 5., 0., 0.]);
        let parts = [
            ExportPart {
                name: "A B",
                mesh: &m,
                transform: None,
                filament: Some(1),
            },
            ExportPart {
                name: "C",
                mesh: &n,
                transform: Some(mirror),
                filament: Some(2),
            },
        ];
        let text = String::from_utf8(obj(&parts, Some("teile.mtl")).unwrap()).unwrap();
        assert!(text.contains("mtllib teile.mtl\n"));
        assert!(text.contains("o A_B\n") && text.contains("o C\n"));
        assert_eq!(text.matches("usemtl").count(), 3);
        assert!(
            text.contains("f 5 6 7\n"),
            "second part starts at vertex 5 and is re-wound after mirroring: {text}"
        );
        let back =
            splitter_mesh::io::obj::read_obj(text.as_bytes(), &ReadOptions::default()).unwrap();
        assert_eq!(back.mesh.triangles.len(), 8);
        assert_eq!(&back.mesh.positions[..m.positions.len()], &m.positions);
        assert!(
            (back.mesh.signed_volume() - 2.0 * m.signed_volume()).abs() < 1e-9,
            "mirrored part keeps outward orientation"
        );
        let f = [
            Filament {
                index: 1,
                colour: Some("#FF0000".into()),
                material: None,
                settings_id: None,
            },
            Filament {
                index: 2,
                colour: None,
                material: None,
                settings_id: None,
            },
        ];
        let mtl = String::from_utf8(mtl(&f)).unwrap();
        assert!(mtl.contains("newmtl filament_1\nKd 1.0000 0.0000 0.0000"));
        assert!(mtl.contains("newmtl filament_2\nKd 0.8000"));
    }
}
