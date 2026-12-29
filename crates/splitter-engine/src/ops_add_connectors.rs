use crate::{
    bed, jobs,
    ops_mesh::{self, Input, Output},
    project, ProgressSink,
};
use serde_json::{json, Value};
use splitter_3mf::{document::BuildObject, transform::Transform};
use splitter_connectors as c;
use splitter_mesh::{
    math::{dist, dot, sub},
    Mesh,
};
use splitter_protocol::{add_connectors as wire, CapInfo, EngineError};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::atomic::AtomicBool,
};

/// Cap data is measured in double precision, the part files store single precision, so the same
/// face differs by a few 1e-6 mm after writing. Looser than that would confuse neighbouring faces.
fn cap_tolerance(area_mm2: f64) -> f64 {
    1e-4 * area_mm2.sqrt().max(1.0)
}

fn rim(r: &wire::RimSpec) -> Result<c::RimSpec, EngineError> {
    let spec = c::RimSpec {
        width_mm: r.width_mm,
        height_mm: r.height_mm,
        edge_distance_mm: r.edge_distance_mm,
        clearance_mm: r.clearance_mm,
        axial_clearance_mm: r.axial_clearance_mm.unwrap_or(r.clearance_mm),
    };
    spec.validate()
        .map_err(|_| ops_mesh::bad("invalid_rim_spec"))?;
    Ok(spec)
}

fn adapter_union(
    a: &splitter_adapters::ManifoldAdapter,
    x: &Mesh,
    y: &Mesh,
) -> Result<Mesh, EngineError> {
    c::BooleanOps::union(a, x, y).map_err(|_| ops_mesh::failed("rim_boolean_failed"))
}

fn adapter_difference(
    a: &splitter_adapters::ManifoldAdapter,
    x: &Mesh,
    y: &Mesh,
) -> Result<Mesh, EngineError> {
    c::BooleanOps::difference(a, x, y).map_err(|_| ops_mesh::failed("rim_boolean_failed"))
}

fn rim_failure(e: c::RimError) -> EngineError {
    match e {
        c::RimError::InvalidSpec => ops_mesh::bad("invalid_rim_spec"),
        c::RimError::FaceTooSmall => ops_mesh::failed("rim_face_too_small"),
        c::RimError::Boolean => ops_mesh::failed("rim_boolean_failed"),
    }
}

fn spec(s: &wire::ConnectorSpec) -> Result<c::ConnectorSpec, EngineError> {
    let axial = s.axial_clearance_mm.unwrap_or(s.clearance_mm);
    if !s.clearance_mm.is_finite() || s.clearance_mm < 0.0 || !axial.is_finite() || axial < 0.0 {
        return Err(ops_mesh::bad("invalid_connector_spec"));
    }
    if matches!(s.shape, wire::ConnectorShape::None) {
        return Ok(c::ConnectorSpec {
            shape: c::ConnectorShape::None,
            ..Default::default()
        });
    }
    let spec = c::ConnectorSpec {
        shape: match s.shape {
            wire::ConnectorShape::None => c::ConnectorShape::None,
            wire::ConnectorShape::TriangularPrism => c::ConnectorShape::TriangularPrism,
            wire::ConnectorShape::Cylinder => c::ConnectorShape::Cylinder,
            wire::ConnectorShape::Cuboid => c::ConnectorShape::Cuboid,
        },
        peg: match s.peg {
            wire::PegKind::Partial => c::PegKind::Partial,
            wire::PegKind::Body => c::PegKind::Body,
        },
        size_mm: s.size_mm,
        length_mm: s.length_mm,
        aspect: s.aspect,
        chamfer_mm: s.chamfer_mm,
        clearance: c::Clearance::lateral_axial(s.clearance_mm, axial),
        segments: s.segments,
        tilt: [0.0, 0.0],
    };
    spec.validate()
        .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
    Ok(spec)
}

/// Recover a uniquely identified connected planar region, including its holes.
fn region(mesh: &Mesh, cap: &CapInfo, frame: &c::Frame) -> Result<c::Region2, EngineError> {
    if !cap.area_mm2.is_finite()
        || cap.area_mm2 <= 0.0
        || cap
            .centroid
            .iter()
            .chain(&cap.normal)
            .any(|v| !v.is_finite())
        || (dot(cap.normal, cap.normal) - 1.0).abs() > 1e-6
    {
        return Err(ops_mesh::bad("invalid_cap"));
    }
    let tol = cap_tolerance(cap.area_mm2);
    let tris: Vec<_> = (0..mesh.triangles.len())
        .filter(|&i| {
            dot(mesh.triangle_normal(i), cap.normal) > 1.0 - 1e-7
                && mesh
                    .corners(i)
                    .iter()
                    .all(|&p| frame.to_local(p).1.abs() <= tol)
        })
        .map(|i| i as u32)
        .collect();
    let surface = splitter_mesh::submesh(mesh, &tris);
    let mut matches: Vec<_> = splitter_mesh::split_components(&surface)
        .into_iter()
        .filter(|m| {
            (m.surface_area() - cap.area_mm2).abs() <= 1e-5 * cap.area_mm2.max(1.0)
                && m.surface_centroid()
                    .is_some_and(|p| dist(p, cap.centroid) <= tol)
        })
        .collect();
    if matches.len() != 1 {
        return Err(ops_mesh::bad("cap_geometry_mismatch"));
    }
    let surface = matches.remove(0);
    let boundaries = splitter_mesh::Topology::build(&surface).boundary_loops();
    if boundaries.is_empty() || boundaries.iter().any(|l| !l.closed || !l.consistent) {
        return Err(ops_mesh::bad("invalid_cap_boundary"));
    }
    let mut loops: Vec<Vec<[f64; 2]>> = boundaries
        .iter()
        .map(|l| {
            l.vertices
                .iter()
                .map(|&v| frame.to_local(surface.positions[v as usize]).0)
                .collect()
        })
        .collect();
    loops.sort_by(|a, b| {
        c::geom2::signed_area(b)
            .abs()
            .total_cmp(&c::geom2::signed_area(a).abs())
    });
    let outer = loops.remove(0);
    let region =
        c::Region2::new(outer, loops).map_err(|_| ops_mesh::bad("invalid_cap_boundary"))?;
    if !region.is_simple() {
        return Err(ops_mesh::bad("invalid_cap_boundary"));
    }
    Ok(region)
}

/// The request's settings in the connector crate's terms, checked before any file is read.
#[derive(Clone)]
struct Settings {
    spec: c::ConnectorSpec,
    rim: Option<c::RimSpec>,
    connectors: bool,
    params: c::PlacementParams,
    /// The printer, when parts lie on the bed and have to be laid on it again.
    bed: Option<Bed>,
    axis: wire::ConnectorAxis,
    /// Tilted axes: the angle asked for, degrees; `None` follows the part.
    tilt_deg: Option<f64>,
}

#[derive(Clone)]
struct Bed {
    printer: splitter_fit::PrinterSpec,
    upright: bool,
}

impl Settings {
    /// Pegs fixed to side A or a ridge: something sticks out of side A's face.
    fn protrudes(&self) -> bool {
        (self.connectors && self.spec.peg == c::PegKind::Partial) || self.rim.is_some()
    }
}

fn bed_of(args: &wire::AddConnectorsArgs) -> Result<Option<Bed>, EngineError> {
    if args.parts.iter().all(|p| p.placement.is_none()) {
        return Ok(None);
    }
    if args
        .parts
        .iter()
        .filter_map(|p| p.placement)
        .any(|t| !bed::is_rigid(&Transform(t)))
    {
        return Err(ops_mesh::bad("invalid_part_placement"));
    }
    let printer: splitter_fit::PrinterSpec = serde_json::from_value(
        args.printer
            .clone()
            .ok_or_else(|| ops_mesh::bad("printer_required"))?,
    )
    .map_err(|_| ops_mesh::bad("invalid_printer"))?;
    printer
        .validate()
        .map_err(|_| ops_mesh::bad("invalid_printer"))?;
    Ok(Some(Bed {
        printer,
        upright: args.upright,
    }))
}

fn settings(args: &wire::AddConnectorsArgs) -> Result<Settings, EngineError> {
    let ids: BTreeSet<_> = args.parts.iter().map(|p| p.part_id.as_str()).collect();
    if args.pairs.is_empty()
        || args.pairs.len() > splitter_protocol::MAX_PARTS
        || args.parts.len() < 2
        || args.parts.len() > splitter_protocol::MAX_PARTS
        || ids.len() != args.parts.len()
        || ids.contains("")
    {
        return Err(ops_mesh::bad("cap_pairs_required"));
    }
    if [args.min_wall_mm, args.min_spacing_mm]
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(ops_mesh::bad("invalid_placement"));
    }
    let spec = spec(&args.spec)?;
    let rim = args.rim.as_ref().map(rim).transpose()?;
    let connectors = spec.shape != c::ConnectorShape::None;
    if !connectors && rim.is_none() {
        return Err(ops_mesh::bad("invalid_connector_spec"));
    }
    if args
        .tilt_deg
        .is_some_and(|d| !d.is_finite() || !(0.0..=c::consts::MAX_TILT_DEG).contains(&d))
    {
        return Err(ops_mesh::bad("invalid_connector_tilt"));
    }
    let count = match args.count {
        wire::ConnectorCount::Fixed { count } if count > 0 && count <= 64 => {
            c::CountRule::Fixed(count)
        }
        wire::ConnectorCount::Area { cm2 } if cm2.is_finite() && cm2 > 0.0 => {
            c::CountRule::AreaPerConnector { cm2 }
        }
        wire::ConnectorCount::Coverage { percent }
            if percent.is_finite() && percent > 0.0 && percent <= 100.0 =>
        {
            c::CountRule::Coverage { percent }
        }
        _ => return Err(ops_mesh::bad("invalid_connector_count")),
    };
    let params = c::PlacementParams {
        count,
        min_wall_mm: args.min_wall_mm,
        min_spacing_mm: args.min_spacing_mm,
        ..Default::default()
    };
    Ok(Settings {
        spec,
        rim,
        connectors,
        params,
        bed: bed_of(args)?,
        axis: args.axis,
        tilt_deg: args.tilt_deg,
    })
}

/// The cap `id` and the index of the one part that holds it.
fn owner<'a>(
    parts: &'a [wire::ConnectorInput],
    id: &str,
) -> Result<(usize, &'a CapInfo), EngineError> {
    let found: Vec<_> = parts
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            p.caps
                .iter()
                .filter(|c| c.cap_id == id)
                .map(move |c| (i, c))
        })
        .collect();
    if found.len() != 1 {
        return Err(ops_mesh::bad("cap_not_found"));
    }
    Ok(found[0])
}

/// One selected face pair by its caps: `a` is the part that gets the pegs (or the ridge).
struct Owner<'a> {
    a: usize,
    ca: &'a CapInfo,
    b: usize,
    cb: &'a CapInfo,
    /// Index of the undivided part when its cap has several opposite sections.
    whole: Option<usize>,
}

/// Checks every selected pair before any file is read. For parts that lie on the bed, side A
/// moves to the part whose face does not point down, so pegs and ridges do not hang into the bed.
fn owners<'a>(
    args: &'a wire::AddConnectorsArgs,
    s: &Settings,
) -> Result<Vec<Owner<'a>>, EngineError> {
    let mut seen = BTreeSet::new();
    let mut owners = Vec::new();
    for pair in &args.pairs {
        // A face belongs to one pair only; a second use would cut into the first one's pegs.
        if !seen.insert(&pair.cap_a) || !seen.insert(&pair.cap_b) {
            return Err(ops_mesh::bad("duplicate_cap_pair"));
        }
        let (ia, ca) = owner(&args.parts, &pair.cap_a)?;
        let (ib, cb) = owner(&args.parts, &pair.cap_b)?;
        let mutual = ia != ib
            && ca
                .pair
                .as_ref()
                .is_some_and(|p| p.part_id == args.parts[ib].part_id && p.cap_id == cb.cap_id)
            && cb
                .pair
                .as_ref()
                .is_some_and(|p| p.part_id == args.parts[ia].part_id && p.cap_id == ca.cap_id);
        if !mutual || ca.plane != cb.plane || dot(ca.normal, cb.normal) > -1.0 + 1e-7 {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        let whole = [(ia, ca, cb), (ib, cb, ca)]
            .into_iter()
            .find_map(|(i, cap, other)| {
                (cap.area_mm2 > other.area_mm2
                    && args.parts[i].caps.iter().any(|sibling| {
                        sibling.cap_id != cap.cap_id
                            && sibling.plane == cap.plane
                            && sibling.area_mm2 == cap.area_mm2
                            && sibling.centroid == cap.centroid
                            && sibling.normal == cap.normal
                    }))
                .then_some(i)
            });
        let mut o = Owner {
            whole,
            a: ia,
            ca,
            b: ib,
            cb,
        };
        // Manual positions are given in side A's face, so they keep the side they name.
        if s.protrudes() && pair.positions.is_none() {
            if let (Some(pa), Some(pb)) = (args.parts[ia].placement, args.parts[ib].placement) {
                let (ua, ub) = (bed::up_of(&Transform(pa)), bed::up_of(&Transform(pb)));
                // Put protrusions on the individual sections when possible.
                // The uncut slab can already span the entire bed diagonally.
                if (whole == Some(ia) && bed::may_protrude(cb.normal, ub))
                    || (!bed::may_protrude(ca.normal, ua)
                        && dot(cb.normal, ub) > dot(ca.normal, ua))
                {
                    o = Owner {
                        whole,
                        a: ib,
                        ca: cb,
                        b: ia,
                        cb: ca,
                    };
                }
            }
        }
        owners.push(o);
    }
    Ok(owners)
}

/// A part read from its file: the selected object and its welded mesh in model coordinates.
struct Part {
    input: Rc<Input>,
    object: BuildObject,
    mesh: Mesh,
}

// Keep a parsed document only until the last request for that file has read it.
#[derive(Default)]
struct Inputs {
    first: Vec<usize>,
    remaining: BTreeMap<usize, usize>,
    shared: BTreeMap<usize, Rc<Input>>,
}

impl Inputs {
    fn read_part(
        &mut self,
        k: usize,
        part: &wire::ConnectorInput,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<Part, EngineError> {
        let key = self.first[k];
        let input = match self.shared.remove(&key) {
            Some(input) => input,
            None => Rc::new(Input::read(&part.input, max, cancel)?),
        };
        let remaining = self.remaining.get_mut(&key).expect("known file");
        *remaining -= 1;
        if *remaining > 0 {
            self.shared.insert(key, input.clone());
        }
        let mut objects = input.selected(part.object_id)?;
        if objects.len() != 1 {
            return Err(ops_mesh::bad("connector_object_ambiguous"));
        }
        let object = objects.remove(0);
        let mut mesh = splitter_mesh::weld_vertices(&input.mesh_cancellable(&object, cancel)?, 0.0);
        // A part on the bed goes back to where its caps were measured.
        if let Some(t) = part.placement {
            let back = Transform(t)
                .inverse()
                .ok_or_else(|| ops_mesh::bad("invalid_part_placement"))?;
            move_mesh(&mut mesh, &back);
        }
        Ok(Part {
            input,
            object,
            mesh,
        })
    }
}

fn move_mesh(mesh: &mut Mesh, t: &Transform) {
    for p in &mut mesh.positions {
        *p = t.apply(*p);
    }
}

/// One selected face pair: the parts it joins (`a` carries the pegs) and both regions.
struct Face {
    a: usize,
    b: usize,
    cap_a: String,
    cap_b: String,
    frame: c::Frame,
    ra: c::Region2,
    rb: c::Region2,
    /// One side is a cap that a later cut divided on the other side only.
    section: bool,
}

struct Loaded {
    inputs: Inputs,
    parts: BTreeMap<usize, Part>,
    // At the first request index for each file, all objects explicitly requested from it.
    requested: BTreeMap<usize, BTreeSet<u32>>,
}

/// Every part a selected pair touches, read from its file, by its index in the request.
fn load_parts(
    args: &wire::AddConnectorsArgs,
    owners: &[Owner<'_>],
    max: u64,
    cancel: &AtomicBool,
) -> Result<Loaded, EngineError> {
    if !args.parts.iter().all(|p| {
        std::path::Path::new(&p.input)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    }) {
        return Err(project::unsupported("connector_requires_3mf"));
    }
    let mut inputs = Inputs::default();
    let mut first = BTreeMap::new();
    let mut requested = BTreeMap::<usize, BTreeSet<u32>>::new();
    for (k, part) in args.parts.iter().enumerate() {
        // Only Unix identifies hard links by (dev, ino). Canonical paths
        // do not detect distinct hard links to the same file on Windows.
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            let file = std::fs::metadata(&part.input).map_err(|e| jobs::io_error(&e))?;
            (file.dev(), file.ino())
        };
        #[cfg(not(unix))]
        let identity = std::fs::canonicalize(&part.input).map_err(|e| jobs::io_error(&e))?;
        let index = *first.entry(identity).or_insert(k);
        inputs.first.push(index);
        *inputs.remaining.entry(index).or_default() += 1;
        let ids = requested.entry(index).or_default();
        // An omitted ID is valid only for a single-object file, so it overlaps any other entry.
        if index != k && (part.object_id.is_none() || ids.is_empty()) {
            return Err(ops_mesh::bad("duplicate_connector_object"));
        }
        if let Some(id) = part.object_id {
            if !ids.insert(id) {
                return Err(ops_mesh::bad("duplicate_connector_object"));
            }
        }
    }
    let mut parts = BTreeMap::new();
    for o in owners {
        for i in [o.a, o.b] {
            if let std::collections::btree_map::Entry::Vacant(slot) = parts.entry(i) {
                let part = inputs.read_part(i, &args.parts[i], max, cancel)?;
                if !splitter_mesh::analyze(&part.mesh).is_clean() {
                    return Err(ops_mesh::failed("connector_input_not_watertight"));
                }
                slot.insert(part);
            }
        }
    }
    Ok(Loaded {
        parts,
        requested,
        inputs,
    })
}

/// Both regions of every pair, verified before Boolean operations alter any outline.
fn faces<'m>(
    owners: &[Owner<'_>],
    mesh: &dyn Fn(usize) -> &'m Mesh,
) -> Result<Vec<Face>, EngineError> {
    let mut faces = Vec::new();
    for o in owners {
        let frame = c::Frame::from_normal(o.ca.centroid, o.ca.normal)
            .ok_or_else(|| ops_mesh::bad("invalid_cap"))?;
        let mut ra = region(mesh(o.a), o.ca, &frame)?;
        let mut rb = region(mesh(o.b), o.cb, &frame)?;
        let tol = cap_tolerance(o.ca.area_mm2);
        // For a subdivided fit cap the opposite part defines the shared
        // footprint. Verify containment against every supporting edge of
        // the whole cap. This also rejects concave or perforated parents.
        if let Some(index) = o.whole {
            let (whole, section) = if index == o.a {
                (&mut ra, &rb)
            } else {
                (&mut rb, &ra)
            };
            if !covers_section(whole, section, tol) {
                return Err(ops_mesh::bad("cap_pair_mismatch"));
            }
            *whole = section.clone();
        }
        if (ra.area() - rb.area()).abs() > tol * tol.max(1.0)
            || ra.loops().flatten().any(|&p| rb.boundary_distance(p) > tol)
            || rb.loops().flatten().any(|&p| ra.boundary_distance(p) > tol)
        {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        faces.push(Face {
            a: o.a,
            b: o.b,
            cap_a: o.ca.cap_id.clone(),
            cap_b: o.cb.cap_id.clone(),
            frame,
            ra,
            rb,
            section: o.whole.is_some(),
        });
    }
    Ok(faces)
}

/// Whether `section` lies on the undivided cap `whole`, which has to be convex and solid.
fn covers_section(whole: &c::Region2, section: &c::Region2, tol: f64) -> bool {
    whole.loops().count() == 1
        && whole.segments().all(|(a, b)| {
            let slack = tol * c::geom2::dist(a, b);
            whole
                .outer()
                .iter()
                .chain(section.outer())
                .all(|&p| c::geom2::orient(a, b, p) >= -slack)
        })
}

/// Whether `faces` will accept `whole` paired with each of `sections`. Fit to printer asks
/// before it offers such pairs: one refused pair would refuse the whole request.
pub(crate) fn sections_pairable(whole: (&Mesh, &CapInfo), sections: &[(&Mesh, &CapInfo)]) -> bool {
    let (mesh, cap) = whole;
    let Some(frame) = c::Frame::from_normal(cap.centroid, cap.normal) else {
        return false;
    };
    let Ok(outline) = region(mesh, cap, &frame) else {
        return false;
    };
    // Half the tolerance: the part files are measured again in single precision.
    let tol = 0.5 * cap_tolerance(cap.area_mm2);
    sections.iter().all(|(mesh, cap)| {
        region(mesh, cap, &frame).is_ok_and(|r| covers_section(&outline, &r, tol))
    })
}

/// The other cut faces of a part: flat after the connectors, so the part may lie on them.
fn flat_caps(part: &wire::ConnectorInput, busy: &BTreeSet<&str>) -> Vec<([f64; 3], f64)> {
    part.caps
        .iter()
        .filter(|c| !busy.contains(c.cap_id.as_str()))
        .map(|c| (c.normal, c.area_mm2))
        .collect()
}

/// What sticks out of a part after the connectors: tips (planning only), the outward normals of
/// those faces, and the faces by cap id.
#[derive(Default)]
struct Grown<'a> {
    tips: Vec<[f64; 3]>,
    protruding: Vec<[f64; 3]>,
    faces: BTreeSet<&'a str>,
}

fn placement_blocked(part: usize) -> EngineError {
    ops_mesh::failed("connector_placement_blocked").param("part", part)
}

// Reserve the volume of earlier sockets on each part. A later face can meet
// them at a right angle even when both faces have ample room in isolation.
// Project the boxes once per face, not once per candidate on the sampling grid.
type SocketBoxes = BTreeMap<usize, Vec<([f64; 3], [f64; 3])>>;

fn socket_sides(face: &Face, spec: &c::ConnectorSpec) -> impl Iterator<Item = (usize, c::Side)> {
    std::iter::once((face.b, c::Side::SocketPart))
        .chain((spec.peg == c::PegKind::Body).then_some((face.a, c::Side::PegPart)))
}

fn reserve_sockets(
    boxes: &mut SocketBoxes,
    face: &Face,
    spec: &c::ConnectorSpec,
    placements: &[c::Placement],
) -> Result<(), EngineError> {
    for p in placements {
        let tools = c::build_solids(spec, &face.frame, p)
            .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
        for (part, socket) in [(face.a, tools.socket_a), (face.b, Some(tools.socket_b))] {
            if let Some(bounds) = socket.and_then(|m| m.bounding_box()) {
                boxes.entry(part).or_default().push(bounds);
            }
        }
    }
    Ok(())
}

/// Both faces of a pair without the rim zone: connectors stay inside the ridge.
fn connector_regions(face: &Face, s: &Settings) -> Result<(c::Region2, c::Region2), EngineError> {
    Ok(match &s.rim {
        Some(r) => (
            c::offset_inward(&face.ra, r.reach_mm()).map_err(rim_failure)?,
            c::offset_inward(&face.rb, r.reach_mm()).map_err(rim_failure)?,
        ),
        None => (face.ra.clone(), face.rb.clone()),
    })
}

/// Positions on faces already reduced by [`connector_regions`].
fn placements_in(
    face: &Face,
    boxes: &SocketBoxes,
    ra_c: &c::Region2,
    rb_c: &c::Region2,
    pair: &wire::ConnectorPair,
    s: &Settings,
    spec: &c::ConnectorSpec,
) -> Result<Vec<c::Placement>, EngineError> {
    let clearance = |rotation| -> Result<_, EngineError> {
        let mut blocked = Vec::new();
        for (part, side) in socket_sides(face, spec) {
            let Some(previous) = boxes.get(&part) else {
                continue;
            };
            let local = c::shape::keepout_local(spec, rotation, s.params.min_wall_mm, side)
                .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
            let (lo, hi) = c::to_world_tilted(&local, &face.frame, [0.; 2], spec.tilt)
                .bounding_box()
                .expect("nonempty socket");
            for (min, max) in previous {
                blocked.push((sub(*min, hi), sub(*max, lo)));
            }
        }
        Ok(move |pos| {
            if blocked.is_empty() {
                return true;
            }
            let offset = sub(face.frame.to_world(pos, 0.), face.frame.origin);
            blocked
                .iter()
                .all(|(lo, hi)| (0..3).any(|k| offset[k] < lo[k] || offset[k] > hi[k]))
        })
    };
    let mut placements = Vec::new();
    if !s.connectors {
    } else if let Some(manual) = &pair.positions {
        if manual.is_empty() || manual.len() > 64 {
            return Err(ops_mesh::bad("invalid_connector_count"));
        }
        for p in manual {
            let candidate = c::Placement {
                pos: p.pos,
                rotation: p.rotation,
            };
            for region in [ra_c, rb_c] {
                c::check_manual(region, spec, &s.params, &placements, candidate, &|_| true)
                    .map_err(|e| match e {
                        c::PlacementError::TooCloseToConnector { .. } => {
                            ops_mesh::failed("connector_collision")
                        }
                        _ => ops_mesh::failed("connector_face_too_small"),
                    })?;
            }
            if !clearance(p.rotation)?(p.pos) {
                return Err(ops_mesh::failed("connector_collision"));
            }
            placements.push(candidate);
        }
    } else {
        let clear = clearance(s.params.rotation)?;
        let placed = c::place_auto_with(ra_c, spec, &s.params, &clear)
            .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
        if placed.placements.len() != placed.requested || placed.placements.is_empty() {
            return Err(ops_mesh::failed("connector_face_too_small"));
        }
        placements = placed.placements;
        let mut checked = Vec::new();
        for &p in &placements {
            c::check_manual(rb_c, spec, &s.params, &checked, p, &|_| true)
                .map_err(|_| ops_mesh::failed("connector_face_too_small"))?;
            checked.push(p);
        }
    }
    Ok(placements)
}

/// Whether every socket keeps `min_wall_mm` to the other surfaces of its part (both parts for
/// loose dowels).
fn sockets_fit(
    face: &Face,
    spec: &c::ConnectorSpec,
    placements: &[c::Placement],
    ma: &Mesh,
    mb: &Mesh,
    min_wall_mm: f64,
) -> Result<bool, EngineError> {
    for p in placements {
        for (index, side) in socket_sides(face, spec) {
            let part = if index == face.a { ma } else { mb };
            if !c::depth_clear(part, &face.frame, spec, p, side, min_wall_mm)
                .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The connector spec of one face (with its tilt) and the positions on it. Perpendicular
/// connectors are placed as always; tilted ones lean along the parts first and, when their
/// sockets do not fit that way, try the other tilts (or directions of the asked angle) until
/// every socket stays inside both parts.
fn layout(
    boxes: &SocketBoxes,
    face: &Face,
    pair: &wire::ConnectorPair,
    s: &Settings,
    ma: &Mesh,
    mb: &Mesh,
    cancel: &AtomicBool,
) -> Result<(c::ConnectorSpec, Vec<c::Placement>), EngineError> {
    let (ra_c, rb_c) = connector_regions(face, s)?;
    if !s.connectors || s.axis == wire::ConnectorAxis::Normal {
        return Ok((
            s.spec,
            placements_in(face, boxes, &ra_c, &rb_c, pair, s, &s.spec)?,
        ));
    }
    let min_wall_mm = s.params.min_wall_mm;
    let depth = s.spec.socket_depth() + min_wall_mm;
    let preferred = c::tilt::centerline_tilt(ma, mb, &face.frame, &face.ra, depth);
    let mut refused: Option<EngineError> = None;
    let mut collided = false;
    for tilt in c::tilt::tilt_candidates(preferred, s.tilt_deg) {
        jobs::check_cancel(cancel)?;
        let spec = c::ConnectorSpec { tilt, ..s.spec };
        match placements_in(face, boxes, &ra_c, &rb_c, pair, s, &spec) {
            Ok(p) => {
                if sockets_fit(face, &spec, &p, ma, mb, min_wall_mm)? {
                    return Ok((spec, p));
                }
                collided = true;
            }
            Err(e) => {
                refused.get_or_insert(e);
            }
        }
    }
    Err(if collided {
        ops_mesh::failed("connector_collision")
    } else {
        refused.unwrap_or_else(|| ops_mesh::failed("connector_face_too_small"))
    })
}

/// The most loose dowels per face that keep the whole model within the part limit. Sections of
/// a divided cap only get what is left, so ordinary faces keep the density they would have alone.
fn dowel_limits(parts: usize, s: &Settings, faces: &[Face]) -> Result<Vec<usize>, EngineError> {
    let mut wanted = Vec::new();
    for face in faces {
        let (area, _) = connector_regions(face, s)?;
        let n = c::place::target_count(area.area(), &s.spec, s.params.count);
        wanted.push((face.section, n.min(s.params.max_count)));
    }
    let total = |section: bool, limit: usize| -> usize {
        let of = wanted.iter().filter(|w| w.0 == section);
        of.map(|w| w.1.min(limit)).sum()
    };
    let budget = splitter_protocol::MAX_PARTS.saturating_sub(parts);
    let fitting = |section: bool, budget: usize| {
        (0..=s.params.max_count)
            .rev()
            .find(|&limit| total(section, limit) <= budget)
            .unwrap_or(0)
    };
    let whole = fitting(false, budget).max(1);
    let section = fitting(true, budget.saturating_sub(total(false, whole)));
    Ok(faces
        .iter()
        .map(|f| if f.section { section } else { whole })
        .collect())
}

/// Per part on the bed: what planned connectors stick out of it and on which faces.
fn planned_growth<'a>(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    faces: &'a [Face],
    layouts: &[Layout],
) -> BTreeMap<usize, Grown<'a>> {
    let mut grown: BTreeMap<usize, Grown<'a>> = BTreeMap::new();
    if !s.protrudes() {
        return grown;
    }
    for (face, layout) in faces.iter().zip(layouts) {
        let Some((spec, placements)) = layout else {
            continue;
        };
        if args.parts[face.a].placement.is_some() {
            let entry = grown.entry(face.a).or_default();
            entry.protruding.push(face.frame.n);
            entry.faces.insert(face.cap_a.as_str());
            if s.connectors && s.spec.peg == c::PegKind::Partial {
                // The peg tip with its cross-section, a little wider for square pegs.
                let r = 0.75 * s.spec.size_mm * spec.tilt_stretch();
                let l = spec.length_mm;
                for p in placements {
                    for d in [[0.0, 0.0], [r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]] {
                        let at = [
                            p.pos[0] + d[0] + spec.tilt[0] * l,
                            p.pos[1] + d[1] + spec.tilt[1] * l,
                        ];
                        entry.tips.push(face.frame.to_world(at, l));
                    }
                }
            }
            if let Some(r) = &s.rim {
                for &q in face.ra.outer() {
                    entry.tips.push(face.frame.to_world(q, r.height_mm));
                }
            }
        }
    }
    grown
}

/// Whether part `k` can still lie on the bed with what sticks out of it.
fn stays_on_bed(
    args: &wire::AddConnectorsArgs,
    b: &Bed,
    k: usize,
    g: Grown<'_>,
    mesh: &Mesh,
) -> bool {
    let Some(t) = args.parts[k].placement else {
        return true;
    };
    let mut points = mesh.positions.clone();
    points.extend(g.tips);
    let flat = flat_caps(&args.parts[k], &g.faces);
    let features = bed::Features {
        points: &points,
        protruding: &g.protruding,
        flat: &flat,
    };
    bed::place(&features, Some(&Transform(t)), &b.printer, b.upright).is_some()
}

/// Connectors of one face; `None` for a section of a divided cap that stays without any.
type Layout = Option<(c::ConnectorSpec, Vec<c::Placement>)>;

/// Ordinary faces first: sections of a divided cap only use the room those leave.
fn work_order(faces: &[Face]) -> impl Iterator<Item = usize> + '_ {
    let of = |section: bool| (0..faces.len()).filter(move |&i| faces[i].section == section);
    of(false).chain(of(true))
}

/// Whether `face` may go without connectors after `e`. The pairs of a divided cap are an extra
/// of fit to printer; where they do not work, they must not refuse the ordinary faces.
fn may_skip(pair: &wire::ConnectorPair, face: &Face, e: &EngineError) -> bool {
    use splitter_protocol::ErrorKind;
    face.section
        && pair.positions.is_none()
        && matches!(e.code, ErrorKind::GeometryFailed | ErrorKind::TooManyParts)
}

/// Resolve every face against the same unmodified geometry in preview and
/// execution. The Boolean pass still checks the resulting mesh for safety.
fn checked_layouts<'m>(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    faces: &[Face],
    mesh: &dyn Fn(usize) -> &'m Mesh,
    cancel: &AtomicBool,
) -> Result<Vec<Layout>, EngineError> {
    let mut boxes = SocketBoxes::new();
    let mut layouts: Vec<Layout> = vec![None; faces.len()];
    let mut part_count = args.parts.len();
    // Each loose dowel becomes a file. Cap automatic density across the
    // whole model, leaving fixed counts and manual positions untouched.
    let mut limits = vec![s.params.max_count; faces.len()];
    if s.connectors
        && s.spec.peg == c::PegKind::Body
        && matches!(s.params.count, c::CountRule::AreaPerConnector { .. })
        && args.pairs.iter().all(|p| p.positions.is_none())
    {
        limits = dowel_limits(args.parts.len(), s, faces)?;
    }
    let mut s = s.clone();
    let mut skipped = None;
    for i in work_order(faces) {
        jobs::check_cancel(cancel)?;
        let (pair, face) = (&args.pairs[i], &faces[i]);
        s.params.max_count = limits[i];
        match checked_layout(args, &s, &boxes, pair, face, part_count, mesh, cancel) {
            Ok((spec, placements)) => {
                if spec.peg == c::PegKind::Body {
                    part_count += placements.len();
                }
                reserve_sockets(&mut boxes, face, &spec, &placements)?;
                layouts[i] = Some((spec, placements));
            }
            Err(e) if may_skip(pair, face, &e) => skipped = Some(e),
            Err(e) => return Err(e),
        }
    }
    // Sections whose pegs or ridge would push a part off the bed stay plain as well.
    if let Some(b) = s.bed.as_ref().filter(|_| faces.iter().any(|f| f.section)) {
        for (k, g) in planned_growth(args, &s, faces, &layouts) {
            if stays_on_bed(args, b, k, g, mesh(k)) {
                continue;
            }
            for (i, face) in faces.iter().enumerate().filter(|(_, f)| f.a == k) {
                let e = placement_blocked(k);
                if may_skip(&args.pairs[i], face, &e) && layouts[i].take().is_some() {
                    skipped = Some(e);
                }
            }
        }
    }
    match skipped {
        Some(e) if layouts.iter().all(Option::is_none) => Err(e),
        _ => Ok(layouts),
    }
}

/// The connectors of one face, checked against the parts and the `part_count` files so far.
#[allow(clippy::too_many_arguments)]
fn checked_layout<'m>(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    boxes: &SocketBoxes,
    pair: &wire::ConnectorPair,
    face: &Face,
    part_count: usize,
    mesh: &dyn Fn(usize) -> &'m Mesh,
    cancel: &AtomicBool,
) -> Result<(c::ConnectorSpec, Vec<c::Placement>), EngineError> {
    let (ma, mb) = (mesh(face.a), mesh(face.b));
    let (spec, placements) = layout(boxes, face, pair, s, ma, mb, cancel)?;
    if spec.peg == c::PegKind::Body && part_count + placements.len() > splitter_protocol::MAX_PARTS
    {
        return Err(EngineError::new(splitter_protocol::ErrorKind::TooManyParts));
    }
    if s.axis == wire::ConnectorAxis::Normal
        && !sockets_fit(face, &spec, &placements, ma, mb, args.min_wall_mm)?
    {
        return Err(ops_mesh::failed("connector_collision"));
    }
    if let Some(r) = &s.rim {
        if !rim_depth_fits(mb, &face.frame, r, args.min_wall_mm) {
            return Err(ops_mesh::failed("rim_depth_collision"));
        }
    }
    Ok((spec, placements))
}

/// The parts after every face was joined, by index, and the loose dowels with the index of the
/// part that carries their side A.
struct Joined {
    meshes: BTreeMap<usize, Mesh>,
    dowels: Vec<(usize, Mesh)>,
}

/// Joins all faces of `layouts` one after the other, the same way for a preview and the real
/// run. A section that does not work is dropped from `layouts`.
fn join_all<'m>(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    faces: &[Face],
    layouts: &mut [Layout],
    mesh: &dyn Fn(usize) -> &'m Mesh,
    cancel: &AtomicBool,
    done: &mut dyn FnMut(u64),
) -> Result<Joined, EngineError> {
    let mut meshes: BTreeMap<usize, Mesh> = BTreeMap::new();
    let mut dowels = Vec::new();
    let mut skipped = None;
    for (n, i) in work_order(faces).enumerate() {
        jobs::check_cancel(cancel)?;
        let face = &faces[i];
        if let Some((spec, placements)) = &layouts[i] {
            let now = |k| meshes.get(&k).unwrap_or_else(|| mesh(k));
            match join(args, s, face, spec, placements, [now(face.a), now(face.b)]) {
                Ok(joined) => {
                    meshes.insert(face.a, joined.part_a);
                    meshes.insert(face.b, joined.part_b);
                    dowels.extend(joined.dowels.into_iter().map(|m| (face.a, m)));
                }
                Err(e) if may_skip(&args.pairs[i], face, &e) => {
                    layouts[i] = None;
                    skipped = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        done(n as u64 + 1);
    }
    if let Some(e) = skipped.filter(|_| meshes.is_empty()) {
        return Err(e);
    }
    if meshes
        .values()
        .chain(dowels.iter().map(|(_, m)| m))
        .any(|m| m.is_empty() || !splitter_mesh::analyze(m).is_clean())
    {
        return Err(ops_mesh::failed("connector_result_not_watertight"));
    }
    Ok(Joined { meshes, dowels })
}

/// Sets the connectors and the rim of one face into its two parts as the earlier faces left them.
fn join(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    face: &Face,
    spec: &c::ConnectorSpec,
    placements: &[c::Placement],
    [ma, mb]: [&Mesh; 2],
) -> Result<c::Applied, EngineError> {
    let adapter = splitter_adapters::ManifoldAdapter;
    let mut joined = if s.connectors {
        c::apply_connectors(
            &adapter,
            ma,
            mb,
            &face.frame,
            spec,
            placements,
            &c::ApplyOptions {
                min_wall_mm: args.min_wall_mm,
                attr_a: ma.attr(0),
                attr_b: mb.attr(0),
                ..Default::default()
            },
        )
        .map_err(|e| match e {
            c::ApplyError::DepthCollision { .. } => ops_mesh::failed("connector_collision"),
            c::ApplyError::Boolean(splitter_adapters::AdapterError::Unavailable) => {
                project::unsupported("manifold_unavailable")
            }
            c::ApplyError::Boolean(_) => ops_mesh::failed("connector_boolean_failed"),
            c::ApplyError::Spec(_) => ops_mesh::bad("invalid_connector_spec"),
        })?
    } else {
        c::Applied {
            part_a: ma.clone(),
            part_b: mb.clone(),
            dowels: Vec::new(),
        }
    };
    if let Some(r) = &s.rim {
        let (ridge, groove) =
            c::build_rim(&adapter, &face.ra, &face.frame, r).map_err(rim_failure)?;
        // The groove must stay inside part B: deep enough material behind it, and everything
        // the cutter should remove really was part B (a breakthrough removes less).
        let depth = r.groove_depth_mm();
        let mb = &joined.part_b;
        if !rim_depth_fits(mb, &face.frame, r, args.min_wall_mm) {
            return Err(ops_mesh::failed("rim_depth_collision"));
        }
        let before = mb.signed_volume().abs();
        let new_a = adapter_union(&adapter, &joined.part_a, &ridge)?;
        let new_b = adapter_difference(&adapter, mb, &groove)?;
        let wanted = groove.signed_volume().abs() * depth / (depth + c::rim::OVERLAP_MM);
        if before - new_b.signed_volume().abs() < 0.98 * wanted {
            return Err(ops_mesh::failed("rim_depth_collision"));
        }
        joined.part_a = new_a;
        joined.part_b = new_b;
    }
    Ok(joined)
}

/// Whether part B keeps enough material behind the groove of a rim.
fn rim_depth_fits(mb: &Mesh, frame: &c::Frame, r: &c::RimSpec, min_wall_mm: f64) -> bool {
    let behind = mb
        .positions
        .iter()
        .map(|&p| frame.to_local(p).1)
        .fold(f64::NEG_INFINITY, f64::max);
    behind >= r.groove_depth_mm() + min_wall_mm
}

/// Checks the request like `run` and returns where the connectors would go, without writing a
/// file. Only a rim needs Boolean operations here, on copies of the parts. Sockets that would break through another
/// face of a part, rims without material behind the groove and parts on the bed that would no
/// longer fit it are refused here already.
pub(crate) fn plan(
    args: wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let s = settings(&args)?;
    let owners = owners(&args, &s)?;
    progress.set_stage("read");
    progress.report(0, None);
    let parts = load_parts(&args, &owners, max, cancel)?.parts;
    let meshes = parts.into_iter().map(|(k, p)| (k, p.mesh)).collect();
    let pairs = plan_loaded(&args, &s, &owners, &meshes, cancel)?;
    Ok(json!(wire::PlanConnectorsResult { pairs }))
}

/// `plan` for parts the caller holds in memory: welded meshes in model coordinates by their
/// index in `args.parts`. Fit to printer uses it to check connectors before it cuts anything.
pub(crate) fn plan_parts(
    args: &wire::AddConnectorsArgs,
    meshes: &BTreeMap<usize, Mesh>,
    cancel: &AtomicBool,
) -> Result<Vec<wire::PlannedPair>, EngineError> {
    let s = settings(args)?;
    let owners = owners(args, &s)?;
    for o in &owners {
        for i in [o.a, o.b] {
            if !meshes
                .get(&i)
                .is_some_and(|m| splitter_mesh::analyze(m).is_clean())
            {
                return Err(ops_mesh::failed("connector_input_not_watertight"));
            }
        }
    }
    plan_loaded(args, &s, &owners, meshes, cancel)
}

fn plan_loaded(
    args: &wire::AddConnectorsArgs,
    s: &Settings,
    owners: &[Owner<'_>],
    meshes: &BTreeMap<usize, Mesh>,
    cancel: &AtomicBool,
) -> Result<Vec<wire::PlannedPair>, EngineError> {
    let faces = faces(owners, &|i| &meshes[&i])?;
    let mesh = |i: usize| &meshes[&i];
    let mut layouts = checked_layouts(args, s, &faces, &mesh, cancel)?;
    // Grooves meet tilted sockets and the grooves of other faces only in the real cut, so a rim
    // is tried on copies. Builds without Manifold cannot place connectors either.
    if s.rim.is_some() && cfg!(feature = "manifold") {
        join_all(args, s, &faces, &mut layouts, &mesh, cancel, &mut |_| ())?;
    }
    let mut pairs = Vec::new();
    for (face, layout) in faces.iter().zip(&layouts) {
        // A face that stays plain is no part of the plan: empty points mean a rim alone.
        let Some((spec, placements)) = layout else {
            continue;
        };
        pairs.push(wire::PlannedPair {
            cap_a: face.cap_a.clone(),
            cap_b: face.cap_b.clone(),
            points: placements
                .iter()
                .map(|p| face.frame.to_world(p.pos, 0.0))
                .collect(),
            normal: face.frame.n,
            axis: spec
                .is_tilted()
                .then(|| c::tilt::axis(&face.frame, spec.tilt)),
            tilt_deg: spec.tilt_deg(),
        });
    }
    if let Some(b) = &s.bed {
        for (k, g) in planned_growth(args, s, &faces, &layouts) {
            if !stays_on_bed(args, b, k, g, &meshes[&k]) {
                return Err(placement_blocked(k));
            }
        }
    }
    Ok(pairs)
}

/// A part file with its loose dowels: built together so their origin count and part ids agree.
/// Emit the part first, then each dowel, retaining only one encoded file.
fn encode_with_dowels(
    part: &Part,
    dowels: &[&Mesh],
    mut emit: impl FnMut(usize, Vec<u8>) -> Result<(), EngineError>,
) -> Result<u32, EngineError> {
    let doc0 = &part.input.doc;
    let mut pieces = vec![project::split_part(
        doc0,
        &part.object,
        &project::from_shared(part.mesh.clone()),
    )?];
    for (i, m) in dowels.iter().enumerate() {
        let mut piece =
            project::split_part(doc0, &part.object, &project::from_shared((*m).clone()))?;
        piece.name = Some(format!("Dowel {}", i + 1));
        pieces.push(piece);
    }
    let (mut doc, report) = splitter_3mf::split::apply_split(
        doc0.clone(),
        &pieces,
        &splitter_3mf::SplitOptions {
            run_id: Some(jobs::new_run_id()),
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .map_err(|_| ops_mesh::failed("project_update_failed"))?;
    ops_mesh::retain_origins(doc0, &mut doc, &pieces, &report, 1)?;
    let id = report
        .parts
        .iter()
        .find(|p| p.part == 0)
        .ok_or_else(|| ops_mesh::failed("project_update_failed"))?
        .object_id;
    if pieces.len() == 1 && part.input.objects.len() == 1 {
        emit(0, doc.write().map_err(project::invalid)?)?;
        return Ok(id);
    }
    let all: BTreeSet<_> = doc
        .build_objects()
        .map_err(project::invalid)?
        .iter()
        .map(|o| o.object_id)
        .collect();
    for i in 0..pieces.len() {
        let keep = report
            .parts
            .iter()
            .filter(|p| p.part == i)
            .map(|p| p.object_id)
            .collect();
        emit(i, project::select(&doc, &keep, &all)?)?;
    }
    Ok(id)
}

fn untouched_file(input: &Input, id: u32) -> Result<Vec<u8>, EngineError> {
    let all = input.objects.iter().map(|o| o.object_id).collect();
    project::select(&input.doc, &BTreeSet::from([id]), &all)
}

/// The file with every build item moved on by `delta` (model coordinates of the bed before the
/// connectors -> the bed now).
fn moved(bytes: Vec<u8>, delta: &Transform, max: u64) -> Result<Vec<u8>, EngineError> {
    if delta.is_identity() {
        return Ok(bytes);
    }
    let mut doc = splitter_3mf::Document::read_from(
        std::io::Cursor::new(bytes),
        &splitter_3mf::Limits {
            max_archive_bytes: max,
            max_triangles: crate::mesh_io::MAX_TRIANGLES,
            max_resolved_triangles: crate::mesh_io::MAX_TRIANGLES,
            ..Default::default()
        },
    )
    .map_err(project::invalid)?;
    let transforms = doc
        .build_objects()
        .map_err(project::invalid)?
        .into_iter()
        .map(|o| (o.object_id, o.transform.then(delta)))
        .collect();
    project::set_transforms(&mut doc, &transforms)?;
    doc.write().map_err(|_| {
        EngineError::new(splitter_protocol::ErrorKind::Io).detail("project_write_failed")
    })
}

/// The change from the old bed position of a part to its new one.
fn delta(old: &Transform, new: &Transform) -> Result<Transform, EngineError> {
    Ok(old
        .inverse()
        .ok_or_else(|| ops_mesh::bad("invalid_part_placement"))?
        .then(new))
}

pub(crate) fn run(
    args: wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    jobs::check_output_dir(&args.output_dir)?;
    let s = settings(&args)?;
    let owners = owners(&args, &s)?;
    progress.set_stage("read");
    progress.report(0, None);
    let Loaded {
        mut inputs,
        mut parts,
        mut requested,
    } = load_parts(&args, &owners, max, cancel)?;
    let faces = {
        let parts = &parts;
        faces(&owners, &|i| &parts[&i].mesh)?
    };
    // Per part: normals of its faces with pegs or a ridge, and those faces.
    let mut grown: BTreeMap<usize, Grown<'_>> = BTreeMap::new();
    progress.set_stage("connectors");
    let Joined { meshes, mut dowels } = {
        let mesh = |i: usize| &parts[&i].mesh;
        let mut layouts = checked_layouts(&args, &s, &faces, &mesh, cancel)?;
        let total = Some(args.pairs.len() as u64);
        let mut done = |n| progress.report(n, total);
        let joined = join_all(&args, &s, &faces, &mut layouts, &mesh, cancel, &mut done)?;
        for (face, layout) in faces.iter().zip(&layouts) {
            if s.protrudes() && layout.is_some() {
                let entry = grown.entry(face.a).or_default();
                entry.protruding.push(face.frame.n);
                entry.faces.insert(face.cap_a.as_str());
            }
        }
        joined
    };
    for (k, mesh) in meshes {
        parts.get_mut(&k).expect("read").mesh = mesh;
    }
    // Parts on the bed: where each lies now (pegs may have turned it), and every dowel lying
    // flat. Meshes go back into the old bed coordinates, which the part's file is built for.
    let mut placed: BTreeMap<usize, Transform> = BTreeMap::new();
    let mut dowel_placed: Vec<Option<Transform>> = vec![None; dowels.len()];
    if let Some(b) = &s.bed {
        let none = Grown::default();
        for (&k, part) in &parts {
            let Some(t) = args.parts[k].placement else {
                continue;
            };
            let g = grown.get(&k).unwrap_or(&none);
            let flat = flat_caps(&args.parts[k], &g.faces);
            let features = bed::Features {
                points: &part.mesh.positions,
                protruding: &g.protruding,
                flat: &flat,
            };
            let new = bed::place(&features, Some(&Transform(t)), &b.printer, b.upright)
                .ok_or_else(|| placement_blocked(k))?;
            placed.insert(k, new);
        }
        for (d, (owner, mesh)) in dowels.iter().enumerate() {
            if args.parts[*owner].placement.is_none() {
                continue;
            }
            let features = bed::Features {
                points: &mesh.positions,
                protruding: &[],
                flat: &[],
            };
            dowel_placed[d] = Some(
                bed::place(&features, None, &b.printer, false)
                    .ok_or_else(|| placement_blocked(*owner))?,
            );
        }
    }
    // Parts that take no part in a pair keep their file, but still need room on the plate.
    let mut untouched: BTreeMap<usize, Part> = BTreeMap::new();
    let mut plates: BTreeMap<usize, usize> = BTreeMap::new();
    let mut dowel_plates: Vec<usize> = vec![0; dowels.len()];
    if let Some(b) = &s.bed {
        for (k, input) in args.parts.iter().enumerate() {
            if input.placement.is_some() && !parts.contains_key(&k) {
                untouched.insert(k, inputs.read_part(k, input, max, cancel)?);
            }
        }
        // Every part and dowel on the plates again, none overlapping (pegs and dowels changed
        // the footprints, and new dowels were laid in a corner).
        let mut items: Vec<(&[[f64; 3]], Transform)> = Vec::new();
        let mut owners: Vec<(bool, usize)> = Vec::new();
        for (&k, t) in &placed {
            items.push((&parts[&k].mesh.positions, *t));
            owners.push((false, k));
        }
        for (&k, part) in &untouched {
            let t = Transform(args.parts[k].placement.expect("placed part"));
            items.push((&part.mesh.positions, t));
            owners.push((false, k));
        }
        for (d, t) in dowel_placed.iter().enumerate() {
            if let Some(t) = t {
                items.push((&dowels[d].1.positions, *t));
                owners.push((true, d));
            }
        }
        let mut gap = args.part_gap_mm;
        for part in parts.values().chain(untouched.values()) {
            gap = gap.max(crate::plate_layout::gap_for_document(&part.input.doc)?);
        }
        let on = bed::arrange(&mut items, &b.printer, gap);
        for (((dowel, k), (_, t)), plate) in owners.into_iter().zip(items).zip(on) {
            if dowel {
                dowel_placed[k] = Some(t);
                dowel_plates[k] = plate;
            } else {
                placed.insert(k, t);
                plates.insert(k, plate);
            }
        }
    }
    for (&k, part) in parts.iter_mut() {
        if let Some(t) = args.parts[k].placement {
            move_mesh(&mut part.mesh, &Transform(t));
        }
    }
    for (owner, mesh) in dowels.iter_mut() {
        if let Some(t) = args.parts[*owner].placement {
            move_mesh(mesh, &Transform(t));
        }
    }
    // Number requested parts first, then siblings in build order, then dowels.
    // Only owners of loose dowels need to wait for the final sibling count.
    // They are already resident. Visit them again in request order at the end.
    let deferred: BTreeSet<_> = dowels.iter().map(|(owner, _)| *owner).collect();
    let mut results = BTreeMap::new();
    let mut next = args.parts.len();
    let names = ops_mesh::write_outputs(&args.output_dir, cancel, progress, None, |emit| {
        for (visit, k) in (0..args.parts.len())
            .chain(deferred.iter().copied())
            .enumerate()
        {
            jobs::check_cancel(cancel)?;
            let input = &args.parts[k];
            let modified = parts.remove(&k);
            let touched = modified.is_some();
            let part = match modified.or_else(|| untouched.remove(&k)) {
                Some(part) => part,
                None => inputs.read_part(k, input, max, cancel)?,
            };
            if let Some(ids) = requested.remove(&k) {
                for object in &part.input.objects {
                    if object.object_id == part.object.object_id || ids.contains(&object.object_id)
                    {
                        continue;
                    }
                    if next + dowels.len() >= splitter_protocol::MAX_PARTS {
                        return Err(EngineError::new(splitter_protocol::ErrorKind::TooManyParts));
                    }
                    jobs::check_cancel(cancel)?;
                    let mesh = splitter_mesh::weld_vertices(
                        &part.input.mesh_cancellable(object, cancel)?,
                        0.0,
                    );
                    emit(
                        next,
                        Output::Bytes(&untouched_file(&part.input, object.object_id)?),
                    )?;
                    results.insert(
                        next,
                        (
                            Some(object.object_id),
                            false,
                            splitter_mesh::analyze(&mesh).is_clean(),
                            mesh.signed_volume(),
                            None,
                            0,
                        ),
                    );
                    next += 1;
                }
            }

            if deferred.contains(&k) && visit < args.parts.len() {
                parts.insert(k, part);
                continue;
            }
            let old = input.placement.map(Transform);
            let new = placed.get(&k).copied().or(old);
            if !touched {
                if part.input.objects.len() == 1 && old == new {
                    emit(k, Output::Copy(&input.input))?;
                } else {
                    let mut file = if part.input.objects.len() == 1 {
                        std::fs::read(&input.input).map_err(|e| jobs::io_error(&e))?
                    } else {
                        untouched_file(&part.input, part.object.object_id)?
                    };
                    if let (Some(old), Some(new)) = (old, new) {
                        if old != new {
                            file = moved(file, &delta(&old, &new)?, max)?;
                        }
                    }
                    emit(k, Output::Bytes(&file))?;
                }
                results.insert(
                    k,
                    (
                        Some(part.object.object_id),
                        false,
                        splitter_mesh::analyze(&part.mesh).is_clean(),
                        part.mesh.signed_volume(),
                        new,
                        plates.get(&k).copied().unwrap_or(0),
                    ),
                );

                continue;
            }
            let own: Vec<(usize, &Mesh)> = dowels
                .iter()
                .enumerate()
                .filter(|(_, (o, _))| *o == k)
                .map(|(d, (_, m))| (d, m))
                .collect();
            let meshes: Vec<&Mesh> = own.iter().map(|(_, m)| *m).collect();

            let id = encode_with_dowels(&part, &meshes, |i, mut file| {
                let (index, target) = if i == 0 {
                    (k, new)
                } else {
                    let (d, m) = own[i - 1];
                    let index = next;
                    next += 1;
                    results.insert(
                        index,
                        (
                            None,
                            true,
                            true,
                            m.signed_volume(),
                            dowel_placed[d],
                            dowel_plates[d],
                        ),
                    );
                    (index, dowel_placed[d])
                };
                if let (Some(old), Some(target)) = (old, target) {
                    file = moved(file, &delta(&old, &target)?, max)?;
                }
                emit(index, Output::Bytes(&file))
            })?;
            results.insert(
                k,
                (
                    Some(id),
                    false,
                    true,
                    part.mesh.signed_volume(),
                    new,
                    plates.get(&k).copied().unwrap_or(0),
                ),
            );
        }
        Ok(())
    })?;
    let parts = names
        .into_iter()
        .zip(results.into_values())
        .map(
            |(file, (object_id, dowel, watertight, volume, placement, plate))| {
                wire::ConnectorPartResult {
                    file,
                    object_id,
                    dowel,
                    watertight,
                    volume_mm3: volume.abs(),
                    placement: placement.map(|t| t.0),
                    plate,
                }
            },
        )
        .collect();
    Ok(json!(wire::AddConnectorsResult { parts }))
}

#[test]
fn connector_files_contain_only_the_selected_half_or_dowel() {
    use splitter_3mf::Document;
    use splitter_testkit::models;

    let left = models::cuboid([40.0, 40.0, 20.0]);
    let mut right = left.clone();
    right.translate([70.0, 0.0, 0.0]);
    let dowel = models::cube(4.0);
    let halves = [("Left", &left), ("Right", &right)];
    for count in [1, 2] {
        let doc = Document::from_meshes(&halves[..count]).unwrap();
        let objects = doc.build_objects().unwrap();
        for object in &objects {
            let input = Input {
                doc: doc.clone(),
                objects: objects.clone(),
            };
            let mesh = input.mesh(object).unwrap();
            let part = Part {
                input: Rc::new(input),
                object: object.clone(),
                mesh,
            };
            for dowels in [vec![], vec![&dowel]] {
                let mut files = Vec::new();
                let id = encode_with_dowels(&part, &dowels, |_, file| {
                    files.push(file);
                    Ok(())
                })
                .unwrap();
                assert_eq!(files.len(), 1 + dowels.len());
                for (i, bytes) in files.iter().enumerate() {
                    let doc = Document::read(bytes).unwrap();
                    let objects = doc.build_objects().unwrap();
                    assert_eq!(objects.len(), 1);
                    let input = Input { doc, objects };
                    let selected = input.selected((i == 0).then_some(id)).unwrap();
                    let saved = input.mesh(&selected[0]).unwrap();
                    let expected = if i == 0 { &part.mesh } else { &dowel };
                    assert_eq!(saved.bounding_box(), expected.bounding_box());
                    assert_eq!(saved.triangles.len(), expected.triangles.len());
                }
            }
        }
    }
}
