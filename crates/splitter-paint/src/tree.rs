//! The paint string of one triangle as a tree, and back.
//!
//! Bambu Studio and OrcaSlicer store the string as `paint_color`, PrusaSlicer
//! as `slic3rpe:mmu_segmentation`. The same coding is used for painted
//! supports and seams (`paint_supports`, `paint_seam`,
//! `slic3rpe:custom_supports`, `slic3rpe:custom_seam`).
//!
//! The string is a list of hex digits that is read from its **last** digit to
//! its first. Every digit is one 4-bit code:
//!
//! ```text
//! bit 0-1  number of split sides (0 = leaf, 1, 2 or 3)
//! bit 2-3  leaf:  state 0, 1 or 2; the value 3 means "state follows"
//!          split: special side 0..=2 (always 0 for three split sides)
//! ```
//!
//! A leaf whose upper bits are 3 is followed by one more digit `d` and has
//! state `3 + d`. That is all PrusaSlicer knows (it writes states up to 16).
//! Above state 17 the two forks went different ways, see [`Dialect`]; they
//! agree up to state 32.
//!
//! A split node is followed by its 2, 3 or 4 children, depth first, with the
//! **last child first**.
//!
//! State 0 is "not painted" (the part's own filament), state n is filament n.

use std::fmt;

/// Paint state of a leaf: 0 = not painted, n = filament n.
pub type State = u16;

/// Deeper trees are not plausible brush detail and are treated as damaged.
pub const MAX_DEPTH: usize = 64;

/// How states above 17 are written. All three agree below that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    /// Every digit `F` after the marker adds 15, the first other digit ends
    /// the number: state = 3 + 15 * (number of `F`) + last digit.
    #[default]
    BambuStudio,
    /// One digit `F` after the marker means the next digit holds
    /// `state - 18`, even if that digit is `F` again. Ends at state 33.
    OrcaSlicer,
    /// The digit after the marker holds `state - 3`. Written up to state 16.
    PrusaSlicer,
}

impl Dialect {
    /// Highest state the slicer writes.
    pub fn max_state(self) -> State {
        match self {
            Dialect::BambuStudio => State::MAX,
            Dialect::OrcaSlicer => 33,
            Dialect::PrusaSlicer => 16,
        }
    }
}

/// A state the chosen dialect cannot write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateTooHigh(pub State);

impl fmt::Display for StateTooHigh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "state {} is too high for this slicer", self.0)
    }
}

impl std::error::Error for StateTooHigh {}

/// One node of the subdivision tree of a triangle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Node {
    Leaf(State),
    /// `children.len()` is the number of split sides plus one (2, 3 or 4), in
    /// the slicer's child order. See [`crate::subdivide`] for the geometry.
    Split {
        special: u8,
        children: Vec<Node>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Empty,
    /// Byte offset of a character that is no hex digit.
    NotHex(usize),
    /// The string ends inside a node.
    Truncated,
    /// A one- or two-side split names side 3, or a three-side split a side
    /// other than 0. The slicers never write this.
    InvalidSpecialSide,
    TooDeep,
    /// Digits at the front of the string that no node uses.
    UnusedDigits(usize),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "empty paint string"),
            Self::NotHex(at) => write!(f, "no hex digit at offset {at}"),
            Self::Truncated => write!(f, "paint string ends inside a node"),
            Self::InvalidSpecialSide => write!(f, "invalid special side"),
            Self::TooDeep => write!(f, "paint tree deeper than {MAX_DEPTH}"),
            Self::UnusedDigits(n) => write!(f, "{n} unused digits at the front"),
        }
    }
}

impl std::error::Error for DecodeError {}

struct Digits<'a> {
    bytes: &'a [u8],
    /// Number of digits not read yet; the next one is `bytes[left - 1]`.
    left: usize,
}

impl Digits<'_> {
    fn next(&mut self) -> Result<u8, DecodeError> {
        if self.left == 0 {
            return Err(DecodeError::Truncated);
        }
        self.left -= 1;
        match self.bytes[self.left] {
            b @ b'0'..=b'9' => Ok(b - b'0'),
            b @ b'A'..=b'F' => Ok(b - b'A' + 10),
            b @ b'a'..=b'f' => Ok(b - b'a' + 10),
            _ => Err(DecodeError::NotHex(self.left)),
        }
    }
}

fn decode_node(digits: &mut Digits, depth: usize, dialect: Dialect) -> Result<Node, DecodeError> {
    if depth > MAX_DEPTH {
        return Err(DecodeError::TooDeep);
    }
    let code = digits.next()?;
    let sides = code & 0b11;
    let upper = code >> 2;
    if sides == 0 {
        if upper < 3 {
            return Ok(Node::Leaf(State::from(upper)));
        }
        let mut state: State = 3;
        loop {
            let digit = digits.next()?;
            state = state
                .checked_add(State::from(digit))
                .ok_or(DecodeError::Truncated)?;
            match dialect {
                Dialect::BambuStudio if digit == 0xF => {}
                Dialect::OrcaSlicer if digit == 0xF => {
                    return Ok(Node::Leaf(18 + State::from(digits.next()?)))
                }
                _ => return Ok(Node::Leaf(state)),
            }
        }
    }
    if upper == 3 || (sides == 3 && upper != 0) {
        return Err(DecodeError::InvalidSpecialSide);
    }
    let count = usize::from(sides) + 1;
    let mut children = Vec::with_capacity(count);
    for _ in 0..count {
        children.push(decode_node(digits, depth + 1, dialect)?);
    }
    children.reverse();
    Ok(Node::Split {
        special: upper,
        children,
    })
}

/// Decodes one paint string as Bambu Studio wrote it. Upper and lower case
/// digits are accepted. Strings of the other slicers read the same up to
/// state 32.
pub fn decode(code: &str) -> Result<Node, DecodeError> {
    decode_with(code, Dialect::BambuStudio)
}

/// Decodes one paint string of the given slicer.
pub fn decode_with(code: &str, dialect: Dialect) -> Result<Node, DecodeError> {
    if code.is_empty() {
        return Err(DecodeError::Empty);
    }
    let mut digits = Digits {
        bytes: code.as_bytes(),
        left: code.len(),
    };
    let node = decode_node(&mut digits, 0, dialect)?;
    if digits.left != 0 {
        // Report a bad character before the less specific length error.
        if let Some(at) = code.bytes().position(|b| !b.is_ascii_hexdigit()) {
            return Err(DecodeError::NotHex(at));
        }
        return Err(DecodeError::UnusedDigits(digits.left));
    }
    Ok(node)
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn encode_node(node: &Node, dialect: Dialect, out: &mut Vec<u8>) -> Result<(), StateTooHigh> {
    match node {
        Node::Leaf(state) => {
            if *state > dialect.max_state() {
                return Err(StateTooHigh(*state));
            }
            if *state < 3 {
                out.push(HEX[usize::from(*state) << 2]);
                return Ok(());
            }
            out.push(b'C');
            let mut rest = *state - 3;
            if dialect == Dialect::OrcaSlicer && rest >= 15 {
                out.push(b'F');
                rest -= 15;
            }
            while rest >= 15 && dialect == Dialect::BambuStudio {
                out.push(b'F');
                rest -= 15;
            }
            out.push(HEX[usize::from(rest)]);
        }
        Node::Split { special, children } => {
            debug_assert!(
                (2..=4).contains(&children.len()),
                "a split has 2, 3 or 4 children"
            );
            debug_assert!(*special < 3, "special side is 0..=2");
            out.push(HEX[(children.len() - 1) | usize::from(*special) << 2]);
            for child in children.iter().rev() {
                encode_node(child, dialect, out)?;
            }
        }
    }
    Ok(())
}

/// Encodes a tree the way Bambu Studio writes it (upper case digits).
///
/// `encode(&decode(s)?)` returns `s` for every string a slicer wrote in upper
/// case; the tree keeps everything the string holds.
pub fn encode(node: &Node) -> String {
    encode_with(node, Dialect::BambuStudio).expect("Bambu Studio's coding has no highest state")
}

/// Encodes a tree for the given slicer.
pub fn encode_with(node: &Node, dialect: Dialect) -> Result<String, StateTooHigh> {
    let mut out = Vec::new();
    encode_node(node, dialect, &mut out)?;
    out.reverse();
    Ok(String::from_utf8(out).expect("hex digits are ASCII"))
}

impl Node {
    pub fn is_leaf(&self) -> bool {
        matches!(self, Node::Leaf(_))
    }

    pub fn leaf_count(&self) -> usize {
        match self {
            Node::Leaf(_) => 1,
            Node::Split { children, .. } => children.iter().map(Node::leaf_count).sum(),
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Node::Leaf(_) => 0,
            Node::Split { children, .. } => 1 + children.iter().map(Node::depth).max().unwrap_or(0),
        }
    }

    /// Area share of every state, ascending by state; the shares sum to 1.
    ///
    /// Splits cut at edge midpoints, so the shares hold for any triangle
    /// shape: two halves, or a half and two quarters, or four quarters.
    pub fn area_shares(&self) -> Vec<(State, f64)> {
        fn walk(node: &Node, weight: f64, out: &mut Vec<(State, f64)>) {
            match node {
                Node::Leaf(state) => match out.iter_mut().find(|(s, _)| s == state) {
                    Some((_, total)) => *total += weight,
                    None => out.push((*state, weight)),
                },
                Node::Split { children, .. } => {
                    let shares: &[f64] = match children.len() {
                        2 => &[0.5, 0.5],
                        3 => &[0.25, 0.25, 0.5],
                        _ => &[0.25; 4],
                    };
                    for (child, share) in children.iter().zip(shares) {
                        walk(child, weight * share, out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(self, 1.0, &mut out);
        out.sort_by_key(|(state, _)| *state);
        out
    }

    /// Replaces every state, for example to move a part to other filaments.
    pub fn map_states(&mut self, map: &impl Fn(State) -> State) {
        match self {
            Node::Leaf(state) => *state = map(*state),
            Node::Split { children, .. } => children.iter_mut().for_each(|c| c.map_states(map)),
        }
    }

    /// Joins every split whose children are leaves of one state into a leaf.
    ///
    /// The painted areas stay the same. Midpoints that only such a split
    /// needed disappear, so a neighbour that was split to match may then
    /// meet this triangle in a T-junction; [`crate::subdivide`] handles that.
    pub fn simplify(&mut self) {
        if let Node::Split { children, .. } = self {
            children.iter_mut().for_each(Node::simplify);
            if let Node::Leaf(first) = children[0] {
                if children.iter().all(|c| *c == Node::Leaf(first)) {
                    *self = Node::Leaf(first);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(state: State) -> Node {
        Node::Leaf(state)
    }

    #[test]
    fn leaves_use_one_digit_up_to_state_two() {
        assert_eq!(decode("0"), Ok(leaf(0)));
        assert_eq!(decode("4"), Ok(leaf(1)));
        assert_eq!(decode("8"), Ok(leaf(2)));
    }

    #[test]
    fn higher_states_follow_the_marker_digit() {
        assert_eq!(decode("0C"), Ok(leaf(3)));
        assert_eq!(decode("1C"), Ok(leaf(4)));
        assert_eq!(decode("EC"), Ok(leaf(17)));
        assert_eq!(decode("1c"), Ok(leaf(4)));
        // Every F adds 15 and asks for one more digit.
        assert_eq!(decode("0FC"), Ok(leaf(18)));
        assert_eq!(decode("EFC"), Ok(leaf(32)));
        assert_eq!(decode("0FFC"), Ok(leaf(33)));
        assert_eq!(decode("FFC"), Err(DecodeError::Truncated));
    }

    #[test]
    fn the_slicers_differ_above_state_32_only() {
        for state in 0..=32 {
            let code = encode(&leaf(state));
            assert_eq!(
                encode_with(&leaf(state), Dialect::OrcaSlicer).as_deref(),
                Ok(code.as_str())
            );
            assert_eq!(decode_with(&code, Dialect::OrcaSlicer), Ok(leaf(state)));
            if state <= 16 {
                assert_eq!(
                    encode_with(&leaf(state), Dialect::PrusaSlicer).as_deref(),
                    Ok(code.as_str())
                );
                assert_eq!(decode_with(&code, Dialect::PrusaSlicer), Ok(leaf(state)));
            }
        }
        assert_eq!(
            encode_with(&leaf(33), Dialect::OrcaSlicer).as_deref(),
            Ok("FFC")
        );
        assert_eq!(decode_with("FFC", Dialect::OrcaSlicer), Ok(leaf(33)));
        assert_eq!(encode(&leaf(33)), "0FFC");
        assert_eq!(
            encode_with(&leaf(34), Dialect::OrcaSlicer),
            Err(StateTooHigh(34))
        );
        assert_eq!(
            encode_with(&leaf(17), Dialect::PrusaSlicer),
            Err(StateTooHigh(17))
        );
        // PrusaSlicer reads a lone F as a plain digit.
        assert_eq!(decode_with("FC", Dialect::PrusaSlicer), Ok(leaf(18)));
        let split = Node::Split {
            special: 2,
            children: vec![leaf(40), leaf(1)],
        };
        assert_eq!(
            encode_with(&split, Dialect::OrcaSlicer),
            Err(StateTooHigh(40))
        );
        assert_eq!(decode(&encode(&split)), Ok(split));
    }

    #[test]
    fn children_are_stored_last_child_first() {
        // Three split sides, children 0..=3 with states 0, 1, 2, 2.
        let tree = decode("04883").unwrap();
        assert_eq!(
            tree,
            Node::Split {
                special: 0,
                children: vec![leaf(0), leaf(1), leaf(2), leaf(2)]
            }
        );
        // Two split sides around corner 1: children 0..=2.
        let tree = decode("0C486").unwrap();
        assert_eq!(
            tree,
            Node::Split {
                special: 1,
                children: vec![leaf(3), leaf(1), leaf(2)]
            }
        );
    }

    #[test]
    fn area_shares_follow_the_split_kind() {
        // Halves of state 1 and 2.
        assert_eq!(
            decode("481").unwrap().area_shares(),
            vec![(1, 0.5), (2, 0.5)]
        );
        // Two split sides: the last child is the half.
        assert_eq!(
            decode("8842").unwrap().area_shares(),
            vec![(1, 0.5), (2, 0.5)]
        );
        assert_eq!(
            decode("4882").unwrap().area_shares(),
            vec![(1, 0.25), (2, 0.75)]
        );
        // Quarters of state 2, 3 and unpainted, one quarter halved into 2 and 3.
        assert_eq!(
            decode("0C8100C83").unwrap().area_shares(),
            vec![(0, 0.25), (2, 0.375), (3, 0.375)]
        );
    }

    #[test]
    fn rejects_damaged_strings() {
        assert_eq!(decode(""), Err(DecodeError::Empty));
        assert_eq!(decode("G"), Err(DecodeError::NotHex(0)));
        assert_eq!(decode(" 4"), Err(DecodeError::NotHex(0)));
        assert_eq!(decode("3"), Err(DecodeError::Truncated));
        assert_eq!(decode("C"), Err(DecodeError::Truncated));
        assert_eq!(decode("44D"), Err(DecodeError::InvalidSpecialSide));
        assert_eq!(decode("44447"), Err(DecodeError::InvalidSpecialSide));
        assert_eq!(decode("44"), Err(DecodeError::UnusedDigits(1)));
        let deep = format!("{}{}", "4".repeat(MAX_DEPTH + 2), "1".repeat(MAX_DEPTH + 1));
        assert_eq!(decode(&deep), Err(DecodeError::TooDeep));
    }

    #[test]
    fn simplify_joins_uniform_splits_only() {
        let mut tree = decode("441").unwrap();
        tree.simplify();
        assert_eq!(tree, leaf(1));
        // Nested: the inner uniform split goes, the outer mixed one stays.
        let mut tree = decode("44181").unwrap();
        tree.simplify();
        assert_eq!(encode(&tree), "481");
        assert_eq!(tree.area_shares(), decode("44181").unwrap().area_shares());
    }

    #[test]
    fn encode_writes_what_decode_read() {
        for code in [
            "0",
            "4",
            "8",
            "0C",
            "EC",
            "0FC",
            "0FFC",
            "04883",
            "0C486",
            "0C8100C83",
            "88411",
            "1C1C1C03",
        ] {
            assert_eq!(encode(&decode(code).unwrap()), code);
        }
        assert_eq!(encode(&decode("1c").unwrap()), "1C");
    }
}
