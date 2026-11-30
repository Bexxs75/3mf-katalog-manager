//! Parametric connector bodies: peg, socket and loose dowel as watertight meshes.
//!
//! Local connector coordinates: the cut plane is `z = 0`, the peg part (A) occupies `z < 0`,
//! the socket part (B) occupies `z > 0`, the connector axis is `+z`.
//!
//! A tilted connector ([`ConnectorSpec::tilt`]) is sheared: every cross-section stays parallel to
//! the cut face and moves by `tilt * z` within it, so the axis runs along `n + tilt`. The local
//! profile is stretched by `1 / cos` of the tilt along the tilt direction (and the clearance grown
//! the same way), which keeps the cross-section perpendicular to the axis at the nominal size and
//! the gap at the nominal clearance. Faces, sockets and keep-out volumes stay prisms over a convex
//! profile, so the footprint on the cut face is still a convex polygon.

use crate::consts::*;
use crate::frame::Frame;
use crate::geom2::{offset_convex, round_offset_convex, P2};
use crate::v3::dot;
use splitter_mesh::Mesh;

/// Cross-section of the connector. `None` means "cut without connectors".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectorShape {
    None,
    /// Equilateral triangle, `size_mm` is the side length.
    TriangularPrism,
    /// Circle approximated by a regular polygon, `size_mm` is the diameter.
    Cylinder,
    /// Rectangle, `size_mm` wide and `size_mm * aspect` high.
    Cuboid,
}

/// How the peg is attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PegKind {
    /// "Teilzapfen": the peg is fused to part A, part B gets the socket.
    Partial,
    /// "Körperzapfen": a separate dowel of twice the length; both parts get a socket.
    Body,
}

/// Which of the two parts of a cut is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// Part A, on the `-n` side of the frame.
    PegPart,
    /// Part B, on the `+n` side of the frame.
    SocketPart,
}

/// Play between peg and socket.
///
/// The lateral clearance may depend on the direction within the cut plane: the socket wall with
/// outward normal `m = (mx, my)` (face coordinates) is moved outward by
/// `sqrt(mᵀ Q m)`, i.e. the socket is the peg profile grown by an ellipse. This models printers
/// that are less accurate along the build direction than within a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clearance {
    quu: f64,
    quv: f64,
    qvv: f64,
    axial_mm: f64,
}

impl Clearance {
    /// The same clearance in every direction.
    pub fn uniform(mm: f64) -> Self {
        Self::lateral_axial(mm, mm)
    }

    /// `lateral_mm` in every direction within the cut plane, `axial_mm` at the socket bottom.
    pub fn lateral_axial(lateral_mm: f64, axial_mm: f64) -> Self {
        Self::per_face_axis(lateral_mm, lateral_mm, axial_mm)
    }

    /// Different clearances along the face axes `u` and `v`, plus the axial clearance.
    pub fn per_face_axis(u_mm: f64, v_mm: f64, axial_mm: f64) -> Self {
        Self {
            quu: u_mm * u_mm,
            quv: 0.0,
            qvv: v_mm * v_mm,
            axial_mm,
        }
    }

    /// Clearance for a part printed with build direction `build_dir` (world coordinates):
    /// `in_layer_mm` within the layers and `across_layers_mm` along the build direction.
    /// Returns `None` if `build_dir` is zero.
    pub fn for_print_direction(
        frame: &Frame,
        build_dir: [f64; 3],
        in_layer_mm: f64,
        across_layers_mm: f64,
    ) -> Option<Self> {
        let b = crate::v3::normalize(build_dir)?;
        let (ub, vb, nb) = (dot(frame.u, b), dot(frame.v, b), dot(frame.n, b));
        let xy2 = in_layer_mm * in_layer_mm;
        let k = across_layers_mm * across_layers_mm - xy2;
        Some(Self {
            quu: xy2 + k * ub * ub,
            quv: k * ub * vb,
            qvv: xy2 + k * vb * vb,
            axial_mm: (xy2 + k * nb * nb).max(0.0).sqrt(),
        })
    }

    /// Lateral clearance of a socket wall with outward unit normal `(mx, my)` in face coordinates.
    pub fn lateral(&self, mx: f64, my: f64) -> f64 {
        (self.quu * mx * mx + 2.0 * self.quv * mx * my + self.qvv * my * my)
            .max(0.0)
            .sqrt()
    }

    /// Clearance between peg tip and socket bottom.
    pub fn axial(&self) -> f64 {
        self.axial_mm
    }

    /// Smallest and largest lateral clearance over all directions.
    pub fn lateral_range(&self) -> (f64, f64) {
        let mean = 0.5 * (self.quu + self.qvv);
        let dev = (0.25 * (self.quu - self.qvv).powi(2) + self.quv * self.quv).sqrt();
        ((mean - dev).max(0.0).sqrt(), (mean + dev).max(0.0).sqrt())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecError {
    /// The shape is `ConnectorShape::None`; there is nothing to build.
    NoShape,
    /// A parameter is NaN or infinite.
    NonFinite,
    Size {
        mm: f64,
        min: f64,
        max: f64,
    },
    Length {
        mm: f64,
        min: f64,
        max: f64,
    },
    /// The chamfer is negative, eats more than `MAX_CHAMFER_FRACTION` of the inscribed radius,
    /// or leaves less than `MIN_STRAIGHT_LENGTH_MM` of straight peg.
    Chamfer {
        mm: f64,
        max: f64,
    },
    Clearance {
        mm: f64,
        max: f64,
    },
    Aspect {
        value: f64,
        min: f64,
        max: f64,
    },
    Segments {
        value: usize,
        min: usize,
        max: usize,
    },
    /// The axis leans more than `max` degrees away from the face normal.
    Tilt {
        deg: f64,
        max: f64,
    },
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoShape => write!(f, "no connector shape selected"),
            Self::NonFinite => write!(f, "a connector parameter is not finite"),
            Self::Size { mm, min, max } => {
                write!(f, "connector size {mm} mm outside {min}..{max} mm")
            }
            Self::Length { mm, min, max } => {
                write!(f, "connector length {mm} mm outside {min}..{max} mm")
            }
            Self::Chamfer { mm, max } => write!(f, "chamfer {mm} mm outside 0..{max} mm"),
            Self::Clearance { mm, max } => write!(f, "clearance {mm} mm outside 0..{max} mm"),
            Self::Aspect { value, min, max } => {
                write!(f, "aspect ratio {value} outside {min}..{max}")
            }
            Self::Segments { value, min, max } => {
                write!(f, "{value} cylinder segments outside {min}..{max}")
            }
            Self::Tilt { deg, max } => write!(f, "connector tilt {deg} degrees above {max}"),
        }
    }
}

impl std::error::Error for SpecError {}

/// All parameters of one connector type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectorSpec {
    pub shape: ConnectorShape,
    pub peg: PegKind,
    /// Cross-section size, see [`ConnectorShape`].
    pub size_mm: f64,
    /// Cuboid only: height / width of the cross-section.
    pub aspect: f64,
    /// Engagement length on one side of the cut (a dowel is twice as long).
    pub length_mm: f64,
    /// 45 degree chamfer at the peg tip(s); the socket bottom gets the same chamfer.
    pub chamfer_mm: f64,
    pub clearance: Clearance,
    /// Cylinder only: number of sides.
    pub segments: usize,
    /// Tilt of the connector axis in face coordinates: the axis runs along `n + tilt.u * u +
    /// tilt.v * v`, i.e. `|tilt|` is the tangent of the angle to the face normal. Zero is a
    /// connector perpendicular to the face (the default). At most `tan(MAX_TILT_DEG)`.
    pub tilt: P2,
}

impl Default for ConnectorSpec {
    fn default() -> Self {
        Self {
            shape: ConnectorShape::Cylinder,
            peg: PegKind::Partial,
            size_mm: DEFAULT_CONNECTOR_SIZE_MM,
            aspect: 1.0,
            length_mm: DEFAULT_LENGTH_MM,
            chamfer_mm: DEFAULT_CHAMFER_MM,
            clearance: Clearance::uniform(DEFAULT_CLEARANCE_MM),
            segments: DEFAULT_CYLINDER_SEGMENTS,
            tilt: [0.0, 0.0],
        }
    }
}

/// A connector on a cut face: centre in face coordinates and rotation about the normal (radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub pos: P2,
    pub rotation: f64,
}

impl ConnectorSpec {
    /// Radius of the largest circle inside the nominal cross-section.
    pub fn inradius(&self) -> f64 {
        match self.shape {
            ConnectorShape::None => 0.0,
            ConnectorShape::TriangularPrism => self.size_mm / (2.0 * 3f64.sqrt()),
            ConnectorShape::Cylinder => {
                0.5 * self.size_mm * (std::f64::consts::PI / self.segments as f64).cos()
            }
            ConnectorShape::Cuboid => 0.5 * self.size_mm * self.aspect.min(1.0),
        }
    }

    /// Largest chamfer this spec could carry.
    pub fn max_chamfer(&self) -> f64 {
        (MAX_CHAMFER_FRACTION * self.inradius())
            .min(self.length_mm - MIN_STRAIGHT_LENGTH_MM)
            .max(0.0)
    }

    pub fn validate(&self) -> Result<(), SpecError> {
        if self.shape == ConnectorShape::None {
            return Err(SpecError::NoShape);
        }
        let c = &self.clearance;
        let nums = [
            self.size_mm,
            self.aspect,
            self.length_mm,
            self.chamfer_mm,
            c.quu,
            c.quv,
            c.qvv,
            c.axial_mm,
            self.tilt[0],
            self.tilt[1],
        ];
        if nums.iter().any(|x| !x.is_finite()) {
            return Err(SpecError::NonFinite);
        }
        if !(MIN_CONNECTOR_SIZE_MM..=MAX_CONNECTOR_SIZE_MM).contains(&self.size_mm) {
            return Err(SpecError::Size {
                mm: self.size_mm,
                min: MIN_CONNECTOR_SIZE_MM,
                max: MAX_CONNECTOR_SIZE_MM,
            });
        }
        if !(MIN_LENGTH_MM..=MAX_LENGTH_MM).contains(&self.length_mm) {
            return Err(SpecError::Length {
                mm: self.length_mm,
                min: MIN_LENGTH_MM,
                max: MAX_LENGTH_MM,
            });
        }
        if self.shape == ConnectorShape::Cuboid && !(MIN_ASPECT..=MAX_ASPECT).contains(&self.aspect)
        {
            return Err(SpecError::Aspect {
                value: self.aspect,
                min: MIN_ASPECT,
                max: MAX_ASPECT,
            });
        }
        if self.shape == ConnectorShape::Cylinder
            && !(MIN_CYLINDER_SEGMENTS..=MAX_CYLINDER_SEGMENTS).contains(&self.segments)
        {
            return Err(SpecError::Segments {
                value: self.segments,
                min: MIN_CYLINDER_SEGMENTS,
                max: MAX_CYLINDER_SEGMENTS,
            });
        }
        if self.chamfer_mm < 0.0 || self.chamfer_mm > self.max_chamfer() {
            return Err(SpecError::Chamfer {
                mm: self.chamfer_mm,
                max: self.max_chamfer(),
            });
        }
        let deg = self.tilt_deg();
        if deg > MAX_TILT_DEG + 1e-9 {
            return Err(SpecError::Tilt {
                deg,
                max: MAX_TILT_DEG,
            });
        }
        let (lo, hi) = c.lateral_range();
        // Negative-definite Q shows up as a clamped zero minimum together with a negative entry.
        if c.quu < 0.0 || c.qvv < 0.0 || c.quu * c.qvv - c.quv * c.quv < -1e-12 {
            return Err(SpecError::Clearance {
                mm: -lo,
                max: MAX_CLEARANCE_MM,
            });
        }
        let worst = hi.max(c.axial_mm);
        if c.axial_mm < 0.0 || worst > MAX_CLEARANCE_MM {
            return Err(SpecError::Clearance {
                mm: if c.axial_mm < 0.0 { c.axial_mm } else { worst },
                max: MAX_CLEARANCE_MM,
            });
        }
        Ok(())
    }

    /// Angle between the connector axis and the face normal, degrees.
    pub fn tilt_deg(&self) -> f64 {
        self.tilt[0].hypot(self.tilt[1]).atan().to_degrees()
    }

    /// Whether the axis leans away from the face normal.
    pub fn is_tilted(&self) -> bool {
        self.tilt != [0.0, 0.0]
    }

    /// `1 / cos` of the tilt: how much longer a cut across the tilted connector is than a cut
    /// perpendicular to its axis.
    pub fn tilt_stretch(&self) -> f64 {
        (1.0 + self.tilt[0] * self.tilt[0] + self.tilt[1] * self.tilt[1]).sqrt()
    }

    /// Stretches a profile by [`Self::tilt_stretch`] along the tilt direction.
    fn stretched(&self, profile: Vec<P2>) -> Vec<P2> {
        let len = self.tilt[0].hypot(self.tilt[1]);
        if len == 0.0 || !len.is_finite() {
            return profile;
        }
        let d = [self.tilt[0] / len, self.tilt[1] / len];
        let extra = self.tilt_stretch() - 1.0;
        profile
            .into_iter()
            .map(|p| {
                let along = p[0] * d[0] + p[1] * d[1];
                [p[0] + extra * along * d[0], p[1] + extra * along * d[1]]
            })
            .collect()
    }

    /// Nominal peg cross-section in the cut plane: convex, counter-clockwise, centred on the
    /// origin, rotated by `rotation` (and stretched for a tilted axis). Empty for
    /// `ConnectorShape::None`.
    pub fn profile(&self, rotation: f64) -> Vec<P2> {
        let flat = self.flat_profile(rotation);
        self.stretched(flat)
    }

    fn flat_profile(&self, rotation: f64) -> Vec<P2> {
        let ring = |n: usize, r: f64, start: f64| -> Vec<P2> {
            (0..n)
                .map(|i| {
                    let a = start + rotation + std::f64::consts::TAU * i as f64 / n as f64;
                    [r * a.cos(), r * a.sin()]
                })
                .collect()
        };
        match self.shape {
            ConnectorShape::None => Vec::new(),
            ConnectorShape::TriangularPrism => {
                ring(3, self.size_mm / 3f64.sqrt(), std::f64::consts::FRAC_PI_2)
            }
            ConnectorShape::Cylinder => ring(self.segments, 0.5 * self.size_mm, 0.0),
            ConnectorShape::Cuboid => {
                let (hw, hh) = (0.5 * self.size_mm, 0.5 * self.size_mm * self.aspect);
                let (s, c) = rotation.sin_cos();
                [[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]]
                    .iter()
                    .map(|p| [c * p[0] - s * p[1], s * p[0] + c * p[1]])
                    .collect()
            }
        }
    }

    /// Socket cross-section: the nominal profile grown by the lateral clearance.
    pub fn socket_profile(&self, rotation: f64) -> Result<Vec<P2>, SpecError> {
        self.validate()?;
        // A wall of a tilted socket stands at an angle to the cut plane; grown by
        // `sqrt(1 + (m . tilt)^2)` in the plane, its gap across the axis is the clearance again.
        let t = self.tilt;
        offset_convex(&self.profile(rotation), |mx, my| {
            let k = mx * t[0] + my * t[1];
            self.clearance.lateral(mx, my) * (1.0 + k * k).sqrt()
        })
        .ok_or(SpecError::Size {
            mm: self.size_mm,
            min: MIN_CONNECTOR_SIZE_MM,
            max: MAX_CONNECTOR_SIZE_MM,
        })
    }

    /// Radius around the connector centre that contains the socket cross-section for the given rotation.
    pub fn footprint_radius(&self, rotation: f64) -> Result<f64, SpecError> {
        Ok(self
            .socket_profile(rotation)?
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(0.0, f64::max))
    }

    /// Area of the nominal cross-section in mm².
    pub fn cross_section_area(&self) -> f64 {
        crate::geom2::signed_area(&self.profile(0.0))
    }

    /// Depth of a socket measured from the cut plane: engagement length plus axial clearance.
    pub fn socket_depth(&self) -> f64 {
        self.length_mm + self.clearance.axial()
    }
}

/// Watertight convex prism over `profile` (convex, counter-clockwise) from `z0` to `z1`
/// with optional 45 degree chamfers at the low and high end. `None` if a chamfer collapses the profile
/// or the straight section would vanish.
pub fn chamfered_prism(
    profile: &[P2],
    z0: f64,
    z1: f64,
    chamfer_lo: f64,
    chamfer_hi: f64,
) -> Option<Mesh> {
    let n = profile.len();
    if n < 3 || chamfer_lo < 0.0 || chamfer_hi < 0.0 || z1 - z0 - chamfer_lo - chamfer_hi <= 1e-6 {
        return None;
    }
    let inset = |c: f64| offset_convex(profile, |_, _| -c);
    let mut rings: Vec<(f64, Vec<P2>)> = Vec::with_capacity(4);
    if chamfer_lo > 0.0 {
        rings.push((z0, inset(chamfer_lo)?));
    }
    rings.push((z0 + chamfer_lo, profile.to_vec()));
    rings.push((z1 - chamfer_hi, profile.to_vec()));
    if chamfer_hi > 0.0 {
        rings.push((z1, inset(chamfer_hi)?));
    }
    let mut positions = Vec::with_capacity(rings.len() * n);
    for (z, ring) in &rings {
        positions.extend(ring.iter().map(|p| [p[0], p[1], *z]));
    }
    let n32 = n as u32;
    let mut triangles = Vec::with_capacity(2 * n * (rings.len() - 1) + 2 * (n - 2));
    for k in 0..rings.len() as u32 - 1 {
        for i in 0..n32 {
            let j = (i + 1) % n32;
            let (a, b, c, d) = (
                k * n32 + i,
                k * n32 + j,
                (k + 1) * n32 + j,
                (k + 1) * n32 + i,
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    let top = (rings.len() as u32 - 1) * n32;
    for i in 1..n32 - 1 {
        triangles.push([0, i + 1, i]);
        triangles.push([top, top + i, top + i + 1]);
    }
    Some(Mesh::new(positions, triangles))
}

fn collapse(spec: &ConnectorSpec) -> SpecError {
    SpecError::Chamfer {
        mm: spec.chamfer_mm,
        max: spec.max_chamfer(),
    }
}

/// Peg in local connector coordinates: nominal profile, `z` from `-overshoot` to `length`,
/// chamfered tip. `overshoot` is the part that reaches back into part A.
pub fn peg_local(spec: &ConnectorSpec, rotation: f64, overshoot: f64) -> Result<Mesh, SpecError> {
    spec.validate()?;
    chamfered_prism(
        &spec.profile(rotation),
        -overshoot,
        spec.length_mm,
        0.0,
        spec.chamfer_mm,
    )
    .ok_or(collapse(spec))
}

/// Socket (the volume to subtract) in local connector coordinates.
///
/// For `Side::SocketPart` it spans `z` from `-overshoot` to `socket_depth()`, for `Side::PegPart`
/// (dowel sockets) it is mirrored: `-socket_depth()` to `+overshoot`. The profile is the peg
/// profile grown by the lateral clearance; the bottom carries the peg's chamfer.
pub fn socket_local(
    spec: &ConnectorSpec,
    rotation: f64,
    overshoot: f64,
    side: Side,
) -> Result<Mesh, SpecError> {
    let profile = spec.socket_profile(rotation)?;
    let d = spec.socket_depth();
    match side {
        Side::SocketPart => chamfered_prism(&profile, -overshoot, d, 0.0, spec.chamfer_mm),
        Side::PegPart => chamfered_prism(&profile, -d, overshoot, spec.chamfer_mm, 0.0),
    }
    .ok_or(collapse(spec))
}

/// Loose dowel for `PegKind::Body` in local connector coordinates: `z` from `-length` to `+length`,
/// chamfered at both ends.
pub fn dowel_local(spec: &ConnectorSpec, rotation: f64) -> Result<Mesh, SpecError> {
    spec.validate()?;
    chamfered_prism(
        &spec.profile(rotation),
        -spec.length_mm,
        spec.length_mm,
        spec.chamfer_mm,
        spec.chamfer_mm,
    )
    .ok_or(collapse(spec))
}

/// Keep-out volume used for the depth check: the socket grown by `wall` sideways (rounded) and at the
/// bottom, starting `KEEPOUT_START_MM` behind the cut plane. No other surface of the part may
/// reach into it.
pub fn keepout_local(
    spec: &ConnectorSpec,
    rotation: f64,
    wall: f64,
    side: Side,
) -> Result<Mesh, SpecError> {
    // Sideways the wall is measured in the cut plane; across a tilted axis it is thinner by cos.
    let profile = round_offset_convex(&spec.socket_profile(rotation)?, wall * spec.tilt_stretch());
    let d = spec.socket_depth() + wall;
    match side {
        Side::SocketPart => chamfered_prism(&profile, KEEPOUT_START_MM, d, 0.0, 0.0),
        Side::PegPart => chamfered_prism(&profile, -d, -KEEPOUT_START_MM, 0.0, 0.0),
    }
    .ok_or(collapse(spec))
}

/// Moves a mesh from local connector coordinates to world coordinates: local `(x, y)` is added
/// to `pos` in the face frame, local `z` runs along the frame normal.
pub fn to_world(local: &Mesh, frame: &Frame, pos: P2) -> Mesh {
    to_world_tilted(local, frame, pos, [0.0, 0.0])
}

/// [`to_world`] for a tilted connector: the cross-section at height `z` moves by `tilt * z`
/// within the face (see [`ConnectorSpec::tilt`]).
pub fn to_world_tilted(local: &Mesh, frame: &Frame, pos: P2, tilt: P2) -> Mesh {
    Mesh {
        positions: local
            .positions
            .iter()
            .map(|p| {
                frame.to_world(
                    [
                        pos[0] + p[0] + tilt[0] * p[2],
                        pos[1] + p[1] + tilt[1] * p[2],
                    ],
                    p[2],
                )
            })
            .collect(),
        triangles: local.triangles.clone(),
        tri_attr: local.tri_attr.clone(),
    }
}

/// World-space bodies of one connector, ready for the boolean operations.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectorSolids {
    /// `Partial` only: peg to unite with part A (includes the overshoot into A).
    pub peg: Option<Mesh>,
    /// `Body` only: socket to subtract from part A.
    pub socket_a: Option<Mesh>,
    /// Socket to subtract from part B.
    pub socket_b: Mesh,
    /// `Body` only: the loose dowel, positioned in the assembled joint.
    pub dowel: Option<Mesh>,
}

pub fn build_solids(
    spec: &ConnectorSpec,
    frame: &Frame,
    placement: &Placement,
) -> Result<ConnectorSolids, SpecError> {
    let (rot, o) = (placement.rotation, TOOL_OVERSHOOT_MM);
    let w = |m: Mesh| to_world_tilted(&m, frame, placement.pos, spec.tilt);
    let socket_b = w(socket_local(spec, rot, o, Side::SocketPart)?);
    Ok(match spec.peg {
        PegKind::Partial => ConnectorSolids {
            peg: Some(w(peg_local(spec, rot, o)?)),
            socket_a: None,
            socket_b,
            dowel: None,
        },
        PegKind::Body => ConnectorSolids {
            peg: None,
            socket_a: Some(w(socket_local(spec, rot, o, Side::PegPart)?)),
            socket_b,
            dowel: Some(w(dowel_local(spec, rot)?)),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::is_watertight;

    #[test]
    fn default_spec_bodies_are_watertight() {
        for shape in [
            ConnectorShape::TriangularPrism,
            ConnectorShape::Cylinder,
            ConnectorShape::Cuboid,
        ] {
            let spec = ConnectorSpec {
                shape,
                ..Default::default()
            };
            assert!(is_watertight(&peg_local(&spec, 0.3, 0.05).unwrap()));
            assert!(is_watertight(
                &socket_local(&spec, 0.3, 0.05, Side::SocketPart).unwrap()
            ));
            assert!(is_watertight(
                &socket_local(&spec, 0.3, 0.05, Side::PegPart).unwrap()
            ));
            assert!(is_watertight(&dowel_local(&spec, 0.3).unwrap()));
            assert!(is_watertight(
                &keepout_local(&spec, 0.3, 1.2, Side::PegPart).unwrap()
            ));
        }
    }

    #[test]
    fn cuboid_volume_without_chamfer() {
        let spec = ConnectorSpec {
            shape: ConnectorShape::Cuboid,
            chamfer_mm: 0.0,
            aspect: 2.0,
            ..Default::default()
        };
        let v = peg_local(&spec, 0.0, 0.0).unwrap().signed_volume();
        assert!((v - 5.0 * 10.0 * 5.0).abs() < 1e-9);
        let s = socket_local(&spec, 0.0, 0.0, Side::SocketPart)
            .unwrap()
            .signed_volume();
        assert!((s - 5.4 * 10.4 * 5.2).abs() < 1e-9);
    }

    #[test]
    fn validation_limits() {
        let ok = ConnectorSpec::default();
        assert!(ok.validate().is_ok());
        assert_eq!(
            ConnectorSpec {
                shape: ConnectorShape::None,
                ..ok
            }
            .validate(),
            Err(SpecError::NoShape)
        );
        assert!(matches!(
            ConnectorSpec { size_mm: 1.0, ..ok }.validate(),
            Err(SpecError::Size { .. })
        ));
        assert!(matches!(
            ConnectorSpec {
                chamfer_mm: 2.4,
                ..ok
            }
            .validate(),
            Err(SpecError::Chamfer { .. })
        ));
        assert!(matches!(
            ConnectorSpec {
                clearance: Clearance::uniform(1.5),
                ..ok
            }
            .validate(),
            Err(SpecError::Clearance { .. })
        ));
        assert!(matches!(
            ConnectorSpec {
                clearance: Clearance::lateral_axial(0.2, -0.1),
                ..ok
            }
            .validate(),
            Err(SpecError::Clearance { .. })
        ));
        assert!(matches!(
            ConnectorSpec {
                length_mm: f64::NAN,
                ..ok
            }
            .validate(),
            Err(SpecError::NonFinite)
        ));
    }

    #[test]
    fn print_direction_clearance() {
        // Cut face is vertical (normal +X), parts printed upright along +Z.
        let f = Frame::from_normal([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        let c = Clearance::for_print_direction(&f, [0.0, 0.0, 1.0], 0.15, 0.3).unwrap();
        let (lo, hi) = c.lateral_range();
        assert!((lo - 0.15).abs() < 1e-12 && (hi - 0.3).abs() < 1e-12);
        assert!((c.axial() - 0.15).abs() < 1e-12);
        // The face direction that is the world Z axis gets the larger clearance.
        let z_in_face = [dot(f.u, [0.0, 0.0, 1.0]), dot(f.v, [0.0, 0.0, 1.0])];
        assert!((c.lateral(z_in_face[0], z_in_face[1]) - 0.3).abs() < 1e-12);
    }

    /// Distance of `p` from the line through `o` along the unit vector `a`.
    fn off_axis(p: [f64; 3], o: [f64; 3], a: [f64; 3]) -> f64 {
        let d = crate::v3::sub(p, o);
        let along = dot(d, a);
        crate::v3::norm(crate::v3::sub(d, crate::v3::scale(a, along)))
    }

    #[test]
    fn a_tilted_peg_keeps_its_size_and_clearance_across_the_axis() {
        let frame = Frame::from_normal([3.0, -1.0, 2.0], [0.2, -0.3, 0.93]).unwrap();
        for (shape, deg) in [
            (ConnectorShape::Cylinder, 40.0),
            (ConnectorShape::Cylinder, 45.0),
            (ConnectorShape::Cuboid, 30.0),
        ] {
            let spec = ConnectorSpec {
                shape,
                size_mm: 4.0,
                length_mm: 5.0,
                chamfer_mm: 0.0,
                clearance: Clearance::uniform(0.2),
                tilt: crate::tilt::tilt_vector(deg, 0.7),
                ..Default::default()
            };
            spec.validate().unwrap();
            assert!((spec.tilt_deg() - deg).abs() < 1e-9);
            let placement = Placement {
                pos: [1.0, 2.0],
                rotation: 0.3,
            };
            let solids = build_solids(&spec, &frame, &placement).unwrap();
            let peg = solids.peg.unwrap();
            assert!(is_watertight(&peg) && is_watertight(&solids.socket_b));
            let a = crate::tilt::axis(&frame, spec.tilt);
            assert!((dot(a, frame.n) - deg.to_radians().cos()).abs() < 1e-12);
            let o = frame.to_world(placement.pos, 0.0);
            // Across the axis the peg is as wide as asked: every cylinder edge lies at the radius.
            if shape == ConnectorShape::Cylinder {
                for &p in &peg.positions {
                    assert!(
                        (off_axis(p, o, a) - 2.0).abs() < 1e-9,
                        "{}",
                        off_axis(p, o, a)
                    );
                }
            }
            // Every side wall of the socket keeps the clearance to the peg, measured across the axis.
            let socket = crate::convex::ConvexSolid::from_mesh(&solids.socket_b).unwrap();
            let sides: Vec<_> = socket
                .planes()
                .iter()
                .filter(|(n, _)| dot(*n, a).abs() < 1e-9)
                .collect();
            assert!(sides.len() >= 4);
            for &p in &peg.positions {
                if frame.to_local(p).1 < 0.0 {
                    continue;
                }
                let gap = sides
                    .iter()
                    .map(|(n, d)| d - dot(*n, p))
                    .fold(f64::INFINITY, f64::min);
                assert!(gap > 0.2 - 1e-9, "{shape:?} {deg}: gap {gap}");
            }
        }
        let steep = ConnectorSpec {
            tilt: crate::tilt::tilt_vector(46.0, 0.0),
            ..Default::default()
        };
        assert!(matches!(steep.validate(), Err(SpecError::Tilt { .. })));
    }

    #[test]
    fn an_upright_spec_is_unchanged_by_the_tilt_support() {
        let spec = ConnectorSpec::default();
        assert!(!spec.is_tilted() && spec.tilt_stretch() == 1.0);
        let frame = Frame::xy(1.0);
        let p = Placement {
            pos: [2.0, 3.0],
            rotation: 0.4,
        };
        let solids = build_solids(&spec, &frame, &p).unwrap();
        let plain = to_world(
            &socket_local(&spec, 0.4, TOOL_OVERSHOOT_MM, Side::SocketPart).unwrap(),
            &frame,
            p.pos,
        );
        assert_eq!(solids.socket_b, plain);
    }
}
