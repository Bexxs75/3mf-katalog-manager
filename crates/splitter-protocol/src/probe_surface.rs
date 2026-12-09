//! `probe_surface`: where a ray hits the surface of a model. Strictly read-only; the answer is
//! plain numbers and carries no file path and nothing from the request.
use serde::{Deserialize, Serialize};

/// Largest coordinate of a ray's origin or direction, mm.
pub const MAX_PROBE_COORDINATE_MM: f64 = 1.0e6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProbeSurfaceArgs {
    pub input: String,
    /// Limits the probe to one build object.
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
    /// Start of the ray, mm, in the model's world coordinates (after the build transforms).
    pub origin: [f64; 3],
    /// Direction of the ray (any length except zero).
    pub direction: [f64; 3],
}

/// The nearest surface point in front of the origin. A ray that misses is `hit: false` and carries
/// nothing else; that is an answer, not an error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeSurfaceResult {
    pub hit: bool,
    /// Where the ray meets the surface, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
    /// Unit normal of the face that was hit, turned to the side the ray came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
    /// Number of the connected, flat (within 1 degree) patch of the surface the point lies on.
    /// Numbers are counted from 0 in the order of the patches' first triangles, so the same
    /// model gives the same numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_group: Option<u32>,
}
