//! Painting and boundary smoothing for the model splitter.
//!
//! Works on [`splitter_mesh::Mesh`] with one colour number per triangle
//! (`tri_attr`, 0 = unpainted):
//!
//! * [`paint`]: fill a connected region, brush, height band, eraser;
//! * [`smooth`]: turn jagged colour boundaries into smooth curves by
//!   re-triangulating a strip around them;
//! * [`edit`]: every operation returns an [`Edit`] that takes it back;
//! * [`metrics`]: area per colour, boundary length, jaggedness, manifold check.
//!
//! Pure computation: no I/O, no dependencies besides `splitter-mesh`.

// Triangle and vertex numbers index several parallel lists at once.
#![allow(clippy::needless_range_loop)]

pub mod boundary;
pub mod edit;
mod hash;
pub mod locate;
pub mod metrics;
pub mod models;
pub mod paint;
pub mod session;
pub mod smooth;
mod split;
pub mod topo;
mod vec3;

pub use boundary::{extract_chains, Chain};
pub use edit::{Edit, EditError, History, TriRecord};
pub use locate::TriLocator;
pub use metrics::{area_by_color, boundary_stats, measure, total_area, BoundaryStats, Measures};
pub use paint::{
    brush, fill, height_band, paint_triangles, select_region, Brush, BrushEdge, BrushShape,
    SMART_ENCLOSED_MM2,
    CoarseRule, ColorRule, FillOptions, HeightBand, UNPAINTED,
};
pub use session::Session;
pub use smooth::{
    smooth_boundaries, Band, ChainReport, Selection, SmoothError, SmoothMethod, SmoothOptions,
    SmoothReport,
};
pub use topo::{Topology, NONE};
