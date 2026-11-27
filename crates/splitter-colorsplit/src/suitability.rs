//! Is this model worth splitting by colour? Figures and a traffic-light rating.
//!
//! Splitting pays off for models with a few large colour areas. Fine detail, lettering and
//! brush crumbs give many tiny parts that cannot be printed or glued. The thresholds are
//! rules of thumb (see the README for the figures of real projects they were set against).

use splitter_mesh::math::dist;
use splitter_mesh::{Mesh, Topology};

use crate::islands::Islands;
use crate::NONE;

#[derive(Debug, Clone, PartialEq)]
pub struct SuitabilityConfig {
    /// Islands below this area (mm²) are too small to handle as a part.
    pub small_island_area: f64,
    /// More islands than this: yellow / red.
    pub islands_yellow: usize,
    pub islands_red: usize,
    /// Share of small islands (by number, among at least `min_islands_for_share`): yellow / red.
    pub small_share_yellow: f64,
    pub small_share_red: f64,
    pub min_islands_for_share: usize,
    /// Share of the surface that was recoloured as crumbs or is covered by small islands.
    pub detail_area_yellow: f64,
    /// Border length over the square root of the surface area: yellow / red.
    pub border_ratio_yellow: f64,
    pub border_ratio_red: f64,
    /// Jaggedness (0 = smooth borders): yellow.
    pub jagged_yellow: f64,
}

impl Default for SuitabilityConfig {
    fn default() -> Self {
        Self {
            small_island_area: 25.0,
            islands_yellow: 30,
            islands_red: 150,
            small_share_yellow: 0.3,
            small_share_red: 0.6,
            min_islands_for_share: 8,
            detail_area_yellow: 0.05,
            border_ratio_yellow: 12.0,
            border_ratio_red: 40.0,
            jagged_yellow: 0.08,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SuitabilityMetrics {
    pub colors: usize,
    /// Islands after crumb merging.
    pub islands: usize,
    /// Islands before crumb merging.
    pub raw_islands: usize,
    /// Crumbs before merging and their share of the raw islands.
    pub crumbs: usize,
    pub crumb_share: f64,
    /// Share of the surface that changed colour by crumb merging.
    pub merged_area_share: f64,
    /// Islands (after merging) below `small_island_area`, their share by number and by area.
    pub small_islands: usize,
    pub small_island_share: f64,
    pub small_island_area_share: f64,
    /// Total length of the colour borders in mm.
    pub border_length: f64,
    pub total_area: f64,
    /// Border length per surface area in 1/mm.
    pub border_per_area: f64,
    /// Border length over the square root of the surface area (no unit; about 1.8 for a
    /// sphere painted in two halves).
    pub border_ratio: f64,
    /// 0 for straight or smoothly curved borders; a border that follows a triangle
    /// staircase is around 0.13, right-angled steps 0.29.
    pub jaggedness: f64,
    /// Area share of the smallest colour.
    pub smallest_color_share: f64,
    pub open_edges: usize,
    pub non_manifold_edges: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rating {
    /// Few large areas: well suited.
    Green,
    /// Possible, with drawbacks (see the reasons).
    Yellow,
    /// Not advisable.
    Red,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// Only one colour: nothing to split.
    SingleColor,
    /// The mesh has open or non-manifold edges; those pieces are passed through unsplit
    /// until the mesh is repaired.
    NotClosed {
        open_edges: usize,
        non_manifold_edges: usize,
    },
    ManyIslands {
        islands: usize,
        rating: Rating,
    },
    /// Many of the areas are too small to print and glue (fine detail, lettering).
    SmallIslands {
        count: usize,
        share: f64,
        rating: Rating,
    },
    /// A noticeable part of the surface is detail that gets lost or merged.
    DetailArea {
        share: f64,
    },
    /// Long borders for the size of the model: the colours are finely interwoven.
    LongBorders {
        ratio: f64,
        rating: Rating,
    },
    /// The borders follow the brush staircase; cut faces get ragged edges. Smoothing the
    /// border first helps.
    JaggedBorders {
        jaggedness: f64,
    },
    /// Many brush crumbs were merged into their surroundings (harmless, for information).
    CrumbsMerged {
        count: usize,
    },
}

impl Reason {
    pub fn rating(&self) -> Rating {
        match self {
            Reason::SingleColor => Rating::Red,
            Reason::NotClosed { .. } | Reason::DetailArea { .. } | Reason::JaggedBorders { .. } => {
                Rating::Yellow
            }
            Reason::ManyIslands { rating, .. }
            | Reason::SmallIslands { rating, .. }
            | Reason::LongBorders { rating, .. } => *rating,
            Reason::CrumbsMerged { .. } => Rating::Green,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suitability {
    pub metrics: SuitabilityMetrics,
    pub rating: Rating,
    /// Why, worst first.
    pub reasons: Vec<Reason>,
}

/// Jaggedness of the colour borders: at every border vertex where exactly two border edges
/// meet, compare the way along the two edges with the straight line between their far ends.
fn jaggedness(mesh: &Mesh, topo: &Topology, island_of: &[u32]) -> f64 {
    let nv = mesh.positions.len();
    // Up to two border neighbours per vertex and the number of border edges there.
    let mut nb = vec![[NONE; 2]; nv];
    let mut deg = vec![0u32; nv];
    for (e, ends) in topo.edges().iter().enumerate() {
        let hs = topo.edge_half_edges(e as u32);
        if hs.len() != 2 || island_of[(hs[0] / 3) as usize] == island_of[(hs[1] / 3) as usize] {
            continue;
        }
        for (a, b) in [(ends[0], ends[1]), (ends[1], ends[0])] {
            let d = deg[a as usize] as usize;
            if d < 2 {
                nb[a as usize][d] = b;
            }
            deg[a as usize] += 1;
        }
    }
    let (mut path, mut chord) = (0.0, 0.0);
    for v in 0..nv {
        if deg[v] != 2 {
            continue;
        }
        let (p, q) = (
            mesh.positions[nb[v][0] as usize],
            mesh.positions[nb[v][1] as usize],
        );
        path += dist(p, mesh.positions[v]) + dist(mesh.positions[v], q);
        chord += dist(p, q);
    }
    if path > 0.0 {
        (1.0 - chord / path).max(0.0)
    } else {
        0.0
    }
}

/// Rates `mesh` with the islands found by [`crate::find_islands`].
pub fn assess(mesh: &Mesh, islands: &Islands, cfg: &SuitabilityConfig) -> Suitability {
    let topo = Topology::build(mesh);
    let summary = islands.color_summary();
    let total = islands.total_area.max(f64::MIN_POSITIVE);
    let small: Vec<_> = islands
        .islands
        .iter()
        .filter(|i| i.area < cfg.small_island_area)
        .collect();
    let n = islands.islands.len();
    let m = SuitabilityMetrics {
        colors: summary.len(),
        islands: n,
        raw_islands: islands.raw_island_count,
        crumbs: islands.raw_crumb_count,
        crumb_share: islands.raw_crumb_count as f64 / islands.raw_island_count.max(1) as f64,
        merged_area_share: islands.merged_area / total,
        small_islands: small.len(),
        small_island_share: small.len() as f64 / n.max(1) as f64,
        small_island_area_share: small.iter().map(|i| i.area).sum::<f64>() / total,
        border_length: islands.border_length,
        total_area: islands.total_area,
        border_per_area: islands.border_length / total,
        border_ratio: islands.border_length / total.sqrt(),
        jaggedness: jaggedness(mesh, &topo, &islands.island_of),
        smallest_color_share: summary
            .iter()
            .map(|s| s.1 / total)
            .fold(f64::INFINITY, f64::min)
            .min(1.0),
        open_edges: islands.open_edges,
        non_manifold_edges: islands.non_manifold_edges,
    };
    let mut reasons = Vec::new();
    if m.colors < 2 {
        reasons.push(Reason::SingleColor);
    } else {
        if m.open_edges + m.non_manifold_edges > 0 {
            reasons.push(Reason::NotClosed {
                open_edges: m.open_edges,
                non_manifold_edges: m.non_manifold_edges,
            });
        }
        if n > cfg.islands_yellow {
            reasons.push(Reason::ManyIslands {
                islands: n,
                rating: if n > cfg.islands_red {
                    Rating::Red
                } else {
                    Rating::Yellow
                },
            });
        }
        if n >= cfg.min_islands_for_share && m.small_island_share > cfg.small_share_yellow {
            reasons.push(Reason::SmallIslands {
                count: m.small_islands,
                share: m.small_island_share,
                rating: if m.small_island_share > cfg.small_share_red {
                    Rating::Red
                } else {
                    Rating::Yellow
                },
            });
        }
        let detail = m.merged_area_share + m.small_island_area_share;
        if detail > cfg.detail_area_yellow {
            reasons.push(Reason::DetailArea { share: detail });
        }
        if m.border_ratio > cfg.border_ratio_yellow {
            reasons.push(Reason::LongBorders {
                ratio: m.border_ratio,
                rating: if m.border_ratio > cfg.border_ratio_red {
                    Rating::Red
                } else {
                    Rating::Yellow
                },
            });
        }
        if m.jaggedness > cfg.jagged_yellow {
            reasons.push(Reason::JaggedBorders {
                jaggedness: m.jaggedness,
            });
        }
        if islands.merged_crumbs > 0 {
            reasons.push(Reason::CrumbsMerged {
                count: islands.merged_crumbs,
            });
        }
    }
    reasons.sort_by_key(|r| std::cmp::Reverse(r.rating()));
    let rating = reasons
        .iter()
        .map(Reason::rating)
        .max()
        .unwrap_or(Rating::Green);
    Suitability {
        metrics: m,
        rating,
        reasons,
    }
}
