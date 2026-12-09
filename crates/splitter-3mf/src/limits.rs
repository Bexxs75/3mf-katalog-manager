//! Resource limits applied while reading untrusted packages.

/// Limits for reading. The defaults are generous enough for very large print projects
/// and still stop decompression bombs long before memory runs out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Largest accepted archive (compressed bytes).
    pub max_archive_bytes: u64,
    /// Largest number of ZIP entries.
    pub max_entries: usize,
    /// Largest uncompressed size of one entry.
    pub max_entry_bytes: u64,
    /// Largest uncompressed size of all entries together.
    pub max_total_bytes: u64,
    /// Largest accepted ratio uncompressed/compressed for entries above `ratio_floor_bytes`.
    pub max_ratio: u64,
    /// Entries up to this uncompressed size are exempt from the ratio check.
    pub ratio_floor_bytes: u64,
    /// Longest entry name in bytes.
    pub max_name_len: usize,
    /// Deepest XML element nesting.
    pub max_xml_depth: usize,
    /// Largest number of vertices in all model parts together.
    pub max_vertices: u64,
    /// Largest number of triangles in all model parts together.
    pub max_triangles: u64,
    /// Largest number of XML nodes kept as a tree per part (everything except vertices/triangles).
    pub max_xml_nodes: usize,
    /// Deepest nesting of component references.
    pub max_component_depth: usize,
    /// Maximum expanded component visits and emitted parts per object.
    pub max_component_instances: u64,
    /// Largest number of triangles one resolved object may expand to (components can multiply geometry).
    pub max_resolved_triangles: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_archive_bytes: 2 << 30,
            max_entries: 20_000,
            max_entry_bytes: 3 << 30,
            max_total_bytes: 6 << 30,
            max_ratio: 2_000,
            ratio_floor_bytes: 64 << 20,
            max_name_len: 1_024,
            max_xml_depth: 64,
            max_vertices: 80_000_000,
            max_triangles: 80_000_000,
            max_xml_nodes: 5_000_000,
            max_component_depth: 16,
            max_component_instances: 1_000_000,
            max_resolved_triangles: 80_000_000,
        }
    }
}

impl Limits {
    /// Small limits for tests and for callers that only expect small files.
    pub fn small() -> Self {
        Self {
            max_archive_bytes: 8 << 20,
            max_entries: 256,
            max_entry_bytes: 16 << 20,
            max_total_bytes: 32 << 20,
            max_ratio: 200,
            ratio_floor_bytes: 1 << 20,
            max_name_len: 256,
            max_xml_depth: 32,
            max_vertices: 200_000,
            max_triangles: 200_000,
            max_xml_nodes: 100_000,
            max_component_depth: 8,
            max_component_instances: 10_000,
            max_resolved_triangles: 400_000,
        }
    }
}
