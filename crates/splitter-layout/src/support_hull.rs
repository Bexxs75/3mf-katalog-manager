//! Supporting planes of the convex hull, including planes between disconnected surface patches.

use crate::math::{add, cross, dot, norm, normalize, scale3, sub, Vec3};
use std::collections::BTreeMap;

struct Face {
    vertices: [usize; 3],
    normal: Vec3,
    outside: Vec<usize>,
}

impl Face {
    fn new(mut vertices: [usize; 3], points: &[Vec3], inside: Vec3) -> Option<Self> {
        let [a, b, c] = vertices.map(|i| points[i]);
        let mut normal = normalize(cross(sub(b, a), sub(c, a)))?;
        if dot(normal, sub(inside, a)) > 0.0 {
            vertices.swap(1, 2);
            normal = scale3(normal, -1.0);
        }
        Some(Self {
            vertices,
            normal,
            outside: Vec::new(),
        })
    }

    fn distance(&self, points: &[Vec3], p: Vec3) -> f64 {
        dot(self.normal, sub(p, points[self.vertices[0]]))
    }
}

/// Quickhull: each outside point belongs to one visible face. Only points of removed faces
/// need reassignment when the hull grows. Coplanar/degenerate inputs have no 3D hull.
/// Evaluate at most `limit` distinct directions, largest hull triangles first, to bound the
/// subsequent full-mesh contact scans on finely tessellated curved models.
pub(crate) fn normals(points: &[Vec3], limit: usize) -> Vec<Vec3> {
    if limit == 0 || points.len() < 4 || points.iter().flatten().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    let a = (0..points.len())
        .min_by(|&a, &b| points[a][0].total_cmp(&points[b][0]))
        .unwrap();
    let farthest = |distance: &dyn Fn(Vec3) -> f64| {
        (0..points.len())
            .max_by(|&a, &b| distance(points[a]).total_cmp(&distance(points[b])))
            .unwrap()
    };
    let b = farthest(&|p| norm(sub(p, points[a])));
    let extent = norm(sub(points[b], points[a]));
    let eps = extent * 1e-10;
    let Some(line) = normalize(sub(points[b], points[a])) else {
        return Vec::new();
    };
    let c = farthest(&|p| norm(cross(line, sub(p, points[a]))));
    if norm(cross(line, sub(points[c], points[a]))) <= eps {
        return Vec::new();
    }
    let Some(plane) = normalize(cross(line, sub(points[c], points[a]))) else {
        return Vec::new();
    };
    let d = farthest(&|p| dot(plane, sub(p, points[a])).abs());
    if dot(plane, sub(points[d], points[a])).abs() <= eps {
        return Vec::new();
    }
    let inside = add(
        points[a],
        scale3(
            add(
                add(sub(points[b], points[a]), sub(points[c], points[a])),
                sub(points[d], points[a]),
            ),
            0.25,
        ),
    );
    let mut faces: Vec<Face> = [[a, b, c], [a, d, b], [a, c, d], [b, d, c]]
        .into_iter()
        .filter_map(|v| Face::new(v, points, inside))
        .collect();
    let assign = |faces: &mut [Face], indices: Vec<usize>| {
        for i in indices {
            if let Some(face) = faces
                .iter_mut()
                .find(|f| f.distance(points, points[i]) > eps)
            {
                face.outside.push(i);
            }
        }
    };
    assign(&mut faces, (0..points.len()).collect());
    while let Some(face) = faces.iter().find(|f| !f.outside.is_empty()) {
        let eye = *face
            .outside
            .iter()
            .max_by(|&&a, &&b| {
                face.distance(points, points[a])
                    .total_cmp(&face.distance(points, points[b]))
            })
            .unwrap();
        let mut horizon = BTreeMap::new();
        let mut orphaned = Vec::new();
        faces.retain_mut(|f| {
            if f.distance(points, points[eye]) <= eps {
                return true;
            }
            for k in 0..3 {
                let (a, b) = (f.vertices[k], f.vertices[(k + 1) % 3]);
                let key = (a.min(b), a.max(b));
                if horizon.remove(&key).is_none() {
                    horizon.insert(key, (a, b));
                }
            }
            orphaned.append(&mut f.outside);
            false
        });
        let mut added: Vec<Face> = horizon
            .values()
            .filter_map(|&(a, b)| Face::new([a, b, eye], points, inside))
            .collect();
        orphaned.retain(|&i| i != eye);
        assign(&mut added, orphaned);
        faces.extend(added);
    }
    let mut planes: Vec<_> = faces
        .iter()
        .map(|f| {
            let [a, b, c] = f.vertices.map(|i| points[i]);
            (norm(cross(sub(b, a), sub(c, a))), f.normal)
        })
        .collect();
    planes.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1[0].total_cmp(&b.1[0]))
            .then(a.1[1].total_cmp(&b.1[1]))
            .then(a.1[2].total_cmp(&b.1[2]))
    });
    let mut normals: Vec<Vec3> = Vec::new();
    for (_, normal) in planes {
        // Do not average nearby normals: a fraction of a degree can move a shell's contacts.
        if !normals.iter().any(|&n| dot(n, normal) > 1.0 - 1e-12) {
            normals.push(normal);
            if normals.len() == limit {
                break;
            }
        }
    }
    normals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_with_duplicates_and_interior_points_has_six_supporting_planes() {
        let mut points =
            crate::testshapes::cuboid([100.0, -50.0, 3.0], [20.0, 30.0, 40.0]).positions;
        points.extend(points.clone());
        points.push([110.0, -35.0, 23.0]);
        let result = normals(&points, 48);
        assert_eq!(result.len(), 6);
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                assert!(result.iter().any(|n| (n[axis] - sign).abs() < 1e-12));
            }
        }
        assert_eq!(result, normals(&points, 48));
        assert_eq!(normals(&points, 3).len(), 3);
    }

    #[test]
    fn degenerate_and_nonfinite_clouds_have_no_hull() {
        for points in [
            vec![],
            vec![[1.0; 3]; 4],
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
            vec![[f64::NAN; 3]; 4],
        ] {
            assert!(normals(&points, 48).is_empty());
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::test_runner::Config::with_cases(32))]
        #[test]
        fn small_cloud_matches_exhaustive_support_planes(
            points in proptest::collection::vec((-100.0f64..100.0, -100.0f64..100.0, -100.0f64..100.0), 4..16)
        ) {
            let points: Vec<_> = points.into_iter().map(|(x,y,z)| [x,y,z]).collect();
            let actual = normals(&points, usize::MAX);
            let mut expected = Vec::new();
            // Independent oracle: every supporting plane contains three input points.
            for a in 0..points.len() {
                for b in a+1..points.len() {
                    for c in b+1..points.len() {
                        if let Some(n) = normalize(cross(sub(points[b], points[a]), sub(points[c], points[a]))) {
                            for n in [n, scale3(n,-1.0)] {
                                if points.iter().all(|&p| dot(n,sub(p,points[a])) <= 1e-8) {
                                    expected.push(n);
                                }
                            }
                        }
                    }
                }
            }
            for (from,to) in [(&expected,&actual), (&actual,&expected)] {
                for &n in from {
                    proptest::prop_assert!(to.iter().any(|&m| dot(n,m) > 1.0-1e-8));
                }
            }
        }
    }
}
