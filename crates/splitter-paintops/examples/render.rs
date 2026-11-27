//! Renders a painted mesh before and after smoothing into PPM images
//! (orthographic view, flat shading, optional triangle edges).
//!
//! `cargo run --release --example render -- <in.pmesh | sphere | box | three> <out-prefix>
//!     [--az deg] [--el deg] [--zoom f] [--cx f --cy f] [--size px] [--wire]
//!     [--band-mm f] [--band-percent f] [--laplace] [--iterations n] [--max-edge f]`
//!
//! Writes `<out-prefix>-before.ppm` and `<out-prefix>-after.ppm`.

use splitter_mesh::Mesh;
use splitter_paintops::{models, smooth_boundaries, Band, SmoothMethod, SmoothOptions};
use std::io::Write;

fn load(path: &str) -> Mesh {
    match path {
        "sphere" => return models::jagged_sphere(20.0, 4, [0.3, 0.2, 1.0]),
        "three" => return models::three_color_sphere(20.0, 4),
        "box" => return models::staircase_box([40.0, 30.0, 20.0], [40, 30, 20]),
        _ => {}
    }
    let data = std::fs::read(path).expect("read pmesh");
    assert_eq!(&data[..8], b"PMSH1\0\0\0", "not a pmesh file");
    let u32_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let (nv, nt) = (u32_at(8) as usize, u32_at(12) as usize);
    let mut at = 16;
    let mut mesh = Mesh::default();
    for _ in 0..nv {
        let mut p = [0.0; 3];
        for c in &mut p {
            *c = f64::from_le_bytes(data[at..at + 8].try_into().unwrap());
            at += 8;
        }
        mesh.positions.push(p);
    }
    for _ in 0..nt {
        mesh.triangles
            .push([u32_at(at), u32_at(at + 4), u32_at(at + 8)]);
        at += 12;
    }
    for _ in 0..nt {
        mesh.tri_attr.push(u32_at(at));
        at += 4;
    }
    mesh
}

struct View {
    right: [f64; 3],
    up: [f64; 3],
    fwd: [f64; 3],
    center: [f64; 2],
    scale: f64,
    size: usize,
    wire: bool,
}

const PALETTE: [[f64; 3]; 8] = [
    [0.80, 0.80, 0.78],
    [0.86, 0.24, 0.20],
    [0.18, 0.45, 0.80],
    [0.98, 0.78, 0.16],
    [0.20, 0.65, 0.35],
    [0.60, 0.32, 0.72],
    [0.95, 0.50, 0.15],
    [0.15, 0.15, 0.18],
];

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn render(mesh: &Mesh, view: &View, path: &str) {
    let n = view.size;
    let mut depth = vec![f64::INFINITY; n * n];
    let mut image = vec![[1.0f64; 3]; n * n];
    let project = |p: [f64; 3]| -> [f64; 3] {
        [
            (dot(p, view.right) - view.center[0]) * view.scale + n as f64 / 2.0,
            n as f64 / 2.0 - (dot(p, view.up) - view.center[1]) * view.scale,
            dot(p, view.fwd),
        ]
    };
    for t in 0..mesh.triangles.len() {
        let c = mesh.corners(t);
        let u = [c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]];
        let v = [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]];
        let nrm = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = dot(nrm, nrm).sqrt();
        if len <= 0.0 {
            continue;
        }
        let facing = -dot(nrm, view.fwd) / len;
        if facing <= 0.0 {
            continue;
        }
        let shade = 0.55 + 0.45 * facing;
        let base = PALETTE[(mesh.attr(t) as usize) % PALETTE.len()];
        let [a, b, d] = c.map(project);
        let (x0, x1) = (
            a[0].min(b[0]).min(d[0]).floor().max(0.0) as usize,
            a[0].max(b[0]).max(d[0]).ceil().min(n as f64 - 1.0) as usize,
        );
        let (y0, y1) = (
            a[1].min(b[1]).min(d[1]).floor().max(0.0) as usize,
            a[1].max(b[1]).max(d[1]).ceil().min(n as f64 - 1.0) as usize,
        );
        let area = (b[0] - a[0]) * (d[1] - a[1]) - (d[0] - a[0]) * (b[1] - a[1]);
        if area == 0.0 || a[0].max(b[0]).max(d[0]) < 0.0 || a[1].max(b[1]).max(d[1]) < 0.0 {
            continue;
        }
        // Heights of the triangle in pixels, for the edge lines.
        let edge_len = |p: [f64; 3], q: [f64; 3]| {
            ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2))
                .sqrt()
                .max(1e-12)
        };
        let heights = [
            area.abs() / edge_len(b, d),
            area.abs() / edge_len(d, a),
            area.abs() / edge_len(a, b),
        ];
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w0 = ((b[0] - px) * (d[1] - py) - (d[0] - px) * (b[1] - py)) / area;
                let w1 = ((d[0] - px) * (a[1] - py) - (a[0] - px) * (d[1] - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a[2] + w1 * b[2] + w2 * d[2];
                if z < depth[y * n + x] {
                    depth[y * n + x] = z;
                    let near_edge = view.wire
                        && (w0 * heights[0] < 0.6
                            || w1 * heights[1] < 0.6
                            || w2 * heights[2] < 0.6);
                    let k = if near_edge { shade * 0.72 } else { shade };
                    image[y * n + x] = [base[0] * k, base[1] * k, base[2] * k];
                }
            }
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("create image"));
    write!(out, "P6\n{n} {n}\n255\n").unwrap();
    for px in image {
        out.write_all(&px.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8))
            .unwrap();
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("input");
    let prefix = args.next().expect("output prefix");
    let (mut az, mut el, mut zoom, mut cx, mut cy, mut size, mut wire) =
        (30.0f64, 20.0f64, 1.0f64, 0.0f64, 0.0f64, 900usize, false);
    let mut opts = SmoothOptions::default();
    let rest: Vec<String> = args.collect();
    let mut i = 0;
    while i < rest.len() {
        let value = |i: usize| {
            rest.get(i + 1)
                .and_then(|v| v.parse::<f64>().ok())
                .expect("number")
        };
        match rest[i].as_str() {
            "--az" => az = value(i),
            "--el" => el = value(i),
            "--zoom" => zoom = value(i),
            "--cx" => cx = value(i),
            "--cy" => cy = value(i),
            "--size" => size = value(i) as usize,
            "--band-mm" => opts.band = Band::Mm(value(i)),
            "--band-percent" => opts.band = Band::PercentOfDiagonal(value(i)),
            "--iterations" => opts.iterations = Some(value(i) as u32),
            "--max-edge" => opts.max_edge_mm = Some(value(i)),
            "--wire" => {
                wire = true;
                i += 1;
                continue;
            }
            "--laplace" => {
                opts.method = SmoothMethod::Laplace;
                i += 1;
                continue;
            }
            other => panic!("unknown option {other}"),
        }
        i += 2;
    }
    let mut mesh = load(&input);
    let (lo, hi) = mesh.bounding_box().expect("empty mesh");
    let mid = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    let (a, e) = (az.to_radians(), el.to_radians());
    // The camera looks along `fwd` at the model centre.
    let fwd = [-a.cos() * e.cos(), -a.sin() * e.cos(), -e.sin()];
    let right = [-a.sin(), a.cos(), 0.0];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];
    let up = [-up[0], -up[1], -up[2]];
    let view = View {
        right,
        up,
        fwd,
        center: [dot(mid, right) + cx * diag, dot(mid, up) + cy * diag],
        scale: size as f64 / diag * zoom,
        size,
        wire,
    };
    render(&mesh, &view, &format!("{prefix}-before.ppm"));
    let (_, report) = smooth_boundaries(&mut mesh, &opts).expect("options");
    render(&mesh, &view, &format!("{prefix}-after.ppm"));
    println!(
        "{} lines, {} smoothed, {} cut vertices, deviation max {:.4} mm",
        report.chains.len(),
        report.chains.iter().filter(|c| c.smoothed).count(),
        report.cut_vertices,
        report.max_deviation_mm
    );
}
