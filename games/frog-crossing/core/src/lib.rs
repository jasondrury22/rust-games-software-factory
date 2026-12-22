//! Pure game logic for `frog-crossing`. No UI, WASM or filesystem dependencies.
//!
//! The front ends call [`Game::tick`] once per frame with the frame time and
//! the held [`Input`], and render from the public accessors on [`Game`].

use thiserror::Error;

/// Size of one grid cell in world units.
pub const CELL: f32 = 16.0;
/// Playfield width in world units (13 columns).
pub const FIELD_W: f32 = 208.0;
/// Playfield height in world units (13 rows).
pub const FIELD_H: f32 = 208.0;
/// Largest time step applied by a single [`Game::tick`], in seconds.
pub const MAX_DT: f32 = 0.05;
/// Time after a hop during which no further hop is accepted, in seconds.
pub const HOP_COOLDOWN: f32 = 0.12;
/// Life timer at the start of every life, in seconds.
pub const LIFE_TIME: f32 = 30.0;
/// Delay between a death and the respawn, in seconds.
pub const RESPAWN_DELAY: f32 = 1.0;
/// Lives at the start of a game.
pub const MAX_LIVES: u8 = 3;
/// Length of the ring that lane objects wrap around.
pub const RING_LEN: f32 = 272.0;
/// Lowest allowed lane object center (inclusive).
pub const RING_MIN: f32 = -32.0;
/// Highest allowed lane object center (exclusive).
pub const RING_MAX: f32 = 240.0;
/// Half-width of the frog.
pub const FROG_HALF_W: f32 = 6.0;
/// Frog start column.
pub const START_COL: u8 = 6;
/// Frog start row.
pub const START_ROW: u8 = 12;
/// Number of home bays.
pub const BAY_COUNT: usize = 5;
/// Columns of the home bays, left to right.
pub const BAY_COLS: [u8; BAY_COUNT] = [0, 3, 6, 9, 12];
/// Highest column index.
pub const MAX_COL: u8 = 12;
/// Highest row index.
pub const MAX_ROW: u8 = 12;

const POINTS_HOP: u32 = 10;
const POINTS_BAY: u32 = 50;
const POINTS_PER_SECOND: u32 = 10;
const POINTS_LEVEL: u32 = 1000;
const MAX_SPEED_LEVEL: u32 = 6;
const SPEED_STEP: f32 = 0.15;

/// One lane of the lane table.
struct Lane {
    row: u8,
    velocity: f32,
    length: f32,
    count: u32,
}

/// Lane table in `Game::new` placement order (row 11 first, row 1 last).
const LANES: [Lane; 10] = [
    Lane {
        row: 11,
        velocity: -24.0,
        length: 16.0,
        count: 3,
    },
    Lane {
        row: 10,
        velocity: 32.0,
        length: 16.0,
        count: 3,
    },
    Lane {
        row: 9,
        velocity: -40.0,
        length: 16.0,
        count: 4,
    },
    Lane {
        row: 8,
        velocity: 28.0,
        length: 32.0,
        count: 2,
    },
    Lane {
        row: 7,
        velocity: -56.0,
        length: 16.0,
        count: 2,
    },
    Lane {
        row: 5,
        velocity: 20.0,
        length: 48.0,
        count: 3,
    },
    Lane {
        row: 4,
        velocity: -28.0,
        length: 32.0,
        count: 4,
    },
    Lane {
        row: 3,
        velocity: 36.0,
        length: 64.0,
        count: 2,
    },
    Lane {
        row: 2,
        velocity: -24.0,
        length: 48.0,
        count: 3,
    },
    Lane {
        row: 1,
        velocity: 32.0,
        length: 32.0,
        count: 3,
    },
];

fn lane_for_row(row: u8) -> Option<&'static Lane> {
    LANES.iter().find(|l| l.row == row)
}

fn is_river(row: u8) -> bool {
    (1..=5).contains(&row)
}

fn is_road(row: u8) -> bool {
    (7..=11).contains(&row)
}

/// Errors returned by the game core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GameError {
    /// The supplied time step was NaN or infinite.
    #[error("time step is not finite")]
    NonFiniteDt,
    /// The layout passed to [`Game::from_layout`] breaks a layout rule.
    #[error("invalid layout")]
    InvalidLayout,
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

/// Held state of the four direction inputs for one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// Hop direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Game phase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Playing,
    GameOver,
}

/// Read-only view of the frog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frog {
    pub x: f32,
    pub row: u8,
    pub alive: bool,
}

/// Read-only view of a vehicle or log.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LaneObject {
    pub row: u8,
    pub x: f32,
    pub length: f32,
}

/// One lane object placed by [`Layout`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ObjectInit {
    pub row: u8,
    pub x: f32,
}

/// Starting state description for [`Game::from_layout`].
#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// Frog `(column, row)`.
    pub frog: (u8, u8),
    pub objects: Vec<ObjectInit>,
    pub filled_bays: [bool; BAY_COUNT],
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            frog: (START_COL, START_ROW),
            objects: Vec::new(),
            filled_bays: [false; BAY_COUNT],
        }
    }
}

/// Result of a frog arriving on the home row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HomeOutcome {
    /// The bay was empty and is now filled. Carries the new bay state.
    Filled([bool; BAY_COUNT]),
    /// The fill completed all five bays. The bays are cleared.
    LevelCleared,
    /// Hedge column or an already filled bay.
    Death,
}

/// Wraps a lane object center onto the ring `[-32.0, 240.0)`.
pub fn wrap(x: f32) -> f32 {
    let w = (x + RING_MIN.abs()).rem_euclid(RING_LEN) + RING_MIN;
    // Assumption: `rem_euclid` of a tiny negative value can round up to the
    // ring length in f32, which would give exactly 240.0. Fold it back.
    if w >= RING_MAX { RING_MIN } else { w }
}

/// Pure hop target on the grid: returns the new `(column, row)`.
/// Moves that would leave the grid keep the frog on the edge.
pub fn hop_target(col: u8, row: u8, dir: Dir) -> (u8, u8) {
    match dir {
        Dir::Up => (col, row.saturating_sub(1)),
        Dir::Down => (col, if row >= MAX_ROW { MAX_ROW } else { row + 1 }),
        Dir::Left => (col.saturating_sub(1), row),
        Dir::Right => (if col >= MAX_COL { MAX_COL } else { col + 1 }, row),
    }
}

/// Pure bay-fill function. `bays` must hold fewer than five filled bays.
pub fn fill_bay(bays: [bool; BAY_COUNT], col: u8) -> HomeOutcome {
    let mut i = 0;
    while i < BAY_COUNT {
        if BAY_COLS[i] == col {
            if bays[i] {
                return HomeOutcome::Death;
            }
            let mut next = bays;
            next[i] = true;
            if next.iter().all(|&b| b) {
                return HomeOutcome::LevelCleared;
            }
            return HomeOutcome::Filled(next);
        }
        i += 1;
    }
    HomeOutcome::Death
}

/// Pure life loss: returns the remaining lives and the resulting phase.
pub fn lose_life(lives: u8) -> (u8, Phase) {
    let lives = lives.saturating_sub(1);
    if lives == 0 {
        (0, Phase::GameOver)
    } else {
        (lives, Phase::Playing)
    }
}

fn speed_multiplier(level: u32) -> f32 {
    1.0 + SPEED_STEP * (level.min(MAX_SPEED_LEVEL) - 1) as f32
}

fn col_center(col: u8) -> f32 {
    col as f32 * CELL + CELL / 2.0
}

fn nearest_col(x: f32) -> u8 {
    let c = ((x - CELL / 2.0) / CELL).round();
    if c.is_nan() {
        return 0;
    }
    c.clamp(0.0, MAX_COL as f32) as u8
}

/// The whole game state.
#[derive(Clone, PartialEq, Debug)]
pub struct Game {
    // Held for determinism: all randomness comes from this seeded generator.
    // The spec uses it only while laying out `Game::new`.
    #[allow(dead_code)]
    rng: Rng,
    frog: Frog,
    objects: Vec<LaneObject>,
    score: u32,
    lives: u8,
    level: u32,
    life_timer: f32,
    cooldown: f32,
    respawn_timer: f32,
    furthest_row: u8,
    bays: [bool; BAY_COUNT],
    phase: Phase,
    prev_input: Input,
}

impl Game {
    /// Creates a game whose entire evolution is determined by `seed`.
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut objects = Vec::new();
        for lane in &LANES {
            let offset = rng.next_range(RING_LEN as u32) as f32;
            for i in 0..lane.count {
                objects.push(LaneObject {
                    row: lane.row,
                    x: wrap(offset + i as f32 * RING_LEN / lane.count as f32),
                    length: lane.length,
                });
            }
        }
        Self::build(rng, objects, Layout::default())
    }

    /// Creates a level 1 game with exactly the layout's objects and bays.
    pub fn from_layout(seed: u64, layout: &Layout) -> Result<Self, GameError> {
        let (col, row) = layout.frog;
        if col > MAX_COL || !(1..=MAX_ROW).contains(&row) {
            return Err(GameError::InvalidLayout);
        }
        if layout.filled_bays.iter().all(|&b| b) {
            return Err(GameError::InvalidLayout);
        }
        let mut objects = Vec::with_capacity(layout.objects.len());
        for o in &layout.objects {
            let lane = lane_for_row(o.row).ok_or(GameError::InvalidLayout)?;
            // `contains` is false for NaN, so NaN is rejected too.
            if !(RING_MIN..RING_MAX).contains(&o.x) {
                return Err(GameError::InvalidLayout);
            }
            objects.push(LaneObject {
                row: o.row,
                x: o.x,
                length: lane.length,
            });
        }
        Ok(Self::build(Rng::new(seed), objects, layout.clone()))
    }

    fn build(rng: Rng, objects: Vec<LaneObject>, layout: Layout) -> Self {
        let (col, row) = layout.frog;
        Game {
            rng,
            frog: Frog {
                x: col_center(col),
                row,
                alive: true,
            },
            objects,
            score: 0,
            lives: MAX_LIVES,
            level: 1,
            life_timer: LIFE_TIME,
            cooldown: 0.0,
            respawn_timer: 0.0,
            // Assumption: with a custom start row, the furthest row reached
            // starts at that row (it equals 12 for the default layout).
            furthest_row: row,
            bays: layout.filled_bays,
            phase: Phase::Playing,
            prev_input: Input::default(),
        }
    }

    pub fn frog(&self) -> Frog {
        self.frog
    }

    pub fn objects(&self) -> &[LaneObject] {
        &self.objects
    }

    pub fn score(&self) -> u32 {
        self.score
    }

    pub fn lives(&self) -> u8 {
        self.lives
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    /// Remaining life timer in seconds.
    pub fn timer(&self) -> f32 {
        self.life_timer
    }

    pub fn bays(&self) -> [bool; BAY_COUNT] {
        self.bays
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    fn lane_velocity(&self, row: u8) -> f32 {
        lane_for_row(row).map_or(0.0, |l| l.velocity * speed_multiplier(self.level))
    }

    fn add_score(&mut self, points: u32) {
        self.score = self.score.saturating_add(points);
    }

    fn kill_frog(&mut self) {
        let (lives, phase) = lose_life(self.lives);
        self.lives = lives;
        self.phase = phase;
        self.frog.alive = false;
        self.respawn_timer = RESPAWN_DELAY;
    }

    fn reset_frog(&mut self) {
        self.frog = Frog {
            x: col_center(START_COL),
            row: START_ROW,
            alive: true,
        };
        self.life_timer = LIFE_TIME;
        self.cooldown = 0.0;
        self.furthest_row = START_ROW;
    }

    /// Advances the game by `dt` seconds, clamped to `0.0..=MAX_DT`.
    ///
    /// Returns [`GameError::NonFiniteDt`] and leaves the state unchanged when
    /// `dt` is NaN or infinite.
    pub fn tick(&mut self, dt: f32, input: Input) -> Result<(), GameError> {
        if !dt.is_finite() {
            return Err(GameError::NonFiniteDt);
        }
        let dt = dt.clamp(0.0, MAX_DT);
        if self.phase == Phase::GameOver {
            return Ok(());
        }

        // Timers.
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.respawn_timer = (self.respawn_timer - dt).max(0.0);
        if self.frog.alive {
            self.life_timer = (self.life_timer - dt).max(0.0);
        }

        // Lane movement.
        let mult = speed_multiplier(self.level);
        for o in &mut self.objects {
            let v = lane_for_row(o.row).map_or(0.0, |l| l.velocity * mult);
            o.x = wrap(o.x + v * dt);
        }

        // Drift.
        if self.frog.alive && is_river(self.frog.row) {
            self.frog.x += self.lane_velocity(self.frog.row) * dt;
        }

        // Hop.
        let dir = self.pick_hop(input);
        self.prev_input = input;
        if let Some(dir) = dir {
            self.hop(dir);
        }

        self.run_checks();

        // Respawn.
        if !self.frog.alive && self.lives > 0 && self.respawn_timer <= 0.0 {
            self.reset_frog();
        }
        Ok(())
    }

    /// Picks the hop for this tick from rising edges, priority Up, Down,
    /// Left, Right. Returns `None` when no hop is allowed.
    fn pick_hop(&self, input: Input) -> Option<Dir> {
        if !self.frog.alive || self.cooldown > 0.0 {
            return None;
        }
        let prev = self.prev_input;
        if input.up && !prev.up {
            Some(Dir::Up)
        } else if input.down && !prev.down {
            Some(Dir::Down)
        } else if input.left && !prev.left {
            Some(Dir::Left)
        } else if input.right && !prev.right {
            Some(Dir::Right)
        } else {
            None
        }
    }

    fn hop(&mut self, dir: Dir) {
        match dir {
            Dir::Up | Dir::Down => {
                let col = nearest_col(self.frog.x);
                let (col, row) = hop_target(col, self.frog.row, dir);
                self.frog.x = col_center(col);
                self.frog.row = row;
                if dir == Dir::Up && row < self.furthest_row {
                    self.furthest_row = row;
                    self.add_score(POINTS_HOP);
                }
            }
            Dir::Left => self.frog.x = (self.frog.x - CELL).max(CELL / 2.0),
            Dir::Right => self.frog.x = (self.frog.x + CELL).min(FIELD_W - CELL / 2.0),
        }
        self.cooldown = HOP_COOLDOWN;
    }

    fn run_checks(&mut self) {
        if !self.frog.alive {
            return;
        }
        let row = self.frog.row;
        let fx = self.frog.x;

        if row == 0 {
            self.resolve_home();
        }
        if self.frog.alive && is_road(row) {
            let hit = self
                .objects
                .iter()
                .any(|o| o.row == row && (fx - o.x).abs() < FROG_HALF_W + o.length / 2.0);
            if hit {
                self.kill_frog();
            }
        }
        if self.frog.alive && is_river(row) {
            let supported = self
                .objects
                .iter()
                .any(|o| o.row == row && (fx - o.x).abs() <= o.length / 2.0);
            if !(0.0..FIELD_W).contains(&fx) || !supported {
                self.kill_frog();
            }
        }
        if self.frog.alive && self.life_timer <= 0.0 {
            self.kill_frog();
        }
    }

    fn resolve_home(&mut self) {
        let col = nearest_col(self.frog.x);
        match fill_bay(self.bays, col) {
            HomeOutcome::Death => self.kill_frog(),
            outcome => {
                let seconds = self.life_timer.floor() as u32;
                self.add_score(POINTS_BAY);
                self.add_score(POINTS_PER_SECOND.saturating_mul(seconds));
                match outcome {
                    HomeOutcome::Filled(next) => self.bays = next,
                    _ => {
                        self.add_score(POINTS_LEVEL);
                        self.level = self.level.saturating_add(1);
                        self.bays = [false; BAY_COUNT];
                    }
                }
                self.reset_frog();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const DT: f32 = 0.016_666_668;

    fn layout(frog: (u8, u8), objects: &[(u8, f32)]) -> Layout {
        Layout {
            frog,
            objects: objects
                .iter()
                .map(|&(row, x)| ObjectInit { row, x })
                .collect(),
            filled_bays: [false; BAY_COUNT],
        }
    }

    fn game(l: &Layout) -> Game {
        Game::from_layout(1, l).expect("valid layout")
    }

    fn frames(frames: &[u32]) -> Vec<u32> {
        frames.to_vec()
    }

    /// Runs `n` ticks, pressing each direction on the listed frames only.
    fn run(g: &mut Game, n: u32, up: &[u32], down: &[u32], left: &[u32], right: &[u32]) {
        for f in 0..n {
            let input = Input {
                up: up.contains(&f),
                down: down.contains(&f),
                left: left.contains(&f),
                right: right.contains(&f),
            };
            g.tick(DT, input).expect("finite dt");
        }
    }

    fn idle(g: &mut Game, n: u32) {
        run(g, n, &[], &[], &[], &[]);
    }

    fn every_ten(count: u32) -> Vec<u32> {
        (0..count).map(|i| i * 10).collect()
    }

    fn up_only() -> Input {
        Input {
            up: true,
            ..Input::default()
        }
    }

    fn count_in_row(g: &Game, row: u8) -> usize {
        g.objects().iter().filter(|o| o.row == row).count()
    }

    // ---- scenarios -------------------------------------------------------

    #[test]
    fn sc1_new_game_idle() {
        let mut g = Game::new(1);
        idle(&mut g, 60);
        assert_eq!(g.phase(), Phase::Playing);
        assert_eq!(g.lives(), 3);
        assert_eq!(g.score(), 0);
        assert_eq!(g.level(), 1);
        assert_eq!(g.bays(), [false; 5]);
        let f = g.frog();
        assert!(f.alive && f.row == 12);
        assert!((f.x - 104.0).abs() < 0.01);
        assert!((g.timer() - 29.0).abs() < 0.01);
        let rows = [11u8, 10, 9, 8, 7, 5, 4, 3, 2, 1];
        let counts = [3usize, 3, 4, 2, 2, 3, 4, 2, 3, 3];
        for (r, c) in rows.iter().zip(counts) {
            assert_eq!(count_in_row(&g, *r), c, "row {r}");
        }
    }

    #[test]
    fn sc2_up_hop_scores() {
        let mut g = game(&Layout::default());
        run(&mut g, 1, &[0], &[], &[], &[]);
        let f = g.frog();
        assert!(f.alive && f.row == 11);
        assert!((f.x - 104.0).abs() < 0.01);
        assert_eq!(g.score(), 10);
    }

    #[test]
    fn sc3_six_hops_reach_median() {
        let mut g = game(&Layout::default());
        run(&mut g, 60, &every_ten(6), &[], &[], &[]);
        assert!(g.frog().alive);
        assert_eq!(g.frog().row, 6);
        assert_eq!(g.score(), 60);
    }

    #[test]
    fn sc4_seventh_hop_drowns() {
        let mut g = game(&Layout::default());
        run(&mut g, 61, &every_ten(7), &[], &[], &[]);
        assert_eq!(g.lives(), 2);
        assert!(!g.frog().alive);
        assert_eq!(g.score(), 70);
    }

    #[test]
    fn sc5_vehicle_hits_frog() {
        let mut g = game(&layout((6, 12), &[(11, 104.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert_eq!(g.lives(), 2);
        assert!(!g.frog().alive);
        assert_eq!(g.score(), 10);
        assert!((g.objects()[0].x - 103.6).abs() < 0.01);
    }

    #[test]
    fn sc6_vehicle_misses_frog() {
        let mut g = game(&layout((6, 12), &[(11, 74.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert!(g.frog().alive);
        assert_eq!(g.frog().row, 11);
        assert_eq!(g.lives(), 3);
        assert_eq!(g.score(), 10);
    }

    #[test]
    fn sc7_log_carries_frog() {
        let mut g = game(&layout((6, 12), &[(5, 104.0)]));
        run(&mut g, 121, &every_ten(7), &[], &[], &[]);
        let f = g.frog();
        assert!(f.alive);
        assert_eq!(f.row, 5);
        assert!((f.x - 124.0).abs() < 0.01);
        assert_eq!(g.score(), 70);
    }

    #[test]
    fn sc8_log_carries_frog_off_field() {
        let mut g = game(&layout((6, 12), &[(5, 104.0)]));
        run(&mut g, 400, &every_ten(7), &[], &[], &[]);
        assert_eq!(g.lives(), 2);
        assert!(!g.frog().alive);
    }

    #[test]
    fn sc9_timer_death() {
        let mut g = game(&Layout::default());
        idle(&mut g, 1830);
        assert_eq!(g.lives(), 2);
        assert!(!g.frog().alive);
    }

    #[test]
    fn sc10_respawn() {
        let mut g = game(&Layout::default());
        idle(&mut g, 1900);
        let f = g.frog();
        assert!(f.alive && f.row == 12);
        assert!((f.x - 104.0).abs() < 0.01);
        assert_eq!(g.lives(), 2);
        assert!((28.0..=30.0).contains(&g.timer()));
    }

    #[test]
    fn sc11_game_over_after_three_timeouts() {
        let mut g = game(&Layout::default());
        idle(&mut g, 5600);
        assert_eq!(g.phase(), Phase::GameOver);
        assert_eq!(g.lives(), 0);
        assert_eq!(g.score(), 0);
    }

    #[test]
    fn sc12_fill_empty_bay() {
        let mut g = game(&layout((6, 1), &[(1, 104.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert_eq!(g.score(), 350);
        assert_eq!(g.bays(), [false, false, true, false, false]);
        let f = g.frog();
        assert!(f.alive && f.row == 12);
        assert!((f.x - 104.0).abs() < 0.01);
        assert!((g.timer() - 30.0).abs() < 0.01);
        assert_eq!(g.lives(), 3);
    }

    #[test]
    fn sc13_hedge_kills() {
        let mut g = game(&layout((5, 1), &[(1, 88.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert_eq!(g.lives(), 2);
        assert!(!g.frog().alive);
        assert_eq!(g.score(), 10);
        assert_eq!(g.bays(), [false; 5]);
    }

    #[test]
    fn sc14_level_clear() {
        let mut l = layout((9, 1), &[(1, 152.0)]);
        l.filled_bays = [true, true, true, false, true];
        let mut g = game(&l);
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert_eq!(g.score(), 1350);
        assert_eq!(g.level(), 2);
        assert_eq!(g.bays(), [false; 5]);
        let f = g.frog();
        assert!(f.alive && f.row == 12);
        assert!((f.x - 104.0).abs() < 0.01);
        assert_eq!(g.lives(), 3);
    }

    fn det_script() -> (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) {
        (
            frames(&[
                0, 10, 20, 40, 50, 70, 80, 90, 100, 120, 130, 140, 150, 160, 170, 180,
            ]),
            frames(&[110]),
            frames(&[30]),
            frames(&[60]),
        )
    }

    fn det_run(seed: u64) -> Game {
        let (u, d, l, r) = det_script();
        let mut g = Game::new(seed);
        run(&mut g, 600, &u, &d, &l, &r);
        g
    }

    #[test]
    fn det1_same_seed_same_state_other_seed_differs() {
        assert_eq!(det_run(12345), det_run(12345));
        assert_ne!(det_run(12345), det_run(12346));
    }

    #[test]
    fn bnd1_left_edge() {
        let mut g = game(&Layout::default());
        run(&mut g, 80, &[], &[], &every_ten(8), &[]);
        assert!(g.frog().alive);
        assert!((g.frog().x - 8.0).abs() < 0.01);
        assert_eq!(g.frog().row, 12);
    }

    #[test]
    fn bnd2_right_edge() {
        let mut g = game(&Layout::default());
        run(&mut g, 80, &[], &[], &[], &every_ten(8));
        assert!(g.frog().alive);
        assert!((g.frog().x - 200.0).abs() < 0.01);
    }

    #[test]
    fn bnd3_down_at_bottom() {
        let mut g = game(&Layout::default());
        run(&mut g, 1, &[], &[0], &[], &[]);
        assert!(g.frog().alive);
        assert_eq!(g.frog().row, 12);
        assert_eq!(g.score(), 0);
    }

    #[test]
    fn bnd4_large_dt_clamps() {
        let l = layout((6, 12), &[(11, 104.0)]);
        let mut big = game(&l);
        let mut capped = game(&l);
        big.tick(10.0, Input::default()).expect("finite");
        capped.tick(MAX_DT, Input::default()).expect("finite");
        assert!((big.objects()[0].x - 102.8).abs() < 0.01);
        assert_eq!(big, capped);
    }

    #[test]
    fn bnd5_nan_dt_rejected() {
        let mut g = game(&layout((6, 12), &[(11, 104.0)]));
        let before = g.clone();
        assert_eq!(
            g.tick(f32::NAN, Input::default()),
            Err(GameError::NonFiniteDt)
        );
        assert_eq!(
            g.tick(f32::INFINITY, up_only()),
            Err(GameError::NonFiniteDt)
        );
        assert_eq!(g, before);
    }

    #[test]
    fn bnd6_game_over_is_frozen() {
        let mut g = game(&Layout::default());
        idle(&mut g, 5600);
        let before = g.clone();
        run(&mut g, 100, &[0, 10], &[], &[], &[]);
        assert_eq!(g, before);
    }

    #[test]
    fn bnd7_invalid_layouts() {
        let bad = [
            layout((6, 12), &[(0, 104.0)]),
            layout((6, 12), &[(6, 104.0)]),
            layout((6, 12), &[(12, 104.0)]),
            layout((6, 12), &[(11, 240.0)]),
            layout((6, 12), &[(11, -32.5)]),
            layout((6, 12), &[(11, f32::NAN)]),
            layout((13, 12), &[]),
            layout((6, 0), &[]),
            layout((6, 13), &[]),
            Layout {
                filled_bays: [true; 5],
                ..Layout::default()
            },
        ];
        for l in &bad {
            assert_eq!(Game::from_layout(1, l), Err(GameError::InvalidLayout));
        }
        assert!(Game::from_layout(1, &layout((6, 12), &[(11, -32.0)])).is_ok());
    }

    // ---- unit tests ------------------------------------------------------

    #[test]
    fn new_game_initial_state() {
        let g = Game::new(9);
        assert_eq!(g.phase(), Phase::Playing);
        assert_eq!(g.lives(), MAX_LIVES);
        assert_eq!(g.timer(), LIFE_TIME);
        assert_eq!(g.objects().len(), 29);
        assert!(g.objects().iter().all(|o| (-32.0..240.0).contains(&o.x)));
    }

    #[test]
    fn holding_input_hops_once() {
        let mut g = game(&Layout::default());
        for _ in 0..30 {
            g.tick(DT, up_only()).expect("finite");
        }
        assert_eq!(g.frog().row, 11);
        assert_eq!(g.score(), 10);
    }

    #[test]
    fn hop_priority_up_over_others() {
        let mut g = game(&Layout::default());
        let all = Input {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        g.tick(DT, all).expect("finite");
        assert_eq!(g.frog().row, 11);
        assert!((g.frog().x - 104.0).abs() < 0.01);
    }

    #[test]
    fn cooldown_refuses_early_hop_but_updates_prev_input() {
        let mut g = game(&Layout::default());
        g.tick(DT, up_only()).expect("finite");
        g.tick(DT, Input::default()).expect("finite");
        // Press again 2 ticks later: still within the 0.12 s cooldown.
        g.tick(DT, up_only()).expect("finite");
        assert_eq!(g.frog().row, 11);
        // Holding does not hop later, because prev_input saw the press.
        for _ in 0..20 {
            g.tick(DT, up_only()).expect("finite");
        }
        assert_eq!(g.frog().row, 11);
    }

    #[test]
    fn revisiting_row_scores_once() {
        let mut g = game(&layout((6, 11), &[]));
        run(&mut g, 31, &[0, 20], &[10], &[], &[]);
        // 11 -> 10 (+10), 10 -> 11, 11 -> 10 (no points, row 10 reached).
        assert_eq!(g.frog().row, 10);
        assert_eq!(g.score(), 10);
    }

    #[test]
    fn vertical_hop_snaps_to_column() {
        let mut g = game(&Layout::default());
        run(&mut g, 1, &[], &[], &[0], &[]);
        assert!((g.frog().x - 88.0).abs() < 0.01);
        let l = layout((6, 6), &[]);
        let mut g = game(&l);
        g.frog.x = 100.0;
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert!((g.frog().x - 104.0).abs() < 0.01);
    }

    #[test]
    fn vehicle_collision_boundary_is_strict() {
        // Frog 104, vehicle length 16: collides when distance < 14.
        let mut g = game(&layout((6, 11), &[(11, 118.0)]));
        g.objects[0].x = 118.0;
        // Vehicle moves left 0.4 so distance becomes 13.6 (< 14): death.
        idle(&mut g, 1);
        assert!(!g.frog().alive);
        let mut g = game(&layout((6, 11), &[(11, 118.5)]));
        idle(&mut g, 1);
        // distance 14.1 - 0.4 = 14.1 is not below 14.
        assert!(g.frog().alive);
    }

    #[test]
    fn log_support_boundary_is_inclusive() {
        // Log length 48, half 24. Frog at 104 and the log at 128 (distance
        // 24) after movement supports the frog; stationary reference below.
        let mut g = game(&layout((6, 6), &[(5, 128.0)]));
        g.objects[0].x = 128.0;
        g.tick(0.0, up_only()).expect("finite");
        assert!(g.frog().alive);
        let mut g = game(&layout((6, 6), &[(5, 128.1)]));
        g.tick(0.0, up_only()).expect("finite");
        assert!(!g.frog().alive);
    }

    #[test]
    fn filled_bay_kills() {
        let mut l = layout((6, 1), &[(1, 104.0)]);
        l.filled_bays = [false, false, true, false, false];
        let mut g = game(&l);
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert!(!g.frog().alive);
        assert_eq!(g.lives(), 2);
        assert_eq!(g.bays(), [false, false, true, false, false]);
    }

    #[test]
    fn respawn_resets_state() {
        let mut g = game(&layout((6, 12), &[(11, 104.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert!(!g.frog().alive);
        idle(&mut g, 65);
        let f = g.frog();
        assert!(f.alive && f.row == 12);
        // The frog respawns a few ticks before the run ends.
        assert!((29.5..=30.0).contains(&g.timer()));
    }

    #[test]
    fn dead_frog_cannot_hop() {
        let mut g = game(&layout((6, 12), &[(11, 104.0)]));
        run(&mut g, 1, &[0], &[], &[], &[]);
        g.tick(DT, Input::default()).expect("finite");
        g.tick(DT, up_only()).expect("finite");
        assert!(!g.frog().alive);
        assert_eq!(g.score(), 10);
    }

    #[test]
    fn last_life_lost_is_game_over() {
        let mut g = game(&Layout::default());
        g.lives = 1;
        g.life_timer = 0.01;
        idle(&mut g, 2);
        assert_eq!(g.phase(), Phase::GameOver);
        assert_eq!(g.lives(), 0);
        assert!(!g.frog().alive);
    }

    #[test]
    fn level_speeds_up_lanes() {
        assert_eq!(speed_multiplier(1), 1.0);
        assert!((speed_multiplier(2) - 1.15).abs() < 1e-6);
        assert_eq!(speed_multiplier(6), speed_multiplier(50));
    }

    #[test]
    fn wrap_stays_on_ring() {
        assert_eq!(wrap(240.0), -32.0);
        assert_eq!(wrap(-32.0), -32.0);
        assert!((wrap(-33.0) - 239.0).abs() < 1e-4);
        assert!(wrap(-1e-9 - 32.0) < 240.0);
    }

    #[test]
    fn score_saturates() {
        let mut g = game(&Layout::default());
        g.score = u32::MAX - 5;
        run(&mut g, 1, &[0], &[], &[], &[]);
        assert_eq!(g.score(), u32::MAX);
    }

    #[test]
    fn pure_helpers() {
        assert_eq!(hop_target(0, 0, Dir::Left), (0, 0));
        assert_eq!(hop_target(12, 12, Dir::Right), (12, 12));
        assert_eq!(hop_target(5, 12, Dir::Down), (5, 12));
        assert_eq!(hop_target(5, 5, Dir::Up), (5, 4));
        assert_eq!(fill_bay([false; 5], 5), HomeOutcome::Death);
        assert_eq!(
            fill_bay([false; 5], 3),
            HomeOutcome::Filled([false, true, false, false, false])
        );
        assert_eq!(
            fill_bay([true, true, true, true, false], 12),
            HomeOutcome::LevelCleared
        );
        assert_eq!(lose_life(3), (2, Phase::Playing));
        assert_eq!(lose_life(1), (0, Phase::GameOver));
    }

    // ---- proptest --------------------------------------------------------

    fn input_strategy() -> impl Strategy<Value = Input> {
        (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
            |(up, down, left, right)| Input {
                up,
                down,
                left,
                right,
            },
        )
    }

    proptest! {
        #[test]
        fn invariants_hold(
            seed in any::<u64>(),
            dt in 0.0f32..=0.2,
            inputs in prop::collection::vec(input_strategy(), 0..900),
        ) {
            let mut g = Game::new(seed);
            let mut last_score = 0;
            for input in inputs {
                prop_assert!(g.tick(dt, input).is_ok());
                let f = g.frog();
                if f.alive {
                    prop_assert!((1..=12).contains(&f.row));
                    prop_assert!((0.0..FIELD_W).contains(&f.x));
                    if f.row >= 6 {
                        prop_assert!((8.0..=200.0).contains(&f.x));
                    }
                }
                for o in g.objects() {
                    prop_assert!((-32.0..240.0).contains(&o.x));
                }
                prop_assert!(g.score() >= last_score);
                last_score = g.score();
                prop_assert!(g.lives() <= MAX_LIVES);
                prop_assert_eq!(g.phase() == Phase::GameOver, g.lives() == 0);
                prop_assert!((0.0..=LIFE_TIME).contains(&g.timer()));
                prop_assert!(g.bays().iter().filter(|&&b| b).count() < 5);
                prop_assert_eq!(g.objects().len(), 29);
            }
            for (row, count) in [(11u8, 3usize), (10, 3), (9, 4), (8, 2), (7, 2),
                (5, 3), (4, 4), (3, 2), (2, 3), (1, 3)] {
                prop_assert_eq!(count_in_row(&g, row), count);
            }
        }

        #[test]
        fn dt_above_max_equals_max(
            seed in any::<u64>(),
            big in 0.05f32..=0.2,
            prefix in prop::collection::vec(input_strategy(), 0..200),
            input in input_strategy(),
        ) {
            let mut a = Game::new(seed);
            for i in &prefix {
                a.tick(DT, *i).expect("finite");
            }
            let mut b = a.clone();
            a.tick(big, input).expect("finite");
            b.tick(MAX_DT, input).expect("finite");
            prop_assert_eq!(a, b);
        }

        #[test]
        fn game_over_never_changes(
            seed in any::<u64>(),
            dt in 0.0f32..=0.2,
            inputs in prop::collection::vec(input_strategy(), 1..50),
        ) {
            let mut g = Game::new(seed);
            for _ in 0..2000 {
                g.tick(MAX_DT, Input::default()).expect("finite");
            }
            prop_assert_eq!(g.phase(), Phase::GameOver);
            let before = g.clone();
            for i in inputs {
                g.tick(dt, i).expect("finite");
                prop_assert_eq!(&g, &before);
            }
        }

        #[test]
        fn non_finite_dt_changes_nothing(seed in any::<u64>(), input in input_strategy()) {
            let mut g = Game::new(seed);
            let before = g.clone();
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                prop_assert_eq!(g.tick(bad, input), Err(GameError::NonFiniteDt));
            }
            prop_assert_eq!(g, before);
        }

        #[test]
        fn negative_dt_is_zero(seed in any::<u64>(), dt in -10.0f32..0.0) {
            let mut a = Game::new(seed);
            let mut b = a.clone();
            a.tick(dt, Input::default()).expect("finite");
            b.tick(0.0, Input::default()).expect("finite");
            prop_assert_eq!(a, b);
        }

        #[test]
        fn wrap_is_in_range(x in -1000.0f32..1000.0) {
            let w = wrap(x);
            prop_assert!((-32.0..240.0).contains(&w));
        }
    }
}

/// Kani proof harnesses. Run with `cargo kani -p frog-crossing-core`.
#[cfg(kani)]
mod verification {
    use super::*;

    /// INV-9: the hop target stays on the grid.
    #[kani::proof]
    #[kani::unwind(6)]
    fn hop_target_stays_on_grid() {
        let col: u8 = kani::any();
        let row: u8 = kani::any();
        kani::assume(col <= MAX_COL && row <= MAX_ROW);
        let dir: Dir = kani::any();
        let (c, r) = hop_target(col, row, dir);
        assert!(c <= MAX_COL && r <= MAX_ROW);
    }

    /// INV-6: a bay fill never leaves five filled bays.
    #[kani::proof]
    #[kani::unwind(6)]
    fn fill_bay_never_fills_all() {
        let bays: [bool; BAY_COUNT] = kani::any();
        let col: u8 = kani::any();
        kani::assume(col <= MAX_COL);
        kani::assume(!bays.iter().all(|&b| b));
        if let HomeOutcome::Filled(next) = fill_bay(bays, col) {
            assert!(!next.iter().all(|&b| b));
        }
    }

    /// INV-4: lives stay in range and the phase matches lives.
    #[kani::proof]
    #[kani::unwind(6)]
    fn lose_life_matches_phase() {
        let lives: u8 = kani::any();
        kani::assume(lives <= MAX_LIVES);
        let (next, phase) = lose_life(lives);
        assert!(next <= MAX_LIVES);
        assert!((phase == Phase::GameOver) == (next == 0));
    }
}
