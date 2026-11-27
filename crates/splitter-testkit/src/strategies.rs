//! proptest strategies producing meshes, transforms and soups.

use std::f64::consts::TAU;

use proptest::prelude::*;
use splitter_mesh::{Mat4, Mesh};

use crate::broken::jittered_soup;
use crate::models::*;

/// A clean reference model plus what is known about it.
#[derive(Debug, Clone)]
pub struct RefModel {
    pub name: &'static str,
    pub mesh: Mesh,
    /// Topological genus (0 for sphere-like, 1 for the torus).
    pub genus: i64,
    /// Exact volume of the triangulated model where it is known in closed form.
    pub volume: Option<f64>,
}

/// Any clean, closed, outward reference model with random dimensions.
pub fn arb_ref_model() -> impl Strategy<Value = RefModel> {
    prop_oneof![
        (1.0..50.0f64, 1.0..50.0f64, 1.0..50.0f64).prop_map(|(x, y, z)| RefModel {
            name: "cuboid",
            mesh: cuboid([x, y, z]),
            genus: 0,
            volume: Some(x * y * z),
        }),
        (1.0..20.0f64, 1usize..5).prop_map(|(s, n)| RefModel {
            name: "cuboid_grid",
            mesh: cuboid_grid([s, 1.5 * s, 0.7 * s], n),
            genus: 0,
            volume: Some(s * 1.5 * s * 0.7 * s),
        }),
        (1.0..50.0f64, 0u32..=3).prop_map(|(r, s)| RefModel {
            name: "icosphere",
            mesh: icosphere(r, s),
            genus: 0,
            volume: None
        }),
        (1.0..30.0f64, 1.0..50.0f64, 3usize..40).prop_map(|(r, h, s)| RefModel {
            name: "cylinder",
            mesh: cylinder(r, h, s),
            genus: 0,
            volume: Some(cylinder_volume(r, h, s)),
        }),
        (10.0..40.0f64, 1.0..9.0f64, 3usize..24, 3usize..16).prop_map(|(big, small, a, b)| {
            RefModel {
                name: "torus",
                mesh: torus(big, small, a, b),
                genus: 1,
                volume: None,
            }
        }),
        (1.0..50.0f64, 1.0..50.0f64).prop_map(|(b, h)| RefModel {
            name: "pyramid",
            mesh: pyramid(b, h),
            genus: 0,
            volume: Some(b * b * h / 3.0),
        }),
        Just(RefModel {
            name: "l_shape",
            mesh: l_shape(),
            genus: 0,
            volume: Some(5000.0)
        }),
        Just(RefModel {
            name: "t_shape",
            mesh: t_shape(),
            genus: 0,
            volume: Some(5000.0)
        }),
    ]
}

/// Just the mesh of [`arb_ref_model`].
pub fn arb_closed_mesh() -> impl Strategy<Value = Mesh> {
    arb_ref_model().prop_map(|m| m.mesh)
}

/// Rotation about a random axis followed by a translation of up to ±100 mm.
pub fn arb_rigid_transform() -> impl Strategy<Value = Mat4> {
    (
        (-1.0..1.0f64, -1.0..1.0f64, -1.0..1.0f64),
        0.0..TAU,
        (-100.0..100.0f64, -100.0..100.0f64, -100.0..100.0f64),
    )
        .prop_map(|((ax, ay, az), angle, (tx, ty, tz))| {
            Mat4::translation([tx, ty, tz]) * Mat4::rotation([ax, ay, az + 1e-3], angle)
        })
}

/// Rigid transform combined with a uniform scale in `[0.1, 10]` and an optional mirror.
/// Returns the matrix and the volume factor (always positive, mirrors keep outward orientation).
pub fn arb_similarity_transform() -> impl Strategy<Value = (Mat4, f64)> {
    (arb_rigid_transform(), 0.1..10.0f64, any::<bool>()).prop_map(|(r, s, mirror)| {
        let m = if mirror {
            Mat4::scaling([-s, s, s])
        } else {
            Mat4::uniform_scaling(s)
        };
        (r * m, s * s * s)
    })
}

/// `(model, unwelded jittered soup of it, tolerance)`: every corner is moved by at most
/// `tolerance / 4` (distance), so welding the soup with `tolerance` must restore the model's
/// topology.
pub fn arb_jittered_soup() -> impl Strategy<Value = (RefModel, Mesh, f64)> {
    (
        arb_ref_model(),
        any::<u64>(),
        prop_oneof![Just(1e-6), Just(1e-4), Just(1e-3)],
    )
        .prop_map(|(model, seed, tol)| {
            let soup = jittered_soup(&model.mesh, tol / (4.0 * 3f64.sqrt()), seed);
            (model, soup, tol)
        })
}

/// Arbitrary (usually broken) triangle sets on a small integer lattice: shared vertices,
/// non-manifold edges, degenerate and duplicate triangles, holes all occur. Not welded.
pub fn arb_lattice_soup(max_triangles: usize) -> impl Strategy<Value = Mesh> {
    proptest::collection::vec(
        proptest::array::uniform3(proptest::array::uniform3(-2i8..=2)),
        0..=max_triangles,
    )
    .prop_map(|tris| {
        let mut m = Mesh::default();
        for t in tris {
            let b = m.positions.len() as u32;
            for p in t {
                m.positions.push([p[0] as f64, p[1] as f64, p[2] as f64]);
            }
            m.triangles.push([b, b + 1, b + 2]);
        }
        m
    })
}

/// A closed model with random attributes `0..colors` per triangle.
pub fn arb_painted_mesh(colors: u32) -> impl Strategy<Value = Mesh> {
    arb_closed_mesh().prop_flat_map(move |m| {
        let n = m.triangles.len();
        proptest::collection::vec(0..colors.max(1), n).prop_map(move |attr| {
            let mut m = m.clone();
            m.tri_attr = attr;
            m
        })
    })
}

/// Random bytes, optionally starting with an STL/OBJ-like prefix (for "never panics" tests of
/// the readers).
pub fn arb_garbage_bytes() -> impl Strategy<Value = Vec<u8>> {
    let prefix = prop_oneof![
        Just(Vec::new()),
        Just(b"solid x\n".to_vec()),
        Just(b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 1 2 3\n".to_vec()),
        Just(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec()),
        Just({
            let mut h = vec![0u8; 80];
            h.extend_from_slice(&3u32.to_le_bytes());
            h
        }),
    ];
    (prefix, proptest::collection::vec(any::<u8>(), 0..400)).prop_map(|(mut p, rest)| {
        p.extend(rest);
        p
    })
}
