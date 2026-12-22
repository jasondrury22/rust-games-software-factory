//! Pure game logic for `space-attack`. No UI, WASM or filesystem dependencies.
//!
//! The front ends call [`Game::tick`] once per frame with the frame time and the
//! sampled [`Input`], and render from the public accessors on [`Game`].
//!
//! Assumptions where the specification is open:
//! - Wave shards that spawn on the right edge at `x = FIELD_W` are wrapped by
//!   the same tick to `x = 0.0` (the same seam position), so that positions are
//!   always inside `[0, FIELD_W)` after a tick. `Game::new` keeps `x = FIELD_W`
//!   literally until the first tick.
//! - Shards destroyed in step 7 are removed, and their children appended, after
//!   all bullets have been tested, so children cannot be hit in the tick they
//!   are created.

use std::f32::consts::{PI, TAU};

use thiserror::Error;

/// Playfield width in world units.
pub const FIELD_W: f32 = 320.0;
/// Playfield height in world units.
pub const FIELD_H: f32 = 240.0;
/// Largest time step applied by a single [`Game::tick`], in seconds.
pub const MAX_DT: f32 = 0.05;
/// Ship turn speed in rad/s.
pub const TURN_SPEED: f32 = 3.5;
/// Ship thrust acceleration in units/s^2.
pub const THRUST: f32 = 140.0;
/// Ship drag in 1/s.
pub const DRAG: f32 = 0.4;
/// Ship maximum speed in units/s.
pub const MAX_SPEED: f32 = 180.0;
/// Bullet speed in units/s.
pub const BULLET_SPEED: f32 = 260.0;
/// Bullet lifetime in seconds.
pub const BULLET_LIFETIME: f32 = 1.0;
/// Fire cooldown in seconds.
pub const FIRE_COOLDOWN: f32 = 0.2;
/// Maximum bullets alive at once.
pub const MAX_BULLETS: usize = 4;
/// Ship radius.
pub const SHIP_RADIUS: f32 = 6.0;
/// Bullet radius.
pub const BULLET_RADIUS: f32 = 1.5;
/// Ship start position.
pub const SHIP_START: (f32, f32) = (160.0, 120.0);
/// Ship start heading (up).
pub const SHIP_START_ANGLE: f32 = 3.0 * PI / 2.0;
/// Respawn delay after the ship is destroyed, in seconds.
pub const RESPAWN_DELAY: f32 = 1.5;
/// Invulnerability after respawn, in seconds.
pub const INVULNERABLE_TIME: f32 = 3.0;
/// Pause after the last shard is destroyed, in seconds.
pub const WAVE_BREAK: f32 = 1.0;
/// Lives at the start of a game.
pub const START_LIVES: u32 = 3;
/// Maximum lives.
pub const MAX_LIVES: u32 = 5;
/// Score interval that grants an extra life.
pub const EXTRA_LIFE_SCORE: u32 = 5000;
/// Largest wave size.
pub const MAX_WAVE_SHARDS: u32 = 10;

/// Errors returned by the game core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GameError {
    /// The supplied time step was NaN or infinite.
    #[error("time step is not finite")]
    NonFiniteDt,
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

/// Held inputs, sampled once per tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub thrust: bool,
    pub fire: bool,
}

/// Game phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Playing,
    GameOver,
}

/// Shard size class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShardSize {
    Large,
    Medium,
    Small,
}

impl ShardSize {
    /// Collision radius.
    pub fn radius(self) -> f32 {
        match self {
            ShardSize::Large => 20.0,
            ShardSize::Medium => 12.0,
            ShardSize::Small => 6.0,
        }
    }

    /// Score awarded for destroying a shard of this size.
    pub fn score(self) -> u32 {
        match self {
            ShardSize::Large => 20,
            ShardSize::Medium => 50,
            ShardSize::Small => 100,
        }
    }

    fn speed_range(self) -> (f32, f32) {
        match self {
            ShardSize::Large => (20.0, 40.0),
            ShardSize::Medium => (35.0, 65.0),
            ShardSize::Small => (55.0, 95.0),
        }
    }

    fn child(self) -> Option<ShardSize> {
        match self {
            ShardSize::Large => Some(ShardSize::Medium),
            ShardSize::Medium => Some(ShardSize::Small),
            ShardSize::Small => None,
        }
    }
}

/// Initial shard description for [`Game::from_layout`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShardInit {
    pub size: ShardSize,
    pub pos: (f32, f32),
    pub vel: (f32, f32),
}

/// A drifting shard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shard {
    pub size: ShardSize,
    pub pos: (f32, f32),
    pub vel: (f32, f32),
}

/// A bullet in flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bullet {
    pub pos: (f32, f32),
    pub vel: (f32, f32),
    /// Seconds since the bullet was fired.
    pub age: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct Ship {
    pos: (f32, f32),
    vel: (f32, f32),
    angle: f32,
    alive: bool,
    invulnerable: f32,
    respawn: f32,
}

impl Ship {
    fn start() -> Self {
        Ship {
            pos: SHIP_START,
            vel: (0.0, 0.0),
            angle: SHIP_START_ANGLE,
            alive: true,
            invulnerable: 0.0,
            respawn: 0.0,
        }
    }
}

/// Maps `v` into `[0, max)`.
fn wrap(v: f32, max: f32) -> f32 {
    let r = v.rem_euclid(max);
    // rem_euclid can round up to `max` for tiny negative inputs.
    if r >= max || !r.is_finite() { 0.0 } else { r }
}

fn wrap_pos(p: (f32, f32)) -> (f32, f32) {
    (wrap(p.0, FIELD_W), wrap(p.1, FIELD_H))
}

fn overlaps(a: (f32, f32), ra: f32, b: (f32, f32), rb: f32) -> bool {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    let r = ra + rb;
    dx * dx + dy * dy <= r * r
}

/// Adds `gain` to `score` (saturating) and grants one life per multiple of
/// [`EXTRA_LIFE_SCORE`] crossed, capped at [`MAX_LIVES`].
pub fn apply_score(score: u32, lives: u32, gain: u32) -> (u32, u32) {
    let new_score = score.saturating_add(gain);
    let crossed = new_score / EXTRA_LIFE_SCORE - score / EXTRA_LIFE_SCORE;
    let new_lives = lives.saturating_add(crossed).min(MAX_LIVES);
    (new_score, new_lives)
}

/// Lives after the ship is destroyed, and whether the game is over.
pub fn destroy_ship_lives(lives: u32) -> (u32, bool) {
    let new_lives = lives.saturating_sub(1);
    (new_lives, new_lives == 0)
}

/// The complete game state.
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    rng: Rng,
    ship: Ship,
    bullets: Vec<Bullet>,
    shards: Vec<Shard>,
    fire_cooldown: f32,
    wave_break: Option<f32>,
    score: u32,
    lives: u32,
    wave: u32,
    phase: Phase,
}

impl Game {
    fn empty(seed: u64) -> Self {
        Game {
            rng: Rng::new(seed),
            ship: Ship::start(),
            bullets: Vec::new(),
            shards: Vec::new(),
            fire_cooldown: 0.0,
            wave_break: None,
            score: 0,
            lives: START_LIVES,
            wave: 1,
            phase: Phase::Playing,
        }
    }

    /// Creates a game in wave 1 with its shards spawned from `seed`.
    pub fn new(seed: u64) -> Self {
        let mut game = Game::empty(seed);
        game.spawn_wave();
        game
    }

    /// Creates a wave 1 game with exactly the given shards and no spawned wave.
    pub fn from_layout(seed: u64, shards: &[ShardInit]) -> Self {
        let mut game = Game::empty(seed);
        game.shards = shards
            .iter()
            .map(|s| Shard {
                size: s.size,
                pos: s.pos,
                vel: s.vel,
            })
            .collect();
        game
    }

    fn random_velocity(&mut self, size: ShardSize) -> (f32, f32) {
        let degrees = self.rng.next_range(360);
        let angle = (degrees as f32).to_radians();
        let (min, max) = size.speed_range();
        let speed = min + (self.rng.next_range(1001) as f32 / 1000.0) * (max - min);
        (angle.cos() * speed, angle.sin() * speed)
    }

    fn spawn_wave(&mut self) {
        let count = (3 + self.wave).min(MAX_WAVE_SHARDS);
        for _ in 0..count {
            let side = self.rng.next_range(2);
            let x = if side == 0 { 0.0 } else { FIELD_W };
            let y = self.rng.next_range(240) as f32;
            let vel = self.random_velocity(ShardSize::Large);
            self.shards.push(Shard {
                size: ShardSize::Large,
                pos: (x, y),
                vel,
            });
        }
    }

    /// Advances the game by `dt` seconds (clamped to `0.0..=MAX_DT`).
    ///
    /// Returns [`GameError::NonFiniteDt`] and leaves the state unchanged when
    /// `dt` is NaN or infinite.
    pub fn tick(&mut self, dt: f32, input: Input) -> Result<(), GameError> {
        if !dt.is_finite() {
            return Err(GameError::NonFiniteDt);
        }
        let dt = dt.clamp(0.0, MAX_DT);

        // 1. Game over ignores everything.
        if self.phase == Phase::GameOver {
            return Ok(());
        }

        // 2. Timers.
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        for b in &mut self.bullets {
            b.age += dt;
        }
        self.ship.respawn = (self.ship.respawn - dt).max(0.0);
        self.ship.invulnerable = (self.ship.invulnerable - dt).max(0.0);
        if let Some(t) = self.wave_break.as_mut() {
            *t = (*t - dt).max(0.0);
        }

        // 3. Ship movement.
        if self.ship.alive {
            self.move_ship(dt, input);
        }

        // 4. Fire.
        if self.ship.alive
            && input.fire
            && self.fire_cooldown <= 0.0
            && self.bullets.len() < MAX_BULLETS
        {
            let (s, c) = self.ship.angle.sin_cos();
            self.bullets.push(Bullet {
                pos: wrap_pos((
                    self.ship.pos.0 + c * SHIP_RADIUS,
                    self.ship.pos.1 + s * SHIP_RADIUS,
                )),
                vel: (c * BULLET_SPEED, s * BULLET_SPEED),
                age: 0.0,
            });
            self.fire_cooldown = FIRE_COOLDOWN;
        }

        // 5. Bullets.
        for b in &mut self.bullets {
            b.pos = wrap_pos((b.pos.0 + b.vel.0 * dt, b.pos.1 + b.vel.1 * dt));
        }
        self.bullets.retain(|b| b.age < BULLET_LIFETIME);

        // 6. Shards.
        for s in &mut self.shards {
            s.pos = wrap_pos((s.pos.0 + s.vel.0 * dt, s.pos.1 + s.vel.1 * dt));
        }

        // 7. Bullet versus shard.
        self.bullet_hits();

        // 8. Ship versus shard.
        if self.ship.alive
            && self.ship.invulnerable <= 0.0
            && self
                .shards
                .iter()
                .any(|s| overlaps(self.ship.pos, SHIP_RADIUS, s.pos, s.size.radius()))
        {
            self.destroy_ship();
        }

        // 9. Respawn.
        if !self.ship.alive && self.lives > 0 && self.ship.respawn <= 0.0 {
            self.ship = Ship::start();
            self.ship.invulnerable = INVULNERABLE_TIME;
        }

        // 10. Wave check.
        if self.shards.is_empty() {
            match self.wave_break {
                None => self.wave_break = Some(WAVE_BREAK),
                Some(t) if t <= 0.0 => {
                    self.wave += 1;
                    self.wave_break = None;
                    self.spawn_wave();
                    for s in &mut self.shards {
                        s.pos = wrap_pos(s.pos);
                    }
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn move_ship(&mut self, dt: f32, input: Input) {
        let ship = &mut self.ship;
        if input.right && !input.left {
            ship.angle = wrap(ship.angle + TURN_SPEED * dt, TAU);
        } else if input.left && !input.right {
            ship.angle = wrap(ship.angle - TURN_SPEED * dt, TAU);
        }
        if input.thrust {
            let (s, c) = ship.angle.sin_cos();
            ship.vel.0 += c * THRUST * dt;
            ship.vel.1 += s * THRUST * dt;
        }
        let damp = (1.0 - DRAG * dt).max(0.0);
        ship.vel.0 *= damp;
        ship.vel.1 *= damp;
        let speed = ship.vel.0.hypot(ship.vel.1);
        if speed > MAX_SPEED {
            let k = MAX_SPEED / speed;
            ship.vel.0 *= k;
            ship.vel.1 *= k;
        }
        ship.pos = wrap_pos((ship.pos.0 + ship.vel.0 * dt, ship.pos.1 + ship.vel.1 * dt));
    }

    fn bullet_hits(&mut self) {
        let mut destroyed = vec![false; self.shards.len()];
        let mut spent = vec![false; self.bullets.len()];
        let mut order = Vec::new();
        for (bi, b) in self.bullets.iter().enumerate() {
            for (si, s) in self.shards.iter().enumerate() {
                if !destroyed[si] && overlaps(b.pos, BULLET_RADIUS, s.pos, s.size.radius()) {
                    destroyed[si] = true;
                    spent[bi] = true;
                    order.push(si);
                    break;
                }
            }
        }
        if order.is_empty() {
            return;
        }
        let mut children = Vec::new();
        for si in order {
            let parent = self.shards[si];
            let (score, lives) = apply_score(self.score, self.lives, parent.size.score());
            self.score = score;
            self.lives = lives;
            if let Some(child) = parent.size.child() {
                for _ in 0..2 {
                    let vel = self.random_velocity(child);
                    children.push(Shard {
                        size: child,
                        pos: parent.pos,
                        vel,
                    });
                }
            }
        }
        let shards = std::mem::take(&mut self.shards);
        self.shards = shards
            .into_iter()
            .zip(destroyed)
            .filter_map(|(s, d)| (!d).then_some(s))
            .chain(children)
            .collect();
        let bullets = std::mem::take(&mut self.bullets);
        self.bullets = bullets
            .into_iter()
            .zip(spent)
            .filter_map(|(b, used)| (!used).then_some(b))
            .collect();
    }

    fn destroy_ship(&mut self) {
        let (lives, over) = destroy_ship_lives(self.lives);
        self.lives = lives;
        self.ship.alive = false;
        self.ship.vel = (0.0, 0.0);
        self.ship.respawn = RESPAWN_DELAY;
        if over {
            self.phase = Phase::GameOver;
        }
    }

    /// Ship center.
    pub fn ship_pos(&self) -> (f32, f32) {
        self.ship.pos
    }
    /// Ship velocity.
    pub fn ship_vel(&self) -> (f32, f32) {
        self.ship.vel
    }
    /// Ship heading angle in `[0, 2*PI)`.
    pub fn ship_angle(&self) -> f32 {
        self.ship.angle
    }
    /// Whether the ship is alive.
    pub fn ship_alive(&self) -> bool {
        self.ship.alive
    }
    /// Whether the ship is currently invulnerable.
    pub fn ship_invulnerable(&self) -> bool {
        self.ship.invulnerable > 0.0
    }
    /// Bullets in flight.
    pub fn bullets(&self) -> &[Bullet] {
        &self.bullets
    }
    /// Shards alive.
    pub fn shards(&self) -> &[Shard] {
        &self.shards
    }
    /// Current score.
    pub fn score(&self) -> u32 {
        self.score
    }
    /// Lives remaining.
    pub fn lives(&self) -> u32 {
        self.lives
    }
    /// Current wave number, starting at 1.
    pub fn wave(&self) -> u32 {
        self.wave
    }
    /// Current phase.
    pub fn phase(&self) -> Phase {
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const DT: f32 = 0.016_666_668;

    fn held(segs: &[(&str, u32, u32)], frame: u32) -> Input {
        let mut i = Input::default();
        for &(name, a, b) in segs {
            if frame >= a && frame <= b {
                match name {
                    "Left" => i.left = true,
                    "Right" => i.right = true,
                    "Thrust" => i.thrust = true,
                    "Fire" => i.fire = true,
                    _ => {}
                }
            }
        }
        i
    }

    fn run(game: &mut Game, frames: u32, segs: &[(&str, u32, u32)]) {
        for f in 0..frames {
            assert_eq!(game.tick(DT, held(segs, f)), Ok(()));
        }
    }

    fn one(size: ShardSize, pos: (f32, f32), vel: (f32, f32)) -> [ShardInit; 1] {
        [ShardInit { size, pos, vel }]
    }

    fn speed(g: &Game) -> f32 {
        g.ship_vel().0.hypot(g.ship_vel().1)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 0.001
    }

    // ---- unit tests ----

    #[test]
    fn apply_score_grants_life_on_crossing() {
        assert_eq!(apply_score(4990, 3, 20), (5010, 4));
        assert_eq!(apply_score(5000, 3, 20), (5020, 3));
        assert_eq!(apply_score(4950, 5, 100), (5050, 5));
        assert_eq!(apply_score(u32::MAX - 5, 1, 100), (u32::MAX, 1));
    }

    #[test]
    fn destroy_ship_lives_transitions() {
        assert_eq!(destroy_ship_lives(3), (2, false));
        assert_eq!(destroy_ship_lives(1), (0, true));
        assert_eq!(destroy_ship_lives(0), (0, true));
    }

    #[test]
    fn wrap_stays_in_range() {
        assert_eq!(wrap(-1e-9, FIELD_W), 0.0);
        assert_eq!(wrap(FIELD_W, FIELD_W), 0.0);
        assert!(near(wrap(-1.0, FIELD_W), 319.0));
    }

    #[test]
    fn left_and_right_cancel() {
        let mut g = Game::new(1);
        let a = g.ship_angle();
        let i = Input {
            left: true,
            right: true,
            ..Input::default()
        };
        assert_eq!(g.tick(DT, i), Ok(()));
        assert_eq!(g.ship_angle(), a);
    }

    #[test]
    fn bullet_spawns_at_ship_nose_without_inheriting_velocity() {
        let mut g = Game::from_layout(1, &[]);
        let i = Input {
            fire: true,
            ..Input::default()
        };
        assert_eq!(g.tick(DT, i), Ok(()));
        let b = g.bullets()[0];
        assert!(near(b.vel.0, 0.0) && near(b.vel.1, -BULLET_SPEED));
        assert!(near(b.pos.0, 160.0));
        assert!(near(b.pos.1, 114.0 - BULLET_SPEED * DT));
    }

    #[test]
    fn new_game_starts_with_four_edge_shards() {
        let g = Game::new(99);
        assert_eq!(g.shards().len(), 4);
        assert!(
            g.shards()
                .iter()
                .all(|s| s.size == ShardSize::Large && (s.pos.0 == 0.0 || s.pos.0 == FIELD_W))
        );
    }

    #[test]
    fn invulnerable_ship_survives_contact() {
        let mut g = Game::from_layout(7, &one(ShardSize::Large, (160.0, 120.0), (0.0, 0.0)));
        run(&mut g, 1, &[]);
        assert!(!g.ship_alive());
        run(&mut g, 95, &[]);
        assert!(g.ship_alive());
        assert!(g.ship_invulnerable());
        assert_eq!(g.lives(), 2);
    }

    #[test]
    fn one_bullet_destroys_lowest_index_shard_only() {
        let layout = [
            ShardInit {
                size: ShardSize::Small,
                pos: (160.0, 60.0),
                vel: (0.0, 0.0),
            },
            ShardInit {
                size: ShardSize::Small,
                pos: (160.0, 60.0),
                vel: (0.0, 0.0),
            },
        ];
        let mut g = Game::from_layout(7, &layout);
        run(&mut g, 20, &[("Fire", 0, 0)]);
        assert_eq!(g.score(), 100);
        assert_eq!(g.shards().len(), 1);
    }

    #[test]
    fn extra_life_from_kills() {
        let mut g = Game::from_layout(7, &one(ShardSize::Small, (160.0, 60.0), (0.0, 0.0)));
        g.score = 4950;
        run(&mut g, 20, &[("Fire", 0, 0)]);
        assert_eq!(g.score(), 5050);
        assert_eq!(g.lives(), 4);
    }

    // ---- scenario replays ----

    #[test]
    fn sc1_new_game_idle() {
        let mut g = Game::new(1);
        run(&mut g, 60, &[]);
        assert_eq!(g.phase(), Phase::Playing);
        assert_eq!((g.score(), g.lives(), g.wave()), (0, 3, 1));
        assert_eq!(g.shards().len(), 4);
        assert!(g.shards().iter().all(|s| s.size == ShardSize::Large));
        assert_eq!(g.ship_pos(), (160.0, 120.0));
    }

    #[test]
    fn sc2_turn_left() {
        let mut g = Game::new(42);
        run(&mut g, 30, &[("Left", 0, 29)]);
        assert!(near(g.ship_angle(), 3.0 * PI / 2.0 - 1.75));
        assert!(near(g.ship_angle(), 2.96239));
    }

    #[test]
    fn sc3_thrust() {
        let mut g = Game::new(42);
        run(&mut g, 60, &[("Thrust", 0, 59)]);
        let (x, y) = g.ship_pos();
        assert!(near(x, 160.0));
        assert!((50.0..=75.0).contains(&y), "y = {y}");
        assert!(
            (110.0..=120.0).contains(&speed(&g)),
            "speed = {}",
            speed(&g)
        );
    }

    #[test]
    fn sc4_fire_cooldown() {
        let mut g = Game::new(42);
        run(&mut g, 30, &[("Fire", 0, 5), ("Fire", 20, 20)]);
        assert_eq!(g.bullets().len(), 2);
    }

    #[test]
    fn sc5_bullet_expires() {
        let mut g = Game::new(42);
        run(&mut g, 70, &[("Fire", 0, 0)]);
        assert!(g.bullets().is_empty());
    }

    #[test]
    fn sc6_large_shard_split() {
        let mut g = Game::from_layout(7, &one(ShardSize::Large, (160.0, 60.0), (0.0, 0.0)));
        run(&mut g, 20, &[("Fire", 0, 0)]);
        assert_eq!(g.score(), 20);
        assert_eq!(g.shards().len(), 2);
        assert!(g.shards().iter().all(|s| s.size == ShardSize::Medium));
        assert!(g.bullets().is_empty());
        assert_eq!(g.lives(), 3);
        assert_eq!(g.phase(), Phase::Playing);
    }

    #[test]
    fn sc7_small_shard_vanishes() {
        let mut g = Game::from_layout(7, &one(ShardSize::Small, (160.0, 60.0), (0.0, 0.0)));
        run(&mut g, 20, &[("Fire", 0, 0)]);
        assert_eq!(g.score(), 100);
        assert!(g.shards().is_empty());
        assert!(g.bullets().is_empty());
        assert_eq!(g.wave(), 1);
    }

    #[test]
    fn sc8_ship_destroyed() {
        let mut g = Game::from_layout(7, &one(ShardSize::Large, (160.0, 120.0), (0.0, 0.0)));
        run(&mut g, 1, &[]);
        assert_eq!(g.lives(), 2);
        assert!(!g.ship_alive());
        assert_eq!(g.phase(), Phase::Playing);
    }

    #[test]
    fn sc9_game_over() {
        let mut g = Game::from_layout(7, &one(ShardSize::Large, (160.0, 120.0), (0.0, 0.0)));
        run(&mut g, 3600, &[]);
        assert_eq!(g.phase(), Phase::GameOver);
        assert_eq!((g.lives(), g.score()), (0, 0));
    }

    #[test]
    fn sc10_next_wave() {
        let mut g = Game::from_layout(7, &one(ShardSize::Small, (160.0, 60.0), (0.0, 0.0)));
        run(&mut g, 120, &[("Fire", 0, 0)]);
        assert_eq!(g.score(), 100);
        assert_eq!(g.wave(), 2);
        assert_eq!(g.shards().len(), 5);
        assert_eq!(g.lives(), 3);
        assert!(g.shards().iter().all(|s| s.pos.0 < FIELD_W));
    }

    fn medium(pos: (f32, f32), vel: (f32, f32)) -> Game {
        Game::from_layout(3, &one(ShardSize::Medium, pos, vel))
    }

    #[test]
    fn sc11_sc12_dt_clamp() {
        let mut a = medium((100.0, 200.0), (40.0, 0.0));
        let mut b = a.clone();
        assert_eq!(a.tick(0.05, Input::default()), Ok(()));
        assert_eq!(b.tick(10.0, Input::default()), Ok(()));
        assert!(near(a.shards()[0].pos.0, 102.0) && near(a.shards()[0].pos.1, 200.0));
        assert_eq!(a, b);
    }

    #[test]
    fn sc13_nan_dt() {
        let mut g = medium((100.0, 200.0), (40.0, 0.0));
        let before = g.clone();
        assert_eq!(
            g.tick(f32::NAN, Input::default()),
            Err(GameError::NonFiniteDt)
        );
        assert_eq!(
            g.tick(f32::INFINITY, Input::default()),
            Err(GameError::NonFiniteDt)
        );
        assert_eq!(g, before);
    }

    #[test]
    fn negative_dt_is_zero() {
        let mut g = medium((100.0, 200.0), (40.0, 0.0));
        let before = g.clone();
        assert_eq!(g.tick(-1.0, Input::default()), Ok(()));
        assert_eq!(g, before);
    }

    #[test]
    fn sc14_wrap() {
        let mut g = medium((318.0, 100.0), (60.0, 0.0));
        run(&mut g, 10, &[]);
        assert_eq!(g.shards().len(), 1);
        assert!(near(g.shards()[0].pos.0, 8.0));
        assert!(near(g.shards()[0].pos.1, 100.0));
    }

    const DET_SEGS: [(&str, u32, u32); 6] = [
        ("Left", 0, 39),
        ("Thrust", 20, 199),
        ("Fire", 50, 300),
        ("Right", 320, 399),
        ("Thrust", 400, 499),
        ("Fire", 420, 599),
    ];

    #[test]
    fn det1_same_seed_same_state() {
        let mut a = Game::new(12345);
        let mut b = Game::new(12345);
        let mut c = Game::new(12346);
        run(&mut a, 600, &DET_SEGS);
        run(&mut b, 600, &DET_SEGS);
        run(&mut c, 600, &DET_SEGS);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn bnd1_thrust_stays_in_field() {
        let mut g = Game::new(1);
        for f in 0..600 {
            assert_eq!(g.tick(DT, held(&[("Thrust", 0, 599)], f)), Ok(()));
            assert_in_field(&g);
            assert!(speed(&g) <= MAX_SPEED + 0.001);
        }
    }

    #[test]
    fn bnd2_bullet_cap() {
        let mut g = Game::new(5);
        for f in 0..900 {
            assert_eq!(g.tick(DT, held(&[("Fire", 0, 899)], f)), Ok(()));
            assert!(g.bullets().len() <= MAX_BULLETS);
        }
    }

    #[test]
    fn bnd3_game_over_is_frozen() {
        let mut g = Game::from_layout(7, &one(ShardSize::Large, (160.0, 120.0), (0.0, 0.0)));
        run(&mut g, 3600, &[]);
        assert_eq!(g.phase(), Phase::GameOver);
        let frozen = g.clone();
        run(&mut g, 100, &[("Fire", 0, 10)]);
        assert_eq!(g, frozen);
    }

    // ---- proptest ----

    fn assert_in_field(g: &Game) {
        let inside = |p: (f32, f32)| (0.0..FIELD_W).contains(&p.0) && (0.0..FIELD_H).contains(&p.1);
        assert!(inside(g.ship_pos()));
        assert!(g.bullets().iter().all(|b| inside(b.pos)));
        assert!(g.shards().iter().all(|s| inside(s.pos)));
    }

    fn arb_input() -> impl Strategy<Value = Input> {
        (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
            |(left, right, thrust, fire)| Input {
                left,
                right,
                thrust,
                fire,
            },
        )
    }

    proptest! {
        #[test]
        fn invariants_hold(
            seed in any::<u64>(),
            dt in 0.0f32..=0.2,
            inputs in prop::collection::vec(arb_input(), 0..900),
        ) {
            let mut g = Game::new(seed);
            let mut last_score = 0;
            for input in inputs {
                let was_over = g.phase() == Phase::GameOver;
                let before = g.clone();
                prop_assert_eq!(g.tick(dt, input), Ok(()));
                // INV-1
                assert_in_field(&g);
                // INV-2
                prop_assert!(g.score() >= last_score);
                last_score = g.score();
                // INV-3
                prop_assert!(g.lives() <= MAX_LIVES);
                prop_assert_eq!(g.phase() == Phase::GameOver, g.lives() == 0);
                // INV-4
                prop_assert!(speed(&g) <= MAX_SPEED * 1.0001);
                // INV-5
                prop_assert!(g.bullets().len() <= MAX_BULLETS);
                prop_assert!(g.bullets().iter().all(|b| b.age < BULLET_LIFETIME));
                // INV-6
                prop_assert!(g.shards().len() <= 40);
                // INV-7
                if was_over {
                    prop_assert_eq!(&g, &before);
                }
                prop_assert!((0.0..TAU).contains(&g.ship_angle()));
            }
        }

        #[test]
        fn dt_above_max_equals_max(
            seed in any::<u64>(),
            dt in MAX_DT..=1000.0f32,
            inputs in prop::collection::vec(arb_input(), 0..60),
        ) {
            let mut a = Game::new(seed);
            let mut b = Game::new(seed);
            for input in inputs {
                prop_assert_eq!(a.tick(dt, input), Ok(()));
                prop_assert_eq!(b.tick(MAX_DT, input), Ok(()));
            }
            prop_assert_eq!(a, b);
        }

        #[test]
        fn non_finite_dt_leaves_state(seed in any::<u64>(), input in arb_input()) {
            let mut g = Game::new(seed);
            let before = g.clone();
            for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                prop_assert_eq!(g.tick(dt, input), Err(GameError::NonFiniteDt));
            }
            prop_assert_eq!(g, before);
        }

        #[test]
        fn extra_life_function_bounded(score in 0u32..100_000, gain in prop::sample::select(vec![20u32, 50, 100]), lives in 0..=MAX_LIVES) {
            let (s, l) = apply_score(score, lives, gain);
            prop_assert_eq!(s, score + gain);
            prop_assert!(l <= MAX_LIVES);
            prop_assert!(l >= lives);
        }
    }
}

/// Kani proof harnesses. Run with `cargo kani -p space-attack-core`.
#[cfg(kani)]
mod verification {
    use super::*;

    /// INV-9 and INV-3: scoring keeps lives within `0..=MAX_LIVES` and never
    /// lowers the score.
    #[kani::proof]
    #[kani::unwind(4)]
    fn score_gain_keeps_lives_bounded() {
        let score: u32 = kani::any();
        kani::assume(score < 100_000);
        let gain: u32 = kani::any();
        kani::assume(gain == 20 || gain == 50 || gain == 100);
        let lives: u32 = kani::any();
        kani::assume(lives <= MAX_LIVES);
        let (new_score, new_lives) = apply_score(score, lives, gain);
        assert!(new_score == score + gain);
        assert!(new_lives <= MAX_LIVES);
        assert!(new_lives >= lives);
    }

    /// INV-3: destroying the ship keeps lives in range and game over holds
    /// exactly when lives reach 0.
    #[kani::proof]
    #[kani::unwind(4)]
    fn ship_destruction_transition() {
        let lives: u32 = kani::any();
        kani::assume(lives <= MAX_LIVES);
        let (new_lives, over) = destroy_ship_lives(lives);
        assert!(new_lives <= MAX_LIVES);
        assert!(new_lives <= lives);
        assert!(over == (new_lives == 0));
    }
}
