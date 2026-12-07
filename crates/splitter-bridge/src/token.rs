//! The session token: 256 random bits, made new every time the bridge is switched on. It is kept
//! in the token file (readable by the user only) and compared in constant time. It is never
//! logged: `Debug` shows `REDACTED`, and the bytes are overwritten when the token is dropped.
use std::sync::atomic::{compiler_fence, Ordering};

pub const TOKEN_BYTES: usize = 32;
/// Length of the token as text (lowercase hex).
pub const TOKEN_CHARS: usize = TOKEN_BYTES * 2;

pub struct SessionToken {
    hex: Vec<u8>,
}

/// The system had no randomness to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRandomness;

impl SessionToken {
    pub fn generate() -> Result<Self, NoRandomness> {
        let mut raw = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut raw).map_err(|_| NoRandomness)?;
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut hex = Vec::with_capacity(TOKEN_CHARS);
        for b in raw {
            hex.push(DIGITS[usize::from(b >> 4)]);
            hex.push(DIGITS[usize::from(b & 15)]);
        }
        wipe(&mut raw);
        Ok(Self { hex })
    }

    /// The token as it goes into the token file and the hello.
    pub fn expose(&self) -> &str {
        // Only hex digits are ever stored.
        std::str::from_utf8(&self.hex).unwrap_or_default()
    }

    /// Whether `offered` is this token. The time taken does not depend on where the two differ;
    /// a wrong length is refused after the same full-length comparison.
    pub fn matches(&self, offered: &str) -> bool {
        constant_time_eq(&self.hex, offered.as_bytes())
    }
}

impl std::fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionToken(REDACTED)")
    }
}

impl Drop for SessionToken {
    fn drop(&mut self) {
        wipe(&mut self.hex);
    }
}

fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // A volatile-like write the optimiser keeps: the fence stops it from being dropped as a
        // dead store before the memory is freed.
        *b = 0;
    }
    compiler_fence(Ordering::SeqCst);
}

/// Compares `expected` (fixed, secret) with `offered` without an early exit. The loop always runs
/// over the expected length; a length difference is folded into the result.
pub fn constant_time_eq(expected: &[u8], offered: &[u8]) -> bool {
    let mut diff = u8::from(expected.len() != offered.len());
    for (i, e) in expected.iter().enumerate() {
        let o = offered.get(i).copied().unwrap_or(0);
        diff |= e ^ o;
    }
    std::hint::black_box(diff) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_256_bit_hex_distinct_and_redacted() {
        let a = SessionToken::generate().unwrap();
        let b = SessionToken::generate().unwrap();
        assert_eq!(a.expose().len(), 64);
        assert!(a
            .expose()
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(a.expose(), b.expose());
        assert_eq!(format!("{a:?}"), "SessionToken(REDACTED)");
        assert!(!format!("{a:?}").contains(a.expose()));
    }

    #[test]
    fn only_the_exact_token_matches() {
        let t = SessionToken::generate().unwrap();
        let text = t.expose().to_string();
        assert!(t.matches(&text));
        assert!(!t.matches(""));
        assert!(!t.matches(&text[..63]));
        assert!(!t.matches(&format!("{text}0")));
        assert!(!t.matches(&text.to_uppercase()));
        let mut flipped = text.into_bytes();
        flipped[63] = if flipped[63] == b'0' { b'1' } else { b'0' };
        assert!(!t.matches(std::str::from_utf8(&flipped).unwrap()));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"a", b""));
    }
}
