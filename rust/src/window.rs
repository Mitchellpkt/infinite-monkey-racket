//! Seeded generation of window text.
//!
//! A window of `len` characters drawn from the 27 equiprobable symbols `a`–`z`
//! and space depends only on its seed and length: no state is carried between
//! windows, and no word or run crosses a window boundary.

use crate::rng::Xoshiro256PlusPlus;

/// Number of distinct symbols a window character is drawn from.
pub const SYMBOL_COUNT: u64 = 27;
/// The character drawn for index 26.
pub const SPACE: u8 = b' ';

/// Streaming generator for one window's characters.
///
/// `WindowChars::new(seed, len)` yields exactly `len` bytes and then stops.
pub struct WindowChars {
    rng: Xoshiro256PlusPlus,
    remaining: usize,
}

impl WindowChars {
    pub fn new(seed: u64, len: usize) -> Self {
        Self {
            rng: Xoshiro256PlusPlus::from_seed(seed),
            remaining: len,
        }
    }
}

impl Iterator for WindowChars {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        Some(next_symbol(&mut self.rng))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for WindowChars {}

/// Largest multiple of 27 that fits in a `u64`. Draws at or above it are
/// rejected, which leaves every symbol with exactly the same probability.
const ACCEPT_BELOW: u64 = (u64::MAX / SYMBOL_COUNT) * SYMBOL_COUNT;

fn next_symbol(rng: &mut Xoshiro256PlusPlus) -> u8 {
    loop {
        let draw = rng.next_u64();
        if draw < ACCEPT_BELOW {
            let index = draw % SYMBOL_COUNT;
            return if index == SYMBOL_COUNT - 1 {
                SPACE
            } else {
                b'a' + index as u8
            };
        }
    }
}

/// Materialises the whole `len`-character window produced by `seed`.
pub fn window_text(seed: u64, len: usize) -> String {
    WindowChars::new(seed, len).map(char::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn window_has_requested_length() {
        assert_eq!(WindowChars::new(0, 0).count(), 0);
        assert_eq!(WindowChars::new(7, 1234).count(), 1234);
        assert_eq!(window_text(7, 99).len(), 99);
    }

    #[test]
    fn exhaustion_is_permanent() {
        let mut chars = WindowChars::new(3, 1);
        assert_eq!(chars.len(), 1);
        assert!(chars.next().is_some());
        assert_eq!(chars.len(), 0);
        assert!(chars.next().is_none());
        assert!(chars.next().is_none());
    }

    #[test]
    fn symbols_are_equiprobable() {
        const CHARS: usize = 10_000_000;
        let mut counts: HashMap<u8, usize> = HashMap::new();
        for byte in WindowChars::new(2024, CHARS) {
            *counts.entry(byte).or_default() += 1;
        }
        assert_eq!(counts.len(), SYMBOL_COUNT as usize);
        for symbol in 0..SYMBOL_COUNT {
            let byte = if symbol == SYMBOL_COUNT - 1 {
                SPACE
            } else {
                b'a' + symbol as u8
            };
            let count = counts[&byte] as f64;
            let expected = CHARS as f64 / SYMBOL_COUNT as f64;
            let deviation = (count - expected).abs() / expected;
            assert!(
                deviation < 0.01,
                "symbol {:?}: {count} matches, expected about {expected}",
                byte as char
            );
        }
    }

    #[test]
    fn different_seeds_give_different_text() {
        let a = window_text(0, 10_000);
        let b = window_text(1, 10_000);
        assert_ne!(a, b);
        assert_ne!(a[..200], b[..200]);
    }

    #[test]
    fn same_seed_gives_same_text() {
        assert_eq!(window_text(42, 5_000), window_text(42, 5_000));
    }
}
