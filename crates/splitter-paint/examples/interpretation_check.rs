//! Evidence that the split geometry is read the right way round.
//!
//! The paint string does not say where a split lies; that follows from the
//! slicer's rules (see `subdivide`). This example re-reads a project under
//! deliberately wrong rules (special side shifted for one-side and two-side
//! splits, child order reversed) and prints for each variant the total length
//! of the paint borders and the number of midpoints. A brush leaves compact
//! areas, so the true reading has by far the shortest border; wrong readings
//! scatter the colours.
//!
//! `cargo run --release --example interpretation_check -- file.3mf`

use splitter_paint::model_text::{scan_objects, PAINT_COLOR};
use splitter_paint::{decode, subdivide, Node};
use std::collections::HashMap;
use std::io::Read;

fn vary(node: &mut Node, shift_one: u8, shift_two: u8, reverse: bool) {
    if let Node::Split { special, children } = node {
        match children.len() {
            2 => *special = (*special + shift_one) % 3,
            3 => *special = (*special + shift_two) % 3,
            _ => {}
        }
        if reverse {
            children.reverse();
        }
        children
            .iter_mut()
            .for_each(|c| vary(c, shift_one, shift_two, reverse));
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("path of a .3mf file");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).expect("open")).expect("zip");
    let entries: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|n| n.into_owned())
        .filter(|n| n.ends_with(".model"))
        .collect();
    let mut meshes = Vec::new();
    for entry in entries {
        let mut xml = String::new();
        archive
            .by_name(&entry)
            .expect("entry")
            .read_to_string(&mut xml)
            .expect("utf-8");
        for object in scan_objects(&xml, PAINT_COLOR) {
            let trees: Vec<Option<Node>> = object
                .paint
                .iter()
                .map(|r| r.clone().and_then(|r| decode(&xml[r]).ok()))
                .collect();
            if trees
                .iter()
                .any(|t| t.as_ref().is_some_and(|t| !t.is_leaf()))
            {
                meshes.push((object.mesh, trees));
            }
        }
    }
    println!("{} subdivided meshes", meshes.len());
    println!("one-side shift, two-side shift, children reversed: border length mm, T-junction leaves, triangles");
    for reverse in [false, true] {
        for shift_one in 0..3 {
            for shift_two in 0..3 {
                let (mut border, mut junctions, mut triangles) = (0.0, 0, 0);
                for (mesh, trees) in &meshes {
                    let mut trees = trees.clone();
                    trees
                        .iter_mut()
                        .flatten()
                        .for_each(|t| vary(t, shift_one, shift_two, reverse));
                    let flat = subdivide(mesh, &trees, true);
                    junctions += flat.t_junction_leaves;
                    triangles += flat.triangles.len();
                    let mut first: HashMap<(u32, u32), u16> = HashMap::new();
                    for (t, state) in flat.triangles.iter().zip(&flat.states) {
                        for k in 0..3 {
                            let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
                            match first.get(&(a, b)) {
                                None => {
                                    first.insert((a, b), *state);
                                }
                                Some(other) if other != state => {
                                    let (p, q) =
                                        (flat.vertices[a as usize], flat.vertices[b as usize]);
                                    border += ((p[0] - q[0]).powi(2)
                                        + (p[1] - q[1]).powi(2)
                                        + (p[2] - q[2]).powi(2))
                                    .sqrt();
                                }
                                Some(_) => {}
                            }
                        }
                    }
                }
                let mark = if !reverse && shift_one == 0 && shift_two == 0 {
                    "  <- as implemented"
                } else {
                    ""
                };
                println!("{shift_one} {shift_two} {reverse:5}: {border:12.1} {junctions:9} {triangles:9}{mark}");
            }
        }
    }
}
