//! Lossless 3MF reading and writing for the model splitter.
#![forbid(unsafe_code)]

pub mod bambu;
pub mod document;
pub mod error;
pub mod export;
pub mod json;
pub mod limits;
pub mod model;
pub mod opc;
pub mod origin;
pub mod package;
pub mod paint;
pub mod rename;
pub mod select;
pub mod split;
pub mod transform;
pub mod verify;
pub mod xml;

pub use document::{BuildObject, Document, ResolvedObject, ResolvedPart, SkippedPart, Structure};
pub use error::{Error, Result};
pub use limits::Limits;
pub use origin::{origin_parts, OriginPart, OriginRecord, ORIGIN_KEY};
pub use package::{Compression, Entry, Package};
pub use split::{
    apply_split, read_part_origins, write_split, PlateMode, SplitOptions, SplitPart, SplitReport,
    Thumbnails, WrittenPart,
};
pub use transform::Transform;
