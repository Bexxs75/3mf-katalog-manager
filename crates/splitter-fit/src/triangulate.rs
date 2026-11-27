//! Ear clipping for simple polygons without holes (counter-clockwise input).
//! Used by the reference slicer for caps and by the test models for extrusion caps.

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Is `p` inside or on the boundary of triangle `abc` (CCW)?
fn in_tri(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2], eps: f64) -> bool {
    cross(a, b, p) >= -eps && cross(b, c, p) >= -eps && cross(c, a, p) >= -eps
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriangulateError;

/// Triangulates the simple CCW polygon `pts`; returns index triples (CCW).
/// Collinear vertices are kept (they are shared with neighbouring geometry) and end up in
/// zero-area-free fans where possible; as a last resort a collinear vertex is clipped as a
/// degenerate ear so the result stays edge-consistent.
pub fn ear_clip(pts: &[[f64; 2]]) -> Result<Vec<[u32; 3]>, TriangulateError> {
    let n = pts.len();
    if n < 3 {
        return Err(TriangulateError);
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in pts {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let ext = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-300);
    let eps = ext * ext * 1e-14;
    let mut prev: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut alive = vec![true; n];
    let mut remaining = n;
    let mut out = Vec::with_capacity(n - 2);
    let reflex =
        |i: usize, prev: &[usize], next: &[usize]| cross(pts[prev[i]], pts[i], pts[next[i]]) <= eps;
    let mut is_reflex: Vec<bool> = (0..n).map(|i| reflex(i, &prev, &next)).collect();
    let mut reflex_list: Vec<usize> = (0..n).filter(|&i| is_reflex[i]).collect();
    let mut cur = 0usize;
    let mut since_clip = 0usize;
    let mut allow_degenerate = false;
    while remaining > 3 {
        let (a, b, c) = (prev[cur], cur, next[cur]);
        let convex = cross(pts[a], pts[b], pts[c]) > eps;
        let mut ear = convex;
        if ear {
            reflex_list.retain(|&r| alive[r] && is_reflex[r]);
            for &r in &reflex_list {
                if r == a || r == b || r == c {
                    continue;
                }
                let p = pts[r];
                if p == pts[a] || p == pts[b] || p == pts[c] {
                    continue;
                }
                if in_tri(p, pts[a], pts[b], pts[c], eps) {
                    ear = false;
                    break;
                }
            }
        } else if allow_degenerate && cross(pts[a], pts[b], pts[c]).abs() <= eps {
            ear = true;
        }
        if ear {
            out.push([a as u32, b as u32, c as u32]);
            alive[b] = false;
            next[a] = c;
            prev[c] = a;
            remaining -= 1;
            for v in [a, c] {
                is_reflex[v] = reflex(v, &prev, &next);
            }
            cur = a;
            since_clip = 0;
            allow_degenerate = false;
        } else {
            cur = next[cur];
            since_clip += 1;
            if since_clip > remaining {
                if allow_degenerate {
                    return Err(TriangulateError);
                }
                allow_degenerate = true;
                since_clip = 0;
            }
        }
    }
    let a = (0..n).find(|&i| alive[i]).ok_or(TriangulateError)?;
    out.push([prev[a] as u32, a as u32, next[a] as u32]);
    Ok(out)
}

pub fn signed_area(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1])
        .sum::<f64>()
        * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri_area_sum(pts: &[[f64; 2]], tris: &[[u32; 3]]) -> f64 {
        tris.iter()
            .map(|t| 0.5 * cross(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]))
            .sum()
    }

    #[test]
    fn l_shape_and_collinear_square() {
        let l = [
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let t = ear_clip(&l).unwrap();
        assert_eq!(t.len(), 4);
        assert!((tri_area_sum(&l, &t) - 5.0).abs() < 1e-12);
        assert!(t
            .iter()
            .all(|t| cross(l[t[0] as usize], l[t[1] as usize], l[t[2] as usize]) > 0.0));
        let sq = [
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [2.0, 2.0],
            [1.0, 2.0],
            [0.0, 2.0],
            [0.0, 1.0],
        ];
        let t = ear_clip(&sq).unwrap();
        assert_eq!(t.len(), 6);
        assert!((tri_area_sum(&sq, &t) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn comb_polygon() {
        // Many teeth: stresses reflex handling.
        let mut p = vec![[0.0, 0.0]];
        for i in 0..20 {
            let x = i as f64;
            if i == 0 {
                p.push([0.0, 1.0]);
            }
            p.push([x + 0.5, 5.0]);
            p.push([x + 1.0, 1.0]);
        }
        p.push([20.0, 0.0]);
        p.reverse(); // make CCW
        if signed_area(&p) < 0.0 {
            p.reverse();
        }
        let t = ear_clip(&p).unwrap();
        assert_eq!(t.len(), p.len() - 2);
        assert!((tri_area_sum(&p, &t) - signed_area(&p)).abs() < 1e-9);
    }
}
