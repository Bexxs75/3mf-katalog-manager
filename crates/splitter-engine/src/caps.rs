//! Preserve kernel face tags, measuring final connected regions after all cuts.
use crate::geometry::Piece;
use splitter_kernel::{CutTree, FaceTag};
use splitter_mesh::math::{cross, length, sub};
use splitter_protocol::{CapInfo, CapPair};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn regions(piece: &splitter_kernel::Piece, tree: &CutTree, leaf: usize) -> Vec<CapInfo> {
    regions_with(piece, leaf, |number| {
        tree.face(number).expect("tree face").cut
    })
    .into_iter()
    .map(|(_, cap)| cap)
    .collect()
}

pub(crate) fn regions_with(
    piece: &splitter_kernel::Piece,
    leaf: usize,
    cut_for: impl Fn(u32) -> usize,
) -> Vec<(u32, CapInfo)> {
    let mut edges = BTreeMap::<(FaceTag, u32, u32), Vec<usize>>::new();
    let mut remaining = BTreeSet::new();
    for (i, &tag) in piece.faces.iter().enumerate() {
        if tag.cap_number().is_none() {
            continue;
        }
        remaining.insert(i);
        let t = piece.mesh.triangles[i];
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            edges.entry((tag, a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut caps = Vec::new();
    while let Some(seed) = remaining.pop_first() {
        let tag = piece.faces[seed];
        let number = tag.cap_number().expect("numbered cap");
        let mut todo = vec![seed];
        let mut area = 0.0;
        let mut centre = [0.0; 3];
        let mut normal = [0.0; 3];
        while let Some(i) = todo.pop() {
            let t = piece.mesh.triangles[i];
            let [a, b, c] = t.map(|v| piece.mesh.positions[v as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let weight = length(n) * 0.5;
            area += weight;
            for k in 0..3 {
                centre[k] += weight * (a[k] + b[k] + c[k]) / 3.0;
                normal[k] += n[k];
            }
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                for &next in &edges[&(tag, a.min(b), a.max(b))] {
                    if remaining.remove(&next) {
                        todo.push(next);
                    }
                }
            }
        }
        let norm = length(normal);
        if area > 0.0 && norm > 0.0 {
            caps.push((
                number,
                CapInfo {
                    cap_id: format!("leaf-{leaf}:face-{}:region-{}", number, caps.len()),
                    plane: cut_for(number),
                    area_mm2: area,
                    centroid: centre.map(|v| v / area),
                    normal: normal.map(|v| v / norm),
                    pair: None,
                },
            ));
        }
    }
    caps
}

pub(crate) fn pair(pieces: &mut [Piece]) {
    // Later cuts can split an earlier face. Pair only unique matching final regions,
    // never pick an arbitrary leaf from CutFace::pieces.
    let caps: Vec<_> = pieces
        .iter()
        .enumerate()
        .flat_map(|(p, piece)| {
            piece
                .caps
                .iter()
                .enumerate()
                .map(move |(c, cap)| (p, c, cap.clone()))
        })
        .collect();
    let matches: Vec<Vec<usize>> = caps
        .iter()
        .map(|(p, _, a)| {
            caps.iter()
                .enumerate()
                .filter_map(|(i, (q, _, b))| {
                    let scale = a.area_mm2.sqrt().max(1.0);
                    (*p != *q
                        && a.plane == b.plane
                        && (a.area_mm2 - b.area_mm2).abs() <= 1e-3 * a.area_mm2.max(1.0)
                        && length(sub(a.centroid, b.centroid)) <= 1e-3 * scale
                        && (0..3).map(|k| a.normal[k] * b.normal[k]).sum::<f64>() < -0.999999)
                        .then_some(i)
                })
                .collect()
        })
        .collect();
    for (i, (p, c, _)) in caps.iter().enumerate() {
        if let [j] = matches[i].as_slice() {
            if matches[*j] == [i] {
                let (q, _, other) = &caps[*j];
                pieces[*p].caps[*c].pair = Some(CapPair {
                    part_id: pieces[*q].part_id.clone(),
                    cap_id: other.cap_id.clone(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(id: &str, area: f64, x: f64, normal: f64) -> Piece {
        Piece {
            part_id: id.into(),
            mesh: Default::default(),
            sides: vec![],
            caps: vec![CapInfo {
                cap_id: id.into(),
                plane: 0,
                area_mm2: area,
                centroid: [x, 0.0, 0.0],
                normal: [0.0, 0.0, normal],
                pair: None,
            }],
        }
    }

    #[test]
    fn pairs_rounded_caps_only_when_mutually_unique() {
        let mut pieces = [
            piece("a", 518.381, 0.0, 1.0),
            piece("b", 518.487, 0.01, -1.0),
        ];
        pair(&mut pieces);
        assert!(pieces.iter().all(|p| p.caps[0].pair.is_some()));

        let mut nearby = [piece("a", 100.0, 0.0, 1.0), piece("b", 100.0, 0.011, -1.0)];
        pair(&mut nearby);
        assert!(nearby.iter().all(|p| p.caps[0].pair.is_none()));

        let mut ambiguous = [
            piece("a", 100.0, 0.0, 1.0),
            piece("b", 100.0, 0.0, -1.0),
            piece("c", 100.0, 0.005, -1.0),
        ];
        pair(&mut ambiguous);
        assert!(ambiguous.iter().all(|p| p.caps[0].pair.is_none()));
    }
}
