//! Read-only sample support shared by the measurement example and tests.

use splitter_mesh::Mesh;
use std::{
    io,
    path::{Path, PathBuf},
};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// An optional directory of converted `.pmesh` samples, in stable order.
pub fn sample_paths() -> io::Result<Vec<PathBuf>> {
    let Some(dir) = std::env::var_os("SPLITTER_PAINTOPS_SAMPLES") else {
        return Ok(Vec::new());
    };
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|e| e == "pmesh") {
            paths.push(entry.path());
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(invalid(
            "SPLITTER_PAINTOPS_SAMPLES contains no .pmesh files",
        ));
    }
    Ok(paths)
}

pub fn load(path: &Path) -> io::Result<Mesh> {
    decode(&std::fs::read(path)?)
}

pub fn decode(data: &[u8]) -> io::Result<Mesh> {
    if data.len() < 16 || &data[..8] != b"PMSH1\0\0\0" {
        return Err(invalid("invalid pmesh header"));
    }
    let u32_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let (nv, nt) = (u32_at(8) as usize, u32_at(12) as usize);
    let expected = nv
        .checked_mul(24)
        .and_then(|n| nt.checked_mul(16).and_then(|t| n.checked_add(t)))
        .and_then(|n| n.checked_add(16));
    if expected != Some(data.len()) {
        return Err(invalid("pmesh length does not match counts"));
    }
    let mut mesh = Mesh::default();
    let mut at = 16;
    for _ in 0..nv {
        let mut p = [0.0; 3];
        for c in &mut p {
            *c = f64::from_le_bytes(data[at..at + 8].try_into().unwrap());
            at += 8;
        }
        if p.iter().any(|c| !c.is_finite()) {
            return Err(invalid("non-finite pmesh position"));
        }
        mesh.positions.push(p);
    }
    for _ in 0..nt {
        let tri = [u32_at(at), u32_at(at + 4), u32_at(at + 8)];
        if tri.iter().any(|v| *v as usize >= nv) {
            return Err(invalid("pmesh vertex index out of bounds"));
        }
        mesh.triangles.push(tri);
        at += 12;
    }
    for _ in 0..nt {
        mesh.tri_attr.push(u32_at(at));
        at += 4;
    }
    Ok(mesh)
}
