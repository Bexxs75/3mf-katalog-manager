//! The narrow geometry-kernel interface. Everything above it (cap numbering, pairing, cut trees,
//! fallback) is kernel independent.

use crate::{Piece, Plane};

/// Boolean operation of [`GeomKernel::boolean`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoolOp {
    Union,
    /// `a - b`.
    Difference,
    Intersection,
}

#[derive(Debug, Clone, PartialEq)]
pub enum KernelError {
    /// The caller stopped the operation.
    Cancelled,
    /// A bounded operation exceeded its work or time budget.
    ResourceLimit(String),
    /// The kernel does not accept this input (e.g. Manifold and open meshes).
    Rejected(String),
    /// The kernel does not offer the operation.
    Unsupported(&'static str),
    /// The operation ran and failed.
    Failed(String),
}

impl std::fmt::Display for KernelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KernelError::Cancelled => write!(f, "kernel operation cancelled"),
            KernelError::ResourceLimit(s) => write!(f, "kernel work limit exceeded: {s}"),
            KernelError::Rejected(s) => write!(f, "input rejected by the kernel: {s}"),
            KernelError::Unsupported(s) => write!(f, "operation not supported: {s}"),
            KernelError::Failed(s) => write!(f, "kernel operation failed: {s}"),
        }
    }
}

impl std::error::Error for KernelError {}

/// What a kernel reports about a plane split besides the pieces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SplitDiagnostics {
    /// Cap triangulation conflicts (crossing or overlapping boundary edges); > 0 means the caps
    /// may leave holes.
    pub cap_conflicts: usize,
    /// Times the cap had to be built per input shell because loops of different shells crossed.
    pub shell_fallbacks: usize,
}

/// Result of [`GeomKernel::plane_split`]. Cap triangles are tagged [`crate::FaceTag::NEW_CAP`]
/// (attribute arbitrary); every other triangle carries the tag and attribute of the source
/// triangle it was cut from. A side without material is an empty piece.
#[derive(Debug, Clone, Default)]
pub struct RawSplit {
    pub below: Piece,
    pub above: Piece,
    pub diagnostics: SplitDiagnostics,
}

/// Geometry kernel. Implementations must be deterministic and must carry `tri_attr` and
/// `faces` of the input to every output triangle derived from it.
pub trait GeomKernel: Send + Sync {
    fn name(&self) -> &'static str;

    /// Splits `piece` at `plane` into the part below (`n·x < d`) and above, both closed with
    /// caps in the plane.
    fn plane_split(&self, piece: &Piece, plane: &Plane) -> Result<RawSplit, KernelError>;

    /// Boolean of two closed pieces. Output triangles keep attribute and tag of the input
    /// triangle they come from.
    fn boolean(&self, a: &Piece, b: &Piece, op: BoolOp) -> Result<Piece, KernelError>;
}
