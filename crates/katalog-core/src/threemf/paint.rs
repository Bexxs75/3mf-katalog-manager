//! Decodes the per-triangle paint strings that Bambu Studio and OrcaSlicer
//! write as `paint_color` (PrusaSlicer: `slic3rpe:mmu_segmentation`).
//!
//! The format comes from the slicers' `TriangleSelector` and
//! `FacetsAnnotation::get_triangle_as_string`: the hex digits are read from
//! the last to the first, each digit is one 4-bit code. A code's low two bits
//! hold the number of split sides. A leaf (0 split sides) keeps its state in
//! the upper two bits; the value 3 there means the next digit holds
//! `state - 3`. From state 18 on the slicers disagree, see [`Dialect`]. A split node's upper bits name the special side, and its
//! 2, 3 or 4 children follow depth-first in reverse child order. State 0 is
//! unpainted (the part's own filament), state n paints with filament n.
//!
//! The preview keeps the original mesh, so a subdivided triangle cannot show
//! its sub-triangles. It gets the filament covering the largest share of its
//! area instead. Splits always cut at edge midpoints, which makes the child
//! area shares exact for any triangle shape. Unpainted areas belong to the
//! part's filament, which is only known per rendered instance, so subdivided
//! triangles keep their area shares until then.

/// Longest accepted string. Real brush work reaches 45 081 digits (a very
/// finely painted Harley model), so this is about six times that. The decoder
/// is iterative and linear: its memory (about 24 bytes per digit for the
/// pending list) stays below 8 MB per triangle, and the XML reader already
/// caps one tag at 1 MiB, so nothing longer than that can arrive anyway.
const MAX_PAINT_DIGITS: usize = 256 * 1024;

/// Highest state a string may name. Paint states are `u8` and the filament
/// list is capped at 256 entries; a longer `F` run is damage or an attack.
const MAX_STATE: u16 = u8::MAX as u16;

/// How a slicer writes states above 17. All of them agree up to state 32.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    /// Every digit `F` after the marker adds 15, the first other digit ends
    /// the number: `3 + 15 * (number of F) + last digit` (state 33 = `0FFC`).
    #[default]
    Bambu,
    /// An `F` after the marker means the next digit holds `state - 18`, even
    /// if that is `F` again; the number ends there (state 33 = `FFC`).
    Orca,
    /// The digit after the marker holds `state - 3` (writes up to state 16).
    Prusa,
}

impl Dialect {
    /// Dialect from the `Application` metadata of a 3MF ("BambuStudio-02.08",
    /// "OrcaSlicer-2.3", "PrusaSlicer-2.8"). Anything unknown keeps `None`.
    pub fn from_application(application: &str) -> Option<Dialect> {
        let lower = application.to_ascii_lowercase();
        if lower.contains("orca") {
            Some(Dialect::Orca)
        } else if lower.contains("bambu") {
            Some(Dialect::Bambu)
        } else if lower.contains("prusa") || lower.contains("slic3r") {
            Some(Dialect::Prusa)
        } else {
            None
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaintState {
    /// Filament number covering most of the triangle; 0 = unpainted.
    pub state: u8,
    /// The triangle was subdivided, so `state` simplifies it.
    pub split: bool,
}

/// Area share per state of one triangle.
#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    /// Non-empty states in ascending order, shares sum to 1.
    pub areas: Vec<(u8, f32)>,
    pub split: bool,
}

/// State covering the largest area once unpainted area (state 0) counts for
/// `unpainted`, the part's filament. A tie goes to the lower number.
pub fn dominant(areas: &[(u8, f32)], unpainted: u8) -> u8 {
    let mut merged: Vec<(u8, f32)> = Vec::with_capacity(areas.len());
    for &(state, area) in areas {
        let state = if state == 0 { unpainted } else { state };
        match merged.iter_mut().find(|(s, _)| *s == state) {
            Some((_, total)) => *total += area,
            None => merged.push((state, area)),
        }
    }
    merged.sort_by_key(|(state, _)| *state);
    let mut best = (0, -1.0f32);
    for (state, area) in merged {
        if area > best.1 {
            best = (state, area);
        }
    }
    best.0
}

/// `None` for an empty, overlong or malformed string.
#[cfg(test)]
pub fn dominant_state(code: &str) -> Option<PaintState> {
    let paint = decode(code, Dialect::default())?;
    Some(PaintState { state: dominant(&paint.areas, 0), split: paint.split })
}

/// `None` for an empty, overlong or malformed string (also one with digits
/// left over, which usually means the wrong dialect).
pub fn decode(code: &str, dialect: Dialect) -> Option<Paint> {
    let bytes = code.as_bytes();
    if bytes.is_empty()
        || bytes.len() > MAX_PAINT_DIGITS
        || !bytes.iter().all(u8::is_ascii_hexdigit)
    {
        return None;
    }
    let mut digits = bytes.iter().rev().map(|b| (*b as char).to_digit(16).unwrap_or(0) as u8);
    // Few states per triangle: a short list beats a table of 256.
    let mut areas: Vec<(u8, f64)> = Vec::new();
    let mut split = false;
    // Area share of each node still to be read, last-read child on top.
    let mut pending = vec![1.0f64];
    while let Some(weight) = pending.pop() {
        let code = digits.next()?;
        let sides = code & 0b11;
        if sides == 0 {
            let state = if code & 0b1100 == 0b1100 {
                let state = match dialect {
                    Dialect::Prusa => 3 + u16::from(digits.next()?),
                    Dialect::Orca => match digits.next()? {
                        0b1111 => 18 + u16::from(digits.next()?),
                        low => 3 + u16::from(low),
                    },
                    Dialect::Bambu => {
                        let mut state = 3;
                        loop {
                            let digit = digits.next()?;
                            state += u16::from(digit);
                            if digit != 0b1111 || state > MAX_STATE {
                                break state;
                            }
                        }
                    }
                };
                u8::try_from(state).ok()?
            } else {
                code >> 2
            };
            match areas.iter_mut().find(|(s, _)| *s == state) {
                Some((_, total)) => *total += weight,
                None => areas.push((state, weight)),
            }
            continue;
        }
        // The special side is 0..=2; only a three-side split ignores it.
        if sides != 3 && code >> 2 == 3 {
            return None;
        }
        split = true;
        // Children are stored last child first. One split halves the
        // triangle; two splits give the corner child and its neighbour a
        // quarter each and the last child half; three splits give quarters.
        let shares: &[f64] = match sides {
            1 => &[0.5, 0.5],
            2 => &[0.5, 0.25, 0.25],
            _ => &[0.25; 4],
        };
        pending.extend(shares.iter().rev().map(|share| weight * share));
    }
    if digits.next().is_some() {
        return None;
    }
    areas.sort_by_key(|(state, _)| *state);
    let areas = areas.into_iter().filter(|(_, area)| *area > 0.0).map(|(state, area)| (state, area as f32)).collect();
    Some(Paint { areas, split })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(state: u8) -> PaintState {
        PaintState {
            state,
            split: false,
        }
    }

    #[test]
    fn single_digit_leaves_store_states_one_and_two() {
        assert_eq!(dominant_state("4"), Some(leaf(1)));
        assert_eq!(dominant_state("8"), Some(leaf(2)));
        assert_eq!(dominant_state("0"), Some(leaf(0)));
    }

    #[test]
    fn extended_leaves_read_the_next_digit_from_the_right() {
        // Values seen in real Bambu Studio projects.
        assert_eq!(dominant_state("0C"), Some(leaf(3)));
        assert_eq!(dominant_state("1C"), Some(leaf(4)));
        assert_eq!(dominant_state("CC"), Some(leaf(15)));
        assert_eq!(dominant_state("0FC"), Some(leaf(18)));
        assert_eq!(dominant_state("0FFC"), Some(leaf(33)));
        assert_eq!(dominant_state("1c"), Some(leaf(4)));
    }

    #[test]
    fn three_side_split_picks_the_state_with_most_quarters() {
        // Root 0x3, then four leaves (read right to left): 8, 8, 4, 0.
        assert_eq!(
            dominant_state("04883"),
            Some(PaintState {
                state: 2,
                split: true
            })
        );
    }

    #[test]
    fn two_side_split_weights_the_first_stored_child_as_half() {
        // Root: two split sides, special side 0 (0x2). Children in reading
        // order: half (state 1), quarter (state 2), quarter (state 2). The
        // tie between one half and two quarters keeps the lower state.
        assert_eq!(
            dominant_state("8842"),
            Some(PaintState {
                state: 1,
                split: true
            })
        );
        // Half with state 2 wins over two quarters of different states.
        assert_eq!(
            dominant_state("0C482"),
            Some(PaintState {
                state: 2,
                split: true
            })
        );
    }

    #[test]
    fn nested_splits_multiply_area_shares() {
        // Root halves (0x1): first child splits again into halves of states
        // 1 and 2 (0x1, 4, 8), second child is state 2 (8): state 2 = 3/4.
        assert_eq!(
            dominant_state("88411"),
            Some(PaintState {
                state: 2,
                split: true
            })
        );
    }

    #[test]
    fn unpainted_area_counts_for_the_part_filament() {
        // Quarters of state 2, 3 and unpainted, plus a quarter halved into 2
        // and 3: states 2 and 3 cover 3/8 each, unpainted 1/4.
        let paint = decode("0C8100C83", Dialect::Bambu).unwrap();
        assert!(paint.split);
        assert_eq!(paint.areas, vec![(0, 0.25), (2, 0.375), (3, 0.375)]);
        assert_eq!(dominant(&paint.areas, 3), 3);
        assert_eq!(dominant(&paint.areas, 2), 2);
        assert_eq!(dominant(&paint.areas, 1), 2);
        assert_eq!(dominant(&paint.areas, 0), 2);
    }

    #[test]
    fn rejects_damaged_strings() {
        for code in ["", "G", "3", "C", "0F", "D", "2", "#4", " 4"] {
            assert_eq!(dominant_state(code), None, "{code}");
        }
        assert_eq!(dominant_state(&"4".repeat(MAX_PAINT_DIGITS + 1)), None);
    }

    /// Leaf of state 2 as the first-read child of a one-side split, nested
    /// `levels` deep: `2 * levels + 1` digits, like a very finely brushed face.
    fn deep_chain(levels: usize) -> String {
        let mut read_order = String::new();
        for _ in 0..levels {
            read_order.push_str("18");
        }
        read_order.push('4');
        read_order.chars().rev().collect()
    }

    #[test]
    fn reads_the_longest_chain_seen_in_real_files() {
        // Harley.3mf: 45 081 digits, above the former limit of 16 384.
        let code = deep_chain(22_540);
        assert_eq!(code.len(), 45_081);
        let paint = decode(&code, Dialect::Bambu).expect("long chain must decode");
        assert!(paint.split);
        let total: f32 = paint.areas.iter().map(|(_, area)| area).sum();
        assert!((total - 1.0).abs() < 1e-4);
        assert_eq!(dominant(&paint.areas, 0), 2);
    }

    #[test]
    fn the_limit_still_rejects_absurd_chains() {
        let limit_levels = (MAX_PAINT_DIGITS - 1) / 2;
        assert!(decode(&deep_chain(limit_levels), Dialect::Bambu).is_some());
        assert_eq!(decode(&deep_chain(limit_levels + 1), Dialect::Bambu), None);
        // A run of F cannot push the state beyond what a filament list holds.
        assert_eq!(decode(&format!("{}C", "F".repeat(40)), Dialect::Bambu), None);
        assert_eq!(decode(&format!("0{}C", "F".repeat(17)), Dialect::Bambu), None);
        assert!(decode(&format!("0{}C", "F".repeat(16)), Dialect::Bambu).is_some());
    }

    #[test]
    fn states_from_33_on_depend_on_the_slicer() {
        let state = |code: &str, dialect| decode(code, dialect).map(|p| p.areas);
        // Up to 32 all slicers agree.
        for dialect in [Dialect::Bambu, Dialect::Orca] {
            assert_eq!(state("0FC", dialect), Some(vec![(18, 1.0)]));
            assert_eq!(state("EFC", dialect), Some(vec![(32, 1.0)]));
        }
        // State 33: Bambu writes 0FFC, Orca FFC. Each reads the other's as damaged.
        assert_eq!(state("0FFC", Dialect::Bambu), Some(vec![(33, 1.0)]));
        assert_eq!(state("FFC", Dialect::Orca), Some(vec![(33, 1.0)]));
        assert_eq!(state("FFC", Dialect::Bambu), None);
        assert_eq!(state("0FFC", Dialect::Orca), None);
        // Bambu counts every F: 3 + 15 * 3 + 2 = 50.
        assert_eq!(state("2FFFC", Dialect::Bambu), Some(vec![(50, 1.0)]));
        // PrusaSlicer reads one digit only (state 18, then the next leaf).
        assert_eq!(state("FC", Dialect::Prusa), Some(vec![(18, 1.0)]));
    }

    #[test]
    fn the_dialect_follows_the_application_entry() {
        let from = Dialect::from_application;
        assert_eq!(from("BambuStudio-02.08.00.00"), Some(Dialect::Bambu));
        assert_eq!(from("OrcaSlicer-2.3.0"), Some(Dialect::Orca));
        assert_eq!(from("PrusaSlicer-2.8.1"), Some(Dialect::Prusa));
        assert_eq!(from("Cura"), None);
        assert_eq!(from(""), None);
    }
}
