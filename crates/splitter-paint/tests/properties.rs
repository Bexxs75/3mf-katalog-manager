//! Property tests with a small built-in random generator (fixed seeds, so a
//! failure can be repeated).

use splitter_paint::{
    decode, encode, islands, subdivide, triangle_area, FlatMesh, Mesh, Node, State,
};
use std::collections::HashMap;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn random_tree(rng: &mut Rng, depth: usize, states: u64) -> Node {
    if depth == 0 || rng.below(3) == 0 {
        return Node::Leaf(rng.below(states) as State);
    }
    let sides = 1 + rng.below(3) as usize;
    let special = if sides == 3 { 0 } else { rng.below(3) as u8 };
    Node::Split {
        special,
        children: (0..=sides)
            .map(|_| random_tree(rng, depth - 1, states))
            .collect(),
    }
}

/// Octahedron with unequal axes, every face split into `4^level` triangles.
fn closed_mesh(level: usize) -> Mesh {
    let axis = |i: usize, sign: f64| {
        let mut v = [0.0; 3];
        v[i] = sign * [10.0, 14.0, 23.0][i];
        v
    };
    let vertices = vec![
        axis(0, 1.0),
        axis(0, -1.0),
        axis(1, 1.0),
        axis(1, -1.0),
        axis(2, 1.0),
        axis(2, -1.0),
    ];
    let mut triangles = Vec::new();
    for sx in 0..2u32 {
        for sy in 0..2u32 {
            for sz in 0..2u32 {
                let (x, y, z) = (sx, 2 + sy, 4 + sz);
                triangles.push(if (sx + sy + sz) % 2 == 0 {
                    [x, y, z]
                } else {
                    [x, z, y]
                });
            }
        }
    }
    let mut mesh = Mesh {
        vertices,
        triangles,
    };
    for _ in 0..level {
        let quarters = Node::Split {
            special: 0,
            children: vec![Node::Leaf(0); 4],
        };
        let flat = subdivide(&mesh, &vec![Some(quarters); mesh.triangles.len()], false);
        mesh = Mesh {
            vertices: flat.vertices,
            triangles: flat.triangles,
        };
    }
    mesh
}

fn area(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> f64 {
    triangles.iter().map(|t| triangle_area(vertices, *t)).sum()
}

fn volume(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> f64 {
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| vertices[v as usize]);
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

/// Every edge is used once in each direction.
fn is_watertight(triangles: &[[u32; 3]]) -> bool {
    let mut directed: HashMap<(u32, u32), u32> = HashMap::new();
    for t in triangles {
        for k in 0..3 {
            *directed.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    directed
        .iter()
        .all(|((a, b), n)| *n == 1 && directed.get(&(*b, *a)) == Some(&1))
}

fn close_to(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

#[test]
fn the_test_mesh_is_closed_and_faces_outwards() {
    let mesh = closed_mesh(2);
    assert_eq!(mesh.triangles.len(), 8 * 16);
    assert!(is_watertight(&mesh.triangles));
    assert!(close_to(
        volume(&mesh.vertices, &mesh.triangles),
        4.0 / 3.0 * 10.0 * 14.0 * 23.0
    ));
}

#[test]
fn random_trees_survive_encoding() {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    for round in 0..20_000 {
        let tree = random_tree(&mut rng, 1 + round % 7, 1 + [2, 5, 17, 40, 120][round % 5]);
        let code = encode(&tree);
        assert_eq!(decode(&code).as_ref(), Ok(&tree), "{code}");
        assert_eq!(
            decode(&code.to_ascii_lowercase()).as_ref(),
            Ok(&tree),
            "{code}"
        );
        let shares: f64 = tree.area_shares().iter().map(|(_, share)| share).sum();
        assert!(close_to(shares, 1.0), "{code}");
    }
}

#[test]
fn random_digits_decode_to_what_encodes_back_or_fail() {
    let mut rng = Rng(42);
    let mut decoded = 0;
    for _ in 0..200_000 {
        let length = 1 + rng.below(12) as usize;
        let code: String = (0..length)
            .map(|_| char::from(b"0123456789ABCDEF"[rng.below(16) as usize]))
            .collect();
        if let Ok(tree) = decode(&code) {
            decoded += 1;
            assert_eq!(encode(&tree), code);
        }
    }
    // The test is void if nearly nothing decodes.
    assert!(decoded > 2_000, "{decoded}");
}

#[test]
fn each_split_kind_cuts_at_the_documented_corners() {
    let mesh = Mesh {
        vertices: vec![[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [0.0, 8.0, 0.0]],
        triangles: vec![[0, 1, 2]],
    };
    let leaves = |n: u16| (1..=n).map(Node::Leaf).collect::<Vec<_>>();
    let run = |special: u8, n: u16| {
        subdivide(
            &mesh,
            &[Some(Node::Split {
                special,
                children: leaves(n),
            })],
            true,
        )
    };
    let position = |flat: &FlatMesh, t: usize| flat.triangles[t].map(|v| flat.vertices[v as usize]);

    // One side, special corner 1: the side opposite corner 1 is cut.
    let flat = run(1, 2);
    assert_eq!(flat.states, vec![1, 2]);
    assert_eq!(
        position(&flat, 0),
        [[8.0, 0.0, 0.0], [0.0, 8.0, 0.0], [0.0, 4.0, 0.0]]
    );
    assert_eq!(
        position(&flat, 1),
        [[0.0, 4.0, 0.0], [0.0, 0.0, 0.0], [8.0, 0.0, 0.0]]
    );

    // Two sides, special corner 2: both sides at corner 2 are cut.
    let flat = run(2, 3);
    assert_eq!(flat.states, vec![1, 2, 3]);
    assert_eq!(
        position(&flat, 0),
        [[0.0, 8.0, 0.0], [0.0, 4.0, 0.0], [4.0, 4.0, 0.0]]
    );
    assert_eq!(
        position(&flat, 1),
        [[0.0, 4.0, 0.0], [0.0, 0.0, 0.0], [4.0, 4.0, 0.0]]
    );
    assert_eq!(
        position(&flat, 2),
        [[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [4.0, 4.0, 0.0]]
    );

    // Three sides: three corner triangles, then the middle one.
    let flat = run(0, 4);
    assert_eq!(flat.states, vec![1, 2, 3, 4]);
    assert_eq!(
        position(&flat, 0),
        [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]]
    );
    assert_eq!(
        position(&flat, 3),
        [[4.0, 0.0, 0.0], [4.0, 4.0, 0.0], [0.0, 4.0, 0.0]]
    );
    assert_eq!(flat.source, vec![0; 4]);
    assert_eq!(flat.t_junction_leaves, 0);
}

#[test]
fn random_paint_on_a_closed_mesh_stays_closed_and_keeps_its_areas() {
    let mesh = closed_mesh(1);
    let (mesh_area, mesh_volume) = (
        area(&mesh.vertices, &mesh.triangles),
        volume(&mesh.vertices, &mesh.triangles),
    );
    let mut rng = Rng(7);
    let mut with_junctions = 0;
    for round in 0..300 {
        let paint: Vec<Option<Node>> = mesh
            .triangles
            .iter()
            .map(|_| {
                if rng.below(4) == 0 {
                    None
                } else {
                    Some(random_tree(&mut rng, 1 + round % 5, 6))
                }
            })
            .collect();
        let flat = subdivide(&mesh, &paint, true);
        assert!(is_watertight(&flat.triangles), "round {round}");
        assert!(
            close_to(area(&flat.vertices, &flat.triangles), mesh_area),
            "round {round}"
        );
        assert!(
            close_to(volume(&flat.vertices, &flat.triangles), mesh_volume),
            "round {round}"
        );
        assert_eq!(flat.states.len(), flat.triangles.len());
        assert_eq!(flat.source.len(), flat.triangles.len());
        assert_eq!(&flat.vertices[..mesh.vertices.len()], &mesh.vertices[..]);

        // Area per state: the tree's shares against the real triangles.
        let mut expected: HashMap<State, f64> = HashMap::new();
        for (i, t) in mesh.triangles.iter().enumerate() {
            let whole = triangle_area(&mesh.vertices, *t);
            match &paint[i] {
                None => *expected.entry(0).or_default() += whole,
                Some(tree) => tree.area_shares().iter().for_each(|(state, share)| {
                    *expected.entry(*state).or_default() += whole * share
                }),
            }
        }
        for (state, got) in flat.area_by_state() {
            assert!(
                close_to(got, expected[&state]),
                "round {round} state {state}"
            );
        }
        // Every piece lies in the triangle it came from: areas per source add up.
        let mut per_source = vec![0.0; mesh.triangles.len()];
        for (t, source) in flat.triangles.iter().zip(&flat.source) {
            per_source[*source as usize] += triangle_area(&flat.vertices, *t);
        }
        for (i, t) in mesh.triangles.iter().enumerate() {
            assert!(
                close_to(per_source[i], triangle_area(&mesh.vertices, *t)),
                "round {round} triangle {i}"
            );
        }

        // Without the extra splits the pieces are the tree leaves; random
        // trees do not match their neighbours, so the mesh usually gapes.
        let raw = subdivide(&mesh, &paint, false);
        let leaves: usize = paint
            .iter()
            .map(|p| p.as_ref().map_or(1, Node::leaf_count))
            .sum();
        assert_eq!(raw.triangles.len(), leaves);
        assert!(flat.triangles.len() >= leaves);
        assert_eq!(
            flat.t_junction_leaves == 0,
            is_watertight(&raw.triangles),
            "round {round}"
        );
        with_junctions += usize::from(flat.t_junction_leaves > 0);

        check_islands(&flat, mesh_area);
    }
    assert!(with_junctions > 250, "{with_junctions}");
}

/// Islands are exactly the classes of "same state across a shared edge".
fn check_islands(flat: &FlatMesh, mesh_area: f64) {
    let grouped = islands(flat);
    assert_eq!(grouped.island_of.len(), flat.triangles.len());
    assert_eq!((grouped.open_edges, grouped.non_manifold_edges), (0, 0));
    let total: f64 = grouped.islands.iter().map(|i| i.area).sum();
    assert!(close_to(total, mesh_area));
    assert_eq!(
        grouped.islands.iter().map(|i| i.triangles).sum::<usize>(),
        flat.triangles.len()
    );
    for (t, island) in grouped.island_of.iter().enumerate() {
        assert_eq!(grouped.islands[*island as usize].state, flat.states[t]);
    }
    // Neighbours of one state share their island; flood fill finds no more
    // islands than reported.
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in flat.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut borders = 0;
    for pair in by_edge.values() {
        assert_eq!(pair.len(), 2);
        if flat.states[pair[0]] == flat.states[pair[1]] {
            assert_eq!(grouped.island_of[pair[0]], grouped.island_of[pair[1]]);
        } else {
            borders += 1;
        }
    }
    assert_eq!(grouped.border_edges, borders);
    let mut seen = vec![false; flat.triangles.len()];
    let mut components = 0;
    for start in 0..flat.triangles.len() {
        if seen[start] {
            continue;
        }
        components += 1;
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let t = flat.triangles[i];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                for other in &by_edge[&(a.min(b), a.max(b))] {
                    if !seen[*other] && flat.states[*other] == flat.states[i] {
                        seen[*other] = true;
                        stack.push(*other);
                    }
                }
            }
        }
    }
    assert_eq!(grouped.islands.len(), components);
}

#[test]
fn matching_splits_need_no_extra_cuts() {
    let mesh = closed_mesh(1);
    let quarters = |depth: usize| {
        let mut node = Node::Leaf(1);
        for _ in 0..depth {
            node = Node::Split {
                special: 0,
                children: vec![node; 4],
            };
        }
        node
    };
    let flat = subdivide(&mesh, &vec![Some(quarters(3)); mesh.triangles.len()], true);
    assert_eq!(flat.t_junction_leaves, 0);
    assert_eq!(flat.triangles.len(), mesh.triangles.len() * 64);
    assert!(is_watertight(&flat.triangles));
    assert_eq!(islands(&flat).islands.len(), 1);
}

#[test]
fn islands_need_a_shared_edge() {
    // Octahedron faces in the order of `closed_mesh`: index = 4*sx + 2*sy + sz
    // with 0 for the positive half-axis.
    let mesh = closed_mesh(0);
    let paint = |painted: &[usize]| -> Vec<Option<Node>> {
        (0..8)
            .map(|i| painted.contains(&i).then_some(Node::Leaf(1)))
            .collect()
    };
    let count = |painted: &[usize]| {
        let grouped = islands(&subdivide(&mesh, &paint(painted), true));
        (
            grouped.islands.iter().filter(|i| i.state == 1).count(),
            grouped.islands.iter().filter(|i| i.state == 0).count(),
        )
    };
    assert_eq!(count(&[]), (0, 1));
    assert_eq!(count(&[0, 1, 2, 3, 4, 5, 6, 7]), (1, 0));
    // The four faces around +x share edges.
    assert_eq!(count(&[0, 1, 2, 3]), (1, 1));
    // +++ and --- share nothing; the six faces between them stay connected.
    assert_eq!(count(&[0, 7]), (2, 1));
    // +++ and --+ touch in the +z corner only.
    assert_eq!(count(&[0, 6]), (2, 1));
    // The four faces around +z form one cap, the other four the other.
    assert_eq!(count(&[0, 2, 4, 6]), (1, 1));
}

#[test]
fn simplifying_and_renumbering_keep_the_painted_areas() {
    let mesh = closed_mesh(1);
    let mut rng = Rng(99);
    for _ in 0..100 {
        // Two states make uniform splits likely.
        let mut paint: Vec<Option<Node>> = mesh
            .triangles
            .iter()
            .map(|_| Some(random_tree(&mut rng, 4, 2)))
            .collect();
        let before = subdivide(&mesh, &paint, true);
        paint.iter_mut().flatten().for_each(Node::simplify);
        let after = subdivide(&mesh, &paint, true);
        assert!(after.triangles.len() <= before.triangles.len());
        assert!(is_watertight(&after.triangles));
        for ((s1, a1), (s2, a2)) in before
            .area_by_state()
            .into_iter()
            .zip(after.area_by_state())
        {
            assert!(s1 == s2 && close_to(a1, a2));
        }
        assert_eq!(
            islands(&before).islands.len(),
            islands(&after).islands.len()
        );

        paint
            .iter_mut()
            .flatten()
            .for_each(|tree| tree.map_states(&|s| s + 3));
        let moved = subdivide(&mesh, &paint, true);
        assert_eq!(moved.triangles, after.triangles);
        assert!(moved
            .states
            .iter()
            .zip(&after.states)
            .all(|(m, a)| *m == a + 3));
        // Leaf-only paint of the subdivided mesh is an equal description.
        for state in &moved.states {
            assert_eq!(decode(&encode(&Node::Leaf(*state))), Ok(Node::Leaf(*state)));
        }
    }
}

#[test]
fn welding_joins_equal_positions() {
    let mut mesh = Mesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, -0.0],
            [1.0, 1.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [3, 5, 4], [3, 6, 4]],
    };
    assert_eq!(mesh.weld(), 3);
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.triangles, vec![[0, 1, 2], [1, 3, 2], [1, 3, 2]]);
}

#[test]
fn run4_nonmanifold_book_stops_at_output_budget() {
    fn edge_tree(depth: usize, special: u8) -> Node {
        if depth == 0 { return Node::Leaf(1); }
        Node::Split { special, children: vec![edge_tree(depth - 1, 0), edge_tree(depth - 1, 2)] }
    }
    let mut mesh = Mesh { vertices: vec![[0., 0., 0.], [1., 0., 0.]], triangles: Vec::new() };
    for i in 0..200 {
        mesh.vertices.push([0., 1., i as f64]);
        mesh.triangles.push([i + 2, 0, 1]);
    }
    let paint = vec![Some(edge_tree(8, 0))];
    let full = subdivide(&mesh, &paint, true);
    assert_eq!(full.triangles.len(), 51_200);
    assert!(splitter_paint::subdivide::subdivide_limited(&mesh, &paint, true, 10_000).is_none());
    assert!(splitter_paint::subdivide::subdivide_limited(&mesh, &paint, false, 454).is_none());
    assert_eq!(splitter_paint::subdivide::subdivide_limited(&mesh, &paint, true, 51_200).unwrap(), full);
}
