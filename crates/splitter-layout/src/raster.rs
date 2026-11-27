//! Bit rasters for footprint packing. A cell `(x, y)` covers the closed square
//! `[ox + x*res, ox + (x+1)*res] x [oy + y*res, oy + (y+1)*res]`. All rasterisation
//! is conservative (a cell is set if the shape touches it), so non-overlap of rasters
//! implies non-overlap of the shapes.

use crate::geom2d::{point_in_polygon, segment_overlaps_box, triangle_overlaps_box, P2};
use rayon::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    wpr: usize,
    bits: Vec<u64>,
}

impl Bitmap {
    pub fn new(w: usize, h: usize) -> Self {
        let wpr = w.div_ceil(64).max(1);
        Self {
            w,
            h,
            wpr,
            bits: vec![0; wpr * h],
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h && (self.bits[y * self.wpr + x / 64] >> (x % 64)) & 1 == 1
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize) {
        if x < self.w && y < self.h {
            self.bits[y * self.wpr + x / 64] |= 1 << (x % 64);
        }
    }

    #[inline]
    pub fn clear(&mut self, x: usize, y: usize) {
        if x < self.w && y < self.h {
            self.bits[y * self.wpr + x / 64] &= !(1 << (x % 64));
        }
    }

    pub fn count(&self) -> usize {
        self.bits.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn or_assign(&mut self, other: &Bitmap) {
        debug_assert_eq!((self.w, self.h), (other.w, other.h));
        for (a, b) in self.bits.iter_mut().zip(&other.bits) {
            *a |= *b;
        }
    }

    fn row(&self, y: usize) -> &[u64] {
        &self.bits[y * self.wpr..(y + 1) * self.wpr]
    }

    /// 64 bits of row `y` starting at column `c` (bits past the width read as 0).
    #[inline]
    fn word_at(&self, y: usize, c: usize) -> u64 {
        let row = self.row(y);
        let (wi, sh) = (c / 64, c % 64);
        let lo = row.get(wi).copied().unwrap_or(0) >> sh;
        if sh == 0 {
            lo
        } else {
            lo | (row.get(wi + 1).copied().unwrap_or(0) << (64 - sh))
        }
    }

    /// End (exclusive) of the run of set cells in row `y` starting at `c`.
    pub(crate) fn run_end(&self, y: usize, mut c: usize) -> usize {
        while c < self.w {
            let w = self.word_at(y, c);
            let ones = w.trailing_ones() as usize;
            c += ones;
            if ones < 64 {
                break;
            }
        }
        c.min(self.w)
    }

    /// Whether `fp` placed with its cell (0,0) at `(x, y)` hits a set cell. Returns
    /// the footprint row and grid column of the first hit. Rows are probed starting
    /// at `hint` (the row that collided last time), which is usually fastest.
    pub(crate) fn collision(
        &self,
        fp: &Bitmap,
        x: usize,
        y: usize,
        hint: usize,
    ) -> Option<(usize, usize)> {
        let rows = fp.h;
        for k in 0..rows {
            let j = (hint + k) % rows;
            let frow = fp.row(j);
            for (wi, &f) in frow.iter().enumerate() {
                if f == 0 {
                    continue;
                }
                let c = x + wi * 64;
                let hit = self.word_at(y + j, c) & f;
                if hit != 0 {
                    return Some((j, c + hit.trailing_zeros() as usize));
                }
            }
        }
        None
    }

    /// ORs `fp` into `self` with its cell (0,0) at `(x, y)` (clipped).
    pub(crate) fn stamp(&mut self, fp: &Bitmap, x: usize, y: usize) {
        for j in 0..fp.h {
            if y + j >= self.h {
                break;
            }
            for (wi, &f) in fp.row(j).iter().enumerate() {
                if f == 0 {
                    continue;
                }
                let c = x + wi * 64;
                let (gi, sh) = (c / 64, c % 64);
                let base = (y + j) * self.wpr;
                if gi < self.wpr {
                    self.bits[base + gi] |= f << sh;
                }
                if sh > 0 && gi + 1 < self.wpr {
                    self.bits[base + gi + 1] |= f >> (64 - sh);
                }
            }
        }
        self.clear_padding();
    }

    fn clear_padding(&mut self) {
        let extra = self.wpr * 64 - self.w;
        if extra == 0 {
            return;
        }
        let mask = u64::MAX >> extra;
        for y in 0..self.h {
            self.bits[y * self.wpr + self.wpr - 1] &= mask;
        }
    }

    /// Set every cell (used for "forbidden" masks).
    pub fn fill(&mut self) {
        self.bits.iter_mut().for_each(|w| *w = u64::MAX);
        self.clear_padding();
    }

    /// Per row: (first, last) set column, or `None` for an empty row.
    pub(crate) fn row_spans(&self) -> Vec<Option<(usize, usize)>> {
        (0..self.h)
            .map(|y| {
                let row = self.row(y);
                let first = row.iter().position(|&w| w != 0)?;
                let last = row.iter().rposition(|&w| w != 0)?;
                Some((
                    first * 64 + row[first].trailing_zeros() as usize,
                    last * 64 + 63 - row[last].leading_zeros() as usize,
                ))
            })
            .collect()
    }

    /// Minkowski dilation so that every cell whose closed square is closer than
    /// `dist` (mm) to a set cell becomes set. Exact for square cells, conservative.
    pub fn dilate(&self, dist: f64, res: f64, pad: usize) -> Bitmap {
        let mut out = Bitmap::new(self.w + 2 * pad, self.h + 2 * pad);
        let offsets = dilation_offsets(dist, res);
        let kmax = offsets.len().saturating_sub(1) / 2;
        assert!(kmax <= pad, "pad too small for dilation");
        // Horizontal distance to the nearest set cell per row (capped).
        let cap = u32::MAX;
        let hdist: Vec<Vec<u32>> = (0..self.h)
            .into_par_iter()
            .map(|y| {
                let mut d = vec![cap; self.w];
                let mut last: Option<usize> = None;
                for (x, dx) in d.iter_mut().enumerate() {
                    if self.get(x, y) {
                        last = Some(x);
                    }
                    if let Some(l) = last {
                        *dx = (x - l) as u32;
                    }
                }
                last = None;
                for x in (0..self.w).rev() {
                    if self.get(x, y) {
                        last = Some(x);
                    }
                    if let Some(l) = last {
                        d[x] = d[x].min((l - x) as u32);
                    }
                }
                d
            })
            .collect();
        let rows: Vec<Vec<u64>> = (0..out.h)
            .into_par_iter()
            .map(|oy| {
                let mut row = vec![0u64; out.wpr];
                for ox in 0..out.w {
                    let x = ox as isize - pad as isize;
                    let set = offsets.iter().enumerate().any(|(i, &r)| {
                        let Some(r) = r else { return false };
                        let y = oy as isize - pad as isize + i as isize - kmax as isize;
                        if y < 0 || y >= self.h as isize {
                            return false;
                        }
                        let hd = &hdist[y as usize];
                        // nearest set cell in row y within |dx| <= r of x
                        let lo = (x - r as isize).max(0);
                        let hi = (x + r as isize).min(self.w as isize - 1);
                        if lo > hi {
                            return false;
                        }
                        let xc = x.clamp(0, self.w as isize - 1) as usize;
                        let dd = hd[xc] as isize + (x - xc as isize).abs();
                        dd <= r as isize
                    });
                    if set {
                        row[ox / 64] |= 1 << (ox % 64);
                    }
                }
                row
            })
            .collect();
        for (y, r) in rows.into_iter().enumerate() {
            out.bits[y * out.wpr..(y + 1) * out.wpr].copy_from_slice(&r);
        }
        out
    }
}

/// For each row offset `dy` in `-k..=k`, the largest `|dx|` such that cell squares at
/// offset `(dx, dy)` are closer than `dist`. Index `i` corresponds to `dy = i - k`.
pub(crate) fn dilation_offsets(dist: f64, res: f64) -> Vec<Option<usize>> {
    if dist <= 0.0 {
        return vec![Some(0)];
    }
    let q = dist / res;
    let k = (q + 1e-9).ceil() as usize;
    (0..=2 * k)
        .map(|i| {
            let a = (i as isize - k as isize).unsigned_abs().saturating_sub(1) as f64;
            let rem = q * q - a * a;
            (rem > 0.0).then(|| (rem.sqrt() - 1e-9).ceil().max(1.0) as usize)
        })
        .collect()
}

/// Rasterises 2D triangles into a bitmap whose cell (0,0) starts at `origin`.
/// Parallel over triangle chunks.
pub fn rasterize_triangles(tris: &[[P2; 3]], origin: P2, res: f64, w: usize, h: usize) -> Bitmap {
    let chunk = 1 << 15;
    let raster_chunk = |part: &[[P2; 3]]| {
        let mut bm = Bitmap::new(w, h);
        for t in part {
            let (mut x0, mut y0, mut x1, mut y1) = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for p in t {
                x0 = x0.min(p[0]);
                y0 = y0.min(p[1]);
                x1 = x1.max(p[0]);
                y1 = y1.max(p[1]);
            }
            if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
                continue;
            }
            // Cells touching the bbox (closed), with a one-cell guard against rounding.
            let cx0 = (((x0 - origin[0]) / res).floor() as isize - 1).max(0) as usize;
            let cy0 = (((y0 - origin[1]) / res).floor() as isize - 1).max(0) as usize;
            let cx1 = ((((x1 - origin[0]) / res).floor() as isize + 1).max(0) as usize)
                .min(w.saturating_sub(1));
            let cy1 = ((((y1 - origin[1]) / res).floor() as isize + 1).max(0) as usize)
                .min(h.saturating_sub(1));
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    if bm.get(cx, cy) {
                        continue;
                    }
                    let lo = [origin[0] + cx as f64 * res, origin[1] + cy as f64 * res];
                    let hi = [lo[0] + res, lo[1] + res];
                    if triangle_overlaps_box(*t, lo, hi) {
                        bm.set(cx, cy);
                    }
                }
            }
        }
        bm
    };
    if tris.len() <= chunk {
        return raster_chunk(tris);
    }
    tris.par_chunks(chunk).map(raster_chunk).reduce(
        || Bitmap::new(w, h),
        |mut a, b| {
            a.or_assign(&b);
            a
        },
    )
}

/// Rasterises a closed simple polygon (conservative).
pub fn rasterize_polygon(poly: &[P2], origin: P2, res: f64, w: usize, h: usize) -> Bitmap {
    let mut bm = Bitmap::new(w, h);
    if poly.len() < 3 {
        return bm;
    }
    let x0 = poly.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x1 = poly.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let y0 = poly.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y1 = poly.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let cx0 = (((x0 - origin[0]) / res).floor() as isize - 1).max(0) as usize;
    let cy0 = (((y0 - origin[1]) / res).floor() as isize - 1).max(0) as usize;
    let cx1 = (((x1 - origin[0]) / res).floor() as isize + 1).clamp(-1, w as isize - 1);
    let cy1 = (((y1 - origin[1]) / res).floor() as isize + 1).clamp(-1, h as isize - 1);
    if cx1 < 0 || cy1 < 0 {
        return bm;
    }
    let n = poly.len();
    for cy in cy0..=cy1 as usize {
        for cx in cx0..=cx1 as usize {
            let lo = [origin[0] + cx as f64 * res, origin[1] + cy as f64 * res];
            let hi = [lo[0] + res, lo[1] + res];
            let center = [lo[0] + 0.5 * res, lo[1] + 0.5 * res];
            let hit = point_in_polygon(poly, center)
                || (0..n).any(|i| segment_overlaps_box(poly[i], poly[(i + 1) % n], lo, hi));
            if hit {
                bm.set(cx, cy);
            }
        }
    }
    bm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_and_collide_across_words() {
        let mut g = Bitmap::new(200, 10);
        let mut fp = Bitmap::new(70, 2);
        for x in 0..70 {
            fp.set(x, 0);
            fp.set(x, 1);
        }
        g.stamp(&fp, 60, 3);
        assert_eq!(g.count(), 140);
        assert!(g.get(60, 3) && g.get(129, 4) && !g.get(130, 4) && !g.get(59, 3));
        assert!(g.collision(&fp, 0, 3, 0).is_some());
        assert!(g.collision(&fp, 130, 3, 0).is_none());
        assert!(g.collision(&fp, 0, 5, 0).is_none());
        assert_eq!(g.run_end(3, 60), 130);
    }

    #[test]
    fn dilation_distance() {
        let mut b = Bitmap::new(1, 1);
        b.set(0, 0);
        // 2 mm at 1 mm cells: neighbours up to dx=2 in the same row; diagonals (2,2) have gap sqrt(2) < 2.
        let d = b.dilate(2.0, 1.0, 3);
        assert!(d.get(3, 3) && d.get(5, 3) && !d.get(6, 3));
        assert!(d.get(5, 5)); // gap (1,1)·res = 1.41 < 2
        assert!(!d.get(6, 6));
        let z = b.dilate(0.0, 1.0, 0);
        assert_eq!(z.count(), 1);
    }

    #[test]
    fn triangle_raster_is_conservative() {
        let t = [[[0.2, 0.2], [3.7, 0.2], [0.2, 2.9]]];
        let bm = rasterize_triangles(&t, [0.0, 0.0], 1.0, 5, 5);
        assert!(bm.get(0, 0) && bm.get(3, 0) && bm.get(0, 2));
        assert!(!bm.get(4, 0) && !bm.get(3, 3));
    }
}
