//! Deterministic pseudo-random generator.
//!
//! xoshiro256++ seeded through SplitMix64 from a single `u64`. The state is
//! built only from integer arithmetic on the seed, so a given seed produces the
//! same sequence on every platform and after any dependency upgrade. The `rand`
//! crate is not used because it makes no such promise.

/// xoshiro256++ by David Blackman and Sebastiano Vigna.
pub struct Xoshiro256PlusPlus {
    state: [u64; 4],
}

impl Xoshiro256PlusPlus {
    /// Expands `seed` into the four-word state with SplitMix64, so that nearby
    /// seeds such as 0 and 1 start from unrelated states.
    pub fn from_seed(seed: u64) -> Self {
        let mut mixer = seed;
        let mut state = [0u64; 4];
        for word in &mut state {
            *word = splitmix64(&mut mixer);
        }
        Self { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[0]
            .wrapping_add(self.state[3])
            .rotate_left(23)
            .wrapping_add(self.state[0]);
        let t = self.state[1] << 17;
        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];
        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);
        result
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_matches_reference_vector() {
        let mut state = 0u64;
        assert_eq!(splitmix64(&mut state), 0xE220_A839_7B1D_CDAF);
        assert_eq!(splitmix64(&mut state), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn state_words_are_distinct_for_nearby_seeds() {
        let a = Xoshiro256PlusPlus::from_seed(0);
        let b = Xoshiro256PlusPlus::from_seed(1);
        assert_ne!(a.state, b.state);
    }
}
