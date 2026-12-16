//! Geometry engine of the model splitter: a narrow kernel interface ([`GeomKernel`]) with a
//! Manifold implementation (feature `manifold`) and an own tolerant plane cut
//! ([`OwnPlaneKernel`]), plus the kernel-independent parts on top of it:
//!
//! * plane cut with caps ([`Splitter::split`]): two pieces, caps triangulated, every cap
//!   region numbered ([`CutFace`]) and tagged per triangle ([`FaceTag`]) so that the two
//!   matching faces ("Gegenstück") carry the same number;
//! * multiple cuts ([`Splitter::split_multi`]) giving a tree of pieces ([`CutTree`]);
//! * attributes: the per-triangle `tri_attr` (colour/filament index) is carried exactly to every
//!   sub-triangle; cap triangles get an attribute chosen by [`CapAttr`];
//! * kernel selection with fallback ([`KernelChoice`]): Manifold rejects open meshes, so holes
//!   are closed first ([`fill_holes`], minimal) and the own cut is the last resort;
//! * booleans (union/difference/intersection) through the kernel, for connectors (phase 5).
//!
//! Everything is deterministic: the same input gives bit-identical output.

#![forbid(unsafe_code)]

mod cap;
#[cfg(any(feature = "manifold", test))]
mod clearance;
pub mod holes;
pub mod kernel;
#[cfg(feature = "manifold")]
pub mod layer;
#[cfg(feature = "manifold")]
pub mod manifold_kernel;
pub mod own;
pub mod plane;
pub mod region;
pub mod split;
pub mod tree;

pub use holes::{fill_holes, HoleFillReport};
pub use kernel::{BoolOp, GeomKernel, KernelError, RawSplit, SplitDiagnostics};
#[cfg(feature = "manifold")]
pub use manifold_kernel::ManifoldKernel;
pub use own::OwnPlaneKernel;
pub use plane::{Plane, PlaneError};
pub use region::{CutRegion, RegionShape};
pub use split::{
    finish_split, CapAttr, CutFace, EngineError, KernelChoice, KernelUsed, PlaneSplit,
    SplitOptions, SplitOutcome, Splitter,
};
pub use tree::{CutNode, CutTree};

use splitter_mesh::Mesh;

/// Which side of a plane `n·x = d` a piece or cap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    /// `n·x < d` (the material of this piece lies against the normal).
    Below = 0,
    /// `n·x > d`.
    Above = 1,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Below => Side::Above,
            Side::Above => Side::Below,
        }
    }
}

/// Per-triangle face tag of a [`Piece`]: original surface, or a numbered cut face.
///
/// Encoding: `0` = original surface, `number << 1 | side` for cap faces (`number >= 1`),
/// `u32::MAX` = cap triangle created by a kernel that is not numbered yet (only inside
/// [`RawSplit`]). Both faces of one cut share the `number`; the side bit tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct FaceTag(pub u32);

impl FaceTag {
    pub const SURFACE: FaceTag = FaceTag(0);
    /// Marker for fresh cap triangles in a [`RawSplit`] before [`finish_split`] numbers them.
    pub const NEW_CAP: FaceTag = FaceTag(u32::MAX);
    /// Largest usable cut-face number.
    pub const MAX_NUMBER: u32 = (u32::MAX >> 1) - 1;

    /// Tag of the cap with `number` (>= 1) on `side`.
    pub fn cap(number: u32, side: Side) -> FaceTag {
        assert!(
            (1..=Self::MAX_NUMBER).contains(&number),
            "cut face number out of range"
        );
        FaceTag(number << 1 | side as u32)
    }

    pub fn is_surface(self) -> bool {
        self == Self::SURFACE
    }

    /// `true` for numbered caps and for [`FaceTag::NEW_CAP`].
    pub fn is_cap(self) -> bool {
        self.0 >= 2
    }

    /// Number of the cut face, `None` for surface and un-numbered caps.
    pub fn cap_number(self) -> Option<u32> {
        (self.0 >= 2 && self != Self::NEW_CAP).then_some(self.0 >> 1)
    }

    pub fn side(self) -> Option<Side> {
        self.cap_number().map(|_| {
            if self.0 & 1 == 0 {
                Side::Below
            } else {
                Side::Above
            }
        })
    }

    /// The matching face on the other piece of the same cut.
    pub fn partner(self) -> Option<FaceTag> {
        Some(FaceTag::cap(self.cap_number()?, self.side()?.other()))
    }
}

/// A mesh plus one [`FaceTag`] per triangle. `mesh.tri_attr` is always fully populated
/// (one entry per triangle) inside the engine.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Piece {
    pub mesh: Mesh,
    pub faces: Vec<FaceTag>,
}

impl Piece {
    /// Wraps a mesh; all triangles become [`FaceTag::SURFACE`], a missing `tri_attr` is filled
    /// with `0`.
    pub fn from_mesh(mut mesh: Mesh) -> Piece {
        let n = mesh.triangles.len();
        if mesh.tri_attr.len() != n {
            mesh.tri_attr.resize(n, 0);
        }
        Piece {
            mesh,
            faces: vec![FaceTag::SURFACE; n],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.mesh.triangles.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.mesh.triangles.len()
    }

    /// Indices of the triangles carrying `tag`.
    pub fn triangles_with(&self, tag: FaceTag) -> Vec<u32> {
        (0..self.faces.len() as u32)
            .filter(|&t| self.faces[t as usize] == tag)
            .collect()
    }

    /// Area of all triangles carrying `tag`.
    pub fn area_of(&self, tag: FaceTag) -> f64 {
        (0..self.faces.len())
            .filter(|&t| self.faces[t] == tag)
            .map(|t| self.mesh.triangle_area(t))
            .sum()
    }

    /// Debug check of the invariants (lengths, index range).
    pub fn is_consistent(&self) -> bool {
        self.mesh.is_valid_indexing()
            && self.faces.len() == self.mesh.triangles.len()
            && self.mesh.tri_attr.len() == self.mesh.triangles.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_tag_encoding() {
        let t = FaceTag::cap(7, Side::Above);
        assert_eq!(t.cap_number(), Some(7));
        assert_eq!(t.side(), Some(Side::Above));
        assert_eq!(t.partner(), Some(FaceTag::cap(7, Side::Below)));
        assert!(t.is_cap() && !t.is_surface());
        assert_eq!(FaceTag::SURFACE.cap_number(), None);
        assert_eq!(FaceTag::NEW_CAP.cap_number(), None);
        assert!(FaceTag::NEW_CAP.is_cap());
        let m = FaceTag::cap(FaceTag::MAX_NUMBER, Side::Above);
        assert_ne!(m, FaceTag::NEW_CAP);
    }
}
