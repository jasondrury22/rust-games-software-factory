//! SplitMix64 pseudo-random number generator.

use crate::logic::RandomSource;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a value in `0..n`. Returns 0 when `n` is 0.
    pub fn next_range(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        ((self.next_u64() as u128 * n as u128) >> 64) as u32
    }
}

impl RandomSource for Rng {
    fn next_bool(&mut self) -> bool {
        self.next_u64() >> 63 == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_splitmix64_reference_for_seed_zero() {
        let mut r = Rng::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..10 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn next_range_is_in_bounds() {
        let mut r = Rng::new(7);
        for n in 1..50 {
            assert!(r.next_range(n) < n);
        }
        assert_eq!(r.next_range(0), 0);
    }
}

/// Kani proof harnesses. Run with `cargo kani -p paddle-ball-core`.
#[cfg(kani)]
mod verification {
    use super::*;

    /// `next_range(n)` stays in `0..n` for every seed and every `n`, and
    /// returns 0 for `n == 0`.
    #[kani::proof]
    fn next_range_is_in_bounds() {
        let mut rng = Rng::new(kani::any());
        let n: u32 = kani::any();
        let v = rng.next_range(n);
        if n == 0 {
            assert!(v == 0);
        } else {
            assert!(v < n);
        }
    }
}
