//! Socket for the geometry module.
//!
//! The library that cuts, caps and separates meshes is chosen separately
//! (licence, robustness, binary size on three platforms). Whatever wins
//! implements [`Backend`] in its own module behind a cargo feature and is
//! returned by [`backend`]; the protocol layer then lists it under
//! `capabilities.geometry` and routes the geometry commands to it. Until then
//! the engine answers geometry requests with `unsupported`.

use splitter_protocol::GeometryInfo;

pub trait Backend: Send + Sync {
    /// Name, version and the operations this module offers (e.g. `plane_cut`).
    fn info(&self) -> GeometryInfo;
}

/// The plugged-in geometry module, if this build has one.
pub fn backend() -> Option<&'static dyn Backend> {
    None
}
