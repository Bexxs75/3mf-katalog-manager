//! Documented default values and minimum dimensions (all lengths in millimetres).
//!
//! The numbers are starting points for FDM printing with a 0.4 mm nozzle; the UI may expose
//! them, the library only enforces the hard `MIN_*`/`MAX_*` limits in `ConnectorSpec::validate`.

/// Default play between peg and socket, per side ("fits without wobbling").
pub const DEFAULT_CLEARANCE_MM: f64 = 0.2;
/// Largest accepted clearance in any direction; above this the joint no longer locates the parts.
pub const MAX_CLEARANCE_MM: f64 = 1.0;

/// Default connector size (cylinder diameter, cuboid width, triangle side length).
pub const DEFAULT_CONNECTOR_SIZE_MM: f64 = 5.0;
/// Smallest connector size: below about five extrusion widths a peg snaps off.
pub const MIN_CONNECTOR_SIZE_MM: f64 = 2.0;
/// Largest connector size accepted by validation.
pub const MAX_CONNECTOR_SIZE_MM: f64 = 60.0;

/// Default engagement length of the peg on one side of the cut.
pub const DEFAULT_LENGTH_MM: f64 = 5.0;
/// Shortest engagement length.
pub const MIN_LENGTH_MM: f64 = 1.5;
/// Longest engagement length accepted by validation.
pub const MAX_LENGTH_MM: f64 = 60.0;

/// Default 45 degree chamfer at the peg tip (and at the socket bottom).
pub const DEFAULT_CHAMFER_MM: f64 = 0.5;
/// The chamfer may take at most this fraction of the profile's inscribed radius.
pub const MAX_CHAMFER_FRACTION: f64 = 0.6;
/// Straight (unchamfered) length that must remain on every peg end.
pub const MIN_STRAIGHT_LENGTH_MM: f64 = 0.5;

/// Cuboid aspect ratio limits (height / width of the cross-section).
pub const MIN_ASPECT: f64 = 0.25;
pub const MAX_ASPECT: f64 = 4.0;

/// Number of sides used to approximate the cylinder cross-section (vertices on the nominal radius).
pub const DEFAULT_CYLINDER_SEGMENTS: usize = 32;
pub const MIN_CYLINDER_SEGMENTS: usize = 8;
pub const MAX_CYLINDER_SEGMENTS: usize = 128;

/// Minimum material between a socket and the outline (or a hole) of the cut face,
/// and behind the socket bottom: three perimeters of 0.4 mm.
pub const DEFAULT_MIN_WALL_MM: f64 = 1.2;
/// Minimum material between two neighbouring sockets.
pub const DEFAULT_MIN_SPACING_MM: f64 = 2.0;

/// Default cut-face area served by one connector (count = floor(area / this)).
pub const DEFAULT_AREA_PER_CONNECTOR_CM2: f64 = 4.0;
/// Default share of the cut face covered by connector cross-sections.
pub const DEFAULT_COVERAGE_PERCENT: f64 = 10.0;
/// Upper bound for automatically placed connectors on one face.
pub const MAX_CONNECTORS_PER_FACE: usize = 64;

/// Boolean tools start this far on the "wrong" side of the cut plane, so that a boolean
/// library never has to resolve a tool face that is coplanar with the cut face.
pub const TOOL_OVERSHOOT_MM: f64 = 0.05;
/// The depth keep-out volume starts this far behind the cut plane (the cut face itself is exempt).
pub const KEEPOUT_START_MM: f64 = 0.01;

/// Placement samples the face on a grid with at most this many cells along the longer side.
pub const PLACEMENT_GRID_CELLS: usize = 96;
/// Number of Lloyd relaxation rounds (stops earlier once nothing moves).
pub const LLOYD_ITERATIONS: usize = 32;

/// Overlaps thinner than this are ignored by the depth check (numerical noise).
pub const HIT_TOLERANCE_MM: f64 = 1e-9;

/// Largest tilt of a connector axis against the face normal, degrees. Steeper pegs would hang over
/// too far to print and their sockets would run out of thin parts sideways.
pub const MAX_TILT_DEG: f64 = 45.0;
