//! Release invariants for every command that writes parts, with 1, 2 and 3 objects per file:
//! every input object comes out exactly once, no empty or degenerate parts, parts stay closed,
//! and reported ids identify output meshes or source objects according to the command.
//! Every test prints one `MATRIX|...` line per case (run with `--nocapture`).
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::field_reassign_with_default)]
use super::*;
use splitter_3mf::Document;
use splitter_mesh::Mesh;
use splitter_testkit::models;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn call(command: &str, args: Value) -> Result<Value, EngineError> {
    let req = Request {
        id: 2,
        cmd: command.into(),
        args,
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&req)),
        Config::default(),
        Some(2),
    );
    match messages.last().unwrap() {
        Message::Result { data, .. } => Ok(data.clone()),
        Message::Error { error, .. } => Err(error.clone()),
        _ => panic!("{messages:?}"),
    }
}

/// Centred in x and y, standing on z = 0.
fn centred(mut m: Mesh) -> Mesh {
    let (lo, hi) = m.bounding_box().unwrap();
    m.translate([-(lo[0] + hi[0]) / 2.0, -(lo[1] + hi[1]) / 2.0, -lo[2]]);
    m
}

/// Three clearly different objects; the third one is flat enough to lie below a cut at z = 10.
fn shapes() -> [Mesh; 3] {
    [
        centred(models::cuboid_grid([40.0, 30.0, 20.0], 4)),
        centred(models::cylinder(14.0, 30.0, 40)),
        centred(models::cuboid_grid([12.0, 12.0, 8.0], 4)),
    ]
}

const X: [f64; 3] = [20.0, 90.0, 150.0];
const Y: f64 = 30.0;

/// The top quarter of every object gets the second colour.
fn paint(mesh: &mut Mesh) {
    let (lo, hi) = mesh.bounding_box().unwrap();
    let limit = lo[2] + 0.7 * (hi[2] - lo[2]);
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            let c = mesh.corners(t);
            if (c[0][2] + c[1][2] + c[2][2]) / 3.0 > limit {
                2
            } else {
                1
            }
        })
        .collect();
}

struct Source {
    volume: f64,
    centre_x: f64,
}

struct Fixture {
    dir: TestDir,
    path: PathBuf,
    ids: Vec<u32>,
    sources: Vec<Source>,
}

/// `n` objects as build items with a transform; the second one is turned by 90 degrees.
fn fixture(name: &str, meshes: &[Mesh], colours: Option<fn(&mut Mesh)>) -> Fixture {
    let dir = TestDir::new(name);
    let names = ["One", "Two", "Three"];
    let mut meshes = meshes.to_vec();
    if let Some(paint) = colours {
        meshes.iter_mut().for_each(paint);
    }
    let list: Vec<_> = meshes
        .iter()
        .enumerate()
        .map(|(i, m)| (names[i], m))
        .collect();
    let mut doc = Document::from_meshes(&list).unwrap();
    let model_path = doc.root_model_path().to_owned();
    let mut xml = String::from_utf8(doc.package.get(&model_path).unwrap().to_vec()).unwrap();
    for i in 0..meshes.len() {
        let turn = if i == 1 {
            "0 1 0 -1 0 0 0 0 1"
        } else {
            "1 0 0 0 1 0 0 0 1"
        };
        let item = format!("<item objectid=\"{}\"", i + 1);
        assert!(xml.contains(&item), "{xml}");
        xml = xml.replace(
            &item,
            &format!("{item} transform=\"{turn} {} {Y} 0\"", X[i]),
        );
    }
    doc.package.set(&model_path, xml.into_bytes());
    let path = dir.0.join("input.3mf");
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    if let Some(paint) = colours {
        // Painting goes through the engine's writer (from_meshes writes core attributes only).
        let input = read(&path);
        let parts: Vec<_> = input
            .objects
            .iter()
            .map(|o| {
                let painted = crate::project::from_shared({
                    let mut m = input.mesh(o).unwrap();
                    paint(&mut m);
                    m
                });
                crate::project::split_part(&input.doc, o, &painted).unwrap()
            })
            .collect();
        let (doc, _) = splitter_3mf::split::apply_split(
            input.doc.clone(),
            &parts,
            &splitter_3mf::SplitOptions {
                drop_to_bed: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        std::fs::write(&path, doc.write().unwrap()).unwrap();
    }
    let input = read(&path);
    let ids = input.objects.iter().map(|o| o.object_id).collect();
    let sources = input
        .objects
        .iter()
        .map(|o| {
            let m = input.mesh(o).unwrap();
            let (lo, hi) = m.bounding_box().unwrap();
            Source {
                volume: m.signed_volume(),
                centre_x: (lo[0] + hi[0]) / 2.0,
            }
        })
        .collect();
    Fixture {
        dir,
        path,
        ids,
        sources,
    }
}

fn read(path: &Path) -> crate::ops_mesh::Input {
    crate::ops_mesh::Input::read(
        path.to_str().unwrap(),
        DEFAULT_MAX_FILE_BYTES,
        &AtomicBool::new(false),
    )
    .unwrap()
}

struct Out {
    file: String,
    id: u32,
    volume: f64,
    triangles: usize,
    closed: bool,
    defects: String,
    centre: [f64; 3],
}

/// Every build object of every written file, measured from the file itself.
fn outputs(dir: &Path) -> Vec<Out> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut all = Vec::new();
    for name in names {
        let input = read(&dir.join(&name));
        for o in &input.objects {
            let m = input.mesh(o).unwrap();
            let (lo, hi) = m.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
            let welded = splitter_mesh::weld_vertices(&m, 0.0);
            all.push(Out {
                file: name.clone(),
                id: o.object_id,
                volume: m.signed_volume(),
                triangles: m.triangles.len(),
                closed: {
                    let t = splitter_mesh::Topology::build(&welded);
                    t.boundary_edges().is_empty()
                        && t.non_manifold_edges().is_empty()
                        && oriented(&welded)
                },
                defects: {
                    let a = splitter_mesh::analyze(&welded);
                    format!(
                        "watertight={} manifold={} oriented={} flipped={} duplicate={} degenerate={} singular={} clean={}",
                        a.is_watertight(),
                        a.is_manifold(),
                        oriented(&welded),
                        a.flipped_triangles,
                        a.duplicate_triangles,
                        a.degenerate_triangles,
                        a.singular_vertices,
                        a.is_clean(),
                    )
                },
                centre: std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0),
            });
        }
    }
    all
}

/// Every directed edge is matched by the same number of opposite ones.
fn oriented(m: &Mesh) -> bool {
    let mut edges = BTreeMap::<(u32, u32), i64>::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            *edges.entry((u.min(v), u.max(v))).or_default() += if u < v { 1 } else { -1 };
        }
    }
    edges.values().all(|&n| n == 0)
}

fn degenerate(o: &Out) -> bool {
    o.triangles < 4 || !o.volume.is_finite() || o.volume <= 0.0
}

/// No empty part, everything closed. Returns the complaints.
fn sound(out: &[Out]) -> Vec<String> {
    let mut bad = Vec::new();
    if out.is_empty() {
        bad.push("no output".into());
    }
    for o in out {
        if !o.defects.is_empty() && !o.defects.ends_with("clean=true") {
            println!("ANALYZE|{}#{}|{}|{}", o.file, o.id, o.closed, o.defects);
        }
        if degenerate(o) {
            bad.push(format!(
                "degenerate {}#{}: {} tris, {:.2e} mm3",
                o.file, o.id, o.triangles, o.volume
            ));
        }
        if !o.closed {
            bad.push(format!("open {}#{} ({})", o.file, o.id, o.defects));
        }
    }
    bad
}

/// Volume of every source object is found exactly once; `group` names the source of an output.
fn conserved(
    sources: &[Source],
    out: &[Out],
    group: impl Fn(usize, &Out) -> usize,
    tolerance: f64,
) -> Vec<String> {
    let mut sums = vec![0.0; sources.len()];
    for (i, o) in out.iter().enumerate() {
        let k = group(i, o);
        if k >= sources.len() {
            return vec![format!("extra object {}#{}", o.file, o.id)];
        }
        sums[k] += o.volume;
    }
    sources
        .iter()
        .zip(sums)
        .enumerate()
        .filter(|(_, (s, v))| (s.volume - v).abs() > tolerance * s.volume)
        .map(|(k, (s, v))| format!("object {}: source {:.3}, out {:.3} mm3", k + 1, s.volume, v))
        .collect()
}

fn nearest(sources: &[Source]) -> impl Fn(usize, &Out) -> usize + '_ {
    |_, o| {
        (0..sources.len())
            .min_by(|&a, &b| {
                (sources[a].centre_x - o.centre[0])
                    .abs()
                    .total_cmp(&(sources[b].centre_x - o.centre[0]).abs())
            })
            .unwrap()
    }
}

/// The reported id resolves in the reported file, to the reported volume.
fn ids_resolve(parts: &[Value], out: &[Out]) -> Vec<String> {
    let mut bad = Vec::new();
    for p in parts {
        let file = p["file"].as_str().unwrap();
        let in_file: Vec<_> = out.iter().filter(|o| o.file == file).collect();
        let hit = match p["objectId"].as_u64() {
            Some(id) => in_file.iter().find(|o| o.id as u64 == id),
            None if in_file.len() == 1 => in_file.first(),
            None => None,
        };
        match (hit, p["volumeMm3"].as_f64()) {
            (None, _) => bad.push(format!(
                "id {} not in {file} (has {:?})",
                p["objectId"],
                in_file.iter().map(|o| o.id).collect::<Vec<_>>()
            )),
            (Some(o), Some(v)) if (o.volume - v).abs() > 1e-3 + 1e-6 * v.abs() => {
                bad.push(format!(
                    "id {} in {file} is another mesh: {:.3} != {v:.3}",
                    p["objectId"], o.volume
                ))
            }
            _ => {}
        }
    }
    bad
}

#[derive(Default)]
struct Matrix(Vec<String>);

impl Matrix {
    fn row(&mut self, case: &str, check: &str, bad: Vec<String>) {
        let n = bad.len();
        let detail: Vec<_> = bad.into_iter().take(4).collect();
        let status = if n == 0 { "PASS" } else { "FAIL" };
        println!("MATRIX|{case}|{check}|{status}|{}", detail.join("; "));
        if n > 0 {
            self.0
                .push(format!("{case} {check}: {}", detail.join("; ")));
        }
    }
    fn finish(self) {
        assert!(self.0.is_empty(), "{:#?}", self.0);
    }
}

fn parts(v: &Value) -> Vec<Value> {
    v["parts"].as_array().cloned().unwrap_or_default()
}

fn out_dir(f: &Fixture, name: &str) -> PathBuf {
    let d = f.dir.0.join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn matrix_checker_flags_duplicates_losses_and_degenerate_parts() {
    let f = fixture("mx-self", &shapes()[..2], None);
    let mut out = Vec::new();
    for (i, s) in f.sources.iter().enumerate() {
        out.push(Out {
            file: "a".into(),
            id: i as u32,
            volume: s.volume,
            triangles: 100,
            closed: true,
            defects: String::new(),
            centre: [s.centre_x, 0.0, 0.0],
        });
    }
    assert!(sound(&out).is_empty());
    assert!(conserved(&f.sources, &out, nearest(&f.sources), 1e-6).is_empty());
    assert!(!conserved(&f.sources, &out[..1], nearest(&f.sources), 1e-6).is_empty());
    out.push(Out {
        file: "b".into(),
        id: 9,
        volume: f.sources[0].volume,
        triangles: 100,
        closed: true,
        defects: String::new(),
        centre: [f.sources[0].centre_x, 0.0, 0.0],
    });
    assert!(!conserved(&f.sources, &out, nearest(&f.sources), 1e-6).is_empty());
    out[2].triangles = 2;
    out[2].volume = 4e-11;
    assert!(!sound(&out).is_empty());
}

fn plane(o: [f64; 3], n: [f64; 3]) -> Value {
    json!({"origin": o, "normal": n})
}

fn cut_case(m: &mut Matrix, f: &Fixture, label: &str, planes: Value, format: &str) {
    let out = out_dir(
        f,
        &format!("cut-{format}-{}", label.replace([' ', '/', '+'], "-")),
    );
    let result = call(
        "cut_plane",
        json!({"input": f.path, "outputDir": out, "planes": planes, "outputFormat": format}),
    );
    let case = format!("cut_plane {label} {format}|{}", f.ids.len());
    let result = match result {
        Ok(r) => r,
        Err(e) => return m.row(&case, "run", vec![format!("{e:?}")]),
    };
    let written = outputs(&out);
    m.row(&case, "sound", sound(&written));
    let mut bad = conserved(&f.sources, &written, nearest(&f.sources), 1e-5);
    if written.len() != parts(&result).len() {
        bad.push(format!(
            "{} objects in files, {} parts reported",
            written.len(),
            parts(&result).len()
        ));
    }
    m.row(&case, "once", bad);
    let flagged = parts(&result)
        .iter()
        .filter(|p| p["watertight"] != true)
        .map(|p| format!("engine says open: {}#{}", p["file"], p["objectId"]))
        .collect();
    m.row(&case, "watertight flag", flagged);
    if format == "3mf" {
        m.row(&case, "objectId", ids_resolve(&parts(&result), &written));
    }
}

#[test]
fn matrix_cut_plane() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let f = fixture(&format!("mx-cut-{n}"), &shapes()[..n], None);
        let z5 = plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]);
        let z10 = plane([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
        let x = plane([23.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let y = plane([0.0, 33.0, 0.0], [0.0, 1.0, 0.0]);
        let tilted = plane([20.0, 30.0, 9.0], [0.3, 0.2, 1.0]);
        for format in ["3mf", "stl"] {
            cut_case(&mut m, &f, "one plane z5", json!([z5]), format);
            cut_case(&mut m, &f, "one plane z10", json!([z10]), format);
            cut_case(&mut m, &f, "tilted plane", json!([tilted]), format);
            cut_case(&mut m, &f, "three planes", json!([z10, x, y]), format);
        }
    }
    m.finish();
}

/// A rectangle around the point `at` of a horizontal plane. For +Z: u = +Y, v = -X.
#[cfg(feature = "manifold")]
fn rect(at: [f64; 3], wx: f64, wy: f64, deg: f64) -> Value {
    json!({"origin": at, "normal": [0, 0, 1],
        "region": {"shape": "rect", "width": wy, "height": wx, "rotationDeg": deg}})
}

/// Two f32-rounded cylinders (curved sides that the rectangles clip), plus more objects.
#[cfg(feature = "manifold")]
fn pins(n: usize) -> Vec<Mesh> {
    let mut a = models::cylinder(6.0, 14.0, 24);
    let mut b = models::cylinder(5.0, 20.0, 16);
    for p in a.positions.iter_mut().chain(&mut b.positions) {
        *p = p.map(|x| x as f32 as f64);
    }
    let c = models::cuboid_grid([12.0, 12.0, 8.0], 2);
    [centred(a), centred(b), centred(c)][..n].to_vec()
}

#[cfg(feature = "manifold")]
#[test]
fn matrix_regions_at_equal_height() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let f = fixture(&format!("mx-region-{n}"), &pins(n), None);
        // Object one stands at (20, 30), object two at (90, 30).
        let second = if n == 1 { [23.0, 30.0] } else { [90.0, 30.0] };
        for dz in [0.0, 0.5] {
            let z = 6.0;
            let z2 = z + dz;
            let tag = if dz == 0.0 { "equal" } else { "other height" };
            let cases = [
                (
                    "touching",
                    [
                        rect([17.0, 30.0, z], 6.0, 8.0, 0.0),
                        rect([23.0, 30.0, z2], 6.0, 8.0, 0.0),
                    ],
                ),
                (
                    "overlapping",
                    [
                        rect([18.0, 30.0, z], 8.0, 8.0, 0.0),
                        rect([22.0, 31.0, z2], 8.0, 8.0, 0.0),
                    ],
                ),
                (
                    "rotated",
                    [
                        rect([16.0, 28.0, z], 7.0, 7.0, 30.0),
                        rect([second[0] + 3.0, 32.0, z2], 7.0, 7.0, 45.0),
                    ],
                ),
                (
                    "disjoint",
                    [
                        rect([15.0, 26.0, z], 7.0, 7.0, 0.0),
                        rect([second[0] + 3.0, second[1], z2], 7.0, 7.0, 0.0),
                    ],
                ),
                (
                    "whole plane then rect",
                    [
                        plane([0.0, 0.0, z], [0.0, 0.0, 1.0]),
                        rect([16.0, 27.0, z2], 8.0, 8.0, 0.0),
                    ],
                ),
                (
                    "rect then whole plane",
                    [
                        rect([16.0, 27.0, z], 8.0, 8.0, 0.0),
                        plane([0.0, 0.0, z2], [0.0, 0.0, 1.0]),
                    ],
                ),
            ];
            let enclosed = |at: [f64; 3]| {
                let mut r = rect(at, 18.0, 18.0, 0.0);
                r["region"]["onlyEnclosed"] = json!(true);
                r
            };
            cut_case(
                &mut m,
                &f,
                &format!("onlyEnclosed two rects {tag}"),
                json!([
                    enclosed([20.0, 30.0, z]),
                    enclosed([second[0], second[1], z2])
                ]),
                "3mf",
            );
            for (name, [a, b]) in cases {
                cut_case(&mut m, &f, &format!("{name} {tag}"), json!([a, b]), "3mf");
                kernel_warnings(&mut m, &f, &format!("{name} {tag}"), &[a, b]);
            }
        }
        let out = out_dir(&f, "empty-air");
        let air = call(
            "cut_plane",
            json!({"input": f.path, "outputDir": out,
                "planes": [rect([400.0, 400.0, 6.0], 5.0, 5.0, 0.0)]}),
        );
        let bad = match air {
            Err(e) if e.code == ErrorKind::NothingToCut => vec![],
            other => vec![format!("{other:?}")],
        };
        m.row(
            &format!("cut_plane rect in empty air|{n}"),
            "nothing_to_cut",
            bad,
        );
    }
    m.finish();
}

#[cfg(feature = "manifold")]
#[test]
fn matrix_region_rejects_an_stl_that_collapses_on_rounding() {
    // At this offset f32 cannot distinguish the two x faces of the box.
    let mut mesh = centred(models::cuboid([4.0, 10.0, 10.0]));
    mesh.translate([1e9 - X[0], 0.0, 0.0]);
    let f = fixture("mx-region-stl", &[mesh], None);
    let out = out_dir(&f, "out");
    let err = call(
        "cut_plane",
        json!({"input": f.path, "outputDir": out, "outputFormat": "stl",
            "planes": [rect([1e9, Y, 5.0], 20.0, 20.0, 0.0)]}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorKind::GeometryFailed);
    assert_eq!(err.detail.as_deref(), Some("cut_region_not_watertight"));
    assert_eq!(std::fs::read_dir(out).unwrap().count(), 0);
}

/// The kernel's warnings (the engine prints them to stderr) for a cut that separates material
/// at both rectangles.
#[cfg(feature = "manifold")]
fn kernel_warnings(m: &mut Matrix, f: &Fixture, label: &str, planes: &[Value]) {
    use splitter_kernel::{CutRegion, KernelChoice, Plane, RegionShape, Splitter};
    let input = read(&f.path);
    let wire: Vec<splitter_protocol::CutPlane> = planes
        .iter()
        .map(|p| serde_json::from_value(p.clone()).unwrap())
        .collect();
    let kp: Vec<_> = wire
        .iter()
        .map(|p| Plane::from_point_normal(p.origin, p.normal).unwrap())
        .collect();
    let regions: Vec<_> = wire
        .iter()
        .map(|p| match p.region {
            Some(splitter_protocol::CutRegion::Rect {
                width,
                height,
                center_u,
                center_v,
                rotation_deg,
                ..
            }) => Some(CutRegion {
                origin: p.origin,
                only_enclosed: false,
                shape: RegionShape::Rect {
                    width,
                    height,
                    center: [center_u, center_v],
                    rotation_deg,
                },
            }),
            _ => None,
        })
        .collect();
    let mut bad = Vec::new();
    for (i, o) in input.objects.iter().enumerate() {
        let mesh = input.mesh(o).unwrap();
        match Splitter::new(KernelChoice::Auto).split_multi_regions(&mesh, &kp, &regions) {
            Ok(tree) => {
                let count = tree
                    .warnings
                    .iter()
                    .filter(|w| {
                        w.contains("contains no material") || w.contains("separated nothing")
                    })
                    .count();
                if count > 0 && tree.leaf_ids().len() > 1 {
                    bad.push(format!(
                        "object {}: {count}x missed region, {} leaves",
                        i + 1,
                        tree.leaf_ids().len()
                    ));
                }
            }
            Err(e) => bad.push(e.to_string()),
        }
    }
    m.row(
        &format!("cut_plane {label} 3mf|{}", f.ids.len()),
        "no false warning",
        bad,
    );
}

/// Two columns of different size and one small block that fits as it is.
fn tall(n: usize) -> Vec<Mesh> {
    [
        centred(models::cylinder(15.0, 100.0, 40)),
        centred(models::cuboid_grid([24.0, 20.0, 90.0], 3)),
        centred(models::cuboid_grid([12.0, 12.0, 8.0], 2)),
    ][..n]
        .to_vec()
}

fn printer(height: f64) -> Value {
    let mut p = splitter_fit::PrinterSpec::rect("Small", 70.0, 70.0, height);
    p.margin = 1.0;
    serde_json::to_value(p).unwrap()
}

/// Parts in the order of the answer, assigned to the plans' objects.
fn plan_group(result: &Value) -> Vec<usize> {
    let mut group = Vec::new();
    for (k, p) in result["plans"].as_array().unwrap().iter().enumerate() {
        let count = p["plan"]["parts"].as_array().unwrap().len();
        group.extend(std::iter::repeat_n(k, count));
    }
    group
}

fn fitted(f: &Fixture, name: &str) -> Result<(PathBuf, Value), EngineError> {
    let out = out_dir(f, name);
    call(
        "fit_to_printer",
        json!({"input": f.path, "outputDir": out, "printer": printer(60.0),
            "options": {"orientation": "fixed"}}),
    )
    .or_else(|_| {
        call(
            "fit_to_printer",
            json!({"input": f.path, "outputDir": out, "printer": printer(60.0)}),
        )
    })
    .map(|v| (out, v))
}

#[test]
fn matrix_fit_to_printer() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let f = fixture(&format!("mx-fit-{n}"), &tall(n), None);
        let case = format!("fit_to_printer|{n}");
        let (out, result) = match fitted(&f, "fit") {
            Ok(x) => x,
            Err(e) => {
                m.row(&case, "run", vec![format!("{e:?}")]);
                continue;
            }
        };
        let written = outputs(&out);
        let files = result["files"].as_array().unwrap().clone();
        let group = plan_group(&result);
        m.row(&case, "sound", sound(&written));
        let mut bad = conserved(
            &f.sources,
            &written,
            |_, o| {
                let i = files
                    .iter()
                    .position(|p| p["file"] == o.file.as_str())
                    .unwrap();
                group.get(i).copied().unwrap_or(usize::MAX)
            },
            1e-5,
        );
        if written.len() != files.len() || group.len() != files.len() {
            bad.push(format!(
                "{} objects, {} files, {} planned",
                written.len(),
                files.len(),
                group.len()
            ));
        }
        m.row(&case, "once", bad);
        m.row(&case, "objectId", ids_resolve(&files, &written));

        let out = out_dir(&f, "already");
        let fits = call(
            "fit_to_printer",
            json!({"input": f.path, "outputDir": out, "printer": printer(200.0),
                "options": {"orientation": "fixed"}}),
        );
        let big = splitter_fit::PrinterSpec::rect("Big", 400.0, 400.0, 400.0);
        let fits = fits.or_else(|_| {
            call(
                "fit_to_printer",
                json!({"input": f.path, "outputDir": out, "printer": big}),
            )
        });
        let bad = match fits {
            Ok(v) if v["alreadyFits"] == true && outputs(&out).is_empty() => vec![],
            other => vec![format!("{other:?}").chars().take(300).collect()],
        };
        m.row(&format!("fit_to_printer already fits|{n}"), "no files", bad);
    }
    m.finish();
}

/// One input per result entry, as the connectors tool sends it.
#[cfg(feature = "manifold")]
fn connector_parts(dir: &Path, list: &[Value]) -> Vec<Value> {
    list.iter()
        .map(|p| {
            let mut v = json!({"input": dir.join(p["file"].as_str().unwrap()),
                "partId": p["partId"], "objectId": p["objectId"], "caps": p["caps"]});
            if !p["placement"].is_null() {
                v["placement"] = p["placement"].clone();
            }
            v
        })
        .collect()
}

/// Every cap pair once.
#[cfg(feature = "manifold")]
fn pairs_of(list: &[Value]) -> Vec<(usize, Value)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut pairs = Vec::new();
    for (i, p) in list.iter().enumerate() {
        for c in p["caps"].as_array().unwrap() {
            let (Some(a), Some(b)) = (c["capId"].as_str(), c["pair"]["capId"].as_str()) else {
                continue;
            };
            let key = if a < b {
                (a.to_owned(), b.to_owned())
            } else {
                (b.to_owned(), a.to_owned())
            };
            if seen.insert(key) {
                pairs.push((i, json!({"capA": a, "capB": b})));
            }
        }
    }
    pairs
}

#[cfg(feature = "manifold")]
const KINDS: [(&str, &str, &str); 4] = [
    ("Stift cylinder", "cylinder", "partial"),
    ("Stift cuboid", "cuboid", "partial"),
    ("Duebel cylinder", "cylinder", "body"),
    ("Duebel prism", "triangular_prism", "body"),
];

#[cfg(feature = "manifold")]
fn connector_case(
    m: &mut Matrix,
    f: &Fixture,
    case: &str,
    dir: &Path,
    list: &[Value],
    group: &[usize],
    pairs: &[Value],
    kind: (&str, &str, bool),
    printer: Option<Value>,
    clearance: f64,
) {
    let (shape, peg, rim) = kind;
    let out = out_dir(f, &format!("con-{}", case.replace([' ', '/', '|'], "-")));
    let mut args = json!({"parts": connector_parts(dir, list), "outputDir": out, "pairs": pairs,
        "spec": {"shape": shape, "peg": peg, "sizeMm": 4, "lengthMm": 3,
            "clearanceMm": clearance},
        "count": {"kind": "fixed", "count": 1}});
    if clearance > 0.0 {
        // As the app sends it: play and a count by area.
        args["count"] = json!({"kind": "area", "cm2": 4});
    }
    if rim {
        args["spec"]["shape"] = json!("none");
        args["rim"] = json!({"widthMm": 1.2, "heightMm": 1.5, "edgeDistanceMm": 1.2,
            "clearanceMm": clearance});
    }
    if let Some(p) = printer {
        args["printer"] = p;
        args["upright"] = json!(true);
    }
    let result = match call("add_connectors", args) {
        Ok(r) => r,
        Err(e) => return m.row(case, "run", vec![format!("{e:?}")]),
    };
    let written = outputs(&out);
    let answer = parts(&result);
    m.row(case, "sound", sound(&written));
    // Entry i of the answer belongs to request entry i; dowels follow.
    let mut bad = Vec::new();
    let dowels = answer.iter().filter(|p| p["dowel"] == true).count();
    if written.len() != answer.len() || answer.len() != list.len() + dowels {
        bad.push(format!(
            "{} objects in files, {} answered, {} parts in, {dowels} dowels",
            written.len(),
            answer.len(),
            list.len()
        ));
    }
    let mut sums = vec![0.0; f.sources.len()];
    let mut dowel_volume = 0.0;
    for (i, p) in answer.iter().enumerate() {
        let v: f64 = written
            .iter()
            .filter(|o| o.file == p["file"].as_str().unwrap())
            .map(|o| o.volume)
            .sum();
        if p["dowel"] == true {
            dowel_volume += v;
        } else if i < group.len() {
            sums[group[i]] += v;
        }
    }
    let total: f64 = sums.iter().sum::<f64>() + dowel_volume;
    let want: f64 = f.sources.iter().map(|s| s.volume).sum();
    if clearance > 0.0 {
        // Play removes a little material and never adds any.
        if total >= want - 1e-3 || total < 0.95 * want {
            bad.push(format!("total {total:.3}, source {want:.3}"));
        }
        for (k, (s, v)) in f.sources.iter().zip(&sums).enumerate() {
            if *v > s.volume * (1.0 + 1e-6) || *v < 0.85 * s.volume {
                bad.push(format!(
                    "object {}: source {:.3}, halves {v:.3}",
                    k + 1,
                    s.volume
                ));
            }
        }
        println!("LOSS|{case}|{:.3}", want - total);
    } else {
        // With no clearance, peg and socket balance; dowels fill the sockets of both halves.
        if (total - want).abs() > 1e-4 * want {
            bad.push(format!("total {total:.3} != source {want:.3}"));
        }
        for (k, (s, v)) in f.sources.iter().zip(&sums).enumerate() {
            let slack = if dowels > 0 { dowel_volume } else { 0.0 } + 1e-4 * s.volume;
            if (s.volume - v).abs() > slack {
                bad.push(format!(
                    "object {}: source {:.3}, out {v:.3}",
                    k + 1,
                    s.volume
                ));
            }
        }
    }
    m.row(case, "once", bad);
    m.row(case, "objectId", ids_resolve(&answer, &written));
}

#[cfg(feature = "manifold")]
#[test]
fn matrix_add_connectors() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let meshes = [
            centred(models::cuboid_grid([40.0, 30.0, 20.0], 2)),
            centred(models::cylinder(14.0, 30.0, 40)),
            centred(models::cuboid_grid([20.0, 20.0, 16.0], 2)),
        ];
        let f = fixture(&format!("mx-con-{n}"), &meshes[..n], None);
        let out = out_dir(&f, "cut");
        let cut = call(
            "cut_plane",
            json!({"input": f.path, "outputDir": out,
                "planes": [plane([0.0, 0.0, 8.0], [0.0, 0.0, 1.0])]}),
        )
        .unwrap();
        let list = parts(&cut);
        let group: Vec<usize> = list
            .iter()
            .map(|p| {
                let id: u32 = p["partId"]
                    .as_str()
                    .unwrap()
                    .split('/')
                    .nth(1)
                    .unwrap()
                    .parse()
                    .unwrap();
                f.ids.iter().position(|&i| i == id).unwrap()
            })
            .collect();
        let pairs = pairs_of(&list);
        let all: Vec<Value> = pairs.iter().map(|p| p.1.clone()).collect();
        for ((name, shape, peg), clearance) in KINDS
            .into_iter()
            .chain([("Leiste rim", "none", "partial")])
            .flat_map(|k| [(k, 0.0), (k, 0.2)])
        {
            let kind = (shape, peg, name.starts_with("Leiste"));
            connector_case(
                &mut m,
                &f,
                &format!("add_connectors {name} play {clearance} all pairs|{n}"),
                &out,
                &list,
                &group,
                &all,
                kind,
                None,
                clearance,
            );
            if n > 1 {
                for object in 0..n {
                    let one: Vec<Value> = pairs
                        .iter()
                        .filter(|p| group[p.0] == object)
                        .map(|p| p.1.clone())
                        .collect();
                    connector_case(
                        &mut m,
                        &f,
                        &format!(
                            "add_connectors {name} play {clearance} only object {}|{n}",
                            object + 1
                        ),
                        &out,
                        &list,
                        &group,
                        &one,
                        kind,
                        None,
                        clearance,
                    );
                }
            }
        }
        // Only the two halves of one object are listed; their files hold the other halves too.
        if n > 1 {
            for object in 0..n {
                let own: Vec<usize> = (0..list.len()).filter(|&i| group[i] == object).collect();
                let listed: Vec<Value> = own.iter().map(|&i| list[i].clone()).collect();
                let one: Vec<Value> = pairs_of(&listed).into_iter().map(|p| p.1).collect();
                let dir = out_dir(&f, &format!("con-subset-{object}"));
                let result = call(
                    "add_connectors",
                    json!({"parts": connector_parts(&out, &listed), "outputDir": dir, "pairs": one,
                        "spec": {"shape": "cylinder", "peg": "partial", "sizeMm": 4, "lengthMm": 3,
                            "clearanceMm": 0},
                        "count": {"kind": "fixed", "count": 1}}),
                );
                let case = format!(
                    "add_connectors only parts of object {} listed|{n}",
                    object + 1
                );
                let result = match result {
                    Ok(r) => r,
                    Err(e) => {
                        m.row(&case, "run", vec![format!("{e:?}")]);
                        continue;
                    }
                };
                let written = outputs(&dir);
                m.row(&case, "sound", sound(&written));
                // Every half that shares a file with a listed part comes out once, no other one.
                let expected: Vec<f64> = f.sources.iter().map(|s| s.volume).collect();
                let mut sums = vec![0.0; n];
                for o in &written {
                    sums[nearest(&f.sources)(0, o)] += o.volume;
                }
                let bad = (0..n)
                    .filter(|&k| (sums[k] - expected[k]).abs() > 1e-4 * expected[k])
                    .map(|k| {
                        format!(
                            "object {}: source {:.3}, out {:.3}",
                            k + 1,
                            expected[k],
                            sums[k]
                        )
                    })
                    .collect();
                m.row(&case, "once (whole model)", bad);
                m.row(&case, "objectId", ids_resolve(&parts(&result), &written));
            }
        }
    }
    m.finish();
}

#[cfg(feature = "manifold")]
#[test]
fn matrix_add_connectors_after_fit() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let f = fixture(&format!("mx-fitcon-{n}"), &tall(n), None);
        let (dir, result) = match fitted(&f, "fit") {
            Ok(x) => x,
            Err(e) => {
                m.row(
                    &format!("add_connectors after fit|{n}"),
                    "run",
                    vec![format!("{e:?}")],
                );
                continue;
            }
        };
        let list = result["files"].as_array().unwrap().clone();
        let group = plan_group(&result);
        let pairs = pairs_of(&list);
        let all: Vec<Value> = pairs.iter().map(|p| p.1.clone()).collect();
        for ((name, shape, peg), clearance) in
            [KINDS[0], KINDS[2], ("Leiste rim", "none", "partial")]
                .into_iter()
                .flat_map(|k| [(k, 0.0), (k, 0.2)])
        {
            let kind = (shape, peg, name.starts_with("Leiste"));
            connector_case(
                &mut m,
                &f,
                &format!("add_connectors after fit {name} play {clearance} all pairs|{n}"),
                &dir,
                &list,
                &group,
                &all,
                kind,
                Some(printer(60.0)),
                clearance,
            );
            let first: Vec<Value> = pairs
                .iter()
                .filter(|p| group[p.0] == 0)
                .map(|p| p.1.clone())
                .collect();
            if n > 1 {
                connector_case(
                    &mut m,
                    &f,
                    &format!("add_connectors after fit {name} play {clearance} only object 1|{n}"),
                    &dir,
                    &list,
                    &group,
                    &first,
                    kind,
                    Some(printer(60.0)),
                    clearance,
                );
            }
        }
    }
    m.finish();
}

#[test]
fn matrix_color_split() {
    let mut m = Matrix::default();
    let layer = |connection: &str, grouping: &str| {
        json!({"method": "layer", "connection": connection, "grouping": grouping,
            "layerDepthMm": 1.2})
    };
    let methods = [
        ("patch", json!({"method": "patch"}), 1e-5),
        (
            "interlock clearance 0",
            json!({"method": "interlock", "keyClearanceMm": 0}),
            1e-5,
        ),
        ("interlock default", json!({"method": "interlock"}), 0.02),
        ("layer none by colour", layer("none", "color"), 1e-3),
        ("layer none by island", layer("none", "island"), 1e-3),
        ("layer pegs", layer("pegs", "color"), 0.03),
        ("layer rebate skipped", layer("rebate", "color"), 0.05),
        ("layer ribs skipped", layer("ribs", "color"), 0.05),
        ("layer auto", layer("auto", "color"), 0.05),
    ];
    for n in 1..=3 {
        let meshes = [
            centred(models::cuboid_grid([40.0, 30.0, 20.0], 10)),
            centred(models::cylinder(14.0, 30.0, 40)),
            centred(models::cuboid_grid([20.0, 20.0, 16.0], 10)),
        ];
        let f = fixture(&format!("mx-col-{n}"), &meshes[..n], Some(paint));
        for (name, extra, tolerance) in &methods {
            if !cfg!(feature = "manifold") && extra["method"] == "layer" {
                continue;
            }
            let out = out_dir(&f, &format!("col-{}", name.replace(' ', "-")));
            let mut args = json!({"input": f.path, "outputDir": out});
            for (k, v) in extra.as_object().unwrap() {
                args[k] = v.clone();
            }
            let case = format!("color_split {name}|{n}");
            let result = match call("color_split", args) {
                Ok(r) => r,
                Err(e) => {
                    m.row(&case, "run", vec![format!("{e:?}")]);
                    continue;
                }
            };
            let written = outputs(&out);
            let answer = parts(&result);
            m.row(&case, "sound", sound(&written));
            let mut bad = Vec::new();
            // The answer names the source object of every part.
            let mut sums = BTreeMap::<u64, f64>::new();
            for p in &answer {
                *sums.entry(p["objectId"].as_u64().unwrap()).or_default() +=
                    p["volumeMm3"].as_f64().unwrap();
            }
            for (k, s) in f.sources.iter().enumerate() {
                let v = sums.get(&(f.ids[k] as u64)).copied().unwrap_or(0.0);
                if (s.volume - v).abs() > tolerance * s.volume {
                    bad.push(format!(
                        "object {}: source {:.3}, out {v:.3}",
                        k + 1,
                        s.volume
                    ));
                }
            }
            let in_files: f64 = written.iter().map(|o| o.volume).sum();
            let reported: f64 = sums.values().sum();
            if (in_files - reported).abs() > 1e-4 * reported {
                bad.push(format!("files hold {in_files:.3}, answer {reported:.3}"));
            }
            m.row(&case, "once", bad);
            if name.starts_with("layer") {
                println!(
                    "LAYER|{case}|pegs={} rebates={} ribs={} added={} removed={} warnings={} connections={}",
                    result["pegsPlaced"],
                    result["rebatesPlaced"],
                    result["ribsPlaced"],
                    result["addedVolume"],
                    result["removedVolume"],
                    result["warnings"],
                    result["connectionByIsland"]
                );
                let placed = |key: &str| result[key].as_u64().unwrap_or(0);
                let count = match *name {
                    "layer pegs" => Some(placed("pegsPlaced")),
                    "layer auto" => {
                        Some(placed("pegsPlaced") + placed("rebatesPlaced") + placed("ribsPlaced"))
                    }
                    _ => None,
                };
                if let Some(count) = count {
                    let bad = if count > 0 {
                        vec![]
                    } else {
                        vec!["nothing placed".into()]
                    };
                    m.row(&case, "connection placed", bad);
                }
                let source: f64 = f.sources.iter().map(|s| s.volume).sum();
                let want = source + result["addedVolume"].as_f64().unwrap_or(0.0)
                    - result["removedVolume"].as_f64().unwrap_or(0.0);
                let bad = if (in_files - want).abs() > 1e-3 * want {
                    vec![format!(
                        "files {in_files:.3}, source+added-removed {want:.3}"
                    )]
                } else {
                    vec![]
                };
                m.row(&case, "volume balance", bad);
            }
            let unresolved = answer
                .iter()
                .filter(|p| {
                    !f.ids.iter().any(|&id| p["objectId"] == id)
                        || !written.iter().any(|o| p["file"] == o.file)
                })
                .map(|p| format!("unknown source {} or file {}", p["objectId"], p["file"]))
                .collect();
            m.row(&case, "objectId", unresolved);
        }
    }
    m.finish();
}

/// Commands that keep the whole project in one file.
#[test]
fn matrix_whole_file_commands() {
    let mut m = Matrix::default();
    for n in 1..=3 {
        let f = fixture(&format!("mx-whole-{n}"), &shapes()[..n], Some(paint));
        let mut runs: Vec<(String, &str, Value, PathBuf, f64, Option<usize>)> = Vec::new();
        let dir = out_dir(&f, "repair");
        runs.push((
            "repair_mesh".into(),
            "repair_mesh",
            json!({"input": f.path, "outputDir": dir}),
            dir,
            1e-5,
            None,
        ));
        let dir = out_dir(&f, "repair-one");
        runs.push((
            "repair_mesh one object".into(),
            "repair_mesh",
            json!({"input": f.path, "outputDir": dir, "objectId": f.ids[0]}),
            dir,
            1e-5,
            Some(0),
        ));
        let dir = out_dir(&f, "simplify");
        runs.push((
            "simplify_mesh".into(),
            "simplify_mesh",
            json!({"input": f.path, "outputDir": dir, "keepPercent": 50, "maxError": 0.05}),
            dir,
            5e-3,
            None,
        ));
        let dir = out_dir(&f, "simplify-one");
        runs.push((
            "simplify_mesh one object".into(),
            "simplify_mesh",
            json!({"input": f.path, "outputDir": dir, "keepPercent": 50, "maxError": 0.05,
                "objectId": f.ids[n - 1]}),
            dir,
            5e-3,
            Some(n - 1),
        ));
        let dir = out_dir(&f, "smooth");
        runs.push((
            "smooth_paint".into(),
            "smooth_paint",
            json!({"input": f.path, "output": dir.join("smooth.3mf")}),
            dir,
            1e-5,
            None,
        ));
        let dir = out_dir(&f, "paint");
        runs.push((
            "paint_apply".into(),
            "paint_apply",
            json!({"input": f.path, "output": dir.join("paint.3mf"),
                "strokes": [{"mode": "height_range", "color": 2, "zMinMm": 2, "zMaxMm": 5}]}),
            dir,
            1e-5,
            None,
        ));
        for (name, cmd, args, dir, tolerance, only) in runs {
            let case = format!("{name}|{n}");
            let result = match call(cmd, args) {
                Ok(r) => r,
                Err(e) => {
                    m.row(&case, "run", vec![format!("{e:?}")]);
                    continue;
                }
            };
            let written = outputs(&dir);
            m.row(&case, "sound", sound(&written));
            let mut bad = conserved(&f.sources, &written, nearest(&f.sources), tolerance);
            if written.len() != n {
                bad.push(format!("{} objects instead of {n}", written.len()));
            }
            m.row(&case, "once", bad);
            let expected = only.map_or_else(|| f.ids.clone(), |i| vec![f.ids[i]]);
            let reported: Vec<_> = result["objects"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["objectId"].as_u64().unwrap())
                .collect();
            let bad = if json!(expected) == json!(reported) {
                vec![]
            } else {
                vec![format!(
                    "expected source ids {expected:?}, got {reported:?}"
                )]
            };
            m.row(&case, "objectId", bad);
        }
        // select_objects: every non-empty subset.
        for mask in 1..(1u32 << n) {
            let chosen: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
            let ids: Vec<u32> = chosen.iter().map(|&i| f.ids[i]).collect();
            let dir = out_dir(&f, &format!("select-{mask}"));
            let case = format!("select_objects {chosen:?}|{n}");
            match call(
                "select_objects",
                json!({"input": f.path, "outputDir": dir, "objectIds": ids}),
            ) {
                Ok(r) => {
                    let written = outputs(&dir);
                    m.row(&case, "sound", sound(&written));
                    let want: Vec<f64> = chosen.iter().map(|&i| f.sources[i].volume).collect();
                    let got: Vec<f64> = written.iter().map(|o| o.volume).collect();
                    let same = want.len() == got.len()
                        && want.iter().zip(&got).all(|(a, b)| (a - b).abs() < 1e-5 * a)
                        && r["objects"] == chosen.len();
                    m.row(
                        &case,
                        "once",
                        if same {
                            vec![]
                        } else {
                            vec![format!("want {want:?}, got {got:?}, answer {r}")]
                        },
                    );
                }
                Err(e) => m.row(&case, "run", vec![format!("{e:?}")]),
            }
        }
    }
    m.finish();
}

#[test]
fn matrix_thin_solid_survives_flat_part_filter() {
    // A real, separate plate below the area-based flatness threshold.
    let mut mesh = centred(models::cuboid([10.0, 10.0, 10.0]));
    let mut plate = centred(models::cuboid([10.0, 10.0, 0.000005]));
    plate.translate([0.0, 0.0, 12.0]);
    mesh.append(&plate);
    let f = fixture(
        "mx-thin",
        &[mesh],
        Some(|mesh| {
            mesh.tri_attr = (0..mesh.triangles.len())
                .map(|t| if mesh.corners(t)[0][2] > 11.0 { 2 } else { 1 })
                .collect();
        }),
    );
    for method in ["patch", "interlock"] {
        let out = out_dir(&f, method);
        call(
            "color_split",
            json!({"input": f.path, "outputDir": out,
            "method": method, "keyClearanceMm": 0}),
        )
        .unwrap();
        let written = outputs(&out);
        assert_eq!(written.len(), 2);
        assert!(sound(&written).is_empty());
        assert!(written.iter().any(|o| (o.volume - 0.0005).abs() < 1e-9));
        assert!(conserved(&f.sources, &written, nearest(&f.sources), 1e-9).is_empty());
    }
}

/// macOS finding N21046: a flat colour area of one triangle has no thickness, so it must not
/// become a part. The painted face is the triangle of the macOS part (world coordinates); a
/// shift only changes the rounding noise of the computed volume.
#[test]
fn matrix_flat_single_triangle_island_makes_no_part() {
    let mut m = Matrix::default();
    let s = 5.33279158;
    let t = [119.79993, 160.01094, 75.0110463];
    let local = [
        [4.7579999, -2.43499994, -8.12403965],
        [4.77799988, -2.19499993, -8.17004013],
        [4.78000021, -2.35099983, -8.14603996],
    ];
    let face: Vec<[f64; 3]> = local
        .iter()
        .map(|p| std::array::from_fn(|k| s * p[k] + t[k]))
        .collect();
    for method in ["patch", "interlock"] {
        let (mut bad, mut tried) = (Vec::new(), 0);
        for shift in 0..40 {
            let d = shift as f64 * 0.731;
            let mut mesh = Mesh::default();
            mesh.positions = face
                .iter()
                .map(|p| [p[0] + d, p[1] + d, p[2] + d])
                .collect();
            let e1: [f64; 3] = std::array::from_fn(|k| mesh.positions[1][k] - mesh.positions[0][k]);
            let e2: [f64; 3] = std::array::from_fn(|k| mesh.positions[2][k] - mesh.positions[0][k]);
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            mesh.positions.push(std::array::from_fn(|k| {
                (mesh.positions[0][k] + mesh.positions[1][k] + mesh.positions[2][k]) / 3.0
                    - 3.0 * n[k] / len
            }));
            mesh.triangles = vec![[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]];
            mesh.tri_attr = vec![2, 1, 1, 1];
            let dir = TestDir::new(&format!("mx-flat-{method}-{shift}"));
            let doc = Document::from_meshes(&[("One", &mesh)]).unwrap();
            let object = doc.build_objects().unwrap().remove(0);
            let part = crate::project::split_part(
                &doc,
                &object,
                &crate::project::from_shared(mesh.clone()),
            )
            .unwrap();
            let (doc, _) = splitter_3mf::split::apply_split(
                doc,
                &[part],
                &splitter_3mf::SplitOptions {
                    drop_to_bed: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
            let path = dir.0.join("input.3mf");
            std::fs::write(&path, doc.write().unwrap()).unwrap();
            tried += 1;
            match call(
                "color_split",
                json!({"input": path, "outputDir": dir.0.join("out"), "method": method}),
            ) {
                Ok(r) => {
                    for p in parts(&r) {
                        if p["triangles"].as_u64().unwrap() < 4 {
                            bad.push(format!(
                                "shift {shift}: {} tris, {} mm3, outer {} mm2",
                                p["triangles"], p["volumeMm3"], p["outerAreaMm2"]
                            ));
                        }
                    }
                }
                // Only the body is left once the flat area is dropped.
                Err(e) if e.code == ErrorKind::NothingToCut => {}
                Err(e) => bad.push(format!("shift {shift}: {e:?}")),
            }
        }
        let count = bad.len();
        if count > 0 {
            bad.insert(0, format!("{count} of {tried} positions"));
        }
        m.row(
            &format!("color_split {method} one-triangle area|1"),
            "sound",
            bad,
        );
    }
    m.finish();
}

/// A patch in the middle of the top face.
#[cfg(feature = "manifold")]
fn patch_on_top(mesh: &mut Mesh) {
    let (lo, hi) = mesh.bounding_box().unwrap();
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            let c = mesh.corners(t);
            let m: [f64; 3] = std::array::from_fn(|k| (c[0][k] + c[1][k] + c[2][k]) / 3.0);
            let inner = |k: usize| (m[k] - (lo[k] + hi[k]) / 2.0).abs() < (hi[k] - lo[k]) / 4.0;
            if (m[2] - hi[2]).abs() < 1e-6 && inner(0) && inner(1) {
                2
            } else {
                1
            }
        })
        .collect();
}

/// A closed box with a closed cavity, `wall` thick on every side.
#[cfg(feature = "manifold")]
fn hollow(size: [f64; 3], wall: f64) -> Mesh {
    let mut outer = models::cuboid_grid(size, 12);
    let inner_size = size.map(|s| s - 2.0 * wall);
    let mut inner = centred(models::cuboid_grid(inner_size, 12));
    let (lo, hi) = outer.bounding_box().unwrap();
    inner.translate([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2] + wall]);
    let base = outer.positions.len() as u32;
    outer.positions.extend(inner.positions);
    outer.triangles.extend(
        inner
            .triangles
            .iter()
            .map(|t| [t[0] + base, t[2] + base, t[1] + base]),
    );
    centred(outer)
}

/// Rebate and ribs on bodies where they can be placed, and colour layers on hollow bodies.
#[cfg(feature = "manifold")]
#[test]
fn matrix_color_split_layer_connections() {
    let mut m = Matrix::default();
    let solid = || centred(models::cuboid_grid([40.0, 40.0, 20.0], 12));
    let cases: [(&str, Mesh, &str, f64); 8] = [
        ("layer rebate solid box", solid(), "rebate", 1.2),
        (
            "layer ribs hollow box wall 2 depth 2",
            hollow([40.0, 40.0, 12.0], 2.0),
            "ribs",
            2.0,
        ),
        (
            "layer none hollow box wall 1.2 depth 1.2",
            hollow([40.0, 40.0, 10.0], 1.2),
            "none",
            1.2,
        ),
        (
            "layer none hollow box wall 2 depth 2",
            hollow([40.0, 40.0, 12.0], 2.0),
            "none",
            2.0,
        ),
        (
            "layer none hollow box wall 3 depth 1.2",
            hollow([40.0, 40.0, 10.0], 3.0),
            "none",
            1.2,
        ),
        (
            "layer none hollow box wall 2 depth 1.2",
            hollow([40.0, 40.0, 12.0], 2.0),
            "none",
            1.2,
        ),
        (
            "patch hollow box wall 3",
            hollow([40.0, 40.0, 10.0], 3.0),
            "patch",
            1.2,
        ),
        (
            "interlock hollow box wall 3",
            hollow([40.0, 40.0, 10.0], 3.0),
            "interlock",
            1.2,
        ),
    ];
    for (index, (name, mesh, connection, depth)) in cases.iter().enumerate() {
        for n in 1..=3 {
            let meshes = vec![mesh.clone(); n];
            let f = fixture(&format!("mx-lay-{index}-{n}"), &meshes, Some(patch_on_top));
            let out = out_dir(&f, "out");
            let args = if matches!(*connection, "patch" | "interlock") {
                json!({"input": f.path, "outputDir": out, "method": connection,
                    "keyClearanceMm": 0})
            } else {
                json!({"input": f.path, "outputDir": out, "method": "layer",
                    "connection": connection, "layerDepthMm": depth})
            };
            let case = format!("color_split {name}|{n}");
            let result = match call("color_split", args) {
                Ok(r) => r,
                Err(e) => {
                    m.row(&case, "run", vec![format!("{e:?}")]);
                    continue;
                }
            };
            m.row(&case, "run", vec![]);
            let written = outputs(&out);
            m.row(&case, "sound", sound(&written));
            let total: f64 = written.iter().map(|o| o.volume).sum();
            let source: f64 = f.sources.iter().map(|s| s.volume).sum();
            let added = result["addedVolume"].as_f64().unwrap_or(0.0);
            let removed = result["removedVolume"].as_f64().unwrap_or(0.0);
            let want = source + added - removed;
            let bad = if (total - want).abs() > 1e-3 * want {
                vec![format!("files {total:.3}, source+added-removed {want:.3}")]
            } else {
                vec![]
            };
            m.row(&case, "volume balance", bad);
            let key = match *connection {
                "rebate" => "rebatesPlaced",
                "ribs" => "ribsPlaced",
                _ => continue,
            };
            let placed = result[key].as_u64().unwrap_or(0);
            println!("LAYER|{case}|{key}={placed} added={added:.3} removed={removed:.3}");
            let bad = if placed >= n as u64 {
                vec![]
            } else {
                vec![format!("{key}={placed}")]
            };
            m.row(&case, "connection placed", bad);
        }
    }
    m.finish();
}
