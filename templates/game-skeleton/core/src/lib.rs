//! Pure game logic for `__GAME_CRATE__`. No UI, WASM or filesystem dependencies.
//!
//! The front ends call [`Game::tick`] once per frame with the frame time and
//! render from the public accessors on [`Game`].

use thiserror::Error;

/// Playfield width in logical units.
pub const FIELD_W: f32 = 224.0;
/// Playfield height in logical units.
pub const FIELD_H: f32 = 256.0;
/// Largest time step applied by a single [`Game::tick`], in seconds.
pub const MAX_DT: f32 = 1.0 / 20.0;

/// Errors returned by the game core.
#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum GameError {
    /// The supplied time step was NaN or infinite.
    #[error("time step is not finite: {0}")]
    NonFiniteDt(f32),
}

/// SplitMix64 pseudo-random number generator.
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

/// Minimal deterministic game: a marker bouncing horizontally across the field.
#[derive(Clone, PartialEq, Debug)]
pub struct Game {
    rng: Rng,
    x: f32,
    vx: f32,
    ticks: u32,
}

impl Game {
    /// Creates a game whose entire evolution is determined by `seed`.
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let x = rng.next_range(FIELD_W as u32) as f32;
        let vx = 40.0 + rng.next_range(80) as f32;
        Game {
            rng,
            x,
            vx,
            ticks: 0,
        }
    }

    /// Advances the game by `dt` seconds, clamped to `0.0..=MAX_DT`.
    ///
    /// Returns [`GameError::NonFiniteDt`] and leaves the state unchanged when
    /// `dt` is NaN or infinite.
    pub fn tick(&mut self, dt: f32) -> Result<(), GameError> {
        if !dt.is_finite() {
            return Err(GameError::NonFiniteDt(dt));
        }
        let dt = dt.clamp(0.0, MAX_DT);
        self.x += self.vx * dt;
        if self.x < 0.0 {
            self.x = -self.x;
            self.vx = -self.vx;
        } else if self.x > FIELD_W {
            self.x = 2.0 * FIELD_W - self.x;
            self.vx = -self.vx;
        }
        self.x = self.x.clamp(0.0, FIELD_W);
        self.ticks = self.ticks.wrapping_add(1);
        Ok(())
    }

    /// Horizontal position, always within `0.0..=FIELD_W`.
    pub fn x(&self) -> f32 {
        self.x
    }

    /// Number of successful ticks so far.
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    /// Draws a value in `0..n` from the game's seeded generator.
    pub fn roll(&mut self, n: u32) -> u32 {
        self.rng.next_range(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn tick_rejects_non_finite_dt_without_changing_state() {
        let mut game = Game::new(1);
        let before = game.clone();
        assert_eq!(
            game.tick(f32::INFINITY),
            Err(GameError::NonFiniteDt(f32::INFINITY))
        );
        assert!(matches!(
            game.tick(f32::NAN),
            Err(GameError::NonFiniteDt(_))
        ));
        assert_eq!(game, before);
    }

    #[test]
    fn tick_clamps_large_dt_to_max_dt() {
        let mut big = Game::new(7);
        let mut capped = Game::new(7);
        assert_eq!(big.tick(10.0), Ok(()));
        assert_eq!(capped.tick(MAX_DT), Ok(()));
        assert_eq!(big, capped);
    }

    #[test]
    fn replay_with_same_seed_and_inputs_is_deterministic() {
        let dts = [0.016_f32, 0.033, 0.5, 0.0, 0.016, 0.02];
        let mut a = Game::new(42);
        let mut b = Game::new(42);
        for _ in 0..200 {
            for dt in dts {
                assert_eq!(a.tick(dt), b.tick(dt));
            }
        }
        assert_eq!(a, b);
        assert_eq!(a.ticks(), 1200);
    }

    proptest! {
        /// Position stays inside the field for any seed and any dt sequence.
        #[test]
        fn x_stays_in_field(
            seed in any::<u64>(),
            dts in prop::collection::vec(any::<f32>(), 0..64),
        ) {
            let mut game = Game::new(seed);
            for dt in dts {
                prop_assert_eq!(game.tick(dt).is_ok(), dt.is_finite());
                prop_assert!((0.0..=FIELD_W).contains(&game.x()));
            }
        }
    }
}

/// Kani proof harnesses. Run with `cargo kani -p __GAME_SLUG__-core`.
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
