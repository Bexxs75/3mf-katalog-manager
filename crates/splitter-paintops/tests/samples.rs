mod common;
#[path = "../examples/support/mod.rs"]
mod support;

use common::*;
use splitter_mesh::Mesh;
use splitter_paintops::{models, smooth_boundaries, SmoothOptions};

fn encode(mesh: &Mesh) -> Vec<u8> {
    let mut data = b"PMSH1\0\0\0".to_vec();
    data.extend((mesh.positions.len() as u32).to_le_bytes());
    data.extend((mesh.triangles.len() as u32).to_le_bytes());
    for p in &mesh.positions {
        for c in p {
            data.extend(c.to_le_bytes());
        }
    }
    for t in &mesh.triangles {
        for v in t {
            data.extend(v.to_le_bytes());
        }
    }
    for a in &mesh.tri_attr {
        data.extend(a.to_le_bytes());
    }
    data
}

fn check_sample(mut mesh: Mesh) {
    let original = mesh.clone();
    let before = checked(&mesh);
    assert!(before.watertight, "sample must be a closed manifold mesh");
    let opts = SmoothOptions::default();
    let (edit, report) = smooth_boundaries(&mut mesh, &opts).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(mesh.tri_attr.len(), mesh.triangles.len());
    assert!(after
        .area_by_color
        .keys()
        .all(|c| before.area_by_color.contains_key(c)));
    for (color, area) in &before.area_by_color {
        assert!(
            (area_of(&after, *color) - area).abs() <= 2e-3 * before.total_area,
            "colour {color}: {area} -> {}",
            area_of(&after, *color)
        );
    }
    let mut again = original.clone();
    let (edit2, report2) = smooth_boundaries(&mut again, &opts).unwrap();
    assert_eq!(again, mesh);
    assert_eq!(edit2, edit);
    assert_eq!(report2, report);
    edit.revert(&mut mesh).unwrap();
    assert_eq!(mesh, original);
}

#[test]
fn generated_pmesh_roundtrip_and_smoothing() {
    let mesh = models::jagged_sphere(20.0, 3, [0.3, 0.2, 1.0]);
    let loaded = support::decode(&encode(&mesh)).unwrap();
    assert_eq!(loaded, mesh);
    check_sample(loaded);
}

#[test]
fn malformed_pmesh_is_rejected() {
    let mesh = models::jagged_sphere(20.0, 1, [0.3, 0.2, 1.0]);
    let bytes = encode(&mesh);
    for len in [0, 7, 15, 16, bytes.len() - 1] {
        assert!(support::decode(&bytes[..len]).is_err());
    }
    let mut bad = bytes.clone();
    bad[16..24].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(support::decode(&bad).is_err());
    let mut bad = bytes;
    let at = 16 + 24 * mesh.positions.len();
    bad[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(support::decode(&bad).is_err());
}

#[test]
fn optional_real_samples() {
    let paths = support::sample_paths().expect("read SPLITTER_PAINTOPS_SAMPLES directory");
    if paths.is_empty() {
        eprintln!("real samples skipped: SPLITTER_PAINTOPS_SAMPLES is unset");
    }
    for path in paths {
        eprintln!("sample: {}", path.display());
        check_sample(support::load(&path).expect("read valid pmesh sample"));
    }
}
