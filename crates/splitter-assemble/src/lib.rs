//! Reassembles the parts of a split (colour-separated) model into one multi-colour model.
//!
//! Three ways to get the placements, one way to build the result:
//!
//! 1. [`assemble_by_origin`] - by the `splitter:origin` metadata written by the splitter.
//! 2. [`propose_arrangement`] - by matching cut faces (for parts without metadata).
//! 3. [`ManualSession`] - "lay face A of part 1 onto face B of part 2", with undo.
//! 4. [`build`] - one mesh with a colour index per source part, as separate bodies or welded.
//!
//! See the crate README for the metadata format, the quality figure and the limits.

pub mod auto;
pub mod build;
pub mod bvh;
pub mod check;
pub mod faces;
pub mod manual;
pub mod matching;
pub mod math;
pub mod part;
pub mod refslice;
pub mod register;
pub mod topo;

pub use auto::{assemble_by_origin, OriginAssembly};
pub use build::{build, Assembled, Body, BodyMode, BuildOptions, ColorBy};
pub use check::{analyze_fit, FitReport, PairReport, Tolerance, Warning};
pub use faces::{extract_planar_faces, face_at_triangle, FaceOptions, Loop, PlanarFace};
pub use manual::{ManualError, ManualSession, MateRequest, MateResult, Snap};
pub use matching::{
    find_face_matches, propose_arrangement, Conflict, FaceMatch, FaceRef, MatchOptions, Proposal,
    Step,
};
pub use math::Transform;
pub use part::{Origin, OriginCheck, OriginError, Part, ORIGIN_KEY, ORIGIN_VERSION};
pub use register::{mate_transform, register_faces, FaceFit, RegisterOptions};
pub use splitter_mesh::Mesh;
pub use topo::Topology;
