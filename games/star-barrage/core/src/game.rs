//! Game state and rules.

use crate::{Color, DrawCommand, FIELD_H, FIELD_W, Input, Rng};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Playing,
    GameOver,
    Won,
}

/// Maximum time step accepted by `tick`, in seconds.
const MAX_DT: f32 = 0.1;
const STARTING_LIVES: u32 = 3;

const PLAYER_W: f32 = 13.0;
const PLAYER_H: f32 = 8.0;
const PLAYER_Y: f32 = 232.0;
const PLAYER_SPEED: f32 = 100.0;

const BULLET_W: f32 = 1.0;
const BULLET_H: f32 = 4.0;
const PLAYER_BULLET_SPEED: f32 = 220.0;

const SHIELD_COUNT: usize = 4;
const SHIELD_COLS: usize = 11;
const SHIELD_ROWS: usize = 8;
const SHIELD_CELL: f32 = 2.0;
const SHIELD_Y: f32 = 200.0;

const RAIDER_ROWS: usize = 5;
const RAIDER_COLS: usize = 11;
const RAIDER_W: f32 = 12.0;
const RAIDER_H: f32 = 8.0;
const RAIDER_STEP_X: f32 = 16.0;
const RAIDER_STEP_Y: f32 = 16.0;
const FORMATION_START_X: f32 = 26.0;
const FORMATION_START_Y: f32 = 40.0;
const FORMATION_DROP: f32 = 8.0;
const RAIDER_BASE_SPEED: f32 = 10.0;
const RAIDER_SPEED_GAIN: f32 = 1.5;
const RAIDER_TOTAL: u32 = (RAIDER_ROWS * RAIDER_COLS) as u32;

const RAIDER_BULLET_SPEED: f32 = 80.0;
const RAIDER_BULLET_MAX: usize = 3;
const RAIDER_FIRE_COOLDOWN: f32 = 1.0;

/// Horizontal formation speed in units/s for a given number of living raiders.
/// Non-increasing in `alive`: fewer raiders means a faster march.
fn formation_speed(alive: u32) -> f32 {
    let dead = RAIDER_TOTAL.saturating_sub(alive.min(RAIDER_TOTAL));
    RAIDER_BASE_SPEED + RAIDER_SPEED_GAIN * dead as f32
}

#[derive(Clone, PartialEq, Debug)]
struct Formation {
    alive: [[bool; RAIDER_COLS]; RAIDER_ROWS],
    origin_x: f32,
    origin_y: f32,
    /// +1.0 moving right, -1.0 moving left.
    dir: f32,
}

impl Formation {
    fn new() -> Self {
        Formation {
            alive: [[true; RAIDER_COLS]; RAIDER_ROWS],
            origin_x: FORMATION_START_X,
            origin_y: FORMATION_START_Y,
            dir: 1.0,
        }
    }

    fn alive_count(&self) -> u32 {
        self.alive.iter().flatten().filter(|&&a| a).count() as u32
    }

    /// Column range (min, max) containing living raiders.
    fn alive_columns(&self) -> Option<(usize, usize)> {
        let has = |c: usize| (0..RAIDER_ROWS).any(|r| self.alive[r][c]);
        let min = (0..RAIDER_COLS).find(|&c| has(c))?;
        let max = (0..RAIDER_COLS).rev().find(|&c| has(c))?;
        Some((min, max))
    }

    /// Top-left position of the raider at `(row, col)`.
    fn position(&self, row: usize, col: usize) -> (f32, f32) {
        (
            self.origin_x + col as f32 * RAIDER_STEP_X,
            self.origin_y + row as f32 * RAIDER_STEP_Y,
        )
    }

    /// Marches horizontally; on touching an edge, clamps, drops one step and reverses.
    fn advance(&mut self, dt: f32) {
        let Some((min_c, max_c)) = self.alive_columns() else {
            return;
        };
        let speed = formation_speed(self.alive_count());
        self.origin_x += self.dir * speed * dt;

        let left = self.origin_x + min_c as f32 * RAIDER_STEP_X;
        let right = self.origin_x + max_c as f32 * RAIDER_STEP_X + RAIDER_W;
        if self.dir > 0.0 && right >= FIELD_W {
            self.origin_x -= right - FIELD_W;
            self.origin_y += FORMATION_DROP;
            self.dir = -1.0;
        } else if self.dir < 0.0 && left <= 0.0 {
            self.origin_x -= left;
            self.origin_y += FORMATION_DROP;
            self.dir = 1.0;
        }
    }

    /// Picks the `n`-th living raider (row-major) and returns its position.
    fn nth_alive_position(&self, n: u32) -> Option<(f32, f32)> {
        let mut i = 0;
        for r in 0..RAIDER_ROWS {
            for c in 0..RAIDER_COLS {
                if self.alive[r][c] {
                    if i == n {
                        return Some(self.position(r, c));
                    }
                    i += 1;
                }
            }
        }
        None
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Bullet {
    x: f32,
    y: f32,
    vy: f32,
}

#[derive(Clone, PartialEq, Debug)]
struct Player {
    x: f32,
    lives: u32,
    score: u32,
}

#[derive(Clone, PartialEq, Debug)]
struct Shield {
    x: f32,
    y: f32,
    cols: usize,
    rows: usize,
    cells: Vec<bool>,
}

impl Shield {
    fn new(x: f32, y: f32) -> Self {
        Shield {
            x,
            y,
            cols: SHIELD_COLS,
            rows: SHIELD_ROWS,
            cells: vec![true; SHIELD_COLS * SHIELD_ROWS],
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Game {
    player: Player,
    player_bullet: Option<Bullet>,
    raider_bullets: Vec<Bullet>,
    formation: Formation,
    raider_fire_cooldown: f32,
    shields: Vec<Shield>,
    rng: Rng,
    seed: u64,
    phase: Phase,
}

fn initial_shields() -> Vec<Shield> {
    let width = SHIELD_COLS as f32 * SHIELD_CELL;
    let gap = (FIELD_W - SHIELD_COUNT as f32 * width) / (SHIELD_COUNT as f32 + 1.0);
    (0..SHIELD_COUNT)
        .map(|i| Shield::new(gap + i as f32 * (width + gap), SHIELD_Y))
        .collect()
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Game {
            player: Player {
                x: (FIELD_W - PLAYER_W) / 2.0,
                lives: STARTING_LIVES,
                score: 0,
            },
            player_bullet: None,
            raider_bullets: Vec::new(),
            formation: Formation::new(),
            raider_fire_cooldown: RAIDER_FIRE_COOLDOWN,
            shields: initial_shields(),
            rng: Rng::new(seed),
            seed,
            phase: Phase::Playing,
        }
    }

    /// Advances the game by `dt` seconds. `dt` is clamped to `[0.0, 0.1]`; NaN counts as 0.
    pub fn tick(&mut self, dt: f32, input: Input) {
        if self.phase != Phase::Playing {
            return;
        }
        let dt = if dt.is_nan() {
            0.0
        } else {
            dt.clamp(0.0, MAX_DT)
        };

        // Cannon movement.
        let dir = (input.right as i32 - input.left as i32) as f32;
        self.player.x = (self.player.x + dir * PLAYER_SPEED * dt).clamp(0.0, FIELD_W - PLAYER_W);

        // Move the existing bullet; drop it once fully above the Playfield.
        if let Some(b) = self.player_bullet.as_mut() {
            b.y += b.vy * dt;
            if b.y + BULLET_H < 0.0 {
                self.player_bullet = None;
            }
        }

        // Raiders march.
        self.formation.advance(dt);

        // Move raider bullets; remove those past the bottom of the Playfield.
        for b in &mut self.raider_bullets {
            b.y += b.vy * dt;
        }
        self.raider_bullets.retain(|b| b.y <= FIELD_H);

        // Collisions, scoring and Phase transitions for bullets that have moved.
        self.resolve_collisions(dt);
        if self.phase != Phase::Playing {
            return;
        }

        // Fire.
        if input.fire && self.player_bullet.is_none() {
            self.player_bullet = Some(Bullet {
                x: self.player.x + (PLAYER_W - BULLET_W) / 2.0,
                y: PLAYER_Y - BULLET_H,
                vy: -PLAYER_BULLET_SPEED,
            });
        }

        // Raider fire: cooldown, cap, random living shooter.
        self.raider_fire_cooldown = (self.raider_fire_cooldown - dt).max(0.0);
        if self.raider_fire_cooldown <= 0.0 && self.raider_bullets.len() < RAIDER_BULLET_MAX {
            let alive = self.formation.alive_count();
            if alive > 0 {
                let n = self.rng.next_range(alive);
                if let Some((x, y)) = self.formation.nth_alive_position(n) {
                    self.raider_bullets.push(Bullet {
                        x: x + (RAIDER_W - BULLET_W) / 2.0,
                        y: y + RAIDER_H,
                        vy: RAIDER_BULLET_SPEED,
                    });
                    self.raider_fire_cooldown = RAIDER_FIRE_COOLDOWN;
                }
            }
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn score(&self) -> u32 {
        self.player.score
    }

    pub fn lives(&self) -> u32 {
        self.player.lives
    }

    /// Rebuilds the initial state from the stored seed. No-op while `Playing`.
    pub fn restart(&mut self) {
        if self.phase != Phase::Playing {
            *self = Game::new(self.seed);
        }
    }

    /// Filled rectangles for the current frame, back to front, all clipped to the Playfield.
    pub fn draw_commands(&self) -> Vec<DrawCommand> {
        const BACKGROUND: Color = Color { r: 0, g: 0, b: 0 };
        const CANNON: Color = Color { r: 0, g: 255, b: 0 };
        const SHIELD: Color = Color { r: 0, g: 160, b: 0 };
        const PLAYER_SHOT: Color = Color {
            r: 255,
            g: 255,
            b: 255,
        };
        const RAIDER_SHOT: Color = Color {
            r: 255,
            g: 80,
            b: 80,
        };

        let mut out = Vec::new();
        let mut push = |rect: Rect, color: Color| {
            if let Some(cmd) = clip_to_field(rect, color) {
                out.push(cmd);
            }
        };

        push((0.0, 0.0, FIELD_W, FIELD_H), BACKGROUND);
        push((self.player.x, PLAYER_Y, PLAYER_W, PLAYER_H), CANNON);

        for r in 0..RAIDER_ROWS {
            for c in 0..RAIDER_COLS {
                if self.formation.alive[r][c] {
                    let (x, y) = self.formation.position(r, c);
                    push((x, y, RAIDER_W, RAIDER_H), raider_color(r));
                }
            }
        }

        if let Some(b) = &self.player_bullet {
            push((b.x, b.y, BULLET_W, BULLET_H), PLAYER_SHOT);
        }
        for b in &self.raider_bullets {
            push((b.x, b.y, BULLET_W, BULLET_H), RAIDER_SHOT);
        }

        for s in &self.shields {
            for row in 0..s.rows {
                for col in 0..s.cols {
                    if s.cells[row * s.cols + col] {
                        push(
                            (
                                s.x + col as f32 * SHIELD_CELL,
                                s.y + row as f32 * SHIELD_CELL,
                                SHIELD_CELL,
                                SHIELD_CELL,
                            ),
                            SHIELD,
                        );
                    }
                }
            }
        }
        out
    }

    /// Resolves bullet collisions, then updates the Phase.
    /// Bullet rectangles are swept over the distance moved this tick so fast
    /// bullets cannot tunnel through thin targets.
    fn resolve_collisions(&mut self, dt: f32) {
        // Player bullet: shield cells first (they sit below the raiders), then raiders.
        if let Some(b) = self.player_bullet.clone() {
            let rect = swept_rect(&b, dt);
            if destroy_shield_cell(&mut self.shields, rect, true) || self.kill_raider_at(rect) {
                self.player_bullet = None;
            }
        }

        // Raider bullets: shield cells, then the cannon.
        let cannon = (self.player.x, PLAYER_Y, PLAYER_W, PLAYER_H);
        let mut remaining = Vec::with_capacity(self.raider_bullets.len());
        for b in std::mem::take(&mut self.raider_bullets) {
            let rect = swept_rect(&b, dt);
            if destroy_shield_cell(&mut self.shields, rect, false) {
                continue;
            }
            if overlaps(rect, cannon) {
                self.player.lives = self.player.lives.saturating_sub(1);
                continue;
            }
            remaining.push(b);
        }
        self.raider_bullets = remaining;

        // Phase transitions. Losing takes precedence over winning.
        let invaded = (0..RAIDER_ROWS).any(|r| {
            (0..RAIDER_COLS).any(|c| {
                self.formation.alive[r][c] && self.formation.position(r, c).1 + RAIDER_H >= PLAYER_Y
            })
        });
        if self.player.lives == 0 || invaded {
            self.phase = Phase::GameOver;
        } else if self.formation.alive_count() == 0 {
            self.phase = Phase::Won;
        }
    }

    /// Kills the first living raider overlapping `rect` and awards its row points.
    fn kill_raider_at(&mut self, rect: Rect) -> bool {
        for r in 0..RAIDER_ROWS {
            for c in 0..RAIDER_COLS {
                if !self.formation.alive[r][c] {
                    continue;
                }
                let (x, y) = self.formation.position(r, c);
                if overlaps(rect, (x, y, RAIDER_W, RAIDER_H)) {
                    self.formation.alive[r][c] = false;
                    self.player.score += row_points(r);
                    return true;
                }
            }
        }
        false
    }
}

/// Axis-aligned rectangle as `(x, y, w, h)`.
type Rect = (f32, f32, f32, f32);

fn overlaps(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Bullet rectangle covering both its previous and current position.
fn swept_rect(b: &Bullet, dt: f32) -> Rect {
    let prev_y = b.y - b.vy * dt;
    let top = b.y.min(prev_y);
    let bottom = b.y.max(prev_y) + BULLET_H;
    (b.x, top, BULLET_W, bottom - top)
}

/// Intersects `rect` with the Playfield; `None` if nothing remains.
fn clip_to_field(rect: Rect, color: Color) -> Option<DrawCommand> {
    let x0 = rect.0.max(0.0);
    let y0 = rect.1.max(0.0);
    let x1 = (rect.0 + rect.2).min(FIELD_W);
    let y1 = (rect.1 + rect.3).min(FIELD_H);
    if x1 > x0 && y1 > y0 {
        Some(DrawCommand {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
            color,
        })
    } else {
        None
    }
}

fn raider_color(row: usize) -> Color {
    match row {
        0 => Color {
            r: 255,
            g: 0,
            b: 255,
        },
        1 | 2 => Color {
            r: 0,
            g: 255,
            b: 255,
        },
        _ => Color {
            r: 255,
            g: 255,
            b: 0,
        },
    }
}

/// Points for killing an raider in `row` (0 is the top row).
fn row_points(row: usize) -> u32 {
    match row {
        0 => 30,
        1 | 2 => 20,
        _ => 10,
    }
}

/// Destroys one living shield cell overlapping `rect`. Prefers the cell the
/// bullet reaches first: the bottom-most for upward bullets, top-most otherwise.
fn destroy_shield_cell(shields: &mut [Shield], rect: Rect, moving_up: bool) -> bool {
    for s in shields.iter_mut() {
        let rows: Vec<usize> = if moving_up {
            (0..s.rows).rev().collect()
        } else {
            (0..s.rows).collect()
        };
        for row in rows {
            for col in 0..s.cols {
                let i = row * s.cols + col;
                if !s.cells[i] {
                    continue;
                }
                let cell = (
                    s.x + col as f32 * SHIELD_CELL,
                    s.y + row as f32 * SHIELD_CELL,
                    SHIELD_CELL,
                    SHIELD_CELL,
                );
                if overlaps(rect, cell) {
                    s.cells[i] = false;
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left() -> Input {
        Input {
            left: true,
            ..Input::default()
        }
    }
    fn right() -> Input {
        Input {
            right: true,
            ..Input::default()
        }
    }
    fn fire() -> Input {
        Input {
            fire: true,
            ..Input::default()
        }
    }

    #[test]
    fn new_game_initial_state() {
        let g = Game::new(1);
        assert_eq!(g.player.lives, 3);
        assert_eq!(g.player.score, 0);
        assert_eq!(g.phase(), Phase::Playing);
        assert!(g.player_bullet.is_none());
        assert_eq!(g.shields.len(), 4);
        assert!(g.shields.iter().all(|s| s.cells.iter().all(|&c| c)));
    }

    #[test]
    fn cannon_moves_by_speed_times_dt() {
        let mut g = Game::new(1);
        let x0 = g.player.x;
        g.tick(0.05, right());
        assert!((g.player.x - (x0 + 5.0)).abs() < 1e-4);
        g.tick(0.05, left());
        assert!((g.player.x - x0).abs() < 1e-4);
    }

    #[test]
    fn cannon_is_clamped_to_playfield() {
        let mut g = Game::new(1);
        for _ in 0..100 {
            g.tick(0.1, left());
        }
        assert_eq!(g.player.x, 0.0);
        for _ in 0..100 {
            g.tick(0.1, right());
        }
        assert_eq!(g.player.x, FIELD_W - PLAYER_W);
    }

    #[test]
    fn fire_spawns_single_bullet_that_moves_up_and_is_removed() {
        let mut g = Game::new(1);
        g.tick(0.0, fire());
        let y0 = g.player_bullet.as_ref().expect("bullet").y;
        g.tick(0.05, fire());
        let b = g.player_bullet.as_ref().expect("still one bullet");
        assert!(b.y < y0);
        for _ in 0..100 {
            g.tick(0.1, Input::default());
        }
        assert!(g.player_bullet.is_none());
    }

    #[test]
    fn dt_is_clamped_and_nan_is_zero() {
        let mut a = Game::new(1);
        let mut b = Game::new(1);
        a.tick(5.0, right());
        b.tick(0.1, right());
        assert_eq!(a, b);

        let mut c = Game::new(1);
        c.tick(f32::NAN, right());
        assert_eq!(c, Game::new(1));
        c.tick(-1.0, right());
        assert_eq!(c, Game::new(1));
    }

    #[test]
    fn formation_starts_5_by_11_all_alive() {
        let g = Game::new(1);
        assert_eq!(g.formation.alive.len(), 5);
        assert_eq!(g.formation.alive[0].len(), 11);
        assert_eq!(g.formation.alive_count(), 55);
    }

    #[test]
    fn speed_is_monotonic_in_alive_count() {
        for a in 0..55 {
            assert!(formation_speed(a) >= formation_speed(a + 1));
        }
    }

    #[test]
    fn formation_drops_and_reverses_at_right_edge() {
        let mut g = Game::new(1);
        let y0 = g.formation.origin_y;
        for _ in 0..200 {
            g.tick(0.1, Input::default());
            if g.formation.dir < 0.0 {
                break;
            }
        }
        assert_eq!(g.formation.dir, -1.0);
        assert_eq!(g.formation.origin_y, y0 + FORMATION_DROP);
        let right = g.formation.origin_x + 10.0 * RAIDER_STEP_X + RAIDER_W;
        assert!(right <= FIELD_W + 1e-3);
    }

    #[test]
    fn formation_reverses_at_left_edge() {
        let mut g = Game::new(1);
        g.formation.dir = -1.0;
        for _ in 0..200 {
            g.tick(0.1, Input::default());
            if g.formation.dir > 0.0 {
                break;
            }
        }
        assert_eq!(g.formation.dir, 1.0);
        assert!(g.formation.origin_x >= -1e-3);
    }

    #[test]
    fn raider_bullets_capped_and_removed_at_bottom() {
        let mut g = Game::new(3);
        let mut saw_bullet = false;
        for _ in 0..400 {
            g.tick(0.1, Input::default());
            assert!(g.raider_bullets.len() <= RAIDER_BULLET_MAX);
            assert!(g.raider_bullets.iter().all(|b| b.y <= FIELD_H));
            saw_bullet |= !g.raider_bullets.is_empty();
        }
        assert!(saw_bullet);
    }

    #[test]
    fn raider_bullet_waits_for_cooldown() {
        let mut g = Game::new(3);
        g.tick(0.1, Input::default());
        assert!(g.raider_bullets.is_empty());
    }

    fn bullet_at(x: f32, y: f32, vy: f32) -> Bullet {
        Bullet { x, y, vy }
    }

    #[test]
    fn row_points_values() {
        let pts: Vec<u32> = (0..5).map(row_points).collect();
        assert_eq!(pts, vec![30, 20, 20, 10, 10]);
    }

    #[test]
    fn player_bullet_kills_raider_and_scores() {
        let mut g = Game::new(1);
        let (x, y) = g.formation.position(0, 3);
        g.player_bullet = Some(bullet_at(x + 5.0, y + 2.0, -PLAYER_BULLET_SPEED));
        g.tick(0.0, Input::default());
        assert!(!g.formation.alive[0][3]);
        assert_eq!(g.player.score, 30);
        assert!(g.player_bullet.is_none());
        assert_eq!(g.phase(), Phase::Playing);
    }

    #[test]
    fn raider_bullet_hits_cannon() {
        let mut g = Game::new(1);
        g.raider_bullets.push(bullet_at(
            g.player.x + 3.0,
            PLAYER_Y + 1.0,
            RAIDER_BULLET_SPEED,
        ));
        g.tick(0.0, Input::default());
        assert_eq!(g.player.lives, 2);
        assert!(g.raider_bullets.is_empty());
        assert_eq!(g.phase(), Phase::Playing);
    }

    #[test]
    fn last_life_lost_is_game_over() {
        let mut g = Game::new(1);
        g.player.lives = 1;
        g.raider_bullets.push(bullet_at(
            g.player.x + 3.0,
            PLAYER_Y + 1.0,
            RAIDER_BULLET_SPEED,
        ));
        g.tick(0.0, Input::default());
        assert_eq!(g.player.lives, 0);
        assert_eq!(g.phase(), Phase::GameOver);
    }

    #[test]
    fn raider_reaching_cannon_row_is_game_over() {
        let mut g = Game::new(1);
        g.formation.origin_y = PLAYER_Y - RAIDER_H - 4.0 * RAIDER_STEP_Y;
        g.tick(0.0, Input::default());
        assert_eq!(g.phase(), Phase::GameOver);
    }

    #[test]
    fn no_raiders_is_won() {
        let mut g = Game::new(1);
        g.formation.alive = [[false; RAIDER_COLS]; RAIDER_ROWS];
        g.tick(0.0, Input::default());
        assert_eq!(g.phase(), Phase::Won);
    }

    #[test]
    fn bullets_destroy_shield_cells() {
        let mut g = Game::new(1);
        let (sx, sy) = (g.shields[0].x, g.shields[0].y);
        g.player_bullet = Some(bullet_at(sx + 0.5, sy + 15.0, -PLAYER_BULLET_SPEED));
        g.raider_bullets.push(bullet_at(
            g.shields[1].x + 0.5,
            g.shields[1].y + 0.5,
            RAIDER_BULLET_SPEED,
        ));
        g.tick(0.0, Input::default());
        assert!(g.player_bullet.is_none());
        assert!(g.raider_bullets.is_empty());
        assert_eq!(g.shields[0].cells.iter().filter(|&&c| !c).count(), 1);
        assert!(!g.shields[0].cells[(SHIELD_ROWS - 1) * SHIELD_COLS]);
        assert_eq!(g.shields[1].cells.iter().filter(|&&c| !c).count(), 1);
        assert!(!g.shields[1].cells[0]);
    }

    #[test]
    fn restart_resets_when_ended_and_is_noop_while_playing() {
        let mut g = Game::new(7);
        g.tick(0.1, right());
        let playing = g.clone();
        g.restart();
        assert_eq!(g, playing);

        for phase in [Phase::GameOver, Phase::Won] {
            g.phase = phase;
            g.player.score = 50;
            g.restart();
            assert_eq!(g, Game::new(7));
            g.tick(0.1, right());
        }
    }

    #[test]
    fn accessors_report_state() {
        let mut g = Game::new(1);
        assert_eq!((g.score(), g.lives(), g.phase()), (0, 3, Phase::Playing));
        g.player.score = 40;
        g.player.lives = 2;
        assert_eq!((g.score(), g.lives()), (40, 2));
    }

    #[test]
    fn draw_commands_cover_scene_inside_playfield() {
        let mut g = Game::new(1);
        let cmds = g.draw_commands();
        // background + cannon + 55 raiders + 4 shields * 88 cells
        assert_eq!(cmds.len(), 1 + 1 + 55 + 4 * 88);
        assert_eq!(
            (cmds[0].x, cmds[0].y, cmds[0].w, cmds[0].h),
            (0.0, 0.0, FIELD_W, FIELD_H)
        );

        g.player_bullet = Some(bullet_at(10.0, -2.0, -PLAYER_BULLET_SPEED));
        g.raider_bullets
            .push(bullet_at(10.0, FIELD_H - 1.0, RAIDER_BULLET_SPEED));
        g.formation.alive[0][0] = false;
        g.shields[0].cells[0] = false;
        let cmds = g.draw_commands();
        assert_eq!(cmds.len(), 1 + 1 + 54 + 2 + 4 * 88 - 1);
        for c in cmds {
            assert!(c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= FIELD_W && c.y + c.h <= FIELD_H);
        }
    }

    #[test]
    fn tick_ignored_when_not_playing() {
        for phase in [Phase::GameOver, Phase::Won] {
            let mut g = Game::new(1);
            g.phase = phase;
            let before = g.clone();
            g.tick(
                0.1,
                Input {
                    left: true,
                    right: false,
                    fire: true,
                },
            );
            assert_eq!(g, before);
        }
    }
}

/// Kani proof harnesses. Run with `cargo kani -p star-barrage-core`.
///
/// Float inputs are bounded and NaN-free to keep the solver fast.
#[cfg(kani)]
mod verification {
    use super::*;

    fn any_rect() -> Rect {
        let r: Rect = (kani::any(), kani::any(), kani::any(), kani::any());
        for v in [r.0, r.1, r.2, r.3] {
            kani::assume(v > -1000.0 && v < 1000.0);
        }
        r
    }

    fn any_formation() -> Formation {
        let mut f = Formation::new();
        f.alive = kani::any();
        f
    }

    /// Fewer living raiders never means a slower march.
    #[kani::proof]
    fn formation_speed_is_non_increasing() {
        let a: u32 = kani::any();
        let b: u32 = kani::any();
        kani::assume(a <= b);
        assert!(formation_speed(a) >= formation_speed(b));
        assert!(formation_speed(a) >= RAIDER_BASE_SPEED);
    }

    #[kani::proof]
    fn row_points_are_ten_twenty_or_thirty() {
        let p = row_points(kani::any());
        assert!(p == 10 || p == 20 || p == 30);
    }

    /// `alive_columns` is `None` exactly when no raider lives, and otherwise
    /// brackets every living raider.
    #[kani::proof]
    #[kani::unwind(57)]
    fn alive_columns_bracket_living_raiders() {
        let f = any_formation();
        match f.alive_columns() {
            None => assert!(f.alive_count() == 0),
            Some((min, max)) => {
                assert!(min <= max && max < RAIDER_COLS);
                assert!((0..RAIDER_ROWS).any(|r| f.alive[r][min]));
                assert!((0..RAIDER_ROWS).any(|r| f.alive[r][max]));
                for r in 0..RAIDER_ROWS {
                    for c in 0..RAIDER_COLS {
                        if f.alive[r][c] {
                            assert!(min <= c && c <= max);
                        }
                    }
                }
            }
        }
    }

    /// `nth_alive_position` finds a raider exactly when `n` is below the
    /// living count.
    #[kani::proof]
    #[kani::unwind(57)]
    fn nth_alive_position_matches_alive_count() {
        let f = any_formation();
        let n: u32 = kani::any();
        assert!(f.nth_alive_position(n).is_some() == (n < f.alive_count()));
    }

    #[kani::proof]
    fn overlaps_is_symmetric() {
        let a = any_rect();
        let b = any_rect();
        assert!(overlaps(a, b) == overlaps(b, a));
    }

    /// A swept bullet rectangle contains the bullet's current top edge and
    /// has positive height.
    #[kani::proof]
    fn swept_rect_covers_bullet() {
        let b = Bullet {
            x: 0.0,
            y: kani::any(),
            vy: kani::any(),
        };
        let dt: f32 = kani::any();
        kani::assume(b.y > -1000.0 && b.y < 1000.0);
        kani::assume(b.vy > -300.0 && b.vy < 300.0);
        kani::assume(dt >= 0.0 && dt <= MAX_DT);
        let r = swept_rect(&b, dt);
        assert!(r.1 <= b.y);
        assert!(r.3 > 0.0);
    }

    /// A clipped rectangle always lies inside the playfield and is non-empty.
    #[kani::proof]
    fn clip_to_field_stays_in_field() {
        let rect = any_rect();
        let color = Color { r: 0, g: 0, b: 0 };
        if let Some(c) = clip_to_field(rect, color) {
            assert!(c.x >= 0.0 && c.y >= 0.0);
            assert!(c.x < FIELD_W && c.y < FIELD_H);
            assert!(c.w > 0.0 && c.h > 0.0);
        }
    }
}
