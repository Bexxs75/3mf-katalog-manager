//! Per-triangle slicer paint (`paint_color`, `slic3rpe:mmu_segmentation`, ...).
//!
//! This crate carries paint strings as opaque text, so nothing is lost. The helpers here only
//! answer the questions the 3MF layer itself has: which attribute is which kind of paint, which
//! filament a triangle mostly shows, and how to write "whole triangle, filament n".
//! The coding follows the format description of spike S1 (`spike/splitter-paint`, `tree.rs`):
//! hex digits read from the last to the first; bits 0-1 = number of split sides, bits 2-3 =
//! state of a leaf (3 = "state follows": every `F` adds 15, the first other digit ends, plus 3)
//! or the special side of a split; a split is followed by its 2, 3 or 4 children.
//! Full subdivision into sub-triangles is the job of the paint crate, not of this one.

use crate::xml::local_name;

/// What a triangle attribute paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintKind {
    /// Filament per (sub-)triangle: `paint_color`, `mmu_segmentation`.
    Colour,
    Supports,
    Seam,
    FuzzySkin,
}

/// Classifies a triangle attribute name; `None` if it is no slicer paint.
pub fn paint_kind(attr_name: &str) -> Option<PaintKind> {
    match local_name(attr_name) {
        "paint_color" | "mmu_segmentation" => Some(PaintKind::Colour),
        "paint_supports" | "custom_supports" => Some(PaintKind::Supports),
        "paint_seam" | "custom_seam" => Some(PaintKind::Seam),
        "paint_fuzzy_skin" | "fuzzy_skin" => Some(PaintKind::FuzzySkin),
        _ => None,
    }
}

const MAX_DEPTH: usize = 64;

struct Digits<'a> {
    b: &'a [u8],
    left: usize,
}

impl Digits<'_> {
    fn next(&mut self) -> Option<u8> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        match self.b[self.left] {
            c @ b'0'..=b'9' => Some(c - b'0'),
            c @ b'A'..=b'F' => Some(c - b'A' + 10),
            c @ b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    }
}

fn walk(d: &mut Digits<'_>, weight: f64, depth: usize, out: &mut Vec<(u32, f64)>) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    let code = d.next()?;
    let sides = code & 3;
    let upper = code >> 2;
    if sides == 0 {
        let mut state = u32::from(upper);
        if upper == 3 {
            loop {
                let digit = d.next()?;
                state = state.checked_add(u32::from(digit))?;
                if digit != 0xF {
                    break;
                }
            }
        }
        match out.iter_mut().find(|(s, _)| *s == state) {
            Some((_, w)) => *w += weight,
            None => out.push((state, weight)),
        }
        return Some(());
    }
    if upper == 3 || (sides == 3 && upper != 0) {
        return None;
    }
    // Children are stored last child first; in slicer order the shares are
    // [1/2, 1/2], [1/4, 1/4, 1/2] or four quarters.
    let shares: &[f64] = match sides {
        1 => &[0.5, 0.5],
        2 => &[0.5, 0.25, 0.25],
        _ => &[0.25; 4],
    };
    for share in shares {
        walk(d, weight * share, depth + 1, out)?;
    }
    Some(())
}

/// Area share of every paint state of one triangle (state 0 = not painted), ascending by state.
/// `None` if the string is damaged.
pub fn area_shares(code: &str) -> Option<Vec<(u32, f64)>> {
    if code.is_empty() {
        return None;
    }
    let mut d = Digits {
        b: code.as_bytes(),
        left: code.len(),
    };
    let mut out = Vec::new();
    walk(&mut d, 1.0, 0, &mut out)?;
    if d.left != 0 {
        return None;
    }
    out.sort_by_key(|(s, _)| *s);
    Some(out)
}

/// State of a triangle that is painted as a whole; `None` if it is subdivided or damaged.
pub fn leaf_state(code: &str) -> Option<u32> {
    match area_shares(code)?.as_slice() {
        [(s, _)] if !is_split(code) => Some(*s),
        _ => None,
    }
}

fn is_split(code: &str) -> bool {
    code.as_bytes().last().is_some_and(|c| {
        matches!(
            c,
            b'1' | b'2' | b'3' | b'5' | b'6' | b'7' | b'9' | b'a' | b'A' | b'b' | b'B'
        )
    })
}

/// The state with the largest area share; ties go to the lower state. `None` if damaged.
pub fn dominant_state(code: &str) -> Option<u32> {
    let shares = area_shares(code)?;
    let mut best = shares.first().copied()?;
    for s in &shares[1..] {
        if s.1 > best.1 {
            best = *s;
        }
    }
    Some(best.0)
}

/// Paint string for "the whole triangle shows filament `state`". State 0 (not painted) has no
/// string: the attribute is left out.
pub fn encode_leaf(state: u32) -> Option<String> {
    match state {
        0 => None,
        1 => Some("4".into()),
        2 => Some("8".into()),
        n => {
            let mut rest = n - 3;
            let mut digits = vec![b'C'];
            while rest >= 15 {
                digits.push(b'F');
                rest -= 15;
            }
            digits.push(b"0123456789ABCDEF"[rest as usize]);
            digits.reverse();
            Some(String::from_utf8(digits).expect("hex digits are ASCII"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(paint_kind("paint_color"), Some(PaintKind::Colour));
        assert_eq!(
            paint_kind("slic3rpe:mmu_segmentation"),
            Some(PaintKind::Colour)
        );
        assert_eq!(
            paint_kind("slic3rpe:custom_supports"),
            Some(PaintKind::Supports)
        );
        assert_eq!(paint_kind("paint_seam"), Some(PaintKind::Seam));
        assert_eq!(paint_kind("pid"), None);
    }

    #[test]
    fn leaves_roundtrip() {
        assert_eq!(encode_leaf(0), None);
        for (state, text) in [
            (1, "4"),
            (2, "8"),
            (3, "0C"),
            (4, "1C"),
            (17, "EC"),
            (18, "0FC"),
            (33, "0FFC"),
        ] {
            assert_eq!(encode_leaf(state).as_deref(), Some(text));
            assert_eq!(leaf_state(text), Some(state));
            assert_eq!(dominant_state(text), Some(state));
        }
        for state in 1..200 {
            assert_eq!(leaf_state(&encode_leaf(state).unwrap()), Some(state));
        }
    }

    #[test]
    fn splits() {
        // Three split sides, children (in string order from the end): 4 leaves.
        // "4443": digit 3 = split with 3 sides, then leaves state 1, 1, 1 ... needs 4 children.
        assert_eq!(area_shares("44443"), Some(vec![(1, 1.0)]));
        assert_eq!(leaf_state("44443"), None, "subdivided, even if one colour");
        assert_eq!(area_shares("84443"), Some(vec![(1, 0.75), (2, 0.25)]));
        assert_eq!(dominant_state("84443"), Some(1));
        // One split side: two halves.
        assert_eq!(area_shares("481"), Some(vec![(1, 0.5), (2, 0.5)]));
        assert_eq!(dominant_state("481"), Some(1));
        // Two split sides: first read child is the half.
        assert_eq!(
            area_shares("0482"),
            Some(vec![(0, 0.25), (1, 0.25), (2, 0.5)])
        );
        for bad in ["", "G", "3", "43", "444443", "F", "7", "C"] {
            assert_eq!(area_shares(bad), None, "{bad:?}");
        }
    }
}
