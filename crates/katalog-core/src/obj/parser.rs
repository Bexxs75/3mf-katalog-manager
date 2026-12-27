use super::error::ObjError;

type ObjGeometry = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// Hand-written Wavefront OBJ parser (like the STL parser, no crate).
/// `vt`/`vn`, `mtllib`/`usemtl` and `o`/`g`/`s` are ignored; normals are computed
/// later from the geometry.
///
/// Axes: OBJ is practically always Y-up, internally Z-up applies (`ModelViewer.tsx`
/// rotates EVERY geometry via `rotateX(-PI/2)`). So every vertex `(x, y, z)`
/// becomes `(x, -z, y)` here, the inverse of that rotation (no mirroring).
pub fn parse(text: &str) -> Result<ObjGeometry, ObjError> {
    parse_with_triangle_limit(text, None)
}

pub fn parse_with_triangle_limit(
    text: &str,
    max_triangles: Option<u64>,
) -> Result<ObjGeometry, ObjError> {
    parse_with_limits(text, usize::MAX, max_triangles)
}

/// The ceiling also applies without a caller limit (desktop import); a stricter one wins.
fn triangle_limit(requested: Option<u64>) -> u64 {
    const MAX_TRIANGLES: u64 = 60_000_000;
    requested.unwrap_or(MAX_TRIANGLES).min(MAX_TRIANGLES)
}

pub(super) fn parse_with_limits(
    text: &str,
    max_vertices: usize,
    max_triangles: Option<u64>,
) -> Result<ObjGeometry, ObjError> {
    let max_triangles = triangle_limit(max_triangles);
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let Some(keyword) = tokens.next() else {
            continue;
        };

        match keyword {
            "v" => {
                if vertices.len() >= max_vertices {
                    return Err(ObjError::TooLarge);
                }
                let coords: Vec<f64> = tokens
                    .take(3)
                    .map(|t| t.parse::<f64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| {
                        ObjError::Parse(format!("invalid vertex coordinates: {line:.200}"))
                    })?;
                if coords.len() != 3 {
                    return Err(ObjError::Parse(format!(
                        "invalid vertex coordinates: {line:.200}"
                    )));
                }
                // Y-up (file) -> internal Z-up (see the doc comment above).
                vertices.push([coords[0], -coords[2] + 0.0, coords[1]]);
            }
            "f" => {
                // Stream the fan so even one huge face needs no index buffer.
                let short_face =
                    || ObjError::Parse(format!("face needs at least 3 vertices: {line:.200}"));
                let first =
                    resolve_index(tokens.next().ok_or_else(short_face)?, vertices.len(), line)?;
                let mut previous =
                    resolve_index(tokens.next().ok_or_else(short_face)?, vertices.len(), line)?;
                let mut remaining = tokens.peekable();
                if remaining.peek().is_none() {
                    return Err(short_face());
                }
                for token in remaining {
                    if triangles.len() as u64 >= max_triangles {
                        return Err(ObjError::TooLarge);
                    }
                    let next = resolve_index(token, vertices.len(), line)?;
                    triangles.push([first, previous, next]);
                    previous = next;
                }
            }
            // vt/vn/o/g/s/mtllib/usemtl and anything unknown: deliberately ignored.
            _ => {}
        }
    }

    if vertices.is_empty() {
        return Err(ObjError::Parse("no vertices found".to_string()));
    }

    Ok((vertices, triangles))
}

/// A face token has the form `v`, `v/vt`, `v//vn` or `v/vt/vn` - only the first
/// (vertex) part is needed. Per the OBJ spec the index can also be
/// negative/relative (`-1` = last vertex read BEFORE this face line) - common
/// enough in real exports that a parser without it would fail on real files.
fn resolve_index(token: &str, vertex_count: usize, line: &str) -> Result<u32, ObjError> {
    let vertex_part = token.split('/').next().unwrap_or(token);
    let raw: i64 = vertex_part.parse().map_err(|_| {
        ObjError::Parse(format!("invalid face index '{token:.200}' in: {line:.200}"))
    })?;

    let resolved = if raw < 0 {
        vertex_count as i64 + raw
    } else {
        raw - 1
    };

    if resolved < 0 || resolved >= vertex_count as i64 {
        return Err(ObjError::Parse(format!(
            "face index out of range '{token:.200}' in: {line:.200}"
        )));
    }
    Ok(resolved as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIANGLE_OBJ: &str = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
f 1 2 3
";

    #[test]
    fn rotation_preserves_positive_zero() {
        let (vertices, _) = parse(TRIANGLE_OBJ).unwrap();
        assert!(vertices[0][1].is_sign_positive());
    }

    #[test]
    fn parses_a_single_triangle() {
        let (vertices, triangles) = parse(TRIANGLE_OBJ).unwrap();
        // File vertex (0,1,0) (up in Y-up) becomes (0,0,1) internally.
        assert_eq!(
            vertices,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
        );
        assert_eq!(triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn parses_faces_with_texture_and_normal_indices() {
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
vt 0.0 0.0
vn 0.0 0.0 1.0
f 1/1/1 2/1/1 3/1/1
";
        let (_, triangles) = parse(obj).unwrap();
        assert_eq!(triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn parses_faces_with_vertex_and_normal_only() {
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
vn 0.0 0.0 1.0
f 1//1 2//1 3//1
";
        let (_, triangles) = parse(obj).unwrap();
        assert_eq!(triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn normalizes_obj_y_up_to_the_apps_internal_z_up_convention() {
        // "1 up" in the file must be "1 in Z" internally, otherwise the model tips over.
        let obj = "v 0.0 1.0 0.0\nv 0.0 0.0 0.0\nv 1.0 0.0 0.0\nf 1 2 3\n";
        let (vertices, _) = parse(obj).unwrap();
        assert_eq!(vertices[0], [0.0, 0.0, 1.0]);
    }
    #[test]
    fn fan_triangulates_a_quad_face() {
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 1.0 1.0 0.0
v 0.0 1.0 0.0
f 1 2 3 4
";
        let (_, triangles) = parse(obj).unwrap();
        assert_eq!(triangles, vec![[0, 1, 2], [0, 2, 3]]);
    }

    #[test]
    fn resolves_negative_relative_face_indices() {
        // -1/-2/-3 refer to the last 3 vertices read, here equivalent to "1 2 3" with exactly 3 vertices.
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
f -3 -2 -1
";
        let (_, triangles) = parse(obj).unwrap();
        assert_eq!(triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn ignores_comments_groups_and_material_directives() {
        let obj = "\
# a comment
mtllib scene.mtl
o Cube
g default
usemtl Material
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
s off
f 1 2 3
";
        let (vertices, triangles) = parse(obj).unwrap();
        assert_eq!(vertices.len(), 3);
        assert_eq!(triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn rejects_a_face_with_fewer_than_three_vertices() {
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
f 1 2
";
        assert!(parse(obj).is_err());
    }

    #[test]
    fn rejects_an_out_of_range_face_index() {
        let obj = "\
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
f 1 2 9
";
        assert!(parse(obj).is_err());
    }

    #[test]
    fn rejects_invalid_vertex_coordinates() {
        let obj = "v x y z\nf 1 1 1\n";
        assert!(parse(obj).is_err());
    }

    #[test]
    fn rejects_a_file_with_no_vertices() {
        assert!(parse("# just a comment\n").is_err());
    }

    #[test]
    fn triangle_limit_has_a_default_and_keeps_a_stricter_one() {
        assert_eq!(triangle_limit(None), 60_000_000);
        assert_eq!(triangle_limit(Some(u64::MAX)), 60_000_000);
        assert_eq!(triangle_limit(Some(2)), 2);
    }

    #[test]
    fn bounds_obj_errors_and_face_growth() {
        for prefix in ["v ", "f ", "f 1/", "f 99/"] {
            let line = format!("{prefix}{}", "ä".repeat(500));
            let err = parse(&format!("v 0 0 0\n{line}")).unwrap_err().to_string();
            assert!(err.chars().count() < 460);
            assert!(!err.contains(&"ä".repeat(201)));
        }
        let obj = format!("{TRIANGLE_OBJ}f 1 1 1 invalid");
        assert!(matches!(
            parse_with_triangle_limit(&obj, Some(2)),
            Err(ObjError::TooLarge)
        ));
    }
}
