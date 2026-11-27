//! Per-triangle slicer paint of 3MF projects (Bambu Studio, OrcaSlicer,
//! PrusaSlicer): decode it into a tree, carry out the subdivision, group the
//! result into connected areas per colour, and write it back.
//!
//! Started as spike S1 (`spike/S1-bemalungsformat.md` describes the format and the findings).
//! No I/O: callers hand in the text of a `.model` part or the paint strings themselves.
//! [`FlatMesh::to_mesh`] is the bridge to the shared `splitter_mesh::Mesh`.

#![forbid(unsafe_code)]

pub mod islands;
pub mod model_text;
pub mod report;
pub mod subdivide;
pub mod tree;

pub use islands::{islands, Island, Islands};
pub use subdivide::{subdivide, triangle_area, FlatMesh, Mesh};
pub use tree::{
    decode, decode_with, encode, encode_with, DecodeError, Dialect, Node, State, StateTooHigh,
};
