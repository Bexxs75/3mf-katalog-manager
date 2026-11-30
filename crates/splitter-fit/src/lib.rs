//! Fit to printer: plans planar cuts so that every part of a too-large model fits the build
//! volume of a printer, with numbered matching cut faces (`A12` <-> `B12`).
//!
//! Entry points: [`plan_fit`] (plan), [`execute_plan`] (replay a plan with any [`Slicer`]),
//! [`PrinterSpec`] (printer incl. mapping from the catalog's printer manager).
//! The actual cut is behind the [`Slicer`] trait; [`ReferenceSlicer`] is a simple exact
//! implementation for tests (closed meshes, sections without holes).
#![forbid(unsafe_code)]
// Index loops are the clearest form for the small fixed-size geometry kernels here.
#![allow(clippy::needless_range_loop)]

pub mod arrange;
pub mod fit;
pub mod geom;
pub mod mesh_ops;
pub mod planner;
pub mod printer;
pub mod profile;
pub mod section;
pub mod slicer;
pub mod testmodels;
pub mod triangulate;

pub use fit::{BedRotation, Placement};
pub use geom::Plane;
pub use planner::{
    execute_plan, plan_fit, CutFace, CutMode, CutPlan, ExecError, FaceLabel, FitOptions,
    OrientationMode, PlanError, PlanNode, PlanWarning, PlannedCut, PlannedPart, Side, Weights,
};
pub use printer::{
    BedShape, CatalogIdentity, CatalogPrinter, KeepOut, PrinterKind, PrinterSpec, SpecError,
};
pub use slicer::{CutError, ReferenceSlicer, Slicer};
