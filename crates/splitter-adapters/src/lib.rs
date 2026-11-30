//! Checked Manifold adapters for connector booleans and unions of closed repair parts.
//! Enable `manifold` to use the backend; otherwise every operation returns `Unavailable`.

#![forbid(unsafe_code)]

use splitter_connectors::BooleanOps;
use splitter_mesh::Mesh;
use splitter_repair::UnionKernel;

/// Stateless adapter shared by connectors and repair. Inputs are never modified.
#[derive(Debug, Clone, Copy, Default)]
pub struct ManifoldAdapter;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    Unavailable,
    InvalidMesh(String),
    Kernel(String),
}

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => write!(f, "Unavailable: enable splitter-adapters/manifold"),
            Self::InvalidMesh(s) => write!(f, "invalid mesh: {s}"),
            Self::Kernel(s) => write!(f, "Manifold: {s}"),
        }
    }
}

impl std::error::Error for AdapterError {}

impl BooleanOps for ManifoldAdapter {
    type Error = AdapterError;

    fn union(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, Self::Error> {
        boolean(a, b, false)
    }

    fn difference(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, Self::Error> {
        boolean(a, b, true)
    }
}

impl UnionKernel for ManifoldAdapter {
    fn union_all(&self, parts: &[Mesh]) -> Result<Mesh, String> {
        self.try_union_all(parts).map_err(|e| e.to_string())
    }
}

impl ManifoldAdapter {
    /// [`BooleanOps::difference`] that also takes inputs with zero-area triangles. Meshes from
    /// real files often carry such slivers; Manifold drops them itself, so only the checks that
    /// matter for a solid (closed, manifold, outward, no duplicate faces) stay.
    pub fn difference_allowing_slivers(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, AdapterError> {
        boolean_with(a, b, true, true)
    }

    /// Typed equivalent of `UnionKernel::union_all`. Empty input yields an empty mesh.
    /// Components are united in input/triangle order, including multiple shells in one part.
    pub fn try_union_all(&self, parts: &[Mesh]) -> Result<Mesh, AdapterError> {
        #[cfg(not(feature = "manifold"))]
        {
            let _ = parts;
            Err(AdapterError::Unavailable)
        }
        #[cfg(feature = "manifold")]
        {
            let mut out = Mesh::default();
            for part in parts {
                validate(part)?;
                for component in splitter_mesh::split_components(part) {
                    out = self.union(&out, &component)?;
                }
            }
            Ok(out)
        }
    }
}

fn boolean(a: &Mesh, b: &Mesh, difference: bool) -> Result<Mesh, AdapterError> {
    boolean_with(a, b, difference, false)
}

#[cfg(not(feature = "manifold"))]
fn boolean_with(_: &Mesh, _: &Mesh, _: bool, _: bool) -> Result<Mesh, AdapterError> {
    Err(AdapterError::Unavailable)
}

#[cfg(feature = "manifold")]
fn validate(mesh: &Mesh) -> Result<(), AdapterError> {
    validate_with(mesh, false)
}

#[cfg(feature = "manifold")]
fn validate_with(mesh: &Mesh, allow_slivers: bool) -> Result<(), AdapterError> {
    // Check before Piece::from_mesh can normalize a malformed attribute array.
    if !mesh.is_valid_indexing() || mesh.positions.iter().flatten().any(|x| !x.is_finite()) {
        return Err(AdapterError::InvalidMesh(
            "indices, attributes or coordinates".into(),
        ));
    }
    if mesh.is_empty() {
        return Ok(());
    }
    let report = splitter_mesh::analyze(mesh);
    let solid = if allow_slivers {
        report.is_watertight()
            && report.is_manifold()
            && report.flipped_triangles == 0
            && report.duplicate_triangles == 0
            && report.non_finite_vertices == 0
            && !report.attr_length_mismatch
    } else {
        report.is_clean()
    };
    if !solid || !report.volume.is_finite() || !report.area.is_finite() {
        return Err(AdapterError::InvalidMesh(format!("{report:?}")));
    }
    Ok(())
}

#[cfg(feature = "manifold")]
fn boolean_with(
    a: &Mesh,
    b: &Mesh,
    difference: bool,
    allow_slivers: bool,
) -> Result<Mesh, AdapterError> {
    use splitter_kernel::{BoolOp, FaceTag, GeomKernel, ManifoldKernel, Piece};
    validate_with(a, allow_slivers)?;
    validate_with(b, allow_slivers)?;
    let piece = |mesh: &Mesh| -> Result<Piece, AdapterError> {
        if mesh.triangles.len() >= u32::MAX as usize {
            return Err(AdapterError::InvalidMesh("too many triangles".into()));
        }
        let mut p = Piece::from_mesh(mesh.clone());
        // Private provenance tags keep coplanar source triangles in separate Manifold runs.
        // These tags never escape as cut-face metadata; only the resulting Mesh is returned.
        p.faces = (0..mesh.triangles.len())
            .map(|t| FaceTag(t as u32))
            .collect();
        Ok(p)
    };
    // Avoid sending empty input through Manifold's mesh constructor.
    let mut out = if a.is_empty() {
        if difference {
            Mesh::default()
        } else {
            b.clone()
        }
    } else if b.is_empty() {
        a.clone()
    } else {
        let result = ManifoldKernel
            .boolean(
                &piece(a)?,
                &piece(b)?,
                if difference {
                    BoolOp::Difference
                } else {
                    BoolOp::Union
                },
            )
            .map_err(|e| AdapterError::Kernel(e.to_string()))?;
        if result.faces.contains(&FaceTag::NEW_CAP) {
            return Err(AdapterError::Kernel("unknown triangle provenance".into()));
        }
        result.mesh
    };
    validate_with(&out, allow_slivers)?;
    if a.tri_attr.is_empty() && b.tri_attr.is_empty() {
        out.tri_attr.clear();
    }
    Ok(out)
}
