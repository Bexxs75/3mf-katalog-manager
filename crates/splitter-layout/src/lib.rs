//! Size, position and bed layout for the model splitter ("Größe, Position, Kopien").
//!
//! * [`transform`]: move, rotate (Euler / axis-angle / quaternion), scale (factor, percent,
//!   target size in mm/cm), mirror, drop to bed, centre. Every operation returns the
//!   4x4 matrix and the transformed mesh.
//! * [`layflat`]: lay a chosen face flat on the bed, or find and rank the best resting faces.
//! * [`pack`]: fill one or more plates with copies of one or several models.
//! * [`verify`]: exact geometric check of a packing result.
//!
//! Pure library, no UI, deterministic output for identical input.
#![forbid(unsafe_code)]

pub mod geom2d;
pub mod layflat;
pub mod math;
pub mod pack;
pub mod raster;
mod support_hull;
pub mod testshapes;
pub mod transform;
pub mod verify;

pub use layflat::{
    best_rest, lay_flat_on_normal, lay_flat_on_triangle, rest_candidates, settle_flat,
    RestCandidate, RestOptions, RestWeights,
};
pub use math::{Axis, Mat4, Quat};
pub use pack::{
    pack, Bed, BedShape, Count, FootprintMode, PackItem, PackOptions, PackResult, Placement,
    Unplaced, UnplacedReason, Zone,
};
pub use transform::{Length, Pivot, Rotation, Scale, Transformed};

/// Errors of this crate.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutError {
    EmptyMesh,
    /// The bounding box has zero extent along an axis that should be scaled to a size.
    DegenerateExtent,
    InvalidScale([f64; 3]),
    DegenerateNormal,
    TriangleOutOfRange(usize),
    NoFlatFace,
    InvalidOption(&'static str),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayoutError::EmptyMesh => write!(f, "mesh is empty"),
            LayoutError::DegenerateExtent => {
                write!(f, "model has zero size along the axis to scale")
            }
            LayoutError::InvalidScale(s) => write!(f, "invalid scale factors {s:?}"),
            LayoutError::DegenerateNormal => write!(f, "face has no normal (degenerate)"),
            LayoutError::TriangleOutOfRange(t) => write!(f, "triangle {t} does not exist"),
            LayoutError::NoFlatFace => write!(f, "no flat face found"),
            LayoutError::InvalidOption(s) => write!(f, "invalid option: {s}"),
        }
    }
}

impl std::error::Error for LayoutError {}
