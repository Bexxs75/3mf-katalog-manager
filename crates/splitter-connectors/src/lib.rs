//! Connectors for split models: parametric peg/socket bodies, automatic and manual placement
//! on a cut face, and application to the two parts through a narrow boolean trait.
//!
//! See the crate README for the conventions, the limits and what a boolean backend must provide.
#![forbid(unsafe_code)]

pub mod apply;
pub mod boolean;
pub mod check;
pub mod consts;
pub mod convex;
pub mod frame;
pub mod geom2;
pub mod place;
pub mod rim;
pub mod shape;
pub mod solid;
pub mod tilt;
mod v3;

pub use apply::{apply_connectors, depth_clear, Applied, ApplyError, ApplyOptions};
pub use boolean::{BooleanOps, PlanarConvexBoolean, RefBooleanError};
pub use frame::Frame;
pub use geom2::{Region2, P2};
pub use place::{
    check_manual, nearest_valid, place_auto, place_auto_with, CountRule, PlacementError,
    PlacementParams, PlacementResult,
};
pub use rim::{build_rim, offset_inward, RimError, RimSpec};
pub use shape::{
    build_solids, to_world_tilted, Clearance, ConnectorShape, ConnectorSolids, ConnectorSpec,
    PegKind, Placement, Side, SpecError,
};
