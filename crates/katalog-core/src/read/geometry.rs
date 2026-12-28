use super::*;
use crate::{geometry::RenderMesh, obj, stl};
use std::path::{Path, PathBuf};
/// Loaded while holding the database lock. `path` honors the trash location.
#[derive(Debug)]
pub struct GeometrySource {
    pub metadata_only_3mf: bool,
    pub path: PathBuf,
    pub file_type: db::models::FileType,
}
pub fn load_geometry_source(conn: &Connection, file_id: &str) -> ReadResult<GeometrySource> {
    let id: i64 = file_id.parse().map_err(|_| "invalid file id".to_string())?;
    let file = db::get_file(conn, id)
        .map_err(ReadError::from)?
        .ok_or_else(|| {
            ReadError::coded(ErrorCode::FileNotFound).with_code(GeometryErrorCode::NotFound)
        })?;
    Ok(GeometrySource {
        metadata_only_3mf: file.metadata_only_3mf(),
        path: PathBuf::from(file.current_path()),
        file_type: file.file_type,
    })
}

/// Reads and encodes after releasing the database lock. `None` preserves the
/// desktop behavior. With roots, both roots and the target are canonicalized;
/// component-wise containment rejects traversal and symlinks leaving a root.
/// With roots the resolved path that passed the check is the one that gets opened.
/// This is still a path admission check, not protection against a directory in the
/// path being replaced concurrently by a filesystem writer; server shares must not
/// be attacker-writable.
pub fn get_model_geometry(path: &Path, allowed_roots: Option<&[PathBuf]>) -> ReadResult<Vec<u8>> {
    get_model_geometry_with_limits(path, allowed_roots, None)
}

/// The mesh list of a 3MF, OBJ or STL file (what the preview shows), for
/// converting it. STEP is handled by the desktop adapter (OCCT).
pub fn load_render_meshes(path: &Path) -> ReadResult<Vec<RenderMesh>> {
    load_geometry_with_limit(path, MAX_PREVIEW_TRIANGLES, None)
}

/// The mesh list like [`load_render_meshes`], for the web: the file must lie below `allowed_roots`
/// (the resolved path is the one that is opened) and `web_limits` replace the desktop parser budgets.
pub fn load_render_meshes_with_limits(
    path: &Path,
    allowed_roots: Option<&[PathBuf]>,
    web_limits: Option<crate::import::files::WebImportLimits>,
) -> ReadResult<Vec<RenderMesh>> {
    let target = resolve_within_roots(path, allowed_roots)?;
    load_geometry_with_limit(&target, MAX_PREVIEW_TRIANGLES, web_limits)
}

/// `web_limits` replaces the desktop 3MF parser budgets (2/3 GiB) with the web ones.
pub fn get_model_geometry_with_limits(
    path: &Path,
    allowed_roots: Option<&[PathBuf]>,
    web_limits: Option<crate::import::files::WebImportLimits>,
) -> ReadResult<Vec<u8>> {
    let target = resolve_within_roots(path, allowed_roots)?;
    Ok(encode_render_meshes(&load_geometry_with_limit(
        &target,
        MAX_PREVIEW_TRIANGLES,
        web_limits,
    )?))
}

/// Triangles the splitter reads for its view before simplifying them; the engine itself cuts up to
/// 50 million. Binary STL reading takes about 200 bytes per triangle (about 2.0 GiB peak at 10 million).
pub const SPLITTER_SOURCE_TRIANGLES: u64 = 10_000_000;
/// Triangles the splitter's view draws at most (it draws every part as a clipped copy of the model).
pub const SPLITTER_PREVIEW_TRIANGLES: usize = 1_500_000;
/// Draws fewer triangles in the desktop fallback to keep viewer memory use down.
pub const PREVIEW_THINNED_TRIANGLES: usize = 3_000_000;

pub fn get_model_geometry_or_thinned(
    path: &Path,
    normal_cap: u64,
    source_cap: u64,
    shown: usize,
) -> ReadResult<Vec<u8>> {
    let normal = load_desktop_preview_meshes(path, normal_cap)
        .map(|meshes| encode_render_meshes(&meshes));
    match normal {
        Err(error) if error.message == ErrorCode::PreviewTooLarge.as_str() => {
            get_splitter_geometry_with_limit(path, source_cap, shown)
        }
        result => result,
    }
}

/// The geometry of a model for the splitter's view, in the format of [`get_model_geometry`]: models
/// above `budget` triangles (at most [`SPLITTER_SOURCE_TRIANGLES`]) come simplified, and the header
/// says so (`sourceTriangles`, `simplified`). The cut reads the original file, not this.
pub fn get_splitter_geometry(path: &Path, budget: usize) -> ReadResult<Vec<u8>> {
    get_splitter_geometry_with_limit(path, SPLITTER_SOURCE_TRIANGLES, budget)
}

fn get_splitter_geometry_with_limit(
    path: &Path,
    source_cap: u64,
    budget: usize,
) -> ReadResult<Vec<u8>> {
    let mut meshes = load_desktop_preview_meshes(path, source_cap)?;
    let done = crate::preview_simplify::simplify_to_budget(&mut meshes, budget);
    let is_3mf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    // The paint palette offers every slot of the project, also those no triangle uses yet.
    let filaments = if is_3mf {
        threemf::slicer_colors::project_filaments(path)
    } else {
        Vec::new()
    };
    Ok(encode_meshes(&meshes, Some(done), &filaments))
}

fn load_desktop_preview_meshes(path: &Path, cap: u64) -> ReadResult<Vec<RenderMesh>> {
    let meshes = load_geometry_with_limit(path, cap, None)?;
    // The ASCII STL size precheck bounds bytes, so also check the parsed count.
    let triangles: u64 = meshes.iter().map(|mesh| mesh.indices.len() as u64).sum();
    if triangles > cap {
        return Err(preview_too_large());
    }
    Ok(meshes)
}

/// Opens a model file for a reader in another process (the STEP worker gets the handle, never the
/// path): same root admission as the in-process readers, and only a regular file is accepted, so a
/// FIFO or device cannot hang or flood the reader.
pub fn open_geometry_file(path: &Path, allowed_roots: &[PathBuf]) -> ReadResult<std::fs::File> {
    let target = resolve_within_roots(path, Some(allowed_roots))?;
    crate::safe_file::open_regular(&target).map_err(geometry_io_error)
}

/// `None` keeps the path as it is. With roots, both roots and the target are canonicalized and the
/// resolved path that passed the containment check is returned, so a symlink swapped in
/// afterwards cannot redirect the read.
pub(super) fn resolve_within_roots(
    path: &Path,
    allowed_roots: Option<&[PathBuf]>,
) -> ReadResult<PathBuf> {
    let Some(roots) = allowed_roots else {
        return Ok(path.to_path_buf());
    };
    let canonical = path.canonicalize().map_err(geometry_io_error)?;
    let mut allowed = false;
    for root in roots {
        let root = root.canonicalize().map_err(geometry_io_error)?;
        if canonical.starts_with(root) {
            allowed = true;
        }
    }
    if !allowed {
        // The path itself is never a parameter: it would show the server's layout.
        return Err(
            ReadError::coded(ErrorCode::DlPathNotAllowed).with_code(GeometryErrorCode::Unreadable)
        );
    }
    Ok(canonical)
}

pub fn encode_render_meshes(meshes: &[RenderMesh]) -> Vec<u8> {
    encode_render_meshes_with(meshes, None)
}

/// [`encode_render_meshes`] for a view that may have been simplified: the header then also carries
/// `sourceTriangles` (as read) and `simplified`.
pub fn encode_render_meshes_with(
    meshes: &[RenderMesh],
    simplification: Option<crate::preview_simplify::Simplification>,
) -> Vec<u8> {
    encode_meshes(meshes, simplification, &[])
}

/// The encoder behind both: a non-empty `filaments` list (the project's filament slots) goes into
/// the header as `filaments`.
fn encode_meshes(
    meshes: &[RenderMesh],
    simplification: Option<crate::preview_simplify::Simplification>,
    filaments: &[crate::geometry::RenderColor],
) -> Vec<u8> {
    let mut palette: Vec<crate::geometry::RenderColor> = Vec::new();
    let mut palette_indices = std::collections::HashMap::new();
    let headers: Vec<serde_json::Value> = meshes
        .iter()
        .map(|m| {
            let local_indices: Vec<usize> = m
                .palette
                .iter()
                .map(|color| {
                    *palette_indices.entry(color).or_insert_with(|| {
                        let index = palette.len();
                        palette.push(color.clone());
                        index
                    })
                })
                .collect();
            let mut header = serde_json::json!({
                "vertexCount": m.positions.len(), "hasNormal": m.normals.is_some(),
                "indexCount": m.indices.len() * 3, "plate": m.plate,
            });
            if let Some(name) = &m.object_name {
                header["objectName"] = name.clone().into();
            }
            if let Some(id) = m.build_object {
                header["objectId"] = id.into();
            }
            if !m.groups.is_empty() {
                header["groups"] = serde_json::json!(m
                    .groups
                    .iter()
                    .map(|g| crate::geometry::RenderGroup {
                        start: g.start,
                        count: g.count,
                        color_index: g.color_index.map(|i| local_indices[i]),
                    })
                    .collect::<Vec<_>>());
            }
            header
        })
        .collect();
    let plates: std::collections::BTreeMap<_, _> = meshes
        .iter()
        .filter_map(|m| m.plate.map(|n| (n, m.plate_name.clone())))
        .collect();
    let mut header = serde_json::json!({ "meshes": headers, "palette": palette });
    // Whole-file flags: the viewer shows one note, not one per mesh.
    if meshes.iter().any(|m| m.colors_unresolved) {
        header["colorsUnresolved"] = true.into();
    }
    if meshes.iter().any(|m| m.paint_simplified) {
        header["paintSimplified"] = true.into();
    }
    if let Some(done) = simplification {
        header["sourceTriangles"] = done.source_triangles.into();
        header["simplified"] = done.simplified().into();
    }
    if !filaments.is_empty() {
        header["filaments"] = serde_json::json!(filaments);
    }
    if plates.len() >= 2 {
        header["plates"] = serde_json::json!(plates
            .into_iter()
            .map(|(number, name)| serde_json::json!({"number": number, "name": name}))
            .collect::<Vec<_>>());
    }
    let mut header_json =
        serde_json::to_vec(&header).expect("mesh header serialization cannot fail");
    while !(4 + header_json.len()).is_multiple_of(4) {
        header_json.push(b' ');
    }

    let payload: usize = meshes
        .iter()
        .map(|m| {
            m.positions.len() * 12
                + m.normals.as_ref().map_or(0, |n| n.len() * 12)
                + m.indices.len() * 12
        })
        .sum();
    let mut out = Vec::with_capacity(4 + header_json.len() + payload);
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(&header_json);

    for mesh in meshes {
        for p in &mesh.positions {
            for &c in p {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        if let Some(normals) = &mesh.normals {
            for n in normals {
                for &c in n {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
        for tri in &mesh.indices {
            for &idx in tri {
                out.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }

    out
}
pub fn geometry_io_error(e: std::io::Error) -> ReadError {
    use super::GeometryErrorCode as Code;
    // A parent folder replaced by a file (ENOTDIR) means the same as a missing file.
    let code = if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) {
        Code::NotFound
    } else {
        Code::Unreadable
    };
    // The system's own wording names paths, so a missing file becomes a plain code.
    if code == Code::NotFound {
        ReadError::coded(ErrorCode::FileNotFound).with_code(code)
    } else {
        ReadError::from(e.to_string()).with_code(code)
    }
}

fn geometry_3mf_error(e: threemf::ThreeMfError) -> ReadError {
    use super::GeometryErrorCode as Code;
    let code = match &e {
        threemf::ThreeMfError::EntryTooLarge { .. }
        | threemf::ThreeMfError::UnpackedLimit(_)
        | threemf::ThreeMfError::VertexLimit(_)
        | threemf::ThreeMfError::TriangleLimit(_)
        | threemf::ThreeMfError::ResourceLimitExceeded(_)
        | threemf::ThreeMfError::MaxDepthExceeded => Code::TooLarge,
        threemf::ThreeMfError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => Code::NotFound,
        _ => Code::Unreadable,
    };
    match code {
        Code::TooLarge => ReadError::coded(ErrorCode::PreviewTooLarge).with_code(code),
        Code::NotFound => ReadError::coded(ErrorCode::FileNotFound).with_code(code),
        _ => ReadError::from(e.to_string()).with_code(code),
    }
}

// Retains the existing safe-file budget and open-handle type check, while
// distinguishing its size failures without inspecting error text.
fn read_geometry_bytes(path: &Path, extension: &str, max_triangles: u64) -> ReadResult<Vec<u8>> {
    use std::io::Read;
    let mut file = crate::safe_file::open_regular(path).map_err(geometry_io_error)?;
    check_preview_size(
        &mut file,
        extension,
        max_triangles,
        MAX_ASCII_STL_PREVIEW_BYTES,
        MAX_OBJ_PREVIEW_BYTES,
    )?;
    let max = crate::safe_file::MAX_MODEL_FILE_BYTES;
    let too_large = || {
        ReadError::coded_with(ErrorCode::FileTooLarge, [max])
            .with_code(super::GeometryErrorCode::TooLarge)
    };
    if file.metadata().map_err(geometry_io_error)?.len() > max {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(geometry_io_error)?;
    if bytes.len() as u64 > max {
        return Err(too_large());
    }
    Ok(bytes)
}

// Same ceiling as the 3MF preview (one definition): beyond it the webview freezes or dies while
// the mesh is serialized and rendered, so the viewer shows its "too large" card.
pub const MAX_PREVIEW_TRIANGLES: u64 = threemf::model_xml::MAX_PREVIEW_TRIANGLES as u64;
// Text meshes need a cheap byte-size precheck because the whole text is held
// alongside the parsed mesh. OBJ additionally enforces the triangle budget
// while parsing; file size alone cannot bound repeated faces.
const MAX_ASCII_STL_PREVIEW_BYTES: u64 = 256 * 1024 * 1024;
const MAX_OBJ_PREVIEW_BYTES: u64 = 128 * 1024 * 1024;

fn preview_too_large() -> ReadError {
    ReadError::coded(ErrorCode::PreviewTooLarge).with_code(super::GeometryErrorCode::TooLarge)
}

/// Rejects oversized files before reading them in full. OBJ triangle counts are
/// checked separately while parsing, since repeated faces can be very compact.
fn check_preview_size(
    file: &mut std::fs::File,
    extension: &str,
    max_triangles: u64,
    max_ascii_stl_bytes: u64,
    max_obj_bytes: u64,
) -> ReadResult<()> {
    use std::io::{Read, Seek, SeekFrom};
    let len = file.metadata().map_err(geometry_io_error)?.len();
    match extension {
        "stl" => {
            let mut head = [0u8; 84];
            let mut filled = 0;
            while filled < head.len() {
                match file.read(&mut head[filled..]).map_err(geometry_io_error)? {
                    0 => break,
                    n => filled += n,
                }
            }
            file.seek(SeekFrom::Start(0)).map_err(geometry_io_error)?;
            if filled == head.len() {
                let count = u64::from(u32::from_le_bytes([head[80], head[81], head[82], head[83]]));
                if len == 84 + 50 * count {
                    if count > max_triangles {
                        return Err(preview_too_large());
                    }
                    return Ok(());
                }
            }
            if len > max_ascii_stl_bytes {
                return Err(preview_too_large());
            }
        }
        "obj" if len > max_obj_bytes => {
            return Err(preview_too_large());
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
pub fn load_geometry(path: &Path) -> ReadResult<Vec<RenderMesh>> {
    load_geometry_with_limit(path, MAX_PREVIEW_TRIANGLES, None)
}

/// `max_triangles` bounds what is read (STL header, OBJ while parsing, 3MF per file and in total).
fn load_geometry_with_limit(
    path: &Path,
    max_triangles: u64,
    web_limits: Option<crate::import::files::WebImportLimits>,
) -> ReadResult<Vec<RenderMesh>> {
    use super::GeometryErrorCode as Code;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let unreadable = |e: String| ReadError::from(e).with_code(Code::Unreadable);
    let meshes = match extension.as_str() {
        "stl" => {
            vec![
                stl::parse_stl_geometry(&read_geometry_bytes(path, &extension, max_triangles)?)
                    .map_err(|e| unreadable(e.to_string()))?,
            ]
        }
        "obj" => vec![obj::parse_obj_geometry(
            &read_geometry_bytes(path, &extension, max_triangles)?,
            max_triangles,
        )
        .map_err(|e| match e {
            obj::ObjError::TooLarge => preview_too_large(),
            _ => unreadable(e.to_string()),
        })?],
        "3mf" => match web_limits {
            Some(limits) => threemf::extract_render_meshes_from_path_web(path, limits),
            None => threemf::extract_render_meshes_from_path_capped(
                path,
                usize::try_from(max_triangles).unwrap_or(usize::MAX),
            ),
        }
        .map_err(geometry_3mf_error)?,
        _ => {
            return Err(
                ReadError::coded_with(ErrorCode::FileFormatUnsupported, [&extension])
                    .with_code(Code::Unsupported),
            )
        }
    };
    if meshes
        .iter()
        .all(|m| m.indices.is_empty() || m.positions.is_empty())
    {
        // A file without any mesh (for example a sliced package that only carries G-code)
        // is a property of the content, not a fault: it is logged as information.
        return Err(ReadError::coded(ErrorCode::GeometryEmpty).with_code(Code::Unreadable));
    }
    Ok(meshes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A parent folder replaced by a file answers "file not found", not an internal error.
    #[test]
    fn a_parent_replaced_by_a_file_is_file_not_found() {
        let dir = std::env::temp_dir().join(format!("geom-notdir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("was-a-folder"), b"x").unwrap();
        let path = dir.join("was-a-folder").join("model.3mf");
        let roots = [dir.clone()];
        let error = get_model_geometry_with_limits(&path, Some(&roots), None).unwrap_err();
        assert_eq!(error.message, "fileNotFound");
        assert!(error.expected);
        assert_eq!(error.code, Some(crate::read::GeometryErrorCode::NotFound));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HeaderEntryForTest {
        vertex_count: usize,
        has_normal: bool,
        index_count: usize,
    }
    type DecodedMesh = (Vec<[f32; 3]>, Option<Vec<[f32; 3]>>, Vec<u32>);

    fn decode_for_test(bytes: &[u8]) -> Vec<DecodedMesh> {
        let header_len = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let header_json = std::str::from_utf8(&bytes[4..4 + header_len]).unwrap();
        let header: serde_json::Value = serde_json::from_str(header_json).unwrap();
        let headers: Vec<HeaderEntryForTest> =
            serde_json::from_value(header["meshes"].clone()).unwrap();

        let mut offset = 4 + header_len;
        let mut result = Vec::new();
        for h in headers {
            let mut positions = Vec::with_capacity(h.vertex_count);
            for _ in 0..h.vertex_count {
                let x = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                let y = f32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                let z = f32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
                positions.push([x, y, z]);
                offset += 12;
            }

            let normals = if h.has_normal {
                let mut ns = Vec::with_capacity(h.vertex_count);
                for _ in 0..h.vertex_count {
                    let x = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                    let y = f32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                    let z = f32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
                    ns.push([x, y, z]);
                    offset += 12;
                }
                Some(ns)
            } else {
                None
            };

            let mut indices = Vec::with_capacity(h.index_count);
            for _ in 0..h.index_count {
                let idx = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                indices.push(idx);
                offset += 4;
            }

            result.push((positions, normals, indices));
        }
        assert_eq!(
            offset,
            bytes.len(),
            "encoder should not leave trailing bytes"
        );
        result
    }
    #[test]
    fn encode_render_meshes_roundtrips_positions_normals_and_indices() {
        let meshes = vec![
            RenderMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                indices: vec![[0, 1, 2]],
                normals: Some(vec![[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
                ..Default::default()
            },
            RenderMesh {
                positions: vec![
                    [5.0, 5.0, 5.0],
                    [6.0, 5.0, 5.0],
                    [5.0, 6.0, 5.0],
                    [5.0, 5.0, 6.0],
                ],
                indices: vec![[0, 1, 2], [0, 1, 3]],
                normals: None,
                ..Default::default()
            },
        ];

        let bytes = encode_render_meshes(&meshes);
        let decoded = decode_for_test(&bytes);

        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].0, meshes[0].positions);
        assert_eq!(decoded[0].1, meshes[0].normals);
        assert_eq!(decoded[0].2, vec![0, 1, 2]);

        assert_eq!(decoded[1].0, meshes[1].positions);
        assert_eq!(decoded[1].1, None);
        assert_eq!(decoded[1].2, vec![0, 1, 2, 0, 1, 3]);
    }
    #[test]
    fn encode_render_meshes_roundtrips_material_groups_and_global_palette() {
        use crate::geometry::{RenderColor, RenderGroup};
        let red = RenderColor {
            name: "Rötlich".into(),
            color: "#ff0000".into(),
            filament: None,
        };
        let blue = RenderColor {
            name: "Blue".into(),
            color: "#0000ff".into(),
            filament: Some(2),
        };
        let a = RenderMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![[0, 1, 2], [0, 2, 1]],
            object_name: Some("Töpfchen".into()),
            groups: vec![
                RenderGroup {
                    start: 0,
                    count: 3,
                    color_index: None,
                },
                RenderGroup {
                    start: 3,
                    count: 3,
                    color_index: Some(0),
                },
            ],
            palette: vec![red.clone()],
            ..Default::default()
        };
        let b = RenderMesh {
            palette: vec![blue.clone(), red.clone()],
            groups: vec![
                RenderGroup {
                    start: 0,
                    count: 3,
                    color_index: Some(0),
                },
                RenderGroup {
                    start: 3,
                    count: 3,
                    color_index: Some(1),
                },
            ],
            ..a.clone()
        };
        let bytes = encode_render_meshes(&[a.clone(), b.clone()]);
        let decoded = decode_for_test(&bytes);
        assert_eq!(decoded[0].0, a.positions);
        assert_eq!(decoded[1].2, vec![0, 1, 2, 0, 2, 1]);
        let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!((4 + length) % 4, 0);
        let header: serde_json::Value = serde_json::from_slice(&bytes[4..4 + length]).unwrap();
        let palette: Vec<RenderColor> = serde_json::from_value(header["palette"].clone()).unwrap();
        assert_eq!(palette, vec![red, blue]);
        let groups: Vec<RenderGroup> =
            serde_json::from_value(header["meshes"][0]["groups"].clone()).unwrap();
        assert_eq!(groups, a.groups);
        let groups: Vec<RenderGroup> =
            serde_json::from_value(header["meshes"][1]["groups"].clone()).unwrap();
        assert_eq!(groups[0].color_index, Some(1));
        assert_eq!(groups[1].color_index, Some(0));
        assert_eq!(header["meshes"][0]["objectName"], "Töpfchen");
        assert!(header["palette"][0].get("filament").is_none());
        assert_eq!(header["palette"][1]["filament"], 2);
        assert!(header.get("colorsUnresolved").is_none());
        assert!(header.get("paintSimplified").is_none());
        let flagged = RenderMesh {
            colors_unresolved: true,
            paint_simplified: true,
            ..a.clone()
        };
        let bytes = encode_render_meshes(&[a.clone(), flagged]);
        let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let header: serde_json::Value = serde_json::from_slice(&bytes[4..4 + length]).unwrap();
        assert_eq!(header["colorsUnresolved"], true);
        assert_eq!(header["paintSimplified"], true);
    }

    #[test]
    fn geometry_errors_keep_typed_codes_without_parsing_messages() {
        use crate::read::GeometryErrorCode as Code;
        for error in [
            threemf::ThreeMfError::MaxDepthExceeded,
            threemf::ThreeMfError::ResourceLimitExceeded("arbitrary text".into()),
            threemf::ThreeMfError::EntryTooLarge {
                path: "x".into(),
                size: 2,
                max: 1,
            },
        ] {
            assert_eq!(geometry_3mf_error(error).code, Some(Code::TooLarge));
        }
        assert_eq!(
            geometry_3mf_error(threemf::ThreeMfError::ComponentCycle).code,
            Some(Code::Unreadable)
        );
        assert_eq!(
            geometry_io_error(std::io::Error::from(std::io::ErrorKind::NotFound)).code,
            Some(Code::NotFound)
        );
        assert_eq!(
            geometry_io_error(std::io::Error::from(std::io::ErrorKind::PermissionDenied)).code,
            Some(Code::Unreadable)
        );
    }

    #[test]
    fn geometry_loader_distinguishes_missing_oversized_empty_and_unsupported_files() {
        use crate::read::GeometryErrorCode as Code;
        let dir = crate::unique_test_dir("viewer_error_codes");
        assert_eq!(
            load_geometry(&dir.join("missing.stl")).unwrap_err().code,
            Some(Code::NotFound)
        );
        assert_eq!(
            load_geometry(&dir.join("x.unknown")).unwrap_err().code,
            Some(Code::Unsupported)
        );
        let path = dir.join("empty.stl");
        std::fs::write(&path, b"solid empty\nendsolid empty").unwrap();
        assert_eq!(
            load_geometry(&path).unwrap_err().code,
            Some(Code::Unreadable)
        );
        let path = dir.join("too-large.obj");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(crate::safe_file::MAX_MODEL_FILE_BYTES + 1)
            .unwrap();
        assert_eq!(load_geometry(&path).unwrap_err().code, Some(Code::TooLarge));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn obj_preview_enforces_triangle_budget_without_limiting_import() {
        use crate::read::GeometryErrorCode as Code;
        let dir = crate::unique_test_dir("obj_preview_budget");
        let path = dir.join("repeated.obj");
        let vertices = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\n";
        std::fs::write(&path, format!("{vertices}{}", "f 1 2 3\n".repeat(2))).unwrap();
        assert_eq!(
            load_geometry_with_limit(&path, 3, None).unwrap()[0]
                .indices
                .len(),
            2
        );
        std::fs::write(&path, format!("{vertices}{}", "f 1 2 3\n".repeat(4))).unwrap();
        assert_eq!(
            load_geometry_with_limit(&path, 3, None).unwrap_err().code,
            Some(Code::TooLarge)
        );
        assert!(obj::parse_obj_file(&path).is_ok());
        // Once over budget, later malformed lines must not be parsed.
        std::fs::write(
            &path,
            format!("{vertices}{}v broken\n", "f 1 2 3\n".repeat(4)),
        )
        .unwrap();
        assert_eq!(
            load_geometry_with_limit(&path, 3, None).unwrap_err().code,
            Some(Code::TooLarge)
        );
        std::fs::write(&path, format!("{vertices}f 1 2 4 3\n")).unwrap();
        assert_eq!(
            load_geometry_with_limit(&path, 2, None).unwrap()[0]
                .indices
                .len(),
            2
        );
        assert_eq!(
            load_geometry_with_limit(&path, 1, None).unwrap_err().code,
            Some(Code::TooLarge)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn preview_check(path: &Path, ext: &str, tri: u64, ascii: u64, obj: u64) -> ReadResult<()> {
        let mut file = std::fs::File::open(path).unwrap();
        check_preview_size(&mut file, ext, tri, ascii, obj)
    }

    #[test]
    fn preview_size_check_uses_binary_stl_header_before_reading_the_rest() {
        use crate::read::GeometryErrorCode as Code;
        let dir = crate::unique_test_dir("preview_size_stl");
        // Only a header count that matches the file length counts as binary STL.
        let over = dir.join("over.stl");
        let mut head = vec![0u8; 80];
        head.extend_from_slice(&4u32.to_le_bytes());
        head.extend(std::iter::repeat_n(0u8, 4 * 50));
        std::fs::write(&over, &head).unwrap();
        assert_eq!(
            preview_check(&over, "stl", 3, 1 << 20, 1 << 20)
                .unwrap_err()
                .code,
            Some(Code::TooLarge)
        );
        assert!(preview_check(&over, "stl", 4, 1 << 20, 1 << 20).is_ok());

        // A count that does not match the length is treated as text and judged by bytes.
        let liar = dir.join("liar.stl");
        let mut head = vec![0u8; 80];
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&liar, &head).unwrap();
        assert!(preview_check(&liar, "stl", 3, 1 << 20, 1 << 20).is_ok());
        assert_eq!(
            preview_check(&liar, "stl", 3, 10, 1 << 20)
                .unwrap_err()
                .code,
            Some(Code::TooLarge)
        );
    }

    #[test]
    fn preview_size_check_limits_ascii_stl_and_obj_by_bytes() {
        use crate::read::GeometryErrorCode as Code;
        let dir = crate::unique_test_dir("preview_size_text");
        let stl = dir.join("a.stl");
        std::fs::write(
            &stl,
            b"solid x
endsolid x
",
        )
        .unwrap();
        assert!(preview_check(&stl, "stl", 3, 100, 5).is_ok());
        assert_eq!(
            preview_check(&stl, "stl", 3, 10, 100).unwrap_err().code,
            Some(Code::TooLarge)
        );
        let obj = dir.join("a.obj");
        std::fs::write(&obj, b"v 0 0 0\n").unwrap();
        assert!(preview_check(&obj, "obj", 3, 5, 100).is_ok());
        assert_eq!(
            preview_check(&obj, "obj", 3, 100, 5).unwrap_err().code,
            Some(Code::TooLarge)
        );
    }

    #[test]
    fn small_binary_stl_still_loads_through_the_size_check() {
        let dir = crate::unique_test_dir("preview_size_small");
        let path = dir.join("one.stl");
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        for v in [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
            for c in v {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0u8; 2]);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(load_geometry(&path).unwrap().len(), 1);
    }

    /// A binary STL of a flat `n` × `n` grid (2·n² triangles).
    fn sheet_stl(path: &Path, n: u32) {
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&(2 * n * n).to_le_bytes());
        let corner = |x: u32, y: u32| [x as f32, y as f32, 0.0];
        for y in 0..n {
            for x in 0..n {
                for tri in [
                    [corner(x, y), corner(x + 1, y), corner(x + 1, y + 1)],
                    [corner(x, y), corner(x + 1, y + 1), corner(x, y + 1)],
                ] {
                    bytes.extend_from_slice(&[0u8; 12]);
                    for v in tri {
                        for c in v {
                            bytes.extend_from_slice(&c.to_le_bytes());
                        }
                    }
                    bytes.extend_from_slice(&[0u8; 2]);
                }
            }
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn header_of(bytes: &[u8]) -> serde_json::Value {
        let len = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        serde_json::from_slice(&bytes[4..4 + len]).unwrap()
    }

    #[test]
    fn desktop_preview_keeps_normal_geometry_byte_for_byte() {
        let dir = crate::unique_test_dir("desktop_preview_normal");
        let path = dir.join("sheet.stl");
        sheet_stl(&path, 20);
        let bytes = get_model_geometry_or_thinned(&path, 1_000, 5_000, 300).unwrap();
        assert_eq!(bytes, get_model_geometry(&path, None).unwrap());
        assert!(header_of(&bytes).get("simplified").is_none());
    }

    #[test]
    fn desktop_preview_thins_geometry_above_normal_cap() {
        let dir = crate::unique_test_dir("desktop_preview_thinned");
        let path = dir.join("sheet.stl");
        sheet_stl(&path, 40);
        let bytes = get_model_geometry_or_thinned(&path, 1_000, 5_000, 300).unwrap();
        let header = header_of(&bytes);
        assert_eq!(header["simplified"], true);
        assert_eq!(header["sourceTriangles"], 3_200);
        let shown: usize = decode_for_test(&bytes).iter().map(|m| m.2.len() / 3).sum();
        assert!(shown > 0 && shown <= 300, "{shown}");
    }

    #[test]
    fn desktop_preview_rejects_geometry_above_source_cap() {
        let dir = crate::unique_test_dir("desktop_preview_too_large");
        let path = dir.join("sheet.stl");
        sheet_stl(&path, 60);
        let error = get_model_geometry_or_thinned(&path, 1_000, 5_000, 300).unwrap_err();
        assert_eq!(error, preview_too_large());
    }

    #[test]
    fn desktop_preview_preserves_other_errors() {
        let dir = crate::unique_test_dir("desktop_preview_missing");
        let path = dir.join("missing.stl");
        let error = get_model_geometry_or_thinned(&path, 1_000, 5_000, 300).unwrap_err();
        assert_eq!(error, get_model_geometry(&path, None).unwrap_err());
        assert_eq!(error.message, ErrorCode::FileNotFound.as_str());
    }

    #[test]
    fn splitter_geometry_simplifies_above_its_budget_and_says_so() {
        let dir = crate::unique_test_dir("splitter_geometry_budget");
        let path = dir.join("sheet.stl");
        sheet_stl(&path, 100);
        let bytes = get_splitter_geometry(&path, 2_000).unwrap();
        let header = header_of(&bytes);
        assert_eq!(header["sourceTriangles"], 20_000);
        assert_eq!(header["simplified"], true);
        let shown: usize = decode_for_test(&bytes).iter().map(|m| m.2.len() / 3).sum();
        assert!(shown > 0 && shown <= 2_000, "{shown}");

        let full = header_of(&get_splitter_geometry(&path, 1_000_000).unwrap());
        assert_eq!(full["sourceTriangles"], 20_000);
        assert_eq!(full["simplified"], false);
        // The catalog's own preview keeps its header without these fields.
        let catalog = header_of(&get_model_geometry(&path, None).unwrap());
        assert!(catalog.get("sourceTriangles").is_none());
    }

    #[test]
    fn splitter_geometry_reads_a_binary_stl_above_the_preview_ceiling_header() {
        // The header check alone: a count above 3 million passes the splitter's ceiling.
        let dir = crate::unique_test_dir("splitter_geometry_ceiling");
        let path = dir.join("big.stl");
        let count = MAX_PREVIEW_TRIANGLES as u32 + 1;
        let mut file = std::fs::File::create(&path).unwrap();
        use std::io::Write;
        let mut head = vec![0u8; 80];
        head.extend_from_slice(&count.to_le_bytes());
        file.write_all(&head).unwrap();
        file.set_len(84 + 50 * u64::from(count)).unwrap();
        drop(file);
        let mut file = std::fs::File::open(&path).unwrap();
        assert!(check_preview_size(&mut file, "stl", MAX_PREVIEW_TRIANGLES, 1, 1).is_err());
        // Exactly at the ceiling the header is still accepted.
        assert!(check_preview_size(&mut file, "stl", MAX_PREVIEW_TRIANGLES + 1, 1, 1).is_ok());
        assert!(check_preview_size(&mut file, "stl", SPLITTER_SOURCE_TRIANGLES, 1, 1).is_ok());
        drop(file);
        std::fs::remove_file(&path).unwrap();
    }

    /// `KATALOG_LARGE_MODEL=/path/model.3mf [KATALOG_LARGE_BUDGET=750000] cargo test -p katalog-core -- --ignored large_model`
    #[test]
    #[ignore = "needs a large model file from KATALOG_LARGE_MODEL"]
    fn large_model_loads_simplified_for_the_splitter() {
        let Ok(path) = std::env::var("KATALOG_LARGE_MODEL") else {
            return;
        };
        let path = Path::new(&path);
        let catalog = get_model_geometry(path, None).is_ok();
        let budget = std::env::var("KATALOG_LARGE_BUDGET")
            .ok()
            .and_then(|b| b.parse().ok())
            .unwrap_or(SPLITTER_PREVIEW_TRIANGLES);
        let started = std::time::Instant::now();
        let bytes = get_splitter_geometry(path, budget).unwrap();
        let header = header_of(&bytes);
        let shown: usize = decode_for_test(&bytes).iter().map(|m| m.2.len() / 3).sum();
        eprintln!(
            "{}: {} of {} triangles, {} bytes, {:?}, catalog preview reads it: {catalog}",
            path.display(),
            shown,
            header["sourceTriangles"],
            bytes.len(),
            started.elapsed()
        );
        assert!(shown <= budget);
        assert_eq!(
            header["simplified"],
            header["sourceTriangles"].as_u64() > Some(budget as u64)
        );
    }

    #[test]
    fn encode_render_meshes_handles_empty_mesh_list() {
        let bytes = encode_render_meshes(&[]);
        let decoded = decode_for_test(&bytes);
        assert!(decoded.is_empty());
    }
    #[test]
    fn creality_project_fixture_has_three_plates_and_five_meshes() {
        let bytes = include_bytes!("../../tests/fixtures/creality-3plates.3mf");
        let package =
            threemf::container::read_geometry_package(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(package.plate_assignments.objects.get("2"), Some(&1));
        for id in ["4", "6", "8"] {
            assert_eq!(package.plate_assignments.objects.get(id), Some(&2));
        }
        assert_eq!(package.plate_assignments.objects.get("10"), Some(&3));
        let meshes = threemf::extract_render_meshes(&package).unwrap();
        assert_eq!(
            meshes.iter().map(|m| m.plate).collect::<Vec<_>>(),
            vec![Some(1), Some(2), Some(2), Some(2), Some(3)]
        );
        let bytes = encode_render_meshes(&meshes);
        let header: serde_json::Value = serde_json::from_slice(
            &bytes[4..4 + u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize],
        )
        .unwrap();
        assert_eq!(header["plates"].as_array().unwrap().len(), 3);
    }
    #[test]
    fn synthetic_multiplate_package_propagates_root_ids_to_external_and_inline_meshes() {
        use std::io::{Cursor, Write};
        let mesh = "<mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh>";
        let root = format!(
            r#"<model xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"><resources>
            <object id="1" name="Same"><components><component objectid="10" p:path="/3D/Objects/part.model"/><component objectid="11" p:path="/3D/Objects/part.model"/></components></object>
            <object id="2" name="Same">{mesh}</object><object id="3" name="Same">{mesh}</object><object id="4" name="Same">{mesh}</object><object id="5">{mesh}</object>
            </resources><build><item objectid="1"/><item objectid="2"/><item objectid="3"/><item objectid="4"/><item objectid="5"/></build></model>"#
        );
        let external = format!("<model><resources><object id=\"10\">{mesh}</object><object id=\"11\">{mesh}</object></resources></model>");
        let config = r#"<config><plate><metadata key="plater_id" value="1"/><model_instance object_id="1"/><model_instance object_id="2"/></plate>
            <plate><metadata key="plater_id" value="2"/><metadata key="plater_name" value="Regalplatte"/><model_instance><metadata key="object_id" value="3"/></model_instance><model_instance object_id="4"/></plate>
            <plate><metadata key="plater_id" value="3"/></plate></config>"#;
        let generic_root = root.replace(
            r#"<components><component objectid="10" p:path="/3D/Objects/part.model"/><component objectid="11" p:path="/3D/Objects/part.model"/></components>"#, mesh)
            .replace(r#" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06""#, "");
        let empty_root = format!("{}<build/></model>", root.split("<build>").next().unwrap());
        for (settings, model, expected) in [
            (
                config,
                root.as_str(),
                vec![Some(1), Some(1), Some(1), Some(2), Some(2), None],
            ),
            (
                config,
                generic_root.as_str(),
                vec![Some(1), Some(1), Some(2), Some(2), None],
            ),
            ("<config/>", root.as_str(), vec![None; 6]),
            (config, empty_root.as_str(), vec![]),
        ] {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for (name, contents) in [
                ("3D/3dmodel.model", model),
                ("3D/Objects/part.model", external.as_str()),
                ("Metadata/model_settings.config", settings),
            ] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(contents.as_bytes()).unwrap();
            }
            let package = threemf::container::read_geometry_package(zip.finish().unwrap()).unwrap();
            let meshes = threemf::extract_render_meshes(&package).unwrap();
            assert_eq!(meshes.iter().map(|m| m.plate).collect::<Vec<_>>(), expected);
            let bytes = encode_render_meshes(&meshes);
            let header: serde_json::Value = serde_json::from_slice(
                &bytes[4..4 + u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize],
            )
            .unwrap();
            if settings == config && !meshes.is_empty() {
                assert_eq!(
                    header["plates"],
                    serde_json::json!([{"number":1,"name":null},{"number":2,"name":"Regalplatte"}])
                );
                assert_eq!(header["meshes"][meshes.len() - 2]["plate"], 2);
            } else {
                assert!(header.get("plates").is_none());
            }
        }
    }
    #[test]
    fn geometry_header_contains_only_plates_with_geometry() {
        let mesh = |number, name: Option<&str>| RenderMesh {
            positions: vec![[0., 0., 0.]],
            indices: vec![[0, 0, 0]],
            plate: number,
            plate_name: name.map(str::to_string),
            ..Default::default()
        };
        let meshes = [
            mesh(Some(1), None),
            mesh(Some(2), Some("Regalplatte")),
            mesh(None, None),
        ];
        let bytes = encode_render_meshes(&meshes);
        let header: serde_json::Value = serde_json::from_slice(
            &bytes[4..4 + u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize],
        )
        .unwrap();
        assert_eq!(
            header["plates"],
            serde_json::json!([{"number":1,"name":null},{"number":2,"name":"Regalplatte"}])
        );
        assert_eq!(header["meshes"][0]["plate"], 1);
        assert_eq!(header["meshes"][2]["plate"], serde_json::Value::Null);
        let bytes = encode_render_meshes(&meshes[..1]);
        let header: serde_json::Value = serde_json::from_slice(
            &bytes[4..4 + u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize],
        )
        .unwrap();
        assert!(header.get("plates").is_none());
    }

    #[test]
    fn splitter_geometry_lists_every_project_filament() {
        use std::io::Write;
        // Every triangle in filament 2: the render palette knows only slot 2, the header all.
        let model = r#"<?xml version="1.0"?><model unit="millimeter"><resources><object id="1" type="model"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2" paint_color="8"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
        let settings =
            r##"{"filament_colour": ["#00B1B7", "#6F5034"], "filament_type": ["PLA", "PETG"]}"##;
        let dir = crate::unique_test_dir("splitter_geometry_filaments");
        let write = |name: &str, with_settings: bool| {
            let path = dir.join(name);
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("3D/3dmodel.model", options).unwrap();
            zip.write_all(model.as_bytes()).unwrap();
            if with_settings {
                zip.start_file("Metadata/project_settings.config", options)
                    .unwrap();
                zip.write_all(settings.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let header = header_of(&get_splitter_geometry(&write("bambu.3mf", true), 1_000).unwrap());
        assert_eq!(header["palette"].as_array().unwrap().len(), 1);
        assert_eq!(
            header["filaments"],
            serde_json::json!([
                {"name": "PLA", "color": "#00b1b7", "filament": 1},
                {"name": "PETG", "color": "#6f5034", "filament": 2}
            ])
        );
        let plain = header_of(&get_splitter_geometry(&write("plain.3mf", false), 1_000).unwrap());
        assert!(plain.get("filaments").is_none());
        // The catalog's own preview keeps its header as it was.
        let catalog = header_of(&get_model_geometry(&dir.join("bambu.3mf"), None).unwrap());
        assert!(catalog.get("filaments").is_none());
    }

    #[test]
    fn web_limits_apply_to_3mf_geometry_instead_of_desktop_limits() {
        use crate::import::files::WebImportLimits;
        use crate::read::GeometryErrorCode as Code;
        use std::io::Write;
        let model = r#"<?xml version="1.0"?><model unit="millimeter"><resources><object id="1" type="model"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
        let dir = crate::unique_test_dir("web_geometry_limits");
        let path = dir.join("tiny.3mf");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(model.as_bytes()).unwrap();
        zip.finish().unwrap();
        assert!(get_model_geometry_with_limits(&path, None, None).is_ok());
        assert!(
            get_model_geometry_with_limits(&path, None, Some(WebImportLimits::default())).is_ok()
        );
        for limits in [
            WebImportLimits {
                max_vertices: 2,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_triangles: 0,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_unpacked_bytes: 10,
                ..WebImportLimits::default()
            },
        ] {
            let error = get_model_geometry_with_limits(&path, None, Some(limits)).unwrap_err();
            assert_eq!(error.code, Some(Code::TooLarge));
        }
    }

    /// A package that carries no mesh (such as a sliced file with G-code only) is a fact
    /// about the content: the viewer gets its code, the log gets no fault.
    #[test]
    fn a_package_without_any_mesh_is_an_expected_unreadable_error() {
        use crate::read::GeometryErrorCode as Code;
        use std::io::Write;
        let dir = crate::unique_test_dir("viewer_no_mesh");
        let path = dir.join("sliced.gcode.3mf");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("_rels/.rels", options).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/></Relationships>"#).unwrap();
        zip.start_file("3D/3dmodel.model", options).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources/><build/></model>"#).unwrap();
        zip.start_file("Metadata/plate_1.gcode", options).unwrap();
        zip.write_all(b"G1 X0 Y0\n").unwrap();
        zip.finish().unwrap();
        let error = load_geometry(&path).unwrap_err();
        assert_eq!(error.code, Some(Code::Unreadable));
        assert!(
            error.expected,
            "a file without geometry must not be logged as a fault"
        );
        assert_eq!(error.message, ErrorCode::GeometryEmpty.as_str());
    }
}
