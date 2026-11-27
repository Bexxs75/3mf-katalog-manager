//! Colour separation ("split by colour") for the model splitter.
//!
//! Input is a triangle mesh with one colour (filament number) per triangle in `tri_attr`,
//! i.e. slicer paint after subdivision (`splitter-paint`: `subdivide(.., true)`,
//! `resolve_unpainted`, `to_mesh`). The crate offers four things:
//!
//! 1. [`find_islands`]: connected areas of one colour, with crumbs below a minimum area merged
//!    into their neighbour; [`Islands::island_at`] turns a clicked triangle into its island.
//! 2. [`split_by_color`]: one or more closed solids per colour ([`ColorPart`]). The cut faces
//!    between neighbouring parts are shared triangle for triangle, so the parts fit without a
//!    gap and add up to the original volume. Methods: patch (cap along the colour border,
//!    optionally sunk in as an inlay) and interlock (cap with a key and a matching socket).
//! 3. [`assess`]: figures and a traffic-light rating that say whether a model is worth
//!    splitting.
//! 4. [`estimate_savings`]: filament changes, filament and time before and after, as a plain
//!    calculation from stated assumptions.
//!
//! No boolean operations are used: parts are cut along the colour borders, which are edges
//! of the mesh, and closed with new faces that span those border loops. Everything is
//! deterministic.

#![forbid(unsafe_code)]
// Triangle, vertex and island numbers index several parallel arrays at once; index loops
// read better there than zipped iterators.
#![allow(clippy::needless_range_loop)]

mod cap;
mod islands;
mod loops;
mod savings;
mod split;
mod suitability;
mod verify;

pub use islands::{
    find_islands, resolve_unpainted, Island, IslandConfig, IslandId, IslandNeighbor, Islands,
};
pub use savings::{
    color_layer_profile, estimate_savings, ColorUsage, LayerProfile, PrintEstimate,
    SavingsEstimate, SavingsParams,
};
pub use split::{
    split_by_color, BoundaryLoop, CapKind, CapStyle, ColorPart, CutFace, CutMethod, Grouping,
    InterlockConfig, SplitConfig, SplitError, SplitReport, SplitResult, SplitWarning, MERGE_ROUNDS,
};
pub use suitability::{assess, Rating, Reason, Suitability, SuitabilityConfig, SuitabilityMetrics};
pub use verify::{check_partition, sample_winding, PartitionCheck, WindingCheck};

/// Marker for "none".
pub const NONE: u32 = u32::MAX;
