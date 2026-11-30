//! Applies placed connectors to the two parts of a cut through [`BooleanOps`].

use crate::boolean::BooleanOps;
use crate::consts::{DEFAULT_MIN_WALL_MM, HIT_TOLERANCE_MM};
use crate::convex::ConvexSolid;
use crate::frame::Frame;
use crate::shape::{
    build_solids, keepout_local, to_world_tilted, ConnectorShape, ConnectorSpec, PegKind,
    Placement, Side, SpecError,
};
use splitter_mesh::Mesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ApplyOptions {
    /// Verify with the real part geometry that every socket keeps `min_wall_mm` to all other
    /// surfaces (sloped walls and thin sections behind the cut face).
    pub check_depth: bool,
    pub min_wall_mm: f64,
    /// `tri_attr` for new surface on part A (peg or socket walls); only used if A has attributes.
    pub attr_a: u32,
    /// `tri_attr` for the socket walls in part B; only used if B has attributes.
    pub attr_b: u32,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self {
            check_depth: true,
            min_wall_mm: DEFAULT_MIN_WALL_MM,
            attr_a: 0,
            attr_b: 0,
        }
    }
}

/// Result of [`apply_connectors`].
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// Part A with pegs (`Partial`) or sockets (`Body`).
    pub part_a: Mesh,
    /// Part B with sockets.
    pub part_b: Mesh,
    /// `Body` only: one loose dowel per connector, positioned in the assembled joint.
    pub dowels: Vec<Mesh>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApplyError<E> {
    Spec(SpecError),
    /// Connector `index` would break through (or come too close to) another surface of the part.
    DepthCollision {
        index: usize,
        side: Side,
    },
    Boolean(E),
}

impl<E: std::fmt::Display> std::fmt::Display for ApplyError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spec(e) => write!(f, "{e}"),
            Self::DepthCollision { index, side } => {
                write!(f, "connector {index} does not fit into the part ({side:?})")
            }
            Self::Boolean(e) => write!(f, "boolean operation failed: {e}"),
        }
    }
}

impl<E: std::error::Error> std::error::Error for ApplyError<E> {}

/// Whether the socket of `placement` keeps `wall` to every surface of `part` other than the cut
/// face itself. `side` says which part of the cut `part` is. Cost: one pass over all triangles.
pub fn depth_clear(
    part: &Mesh,
    frame: &Frame,
    spec: &ConnectorSpec,
    placement: &Placement,
    side: Side,
    wall: f64,
) -> Result<bool, SpecError> {
    let keepout = to_world_tilted(
        &keepout_local(spec, placement.rotation, wall.max(0.0), side)?,
        frame,
        placement.pos,
        spec.tilt,
    );
    let solid = ConvexSolid::from_mesh(&keepout).map_err(|_| SpecError::NonFinite)?;
    Ok(!solid.hits_mesh(part, HIT_TOLERANCE_MM))
}

fn merge(parts: &[Mesh], attr: Option<u32>) -> Mesh {
    let mut out = Mesh::default();
    for m in parts {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&m.positions);
        out.triangles.extend(
            m.triangles
                .iter()
                .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
        );
    }
    if let Some(a) = attr {
        out.tri_attr = vec![a; out.triangles.len()];
    }
    out
}

/// Adds the connectors at `placements` to the two parts of a cut.
///
/// `frame` is the cut-face frame: its normal is the outward normal of part A's cut face and
/// points into part B. `PegKind::Partial` unites the pegs with A and subtracts the sockets
/// from B; `PegKind::Body` subtracts sockets from both and returns the dowels.
/// All tools of one part are passed to the backend in a single call.
/// With `ConnectorShape::None` or no placements the parts are returned unchanged.
pub fn apply_connectors<O: BooleanOps>(
    ops: &O,
    part_a: &Mesh,
    part_b: &Mesh,
    frame: &Frame,
    spec: &ConnectorSpec,
    placements: &[Placement],
    opts: &ApplyOptions,
) -> Result<Applied, ApplyError<O::Error>> {
    if spec.shape == ConnectorShape::None || placements.is_empty() {
        return Ok(Applied {
            part_a: part_a.clone(),
            part_b: part_b.clone(),
            dowels: Vec::new(),
        });
    }
    spec.validate().map_err(ApplyError::Spec)?;
    let (mut tools_a, mut tools_b, mut dowels) = (Vec::new(), Vec::new(), Vec::new());
    for (index, placement) in placements.iter().enumerate() {
        if opts.check_depth {
            let mut sides = vec![Side::SocketPart];
            if spec.peg == PegKind::Body {
                sides.push(Side::PegPart);
            }
            for side in sides {
                let part = if side == Side::SocketPart {
                    part_b
                } else {
                    part_a
                };
                if !depth_clear(part, frame, spec, placement, side, opts.min_wall_mm)
                    .map_err(ApplyError::Spec)?
                {
                    return Err(ApplyError::DepthCollision { index, side });
                }
            }
        }
        let solids = build_solids(spec, frame, placement).map_err(ApplyError::Spec)?;
        tools_a.extend(solids.peg.or(solids.socket_a));
        tools_b.push(solids.socket_b);
        dowels.extend(solids.dowel);
    }
    let tool_a = merge(
        &tools_a,
        (!part_a.tri_attr.is_empty()).then_some(opts.attr_a),
    );
    let tool_b = merge(
        &tools_b,
        (!part_b.tri_attr.is_empty()).then_some(opts.attr_b),
    );
    let part_a = match spec.peg {
        PegKind::Partial => ops.union(part_a, &tool_a),
        PegKind::Body => ops.difference(part_a, &tool_a),
    }
    .map_err(ApplyError::Boolean)?;
    let part_b = ops
        .difference(part_b, &tool_b)
        .map_err(ApplyError::Boolean)?;
    Ok(Applied {
        part_a,
        part_b,
        dowels,
    })
}
