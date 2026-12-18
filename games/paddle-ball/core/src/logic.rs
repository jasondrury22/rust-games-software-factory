//! Pure Paddle Ball game rules. This module does not call any macroquad APIs, so
//! every function here can be tested without a window or graphics context.

pub const WINDOW_WIDTH: f32 = 800.0;
pub const WINDOW_HEIGHT: f32 = 600.0;
pub const PADDLE_WIDTH: f32 = 15.0;
pub const PADDLE_HEIGHT: f32 = 100.0;
/// Horizontal gap between a paddle and its window edge.
pub const PADDLE_MARGIN: f32 = 20.0;
pub const BALL_SIZE: f32 = 15.0;
pub const PADDLE_SPEED: f32 = 400.0; // pixels/sec
pub const INITIAL_BALL_SPEED: f32 = 400.0; // pixels/sec
pub const MAX_BALL_SPEED: f32 = 900.0; // pixels/sec
pub const BALL_SPEED_UP_FACTOR: f32 = 1.05;
/// Bounce angle (from horizontal) for a hit at the very edge of a paddle.
pub const MAX_BOUNCE_ANGLE: f32 = std::f32::consts::FRAC_PI_3; // 60 degrees
pub const WINNING_SCORE: u32 = 11;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Playing,
    WinnerScreen { winner: Side },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Paddle {
    /// Top-left y coordinate. The x coordinate is fixed per side.
    pub y: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ball {
    /// Top-left x coordinate.
    pub x: f32,
    /// Top-left y coordinate.
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct GameState {
    pub phase: Phase,
    pub left_paddle: Paddle,
    pub right_paddle: Paddle,
    pub ball: Ball,
    pub left_score: u32,
    pub right_score: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir {
    Up,
    Down,
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub left_dir: Dir,
    pub right_dir: Dir,
    pub any_key_just_pressed: bool,
}

/// Source of randomness, injected so tests can be deterministic.
pub trait RandomSource {
    /// Returns true/false with ~50% probability, used to pick serve direction.
    fn next_bool(&mut self) -> bool;
}

/// Fixed x coordinate (left edge) of the paddle on the given side.
pub fn paddle_x(side: Side) -> f32 {
    match side {
        Side::Left => PADDLE_MARGIN,
        Side::Right => WINDOW_WIDTH - PADDLE_MARGIN - PADDLE_WIDTH,
    }
}

fn centered_paddle() -> Paddle {
    Paddle {
        y: (WINDOW_HEIGHT - PADDLE_HEIGHT) / 2.0,
    }
}

fn centered_ball(vx: f32) -> Ball {
    Ball {
        x: (WINDOW_WIDTH - BALL_SIZE) / 2.0,
        y: (WINDOW_HEIGHT - BALL_SIZE) / 2.0,
        vx,
        vy: 0.0,
    }
}

/// Creates the state for a fresh match. The ball sits at the center; the
/// first serve direction is applied by the caller via `serve_ball` if needed.
pub fn new_game() -> GameState {
    GameState {
        phase: Phase::Playing,
        left_paddle: centered_paddle(),
        right_paddle: centered_paddle(),
        ball: centered_ball(INITIAL_BALL_SPEED),
        left_score: 0,
        right_score: 0,
    }
}

/// Moves a single paddle by `PADDLE_SPEED * dt` in the given direction,
/// then clamps it to stay fully inside [0, WINDOW_HEIGHT].
pub fn move_paddle(paddle: Paddle, dir: Dir, dt: f32) -> Paddle {
    let dy = match dir {
        Dir::Up => -PADDLE_SPEED * dt,
        Dir::Down => PADDLE_SPEED * dt,
        Dir::None => return paddle,
    };
    Paddle {
        y: (paddle.y + dy).clamp(0.0, WINDOW_HEIGHT - PADDLE_HEIGHT),
    }
}

/// Produces the ball for the start of a round: centered, at
/// `INITIAL_BALL_SPEED`, horizontal direction chosen via `rng`.
pub fn serve_ball(rng: &mut dyn RandomSource) -> Ball {
    let vx = if rng.next_bool() {
        INITIAL_BALL_SPEED
    } else {
        -INITIAL_BALL_SPEED
    };
    centered_ball(vx)
}

/// Advances the ball by `vx * dt, vy * dt` with no collision handling.
pub fn advance_ball(ball: Ball, dt: f32) -> Ball {
    Ball {
        x: ball.x + ball.vx * dt,
        y: ball.y + ball.vy * dt,
        ..ball
    }
}

/// Reflects vertical velocity if the ball has reached the top or bottom
/// edge, and clamps the position back inside the window.
pub fn resolve_wall_collision(ball: Ball) -> Ball {
    if ball.y <= 0.0 {
        Ball {
            y: 0.0,
            vy: ball.vy.abs(),
            ..ball
        }
    } else if ball.y + BALL_SIZE >= WINDOW_HEIGHT {
        Ball {
            y: WINDOW_HEIGHT - BALL_SIZE,
            vy: -ball.vy.abs(),
            ..ball
        }
    } else {
        ball
    }
}

/// If `ball` overlaps `paddle` on `side`, returns a ball that is pushed
/// outside the paddle, travelling away from it, with a bounce angle set by
/// the hit offset and speed increased up to `MAX_BALL_SPEED`. Otherwise the
/// ball is returned unchanged.
pub fn resolve_paddle_collision(ball: Ball, paddle: Paddle, side: Side) -> Ball {
    let px = paddle_x(side);
    let overlaps = ball.x < px + PADDLE_WIDTH
        && ball.x + BALL_SIZE > px
        && ball.y < paddle.y + PADDLE_HEIGHT
        && ball.y + BALL_SIZE > paddle.y;
    if !overlaps {
        return ball;
    }

    // Offset in [-1, 1]: 0 at the paddle center, +/-1 at its edges.
    let ball_center = ball.y + BALL_SIZE / 2.0;
    let paddle_center = paddle.y + PADDLE_HEIGHT / 2.0;
    let half_reach = (PADDLE_HEIGHT + BALL_SIZE) / 2.0;
    let offset = ((ball_center - paddle_center) / half_reach).clamp(-1.0, 1.0);
    let angle = offset * MAX_BOUNCE_ANGLE;

    let speed = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
    let new_speed = (speed * BALL_SPEED_UP_FACTOR).min(MAX_BALL_SPEED);

    // Reverse the horizontal direction of travel.
    let dir_x = if ball.vx > 0.0 {
        -1.0
    } else if ball.vx < 0.0 {
        1.0
    } else {
        // Stationary horizontally: send it away from the paddle.
        match side {
            Side::Left => 1.0,
            Side::Right => -1.0,
        }
    };
    let x = match side {
        Side::Left => px + PADDLE_WIDTH,
        Side::Right => px - BALL_SIZE,
    };

    Ball {
        x,
        y: ball.y,
        vx: dir_x * new_speed * angle.cos(),
        vy: new_speed * angle.sin(),
    }
}

/// Returns the side that scored if the ball has fully passed the left or
/// right edge of the window, else `None`.
pub fn check_scoring(ball: &Ball) -> Option<Side> {
    if ball.x + BALL_SIZE < 0.0 {
        Some(Side::Right)
    } else if ball.x > WINDOW_WIDTH {
        Some(Side::Left)
    } else {
        None
    }
}

/// Returns the winner if a score has reached `WINNING_SCORE`, else `None`.
pub fn check_winner(left_score: u32, right_score: u32) -> Option<Side> {
    if left_score >= WINNING_SCORE {
        Some(Side::Left)
    } else if right_score >= WINNING_SCORE {
        Some(Side::Right)
    } else {
        None
    }
}

/// Returns true if a key that was held when the winner screen appeared
/// should still block a restart, given whether it is currently held.
pub fn is_suppressed(key_was_held_at_entry: bool, currently_held: bool) -> bool {
    key_was_held_at_entry && currently_held
}

/// Applies one frame of simulation to `state`.
pub fn update(state: &mut GameState, input: Input, dt: f32, rng: &mut dyn RandomSource) {
    match state.phase {
        Phase::WinnerScreen { .. } => {
            if input.any_key_just_pressed {
                state.left_score = 0;
                state.right_score = 0;
                state.left_paddle = centered_paddle();
                state.right_paddle = centered_paddle();
                state.ball = serve_ball(rng);
                state.phase = Phase::Playing;
            }
        }
        Phase::Playing => {
            state.left_paddle = move_paddle(state.left_paddle, input.left_dir, dt);
            state.right_paddle = move_paddle(state.right_paddle, input.right_dir, dt);

            let mut ball = advance_ball(state.ball, dt);
            ball = resolve_wall_collision(ball);
            ball = resolve_paddle_collision(ball, state.left_paddle, Side::Left);
            ball = resolve_paddle_collision(ball, state.right_paddle, Side::Right);
            state.ball = ball;

            if let Some(scorer) = check_scoring(&state.ball) {
                match scorer {
                    Side::Left => state.left_score += 1,
                    Side::Right => state.right_score += 1,
                }
                match check_winner(state.left_score, state.right_score) {
                    Some(winner) => state.phase = Phase::WinnerScreen { winner },
                    None => state.ball = serve_ball(rng),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic random source that cycles through a fixed sequence.
    struct FakeRandom {
        values: Vec<bool>,
        index: usize,
    }

    impl FakeRandom {
        fn new(values: Vec<bool>) -> Self {
            Self { values, index: 0 }
        }
    }

    impl RandomSource for FakeRandom {
        fn next_bool(&mut self) -> bool {
            let value = self.values.get(self.index % self.values.len().max(1));
            self.index += 1;
            value.copied().unwrap_or(false)
        }
    }

    fn idle() -> Input {
        Input {
            left_dir: Dir::None,
            right_dir: Dir::None,
            any_key_just_pressed: false,
        }
    }

    #[test]
    fn paddle_moves_by_speed_times_dt_and_is_clamped() {
        let p = Paddle { y: 100.0 };
        assert_eq!(move_paddle(p, Dir::Down, 0.1).y, 100.0 + PADDLE_SPEED * 0.1);
        assert_eq!(move_paddle(p, Dir::Up, 0.1).y, 100.0 - PADDLE_SPEED * 0.1);
        assert_eq!(move_paddle(p, Dir::None, 0.1), p);
        assert_eq!(move_paddle(p, Dir::Up, 10.0).y, 0.0);
        assert_eq!(
            move_paddle(p, Dir::Down, 10.0).y,
            WINDOW_HEIGHT - PADDLE_HEIGHT
        );
    }

    #[test]
    fn serve_direction_follows_rng() {
        let mut rng = FakeRandom::new(vec![true, false]);
        assert_eq!(serve_ball(&mut rng).vx, INITIAL_BALL_SPEED);
        assert_eq!(serve_ball(&mut rng).vx, -INITIAL_BALL_SPEED);
    }

    #[test]
    fn ball_bounces_off_top_and_bottom() {
        let top = Ball {
            x: 100.0,
            y: -3.0,
            vx: 10.0,
            vy: -50.0,
        };
        let r = resolve_wall_collision(top);
        assert_eq!((r.y, r.vy), (0.0, 50.0));
        let bottom = Ball {
            x: 100.0,
            y: WINDOW_HEIGHT,
            vx: 10.0,
            vy: 50.0,
        };
        let r = resolve_wall_collision(bottom);
        assert_eq!(r.y, WINDOW_HEIGHT - BALL_SIZE);
        assert_eq!(r.vy, -50.0);
    }

    #[test]
    fn paddle_hit_reverses_ball_and_speeds_it_up() {
        let paddle = Paddle { y: 250.0 };
        let ball = Ball {
            x: paddle_x(Side::Left) + PADDLE_WIDTH - 2.0,
            y: paddle.y + PADDLE_HEIGHT / 2.0 - BALL_SIZE / 2.0,
            vx: -INITIAL_BALL_SPEED,
            vy: 0.0,
        };
        let r = resolve_paddle_collision(ball, paddle, Side::Left);
        assert!(r.vx > 0.0);
        assert!((r.vx - INITIAL_BALL_SPEED * BALL_SPEED_UP_FACTOR).abs() < 1e-3);
        assert!(r.vy.abs() < 1e-3);
        assert_eq!(r.x, paddle_x(Side::Left) + PADDLE_WIDTH);
    }

    #[test]
    fn paddle_edge_hit_sets_bounce_angle() {
        let paddle = Paddle { y: 250.0 };
        let ball = Ball {
            x: paddle_x(Side::Right) + 1.0,
            y: paddle.y + PADDLE_HEIGHT - BALL_SIZE / 2.0 + 5.0,
            vx: INITIAL_BALL_SPEED,
            vy: 0.0,
        };
        let r = resolve_paddle_collision(ball, paddle, Side::Right);
        assert!(r.vx < 0.0);
        assert!(r.vy > 0.0);
    }

    #[test]
    fn no_overlap_leaves_ball_unchanged() {
        let ball = Ball {
            x: 400.0,
            y: 300.0,
            vx: 1.0,
            vy: 1.0,
        };
        assert_eq!(
            resolve_paddle_collision(ball, Paddle { y: 0.0 }, Side::Left),
            ball
        );
    }

    #[test]
    fn ball_speed_never_exceeds_max() {
        let paddle = Paddle { y: 250.0 };
        let ball = Ball {
            x: paddle_x(Side::Left),
            y: paddle.y + 40.0,
            vx: -MAX_BALL_SPEED,
            vy: 0.0,
        };
        let r = resolve_paddle_collision(ball, paddle, Side::Left);
        assert!((r.vx.hypot(r.vy) - MAX_BALL_SPEED).abs() < 1e-2);
    }

    #[test]
    fn scoring_and_winner_detection() {
        let gone_left = Ball {
            x: -BALL_SIZE - 1.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
        };
        let gone_right = Ball {
            x: WINDOW_WIDTH + 1.0,
            ..gone_left
        };
        assert_eq!(check_scoring(&gone_left), Some(Side::Right));
        assert_eq!(check_scoring(&gone_right), Some(Side::Left));
        assert_eq!(check_scoring(&centered_ball(0.0)), None);
        assert_eq!(check_winner(WINNING_SCORE, 3), Some(Side::Left));
        assert_eq!(check_winner(3, WINNING_SCORE), Some(Side::Right));
        assert_eq!(check_winner(WINNING_SCORE - 1, WINNING_SCORE - 1), None);
    }

    #[test]
    fn missed_ball_scores_and_reserves() {
        let mut rng = FakeRandom::new(vec![true]);
        let mut state = new_game();
        state.ball = Ball {
            x: WINDOW_WIDTH - 1.0,
            y: 0.0,
            vx: INITIAL_BALL_SPEED,
            vy: 0.0,
        };
        update(&mut state, idle(), 0.1, &mut rng);
        assert_eq!((state.left_score, state.right_score), (1, 0));
        assert_eq!(state.phase, Phase::Playing);
        assert_eq!(state.ball.x, (WINDOW_WIDTH - BALL_SIZE) / 2.0);
    }

    #[test]
    fn winning_point_shows_winner_screen_then_restarts_on_key() {
        let mut rng = FakeRandom::new(vec![true]);
        let mut state = new_game();
        state.left_score = WINNING_SCORE - 1;
        state.ball = Ball {
            x: WINDOW_WIDTH - 1.0,
            y: 0.0,
            vx: INITIAL_BALL_SPEED,
            vy: 0.0,
        };
        update(&mut state, idle(), 0.1, &mut rng);
        assert_eq!(state.phase, Phase::WinnerScreen { winner: Side::Left });

        let before = state.clone();
        update(&mut state, idle(), 0.1, &mut rng);
        assert_eq!(state, before);

        let press = Input {
            any_key_just_pressed: true,
            ..idle()
        };
        update(&mut state, press, 0.0, &mut rng);
        assert_eq!(state.phase, Phase::Playing);
        assert_eq!((state.left_score, state.right_score), (0, 0));
    }

    #[test]
    fn suppression_blocks_only_keys_held_at_entry() {
        assert!(is_suppressed(true, true));
        assert!(!is_suppressed(true, false));
        assert!(!is_suppressed(false, true));
    }
}

/// Kani proof harnesses. Run with `cargo kani -p paddle-ball-core`.
///
/// Inputs are bounded and NaN-free to keep float reasoning cheap.
/// `resolve_paddle_collision` and `update` are not proved because they call
/// `sin`, `cos` and `sqrt`.
#[cfg(kani)]
mod verification {
    use super::*;

    fn any_dir() -> Dir {
        match kani::any::<u8>() % 3 {
            0 => Dir::Up,
            1 => Dir::Down,
            _ => Dir::None,
        }
    }

    /// A paddle that starts inside the window stays inside it.
    #[kani::proof]
    fn move_paddle_stays_in_window() {
        let y: f32 = kani::any();
        kani::assume(y >= 0.0 && y <= WINDOW_HEIGHT - PADDLE_HEIGHT);
        let dt: f32 = kani::any();
        kani::assume(dt >= 0.0 && dt <= 0.1);
        let moved = move_paddle(Paddle { y }, any_dir(), dt);
        assert!(moved.y >= 0.0 && moved.y <= WINDOW_HEIGHT - PADDLE_HEIGHT);
    }

    /// After a wall bounce the ball is inside the window and moving away
    /// from the wall it touched.
    #[kani::proof]
    fn wall_collision_keeps_ball_inside() {
        let y: f32 = kani::any();
        let vy: f32 = kani::any();
        kani::assume(y > -1000.0 && y < 2000.0);
        kani::assume(vy > -2000.0 && vy < 2000.0);
        let ball = Ball {
            x: 0.0,
            y,
            vx: 0.0,
            vy,
        };
        let r = resolve_wall_collision(ball);
        assert!(r.y >= 0.0 && r.y <= WINDOW_HEIGHT - BALL_SIZE);
        if ball.y <= 0.0 {
            assert!(r.vy >= 0.0);
        } else if ball.y + BALL_SIZE >= WINDOW_HEIGHT {
            assert!(r.vy <= 0.0);
        } else {
            assert!(r == ball);
        }
    }

    /// Scoring side agrees with where the ball left the window.
    #[kani::proof]
    fn scoring_matches_ball_position() {
        let x: f32 = kani::any();
        kani::assume(!x.is_nan());
        let ball = Ball {
            x,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
        };
        match check_scoring(&ball) {
            Some(Side::Right) => assert!(x + BALL_SIZE < 0.0),
            Some(Side::Left) => assert!(x > WINDOW_WIDTH),
            None => assert!(x + BALL_SIZE >= 0.0 && x <= WINDOW_WIDTH),
        }
    }

    /// A winner is named exactly when a score has reached `WINNING_SCORE`.
    #[kani::proof]
    fn winner_requires_winning_score() {
        let left: u32 = kani::any();
        let right: u32 = kani::any();
        match check_winner(left, right) {
            Some(Side::Left) => assert!(left >= WINNING_SCORE),
            Some(Side::Right) => assert!(right >= WINNING_SCORE && left < WINNING_SCORE),
            None => assert!(left < WINNING_SCORE && right < WINNING_SCORE),
        }
    }
}
