//! Exact geometric check of a packing result (independent of the raster used to
//! compute it). Cost is quadratic in the triangles of neighbouring parts, so use
//! it for tests and small/medium meshes.

use crate::geom2d::{
    point_in_polygon, segment_distance, triangle_distance, triangle_polygon_distance, P2,
};
use crate::pack::{Bed, BedShape, PackItem, PackOptions, PackResult};
use crate::transform::apply;
use rayon::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Violation {
    NotOnBed {
        placement: usize,
        zmin: f64,
    },
    TooTall {
        placement: usize,
        height: f64,
    },
    OutsideBed {
        placement: usize,
    },
    InExclusion {
        placement: usize,
        zone: usize,
        distance: f64,
    },
    TooClose {
        a: usize,
        b: usize,
        distance: f64,
    },
}

struct Placed {
    plate: usize,
    tris: Vec<[P2; 3]>,
    lo: P2,
    hi: P2,
}

/// Returns all violations (empty = valid). `eps` absorbs floating point noise (e.g. 1e-6 mm).
pub fn verify_packing(
    items: &[PackItem<'_>],
    bed: &Bed,
    opts: &PackOptions,
    result: &PackResult,
    eps: f64,
) -> Vec<Violation> {
    let mut out = Vec::new();
    let placed: Vec<Placed> = result
        .placements
        .iter()
        .map(|p| {
            let m = apply(items[p.item].mesh, &p.matrix);
            let tris: Vec<[P2; 3]> = (0..m.triangles.len())
                .map(|t| {
                    let c = m.corners(t);
                    [[c[0][0], c[0][1]], [c[1][0], c[1][1]], [c[2][0], c[2][1]]]
                })
                .collect();
            let (lo, hi) = m.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
            (
                Placed {
                    plate: p.plate,
                    tris,
                    lo: [lo[0], lo[1]],
                    hi: [hi[0], hi[1]],
                },
                lo[2],
                hi[2] - lo[2],
            )
        })
        .enumerate()
        .map(|(i, (pl, zmin, height))| {
            if zmin.abs() > eps {
                out.push(Violation::NotOnBed { placement: i, zmin });
            }
            if let Some(max) = bed.max_height {
                if height > max + eps {
                    out.push(Violation::TooTall {
                        placement: i,
                        height,
                    });
                }
            }
            pl
        })
        .collect();

    let m = opts.edge_margin;
    for (i, p) in placed.iter().enumerate() {
        let inside = match &bed.shape {
            BedShape::Rect { min, max } => {
                p.lo[0] >= min[0] + m - eps
                    && p.lo[1] >= min[1] + m - eps
                    && p.hi[0] <= max[0] - m + eps
                    && p.hi[1] <= max[1] - m + eps
            }
            BedShape::Circle { center, radius } => p.tris.iter().flatten().all(|q| {
                ((q[0] - center[0]).powi(2) + (q[1] - center[1]).powi(2)).sqrt() <= radius - m + eps
            }),
            BedShape::Polygon(poly) => {
                let n = poly.len();
                p.tris.iter().all(|t| {
                    t.iter().all(|&q| point_in_polygon(poly, q))
                        && (0..n).all(|k| {
                            (0..3).all(|e| {
                                segment_distance(t[e], t[(e + 1) % 3], poly[k], poly[(k + 1) % n])
                                    >= m - eps
                            })
                        })
                })
            }
        };
        if !inside {
            out.push(Violation::OutsideBed { placement: i });
        }
        for (zi, z) in bed.exclusions.iter().enumerate() {
            let poly = z.polygon();
            let d = p
                .tris
                .iter()
                .map(|t| triangle_polygon_distance(*t, &poly))
                .fold(f64::INFINITY, f64::min);
            if d < m - eps || (m == 0.0 && d <= 0.0 && touches_interior(&p.tris, &poly)) {
                out.push(Violation::InExclusion {
                    placement: i,
                    zone: zi,
                    distance: d,
                });
            }
        }
    }

    let s = opts.spacing;
    let pairs: Vec<(usize, usize)> = (0..placed.len())
        .flat_map(|a| ((a + 1)..placed.len()).map(move |b| (a, b)))
        .filter(|&(a, b)| {
            let (p, q) = (&placed[a], &placed[b]);
            p.plate == q.plate
                && p.lo[0] - s <= q.hi[0]
                && q.lo[0] - s <= p.hi[0]
                && p.lo[1] - s <= q.hi[1]
                && q.lo[1] - s <= p.hi[1]
        })
        .collect();
    let close: Vec<Violation> = pairs
        .par_iter()
        .filter_map(|&(a, b)| {
            let (p, q) = (&placed[a], &placed[b]);
            let mut best = f64::INFINITY;
            for t in &p.tris {
                for u in &q.tris {
                    best = best.min(triangle_distance(*t, *u));
                }
            }
            let bad = if s > 0.0 {
                best < s - eps
            } else {
                best <= 0.0 && overlap_area_positive(&p.tris, &q.tris)
            };
            bad.then_some(Violation::TooClose {
                a,
                b,
                distance: best,
            })
        })
        .collect();
    out.extend(close);
    out
}

/// For zero spacing, touching is allowed; only a real overlap is a violation.
fn overlap_area_positive(a: &[[P2; 3]], b: &[[P2; 3]]) -> bool {
    let centroid = |t: &[P2; 3]| {
        [
            (t[0][0] + t[1][0] + t[2][0]) / 3.0,
            (t[0][1] + t[1][1] + t[2][1]) / 3.0,
        ]
    };
    a.iter()
        .any(|t| b.iter().any(|u| point_in_tri_strict(u, centroid(t))))
        || b.iter()
            .any(|u| a.iter().any(|t| point_in_tri_strict(t, centroid(u))))
}

fn touches_interior(tris: &[[P2; 3]], poly: &[P2]) -> bool {
    tris.iter().any(|t| {
        let c = [
            (t[0][0] + t[1][0] + t[2][0]) / 3.0,
            (t[0][1] + t[1][1] + t[2][1]) / 3.0,
        ];
        point_in_polygon(poly, c)
    })
}

fn point_in_tri_strict(t: &[P2; 3], p: P2) -> bool {
    let cr = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let (c1, c2, c3) = (cr(t[0], t[1], p), cr(t[1], t[2], p), cr(t[2], t[0], p));
    (c1 > 1e-12 && c2 > 1e-12 && c3 > 1e-12) || (c1 < -1e-12 && c2 < -1e-12 && c3 < -1e-12)
}
