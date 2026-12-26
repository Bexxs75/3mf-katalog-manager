//! Socket for the geometry module.
//!
//! The library that cuts, caps and separates meshes lives in its own crate,
//! `splitter-kernel` (own tolerant plane cut; Manifold optional). The module
//! [`kernel`] adapts it to [`Backend`] and [`backend`] returns it; the protocol
//! layer lists it under `capabilities.geometry` and routes the geometry commands
//! to it. [`stub`] is a stand-in without real cutting, kept for tests of the
//! protocol layer.
//!
//! # The boundary
//!
//! The protocol layer owns everything around the computation: checking the
//! request, reading the input file, enforcing the limits, writing the parts,
//! progress lines and error objects. A backend only sees meshes in memory:
//!
//! * [`Mesh`] has the same layout as `splitter_mesh::Mesh` of the splitter
//!   workspace (`positions` in mm, Z up, `triangles` outward-oriented,
//!   `tri_attr` one value per triangle), so an adapter for that kernel is a
//!   field-by-field move without copying the semantics.
//! * [`Backend::cut_plane`] gets the model and the normalised planes and returns
//!   the pieces with the side of every plane they lie on. It polls
//!   [`Job::cancelled`] between steps and may report progress; it never touches
//!   the file system and never prints.
//! * Errors are [`GeometryError`]s, which the protocol layer maps to the stable
//!   error codes. A backend that lacks an operation keeps the default method,
//!   which answers [`GeometryError::Unsupported`].
//!
//! Exchanging the kernel therefore means: another module with `impl Backend`
//! and one line in [`backend`]. Neither the protocol nor the catalog change, and
//! no kernel type crosses this boundary.

use splitter_protocol::{CutPlane, GeometryInfo, OP_PLANE_CUT};

/// Triangle mesh in memory, same layout as `splitter_mesh::Mesh`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// One attribute per triangle (colour or material index); `0` when the file has none.
    pub tri_attr: Vec<u32>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn corners(&self, triangle: usize) -> [[f64; 3]; 3] {
        let [a, b, c] = self.triangles[triangle];
        [
            self.positions[a as usize],
            self.positions[b as usize],
            self.positions[c as usize],
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutOptions {
    /// Close the openings with flat caps.
    pub cap: bool,
    /// Split each side into its disconnected pieces.
    pub separate_pieces: bool,
}

/// Keep the existing reference point for unbounded planes. Bounded cuts
/// require the entire mesh to lie in the positive half of the prism.
pub(crate) fn uncut_side(plane: &CutPlane, mesh: &Mesh, point: [f64; 3]) -> i8 {
    use splitter_mesh::math::{cross, dot, sub};
    let Some(region) = kernel::to_kernel_region(plane) else {
        return if plane.distance(point) >= 0.0 { 1 } else { -1 };
    };
    let Ok(face) = splitter_kernel::Plane::from_point_normal(plane.origin, plane.normal) else {
        return -1;
    };
    let Some(poly) = region.polygon(&face) else {
        return -1;
    };
    // Both shapes are convex and wound counter-clockwise around the normal.
    let walls: Vec<_> = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(&a, &b)| (a, cross(plane.normal, sub(b, a))))
        .collect();
    if !mesh.positions.is_empty()
        && mesh.positions.iter().all(|&v| {
            plane.distance(v) >= 0.0
                && walls
                    .iter()
                    .all(|&(a, inward)| dot(sub(v, a), inward) >= 0.0)
        })
    {
        1
    } else {
        -1
    }
}

/// One result of a cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub part_id: String,
    pub caps: Vec<splitter_protocol::CapInfo>,
    pub mesh: Mesh,
    /// Side of every plane in request order: `1` in front, `-1` behind.
    pub sides: Vec<i8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CutOutcome {
    pub pieces: Vec<Piece>,
    /// False when the module only approximates the cut (see [`stub`]).
    pub exact: bool,
    /// Whether the pieces were capped.
    pub capped: bool,
    /// Sections left uncut because they crossed the edge of an `only_enclosed` region.
    pub skipped_sections: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GeometryError {
    /// The module does not offer this operation.
    Unsupported,
    Cancelled,
    /// No plane crosses the model.
    NothingToCut,
    /// The module could not handle this model. The text goes to the log only
    /// and must not contain paths.
    Failed(String),
}

/// What a running computation may ask of its caller.
pub trait Job {
    /// Record a successful separation for the multi-object region summary.
    fn separated(&mut self, _plane: usize) {}
    fn cancelled(&self) -> bool;
    /// `done` of `total` units of the current step (triangles, planes, ...).
    fn progress(&mut self, done: u64, total: Option<u64>);
}

pub trait Backend: Send + Sync {
    /// Name, version and the operations this module offers (e.g. `plane_cut`).
    fn info(&self) -> GeometryInfo;

    /// Whether [`CutPlane::region`] is honoured by [`Backend::cut_plane`]. A backend that says
    /// `false` is never given a plane with a region (the protocol layer refuses the request).
    fn supports_cut_region(&self) -> bool {
        false
    }

    /// Cuts `mesh` along all `planes` (already normalised, 1 to `MAX_PLANES`).
    fn cut_plane(
        &self,
        mesh: &Mesh,
        planes: &[CutPlane],
        options: CutOptions,
        job: &mut dyn Job,
    ) -> Result<CutOutcome, GeometryError> {
        let _ = (mesh, planes, options, job);
        Err(GeometryError::Unsupported)
    }
}

impl dyn Backend {
    pub fn offers(&self, operation: &str) -> bool {
        self.info().operations.iter().any(|op| op == operation)
    }
}

/// The plugged-in geometry module. `None` stays possible for builds that ship
/// the frame only.
pub fn backend() -> Option<&'static dyn Backend> {
    static KERNEL: kernel::KernelBackend = kernel::KernelBackend;
    Some(&KERNEL)
}

/// Adapter for `splitter-kernel`: converts meshes and planes at the boundary,
/// runs the multi-cut tree and reports for every leaf the side of every plane.
pub mod kernel {
    use super::*;
    use splitter_kernel::{KernelChoice, Plane, Side, Splitter};
    use splitter_protocol::CutRegion as WireRegion;

    pub(super) fn to_kernel_region(plane: &CutPlane) -> Option<splitter_kernel::CutRegion> {
        use splitter_kernel::RegionShape;
        let shape = match plane.region? {
            WireRegion::Rect {
                width,
                height,
                center_u,
                center_v,
                rotation_deg,
                ..
            } => RegionShape::Rect {
                width,
                height,
                center: [center_u, center_v],
                rotation_deg,
            },
            WireRegion::Circle {
                radius,
                center_u,
                center_v,
                ..
            } => RegionShape::Circle {
                radius,
                center: [center_u, center_v],
            },
        };
        Some(splitter_kernel::CutRegion {
            origin: plane.origin,
            shape,
            only_enclosed: plane.region?.only_enclosed(),
        })
    }

    pub struct KernelBackend;

    pub const NAME: &str = "splitter-kernel";

    fn to_kernel(mesh: &Mesh) -> splitter_mesh::Mesh {
        splitter_mesh::Mesh {
            positions: mesh.positions.clone(),
            triangles: mesh.triangles.clone(),
            tri_attr: mesh.tri_attr.clone(),
        }
    }

    fn from_kernel(mesh: splitter_mesh::Mesh) -> Mesh {
        let tri_attr = if mesh.tri_attr.len() == mesh.triangles.len() {
            mesh.tri_attr
        } else {
            vec![0; mesh.triangles.len()]
        };
        Mesh {
            positions: mesh.positions,
            triangles: mesh.triangles,
            tri_attr,
        }
    }

    impl Backend for KernelBackend {
        fn info(&self) -> GeometryInfo {
            GeometryInfo {
                name: NAME.into(),
                version: env!("CARGO_PKG_VERSION").into(),
                operations: vec![OP_PLANE_CUT.into()],
            }
        }

        fn supports_cut_region(&self) -> bool {
            cfg!(feature = "manifold")
        }

        fn cut_plane(
            &self,
            mesh: &Mesh,
            planes: &[CutPlane],
            _options: CutOptions,
            job: &mut dyn Job,
        ) -> Result<CutOutcome, GeometryError> {
            let total = planes.len() as u64;
            job.progress(0, Some(total));
            let regions: Vec<Option<splitter_kernel::CutRegion>> =
                planes.iter().map(to_kernel_region).collect();
            if regions.iter().any(Option::is_some) && !self.supports_cut_region() {
                return Err(GeometryError::Unsupported);
            }
            let kernel_planes: Vec<Plane> = planes
                .iter()
                .map(|p| {
                    Plane::from_point_normal(p.origin, p.normal)
                        .map_err(|e| GeometryError::Failed(format!("plane: {e}")))
                })
                .collect::<Result<_, _>>()?;
            if job.cancelled() {
                return Err(GeometryError::Cancelled);
            }
            // The kernel always caps: an uncapped part is not printable, so `cap` is
            // accepted for the protocol but has no "off" here yet.
            let tree = Splitter::new(KernelChoice::Auto)
                .split_object_regions(&to_kernel(mesh), &kernel_planes, &regions)
                .map_err(|e| GeometryError::Failed(e.to_string()))?;
            if job.cancelled() {
                return Err(GeometryError::Cancelled);
            }
            for k in tree.nodes.iter().filter_map(|node| node.cut) {
                job.separated(k);
            }
            for warning in &tree.warnings {
                eprintln!("kernel: {}", splitter_protocol::redact_paths(warning));
            }
            let leaves = tree.leaf_ids();
            if leaves.len() < 2 && tree.skipped_sections == 0 {
                return Err(GeometryError::NothingToCut);
            }
            let mut pieces = Vec::with_capacity(leaves.len());
            for &leaf in &leaves {
                let mut sides: Vec<Option<i8>> = vec![None; planes.len()];
                let mut node = leaf;
                while let Some(parent) = tree.nodes[node].parent {
                    if let (Some(cut), Some(side)) = (tree.nodes[parent].cut, tree.nodes[node].side)
                    {
                        sides[cut] = Some(if side == Side::Above { 1 } else { -1 });
                    }
                    node = parent;
                }
                let Some(piece) = tree.nodes[leaf].piece.clone() else {
                    continue;
                };
                let caps = crate::caps::regions(&piece, &tree, leaf);
                let mesh = from_kernel(piece.mesh);
                let centre = centroid(&mesh);
                let sides = sides
                    .iter()
                    .zip(planes)
                    .map(|(side, plane)| side.unwrap_or_else(|| uncut_side(plane, &mesh, centre)))
                    .collect();
                pieces.push(Piece {
                    mesh,
                    sides,
                    part_id: format!("leaf-{leaf}"),
                    caps,
                });
            }
            crate::caps::pair(&mut pieces);
            job.progress(total, Some(total));
            // Front sides first, the way the interface lists the parts.
            pieces.sort_by(|a, b| b.sides.cmp(&a.sides));
            Ok(CutOutcome {
                pieces,
                exact: true,
                capped: true,
                skipped_sections: tree.skipped_sections as u32,
            })
        }
    }

    fn centroid(mesh: &Mesh) -> [f64; 3] {
        let n = mesh.positions.len().max(1) as f64;
        let mut sum = [0.0; 3];
        for p in &mesh.positions {
            for i in 0..3 {
                sum[i] += p[i];
            }
        }
        sum.map(|v| v / n)
    }
}

/// Stand-in until the real kernel is plugged in. It does not cut triangles: it
/// sorts every whole triangle to the side its centroid lies on, so the parts have
/// ragged, open edges along the plane, and it adds no caps. That is enough to
/// drive the interface end to end (planes, progress, cancellation, part files,
/// saving to the catalog); the result says `exact: false` so nobody prints it by
/// mistake.
pub mod stub {
    use super::*;
    use std::collections::BTreeMap;

    pub struct StubBackend;

    pub const NAME: &str = "stub";

    impl Backend for StubBackend {
        fn info(&self) -> GeometryInfo {
            GeometryInfo {
                name: NAME.into(),
                version: env!("CARGO_PKG_VERSION").into(),
                operations: vec![OP_PLANE_CUT.into()],
            }
        }

        fn cut_plane(
            &self,
            mesh: &Mesh,
            planes: &[CutPlane],
            _options: CutOptions,
            job: &mut dyn Job,
        ) -> Result<CutOutcome, GeometryError> {
            let total = mesh.triangle_count() as u64;
            // Key: the side of every plane; BTreeMap keeps the part order stable.
            let mut groups: BTreeMap<Vec<i8>, Vec<usize>> = BTreeMap::new();
            for triangle in 0..mesh.triangle_count() {
                if triangle % 4096 == 0 {
                    if job.cancelled() {
                        return Err(GeometryError::Cancelled);
                    }
                    job.progress(triangle as u64, Some(total));
                }
                let [a, b, c] = mesh.corners(triangle);
                let centroid = [
                    (a[0] + b[0] + c[0]) / 3.0,
                    (a[1] + b[1] + c[1]) / 3.0,
                    (a[2] + b[2] + c[2]) / 3.0,
                ];
                let sides: Vec<i8> = planes
                    .iter()
                    .map(|p| if p.distance(centroid) >= 0.0 { 1 } else { -1 })
                    .collect();
                groups.entry(sides).or_default().push(triangle);
            }
            job.progress(total, Some(total));
            if groups.len() < 2 {
                return Err(GeometryError::NothingToCut);
            }
            // Front side first, the way the interface lists the halves.
            let mut pieces: Vec<Piece> = groups
                .into_iter()
                .map(|(sides, triangles)| Piece {
                    mesh: submesh(mesh, &triangles),
                    part_id: format!("stub-{sides:?}"),
                    caps: vec![],
                    sides,
                })
                .collect();
            pieces.sort_by(|a, b| b.sides.cmp(&a.sides));
            Ok(CutOutcome {
                pieces,
                exact: false,
                capped: false,
                skipped_sections: 0,
            })
        }
    }

    /// The triangles `selected` of `mesh` with only the vertices they use.
    pub fn submesh(mesh: &Mesh, selected: &[usize]) -> Mesh {
        let mut remap = vec![u32::MAX; mesh.positions.len()];
        let mut out = Mesh::default();
        for &triangle in selected {
            let mut corners = [0u32; 3];
            for (slot, &vertex) in corners.iter_mut().zip(&mesh.triangles[triangle]) {
                let vertex = vertex as usize;
                if remap[vertex] == u32::MAX {
                    remap[vertex] = out.positions.len() as u32;
                    out.positions.push(mesh.positions[vertex]);
                }
                *slot = remap[vertex];
            }
            out.triangles.push(corners);
            out.tri_attr
                .push(mesh.tri_attr.get(triangle).copied().unwrap_or(0));
        }
        out
    }
}
