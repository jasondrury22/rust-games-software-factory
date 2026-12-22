use macroquad::prelude::*;

use frog_crossing_core::{BAY_COLS, CELL, FIELD_H, FIELD_W, FROG_HALF_W, Game, Input, Phase};

const BORDER_COLOR: Color = Color::new(0.05, 0.05, 0.08, 1.0);
const HOME_COLOR: Color = Color::new(0.1, 0.35, 0.1, 1.0);
const BAY_COLOR: Color = Color::new(0.02, 0.1, 0.3, 1.0);
const BAY_FILLED_COLOR: Color = Color::new(0.4, 0.9, 0.4, 1.0);
const RIVER_COLOR: Color = Color::new(0.05, 0.2, 0.6, 1.0);
const MEDIAN_COLOR: Color = Color::new(0.3, 0.5, 0.2, 1.0);
const ROAD_COLOR: Color = Color::new(0.15, 0.15, 0.15, 1.0);
const START_COLOR: Color = Color::new(0.35, 0.3, 0.2, 1.0);
const LOG_COLOR: Color = Color::new(0.5, 0.3, 0.1, 1.0);
const VEHICLE_COLOR: Color = Color::new(0.85, 0.2, 0.2, 1.0);
const FROG_COLOR: Color = Color::new(0.3, 1.0, 0.3, 1.0);

fn window_conf() -> Conf {
    Conf {
        window_title: "frog-crossing".to_owned(),
        window_width: (FIELD_W as i32) * 3,
        window_height: (FIELD_H as i32) * 3,
        ..Default::default()
    }
}

/// Largest integer factor (at least 1) such that the playfield fits in the window.
fn integer_scale(screen_w: f32, screen_h: f32) -> f32 {
    let s = (screen_w / FIELD_W).min(screen_h / FIELD_H).floor();
    if s.is_finite() && s >= 1.0 { s } else { 1.0 }
}

/// Seed from the wall clock. Lives here, not in core, so core stays deterministic.
fn clock_seed() -> u64 {
    (miniquad::date::now() * 1000.0) as u64
}

fn read_input() -> Input {
    Input {
        up: is_key_down(KeyCode::Up) || is_key_down(KeyCode::W),
        down: is_key_down(KeyCode::Down) || is_key_down(KeyCode::S),
        left: is_key_down(KeyCode::Left) || is_key_down(KeyCode::A),
        right: is_key_down(KeyCode::Right) || is_key_down(KeyCode::D),
    }
}

/// Background color of a row (drawing only).
fn row_color(row: u8) -> Color {
    match row {
        0 => HOME_COLOR,
        1..=5 => RIVER_COLOR,
        6 => MEDIAN_COLOR,
        7..=11 => ROAD_COLOR,
        _ => START_COLOR,
    }
}

fn draw_game(game: &Game, ox: f32, oy: f32, k: f32) {
    for row in 0..13u8 {
        draw_rectangle(
            ox,
            oy + f32::from(row) * CELL * k,
            FIELD_W * k,
            CELL * k,
            row_color(row),
        );
    }
    let bays = game.bays();
    for (i, col) in BAY_COLS.iter().enumerate() {
        let color = if bays[i] { BAY_FILLED_COLOR } else { BAY_COLOR };
        draw_rectangle(
            ox + f32::from(*col) * CELL * k,
            oy,
            CELL * k,
            CELL * k,
            color,
        );
    }
    for o in game.objects() {
        let color = if (1..=5).contains(&o.row) {
            LOG_COLOR
        } else {
            VEHICLE_COLOR
        };
        // Clip the object to the field so wrapped objects do not draw in the border.
        let left = (o.x - o.length / 2.0).max(0.0);
        let right = (o.x + o.length / 2.0).min(FIELD_W);
        if right > left {
            draw_rectangle(
                ox + left * k,
                oy + (f32::from(o.row) * CELL + 1.0) * k,
                (right - left) * k,
                (CELL - 2.0) * k,
                color,
            );
        }
    }
    let frog = game.frog();
    if frog.alive {
        draw_rectangle(
            ox + (frog.x - FROG_HALF_W) * k,
            oy + (f32::from(frog.row) * CELL + 2.0) * k,
            FROG_HALF_W * 2.0 * k,
            (CELL - 4.0) * k,
            FROG_COLOR,
        );
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::new(clock_seed());

    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }
        if game.phase() == Phase::GameOver && is_key_pressed(KeyCode::Enter) {
            game = Game::new(clock_seed());
        }

        // A non-finite frame time is rejected by the core and leaves state unchanged.
        let _ = game.tick(get_frame_time(), read_input());

        clear_background(BORDER_COLOR);
        let sw = screen_width();
        let sh = screen_height();
        let k = integer_scale(sw, sh);
        let ox = ((sw - FIELD_W * k) / 2.0).floor();
        let oy = ((sh - FIELD_H * k) / 2.0).floor();
        draw_game(&game, ox, oy, k);

        let hud = format!(
            "Score {}  Lives {}  Level {}  Time {:.0}",
            game.score(),
            game.lives(),
            game.level(),
            game.timer()
        );
        draw_text(&hud, 8.0, 20.0, 24.0, WHITE);
        if game.phase() == Phase::GameOver {
            draw_text(
                "GAME OVER - Enter to restart",
                ox + 8.0 * k,
                oy + 100.0 * k,
                28.0,
                WHITE,
            );
        }

        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_default_window_is_three() {
        assert_eq!(integer_scale(624.0, 624.0), 3.0);
    }

    #[test]
    fn scale_limited_by_smaller_axis_and_min_one() {
        assert_eq!(integer_scale(2000.0, 450.0), 2.0);
        assert_eq!(integer_scale(100.0, 100.0), 1.0);
    }
}
