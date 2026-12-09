//! `probe_surface`: the first point where a ray meets the surface of a model.
//!
//! Read-only, no state. The mesh is the one the other read commands see (world coordinates, after
//! the build transforms), every triangle is tested (Moeller-Trumbore, both sides), and the nearest
//! hit in front of the origin wins. The normal is the hit face's, turned against the ray, so a
//! caller that paints from outside always gets the outer side. The face group is the flat,
//! edge-connected patch (neighbouring faces within 1 degree) the hit triangle belongs to.
use crate::{jobs, ops_mesh::Input, ProgressSink};
use serde_json::{json, Value};
use splitter_mesh::{math, Mesh, Topology};
use splitter_protocol::{
    EngineError, ProbeSurfaceArgs, ProbeSurfaceResult, MAX_PROBE_COORDINATE_MM,
};
use std::sync::atomic::AtomicBool;

fn bad(key: &str) -> EngineError {
    crate::ops_mesh::bad(key)
}

/// Faces of one patch differ by at most this angle between neighbours.
const FLAT_DEGREES: f64 = 1.0;
/// Cancellation is looked at this often while triangles are tested.
const CANCEL_EVERY: usize = 1 << 16;

fn sane(v: &[f64; 3]) -> bool {
    v.iter()
        .all(|c| c.is_finite() && c.abs() <= MAX_PROBE_COORDINATE_MM)
}

/// Distance along the ray (direction unit length) to triangle `corners`, if it is in front.
fn hit_distance(origin: [f64; 3], dir: [f64; 3], corners: [[f64; 3]; 3]) -> Option<f64> {
    let [a, b, c] = corners;
    let e1 = math::sub(b, a);
    let e2 = math::sub(c, a);
    let p = math::cross(dir, e2);
    let det = math::dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = math::sub(origin, a);
    let u = math::dot(s, p) * inv;
    // A hair of tolerance so a ray through a shared edge does not slip between two triangles.
    const EDGE: f64 = 1e-9;
    if !(-EDGE..=1.0 + EDGE).contains(&u) {
        return None;
    }
    let q = math::cross(s, e1);
    let v = math::dot(dir, q) * inv;
    if v < -EDGE || u + v > 1.0 + EDGE {
        return None;
    }
    let t = math::dot(e2, q) * inv;
    (t >= 0.0).then_some(t)
}

/// Group number per triangle: flat patches joined across manifold edges, numbered by the lowest
/// triangle of each patch. Also returns how many patches there are.
fn face_groups(mesh: &Mesh, cancel: &AtomicBool) -> Result<(Vec<u32>, u32), EngineError> {
    let topology = Topology::build(mesh);
    let normals = mesh.face_normals();
    let cos = FLAT_DEGREES.to_radians().cos();
    let mut group = vec![u32::MAX; mesh.triangles.len()];
    let mut count = 0u32;
    let mut stack = Vec::new();
    for first in 0..mesh.triangles.len() {
        if first % CANCEL_EVERY == 0 {
            jobs::check_cancel(cancel)?;
        }
        if group[first] != u32::MAX {
            continue;
        }
        group[first] = count;
        stack.push(first as u32);
        while let Some(t) = stack.pop() {
            for n in topology.triangle_neighbors(t).into_iter().flatten() {
                if group[n as usize] == u32::MAX
                    && math::dot(normals[t as usize], normals[n as usize]) >= cos
                {
                    group[n as usize] = count;
                    stack.push(n);
                }
            }
        }
        count += 1;
    }
    Ok((group, count))
}

pub(crate) fn run(
    args: ProbeSurfaceArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if !sane(&args.origin) || !sane(&args.direction) {
        return Err(bad("invalid_ray"));
    }
    let length = math::length(args.direction);
    if length < 1e-9 {
        return Err(bad("invalid_ray"));
    }
    let dir = math::scale(args.direction, 1.0 / length);
    progress.set_stage("read");
    progress.report(0, None);
    let source = Input::read(&args.input, max, cancel)?;
    let objects = source.selected(args.object_id)?;
    progress.set_stage("probe");
    let mut meshes = Vec::with_capacity(objects.len());
    let mut best: Option<(f64, usize, usize)> = None;
    for (i, object) in objects.iter().enumerate() {
        let mesh = source.mesh_cancellable(object, cancel)?;
        for t in 0..mesh.triangles.len() {
            if t % CANCEL_EVERY == 0 {
                jobs::check_cancel(cancel)?;
            }
            if let Some(d) = hit_distance(args.origin, dir, mesh.corners(t)) {
                if best.is_none_or(|(bd, _, _)| d < bd) {
                    best = Some((d, i, t));
                }
            }
        }
        meshes.push(mesh);
        progress.report(i as u64 + 1, Some(objects.len() as u64));
    }
    let Some((distance, object, triangle)) = best else {
        return Ok(json!(ProbeSurfaceResult {
            hit: false,
            point: None,
            normal: None,
            face_group: None,
        }));
    };
    let mut normal = meshes[object].triangle_normal(triangle);
    if math::dot(normal, dir) > 0.0 {
        normal = math::scale(normal, -1.0);
    }
    // Numbers continue across the objects in front of the hit one, so they name one patch.
    let mut offset = 0u32;
    for mesh in &meshes[..object] {
        offset = offset.saturating_add(face_groups(mesh, cancel)?.1);
    }
    let (groups, _) = face_groups(&meshes[object], cancel)?;
    let round = |v: f64| (v * 1e6).round() / 1e6;
    Ok(json!(ProbeSurfaceResult {
        hit: true,
        point: Some(math::add(args.origin, math::scale(dir, distance)).map(round)),
        normal: Some(normal.map(round)),
        face_group: Some(offset.saturating_add(groups[triangle])),
    }))
}
